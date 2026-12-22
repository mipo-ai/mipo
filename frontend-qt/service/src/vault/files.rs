//! Encrypted local file store backed by K_FILE and streaming STREAM BE32.
//!
//! Large files are encrypted in fixed 4 MiB authenticated chunks directly from
//! `Read` to `Write`, so memory usage stays bounded and plaintext never lands
//! in temporary cache directories.

#![allow(dead_code)]
use crate::vault::crypto::{self, SymmetricKey};
use crate::vault::VaultError;
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct SealedFileMeta {
    pub file_id: String,
    pub encrypted_path: PathBuf,
    pub plaintext_sha256: String,
    pub plaintext_bytes: u64,
    pub ciphertext_bytes: u64,
}

pub fn valid_file_id(file_id: &str) -> bool {
    !file_id.is_empty()
        && file_id.len() <= 128
        && file_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

fn file_aad(account_id: &str, file_id: &str, key_version: u32) -> Vec<u8> {
    format!("mipo/vault/v1/file|account={account_id}|file={file_id}|kv={key_version}").into_bytes()
}

fn ensure_private_dir(dir: &Path) -> Result<(), VaultError> {
    fs::create_dir_all(dir).map_err(|e| VaultError::Io(e.to_string()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = fs::metadata(dir) {
            let mut perms = meta.permissions();
            perms.set_mode(0o700);
            let _ = fs::set_permissions(dir, perms);
        }
    }
    Ok(())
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

struct HashingReader<R> {
    inner: R,
    hasher: Sha256,
    bytes: u64,
}

impl<R: Read> Read for HashingReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        if n > 0 {
            self.hasher.update(&buf[..n]);
            self.bytes += n as u64;
        }
        Ok(n)
    }
}

/// Stream-encrypt a source file into `<vault_files_dir>/<file_id>.mfile` using
/// K_FILE and STREAM BE32 without writing any intermediate plaintext copy.
pub fn seal_file_to_vault(
    files_dir: &Path,
    file_key: &SymmetricKey,
    account_id: &str,
    file_id: &str,
    key_version: u32,
    source_path: &Path,
) -> Result<SealedFileMeta, VaultError> {
    if !valid_file_id(file_id) {
        return Err(VaultError::Io("invalid file_id (path characters forbidden)".to_owned()));
    }
    ensure_private_dir(files_dir)?;
    let dest = files_dir.join(format!("{file_id}.mfile"));
    let tmp = files_dir.join(format!(".{file_id}.{}.tmp", crate::store::new_uuid()));
    let aad = file_aad(account_id, file_id, key_version);

    let result = (|| -> Result<SealedFileMeta, VaultError> {
        let src = File::open(source_path).map_err(|e| VaultError::Io(e.to_string()))?;
        let mut reader = HashingReader {
            inner: BufReader::new(src),
            hasher: Sha256::new(),
            bytes: 0,
        };
        let out_file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .map_err(|e| VaultError::Io(e.to_string()))?;
        restrict_file(&tmp);
        let mut writer = BufWriter::new(out_file);
        crypto::seal_reader_to_writer(file_key, &aad, &mut reader, &mut writer)?;
        writer.flush().map_err(|e| VaultError::Io(e.to_string()))?;
        drop(writer);
        let ciphertext_bytes = fs::metadata(&tmp).map_err(|e| VaultError::Io(e.to_string()))?.len();
        fs::rename(&tmp, &dest).map_err(|e| VaultError::Io(e.to_string()))?;
        restrict_file(&dest);
        let plaintext_sha256 = crate::vault::keys::encode_hex(&reader.hasher.finalize());
        Ok(SealedFileMeta {
            file_id: file_id.to_owned(),
            encrypted_path: dest,
            plaintext_sha256,
            plaintext_bytes: reader.bytes,
            ciphertext_bytes,
        })
    })();

    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// Stream-decrypt a vaulted `.mfile` into any `Write` sink (in-memory or
/// caller-authorized destination) while authenticating every chunk and AAD.
pub fn open_vault_file_to_writer<W: Write>(
    files_dir: &Path,
    file_key: &SymmetricKey,
    account_id: &str,
    file_id: &str,
    key_version: u32,
    writer: &mut W,
) -> Result<String, VaultError> {
    if !valid_file_id(file_id) {
        return Err(VaultError::Io("invalid file_id (path characters forbidden)".to_owned()));
    }
    let src_path = files_dir.join(format!("{file_id}.mfile"));
    let mut reader = BufReader::new(File::open(&src_path).map_err(|e| VaultError::Io(e.to_string()))?);
    let aad = file_aad(account_id, file_id, key_version);
    let mut hasher = Sha256::new();
    struct HashingWriter<'a, W> {
        inner: &'a mut W,
        hasher: &'a mut Sha256,
    }
    impl<W: Write> Write for HashingWriter<'_, W> {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            let n = self.inner.write(buf)?;
            self.hasher.update(&buf[..n]);
            Ok(n)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            self.inner.flush()
        }
    }
    let mut hw = HashingWriter { inner: writer, hasher: &mut hasher };
    crypto::open_reader_to_writer(file_key, &aad, &mut reader, &mut hw)?;
    hw.flush().map_err(|e| VaultError::Io(e.to_string()))?;
    Ok(crate::vault::keys::encode_hex(&hasher.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn streams_encrypted_file_without_plaintext_on_disk_and_rejects_tampering() {
        let dir = tempdir().unwrap();
        let files_dir = dir.path().join("files");
        let src = dir.path().join("source.bin");
        let mut content = b"SUPER-SECRET-MIPO-ATTACHMENT-PAYLOAD-".repeat(200);
        content.extend_from_slice(&vec![0xAB; 65536]);
        fs::write(&src, &content).unwrap();

        let key = SymmetricKey::random().unwrap();
        let meta = seal_file_to_vault(&files_dir, &key, "acct-1", "file_001", 1, &src).unwrap();
        assert_eq!(meta.plaintext_bytes, content.len() as u64);

        let disk_bytes = fs::read(&meta.encrypted_path).unwrap();
        assert!(!disk_bytes.windows(12).any(|w| w == b"SUPER-SECRET"));

        // Verify no leftover .tmp files exist.
        let leftover: Vec<_> = fs::read_dir(&files_dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftover.is_empty());

        // Roundtrip decrypt.
        let mut recovered = Vec::new();
        let sha = open_vault_file_to_writer(&files_dir, &key, "acct-1", "file_001", 1, &mut recovered).unwrap();
        assert_eq!(recovered, content);
        assert_eq!(sha, meta.plaintext_sha256);

        // Wrong account AAD or wrong key must fail.
        assert!(open_vault_file_to_writer(&files_dir, &key, "acct-2", "file_001", 1, &mut Vec::new()).is_err());
        let other_key = SymmetricKey::random().unwrap();
        assert!(open_vault_file_to_writer(&files_dir, &other_key, "acct-1", "file_001", 1, &mut Vec::new()).is_err());

        // Path traversal must be rejected.
        assert!(seal_file_to_vault(&files_dir, &key, "acct-1", "../escape", 1, &src).is_err());
        assert!(open_vault_file_to_writer(&files_dir, &key, "acct-1", "../escape", 1, &mut Vec::new()).is_err());
    }
}
