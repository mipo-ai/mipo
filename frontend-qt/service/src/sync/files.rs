//! Independent, resumable chunked file sync client for MSP v1.
//!
//! Large files are encrypted at rest under `K_FILE` (STREAM BE32) in
//! `<vault_dir>/files/<file_id>.mfile`, uploaded in 4 MiB–8 MiB SHA-256
//! verified chunks over TLS with Ed25519 request proofs, and isolated from
//! memory-event sync so large uploads never block memory sync.

use crate::sync::{
    EngineError, SyncContext, ensure_device_session, http_url, request_bytes,
    request_json, to_engine_error,
};
use crate::vault::SharedVault;
use crate::vault::files::{open_vault_file_to_writer, seal_file_to_vault, valid_file_id};
use crate::vault::keys::encode_hex;
use crate::vault::store::now_ms;
use crate::vault::store_ext::FileTransferRow;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::Path;

pub const DEFAULT_FILE_CHUNK_BYTES: usize = 4 * 1024 * 1024;
pub const VIA_BUNDLE_CHUNK_BYTES: usize = 1024 * 1024;

/// Encrypt a local file into the vault (K_FILE STREAM BE32) and upload it in
/// resumable SHA-256-verified chunks to `/v1/msync/files/*`.
/// If `stop_after_chunks` is `Some(n)`, pauses cleanly after `n` chunks to
/// support pause/resume workflows and tests.
#[allow(clippy::too_many_arguments)]
pub fn upload_file(
    vault: &SharedVault,
    ctx: &SyncContext,
    file_id: &str,
    file_name: &str,
    mime_type: &str,
    source_path: &Path,
    chunk_size_opt: Option<usize>,
    stop_after_chunks: Option<usize>,
) -> Result<Value, EngineError> {
    if !valid_file_id(file_id) {
        return Err(EngineError::new("FILE_ID_INVALID", "file_id must be [A-Za-z0-9_-]"));
    }
    let file_key = vault.file_key().map_err(to_engine_error)?;
    let key_version = vault
        .with_store_background(|store| Ok(store.key_version()))
        .map_err(to_engine_error)?;
    let sealed = seal_file_to_vault(
        &vault.files_dir(),
        &file_key,
        &ctx.account_id,
        file_id,
        key_version,
        source_path,
    )
    .map_err(to_engine_error)?;

    let (_, signing, eff_ctx) = ensure_device_session(vault, ctx)?;
    let ctx = &eff_ctx;

    let req_chunk_size = chunk_size_opt.unwrap_or(DEFAULT_FILE_CHUNK_BYTES) as i64;
    let init_body = json!({
        "file_id": file_id,
        "file_name": file_name,
        "mime_type": if mime_type.is_empty() { "application/octet-stream" } else { mime_type },
        "size_bytes": sealed.plaintext_bytes as i64,
        "sha256": sealed.plaintext_sha256,
        "chunk_size": req_chunk_size,
    });
    let init_resp = request_json(
        &ctx.http,
        reqwest::Method::POST,
        &http_url(&ctx.server, "/v1/msync/files/init"),
        &ctx.session_token,
        Some(&init_body),
        Some(&signing),
    )?;
    let session_id = init_resp["session_id"]
        .as_str()
        .ok_or_else(|| EngineError::new("SYNC_MALFORMED", "missing session_id"))?
        .to_owned();
    let chunk_size = init_resp["chunk_size"].as_i64().unwrap_or(req_chunk_size).max(1) as usize;
    let total_chunks = init_resp["total_chunks"].as_i64().unwrap_or(1).max(1);
    let mut uploaded: HashSet<i64> = init_resp["uploaded_chunks"]
        .as_array()
        .map(|arr| arr.iter().filter_map(Value::as_i64).collect())
        .unwrap_or_default();

    let mut row = FileTransferRow {
        file_id: file_id.to_owned(),
        account_id: ctx.account_id.clone(),
        session_id: Some(session_id.clone()),
        file_name: file_name.to_owned(),
        mime_type: if mime_type.is_empty() { "application/octet-stream".to_owned() } else { mime_type.to_owned() },
        size_bytes: sealed.plaintext_bytes as i64,
        sha256: sealed.plaintext_sha256.clone(),
        chunk_size: chunk_size as i64,
        total_chunks,
        uploaded_chunks: uploaded.iter().copied().collect(),
        state: "uploading".to_owned(),
        local_encrypted_path: sealed.encrypted_path.display().to_string(),
        version: 1,
        deleted: false,
        updated_at: now_ms(),
    };
    vault
        .with_store_background(|store| store.file_transfer_upsert(&row))
        .map_err(to_engine_error)?;

    // Decrypt vaulted file in memory for chunked TLS transfer (zero plaintext temp files).
    let mut plaintext = zeroize::Zeroizing::new(Vec::with_capacity(sealed.plaintext_bytes as usize));
    let opened_sha = open_vault_file_to_writer(
        &vault.files_dir(),
        &file_key,
        &ctx.account_id,
        file_id,
        key_version,
        &mut *plaintext,
    )
    .map_err(to_engine_error)?;
    if opened_sha != sealed.plaintext_sha256 {
        return Err(EngineError::new("FILE_HASH_MISMATCH", "vault file integrity mismatch"));
    }

    let mut sent_this_run = 0usize;
    for idx in 0..total_chunks {
        if uploaded.contains(&idx) {
            continue;
        }
        // Honor external pause requests between chunks.
        let paused = vault
            .with_store_background(|store| {
                Ok(store
                    .file_transfer_get(&ctx.account_id, file_id)?
                    .is_some_and(|r| r.state == "paused"))
            })
            .unwrap_or(false);
        if paused || stop_after_chunks.is_some_and(|limit| sent_this_run >= limit) {
            row.state = "paused".to_owned();
            row.uploaded_chunks = {
                let mut v: Vec<i64> = uploaded.iter().copied().collect();
                v.sort_unstable();
                v
            };
            row.updated_at = now_ms();
            vault
                .with_store_background(|store| store.file_transfer_upsert(&row))
                .map_err(to_engine_error)?;
            return Ok(json!({
                "paused": true,
                "completed": false,
                "file_id": file_id,
                "session_id": session_id,
                "uploaded_chunks": row.uploaded_chunks,
                "total_chunks": total_chunks,
            }));
        }

        let start = (idx as usize) * chunk_size;
        let end = (start + chunk_size).min(plaintext.len());
        let slice = if plaintext.is_empty() { &[][..] } else { &plaintext[start..end] };
        let chunk_sha = encode_hex(&Sha256::digest(slice));
        let url = http_url(&ctx.server, &format!("/v1/msync/files/{session_id}/chunks/{idx}"));
        let _ = request_bytes(
            &ctx.http,
            reqwest::Method::PUT,
            &url,
            &ctx.session_token,
            slice,
            &[("x-mipo-chunk-sha256", chunk_sha.as_str())],
            Some(&signing),
        )?;
        uploaded.insert(idx);
        sent_this_run += 1;
        row.uploaded_chunks = {
            let mut v: Vec<i64> = uploaded.iter().copied().collect();
            v.sort_unstable();
            v
        };
        row.updated_at = now_ms();
        vault
            .with_store_background(|store| store.file_transfer_upsert(&row))
            .map_err(to_engine_error)?;
    }

    let complete_url = http_url(&ctx.server, &format!("/v1/msync/files/{session_id}/complete"));
    let completed = request_json(
        &ctx.http,
        reqwest::Method::POST,
        &complete_url,
        &ctx.session_token,
        Some(&json!({})),
        Some(&signing),
    )?;
    row.state = "completed".to_owned();
    row.version = completed["version"].as_i64().unwrap_or(1);
    row.updated_at = now_ms();
    vault
        .with_store_background(|store| store.file_transfer_upsert(&row))
        .map_err(to_engine_error)?;
    Ok(completed)
}

