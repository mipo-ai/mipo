use crate::error::HostError;
use aes_gcm::{Aes256Gcm, KeyInit, aead::AeadInPlace, aead::generic_array::GenericArray};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
#[cfg(not(target_os = "macos"))]
use keyring::{Entry, Error as KeyringError};
use rand_core::{OsRng, RngCore};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
#[cfg(not(target_os = "macos"))]
use std::sync::{Mutex, OnceLock};

#[cfg(not(target_os = "macos"))]
const SERVICE: &str = "mipo-qt-memory";
#[cfg(not(target_os = "macos"))]
const USERNAME: &str = "current-account";
const SHARED_CREDENTIALS: &str = "credentials.json";
const LOCAL_MAGIC: &[u8] = b"MIPO1";

fn default_avatar() -> String {
    "person".to_owned()
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct AccountInfo {
    pub id: i64,
    pub username: String,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default = "default_avatar")]
    pub avatar: String,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub super_admin: bool,
    #[serde(default)]
    pub allow_custom_server: bool,
    #[serde(default)]
    pub allow_app_market: bool,
    #[serde(default)]
    pub allow_skill_market: bool,
    #[serde(default)]
    pub allow_major_upgrade: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Credentials {
    pub server: String,
    pub session_token: String,
    pub memory_token: String,
    pub key_id: String,
    pub key: String,
    pub account: AccountInfo,
    pub expires_at: i64,
}

#[derive(Debug, Deserialize)]
struct SharedCredentials {
    server: String,
    token: String,
    key_id: String,
    key: String,
    account: SharedAccount,
}

#[derive(Debug, Deserialize)]
struct SharedAccount {
    id: i64,
    username: String,
    #[serde(default)]
    email: Option<String>,
    #[serde(default = "default_avatar")]
    avatar: String,
}

#[cfg(not(target_os = "macos"))]
#[derive(Default)]
struct KeyringState {
    available: Option<bool>,
    last_probe: Option<std::time::Instant>,
    retry_backoff_secs: u64,
    credentials: Option<Credentials>,
}

#[cfg(not(target_os = "macos"))]
static KEYRING_STATE: OnceLock<Mutex<KeyringState>> = OnceLock::new();

#[cfg(not(target_os = "macos"))]
fn state() -> &'static Mutex<KeyringState> {
    KEYRING_STATE.get_or_init(|| Mutex::new(KeyringState::default()))
}

#[cfg(not(target_os = "macos"))]
fn entry() -> Result<Entry, HostError> {
    Entry::new(SERVICE, USERNAME).map_err(|_| {
        HostError::new(
            "KEYRING_UNAVAILABLE",
            "The system credential store is unavailable",
        )
    })
}

