//! Local-first memory queries, multi-category entity writes (with local-only
//! secret guards), paginated snapshot recovery, conflict semantic merge
//! resolution, per-category sync policies, and device management helpers.

#[cfg(feature = "commercial-sync")]
use crate::sync::{
    BandwidthPacer, DELTA_BATCH_SIZE, EngineError, SNAPSHOT_PAGE_LIMIT, SyncContext, content_aad,
    ensure_device_session, http_url, request_json,
    request_json_measured, sync_once_with_context, to_engine_error,
};
use crate::sync::{open_payload, seal_payload};
use crate::vault::crypto::{open_sealed, seal_random};
use crate::vault::{SharedVault, VaultError};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use serde_json::{Value, json};

/// Sensitive keys that MUST remain local-only and never sync across devices.
const LOCAL_ONLY_FIELD_NAMES: [&str; 12] = [
    "api_key",
    "apikey",
    "mcp_token",
    "access_token",
    "refresh_token",
    "session_token",
    "cookie",
    "cookies",
    "private_key",
    "local_path",
    "temp_path",
    "runtime_secret",
];

/// Returns `Err` if a non-memory configuration/entity payload attempts to sync
/// credentials, cookies, or device-local paths across devices.
pub fn check_no_local_only_secrets(value: &Value) -> Result<(), VaultError> {
    match value {
        Value::Object(map) => {
            for (k, v) in map {
                let lower = k.to_ascii_lowercase();
                if LOCAL_ONLY_FIELD_NAMES.iter().any(|bad| lower == *bad || lower.ends_with(bad)) {
                    return Err(VaultError::Sqlite(format!(
                        "SYNC_LOCAL_ONLY_BLOCKED: field '{k}' is device-local and cannot be synced"
                    )));
                }
                check_no_local_only_secrets(v)?;
            }
        }
        Value::Array(items) => {
            for item in items {
                check_no_local_only_secrets(item)?;
            }
        }
        _ => {}
    }
    Ok(())
}

#[derive(Clone)]
struct CachedDecryptedRows {
    fingerprint: (i64, i64, i64, i64, i64),
    key_bytes: crate::vault::crypto::SymmetricKey,
    rows: Arc<Vec<Value>>,
}

fn decrypted_memory_cache() -> &'static Mutex<HashMap<(String, String, bool, String), CachedDecryptedRows>> {
    static CACHE: OnceLock<Mutex<HashMap<(String, String, bool, String), CachedDecryptedRows>>> =
        OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

type MergedMemoryCacheKey = (String, String, String, bool);

#[derive(Clone)]
struct CachedMergedRows {
    primary_fp: (i64, i64, i64, i64, i64),
    primary_key: crate::vault::crypto::SymmetricKey,
    secondary_fp: Option<(i64, i64, i64, i64, i64)>,
    secondary_key: Option<crate::vault::crypto::SymmetricKey>,
    overwrite_cutoff_ms: i64,
    rows: Arc<Vec<Value>>,
}

fn merged_memory_cache() -> &'static Mutex<HashMap<MergedMemoryCacheKey, CachedMergedRows>> {
    static CACHE: OnceLock<Mutex<HashMap<MergedMemoryCacheKey, CachedMergedRows>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn decrypt_memory_rows(
    vault: &SharedVault,
    account_id: &str,
    include_deleted: bool,
    origin_tag: Option<&str>,
) -> Result<Arc<Vec<Value>>, VaultError> {
    let key = vault.memory_key()?;
    let db_path = vault.db_path().to_string_lossy().into_owned();
    let cache_key = (
        db_path,
        account_id.to_owned(),
        include_deleted,
        origin_tag.unwrap_or("").to_owned(),
    );
    let fingerprint = vault
        .with_store(|store| store.memory_records_fingerprint(account_id, include_deleted))?;
    if let Ok(guard) = decrypted_memory_cache().lock()
        && let Some(hit) = guard.get(&cache_key)
        && hit.fingerprint == fingerprint
        && hit.key_bytes == key
    {
        return Ok(Arc::clone(&hit.rows));
    }
    let rows = vault.with_store(|store| store.list_sealed_memory_records(account_id, include_deleted))?;
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let mut meta_failed = false;
        let mut entry = if let (Some(meta_blob), Some(meta_aad)) = (&row.meta, row.meta_aad.as_deref()) {
            match open_sealed(&key, meta_blob, meta_aad.as_bytes()) {
                Ok(opened) => serde_json::from_slice::<Value>(&opened).unwrap_or_else(|_| json!({})),
                Err(_) => {
                    meta_failed = true;
                    json!({})
                }
            }
        } else {
            json!({})
        };
        let mut content_failed = false;
        if let (Some(content_blob), Some(content_aad)) = (&row.content, row.content_aad.as_deref()) {
            match open_sealed(&key, content_blob, content_aad.as_bytes()) {
                Ok(opened) => {
                    let text = String::from_utf8_lossy(&opened).into_owned();
                    if entry.get("body").is_none() {
                        entry["body"] = json!(text);
                    }
                    entry["content"] = json!(text);
                }
                Err(_) => {
                    content_failed = true;
                }
            }
        }
        // Never allow a single corrupted or mismatched-key row to abort the entire
        // vault read and hide thousands of valid memories.
        if (meta_failed && (content_failed || row.content.is_none()))
            || (content_failed && row.meta.is_none())
        {
            continue;
        }
        entry["id"] = json!(row.record_id);
        entry["revision"] = json!(row.revision);
        entry["deleted"] = json!(row.deleted);
        if row.deleted && entry.get("deleted_at").and_then(Value::as_i64).is_none() {
            entry["deleted_at"] = json!(row.updated_at);
        } else if !row.deleted
            && let Some(map) = entry.as_object_mut()
        {
            map.remove("deleted_at");
        }
        entry["key_version"] = json!(row.key_version);
        entry["updated_at"] = json!(row.updated_at);
        if let Some(origin) = origin_tag {
            entry["origin"] = json!(origin);
        }
        if let Some(agent) = row.source_agent {
            if entry.get("source_agent").is_none() {
                entry["source_agent"] = json!(agent);
            }
        }
        out.push(entry);
    }
    let arc_out = Arc::new(out);
    if let Ok(mut guard) = decrypted_memory_cache().lock() {
        if guard.len() >= 16 {
            guard.clear();
        }
        guard.insert(
            cache_key,
            CachedDecryptedRows {
                fingerprint,
                key_bytes: key,
                rows: Arc::clone(&arc_out),
            },
        );
    }
    Ok(arc_out)
}

