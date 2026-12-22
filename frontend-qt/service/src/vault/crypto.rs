//! Application-layer authenticated encryption for the MIPO local vault.
//!
//! Primitive: XChaCha20-Poly1305 (RustCrypto `chacha20poly1305`, 256-bit keys,
//! 192-bit random nonces). Key material is held in `zeroize`-protected buffers.
//! The chunked in-memory helpers use RustCrypto's STREAM construction. They
//! are not a file-transfer implementation or a streaming I/O interface.
//!
//! No custom cryptographic primitives are implemented here: this module only
//! composes published, reviewed constructions.

#![allow(dead_code)]
use aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use ring::rand::{SecureRandom, SystemRandom};
use thiserror::Error;
use zeroize::Zeroizing;

/// 256-bit symmetric key.
pub const KEY_LEN: usize = 32;
/// 192-bit XChaCha20 nonce.
pub const NONCE_LEN: usize = 24;
/// Per-chunk plaintext size for streamed sealing (4 MiB).
pub const STREAM_CHUNK_SIZE: usize = 4 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum CryptoError {
    #[error("random generation failed")]
    RandomFailed,
    #[error("invalid key length")]
    InvalidKeyLength,
    #[error("decryption failed: authentication error (wrong key, wrong AAD, or tampered ciphertext)")]
    OpenFailed,
    #[error("malformed sealed payload")]
    Malformed,
    #[error("encryption failed")]
    SealFailed,
}

/// Zeroizing wrapper around a 256-bit symmetric key.
#[derive(Clone, PartialEq, Eq)]
pub struct SymmetricKey(Zeroizing<[u8; KEY_LEN]>);

impl std::fmt::Debug for SymmetricKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never render key material.
        f.write_str("SymmetricKey(REDACTED)")
    }
}

impl SymmetricKey {
    pub fn from_bytes(bytes: [u8; KEY_LEN]) -> Self {
        Self(Zeroizing::new(bytes))
    }

    /// Generate a fresh key from the OS CSPRNG.
    pub fn random() -> Result<Self, CryptoError> {
        let rng = SystemRandom::new();
        let mut bytes = [0_u8; KEY_LEN];
        rng.fill(&mut bytes)
            .map_err(|_| CryptoError::RandomFailed)?;
        Ok(Self::from_bytes(bytes))
    }

    pub fn as_bytes(&self) -> &[u8; KEY_LEN] {
        &self.0
    }
}

/// Generate a fresh 192-bit random nonce.
pub fn random_nonce() -> Result<[u8; NONCE_LEN], CryptoError> {
    let rng = SystemRandom::new();
    let mut nonce = [0_u8; NONCE_LEN];
    rng.fill(&mut nonce)
        .map_err(|_| CryptoError::RandomFailed)?;
    Ok(nonce)
}

/// Generate `n` random bytes (device ids, salts, etc.).
pub fn random_bytes(n: usize) -> Result<Vec<u8>, CryptoError> {
    let rng = SystemRandom::new();
    let mut bytes = vec![0_u8; n];
    rng.fill(&mut bytes[..])
        .map_err(|_| CryptoError::RandomFailed)?;
    Ok(bytes)
}

fn cipher(key: &SymmetricKey) -> XChaCha20Poly1305 {
    XChaCha20Poly1305::new(key.as_bytes().into())
}

/// Seal `plaintext` with an explicit nonce. Returns ciphertext only.
/// Prefer [`seal_random`] for anything one-shot.
pub fn seal(
    key: &SymmetricKey,
    nonce: &[u8; NONCE_LEN],
    plaintext: &[u8],
    aad: &[u8],
) -> Result<Vec<u8>, CryptoError> {
    cipher(key)
        .encrypt(
            XNonce::from_slice(nonce),
            Payload {
                msg: plaintext,
                aad,
            },
        )
        .map_err(|_| CryptoError::SealFailed)
}

