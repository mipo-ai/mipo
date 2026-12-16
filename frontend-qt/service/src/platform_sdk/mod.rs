//! MIPO Platform SDK Local IPC Server (MAPS v3 / JSON-RPC 2.0).
//!
//! - macOS / Linux: owner-only (`0600`) Unix Domain Socket.
//! - Windows: Win32 Named Pipe (`\\.\pipe\mipo-sdk-<hash>`).
//! - Discovery metadata written to `<platform_data_root>/platform/sdk-endpoint.json`.

pub mod grants;
pub mod handlers;
pub mod primitives;
#[cfg(test)]
mod tests;

use crate::api::MemoryClient;
use crate::error::HostError;
use crate::mcp_device::DeviceRelay;
use crate::vault::SharedVault;
use handlers::{ConnectionAuth, EventBus, SdkSharedState, dispatch_rpc};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};

const MAX_RPC_LINE_BYTES: usize = 4 * 1024 * 1024;

/// Resolve the unified MAPS v3 platform data root (aligned with Qt AppLocalDataLocation).
pub fn platform_data_root() -> PathBuf {
    if let Ok(raw) = std::env::var("MIPO_DATA_ROOT")
        && !raw.trim().is_empty()
    {
        return PathBuf::from(raw.trim());
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    if cfg!(target_os = "macos") {
        return home.join("Library/Application Support/MIPO/MIPO AI Automation Platform");
    }
    if cfg!(target_os = "windows") {
        return std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join("AppData/Local"))
            .join("MIPO")
            .join("MIPO AI Automation Platform");
    }
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local/share"))
        .join("MIPO")
        .join("MIPO AI Automation Platform")
}

pub fn default_sdk_endpoint(data_root: &Path) -> String {
    if let Ok(raw) = std::env::var("MIPO_SDK_ENDPOINT")
        && !raw.trim().is_empty()
    {
        return raw.trim().to_owned();
    }
    let mut hasher = Sha256::new();
    hasher.update(data_root.to_string_lossy().as_bytes());
    let digest = hasher.finalize();
    let hash12 = format!(
        "{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        digest[0], digest[1], digest[2], digest[3], digest[4], digest[5]
    );
    #[cfg(unix)]
    {
        std::env::temp_dir()
            .join(format!("mipo-sdk-{hash12}.sock"))
            .to_string_lossy()
            .into_owned()
    }
    #[cfg(windows)]
    {
        format!(r"\\.\pipe\mipo-sdk-{hash12}")
    }
}

pub struct PlatformSdkServer {
    endpoint: String,
    transport: &'static str,
    data_root: PathBuf,
    state: Arc<SdkSharedState>,
    stop: Arc<AtomicBool>,
    handle: Mutex<Option<JoinHandle<()>>>,
}

impl PlatformSdkServer {
    pub fn start(
        data_root: PathBuf,
        endpoint_override: Option<String>,
        vault: SharedVault,
        client: Arc<Mutex<MemoryClient>>,
        relay: Arc<DeviceRelay>,
    ) -> Result<Self, HostError> {
        let endpoint = endpoint_override.unwrap_or_else(|| default_sdk_endpoint(&data_root));
        let state = Arc::new(SdkSharedState {
            data_root: data_root.clone(),
            vault,
            client,
            relay,
            events: Arc::new(Mutex::new(EventBus::default())),
            processes: Arc::new(primitives::ProcessManager::default()),
            granted_dirs: Arc::new(primitives::GrantedDirsStore::default()),
            dynamic_mcp: Arc::new(primitives::McpDynamicRegistry::default()),
        });
        let stop = Arc::new(AtomicBool::new(false));

        #[cfg(unix)]
        let (transport, handle) = {
            let h = unix_transport::spawn_unix_listener(endpoint.clone(), state.clone(), stop.clone())?;
            ("unix", h)
        };
        #[cfg(windows)]
        let (transport, handle) = {
            let h = windows_transport::spawn_pipe_listener(endpoint.clone(), state.clone(), stop.clone())?;
            ("named_pipe", h)
        };

        let _ = write_discovery_file(&data_root, transport, &endpoint);
        Ok(Self {
            endpoint,
            transport,
            data_root,
            state,
            stop,
            handle: Mutex::new(Some(handle)),
        })
    }

