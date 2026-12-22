use super::local_fs::expand_tilde;
use super::ssh::{connect_ssh_handle, get_ssh_handle_for_session};
use super::state::{AppState, SftpEntry, now_millis};
use anyhow::{Context, Result, anyhow};
use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use russh_sftp::client::SftpSession;
use russh_sftp::protocol::{FileAttributes, OpenFlags};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::RwLock;

fn perm_string(mode: u32) -> String {
    let mut s = String::with_capacity(9);
    for shift in [6, 3, 0] {
        let bits = (mode >> shift) & 0o7;
        s.push(if bits & 4 != 0 { 'r' } else { '-' });
        s.push(if bits & 2 != 0 { 'w' } else { '-' });
        s.push(if bits & 1 != 0 { 'x' } else { '-' });
    }
    s
}

fn sftp_kind(attrs: &FileAttributes) -> &'static str {
    if attrs.is_symlink() {
        "symlink"
    } else if attrs.is_dir() {
        "directory"
    } else {
        "file"
    }
}

fn attr_to_stat(name: &str, attrs: &FileAttributes) -> Value {
    let kind = sftp_kind(attrs);
    let mtime_ms = attrs.mtime.map(|m| (m as i64) * 1000).unwrap_or(0);
    let perms = attrs.permissions.map(perm_string);
    json!({
        "name": name,
        "type": kind,
        "size": if kind == "directory" { 0 } else { attrs.size.unwrap_or(0) },
        "sizeKnown": attrs.size.is_some(),
        "lastModified": mtime_ms,
        "permissions": perms,
        "owner": attrs.user.clone().or_else(|| attrs.uid.map(|u| u.to_string())),
        "group": attrs.group.clone().or_else(|| attrs.gid.map(|g| g.to_string())),
    })
}

async fn open_sftp_on_handle(
    state: &AppState,
    handle: Arc<russh::client::Handle<super::ssh::SshClientHandler>>,
) -> Result<String> {
    let channel = handle
        .channel_open_session()
        .await
        .context("SFTP channel_open_session failed")?;
    channel
        .request_subsystem(true, "sftp")
        .await
        .context("SFTP request_subsystem failed")?;
    let sftp = SftpSession::new(channel.into_stream())
        .await
        .context("SFTP handshake failed")?;
    let sftp_id = format!("sftp-{}", uuid::Uuid::new_v4());
    state.sftp_sessions.write().await.insert(
        sftp_id.clone(),
        Arc::new(SftpEntry {
            sftp: Arc::new(sftp),
            _handle: Some(handle),
        }),
    );
    Ok(sftp_id)
}

pub async fn open_sftp(state: Arc<AppState>, opts: &Value) -> Result<String> {
    let (handle, _) = connect_ssh_handle(
        state.clone(),
        "sftp",
        opts,
        Arc::new(RwLock::new(HashMap::new())),
    )
    .await?;
    open_sftp_on_handle(&state, handle).await
}

pub async fn open_sftp_for_session(
    state: Arc<AppState>,
    session_id: &str,
    fallback_opts: Option<&Value>,
) -> Result<String> {
    if let Ok(handle) = get_ssh_handle_for_session(&state, session_id).await {
        return open_sftp_on_handle(&state, handle).await;
    }
    if let Some(opts) = fallback_opts
        && opts.is_object()
    {
        return open_sftp(state, opts).await;
    }
    Err(anyhow!("SSH session not found for SFTP: {session_id}"))
}

async fn get_sftp(state: &AppState, sftp_id: &str) -> Result<Arc<SftpEntry>> {
    state
        .sftp_sessions
        .read()
        .await
        .get(sftp_id)
        .cloned()
        .ok_or_else(|| anyhow!("SFTP session not found: {sftp_id}"))
}

pub async fn close_sftp(state: &AppState, sftp_id: &str) -> Value {
    if let Some(entry) = state.sftp_sessions.write().await.remove(sftp_id) {
        let _ = entry.sftp.close().await;
    }
    json!({ "success": true })
}

pub async fn realpath_sftp(state: &AppState, sftp_id: &str, path: &str) -> Result<String> {
    let entry = get_sftp(state, sftp_id).await?;
    let target = if path.trim().is_empty() || path == "~" {
        "."
    } else {
        path
    };
    entry
        .sftp
        .canonicalize(target)
        .await
        .with_context(|| format!("sftp realpath {target}"))
}