/// Open `ciphertext` sealed with an explicit nonce.
pub fn open(
    key: &SymmetricKey,
    nonce: &[u8; NONCE_LEN],
    ciphertext: &[u8],
    aad: &[u8],
) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
    cipher(key)
        .decrypt(
            XNonce::from_slice(nonce),
            Payload {
                msg: ciphertext,
                aad,
            },
        )
        .map(Zeroizing::new)
        .map_err(|_| CryptoError::OpenFailed)
}

/// Seal with a fresh random nonce; returns `nonce || ciphertext`.
pub fn seal_random(key: &SymmetricKey, plaintext: &[u8], aad: &[u8]) -> Result<Vec<u8>, CryptoError> {
    let nonce = random_nonce()?;
    let body = seal(key, &nonce, plaintext, aad)?;
    let mut out = Vec::with_capacity(NONCE_LEN + body.len());
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&body);
    Ok(out)
}

/// Open a payload produced by [`seal_random`].
pub fn open_sealed(key: &SymmetricKey, payload: &[u8], aad: &[u8]) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
    if payload.len() < NONCE_LEN + 16 {
        return Err(CryptoError::Malformed);
    }
    let (nonce, body) = payload.split_at(NONCE_LEN);
    let mut nonce_bytes = [0_u8; NONCE_LEN];
    nonce_bytes.copy_from_slice(nonce);
    open(key, &nonce_bytes, body, aad)
}

/// Versioned framing for RustCrypto STREAM BE32: magic, 19-byte random STREAM
/// nonce, then length-prefixed authenticated segments. STREAM owns nonce
/// counters and authenticates segment order and the final-segment marker.
const STREAM_DOMAIN: &[u8] = b"mipo/vault/v1/stream";
const STREAM_MAGIC: &[u8; 8] = b"MIPOST02";
const STREAM_NONCE_SIZE: usize = 19;
const STREAM_FILE_MAGIC: &[u8; 8] = b"MIPOST03";

/// True streaming authenticated encryption from `Read` to `Write` using
/// RustCrypto STREAM BE32 (XChaCha20-Poly1305) in bounded 4 MiB chunks with
/// caller-provided AAD binding.
pub fn seal_reader_to_writer<R: std::io::Read, W: std::io::Write>(
    key: &SymmetricKey,
    aad: &[u8],
    reader: &mut R,
    writer: &mut W,
) -> Result<(), CryptoError> {
    seal_reader_to_writer_chunked(key, aad, reader, writer, STREAM_CHUNK_SIZE)
}

pub fn seal_reader_to_writer_chunked<R: std::io::Read, W: std::io::Write>(
    key: &SymmetricKey,
    aad: &[u8],
    reader: &mut R,
    writer: &mut W,
    chunk_size: usize,
) -> Result<(), CryptoError> {
    use aead::stream::{EncryptorBE32, Nonce, StreamBE32};
    if chunk_size == 0 || chunk_size > 16 * 1024 * 1024 {
        return Err(CryptoError::Malformed);
    }
    let nonce = random_bytes(STREAM_NONCE_SIZE)?;
    let cipher = XChaCha20Poly1305::new_from_slice(key.as_bytes()).map_err(|_| CryptoError::InvalidKeyLength)?;
    let mut stream = EncryptorBE32::from_aead(
        cipher,
        Nonce::<XChaCha20Poly1305, StreamBE32<XChaCha20Poly1305>>::from_slice(&nonce),
    );
    writer.write_all(STREAM_FILE_MAGIC).map_err(|_| CryptoError::SealFailed)?;
    writer.write_all(&(chunk_size as u32).to_be_bytes()).map_err(|_| CryptoError::SealFailed)?;
    writer.write_all(&nonce).map_err(|_| CryptoError::SealFailed)?;

    let mut cur = Zeroizing::new(vec![0_u8; chunk_size]);
    let mut next = Zeroizing::new(vec![0_u8; chunk_size]);
    let mut cur_len = read_full(reader, &mut cur)?;
    loop {
        let next_len = if cur_len == chunk_size {
            read_full(reader, &mut next)?
        } else {
            0
        };
        if next_len == 0 {
            let last = stream
                .encrypt_last(Payload { msg: &cur[..cur_len], aad })
                .map_err(|_| CryptoError::SealFailed)?;
            writer.write_all(&(last.len() as u32).to_be_bytes()).map_err(|_| CryptoError::SealFailed)?;
            writer.write_all(&last).map_err(|_| CryptoError::SealFailed)?;
            break;
        }
        let body = stream
            .encrypt_next(Payload { msg: &cur[..cur_len], aad })
            .map_err(|_| CryptoError::SealFailed)?;
        writer.write_all(&(body.len() as u32).to_be_bytes()).map_err(|_| CryptoError::SealFailed)?;
        writer.write_all(&body).map_err(|_| CryptoError::SealFailed)?;
        std::mem::swap(&mut cur, &mut next);
        cur_len = next_len;
    }
    Ok(())
}

