//! Official Rust SDK for MIPO App Platform Specification v3 (MAPS v3).
//!
//! Connects to MIPO Security Host over JSON-RPC 2.0 NDJSON on a local
//! Unix Domain Socket (macOS/Linux) or Named Pipe (Windows).
//!
//! Apps with `requires_mipo: false` can call [`MipoClient::try_connect_from_env`]
//! and continue running offline when MIPO is not running.

use serde_json::{Value, json};
use std::collections::VecDeque;
use std::fmt;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Debug)]
pub struct SdkError {
    pub code: i64,
    pub error_code: String,
    pub message: String,
}

impl SdkError {
    fn transport(msg: impl Into<String>) -> Self {
        Self {
            code: -32099,
            error_code: "TRANSPORT_ERROR".to_owned(),
            message: msg.into(),
        }
    }
}

impl fmt::Display for SdkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({}): {}", self.error_code, self.code, self.message)
    }
}

impl std::error::Error for SdkError {}

pub struct MipoClient {
    reader: BufReader<Box<dyn Read + Send>>,
    writer: Box<dyn Write + Send>,
    next_id: AtomicU64,
    app_id: String,
    queued_events: VecDeque<Value>,
}

/// Discover the active MIPO SDK endpoint from `MIPO_SDK_ENDPOINT` or `<data_root>/platform/sdk-endpoint.json`.
pub fn discover_endpoint() -> Option<String> {
    if let Ok(env_ep) = std::env::var("MIPO_SDK_ENDPOINT")
        && !env_ep.trim().is_empty()
    {
        return Some(env_ep.trim().to_owned());
    }
    let data_root = if let Ok(raw) = std::env::var("MIPO_DATA_ROOT")
        && !raw.trim().is_empty()
    {
        PathBuf::from(raw.trim())
    } else {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        if cfg!(target_os = "macos") {
            home.join("Library/Application Support/MIPO/MIPO AI Automation Platform")
        } else if cfg!(target_os = "windows") {
            std::env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join("AppData/Local"))
                .join("MIPO")
                .join("MIPO AI Automation Platform")
        } else {
            std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(".local/share"))
                .join("MIPO")
                .join("MIPO AI Automation Platform")
        }
    };
    let bytes = std::fs::read(data_root.join("platform").join("sdk-endpoint.json")).ok()?;
    let doc: Value = serde_json::from_slice(&bytes).ok()?;
    doc.get("endpoint")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

impl MipoClient {
    /// Connect to an explicit Unix Domain Socket path or Windows Named Pipe and perform `mipo.auth.handshake`.
    pub fn connect(endpoint: &str, app_id: &str, token: &str) -> Result<Self, SdkError> {
        #[cfg(unix)]
        let (reader, writer): (Box<dyn Read + Send>, Box<dyn Write + Send>) = {
            let stream = std::os::unix::net::UnixStream::connect(endpoint)
                .map_err(|e| SdkError::transport(format!("Unix socket connect failed: {e}")))?;
            let writer_stream = stream
                .try_clone()
                .map_err(|e| SdkError::transport(format!("Socket clone failed: {e}")))?;
            (Box::new(stream), Box::new(writer_stream))
        };
        #[cfg(windows)]
        let (reader, writer): (Box<dyn Read + Send>, Box<dyn Write + Send>) = {
            let pipe = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(endpoint)
                .map_err(|e| SdkError::transport(format!("Named pipe connect failed: {e}")))?;
            let pipe_w = pipe
                .try_clone()
                .map_err(|e| SdkError::transport(format!("Pipe clone failed: {e}")))?;
            (Box::new(pipe), Box::new(pipe_w))
        };

        let mut client = Self {
            reader: BufReader::new(reader),
            writer,
            next_id: AtomicU64::new(1),
            app_id: app_id.to_owned(),
            queued_events: VecDeque::new(),
        };
        let _ = client.call(
            "mipo.auth.handshake",
            json!({ "app_id": app_id, "token": token }),
        )?;
        Ok(client)
    }

