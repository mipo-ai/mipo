//! Default-deny per-app capability grants & tokens for MAPS v3 Platform SDK.

use crate::error::HostError;
use rand_core::{OsRng, RngCore};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

pub const ALL_SDK_PERMISSIONS: &[&str] = &[
    "memory.read",
    "memory.write",
    "memory.delete",
    "agent.invoke",
    "skills.read",
    "mcp.invoke",
    "mcp.register_tools",
    "storage.local",
    "sync.app_data",
    "files.app_data",
    "files.user_selected",
    "network.access",
    "process.spawn",
    "events.subscribe",
    "events.publish",
    "notifications.send",
    "secrets.app",
];

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct MemoryScopes {
    #[serde(default)]
    pub projects: Vec<String>,
    #[serde(default)]
    pub kinds: Vec<String>,
}

impl MemoryScopes {
    pub fn allows_record(&self, project: &str, kind: &str) -> bool {
        let project_ok = self.projects.is_empty()
            || self
                .projects
                .iter()
                .any(|p| p == "*" || p.eq_ignore_ascii_case(project));
        let kind_ok = self.kinds.is_empty()
            || self
                .kinds
                .iter()
                .any(|k| k == "*" || k.eq_ignore_ascii_case(kind));
        project_ok && kind_ok
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct AppGrant {
    pub token: String,
    #[serde(default)]
    pub permissions: BTreeMap<String, bool>,
    #[serde(default)]
    pub memory_scopes: MemoryScopes,
    #[serde(default)]
    pub updated_at: u128,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct GrantStore {
    #[serde(default = "default_schema")]
    pub schema: u32,
    #[serde(default)]
    pub apps: BTreeMap<String, AppGrant>,
}

fn default_schema() -> u32 {
    1
}

pub fn valid_app_id(app_id: &str) -> bool {
    !app_id.is_empty()
        && app_id.len() <= 64
        && !app_id.contains("..")
        && app_id.as_bytes()[0].is_ascii_alphanumeric()
        && app_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

pub fn is_known_permission(permission: &str) -> bool {
    ALL_SDK_PERMISSIONS.contains(&permission)
}

pub fn grants_file_path(data_root: &Path) -> PathBuf {
    data_root.join("platform").join("app-grants.json")
}

pub fn load_grants(data_root: &Path) -> GrantStore {
    let path = grants_file_path(data_root);
    let Ok(bytes) = fs::read(path) else {
        return GrantStore {
            schema: 1,
            apps: BTreeMap::new(),
        };
    };
    serde_json::from_slice(&bytes).unwrap_or_else(|_| GrantStore {
        schema: 1,
        apps: BTreeMap::new(),
    })
}

pub fn save_grants(data_root: &Path, store: &GrantStore) -> Result<(), HostError> {
    let path = grants_file_path(data_root);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|_| {
            HostError::new("PLATFORM_STORAGE", "Could not create platform directory")
        })?;
        restrict_dir_0700(parent);
    }
    let payload = serde_json::to_vec_pretty(store).map_err(|_| {
        HostError::new("PLATFORM_STORAGE", "Could not serialize app grant store")
    })?;
    let tmp = path.with_extension(format!("tmp.{}", random_hex(8)));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .map_err(|_| HostError::new("PLATFORM_STORAGE", "Could not open grant temp file"))?;
    file.write_all(&payload)
        .and_then(|()| file.sync_all())
        .map_err(|_| HostError::new("PLATFORM_STORAGE", "Could not write grant temp file"))?;
    drop(file);
    restrict_file_0600(&tmp);
    fs::rename(&tmp, &path).map_err(|_| {
        let _ = fs::remove_file(&tmp);
        HostError::new("PLATFORM_STORAGE", "Could not commit app grants")
    })
}

/// Ensure an app has a registered capability token & default-deny grant record.
/// Cross-platform capabilities (`memory.*`, `agent.*`, `mcp.*`, `secrets.*`, `sync.*`,
/// `network.*`, `notifications.*`) ALWAYS default to `false` (default-deny).
pub fn ensure_app_grant(data_root: &Path, app_id: &str) -> Result<AppGrant, HostError> {
    if !valid_app_id(app_id) {
        return Err(HostError::new("INVALID_APP_ID", "Invalid application id"));
    }
    let mut store = load_grants(data_root);
    if let Some(existing) = store.apps.get(app_id)
        && existing.token.len() >= 32
    {
        return Ok(existing.clone());
    }
    let mut perms = BTreeMap::new();
    for &key in ALL_SDK_PERMISSIONS {
        let safe_local_default = matches!(key, "storage.local" | "files.app_data" | "events.subscribe");
        perms.insert(key.to_owned(), safe_local_default);
    }
    let grant = AppGrant {
        token: random_hex(32),
        permissions: perms,
        memory_scopes: MemoryScopes::default(),
        updated_at: now_ms(),
    };
    store.apps.insert(app_id.to_owned(), grant.clone());
    save_grants(data_root, &store)?;
    Ok(grant)
}

pub fn set_app_permissions(
    data_root: &Path,
    app_id: &str,
    updates: &BTreeMap<String, bool>,
    memory_scopes: Option<MemoryScopes>,
) -> Result<AppGrant, HostError> {
    if !valid_app_id(app_id) {
        return Err(HostError::new("INVALID_APP_ID", "Invalid application id"));
    }
    for key in updates.keys() {
        if !is_known_permission(key) {
            return Err(HostError::new(
                "INVALID_PERMISSION",
                format!("Unknown SDK permission: {key}"),
            ));
        }
    }
    let _ = ensure_app_grant(data_root, app_id)?;
    let mut store = load_grants(data_root);
    let entry = store
        .apps
        .get_mut(app_id)
        .ok_or_else(|| HostError::new("APP_NOT_FOUND", "App grant record missing"))?;
    for (key, value) in updates {
        entry.permissions.insert(key.clone(), *value);
    }
    if let Some(scopes) = memory_scopes {
        entry.memory_scopes = scopes;
    }
    entry.updated_at = now_ms();
    let updated = entry.clone();
    save_grants(data_root, &store)?;
    Ok(updated)
}

pub fn revoke_app_grant(data_root: &Path, app_id: &str) -> Result<bool, HostError> {
    if !valid_app_id(app_id) {
        return Err(HostError::new("INVALID_APP_ID", "Invalid application id"));
    }
    let mut store = load_grants(data_root);
    let removed = store.apps.remove(app_id).is_some();
    if removed {
        save_grants(data_root, &store)?;
    }
    Ok(removed)
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub fn authenticate(data_root: &Path, app_id: &str, token: &str) -> Option<AppGrant> {
    if !valid_app_id(app_id) || token.len() < 32 {
        return None;
    }
    let store = load_grants(data_root);
    let grant = store.apps.get(app_id)?;
    if ct_eq(grant.token.as_bytes(), token.as_bytes()) {
        Some(grant.clone())
    } else {
        None
    }
}

pub fn has_permission(grant: &AppGrant, permission: &str) -> bool {
    grant.permissions.get(permission).copied().unwrap_or(false)
}

pub fn grant_summary_json(app_id: &str, grant: &AppGrant, include_token: bool) -> Value {
    let mut obj = json!({
        "appId": app_id,
        "permissions": grant.permissions,
        "memoryScopes": grant.memory_scopes,
        "updatedAt": grant.updated_at,
    });
    if include_token {
        obj["token"] = json!(grant.token);
    }
    obj
}

pub fn random_hex(num_bytes: usize) -> String {
    let mut buf = vec![0u8; num_bytes];
    OsRng.fill_bytes(&mut buf);
    let mut out = String::with_capacity(num_bytes * 2);
    for b in buf {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

pub fn now_ms() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

#[cfg(unix)]
pub fn restrict_file_0600(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
pub fn restrict_file_0600(_path: &Path) {}

#[cfg(unix)]
pub fn restrict_dir_0700(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o700));
}

#[cfg(not(unix))]
pub fn restrict_dir_0700(_path: &Path) {}
