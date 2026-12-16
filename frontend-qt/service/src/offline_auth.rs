//! Local identity authentication & sealed offline credential store.
//!
//! Architectural separation of Local Auth vs Online Auth:
//! - Plaintext passwords are NEVER written to disk and NEVER kept in RAM long-term.
//! - Each scoped local identity stores:
//!   - `password_hash`: salted Argon2id PHC hash (from online sign-in or pure-local creation)
//!   - `local_passcode_hash`: optional independent Argon2id local unlock passcode
//!     (supports Google / third-party OAuth users who have no MIPO password!)
//!   - `sealed_credentials`: AES-256-GCM sealed session/vault credentials
//!   - `failed_attempts` & `locked_until_ms`: persistent login attempt rate limiter
//! - Strictly isolated by `server_scope` (`official`, `local_only`, `custom-<hash>`).
//! - Distinguishes:
//!   1. `account.sign_out_online` (clears remote token ONLY; local identity stays usable!)
//!   2. `workspace.lock_local` (locks SQLCipher vault; preserves all data & credentials)
//!   3. `account.delete_local_data` (explicitly deletes scoped local account data)

use crate::error::HostError;
use crate::server_config;
use crate::store::{self, AccountInfo, Credentials};
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::{Algorithm, Argon2, Params, Version};
use rand_core::{OsRng, RngCore};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_ATTEMPTS_BEFORE_LOCKOUT: u32 = 5;
const CLOCK_ROLLBACK_TOLERANCE_MS: i64 = 5 * 60 * 1000;

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OfflineGraceStatus {
    pub unlimited: bool,
    pub expired: bool,
    pub days_remaining: i64,
    pub expires_at: i64,
    pub last_verified_at: i64,
    pub clock_rollback: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct SealedOfflineCredentials {
    session_token: String,
    memory_token: String,
    key_id: String,
    key: String,
    expires_at: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OfflineAccountRecord {
    #[serde(default = "default_scope")]
    pub server_scope: String,
    pub server: String,
    pub email: String,
    pub password_hash: String,
    #[serde(default)]
    pub local_passcode_hash: Option<String>,
    #[serde(default)]
    pub is_local_only: bool,
    pub account: AccountInfo,
    pub sealed_credentials: String,
    #[serde(default)]
    pub allow_custom_server: bool,
    #[serde(default)]
    pub allow_app_market: bool,
    #[serde(default)]
    pub allow_skill_market: bool,
    #[serde(default)]
    pub allow_major_upgrade: bool,
    #[serde(default)]
    pub failed_attempts: u32,
    #[serde(default)]
    pub locked_until_ms: i64,
    pub last_online_at: i64,
    #[serde(default)]
    pub last_seen_clock_ms: i64,
    pub updated_at: i64,
}

fn default_scope() -> String {
    server_config::MODE_OFFICIAL.to_owned()
}

#[derive(Default, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct OfflineAccountStore {
    accounts: Vec<OfflineAccountRecord>,
    /// Persisted local workspace lock flag so restarting `mipo-daemon` or rebooting
    /// NEVER silently clears an Argon2id workspace lock.
    #[serde(default)]
    workspace_locked: bool,
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

fn store_path() -> PathBuf {
    store::browser_data_home().join("account/offline-accounts.json")
}

fn normalize_email(email: &str) -> String {
    email.trim().to_ascii_lowercase()
}

fn argon2_instance() -> Argon2<'static> {
    let params = Params::new(19_456, 2, 1, None).unwrap_or_default();
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
}

fn hash_secret(secret: &str) -> Result<String, HostError> {
    let salt = SaltString::generate(&mut OsRng);
    argon2_instance()
        .hash_password(secret.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|_| HostError::new("OFFLINE_AUTH_ERROR", "Unable to protect offline credential"))
}

fn verify_secret(secret: &str, phc_hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(phc_hash) else {
        return false;
    };
    argon2_instance()
        .verify_password(secret.as_bytes(), &parsed)
        .is_ok()
}

const OFFLINE_ACCOUNTS_DOMAIN: &[u8] = b"mipo-offline-accounts-v2\0";

fn load_store() -> OfflineAccountStore {
    let path = store_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return OfflineAccountStore::default();
    };
    let mut needs_migration = crate::hardening::needs_reseal(&raw);
    let parsed = if crate::hardening::is_sealed_envelope(&raw) {
        crate::hardening::open_hardware_bound(OFFLINE_ACCOUNTS_DOMAIN, &raw)
            .ok()
            .and_then(|plain| String::from_utf8(plain.to_vec()).ok())
            .and_then(|text| serde_json::from_str::<OfflineAccountStore>(&text).ok())
            .unwrap_or_default()
    } else {
        needs_migration = true;
        serde_json::from_str::<OfflineAccountStore>(&raw).unwrap_or_default()
    };
    if needs_migration && (!parsed.accounts.is_empty() || parsed.workspace_locked) {
        let _ = save_store(&parsed);
    }
    parsed
}

