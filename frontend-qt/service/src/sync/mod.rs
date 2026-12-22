//! MIPO Sync Protocol v1 (MSP v1) — client-side sync engine.
//!
//! Architecture: Local-First + Trusted Server + Bidirectional Event Sync.
//! - Business writes are committed to the encrypted local vault together with
//!   their outbox event in one SQLite transaction.
//! - This engine drains the outbox (`push`), pulls remote events into the
//!   inbox and applies them atomically (`pull`), then acknowledges.
//! - Memory payloads are sealed with K_MEMORY before touching the local
//!   mirror; outbox payloads are sealed with K_EVENT.
//! - All transport is TLS (rustls); the server is a *trusted* server and
//!   receives normalized plaintext for storage — device keys never leave the
//!   vault.

pub mod events;
pub mod files;
pub mod host_handlers;
pub mod local_mcp;
pub mod local_ops;
pub mod task_watcher;
pub mod via_sync;
#[cfg(test)]
mod e2e_tests;

use crate::api::MemoryClient;
use crate::vault::crypto::{SymmetricKey, seal_random, open_sealed};
use crate::vault::keys::{base64_decode, base64_encode};
use crate::vault::store::{now_ms, InboxEvent};
use crate::vault::{SharedVault, VaultError};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock, TryLockError};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use zeroize::Zeroize;

pub const SCHEMA_VERSION: i64 = 1;
/// Page sizes for bidirectional sync (full wire speed; PUSH_BATCH stays at 20
/// so large encrypted records always stay safely inside the backend body cap).
pub const PULL_LIMIT: i64 = 100;
pub const PUSH_BATCH: usize = 20;
pub const SNAPSHOT_PAGE_LIMIT: i64 = 100;
pub const DELTA_BATCH_SIZE: usize = 25;

/// Idle heartbeat interval (120s): only sends a ~120-byte parity digest (~1 B/s).
const IDLE_POLL_MS: u64 = 120_000;
#[allow(dead_code)]
const ERROR_BACKOFF_MS: u64 = 12_000;
const DEVICE_SEQ_GAP_SLEEP_MS: u64 = 500;
/// Delayed silent verification window after login (3–7s jittered) so login
/// finishes instantaneously without blocking UI startup.
const LOGIN_SILENT_DELAY_MIN_MS: i64 = 3_000;
const LOGIN_SILENT_JITTER_MS: u64 = 4_000;
/// First 16 KiB of a sync burst run with 0ms delay when opt-in pacing is enabled.
const BURST_ALLOWANCE_BYTES: usize = 16 * 1024;
const MIN_PACE_DELAY_MS: u64 = 150;
const MAX_PACE_DELAY_MS: u64 = 2_500;

#[derive(Default)]
struct WakeState {
    immediate_seq: u64,
    silent_check_at_ms: Option<i64>,
}

static SYNC_WAKE: OnceLock<Arc<(Mutex<WakeState>, Condvar)>> = OnceLock::new();
static ENROLLED_SESSION: OnceLock<Mutex<Option<String>>> = OnceLock::new();

fn sync_wake() -> &'static Arc<(Mutex<WakeState>, Condvar)> {
    SYNC_WAKE.get_or_init(|| Arc::new((Mutex::new(WakeState::default()), Condvar::new())))
}

fn enrolled_session_cache() -> &'static Mutex<Option<String>> {
    ENROLLED_SESSION.get_or_init(|| Mutex::new(None))
}

/// Clear the cached session enrollment (called on sign-in, sign-out, or auth mismatch).
pub fn clear_enrollment_cache() {
    if let Ok(mut guard) = enrolled_session_cache().lock() {
        *guard = None;
    }
}

/// Immediately wake the background sync thread so local writes are pushed
/// asynchronously to the online server without waiting for the periodic tick.
pub fn notify_sync_engine() {
    let pair = sync_wake();
    if let Ok(mut state) = pair.0.lock() {
        state.immediate_seq = state.immediate_seq.wrapping_add(1);
        state.silent_check_at_ms = None;
        pair.1.notify_all();
    }
}

/// Schedule a delayed, jittered (15–30s) silent background parity check after
/// login/restore so login itself is never slowed down and multiple clients do
/// not stampede a 1 Mbps server simultaneously.
pub fn schedule_silent_login_sync() {
    let jitter = crate::vault::crypto::random_bytes(8)
        .map(|b| u64::from_le_bytes(b.try_into().unwrap_or([0; 8])) % LOGIN_SILENT_JITTER_MS)
        .unwrap_or(5_000) as i64;
    let target = now_ms().saturating_add(LOGIN_SILENT_DELAY_MIN_MS + jitter);
    let pair = sync_wake();
    if let Ok(mut state) = pair.0.lock() {
        let replace = state
            .silent_check_at_ms
            .is_none_or(|existing| target < existing);
        if replace {
            state.silent_check_at_ms = Some(target);
        }
        pair.1.notify_all();
    }
}

fn wait_for_next_cycle(max_wait: Duration, last_seen: &mut u64, stop: &AtomicBool) {
    let pair = sync_wake();
    let Ok(mut guard) = pair.0.lock() else {
        thread::sleep(max_wait);
        return;
    };
    let deadline_ms = now_ms().saturating_add(max_wait.as_millis().min(i64::MAX as u128) as i64);
    loop {
        if stop.load(Ordering::SeqCst) {
            return;
        }
        if guard.immediate_seq != *last_seen {
            *last_seen = guard.immediate_seq;
            guard.silent_check_at_ms = None;
            return;
        }
        let now = now_ms();
        if let Some(silent_at) = guard.silent_check_at_ms
            && now >= silent_at
        {
            guard.silent_check_at_ms = None;
            return;
        }
        let effective_deadline = match guard.silent_check_at_ms {
            Some(silent_at) => deadline_ms.min(silent_at),
            None => deadline_ms,
        };
        let remaining_ms = effective_deadline.saturating_sub(now);
        if remaining_ms <= 0 {
            return;
        }
        match pair.1.wait_timeout(guard, Duration::from_millis(remaining_ms as u64)) {
            Ok((after, _)) => guard = after,
            Err(_) => return,
        }
    }
}

/// Optional client-side bandwidth pacer for multi-page background sync transfers.
/// Unthrottled by default (0ms delay / full wire speed). Set `MIPO_SYNC_MAX_KBPS`
/// explicitly only when deploying on a severely constrained uplink.
pub(crate) struct BandwidthPacer {
    max_bytes_per_sec: Option<u64>,
    total_bytes: usize,
}

