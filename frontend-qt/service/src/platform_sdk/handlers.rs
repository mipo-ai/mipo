//! JSON-RPC 2.0 request dispatcher implementing all 11 MAPS v3 MIPO Platform SDK namespaces.

#![allow(dead_code)]
use super::grants::{self, AppGrant, now_ms, random_hex, restrict_dir_0700, restrict_file_0600};
use super::primitives::{
    GrantedDirsStore, McpDynamicRegistry, ProcessManager, handle_net_download, handle_net_request,
    handle_net_tcp_probe,
};
use crate::api::MemoryClient;
use crate::mcp_device::DeviceRelay;
use crate::sync;
use crate::vault::SharedVault;
use aes_gcm::{Aes256Gcm, KeyInit, Nonce, aead::Aead};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use hkdf::Hkdf;
use rand_core::{OsRng, RngCore};
use serde_json::{Value, json};
use sha2::Sha256;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};

const MAX_KV_BYTES: usize = 4 * 1024 * 1024;
const MAX_APP_FILE_BYTES: usize = 10 * 1024 * 1024;
const MAX_NOTIFICATION_RING: usize = 128;

pub struct RpcError {
    pub code: i64,
    pub error_code: String,
    pub message: String,
    pub extra: Option<Value>,
}

impl RpcError {
    pub fn new(code: i64, error_code: &str, message: impl Into<String>) -> Self {
        Self {
            code,
            error_code: error_code.to_owned(),
            message: message.into(),
            extra: None,
        }
    }

    pub fn permission_denied(permission: &str) -> Self {
        Self {
            code: -32003,
            error_code: "PERMISSION_DENIED".to_owned(),
            message: format!("Permission denied: {permission}"),
            extra: Some(json!({ "permission": permission })),
        }
    }

    pub fn to_json(&self) -> Value {
        let mut data = json!({ "errorCode": self.error_code });
        if let Some(Value::Object(map)) = &self.extra {
            for (k, v) in map {
                data[k] = v.clone();
            }
        }
        json!({
            "code": self.code,
            "message": self.message,
            "data": data,
        })
    }
}

pub struct EventSubscriber {
    pub id: u64,
    pub app_id: String,
    pub topics: HashSet<String>,
    pub tx: mpsc::Sender<Value>,
}

#[derive(Default)]
pub struct EventBus {
    next_id: u64,
    subscribers: HashMap<u64, EventSubscriber>,
    recent_notifications: Vec<Value>,
}

impl EventBus {
    pub fn register(&mut self, app_id: String, tx: mpsc::Sender<Value>) -> u64 {
        self.next_id = self.next_id.wrapping_add(1).max(1);
        let id = self.next_id;
        self.subscribers.insert(
            id,
            EventSubscriber {
                id,
                app_id,
                topics: HashSet::new(),
                tx,
            },
        );
        id
    }

    pub fn unregister(&mut self, id: u64) {
        self.subscribers.remove(&id);
    }

    pub fn set_app_id(&mut self, id: u64, app_id: String) {
        if let Some(sub) = self.subscribers.get_mut(&id) {
            sub.app_id = app_id;
        }
    }

    pub fn subscribe(&mut self, id: u64, topic: &str) -> bool {
        if let Some(sub) = self.subscribers.get_mut(&id) {
            sub.topics.insert(topic.to_owned());
            true
        } else {
            false
        }
    }

    pub fn unsubscribe(&mut self, id: u64, topic: &str) -> bool {
        if let Some(sub) = self.subscribers.get_mut(&id) {
            sub.topics.remove(topic)
        } else {
            false
        }
    }

    pub fn publish(&mut self, topic: &str, source_app: &str, payload: Value) -> usize {
        let frame = json!({
            "jsonrpc": "2.0",
            "method": "mipo.event",
            "params": {
                "topic": topic,
                "source": source_app,
                "payload": payload,
                "timestamp": now_ms(),
            }
        });
        let mut delivered = 0usize;
        let mut dead = Vec::new();
        for (sub_id, sub) in &self.subscribers {
            let matches = sub.topics.contains("*")
                || sub.topics.contains(topic)
                || sub.topics.iter().any(|t| {
                    t.ends_with(".*") && topic.starts_with(&t[..t.len() - 1])
                });
            if matches {
                if sub.tx.send(frame.clone()).is_ok() {
                    delivered += 1;
                } else {
                    dead.push(*sub_id);
                }
            }
        }
        for sub_id in dead {
            self.subscribers.remove(&sub_id);
        }
        delivered
    }

    pub fn send_to_subscriber(&mut self, id: u64, frame: Value) -> bool {
        let Some(sub) = self.subscribers.get(&id) else {
            return false;
        };
        if sub.tx.send(frame).is_ok() {
            true
        } else {
            self.subscribers.remove(&id);
            false
        }
    }

    pub fn record_notification(&mut self, entry: Value) {
        self.recent_notifications.push(entry);
        if self.recent_notifications.len() > MAX_NOTIFICATION_RING {
            let overflow = self.recent_notifications.len() - MAX_NOTIFICATION_RING;
            self.recent_notifications.drain(0..overflow);
        }
    }

    pub fn list_notifications(&self) -> Vec<Value> {
        self.recent_notifications.clone()
    }
}

pub struct SdkSharedState {
    pub data_root: PathBuf,
    pub vault: SharedVault,
    pub client: Arc<Mutex<MemoryClient>>,
    pub relay: Arc<DeviceRelay>,
    pub events: Arc<Mutex<EventBus>>,
    pub processes: Arc<ProcessManager>,
    pub granted_dirs: Arc<GrantedDirsStore>,
    pub dynamic_mcp: Arc<McpDynamicRegistry>,
}

pub struct ConnectionAuth {
    pub app_id: String,
    pub token: String,
}

