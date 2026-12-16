//! MAPS v4 Platform SDK v2 Generic Primitives:
//! - `mipo.process.{which,spawn,write,kill,list}` (`process.spawn`)
//! - `mipo.net.{request,download,tcp_probe}` (`network.access`)
//! - `mipo.files.{grant_dir,read_granted,write_granted,list_granted}` (`files.user_selected`)
//! - `mipo.mcp.register_tools` & bidirectional `mipo.app.invoke` / `mipo.app.invoke.reply` (`mcp.register_tools`)

use super::grants::{now_ms, random_hex, restrict_dir_0700, restrict_file_0600};
use super::handlers::{EventBus, RpcError, SdkSharedState, ensure_app_files_dir, resolve_confined_path};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

const MAX_CHILDREN_PER_APP: usize = 16;
const MAX_STREAM_CHUNK_BYTES: usize = 16 * 1024;
const MAX_NET_RESPONSE_BYTES: usize = 10 * 1024 * 1024;
const MAX_NET_DOWNLOAD_BYTES: usize = 100 * 1024 * 1024;
const MAX_GRANTED_FILE_BYTES: usize = 10 * 1024 * 1024;

// ---------------------------------------------------------------------------
// 1. mipo.process.* (No shell injection, streaming events, auto-reap on disconnect)
// ---------------------------------------------------------------------------

struct ManagedChild {
    app_id: String,
    subscriber_id: u64,
    program: String,
    pid: u32,
    started_at: u128,
    stdin: Option<ChildStdin>,
    child: Arc<Mutex<Child>>,
}

#[derive(Default)]
pub struct ProcessManager {
    children: Mutex<HashMap<String, ManagedChild>>,
}

