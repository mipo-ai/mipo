//! Client-side Ed25519 signed license verification, tamper detection, and
//! per-server offline license storage.
//!
//! Security properties:
//! - Verifies Ed25519 signature over `b"mipo-license-v1\0" || payload_canonical`
//!   against pinned trusted public key(s). NEVER trusts arbitrary public keys
//!   supplied inside a license envelope.
//! - Rejects any tampered payload field (`canonical_json(payload) != payload_canonical`
//!   or invalid Ed25519 signature -> `LICENSE_TAMPERED`).
//! - Perpetual buyout licenses (`license_type == "perpetual"`, `expires_at == None`)
//!   remain valid offline indefinitely without requiring periodic phone-home to
//!   the official server.
//! - Enterprise / subscription / trial licenses enforce `expires_at`,
//!   `offline_allowed`, `device_policy.bound_device_ids`, and monotonic clock
//!   rollback checks (`last_seen_clock_ms`).
//! - Honest offline limitation: offline clients cannot instantaneously detect
//!   remote refunds or revocations until they reconnect online.

use crate::error::HostError;
use crate::server_config;
use crate::store;
use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use ring::signature::{ED25519, UnparsedPublicKey};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub const LICENSE_DOMAIN_V1: &[u8] = b"mipo-license-v1\0";
pub const ENTITLEMENT_DOMAIN_V1: &[u8] = b"mipo-entitlement-v1\0";
const LICENSE_STORE_DOMAIN: &[u8] = b"mipo-license-store-v2\0";
const TRIAL_ANCHOR_DOMAIN: &[u8] = b"mipo-trial-anchor-v1\0";
/// Free trial duration for unlicensed installations: 90 days (3 months).
pub const FREE_TRIAL_DAYS: i64 = 90;
pub const FREE_TRIAL_DURATION_MS: i64 = FREE_TRIAL_DAYS * 24 * 60 * 60 * 1000;
/// Warn the user gently in the final 15 days before mandatory license enforcement.
pub const TRIAL_EXPIRING_SOON_DAYS: i64 = 15;
/// Allow small NTP clock skew (5 minutes) before flagging backward clock manipulation.
const CLOCK_ROLLBACK_TOLERANCE_MS: i64 = 5 * 60 * 1000;

#[cfg(any(feature = "commercial-sync", feature = "commercial-market"))]
fn official_license_key_id() -> String {
    crate::commercial_endpoints::official_license_key_id()
}

#[cfg(not(any(feature = "commercial-sync", feature = "commercial-market")))]
fn official_license_key_id() -> String {
    std::env::var("MIPO_LICENSE_KEY_ID")
        .ok()
        .map(|s| s.trim().to_owned())
        .unwrap_or_default()
}

/// Verifying public key (`official-full` delegates to closed obfuscated authority;
/// `opensource-core` allows optional self-hosted authority configuration via environment).
#[cfg(any(feature = "commercial-sync", feature = "commercial-market"))]
pub(crate) fn official_license_public_key() -> String {
    crate::commercial_endpoints::official_license_public_key()
}

