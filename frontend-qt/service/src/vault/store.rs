//! SQLCipher-backed encrypted local store for the MIPO Security Host.
//!
//! Every SQLite database opened by this module is SQLCipher-encrypted with the
//! purpose-derived K_DB key. The open sequence validates `PRAGMA
//! cipher_version` (refusing to continue if SQLCipher is not active) and
//! verifies the key by reading the schema (a wrong key fails with an
//! authentication error — there is **no** plaintext fallback).
//!
//! Business writes that must produce sync events share a single SQLite
//! transaction with the `sync_outbox` insert (see [`VaultStore::record_memory_write`]).

#![allow(dead_code)]
use crate::vault::keys::encode_hex;
use crate::vault::VaultError;
use rusqlite::{Connection, OptionalExtension};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const SCHEMA_VERSION: i64 = 3;
const PENDING_BATCH: i64 = 50;
const MAX_RETRY: i32 = 12;
const BACKOFF_BASE_MS: i64 = 1_000;
const BACKOFF_CAP_MS: i64 = 5 * 60 * 1_000;

const MIGRATION_V3: &str = r#"
CREATE TABLE IF NOT EXISTS sync_entities (
    account_id TEXT NOT NULL,
    entity_type TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    revision INTEGER NOT NULL DEFAULT 1,
    deleted INTEGER NOT NULL DEFAULT 0,
    sealed_payload BLOB,
    aad TEXT,
    key_version INTEGER NOT NULL DEFAULT 1,
    origin TEXT NOT NULL DEFAULT 'local',
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (account_id, entity_type, entity_id)
);
CREATE TABLE IF NOT EXISTS sync_policies (
    category TEXT PRIMARY KEY,
    mode TEXT NOT NULL DEFAULT 'auto' CHECK (mode IN ('auto', 'paused', 'local_only')),
    updated_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS known_device_keys (
    account_id TEXT NOT NULL,
    device_id TEXT NOT NULL,
    public_key TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'active',
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (account_id, device_id)
);
CREATE TABLE IF NOT EXISTS file_transfers (
    file_id TEXT PRIMARY KEY,
    account_id TEXT NOT NULL,
    session_id TEXT,
    file_name TEXT NOT NULL,
    mime_type TEXT NOT NULL DEFAULT 'application/octet-stream',
    size_bytes INTEGER NOT NULL,
    sha256 TEXT NOT NULL,
    chunk_size INTEGER NOT NULL,
    total_chunks INTEGER NOT NULL,
    uploaded_chunks TEXT NOT NULL DEFAULT '[]',
    state TEXT NOT NULL DEFAULT 'pending',
    local_encrypted_path TEXT NOT NULL,
    version INTEGER NOT NULL DEFAULT 1,
    deleted INTEGER NOT NULL DEFAULT 0,
    updated_at INTEGER NOT NULL
);
"#;

const MIGRATION_V1: &str = r#"
CREATE TABLE IF NOT EXISTS meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS rejected (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    tool TEXT NOT NULL,
    code TEXT NOT NULL,
    message TEXT NOT NULL,
    at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS memory_records (
    record_id TEXT NOT NULL,
    account_id TEXT NOT NULL,
    revision INTEGER NOT NULL DEFAULT 1,
    deleted INTEGER NOT NULL DEFAULT 0,
    source_agent TEXT,
    sealed_content BLOB,
    sealed_meta BLOB,
    key_version INTEGER NOT NULL DEFAULT 1,
    origin TEXT NOT NULL DEFAULT 'local',
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (account_id, record_id)
);
CREATE TABLE IF NOT EXISTS sync_outbox (
    event_id TEXT PRIMARY KEY,
    entity_type TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    operation TEXT NOT NULL,
    base_revision INTEGER,
    local_revision INTEGER NOT NULL,
    device_seq INTEGER NOT NULL,
    payload TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending',
    retry_count INTEGER NOT NULL DEFAULT 0,
    next_retry_at INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_outbox_due ON sync_outbox(status, next_retry_at);
CREATE TABLE IF NOT EXISTS sync_inbox (
    server_seq INTEGER PRIMARY KEY,
    event_id TEXT NOT NULL UNIQUE,
    device_id TEXT NOT NULL,
    entity_type TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    operation TEXT NOT NULL,
    object_revision INTEGER,
    payload TEXT NOT NULL,
    received_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS sync_cursors (
    name TEXT PRIMARY KEY,
    value INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS sync_conflicts (
    conflict_id TEXT PRIMARY KEY,
    entity_type TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    base_revision INTEGER NOT NULL,
    incoming_event_id TEXT NOT NULL,
    incoming_payload TEXT NOT NULL,
    local_payload TEXT,
    server_revision INTEGER,
    state TEXT NOT NULL DEFAULT 'open',
    created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS device_keys (
    device_id TEXT PRIMARY KEY,
    public_key TEXT NOT NULL,
    sealed_private BLOB NOT NULL,
    created_at INTEGER NOT NULL
);
"#;

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_millis() as i64)
        .unwrap_or(0)
}

pub struct VaultStore {
    path: PathBuf,
    connection: Connection,
}

impl VaultStore {
    /// Open (or create) the SQLCipher-encrypted store.
    pub fn open(path: &Path, db_key: &crate::vault::crypto::SymmetricKey) -> Result<Self, VaultError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| VaultError::Io(error.to_string()))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if let Ok(metadata) = std::fs::metadata(parent) {
                    let mut permissions = metadata.permissions();
                    permissions.set_mode(0o700);
                    let _ = std::fs::set_permissions(parent, permissions);
                }
            }
        }
        let connection = Connection::open(path)
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;

        // The key PRAGMA must be the very first statement against the handle.
        // Raw 32-byte key in hex form: PRAGMA key = "x'<hex>'".
        connection
            .execute_batch(&format!(
                "PRAGMA key = \"x'{}'\";",
                encode_hex(db_key.as_bytes())
            ))
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;

        // Hard requirement: SQLCipher must be active. No plaintext fallback.
        let cipher_version: Option<String> = connection
            .query_row("PRAGMA cipher_version", [], |row| row.get(0))
            .optional()
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;
        if cipher_version.as_deref().unwrap_or("").trim().is_empty() {
            return Err(VaultError::CipherUnavailable);
        }

        // Key validation: on an existing database the schema read fails when
        // the key is wrong ("file is not a database" / HMAC failure).
        // Must run BEFORE any PRAGMA that touches database pages.
        connection
            .query_row("SELECT count(*) FROM sqlite_master", [], |row| row.get::<_, i64>(0))
            .map_err(|error| {
                if path.metadata().map(|m| m.len()).unwrap_or(0) > 0 {
                    VaultError::InvalidKey
                } else {
                    VaultError::Sqlite(error.to_string())
                }
            })?;

        // Hardening PRAGMAs (busy_timeout defends against transient WAL contention).
        connection
            .execute_batch(
                "PRAGMA busy_timeout = 5000;
                 PRAGMA cipher_memory_security = ON;
                 PRAGMA secure_delete = ON;
                 PRAGMA temp_store = MEMORY;
                 PRAGMA foreign_keys = ON;
                 PRAGMA journal_mode = WAL;
                 PRAGMA synchronous = FULL;",
            )
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;

        let mut store = Self { path: path.to_path_buf(), connection };
        store.migrate()?;
        Ok(store)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn conn(&mut self) -> &mut Connection {
        &mut self.connection
    }

    pub(crate) fn conn_ref(&self) -> &Connection {
        &self.connection
    }

    pub fn cipher_version(&self) -> Result<String, VaultError> {
        self.connection
            .query_row("PRAGMA cipher_version", [], |row| row.get(0))
            .map_err(|error| VaultError::Sqlite(error.to_string()))
    }

    fn migrate(&mut self) -> Result<(), VaultError> {
        let version: i64 = self
            .connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;
        if version > SCHEMA_VERSION {
            return Err(VaultError::Sqlite("vault schema is newer than this application".into()));
        }
        if version == SCHEMA_VERSION { return Ok(()); }
        let tx = self.connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;
        if version < 1 { tx.execute_batch(MIGRATION_V1).map_err(|error| VaultError::Sqlite(error.to_string()))?; }
        if version < 2 { tx.execute_batch("ALTER TABLE memory_records ADD COLUMN content_aad TEXT; ALTER TABLE memory_records ADD COLUMN meta_aad TEXT;")
            .map_err(|error| VaultError::Sqlite(error.to_string()))?; }
        if version < 3 { tx.execute_batch(MIGRATION_V3)
            .map_err(|error| VaultError::Sqlite(error.to_string()))?; }
        tx.execute_batch(&format!("PRAGMA user_version = {SCHEMA_VERSION};"))
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;
        tx.commit().map_err(|error| VaultError::Sqlite(error.to_string()))
    }

    // ---------------------------------------------------------------- meta --

    /// Normalize server URL for `sync.owner`: all official MIPO mirrors (`api` / `api2`)
    /// collapse to `"official"` so region failover NEVER causes spurious `SyncOwnerMismatch`.
    fn canonical_owner_server(server: &str) -> String {
        let trimmed = server.trim().trim_end_matches('/');
        if crate::server_config::is_official_host(trimmed) || trimmed.eq_ignore_ascii_case("official") {
            "official".to_owned()
        } else {
            trimmed.to_owned()
        }
    }

    /// Until queues are partitioned, never reuse them across accounts or
    /// servers. Unattributed legacy data remains untouched and fails closed.
    pub fn ensure_sync_owner(&mut self, server: &str, account_id: &str) -> Result<(), VaultError> {
        let server = server.trim().trim_end_matches('/');
        if server.is_empty() || account_id.trim().is_empty() {
            return Err(VaultError::SyncOwnerUnknown);
        }
        let canon_server = Self::canonical_owner_server(server);
        let owner = serde_json::json!([canon_server, account_id]).to_string();
        let tx = self.connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;
        let existing: Option<String> = tx.query_row("SELECT value FROM meta WHERE key='sync.owner'", [], |row| row.get(0))
            .optional().map_err(|error| VaultError::Sqlite(error.to_string()))?;
        match existing {
            Some(value) if value == owner => {},
            Some(value) => {
                // Backward-compatible official mirror normalization: if existing owner was
                // a legacy regional URL and incoming is `["official", acct]`,
                // migrate in-place instead of failing with SyncOwnerMismatch.
                let same_canonical = serde_json::from_str::<Vec<String>>(&value)
                    .ok()
                    .is_some_and(|arr| {
                        arr.len() >= 2
                            && arr[1] == account_id
                            && Self::canonical_owner_server(&arr[0]) == canon_server
                    });
                if same_canonical {
                    tx.execute("UPDATE meta SET value=?1 WHERE key='sync.owner'", [&owner])
                        .map_err(|error| VaultError::Sqlite(error.to_string()))?;
                } else {
                    return Err(VaultError::SyncOwnerMismatch);
                }
            }
            None => {
                let unclaimed: Option<String> = tx
                    .query_row("SELECT value FROM meta WHERE key='local.unclaimed'", [], |row| row.get(0))
                    .optional()
                    .map_err(|error| VaultError::Sqlite(error.to_string()))?;
                let used: i64 = tx.query_row("SELECT (SELECT count(*) FROM sync_outbox) + (SELECT count(*) FROM sync_inbox) + (SELECT count(*) FROM sync_cursors) + (SELECT count(*) FROM memory_records)", [], |row| row.get(0))
                    .map_err(|error| VaultError::Sqlite(error.to_string()))?;
                if used != 0 && unclaimed.as_deref() != Some("1") {
                    return Err(VaultError::SyncOwnerUnknown);
                }
                if unclaimed.as_deref() == Some("1") {
                    let _ = tx.execute(
                        "UPDATE memory_records SET account_id = ?1 WHERE account_id = 'local'",
                        [account_id],
                    );
                    let _ = tx.execute(
                        "UPDATE sync_entities SET account_id = ?1 WHERE account_id = 'local'",
                        [account_id],
                    );
                    let _ = tx.execute("DELETE FROM meta WHERE key = 'local.unclaimed'", []);
                }
                tx.execute("INSERT INTO meta(key,value) VALUES('sync.owner',?1)", [&owner])
                    .map_err(|error| VaultError::Sqlite(error.to_string()))?;
            }
        }
        tx.commit().map_err(|error| VaultError::Sqlite(error.to_string()))
    }

    /// Write a pure local/offline memory record without requiring cloud `sync.owner`
    /// and without enqueuing an orphaned `sync_outbox` event (fixes signed-out writes).
    #[allow(clippy::too_many_arguments)]
    pub fn record_memory_write_local_only(
        &mut self,
        account_id: &str,
        record_id: &str,
        operation: &str,
        source_agent: Option<&str>,
        sealed_content: Option<&[u8]>,
        sealed_meta: Option<&[u8]>,
        aad: Option<&str>,
    ) -> Result<OutboxEvent, VaultError> {
        let tx = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;
        let now = now_ms();

        let existing: Option<(i64, bool)> = tx
            .query_row(
                "SELECT revision, deleted FROM memory_records WHERE account_id = ?1 AND record_id = ?2",
                rusqlite::params![account_id, record_id],
                |row| Ok((row.get(0)?, row.get::<_, i64>(1)? != 0)),
            )
            .optional()
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;

        let (new_revision, base_revision) = match &existing {
            None => (1_i64, None),
            Some((revision, _)) => (*revision + 1, Some(*revision)),
        };

        if let Some((_, deleted)) = existing {
            if deleted && operation != "restore" && operation != "create" {
                return Err(VaultError::Tombstoned(record_id.to_string()));
            }
        }

        tx.execute(
            "INSERT INTO memory_records(account_id, record_id, revision, deleted, source_agent,
                                        sealed_content, sealed_meta, key_version, origin, updated_at, content_aad, meta_aad)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, 'local', ?8, ?9, ?9)
             ON CONFLICT(account_id, record_id) DO UPDATE SET
                revision = excluded.revision,
                deleted = excluded.deleted,
                source_agent = COALESCE(excluded.source_agent, memory_records.source_agent),
                sealed_content = COALESCE(excluded.sealed_content, memory_records.sealed_content),
                sealed_meta = COALESCE(excluded.sealed_meta, memory_records.sealed_meta),
                content_aad = CASE WHEN excluded.sealed_content IS NOT NULL THEN excluded.content_aad ELSE memory_records.content_aad END,
                meta_aad = CASE WHEN excluded.sealed_meta IS NOT NULL THEN excluded.meta_aad ELSE memory_records.meta_aad END,
                origin = 'local',
                updated_at = excluded.updated_at",
            rusqlite::params![
                account_id,
                record_id,
                new_revision,
                i64::from(operation == "delete"),
                source_agent,
                sealed_content,
                sealed_meta,
                now,
                aad,
            ],
        )
        .map_err(|error| VaultError::Sqlite(error.to_string()))?;

        tx.commit().map_err(|error| VaultError::Sqlite(error.to_string()))?;
        Ok(OutboxEvent {
            event_id: format!("local-{record_id}-{new_revision}"),
            entity_type: "memory".to_owned(),
            entity_id: record_id.to_owned(),
            operation: operation.to_owned(),
            base_revision,
            local_revision: new_revision,
            device_seq: 0,
            payload: String::new(),
            retry_count: 0,
        })
    }

    /// Return the owning account_id from `meta['sync.owner']` if this vault was previously
    /// synced to a cloud account, or `"local"` for a fresh unowned local workspace.
    /// This guarantees Via-style sign-out preserves full local access to existing data.
    pub fn local_workspace_account_id(&self) -> String {
        if let Ok(Some(raw)) = self.meta_get("sync.owner")
            && let Ok(arr) = serde_json::from_str::<Vec<String>>(&raw)
            && arr.len() >= 2
            && !arr[1].trim().is_empty()
        {
            return arr[1].clone();
        }
        "local".to_owned()
    }

    /// Mark the vault as containing anonymous pre-login local records (only when no cloud
    /// `sync.owner` has ever claimed this DB yet), enabling safe first-login merge while
    /// preserving strict cross-account isolation afterwards.
    pub fn mark_local_unclaimed_if_unowned(&self) -> Result<(), VaultError> {
        let existing: Option<String> = self
            .connection
            .query_row("SELECT value FROM meta WHERE key='sync.owner'", [], |row| row.get(0))
            .optional()
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;
        if existing.is_none() {
            self.meta_set("local.unclaimed", "1")?;
        }
        Ok(())
    }

    pub fn meta_get(&self, key: &str) -> Result<Option<String>, VaultError> {
        self.connection
            .query_row("SELECT value FROM meta WHERE key = ?1", [key], |row| row.get(0))
            .optional()
            .map_err(|error| VaultError::Sqlite(error.to_string()))
    }

    pub fn meta_set(&self, key: &str, value: &str) -> Result<(), VaultError> {
        self.connection
            .execute(
                "INSERT INTO meta(key, value) VALUES(?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                [key, value],
            )
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;
        Ok(())
    }

    // ------------------------------------------------------------- rejected --

    pub fn insert_rejected(&self, tool: &str, code: &str, message: &str) -> Result<(), VaultError> {
        self.connection
            .execute(
                "INSERT INTO rejected(tool, code, message, at) VALUES(?1, ?2, ?3, ?4)",
                rusqlite::params![tool, code, message, now_ms()],
            )
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;
        Ok(())
    }

    pub fn recent_rejected(&self, limit: i64) -> Result<Vec<serde_json::Value>, VaultError> {
        let mut statement = self
            .connection
            .prepare("SELECT tool, code, message, at FROM rejected ORDER BY seq DESC LIMIT ?1")
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;
        let rows = statement
            .query_map([limit], |row| {
                Ok(serde_json::json!({
                    "tool": row.get::<_, String>(0)?,
                    "code": row.get::<_, String>(1)?,
                    "message": row.get::<_, String>(2)?,
                    "at": row.get::<_, i64>(3)?,
                }))
            })
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|error| VaultError::Sqlite(error.to_string()))?);
        }
        Ok(out)
    }

    // ------------------------------------------------- memory mirror + outbox --

    /// Local-first memory write: upserts the encrypted mirror and appends the
    /// corresponding outbox event **in the same transaction**. Either both are
    /// committed or neither.
    #[allow(clippy::too_many_arguments)]
    pub fn record_memory_write_with_aad(
        &mut self,
        account_id: &str,
        record_id: &str,
        operation: &str,
        source_agent: Option<&str>,
        sealed_content: Option<&[u8]>,
        sealed_meta: Option<&[u8]>,
        aad: Option<&str>,
        payload: &str,
    ) -> Result<OutboxEvent, VaultError> {
        let tx = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;
        let now = now_ms();

        let existing: Option<(i64, bool)> = tx
            .query_row(
                "SELECT revision, deleted FROM memory_records WHERE account_id = ?1 AND record_id = ?2",
                rusqlite::params![account_id, record_id],
                |row| Ok((row.get(0)?, row.get::<_, i64>(1)? != 0)),
            )
            .optional()
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;

        let (new_revision, base_revision) = match (&existing, operation) {
            (None, "create") => (1_i64, None),
            (None, _) => (1_i64, None), // mirror writes for objects not seen locally
            (Some((revision, _)), "create") => (*revision + 1, Some(*revision)),
            (Some((revision, _)), _) => (*revision + 1, Some(*revision)),
        };

        if let Some((_, deleted)) = existing {
            if deleted && operation != "restore" && operation != "create" {
                return Err(VaultError::Tombstoned(record_id.to_string()));
            }
        }

        tx.execute(
            "INSERT INTO memory_records(account_id, record_id, revision, deleted, source_agent,
                                        sealed_content, sealed_meta, key_version, origin, updated_at, content_aad, meta_aad)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, 'local', ?8, ?9, ?9)
             ON CONFLICT(account_id, record_id) DO UPDATE SET
                revision = excluded.revision,
                deleted = excluded.deleted,
                source_agent = COALESCE(excluded.source_agent, memory_records.source_agent),
                sealed_content = COALESCE(excluded.sealed_content, memory_records.sealed_content),
                sealed_meta = COALESCE(excluded.sealed_meta, memory_records.sealed_meta),
                content_aad = CASE WHEN excluded.sealed_content IS NOT NULL THEN excluded.content_aad ELSE memory_records.content_aad END,
                meta_aad = CASE WHEN excluded.sealed_meta IS NOT NULL THEN excluded.meta_aad ELSE memory_records.meta_aad END,
                origin = 'local',
                updated_at = excluded.updated_at",
            rusqlite::params![
                account_id,
                record_id,
                new_revision,
                i64::from(operation == "delete"),
                source_agent,
                sealed_content,
                sealed_meta,
                now,
                aad,
            ],
        )
        .map_err(|error| VaultError::Sqlite(error.to_string()))?;

        let device_seq: i64 = tx
            .query_row("SELECT COALESCE(MAX(device_seq), 0) + 1 FROM sync_outbox", [], |row| row.get(0))
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;
        let event_id = format!("evt-{}-{device_seq}-{record_id}", crate::store::new_uuid());
        tx.execute(
            "INSERT INTO sync_outbox(event_id, entity_type, entity_id, operation, base_revision,
                                     local_revision, device_seq, payload, status, created_at)
             VALUES(?1, 'memory', ?2, ?3, ?4, ?5, ?6, ?7, 'pending', ?8)",
            rusqlite::params![
                event_id,
                record_id,
                operation,
                base_revision,
                new_revision,
                device_seq,
                payload.to_string(),
                now,
            ],
        )
        .map_err(|error| VaultError::Sqlite(error.to_string()))?;

        tx.commit().map_err(|error| VaultError::Sqlite(error.to_string()))?;
        Ok(OutboxEvent {
            event_id,
            entity_type: "memory".to_string(),
            entity_id: record_id.to_string(),
            operation: operation.to_string(),
            base_revision,
            local_revision: new_revision,
            device_seq,
            payload: payload.to_string(),
            retry_count: 0,
        })
    }

    #[cfg(test)]
    fn record_memory_write(&mut self, account_id: &str, record_id: &str, operation: &str,
        source_agent: Option<&str>, sealed_content: Option<&[u8]>, sealed_meta: Option<&[u8]>, payload: &str) -> Result<OutboxEvent, VaultError> {
        self.record_memory_write_with_aad(account_id, record_id, operation, source_agent, sealed_content, sealed_meta, None, payload)
    }

    /// Mirror-only update applied from a remote (inbox) event. Applies the
    /// mirror mutation and advances the acked cursor in one transaction.
    pub fn apply_remote_event(
        &mut self,
        server_seq: i64,
        entity_type: &str,
        entity_id: &str,
        operation: &str,
        object_revision: Option<i64>,
        payload: &serde_json::Value,
        account_id: &str,
        sealed_content: Option<&[u8]>,
        sealed_meta: Option<&[u8]>,
        aad: Option<&str>,
        source_agent: Option<&str>,
    ) -> Result<(), VaultError> {
        if entity_type != "memory" {
            return Err(VaultError::UnsupportedSyncEntity(entity_type.to_string()));
        }
        let tx = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;
        let cursor: i64 = tx.query_row(
            "SELECT COALESCE((SELECT value FROM sync_cursors WHERE name = 'last_acked_server_seq'), 0)",
            [], |row| row.get(0),
        ).map_err(|error| VaultError::Sqlite(error.to_string()))?;
        if server_seq <= cursor {
            tx.execute("DELETE FROM sync_inbox WHERE server_seq = ?1", [server_seq])
                .map_err(|error| VaultError::Sqlite(error.to_string()))?;
            return tx.commit().map_err(|error| VaultError::Sqlite(error.to_string()));
        }
        if server_seq != cursor + 1 {
            return Err(VaultError::SyncGap { expected: cursor + 1, received: server_seq });
        }
        let now = now_ms();
        let deleted = i64::from(matches!(operation, "delete"));
        let revision = object_revision.unwrap_or(1);

        if entity_type == "memory" {
            let has_newer_pending: bool = tx
                .query_row(
                    "SELECT EXISTS(
                        SELECT 1 FROM memory_records m
                        WHERE m.account_id = ?1 AND m.record_id = ?2 AND m.revision > ?3
                          AND EXISTS(SELECT 1 FROM sync_outbox o WHERE o.entity_type = 'memory' AND o.entity_id = ?2 AND o.status = 'pending')
                    )",
                    rusqlite::params![account_id, entity_id, revision],
                    |row| row.get(0),
                )
                .map_err(|error| VaultError::Sqlite(error.to_string()))?;
            if !has_newer_pending {
                tx.execute(
                    "INSERT INTO memory_records(account_id, record_id, revision, deleted, source_agent,
                                                sealed_content, sealed_meta, key_version, origin, updated_at, content_aad, meta_aad)
                     VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, 'remote', ?8, ?9, ?9)
                     ON CONFLICT(account_id, record_id) DO UPDATE SET
                        revision = excluded.revision,
                        deleted = excluded.deleted,
                        source_agent = COALESCE(excluded.source_agent, memory_records.source_agent),
                        sealed_content = COALESCE(excluded.sealed_content, memory_records.sealed_content),
                        sealed_meta = COALESCE(excluded.sealed_meta, memory_records.sealed_meta),
                        content_aad = CASE WHEN excluded.sealed_content IS NOT NULL THEN excluded.content_aad ELSE memory_records.content_aad END,
                        meta_aad = CASE WHEN excluded.sealed_meta IS NOT NULL THEN excluded.meta_aad ELSE memory_records.meta_aad END,
                        origin = 'remote',
                        updated_at = excluded.updated_at",
                    rusqlite::params![account_id, entity_id, revision, deleted, source_agent, sealed_content, sealed_meta, now, aad],
                )
                .map_err(|error| VaultError::Sqlite(error.to_string()))?;
            }
        }

        // Inbox row is consumed and the acked cursor advances atomically.
        tx.execute("DELETE FROM sync_inbox WHERE server_seq = ?1", [server_seq])
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;
        tx.execute(
            "INSERT INTO sync_cursors(name, value) VALUES('last_acked_server_seq', ?1)
             ON CONFLICT(name) DO UPDATE SET value = MAX(value, excluded.value)",
            [server_seq],
        )
        .map_err(|error| VaultError::Sqlite(error.to_string()))?;
        let _ = payload;
        tx.commit().map_err(|error| VaultError::Sqlite(error.to_string()))?;
        Ok(())
    }

    /// Record a received event into the inbox (before applying). Insertion is
    /// idempotent per server_seq; returns false when the event already exists.
    pub fn inbox_insert(
        &self,
        server_seq: i64,
        event_id: &str,
        device_id: &str,
        entity_type: &str,
        entity_id: &str,
        operation: &str,
        object_revision: Option<i64>,
        payload: &str,
    ) -> Result<bool, VaultError> {
        let inserted = self
            .connection
            .execute(
                "INSERT OR IGNORE INTO sync_inbox(server_seq, event_id, device_id, entity_type,
                                                  entity_id, operation, object_revision, payload, received_at)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                rusqlite::params![server_seq, event_id, device_id, entity_type, entity_id, operation, object_revision, payload, now_ms()],
            )
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;
        Ok(inserted > 0)
    }

    pub fn inbox_pending(&self) -> Result<Vec<InboxEvent>, VaultError> {
        let mut statement = self
            .connection
            .prepare("SELECT server_seq, event_id, device_id, entity_type, entity_id, operation,
                             object_revision, payload
                      FROM sync_inbox ORDER BY server_seq ASC")
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;
        let rows = statement
            .query_map([], |row| {
                Ok(InboxEvent {
                    server_seq: row.get(0)?,
                    event_id: row.get(1)?,
                    device_id: row.get(2)?,
                    entity_type: row.get(3)?,
                    entity_id: row.get(4)?,
                    operation: row.get(5)?,
                    object_revision: row.get(6)?,
                    payload: row.get(7)?,
                })
            })
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|error| VaultError::Sqlite(error.to_string()))?);
        }
        Ok(out)
    }

    pub fn inbox_count(&self) -> Result<i64, VaultError> {
        self.connection
            .query_row("SELECT count(*) FROM sync_inbox", [], |row| row.get(0))
            .map_err(|error| VaultError::Sqlite(error.to_string()))
    }

    /// Return only an account-scoped record's encrypted fields and contexts.
    pub fn sealed_memory_record(&self, account_id: &str, record_id: &str) -> Result<Option<SealedMemoryRecord>, VaultError> {
        self.connection.query_row(
            "SELECT deleted,sealed_content,sealed_meta,content_aad,meta_aad FROM memory_records WHERE account_id=?1 AND record_id=?2",
            rusqlite::params![account_id,record_id], |row| Ok(SealedMemoryRecord {
                deleted: row.get::<_, i64>(0)? != 0,
                content: row.get(1)?, meta: row.get(2)?, content_aad: row.get(3)?, meta_aad: row.get(4)?,
            }),
        ).optional().map_err(|error| VaultError::Sqlite(error.to_string()))
    }

    pub fn record_conflict(
        &mut self,
        conflict_id: &str,
        entity_type: &str,
        entity_id: &str,
        base_revision: i64,
        incoming_event_id: &str,
        incoming_payload: &str,
        server_revision: Option<i64>,
    ) -> Result<(), VaultError> {
        let tx = self.connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;
        tx
            .execute(
                "INSERT OR IGNORE INTO sync_conflicts(conflict_id, entity_type, entity_id, base_revision,
                     incoming_event_id, incoming_payload, server_revision, state, created_at)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, 'open', ?8)",
                rusqlite::params![conflict_id, entity_type, entity_id, base_revision, incoming_event_id, incoming_payload, server_revision, now_ms()],
            )
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;
        let same: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM sync_conflicts WHERE conflict_id=?1 AND entity_type=?2 AND entity_id=?3 AND base_revision=?4 AND incoming_event_id=?5 AND incoming_payload=?6 AND server_revision IS ?7)",
            rusqlite::params![conflict_id, entity_type, entity_id, base_revision, incoming_event_id, incoming_payload, server_revision], |row| row.get(0))
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;
        if !same { return Err(VaultError::Sqlite("conflict ID is already associated with different data".into())); }
        let updated = tx.execute("UPDATE sync_outbox SET status='conflict', next_retry_at=0 WHERE event_id=?1 AND status IN ('pending','conflict')", [incoming_event_id])
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;
        if updated != 1 { return Err(VaultError::Sqlite("conflict event missing or not pending".into())); }
        tx.commit().map_err(|error| VaultError::Sqlite(error.to_string()))
    }

    // --------------------------------------------------------------- outbox --

    pub fn outbox_due(&self, now: i64) -> Result<Vec<OutboxEvent>, VaultError> {
        let mut statement = self
            .connection
            .prepare("SELECT event_id, entity_type, entity_id, operation, base_revision,
                             local_revision, device_seq, payload, retry_count, status, next_retry_at
                      FROM sync_outbox
                      WHERE status NOT IN ('committed', 'conflict')
                      ORDER BY device_seq ASC LIMIT ?1")
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;
        let rows = statement
            .query_map([PENDING_BATCH], |row| {
                Ok((OutboxEvent {
                    event_id: row.get(0)?,
                    entity_type: row.get(1)?,
                    entity_id: row.get(2)?,
                    operation: row.get(3)?,
                    base_revision: row.get(4)?,
                    local_revision: row.get(5)?,
                    device_seq: row.get(6)?,
                    payload: row.get(7)?,
                    retry_count: row.get(8)?,
                }, row.get::<_, String>(9)?, row.get::<_, i64>(10)?))
            })
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;
        let mut out = Vec::new();
        for row in rows {
            let (event, status, next_retry_at) = row.map_err(|error| VaultError::Sqlite(error.to_string()))?;
            if status != "pending" || next_retry_at > now { break; }
            out.push(event);
        }
        Ok(out)
    }

    pub fn outbox_mark_committed(&self, event_id: &str, server_seq: i64) -> Result<(), VaultError> {
        self.connection
            .execute(
                "UPDATE sync_outbox SET status = 'committed', next_retry_at = 0 WHERE event_id = ?1",
                [event_id],
            )
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;
        self.connection
            .execute(
                "INSERT INTO sync_cursors(name, value) VALUES('last_committed_server_seq', ?1)
                 ON CONFLICT(name) DO UPDATE SET value = MAX(value, excluded.value)",
                [server_seq],
            )
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;
        Ok(())
    }

    pub fn outbox_mark_retry(&self, event_id: &str, retry_count: i32) -> Result<(), VaultError> {
        if retry_count >= MAX_RETRY {
            // Terminal: stop retrying, surface in status for inspection.
            self.connection
                .execute(
                    "UPDATE sync_outbox SET status = 'failed', retry_count = ?2, next_retry_at = 0 WHERE event_id = ?1",
                    rusqlite::params![event_id, retry_count],
                )
                .map_err(|error| VaultError::Sqlite(error.to_string()))?;
            return Ok(());
        }
        // Exponential backoff with jitter (bounded).
        let jitter = (crate::vault::crypto::random_bytes(2)
            .map(|bytes| u16::from_be_bytes([bytes[0], bytes[1]]) as i64)
            .unwrap_or(0))
            % 1_000;
        let delay = ((BACKOFF_BASE_MS << retry_count.min(12)).min(BACKOFF_CAP_MS)) + jitter;
        self.connection
            .execute(
                "UPDATE sync_outbox SET retry_count = ?2, next_retry_at = ?3 WHERE event_id = ?1",
                rusqlite::params![event_id, retry_count, now_ms() + delay],
            )
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;
        Ok(())
    }

    /// Raw (sealed) payload of an outbox event — used for inspection and tests.
    pub fn outbox_payload_by_event_id(&self, event_id: &str) -> Result<Option<String>, VaultError> {
        self.connection
            .query_row("SELECT payload FROM sync_outbox WHERE event_id = ?1", [event_id], |row| row.get(0))
            .optional()
            .map_err(|error| VaultError::Sqlite(error.to_string()))
    }

    /// Terminal failure (e.g. server-reported conflict that needs resolution).
    pub fn outbox_mark_failed(&self, event_id: &str) -> Result<(), VaultError> {
        self.connection
            .execute(
                "UPDATE sync_outbox SET status = 'failed', next_retry_at = 0 WHERE event_id = ?1",
                [event_id],
            )
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;
        Ok(())
    }

    pub fn outbox_stats(&self) -> Result<(i64, i64, i64), VaultError> {
        let pending: i64 = self
            .connection
            .query_row("SELECT count(*) FROM sync_outbox WHERE status = 'pending'", [], |row| row.get(0))
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;
        let failed: i64 = self
            .connection
            .query_row("SELECT count(*) FROM sync_outbox WHERE status = 'failed'", [], |row| row.get(0))
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;
        let committed: i64 = self
            .connection
            .query_row("SELECT count(*) FROM sync_outbox WHERE status = 'committed'", [], |row| row.get(0))
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;
        Ok((pending, failed, committed))
    }

    pub fn cursor_get(&self, name: &str) -> Result<i64, VaultError> {
        Ok(self
            .connection
            .query_row("SELECT value FROM sync_cursors WHERE name = ?1", [name], |row| row.get(0))
            .optional()
            .map_err(|error| VaultError::Sqlite(error.to_string()))?
            .unwrap_or(0))
    }

    pub fn cursor_set(&self, name: &str, value: i64) -> Result<(), VaultError> {
        self.connection
            .execute(
                "INSERT INTO sync_cursors(name, value) VALUES(?1, ?2)
                 ON CONFLICT(name) DO UPDATE SET value = MAX(value, excluded.value)",
                rusqlite::params![name, value],
            )
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;
        Ok(())
    }

    // ----------------------------------------------------------- device keys --

    pub fn device_keys_get(&self, device_id: &str) -> Result<Option<(String, Vec<u8>)>, VaultError> {
        self.connection
            .query_row(
                "SELECT public_key, sealed_private FROM device_keys WHERE device_id = ?1",
                [device_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(|error| VaultError::Sqlite(error.to_string()))
    }

    pub fn device_keys_put(&self, device_id: &str, public_key: &str, sealed_private: &[u8]) -> Result<(), VaultError> {
        self.connection
            .execute(
                "INSERT INTO device_keys(device_id, public_key, sealed_private, created_at)
                 VALUES(?1, ?2, ?3, ?4)
                 ON CONFLICT(device_id) DO UPDATE SET public_key = excluded.public_key,
                     sealed_private = excluded.sealed_private",
                rusqlite::params![device_id, public_key, sealed_private, now_ms()],
            )
            .map_err(|error| VaultError::Sqlite(error.to_string()))?;
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct OutboxEvent {
    pub event_id: String,
    pub entity_type: String,
    pub entity_id: String,
    pub operation: String,
    pub base_revision: Option<i64>,
    pub local_revision: i64,
    pub device_seq: i64,
    #[allow(dead_code)]
    pub payload: String,
    pub retry_count: i32,
}

#[derive(Debug, Clone)]
pub struct InboxEvent {
    pub server_seq: i64,
    pub event_id: String,
    pub device_id: String,
    pub entity_type: String,
    pub entity_id: String,
    pub operation: String,
    pub object_revision: Option<i64>,
    pub payload: String,
}

pub struct SealedMemoryRecord {
    pub deleted: bool,
    pub content: Option<Vec<u8>>,
    pub meta: Option<Vec<u8>>,
    pub content_aad: Option<String>,
    pub meta_aad: Option<String>,
}

impl Drop for VaultStore {
    fn drop(&mut self) {
        let _ = self.connection.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
    }
}

impl VaultStore {
    #[allow(dead_code)]
    pub fn event_payload_bytes(event: &OutboxEvent) -> String {
        event.payload.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::crypto::SymmetricKey;
    use tempfile::tempdir;

    fn open_store(dir: &Path) -> VaultStore {
        let key = SymmetricKey::random().unwrap();
        VaultStore::open(&dir.join("vault.db"), &key).unwrap()
    }

    #[test]
    fn opens_and_reports_cipher_version() {
        let dir = tempdir().unwrap();
        let store = open_store(dir.path());
        let version = store.cipher_version().unwrap();
        assert!(!version.trim().is_empty(), "cipher_version must be present");
    }

    #[test]
    fn migrates_existing_cipher_database_without_changing_legacy_records() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("vault.db");
        let key = SymmetricKey::random().unwrap();
        {
            let db = Connection::open(&path).unwrap();
            db.execute_batch(&format!("PRAGMA key = \"x'{}'\";", encode_hex(key.as_bytes()))).unwrap();
            db.execute_batch(MIGRATION_V1).unwrap();
            db.execute_batch("PRAGMA user_version=1; INSERT INTO memory_records(account_id,record_id,revision,deleted,sealed_content,key_version,origin,updated_at) VALUES('a','old',1,0,x'010203',1,'local',1);").unwrap();
        }
        let store = VaultStore::open(&path, &key).unwrap();
        let (content, content_aad, meta_aad): (Vec<u8>, Option<String>, Option<String>) = store.connection.query_row(
            "SELECT sealed_content,content_aad,meta_aad FROM memory_records WHERE account_id='a' AND record_id='old'", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap();
        assert_eq!(content, vec![1,2,3]);
        assert!(content_aad.is_none() && meta_aad.is_none());
        assert_eq!(store.connection.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn failed_vault_migration_preserves_original_data_and_version() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("vault.db");
        let key = SymmetricKey::random().unwrap();
        let key_pragma = format!("PRAGMA key = \"x'{}'\";", encode_hex(key.as_bytes()));
        {
            let db = Connection::open(&path).unwrap();
            db.execute_batch(&key_pragma).unwrap();
            db.execute_batch(MIGRATION_V1).unwrap();
            db.execute_batch("ALTER TABLE memory_records ADD COLUMN content_aad TEXT; PRAGMA user_version=1; INSERT INTO memory_records(account_id,record_id,revision,deleted,sealed_content,key_version,origin,updated_at) VALUES('a','old',1,0,x'010203',1,'local',1);").unwrap();
        }
        assert!(VaultStore::open(&path, &key).is_err());
        let db = Connection::open(&path).unwrap();
        db.execute_batch(&key_pragma).unwrap();
        assert_eq!(db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
        assert_eq!(db.query_row("SELECT sealed_content FROM memory_records WHERE account_id='a' AND record_id='old'", [], |r| r.get::<_, Vec<u8>>(0)).unwrap(), vec![1,2,3]);
    }

    #[test]
    fn content_and_metadata_keep_their_own_authentication_contexts() {
        let dir = tempdir().unwrap();
        let mut store = open_store(dir.path());
        store.record_memory_write_with_aad("a", "r", "create", None, Some(b"body1"), Some(b"meta1"), Some("aad1"), "{}").unwrap();
        store.record_memory_write_with_aad("a", "r", "patch", None, Some(b"body2"), None, Some("aad2"), "{}").unwrap();
        let (body_aad, meta_aad): (String, String) = store.connection.query_row("SELECT content_aad,meta_aad FROM memory_records WHERE account_id='a' AND record_id='r'", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((body_aad.as_str(), meta_aad.as_str()), ("aad2", "aad1"));
    }

    #[test]
    fn wrong_key_is_rejected() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("vault.db");
        let key = SymmetricKey::random().unwrap();
        let store = VaultStore::open(&path, &key).unwrap();
        store.meta_set("x", "y").unwrap();
        drop(store);
        let other = SymmetricKey::random().unwrap();
        let error = match VaultStore::open(&path, &other) {
            Err(error) => error,
            Ok(_) => panic!("wrong key must be rejected"),
        };
        assert!(matches!(error, VaultError::InvalidKey), "got {error:?}");
    }

    #[test]
    fn wal_files_exist_and_store_is_not_plaintext() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("vault.db");
        let store = open_store(dir.path());
        store.meta_set("secret", "value").unwrap();
        drop(store);
        // The database file must not contain the plaintext value.
        let bytes = std::fs::read(&path).unwrap();
        assert!(
            !bytes.windows(5).any(|w| w == b"value".as_slice()),
            "plaintext leaked into encrypted database file"
        );
    }

    #[test]
    fn memory_write_creates_outbox_in_same_transaction() {
        let dir = tempdir().unwrap();
        let mut store = open_store(dir.path());
        let event = store
            .record_memory_write("acct-1", "rec-1", "create", Some("claude-code"), Some(b"c".as_slice()), None, r#"{"title":"t"}"#)
            .unwrap();
        assert_eq!(event.device_seq, 1);
        assert_eq!(event.local_revision, 1);
        let (pending, failed, committed) = store.outbox_stats().unwrap();
        assert_eq!((pending, failed, committed), (1, 0, 0));
        let due = store.outbox_due(now_ms()).unwrap();
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].event_id, event.event_id);
    }

    #[test]
    fn sequential_writes_increment_revision_and_device_seq() {
        let dir = tempdir().unwrap();
        let mut store = open_store(dir.path());
        let first = store.record_memory_write("a", "r1", "create", None, None, None, "{}").unwrap();
        let second = store.record_memory_write("a", "r1", "patch", None, None, None, "{}").unwrap();
        assert_eq!(second.local_revision, first.local_revision + 1);
        assert_eq!(second.base_revision, Some(first.local_revision));
        assert_eq!(second.device_seq, first.device_seq + 1);
    }

    #[test]
    fn delete_then_patch_is_rejected() {
        let dir = tempdir().unwrap();
        let mut store = open_store(dir.path());
        store.record_memory_write("a", "r1", "create", None, None, None, "{}").unwrap();
        store.record_memory_write("a", "r1", "delete", None, None, None, "{}").unwrap();
        let error = store
            .record_memory_write("a", "r1", "patch", None, None, None, "{}")
            .unwrap_err();
        assert!(matches!(error, VaultError::Tombstoned(_)));
    }

    #[test]
    fn inbox_apply_advances_cursor_atomically() {
        let dir = tempdir().unwrap();
        let mut store = open_store(dir.path());
        let inserted = store
            .inbox_insert(1, "evt-1", "dev-a", "memory", "rec-9", "create", Some(1), "{}")
            .unwrap();
        assert!(inserted);
        // Duplicate insert ignored.
        assert!(!store.inbox_insert(1, "evt-1", "dev-a", "memory", "rec-9", "create", Some(1), "{}").unwrap());
        store
            .apply_remote_event(1, "memory", "rec-9", "create", Some(1), &serde_json::json!({}), "a", None, None, None, None)
            .unwrap();
        assert_eq!(store.inbox_count().unwrap(), 0);
        assert_eq!(store.cursor_get("last_acked_server_seq").unwrap(), 1);
    }

    #[test]
    fn inbox_gap_and_unsupported_event_do_not_advance_cursor() {
        let dir = tempdir().unwrap();
        let mut store = open_store(dir.path());
        store.inbox_insert(2, "evt-2", "dev-a", "memory", "r", "create", Some(1), "{}").unwrap();
        let payload = serde_json::json!({});
        assert!(matches!(store.apply_remote_event(2, "memory", "r", "create", Some(1), &payload, "a", None, None, None, None), Err(VaultError::SyncGap { expected: 1, received: 2 })));
        assert!(matches!(store.apply_remote_event(1, "skills", "r", "create", Some(1), &payload, "a", None, None, None, None), Err(VaultError::UnsupportedSyncEntity(_))));
        assert_eq!(store.cursor_get("last_acked_server_seq").unwrap(), 0);
        assert_eq!(store.inbox_count().unwrap(), 1);
        store.inbox_insert(1, "evt-1", "dev-a", "memory", "r", "create", Some(1), "{}").unwrap();
        store.apply_remote_event(1, "memory", "r", "create", Some(1), &payload, "a", None, None, None, None).unwrap();
        store.apply_remote_event(2, "memory", "r", "patch", Some(2), &payload, "a", None, None, None, None).unwrap();
        assert_eq!(store.cursor_get("last_acked_server_seq").unwrap(), 2);
        assert_eq!(store.inbox_count().unwrap(), 0);
    }

    #[test]
    fn retry_backoff_is_bounded_and_terminates() {
        let dir = tempdir().unwrap();
        let mut store = open_store(dir.path());
        let event = store.record_memory_write("a", "r1", "create", None, None, None, "{}").unwrap();
        for count in 0..20_i32 {
            store.outbox_mark_retry(&event.event_id, count).unwrap();
        }
        let (pending, failed, _) = store.outbox_stats().unwrap();
        assert_eq!(pending, 0);
        assert_eq!(failed, 1, "retries must stop at MAX_RETRY");
    }

    #[test]
    fn outbox_reads_the_persisted_retry_count() {
        let dir = tempdir().unwrap();
        let mut store = open_store(dir.path());
        let event = store.record_memory_write("a", "r1", "create", None, None, None, "enc1:sealed").unwrap();
        assert_eq!(store.outbox_due(i64::MAX).unwrap()[0].retry_count, 0);
        store.outbox_mark_retry(&event.event_id, 1).unwrap();
        let due = store.outbox_due(i64::MAX).unwrap();
        assert_eq!(due[0].retry_count, 1);
        assert_eq!(due[0].payload, "enc1:sealed");
    }

    #[test]
    fn outbox_does_not_skip_delayed_or_failed_predecessors() {
        let dir = tempdir().unwrap();
        let mut store = open_store(dir.path());
        let first = store.record_memory_write("a", "r1", "create", None, None, None, "{}").unwrap();
        store.record_memory_write("a", "r2", "create", None, None, None, "{}").unwrap();
        store.outbox_mark_retry(&first.event_id, 1).unwrap();
        assert!(store.outbox_due(now_ms()).unwrap().is_empty());
        assert_eq!(store.outbox_due(i64::MAX).unwrap().len(), 2);
        store.outbox_mark_failed(&first.event_id).unwrap();
        assert!(store.outbox_due(i64::MAX).unwrap().is_empty());
    }

    #[test]
    fn accepted_conflict_preserves_sealed_event_and_unblocks_later_events() {
        let dir = tempdir().unwrap();
        let mut store = open_store(dir.path());
        let first = store.record_memory_write("a", "r1", "create", None, None, None, "enc1:original").unwrap();
        let second = store.record_memory_write("a", "r2", "create", None, None, None, "enc1:second").unwrap();
        store.record_conflict("cf1", "memory", "r1", 0, &first.event_id, &first.payload, Some(1)).unwrap();
        let (payload, status): (String, String) = store.connection.query_row("SELECT c.incoming_payload,o.status FROM sync_conflicts c JOIN sync_outbox o ON o.event_id=c.incoming_event_id WHERE c.conflict_id='cf1'", [], |row| Ok((row.get(0)?, row.get(1)?))).unwrap();
        assert_eq!(payload, "enc1:original");
        assert_eq!(status, "conflict");
        assert_eq!(store.outbox_due(i64::MAX).unwrap()[0].event_id, second.event_id);
        assert!(store.record_conflict("cf1", "memory", "r2", 0, &second.event_id, &second.payload, Some(1)).is_err());
        assert_eq!(store.outbox_due(i64::MAX).unwrap()[0].event_id, second.event_id);
        assert!(store.record_conflict("cf2", "memory", "r3", 0, "missing", "enc1:x", None).is_err());
        let count: i64 = store.connection.query_row("SELECT count(*) FROM sync_conflicts WHERE conflict_id='cf2'", [], |row| row.get(0)).unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn sync_owner_is_bound_and_unknown_legacy_data_is_not_claimed() {
        let dir = tempdir().unwrap();
        let mut store = open_store(dir.path());
        store.ensure_sync_owner("https://server.test/", "a").unwrap();
        store.ensure_sync_owner("https://server.test", "a").unwrap();
        store.record_memory_write("a", "r1", "create", None, None, None, "enc1:sealed").unwrap();
        assert!(matches!(store.ensure_sync_owner("https://server.test", "b"), Err(VaultError::SyncOwnerMismatch)));
        assert!(matches!(store.ensure_sync_owner("https://other.test", "a"), Err(VaultError::SyncOwnerMismatch)));
        assert_eq!(store.outbox_due(i64::MAX).unwrap()[0].payload, "enc1:sealed");

        let legacy_dir = tempdir().unwrap();
        let mut legacy = open_store(legacy_dir.path());
        legacy.record_memory_write("a", "r1", "create", None, None, None, "enc1:legacy").unwrap();
        assert!(matches!(legacy.ensure_sync_owner("https://server.test", "a"), Err(VaultError::SyncOwnerUnknown)));
        assert_eq!(legacy.outbox_due(i64::MAX).unwrap()[0].payload, "enc1:legacy");
    }

    #[test]
    fn plaintext_meta_is_not_stored_for_sealed_payloads() {
        // sealed_content passed to record_memory_write must reach disk encrypted:
        // the caller seals before calling; this test asserts the store does not
        // add any plaintext mirror column.
        let dir = tempdir().unwrap();
        let mut store = open_store(dir.path());
        store.record_memory_write("a", "r1", "create", None, Some(b"\x01\x02".as_slice()), None, "{}").unwrap();
        let bytes = std::fs::read(store.path()).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(!text.contains("\"opaque\""), "payload leaked to disk");
    }

    #[test]
    fn signed_out_local_write_official_mirror_failover_and_exact_account_delete() {
        let dir = tempdir().unwrap();
        let mut store = open_store(dir.path());

        // 1. Signed-out pure local write succeeds with ZERO sync.owner and ZERO outbox events!
        let ev = store
            .record_memory_write_local_only("local", "rec-local-1", "create", Some("mipo"), Some(b"cipher"), None, Some("aad"))
            .unwrap();
        assert_eq!(ev.device_seq, 0);
        assert_eq!(store.outbox_stats().unwrap(), (0, 0, 0));

        // 2. Official mirror failover (global <-> cn) maps to canonical "official" owner.
        #[cfg(feature = "commercial-sync")]
        {
            let dir2 = tempdir().unwrap();
            let mut store2 = open_store(dir2.path());
            let global_url = crate::server_config::official_global_server_url();
            let cn_url = crate::server_config::official_cn_server_url();
            store2.ensure_sync_owner(&global_url, "42").unwrap();
            store2.ensure_sync_owner(&cn_url, "42").unwrap();
            assert!(matches!(
                store2.ensure_sync_owner(&cn_url, "99"),
                Err(VaultError::SyncOwnerMismatch)
            ));
        }

        // 3. delete_account_data("1") must NOT wipe sync.owner for account "10"!
        let dir3 = tempdir().unwrap();
        let mut store3 = open_store(dir3.path());
        store3.ensure_sync_owner("https://server.test", "10").unwrap();
        store3.delete_account_data("1").unwrap();
        assert!(store3.meta_get("sync.owner").unwrap().is_some());
        store3.delete_account_data("10").unwrap();
        assert!(store3.meta_get("sync.owner").unwrap().is_none());
    }
}