pub fn dispatch_rpc(
    state: &SdkSharedState,
    subscriber_id: u64,
    conn_auth: &mut Option<ConnectionAuth>,
    request: &Value,
) -> Result<Value, RpcError> {
    if request.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Err(RpcError::new(-32600, "INVALID_REQUEST", "jsonrpc must be '2.0'"));
    }
    let method = request
        .get("method")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .ok_or_else(|| RpcError::new(-32600, "INVALID_REQUEST", "method is required"))?;
    let params = request
        .get("params")
        .filter(|v| v.is_object())
        .cloned()
        .unwrap_or_else(|| json!({}));

    if method == "mipo.auth.handshake" {
        let app_id = params
            .get("app_id")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default();
        let token = params
            .get("token")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default();
        let grant = grants::authenticate(&state.data_root, app_id, token)
            .ok_or_else(|| RpcError::new(-32001, "AUTH_REQUIRED", "Invalid app_id or SDK token"))?;
        enforce_subapp_entitlement(state, app_id)?;
        *conn_auth = Some(ConnectionAuth {
            app_id: app_id.to_owned(),
            token: token.to_owned(),
        });
        if let Ok(mut bus) = state.events.lock() {
            bus.set_app_id(subscriber_id, app_id.to_owned());
        }
        return Ok(json!({
            "ok": true,
            "protocol": "jsonrpc-2.0",
            "apiVersion": "2",
            "appId": app_id,
            "account": current_account_public(&state.client),
            "permissions": grant.permissions,
            "memoryScopes": grant.memory_scopes,
        }));
    }

    // Resolve authentication from per-request `auth` object or connection handshake.
    let (app_id, grant) = resolve_request_grant(state, conn_auth.as_ref(), request)?;

    match method {
        // 1. mipo.auth
        "mipo.auth.status" => Ok(json!({
            "appId": app_id,
            "account": current_account_public(&state.client),
            "platformVersion": env!("CARGO_PKG_VERSION"),
        })),
        "mipo.auth.permissions" => Ok(json!({
            "appId": app_id,
            "permissions": grant.permissions,
            "memoryScopes": grant.memory_scopes,
        })),

        // 2. mipo.memory
        "mipo.memory.create" => {
            require_perm(&grant, "memory.write")?;
            handle_memory_tool(state, &app_id, &grant, "memory.save", &params, true)
        }
        "mipo.memory.search" => {
            require_perm(&grant, "memory.read")?;
            handle_memory_tool(state, &app_id, &grant, "memory.search", &params, false)
        }
        "mipo.memory.recall" => {
            require_perm(&grant, "memory.read")?;
            handle_memory_tool(state, &app_id, &grant, "memory.recall", &params, false)
        }
        "mipo.memory.get" => {
            require_perm(&grant, "memory.read")?;
            handle_memory_tool(state, &app_id, &grant, "memory.get", &params, false)
        }
        "mipo.memory.list" => {
            require_perm(&grant, "memory.read")?;
            handle_memory_tool(state, &app_id, &grant, "memory.list", &params, false)
        }
        "mipo.memory.update" => {
            require_perm(&grant, "memory.write")?;
            handle_memory_tool(state, &app_id, &grant, "memory.update", &params, true)
        }
        "mipo.memory.delete" => {
            require_perm(&grant, "memory.delete")?;
            handle_memory_tool(state, &app_id, &grant, "memory.delete", &params, true)
        }

        // 3. mipo.agent
        "mipo.agent.list" => {
            require_perm(&grant, "agent.invoke")?;
            let guard = state
                .client
                .lock()
                .map_err(|_| RpcError::new(-32603, "HOST_INTERNAL", "Client lock poisoned"))?;
            guard
                .detect_agents()
                .map_err(|e| RpcError::new(-32010, &e.code, e.message))
        }
        "mipo.agent.invoke" => {
            require_perm(&grant, "agent.invoke")?;
            let target = params
                .get("agent")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| RpcError::new(-32602, "INVALID_PARAMS", "agent is required"))?;
            let prompt = params
                .get("prompt")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| RpcError::new(-32602, "INVALID_PARAMS", "prompt is required"))?;
            let request_id = format!("sdk-agent-{}", random_hex(8));
            let delivered = state
                .events
                .lock()
                .map(|mut bus| {
                    bus.publish(
                        "agent.invoke.requested",
                        &app_id,
                        json!({
                            "requestId": request_id,
                            "agent": target,
                            "prompt": prompt,
                            "context": params.get("context").cloned().unwrap_or_else(|| json!({})),
                        }),
                    )
                })
                .unwrap_or(0);
            Ok(json!({
                "ok": true,
                "queued": true,
                "requestId": request_id,
                "agent": target,
                "deliveredSubscribers": delivered,
            }))
        }

        // 3B. mipo.remote (first-class headless remote engine for standalone mipo.remote windows)
        #[cfg(feature = "commercial-remote")]
        "mipo.remote.devices" => {
            let ctx = state
                .client
                .lock()
                .map_err(|_| RpcError::new(-32603, "HOST_INTERNAL", "Client lock poisoned"))?
                .remote_agent_context()
                .map_err(|e| RpcError::new(-32010, &e.code, e.message))?;
            crate::api::fetch_remote_devices(&ctx)
                .map_err(|e| RpcError::new(-32010, &e.code, e.message))
        }
        #[cfg(feature = "commercial-remote")]
        "mipo.remote.call" => {
            let ctx = state
                .client
                .lock()
                .map_err(|_| RpcError::new(-32603, "HOST_INTERNAL", "Client lock poisoned"))?
                .remote_agent_context()
                .map_err(|e| RpcError::new(-32010, &e.code, e.message))?;
            crate::api::relay_remote_call(&ctx, &params)
                .map_err(|e| RpcError::new(-32010, &e.code, e.message))
        }
        #[cfg(feature = "commercial-remote")]
        "mipo.remote.local_dispatch" => {
            let action = params["action"].as_str().unwrap_or("");
            let payload = params.get("payload").cloned().unwrap_or_else(|| json!({}));
            Ok(crate::remote_engine::global_engine().dispatch_action(action, &payload))
        }
        #[cfg(feature = "commercial-remote")]
        "mipo.remote.stream.connect" => {
            let device_id = params["deviceId"]
                .as_str()
                .or_else(|| params["device_id"].as_str())
                .unwrap_or("local")
                .trim()
                .to_owned();
            let force_local = params["local"].as_bool().unwrap_or(false);
            let ctx_opt = state
                .client
                .lock()
                .ok()
                .and_then(|mut g| g.remote_agent_context().ok());
            let is_local = force_local
                || device_id == "local"
                || ctx_opt.as_ref().is_some_and(|c| c.device_id() == device_id);
            let server = ctx_opt.as_ref().map(|c| c.server().to_owned());
            let token = ctx_opt.as_ref().map(|c| c.session_token().to_owned());
            let bus_ref = Arc::clone(&state.events);
            if let Ok(mut bus) = bus_ref.lock() {
                bus.subscribe(subscriber_id, "remote.stream.event");
            }
            let src_app = app_id.clone();
            let fwd = Arc::new(move |ev: Value| {
                if let Ok(mut bus) = bus_ref.lock() {
                    bus.publish("remote.stream.event", &src_app, ev);
                }
            });
            crate::remote_engine::stream_client::connect_stream(
                fwd, &device_id, is_local, server, token,
            )
            .map_err(|e| RpcError::new(-32010, &e.code, e.message))
        }
        #[cfg(feature = "commercial-remote")]
        "mipo.remote.stream.send" => crate::remote_engine::stream_client::send_stream_command(params)
            .map_err(|e| RpcError::new(-32010, &e.code, e.message)),
        #[cfg(feature = "commercial-remote")]
        "mipo.remote.stream.disconnect" => {
            crate::remote_engine::stream_client::disconnect_active();
            Ok(json!({ "ok": true }))
        }
        #[cfg(not(feature = "commercial-remote"))]
        "mipo.remote.devices"
        | "mipo.remote.call"
        | "mipo.remote.local_dispatch"
        | "mipo.remote.stream.connect"
        | "mipo.remote.stream.send"
        | "mipo.remote.stream.disconnect" => Err(RpcError::new(
            -32601,
            "CAPABILITY_NOT_AVAILABLE",
            "Remote service capability is not enabled in this build",
        )),

        // 4. mipo.skills
        "mipo.skills.list" | "mipo.skills.search" => {
            require_perm(&grant, "skills.read")?;
            handle_memory_tool(state, &app_id, &grant, "skill.search", &params, false)
        }
        "mipo.skills.get" => {
            require_perm(&grant, "skills.read")?;
            handle_memory_tool(state, &app_id, &grant, "skill.get", &params, false)
        }

        // 5. mipo.mcp
        "mipo.mcp.list_tools" => {
            require_perm(&grant, "mcp.invoke")?;
            Ok(json!({
                "tools": state.relay.current_tools_snapshot(),
                "dynamicTools": state.dynamic_mcp.snapshot_tools(),
            }))
        }
        "mipo.mcp.register_tools" => {
            require_perm(&grant, "mcp.register_tools")?;
            state.dynamic_mcp.register_tools(&app_id, subscriber_id, &params)
        }
        "mipo.app.invoke" => {
            require_perm(&grant, "mcp.invoke")?;
            let target_app = params
                .get("app_id")
                .or_else(|| params.get("appId"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| RpcError::new(-32602, "INVALID_PARAMS", "app_id is required"))?;
            let action = params
                .get("action")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| RpcError::new(-32602, "INVALID_PARAMS", "action is required"))?;
            let arguments = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            let timeout_ms = params
                .get("timeoutMs")
                .or_else(|| params.get("timeout_ms"))
                .and_then(Value::as_u64)
                .unwrap_or(15_000);
            state
                .dynamic_mcp
                .invoke_app(&state.events, target_app, action, arguments, timeout_ms)
        }
        "mipo.app.invoke.reply" => {
            require_perm(&grant, "mcp.register_tools")?;
            state.dynamic_mcp.submit_reply(&app_id, &params)
        }
        "mipo.mcp.call_tool" => {
            require_perm(&grant, "mcp.invoke")?;
            let tool_name = params
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| RpcError::new(-32602, "INVALID_PARAMS", "name is required"))?;
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            if let Some((owner_app, _)) = state.dynamic_mcp.find_tool_owner(tool_name) {
                let timeout_ms = params
                    .get("timeoutMs")
                    .or_else(|| params.get("timeout_ms"))
                    .and_then(Value::as_u64)
                    .unwrap_or(15_000);
                return state
                    .dynamic_mcp
                    .invoke_app(&state.events, &owner_app, tool_name, args, timeout_ms);
            }
            if tool_name.starts_with("memory_") || tool_name.starts_with("memory.") {
                let dotted = tool_name.replace('_', ".");
                let perm = match dotted.as_str() {
                    "memory.delete" => "memory.delete",
                    "memory.save" | "memory.update" | "memory.correct" => "memory.write",
                    _ => "memory.read",
                };
                require_perm(&grant, perm)?;
                return handle_memory_tool(
                    state,
                    &app_id,
                    &grant,
                    &dotted,
                    &args,
                    perm != "memory.read",
                );
            }
            let delivered = state
                .events
                .lock()
                .map(|mut bus| {
                    bus.publish(
                        "mcp.tool.requested",
                        &app_id,
                        json!({ "name": tool_name, "arguments": args }),
                    )
                })
                .unwrap_or(0);
            Ok(json!({
                "ok": true,
                "queued": true,
                "tool": tool_name,
                "deliveredSubscribers": delivered,
            }))
        }

        // 6. mipo.storage (strictly isolated per account_id + app_id)
        "mipo.storage.get" => {
            require_perm(&grant, "storage.local")?;
            let key = require_key(&params, "key")?;
            let kv = read_app_kv(state, &app_id)?;
            Ok(json!({ "key": key, "value": kv.get(key).cloned().unwrap_or(Value::Null), "found": kv.contains_key(key) }))
        }
        "mipo.storage.set" => {
            require_perm(&grant, "storage.local")?;
            let key = require_key(&params, "key")?;
            let value = params.get("value").cloned().unwrap_or(Value::Null);
            let mut kv = read_app_kv(state, &app_id)?;
            kv.insert(key.to_owned(), value);
            write_app_kv(state, &app_id, &kv)?;
            Ok(json!({ "ok": true, "key": key }))
        }
        "mipo.storage.delete" => {
            require_perm(&grant, "storage.local")?;
            let key = require_key(&params, "key")?;
            let mut kv = read_app_kv(state, &app_id)?;
            let existed = kv.remove(key).is_some();
            if existed {
                write_app_kv(state, &app_id, &kv)?;
            }
            Ok(json!({ "ok": true, "key": key, "deleted": existed }))
        }
        "mipo.storage.list" => {
            require_perm(&grant, "storage.local")?;
            let prefix = params.get("prefix").and_then(Value::as_str).unwrap_or("");
            let kv = read_app_kv(state, &app_id)?;
            let keys: Vec<String> = kv
                .keys()
                .filter(|k| k.starts_with(prefix))
                .cloned()
                .collect();
            Ok(json!({ "keys": keys, "count": keys.len() }))
        }

        // 7. mipo.sync (app-private state sync opt-in + sync status)
        "mipo.sync.status" => {
            require_perm(&grant, "sync.app_data")?;
            let app_dir = app_data_dir(state, &app_id);
            let sync_file = app_dir.join("sync-state.json");
            let state_meta: Value = fs::read(&sync_file)
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_else(|| json!({ "revision": 0, "updatedAt": 0 }));
            Ok(json!({
                "appId": app_id,
                "accountId": current_account_key(&state.client),
                "revision": state_meta["revision"].as_u64().unwrap_or(0),
                "updatedAt": state_meta["updatedAt"].as_u64().unwrap_or(0),
            }))
        }
        "mipo.sync.trigger" => {
            require_perm(&grant, "sync.app_data")?;
            sync::notify_sync_engine();
            Ok(json!({ "ok": true, "triggered": true }))
        }
        "mipo.sync.push_state" => {
            require_perm(&grant, "sync.app_data")?;
            let state_val = params.get("state").cloned().unwrap_or_else(|| json!({}));
            let app_dir = ensure_app_data_dir(state, &app_id)?;
            let sync_file = app_dir.join("sync-state.json");
            let prev_rev = fs::read(&sync_file)
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                .and_then(|v| v["revision"].as_u64())
                .unwrap_or(0);
            let next_rev = prev_rev + 1;
            let doc = json!({
                "appId": app_id,
                "revision": next_rev,
                "updatedAt": now_ms(),
                "state": state_val,
            });
            atomic_write_json(&sync_file, &doc, MAX_KV_BYTES)?;
            Ok(json!({ "ok": true, "revision": next_rev }))
        }
        "mipo.sync.pull_state" => {
            require_perm(&grant, "sync.app_data")?;
            let sync_file = app_data_dir(state, &app_id).join("sync-state.json");
            let doc: Value = fs::read(&sync_file)
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_else(|| json!({ "revision": 0, "state": {} }));
            Ok(json!({
                "revision": doc["revision"].as_u64().unwrap_or(0),
                "state": doc["state"].clone(),
                "updatedAt": doc["updatedAt"].as_u64().unwrap_or(0),
            }))
        }

        // 8. mipo.files (strictly confined inside app-data/<account_id>/<app_id>/files/)
        "mipo.files.data_dir" => {
            require_any_perm(&grant, &["files.app_data", "files.user_selected"])?;
            let files_root = ensure_app_files_dir(state, &app_id)?;
            Ok(json!({
                "appId": app_id,
                "accountId": current_account_key(&state.client),
                "path": files_root.to_string_lossy(),
            }))
        }
        "mipo.files.list" => {
            require_any_perm(&grant, &["files.app_data", "files.user_selected"])?;
            let files_root = ensure_app_files_dir(state, &app_id)?;
            let rel = params.get("path").and_then(Value::as_str).unwrap_or("");
            let target = resolve_confined_path(&files_root, rel, true)?;
            let mut entries = Vec::new();
            if target.is_dir() {
                let rd = fs::read_dir(&target)
                    .map_err(|_| RpcError::new(-32020, "IO_ERROR", "Could not list app files"))?;
                for entry in rd.flatten() {
                    let meta = match fs::symlink_metadata(entry.path()) {
                        Ok(m) if !m.file_type().is_symlink() => m,
                        _ => continue,
                    };
                    entries.push(json!({
                        "name": entry.file_name().to_string_lossy(),
                        "isDir": meta.is_dir(),
                        "size": meta.len(),
                    }));
                }
            }
            entries.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
            Ok(json!({ "entries": entries }))
        }
        "mipo.files.read" => {
            require_any_perm(&grant, &["files.app_data", "files.user_selected"])?;
            let files_root = ensure_app_files_dir(state, &app_id)?;
            let rel = require_key(&params, "path")?;
            let target = resolve_confined_path(&files_root, rel, false)?;
            let meta = fs::symlink_metadata(&target)
                .map_err(|_| RpcError::new(-32021, "FILE_NOT_FOUND", "File not found"))?;
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err(RpcError::new(-32022, "PATH_DENIED", "Symlinks and directories cannot be read"));
            }
            if meta.len() as usize > MAX_APP_FILE_BYTES {
                return Err(RpcError::new(-32023, "FILE_TOO_LARGE", "File exceeds 10 MiB limit"));
            }
            let bytes = fs::read(&target)
                .map_err(|_| RpcError::new(-32020, "IO_ERROR", "Could not read app file"))?;
            let encoding = params.get("encoding").and_then(Value::as_str).unwrap_or("utf8");
            if encoding == "base64" {
                Ok(json!({ "path": rel, "encoding": "base64", "content": B64.encode(&bytes), "bytes": bytes.len() }))
            } else {
                let text = String::from_utf8(bytes)
                    .map_err(|_| RpcError::new(-32024, "ENCODING_ERROR", "File is not valid UTF-8"))?;
                Ok(json!({ "path": rel, "encoding": "utf8", "content": text, "bytes": text.len() }))
            }
        }
        "mipo.files.write" => {
            require_any_perm(&grant, &["files.app_data", "files.user_selected"])?;
            let files_root = ensure_app_files_dir(state, &app_id)?;
            let rel = require_key(&params, "path")?;
            let target = resolve_confined_path(&files_root, rel, false)?;
            let encoding = params.get("encoding").and_then(Value::as_str).unwrap_or("utf8");
            let content = params
                .get("content")
                .and_then(Value::as_str)
                .ok_or_else(|| RpcError::new(-32602, "INVALID_PARAMS", "content string is required"))?;
            let bytes = if encoding == "base64" {
                B64.decode(content)
                    .map_err(|_| RpcError::new(-32602, "INVALID_PARAMS", "Invalid base64 content"))?
            } else {
                content.as_bytes().to_vec()
            };
            if bytes.len() > MAX_APP_FILE_BYTES {
                return Err(RpcError::new(-32023, "FILE_TOO_LARGE", "Content exceeds 10 MiB limit"));
            }
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)
                    .map_err(|_| RpcError::new(-32020, "IO_ERROR", "Could not create parent directory"))?;
            }
            if let Ok(meta) = fs::symlink_metadata(&target)
                && meta.file_type().is_symlink()
            {
                return Err(RpcError::new(-32022, "PATH_DENIED", "Refusing to write through symlink"));
            }
            let tmp = target.with_extension(format!("tmp.{}", random_hex(6)));
            fs::write(&tmp, &bytes)
                .map_err(|_| RpcError::new(-32020, "IO_ERROR", "Could not write app file"))?;
            fs::rename(&tmp, &target).map_err(|_| {
                let _ = fs::remove_file(&tmp);
                RpcError::new(-32020, "IO_ERROR", "Could not commit app file")
            })?;
            Ok(json!({ "ok": true, "path": rel, "bytes": bytes.len() }))
        }
        "mipo.files.delete" => {
            require_any_perm(&grant, &["files.app_data", "files.user_selected"])?;
            let files_root = ensure_app_files_dir(state, &app_id)?;
            let rel = require_key(&params, "path")?;
            let target = resolve_confined_path(&files_root, rel, false)?;
            let existed = if target.is_file() {
                fs::remove_file(&target)
                    .map_err(|_| RpcError::new(-32020, "IO_ERROR", "Could not delete file"))?;
                true
            } else {
                false
            };
            Ok(json!({ "ok": true, "path": rel, "deleted": existed }))
        }
        "mipo.files.grant_dir" => {
            require_perm(&grant, "files.user_selected")?;
            state.granted_dirs.grant_dir(&state.data_root, &app_id, &params)
        }
        "mipo.files.list_granted" => {
            require_perm(&grant, "files.user_selected")?;
            state.granted_dirs.list_granted(&state.data_root, &app_id, &params)
        }
        "mipo.files.read_granted" => {
            require_perm(&grant, "files.user_selected")?;
            state.granted_dirs.read_granted(&state.data_root, &app_id, &params)
        }
        "mipo.files.write_granted" => {
            require_perm(&grant, "files.user_selected")?;
            state.granted_dirs.write_granted(&state.data_root, &app_id, &params)
        }

        // 8b. mipo.process (Platform SDK v2 generic process primitives)
        "mipo.process.which" => {
            require_perm(&grant, "process.spawn")?;
            state.processes.which(&params)
        }
        "mipo.process.spawn" => {
            require_perm(&grant, "process.spawn")?;
            state
                .processes
                .spawn(&app_id, subscriber_id, &params, state.events.clone())
        }
        "mipo.process.write" => {
            require_perm(&grant, "process.spawn")?;
            state.processes.write(&app_id, &params)
        }
        "mipo.process.kill" => {
            require_perm(&grant, "process.spawn")?;
            state.processes.kill(&app_id, &params)
        }
        "mipo.process.list" => {
            require_perm(&grant, "process.spawn")?;
            state.processes.list(&app_id)
        }

        // 8c. mipo.net (Platform SDK v2 generic network primitives)
        "mipo.net.request" => {
            require_perm(&grant, "network.access")?;
            handle_net_request(&params)
        }
        "mipo.net.download" => {
            require_perm(&grant, "network.access")?;
            handle_net_download(state, &app_id, &params)
        }
        "mipo.net.tcp_probe" => {
            require_perm(&grant, "network.access")?;
            handle_net_tcp_probe(&params)
        }

        // 9. mipo.events
        "mipo.events.subscribe" => {
            require_perm(&grant, "events.subscribe")?;
            let topic = require_key(&params, "topic")?;
            if let Ok(mut bus) = state.events.lock() {
                bus.subscribe(subscriber_id, topic);
            }
            Ok(json!({ "ok": true, "topic": topic }))
        }
        "mipo.events.unsubscribe" => {
            require_perm(&grant, "events.subscribe")?;
            let topic = require_key(&params, "topic")?;
            let removed = state
                .events
                .lock()
                .map(|mut bus| bus.unsubscribe(subscriber_id, topic))
                .unwrap_or(false);
            Ok(json!({ "ok": true, "topic": topic, "unsubscribed": removed }))
        }
        "mipo.events.publish" => {
            require_perm(&grant, "events.publish")?;
            let topic = require_key(&params, "topic")?;
            let payload = params.get("payload").cloned().unwrap_or_else(|| json!({}));
            let delivered = state
                .events
                .lock()
                .map(|mut bus| bus.publish(topic, &app_id, payload))
                .unwrap_or(0);
            Ok(json!({ "ok": true, "topic": topic, "delivered": delivered }))
        }

        // 10. mipo.notifications
        "mipo.notifications.send" => {
            require_perm(&grant, "notifications.send")?;
            let title = params
                .get("title")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty() && s.len() <= 160)
                .ok_or_else(|| RpcError::new(-32602, "INVALID_PARAMS", "title (1..160 chars) is required"))?;
            let body = params
                .get("body")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or_default();
            if body.len() > 2000 {
                return Err(RpcError::new(-32602, "INVALID_PARAMS", "body exceeds 2000 chars"));
            }
            let level = params.get("level").and_then(Value::as_str).unwrap_or("info");
            let entry = json!({
                "id": format!("notif-{}", random_hex(8)),
                "appId": app_id,
                "title": title,
                "body": body,
                "level": level,
                "timestamp": now_ms(),
            });
            let delivered = state
                .events
                .lock()
                .map(|mut bus| {
                    bus.record_notification(entry.clone());
                    bus.publish("app.notification", &app_id, entry.clone())
                })
                .unwrap_or(0);
            Ok(json!({ "ok": true, "notification": entry, "delivered": delivered }))
        }

        // 11. mipo.secrets (AEAD encrypted at rest, strictly isolated per account_id + app_id)
        "mipo.secrets.set" => {
            require_perm(&grant, "secrets.app")?;
            let key = require_key(&params, "key")?;
            let value = params
                .get("value")
                .and_then(Value::as_str)
                .ok_or_else(|| RpcError::new(-32602, "INVALID_PARAMS", "string value is required"))?;
            let mut map = read_app_secrets_raw(state, &app_id)?;
            let sealed = seal_app_secret(state, &app_id, key, value)?;
            map.insert(key.to_owned(), sealed);
            write_app_secrets_raw(state, &app_id, &map)?;
            Ok(json!({ "ok": true, "key": key }))
        }
        "mipo.secrets.get" => {
            require_perm(&grant, "secrets.app")?;
            let key = require_key(&params, "key")?;
            let map = read_app_secrets_raw(state, &app_id)?;
            if let Some(sealed) = map.get(key) {
                let plaintext = open_app_secret(state, &app_id, key, sealed)?;
                Ok(json!({ "key": key, "value": plaintext, "found": true }))
            } else {
                Ok(json!({ "key": key, "value": Value::Null, "found": false }))
            }
        }
        "mipo.secrets.delete" => {
            require_perm(&grant, "secrets.app")?;
            let key = require_key(&params, "key")?;
            let mut map = read_app_secrets_raw(state, &app_id)?;
            let existed = map.remove(key).is_some();
            if existed {
                write_app_secrets_raw(state, &app_id, &map)?;
            }
            Ok(json!({ "ok": true, "key": key, "deleted": existed }))
        }
        "mipo.secrets.list" => {
            require_perm(&grant, "secrets.app")?;
            let map = read_app_secrets_raw(state, &app_id)?;
            let keys: Vec<String> = map.keys().cloned().collect();
            Ok(json!({ "keys": keys, "count": keys.len() }))
        }

        _ => Err(RpcError::new(
            -32601,
            "METHOD_NOT_FOUND",
            format!("Unknown SDK method: {method}"),
        )),
    }
}