#[cfg(not(any(feature = "commercial-sync", feature = "commercial-market")))]
pub(crate) fn official_license_public_key() -> String {
    std::env::var("MIPO_LICENSE_PUBLIC_KEY")
        .ok()
        .map(|s| s.trim().to_owned())
        .unwrap_or_default()
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntitledSubApp {
    pub app_id: String,
    pub billing_mode: String,
    pub license_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<i64>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntitlementPayload {
    pub schema_version: u32,
    pub user_id: i64,
    pub email_hash: String,
    pub super_admin: bool,
    pub device_id: String,
    pub server_policy: String,
    pub allow_custom_server: bool,
    pub allow_app_market: bool,
    pub allow_skill_market: bool,
    pub allow_major_upgrade: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entitled_major_version: Option<u32>,
    #[serde(default)]
    pub entitled_subapps: Vec<EntitledSubApp>,
    #[serde(default)]
    pub revocation_epoch: i64,
    #[serde(default)]
    pub pro_includes_paid_subapps: bool,
    pub issued_at: i64,
    pub expires_at: i64,
    pub issuer_key_id: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignedEntitlementToken {
    pub payload: EntitlementPayload,
    pub payload_canonical: String,
    pub signature: String,
    pub algorithm: String,
    pub key_id: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DevicePolicy {
    pub max_devices: i64,
    #[serde(default)]
    pub bound_device_ids: Vec<String>,
}

fn default_perpetual_duration() -> String {
    "perpetual".to_owned()
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EntitlementGrant {
    pub target: String,
    pub kind: String,
    #[serde(default = "default_perpetual_duration")]
    pub duration: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quantity: Option<i64>,
    #[serde(default)]
    pub requires_online_attestation: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyState {
    Active,
    VerifyOnly,
    Revoked,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyringEntry {
    pub key_id: String,
    pub public_key_b64: String,
    pub state: KeyState,
    pub note: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LicensePayload {
    pub schema_version: u32,
    pub license_id: String,
    pub subject_user_id: Option<i64>,
    pub subject_email: String,
    pub subject_org: Option<String>,
    pub product_code: String,
    pub scopes: Vec<String>,
    pub license_type: String,
    pub issued_at: i64,
    pub not_before: i64,
    pub expires_at: Option<i64>,
    pub offline_allowed: bool,
    pub device_policy: DevicePolicy,
    pub issuer_key_id: String,
    /// For perpetual one-time buyouts: highest major version entitled for free updates
    /// (e.g. `Some(1)` allows `1.x.y`, blocks `2.0.0+`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entitled_major_version: Option<u32>,
    /// Schema v2 extensible multi-dimensional entitlements (single-app, bundle, perpetual, fixed-term, capacity).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entitlements: Vec<EntitlementGrant>,
    /// Honest verification trust mode: `"offline_ed25519"` or `"online_attested"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verification_mode: Option<String>,
    /// Grant channel (e.g. `"sponsor"`, `"pr_contribution"`, `"article"`, `"video"`, `"manual_grant"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignedLicenseEnvelope {
    pub payload: LicensePayload,
    pub payload_canonical: String,
    pub signature: String,
    pub algorithm: String,
    pub key_id: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredActivationKey {
    pub license_id: String,
    pub key: String,
    pub key_preview: String,
    pub product_code: String,
    pub max_devices: i64,
    #[serde(default)]
    pub bound_device_ids: Vec<String>,
    pub activated_at_ms: i64,
}

#[derive(Default, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct ScopedLicenseStore {
    last_seen_clock_ms: i64,
    licenses: Vec<SignedLicenseEnvelope>,
    #[serde(default)]
    activation_key: Option<StoredActivationKey>,
    #[serde(default)]
    activation_keys: Vec<StoredActivationKey>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VerifiedLicenseView {
    pub license_id: String,
    pub product_code: String,
    pub scopes: Vec<String>,
    pub license_type: String,
    pub subject_email: String,
    pub subject_org: Option<String>,
    pub issued_at: i64,
    pub expires_at: Option<i64>,
    pub offline_allowed: bool,
    pub entitled_major_version: Option<u32>,
    pub entitlements: Vec<EntitlementGrant>,
    pub verification_mode: String,
    pub offline_limitations: String,
    pub valid: bool,
    pub status: String,
    pub reason: String,
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

pub fn canonical_json(value: &Value) -> String {
    fn write_sorted(value: &Value, out: &mut String) {
        match value {
            Value::Object(map) => {
                out.push('{');
                let mut keys: Vec<&String> = map.keys().collect();
                keys.sort();
                for (i, k) in keys.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    out.push_str(&serde_json::to_string(k).unwrap_or_default());
                    out.push(':');
                    write_sorted(&map[*k], out);
                }
                out.push('}');
            }
            Value::Array(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    write_sorted(item, out);
                }
                out.push(']');
            }
            other => out.push_str(&other.to_string()),
        }
    }
    let mut out = String::new();
    write_sorted(value, &mut out);
    out
}

/// Multi-key Ed25519 verification keyring supporting Active, VerifyOnly (key rotation
/// without breaking historical perpetual licenses), and Revoked key states.
pub fn license_keyring() -> Vec<KeyringEntry> {
    let mut entries = Vec::new();
    let default_kid = official_license_key_id();
    let default_pk = official_license_public_key();
    if !default_kid.is_empty() && !default_pk.is_empty() {
        entries.push(KeyringEntry {
            key_id: default_kid,
            public_key_b64: default_pk,
            state: KeyState::Active,
            note: "Primary Ed25519 signing authority".to_owned(),
        });
    }
    // Additional keyring entries are ONLY allowed in debug builds / unit tests —
    // NEVER in release binaries, preventing env-var key injection attacks.
    // Supports `<key_id>[:active|:verify_only|:revoked]=<base64_pk>`.
    if crate::hardening::allow_dev_env_overrides()
        && let Ok(extra) = std::env::var("MIPO_LICENSE_TRUSTED_PUBLIC_KEYS")
    {
        for entry in extra.split(',') {
            if let Some((k_spec, v)) = entry.trim().split_once('=') {
                let (kid, state) = match k_spec.trim().split_once(':') {
                    Some((k, st)) => {
                        let parsed = match st.trim().to_ascii_lowercase().as_str() {
                            "verify_only" | "verify-only" => KeyState::VerifyOnly,
                            "revoked" => KeyState::Revoked,
                            _ => KeyState::Active,
                        };
                        (k.trim(), parsed)
                    }
                    None => (k_spec.trim(), KeyState::Active),
                };
                let pk = v.trim();
                if !kid.is_empty() && !pk.is_empty() {
                    if let Some(existing) = entries.iter_mut().find(|e| e.key_id == kid) {
                        existing.public_key_b64 = pk.to_owned();
                        existing.state = state;
                    } else {
                        entries.push(KeyringEntry {
                            key_id: kid.to_owned(),
                            public_key_b64: pk.to_owned(),
                            state,
                            note: "Test/dev keyring override".to_owned(),
                        });
                    }
                }
            }
        }
    }
    entries
}

fn find_keyring_entry(key_id: &str) -> Option<KeyringEntry> {
    license_keyring().into_iter().find(|e| e.key_id == key_id)
}

#[allow(dead_code)]
fn trusted_public_keys() -> HashMap<String, String> {
    license_keyring()
        .into_iter()
        .filter(|e| e.state != KeyState::Revoked)
        .map(|e| (e.key_id, e.public_key_b64))
        .collect()
}

fn sha256_hex_lower(input: &str) -> String {
    let digest = Sha256::digest(input.trim().to_ascii_lowercase().as_bytes());
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

/// Cryptographically verify a server-issued Ed25519 entitlement attestation token.
/// Rejects forged/MITM'd privilege flags, mismatched email/device bindings, and expired tokens.
pub fn verify_entitlement_token<'a>(
    token: &'a SignedEntitlementToken,
    expected_identity: Option<&str>,
    expected_device_id: &str,
    now: i64,
) -> Result<&'a EntitlementPayload, HostError> {
    if token.algorithm != "ed25519"
        || (token.payload.schema_version != 1 && token.payload.schema_version != 2)
    {
        return Err(HostError::new(
            "ENTITLEMENT_FORMAT_INVALID",
            "Unsupported entitlement token format",
        ));
    }
    if token.key_id != token.payload.issuer_key_id {
        return Err(HostError::new(
            "ENTITLEMENT_TAMPERED",
            "Entitlement key ID mismatch",
        ));
    }
    let recomputed = canonical_json(&serde_json::to_value(&token.payload)?);
    if recomputed != token.payload_canonical {
        return Err(HostError::new(
            "ENTITLEMENT_TAMPERED",
            "Entitlement payload does not match signed canonical bytes",
        ));
    }
    let Some(entry) = find_keyring_entry(&token.key_id) else {
        return Err(HostError::new(
            "ENTITLEMENT_UNTRUSTED_KEY",
            "Entitlement token was not signed by a trusted authority key",
        ));
    };
    if entry.state == KeyState::Revoked {
        return Err(HostError::new(
            "ENTITLEMENT_KEY_REVOKED",
            "Entitlement signing key has been revoked",
        ));
    }
    let pk_bytes = B64
        .decode(&entry.public_key_b64)
        .map_err(|_| HostError::new("ENTITLEMENT_UNTRUSTED_KEY", "Invalid trusted public key"))?;
    let sig_bytes = B64
        .decode(&token.signature)
        .map_err(|_| HostError::new("ENTITLEMENT_TAMPERED", "Malformed Ed25519 signature"))?;
    let mut msg =
        Vec::with_capacity(ENTITLEMENT_DOMAIN_V1.len() + token.payload_canonical.len());
    msg.extend_from_slice(ENTITLEMENT_DOMAIN_V1);
    msg.extend_from_slice(token.payload_canonical.as_bytes());
    UnparsedPublicKey::new(&ED25519, pk_bytes)
        .verify(&msg, &sig_bytes)
        .map_err(|_| {
            HostError::new(
                "ENTITLEMENT_TAMPERED",
                "Entitlement cryptographic signature verification failed",
            )
        })?;
    if let Some(identity) = expected_identity.map(str::trim).filter(|s| !s.is_empty())
        && token.payload.email_hash != sha256_hex_lower(identity)
    {
        return Err(HostError::new(
            "ENTITLEMENT_SUBJECT_MISMATCH",
            "Entitlement token does not match the signed-in account",
        ));
    }
    if !token.payload.device_id.trim().is_empty()
        && !expected_device_id.trim().is_empty()
        && token.payload.device_id.trim() != expected_device_id.trim()
    {
        return Err(HostError::new(
            "ENTITLEMENT_DEVICE_MISMATCH",
            "Entitlement token is bound to a different device",
        ));
    }
    if now > token.payload.expires_at {
        return Err(HostError::new(
            "ENTITLEMENT_EXPIRED",
            "Signed entitlement token has expired",
        ));
    }
    if token.payload.issued_at > now + CLOCK_ROLLBACK_TOLERANCE_MS {
        return Err(HostError::new(
            "ENTITLEMENT_CLOCK_ROLLBACK",
            "System clock appears behind the entitlement issue timestamp",
        ));
    }
    Ok(&token.payload)
}

/// Cryptographically verify Ed25519 signature + canonical payload integrity (Schema v1 & v2).
pub fn verify_signature(envelope: &SignedLicenseEnvelope) -> Result<(), HostError> {
    if envelope.algorithm != "ed25519"
        || (envelope.payload.schema_version != 1 && envelope.payload.schema_version != 2)
    {
        return Err(HostError::new(
            "LICENSE_FORMAT_INVALID",
            "Unsupported license format or signature algorithm",
        ));
    }
    if envelope.key_id != envelope.payload.issuer_key_id {
        return Err(HostError::new(
            "LICENSE_TAMPERED",
            "License key identifier mismatch",
        ));
    }
    let Some(entry) = find_keyring_entry(&envelope.key_id) else {
        return Err(HostError::new(
            "LICENSE_UNTRUSTED_KEY",
            "License was not signed by a trusted authority key",
        ));
    };
    if entry.state == KeyState::Revoked {
        return Err(HostError::new(
            "LICENSE_KEY_REVOKED",
            "Signing key has been revoked",
        ));
    }
    let val = serde_json::to_value(&envelope.payload)?;
    if canonical_json(&val) != envelope.payload_canonical {
        return Err(HostError::new(
            "LICENSE_TAMPERED",
            "License payload was modified after signing",
        ));
    }
    let pk_bytes = B64
        .decode(&entry.public_key_b64)
        .map_err(|_| HostError::new("LICENSE_UNTRUSTED_KEY", "Invalid trusted public key"))?;
    let sig_bytes = B64
        .decode(&envelope.signature)
        .map_err(|_| HostError::new("LICENSE_TAMPERED", "Malformed Ed25519 signature"))?;
    let mut msg = Vec::with_capacity(LICENSE_DOMAIN_V1.len() + envelope.payload_canonical.len());
    msg.extend_from_slice(LICENSE_DOMAIN_V1);
    msg.extend_from_slice(envelope.payload_canonical.as_bytes());
    UnparsedPublicKey::new(&ED25519, pk_bytes)
        .verify(&msg, &sig_bytes)
        .map_err(|_| {
            HostError::new(
                "LICENSE_TAMPERED",
                "License cryptographic signature verification failed",
            )
        })
}

fn license_store_path(scope_id: &str) -> PathBuf {
    let clean: String = scope_id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    store::browser_data_home()
        .join("licenses")
        .join(format!("{clean}.json"))
}

fn load_store(scope_id: &str) -> ScopedLicenseStore {
    let path = license_store_path(scope_id);
    let Ok(raw) = fs::read_to_string(&path) else {
        return ScopedLicenseStore::default();
    };
    let json_text = if crate::hardening::is_sealed_envelope(&raw) {
        let Ok(plain) = crate::hardening::open_hardware_bound(LICENSE_STORE_DOMAIN, &raw) else {
            return ScopedLicenseStore::default();
        };
        let Ok(s) = String::from_utf8(plain.to_vec()) else {
            return ScopedLicenseStore::default();
        };
        s
    } else {
        raw
    };
    serde_json::from_str::<ScopedLicenseStore>(&json_text).unwrap_or_default()
}

fn save_store(scope_id: &str, data: &ScopedLicenseStore) -> Result<(), HostError> {
    let path = license_store_path(scope_id);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|_| HostError::new("IO_ERROR", "Unable to create license directory"))?;
        store::restrict_dir_pub(parent);
    }
    let text = serde_json::to_string_pretty(data)?;
    let sealed = crate::hardening::seal_hardware_bound(LICENSE_STORE_DOMAIN, text.as_bytes())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, format!("{sealed}\n"))
        .map_err(|_| HostError::new("IO_ERROR", "Unable to write license file"))?;
    store::restrict_file_pub(&tmp);
    #[cfg(windows)]
    if path.exists() {
        let _ = fs::remove_file(&path);
    }
    fs::rename(&tmp, &path)
        .map_err(|_| HostError::new("IO_ERROR", "Unable to save license file"))?;
    store::restrict_file_pub(&path);
    Ok(())
}

/// Evaluate one signed license against signature, device policy, offline policy,
/// validity period, and monotonic clock rollback protection.
pub fn evaluate_envelope(
    envelope: &SignedLicenseEnvelope,
    device_id: &str,
    is_offline: bool,
    last_seen_clock_ms: i64,
    now: i64,
) -> VerifiedLicenseView {
    let requires_online = !envelope.payload.offline_allowed
        || envelope.payload.verification_mode.as_deref() == Some("online_attested")
        || envelope
            .payload
            .entitlements
            .iter()
            .any(|g| g.requires_online_attestation);
    let mode_str = if requires_online {
        "online_attested".to_owned()
    } else {
        "offline_ed25519".to_owned()
    };
    let limitations_str = if requires_online {
        "需连接官方服务器进行实时撤销状态、配额与换机失效校验。".to_owned()
    } else {
        "纯离线 Ed25519 密钥可在本机无网无登录验证，但不支持实时吊销与卸载后跨设备强制失效。".to_owned()
    };
    let make_view = |valid: bool, status: &str, reason: &str| VerifiedLicenseView {
        license_id: envelope.payload.license_id.clone(),
        product_code: envelope.payload.product_code.clone(),
        scopes: envelope.payload.scopes.clone(),
        license_type: envelope.payload.license_type.clone(),
        subject_email: envelope.payload.subject_email.clone(),
        subject_org: envelope.payload.subject_org.clone(),
        issued_at: envelope.payload.issued_at,
        expires_at: envelope.payload.expires_at,
        offline_allowed: envelope.payload.offline_allowed,
        entitled_major_version: envelope.payload.entitled_major_version,
        entitlements: envelope.payload.entitlements.clone(),
        verification_mode: mode_str.clone(),
        offline_limitations: limitations_str.clone(),
        valid,
        status: status.to_owned(),
        reason: reason.to_owned(),
    };

    if let Err(err) = verify_signature(envelope) {
        return make_view(false, "tampered", &err.message);
    }
    let p = &envelope.payload;
    if !p.device_policy.bound_device_ids.is_empty()
        && !p
            .device_policy
            .bound_device_ids
            .iter()
            .any(|id| id == device_id)
    {
        return make_view(false, "device_mismatch", "此授权已绑定其他设备，当前设备未在授权列表内");
    }
    if is_offline && !p.offline_allowed {
        return make_view(false, "offline_not_allowed", "该订阅授权策略要求在线校验，不允许离线使用");
    }
    if now + CLOCK_ROLLBACK_TOLERANCE_MS < p.not_before {
        return make_view(false, "not_yet_valid", "授权尚未到生效时间");
    }
    if let Some(exp) = p.expires_at {
        let effective_now = now.max(last_seen_clock_ms);
        if effective_now > exp {
            return make_view(false, "expired", "授权已过期");
        }
        if last_seen_clock_ms > 0 && now + CLOCK_ROLLBACK_TOLERANCE_MS < last_seen_clock_ms {
            return make_view(
                false,
                "clock_rollback",
                "检测到本机系统时间异常回拨，限时授权已暂停，请校准系统时间",
            );
        }
    }
    make_view(true, "active", "")
}

/// Sync server-returned signed licenses into scoped local storage.
/// Note: previously verified perpetual buyout licenses imported or issued earlier
/// are NOT silently wiped if the server stops selling new licenses (only replaced
/// if an updated envelope with the same license_id is received).
pub fn sync_from_server(
    scope_id: &str,
    envelopes: &[SignedLicenseEnvelope],
) -> Result<usize, HostError> {
    let now = now_ms();
    let mut store = load_store(scope_id);
    if now > store.last_seen_clock_ms {
        store.last_seen_clock_ms = now;
    }
    let incoming_ids: std::collections::HashSet<&str> = envelopes
        .iter()
        .map(|e| e.payload.license_id.as_str())
        .collect();
    // Refresh server-managed auto-policy envelopes (`lic_auto_*`) when admin changes policy,
    // while NEVER silently deleting explicit perpetual buyout licenses imported or issued earlier.
    store.licenses.retain(|existing| {
        !existing.payload.license_id.starts_with("lic_auto_")
            || incoming_ids.contains(existing.payload.license_id.as_str())
    });
    let mut verified_count = 0usize;
    for env in envelopes {
        if verify_signature(env).is_ok() {
            verified_count += 1;
            if let Some(existing) = store
                .licenses
                .iter_mut()
                .find(|l| l.payload.license_id == env.payload.license_id)
            {
                *existing = env.clone();
            } else {
                store.licenses.push(env.clone());
            }
        }
    }
    save_store(scope_id, &store)?;
    Ok(verified_count)
}

/// Import and verify a signed license JSON string locally (works 100% offline!).
pub fn import_license_json(
    scope_id: &str,
    raw_json: &str,
    device_id: &str,
    is_offline: bool,
) -> Result<VerifiedLicenseView, HostError> {
    let envelope: SignedLicenseEnvelope = serde_json::from_str(raw_json.trim()).map_err(|_| {
        HostError::new("LICENSE_FORMAT_INVALID", "授权文件不是有效的签名 JSON 格式")
    })?;
    verify_signature(&envelope)?;
    let now = now_ms();
    let mut store = load_store(scope_id);
    let view = evaluate_envelope(&envelope, device_id, is_offline, store.last_seen_clock_ms, now);
    if !view.valid {
        return Err(HostError::new("LICENSE_INVALID", view.reason));
    }
    if now > store.last_seen_clock_ms {
        store.last_seen_clock_ms = now;
    }
    if let Some(existing) = store
        .licenses
        .iter_mut()
        .find(|l| l.payload.license_id == envelope.payload.license_id)
    {
        *existing = envelope;
    } else {
        store.licenses.push(envelope);
    }
    save_store(scope_id, &store)?;
    Ok(view)
}

/// Persist a server-issued Ed25519 license envelope obtained via single-device License Key
/// activation alongside the hardware-sealed activation key (used for one-click self-service
/// device release / transfer).
pub fn save_activated_key(
    scope_id: &str,
    envelope: SignedLicenseEnvelope,
    raw_key: &str,
    key_preview: &str,
    device_id: &str,
) -> Result<VerifiedLicenseView, HostError> {
    verify_signature(&envelope)?;
    let now = now_ms();
    let mut store = load_store(scope_id);
    let view = evaluate_envelope(&envelope, device_id, false, store.last_seen_clock_ms, now);
    if !view.valid {
        return Err(HostError::new("LICENSE_INVALID", view.reason));
    }
    if now > store.last_seen_clock_ms {
        store.last_seen_clock_ms = now;
    }
    let stored_meta = StoredActivationKey {
        license_id: envelope.payload.license_id.clone(),
        key: raw_key.trim().to_ascii_uppercase(),
        key_preview: key_preview.to_owned(),
        product_code: envelope.payload.product_code.clone(),
        max_devices: envelope.payload.device_policy.max_devices,
        bound_device_ids: envelope.payload.device_policy.bound_device_ids.clone(),
        activated_at_ms: now,
    };
    if let Some(uid) = envelope.payload.subject_user_id.filter(|id| *id > 0)
        && envelope
            .payload
            .scopes
            .iter()
            .any(|s| s.starts_with("subapp:") || s == "pro")
    {
        save_account_subapp_envelope(uid, envelope.clone());
    }
    if let Some(existing) = store
        .licenses
        .iter_mut()
        .find(|l| l.payload.license_id == envelope.payload.license_id)
    {
        *existing = envelope;
    } else {
        store.licenses.push(envelope);
    }
    if let Some(existing_key) = store
        .activation_keys
        .iter_mut()
        .find(|k| k.license_id == stored_meta.license_id)
    {
        *existing_key = stored_meta.clone();
    } else {
        store.activation_keys.push(stored_meta.clone());
    }
    if store.activation_key.is_none() || stored_meta.product_code == "mipo.pro.perpetual" {
        store.activation_key = Some(stored_meta);
    }
    save_store(scope_id, &store)?;
    Ok(view)
}

/// Remove a deactivated/released key-bound license from all local scopes while
/// preserving any other independently activated sub-app or main perpetual licenses.
pub fn remove_activated_key(scope_id: &str, license_id: Option<&str>) -> Result<(), HostError> {
    let mut scopes = vec![scope_id];
    if !scopes.contains(&server_config::MODE_OFFICIAL) {
        scopes.push(server_config::MODE_OFFICIAL);
    }
    if !scopes.contains(&server_config::MODE_LOCAL_ONLY) {
        scopes.push(server_config::MODE_LOCAL_ONLY);
    }
    for sc in scopes {
        let mut store = load_store(sc);
        let target_id = license_id
            .map(ToOwned::to_owned)
            .or_else(|| store.activation_key.as_ref().map(|k| k.license_id.clone()))
            .or_else(|| store.activation_keys.first().map(|k| k.license_id.clone()));
        let mut changed = false;
        if let Some(ref tid) = target_id {
            let before = store.licenses.len();
            store.licenses.retain(|l| l.payload.license_id != *tid);
            if store.licenses.len() != before {
                changed = true;
            }
            let keys_before = store.activation_keys.len();
            store.activation_keys.retain(|k| k.license_id != *tid);
            if store.activation_keys.len() != keys_before {
                changed = true;
            }
            if store
                .activation_key
                .as_ref()
                .is_some_and(|k| k.license_id == *tid)
            {
                store.activation_key = store
                    .activation_keys
                    .iter()
                    .find(|k| k.product_code == "mipo.pro.perpetual")
                    .or_else(|| store.activation_keys.first())
                    .cloned();
                changed = true;
            }
        } else if store.activation_key.is_some() || !store.activation_keys.is_empty() {
            store.activation_key = None;
            store.activation_keys.clear();
            changed = true;
        }
        if changed {
            save_store(sc, &store)?;
        }
    }
    Ok(())
}

/// Load all hardware-sealed activation keys stored across relevant scopes, deduplicated by license_id.
pub fn load_all_stored_activation_keys(scope_id: &str) -> Vec<StoredActivationKey> {
    let mut scopes = vec![scope_id];
    if !scopes.contains(&server_config::MODE_OFFICIAL) {
        scopes.push(server_config::MODE_OFFICIAL);
    }
    if !scopes.contains(&server_config::MODE_LOCAL_ONLY) {
        scopes.push(server_config::MODE_LOCAL_ONLY);
    }
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for sc in scopes {
        let store = load_store(sc);
        for meta in store.activation_keys {
            if seen.insert(meta.license_id.clone()) {
                out.push(meta);
            }
        }
        if let Some(meta) = store.activation_key
            && seen.insert(meta.license_id.clone())
        {
            out.push(meta);
        }
    }
    out
}

/// Load a specific stored activation key by license_id (or the primary/first key if None).
pub fn load_stored_activation_key_by_id(
    scope_id: &str,
    license_id: Option<&str>,
) -> Option<StoredActivationKey> {
    let all = load_all_stored_activation_keys(scope_id);
    if let Some(target) = license_id.map(str::trim).filter(|s| !s.is_empty()) {
        return all.into_iter().find(|k| k.license_id == target);
    }
    all.iter()
        .find(|k| k.product_code == "mipo.pro.perpetual")
        .cloned()
        .or_else(|| all.into_iter().next())
}

/// Load the currently active hardware-sealed activation key metadata (if activated via key).
pub fn load_stored_activation_key(scope_id: &str) -> Option<StoredActivationKey> {
    load_stored_activation_key_by_id(scope_id, None)
}

/// Evaluate all locally cached licenses across relevant scope(s).
/// Official perpetual buyout licenses (e.g. `custom_server`, `official_subapps`)
/// remain valid even after switching to custom or local_only mode!
pub fn list_verified(scope_id: &str, device_id: &str, is_offline: bool) -> Vec<VerifiedLicenseView> {
    let now = now_ms();
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    let mut scopes_to_check: Vec<&str> = vec![scope_id];
    if !scopes_to_check.contains(&server_config::MODE_OFFICIAL) {
        scopes_to_check.push(server_config::MODE_OFFICIAL);
    }
    if !scopes_to_check.contains(&server_config::MODE_LOCAL_ONLY) {
        scopes_to_check.push(server_config::MODE_LOCAL_ONLY);
    }
    for sc in scopes_to_check {
        let mut store = load_store(sc);
        let clock_before = store.last_seen_clock_ms;
        if now > store.last_seen_clock_ms && !store.licenses.is_empty() {
            store.last_seen_clock_ms = now;
            let _ = save_store(sc, &store);
        }
        for env in &store.licenses {
            if !seen.insert(env.payload.license_id.clone()) {
                continue;
            }
            out.push(evaluate_envelope(env, device_id, is_offline, clock_before, now));
        }
    }
    out
}

fn view_grants_scope(v: &VerifiedLicenseView, scope: &str, now: i64) -> bool {
    if !v.valid {
        return false;
    }
    if v.scopes.iter().any(|s| s == scope) {
        return true;
    }
    v.entitlements.iter().any(|g| {
        let not_expired = g.expires_at.is_none_or(|exp| now <= exp);
        if !not_expired {
            return false;
        }
        g.target.eq_ignore_ascii_case(scope)
            || g.target
                .strip_prefix("feature:")
                .is_some_and(|f| f.eq_ignore_ascii_case(scope))
            || (scope == "pro" && g.kind == "bundle")
            || scope
                .strip_prefix("subapp:")
                .is_some_and(|app_id| {
                    g.target.eq_ignore_ascii_case(&format!("app:{app_id}"))
                        || g.target.eq_ignore_ascii_case(app_id)
                })
    })
}

pub fn has_valid_scope(scope: &str, scope_id: &str, device_id: &str, is_offline: bool) -> bool {
    let now = now_ms();
    list_verified(scope_id, device_id, is_offline)
        .into_iter()
        .any(|v| view_grants_scope(&v, scope, now))
}

/// Whether a verified license grants `memory_intelligence_pro` (either explicitly,
/// via unified `pro` scope / `mipo.pro.perpetual`, or via legacy contributor `pro` bundles).
/// Narrow add-on licenses (`custom_server`, `app_market`, `skill_market`, `major_upgrade`,
/// `private_deployment`, or single `subapp:*` grants) must NEVER auto-escalate to Pro.
pub fn view_grants_memory_intelligence_pro(v: &VerifiedLicenseView, now: i64) -> bool {
    if !v.valid {
        return false;
    }
    view_grants_scope(v, "memory_intelligence_pro", now)
        || view_grants_scope(v, "pro", now)
        || v.product_code.eq_ignore_ascii_case("mipo.pro.perpetual")
}

pub fn has_memory_intelligence_pro(scope_id: &str, device_id: &str, is_offline: bool) -> bool {
    let now = now_ms();
    list_verified(scope_id, device_id, is_offline)
        .into_iter()
        .any(|v| view_grants_memory_intelligence_pro(&v, now))
}

/// Whether this device holds any valid main software license (perpetual buyout,
/// pro, custom_server, app_market, private_deployment, bundle, or enterprise).
pub fn has_software_license(scope_id: &str, device_id: &str, is_offline: bool) -> bool {
    let now = now_ms();
    list_verified(scope_id, device_id, is_offline)
        .into_iter()
        .any(|v| {
            if !v.valid {
                return false;
            }
            let has_main_scope = [
                "pro",
                "app_market",
                "custom_server",
                "private_deployment",
                "enterprise",
            ]
            .iter()
            .any(|s| view_grants_scope(&v, s, now));
            let is_main_type = matches!(
                v.license_type.as_str(),
                "perpetual" | "private_deployment" | "enterprise"
            ) && !v.product_code.starts_with("mipo.subapp.");
            has_main_scope || is_main_type
        })
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct TrialAnchorRecord {
    schema_version: u32,
    first_used_at_ms: i64,
    last_seen_clock_ms: i64,
    #[serde(default)]
    clock_rollback_detected: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrialStatusView {
    /// "licensed" | "active" | "expiring_soon" | "expired"
    pub state: String,
    pub trial_days_total: i64,
    pub trial_days_used: i64,
    pub trial_days_remaining: i64,
    pub first_used_at_ms: i64,
    pub expires_at_ms: i64,
    pub expired: bool,
    pub requires_license: bool,
    pub clock_rollback: bool,
    pub message: String,
}

fn trial_anchor_paths() -> Vec<PathBuf> {
    let mut paths = vec![store::browser_data_home().join("licenses/trial-anchor.dat")];
    // Keep a redundant hardware-sealed copy in OS cache dir in production so clearing
    // the data directory alone does not silently reset the 3-month free trial.
    // Skipped in tests / custom MIPO_BROWSER_USER_DATA sandboxes for full isolation.
    if !cfg!(test)
        && std::env::var_os("MIPO_BROWSER_USER_DATA").is_none()
        && let Some(cache_dir) = dirs::cache_dir()
    {
        let mirror = cache_dir.join("mipo-ai/.runtime-epoch.dat");
        if !paths.contains(&mirror) {
            paths.push(mirror);
        }
    }
    paths
}

fn read_single_trial_anchor(path: &PathBuf) -> Option<TrialAnchorRecord> {
    let raw = fs::read_to_string(path).ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if crate::hardening::is_sealed_envelope(trimmed) {
        let plain = crate::hardening::open_hardware_bound(TRIAL_ANCHOR_DOMAIN, trimmed).ok()?;
        let rec = serde_json::from_slice::<TrialAnchorRecord>(&plain).ok()?;
        if rec.first_used_at_ms > 0 {
            Some(rec)
        } else {
            None
        }
    } else {
        None
    }
}

fn write_trial_anchor_to_paths(rec: &TrialAnchorRecord, paths: &[PathBuf]) {
    let Ok(plain) = serde_json::to_vec(rec) else {
        return;
    };
    let Ok(sealed) = crate::hardening::seal_hardware_bound(TRIAL_ANCHOR_DOMAIN, &plain) else {
        return;
    };
    for path in paths {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
            store::restrict_dir_pub(parent);
        }
        let tmp = path.with_extension("dat.tmp");
        if fs::write(&tmp, format!("{sealed}\n")).is_ok() {
            store::restrict_file_pub(&tmp);
            #[cfg(windows)]
            if path.exists() {
                let _ = fs::remove_file(path);
            }
            let _ = fs::rename(&tmp, path);
            store::restrict_file_pub(path);
        }
    }
}

/// Evaluate the 3-month (90-day) free trial status against a supplied wall-clock
/// timestamp (used directly by unit tests and `evaluate_trial_status`).
pub fn evaluate_trial_at(software_licensed: bool, now: i64) -> TrialStatusView {
    let paths = trial_anchor_paths();
    evaluate_trial_at_paths(software_licensed, now, &paths)
}

fn evaluate_trial_at_paths(software_licensed: bool, now: i64, paths: &[PathBuf]) -> TrialStatusView {
    let now = now.max(1);
    let mut earliest_first_ms: Option<i64> = None;
    let mut latest_seen_ms: i64 = 0;
    let mut rollback_prev = false;
    let mut valid_anchor_count = 0usize;

    for p in paths {
        if let Some(rec) = read_single_trial_anchor(p) {
            valid_anchor_count += 1;
            earliest_first_ms = Some(match earliest_first_ms {
                Some(prev) => prev.min(rec.first_used_at_ms),
                None => rec.first_used_at_ms,
            });
            latest_seen_ms = latest_seen_ms.max(rec.last_seen_clock_ms).max(rec.first_used_at_ms);
            rollback_prev |= rec.clock_rollback_detected;
        }
    }

    let first_used_at_ms = earliest_first_ms.unwrap_or(now);
    let rolled_back_now = latest_seen_ms > 0 && now + CLOCK_ROLLBACK_TOLERANCE_MS < latest_seen_ms;
    let clock_rollback = rolled_back_now || (rollback_prev && now < latest_seen_ms);
    let effective_now = now.max(latest_seen_ms).max(first_used_at_ms);

    let needs_persist = valid_anchor_count < paths.len()
        || earliest_first_ms.is_none()
        || effective_now > latest_seen_ms + 60_000
        || (rolled_back_now && !rollback_prev);
    if needs_persist {
        write_trial_anchor_to_paths(
            &TrialAnchorRecord {
                schema_version: 1,
                first_used_at_ms,
                last_seen_clock_ms: effective_now,
                clock_rollback_detected: clock_rollback,
            },
            paths,
        );
    }

    let expires_at_ms = first_used_at_ms.saturating_add(FREE_TRIAL_DURATION_MS);
    let elapsed_ms = (effective_now - first_used_at_ms).max(0);
    let day_ms: i64 = 24 * 60 * 60 * 1000;
    let trial_days_used = elapsed_ms / day_ms;
    let remaining_ms = (expires_at_ms - effective_now).max(0);
    let trial_days_remaining = if remaining_ms <= 0 {
        0
    } else {
        (remaining_ms + day_ms - 1) / day_ms
    };
    let is_expired = effective_now >= expires_at_ms;
    let trial_gate_active = crate::capabilities::has_trial_gate() && !server_config::is_offline_edition();

    if software_licensed {
        return TrialStatusView {
            state: "licensed".to_owned(),
            trial_days_total: FREE_TRIAL_DAYS,
            trial_days_used,
            trial_days_remaining,
            first_used_at_ms,
            expires_at_ms,
            expired: false,
            requires_license: false,
            clock_rollback: false,
            message: "已激活离线/云端签名授权，当前授权权益已生效。".to_owned(),
        };
    }

    // Open-source edition (`opensource-core` / `offline-edition`) is permanently exempt from the 90-day trial gate.
    if !trial_gate_active {
        return TrialStatusView {
            state: "free_core".to_owned(),
            trial_days_total: FREE_TRIAL_DAYS,
            trial_days_used,
            trial_days_remaining,
            first_used_at_ms,
            expires_at_ms,
            expired: false,
            requires_license: false,
            clock_rollback,
            message: "开源核心版永久免费离线可用，无体验期与授权限制。".to_owned(),
        };
    }

    // Official edition (`official-full`): 3-month (90-day) full experience, gentle warning in final 15 days,
    // license activation required starting Day 91 or on clock rollback (local encrypted data is always preserved).
    if is_expired || clock_rollback {
        let msg = if clock_rollback && !is_expired {
            "检测到系统时间异常回拨，请校准系统时间或激活永久授权后继续使用（本机加密记忆数据完整保留）。"
        } else {
            "3 个月（90 天）免费体验期已结束，请激活授权继续使用（本机加密记忆数据已完整保留）。"
        };
        return TrialStatusView {
            state: "expired".to_owned(),
            trial_days_total: FREE_TRIAL_DAYS,
            trial_days_used,
            trial_days_remaining: 0,
            first_used_at_ms,
            expires_at_ms,
            expired: true,
            requires_license: true,
            clock_rollback,
            message: msg.to_owned(),
        };
    }

    if trial_days_remaining <= 15 {
        return TrialStatusView {
            state: "expiring_soon".to_owned(),
            trial_days_total: FREE_TRIAL_DAYS,
            trial_days_used,
            trial_days_remaining,
            first_used_at_ms,
            expires_at_ms,
            expired: false,
            requires_license: false,
            clock_rollback: false,
            message: format!("3 个月免费体验期剩余 {trial_days_remaining} 天，到期后需激活授权继续使用。"),
        };
    }

    TrialStatusView {
        state: "active".to_owned(),
        trial_days_total: FREE_TRIAL_DAYS,
        trial_days_used,
        trial_days_remaining,
        first_used_at_ms,
        expires_at_ms,
        expired: false,
        requires_license: false,
        clock_rollback: false,
        message: format!("当前处于 3 个月免费体验期，剩余 {trial_days_remaining} 天。"),
    }
}

/// Evaluate current 3-month free trial / mandatory authorization status on this device.
pub fn evaluate_trial_status(software_licensed: bool) -> TrialStatusView {
    evaluate_trial_at(software_licensed, now_ms())
}

/// Extract a locally stored paid proof (activation key and/or Ed25519 signed license
/// envelope) authorizing private self-hosted server package downloads.
pub fn selfhost_unlock_proof(
    scope_id: &str,
    device_id: &str,
    is_offline: bool,
) -> (Option<String>, Option<SignedLicenseEnvelope>) {
    let now = now_ms();
    let mut scopes_to_check: Vec<&str> = vec![scope_id];
    if !scopes_to_check.contains(&server_config::MODE_OFFICIAL) {
        scopes_to_check.push(server_config::MODE_OFFICIAL);
    }
    if !scopes_to_check.contains(&server_config::MODE_LOCAL_ONLY) {
        scopes_to_check.push(server_config::MODE_LOCAL_ONLY);
    }

    let mut found_envelope: Option<SignedLicenseEnvelope> = None;
    let mut found_key: Option<String> = None;

    for sc in &scopes_to_check {
        let store = load_store(sc);
        let clock_before = store.last_seen_clock_ms;
        for env in &store.licenses {
            let view = evaluate_envelope(env, device_id, is_offline, clock_before, now);
            let allows = view.valid
                && (env.payload.license_type == "private_deployment"
                    || env.payload.scopes.iter().any(|s| {
                        matches!(
                            s.as_str(),
                            "custom_server" | "pro" | "private_deployment" | "enterprise"
                        )
                    }));
            if allows {
                let lid = env.payload.license_id.clone();
                if found_envelope.is_none() {
                    found_envelope = Some(env.clone());
                }
                if found_key.is_none() {
                    if let Some(k) = store
                        .activation_keys
                        .iter()
                        .find(|k| k.license_id == lid && !k.key.trim().is_empty())
                        .or_else(|| {
                            store
                                .activation_key
                                .as_ref()
                                .filter(|k| k.license_id == lid && !k.key.trim().is_empty())
                        })
                    {
                        found_key = Some(k.key.clone());
                    }
                }
            }
        }
    }

    if found_key.is_none() {
        if let Some(k) = load_stored_activation_key(scope_id)
            && !k.key.trim().is_empty()
            && !k.product_code.starts_with("mipo.subapp.")
        {
            found_key = Some(k.key);
        }
    }

    (found_key, found_envelope)
}

/// All individual sub-app IDs unlocked by active signed licenses (`subapp:<app_id>` scopes or Schema v2 entitlements).
pub fn unlocked_subapps(scope_id: &str, device_id: &str, is_offline: bool) -> Vec<String> {
    let now = now_ms();
    let mut out = Vec::new();
    for v in list_verified(scope_id, device_id, is_offline) {
        if !v.valid {
            continue;
        }
        for sc in &v.scopes {
            if let Some(app_id) = sc.strip_prefix("subapp:") {
                let cleaned = app_id.trim().to_ascii_lowercase();
                if !cleaned.is_empty() && !out.contains(&cleaned) {
                    out.push(cleaned);
                }
            }
        }
        for grant in &v.entitlements {
            if grant.expires_at.is_some_and(|exp| now > exp) {
                continue;
            }
            if grant.kind == "app" {
                let cleaned = grant
                    .target
                    .strip_prefix("app:")
                    .unwrap_or(&grant.target)
                    .trim()
                    .to_ascii_lowercase();
                if !cleaned.is_empty() && !out.contains(&cleaned) {
                    out.push(cleaned);
                }
            }
        }
    }
    out.sort();
    out
}

/// Whether the device holds an active license unlocking `app_id` (either via a
/// main perpetual/app_market buyout license, Schema v2 grant, or a dedicated `subapp:<app_id>` key).
#[cfg(test)]
pub fn has_subapp_license(
    app_id: &str,
    scope_id: &str,
    device_id: &str,
    is_offline: bool,
) -> bool {
    let now = now_ms();
    let target_scope = format!("subapp:{}", app_id.trim().to_ascii_lowercase());
    list_verified(scope_id, device_id, is_offline)
        .into_iter()
        .any(|v| {
            view_grants_scope(&v, "pro", now)
                || view_grants_scope(&v, "app_market", now)
                || view_grants_scope(&v, &target_scope, now)
        })
}

// ---------------------------------------------------------------------------
// v4.0 Persisted Signed Catalog Billing Snapshot + Account-Bound Paid Sub-App Guard
// ---------------------------------------------------------------------------

const CATALOG_BILLING_DOMAIN: &[u8] = b"mipo-catalog-billing-snapshot-v1\0";
const ACCOUNT_ENTITLEMENT_DOMAIN: &[u8] = b"mipo-account-entitlement-v2\0";

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct CatalogBillingSnapshot {
    sequence: u64,
    updated_at_ms: i64,
    billing_modes: HashMap<String, String>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct AccountEntitlementCache {
    user_id: i64,
    last_seen_clock_ms: i64,
    revocation_epoch: i64,
    entitlement_token: Option<SignedEntitlementToken>,
    subapp_envelopes: Vec<SignedLicenseEnvelope>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubAppEntitlementDecision {
    pub allowed: bool,
    pub app_id: String,
    pub billing_mode: String,
    pub account_bound: bool,
    pub requires_sign_in: bool,
    pub reason_code: String,
    pub message: String,
}

fn catalog_billing_snapshot_path() -> PathBuf {
    store::browser_data_home().join("platform/catalog-billing-snapshot.json")
}

fn account_entitlement_path(user_id: i64) -> PathBuf {
    store::browser_data_home().join(format!("licenses/acct-{user_id}.json"))
}

fn load_catalog_billing_snapshot() -> CatalogBillingSnapshot {
    let path = catalog_billing_snapshot_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return CatalogBillingSnapshot::default();
    };
    if crate::hardening::is_sealed_envelope(&raw) {
        crate::hardening::open_hardware_bound(CATALOG_BILLING_DOMAIN, &raw)
            .ok()
            .and_then(|plain| serde_json::from_slice::<CatalogBillingSnapshot>(&plain).ok())
            .unwrap_or_default()
    } else {
        serde_json::from_str::<CatalogBillingSnapshot>(&raw).unwrap_or_default()
    }
}

/// Persist verified Ed25519 catalog billing modes (`free` / `one_time` / `buyout`)
/// with monotonic `sequence` anti-rollback so offline launches never fail open.
pub fn persist_catalog_billing_snapshot(sequence: u64, modes: &[(String, String)]) {
    if sequence == 0 {
        return;
    }
    let existing = load_catalog_billing_snapshot();
    if sequence < existing.sequence {
        return;
    }
    let mut map = HashMap::new();
    for (app_id, mode) in modes {
        let id = app_id.trim().to_ascii_lowercase();
        let m = mode.trim().to_ascii_lowercase();
        if !id.is_empty() && matches!(m.as_str(), "free" | "one_time" | "buyout") {
            map.insert(id, m);
        }
    }
    let snap = CatalogBillingSnapshot {
        sequence,
        updated_at_ms: now_ms(),
        billing_modes: map,
    };
    let path = catalog_billing_snapshot_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
        store::restrict_dir_pub(parent);
    }
    if let Ok(plain) = serde_json::to_vec(&snap)
        && let Ok(sealed) = crate::hardening::seal_hardware_bound(CATALOG_BILLING_DOMAIN, &plain)
    {
        let tmp = path.with_extension("json.tmp");
        if fs::write(&tmp, sealed.as_bytes()).is_ok() {
            store::restrict_file_pub(&tmp);
            #[cfg(windows)]
            if path.exists() {
                let _ = fs::remove_file(&path);
            }
            let _ = fs::rename(&tmp, &path);
            store::restrict_file_pub(&path);
        }
    }
}

/// Returns the persisted signed catalog billing mode for `app_id` (`"free"` if absent).
pub fn persisted_subapp_billing_mode(app_id: &str) -> String {
    let key = app_id.trim().to_ascii_lowercase();
    load_catalog_billing_snapshot()
        .billing_modes
        .get(&key)
        .cloned()
        .unwrap_or_else(|| "free".to_owned())
}

/// Returns the full persisted signed catalog billing map (`app_id -> billing_mode`).
pub fn persisted_catalog_billing_map() -> HashMap<String, String> {
    load_catalog_billing_snapshot().billing_modes
}

fn load_account_entitlement_cache(user_id: i64) -> AccountEntitlementCache {
    if user_id <= 0 {
        return AccountEntitlementCache::default();
    }
    let path = account_entitlement_path(user_id);
    let Ok(raw) = fs::read_to_string(&path) else {
        return AccountEntitlementCache {
            user_id,
            ..Default::default()
        };
    };
    let parsed = if crate::hardening::is_sealed_envelope(&raw) {
        crate::hardening::open_hardware_bound(ACCOUNT_ENTITLEMENT_DOMAIN, &raw)
            .ok()
            .and_then(|plain| serde_json::from_slice::<AccountEntitlementCache>(&plain).ok())
    } else {
        serde_json::from_str::<AccountEntitlementCache>(&raw).ok()
    };
    parsed
        .filter(|c| c.user_id == user_id)
        .unwrap_or(AccountEntitlementCache {
            user_id,
            ..Default::default()
        })
}

fn save_account_entitlement_cache(cache: &AccountEntitlementCache) -> Result<(), HostError> {
    if cache.user_id <= 0 {
        return Ok(());
    }
    let path = account_entitlement_path(cache.user_id);
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
        store::restrict_dir_pub(parent);
    }
    let plain = serde_json::to_vec(cache)?;
    let sealed = crate::hardening::seal_hardware_bound(ACCOUNT_ENTITLEMENT_DOMAIN, &plain)?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, sealed.as_bytes())
        .map_err(|_| HostError::new("LICENSE_IO_ERROR", "无法写入账号级权益缓存"))?;
    store::restrict_file_pub(&tmp);
    #[cfg(windows)]
    if path.exists() {
        let _ = fs::remove_file(&path);
    }
    fs::rename(&tmp, &path)
        .map_err(|_| HostError::new("LICENSE_IO_ERROR", "无法保存账号级权益缓存"))?;
    store::restrict_file_pub(&path);
    Ok(())
}

/// Full-replace sync of verified account-bound entitlement token and/or active subapp
/// envelopes for `user_id`. Immediately prunes refunded/revoked paid sub-apps!
pub fn save_account_entitlement(
    user_id: i64,
    token: Option<&SignedEntitlementToken>,
    envelopes: Option<&[SignedLicenseEnvelope]>,
) {
    if user_id <= 0 {
        return;
    }
    let now = now_ms();
    let mut cache = load_account_entitlement_cache(user_id);
    if now > cache.last_seen_clock_ms {
        cache.last_seen_clock_ms = now;
    }
    if let Some(tok) = token {
        // Verify Ed25519 signature & user_id binding before persisting (reject downgrade of revocation_epoch).
        if verify_entitlement_token(tok, None, "", now).is_ok()
            && tok.payload.user_id == user_id
            && tok.payload.revocation_epoch >= cache.revocation_epoch
        {
            cache.revocation_epoch = tok.payload.revocation_epoch;
            cache.entitlement_token = Some(tok.clone());
        }
    }
    if let Some(envs) = envelopes {
        // Authoritative full replacement of this account's paid subapp envelopes.
        let mut verified_subapps = Vec::new();
        for env in envs {
            if verify_signature(env).is_ok()
                && env.payload.subject_user_id == Some(user_id)
                && env
                    .payload
                    .scopes
                    .iter()
                    .any(|s| s.starts_with("subapp:") || s == "pro")
            {
                verified_subapps.push(env.clone());
            }
        }
        cache.subapp_envelopes = verified_subapps;
    }
    let _ = save_account_entitlement_cache(&cache);
}

/// Persist a freshly activated account-bound paid sub-app envelope for `user_id`.
pub fn save_account_subapp_envelope(user_id: i64, envelope: SignedLicenseEnvelope) {
    if user_id <= 0 || verify_signature(&envelope).is_err() {
        return;
    }
    if envelope.payload.subject_user_id != Some(user_id) {
        return;
    }
    let now = now_ms();
    let mut cache = load_account_entitlement_cache(user_id);
    if now > cache.last_seen_clock_ms {
        cache.last_seen_clock_ms = now;
    }
    if let Some(existing) = cache
        .subapp_envelopes
        .iter_mut()
        .find(|e| e.payload.license_id == envelope.payload.license_id)
    {
        *existing = envelope;
    } else {
        cache.subapp_envelopes.push(envelope);
    }
    let _ = save_account_entitlement_cache(&cache);
}

/// Remove a deactivated/released paid sub-app envelope from `user_id`'s account entitlement cache.
pub fn remove_account_subapp_envelope(user_id: i64, license_id: &str) {
    if user_id <= 0 || license_id.trim().is_empty() {
        return;
    }
    let mut cache = load_account_entitlement_cache(user_id);
    let before = cache.subapp_envelopes.len();
    cache
        .subapp_envelopes
        .retain(|e| e.payload.license_id != license_id);
    if cache.subapp_envelopes.len() != before {
        let _ = save_account_entitlement_cache(&cache);
    }
}

/// Returns the list of paid sub-app IDs unlocked strictly for `active_user_id`.
/// Signed-out users (`None`) ALWAYS get an empty list so Account A's paid sub-apps
/// never leak to signed-out mode or Account B (Decision 3A & 5A).
pub fn account_unlocked_subapps(
    active_user_id: Option<i64>,
    device_id: &str,
    is_offline: bool,
) -> Vec<String> {
    let Some(uid) = active_user_id.filter(|id| *id > 0) else {
        return Vec::new();
    };
    let now = now_ms();
    let cache = load_account_entitlement_cache(uid);
    let clock_before = cache.last_seen_clock_ms;
    let clock_rollback = clock_before > 0 && now + CLOCK_ROLLBACK_TOLERANCE_MS < clock_before;
    if clock_rollback {
        return Vec::new();
    }
    let effective_now = now.max(clock_before);
    let mut out = Vec::new();

    if let Some(ref tok) = cache.entitlement_token {
        let keys = trusted_public_keys();
        let recomputed = serde_json::to_value(&tok.payload)
            .ok()
            .map(|v| canonical_json(&v));
        let sig_valid = tok.algorithm == "ed25519"
            && (tok.payload.schema_version == 1 || tok.payload.schema_version == 2)
            && tok.key_id == tok.payload.issuer_key_id
            && tok.payload.user_id == uid
            && recomputed.as_deref() == Some(tok.payload_canonical.as_str())
            && keys.get(&tok.key_id).is_some_and(|pk_b64| {
                let (Ok(pk), Ok(sig)) = (B64.decode(pk_b64), B64.decode(&tok.signature)) else {
                    return false;
                };
                let mut msg =
                    Vec::with_capacity(ENTITLEMENT_DOMAIN_V1.len() + tok.payload_canonical.len());
                msg.extend_from_slice(ENTITLEMENT_DOMAIN_V1);
                msg.extend_from_slice(tok.payload_canonical.as_bytes());
                UnparsedPublicKey::new(&ED25519, pk).verify(&msg, &sig).is_ok()
            });
        if sig_valid {
            let token_grace_ok = effective_now <= tok.payload.expires_at;
            for entry in &tok.payload.entitled_subapps {
                let item_expired = entry.expires_at.is_some_and(|exp| effective_now > exp);
                let is_buyout = entry.billing_mode == "buyout";
                if !item_expired && (is_buyout || token_grace_ok) {
                    let clean = entry.app_id.trim().to_ascii_lowercase();
                    if !clean.is_empty() && !out.contains(&clean) {
                        out.push(clean);
                    }
                }
            }
        }
    }

    for env in &cache.subapp_envelopes {
        if env.payload.subject_user_id != Some(uid) {
            continue;
        }
        let view = evaluate_envelope(env, device_id, is_offline, clock_before, now);
        if !view.valid {
            continue;
        }
        for sc in view.scopes {
            if let Some(app_id) = sc.strip_prefix("subapp:") {
                let clean = app_id.trim().to_ascii_lowercase();
                if !clean.is_empty() && !out.contains(&clean) {
                    out.push(clean);
                }
            }
        }
    }
    out.sort();
    out
}

/// Returns whether the signed v2 entitlement token for `active_user_id` grants
/// `pro_includes_paid_subapps` (Decision 5A, default false).
pub fn account_pro_includes_paid_subapps(active_user_id: Option<i64>) -> bool {
    let Some(uid) = active_user_id.filter(|id| *id > 0) else {
        return false;
    };
    let cache = load_account_entitlement_cache(uid);
    cache
        .entitlement_token
        .as_ref()
        .is_some_and(|t| t.payload.user_id == uid && t.payload.pro_includes_paid_subapps)
}

/// Authoritative single enforcement point for sub-app access (Decisions 3A & 5A):
/// - Free sub-apps (`billing_mode == "free"`): ALWAYS allowed without login or account binding.
/// - Paid sub-apps (`billing_mode ∈ {"one_time", "buyout"}`): STRICTLY bound to `active_user_id`!
///   Signed-out users or other accounts on the same machine are DENIED even if Account A
///   previously unlocked the app locally. `buyout` grants permanent offline verification
///   for the owning `user_id` (subject to monotonic clock & online revocation sync).
pub fn check_subapp_entitlement(
    app_id: &str,
    active_user_id: Option<i64>,
    is_super_admin: bool,
    explicit_billing_mode: Option<&str>,
    device_id: &str,
    is_offline: bool,
) -> SubAppEntitlementDecision {
    let clean_id = app_id.trim().to_ascii_lowercase();
    let billing_mode = explicit_billing_mode
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| matches!(s.as_str(), "free" | "one_time" | "buyout"))
        .unwrap_or_else(|| persisted_subapp_billing_mode(&clean_id));

    if billing_mode == "free" {
        return SubAppEntitlementDecision {
            allowed: true,
            app_id: clean_id,
            billing_mode,
            account_bound: false,
            requires_sign_in: false,
            reason_code: String::new(),
            message: String::new(),
        };
    }

    if is_super_admin {
        return SubAppEntitlementDecision {
            allowed: true,
            app_id: clean_id,
            billing_mode,
            account_bound: true,
            requires_sign_in: false,
            reason_code: String::new(),
            message: String::new(),
        };
    }

    let Some(uid) = active_user_id.filter(|id| *id > 0) else {
        return SubAppEntitlementDecision {
            allowed: false,
            app_id: clean_id,
            billing_mode,
            account_bound: true,
            requires_sign_in: true,
            reason_code: "SUBAPP_ACCOUNT_REQUIRED".to_owned(),
            message: "该付费子应用与账号绑定，请先登录已购买的 MIPO 账号".to_owned(),
        };
    };

    let now = now_ms();
    let mut cache = load_account_entitlement_cache(uid);
    let clock_before = cache.last_seen_clock_ms;
    let clock_rollback = clock_before > 0 && now + CLOCK_ROLLBACK_TOLERANCE_MS < clock_before;
    if now > cache.last_seen_clock_ms && (cache.entitlement_token.is_some() || !cache.subapp_envelopes.is_empty()) {
        cache.last_seen_clock_ms = now;
        let _ = save_account_entitlement_cache(&cache);
    }

    let effective_now = now.max(clock_before);

    // 1. Check Ed25519-signed v2 EntitlementToken strictly bound to `uid`.
    if let Some(ref tok) = cache.entitlement_token {
        // Verify signature & canonical payload (for buyout permanent offline verification,
        // verify cryptographic signature directly against trusted key without failing on token TTL).
        let sig_valid = {
            let keys = trusted_public_keys();
            let recomputed = serde_json::to_value(&tok.payload)
                .ok()
                .map(|v| canonical_json(&v));
            tok.algorithm == "ed25519"
                && (tok.payload.schema_version == 1 || tok.payload.schema_version == 2)
                && tok.key_id == tok.payload.issuer_key_id
                && tok.payload.user_id == uid
                && recomputed.as_deref() == Some(tok.payload_canonical.as_str())
                && keys.get(&tok.key_id).is_some_and(|pk_b64| {
                    let (Ok(pk), Ok(sig)) = (B64.decode(pk_b64), B64.decode(&tok.signature)) else {
                        return false;
                    };
                    let mut msg =
                        Vec::with_capacity(ENTITLEMENT_DOMAIN_V1.len() + tok.payload_canonical.len());
                    msg.extend_from_slice(ENTITLEMENT_DOMAIN_V1);
                    msg.extend_from_slice(tok.payload_canonical.as_bytes());
                    UnparsedPublicKey::new(&ED25519, pk).verify(&msg, &sig).is_ok()
                })
        };
        if sig_valid {
            if tok.payload.super_admin {
                return SubAppEntitlementDecision {
                    allowed: true,
                    app_id: clean_id,
                    billing_mode,
                    account_bound: true,
                    requires_sign_in: false,
                    reason_code: String::new(),
                    message: String::new(),
                };
            }
            if let Some(entry) = tok
                .payload
                .entitled_subapps
                .iter()
                .find(|s| s.app_id.eq_ignore_ascii_case(&clean_id))
            {
                let item_expired = entry.expires_at.is_some_and(|exp| effective_now > exp);
                let is_buyout = entry.billing_mode == "buyout" || billing_mode == "buyout";
                let token_grace_ok = effective_now <= tok.payload.expires_at;
                if !item_expired && !clock_rollback && (is_buyout || token_grace_ok) {
                    return SubAppEntitlementDecision {
                        allowed: true,
                        app_id: clean_id,
                        billing_mode,
                        account_bound: true,
                        requires_sign_in: false,
                        reason_code: String::new(),
                        message: String::new(),
                    };
                }
            }
        }
    }

    // 2. Fallback: check verified per-account `SignedLicenseEnvelope`s strictly bound to `uid`.
    let target_scope = format!("subapp:{clean_id}");
    let pro_allowed = cache
        .entitlement_token
        .as_ref()
        .is_some_and(|t| t.payload.user_id == uid && t.payload.pro_includes_paid_subapps);
    for env in &cache.subapp_envelopes {
        if env.payload.subject_user_id != Some(uid) {
            continue;
        }
        let view = evaluate_envelope(env, device_id, is_offline, clock_before, now);
        if view.valid
            && view
                .scopes
                .iter()
                .any(|s| s.eq_ignore_ascii_case(&target_scope) || (pro_allowed && s == "pro"))
        {
            return SubAppEntitlementDecision {
                allowed: true,
                app_id: clean_id,
                billing_mode,
                account_bound: true,
                requires_sign_in: false,
                reason_code: String::new(),
                message: String::new(),
            };
        }
    }

    SubAppEntitlementDecision {
        allowed: false,
        app_id: clean_id,
        billing_mode,
        account_bound: true,
        requires_sign_in: false,
        reason_code: if clock_rollback {
            "CLOCK_ROLLBACK".to_owned()
        } else {
            "SUBAPP_PAYMENT_REQUIRED".to_owned()
        },
        message: if clock_rollback {
            "检测到系统时间异常回拨，请校准时间并联网校验付费子应用授权".to_owned()
        } else {
            "当前账号尚未购买该付费子应用，请先购买或切换至已购账号".to_owned()
        },
    }
}

pub fn parse_major_version(raw: &str) -> Option<u32> {
    let mut trimmed = raw.trim();
    for prefix in ["qt-v", "qt-", "mipo-v", "v", "V"] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            trimmed = rest.trim();
            break;
        }
    }
    trimmed.split(['.', '-', '_']).next()?.parse::<u32>().ok()
}

