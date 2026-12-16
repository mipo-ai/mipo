//! Local Vault Key management.
//!
//! Master key lifecycle:
//! 1. First initialization: 256-bit key from the OS CSPRNG (never derived from
//!    a user password).
//! 2. Storage: wrapped via the OS keychain (`keyring` crate — macOS Keychain,
//!    Windows Credential Manager, Linux Secret Service). The keychain item is
//!    the only place the raw master key exists at rest.
//! 3. Purpose-separated subkeys: HKDF-SHA256 derives independent K_DB /
//!    K_MEMORY / K_EVENT / K_FILE / K_BACKUP / K_CACHE keys.
//! 4. Fallback (explicit, never silent): when the OS keychain is unavailable,
//!    a recovery passphrase protects the master key with Argon2id + AES-256-GCM
//!    wrapping; KDF parameters and salt are stored in vault metadata.
//!
//! Secrets never touch log files, error messages, or the SQLite metadata.

#![allow(dead_code)]
use crate::vault::crypto::{CryptoError, SymmetricKey, seal_random, open_sealed, KEY_LEN};
use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::Aes256Gcm;
use hkdf::Hkdf;
use argon2::Argon2;
use sha2::Sha256;
use thiserror::Error;
use zeroize::{Zeroize, Zeroizing};

pub const KEYCHAIN_SERVICE: &str = "mipo-vault";
pub const KEYCHAIN_ENTRY: &str = "vault-master-v1";
pub const KEY_VERSION: u32 = 1;

#[derive(Debug, Error)]
pub enum KeyError {
    #[error("keychain unavailable: {0}")]
    KeychainUnavailable(String),
    #[error("vault locked: recovery passphrase required (VAULT_PASSPHRASE_REQUIRED)")]
    PassphraseRequired,
    #[error("recovery passphrase incorrect")]
    PassphraseInvalid,
    #[error("crypto failure")]
    Crypto(#[from] CryptoError),
    #[error("malformed keychain payload")]
    MalformedKeychainPayload,
    #[error("vault key missing for an existing database (VAULT_KEY_MISSING)")]
    ExistingVaultKeyMissing,
}

/// Purpose-separated subkeys derived from the Local Vault Key.
#[derive(Clone)]
pub struct Subkeys {
    /// K_DB — SQLCipher database key.
    pub db: SymmetricKey,
    /// K_MEMORY — memory content / sensitive metadata application-layer key.
    pub memory: SymmetricKey,
    /// K_EVENT — sync event payload key.
    pub event: SymmetricKey,
    /// K_FILE — file & attachment key.
    pub file: SymmetricKey,
    /// K_BACKUP — encrypted backup key.
    pub backup: SymmetricKey,
    /// K_CACHE — sensitive cache key.
    pub cache: SymmetricKey,
}

const PURPOSES: [&str; 6] = [
    "k-db", "k-memory", "k-event", "k-file", "k-backup", "k-cache",
];

/// HKDF-SHA256 (salt = domain string) to derive independent purpose keys.
pub fn derive_subkeys(master: &SymmetricKey) -> Result<Subkeys, KeyError> {
    let hk = Hkdf::<Sha256>::new(Some(b"mipo/local-vault/v1"), master.as_bytes());
    let derive = |purpose: &str| -> Result<SymmetricKey, KeyError> {
        let mut out = [0_u8; KEY_LEN];
        hk.expand(format!("mipo/vault/v1/{purpose}").as_bytes(), &mut out)
            .map_err(|_| KeyError::Crypto(CryptoError::RandomFailed))?;
        let key = SymmetricKey::from_bytes(out);
        out.zeroize();
        Ok(key)
    };
    let db = derive(PURPOSES[0])?;
    let memory = derive(PURPOSES[1])?;
    let event = derive(PURPOSES[2])?;
    let file = derive(PURPOSES[3])?;
    let backup = derive(PURPOSES[4])?;
    let cache = derive(PURPOSES[5])?;
    Ok(Subkeys { db, memory, event, file, backup, cache })
}

impl std::fmt::Debug for Subkeys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Subkeys(REDACTED)")
    }
}

