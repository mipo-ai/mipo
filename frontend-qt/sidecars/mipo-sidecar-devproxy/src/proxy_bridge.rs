//! Native macOS ProxyBridge companion process & LaunchAgent manager.

use mipo_sidecar_rpc::{RpcContext, app_data_dir};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::fs::{self, OpenOptions};
#[cfg(target_os = "macos")]
use std::io::{BufRead, BufReader};
use std::io::Write;
use std::path::{Path, PathBuf};
#[cfg(target_os = "macos")]
use std::process::{Command, Stdio};
use std::process::Child;
use std::sync::{Arc, Mutex};
#[cfg(target_os = "macos")]
use std::thread;

const LABEL: &str = "dev.mipo.core.proxybridge";

#[derive(Clone, Debug)]
pub struct ProxyBridgePaths {
    pub executable: PathBuf,
    pub data_dir: PathBuf,
    pub startup_file: PathBuf,
    pub inspect_system_processes: bool,
}

impl ProxyBridgePaths {
    pub fn default_paths() -> Self {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
        Self {
            executable: PathBuf::from("/Applications/ProxyBridge.app/Contents/MacOS/ProxyBridge"),
            data_dir: app_data_dir("mipo-proxybridge").join("proxybridge"),
            startup_file: PathBuf::from(&home)
                .join("Library/LaunchAgents")
                .join(format!("{LABEL}.plist")),
            inspect_system_processes: true,
        }
    }

    pub fn profile_path(&self) -> PathBuf {
        self.data_dir.join("mipo.pbprofile")
    }
}

#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum BridgeState {
    Stopped = 0,
    Starting = 1,
    Running = 2,
    AwaitingApproval = 3,
    Failed = 4,
    External = 5,
}

#[allow(dead_code)]
struct InnerState {
    state: BridgeState,
    message: String,
    log: String,
    redactions: Vec<String>,
    child: Option<Arc<Mutex<Child>>>,
    child_pid: u32,
}

pub struct ProxyBridgeManager {
    paths: ProxyBridgePaths,
    inner: Arc<Mutex<InnerState>>,
}

impl ProxyBridgeManager {
    pub fn new(paths: ProxyBridgePaths) -> Self {
        Self {
            paths,
            inner: Arc::new(Mutex::new(InnerState {
                state: BridgeState::Stopped,
                message: String::new(),
                log: String::new(),
                redactions: Vec::new(),
                child: None,
                child_pid: 0,
            })),
        }
    }