    pub fn endpoint_info(&self) -> Value {
        json!({
            "ready": !self.stop.load(Ordering::SeqCst),
            "protocol": "jsonrpc-2.0",
            "apiVersion": "2",
            "transport": self.transport,
            "endpoint": self.endpoint,
            "dataRoot": self.data_root.to_string_lossy(),
            "pid": std::process::id(),
        })
    }

    pub fn dynamic_mcp_tools(&self) -> Vec<Value> {
        self.state.dynamic_mcp.snapshot_tools()
    }

    pub fn invoke_dynamic_app_tool(
        &self,
        app_id: &str,
        action: &str,
        arguments: Value,
        timeout_ms: u64,
    ) -> Result<Value, String> {
        self.state
            .dynamic_mcp
            .invoke_app(&self.state.events, app_id, action, arguments, timeout_ms)
            .map_err(|e| format!("{}: {}", e.error_code, e.message))
    }

    pub fn data_root(&self) -> &Path {
        &self.data_root
    }

    pub fn recent_notifications(&self) -> Vec<Value> {
        self.state
            .events
            .lock()
            .map(|bus| bus.list_notifications())
            .unwrap_or_default()
    }

    pub fn publish_host_event(&self, topic: &str, payload: Value) {
        if let Ok(mut bus) = self.state.events.lock() {
            let _ = bus.publish(topic, "mipo.platform", payload);
        }
    }

    pub fn stop(&self) {
        if self.stop.swap(true, Ordering::SeqCst) {
            return;
        }
        self.state.processes.kill_all();
        // Wake blocking accept() cleanly.
        #[cfg(unix)]
        {
            let _ = std::os::unix::net::UnixStream::connect(&self.endpoint);
            let _ = fs::remove_file(&self.endpoint);
        }
        #[cfg(windows)]
        {
            let _ = OpenOptions::new().read(true).write(true).open(&self.endpoint);
        }
        if let Ok(mut guard) = self.handle.lock()
            && let Some(handle) = guard.take()
        {
            let _ = handle.join();
        }
        let _ = fs::remove_file(self.data_root.join("platform").join("sdk-endpoint.json"));
    }
}

impl Drop for PlatformSdkServer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn write_discovery_file(data_root: &Path, transport: &str, endpoint: &str) -> Result<(), HostError> {
    let platform_dir = data_root.join("platform");
    fs::create_dir_all(&platform_dir)
        .map_err(|_| HostError::new("PLATFORM_STORAGE", "Could not create platform dir"))?;
    grants::restrict_dir_0700(&platform_dir);
    let path = platform_dir.join("sdk-endpoint.json");
    let payload = serde_json::to_vec_pretty(&json!({
        "schema": 1,
        "protocol": "jsonrpc-2.0",
        "apiVersion": "2",
        "transport": transport,
        "endpoint": endpoint,
        "pid": std::process::id(),
        "version": env!("CARGO_PKG_VERSION"),
        "startedAt": grants::now_ms(),
    }))
    .map_err(|_| HostError::new("PLATFORM_STORAGE", "Could not serialize sdk-endpoint.json"))?;
    let tmp = path.with_extension(format!("tmp.{}", grants::random_hex(6)));
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .map_err(|_| HostError::new("PLATFORM_STORAGE", "Could not create sdk-endpoint temp file"))?;
    f.write_all(&payload)
        .and_then(|()| f.sync_all())
        .map_err(|_| HostError::new("PLATFORM_STORAGE", "Could not write sdk-endpoint.json"))?;
    drop(f);
    grants::restrict_file_0600(&tmp);
    fs::rename(&tmp, &path).map_err(|_| {
        let _ = fs::remove_file(&tmp);
        HostError::new("PLATFORM_STORAGE", "Could not commit sdk-endpoint.json")
    })
}