impl BandwidthPacer {
    pub(crate) fn new() -> Self {
        let rate = std::env::var("MIPO_SYNC_MAX_KBPS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .filter(|&kbps| kbps >= 16)
            .map(|kbps| (kbps * 1024) / 8);
        Self {
            max_bytes_per_sec: rate,
            total_bytes: 0,
        }
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn with_rate(max_bytes_per_sec: u64) -> Self {
        Self {
            max_bytes_per_sec: Some(max_bytes_per_sec.max(2048)),
            total_bytes: 0,
        }
    }

    pub(crate) fn record_and_delay_ms(&mut self, bytes: usize, more_following: bool) -> u64 {
        self.total_bytes = self.total_bytes.saturating_add(bytes);
        let Some(max_bytes_per_sec) = self.max_bytes_per_sec else {
            return 0;
        };
        if !more_following || self.total_bytes <= BURST_ALLOWANCE_BYTES {
            return 0;
        }
        let raw_ms = (bytes as u64).saturating_mul(1_000) / max_bytes_per_sec;
        raw_ms.clamp(MIN_PACE_DELAY_MS, MAX_PACE_DELAY_MS)
    }

    pub(crate) fn pace_if_needed(&mut self, bytes: usize, more_following: bool) {
        let delay = self.record_and_delay_ms(bytes, more_following);
        if delay > 0 && std::env::var("MIPO_SYNC_NO_PACE").as_deref() != Ok("1") {
            thread::sleep(Duration::from_millis(delay));
        }
    }
}

/// Per-call context resolved from the signed-in memory client.
#[derive(Clone)]
pub struct SyncContext {
    pub http: reqwest::blocking::Client,
    pub server: String,
    pub session_token: String,
    pub account_id: String,
    pub device_id: String,
    pub device_name: String,
}

#[derive(Debug)]
pub struct EngineError {
    pub code: String,
    pub message: String,
}

impl EngineError {
    pub(crate) fn new(code: &str, message: impl Into<String>) -> Self {
        Self { code: code.to_string(), message: message.into() }
    }
}

impl std::fmt::Display for EngineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

// ------------------------------------------------------------ payload seal --

const EVENT_PAYLOAD_CONTEXT: &[u8] = b"mipo/vault/v1/event-payload";
const DEVICE_PRIVATE_CONTEXT: &[u8] = b"mipo/vault/v1/device-private";

/// Seal an outbox payload string with K_EVENT (`enc1:<base64>`).
pub fn seal_payload(key: &SymmetricKey, payload: &str) -> Result<String, VaultError> {
    let sealed = seal_random(key, payload.as_bytes(), EVENT_PAYLOAD_CONTEXT)?;
    Ok(format!("enc1:{}", base64_encode(&sealed)))
}

/// Unseal an outbox/inbox payload string produced by [`seal_payload`].
pub fn open_payload(key: &SymmetricKey, stored: &str) -> Result<Value, VaultError> {
    let text = stored.strip_prefix("enc1:").ok_or_else(|| VaultError::Crypto(crate::vault::crypto::CryptoError::Malformed))?;
    let bytes = base64_decode(text).ok_or_else(|| VaultError::Crypto(crate::vault::crypto::CryptoError::Malformed))?;
    let opened = open_sealed(key, &bytes, EVENT_PAYLOAD_CONTEXT)?;
    serde_json::from_slice(&opened).map_err(|error| VaultError::Sqlite(error.to_string()))
}

fn decode_inbox_payload(key: &SymmetricKey, stored: &str) -> Result<Value, EngineError> {
    let value = if stored.starts_with("enc1:") {
        open_payload(key, stored).map_err(to_engine_error)?
    } else {
        serde_json::from_str(stored).map_err(|_| EngineError::new("SYNC_PAYLOAD_INVALID", "Inbox payload is not valid JSON"))?
    };
    if !value.is_object() {
        return Err(EngineError::new("SYNC_PAYLOAD_INVALID", "Inbox payload must be an object"));
    }
    Ok(value)
}

fn bind_inbox_account(payload: &mut Value, account_id: &str) -> Result<(), EngineError> {
    if payload.get("account_id").is_some_and(|value| value.as_str() != Some(account_id)) {
        return Err(EngineError::new("SYNC_ACCOUNT_MISMATCH", "Inbox event belongs to a different account"));
    }
    payload["account_id"] = json!(account_id);
    Ok(())
}

// -------------------------------------------------------------- device keys --

fn load_device_key_row(vault: &SharedVault, row_key: &str) -> Result<Option<(String, SigningKey)>, EngineError> {
    let existing = vault
        .with_store_background(|store| store.device_keys_get(row_key))
        .map_err(to_engine_error)?;
    let Some((public_hex, sealed_private)) = existing else {
        return Ok(None);
    };
    let event_key = vault.event_key().map_err(to_engine_error)?;
    let seed_bytes = crate::vault::keys::open_secret(
        &event_key,
        &sealed_private,
        std::str::from_utf8(DEVICE_PRIVATE_CONTEXT).unwrap_or("device"),
    )
    .map_err(|error| to_engine_error(error.into()))?;
    let mut seed = [0_u8; 32];
    if seed_bytes.len() != 32 {
        return Err(EngineError::new("VAULT_DEVICE_KEY_INVALID", "device key length invalid"));
    }
    seed.copy_from_slice(&seed_bytes);
    let signing = SigningKey::from_bytes(&seed);
    seed.zeroize();
    Ok(Some((public_hex, signing)))
}

fn save_device_key_row(
    vault: &SharedVault,
    row_key: &str,
    public_hex: &str,
    signing: &SigningKey,
) -> Result<(), EngineError> {
    let event_key = vault.event_key().map_err(to_engine_error)?;
    let sealed = crate::vault::keys::seal_secret(
        &event_key,
        signing.to_bytes().as_slice(),
        std::str::from_utf8(DEVICE_PRIVATE_CONTEXT).unwrap_or("device"),
    )
    .map_err(|error| to_engine_error(error.into()))?;
    vault
        .with_store_background(|store| store.device_keys_put(row_key, public_hex, &sealed))
        .map_err(to_engine_error)
}

pub(crate) fn ensure_device_keys(vault: &SharedVault) -> Result<(String, SigningKey), EngineError> {
    let row_key = device_row_key(vault);
    if let Some(found) = load_device_key_row(vault, &row_key)? {
        return Ok(found);
    }
    // Inherit an existing machine device key from sibling vault DBs (`vault.db`,
    // `vault-local.db`, etc.) before generating a fresh keypair so switching accounts
    // or upgrading never triggers `DEVICE_KEY_MISMATCH`.
    if let Some((public_hex, mut seed_vec)) = vault.sibling_device_keys().into_iter().next()
        && seed_vec.len() == 32
    {
        let mut seed = [0_u8; 32];
        seed.copy_from_slice(&seed_vec);
        seed_vec.zeroize();
        let signing = SigningKey::from_bytes(&seed);
        seed.zeroize();
        let derived_pub = crate::vault::keys::encode_hex(signing.verifying_key().as_bytes());
        if derived_pub.eq_ignore_ascii_case(&public_hex) {
            save_device_key_row(vault, &row_key, &derived_pub, &signing)?;
            return Ok((derived_pub, signing));
        }
    }
    // Generate a new Ed25519 device keypair.
    let signing = SigningKey::generate(&mut rand_core::OsRng);
    let public_hex = crate::vault::keys::encode_hex(signing.verifying_key().as_bytes());
    save_device_key_row(vault, &row_key, &public_hex, &signing)?;
    Ok((public_hex, signing))
}

fn enrolled_device_meta_key(ctx: &SyncContext) -> String {
    use sha2::{Digest, Sha256};
    let srv_hash = crate::vault::keys::encode_hex(&Sha256::digest(ctx.server.trim().as_bytes()));
    format!("sync.enrolled_device_id.{}.{}", &srv_hash[..12], ctx.account_id)
}

/// Canonical vault for device enrollment identity (`device_keys` + `sync.enrolled_device_id.*`).
/// Anchors ALL device identity state in machine-universal `vault-local.db` whenever a
/// per-account `vault-acct-*.db` is active so pre-`account.restore` (`vault-local.db`) and
/// post-`account.restore` (`vault-acct-*.db`) ALWAYS use the exact same enrolled `device_id`
/// and Ed25519 keypair, preventing `DEVICE_SESSION_MISMATCH`.
fn canonical_device_vault(vault: &SharedVault) -> SharedVault {
    vault
        .ensure_local_universal_vault()
        .unwrap_or_else(|| Arc::clone(vault))
}

fn friendly_sync_server_error(code: &str, value: &Value) -> String {
    let raw_msg = value
        .get("error")
        .and_then(|e| e.get("message"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    match code {
        "DEVICE_SESSION_MISMATCH" => {
            "当前登录会话已绑定旧设备密钥，请退出并重新登录该账号后再试".to_owned()
        }
        "DEVICE_KEY_MISMATCH" => {
            "本机设备同步密钥与云端记录不一致，请重新登录账号或重试同步".to_owned()
        }
        "DEVICE_REVOKED" => {
            "当前设备的同步权限已被吊销，请重新登录账号以重新授权".to_owned()
        }
        _ if !raw_msg.is_empty() => raw_msg.to_owned(),
        _ => value.to_string(),
    }
}

/// Ensures this machine has an Ed25519 keypair enrolled with the sync server for the
/// current session, returning `(public_key_hex, signing_key, effective_ctx)`.
///
/// Always stores/reads device enrollment identity from `canonical_device_vault(vault)`
/// (`vault-local.db`) so vault switches (`vault-local.db` <-> `vault-acct-*.db`) never
/// diverge and trigger `DEVICE_SESSION_MISMATCH`.
///
/// Self-heals `DEVICE_KEY_MISMATCH` (409), `DEVICE_REVOKED` (403),
/// `DEVICE_KEY_ALREADY_REGISTERED` (403), and `DEVICE_SESSION_MISMATCH` (403):
/// 1. On `DEVICE_SESSION_MISMATCH`, scans sibling vaults for any already-bound
///    `(device_id, keypair)` (including base `ctx.device_id` and rotated IDs) and adopts it.
/// 2. On `DEVICE_KEY_MISMATCH`, first tries recovering any matching Ed25519 key from
///    sibling vaults (`vault.db`, `vault.db.legacy.bak`, `vault-local.db`, `vault-acct-*.db`).
/// 3. If the old private key is genuinely unavailable (e.g. reinstall/reset/revoked),
///    generates a fresh Ed25519 keypair + collision-free rotated `device_id`
///    (`<base>-k<pub10>`), enrolls it cleanly, and persists both in `canonical_device_vault`.
pub(crate) fn ensure_device_session(
    vault: &SharedVault,
    ctx: &SyncContext,
) -> Result<(String, SigningKey, SyncContext), EngineError> {
    let key_vault = canonical_device_vault(vault);
    let meta_key = enrolled_device_meta_key(ctx);
    let mut persisted_device_id = key_vault
        .with_store_background(|store| store.meta_get(&meta_key))
        .ok()
        .flatten()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());

    // Migrate any persisted rotated session from a sibling `vault-acct-*.db` into `key_vault`.
    if persisted_device_id.is_none()
        && let Some((sib_dev_id, sib_pub, mut sib_seed_vec)) = key_vault
            .sibling_enrolled_device_sessions(&meta_key)
            .into_iter()
            .next()
        && sib_seed_vec.len() == 32
    {
        let mut seed = [0_u8; 32];
        seed.copy_from_slice(&sib_seed_vec);
        sib_seed_vec.zeroize();
        let sib_signing = SigningKey::from_bytes(&seed);
        seed.zeroize();
        let verified_pub = crate::vault::keys::encode_hex(sib_signing.verifying_key().as_bytes());
        if verified_pub.eq_ignore_ascii_case(&sib_pub) {
            let _ = save_device_key_row(&key_vault, &sib_dev_id, &verified_pub, &sib_signing);
            let _ = key_vault.with_store_background(|store| store.meta_set(&meta_key, &sib_dev_id));
            persisted_device_id = Some(sib_dev_id);
        }
    }

    let mut eff_ctx = ctx.clone();
    let (mut public_hex, mut signing) = if let Some(ref custom_id) = persisted_device_id {
        eff_ctx.device_id = custom_id.clone();
        if let Some(pair) = load_device_key_row(&key_vault, custom_id)? {
            pair
        } else {
            ensure_device_keys(&key_vault)?
        }
    } else {
        ensure_device_keys(&key_vault)?
    };

    match ensure_enrolled(&eff_ctx, &public_hex, &signing) {
        Ok(()) => return Ok((public_hex, signing, eff_ctx)),
        Err(err) if err.code == "DEVICE_SESSION_MISMATCH" => {
            // Recovery C: the current session token is already bound on the server to
            // another `(device_id, keypair)` from this machine (e.g. a sibling vault or
            // the base machine `device_id`). Probe all locally held identities to match it.
            let mut candidates: Vec<(String, SigningKey, String)> = Vec::new();
            if persisted_device_id.is_some()
                && let Ok((base_pub, base_sign)) = ensure_device_keys(&key_vault)
            {
                candidates.push((ctx.device_id.clone(), base_sign, base_pub));
            }
            for (sib_dev_id, _, mut sib_seed_vec) in key_vault.sibling_enrolled_device_sessions(&meta_key) {
                if sib_seed_vec.len() == 32 {
                    let mut seed = [0_u8; 32];
                    seed.copy_from_slice(&sib_seed_vec);
                    sib_seed_vec.zeroize();
                    let s = SigningKey::from_bytes(&seed);
                    seed.zeroize();
                    let p = crate::vault::keys::encode_hex(s.verifying_key().as_bytes());
                    candidates.push((sib_dev_id, s, p));
                }
            }
            for (_, mut sib_seed_vec) in key_vault.sibling_device_keys() {
                if sib_seed_vec.len() == 32 {
                    let mut seed = [0_u8; 32];
                    seed.copy_from_slice(&sib_seed_vec);
                    sib_seed_vec.zeroize();
                    let s = SigningKey::from_bytes(&seed);
                    seed.zeroize();
                    let p = crate::vault::keys::encode_hex(s.verifying_key().as_bytes());
                    candidates.push((ctx.device_id.clone(), s, p));
                }
            }
            for (cand_dev_id, cand_signing, cand_pub) in candidates {
                let mut cand_ctx = ctx.clone();
                cand_ctx.device_id = cand_dev_id.clone();
                if ensure_enrolled(&cand_ctx, &cand_pub, &cand_signing).is_ok() {
                    if cand_dev_id == ctx.device_id {
                        let _ = save_device_key_row(
                            &key_vault,
                            &device_row_key(&key_vault),
                            &cand_pub,
                            &cand_signing,
                        );
                        let _ = key_vault.with_store_background(|store| store.meta_set(&meta_key, ""));
                    } else {
                        let _ = save_device_key_row(&key_vault, &cand_dev_id, &cand_pub, &cand_signing);
                        let _ = key_vault.with_store_background(|store| store.meta_set(&meta_key, &cand_dev_id));
                    }
                    return Ok((cand_pub, cand_signing, cand_ctx));
                }
            }
            return Err(err);
        }
        Err(err)
            if matches!(
                err.code.as_str(),
                "DEVICE_KEY_MISMATCH"
                    | "DEVICE_REVOKED"
                    | "DEVICE_KEY_ALREADY_REGISTERED"
            ) =>
        {
            // Recovery A: on key mismatch against the base device_id, check sibling vaults
            // for the previously enrolled Ed25519 key and adopt it transparently.
            if err.code == "DEVICE_KEY_MISMATCH" && persisted_device_id.is_none() {
                for (cand_pub, mut cand_seed_vec) in key_vault.sibling_device_keys() {
                    if cand_pub.eq_ignore_ascii_case(&public_hex) || cand_seed_vec.len() != 32 {
                        cand_seed_vec.zeroize();
                        continue;
                    }
                    let mut seed = [0_u8; 32];
                    seed.copy_from_slice(&cand_seed_vec);
                    cand_seed_vec.zeroize();
                    let cand_signing = SigningKey::from_bytes(&seed);
                    seed.zeroize();
                    let verified_pub =
                        crate::vault::keys::encode_hex(cand_signing.verifying_key().as_bytes());
                    if ensure_enrolled(&eff_ctx, &verified_pub, &cand_signing).is_ok() {
                        let _ = save_device_key_row(
                            &key_vault,
                            &device_row_key(&key_vault),
                            &verified_pub,
                            &cand_signing,
                        );
                        return Ok((verified_pub, cand_signing, eff_ctx));
                    }
                }
            }

            // Recovery B: old private key is lost or device was revoked — rotate to a
            // fresh keypair + collision-free device_id so cloud sync self-heals immediately.
            let new_signing = SigningKey::generate(&mut rand_core::OsRng);
            let new_pub = crate::vault::keys::encode_hex(new_signing.verifying_key().as_bytes());
            let base_prefix: String = ctx
                .device_id
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                .take(56)
                .collect();
            let base_clean = if base_prefix.is_empty() {
                "device".to_owned()
            } else {
                base_prefix
            };
            let rotated_id = format!("{base_clean}-k{}", &new_pub[..10]);
            let mut rotated_ctx = ctx.clone();
            rotated_ctx.device_id = rotated_id.clone();
            ensure_enrolled(&rotated_ctx, &new_pub, &new_signing)?;
            save_device_key_row(&key_vault, &rotated_id, &new_pub, &new_signing)?;
            let _ = key_vault.with_store_background(|store| store.meta_set(&meta_key, &rotated_id));
            public_hex = new_pub;
            signing = new_signing;
            eff_ctx = rotated_ctx;
            return Ok((public_hex, signing, eff_ctx));
        }
        Err(err) => return Err(err),
    }
}

fn device_row_key(vault: &SharedVault) -> String {
    // Row key is account-independent: a vault holds one device identity.
    let _ = vault;
    "device-identity".to_string()
}

fn event_signature_digest(event: &Value, device_id: &str) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(b"mipo-msync-event-v2\0");
    let base = event["base_revision"].as_i64().map_or_else(|| "null".to_string(), |v| v.to_string());
    let local = event["local_revision"].as_i64().unwrap_or(1).to_string();
    let seq = event["device_seq"].as_i64().unwrap_or_default().to_string();
    let schema = event["schema_version"].as_i64().unwrap_or(1).to_string();
    for field in [event["event_id"].as_str().unwrap_or_default(), device_id,
        event["entity_type"].as_str().unwrap_or_default(), event["entity_id"].as_str().unwrap_or_default(),
        event["operation"].as_str().unwrap_or_default(), base.as_str(), local.as_str(), seq.as_str(),
        schema.as_str(), event["payload_hash"].as_str().unwrap_or_default()] {
        hasher.update((field.len() as u64).to_be_bytes());
        hasher.update(field.as_bytes());
    }
    hasher.finalize().into()
}

pub(crate) fn sign_event(signing: &SigningKey, device_id: &str, event: &Value) -> String {
    let digest = event_signature_digest(event, device_id);
    let signature: Signature = signing.sign(&digest);
    crate::vault::keys::encode_hex(&signature.to_bytes())
}

pub(crate) fn payload_hash_hex(canonical_payload: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(canonical_payload.as_bytes());
    crate::vault::keys::encode_hex(&hasher.finalize())
}

pub(crate) fn to_engine_error(error: VaultError) -> EngineError {
    EngineError::new("VAULT_ERROR", error.to_string())
}

// ------------------------------------------------------------------ engine --

pub struct SyncEngine {
    vault: SharedVault,
    client: Arc<Mutex<MemoryClient>>,
    stop: Arc<AtomicBool>,
    handle: Mutex<Option<JoinHandle<()>>>,
}

impl SyncEngine {
    pub fn spawn(vault: SharedVault, client: Arc<Mutex<MemoryClient>>) -> Arc<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let engine = Arc::new(Self {
            vault,
            client,
            stop: stop.clone(),
            handle: Mutex::new(None),
        });
        let engine_for_thread = engine.clone();
        let handle = thread::Builder::new()
            .name("mipo-sync-engine".to_string())
            .spawn(move || engine_for_thread.run(stop))
            .ok();
        *engine.handle.lock().unwrap() = handle;
        engine
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        notify_sync_engine();
        if let Ok(mut guard) = self.handle.lock()
            && let Some(handle) = guard.take()
        {
            let _ = handle.join();
        }
    }

    pub fn enabled(&self) -> bool {
        let cfg = via_sync::load_config(&self.vault);
        if cfg.auto_sync || cfg.auto_detect {
            return true;
        }
        self.vault
            .with_store_background(|store| Ok(store.meta_get("sync.enabled")?.as_deref() == Some("1")))
            .unwrap_or(false)
    }

    fn run(self: Arc<Self>, stop: Arc<AtomicBool>) {
        let mut offline_streak = 0_u32;
        let mut last_wake = sync_wake().0.lock().map(|g| g.immediate_seq).unwrap_or(0);
        // Wait briefly on startup instead of racing initial UI/login requests;
        // any local write or config change wakes immediately via Condvar, and
        // login/WebDAV startup schedules an early lightweight detection check.
        wait_for_next_cycle(Duration::from_secs(10), &mut last_wake, &stop);
        while !stop.load(Ordering::SeqCst) {
            self.vault.tick();
            if crate::server_config::is_local_only() || crate::server_config::is_manual_offline() {
                wait_for_next_cycle(Duration::from_millis(IDLE_POLL_MS), &mut last_wake, &stop);
                continue;
            }
            let paused = self
                .client
                .lock()
                .map(|g| g.sync_paused || g.local_locked)
                .unwrap_or(false);
            if paused {
                wait_for_next_cycle(Duration::from_millis(IDLE_POLL_MS), &mut last_wake, &stop);
                continue;
            }
            let enabled = self.enabled();
            if !enabled {
                wait_for_next_cycle(Duration::from_millis(IDLE_POLL_MS), &mut last_wake, &stop);
                continue;
            }
            match self.sync_cycle() {
                Ok(()) => {
                    offline_streak = 0;
                    if via_sync::load_config(&self.vault).active_channel == "cloud"
                        && let Ok(mut guard) = self.client.lock()
                        && guard.status().signed_in
                    {
                        guard.mark_online();
                    }
                    // `via_sync` does not drain the legacy `sync_outbox` table, so always return
                    // to `IDLE_POLL_MS`; new local writes still wake the Condvar immediately via
                    // `notify_sync_engine()`.
                    wait_for_next_cycle(Duration::from_millis(IDLE_POLL_MS), &mut last_wake, &stop);
                }
                Err(error) => {
                    if matches!(error.code.as_str(), "SYNC_NETWORK" | "NETWORK_ERROR")
                        && let Ok(mut guard) = self.client.lock()
                    {
                        guard.mark_offline_with_reason(&error.message);
                    }
                    offline_streak = offline_streak.saturating_add(1);
                    let wait_ms = if matches!(
                        error.code.as_str(),
                        "LOCAL_ONLY_MODE" | "OFFICIAL_SERVER_SILENCED" | "MANUAL_OFFLINE"
                    ) {
                        IDLE_POLL_MS
                    } else {
                        // Exponential backoff (10s -> 20s -> 40s -> 80s -> 120s cap) + random 0-30% jitter.
                        let shift = offline_streak.saturating_sub(1).min(4);
                        let base_ms = (10_000_u64.saturating_mul(1_u64 << shift)).min(120_000);
                        let jitter_range = (base_ms * 3) / 10;
                        let jitter = crate::vault::crypto::random_bytes(8)
                            .map(|b| u64::from_le_bytes(b.try_into().unwrap_or([0; 8])) % jitter_range.max(1))
                            .unwrap_or(0);
                        base_ms.saturating_add(jitter)
                    };
                    wait_for_next_cycle(
                        Duration::from_millis(wait_ms),
                        &mut last_wake,
                        &stop,
                    );
                }
            }
        }
    }

    /// One pass: Via-style background cycle.
    /// - Default (`autoSync = false`): strictly read-only auto-detection (`autoDetect = true`),
    ///   NEVER mutating local or remote data; emits `sync.detected` to Qt UI when diffs exist.
    /// - Opt-in (`autoSync = true`): runs lossless two-way merge for checked items on the
    ///   active channel (Official Cloud with cross-account safety guardrail, or WebDAV).
    fn sync_cycle(&self) -> Result<(), EngineError> {
        if crate::server_config::is_local_only() {
            return Err(EngineError::new("LOCAL_ONLY_MODE", "Local-only offline mode"));
        }
        if crate::server_config::is_manual_offline() {
            return Err(EngineError::new("MANUAL_OFFLINE", "Manual offline mode"));
        }
        let cfg = via_sync::load_config(&self.vault);
        if !cfg.auto_sync && !cfg.auto_detect {
            return Ok(());
        }
        {
            let mut guard = self
                .client
                .lock()
                .map_err(|_| EngineError::new("HOST_INTERNAL", "client lock poisoned"))?;
            if guard.sync_paused || guard.local_locked {
                return Err(EngineError::new("SYNC_PAUSED", "Sync is paused or workspace is locked"));
            }
            if cfg.active_channel == "cloud" {
                if !guard.status().signed_in {
                    return Ok(());
                }
                if guard.is_offline_mode() {
                    match guard.try_recover_online_session() {
                        Ok(true) => {}
                        Ok(false) => {
                            return Err(EngineError::new(
                                "SYNC_NETWORK",
                                "Server unreachable or online re-authentication required",
                            ));
                        }
                        Err(err) => {
                            return Err(EngineError::new(&err.code, err.message));
                        }
                    }
                }
                if guard.needs_online_reauth {
                    return Err(EngineError::new(
                        "AUTH_REQUIRED",
                        "Remote session expired; local workspace remains usable",
                    ));
                }
            }
        }
        via_sync::run_background_via_cycle(&self.vault, &self.client)?;
        Ok(())
    }
}

static SYNC_FLIGHT_LOCKS: OnceLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> = OnceLock::new();

pub(crate) fn sync_flight_lock_for(vault: &SharedVault) -> Arc<Mutex<()>> {
    let key = vault.current_path();
    let registry = SYNC_FLIGHT_LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = registry.lock().unwrap_or_else(|e| e.into_inner());
    guard
        .entry(key)
        .or_insert_with(|| Arc::new(Mutex::new(())))
        .clone()
}

/// Non-blocking single-flight sync trigger for interactive UI requests:
/// if a background or manual sync cycle is already running against this vault,
/// returns immediately with `already_in_progress: true` instead of duplicating
/// paced cloud hydration or queuing up worker threads.
pub fn try_sync_once_with_context(vault: &SharedVault, ctx: &SyncContext) -> Result<Value, EngineError> {
    let flight = sync_flight_lock_for(vault);
    let _guard = match flight.try_lock() {
        Ok(guard) => guard,
        Err(TryLockError::WouldBlock) => {
            return Ok(json!({
                "pulled": 0,
                "pushed": 0,
                "conflicts": 0,
                "already_in_progress": true,
            }));
        }
        Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
    };
    sync_once_with_context_locked(vault, ctx)
}

/// Run one deterministic, low-bandwidth bidirectional sync pass against `ctx`:
/// 1. Cached device enrollment (0 extra HTTP calls after initial session bind).
/// 2. Ultra-light ~120-byte `GET /v1/msync/parity` check: if local outbox is empty,
///    cursor is at head, and local SHA-256 fingerprint matches cloud, returns
///    immediately with 0 pulls and 0 pushes!
/// 3. Otherwise runs small-page paced pull (`limit=20`) / push (`batch=20`) and
///    delta-only parity reconciliation (`?detail=hashes` + `POST /v1/msync/records/batch`).
pub fn sync_once_with_context(vault: &SharedVault, ctx: &SyncContext) -> Result<Value, EngineError> {
    let flight = sync_flight_lock_for(vault);
    let _guard = flight.lock().unwrap_or_else(|e| e.into_inner());
    sync_once_with_context_locked(vault, ctx)
}

fn sync_once_with_context_locked(vault: &SharedVault, ctx: &SyncContext) -> Result<Value, EngineError> {
    vault
        .with_store_background(|store| store.ensure_sync_owner(&ctx.server, &ctx.account_id))
        .map_err(to_engine_error)?;
    let (public_hex, signing, eff_ctx) = ensure_device_session(vault, ctx)?;
    let ctx = &eff_ctx;
    // Pin our own device public key so self-authored events pulled back verify cleanly.
    vault
        .with_store_background(|store| store.known_device_key_upsert(&ctx.account_id, &ctx.device_id, &public_hex, "active"))
        .map_err(to_engine_error)?;

    let mut pacer = BandwidthPacer::new();
    let pending_before = vault
        .with_store_background(|store| Ok(store.outbox_stats()?.0))
        .unwrap_or(0);
    let cursor_before = vault
        .with_store_background(|store| store.cursor_get("last_acked_server_seq"))
        .map_err(to_engine_error)?;

    // Ultra-lightweight ~120-byte parity preflight: when nothing is pending locally,
    // verify cloud head + SHA-256 fingerprint before issuing any pull requests.
    let preflight_remote = match request_json_measured(
        &ctx.http,
        reqwest::Method::GET,
        &http_url(&ctx.server, "/v1/msync/parity"),
        &ctx.session_token,
        None,
        Some(&signing),
    ) {
        Ok((val, bytes)) => {
            pacer.pace_if_needed(bytes, false);
            Some(val)
        }
        Err(err)
            if matches!(
                err.code.as_str(),
                "DEVICE_NOT_ENROLLED" | "SESSION_DEVICE_UNBOUND" | "DEVICE_SESSION_UNBOUND"
            ) =>
        {
            clear_enrollment_cache();
            let (_, retry_signing, _) = ensure_device_session(vault, ctx)?;
            let (val, bytes) = request_json_measured(
                &ctx.http,
                reqwest::Method::GET,
                &http_url(&ctx.server, "/v1/msync/parity"),
                &ctx.session_token,
                None,
                Some(&retry_signing),
            )?;
            pacer.pace_if_needed(bytes, false);
            Some(val)
        }
        Err(err) => return Err(err),
    };

    if pending_before == 0
        && let Some(ref remote) = preflight_remote
    {
        let remote_count = remote["count"].as_u64().unwrap_or(0) as usize;
        let remote_fp = remote["fingerprint"].as_str().unwrap_or("");
        let remote_seq = remote["server_seq"].as_i64().unwrap_or(0);
        let (local_count, local_fp, _) =
            local_ops::compute_local_parity(vault, &ctx.account_id).map_err(to_engine_error)?;
        if local_count == remote_count && local_fp == remote_fp && cursor_before >= remote_seq {
            let report = json!({
                "inSync": true,
                "reconciled": false,
                "fastPath": true,
                "deltaFetched": 0,
                "deltaPruned": 0,
                "localCount": local_count,
                "remoteCount": remote_count,
                "localFingerprint": local_fp,
                "remoteFingerprint": remote_fp,
                "serverSeq": remote_seq,
                "outboxPending": 0,
                "checkedAt": now_ms(),
            });
            let _ = vault.with_store_background(|store| store.meta_set("sync.parity", &report.to_string()));
            return Ok(json!({
                "pulled": 0,
                "pushed": 0,
                "conflicts": 0,
                "acked_seq": cursor_before,
                "fast_path": true,
                "parity": report,
            }));
        }
    }

    let mut pulled_count = 0usize;
    let remote_seq_hint = preflight_remote
        .as_ref()
        .and_then(|v| v["server_seq"].as_i64())
        .unwrap_or(i64::MAX);
    let remote_count_hint = preflight_remote
        .as_ref()
        .and_then(|v| v["count"].as_u64())
        .unwrap_or(0) as usize;
    let local_count_before = local_ops::compute_local_parity(vault, &ctx.account_id)
        .map(|(c, _, _)| c)
        .unwrap_or(0);

    // Brand-new device hydrating a large history (>40 events): trickle current
    // objects via paced small-page snapshot instead of replaying every historical edit.
    if cursor_before == 0 && local_count_before == 0 && pending_before == 0 && remote_seq_hint > 40 && remote_count_hint > 0 {
        let restored = local_ops::restore_from_snapshot_with_signing(vault, ctx, &signing, &mut pacer)?;
        pulled_count = restored["objects"].as_u64().unwrap_or(0) as usize;
    } else if cursor_before < remote_seq_hint {
        loop {
            let cursor = vault
                .with_store_background(|store| store.cursor_get("last_acked_server_seq"))
                .map_err(to_engine_error)?;
            let (page, page_bytes) = pull_measured(ctx, cursor, PULL_LIMIT, &signing)?;
            for event in &page.events {
                verify_pulled_event(vault, &ctx.account_id, event)?;
                insert_encrypted_inbox(vault, event)?;
                pulled_count += 1;
            }
            apply_inbox(vault, &ctx.account_id)?;
            if !page.has_more {
                break;
            }
            let advanced = vault
                .with_store_background(|store| store.cursor_get("last_acked_server_seq"))
                .map_err(to_engine_error)?;
            if advanced <= cursor {
                return Err(EngineError::new(
                    "SYNC_NO_PROGRESS",
                    "Pull page reported more events without advancing the cursor",
                ));
            }
            pacer.pace_if_needed(page_bytes, true);
        }
    }

    let acked = vault
        .with_store_background(|store| store.cursor_get("last_acked_server_seq"))
        .map_err(to_engine_error)?;
    let ack_sent = vault
        .with_store_background(|store| store.cursor_get("last_acked_sent"))
        .map_err(to_engine_error)?;
    if acked > ack_sent {
        ack(ctx, acked, &signing)?;
        vault
            .with_store_background(|store| store.cursor_set("last_acked_sent", acked))
            .map_err(to_engine_error)?;
    }

    let (pushed, conflicts) = push_outbox_with_context(vault, ctx, &signing, &mut pacer)?;
    let mut final_acked = acked;
    if pushed > 0 {
        // Pull & ACK our own newly-committed server_seq so local revisions and
        // cursor immediately reflect the server head before the next local write.
        loop {
            let cursor = vault
                .with_store_background(|store| store.cursor_get("last_acked_server_seq"))
                .map_err(to_engine_error)?;
            let (page, page_bytes) = pull_measured(ctx, cursor, PULL_LIMIT, &signing)?;
            if page.events.is_empty() {
                break;
            }
            for event in &page.events {
                verify_pulled_event(vault, &ctx.account_id, event)?;
                insert_encrypted_inbox(vault, event)?;
            }
            apply_inbox(vault, &ctx.account_id)?;
            if !page.has_more {
                break;
            }
            pacer.pace_if_needed(page_bytes, true);
        }
        final_acked = vault
            .with_store_background(|store| store.cursor_get("last_acked_server_seq"))
            .map_err(to_engine_error)?;
        let ack_sent2 = vault
            .with_store_background(|store| store.cursor_get("last_acked_sent"))
            .map_err(to_engine_error)?;
        if final_acked > ack_sent2 {
            ack(ctx, final_acked, &signing)?;
            vault
                .with_store_background(|store| store.cursor_set("last_acked_sent", final_acked))
                .map_err(to_engine_error)?;
        }
    }
    let pending_after = vault
        .with_store_background(|store| Ok(store.outbox_stats()?.0))
        .unwrap_or(0);
    let parity = if pending_after == 0 && conflicts == 0 {
        // Reuse preflight parity when we didn't push new writes (saves 1 roundtrip).
        let reuse = if pushed == 0 { preflight_remote } else { None };
        local_ops::verify_and_reconcile_parity_with_signing(vault, ctx, &signing, reuse, &mut pacer).ok()
    } else {
        None
    };
    let reconciled = parity
        .as_ref()
        .and_then(|v| v.get("reconciled").and_then(Value::as_bool))
        .unwrap_or(false);
    if pulled_count > 0 || reconciled {
        let _ = vault.consolidate_all_into_local();
    }
    Ok(json!({
        "pulled": pulled_count,
        "pushed": pushed,
        "conflicts": conflicts,
        "acked_seq": final_acked,
        "fast_path": false,
        "parity": parity,
    }))
}

fn push_outbox_with_context(
    vault: &SharedVault,
    ctx: &SyncContext,
    signing: &SigningKey,
    pacer: &mut BandwidthPacer,
) -> Result<(usize, usize), EngineError> {
    let mut pushed_total = 0usize;
    let mut conflict_total = 0usize;
    loop {
        let now = now_ms();
        let raw_due: Vec<crate::vault::store::OutboxEvent> = vault
            .with_store_background(|store| store.outbox_due(now))
            .map_err(to_engine_error)?;
        if raw_due.is_empty() {
            return Ok((pushed_total, conflict_total));
        }
        // Respect per-category sync policies without breaking strict contiguous device_seq.
        let mut due = Vec::with_capacity(raw_due.len().min(PUSH_BATCH));
        for event in raw_due {
            if due.len() >= PUSH_BATCH {
                break;
            }
            let mode = vault
                .with_store_background(|store| store.policy_get(&event.entity_type))
                .map_err(to_engine_error)?;
            if mode != "auto" {
                break;
            }
            due.push(event);
        }
        if due.is_empty() {
            return Ok((pushed_total, conflict_total));
        }
        let batch_full = due.len() >= PUSH_BATCH;
        let event_key = vault.event_key().map_err(to_engine_error)?;
        let device_id = ctx.device_id.clone();
        let mut wire_events = Vec::with_capacity(due.len());
        let mut batch_bytes = 0usize;
        for event in &due {
            // The stored payload is sealed at rest (enc1:). For the wire the
            // Security Host opens it in memory and transmits normalized JSON
            // over TLS — the server is a trusted server and stores it for
            // projection. Device keys never leave the vault.
            let mut opened = open_payload(&event_key, &event.payload).map_err(to_engine_error)?;
            opened.sort_all_objects();
            let canonical = serde_json::to_string(&opened)
                .map_err(|error| EngineError::new("SYNC_SERIALIZE", error.to_string()))?;
            batch_bytes = batch_bytes.saturating_add(canonical.len());
            let hash = payload_hash_hex(&canonical);
            let mut wire = json!({
                "event_id": event.event_id,
                "entity_type": event.entity_type,
                "entity_id": event.entity_id,
                "operation": event.operation,
                "base_revision": event.base_revision,
                "local_revision": event.local_revision,
                "device_seq": event.device_seq,
                "schema_version": SCHEMA_VERSION,
                "payload": opened,
                "payload_hash": hash,
                "signature_version": 2,
            });
            wire["signature"] = json!(sign_event(signing, &device_id, &wire));
            wire_events.push(wire);
        }
        let response = push(ctx, &device_id, wire_events, signing)?;
        let returned: std::collections::HashSet<&str> = response.results.iter().map(|r| r.event_id.as_str()).collect();
        if returned.len() != due.len()
            || response.results.len() != due.len()
            || due.iter().any(|event| !returned.contains(event.event_id.as_str()))
        {
            return Err(EngineError::new("SYNC_MALFORMED", "Push results do not match the submitted events"));
        }
        for result in response.results {
            let original = due
                .iter()
                .find(|event| event.event_id == result.event_id)
                .ok_or_else(|| EngineError::new("SYNC_MALFORMED", "Unknown push result"))?;
            match result.status.as_str() {
                "committed" | "duplicate" => {
                    let seq = result
                        .server_seq
                        .filter(|seq| *seq > 0)
                        .ok_or_else(|| EngineError::new("SYNC_MALFORMED", "Committed event has no valid server sequence"))?;
                    vault
                        .with_store_background(|store| store.outbox_mark_committed(&result.event_id, seq))
                        .map_err(to_engine_error)?;
                    pushed_total += 1;
                }
                "conflict" => {
                    let conflict_id = result
                        .conflict_id
                        .as_deref()
                        .filter(|id| !id.is_empty())
                        .ok_or_else(|| EngineError::new("SYNC_MALFORMED", "Conflict result has no conflict ID"))?;
                    vault
                        .with_store_background(|store| {
                            store.record_conflict(
                                conflict_id,
                                &original.entity_type,
                                &original.entity_id,
                                original.base_revision.unwrap_or(0),
                                &result.event_id,
                                &original.payload,
                                result.server_revision,
                            )
                        })
                        .map_err(to_engine_error)?;
                    conflict_total += 1;
                }
                _ => {
                    vault
                        .with_store_background(|store| {
                            store.outbox_mark_retry(&result.event_id, original.retry_count.saturating_add(1))
                        })
                        .map_err(to_engine_error)?;
                }
            }
        }
        if response.device_seq_gap {
            thread::sleep(Duration::from_millis(DEVICE_SEQ_GAP_SLEEP_MS));
        } else if batch_full {
            pacer.pace_if_needed(batch_bytes, true);
        }
    }
}

/// Verify an inbound pulled event's canonical `payload_hash`, sender Ed25519
/// signature v2, and pinned device public key BEFORE inserting into `sync_inbox`.
pub(crate) fn verify_pulled_event(
    vault: &SharedVault,
    account_id: &str,
    event: &WireEvent,
) -> Result<(), EngineError> {
    if event.signature_version != Some(2) {
        return Err(EngineError::new(
            "SYNC_SIGNATURE_VERSION",
            "Pulled event is missing required signature_version=2",
        ));
    }
    let expected_hash = event
        .payload_hash
        .as_deref()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| EngineError::new("SYNC_HASH_MISSING", "Pulled event missing payload_hash"))?;
    let signature = event
        .signature
        .as_deref()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| EngineError::new("SYNC_SIGNATURE_MISSING", "Pulled event missing signature"))?;
    let mut parsed_payload: Value = serde_json::from_str(&event.payload)
        .map_err(|_| EngineError::new("SYNC_PAYLOAD_INVALID", "Pulled event payload is not valid JSON"))?;
    parsed_payload.sort_all_objects();
    let canonical = serde_json::to_string(&parsed_payload)
        .map_err(|_| EngineError::new("SYNC_PAYLOAD_INVALID", "Cannot canonicalize pulled payload"))?;
    if payload_hash_hex(&canonical) != expected_hash {
        return Err(EngineError::new(
            "SYNC_PAYLOAD_HASH_MISMATCH",
            "Pulled event payload_hash does not match payload",
        ));
    }
    let pinned = vault
        .with_store_background(|store| store.known_device_key_get(account_id, &event.device_id))
        .map_err(to_engine_error)?;
    let verifying_hex = match (pinned, event.device_public_key.as_deref()) {
        (Some(pinned_key), Some(wire_key)) if !pinned_key.eq_ignore_ascii_case(wire_key) => {
            return Err(EngineError::new(
                "SYNC_DEVICE_KEY_MISMATCH",
                "Pulled event public key does not match pinned device key",
            ));
        }
        (Some(pinned_key), _) => pinned_key,
        (None, Some(wire_key)) if !wire_key.is_empty() => wire_key.to_owned(),
        (None, _) => {
            return Err(EngineError::new(
                "SYNC_DEVICE_KEY_MISSING",
                "Pulled event missing sender device_public_key",
            ));
        }
    };
    let envelope = json!({
        "event_id": event.event_id,
        "entity_type": event.entity_type,
        "entity_id": event.entity_id,
        "operation": event.operation,
        "base_revision": event.base_revision,
        "local_revision": event.local_revision,
        "device_seq": event.device_seq,
        "schema_version": event.schema_version,
        "payload_hash": expected_hash,
    });
    if !verify_event_signature(&verifying_hex, &event.device_id, &envelope, signature) {
        return Err(EngineError::new(
            "SYNC_SIGNATURE_INVALID",
            "Pulled event Ed25519 signature verification failed",
        ));
    }
    vault
        .with_store_background(|store| store.known_device_key_upsert(account_id, &event.device_id, &verifying_hex, "active"))
        .map_err(to_engine_error)?;
    Ok(())
}