    pub fn build_profile(options: &Value) -> Result<Value, String> {
        let raw_url = options["proxyUrl"].as_str().unwrap_or("").trim();
        let (scheme, host, port, username, password) = parse_strict_proxy_url(raw_url)
            .ok_or_else(|| "请填写有效的 HTTP 或 SOCKS5 代理地址及端口".to_owned())?;
        if username.len() > 255 || password.len() > 255 {
            return Err("代理用户名或密码过长".to_owned());
        }
        let apps = options["apps"].as_array().cloned().unwrap_or_default();
        if apps.len() > 5000 {
            return Err("分流规则不能超过 5000 条".to_owned());
        }
        let mut app_rules = Vec::new();
        let mut seen = HashSet::new();
        for item in apps {
            if item.get("selected").is_some() && item["selected"].as_bool() == Some(false) {
                continue;
            }
            let id = item["bundleId"].as_str().unwrap_or("").trim();
            if !is_valid_bundle_id(id) || id.starts_with("custom.") {
                let name = item["name"].as_str().unwrap_or("");
                return Err(format!(
                    "{name} 缺少真实的 macOS 应用标识，无法添加系统级分流规则"
                ));
            }
            if !seen.insert(id.to_owned()) {
                continue;
            }
            let mode = item["mode"].as_str().unwrap_or("proxy");
            let action = match mode {
                "direct" => "DIRECT",
                "block" => "BLOCK",
                "proxy" | "dev_enhanced" => "mipo-proxy",
                _ => return Err("应用代理模式无效".to_owned()),
            };
            app_rules.push(json!({
                "processNames": id,
                "targetHosts": "*",
                "targetPorts": "*",
                "protocol": "BOTH",
                "action": action,
                "enabled": true,
            }));
        }
        if app_rules.is_empty() {
            return Err("请先在应用列表勾选至少一个应用".to_owned());
        }

        // Prepend high-priority DIRECT bypass rules for loopback, LAN, and user NO_PROXY hosts
        // so ProxyBridge never hijacks local MCP servers (127.0.0.1:27645, FlyEnv, Apifox MCP, etc.).
        let no_proxy_raw = options["noProxy"].as_str().unwrap_or("");
        let mut rules = Vec::new();
        for bypass_host in build_direct_bypass_hosts(no_proxy_raw) {
            rules.push(json!({
                "processNames": "*",
                "targetHosts": bypass_host,
                "targetPorts": "*",
                "protocol": "BOTH",
                "action": "DIRECT",
                "enabled": true,
            }));
        }
        rules.extend(app_rules);
        let server = json!({
            "id": "mipo-proxy",
            "name": "MIPO",
            "type": if scheme == "http" { "http" } else { "socks5" },
            "host": host,
            "port": port,
            "username": username,
            "password": password,
            "sendDomain": true,
        });
        Ok(json!({
            "name": "MIPO Dev Proxy Launcher",
            "proxyConfigs": [server],
            "proxyRules": rules,
            "defaultProxyId": "mipo-proxy",
            "dnsEnabled": true,
        }))
    }