    /// Connect using standard MAPS v3 environment variables (`MIPO_SDK_ENDPOINT`, `MIPO_APP_ID`, `MIPO_SDK_TOKEN`).
    /// Returns `Ok(None)` cleanly when MIPO is not running so standalone apps continue offline.
    pub fn try_connect_from_env() -> Result<Option<Self>, SdkError> {
        let Some(endpoint) = discover_endpoint() else {
            return Ok(None);
        };
        let app_id = std::env::var("MIPO_APP_ID").unwrap_or_default();
        let token = std::env::var("MIPO_SDK_TOKEN").unwrap_or_default();
        if app_id.trim().is_empty() || token.trim().is_empty() {
            return Ok(None);
        }
        match Self::connect(&endpoint, app_id.trim(), token.trim()) {
            Ok(client) => Ok(Some(client)),
            Err(err) if err.error_code == "TRANSPORT_ERROR" => Ok(None),
            Err(err) => Err(err),
        }
    }

    pub fn app_id(&self) -> &str {
        &self.app_id
    }

    pub fn call(&mut self, method: &str, params: Value) -> Result<Value, SdkError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let req = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        });
        let encoded = serde_json::to_string(&req)
            .map_err(|e| SdkError::transport(format!("Serialize failed: {e}")))?;
        writeln!(self.writer, "{encoded}")
            .and_then(|()| self.writer.flush())
            .map_err(|e| SdkError::transport(format!("Write failed: {e}")))?;

        let mut line = String::new();
        loop {
            line.clear();
            let n = self
                .reader
                .read_line(&mut line)
                .map_err(|e| SdkError::transport(format!("Read failed: {e}")))?;
            if n == 0 {
                return Err(SdkError::transport("SDK connection closed by host"));
            }
            let frame: Value = serde_json::from_str(line.trim())
                .map_err(|e| SdkError::transport(format!("Invalid JSON-RPC frame: {e}")))?;
            if frame.get("method").and_then(Value::as_str) == Some("mipo.event")
                && frame.get("id").is_none()
            {
                self.queued_events.push_back(frame);
                continue;
            }
            if frame.get("id").and_then(Value::as_u64) != Some(id) {
                continue;
            }
            if let Some(err) = frame.get("error").filter(|v| !v.is_null()) {
                return Err(SdkError {
                    code: err["code"].as_i64().unwrap_or(-32603),
                    error_code: err["data"]["errorCode"]
                        .as_str()
                        .unwrap_or("RPC_ERROR")
                        .to_owned(),
                    message: err["message"]
                        .as_str()
                        .unwrap_or("Unknown SDK error")
                        .to_owned(),
                });
            }
            return Ok(frame.get("result").cloned().unwrap_or(Value::Null));
        }
    }

    pub fn next_event(&mut self) -> Result<Value, SdkError> {
        if let Some(ev) = self.queued_events.pop_front() {
            return Ok(ev);
        }
        let mut line = String::new();
        let n = self
            .reader
            .read_line(&mut line)
            .map_err(|e| SdkError::transport(format!("Read event failed: {e}")))?;
        if n == 0 {
            return Err(SdkError::transport("SDK connection closed"));
        }
        serde_json::from_str(line.trim())
            .map_err(|e| SdkError::transport(format!("Invalid event JSON: {e}")))
    }

    // Namespace accessors
    pub fn auth(&mut self) -> AuthApi<'_> { AuthApi(self) }
    pub fn memory(&mut self) -> MemoryApi<'_> { MemoryApi(self) }
    pub fn agent(&mut self) -> AgentApi<'_> { AgentApi(self) }
    pub fn skills(&mut self) -> SkillsApi<'_> { SkillsApi(self) }
    pub fn mcp(&mut self) -> McpApi<'_> { McpApi(self) }
    pub fn storage(&mut self) -> StorageApi<'_> { StorageApi(self) }
    pub fn sync(&mut self) -> SyncApi<'_> { SyncApi(self) }
    pub fn files(&mut self) -> FilesApi<'_> { FilesApi(self) }
    pub fn events(&mut self) -> EventsApi<'_> { EventsApi(self) }
    pub fn notifications(&mut self) -> NotificationsApi<'_> { NotificationsApi(self) }
    pub fn secrets(&mut self) -> SecretsApi<'_> { SecretsApi(self) }
}

pub struct AuthApi<'a>(&'a mut MipoClient);
impl AuthApi<'_> {
    pub fn status(&mut self) -> Result<Value, SdkError> { self.0.call("mipo.auth.status", json!({})) }
    pub fn permissions(&mut self) -> Result<Value, SdkError> { self.0.call("mipo.auth.permissions", json!({})) }
}