fn apply_inbox(vault: &SharedVault, account_id: &str) -> Result<(), EngineError> {
    loop {
        let pending: Vec<InboxEvent> = vault
            .with_store_background(|store| store.inbox_pending())
            .map_err(to_engine_error)?;
        if pending.is_empty() {
            return Ok(());
        }
        // Events must be applied in server_seq order; a gap means the
        // next event is not yet downloadable (should not happen because
        // pull pages are contiguous) — wait briefly instead of skipping.
        let memory_key = vault.memory_key().map_err(to_engine_error)?;
        let event_key = vault.event_key().map_err(to_engine_error)?;
        for event in pending {
            let mut payload = decode_inbox_payload(&event_key, &event.payload)?;
            bind_inbox_account(&mut payload, account_id)?;
            if payload.get("device_id").is_some_and(|value| value.as_str() != Some(event.device_id.as_str())) {
                return Err(EngineError::new("SYNC_DEVICE_MISMATCH", "Inbox event device does not match its envelope"));
            }
            payload["device_id"] = json!(event.device_id);
            if event.entity_type == "memory" {
                let aad = content_aad(&payload, &event.entity_id);
                let record = payload.get("record").filter(|value| value.is_object());
                let sealed_content = record
                    .and_then(|value| value.get("body"))
                    .or_else(|| payload.get("content"))
                    .and_then(Value::as_str)
                    .map(|content| {
                        seal_random(&memory_key, content.as_bytes(), aad.as_bytes())
                            .map_err(|error| to_engine_error(error.into()))
                    })
                    .transpose()?;
                let sealed_meta = record
                    .map(|value| {
                        seal_random(&memory_key, value.to_string().as_bytes(), aad.as_bytes())
                            .map_err(|error| to_engine_error(error.into()))
                    })
                    .transpose()?;
                let source_agent = record
                    .and_then(|value| value.get("source_agent"))
                    .or_else(|| payload.get("source_agent"))
                    .and_then(Value::as_str);
                vault
                    .with_store_background(|store| {
                        store.apply_remote_event(
                            event.server_seq,
                            &event.entity_type,
                            &event.entity_id,
                            &event.operation,
                            event.object_revision,
                            &payload,
                            account_id,
                            sealed_content.as_deref(),
                            sealed_meta.as_deref(),
                            Some(&aad),
                            source_agent,
                        )
                    })
                    .map_err(to_engine_error)?;
                // Mirror genuine remote MSP events directly into machine-universal `vault-local.db`
                // so newly synced records and real cross-device deletions appear immediately.
                if let Some(universal) = vault.ensure_local_universal_vault() {
                    if event.operation == "delete" {
                        let exists_locally = universal
                            .with_store_background(|s| s.memory_revision("local", &event.entity_id))
                            .ok()
                            .flatten()
                            .is_some();
                        if exists_locally {
                            let now = now_ms();
                            let tomb = json!({
                                "id": event.entity_id,
                                "deleted": true,
                                "deleted_at": now,
                                "updated_at": now,
                            });
                            let _ = local_ops::write_local_universal_memory(
                                &universal,
                                &event.entity_id,
                                true,
                                source_agent,
                                None,
                                Some(&tomb),
                            );
                        }
                    } else {
                        let body = record
                            .and_then(|value| value.get("body"))
                            .or_else(|| payload.get("content"))
                            .and_then(Value::as_str);
                        let _ = local_ops::write_local_universal_memory(
                            &universal,
                            &event.entity_id,
                            false,
                            source_agent,
                            body,
                            record,
                        );
                    }
                }
            } else if crate::vault::store_ext::SUPPORTED_SYNC_CATEGORIES.contains(&event.entity_type.as_str()) {
                let aad = format!(
                    "mipo/vault/v1/entity|account={account_id}|device={}|type={}|id={}|schema={}",
                    event.device_id,
                    event.entity_type,
                    event.entity_id,
                    payload.get("schema_version").and_then(Value::as_i64).unwrap_or(1),
                );
                let sealed = seal_random(&memory_key, payload.to_string().as_bytes(), aad.as_bytes())
                    .map_err(|error| to_engine_error(error.into()))?;
                vault
                    .with_store_background(|store| {
                        store.apply_remote_entity_event(
                            event.server_seq,
                            account_id,
                            &event.entity_type,
                            &event.entity_id,
                            &event.operation,
                            event.object_revision,
                            Some(&sealed),
                            Some(&aad),
                        )
                    })
                    .map_err(to_engine_error)?;
                let norm_type = if event.entity_type == "skills" {
                    "skill"
                } else {
                    event.entity_type.as_str()
                };
                if matches!(norm_type, "skill" | "local_agent" | "agent_config" | "agent_permissions" | "memory_relations") {
                    let _ = local_mcp::save_universal_entity(
                        vault,
                        account_id,
                        norm_type,
                        &event.entity_id,
                        event.operation == "delete",
                        &payload,
                    );
                }
            } else {
                vault
                    .with_store_background(|store| {
                        store.apply_remote_event(
                            event.server_seq,
                            &event.entity_type,
                            &event.entity_id,
                            &event.operation,
                            event.object_revision,
                            &payload,
                            account_id,
                            None,
                            None,
                            None,
                            None,
                        )
                    })
                    .map_err(to_engine_error)?;
            }
        }
    }
}


