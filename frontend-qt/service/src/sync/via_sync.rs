//! Via-style Explicit Sync Engine (Manual-First + Automatic Detection + Optional Auto-Sync).
//!
//! Design principles:
//! 1. Local-first machine-universal workspace (`vault-local.db`) is ALWAYS authoritative and
//!    NEVER cleared, hidden, or silently overwritten when signing in, switching accounts, or
//!    signing out.
//! 2. Account login / WebDAV are pure sync channels. By default (`autoSync = false`), signing in
//!    or switching accounts NEVER modifies local or remote data; instead, lightweight read-only
//!    auto-detection (`autoDetect = true`) inspects remote state and surfaces diffs to the UI.
//! 3. Three explicit, predictable user actions work identically across Official Cloud, WebDAV,
//!    and Local File Export/Import:
//!    - Bidirectional Merge Sync (`merge`): lossless two-way merge by `updated_at` (newer wins).
//!    - Backup to Remote (`backup`): push checked local modules (`merge` or `overwrite` remote).
//!    - Restore from Remote (`restore`): pull checked remote modules (`merge` or `overwrite` local).
//! 4. Four independently checkable sync modules: `memory`, `tasks`, `skills`, `agents`.

use crate::api::MemoryClient;
use crate::sync::{
    EngineError, SyncContext, ensure_device_session, files,
    http_url, request_json_measured, to_engine_error,
};
use crate::vault::crypto::{open_sealed, seal_random};
use crate::vault::keys::encode_hex;
use crate::vault::store::now_ms;
use crate::vault::SharedVault;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const VIA_CLOUD_BUNDLE_FILE_ID: &str = "mipo-via-sync-bundle-v1";
pub const VIA_CLOUD_BUNDLE_FILE_NAME: &str = "mipo-sync-bundle-v1.zip";
const VIA_CONFIG_META_KEY: &str = "via.sync.config";
const BUNDLE_FORMAT: &str = "mipo.sync.bundle.v1";
const BUNDLE_ENTRY_NAME: &str = "bundle.json";
const DEFAULT_WEBDAV_REMOTE_FILE: &str = "mipo-sync-bundle-v1.zip";
const MAX_BUNDLE_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ViaSyncItems {
    #[serde(default = "default_true")]
    pub memory: bool,
    #[serde(default = "default_true")]
    pub tasks: bool,
    #[serde(default = "default_true")]
    pub skills: bool,
    #[serde(default = "default_true")]
    pub agents: bool,
}

fn default_true() -> bool {
    true
}

impl Default for ViaSyncItems {
    fn default() -> Self {
        Self {
            memory: true,
            tasks: true,
            skills: true,
            agents: true,
        }
    }
}

