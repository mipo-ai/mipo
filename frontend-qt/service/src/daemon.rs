//! Persistent single-instance background daemon (`mipo-ai-host --daemon`).
//!
//! Owns the fixed local MCP server (`http://127.0.0.1:27645/mcp`), SQLCipher vault,
//! background `SyncEngine`, `PlatformSdkServer`, and `DeviceRelay` independently of
//! the Qt desktop UI process lifecycle.
//!
//! - Desktop UI attaches over a full-duplex local socket (Unix Domain Socket `0600`
//!   on macOS/Linux; authenticated `127.0.0.1` loopback TCP on Windows) using the
//!   existing per-build HMAC-SHA256 `host.handshake`.
//! - When the user quits MIPO desktop UI, the UI sends `desktop.detach` and closes
//!   its socket; the daemon stays alive serving `memory_*`, `task_*`, `skill_*`, and
//!   optional cloud sync with zero interruption.
//! - Cross-version upgrades & installers use `daemon-control.token` (`0600`) with
//!   `daemon.health` / `daemon.shutdown_for_upgrade` (`--stop-daemon`) for clean WAL
//!   checkpointing and zero file-lock races.

use crate::api::MemoryClient;
use crate::desktop_hub::{DesktopHub, DesktopSink};
use crate::error::HostError;
use crate::hardening;
use crate::local_mcp_server;
use crate::mcp_device::DeviceRelay;
use crate::platform_sdk::PlatformSdkServer;
use crate::store;
use crate::sync;
use crate::vault::SharedVault;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::fs;
use std::io::{BufRead, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DaemonMetadata {
    pub pid: u32,
    pub version: String,
    pub build_key_id: String,
    pub exe: String,
    pub transport: String,
    pub endpoint: String,
    pub started_at_ms: i64,
}

pub fn metadata_path() -> PathBuf {
    store::runtime_dir().join("daemon.json")
}

fn lock_path() -> PathBuf {
    store::runtime_dir().join("daemon.lock")
}

#[cfg(unix)]
fn unix_socket_path() -> PathBuf {
    // Keep path short enough for macOS/Linux sun_path (104 bytes) using hash of runtime_dir.
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(store::runtime_dir().to_string_lossy().as_bytes());
    let digest = h.finalize();
    let short: String = digest[..6].iter().map(|b| format!("{b:02x}")).collect();
    std::env::temp_dir().join(format!("mipo-daemon-{short}.sock"))
}

pub fn read_metadata() -> Option<DaemonMetadata> {
    let raw = fs::read_to_string(metadata_path()).ok()?;
    serde_json::from_str::<DaemonMetadata>(&raw).ok()
}

fn write_metadata(meta: &DaemonMetadata) -> Result<(), HostError> {
    let path = metadata_path();
    let bytes = serde_json::to_vec_pretty(meta)
        .map_err(|e| HostError::new("DAEMON_META_ENCODE", e.to_string()))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, bytes)
        .map_err(|e| HostError::new("DAEMON_META_IO", format!("write daemon.json.tmp: {e}")))?;
    store::restrict_file_permissions(&tmp);
    #[cfg(windows)]
    if path.exists() {
        let _ = fs::remove_file(&path);
    }
    fs::rename(&tmp, &path)
        .map_err(|e| HostError::new("DAEMON_META_IO", format!("rename daemon.json: {e}")))?;
    store::restrict_file_permissions(&path);
    Ok(())
}

fn cleanup_runtime_files(#[allow(unused_variables)] endpoint: &str) {
    let _ = fs::remove_file(metadata_path());
    #[cfg(unix)]
    {
        let _ = fs::remove_file(endpoint);
    }
}

// ---------------------------------------------------------------------------
// OS Exclusive Single-Instance Lock
// ---------------------------------------------------------------------------

#[cfg(unix)]
pub struct SingleInstanceLock {
    _file: fs::File,
}

#[cfg(unix)]
impl SingleInstanceLock {
    pub fn try_acquire(path: &Path) -> Option<Self> {
        use std::os::unix::io::AsRawFd;
        unsafe extern "C" {
            fn flock(fd: i32, operation: i32) -> i32;
        }
        const LOCK_EX: i32 = 2;
        const LOCK_NB: i32 = 4;

        let file = fs::OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .open(path)
            .ok()?;
        store::restrict_file_permissions(path);
        let rc = unsafe { flock(file.as_raw_fd(), LOCK_EX | LOCK_NB) };
        if rc == 0 {
            Some(Self { _file: file })
        } else {
            None
        }
    }
}