fn resolve_request_grant(
    state: &SdkSharedState,
    conn_auth: Option<&ConnectionAuth>,
    request: &Value,
) -> Result<(String, AppGrant), RpcError> {
    let (app_id, token) = if let Some(auth) = request.get("auth").and_then(Value::as_object) {
        (
            auth.get("app_id").and_then(Value::as_str).unwrap_or_default().to_owned(),
            auth.get("token").and_then(Value::as_str).unwrap_or_default().to_owned(),
        )
    } else if let Some(auth) = conn_auth {
        (auth.app_id.clone(), auth.token.clone())
    } else {
        return Err(RpcError::new(
            -32001,
            "AUTH_REQUIRED",
            "Authenticate with mipo.auth.handshake or per-request auth before calling SDK methods",
        ));
    };
    let grant = grants::authenticate(&state.data_root, &app_id, &token)
        .ok_or_else(|| RpcError::new(-32001, "AUTH_REQUIRED", "Invalid or revoked app SDK token"))?;
    enforce_subapp_entitlement(state, &app_id)?;
    Ok((app_id, grant))
}

fn enforce_subapp_entitlement(state: &SdkSharedState, app_id: &str) -> Result<(), RpcError> {
    if let Ok(guard) = state.client.lock() {
        let decision = guard.check_subapp_entitlement(app_id, None);
        if !decision.allowed {
            return Err(RpcError::new(
                -32004,
                &decision.reason_code,
                decision.message,
            ));
        }
    }
    Ok(())
}

