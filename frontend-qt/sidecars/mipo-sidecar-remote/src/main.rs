//! MIPO Remote (`mipo.remote`) MAPS v4 native sidecar.
//! Agent probing, WSL integration, conversation scanning, CLI dispatch,
//! and native window control/capture over JSON-RPC 2.0 stdio.

mod platform;
mod sessions;
#[cfg(windows)]
mod win_native;
mod wsl;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use mipo_sidecar_rpc::{RpcContext, RpcErr, SidecarHandler, now_ms, serve_stdio};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

#[derive(Clone, Default)]
struct RemoteSessionState {
    draft_text: String,
    project_dir: String,
    active_conversation_id: String,
    active_conversation_title: String,
    active_window_id: String,
    active_window_title: String,
    env_id: String,
    distro: String,
    last_cli_output: String,
    recent_events: Vec<String>,
    draft_updated_at_ms: i64,
}

struct AgentProbeSpec {
    id: &'static str,
    name: &'static str,
    short_tag: &'static str,
    accent: &'static str,
    default_style: &'static str,
    default_channel: &'static str,
    description: &'static str,
    app_bundles: &'static [&'static str],
    cli_bins: &'static [&'static str],
    process_names: &'static [&'static str],
    bundle_ids: &'static [&'static str],
}

const BUILTIN_SPECS: &[AgentProbeSpec] = &[
    AgentProbeSpec {
        id: "codex",
        name: "Codex",
        short_tag: "CDX",
        accent: "#10B981",
        default_style: "codex",
        default_channel: "hybrid",
        description: "CLI / 桌面端",
        app_bundles: &["Codex.app", "ChatGPT.app"],
        cli_bins: &["codex"],
        process_names: &["Codex", "ChatGPT", "codex"],
        bundle_ids: &["com.openai.codex", "com.openai.chat"],
    },
    AgentProbeSpec {
        id: "antigravity",
        name: "Antigravity",
        short_tag: "AG",
        accent: "#6366F1",
        default_style: "antigravity",
        default_channel: "gui",
        description: "AI 工作台",
        app_bundles: &["Antigravity.app"],
        cli_bins: &["antigravity"],
        process_names: &["Antigravity"],
        bundle_ids: &["com.google.antigravity"],
    },
    AgentProbeSpec {
        id: "workbuddy",
        name: "WorkBuddy",
        short_tag: "WB",
        accent: "#F59E0B",
        default_style: "codex",
        default_channel: "gui",
        description: "智能协作与代码助手",
        app_bundles: &["WorkBuddy.app", "Workbuddy.app"],
        cli_bins: &["workbuddy"],
        process_names: &["WorkBuddy", "Workbuddy"],
        bundle_ids: &[],
    },
    AgentProbeSpec {
        id: "deepseek",
        name: "DeepSeek",
        short_tag: "DS",
        accent: "#3B82F6",
        default_style: "codex",
        default_channel: "hybrid",
        description: "桌面端 / 模型终端",
        app_bundles: &["DeepSeek.app"],
        cli_bins: &["deepseek"],
        process_names: &["DeepSeek", "deepseek"],
        bundle_ids: &[],
    },
    AgentProbeSpec {
        id: "claude-code",
        name: "Claude Code",
        short_tag: "CC",
        accent: "#D97706",
        default_style: "codex",
        default_channel: "hybrid",
        description: "CLI / 桌面端",
        app_bundles: &["Claude.app"],
        cli_bins: &["claude"],
        process_names: &["Claude", "claude"],
        bundle_ids: &["com.anthropic.claudefordesktop"],
    },
    AgentProbeSpec {
        id: "cursor",
        name: "Cursor",
        short_tag: "CUR",
        accent: "#06B6D4",
        default_style: "antigravity",
        default_channel: "gui",
        description: "AI 代码编辑器",
        app_bundles: &["Cursor.app"],
        cli_bins: &["cursor"],
        process_names: &["Cursor"],
        bundle_ids: &["com.todesktop.230313mzl4w4u92"],
    },
];

fn find_spec(agent_id: &str) -> Option<&'static AgentProbeSpec> {
    BUILTIN_SPECS.iter().find(|s| s.id == agent_id)
}

fn failure(code: &str, message: impl Into<String>) -> Value {
    json!({
        "ok": false,
        "errorCode": code,
        "message": message.into()
    })
}

fn mac_settings_path_for_major(major: i64, pane: &str) -> String {
    let key = pane.trim().to_ascii_lowercase();
    let base = if major <= 12 {
        "系统偏好设置 → 安全性与隐私 → 隐私"
    } else if major >= 27 {
        "系统设置 → 隐私与安全"
    } else {
        "系统设置 → 隐私与安全性"
    };
    if key == "automation" {
        return format!("{base} → 自动化");
    }
    if key == "screen" {
        let screen_pane = if major <= 13 {
            "屏幕录制"
        } else {
            "录屏与系统录音"
        };
        return format!("{base} → {screen_pane}");
    }
    let ax_pane = if major >= 27 {
        "设备控制和数据访问"
    } else {
        "辅助功能"
    };
    format!("{base} → {ax_pane}")
}

