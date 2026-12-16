//! Host environment probe, AI Agent binary/app discovery, WSL discovery,
//! remote directory browsing, and conversation history scanning.

use serde_json::{Value, json};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, UNIX_EPOCH};

pub struct AgentSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub short_tag: &'static str,
    pub accent: &'static str,
    pub default_style: &'static str,
    pub default_channel: &'static str,
    pub protocol: &'static str, // "claude_stream" | "codex_stream" | "acp" | "gui"
    pub description: &'static str,
    pub app_bundles: &'static [&'static str],
    pub cli_bins: &'static [&'static str],
    pub process_names: &'static [&'static str],
    pub bundle_ids: &'static [&'static str],
}

pub const BUILTIN_AGENTS: &[AgentSpec] = &[
    AgentSpec {
        id: "claude-code",
        name: "Claude Code",
        short_tag: "CC",
        accent: "#D97706",
        default_style: "codex",
        default_channel: "stream",
        protocol: "claude_stream",
        description: "Anthropic Claude Code（流式协议 · 免权限后台运行）",
        app_bundles: &["Claude.app"],
        cli_bins: &["claude"],
        process_names: &["Claude", "claude"],
        bundle_ids: &["com.anthropic.claudefordesktop"],
    },
    AgentSpec {
        id: "codex",
        name: "Codex",
        short_tag: "CDX",
        accent: "#10B981",
        default_style: "codex",
        default_channel: "stream",
        protocol: "codex_stream",
        description: "OpenAI Codex（JSONL 流式协议 / 桌面端）",
        app_bundles: &["Codex.app", "ChatGPT.app"],
        cli_bins: &["codex"],
        process_names: &["Codex", "ChatGPT", "codex"],
        bundle_ids: &["com.openai.codex", "com.openai.chat"],
    },
    AgentSpec {
        id: "opencode",
        name: "OpenCode",
        short_tag: "OC",
        accent: "#14B8A6",
        default_style: "codex",
        default_channel: "stream",
        protocol: "acp",
        description: "OpenCode（ACP 标准双向协议 · 远程权限审批）",
        app_bundles: &["OpenCode.app"],
        cli_bins: &["opencode"],
        process_names: &["OpenCode", "opencode"],
        bundle_ids: &[],
    },
    AgentSpec {
        id: "gemini",
        name: "Gemini CLI",
        short_tag: "GEM",
        accent: "#4285F4",
        default_style: "antigravity",
        default_channel: "stream",
        protocol: "acp",
        description: "Google Gemini CLI（ACP 标准协议）",
        app_bundles: &[],
        cli_bins: &["gemini"],
        process_names: &["gemini"],
        bundle_ids: &[],
    },
    AgentSpec {
        id: "antigravity",
        name: "Antigravity",
        short_tag: "AG",
        accent: "#6366F1",
        default_style: "antigravity",
        default_channel: "gui",
        protocol: "gui",
        description: "Google Antigravity AI 工作台（可视化窗口直控）",
        app_bundles: &["Antigravity.app"],
        cli_bins: &["antigravity"],
        process_names: &["Antigravity"],
        bundle_ids: &["com.google.antigravity"],
    },
    AgentSpec {
        id: "cursor",
        name: "Cursor",
        short_tag: "CUR",
        accent: "#06B6D4",
        default_style: "antigravity",
        default_channel: "gui",
        protocol: "gui",
        description: "Cursor AI 编辑器（可视化窗口直控）",
        app_bundles: &["Cursor.app"],
        cli_bins: &["cursor"],
        process_names: &["Cursor"],
        bundle_ids: &["com.todesktop.230313mzl4w4u92"],
    },
    AgentSpec {
        id: "workbuddy",
        name: "WorkBuddy",
        short_tag: "WB",
        accent: "#F59E0B",
        default_style: "codex",
        default_channel: "gui",
        protocol: "gui",
        description: "WorkBuddy 智能协作与代码助手",
        app_bundles: &["WorkBuddy.app", "Workbuddy.app"],
        cli_bins: &["workbuddy"],
        process_names: &["WorkBuddy", "Workbuddy"],
        bundle_ids: &[],
    },
    AgentSpec {
        id: "deepseek",
        name: "DeepSeek",
        short_tag: "DS",
        accent: "#3B82F6",
        default_style: "codex",
        default_channel: "stream",
        protocol: "cli",
        description: "DeepSeek 桌面端 / 模型终端",
        app_bundles: &["DeepSeek.app"],
        cli_bins: &["deepseek"],
        process_names: &["DeepSeek", "deepseek"],
        bundle_ids: &[],
    },
    AgentSpec {
        id: "desktop",
        name: "全屏桌面 / 任意窗口",
        short_tag: "OS",
        accent: "#64748B",
        default_style: "antigravity",
        default_channel: "gui",
        protocol: "gui",
        description: "查看并操控目标电脑完整桌面或任意打开的应用窗口",
        app_bundles: &[],
        cli_bins: &[],
        process_names: &["*"],
        bundle_ids: &[],
    },
];