fn require_perm(grant: &AppGrant, permission: &str) -> Result<(), RpcError> {
    if grants::has_permission(grant, permission) {
        Ok(())
    } else {
        Err(RpcError::permission_denied(permission))
    }
}

fn require_any_perm(grant: &AppGrant, permissions: &[&str]) -> Result<(), RpcError> {
    if permissions.iter().any(|p| grants::has_permission(grant, p)) {
        Ok(())
    } else {
        Err(RpcError::permission_denied(permissions[0]))
    }
}

fn require_key<'a>(params: &'a Value, field: &str) -> Result<&'a str, RpcError> {
    params
        .get(field)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 256)
        .ok_or_else(|| RpcError::new(-32602, "INVALID_PARAMS", format!("{field} is required")))
}

fn sanitize_account_segment(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .take(64)
        .collect();
    if cleaned.is_empty() || cleaned.contains("..") {
        "local".to_owned()
    } else {
        cleaned
    }
}

fn current_account_public(client: &Arc<Mutex<MemoryClient>>) -> Value {
    let Ok(mut guard) = client.lock() else {
        return json!({ "signedIn": false, "accountId": "local", "username": "", "displayName": "" });
    };
    let status = guard.status();
    let account_id = guard
        .sync_context()
        .ok()
        .map(|ctx| sanitize_account_segment(&ctx.account_id))
        .or_else(|| status.username.as_deref().map(sanitize_account_segment))
        .unwrap_or_else(|| "local".to_owned());
    json!({
        "signedIn": status.signed_in,
        "accountId": if status.signed_in { account_id } else { "local".to_owned() },
        "username": status.username.unwrap_or_default(),
        "displayName": status.display_name.unwrap_or_default(),
    })
}

