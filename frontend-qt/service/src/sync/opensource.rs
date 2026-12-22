//! Open-Core local sync adapter (`opensource-core` default).
//!
//! Exposes pure-local SQLCipher memory queries (`local_ops`), local MCP
//! task/memory execution (`local_mcp`), and background task probes (`task_watcher`)
//! without any cloud sync engine or remote transport dependencies.

#[path = "host_handlers.rs"]
pub mod host_handlers;
#[path = "local_mcp.rs"]
pub mod local_mcp;
#[path = "local_ops.rs"]
pub mod local_ops;
#[path = "task_watcher.rs"]
pub mod task_watcher;

use crate::api::MemoryClient;
use crate::vault::crypto::{SymmetricKey, open_sealed, seal_random};
use crate::vault::{SharedVault, VaultError};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use ed25519_dalek::SigningKey;
use rand_core::{OsRng, RngCore};
use serde_json::{Value, json};
use std::fmt;
use std::sync::Arc;
use zeroize::Zeroize;

pub const SCHEMA_VERSION: i64 = 1;

#[derive(Clone, Debug)]
pub struct SyncContext {
    pub account_id: String,
    pub device_id: String,
    pub server: String,
}

#[derive(Debug)]
pub struct EngineError {
    pub code: String,
    pub message: String,
}

impl EngineError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

pub fn to_engine_error(error: VaultError) -> EngineError {
    EngineError::new("VAULT_ERROR", error.to_string())
}

pub fn clear_enrollment_cache() {}
pub fn notify_sync_engine() {}
pub fn schedule_silent_login_sync() {}

const EVENT_PAYLOAD_CONTEXT: &[u8] = b"mipo/vault/v1/event-payload";
const DEVICE_PRIVATE_CONTEXT: &[u8] = b"mipo/vault/v1/device-private";

pub fn seal_payload(key: &SymmetricKey, payload: &str) -> Result<String, VaultError> {
    let sealed = seal_random(key, payload.as_bytes(), EVENT_PAYLOAD_CONTEXT)?;
    Ok(format!("enc1:{}", B64.encode(&sealed)))
}

pub fn open_payload(key: &SymmetricKey, stored: &str) -> Result<Value, VaultError> {
    let text = stored
        .strip_prefix("enc1:")
        .ok_or_else(|| VaultError::Crypto(crate::vault::crypto::CryptoError::Malformed))?;
    let bytes = B64
        .decode(text)
        .map_err(|_| VaultError::Crypto(crate::vault::crypto::CryptoError::Malformed))?;
    let opened = open_sealed(key, &bytes, EVENT_PAYLOAD_CONTEXT)?;
    serde_json::from_slice(&opened).map_err(|error| VaultError::Sqlite(error.to_string()))
}

pub(crate) fn ensure_device_keys(vault: &SharedVault) -> Result<(String, SigningKey), EngineError> {
    let row_key = "local_device_key".to_owned();
    let existing = vault
        .with_store_background(|store| store.device_keys_get(&row_key))
        .map_err(to_engine_error)?;
    if let Some((public_hex, sealed_private)) = existing {
        let event_key = vault.event_key().map_err(to_engine_error)?;
        let mut seed_bytes = crate::vault::keys::open_secret(
            &event_key,
            &sealed_private,
            std::str::from_utf8(DEVICE_PRIVATE_CONTEXT).unwrap_or("device"),
        )
        .map_err(|error| to_engine_error(error.into()))?;
        if seed_bytes.len() == 32 {
            let mut seed = [0_u8; 32];
            seed.copy_from_slice(&seed_bytes);
            seed_bytes.zeroize();
            let signing = SigningKey::from_bytes(&seed);
            seed.zeroize();
            return Ok((public_hex, signing));
        }
        seed_bytes.zeroize();
    }
    let mut seed = [0_u8; 32];
    OsRng.fill_bytes(&mut seed);
    let signing = SigningKey::from_bytes(&seed);
    let public_hex = crate::vault::keys::encode_hex(signing.verifying_key().as_bytes());
    let event_key = vault.event_key().map_err(to_engine_error)?;
    let sealed = crate::vault::keys::seal_secret(
        &event_key,
        signing.to_bytes().as_slice(),
        std::str::from_utf8(DEVICE_PRIVATE_CONTEXT).unwrap_or("device"),
    )
    .map_err(|error| to_engine_error(error.into()))?;
    vault
        .with_store_background(|store| store.device_keys_put(&row_key, &public_hex, &sealed))
        .map_err(to_engine_error)?;
    seed.zeroize();
    Ok((public_hex, signing))
}

pub struct SyncEngine;

impl SyncEngine {
    pub fn spawn(_vault: SharedVault, _client: Arc<std::sync::Mutex<MemoryClient>>) -> Self {
        Self
    }
    pub fn stop(&self) {}
}

pub mod events {
    pub const SCHEMA_VERSION: i64 = 1;
}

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
    let key: SymmetricKey = vault.memory_key()?;
    let aad = format!("mipo/vault/v1|account={account_id}|record={record_id}|schema=1");
    let sealed_content = content
        .map(|text| seal_random(&key, text.as_bytes(), aad.as_bytes()))
        .transpose()?;
    let sealed_meta = meta
        .map(|val| seal_random(&key, val.to_string().as_bytes(), aad.as_bytes()))
        .transpose()?;
    let local_acct = if account_id.trim().is_empty() {
        "local"
    } else {
        account_id
    };
    if !server.trim().is_empty() && !local_acct.eq_ignore_ascii_case("local") {
        let event_key = vault.event_key()?;
        let sealed_payload = seal_payload(&event_key, &sync_payload.to_string())?;
        let event = vault.with_store(|store| {
            store.ensure_sync_owner(server, local_acct)?;
            store.record_memory_write_with_aad(
                local_acct,
                record_id,
                operation,
                source_agent,
                sealed_content.as_deref(),
                sealed_meta.as_deref(),
                Some(&aad),
                &sealed_payload,
            )
        })?;
        return Ok(json!({
            "event_id": event.event_id,
            "device_seq": event.device_seq,
            "local_revision": event.local_revision,
            "queued": false,
            "local_only": true,
        }));
    }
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
    Ok(json!({
        "event_id": event.event_id,
        "device_seq": 0,
        "local_revision": event.local_revision,
        "queued": false,
        "local_only": true,
    }))
}