#[cfg(not(target_os = "macos"))]
fn should_probe_keyring(state: &KeyringState, force: bool) -> bool {
    match state.available {
        None => true,
        Some(true) => false,
        Some(false) => {
            if force {
                return true;
            }
            let backoff = state.retry_backoff_secs.clamp(2, 15);
            state
                .last_probe
                .is_none_or(|ts| ts.elapsed() >= std::time::Duration::from_secs(backoff))
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn probe_keyring_locked(state: &mut KeyringState) {
    state.last_probe = Some(std::time::Instant::now());
    let Ok(entry) = entry() else {
        state.available = Some(false);
        state.retry_backoff_secs = match state.retry_backoff_secs {
            0 => 2,
            2 => 5,
            _ => 15,
        };
        return;
    };
    match entry.get_password() {
        Ok(value) => {
            state.available = Some(true);
            state.retry_backoff_secs = 0;
            state.credentials = serde_json::from_str(&value).ok();
        }
        Err(KeyringError::NoEntry) => {
            state.available = Some(true);
            state.retry_backoff_secs = 0;
        }
        Err(_) => {
            state.available = Some(false);
            state.retry_backoff_secs = match state.retry_backoff_secs {
                0 => 2,
                2 => 5,
                _ => 15,
            };
        }
    }
}

#[cfg(not(target_os = "macos"))]
pub fn load() -> Option<Credentials> {
    let mut state = state()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if should_probe_keyring(&state, false) {
        probe_keyring_locked(&mut state);
    }
    state.credentials.clone()
}

#[cfg(not(target_os = "macos"))]
pub fn save(credentials: &Credentials) -> bool {
    let mut state = state()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if should_probe_keyring(&state, state.available != Some(true)) {
        probe_keyring_locked(&mut state);
    }
    if state.available != Some(true) {
        return false;
    }
    let Ok(value) = serde_json::to_string(credentials) else {
        return false;
    };
    let Ok(entry) = entry() else {
        state.available = Some(false);
        state.last_probe = Some(std::time::Instant::now());
        return false;
    };
    match entry.set_password(&value) {
        Ok(()) => {
            state.credentials = Some(credentials.clone());
            true
        }
        Err(_) => {
            state.available = Some(false);
            state.last_probe = Some(std::time::Instant::now());
            false
        }
    }
}

#[cfg(not(target_os = "macos"))]
pub fn clear() {
    let mut state = state()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if should_probe_keyring(&state, state.available != Some(true)) {
        probe_keyring_locked(&mut state);
    }
    if state.available != Some(true) || state.credentials.is_none() {
        return;
    }
    let Ok(entry) = entry() else {
        state.available = Some(false);
        state.last_probe = Some(std::time::Instant::now());
        return;
    };
    match entry.delete_credential() {
        Ok(()) | Err(KeyringError::NoEntry) => state.credentials = None,
        Err(_) => {
            state.available = Some(false);
            state.last_probe = Some(std::time::Instant::now());
        }
    }
}

#[cfg(target_os = "macos")]
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct SealedMemory {
    id: i64,
    memory_token: String,
    key_id: String,
    key: String,
}

#[cfg(target_os = "macos")]
const ACCOUNT_FILE_DOMAIN: &[u8] = b"mipo-account-session-v2\0";

#[cfg(target_os = "macos")]
pub fn load() -> Option<Credentials> {
    let path = account_file();
    let raw = fs::read_to_string(&path).ok()?;
    let needs_reseal = crate::hardening::needs_reseal(&raw);
    let value = if crate::hardening::is_sealed_envelope(&raw) {
        let plain = crate::hardening::open_hardware_bound(ACCOUNT_FILE_DOMAIN, &raw).ok()?;
        String::from_utf8(plain.to_vec()).ok()?
    } else {
        raw
    };
    if needs_reseal
        && let Ok(resealed) = crate::hardening::seal_hardware_bound(ACCOUNT_FILE_DOMAIN, value.as_bytes())
    {
        let tmp = path.with_extension("json.tmp");
        if fs::write(&tmp, resealed.as_bytes()).is_ok() {
            restrict_file(&tmp);
            let _ = fs::rename(&tmp, &path);
            restrict_file(&path);
        }
    }
    let parsed = serde_json::from_str::<BrowserAccount>(&value).ok()?;
    let session = parsed.session?;
    let token = open_local(&session.token)?;
    let sealed_memory = session
        .memory
        .as_deref()
        .and_then(open_local)
        .and_then(|raw| serde_json::from_str::<SealedMemory>(&raw).ok())
        .filter(|value| {
            value.memory_token.starts_with("mm_")
                && !value.key_id.trim().is_empty()
                && !value.key.trim().is_empty()
        });
    let migrated_shared = if sealed_memory.is_none() {
        load_shared().filter(|value| {
            value.server == parsed.server_url
                && account_identity_matches(
                    value.account.id,
                    value.account.email.as_deref(),
                    0,
                    session.email.as_deref(),
                )
        })
    } else {
        None
    };
    let (memory_token, key_id, key, account_id) = if let Some(mem) = sealed_memory {
        (mem.memory_token, mem.key_id, mem.key, mem.id)
    } else if let Some(shared) = migrated_shared {
        (
            shared.memory_token,
            shared.key_id,
            shared.key,
            shared.account.id,
        )
    } else {
        (String::new(), String::new(), String::new(), 0)
    };
    Some(Credentials {
        server: parsed.server_url,
        session_token: token,
        memory_token,
        key_id,
        key,
        account: AccountInfo {
            id: account_id,
            username: session.username,
            email: session.email,
            avatar: session.avatar,
            display_name: session.display_name,
            role: session.role,
            super_admin: session.super_admin,
            allow_custom_server: session.allow_custom_server,
            allow_app_market: session.allow_app_market,
            allow_skill_market: session.allow_skill_market,
            allow_major_upgrade: session.allow_major_upgrade,
        },
        expires_at: session.expires_at,
    })
}

#[cfg(target_os = "macos")]
pub fn save(credentials: &Credentials) -> bool {
    let Ok(token) = seal_local(&credentials.session_token) else {
        return false;
    };
    let sealed_memory = if !credentials.memory_token.is_empty()
        && !credentials.key_id.is_empty()
        && !credentials.key.is_empty()
    {
        let payload = json!({
            "id": credentials.account.id,
            "memoryToken": credentials.memory_token,
            "keyId": credentials.key_id,
            "key": credentials.key,
        });
        seal_local(&payload.to_string()).ok()
    } else {
        None
    };
    let file = account_file();
    let Some(parent) = file.parent() else {
        return false;
    };
    if fs::create_dir_all(parent).is_err() {
        return false;
    }
    let mut session_obj = serde_json::json!({
        "token": token,
        "username": credentials.account.username,
        "email": credentials.account.email,
        "avatar": credentials.account.avatar,
        "displayName": credentials.account.display_name,
        "role": credentials.account.role,
        "superAdmin": credentials.account.super_admin,
        "allowCustomServer": credentials.account.allow_custom_server,
        "allowAppMarket": credentials.account.allow_app_market,
        "allowSkillMarket": credentials.account.allow_skill_market,
        "allowMajorUpgrade": credentials.account.allow_major_upgrade,
        "expiresAt": credentials.expires_at
    });
    if let Some(mem) = sealed_memory {
        session_obj["memory"] = serde_json::Value::String(mem);
    }
    let value = serde_json::json!({
        "serverUrl": credentials.server,
        "session": session_obj
    });
    let payload_text = format!("{}\n", value);
    let Ok(sealed_doc) = crate::hardening::seal_hardware_bound(ACCOUNT_FILE_DOMAIN, payload_text.as_bytes()) else {
        return false;
    };
    let temporary = file.with_extension("json.tmp");
    if fs::write(&temporary, format!("{sealed_doc}\n")).is_err() {
        return false;
    }
    restrict_file(&temporary);
    if fs::rename(&temporary, &file).is_err() {
        let _ = fs::remove_file(temporary);
        return false;
    }
    restrict_file(&file);
    restrict_directory(parent);
    let _ = fs::remove_file(shared_home().join(SHARED_CREDENTIALS));
    true
}

#[cfg(target_os = "macos")]
pub fn clear() {
    let _ = fs::remove_file(account_file());
    let _ = fs::remove_file(shared_home().join(SHARED_CREDENTIALS));
}

#[cfg(target_os = "macos")]
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BrowserAccount {
    server_url: String,
    session: Option<BrowserSession>,
}

#[cfg(target_os = "macos")]
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BrowserSession {
    token: String,
    #[serde(default)]
    memory: Option<String>,
    username: String,
    #[serde(default)]
    email: Option<String>,
    #[serde(default = "default_avatar")]
    avatar: String,
    display_name: String,
    role: String,
    #[serde(default)]
    super_admin: bool,
    #[serde(default)]
    allow_custom_server: bool,
    #[serde(default)]
    allow_app_market: bool,
    #[serde(default)]
    allow_skill_market: bool,
    #[serde(default)]
    allow_major_upgrade: bool,
    expires_at: i64,
}

#[cfg(target_os = "macos")]
fn account_file() -> PathBuf {
    browser_data_home().join("account/account.json")
}

pub(crate) fn local_secret_key_bytes() -> Option<[u8; 32]> {
    local_key()
}

fn local_key() -> Option<[u8; 32]> {
    let file = browser_data_home().join("local-secrets.key");
    if let Ok(value) = fs::read(&file) {
        return value.try_into().ok();
    }
    let parent = file.parent()?;
    fs::create_dir_all(parent).ok()?;
    let mut key = [0_u8; 32];
    OsRng.fill_bytes(&mut key);
    if let Ok(mut handle) = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&file)
    {
        let _ = handle.write_all(&key);
    }
    restrict_file(&file);
    fs::read(&file).ok()?.try_into().ok()
}

pub(crate) fn seal_local(value: &str) -> Result<String, HostError> {
    let key = local_key().ok_or_else(|| {
        HostError::new(
            "LOCAL_SECRET_UNAVAILABLE",
            "The local secret file is unavailable",
        )
    })?;
    let mut iv = [0_u8; 12];
    OsRng.fill_bytes(&mut iv);
    let cipher = Aes256Gcm::new(GenericArray::from_slice(&key));
    let mut body = value.as_bytes().to_vec();
    let tag = cipher
        .encrypt_in_place_detached(GenericArray::from_slice(&iv), b"", &mut body)
        .map_err(|_| {
            HostError::new(
                "LOCAL_SECRET_INVALID",
                "Unable to encrypt the account session",
            )
        })?;
    let mut result = Vec::with_capacity(LOCAL_MAGIC.len() + iv.len() + tag.len() + body.len());
    result.extend_from_slice(LOCAL_MAGIC);
    result.extend_from_slice(&iv);
    result.extend_from_slice(&tag);
    result.extend_from_slice(&body);
    Ok(B64.encode(result))
}

pub(crate) fn open_local(value: &str) -> Option<String> {
    let key = local_key()?;
    let bytes = B64.decode(value).ok()?;
    if bytes.len() < LOCAL_MAGIC.len() + 12 + 16 || !bytes.starts_with(LOCAL_MAGIC) {
        return None;
    }
    let iv_start = LOCAL_MAGIC.len();
    let tag_start = iv_start + 12;
    let body_start = tag_start + 16;
    let cipher = Aes256Gcm::new(GenericArray::from_slice(&key));
    let mut body = bytes[body_start..].to_vec();
    cipher
        .decrypt_in_place_detached(
            GenericArray::from_slice(&bytes[iv_start..tag_start]),
            b"",
            &mut body,
            GenericArray::from_slice(&bytes[tag_start..body_start]),
        )
        .ok()?;
    String::from_utf8(body).ok()
}

/// The file shared with the browser's `@mipo/memory-format/home` module.
pub fn shared_home() -> PathBuf {
    if let Ok(value) = std::env::var("MIPO_AI_HOME").or_else(|_| std::env::var("MIPO_MEMORY_HOME"))
        && !value.trim().is_empty() {
            return PathBuf::from(value);
        }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    if cfg!(target_os = "macos") {
        return home.join("Library/Application Support/MIPO Memory");
    }
    if cfg!(target_os = "windows") {
        return std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join("AppData/Roaming"))
            .join("MIPO Memory");
    }
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"))
        .join("MIPO Memory")
}

pub fn load_shared() -> Option<Credentials> {
    let value = fs::read_to_string(shared_home().join(SHARED_CREDENTIALS)).ok()?;
    let parsed = serde_json::from_str::<SharedCredentials>(&value).ok()?;
    if !parsed.token.starts_with("mm_")
        || parsed.server.trim().is_empty()
        || parsed.key_id.trim().is_empty()
        || parsed.key.trim().is_empty()
        || parsed.account.username.trim().is_empty()
    {
        return None;
    }
    Some(Credentials {
        server: parsed.server,
        session_token: String::new(),
        memory_token: parsed.token,
        key_id: parsed.key_id,
        key: parsed.key,
        account: AccountInfo {
            id: parsed.account.id,
            username: parsed.account.username,
            email: parsed.account.email,
            avatar: parsed.account.avatar,
            display_name: String::new(),
            role: String::new(),
            super_admin: false,
            allow_custom_server: false,
            allow_app_market: false,
            allow_skill_market: false,
            allow_major_upgrade: false,
        },
        expires_at: 0,
    })
}

/// Matches an account by its server-issued ID, or by email when either side
/// predates IDs in the local account session. Usernames are profile labels and
/// are not stable login identities.
pub fn account_identity_matches(
    left_id: i64,
    left_email: Option<&str>,
    right_id: i64,
    right_email: Option<&str>,
) -> bool {
    if left_id > 0 && right_id > 0 {
        return left_id == right_id;
    }

    match (left_email, right_email) {
        (Some(left), Some(right)) if !left.trim().is_empty() && !right.trim().is_empty() => {
            left.trim().eq_ignore_ascii_case(right.trim())
        }
        _ => false,
    }
}

#[cfg(target_os = "macos")]
pub fn security_storage_status() -> serde_json::Value {
    let account = browser_data_home().join("account/account.json");
    let local_key = browser_data_home().join("local-secrets.key");
    json!({
        "mode": "encrypted_local_store",
        "available": account.is_file() && local_key.is_file(),
        "persistent": true,
        "uses_keychain": false,
        "fallback": "process_only"
    })
}

#[cfg(not(target_os = "macos"))]
pub fn security_storage_status() -> serde_json::Value {
    let _ = load();
    let available = state()
        .lock()
        .ok()
        .and_then(|value| value.available)
        .unwrap_or(false);
    json!({
        "mode": "native_credential_store",
        "available": available,
        "persistent": available,
        "uses_keychain": false,
        "fallback": "process_only"
    })
}

pub fn save_shared(credentials: &Credentials) -> bool {
    // Plaintext MIPO Memory/credentials.json was only for legacy standalone browser interop.
    // On macOS, memory tokens are sealed directly inside account.json; remove any legacy plaintext file.
    if cfg!(target_os = "macos") {
        let _ = fs::remove_file(shared_home().join(SHARED_CREDENTIALS));
        return true;
    }
    let home = shared_home();
    if fs::create_dir_all(&home).is_err() {
        return false;
    }
    let value = serde_json::json!({
        "server": credentials.server,
        "token": credentials.memory_token,
        "key_id": credentials.key_id,
        "key": credentials.key,
        "account": {"id": credentials.account.id, "username": credentials.account.username, "email": credentials.account.email, "avatar": credentials.account.avatar}
    });
    let temporary = home.join("credentials.json.tmp");
    let file = home.join(SHARED_CREDENTIALS);
    if fs::write(&temporary, format!("{}\n", value)).is_err() {
        return false;
    }
    restrict_file(&temporary);
    if fs::rename(&temporary, &file).is_err() {
        let _ = fs::remove_file(&temporary);
        return false;
    }
    restrict_file(&file);
    restrict_directory(&home);
    true
}

pub fn clear_shared() {
    let home = shared_home();
    let file = home.join(SHARED_CREDENTIALS);
    let account_id = load_shared().map(|value| value.account.id);
    let _ = fs::remove_file(file);
    if let Some(id) = account_id {
        let _ = fs::remove_dir_all(home.join("cache").join(id.to_string()));
    }
}

/// Uses the same stable device-id file as the browser's MCP relay.
pub fn device_id() -> String {
    let file = browser_data_home().join("mcp/device.json");
    if let Ok(value) = fs::read_to_string(&file)
        && let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&value)
            && let Some(id) = parsed.get("id").and_then(serde_json::Value::as_str)
                && (8..=80).contains(&id.len())
                    && id
                        .chars()
                        .all(|value| value.is_ascii_alphanumeric() || value == '_' || value == '-')
                {
                    return id.to_owned();
                }
    let mut bytes = [0_u8; 16];
    OsRng.fill_bytes(&mut bytes);
    let id = format!(
        "device-{}",
        bytes
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    );
    if let Some(parent) = file.parent() {
        let _ = fs::create_dir_all(parent);
        let _ = fs::write(&file, format!("{{\"id\":\"{id}\"}}\n"));
        restrict_file(&file);
        restrict_directory(parent);
    }
    id
}