fn current_account_key(client: &Arc<Mutex<MemoryClient>>) -> String {
    let Ok(mut guard) = client.lock() else {
        return "local".to_owned();
    };
    let status = guard.status();
    if !status.signed_in {
        return "local".to_owned();
    }
    if let Ok(ctx) = guard.sync_context()
        && !ctx.account_id.trim().is_empty()
    {
        return sanitize_account_segment(&ctx.account_id);
    }
    status
        .username
        .as_deref()
        .map(sanitize_account_segment)
        .unwrap_or_else(|| "local".to_owned())
}

fn app_storage_scope_segment(state: &SdkSharedState, app_id: &str) -> String {
    if crate::license::persisted_subapp_billing_mode(app_id) == "free" {
        return "shared".to_owned();
    }
    let acct = current_account_key(&state.client);
    if acct == "local" {
        acct
    } else if acct.starts_with("acct-") {
        acct
    } else {
        format!("acct-{acct}")
    }
}

fn app_data_dir(state: &SdkSharedState, app_id: &str) -> PathBuf {
    let scope_seg = app_storage_scope_segment(state, app_id);
    let target = state.data_root.join("app-data").join(&scope_seg).join(app_id);
    // One-time seamless migration for free sub-apps from legacy `app-data/local/<app_id>` to `app-data/shared/<app_id>`.
    if scope_seg == "shared" && !target.exists() {
        let legacy = state.data_root.join("app-data").join("local").join(app_id);
        if legacy.is_dir() {
            if let Some(parent) = target.parent() {
                let _ = fs::create_dir_all(parent);
                restrict_dir_0700(parent);
            }
            let _ = fs::rename(&legacy, &target);
        }
    }
    target
}

