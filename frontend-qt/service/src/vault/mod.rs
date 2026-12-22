//! Vault Lock — unified security state machine for the MIPO Security Host.
//!
//! States: `initializing → locked → unlocking → unlocked → locking` (plus
//! `error`). While locked:
//! - no memory access is possible,
//! - all database handles are closed,
//! - derived subkeys are dropped (zeroized on drop where feasible),
//! - background tasks that need decryption must wait for re-unlock.
//!
//! Unlock failures never degrade to plaintext mode. Normal memory cleanup
//! reduces but cannot eliminate all in-memory copies (documented in the threat
//! model — the runtime of an unlocked Security Host is a trust boundary).

#![allow(dead_code)]
pub mod backup;
pub mod crypto;
pub mod disk;
pub mod files;
pub mod keys;
pub mod store;
pub mod store_ext;
#[cfg(test)]
mod security_tests;

use crate::vault::keys::{KeySource, Subkeys};
use crate::vault::store::VaultStore;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Instant, UNIX_EPOCH};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum VaultError {
    #[error("vault is locked; unlock required before this operation (VAULT_LOCKED)")]
    Locked,
    #[error("vault is already unlocked or busy")]
    InvalidState,
    #[error("SQLCipher unavailable in this build; refusing to open plaintext database")]
    CipherUnavailable,
    #[error("database key rejected (wrong key or corrupted database)")]
    InvalidKey,
    #[error("record is tombstoned: {0}")]
    Tombstoned(String),
    #[error("sync sequence gap: expected {expected}, received {received}")]
    SyncGap { expected: i64, received: i64 },
    #[error("unsupported sync entity: {0}")]
    UnsupportedSyncEntity(String),
    #[error("sync data belongs to another account or server")]
    SyncOwnerMismatch,
    #[error("existing sync data has no verified account binding; migration is required")]
    SyncOwnerUnknown,
    #[error("key management failure: {0}")]
    Key(#[from] keys::KeyError),
    #[error("crypto failure: {0}")]
    Crypto(#[from] crypto::CryptoError),
    #[error("io failure: {0}")]
    Io(String),
    #[error("sqlite failure: {0}")]
    Sqlite(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VaultState {
    Initializing,
    Locked,
    Unlocking,
    Unlocked,
    Locking,
    Error,
}

impl VaultState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Initializing => "initializing",
            Self::Locked => "locked",
            Self::Unlocking => "unlocking",
            Self::Unlocked => "unlocked",
            Self::Locking => "locking",
            Self::Error => "error",
        }
    }
}

struct VaultInner {
    state: VaultState,
    path: PathBuf,
    runtime: Option<VaultRuntime>,
    last_activity: Instant,
    error: Option<String>,
    /// Optional idle auto-lock timeout in seconds (None = disabled).
    idle_lock_secs: Option<u64>,
    /// Set true when the idle auto-lock timer locked the vault; prevents background
    /// MCP requests from silently re-unlocking until the user explicitly unlocks.
    idle_locked: bool,
}

struct VaultRuntime {
    subkeys: Subkeys,
    store: VaultStore,
    master: crypto::SymmetricKey,
}

/// Thread-safe Vault facade shared with the host dispatch loop.
pub struct Vault {
    inner: Mutex<VaultInner>,
    key_source: KeySource,
}

impl Vault {
    pub fn new(path: PathBuf, key_source: KeySource) -> Self {
        Self {
            inner: Mutex::new(VaultInner {
                state: VaultState::Locked,
                path,
                runtime: None,
                last_activity: Instant::now(),
                error: None,
                idle_lock_secs: None,
                idle_locked: false,
            }),
            key_source,
        }
    }

    pub fn state(&self) -> VaultState {
        self.inner.lock().map(|inner| inner.state).unwrap_or(VaultState::Error)
    }

    /// Unlock the vault: load the master key, derive subkeys, open the
    /// SQLCipher store. Fails hard on wrong key / missing SQLCipher.
    pub fn unlock(&self) -> Result<(), VaultError> {
        let mut inner = self.inner.lock().map_err(|_| VaultError::InvalidState)?;
        if inner.state == VaultState::Unlocked {
            return Ok(());
        }
        if !matches!(inner.state, VaultState::Locked | VaultState::Error | VaultState::Initializing) {
            return Err(VaultError::InvalidState);
        }
        inner.state = VaultState::Unlocking;
        inner.error = None;
        let db_path = inner.path.clone();
        let outcome = (|| -> Result<VaultRuntime, VaultError> {
            // A missing key for an existing vault requires recovery, not a new
            // key that would obscure the original cause and block restoration.
            let allow_create = match std::fs::metadata(&db_path) {
                Ok(_) => false,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => true,
                Err(error) => return Err(VaultError::Io(error.to_string())),
            };
            let (master, _created) = keys::load_or_create_master_key_at(&self.key_source, allow_create, Some(&db_path))?;
            let subkeys = keys::derive_subkeys(&master)?;
            let store = VaultStore::open(&db_path, &subkeys.db)?;
            Ok(VaultRuntime { subkeys, store, master })
        })();
        match outcome {
            Ok(runtime) => {
                inner.runtime = Some(runtime);
                inner.state = VaultState::Unlocked;
                inner.idle_locked = false;
                inner.last_activity = Instant::now();
                Ok(())
            }
            Err(error) => {
                inner.state = VaultState::Error;
                inner.error = Some(sanitize_error(&error));
                Err(error)
            }
        }
    }

    /// Lock immediately: close the store and drop all key material.
    pub fn lock(&self) -> Result<(), VaultError> {
        let mut inner = self.inner.lock().map_err(|_| VaultError::InvalidState)?;
        inner.state = VaultState::Locking;
        // Dropping the runtime closes the SQLCipher handle and runs the
        // zeroize-on-drop path for every key buffer.
        inner.runtime = None;
        inner.state = VaultState::Locked;
        Ok(())
    }

    /// Switch the underlying SQLCipher database path cleanly for strict per-server
    /// workspace isolation. Closes the current handle and drops subkeys first.
    pub fn switch_path(&self, new_path: PathBuf) -> Result<(), VaultError> {
        let mut inner = self.inner.lock().map_err(|_| VaultError::InvalidState)?;
        if inner.path == new_path {
            return Ok(());
        }
        inner.state = VaultState::Locking;
        inner.runtime = None;
        inner.path = new_path;
        inner.state = VaultState::Locked;
        inner.error = None;
        Ok(())
    }

    /// Switch the active SQLCipher store between the machine-universal pure-local DB
    /// (`vault-local.db` when `user_id` is `None`) and the per-account cloud sync DB
    /// (`vault-acct-<scope>-<uid>.db` when `user_id` is `Some(uid)`).
    /// Performs lossless one-time migration from legacy `vault.db` (keeping `.legacy.bak`).
    pub fn switch_for_account(&self, scope_id: &str, user_id: Option<i64>) -> Result<PathBuf, VaultError> {
        let target = match user_id {
            Some(uid) if uid > 0 => crate::server_config::vault_db_path_for_account(scope_id, uid),
            _ => crate::server_config::local_vault_db_path(),
        };
        if self.current_path() == target {
            return Ok(target);
        }
        // One-time lossless migration from legacy single `vault.db` when target does not exist yet.
        let legacy_path = crate::server_config::vault_db_path_for_scope(scope_id);
        if !target.exists() && legacy_path.is_file() && legacy_path != target {
            let should_migrate = if let Ok((master, _)) =
                keys::load_or_create_master_key_at(&self.key_source, false, Some(&legacy_path))
                && let Ok(subkeys) = keys::derive_subkeys(&master)
                && let Ok(store) = VaultStore::open(&legacy_path, &subkeys.db)
            {
                let owner_uid: Option<i64> = store
                    .meta_get("sync.owner")
                    .ok()
                    .flatten()
                    .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
                    .and_then(|arr| arr.get(1).and_then(|s| s.parse::<i64>().ok()));
                match (user_id, owner_uid) {
                    (Some(uid), Some(o)) => uid == o,
                    (None, None) => true,
                    _ => false,
                }
            } else {
                false
            };
            if should_migrate {
                if let Some(parent) = target.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = self.lock();
                if std::fs::copy(&legacy_path, &target).is_ok() {
                    for suffix in ["-wal", "-shm"] {
                        let src = PathBuf::from(format!("{}{suffix}", legacy_path.display()));
                        let dst = PathBuf::from(format!("{}{suffix}", target.display()));
                        if src.is_file() {
                            let _ = std::fs::copy(&src, &dst);
                        }
                    }
                    let bak = PathBuf::from(format!("{}.legacy.bak", legacy_path.display()));
                    if !bak.exists() {
                        let _ = std::fs::copy(&legacy_path, &bak);
                    }
                }
            }
        }
        self.switch_path(target.clone())?;
        Ok(target)
    }

    /// Returns a companion handle to the machine-universal `vault-local.db` when the
    /// active vault is a per-account cloud sync DB (`vault-acct-*.db`) so reads/searches
    /// transparently merge local offline memories with the signed-in account's cloud records
    /// without ever leaking another account's cloud DB (Decision 1A).
    pub fn companion_local_vault(&self) -> Option<SharedVault> {
        let cur = self.current_path();
        let cur_name = cur.file_name()?.to_str()?;
        if !cur_name.starts_with("vault-acct-") {
            return None;
        }
        let local_path = cur.parent()?.join("vault-local.db");
        if !local_path.is_file() || local_path == cur {
            return None;
        }
        let companion = Arc::new(Vault::new(local_path, self.key_source.clone()));
        if companion.unlock().is_ok() {
            Some(companion)
        } else {
            None
        }
    }

    /// Returns (creating and unlocking if needed) the machine-universal `vault-local.db`
    /// when the active vault is a per-account cloud DB (`vault-acct-*.db`), so local-only
    /// data like AI memories, automation tasks, local skills, and local agent configs is
    /// always persisted strictly locally across all accounts.
    pub fn ensure_local_universal_vault(&self) -> Option<SharedVault> {
        let cur = self.current_path();
        let cur_name = cur.file_name()?.to_str()?;
        if !cur_name.starts_with("vault-acct-") {
            return None;
        }
        let local_path = cur.parent()?.join("vault-local.db");
        if local_path == cur {
            return None;
        }
        let companion = Arc::new(Vault::new(local_path, self.key_source.clone()));
        if companion.unlock().is_ok() {
            Some(companion)
        } else {
            None
        }
    }

    /// Scans sibling vault SQLCipher databases in the same `vault/` directory
    /// (`vault.db`, `vault.db.legacy.bak`, `vault-local.db`, `vault-acct-*.db`)
    /// and returns all distinct `(public_key_hex, ed25519_seed_32)` pairs stored
    /// under `"device-identity"`. Used to keep one consistent machine device key
    /// across per-account vaults and self-heal `DEVICE_KEY_MISMATCH` after upgrades.
    pub fn sibling_device_keys(&self) -> Vec<(String, zeroize::Zeroizing<Vec<u8>>)> {
        let cur = self.current_path();
        let Some(dir) = cur.parent() else {
            return Vec::new();
        };
        let mut candidates: Vec<PathBuf> = vec![
            dir.join("vault.db"),
            dir.join("vault.db.legacy.bak"),
            dir.join("vault-local.db"),
        ];
        if let Ok(entries) = std::fs::read_dir(dir) {
            let mut extra: Vec<PathBuf> = entries
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.starts_with("vault-acct-") && n.ends_with(".db"))
                })
                .collect();
            extra.sort();
            candidates.extend(extra);
        }

        let mut seen = std::collections::HashSet::new();
        let mut found = Vec::new();
        for path in candidates {
            if path == cur || !path.is_file() {
                continue;
            }
            let Ok((master, _)) =
                keys::load_or_create_master_key_at(&self.key_source, false, Some(&path))
            else {
                continue;
            };
            let Ok(subkeys) = keys::derive_subkeys(&master) else {
                continue;
            };
            let Ok(store) = VaultStore::open(&path, &subkeys.db) else {
                continue;
            };
            let Ok(Some((public_hex, sealed_private))) = store.device_keys_get("device-identity")
            else {
                continue;
            };
            if seen.contains(&public_hex) {
                continue;
            }
            if let Ok(seed) =
                keys::open_secret(&subkeys.event, &sealed_private, "mipo/vault/v1/device-private")
                && seed.len() == 32
            {
                seen.insert(public_hex.clone());
                found.push((public_hex, seed));
            }
        }
        found
    }

    /// Scans sibling vault SQLCipher databases in the same `vault/` directory
    /// for a persisted rotated `(device_id, public_key_hex, ed25519_seed_32)`
    /// stored under `meta_key`, so `vault-local.db` and `vault-acct-*.db` stay
    /// 100% consistent across `account.restore` vault switches without hitting
    /// `DEVICE_SESSION_MISMATCH`.
    pub fn sibling_enrolled_device_sessions(
        &self,
        meta_key: &str,
    ) -> Vec<(String, String, zeroize::Zeroizing<Vec<u8>>)> {
        let cur = self.current_path();
        let Some(dir) = cur.parent() else {
            return Vec::new();
        };
        let mut candidates: Vec<PathBuf> = vec![
            dir.join("vault-local.db"),
            dir.join("vault.db"),
            dir.join("vault.db.legacy.bak"),
        ];
        if let Ok(entries) = std::fs::read_dir(dir) {
            let mut extra: Vec<PathBuf> = entries
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.starts_with("vault-acct-") && n.ends_with(".db"))
                })
                .collect();
            extra.sort();
            candidates.extend(extra);
        }

        let mut seen = std::collections::HashSet::new();
        let mut found = Vec::new();
        for path in candidates {
            if path == cur || !path.is_file() {
                continue;
            }
            let Ok((master, _)) =
                keys::load_or_create_master_key_at(&self.key_source, false, Some(&path))
            else {
                continue;
            };
            let Ok(subkeys) = keys::derive_subkeys(&master) else {
                continue;
            };
            let Ok(store) = VaultStore::open(&path, &subkeys.db) else {
                continue;
            };
            let Ok(Some(dev_id)) = store.meta_get(meta_key) else {
                continue;
            };
            let dev_id = dev_id.trim().to_owned();
            if dev_id.is_empty() || seen.contains(&dev_id) {
                continue;
            }
            let key_row = store
                .device_keys_get(&dev_id)
                .ok()
                .flatten()
                .or_else(|| store.device_keys_get("device-identity").ok().flatten());
            let Some((public_hex, sealed_private)) = key_row else {
                continue;
            };
            if let Ok(seed) =
                keys::open_secret(&subkeys.event, &sealed_private, "mipo/vault/v1/device-private")
                && seed.len() == 32
            {
                seen.insert(dev_id.clone());
                found.push((dev_id, public_hex, seed));
            }
        }
        found
    }

    /// Losslessly consolidates existing AI memories, automation tasks, local skills,
    /// and agent records from legacy `vault.db` and sibling `vault-acct-*.db` files
    /// into the machine-universal `vault-local.db` (`account_id = "local"`).
    ///
    /// - Idempotent & fast: skips unchanged files via a `(db_size, db_mtime, wal_size, wal_mtime)` stamp.
    /// - Never overwrites newer local edits or tombstones (`upsert_local_*_if_newer`).
    /// - Never deletes any source `.db` file.
    pub fn consolidate_all_into_local(&self) -> usize {
        static CONSOLIDATION_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        let lock = CONSOLIDATION_LOCK.get_or_init(|| Mutex::new(()));
        let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());

        let cur = self.current_path();
        let Some(cur_name) = cur.file_name().and_then(|n| n.to_str()).map(ToOwned::to_owned) else {
            return 0;
        };
        // Keep Offline Edition (`vault-local_only.db`) and custom servers isolated.
        if cur_name != "vault-local.db" && !cur_name.starts_with("vault-acct-") && cur_name != "vault.db" {
            return 0;
        }
        let Some(dir) = cur.parent().map(PathBuf::from) else {
            return 0;
        };
        let local_path = dir.join("vault-local.db");

        // Ensure self is unlocked if currently locked and target is self, and prepare target local vault.
        let use_self_as_local = cur == local_path;
        let local_vault_owned: Option<SharedVault> = if use_self_as_local {
            if self.unlock().is_err() {
                return 0;
            }
            None
        } else {
            let v = Arc::new(Vault::new(local_path.clone(), self.key_source.clone()));
            if v.unlock().is_err() {
                return 0;
            }
            Some(v)
        };
        let target_vault: &Vault = match local_vault_owned.as_deref() {
            Some(v) => v,
            None => self,
        };

        let Ok(memory_key) = target_vault.memory_key() else {
            return 0;
        };
        let Ok((master, _)) = keys::load_or_create_master_key_at(&self.key_source, false, Some(&local_path)) else {
            return 0;
        };
        let Ok(subkeys) = keys::derive_subkeys(&master) else {
            return 0;
        };

        let file_stamp = |p: &std::path::Path| -> String {
            let meta_pair = |path: &std::path::Path| -> (u64, u128) {
                match std::fs::metadata(path) {
                    Ok(m) => {
                        let mt = m
                            .modified()
                            .ok()
                            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                            .map(|d| d.as_millis())
                            .unwrap_or(0);
                        (m.len(), mt)
                    }
                    Err(_) => (0, 0),
                }
            };
            let (ds, dm) = meta_pair(p);
            let wal = PathBuf::from(format!("{}-wal", p.display()));
            let (ws, wm) = meta_pair(&wal);
            format!("{ds}:{dm}:{ws}:{wm}")
        };

        let mut sources: Vec<(PathBuf, String, u128)> = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for entry in rd.flatten() {
                let p = entry.path();
                if !p.is_file() || p == local_path {
                    continue;
                }
                let Some(fname) = p.file_name().and_then(|n| n.to_str()).map(ToOwned::to_owned) else {
                    continue;
                };
                let is_candidate = fname == "vault.db"
                    || (fname.starts_with("vault-acct-") && fname.ends_with(".db"));
                if !is_candidate {
                    continue;
                }
                let mtime = entry
                    .metadata()
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_millis())
                    .unwrap_or(0);
                sources.push((p, fname, mtime));
            }
        }
        // Process older files first so newer account DBs win on equal timestamps.
        sources.sort_by_key(|(_, _, mt)| *mt);

        // One-time automatic self-heal for users upgraded from v4.0.1 where an empty/secondary
        // account's parity prune wrote `deleted = 1, sealed_meta = NULL` tombstones into its
        // `vault-acct-*.db` and consolidation propagated `deleted = 1` onto active records in
        // `vault-local.db`. Real user deletions always embed `"deleted": true` / `"deleted_at"`
        // in `sealed_meta`, whereas poisoned rows still retain active metadata (or NULL payload)
        // AND remain active (`deleted = 0`) in another sibling account/legacy DB.
        let healed_already = target_vault
            .with_store_background(|store| {
                Ok(store.meta_get("local.healed_v401_prune_tombstones")?.as_deref() == Some("1"))
            })
            .unwrap_or(false);
        if !healed_already {
            let mut active_in_siblings: std::collections::HashSet<String> =
                std::collections::HashSet::new();
            for (src_path, _, _) in &sources {
                let ids_res = if *src_path == cur && !use_self_as_local {
                    self.with_store_background(|store| store.list_active_memory_record_ids())
                } else {
                    VaultStore::open(src_path, &subkeys.db)
                        .and_then(|store| store.list_active_memory_record_ids())
                };
                if let Ok(ids) = ids_res {
                    active_in_siblings.extend(ids);
                }
            }
            let deleted_local = target_vault
                .with_store_background(|store| store.list_local_deleted_memory_records())
                .unwrap_or_default();
            let mut to_restore: Vec<(String, i64)> = Vec::new();
            let mut to_delete: Vec<String> = Vec::new();
            for row in deleted_local {
                if !active_in_siblings.contains(&row.record_id) {
                    continue;
                }
                match (&row.meta, row.meta_aad.as_deref()) {
                    (None, _) if row.content.is_none() => {
                        to_delete.push(row.record_id);
                    }
                    (Some(blob), Some(aad)) => {
                        if let Ok(plain) = crypto::open_sealed(&memory_key, blob, aad.as_bytes())
                            && let Ok(val) = serde_json::from_slice::<serde_json::Value>(&plain)
                        {
                            let explicitly_deleted = val
                                .get("deleted")
                                .and_then(serde_json::Value::as_bool)
                                == Some(true)
                                || val
                                    .get("deleted_at")
                                    .and_then(serde_json::Value::as_i64)
                                    .is_some();
                            if !explicitly_deleted {
                                let orig_ts = val
                                    .get("updated_at")
                                    .and_then(serde_json::Value::as_i64)
                                    .unwrap_or(row.updated_at);
                                to_restore.push((row.record_id, orig_ts));
                            }
                        }
                    }
                    _ => {}
                }
            }
            let _ = target_vault.with_store_background(|store| {
                store.apply_v401_tombstone_heal(&to_restore, &to_delete)
            });
        }

        let overwrite_cutoff_ms = target_vault
            .with_store_background(|store| {
                Ok(store
                    .meta_get("via.sync.overwrite_cutoff_ms")?
                    .and_then(|v| v.parse::<i64>().ok())
                    .unwrap_or(0))
            })
            .unwrap_or(0);

        let mut imported_total = 0usize;
        for (src_path, fname, _) in sources {
            let stamp = file_stamp(&src_path);
            let meta_key = format!("local.consolidated.{fname}");
            let already = target_vault
                .with_store_background(|store| Ok(store.meta_get(&meta_key)?.as_deref() == Some(stamp.as_str())))
                .unwrap_or(false);
            if already {
                continue;
            }

            let read_result = if src_path == cur && !use_self_as_local {
                self.with_store_background(|store| {
                    let mems = store.list_all_sealed_memory_records()?;
                    let ents = store.list_all_sealed_entities()?;
                    Ok((mems, ents))
                })
            } else {
                VaultStore::open(&src_path, &subkeys.db).and_then(|store| {
                    let mems = store.list_all_sealed_memory_records()?;
                    let ents = store.list_all_sealed_entities()?;
                    Ok((mems, ents))
                })
            };

            let Ok((mem_rows, ent_rows)) = read_result else {
                continue;
            };

            // Re-seal ONLY active (`!deleted`) rows under machine-universal `account_id = "local"`
            // AADs. Never propagate blind tombstones from sibling/empty account DBs into
            // `vault-local.db` — genuine user deletions are written directly to `vault-local.db`
            // and genuine remote MSP `delete` events are applied explicitly in `apply_inbox`.
            let mut prepared_mems = Vec::with_capacity(mem_rows.len());
            for row in mem_rows {
                if row.deleted || (overwrite_cutoff_ms > 0 && row.updated_at <= overwrite_cutoff_ms) {
                    continue;
                }
                let new_c_aad = format!(
                    "mipo/vault/v1/content|account=local|record={}|schema=1",
                    row.record_id
                );
                let new_m_aad = format!(
                    "mipo/vault/v1/meta|account=local|record={}|schema=1",
                    row.record_id
                );
                let new_content = match (&row.content, row.content_aad.as_deref()) {
                    (Some(blob), Some(aad)) => {
                        let Ok(plain) = crypto::open_sealed(&memory_key, blob, aad.as_bytes()) else {
                            continue;
                        };
                        let Ok(sealed) = crypto::seal_random(&memory_key, &plain, new_c_aad.as_bytes()) else {
                            continue;
                        };
                        Some(sealed)
                    }
                    _ => None,
                };
                let new_meta = match (&row.meta, row.meta_aad.as_deref()) {
                    (Some(blob), Some(aad)) => {
                        let Ok(plain) = crypto::open_sealed(&memory_key, blob, aad.as_bytes()) else {
                            continue;
                        };
                        let Ok(sealed) = crypto::seal_random(&memory_key, &plain, new_m_aad.as_bytes()) else {
                            continue;
                        };
                        Some(sealed)
                    }
                    _ => None,
                };
                prepared_mems.push((
                    row.record_id,
                    row.revision,
                    false,
                    row.source_agent,
                    new_content,
                    new_meta,
                    new_c_aad,
                    new_m_aad,
                    row.updated_at,
                ));
            }

            let mut prepared_ents = Vec::new();
            for (etype, eid, rev, deleted, blob_opt, aad_opt, updated_at) in ent_rows {
                if deleted || (overwrite_cutoff_ms > 0 && updated_at <= overwrite_cutoff_ms) {
                    continue;
                }
                let norm_type = match etype.as_str() {
                    "skills" => "skill",
                    "skill" | "task" | "local_agent" | "agent_config" | "agent_permissions" | "memory_relations" => {
                        etype.as_str()
                    }
                    _ => continue,
                };
                let new_aad = format!(
                    "mipo/vault/v1/local-entity|account=local|type={norm_type}|id={eid}|schema=1"
                );
                let new_blob = match (blob_opt.as_deref(), aad_opt.as_deref()) {
                    (Some(blob), Some(aad)) => {
                        let Ok(plain) = crypto::open_sealed(&memory_key, blob, aad.as_bytes()) else {
                            continue;
                        };
                        let Ok(sealed) = crypto::seal_random(&memory_key, &plain, new_aad.as_bytes()) else {
                            continue;
                        };
                        Some(sealed)
                    }
                    _ => None,
                };
                prepared_ents.push((
                    norm_type.to_owned(),
                    eid,
                    rev,
                    false,
                    new_blob,
                    new_aad,
                    updated_at,
                ));
            }

            let written = target_vault
                .with_store_background(|store| {
                    store.consolidate_batch_if_newer(
                        &prepared_mems,
                        &prepared_ents,
                        Some(&meta_key),
                        Some(&stamp),
                    )
                })
                .unwrap_or(0);
            imported_total += written;
        }
        imported_total
    }

    pub fn current_path(&self) -> PathBuf {
        self.inner
            .lock()
            .map(|inner| inner.path.clone())
            .unwrap_or_default()
    }

    /// Run `f` with the unlocked store. Rejects when locked.
    pub fn with_store<T>(&self, f: impl FnOnce(&mut VaultStore) -> Result<T, VaultError>) -> Result<T, VaultError> {
        let mut inner = self.inner.lock().map_err(|_| VaultError::InvalidState)?;
        if inner.state != VaultState::Unlocked {
            return Err(VaultError::Locked);
        }
        let runtime = inner.runtime.as_mut().ok_or(VaultError::Locked)?;
        let result = f(&mut runtime.store);
        if result.is_ok() {
            inner.last_activity = Instant::now();
        }
        result
    }

    /// Background sync must not reset the user's inactivity timer.
    pub fn with_store_background<T>(&self, f: impl FnOnce(&mut VaultStore) -> Result<T, VaultError>) -> Result<T, VaultError> {
        let mut inner = self.inner.lock().map_err(|_| VaultError::InvalidState)?;
        if inner.state != VaultState::Unlocked { return Err(VaultError::Locked); }
        let runtime = inner.runtime.as_mut().ok_or(VaultError::Locked)?;
        f(&mut runtime.store)
    }

    /// K_MEMORY key clone for callers that must seal/open payloads outside a
    /// store closure. Locked vaults return an error.
    pub fn memory_key(&self) -> Result<crypto::SymmetricKey, VaultError> {
        let inner = self.inner.lock().map_err(|_| VaultError::InvalidState)?;
        if inner.state != VaultState::Unlocked {
            return Err(VaultError::Locked);
        }
        let runtime = inner.runtime.as_ref().ok_or(VaultError::Locked)?;
        Ok(runtime.subkeys.memory.clone())
    }

    pub fn event_key(&self) -> Result<crypto::SymmetricKey, VaultError> {
        let inner = self.inner.lock().map_err(|_| VaultError::InvalidState)?;
        if inner.state != VaultState::Unlocked {
            return Err(VaultError::Locked);
        }
        let runtime = inner.runtime.as_ref().ok_or(VaultError::Locked)?;
        Ok(runtime.subkeys.event.clone())
    }

    pub fn file_key(&self) -> Result<crypto::SymmetricKey, VaultError> {
        let inner = self.inner.lock().map_err(|_| VaultError::InvalidState)?;
        if inner.state != VaultState::Unlocked {
            return Err(VaultError::Locked);
        }
        let runtime = inner.runtime.as_ref().ok_or(VaultError::Locked)?;
        Ok(runtime.subkeys.file.clone())
    }

    pub fn backup_key(&self) -> Result<crypto::SymmetricKey, VaultError> {
        let inner = self.inner.lock().map_err(|_| VaultError::InvalidState)?;
        if inner.state != VaultState::Unlocked {
            return Err(VaultError::Locked);
        }
        let runtime = inner.runtime.as_ref().ok_or(VaultError::Locked)?;
        Ok(runtime.subkeys.backup.clone())
    }

    pub fn db_path(&self) -> PathBuf {
        self.inner
            .lock()
            .map(|inner| inner.path.clone())
            .unwrap_or_else(|_| crate::store::configured_vault_dir().join("vault.db"))
    }

    pub fn files_dir(&self) -> PathBuf {
        self.db_path()
            .parent()
            .map(|p| p.join("files"))
            .unwrap_or_else(|| PathBuf::from("files"))
    }

    /// Safely relocate the encrypted SQLCipher vault (`vault.db`, sidecar WAL/SHM,
    /// recovery passphrase metadata, and encrypted attachment directory) into
    /// `target_dir`. Closes the active DB handle first, copies & verifies opening
    /// at the destination before removing old files, and rolls back cleanly on error.
    pub fn relocate_to_dir(&self, target_dir: &std::path::Path) -> Result<PathBuf, VaultError> {
        if !target_dir.is_absolute() {
            return Err(VaultError::Io("target directory must be absolute".to_owned()));
        }
        std::fs::create_dir_all(target_dir).map_err(|e| VaultError::Io(e.to_string()))?;
        let target_canonical = target_dir
            .canonicalize()
            .unwrap_or_else(|_| target_dir.to_path_buf());
        let mut inner = self.inner.lock().map_err(|_| VaultError::InvalidState)?;
        let old_db_path = inner.path.clone();
        let active_file_name = old_db_path
            .file_name()
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| std::ffi::OsString::from("vault.db"));
        let new_db_path = target_canonical.join(&active_file_name);
        let old_dir = old_db_path
            .parent()
            .map(|p| p.canonicalize().unwrap_or_else(|_| p.to_path_buf()))
            .unwrap_or_default();
        if old_dir == target_canonical {
            return Ok(new_db_path);
        }

        let was_unlocked = inner.state == VaultState::Unlocked;
        let saved_keys = inner
            .runtime
            .take()
            .map(|rt| (rt.master, rt.subkeys));
        if was_unlocked {
            inner.state = VaultState::Locked;
        }

        let old_exists = old_db_path.is_file();
        let new_exists = new_db_path.is_file();
        if old_exists && new_exists {
            // Reopen original cleanly if destination already contains a separate vault.db.
            if let Some((master, subkeys)) = saved_keys
                && let Ok(store) = VaultStore::open(&old_db_path, &subkeys.db)
            {
                inner.runtime = Some(VaultRuntime { subkeys, store, master });
                inner.state = VaultState::Unlocked;
            }
            return Err(VaultError::Io(
                "目标目录已存在 vault.db 文件，请选择空目录以免覆盖已有记忆库".to_owned(),
            ));
        }

        let migrate_res: Result<(), VaultError> = (|| {
            if old_exists {
                std::fs::copy(&old_db_path, &new_db_path)
                    .map_err(|e| VaultError::Io(e.to_string()))?;
                for suffix in ["-wal", "-shm"] {
                    let src_sc = PathBuf::from(format!("{}{suffix}", old_db_path.display()));
                    let dst_sc = PathBuf::from(format!("{}{suffix}", new_db_path.display()));
                    if src_sc.is_file() {
                        std::fs::copy(&src_sc, &dst_sc)
                            .map_err(|e| VaultError::Io(e.to_string()))?;
                    }
                }
            }
            let old_meta = keys::PassphraseVaultMeta::meta_path(&old_db_path);
            let new_meta = keys::PassphraseVaultMeta::meta_path(&new_db_path);
            if old_meta.is_file() && !new_meta.exists() {
                std::fs::copy(&old_meta, &new_meta)
                    .map_err(|e| VaultError::Io(e.to_string()))?;
            }
            #[cfg(target_os = "macos")]
            {
                if let Some(old_parent) = old_db_path.parent() {
                    let old_key = old_parent.join("vault-master.key");
                    let new_key = target_canonical.join("vault-master.key");
                    if old_key.is_file() && !new_key.exists() {
                        std::fs::copy(&old_key, &new_key)
                            .map_err(|e| VaultError::Io(e.to_string()))?;
                    }
                }
            }
            // Also copy sibling vault-*.db files (e.g. vault-local.db, vault-acct-*.db, vault-custom-*.db)
            if let Some(old_parent) = old_db_path.parent()
                && let Ok(entries) = std::fs::read_dir(old_parent)
            {
                for entry in entries.flatten() {
                    let p = entry.path();
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if p != old_db_path
                        && p.is_file()
                        && name.starts_with("vault")
                        && (name.ends_with(".db")
                            || name.ends_with(".db-wal")
                            || name.ends_with(".db-shm"))
                    {
                        let dst = target_canonical.join(&name);
                        if !dst.exists() {
                            if name == "vault-local.db"
                                || name == "vault-local.db-wal"
                                || name == "vault-local.db-shm"
                            {
                                std::fs::copy(&p, &dst)
                                    .map_err(|e| VaultError::Io(e.to_string()))?;
                            } else {
                                let _ = std::fs::copy(&p, &dst);
                            }
                        }
                    }
                }
            }
            let old_files = old_db_path
                .parent()
                .map(|p| p.join("files"))
                .unwrap_or_default();
            let new_files = target_canonical.join("files");
            if old_files.is_dir() {
                copy_dir_recursive(&old_files, &new_files)?;
            }
            Ok(())
        })();

        if let Err(err) = migrate_res {
            let _ = std::fs::remove_file(&new_db_path);
            if let Some((master, subkeys)) = saved_keys
                && let Ok(store) = VaultStore::open(&old_db_path, &subkeys.db)
            {
                inner.runtime = Some(VaultRuntime { subkeys, store, master });
                inner.state = VaultState::Unlocked;
            }
            return Err(err);
        }

        if let Some((master, subkeys)) = saved_keys {
            match VaultStore::open(&new_db_path, &subkeys.db) {
                Ok(store) => {
                    inner.path = new_db_path.clone();
                    inner.runtime = Some(VaultRuntime { subkeys, store, master });
                    inner.state = VaultState::Unlocked;
                    inner.last_activity = Instant::now();
                }
                Err(err) => {
                    let _ = std::fs::remove_file(&new_db_path);
                    if let Ok(store) = VaultStore::open(&old_db_path, &subkeys.db) {
                        inner.runtime = Some(VaultRuntime { subkeys, store, master });
                        inner.state = VaultState::Unlocked;
                    }
                    return Err(err);
                }
            }
        } else {
            inner.path = new_db_path.clone();
        }

        // Remove old database files only AFTER verified activation at the new path.
        if old_exists {
            let _ = std::fs::remove_file(&old_db_path);
            for suffix in ["-wal", "-shm"] {
                let _ = std::fs::remove_file(format!("{}{suffix}", old_db_path.display()));
            }
        }
        let old_meta = keys::PassphraseVaultMeta::meta_path(&old_db_path);
        if old_meta.is_file() {
            let _ = std::fs::remove_file(&old_meta);
        }
        Ok(new_db_path)
    }

    /// Configure (or update) an explicit Argon2id recovery passphrase wrapping
    /// the current master key into `<vault_dir>/vault.meta.json`.
    pub fn setup_recovery_passphrase(&self, passphrase: &str) -> Result<u32, VaultError> {
        if passphrase.trim().len() < 8 {
            return Err(VaultError::Key(keys::KeyError::PassphraseInvalid));
        }
        let inner = self.inner.lock().map_err(|_| VaultError::InvalidState)?;
        if inner.state != VaultState::Unlocked {
            return Err(VaultError::Locked);
        }
        let runtime = inner.runtime.as_ref().ok_or(VaultError::Locked)?;
        let version = runtime.store.key_version();
        let params = keys::KdfParams::generate()?;
        let wrapped = keys::wrap_master_key_with_passphrase(&runtime.master, passphrase, &params)?;
        let wrapped_str = wrapped
            .get("wrapped")
            .and_then(Value::as_str)
            .ok_or(VaultError::Key(keys::KeyError::MalformedKeychainPayload))?
            .to_owned();
        keys::PassphraseVaultMeta {
            key_version: version,
            kdf: params,
            wrapped: wrapped_str,
        }
        .save(&inner.path)?;
        Ok(version)
    }

    /// Unlock a locked vault using its Argon2id recovery passphrase metadata.
    /// Fails closed on wrong passphrase or missing metadata; never degrades.
    pub fn unlock_with_passphrase(&self, passphrase: &str) -> Result<(), VaultError> {
        let mut inner = self.inner.lock().map_err(|_| VaultError::InvalidState)?;
        if inner.state == VaultState::Unlocked {
            return Ok(());
        }
        inner.state = VaultState::Unlocking;
        inner.error = None;
        let db_path = inner.path.clone();
        let outcome = (|| -> Result<VaultRuntime, VaultError> {
            let allow_create = match std::fs::metadata(&db_path) {
                Ok(_) => false,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => true,
                Err(error) => return Err(VaultError::Io(error.to_string())),
            };
            let source = KeySource::Passphrase { secret: passphrase.to_owned() };
            let (master, _) = keys::load_or_create_master_key_at(&source, allow_create, Some(&db_path))?;
            let subkeys = keys::derive_subkeys(&master)?;
            let store = VaultStore::open(&db_path, &subkeys.db)?;
            Ok(VaultRuntime { subkeys, store, master })
        })();
        match outcome {
            Ok(runtime) => {
                inner.runtime = Some(runtime);
                inner.state = VaultState::Unlocked;
                inner.idle_locked = false;
                inner.last_activity = Instant::now();
                Ok(())
            }
            Err(error) => {
                inner.state = VaultState::Error;
                inner.error = Some(sanitize_error(&error));
                Err(error)
            }
        }
    }

    /// Rotate the Local Vault Master Key: derives fresh subkeys, re-encrypts
    /// all sealed rows + re-keys SQLCipher (`PRAGMA rekey`), updates persisted
    /// key storage (Keychain / passphrase metadata), and zeroizes the old keys.
    pub fn rotate_key(&self, passphrase: Option<&str>) -> Result<u32, VaultError> {
        let mut inner = self.inner.lock().map_err(|_| VaultError::InvalidState)?;
        if inner.state != VaultState::Unlocked {
            return Err(VaultError::Locked);
        }
        let db_path = inner.path.clone();
        let runtime = inner.runtime.as_mut().ok_or(VaultError::Locked)?;
        let new_master = crypto::SymmetricKey::random()?;
        let new_subkeys = keys::derive_subkeys(&new_master)?;
        let new_version = runtime.store.key_version().saturating_add(1);
        runtime.store.rotate_keys(&runtime.subkeys, &new_subkeys, new_version)?;
        if matches!(self.key_source, KeySource::Keychain) {
            keys::store_keychain_master_key_at(&new_master, Some(&db_path))?;
        }
        if let Some(secret) = passphrase.filter(|s| !s.trim().is_empty()) {
            let params = keys::KdfParams::generate()?;
            let wrapped = keys::wrap_master_key_with_passphrase(&new_master, secret, &params)?;
            let wrapped_str = wrapped
                .get("wrapped")
                .and_then(Value::as_str)
                .ok_or(VaultError::Key(keys::KeyError::MalformedKeychainPayload))?
                .to_owned();
            keys::PassphraseVaultMeta {
                key_version: new_version,
                kdf: params,
                wrapped: wrapped_str,
            }
            .save(&db_path)?;
        }
        runtime.master = new_master;
        runtime.subkeys = new_subkeys;
        inner.last_activity = Instant::now();
        Ok(new_version)
    }

    /// Create an authenticated K_BACKUP-encrypted backup of the SQLCipher DB.
    pub fn create_backup(&self, dest_path: &std::path::Path) -> Result<backup::BackupResult, VaultError> {
        let mut inner = self.inner.lock().map_err(|_| VaultError::InvalidState)?;
        if inner.state != VaultState::Unlocked {
            return Err(VaultError::Locked);
        }
        let runtime = inner.runtime.as_mut().ok_or(VaultError::Locked)?;
        let key = runtime.subkeys.backup.clone();
        let result = backup::create_encrypted_backup(&mut runtime.store, &key, dest_path)?;
        inner.last_activity = Instant::now();
        Ok(result)
    }

    /// Restore an authenticated backup into this vault while unlocked (closes
    /// handle, verifies backup + SQLCipher key, swaps DB, reopens cleanly).
    pub fn restore_backup(&self, backup_path: &std::path::Path) -> Result<(), VaultError> {
        let mut inner = self.inner.lock().map_err(|_| VaultError::InvalidState)?;
        if inner.state != VaultState::Unlocked {
            return Err(VaultError::Locked);
        }
        let db_path = inner.path.clone();
        let runtime = inner.runtime.take().ok_or(VaultError::Locked)?;
        let master = runtime.master.clone();
        let subkeys = runtime.subkeys.clone();
        drop(runtime);
        let outcome = backup::restore_encrypted_backup(backup_path, &db_path, &subkeys.backup, &subkeys.db)
            .and_then(|()| VaultStore::open(&db_path, &subkeys.db));
        match outcome {
            Ok(store) => {
                inner.runtime = Some(VaultRuntime { subkeys, store, master });
                inner.state = VaultState::Unlocked;
                inner.last_activity = Instant::now();
                Ok(())
            }
            Err(error) => {
                // Reopen previous DB if possible so vault stays consistent.
                if let Ok(store) = VaultStore::open(&db_path, &subkeys.db) {
                    inner.runtime = Some(VaultRuntime { subkeys, store, master });
                    inner.state = VaultState::Unlocked;
                } else {
                    inner.state = VaultState::Error;
                    inner.error = Some(sanitize_error(&error));
                }
                Err(error)
            }
        }
    }

    /// Auto-lock check: invoked periodically by the host loop.
    pub fn tick(&self) {
        let should_lock = {
            let Ok(inner) = self.inner.lock() else { return };
            if inner.state != VaultState::Unlocked {
                return;
            }
            inner
                .idle_lock_secs
                .is_some_and(|secs| inner.last_activity.elapsed().as_secs() >= secs)
        };
        if should_lock {
            let _ = self.lock();
            if let Ok(mut inner) = self.inner.lock() {
                inner.idle_locked = true;
            }
        }
    }

    pub fn is_idle_locked(&self) -> bool {
        self.inner.lock().map(|inner| inner.idle_locked).unwrap_or(false)
    }

    pub fn configure_idle_lock(&self, secs: Option<u64>) -> Result<(), VaultError> {
        let mut inner = self.inner.lock().map_err(|_| VaultError::InvalidState)?;
        inner.idle_lock_secs = secs;
        Ok(())
    }

    /// JSON status for the host `vault.status` method. Contains no secrets.
    pub fn status(&self) -> Value {
        let inner = self.inner.lock().ok();
        let (state, error, idle) = inner
            .as_ref()
            .map(|inner| {
                (
                    inner.state,
                    inner.error.clone(),
                    inner.idle_lock_secs,
                )
            })
            .unwrap_or((VaultState::Error, Some("vault lock poisoned".to_string()), None));
        let cipher_version = inner
            .as_ref()
            .and_then(|inner| inner.runtime.as_ref())
            .and_then(|runtime| runtime.store.cipher_version().ok());
        let store_path = inner
            .as_ref()
            .and_then(|inner| inner.runtime.as_ref())
            .map(|runtime| runtime.store.path().display().to_string());
        let key_version = inner
            .as_ref()
            .and_then(|inner| inner.runtime.as_ref())
            .map(|runtime| runtime.store.key_version());
        let current_path = inner
            .as_ref()
            .map(|inner| inner.path.clone())
            .unwrap_or_else(|| crate::store::configured_vault_dir().join("vault.db"));
        let has_recovery_passphrase = keys::PassphraseVaultMeta::meta_path(&current_path).is_file();
        json!({
            "state": state.as_str(),
            "error": error,
            "idleLockSecs": idle,
            "cipherVersion": cipher_version,
            "keyVersion": key_version,
            "hasRecoveryPassphrase": has_recovery_passphrase,
            "storePath": store_path.or_else(|| Some(current_path.display().to_string())),
            "keychainService": keys::KEYCHAIN_SERVICE,
            "diskEncryption": disk::detect().to_json(),
        })
    }
}

