use super::local_fs;
use super::local_pty;
use super::portforward;
use super::sftp;
use super::ssh;
use super::state::{AppState, SessionCommand, SessionKind};
use super::telnet;
use anyhow::{Context, Result, anyhow};
use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;

fn req_str<'a>(params: &'a Value, key: &str) -> Result<&'a str> {
    params
        .get(key)
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("missing string param '{key}'"))
}

pub async fn dispatch(state: Arc<AppState>, method: &str, params: &Value) -> Result<Value> {
    match method {
        // --- App & Platform ---
        "getAppInfo" => {
            let platform = if cfg!(target_os = "macos") {
                "darwin"
            } else if cfg!(target_os = "windows") {
                "win32"
            } else {
                "linux"
            };
            Ok(json!({
                "name": "MIPO Terminal",
                "version": env!("CARGO_PKG_VERSION"),
                "platform": platform,
                "arch": std::env::consts::ARCH,
                "isPackaged": true,
            }))
        }
        "openExternal" => {
            let url = req_str(params, "url")?;
            local_fs::open_with_system(url)?;
            Ok(json!({ "success": true }))
        }

        // --- Credentials ---
        "credentialsAvailable" => Ok(json!(true)),
        "credentialsEncrypt" => {
            let pt = req_str(params, "plaintext")?;
            Ok(json!(state.crypto.encrypt(pt)?))
        }
        "credentialsDecrypt" => {
            let val = req_str(params, "value")?;
            Ok(json!(state.crypto.decrypt(val)?))
        }

        // --- Local Shell / PTY ---
        "getDefaultShell" => Ok(json!(local_pty::get_default_shell())),
        "discoverShells" => Ok(Value::Array(local_pty::discover_shells())),
        "startLocalSession" => Ok(json!(local_pty::start_local_session(state, params).await?)),

        // --- SSH / Telnet ---
        "startSSHSession" => Ok(json!(ssh::start_ssh_session(state, params).await?)),
        "startTelnetSession" => Ok(json!(telnet::start_telnet_session(state, params).await?)),
        "testConnection" => Ok(json!(ssh::test_connection(state, params).await?)),
        "cancelTestConnection" => Ok(json!({ "success": true })),
        "execCommand" => ssh::exec_command(state, params).await,
        "closeSession" => {
            let sid = req_str(params, "sessionId")?;
            if let Some(entry) = state.sessions.write().await.remove(sid) {
                let _ = entry.cmd_tx.send(SessionCommand::Close);
            }
            Ok(json!({ "success": true }))
        }
        "setSessionEncoding" => {
            let enc = params.get("encoding").and_then(|v| v.as_str()).unwrap_or("utf-8");
            Ok(json!({ "ok": true, "encoding": enc }))
        }
        "getSessionPwd" => {
            let sid = req_str(params, "sessionId")?;
            let kind = {
                let map = state.sessions.read().await;
                match map.get(sid).map(|e| &e.kind) {
                    Some(SessionKind::Local { cwd }) => Some(Err(cwd.clone())),
                    Some(SessionKind::Ssh { handle, .. }) => Some(Ok(handle.clone())),
                    _ => None,
                }
            };
            match kind {
                Some(Err(cwd)) => Ok(json!({ "success": true, "cwd": cwd.unwrap_or_else(local_fs::home_dir) })),
                Some(Ok(handle)) => {
                    match ssh::exec_on_handle(&handle, "pwd", Duration::from_secs(5)).await {
                        Ok((out, _, _)) => Ok(json!({ "success": true, "cwd": out.trim() })),
                        Err(e) => Ok(json!({ "success": false, "error": e.to_string() })),
                    }
                }
                None => Ok(json!({ "success": false, "error": "session not found" })),
            }
        }
        "getSessionRemoteInfo" => {
            let sid = req_str(params, "sessionId")?;
            let map = state.sessions.read().await;
            if let Some(e) = map.get(sid)
                && let SessionKind::Ssh { remote_ssh_version, .. } = &e.kind
            {
                return Ok(json!({
                    "success": true,
                    "remoteSshVersion": remote_ssh_version,
                    "singleChannelSsh": false,
                }));
            }
            Ok(json!({ "success": false, "error": "not an SSH session" }))
        }
        "getSessionDistroInfo" => {
            let sid = req_str(params, "sessionId")?;
            let Ok(handle) = ssh::get_ssh_handle_for_session(&state, sid).await else {
                return Ok(json!({ "success": false, "error": "SSH session not found" }));
            };
            match ssh::exec_on_handle(
                &handle,
                "cat /etc/os-release 2>/dev/null || uname -a",
                Duration::from_secs(6),
            )
            .await
            {
                Ok((stdout, stderr, _)) => Ok(json!({ "success": true, "stdout": stdout, "stderr": stderr })),
                Err(e) => Ok(json!({ "success": false, "error": e.to_string() })),
            }
        }
        "getServerStats" => {
            let sid = req_str(params, "sessionId")?;
            Ok(ssh::get_server_stats(&state, sid).await)
        }
        "readRemoteHistory" => {
            let sid = req_str(params, "sessionId")?;
            let limit = params.get("limit").and_then(|v| v.as_u64()).unwrap_or(300).min(2000);
            let Ok(handle) = ssh::get_ssh_handle_for_session(&state, sid).await else {
                return Ok(json!({ "success": false, "error": "SSH session not found" }));
            };
            let cmd = format!(
                "tail -n {limit} ~/.bash_history 2>/dev/null || tail -n {limit} ~/.zsh_history 2>/dev/null"
            );
            match ssh::exec_on_handle(&handle, &cmd, Duration::from_secs(6)).await {
                Ok((stdout, _, _)) => Ok(json!({ "success": true, "bash": stdout })),
                Err(e) => Ok(json!({ "success": false, "error": e.to_string() })),
            }
        }

        // --- Auth prompt responses ---
        "respondHostKeyVerification" | "respondKeyboardInteractive" | "respondPassphrase" => {
            let req_id = req_str(params, "requestId")?;
            let ok = state.resolve_prompt(req_id, params.clone()).await;
            Ok(json!({ "success": ok }))
        }

        // --- SSH Keys / Known Hosts / Config ---
        "getDefaultKeys" => Ok(Value::Array(ssh::get_default_keys())),
        "generateKeyPair" => Ok(ssh::generate_key_pair(params)),
        "readKnownHosts" => Ok(Value::Array(ssh::read_known_hosts())),
        "checkSshAgent" => {
            let running = std::env::var("SSH_AUTH_SOCK").is_ok_and(|s| !s.is_empty());
            Ok(json!({ "running": running, "startupType": null, "error": null }))
        }
        "readSshConfig" => Ok(json!(local_fs::read_ssh_config_text())),

        // --- System Manager ---
        "probeSystemCapabilities" => {
            let sid = req_str(params, "sessionId")?;
            Ok(ssh::probe_system_capabilities(&state, sid).await)
        }
        "listSystemProcesses" => {
            let sid = req_str(params, "sessionId")?;
            Ok(ssh::list_system_processes(&state, sid).await)
        }
        "signalSystemProcess" => {
            let sid = req_str(params, "sessionId")?;
            let pid = params.get("pid").and_then(|v| v.as_u64()).context("missing pid")?;
            let sig = params.get("signal").and_then(|v| v.as_str()).unwrap_or("TERM");
            let sig_clean: String = sig.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
            let handle = ssh::get_ssh_handle_for_session(&state, sid).await?;
            let (_, stderr, code) = ssh::exec_on_handle(
                &handle,
                &format!("kill -{sig_clean} {pid}"),
                Duration::from_secs(6),
            )
            .await?;
            Ok(json!({ "success": code == Some(0), "code": code, "error": if stderr.is_empty() { Value::Null } else { json!(stderr) } }))
        }
        "listListeningPorts" => {
            let sid = req_str(params, "sessionId")?;
            Ok(ssh::list_listening_ports(&state, sid).await)
        }
        "listSystemServices" => {
            let sid = req_str(params, "sessionId")?;
            Ok(ssh::list_system_services(&state, sid).await)
        }
        "systemServiceAction" => {
            let sid = req_str(params, "sessionId")?;
            let unit = req_str(params, "unitName")?;
            let action = req_str(params, "action")?;
            if !matches!(action, "start" | "stop" | "restart" | "reload" | "enable" | "disable") {
                return Err(anyhow!("invalid service action: {action}"));
            }
            let unit_clean: String = unit
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '@'))
                .collect();
            let handle = ssh::get_ssh_handle_for_session(&state, sid).await?;
            let (_, stderr, code) = ssh::exec_on_handle(
                &handle,
                &format!("systemctl {action} {unit_clean}"),
                Duration::from_secs(15),
            )
            .await?;
            Ok(json!({ "success": code == Some(0), "error": if stderr.is_empty() { Value::Null } else { json!(stderr) } }))
        }
        "listDockerContainers" => {
            let sid = req_str(params, "sessionId")?;
            let rt = params.get("runtime").and_then(|v| v.as_str()).unwrap_or("docker");
            Ok(ssh::list_docker_containers(&state, sid, rt).await)
        }
        "listDockerImages" => Ok(json!({ "success": true, "images": [] })),
        "getDockerStats" => Ok(json!({ "success": true, "stats": [] })),
        "dockerInspect" => Ok(json!({ "success": false, "error": "not implemented" })),
        "dockerAction" => {
            let sid = req_str(params, "sessionId")?;
            let cid = req_str(params, "containerId")?;
            let action = req_str(params, "action")?;
            if !matches!(action, "start" | "stop" | "restart" | "pause" | "unpause" | "rm") {
                return Err(anyhow!("invalid docker action"));
            }
            let cid_clean: String = cid
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
                .collect();
            let rt = if params.get("runtime").and_then(|v| v.as_str()) == Some("podman") {
                "podman"
            } else {
                "docker"
            };
            let handle = ssh::get_ssh_handle_for_session(&state, sid).await?;
            let (_, stderr, code) = ssh::exec_on_handle(
                &handle,
                &format!("{rt} {action} {cid_clean}"),
                Duration::from_secs(15),
            )
            .await?;
            Ok(json!({ "success": code == Some(0), "error": if stderr.is_empty() { Value::Null } else { json!(stderr) } }))
        }
        "listTmuxSessions" => {
            let sid = req_str(params, "sessionId")?;
            Ok(ssh::list_tmux_sessions(&state, sid).await)
        }
        "createTmuxSession" => {
            let sid = req_str(params, "sessionId")?;
            let name = req_str(params, "name")?;
            let safe: String = name
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
                .collect();
            let handle = ssh::get_ssh_handle_for_session(&state, sid).await?;
            let (_, stderr, code) = ssh::exec_on_handle(
                &handle,
                &format!("tmux new-session -d -s '{safe}'"),
                Duration::from_secs(8),
            )
            .await?;
            Ok(json!({ "success": code == Some(0), "name": safe, "error": if stderr.is_empty() { Value::Null } else { json!(stderr) } }))
        }
        "tmuxAction" => Ok(json!({ "success": false, "error": "unsupported tmux action" })),

        // --- SFTP ---
        "openSftp" => Ok(json!(sftp::open_sftp(state, params).await?)),
        "openSftpForSession" => {
            let sid = req_str(params, "sessionId")?;
            let opts = params.get("options");
            Ok(json!(sftp::open_sftp_for_session(state, sid, opts).await?))
        }
        "closeSftp" => Ok(sftp::close_sftp(&state, req_str(params, "sftpId")?).await),
        "listSftp" => {
            sftp::list_sftp(&state, req_str(params, "sftpId")?, req_str(params, "path")?).await
        }
        "realpathSftp" => Ok(json!(
            sftp::realpath_sftp(&state, req_str(params, "sftpId")?, req_str(params, "path")?).await?
        )),
        "getSftpHomeDir" => Ok(sftp::get_sftp_home_dir(&state, req_str(params, "sftpId")?).await),
        "statSftp" => {
            sftp::stat_sftp(&state, req_str(params, "sftpId")?, req_str(params, "path")?, true)
                .await
        }
        "lstatSftp" => {
            sftp::stat_sftp(&state, req_str(params, "sftpId")?, req_str(params, "path")?, false)
                .await
        }
        "readSftp" => Ok(json!(
            sftp::read_sftp_text(&state, req_str(params, "sftpId")?, req_str(params, "path")?).await?
        )),
        "readSftpBinary" => Ok(json!(
            sftp::read_sftp_b64(&state, req_str(params, "sftpId")?, req_str(params, "path")?).await?
        )),
        "writeSftp" => {
            sftp::write_sftp_text(
                &state,
                req_str(params, "sftpId")?,
                req_str(params, "path")?,
                req_str(params, "content")?,
            )
            .await?;
            Ok(Value::Null)
        }
        "writeSftpBinary" => {
            sftp::write_sftp_b64(
                &state,
                req_str(params, "sftpId")?,
                req_str(params, "path")?,
                req_str(params, "contentBase64")?,
            )
            .await?;
            Ok(Value::Null)
        }
        "mkdirSftp" => {
            sftp::mkdir_sftp(&state, req_str(params, "sftpId")?, req_str(params, "path")?).await?;
            Ok(Value::Null)
        }
        "deleteSftp" => {
            sftp::delete_sftp(&state, req_str(params, "sftpId")?, req_str(params, "path")?).await?;
            Ok(Value::Null)
        }
        "renameSftp" => {
            sftp::rename_sftp(
                &state,
                req_str(params, "sftpId")?,
                req_str(params, "oldPath")?,
                req_str(params, "newPath")?,
            )
            .await?;
            Ok(Value::Null)
        }
        "chmodSftp" => {
            sftp::chmod_sftp(
                &state,
                req_str(params, "sftpId")?,
                req_str(params, "path")?,
                req_str(params, "mode")?,
            )
            .await?;
            Ok(Value::Null)
        }
        "startStreamTransfer" => sftp::start_stream_transfer(state, params).await,
        "cancelTransfer" => {
            let tid = req_str(params, "transferId")?;
            state.cancelled_transfers.write().await.insert(tid.to_string());
            Ok(Value::Null)
        }

        // --- Local Filesystem ---
        "getHomeDir" => Ok(json!(local_fs::home_dir())),
        "listDrives" => Ok(json!(local_fs::list_drives())),
        "getSystemInfo" => Ok(local_fs::get_system_info()),
        "listLocalDir" => local_fs::list_local_dir(params.get("path").and_then(|v| v.as_str()).unwrap_or("")),
        "listLocalTree" => {
            let p = req_str(params, "path")?;
            let max_dirs = params
                .pointer("/limits/maxDirectories")
                .and_then(|v| v.as_u64())
                .unwrap_or(500) as usize;
            let max_entries = params
                .pointer("/limits/maxEntries")
                .and_then(|v| v.as_u64())
                .unwrap_or(10_000) as usize;
            local_fs::list_local_tree(p, max_dirs, max_entries)
        }
        "statLocal" => local_fs::stat_local(req_str(params, "path")?, true),
        "lstatLocal" => local_fs::stat_local(req_str(params, "path")?, false),
        "realpathLocal" => Ok(json!(local_fs::realpath_local(req_str(params, "path")?)?)),
        "readLocalFile" => {
            let p = req_str(params, "path")?;
            let max_b = params.get("maxBytes").and_then(|v| v.as_u64()).map(|n| n as usize);
            Ok(json!(local_fs::read_local_file_b64(p, max_b)?))
        }
        "writeLocalFile" => {
            local_fs::write_local_file_b64(req_str(params, "path")?, req_str(params, "contentBase64")?)?;
            Ok(Value::Null)
        }
        "mkdirLocal" => {
            local_fs::mkdir_local(req_str(params, "path")?)?;
            Ok(Value::Null)
        }
        "deleteLocalFile" => {
            local_fs::delete_local_file(req_str(params, "path")?)?;
            Ok(Value::Null)
        }
        "renameLocalFile" => {
            local_fs::rename_local_file(req_str(params, "oldPath")?, req_str(params, "newPath")?)?;
            Ok(Value::Null)
        }
        "validatePath" => Ok(local_fs::validate_path(req_str(params, "path")?)),
        "openWithSystemDefault" => {
            local_fs::open_with_system(req_str(params, "path")?)?;
            Ok(json!({ "success": true }))
        }
        "getTempDirInfo" => Ok(local_fs::temp_dir_info(&state)),
        "getTempDirPath" => Ok(json!(state.temp_dir.to_string_lossy())),
        "clearTempDir" => Ok(local_fs::clear_temp_dir(&state)),
        "openTempDir" => {
            local_fs::open_with_system(&state.temp_dir.to_string_lossy())?;
            Ok(json!({ "success": true }))
        }
        "stageUploadFile" => {
            let tid = req_str(params, "transferId")?;
            let fname = params.get("fileName").and_then(|v| v.as_str()).unwrap_or("upload.bin");
            let safe_name: String = fname
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' })
                .collect();
            let b64 = req_str(params, "contentBase64")?;
            let bytes = B64.decode(b64).context("decode staged upload")?;
            let dest = state.temp_dir.join(format!("stage-{tid}-{safe_name}"));
            std::fs::write(&dest, bytes)?;
            state.staged_uploads.write().await.insert(tid.to_string(), dest.clone());
            Ok(json!(dest.to_string_lossy()))
        }
        "cancelStagedUploadFile" => {
            let tid = req_str(params, "transferId")?;
            if let Some(p) = state.staged_uploads.write().await.remove(tid) {
                let _ = std::fs::remove_file(p);
            }
            Ok(json!({ "success": true }))
        }

        // --- Port Forwarding ---
        "startPortForward" => portforward::start_port_forward(state, params).await,
        "stopPortForward" => Ok(portforward::stop_port_forward(&state, req_str(params, "tunnelId")?).await),
        "stopPortForwardByRuleId" => {
            Ok(portforward::stop_port_forward_by_rule_id(&state, req_str(params, "ruleId")?).await)
        }
        "stopAllPortForwards" => Ok(portforward::stop_all_port_forwards(&state).await),
        "getPortForwardStatus" => {
            Ok(portforward::get_port_forward_status(&state, req_str(params, "tunnelId")?).await)
        }
        "listPortForwards" => Ok(portforward::list_port_forwards(&state).await),
        "getPortForwardSnapshot" => Ok(portforward::get_port_forward_snapshot(&state).await),

        other => Err(anyhow!("Unknown RPC method: {other}")),
    }
}