pub fn device_name() -> String {
    let host = std::env::var("HOSTNAME")
        .or_else(|_| std::env::var("COMPUTERNAME"))
        .unwrap_or_else(|_| "computer".to_owned());
    format!("MIPO HUB on {host}").chars().take(100).collect()
}

pub fn install_id() -> String {
    let file = browser_data_home().join("usage.json");
    if let Ok(value) = fs::read_to_string(&file)
        && let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&value)
            && let Some(id) = parsed.get("installId").and_then(serde_json::Value::as_str)
                && id.len() == 36 && id.bytes().filter(|value| *value == b'-').count() == 4 {
                    return id.to_owned();
                }
    let id = new_uuid();
    if let Some(parent) = file.parent() {
        let _ = fs::create_dir_all(parent);
        let _ = fs::write(&file, format!("{{\"installId\":\"{id}\"}}\n"));
        restrict_file(&file);
        restrict_directory(parent);
    }
    id
}

pub fn browser_data_home() -> PathBuf {
    if let Ok(value) = std::env::var("MIPO_BROWSER_USER_DATA")
        && !value.trim().is_empty() {
            return PathBuf::from(value);
        }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    if cfg!(target_os = "macos") {
        return home.join("Library/Application Support/MIPO");
    }
    if cfg!(target_os = "windows") {
        return std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join("AppData/Roaming"))
            .join("MIPO");
    }
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"))
        .join("MIPO")
}