/// Zero-copy cached merge of universal `vault-local.db` + active account cloud vault.
pub fn local_memory_list_arc(
    vault: &SharedVault,
    account_id: &str,
    include_deleted: bool,
) -> Result<Arc<Vec<Value>>, VaultError> {
    let primary_db = vault.db_path().to_string_lossy().into_owned();
    let companion = vault.companion_local_vault();
    let secondary_db = companion
        .as_ref()
        .map(|c| c.db_path().to_string_lossy().into_owned())
        .unwrap_or_default();
    let cache_key: MergedMemoryCacheKey = (
        primary_db,
        secondary_db,
        account_id.to_owned(),
        include_deleted,
    );

    if let Some(ref comp) = companion {
        let primary_key = vault.memory_key()?;
        let primary_fp = vault
            .with_store(|store| store.memory_records_fingerprint(account_id, false))
            .ok();
        let comp_key = comp.memory_key().ok();
        let comp_fp = comp
            .with_store(|store| store.memory_records_fingerprint("local", true))
            .ok();
        let overwrite_cutoff_ms = comp
            .with_store_background(|store| {
                Ok(store
                    .meta_get("via.sync.overwrite_cutoff_ms")?
                    .and_then(|v| v.parse::<i64>().ok())
                    .unwrap_or(0))
            })
            .unwrap_or(0);

        if let Some(pfp) = primary_fp
            && let Ok(guard) = merged_memory_cache().lock()
            && let Some(hit) = guard.get(&cache_key)
            && hit.primary_fp == pfp
            && hit.primary_key == primary_key
            && hit.secondary_fp == comp_fp
            && hit.secondary_key == comp_key
            && hit.overwrite_cutoff_ms == overwrite_cutoff_ms
        {
            return Ok(Arc::clone(&hit.rows));
        }

        let mut by_id: HashMap<String, Value> = HashMap::new();
        let mut merge_rows = |rows: &[Value], cutoff: i64| {
            for item in rows {
                let new_ts = item.get("updated_at").and_then(Value::as_i64).unwrap_or(0);
                if cutoff > 0 && new_ts <= cutoff {
                    continue;
                }
                let Some(id) = item.get("id").and_then(Value::as_str) else {
                    continue;
                };
                match by_id.get(id) {
                    Some(existing) => {
                        let old_ts = existing.get("updated_at").and_then(Value::as_i64).unwrap_or(0);
                        if new_ts > old_ts {
                            by_id.insert(id.to_owned(), item.clone());
                        }
                    }
                    None => {
                        by_id.insert(id.to_owned(), item.clone());
                    }
                }
            }
        };

        if let Ok(local_rows) = decrypt_memory_rows(comp, "local", true, Some("local")) {
            merge_rows(&local_rows, 0);
        }
        if let Ok(acct_rows) = decrypt_memory_rows(vault, account_id, false, None) {
            merge_rows(&acct_rows, overwrite_cutoff_ms);
        }

        let mut out: Vec<Value> = by_id
            .into_values()
            .filter(|rec| {
                include_deleted
                    || (rec.get("deleted").and_then(Value::as_bool) != Some(true)
                        && rec.get("deleted_at").and_then(Value::as_i64).is_none())
            })
            .collect();
        out.sort_by(|a, b| {
            b.get("updated_at")
                .and_then(Value::as_i64)
                .unwrap_or(0)
                .cmp(&a.get("updated_at").and_then(Value::as_i64).unwrap_or(0))
        });
        let arc_out = Arc::new(out);
        if let Some(pfp) = primary_fp
            && let Ok(mut guard) = merged_memory_cache().lock()
        {
            if guard.len() >= 16 {
                guard.clear();
            }
            guard.insert(
                cache_key,
                CachedMergedRows {
                    primary_fp: pfp,
                    primary_key,
                    secondary_fp: comp_fp,
                    secondary_key: comp_key,
                    overwrite_cutoff_ms,
                    rows: Arc::clone(&arc_out),
                },
            );
        }
        return Ok(arc_out);
    }

    let primary_key = vault.memory_key()?;
    let primary_fp = vault
        .with_store(|store| store.memory_records_fingerprint(account_id, true))?;
    let secondary_fp = if account_id != "local" {
        vault
            .with_store(|store| store.memory_records_fingerprint("local", true))
            .ok()
    } else {
        None
    };

    if let Ok(guard) = merged_memory_cache().lock()
        && let Some(hit) = guard.get(&cache_key)
        && hit.primary_fp == primary_fp
        && hit.primary_key == primary_key
        && hit.secondary_fp == secondary_fp
        && hit.secondary_key.is_none()
        && hit.overwrite_cutoff_ms == 0
    {
        return Ok(Arc::clone(&hit.rows));
    }

    let mut by_id: HashMap<String, Value> = HashMap::new();
    let mut merge_rows = |rows: &[Value]| {
        for item in rows {
            let Some(id) = item.get("id").and_then(Value::as_str) else {
                continue;
            };
            let new_ts = item.get("updated_at").and_then(Value::as_i64).unwrap_or(0);
            match by_id.get(id) {
                Some(existing) => {
                    let old_ts = existing.get("updated_at").and_then(Value::as_i64).unwrap_or(0);
                    if new_ts > old_ts {
                        by_id.insert(id.to_owned(), item.clone());
                    }
                }
                None => {
                    by_id.insert(id.to_owned(), item.clone());
                }
            }
        }
    };

    let primary_rows = decrypt_memory_rows(vault, account_id, true, None)?;
    merge_rows(&primary_rows);
    if account_id != "local"
        && let Ok(local_rows) = decrypt_memory_rows(vault, "local", true, Some("local"))
    {
        merge_rows(&local_rows);
    }

    let mut out: Vec<Value> = by_id
        .into_values()
        .filter(|rec| {
            include_deleted
                || (rec.get("deleted").and_then(Value::as_bool) != Some(true)
                    && rec.get("deleted_at").and_then(Value::as_i64).is_none())
        })
        .collect();
    out.sort_by(|a, b| {
        b.get("updated_at")
            .and_then(Value::as_i64)
            .unwrap_or(0)
            .cmp(&a.get("updated_at").and_then(Value::as_i64).unwrap_or(0))
    });
    let arc_out = Arc::new(out);
    if let Ok(mut guard) = merged_memory_cache().lock() {
        if guard.len() >= 16 {
            guard.clear();
        }
        guard.insert(
            cache_key,
            CachedMergedRows {
                primary_fp,
                primary_key,
                secondary_fp,
                secondary_key: None,
                overwrite_cutoff_ms: 0,
                rows: Arc::clone(&arc_out),
            },
        );
    }
    Ok(arc_out)
}