pub(crate) fn content_aad(payload: &Value, entity_id: &str) -> String {
    format!(
        "mipo/vault/v1/memory|account={}|device={}|record={}|entity=memory|schema={}|key=1",
        payload.get("account_id").and_then(Value::as_str).unwrap_or(""),
        payload.get("device_id").and_then(Value::as_str).unwrap_or(""),
        entity_id,
        payload.get("schema_version").and_then(Value::as_i64).unwrap_or(1),
    )
}

// ------------------------------------------------------------------- wire --

struct PullPage {
    events: Vec<WireEvent>,
    has_more: bool,
}

#[allow(dead_code)]
pub(crate) struct WireEvent {
    pub server_seq: i64,
    pub event_id: String,
    pub device_id: String,
    pub entity_type: String,
    pub entity_id: String,
    pub operation: String,
    pub base_revision: Option<i64>,
    pub local_revision: i64,
    pub device_seq: i64,
    pub schema_version: i64,
    pub object_revision: Option<i64>,
    pub payload: String,
    pub payload_hash: Option<String>,
    pub signature: Option<String>,
    pub signature_version: Option<i64>,
    pub device_public_key: Option<String>,
}

fn insert_encrypted_inbox(vault: &SharedVault, event: &WireEvent) -> Result<(), EngineError> {
    let key = vault.event_key().map_err(to_engine_error)?;
    let sealed = seal_payload(&key, &event.payload).map_err(to_engine_error)?;
    vault.with_store_background(|store| store.inbox_insert(
        event.server_seq, &event.event_id, &event.device_id, &event.entity_type,
        &event.entity_id, &event.operation, event.object_revision, &sealed,
    )).map_err(to_engine_error)?;
    Ok(())
}