pub struct MemoryApi<'a>(&'a mut MipoClient);
impl MemoryApi<'_> {
    pub fn create(&mut self, params: Value) -> Result<Value, SdkError> { self.0.call("mipo.memory.create", params) }
    pub fn search(&mut self, query: &str, limit: usize) -> Result<Value, SdkError> {
        self.0.call("mipo.memory.search", json!({ "query": query, "limit": limit }))
    }
    pub fn recall(&mut self, params: Value) -> Result<Value, SdkError> { self.0.call("mipo.memory.recall", params) }
    pub fn get(&mut self, id: &str) -> Result<Value, SdkError> { self.0.call("mipo.memory.get", json!({ "id": id })) }
    pub fn list(&mut self, params: Value) -> Result<Value, SdkError> { self.0.call("mipo.memory.list", params) }
    pub fn update(&mut self, params: Value) -> Result<Value, SdkError> { self.0.call("mipo.memory.update", params) }
    pub fn delete(&mut self, id: &str) -> Result<Value, SdkError> { self.0.call("mipo.memory.delete", json!({ "id": id })) }
}

pub struct AgentApi<'a>(&'a mut MipoClient);
impl AgentApi<'_> {
    pub fn list(&mut self) -> Result<Value, SdkError> { self.0.call("mipo.agent.list", json!({})) }
    pub fn invoke(&mut self, agent: &str, prompt: &str, context: Value) -> Result<Value, SdkError> {
        self.0.call("mipo.agent.invoke", json!({ "agent": agent, "prompt": prompt, "context": context }))
    }
}

pub struct SkillsApi<'a>(&'a mut MipoClient);
impl SkillsApi<'_> {
    pub fn list(&mut self) -> Result<Value, SdkError> { self.0.call("mipo.skills.list", json!({})) }
    pub fn search(&mut self, query: &str) -> Result<Value, SdkError> {
        self.0.call("mipo.skills.search", json!({ "query": query }))
    }
    pub fn get(&mut self, name: &str) -> Result<Value, SdkError> {
        self.0.call("mipo.skills.get", json!({ "name": name }))
    }
}

pub struct McpApi<'a>(&'a mut MipoClient);
impl McpApi<'_> {
    pub fn list_tools(&mut self) -> Result<Value, SdkError> { self.0.call("mipo.mcp.list_tools", json!({})) }
    pub fn call_tool(&mut self, name: &str, arguments: Value) -> Result<Value, SdkError> {
        self.0.call("mipo.mcp.call_tool", json!({ "name": name, "arguments": arguments }))
    }
}

pub struct StorageApi<'a>(&'a mut MipoClient);
impl StorageApi<'_> {
    pub fn get(&mut self, key: &str) -> Result<Value, SdkError> { self.0.call("mipo.storage.get", json!({ "key": key })) }
    pub fn set(&mut self, key: &str, value: Value) -> Result<Value, SdkError> {
        self.0.call("mipo.storage.set", json!({ "key": key, "value": value }))
    }
    pub fn delete(&mut self, key: &str) -> Result<Value, SdkError> { self.0.call("mipo.storage.delete", json!({ "key": key })) }
    pub fn list(&mut self, prefix: &str) -> Result<Value, SdkError> { self.0.call("mipo.storage.list", json!({ "prefix": prefix })) }
}

pub struct SyncApi<'a>(&'a mut MipoClient);
impl SyncApi<'_> {
    pub fn status(&mut self) -> Result<Value, SdkError> { self.0.call("mipo.sync.status", json!({})) }
    pub fn trigger(&mut self) -> Result<Value, SdkError> { self.0.call("mipo.sync.trigger", json!({})) }
    pub fn push_state(&mut self, state: Value) -> Result<Value, SdkError> {
        self.0.call("mipo.sync.push_state", json!({ "state": state }))
    }
    pub fn pull_state(&mut self) -> Result<Value, SdkError> { self.0.call("mipo.sync.pull_state", json!({})) }
}