/// Returns whether the local workspace was explicitly locked by the user.
pub fn is_workspace_locked() -> bool {
    load_store().workspace_locked
}

/// Persists the local workspace lock state inside the hardware-sealed store.
pub fn set_workspace_locked(locked: bool) {
    let mut store = load_store();
    if store.workspace_locked != locked {
        store.workspace_locked = locked;
        let _ = save_store(&store);
    }
}

fn save_store(data: &OfflineAccountStore) -> bool {
    let path = store_path();
    let Some(parent) = path.parent() else {
        return false;
    };
    if fs::create_dir_all(parent).is_err() {
        return false;
    }
    store::restrict_dir_pub(parent);
    let Ok(serialized) = serde_json::to_string_pretty(data) else {
        return false;
    };
    let Ok(sealed) =
        crate::hardening::seal_hardware_bound(OFFLINE_ACCOUNTS_DOMAIN, serialized.as_bytes())
    else {
        return false;
    };
    let tmp = path.with_extension("json.tmp");
    if fs::write(&tmp, format!("{sealed}\n")).is_err() {
        return false;
    }
    store::restrict_file_pub(&tmp);
    #[cfg(windows)]
    if path.exists() {
        let _ = fs::remove_file(&path);
    }
    if fs::rename(&tmp, &path).is_err() {
        let _ = fs::remove_file(&tmp);
        return false;
    }
    store::restrict_file_pub(&path);
    true
}

fn seal_creds(credentials: &Credentials) -> Result<String, HostError> {
    let payload = SealedOfflineCredentials {
        session_token: credentials.session_token.clone(),
        memory_token: credentials.memory_token.clone(),
        key_id: credentials.key_id.clone(),
        key: credentials.key.clone(),
        expires_at: credentials.expires_at,
    };
    let raw = serde_json::to_string(&payload)?;
    store::seal_local(&raw)
}

fn open_creds(record: &OfflineAccountRecord) -> Option<Credentials> {
    let raw = store::open_local(&record.sealed_credentials)?;
    let sealed: SealedOfflineCredentials = serde_json::from_str(&raw).ok()?;
    Some(Credentials {
        server: record.server.clone(),
        session_token: sealed.session_token,
        memory_token: sealed.memory_token,
        key_id: sealed.key_id,
        key: sealed.key,
        account: record.account.clone(),
        expires_at: sealed.expires_at,
    })
}

fn lockout_duration_ms(failed_attempts: u32) -> i64 {
    match failed_attempts {
        0..=4 => 0,
        5 => 30_000,
        6 => 60_000,
        7 => 120_000,
        _ => 300_000,
    }
}