pub(crate) fn http_url(server: &str, path: &str) -> String {
    let effective = crate::server_config::resolve_effective_server_url(server);
    format!("{}{}", effective.trim_end_matches('/'), path)
}

/// Minimal percent-encoding for query values (device ids are safe UUID-ish
/// strings, but be strict anyway).
fn urlencoding_minimal(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

pub(crate) fn request_json(
    http: &reqwest::blocking::Client,
    method: reqwest::Method,
    url: &str,
    token: &str,
    body: Option<&Value>,
    signing: Option<&SigningKey>,
) -> Result<Value, EngineError> {
    request_json_measured(http, method, url, token, body, signing).map(|(v, _)| v)
}

fn alternate_official_request_url(url: &str) -> Option<String> {
    let parsed = reqwest::Url::parse(url).ok()?;
    let alt_base = crate::server_config::alternate_official_server_url(url)?;
    let mut alt = reqwest::Url::parse(&alt_base).ok()?;
    alt.set_path(parsed.path());
    alt.set_query(parsed.query());
    Some(alt.to_string())
}

fn is_failover_http_status(status: reqwest::StatusCode) -> bool {
    matches!(status.as_u16(), 502 | 503 | 504 | 521 | 522 | 523 | 524)
}

fn send_signed_json_once(
    http: &reqwest::blocking::Client,
    method: &reqwest::Method,
    url: &str,
    token: &str,
    body_bytes: Option<&[u8]>,
    signing: Option<&SigningKey>,
) -> Result<reqwest::blocking::Response, EngineError> {
    use sha2::{Digest, Sha256};
    crate::server_config::block_if_disallowed(url)
        .map_err(|err| EngineError::new(&err.code, err.message))?;
    let parsed = reqwest::Url::parse(url)
        .map_err(|_| EngineError::new("SYNC_URL_INVALID", "Invalid sync server URL"))?;
    let mut request = http
        .request(method.clone(), parsed.clone())
        .timeout(Duration::from_secs(20))
        .bearer_auth(token);
    if let Some(key) = signing {
        let timestamp = now_ms().to_string();
        let nonce = crate::vault::keys::encode_hex(
            &crate::vault::crypto::random_bytes(16)
                .map_err(|_| EngineError::new("SYNC_RANDOM_FAILED", "Cannot generate request nonce"))?,
        );
        let session_hash = crate::vault::keys::encode_hex(&Sha256::digest(token.as_bytes()));
        let body_hash =
            crate::vault::keys::encode_hex(&Sha256::digest(body_bytes.unwrap_or_default()));
        let target = match parsed.query() {
            Some(query) => format!("{}?{}", parsed.path(), query),
            None => parsed.path().to_string(),
        };
        let proof = key.sign(&request_digest(
            &session_hash,
            method.as_str(),
            &target,
            &body_hash,
            &timestamp,
            &nonce,
        ));
        request = request
            .header("x-mipo-time", timestamp)
            .header("x-mipo-nonce", nonce)
            .header("x-mipo-signature", crate::vault::keys::encode_hex(&proof.to_bytes()));
    }
    if let Some(bytes) = body_bytes {
        request = request
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(bytes.to_vec());
    }
    request
        .send()
        .map_err(|error| EngineError::new("SYNC_NETWORK", error.to_string()))
}

pub(crate) fn request_json_measured(
    http: &reqwest::blocking::Client,
    method: reqwest::Method,
    url: &str,
    token: &str,
    body: Option<&Value>,
    signing: Option<&SigningKey>,
) -> Result<(Value, usize), EngineError> {
    let body_bytes = body
        .map(serde_json::to_vec)
        .transpose()
        .map_err(|_| EngineError::new("SYNC_SERIALIZE", "Cannot serialize sync request"))?;
    let response = match send_signed_json_once(http, &method, url, token, body_bytes.as_deref(), signing) {
        Ok(resp) if is_failover_http_status(resp.status()) => {
            if let Some(alt_url) = alternate_official_request_url(url) {
                match send_signed_json_once(http, &method, &alt_url, token, body_bytes.as_deref(), signing) {
                    Ok(alt_resp) => {
                        crate::server_config::mark_official_failover(url);
                        alt_resp
                    }
                    Err(_) => resp,
                }
            } else {
                resp
            }
        }
        Ok(resp) => resp,
        Err(err) if err.code == "SYNC_NETWORK" => {
            let alt_url = alternate_official_request_url(url);
            if let Some(ref alt) = alt_url
                && let Ok(alt_resp) = send_signed_json_once(
                    http,
                    &method,
                    alt,
                    token,
                    body_bytes.as_deref(),
                    signing,
                )
            {
                crate::server_config::mark_official_failover(url);
                alt_resp
            } else if url.starts_with("https://") && !cfg!(test) {
                let try_with_client = |client: &reqwest::blocking::Client| {
                    if let Ok(resp) = send_signed_json_once(
                        client,
                        &method,
                        url,
                        token,
                        body_bytes.as_deref(),
                        signing,
                    ) {
                        return Some(resp);
                    }
                    if let Some(ref alt) = alt_url
                        && let Ok(alt_resp) = send_signed_json_once(
                            client,
                            &method,
                            alt,
                            token,
                            body_bytes.as_deref(),
                            signing,
                        )
                    {
                        crate::server_config::mark_official_failover(url);
                        return Some(alt_resp);
                    }
                    None
                };
                let direct = crate::api::build_api_http_client(None);
                if let Some(resp) = try_with_client(&direct) {
                    resp
                } else if let Some(live_proxy) = crate::marketplace::detect_system_http_proxy()
                    && let Some(resp) = try_with_client(&crate::api::build_api_http_client(Some(&live_proxy)))
                {
                    resp
                } else {
                    return Err(err);
                }
            } else {
                return Err(err);
            }
        }
        Err(err) => return Err(err),
    };
    let status = response.status();
    let raw_bytes = response
        .bytes()
        .map_err(|error| EngineError::new("SYNC_NETWORK", error.to_string()))?;
    let byte_len = raw_bytes.len();
    let value: Value = serde_json::from_slice(&raw_bytes)
        .map_err(|error| EngineError::new("SYNC_MALFORMED", error.to_string()))?;
    if !status.is_success() {
        let code = value
            .get("error")
            .and_then(|error| error.get("code"))
            .and_then(Value::as_str)
            .unwrap_or("SYNC_HTTP_ERROR")
            .to_string();
        if matches!(
            code.as_str(),
            "DEVICE_NOT_ENROLLED" | "SESSION_DEVICE_UNBOUND" | "DEVICE_SESSION_UNBOUND" | "DEVICE_REVOKED"
        ) {
            clear_enrollment_cache();
        }
        return Err(EngineError::new(&code, friendly_sync_server_error(&code, &value)));
    }
    Ok((value, byte_len))
}

/// Send an authenticated binary payload (e.g. file chunk PUT) signed with the
/// device Ed25519 request proof and decode a JSON response.
pub(crate) fn request_bytes(
    http: &reqwest::blocking::Client,
    method: reqwest::Method,
    url: &str,
    token: &str,
    body_bytes: &[u8],
    extra_headers: &[(&str, &str)],
    signing: Option<&SigningKey>,
) -> Result<Value, EngineError> {
    use sha2::{Digest, Sha256};
    crate::server_config::block_if_disallowed(url)
        .map_err(|err| EngineError::new(&err.code, err.message))?;
    let parsed = reqwest::Url::parse(url).map_err(|_| EngineError::new("SYNC_URL_INVALID", "Invalid sync server URL"))?;
    let mut request = http
        .request(method.clone(), parsed.clone())
        .timeout(Duration::from_secs(300))
        .bearer_auth(token)
        .header(reqwest::header::CONTENT_TYPE, "application/octet-stream");
    for (k, v) in extra_headers {
        request = request.header(*k, *v);
    }
    if let Some(key) = signing {
        let timestamp = now_ms().to_string();
        let nonce = crate::vault::keys::encode_hex(&crate::vault::crypto::random_bytes(16)
            .map_err(|_| EngineError::new("SYNC_RANDOM_FAILED", "Cannot generate request nonce"))?);
        let session_hash = crate::vault::keys::encode_hex(&Sha256::digest(token.as_bytes()));
        let body_hash = crate::vault::keys::encode_hex(&Sha256::digest(body_bytes));
        let target = match parsed.query() { Some(query) => format!("{}?{}", parsed.path(), query), None => parsed.path().to_string() };
        let proof = key.sign(&request_digest(&session_hash, method.as_str(), &target, &body_hash, &timestamp, &nonce));
        request = request.header("x-mipo-time", timestamp).header("x-mipo-nonce", nonce)
            .header("x-mipo-signature", crate::vault::keys::encode_hex(&proof.to_bytes()));
    }
    let response = request
        .body(body_bytes.to_vec())
        .send()
        .map_err(|error| EngineError::new("SYNC_NETWORK", error.to_string()))?;
    let status = response.status();
    let value: Value = response
        .json()
        .map_err(|error| EngineError::new("SYNC_MALFORMED", error.to_string()))?;
    if !status.is_success() {
        let code = value
            .get("error")
            .and_then(|error| error.get("code"))
            .and_then(Value::as_str)
            .unwrap_or("SYNC_HTTP_ERROR")
            .to_string();
        return Err(EngineError::new(&code, friendly_sync_server_error(&code, &value)));
    }
    Ok(value)
}

/// Download raw binary bytes from a signed MSP file endpoint.
pub(crate) fn request_download_bytes(
    http: &reqwest::blocking::Client,
    url: &str,
    token: &str,
    signing: &SigningKey,
) -> Result<(Vec<u8>, reqwest::header::HeaderMap), EngineError> {
    use sha2::{Digest, Sha256};
    crate::server_config::block_if_disallowed(url)
        .map_err(|err| EngineError::new(&err.code, err.message))?;
    let parsed = reqwest::Url::parse(url).map_err(|_| EngineError::new("SYNC_URL_INVALID", "Invalid sync server URL"))?;
    let timestamp = now_ms().to_string();
    let nonce = crate::vault::keys::encode_hex(&crate::vault::crypto::random_bytes(16)
        .map_err(|_| EngineError::new("SYNC_RANDOM_FAILED", "Cannot generate request nonce"))?);
    let session_hash = crate::vault::keys::encode_hex(&Sha256::digest(token.as_bytes()));
    let body_hash = crate::vault::keys::encode_hex(&Sha256::digest(b""));
    let target = match parsed.query() { Some(query) => format!("{}?{}", parsed.path(), query), None => parsed.path().to_string() };
    let proof = signing.sign(&request_digest(&session_hash, "GET", &target, &body_hash, &timestamp, &nonce));
    let response = http
        .get(parsed)
        .timeout(Duration::from_secs(300))
        .bearer_auth(token)
        .header("x-mipo-time", timestamp)
        .header("x-mipo-nonce", nonce)
        .header("x-mipo-signature", crate::vault::keys::encode_hex(&proof.to_bytes()))
        .send()
        .map_err(|error| EngineError::new("SYNC_NETWORK", error.to_string()))?;
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response
        .bytes()
        .map_err(|error| EngineError::new("SYNC_NETWORK", error.to_string()))?;
    if !status.is_success() {
        let code = serde_json::from_slice::<Value>(&bytes)
            .ok()
            .and_then(|v| v["error"]["code"].as_str().map(str::to_owned))
            .unwrap_or_else(|| "SYNC_HTTP_ERROR".to_owned());
        return Err(EngineError::new(&code, String::from_utf8_lossy(&bytes).into_owned()));
    }
    Ok((bytes.to_vec(), headers))
}

fn request_digest(session_hash: &str, method: &str, target: &str, body_hash: &str, timestamp: &str, nonce: &str) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut digest = Sha256::new();
    digest.update(b"mipo-msync-request-v1\0");
    for field in [session_hash, method, target, body_hash, timestamp, nonce] {
        digest.update((field.len() as u64).to_be_bytes());
        digest.update(field.as_bytes());
    }
    digest.finalize().into()
}