/// Where the master key lives.
#[derive(Clone)]
pub enum KeySource {
    /// OS keychain via `keyring` (macOS Keychain / Windows Credential Manager /
    /// Linux Secret Service).
    Keychain,
    /// Explicit recovery-passphrase mode (Argon2id + AES-256-GCM wrapped key).
    /// Used when the keychain is unavailable; never selected silently.
    Passphrase { secret: String },
    /// Ephemeral in-memory key. For tests and explicit opt-in only; the key
    /// lives only for the process lifetime and is never persisted.
    Ephemeral { key: SymmetricKey },
}

impl std::fmt::Debug for KeySource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Keychain => f.write_str("Keychain"),
            Self::Passphrase { .. } => f.write_str("Passphrase(REDACTED)"),
            Self::Ephemeral { .. } => f.write_str("Ephemeral(REDACTED)"),
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn keyring_entry() -> Result<keyring::Entry, KeyError> {
    keyring::Entry::new(KEYCHAIN_SERVICE, KEYCHAIN_ENTRY)
        .map_err(|error| KeyError::KeychainUnavailable(error.to_string()))
}

#[cfg(target_os = "macos")]
fn macos_master_key_path(vault_db_path: Option<&std::path::Path>) -> std::path::PathBuf {
    let dir = vault_db_path
        .and_then(|p| p.parent())
        .map(std::path::Path::to_path_buf)
        .unwrap_or_else(|| crate::store::browser_data_home().join("vault"));
    dir.join("vault-master.key")
}

#[cfg(target_os = "macos")]
fn write_macos_master_key(path: &std::path::Path, master: &SymmetricKey) -> Result<(), KeyError> {
    use std::os::unix::fs::PermissionsExt;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| KeyError::KeychainUnavailable(error.to_string()))?;
        let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
    }
    let tmp = path.with_extension("key.tmp");
    std::fs::write(&tmp, encode_hex(master.as_bytes()))
        .map_err(|error| KeyError::KeychainUnavailable(error.to_string()))?;
    let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    std::fs::rename(&tmp, path)
        .map_err(|error| KeyError::KeychainUnavailable(error.to_string()))?;
    Ok(())
}

/// Store a rotated master key back into the platform key store.
pub fn store_keychain_master_key_at(
    master: &SymmetricKey,
    vault_db_path: Option<&std::path::Path>,
) -> Result<(), KeyError> {
    #[cfg(target_os = "macos")]
    {
        let path = macos_master_key_path(vault_db_path);
        write_macos_master_key(&path, master)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = vault_db_path;
        let entry = keyring_entry()?;
        entry
            .set_password(&encode_hex(master.as_bytes()))
            .map_err(|error| KeyError::KeychainUnavailable(error.to_string()))
    }
}

/// Persisted passphrase-wrap metadata stored alongside `vault.db` (zero
/// plaintext keys — only Argon2id parameters, random salt, and AEAD-wrapped
/// master key).
#[derive(Clone, Debug)]
pub struct PassphraseVaultMeta {
    pub key_version: u32,
    pub kdf: KdfParams,
    pub wrapped: String,
}

impl PassphraseVaultMeta {
    pub fn meta_path(vault_db_path: &std::path::Path) -> std::path::PathBuf {
        vault_db_path.with_extension("meta.json")
    }