#[cfg(windows)]
pub struct SingleInstanceLock {
    handle: *mut std::ffi::c_void,
}

#[cfg(windows)]
unsafe impl Send for SingleInstanceLock {}

#[cfg(windows)]
impl SingleInstanceLock {
    pub fn try_acquire(path: &Path) -> Option<Self> {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use std::ptr;

        type Handle = *mut std::ffi::c_void;
        const INVALID_HANDLE_VALUE: Handle = (-1isize) as Handle;
        const GENERIC_READ: u32 = 0x8000_0000;
        const GENERIC_WRITE: u32 = 0x4000_0000;
        const OPEN_ALWAYS: u32 = 4;
        const FILE_ATTRIBUTE_NORMAL: u32 = 0x0000_0080;

        unsafe extern "system" {
            fn CreateFileW(
                lp_file_name: *const u16,
                dw_desired_access: u32,
                dw_share_mode: u32,
                lp_security_attributes: *mut std::ffi::c_void,
                dw_creation_disposition: u32,
                dw_flags_and_attributes: u32,
                h_template_file: Handle,
            ) -> Handle;
        }

        let wide: Vec<u16> = OsStr::new(path)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let h = unsafe {
            CreateFileW(
                wide.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                0, // Exclusive lock: no sharing
                ptr::null_mut(),
                OPEN_ALWAYS,
                FILE_ATTRIBUTE_NORMAL,
                ptr::null_mut(),
            )
        };
        if h == INVALID_HANDLE_VALUE || h.is_null() {
            None
        } else {
            Some(Self { handle: h })
        }
    }
}

#[cfg(windows)]
impl Drop for SingleInstanceLock {
    fn drop(&mut self) {
        unsafe extern "system" {
            fn CloseHandle(h: *mut std::ffi::c_void) -> i32;
        }
        unsafe {
            let _ = CloseHandle(self.handle);
        }
    }
}

// ---------------------------------------------------------------------------
// Generic Full-Duplex Line Writer Sink (for Desktop connections)
// ---------------------------------------------------------------------------

pub struct WriterSink<W: Write + Send + 'static> {
    writer: Mutex<BufWriter<W>>,
}

impl<W: Write + Send + 'static> WriterSink<W> {
    pub fn new(w: W) -> Arc<Self> {
        Arc::new(Self {
            writer: Mutex::new(BufWriter::new(w)),
        })
    }
}

impl<W: Write + Send + 'static> DesktopSink for WriterSink<W> {
    fn send_event(&self, event: &Value) -> bool {
        let Ok(mut guard) = self.writer.lock() else {
            return false;
        };
        serde_json::to_writer(&mut *guard, event).is_ok()
            && guard.write_all(b"\n").is_ok()
            && guard.flush().is_ok()
    }
}

// ---------------------------------------------------------------------------
// Daemon Control Client (--stop-daemon / --daemon-status)
// ---------------------------------------------------------------------------

fn send_control_request(meta: &DaemonMetadata, method: &str, params: Value) -> Result<Value, String> {
    let req = json!({
        "id": "ctl-1",
        "method": method,
        "params": params,
    });
    let payload = format!("{req}\n");

    #[cfg(unix)]
    {
        if meta.transport != "unix" {
            return Err(format!("Unsupported transport {}", meta.transport));
        }
        let mut stream = std::os::unix::net::UnixStream::connect(&meta.endpoint)
            .map_err(|e| format!("connect unix socket: {e}"))?;
        let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));
        stream
            .write_all(payload.as_bytes())
            .and_then(|_| stream.flush())
            .map_err(|e| format!("write request: {e}"))?;
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        reader
            .read_line(&mut line)
            .map_err(|e| format!("read response: {e}"))?;
        serde_json::from_str::<Value>(&line).map_err(|e| format!("parse response: {e}"))
    }

    #[cfg(windows)]
    {
        if meta.transport != "tcp" {
            return Err(format!("Unsupported transport {}", meta.transport));
        }
        let addr: std::net::SocketAddr = meta
            .endpoint
            .parse()
            .map_err(|e| format!("invalid endpoint: {e}"))?;
        let mut stream = std::net::TcpStream::connect_timeout(&addr, Duration::from_secs(2))
            .map_err(|e| format!("connect tcp: {e}"))?;
        let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));
        stream
            .write_all(payload.as_bytes())
            .and_then(|_| stream.flush())
            .map_err(|e| format!("write request: {e}"))?;
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        reader
            .read_line(&mut line)
            .map_err(|e| format!("read response: {e}"))?;
        serde_json::from_str::<Value>(&line).map_err(|e| format!("parse response: {e}"))
    }
}