impl ProcessManager {
    pub fn which(&self, params: &Value) -> Result<Value, RpcError> {
        let program = params
            .get("program")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.contains('\0'))
            .ok_or_else(|| RpcError::new(-32602, "INVALID_PARAMS", "program is required"))?;
        match find_executable(program) {
            Some(path) => Ok(json!({
                "found": true,
                "program": program,
                "path": path.to_string_lossy(),
            })),
            None => Ok(json!({
                "found": false,
                "program": program,
                "path": Value::Null,
            })),
        }
    }

    pub fn spawn(
        self: &Arc<Self>,
        app_id: &str,
        subscriber_id: u64,
        params: &Value,
        events: Arc<Mutex<EventBus>>,
    ) -> Result<Value, RpcError> {
        let program = params
            .get("program")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.contains('\0'))
            .ok_or_else(|| RpcError::new(-32602, "INVALID_PARAMS", "program is required"))?;

        let mut args = Vec::new();
        if let Some(arr) = params.get("args").and_then(Value::as_array) {
            for item in arr {
                let s = item.as_str().ok_or_else(|| {
                    RpcError::new(-32602, "INVALID_PARAMS", "args must be an array of strings")
                })?;
                if s.contains('\0') {
                    return Err(RpcError::new(-32602, "INVALID_PARAMS", "args must not contain NUL bytes"));
                }
                args.push(s.to_owned());
            }
        }

        let cwd = params
            .get("cwd")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if let Some(dir) = cwd
            && !Path::new(dir).is_dir()
        {
            return Err(RpcError::new(-32602, "INVALID_PARAMS", "cwd directory does not exist"));
        }

        let stdin_pipe = params
            .get("stdinPipe")
            .or_else(|| params.get("stdin_pipe"))
            .and_then(Value::as_bool)
            .unwrap_or(false);

        {
            let guard = self
                .children
                .lock()
                .map_err(|_| RpcError::new(-32603, "HOST_INTERNAL", "Process manager lock poisoned"))?;
            let active_for_app = guard.values().filter(|c| c.app_id == app_id).count();
            if active_for_app >= MAX_CHILDREN_PER_APP {
                return Err(RpcError::new(
                    -32030,
                    "PROCESS_LIMIT_EXCEEDED",
                    format!("App {app_id} reached max concurrent child process limit ({MAX_CHILDREN_PER_APP})"),
                ));
            }
        }

        let resolved = find_executable(program).unwrap_or_else(|| PathBuf::from(program));
        let mut cmd = Command::new(&resolved);
        cmd.args(&args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .stdin(if stdin_pipe { Stdio::piped() } else { Stdio::null() });
        if let Some(dir) = cwd {
            cmd.current_dir(dir);
        }
        if let Some(env_map) = params.get("env").and_then(Value::as_object) {
            for (k, v) in env_map {
                if k.trim().is_empty() || k.contains('\0') || k.contains('=') {
                    continue;
                }
                if let Some(vs) = v.as_str()
                    && !vs.contains('\0')
                {
                    cmd.env(k, vs);
                }
            }
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = cmd
            .spawn()
            .map_err(|e| RpcError::new(-32031, "PROCESS_SPAWN_FAILED", format!("Spawn failed: {e}")))?;
        let pid = child.id();
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let stdin = child.stdin.take();
        let proc_id = format!("proc-{}", random_hex(8));
        let child_arc = Arc::new(Mutex::new(child));

        {
            let mut guard = self
                .children
                .lock()
                .map_err(|_| RpcError::new(-32603, "HOST_INTERNAL", "Process manager lock poisoned"))?;
            guard.insert(
                proc_id.clone(),
                ManagedChild {
                    app_id: app_id.to_owned(),
                    subscriber_id,
                    program: program.to_owned(),
                    pid,
                    started_at: now_ms(),
                    stdin,
                    child: child_arc.clone(),
                },
            );
        }

        if let Some(out) = stdout {
            spawn_stream_reader(
                out,
                "process.stdout",
                proc_id.clone(),
                app_id.to_owned(),
                subscriber_id,
                events.clone(),
            );
        }
        if let Some(err) = stderr {
            spawn_stream_reader(
                err,
                "process.stderr",
                proc_id.clone(),
                app_id.to_owned(),
                subscriber_id,
                events.clone(),
            );
        }

        // Waiter thread reaps the process and notifies the owning subscriber.
        let mgr = self.clone();
        let proc_id_w = proc_id.clone();
        let app_id_w = app_id.to_owned();
        let _ = thread::Builder::new()
            .name(format!("mipo-proc-wait-{pid}"))
            .spawn(move || {
                let mut exit_code: Option<i32> = None;
                let mut success = false;
                loop {
                    let poll = {
                        let Ok(mut ch) = child_arc.lock() else { break };
                        ch.try_wait()
                    };
                    match poll {
                        Ok(Some(status)) => {
                            exit_code = status.code();
                            success = status.success();
                            break;
                        }
                        Ok(None) => thread::sleep(Duration::from_millis(25)),
                        Err(_) => break,
                    }
                }
                if let Ok(mut guard) = mgr.children.lock() {
                    guard.remove(&proc_id_w);
                }
                emit_private_event(
                    &events,
                    subscriber_id,
                    "process.exit",
                    &app_id_w,
                    json!({
                        "procId": proc_id_w,
                        "appId": app_id_w,
                        "pid": pid,
                        "exitCode": exit_code,
                        "success": success,
                    }),
                );
            });

        Ok(json!({
            "ok": true,
            "procId": proc_id,
            "pid": pid,
            "program": program,
            "stdinPipe": stdin_pipe,
        }))
    }

    pub fn write(&self, app_id: &str, params: &Value) -> Result<Value, RpcError> {
        let proc_id = params
            .get("procId")
            .or_else(|| params.get("proc_id"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| RpcError::new(-32602, "INVALID_PARAMS", "procId is required"))?;
        let data = params.get("data").and_then(Value::as_str).unwrap_or("");
        let encoding = params.get("encoding").and_then(Value::as_str).unwrap_or("utf8");
        let eof = params.get("eof").and_then(Value::as_bool).unwrap_or(false);
        let bytes = if encoding == "base64" {
            B64.decode(data)
                .map_err(|_| RpcError::new(-32602, "INVALID_PARAMS", "Invalid base64 data"))?
        } else {
            data.as_bytes().to_vec()
        };

        let mut guard = self
            .children
            .lock()
            .map_err(|_| RpcError::new(-32603, "HOST_INTERNAL", "Process manager lock poisoned"))?;
        let entry = guard
            .get_mut(proc_id)
            .filter(|c| c.app_id == app_id)
            .ok_or_else(|| RpcError::new(-32032, "PROCESS_NOT_FOUND", "Child process not found"))?;
        let Some(stdin) = entry.stdin.as_mut() else {
            return Err(RpcError::new(-32033, "STDIN_CLOSED", "Process stdin pipe is not open"));
        };
        if !bytes.is_empty() {
            stdin
                .write_all(&bytes)
                .and_then(|()| stdin.flush())
                .map_err(|e| RpcError::new(-32020, "IO_ERROR", format!("stdin write failed: {e}")))?;
        }
        if eof {
            entry.stdin = None;
        }
        Ok(json!({ "ok": true, "procId": proc_id, "bytes": bytes.len(), "eof": eof }))
    }

    pub fn kill(&self, app_id: &str, params: &Value) -> Result<Value, RpcError> {
        let proc_id = params
            .get("procId")
            .or_else(|| params.get("proc_id"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| RpcError::new(-32602, "INVALID_PARAMS", "procId is required"))?;
        let removed = {
            let mut guard = self
                .children
                .lock()
                .map_err(|_| RpcError::new(-32603, "HOST_INTERNAL", "Process manager lock poisoned"))?;
            if guard.get(proc_id).map(|c| c.app_id.as_str()) == Some(app_id) {
                guard.remove(proc_id)
            } else {
                None
            }
        };
        let Some(mut entry) = removed else {
            return Ok(json!({ "ok": true, "procId": proc_id, "killed": false }));
        };
        entry.stdin = None;
        if let Ok(mut ch) = entry.child.lock() {
            let _ = ch.kill();
            let _ = ch.wait();
        }
        Ok(json!({ "ok": true, "procId": proc_id, "killed": true }))
    }

    pub fn list(&self, app_id: &str) -> Result<Value, RpcError> {
        let guard = self
            .children
            .lock()
            .map_err(|_| RpcError::new(-32603, "HOST_INTERNAL", "Process manager lock poisoned"))?;
        let mut items: Vec<Value> = guard
            .iter()
            .filter(|(_, c)| c.app_id == app_id)
            .map(|(id, c)| {
                json!({
                    "procId": id,
                    "pid": c.pid,
                    "program": c.program,
                    "startedAt": c.started_at,
                    "stdinOpen": c.stdin.is_some(),
                })
            })
            .collect();
        items.sort_by(|a, b| a["procId"].as_str().cmp(&b["procId"].as_str()));
        Ok(json!({ "processes": items, "count": items.len() }))
    }

    pub fn cleanup_subscriber(&self, subscriber_id: u64) {
        let victims: Vec<ManagedChild> = {
            let Ok(mut guard) = self.children.lock() else {
                return;
            };
            let ids: Vec<String> = guard
                .iter()
                .filter(|(_, c)| c.subscriber_id == subscriber_id)
                .map(|(k, _)| k.clone())
                .collect();
            ids.into_iter().filter_map(|id| guard.remove(&id)).collect()
        };
        for mut entry in victims {
            entry.stdin = None;
            if let Ok(mut ch) = entry.child.lock() {
                let _ = ch.kill();
                let _ = ch.wait();
            }
        }
    }

    pub fn kill_all(&self) {
        let victims: Vec<ManagedChild> = {
            let Ok(mut guard) = self.children.lock() else {
                return;
            };
            guard.drain().map(|(_, v)| v).collect()
        };
        for mut entry in victims {
            entry.stdin = None;
            if let Ok(mut ch) = entry.child.lock() {
                let _ = ch.kill();
                let _ = ch.wait();
            }
        }
    }
}

fn spawn_stream_reader<R: Read + Send + 'static>(
    mut reader: R,
    topic: &'static str,
    proc_id: String,
    app_id: String,
    subscriber_id: u64,
    events: Arc<Mutex<EventBus>>,
) {
    let _ = thread::Builder::new()
        .name(format!("mipo-proc-io-{topic}"))
        .spawn(move || {
            let mut buf = vec![0u8; MAX_STREAM_CHUNK_BYTES];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let slice = &buf[..n];
                        let (encoding, chunk) = match std::str::from_utf8(slice) {
                            Ok(s) => ("utf8", s.to_owned()),
                            Err(_) => ("base64", B64.encode(slice)),
                        };
                        emit_private_event(
                            &events,
                            subscriber_id,
                            topic,
                            &app_id,
                            json!({
                                "procId": proc_id,
                                "appId": app_id,
                                "encoding": encoding,
                                "chunk": chunk,
                                "bytes": n,
                            }),
                        );
                    }
                }
            }
        });
}