pub fn find_spec(agent_id: &str) -> Option<&'static AgentSpec> {
    BUILTIN_AGENTS.iter().find(|s| s.id == agent_id)
}

pub fn resolve_agent_candidates(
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
                let stem = Path::new(b).file_stem().and_then(|s| s.to_str()).unwrap_or("");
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

pub fn home_dir() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

pub fn host_name() -> String {
    if let Ok(h) = std::env::var("HOSTNAME").or_else(|_| std::env::var("COMPUTERNAME"))
        && !h.trim().is_empty()
    {
        return h.trim().to_owned();
    }
    #[cfg(unix)]
    if let Ok(out) = Command::new("/bin/hostname").output() {
        let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        if !s.is_empty() {
            return s;
        }
    }
    "localhost".to_owned()
}

pub fn platform_name() -> &'static str {
    #[cfg(target_os = "macos")]
    { "macos" }
    #[cfg(windows)]
    { "windows" }
    #[cfg(target_os = "linux")]
    { "linux" }
}

pub fn find_cli_executable(bin_name: &str) -> String {
    let clean = bin_name.trim();
    if clean.is_empty() {
        return String::new();
    }
    let home = home_dir();
    let mut search_dirs: Vec<PathBuf> = Vec::new();
    if let Ok(path_env) = std::env::var("PATH") {
        search_dirs.extend(std::env::split_paths(&path_env));
    }
    #[cfg(not(windows))]
    {
        for extra in [
            "/opt/homebrew/bin",
            "/usr/local/bin",
            "/usr/bin",
        ] {
            search_dirs.push(PathBuf::from(extra));
        }
        for rel in [
            ".local/bin",
            ".cargo/bin",
            ".npm-global/bin",
            ".bun/bin",
            ".opencode/bin",
            "go/bin",
        ] {
            search_dirs.push(home.join(rel));
        }
        // Also scan nvm node versions so LaunchAgent/GUI-launched hosts find npm-installed claude/codex!
        let nvm_dir = home.join(".nvm/versions/node");
        if let Ok(rd) = fs::read_dir(&nvm_dir) {
            let mut vers: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
            vers.sort();
            vers.reverse();
            for v in vers.into_iter().take(4) {
                search_dirs.push(v.join("bin"));
            }
        }
    }
    #[cfg(windows)]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            search_dirs.push(PathBuf::from(&appdata).join("npm"));
        }
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            search_dirs.push(PathBuf::from(&local).join("Programs"));
        }
        search_dirs.push(home.join(".cargo/bin"));
        search_dirs.push(home.join(".local/bin"));
    }

    let exts: &[&str] = if cfg!(windows) {
        &[".exe", ".cmd", ".bat", ""]
    } else {
        &[""]
    };

    for dir in search_dirs {
        for ext in exts {
            let candidate = dir.join(format!("{clean}{ext}"));
            if candidate.is_file() {
                return candidate.to_string_lossy().into_owned();
            }
        }
    }
    String::new()
}