fn copy_dir_recursive(src: &std::path::Path, dst: &std::path::Path) -> Result<(), VaultError> {
    std::fs::create_dir_all(dst).map_err(|e| VaultError::Io(e.to_string()))?;
    for entry in std::fs::read_dir(src).map_err(|e| VaultError::Io(e.to_string()))? {
        let entry = entry.map_err(|e| VaultError::Io(e.to_string()))?;
        let ty = entry.file_type().map_err(|e| VaultError::Io(e.to_string()))?;
        if ty.is_symlink() {
            continue;
        }
        let target = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_recursive(&entry.path(), &target)?;
        } else if ty.is_file() && !target.exists() {
            std::fs::copy(entry.path(), &target).map_err(|e| VaultError::Io(e.to_string()))?;
        }
    }
    Ok(())
}

/// Strip any accidental secret-looking content out of error strings that may
/// reach logs. Key material is never placed into errors by construction, but
/// defense in depth is cheap here.
fn sanitize_error(error: &VaultError) -> String {
    let text = error.to_string();
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// Shared handle used across host modules.
pub type SharedVault = Arc<Vault>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::keys::KeySource;
    use tempfile::tempdir;

    fn test_vault(dir: &std::path::Path) -> Vault {
        Vault::new(
            dir.join("vault.db"),
            KeySource::Ephemeral { key: crypto::SymmetricKey::random().unwrap() },
        )
    }

    #[test]
    fn starts_locked_and_requires_unlock() {
        let dir = tempdir().unwrap();
        let vault = test_vault(dir.path());
        assert_eq!(vault.state(), VaultState::Locked);
        let error = vault.with_store(|_store| Ok(())).unwrap_err();
        assert!(matches!(error, VaultError::Locked));
    }

    #[test]
    fn unlock_lock_cycle() {
        let dir = tempdir().unwrap();
        let vault = test_vault(dir.path());
        vault.unlock().unwrap();
        assert_eq!(vault.state(), VaultState::Unlocked);
        vault.with_store(|store| store.meta_set("k", "v")).unwrap();
        vault.lock().unwrap();
        assert_eq!(vault.state(), VaultState::Locked);
        assert!(vault.with_store(|_store| Ok(())).is_err());
    }

    #[test]
    fn data_survives_relock() {
        let dir = tempdir().unwrap();
        let vault = test_vault(dir.path());
        vault.unlock().unwrap();
        vault.with_store(|store| store.meta_set("k", "v")).unwrap();
        vault.lock().unwrap();
        vault.unlock().unwrap();
        let value = vault.with_store(|store| store.meta_get("k")).unwrap().unwrap();
        assert_eq!(value, "v");
    }

    #[test]
    fn idle_lock_fires() {
        let dir = tempdir().unwrap();
        let vault = test_vault(dir.path());
        vault.unlock().unwrap();
        vault.configure_idle_lock(Some(0)).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        vault.tick();
        assert_eq!(vault.state(), VaultState::Locked);
    }

    #[test]
    fn background_access_does_not_prevent_idle_lock() {
        let dir = tempdir().unwrap();
        let vault = test_vault(dir.path());
        vault.unlock().unwrap();
        vault.configure_idle_lock(Some(1)).unwrap();
        vault.inner.lock().unwrap().last_activity = Instant::now() - std::time::Duration::from_secs(2);
        vault.with_store_background(|store| store.meta_get("sync.enabled")).unwrap();
        vault.tick();
        assert_eq!(vault.state(), VaultState::Locked);
        assert!(vault.with_store_background(|_| Ok(())).is_err());

        vault.unlock().unwrap();
        vault.inner.lock().unwrap().last_activity = Instant::now() - std::time::Duration::from_secs(2);
        vault.with_store(|store| store.meta_get("sync.enabled")).unwrap();
        vault.tick();
        assert_eq!(vault.state(), VaultState::Unlocked);
    }

    #[test]
    fn relocate_moves_encrypted_vault_without_losing_data() {
        let src_dir = tempdir().unwrap();
        let dst_dir = tempdir().unwrap();
        let vault = test_vault(src_dir.path());
        vault.unlock().unwrap();
        vault.with_store(|store| store.meta_set("migrated", "yes-v2")).unwrap();

        let moved_path = vault.relocate_to_dir(dst_dir.path()).unwrap();
        assert!(moved_path.is_file());
        assert!(!src_dir.path().join("vault.db").exists());
        assert_eq!(vault.state(), VaultState::Unlocked);
        let value = vault
            .with_store(|store| store.meta_get("migrated"))
            .unwrap()
            .unwrap();
        assert_eq!(value, "yes-v2");
    }
}