fn emit_private_event(
    events: &Arc<Mutex<EventBus>>,
    subscriber_id: u64,
    topic: &str,
    source_app: &str,
    payload: Value,
) {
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
    if let Ok(mut bus) = events.lock() {
        let _ = bus.send_to_subscriber(subscriber_id, frame);
    }
}

fn find_executable(program: &str) -> Option<PathBuf> {
    let path = Path::new(program);
    if path.components().count() > 1 || path.is_absolute() {
        return is_executable_file(path).then(|| path.to_path_buf());
    }
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(program);
        if is_executable_file(&candidate) {
            return Some(candidate);
        }
        #[cfg(windows)]
        {
            for ext in [".exe", ".cmd", ".bat", ".com"] {
                let with_ext = dir.join(format!("{program}{ext}"));
                if is_executable_file(&with_ext) {
                    return Some(with_ext);
                }
            }
        }
    }
    None
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        (meta.permissions().mode() & 0o111) != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

// ---------------------------------------------------------------------------
// 2. mipo.net.{request,download,tcp_probe}
// ---------------------------------------------------------------------------

pub fn handle_net_request(params: &Value) -> Result<Value, RpcError> {
    let url = params
        .get("url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
        .ok_or_else(|| RpcError::new(-32602, "INVALID_PARAMS", "url must start with http:// or https://"))?;
    let method_str = params
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or("GET")
        .trim()
        .to_ascii_uppercase();
    let method = reqwest::Method::from_bytes(method_str.as_bytes())
        .map_err(|_| RpcError::new(-32602, "INVALID_PARAMS", "Unsupported HTTP method"))?;
    let timeout_ms = params
        .get("timeoutMs")
        .or_else(|| params.get("timeout_ms"))
        .and_then(Value::as_u64)
        .unwrap_or(15_000)
        .clamp(500, 60_000);
    let max_bytes = params
        .get("maxBytes")
        .or_else(|| params.get("max_bytes"))
        .and_then(Value::as_u64)
        .unwrap_or(2 * 1024 * 1024)
        .clamp(1, MAX_NET_RESPONSE_BYTES as u64) as usize;
    let follow_redirects = params
        .get("followRedirects")
        .or_else(|| params.get("follow_redirects"))
        .and_then(Value::as_bool)
        .unwrap_or(true);

    let mut builder = reqwest::blocking::Client::builder()
        .timeout(Duration::from_millis(timeout_ms))
        .redirect(if follow_redirects {
            reqwest::redirect::Policy::limited(10)
        } else {
            reqwest::redirect::Policy::none()
        });
    if let Some(proxy_url) = params.get("proxy").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
        let proxy = reqwest::Proxy::all(proxy_url)
            .map_err(|e| RpcError::new(-32602, "INVALID_PARAMS", format!("Invalid proxy URL: {e}")))?;
        builder = builder.proxy(proxy);
    } else {
        builder = builder.no_proxy();
    }
    let client = builder
        .build()
        .map_err(|e| RpcError::new(-32040, "NETWORK_ERROR", format!("HTTP client error: {e}")))?;

    let mut req = client.request(method, url);
    if let Some(headers) = params.get("headers").and_then(Value::as_object) {
        for (k, v) in headers {
            if let Some(vs) = v.as_str() {
                req = req.header(k.as_str(), vs);
            }
        }
    }
    if let Some(body_str) = params.get("body").and_then(Value::as_str) {
        let enc = params
            .get("bodyEncoding")
            .or_else(|| params.get("encoding"))
            .and_then(Value::as_str)
            .unwrap_or("utf8");
        if enc == "base64" {
            let decoded = B64
                .decode(body_str)
                .map_err(|_| RpcError::new(-32602, "INVALID_PARAMS", "Invalid base64 body"))?;
            req = req.body(decoded);
        } else {
            req = req.body(body_str.to_owned());
        }
    }

    let started = Instant::now();
    let mut resp = req
        .send()
        .map_err(|e| RpcError::new(-32040, "NETWORK_ERROR", format!("HTTP request failed: {e}")))?;
    let status = resp.status().as_u16();
    let final_url = resp.url().to_string();
    let mut resp_headers = serde_json::Map::new();
    for (k, v) in resp.headers() {
        if let Ok(vs) = v.to_str() {
            resp_headers.insert(k.as_str().to_owned(), Value::String(vs.to_owned()));
        }
    }
    let mut bytes = Vec::new();
    let mut limited = resp.by_ref().take((max_bytes + 1) as u64);
    limited
        .read_to_end(&mut bytes)
        .map_err(|e| RpcError::new(-32040, "NETWORK_ERROR", format!("Failed to read HTTP body: {e}")))?;
    let truncated = bytes.len() > max_bytes;
    if truncated {
        bytes.truncate(max_bytes);
    }
    let elapsed_ms = started.elapsed().as_millis() as u64;
    let force_b64 = params
        .get("responseEncoding")
        .and_then(Value::as_str)
        == Some("base64");
    let (encoding, body) = if force_b64 {
        ("base64", B64.encode(&bytes))
    } else {
        match String::from_utf8(bytes.clone()) {
            Ok(text) => ("utf8", text),
            Err(_) => ("base64", B64.encode(&bytes)),
        }
    };
    Ok(json!({
        "ok": (200..400).contains(&status),
        "status": status,
        "url": final_url,
        "headers": Value::Object(resp_headers),
        "encoding": encoding,
        "body": body,
        "bytes": bytes.len(),
        "truncated": truncated,
        "elapsedMs": elapsed_ms,
    }))
}