/// Streaming authenticated decryption matching [`seal_reader_to_writer`].
pub fn open_reader_to_writer<R: std::io::Read, W: std::io::Write>(
    key: &SymmetricKey,
    aad: &[u8],
    reader: &mut R,
    writer: &mut W,
) -> Result<(), CryptoError> {
    use aead::stream::{DecryptorBE32, Nonce, StreamBE32};
    let mut header = [0_u8; 8 + 4 + STREAM_NONCE_SIZE];
    reader.read_exact(&mut header).map_err(|_| CryptoError::Malformed)?;
    if &header[..8] != STREAM_FILE_MAGIC {
        return Err(CryptoError::Malformed);
    }
    let chunk_size = u32::from_be_bytes(header[8..12].try_into().map_err(|_| CryptoError::Malformed)?) as usize;
    if chunk_size == 0 || chunk_size > 16 * 1024 * 1024 {
        return Err(CryptoError::Malformed);
    }
    let cipher = XChaCha20Poly1305::new_from_slice(key.as_bytes()).map_err(|_| CryptoError::InvalidKeyLength)?;
    let mut stream = DecryptorBE32::from_aead(
        cipher,
        Nonce::<XChaCha20Poly1305, StreamBE32<XChaCha20Poly1305>>::from_slice(&header[12..]),
    );
    let mut len_buf = [0_u8; 4];
    reader.read_exact(&mut len_buf).map_err(|_| CryptoError::Malformed)?;
    let mut frame_len = u32::from_be_bytes(len_buf) as usize;
    loop {
        if !(16..=chunk_size + 16).contains(&frame_len) {
            return Err(CryptoError::Malformed);
        }
        let mut frame = vec![0_u8; frame_len];
        reader.read_exact(&mut frame).map_err(|_| CryptoError::Malformed)?;
        let mut next_len_buf = [0_u8; 4];
        match read_exact_or_eof(reader, &mut next_len_buf)? {
            false => {
                let plain = Zeroizing::new(
                    stream
                        .decrypt_last(Payload { msg: &frame, aad })
                        .map_err(|_| CryptoError::OpenFailed)?,
                );
                writer.write_all(&plain).map_err(|_| CryptoError::OpenFailed)?;
                return Ok(());
            }
            true => {
                if frame_len != chunk_size + 16 {
                    return Err(CryptoError::Malformed);
                }
                let plain = Zeroizing::new(
                    stream
                        .decrypt_next(Payload { msg: &frame, aad })
                        .map_err(|_| CryptoError::OpenFailed)?,
                );
                writer.write_all(&plain).map_err(|_| CryptoError::OpenFailed)?;
                frame_len = u32::from_be_bytes(next_len_buf) as usize;
            }
        }
    }
}