/// CLI helper: `--stop-daemon`. Gracefully asks the running background daemon to
/// checkpoint SQLCipher WAL, release port 27645, and exit (waits up to 4s).
pub fn stop_running_daemon_cli() -> i32 {
    let Some(meta) = read_metadata() else {
        return 0;
    };
    let Ok(token) = hardening::daemon_control_token() else {
        return 1;
    };
    if send_control_request(
        &meta,
        "daemon.shutdown_for_upgrade",
        json!({ "controlToken": token }),
    )
    .is_err()
    {
        // Stale metadata file with no live daemon
        let _ = fs::remove_file(metadata_path());
        return 0;
    }
    let deadline = Instant::now() + Duration::from_secs(4);
    while Instant::now() < deadline {
        if read_metadata().is_none() {
            return 0;
        }
        if SingleInstanceLock::try_acquire(&lock_path()).is_some() {
            let _ = fs::remove_file(metadata_path());
            return 0;
        }
        thread::sleep(Duration::from_millis(80));
    }
    0
}

/// CLI helper: `--daemon-status`. Prints live health JSON if running.
pub fn daemon_status_cli() -> i32 {
    let Some(meta) = read_metadata() else {
        println!("{}", json!({ "running": false }));
        return 1;
    };
    let Ok(token) = hardening::daemon_control_token() else {
        println!("{}", json!({ "running": false }));
        return 1;
    };
    match send_control_request(&meta, "daemon.health", json!({ "controlToken": token })) {
        Ok(resp) if resp["ok"].as_bool() == Some(true) => {
            println!("{}", resp["result"]);
            0
        }
        _ => {
            println!("{}", json!({ "running": false }));
            1
        }
    }
}

// ---------------------------------------------------------------------------
// Headless Cold Bootstrap & Persistent Daemon Server Loop
// ---------------------------------------------------------------------------

pub struct DaemonContext {
    pub client: Arc<Mutex<MemoryClient>>,
    pub cache: Arc<Mutex<crate::QueryCache>>,
    pub vault: SharedVault,
    pub relay: Arc<DeviceRelay>,
    pub sdk_server: Option<Arc<PlatformSdkServer>>,
    pub desktop_hub: Arc<DesktopHub>,
    pub shutdown_flag: Arc<AtomicBool>,
    pub started_at: Instant,
    pub started_at_ms: i64,
    pub worker_tx: std::sync::mpsc::Sender<crate::WorkerJob>,
}

/// Global reference to daemon shutdown flag so RPC handlers inside `main.rs`
/// can trigger clean daemon stop/restart when requested from Settings UI.
static DAEMON_SHUTDOWN: std::sync::OnceLock<Arc<AtomicBool>> = std::sync::OnceLock::new();
static DAEMON_STARTED_AT: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
static IS_DAEMON_MODE: AtomicBool = AtomicBool::new(false);

pub fn is_daemon_mode() -> bool {
    IS_DAEMON_MODE.load(Ordering::SeqCst)
}

pub fn request_daemon_shutdown() -> bool {
    if let Some(flag) = DAEMON_SHUTDOWN.get() {
        flag.store(true, Ordering::SeqCst);
        true
    } else {
        false
    }
}