pub fn handle_net_download(
    state: &SdkSharedState,
    app_id: &str,
    params: &Value,
) -> Result<Value, RpcError> {
    let url = params
        .get("url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
        .ok_or_else(|| RpcError::new(-32602, "INVALID_PARAMS", "url must start with http:// or https://"))?;
    let rel_path = params
        .get("path")
        .or_else(|| params.get("dest"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| RpcError::new(-32602, "INVALID_PARAMS", "path is required"))?;

    let root = if let Some(grant_id) = params.get("grantId").or_else(|| params.get("grant_id")).and_then(Value::as_str) {
        let entry = state.granted_dirs.resolve_grant(&state.data_root, app_id, grant_id)?;
        if entry.read_only {
            return Err(RpcError::permission_denied("files.user_selected.write"));
        }
        PathBuf::from(entry.path)
    } else {
        ensure_app_files_dir(state, app_id)?
    };
    let target = resolve_confined_path(&root, rel_path, false)?;
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)
            .map_err(|_| RpcError::new(-32020, "IO_ERROR", "Could not create download directory"))?;
    }
    if let Ok(meta) = fs::symlink_metadata(&target)
        && meta.file_type().is_symlink()
    {
        return Err(RpcError::new(-32022, "PATH_DENIED", "Refusing to download through symlink"));
    }

    let timeout_ms = params
        .get("timeoutMs")
        .or_else(|| params.get("timeout_ms"))
        .and_then(Value::as_u64)
        .unwrap_or(60_000)
        .clamp(1_000, 300_000);
    let max_bytes = params
        .get("maxBytes")
        .or_else(|| params.get("max_bytes"))
        .and_then(Value::as_u64)
        .unwrap_or(MAX_NET_DOWNLOAD_BYTES as u64)
        .clamp(1, MAX_NET_DOWNLOAD_BYTES as u64) as usize;

    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_millis(timeout_ms))
        .no_proxy()
        .build()
        .map_err(|e| RpcError::new(-32040, "NETWORK_ERROR", format!("HTTP client error: {e}")))?;
    let mut req = client.get(url);
    if let Some(headers) = params.get("headers").and_then(Value::as_object) {
        for (k, v) in headers {
            if let Some(vs) = v.as_str() {
                req = req.header(k.as_str(), vs);
            }
        }
    }
    let mut resp = req
        .send()
        .map_err(|e| RpcError::new(-32040, "NETWORK_ERROR", format!("Download failed: {e}")))?;
    let status = resp.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(RpcError::new(-32041, "HTTP_STATUS_ERROR", format!("Download returned HTTP {status}")));
    }

    let tmp = target.with_extension(format!("dl.{}", random_hex(6)));
    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .map_err(|_| RpcError::new(-32020, "IO_ERROR", "Could not create temp download file"))?;
    let mut hasher = Sha256::new();
    let mut total = 0usize;
    let mut buf = [0u8; 32 * 1024];
    loop {
        let n = resp.read(&mut buf).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            RpcError::new(-32040, "NETWORK_ERROR", format!("Download read error: {e}"))
        })?;
        if n == 0 {
            break;
        }
        total += n;
        if total > max_bytes {
            let _ = fs::remove_file(&tmp);
            return Err(RpcError::new(-32023, "FILE_TOO_LARGE", "Download exceeds maxBytes limit"));
        }
        out.write_all(&buf[..n]).map_err(|_| {
            let _ = fs::remove_file(&tmp);
            RpcError::new(-32020, "IO_ERROR", "Could not write download chunk")
        })?;
        hasher.update(&buf[..n]);
    }
    let _ = out.sync_all();
    drop(out);
    fs::rename(&tmp, &target).map_err(|_| {
        let _ = fs::remove_file(&tmp);
        RpcError::new(-32020, "IO_ERROR", "Could not commit downloaded file")
    })?;
    let digest = hasher.finalize();
    let sha256: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    Ok(json!({
        "ok": true,
        "status": status,
        "path": target.to_string_lossy(),
        "bytes": total,
        "sha256": sha256,
    }))
}