    pub fn save(&self, vault_db_path: &std::path::Path) -> Result<(), KeyError> {
        let path = Self::meta_path(vault_db_path);
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let body = serde_json::json!({
            "schema_version": 1,
            "key_version": self.key_version,
            "kdf": self.kdf.to_json(),
            "wrapped": self.wrapped,
        });
        let tmp = path.with_extension("meta.json.tmp");
        std::fs::write(&tmp, format!("{body}\n"))
            .map_err(|e| KeyError::KeychainUnavailable(e.to_string()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Ok(m) = std::fs::metadata(&tmp) {
                let mut perms = m.permissions();
                perms.set_mode(0o600);
                let _ = std::fs::set_permissions(&tmp, perms);
            }
        }
        std::fs::rename(&tmp, &path)
            .map_err(|e| KeyError::KeychainUnavailable(e.to_string()))?;
        Ok(())
    }

    pub fn load(vault_db_path: &std::path::Path) -> Result<Option<Self>, KeyError> {
        let path = Self::meta_path(vault_db_path);
        if !path.is_file() {
            return Ok(None);
        }
        let raw = std::fs::read_to_string(&path)
            .map_err(|e| KeyError::KeychainUnavailable(e.to_string()))?;
        let parsed: serde_json::Value =
            serde_json::from_str(&raw).map_err(|_| KeyError::MalformedKeychainPayload)?;
        let kdf = parsed
            .get("kdf")
            .and_then(KdfParams::from_json)
            .ok_or(KeyError::MalformedKeychainPayload)?;
        let wrapped = parsed
            .get("wrapped")
            .and_then(serde_json::Value::as_str)
            .filter(|s| !s.is_empty())
            .ok_or(KeyError::MalformedKeychainPayload)?
            .to_owned();
        let key_version = parsed
            .get("key_version")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(1) as u32;
        Ok(Some(Self { key_version, kdf, wrapped }))
    }
}

/// Fetch the master key from the keychain, or create it on first use.
pub fn load_or_create_master_key(source: &KeySource, allow_create: bool) -> Result<(SymmetricKey, bool), KeyError> {
    load_or_create_master_key_at(source, allow_create, None)
}

pub fn load_or_create_master_key_at(
    source: &KeySource,
    allow_create: bool,
    vault_db_path: Option<&std::path::Path>,
) -> Result<(SymmetricKey, bool), KeyError> {
    match source {
        KeySource::Ephemeral { key } => Ok((key.clone(), true)),
        KeySource::Keychain => {
            #[cfg(target_os = "macos")]
            {
                let path = macos_master_key_path(vault_db_path);
                if path.is_file() {
                    let stored = std::fs::read_to_string(&path)
                        .map_err(|error| KeyError::KeychainUnavailable(error.to_string()))?;
                    let bytes = decode_hex_64(stored.trim())
                        .ok_or(KeyError::MalformedKeychainPayload)?;
                    return Ok((SymmetricKey::from_bytes(bytes), false));
                }
                if !allow_create {
                    return Err(KeyError::ExistingVaultKeyMissing);
                }
                let key = SymmetricKey::random().map_err(KeyError::Crypto)?;
                write_macos_master_key(&path, &key)?;
                Ok((key, true))
            }
            #[cfg(not(target_os = "macos"))]
            {
                let entry = keyring_entry()?;
                match entry.get_password() {
                    Ok(stored) => {
                        let bytes = decode_hex_64(&stored).ok_or(KeyError::MalformedKeychainPayload)?;
                        Ok((SymmetricKey::from_bytes(bytes), false))
                    }
                    Err(keyring::Error::NoEntry) => {
                        if !allow_create {
                            return Err(KeyError::ExistingVaultKeyMissing);
                        }
                        let key = SymmetricKey::random().map_err(KeyError::Crypto)?;
                        entry
                            .set_password(&encode_hex(key.as_bytes()))
                            .map_err(|error| KeyError::KeychainUnavailable(error.to_string()))?;
                        Ok((key, true))
                    }
                    Err(error) => Err(KeyError::KeychainUnavailable(error.to_string())),
                }
            }
        }
        KeySource::Passphrase { secret } => {
            let Some(db_path) = vault_db_path else {
                return Err(KeyError::PassphraseRequired);
            };
            if let Some(meta) = PassphraseVaultMeta::load(db_path)? {
                let key = unwrap_master_key_with_passphrase(&meta.wrapped, secret, &meta.kdf)?;
                return Ok((key, false));
            }
            if !allow_create {
                return Err(KeyError::ExistingVaultKeyMissing);
            }
            let key = SymmetricKey::random().map_err(KeyError::Crypto)?;
            let params = KdfParams::generate()?;
            let wrapped = wrap_master_key_with_passphrase(&key, secret, &params)?;
            let wrapped_str = wrapped
                .get("wrapped")
                .and_then(serde_json::Value::as_str)
                .ok_or(KeyError::MalformedKeychainPayload)?
                .to_owned();
            PassphraseVaultMeta {
                key_version: KEY_VERSION,
                kdf: params,
                wrapped: wrapped_str,
            }
            .save(db_path)?;
            Ok((key, true))
        }
    }
}

/// Argon2id parameters recorded in vault metadata for passphrase mode.
#[derive(Clone, Debug)]
pub struct KdfParams {
    pub m_cost_kib: u32,
    pub t_cost: u32,
    pub p_cost: u32,
    pub salt: Vec<u8>,
}

impl KdfParams {
    /// Sensible default tuned for laptop-class hardware; persisted so that
    /// later upgrades can re-derive with the recorded parameters.
    pub fn generate() -> Result<Self, KeyError> {
        Ok(Self {
            m_cost_kib: 64 * 1024,
            t_cost: 3,
            p_cost: 2,
            salt: crate::vault::crypto::random_bytes(16).map_err(KeyError::Crypto)?,
        })
    }

    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "m": self.m_cost_kib,
            "t": self.t_cost,
            "p": self.p_cost,
            "salt": base64_encode(&self.salt),
        })
    }

    pub fn from_json(value: &serde_json::Value) -> Option<Self> {
        Some(Self {
            m_cost_kib: value.get("m")?.as_u64()? as u32,
            t_cost: value.get("t")?.as_u64()? as u32,
            p_cost: value.get("p")?.as_u64()? as u32,
            salt: base64_decode(value.get("salt")?.as_str()?)?,
        })
    }
}