/// Decrypt all local vault memory records for `account_id` (works 100% offline).
/// Machine-universal `vault-local.db` is ALWAYS included and authoritative on newer
/// edits/tombstones, so switching accounts or signing out NEVER hides or resurrects
/// local AI memories.
pub fn local_memory_list(
    vault: &SharedVault,
    account_id: &str,
    include_deleted: bool,
) -> Result<Vec<Value>, VaultError> {
    local_memory_list_arc(vault, account_id, include_deleted).map(|arc| (*arc).clone())
}

/// Directly write a memory record into machine-universal `vault-local.db`
/// (`account_id = "local"`), guaranteeing it survives sign-out and account switches.
pub fn write_local_universal_memory(
    vault: &SharedVault,
    record_id: &str,
    deleted: bool,
    source_agent: Option<&str>,
    content: Option<&str>,
    meta: Option<&Value>,
) -> Result<i64, VaultError> {
    let target = vault
        .ensure_local_universal_vault()
        .unwrap_or_else(|| vault.clone());
    let _ = target.unlock();
    let target_acct = "local";
    let key = target.memory_key()?;
    let c_aad = format!("mipo/vault/v1/content|account={target_acct}|record={record_id}|schema=1");
    let m_aad = format!("mipo/vault/v1/meta|account={target_acct}|record={record_id}|schema=1");
    let sealed_content = match content {
        Some(text) => Some(seal_random(&key, text.as_bytes(), c_aad.as_bytes())?),
        None => None,
    };
    let sealed_meta = match meta {
        Some(val) => Some(seal_random(&key, val.to_string().as_bytes(), m_aad.as_bytes())?),
        None => None,
    };
    target.with_store_background(|store| {
        if store.meta_get("sync.enabled")?.is_none() {
            store.meta_set("sync.enabled", "1")?;
        }
        store.upsert_local_memory_record(
            target_acct,
            record_id,
            deleted,
            source_agent,
            sealed_content.as_deref(),
            sealed_meta.as_deref(),
            sealed_content.as_ref().map(|_| c_aad.as_str()),
            sealed_meta.as_ref().map(|_| m_aad.as_str()),
        )
    })
}

/// Decrypt a single local memory record by `record_id` (works 100% offline).
pub fn local_memory_get(
    vault: &SharedVault,
    account_id: &str,
    record_id: &str,
) -> Result<Option<Value>, VaultError> {
    let all = local_memory_list_arc(vault, account_id, true)?;
    Ok(all
        .iter()
        .find(|r| r.get("id").and_then(Value::as_str) == Some(record_id))
        .cloned())
}

/// Offline full-text filter over decrypted local vault memory records.
pub fn local_memory_search(
    vault: &SharedVault,
    account_id: &str,
    query: &str,
    limit: usize,
) -> Result<Vec<Value>, VaultError> {
    let needle = query.trim().to_ascii_lowercase();
    let all = local_memory_list_arc(vault, account_id, false)?;
    let matches: Vec<Value> = all
        .iter()
        .filter(|rec| {
            if needle.is_empty() {
                return true;
            }
            let hay = format!(
                "{} {} {} {}",
                rec.get("title").and_then(Value::as_str).unwrap_or(""),
                rec.get("summary").and_then(Value::as_str).unwrap_or(""),
                rec.get("body").and_then(Value::as_str).unwrap_or(""),
                rec.get("project").and_then(Value::as_str).unwrap_or(""),
            )
            .to_ascii_lowercase();
            hay.contains(&needle)
        })
        .take(limit.clamp(1, 200))
        .cloned()
        .collect();
    Ok(matches)
}

/// Write any non-memory synced entity (`skills`, `agent_config`,
/// `agent_permissions`, `memory_relations`, `app_preferences`, `app_spec`, etc.)
/// into the encrypted vault and (unless policy is `local_only`) queue an outbox
/// event in the same transaction.
pub fn local_entity_write(
    vault: &SharedVault,
    server: &str,
    account_id: &str,
    device_id: &str,
    entity_type: &str,
    entity_id: &str,
    operation: &str,
    payload: &Value,
) -> Result<Value, VaultError> {
    check_no_local_only_secrets(payload)?;
    let policy = vault.with_store(|store| store.policy_get(entity_type))?;
    let memory_key = vault.memory_key()?;
    let aad = format!(
        "mipo/vault/v1/entity|account={account_id}|device={device_id}|type={entity_type}|id={entity_id}|schema=1"
    );
    let sealed_entity = seal_random(&memory_key, payload.to_string().as_bytes(), aad.as_bytes())?;
    if policy == "local_only" {
        // Store encrypted locally only; never create an outbox event.
        vault.with_store(|store| {
            store.ensure_sync_owner(server, account_id)?;
            store.apply_snapshot_objects(
                account_id,
                -1,
                &[],
                &[(
                    entity_type.to_owned(),
                    entity_id.to_owned(),
                    1,
                    operation == "delete",
                    Some(sealed_entity.clone()),
                    Some(aad.clone()),
                )],
            )
        })?;
        return Ok(json!({
            "entity_type": entity_type,
            "entity_id": entity_id,
            "queued": false,
            "policy": "local_only",
        }));
    }
    let event_key = vault.event_key()?;
    let mut wire_payload = payload.clone();
    if let Some(map) = wire_payload.as_object_mut() {
        map.entry("account_id").or_insert_with(|| json!(account_id));
        map.entry("device_id").or_insert_with(|| json!(device_id));
    }
    let sealed_outbox = seal_payload(&event_key, &wire_payload.to_string())?;
    let event = vault.with_store(|store| {
        store.ensure_sync_owner(server, account_id)?;
        store.record_entity_write(
            account_id,
            entity_type,
            entity_id,
            operation,
            Some(&sealed_entity),
            Some(&aad),
            &sealed_outbox,
        )
    })?;
    crate::sync::notify_sync_engine();
    Ok(json!({
        "event_id": event.event_id,
        "device_seq": event.device_seq,
        "local_revision": event.local_revision,
        "queued": true,
        "policy": policy,
    }))
}

