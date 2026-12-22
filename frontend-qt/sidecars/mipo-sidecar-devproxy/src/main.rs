//! MIPO Dev Proxy Launcher (`mipo.devproxy`) MAPS v4 native sidecar.

mod proxy_bridge;
mod user_env;

#[cfg(windows)]
use mipo_sidecar_rpc::hide_console_window;
use mipo_sidecar_rpc::{
    RpcContext, RpcErr, SidecarHandler, proxy_detect, serve_stdio, sys_apps,
};
use proxy_bridge::{ProxyBridgeManager, ProxyBridgePaths};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

struct DevProxySidecar {
    bridge: ProxyBridgeManager,
}

const SIDECAR_BUILD_TAG: &str = "2.2.5";

/// Extract `<uap5:ExecutionAlias Alias="..."/>` or `<desktop:ExecutionAlias Alias="..."/>`
/// from an MSIX package's `AppxManifest.xml` so we always find the true registered alias name
/// even when it differs from the raw binary filename.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn extract_msix_manifest_aliases(manifest_xml: &str) -> Vec<String> {
    let mut aliases = Vec::new();
    let mut rest = manifest_xml;
    while let Some(pos) = rest.find("ExecutionAlias") {
        let after = &rest[pos..];
        let end = after.find('>').unwrap_or(after.len());
        let tag = &after[..end];
        let extracted = tag
            .find("Alias=\"")
            .and_then(|a_pos| {
                let val_rest = &tag[a_pos + 7..];
                val_rest.find('"').map(|q_end| &val_rest[..q_end])
            })
            .or_else(|| {
                tag.find("Alias='").and_then(|a_pos| {
                    let val_rest = &tag[a_pos + 7..];
                    val_rest.find('\'').map(|q_end| &val_rest[..q_end])
                })
            });
        if let Some(raw_alias) = extracted {
            let alias = raw_alias.trim();
            if !alias.is_empty() && !aliases.iter().any(|x: &String| x.eq_ignore_ascii_case(alias)) {
                aliases.push(alias.to_owned());
            }
        }
        rest = &after[end..];
    }
    aliases
}

/// For Windows MSIX packages (`C:\Program Files\WindowsApps\<pkg>\...\Foo.exe`), prefer the
/// per-user App Execution Alias (`%LOCALAPPDATA%\Microsoft\WindowsApps\<alias>`) when present
/// so the packaged app starts with full MSIX identity (preserving original taskbar icon) AND
/// inherits our hydrated proxy+user env.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn resolve_windows_msix_alias(exe_path: &str, local_app_data: &str) -> Option<String> {
    let trimmed = exe_path.trim();
    let lad = local_app_data.trim();
    if trimmed.is_empty() || lad.is_empty() {
        return None;
    }
    let norm = trimmed.replace('/', "\\");
    let low = norm.to_ascii_lowercase();
    let marker = "\\program files\\windowsapps\\";
    let marker_idx = low.find(marker)?;
    let sep = if lad.ends_with('\\') || lad.ends_with('/') { "" } else { "\\" };
    let alias_dir = format!("{}{sep}Microsoft\\WindowsApps", lad.replace('/', "\\"));

    // 1. Check declared ExecutionAlias entries in the package's AppxManifest.xml
    let after_root = &norm[marker_idx + marker.len()..];
    if let Some(pkg_end) = after_root.find('\\') {
        let pkg_root = &norm[..marker_idx + marker.len() + pkg_end];
        let manifest_path = format!("{pkg_root}\\AppxManifest.xml");
        if let Ok(xml) = fs::read_to_string(&manifest_path) {
            for alias in extract_msix_manifest_aliases(&xml) {
                let cand = format!("{alias_dir}\\{alias}");
                if Path::new(&cand).exists() {
                    return Some(cand);
                }
            }
        }
    }

    // 2. Fall back to matching the binary filename in WindowsApps alias directory
    let file_name = norm.rsplit('\\').next().filter(|s| !s.is_empty())?;
    let candidate = format!("{alias_dir}\\{file_name}");
    Some(candidate)
}

/// Native Win32 COM activation via `IApplicationActivationManager::ActivateApplication` for
/// packaged Windows Store / MSIX apps (e.g. OpenAI Codex) that have no App Execution Alias.
/// Activating via AUMID keeps 100% original MSIX taskbar icon & pinned grouping, preserves full
/// Windows user env (e.g. APIFOX_ACCESS_TOKEN), AND passes Chromium `--proxy-server` arguments!
#[cfg(windows)]
fn activate_windows_msix_aumid(aumid: &str, args: &str) -> Option<u32> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;

    #[repr(C)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    // CLSID_ApplicationActivationManager = {45BA127D-10A8-46EA-8AB7-56EA9078943C}
    const CLSID_APP_ACTIVATION_MANAGER: Guid = Guid {
        data1: 0x45BA127D,
        data2: 0x10A8,
        data3: 0x46EA,
        data4: [0x8A, 0xB7, 0x56, 0xEA, 0x90, 0x78, 0x94, 0x3C],
    };
    // IID_IApplicationActivationManager = {2E941141-7F97-4756-BA1D-9DECDE894A3D}
    const IID_IAPP_ACTIVATION_MANAGER: Guid = Guid {
        data1: 0x2E941141,
        data2: 0x7F97,
        data3: 0x4756,
        data4: [0xBA, 0x1D, 0x9D, 0xEC, 0xDE, 0x89, 0x4A, 0x3D],
    };
    const CLSCTX_LOCAL_SERVER: u32 = 0x4;
    const COINIT_APARTMENTTHREADED: u32 = 0x2;

    #[repr(C)]
    struct IApplicationActivationManagerVtbl {
        query_interface: unsafe extern "system" fn(*mut std::ffi::c_void, *const Guid, *mut *mut std::ffi::c_void) -> i32,
        add_ref: unsafe extern "system" fn(*mut std::ffi::c_void) -> u32,
        release: unsafe extern "system" fn(*mut std::ffi::c_void) -> u32,
        activate_application: unsafe extern "system" fn(
            *mut std::ffi::c_void,
            *const u16,
            *const u16,
            u32,
            *mut u32,
        ) -> i32,
    }

    #[repr(C)]
    struct IApplicationActivationManager {
        vtbl: *const IApplicationActivationManagerVtbl,
    }

    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoInitializeEx(pv_reserved: *mut std::ffi::c_void, dw_co_init: u32) -> i32;
        fn CoUninitialize();
        fn CoCreateInstance(
            rclsid: *const Guid,
            p_unk_outer: *mut std::ffi::c_void,
            dw_cls_context: u32,
            riid: *const Guid,
            ppv: *mut *mut std::ffi::c_void,
        ) -> i32;
    }

    let trimmed = aumid.trim();
    if trimmed.is_empty() {
        return None;
    }
    let wide_aumid: Vec<u16> = OsStr::new(trimmed).encode_wide().chain(std::iter::once(0)).collect();
    let wide_args: Vec<u16> = OsStr::new(args.trim()).encode_wide().chain(std::iter::once(0)).collect();

    unsafe {
        let co_hr = CoInitializeEx(ptr::null_mut(), COINIT_APARTMENTTHREADED);
        let should_uninit = co_hr >= 0;
        let mut raw_mgr: *mut std::ffi::c_void = ptr::null_mut();
        let hr = CoCreateInstance(
            &CLSID_APP_ACTIVATION_MANAGER,
            ptr::null_mut(),
            CLSCTX_LOCAL_SERVER,
            &IID_IAPP_ACTIVATION_MANAGER,
            &mut raw_mgr,
        );
        let mut out_pid: u32 = 0;
        let ok = if hr >= 0 && !raw_mgr.is_null() {
            let mgr = raw_mgr as *mut IApplicationActivationManager;
            let vtbl = (*mgr).vtbl;
            let args_ptr = if args.trim().is_empty() { ptr::null() } else { wide_args.as_ptr() };
            let act_hr = ((*vtbl).activate_application)(raw_mgr, wide_aumid.as_ptr(), args_ptr, 0, &mut out_pid);
            ((*vtbl).release)(raw_mgr);
            act_hr >= 0
        } else {
            false
        };
        if should_uninit {
            CoUninitialize();
        }
        if ok && out_pid > 0 { Some(out_pid) } else { None }
    }
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn normalize_windows_taskkill_name(target_proc: &str) -> String {
    let trimmed = target_proc.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.to_ascii_lowercase().ends_with(".exe") {
        trimmed.to_owned()
    } else {
        format!("{trimmed}.exe")
    }
}