/// Custom sub-app install directory & custom AI memory vault storage path are
/// Windows-only capabilities introduced in v2.0.0 (testable cross-platform via
/// `MIPO_TEST_CUSTOM_STORAGE_DIRS=1`).
pub fn supports_custom_storage_paths() -> bool {
    cfg!(target_os = "windows")
        || (crate::hardening::allow_dev_env_overrides()
            && std::env::var("MIPO_TEST_CUSTOM_STORAGE_DIRS")
                .is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true")))
}

pub fn storage_paths_file() -> PathBuf {
    browser_data_home().join("platform").join("storage-paths.json")
}

pub fn default_vault_dir() -> PathBuf {
    browser_data_home().join("vault")
}

pub fn configured_vault_dir() -> PathBuf {
    if !supports_custom_storage_paths() {
        return default_vault_dir();
    }
    let path = storage_paths_file();
    if let Ok(raw) = fs::read_to_string(&path)
        && let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&raw)
        && let Some(dir) = parsed.get("vaultDir").and_then(serde_json::Value::as_str)
    {
        let trimmed = dir.trim();
        if !trimmed.is_empty() {
            let candidate = PathBuf::from(trimmed);
            if candidate.is_absolute() {
                return candidate;
            }
        }
    }
    default_vault_dir()
}