pub fn find_app_bundle_path(bundles: &[&str]) -> String {
    #[cfg(target_os = "macos")]
    {
        let roots = [PathBuf::from("/Applications"), home_dir().join("Applications")];
        for root in roots {
            for b in bundles {
                let p = root.join(b);
                if p.exists() {
                    return p.to_string_lossy().into_owned();
                }
            }
        }
    }
    #[cfg(windows)]
    {
        let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
        let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".to_owned());
        for raw in bundles {
            let base = raw.trim().trim_end_matches(".app").trim_end_matches(".exe");
            if base.is_empty() {
                continue;
            }
            for c in [
                format!(r"{local}\Programs\{base}\{base}.exe"),
                format!(r"{local}\{base}\{base}.exe"),
                format!(r"{pf}\{base}\{base}.exe"),
            ] {
                if Path::new(&c).is_file() {
                    return c;
                }
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        let _ = bundles;
    }
    String::new()
}

pub fn probe_environments() -> Vec<Value> {
    static ENV_CACHE: OnceLock<Mutex<Option<(Instant, Vec<Value>)>>> = OnceLock::new();
    let cache = ENV_CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = cache.lock()
        && let Some((ts, ref cached)) = *guard
        && ts.elapsed() < Duration::from_secs(15)
    {
        return cached.clone();
    }

    #[allow(unused_mut)]
    let mut envs = vec![json!({
        "id": "native",
        "label": if cfg!(windows) { "Windows 本机" } else if cfg!(target_os = "macos") { "macOS 本机" } else { "Linux 本机" },
        "distro": "",
        "homePath": home_dir().to_string_lossy(),
    })];
    #[cfg(windows)]
    {
        let mut cmd = Command::new("wsl.exe");
        cmd.args(["-l", "-q"]);
        super::hide_console_window(&mut cmd);
        if let Ok(out) = cmd.output()
            && out.status.success()
        {
            let text = if out.stdout.len() >= 2 && out.stdout[1] == 0 {
                let u16s: Vec<u16> = out
                    .stdout
                    .chunks_exact(2)
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .collect();
                String::from_utf16_lossy(&u16s)
            } else {
                String::from_utf8_lossy(&out.stdout).into_owned()
            };
            for line in text.lines() {
                let distro = line.trim().trim_start_matches('\u{feff}');
                if distro.is_empty() || distro.starts_with("docker-desktop") {
                    continue;
                }
                envs.push(json!({
                    "id": format!("wsl:{distro}"),
                    "label": format!("WSL: {distro}"),
                    "distro": distro,
                    "homePath": format!(r"\\wsl.localhost\{distro}\home"),
                }));
            }
        }
    }
    if let Ok(mut guard) = cache.lock() {
        *guard = Some((Instant::now(), envs.clone()));
    }
    envs
}

pub fn scan_recent_projects() -> Vec<Value> {
    let home = home_dir();
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for base_name in ["project", "projects", "Projects", "workspace", "Workspace", "code", "Code", "dev", "src", "Desktop"] {
        let base = home.join(base_name);
        let Ok(rd) = fs::read_dir(&base) else { continue };
        for entry in rd.flatten() {
            let p = entry.path();
            if !p.is_dir() {
                continue;
            }
            let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if name.starts_with('.') {
                continue;
            }
            let is_repo = p.join(".git").exists()
                || p.join("package.json").exists()
                || p.join("Cargo.toml").exists()
                || p.join("pyproject.toml").exists()
                || p.join("go.mod").exists()
                || p.join("CMakeLists.txt").exists();
            if !is_repo {
                continue;
            }
            let path_str = p.to_string_lossy().into_owned();
            if seen.insert(path_str.clone()) {
                out.push(json!({
                    "name": name,
                    "path": path_str,
                    "envId": "native",
                    "distro": "",
                }));
                if out.len() >= 24 {
                    return out;
                }
            }
        }
    }
    out
}

pub fn list_directory(path_raw: &str, env_id: &str) -> Value {
    let target = if path_raw.trim().is_empty() {
        home_dir()
    } else {
        PathBuf::from(path_raw.trim())
    };
    if !target.is_dir() {
        return json!({
            "ok": false,
            "errorCode": "DIR_NOT_FOUND",
            "message": format!("目录不存在: {}", target.display())
        });
    }
    let mut dirs = Vec::new();
    if let Ok(rd) = fs::read_dir(&target) {
        for entry in rd.flatten() {
            let p = entry.path();
            if !p.is_dir() {
                continue;
            }
            let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("").to_owned();
            if name.is_empty() || name.starts_with('.') {
                continue;
            }
            dirs.push(json!({
                "name": name,
                "path": p.to_string_lossy(),
            }));
        }
    }
    dirs.sort_by(|a, b| {
        a["name"]
            .as_str()
            .unwrap_or("")
            .to_ascii_lowercase()
            .cmp(&b["name"].as_str().unwrap_or("").to_ascii_lowercase())
    });
    dirs.truncate(120);

    let parent_path = target
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();

    let mut roots = vec![home_dir().to_string_lossy().into_owned()];
    #[cfg(windows)]
    {
        for drive in b'C'..=b'Z' {
            let root = format!("{}:\\", drive as char);
            if Path::new(&root).is_dir() {
                roots.push(root);
            }
        }
    }
    #[cfg(not(windows))]
    {
        roots.push("/".to_owned());
    }

    json!({
        "ok": true,
        "currentPath": target.to_string_lossy(),
        "parentPath": parent_path,
        "envId": if env_id.trim().is_empty() { "native" } else { env_id.trim() },
        "distro": env_id.strip_prefix("wsl:").unwrap_or(""),
        "roots": roots,
        "dirs": dirs,
    })
}

fn file_mtime_ms(p: &Path) -> i64 {
    fs::metadata(p)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn scan_conversations(agent_id: &str, windows: &[Value]) -> Vec<Value> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let now = crate::api::now_ms();
    for w in windows {
        let title = w["title"].as_str().unwrap_or("").trim();
        if title.is_empty() {
            continue;
        }
        let id = format!("win:{title}");
        if seen.insert(id.clone()) {
            out.push(json!({
                "id": id,
                "title": title,
                "source": "window",
                "projectDir": "",
                "windowTitle": title,
                "updatedAtMs": now,
                "active": w["focused"].as_bool().unwrap_or(false),
            }));
        }
    }

    let home = home_dir();
    if agent_id == "claude-code" {
        let root = home.join(".claude/projects");
        if root.is_dir() {
            let mut files = Vec::new();
            if let Ok(rd) = fs::read_dir(&root) {
                for proj in rd.flatten() {
                    if let Ok(prd) = fs::read_dir(proj.path()) {
                        for f in prd.flatten() {
                            let p = f.path();
                            if p.extension().and_then(|s| s.to_str()) == Some("jsonl") {
                                files.push((p.clone(), file_mtime_ms(&p)));
                            }
                        }
                    }
                }
            }
            files.sort_by(|a, b| b.1.cmp(&a.1));
            for (p, mtime) in files.into_iter().take(12) {
                let sid = p.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_owned();
                if sid.is_empty() || !seen.insert(sid.clone()) {
                    continue;
                }
                let mut cwd = String::new();
                let mut title = String::new();
                if let Ok(file) = File::open(&p) {
                    for line in BufReader::new(file).lines().take(25).flatten() {
                        if let Ok(obj) = serde_json::from_str::<Value>(&line) {
                            if cwd.is_empty() && let Some(c) = obj["cwd"].as_str() {
                                cwd = c.to_owned();
                            }
                            if title.is_empty() && obj["type"].as_str() == Some("user") {
                                if let Some(s) = obj["message"]["content"].as_str() {
                                    title = s.chars().take(64).collect();
                                }
                            }
                        }
                    }
                }
                if title.is_empty() {
                    title = sid.chars().take(18).collect();
                }
                out.push(json!({
                    "id": sid,
                    "title": title,
                    "source": "claude-code",
                    "projectDir": cwd,
                    "windowTitle": "",
                    "updatedAtMs": mtime,
                    "active": false,
                }));
            }
        }
    } else if agent_id == "codex" {
        let root = home.join(".codex/sessions");
        if root.is_dir() {
            let mut stack = vec![root];
            let mut files = Vec::new();
            while let Some(d) = stack.pop() {
                if let Ok(rd) = fs::read_dir(&d) {
                    for e in rd.flatten() {
                        let p = e.path();
                        if p.is_dir() {
                            stack.push(p);
                        } else if p.extension().and_then(|s| s.to_str()) == Some("jsonl") {
                            files.push((p.clone(), file_mtime_ms(&p)));
                        }
                    }
                }
            }
            files.sort_by(|a, b| b.1.cmp(&a.1));
            for (p, mtime) in files.into_iter().take(12) {
                let mut sid = String::new();
                let mut cwd = String::new();
                let mut title = String::new();
                if let Ok(file) = File::open(&p) {
                    for line in BufReader::new(file).lines().take(30).flatten() {
                        if let Ok(obj) = serde_json::from_str::<Value>(&line) {
                            let kind = obj["type"].as_str().unwrap_or("");
                            let pl = &obj["payload"];
                            if kind == "session_meta" {
                                if sid.is_empty() {
                                    sid = pl["session_id"].as_str().or_else(|| pl["id"].as_str()).unwrap_or("").to_owned();
                                }
                                if cwd.is_empty() {
                                    cwd = pl["cwd"].as_str().unwrap_or("").to_owned();
                                }
                            } else if title.is_empty() && kind == "event_msg" && pl["type"].as_str() == Some("user_message") {
                                title = pl["message"].as_str().unwrap_or("").chars().take(64).collect();
                            }
                        }
                    }
                }
                if sid.is_empty() {
                    sid = p.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_owned();
                }
                if sid.is_empty() || !seen.insert(sid.clone()) {
                    continue;
                }
                if title.is_empty() {
                    title = Path::new(&cwd)
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or(&sid)
                        .chars()
                        .take(48)
                        .collect();
                }
                out.push(json!({
                    "id": sid,
                    "title": title,
                    "source": "codex",
                    "projectDir": cwd,
                    "windowTitle": "",
                    "updatedAtMs": mtime,
                    "active": false,
                }));
            }
        }
    }
    out
}

pub fn open_project_dir(agent_id: &str, project_dir: &str, custom_app: &str) -> Value {
    let dir = project_dir.trim();
    if dir.is_empty() {
        return json!({ "ok": false, "errorCode": "INVALID_INPUT", "message": "未指定项目目录" });
    }
    let spec = find_spec(agent_id);
    let cli_path = spec
        .and_then(|s| s.cli_bins.iter().map(|b| find_cli_executable(b)).find(|p| !p.is_empty()))
        .unwrap_or_default();
    if !cli_path.is_empty() && matches!(agent_id, "cursor" | "antigravity") {
        let mut cmd = super::hidden_cli_command(&cli_path);
        cmd.arg(dir);
        let ok = cmd.spawn().is_ok();
        return json!({
            "ok": ok,
            "message": if ok { format!("已用 {} 打开目录: {dir}", spec.map(|s| s.name).unwrap_or(agent_id)) } else { "启动编辑器失败".to_owned() }
        });
    }
    #[cfg(target_os = "macos")]
    {
        let app_name = if !custom_app.trim().is_empty() {
            custom_app.trim()
        } else {
            spec.and_then(|s| s.app_bundles.first().copied()).unwrap_or("")
        };
        let mut cmd = Command::new("/usr/bin/open");
        if !app_name.is_empty() {
            cmd.args(["-a", app_name, dir]);
        } else {
            cmd.arg(dir);
        }
        let ok = cmd.spawn().is_ok();
        return json!({
            "ok": ok,
            "message": if ok { format!("已在远程打开目录: {dir}") } else { "打开目录失败".to_owned() }
        });
    }
    #[cfg(windows)]
    {
        let _ = custom_app;
        let ok = Command::new("explorer.exe").arg(dir).spawn().is_ok();
        return json!({
            "ok": ok,
            "message": if ok { format!("已在远程打开目录: {dir}") } else { "打开目录失败".to_owned() }
        });
    }
    #[cfg(target_os = "linux")]
    {
        let _ = custom_app;
        let ok = Command::new("xdg-open").arg(dir).spawn().is_ok();
        return json!({
            "ok": ok,
            "message": if ok { format!("已在远程打开目录: {dir}") } else { "打开目录失败".to_owned() }
        });
    }
}

pub fn build_probe_payload() -> Value {
    let mut agents = Vec::new();
    for s in BUILTIN_AGENTS {
        let bundle_path = find_app_bundle_path(s.app_bundles);
        let cli_path = s
            .cli_bins
            .iter()
            .map(|b| find_cli_executable(b))
            .find(|p| !p.is_empty())
            .unwrap_or_default();
        let installed = s.id == "desktop" || !bundle_path.is_empty() || !cli_path.is_empty();
        agents.push(json!({
            "id": s.id,
            "name": s.name,
            "shortTag": s.short_tag,
            "accent": s.accent,
            "defaultStyle": s.default_style,
            "defaultChannel": s.default_channel,
            "protocol": s.protocol,
            "description": s.description,
            "appPath": bundle_path,
            "cliPath": cli_path,
            "installed": installed,
            "running": installed && s.id == "desktop",
            "supportsStreaming": !cli_path.is_empty() && s.protocol != "gui",
        }));
    }
    let os_info = super::screen_engine::os_info();
    json!({
        "ok": true,
        "engineVersion": "mipo-remote-v3",
        "headless": true,
        "hostName": host_name(),
        "os": platform_name(),
        "arch": std::env::consts::ARCH,
        "osVersion": os_info.version,
        "macosMajor": os_info.major,
        "accessibilityGranted": os_info.ax_granted,
        "screenCaptureGranted": os_info.screen_granted,
        "adhocSigned": os_info.adhoc_signed,
        "homeDir": home_dir().to_string_lossy(),
        "environments": probe_environments(),
        "agents": agents,
        "recentProjects": scan_recent_projects(),
        "capabilities": {
            "pty": true,
            "streamingAgent": true,
            "acp": true,
            "screenCapture": true,
            "screenStream": true,
            "headlessDaemon": true,
        }
    })
}