fn enrollment_digest(token: &str, device_id: &str, public_key: &str) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let session_hash = crate::vault::keys::encode_hex(&Sha256::digest(token.as_bytes()));
    let mut digest = Sha256::new();
    digest.update(b"mipo-msync-enroll-v1\0");
    for field in [session_hash.as_str(), device_id, public_key] {
        digest.update((field.len() as u64).to_be_bytes());
        digest.update(field.as_bytes());
    }
    digest.finalize().into()
}

fn enrollment_cache_key(ctx: &SyncContext, public_key_hex: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(ctx.server.as_bytes());
    h.update(b"|");
    h.update(ctx.account_id.as_bytes());
    h.update(b"|");
    h.update(ctx.device_id.as_bytes());
    h.update(b"|");
    h.update(ctx.session_token.as_bytes());
    h.update(b"|");
    h.update(public_key_hex.as_bytes());
    crate::vault::keys::encode_hex(&h.finalize())
}

/// Session-cached device enrollment: calls `POST /v1/devices/enroll` only once
/// per (server, account, device, session_token, public_key) instead of repeating
/// it on every sync tick.
pub(crate) fn ensure_enrolled(ctx: &SyncContext, public_key_hex: &str, signing: &SigningKey) -> Result<(), EngineError> {
    let key = enrollment_cache_key(ctx, public_key_hex);
    if let Ok(guard) = enrolled_session_cache().lock()
        && guard.as_deref() == Some(key.as_str())
    {
        return Ok(());
    }
    enroll_device(ctx, public_key_hex, signing)?;
    if let Ok(mut guard) = enrolled_session_cache().lock() {
        *guard = Some(key);
    }
    Ok(())
}

pub(crate) fn enroll_device(ctx: &SyncContext, public_key_hex: &str, signing: &SigningKey) -> Result<(), EngineError> {
    let proof = signing.sign(&enrollment_digest(&ctx.session_token, &ctx.device_id, public_key_hex));
    let body = json!({
        "device_id": ctx.device_id,
        "device_name": ctx.device_name,
        "os": std::env::consts::OS,
        "client_version": env!("CARGO_PKG_VERSION"),
        "public_key": public_key_hex,
        "proof": crate::vault::keys::encode_hex(&proof.to_bytes()),
    });
    request_json(
        &ctx.http,
        reqwest::Method::POST,
        &http_url(&ctx.server, "/v1/devices/enroll"),
        &ctx.session_token,
        Some(&body),
        None,
    )?;
    Ok(())
}

fn pull_measured(ctx: &SyncContext, cursor: i64, limit: i64, signing: &SigningKey) -> Result<(PullPage, usize), EngineError> {
    let url = http_url(
        &ctx.server,
        &format!(
            "/v1/msync/pull?cursor={cursor}&limit={limit}&device_id={}",
            urlencoding_minimal(&ctx.device_id)
        ),
    );
    let (value, bytes) = request_json_measured(&ctx.http, reqwest::Method::GET, &url, &ctx.session_token, None, Some(signing))?;
    Ok((parse_pull_page(&value, cursor)?, bytes))
}

fn parse_pull_page(value: &Value, cursor: i64) -> Result<PullPage, EngineError> {
    let malformed = || EngineError::new("SYNC_MALFORMED", "Invalid or non-contiguous pull page");
    let array = value.get("events").and_then(Value::as_array).ok_or_else(malformed)?;
    let has_more = value.get("has_more").and_then(Value::as_bool).ok_or_else(malformed)?;
    let mut events = Vec::with_capacity(array.len());
    let mut expected = cursor.checked_add(1).ok_or_else(malformed)?;
    for event in array {
        let text = |key: &str| event.get(key).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned).ok_or_else(malformed);
        let opt_text = |key: &str| event.get(key).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned);
        let seq = event.get("server_seq").and_then(Value::as_i64).filter(|seq| *seq == expected).ok_or_else(malformed)?;
        let revision = event.get("object_revision").and_then(Value::as_i64).filter(|n| *n > 0).ok_or_else(malformed)?;
        let payload = event.get("payload").filter(|value| value.is_object()).ok_or_else(malformed)?;
        events.push(WireEvent {
            server_seq: seq,
            event_id: text("event_id")?,
            device_id: text("device_id")?,
            entity_type: text("entity_type")?,
            entity_id: text("entity_id")?,
            operation: text("operation")?,
            base_revision: event.get("base_revision").and_then(Value::as_i64),
            local_revision: event.get("local_revision").and_then(Value::as_i64).unwrap_or(1),
            device_seq: event.get("device_seq").and_then(Value::as_i64).unwrap_or(0),
            schema_version: event.get("schema_version").and_then(Value::as_i64).unwrap_or(1),
            object_revision: Some(revision),
            payload: payload.to_string(),
            payload_hash: opt_text("payload_hash"),
            signature: opt_text("signature"),
            signature_version: event.get("signature_version").and_then(Value::as_i64),
            device_public_key: opt_text("device_public_key"),
        });
        expected = expected.checked_add(1).ok_or_else(malformed)?;
    }
    if has_more && events.is_empty() { return Err(malformed()); }
    Ok(PullPage { events, has_more })
}

pub(crate) fn ack_cursor(ctx: &SyncContext, server_seq: i64, signing: &SigningKey) -> Result<(), EngineError> {
    ack(ctx, server_seq, signing)
}

fn ack(ctx: &SyncContext, server_seq: i64, signing: &SigningKey) -> Result<(), EngineError> {
    let body = json!({"device_id": ctx.device_id, "server_seq": server_seq});
    request_json(
        &ctx.http,
        reqwest::Method::POST,
        &http_url(&ctx.server, "/v1/msync/ack"),
        &ctx.session_token,
        Some(&body),
        Some(signing),
    )?;
    Ok(())
}

struct PushResponse {
    results: Vec<PushResult>,
    device_seq_gap: bool,
}

struct PushResult {
    event_id: String,
    status: String,
    server_seq: Option<i64>,
    server_revision: Option<i64>,
    conflict_id: Option<String>,
}

fn push(ctx: &SyncContext, device_id: &str, events: Vec<Value>, signing: &SigningKey) -> Result<PushResponse, EngineError> {
    let body = json!({"device_id": device_id, "events": events});
    let value = request_json(
        &ctx.http,
        reqwest::Method::POST,
        &http_url(&ctx.server, "/v1/msync/push"),
        &ctx.session_token,
        Some(&body),
        Some(signing),
    )?;
    let results = value
        .get("results")
        .and_then(Value::as_array)
        .map(|array| {
            array
                .iter()
                .map(|result| PushResult {
                    event_id: result.get("event_id").and_then(Value::as_str).unwrap_or_default().to_string(),
                    status: result.get("status").and_then(Value::as_str).unwrap_or("rejected").to_string(),
                    server_seq: result.get("server_seq").and_then(Value::as_i64),
                    server_revision: result.get("object_revision").and_then(Value::as_i64),
                    conflict_id: result.get("conflict_id").and_then(Value::as_str).map(str::to_string),
                })
                .collect()
        })
        .unwrap_or_default();
    let device_seq_gap = value
        .get("device_seq_gap")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    Ok(PushResponse { results, device_seq_gap })
}

// ------------------------------------------------- local-first memory writes --