pub fn save_configured_vault_dir(dir: Option<&Path>) -> Result<PathBuf, HostError> {
    if !supports_custom_storage_paths() {
        return Err(HostError::new(
            "PLATFORM_UNSUPPORTED",
            "自定义 AI 记忆保存目录仅支持 Windows 平台",
        ));
    }
    let target = match dir {
        Some(custom) => {
            if !custom.is_absolute() {
                return Err(HostError::new(
                    "INVALID_INPUT",
                    "请选择有效的绝对目录路径",
                ));
            }
            fs::create_dir_all(custom).map_err(|_| {
                HostError::new("IO_ERROR", "无法创建或访问所选记忆存储目录")
            })?;
            custom.to_path_buf()
        }
        None => default_vault_dir(),
    };

    let cfg_path = storage_paths_file();
    if let Some(parent) = cfg_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|_| HostError::new("IO_ERROR", "无法创建平台配置目录"))?;
    }
    let mut root: serde_json::Map<String, serde_json::Value> = fs::read_to_string(&cfg_path)
        .ok()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .and_then(|val| val.as_object().cloned())
        .unwrap_or_default();
    if dir.is_some() && target != default_vault_dir() {
        root.insert(
            "vaultDir".to_owned(),
            serde_json::Value::String(target.display().to_string()),
        );
    } else {
        root.remove("vaultDir");
    }
    let bytes = serde_json::to_vec_pretty(&serde_json::Value::Object(root))?;
    let tmp = cfg_path.with_extension("json.tmp");
    fs::write(&tmp, bytes).map_err(|_| HostError::new("IO_ERROR", "无法写入存储路径配置"))?;
    restrict_file(&tmp);
    #[cfg(windows)]
    if cfg_path.exists() {
        let _ = fs::remove_file(&cfg_path);
    }
    fs::rename(&tmp, &cfg_path).map_err(|_| HostError::new("IO_ERROR", "无法保存存储路径配置"))?;
    restrict_file(&cfg_path);
    Ok(target)
}