fn read_full<R: std::io::Read>(reader: &mut R, buf: &mut [u8]) -> Result<usize, CryptoError> {
    let mut filled = 0;
    while filled < buf.len() {
        match reader.read(&mut buf[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(CryptoError::SealFailed),
        }
    }
    Ok(filled)
}

fn read_exact_or_eof<R: std::io::Read>(reader: &mut R, buf: &mut [u8]) -> Result<bool, CryptoError> {
    let mut filled = 0;
    while filled < buf.len() {
        match reader.read(&mut buf[filled..]) {
            Ok(0) if filled == 0 => return Ok(false),
            Ok(0) => return Err(CryptoError::Malformed),
            Ok(n) => filled += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(CryptoError::Malformed),
        }
    }
    Ok(true)
}

pub fn seal_stream(key: &SymmetricKey, plaintext: &[u8]) -> Result<Vec<u8>, CryptoError> {
    use aead::stream::{EncryptorBE32, Nonce, StreamBE32};
    let nonce = random_bytes(STREAM_NONCE_SIZE)?;
    let cipher = XChaCha20Poly1305::new_from_slice(key.as_bytes()).map_err(|_| CryptoError::InvalidKeyLength)?;
    let mut stream = EncryptorBE32::from_aead(cipher, Nonce::<XChaCha20Poly1305, StreamBE32<XChaCha20Poly1305>>::from_slice(&nonce));
    let mut out = Vec::new();
    out.extend_from_slice(STREAM_MAGIC);
    out.extend_from_slice(&nonce);
    let mut remaining = plaintext;
    while remaining.len() > STREAM_CHUNK_SIZE {
        let body = stream.encrypt_next(Payload { msg: &remaining[..STREAM_CHUNK_SIZE], aad: STREAM_DOMAIN }).map_err(|_| CryptoError::SealFailed)?;
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        out.extend_from_slice(&body);
        remaining = &remaining[STREAM_CHUNK_SIZE..];
    }
    let last = stream.encrypt_last(Payload { msg: remaining, aad: STREAM_DOMAIN }).map_err(|_| CryptoError::SealFailed)?;
    out.extend_from_slice(&(last.len() as u32).to_be_bytes());
    out.extend_from_slice(&last);
    Ok(out)
}

pub fn open_stream(key: &SymmetricKey, payload: &[u8]) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
    use aead::stream::{DecryptorBE32, Nonce, StreamBE32};
    let header_len = STREAM_MAGIC.len() + STREAM_NONCE_SIZE;
    if payload.len() < header_len + 4 + 16 || &payload[..STREAM_MAGIC.len()] != STREAM_MAGIC {
        return Err(CryptoError::Malformed);
    }
    let cipher = XChaCha20Poly1305::new_from_slice(key.as_bytes()).map_err(|_| CryptoError::InvalidKeyLength)?;
    let mut stream = DecryptorBE32::from_aead(cipher, Nonce::<XChaCha20Poly1305, StreamBE32<XChaCha20Poly1305>>::from_slice(&payload[STREAM_MAGIC.len()..header_len]));
    let mut plaintext = Zeroizing::new(Vec::new());
    let mut offset = header_len;
    while offset < payload.len() {
        if payload.len() - offset < 4 { return Err(CryptoError::Malformed); }
        let body_len = u32::from_be_bytes(payload[offset..offset+4].try_into().map_err(|_| CryptoError::Malformed)?) as usize;
        let start = offset + 4;
        let frame_end = start.checked_add(body_len).ok_or(CryptoError::Malformed)?;
        if !(16..=STREAM_CHUNK_SIZE + 16).contains(&body_len) || frame_end > payload.len() {
            return Err(CryptoError::Malformed);
        }
        let chunk = Payload { msg: &payload[start..frame_end], aad: STREAM_DOMAIN };
        if frame_end == payload.len() {
            let last = Zeroizing::new(stream.decrypt_last(chunk).map_err(|_| CryptoError::OpenFailed)?);
            plaintext.extend_from_slice(&last);
            return Ok(plaintext);
        }
        if body_len != STREAM_CHUNK_SIZE + 16 { return Err(CryptoError::Malformed); }
        let opened = Zeroizing::new(stream.decrypt_next(chunk).map_err(|_| CryptoError::OpenFailed)?);
        plaintext.extend_from_slice(&opened);
        offset = frame_end;
    }
    Err(CryptoError::Malformed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seal_open_roundtrip() {
        let key = SymmetricKey::random().unwrap();
        let sealed = seal_random(&key, b"hello memory", b"aad").unwrap();
        let opened = open_sealed(&key, &sealed, b"aad").unwrap();
        assert_eq!(&opened[..], b"hello memory");
    }

    #[test]
    fn wrong_key_fails() {
        let key = SymmetricKey::random().unwrap();
        let other = SymmetricKey::random().unwrap();
        let sealed = seal_random(&key, b"secret", b"aad").unwrap();
        assert!(matches!(
            open_sealed(&other, &sealed, b"aad"),
            Err(CryptoError::OpenFailed)
        ));
    }

    #[test]
    fn tampered_ciphertext_fails() {
        let key = SymmetricKey::random().unwrap();
        let mut sealed = seal_random(&key, b"secret", b"aad").unwrap();
        let last = sealed.len() - 1;
        sealed[last] ^= 0x01;
        assert!(open_sealed(&key, &sealed, b"aad").is_err());
    }

    #[test]
    fn tampered_aad_fails() {
        let key = SymmetricKey::random().unwrap();
        let sealed = seal_random(&key, b"secret", b"account-a").unwrap();
        assert!(open_sealed(&key, &sealed, b"account-b").is_err());
    }

    #[test]
    fn ciphertext_swapping_across_records_fails() {
        // Same key, different AAD: swapping ciphertexts between records must fail.
        let key = SymmetricKey::random().unwrap();
        let a = seal_random(&key, b"record-a", b"record_id=a").unwrap();
        let b = seal_random(&key, b"record-b", b"record_id=b").unwrap();
        assert!(open_sealed(&key, &a, b"record_id=b").is_err());
        assert!(open_sealed(&key, &b, b"record_id=a").is_err());
    }

    #[test]
    fn stream_roundtrip_multi_chunk() {
        let key = SymmetricKey::random().unwrap();
        let big = vec![0x5a_u8; STREAM_CHUNK_SIZE * 2 + 123];
        let sealed = seal_stream(&key, &big).unwrap();
        let opened = open_stream(&key, &sealed).unwrap();
        assert_eq!(opened.len(), big.len());
        assert_eq!(&opened[..], &big[..]);
    }

    #[test]
    fn stream_tamper_last_chunk_fails() {
        let key = SymmetricKey::random().unwrap();
        let mut sealed = seal_stream(&key, b"payload").unwrap();
        let last = sealed.len() - 1;
        sealed[last] ^= 0x02;
        assert!(open_stream(&key, &sealed).is_err());
    }

    #[test]
    fn stream_empty_and_exact_chunk_roundtrip() {
        let key = SymmetricKey::random().unwrap();
        for plaintext in [Vec::new(), vec![0x41; STREAM_CHUNK_SIZE]] {
            let sealed = seal_stream(&key, &plaintext).unwrap();
            assert_eq!(&open_stream(&key, &sealed).unwrap()[..], &plaintext[..]);
        }
    }

    #[test]
    fn stream_rejects_truncation_reordering_and_wrong_key() {
        let key = SymmetricKey::random().unwrap();
        let other = SymmetricKey::random().unwrap();
        let sealed = seal_stream(&key, &vec![0x42; STREAM_CHUNK_SIZE * 2 + 10]).unwrap();
        assert!(open_stream(&other, &sealed).is_err());
        assert!(open_stream(&key, &sealed[..sealed.len() - 1]).is_err());
        let header = STREAM_MAGIC.len() + STREAM_NONCE_SIZE;
        let frame = 4 + STREAM_CHUNK_SIZE + 16;
        let mut reordered = sealed.clone();
        let first = sealed[header..header + frame].to_vec();
        reordered.copy_within(header + frame..header + frame * 2, header);
        reordered[header + frame..header + frame * 2].copy_from_slice(&first);
        assert!(open_stream(&key, &reordered).is_err());
        assert!(open_stream(&key, &sealed[..header + frame]).is_err());
    }

    #[test]
    fn key_debug_never_leaks() {
        let key = SymmetricKey::random().unwrap();
        assert_eq!(format!("{key:?}"), "SymmetricKey(REDACTED)");
    }
}
