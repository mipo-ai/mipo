//! Dynamic Desktop-to-Daemon Event Hub & Daemon Settings.
//!
//! Decouples `local_mcp_server` and `DeviceRelay` from hardcoded `io::Stdout` so
//! `mipo-ai-host --daemon` can run headlessly when the Qt desktop UI exits,
//! while seamlessly attaching/detaching live desktop sessions and immediately
//! failing pending GUI-only tool calls instead of blocking for 45 seconds.

use crate::store;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::fs;
use std::io::{BufWriter, Stdout, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

/// Destination sink for host -> desktop JSON-line events (`mcp.device.call`, `mcp.device.status`, etc.).
pub trait DesktopSink: Send + Sync {
    fn send_event(&self, event: &Value) -> bool;
}

/// Legacy stdin/stdout sink used in child-process mode and unit tests.
pub struct StdoutDesktopSink {
    writer: Arc<Mutex<BufWriter<Stdout>>>,
}

impl StdoutDesktopSink {
    pub fn new(writer: Arc<Mutex<BufWriter<Stdout>>>) -> Self {
        Self { writer }
    }
}

impl DesktopSink for StdoutDesktopSink {
    fn send_event(&self, event: &Value) -> bool {
        self.writer
            .lock()
            .ok()
            .map(|mut w| {
                serde_json::to_writer(&mut *w, event).is_ok()
                    && w.write_all(b"\n").is_ok()
                    && w.flush().is_ok()
            })
            .unwrap_or(false)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DaemonSettings {
    /// Keep `mipo-ai-host --daemon` alive after the Qt desktop UI exits.
    /// Default: false (MCP stops when MIPO exits unless the user turns off "stop on exit").
    #[serde(default)]
    pub keep_daemon_on_exit: bool,
    /// Opt-in: silently launch the MIPO desktop UI in background when an AI agent invokes
    /// a GUI-dependent sub-app or browser tool while the UI is closed. Default: false (Decision 2A).
    #[serde(default)]
    pub auto_wake_ui_for_mcp: bool,
}

impl Default for DaemonSettings {
    fn default() -> Self {
        Self {
            keep_daemon_on_exit: false,
            auto_wake_ui_for_mcp: false,
        }
    }
}

fn settings_path() -> PathBuf {
    store::runtime_dir().join("daemon-settings.json")
}

fn desktop_exe_cache_path() -> PathBuf {
    store::runtime_dir().join("desktop-exe.txt")
}

pub fn load_daemon_settings() -> DaemonSettings {
    fs::read_to_string(settings_path())
        .ok()
        .and_then(|raw| serde_json::from_str::<DaemonSettings>(&raw).ok())
        .unwrap_or_default()
}

pub fn save_daemon_settings(settings: &DaemonSettings) -> bool {
    let path = settings_path();
    let Ok(bytes) = serde_json::to_vec_pretty(settings) else {
        return false;
    };
    let tmp = path.with_extension("json.tmp");
    if fs::write(&tmp, bytes).is_err() {
        return false;
    }
    store::restrict_file_permissions(&tmp);
    #[cfg(windows)]
    if path.exists() {
        let _ = fs::remove_file(&path);
    }
    if fs::rename(&tmp, &path).is_err() {
        return false;
    }
    store::restrict_file_permissions(&path);
    true
}

fn save_last_desktop_exe(exe: &str) {
    let trimmed = exe.trim();
    if trimmed.is_empty() {
        return;
    }
    let path = desktop_exe_cache_path();
    let _ = fs::write(&path, trimmed);
    store::restrict_file_permissions(&path);
}

pub fn load_last_desktop_exe() -> Option<String> {
    if let Ok(env_exe) = std::env::var("MIPO_DESKTOP_EXE") {
        let t = env_exe.trim().to_owned();
        if !t.is_empty() {
            return Some(t);
        }
    }
    fs::read_to_string(desktop_exe_cache_path())
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

struct AttachedDesktop {
    session_id: u64,
    sink: Arc<dyn DesktopSink>,
    desktop_pid: Option<u32>,
    desktop_exe: Option<String>,
}

/// Shared coordinator tracking whether a MIPO desktop GUI session is currently attached.
pub struct DesktopHub {
    attached: RwLock<Option<AttachedDesktop>>,
    next_session: AtomicU64,
    detach_callbacks: Mutex<Vec<Box<dyn Fn() + Send + Sync>>>,
}

impl DesktopHub {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            attached: RwLock::new(None),
            next_session: AtomicU64::new(1),
            detach_callbacks: Mutex::new(Vec::new()),
        })
    }

    pub fn new_with_stdout(stdout: Arc<Mutex<BufWriter<Stdout>>>) -> Arc<Self> {
        let hub = Self::new();
        let pid = std::env::var("MIPO_DESKTOP_PID")
            .ok()
            .and_then(|v| v.trim().parse::<u32>().ok());
        let exe = std::env::var("MIPO_DESKTOP_EXE")
            .ok()
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty());
        let _ = hub.attach(Arc::new(StdoutDesktopSink::new(stdout)), pid, exe);
        hub
    }

    pub fn register_detach_callback(&self, cb: Box<dyn Fn() + Send + Sync>) {
        if let Ok(mut list) = self.detach_callbacks.lock() {
            list.push(cb);
        }
    }

    pub fn attach(
        &self,
        sink: Arc<dyn DesktopSink>,
        desktop_pid: Option<u32>,
        desktop_exe: Option<String>,
    ) -> u64 {
        let sid = self.next_session.fetch_add(1, Ordering::Relaxed);
        if let Some(ref exe) = desktop_exe {
            save_last_desktop_exe(exe);
        }
        if let Ok(mut guard) = self.attached.write() {
            *guard = Some(AttachedDesktop {
                session_id: sid,
                sink,
                desktop_pid,
                desktop_exe,
            });
        }
        sid
    }

    pub fn update_desktop_meta(&self, desktop_pid: Option<u32>, desktop_exe: Option<String>) {
        if let Some(ref exe) = desktop_exe {
            save_last_desktop_exe(exe);
        }
        if let Ok(mut guard) = self.attached.write()
            && let Some(ref mut current) = *guard
        {
            if desktop_pid.is_some() {
                current.desktop_pid = desktop_pid;
            }
            if desktop_exe.is_some() {
                current.desktop_exe = desktop_exe;
            }
        }
    }

    pub fn detach(&self, session_id: u64) -> bool {
        let detached = {
            let Ok(mut guard) = self.attached.write() else {
                return false;
            };
            if guard.as_ref().is_some_and(|a| a.session_id == session_id) {
                *guard = None;
                true
            } else {
                false
            }
        };
        if detached {
            if let Ok(callbacks) = self.detach_callbacks.lock() {
                for cb in callbacks.iter() {
                    cb();
                }
            }
        }
        detached
    }

    pub fn is_attached(&self) -> bool {
        self.attached
            .read()
            .ok()
            .is_some_and(|guard| guard.is_some())
    }

    pub fn desktop_pid(&self) -> Option<u32> {
        self.attached
            .read()
            .ok()
            .and_then(|g| g.as_ref().and_then(|a| a.desktop_pid))
            .or_else(|| {
                std::env::var("MIPO_DESKTOP_PID")
                    .ok()
                    .and_then(|v| v.trim().parse::<u32>().ok())
            })
    }

    pub fn desktop_exe(&self) -> Option<String> {
        self.attached
            .read()
            .ok()
            .and_then(|g| g.as_ref().and_then(|a| a.desktop_exe.clone()))
            .or_else(load_last_desktop_exe)
    }

    pub fn send_event(&self, event: &Value) -> bool {
        let sink = self
            .attached
            .read()
            .ok()
            .and_then(|g| g.as_ref().map(|a| a.sink.clone()));
        let Some(sink) = sink else {
            return false;
        };
        sink.send_event(event)
    }

    pub fn status_json(&self) -> Value {
        let settings = load_daemon_settings();
        let (attached, pid, exe) = self
            .attached
            .read()
            .ok()
            .and_then(|g| {
                g.as_ref()
                    .map(|a| (true, a.desktop_pid, a.desktop_exe.clone()))
            })
            .unwrap_or((false, None, load_last_desktop_exe()));
        json!({
            "desktopAttached": attached,
            "desktopPid": pid,
            "desktopExe": exe,
            "keepDaemonOnExit": settings.keep_daemon_on_exit,
            "autoWakeUiForMcp": settings.auto_wake_ui_for_mcp,
        })
    }

    /// Opt-in silent UI wake (Decision 2A): when enabled in DaemonSettings, spawns
    /// the cached MIPO desktop binary with `--background-wake` and waits up to 8s
    /// for it to attach so a GUI-only MCP call can proceed seamlessly.
    pub fn try_auto_wake_ui(&self, timeout: Duration) -> bool {
        if self.is_attached() {
            return true;
        }
        let settings = load_daemon_settings();
        if !settings.auto_wake_ui_for_mcp {
            return false;
        }
        let Some(exe) = load_last_desktop_exe() else {
            return false;
        };
        let path = PathBuf::from(&exe);
        if !path.exists() {
            return false;
        }
        let mut cmd = std::process::Command::new(&path);
        cmd.arg("--background-wake")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const DETACHED_PROCESS: u32 = 0x0000_0008;
            const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
            cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
        }
        if cmd.spawn().is_err() {
            return false;
        }
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if self.is_attached() {
                // Give Qt a short moment to push mcp.device.tools after attach.
                std::thread::sleep(Duration::from_millis(250));
                return true;
            }
            std::thread::sleep(Duration::from_millis(120));
        }
        self.is_attached()
    }
}

