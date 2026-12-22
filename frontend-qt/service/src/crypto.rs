use aes_gcm::{
    Aes256Gcm, KeyInit,
    aead::{AeadInPlace, generic_array::GenericArray},
};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use rand_core::{OsRng, RngCore};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use x25519_dalek::{PublicKey, StaticSecret};

const PREFIX: &str = "mipo-memory:v1";

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Envelope {
    pub v: u8,
    pub kid: String,
    #[serde(default)]
    pub ts: Option<i64>,
    pub nonce: String,
    pub data: String,
}

pub fn new_key_pair() -> (StaticSecret, [u8; 32]) {
    let secret = StaticSecret::random_from_rng(OsRng);
    let public = PublicKey::from(&secret);
    (secret, public.to_bytes())
}

pub fn agree(secret: StaticSecret, client_public: [u8; 32], server_public: [u8; 32]) -> [u8; 32] {
    let shared = secret.diffie_hellman(&PublicKey::from(server_public));
    let mut hasher = Sha256::new();
    hasher.update(b"mipo-memory-device-key:v1");
    hasher.update(shared.as_bytes());
    hasher.update(client_public);
    hasher.update(server_public);
    hasher.finalize().into()
}

fn aad(direction: &str, kid: &str, stamp: &str, label: &str) -> Vec<u8> {
    format!("{PREFIX}|{direction}|{kid}|{stamp}|{label}").into_bytes()
}

pub fn seal_request(
    key: &[u8; 32],
    kid: &str,
    label: &str,
    plain: &[u8],
    timestamp: i64,
) -> Result<(Envelope, String), String> {
    let mut nonce_bytes = [0_u8; 12];
    OsRng.fill_bytes(&mut nonce_bytes);
    let nonce = GenericArray::from_slice(&nonce_bytes);
    let cipher = Aes256Gcm::new(GenericArray::from_slice(key));
    let mut data = plain.to_vec();
    let tag = cipher
        .encrypt_in_place_detached(
            nonce,
            &aad("req", kid, &timestamp.to_string(), label),
            &mut data,
        )
        .map_err(|_| "MEMORY_ENCRYPTION_INVALID".to_owned())?;
    data.extend_from_slice(&tag);
    let nonce_text = B64.encode(nonce_bytes);
    Ok((
        Envelope {
            v: 1,
            kid: kid.to_owned(),
            ts: Some(timestamp),
            nonce: nonce_text.clone(),
            data: B64.encode(data),
        },
        nonce_text,
    ))
}

pub fn open_response(
    key: &[u8; 32],
    kid: &str,
    label: &str,
    request_nonce: &str,
    envelope: &Envelope,
) -> Result<Vec<u8>, String> {
    let mut data = B64
        .decode(&envelope.data)
        .map_err(|_| "MEMORY_ENCRYPTION_INVALID".to_owned())?;
    if data.len() < 16 {
        return Err("MEMORY_ENCRYPTION_INVALID".to_owned());
    }
    let nonce_bytes = B64
        .decode(&envelope.nonce)
        .map_err(|_| "MEMORY_ENCRYPTION_INVALID".to_owned())?;
    if nonce_bytes.len() != 12 {
        return Err("MEMORY_ENCRYPTION_INVALID".to_owned());
    }
    let tag = data.split_off(data.len() - 16);
    let cipher = Aes256Gcm::new(GenericArray::from_slice(key));
    cipher
        .decrypt_in_place_detached(
            GenericArray::from_slice(&nonce_bytes),
            &aad("res", kid, request_nonce, label),
            &mut data,
            GenericArray::from_slice(&tag),
        )
        .map_err(|_| "MEMORY_ENCRYPTION_INVALID".to_owned())?;
    Ok(data)
}

#[cfg(test)]
fn seal_response(
    key: &[u8; 32],
    kid: &str,
    label: &str,
    request_nonce: &str,
    plain: &[u8],
) -> Envelope {
    let mut nonce_bytes = [0_u8; 12];
    OsRng.fill_bytes(&mut nonce_bytes);
    let nonce = GenericArray::from_slice(&nonce_bytes);
    let cipher = Aes256Gcm::new(GenericArray::from_slice(key));
    let mut data = plain.to_vec();
    let tag = cipher
        .encrypt_in_place_detached(nonce, &aad("res", kid, request_nonce, label), &mut data)
        .expect("test response encryption");
    data.extend_from_slice(&tag);
    Envelope {
        v: 1,
        kid: kid.to_owned(),
        ts: None,
        nonce: B64.encode(nonce_bytes),
        data: B64.encode(data),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_and_response_round_trip() {
        let key = [7_u8; 32];
        let (request, nonce) = seal_request(
            &key,
            "kid",
            "POST /v1/memory/call",
            br#"{"tool":"center.overview"}"#,
            1_700_000_000_000,
        )
        .unwrap();
        let response = seal_response(&key, "kid", "POST /v1/memory/call", &nonce, br#"{}"#);
        let opened = open_response(&key, "kid", "POST /v1/memory/call", &nonce, &response).unwrap();
        assert_eq!(opened, b"{}");
        assert_eq!(request.v, 1);
    }
}