/// Download a synced file over TLS, verify its SHA-256 digest, and store it
/// directly into the local encrypted file vault (`K_FILE` STREAM BE32).
pub fn download_file_to_vault(
    vault: &SharedVault,
    ctx: &SyncContext,
    file_id: &str,
) -> Result<Value, EngineError> {
    if !valid_file_id(file_id) {
        return Err(EngineError::new("FILE_ID_INVALID", "file_id must be [A-Za-z0-9_-]"));
    }
    let (_, signing, eff_ctx) = ensure_device_session(vault, ctx)?;
    let ctx = &eff_ctx;
    let url = http_url(&ctx.server, &format!("/v1/msync/files/{file_id}"));
    let (bytes, headers) = crate::sync::request_download_bytes(
        &ctx.http,
        &url,
        &ctx.session_token,
        &signing,
    )?;
    let expected_sha = headers
        .get("x-mipo-file-sha256")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    let actual_sha = encode_hex(&Sha256::digest(&bytes));
    if !expected_sha.is_empty() && expected_sha != actual_sha {
        return Err(EngineError::new("FILE_HASH_MISMATCH", "Downloaded file SHA-256 mismatch"));
    }
    let version = headers
        .get("x-mipo-file-version")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(1);
    let file_key = vault.file_key().map_err(to_engine_error)?;
    let key_version = vault
        .with_store_background(|store| Ok(store.key_version()))
        .map_err(to_engine_error)?;

    // Encrypt downloaded bytes directly from memory cursor into vault `.mfile` (zero plaintext temp files).
    let files_dir = vault.files_dir();
    std::fs::create_dir_all(&files_dir).map_err(|e| EngineError::new("IO_ERROR", e.to_string()))?;
    let dest = files_dir.join(format!("{file_id}.mfile"));
    let tmp = files_dir.join(format!(".{file_id}.{}.tmp", crate::store::new_uuid()));
    let aad = format!("mipo/vault/v1/file|account={}|file={file_id}|kv={key_version}", ctx.account_id);
    let seal_res = (|| -> Result<(), EngineError> {
        let mut cursor = std::io::Cursor::new(&bytes);
        let mut out = std::io::BufWriter::new(
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&tmp)
                .map_err(|e| EngineError::new("IO_ERROR", e.to_string()))?,
        );
        crate::vault::crypto::seal_reader_to_writer(&file_key, aad.as_bytes(), &mut cursor, &mut out)
            .map_err(|e| EngineError::new("CRYPTO_ERROR", e.to_string()))?;
        std::io::Write::flush(&mut out).map_err(|e| EngineError::new("IO_ERROR", e.to_string()))?;
        drop(out);
        std::fs::rename(&tmp, &dest).map_err(|e| EngineError::new("IO_ERROR", e.to_string()))?;
        Ok(())
    })();
    if seal_res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    seal_res?;
    Ok(json!({
        "file_id": file_id,
        "sha256": actual_sha,
        "size_bytes": bytes.len(),
        "version": version,
        "encrypted_path": dest.display().to_string(),
    }))
}