impl ViaSyncItems {
    pub fn any_enabled(&self) -> bool {
        self.memory || self.tasks || self.skills || self.agents
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ViaWebDavConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
    #[serde(default = "default_webdav_file")]
    pub remote_file: String,
}

fn default_webdav_file() -> String {
    DEFAULT_WEBDAV_REMOTE_FILE.to_owned()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViaSyncConfig {
    /// Default false: pure Via manual-first sync (login/switch NEVER silently mutates data).
    #[serde(default)]
    pub auto_sync: bool,
    /// Default true: lightweight read-only detection of remote/local diffs.
    #[serde(default = "default_true")]
    pub auto_detect: bool,
    /// Active sync channel: `"cloud"` or `"webdav"`.
    #[serde(default = "default_channel")]
    pub active_channel: String,
    #[serde(default)]
    pub items: ViaSyncItems,
    #[serde(default)]
    pub webdav: ViaWebDavConfig,
    /// Bound cloud account scope (`<scope>:<uid>`) when user enables `autoSync` on `"cloud"`,
    /// preventing accidental auto-push into another account after switching accounts.
    #[serde(default)]
    pub bound_cloud_account: String,
}

fn default_channel() -> String {
    "cloud".to_owned()
}

impl Default for ViaSyncConfig {
    fn default() -> Self {
        Self {
            auto_sync: false,
            auto_detect: true,
            active_channel: default_channel(),
            items: ViaSyncItems::default(),
            webdav: ViaWebDavConfig::default(),
            bound_cloud_account: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct ChannelSyncState {
    #[serde(default)]
    last_synced_at: i64,
    #[serde(default)]
    local_digest: String,
    #[serde(default)]
    remote_key: String,
    #[serde(default)]
    last_action: String,
    #[serde(default)]
    last_summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BundleItems {
    #[serde(default)]
    pub memory: Vec<Value>,
    #[serde(default)]
    pub tasks: Vec<Value>,
    #[serde(default)]
    pub skills: Vec<Value>,
    #[serde(default)]
    pub agents: Vec<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MipoSyncBundle {
    pub format: String,
    pub version: u32,
    pub exported_at: i64,
    #[serde(default)]
    pub device_id: String,
    #[serde(default)]
    pub device_name: String,
    #[serde(default)]
    pub items: BundleItems,
}

impl Default for MipoSyncBundle {
    fn default() -> Self {
        Self {
            format: BUNDLE_FORMAT.to_owned(),
            version: 1,
            exported_at: now_ms(),
            device_id: crate::store::device_id(),
            device_name: crate::store::device_name(),
            items: BundleItems::default(),
        }
    }
}

// ----------------------------------------------------------------- helpers --

fn local_vault_handle(vault: &SharedVault) -> SharedVault {
    let target = vault
        .ensure_local_universal_vault()
        .unwrap_or_else(|| vault.clone());
    let _ = target.unlock();
    target
}

fn current_cloud_account_key(client: &Arc<Mutex<MemoryClient>>) -> Option<String> {
    let guard = client.lock().ok()?;
    let uid = guard.active_account_id()?;
    let scope = crate::server_config::current_scope_id();
    Some(format!("{scope}:{uid}"))
}

fn normalize_channel(raw: &str) -> String {
    if raw.trim().eq_ignore_ascii_case("webdav") {
        "webdav".to_owned()
    } else {
        "cloud".to_owned()
    }
}

fn normalize_remote_file(raw: &str) -> String {
    let cleaned = raw
        .trim()
        .trim_start_matches('/')
        .replace('\\', "/")
        .replace("..", "");
    if cleaned.is_empty() {
        DEFAULT_WEBDAV_REMOTE_FILE.to_owned()
    } else {
        cleaned
    }
}

fn webdav_state_key(url: &str, remote_file: &str) -> String {
    let mut h = Sha256::new();
    h.update(url.trim().trim_end_matches('/').as_bytes());
    h.update(b"/");
    h.update(normalize_remote_file(remote_file).as_bytes());
    let hex = encode_hex(&h.finalize());
    format!("via.sync.state.webdav.{}", &hex[..16])
}

fn cloud_state_key(account_key: &str) -> String {
    format!("via.sync.state.cloud.{account_key}")
}

fn load_channel_state(vault: &SharedVault, key: &str) -> ChannelSyncState {
    let local = local_vault_handle(vault);
    local
        .with_store_background(|s| s.meta_get(key))
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str::<ChannelSyncState>(&raw).ok())
        .unwrap_or_default()
}

fn save_channel_state(vault: &SharedVault, key: &str, state: &ChannelSyncState) {
    let local = local_vault_handle(vault);
    if let Ok(raw) = serde_json::to_string(state) {
        let _ = local.with_store_background(|s| s.meta_set(key, &raw));
    }
}

pub fn load_config(vault: &SharedVault) -> ViaSyncConfig {
    let local = local_vault_handle(vault);
    let mut cfg = local
        .with_store_background(|s| s.meta_get(VIA_CONFIG_META_KEY))
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str::<ViaSyncConfig>(&raw).ok())
        .unwrap_or_default();
    cfg.active_channel = normalize_channel(&cfg.active_channel);
    cfg.webdav.remote_file = normalize_remote_file(&cfg.webdav.remote_file);
    cfg
}

pub fn save_config(vault: &SharedVault, cfg: &ViaSyncConfig) -> Result<(), EngineError> {
    let local = local_vault_handle(vault);
    let raw = serde_json::to_string(cfg)
        .map_err(|e| EngineError::new("ENCODE_ERROR", e.to_string()))?;
    local
        .with_store_background(|s| s.meta_set(VIA_CONFIG_META_KEY, &raw))
        .map_err(to_engine_error)
}

fn public_config_json(cfg: &ViaSyncConfig) -> Value {
    json!({
        "autoSync": cfg.auto_sync,
        "autoDetect": cfg.auto_detect,
        "activeChannel": cfg.active_channel,
        "boundCloudAccount": cfg.bound_cloud_account,
        "items": {
            "memory": cfg.items.memory,
            "tasks": cfg.items.tasks,
            "skills": cfg.items.skills,
            "agents": cfg.items.agents,
        },
        "webdav": {
            "enabled": cfg.webdav.enabled,
            "url": cfg.webdav.url,
            "username": cfg.webdav.username,
            "hasPassword": !cfg.webdav.password.is_empty(),
            "remoteFile": cfg.webdav.remote_file,
        }
    })
}

pub fn get_config_snapshot(
    vault: &SharedVault,
    client: &Arc<Mutex<MemoryClient>>,
) -> Value {
    let cfg = load_config(vault);
    let (counts, digest) = local_counts_and_digest(vault, &ViaSyncItems::default())
        .unwrap_or_else(|_| (json!({"memory":0,"tasks":0,"skills":0,"agents":0}), String::new()));
    let acct_key = current_cloud_account_key(client);
    let cloud_state = acct_key
        .as_deref()
        .map(|k| load_channel_state(vault, &cloud_state_key(k)))
        .unwrap_or_default();
    let webdav_state = if !cfg.webdav.url.trim().is_empty() {
        load_channel_state(vault, &webdav_state_key(&cfg.webdav.url, &cfg.webdav.remote_file))
    } else {
        ChannelSyncState::default()
    };
    let account_switched_guard = cfg.auto_sync
        && cfg.active_channel == "cloud"
        && !cfg.bound_cloud_account.is_empty()
        && acct_key
            .as_deref()
            .is_some_and(|cur| cur != cfg.bound_cloud_account.as_str());
    json!({
        "config": public_config_json(&cfg),
        "localCounts": counts,
        "localDigest": digest,
        "currentCloudAccount": acct_key.unwrap_or_default(),
        "accountSwitchedGuard": account_switched_guard,
        "cloudState": cloud_state,
        "webdavState": webdav_state,
    })
}

pub fn update_config_from_params(
    vault: &SharedVault,
    client: &Arc<Mutex<MemoryClient>>,
    params: &Value,
) -> Result<Value, EngineError> {
    let mut cfg = load_config(vault);
    if let Some(v) = params.get("autoSync").and_then(Value::as_bool) {
        cfg.auto_sync = v;
        if v && cfg.active_channel == "cloud" {
            if let Some(acct) = current_cloud_account_key(client) {
                cfg.bound_cloud_account = acct;
            }
        }
    }
    if let Some(v) = params.get("autoDetect").and_then(Value::as_bool) {
        cfg.auto_detect = v;
    }
    if let Some(ch) = params.get("activeChannel").and_then(Value::as_str) {
        cfg.active_channel = normalize_channel(ch);
        if cfg.auto_sync && cfg.active_channel == "cloud" {
            if let Some(acct) = current_cloud_account_key(client) {
                cfg.bound_cloud_account = acct;
            }
        }
    }
    if let Some(items) = params.get("items").and_then(Value::as_object) {
        if let Some(b) = items.get("memory").and_then(Value::as_bool) {
            cfg.items.memory = b;
        }
        if let Some(b) = items.get("tasks").and_then(Value::as_bool) {
            cfg.items.tasks = b;
        }
        if let Some(b) = items.get("skills").and_then(Value::as_bool) {
            cfg.items.skills = b;
        }
        if let Some(b) = items.get("agents").and_then(Value::as_bool) {
            cfg.items.agents = b;
        }
    }
    if let Some(wd) = params.get("webdav").and_then(Value::as_object) {
        if let Some(b) = wd.get("enabled").and_then(Value::as_bool) {
            cfg.webdav.enabled = b;
        }
        if let Some(u) = wd.get("url").and_then(Value::as_str) {
            let trimmed = u.trim().to_owned();
            if !trimmed.is_empty()
                && !trimmed.starts_with("https://")
                && !trimmed.starts_with("http://")
            {
                return Err(EngineError::new(
                    "WEBDAV_URL_INVALID",
                    "WebDAV 地址必须以 https:// 或 http:// 开头",
                ));
            }
            cfg.webdav.url = trimmed;
        }
        if let Some(u) = wd.get("username").and_then(Value::as_str) {
            cfg.webdav.username = u.trim().to_owned();
        }
        if wd.get("clearPassword").and_then(Value::as_bool) == Some(true) {
            cfg.webdav.password.clear();
        } else if let Some(p) = wd.get("password").and_then(Value::as_str)
            && !p.is_empty()
        {
            cfg.webdav.password = p.to_owned();
        }
        if let Some(f) = wd.get("remoteFile").and_then(Value::as_str) {
            cfg.webdav.remote_file = normalize_remote_file(f);
        }
    }
    if params.get("rebindCurrentAccount").and_then(Value::as_bool) == Some(true)
        && let Some(acct) = current_cloud_account_key(client)
    {
        cfg.bound_cloud_account = acct;
    }
    save_config(vault, &cfg)?;
    if cfg.auto_sync || cfg.auto_detect {
        crate::sync::notify_sync_engine();
    }
    Ok(get_config_snapshot(vault, client))
}

fn resolve_channel(cfg: &ViaSyncConfig, params: &Value) -> String {
    params
        .get("channel")
        .and_then(Value::as_str)
        .map(normalize_channel)
        .unwrap_or_else(|| cfg.active_channel.clone())
}

fn resolve_items(cfg: &ViaSyncConfig, params: &Value) -> ViaSyncItems {
    let mut items = cfg.items.clone();
    if let Some(obj) = params.get("items").and_then(Value::as_object) {
        if let Some(b) = obj.get("memory").and_then(Value::as_bool) {
            items.memory = b;
        }
        if let Some(b) = obj.get("tasks").and_then(Value::as_bool) {
            items.tasks = b;
        }
        if let Some(b) = obj.get("skills").and_then(Value::as_bool) {
            items.skills = b;
        }
        if let Some(b) = obj.get("agents").and_then(Value::as_bool) {
            items.agents = b;
        }
    }
    items
}

// --------------------------------------------------- local bundle read/apply --

fn read_local_memories_for_bundle(local: &SharedVault) -> Result<Vec<Value>, EngineError> {
    let key = local.memory_key().map_err(to_engine_error)?;
    let rows = local
        .with_store_background(|s| s.list_sealed_memory_records("local", true))
        .map_err(to_engine_error)?;
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let mut entry = if let (Some(blob), Some(aad)) = (&row.meta, row.meta_aad.as_deref()) {
            open_sealed(&key, blob, aad.as_bytes())
                .ok()
                .and_then(|p| serde_json::from_slice::<Value>(&p).ok())
                .unwrap_or_else(|| json!({}))
        } else {
            json!({})
        };
        if let (Some(blob), Some(aad)) = (&row.content, row.content_aad.as_deref())
            && let Ok(p) = open_sealed(&key, blob, aad.as_bytes())
        {
            let text = String::from_utf8_lossy(&p).into_owned();
            if entry.get("body").is_none() {
                entry["body"] = json!(text);
            }
            entry["content"] = json!(text);
        }
        entry["id"] = json!(row.record_id);
        entry["revision"] = json!(row.revision);
        entry["deleted"] = json!(row.deleted);
        entry["updated_at"] = json!(row.updated_at);
        if let Some(agent) = row.source_agent
            && entry.get("source_agent").is_none()
        {
            entry["source_agent"] = json!(agent);
        }
        out.push(entry);
    }
    Ok(out)
}

fn read_local_entities_for_bundle(
    local: &SharedVault,
    entity_type: &str,
) -> Result<Vec<Value>, EngineError> {
    let key = local.memory_key().map_err(to_engine_error)?;
    let rows = local
        .with_store_background(|s| s.list_sealed_entities("local", entity_type, true))
        .map_err(to_engine_error)?;
    let mut out = Vec::with_capacity(rows.len());
    for (id, deleted, sealed, aad, updated_at) in rows {
        let mut entry = match (sealed, aad) {
            (Some(blob), Some(aad_str)) => open_sealed(&key, &blob, aad_str.as_bytes())
                .ok()
                .and_then(|p| serde_json::from_slice::<Value>(&p).ok())
                .unwrap_or_else(|| json!({ "id": id })),
            _ => json!({ "id": id }),
        };
        if let Some(obj) = entry.as_object_mut() {
            obj.entry("id".to_owned()).or_insert_with(|| json!(id));
            if entity_type == "task" {
                obj.entry("task_id".to_owned()).or_insert_with(|| json!(id));
            }
            obj.insert("deleted".to_owned(), json!(deleted));
            let existing_ts = obj.get("updated_at").and_then(Value::as_i64).unwrap_or(0);
            obj.insert("updated_at".to_owned(), json!(existing_ts.max(updated_at)));
        }
        out.push(entry);
    }
    Ok(out)
}

fn item_id<'a>(val: &'a Value, entity_type: &str) -> Option<&'a str> {
    if entity_type == "task" {
        val.get("task_id")
            .or_else(|| val.get("id"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    } else {
        val.get("id")
            .or_else(|| val.get("slug"))
            .or_else(|| val.get("name"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }
}

fn is_item_deleted(val: &Value) -> bool {
    val.get("deleted").and_then(Value::as_bool) == Some(true)
        || val.get("deleted_at").and_then(Value::as_i64).is_some()
}

fn item_updated_at(val: &Value) -> i64 {
    val.get("updated_at")
        .or_else(|| val.get("created_at"))
        .and_then(Value::as_i64)
        .unwrap_or(0)
}

pub fn export_local_bundle(
    vault: &SharedVault,
    items: &ViaSyncItems,
) -> Result<MipoSyncBundle, EngineError> {
    let _ = vault.consolidate_all_into_local();
    let local = local_vault_handle(vault);
    Ok(MipoSyncBundle {
        format: BUNDLE_FORMAT.to_owned(),
        version: 1,
        exported_at: now_ms(),
        device_id: crate::store::device_id(),
        device_name: crate::store::device_name(),
        items: BundleItems {
            memory: if items.memory {
                read_local_memories_for_bundle(&local)?
            } else {
                Vec::new()
            },
            tasks: if items.tasks {
                read_local_entities_for_bundle(&local, "task")?
            } else {
                Vec::new()
            },
            skills: if items.skills {
                read_local_entities_for_bundle(&local, "skill")?
            } else {
                Vec::new()
            },
            agents: if items.agents {
                read_local_entities_for_bundle(&local, "local_agent")?
            } else {
                Vec::new()
            },
        },
    })
}

fn compute_bundle_digest(bundle: &MipoSyncBundle, items: &ViaSyncItems) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"mipo-via-bundle-digest-v1\0");
    let mut hash_section = |tag: &str, list: &[Value], etype: &str| {
        hasher.update(tag.as_bytes());
        hasher.update(b"\0");
        let mut by_id: BTreeMap<String, (bool, i64, String)> = BTreeMap::new();
        for v in list {
            let Some(id) = item_id(v, etype) else {
                continue;
            };
            let del = is_item_deleted(v);
            let ts = item_updated_at(v);
            let title = v
                .get("title")
                .or_else(|| v.get("goal"))
                .or_else(|| v.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let body = v
                .get("body")
                .or_else(|| v.get("content"))
                .or_else(|| v.get("access"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let mut lh = Sha256::new();
            lh.update(title.as_bytes());
            lh.update(b"\0");
            lh.update(body.as_bytes());
            by_id.insert(id.to_owned(), (del, ts, encode_hex(&lh.finalize())));
        }
        for (id, (del, ts, content_h)) in by_id {
            hasher.update(id.as_bytes());
            hasher.update(if del { b":1:" } else { b":0:" });
            hasher.update(ts.to_be_bytes());
            hasher.update(content_h.as_bytes());
            hasher.update(b"\n");
        }
    };
    if items.memory {
        hash_section("memory", &bundle.items.memory, "memory");
    }
    if items.tasks {
        hash_section("tasks", &bundle.items.tasks, "task");
    }
    if items.skills {
        hash_section("skills", &bundle.items.skills, "skill");
    }
    if items.agents {
        hash_section("agents", &bundle.items.agents, "local_agent");
    }
    encode_hex(&hasher.finalize())
}

fn bundle_active_counts(bundle: &MipoSyncBundle) -> Value {
    let count_active = |list: &[Value]| list.iter().filter(|v| !is_item_deleted(v)).count();
    json!({
        "memory": count_active(&bundle.items.memory),
        "tasks": count_active(&bundle.items.tasks),
        "skills": count_active(&bundle.items.skills),
        "agents": count_active(&bundle.items.agents),
    })
}

pub fn local_counts_and_digest(
    vault: &SharedVault,
    items: &ViaSyncItems,
) -> Result<(Value, String), EngineError> {
    let all = ViaSyncItems::default();
    let bundle = export_local_bundle(vault, &all)?;
    let counts = bundle_active_counts(&bundle);
    let digest = compute_bundle_digest(&bundle, items);
    Ok((counts, digest))
}

pub fn encode_bundle_zip(bundle: &MipoSyncBundle) -> Result<Vec<u8>, EngineError> {
    let json_bytes = serde_json::to_vec(bundle)
        .map_err(|e| EngineError::new("ENCODE_ERROR", e.to_string()))?;
    let mut buf = Vec::with_capacity(json_bytes.len() / 4 + 256);
    {
        let mut writer = zip::ZipWriter::new(Cursor::new(&mut buf));
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .compression_level(Some(6));
        writer
            .start_file(BUNDLE_ENTRY_NAME, opts)
            .map_err(|e| EngineError::new("ZIP_ERROR", e.to_string()))?;
        writer
            .write_all(&json_bytes)
            .map_err(|e| EngineError::new("ZIP_ERROR", e.to_string()))?;
        writer
            .finish()
            .map_err(|e| EngineError::new("ZIP_ERROR", e.to_string()))?;
    }
    Ok(buf)
}

pub fn decode_bundle_bytes(bytes: &[u8]) -> Result<MipoSyncBundle, EngineError> {
    if bytes.len() > MAX_BUNDLE_BYTES {
        return Err(EngineError::new(
            "BUNDLE_TOO_LARGE",
            "同步包体积超出 64 MB 安全限制",
        ));
    }
    let json_bytes = if bytes.len() >= 4 && &bytes[0..4] == b"PK\x03\x04" {
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
            .map_err(|e| EngineError::new("BUNDLE_INVALID", format!("无效的 ZIP 同步包: {e}")))?;
        let target_idx = (0..archive.len())
            .find(|&i| {
                archive
                    .by_index(i)
                    .ok()
                    .is_some_and(|e| e.name() == BUNDLE_ENTRY_NAME)
            })
            .unwrap_or(0);
        let entry = archive
            .by_index(target_idx)
            .map_err(|e| EngineError::new("BUNDLE_INVALID", format!("同步包缺少 bundle.json: {e}")))?;
        let mut out = Vec::new();
        entry
            .take(MAX_BUNDLE_BYTES as u64 + 1)
            .read_to_end(&mut out)
            .map_err(|e| EngineError::new("BUNDLE_INVALID", e.to_string()))?;
        if out.len() > MAX_BUNDLE_BYTES {
            return Err(EngineError::new("BUNDLE_TOO_LARGE", "解压后的同步包超过 64 MB 限制"));
        }
        out
    } else {
        bytes.to_vec()
    };
    let bundle: MipoSyncBundle = serde_json::from_slice(&json_bytes)
        .map_err(|e| EngineError::new("BUNDLE_INVALID", format!("同步包 JSON 解析失败: {e}")))?;
    if !bundle.format.is_empty() && bundle.format != BUNDLE_FORMAT {
        return Err(EngineError::new(
            "BUNDLE_VERSION_UNSUPPORTED",
            format!("不支持的同步包格式: {}", bundle.format),
        ));
    }
    Ok(bundle)
}

fn merge_value_list(
    local: &[Value],
    remote: &[Value],
    entity_type: &str,
) -> (Vec<Value>, usize, usize) {
    let mut by_id: HashMap<String, Value> = HashMap::with_capacity(local.len() + remote.len());
    for item in local {
        if let Some(id) = item_id(item, entity_type) {
            by_id.insert(id.to_owned(), item.clone());
        }
    }
    let mut from_remote = 0usize;
    let mut from_local_only = by_id.len();
    for item in remote {
        let Some(id) = item_id(item, entity_type) else {
            continue;
        };
        let remote_ts = item_updated_at(item);
        match by_id.get(id) {
            None => {
                by_id.insert(id.to_owned(), item.clone());
                from_remote += 1;
            }
            Some(existing) => {
                let local_ts = item_updated_at(existing);
                if remote_ts > local_ts {
                    by_id.insert(id.to_owned(), item.clone());
                    from_remote += 1;
                    from_local_only = from_local_only.saturating_sub(1);
                } else if local_ts > remote_ts {
                    // Local record is strictly newer than remote -> keep local AND count it as pushed!
                } else {
                    from_local_only = from_local_only.saturating_sub(1);
                }
            }
        }
    }
    let mut out: Vec<Value> = by_id.into_values().collect();
    out.sort_by(|a, b| item_updated_at(b).cmp(&item_updated_at(a)));
    (out, from_remote, from_local_only)
}

pub fn merge_bundles(
    local: &MipoSyncBundle,
    remote: &MipoSyncBundle,
    items: &ViaSyncItems,
) -> (MipoSyncBundle, Value) {
    let (memory, mem_in, mem_out) = if items.memory {
        merge_value_list(&local.items.memory, &remote.items.memory, "memory")
    } else {
        (remote.items.memory.clone(), 0, 0)
    };
    let (tasks, task_in, task_out) = if items.tasks {
        merge_value_list(&local.items.tasks, &remote.items.tasks, "task")
    } else {
        (remote.items.tasks.clone(), 0, 0)
    };
    let (skills, skill_in, skill_out) = if items.skills {
        merge_value_list(&local.items.skills, &remote.items.skills, "skill")
    } else {
        (remote.items.skills.clone(), 0, 0)
    };
    let (agents, agent_in, agent_out) = if items.agents {
        merge_value_list(&local.items.agents, &remote.items.agents, "local_agent")
    } else {
        (remote.items.agents.clone(), 0, 0)
    };
    let merged = MipoSyncBundle {
        format: BUNDLE_FORMAT.to_owned(),
        version: 1,
        exported_at: now_ms(),
        device_id: crate::store::device_id(),
        device_name: crate::store::device_name(),
        items: BundleItems {
            memory,
            tasks,
            skills,
            agents,
        },
    };
    let stats = json!({
        "pulled": mem_in + task_in + skill_in + agent_in,
        "pushed": mem_out + task_out + skill_out + agent_out,
        "byType": {
            "memory": { "pulled": mem_in, "pushed": mem_out },
            "tasks": { "pulled": task_in, "pushed": task_out },
            "skills": { "pulled": skill_in, "pushed": skill_out },
            "agents": { "pulled": agent_in, "pushed": agent_out },
        }
    });
    (merged, stats)
}

pub fn apply_bundle_to_local(
    vault: &SharedVault,
    bundle: &MipoSyncBundle,
    items: &ViaSyncItems,
    overwrite: bool,
) -> Result<Value, EngineError> {
    apply_bundle_to_local_inner(vault, bundle, items, overwrite, false)
}

fn apply_bundle_to_local_inner(
    vault: &SharedVault,
    bundle: &MipoSyncBundle,
    items: &ViaSyncItems,
    overwrite: bool,
    revive_deleted: bool,
) -> Result<Value, EngineError> {
    let local = local_vault_handle(vault);
    let key = local.memory_key().map_err(to_engine_error)?;
    let now = now_ms();

    let mut prepared_mems = Vec::new();
    if items.memory {
        for rec in &bundle.items.memory {
            let Some(id) = item_id(rec, "memory") else {
                continue;
            };
            let del = is_item_deleted(rec);
            let rev = rec.get("revision").and_then(Value::as_i64).unwrap_or(1).max(1);
            let ts = item_updated_at(rec);
            let eff_ts = if ts > 0 { ts } else { now };
            let source_agent = rec
                .get("source_agent")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned);
            let body = rec
                .get("body")
                .or_else(|| rec.get("content"))
                .and_then(Value::as_str);
            let c_aad = format!("mipo/vault/v1/content|account=local|record={id}|schema=1");
            let m_aad = format!("mipo/vault/v1/meta|account=local|record={id}|schema=1");
            let sealed_c =
                body.and_then(|b| seal_random(&key, b.as_bytes(), c_aad.as_bytes()).ok());
            let sealed_m = seal_random(&key, rec.to_string().as_bytes(), m_aad.as_bytes()).ok();
            prepared_mems.push((
                id.to_owned(),
                rev,
                del,
                source_agent,
                sealed_c,
                sealed_m,
                c_aad,
                m_aad,
                eff_ts,
            ));
        }
    }

    let mut prepared_ents = Vec::new();
    let mut push_entities = |list: &[Value], etype: &str| {
        for item in list {
            let Some(id) = item_id(item, etype) else {
                continue;
            };
            let del = is_item_deleted(item);
            let ts = item_updated_at(item);
            let eff_ts = if ts > 0 { ts } else { now };
            let aad = format!("mipo/vault/v1/local-entity|account=local|type={etype}|id={id}|schema=1");
            if let Ok(plain) = serde_json::to_vec(item)
                && let Ok(sealed) = seal_random(&key, &plain, aad.as_bytes())
            {
                prepared_ents.push((
                    etype.to_owned(),
                    id.to_owned(),
                    1_i64,
                    del,
                    Some(sealed),
                    aad,
                    eff_ts,
                ));
            }
        }
    };
    if items.tasks {
        push_entities(&bundle.items.tasks, "task");
    }
    if items.skills {
        push_entities(&bundle.items.skills, "skill");
    }
    if items.agents {
        push_entities(&bundle.items.agents, "local_agent");
    }

    let mut clear_types: Vec<&str> = Vec::new();
    if overwrite {
        if items.tasks {
            clear_types.push("task");
        }
        if items.skills {
            clear_types.push("skill");
        }
        if items.agents {
            clear_types.push("local_agent");
        }
    }
    let applied = local
        .with_store_background(|store| {
            store.apply_via_sync_bundle(
                &prepared_mems,
                &prepared_ents,
                overwrite && items.memory,
                &clear_types,
                revive_deleted,
            )
        })
        .map_err(to_engine_error)?;

    let counts = bundle_active_counts(&export_local_bundle(vault, &ViaSyncItems::default())?);
    Ok(json!({
        "applied": applied,
        "overwrite": overwrite,
        "localCounts": counts,
    }))
}

// --------------------------------------------------- Official Cloud Adapter --

fn cloud_sync_context(client: &Arc<Mutex<MemoryClient>>) -> Result<SyncContext, EngineError> {
    let mut guard = client
        .lock()
        .map_err(|_| EngineError::new("HOST_INTERNAL", "client lock poisoned"))?;
    if !guard.status().signed_in {
        return Err(EngineError::new(
            "AUTH_REQUIRED",
            "请先登录邮箱账号后再使用官方云同步，或切换到 WebDAV / 本地备份",
        ));
    }
    if crate::server_config::is_local_only() || crate::server_config::is_manual_offline() {
        return Err(EngineError::new("LOCAL_ONLY_MODE", "当前处于离线模式"));
    }
    guard
        .sync_context()
        .map_err(|e| EngineError::new(&e.code, e.message))
}

fn fetch_cloud_legacy_fallback(
    vault: &SharedVault,
    client: &Arc<Mutex<MemoryClient>>,
    ctx: &SyncContext,
    items: &ViaSyncItems,
    bundle: &mut MipoSyncBundle,
) {
    // 1. Legacy MSP v1 memory snapshot (so existing accounts like admin with 2,041 memories
    //    restore seamlessly on the very first Via Sync before any bundle file is uploaded).
    if items.memory && bundle.items.memory.is_empty() {
        if let Ok((_, signing, _)) = ensure_device_session(vault, ctx) {
            let mut after_seq = 0_i64;
            let mut bound_seq: Option<i64> = None;
            for _ in 0..250 {
                let query = match bound_seq {
                    Some(seq) => format!("/v1/msync/snapshot?limit=100&after_seq={after_seq}&at_seq={seq}"),
                    None => format!("/v1/msync/snapshot?limit=100&after_seq={after_seq}"),
                };
                let Ok((page, _bytes)) = request_json_measured(
                    &ctx.http,
                    reqwest::Method::GET,
                    &http_url(&ctx.server, &query),
                    &ctx.session_token,
                    None,
                    Some(&signing),
                ) else {
                    break;
                };
                bound_seq = Some(page["server_seq"].as_i64().unwrap_or(0));
                let Some(objects) = page["objects"].as_array() else {
                    break;
                };
                for obj in objects {
                    if obj["entity_type"].as_str() != Some("memory") {
                        continue;
                    }
                    let eid = obj["entity_id"].as_str().unwrap_or("");
                    if eid.is_empty() {
                        continue;
                    }
                    let del = obj["deleted"].as_i64().unwrap_or(0) != 0;
                    let payload = &obj["payload"];
                    let mut rec = payload
                        .get("record")
                        .filter(|v| v.is_object())
                        .cloned()
                        .unwrap_or_else(|| payload.clone());
                    if let Some(m) = rec.as_object_mut() {
                        m.insert("id".to_owned(), json!(eid));
                        m.insert("deleted".to_owned(), json!(del));
                        m.insert("revision".to_owned(), json!(obj["revision"].as_i64().unwrap_or(1)));
                        if let Some(ts) = obj["updated_at"].as_i64() {
                            m.entry("updated_at".to_owned()).or_insert_with(|| json!(ts));
                        }
                    }
                    bundle.items.memory.push(rec);
                }
                if !page["has_more"].as_bool().unwrap_or(false) {
                    break;
                }
                let next_after = page["next_after_seq"].as_i64().unwrap_or(after_seq);
                if next_after <= after_seq {
                    break;
                }
                after_seq = next_after;
                std::thread::sleep(Duration::from_millis(80));
            }
        }
    }

    let snap_opt = client.lock().ok().and_then(|mut g| g.snapshot_call().ok());
    let Some(snapshot) = snap_opt else {
        return;
    };

    // 2. Legacy cloud skills (`center.skills`)
    if items.skills && bundle.items.skills.is_empty() {
        let mut offset = 0usize;
        for _ in 0..10 {
            let Ok(resp) = crate::api::execute_encrypted_call(
                &snapshot,
                "center.skills",
                &json!({"brief": false, "limit": 200, "offset": offset}),
            ) else {
                break;
            };
            let Some(page) = resp.get("skills").and_then(Value::as_array) else {
                break;
            };
            for sk in page {
                bundle.items.skills.push(sk.clone());
            }
            if page.len() < 200 {
                break;
            }
            offset += page.len();
        }
    }

    // 3. Legacy cloud tasks (`center.tasks`)
    if items.tasks && bundle.items.tasks.is_empty() {
        let mut offset = 0usize;
        for _ in 0..20 {
            let Ok(resp) = crate::api::execute_encrypted_call(
                &snapshot,
                "center.tasks",
                &json!({"view": "all", "limit": 200, "offset": offset}),
            ) else {
                break;
            };
            let Some(page) = resp.get("tasks").and_then(Value::as_array) else {
                break;
            };
            for t in page {
                bundle.items.tasks.push(t.clone());
            }
            if page.len() < 200 {
                break;
            }
            offset += page.len();
        }
    }

    // 4. Legacy cloud agents (`center.agents`)
    if items.agents && bundle.items.agents.is_empty()
        && let Ok(resp) = crate::api::execute_encrypted_call(&snapshot, "center.agents", &json!({}))
        && let Some(arr) = resp.get("agents").and_then(Value::as_array)
    {
        for ag in arr {
            let mut item = ag.clone();
            if let Some(obj) = item.as_object_mut()
                && let Some(nm) = obj.get("name").and_then(Value::as_str).map(|s| s.to_ascii_lowercase())
            {
                obj.entry("id".to_owned()).or_insert_with(|| json!(nm));
            }
            bundle.items.agents.push(item);
        }
    }
}

fn fetch_cloud_bundle(
    vault: &SharedVault,
    client: &Arc<Mutex<MemoryClient>>,
    ctx: &SyncContext,
    items: &ViaSyncItems,
    allow_legacy_fallback: bool,
) -> Result<(Option<MipoSyncBundle>, String), EngineError> {
    let mut bundle_opt = None;
    let mut remote_sha = String::new();
    match files::download_bytes(vault, ctx, VIA_CLOUD_BUNDLE_FILE_ID) {
        Ok((bytes, sha, _ver)) => {
            bundle_opt = Some(decode_bundle_bytes(&bytes)?);
            remote_sha = sha;
        }
        Err(err)
            if matches!(
                err.code.as_str(),
                "NOT_FOUND" | "FILE_NOT_FOUND" | "HTTP_404"
            ) || err.message.contains("404") || err.message.to_ascii_lowercase().contains("not found") =>
        {
            // No Via bundle uploaded yet on this account.
        }
        Err(err) => return Err(err),
    }

    if bundle_opt.is_none() && allow_legacy_fallback {
        let mut fallback = MipoSyncBundle::default();
        fetch_cloud_legacy_fallback(vault, client, ctx, items, &mut fallback);
        let has_any = !fallback.items.memory.is_empty()
            || !fallback.items.tasks.is_empty()
            || !fallback.items.skills.is_empty()
            || !fallback.items.agents.is_empty();
        if has_any {
            bundle_opt = Some(fallback);
        }
    }
    Ok((bundle_opt, remote_sha))
}

fn upload_cloud_bundle(
    vault: &SharedVault,
    ctx: &SyncContext,
    bundle: &MipoSyncBundle,
) -> Result<(String, i64, usize), EngineError> {
    let bytes = encode_bundle_zip(bundle)?;
    let size = bytes.len();
    let resp = files::upload_bytes(
        vault,
        ctx,
        VIA_CLOUD_BUNDLE_FILE_ID,
        VIA_CLOUD_BUNDLE_FILE_NAME,
        "application/zip",
        &bytes,
    )?;
    let sha = resp["sha256"]
        .as_str()
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| encode_hex(&Sha256::digest(&bytes)));
    let version = resp["version"].as_i64().unwrap_or(1);
    Ok((sha, version, size))
}

// ------------------------------------------------------------ WebDAV Adapter --

fn build_webdav_http_client(url: &str) -> Result<reqwest::blocking::Client, EngineError> {
    let mut builder = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(180))
        .connect_timeout(Duration::from_secs(15))
        .user_agent(format!("MIPO-HUB/{}", env!("CARGO_PKG_VERSION")));
    let lower = url.trim().to_ascii_lowercase();
    if lower.starts_with("http://127.0.0.1")
        || lower.starts_with("http://localhost")
        || lower.starts_with("http://[::1]")
        || lower.starts_with("https://127.0.0.1")
        || lower.starts_with("https://localhost")
    {
        builder = builder.no_proxy();
    }
    builder
        .build()
        .map_err(|e| EngineError::new("WEBDAV_CLIENT_ERROR", e.to_string()))
}

fn webdav_urls(wd: &ViaWebDavConfig) -> Result<(String, String), EngineError> {
    let base = wd.url.trim().trim_end_matches('/');
    if base.is_empty() {
        return Err(EngineError::new("WEBDAV_NOT_CONFIGURED", "请先配置 WebDAV 服务器地址"));
    }
    if !base.starts_with("https://") && !base.starts_with("http://") {
        return Err(EngineError::new(
            "WEBDAV_URL_INVALID",
            "WebDAV 地址必须以 https:// 或 http:// 开头",
        ));
    }
    let file = normalize_remote_file(&wd.remote_file);
    Ok((base.to_owned(), format!("{base}/{file}")))
}

fn apply_webdav_auth(
    req: reqwest::blocking::RequestBuilder,
    wd: &ViaWebDavConfig,
) -> reqwest::blocking::RequestBuilder {
    if !wd.username.trim().is_empty() {
        req.basic_auth(wd.username.trim(), Some(wd.password.as_str()))
    } else {
        req
    }
}

fn webdav_head_meta(
    http: &reqwest::blocking::Client,
    wd: &ViaWebDavConfig,
    file_url: &str,
) -> Result<Option<(String, String, u64)>, EngineError> {
    let resp = apply_webdav_auth(http.head(file_url), wd)
        .send()
        .map_err(|e| EngineError::new("WEBDAV_NETWORK", format!("连接 WebDAV 失败: {e}")))?;
    let status = resp.status();
    if status.as_u16() == 404 {
        return Ok(None);
    }
    if status.as_u16() == 401 || status.as_u16() == 403 {
        return Err(EngineError::new(
            "WEBDAV_AUTH_FAILED",
            "WebDAV 认证失败，请检查账号和应用密码",
        ));
    }
    if !status.is_success() {
        return Err(EngineError::new(
            "WEBDAV_HTTP_ERROR",
            format!("WebDAV 返回 HTTP {}", status.as_u16()),
        ));
    }
    let etag = resp
        .headers()
        .get("etag")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .trim()
        .to_owned();
    let last_mod = resp
        .headers()
        .get("last-modified")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .trim()
        .to_owned();
    let size = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    Ok(Some((etag, last_mod, size)))
}

fn ensure_webdav_dir(
    http: &reqwest::blocking::Client,
    wd: &ViaWebDavConfig,
    base_url: &str,
) {
    if let Ok(mkcol) = reqwest::Method::from_bytes(b"MKCOL") {
        let dir_url = format!("{}/", base_url.trim_end_matches('/'));
        let _ = apply_webdav_auth(http.request(mkcol, &dir_url), wd).send();
    }
}

pub fn test_webdav(vault: &SharedVault, params: &Value) -> Result<Value, EngineError> {
    let saved = load_config(vault);
    let mut wd = saved.webdav.clone();
    if let Some(u) = params.get("url").and_then(Value::as_str) {
        wd.url = u.trim().to_owned();
    }
    if let Some(u) = params.get("username").and_then(Value::as_str) {
        wd.username = u.trim().to_owned();
    }
    if let Some(p) = params.get("password").and_then(Value::as_str)
        && !p.is_empty()
    {
        wd.password = p.to_owned();
    }
    if let Some(f) = params.get("remoteFile").and_then(Value::as_str) {
        wd.remote_file = normalize_remote_file(f);
    }
    let (base_url, file_url) = webdav_urls(&wd)?;
    let http = build_webdav_http_client(&base_url)?;

    // Probe folder with PROPFIND (Depth: 0), fall back to OPTIONS, create missing subfolder via MKCOL.
    let propfind = reqwest::Method::from_bytes(b"PROPFIND")
        .map_err(|e| EngineError::new("WEBDAV_INTERNAL", e.to_string()))?;
    let probe = apply_webdav_auth(
        http.request(propfind, format!("{base_url}/")).header("Depth", "0"),
        &wd,
    )
    .send()
    .map_err(|e| EngineError::new("WEBDAV_NETWORK", format!("无法连接到 WebDAV 服务器: {e}")))?;

    let st = probe.status().as_u16();
    if st == 401 || st == 403 {
        return Err(EngineError::new(
            "WEBDAV_AUTH_FAILED",
            "WebDAV 认证失败（401/403），请确认用户名与应用密码正确",
        ));
    }
    if st == 404 {
        ensure_webdav_dir(&http, &wd, &base_url);
    } else if st >= 400 && st != 405 {
        return Err(EngineError::new(
            "WEBDAV_HTTP_ERROR",
            format!("WebDAV 目录探测失败（HTTP {st}）"),
        ));
    }

    let head = webdav_head_meta(&http, &wd, &file_url)?;
    Ok(json!({
        "ok": true,
        "url": file_url,
        "remoteExists": head.is_some(),
        "remoteEtag": head.as_ref().map(|h| h.0.as_str()).unwrap_or(""),
        "remoteLastModified": head.as_ref().map(|h| h.1.as_str()).unwrap_or(""),
        "remoteSizeBytes": head.as_ref().map(|h| h.2).unwrap_or(0),
    }))
}

fn fetch_webdav_bundle(wd: &ViaWebDavConfig) -> Result<(Option<MipoSyncBundle>, String), EngineError> {
    let (_, file_url) = webdav_urls(wd)?;
    let http = build_webdav_http_client(&file_url)?;
    let resp = apply_webdav_auth(http.get(&file_url), wd)
        .send()
        .map_err(|e| EngineError::new("WEBDAV_NETWORK", format!("下载 WebDAV 同步包失败: {e}")))?;
    let st = resp.status().as_u16();
    if st == 404 {
        return Ok((None, String::new()));
    }
    if st == 401 || st == 403 {
        return Err(EngineError::new("WEBDAV_AUTH_FAILED", "WebDAV 认证失败"));
    }
    if !resp.status().is_success() {
        return Err(EngineError::new(
            "WEBDAV_HTTP_ERROR",
            format!("WebDAV 下载失败（HTTP {st}）"),
        ));
    }
    let etag = resp
        .headers()
        .get("etag")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    let last_mod = resp
        .headers()
        .get("last-modified")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    let bytes = resp
        .bytes()
        .map_err(|e| EngineError::new("WEBDAV_NETWORK", e.to_string()))?;
    let remote_key = if !etag.is_empty() || !last_mod.is_empty() {
        format!("{etag}|{last_mod}|{}", bytes.len())
    } else {
        encode_hex(&Sha256::digest(&bytes))
    };
    let bundle = decode_bundle_bytes(&bytes)?;
    Ok((Some(bundle), remote_key))
}

fn upload_webdav_bundle(
    wd: &ViaWebDavConfig,
    bundle: &MipoSyncBundle,
) -> Result<(String, usize), EngineError> {
    let (base_url, file_url) = webdav_urls(wd)?;
    let http = build_webdav_http_client(&base_url)?;
    ensure_webdav_dir(&http, wd, &base_url);
    let bytes = encode_bundle_zip(bundle)?;
    let size = bytes.len();
    let resp = apply_webdav_auth(
        http.put(&file_url)
            .header("Content-Type", "application/zip")
            .body(bytes.clone()),
        wd,
    )
    .send()
    .map_err(|e| EngineError::new("WEBDAV_NETWORK", format!("上传 WebDAV 同步包失败: {e}")))?;
    let st = resp.status().as_u16();
    if st == 401 || st == 403 {
        return Err(EngineError::new("WEBDAV_AUTH_FAILED", "WebDAV 认证失败"));
    }
    if !resp.status().is_success() {
        return Err(EngineError::new(
            "WEBDAV_HTTP_ERROR",
            format!("WebDAV 上传失败（HTTP {st}）"),
        ));
    }
    let head = webdav_head_meta(&http, wd, &file_url).ok().flatten();
    let remote_key = match head {
        Some((etag, lm, sz)) if !etag.is_empty() || !lm.is_empty() => format!("{etag}|{lm}|{sz}"),
        _ => encode_hex(&Sha256::digest(&bytes)),
    };
    Ok((remote_key, size))
}

// ------------------------------------------------- Core Via Public Operations --

/// Lightweight, strictly read-only detection of local vs remote differences.
/// NEVER modifies local or remote data.
pub fn detect(
    vault: &SharedVault,
    client: &Arc<Mutex<MemoryClient>>,
    params: &Value,
) -> Result<Value, EngineError> {
    let cfg = load_config(vault);
    let channel = resolve_channel(&cfg, params);
    let items = resolve_items(&cfg, params);
    let (local_counts, local_digest) = local_counts_and_digest(vault, &items)?;
    let local_total = local_counts["memory"].as_u64().unwrap_or(0)
        + local_counts["tasks"].as_u64().unwrap_or(0)
        + local_counts["skills"].as_u64().unwrap_or(0)
        + local_counts["agents"].as_u64().unwrap_or(0);

    if channel == "webdav" {
        if cfg.webdav.url.trim().is_empty() {
            return Ok(json!({
                "channel": "webdav",
                "configured": false,
                "hasDiff": false,
                "directionHint": "unconfigured",
                "localCounts": local_counts,
                "checkedAt": now_ms(),
            }));
        }
        let (_, file_url) = webdav_urls(&cfg.webdav)?;
        let http = build_webdav_http_client(&file_url)?;
        let head = webdav_head_meta(&http, &cfg.webdav, &file_url)?;
        let state = load_channel_state(
            vault,
            &webdav_state_key(&cfg.webdav.url, &cfg.webdav.remote_file),
        );
        let (remote_available, remote_key, remote_size, remote_last_mod) = match head {
            Some((etag, lm, sz)) => (true, format!("{etag}|{lm}|{sz}"), sz, lm),
            None => (false, String::new(), 0, String::new()),
        };
        let local_changed = state.local_digest.is_empty() || state.local_digest != local_digest;
        let remote_changed = remote_available && state.remote_key != remote_key;
        let (has_diff, hint) = if !remote_available && local_total == 0 {
            (false, "in_sync")
        } else if !remote_available {
            (true, "local_only")
        } else if state.last_synced_at == 0 {
            (true, if local_total == 0 { "remote_only" } else { "not_synced_yet" })
        } else if !local_changed && !remote_changed {
            (false, "in_sync")
        } else if local_changed && remote_changed {
            (true, "both_changed")
        } else if remote_changed {
            (true, "remote_newer")
        } else {
            (true, "local_newer")
        };
        return Ok(json!({
            "channel": "webdav",
            "configured": true,
            "hasDiff": has_diff,
            "directionHint": hint,
            "localCounts": local_counts,
            "remoteAvailable": remote_available,
            "remoteSizeBytes": remote_size,
            "remoteLastModified": remote_last_mod,
            "lastSyncedAt": state.last_synced_at,
            "lastAction": state.last_action,
            "checkedAt": now_ms(),
        }));
    }

    // Official Cloud channel detection
    let acct_key = current_cloud_account_key(client).unwrap_or_default();
    let ctx = cloud_sync_context(client)?;
    let (_, signing, eff_ctx) = ensure_device_session(vault, &ctx)?;
    let ctx = eff_ctx;

    let files_resp = files::list_remote_files(vault, &ctx, false).ok();
    let bundle_meta = files_resp
        .as_ref()
        .and_then(|v| v.get("files").and_then(Value::as_array))
        .and_then(|arr| {
            arr.iter()
                .find(|f| f.get("file_id").and_then(Value::as_str) == Some(VIA_CLOUD_BUNDLE_FILE_ID))
        });

    let parity_resp = request_json_measured(
        &ctx.http,
        reqwest::Method::GET,
        &http_url(&ctx.server, "/v1/msync/parity"),
        &ctx.session_token,
        None,
        Some(&signing),
    )
    .ok()
    .map(|(v, _)| v);

    let remote_mem_count = parity_resp
        .as_ref()
        .and_then(|p| p["count"].as_u64())
        .unwrap_or(0);
    let remote_parity_fp = parity_resp
        .as_ref()
        .and_then(|p| p["fingerprint"].as_str())
        .unwrap_or("");
    let bundle_sha = bundle_meta
        .and_then(|m| m["sha256"].as_str())
        .unwrap_or("");
    let bundle_ver = bundle_meta
        .and_then(|m| m["version"].as_i64())
        .unwrap_or(0);
    let bundle_size = bundle_meta
        .and_then(|m| m["size_bytes"].as_u64())
        .unwrap_or(0);
    let bundle_updated = bundle_meta
        .and_then(|m| m["updated_at"].as_i64())
        .unwrap_or(0);

    let remote_available = bundle_meta.is_some() || remote_mem_count > 0;
    let remote_key = if !bundle_sha.is_empty() {
        format!("bundle:{bundle_sha}")
    } else if remote_mem_count > 0 {
        format!("legacy:{remote_mem_count}:{remote_parity_fp}")
    } else {
        String::new()
    };

    let state = load_channel_state(vault, &cloud_state_key(&acct_key));
    let local_changed = state.local_digest.is_empty() || state.local_digest != local_digest;
    let remote_changed = remote_available && state.remote_key != remote_key;
    let (has_diff, hint) = if !remote_available && local_total == 0 {
        (false, "in_sync")
    } else if !remote_available {
        (true, "local_only")
    } else if state.last_synced_at == 0 {
        (true, if local_total == 0 { "remote_only" } else { "not_synced_yet" })
    } else if !local_changed && !remote_changed {
        (false, "in_sync")
    } else if local_changed && remote_changed {
        (true, "both_changed")
    } else if remote_changed {
        (true, "remote_newer")
    } else {
        (true, "local_newer")
    };

    let account_switched_guard = cfg.auto_sync
        && !cfg.bound_cloud_account.is_empty()
        && !acct_key.is_empty()
        && cfg.bound_cloud_account != acct_key;

    Ok(json!({
        "channel": "cloud",
        "configured": true,
        "accountKey": acct_key,
        "hasDiff": has_diff,
        "directionHint": hint,
        "localCounts": local_counts,
        "remoteAvailable": remote_available,
        "remoteHasBundle": bundle_meta.is_some(),
        "remoteBundleVersion": bundle_ver,
        "remoteSizeBytes": bundle_size,
        "remoteUpdatedAt": bundle_updated,
        "remoteMemoryCount": remote_mem_count,
        "lastSyncedAt": state.last_synced_at,
        "lastAction": state.last_action,
        "accountSwitchedGuard": account_switched_guard,
        "checkedAt": now_ms(),
    }))
}

/// Action 1: Backup Local -> Remote (`strategy`: `"merge"` | `"overwrite"`).
pub fn backup(
    vault: &SharedVault,
    client: &Arc<Mutex<MemoryClient>>,
    params: &Value,
) -> Result<Value, EngineError> {
    let cfg = load_config(vault);
    let channel = resolve_channel(&cfg, params);
    let items = resolve_items(&cfg, params);
    if !items.any_enabled() {
        return Err(EngineError::new("SYNC_NO_ITEMS", "请至少勾选一项要同步的数据"));
    }
    let overwrite = params
        .get("strategy")
        .and_then(Value::as_str)
        .is_some_and(|s| s.eq_ignore_ascii_case("overwrite"));

    let local_bundle = export_local_bundle(vault, &items)?;
    let (_, local_digest) = local_counts_and_digest(vault, &items)?;

    if channel == "webdav" {
        let existing_remote = fetch_webdav_bundle(&cfg.webdav)?.0;
        let to_upload = build_upload_bundle(&local_bundle, existing_remote.as_ref(), &items, overwrite);
        let (remote_key, size_bytes) = upload_webdav_bundle(&cfg.webdav, &to_upload)?;
        let counts = bundle_active_counts(&to_upload);
        let now = now_ms();
        save_channel_state(
            vault,
            &webdav_state_key(&cfg.webdav.url, &cfg.webdav.remote_file),
            &ChannelSyncState {
                last_synced_at: now,
                local_digest,
                remote_key,
                last_action: if overwrite { "backup_overwrite" } else { "backup_merge" }.to_owned(),
                last_summary: "WebDAV 备份完成".to_owned(),
            },
        );
        return Ok(json!({
            "ok": true,
            "action": "backup",
            "channel": "webdav",
            "strategy": if overwrite { "overwrite" } else { "merge" },
            "sizeBytes": size_bytes,
            "counts": counts,
            "syncedAt": now,
        }));
    }

    let acct_key = current_cloud_account_key(client).unwrap_or_default();
    let ctx = cloud_sync_context(client)?;
    let (existing_remote, _) = fetch_cloud_bundle(vault, client, &ctx, &items, !overwrite)?;
    let to_upload = build_upload_bundle(&local_bundle, existing_remote.as_ref(), &items, overwrite);
    let (sha, version, size_bytes) = upload_cloud_bundle(vault, &ctx, &to_upload)?;
    let counts = bundle_active_counts(&to_upload);
    let now = now_ms();
    save_channel_state(
        vault,
        &cloud_state_key(&acct_key),
        &ChannelSyncState {
            last_synced_at: now,
            local_digest,
            remote_key: format!("bundle:{sha}"),
            last_action: if overwrite { "backup_overwrite" } else { "backup_merge" }.to_owned(),
            last_summary: "已备份到云端".to_owned(),
        },
    );
    Ok(json!({
        "ok": true,
        "action": "backup",
        "channel": "cloud",
        "strategy": if overwrite { "overwrite" } else { "merge" },
        "version": version,
        "sizeBytes": size_bytes,
        "counts": counts,
        "syncedAt": now,
    }))
}

fn build_upload_bundle(
    local: &MipoSyncBundle,
    existing_remote: Option<&MipoSyncBundle>,
    items: &ViaSyncItems,
    overwrite: bool,
) -> MipoSyncBundle {
    let base_remote = existing_remote.cloned().unwrap_or_default();
    if overwrite {
        MipoSyncBundle {
            format: BUNDLE_FORMAT.to_owned(),
            version: 1,
            exported_at: now_ms(),
            device_id: crate::store::device_id(),
            device_name: crate::store::device_name(),
            items: BundleItems {
                memory: if items.memory {
                    local.items.memory.clone()
                } else {
                    base_remote.items.memory
                },
                tasks: if items.tasks {
                    local.items.tasks.clone()
                } else {
                    base_remote.items.tasks
                },
                skills: if items.skills {
                    local.items.skills.clone()
                } else {
                    base_remote.items.skills
                },
                agents: if items.agents {
                    local.items.agents.clone()
                } else {
                    base_remote.items.agents
                },
            },
        }
    } else {
        merge_bundles(local, &base_remote, items).0
    }
}

/// Action 2: Restore Remote -> Local (`strategy`: `"merge"` | `"overwrite"`).
pub fn restore(
    vault: &SharedVault,
    client: &Arc<Mutex<MemoryClient>>,
    params: &Value,
) -> Result<Value, EngineError> {
    let cfg = load_config(vault);
    let channel = resolve_channel(&cfg, params);
    let items = resolve_items(&cfg, params);
    if !items.any_enabled() {
        return Err(EngineError::new("SYNC_NO_ITEMS", "请至少勾选一项要恢复的数据"));
    }
    let overwrite = params
        .get("strategy")
        .and_then(Value::as_str)
        .is_some_and(|s| s.eq_ignore_ascii_case("overwrite"));

    let (remote_opt, remote_key, state_key) = if channel == "webdav" {
        let (b, rk) = fetch_webdav_bundle(&cfg.webdav)?;
        (
            b,
            rk,
            webdav_state_key(&cfg.webdav.url, &cfg.webdav.remote_file),
        )
    } else {
        let acct_key = current_cloud_account_key(client).unwrap_or_default();
        let ctx = cloud_sync_context(client)?;
        let (b, sha) = fetch_cloud_bundle(vault, client, &ctx, &items, true)?;
        let rk = if !sha.is_empty() {
            format!("bundle:{sha}")
        } else {
            String::new()
        };
        (b, rk, cloud_state_key(&acct_key))
    };

    let Some(remote_bundle) = remote_opt else {
        return Err(EngineError::new(
            "REMOTE_BACKUP_NOT_FOUND",
            "云端/WebDAV 尚无可供恢复的数据，请先执行一次「备份到云端」",
        ));
    };

    let apply_res = apply_bundle_to_local_inner(vault, &remote_bundle, &items, overwrite, true)?;
    let (_, new_local_digest) = local_counts_and_digest(vault, &items)?;
    let now = now_ms();
    save_channel_state(
        vault,
        &state_key,
        &ChannelSyncState {
            last_synced_at: now,
            local_digest: new_local_digest,
            remote_key,
            last_action: if overwrite { "restore_overwrite" } else { "restore_merge" }.to_owned(),
            last_summary: "已从云端恢复到本地".to_owned(),
        },
    );
    let applied = apply_res["applied"].as_u64().unwrap_or(0);
    crate::desktop_hub::global_hub().send_event(&json!({
        "event": "sync.completed",
        "pulled": applied,
        "pushed": 0,
        "reconciled": true,
        "skillsSynced": if items.skills { 1 } else { 0 },
        "tasksMigrated": if items.tasks { 1 } else { 0 },
    }));
    Ok(json!({
        "ok": true,
        "action": "restore",
        "channel": channel,
        "strategy": if overwrite { "overwrite" } else { "merge" },
        "applied": applied,
        "localCounts": apply_res["localCounts"],
        "syncedAt": now,
    }))
}

/// Action 3: Bidirectional Lossless Merge Sync (Local <-> Remote).
pub fn merge(
    vault: &SharedVault,
    client: &Arc<Mutex<MemoryClient>>,
    params: &Value,
) -> Result<Value, EngineError> {
    let cfg = load_config(vault);
    let channel = resolve_channel(&cfg, params);
    let items = resolve_items(&cfg, params);
    if !items.any_enabled() {
        return Err(EngineError::new("SYNC_NO_ITEMS", "请至少勾选一项要同步的数据"));
    }

    let local_bundle = export_local_bundle(vault, &items)?;
    let now = now_ms();

    if channel == "webdav" {
        let (remote_opt, existing_remote_key) = fetch_webdav_bundle(&cfg.webdav)?;
        let had_remote = remote_opt.is_some();
        let remote_bundle = remote_opt.unwrap_or_default();
        let (merged, stats) = merge_bundles(&local_bundle, &remote_bundle, &items);
        let apply_res = apply_bundle_to_local(vault, &merged, &items, false)?;
        let pulled = stats["pulled"].as_u64().unwrap_or(0);
        let pushed = stats["pushed"].as_u64().unwrap_or(0);
        // Never re-upload unchanged remote data when `pushed == 0`, preventing
        // multi-device auto-sync ping-pong loops!
        let (remote_key, size_bytes) = if had_remote && pushed == 0 && !existing_remote_key.is_empty() {
            (existing_remote_key, 0usize)
        } else {
            upload_webdav_bundle(&cfg.webdav, &merged)?
        };
        let (_, new_local_digest) = local_counts_and_digest(vault, &items)?;
        save_channel_state(
            vault,
            &webdav_state_key(&cfg.webdav.url, &cfg.webdav.remote_file),
            &ChannelSyncState {
                last_synced_at: now,
                local_digest: new_local_digest,
                remote_key,
                last_action: "merge".to_owned(),
                last_summary: "WebDAV 双向合并同步完成".to_owned(),
            },
        );
        if pulled > 0 {
            crate::desktop_hub::global_hub().send_event(&json!({
                "event": "sync.completed",
                "pulled": pulled,
                "pushed": pushed,
                "reconciled": true,
                "skillsSynced": if items.skills { 1 } else { 0 },
                "tasksMigrated": if items.tasks { 1 } else { 0 },
            }));
        }
        return Ok(json!({
            "ok": true,
            "action": "merge",
            "channel": "webdav",
            "pulled": pulled,
            "pushed": pushed,
            "stats": stats,
            "sizeBytes": size_bytes,
            "localCounts": apply_res["localCounts"],
            "syncedAt": now,
        }));
    }

    let acct_key = current_cloud_account_key(client).unwrap_or_default();
    let ctx = cloud_sync_context(client)?;
    let (remote_opt, existing_remote_sha) = fetch_cloud_bundle(vault, client, &ctx, &items, true)?;
    let remote_bundle = remote_opt.unwrap_or_default();
    let (merged, stats) = merge_bundles(&local_bundle, &remote_bundle, &items);
    let apply_res = apply_bundle_to_local(vault, &merged, &items, false)?;
    let pulled = stats["pulled"].as_u64().unwrap_or(0);
    let pushed = stats["pushed"].as_u64().unwrap_or(0);
    // Avoid re-uploading an identical cloud bundle when this device had zero local
    // changes to push (breaks multi-device auto-sync SHA ping-pong loops).
    let (sha, version, size_bytes) = if !existing_remote_sha.is_empty() && pushed == 0 {
        (existing_remote_sha, 0_i64, 0usize)
    } else {
        upload_cloud_bundle(vault, &ctx, &merged)?
    };
    let (_, new_local_digest) = local_counts_and_digest(vault, &items)?;
    save_channel_state(
        vault,
        &cloud_state_key(&acct_key),
        &ChannelSyncState {
            last_synced_at: now,
            local_digest: new_local_digest,
            remote_key: format!("bundle:{sha}"),
            last_action: "merge".to_owned(),
            last_summary: "云端双向合并同步完成".to_owned(),
        },
    );
    if pulled > 0 {
        crate::desktop_hub::global_hub().send_event(&json!({
            "event": "sync.completed",
            "pulled": pulled,
            "pushed": pushed,
            "reconciled": true,
            "skillsSynced": if items.skills { 1 } else { 0 },
            "tasksMigrated": if items.tasks { 1 } else { 0 },
        }));
    }
    Ok(json!({
        "ok": true,
        "action": "merge",
        "channel": "cloud",
        "version": version,
        "pulled": pulled,
        "pushed": pushed,
        "stats": stats,
        "sizeBytes": size_bytes,
        "localCounts": apply_res["localCounts"],
        "syncedAt": now,
    }))
}

// ------------------------------------------------- Local File Export / Import --

pub fn export_file(vault: &SharedVault, params: &Value) -> Result<Value, EngineError> {
    let cfg = load_config(vault);
    let items = resolve_items(&cfg, params);
    if !items.any_enabled() {
        return Err(EngineError::new("SYNC_NO_ITEMS", "请至少勾选一项要导出的数据"));
    }
    let format = params
        .get("format")
        .and_then(Value::as_str)
        .unwrap_or("json")
        .to_ascii_lowercase();
    let dest = params
        .get("path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let ts = now_ms() / 1000;
            let base = dirs::document_dir()
                .unwrap_or_else(|| crate::store::browser_data_home().join("backups"));
            let _ = std::fs::create_dir_all(&base);
            let ext = if format == "zip" { "zip" } else { "json" };
            base.join(format!("MIPO-Backup-{ts}.{ext}"))
        });
    if let Some(parent) = dest.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let bundle = export_local_bundle(vault, &items)?;
    let bytes = if format == "zip" || dest.extension().and_then(|e| e.to_str()) == Some("zip") {
        encode_bundle_zip(&bundle)?
    } else {
        serde_json::to_vec_pretty(&bundle)
            .map_err(|e| EngineError::new("ENCODE_ERROR", e.to_string()))?
    };
    let sha = encode_hex(&Sha256::digest(&bytes));
    std::fs::write(&dest, &bytes).map_err(|e| EngineError::new("IO_ERROR", e.to_string()))?;
    Ok(json!({
        "ok": true,
        "path": dest.display().to_string(),
        "bytes": bytes.len(),
        "sha256": sha,
        "counts": bundle_active_counts(&bundle),
    }))
}

pub fn import_file(vault: &SharedVault, params: &Value) -> Result<Value, EngineError> {
    let raw_path = params
        .get("path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| EngineError::new("INVALID_INPUT", "请选择要导入的备份文件路径"))?;
    let path = Path::new(raw_path);
    if !path.is_file() {
        return Err(EngineError::new("FILE_NOT_FOUND", "指定的备份文件不存在"));
    }
    let cfg = load_config(vault);
    let items = resolve_items(&cfg, params);
    let overwrite = params
        .get("strategy")
        .and_then(Value::as_str)
        .is_some_and(|s| s.eq_ignore_ascii_case("overwrite"));
    let bytes = std::fs::read(path).map_err(|e| EngineError::new("IO_ERROR", e.to_string()))?;
    let bundle = decode_bundle_bytes(&bytes)?;
    let apply_res = apply_bundle_to_local_inner(vault, &bundle, &items, overwrite, true)?;
    let applied = apply_res["applied"].as_u64().unwrap_or(0);
    crate::desktop_hub::global_hub().send_event(&json!({
        "event": "sync.completed",
        "pulled": applied,
        "pushed": 0,
        "reconciled": true,
        "skillsSynced": if items.skills { 1 } else { 0 },
        "tasksMigrated": if items.tasks { 1 } else { 0 },
    }));
    Ok(json!({
        "ok": true,
        "path": raw_path,
        "strategy": if overwrite { "overwrite" } else { "merge" },
        "applied": applied,
        "localCounts": apply_res["localCounts"],
    }))
}

/// Background engine cycle invoked by `SyncEngine`:
/// - When `autoSync == false` (default Via mode): runs ONLY lightweight read-only detection
///   (if `autoDetect == true`) and emits `sync.detected` — NEVER mutating local or remote data!
/// - When `autoSync == true`: checks cross-account guardrail; if safe, runs lossless `merge()`.
pub fn run_background_via_cycle(
    vault: &SharedVault,
    client: &Arc<Mutex<MemoryClient>>,
) -> Result<(), EngineError> {
    let cfg = load_config(vault);
    let channel = cfg.active_channel.clone();
    if channel == "cloud" {
        let signed_in = client.lock().ok().is_some_and(|mut g| g.status().signed_in);
        if !signed_in {
            return Ok(());
        }
    } else if !cfg.webdav.enabled || cfg.webdav.url.trim().is_empty() {
        return Ok(());
    }

    if !cfg.auto_sync {
        if cfg.auto_detect {
            let det = detect(vault, client, &json!({ "channel": channel }))?;
            crate::desktop_hub::global_hub().send_event(&json!({
                "event": "sync.detected",
                "detection": det,
            }));
        }
        return Ok(());
    }

    // Auto-sync enabled: enforce cross-account safety guardrail on Official Cloud!
    if channel == "cloud" {
        let cur_acct = current_cloud_account_key(client).unwrap_or_default();
        if !cfg.bound_cloud_account.is_empty() && !cur_acct.is_empty() && cfg.bound_cloud_account != cur_acct {
            if cfg.auto_detect {
                let det = detect(vault, client, &json!({ "channel": "cloud" }))?;
                crate::desktop_hub::global_hub().send_event(&json!({
                    "event": "sync.detected",
                    "detection": det,
                }));
            }
            return Ok(());
        }
    }

    // Run lightweight detection first; only merge if there is actually a difference!
    let det = detect(vault, client, &json!({ "channel": channel }))?;
    if det["hasDiff"].as_bool() == Some(true) {
        let _ = merge(vault, client, &json!({ "channel": channel }))?;
        if let Ok(after) = detect(vault, client, &json!({ "channel": channel })) {
            crate::desktop_hub::global_hub().send_event(&json!({
                "event": "sync.detected",
                "detection": after,
            }));
        }
    } else if cfg.auto_detect {
        crate::desktop_hub::global_hub().send_event(&json!({
            "event": "sync.detected",
            "detection": det,
        }));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::crypto::SymmetricKey;
    use crate::vault::keys::KeySource;
    use crate::vault::Vault;
    use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicBool, Ordering};
    use tempfile::tempdir;

    fn test_vault_and_client() -> (tempfile::TempDir, SharedVault, Arc<Mutex<MemoryClient>>) {
        let dir = tempdir().unwrap();
        let vault: SharedVault = Arc::new(Vault::new(
            dir.path().join("vault-local.db"),
            KeySource::Ephemeral {
                key: SymmetricKey::random().unwrap(),
            },
        ));
        vault.unlock().unwrap();
        let mut client = MemoryClient::new();
        client.credentials = None;
        (dir, vault, Arc::new(Mutex::new(client)))
    }

    fn seed_bundle(
        memories: Vec<(&str, &str, i64)>,
        tasks: Vec<(&str, &str, i64)>,
        skills: Vec<(&str, &str, i64)>,
        agents: Vec<(&str, bool, i64)>,
    ) -> MipoSyncBundle {
        let mut b = MipoSyncBundle::default();
        for (id, body, ts) in memories {
            b.items.memory.push(json!({
                "id": id,
                "title": format!("Title {id}"),
                "body": body,
                "type": "knowledge",
                "updated_at": ts,
                "deleted": false,
                "revision": 1,
            }));
        }
        for (id, title, ts) in tasks {
            b.items.tasks.push(json!({
                "id": id,
                "title": title,
                "status": "pending",
                "updated_at": ts,
                "deleted": false,
            }));
        }
        for (name, desc, ts) in skills {
            b.items.skills.push(json!({
                "name": name,
                "description": desc,
                "updated_at": ts,
                "deleted": false,
            }));
        }
        for (name, enabled, ts) in agents {
            b.items.agents.push(json!({
                "id": name,
                "name": name,
                "enabled": enabled,
                "updated_at": ts,
                "deleted": false,
            }));
        }
        b
    }

    #[test]
    fn via_config_defaults_persistence_and_password_masking() {
        let (_dir, vault, client) = test_vault_and_client();
        let snap = get_config_snapshot(&vault, &client);
        assert_eq!(snap["config"]["autoSync"], false);
        assert_eq!(snap["config"]["autoDetect"], true);
        assert_eq!(snap["config"]["activeChannel"], "cloud");
        assert_eq!(snap["config"]["items"]["memory"], true);
        assert_eq!(snap["config"]["items"]["tasks"], true);
        assert_eq!(snap["config"]["items"]["skills"], true);
        assert_eq!(snap["config"]["items"]["agents"], true);
        assert_eq!(snap["config"]["webdav"]["hasPassword"], false);

        // Reject invalid URL scheme
        let err = update_config_from_params(
            &vault,
            &client,
            &json!({"webdav": {"url": "ftp://bad.example/dav"}}),
        )
        .unwrap_err();
        assert_eq!(err.code, "WEBDAV_URL_INVALID");

        // Save valid config including password, verify masking and preservation
        let updated = update_config_from_params(
            &vault,
            &client,
            &json!({
                "autoSync": true,
                "autoDetect": false,
                "activeChannel": "webdav",
                "items": {"tasks": false},
                "webdav": {
                    "enabled": true,
                    "url": "https://dav.example.com/dav/MIPO/",
                    "username": "alice",
                    "password": "super-secret-password",
                    "remoteFile": "custom-bundle.zip"
                }
            }),
        )
        .unwrap();
        assert_eq!(updated["config"]["autoSync"], true);
        assert_eq!(updated["config"]["autoDetect"], false);
        assert_eq!(updated["config"]["activeChannel"], "webdav");
        assert_eq!(updated["config"]["items"]["tasks"], false);
        assert_eq!(updated["config"]["items"]["memory"], true);
        assert_eq!(updated["config"]["webdav"]["hasPassword"], true);
        assert!(updated["config"]["webdav"].get("password").is_none());

        // Subsequent update omitting password keeps existing secret intact
        let _ = update_config_from_params(
            &vault,
            &client,
            &json!({"webdav": {"username": "alice2"}}),
        )
        .unwrap();
        let cfg = load_config(&vault);
        assert_eq!(cfg.webdav.username, "alice2");
        assert_eq!(cfg.webdav.password, "super-secret-password");

        // Explicit clearPassword wipes it
        let cleared = update_config_from_params(
            &vault,
            &client,
            &json!({"webdav": {"clearPassword": true}}),
        )
        .unwrap();
        assert_eq!(cleared["config"]["webdav"]["hasPassword"], false);
        assert!(load_config(&vault).webdav.password.is_empty());
    }

    #[test]
    fn bundle_export_zip_and_json_roundtrip_all_four_modules() {
        let (_dir, vault, _client) = test_vault_and_client();
        let initial = seed_bundle(
            vec![("m-1", "remember rust", 1000)],
            vec![("t-1", "nightly check", 2000)],
            vec![("skill-a", "deploy helper", 3000)],
            vec![("claude-code", true, 4000)],
        );
        apply_bundle_to_local(&vault, &initial, &ViaSyncItems::default(), false).unwrap();

        let exported = export_local_bundle(&vault, &ViaSyncItems::default()).unwrap();
        let counts = bundle_active_counts(&exported);
        assert_eq!(counts["memory"], 1);
        assert_eq!(counts["tasks"], 1);
        assert_eq!(counts["skills"], 1);
        assert_eq!(counts["agents"], 1);

        // ZIP roundtrip
        let zip_bytes = encode_bundle_zip(&exported).unwrap();
        assert!(zip_bytes.starts_with(b"PK"));
        let decoded_zip = decode_bundle_bytes(&zip_bytes).unwrap();
        assert_eq!(bundle_active_counts(&decoded_zip), counts);

        // JSON roundtrip
        let json_bytes = serde_json::to_vec(&exported).unwrap();
        let decoded_json = decode_bundle_bytes(&json_bytes).unwrap();
        assert_eq!(bundle_active_counts(&decoded_json), counts);
    }

    #[test]
    fn merge_bundles_newer_wins_preserves_unique_and_respects_unchecked() {
        let local = seed_bundle(
            vec![("m1", "local-old", 100), ("m2", "local-only", 200)],
            vec![("t1", "local-task", 150)],
            vec![("s1", "local-skill", 100)],
            vec![("cursor", true, 100)],
        );
        let remote = seed_bundle(
            vec![("m1", "remote-new", 300), ("m3", "remote-only", 250)],
            vec![("t2", "remote-task", 400)],
            vec![("s1", "remote-old-skill", 50)],
            vec![("codex", true, 200)],
        );
        let items = ViaSyncItems {
            memory: true,
            tasks: false, // unchecked: must keep remote untouched and report 0 changes
            skills: true,
            agents: true,
        };
        let (merged, stats) = merge_bundles(&local, &remote, &items);
        assert_eq!(merged.items.memory.len(), 3);
        let m1 = merged
            .items
            .memory
            .iter()
            .find(|v| v["id"] == "m1")
            .unwrap();
        assert_eq!(m1["body"], "remote-new");
        // Tasks unchecked => keeps remote list verbatim
        assert_eq!(merged.items.tasks.len(), 1);
        assert_eq!(merged.items.tasks[0]["id"], "t2");
        assert_eq!(stats["byType"]["tasks"]["pulled"], 0);
        assert_eq!(stats["byType"]["tasks"]["pushed"], 0);
        // Skill local was newer (100 > 50)
        assert_eq!(merged.items.skills[0]["description"], "local-skill");
        // Both agents preserved
        assert_eq!(merged.items.agents.len(), 2);
        assert_eq!(stats["byType"]["memory"]["pulled"], 2);
        assert_eq!(stats["byType"]["memory"]["pushed"], 1);
    }

    #[test]
    fn apply_bundle_merge_and_overwrite_with_cutoff() {
        let (_dir, vault, _client) = test_vault_and_client();
        let first = seed_bundle(
            vec![("m1", "one", 100), ("m2", "two", 200)],
            vec![("t1", "task-1", 100), ("t2", "task-2", 200)],
            vec![],
            vec![],
        );
        apply_bundle_to_local(&vault, &first, &ViaSyncItems::default(), false).unwrap();

        // Merge adds m3 & t3 without deleting m1/m2/t1/t2
        let second = seed_bundle(
            vec![("m3", "three", 300)],
            vec![("t3", "task-3", 300)],
            vec![],
            vec![],
        );
        apply_bundle_to_local(&vault, &second, &ViaSyncItems::default(), false).unwrap();
        let after_merge = bundle_active_counts(&export_local_bundle(&vault, &ViaSyncItems::default()).unwrap());
        assert_eq!(after_merge["memory"], 3);
        assert_eq!(after_merge["tasks"], 3);

        // Overwrite ONLY memory (tasks unchecked => tasks must stay at 3!)
        let third = seed_bundle(
            vec![("m4", "four-only", 400)],
            vec![("t4", "should-not-apply", 400)],
            vec![],
            vec![],
        );
        let only_memory = ViaSyncItems {
            memory: true,
            tasks: false,
            skills: false,
            agents: false,
        };
        apply_bundle_to_local(&vault, &third, &only_memory, true).unwrap();
        let after_overwrite = export_local_bundle(&vault, &ViaSyncItems::default()).unwrap();
        let counts = bundle_active_counts(&after_overwrite);
        assert_eq!(counts["memory"], 1);
        assert_eq!(after_overwrite.items.memory[0]["id"], "m4");
        assert_eq!(counts["tasks"], 3);

        // Overwrite cutoff timestamp must be persisted in vault metadata
        let cutoff = vault
            .with_store(|s| s.meta_get("via.sync.overwrite_cutoff_ms"))
            .unwrap()
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(0);
        assert!(cutoff > 0);
    }

    #[test]
    fn portable_export_and_import_file_zip_and_json() {
        let (dir_a, vault_a, _client_a) = test_vault_and_client();
        let (_dir_b, vault_b, _client_b) = test_vault_and_client();
        let seed = seed_bundle(
            vec![("m1", "portable-mem", 1000)],
            vec![("t1", "portable-task", 1000)],
            vec![("sk1", "portable-skill", 1000)],
            vec![("codex", true, 1000)],
        );
        apply_bundle_to_local(&vault_a, &seed, &ViaSyncItems::default(), false).unwrap();

        let zip_path = dir_a.path().join("backup.zip");
        let exp_zip = export_file(
            &vault_a,
            &json!({"path": zip_path.to_string_lossy(), "format": "zip"}),
        )
        .unwrap();
        assert_eq!(exp_zip["ok"], true);
        assert!(zip_path.is_file());

        let json_path = dir_a.path().join("backup.json");
        let exp_json = export_file(
            &vault_a,
            &json!({"path": json_path.to_string_lossy(), "format": "json"}),
        )
        .unwrap();
        assert_eq!(exp_json["ok"], true);
        assert!(json_path.is_file());

        // Import ZIP into fresh Vault B
        let imp = import_file(
            &vault_b,
            &json!({"path": zip_path.to_string_lossy(), "strategy": "merge"}),
        )
        .unwrap();
        assert_eq!(imp["ok"], true);
        assert_eq!(imp["localCounts"]["memory"], 1);
        assert_eq!(imp["localCounts"]["tasks"], 1);
        assert_eq!(imp["localCounts"]["skills"], 1);
        assert_eq!(imp["localCounts"]["agents"], 1);
    }

    /// Minimal real HTTP/WebDAV server in-process for end-to-end WebDAV testing.
    fn spawn_mock_webdav(expected_user: &str, expected_pass: &str) -> (String, Arc<AtomicBool>, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = stop.clone();
        let expected_auth = format!(
            "Basic {}",
            B64.encode(format!("{expected_user}:{expected_pass}"))
        );

        let handle = std::thread::spawn(move || {
            let mut stored: Option<(Vec<u8>, u64)> = None;
            let mut version = 0_u64;
            while !stop_bg.load(Ordering::SeqCst) {
                let Ok((mut stream, _)) = listener.accept() else {
                    std::thread::sleep(Duration::from_millis(10));
                    continue;
                };
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let mut buf = Vec::new();
                let header_end = loop {
                    let mut chunk = [0_u8; 4096];
                    let Ok(n) = stream.read(&mut chunk) else {
                        break None;
                    };
                    if n == 0 {
                        break None;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        break Some(pos + 4);
                    }
                };
                let Some(header_end) = header_end else {
                    continue;
                };
                let header_str = String::from_utf8_lossy(&buf[..header_end]).to_string();
                let first_line = header_str.lines().next().unwrap_or("");
                let mut parts = first_line.split_whitespace();
                let method = parts.next().unwrap_or("");
                let path = parts.next().unwrap_or("/");
                let get_hdr = |name: &str| {
                    header_str.lines().find_map(|line| {
                        line.split_once(':')
                            .filter(|(k, _)| k.eq_ignore_ascii_case(name))
                            .map(|(_, v)| v.trim().to_owned())
                    })
                };
                let content_len = get_hdr("content-length")
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(0);
                while buf.len() - header_end < content_len {
                    let mut chunk = [0_u8; 4096];
                    let Ok(n) = stream.read(&mut chunk) else {
                        break;
                    };
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                }
                let body = &buf[header_end..(header_end + content_len).min(buf.len())];

                if get_hdr("authorization").as_deref() != Some(expected_auth.as_str()) {
                    let _ = stream.write_all(
                        b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                    continue;
                }

                match method {
                    "PROPFIND" => {
                        let _ = stream.write_all(
                            b"HTTP/1.1 207 Multi-Status\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        );
                    }
                    "MKCOL" => {
                        let _ = stream.write_all(
                            b"HTTP/1.1 201 Created\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        );
                    }
                    "HEAD" => {
                        if path.ends_with(".zip") {
                            if let Some((ref data, ver)) = stored {
                                let resp = format!(
                                    "HTTP/1.1 200 OK\r\nETag: \"v{ver}\"\r\nLast-Modified: Mon, 08 Dec 2026 00:00:0{ver} GMT\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                    data.len()
                                );
                                let _ = stream.write_all(resp.as_bytes());
                            } else {
                                let _ = stream.write_all(
                                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                                );
                            }
                        } else {
                            let _ = stream.write_all(
                                b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                            );
                        }
                    }
                    "PUT" => {
                        version += 1;
                        stored = Some((body.to_vec(), version));
                        let resp = format!(
                            "HTTP/1.1 201 Created\r\nETag: \"v{version}\"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        );
                        let _ = stream.write_all(resp.as_bytes());
                    }
                    "GET" => {
                        if let Some((ref data, ver)) = stored {
                            let hdr = format!(
                                "HTTP/1.1 200 OK\r\nETag: \"v{ver}\"\r\nLast-Modified: Mon, 08 Dec 2026 00:00:0{ver} GMT\r\nContent-Type: application/zip\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                data.len()
                            );
                            let _ = stream.write_all(hdr.as_bytes());
                            let _ = stream.write_all(data);
                        } else {
                            let _ = stream.write_all(
                                b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                            );
                        }
                    }
                    _ => {
                        let _ = stream.write_all(
                            b"HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        );
                    }
                }
            }
        });
        (format!("http://{addr}/dav/MIPO"), stop, handle)
    }

    #[test]
    fn webdav_end_to_end_test_detect_backup_merge_and_restore() {
        let (base_url, stop, server_handle) = spawn_mock_webdav("alice", "secret-pass");
        let (_dir_a, vault_a, client_a) = test_vault_and_client();
        let (_dir_b, vault_b, client_b) = test_vault_and_client();

        // Wrong credentials fail cleanly
        let auth_err = test_webdav(
            &vault_a,
            &json!({"url": base_url, "username": "alice", "password": "wrong"}),
        )
        .unwrap_err();
        assert_eq!(auth_err.code, "WEBDAV_AUTH_FAILED");

        // Configure WebDAV on both devices (signed out of official cloud!)
        let wd_cfg = json!({
            "activeChannel": "webdav",
            "webdav": {
                "enabled": true,
                "url": base_url,
                "username": "alice",
                "password": "secret-pass",
                "remoteFile": "mipo-sync-bundle-v1.zip"
            }
        });
        update_config_from_params(&vault_a, &client_a, &wd_cfg).unwrap();
        update_config_from_params(&vault_b, &client_b, &wd_cfg).unwrap();

        // Connection test succeeds with no remote file yet
        let probe1 = test_webdav(&vault_a, &json!({})).unwrap();
        assert_eq!(probe1["ok"], true);
        assert_eq!(probe1["remoteExists"], false);

        // Seed Device A and detect -> local_only
        let seed_a = seed_bundle(
            vec![("m-a", "from device A", 1000)],
            vec![("t-a", "task A", 1000)],
            vec![("s-a", "skill A", 1000)],
            vec![("claude-code", true, 1000)],
        );
        apply_bundle_to_local(&vault_a, &seed_a, &ViaSyncItems::default(), false).unwrap();
        let det_a1 = detect(&vault_a, &client_a, &json!({"channel": "webdav"})).unwrap();
        assert_eq!(det_a1["hasDiff"], true);
        assert_eq!(det_a1["directionHint"], "local_only");

        // Device A backs up to WebDAV -> detect now reports in_sync
        let bak = backup(
            &vault_a,
            &client_a,
            &json!({"channel": "webdav", "strategy": "merge"}),
        )
        .unwrap();
        assert_eq!(bak["ok"], true);
        let det_a2 = detect(&vault_a, &client_a, &json!({"channel": "webdav"})).unwrap();
        assert_eq!(det_a2["hasDiff"], false);
        assert_eq!(det_a2["directionHint"], "in_sync");

        // Device B has its own local data -> detect reports not_synced_yet -> merge combines both!
        let seed_b = seed_bundle(
            vec![("m-b", "from device B", 2000)],
            vec![("t-b", "task B", 2000)],
            vec![],
            vec![],
        );
        apply_bundle_to_local(&vault_b, &seed_b, &ViaSyncItems::default(), false).unwrap();
        let det_b1 = detect(&vault_b, &client_b, &json!({"channel": "webdav"})).unwrap();
        assert_eq!(det_b1["hasDiff"], true);
        assert_eq!(det_b1["directionHint"], "not_synced_yet");

        let merged_b = merge(&vault_b, &client_b, &json!({"channel": "webdav"})).unwrap();
        assert_eq!(merged_b["ok"], true);
        assert_eq!(merged_b["localCounts"]["memory"], 2);
        assert_eq!(merged_b["localCounts"]["tasks"], 2);
        assert_eq!(merged_b["localCounts"]["skills"], 1);
        assert_eq!(merged_b["localCounts"]["agents"], 1);

        // Device A now detects remote_newer without mutating anything!
        let det_a3 = detect(&vault_a, &client_a, &json!({"channel": "webdav"})).unwrap();
        assert_eq!(det_a3["hasDiff"], true);
        assert_eq!(det_a3["directionHint"], "remote_newer");
        assert_eq!(det_a3["localCounts"]["memory"], 1);

        // Device A explicitly restores (merge) -> now has both A & B
        let rest_a = restore(
            &vault_a,
            &client_a,
            &json!({"channel": "webdav", "strategy": "merge"}),
        )
        .unwrap();
        assert_eq!(rest_a["ok"], true);
        assert_eq!(rest_a["localCounts"]["memory"], 2);
        assert_eq!(rest_a["localCounts"]["tasks"], 2);

        // Device A is now back in_sync
        let det_a4 = detect(&vault_a, &client_a, &json!({"channel": "webdav"})).unwrap();
        assert_eq!(det_a4["hasDiff"], false);
        assert_eq!(det_a4["directionHint"], "in_sync");

        stop.store(true, Ordering::SeqCst);
        let _ = server_handle.join();
    }

    #[test]
    fn cloud_via_sync_end_to_end_detect_backup_restore_and_merge_with_409_recovery() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::sync::atomic::{AtomicBool, Ordering};

        #[derive(Default)]
        struct MockCloud {
            devices: HashMap<String, String>,                  // device_id -> public_key
            sessions: HashMap<String, (String, Vec<Vec<u8>>)>, // session_id -> (file_id, chunks)
            files: HashMap<String, (Vec<u8>, String, i64)>,    // file_id -> (bytes, sha256, version)
            enroll_409_count: usize,
        }

        let state = Arc::new(Mutex::new(MockCloud::default()));
        // Pre-enroll Device B's base device_id with a stale/lost public key so Device B
        // hits a genuine 409 DEVICE_KEY_MISMATCH just like Windows/macOS upgraded vaults.
        state.lock().unwrap().devices.insert(
            "device-win-stale".to_owned(),
            "00".repeat(32),
        );

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let state_bg = Arc::clone(&state);

        let server_handle = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                        let mut raw = Vec::new();
                        let mut buf = [0_u8; 8192];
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
                        let header_text = String::from_utf8_lossy(&raw[..header_end]).into_owned();
                        let body = if header_end + 4 <= raw.len() {
                            raw[header_end + 4..].to_vec()
                        } else {
                            Vec::new()
                        };
                        let first = header_text.lines().next().unwrap_or("");
                        let mut parts = first.split_whitespace();
                        let method = parts.next().unwrap_or("");
                        let path = parts.next().unwrap_or("/");
                        let path_only = path.split('?').next().unwrap_or(path);

                        let mut st = state_bg.lock().unwrap();
                        let (status, ctype, extra_hdrs, resp_bytes): (&str, &str, String, Vec<u8>) =
                            match (method, path_only) {
                                ("POST", "/v1/devices/enroll") => {
                                    let v: Value =
                                        serde_json::from_slice(&body).unwrap_or_else(|_| json!({}));
                                    let did = v["device_id"].as_str().unwrap_or("").to_owned();
                                    let pk = v["public_key"].as_str().unwrap_or("").to_owned();
                                    match st.devices.get(&did) {
                                        Some(existing) if !existing.eq_ignore_ascii_case(&pk) => {
                                            st.enroll_409_count += 1;
                                            (
                                                "409 Conflict",
                                                "application/json",
                                                String::new(),
                                                json!({"error":{"code":"DEVICE_KEY_MISMATCH","message":"key mismatch"}})
                                                    .to_string()
                                                    .into_bytes(),
                                            )
                                        }
                                        _ => {
                                            st.devices.insert(did.clone(), pk);
                                            (
                                                "200 OK",
                                                "application/json",
                                                String::new(),
                                                json!({"enrolled":true,"device_id":did})
                                                    .to_string()
                                                    .into_bytes(),
                                            )
                                        }
                                    }
                                }
                                ("GET", "/v1/msync/parity") => (
                                    "200 OK",
                                    "application/json",
                                    String::new(),
                                    json!({"count":0,"fingerprint":"","server_seq":0})
                                        .to_string()
                                        .into_bytes(),
                                ),
                                ("GET", "/v1/msync/snapshot") => (
                                    "200 OK",
                                    "application/json",
                                    String::new(),
                                    json!({"server_seq":0,"objects":[],"has_more":false})
                                        .to_string()
                                        .into_bytes(),
                                ),
                                ("GET", "/v1/msync/files") => {
                                    let list: Vec<Value> = st
                                        .files
                                        .iter()
                                        .map(|(fid, (b, sha, ver))| {
                                            json!({
                                                "file_id": fid,
                                                "sha256": sha,
                                                "size_bytes": b.len(),
                                                "version": ver,
                                                "updated_at": now_ms(),
                                            })
                                        })
                                        .collect();
                                    (
                                        "200 OK",
                                        "application/json",
                                        String::new(),
                                        json!({"files": list}).to_string().into_bytes(),
                                    )
                                }
                                ("POST", "/v1/msync/files/init") => {
                                    let v: Value =
                                        serde_json::from_slice(&body).unwrap_or_else(|_| json!({}));
                                    let fid = v["file_id"].as_str().unwrap_or("").to_owned();
                                    let sz = v["size_bytes"].as_i64().unwrap_or(0).max(0);
                                    let cs = v["chunk_size"].as_i64().unwrap_or(1024 * 1024).max(1);
                                    let total = if sz == 0 { 1 } else { (sz + cs - 1) / cs };
                                    let sid = format!("fus_test_{}", st.sessions.len() + 1);
                                    st.sessions
                                        .insert(sid.clone(), (fid, vec![Vec::new(); total as usize]));
                                    (
                                        "200 OK",
                                        "application/json",
                                        String::new(),
                                        json!({
                                            "session_id": sid,
                                            "chunk_size": cs,
                                            "total_chunks": total,
                                            "uploaded_chunks": [],
                                        })
                                        .to_string()
                                        .into_bytes(),
                                    )
                                }
                                ("PUT", p) if p.starts_with("/v1/msync/files/") && p.contains("/chunks/") => {
                                    let rest = p.trim_start_matches("/v1/msync/files/");
                                    let (sid, idx_s) = rest.split_once("/chunks/").unwrap_or(("", "0"));
                                    let idx: usize = idx_s.parse().unwrap_or(0);
                                    if let Some((_, chunks)) = st.sessions.get_mut(sid)
                                        && idx < chunks.len()
                                    {
                                        chunks[idx] = body;
                                    }
                                    (
                                        "200 OK",
                                        "application/json",
                                        String::new(),
                                        json!({"ok":true}).to_string().into_bytes(),
                                    )
                                }
                                ("POST", p) if p.starts_with("/v1/msync/files/") && p.ends_with("/complete") => {
                                    let sid = p
                                        .trim_start_matches("/v1/msync/files/")
                                        .trim_end_matches("/complete");
                                    let (fid, chunks) =
                                        st.sessions.remove(sid).unwrap_or_default();
                                    let assembled: Vec<u8> =
                                        chunks.into_iter().flatten().collect();
                                    let sha = encode_hex(&Sha256::digest(&assembled));
                                    let next_ver = st
                                        .files
                                        .get(&fid)
                                        .map(|(_, _, v)| v + 1)
                                        .unwrap_or(1);
                                    let len = assembled.len();
                                    st.files.insert(fid.clone(), (assembled, sha.clone(), next_ver));
                                    (
                                        "200 OK",
                                        "application/json",
                                        String::new(),
                                        json!({
                                            "completed": true,
                                            "file_id": fid,
                                            "sha256": sha,
                                            "size_bytes": len,
                                            "version": next_ver,
                                        })
                                        .to_string()
                                        .into_bytes(),
                                    )
                                }
                                ("GET", p) if p.starts_with("/v1/msync/files/") => {
                                    let fid = p.trim_start_matches("/v1/msync/files/");
                                    if let Some((bytes, sha, ver)) = st.files.get(fid) {
                                        (
                                            "200 OK",
                                            "application/zip",
                                            format!("X-Mipo-File-Sha256: {sha}\r\nX-Mipo-File-Version: {ver}\r\n"),
                                            bytes.clone(),
                                        )
                                    } else {
                                        (
                                            "404 Not Found",
                                            "application/json",
                                            String::new(),
                                            json!({"error":{"code":"NOT_FOUND","message":"file not found"}})
                                                .to_string()
                                                .into_bytes(),
                                        )
                                    }
                                }
                                _ => (
                                    "404 Not Found",
                                    "application/json",
                                    String::new(),
                                    json!({"error":{"code":"NOT_FOUND","message":"route not found"}})
                                        .to_string()
                                        .into_bytes(),
                                ),
                            };
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\n{extra_hdrs}Content-Length: {}\r\nConnection: close\r\n\r\n",
                            resp_bytes.len()
                        );
                        let _ = stream.write_all(resp.as_bytes());
                        let _ = stream.write_all(&resp_bytes);
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });

        let server_url = format!("http://{addr}");
        let (_dir_a, vault_a, client_a) = test_vault_and_client();
        let (_dir_b, vault_b, client_b) = test_vault_and_client();
        client_a.lock().unwrap().set_test_cloud_credentials(&server_url, 6, "tok-mac", "device-mac-ok");
        client_b.lock().unwrap().set_test_cloud_credentials(&server_url, 6, "tok-win", "device-win-stale");

        // 1. Device A seeds local data (memories, tasks, skills, agents), detects `local_only`,
        //    and clicks "备份到云端" (backup merge).
        let seed_a = seed_bundle(
            vec![("m-1", "macOS memory 1", 1000), ("m-2", "macOS memory 2", 1100)],
            vec![("t-1", "macOS task 1", 1000)],
            vec![("s-1", "macOS skill 1", 1000)],
            vec![("codex", true, 1000)],
        );
        apply_bundle_to_local(&vault_a, &seed_a, &ViaSyncItems::default(), false).unwrap();

        let det_a1 = detect(&vault_a, &client_a, &json!({"channel": "cloud"})).unwrap();
        assert_eq!(det_a1["directionHint"], "local_only");
        assert_eq!(det_a1["remoteHasBundle"], false);

        let bak_a = backup(
            &vault_a,
            &client_a,
            &json!({"channel": "cloud", "strategy": "merge"}),
        )
        .unwrap();
        assert_eq!(bak_a["ok"], true);
        assert_eq!(bak_a["version"], 1);

        let det_a2 = detect(&vault_a, &client_a, &json!({"channel": "cloud"})).unwrap();
        assert_eq!(det_a2["directionHint"], "in_sync");
        assert_eq!(det_a2["remoteHasBundle"], true);

        // 2. Device B (Windows with stale 409 DEVICE_KEY_MISMATCH) clicks "重新检测" & "从云端恢复"!
        //    Must self-heal 409 automatically and restore ALL 4 modules from cloud!
        crate::sync::clear_enrollment_cache();
        let det_b1 = detect(&vault_b, &client_b, &json!({"channel": "cloud"})).unwrap();
        assert_eq!(det_b1["directionHint"], "remote_only");
        assert_eq!(det_b1["remoteHasBundle"], true);
        assert!(
            state.lock().unwrap().enroll_409_count >= 1,
            "Device B must have encountered and self-healed 409 DEVICE_KEY_MISMATCH"
        );

        let rest_b = restore(
            &vault_b,
            &client_b,
            &json!({"channel": "cloud", "strategy": "merge"}),
        )
        .unwrap();
        assert_eq!(rest_b["ok"], true);
        assert_eq!(rest_b["localCounts"]["memory"], 2);
        assert_eq!(rest_b["localCounts"]["tasks"], 1);
        assert_eq!(rest_b["localCounts"]["skills"], 1);
        assert_eq!(rest_b["localCounts"]["agents"], 1);

        // 3. Device B adds a new memory & task locally, then clicks "立即双向合并" (merge).
        let extra_b = seed_bundle(
            vec![("m-3", "Windows memory 3", 2000)],
            vec![("t-2", "Windows task 2", 2000)],
            vec![],
            vec![],
        );
        apply_bundle_to_local(&vault_b, &extra_b, &ViaSyncItems::default(), false).unwrap();

        let merged_b = merge(&vault_b, &client_b, &json!({"channel": "cloud"})).unwrap();
        assert_eq!(merged_b["ok"], true);
        assert_eq!(merged_b["version"], 2);
        assert_eq!(merged_b["localCounts"]["memory"], 3);
        assert_eq!(merged_b["localCounts"]["tasks"], 2);

        // 4. Device A detects `remote_newer`, then clicks "立即双向合并" -> pulls m-3 & t-2!
        let det_a3 = detect(&vault_a, &client_a, &json!({"channel": "cloud"})).unwrap();
        assert_eq!(det_a3["directionHint"], "remote_newer");

        let merged_a = merge(&vault_a, &client_a, &json!({"channel": "cloud"})).unwrap();
        assert_eq!(merged_a["ok"], true);
        assert_eq!(merged_a["pulled"], 2);
        assert_eq!(merged_a["localCounts"]["memory"], 3);
        assert_eq!(merged_a["localCounts"]["tasks"], 2);
        assert_eq!(merged_a["localCounts"]["skills"], 1);
        assert_eq!(merged_a["localCounts"]["agents"], 1);

        // 5. Device A is now back `in_sync`!
        let det_a4 = detect(&vault_a, &client_a, &json!({"channel": "cloud"})).unwrap();
        assert_eq!(det_a4["directionHint"], "in_sync");
        assert_eq!(det_a4["hasDiff"], false);

        stop.store(true, Ordering::SeqCst);
        let _ = server_handle.join();
    }

    #[test]
    fn restore_revives_tombstoned_categories_and_local_filters_match_all_tabs() {
        let (dir, vault, _client) = test_vault_and_client();

        // Pre-populate stale newer tombstones for experience & workflow in local vault.
        let stale_tomb = MipoSyncBundle {
            items: BundleItems {
                memory: vec![
                    json!({
                        "id": "exp-1",
                        "kind": "experience",
                        "title": "Stale tombstone",
                        "body": "deleted earlier",
                        "deleted": true,
                        "updated_at": 9_000,
                    }),
                    json!({
                        "id": "wf-1",
                        "kind": "handoff",
                        "title": "Stale workflow tombstone",
                        "body": "deleted earlier",
                        "deleted": true,
                        "updated_at": 9_000,
                    }),
                ],
                ..BundleItems::default()
            },
            ..MipoSyncBundle::default()
        };
        apply_bundle_to_local(&vault, &stale_tomb, &ViaSyncItems::default(), false).unwrap();

        // Build a backup file with all categories (older timestamp 5000 than stale tombstone 9000).
        let backup_bundle = MipoSyncBundle {
            items: BundleItems {
                memory: vec![
                    json!({
                        "id": "exp-1",
                        "kind": "experience",
                        "project": "sample-project",
                        "title": "Experience lesson",
                        "body": "Always force-refresh graph after restore",
                        "status": "active",
                        "verification": "verified",
                        "source_agent": "antigravity",
                        "updated_at": 5_000,
                    }),
                    json!({
                        "id": "know-1",
                        "kind": "preference",
                        "project": "sample-project",
                        "title": "Pure knowledge without anchors",
                        "body": "Keep replies concise",
                        "anchors": {},
                        "status": "active",
                        "verification": "verified",
                        "source_agent": "Claude Code",
                        "updated_at": 5_000,
                    }),
                    json!({
                        "id": "evid-1",
                        "kind": "decision",
                        "project": "sample-project",
                        "title": "Anchored evidence decision",
                        "body": "Anchor device keys in vault-local.db",
                        "anchors": { "files": ["frontend-qt/service/src/sync/mod.rs"] },
                        "status": "active",
                        "verification": "verified",
                        "source_agent": "antigravity",
                        "updated_at": 5_000,
                    }),
                    json!({
                        "id": "wf-1",
                        "kind": "handoff",
                        "project": "sample-project",
                        "title": "Workflow handoff",
                        "body": "Continue release v4.0.6",
                        "status": "active",
                        "verification": "verified",
                        "source_agent": "antigravity",
                        "updated_at": 5_000,
                    }),
                    json!({
                        "id": "trans-1",
                        "kind": "fact",
                        "project": "sample-project",
                        "title": "待翻译记录",
                        "body": "需要翻译为英文",
                        "status": "needs_english",
                        "verification": "candidate",
                        "source_agent": "mipo",
                        "updated_at": 5_000,
                    }),
                    json!({
                        "id": "trash-1",
                        "kind": "experience",
                        "project": "sample-project",
                        "title": "Trashed record",
                        "body": "In trash",
                        "deleted": true,
                        "status": "active",
                        "verification": "verified",
                        "updated_at": 5_000,
                    }),
                ],
                ..BundleItems::default()
            },
            ..MipoSyncBundle::default()
        };
        let zip_path = dir.path().join("backup-test.zip");
        std::fs::write(&zip_path, encode_bundle_zip(&backup_bundle).unwrap()).unwrap();

        // Explicit import/restore MUST revive tombstoned active records even when local tombstone ts is newer.
        let imported = import_file(
            &vault,
            &json!({ "path": zip_path.display().to_string(), "strategy": "merge" }),
        )
        .unwrap();
        assert_eq!(imported["ok"], true);

        let overview = crate::sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "mipo",
            "center.overview",
            &json!({}),
            true,
        )
        .unwrap()
        .unwrap();
        let kind_active = |k: &str| -> i64 {
            overview["kinds"]
                .as_array()
                .unwrap()
                .iter()
                .find(|it| it["kind"].as_str() == Some(k))
                .and_then(|it| it["active"].as_i64())
                .unwrap_or(0)
        };
        assert_eq!(kind_active("experience"), 1, "experience must be revived");
        assert_eq!(kind_active("preference"), 1, "knowledge preference must be active");
        assert_eq!(kind_active("decision"), 1, "anchored decision must be active");
        assert_eq!(kind_active("handoff"), 1, "workflow handoff must be revived");

        // 1. Experience tab
        let exp_list = crate::sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "mipo",
            "memory.list",
            &json!({"kind": "experience", "limit": 20, "offset": 0}),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(exp_list["total"], 1);
        assert_eq!(exp_list["records"][0]["id"], "exp-1");

        // 2. Knowledge tab (has_anchors: false)
        let know_list = crate::sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "mipo",
            "memory.list",
            &json!({"kind": ["preference", "fact", "decision"], "has_anchors": false, "limit": 20, "offset": 0}),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(know_list["total"], 1);
        assert_eq!(know_list["records"][0]["id"], "know-1");

        // 3. Evidence tab (has_anchors: true)
        let evid_list = crate::sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "mipo",
            "memory.list",
            &json!({"kind": ["preference", "fact", "decision"], "has_anchors": true, "limit": 20, "offset": 0}),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(evid_list["total"], 1);
        assert_eq!(evid_list["records"][0]["id"], "evid-1");

        // 4. Pending translation tab (status: needs_english)
        let trans_list = crate::sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "mipo",
            "memory.list",
            &json!({"status": "needs_english", "limit": 20, "offset": 0}),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(trans_list["total"], 1);
        assert_eq!(trans_list["records"][0]["id"], "trans-1");

        // 5. Trash tab (deleted: true)
        let trash_list = crate::sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "mipo",
            "memory.list",
            &json!({"deleted": true, "limit": 20, "offset": 0}),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(trash_list["total"], 1);
        assert_eq!(trash_list["records"][0]["id"], "trash-1");
        assert!(trash_list["records"][0]["deleted_at"].as_i64().is_some());

        // 6. Case-insensitive canonical source_agent filter ("claude-code" matches "Claude Code")
        let agent_list = crate::sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "mipo",
            "memory.list",
            &json!({"source_agent": "claude-code", "limit": 20, "offset": 0}),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(agent_list["total"], 1);
        assert_eq!(agent_list["records"][0]["id"], "know-1");
    }

    #[test]
    fn single_corrupted_memory_row_does_not_hide_remaining_memories() {
        let dir = tempdir().unwrap();
        let master = SymmetricKey::random().unwrap();
        let local_vault: SharedVault = Arc::new(Vault::new(
            dir.path().join("vault-local.db"),
            KeySource::Ephemeral { key: master.clone() },
        ));
        local_vault.unlock().unwrap();
        let acct_vault: SharedVault = Arc::new(Vault::new(
            dir.path().join("vault-acct-official-6.db"),
            KeySource::Ephemeral { key: master },
        ));
        acct_vault.unlock().unwrap();

        let seed = MipoSyncBundle {
            items: BundleItems {
                memory: vec![
                    json!({"id": "m-exp", "kind": "experience", "title": "Exp", "body": "Good exp", "updated_at": 1000}),
                    json!({"id": "m-wf", "kind": "handoff", "title": "WF", "body": "Good wf", "updated_at": 1000}),
                    json!({"id": "m-dec", "kind": "decision", "title": "Dec", "body": "Good dec", "updated_at": 1000}),
                ],
                ..BundleItems::default()
            },
            ..MipoSyncBundle::default()
        };
        apply_bundle_to_local(&acct_vault, &seed, &ViaSyncItems::default(), false).unwrap();

        // Corrupt a single unrelated row directly in vault-local.db.
        local_vault
            .with_store(|store| {
                store.upsert_local_memory_record(
                    "local",
                    "m-corrupt",
                    false,
                    Some("mipo"),
                    Some(b"not-valid-aead-ciphertext"),
                    Some(b"not-valid-aead-meta"),
                    Some("mipo/vault/v1/content|account=local|record=m-corrupt|schema=1"),
                    Some("mipo/vault/v1/meta|account=local|record=m-corrupt|schema=1"),
                )?;
                Ok(())
            })
            .unwrap();

        let listed = crate::sync::local_ops::local_memory_list(&acct_vault, "6", false).unwrap();
        assert_eq!(listed.len(), 3, "one corrupted row must never hide the other valid memories");
        let ids: std::collections::HashSet<&str> = listed
            .iter()
            .filter_map(|v| v["id"].as_str())
            .collect();
        assert!(ids.contains("m-exp"));
        assert!(ids.contains("m-wf"));
        assert!(ids.contains("m-dec"));
    }

    #[test]
    fn merge_bundles_counts_local_newer_as_pushed_and_zero_for_identical_or_remote_only() {
        let items = ViaSyncItems::default();
        let remote = MipoSyncBundle {
            items: BundleItems {
                memory: vec![
                    json!({"id": "m1", "title": "Same", "body": "Body", "updated_at": 2000}),
                    json!({"id": "m2", "title": "RemoteNewer", "body": "New", "updated_at": 3000}),
                ],
                ..BundleItems::default()
            },
            ..MipoSyncBundle::default()
        };
        let local_behind = MipoSyncBundle {
            items: BundleItems {
                memory: vec![
                    json!({"id": "m1", "title": "Same", "body": "Body", "updated_at": 2000}),
                    json!({"id": "m2", "title": "OldLocal", "body": "Old", "updated_at": 1000}),
                ],
                ..BundleItems::default()
            },
            ..MipoSyncBundle::default()
        };
        let (_, stats_behind) = merge_bundles(&local_behind, &remote, &items);
        assert_eq!(stats_behind["pulled"], 1);
        assert_eq!(stats_behind["pushed"], 0, "pulling remote changes without local edits must have pushed == 0");

        let local_ahead = MipoSyncBundle {
            items: BundleItems {
                memory: vec![
                    json!({"id": "m1", "title": "EditedLocally", "body": "Edited", "updated_at": 5000}),
                    json!({"id": "m2", "title": "RemoteNewer", "body": "New", "updated_at": 3000}),
                ],
                ..BundleItems::default()
            },
            ..MipoSyncBundle::default()
        };
        let (_, stats_ahead) = merge_bundles(&local_ahead, &remote, &items);
        assert_eq!(stats_ahead["pulled"], 0);
        assert_eq!(stats_ahead["pushed"], 1, "local_ts > remote_ts must be counted as pushed");
    }
}