pub fn handle_net_tcp_probe(params: &Value) -> Result<Value, RpcError> {
    let host = params
        .get("host")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 253)
        .ok_or_else(|| RpcError::new(-32602, "INVALID_PARAMS", "host is required"))?;
    let port = params
        .get("port")
        .and_then(Value::as_u64)
        .filter(|&p| p >= 1 && p <= 65535)
        .ok_or_else(|| RpcError::new(-32602, "INVALID_PARAMS", "port (1..65535) is required"))?
        as u16;
    let timeout_ms = params
        .get("timeoutMs")
        .or_else(|| params.get("timeout_ms"))
        .and_then(Value::as_u64)
        .unwrap_or(3_000)
        .clamp(100, 15_000);

    let started = Instant::now();
    let addrs = match (host, port).to_socket_addrs() {
        Ok(iter) => iter.collect::<Vec<_>>(),
        Err(e) => {
            return Ok(json!({
                "ok": true,
                "reachable": false,
                "host": host,
                "port": port,
                "elapsedMs": started.elapsed().as_millis() as u64,
                "error": format!("DNS resolution failed: {e}"),
            }));
        }
    };
    let mut last_err = String::from("No resolved addresses");
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, Duration::from_millis(timeout_ms)) {
            Ok(_) => {
                return Ok(json!({
                    "ok": true,
                    "reachable": true,
                    "host": host,
                    "port": port,
                    "resolvedAddr": addr.to_string(),
                    "elapsedMs": started.elapsed().as_millis() as u64,
                }));
            }
            Err(e) => last_err = e.to_string(),
        }
    }
    Ok(json!({
        "ok": true,
        "reachable": false,
        "host": host,
        "port": port,
        "elapsedMs": started.elapsed().as_millis() as u64,
        "error": last_err,
    }))
}

