//! MIPO Terminal (`mipo.netcatty`) MAPS v4 native sidecar.
//! Full SSH (`russh`), SFTP (`russh-sftp`), local PTY (`portable-pty`), Telnet,
//! Port Forwarding, and encrypted host/key vault over JSON-RPC 2.0 stdio.

#![allow(dead_code)]

mod crypto;
mod local_fs;
mod local_pty;
mod portforward;
mod rpc;
mod sftp;
mod ssh;
mod state;
mod telnet;
mod vault;

use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use mipo_sidecar_rpc::{RpcContext, RpcErr, SidecarHandler, serve_stdio};
use serde_json::{Value, json};
use state::{AppState, SessionCommand};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tokio::runtime::Runtime;
use vault::{NetcattyVault, new_id, resolve_data_dir};

struct NetcattySidecar {
    rt: Runtime,
    app_state: Arc<AppState>,
    vault: Arc<Mutex<NetcattyVault>>,
    event_pump_started: Mutex<bool>,
}

impl NetcattySidecar {
    fn new(data_dir: PathBuf) -> Self {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .thread_name("mipo-netcatty")
            .build()
            .expect("tokio runtime");
        let app_state = Arc::new(
            AppState::new(String::new(), PathBuf::new(), data_dir.clone())
                .expect("init netcatty state"),
        );
        let mut v = NetcattyVault::new(data_dir);
        v.available_shells = local_pty::discover_shells();
        v.default_shell = local_pty::get_default_shell();
        Self {
            rt,
            app_state,
            vault: Arc::new(Mutex::new(v)),
            event_pump_started: Mutex::new(false),
        }
    }