    pub fn launch_agent_plist(paths: &ProxyBridgePaths, run_at_load: bool) -> String {
        let exe = xml_escape(&paths.executable.to_string_lossy());
        let stdin_path = xml_escape(&paths.profile_path().to_string_lossy());
        let log_path = xml_escape(&paths.data_dir.join("startup.log").to_string_lossy());
        let run_tag = if run_at_load { "<true/>" } else { "<false/>" };
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
             <plist version=\"1.0\">\n\
             <dict>\n\
               <key>Label</key>\n\
               <string>{LABEL}</string>\n\
               <key>ProgramArguments</key>\n\
               <array>\n\
                 <string>{exe}</string>\n\
                 <string>--cli</string>\n\
                 <string>--profile</string>\n\
                 <string>-</string>\n\
                 <string>--verbose</string>\n\
                 <string>1</string>\n\
               </array>\n\
               <key>StandardInPath</key>\n\
               <string>{stdin_path}</string>\n\
               <key>StandardOutPath</key>\n\
               <string>{log_path}</string>\n\
               <key>StandardErrorPath</key>\n\
               <string>{log_path}</string>\n\
               <key>RunAtLoad</key>\n\
               {run_tag}\n\
             </dict>\n\
             </plist>\n"
        )
    }

    pub fn save_profile(&self, ctx: &RpcContext, options: &Value) -> Value {
        let profile = match Self::build_profile(options) {
            Ok(p) => p,
            Err(e) => return fail("INVALID_PROXYBRIDGE_PROFILE", &e),
        };
        let bytes = match serde_json::to_vec_pretty(&profile) {
            Ok(b) => b,
            Err(_) => return fail("PROFILE_WRITE_FAILED", "无法序列化 ProxyBridge 规则"),
        };
        if let Err(e) = write_private_file(&self.paths.profile_path(), &bytes) {
            return fail("PROFILE_WRITE_FAILED", &format!("无法保存 ProxyBridge 进程代理规则：{e}"));
        }
        ctx.notify("proxyBridgeStateChanged", self.status());
        json!({
            "ok": true,
            "ruleCount": profile["proxyRules"].as_array().map(|a| a.len()).unwrap_or(0),
            "message": "规则已保存；下次启动 ProxyBridge 时生效"
        })
    }

    fn auto_start_enabled(&self) -> bool {
        let Ok(bytes) = fs::read(&self.paths.startup_file) else {
            return false;
        };
        if bytes.len() > 16384 {
            return false;
        }
        String::from_utf8_lossy(&bytes) == Self::launch_agent_plist(&self.paths, true)
    }

    fn peer_running(&self, own_pid: u32) -> bool {
        if !self.paths.inspect_system_processes {
            return false;
        }
        #[cfg(target_os = "macos")]
        {
            if let Ok(out) = Command::new("/usr/bin/pgrep").args(["-x", "ProxyBridge"]).output()
                && out.status.success()
            {
                for line in String::from_utf8_lossy(&out.stdout).lines() {
                    if let Ok(pid) = line.trim().parse::<u32>()
                        && pid != own_pid
                    {
                        return true;
                    }
                }
            }
        }
        #[cfg(not(target_os = "macos"))]
        let _ = own_pid;
        false
    }

    fn login_pid(&self) -> u32 {
        if !self.paths.inspect_system_processes {
            return 0;
        }
        #[cfg(target_os = "macos")]
        {
            let target = agent_target();
            if let Ok(out) = Command::new("/bin/launchctl").args(["print", &target]).output()
                && out.status.success()
            {
                let text = String::from_utf8_lossy(&out.stdout);
                for line in text.lines() {
                    if let Some(rest) = line.trim().strip_prefix("pid = ")
                        && let Ok(pid) = rest.trim().parse::<u32>()
                    {
                        return pid;
                    }
                }
            }
        }
        0
    }

    pub fn status(&self) -> Value {
        let installed = is_executable(&self.paths.executable);
        let (owned, state, msg, log, own_pid) = {
            let st = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            (
                st.child.is_some(),
                st.state,
                st.message.clone(),
                st.log.clone(),
                st.child_pid,
            )
        };
        let login_pid = if owned { 0 } else { self.login_pid() };
        let external = !owned && login_pid == 0 && self.peer_running(own_pid);
        let effective_state = if owned {
            state as i32
        } else if login_pid > 0 {
            BridgeState::Running as i32
        } else if external {
            BridgeState::External as i32
        } else {
            state as i32
        };
        json!({
            "ok": true,
            "supported": cfg!(target_os = "macos"),
            "installed": installed,
            "executablePath": self.paths.executable.to_string_lossy(),
            "profileSaved": self.paths.profile_path().exists(),
            "autoStart": self.auto_start_enabled(),
            "state": effective_state,
            "owned": owned || login_pid > 0,
            "loginStarted": login_pid > 0,
            "message": msg,
            "log": log,
        })
    }

    pub fn start(&self, ctx: &RpcContext) -> Value {
        #[cfg(not(target_os = "macos"))]
        {
            let _ = ctx;
            return fail("PLATFORM_UNSUPPORTED", "当前版本的原生引擎管理支持 macOS");
        }
        #[cfg(target_os = "macos")]
        {
            if !is_executable(&self.paths.executable) {
                return fail("PROXYBRIDGE_NOT_FOUND", "请先安装官方 ProxyBridge 到应用程序目录");
            }
            {
                let st = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                if st.child.is_some() || self.peer_running(st.child_pid) {
                    return fail(
                        "PROXYBRIDGE_IN_USE",
                        "ProxyBridge 已在运行。请先停止当前引擎或退出原软件，再由 MIPO 启动",
                    );
                }
            }
            let Ok(bytes) = fs::read(self.paths.profile_path()) else {
                return fail("PROFILE_NOT_SAVED", "请先保存进程代理规则");
            };
            if bytes.len() > 4 * 1024 * 1024 {
                return fail("PROFILE_NOT_SAVED", "请先保存进程代理规则");
            }
            let Ok(doc) = serde_json::from_slice::<Value>(&bytes) else {
                return fail("INVALID_PROXYBRIDGE_PROFILE", "保存的进程代理规则无效，请重新保存");
            };
            if doc["proxyRules"].as_array().map(|a| a.is_empty()).unwrap_or(true) {
                return fail("INVALID_PROXYBRIDGE_PROFILE", "保存的进程代理规则无效，请重新保存");
            }
            let mut redactions = Vec::new();
            if let Some(cfgs) = doc["proxyConfigs"].as_array() {
                for p in cfgs {
                    for k in ["password", "username"] {
                        if let Some(s) = p[k].as_str()
                            && !s.is_empty()
                        {
                            redactions.push(s.to_owned());
                        }
                    }
                }
            }

            let mut child = match Command::new(&self.paths.executable)
                .args(["--cli", "--profile", "-", "--verbose", "1"])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
            {
                Ok(c) => c,
                Err(e) => return fail("START_FAILED", &format!("无法启动 ProxyBridge：{e}")),
            };
            let pid = child.id();
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(&bytes);
                let _ = stdin.flush();
            }
            let stdout = child.stdout.take();
            let child_arc = Arc::new(Mutex::new(child));
            {
                let mut st = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                st.redactions = redactions;
                st.log.clear();
                st.state = BridgeState::Starting;
                st.message = "正在启动 ProxyBridge".to_owned();
                st.child = Some(child_arc.clone());
                st.child_pid = pid;
            }
            ctx.notify("proxyBridgeStateChanged", self.status());

            let inner = self.inner.clone();
            let ctx_c = ctx.clone();
            let paths_c = self.paths.clone();
            thread::spawn(move || {
                if let Some(out) = stdout {
                    let reader = BufReader::new(out);
                    for line_raw in reader.lines().map_while(Result::ok) {
                        let mut line = line_raw.trim().to_owned();
                        let mut st = inner.lock().unwrap_or_else(|e| e.into_inner());
                        for secret in &st.redactions {
                            if !secret.is_empty() {
                                line = line.replace(secret, "***");
                            }
                        }
                        line = redact_url_credentials(&line);
                        st.log.push_str(&line);
                        st.log.push('\n');
                        if st.log.len() > 8000 {
                            let cut = st.log.len() - 8000;
                            st.log.drain(..cut);
                        }
                        if line.to_ascii_lowercase().contains("waiting for your approval") {
                            st.state = BridgeState::AwaitingApproval;
                        } else if line.starts_with("Redirecting traffic.") {
                            st.state = BridgeState::Running;
                        }
                        drop(st);
                        ctx_c.notify("proxyBridgeStateChanged", json!({ "changed": true }));
                    }
                }
                let exit_code = {
                    let mut ch = child_arc.lock().unwrap_or_else(|e| e.into_inner());
                    ch.wait().ok().and_then(|s| s.code()).unwrap_or(-1)
                };
                {
                    let mut st = inner.lock().unwrap_or_else(|e| e.into_inner());
                    st.child = None;
                    st.child_pid = 0;
                    if exit_code == 0 {
                        st.state = BridgeState::Stopped;
                        st.message = "ProxyBridge 已停止".to_owned();
                    } else {
                        st.state = BridgeState::Failed;
                        st.message = if st.log.is_empty() {
                            format!("ProxyBridge 异常退出（{exit_code}）")
                        } else {
                            st.log.chars().rev().take(1600).collect::<String>().chars().rev().collect()
                        };
                    }
                }
                let _ = paths_c;
                ctx_c.notify("proxyBridgeStateChanged", json!({ "changed": true }));
            });

            json!({ "ok": true, "message": "启动请求已提交，请查看引擎状态" })
        }
    }

    pub fn stop(&self, ctx: &RpcContext) -> Value {
        let child_opt = {
            let st = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            st.child.clone()
        };
        if let Some(ch_arc) = child_opt {
            if let Ok(mut ch) = ch_arc.lock() {
                let _ = ch.kill();
            }
            ctx.notify("proxyBridgeStateChanged", self.status());
            return json!({ "ok": true, "message": "正在停止 ProxyBridge 并清除进程代理规则" });
        }
        #[cfg(target_os = "macos")]
        {
            if self.login_pid() > 0 {
                let ok = Command::new("/bin/launchctl")
                    .args(["kill", "SIGTERM", &agent_target()])
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false);
                if !ok {
                    return fail("STOP_FAILED", "无法停止登录时启动的 ProxyBridge");
                }
                ctx.notify("proxyBridgeStateChanged", self.status());
                return json!({ "ok": true, "message": "已向登录引擎发送停止请求" });
            }
        }
        fail("NOT_OWNED", "MIPO 没有运行中的引擎；原软件的实例请在原软件中停止")
    }

    pub fn set_auto_start(&self, ctx: &RpcContext, enabled: bool) -> Value {
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (ctx, enabled);
            return fail("PLATFORM_UNSUPPORTED", "当前版本的开机自启支持 macOS");
        }
        #[cfg(target_os = "macos")]
        {
            if !enabled {
                if self.paths.startup_file.exists() && !self.auto_start_enabled() {
                    return fail("STARTUP_CONFLICT", "启动项内容已被其他程序修改，未删除");
                }
                if self.paths.startup_file.exists() && fs::remove_file(&self.paths.startup_file).is_err() {
                    return fail("STARTUP_WRITE_FAILED", "无法关闭开机自启");
                }
            } else {
                if !is_executable(&self.paths.executable) {
                    return fail("PROXYBRIDGE_NOT_FOUND", "请先安装官方 ProxyBridge");
                }
                if !self.paths.profile_path().exists() {
                    return fail("PROFILE_NOT_SAVED", "请先保存进程代理规则，再开启自启");
                }
                if self.paths.startup_file.exists() && !self.auto_start_enabled() {
                    return fail("STARTUP_CONFLICT", "存在同名启动项，未覆盖");
                }
                let startup_log = self.paths.data_dir.join("startup.log");
                if !startup_log.exists() && write_private_file(&startup_log, b"").is_err() {
                    return fail("STARTUP_WRITE_FAILED", "无法创建引擎日志");
                }
                let plist = Self::launch_agent_plist(&self.paths, true);
                if write_private_file(&self.paths.startup_file, plist.as_bytes()).is_err() {
                    return fail("STARTUP_WRITE_FAILED", "无法创建开机自启项");
                }
            }
            ctx.notify("proxyBridgeStateChanged", self.status());
            if self.auto_start_enabled() != enabled {
                return fail("STARTUP_VERIFY_FAILED", "启动项保存后校验失败");
            }
            json!({
                "ok": true,
                "message": if enabled { "已开启开机自启，下次登录系统时生效" } else { "已关闭开机自启，当前引擎保持原状态" }
            })
        }
    }

    pub fn open_application(&self) -> Value {
        {
            let st = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if st.child.is_some() || self.login_pid() > 0 {
                return fail("PROXYBRIDGE_IN_USE", "请先停止 MIPO 管理的引擎，再打开原软件");
            }
        }
        if !is_executable(&self.paths.executable) {
            return fail("PROXYBRIDGE_NOT_FOUND", "请先安装官方 ProxyBridge");
        }
        #[cfg(target_os = "macos")]
        {
            if let Some(bundle) = self.paths.executable.parent().and_then(Path::parent).and_then(Path::parent)
                && Command::new("/usr/bin/open").args(["-a"]).arg(bundle).spawn().is_ok()
            {
                return json!({ "ok": true });
            }
        }
        fail("OPEN_FAILED", "无法打开 ProxyBridge 原软件")
    }

    pub fn shutdown(&self) {
        let child_opt = {
            let st = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            st.child.clone()
        };
        if let Some(ch_arc) = child_opt
            && let Ok(mut ch) = ch_arc.lock()
        {
            let _ = ch.kill();
            let _ = ch.wait();
        }
    }
}