/// Create a brand-new local-only identity on first install (works 100% offline & FREE).
pub fn create_local_identity(
    display_name: &str,
    handle_or_email: &str,
    passphrase: &str,
) -> Result<Credentials, HostError> {
    let name = display_name.trim();
    if name.is_empty() || name.chars().count() > 40 {
        return Err(HostError::new(
            "INVALID_INPUT",
            "请输入 1-40 字符的本地显示名称",
        ));
    }
    let identity = normalize_email(handle_or_email);
    if identity.len() < 2 || identity.len() > 120 {
        return Err(HostError::new(
            "INVALID_INPUT",
            "请输入有效的本地标识或邮箱",
        ));
    }
    if passphrase.chars().count() < 6 {
        return Err(HostError::new(
            "INVALID_PASSWORD",
            "本地密码至少需要 6 位字符",
        ));
    }
    let scope_id = server_config::MODE_LOCAL_ONLY.to_owned();
    let mut data = load_store();
    if data
        .accounts
        .iter()
        .any(|a| a.server_scope == scope_id && a.email == identity)
    {
        return Err(HostError::new(
            "LOCAL_ACCOUNT_EXISTS",
            "该本地身份已存在，请直接输入密码登录",
        ));
    }
    let mut id_bytes = [0u8; 8];
    OsRng.fill_bytes(&mut id_bytes);
    // Use negative local IDs so local-only accounts never collide with remote server integer IDs.
    let local_id = -((u64::from_le_bytes(id_bytes) & 0x3FFF_FFFF_FFFF) as i64).max(1);
    let slug: String = identity
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .take(24)
        .collect();
    let username = format!("local-{}", slug.trim_matches('-'));
    let credentials = Credentials {
        server: String::new(),
        session_token: String::new(),
        memory_token: String::new(),
        key_id: String::new(),
        key: String::new(),
        account: AccountInfo {
            id: local_id,
            username,
            email: Some(identity.clone()),
            avatar: "person".to_owned(),
            display_name: name.to_owned(),
            role: "user".to_owned(),
            super_admin: false,
            allow_custom_server: false,
            allow_app_market: false,
            allow_skill_market: false,
            allow_major_upgrade: false,
        },
        expires_at: 0,
    };
    let password_hash = hash_secret(passphrase)?;
    let sealed_credentials = seal_creds(&credentials)?;
    let now = now_ms();
    data.accounts.push(OfflineAccountRecord {
        server_scope: scope_id,
        server: String::new(),
        email: identity,
        password_hash,
        local_passcode_hash: None,
        is_local_only: true,
        account: credentials.account.clone(),
        sealed_credentials,
        allow_custom_server: false,
        allow_app_market: false,
        allow_skill_market: false,
        allow_major_upgrade: false,
        failed_attempts: 0,
        locked_until_ms: 0,
        last_online_at: 0,
        last_seen_clock_ms: now,
        updated_at: now,
    });
    if !save_store(&data) {
        return Err(HostError::new("IO_ERROR", "无法保存本地身份凭证"));
    }
    Ok(credentials)
}

/// Record or update an account's offline verifier after a successful online sign-in.
pub fn upsert_after_online_sign_in(
    server_scope: &str,
    credentials: &Credentials,
    login_email: &str,
    password: &str,
    allow_custom_server: bool,
) -> bool {
    let Ok(password_hash) = hash_secret(password) else {
        return false;
    };
    let Ok(sealed_credentials) = seal_creds(credentials) else {
        return false;
    };
    let now = now_ms();
    let email = normalize_email(
        credentials
            .account
            .email
            .as_deref()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or(login_email),
    );
    if email.is_empty() {
        return false;
    }
    let mut data = load_store();
    let existing_passcode = data
        .accounts
        .iter()
        .find(|item| item.server_scope == server_scope && item.email == email)
        .and_then(|item| item.local_passcode_hash.clone());
    let record = OfflineAccountRecord {
        server_scope: server_scope.to_owned(),
        server: credentials.server.clone(),
        email: email.clone(),
        password_hash,
        local_passcode_hash: existing_passcode,
        is_local_only: false,
        account: credentials.account.clone(),
        sealed_credentials,
        allow_custom_server,
        allow_app_market: credentials.account.allow_app_market,
        allow_skill_market: credentials.account.allow_skill_market,
        allow_major_upgrade: credentials.account.allow_major_upgrade,
        failed_attempts: 0,
        locked_until_ms: 0,
        last_online_at: now,
        last_seen_clock_ms: now,
        updated_at: now,
    };
    if let Some(existing) = data
        .accounts
        .iter_mut()
        .find(|item| item.server_scope == server_scope && item.email == email)
    {
        *existing = record;
    } else {
        data.accounts.push(record);
    }
    save_store(&data)
}