pub async fn get_sftp_home_dir(state: &AppState, sftp_id: &str) -> Value {
    match realpath_sftp(state, sftp_id, ".").await {
        Ok(dir) => json!({ "success": true, "homeDir": dir }),
        Err(e) => json!({ "success": false, "error": e.to_string() }),
    }
}

pub async fn list_sftp(state: &AppState, sftp_id: &str, path: &str) -> Result<Value> {
    let entry = get_sftp(state, sftp_id).await?;
    let target = if path.trim().is_empty() || path == "~" {
        "."
    } else {
        path
    };
    let rd = entry
        .sftp
        .read_dir(target)
        .await
        .with_context(|| format!("sftp read_dir {target}"))?;
    let mut out = Vec::new();
    for item in rd {
        let name = item.file_name();
        if name == "." || name == ".." {
            continue;
        }
        let attrs = item.metadata();
        let mut obj = attr_to_stat(&name, &attrs);
        if let Some(map) = obj.as_object_mut() {
            map.insert("hidden".into(), json!(name.starts_with('.')));
        }
        out.push(obj);
    }
    Ok(Value::Array(out))
}

pub async fn stat_sftp(state: &AppState, sftp_id: &str, path: &str, follow: bool) -> Result<Value> {
    let entry = get_sftp(state, sftp_id).await?;
    let res = if follow {
        entry.sftp.metadata(path).await
    } else {
        entry.sftp.symlink_metadata(path).await
    };
    match res {
        Ok(attrs) => {
            let name = Path::new(path)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| path.to_string());
            Ok(attr_to_stat(&name, &attrs))
        }
        Err(_) if !follow => Ok(Value::Null),
        Err(e) => Err(anyhow!("sftp stat {path}: {e}")),
    }
}

pub async fn read_sftp_text(state: &AppState, sftp_id: &str, path: &str) -> Result<String> {
    let entry = get_sftp(state, sftp_id).await?;
    let bytes = entry
        .sftp
        .read(path)
        .await
        .with_context(|| format!("sftp read {path}"))?;
    Ok(String::from_utf8_lossy(&bytes).to_string())
}

pub async fn read_sftp_b64(state: &AppState, sftp_id: &str, path: &str) -> Result<String> {
    let entry = get_sftp(state, sftp_id).await?;
    let bytes = entry
        .sftp
        .read(path)
        .await
        .with_context(|| format!("sftp read {path}"))?;
    Ok(B64.encode(bytes))
}

pub async fn write_sftp_text(
    state: &AppState,
    sftp_id: &str,
    path: &str,
    content: &str,
) -> Result<()> {
    let entry = get_sftp(state, sftp_id).await?;
    entry
        .sftp
        .write(path, content.as_bytes())
        .await
        .with_context(|| format!("sftp write {path}"))
}

pub async fn write_sftp_b64(
    state: &AppState,
    sftp_id: &str,
    path: &str,
    content_b64: &str,
) -> Result<()> {
    let entry = get_sftp(state, sftp_id).await?;
    let bytes = B64.decode(content_b64).context("decode base64")?;
    entry
        .sftp
        .write(path, &bytes)
        .await
        .with_context(|| format!("sftp write {path}"))
}

pub async fn mkdir_sftp(state: &AppState, sftp_id: &str, path: &str) -> Result<()> {
    let entry = get_sftp(state, sftp_id).await?;
    entry
        .sftp
        .create_dir(path)
        .await
        .with_context(|| format!("sftp mkdir {path}"))
}

pub async fn rename_sftp(
    state: &AppState,
    sftp_id: &str,
    old_path: &str,
    new_path: &str,
) -> Result<()> {
    let entry = get_sftp(state, sftp_id).await?;
    entry
        .sftp
        .rename(old_path, new_path)
        .await
        .with_context(|| format!("sftp rename {old_path} -> {new_path}"))
}