#[cfg(feature = "commercial-sync")]
mod cloud_ops {
    use super::*;

pub(super) type SealedMemoryRow = (String, i64, bool, Option<String>, Option<Vec<u8>>, Option<Vec<u8>>, Option<String>);
type SealedEntityRow = (String, String, i64, bool, Option<Vec<u8>>, Option<String>);

pub(super) fn seal_remote_objects(
    ctx: &SyncContext,
    memory_key: &crate::vault::crypto::SymmetricKey,
    objects: &[Value],
) -> Result<(Vec<SealedMemoryRow>, Vec<SealedEntityRow>), EngineError> {
    let mut mem_rows = Vec::new();
    let mut ent_rows = Vec::new();
    for obj in objects {
        let etype = obj["entity_type"].as_str().unwrap_or("memory");
        let eid = obj["entity_id"].as_str().unwrap_or("");
        if eid.is_empty() {
            continue;
        }
        let rev = obj["revision"].as_i64().unwrap_or(1);
        let deleted = obj["deleted"].as_i64().unwrap_or(0) != 0;
        let mut payload = obj["payload"].clone();
        if let Some(map) = payload.as_object_mut() {
            map.insert("account_id".to_owned(), json!(ctx.account_id));
            map.entry("device_id").or_insert_with(|| json!(ctx.device_id));
        }
        if etype == "memory" {
            let aad = content_aad(&payload, eid);
            let rec = payload.get("record").filter(|v| v.is_object());
            let body = rec
                .and_then(|r| r.get("body"))
                .or_else(|| payload.get("content"))
                .and_then(Value::as_str);
            let sealed_content = body
                .map(|b| seal_random(memory_key, b.as_bytes(), aad.as_bytes()).map_err(|e| to_engine_error(e.into())))
                .transpose()?;
            let meta_source = rec.unwrap_or(&payload);
            let sealed_meta = Some(
                seal_random(memory_key, meta_source.to_string().as_bytes(), aad.as_bytes())
                    .map_err(|e| to_engine_error(e.into()))?,
            );
            let source_agent = rec
                .and_then(|r| r.get("source_agent"))
                .or_else(|| payload.get("source_agent"))
                .and_then(Value::as_str)
                .map(str::to_owned);
            mem_rows.push((eid.to_owned(), rev, deleted, source_agent, sealed_content, sealed_meta, Some(aad)));
        } else {
            let aad = format!("mipo/vault/v1/entity|account={}|type={etype}|id={eid}|schema=1", ctx.account_id);
            let sealed = seal_random(memory_key, payload.to_string().as_bytes(), aad.as_bytes())
                .map_err(|e| to_engine_error(e.into()))?;
            ent_rows.push((etype.to_owned(), eid.to_owned(), rev, deleted, Some(sealed), Some(aad)));
        }
    }
    Ok((mem_rows, ent_rows))
}

/// Paginated consistent snapshot restore for a new or recovering device.
/// Pulls small paced pages (`limit=20`) at a single consistent `server_seq`
/// boundary so a 1 Mbps uplink is never saturated, re-seals every object under
/// this device's own `K_MEMORY`, commits to SQLCipher, and ACKs.
pub fn restore_from_snapshot(vault: &SharedVault, ctx: &SyncContext) -> Result<Value, EngineError> {
    vault
        .with_store_background(|store| store.ensure_sync_owner(&ctx.server, &ctx.account_id))
        .map_err(to_engine_error)?;
    let (_, signing, eff_ctx) = ensure_device_session(vault, ctx)?;
    let ctx = &eff_ctx;
    let mut pacer = BandwidthPacer::new();
    restore_from_snapshot_with_signing(vault, ctx, &signing, &mut pacer)
}

/// Mirror active remote snapshot/delta objects directly into machine-universal
/// `vault-local.db` in a single transaction so newly synced cloud content appears
/// progressively and immediately across all accounts.
pub(crate) fn mirror_active_remote_objects_to_local(vault: &SharedVault, objects: &[Value]) -> usize {
    let Some(universal) = vault.ensure_local_universal_vault() else {
        return 0;
    };
    let Ok(memory_key) = universal.memory_key() else {
        return 0;
    };
    let now = crate::vault::store::now_ms();
    let mut mems = Vec::new();
    let mut ents = Vec::new();
    for obj in objects {
        if obj["deleted"].as_i64().unwrap_or(0) != 0 {
            continue;
        }
        let etype = obj["entity_type"].as_str().unwrap_or("memory");
        let eid = obj["entity_id"].as_str().unwrap_or("").trim();
        if eid.is_empty() {
            continue;
        }
        let rev = obj["revision"].as_i64().unwrap_or(1).max(1);
        let payload = &obj["payload"];
        let ts = obj["updated_at"]
            .as_i64()
            .or_else(|| {
                payload
                    .get("record")
                    .and_then(|r| r.get("updated_at"))
                    .and_then(Value::as_i64)
            })
            .or_else(|| payload.get("updated_at").and_then(Value::as_i64))
            .unwrap_or(now);
        if etype == "memory" {
            let rec = payload.get("record").filter(|v| v.is_object());
            let body = rec
                .and_then(|r| r.get("body"))
                .or_else(|| payload.get("content"))
                .and_then(Value::as_str);
            let c_aad = format!("mipo/vault/v1/content|account=local|record={eid}|schema=1");
            let m_aad = format!("mipo/vault/v1/meta|account=local|record={eid}|schema=1");
            let sealed_content = body.and_then(|b| seal_random(&memory_key, b.as_bytes(), c_aad.as_bytes()).ok());
            let meta_source = rec.unwrap_or(payload);
            let sealed_meta = seal_random(&memory_key, meta_source.to_string().as_bytes(), m_aad.as_bytes()).ok();
            let source_agent = rec
                .and_then(|r| r.get("source_agent"))
                .or_else(|| payload.get("source_agent"))
                .and_then(Value::as_str)
                .map(str::to_owned);
            mems.push((
                eid.to_owned(),
                rev,
                false,
                source_agent,
                sealed_content,
                sealed_meta,
                c_aad,
                m_aad,
                ts,
            ));
        } else {
            let norm_type = match etype {
                "skills" => "skill",
                "skill" | "task" | "local_agent" | "agent_config" | "agent_permissions" | "memory_relations" => etype,
                _ => continue,
            };
            let aad = format!("mipo/vault/v1/local-entity|account=local|type={norm_type}|id={eid}|schema=1");
            if let Ok(sealed) = seal_random(&memory_key, payload.to_string().as_bytes(), aad.as_bytes()) {
                ents.push((norm_type.to_owned(), eid.to_owned(), rev, false, Some(sealed), aad, ts));
            }
        }
    }
    if mems.is_empty() && ents.is_empty() {
        return 0;
    }
    universal
        .with_store_background(|store| store.consolidate_batch_if_newer(&mems, &ents, None, None))
        .unwrap_or(0)
}

pub(crate) fn restore_from_snapshot_with_signing(
    vault: &SharedVault,
    ctx: &SyncContext,
    signing: &ed25519_dalek::SigningKey,
    pacer: &mut BandwidthPacer,
) -> Result<Value, EngineError> {
    let memory_key = vault.memory_key().map_err(to_engine_error)?;
    let mut after_seq = 0_i64;
    let mut bound_seq: Option<i64> = None;
    let mut total_objects = 0usize;
    let mut page_num = 0usize;

    loop {
        let query = match bound_seq {
            Some(seq) => format!("/v1/msync/snapshot?limit={SNAPSHOT_PAGE_LIMIT}&after_seq={after_seq}&at_seq={seq}"),
            None => format!("/v1/msync/snapshot?limit={SNAPSHOT_PAGE_LIMIT}&after_seq={after_seq}"),
        };
        let (page, page_bytes) = request_json_measured(
            &ctx.http,
            reqwest::Method::GET,
            &http_url(&ctx.server, &query),
            &ctx.session_token,
            None,
            Some(signing),
        )?;
        let snapshot_seq = page["server_seq"].as_i64().unwrap_or(0);
        bound_seq = Some(snapshot_seq);
        let objects = page["objects"]
            .as_array()
            .ok_or_else(|| EngineError::new("SYNC_MALFORMED", "snapshot page missing objects"))?;

        let (mem_rows, ent_rows) = seal_remote_objects(ctx, &memory_key, objects)?;
        let page_count = mem_rows.len() + ent_rows.len();
        total_objects += page_count;

        let has_more = page["has_more"].as_bool().unwrap_or(false);
        let commit_seq = if has_more { -1 } else { snapshot_seq };
        vault
            .with_store_background(|store| store.apply_snapshot_objects(&ctx.account_id, commit_seq, &mem_rows, &ent_rows))
            .map_err(to_engine_error)?;
        let mirrored = mirror_active_remote_objects_to_local(vault, objects);
        page_num += 1;
        if mirrored > 0 && (page_num == 1 || page_num % 5 == 0) {
            crate::desktop_hub::global_hub().send_event(&json!({
                "event": "sync.completed",
                "pulled": mirrored,
                "pushed": 0,
                "reconciled": false,
                "progressive": true,
            }));
        }

        if !has_more {
            if snapshot_seq > 0 {
                crate::sync::ack_cursor(ctx, snapshot_seq, signing)?;
                vault
                    .with_store_background(|store| store.cursor_set("last_acked_sent", snapshot_seq))
                    .map_err(to_engine_error)?;
            }
            break;
        }
        let next_after = page["next_after_seq"].as_i64().unwrap_or(after_seq);
        if next_after <= after_seq {
            return Err(EngineError::new("SYNC_NO_PROGRESS", "Snapshot pagination made no progress"));
        }
        after_seq = next_after;
        pacer.pace_if_needed(page_bytes, true);
    }

    if total_objects > 0 {
        let _ = vault.consolidate_all_into_local();
    }
    Ok(json!({
        "restored": true,
        "server_seq": bound_seq.unwrap_or(0),
        "objects": total_objects,
    }))
}
}
#[cfg(feature = "commercial-sync")]
pub use cloud_ops::restore_from_snapshot;
#[cfg(feature = "commercial-sync")]
pub(crate) use cloud_ops::{
    mirror_active_remote_objects_to_local, restore_from_snapshot_with_signing,
};
#[cfg(feature = "commercial-sync")]
use cloud_ops::{SealedMemoryRow, seal_remote_objects};