/// Handle stdio host-bridge RPCs for managing SDK grants, endpoint discovery & rollback.
pub fn handle_host_platform_rpc(
    method: &str,
    params: &Value,
    sdk_server: Option<&PlatformSdkServer>,
) -> Option<Result<Value, HostError>> {
    let data_root = sdk_server
        .map(|s| s.data_root().to_path_buf())
        .unwrap_or_else(platform_data_root);
    match method {
        "platform.sdk.endpoint" => {
            if let Some(server) = sdk_server {
                Some(Ok(server.endpoint_info()))
            } else {
                Some(Ok(json!({ "ready": false, "endpoint": "", "dataRoot": data_root.to_string_lossy() })))
            }
        }
        "platform.app_grants.ensure" => {
            let app_id = params.get("app_id").and_then(Value::as_str).unwrap_or_default().trim();
            Some(
                grants::ensure_app_grant(&data_root, app_id)
                    .map(|g| grants::grant_summary_json(app_id, &g, true)),
            )
        }
        "platform.app_grants.list" => {
            let store = grants::load_grants(&data_root);
            let list: Vec<Value> = store
                .apps
                .iter()
                .map(|(id, g)| grants::grant_summary_json(id, g, false))
                .collect();
            Some(Ok(json!({ "apps": list, "permissions": grants::ALL_SDK_PERMISSIONS })))
        }
        "platform.app_grants.set" => {
            let app_id = params.get("app_id").and_then(Value::as_str).unwrap_or_default().trim();
            let mut updates = BTreeMap::new();
            if let Some(map) = params.get("permissions").and_then(Value::as_object) {
                for (k, v) in map {
                    if let Some(b) = v.as_bool() {
                        updates.insert(k.clone(), b);
                    }
                }
            } else if let (Some(k), Some(b)) = (
                params.get("permission").and_then(Value::as_str),
                params.get("granted").and_then(Value::as_bool),
            ) {
                updates.insert(k.to_owned(), b);
            }
            let scopes = params
                .get("memory_scopes")
                .or_else(|| params.get("memoryScopes"))
                .and_then(|v| serde_json::from_value::<grants::MemoryScopes>(v.clone()).ok());
            Some(
                grants::set_app_permissions(&data_root, app_id, &updates, scopes)
                    .map(|g| grants::grant_summary_json(app_id, &g, false)),
            )
        }
        "platform.app_grants.revoke" => {
            let app_id = params.get("app_id").and_then(Value::as_str).unwrap_or_default().trim();
            Some(grants::revoke_app_grant(&data_root, app_id).map(|removed| json!({ "ok": true, "removed": removed })))
        }
        "platform.notifications.list" => {
            let items = sdk_server
                .map(|s| s.recent_notifications())
                .unwrap_or_default();
            Some(Ok(json!({ "notifications": items })))
        }
        "platform.sdk.dynamic_tools" => {
            let items = sdk_server
                .map(|s| s.dynamic_mcp_tools())
                .unwrap_or_default();
            Some(Ok(json!({ "tools": items })))
        }
        "platform.sdk.invoke_tool" => {
            let Some(server) = sdk_server else {
                return Some(Err(HostError::new("SDK_OFFLINE", "Platform SDK server is not running")));
            };
            let app_id = params
                .get("app_id")
                .or_else(|| params.get("appId"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim();
            let action = params
                .get("action")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim();
            let arguments = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            let timeout_ms = params
                .get("timeout_ms")
                .or_else(|| params.get("timeoutMs"))
                .and_then(Value::as_u64)
                .unwrap_or(15_000);
            Some(
                server
                    .invoke_dynamic_app_tool(app_id, action, arguments, timeout_ms)
                    .map_err(|msg| HostError::new("SDK_INVOKE_FAILED", msg)),
            )
        }
        #[cfg(feature = "commercial-market")]
        "apps.marketplace.rollback" => {
            let app_id = params.get("app_id").and_then(Value::as_str).unwrap_or_default().trim();
            let install_root = params
                .get("install_root")
                .and_then(Value::as_str)
                .map(PathBuf::from)
                .unwrap_or_else(|| data_root.join("applications"));
            let target_version = params.get("version").and_then(Value::as_str);
            if !grants::valid_app_id(app_id) {
                return Some(Err(HostError::new("INVALID_APP_ID", "Invalid app_id")));
            }
            Some(crate::marketplace::rollback(&install_root.join(app_id), target_version))
        }
        "apps.local.rollback" => {
            let app_id = params.get("app_id").and_then(Value::as_str).unwrap_or_default().trim();
            let install_root = params
                .get("install_root")
                .and_then(Value::as_str)
                .map(PathBuf::from)
                .unwrap_or_else(|| data_root.join("applications"));
            let target_version = params.get("version").and_then(Value::as_str);
            if !grants::valid_app_id(app_id) {
                return Some(Err(HostError::new("INVALID_APP_ID", "Invalid app_id")));
            }
            Some(crate::platform_util::rollback_installed_app_version(
                &install_root.join(app_id),
                target_version,
            ))
        }
        _ => None,
    }
}

fn process_ndjson_connection<R, W>(
    reader: R,
    writer: W,
    state: Arc<SdkSharedState>,
    stop: Arc<AtomicBool>,
) where
    R: std::io::Read,
    W: Write + Send + 'static,
{
    let (tx, rx) = mpsc::channel::<Value>();
    let subscriber_id = state
        .events
        .lock()
        .map(|mut bus| bus.register(String::new(), tx.clone()))
        .unwrap_or(0);

    let writer_handle = thread::spawn(move || {
        let mut writer = writer;
        while let Ok(frame) = rx.recv() {
            if let Ok(serialized) = serde_json::to_string(&frame) {
                if writeln!(writer, "{serialized}").is_err() || writer.flush().is_err() {
                    break;
                }
            }
        }
    });

    let mut conn_auth: Option<ConnectionAuth> = None;
    let mut buf_reader = BufReader::new(reader);
    let mut line = String::new();
    loop {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        line.clear();
        match read_bounded_line(&mut buf_reader, &mut line, MAX_RPC_LINE_BYTES) {
            Ok(0) => break,
            Ok(_) => {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let response = match serde_json::from_str::<Value>(trimmed) {
                    Ok(req) => {
                        let id = req.get("id").cloned().unwrap_or(Value::Null);
                        match dispatch_rpc(&state, subscriber_id, &mut conn_auth, &req) {
                            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
                            Err(err) => json!({ "jsonrpc": "2.0", "id": id, "error": err.to_json() }),
                        }
                    }
                    Err(_) => json!({
                        "jsonrpc": "2.0",
                        "id": Value::Null,
                        "error": { "code": -32700, "message": "Parse error", "data": { "errorCode": "PARSE_ERROR" } }
                    }),
                };
                if tx.send(response).is_err() {
                    break;
                }
            }
            Err(_) => break,
        }
    }

    state.processes.cleanup_subscriber(subscriber_id);
    state.dynamic_mcp.unregister_subscriber(subscriber_id);
    if let Ok(mut bus) = state.events.lock() {
        bus.unregister(subscriber_id);
    }
    drop(tx);
    let _ = writer_handle.join();
}

fn read_bounded_line<R: BufRead>(
    reader: &mut R,
    out: &mut String,
    limit: usize,
) -> std::io::Result<usize> {
    let mut total = 0usize;
    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            return Ok(total);
        }
        let newline_pos = available.iter().position(|&b| b == b'\n');
        let take = newline_pos.map_or(available.len(), |idx| idx + 1);
        if total + take > limit {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "JSON-RPC frame exceeds 4 MiB limit",
            ));
        }
        let chunk = std::str::from_utf8(&available[..take]).map_err(|_| {
            std::io::Error::new(std::io::ErrorKind::InvalidData, "Non-UTF8 frame")
        })?;
        out.push_str(chunk);
        total += take;
        reader.consume(take);
        if newline_pos.is_some() {
            return Ok(total);
        }
    }
}