fn should_strip_host_env_key(key: &str) -> bool {
    let upper = key.trim().to_ascii_uppercase();
    upper.starts_with("MIPO_") || upper.starts_with("QT_") || upper.starts_with("QML")
}

#[cfg_attr(target_os = "linux", allow(dead_code))]
fn strip_mipo_host_env(cmd: &mut Command) {
    for (k, _) in std::env::vars_os() {
        let s = k.to_string_lossy();
        if should_strip_host_env_key(&s) {
            cmd.env_remove(&k);
        }
    }
}

fn resolve_macos_app_bundle(bundle_path: &str, exe_path: &str) -> Option<PathBuf> {
    let trimmed_bundle = bundle_path.trim();
    if !trimmed_bundle.is_empty() && trimmed_bundle.to_ascii_lowercase().ends_with(".app") {
        let p = PathBuf::from(trimmed_bundle);
        if p.is_dir() {
            return Some(p);
        }
    }
    let trimmed_exe = exe_path.trim();
    if !trimmed_exe.is_empty() {
        let mut cursor = Path::new(trimmed_exe).parent();
        while let Some(dir) = cursor {
            if dir
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("app"))
                && dir.is_dir()
            {
                return Some(dir.to_path_buf());
            }
            cursor = dir.parent();
        }
    }
    None
}

fn sanitize_no_proxy(raw: &str) -> String {
    const MANDATORY: &[&str] = &[
        "localhost",
        "127.0.0.1",
        "127.0.0.0/8",
        "::1",
        "[::1]",
        "0.0.0.0",
        ".local",
        "localhost.localdomain",
    ];
    let mut out: Vec<String> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut push_unique = |tok: &str| {
        let mut s = tok.trim().to_owned();
        if s.is_empty() || s.eq_ignore_ascii_case("<local>") {
            return;
        }
        if let Some(rest) = s.strip_prefix("*.") {
            if !rest.is_empty() {
                s = format!(".{rest}");
            }
        }
        let key = s.to_ascii_lowercase();
        if seen.insert(key) {
            out.push(s);
        }
    };
    for m in MANDATORY {
        push_unique(m);
    }
    for part in raw.split(|c: char| c == ',' || c == ';' || c.is_whitespace()) {
        push_unique(part);
    }
    out.join(",")
}

fn build_global_agent_no_proxy(sanitized_no_proxy: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut push_unique = |s: String| {
        let key = s.to_ascii_lowercase();
        if !key.is_empty() && seen.insert(key) {
            out.push(s);
        }
    };
    for part in sanitized_no_proxy.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(rest) = part.strip_prefix('.') {
            if !rest.is_empty() {
                push_unique(format!("*.{rest}"));
                push_unique(rest.to_owned());
            }
        } else {
            push_unique(part.to_owned());
        }
    }
    out.join(",")
}

fn build_chromium_bypass_list(sanitized_no_proxy: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut push_unique = |s: String| {
        let key = s.to_ascii_lowercase();
        if !key.is_empty() && seen.insert(key) {
            out.push(s);
        }
    };
    for part in sanitized_no_proxy.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        if part == "::1" {
            push_unique("[::1]".to_owned());
        } else if let Some(rest) = part.strip_prefix('.') {
            if !rest.is_empty() {
                push_unique(format!("*.{rest}"));
                push_unique(rest.to_owned());
            }
        } else {
            push_unique(part.to_owned());
        }
    }
    push_unique("<local>".to_owned());
    out.join(";")
}

fn is_ai_mcp_host_app(app_name: &str, process_name: &str, bundle_id: &str, path_hint: &str) -> bool {
    let hay = format!(
        "{} {} {} {}",
        app_name.to_ascii_lowercase(),
        process_name.to_ascii_lowercase(),
        bundle_id.to_ascii_lowercase(),
        path_hint.to_ascii_lowercase()
    );
    [
        "codex",
        "chatgpt",
        "com.openai.codex",
        "com.openai.chat",
        "com.anthropic.claudefordesktop",
        "claude.app",
        "claude.exe",
    ]
    .iter()
    .any(|kw| hay.contains(kw))
}