/// Record a local-first memory write: seals the content with K_MEMORY, stores
/// the encrypted mirror + sealed outbox payload in one transaction, and lets
/// the engine push it. This is the integration point for local-first writes.
pub fn local_memory_write(
    vault: &SharedVault,
    server: &str,
    account_id: &str,
    operation: &str,
    record_id: &str,
    content: Option<&str>,
    meta: Option<&Value>,
    source_agent: Option<&str>,
    sync_payload: &Value,
) -> Result<Value, VaultError> {
    let memory_key = vault.memory_key()?;
    let aad = content_aad(sync_payload, record_id);
    let sealed_content = content
        .map(|content| seal_random(&memory_key, content.as_bytes(), aad.as_bytes()))
        .transpose()?;
    let sealed_meta = meta.map(|meta| seal_random(&memory_key, meta.to_string().as_bytes(), aad.as_bytes())).transpose()?;
    // Signed-out / pure-local workspace write: persist directly into local SQLCipher
    // without requiring a cloud sync.owner or polluting sync_outbox.
    if server.trim().is_empty() {
        let local_acct = if account_id.trim().is_empty() {
            "local"
        } else {
            account_id
        };
        let event = vault.with_store(|store| {
            store.record_memory_write_local_only(
                local_acct,
                record_id,
                operation,
                source_agent,
                sealed_content.as_deref(),
                sealed_meta.as_deref(),
                Some(&aad),
            )
        })?;
        return Ok(json!({
            "event_id": event.event_id,
            "device_seq": 0,
            "local_revision": event.local_revision,
            "queued": false,
            "local_only": true,
        }));
    }
    let event_key = vault.event_key()?;
    let sealed_payload = seal_payload(&event_key, &sync_payload.to_string())?;
    let event = vault.with_store(|store| {
        store.ensure_sync_owner(server, account_id)?;
        store.record_memory_write_with_aad(
            account_id,
            record_id,
            operation,
            source_agent,
            sealed_content.as_deref(),
            sealed_meta.as_deref(),
            Some(&aad),
            &sealed_payload,
        )
    })?;
    // Immediately wake the background sync engine for zero-delay async cloud upload.
    notify_sync_engine();
    Ok(json!({
        "event_id": event.event_id,
        "device_seq": event.device_seq,
        "local_revision": event.local_revision,
        "queued": true,
    }))
}

/// Verify a remote device signature (used by tests and tooling).
#[allow(dead_code)]
pub fn verify_event_signature(public_key_hex: &str, device_id: &str, event: &Value, signature_hex: &str) -> bool {
    let Ok(public_bytes) = decode_public(public_key_hex) else { return false };
    let Ok(verifying) = VerifyingKey::from_bytes(&public_bytes) else { return false };
    let digest = event_signature_digest(event, device_id);
    let Ok(signature_bytes) = decode_signature(signature_hex) else { return false };
    let Ok(signature) = Signature::from_slice(&signature_bytes) else { return false };
    verifying.verify_strict(&digest, &signature).is_ok()
}

fn decode_public(hex_text: &str) -> Result<[u8; 32], ()> {
    let bytes = crate::vault::keys::decode_hex_64(hex_text).ok_or(())?;
    Ok(bytes)
}

fn decode_signature(hex_text: &str) -> Result<Vec<u8>, ()> {
    crate::vault::keys::decode_hex_bytes(hex_text).ok_or(())
}