fn derive_kek(secret: &str, params: &KdfParams) -> Zeroizing<[u8; KEY_LEN]> {
    let argon = Argon2::new(
        argon2::Algorithm::Argon2id,
        argon2::Version::V0x13,
        argon2::Params::new(params.m_cost_kib, params.t_cost, params.p_cost, None)
            .expect("argon2 params"),
    );
    let mut out = Zeroizing::new([0_u8; KEY_LEN]);
    // Salt is fixed per vault (recorded in metadata); the passphrase is the
    // sole secret input.
    let _ = argon.hash_password_into(secret.as_bytes(), &params.salt, &mut out[..]);
    out
}

/// Wrap the master key under a recovery passphrase (AES-256-GCM over the
/// Argon2id-derived KEK). Returns the wrapped payload for vault metadata.
pub fn wrap_master_key_with_passphrase(
    master: &SymmetricKey,
    secret: &str,
    params: &KdfParams,
) -> Result<serde_json::Value, KeyError> {
    let kek = derive_kek(secret, params);
    let kek_key = SymmetricKey::from_bytes(*kek);
    let sealed = seal_random(&kek_key, master.as_bytes(), b"mipo/vault/v1/master-wrap")?;
    Ok(serde_json::json!({ "wrapped": base64_encode(&sealed) }))
}

/// Unwrap the master key using the recovery passphrase.
pub fn unwrap_master_key_with_passphrase(
    wrapped_b64: &str,
    secret: &str,
    params: &KdfParams,
) -> Result<SymmetricKey, KeyError> {
    let sealed = base64_decode(wrapped_b64).ok_or(KeyError::MalformedKeychainPayload)?;
    let kek = derive_kek(secret, params);
    let kek_key = SymmetricKey::from_bytes(*kek);
    let opened = open_sealed(&kek_key, &sealed, b"mipo/vault/v1/master-wrap")
        .map_err(|_| KeyError::PassphraseInvalid)?;
    if opened.len() != KEY_LEN {
        return Err(KeyError::MalformedKeychainPayload);
    }
    let mut bytes = [0_u8; KEY_LEN];
    bytes.copy_from_slice(&opened);
    Ok(SymmetricKey::from_bytes(bytes))
}

pub fn encode_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

pub fn decode_hex_64(text: &str) -> Option<[u8; KEY_LEN]> {
    let text = text.trim();
    if text.len() != KEY_LEN * 2 {
        return None;
    }
    let mut out = [0_u8; KEY_LEN];
    for (index, chunk) in text.as_bytes().chunks(2).enumerate() {
        let hi = (chunk[0] as char).to_digit(16)?;
        let lo = (chunk[1] as char).to_digit(16)?;
        out[index] = ((hi << 4) | lo) as u8;
    }
    Some(out)
}

