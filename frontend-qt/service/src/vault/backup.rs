//! Encrypted SQLCipher database backup & restore using K_BACKUP + STREAM BE32.
//!
//! Because `vault.db` is already encrypted on disk with SQLCipher (`K_DB`),
//! checkpointing the WAL and streaming the encrypted database file through
//! RustCrypto STREAM BE32 under `K_BACKUP` produces a double-encrypted,
//! authenticated backup file without ever creating a plaintext SQLite copy.

#![allow(dead_code)]
use crate::vault::crypto::{self, SymmetricKey};
use crate::vault::store::VaultStore;
use crate::vault::VaultError;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::Path;

const BACKUP_AAD: &[u8] = b"mipo/vault/v1/encrypted-backup";

#[derive(Debug, Clone)]
pub struct BackupResult {
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
    pub created_at: i64,
}

impl BackupResult {
    pub fn to_json(&self) -> Value {
        json!({
            "path": self.path,
            "bytes": self.bytes,
            "sha256": self.sha256,
            "createdAt": self.created_at,
        })
    }
}

fn restrict_file(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = fs::metadata(path) {
            let mut perms = meta.permissions();
            perms.set_mode(0o600);
            let _ = fs::set_permissions(path, perms);
        }
    }
    #[cfg(not(unix))]
    let _ = path;
}

/// Checkpoint the SQLCipher WAL and write an authenticated K_BACKUP-encrypted
/// backup to `dest_path` atomically.
pub fn create_encrypted_backup(
    store: &mut VaultStore,
    backup_key: &SymmetricKey,
    dest_path: &Path,
) -> Result<BackupResult, VaultError> {
    store.checkpoint_truncate()?;
    if let Some(parent) = dest_path.parent() {
        fs::create_dir_all(parent).map_err(|e| VaultError::Io(e.to_string()))?;
    }
    let tmp = dest_path.with_extension(format!("mipobak.{}.tmp", crate::store::new_uuid()));
    let outcome = (|| -> Result<BackupResult, VaultError> {
        let mut src = BufReader::new(File::open(store.path()).map_err(|e| VaultError::Io(e.to_string()))?);
        let out_file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .map_err(|e| VaultError::Io(e.to_string()))?;
        restrict_file(&tmp);
        let mut writer = BufWriter::new(out_file);
        crypto::seal_reader_to_writer(backup_key, BACKUP_AAD, &mut src, &mut writer)?;
        writer.flush().map_err(|e| VaultError::Io(e.to_string()))?;
        drop(writer);

        let mut verify = BufReader::new(File::open(&tmp).map_err(|e| VaultError::Io(e.to_string()))?);
        let mut hasher = Sha256::new();
        let mut buf = [0_u8; 64 * 1024];
        let mut total = 0_u64;
        loop {
            let n = verify.read(&mut buf).map_err(|e| VaultError::Io(e.to_string()))?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
            total += n as u64;
        }
        fs::rename(&tmp, dest_path).map_err(|e| VaultError::Io(e.to_string()))?;
        restrict_file(dest_path);
        Ok(BackupResult {
            path: dest_path.display().to_string(),
            bytes: total,
            sha256: crate::vault::keys::encode_hex(&hasher.finalize()),
            created_at: crate::vault::store::now_ms(),
        })
    })();
    if outcome.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    outcome
}