/// Highest entitled major version cap from active perpetual buyout licenses.
/// Returns `None` when the user has a valid `major_upgrade` override or no perpetual cap.
pub fn entitled_major_version_cap(
    scope_id: &str,
    device_id: &str,
    is_offline: bool,
) -> Option<u32> {
    let views = list_verified(scope_id, device_id, is_offline);
    if views
        .iter()
        .any(|v| v.valid && v.scopes.iter().any(|s| s == "major_upgrade"))
    {
        return None;
    }
    let mut max_cap: Option<u32> = None;
    for v in views {
        if v.valid && v.license_type == "perpetual" {
            if let Some(major) = v.entitled_major_version {
                max_cap = Some(max_cap.map_or(major, |cur| cur.max(major)));
            }
        }
    }
    max_cap
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateEntitlementDecision {
    pub allowed: bool,
    pub current_major: u32,
    pub target_major: u32,
    pub entitled_major_version: Option<u32>,
    pub reason: String,
}

/// Decide whether updating from `current_version` to `target_version` is permitted under
/// one-time buyout major-version rules and admin major-upgrade controls.
pub fn check_update_version_allowed(
    current_version: &str,
    target_version: &str,
    is_super_admin: bool,
    allow_major_upgrade_flag: bool,
    scope_id: &str,
    device_id: &str,
    is_offline: bool,
) -> UpdateEntitlementDecision {
    let current_major = parse_major_version(current_version).unwrap_or(2);
    let target_major = parse_major_version(target_version).unwrap_or(current_major);
    let cap = entitled_major_version_cap(scope_id, device_id, is_offline);

    // Same-major minor/patch updates (e.g. 1.0.0 -> 1.9.4 or 2.3.0 -> 2.3.1) are ALWAYS allowed!
    if target_major <= current_major {
        return UpdateEntitlementDecision {
            allowed: true,
            current_major,
            target_major,
            entitled_major_version: cap,
            reason: String::new(),
        };
    }

    // Admin override (global or per-user) or signed `major_upgrade` license allows major upgrades!
    let has_major_upgrade_scope =
        has_valid_scope("major_upgrade", scope_id, device_id, is_offline);
    if is_super_admin || allow_major_upgrade_flag || has_major_upgrade_scope {
        return UpdateEntitlementDecision {
            allowed: true,
            current_major,
            target_major,
            entitled_major_version: None,
            reason: String::new(),
        };
    }

    // Perpetual one-time buyout with explicit entitled_major_version cap: block target_major > cap!
    if let Some(entitled) = cap
        && target_major > entitled
    {
        return UpdateEntitlementDecision {
            allowed: false,
            current_major,
            target_major,
            entitled_major_version: Some(entitled),
            reason: format!(
                "当前一次性买断授权仅支持 v{entitled}.x 同大版本小更新，不支持升级至 v{target_major}.x 大版本；如需跨大版本升级，请联系管理员在后台开启大版本升级权限"
            ),
        };
    }

    // Custom-server buyout mode without explicit major_upgrade override locks to current major line.
    if server_config::load().mode == server_config::MODE_CUSTOM {
        return UpdateEntitlementDecision {
            allowed: false,
            current_major,
            target_major,
            entitled_major_version: Some(current_major),
            reason: format!(
                "自建服务器买断版默认仅支持 v{current_major}.x 同大版本更新，暂未开启跨大版本（v{target_major}.x）升级权限；管理员可在后台全局或单用户控制是否允许大版本升级"
            ),
        };
    }

    UpdateEntitlementDecision {
        allowed: true,
        current_major,
        target_major,
        entitled_major_version: cap,
        reason: String::new(),
    }
}

/// Build a configurable FlyEnv-style license/contribution request template and channel catalog.
/// Supports global & regional sponsor channels, PR contributions, original articles, and videos
/// without hardcoding regional-only payment platforms.
pub fn request_template_json(device_id: &str, scope_id: &str) -> Value {
    let version = env!("CARGO_PKG_VERSION");
    let os_name = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    let build_target = crate::capabilities::current_build_target().as_str();
    let machine_request_text = format!(
        "MIPO License Request\nDevice ID: {device_id}\nScope: {scope_id}\nVersion: {version} ({os_name}/{arch})\nTarget: {build_target}\nChannel: [sponsor | pr_contribution | article | video]\nReference URL / Note: "
    );
    json!({
        "deviceId": device_id,
        "scopeId": scope_id,
        "version": version,
        "platform": format!("{os_name}/{arch}"),
        "buildTarget": build_target,
        "machineRequestText": machine_request_text,
        "channels": [
            {
                "id": "sponsor",
                "type": "sponsor",
                "title": "项目赞助 / Sponsor Support",
                "summary": "通过全球或区域赞助渠道支持 MIPO 开源与生态维护，赞助后凭设备标识或凭证申请签发扩展授权。",
                "globalEnabled": true,
                "regionalEnabled": true,
            },
            {
                "id": "pr_contribution",
                "type": "pr",
                "title": "PR 代码贡献 / Pull Request",
                "summary": "向公开仓库提交并合并实质性 Bug 修复、文档或功能 PR，附上 PR 链接即可申请贡献者授权。",
                "requiresReferenceUrl": true,
            },
            {
                "id": "article",
                "type": "article",
                "title": "原创技术文章 / Original Article",
                "summary": "在任意公开博客、技术社区或文档平台发布 MIPO 原创教程或实践评测，提交文章链接即可申请授权。",
                "requiresReferenceUrl": true,
            },
            {
                "id": "video",
                "type": "video",
                "title": "原创视频分享 / Original Video",
                "summary": "在 YouTube、Bilibili 或其他视频平台发布 MIPO 原创演示或教程视频，提交视频链接即可申请授权。",
                "requiresReferenceUrl": true,
            }
        ],
        "verificationModes": {
            "offlineEd25519": "纯离线 Ed25519 密钥在本地直接校验签名，无需账号登录或联网，但不支持实时吊销或跨设备卸载后强制失效。",
            "onlineAttested": "在线签署权益令牌支持服务端实时吊销、配额控制与严格换机失效。"
        }
    })
}

pub fn status_json(scope_id: &str, device_id: &str, is_offline: bool) -> Value {
    let now = now_ms();
    let licenses = list_verified(scope_id, device_id, is_offline);
    let all_keys = load_all_stored_activation_keys(scope_id);
    let stored_key = load_stored_activation_key(scope_id);
    let custom_server_licensed = licenses
        .iter()
        .any(|v| view_grants_scope(v, "custom_server", now) || view_grants_scope(v, "pro", now));
    let app_market_licensed = licenses
        .iter()
        .any(|v| view_grants_scope(v, "app_market", now) || view_grants_scope(v, "pro", now));
    let memory_intelligence_pro_licensed = licenses
        .iter()
        .any(|v| view_grants_memory_intelligence_pro(v, now));
    let pro_licensed = app_market_licensed || custom_server_licensed || memory_intelligence_pro_licensed;
    let software_licensed = has_software_license(scope_id, device_id, is_offline);
    let trial = evaluate_trial_status(software_licensed);
    let unlocked_subapps = unlocked_subapps(scope_id, device_id, is_offline);
    let major_upgrade_licensed = licenses
        .iter()
        .any(|v| view_grants_scope(v, "major_upgrade", now));
    let entitled_major_version = entitled_major_version_cap(scope_id, device_id, is_offline);
    let active_valid = licenses.iter().find(|v| v.valid);
    let verification_mode = active_valid
        .map(|v| v.verification_mode.clone())
        .unwrap_or_else(|| "offline_ed25519".to_owned());
    let keyring: Vec<Value> = license_keyring()
        .into_iter()
        .map(|e| {
            json!({
                "keyId": e.key_id,
                "state": e.state,
                "note": e.note,
            })
        })
        .collect();
    let activated_keys: Vec<Value> = all_keys
        .iter()
        .map(|k| {
            let view = licenses.iter().find(|l| l.license_id == k.license_id);
            json!({
                "licenseId": k.license_id,
                "keyPreview": k.key_preview,
                "productCode": k.product_code,
                "scopes": view.map(|v| v.scopes.clone()).unwrap_or_default(),
                "valid": view.is_some_and(|v| v.valid),
                "status": view.map(|v| v.status.clone()).unwrap_or_else(|| "active".to_owned()),
                "maxDevices": k.max_devices,
                "boundDeviceIds": k.bound_device_ids,
                "activatedAtMs": k.activated_at_ms,
            })
        })
        .collect();
    json!({
        "deviceId": device_id,
        "licenses": licenses,
        "activatedKeys": activated_keys,
        "unlockedSubApps": unlocked_subapps,
        "proLicensed": pro_licensed,
        "memoryIntelligenceProLicensed": memory_intelligence_pro_licensed,
        "softwareLicensed": software_licensed,
        "customServerLicensed": custom_server_licensed,
        "appMarketLicensed": app_market_licensed,
        "skillMarketLicensed": true,
        "majorUpgradeLicensed": major_upgrade_licensed,
        "entitledMajorVersion": entitled_major_version,
        "trial": trial,
        "trialState": trial.state,
        "trialDaysTotal": trial.trial_days_total,
        "trialDaysUsed": trial.trial_days_used,
        "trialDaysRemaining": trial.trial_days_remaining,
        "trialFirstUsedAtMs": trial.first_used_at_ms,
        "trialExpiresAtMs": trial.expires_at_ms,
        "trialExpired": trial.expired,
        "requiresLicense": trial.requires_license,
        "trialClockRollback": trial.clock_rollback,
        "trialMessage": trial.message,
        "activeLicenseId": active_valid.map(|v| v.license_id.clone()).unwrap_or_default(),
        "activeLicenseType": active_valid.map(|v| v.license_type.clone()).unwrap_or_default(),
        "activeProductCode": active_valid.map(|v| v.product_code.clone()).unwrap_or_default(),
        "keyPreview": stored_key.as_ref().map(|k| k.key_preview.clone()).unwrap_or_default(),
        "canSelfDeactivate": !all_keys.is_empty(),
        "maxDevices": stored_key.as_ref().map(|k| k.max_devices).unwrap_or(1),
        "boundDeviceIds": stored_key.as_ref().map(|k| k.bound_device_ids.clone()).unwrap_or_default(),
        "verificationMode": verification_mode,
        "keyring": keyring,
        "requestTemplate": request_template_json(device_id, scope_id),
        "offlineRevocationNote": "纯离线 Ed25519 密钥可无网无登录校验，不支持实时服务器吊销或卸载后强制换机失效；需严格在线撤销或限额的权益将标明 online_attested。",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer as _, SigningKey};
    use sha2::{Digest, Sha256};
    use tempfile::tempdir;

    fn make_signed_test_license_with_major(
        signing_key: &SigningKey,
        license_id: &str,
        license_type: &str,
        expires_at: Option<i64>,
        offline_allowed: bool,
        scopes: Vec<String>,
        entitled_major_version: Option<u32>,
    ) -> (String, String, SignedLicenseEnvelope) {
        let pk_bytes = signing_key.verifying_key().to_bytes();
        let pk_b64 = B64.encode(pk_bytes);
        let key_id: String = Sha256::digest(pk_bytes)
            .iter()
            .take(8)
            .map(|b| format!("{b:02x}"))
            .collect();
        let now = now_ms();
        let payload = LicensePayload {
            schema_version: 1,
            license_id: license_id.to_owned(),
            subject_user_id: Some(7),
            subject_email: "buyer@example.com".to_owned(),
            subject_org: None,
            product_code: "mipo.feature.custom_server".to_owned(),
            scopes,
            license_type: license_type.to_owned(),
            issued_at: now - 1000,
            not_before: now - 1000,
            expires_at,
            offline_allowed,
            device_policy: DevicePolicy {
                max_devices: 3,
                bound_device_ids: Vec::new(),
            },
            issuer_key_id: key_id.clone(),
            entitled_major_version,
            ..Default::default()
        };
        let canonical = canonical_json(&serde_json::to_value(&payload).unwrap());
        let mut msg = Vec::new();
        msg.extend_from_slice(LICENSE_DOMAIN_V1);
        msg.extend_from_slice(canonical.as_bytes());
        let sig_b64 = B64.encode(signing_key.sign(&msg).to_bytes());
        let env = SignedLicenseEnvelope {
            payload,
            payload_canonical: canonical,
            signature: sig_b64,
            algorithm: "ed25519".to_owned(),
            key_id: key_id.clone(),
        };
        (key_id, pk_b64, env)
    }

    fn make_signed_test_license(
        signing_key: &SigningKey,
        license_type: &str,
        expires_at: Option<i64>,
        offline_allowed: bool,
        scopes: Vec<String>,
    ) -> (String, String, SignedLicenseEnvelope) {
        make_signed_test_license_with_major(
            signing_key,
            "lic_test_001",
            license_type,
            expires_at,
            offline_allowed,
            scopes,
            if license_type == "perpetual" { Some(2) } else { None },
        )
    }

    #[test]
    fn perpetual_license_verifies_offline_and_rejects_local_tampering() {
        let dir = tempdir().unwrap();
        let sk = SigningKey::from_bytes(&[42u8; 32]);
        let (key_id, pk_b64, env) = make_signed_test_license(
            &sk,
            "perpetual",
            None,
            true,
            vec!["custom_server".to_owned()],
        );
        unsafe {
            std::env::set_var("MIPO_BROWSER_USER_DATA", dir.path());
            std::env::set_var(
                "MIPO_LICENSE_TRUSTED_PUBLIC_KEYS",
                format!("{key_id}={pk_b64}"),
            );
        }

        let raw = serde_json::to_string(&env).unwrap();
        let imported = import_license_json("official", &raw, "dev-1", true).unwrap();
        assert!(imported.valid);
        assert!(has_valid_scope("custom_server", "custom-abc", "dev-1", true));

        // Verify license file on disk is hardware-bound AEAD ciphertext (no plaintext email/scopes)
        // AND tampering with ciphertext on disk makes verification fail closed!
        let path = license_store_path("official");
        let raw_on_disk = fs::read_to_string(&path).unwrap();
        assert!(crate::hardening::is_sealed_envelope(&raw_on_disk));
        assert!(!raw_on_disk.contains("buyer@example.com"));
        let mut tampered_disk = raw_on_disk.trim().to_owned();
        let last = tampered_disk.pop().unwrap();
        tampered_disk.push(if last == 'A' { 'B' } else { 'A' });
        fs::write(&path, format!("{tampered_disk}\n")).unwrap();
        assert!(!has_valid_scope("custom_server", "official", "dev-1", true));
        assert!(list_verified("official", "dev-1", true).is_empty());

        // Also verify payload-level tamper detection when a tampered envelope is evaluated directly.
        let mut tampered_env = env.clone();
        tampered_env.payload.subject_email = "hacker@example.com".to_owned();
        let view = evaluate_envelope(&tampered_env, "dev-1", true, 0, now_ms());
        assert!(!view.valid);
        assert_eq!(view.status, "tampered");

        // Verify signed Ed25519 entitlement token round-trip + tamper/device mismatch rejection.
        let ent_payload = EntitlementPayload {
            schema_version: 1,
            user_id: 42,
            email_hash: sha256_hex_lower("buyer@example.com"),
            super_admin: false,
            device_id: "dev-1".to_owned(),
            server_policy: "custom_server".to_owned(),
            allow_custom_server: true,
            allow_app_market: false,
            allow_skill_market: false,
            allow_major_upgrade: false,
            entitled_major_version: Some(2),
            entitled_subapps: Vec::new(),
            revocation_epoch: 0,
            pro_includes_paid_subapps: false,
            issued_at: now_ms(),
            expires_at: now_ms() + 86_400_000,
            issuer_key_id: key_id.clone(),
        };
        let ent_canonical = canonical_json(&serde_json::to_value(&ent_payload).unwrap());
        let mut ent_msg = Vec::with_capacity(ENTITLEMENT_DOMAIN_V1.len() + ent_canonical.len());
        ent_msg.extend_from_slice(ENTITLEMENT_DOMAIN_V1);
        ent_msg.extend_from_slice(ent_canonical.as_bytes());
        let ent_sig = B64.encode(sk.sign(&ent_msg).to_bytes());
        let ent_tok = SignedEntitlementToken {
            payload: ent_payload,
            payload_canonical: ent_canonical,
            signature: ent_sig,
            algorithm: "ed25519".to_owned(),
            key_id: key_id.clone(),
        };
        assert!(verify_entitlement_token(&ent_tok, Some("buyer@example.com"), "dev-1", now_ms()).is_ok());
        assert!(verify_entitlement_token(&ent_tok, Some("buyer@example.com"), "dev-OTHER", now_ms()).is_err());
        let mut forged = ent_tok.clone();
        forged.payload.allow_app_market = true;
        assert!(verify_entitlement_token(&forged, Some("buyer@example.com"), "dev-1", now_ms()).is_err());
        unsafe {
            std::env::remove_var("MIPO_BROWSER_USER_DATA");
            std::env::remove_var("MIPO_LICENSE_TRUSTED_PUBLIC_KEYS");
        }
    }

    #[test]
    fn perpetual_buyout_allows_minor_updates_and_blocks_major_upgrades_until_authorized() {
        let dir = tempdir().unwrap();
        let sk = SigningKey::from_bytes(&[77u8; 32]);
        let (key_id, pk_b64, v1_buyout) = make_signed_test_license_with_major(
            &sk,
            "lic_v1_buyout",
            "perpetual",
            None,
            true,
            vec!["custom_server".to_owned()],
            Some(1),
        );
        unsafe {
            std::env::set_var("MIPO_BROWSER_USER_DATA", dir.path());
            std::env::set_var(
                "MIPO_LICENSE_TRUSTED_PUBLIC_KEYS",
                format!("{key_id}={pk_b64}"),
            );
        }
        server_config::clear_cache_for_tests();
        sync_from_server("official", &[v1_buyout]).unwrap();

        // 1.0.0 -> 1.9.4 (minor/patch within v1.x) is ALLOWED!
        let minor = check_update_version_allowed("1.0.0", "1.9.4", false, false, "official", "dev-1", false);
        assert!(minor.allowed);
        assert_eq!(minor.entitled_major_version, Some(1));

        // 1.0.0 -> 2.0.0 (cross-major upgrade) is BLOCKED by default!
        let major_blocked = check_update_version_allowed("1.0.0", "2.0.0", false, false, "official", "dev-1", false);
        assert!(!major_blocked.allowed);
        assert_eq!(major_blocked.entitled_major_version, Some(1));

        // Admin flag (`allow_major_upgrade = true`) unlocks 1.0.0 -> 2.0.0!
        let admin_allowed = check_update_version_allowed("1.0.0", "2.0.0", false, true, "official", "dev-1", false);
        assert!(admin_allowed.allowed);

        // Signed `major_upgrade` license also unlocks 1.0.0 -> 2.0.0!
        let (_, _, major_lic) = make_signed_test_license_with_major(
            &sk,
            "lic_major_override",
            "perpetual",
            None,
            true,
            vec!["major_upgrade".to_owned()],
            None,
        );
        import_license_json("official", &serde_json::to_string(&major_lic).unwrap(), "dev-1", false).unwrap();
        let lic_allowed = check_update_version_allowed("1.0.0", "2.0.0", false, false, "official", "dev-1", false);
        assert!(lic_allowed.allowed);

        unsafe {
            std::env::remove_var("MIPO_BROWSER_USER_DATA");
            std::env::remove_var("MIPO_LICENSE_TRUSTED_PUBLIC_KEYS");
        }
        server_config::clear_cache_for_tests();
    }

    #[test]
    fn multi_key_subapp_and_main_buyout_coexist_and_gate_paid_subapps() {
        let dir = tempdir().unwrap();
        let sk = SigningKey::from_bytes(&[88u8; 32]);
        let (key_id, pk_b64, design_lic) = make_signed_test_license_with_major(
            &sk,
            "lic_subapp_design",
            "perpetual",
            None,
            true,
            vec!["subapp:mipo.design".to_owned()],
            Some(3),
        );
        let (_, _, mindmap_lic) = make_signed_test_license_with_major(
            &sk,
            "lic_subapp_mindmap",
            "perpetual",
            None,
            true,
            vec!["subapp:mipo.mindmap".to_owned()],
            Some(3),
        );
        unsafe {
            std::env::set_var("MIPO_BROWSER_USER_DATA", dir.path());
            std::env::set_var(
                "MIPO_LICENSE_TRUSTED_PUBLIC_KEYS",
                format!("{key_id}={pk_b64}"),
            );
        }
        server_config::clear_cache_for_tests();

        // Initially: App Market closed by default, free sub-app usable when open, paid sub-app blocked.
        assert!(!server_config::is_app_market_open(false, false, "dev-1", false));
        assert!(server_config::can_use_subapp("mipo.design", "free", false, "dev-1", false));
        assert!(!server_config::can_use_subapp("mipo.design", "one_time", false, "dev-1", false));
        assert!(!server_config::can_use_subapp("mipo.design", "buyout", false, "dev-1", false));

        // Global toggle opens App Market for signed-out clients without unlocking paid sub-apps!
        server_config::update_global_market_policy(true);
        assert!(server_config::is_app_market_open(false, false, "dev-1", false));
        assert!(!server_config::can_use_subapp("mipo.design", "one_time", false, "dev-1", false));

        // Activate two independent sub-app keys: both coexist and unlock only their respective apps!
        save_activated_key(
            "official",
            design_lic,
            "MIPO-AAAA-BBBB-CCCC-DDDD",
            "MIPO-AAAA-****-****-DDDD",
            "dev-1",
        )
        .unwrap();
        save_activated_key(
            "official",
            mindmap_lic,
            "MIPO-1111-2222-3333-4444",
            "MIPO-1111-****-****-4444",
            "dev-1",
        )
        .unwrap();
        assert_eq!(
            unlocked_subapps("official", "dev-1", false),
            vec!["mipo.design".to_owned(), "mipo.mindmap".to_owned()]
        );
        assert!(server_config::can_use_subapp("mipo.design", "one_time", false, "dev-1", false));
        assert!(server_config::can_use_subapp("mipo.mindmap", "buyout", false, "dev-1", false));
        assert!(!server_config::can_use_subapp("mipo.photo", "buyout", false, "dev-1", false));

        // Deactivating only design preserves mindmap cleanly!
        remove_activated_key("official", Some("lic_subapp_design")).unwrap();
        assert_eq!(
            unlocked_subapps("official", "dev-1", false),
            vec!["mipo.mindmap".to_owned()]
        );
        assert!(!server_config::can_use_subapp("mipo.design", "one_time", false, "dev-1", false));
        assert!(server_config::can_use_subapp("mipo.mindmap", "buyout", false, "dev-1", false));

        unsafe {
            std::env::remove_var("MIPO_BROWSER_USER_DATA");
            std::env::remove_var("MIPO_LICENSE_TRUSTED_PUBLIC_KEYS");
        }
        server_config::clear_cache_for_tests();
    }

    #[test]
    fn account_bound_paid_subapps_enforce_isolation_buyout_offline_and_revocation() {
        let dir = tempfile::tempdir().unwrap();
        unsafe {
            std::env::set_var("MIPO_BROWSER_USER_DATA", dir.path());
        }
        server_config::clear_cache_for_tests();

        let sk = SigningKey::from_bytes(&[55u8; 32]);
        let pk_bytes = sk.verifying_key().to_bytes();
        let pk_b64 = B64.encode(pk_bytes);
        let key_id: String = Sha256::digest(pk_bytes)
            .iter()
            .take(8)
            .map(|b| format!("{b:02x}"))
            .collect();
        unsafe {
            std::env::set_var("MIPO_LICENSE_TRUSTED_PUBLIC_KEYS", format!("{key_id}={pk_b64}"));
        }

        // Persist signed catalog billing modes with monotonic sequence anti-rollback.
        persist_catalog_billing_snapshot(
            10,
            &[
                ("mipo.freeapp".to_owned(), "free".to_owned()),
                ("mipo.paid.buyout".to_owned(), "buyout".to_owned()),
                ("mipo.paid.onetime".to_owned(), "one_time".to_owned()),
            ],
        );
        // Attempt rollback (seq 5 < 10) trying to downgrade paid app to free -> MUST be ignored!
        persist_catalog_billing_snapshot(
            5,
            &[("mipo.paid.buyout".to_owned(), "free".to_owned())],
        );
        assert_eq!(persisted_subapp_billing_mode("mipo.paid.buyout"), "buyout");

        // 1. Free app: ALWAYS allowed (signed out, Account A, Account B).
        assert!(check_subapp_entitlement("mipo.freeapp", None, false, None, "dev-1", true).allowed);
        assert!(check_subapp_entitlement("mipo.freeapp", Some(101), false, None, "dev-1", true).allowed);
        assert!(check_subapp_entitlement("mipo.freeapp", Some(202), false, None, "dev-1", true).allowed);

        // 2. Paid apps: signed-out user is DENIED (`SUBAPP_ACCOUNT_REQUIRED`).
        let anon_buyout = check_subapp_entitlement("mipo.paid.buyout", None, false, None, "dev-1", true);
        assert!(!anon_buyout.allowed);
        assert!(anon_buyout.requires_sign_in);
        assert_eq!(anon_buyout.reason_code, "SUBAPP_ACCOUNT_REQUIRED");

        let sign_token = |payload: EntitlementPayload| -> SignedEntitlementToken {
            let canonical = canonical_json(&serde_json::to_value(&payload).unwrap());
            let mut msg = Vec::with_capacity(ENTITLEMENT_DOMAIN_V1.len() + canonical.len());
            msg.extend_from_slice(ENTITLEMENT_DOMAIN_V1);
            msg.extend_from_slice(canonical.as_bytes());
            let sig = B64.encode(sk.sign(&msg).to_bytes());
            SignedEntitlementToken {
                payload,
                payload_canonical: canonical,
                signature: sig,
                algorithm: "ed25519".to_owned(),
                key_id: key_id.clone(),
            }
        };

        // 3. Issue v2 entitlement token for Account A (uid=101) with buyout + one_time sub-apps.
        let now = now_ms();
        let tok_a_v1 = sign_token(EntitlementPayload {
            schema_version: 2,
            user_id: 101,
            email_hash: sha256_hex_lower("alice@example.com"),
            super_admin: false,
            device_id: "dev-1".to_owned(),
            server_policy: "official".to_owned(),
            allow_custom_server: false,
            allow_app_market: false,
            allow_skill_market: true,
            allow_major_upgrade: false,
            entitled_major_version: None,
            entitled_subapps: vec![
                EntitledSubApp {
                    app_id: "mipo.paid.buyout".to_owned(),
                    billing_mode: "buyout".to_owned(),
                    license_id: "lic_buyout_1".to_owned(),
                    expires_at: None,
                },
                EntitledSubApp {
                    app_id: "mipo.paid.onetime".to_owned(),
                    billing_mode: "one_time".to_owned(),
                    license_id: "lic_onetime_1".to_owned(),
                    expires_at: Some(now + 7 * 86_400_000),
                },
            ],
            revocation_epoch: 1,
            pro_includes_paid_subapps: false,
            issued_at: now - 1000,
            expires_at: now + 30 * 86_400_000,
            issuer_key_id: key_id.clone(),
        });
        save_account_entitlement(101, Some(&tok_a_v1), None);

        // Account A is ALLOWED offline for both paid apps.
        assert!(check_subapp_entitlement("mipo.paid.buyout", Some(101), false, None, "dev-1", true).allowed);
        assert!(check_subapp_entitlement("mipo.paid.onetime", Some(101), false, None, "dev-1", true).allowed);
        assert_eq!(
            account_unlocked_subapps(Some(101), "dev-1", true),
            vec!["mipo.paid.buyout".to_owned(), "mipo.paid.onetime".to_owned()]
        );

        // Account B (uid=202) and signed-out (None) MUST be DENIED even on the SAME machine!
        let acct_b = check_subapp_entitlement("mipo.paid.buyout", Some(202), false, None, "dev-1", true);
        assert!(!acct_b.allowed);
        assert_eq!(acct_b.reason_code, "SUBAPP_PAYMENT_REQUIRED");
        assert!(account_unlocked_subapps(Some(202), "dev-1", true).is_empty());
        assert!(account_unlocked_subapps(None, "dev-1", true).is_empty());

        // 4. Revocation epoch bump (epoch 2, empty entitled_subapps) immediately prunes Account A!
        let tok_a_v2 = sign_token(EntitlementPayload {
            schema_version: 2,
            user_id: 101,
            email_hash: sha256_hex_lower("alice@example.com"),
            super_admin: false,
            device_id: "dev-1".to_owned(),
            server_policy: "official".to_owned(),
            allow_custom_server: false,
            allow_app_market: false,
            allow_skill_market: true,
            allow_major_upgrade: false,
            entitled_major_version: None,
            entitled_subapps: Vec::new(),
            revocation_epoch: 2,
            pro_includes_paid_subapps: false,
            issued_at: now,
            expires_at: now + 30 * 86_400_000,
            issuer_key_id: key_id.clone(),
        });
        save_account_entitlement(101, Some(&tok_a_v2), None);
        assert!(!check_subapp_entitlement("mipo.paid.buyout", Some(101), false, None, "dev-1", true).allowed);
        // Replaying older epoch=1 token MUST be rejected!
        save_account_entitlement(101, Some(&tok_a_v1), None);
        assert!(!check_subapp_entitlement("mipo.paid.buyout", Some(101), false, None, "dev-1", true).allowed);

        unsafe {
            std::env::remove_var("MIPO_BROWSER_USER_DATA");
            std::env::remove_var("MIPO_LICENSE_TRUSTED_PUBLIC_KEYS");
        }
        server_config::clear_cache_for_tests();
    }

    #[test]
    fn official_90_day_trial_gate_enforces_expiry_while_opensource_stays_exempt() {
        let tmp = tempdir().expect("tempdir");
        let p1 = tmp.path().join("primary/trial-anchor.dat");
        let p2 = tmp.path().join("mirror/.runtime-epoch.dat");
        let paths = vec![p1.clone(), p2.clone()];
        let day_ms: i64 = 24 * 60 * 60 * 1000;
        let t0: i64 = 1_760_000_000_000;
        let gate_active = crate::capabilities::has_trial_gate() && !server_config::is_offline_edition();

        // Day 0: active in official-full, free_core in opensource-core
        let d0 = evaluate_trial_at_paths(false, t0, &paths);
        assert_eq!(d0.state, if gate_active { "active" } else { "free_core" });
        assert_eq!(d0.trial_days_total, 90);
        assert!(!d0.expired);
        assert!(!d0.requires_license);
        assert!(p1.exists() && p2.exists());

        // Deleting primary anchor heals from mirror; Day 80 enters expiring_soon in official-full
        fs::remove_file(&p1).unwrap();
        let d80 = evaluate_trial_at_paths(false, t0 + 80 * day_ms, &paths);
        assert_eq!(d80.state, if gate_active { "expiring_soon" } else { "free_core" });
        assert!(!d80.expired);
        assert!(!d80.requires_license);
        assert!(p1.exists(), "primary anchor should self-heal from mirror");

        // Day 91+: official-full requires license; opensource-core remains permanently exempt
        let d91 = evaluate_trial_at_paths(false, t0 + 91 * day_ms, &paths);
        assert_eq!(d91.state, if gate_active { "expired" } else { "free_core" });
        assert_eq!(d91.expired, gate_active);
        assert_eq!(d91.requires_license, gate_active);

        // Clock rollback triggers gate in official-full; never locks opensource-core
        let rolled = evaluate_trial_at_paths(false, t0 + 5 * day_ms, &paths);
        assert_eq!(rolled.requires_license, gate_active);
        assert!(rolled.clock_rollback);

        // Activating license unlocks cleanly on Day 91+
        let unlocked = evaluate_trial_at_paths(true, t0 + 91 * day_ms, &paths);
        assert_eq!(unlocked.state, "licensed");
        assert!(!unlocked.expired);
        assert!(!unlocked.requires_license);
    }

    #[test]
    fn keyring_rotation_schema_v2_and_honest_verification_modes_work() {
        let dir = tempdir().unwrap();
        let sk_active = SigningKey::from_bytes(&[71_u8; 32]);
        let sk_rotate_old = SigningKey::from_bytes(&[72_u8; 32]);
        let sk_revoked = SigningKey::from_bytes(&[73_u8; 32]);
        let key_meta = |sk: &SigningKey| -> (String, String) {
            let pk = sk.verifying_key().to_bytes();
            let kid: String = Sha256::digest(pk)
                .iter()
                .take(8)
                .map(|b| format!("{b:02x}"))
                .collect();
            (kid, B64.encode(pk))
        };
        let (kid_a, pk_a) = key_meta(&sk_active);
        let (kid_v, pk_v) = key_meta(&sk_rotate_old);
        let (kid_r, pk_r) = key_meta(&sk_revoked);
        unsafe {
            std::env::set_var("MIPO_BROWSER_USER_DATA", dir.path());
            std::env::set_var(
                "MIPO_LICENSE_TRUSTED_PUBLIC_KEYS",
                format!("{kid_a}:active={pk_a},{kid_v}:verify_only={pk_v},{kid_r}:revoked={pk_r}"),
            );
        }
        server_config::clear_cache_for_tests();

        let sign_v2 = |sk: &SigningKey, kid: &str, license_id: &str, offline_allowed: bool| -> String {
            let now = now_ms();
            let payload = LicensePayload {
                schema_version: 2,
                license_id: license_id.to_owned(),
                subject_user_id: Some(9),
                subject_email: "contributor@example.org".to_owned(),
                subject_org: None,
                product_code: "mipo.bundle.creator".to_owned(),
                scopes: vec!["pro".to_owned()],
                license_type: "perpetual".to_owned(),
                issued_at: now - 1000,
                not_before: now - 1000,
                expires_at: None,
                offline_allowed,
                device_policy: DevicePolicy {
                    max_devices: 2,
                    bound_device_ids: Vec::new(),
                },
                issuer_key_id: kid.to_owned(),
                entitled_major_version: Some(4),
                entitlements: vec![
                    EntitlementGrant {
                        target: "app:mipo.design".to_owned(),
                        kind: "app".to_owned(),
                        duration: "perpetual".to_owned(),
                        expires_at: None,
                        quantity: None,
                        requires_online_attestation: !offline_allowed,
                    },
                ],
                verification_mode: Some(if offline_allowed {
                    "offline_ed25519".to_owned()
                } else {
                    "online_attested".to_owned()
                }),
                channel: Some("pr_contribution".to_owned()),
            };
            let canonical = canonical_json(&serde_json::to_value(&payload).unwrap());
            let mut msg = Vec::new();
            msg.extend_from_slice(LICENSE_DOMAIN_V1);
            msg.extend_from_slice(canonical.as_bytes());
            let sig_b64 = B64.encode(sk.sign(&msg).to_bytes());
            serde_json::to_string(&SignedLicenseEnvelope {
                payload,
                payload_canonical: canonical,
                signature: sig_b64,
                algorithm: "ed25519".to_owned(),
                key_id: kid.to_owned(),
            })
            .unwrap()
        };

        // Active & VerifyOnly keys both verify Schema v2 perpetual licenses offline
        let v_active = import_license_json(
            "local_only",
            &sign_v2(&sk_active, &kid_a, "lic-v2-active", true),
            "dev-k1",
            true,
        )
        .unwrap();
        assert!(v_active.valid);
        assert_eq!(v_active.verification_mode, "offline_ed25519");
        assert!(has_subapp_license("mipo.design", "local_only", "dev-k1", true));

        let v_verify_only = import_license_json(
            "local_only",
            &sign_v2(&sk_rotate_old, &kid_v, "lic-v2-rotated", true),
            "dev-k1",
            true,
        )
        .unwrap();
        assert!(v_verify_only.valid);

        // Revoked key is rejected immediately
        let rev_err = import_license_json(
            "local_only",
            &sign_v2(&sk_revoked, &kid_r, "lic-v2-revoked", true),
            "dev-k1",
            true,
        )
        .unwrap_err();
        assert_eq!(rev_err.code, "LICENSE_KEY_REVOKED");

        // Online-attested entitlement explicitly reports `online_attested` & cannot fake offline activation
        let v_online = evaluate_envelope(
            &serde_json::from_str(&sign_v2(&sk_active, &kid_a, "lic-v2-online", false)).unwrap(),
            "dev-k1",
            true,
            0,
            now_ms(),
        );
        assert!(!v_online.valid);
        assert_eq!(v_online.status, "offline_not_allowed");
        assert_eq!(v_online.verification_mode, "online_attested");

        let tpl = request_template_json("dev-k1", "local_only");
        assert_eq!(tpl["deviceId"], json!("dev-k1"));
        assert!(tpl["channels"].as_array().unwrap().len() >= 4);

        unsafe {
            std::env::remove_var("MIPO_BROWSER_USER_DATA");
            std::env::remove_var("MIPO_LICENSE_TRUSTED_PUBLIC_KEYS");
        }
        server_config::clear_cache_for_tests();
    }

    #[test]
    fn memory_intelligence_pro_entitlement_mapping_respects_legacy_pro_and_rejects_narrow_addons() {
        let now = now_ms();
        let make_view = |product_code: &str, scopes: &[&str], valid: bool, expires_at: Option<i64>| {
            VerifiedLicenseView {
                license_id: format!("lic-{product_code}"),
                product_code: product_code.to_owned(),
                scopes: scopes.iter().map(|s| (*s).to_owned()).collect(),
                license_type: "perpetual".to_owned(),
                subject_email: "user@example.com".to_owned(),
                subject_org: None,
                issued_at: now - 1000,
                expires_at,
                offline_allowed: true,
                entitled_major_version: None,
                entitlements: Vec::new(),
                verification_mode: "offline_ed25519".to_owned(),
                offline_limitations: String::new(),
                valid,
                status: if valid { "active" } else { "invalid" }.to_owned(),
                reason: String::new(),
            }
        };

        // Positive mappings: unified mipo.pro.perpetual, contributor `pro`, and explicit scope.
        assert!(view_grants_memory_intelligence_pro(
            &make_view("mipo.pro.perpetual", &["pro", "app_market", "custom_server"], true, None),
            now
        ));
        assert!(view_grants_memory_intelligence_pro(
            &make_view("mipo.bundle.creator", &["pro"], true, None),
            now
        ));
        assert!(view_grants_memory_intelligence_pro(
            &make_view("mipo.memory.intel.pro", &["memory_intelligence_pro"], true, None),
            now
        ));

        // Negative mappings: narrow add-ons MUST NOT silently unlock Memory Intelligence Pro.
        for (code, scopes) in [
            ("mipo.feature.custom_server", vec!["custom_server"]),
            ("mipo.addon.app_market", vec!["app_market"]),
            ("mipo.addon.skill_market", vec!["skill_market"]),
            ("mipo.feature.major_upgrade", vec!["major_upgrade"]),
            ("mipo.deployment.private", vec!["private_deployment", "custom_server"]),
            ("mipo.subapp.design", vec!["subapp:mipo.design"]),
        ] {
            assert!(
                !view_grants_memory_intelligence_pro(&make_view(code, &scopes, true, None), now),
                "{code} must not unlock memory_intelligence_pro"
            );
        }

        // Invalid/tampered/expired views never unlock Pro even if scopes contain `pro`.
        assert!(!view_grants_memory_intelligence_pro(
            &make_view("mipo.pro.perpetual", &["pro"], false, None),
            now
        ));
    }
}