pub(crate) fn new_uuid() -> String {
    let mut bytes = [0_u8; 16];
    OsRng.fill_bytes(&mut bytes);
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0],
        bytes[1],
        bytes[2],
        bytes[3],
        bytes[4],
        bytes[5],
        bytes[6],
        bytes[7],
        bytes[8],
        bytes[9],
        bytes[10],
        bytes[11],
        bytes[12],
        bytes[13],
        bytes[14],
        bytes[15]
    )
}

pub(crate) fn runtime_dir() -> PathBuf {
    let dir = browser_data_home().join("runtime");
    let _ = fs::create_dir_all(&dir);
    restrict_directory(&dir);
    dir
}

pub(crate) fn restrict_file_pub(path: &Path) {
    restrict_file(path);
}

pub(crate) fn restrict_dir_pub(path: &Path) {
    restrict_directory(path);
}

pub(crate) fn restrict_file_permissions(path: &Path) {
    restrict_file(path);
}

pub(crate) fn restrict_dir_permissions(path: &Path) {
    restrict_directory(path);
}

#[cfg(unix)]
fn restrict_file(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(metadata) = fs::metadata(path) {
        let mut permissions = metadata.permissions();
        permissions.set_mode(0o600);
        let _ = fs::set_permissions(path, permissions);
    }
}

#[cfg(not(unix))]
fn restrict_file(_path: &Path) {}

#[cfg(unix)]
fn restrict_directory(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(metadata) = fs::metadata(path) {
        let mut permissions = metadata.permissions();
        permissions.set_mode(0o700);
        let _ = fs::set_permissions(path, permissions);
    }
}

#[cfg(not(unix))]
fn restrict_directory(_path: &Path) {}