pub async fn chmod_sftp(state: &AppState, sftp_id: &str, path: &str, mode_str: &str) -> Result<()> {
    let entry = get_sftp(state, sftp_id).await?;
    let mode = u32::from_str_radix(mode_str.trim().trim_start_matches("0o"), 8)
        .context("invalid octal mode")?;
    let mut attrs = FileAttributes::empty();
    attrs.permissions = Some(mode);
    entry
        .sftp
        .set_metadata(path, attrs)
        .await
        .with_context(|| format!("sftp chmod {path}"))
}

pub async fn delete_sftp(state: &AppState, sftp_id: &str, path: &str) -> Result<()> {
    let entry = get_sftp(state, sftp_id).await?;
    let meta = entry
        .sftp
        .symlink_metadata(path)
        .await
        .with_context(|| format!("sftp lstat {path}"))?;
    if meta.is_dir() && !meta.is_symlink() {
        delete_sftp_dir_recursive(&entry.sftp, path).await
    } else {
        entry
            .sftp
            .remove_file(path)
            .await
            .with_context(|| format!("sftp remove_file {path}"))
    }
}

fn delete_sftp_dir_recursive<'a>(
    sftp: &'a SftpSession,
    path: &'a str,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send + 'a>> {
    Box::pin(async move {
        let rd = sftp.read_dir(path).await?;
        for item in rd {
            let name = item.file_name();
            if name == "." || name == ".." {
                continue;
            }
            let child = format!("{}/{}", path.trim_end_matches('/'), name);
            let m = item.metadata();
            if m.is_dir() && !m.is_symlink() {
                delete_sftp_dir_recursive(sftp, &child).await?;
            } else {
                sftp.remove_file(&child).await?;
            }
        }
        sftp.remove_dir(path).await?;
        Ok(())
    })
}