#[cfg(unix)]
mod unix_transport {
    use super::*;
    use std::os::unix::net::UnixListener;
    use std::time::Duration;

    pub fn spawn_unix_listener(
        endpoint: String,
        state: Arc<SdkSharedState>,
        stop: Arc<AtomicBool>,
    ) -> Result<JoinHandle<()>, HostError> {
        let sock_path = PathBuf::from(&endpoint);
        if let Some(parent) = sock_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::remove_file(&sock_path);
        let listener = UnixListener::bind(&sock_path).map_err(|e| {
            HostError::new("SDK_IPC_BIND_FAILED", format!("Unix socket bind failed: {e}"))
        })?;
        grants::restrict_file_0600(&sock_path);
        let _ = listener.set_nonblocking(true);

        let handle = thread::Builder::new()
            .name("mipo-platform-sdk-ipc".to_owned())
            .spawn(move || {
                while !stop.load(Ordering::SeqCst) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            if stop.load(Ordering::SeqCst) {
                                break;
                            }
                            let _ = stream.set_nonblocking(false);
                            let Ok(writer) = stream.try_clone() else { continue };
                            let state_c = state.clone();
                            let stop_c = stop.clone();
                            let _ = thread::Builder::new()
                                .name("mipo-sdk-conn".to_owned())
                                .spawn(move || process_ndjson_connection(stream, writer, state_c, stop_c));
                        }
                        Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(50));
                        }
                        Err(_) => {
                            thread::sleep(Duration::from_millis(100));
                        }
                    }
                }
            })
            .map_err(|_| HostError::new("SDK_IPC_THREAD", "Could not spawn SDK IPC listener"))?;
        Ok(handle)
    }
}