fn fail(code: &str, message: &str) -> Value {
    json!({ "ok": false, "code": code, "message": message })
}

fn build_direct_bypass_hosts(raw_no_proxy: &str) -> Vec<String> {
    const MANDATORY: &[&str] = &[
        "127.0.0.1",
        "127.0.0.0/8",
        "::1",
        "localhost",
        "10.0.0.0/8",
        "172.16.0.0/12",
        "192.168.0.0/16",
    ];
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut push_host = |h: String| {
        let low = h.trim().to_ascii_lowercase();
        if low.is_empty() || low == "<local>" || low == "0.0.0.0" {
            return;
        }
        if seen.insert(low) {
            out.push(h.trim().to_owned());
        }
    };
    for m in MANDATORY {
        push_host((*m).to_owned());
    }
    for tok in raw_no_proxy.split(|c: char| c == ',' || c == ';' || c.is_whitespace()) {
        let trimmed = tok.trim().trim_matches(|c| c == '[' || c == ']');
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("<local>") {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix('.') {
            if !rest.is_empty() {
                push_host(format!("*.{rest}"));
                push_host(rest.to_owned());
            }
        } else {
            push_host(trimmed.to_owned());
        }
    }
    out
}

fn is_valid_bundle_id(s: &str) -> bool {
    let bytes = s.as_bytes();
    !bytes.is_empty()
        && bytes[0].is_ascii_alphanumeric()
        && bytes
            .iter()
            .all(|&b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
}

fn parse_strict_proxy_url(raw: &str) -> Option<(String, String, u16, String, String)> {
    let (scheme_raw, rest) = raw.split_once("://")?;
    let scheme = scheme_raw.to_ascii_lowercase();
    if !matches!(scheme.as_str(), "http" | "socks5" | "socks5h") {
        return None;
    }
    if rest.contains('?') || rest.contains('#') {
        return None;
    }
    let authority = match rest.split_once('/') {
        Some((a, tail)) if tail.is_empty() => a,
        Some(_) => return None,
        None => rest,
    };
    let (userinfo, hostport) = match authority.rsplit_once('@') {
        Some((u, hp)) => (Some(u), hp),
        None => (None, authority),
    };
    let (username, password) = match userinfo {
        Some(u) => match u.split_once(':') {
            Some((usr, pwd)) => (pct_decode(usr), pct_decode(pwd)),
            None => (pct_decode(u), String::new()),
        },
        None => (String::new(), String::new()),
    };
    let (host, port_str) = if let Some(h) = hostport.strip_prefix('[') {
        h.split_once("]:")?
    } else {
        hostport.rsplit_once(':')?
    };
    if host.trim().is_empty() {
        return None;
    }
    let port: u16 = port_str.parse().ok()?;
    if port == 0 {
        return None;
    }
    Some((scheme, host.to_owned(), port, username, password))
}

fn pct_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(val) = u8::from_str_radix(&s[i + 1..i + 3], 16)
        {
            out.push(val);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_owned())
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn is_executable(path: &Path) -> bool {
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

fn write_private_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Ok(meta) = fs::symlink_metadata(path)
        && meta.file_type().is_symlink()
    {
        return Err("symlink refused".into());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
        }
    }
    let tmp = path.with_extension("tmp.pb");
    let mut f = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&tmp)
        .map_err(|e| e.to_string())?;
    f.write_all(bytes).map_err(|e| e.to_string())?;
    let _ = f.sync_all();
    drop(f);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
    }
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        e.to_string()
    })
}