/// Authenticate & decrypt `backup_path` under `backup_key` into a staging file,
/// verify SQLCipher decryption with `db_key`, then atomically move to `dest_db_path`.
pub fn restore_encrypted_backup(
    backup_path: &Path,
    dest_db_path: &Path,
    backup_key: &SymmetricKey,
    db_key: &SymmetricKey,
) -> Result<(), VaultError> {
    if let Some(parent) = dest_db_path.parent() {
        fs::create_dir_all(parent).map_err(|e| VaultError::Io(e.to_string()))?;
    }
    let stage = dest_db_path.with_extension(format!("restore.{}.tmp", crate::store::new_uuid()));
    let outcome = (|| -> Result<(), VaultError> {
        let mut src = BufReader::new(File::open(backup_path).map_err(|e| VaultError::Io(e.to_string()))?);
        let stage_file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&stage)
            .map_err(|e| VaultError::Io(e.to_string()))?;
        restrict_file(&stage);
        let mut writer = BufWriter::new(stage_file);
        crypto::open_reader_to_writer(backup_key, BACKUP_AAD, &mut src, &mut writer)?;
        writer.flush().map_err(|e| VaultError::Io(e.to_string()))?;
        drop(writer);

        // Verify the restored SQLCipher database opens cleanly with K_DB before replacing target.
        let verified = VaultStore::open(&stage, db_key)?;
        drop(verified);

        // Remove stale WAL/SHM files next to target before atomic swap.
        let _ = fs::remove_file(format!("{}-wal", dest_db_path.display()));
        let _ = fs::remove_file(format!("{}-shm", dest_db_path.display()));
        let _ = fs::remove_file(format!("{}-wal", stage.display()));
        let _ = fs::remove_file(format!("{}-shm", stage.display()));
        fs::rename(&stage, dest_db_path).map_err(|e| VaultError::Io(e.to_string()))?;
        restrict_file(dest_db_path);
        Ok(())
    })();
    if outcome.is_err() {
        let _ = fs::remove_file(&stage);
        let _ = fs::remove_file(format!("{}-wal", stage.display()));
        let _ = fs::remove_file(format!("{}-shm", stage.display()));
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::keys::derive_subkeys;
    use tempfile::tempdir;

    #[test]
    fn encrypted_backup_and_restore_roundtrip_and_rejects_tamper_or_wrong_keys() {
        let dir = tempdir().unwrap();
        let master = SymmetricKey::random().unwrap();
        let sub = derive_subkeys(&master).unwrap();
        let db_path = dir.path().join("vault.db");
        let backup_path = dir.path().join("vault.mipobak");
        let restored_path = dir.path().join("restored.db");

        let mut store = VaultStore::open(&db_path, &sub.db).unwrap();
        store.meta_set("important-key", "super-secret-backup-value").unwrap();
        let info = create_encrypted_backup(&mut store, &sub.backup, &backup_path).unwrap();
        assert!(info.bytes > 0);
        assert_eq!(info.sha256.len(), 64);
        drop(store);

        // Backup file must not contain SQLite magic or plaintext.
        let raw = fs::read(&backup_path).unwrap();
        assert!(!raw.starts_with(b"SQLite format 3"));
        assert!(!raw.windows(12).any(|w| w == b"super-secret"));

        // Wrong backup key must fail.
        let wrong = SymmetricKey::random().unwrap();
        assert!(restore_encrypted_backup(&backup_path, &restored_path, &wrong, &sub.db).is_err());
        assert!(!restored_path.exists());

        // Wrong db key must fail validation before moving into place.
        assert!(restore_encrypted_backup(&backup_path, &restored_path, &sub.backup, &wrong).is_err());
        assert!(!restored_path.exists());

        // Valid restore succeeds and recovers exact metadata.
        restore_encrypted_backup(&backup_path, &restored_path, &sub.backup, &sub.db).unwrap();
        let reopened = VaultStore::open(&restored_path, &sub.db).unwrap();
        assert_eq!(reopened.meta_get("important-key").unwrap().as_deref(), Some("super-secret-backup-value"));

        // Tampered backup must fail authentication.
        let mut tampered = fs::read(&backup_path).unwrap();
        let last = tampered.len() - 1;
        tampered[last] ^= 0xFF;
        let bad_path = dir.path().join("tampered.mipobak");
        fs::write(&bad_path, tampered).unwrap();
        assert!(restore_encrypted_backup(&bad_path, &dir.path().join("bad.db"), &sub.backup, &sub.db).is_err());
    }
}