fn ensure_app_data_dir(state: &SdkSharedState, app_id: &str) -> Result<PathBuf, RpcError> {
    let dir = app_data_dir(state, app_id);
    fs::create_dir_all(&dir)
        .map_err(|_| RpcError::new(-32020, "IO_ERROR", "Could not create isolated app data dir"))?;
    restrict_dir_0700(&dir);
    Ok(dir)
}

pub(super) fn ensure_app_files_dir(state: &SdkSharedState, app_id: &str) -> Result<PathBuf, RpcError> {
    let dir = ensure_app_data_dir(state, app_id)?.join("files");
    fs::create_dir_all(&dir)
        .map_err(|_| RpcError::new(-32020, "IO_ERROR", "Could not create isolated app files dir"))?;
    restrict_dir_0700(&dir);
    Ok(dir)
}

pub(super) fn resolve_confined_path(root: &Path, relative: &str, allow_empty: bool) -> Result<PathBuf, RpcError> {
    let trimmed = relative.trim();
    if trimmed.is_empty() {
        if allow_empty {
            return Ok(root.to_path_buf());
        }
        return Err(RpcError::new(-32602, "INVALID_PARAMS", "path cannot be empty"));
    }
    if trimmed.starts_with('/') || trimmed.contains('\\') || trimmed.contains(':') {
        return Err(RpcError::new(-32022, "PATH_DENIED", "Only relative paths inside app-data are allowed"));
    }
    let rel_path = Path::new(trimmed);
    if rel_path
        .components()
        .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err(RpcError::new(-32022, "PATH_DENIED", "Path traversal is not permitted"));
    }
    let candidate = root.join(rel_path);
    // Walk existing ancestors to ensure no intermediate symlink escapes root.
    let canonical_root = root
        .canonicalize()
        .map_err(|_| RpcError::new(-32020, "IO_ERROR", "App files root unavailable"))?;
    let mut probe = candidate.as_path();
    while !probe.exists() {
        let Some(parent) = probe.parent() else { break };
        probe = parent;
    }
    if let Ok(canon_ancestor) = probe.canonicalize()
        && !canon_ancestor.starts_with(&canonical_root)
    {
        return Err(RpcError::new(-32022, "PATH_DENIED", "Resolved path escapes app data directory"));
    }
    Ok(candidate)
}