pub fn daemon_status_snapshot(hub: &DesktopHub) -> Value {
    let local_mcp = local_mcp_server::fixed_info();
    let uptime_secs = DAEMON_STARTED_AT
        .get()
        .map(|t| t.elapsed().as_secs())
        .unwrap_or(0);
    let hub_status = hub.status_json();
    json!({
        "running": true,
        "daemonMode": is_daemon_mode(),
        "pid": std::process::id(),
        "version": env!("CARGO_PKG_VERSION"),
        "buildKeyId": hardening::ipc_build_key_id(),
        "exe": std::env::current_exe().ok().map(|p| p.display().to_string()),
        "uptimeSecs": uptime_secs,
        "desktopAttached": hub_status["desktopAttached"],
        "desktopPid": hub_status["desktopPid"],
        "desktopExe": hub_status["desktopExe"],
        "keepDaemonOnExit": hub_status["keepDaemonOnExit"],
        "autoWakeUiForMcp": hub_status["autoWakeUiForMcp"],
        "localMcp": local_mcp,
    })
}

/// Cold headless startup: if the local workspace is not explicitly Argon2id-locked,
/// silently unlock the local SQLCipher vault and kick off optional cloud sync so
/// local MCP (`127.0.0.1:27645/mcp`) works immediately after OS boot before Qt opens.
pub fn cold_headless_bootstrap(
    client: &Arc<Mutex<MemoryClient>>,
    vault: &SharedVault,
    relay: &DeviceRelay,
    disable_mcp_relay: bool,
) {
    if crate::offline_auth::is_workspace_locked() {
        return;
    }
    let scope = crate::server_config::current_scope_id();
    let active_uid = client
        .lock()
        .ok()
        .and_then(|guard| guard.active_account_id());
    let _ = vault.switch_for_account(&scope, active_uid);
    if vault.unlock().is_ok() {
        let _ = vault.with_store_background(|store| {
            if store.meta_get("sync.enabled")?.is_none() {
                store.meta_set("sync.enabled", "1")?;
            }
            Ok(())
        });
        let _ = vault.consolidate_all_into_local();
    }
    let (relay_cfg, should_sync) = client
        .lock()
        .ok()
        .map(|mut guard| (guard.device_relay_config(), guard.sync_context().is_ok()))
        .unwrap_or((None, false));
    if !disable_mcp_relay && relay_cfg.is_some() {
        relay.configure(relay_cfg);
    }
    if should_sync {
        sync::notify_sync_engine();
    }
}