#[cfg(windows)]
mod windows_transport {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;

    type Handle = *mut std::ffi::c_void;
    const INVALID_HANDLE_VALUE: Handle = (-1isize) as Handle;
    const PIPE_ACCESS_DUPLEX: u32 = 0x0000_0003;
    const FILE_FLAG_OVERLAPPED: u32 = 0x4000_0000;
    const PIPE_TYPE_BYTE: u32 = 0x0000_0000;
    const PIPE_READMODE_BYTE: u32 = 0x0000_0000;
    const PIPE_WAIT: u32 = 0x0000_0000;
    const PIPE_REJECT_REMOTE_CLIENTS: u32 = 0x0000_0008;
    const PIPE_UNLIMITED_INSTANCES: u32 = 255;
    const ERROR_PIPE_CONNECTED: u32 = 535;
    const ERROR_IO_PENDING: u32 = 997;
    const WAIT_OBJECT_0: u32 = 0x0000_0000;
    const WAIT_TIMEOUT: u32 = 0x0000_0102;
    const INFINITE: u32 = 0xFFFF_FFFF;

    #[repr(C)]
    struct Overlapped {
        internal: usize,
        internal_high: usize,
        offset: u32,
        offset_high: u32,
        h_event: Handle,
    }

    unsafe extern "system" {
        fn CreateNamedPipeW(
            name: *const u16,
            open_mode: u32,
            pipe_mode: u32,
            max_instances: u32,
            out_buf: u32,
            in_buf: u32,
            default_timeout: u32,
            security: *mut std::ffi::c_void,
        ) -> Handle;
        fn ConnectNamedPipe(pipe: Handle, overlapped: *mut Overlapped) -> i32;
        fn ReadFile(
            file: Handle,
            buf: *mut u8,
            len: u32,
            read: *mut u32,
            overlapped: *mut Overlapped,
        ) -> i32;
        fn WriteFile(
            file: Handle,
            buf: *const u8,
            len: u32,
            written: *mut u32,
            overlapped: *mut Overlapped,
        ) -> i32;
        fn CreateEventW(
            attrs: *mut std::ffi::c_void,
            manual_reset: i32,
            initial_state: i32,
            name: *const u16,
        ) -> Handle;
        fn WaitForSingleObject(handle: Handle, millis: u32) -> u32;
        fn GetOverlappedResult(
            file: Handle,
            overlapped: *mut Overlapped,
            transferred: *mut u32,
            wait: i32,
        ) -> i32;
        fn CancelIoEx(file: Handle, overlapped: *mut Overlapped) -> i32;
        fn FlushFileBuffers(file: Handle) -> i32;
        fn DisconnectNamedPipe(pipe: Handle) -> i32;
        fn CloseHandle(handle: Handle) -> i32;
        fn GetLastError() -> u32;
    }