// ---------------------------------------------------------------------------
// 3. mipo.files.{grant_dir,read_granted,write_granted,list_granted}
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct GrantedDirEntry {
    pub id: String,
    pub path: String,
    pub read_only: bool,
    pub granted_at: u128,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
struct GrantedDirsFile {
    #[serde(default)]
    apps: BTreeMap<String, BTreeMap<String, GrantedDirEntry>>,
}

#[derive(Default)]
pub struct GrantedDirsStore {
    lock: Mutex<()>,
}

impl GrantedDirsStore {
    fn store_path(data_root: &Path) -> PathBuf {
        data_root.join("platform").join("granted-dirs.json")
    }

    fn load_unlocked(data_root: &Path) -> GrantedDirsFile {
        fs::read(Self::store_path(data_root))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    fn save_unlocked(data_root: &Path, doc: &GrantedDirsFile) -> Result<(), RpcError> {
        let path = Self::store_path(data_root);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|_| RpcError::new(-32020, "IO_ERROR", "Could not create platform dir"))?;
            restrict_dir_0700(parent);
        }
        let payload = serde_json::to_vec_pretty(doc)
            .map_err(|_| RpcError::new(-32603, "HOST_INTERNAL", "Could not serialize granted dirs"))?;
        let tmp = path.with_extension(format!("tmp.{}", random_hex(6)));
        fs::write(&tmp, &payload)
            .map_err(|_| RpcError::new(-32020, "IO_ERROR", "Could not write granted dirs"))?;
        restrict_file_0600(&tmp);
        fs::rename(&tmp, &path).map_err(|_| {
            let _ = fs::remove_file(&tmp);
            RpcError::new(-32020, "IO_ERROR", "Could not commit granted dirs")
        })
    }

    pub fn grant_dir(&self, data_root: &Path, app_id: &str, params: &Value) -> Result<Value, RpcError> {
        let raw_path = params
            .get("path")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| RpcError::new(-32602, "INVALID_PARAMS", "path is required"))?;
        let read_only = params
            .get("readOnly")
            .or_else(|| params.get("read_only"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let canonical = Path::new(raw_path)
            .canonicalize()
            .map_err(|_| RpcError::new(-32021, "DIR_NOT_FOUND", "Directory does not exist"))?;
        if !canonical.is_dir() {
            return Err(RpcError::new(-32602, "INVALID_PARAMS", "path must be a directory"));
        }
        // Refuse granting filesystem root directly (e.g., "/" or "C:\").
        if canonical.parent().is_none() {
            return Err(RpcError::new(-32022, "PATH_DENIED", "Refusing to grant filesystem root"));
        }
        let canon_str = canonical.to_string_lossy().into_owned();

        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut doc = Self::load_unlocked(data_root);
        let app_grants = doc.apps.entry(app_id.to_owned()).or_default();
        if let Some(existing) = app_grants.values_mut().find(|e| e.path == canon_str) {
            existing.read_only = read_only;
            existing.granted_at = now_ms();
            let id = existing.id.clone();
            Self::save_unlocked(data_root, &doc)?;
            return Ok(json!({
                "ok": true,
                "grantId": id,
                "path": canon_str,
                "readOnly": read_only,
            }));
        }
        let id = format!("dir-{}", random_hex(8));
        app_grants.insert(
            id.clone(),
            GrantedDirEntry {
                id: id.clone(),
                path: canon_str.clone(),
                read_only,
                granted_at: now_ms(),
            },
        );
        Self::save_unlocked(data_root, &doc)?;
        Ok(json!({
            "ok": true,
            "grantId": id,
            "path": canon_str,
            "readOnly": read_only,
        }))
    }

    pub fn resolve_grant(
        &self,
        data_root: &Path,
        app_id: &str,
        grant_id: &str,
    ) -> Result<GrantedDirEntry, RpcError> {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let doc = Self::load_unlocked(data_root);
        doc.apps
            .get(app_id)
            .and_then(|m| m.get(grant_id))
            .cloned()
            .ok_or_else(|| RpcError::new(-32022, "GRANT_NOT_FOUND", "Directory grant not found"))
    }

    pub fn list_granted(&self, data_root: &Path, app_id: &str, params: &Value) -> Result<Value, RpcError> {
        let grant_id = params
            .get("grantId")
            .or_else(|| params.get("grant_id"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let Some(gid) = grant_id else {
            let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
            let doc = Self::load_unlocked(data_root);
            let grants: Vec<Value> = doc
                .apps
                .get(app_id)
                .map(|m| {
                    m.values()
                        .map(|e| {
                            json!({
                                "grantId": e.id,
                                "path": e.path,
                                "readOnly": e.read_only,
                                "grantedAt": e.granted_at,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            return Ok(json!({ "grants": grants, "count": grants.len() }));
        };

        let entry = self.resolve_grant(data_root, app_id, gid)?;
        let rel = params.get("path").and_then(Value::as_str).unwrap_or("");
        let target = resolve_confined_path(Path::new(&entry.path), rel, true)?;
        let mut entries = Vec::new();
        if target.is_dir() {
            let rd = fs::read_dir(&target)
                .map_err(|_| RpcError::new(-32020, "IO_ERROR", "Could not list granted directory"))?;
            for item in rd.flatten() {
                let meta = match fs::symlink_metadata(item.path()) {
                    Ok(m) if !m.file_type().is_symlink() => m,
                    _ => continue,
                };
                entries.push(json!({
                    "name": item.file_name().to_string_lossy(),
                    "isDir": meta.is_dir(),
                    "size": meta.len(),
                }));
            }
        }
        entries.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
        Ok(json!({ "grantId": gid, "entries": entries }))
    }

    pub fn read_granted(&self, data_root: &Path, app_id: &str, params: &Value) -> Result<Value, RpcError> {
        let gid = params
            .get("grantId")
            .or_else(|| params.get("grant_id"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| RpcError::new(-32602, "INVALID_PARAMS", "grantId is required"))?;
        let rel = params
            .get("path")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| RpcError::new(-32602, "INVALID_PARAMS", "path is required"))?;
        let entry = self.resolve_grant(data_root, app_id, gid)?;
        let target = resolve_confined_path(Path::new(&entry.path), rel, false)?;
        let meta = fs::symlink_metadata(&target)
            .map_err(|_| RpcError::new(-32021, "FILE_NOT_FOUND", "File not found"))?;
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err(RpcError::new(-32022, "PATH_DENIED", "Symlinks and directories cannot be read"));
        }
        if meta.len() as usize > MAX_GRANTED_FILE_BYTES {
            return Err(RpcError::new(-32023, "FILE_TOO_LARGE", "File exceeds 10 MiB limit"));
        }
        let bytes = fs::read(&target)
            .map_err(|_| RpcError::new(-32020, "IO_ERROR", "Could not read granted file"))?;
        let encoding = params.get("encoding").and_then(Value::as_str).unwrap_or("utf8");
        if encoding == "base64" {
            Ok(json!({ "grantId": gid, "path": rel, "encoding": "base64", "content": B64.encode(&bytes), "bytes": bytes.len() }))
        } else {
            let text = String::from_utf8(bytes)
                .map_err(|_| RpcError::new(-32024, "ENCODING_ERROR", "File is not valid UTF-8"))?;
            Ok(json!({ "grantId": gid, "path": rel, "encoding": "utf8", "content": text, "bytes": text.len() }))
        }
    }

    pub fn write_granted(&self, data_root: &Path, app_id: &str, params: &Value) -> Result<Value, RpcError> {
        let gid = params
            .get("grantId")
            .or_else(|| params.get("grant_id"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| RpcError::new(-32602, "INVALID_PARAMS", "grantId is required"))?;
        let rel = params
            .get("path")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| RpcError::new(-32602, "INVALID_PARAMS", "path is required"))?;
        let content = params
            .get("content")
            .and_then(Value::as_str)
            .ok_or_else(|| RpcError::new(-32602, "INVALID_PARAMS", "content string is required"))?;
        let entry = self.resolve_grant(data_root, app_id, gid)?;
        if entry.read_only {
            return Err(RpcError::permission_denied("files.user_selected.write"));
        }
        let target = resolve_confined_path(Path::new(&entry.path), rel, false)?;
        let encoding = params.get("encoding").and_then(Value::as_str).unwrap_or("utf8");
        let bytes = if encoding == "base64" {
            B64.decode(content)
                .map_err(|_| RpcError::new(-32602, "INVALID_PARAMS", "Invalid base64 content"))?
        } else {
            content.as_bytes().to_vec()
        };
        if bytes.len() > MAX_GRANTED_FILE_BYTES {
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
            .map_err(|_| RpcError::new(-32020, "IO_ERROR", "Could not write granted file"))?;
        fs::rename(&tmp, &target).map_err(|_| {
            let _ = fs::remove_file(&tmp);
            RpcError::new(-32020, "IO_ERROR", "Could not commit granted file")
        })?;
        Ok(json!({ "ok": true, "grantId": gid, "path": rel, "bytes": bytes.len() }))
    }
}

// ---------------------------------------------------------------------------
// 4. mipo.mcp.register_tools & Bidirectional mipo.app.invoke / mipo.app.invoke.reply
// ---------------------------------------------------------------------------

struct RegisteredToolSet {
    app_id: String,
    subscriber_id: u64,
    tools: Vec<Value>,
}

struct PendingAppInvoke {
    app_id: String,
    tx: mpsc::Sender<Value>,
}

#[derive(Default)]
pub struct McpDynamicRegistry {
    by_app: Mutex<HashMap<String, RegisteredToolSet>>,
    pending_invokes: Mutex<HashMap<String, PendingAppInvoke>>,
}

impl McpDynamicRegistry {
    pub fn register_tools(
        &self,
        app_id: &str,
        subscriber_id: u64,
        params: &Value,
    ) -> Result<Value, RpcError> {
        let raw_tools = params
            .get("tools")
            .and_then(Value::as_array)
            .ok_or_else(|| RpcError::new(-32602, "INVALID_PARAMS", "tools array is required"))?;
        if raw_tools.len() > 64 {
            return Err(RpcError::new(-32602, "INVALID_PARAMS", "At most 64 tools may be registered per app"));
        }
        let mut normalized = Vec::with_capacity(raw_tools.len());
        for item in raw_tools {
            let Some(obj) = item.as_object() else {
                return Err(RpcError::new(-32602, "INVALID_PARAMS", "Each tool entry must be an object"));
            };
            let name = obj
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty() && s.len() <= 128)
                .ok_or_else(|| RpcError::new(-32602, "INVALID_PARAMS", "Tool name is required"))?;
            let description = obj
                .get("description")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            let access = match obj.get("access").and_then(Value::as_str) {
                Some("write") => "write",
                _ => "read",
            };
            let input_schema = obj
                .get("inputSchema")
                .or_else(|| obj.get("input_schema"))
                .filter(|v| v.is_object())
                .cloned()
                .unwrap_or_else(|| json!({ "type": "object", "properties": {} }));
            normalized.push(json!({
                "name": name,
                "appId": app_id,
                "description": description,
                "access": access,
                "inputSchema": input_schema,
            }));
        }
        let count = normalized.len();
        if let Ok(mut guard) = self.by_app.lock() {
            guard.insert(
                app_id.to_owned(),
                RegisteredToolSet {
                    app_id: app_id.to_owned(),
                    subscriber_id,
                    tools: normalized,
                },
            );
        }
        Ok(json!({ "ok": true, "appId": app_id, "registered": count }))
    }

    pub fn unregister_subscriber(&self, subscriber_id: u64) {
        if let Ok(mut guard) = self.by_app.lock() {
            guard.retain(|_, set| set.subscriber_id != subscriber_id);
        }
    }

    pub fn snapshot_tools(&self) -> Vec<Value> {
        let Ok(guard) = self.by_app.lock() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let mut keys: Vec<&String> = guard.keys().collect();
        keys.sort();
        for key in keys {
            if let Some(set) = guard.get(key) {
                out.extend(set.tools.iter().cloned());
            }
        }
        out
    }

    pub fn find_tool_owner(&self, tool_name: &str) -> Option<(String, u64)> {
        let guard = self.by_app.lock().ok()?;
        for set in guard.values() {
            if set
                .tools
                .iter()
                .any(|t| t.get("name").and_then(Value::as_str) == Some(tool_name))
            {
                return Some((set.app_id.clone(), set.subscriber_id));
            }
        }
        None
    }

    pub fn invoke_app(
        &self,
        events: &Arc<Mutex<EventBus>>,
        target_app_id: &str,
        action: &str,
        arguments: Value,
        timeout_ms: u64,
    ) -> Result<Value, RpcError> {
        let subscriber_id = {
            let guard = self
                .by_app
                .lock()
                .map_err(|_| RpcError::new(-32603, "HOST_INTERNAL", "MCP registry lock poisoned"))?;
            guard
                .get(target_app_id)
                .map(|s| s.subscriber_id)
                .ok_or_else(|| {
                    RpcError::new(
                        -32044,
                        "APP_TOOL_OFFLINE",
                        format!("App {target_app_id} has no live SDK tool handler registered"),
                    )
                })?
        };
        let request_id = format!("app-inv-{}", random_hex(8));
        let (tx, rx) = mpsc::channel::<Value>();
        {
            let mut pending = self
                .pending_invokes
                .lock()
                .map_err(|_| RpcError::new(-32603, "HOST_INTERNAL", "MCP pending lock poisoned"))?;
            pending.insert(
                request_id.clone(),
                PendingAppInvoke {
                    app_id: target_app_id.to_owned(),
                    tx,
                },
            );
        }

        let frame = json!({
            "jsonrpc": "2.0",
            "method": "mipo.app.invoke",
            "params": {
                "requestId": request_id,
                "appId": target_app_id,
                "action": action,
                "arguments": arguments,
                "timestamp": now_ms(),
            }
        });
        let sent = events
            .lock()
            .map(|mut bus| bus.send_to_subscriber(subscriber_id, frame))
            .unwrap_or(false);
        if !sent {
            if let Ok(mut pending) = self.pending_invokes.lock() {
                pending.remove(&request_id);
            }
            return Err(RpcError::new(
                -32044,
                "APP_TOOL_OFFLINE",
                format!("App {target_app_id} disconnected before receiving invoke"),
            ));
        }

        let timeout = Duration::from_millis(timeout_ms.clamp(250, 60_000));
        match rx.recv_timeout(timeout) {
            Ok(reply) => Ok(reply),
            Err(_) => {
                if let Ok(mut pending) = self.pending_invokes.lock() {
                    pending.remove(&request_id);
                }
                Err(RpcError::new(
                    -32045,
                    "APP_INVOKE_TIMEOUT",
                    format!("Timed out waiting for {target_app_id} reply to {action}"),
                ))
            }
        }
    }

    pub fn submit_reply(&self, caller_app_id: &str, params: &Value) -> Result<Value, RpcError> {
        let request_id = params
            .get("requestId")
            .or_else(|| params.get("request_id"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| RpcError::new(-32602, "INVALID_PARAMS", "requestId is required"))?;
        let pending = {
            let mut guard = self
                .pending_invokes
                .lock()
                .map_err(|_| RpcError::new(-32603, "HOST_INTERNAL", "MCP pending lock poisoned"))?;
            match guard.get(request_id) {
                Some(entry) if entry.app_id == caller_app_id => guard.remove(request_id),
                Some(_) => {
                    return Err(RpcError::permission_denied("mcp.register_tools"));
                }
                None => None,
            }
        };
        let Some(entry) = pending else {
            return Ok(json!({ "ok": false, "matched": false, "requestId": request_id }));
        };
        let reply = json!({
            "ok": params.get("ok").and_then(Value::as_bool).unwrap_or(true),
            "result": params.get("result").cloned().unwrap_or(Value::Null),
            "errorCode": params.get("errorCode").and_then(Value::as_str).unwrap_or(""),
            "message": params.get("message").and_then(Value::as_str).unwrap_or(""),
        });
        let delivered = entry.tx.send(reply).is_ok();
        Ok(json!({ "ok": true, "matched": delivered, "requestId": request_id }))
    }
}