/// Spawn the persistent daemon listener and block until shutdown is requested.
pub fn run_daemon_server(ctx: Arc<DaemonContext>) -> i32 {
    IS_DAEMON_MODE.store(true, Ordering::SeqCst);
    let _ = DAEMON_SHUTDOWN.set(ctx.shutdown_flag.clone());
    let _ = DAEMON_STARTED_AT.set(ctx.started_at);

    // Ensure daemon-control.token exists (0600) so newer desktop versions & installers
    // can authenticate health / shutdown_for_upgrade requests.
    let _ = hardening::daemon_control_token();

    let Some(_lock) = SingleInstanceLock::try_acquire(&lock_path()) else {
        // Another live daemon instance already holds the single-instance lock.
        return 0;
    };

    // Register graceful shutdown signal handler on Unix (SIGTERM / SIGINT).
    #[cfg(unix)]
    install_unix_signal_handlers(ctx.shutdown_flag.clone());

    // Periodic vault idle-lock ticker (30s interval) independent of sync activity.
    {
        let vault_tick = ctx.vault.clone();
        let stop_tick = ctx.shutdown_flag.clone();
        let _ = thread::Builder::new()
            .name("mipo-daemon-vault-tick".to_owned())
            .spawn(move || {
                while !stop_tick.load(Ordering::SeqCst) {
                    for _ in 0..300 {
                        if stop_tick.load(Ordering::SeqCst) {
                            return;
                        }
                        thread::sleep(Duration::from_millis(100));
                    }
                    vault_tick.tick();
                }
            });
    }

    // Periodic AI-registered task watcher & stale-task reconciler ticker (15s interval).
    {
        let vault_w = ctx.vault.clone();
        let client_w = ctx.client.clone();
        let hub_w = ctx.desktop_hub.clone();
        let stop_w = ctx.shutdown_flag.clone();
        let _ = thread::Builder::new()
            .name("mipo-daemon-task-watcher".to_owned())
            .spawn(move || {
                while !stop_w.load(Ordering::SeqCst) {
                    for _ in 0..150 {
                        if stop_w.load(Ordering::SeqCst) {
                            return;
                        }
                        thread::sleep(Duration::from_millis(100));
                    }
                    let acct = client_w
                        .lock()
                        .ok()
                        .and_then(|mut g| g.sync_context().ok().map(|c| c.account_id))
                        .unwrap_or_else(|| {
                            vault_w
                                .with_store_background(|s| Ok(s.local_workspace_account_id()))
                                .unwrap_or_else(|_| "local".to_owned())
                        });
                    let _ = crate::sync::task_watcher::tick_task_watchers(
                        &vault_w,
                        &acct,
                        crate::platform_util::now_ms(),
                        Some(&hub_w),
                        None,
                    );
                }
            });
    }

    let exe_str = std::env::current_exe()
        .ok()
        .map(|p| p.display().to_string())
        .unwrap_or_default();

    #[cfg(unix)]
    {
        let sock_path = unix_socket_path();
        let _ = fs::remove_file(&sock_path);
        let Ok(listener) = std::os::unix::net::UnixListener::bind(&sock_path) else {
            return 1;
        };
        store::restrict_file_permissions(&sock_path);
        let _ = listener.set_nonblocking(true);

        let endpoint = sock_path.display().to_string();
        let meta = DaemonMetadata {
            pid: std::process::id(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            build_key_id: hardening::ipc_build_key_id(),
            exe: exe_str,
            transport: "unix".to_owned(),
            endpoint: endpoint.clone(),
            started_at_ms: ctx.started_at_ms,
        };
        if write_metadata(&meta).is_err() {
            cleanup_runtime_files(&endpoint);
            return 1;
        }

        while !ctx.shutdown_flag.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((stream, _)) => {
                    let _ = stream.set_nonblocking(false);
                    if let Ok(writer_stream) = stream.try_clone() {
                        let sink: Arc<dyn DesktopSink> = WriterSink::new(writer_stream);
                        let ctx_c = ctx.clone();
                        let _ = thread::Builder::new()
                            .name("mipo-daemon-client".to_owned())
                            .spawn(move || handle_client_connection(stream, sink, ctx_c));
                    }
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(50));
                }
                Err(_) => {
                    thread::sleep(Duration::from_millis(100));
                }
            }
        }

        cleanup_runtime_files(&endpoint);
        0
    }

    #[cfg(windows)]
    {
        let Ok(listener) = std::net::TcpListener::bind(("127.0.0.1", 0)) else {
            return 1;
        };
        let Ok(local_addr) = listener.local_addr() else {
            return 1;
        };
        let _ = listener.set_nonblocking(true);
        let endpoint = local_addr.to_string();
        let meta = DaemonMetadata {
            pid: std::process::id(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            build_key_id: hardening::ipc_build_key_id(),
            exe: exe_str,
            transport: "tcp".to_owned(),
            endpoint: endpoint.clone(),
            started_at_ms: ctx.started_at_ms,
        };
        if write_metadata(&meta).is_err() {
            cleanup_runtime_files(&endpoint);
            return 1;
        }

        while !ctx.shutdown_flag.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((stream, _)) => {
                    let _ = stream.set_nonblocking(false);
                    let _ = stream.set_nodelay(true);
                    if let Ok(writer_stream) = stream.try_clone() {
                        let sink: Arc<dyn DesktopSink> = WriterSink::new(writer_stream);
                        let ctx_c = ctx.clone();
                        let _ = thread::Builder::new()
                            .name("mipo-daemon-client".to_owned())
                            .spawn(move || handle_client_connection(stream, sink, ctx_c));
                    }
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(50));
                }
                Err(_) => {
                    thread::sleep(Duration::from_millis(100));
                }
            }
        }

        cleanup_runtime_files(&endpoint);
        0
    }
}

#[cfg(unix)]
fn install_unix_signal_handlers(flag: Arc<AtomicBool>) {
    static SIG_FLAG: std::sync::OnceLock<Arc<AtomicBool>> = std::sync::OnceLock::new();
    let _ = SIG_FLAG.set(flag);

    extern "C" fn on_signal(_sig: i32) {
        if let Some(flag) = SIG_FLAG.get() {
            flag.store(true, Ordering::SeqCst);
        }
    }

    unsafe extern "C" {
        fn signal(sig: i32, handler: extern "C" fn(i32)) -> usize;
    }
    const SIGINT: i32 = 2;
    const SIGTERM: i32 = 15;
    unsafe {
        let _ = signal(SIGINT, on_signal);
        let _ = signal(SIGTERM, on_signal);
    }
}