fn mac_permission_message_for_major(
    major: i64,
    version_str: &str,
    pane: &str,
    adhoc_signed: bool,
) -> String {
    let key = pane.trim().to_ascii_lowercase();
    let ver_tag = if !version_str.trim().is_empty() {
        format!("macOS {}", version_str.trim())
    } else if major > 0 {
        format!("macOS {major}")
    } else {
        "macOS".to_owned()
    };
    let path = mac_settings_path_for_major(major, &key);
    if key == "automation" {
        return format!("当前目标电脑为 {ver_tag}：请在「{path}」中允许 MIPO HUB 控制 System Events 及目标应用");
    }
    if key == "screen" {
        return format!("当前目标电脑为 {ver_tag}：请在「{path}」中允许 MIPO HUB 获取桌面画面");
    }
    let adhoc_hint = if adhoc_signed {
        "（检测到本机 MIPO HUB 为更新后的临时签名版本：若系统列表里开关看似已打开但内核仍返回未授权，请先选中 MIPO HUB 点击「-」移除旧条目后再重新「+」添加，或关闭开关后重新开启）"
    } else {
        ""
    };
    if major >= 27 {
        format!("当前目标电脑为 {ver_tag}（新系统已将原“辅助功能”合并更名）：请在「{path}」中允许 MIPO HUB 控制窗口{adhoc_hint}")
    } else {
        format!("当前目标电脑为 {ver_tag}：请在「{path}」中允许 MIPO HUB 控制窗口{adhoc_hint}")
    }
}

fn host_name() -> String {
    if let Ok(h) = std::env::var("HOSTNAME").or_else(|_| std::env::var("COMPUTERNAME"))
        && !h.trim().is_empty()
    {
        return h.trim().to_owned();
    }
    #[cfg(unix)]
    {
        if let Ok(out) = std::process::Command::new("/bin/hostname").output() {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
            if !s.is_empty() {
                return s;
            }
        }
    }
    "localhost".to_owned()
}

fn resolve_agent_candidates(
    agent_id: &str,
    custom_app_name: &str,
    include_bundle_stems: bool,
) -> (Vec<String>, Vec<String>) {
    let custom = custom_app_name.trim();
    if !custom.is_empty() {
        return (vec![custom.to_owned()], Vec::new());
    }
    if let Some(spec) = find_spec(agent_id) {
        let mut names: Vec<String> = spec.process_names.iter().map(|s| (*s).to_owned()).collect();
        if include_bundle_stems {
            for b in spec.app_bundles {
                let stem = Path::new(b)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("");
                if !stem.is_empty() && !names.iter().any(|n| n == stem) {
                    names.push(stem.to_owned());
                }
            }
        }
        let bundles = spec.bundle_ids.iter().map(|s| (*s).to_owned()).collect();
        (names, bundles)
    } else {
        (vec![agent_id.to_owned()], Vec::new())
    }
}