pub struct FilesApi<'a>(&'a mut MipoClient);
impl FilesApi<'_> {
    pub fn data_dir(&mut self) -> Result<Value, SdkError> { self.0.call("mipo.files.data_dir", json!({})) }
    pub fn list(&mut self, path: &str) -> Result<Value, SdkError> { self.0.call("mipo.files.list", json!({ "path": path })) }
    pub fn read(&mut self, path: &str) -> Result<Value, SdkError> { self.0.call("mipo.files.read", json!({ "path": path })) }
    pub fn write(&mut self, path: &str, content: &str) -> Result<Value, SdkError> {
        self.0.call("mipo.files.write", json!({ "path": path, "content": content }))
    }
    pub fn delete(&mut self, path: &str) -> Result<Value, SdkError> { self.0.call("mipo.files.delete", json!({ "path": path })) }
}

pub struct EventsApi<'a>(&'a mut MipoClient);
impl EventsApi<'_> {
    pub fn subscribe(&mut self, topic: &str) -> Result<Value, SdkError> {
        self.0.call("mipo.events.subscribe", json!({ "topic": topic }))
    }
    pub fn unsubscribe(&mut self, topic: &str) -> Result<Value, SdkError> {
        self.0.call("mipo.events.unsubscribe", json!({ "topic": topic }))
    }
    pub fn publish(&mut self, topic: &str, payload: Value) -> Result<Value, SdkError> {
        self.0.call("mipo.events.publish", json!({ "topic": topic, "payload": payload }))
    }
}

pub struct NotificationsApi<'a>(&'a mut MipoClient);
impl NotificationsApi<'_> {
    pub fn send(&mut self, title: &str, body: &str, level: &str) -> Result<Value, SdkError> {
        self.0.call("mipo.notifications.send", json!({ "title": title, "body": body, "level": level }))
    }
}

pub struct SecretsApi<'a>(&'a mut MipoClient);
impl SecretsApi<'_> {
    pub fn get(&mut self, key: &str) -> Result<Value, SdkError> { self.0.call("mipo.secrets.get", json!({ "key": key })) }
    pub fn set(&mut self, key: &str, value: &str) -> Result<Value, SdkError> {
        self.0.call("mipo.secrets.set", json!({ "key": key, "value": value }))
    }
    pub fn delete(&mut self, key: &str) -> Result<Value, SdkError> { self.0.call("mipo.secrets.delete", json!({ "key": key })) }
    pub fn list(&mut self) -> Result<Value, SdkError> { self.0.call("mipo.secrets.list", json!({})) }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;
    use std::thread;

    #[test]
    fn rust_sdk_round_trips_json_rpc_and_events_over_unix_socket() {
        let sock = std::env::temp_dir().join(format!("mipo-rust-sdk-test-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&sock);
        let listener = UnixListener::bind(&sock).unwrap();
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap() > 0 {
                let req: Value = serde_json::from_str(line.trim()).unwrap();
                let id = req["id"].clone();
                let method = req["method"].as_str().unwrap_or("");
                if method == "mipo.events.publish" {
                    writeln!(stream, "{}", json!({"jsonrpc":"2.0","method":"mipo.event","params":{"topic":"demo","payload":{"v":1}}})).unwrap();
                }
                let resp = match method {
                    "mipo.auth.handshake" => json!({"jsonrpc":"2.0","id":id,"result":{"ok":true,"appId":req["params"]["app_id"]}}),
                    "mipo.memory.create" => json!({"jsonrpc":"2.0","id":id,"result":{"id":"mem-1","source":"local"}}),
                    "mipo.storage.set" => json!({"jsonrpc":"2.0","id":id,"result":{"ok":true}}),
                    "mipo.events.publish" => json!({"jsonrpc":"2.0","id":id,"result":{"ok":true,"delivered":1}}),
                    _ => json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"not found","data":{"errorCode":"METHOD_NOT_FOUND"}}}),
                };
                writeln!(stream, "{resp}").unwrap();
                stream.flush().unwrap();
                line.clear();
            }
        });

        let mut client = MipoClient::connect(sock.to_str().unwrap(), "com.mipo.concat", "t".repeat(32).as_str()).unwrap();
        let mem = client.memory().create(json!({"type":"preference","content":"1080p"})).unwrap();
        assert_eq!(mem["id"], "mem-1");
        assert_eq!(client.storage().set("fps", json!(60)).unwrap()["ok"], true);
        assert_eq!(client.events().publish("demo", json!({"v":1})).unwrap()["delivered"], 1);
        let ev = client.next_event().unwrap();
        assert_eq!(ev["params"]["topic"], "demo");
        drop(client);
        let _ = handle.join();
        let _ = std::fs::remove_file(&sock);
    }
}