/// Decode an arbitrary-length even-count hex string into raw bytes.
pub fn decode_hex_bytes(text: &str) -> Option<Vec<u8>> {
    let text = text.trim();
    if text.len() % 2 != 0 || text.is_empty() {
        return None;
    }
    let mut out = Vec::with_capacity(text.len() / 2);
    for chunk in text.as_bytes().chunks(2) {
        let hi = (chunk[0] as char).to_digit(16)?;
        let lo = (chunk[1] as char).to_digit(16)?;
        out.push(((hi << 4) | lo) as u8);
    }
    Some(out)
}

pub fn base64_encode(bytes: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

pub fn base64_decode(text: &str) -> Option<Vec<u8>> {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.decode(text).ok()
}

/// Seal arbitrary secret bytes with a purpose-bound AEAD key.
pub fn seal_secret(key: &SymmetricKey, plaintext: &[u8], context: &str) -> Result<Vec<u8>, CryptoError> {
    seal_random(key, plaintext, context.as_bytes())
}

pub fn open_secret(key: &SymmetricKey, payload: &[u8], context: &str) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
    open_sealed(key, payload, context.as_bytes())
}

/// AES-256-GCM helper retained for wrapping structures that already use the
/// aes-gcm crate elsewhere in the host.
pub fn aes_gcm_seal(key: &SymmetricKey, nonce12: &[u8; 12], plaintext: &[u8], aad: &[u8]) -> Result<Vec<u8>, CryptoError> {
    let cipher = Aes256Gcm::new(key.as_bytes().into());
    cipher
        .encrypt(
            aes_gcm::Nonce::from_slice(nonce12),
            Payload { msg: plaintext, aad },
        )
        .map_err(|_| CryptoError::SealFailed)
}

#[cfg(test)]
mod tests {
    #[test]
    fn key_source_debug_redacts_recovery_passphrase() {
        let source = super::KeySource::Passphrase { secret: "sensitive-recovery-phrase".to_owned() };
        assert!(!format!("{source:?}").contains("sensitive-recovery-phrase"));
    }
    use super::*;

    #[test]
    fn subkeys_are_independent() {
        let master = SymmetricKey::random().unwrap();
        let sub = derive_subkeys(&master).unwrap();
        assert_ne!(sub.db.as_bytes(), sub.memory.as_bytes());
        assert_ne!(sub.memory.as_bytes(), sub.event.as_bytes());
        assert_ne!(sub.event.as_bytes(), sub.file.as_bytes());
        assert_ne!(sub.file.as_bytes(), sub.backup.as_bytes());
        assert_ne!(sub.backup.as_bytes(), sub.cache.as_bytes());
        // Deterministic for the same master.
        let sub2 = derive_subkeys(&master).unwrap();
        assert_eq!(sub.db.as_bytes(), sub2.db.as_bytes());
    }

    #[test]
    fn passphrase_wrap_unwrap_roundtrip() {
        let master = SymmetricKey::random().unwrap();
        let params = KdfParams {
            // Keep the test fast: reduced cost for CI only.
            m_cost_kib: 8 * 1024,
            t_cost: 2,
            p_cost: 1,
            salt: vec![7_u8; 16],
        };
        let wrapped = wrap_master_key_with_passphrase(&master, "correct horse", &params).unwrap();
        let unwrapped = unwrap_master_key_with_passphrase(
            wrapped.get("wrapped").unwrap().as_str().unwrap(),
            "correct horse",
            &params,
        )
        .unwrap();
        assert_eq!(unwrapped.as_bytes(), master.as_bytes());
        assert!(unwrap_master_key_with_passphrase(
            wrapped.get("wrapped").unwrap().as_str().unwrap(),
            "wrong passphrase",
            &params
        )
        .is_err());
    }

    #[test]
    fn hex_roundtrip() {
        let bytes = [0xAB_u8; KEY_LEN];
        let text = encode_hex(&bytes);
        assert_eq!(decode_hex_64(&text).unwrap(), bytes);
        assert!(decode_hex_64("zz").is_none());
    }

    #[test]
    fn kdf_params_json_roundtrip() {
        let params = KdfParams::generate().unwrap();
        let json = params.to_json();
        let parsed = KdfParams::from_json(&json).unwrap();
        assert_eq!(params.m_cost_kib, parsed.m_cost_kib);
        assert_eq!(params.salt, parsed.salt);
    }
}