fn read_app_kv(state: &SdkSharedState, app_id: &str) -> Result<BTreeMap<String, Value>, RpcError> {
    let path = app_data_dir(state, app_id).join("kv.json");
    let Ok(bytes) = fs::read(path) else {
        return Ok(BTreeMap::new());
    };
    serde_json::from_slice(&bytes)
        .map_err(|_| RpcError::new(-32020, "STORAGE_CORRUPT", "App storage file is invalid JSON"))
}

fn write_app_kv(
    state: &SdkSharedState,
    app_id: &str,
    kv: &BTreeMap<String, Value>,
) -> Result<(), RpcError> {
    let dir = ensure_app_data_dir(state, app_id)?;
    let val = serde_json::to_value(kv)
        .map_err(|_| RpcError::new(-32603, "HOST_INTERNAL", "Could not serialize storage"))?;
    atomic_write_json(&dir.join("kv.json"), &val, MAX_KV_BYTES)
}

fn atomic_write_json(path: &Path, value: &Value, max_bytes: usize) -> Result<(), RpcError> {
    let bytes = serde_json::to_vec_pretty(value)
        .map_err(|_| RpcError::new(-32603, "HOST_INTERNAL", "Could not serialize JSON"))?;
    if bytes.len() > max_bytes {
        return Err(RpcError::new(-32023, "STORAGE_QUOTA", "App storage exceeds quota"));
    }
    let tmp = path.with_extension(format!("tmp.{}", random_hex(6)));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .map_err(|_| RpcError::new(-32020, "IO_ERROR", "Could not open storage temp file"))?;
    file.write_all(&bytes)
        .and_then(|()| file.sync_all())
        .map_err(|_| RpcError::new(-32020, "IO_ERROR", "Could not flush storage file"))?;
    drop(file);
    restrict_file_0600(&tmp);
    fs::rename(&tmp, path).map_err(|_| {
        let _ = fs::remove_file(&tmp);
        RpcError::new(-32020, "IO_ERROR", "Could not commit storage file")
    })
}

fn host_secret_seed(data_root: &Path) -> Result<[u8; 32], RpcError> {
    let key_path = data_root.join("platform").join("sdk-secrets.key");
    if let Ok(bytes) = fs::read(&key_path)
        && bytes.len() == 32
    {
        let mut seed = [0u8; 32];
        seed.copy_from_slice(&bytes);
        return Ok(seed);
    }
    if let Some(parent) = key_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|_| RpcError::new(-32020, "IO_ERROR", "Could not create platform directory"))?;
        restrict_dir_0700(parent);
    }
    let mut seed = [0u8; 32];
    OsRng.fill_bytes(&mut seed);
    let tmp = key_path.with_extension(format!("tmp.{}", random_hex(6)));
    fs::write(&tmp, seed)
        .map_err(|_| RpcError::new(-32020, "IO_ERROR", "Could not write secret seed"))?;
    restrict_file_0600(&tmp);
    fs::rename(&tmp, &key_path).map_err(|_| {
        let _ = fs::remove_file(&tmp);
        RpcError::new(-32020, "IO_ERROR", "Could not commit secret seed")
    })?;
    Ok(seed)
}

fn derive_app_secret_key(
    data_root: &Path,
    account_id: &str,
    app_id: &str,
    key_name: &str,
) -> Result<[u8; 32], RpcError> {
    let seed = host_secret_seed(data_root)?;
    let hk = Hkdf::<Sha256>::new(Some(b"mipo-maps-v3-app-secrets"), &seed);
    let info = format!("acct:{account_id}\0app:{app_id}\0key:{key_name}");
    let mut okm = [0u8; 32];
    hk.expand(info.as_bytes(), &mut okm)
        .map_err(|_| RpcError::new(-32603, "CRYPTO_ERROR", "Could not derive app secret key"))?;
    Ok(okm)
}

fn seal_app_secret(
    state: &SdkSharedState,
    app_id: &str,
    key_name: &str,
    plaintext: &str,
) -> Result<String, RpcError> {
    let scope = app_storage_scope_segment(state, app_id);
    let key = derive_app_secret_key(&state.data_root, &scope, app_id, key_name)?;
    let cipher = Aes256Gcm::new_from_slice(&key)
        .map_err(|_| RpcError::new(-32603, "CRYPTO_ERROR", "Cipher init failed"))?;
    let mut nonce_bytes = [0u8; 12];
    OsRng.fill_bytes(&mut nonce_bytes);
    let ct = cipher
        .encrypt(Nonce::from_slice(&nonce_bytes), plaintext.as_bytes())
        .map_err(|_| RpcError::new(-32603, "CRYPTO_ERROR", "Secret encryption failed"))?;
    let mut combined = Vec::with_capacity(12 + ct.len());
    combined.extend_from_slice(&nonce_bytes);
    combined.extend_from_slice(&ct);
    Ok(format!("sec1:{}", B64.encode(combined)))
}

