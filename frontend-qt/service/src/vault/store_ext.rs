//! Extended VaultStore operations: checkpointing, master-key rotation, legacy
//! cache.db migration, local-first memory queries, multi-category encrypted
//! entities, conflict listing, per-category policies, known device keys, and
//! resumable file-transfer metadata.

#![allow(dead_code)]
use crate::vault::crypto::{SymmetricKey, open_sealed, seal_random};
use crate::vault::keys::{Subkeys, base64_decode, base64_encode, encode_hex};
use crate::vault::store::{OutboxEvent, SealedMemoryRecord, VaultStore, now_ms};
use crate::vault::VaultError;
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde_json::{Value, json};
use std::path::Path;

const EVENT_PAYLOAD_CONTEXT: &[u8] = b"mipo/vault/v1/event-payload";
const DEVICE_PRIVATE_CONTEXT: &str = "mipo/vault/v1/device-private";

pub const SUPPORTED_SYNC_CATEGORIES: [&str; 10] = [
    "memory",
    "memory_relations",
    "memory_history",
    "agent_config",
    "agent_permissions",
    "skills",
    "app_preferences",
    "app_spec",
    "files",
    "attachments",
];

#[derive(Debug, Clone)]
pub struct SealedMemoryRow {
    pub record_id: String,
    pub revision: i64,
    pub deleted: bool,
    pub source_agent: Option<String>,
    pub content: Option<Vec<u8>>,
    pub meta: Option<Vec<u8>>,
    pub content_aad: Option<String>,
    pub meta_aad: Option<String>,
    pub key_version: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone)]
pub struct LocalConflict {
    pub conflict_id: String,
    pub entity_type: String,
    pub entity_id: String,
    pub base_revision: i64,
    pub incoming_event_id: String,
    pub incoming_payload: String,
    pub server_revision: Option<i64>,
    pub state: String,
    pub created_at: i64,
}

#[derive(Debug, Clone)]
pub struct FileTransferRow {
    pub file_id: String,
    pub account_id: String,
    pub session_id: Option<String>,
    pub file_name: String,
    pub mime_type: String,
    pub size_bytes: i64,
    pub sha256: String,
    pub chunk_size: i64,
    pub total_chunks: i64,
    pub uploaded_chunks: Vec<i64>,
    pub state: String,
    pub local_encrypted_path: String,
    pub version: i64,
    pub deleted: bool,
    pub updated_at: i64,
}

fn rewrap_enc1(old_key: &SymmetricKey, new_key: &SymmetricKey, stored: &str) -> Result<String, VaultError> {
    if let Some(b64) = stored.strip_prefix("enc1:") {
        let bytes = base64_decode(b64).ok_or(VaultError::Crypto(crate::vault::crypto::CryptoError::Malformed))?;
        let plain = open_sealed(old_key, &bytes, EVENT_PAYLOAD_CONTEXT)?;
        let sealed = seal_random(new_key, &plain, EVENT_PAYLOAD_CONTEXT)?;
        return Ok(format!("enc1:{}", base64_encode(&sealed)));
    }
    let sealed = seal_random(new_key, stored.as_bytes(), EVENT_PAYLOAD_CONTEXT)?;
    Ok(format!("enc1:{}", base64_encode(&sealed)))
}

impl VaultStore {
    pub fn checkpoint_truncate(&mut self) -> Result<(), VaultError> {
        self.conn()
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .map_err(|e| VaultError::Sqlite(e.to_string()))
    }

    pub fn key_version(&self) -> u32 {
        self.meta_get("vault.key_version")
            .ok()
            .flatten()
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(1)
    }