fn should_inject_all_proxy(
    proxy_kind: &str,
    separate_proxy_urls: bool,
    http_proxy: &str,
    socks_proxy: &str,
) -> bool {
    if socks_proxy.trim().is_empty() {
        return false;
    }
    let kind = proxy_kind.trim().to_ascii_lowercase();
    if kind == "http" || kind == "https" {
        return false;
    }
    if kind == "socks" || kind == "socks5" || http_proxy.trim().to_ascii_lowercase().starts_with("socks") {
        return true;
    }
    separate_proxy_urls && socks_proxy.trim().to_ascii_lowercase().starts_with("socks")
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
struct MacOpenSpec<'a> {
    bundle_dir: &'a Path,
    restart_if_running: bool,
    mode: &'a str,
    http_proxy: &'a str,
    socks_proxy: &'a str,
    no_proxy: &'a str,
    inject_chromium: bool,
    inject_all_proxy: bool,
    is_mcp_host: bool,
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn build_macos_open_args(spec: &MacOpenSpec<'_>) -> Vec<String> {
    let mut args = Vec::new();
    if !spec.restart_if_running {
        args.push("-n".to_owned());
    }
    args.push("-a".to_owned());
    args.push(spec.bundle_dir.to_string_lossy().into_owned());

    if spec.mode == "direct" {
        for key in [
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "http_proxy",
            "https_proxy",
            "ALL_PROXY",
            "all_proxy",
            "NO_PROXY",
            "no_proxy",
            "NODE_USE_ENV_PROXY",
            "GLOBAL_AGENT_HTTP_PROXY",
            "GLOBAL_AGENT_HTTPS_PROXY",
            "GLOBAL_AGENT_NO_PROXY",
        ] {
            args.push("--env".to_owned());
            args.push(key.to_owned());
        }
        if spec.inject_chromium {
            args.push("--args".to_owned());
            args.push("--no-proxy-server".to_owned());
        }
    } else {
        let safe_no_proxy = sanitize_no_proxy(spec.no_proxy);
        let global_agent_no_proxy = build_global_agent_no_proxy(&safe_no_proxy);
        let bypass_list = build_chromium_bypass_list(&safe_no_proxy);
        let mut envs: Vec<(&str, String)> = vec![
            ("HTTP_PROXY", spec.http_proxy.to_owned()),
            ("HTTPS_PROXY", spec.http_proxy.to_owned()),
            ("http_proxy", spec.http_proxy.to_owned()),
            ("https_proxy", spec.http_proxy.to_owned()),
            ("NO_PROXY", safe_no_proxy.clone()),
            ("no_proxy", safe_no_proxy),
        ];
        let mut unset_keys: Vec<&str> = Vec::new();
        if spec.inject_all_proxy {
            envs.push(("ALL_PROXY", spec.socks_proxy.to_owned()));
            envs.push(("all_proxy", spec.socks_proxy.to_owned()));
        } else {
            unset_keys.push("ALL_PROXY");
            unset_keys.push("all_proxy");
        }
        // AI MCP hosts (Codex / ChatGPT / Claude) spawn Node/Python stdio MCP child processes (e.g. Apifox MCP):
        // forcing NODE_USE_ENV_PROXY + GLOBAL_AGENT_* breaks Axios/Node CONNECT tunnels & local MCP bridges.
        if spec.mode == "dev_enhanced" && !spec.is_mcp_host {
            envs.push(("NODE_USE_ENV_PROXY", "1".to_owned()));
            envs.push(("GLOBAL_AGENT_HTTP_PROXY", spec.http_proxy.to_owned()));
            envs.push(("GLOBAL_AGENT_HTTPS_PROXY", spec.http_proxy.to_owned()));
            envs.push(("GLOBAL_AGENT_NO_PROXY", global_agent_no_proxy));
        } else {
            unset_keys.push("NODE_USE_ENV_PROXY");
            unset_keys.push("GLOBAL_AGENT_HTTP_PROXY");
            unset_keys.push("GLOBAL_AGENT_HTTPS_PROXY");
            unset_keys.push("GLOBAL_AGENT_NO_PROXY");
        }
        for (k, v) in envs {
            args.push("--env".to_owned());
            args.push(format!("{k}={v}"));
        }
        for k in unset_keys {
            args.push("--env".to_owned());
            args.push(k.to_owned());
        }
        if spec.inject_chromium {
            args.push("--args".to_owned());
            args.push(format!("--proxy-server={}", spec.http_proxy));
            args.push(format!("--proxy-bypass-list={bypass_list}"));
        }
    }
    args
}

#[cfg(target_os = "macos")]
fn find_macos_target_pids(app_bundle: Option<&Path>, exe_path: &str, target_proc: &str) -> Vec<u32> {
    let Ok(out) = Command::new("/bin/ps").args(["-axo", "pid=,comm="]).output() else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let bundle_prefix = app_bundle.map(|b| format!("{}/Contents/", b.to_string_lossy().trim_end_matches('/')));
    let self_pid = std::process::id();
    let mut pids = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some((pid_str, comm)) = trimmed.split_once(char::is_whitespace) else {
            continue;
        };
        let Ok(pid) = pid_str.trim().parse::<u32>() else {
            continue;
        };
        if pid == self_pid || pid == 0 {
            continue;
        }
        let comm = comm.trim();
        let low_comm = comm.to_ascii_lowercase();
        if low_comm.contains("mipo-ai") || low_comm.contains("mipo-memory") || low_comm.contains("mipo-sidecar") {
            continue;
        }
        let matched = if let Some(ref prefix) = bundle_prefix {
            comm.starts_with(prefix) || (!exe_path.is_empty() && comm == exe_path)
        } else if !exe_path.is_empty() {
            comm == exe_path
                || Path::new(comm)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| !target_proc.is_empty() && n.eq_ignore_ascii_case(target_proc))
        } else {
            !target_proc.is_empty()
                && Path::new(comm)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case(target_proc))
        };
        if matched {
            pids.push(pid);
        }
    }
    pids
}

#[cfg(windows)]
fn is_windows_proc_running(target_proc: &str) -> bool {
    if target_proc.trim().is_empty() {
        return false;
    }
    let mut cmd = Command::new("tasklist.exe");
    cmd.args(["/FI", &format!("IMAGENAME eq {target_proc}"), "/NH", "/FO", "CSV"]);
    hide_console_window(&mut cmd);
    let Ok(out) = cmd.output() else {
        return false;
    };
    let needle = target_proc.to_ascii_lowercase();
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .any(|line| line.to_ascii_lowercase().contains(&needle))
}