/// Refresh sealed session metadata on online restore/profile update without altering password hash.
pub fn refresh_sealed_credentials(
    server_scope: &str,
    credentials: &Credentials,
    allow_custom_server: bool,
) {
    let Some(email) = credentials
        .account
        .email
        .as_deref()
        .map(normalize_email)
        .filter(|v| !v.is_empty())
    else {
        return;
    };
    let Ok(sealed_credentials) = seal_creds(credentials) else {
        return;
    };
    let mut data = load_store();
    if let Some(existing) = data
        .accounts
        .iter_mut()
        .find(|item| item.server_scope == server_scope && item.email == email)
    {
        let now = now_ms();
        existing.account = credentials.account.clone();
        existing.sealed_credentials = sealed_credentials;
        existing.allow_custom_server = allow_custom_server;
        existing.allow_app_market = credentials.account.allow_app_market;
        existing.allow_skill_market = credentials.account.allow_skill_market;
        existing.allow_major_upgrade = credentials.account.allow_major_upgrade;
        existing.last_online_at = now;
        existing.last_seen_clock_ms = existing.last_seen_clock_ms.max(now);
        existing.updated_at = now;
        let _ = save_store(&data);
    }
}

/// Clear only the sealed remote session/memory tokens while keeping the local identity
/// and its Argon2id verifier intact (`account.sign_out_online`).
pub fn clear_remote_tokens_keep_local(server_scope: &str, email: &str) {
    let target = normalize_email(email);
    let mut data = load_store();
    if let Some(existing) = data
        .accounts
        .iter_mut()
        .find(|item| item.server_scope == server_scope && item.email == target)
        && let Some(mut creds) = open_creds(existing)
    {
        creds.session_token.clear();
        creds.memory_token.clear();
        creds.expires_at = 0;
        if let Ok(resealed) = seal_creds(&creds) {
            existing.sealed_credentials = resealed;
            existing.updated_at = now_ms();
            let _ = save_store(&data);
        }
    }
}

/// Set or update an independent local unlock passcode (supports Google / OAuth / SSO
/// accounts with no MIPO password, or users wanting a dedicated offline unlock PIN/passphrase).
pub fn set_local_passcode(
    server_scope: &str,
    credentials: &Credentials,
    passcode: &str,
) -> Result<(), HostError> {
    if passcode.chars().count() < 6 {
        return Err(HostError::new(
            "INVALID_PASSWORD",
            "独立本地解锁口令至少需要 6 位字符",
        ));
    }
    let email = normalize_email(
        credentials
            .account
            .email
            .as_deref()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or(&credentials.account.username),
    );
    if email.is_empty() {
        return Err(HostError::new("INVALID_INPUT", "当前账号缺少有效身份标识"));
    }
    let passcode_hash = hash_secret(passcode)?;
    let sealed_credentials = seal_creds(credentials)?;
    let now = now_ms();
    let mut data = load_store();
    if let Some(existing) = data
        .accounts
        .iter_mut()
        .find(|item| item.server_scope == server_scope && item.email == email)
    {
        existing.local_passcode_hash = Some(passcode_hash);
        existing.sealed_credentials = sealed_credentials;
        existing.updated_at = now;
    } else {
        // Supports SSO/OAuth user who never signed in with a password!
        data.accounts.push(OfflineAccountRecord {
            server_scope: server_scope.to_owned(),
            server: credentials.server.clone(),
            email,
            password_hash: String::new(),
            local_passcode_hash: Some(passcode_hash),
            is_local_only: server_scope == server_config::MODE_LOCAL_ONLY,
            account: credentials.account.clone(),
            sealed_credentials,
            allow_custom_server: credentials.account.allow_custom_server,
            allow_app_market: credentials.account.allow_app_market,
            allow_skill_market: credentials.account.allow_skill_market,
            allow_major_upgrade: credentials.account.allow_major_upgrade,
            failed_attempts: 0,
            locked_until_ms: 0,
            last_online_at: now,
            last_seen_clock_ms: now,
            updated_at: now,
        });
    }
    if !save_store(&data) {
        return Err(HostError::new("IO_ERROR", "无法保存本地解锁口令"));
    }
    Ok(())
}