/// Global singleton reference to the active `DesktopHub` for modules like `updater::platform`
/// that need live `desktop_pid` / `desktop_exe` even after desktop restarts.
static GLOBAL_HUB: RwLock<Option<Arc<DesktopHub>>> = RwLock::new(None);

pub fn set_global_hub(hub: Arc<DesktopHub>) {
    if let Ok(mut guard) = GLOBAL_HUB.write() {
        *guard = Some(hub);
    }
}

pub fn global_hub() -> Arc<DesktopHub> {
    GLOBAL_HUB
        .read()
        .ok()
        .and_then(|g| g.clone())
        .unwrap_or_else(DesktopHub::new)
}

pub fn global_desktop_pid() -> Option<u32> {
    GLOBAL_HUB
        .read()
        .ok()
        .and_then(|g| g.as_ref().and_then(|h| h.desktop_pid()))
}

pub fn global_desktop_exe() -> Option<String> {
    GLOBAL_HUB
        .read()
        .ok()
        .and_then(|g| g.as_ref().and_then(|h| h.desktop_exe()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    struct RecordingSink {
        events: Mutex<Vec<Value>>,
        healthy: AtomicBool,
    }

    impl DesktopSink for RecordingSink {
        fn send_event(&self, event: &Value) -> bool {
            if !self.healthy.load(Ordering::SeqCst) {
                return false;
            }
            self.events.lock().unwrap().push(event.clone());
            true
        }
    }

    #[test]
    fn desktop_hub_attach_detach_and_callbacks() {
        let hub = DesktopHub::new();
        let detached_fired = Arc::new(AtomicBool::new(false));
        let flag_c = detached_fired.clone();
        hub.register_detach_callback(Box::new(move || {
            flag_c.store(true, Ordering::SeqCst);
        }));

        assert!(!hub.is_attached());
        assert!(!hub.send_event(&json!({"event": "ping"})));

        let sink = Arc::new(RecordingSink {
            events: Mutex::new(Vec::new()),
            healthy: AtomicBool::new(true),
        });
        let sid = hub.attach(sink.clone(), Some(4242), None);
        assert!(hub.is_attached());
        assert_eq!(hub.desktop_pid(), Some(4242));
        assert!(hub.send_event(&json!({"event": "mcp.device.call"})));
        assert_eq!(sink.events.lock().unwrap().len(), 1);

        // Wrong session id does not detach active session
        assert!(!hub.detach(sid + 99));
        assert!(hub.is_attached());

        // Matching session id detaches & fires callbacks
        assert!(hub.detach(sid));
        assert!(!hub.is_attached());
        assert!(detached_fired.load(Ordering::SeqCst));
        assert!(!hub.send_event(&json!({"event": "after_detach"})));
    }

    #[test]
    fn daemon_settings_default_stops_mcp_on_exit() {
        let def = DaemonSettings::default();
        assert!(!def.keep_daemon_on_exit);
        assert!(!def.auto_wake_ui_for_mcp);
    }
}