fn stop_target_process_and_wait(app_bundle: Option<&Path>, exe_path: &str, target_proc: &str) {
    if target_proc.is_empty()
        || target_proc.to_ascii_lowercase().starts_with("mipo-ai")
        || target_proc.to_ascii_lowercase().contains("mipo-memory")
    {
        return;
    }
    #[cfg(target_os = "macos")]
    {
        let _ = target_proc;
        let pids = find_macos_target_pids(app_bundle, exe_path, target_proc);
        if pids.is_empty() {
            return;
        }
        let pid_args: Vec<String> = pids.iter().map(|p| p.to_string()).collect();
        let _ = Command::new("/bin/kill").arg("-TERM").args(&pid_args).status();
        for _ in 0..30 {
            thread::sleep(Duration::from_millis(100));
            if find_macos_target_pids(app_bundle, exe_path, target_proc).is_empty() {
                return;
            }
        }
        let remaining = find_macos_target_pids(app_bundle, exe_path, target_proc);
        if !remaining.is_empty() {
            let rem_args: Vec<String> = remaining.iter().map(|p| p.to_string()).collect();
            let _ = Command::new("/bin/kill").arg("-KILL").args(&rem_args).status();
            for _ in 0..10 {
                thread::sleep(Duration::from_millis(100));
                if find_macos_target_pids(app_bundle, exe_path, target_proc).is_empty() {
                    break;
                }
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        let _ = (app_bundle, exe_path);
        let _ = Command::new("/usr/bin/pkill").args(["-x", target_proc]).status();
        for _ in 0..25 {
            thread::sleep(Duration::from_millis(100));
            let still = Command::new("/usr/bin/pgrep")
                .args(["-x", target_proc])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success());
            if !still {
                return;
            }
        }
        let _ = Command::new("/usr/bin/pkill").args(["-9", "-x", target_proc]).status();
        thread::sleep(Duration::from_millis(200));
    }
    #[cfg(windows)]
    {
        let _ = (app_bundle, exe_path);
        let im_name = normalize_windows_taskkill_name(target_proc);
        if im_name.is_empty() {
            return;
        }
        let mut k = Command::new("taskkill.exe");
        k.args(["/IM", &im_name, "/T", "/F"]);
        hide_console_window(&mut k);
        let _ = k.status();
        for _ in 0..35 {
            thread::sleep(Duration::from_millis(100));
            if !is_windows_proc_running(&im_name) {
                return;
            }
        }
    }
}

impl DevProxySidecar {
    fn new() -> Self {
        Self {
            bridge: ProxyBridgeManager::new(ProxyBridgePaths::default_paths()),
        }
    }

    fn launch_app_with_proxy(&self, options: &Value) -> Value {
        let app_name = options["name"].as_str().unwrap_or("").trim();
        let process_name = options["processName"].as_str().unwrap_or("").trim();
        let bundle_id = options["bundleId"].as_str().unwrap_or("").trim();
        #[allow(unused_mut)]
        let mut exe_path = options["executablePath"].as_str().unwrap_or("").trim().to_owned();
        let bundle_path = options["bundlePath"].as_str().unwrap_or("").trim();
        let mode = options["mode"].as_str().unwrap_or("dev_enhanced").trim();
        let host = {
            let h = options["proxyHost"].as_str().unwrap_or("127.0.0.1").trim();
            if h.is_empty() { "127.0.0.1" } else { h }
        };
        let port = options["proxyPort"].as_u64().filter(|&p| p > 0 && p <= 65535).unwrap_or(8888);
        let http_proxy = match options["httpProxy"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
            Some(v) => v.to_owned(),
            None => format!("http://{host}:{port}"),
        };
        let socks_proxy = match options["socksProxy"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
            Some(v) => v.to_owned(),
            None => format!("socks5://{host}:{port}"),
        };
        let raw_no_proxy = options["noProxy"]
            .as_str()
            .unwrap_or("localhost,127.0.0.1,127.0.0.0/8,::1,[::1],0.0.0.0,.local,10.0.0.0/8,172.16.0.0/12,192.168.0.0/16,.apifox.com,.apifox.cn")
            .trim();
        let no_proxy = sanitize_no_proxy(raw_no_proxy);
        let global_agent_no_proxy = build_global_agent_no_proxy(&no_proxy);
        let bypass_list = build_chromium_bypass_list(&no_proxy);
        let proxy_kind = options["proxyKind"].as_str().unwrap_or("").trim();
        let separate_proxy_urls = options["separateProxyUrls"].as_bool().unwrap_or(false);
        let is_mcp_host = is_ai_mcp_host_app(app_name, process_name, bundle_id, &format!("{bundle_path} {exe_path}"));
        let inject_all_proxy = !is_mcp_host && should_inject_all_proxy(proxy_kind, separate_proxy_urls, &http_proxy, &socks_proxy);
        let inject_chromium = options["injectChromiumFlag"].as_bool().unwrap_or(true);
        let restart_if_running = options["restartIfRunning"].as_bool().unwrap_or(false);

        #[cfg(target_os = "macos")]
        {
            if (exe_path.is_empty() || !Path::new(&exe_path).exists())
                && !bundle_path.is_empty()
                && Path::new(bundle_path).exists()
            {
                let macos_dir = Path::new(bundle_path).join("Contents/MacOS");
                if let Ok(rd) = fs::read_dir(&macos_dir) {
                    for e in rd.flatten() {
                        if e.path().is_file() {
                            exe_path = e.path().to_string_lossy().into_owned();
                            break;
                        }
                    }
                }
            }
        }
        #[cfg(not(target_os = "macos"))]
        let _ = bundle_path;

        let app_bundle = if cfg!(target_os = "macos") {
            resolve_macos_app_bundle(bundle_path, &exe_path)
        } else {
            None
        };

        let is_win_msix = cfg!(windows) && bundle_id.contains('!');
        if (exe_path.is_empty() || !Path::new(&exe_path).exists()) && !is_win_msix && app_bundle.is_none() {
            return json!({
                "ok": false,
                "errorCode": "EXECUTABLE_NOT_FOUND",
                "message": format!("未找到应用可执行文件：{}", if app_name.is_empty() { exe_path.as_str() } else { app_name })
            });
        }

        let target_proc = if !process_name.is_empty() {
            process_name.to_owned()
        } else {
            Path::new(&exe_path)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_owned()
        };

        if restart_if_running {
            stop_target_process_and_wait(app_bundle.as_deref(), &exe_path, &target_proc);
        }

        let mut pid: u32 = 0;
        let mut started = false;
        #[allow(unused_mut)]
        let mut launch_method = "direct";
        let mut env_stats = user_env::HydrationStats::default();

        #[cfg(target_os = "macos")]
        if let Some(ref bundle_dir) = app_bundle {
            let open_args = build_macos_open_args(&MacOpenSpec {
                bundle_dir,
                restart_if_running,
                mode,
                http_proxy: &http_proxy,
                socks_proxy: &socks_proxy,
                no_proxy: &no_proxy,
                inject_chromium,
                inject_all_proxy,
                is_mcp_host,
            });
            let mut open_cmd = Command::new("/usr/bin/open");
            strip_mipo_host_env(&mut open_cmd);
            open_cmd
                .args(&open_args)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            if open_cmd.status().is_ok_and(|s| s.success()) {
                started = true;
                launch_method = "macos_open";
                for _ in 0..3 {
                    thread::sleep(Duration::from_millis(200));
                    if let Some(&found_pid) =
                        find_macos_target_pids(Some(bundle_dir), &exe_path, &target_proc).first()
                    {
                        pid = found_pid;
                        break;
                    }
                }
            }
        }

        // For Windows MSIX packages (e.g. OpenAI Codex in C:\Program Files\WindowsApps\...),
        // NEVER spawn the raw unpackaged .exe first when no App Execution Alias exists — doing so
        // strips MSIX package identity and replaces the taskbar icon with a generic fallback .ico!
        // Order: 1) App Execution Alias (full MSIX identity + original icon + env injection)
        //        2) Native AUMID COM activation (full MSIX identity + original icon + Chromium proxy args)
        //        3) explorer.exe shell:AppsFolder\<AUMID> (original icon)
        //        4) Raw .exe fallback only if all MSIX paths fail.
        #[cfg(windows)]
        let mut msix_alias_found = String::new();
        #[cfg(windows)]
        if !started && is_win_msix {
            let raw_win = exe_path.replace('/', "\\");
            let lad = std::env::var("LOCALAPPDATA").unwrap_or_default();
            if let Some(alias) = resolve_windows_msix_alias(&raw_win, &lad)
                && Path::new(&alias).exists()
            {
                msix_alias_found = alias;
            } else if !bundle_id.is_empty() {
                let aumid_args = if !inject_chromium {
                    String::new()
                } else if mode == "direct" {
                    "--no-proxy-server".to_owned()
                } else {
                    format!("--proxy-server={http_proxy} --proxy-bypass-list={bypass_list}")
                };
                if let Some(activated_pid) = activate_windows_msix_aumid(&bundle_id, &aumid_args) {
                    pid = activated_pid;
                    started = true;
                    launch_method = "msix_aumid_com";
                } else {
                    let mut exp = Command::new("explorer.exe");
                    env_stats = user_env::hydrate_user_launch_env(&mut exp, should_strip_host_env_key);
                    exp.arg(format!("shell:AppsFolder\\{bundle_id}"));
                    if let Ok(child) = exp.spawn() {
                        pid = child.id();
                        started = true;
                        launch_method = "msix_explorer";
                    }
                }
            }
        }

        if !started && !exe_path.is_empty() && Path::new(&exe_path).exists() {
            #[cfg(windows)]
            let launch_exe = if !msix_alias_found.is_empty() {
                launch_method = "windowsapps_alias";
                msix_alias_found
            } else {
                exe_path.replace('/', "\\")
            };
            #[cfg(not(windows))]
            let launch_exe = exe_path.clone();

            let mut cmd = Command::new(&launch_exe);
            env_stats = user_env::hydrate_user_launch_env(&mut cmd, should_strip_host_env_key);
            if let Some(parent) = Path::new(&launch_exe).parent() {
                cmd.current_dir(parent);
            }
            cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());

            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
                cmd.creation_flags(CREATE_NEW_PROCESS_GROUP);
            }

            if mode == "direct" {
                for k in [
                    "HTTP_PROXY",
                    "HTTPS_PROXY",
                    "ALL_PROXY",
                    "http_proxy",
                    "https_proxy",
                    "all_proxy",
                    "NO_PROXY",
                    "no_proxy",
                    "NODE_USE_ENV_PROXY",
                    "GLOBAL_AGENT_HTTP_PROXY",
                    "GLOBAL_AGENT_HTTPS_PROXY",
                    "GLOBAL_AGENT_NO_PROXY",
                ] {
                    cmd.env_remove(k);
                }
                if inject_chromium {
                    cmd.arg("--no-proxy-server");
                }
            } else {
                cmd.env("HTTP_PROXY", &http_proxy)
                    .env("HTTPS_PROXY", &http_proxy)
                    .env("http_proxy", &http_proxy)
                    .env("https_proxy", &http_proxy)
                    .env("NO_PROXY", &no_proxy)
                    .env("no_proxy", &no_proxy);
                if inject_all_proxy {
                    cmd.env("ALL_PROXY", &socks_proxy)
                        .env("all_proxy", &socks_proxy);
                } else {
                    cmd.env_remove("ALL_PROXY").env_remove("all_proxy");
                }
                if mode == "dev_enhanced" && !is_mcp_host {
                    cmd.env("NODE_USE_ENV_PROXY", "1")
                        .env("GLOBAL_AGENT_HTTP_PROXY", &http_proxy)
                        .env("GLOBAL_AGENT_HTTPS_PROXY", &http_proxy)
                        .env("GLOBAL_AGENT_NO_PROXY", &global_agent_no_proxy);
                } else {
                    cmd.env_remove("NODE_USE_ENV_PROXY")
                        .env_remove("GLOBAL_AGENT_HTTP_PROXY")
                        .env_remove("GLOBAL_AGENT_HTTPS_PROXY")
                        .env_remove("GLOBAL_AGENT_NO_PROXY");
                }
                if inject_chromium {
                    cmd.arg(format!("--proxy-server={http_proxy}"));
                    cmd.arg(format!("--proxy-bypass-list={bypass_list}"));
                }
            }

            #[cfg_attr(not(windows), allow(unused_mut))]
            if let Ok(mut child) = cmd.spawn() {
                pid = child.id();
                started = true;
                #[cfg(windows)]
                if is_win_msix {
                    thread::sleep(Duration::from_millis(150));
                    if let Ok(Some(status)) = child.try_wait()
                        && !status.success()
                    {
                        started = false;
                        pid = 0;
                    }
                }
            }
        }
        #[cfg(windows)]
        if !started && is_win_msix {
            let mut exp = Command::new("explorer.exe");
            env_stats = user_env::hydrate_user_launch_env(&mut exp, should_strip_host_env_key);
            exp.arg(format!("shell:AppsFolder\\{bundle_id}"));
            if let Ok(child) = exp.spawn() {
                pid = child.id();
                started = true;
                launch_method = "msix_explorer";
            }
        }

        let display_name = if app_name.is_empty() { target_proc.as_str() } else { app_name };
        if !started {
            return json!({
                "ok": false,
                "errorCode": "PROXY_LAUNCH_FAILED",
                "message": format!("无法启动并注入代理环境：{display_name}")
            });
        }
        let mode_text = match mode {
            "direct" => "直连模式（跳过代理）".to_owned(),
            "dev_enhanced" => format!("开发调试增强注入 ({http_proxy})"),
            _ => format!("进程级开发代理 ({http_proxy})"),
        };
        let env_suffix = if env_stats.user_count > 0 {
            format!(" · 已继承 {} 项用户环境变量 · v{}", env_stats.user_count, SIDECAR_BUILD_TAG)
        } else {
            format!(" · v{}", SIDECAR_BUILD_TAG)
        };
        json!({
            "ok": true,
            "pid": pid,
            "name": display_name,
            "executablePath": exe_path,
            "httpProxy": http_proxy,
            "socksProxy": socks_proxy,
            "mode": mode,
            "sidecarVersion": SIDECAR_BUILD_TAG,
            "launchMethod": launch_method,
            "hydratedUserEnvCount": env_stats.user_count,
            "hydratedMachineEnvCount": env_stats.machine_count,
            "hydratedTotalEnvCount": env_stats.total_count,
            "envSource": env_stats.source,
            "message": format!("已通过 {mode_text} 启动「{display_name}」(PID {pid}{env_suffix})")
        })
    }

    fn launch_apps_batch(&self, apps: &[Value], proxy_config: &Value) -> Value {
        if apps.is_empty() {
            return json!({
                "ok": false,
                "errorCode": "EMPTY_SELECTION",
                "message": "请先勾选至少一个需要注入开发代理的本机应用"
            });
        }
        let mut results = Vec::new();
        let mut success = 0usize;
        let mut fail_count = 0usize;
        let mut names = Vec::new();
        for item in apps {
            let mut merged = proxy_config.as_object().cloned().unwrap_or_default();
            if let Some(m) = item.as_object() {
                for (k, v) in m {
                    merged.insert(k.clone(), v.clone());
                }
            }
            let res = self.launch_app_with_proxy(&Value::Object(merged));
            if res["ok"].as_bool() == Some(true) {
                success += 1;
                if let Some(n) = res["name"].as_str() {
                    names.push(n.to_owned());
                }
            } else {
                fail_count += 1;
            }
            results.push(res);
        }
        json!({
            "ok": success > 0,
            "successCount": success,
            "failCount": fail_count,
            "results": results,
            "message": if success > 0 {
                format!("已批量为 {success} 个本机应用注入开发代理并启动（{}）", names.join("、"))
            } else {
                "批量启动失败，请确认所选应用已安装在本机".to_owned()
            }
        })
    }

    fn export_launcher_script(&self, options: &Value) -> Value {
        let apps = options["apps"].as_array().cloned().unwrap_or_default();
        if apps.is_empty() {
            return json!({
                "ok": false,
                "errorCode": "EMPTY_SELECTION",
                "message": "请先勾选要生成代理启动脚本的本机应用"
            });
        }
        let host = options["proxyHost"].as_str().unwrap_or("127.0.0.1").trim();
        let port = options["proxyPort"].as_u64().filter(|&p| p > 0).unwrap_or(8888);
        let raw_no_proxy = options["noProxy"]
            .as_str()
            .unwrap_or("localhost,127.0.0.1,127.0.0.0/8,::1,[::1],0.0.0.0,.local,10.0.0.0/8,172.16.0.0/12,192.168.0.0/16,.apifox.com,.apifox.cn")
            .trim();
        let no_proxy = sanitize_no_proxy(raw_no_proxy);
        let global_agent_no_proxy = build_global_agent_no_proxy(&no_proxy);
        let bypass_list = build_chromium_bypass_list(&no_proxy);
        let proxy_kind = options["proxyKind"].as_str().unwrap_or("").trim();
        let separate_proxy_urls = options["separateProxyUrls"].as_bool().unwrap_or(false);
        let http_proxy_url = format!("http://{host}:{port}");
        let socks_proxy_url = format!("socks5://{host}:{port}");
        let export_all_proxy = should_inject_all_proxy(proxy_kind, separate_proxy_urls, &http_proxy_url, &socks_proxy_url);

        let home = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let out_dir = if let Some(custom) = options["outputDir"].as_str().filter(|s| !s.trim().is_empty()) {
            PathBuf::from(custom.trim())
        } else {
            let desktop = home.join("Desktop");
            if desktop.is_dir() { desktop } else { home }
        };
        let _ = fs::create_dir_all(&out_dir);

        #[cfg(windows)]
        let (script_path, script) = {
            let p = out_dir.join("MIPO-Dev-Proxy-Launcher.ps1");
            let mut s = format!(
                "# MIPO Dev Proxy Launcher\r\n\
                 $ErrorActionPreference = 'Continue'\r\n\
                 $ProxyHost = '{host}'\r\n\
                 $PreferredPort = {port}\r\n\
                 $HttpProxy = \"http://${{ProxyHost}}:${{PreferredPort}}\"\r\n\
                 $env:HTTP_PROXY = $HttpProxy; $env:HTTPS_PROXY = $HttpProxy\r\n\
                 $env:http_proxy = $HttpProxy; $env:https_proxy = $HttpProxy\r\n\
                 $env:NO_PROXY = '{no_proxy}'; $env:no_proxy = $env:NO_PROXY\r\n\
                 $env:GLOBAL_AGENT_NO_PROXY = '{global_agent_no_proxy}'\r\n"
            );
            if export_all_proxy {
                s.push_str("$SocksProxy = \"socks5://${ProxyHost}:${PreferredPort}\"\r\n$env:ALL_PROXY = $SocksProxy; $env:all_proxy = $SocksProxy\r\n");
            } else {
                s.push_str("Remove-Item Env:ALL_PROXY,Env:all_proxy -ErrorAction SilentlyContinue\r\n");
            }
            s.push_str("\r\n");
            for app in &apps {
                let exe = app["executablePath"].as_str().unwrap_or("");
                let name = app["name"].as_str().unwrap_or("");
                let chromium = app["injectChromiumFlag"].as_bool().unwrap_or(true);
                s.push_str(&format!("Write-Host \"[MIPO Dev Proxy] Launching {name} -> $HttpProxy\"\r\n"));
                if chromium {
                    s.push_str(&format!(
                        "if (Test-Path \"{exe}\") {{ Start-Process -FilePath \"{exe}\" -ArgumentList \"--proxy-server=$HttpProxy\",\"--proxy-bypass-list={bypass_list}\" }}\r\n"
                    ));
                } else {
                    s.push_str(&format!(
                        "if (Test-Path \"{exe}\") {{ Start-Process -FilePath \"{exe}\" }}\r\n"
                    ));
                }
            }
            (p, s)
        };

        #[cfg(not(windows))]
        let (script_path, script) = {
            let ext = if cfg!(target_os = "macos") { ".command" } else { ".sh" };
            let p = out_dir.join(format!("MIPO-Dev-Proxy-Launcher{ext}"));
            let mut s = format!(
                "#!/usr/bin/env bash\nset -u\n\
                 PROXY_HOST=\"{host}\"\n\
                 PREFERRED_PORT=\"{port}\"\n\
                 export HTTP_PROXY=\"http://${{PROXY_HOST}}:${{PREFERRED_PORT}}\"\n\
                 export HTTPS_PROXY=\"$HTTP_PROXY\"\n\
                 export http_proxy=\"$HTTP_PROXY\"\n\
                 export https_proxy=\"$HTTP_PROXY\"\n\
                 export NO_PROXY=\"{no_proxy}\"\n\
                 export no_proxy=\"$NO_PROXY\"\n\
                 export GLOBAL_AGENT_NO_PROXY=\"{global_agent_no_proxy}\"\n"
            );
            if export_all_proxy {
                s.push_str("export ALL_PROXY=\"socks5://${PROXY_HOST}:${PREFERRED_PORT}\"\nexport all_proxy=\"$ALL_PROXY\"\n");
            } else {
                s.push_str("unset ALL_PROXY all_proxy\n");
            }
            s.push('\n');
            for app in &apps {
                let exe = app["executablePath"].as_str().unwrap_or("");
                let name = app["name"].as_str().unwrap_or("");
                let chromium = app["injectChromiumFlag"].as_bool().unwrap_or(true);
                let fname = Path::new(exe).file_name().and_then(|x| x.to_str()).unwrap_or("app");
                s.push_str(&format!("if [[ -x \"{exe}\" ]]; then\n"));
                s.push_str(&format!("  printf '[OK] Launching {name} via %s\\n' \"$HTTP_PROXY\"\n"));
                if chromium {
                    s.push_str(&format!(
                        "  \"{exe}\" --proxy-server=\"$HTTP_PROXY\" --proxy-bypass-list=\"{bypass_list}\" >/tmp/mipo-devproxy-\"{fname}\".log 2>&1 &\n"
                    ));
                } else {
                    s.push_str(&format!(
                        "  \"{exe}\" >/tmp/mipo-devproxy-\"{fname}\".log 2>&1 &\n"
                    ));
                }
                s.push_str("fi\n\n");
            }
            (p, s)
        };

        if let Err(e) = fs::write(&script_path, script.as_bytes()) {
            return json!({
                "ok": false,
                "errorCode": "SCRIPT_WRITE_FAILED",
                "message": format!("无法写入代理启动脚本：{e}")
            });
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&script_path, fs::Permissions::from_mode(0o755));
        }
        json!({
            "ok": true,
            "path": script_path.to_string_lossy(),
            "appCount": apps.len(),
            "message": format!("已导出 {} 个应用的独立代理启动脚本：{}", apps.len(), script_path.to_string_lossy())
        })
    }
}