/// Verify password OR independent local unlock passcode against the scoped offline record,
/// enforcing persistent rate-limiting on failed attempts.
pub fn verify_and_load(
    server_scope: &str,
    email: &str,
    secret: &str,
) -> Result<Option<(Credentials, bool)>, HostError> {
    let normalized_email = normalize_email(email);
    if normalized_email.is_empty() {
        return Ok(None);
    }
    let mut data = load_store();
    let Some(idx) = data
        .accounts
        .iter()
        .position(|item| item.server_scope == server_scope && item.email == normalized_email)
    else {
        return Ok(None);
    };

    let now = now_ms();
    if data.accounts[idx].locked_until_ms > now {
        let secs = ((data.accounts[idx].locked_until_ms - now) / 1000).max(1);
        return Err(HostError::new(
            "OFFLINE_AUTH_RATE_LIMITED",
            format!("本地登录失败次数过多，请 {secs} 秒后再试"),
        ));
    }

    let pw_ok = !data.accounts[idx].password_hash.is_empty()
        && verify_secret(secret, &data.accounts[idx].password_hash);
    let passcode_ok = data.accounts[idx]
        .local_passcode_hash
        .as_deref()
        .is_some_and(|h| !h.is_empty() && verify_secret(secret, h));

    if !pw_ok && !passcode_ok {
        let fails = data.accounts[idx].failed_attempts.saturating_add(1);
        data.accounts[idx].failed_attempts = fails;
        let lock_ms = lockout_duration_ms(fails);
        if lock_ms > 0 {
            data.accounts[idx].locked_until_ms = now.saturating_add(lock_ms);
        }
        let _ = save_store(&data);
        if fails >= MAX_ATTEMPTS_BEFORE_LOCKOUT {
            return Err(HostError::new(
                "OFFLINE_AUTH_RATE_LIMITED",
                format!("本地验证连续失败 {fails} 次，已临时锁定 {} 秒", lock_ms / 1000),
            ));
        }
        return Err(HostError::new(
            "INVALID_CREDENTIALS",
            "邮箱或本地密码不正确（离线验证失败）",
        ));
    }

    // Valid credential -> reset failure counters!
    if data.accounts[idx].failed_attempts > 0 || data.accounts[idx].locked_until_ms > 0 {
        data.accounts[idx].failed_attempts = 0;
        data.accounts[idx].locked_until_ms = 0;
        let _ = save_store(&data);
    }

    let record = &data.accounts[idx];
    let creds = open_creds(record).ok_or_else(|| {
        HostError::new(
            "OFFLINE_CREDENTIALS_CORRUPT",
            "本机离线登录凭证已损坏，请重新验证",
        )
    })?;
    Ok(Some((creds, record.allow_custom_server)))
}

/// Delete a specific scoped local account verifier (called only on explicit
/// `account.delete_local_data` after user confirmation).
pub fn delete_local_account(server_scope: &str, email: &str) -> bool {
    let target = normalize_email(email);
    let mut data = load_store();
    let before = data.accounts.len();
    data.accounts
        .retain(|item| !(item.server_scope == server_scope && item.email == target));
    if data.accounts.len() != before {
        save_store(&data);
        true
    } else {
        false
    }
}

pub fn has_local_passcode(server_scope: &str, email: Option<&str>) -> bool {
    let Some(target) = email.map(normalize_email).filter(|v| !v.is_empty()) else {
        return false;
    };
    load_store().accounts.iter().any(|item| {
        item.server_scope == server_scope
            && item.email == target
            && item
                .local_passcode_hash
                .as_deref()
                .is_some_and(|h| !h.is_empty())
    })
}

pub fn cached_account_count(server_scope: &str) -> usize {
    load_store()
        .accounts
        .iter()
        .filter(|a| a.server_scope == server_scope)
        .count()
}

pub fn has_cached_account(server_scope: &str, email: Option<&str>) -> bool {
    let data = load_store();
    match email.map(normalize_email).filter(|v| !v.is_empty()) {
        Some(target) => data
            .accounts
            .iter()
            .any(|item| item.server_scope == server_scope && item.email == target),
        None => data.accounts.iter().any(|item| item.server_scope == server_scope),
    }
}