pub fn pause_upload(vault: &SharedVault, account_id: &str, file_id: &str) -> Result<bool, EngineError> {
    vault
        .with_store(|store| store.file_transfer_set_state(account_id, file_id, "paused"))
        .map_err(to_engine_error)
}

pub fn delete_remote_file(vault: &SharedVault, ctx: &SyncContext, file_id: &str) -> Result<Value, EngineError> {
    let (_, signing, eff_ctx) = ensure_device_session(vault, ctx)?;
    let ctx = &eff_ctx;
    request_json(
        &ctx.http,
        reqwest::Method::POST,
        &http_url(&ctx.server, &format!("/v1/msync/files/{file_id}/delete")),
        &ctx.session_token,
        Some(&json!({})),
        Some(&signing),
    )
}

pub fn restore_remote_file(vault: &SharedVault, ctx: &SyncContext, file_id: &str) -> Result<Value, EngineError> {
    let (_, signing, eff_ctx) = ensure_device_session(vault, ctx)?;
    let ctx = &eff_ctx;
    request_json(
        &ctx.http,
        reqwest::Method::POST,
        &http_url(&ctx.server, &format!("/v1/msync/files/{file_id}/restore")),
        &ctx.session_token,
        Some(&json!({})),
        Some(&signing),
    )
}

pub fn list_remote_files(vault: &SharedVault, ctx: &SyncContext, include_deleted: bool) -> Result<Value, EngineError> {
    let (_, signing, eff_ctx) = ensure_device_session(vault, ctx)?;
    let ctx = &eff_ctx;
    let path = if include_deleted { "/v1/msync/files?include_deleted=true" } else { "/v1/msync/files" };
    request_json(
        &ctx.http,
        reqwest::Method::GET,
        &http_url(&ctx.server, path),
        &ctx.session_token,
        None,
        Some(&signing),
    )
}