    fn ensure_event_pump(&self, ctx: &RpcContext) {
        let mut started = self.event_pump_started.lock().unwrap();
        if *started {
            return;
        }
        *started = true;
        drop(started);

        let mut rx = self.app_state.ws_tx.subscribe();
        let vault_arc = self.vault.clone();
        let app_state_arc = self.app_state.clone();
        let ctx_c = ctx.clone();

        self.rt.spawn(async move {
            loop {
                match rx.recv().await {
                    Ok(ev) => {
                        let ev_type = ev["type"].as_str().unwrap_or("");
                        match ev_type {
                            "session:data" => {
                                let sid = ev["sessionId"].as_str().unwrap_or("").to_owned();
                                let data = ev["data"].as_str().unwrap_or("").to_owned();
                                if sid.is_empty() || data.is_empty() {
                                    continue;
                                }
                                {
                                    let mut v = vault_arc.lock().unwrap();
                                    v.append_session_output(&sid, data.as_bytes());
                                }
                                ctx_c.notify(
                                    "sessionData",
                                    json!({ "sessionId": sid, "data": data }),
                                );
                            }
                            "session:exit" => {
                                let sid = ev["sessionId"].as_str().unwrap_or("").to_owned();
                                let reason = ev["reason"].as_str().unwrap_or("").to_owned();
                                let err = ev["error"].as_str().unwrap_or("").to_owned();
                                let notice = format!(
                                    "\r\n\x1b[90m[会话已结束: {}{}]\x1b[0m\r\n",
                                    if reason.is_empty() { "closed" } else { &reason },
                                    if err.is_empty() {
                                        String::new()
                                    } else {
                                        format!(" — {err}")
                                    }
                                );
                                let sessions = {
                                    let mut v = vault_arc.lock().unwrap();
                                    v.update_session_status(&sid, "closed", &err);
                                    v.append_session_output(&sid, notice.as_bytes());
                                    v.active_sessions.clone()
                                };
                                ctx_c.notify(
                                    "sessionData",
                                    json!({ "sessionId": sid, "data": notice }),
                                );
                                ctx_c.notify(
                                    "sessionsChanged",
                                    json!({ "activeSessions": sessions }),
                                );
                                ctx_c.notify(
                                    "sessionClosed",
                                    json!({ "sessionId": sid, "reason": reason, "error": err }),
                                );
                            }
                            "hostkey:verify" => {
                                let req_id = ev["requestId"].as_str().unwrap_or("").to_owned();
                                if !req_id.is_empty() {
                                    vault_arc
                                        .lock()
                                        .unwrap()
                                        .pending_host_key_prompts
                                        .insert(req_id, ev.clone());
                                }
                                ctx_c.notify("hostKeyPrompt", ev);
                            }
                            "passphrase:request" => {
                                ctx_c.notify("passphrasePrompt", ev);
                            }
                            "kbi:prompt" => {
                                ctx_c.notify("keyboardInteractivePrompt", ev);
                            }
                            "sftp:transfer" => {
                                let item = ev.get("event").cloned().unwrap_or_else(|| json!({}));
                                let tid = item["transferId"].as_str().unwrap_or("").to_owned();
                                if tid.is_empty() {
                                    continue;
                                }
                                let transfers = {
                                    let mut v = vault_arc.lock().unwrap();
                                    if let Some(pos) = v
                                        .transfers
                                        .iter()
                                        .position(|x| x["transferId"].as_str() == Some(&tid))
                                    {
                                        v.transfers[pos] = item;
                                    } else {
                                        v.transfers.insert(0, item);
                                        if v.transfers.len() > 30 {
                                            v.transfers.truncate(30);
                                        }
                                    }
                                    v.transfers.clone()
                                };
                                ctx_c.notify(
                                    "transfersChanged",
                                    json!({ "transfers": transfers }),
                                );
                            }
                            "portforward:status" | "portforward:snapshot" => {
                                let list = portforward::list_port_forwards(&app_state_arc).await;
                                if let Some(arr) = list.as_array() {
                                    let snap = {
                                        let mut v = vault_arc.lock().unwrap();
                                        v.live_pf_states.clear();
                                        for item in arr {
                                            if let Some(rid) = item["ruleId"].as_str()
                                                && !rid.is_empty()
                                            {
                                                v.live_pf_states
                                                    .insert(rid.to_owned(), item.clone());
                                            }
                                        }
                                        v.vault_snapshot()
                                    };
                                    ctx_c.notify("vaultChanged", snap);
                                }
                            }
                            _ => {}
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
        });
    }

    fn emit_vault(&self, ctx: &RpcContext) {
        let snap = self.vault.lock().unwrap().vault_snapshot();
        ctx.notify("vaultChanged", snap);
    }

    fn emit_sessions(&self, ctx: &RpcContext) {
        let sessions = self.vault.lock().unwrap().active_sessions.clone();
        ctx.notify("sessionsChanged", json!({ "activeSessions": sessions }));
    }

    fn open_local_terminal(
        &self,
        ctx: &RpcContext,
        shell: &str,
        cwd: &str,
        cols: i64,
        rows: i64,
    ) -> Value {
        let sid = new_id("local");
        let chosen_shell = {
            let trimmed = shell.trim();
            if trimmed.is_empty() {
                self.vault.lock().unwrap().default_shell.clone()
            } else {
                trimmed.to_owned()
            }
        };
        let title = if chosen_shell.is_empty() {
            "本机终端".to_owned()
        } else {
            Path::new(&chosen_shell)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("本机终端")
                .to_owned()
        };
        let info = json!({
            "sessionId": sid,
            "label": title,
            "hostname": "localhost",
            "protocol": "local",
            "status": "connecting",
        });
        {
            let mut v = self.vault.lock().unwrap();
            v.active_sessions.push(info.clone());
        }
        self.emit_sessions(ctx);
        ctx.notify("sessionOpened", json!({ "sessionId": sid, "info": info }));

        let mut p = serde_json::Map::new();
        p.insert("sessionId".to_owned(), json!(sid));
        p.insert("cols".to_owned(), json!(cols.max(40)));
        p.insert("rows".to_owned(), json!(rows.max(12)));
        if !chosen_shell.is_empty() {
            p.insert("shell".to_owned(), json!(chosen_shell));
        }
        if !cwd.trim().is_empty() {
            p.insert("cwd".to_owned(), json!(cwd.trim()));
        }

        let app_state = self.app_state.clone();
        let vault_arc = self.vault.clone();
        let ctx_c = ctx.clone();
        let sid_c = sid.clone();
        self.rt.spawn(async move {
            let res = local_pty::start_local_session(app_state, &Value::Object(p)).await;
            let (status, err) = match res {
                Ok(_) => ("connected", String::new()),
                Err(e) => ("error", e.to_string()),
            };
            let sessions = {
                let mut v = vault_arc.lock().unwrap();
                v.update_session_status(&sid_c, status, &err);
                v.active_sessions.clone()
            };
            ctx_c.notify("sessionsChanged", json!({ "activeSessions": sessions }));
            if !err.is_empty() {
                ctx_c.notify(
                    "toastMessage",
                    json!({ "text": format!("启动本机终端失败：{err}"), "isError": true }),
                );
            }
        });
        json!({ "ok": true, "sessionId": sid })
    }

    fn connect_host(&self, ctx: &RpcContext, host_id: &str, cols: i64, rows: i64) -> Value {
        let host_opt = self.vault.lock().unwrap().find_host_raw(host_id);
        let Some(host) = host_opt else {
            ctx.notify(
                "toastMessage",
                json!({ "text": "找不到指定的主机配置", "isError": true }),
            );
            return json!({ "ok": false, "error": "host not found" });
        };
        let proto = host["protocol"]
            .as_str()
            .unwrap_or("ssh")
            .to_ascii_lowercase();
        if proto == "local" {
            return self.open_local_terminal(
                ctx,
                host["shell"].as_str().unwrap_or(""),
                host["cwd"].as_str().unwrap_or(""),
                cols,
                rows,
            );
        }

        let sid = new_id("sess");
        let label = host["label"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| host["hostname"].as_str().unwrap_or(""));
        let port = host["port"]
            .as_i64()
            .unwrap_or(if proto == "telnet" { 23 } else { 22 });
        let info = json!({
            "sessionId": sid,
            "hostId": host_id,
            "label": label,
            "hostname": host["hostname"].as_str().unwrap_or(""),
            "port": port,
            "username": host["username"].as_str().unwrap_or(""),
            "protocol": if proto.is_empty() { "ssh" } else { &proto },
            "status": "connecting",
        });
        let ssh_params = {
            let mut v = self.vault.lock().unwrap();
            v.active_sessions.push(info.clone());
            v.resolve_host_ssh_params(&self.app_state.crypto, &host)
        };
        self.emit_sessions(ctx);
        ctx.notify("sessionOpened", json!({ "sessionId": sid, "info": info }));

        let app_state = self.app_state.clone();
        let vault_arc = self.vault.clone();
        let ctx_c = ctx.clone();
        let sid_c = sid.clone();
        let hostname = host["hostname"].as_str().unwrap_or("").to_owned();

        self.rt.spawn(async move {
            let res = if proto == "telnet" {
                let p = json!({
                    "sessionId": sid_c,
                    "hostname": hostname,
                    "port": port,
                    "cols": cols.max(40),
                    "rows": rows.max(12),
                });
                telnet::start_telnet_session(app_state.clone(), &p)
                    .await
                    .map(|_| ())
            } else {
                let mut p = ssh_params;
                p.insert("sessionId".to_owned(), json!(sid_c));
                p.insert("cols".to_owned(), json!(cols.max(40)));
                p.insert("rows".to_owned(), json!(rows.max(12)));
                ssh::start_ssh_session(app_state.clone(), &Value::Object(p))
                    .await
                    .map(|_| ())
            };
            match res {
                Ok(()) => {
                    let sessions = {
                        let mut v = vault_arc.lock().unwrap();
                        v.update_session_status(&sid_c, "connected", "");
                        v.active_sessions.clone()
                    };
                    ctx_c.notify("sessionsChanged", json!({ "activeSessions": sessions }));
                    if proto != "telnet" {
                        let stats = ssh::get_server_stats(&app_state, &sid_c).await;
                        ctx_c.notify(
                            "serverStatsReceived",
                            json!({ "sessionId": sid_c, "stats": stats }),
                        );
                    }
                }
                Err(e) => {
                    let err = e.to_string();
                    let label_p = if proto == "telnet" { "Telnet" } else { "SSH" };
                    let msg = format!("\r\n\x1b[31m[{label_p} 连接失败] {err}\x1b[0m\r\n");
                    let sessions = {
                        let mut v = vault_arc.lock().unwrap();
                        v.update_session_status(&sid_c, "error", &err);
                        v.append_session_output(&sid_c, msg.as_bytes());
                        v.active_sessions.clone()
                    };
                    ctx_c.notify("sessionData", json!({ "sessionId": sid_c, "data": msg }));
                    ctx_c.notify("sessionsChanged", json!({ "activeSessions": sessions }));
                    ctx_c.notify(
                        "toastMessage",
                        json!({ "text": format!("{label_p} 连接失败：{err}"), "isError": true }),
                    );
                }
            }
        });
        json!({ "ok": true, "sessionId": sid })
    }

    fn quick_connect(
        &self,
        ctx: &RpcContext,
        spec: &str,
        password: &str,
        protocol: &str,
        cols: i64,
        rows: i64,
    ) -> Value {
        let mut s = spec.trim().to_owned();
        if s.is_empty() {
            return self.open_local_terminal(ctx, "", "", cols, rows);
        }
        let mut proto = protocol.trim().to_ascii_lowercase();
        if let Some(rest) = s.strip_prefix("ssh://") {
            proto = "ssh".to_owned();
            s = rest.to_owned();
        } else if let Some(rest) = s.strip_prefix("telnet://") {
            proto = "telnet".to_owned();
            s = rest.to_owned();
        }
        if proto.is_empty() {
            proto = "ssh".to_owned();
        }
        let mut user = "root".to_owned();
        if let Some(at) = s.find('@')
            && at > 0
        {
            user = s[..at].to_owned();
            s = s[at + 1..].to_owned();
        }
        let mut host = s.clone();
        let mut port: i64 = if proto == "telnet" { 23 } else { 22 };
        if !s.contains(']')
            && let Some(colon) = s.rfind(':')
            && colon > 0
            && let Ok(p) = s[colon + 1..].parse::<i64>()
            && (1..=65535).contains(&p)
        {
            host = s[..colon].to_owned();
            port = p;
        }

        let sid = new_id("sess");
        let info = json!({
            "sessionId": sid,
            "label": format!("{user}@{host}"),
            "hostname": host,
            "port": port,
            "username": user,
            "protocol": proto,
            "status": "connecting",
        });
        let known_hosts = {
            let mut v = self.vault.lock().unwrap();
            v.active_sessions.push(info.clone());
            v.known_hosts.clone()
        };
        self.emit_sessions(ctx);
        ctx.notify("sessionOpened", json!({ "sessionId": sid, "info": info }));

        let mut p = serde_json::Map::new();
        p.insert("sessionId".to_owned(), json!(sid));
        p.insert("hostname".to_owned(), json!(host));
        p.insert("port".to_owned(), json!(port));
        p.insert("username".to_owned(), json!(user));
        p.insert("cols".to_owned(), json!(cols.max(40)));
        p.insert("rows".to_owned(), json!(rows.max(12)));
        p.insert("knownHosts".to_owned(), Value::Array(known_hosts));
        if !password.is_empty() {
            p.insert("password".to_owned(), json!(password));
        }

        let app_state = self.app_state.clone();
        let vault_arc = self.vault.clone();
        let ctx_c = ctx.clone();
        let sid_c = sid.clone();
        self.rt.spawn(async move {
            let res = if proto == "telnet" {
                telnet::start_telnet_session(app_state.clone(), &Value::Object(p))
                    .await
                    .map(|_| ())
            } else {
                ssh::start_ssh_session(app_state.clone(), &Value::Object(p))
                    .await
                    .map(|_| ())
            };
            match res {
                Ok(()) => {
                    let sessions = {
                        let mut v = vault_arc.lock().unwrap();
                        v.update_session_status(&sid_c, "connected", "");
                        v.active_sessions.clone()
                    };
                    ctx_c.notify("sessionsChanged", json!({ "activeSessions": sessions }));
                    if proto == "ssh" {
                        let stats = ssh::get_server_stats(&app_state, &sid_c).await;
                        ctx_c.notify(
                            "serverStatsReceived",
                            json!({ "sessionId": sid_c, "stats": stats }),
                        );
                    }
                }
                Err(e) => {
                    let err = e.to_string();
                    let msg = format!("\r\n\x1b[31m[连接失败] {err}\x1b[0m\r\n");
                    let sessions = {
                        let mut v = vault_arc.lock().unwrap();
                        v.update_session_status(&sid_c, "error", &err);
                        v.append_session_output(&sid_c, msg.as_bytes());
                        v.active_sessions.clone()
                    };
                    ctx_c.notify("sessionData", json!({ "sessionId": sid_c, "data": msg }));
                    ctx_c.notify("sessionsChanged", json!({ "activeSessions": sessions }));
                    ctx_c.notify(
                        "toastMessage",
                        json!({ "text": format!("连接失败：{err}"), "isError": true }),
                    );
                }
            }
        });
        json!({ "ok": true, "sessionId": sid })
    }

    fn refresh_port_forwards(&self, ctx: &RpcContext) {
        let app_state = self.app_state.clone();
        let vault_arc = self.vault.clone();
        let ctx_c = ctx.clone();
        self.rt.spawn(async move {
            let list = portforward::list_port_forwards(&app_state).await;
            if let Some(arr) = list.as_array() {
                let snap = {
                    let mut v = vault_arc.lock().unwrap();
                    v.live_pf_states.clear();
                    for item in arr {
                        if let Some(rid) = item["ruleId"].as_str()
                            && !rid.is_empty()
                        {
                            v.live_pf_states.insert(rid.to_owned(), item.clone());
                        }
                    }
                    v.vault_snapshot()
                };
                ctx_c.notify("vaultChanged", snap);
            }
        });
    }
}

impl SidecarHandler for NetcattySidecar {
    fn handle(&self, ctx: &RpcContext, method: &str, params: Value) -> Result<Value, RpcErr> {
        self.ensure_event_pump(ctx);

        match method {
            "getState" => Ok(self.vault.lock().unwrap().full_state_snapshot()),
            "reloadVault" => {
                let snap = {
                    let mut v = self.vault.lock().unwrap();
                    v.load_from_disk();
                    v.vault_snapshot()
                };
                ctx.notify("vaultChanged", snap.clone());
                Ok(snap)
            }
            "saveHost" => {
                let saved = {
                    let mut v = self.vault.lock().unwrap();
                    v.save_host(&self.app_state.crypto, params.get("host").unwrap_or(&params))
                };
                self.emit_vault(ctx);
                Ok(saved)
            }
            "deleteHost" => {
                let ok = self
                    .vault
                    .lock()
                    .unwrap()
                    .delete_host(params["hostId"].as_str().unwrap_or(""));
                if ok {
                    self.emit_vault(ctx);
                }
                Ok(json!({ "ok": ok }))
            }
            "importSshConfig" => {
                let text = local_fs::read_ssh_config_text();
                let (added, msg) = self.vault.lock().unwrap().import_ssh_config_text(&text);
                if added > 0 {
                    self.emit_vault(ctx);
                }
                ctx.notify(
                    "sshConfigImported",
                    json!({ "importedCount": added, "message": msg }),
                );
                ctx.notify("toastMessage", json!({ "text": msg, "isError": false }));
                Ok(json!({ "ok": true, "importedCount": added, "message": msg }))
            }
            "saveKey" => {
                let saved = {
                    let mut v = self.vault.lock().unwrap();
                    v.save_key(&self.app_state.crypto, params.get("key").unwrap_or(&params))
                };
                self.emit_vault(ctx);
                Ok(saved)
            }
            "deleteKey" => {
                let ok = self
                    .vault
                    .lock()
                    .unwrap()
                    .delete_key(params["keyId"].as_str().unwrap_or(""));
                if ok {
                    self.emit_vault(ctx);
                }
                Ok(json!({ "ok": ok }))
            }
            "generateKeyPair" => {
                let label = params["label"].as_str().unwrap_or("").trim().to_owned();
                let key_type = {
                    let kt = params["keyType"]
                        .as_str()
                        .or_else(|| params["type"].as_str())
                        .unwrap_or("ed25519")
                        .trim()
                        .to_ascii_lowercase();
                    if kt.is_empty() { "ed25519".to_owned() } else { kt }
                };
                let comment = {
                    let c = params["comment"].as_str().unwrap_or("").trim();
                    if c.is_empty() { "mipo-netcatty" } else { c }
                };
                let res = ssh::generate_key_pair(&json!({ "type": key_type, "comment": comment }));
                if res["privateKey"].as_str().unwrap_or("").is_empty() {
                    let err = res["error"]
                        .as_str()
                        .unwrap_or("生成密钥失败")
                        .to_owned();
                    ctx.notify("toastMessage", json!({ "text": err, "isError": true }));
                    return Ok(json!({ "ok": false, "error": err }));
                }
                let final_label = if label.is_empty() {
                    format!("新建 {} 密钥", key_type.to_ascii_uppercase())
                } else {
                    label
                };
                let item = json!({
                    "id": new_id("key"),
                    "label": final_label,
                    "type": key_type,
                    "publicKey": res["publicKey"].as_str().unwrap_or(""),
                    "privateKey": res["privateKey"].as_str().unwrap_or(""),
                    "fingerprint": res["fingerprint"].as_str().unwrap_or(""),
                });
                {
                    let mut v = self.vault.lock().unwrap();
                    v.save_key(&self.app_state.crypto, &item);
                }
                self.emit_vault(ctx);
                ctx.notify("keyGenerated", item.clone());
                ctx.notify(
                    "toastMessage",
                    json!({ "text": format!("已生成并加密保存密钥：{final_label}"), "isError": false }),
                );
                Ok(json!({ "ok": true, "key": item }))
            }
            "saveSnippet" => {
                let saved = self
                    .vault
                    .lock()
                    .unwrap()
                    .save_snippet(params.get("snippet").unwrap_or(&params));
                self.emit_vault(ctx);
                Ok(saved)
            }
            "deleteSnippet" => {
                let ok = self
                    .vault
                    .lock()
                    .unwrap()
                    .delete_snippet(params["snippetId"].as_str().unwrap_or(""));
                if ok {
                    self.emit_vault(ctx);
                }
                Ok(json!({ "ok": ok }))
            }
            "savePortForward" => {
                let saved = self
                    .vault
                    .lock()
                    .unwrap()
                    .save_port_forward(params.get("rule").unwrap_or(&params));
                self.emit_vault(ctx);
                Ok(saved)
            }
            "deletePortForward" => {
                let rid = params["ruleId"].as_str().unwrap_or("").to_owned();
                let st_c = self.app_state.clone();
                let rid_c = rid.clone();
                self.rt.spawn(async move {
                    let _ = portforward::stop_port_forward_by_rule_id(&st_c, &rid_c).await;
                });
                let ok = {
                    let mut v = self.vault.lock().unwrap();
                    v.live_pf_states.remove(&rid);
                    v.delete_port_forward(&rid)
                };
                if ok {
                    self.emit_vault(ctx);
                }
                Ok(json!({ "ok": ok }))
            }
            "connectHost" => Ok(self.connect_host(
                ctx,
                params["hostId"].as_str().unwrap_or(""),
                params["cols"].as_i64().unwrap_or(100),
                params["rows"].as_i64().unwrap_or(30),
            )),
            "quickConnect" => Ok(self.quick_connect(
                ctx,
                params["spec"].as_str().unwrap_or(""),
                params["password"].as_str().unwrap_or(""),
                params["protocol"].as_str().unwrap_or("ssh"),
                params["cols"].as_i64().unwrap_or(100),
                params["rows"].as_i64().unwrap_or(30),
            )),
            "openLocalTerminal" => Ok(self.open_local_terminal(
                ctx,
                params["shell"].as_str().unwrap_or(""),
                params["cwd"].as_str().unwrap_or(""),
                params["cols"].as_i64().unwrap_or(100),
                params["rows"].as_i64().unwrap_or(30),
            )),
            "closeSession" => {
                let sid = params["sessionId"].as_str().unwrap_or("").to_owned();
                if !sid.is_empty() {
                    let app_state = self.app_state.clone();
                    let sid_c = sid.clone();
                    self.rt.spawn(async move {
                        if let Some(entry) = app_state.sessions.write().await.remove(&sid_c) {
                            let _ = entry.cmd_tx.send(SessionCommand::Close);
                        }
                    });
                    {
                        let mut v = self.vault.lock().unwrap();
                        v.active_sessions
                            .retain(|s| s["sessionId"].as_str() != Some(&sid));
                        v.session_buffers.remove(&sid);
                    }
                    self.emit_sessions(ctx);
                }
                Ok(json!({ "ok": true }))
            }
            "sendSessionInput" => {
                let sid = params["sessionId"].as_str().unwrap_or("").to_owned();
                let bytes = if let Some(b64) = params["dataBase64"].as_str() {
                    B64.decode(b64).unwrap_or_default()
                } else if let Some(text) = params["text"]
                    .as_str()
                    .or_else(|| params["data"].as_str())
                {
                    text.as_bytes().to_vec()
                } else {
                    Vec::new()
                };
                if !sid.is_empty() && !bytes.is_empty() {
                    let app_state = self.app_state.clone();
                    self.rt.spawn(async move {
                        let tx = app_state
                            .sessions
                            .read()
                            .await
                            .get(&sid)
                            .map(|e| e.cmd_tx.clone());
                        if let Some(tx) = tx {
                            let _ = tx.send(SessionCommand::Write(bytes));
                        }
                    });
                }
                Ok(json!({ "ok": true }))
            }
            "resizeSession" => {
                let sid = params["sessionId"].as_str().unwrap_or("").to_owned();
                let cols = params["cols"].as_u64().unwrap_or(80).clamp(10, 500) as u16;
                let rows = params["rows"].as_u64().unwrap_or(24).clamp(4, 200) as u16;
                if !sid.is_empty() {
                    let app_state = self.app_state.clone();
                    self.rt.spawn(async move {
                        let tx = app_state
                            .sessions
                            .read()
                            .await
                            .get(&sid)
                            .map(|e| e.cmd_tx.clone());
                        if let Some(tx) = tx {
                            let _ = tx.send(SessionCommand::Resize { cols, rows });
                        }
                    });
                }
                Ok(json!({ "ok": true }))
            }
            "interruptSession" => {
                let sid = params["sessionId"].as_str().unwrap_or("").to_owned();
                if !sid.is_empty() {
                    let app_state = self.app_state.clone();
                    self.rt.spawn(async move {
                        let tx = app_state
                            .sessions
                            .read()
                            .await
                            .get(&sid)
                            .map(|e| e.cmd_tx.clone());
                        if let Some(tx) = tx {
                            let _ = tx.send(SessionCommand::Interrupt);
                        }
                    });
                }
                Ok(json!({ "ok": true }))
            }
            "getSessionBuffer" => {
                let sid = params["sessionId"].as_str().unwrap_or("");
                let b64 = self
                    .vault
                    .lock()
                    .unwrap()
                    .session_buffers
                    .get(sid)
                    .map(|b| B64.encode(b))
                    .unwrap_or_default();
                Ok(json!({ "ok": true, "dataBase64": b64 }))
            }
            "testHostConnection" => {
                let host = params.get("host").cloned().unwrap_or_else(|| json!({}));
                let req_tag = params["requestTag"].as_str().unwrap_or("").to_owned();
                let mut ssh_params = self
                    .vault
                    .lock()
                    .unwrap()
                    .resolve_host_ssh_params(&self.app_state.crypto, &host);
                ssh_params.insert("sessionId".to_owned(), json!(new_id("test")));
                let app_state = self.app_state.clone();
                let ctx_c = ctx.clone();
                let timer = Instant::now();
                self.rt.spawn(async move {
                    let res = ssh::test_connection(app_state, &Value::Object(ssh_params)).await;
                    let ms = timer.elapsed().as_millis() as i64;
                    let (ok, msg) = match res {
                        Ok(_) => (true, format!("连接测试通过 ({ms} ms)")),
                        Err(e) => (false, e.to_string()),
                    };
                    ctx_c.notify(
                        "connectionTested",
                        json!({ "requestTag": req_tag, "ok": ok, "message": msg, "latencyMs": ms }),
                    );
                });
                Ok(json!({ "ok": true }))
            }
            "execHostCommand" => {
                let sid = params["sessionId"].as_str().unwrap_or("").to_owned();
                let command = params["command"].as_str().unwrap_or("").to_owned();
                let app_state = self.app_state.clone();
                let ctx_c = ctx.clone();
                self.rt.spawn(async move {
                    let p = json!({ "sessionId": sid, "command": command, "timeout": 15000 });
                    match ssh::exec_command(app_state, &p).await {
                        Ok(val) => ctx_c.notify(
                            "commandExecuted",
                            json!({
                                "sessionId": sid,
                                "ok": true,
                                "stdoutText": val["stdout"].as_str().unwrap_or(""),
                                "stderrText": val["stderr"].as_str().unwrap_or(""),
                            }),
                        ),
                        Err(e) => ctx_c.notify(
                            "commandExecuted",
                            json!({
                                "sessionId": sid,
                                "ok": false,
                                "stdoutText": "",
                                "stderrText": e.to_string(),
                            }),
                        ),
                    }
                });
                Ok(json!({ "ok": true }))
            }
            "fetchServerStats" => {
                let sid = params["sessionId"].as_str().unwrap_or("").to_owned();
                if !sid.is_empty() {
                    let app_state = self.app_state.clone();
                    let ctx_c = ctx.clone();
                    self.rt.spawn(async move {
                        let stats = ssh::get_server_stats(&app_state, &sid).await;
                        ctx_c.notify(
                            "serverStatsReceived",
                            json!({ "sessionId": sid, "stats": stats }),
                        );
                    });
                }
                Ok(json!({ "ok": true }))
            }
            "respondHostKey" => {
                let req_id = params["requestId"].as_str().unwrap_or("").to_owned();
                let action = params["action"].as_str().unwrap_or("reject").to_owned();
                {
                    let mut v = self.vault.lock().unwrap();
                    if action == "accept"
                        && let Some(prompt) = v.pending_host_key_prompts.get(&req_id).cloned()
                    {
                        v.record_known_host(&prompt);
                    }
                    v.pending_host_key_prompts.remove(&req_id);
                }
                let app_state = self.app_state.clone();
                let payload = json!({
                    "requestId": req_id,
                    "action": action,
                    "accepted": action != "reject",
                });
                self.rt.spawn(async move {
                    let _ = app_state.resolve_prompt(&req_id, payload).await;
                });
                Ok(json!({ "ok": true }))
            }
            "respondPassphrase" => {
                let req_id = params["requestId"].as_str().unwrap_or("").to_owned();
                let app_state = self.app_state.clone();
                let payload = json!({
                    "requestId": req_id,
                    "passphrase": params["passphrase"].as_str().unwrap_or(""),
                    "cancelled": params["cancelled"].as_bool().unwrap_or(false),
                });
                self.rt.spawn(async move {
                    let _ = app_state.resolve_prompt(&req_id, payload).await;
                });
                Ok(json!({ "ok": true }))
            }
            "respondKeyboardInteractive" => {
                let req_id = params["requestId"].as_str().unwrap_or("").to_owned();
                let app_state = self.app_state.clone();
                let payload = json!({
                    "requestId": req_id,
                    "responses": params["responses"],
                    "cancelled": params["cancelled"].as_bool().unwrap_or(false),
                });
                self.rt.spawn(async move {
                    let _ = app_state.resolve_prompt(&req_id, payload).await;
                });
                Ok(json!({ "ok": true }))
            }
            "openSftpForSession" => {
                let sid = params["sessionId"].as_str().unwrap_or("").to_owned();
                let label = self
                    .vault
                    .lock()
                    .unwrap()
                    .active_sessions
                    .iter()
                    .find(|s| s["sessionId"].as_str() == Some(&sid))
                    .and_then(|s| s["label"].as_str())
                    .unwrap_or(&sid)
                    .to_owned();
                let app_state = self.app_state.clone();
                let ctx_c = ctx.clone();
                self.rt.spawn(async move {
                    match sftp::open_sftp_for_session(app_state.clone(), &sid, None).await {
                        Ok(sftp_id) => {
                            let hres = sftp::get_sftp_home_dir(&app_state, &sftp_id).await;
                            let home = hres["homeDir"]
                                .as_str()
                                .or_else(|| hres.as_str())
                                .filter(|s| !s.is_empty())
                                .unwrap_or("/")
                                .to_owned();
                            ctx_c.notify(
                                "sftpOpened",
                                json!({ "sftpId": sftp_id, "homeDir": home, "label": label, "error": "" }),
                            );
                            match sftp::list_sftp(&app_state, &sftp_id, &home).await {
                                Ok(entries) => ctx_c.notify(
                                    "sftpDirListed",
                                    json!({ "sftpId": sftp_id, "path": home, "entries": entries, "error": "" }),
                                ),
                                Err(e) => ctx_c.notify(
                                    "sftpDirListed",
                                    json!({ "sftpId": sftp_id, "path": home, "entries": [], "error": e.to_string() }),
                                ),
                            }
                        }
                        Err(e) => ctx_c.notify(
                            "sftpOpened",
                            json!({ "sftpId": "", "homeDir": "", "label": label, "error": e.to_string() }),
                        ),
                    }
                });
                Ok(json!({ "ok": true }))
            }
            "openSftpForHost" => {
                let host_id = params["hostId"].as_str().unwrap_or("");
                let host_opt = self.vault.lock().unwrap().find_host_raw(host_id);
                let Some(host) = host_opt else {
                    ctx.notify(
                        "sftpOpened",
                        json!({ "sftpId": "", "homeDir": "", "label": "", "error": "找不到主机配置" }),
                    );
                    return Ok(json!({ "ok": false }));
                };
                let label = host["label"].as_str().unwrap_or("").to_owned();
                let ssh_params = self
                    .vault
                    .lock()
                    .unwrap()
                    .resolve_host_ssh_params(&self.app_state.crypto, &host);
                let app_state = self.app_state.clone();
                let ctx_c = ctx.clone();
                self.rt.spawn(async move {
                    match sftp::open_sftp(app_state.clone(), &Value::Object(ssh_params)).await {
                        Ok(sftp_id) => {
                            let hres = sftp::get_sftp_home_dir(&app_state, &sftp_id).await;
                            let home = hres["homeDir"]
                                .as_str()
                                .or_else(|| hres.as_str())
                                .filter(|s| !s.is_empty())
                                .unwrap_or("/")
                                .to_owned();
                            ctx_c.notify(
                                "sftpOpened",
                                json!({ "sftpId": sftp_id, "homeDir": home, "label": label, "error": "" }),
                            );
                            match sftp::list_sftp(&app_state, &sftp_id, &home).await {
                                Ok(entries) => ctx_c.notify(
                                    "sftpDirListed",
                                    json!({ "sftpId": sftp_id, "path": home, "entries": entries, "error": "" }),
                                ),
                                Err(e) => ctx_c.notify(
                                    "sftpDirListed",
                                    json!({ "sftpId": sftp_id, "path": home, "entries": [], "error": e.to_string() }),
                                ),
                            }
                        }
                        Err(e) => ctx_c.notify(
                            "sftpOpened",
                            json!({ "sftpId": "", "homeDir": "", "label": label, "error": e.to_string() }),
                        ),
                    }
                });
                Ok(json!({ "ok": true }))
            }
            "closeSftp" => {
                let id = params["sftpId"].as_str().unwrap_or("").to_owned();
                if !id.is_empty() {
                    let app_state = self.app_state.clone();
                    self.rt.spawn(async move {
                        let _ = sftp::close_sftp(&app_state, &id).await;
                    });
                }
                Ok(json!({ "ok": true }))
            }
            "listSftp" => {
                let id = params["sftpId"].as_str().unwrap_or("").to_owned();
                let path = {
                    let p = params["path"].as_str().unwrap_or("");
                    if p.is_empty() { "/".to_owned() } else { p.to_owned() }
                };
                let app_state = self.app_state.clone();
                let ctx_c = ctx.clone();
                self.rt.spawn(async move {
                    match sftp::list_sftp(&app_state, &id, &path).await {
                        Ok(entries) => ctx_c.notify(
                            "sftpDirListed",
                            json!({ "sftpId": id, "path": path, "entries": entries, "error": "" }),
                        ),
                        Err(e) => ctx_c.notify(
                            "sftpDirListed",
                            json!({ "sftpId": id, "path": path, "entries": [], "error": e.to_string() }),
                        ),
                    }
                });
                Ok(json!({ "ok": true }))
            }
            "readSftpText" => {
                let id = params["sftpId"].as_str().unwrap_or("").to_owned();
                let path = params["path"].as_str().unwrap_or("").to_owned();
                let app_state = self.app_state.clone();
                let ctx_c = ctx.clone();
                self.rt.spawn(async move {
                    match sftp::read_sftp_text(&app_state, &id, &path).await {
                        Ok(content) => ctx_c.notify(
                            "sftpFileRead",
                            json!({ "sftpId": id, "path": path, "content": content, "error": "" }),
                        ),
                        Err(e) => ctx_c.notify(
                            "sftpFileRead",
                            json!({ "sftpId": id, "path": path, "content": "", "error": e.to_string() }),
                        ),
                    }
                });
                Ok(json!({ "ok": true }))
            }
            "writeSftpText" => {
                let id = params["sftpId"].as_str().unwrap_or("").to_owned();
                let path = params["path"].as_str().unwrap_or("").to_owned();
                let content = params["content"].as_str().unwrap_or("").to_owned();
                let app_state = self.app_state.clone();
                let ctx_c = ctx.clone();
                self.rt.spawn(async move {
                    match sftp::write_sftp_text(&app_state, &id, &path, &content).await {
                        Ok(()) => ctx_c.notify(
                            "sftpActionFinished",
                            json!({ "action": "write", "ok": true, "message": format!("已保存远程文件：{path}") }),
                        ),
                        Err(e) => ctx_c.notify(
                            "sftpActionFinished",
                            json!({ "action": "write", "ok": false, "message": e.to_string() }),
                        ),
                    }
                });
                Ok(json!({ "ok": true }))
            }
            "mkdirSftp" | "renameSftp" | "deleteSftp" | "chmodSftp" => {
                let m = method.to_owned();
                let id = params["sftpId"].as_str().unwrap_or("").to_owned();
                let path = params["path"]
                    .as_str()
                    .or_else(|| params["oldPath"].as_str())
                    .unwrap_or("")
                    .to_owned();
                let new_path = params["newPath"].as_str().unwrap_or("").to_owned();
                let mode = params["mode"].as_str().unwrap_or("").to_owned();
                let app_state = self.app_state.clone();
                let ctx_c = ctx.clone();
                self.rt.spawn(async move {
                    let (act, ok_msg, res, refresh) = match m.as_str() {
                        "mkdirSftp" => (
                            "mkdir",
                            "已创建远程目录",
                            sftp::mkdir_sftp(&app_state, &id, &path).await,
                            true,
                        ),
                        "renameSftp" => (
                            "rename",
                            "已重命名",
                            sftp::rename_sftp(&app_state, &id, &path, &new_path).await,
                            true,
                        ),
                        "deleteSftp" => (
                            "delete",
                            "已删除远程项目",
                            sftp::delete_sftp(&app_state, &id, &path).await,
                            true,
                        ),
                        _ => (
                            "chmod",
                            "已更新权限",
                            sftp::chmod_sftp(&app_state, &id, &path, &mode).await,
                            false,
                        ),
                    };
                    match res {
                        Ok(()) => {
                            ctx_c.notify(
                                "sftpActionFinished",
                                json!({ "action": act, "ok": true, "message": ok_msg }),
                            );
                            if refresh {
                                let parent = match path.rfind('/') {
                                    Some(i) if i > 0 => path[..i].to_owned(),
                                    _ => "/".to_owned(),
                                };
                                if let Ok(entries) = sftp::list_sftp(&app_state, &id, &parent).await
                                {
                                    ctx_c.notify(
                                        "sftpDirListed",
                                        json!({ "sftpId": id, "path": parent, "entries": entries, "error": "" }),
                                    );
                                }
                            }
                        }
                        Err(e) => ctx_c.notify(
                            "sftpActionFinished",
                            json!({ "action": act, "ok": false, "message": e.to_string() }),
                        ),
                    }
                });
                Ok(json!({ "ok": true }))
            }
            "transferUpload" => {
                let sftp_id = params["sftpId"].as_str().unwrap_or("").to_owned();
                let local_path = params["localPath"].as_str().unwrap_or("").to_owned();
                let remote_path = params["remotePath"].as_str().unwrap_or("").to_owned();
                let app_state = self.app_state.clone();
                let ctx_c = ctx.clone();
                self.rt.spawn(async move {
                    let p = json!({
                        "transferId": new_id("up"),
                        "sourceType": "local",
                        "targetType": "sftp",
                        "sourcePath": local_path,
                        "targetPath": remote_path,
                        "targetSftpId": sftp_id,
                    });
                    match sftp::start_stream_transfer(app_state.clone(), &p).await {
                        Ok(_) => {
                            ctx_c.notify(
                                "sftpActionFinished",
                                json!({ "action": "upload", "ok": true, "message": "上传完成" }),
                            );
                            let parent = match remote_path.rfind('/') {
                                Some(i) if i > 0 => remote_path[..i].to_owned(),
                                _ => "/".to_owned(),
                            };
                            if let Ok(entries) = sftp::list_sftp(&app_state, &sftp_id, &parent).await
                            {
                                ctx_c.notify(
                                    "sftpDirListed",
                                    json!({ "sftpId": sftp_id, "path": parent, "entries": entries, "error": "" }),
                                );
                            }
                        }
                        Err(e) => ctx_c.notify(
                            "sftpActionFinished",
                            json!({ "action": "upload", "ok": false, "message": e.to_string() }),
                        ),
                    }
                });
                Ok(json!({ "ok": true }))
            }
            "transferDownload" => {
                let sftp_id = params["sftpId"].as_str().unwrap_or("").to_owned();
                let remote_path = params["remotePath"].as_str().unwrap_or("").to_owned();
                let local_path = params["localPath"].as_str().unwrap_or("").to_owned();
                let app_state = self.app_state.clone();
                let ctx_c = ctx.clone();
                self.rt.spawn(async move {
                    let p = json!({
                        "transferId": new_id("dl"),
                        "sourceType": "sftp",
                        "targetType": "local",
                        "sourcePath": remote_path,
                        "targetPath": local_path,
                        "sourceSftpId": sftp_id,
                    });
                    match sftp::start_stream_transfer(app_state, &p).await {
                        Ok(_) => {
                            ctx_c.notify(
                                "sftpActionFinished",
                                json!({ "action": "download", "ok": true, "message": "下载完成" }),
                            );
                            let parent = Path::new(&local_path)
                                .parent()
                                .map(|p| p.to_string_lossy().into_owned())
                                .unwrap_or_else(local_fs::home_dir);
                            let (entries, err) = match local_fs::list_local_dir(&parent) {
                                Ok(v) => (v, String::new()),
                                Err(e) => (json!([]), e.to_string()),
                            };
                            ctx_c.notify(
                                "localDirListed",
                                json!({ "path": parent, "entries": entries, "error": err }),
                            );
                        }
                        Err(e) => ctx_c.notify(
                            "sftpActionFinished",
                            json!({ "action": "download", "ok": false, "message": e.to_string() }),
                        ),
                    }
                });
                Ok(json!({ "ok": true }))
            }
            "cancelTransfer" => {
                let tid = params["transferId"].as_str().unwrap_or("").to_owned();
                if !tid.is_empty() {
                    let app_state = self.app_state.clone();
                    self.rt.spawn(async move {
                        app_state.cancelled_transfers.write().await.insert(tid);
                    });
                }
                Ok(json!({ "ok": true }))
            }
            "fetchLocalHomeDir" => {
                let home = local_fs::home_dir();
                ctx.notify("localHomeDirResolved", json!({ "homeDir": home }));
                let (entries, err) = match local_fs::list_local_dir(&home) {
                    Ok(v) => (v, String::new()),
                    Err(e) => (json!([]), e.to_string()),
                };
                ctx.notify(
                    "localDirListed",
                    json!({ "path": home, "entries": entries, "error": err }),
                );
                Ok(json!({ "ok": true, "homeDir": home }))
            }
            "listLocalDir" => {
                let raw = params["path"].as_str().unwrap_or("").trim();
                let target = if raw.is_empty() {
                    local_fs::home_dir()
                } else {
                    raw.to_owned()
                };
                let (entries, err) = match local_fs::list_local_dir(&target) {
                    Ok(v) => (v, String::new()),
                    Err(e) => (json!([]), e.to_string()),
                };
                ctx.notify(
                    "localDirListed",
                    json!({ "path": target, "entries": entries, "error": err }),
                );
                Ok(json!({ "ok": err.is_empty(), "path": target, "entries": entries, "error": err }))
            }
            "mkdirLocal" | "renameLocal" | "deleteLocal" => {
                let path = params["path"]
                    .as_str()
                    .or_else(|| params["oldPath"].as_str())
                    .unwrap_or("")
                    .to_owned();
                let new_path = params["newPath"].as_str().unwrap_or("");
                let (act, ok_msg, res) = match method {
                    "mkdirLocal" => ("localMkdir", "已创建本地目录", local_fs::mkdir_local(&path)),
                    "renameLocal" => (
                        "localRename",
                        "已重命名本地项目",
                        local_fs::rename_local_file(&path, new_path),
                    ),
                    _ => (
                        "localDelete",
                        "已删除本地项目",
                        local_fs::delete_local_file(&path),
                    ),
                };
                match res {
                    Ok(()) => {
                        ctx.notify(
                            "sftpActionFinished",
                            json!({ "action": act, "ok": true, "message": ok_msg }),
                        );
                        let parent = Path::new(&path)
                            .parent()
                            .map(|p| p.to_string_lossy().into_owned())
                            .unwrap_or_else(local_fs::home_dir);
                        let (entries, err) = match local_fs::list_local_dir(&parent) {
                            Ok(v) => (v, String::new()),
                            Err(e) => (json!([]), e.to_string()),
                        };
                        ctx.notify(
                            "localDirListed",
                            json!({ "path": parent, "entries": entries, "error": err }),
                        );
                        Ok(json!({ "ok": true }))
                    }
                    Err(e) => {
                        ctx.notify(
                            "sftpActionFinished",
                            json!({ "action": act, "ok": false, "message": e.to_string() }),
                        );
                        Ok(json!({ "ok": false, "error": e.to_string() }))
                    }
                }
            }
            "startPortForward" => {
                let rule_id = params["ruleId"].as_str().unwrap_or("").to_owned();
                let (rule, host) = {
                    let v = self.vault.lock().unwrap();
                    let Some(r) = v.find_pf_raw(&rule_id) else {
                        ctx.notify(
                            "toastMessage",
                            json!({ "text": "找不到端口转发规则", "isError": true }),
                        );
                        return Ok(json!({ "ok": false, "error": "rule not found" }));
                    };
                    let hid = r["hostId"].as_str().unwrap_or("");
                    let Some(h) = v.find_host_raw(hid) else {
                        ctx.notify(
                            "toastMessage",
                            json!({ "text": "该规则绑定的 SSH 主机不存在", "isError": true }),
                        );
                        return Ok(json!({ "ok": false, "error": "host not found" }));
                    };
                    (r, h)
                };
                let ssh_params = {
                    let mut v = self.vault.lock().unwrap();
                    v.live_pf_states
                        .insert(rule_id.clone(), json!({ "status": "connecting" }));
                    v.resolve_host_ssh_params(&self.app_state.crypto, &host)
                };
                self.emit_vault(ctx);

                let mut p = ssh_params;
                p.insert("ruleId".to_owned(), json!(rule_id));
                p.insert("tunnelId".to_owned(), json!(format!("pf-{rule_id}")));
                p.insert(
                    "type".to_owned(),
                    json!(rule["type"].as_str().unwrap_or("local")),
                );
                p.insert(
                    "bindAddress".to_owned(),
                    json!(rule["bindAddress"].as_str().unwrap_or("127.0.0.1")),
                );
                p.insert(
                    "localPort".to_owned(),
                    json!(rule["localPort"].as_i64().unwrap_or(0)),
                );
                p.insert(
                    "remoteHost".to_owned(),
                    json!(rule["remoteHost"].as_str().unwrap_or("127.0.0.1")),
                );
                p.insert(
                    "remotePort".to_owned(),
                    json!(rule["remotePort"].as_i64().unwrap_or(0)),
                );

                let app_state = self.app_state.clone();
                let vault_arc = self.vault.clone();
                let ctx_c = ctx.clone();
                self.rt.spawn(async move {
                    let res = portforward::start_port_forward(app_state, &Value::Object(p)).await;
                    let (state_val, toast_text, is_err) = match res {
                        Ok(m) if m["success"].as_bool().unwrap_or(true) => (
                            json!({
                                "status": "active",
                                "tunnelId": m["tunnelId"].as_str().unwrap_or(&format!("pf-{rule_id}")),
                            }),
                            "端口转发隧道已启动".to_owned(),
                            false,
                        ),
                        Ok(m) => {
                            let msg = m["error"].as_str().unwrap_or("启动失败").to_owned();
                            (
                                json!({ "status": "error", "error": msg }),
                                format!("端口转发启动失败：{msg}"),
                                true,
                            )
                        }
                        Err(e) => {
                            let msg = e.to_string();
                            (
                                json!({ "status": "error", "error": msg }),
                                format!("端口转发启动失败：{msg}"),
                                true,
                            )
                        }
                    };
                    let snap = {
                        let mut v = vault_arc.lock().unwrap();
                        v.live_pf_states.insert(rule_id, state_val);
                        v.vault_snapshot()
                    };
                    ctx_c.notify("toastMessage", json!({ "text": toast_text, "isError": is_err }));
                    ctx_c.notify("vaultChanged", snap);
                });
                Ok(json!({ "ok": true }))
            }
            "stopPortForward" => {
                let rule_id = params["ruleId"].as_str().unwrap_or("").to_owned();
                let app_state = self.app_state.clone();
                let vault_arc = self.vault.clone();
                let ctx_c = ctx.clone();
                self.rt.spawn(async move {
                    let _ = portforward::stop_port_forward_by_rule_id(&app_state, &rule_id).await;
                    let snap = {
                        let mut v = vault_arc.lock().unwrap();
                        v.live_pf_states.remove(&rule_id);
                        v.vault_snapshot()
                    };
                    ctx_c.notify("vaultChanged", snap);
                });
                Ok(json!({ "ok": true }))
            }
            "refreshPortForwards" => {
                self.refresh_port_forwards(ctx);
                Ok(json!({ "ok": true }))
            }
            "app.invoke" => {
                let action = params["action"].as_str().unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
                match action {
                    "netcatty.list_hosts" => Ok(json!({
                        "ok": true,
                        "hosts": self.vault.lock().unwrap().public_hosts()
                    })),
                    "netcatty.list_sessions" => Ok(json!({
                        "ok": true,
                        "sessions": self.vault.lock().unwrap().active_sessions
                    })),
                    "netcatty.connect_host" => Ok(self.connect_host(
                        ctx,
                        args["hostId"].as_str().unwrap_or(""),
                        args["cols"].as_i64().unwrap_or(110),
                        args["rows"].as_i64().unwrap_or(32),
                    )),
                    "netcatty.list_port_forwards" => Ok(json!({
                        "ok": true,
                        "portForwards": self.vault.lock().unwrap().public_port_forwards()
                    })),
                    _ => Err(RpcErr::new(
                        "ACTION_NOT_SUPPORTED",
                        format!("Unsupported netcatty action: {action}"),
                    )),
                }
            }
            // Fallback to raw netcatty RPC methods
            other => {
                let st = self.app_state.clone();
                let m = other.to_owned();
                self.rt
                    .block_on(async move { rpc::dispatch(st, &m, &params).await })
                    .map_err(|e| RpcErr::new("NETCATTY_RPC_ERROR", e.to_string()))
            }
        }
    }

    fn on_shutdown(&self) {
        let st = self.app_state.clone();
        self.rt.block_on(async move {
            let sessions: Vec<_> = st.sessions.write().await.drain().collect();
            for (_, entry) in sessions {
                let _ = entry.cmd_tx.send(SessionCommand::Close);
            }
            let _ = portforward::stop_all_port_forwards(&st).await;
        });
    }
}

fn main() {
    serve_stdio(NetcattySidecar::new(resolve_data_dir()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn netcatty_vault_encrypts_secrets_and_imports_ssh_config() {
        let tmp = tempfile::tempdir().unwrap();
        let sidecar = NetcattySidecar::new(tmp.path().to_path_buf());
        let ctx = RpcContext::new(Box::new(Vec::<u8>::new()));

        let saved = sidecar
            .handle(
                &ctx,
                "saveHost",
                json!({
                    "host": {
                        "label": "Prod Web",
                        "hostname": "10.0.0.5",
                        "port": 22,
                        "username": "deploy",
                        "password": "super-secret-password"
                    }
                }),
            )
            .unwrap();
        let hid = saved["id"].as_str().unwrap().to_owned();
        assert!(saved["password"].as_str().unwrap().starts_with("enc:v1:"));

        // Public state strips secret ciphertext and exposes hasPassword=true
        let st = sidecar.handle(&ctx, "getState", json!({})).unwrap();
        let hosts = st["hosts"].as_array().unwrap();
        assert_eq!(hosts.len(), 1);
        assert_eq!(hosts[0]["hasPassword"], true);
        assert!(hosts[0].get("password").is_none());

        // SSH config import
        let cfg = "Host jumpbox\n  HostName 192.168.1.2\n  User ops\n  Port 2222\n";
        let (added, _) = sidecar.vault.lock().unwrap().import_ssh_config_text(cfg);
        assert_eq!(added, 1);

        // Delete host
        let del = sidecar
            .handle(&ctx, "deleteHost", json!({ "hostId": hid }))
            .unwrap();
        assert_eq!(del["ok"], true);
    }
}