/// Evaluate the 30-day offline grace window for server-backed accounts
/// (applies to BOTH official server and custom server accounts that do NOT hold
/// a `local_no_server` buyout entitlement). Includes monotonic clock rollback protection.
pub fn evaluate_offline_grace(
    server_scope: &str,
    email: Option<&str>,
    fallback_expires_at: i64,
    now_override_ms: Option<i64>,
) -> OfflineGraceStatus {
    let now = now_override_ms.unwrap_or_else(now_ms);
    let mut data = load_store();
    let target = email.map(normalize_email).filter(|v| !v.is_empty());
    let record_idx = target.as_deref().and_then(|t| {
        data.accounts
            .iter()
            .position(|item| item.server_scope == server_scope && item.email == t)
    });
    if let Some(idx) = record_idx {
        let rec = &mut data.accounts[idx];
        let base_verified = if rec.last_online_at > 0 {
            rec.last_online_at
        } else {
            rec.updated_at
        };
        let clock_rollback =
            rec.last_seen_clock_ms > 0 && now + CLOCK_ROLLBACK_TOLERANCE_MS < rec.last_seen_clock_ms;
        if now > rec.last_seen_clock_ms.saturating_add(60_000) {
            rec.last_seen_clock_ms = now;
            let _ = save_store(&data);
        }
        let effective_now = now.max(data.accounts[idx].last_seen_clock_ms);
        let expires_at = base_verified.saturating_add(server_config::OFFLINE_GRACE_MS);
        let expired = base_verified <= 0 || effective_now > expires_at || clock_rollback;
        let days_remaining = if expired {
            0
        } else {
            let rem_ms = (expires_at - effective_now).max(0);
            (rem_ms + 86_399_999) / 86_400_000
        };
        return OfflineGraceStatus {
            unlimited: false,
            expired,
            days_remaining,
            expires_at,
            last_verified_at: base_verified,
            clock_rollback,
        };
    }

    // Fallback when account logged in via code/OAuth without an offline password record yet:
    // use session expires_at (server sessions are issued for 30 days).
    if fallback_expires_at > 0 {
        let expired = now > fallback_expires_at;
        let days_remaining = if expired {
            0
        } else {
            let rem_ms = (fallback_expires_at - now).max(0);
            (rem_ms + 86_399_999) / 86_400_000
        };
        return OfflineGraceStatus {
            unlimited: false,
            expired,
            days_remaining,
            expires_at: fallback_expires_at,
            last_verified_at: fallback_expires_at.saturating_sub(server_config::OFFLINE_GRACE_MS),
            clock_rollback: false,
        };
    }

    OfflineGraceStatus {
        unlimited: false,
        expired: true,
        days_remaining: 0,
        expires_at: 0,
        last_verified_at: 0,
        clock_rollback: false,
    }
}