/// Upload an in-memory payload (e.g. compressed Via sync bundle) in SHA-256-verified
/// chunks directly to `/v1/msync/files/*` without writing plaintext temp files to disk.
pub fn upload_bytes(
    vault: &SharedVault,
    ctx: &SyncContext,
    file_id: &str,
    file_name: &str,
    mime_type: &str,
    bytes: &[u8],
) -> Result<Value, EngineError> {
    if !valid_file_id(file_id) {
        return Err(EngineError::new("FILE_ID_INVALID", "file_id must be [A-Za-z0-9_-]"));
    }
    let (_, signing, eff_ctx) = ensure_device_session(vault, ctx)?;
    let ctx = &eff_ctx;

    let sha256 = encode_hex(&Sha256::digest(bytes));
    let req_chunk_size = VIA_BUNDLE_CHUNK_BYTES as i64;
    let init_body = json!({
        "file_id": file_id,
        "file_name": file_name,
        "mime_type": if mime_type.is_empty() { "application/octet-stream" } else { mime_type },
        "size_bytes": bytes.len() as i64,
        "sha256": sha256,
        "chunk_size": req_chunk_size,
    });
    let init_resp = request_json(
        &ctx.http,
        reqwest::Method::POST,
        &http_url(&ctx.server, "/v1/msync/files/init"),
        &ctx.session_token,
        Some(&init_body),
        Some(&signing),
    )?;
    let session_id = init_resp["session_id"]
        .as_str()
        .ok_or_else(|| EngineError::new("SYNC_MALFORMED", "missing session_id"))?
        .to_owned();
    let chunk_size = init_resp["chunk_size"].as_i64().unwrap_or(req_chunk_size).max(1) as usize;
    let total_chunks = init_resp["total_chunks"].as_i64().unwrap_or(1).max(1);
    let uploaded: HashSet<i64> = init_resp["uploaded_chunks"]
        .as_array()
        .map(|arr| arr.iter().filter_map(Value::as_i64).collect())
        .unwrap_or_default();

    for idx in 0..total_chunks {
        if uploaded.contains(&idx) {
            continue;
        }
        let start = (idx as usize) * chunk_size;
        let end = (start + chunk_size).min(bytes.len());
        let slice = if bytes.is_empty() { &[][..] } else { &bytes[start..end] };
        let chunk_sha = encode_hex(&Sha256::digest(slice));
        let url = http_url(&ctx.server, &format!("/v1/msync/files/{session_id}/chunks/{idx}"));
        let _ = request_bytes(
            &ctx.http,
            reqwest::Method::PUT,
            &url,
            &ctx.session_token,
            slice,
            &[("x-mipo-chunk-sha256", chunk_sha.as_str())],
            Some(&signing),
        )?;
    }

    let complete_url = http_url(&ctx.server, &format!("/v1/msync/files/{session_id}/complete"));
    request_json(
        &ctx.http,
        reqwest::Method::POST,
        &complete_url,
        &ctx.session_token,
        Some(&json!({})),
        Some(&signing),
    )
}

/// Download a synced file directly into memory and verify its SHA-256 header.
/// Returns `(bytes, sha256, version)`.
pub fn download_bytes(
    vault: &SharedVault,
    ctx: &SyncContext,
    file_id: &str,
) -> Result<(Vec<u8>, String, i64), EngineError> {
    if !valid_file_id(file_id) {
        return Err(EngineError::new("FILE_ID_INVALID", "file_id must be [A-Za-z0-9_-]"));
    }
    let (_, signing, eff_ctx) = ensure_device_session(vault, ctx)?;
    let ctx = &eff_ctx;
    let url = http_url(&ctx.server, &format!("/v1/msync/files/{file_id}"));
    let (bytes, headers) = crate::sync::request_download_bytes(
        &ctx.http,
        &url,
        &ctx.session_token,
        &signing,
    )?;
    let expected_sha = headers
        .get("x-mipo-file-sha256")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    let actual_sha = encode_hex(&Sha256::digest(&bytes));
    if !expected_sha.is_empty() && expected_sha != actual_sha {
        return Err(EngineError::new("FILE_HASH_MISMATCH", "Downloaded file SHA-256 mismatch"));
    }
    let version = headers
        .get("x-mipo-file-version")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(1);
    Ok((bytes, actual_sha, version))
}