fn open_app_secret(
    state: &SdkSharedState,
    app_id: &str,
    key_name: &str,
    sealed: &str,
) -> Result<String, RpcError> {
    let encoded = sealed
        .strip_prefix("sec1:")
        .ok_or_else(|| RpcError::new(-32020, "CRYPTO_ERROR", "Malformed secret entry"))?;
    let raw = B64
        .decode(encoded)
        .map_err(|_| RpcError::new(-32020, "CRYPTO_ERROR", "Malformed secret base64"))?;
    if raw.len() < 13 {
        return Err(RpcError::new(-32020, "CRYPTO_ERROR", "Truncated secret entry"));
    }
    let scope = app_storage_scope_segment(state, app_id);
    let try_open = |scope_key: &str| -> Result<Vec<u8>, RpcError> {
        let key = derive_app_secret_key(&state.data_root, scope_key, app_id, key_name)?;
        let cipher = Aes256Gcm::new_from_slice(&key)
            .map_err(|_| RpcError::new(-32603, "CRYPTO_ERROR", "Cipher init failed"))?;
        cipher
            .decrypt(Nonce::from_slice(&raw[..12]), &raw[12..])
            .map_err(|_| RpcError::new(-32020, "CRYPTO_ERROR", "Secret decryption failed"))
    };
    let pt = match try_open(&scope) {
        Ok(plain) => plain,
        Err(err) if scope == "shared" => try_open("local").map_err(|_| err)?,
        Err(err) => return Err(err),
    };
    String::from_utf8(pt)
        .map_err(|_| RpcError::new(-32020, "CRYPTO_ERROR", "Secret is not UTF-8"))
}

fn read_app_secrets_raw(
    state: &SdkSharedState,
    app_id: &str,
) -> Result<BTreeMap<String, String>, RpcError> {
    let path = app_data_dir(state, app_id).join("secrets.enc.json");
    let Ok(bytes) = fs::read(path) else {
        return Ok(BTreeMap::new());
    };
    serde_json::from_slice(&bytes)
        .map_err(|_| RpcError::new(-32020, "STORAGE_CORRUPT", "Secrets file is invalid JSON"))
}

fn write_app_secrets_raw(
    state: &SdkSharedState,
    app_id: &str,
    map: &BTreeMap<String, String>,
) -> Result<(), RpcError> {
    let dir = ensure_app_data_dir(state, app_id)?;
    let val = serde_json::to_value(map)
        .map_err(|_| RpcError::new(-32603, "HOST_INTERNAL", "Could not serialize secrets"))?;
    atomic_write_json(&dir.join("secrets.enc.json"), &val, MAX_KV_BYTES)
}

fn handle_memory_tool(
    state: &SdkSharedState,
    app_id: &str,
    grant: &AppGrant,
    tool: &str,
    params: &Value,
    is_write: bool,
) -> Result<Value, RpcError> {
    let mut args = params.clone();
    if is_write && tool == "memory.save" && let Some(obj) = args.as_object_mut() {
        // Normalize friendly SDK field aliases: content -> body, type -> kind
        if !obj.contains_key("body")
            && let Some(content) = obj.get("content").cloned()
        {
            obj.insert("body".to_owned(), content);
        }
        if !obj.contains_key("kind")
            && let Some(kind) = obj.get("type").cloned()
        {
            obj.insert("kind".to_owned(), kind);
        }
        if !obj.contains_key("title")
            && let Some(body) = obj.get("body").and_then(Value::as_str)
        {
            let auto_title: String = body.chars().take(60).collect();
            obj.insert("title".to_owned(), json!(auto_title));
        }
    }

    // Enforce write scopes when memory_scopes are configured
    if is_write {
        let project = args.get("project").and_then(Value::as_str).unwrap_or("");
        let kind = args.get("kind").and_then(Value::as_str).unwrap_or("fact");
        if !grant.memory_scopes.allows_record(project, kind) {
            return Err(RpcError::permission_denied("memory.scope"));
        }
    }

    let local_ctx = state
        .client
        .lock()
        .ok()
        .and_then(|mut guard| guard.sync_context().ok());
    let (server, account_id, device_id) = match local_ctx {
        Some(ctx) => (ctx.server, ctx.account_id, ctx.device_id),
        None => (
            "local://standalone".to_owned(),
            current_account_key(&state.client),
            "local-device".to_owned(),
        ),
    };

    let raw_result = if cfg!(test) {
        match sync::local_mcp::execute_local_memory_tool(
            &state.vault,
            &server,
            &account_id,
            &device_id,
            app_id,
            tool,
            &args,
            true,
        ) {
            Ok(Some(local_res)) => local_res,
            Err(local_err) => return Err(RpcError::new(-32010, &local_err.code, local_err.message)),
            Ok(None) => {
                let mut guard = state
                    .client
                    .lock()
                    .map_err(|_| RpcError::new(-32603, "HOST_INTERNAL", "Client lock poisoned"))?;
                guard
                    .call_tool(tool, args)
                    .map_err(|e| RpcError::new(-32010, &e.code, e.message))?
            }
        }
    } else {
        let remote_res = {
            let mut guard = state
                .client
                .lock()
                .map_err(|_| RpcError::new(-32603, "HOST_INTERNAL", "Client lock poisoned"))?;
            guard.call_tool(tool, args.clone())
        };
        match remote_res {
            Ok(val) => val,
            Err(e) if e.code == "NETWORK_ERROR" || e.code == "MEMORY_SIGN_IN_REQUIRED" => {
                match sync::local_mcp::execute_local_memory_tool(
                    &state.vault,
                    &server,
                    &account_id,
                    &device_id,
                    app_id,
                    tool,
                    &args,
                    true,
                ) {
                    Ok(Some(local_res)) => local_res,
                    Err(local_err) => {
                        return Err(RpcError::new(-32010, &local_err.code, local_err.message));
                    }
                    Ok(None) => return Err(RpcError::new(-32010, &e.code, e.message)),
                }
            }
            Err(e) => return Err(RpcError::new(-32010, &e.code, e.message)),
        }
    };

    if is_write && let Ok(mut bus) = state.events.lock() {
        bus.publish(
            "memory.changed",
            app_id,
            json!({ "tool": tool, "appId": app_id }),
        );
    }

    Ok(filter_memory_result_by_scopes(raw_result, &grant.memory_scopes))
}

fn filter_memory_result_by_scopes(
    mut value: Value,
    scopes: &grants::MemoryScopes,
) -> Value {
    if scopes.projects.is_empty() && scopes.kinds.is_empty() {
        return value;
    }
    let matches = |item: &Value| -> bool {
        let project = item.get("project").and_then(Value::as_str).unwrap_or("");
        let kind = item.get("kind").and_then(Value::as_str).unwrap_or("");
        scopes.allows_record(project, kind)
    };
    for array_key in ["records", "results", "items", "memories"] {
        if let Some(arr) = value.get_mut(array_key).and_then(Value::as_array_mut) {
            arr.retain(|item| matches(item));
        }
    }
    if let Some(rec) = value.get("record")
        && rec.is_object()
        && !matches(rec)
    {
        return json!({ "found": false, "record": Value::Null, "filteredByScope": true });
    }
    value
}