#[cfg(target_os = "macos")]
fn agent_target() -> String {
    let uid = Command::new("/usr/bin/id")
        .arg("-u")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_owned())
        .unwrap_or_else(|| "501".to_owned());
    format!("gui/{uid}/{LABEL}")
}

#[cfg(target_os = "macos")]
fn redact_url_credentials(line: &str) -> String {
    let mut out = line.to_owned();
    for prefix in ["https://", "http://", "socks5h://", "socks5://"] {
        let mut search_from = 0;
        while let Some(pos) = out[search_from..].find(prefix) {
            let start = search_from + pos + prefix.len();
            let rest = &out[start..];
            let end_of_tok = rest
                .find(|c: char| c.is_whitespace() || c == '/')
                .unwrap_or(rest.len());
            if let Some(at_pos) = rest[..end_of_tok].find('@') {
                out.replace_range(start..start + at_pos, "***");
                search_from = start + 4;
            } else {
                search_from = start;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_sanitized_profile_and_launch_agent() {
        assert!(ProxyBridgeManager::build_profile(&json!({ "proxyUrl": "ftp://127.0.0.1:21" })).is_err());
        assert!(ProxyBridgeManager::build_profile(&json!({
            "proxyUrl": "http://127.0.0.1:8888",
            "apps": [{ "bundleId": "custom.not-a-bundle", "name": "Custom" }]
        }))
        .is_err());

        let profile = ProxyBridgeManager::build_profile(&json!({
            "proxyUrl": "http://user:p%40ss@127.0.0.1:8888",
            "noProxy": "localhost,127.0.0.1,.apifox.com",
            "apps": [
                { "bundleId": "com.example.one", "name": "One", "mode": "dev_enhanced", "selected": true },
                { "bundleId": "com.example.two", "name": "Two", "mode": "direct", "selected": true },
                { "bundleId": "com.example.two", "name": "Dup", "mode": "block", "selected": true },
                { "bundleId": "com.example.three", "name": "Off", "mode": "proxy", "selected": false }
            ]
        }))
        .unwrap();
        let rules = profile["proxyRules"].as_array().unwrap();
        // Mandatory loopback + LAN + .apifox.com DIRECT bypass rules precede per-app rules
        assert!(rules.len() >= 9);
        assert_eq!(rules[0]["action"], "DIRECT");
        assert_eq!(rules[0]["targetHosts"], "127.0.0.1");
        assert!(rules.iter().any(|r| r["action"] == "DIRECT" && r["targetHosts"] == "*.apifox.com"));
        let app_one_idx = rules.iter().position(|r| r["processNames"] == "com.example.one").unwrap();
        let loopback_idx = rules.iter().position(|r| r["targetHosts"] == "127.0.0.1" && r["action"] == "DIRECT").unwrap();
        assert!(loopback_idx < app_one_idx, "DIRECT loopback rule must precede wildcard proxy rule");
        assert_eq!(rules[app_one_idx]["action"], "mipo-proxy");
        let app_two = rules.iter().find(|r| r["processNames"] == "com.example.two").unwrap();
        assert_eq!(app_two["action"], "DIRECT");
        assert_eq!(profile["proxyConfigs"][0]["password"], "p@ss");

        let tmp = tempfile::tempdir().unwrap();
        let exe = tmp.path().join("ProxyBridge");
        fs::write(&exe, "#!/bin/sh\nexit 0\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let paths = ProxyBridgePaths {
            executable: exe,
            data_dir: tmp.path().join("data"),
            startup_file: tmp.path().join("LaunchAgents/dev.mipo.core.proxybridge.plist"),
            inspect_system_processes: false,
        };
        let plist = ProxyBridgeManager::launch_agent_plist(&paths, true);
        assert!(plist.contains("dev.mipo.core.proxybridge"));
        assert!(plist.contains("RunAtLoad"));
        assert!(!plist.contains("p@ss"));

        let mgr = ProxyBridgeManager::new(paths.clone());
        let ctx = RpcContext::new(Box::new(std::io::sink()));
        let saved = mgr.save_profile(&ctx, &json!({
            "proxyUrl": "socks5h://user:secret%40pw@127.0.0.1:1080",
            "apps": [{ "bundleId": "com.example.one", "name": "One", "selected": true }]
        }));
        assert_eq!(saved["ok"], true);
        #[cfg(target_os = "macos")]
        {
            assert_eq!(mgr.set_auto_start(&ctx, true)["ok"], true);
            assert_eq!(mgr.status()["autoStart"], true);
            assert_eq!(mgr.set_auto_start(&ctx, false)["ok"], true);
            assert_eq!(mgr.status()["autoStart"], false);
        }
    }
}