#[cfg(test)]
pub fn set_last_online_for_tests(
    server_scope: &str,
    email: &str,
    last_online_at: i64,
    last_seen_clock_ms: i64,
) {
    let target = normalize_email(email);
    let mut data = load_store();
    if let Some(rec) = data
        .accounts
        .iter_mut()
        .find(|item| item.server_scope == server_scope && item.email == target)
    {
        rec.last_online_at = last_online_at;
        rec.last_seen_clock_ms = last_seen_clock_ms;
        rec.updated_at = last_online_at;
        let _ = save_store(&data);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn creates_local_identity_enforces_rate_limit_and_supports_sso_passcode_and_scope_isolation() {
        let dir = tempdir().unwrap();
        unsafe {
            std::env::set_var("MIPO_BROWSER_USER_DATA", dir.path());
        }

        // 1. First-install pure local identity creation (zero network required)
        let local_creds =
            create_local_identity("Local Alice", "alice@local.device", "local-pass-123").unwrap();
        assert!(local_creds.account.id < 0);

        let disk_raw = fs::read_to_string(store_path()).unwrap();
        assert!(crate::hardening::is_sealed_envelope(&disk_raw));
        assert!(!disk_raw.contains("local-pass-123"));
        assert!(!disk_raw.contains("alice@local.device"));
        assert!(!disk_raw.contains("allowCustomServer"));
        let opened = crate::hardening::open_hardware_bound(OFFLINE_ACCOUNTS_DOMAIN, &disk_raw).unwrap();
        let opened_str = String::from_utf8(opened.to_vec()).unwrap();
        assert!(!opened_str.contains("local-pass-123"));
        assert!(opened_str.contains("$argon2id$"));

        // Strictly isolated by server_scope: official scope cannot see local_only identity!
        assert!(verify_and_load("official", "alice@local.device", "local-pass-123").unwrap().is_none());

        // 2. Rate limiting triggers after 5 wrong attempts!
        for i in 1..=4 {
            let err = verify_and_load("local_only", "alice@local.device", "wrong").unwrap_err();
            assert_eq!(err.code, "INVALID_CREDENTIALS", "attempt {i}");
        }
        let locked = verify_and_load("local_only", "alice@local.device", "wrong").unwrap_err();
        assert_eq!(locked.code, "OFFLINE_AUTH_RATE_LIMITED");
        // Even correct password is blocked during lockout window!
        let still_locked =
            verify_and_load("local_only", "alice@local.device", "local-pass-123").unwrap_err();
        assert_eq!(still_locked.code, "OFFLINE_AUTH_RATE_LIMITED");

        // 3. Independent local unlock passcode for OAuth/SSO user (no password hash).
        let sso_creds = Credentials {
            server: "https://api.example.test/".to_owned(),
            session_token: "sso-tok".to_owned(),
            memory_token: String::new(),
            key_id: String::new(),
            key: String::new(),
            account: AccountInfo {
                id: 77,
                username: "sso-bob".to_owned(),
                email: Some("bob@corp.example".to_owned()),
                avatar: "person".to_owned(),
                display_name: "Bob SSO".to_owned(),
                role: "user".to_owned(),
                super_admin: false,
                allow_custom_server: false,
                allow_app_market: false,
                allow_skill_market: false,
                allow_major_upgrade: false,
            },
            expires_at: now_ms() + 60_000,
        };
        set_local_passcode("official", &sso_creds, "unlock-pin-999").unwrap();
        assert!(has_local_passcode("official", Some("bob@corp.example")));
        let (unlocked, _) =
            verify_and_load("official", "bob@corp.example", "unlock-pin-999")
                .unwrap()
                .unwrap();
        assert_eq!(unlocked.account.id, 77);

        // 4. Sign-out online clears remote token ONLY, keeping local unlock functional!
        clear_remote_tokens_keep_local("official", "bob@corp.example");
        let (after_signout, _) =
            verify_and_load("official", "bob@corp.example", "unlock-pin-999")
                .unwrap()
                .unwrap();
        assert!(after_signout.session_token.is_empty());
        assert_eq!(after_signout.account.username, "sso-bob");

        // 5. Explicit delete removes ONLY that scoped local account.
        assert!(delete_local_account("official", "bob@corp.example"));
        assert!(verify_and_load("official", "bob@corp.example", "unlock-pin-999").unwrap().is_none());

        // 6. 30-day offline grace window + monotonic clock rollback protection!
        let grace_creds = Credentials {
            server: "https://api.example.test/".to_owned(),
            session_token: "tok".to_owned(),
            memory_token: String::new(),
            key_id: String::new(),
            key: String::new(),
            account: AccountInfo {
                id: 88,
                username: "grace-user".to_owned(),
                email: Some("grace@corp.example".to_owned()),
                avatar: "person".to_owned(),
                display_name: "Grace User".to_owned(),
                role: "user".to_owned(),
                super_admin: false,
                allow_custom_server: false,
                allow_app_market: false,
                allow_skill_market: false,
                allow_major_upgrade: false,
            },
            expires_at: now_ms() + server_config::OFFLINE_GRACE_MS,
        };
        assert!(upsert_after_online_sign_in(
            "official",
            &grace_creds,
            "grace@corp.example",
            "grace-pass-123",
            false
        ));
        let t0 = 1_800_000_000_000_i64;
        set_last_online_for_tests("official", "grace@corp.example", t0, t0);
        // Day 29: still valid with 1 day remaining.
        let day29 = evaluate_offline_grace(
            "official",
            Some("grace@corp.example"),
            0,
            Some(t0 + 29 * 86_400_000),
        );
        assert!(!day29.expired);
        assert_eq!(day29.days_remaining, 1);
        assert!(!day29.clock_rollback);

        // Clock rolled back by 2 days -> rejected via monotonic last_seen_clock_ms!
        let rollback = evaluate_offline_grace(
            "official",
            Some("grace@corp.example"),
            0,
            Some(t0 + 27 * 86_400_000),
        );
        assert!(rollback.expired);
        assert!(rollback.clock_rollback);

        // Day 31: grace expired -> requires online re-login!
        let day31 = evaluate_offline_grace(
            "official",
            Some("grace@corp.example"),
            0,
            Some(t0 + 31 * 86_400_000),
        );
        assert!(day31.expired);
        assert_eq!(day31.days_remaining, 0);

        unsafe {
            std::env::remove_var("MIPO_BROWSER_USER_DATA");
        }
    }
}