    struct EventGuard(Handle);
    impl EventGuard {
        fn new() -> Option<Self> {
            let h = unsafe { CreateEventW(ptr::null_mut(), 1, 0, ptr::null()) };
            if h.is_null() { None } else { Some(Self(h)) }
        }
    }
    impl Drop for EventGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }

    struct PipeHandle(Handle);
    unsafe impl Send for PipeHandle {}
    unsafe impl Sync for PipeHandle {}
    impl Drop for PipeHandle {
        fn drop(&mut self) {
            unsafe {
                let _ = CancelIoEx(self.0, ptr::null_mut());
                let _ = FlushFileBuffers(self.0);
                let _ = DisconnectNamedPipe(self.0);
                let _ = CloseHandle(self.0);
            }
        }
    }

    struct PipeReader(Arc<PipeHandle>);
    impl std::io::Read for PipeReader {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let Some(ev) = EventGuard::new() else {
                return Ok(0);
            };
            let mut ov = Overlapped {
                internal: 0,
                internal_high: 0,
                offset: 0,
                offset_high: 0,
                h_event: ev.0,
            };
            let mut got = 0u32;
            let ok = unsafe {
                ReadFile(
                    self.0.0,
                    buf.as_mut_ptr(),
                    buf.len().min(u32::MAX as usize) as u32,
                    &mut got,
                    &mut ov,
                )
            };
            if ok != 0 {
                return Ok(got as usize);
            }
            if unsafe { GetLastError() } != ERROR_IO_PENDING {
                return Ok(0);
            }
            if unsafe { WaitForSingleObject(ev.0, INFINITE) } != WAIT_OBJECT_0 {
                return Ok(0);
            }
            let res = unsafe { GetOverlappedResult(self.0.0, &mut ov, &mut got, 0) };
            if res == 0 { Ok(0) } else { Ok(got as usize) }
        }
    }

    struct PipeWriter(Arc<PipeHandle>);
    impl Write for PipeWriter {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            let Some(ev) = EventGuard::new() else {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::BrokenPipe,
                    "CreateEventW failed",
                ));
            };
            let mut ov = Overlapped {
                internal: 0,
                internal_high: 0,
                offset: 0,
                offset_high: 0,
                h_event: ev.0,
            };
            let mut wrote = 0u32;
            let ok = unsafe {
                WriteFile(
                    self.0.0,
                    buf.as_ptr(),
                    buf.len().min(u32::MAX as usize) as u32,
                    &mut wrote,
                    &mut ov,
                )
            };
            if ok != 0 {
                return Ok(wrote as usize);
            }
            if unsafe { GetLastError() } != ERROR_IO_PENDING {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::BrokenPipe,
                    "WriteFile failed",
                ));
            }
            if unsafe { WaitForSingleObject(ev.0, 15_000) } != WAIT_OBJECT_0 {
                unsafe {
                    let _ = CancelIoEx(self.0.0, &mut ov);
                }
                return Err(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    "WriteFile overlapped timeout",
                ));
            }
            let res = unsafe { GetOverlappedResult(self.0.0, &mut ov, &mut wrote, 0) };
            if res == 0 {
                Err(std::io::Error::new(
                    std::io::ErrorKind::BrokenPipe,
                    "GetOverlappedResult failed",
                ))
            } else {
                Ok(wrote as usize)
            }
        }
        fn flush(&mut self) -> std::io::Result<()> {
            unsafe {
                let _ = FlushFileBuffers(self.0.0);
            }
            Ok(())
        }
    }

    pub fn spawn_pipe_listener(
        endpoint: String,
        state: Arc<SdkSharedState>,
        stop: Arc<AtomicBool>,
    ) -> Result<JoinHandle<()>, HostError> {
        let wide: Vec<u16> = OsStr::new(&endpoint)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let handle = thread::Builder::new()
            .name("mipo-platform-sdk-pipe".to_owned())
            .spawn(move || {
                while !stop.load(Ordering::SeqCst) {
                    let raw = unsafe {
                        CreateNamedPipeW(
                            wide.as_ptr(),
                            PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED,
                            PIPE_TYPE_BYTE
                                | PIPE_READMODE_BYTE
                                | PIPE_WAIT
                                | PIPE_REJECT_REMOTE_CLIENTS,
                            PIPE_UNLIMITED_INSTANCES,
                            65536,
                            65536,
                            0,
                            ptr::null_mut(),
                        )
                    };
                    if raw == INVALID_HANDLE_VALUE {
                        thread::sleep(std::time::Duration::from_millis(200));
                        continue;
                    }
                    let Some(ev) = EventGuard::new() else {
                        unsafe {
                            let _ = CloseHandle(raw);
                        }
                        thread::sleep(std::time::Duration::from_millis(200));
                        continue;
                    };
                    let mut ov = Overlapped {
                        internal: 0,
                        internal_high: 0,
                        offset: 0,
                        offset_high: 0,
                        h_event: ev.0,
                    };
                    let mut connected = false;
                    let init_ok = unsafe { ConnectNamedPipe(raw, &mut ov) };
                    if init_ok != 0 {
                        connected = true;
                    } else {
                        let err = unsafe { GetLastError() };
                        if err == ERROR_PIPE_CONNECTED {
                            connected = true;
                        } else if err == ERROR_IO_PENDING {
                            while !stop.load(Ordering::SeqCst) {
                                let w = unsafe { WaitForSingleObject(ev.0, 200) };
                                if w == WAIT_OBJECT_0 {
                                    let mut dummy = 0u32;
                                    connected =
                                        unsafe { GetOverlappedResult(raw, &mut ov, &mut dummy, 0) }
                                            != 0;
                                    break;
                                } else if w != WAIT_TIMEOUT {
                                    break;
                                }
                            }
                            if !connected {
                                unsafe {
                                    let _ = CancelIoEx(raw, &mut ov);
                                }
                            }
                        }
                    }
                    if stop.load(Ordering::SeqCst) || !connected {
                        unsafe {
                            let _ = CloseHandle(raw);
                        }
                        if stop.load(Ordering::SeqCst) {
                            break;
                        }
                        continue;
                    }
                    let shared = Arc::new(PipeHandle(raw));
                    let reader = PipeReader(shared.clone());
                    let writer = PipeWriter(shared);
                    let state_c = state.clone();
                    let stop_c = stop.clone();
                    let _ = thread::Builder::new()
                        .name("mipo-sdk-pipe-conn".to_owned())
                        .spawn(move || process_ndjson_connection(reader, writer, state_c, stop_c));
                }
            })
            .map_err(|_| HostError::new("SDK_IPC_THREAD", "Could not spawn Named Pipe listener"))?;
        Ok(handle)
    }
}