impl SidecarHandler for DevProxySidecar {
    fn handle(&self, ctx: &RpcContext, method: &str, params: Value) -> Result<Value, RpcErr> {
        match method {
            "getRuntimeInfo" => Ok(json!({
                "ok": true,
                "buildTag": SIDECAR_BUILD_TAG,
                "envHydration": true,
                "exePath": std::env::current_exe().ok().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
            })),
            "detectLocalProxyStatus" => {
                let host = params["customHost"]
                    .as_str()
                    .or_else(|| params["host"].as_str())
                    .unwrap_or("127.0.0.1");
                let port = params["customPort"]
                    .as_u64()
                    .or_else(|| params["port"].as_u64())
                    .unwrap_or(0) as u16;
                Ok(proxy_detect::detect_local_proxy_status(host, port))
            }
            "scanLocalSystemApps" => Ok(Value::Array(sys_apps::scan_local_system_apps())),
            "launchAppWithProxy" => Ok(self.launch_app_with_proxy(params.get("options").unwrap_or(&params))),
            "launchAppsBatchWithProxy" => {
                let apps = params["appsList"]
                    .as_array()
                    .or_else(|| params["apps"].as_array())
                    .cloned()
                    .unwrap_or_default();
                let cfg = params.get("proxyConfig").unwrap_or(&params);
                Ok(self.launch_apps_batch(&apps, cfg))
            }
            "exportProxyLauncherScript" => {
                Ok(self.export_launcher_script(params.get("options").unwrap_or(&params)))
            }
            "proxyBridge.status" => Ok(self.bridge.status()),
            "proxyBridge.saveProfile" => {
                Ok(self.bridge.save_profile(ctx, params.get("options").unwrap_or(&params)))
            }
            "proxyBridge.start" => Ok(self.bridge.start(ctx)),
            "proxyBridge.stop" => Ok(self.bridge.stop(ctx)),
            "proxyBridge.setAutoStart" => {
                Ok(self.bridge.set_auto_start(ctx, params["enabled"].as_bool().unwrap_or(false)))
            }
            "proxyBridge.openApplication" => Ok(self.bridge.open_application()),
            "app.invoke" => {
                let action = params["action"].as_str().unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
                match action {
                    "devproxy.get_status" => Ok(proxy_detect::detect_local_proxy_status(
                        args["host"].as_str().unwrap_or("127.0.0.1"),
                        args["port"].as_u64().unwrap_or(0) as u16,
                    )),
                    "devproxy.list_apps" => Ok(json!({
                        "ok": true,
                        "apps": sys_apps::scan_local_system_apps()
                    })),
                    "devproxy.launch_apps" => {
                        let apps = args["apps"].as_array().cloned().unwrap_or_default();
                        Ok(self.launch_apps_batch(&apps, &args))
                    }
                    _ => Err(RpcErr::new(
                        "ACTION_NOT_SUPPORTED",
                        format!("Unsupported devproxy action: {action}"),
                    )),
                }
            }
            _ => Err(RpcErr::new("UNKNOWN_METHOD", format!("Unknown method: {method}"))),
        }
    }