pub async fn start_stream_transfer(state: Arc<AppState>, opts: &Value) -> Result<Value> {
    let transfer_id = opts
        .get("transferId")
        .and_then(|v| v.as_str())
        .unwrap_or("tx")
        .to_string();
    let source_path = opts
        .get("sourcePath")
        .and_then(|v| v.as_str())
        .context("missing sourcePath")?
        .to_string();
    let target_path = opts
        .get("targetPath")
        .and_then(|v| v.as_str())
        .context("missing targetPath")?
        .to_string();
    let source_type = opts.get("sourceType").and_then(|v| v.as_str()).unwrap_or("local");
    let target_type = opts.get("targetType").and_then(|v| v.as_str()).unwrap_or("sftp");
    let src_sftp_id = opts.get("sourceSftpId").and_then(|v| v.as_str());
    let dst_sftp_id = opts.get("targetSftpId").and_then(|v| v.as_str());

    state.cancelled_transfers.write().await.remove(&transfer_id);

    let file_name = Path::new(&source_path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| source_path.clone());
    let direction = match (source_type, target_type) {
        ("local", "sftp") => "upload",
        ("sftp", "local") => "download",
        _ => "remote",
    };

    let emit_evt = |kind: &str, transferred: u64, total: u64, err: Option<String>| {
        state.emit(json!({
            "type": "sftp:transfer",
            "event": {
                "type": kind,
                "transferId": transfer_id,
                "direction": direction,
                "fileName": file_name,
                "sourcePath": source_path,
                "targetPath": target_path,
                "transferred": transferred,
                "totalBytes": total,
                "error": err,
                "startedAt": now_millis(),
            }
        }));
    };

    let mut total_bytes = opts.get("totalBytes").and_then(|v| v.as_u64()).unwrap_or(0);
    let mut transferred = 0u64;
    let mut last_emit = std::time::Instant::now();
    let mut buf = vec![0u8; 65_536];

    emit_evt("started", 0, total_bytes, None);

    let result: Result<u64> = async {
        match (source_type, target_type) {
            ("local", "sftp") => {
                let dst = get_sftp(&state, dst_sftp_id.context("missing targetSftpId")?).await?;
                let local_p = expand_tilde(&source_path);
                let mut src_f = tokio::fs::File::open(&local_p).await?;
                if total_bytes == 0
                    && let Ok(m) = src_f.metadata().await
                {
                    total_bytes = m.len();
                }
                let mut dst_f = dst
                    .sftp
                    .open_with_flags(
                        &target_path,
                        OpenFlags::CREATE | OpenFlags::TRUNCATE | OpenFlags::WRITE,
                    )
                    .await?;
                loop {
                    if state.cancelled_transfers.read().await.contains(&transfer_id) {
                        return Err(anyhow!("CANCELLED"));
                    }
                    let n = src_f.read(&mut buf).await?;
                    if n == 0 {
                        break;
                    }
                    dst_f.write_all(&buf[..n]).await?;
                    transferred += n as u64;
                    if last_emit.elapsed() >= std::time::Duration::from_millis(120) {
                        emit_evt("progress", transferred, total_bytes, None);
                        last_emit = std::time::Instant::now();
                    }
                }
                dst_f.flush().await?;
                dst_f.shutdown().await?;
                Ok(transferred)
            }
            ("sftp", "local") => {
                let src = get_sftp(&state, src_sftp_id.context("missing sourceSftpId")?).await?;
                let mut src_f = src
                    .sftp
                    .open_with_flags(&source_path, OpenFlags::READ)
                    .await?;
                if total_bytes == 0
                    && let Ok(m) = src_f.metadata().await
                {
                    total_bytes = m.size.unwrap_or(0);
                }
                let local_p = expand_tilde(&target_path);
                if let Some(parent) = local_p.parent() {
                    tokio::fs::create_dir_all(parent).await?;
                }
                let mut dst_f = tokio::fs::File::create(&local_p).await?;
                loop {
                    if state.cancelled_transfers.read().await.contains(&transfer_id) {
                        return Err(anyhow!("CANCELLED"));
                    }
                    let n = src_f.read(&mut buf).await?;
                    if n == 0 {
                        break;
                    }
                    dst_f.write_all(&buf[..n]).await?;
                    transferred += n as u64;
                    if last_emit.elapsed() >= std::time::Duration::from_millis(120) {
                        emit_evt("progress", transferred, total_bytes, None);
                        last_emit = std::time::Instant::now();
                    }
                }
                dst_f.flush().await?;
                Ok(transferred)
            }
            ("sftp", "sftp") => {
                let src = get_sftp(&state, src_sftp_id.context("missing sourceSftpId")?).await?;
                let dst = get_sftp(&state, dst_sftp_id.context("missing targetSftpId")?).await?;
                let mut src_f = src.sftp.open_with_flags(&source_path, OpenFlags::READ).await?;
                if total_bytes == 0
                    && let Ok(m) = src_f.metadata().await
                {
                    total_bytes = m.size.unwrap_or(0);
                }
                let mut dst_f = dst
                    .sftp
                    .open_with_flags(
                        &target_path,
                        OpenFlags::CREATE | OpenFlags::TRUNCATE | OpenFlags::WRITE,
                    )
                    .await?;
                loop {
                    if state.cancelled_transfers.read().await.contains(&transfer_id) {
                        return Err(anyhow!("CANCELLED"));
                    }
                    let n = src_f.read(&mut buf).await?;
                    if n == 0 {
                        break;
                    }
                    dst_f.write_all(&buf[..n]).await?;
                    transferred += n as u64;
                    if last_emit.elapsed() >= std::time::Duration::from_millis(120) {
                        emit_evt("progress", transferred, total_bytes, None);
                        last_emit = std::time::Instant::now();
                    }
                }
                dst_f.flush().await?;
                dst_f.shutdown().await?;
                Ok(transferred)
            }
            ("local", "local") => {
                let src_p = expand_tilde(&source_path);
                let dst_p = expand_tilde(&target_path);
                if let Some(parent) = dst_p.parent() {
                    tokio::fs::create_dir_all(parent).await?;
                }
                let copied = tokio::fs::copy(&src_p, &dst_p).await?;
                Ok(copied)
            }
            _ => Err(anyhow!("Unsupported transfer direction")),
        }
    }
    .await;

    match result {
        Ok(total) => {
            emit_evt("completed", total, total, None);
            Ok(json!({ "transferId": transfer_id, "totalBytes": total }))
        }
        Err(e) if e.to_string() == "CANCELLED" => {
            emit_evt("cancelled", transferred, total_bytes, None);
            Ok(json!({ "transferId": transfer_id, "cancelled": true }))
        }
        Err(e) => {
            let msg = e.to_string();
            emit_evt("failed", transferred, total_bytes, Some(msg.clone()));
            Ok(json!({ "transferId": transfer_id, "error": msg }))
        }
    }
}