// ------------------------------------------------------------------- tests --

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::crypto::SymmetricKey;
    use crate::vault::keys::KeySource;
    use crate::vault::Vault;
    use tempfile::tempdir;

    fn test_vault() -> (tempfile::TempDir, SharedVault) {
        let dir = tempdir().unwrap();
        let vault = Arc::new(Vault::new(
            dir.path().join("vault.db"),
            KeySource::Ephemeral { key: SymmetricKey::random().unwrap() },
        ));
        vault.unlock().unwrap();
        (dir, vault)
    }

    #[test]
    fn local_memory_write_queues_event_and_seals_payload() {
        let (_dir, vault) = test_vault();
        let result = local_memory_write(
            &vault,
            "https://example.test",
            "acct-1",
            "create",
            "rec-1",
            Some("memory body"),
            None,
            Some("claude-code"),
            &json!({"content": "memory body", "source_agent": "claude-code"}),
        )
        .unwrap();
        assert_eq!(result.get("queued").and_then(Value::as_bool), Some(true));
        // The stored payload must be sealed, not plaintext.
        let vault_ref = vault.clone();
        let raw = vault_ref
            .with_store(|store| {
                store.outbox_payload_by_event_id(result.get("event_id").and_then(Value::as_str).unwrap())
            })
            .unwrap()
            .unwrap();
        assert!(raw.starts_with("enc1:"), "payload must be sealed at rest");
        assert!(!raw.contains("memory body"));
        // And must open back to the original JSON.
        let event_key = vault.event_key().unwrap();
        let opened = open_payload(&event_key, &raw).unwrap();
        assert_eq!(opened.get("content").and_then(Value::as_str), Some("memory body"));
    }

    #[test]
    fn local_write_requires_unlocked_vault() {
        let (_dir, vault) = test_vault();
        vault.lock().unwrap();
        let error = local_memory_write(&vault, "https://example.test", "a", "create", "r", Some("c"), None, None, &json!({})).unwrap_err();
        assert!(matches!(error, VaultError::Locked));
    }

    #[test]
    fn device_keys_are_generated_once_and_deterministic() {
        let (_dir, vault) = test_vault();
        let (public1, signing1) = ensure_device_keys(&vault).unwrap();
        let (public2, signing2) = ensure_device_keys(&vault).unwrap();
        assert_eq!(public1, public2);
        assert_eq!(signing1.verifying_key(), signing2.verifying_key());
        assert_eq!(public1.len(), 64);
    }

    #[test]
    fn signature_verify_roundtrip_and_forgery() {
        let (_dir, vault) = test_vault();
        let (public_hex, signing) = ensure_device_keys(&vault).unwrap();
        let payload = r#"{"content":"x"}"#;
        let mut event = json!({"event_id":"evt-1", "entity_type":"memory", "entity_id":"r1", "operation":"create", "base_revision":null, "local_revision":1, "device_seq":3, "schema_version":1, "payload_hash":payload_hash_hex(payload)});
        let signature = sign_event(&signing, "dev-1", &event);
        assert!(verify_event_signature(&public_hex, "dev-1", &event, &signature));
        event["entity_id"] = json!("r2");
        assert!(!verify_event_signature(&public_hex, "dev-1", &event, &signature));
        assert!(!verify_event_signature(&public_hex, "dev-1", &event, &format!("{}aa", &signature[..signature.len() - 2])));
    }

    #[test]
    fn signature_digest_matches_server_vector() {
        let event = json!({"event_id":"event-1", "entity_type":"memory", "entity_id":"m-1", "operation":"upsert", "base_revision":null, "local_revision":1, "device_seq":1, "schema_version":1, "payload_hash":payload_hash_hex("{}")});
        assert_eq!(crate::vault::keys::encode_hex(&event_signature_digest(&event, "device-1")), "4ff7f3b5ba31a83a48cc2d719517775031ad0b8fab5e3872958d8261bacf244f");
    }

    #[test]
    fn enrollment_digest_matches_server_vector() {
        assert_eq!(crate::vault::keys::encode_hex(&enrollment_digest("test-token", "device-1", &"11".repeat(32))), "1a2c2c34ecd2e90cbdccf35a665af761a944a614fb9ad838937d096cab9e7035");
    }

    #[test]
    fn request_digest_matches_server_vector() {
        let session = "4c5dc9b7708905f77f5e5d16316b5dfb425e68cb326dcd55a860e90a7707031e";
        assert_eq!(crate::vault::keys::encode_hex(&request_digest(session, "GET", "/v1/msync/pull?cursor=0&limit=100&device_id=d", &payload_hash_hex(""), "1796070000000", "00000000000000000000000000000001")), "fe6d10e3badce14901536ff2ab1d050cf32f9bd2f650f6be54c4fb9c870f0a70");
    }

    #[test]
    fn request_json_signs_actual_method_target_and_body() {
        use std::io::{Read, Write};
        use sha2::{Digest, Sha256};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let signing = SigningKey::from_bytes(&[7; 32]);
        let verifying = signing.verifying_key();
        let worker = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut bytes = Vec::new();
            let header_end = loop {
                let mut part = [0u8; 4096];
                let n = stream.read(&mut part).unwrap();
                assert!(n > 0);
                bytes.extend_from_slice(&part[..n]);
                if let Some(index) = bytes.windows(4).position(|w| w == b"\r\n\r\n") { break index + 4; }
            };
            let headers = String::from_utf8(bytes[..header_end].to_vec()).unwrap();
            let get = |name: &str| headers.lines().find_map(|line| line.split_once(':').filter(|(key, _)| key.eq_ignore_ascii_case(name)).map(|(_, value)| value.trim().to_owned())).unwrap();
            let length: usize = get("content-length").parse().unwrap();
            while bytes.len() - header_end < length {
                let mut part = [0u8; 4096]; let n = stream.read(&mut part).unwrap(); assert!(n > 0); bytes.extend_from_slice(&part[..n]);
            }
            assert!(headers.starts_with("POST /v1/msync/ack?x=1 HTTP/1.1\r\n"));
            let session = crate::vault::keys::encode_hex(&Sha256::digest(b"test-token"));
            let hash = crate::vault::keys::encode_hex(&Sha256::digest(&bytes[header_end..header_end + length]));
            let signature = Signature::from_slice(&decode_signature(&get("x-mipo-signature")).unwrap()).unwrap();
            assert!(verifying.verify_strict(&request_digest(&session, "POST", "/v1/msync/ack?x=1", &hash, &get("x-mipo-time"), &get("x-mipo-nonce")), &signature).is_ok());
            stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{\"ok\":true}").unwrap();
        });
        let http = reqwest::blocking::Client::builder().no_proxy().build().unwrap();
        let result = request_json(&http, reqwest::Method::POST, &format!("http://{address}/v1/msync/ack?x=1"), "test-token", Some(&json!({"device_id":"d","server_seq":0})), Some(&signing)).unwrap();
        assert_eq!(result["ok"], true);
        worker.join().unwrap();
    }

    #[test]
    fn inbox_payload_rejects_corrupt_or_non_object_data() {
        let key = SymmetricKey::random().unwrap();
        assert!(decode_inbox_payload(&key, "not-json").is_err());
        assert!(decode_inbox_payload(&key, "[]").is_err());
        assert!(decode_inbox_payload(&key, "enc1:broken").is_err());
        assert_eq!(decode_inbox_payload(&key, "{\"ok\":true}").unwrap()["ok"], true);
    }

    #[test]
    fn received_event_is_sealed_before_entering_inbox() {
        let (_dir, vault) = test_vault();
        let event = WireEvent {
            server_seq: 1, event_id: "e".into(), device_id: "d".into(), entity_type: "memory".into(),
            entity_id: "r".into(), operation: "create".into(), base_revision: None, local_revision: 1,
            device_seq: 1, schema_version: 1, object_revision: Some(1),
            payload: r#"{"body":"sensitive memory"}"#.into(),
            payload_hash: None, signature: None, signature_version: None, device_public_key: None,
        };
        insert_encrypted_inbox(&vault, &event).unwrap();
        insert_encrypted_inbox(&vault, &event).unwrap();
        let pending = vault.with_store(|store| store.inbox_pending()).unwrap();
        assert_eq!(pending.len(), 1);
        assert!(pending[0].payload.starts_with("enc1:"));
        assert!(!pending[0].payload.contains("sensitive memory"));
        assert_eq!(decode_inbox_payload(&vault.event_key().unwrap(), &pending[0].payload).unwrap()["body"], "sensitive memory");
    }

    #[test]
    fn applied_record_preserves_encrypted_metadata_and_aad() {
        let (_dir, vault) = test_vault();
        let record = json!({"id":"r","title":"A title","body":"Full private body","source_agent":"codex","project":"demo"});
        let payload = json!({"format":"mipo.memory.snapshot.v1","account_id":"account-a","device_id":"device-a","schema_version":1,"record":record});
        let event = WireEvent {
            server_seq: 1, event_id: "e".into(), device_id: "device-a".into(), entity_type: "memory".into(),
            entity_id: "r".into(), operation: "snapshot".into(), base_revision: None, local_revision: 1,
            device_seq: 1, schema_version: 1, object_revision: Some(1), payload: payload.to_string(),
            payload_hash: None, signature: None, signature_version: None, device_public_key: None,
        };
        insert_encrypted_inbox(&vault, &event).unwrap();
        apply_inbox(&vault, "account-a").unwrap();
        let stored = vault.with_store(|store| store.sealed_memory_record("account-a", "r")).unwrap().unwrap();
        assert!(!stored.deleted);
        let key = vault.memory_key().unwrap();
        let aad = stored.meta_aad.as_deref().unwrap();
        let opened = open_sealed(&key, stored.meta.as_deref().unwrap(), aad.as_bytes()).unwrap();
        assert_eq!(serde_json::from_slice::<Value>(&opened).unwrap(), payload["record"]);
        let content = open_sealed(&key, stored.content.as_deref().unwrap(), stored.content_aad.as_deref().unwrap().as_bytes()).unwrap();
        assert_eq!(&content[..], b"Full private body");
        assert!(vault.with_store(|store| store.sealed_memory_record("other", "r")).unwrap().is_none());
    }

    #[test]
    fn inbox_account_is_taken_from_session_and_mismatches_fail() {
        let mut valid = json!({});
        bind_inbox_account(&mut valid, "account-a").unwrap();
        assert_eq!(valid["account_id"], "account-a");
        assert!(bind_inbox_account(&mut valid, "account-b").is_err());
        let mut invalid = json!({"account_id": 7});
        assert!(bind_inbox_account(&mut invalid, "account-a").is_err());
    }

    #[test]
    fn pull_page_rejects_missing_and_non_contiguous_events() {
        let event = json!({"server_seq":1,"event_id":"e","device_id":"d","entity_type":"memory","entity_id":"r","operation":"create","object_revision":1,"payload":{}});
        assert_eq!(parse_pull_page(&json!({"events":[event.clone()],"has_more":false}), 0).unwrap().events.len(), 1);
        assert!(parse_pull_page(&json!({"events":[event.clone()],"has_more":false}), 1).is_err());
        let mut invalid = event;
        invalid.as_object_mut().unwrap().remove("payload");
        assert!(parse_pull_page(&json!({"events":[invalid],"has_more":false}), 0).is_err());
        assert!(parse_pull_page(&json!({"events":[],"has_more":true}), 0).is_err());
        assert!(parse_pull_page(&json!({}), 0).is_err());
    }

    #[test]
    fn ensure_device_session_recovers_from_key_mismatch_and_rotates_when_lost() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::sync::atomic::{AtomicBool, Ordering};

        // Shared in-memory server table: device_id -> public_key
        let enrolled: Arc<Mutex<std::collections::HashMap<String, String>>> =
            Arc::new(Mutex::new(std::collections::HashMap::new()));
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let enrolled_bg = Arc::clone(&enrolled);

        let srv = thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                        let mut raw = Vec::new();
                        let mut buf = [0_u8; 4096];
                        let mut expected_total = None;
                        while let Ok(n) = stream.read(&mut buf) {
                            if n == 0 {
                                break;
                            }
                            raw.extend_from_slice(&buf[..n]);
                            if expected_total.is_none()
                                && let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n")
                            {
                                let hdrs = String::from_utf8_lossy(&raw[..pos]);
                                let cl: usize = hdrs
                                    .lines()
                                    .find_map(|l| {
                                        let (k, v) = l.split_once(':')?;
                                        if k.eq_ignore_ascii_case("content-length") {
                                            v.trim().parse().ok()
                                        } else {
                                            None
                                        }
                                    })
                                    .unwrap_or(0);
                                expected_total = Some(pos + 4 + cl);
                            }
                            if let Some(tot) = expected_total
                                && raw.len() >= tot
                            {
                                break;
                            }
                        }
                        let body_start = raw
                            .windows(4)
                            .position(|w| w == b"\r\n\r\n")
                            .map(|p| p + 4)
                            .unwrap_or(raw.len());
                        let body: Value =
                            serde_json::from_slice(&raw[body_start..]).unwrap_or_else(|_| json!({}));
                        let dev_id = body["device_id"].as_str().unwrap_or("").to_owned();
                        let pub_key = body["public_key"].as_str().unwrap_or("").to_owned();
                        let mut tbl = enrolled_bg.lock().unwrap();
                        let (status_line, resp_body) = match tbl.get(&dev_id) {
                            Some(existing) if !existing.eq_ignore_ascii_case(&pub_key) => (
                                "HTTP/1.1 409 Conflict",
                                json!({"error":{"code":"DEVICE_KEY_MISMATCH","message":"key mismatch"}}).to_string(),
                            ),
                            _ => {
                                tbl.insert(dev_id.clone(), pub_key.clone());
                                (
                                    "HTTP/1.1 200 OK",
                                    json!({"enrolled":true,"device_id":dev_id}).to_string(),
                                )
                            }
                        };
                        let resp = format!(
                            "{status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp_body}",
                            resp_body.len()
                        );
                        let _ = stream.write_all(resp.as_bytes());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });

        let http = reqwest::blocking::Client::builder().no_proxy().build().unwrap();
        let make_ctx = |account: &str, token: &str| SyncContext {
            http: http.clone(),
            server: format!("http://{addr}"),
            session_token: token.to_owned(),
            account_id: account.to_owned(),
            device_id: "device-machine-001".to_owned(),
            device_name: "Test Machine".to_owned(),
        };

        // Case 1 (Recovery A): sibling vault.db holds the originally enrolled key;
        // vault-acct-official-1.db has a different key -> recovers sibling key transparently.
        let dir1 = tempdir().unwrap();
        let master = SymmetricKey::random().unwrap();
        let legacy_vault = Arc::new(Vault::new(
            dir1.path().join("vault.db"),
            KeySource::Ephemeral { key: SymmetricKey::from_bytes(*master.as_bytes()) },
        ));
        legacy_vault.unlock().unwrap();
        let (legacy_pub, _) = ensure_device_keys(&legacy_vault).unwrap();
        enrolled
            .lock()
            .unwrap()
            .insert("device-machine-001".to_owned(), legacy_pub.clone());

        let acct_vault = Arc::new(Vault::new(
            dir1.path().join("vault-acct-official-1.db"),
            KeySource::Ephemeral { key: SymmetricKey::from_bytes(*master.as_bytes()) },
        ));
        acct_vault.unlock().unwrap();
        // Force a conflicting key in acct_vault so it triggers 409 DEVICE_KEY_MISMATCH
        let conflicting = SigningKey::generate(&mut rand_core::OsRng);
        let conflicting_pub = crate::vault::keys::encode_hex(conflicting.verifying_key().as_bytes());
        save_device_key_row(&acct_vault, "device-identity", &conflicting_pub, &conflicting).unwrap();

        clear_enrollment_cache();
        let (rec_pub, _, rec_ctx) =
            ensure_device_session(&acct_vault, &make_ctx("1", "tok-case-1")).unwrap();
        assert_eq!(rec_pub, legacy_pub, "should adopt matching key from sibling vault.db");
        assert_eq!(rec_ctx.device_id, "device-machine-001");

        // Case 2 (Recovery B): NO sibling vault has the old server key (e.g. fresh Windows vault)
        // -> rotates to collision-free `<base>-k<pub10>`, persists it, and reuses it next call.
        let dir2 = tempdir().unwrap();
        let fresh_vault = Arc::new(Vault::new(
            dir2.path().join("vault-acct-official-6.db"),
            KeySource::Ephemeral { key: SymmetricKey::random().unwrap() },
        ));
        fresh_vault.unlock().unwrap();
        let (fresh_pub_before, _) = ensure_device_keys(&fresh_vault).unwrap();
        assert_ne!(fresh_pub_before, legacy_pub);

        clear_enrollment_cache();
        let (rot_pub, _, rot_ctx) =
            ensure_device_session(&fresh_vault, &make_ctx("6", "tok-case-2")).unwrap();
        assert_ne!(rot_ctx.device_id, "device-machine-001");
        assert!(rot_ctx.device_id.starts_with("device-machine-001-k"));
        assert_eq!(
            enrolled.lock().unwrap().get(&rot_ctx.device_id).map(String::as_str),
            Some(rot_pub.as_str())
        );

        // Subsequent session (after restart/cache clear) reuses the exact persisted rotated id + key.
        clear_enrollment_cache();
        let (rot_pub2, _, rot_ctx2) =
            ensure_device_session(&fresh_vault, &make_ctx("6", "tok-case-2-restarted")).unwrap();
        assert_eq!(rot_ctx2.device_id, rot_ctx.device_id);
        assert_eq!(rot_pub2, rot_pub);

        stop.store(true, Ordering::Relaxed);
        let _ = srv.join();
    }

    #[test]
    fn ensure_device_session_stays_consistent_across_vault_local_and_account_switch() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::sync::atomic::{AtomicBool, Ordering};

        // Enforces BOTH `409 DEVICE_KEY_MISMATCH` AND `403 DEVICE_SESSION_MISMATCH`
        // (exact `msync_session_devices` binding per Bearer token!).
        let devices: Arc<Mutex<std::collections::HashMap<String, String>>> =
            Arc::new(Mutex::new(std::collections::HashMap::new()));
        let session_bindings: Arc<Mutex<std::collections::HashMap<String, String>>> =
            Arc::new(Mutex::new(std::collections::HashMap::new()));
        // Pre-seed stale key for base device_id so first enroll hits 409 and rotates.
        devices
            .lock()
            .unwrap()
            .insert("device-win-001".to_owned(), "ff".repeat(32));

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let devices_bg = Arc::clone(&devices);
        let sessions_bg = Arc::clone(&session_bindings);

        let srv = thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                        let mut raw = Vec::new();
                        let mut buf = [0_u8; 4096];
                        let mut expected_total = None;
                        while let Ok(n) = stream.read(&mut buf) {
                            if n == 0 {
                                break;
                            }
                            raw.extend_from_slice(&buf[..n]);
                            if expected_total.is_none()
                                && let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n")
                            {
                                let hdrs = String::from_utf8_lossy(&raw[..pos]);
                                let cl: usize = hdrs
                                    .lines()
                                    .find_map(|l| {
                                        let (k, v) = l.split_once(':')?;
                                        if k.eq_ignore_ascii_case("content-length") {
                                            v.trim().parse().ok()
                                        } else {
                                            None
                                        }
                                    })
                                    .unwrap_or(0);
                                expected_total = Some(pos + 4 + cl);
                            }
                            if let Some(tot) = expected_total
                                && raw.len() >= tot
                            {
                                break;
                            }
                        }
                        let header_end = raw
                            .windows(4)
                            .position(|w| w == b"\r\n\r\n")
                            .unwrap_or(raw.len());
                        let hdrs = String::from_utf8_lossy(&raw[..header_end]);
                        let token = hdrs
                            .lines()
                            .find_map(|l| {
                                let (k, v) = l.split_once(':')?;
                                if k.eq_ignore_ascii_case("authorization") {
                                    Some(v.trim().to_owned())
                                } else {
                                    None
                                }
                            })
                            .unwrap_or_default();
                        let body = if header_end + 4 <= raw.len() {
                            serde_json::from_slice::<Value>(&raw[header_end + 4..]).unwrap_or_else(|_| json!({}))
                        } else {
                            json!({})
                        };
                        let dev_id = body["device_id"].as_str().unwrap_or("").to_owned();
                        let pub_key = body["public_key"].as_str().unwrap_or("").to_owned();
                        let mut sess = sessions_bg.lock().unwrap();
                        let mut devs = devices_bg.lock().unwrap();

                        let (status_line, resp_body) = if sess
                            .get(&token)
                            .is_some_and(|bound| bound != &dev_id)
                        {
                            (
                                "HTTP/1.1 403 Forbidden",
                                json!({"error":{"code":"DEVICE_SESSION_MISMATCH","message":"This session is bound to another device"}}).to_string(),
                            )
                        } else if devs
                            .get(&dev_id)
                            .is_some_and(|existing| !existing.eq_ignore_ascii_case(&pub_key))
                        {
                            (
                                "HTTP/1.1 409 Conflict",
                                json!({"error":{"code":"DEVICE_KEY_MISMATCH","message":"key mismatch"}}).to_string(),
                            )
                        } else {
                            devs.insert(dev_id.clone(), pub_key.clone());
                            sess.insert(token, dev_id.clone());
                            (
                                "HTTP/1.1 200 OK",
                                json!({"enrolled":true,"device_id":dev_id}).to_string(),
                            )
                        };
                        let resp = format!(
                            "{status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp_body}",
                            resp_body.len()
                        );
                        let _ = stream.write_all(resp.as_bytes());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });

        let dir = tempdir().unwrap();
        let master = SymmetricKey::random().unwrap();
        let http = reqwest::blocking::Client::builder().no_proxy().build().unwrap();
        let ctx = SyncContext {
            http,
            server: format!("http://{addr}"),
            session_token: "tok-persistent-session".to_owned(),
            account_id: "1".to_owned(),
            device_id: "device-win-001".to_owned(),
            device_name: "Windows PC".to_owned(),
        };

        // 1. Startup runs on `vault-local.db`: hits 409, rotates & binds session to `device-win-001-k...`
        let local_vault = Arc::new(Vault::new(
            dir.path().join("vault-local.db"),
            KeySource::Ephemeral { key: SymmetricKey::from_bytes(*master.as_bytes()) },
        ));
        local_vault.unlock().unwrap();
        clear_enrollment_cache();
        let (pub1, _, ctx1) = ensure_device_session(&local_vault, &ctx).unwrap();
        assert!(ctx1.device_id.starts_with("device-win-001-k"));

        // 2. `account.restore` switches active vault to `vault-acct-official-1.db` keeping the
        //    EXACT SAME session token. Calling `ensure_device_session` MUST reuse the exact
        //    rotated device_id & key from `vault-local.db` with ZERO 403 DEVICE_SESSION_MISMATCH!
        let acct_vault = Arc::new(Vault::new(
            dir.path().join("vault-acct-official-1.db"),
            KeySource::Ephemeral { key: SymmetricKey::from_bytes(*master.as_bytes()) },
        ));
        acct_vault.unlock().unwrap();
        clear_enrollment_cache();
        let (pub2, _, ctx2) = ensure_device_session(&acct_vault, &ctx).unwrap();
        assert_eq!(ctx2.device_id, ctx1.device_id);
        assert_eq!(pub2, pub1);

        stop.store(true, Ordering::Relaxed);
        let _ = srv.join();
    }
}