#[cfg(all(test, unix))]
mod unix_stop_tests {
    use super::*;
    use crate::vault::crypto::SymmetricKey;
    use crate::vault::keys::KeySource;
    use std::io::BufWriter;
    use std::time::{Duration, Instant};

    #[test]
    fn stop_completes_cleanly_even_after_unix_socket_removed() {
        let tmp = tempfile::tempdir().unwrap();
        let vault: SharedVault = Arc::new(crate::vault::Vault::new(
            tmp.path().join("vault").join("vault.db"),
            KeySource::Ephemeral {
                key: SymmetricKey::random().unwrap(),
            },
        ));
        vault.unlock().unwrap();
        let client = Arc::new(Mutex::new(MemoryClient::new()));
        let hub = crate::desktop_hub::DesktopHub::new_with_stdout(Arc::new(Mutex::new(
            BufWriter::new(std::io::stdout()),
        )));
        let relay = Arc::new(DeviceRelay::new(hub, vault.clone(), client.clone()));
        let sock = tmp.path().join("sdk-unlinked.sock").to_string_lossy().into_owned();
        let server = PlatformSdkServer::start(
            tmp.path().to_path_buf(),
            Some(sock.clone()),
            vault,
            client,
            relay,
        )
        .expect("start platform sdk server");

        let _ = fs::remove_file(&sock);
        let (done_tx, done_rx) = mpsc::channel();
        let started = Instant::now();
        thread::spawn(move || {
            server.stop();
            let _ = done_tx.send(());
        });
        done_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("PlatformSdkServer::stop must not deadlock when socket file is already gone");
        assert!(started.elapsed() < Duration::from_secs(2));
    }
}