fn wrap_window_action_result(res: Value, fallback_err: &str) -> Value {
    if !res["ok"].as_bool().unwrap_or(false) {
        let code = res["code"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or("WINDOW_ACTION_FAILED");
        let detail = res["detail"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or(fallback_err);
        let mut err = failure(code, detail);
        if cfg!(target_os = "macos") && res["permissionNeeded"].as_bool().unwrap_or(false) {
            let os_info = platform::mac_os_info();
            let pane = res["permissionPane"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or("accessibility");
            let adhoc = res["adhocSigned"].as_bool().unwrap_or(false);
            err = failure(
                code,
                mac_permission_message_for_major(os_info.major, &os_info.version, pane, adhoc),
            );
            if let Some(obj) = err.as_object_mut() {
                obj.insert("needsAccessibility".to_owned(), Value::Bool(pane == "accessibility"));
                obj.insert("adhocSigned".to_owned(), Value::Bool(adhoc));
                obj.insert("permissionPane".to_owned(), json!(pane));
                obj.insert(
                    "settingsPath".to_owned(),
                    json!(mac_settings_path_for_major(os_info.major, pane)),
                );
                obj.insert("osVersion".to_owned(), json!(os_info.version));
                obj.insert("macosMajor".to_owned(), json!(os_info.major));
            }
        }
        return err;
    }
    json!({
        "ok": true,
        "targetApp": res["matchedApp"].as_str().unwrap_or(""),
        "windowId": res["windowId"].as_str().unwrap_or(""),
        "windowTitle": res["windowTitle"].as_str().unwrap_or("")
    })
}

fn inject_gui_via_platform(
    names: &[String],
    bundles: &[String],
    text: &str,
    auto_submit: bool,
    key_mode: &str,
) -> Value {
    if names.is_empty() && bundles.is_empty() {
        return failure("TARGET_MISSING", "未指定目标桌面应用名称");
    }
    let res = platform::gui_inject(names, bundles, text, key_mode, auto_submit);
    if !res["ok"].as_bool().unwrap_or(false) {
        let code = res["code"].as_str().unwrap_or("GUI_INJECT_FAILED");
        let detail = res["detail"].as_str().unwrap_or("");
        if code == "TARGET_APP_NOT_FOUND" || code == "TARGET_APP_NOT_RUNNING" {
            return failure(code, format!("目标电脑未安装或无法唤醒桌面应用：{detail}"));
        }
        if cfg!(target_os = "macos") && code == "ACCESSIBILITY_REQUIRED" {
            let os_info = platform::mac_os_info();
            let adhoc = res["adhocSigned"].as_bool().unwrap_or(false);
            let msg = mac_permission_message_for_major(
                os_info.major,
                &os_info.version,
                "accessibility",
                adhoc,
            );
            let mut err = failure("ACCESSIBILITY_REQUIRED", msg);
            if let Some(obj) = err.as_object_mut() {
                obj.insert("needsAccessibility".to_owned(), Value::Bool(true));
                obj.insert("axGranted".to_owned(), json!(res["axGranted"].as_bool().unwrap_or(false)));
                obj.insert("adhocSigned".to_owned(), Value::Bool(adhoc));
                obj.insert("matchedApp".to_owned(), json!(res["matchedApp"].as_str().unwrap_or("")));
                obj.insert("rawDetail".to_owned(), json!(detail));
                obj.insert("permissionPane".to_owned(), json!("accessibility"));
                obj.insert(
                    "settingsPath".to_owned(),
                    json!(mac_settings_path_for_major(os_info.major, "accessibility")),
                );
                obj.insert("osVersion".to_owned(), json!(os_info.version));
                obj.insert("macosMajor".to_owned(), json!(os_info.major));
            }
            return err;
        }
        return failure(
            if code.is_empty() { "GUI_INJECT_FAILED" } else { code },
            if detail.is_empty() { "原生窗口控制注入失败" } else { detail },
        );
    }
    json!({
        "ok": true,
        "channelUsed": "gui",
        "targetApp": res["matchedApp"].as_str().unwrap_or(""),
        "axGranted": res["axGranted"].as_bool().unwrap_or(true),
        "autoSubmit": auto_submit
    })
}

struct RemoteSidecar {
    states: Mutex<HashMap<String, RemoteSessionState>>,
}

impl RemoteSidecar {
    fn new() -> Self {
        Self {
            states: Mutex::new(HashMap::new()),
        }
    }

    fn append_event(&self, agent_id: &str, line: &str) {
        let mut map = self.states.lock().unwrap();
        let st = map.entry(agent_id.to_owned()).or_default();
        let iso = mipo_sidecar_rpc::now_iso_utc();
        let ts = iso.get(11..19).unwrap_or("00:00:00");
        st.recent_events.push(format!("[{ts}] {line}"));
        while st.recent_events.len() > 40 {
            st.recent_events.remove(0);
        }
    }

    fn probe(&self) -> Value {
        let mut agents = Vec::new();
        for s in BUILTIN_SPECS {
            let bundle_path = wsl::find_remote_app_bundle_path(s.app_bundles);
            let mut cli_path = String::new();
            for bin in s.cli_bins {
                cli_path = wsl::find_remote_cli_executable(bin);
                if !cli_path.is_empty() {
                    break;
                }
            }
            let running = wsl::is_remote_process_running_by_names(s.process_names);
            let installed = !bundle_path.is_empty() || !cli_path.is_empty() || running;
            agents.push(json!({
                "id": s.id,
                "name": s.name,
                "shortTag": s.short_tag,
                "accent": s.accent,
                "defaultStyle": s.default_style,
                "defaultChannel": s.default_channel,
                "description": s.description,
                "appPath": bundle_path,
                "cliPath": cli_path,
                "installed": installed,
                "running": running
            }));
        }

        let mut recent_projects = wsl::scan_recent_workspace_projects();
        for wv in wsl::scan_wsl_recent_projects() {
            if recent_projects.len() >= 32 {
                break;
            }
            recent_projects.push(wv);
        }
        let os_info = platform::mac_os_info();
        let mac_major = os_info.major;
        json!({
            "ok": true,
            "hostName": host_name(),
            "os": wsl::target_platform_name(),
            "arch": wsl::target_arch_name(),
            "osVersion": os_info.version,
            "macosMajor": mac_major,
            "accessibilityGranted": os_info.ax_granted,
            "accessibilityPath": if mac_major > 0 { mac_settings_path_for_major(mac_major, "accessibility") } else { String::new() },
            "automationPath": if mac_major > 0 { mac_settings_path_for_major(mac_major, "automation") } else { String::new() },
            "screenCapturePath": if mac_major > 0 { mac_settings_path_for_major(mac_major, "screen") } else { String::new() },
            "homeDir": wsl::home_dir().to_string_lossy(),
            "environments": wsl::probe_remote_environments(),
            "agents": agents,
            "recentProjects": recent_projects
        })
    }

    fn dispatch(&self, action: &str, payload: &Value) -> Value {
        let act = action.trim();
        if act == "probe" {
            return self.probe();
        }
        if act == "list_dirs" {
            return wsl::list_remote_directory(
                payload["path"].as_str().unwrap_or(""),
                payload["envId"].as_str().unwrap_or(""),
            );
        }
        if act == "permission_guide" {
            let raw_pane = payload["pane"].as_str().unwrap_or("").trim();
            let pane = if raw_pane.is_empty() {
                "accessibility".to_owned()
            } else {
                raw_pane.to_ascii_lowercase()
            };
            let os_info = platform::mac_os_info();
            let major = payload
                .get("major")
                .and_then(Value::as_i64)
                .unwrap_or(os_info.major);
            let ver_str = if let Some(v) = payload.get("osVersion").and_then(Value::as_str) {
                v.to_owned()
            } else if payload.get("major").is_some() {
                major.to_string()
            } else {
                os_info.version
            };
            return json!({
                "ok": true,
                "pane": pane,
                "major": major,
                "osVersion": ver_str,
                "settingsPath": mac_settings_path_for_major(major, &pane),
                "message": mac_permission_message_for_major(major, &ver_str, &pane, false)
            });
        }
        if act == "open_permission_settings" {
            if cfg!(target_os = "macos") {
                let raw_pane = payload["pane"].as_str().unwrap_or("").trim();
                let pane = if raw_pane.is_empty() {
                    "accessibility".to_owned()
                } else {
                    raw_pane.to_ascii_lowercase()
                };
                let prompt = payload["prompt"].as_bool().unwrap_or(true);
                let os_info = platform::mac_os_info();
                let path = mac_settings_path_for_major(os_info.major, &pane);
                let opened = platform::open_mac_privacy_settings(&pane, prompt);
                let ax_now = platform::mac_os_info().ax_granted;
                let msg = if opened {
                    format!(
                        "已为当前系统 ({}) 打开「{}」，请在列表中勾选允许 MIPO HUB",
                        os_info.version, path
                    )
                } else {
                    format!("无法直接拉起系统设置，请手动前往「{path}」授权 MIPO HUB")
                };
                return json!({
                    "ok": opened,
                    "opened": opened,
                    "pane": pane,
                    "macosMajor": os_info.major,
                    "osVersion": os_info.version,
                    "settingsPath": path,
                    "accessibilityGranted": ax_now,
                    "message": msg
                });
            }
            return failure("UNSUPPORTED_PLATFORM", "当前目标电脑无需 macOS 隐私权限设置");
        }

        let agent_id = payload["agentId"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("codex");
        let custom_app = payload["customAppName"].as_str().unwrap_or("").trim();

        if act == "sync_draft" {
            let text: String = payload["text"]
                .as_str()
                .unwrap_or("")
                .chars()
                .take(8000)
                .collect();
            let project_dir = payload["projectDir"].as_str().unwrap_or("").trim();
            let now = now_ms();
            {
                let mut map = self.states.lock().unwrap();
                let st = map.entry(agent_id.to_owned()).or_default();
                st.draft_text = text.clone();
                if !project_dir.is_empty() {
                    st.project_dir = project_dir.to_owned();
                }
                st.draft_updated_at_ms = now;
            }
            return json!({
                "ok": true,
                "synced": true,
                "agentId": agent_id,
                "length": text.chars().count(),
                "text": text,
                "updatedAt": now
            });
        }

        if act == "send_input" {
            let text = payload["text"].as_str().unwrap_or("");
            if text.trim().is_empty() {
                return failure("EMPTY_INPUT", "输入内容不能为空");
            }
            let project_dir = payload["projectDir"].as_str().unwrap_or("").trim();
            let channel = payload["channel"]
                .as_str()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            let auto_submit = payload["autoSubmit"].as_bool().unwrap_or(true);
            let cli_cmd = payload["cliCommand"].as_str().unwrap_or("").trim();
            let spec = find_spec(agent_id);
            let mut cli_path = String::new();
            if let Some(sp) = spec {
                for bin in sp.cli_bins {
                    cli_path = wsl::find_remote_cli_executable(bin);
                    if !cli_path.is_empty() {
                        break;
                    }
                }
            }
            let use_cli = channel == "cli" || (!cli_cmd.is_empty() && channel != "gui");
            let mut eff_conv_id = payload["conversationId"]
                .as_str()
                .unwrap_or("")
                .trim()
                .to_owned();
            let mut target_win_id = payload["windowId"]
                .as_str()
                .unwrap_or("")
                .trim()
                .to_owned();
            let target_win_title = payload["windowTitle"].as_str().unwrap_or("").trim();
            let use_anchor = payload["useAnchor"].as_bool().unwrap_or(false);
            let anchor_x = payload["anchorX"].as_f64().unwrap_or(-1.0);
            let anchor_y = payload["anchorY"].as_f64().unwrap_or(-1.0);

            {
                let mut map = self.states.lock().unwrap();
                let st = map.entry(agent_id.to_owned()).or_default();
                if !project_dir.is_empty() {
                    st.project_dir = project_dir.to_owned();
                }
                if eff_conv_id.is_empty() {
                    eff_conv_id = st.active_conversation_id.clone();
                }
                if target_win_id.is_empty() {
                    target_win_id = st.active_window_id.clone();
                }
                st.draft_text = if auto_submit {
                    String::new()
                } else {
                    text.to_owned()
                };
            }
            let preview: String = text.chars().take(120).collect();
            self.append_event(agent_id, &format!("-> 输入 ({}B): {preview}", text.len()));

            if use_cli && (!cli_path.is_empty() || !cli_cmd.is_empty()) {
                let (res, last_out, cli_label) = sessions::execute_remote_cli_command(
                    agent_id,
                    &cli_path,
                    cli_cmd,
                    project_dir,
                    text,
                    &eff_conv_id,
                );
                if !last_out.is_empty() {
                    self.states
                        .lock()
                        .unwrap()
                        .entry(agent_id.to_owned())
                        .or_default()
                        .last_cli_output = last_out;
                }
                if !cli_label.is_empty() {
                    self.append_event(
                        agent_id,
                        &format!(
                            "CLI ({cli_label}) exit={}",
                            res["exitCode"].as_i64().unwrap_or(-1)
                        ),
                    );
                }
                return res;
            }
            if channel == "cli" {
                return failure(
                    "CLI_NOT_FOUND",
                    format!("本机未检测到 {agent_id} CLI 可执行文件，请切换为 GUI 注入或配置自定义命令"),
                );
            }

            let (names, bundles) = resolve_agent_candidates(agent_id, custom_app, true);
            let scope = payload["scope"].as_str().unwrap_or("").trim().to_ascii_lowercase();
            let is_desktop = agent_id == "desktop" || target_win_id == "desktop" || scope == "desktop";
            if is_desktop {
                target_win_id = "desktop".to_owned();
            }
            if is_desktop || !target_win_id.is_empty() || use_anchor {
                let win_res = platform::send_window(
                    &names,
                    &bundles,
                    &target_win_id,
                    if is_desktop && target_win_title.is_empty() { "Desktop" } else { target_win_title },
                    "text",
                    text,
                    auto_submit,
                    use_anchor,
                    anchor_x,
                    anchor_y,
                );
                if win_res["ok"].as_bool().unwrap_or(false)
                    || win_res["code"].as_str() != Some("TARGET_WINDOW_NOT_FOUND")
                {
                    let mut wrapped = wrap_window_action_result(win_res, "远程桌面窗口输入失败");
                    if wrapped["ok"].as_bool().unwrap_or(false)
                        && let Some(obj) = wrapped.as_object_mut()
                    {
                        obj.insert("channelUsed".to_owned(), json!("gui"));
                        obj.insert("autoSubmit".to_owned(), json!(auto_submit));
                        obj.insert("echoedText".to_owned(), json!(text));
                        obj.insert("projectDir".to_owned(), json!(project_dir));
                        obj.insert("injectedAt".to_owned(), json!(now_ms()));
                    }
                    return wrapped;
                }
            }

            let mut res = inject_gui_via_platform(&names, &bundles, text, auto_submit, "paste");
            if let Some(obj) = res.as_object_mut() {
                obj.insert("echoedText".to_owned(), json!(text));
                obj.insert("projectDir".to_owned(), json!(project_dir));
                obj.insert("injectedAt".to_owned(), json!(now_ms()));
            }
            return res;
        }

        let (names, bundles) = resolve_agent_candidates(agent_id, custom_app, false);
        let op = payload["op"]
            .as_str()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();

        if act == "list_conversations" {
            let st = self
                .states
                .lock()
                .unwrap()
                .get(agent_id)
                .cloned()
                .unwrap_or_default();
            let wt = if wsl::is_test_mode() {
                String::new()
            } else {
                platform::front_window_title(&names, &bundles)
            };
            let wins = if wsl::is_test_mode() {
                Vec::new()
            } else {
                platform::list_windows(&names, &bundles)
            };
            let convs = sessions::scan_remote_conversations(
                agent_id,
                &wins,
                &wt,
                &st.active_conversation_id,
                payload["homeDir"].as_str().unwrap_or(""),
            );
            let active_title = if st.active_conversation_title.is_empty() {
                wt
            } else {
                st.active_conversation_title
            };
            return json!({
                "ok": true,
                "conversations": convs,
                "activeConversationId": st.active_conversation_id,
                "activeConversationTitle": active_title
            });
        }

        if act == "read_dialogs" {
            let dialogs = if wsl::is_test_mode() {
                Vec::new()
            } else {
                platform::inspect_dialogs(&names, &bundles)
            };
            return json!({ "ok": true, "dialogs": dialogs });
        }

        if act == "click_dialog" || (act == "quick_action" && op == "click_dialog") {
            let btn = payload["buttonLabel"].as_str().unwrap_or("").trim();
            if btn.is_empty() {
                return failure("MISSING_BUTTON", "未指定要点击的远程弹框按钮");
            }
            let dlg_title = payload["dialogTitle"].as_str().unwrap_or("").trim();
            self.append_event(agent_id, &format!("🖱 点击远程弹框按钮：{btn}"));
            let r = platform::click_dialog(&names, &bundles, btn, dlg_title);
            if !r["ok"].as_bool().unwrap_or(false) {
                return failure(
                    r["code"].as_str().unwrap_or("DIALOG_CLICK_FAILED"),
                    r["detail"].as_str().unwrap_or("点击远程弹框按钮失败"),
                );
            }
            return json!({
                "ok": true,
                "clicked": btn,
                "targetApp": r["matchedApp"].as_str().unwrap_or("")
            });
        }

        if act == "select_conversation" || (act == "quick_action" && op == "select_conversation") {
            let cid = payload["conversationId"].as_str().unwrap_or("").trim();
            let title = payload["title"].as_str().unwrap_or("").trim();
            let pdir = payload["projectDir"].as_str().unwrap_or("").trim();
            let wtitle = payload["windowTitle"].as_str().unwrap_or("").trim();
            {
                let mut map = self.states.lock().unwrap();
                let st = map.entry(agent_id.to_owned()).or_default();
                st.active_conversation_id = cid.to_owned();
                st.active_conversation_title = title.to_owned();
                if !pdir.is_empty() {
                    st.project_dir = pdir.to_owned();
                }
            }
            if !wtitle.is_empty() && !wsl::is_test_mode() {
                let _ = platform::focus_window(&names, &bundles, "", wtitle);
            }
            self.append_event(
                agent_id,
                &format!("💬 切换对话：{}", if title.is_empty() { cid } else { title }),
            );
            return json!({
                "ok": true,
                "conversationId": cid,
                "conversationTitle": title,
                "projectDir": pdir
            });
        }

        if act == "new_conversation" {
            {
                let mut map = self.states.lock().unwrap();
                let st = map.entry(agent_id.to_owned()).or_default();
                st.active_conversation_id.clear();
                st.active_conversation_title = "新对话".to_owned();
            }
            self.append_event(agent_id, "✨ 新建对话");
            if !wsl::is_test_mode() {
                let _ = inject_gui_via_platform(&names, &bundles, "", false, "new_chat");
            }
            return json!({
                "ok": true,
                "conversationId": "",
                "conversationTitle": "新对话"
            });
        }

        if act == "quick_action" {
            self.append_event(agent_id, &format!("⚡ 快捷操作：{op}"));
            match op.as_str() {
                "focus" => return inject_gui_via_platform(&names, &bundles, "", false, "focus"),
                "approve" => return inject_gui_via_platform(&names, &bundles, "", true, "enter"),
                "continue" => {
                    return inject_gui_via_platform(&names, &bundles, "继续", true, "paste");
                }
                "stop" => return inject_gui_via_platform(&names, &bundles, "", false, "escape"),
                "new_chat" => {
                    {
                        let mut map = self.states.lock().unwrap();
                        let st = map.entry(agent_id.to_owned()).or_default();
                        st.active_conversation_id.clear();
                        st.active_conversation_title = "新对话".to_owned();
                    }
                    let gui_ok = if wsl::is_test_mode() {
                        false
                    } else {
                        inject_gui_via_platform(&names, &bundles, "", false, "new_chat")["ok"]
                            .as_bool()
                            .unwrap_or(false)
                    };
                    return json!({
                        "ok": true,
                        "conversationId": "",
                        "conversationTitle": "新对话",
                        "guiSwitched": gui_ok
                    });
                }
                "list_windows" | "focus_window" | "window_click" | "window_scroll"
                | "window_key" | "open_project_dir" => {}
                _ => return failure("INVALID_OP", format!("未知快捷操作：{op}")),
            }
        }

        if act == "read_output" {
            let wt = if wsl::is_test_mode() {
                String::new()
            } else {
                platform::front_window_title(&names, &bundles)
            };
            let st = self
                .states
                .lock()
                .unwrap()
                .get(agent_id)
                .cloned()
                .unwrap_or_default();
            let visible_text = st.last_cli_output.clone();
            let windows = if wsl::is_test_mode() {
                Vec::new()
            } else {
                platform::list_windows(&names, &bundles)
            };
            let dialogs = if wsl::is_test_mode() {
                Vec::new()
            } else {
                platform::inspect_dialogs(&names, &bundles)
            };
            let conversations = sessions::scan_remote_conversations(
                agent_id,
                &windows,
                &wt,
                &st.active_conversation_id,
                payload["homeDir"].as_str().unwrap_or(""),
            );
            let mut active_title = if !st.active_conversation_title.is_empty() {
                st.active_conversation_title.clone()
            } else {
                wt.clone()
            };
            let mut active_id = st.active_conversation_id.clone();
            if active_title.is_empty()
                && let Some(top) = conversations.first()
                && top["active"].as_bool().unwrap_or(false)
            {
                active_title = top["title"].as_str().unwrap_or("").to_owned();
                if active_id.is_empty() {
                    active_id = top["id"].as_str().unwrap_or("").to_owned();
                }
            }
            return json!({
                "ok": true,
                "agentId": agent_id,
                "windowTitle": wt,
                "windows": windows,
                "visibleText": visible_text.chars().take(6000).collect::<String>(),
                "cliOutput": st.last_cli_output.chars().take(6000).collect::<String>(),
                "draftMirror": st.draft_text,
                "projectDir": st.project_dir,
                "recentEvents": st.recent_events,
                "dialogs": dialogs,
                "conversations": conversations,
                "activeConversation": { "id": active_id, "title": active_title },
                "capturedAt": now_ms()
            });
        }

        let effective_op = if act == "quick_action" { op.as_str() } else { act };

        if effective_op == "list_windows" {
            let st = self
                .states
                .lock()
                .unwrap()
                .get(agent_id)
                .cloned()
                .unwrap_or_default();
            return json!({
                "ok": true,
                "windows": platform::list_windows(&names, &bundles),
                "activeWindowId": st.active_window_id,
                "activeWindowTitle": st.active_window_title
            });
        }

        if effective_op == "focus_window" {
            let wid = payload["windowId"].as_str().unwrap_or("").trim();
            let wt = payload["windowTitle"].as_str().unwrap_or("").trim();
            let r = platform::focus_window(&names, &bundles, wid, wt);
            if r["ok"].as_bool().unwrap_or(false) {
                let mut map = self.states.lock().unwrap();
                let st = map.entry(agent_id.to_owned()).or_default();
                st.active_window_id = r["windowId"].as_str().unwrap_or("").to_owned();
                st.active_window_title = r["windowTitle"].as_str().unwrap_or("").to_owned();
            }
            return wrap_window_action_result(r, "切换聚焦目标窗口失败");
        }

        if effective_op == "window_click" {
            let Some(x) = payload["x"].as_f64() else {
                return failure("INVALID_COORDS", "窗口点击坐标必须在 [0, 1] 范围内");
            };
            let Some(y) = payload["y"].as_f64() else {
                return failure("INVALID_COORDS", "窗口点击坐标必须在 [0, 1] 范围内");
            };
            if !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y) {
                return failure("INVALID_COORDS", "窗口点击坐标必须在 [0, 1] 范围内");
            }
            let req_wid = payload["windowId"].as_str().unwrap_or("").trim();
            let wid = if req_wid.is_empty() && agent_id == "desktop" { "desktop" } else { req_wid };
            let wt = payload["windowTitle"].as_str().unwrap_or("").trim();
            let btn = payload["button"].as_str().unwrap_or("left").trim();
            let r = platform::click_window(&names, &bundles, wid, wt, x, y, btn, true);
            if r["ok"].as_bool().unwrap_or(false) {
                let mut map = self.states.lock().unwrap();
                let st = map.entry(agent_id.to_owned()).or_default();
                st.active_window_id = r["windowId"].as_str().unwrap_or("").to_owned();
                st.active_window_title = r["windowTitle"].as_str().unwrap_or("").to_owned();
            }
            let mut out = wrap_window_action_result(r, "远程窗口点击失败");
            if out["ok"].as_bool().unwrap_or(false)
                && let Some(obj) = out.as_object_mut()
            {
                obj.insert("x".to_owned(), json!(x));
                obj.insert("y".to_owned(), json!(y));
                obj.insert("button".to_owned(), json!(btn));
            }
            return out;
        }

        if effective_op == "window_scroll" {
            let x = payload["x"].as_f64().unwrap_or(0.5);
            let y = payload["y"].as_f64().unwrap_or(0.5);
            let dx = payload["deltaX"].as_i64().unwrap_or(0) as i32;
            let dy = payload["deltaY"].as_i64().unwrap_or(-120) as i32;
            let req_wid = payload["windowId"].as_str().unwrap_or("").trim();
            let wid = if req_wid.is_empty() && agent_id == "desktop" { "desktop" } else { req_wid };
            let r = platform::scroll_window(
                &names,
                &bundles,
                wid,
                payload["windowTitle"].as_str().unwrap_or("").trim(),
                x,
                y,
                dx,
                dy,
            );
            return wrap_window_action_result(r, "远程窗口滚动失败");
        }

        if effective_op == "window_key" {
            let key = payload["key"].as_str().unwrap_or("").trim();
            let req_wid = payload["windowId"].as_str().unwrap_or("").trim();
            let wid = if req_wid.is_empty() && agent_id == "desktop" { "desktop" } else { req_wid };
            let r = platform::send_window(
                &names,
                &bundles,
                wid,
                payload["windowTitle"].as_str().unwrap_or("").trim(),
                "key",
                key,
                false,
                false,
                -1.0,
                -1.0,
            );
            return wrap_window_action_result(r, "发送远程快捷键失败");
        }

        if effective_op == "open_project_dir" {
            let spec = find_spec(agent_id);
            let app_path = spec
                .map(|s| wsl::find_remote_app_bundle_path(s.app_bundles))
                .unwrap_or_default();
            let mut cli_path = String::new();
            if let Some(sp) = spec {
                for bin in sp.cli_bins {
                    cli_path = wsl::find_remote_cli_executable(bin);
                    if !cli_path.is_empty() {
                        break;
                    }
                }
            }
            let pdir = payload["projectDir"].as_str().unwrap_or("").trim();
            let eid = payload["envId"].as_str().unwrap_or("").trim();
            let distro = payload["distro"].as_str().unwrap_or("").trim();
            let res = wsl::open_project_in_remote_desktop(
                agent_id, pdir, eid, distro, &app_path, &cli_path, custom_app,
            );
            if res["ok"].as_bool().unwrap_or(false) {
                let mut map = self.states.lock().unwrap();
                let st = map.entry(agent_id.to_owned()).or_default();
                st.project_dir = pdir.to_owned();
                st.env_id = eid.to_owned();
                st.distro = res["distro"].as_str().unwrap_or("").to_owned();
            }
            return res;
        }

        if act == "capture_view" {
            let max_w = payload["maxWidth"]
                .as_i64()
                .filter(|&v| v > 0)
                .unwrap_or(960)
                .clamp(320, 1920) as i32;
            let quality = payload["quality"]
                .as_i64()
                .filter(|&v| v > 0)
                .unwrap_or(55)
                .clamp(20, 85) as i32;
            let default_wid = self
                .states
                .lock()
                .unwrap()
                .get(agent_id)
                .map(|s| s.active_window_id.clone())
                .unwrap_or_default();
            let req_wid = payload["windowId"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&default_wid);
            let req_wt = payload["windowTitle"].as_str().unwrap_or("").trim();
            let scope = payload["scope"]
                .as_str()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            let last_hash = payload["lastHash"].as_str().unwrap_or("").trim();
            let force = payload["force"].as_bool().unwrap_or(false);
            let desktop_only = scope == "desktop" || req_wid == "desktop";

            let cap = platform::capture_window(
                &names,
                &bundles,
                req_wid,
                req_wt,
                max_w,
                quality,
                desktop_only,
            );
            if !cap["ok"].as_bool().unwrap_or(false) {
                return wrap_window_action_result(cap, "当前环境无法抓取目标画面");
            }
            let thumb_bytes = B64
                .decode(cap["thumbBase64"].as_str().unwrap_or(""))
                .unwrap_or_default();
            let digest = Sha256::digest(&thumb_bytes);
            let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
            let frame_hash = hex[..24.min(hex.len())].to_owned();

            if !force && !last_hash.is_empty() && last_hash == frame_hash {
                return json!({
                    "ok": true,
                    "unchanged": true,
                    "frameHash": frame_hash,
                    "captureScope": cap["captureScope"],
                    "windowId": cap["windowId"],
                    "windowTitle": cap["windowTitle"],
                    "windowBounds": cap["windowBounds"],
                    "width": cap["width"],
                    "height": cap["height"],
                    "bytes": 0,
                    "capturedAt": now_ms()
                });
            }
            let jpg_b64 = cap["jpegBase64"].as_str().unwrap_or("");
            let bytes = (jpg_b64.len() * 3) / 4;
            return json!({
                "ok": true,
                "unchanged": false,
                "dataUrl": format!("data:image/jpeg;base64,{jpg_b64}"),
                "frameHash": frame_hash,
                "captureScope": cap["captureScope"],
                "windowId": cap["windowId"],
                "windowTitle": cap["windowTitle"],
                "windowBounds": cap["windowBounds"],
                "width": cap["width"],
                "height": cap["height"],
                "bytes": bytes,
                "capturedAt": now_ms()
            });
        }

        failure("UNKNOWN_ACTION", format!("不支持的远程操作：{act}"))
    }
}

impl SidecarHandler for RemoteSidecar {
    fn handle(&self, _ctx: &RpcContext, method: &str, params: Value) -> Result<Value, RpcErr> {
        match method {
            "probe" => Ok(self.probe()),
            "listDirs" => Ok(wsl::list_remote_directory(
                params["basePath"]
                    .as_str()
                    .or_else(|| params["path"].as_str())
                    .unwrap_or(""),
                params["envId"].as_str().unwrap_or(""),
            )),
            "dispatch" => {
                let action = params["action"].as_str().unwrap_or("");
                let payload = params.get("payload").cloned().unwrap_or_else(|| json!({}));
                Ok(self.dispatch(action, &payload))
            }
            "wsl.parseDistros" => {
                let raw = B64
                    .decode(params["rawBase64"].as_str().unwrap_or(""))
                    .unwrap_or_default();
                Ok(json!({ "distros": wsl::parse_wsl_distro_list_output(&raw) }))
            }
            "wsl.parseUnc" => {
                let info = wsl::parse_wsl_unc_path(params["path"].as_str().unwrap_or(""));
                Ok(json!({
                    "isWsl": info.is_wsl,
                    "distro": info.distro,
                    "linuxPath": info.linux_path,
                    "uncPath": info.unc_path
                }))
            }
            "wsl.normalizeLinuxPath" => Ok(json!({
                "path": wsl::normalize_linux_path(params["path"].as_str().unwrap_or(""))
            })),
            "wsl.buildVscodeUri" => Ok(json!({
                "uri": wsl::build_vscode_remote_wsl_uri(
                    params["distro"].as_str().unwrap_or(""),
                    params["linuxPath"].as_str().unwrap_or("")
                )
            })),
            "wsl.buildOpenProjectCommand" => Ok(wsl::build_desktop_open_project_command(
                params["agentId"].as_str().unwrap_or(""),
                params["projectPath"].as_str().unwrap_or(""),
                params["envId"].as_str().unwrap_or(""),
                params["distro"].as_str().unwrap_or(""),
                params["appPath"].as_str().unwrap_or(""),
                params["cliPath"].as_str().unwrap_or(""),
                params["platform"].as_str().unwrap_or(""),
            )),
            "app.invoke" => {
                let action = params["action"].as_str().unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
                match action {
                    "remote.probe_agents" => Ok(self.probe()),
                    "remote.send_input" => Ok(self.dispatch("send_input", &args)),
                    "remote.capture_snapshot" => Ok(self.dispatch("capture_view", &args)),
                    "remote.list_devices" => Ok(json!({
                        "ok": true,
                        "localHost": host_name(),
                        "os": wsl::target_platform_name()
                    })),
                    _ => Err(RpcErr::new(
                        "ACTION_NOT_SUPPORTED",
                        format!("Unsupported remote action: {action}"),
                    )),
                }
            }
            _ => Err(RpcErr::new(
                "UNKNOWN_METHOD",
                format!("Unknown method: {method}"),
            )),
        }
    }
}

fn main() {
    serve_stdio(RemoteSidecar::new());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wsl_paths_and_permission_guides_and_sessions_work() {
        // UTF-16LE WSL distro list
        let mut utf16 = Vec::new();
        for ch in "Ubuntu-24.04\r\nDebian\r\ndocker-desktop\r\n".encode_utf16() {
            utf16.extend_from_slice(&ch.to_le_bytes());
        }
        let distros = wsl::parse_wsl_distro_list_output(&utf16);
        assert_eq!(distros, vec!["Ubuntu-24.04", "Debian"]);

        let parsed = wsl::parse_wsl_unc_path(r"\\wsl.localhost\Ubuntu-24.04\home\dev\repo");
        assert!(parsed.is_wsl);
        assert_eq!(parsed.distro, "Ubuntu-24.04");
        assert_eq!(parsed.linux_path, "/home/dev/repo");
        assert_eq!(
            wsl::normalize_linux_path("/home/dev//proj/../repo/"),
            "/home/dev/repo"
        );
        assert_eq!(
            wsl::build_vscode_remote_wsl_uri("Ubuntu-24.04", "/home/dev/repo"),
            "vscode-remote://wsl+Ubuntu-24.04/home/dev/repo"
        );

        let open_cmd = wsl::build_desktop_open_project_command(
            "cursor",
            "/home/dev/repo",
            "wsl:Ubuntu-24.04",
            "Ubuntu-24.04",
            "C:/Program Files/cursor/Cursor.exe",
            "",
            "windows",
        );
        assert_eq!(open_cmd["program"], "C:/Program Files/cursor/Cursor.exe");
        assert_eq!(
            open_cmd["args"],
            json!(["--folder-uri", "vscode-remote://wsl+Ubuntu-24.04/home/dev/repo"])
        );

        // macOS permission guides
        let sidecar = RemoteSidecar::new();
        let ax27 = sidecar.dispatch("permission_guide", &json!({ "major": 27, "pane": "accessibility" }));
        assert_eq!(ax27["settingsPath"], "系统设置 → 隐私与安全 → 设备控制和数据访问");
        let ax12 = sidecar.dispatch("permission_guide", &json!({ "major": 12, "pane": "accessibility" }));
        assert_eq!(ax12["settingsPath"], "系统偏好设置 → 安全性与隐私 → 隐私 → 辅助功能");

        // Codex & Claude conversation scanning
        let tmp = tempfile::tempdir().unwrap();
        let codex_dir = tmp.path().join(".codex/sessions/2026");
        std::fs::create_dir_all(&codex_dir).unwrap();
        std::fs::write(
            codex_dir.join("rollout-1.jsonl"),
            "{\"type\":\"session_meta\",\"payload\":{\"id\":\"01a1-codex-uuid\",\"cwd\":\"/tmp/demo-codex\"}}\n\
             {\"type\":\"event_msg\",\"payload\":{\"type\":\"user_message\",\"message\":\"修复远程弹窗与对话切换功能\"}}\n",
        )
        .unwrap();
        let listed = sidecar.dispatch(
            "list_conversations",
            &json!({ "agentId": "codex", "homeDir": tmp.path().to_str().unwrap() }),
        );
        assert_eq!(listed["ok"], true);
        let convs = listed["conversations"].as_array().unwrap();
        assert_eq!(convs.len(), 1);
        assert_eq!(convs[0]["id"], "01a1-codex-uuid");
        assert_eq!(convs[0]["title"], "修复远程弹窗与对话切换功能");
    }
}