/// List local open conflicts with their decrypted payloads.
pub fn list_local_conflicts_decrypted(vault: &SharedVault) -> Result<Vec<Value>, VaultError> {
    let event_key = vault.event_key()?;
    let rows = vault.with_store(|store| store.list_local_conflicts())?;
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let payload = open_payload(&event_key, &row.incoming_payload).unwrap_or_else(|_| json!({}));
        out.push(json!({
            "conflict_id": row.conflict_id,
            "entity_type": row.entity_type,
            "entity_id": row.entity_id,
            "base_revision": row.base_revision,
            "incoming_event_id": row.incoming_event_id,
            "incoming_payload": payload,
            "server_revision": row.server_revision,
            "state": row.state,
            "created_at": row.created_at,
        }));
    }
    Ok(out)
}

/// List open conflicts from the server (including `server_event_id` for 1-click merge).
#[cfg(feature = "commercial-sync")]
pub fn list_server_conflicts(
    vault: &SharedVault,
    ctx: &SyncContext,
) -> Result<Vec<Value>, EngineError> {
    let (_, signing, eff_ctx) = ensure_device_session(vault, ctx)?;
    let ctx = &eff_ctx;
    let resp = request_json(
        &ctx.http,
        reqwest::Method::GET,
        &http_url(&ctx.server, "/v1/msync/conflicts"),
        &ctx.session_token,
        None,
        Some(&signing),
    )?;
    Ok(resp
        .get("conflicts")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default())
}

