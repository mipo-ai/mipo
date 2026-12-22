//! MIPO Remote v3 Headless Dual-Engine Subsystem running directly inside `mipo-ai-host`.
//!
//! Eliminates all legacy bottlenecks:
//! - Runs directly in the background host daemon (no Qt UI required, no `mipo.remote`
//!   sub-app required on the target machine, never blocks Qt's main thread).
//! - Engine 1 (Permission-free, Lock-screen safe): Persistent `portable-pty` interactive
//!   terminal + structured streaming AI Agent adapters (Claude `stream-json`, Codex JSONL,
//!   ACP JSON-RPC 2.0 with live remote permission approvals).
//! - Engine 2 (Cross-platform Visual Direct Control): Native ScreenCaptureKit (macOS 14+),
//!   Win32 `PrintWindow(PW_RENDERFULLCONTENT)` + `BitBlt` (Windows), and pure-Rust `x11rb`
//!   (Linux), with adaptive hash-skipped continuous streaming over WebSocket.

pub mod agent_protocol;
pub mod approval_store;
pub mod ios_bridge;
pub mod probe;
pub mod pty_session;
pub mod screen_engine;
pub mod stream_client;
pub mod worktree;

/// Prevent Windows GUI-subsystem host (`mipo-ai-host.exe`) from flashing visible
/// console (`conhost.exe` / Windows Terminal) windows whenever spawning CLI tools
/// such as `wsl.exe`, `git`, `claude`, `codex`, `opencode`, or `.cmd` shims.
pub(crate) fn hide_console_window(cmd: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

/// Build a `std::process::Command` that executes `.cmd` / `.bat` wrappers via
/// `cmd.exe /C` on Windows while always applying `CREATE_NO_WINDOW`.
pub(crate) fn hidden_cli_command(program: &str) -> std::process::Command {
    #[cfg(windows)]
    {
        let low = program.trim().to_ascii_lowercase();
        let mut cmd = if low.ends_with(".cmd") || low.ends_with(".bat") {
            let mut c = std::process::Command::new("cmd.exe");
            c.args(["/C", program]);
            c
        } else {
            std::process::Command::new(program)
        };
        hide_console_window(&mut cmd);
        cmd
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new(program)
    }
}

use agent_protocol::AgentSessionManager;
use pty_session::{EventSink, PtyManager};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn monotonic_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

type StreamEmitter = Arc<dyn Fn(u64, Value) + Send + Sync>;

#[derive(Clone, Default)]
struct AgentUiState {
    draft_text: String,
    project_dir: String,
    active_window_id: String,
    active_window_title: String,
    active_conversation_id: String,
    active_conversation_title: String,
    recent_events: Vec<String>,
}

struct ActiveStream {
    emitter: StreamEmitter,
    screen_stop: Option<Arc<AtomicBool>>,
}

pub struct RemoteEngine {
    pty: PtyManager,
    agents: AgentSessionManager,
    ui_states: Mutex<HashMap<String, AgentUiState>>,
    streams: Arc<Mutex<HashMap<u64, ActiveStream>>>,
    last_input_ms: Arc<AtomicU64>,
}

static GLOBAL_ENGINE: OnceLock<Arc<RemoteEngine>> = OnceLock::new();

pub fn global_engine() -> Arc<RemoteEngine> {
    Arc::clone(GLOBAL_ENGINE.get_or_init(|| Arc::new(RemoteEngine::new())))
}

fn failure(code: &str, message: impl Into<String>) -> Value {
    json!({
        "ok": false,
        "errorCode": code,
        "code": code,
        "message": message.into(),
    })
}

fn wrap_screen_result(res: Value, fallback_err: &str) -> Value {
    if !res["ok"].as_bool().unwrap_or(false) {
        let code = res["code"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or("WINDOW_ACTION_FAILED");
        let pane = res["permissionPane"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .or_else(|| {
                if code == "ACCESSIBILITY_REQUIRED" {
                    Some("accessibility".to_owned())
                } else {
                    None
                }
            });
        let adhoc = res["adhocSigned"].as_bool().unwrap_or(false);
        let raw_detail = res["detail"].as_str().map(str::trim).unwrap_or("");
        let detail = if !raw_detail.is_empty() {
            raw_detail.to_owned()
        } else if code == "ACCESSIBILITY_REQUIRED" || pane.as_deref() == Some("accessibility") {
            if adhoc {
                "目标 Mac 未授予 MIPO HUB「辅助功能」权限（更新临时签名版本后需在系统设置 → 隐私与安全性 → 辅助功能中选中 MIPO HUB 点「-」移除再重新「+」添加，或关闭再重新开启）。请点击「打开授权设置」。".to_owned()
            } else {
                "目标 Mac 未授予 MIPO HUB「辅助功能」权限，无法模拟鼠标或键盘操作。请点击右侧「打开授权设置」勾选 MIPO HUB 后重试。".to_owned()
            }
        } else {
            fallback_err.to_owned()
        };
        let mut out = failure(code, detail);
        if let Some(obj) = out.as_object_mut() {
            if let Some(p) = pane {
                let needs_ax = p == "accessibility";
                obj.insert("permissionNeeded".to_owned(), json!(true));
                obj.insert("permissionPane".to_owned(), json!(p));
                obj.insert("needsAccessibility".to_owned(), json!(needs_ax));
            }
            if adhoc {
                obj.insert("adhocSigned".to_owned(), json!(true));
            }
        }
        return out;
    }
    json!({
        "ok": true,
        "targetApp": res["matchedApp"].as_str().unwrap_or(""),
        "windowId": res["windowId"].as_str().unwrap_or(""),
        "windowTitle": res["windowTitle"].as_str().unwrap_or(""),
    })
}

impl RemoteEngine {
    fn new() -> Self {
        let streams: Arc<Mutex<HashMap<u64, ActiveStream>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let streams_for_sink = Arc::clone(&streams);
        let sink: EventSink = Arc::new(move |event: Value| {
            let targets: Vec<(u64, StreamEmitter)> = streams_for_sink
                .lock()
                .map(|g| g.iter().map(|(&id, s)| (id, Arc::clone(&s.emitter))).collect())
                .unwrap_or_default();
            for (sid, emit) in targets {
                (emit)(sid, event.clone());
            }
        });
        Self {
            pty: PtyManager::new(Arc::clone(&sink)),
            agents: AgentSessionManager::new(sink),
            ui_states: Mutex::new(HashMap::new()),
            streams,
            last_input_ms: Arc::new(AtomicU64::new(0)),
        }
    }

    fn touch_input(&self) {
        self.last_input_ms.store(monotonic_ms(), Ordering::Relaxed);
    }

    pub fn register_stream(&self, stream_id: u64, emitter: StreamEmitter) {
        if let Ok(mut map) = self.streams.lock() {
            map.insert(
                stream_id,
                ActiveStream {
                    emitter: Arc::clone(&emitter),
                    screen_stop: None,
                },
            );
        }
        // Immediately push host probe & capabilities snapshot on connect!
        let mut probe_payload = probe::build_probe_payload();
        if let Some(obj) = probe_payload.as_object_mut() {
            obj.insert("ptySessions".to_owned(), self.pty.list()["sessions"].clone());
            obj.insert(
                "agentSessions".to_owned(),
                self.agents.list()["sessions"].clone(),
            );
        }
        (emitter)(
            stream_id,
            json!({
                "kind": "host_ready",
                "probe": probe_payload,
            }),
        );
    }

    pub fn unregister_stream(&self, stream_id: u64) {
        if let Ok(mut map) = self.streams.lock()
            && let Some(mut st) = map.remove(&stream_id)
            && let Some(flag) = st.screen_stop.take()
        {
            flag.store(true, Ordering::Relaxed);
        }
    }

    fn emit_to_stream(&self, stream_id: u64, event: Value) {
        let emitter = self
            .streams
            .lock()
            .ok()
            .and_then(|g| g.get(&stream_id).map(|s| Arc::clone(&s.emitter)));
        if let Some(em) = emitter {
            (em)(stream_id, event);
        }
    }

    /// Handle a full-duplex streaming command arriving over `/mcp/device` or local loopback.
    pub fn handle_stream_cmd(&self, stream_id: u64, cmd: &Value) {
        let req_id = cmd
            .get("reqId")
            .or_else(|| cmd.get("id"))
            .cloned()
            .unwrap_or(Value::Null);
        let action = cmd["action"]
            .as_str()
            .or_else(|| cmd["op"].as_str())
            .unwrap_or("")
            .trim();
        let payload = cmd
            .get("payload")
            .filter(|v| v.is_object())
            .unwrap_or(cmd);

        if action == "screen_stream_start" {
            let res = self.start_screen_stream(stream_id, payload);
            self.emit_to_stream(
                stream_id,
                json!({ "kind": "cmd_reply", "reqId": req_id, "action": action, "result": res }),
            );
            return;
        }
        if action == "screen_stream_stop" {
            self.stop_screen_stream(stream_id);
            self.emit_to_stream(
                stream_id,
                json!({ "kind": "cmd_reply", "reqId": req_id, "action": action, "result": { "ok": true } }),
            );
            return;
        }

        let result = self.dispatch_action(action, payload);
        if !req_id.is_null() {
            self.emit_to_stream(
                stream_id,
                json!({
                    "kind": "cmd_reply",
                    "reqId": req_id,
                    "action": action,
                    "result": result,
                }),
            );
        }
    }

    fn stop_screen_stream(&self, stream_id: u64) {
        let mut any_active = false;
        if let Ok(mut map) = self.streams.lock() {
            if let Some(st) = map.get_mut(&stream_id)
                && let Some(flag) = st.screen_stop.take()
            {
                flag.store(true, Ordering::Relaxed);
            }
            any_active = map.values().any(|st| st.screen_stop.is_some());
        }
        if !any_active {
            screen_engine::stop_capture_session();
        }
    }

    fn start_screen_stream(&self, stream_id: u64, payload: &Value) -> Value {
        self.stop_screen_stream(stream_id);
        let stop_flag = Arc::new(AtomicBool::new(false));
        let emitter = {
            let Ok(mut map) = self.streams.lock() else {
                return failure("STREAM_NOT_FOUND", "流会话不可用");
            };
            let Some(st) = map.get_mut(&stream_id) else {
                return failure("STREAM_NOT_FOUND", "流会话未注册");
            };
            st.screen_stop = Some(Arc::clone(&stop_flag));
            Arc::clone(&st.emitter)
        };

        let agent_id = payload["agentId"].as_str().unwrap_or("desktop").trim().to_owned();
        let custom_app = payload["customAppName"].as_str().unwrap_or("").trim().to_owned();
        let win_id = payload["windowId"].as_str().unwrap_or("").trim().to_owned();
        let win_title = payload["windowTitle"].as_str().unwrap_or("").trim().to_owned();
        let scope = payload["scope"].as_str().unwrap_or("").trim().to_ascii_lowercase();
        let desktop_only = scope == "desktop" || win_id == "desktop" || agent_id == "desktop";
        let display_index = payload["displayIndex"].as_i64().unwrap_or(0) as i32;
        let max_w = payload["maxWidth"].as_i64().unwrap_or(1280).clamp(480, 1920) as i32;
        let quality = payload["quality"].as_i64().unwrap_or(60).clamp(25, 90) as i32;
        let fps = payload["fps"].as_u64().unwrap_or(12).clamp(1, 20);
        let active_interval = Duration::from_millis((1000 / fps).max(45));
        let (names, bundles) = probe::resolve_agent_candidates(&agent_id, &custom_app, false);
        let last_input_ref = Arc::clone(&self.last_input_ms);

        let _ = thread::Builder::new()
            .name(format!("mipo-scr-{stream_id}"))
            .spawn(move || {
                let mut last_hash = String::new();
                let mut static_streak = 0u32;
                let mut err_streak = 0u32;
                let mut last_seen_input = last_input_ref.load(Ordering::Relaxed);
                while !stop_flag.load(Ordering::Relaxed) {
                    let cap = screen_engine::capture_window(
                        &names,
                        &bundles,
                        &win_id,
                        &win_title,
                        max_w,
                        quality,
                        desktop_only,
                        display_index,
                    );
                    if !cap["ok"].as_bool().unwrap_or(false) {
                        err_streak += 1;
                        let wrapped = wrap_screen_result(cap, "画面抓取失败");
                        (emitter)(
                            stream_id,
                            json!({
                                "kind": "screen_error",
                                "code": wrapped["code"],
                                "message": wrapped["message"],
                                "permissionPane": wrapped["permissionPane"],
                                "permissionNeeded": wrapped["permissionNeeded"],
                                "needsAccessibility": wrapped["needsAccessibility"],
                                "adhocSigned": wrapped["adhocSigned"],
                                "error": wrapped,
                            }),
                        );
                        if wrapped["permissionNeeded"].as_bool().unwrap_or(false) || err_streak >= 3 {
                            break;
                        }
                        thread::sleep(Duration::from_millis(1200));
                        continue;
                    }
                    err_streak = 0;
                    let hash = screen_engine::frame_hash_from_thumb_b64(
                        cap["thumbBase64"].as_str().unwrap_or(""),
                    );
                    if hash != last_hash {
                        last_hash = hash.clone();
                        static_streak = 0;
                        let jpg_b64 = cap["jpegBase64"].as_str().unwrap_or("");
                        let bytes = (jpg_b64.len() * 3) / 4;
                        (emitter)(
                            stream_id,
                            json!({
                                "kind": "screen_frame",
                                "frameHash": hash,
                                "captureScope": cap["captureScope"],
                                "captureBackend": cap["captureBackend"],
                                "windowId": cap["windowId"],
                                "windowTitle": cap["windowTitle"],
                                "windowBounds": cap["windowBounds"],
                                "width": cap["width"],
                                "height": cap["height"],
                                "bytes": bytes,
                                "fps": fps,
                                "displayIndex": display_index,
                                "dataUrl": format!("data:image/jpeg;base64,{jpg_b64}"),
                                "capturedAt": crate::api::now_ms(),
                            }),
                        );
                    } else {
                        static_streak = static_streak.saturating_add(1);
                    }
                    let recent_input = monotonic_ms().saturating_sub(last_input_ref.load(Ordering::Relaxed)) < 2500;
                    let sleep_for = if recent_input || static_streak < 4 {
                        active_interval
                    } else if static_streak < 12 {
                        Duration::from_millis(250)
                    } else if static_streak < 24 {
                        Duration::from_millis(550)
                    } else {
                        Duration::from_millis(850)
                    };
                    let mut slept = Duration::ZERO;
                    while slept < sleep_for && !stop_flag.load(Ordering::Relaxed) {
                        let cur_in = last_input_ref.load(Ordering::Relaxed);
                        if cur_in != last_seen_input {
                            last_seen_input = cur_in;
                            break;
                        }
                        let step = Duration::from_millis(35).min(sleep_for - slept);
                        thread::sleep(step);
                        slept += step;
                    }
                }
                screen_engine::stop_capture_session();
            });

        json!({ "ok": true, "streaming": true, "fps": fps, "displayIndex": display_index })
    }

    fn append_event(&self, agent_id: &str, line: &str) {
        let mut map = self.ui_states.lock().unwrap();
        let st = map.entry(agent_id.to_owned()).or_default();
        st.recent_events.push(line.to_owned());
        while st.recent_events.len() > 40 {
            st.recent_events.remove(0);
        }
    }

    /// Unified synchronous action dispatcher (handles BOTH legacy `/v1/remote-agent/call`
    /// actions and new v3 PTY / Streaming Agent / Cross-Platform Screen actions).
    pub fn dispatch_action(&self, action: &str, payload: &Value) -> Value {
        let act = action.trim();
        match act {
            "probe" | "capabilities" => {
                let mut p = probe::build_probe_payload();
                if let Some(obj) = p.as_object_mut() {
                    obj.insert("ptySessions".to_owned(), self.pty.list()["sessions"].clone());
                    obj.insert(
                        "agentSessions".to_owned(),
                        self.agents.list()["sessions"].clone(),
                    );
                }
                return p;
            }
            "list_dirs" => {
                return probe::list_directory(
                    payload["path"].as_str().unwrap_or(""),
                    payload["envId"].as_str().unwrap_or("native"),
                );
            }
            // ---- Engine 1A: Persistent Interactive PTY Terminal ----
            "pty_open" => return self.pty.open(payload),
            "pty_write" => return self.pty.write(payload),
            "pty_resize" => return self.pty.resize(payload),
            "pty_read" => return self.pty.read(payload),
            "pty_list" => return self.pty.list(),
            "pty_close" => return self.pty.close(payload),

            // ---- Engine 1B: Structured Streaming AI Agent (Claude / Codex / ACP / CLI) ----
            "agent_start" => {
                if payload["useWorktree"].as_bool().unwrap_or(false) {
                    let wt = worktree::worktree_create(payload);
                    if !wt["ok"].as_bool().unwrap_or(false) {
                        return wt;
                    }
                    let mut patched = payload.clone();
                    if let Some(obj) = patched.as_object_mut() {
                        obj.insert("projectDir".to_owned(), wt["path"].clone());
                    }
                    let mut res = self.agents.start(&patched);
                    if let Some(obj) = res.as_object_mut() {
                        obj.insert("worktreePath".to_owned(), wt["path"].clone());
                        obj.insert("worktreeBranch".to_owned(), wt["branch"].clone());
                        obj.insert("worktrees".to_owned(), wt["worktrees"].clone());
                    }
                    return res;
                }
                return self.agents.start(payload);
            }
            "agent_send" => return self.agents.send(payload),
            "agent_approve" => return self.agents.approve(payload),
            "agent_stop" => return self.agents.stop(payload),
            "agent_close" => return self.agents.close(payload),
            "agent_read" | "agent_events" => return self.agents.read(payload),
            "agent_list" => return self.agents.list(),

            // ---- Engine 1C: Git Worktree Isolation & Diff Review ----
            "git_status" => return worktree::git_status(payload),
            "git_diff" => return worktree::git_diff(payload),
            "worktree_list" => return worktree::worktree_list(payload),
            "worktree_create" => return worktree::worktree_create(payload),
            "worktree_remove" => return worktree::worktree_remove(payload),
            "worktree_merge" => return worktree::worktree_merge(payload),

            // ---- Engine 1D: Remote Mac iOS Simulator Bridge (for Windows/Linux mipo.emulator) ----
            "ios_sim_dispatch" => return ios_bridge::dispatch(payload),

            // ---- Unified Mobile Approval Inbox, Automation Triggers & Browser Takeover ----
            "approval_list" => return approval_store::list_approvals(payload),
            "approval_decide" => return approval_store::decide_approval(payload),
            "automation_status" => return approval_store::automation_status(),
            "automation_trigger" => return approval_store::trigger_automation(payload),
            "browser_takeover_status" => return approval_store::browser_takeover_status(),
            "browser_resume" => return approval_store::browser_resume(payload),

            "open_permission_settings" => {
                if cfg!(target_os = "macos") {
                    let pane = payload["pane"].as_str().unwrap_or("accessibility").trim();
                    let prompt = payload["prompt"].as_bool().unwrap_or(true);
                    let opened = screen_engine::open_privacy_settings(pane, prompt);
                    let info = screen_engine::os_info();
                    return json!({
                        "ok": opened,
                        "opened": opened,
                        "pane": pane,
                        "accessibilityGranted": info.ax_granted,
                        "screenCaptureGranted": info.screen_granted,
                        "message": if opened {
                            "已在目标电脑打开系统隐私权限设置，请勾选允许 MIPO HUB 后重试"
                        } else {
                            "无法直接打开系统设置，请手动在系统设置 → 隐私与安全性中授权 MIPO HUB"
                        }
                    });
                }
                return json!({ "ok": true, "message": "当前系统无需额外 macOS 隐私授权" });
            }
            "permission_guide" => {
                let info = screen_engine::os_info();
                return json!({
                    "ok": true,
                    "os": probe::platform_name(),
                    "osVersion": info.version,
                    "accessibilityGranted": info.ax_granted,
                    "screenCaptureGranted": info.screen_granted,
                    "message": "使用「Agent 对话」或「远程终端」无需任何系统辅助/录屏权限；仅可视化查看屏幕时需要对应系统权限。"
                });
            }
            _ => {}
        }

        let agent_id = payload["agentId"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("codex");
        let custom_app = payload["customAppName"].as_str().unwrap_or("").trim();
        let (names, bundles) = probe::resolve_agent_candidates(agent_id, custom_app, false);
        let op = payload["op"].as_str().unwrap_or("").trim().to_ascii_lowercase();
        let effective_op = if act == "quick_action" { op.as_str() } else { act };

        match effective_op {
            "sync_draft" => {
                let text: String = payload["text"].as_str().unwrap_or("").chars().take(8000).collect();
                let mut map = self.ui_states.lock().unwrap();
                let st = map.entry(agent_id.to_owned()).or_default();
                st.draft_text = text.clone();
                if let Some(p) = payload["projectDir"].as_str().filter(|s| !s.trim().is_empty()) {
                    st.project_dir = p.trim().to_owned();
                }
                json!({ "ok": true, "synced": true, "agentId": agent_id, "length": text.chars().count(), "text": text })
            }
            "send_input" => {
                let text = payload["text"].as_str().unwrap_or("");
                if text.trim().is_empty() {
                    return failure("EMPTY_INPUT", "输入内容不能为空");
                }
                let channel = payload["channel"].as_str().unwrap_or("").trim().to_ascii_lowercase();
                if channel == "stream" || channel == "cli" {
                    return self.agents.send(payload);
                }
                let auto_submit = payload["autoSubmit"].as_bool().unwrap_or(true);
                let mut win_id = payload["windowId"].as_str().unwrap_or("").trim().to_owned();
                let win_title = payload["windowTitle"].as_str().unwrap_or("").trim();
                let scope = payload["scope"].as_str().unwrap_or("").trim().to_ascii_lowercase();
                let is_desktop = agent_id == "desktop" || win_id == "desktop" || scope == "desktop";
                if is_desktop {
                    win_id = "desktop".to_owned();
                }
                let use_anchor = payload["useAnchor"].as_bool().unwrap_or(false);
                let ax = payload["anchorX"].as_f64().unwrap_or(-1.0);
                let ay = payload["anchorY"].as_f64().unwrap_or(-1.0);
                self.touch_input();
                self.append_event(agent_id, &format!("-> GUI 输入 ({}B)", text.len()));
                let (full_names, full_bundles) = probe::resolve_agent_candidates(agent_id, custom_app, true);
                let res = if is_desktop || !win_id.is_empty() || use_anchor {
                    screen_engine::send_window(
                        &full_names,
                        &full_bundles,
                        &win_id,
                        if is_desktop && win_title.is_empty() { "Desktop" } else { win_title },
                        "text",
                        text,
                        auto_submit,
                        use_anchor,
                        ax,
                        ay,
                    )
                } else {
                    screen_engine::gui_inject(&full_names, &full_bundles, text, "paste", auto_submit)
                };
                let mut wrapped = wrap_screen_result(res, "远程桌面窗口输入失败");
                if wrapped["ok"].as_bool().unwrap_or(false)
                    && let Some(obj) = wrapped.as_object_mut()
                {
                    obj.insert("channelUsed".to_owned(), json!("gui"));
                    obj.insert("autoSubmit".to_owned(), json!(auto_submit));
                    obj.insert("echoedText".to_owned(), json!(text));
                }
                wrapped
            }
            "list_displays" => {
                json!({
                    "ok": true,
                    "displays": screen_engine::list_displays(),
                })
            }
            "clipboard_get" => screen_engine::clipboard_get(),
            "clipboard_set" => {
                let text = payload["text"].as_str().unwrap_or("");
                if text.is_empty() {
                    return failure("EMPTY_CLIPBOARD", "剪贴板文本不能为空");
                }
                screen_engine::clipboard_set(text)
            }
            "list_windows" => {
                let st = self.ui_states.lock().unwrap().get(agent_id).cloned().unwrap_or_default();
                json!({
                    "ok": true,
                    "windows": screen_engine::list_windows(&names, &bundles),
                    "activeWindowId": st.active_window_id,
                    "activeWindowTitle": st.active_window_title,
                })
            }
            "focus_window" => {
                let r = screen_engine::focus_window(
                    &names,
                    &bundles,
                    payload["windowId"].as_str().unwrap_or("").trim(),
                    payload["windowTitle"].as_str().unwrap_or("").trim(),
                );
                if r["ok"].as_bool().unwrap_or(false) {
                    let mut map = self.ui_states.lock().unwrap();
                    let st = map.entry(agent_id.to_owned()).or_default();
                    st.active_window_id = r["windowId"].as_str().unwrap_or("").to_owned();
                    st.active_window_title = r["windowTitle"].as_str().unwrap_or("").to_owned();
                }
                wrap_screen_result(r, "切换聚焦窗口失败")
            }
            "window_click" => {
                let Some(x) = payload["x"].as_f64() else {
                    return failure("INVALID_COORDS", "坐标必须在 [0, 1] 范围内");
                };
                let Some(y) = payload["y"].as_f64() else {
                    return failure("INVALID_COORDS", "坐标必须在 [0, 1] 范围内");
                };
                let btn = payload["button"].as_str().unwrap_or("left").trim();
                let display_index = payload["displayIndex"].as_i64().unwrap_or(0) as i32;
                let req_win_id = payload["windowId"].as_str().unwrap_or("").trim();
                let eff_win_id = if req_win_id.is_empty() && agent_id == "desktop" { "desktop" } else { req_win_id };
                self.touch_input();
                let r = screen_engine::click_window(
                    &names,
                    &bundles,
                    eff_win_id,
                    payload["windowTitle"].as_str().unwrap_or("").trim(),
                    x.clamp(0.0, 1.0),
                    y.clamp(0.0, 1.0),
                    btn,
                    true,
                    display_index,
                );
                wrap_screen_result(r, "远程窗口点击失败")
            }
            "mouse_move" | "mouse_down" | "mouse_up" => {
                let Some(x) = payload["x"].as_f64() else {
                    return failure("INVALID_COORDS", "坐标必须在 [0, 1] 范围内");
                };
                let Some(y) = payload["y"].as_f64() else {
                    return failure("INVALID_COORDS", "坐标必须在 [0, 1] 范围内");
                };
                let btn = payload["button"].as_str().unwrap_or("left").trim();
                let display_index = payload["displayIndex"].as_i64().unwrap_or(0) as i32;
                let kind = match effective_op {
                    "mouse_down" => "down",
                    "mouse_up" => "up",
                    _ if payload["dragging"].as_bool().unwrap_or(false) => "drag",
                    _ => "move",
                };
                self.touch_input();
                let r = screen_engine::mouse_event(
                    display_index,
                    kind,
                    x.clamp(0.0, 1.0),
                    y.clamp(0.0, 1.0),
                    btn,
                );
                wrap_screen_result(r, "远程鼠标操作失败")
            }
            "window_scroll" => {
                let req_win_id = payload["windowId"].as_str().unwrap_or("").trim();
                let eff_win_id = if req_win_id.is_empty() && agent_id == "desktop" { "desktop" } else { req_win_id };
                let display_index = payload["displayIndex"].as_i64().unwrap_or(0) as i32;
                self.touch_input();
                let r = screen_engine::scroll_window(
                    &names,
                    &bundles,
                    eff_win_id,
                    payload["windowTitle"].as_str().unwrap_or("").trim(),
                    payload["x"].as_f64().unwrap_or(0.5).clamp(0.0, 1.0),
                    payload["y"].as_f64().unwrap_or(0.5).clamp(0.0, 1.0),
                    payload["deltaX"].as_i64().unwrap_or(0) as i32,
                    payload["deltaY"].as_i64().unwrap_or(-120) as i32,
                    display_index,
                );
                wrap_screen_result(r, "远程窗口滚动失败")
            }
            "window_key" => {
                let key = payload["key"].as_str().unwrap_or("").trim();
                let req_win_id = payload["windowId"].as_str().unwrap_or("").trim();
                let eff_win_id = if req_win_id.is_empty() && agent_id == "desktop" { "desktop" } else { req_win_id };
                self.touch_input();
                let r = screen_engine::send_window(
                    &names,
                    &bundles,
                    eff_win_id,
                    payload["windowTitle"].as_str().unwrap_or("").trim(),
                    "key",
                    key,
                    false,
                    false,
                    -1.0,
                    -1.0,
                );
                wrap_screen_result(r, "发送远程快捷键失败")
            }
            "capture_view" => {
                let max_w = payload["maxWidth"].as_i64().unwrap_or(1280).clamp(320, 1920) as i32;
                let quality = payload["quality"].as_i64().unwrap_or(60).clamp(20, 90) as i32;
                let display_index = payload["displayIndex"].as_i64().unwrap_or(0) as i32;
                let win_id = payload["windowId"].as_str().unwrap_or("").trim();
                let win_title = payload["windowTitle"].as_str().unwrap_or("").trim();
                let scope = payload["scope"].as_str().unwrap_or("").trim().to_ascii_lowercase();
                let last_hash = payload["lastHash"].as_str().unwrap_or("").trim();
                let force = payload["force"].as_bool().unwrap_or(false);
                let desktop_only = scope == "desktop" || win_id == "desktop" || agent_id == "desktop";

                let cap = screen_engine::capture_window(
                    &names,
                    &bundles,
                    win_id,
                    win_title,
                    max_w,
                    quality,
                    desktop_only,
                    display_index,
                );
                if !cap["ok"].as_bool().unwrap_or(false) {
                    return wrap_screen_result(cap, "当前环境无法抓取目标画面");
                }
                let frame_hash = screen_engine::frame_hash_from_thumb_b64(
                    cap["thumbBase64"].as_str().unwrap_or(""),
                );
                if !force && !last_hash.is_empty() && last_hash == frame_hash {
                    return json!({
                        "ok": true,
                        "unchanged": true,
                        "frameHash": frame_hash,
                        "captureScope": cap["captureScope"],
                        "captureBackend": cap["captureBackend"],
                        "windowId": cap["windowId"],
                        "windowTitle": cap["windowTitle"],
                        "windowBounds": cap["windowBounds"],
                        "width": cap["width"],
                        "height": cap["height"],
                        "bytes": 0,
                        "capturedAt": crate::api::now_ms(),
                    });
                }
                let jpg_b64 = cap["jpegBase64"].as_str().unwrap_or("");
                let bytes = (jpg_b64.len() * 3) / 4;
                json!({
                    "ok": true,
                    "unchanged": false,
                    "dataUrl": format!("data:image/jpeg;base64,{jpg_b64}"),
                    "frameHash": frame_hash,
                    "captureScope": cap["captureScope"],
                    "captureBackend": cap["captureBackend"],
                    "windowId": cap["windowId"],
                    "windowTitle": cap["windowTitle"],
                    "windowBounds": cap["windowBounds"],
                    "width": cap["width"],
                    "height": cap["height"],
                    "bytes": bytes,
                    "capturedAt": crate::api::now_ms(),
                })
            }
            "open_project_dir" => probe::open_project_dir(
                agent_id,
                payload["projectDir"].as_str().unwrap_or(""),
                custom_app,
            ),
            "read_dialogs" => json!({ "ok": true, "dialogs": screen_engine::inspect_dialogs(&names, &bundles) }),
            "click_dialog" => {
                let btn = payload["buttonLabel"].as_str().unwrap_or("").trim();
                let dlg = payload["dialogTitle"].as_str().unwrap_or("").trim();
                wrap_screen_result(
                    screen_engine::click_dialog(&names, &bundles, btn, dlg),
                    "点击远程弹框按钮失败",
                )
            }
            "list_conversations" => {
                let wins = screen_engine::list_windows(&names, &bundles);
                let convs = probe::scan_conversations(agent_id, &wins);
                let st = self.ui_states.lock().unwrap().get(agent_id).cloned().unwrap_or_default();
                json!({
                    "ok": true,
                    "conversations": convs,
                    "activeConversationId": st.active_conversation_id,
                    "activeConversationTitle": st.active_conversation_title,
                })
            }
            "select_conversation" => {
                let cid = payload["conversationId"].as_str().unwrap_or("").trim();
                let title = payload["title"].as_str().unwrap_or("").trim();
                let pdir = payload["projectDir"].as_str().unwrap_or("").trim();
                let mut map = self.ui_states.lock().unwrap();
                let st = map.entry(agent_id.to_owned()).or_default();
                st.active_conversation_id = cid.to_owned();
                st.active_conversation_title = title.to_owned();
                if !pdir.is_empty() {
                    st.project_dir = pdir.to_owned();
                }
                json!({ "ok": true, "conversationId": cid, "conversationTitle": title, "projectDir": pdir })
            }
            "new_conversation" | "new_chat" => {
                let mut map = self.ui_states.lock().unwrap();
                let st = map.entry(agent_id.to_owned()).or_default();
                st.active_conversation_id.clear();
                st.active_conversation_title = "新对话".to_owned();
                json!({ "ok": true, "conversationId": "", "conversationTitle": "新对话" })
            }
            "focus" => wrap_screen_result(screen_engine::gui_inject(&names, &bundles, "", "focus", false), "聚焦失败"),
            "approve" => wrap_screen_result(screen_engine::gui_inject(&names, &bundles, "", "enter", true), "发送确认失败"),
            "continue" => wrap_screen_result(screen_engine::gui_inject(&names, &bundles, "继续", "paste", true), "发送继续失败"),
            "stop" => wrap_screen_result(screen_engine::gui_inject(&names, &bundles, "", "escape", false), "发送中止失败"),
            "read_output" => {
                let wins = screen_engine::list_windows(&names, &bundles);
                let wt = wins.first().and_then(|w| w["title"].as_str()).unwrap_or("").to_owned();
                let dialogs = screen_engine::inspect_dialogs(&names, &bundles);
                let convs = probe::scan_conversations(agent_id, &wins);
                let st = self.ui_states.lock().unwrap().get(agent_id).cloned().unwrap_or_default();
                json!({
                    "ok": true,
                    "agentId": agent_id,
                    "windowTitle": wt,
                    "windows": wins,
                    "visibleText": "",
                    "cliOutput": "",
                    "draftMirror": st.draft_text,
                    "projectDir": st.project_dir,
                    "recentEvents": st.recent_events,
                    "dialogs": dialogs,
                    "conversations": convs,
                    "activeConversation": {
                        "id": st.active_conversation_id,
                        "title": if st.active_conversation_title.is_empty() { wt } else { st.active_conversation_title }
                    },
                    "ptySessions": self.pty.list()["sessions"],
                    "agentSessions": self.agents.list()["sessions"],
                    "capturedAt": crate::api::now_ms(),
                })
            }
            _ => failure("UNKNOWN_ACTION", format!("不支持的远程操作: {act}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_screen_result_surfaces_accessibility_guidance_instead_of_generic_failure() {
        let wrapped = wrap_screen_result(
            json!({
                "ok": false,
                "code": "ACCESSIBILITY_REQUIRED",
                "adhocSigned": true,
            }),
            "远程窗口点击失败",
        );
        assert_eq!(wrapped["ok"], false);
        assert_eq!(wrapped["code"], "ACCESSIBILITY_REQUIRED");
        assert_eq!(wrapped["permissionPane"], "accessibility");
        assert_eq!(wrapped["needsAccessibility"], true);
        let msg = wrapped["message"].as_str().unwrap_or("");
        assert!(msg.contains("辅助功能"), "unexpected msg: {msg}");
        assert!(!msg.contains("远程窗口点击失败"), "should not fall back to generic message");
    }

    #[test]
    fn dispatch_action_validates_mouse_coords_and_clipboard_and_lists_displays() {
        let engine = RemoteEngine::new();
        let bad_click = engine.dispatch_action("window_click", &json!({ "y": 0.5 }));
        assert_eq!(bad_click["ok"], false);
        assert_eq!(bad_click["code"], "INVALID_COORDS");

        let bad_move = engine.dispatch_action("mouse_move", &json!({ "x": 0.5 }));
        assert_eq!(bad_move["ok"], false);
        assert_eq!(bad_move["code"], "INVALID_COORDS");

        let empty_clip = engine.dispatch_action("clipboard_set", &json!({ "text": "" }));
        assert_eq!(empty_clip["ok"], false);
        assert_eq!(empty_clip["code"], "EMPTY_CLIPBOARD");

        let displays = engine.dispatch_action("list_displays", &json!({}));
        assert_eq!(displays["ok"], true);
        assert!(displays["displays"].is_array());

        let auto_status = engine.dispatch_action("automation_status", &json!({}));
        assert_eq!(auto_status["ok"], true);
        assert!(auto_status["workflows"].is_array());

        let bad_trigger = engine.dispatch_action("automation_trigger", &json!({ "workflow": "unknown_wf" }));
        assert_eq!(bad_trigger["ok"], false);
        assert_eq!(bad_trigger["code"], "INVALID_WORKFLOW");

        let bad_decide = engine.dispatch_action("approval_decide", &json!({ "id": "", "decision": "approve" }));
        assert_eq!(bad_decide["ok"], false);
        assert_eq!(bad_decide["code"], "INVALID_ARGUMENT");

        let takeover = engine.dispatch_action("browser_takeover_status", &json!({}));
        assert_eq!(takeover["ok"], true);
    }
}