    fn on_shutdown(&self) {
        self.bridge.shutdown();
    }
}

fn main() {
    serve_stdio(DevProxySidecar::new());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_macos_app_bundle_from_bundle_or_nested_executable() {
        let tmp = std::env::temp_dir().join(format!("mipo-devproxy-bundle-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let bundle = tmp.join("Cursor.app");
        let macos = bundle.join("Contents/MacOS");
        fs::create_dir_all(&macos).unwrap();
        let exe = macos.join("Cursor");
        fs::write(&exe, b"").unwrap();

        let from_bundle = resolve_macos_app_bundle(bundle.to_str().unwrap(), "").unwrap();
        assert_eq!(from_bundle, bundle);

        let from_exe = resolve_macos_app_bundle("", exe.to_str().unwrap()).unwrap();
        assert_eq!(from_exe, bundle);

        assert!(resolve_macos_app_bundle("/nonexistent/Foo.app", "/nonexistent/Foo").is_none());
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn builds_macos_open_args_for_proxy_and_direct_modes() {
        let bundle = PathBuf::from("/Applications/Visual Studio Code.app");
        let enhanced = build_macos_open_args(&MacOpenSpec {
            bundle_dir: &bundle,
            restart_if_running: true,
            mode: "dev_enhanced",
            http_proxy: "http://127.0.0.1:8888",
            socks_proxy: "socks5://127.0.0.1:8888",
            no_proxy: "localhost,127.0.0.1,*.apifox.com",
            inject_chromium: true,
            inject_all_proxy: false,
            is_mcp_host: false,
        });
        assert!(!enhanced.contains(&"-n".to_owned()));
        assert_eq!(&enhanced[0..2], ["-a", "/Applications/Visual Studio Code.app"]);
        assert!(enhanced.contains(&"HTTP_PROXY=http://127.0.0.1:8888".to_owned()));
        assert!(enhanced.contains(&"NODE_USE_ENV_PROXY=1".to_owned()));
        assert!(enhanced.iter().any(|a| a.starts_with("GLOBAL_AGENT_NO_PROXY=") && a.contains("127.0.0.1") && a.contains("*.apifox.com")));
        assert!(!enhanced.iter().any(|a| a.starts_with("ALL_PROXY=")));
        assert!(enhanced.contains(&"ALL_PROXY".to_owned()));
        assert!(enhanced.contains(&"--proxy-server=http://127.0.0.1:8888".to_owned()));
        assert!(enhanced.iter().any(|a| a.starts_with("--proxy-bypass-list=") && a.contains("*.apifox.com") && a.contains("[::1]")));

        // AI MCP hosts (Codex / ChatGPT / Claude) must NOT receive NODE_USE_ENV_PROXY, GLOBAL_AGENT_*, or ALL_PROXY=socks5://
        let codex_bundle = PathBuf::from("/Applications/Codex.app");
        let codex_args = build_macos_open_args(&MacOpenSpec {
            bundle_dir: &codex_bundle,
            restart_if_running: true,
            mode: "dev_enhanced",
            http_proxy: "http://127.0.0.1:7897",
            socks_proxy: "socks5://127.0.0.1:7897",
            no_proxy: "",
            inject_chromium: true,
            inject_all_proxy: false,
            is_mcp_host: true,
        });
        assert!(codex_args.contains(&"HTTP_PROXY=http://127.0.0.1:7897".to_owned()));
        assert!(codex_args.iter().any(|a| a.starts_with("NO_PROXY=") && a.contains("127.0.0.1") && a.contains("[::1]") && a.contains(".local")));
        assert!(!codex_args.iter().any(|a| a.starts_with("NODE_USE_ENV_PROXY=")));
        assert!(!codex_args.iter().any(|a| a.starts_with("GLOBAL_AGENT_HTTP_PROXY=")));
        assert!(!codex_args.iter().any(|a| a.starts_with("ALL_PROXY=")));
        assert!(codex_args.contains(&"NODE_USE_ENV_PROXY".to_owned()));
        assert!(codex_args.contains(&"ALL_PROXY".to_owned()));

        let direct = build_macos_open_args(&MacOpenSpec {
            bundle_dir: &bundle,
            restart_if_running: false,
            mode: "direct",
            http_proxy: "http://127.0.0.1:8888",
            socks_proxy: "socks5://127.0.0.1:8888",
            no_proxy: "localhost,127.0.0.1",
            inject_chromium: true,
            inject_all_proxy: false,
            is_mcp_host: false,
        });
        assert_eq!(direct[0], "-n");
        assert!(direct.contains(&"HTTP_PROXY".to_owned()));
        assert!(direct.contains(&"NODE_USE_ENV_PROXY".to_owned()));
        assert!(direct.contains(&"GLOBAL_AGENT_NO_PROXY".to_owned()));
        assert!(!direct.iter().any(|a| a.contains("HTTP_PROXY=")));
        assert!(direct.contains(&"--no-proxy-server".to_owned()));
    }

    #[test]
    fn sanitizes_no_proxy_and_detects_codex_mcp_hosts() {
        let s = sanitize_no_proxy("*.local, *.apifox.com, 192.168.0.0/16");
        assert!(s.contains("127.0.0.1"));
        assert!(s.contains("localhost"));
        assert!(s.contains("127.0.0.0/8"));
        assert!(s.contains("[::1]"));
        assert!(s.contains(".local"));
        assert!(!s.contains("*.local"));
        assert!(s.contains(".apifox.com"));
        assert!(is_ai_mcp_host_app("Codex", "Codex.exe", "OpenAI.Codex", ""));
        assert!(is_ai_mcp_host_app("ChatGPT", "ChatGPT", "com.openai.chat", ""));
        assert!(!is_ai_mcp_host_app("Visual Studio Code", "Code", "com.microsoft.VSCode", ""));
        assert!(!should_inject_all_proxy("http", false, "http://127.0.0.1:8888", "socks5://127.0.0.1:8888"));
        assert!(!should_inject_all_proxy("mixed", false, "http://127.0.0.1:7897", "socks5://127.0.0.1:7897"));
        assert!(should_inject_all_proxy("mixed", true, "http://127.0.0.1:7897", "socks5://127.0.0.1:10808"));
        assert!(should_inject_all_proxy("socks", false, "http://127.0.0.1:1080", "socks5://127.0.0.1:1080"));
    }

    #[test]
    fn strips_mipo_and_qt_host_env_keys_only() {
        assert!(should_strip_host_env_key("MIPO_APP_ID"));
        assert!(should_strip_host_env_key("QT_PLUGIN_PATH"));
        assert!(should_strip_host_env_key("QML2_IMPORT_PATH"));
        assert!(!should_strip_host_env_key("PATH"));
        assert!(!should_strip_host_env_key("HTTP_PROXY"));
    }

    #[test]
    fn resolves_windows_msix_alias_and_normalizes_taskkill_name() {
        let alias = resolve_windows_msix_alias(
            r"C:\Program Files\WindowsApps\OpenAI.Codex_1.0.0_x64__2p2nqsd0c76g0\app\Codex.exe",
            r"C:\Users\devuser\AppData\Local",
        );
        assert_eq!(alias.as_deref(), Some(r"C:\Users\devuser\AppData\Local\Microsoft\WindowsApps\Codex.exe"));
        assert!(resolve_windows_msix_alias(r"C:\Users\devuser\AppData\Local\Programs\Codex\Codex.exe", r"C:\Users\devuser\AppData\Local").is_none());
        assert_eq!(normalize_windows_taskkill_name("Codex"), "Codex.exe");
        assert_eq!(normalize_windows_taskkill_name("Codex.exe"), "Codex.exe");

        let xml = r#"
            <Package>
              <Applications>
                <Application Id="App">
                  <Extensions>
                    <uap5:Extension Category="windows.appExecutionAlias">
                      <uap5:AppExecutionAlias>
                        <uap5:ExecutionAlias Alias="codex.exe" />
                        <uap5:ExecutionAlias Alias='CodexCLI.exe'/>
                      </uap5:AppExecutionAlias>
                    </uap5:Extension>
                  </Extensions>
                </Application>
              </Applications>
            </Package>
        "#;
        let aliases = extract_msix_manifest_aliases(xml);
        assert_eq!(aliases, vec!["codex.exe".to_owned(), "CodexCLI.exe".to_owned()]);
    }
}