fn handle_client_connection<R: Read>(
    reader_stream: R,
    sink: Arc<dyn DesktopSink>,
    ctx: Arc<DaemonContext>,
) {
    let mut reader = BufReader::new(reader_stream);
    let mut ipc_authenticated = !hardening::ipc_handshake_required();
    let mut attached_session_id: Option<u64> = None;

    // In dev/test builds where no build pairing key is baked, allow immediate RPCs
    // and attach on first desktop handshake or attach RPC.
    let mut line = String::new();
    loop {
        if ctx.shutdown_flag.load(Ordering::SeqCst) {
            break;
        }
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {}
            Err(_) => break,
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parsed = serde_json::from_str::<crate::Request>(trimmed);
        let request = match parsed {
            Ok(req) => req,
            Err(error) => {
                let _ = sink.send_event(&json!({
                    "id": null,
                    "ok": false,
                    "error": { "code": "BAD_REQUEST", "message": error.to_string() }
                }));
                continue;
            }
        };

        // 1) Cross-version control RPCs authenticated by `daemon-control.token` (0600)
        //    OR by an already-authenticated desktop session.
        if request.method == "daemon.health" {
            let tok = request
                .params
                .get("controlToken")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if !ipc_authenticated && !hardening::verify_daemon_control_token(tok) {
                let _ = sink.send_event(&json!({
                    "id": request.id,
                    "ok": false,
                    "error": { "code": "IPC_AUTH_FAILED", "message": "Invalid daemon control token" }
                }));
                continue;
            }
            let _ = sink.send_event(&json!({
                "id": request.id,
                "ok": true,
                "result": daemon_status_snapshot(&ctx.desktop_hub),
            }));
            continue;
        }

        if request.method == "daemon.shutdown_for_upgrade" || request.method == "daemon.stop" {
            let tok = request
                .params
                .get("controlToken")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if !ipc_authenticated && !hardening::verify_daemon_control_token(tok) {
                let _ = sink.send_event(&json!({
                    "id": request.id,
                    "ok": false,
                    "error": { "code": "IPC_AUTH_FAILED", "message": "Invalid daemon control token" }
                }));
                continue;
            }
            let _ = sink.send_event(&json!({
                "id": request.id,
                "ok": true,
                "result": { "stopping": true, "pid": std::process::id() }
            }));
            ctx.shutdown_flag.store(true, Ordering::SeqCst);
            break;
        }

        // 2) Mutual desktop <-> daemon pairing handshake
        if request.method == "host.handshake" {
            let challenge = request
                .params
                .get("challenge")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let client_proof = request
                .params
                .get("clientProof")
                .and_then(Value::as_str)
                .unwrap_or_default();
            match hardening::verify_ipc_handshake(challenge, client_proof) {
                Ok(server_proof) => {
                    ipc_authenticated = true;
                    let role = request
                        .params
                        .get("role")
                        .and_then(Value::as_str)
                        .unwrap_or("desktop");
                    let d_pid = request
                        .params
                        .get("desktopPid")
                        .and_then(Value::as_u64)
                        .map(|v| v as u32);
                    let d_exe = request
                        .params
                        .get("desktopExe")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(ToOwned::to_owned);
                    if role != "observer" && attached_session_id.is_none() {
                        attached_session_id = Some(ctx.desktop_hub.attach(sink.clone(), d_pid, d_exe));
                    }
                    let _ = sink.send_event(&json!({
                        "id": request.id,
                        "ok": true,
                        "result": {
                            "paired": true,
                            "daemonMode": true,
                            "daemonPid": std::process::id(),
                            "version": env!("CARGO_PKG_VERSION"),
                            "buildKeyId": hardening::ipc_build_key_id(),
                            "serverProof": server_proof
                        }
                    }));
                }
                Err(error) => {
                    let _ = sink.send_event(&json!({
                        "id": request.id,
                        "ok": false,
                        "error": { "code": error.code, "message": error.message }
                    }));
                }
            }
            continue;
        }

        // Reject any unauthenticated RPCs
        if !ipc_authenticated && request.method != "health" {
            let _ = sink.send_event(&json!({
                "id": request.id,
                "ok": false,
                "error": {
                    "code": "IPC_AUTH_REQUIRED",
                    "message": "Desktop IPC handshake required"
                }
            }));
            continue;
        }

        // Explicit graceful desktop detach (keep daemon alive!)
        if request.method == "desktop.detach" {
            if let Some(sid) = attached_session_id.take() {
                ctx.desktop_hub.detach(sid);
            }
            let _ = sink.send_event(&json!({
                "id": request.id,
                "ok": true,
                "result": { "detached": true, "daemonAlive": true }
            }));
            break;
        }

        // Dispatch standard host RPCs (worker pool or synchronous path)
        if crate::should_dispatch_to_worker(&request) {
            let job = if request.method == "memory.call" {
                let tool = request.params["tool"].as_str().unwrap_or_default().to_owned();
                let arguments = request
                    .params
                    .get("arguments")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                let bypass_cache = request
                    .params
                    .get("bypass_cache")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let ttl_ms = crate::api::is_cacheable_read_tool(&tool, &arguments).unwrap_or(25_000);
                crate::WorkerJob::MemoryRead {
                    id: request.id,
                    tool,
                    arguments,
                    ttl_ms,
                    bypass_cache,
                    reply_sink: sink.clone(),
                }
            } else {
                crate::WorkerJob::ConcurrentHost {
                    request,
                    reply_sink: sink.clone(),
                }
            };
            if ctx.worker_tx.send(job).is_err() {
                break;
            }
        } else {
            let id = request.id.clone();
            let method = request.method.clone();
            let (mut response, relay_config) = match ctx.client.lock() {
                Ok(mut guard) => {
                    let outcome = crate::handle_sync(
                        &mut guard,
                        &ctx.cache,
                        &ctx.relay,
                        &ctx.vault,
                        ctx.sdk_server.as_deref(),
                        request,
                    );
                    let resp = crate::format_response(id, outcome);
                    (resp, guard.device_relay_config())
                }
                Err(_) => (
                    json!({"id": id, "ok": false, "error": {"code": "HOST_INTERNAL", "message": "Host client lock poisoned"}}),
                    None,
                ),
            };
            if !crate::mcp_relay_disabled() {
                ctx.relay.configure(relay_config.clone());
            }
            if matches!(
                method.as_str(),
                "account.sign_in"
                    | "account.sign_out"
                    | "account.sign_out_online"
                    | "account.create_local"
                    | "workspace.lock_local"
                    | "local_auth.unlock"
                    | "account.delete_local_data"
                    | "server.config.set"
                    | "account.restore"
            ) && let Some(ref server) = ctx.sdk_server
            {
                server.publish_host_event("account.changed", json!({ "method": method }));
            }
            if matches!(
                method.as_str(),
                "account.status" | "account.restore" | "account.sign_in"
            ) && let (Some(config), Some(result)) = (
                relay_config,
                response.get_mut("result").and_then(Value::as_object_mut),
            ) {
                result.insert("apps_mcp_device_id".to_owned(), json!(config.device_id()));
                result.insert("apps_mcp_device_name".to_owned(), json!(config.name()));
            }
            let _ = sink.send_event(&response);
        }
    }

    // Automatic cleanup if desktop disconnected or crashed without explicit desktop.detach
    if let Some(sid) = attached_session_id {
        ctx.desktop_hub.detach(sid);
        if !crate::desktop_hub::load_daemon_settings().keep_daemon_on_exit && !ctx.desktop_hub.is_attached() {
            ctx.shutdown_flag.store(true, Ordering::SeqCst);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn single_instance_lock_blocks_second_holder_until_dropped() {
        let dir = TempDir::new().unwrap();
        let lock_file = dir.path().join("daemon.lock");
        let first = SingleInstanceLock::try_acquire(&lock_file);
        assert!(first.is_some());
        let second = SingleInstanceLock::try_acquire(&lock_file);
        assert!(second.is_none());
        drop(first);
        let third = SingleInstanceLock::try_acquire(&lock_file);
        assert!(third.is_some());
    }
}