fn extract_payload_body(payload: &Value) -> String {
    payload
        .get("record")
        .and_then(|r| r.get("body"))
        .or_else(|| payload.get("body"))
        .or_else(|| payload.get("content"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned()
}

/// List local open conflicts enriched with server `server_event_id`, current
/// local record body, and any open server conflicts from other devices.
#[cfg(feature = "commercial-sync")]
pub fn list_enriched_conflicts(
    vault: &SharedVault,
    ctx: Option<&SyncContext>,
) -> Result<Vec<Value>, VaultError> {
    let mut items = list_local_conflicts_decrypted(vault)?;
    let server_list = ctx
        .and_then(|c| list_server_conflicts(vault, c).ok())
        .unwrap_or_default();

    let mut server_by_id: std::collections::HashMap<String, Value> =
        std::collections::HashMap::new();
    for item in server_list {
        if let Some(cid) = item.get("conflict_id").and_then(Value::as_str) {
            server_by_id.insert(cid.to_owned(), item);
        }
    }

    let mut seen_ids = std::collections::HashSet::new();
    for entry in &mut items {
        let cid = entry["conflict_id"].as_str().unwrap_or("").to_owned();
        seen_ids.insert(cid.clone());
        let eid = entry["entity_id"].as_str().unwrap_or("").to_owned();
        let etype = entry["entity_type"].as_str().unwrap_or("").to_owned();
        let incoming_body = extract_payload_body(&entry["incoming_payload"]);
        let server_event_id = server_by_id
            .get(&cid)
            .and_then(|s| s.get("server_event_id"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let current_body = if etype == "memory" {
            ctx.and_then(|c| local_memory_get(vault, &c.account_id, &eid).ok().flatten())
                .and_then(|rec| rec.get("body").and_then(Value::as_str).map(str::to_owned))
                .unwrap_or_default()
        } else {
            String::new()
        };
        if let Some(obj) = entry.as_object_mut() {
            obj.insert("server_event_id".to_owned(), json!(server_event_id));
            obj.insert("incoming_body".to_owned(), json!(incoming_body));
            obj.insert("current_body".to_owned(), json!(current_body));
        }
    }

    for (cid, s) in server_by_id {
        if seen_ids.contains(&cid) {
            continue;
        }
        let eid = s.get("entity_id").and_then(Value::as_str).unwrap_or("");
        let etype = s.get("entity_type").and_then(Value::as_str).unwrap_or("memory");
        let incoming_payload = s.get("incoming_payload").cloned().unwrap_or_else(|| json!({}));
        let incoming_body = extract_payload_body(&incoming_payload);
        let current_body = if etype == "memory" {
            ctx.and_then(|c| local_memory_get(vault, &c.account_id, eid).ok().flatten())
                .and_then(|rec| rec.get("body").and_then(Value::as_str).map(str::to_owned))
                .unwrap_or_default()
        } else {
            String::new()
        };
        items.push(json!({
            "conflict_id": cid,
            "entity_type": etype,
            "entity_id": eid,
            "base_revision": s.get("base_revision").and_then(Value::as_i64).unwrap_or(0),
            "server_revision": s.get("server_revision").and_then(Value::as_i64).unwrap_or(0),
            "server_event_id": s.get("server_event_id").and_then(Value::as_str).unwrap_or(""),
            "incoming_event_id": s.get("incoming_event_id").and_then(Value::as_str).unwrap_or(""),
            "incoming_payload": incoming_payload,
            "incoming_body": incoming_body,
            "current_body": current_body,
            "state": s.get("state").and_then(Value::as_str).unwrap_or("open"),
            "created_at": s.get("created_at").and_then(Value::as_i64).unwrap_or(0),
        }));
    }

    Ok(items)
}

/// Resolve an open conflict via semantic merge: commits a `merge` event with
/// `parent_event_ids: [server_event_id, incoming_event_id]`, syncs it to the
/// server, calls `POST /v1/msync/conflicts/resolve`, and marks the local
/// conflict resolved.
#[allow(clippy::too_many_arguments)]
#[cfg(feature = "commercial-sync")]
pub fn resolve_conflict_with_merge(
    vault: &SharedVault,
    ctx: &SyncContext,
    conflict_id: &str,
    entity_id: &str,
    merged_record: &Value,
    server_event_id: &str,
    incoming_event_id: &str,
) -> Result<Value, EngineError> {
    let (_, signing, eff_ctx) = ensure_device_session(vault, ctx)?;
    let ctx = &eff_ctx;

    let body_text = merged_record
        .get("body")
        .or_else(|| merged_record.get("content"))
        .and_then(Value::as_str);
    let source_agent = merged_record.get("source_agent").and_then(Value::as_str);
    let merge_payload = json!({
        "account_id": ctx.account_id,
        "device_id": ctx.device_id,
        "schema_version": crate::sync::SCHEMA_VERSION,
        "format": "mipo.memory.merge.v1",
        "parent_event_ids": [server_event_id, incoming_event_id],
        "record": merged_record,
        "content": body_text,
        "source_agent": source_agent,
    });
    let queued = crate::sync::local_memory_write(
        vault,
        &ctx.server,
        &ctx.account_id,
        "merge",
        entity_id,
        body_text,
        Some(merged_record),
        source_agent,
        &merge_payload,
    )
    .map_err(to_engine_error)?;
    let merge_event_id = queued["event_id"]
        .as_str()
        .ok_or_else(|| EngineError::new("SYNC_INTERNAL", "merge event missing event_id"))?
        .to_owned();

    // Push the merge event to the server (and pull latest state).
    let _ = sync_once_with_context(vault, ctx)?;

    // Officially mark the server conflict resolved bound to our committed merge event.
    let resolved = request_json(
        &ctx.http,
        reqwest::Method::POST,
        &http_url(&ctx.server, "/v1/msync/conflicts/resolve"),
        &ctx.session_token,
        Some(&json!({
            "conflict_id": conflict_id,
            "resolution_event_id": merge_event_id,
        })),
        Some(&signing),
    )?;
    vault
        .with_store(|store| store.mark_local_conflict_resolved(conflict_id))
        .map_err(to_engine_error)?;
    Ok(json!({
        "resolved": true,
        "conflict_id": conflict_id,
        "resolution_event_id": merge_event_id,
        "server": resolved,
    }))
}

#[cfg(feature = "commercial-sync")]
pub fn set_policy(
    vault: &SharedVault,
    ctx_opt: Option<&SyncContext>,
    category: &str,
    mode: &str,
) -> Result<Value, EngineError> {
    vault
        .with_store(|store| store.policy_set(category, mode))
        .map_err(to_engine_error)?;
    if let Some(ctx) = ctx_opt {
        let (_, signing, eff_ctx) = ensure_device_session(vault, ctx)?;
        let ctx = &eff_ctx;
        let _ = request_json(
            &ctx.http,
            reqwest::Method::PUT,
            &http_url(&ctx.server, "/v1/msync/policies"),
            &ctx.session_token,
            Some(&json!({"category": category, "mode": mode})),
            Some(&signing),
        )?;
    }
    Ok(json!({"category": category, "mode": mode}))
}

#[cfg(feature = "commercial-sync")]
pub fn list_devices(ctx: &SyncContext) -> Result<Value, EngineError> {
    request_json(
        &ctx.http,
        reqwest::Method::GET,
        &http_url(&ctx.server, "/v1/devices"),
        &ctx.session_token,
        None,
        None,
    )
}

#[cfg(feature = "commercial-sync")]
pub fn revoke_device(ctx: &SyncContext, device_row_id: i64) -> Result<Value, EngineError> {
    request_json(
        &ctx.http,
        reqwest::Method::POST,
        &http_url(&ctx.server, &format!("/v1/devices/{device_row_id}/revoke")),
        &ctx.session_token,
        Some(&json!({})),
        None,
    )
}

#[cfg(feature = "commercial-sync")]
pub fn device_history(ctx: &SyncContext, device_row_id: i64) -> Result<Value, EngineError> {
    request_json(
        &ctx.http,
        reqwest::Method::GET,
        &http_url(&ctx.server, &format!("/v1/devices/{device_row_id}/history")),
        &ctx.session_token,
        None,
        None,
    )
}

fn canonical_record_short_hash(
    id: &str,
    kind: &str,
    project: &str,
    title: &str,
    summary: &str,
    body: &str,
) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(b"mipo-memory-record-v1\0");
    for field in [id, kind, project, title, summary, body] {
        hasher.update((field.len() as u64).to_be_bytes());
        hasher.update(field.as_bytes());
    }
    let digest = hasher.finalize();
    crate::vault::keys::encode_hex(&digest[..8])
}

/// Compute both the canonical overall SHA-256 parity digest and per-record
/// 16-hex short hashes over THIS account's own cloud mirror records in `vault`
/// (NEVER mixing machine-universal `vault-local.db` or other accounts' data!),
/// using the exact same length-prefixed field layout as the server's `GET /v1/msync/parity`.
pub fn compute_local_parity_hashes(
    vault: &SharedVault,
    account_id: &str,
) -> Result<(usize, String, std::collections::BTreeMap<String, String>), VaultError> {
    use sha2::{Digest, Sha256};
    let mut records = (*decrypt_memory_rows(vault, account_id, false, None)?).clone();
    records.sort_by(|a, b| {
        let aid = a.get("id").and_then(Value::as_str).unwrap_or("").trim();
        let bid = b.get("id").and_then(Value::as_str).unwrap_or("").trim();
        aid.cmp(bid)
    });
    let mut hasher = Sha256::new();
    hasher.update(b"mipo-memory-parity-v1\0");
    let mut hashes = std::collections::BTreeMap::new();
    for rec in &records {
        let id = rec.get("id").and_then(Value::as_str).unwrap_or("").trim();
        if id.is_empty() {
            continue;
        }
        let kind = rec.get("kind").and_then(Value::as_str).unwrap_or("fact").trim();
        let project = rec
            .get("project")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let title = rec.get("title").and_then(Value::as_str).unwrap_or("").trim();
        let summary = rec.get("summary").and_then(Value::as_str).unwrap_or("").trim();
        let body = rec
            .get("body")
            .or_else(|| rec.get("content"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        for field in [id, kind, project.as_str(), title, summary, body] {
            hasher.update((field.len() as u64).to_be_bytes());
            hasher.update(field.as_bytes());
        }
        let short = canonical_record_short_hash(id, kind, project.as_str(), title, summary, body);
        hashes.insert(id.to_owned(), short);
    }
    let fingerprint = crate::vault::keys::encode_hex(&hasher.finalize());
    Ok((hashes.len(), fingerprint, hashes))
}

pub fn compute_local_parity(
    vault: &SharedVault,
    account_id: &str,
) -> Result<(usize, String, Vec<String>), VaultError> {
    let (count, fp, hashes) = compute_local_parity_hashes(vault, account_id)?;
    Ok((count, fp, hashes.into_keys().collect()))
}

/// Low-bandwidth 2-phase delta parity reconciliation:
/// 1. Fetches compact `{id -> 16-hex-hash}` map via `GET /v1/msync/parity?detail=hashes`.
/// 2. Diffs locally: prunes deleted records in SQLCipher (0 download bytes) and
///    downloads ONLY missing/changed IDs in small paced batches (`DELTA_BATCH_SIZE = 15`)
///    via `POST /v1/msync/records/batch`.
#[cfg(feature = "commercial-sync")]
pub(crate) fn reconcile_parity_delta_with_signing(
    vault: &SharedVault,
    ctx: &SyncContext,
    signing: &ed25519_dalek::SigningKey,
    pacer: &mut BandwidthPacer,
) -> Result<(usize, usize, i64), EngineError> {
    let (detail, detail_bytes) = request_json_measured(
        &ctx.http,
        reqwest::Method::GET,
        &http_url(&ctx.server, "/v1/msync/parity?detail=hashes"),
        &ctx.session_token,
        None,
        Some(signing),
    )?;
    let remote_seq = detail["server_seq"].as_i64().unwrap_or(0);
    let remote_hashes = detail["hashes"]
        .as_object()
        .ok_or_else(|| EngineError::new("SYNC_MALFORMED", "parity detail missing hashes map"))?;

    let (_, _, local_hashes) =
        compute_local_parity_hashes(vault, &ctx.account_id).map_err(to_engine_error)?;

    let mut to_fetch: Vec<String> = Vec::new();
    for (id, val) in remote_hashes {
        let remote_short = val.as_str().unwrap_or("");
        if local_hashes.get(id).map(String::as_str) != Some(remote_short) {
            to_fetch.push(id.clone());
        }
    }
    to_fetch.sort();

    let mut to_prune: Vec<String> = Vec::new();
    for id in local_hashes.keys() {
        if !remote_hashes.contains_key(id) {
            to_prune.push(id.clone());
        }
    }

    // 1. Locally tombstone stale active records that were deleted remotely (0 extra bytes).
    let pruned = to_prune.len();
    if !to_prune.is_empty() {
        let mut prune_rows: Vec<SealedMemoryRow> = Vec::with_capacity(to_prune.len());
        for id in &to_prune {
            let rev = vault
                .with_store_background(|store| store.memory_revision(&ctx.account_id, id))
                .ok()
                .flatten()
                .map(|(r, _)| r)
                .unwrap_or(1)
                .max(1);
            prune_rows.push((id.clone(), rev.saturating_add(1), true, None, None, None, None));
        }
        let commit_seq = if to_fetch.is_empty() { remote_seq } else { -1 };
        vault
            .with_store_background(|store| store.apply_snapshot_objects(&ctx.account_id, commit_seq, &prune_rows, &[]))
            .map_err(to_engine_error)?;
    }

    // 2. Download ONLY the missing/modified records in small paced batches (<= 15 IDs each).
    let memory_key = vault.memory_key().map_err(to_engine_error)?;
    let mut fetched = 0usize;
    let total_chunks = to_fetch.len().div_ceil(DELTA_BATCH_SIZE);
    if total_chunks > 0 {
        pacer.pace_if_needed(detail_bytes, true);
    }
    let mut final_seq = remote_seq;
    for (idx, chunk) in to_fetch.chunks(DELTA_BATCH_SIZE).enumerate() {
        let (batch, batch_bytes) = request_json_measured(
            &ctx.http,
            reqwest::Method::POST,
            &http_url(&ctx.server, "/v1/msync/records/batch"),
            &ctx.session_token,
            Some(&json!({"ids": chunk})),
            Some(signing),
        )?;
        let batch_seq = batch["server_seq"].as_i64().unwrap_or(final_seq);
        final_seq = final_seq.max(batch_seq);
        let objects = batch["objects"]
            .as_array()
            .ok_or_else(|| EngineError::new("SYNC_MALFORMED", "records batch missing objects"))?;
        let (mem_rows, ent_rows) = seal_remote_objects(ctx, &memory_key, objects)?;
        fetched += mem_rows.len();
        let is_last = idx + 1 >= total_chunks;
        let commit_seq = if is_last { final_seq } else { -1 };
        vault
            .with_store_background(|store| store.apply_snapshot_objects(&ctx.account_id, commit_seq, &mem_rows, &ent_rows))
            .map_err(to_engine_error)?;
        let mirrored = mirror_active_remote_objects_to_local(vault, objects);
        if mirrored > 0 && (idx == 0 || (idx + 1) % 5 == 0) {
            crate::desktop_hub::global_hub().send_event(&json!({
                "event": "sync.completed",
                "pulled": mirrored,
                "pushed": 0,
                "reconciled": true,
                "progressive": true,
            }));
        }
        if !is_last {
            pacer.pace_if_needed(batch_bytes, true);
        }
    }

    if final_seq > 0 {
        let ack_sent = vault
            .with_store_background(|store| store.cursor_get("last_acked_sent"))
            .unwrap_or(0);
        if final_seq > ack_sent {
            let _ = crate::sync::ack_cursor(ctx, final_seq, signing);
            let _ = vault.with_store_background(|store| store.cursor_set("last_acked_sent", final_seq));
        }
    }
    Ok((fetched, pruned, final_seq))
}

/// Verify that local encrypted SQLCipher memory matches the online server
/// byte-for-byte via SHA-256 parity digest; when `outbox.pending == 0` and
/// drift is detected, automatically runs low-bandwidth 2-phase delta repair
/// (fetching ONLY differing records) and re-verifies parity.
#[cfg(feature = "commercial-sync")]
pub fn check_and_reconcile_parity(
    vault: &SharedVault,
    ctx: &SyncContext,
) -> Result<Value, EngineError> {
    let (_, signing, eff_ctx) = ensure_device_session(vault, ctx)?;
    let ctx = &eff_ctx;
    let mut pacer = BandwidthPacer::new();
    verify_and_reconcile_parity_with_signing(vault, ctx, &signing, None, &mut pacer)
}

#[cfg(feature = "commercial-sync")]
pub(crate) fn verify_and_reconcile_parity_with_signing(
    vault: &SharedVault,
    ctx: &SyncContext,
    signing: &ed25519_dalek::SigningKey,
    prefetched_remote: Option<Value>,
    pacer: &mut BandwidthPacer,
) -> Result<Value, EngineError> {
    let remote = match prefetched_remote {
        Some(val) => val,
        None => {
            let (val, bytes) = request_json_measured(
                &ctx.http,
                reqwest::Method::GET,
                &http_url(&ctx.server, "/v1/msync/parity"),
                &ctx.session_token,
                None,
                Some(signing),
            )?;
            pacer.pace_if_needed(bytes, false);
            val
        }
    };
    let remote_count = remote["count"].as_u64().unwrap_or(0) as usize;
    let remote_fp = remote["fingerprint"].as_str().unwrap_or("").to_owned();
    let mut remote_seq = remote["server_seq"].as_i64().unwrap_or(0);

    let (mut local_count, mut local_fp, _) =
        compute_local_parity(vault, &ctx.account_id).map_err(to_engine_error)?;
    let outbox_pending = vault
        .with_store_background(|store| Ok(store.outbox_stats()?.0))
        .unwrap_or(0);

    let mut reconciled = false;
    let mut delta_fetched = 0usize;
    let mut delta_pruned = 0usize;
    if (local_count != remote_count || local_fp != remote_fp) && outbox_pending == 0 {
        let (fetched, pruned, seq) = reconcile_parity_delta_with_signing(vault, ctx, signing, pacer)?;
        delta_fetched = fetched;
        delta_pruned = pruned;
        remote_seq = remote_seq.max(seq);
        reconciled = true;
        let updated = compute_local_parity(vault, &ctx.account_id).map_err(to_engine_error)?;
        local_count = updated.0;
        local_fp = updated.1;
    }

    let in_sync = local_count == remote_count && local_fp == remote_fp && outbox_pending == 0;
    let report = json!({
        "inSync": in_sync,
        "reconciled": reconciled,
        "fastPath": false,
        "deltaFetched": delta_fetched,
        "deltaPruned": delta_pruned,
        "localCount": local_count,
        "remoteCount": remote_count,
        "localFingerprint": local_fp,
        "remoteFingerprint": remote_fp,
        "serverSeq": remote_seq,
        "outboxPending": outbox_pending,
        "checkedAt": crate::vault::store::now_ms(),
    });
    let _ = vault.with_store_background(|store| store.meta_set("sync.parity", &report.to_string()));
    Ok(report)
}

#[cfg(test)]
mod cache_tests {
    use super::*;
    use crate::vault::Vault;
    use crate::vault::crypto::SymmetricKey;
    use crate::vault::keys::KeySource;

    #[test]
    fn memory_arc_and_entities_fingerprint_caches_invalidate_on_write_and_delete() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let master = SymmetricKey::random().expect("random key");
        let vault: SharedVault = Arc::new(Vault::new(
            tmp.path().join("vault.db"),
            KeySource::Ephemeral { key: master },
        ));
        vault.unlock().expect("unlock vault");

        write_local_universal_memory(
            &vault,
            "rec-cache-1",
            false,
            Some("antigravity"),
            Some("first body"),
            Some(&json!({"title": "First", "kind": "experience"})),
        )
        .expect("write rec-cache-1");

        let arc_first = local_memory_list_arc(&vault, "acct-1", false).expect("list first");
        let arc_second = local_memory_list_arc(&vault, "acct-1", false).expect("list second");
        assert!(Arc::ptr_eq(&arc_first, &arc_second), "unchanged vault must hit Arc cache");
        assert_eq!(arc_first.len(), 1);

        write_local_universal_memory(
            &vault,
            "rec-cache-2",
            false,
            Some("claude"),
            Some("second body"),
            Some(&json!({"title": "Second", "kind": "experience"})),
        )
        .expect("write rec-cache-2");
        let arc_after_write = local_memory_list_arc(&vault, "acct-1", false).expect("list after write");
        assert!(!Arc::ptr_eq(&arc_first, &arc_after_write));
        assert_eq!(arc_after_write.len(), 2);

        write_local_universal_memory(&vault, "rec-cache-1", true, Some("antigravity"), None, None)
            .expect("delete rec-cache-1");
        let arc_after_delete = local_memory_list_arc(&vault, "acct-1", false).expect("list after delete");
        assert_eq!(arc_after_delete.len(), 1);
        assert_eq!(arc_after_delete[0]["id"], "rec-cache-2");

        let key = vault.memory_key().expect("memory key");
        let sealed = seal_random(&key, br#"{"name":"task-a"}"#, b"aad-a").expect("seal");
        let fp0 = vault
            .with_store(|s| s.entities_fingerprint("local", "task", false))
            .expect("fp0");
        assert_eq!(fp0.0, 0);
        vault
            .with_store(|s| s.upsert_local_entity("local", "task", "task-a", false, Some(&sealed), Some("aad-a")))
            .expect("upsert entity");
        let fp1 = vault
            .with_store(|s| s.entities_fingerprint("local", "task", false))
            .expect("fp1");
        assert_eq!(fp1.0, 1);
        assert_ne!(fp0, fp1);
        vault
            .with_store(|s| s.upsert_local_entity("local", "task", "task-a", true, Some(&sealed), Some("aad-a")))
            .expect("delete entity");
        let fp2 = vault
            .with_store(|s| s.entities_fingerprint("local", "task", false))
            .expect("fp2");
        assert_eq!(fp2.0, 0);
    }
}