    /// Re-encrypt every application-layer ciphertext and re-key SQLCipher
    /// atomically from `old_subkeys` to `new_subkeys`.
    pub fn rotate_keys(
        &mut self,
        old_subkeys: &Subkeys,
        new_subkeys: &Subkeys,
        new_version: u32,
    ) -> Result<(), VaultError> {
        let tx = self
            .conn()
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;

        // 1. memory_records (K_MEMORY)
        let mut mem_updates: Vec<(String, String, Option<Vec<u8>>, Option<Vec<u8>>)> = Vec::new();
        {
            let mut stmt = tx
                .prepare("SELECT account_id, record_id, sealed_content, sealed_meta, content_aad, meta_aad FROM memory_records")
                .map_err(|e| VaultError::Sqlite(e.to_string()))?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, Option<Vec<u8>>>(2)?,
                        row.get::<_, Option<Vec<u8>>>(3)?,
                        row.get::<_, Option<String>>(4)?,
                        row.get::<_, Option<String>>(5)?,
                    ))
                })
                .map_err(|e| VaultError::Sqlite(e.to_string()))?;
            for row in rows {
                let (acct, id, content, meta, c_aad, m_aad) = row.map_err(|e| VaultError::Sqlite(e.to_string()))?;
                let new_content = match (content, c_aad.as_deref()) {
                    (Some(blob), Some(aad)) => {
                        let plain = open_sealed(&old_subkeys.memory, &blob, aad.as_bytes())?;
                        Some(seal_random(&new_subkeys.memory, &plain, aad.as_bytes())?)
                    }
                    (other, _) => other,
                };
                let new_meta = match (meta, m_aad.as_deref()) {
                    (Some(blob), Some(aad)) => {
                        let plain = open_sealed(&old_subkeys.memory, &blob, aad.as_bytes())?;
                        Some(seal_random(&new_subkeys.memory, &plain, aad.as_bytes())?)
                    }
                    (other, _) => other,
                };
                mem_updates.push((acct, id, new_content, new_meta));
            }
        }
        for (acct, id, content, meta) in mem_updates {
            tx.execute(
                "UPDATE memory_records SET sealed_content=?3, sealed_meta=?4, key_version=?5 WHERE account_id=?1 AND record_id=?2",
                rusqlite::params![acct, id, content, meta, new_version as i64],
            )
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        }

        // 2. sync_entities (K_MEMORY)
        let mut ent_updates: Vec<(String, String, String, Option<Vec<u8>>)> = Vec::new();
        {
            let mut stmt = tx
                .prepare("SELECT account_id, entity_type, entity_id, sealed_payload, aad FROM sync_entities")
                .map_err(|e| VaultError::Sqlite(e.to_string()))?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, Option<Vec<u8>>>(3)?,
                        row.get::<_, Option<String>>(4)?,
                    ))
                })
                .map_err(|e| VaultError::Sqlite(e.to_string()))?;
            for row in rows {
                let (acct, et, eid, blob, aad) = row.map_err(|e| VaultError::Sqlite(e.to_string()))?;
                let new_blob = match (blob, aad.as_deref()) {
                    (Some(b), Some(a)) => {
                        let plain = open_sealed(&old_subkeys.memory, &b, a.as_bytes())?;
                        Some(seal_random(&new_subkeys.memory, &plain, a.as_bytes())?)
                    }
                    (other, _) => other,
                };
                ent_updates.push((acct, et, eid, new_blob));
            }
        }
        for (acct, et, eid, blob) in ent_updates {
            tx.execute(
                "UPDATE sync_entities SET sealed_payload=?4, key_version=?5 WHERE account_id=?1 AND entity_type=?2 AND entity_id=?3",
                rusqlite::params![acct, et, eid, blob, new_version as i64],
            )
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        }

        // 3. sync_outbox, sync_inbox, sync_conflicts (K_EVENT)
        let mut outbox_updates = Vec::new();
        {
            let mut stmt = tx.prepare("SELECT event_id, payload FROM sync_outbox").map_err(|e| VaultError::Sqlite(e.to_string()))?;
            for row in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).map_err(|e| VaultError::Sqlite(e.to_string()))? {
                let (id, payload) = row.map_err(|e| VaultError::Sqlite(e.to_string()))?;
                outbox_updates.push((id, rewrap_enc1(&old_subkeys.event, &new_subkeys.event, &payload)?));
            }
        }
        for (id, payload) in outbox_updates {
            tx.execute("UPDATE sync_outbox SET payload=?2 WHERE event_id=?1", rusqlite::params![id, payload])
                .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        }

        let mut inbox_updates = Vec::new();
        {
            let mut stmt = tx.prepare("SELECT server_seq, payload FROM sync_inbox").map_err(|e| VaultError::Sqlite(e.to_string()))?;
            for row in stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))).map_err(|e| VaultError::Sqlite(e.to_string()))? {
                let (seq, payload) = row.map_err(|e| VaultError::Sqlite(e.to_string()))?;
                inbox_updates.push((seq, rewrap_enc1(&old_subkeys.event, &new_subkeys.event, &payload)?));
            }
        }
        for (seq, payload) in inbox_updates {
            tx.execute("UPDATE sync_inbox SET payload=?2 WHERE server_seq=?1", rusqlite::params![seq, payload])
                .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        }

        let mut conflict_updates = Vec::new();
        {
            let mut stmt = tx.prepare("SELECT conflict_id, incoming_payload FROM sync_conflicts").map_err(|e| VaultError::Sqlite(e.to_string()))?;
            for row in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).map_err(|e| VaultError::Sqlite(e.to_string()))? {
                let (cid, payload) = row.map_err(|e| VaultError::Sqlite(e.to_string()))?;
                conflict_updates.push((cid, rewrap_enc1(&old_subkeys.event, &new_subkeys.event, &payload)?));
            }
        }
        for (cid, payload) in conflict_updates {
            tx.execute("UPDATE sync_conflicts SET incoming_payload=?2 WHERE conflict_id=?1", rusqlite::params![cid, payload])
                .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        }

        // 4. device_keys (K_EVENT)
        let mut dev_updates = Vec::new();
        {
            let mut stmt = tx.prepare("SELECT device_id, sealed_private FROM device_keys").map_err(|e| VaultError::Sqlite(e.to_string()))?;
            for row in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?))).map_err(|e| VaultError::Sqlite(e.to_string()))? {
                let (did, blob) = row.map_err(|e| VaultError::Sqlite(e.to_string()))?;
                let plain = crate::vault::keys::open_secret(&old_subkeys.event, &blob, DEVICE_PRIVATE_CONTEXT)?;
                let sealed = crate::vault::keys::seal_secret(&new_subkeys.event, &plain, DEVICE_PRIVATE_CONTEXT)?;
                dev_updates.push((did, sealed));
            }
        }
        for (did, sealed) in dev_updates {
            tx.execute("UPDATE device_keys SET sealed_private=?2 WHERE device_id=?1", rusqlite::params![did, sealed])
                .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        }

        tx.execute(
            "INSERT INTO meta(key, value) VALUES('vault.key_version', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [new_version.to_string()],
        )
        .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        tx.commit().map_err(|e| VaultError::Sqlite(e.to_string()))?;

        // 5. Re-key SQLCipher pages to new K_DB and flush WAL.
        self.conn()
            .execute_batch(&format!(
                "PRAGMA rekey = \"x'{}'\"; PRAGMA wal_checkpoint(TRUNCATE);",
                encode_hex(new_subkeys.db.as_bytes())
            ))
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        Ok(())
    }

    /// Safely import legacy `cache.db` `rejected` entries into the encrypted
    /// vault once without deleting or modifying the source file.
    pub fn migrate_legacy_rejected_cache(&mut self, legacy_db: &Path) -> Result<usize, VaultError> {
        if self.meta_get("vault.legacy_cache_migrated")?.as_deref() == Some("1") {
            return Ok(0);
        }
        if !legacy_db.is_file() {
            return Ok(0);
        }
        let legacy = Connection::open_with_flags(legacy_db, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        let mut stmt = match legacy.prepare("SELECT tool, code, message, at FROM rejected ORDER BY seq ASC") {
            Ok(stmt) => stmt,
            Err(_) => {
                self.meta_set("vault.legacy_cache_migrated", "1")?;
                return Ok(0);
            }
        };
        let rows: Vec<(String, String, String, i64)> = stmt
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)))
            .map_err(|e| VaultError::Sqlite(e.to_string()))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        let tx = self
            .conn()
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        for (tool, code, message, at) in &rows {
            tx.execute(
                "INSERT INTO rejected(tool, code, message, at) VALUES(?1, ?2, ?3, ?4)",
                rusqlite::params![tool, code, message, at],
            )
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        }
        tx.execute(
            "INSERT INTO meta(key, value) VALUES('vault.legacy_cache_migrated', '1')
             ON CONFLICT(key) DO UPDATE SET value = '1'",
            [],
        )
        .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        tx.commit().map_err(|e| VaultError::Sqlite(e.to_string()))?;
        Ok(rows.len())
    }

    pub fn memory_records_fingerprint(
        &self,
        account_id: &str,
        include_deleted: bool,
    ) -> Result<(i64, i64, i64, i64, i64), VaultError> {
        let sql = if include_deleted {
            "SELECT COUNT(*), COALESCE(SUM(updated_at), 0), COALESCE(SUM(revision), 0), COALESCE(MAX(updated_at), 0), COALESCE(MAX(rowid), 0)
             FROM memory_records WHERE account_id=?1"
        } else {
            "SELECT COUNT(*), COALESCE(SUM(updated_at), 0), COALESCE(SUM(revision), 0), COALESCE(MAX(updated_at), 0), COALESCE(MAX(rowid), 0)
             FROM memory_records WHERE account_id=?1 AND deleted=0"
        };
        self.conn_ref()
            .query_row(sql, [account_id], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            })
            .map_err(|e| VaultError::Sqlite(e.to_string()))
    }

    pub fn list_sealed_memory_records(&self, account_id: &str, include_deleted: bool) -> Result<Vec<SealedMemoryRow>, VaultError> {
        let sql = if include_deleted {
            "SELECT record_id, revision, deleted, source_agent, sealed_content, sealed_meta, content_aad, meta_aad, key_version, updated_at
             FROM memory_records WHERE account_id=?1 ORDER BY updated_at DESC"
        } else {
            "SELECT record_id, revision, deleted, source_agent, sealed_content, sealed_meta, content_aad, meta_aad, key_version, updated_at
             FROM memory_records WHERE account_id=?1 AND deleted=0 ORDER BY updated_at DESC"
        };
        let mut stmt = self.conn_ref().prepare(sql).map_err(|e| VaultError::Sqlite(e.to_string()))?;
        let rows = stmt
            .query_map([account_id], |row| {
                Ok(SealedMemoryRow {
                    record_id: row.get(0)?,
                    revision: row.get(1)?,
                    deleted: row.get::<_, i64>(2)? != 0,
                    source_agent: row.get(3)?,
                    content: row.get(4)?,
                    meta: row.get(5)?,
                    content_aad: row.get(6)?,
                    meta_aad: row.get(7)?,
                    key_version: row.get(8)?,
                    updated_at: row.get(9)?,
                })
            })
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| VaultError::Sqlite(e.to_string()))?);
        }
        Ok(out)
    }

    /// List ALL sealed memory records across every `account_id` (used for lossless
    /// consolidation of legacy `vault.db` and `vault-acct-*.db` into `vault-local.db`).
    pub fn list_all_sealed_memory_records(&self) -> Result<Vec<SealedMemoryRow>, VaultError> {
        let mut stmt = self
            .conn_ref()
            .prepare(
                "SELECT record_id, revision, deleted, source_agent, sealed_content, sealed_meta, content_aad, meta_aad, key_version, updated_at
                 FROM memory_records ORDER BY updated_at ASC",
            )
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(SealedMemoryRow {
                    record_id: row.get(0)?,
                    revision: row.get(1)?,
                    deleted: row.get::<_, i64>(2)? != 0,
                    source_agent: row.get(3)?,
                    content: row.get(4)?,
                    meta: row.get(5)?,
                    content_aad: row.get(6)?,
                    meta_aad: row.get(7)?,
                    key_version: row.get(8)?,
                    updated_at: row.get(9)?,
                })
            })
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| VaultError::Sqlite(e.to_string()))?);
        }
        Ok(out)
    }

    /// List all distinct active (`deleted = 0`) memory record IDs stored in this DB.
    pub fn list_active_memory_record_ids(&self) -> Result<Vec<String>, VaultError> {
        let mut stmt = self
            .conn_ref()
            .prepare("SELECT DISTINCT record_id FROM memory_records WHERE deleted=0")
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| VaultError::Sqlite(e.to_string()))?);
        }
        Ok(out)
    }

    /// List all `deleted = 1` memory rows stored under `account_id = 'local'`.
    pub fn list_local_deleted_memory_records(&self) -> Result<Vec<SealedMemoryRow>, VaultError> {
        let mut stmt = self
            .conn_ref()
            .prepare(
                "SELECT record_id, revision, deleted, source_agent, sealed_content, sealed_meta, content_aad, meta_aad, key_version, updated_at
                 FROM memory_records WHERE account_id='local' AND deleted=1",
            )
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(SealedMemoryRow {
                    record_id: row.get(0)?,
                    revision: row.get(1)?,
                    deleted: row.get::<_, i64>(2)? != 0,
                    source_agent: row.get(3)?,
                    content: row.get(4)?,
                    meta: row.get(5)?,
                    content_aad: row.get(6)?,
                    meta_aad: row.get(7)?,
                    key_version: row.get(8)?,
                    updated_at: row.get(9)?,
                })
            })
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| VaultError::Sqlite(e.to_string()))?);
        }
        Ok(out)
    }

    /// One-time atomic self-heal for `v4.0.1` poison tombstones where an empty/secondary
    /// account's parity prune overwrote `deleted = 1` onto active records in `vault-local.db`.
    pub fn apply_v401_tombstone_heal(
        &mut self,
        to_restore: &[(String, i64)],
        to_delete: &[String],
    ) -> Result<usize, VaultError> {
        let tx = self
            .conn()
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        let mut healed = 0usize;
        for (rid, orig_ts) in to_restore {
            let changed = tx
                .execute(
                    "UPDATE memory_records SET deleted=0, updated_at=?2 WHERE account_id='local' AND record_id=?1 AND deleted=1",
                    rusqlite::params![rid, orig_ts],
                )
                .map_err(|e| VaultError::Sqlite(e.to_string()))?;
            healed += changed;
        }
        for rid in to_delete {
            let changed = tx
                .execute(
                    "DELETE FROM memory_records WHERE account_id='local' AND record_id=?1 AND deleted=1",
                    [rid],
                )
                .map_err(|e| VaultError::Sqlite(e.to_string()))?;
            healed += changed;
        }
        tx.execute("DELETE FROM meta WHERE key LIKE 'local.consolidated.%'", [])
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        tx.execute(
            "INSERT INTO meta(key, value) VALUES('local.healed_v401_prune_tombstones', '1')
             ON CONFLICT(key) DO UPDATE SET value='1'",
            [],
        )
        .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        tx.commit().map_err(|e| VaultError::Sqlite(e.to_string()))?;
        Ok(healed)
    }

    /// Atomically upsert a batch of active consolidated memory records and entities
    /// into `account_id = 'local'` inside a single transaction, optionally recording
    /// a consolidation file stamp.
    #[allow(clippy::type_complexity)]
    pub fn consolidate_batch_if_newer(
        &mut self,
        mems: &[(
            String,
            i64,
            bool,
            Option<String>,
            Option<Vec<u8>>,
            Option<Vec<u8>>,
            String,
            String,
            i64,
        )],
        ents: &[(String, String, i64, bool, Option<Vec<u8>>, String, i64)],
        meta_key: Option<&str>,
        stamp: Option<&str>,
    ) -> Result<usize, VaultError> {
        let key_version = i64::from(self.key_version());
        let tx = self
            .conn()
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        let mut count = 0usize;
        for (rid, rev, del, agent, c, m, ca, ma, ts) in mems {
            let existing_ts: Option<i64> = tx
                .query_row(
                    "SELECT updated_at FROM memory_records WHERE account_id='local' AND record_id=?1",
                    [rid],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| VaultError::Sqlite(e.to_string()))?;
            if let Some(prev) = existing_ts
                && prev >= *ts
            {
                continue;
            }
            tx.execute(
                "INSERT INTO memory_records(account_id, record_id, revision, deleted, source_agent, sealed_content, sealed_meta, content_aad, meta_aad, key_version, updated_at)
                 VALUES('local', ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                 ON CONFLICT(account_id, record_id) DO UPDATE SET
                   revision=MAX(memory_records.revision, excluded.revision),
                   deleted=excluded.deleted,
                   source_agent=COALESCE(excluded.source_agent, memory_records.source_agent),
                   sealed_content=COALESCE(excluded.sealed_content, memory_records.sealed_content),
                   sealed_meta=COALESCE(excluded.sealed_meta, memory_records.sealed_meta),
                   content_aad=CASE WHEN excluded.sealed_content IS NOT NULL THEN excluded.content_aad ELSE memory_records.content_aad END,
                   meta_aad=CASE WHEN excluded.sealed_meta IS NOT NULL THEN excluded.meta_aad ELSE memory_records.meta_aad END,
                   key_version=excluded.key_version,
                   updated_at=excluded.updated_at",
                rusqlite::params![
                    rid,
                    (*rev).max(1),
                    i64::from(*del),
                    agent.as_deref(),
                    c.as_deref(),
                    m.as_deref(),
                    c.as_ref().map(|_| ca.as_str()),
                    m.as_ref().map(|_| ma.as_str()),
                    key_version,
                    ts
                ],
            )
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
            count += 1;
        }
        for (et, eid, rev, del, blob, aad, ts) in ents {
            let existing_ts: Option<i64> = tx
                .query_row(
                    "SELECT updated_at FROM sync_entities WHERE account_id='local' AND entity_type=?1 AND entity_id=?2",
                    rusqlite::params![et, eid],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| VaultError::Sqlite(e.to_string()))?;
            if let Some(prev) = existing_ts
                && prev >= *ts
            {
                continue;
            }
            tx.execute(
                "INSERT INTO sync_entities(account_id, entity_type, entity_id, revision, deleted, sealed_payload, aad, key_version, origin, updated_at)
                 VALUES('local', ?1, ?2, ?3, ?4, ?5, ?6, ?7, 'local', ?8)
                 ON CONFLICT(account_id, entity_type, entity_id) DO UPDATE SET
                   revision=MAX(sync_entities.revision, excluded.revision),
                   deleted=excluded.deleted,
                   sealed_payload=COALESCE(excluded.sealed_payload, sync_entities.sealed_payload),
                   aad=CASE WHEN excluded.sealed_payload IS NOT NULL THEN excluded.aad ELSE sync_entities.aad END,
                   key_version=excluded.key_version,
                   origin='local',
                   updated_at=excluded.updated_at",
                rusqlite::params![
                    et,
                    eid,
                    (*rev).max(1),
                    i64::from(*del),
                    blob.as_deref(),
                    blob.as_ref().map(|_| aad.as_str()),
                    key_version,
                    ts
                ],
            )
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
            count += 1;
        }
        if let (Some(mk), Some(st)) = (meta_key, stamp) {
            tx.execute(
                "INSERT INTO meta(key, value) VALUES(?1, ?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
                rusqlite::params![mk, st],
            )
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        }
        tx.execute(
            "INSERT OR IGNORE INTO meta(key, value) VALUES('sync.enabled', '1')",
            [],
        )
        .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        tx.commit().map_err(|e| VaultError::Sqlite(e.to_string()))?;
        Ok(count)
    }

    /// Atomically apply a Via-style sync bundle into machine-universal `account_id = 'local'`.
    /// When `clear_memory` or `clear_entity_types` is non-empty (explicit user "overwrite" restore),
    /// only the selected module(s) are replaced while unchecked modules stay untouched, and
    /// `via.sync.overwrite_cutoff_ms` is recorded so legacy consolidation never resurrects old rows.
    #[allow(clippy::type_complexity)]
    pub fn apply_via_sync_bundle(
        &mut self,
        mems: &[(
            String,
            i64,
            bool,
            Option<String>,
            Option<Vec<u8>>,
            Option<Vec<u8>>,
            String,
            String,
            i64,
        )],
        ents: &[(String, String, i64, bool, Option<Vec<u8>>, String, i64)],
        clear_memory: bool,
        clear_entity_types: &[&str],
        revive_deleted: bool,
    ) -> Result<usize, VaultError> {
        let key_version = i64::from(self.key_version());
        let now = now_ms();
        let tx = self
            .conn()
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        if clear_memory {
            tx.execute("DELETE FROM memory_records WHERE account_id='local'", [])
                .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        }
        for et in clear_entity_types {
            tx.execute(
                "DELETE FROM sync_entities WHERE account_id='local' AND entity_type=?1",
                [et],
            )
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        }
        let mut count = 0usize;
        for (rid, rev, del, agent, c, m, ca, ma, ts) in mems {
            let mut eff_ts = *ts;
            if !clear_memory {
                let existing: Option<(i64, i64)> = tx
                    .query_row(
                        "SELECT updated_at, deleted FROM memory_records WHERE account_id='local' AND record_id=?1",
                        [rid],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()
                    .map_err(|e| VaultError::Sqlite(e.to_string()))?;
                if let Some((prev_ts, prev_del)) = existing {
                    let reviving = revive_deleted && prev_del != 0 && !*del;
                    if reviving {
                        eff_ts = eff_ts.max(prev_ts.saturating_add(1));
                    } else if prev_ts >= *ts {
                        continue;
                    }
                }
            }
            tx.execute(
                "INSERT INTO memory_records(account_id, record_id, revision, deleted, source_agent, sealed_content, sealed_meta, content_aad, meta_aad, key_version, updated_at)
                 VALUES('local', ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                 ON CONFLICT(account_id, record_id) DO UPDATE SET
                   revision=MAX(memory_records.revision, excluded.revision),
                   deleted=excluded.deleted,
                   source_agent=COALESCE(excluded.source_agent, memory_records.source_agent),
                   sealed_content=COALESCE(excluded.sealed_content, memory_records.sealed_content),
                   sealed_meta=COALESCE(excluded.sealed_meta, memory_records.sealed_meta),
                   content_aad=CASE WHEN excluded.sealed_content IS NOT NULL THEN excluded.content_aad ELSE memory_records.content_aad END,
                   meta_aad=CASE WHEN excluded.sealed_meta IS NOT NULL THEN excluded.meta_aad ELSE memory_records.meta_aad END,
                   key_version=excluded.key_version,
                   updated_at=excluded.updated_at",
                rusqlite::params![
                    rid,
                    (*rev).max(1),
                    i64::from(*del),
                    agent.as_deref(),
                    c.as_deref(),
                    m.as_deref(),
                    c.as_ref().map(|_| ca.as_str()),
                    m.as_ref().map(|_| ma.as_str()),
                    key_version,
                    eff_ts
                ],
            )
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
            count += 1;
        }
        for (et, eid, rev, del, blob, aad, ts) in ents {
            let is_cleared = clear_entity_types.contains(&et.as_str());
            let mut eff_ts = *ts;
            if !is_cleared {
                let existing: Option<(i64, i64)> = tx
                    .query_row(
                        "SELECT updated_at, deleted FROM sync_entities WHERE account_id='local' AND entity_type=?1 AND entity_id=?2",
                        rusqlite::params![et, eid],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()
                    .map_err(|e| VaultError::Sqlite(e.to_string()))?;
                if let Some((prev_ts, prev_del)) = existing {
                    let reviving = revive_deleted && prev_del != 0 && !*del;
                    if reviving {
                        eff_ts = eff_ts.max(prev_ts.saturating_add(1));
                    } else if prev_ts >= *ts {
                        continue;
                    }
                }
            }
            tx.execute(
                "INSERT INTO sync_entities(account_id, entity_type, entity_id, revision, deleted, sealed_payload, aad, key_version, origin, updated_at)
                 VALUES('local', ?1, ?2, ?3, ?4, ?5, ?6, ?7, 'local', ?8)
                 ON CONFLICT(account_id, entity_type, entity_id) DO UPDATE SET
                   revision=MAX(sync_entities.revision, excluded.revision),
                   deleted=excluded.deleted,
                   sealed_payload=COALESCE(excluded.sealed_payload, sync_entities.sealed_payload),
                   aad=CASE WHEN excluded.sealed_payload IS NOT NULL THEN excluded.aad ELSE sync_entities.aad END,
                   key_version=excluded.key_version,
                   origin='local',
                   updated_at=excluded.updated_at",
                rusqlite::params![
                    et,
                    eid,
                    (*rev).max(1),
                    i64::from(*del),
                    blob.as_deref(),
                    blob.as_ref().map(|_| aad.as_str()),
                    key_version,
                    eff_ts
                ],
            )
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
            count += 1;
        }
        if clear_memory || !clear_entity_types.is_empty() {
            tx.execute(
                "INSERT INTO meta(key, value) VALUES('via.sync.overwrite_cutoff_ms', ?1)
                 ON CONFLICT(key) DO UPDATE SET value=excluded.value",
                [now.to_string()],
            )
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        }
        tx.execute(
            "INSERT OR IGNORE INTO meta(key, value) VALUES('sync.enabled', '1')",
            [],
        )
        .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        tx.commit().map_err(|e| VaultError::Sqlite(e.to_string()))?;
        Ok(count)
    }

    /// List ALL sealed entities across every `account_id` and `entity_type`.
    pub fn list_all_sealed_entities(
        &self,
    ) -> Result<Vec<(String, String, i64, bool, Option<Vec<u8>>, Option<String>, i64)>, VaultError> {
        let mut stmt = self
            .conn_ref()
            .prepare(
                "SELECT entity_type, entity_id, revision, deleted, sealed_payload, aad, updated_at
                 FROM sync_entities ORDER BY updated_at ASC",
            )
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)? != 0,
                    r.get::<_, Option<Vec<u8>>>(4)?,
                    r.get::<_, Option<String>>(5)?,
                    r.get::<_, i64>(6)?,
                ))
            })
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| VaultError::Sqlite(e.to_string()))?);
        }
        Ok(out)
    }

    /// Directly persist a local-universal memory record (under `account_id = 'local'`)
    /// without requiring `sync.owner` or queuing an outbox event.
    #[allow(clippy::too_many_arguments)]
    pub fn upsert_local_memory_record(
        &mut self,
        account_id: &str,
        record_id: &str,
        deleted: bool,
        source_agent: Option<&str>,
        sealed_content: Option<&[u8]>,
        sealed_meta: Option<&[u8]>,
        content_aad: Option<&str>,
        meta_aad: Option<&str>,
    ) -> Result<i64, VaultError> {
        let now = now_ms();
        let existing_rev: Option<i64> = self
            .conn_ref()
            .query_row(
                "SELECT revision FROM memory_records WHERE account_id=?1 AND record_id=?2",
                rusqlite::params![account_id, record_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        let next_rev = existing_rev.unwrap_or(0) + 1;
        let key_version = i64::from(self.key_version());
        self.conn()
            .execute(
                "INSERT INTO memory_records(account_id, record_id, revision, deleted, source_agent, sealed_content, sealed_meta, content_aad, meta_aad, key_version, updated_at)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                 ON CONFLICT(account_id, record_id) DO UPDATE SET
                   revision=excluded.revision,
                   deleted=excluded.deleted,
                   source_agent=COALESCE(excluded.source_agent, memory_records.source_agent),
                   sealed_content=COALESCE(excluded.sealed_content, memory_records.sealed_content),
                   sealed_meta=COALESCE(excluded.sealed_meta, memory_records.sealed_meta),
                   content_aad=CASE WHEN excluded.sealed_content IS NOT NULL THEN excluded.content_aad ELSE memory_records.content_aad END,
                   meta_aad=CASE WHEN excluded.sealed_meta IS NOT NULL THEN excluded.meta_aad ELSE memory_records.meta_aad END,
                   key_version=excluded.key_version,
                   updated_at=excluded.updated_at",
                rusqlite::params![
                    account_id,
                    record_id,
                    next_rev,
                    i64::from(deleted),
                    source_agent,
                    sealed_content,
                    sealed_meta,
                    content_aad,
                    meta_aad,
                    key_version,
                    now
                ],
            )
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        Ok(next_rev)
    }

    /// Losslessly import a memory record into `account_id = 'local'` only when missing
    /// or strictly newer than the existing local record/tombstone.
    #[allow(clippy::too_many_arguments)]
    pub fn upsert_local_memory_if_newer(
        &mut self,
        record_id: &str,
        revision: i64,
        deleted: bool,
        source_agent: Option<&str>,
        sealed_content: Option<&[u8]>,
        sealed_meta: Option<&[u8]>,
        content_aad: Option<&str>,
        meta_aad: Option<&str>,
        updated_at: i64,
    ) -> Result<bool, VaultError> {
        let existing_ts: Option<i64> = self
            .conn_ref()
            .query_row(
                "SELECT updated_at FROM memory_records WHERE account_id='local' AND record_id=?1",
                [record_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        if let Some(ts) = existing_ts
            && ts >= updated_at
        {
            return Ok(false);
        }
        let key_version = i64::from(self.key_version());
        self.conn()
            .execute(
                "INSERT INTO memory_records(account_id, record_id, revision, deleted, source_agent, sealed_content, sealed_meta, content_aad, meta_aad, key_version, updated_at)
                 VALUES('local', ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                 ON CONFLICT(account_id, record_id) DO UPDATE SET
                   revision=MAX(memory_records.revision, excluded.revision),
                   deleted=excluded.deleted,
                   source_agent=COALESCE(excluded.source_agent, memory_records.source_agent),
                   sealed_content=COALESCE(excluded.sealed_content, memory_records.sealed_content),
                   sealed_meta=COALESCE(excluded.sealed_meta, memory_records.sealed_meta),
                   content_aad=CASE WHEN excluded.sealed_content IS NOT NULL THEN excluded.content_aad ELSE memory_records.content_aad END,
                   meta_aad=CASE WHEN excluded.sealed_meta IS NOT NULL THEN excluded.meta_aad ELSE memory_records.meta_aad END,
                   key_version=excluded.key_version,
                   updated_at=excluded.updated_at",
                rusqlite::params![
                    record_id,
                    revision.max(1),
                    i64::from(deleted),
                    source_agent,
                    sealed_content,
                    sealed_meta,
                    content_aad,
                    meta_aad,
                    key_version,
                    updated_at
                ],
            )
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        Ok(true)
    }

    /// Losslessly import an entity (`skill`, `task`, `local_agent`, etc.) into
    /// `account_id = 'local'` only when missing or strictly newer than existing.
    #[allow(clippy::too_many_arguments)]
    pub fn upsert_local_entity_if_newer(
        &mut self,
        entity_type: &str,
        entity_id: &str,
        revision: i64,
        deleted: bool,
        sealed_payload: Option<&[u8]>,
        aad: Option<&str>,
        updated_at: i64,
    ) -> Result<bool, VaultError> {
        let existing_ts: Option<i64> = self
            .conn_ref()
            .query_row(
                "SELECT updated_at FROM sync_entities WHERE account_id='local' AND entity_type=?1 AND entity_id=?2",
                rusqlite::params![entity_type, entity_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        if let Some(ts) = existing_ts
            && ts >= updated_at
        {
            return Ok(false);
        }
        let key_version = i64::from(self.key_version());
        self.conn()
            .execute(
                "INSERT INTO sync_entities(account_id, entity_type, entity_id, revision, deleted, sealed_payload, aad, key_version, origin, updated_at)
                 VALUES('local', ?1, ?2, ?3, ?4, ?5, ?6, ?7, 'local', ?8)
                 ON CONFLICT(account_id, entity_type, entity_id) DO UPDATE SET
                   revision=MAX(sync_entities.revision, excluded.revision),
                   deleted=excluded.deleted,
                   sealed_payload=COALESCE(excluded.sealed_payload, sync_entities.sealed_payload),
                   aad=CASE WHEN excluded.sealed_payload IS NOT NULL THEN excluded.aad ELSE sync_entities.aad END,
                   key_version=excluded.key_version,
                   origin='local',
                   updated_at=excluded.updated_at",
                rusqlite::params![
                    entity_type,
                    entity_id,
                    revision.max(1),
                    i64::from(deleted),
                    sealed_payload,
                    aad,
                    key_version,
                    updated_at
                ],
            )
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        Ok(true)
    }

    pub fn memory_revision(&self, account_id: &str, record_id: &str) -> Result<Option<(i64, bool)>, VaultError> {
        self.conn_ref()
            .query_row(
                "SELECT revision, deleted FROM memory_records WHERE account_id=?1 AND record_id=?2",
                rusqlite::params![account_id, record_id],
                |r| Ok((r.get(0)?, r.get::<_, i64>(1)? != 0)),
            )
            .optional()
            .map_err(|e| VaultError::Sqlite(e.to_string()))
    }

    pub fn list_local_conflicts(&self) -> Result<Vec<LocalConflict>, VaultError> {
        let mut stmt = self
            .conn_ref()
            .prepare(
                "SELECT conflict_id, entity_type, entity_id, base_revision, incoming_event_id,
                        incoming_payload, server_revision, state, created_at
                 FROM sync_conflicts WHERE state='open' ORDER BY created_at DESC",
            )
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(LocalConflict {
                    conflict_id: row.get(0)?,
                    entity_type: row.get(1)?,
                    entity_id: row.get(2)?,
                    base_revision: row.get(3)?,
                    incoming_event_id: row.get(4)?,
                    incoming_payload: row.get(5)?,
                    server_revision: row.get(6)?,
                    state: row.get(7)?,
                    created_at: row.get(8)?,
                })
            })
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| VaultError::Sqlite(e.to_string()))?);
        }
        Ok(out)
    }

    pub fn mark_local_conflict_resolved(&self, conflict_id: &str) -> Result<(), VaultError> {
        self.conn_ref()
            .execute("UPDATE sync_conflicts SET state='resolved' WHERE conflict_id=?1", [conflict_id])
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        Ok(())
    }

    /// Write any non-memory supported MSP category (`skills`, `agent_config`,
    /// `memory_relations`, etc.) + outbox event in one transaction.
    #[allow(clippy::too_many_arguments)]
    pub fn record_entity_write(
        &mut self,
        account_id: &str,
        entity_type: &str,
        entity_id: &str,
        operation: &str,
        sealed_payload: Option<&[u8]>,
        aad: Option<&str>,
        outbox_payload: &str,
    ) -> Result<OutboxEvent, VaultError> {
        if !SUPPORTED_SYNC_CATEGORIES.contains(&entity_type) || entity_type == "memory" {
            return Err(VaultError::UnsupportedSyncEntity(entity_type.to_owned()));
        }
        let tx = self
            .conn()
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        let now = now_ms();
        let existing: Option<(i64, bool)> = tx
            .query_row(
                "SELECT revision, deleted FROM sync_entities WHERE account_id=?1 AND entity_type=?2 AND entity_id=?3",
                rusqlite::params![account_id, entity_type, entity_id],
                |r| Ok((r.get(0)?, r.get::<_, i64>(1)? != 0)),
            )
            .optional()
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        if let Some((_, true)) = existing {
            if !matches!(operation, "restore" | "create") {
                return Err(VaultError::Tombstoned(entity_id.to_owned()));
            }
        }
        let (new_revision, base_revision) = match existing {
            None => (1_i64, None),
            Some((rev, _)) => (rev + 1, Some(rev)),
        };
        let key_version: i64 = tx
            .query_row("SELECT COALESCE((SELECT CAST(value AS INTEGER) FROM meta WHERE key='vault.key_version'), 1)", [], |r| r.get(0))
            .unwrap_or(1);
        tx.execute(
            "INSERT INTO sync_entities(account_id, entity_type, entity_id, revision, deleted, sealed_payload, aad, key_version, origin, updated_at)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'local', ?9)
             ON CONFLICT(account_id, entity_type, entity_id) DO UPDATE SET
               revision=excluded.revision, deleted=excluded.deleted,
               sealed_payload=COALESCE(excluded.sealed_payload, sync_entities.sealed_payload),
               aad=CASE WHEN excluded.sealed_payload IS NOT NULL THEN excluded.aad ELSE sync_entities.aad END,
               key_version=excluded.key_version, origin='local', updated_at=excluded.updated_at",
            rusqlite::params![account_id, entity_type, entity_id, new_revision, i64::from(operation == "delete"), sealed_payload, aad, key_version, now],
        )
        .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        let device_seq: i64 = tx
            .query_row("SELECT COALESCE(MAX(device_seq), 0) + 1 FROM sync_outbox", [], |r| r.get(0))
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        let event_id = format!("evt-{}-{device_seq}-{entity_id}", crate::store::new_uuid());
        tx.execute(
            "INSERT INTO sync_outbox(event_id, entity_type, entity_id, operation, base_revision, local_revision, device_seq, payload, status, created_at)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'pending', ?9)",
            rusqlite::params![event_id, entity_type, entity_id, operation, base_revision, new_revision, device_seq, outbox_payload, now],
        )
        .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        tx.commit().map_err(|e| VaultError::Sqlite(e.to_string()))?;
        Ok(OutboxEvent {
            event_id,
            entity_type: entity_type.to_owned(),
            entity_id: entity_id.to_owned(),
            operation: operation.to_owned(),
            base_revision,
            local_revision: new_revision,
            device_seq,
            payload: outbox_payload.to_owned(),
            retry_count: 0,
        })
    }

    /// Apply a remote non-memory category event atomically with inbox removal
    /// and contiguous cursor advance.
    #[allow(clippy::too_many_arguments)]
    pub fn apply_remote_entity_event(
        &mut self,
        server_seq: i64,
        account_id: &str,
        entity_type: &str,
        entity_id: &str,
        operation: &str,
        object_revision: Option<i64>,
        sealed_payload: Option<&[u8]>,
        aad: Option<&str>,
    ) -> Result<(), VaultError> {
        if !SUPPORTED_SYNC_CATEGORIES.contains(&entity_type) || entity_type == "memory" {
            return Err(VaultError::UnsupportedSyncEntity(entity_type.to_owned()));
        }
        let tx = self
            .conn()
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        let cursor: i64 = tx
            .query_row("SELECT COALESCE((SELECT value FROM sync_cursors WHERE name='last_acked_server_seq'), 0)", [], |r| r.get(0))
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        if server_seq <= cursor {
            tx.execute("DELETE FROM sync_inbox WHERE server_seq=?1", [server_seq])
                .map_err(|e| VaultError::Sqlite(e.to_string()))?;
            return tx.commit().map_err(|e| VaultError::Sqlite(e.to_string()));
        }
        if server_seq != cursor + 1 {
            return Err(VaultError::SyncGap { expected: cursor + 1, received: server_seq });
        }
        let now = now_ms();
        let revision = object_revision.unwrap_or(1);
        let deleted = i64::from(operation == "delete");
        tx.execute(
            "INSERT INTO sync_entities(account_id, entity_type, entity_id, revision, deleted, sealed_payload, aad, key_version, origin, updated_at)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, 'remote', ?8)
             ON CONFLICT(account_id, entity_type, entity_id) DO UPDATE SET
               revision=excluded.revision, deleted=excluded.deleted,
               sealed_payload=COALESCE(excluded.sealed_payload, sync_entities.sealed_payload),
               aad=CASE WHEN excluded.sealed_payload IS NOT NULL THEN excluded.aad ELSE sync_entities.aad END,
               origin='remote', updated_at=excluded.updated_at",
            rusqlite::params![account_id, entity_type, entity_id, revision, deleted, sealed_payload, aad, now],
        )
        .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        tx.execute("DELETE FROM sync_inbox WHERE server_seq=?1", [server_seq])
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        tx.execute(
            "INSERT INTO sync_cursors(name, value) VALUES('last_acked_server_seq', ?1)
             ON CONFLICT(name) DO UPDATE SET value = MAX(value, excluded.value)",
            [server_seq],
        )
        .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        tx.commit().map_err(|e| VaultError::Sqlite(e.to_string()))
    }

    pub fn sealed_entity(&self, account_id: &str, entity_type: &str, entity_id: &str) -> Result<Option<(bool, Option<Vec<u8>>, Option<String>)>, VaultError> {
        self.conn_ref()
            .query_row(
                "SELECT deleted, sealed_payload, aad FROM sync_entities WHERE account_id=?1 AND entity_type=?2 AND entity_id=?3",
                rusqlite::params![account_id, entity_type, entity_id],
                |r| Ok((r.get::<_, i64>(0)? != 0, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(|e| VaultError::Sqlite(e.to_string()))
    }

    pub fn upsert_local_entity(
        &mut self,
        account_id: &str,
        entity_type: &str,
        entity_id: &str,
        deleted: bool,
        sealed_payload: Option<&[u8]>,
        aad: Option<&str>,
    ) -> Result<(), VaultError> {
        let now = now_ms();
        self.conn()
            .execute(
                "INSERT INTO sync_entities(account_id, entity_type, entity_id, revision, deleted, sealed_payload, aad, key_version, origin, updated_at)
                 VALUES(?1, ?2, ?3, 1, ?4, ?5, ?6, 1, 'local', ?7)
                 ON CONFLICT(account_id, entity_type, entity_id) DO UPDATE SET
                   revision = sync_entities.revision + 1,
                   deleted = excluded.deleted,
                   sealed_payload = COALESCE(excluded.sealed_payload, sync_entities.sealed_payload),
                   aad = CASE WHEN excluded.sealed_payload IS NOT NULL THEN excluded.aad ELSE sync_entities.aad END,
                   origin = 'local',
                   updated_at = excluded.updated_at",
                rusqlite::params![account_id, entity_type, entity_id, i64::from(deleted), sealed_payload, aad, now],
            )
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        Ok(())
    }

    pub fn entities_fingerprint(
        &self,
        account_id: &str,
        entity_type: &str,
        include_deleted: bool,
    ) -> Result<(i64, i64, i64, i64, i64), VaultError> {
        let sql = if include_deleted {
            "SELECT COUNT(*), COALESCE(SUM(updated_at), 0), COALESCE(SUM(revision), 0), COALESCE(MAX(updated_at), 0), COALESCE(MAX(rowid), 0)
             FROM sync_entities WHERE account_id=?1 AND entity_type=?2"
        } else {
            "SELECT COUNT(*), COALESCE(SUM(updated_at), 0), COALESCE(SUM(revision), 0), COALESCE(MAX(updated_at), 0), COALESCE(MAX(rowid), 0)
             FROM sync_entities WHERE account_id=?1 AND entity_type=?2 AND deleted=0"
        };
        self.conn_ref()
            .query_row(sql, rusqlite::params![account_id, entity_type], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            })
            .map_err(|e| VaultError::Sqlite(e.to_string()))
    }

    pub fn list_sealed_entities(
        &self,
        account_id: &str,
        entity_type: &str,
        include_deleted: bool,
    ) -> Result<Vec<(String, bool, Option<Vec<u8>>, Option<String>, i64)>, VaultError> {
        let sql = if include_deleted {
            "SELECT entity_id, deleted, sealed_payload, aad, updated_at FROM sync_entities WHERE account_id=?1 AND entity_type=?2 ORDER BY updated_at DESC"
        } else {
            "SELECT entity_id, deleted, sealed_payload, aad, updated_at FROM sync_entities WHERE account_id=?1 AND entity_type=?2 AND deleted=0 ORDER BY updated_at DESC"
        };
        let mut stmt = self
            .conn_ref()
            .prepare(sql)
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        let rows = stmt
            .query_map(rusqlite::params![account_id, entity_type], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)? != 0,
                    r.get::<_, Option<Vec<u8>>>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    r.get::<_, i64>(4)?,
                ))
            })
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| VaultError::Sqlite(e.to_string()))
    }

    /// Explicitly erase all local vault data for `account_id` (only invoked by
    /// confirmed `account.delete_local_data`, NEVER by online sign-out or lock).
    pub fn delete_account_data(&mut self, account_id: &str) -> Result<(), VaultError> {
        let tx = self
            .conn()
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        tx.execute("DELETE FROM memory_records WHERE account_id=?1", [account_id])
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        tx.execute("DELETE FROM sync_entities WHERE account_id=?1", [account_id])
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        tx.execute("DELETE FROM file_transfers WHERE account_id=?1", [account_id])
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        tx.execute("DELETE FROM known_device_keys WHERE account_id=?1", [account_id])
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        let owner_matches = tx
            .query_row(
                "SELECT value FROM meta WHERE key='sync.owner'",
                [],
                |r| r.get::<_, String>(0),
            )
            .optional()
            .map_err(|e| VaultError::Sqlite(e.to_string()))?
            .is_some_and(|owner| {
                serde_json::from_str::<Vec<String>>(&owner)
                    .ok()
                    .and_then(|arr| arr.get(1).cloned())
                    .is_some_and(|uid| uid == account_id)
            });
        if owner_matches {
            tx.execute("DELETE FROM sync_outbox", [])
                .map_err(|e| VaultError::Sqlite(e.to_string()))?;
            tx.execute("DELETE FROM sync_inbox", [])
                .map_err(|e| VaultError::Sqlite(e.to_string()))?;
            tx.execute("DELETE FROM sync_conflicts", [])
                .map_err(|e| VaultError::Sqlite(e.to_string()))?;
            tx.execute("DELETE FROM sync_cursors", [])
                .map_err(|e| VaultError::Sqlite(e.to_string()))?;
            tx.execute(
                "DELETE FROM meta WHERE key IN ('sync.owner', 'sync.owner_account_id', 'sync.owner_server', 'sync.parity')",
                [],
            )
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        }
        tx.commit().map_err(|e| VaultError::Sqlite(e.to_string()))
    }

    /// Commit a full snapshot batch atomically into local `memory_records` /
    /// `sync_entities` and advance `last_acked_server_seq` to `snapshot_seq`.
    #[allow(clippy::type_complexity)]
    pub fn apply_snapshot_objects(
        &mut self,
        account_id: &str,
        snapshot_seq: i64,
        memory_rows: &[(String, i64, bool, Option<String>, Option<Vec<u8>>, Option<Vec<u8>>, Option<String>)],
        entity_rows: &[(String, String, i64, bool, Option<Vec<u8>>, Option<String>)],
    ) -> Result<(), VaultError> {
        let tx = self
            .conn()
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        let now = now_ms();
        for (id, rev, del, agent, content, meta, aad) in memory_rows {
            tx.execute(
                "INSERT INTO memory_records(account_id, record_id, revision, deleted, source_agent, sealed_content, sealed_meta, key_version, origin, updated_at, content_aad, meta_aad)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, 'snapshot', ?8, ?9, ?9)
                 ON CONFLICT(account_id, record_id) DO UPDATE SET
                   revision=excluded.revision, deleted=excluded.deleted,
                   source_agent=COALESCE(excluded.source_agent, memory_records.source_agent),
                   sealed_content=COALESCE(excluded.sealed_content, memory_records.sealed_content),
                   sealed_meta=COALESCE(excluded.sealed_meta, memory_records.sealed_meta),
                   content_aad=CASE WHEN excluded.sealed_content IS NOT NULL THEN excluded.content_aad ELSE memory_records.content_aad END,
                   meta_aad=CASE WHEN excluded.sealed_meta IS NOT NULL THEN excluded.meta_aad ELSE memory_records.meta_aad END,
                   origin='snapshot', updated_at=excluded.updated_at",
                rusqlite::params![account_id, id, rev, i64::from(*del), agent, content, meta, now, aad],
            )
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        }
        for (etype, eid, rev, del, payload, aad) in entity_rows {
            tx.execute(
                "INSERT INTO sync_entities(account_id, entity_type, entity_id, revision, deleted, sealed_payload, aad, key_version, origin, updated_at)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, 'snapshot', ?8)
                 ON CONFLICT(account_id, entity_type, entity_id) DO UPDATE SET
                   revision=excluded.revision, deleted=excluded.deleted,
                   sealed_payload=COALESCE(excluded.sealed_payload, sync_entities.sealed_payload),
                   aad=CASE WHEN excluded.sealed_payload IS NOT NULL THEN excluded.aad ELSE sync_entities.aad END,
                   origin='snapshot', updated_at=excluded.updated_at",
                rusqlite::params![account_id, etype, eid, rev, i64::from(*del), payload, aad, now],
            )
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        }
        if snapshot_seq >= 0 {
            tx.execute(
                "INSERT INTO sync_cursors(name, value) VALUES('last_acked_server_seq', ?1)
                 ON CONFLICT(name) DO UPDATE SET value = MAX(value, excluded.value)",
                [snapshot_seq],
            )
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        }
        tx.commit().map_err(|e| VaultError::Sqlite(e.to_string()))
    }

    pub fn policy_get(&self, category: &str) -> Result<String, VaultError> {
        Ok(self
            .conn_ref()
            .query_row("SELECT mode FROM sync_policies WHERE category=?1", [category], |r| r.get(0))
            .optional()
            .map_err(|e| VaultError::Sqlite(e.to_string()))?
            .unwrap_or_else(|| "auto".to_owned()))
    }

    pub fn policy_set(&self, category: &str, mode: &str) -> Result<(), VaultError> {
        if !SUPPORTED_SYNC_CATEGORIES.contains(&category) {
            return Err(VaultError::UnsupportedSyncEntity(category.to_owned()));
        }
        if !matches!(mode, "auto" | "paused" | "local_only") {
            return Err(VaultError::Sqlite("invalid policy mode".to_owned()));
        }
        self.conn_ref()
            .execute(
                "INSERT INTO sync_policies(category, mode, updated_at) VALUES(?1, ?2, ?3)
                 ON CONFLICT(category) DO UPDATE SET mode=excluded.mode, updated_at=excluded.updated_at",
                rusqlite::params![category, mode, now_ms()],
            )
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        Ok(())
    }

    pub fn policies_list(&self) -> Result<Vec<Value>, VaultError> {
        let mut out = Vec::with_capacity(SUPPORTED_SYNC_CATEGORIES.len());
        for category in SUPPORTED_SYNC_CATEGORIES {
            let mode = self.policy_get(category)?;
            out.push(json!({"category": category, "mode": mode}));
        }
        Ok(out)
    }

    pub fn known_device_key_upsert(&self, account_id: &str, device_id: &str, public_key: &str, status: &str) -> Result<(), VaultError> {
        self.conn_ref()
            .execute(
                "INSERT INTO known_device_keys(account_id, device_id, public_key, status, updated_at)
                 VALUES(?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(account_id, device_id) DO UPDATE SET public_key=excluded.public_key, status=excluded.status, updated_at=excluded.updated_at",
                rusqlite::params![account_id, device_id, public_key, status, now_ms()],
            )
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        Ok(())
    }

    pub fn known_device_key_get(&self, account_id: &str, device_id: &str) -> Result<Option<String>, VaultError> {
        self.conn_ref()
            .query_row(
                "SELECT public_key FROM known_device_keys WHERE account_id=?1 AND device_id=?2",
                rusqlite::params![account_id, device_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| VaultError::Sqlite(e.to_string()))
    }

    pub fn file_transfer_upsert(&self, row: &FileTransferRow) -> Result<(), VaultError> {
        let chunks_json = serde_json::to_string(&row.uploaded_chunks).unwrap_or_else(|_| "[]".to_owned());
        self.conn_ref()
            .execute(
                "INSERT INTO file_transfers(file_id, account_id, session_id, file_name, mime_type, size_bytes, sha256, chunk_size, total_chunks, uploaded_chunks, state, local_encrypted_path, version, deleted, updated_at)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)
                 ON CONFLICT(file_id) DO UPDATE SET
                   session_id=excluded.session_id, uploaded_chunks=excluded.uploaded_chunks,
                   state=excluded.state, version=excluded.version, deleted=excluded.deleted, updated_at=excluded.updated_at",
                rusqlite::params![
                    row.file_id, row.account_id, row.session_id, row.file_name, row.mime_type,
                    row.size_bytes, row.sha256, row.chunk_size, row.total_chunks, chunks_json,
                    row.state, row.local_encrypted_path, row.version, i64::from(row.deleted), row.updated_at
                ],
            )
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        Ok(())
    }

    pub fn file_transfer_get(&self, account_id: &str, file_id: &str) -> Result<Option<FileTransferRow>, VaultError> {
        self.conn_ref()
            .query_row(
                "SELECT file_id, account_id, session_id, file_name, mime_type, size_bytes, sha256, chunk_size, total_chunks, uploaded_chunks, state, local_encrypted_path, version, deleted, updated_at
                 FROM file_transfers WHERE account_id=?1 AND file_id=?2",
                rusqlite::params![account_id, file_id],
                |r| {
                    let chunks_str: String = r.get(9)?;
                    let uploaded_chunks = serde_json::from_str(&chunks_str).unwrap_or_default();
                    Ok(FileTransferRow {
                        file_id: r.get(0)?,
                        account_id: r.get(1)?,
                        session_id: r.get(2)?,
                        file_name: r.get(3)?,
                        mime_type: r.get(4)?,
                        size_bytes: r.get(5)?,
                        sha256: r.get(6)?,
                        chunk_size: r.get(7)?,
                        total_chunks: r.get(8)?,
                        uploaded_chunks,
                        state: r.get(10)?,
                        local_encrypted_path: r.get(11)?,
                        version: r.get(12)?,
                        deleted: r.get::<_, i64>(13)? != 0,
                        updated_at: r.get(14)?,
                    })
                },
            )
            .optional()
            .map_err(|e| VaultError::Sqlite(e.to_string()))
    }

    pub fn file_transfer_set_state(&self, account_id: &str, file_id: &str, state: &str) -> Result<bool, VaultError> {
        let changed = self
            .conn_ref()
            .execute(
                "UPDATE file_transfers SET state=?3, updated_at=?4 WHERE account_id=?1 AND file_id=?2",
                rusqlite::params![account_id, file_id, state, now_ms()],
            )
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;
        Ok(changed > 0)
    }

    #[allow(dead_code)]
    pub fn _keep_sealed_type(_: SealedMemoryRecord) {}

    /// Read live SQLCipher row revisions (`record_id -> revision`, 0 if absent)
    /// for optimistic concurrency verification before governance mutations.
    pub fn memory_record_revisions(
        &self,
        account_id: &str,
        record_ids: &[String],
    ) -> Result<std::collections::HashMap<String, i64>, VaultError> {
        let mut out = std::collections::HashMap::with_capacity(record_ids.len());
        for rid in record_ids {
            let rev: Option<i64> = self
                .conn_ref()
                .query_row(
                    "SELECT revision FROM memory_records WHERE account_id=?1 AND record_id=?2",
                    rusqlite::params![account_id, rid],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| VaultError::Sqlite(e.to_string()))?;
            out.insert(rid.clone(), rev.unwrap_or(0));
        }
        Ok(out)
    }

    /// Read live `sync_entities` revisions (`(entity_type, entity_id) -> revision`, 0 if absent)
    /// for optimistic CAS verification on governance proposals & snapshots.
    pub fn entity_revisions(
        &self,
        account_id: &str,
        keys: &[(String, String)],
    ) -> Result<std::collections::HashMap<(String, String), i64>, VaultError> {
        let mut out = std::collections::HashMap::with_capacity(keys.len());
        for (etype, eid) in keys {
            let rev: Option<i64> = self
                .conn_ref()
                .query_row(
                    "SELECT revision FROM sync_entities WHERE account_id=?1 AND entity_type=?2 AND entity_id=?3",
                    rusqlite::params![account_id, etype, eid],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| VaultError::Sqlite(e.to_string()))?;
            out.insert((etype.clone(), eid.clone()), rev.unwrap_or(0));
        }
        Ok(out)
    }

    /// Atomically validate optimistic revision preconditions (via SQLite `IMMEDIATE` lock +
    /// SQL Conditional CAS `UPDATE ... WHERE revision = ?`) and apply all memory record
    /// mutations + governance entity writes (`memory_proposal`, `memory_revision_snapshot`,
    /// optional `skill`) in ONE transaction. Any precondition failure, CAS mismatch, or
    /// SQLite error rolls back cleanly with zero partial writes or orphan snapshots.
    pub fn commit_governance_batch(
        &mut self,
        expected_revisions: &[(String, String, i64)],
        expected_entity_revisions: &[(String, String, String, i64)],
        memory_writes: &[GovernanceMemoryWrite],
        entity_writes: &[GovernanceEntityWrite],
    ) -> Result<std::collections::HashMap<String, i64>, VaultError> {
        let now = now_ms();
        let key_version = i64::from(self.key_version());
        let tx = self
            .conn()
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|e| VaultError::Sqlite(e.to_string()))?;

        // 1. Optimistic concurrency check under IMMEDIATE write lock
        let mut expected_mem_map = std::collections::HashMap::with_capacity(expected_revisions.len());
        for (acct, rid, expected_rev) in expected_revisions {
            let live: Option<i64> = tx
                .query_row(
                    "SELECT revision FROM memory_records WHERE account_id=?1 AND record_id=?2",
                    rusqlite::params![acct, rid],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| VaultError::Sqlite(e.to_string()))?;
            let live_rev = live.unwrap_or(0);
            if live_rev != *expected_rev {
                return Err(VaultError::Sqlite(format!(
                    "CONCURRENT_MODIFICATION: memory '{rid}' expected revision {expected_rev}, found {live_rev}"
                )));
            }
            expected_mem_map.insert((acct.as_str(), rid.as_str()), *expected_rev);
        }

        let mut expected_ent_map =
            std::collections::HashMap::with_capacity(expected_entity_revisions.len());
        for (acct, etype, eid, expected_rev) in expected_entity_revisions {
            let live: Option<i64> = tx
                .query_row(
                    "SELECT revision FROM sync_entities WHERE account_id=?1 AND entity_type=?2 AND entity_id=?3",
                    rusqlite::params![acct, etype, eid],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| VaultError::Sqlite(e.to_string()))?;
            let live_rev = live.unwrap_or(0);
            if live_rev != *expected_rev {
                return Err(VaultError::Sqlite(format!(
                    "CONCURRENT_MODIFICATION: entity '{etype}:{eid}' expected revision {expected_rev}, found {live_rev}"
                )));
            }
            expected_ent_map.insert((acct.as_str(), etype.as_str(), eid.as_str()), *expected_rev);
        }

        // 2. Apply all memory record mutations inside the same transaction (SQL CAS when expected_rev specified)
        let mut resulting_revisions = std::collections::HashMap::with_capacity(memory_writes.len());
        for mw in memory_writes {
            if let Some(&exp_rev) = expected_mem_map.get(&(mw.account_id.as_str(), mw.record_id.as_str())) {
                if exp_rev > 0 {
                    let changed = tx
                        .execute(
                            "UPDATE memory_records SET
                               revision = revision + 1,
                               deleted = ?3,
                               source_agent = COALESCE(?4, source_agent),
                               sealed_content = COALESCE(?5, sealed_content),
                               sealed_meta = COALESCE(?6, sealed_meta),
                               content_aad = CASE WHEN ?5 IS NOT NULL THEN ?7 ELSE content_aad END,
                               meta_aad = CASE WHEN ?6 IS NOT NULL THEN ?8 ELSE meta_aad END,
                               key_version = ?9,
                               updated_at = ?10
                             WHERE account_id = ?1 AND record_id = ?2 AND revision = ?11",
                            rusqlite::params![
                                mw.account_id,
                                mw.record_id,
                                i64::from(mw.deleted),
                                mw.source_agent.as_deref(),
                                mw.sealed_content.as_deref(),
                                mw.sealed_meta.as_deref(),
                                mw.content_aad.as_deref(),
                                mw.meta_aad.as_deref(),
                                key_version,
                                now,
                                exp_rev
                            ],
                        )
                        .map_err(|e| VaultError::Sqlite(e.to_string()))?;
                    if changed != 1 {
                        return Err(VaultError::Sqlite(format!(
                            "CONCURRENT_MODIFICATION: CAS update failed for memory '{}'",
                            mw.record_id
                        )));
                    }
                    resulting_revisions.insert(mw.record_id.clone(), exp_rev + 1);
                } else {
                    tx.execute(
                        "INSERT INTO memory_records(account_id, record_id, revision, deleted, source_agent, sealed_content, sealed_meta, content_aad, meta_aad, key_version, updated_at)
                         VALUES(?1, ?2, 1, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                        rusqlite::params![
                            mw.account_id,
                            mw.record_id,
                            i64::from(mw.deleted),
                            mw.source_agent.as_deref(),
                            mw.sealed_content.as_deref(),
                            mw.sealed_meta.as_deref(),
                            mw.content_aad.as_deref(),
                            mw.meta_aad.as_deref(),
                            key_version,
                            now
                        ],
                    )
                    .map_err(|e| VaultError::Sqlite(e.to_string()))?;
                    resulting_revisions.insert(mw.record_id.clone(), 1);
                }
            } else {
                let existing_rev: Option<i64> = tx
                    .query_row(
                        "SELECT revision FROM memory_records WHERE account_id=?1 AND record_id=?2",
                        rusqlite::params![mw.account_id, mw.record_id],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(|e| VaultError::Sqlite(e.to_string()))?;
                let next_rev = existing_rev.unwrap_or(0) + 1;
                tx.execute(
                    "INSERT INTO memory_records(account_id, record_id, revision, deleted, source_agent, sealed_content, sealed_meta, content_aad, meta_aad, key_version, updated_at)
                     VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                     ON CONFLICT(account_id, record_id) DO UPDATE SET
                       revision=excluded.revision,
                       deleted=excluded.deleted,
                       source_agent=COALESCE(excluded.source_agent, memory_records.source_agent),
                       sealed_content=COALESCE(excluded.sealed_content, memory_records.sealed_content),
                       sealed_meta=COALESCE(excluded.sealed_meta, memory_records.sealed_meta),
                       content_aad=CASE WHEN excluded.sealed_content IS NOT NULL THEN excluded.content_aad ELSE memory_records.content_aad END,
                       meta_aad=CASE WHEN excluded.sealed_meta IS NOT NULL THEN excluded.meta_aad ELSE memory_records.meta_aad END,
                       key_version=excluded.key_version,
                       updated_at=excluded.updated_at",
                    rusqlite::params![
                        mw.account_id,
                        mw.record_id,
                        next_rev,
                        i64::from(mw.deleted),
                        mw.source_agent.as_deref(),
                        mw.sealed_content.as_deref(),
                        mw.sealed_meta.as_deref(),
                        mw.content_aad.as_deref(),
                        mw.meta_aad.as_deref(),
                        key_version,
                        now
                    ],
                )
                .map_err(|e| VaultError::Sqlite(e.to_string()))?;
                resulting_revisions.insert(mw.record_id.clone(), next_rev);
            }
        }

        // 3. Upsert governance entities with SQL CAS (`memory_revision_snapshot`, `memory_proposal`, `skill`)
        for ew in entity_writes {
            if let Some(&exp_rev) = expected_ent_map.get(&(
                ew.account_id.as_str(),
                ew.entity_type.as_str(),
                ew.entity_id.as_str(),
            )) {
                if exp_rev > 0 {
                    let changed = tx
                        .execute(
                            "UPDATE sync_entities SET
                               revision = revision + 1,
                               deleted = ?4,
                               sealed_payload = COALESCE(?5, sealed_payload),
                               aad = CASE WHEN ?5 IS NOT NULL THEN ?6 ELSE aad END,
                               origin = 'local',
                               updated_at = ?7
                             WHERE account_id = ?1 AND entity_type = ?2 AND entity_id = ?3 AND revision = ?8",
                            rusqlite::params![
                                ew.account_id,
                                ew.entity_type,
                                ew.entity_id,
                                i64::from(ew.deleted),
                                ew.sealed_payload.as_deref(),
                                ew.aad.as_deref(),
                                now,
                                exp_rev
                            ],
                        )
                        .map_err(|e| VaultError::Sqlite(e.to_string()))?;
                    if changed != 1 {
                        return Err(VaultError::Sqlite(format!(
                            "CONCURRENT_MODIFICATION: CAS update failed for entity '{}:{}'",
                            ew.entity_type, ew.entity_id
                        )));
                    }
                } else {
                    tx.execute(
                        "INSERT INTO sync_entities(account_id, entity_type, entity_id, revision, deleted, sealed_payload, aad, key_version, origin, updated_at)
                         VALUES(?1, ?2, ?3, 1, ?4, ?5, ?6, 1, 'local', ?7)",
                        rusqlite::params![
                            ew.account_id,
                            ew.entity_type,
                            ew.entity_id,
                            i64::from(ew.deleted),
                            ew.sealed_payload.as_deref(),
                            ew.aad.as_deref(),
                            now
                        ],
                    )
                    .map_err(|e| VaultError::Sqlite(e.to_string()))?;
                }
            } else {
                tx.execute(
                    "INSERT INTO sync_entities(account_id, entity_type, entity_id, revision, deleted, sealed_payload, aad, key_version, origin, updated_at)
                     VALUES(?1, ?2, ?3, 1, ?4, ?5, ?6, 1, 'local', ?7)
                     ON CONFLICT(account_id, entity_type, entity_id) DO UPDATE SET
                       revision = sync_entities.revision + 1,
                       deleted = excluded.deleted,
                       sealed_payload = COALESCE(excluded.sealed_payload, sync_entities.sealed_payload),
                       aad = CASE WHEN excluded.sealed_payload IS NOT NULL THEN excluded.aad ELSE sync_entities.aad END,
                       origin = 'local',
                       updated_at = excluded.updated_at",
                    rusqlite::params![
                        ew.account_id,
                        ew.entity_type,
                        ew.entity_id,
                        i64::from(ew.deleted),
                        ew.sealed_payload.as_deref(),
                        ew.aad.as_deref(),
                        now
                    ],
                )
                .map_err(|e| VaultError::Sqlite(e.to_string()))?;
            }
        }

        tx.commit().map_err(|e| VaultError::Sqlite(e.to_string()))?;
        Ok(resulting_revisions)
    }
}

#[derive(Debug, Clone)]
pub struct GovernanceMemoryWrite {
    pub account_id: String,
    pub record_id: String,
    pub deleted: bool,
    pub source_agent: Option<String>,
    pub sealed_content: Option<Vec<u8>>,
    pub sealed_meta: Option<Vec<u8>>,
    pub content_aad: Option<String>,
    pub meta_aad: Option<String>,
}

#[derive(Debug, Clone)]
pub struct GovernanceEntityWrite {
    pub account_id: String,
    pub entity_type: String,
    pub entity_id: String,
    pub deleted: bool,
    pub sealed_payload: Option<Vec<u8>>,
    pub aad: Option<String>,
}
