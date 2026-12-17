//! MIPO Dev Proxy Launcher (`mipo.devproxy`) MAPS v4 native sidecar.

mod proxy_bridge;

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

fn should_strip_host_env_key(key: &str) -> bool {
    let upper = key.trim().to_ascii_uppercase();
    upper.starts_with("MIPO_") || upper.starts_with("QT_") || upper.starts_with("QML")
}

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

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
struct MacOpenSpec<'a> {
    bundle_dir: &'a Path,
    restart_if_running: bool,
    mode: &'a str,
    http_proxy: &'a str,
    socks_proxy: &'a str,
    no_proxy: &'a str,
    inject_chromium: bool,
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
        ] {
            args.push("--env".to_owned());
            args.push(key.to_owned());
        }
        if spec.inject_chromium {
            args.push("--args".to_owned());
            args.push("--no-proxy-server".to_owned());
        }
    } else {
        let mut envs = vec![
            ("HTTP_PROXY", spec.http_proxy),
            ("HTTPS_PROXY", spec.http_proxy),
            ("http_proxy", spec.http_proxy),
            ("https_proxy", spec.http_proxy),
            ("ALL_PROXY", spec.socks_proxy),
            ("all_proxy", spec.socks_proxy),
            ("NO_PROXY", spec.no_proxy),
            ("no_proxy", spec.no_proxy),
        ];
        if spec.mode == "dev_enhanced" {
            envs.push(("NODE_USE_ENV_PROXY", "1"));
            envs.push(("GLOBAL_AGENT_HTTP_PROXY", spec.http_proxy));
            envs.push(("GLOBAL_AGENT_HTTPS_PROXY", spec.http_proxy));
        }
        for (k, v) in envs {
            args.push("--env".to_owned());
            args.push(format!("{k}={v}"));
        }
        if spec.inject_chromium {
            args.push("--args".to_owned());
            args.push(format!("--proxy-server={}", spec.http_proxy));
            args.push("--proxy-bypass-list=localhost;127.0.0.1;<local>".to_owned());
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
        let mut k = Command::new("taskkill.exe");
        k.args(["/IM", target_proc, "/T", "/F"]);
        hide_console_window(&mut k);
        let _ = k.status();
        for _ in 0..35 {
            thread::sleep(Duration::from_millis(100));
            if !is_windows_proc_running(target_proc) {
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
        let no_proxy = options["noProxy"]
            .as_str()
            .unwrap_or("localhost,127.0.0.1,::1,*.local")
            .trim();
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

        #[cfg(target_os = "macos")]
        if let Some(ref bundle_dir) = app_bundle {
            let open_args = build_macos_open_args(&MacOpenSpec {
                bundle_dir,
                restart_if_running,
                mode,
                http_proxy: &http_proxy,
                socks_proxy: &socks_proxy,
                no_proxy,
                inject_chromium,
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

        if !started && !exe_path.is_empty() && Path::new(&exe_path).exists() {
            #[cfg(windows)]
            let launch_exe = exe_path.replace('/', "\\");
            #[cfg(not(windows))]
            let launch_exe = exe_path.clone();

            let mut cmd = Command::new(&launch_exe);
            strip_mipo_host_env(&mut cmd);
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
                for k in ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "http_proxy", "https_proxy", "all_proxy"] {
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
                    .env("ALL_PROXY", &socks_proxy)
                    .env("all_proxy", &socks_proxy)
                    .env("NO_PROXY", no_proxy)
                    .env("no_proxy", no_proxy);
                if mode == "dev_enhanced" {
                    cmd.env("NODE_USE_ENV_PROXY", "1")
                        .env("GLOBAL_AGENT_HTTP_PROXY", &http_proxy)
                        .env("GLOBAL_AGENT_HTTPS_PROXY", &http_proxy);
                }
                if inject_chromium {
                    cmd.arg(format!("--proxy-server={http_proxy}"));
                    cmd.arg("--proxy-bypass-list=localhost;127.0.0.1;<local>");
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
            strip_mipo_host_env(&mut exp);
            exp.arg(format!("shell:AppsFolder\\{bundle_id}"));
            if let Ok(child) = exp.spawn() {
                pid = child.id();
                started = true;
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
        json!({
            "ok": true,
            "pid": pid,
            "name": display_name,
            "executablePath": exe_path,
            "httpProxy": http_proxy,
            "socksProxy": socks_proxy,
            "mode": mode,
            "message": format!("已通过 {mode_text} 启动「{display_name}」(PID {pid})")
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
        let no_proxy = options["noProxy"]
            .as_str()
            .unwrap_or("localhost,127.0.0.1,::1,*.local")
            .trim();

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
                 $SocksProxy = \"socks5://${{ProxyHost}}:${{PreferredPort}}\"\r\n\
                 $env:HTTP_PROXY = $HttpProxy; $env:HTTPS_PROXY = $HttpProxy\r\n\
                 $env:http_proxy = $HttpProxy; $env:https_proxy = $HttpProxy\r\n\
                 $env:ALL_PROXY = $SocksProxy; $env:all_proxy = $SocksProxy\r\n\
                 $env:NO_PROXY = '{no_proxy}'; $env:no_proxy = $env:NO_PROXY\r\n\
                 $env:NODE_USE_ENV_PROXY = '1'\r\n\r\n"
            );
            for app in &apps {
                let exe = app["executablePath"].as_str().unwrap_or("");
                let name = app["name"].as_str().unwrap_or("");
                s.push_str(&format!("Write-Host \"[MIPO Dev Proxy] Launching {name} -> $HttpProxy\"\r\n"));
                s.push_str(&format!(
                    "if (Test-Path \"{exe}\") {{ Start-Process -FilePath \"{exe}\" -ArgumentList \"--proxy-server=$HttpProxy\" }}\r\n"
                ));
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
                 export ALL_PROXY=\"socks5://${{PROXY_HOST}}:${{PREFERRED_PORT}}\"\n\
                 export all_proxy=\"$ALL_PROXY\"\n\
                 export NO_PROXY=\"{no_proxy}\"\n\
                 export no_proxy=\"$NO_PROXY\"\n\
                 export NODE_USE_ENV_PROXY=\"1\"\n\
                 export GLOBAL_AGENT_HTTP_PROXY=\"$HTTP_PROXY\"\n\n"
            );
            for app in &apps {
                let exe = app["executablePath"].as_str().unwrap_or("");
                let name = app["name"].as_str().unwrap_or("");
                let chromium = app["injectChromiumFlag"].as_bool().unwrap_or(true);
                let fname = Path::new(exe).file_name().and_then(|x| x.to_str()).unwrap_or("app");
                s.push_str(&format!("if [[ -x \"{exe}\" ]]; then\n"));
                s.push_str(&format!("  printf '[OK] Launching {name} via %s\\n' \"$HTTP_PROXY\"\n"));
                if chromium {
                    s.push_str(&format!(
                        "  \"{exe}\" --proxy-server=\"$HTTP_PROXY\" --proxy-bypass-list=\"localhost;127.0.0.1;<local>\" >/tmp/mipo-devproxy-\"{fname}\".log 2>&1 &\n"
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
            no_proxy: "localhost,127.0.0.1",
            inject_chromium: true,
        });
        assert!(!enhanced.contains(&"-n".to_owned()));
        assert_eq!(&enhanced[0..2], ["-a", "/Applications/Visual Studio Code.app"]);
        assert!(enhanced.contains(&"HTTP_PROXY=http://127.0.0.1:8888".to_owned()));
        assert!(enhanced.contains(&"NODE_USE_ENV_PROXY=1".to_owned()));
        assert!(enhanced.contains(&"--proxy-server=http://127.0.0.1:8888".to_owned()));

        let direct = build_macos_open_args(&MacOpenSpec {
            bundle_dir: &bundle,
            restart_if_running: false,
            mode: "direct",
            http_proxy: "http://127.0.0.1:8888",
            socks_proxy: "socks5://127.0.0.1:8888",
            no_proxy: "localhost,127.0.0.1",
            inject_chromium: true,
        });
        assert_eq!(direct[0], "-n");
        assert!(direct.contains(&"HTTP_PROXY".to_owned()));
        assert!(!direct.iter().any(|a| a.contains("HTTP_PROXY=")));
        assert!(direct.contains(&"--no-proxy-server".to_owned()));
    }

    #[test]
    fn strips_mipo_and_qt_host_env_keys_only() {
        assert!(should_strip_host_env_key("MIPO_APP_ID"));
        assert!(should_strip_host_env_key("QT_PLUGIN_PATH"));
        assert!(should_strip_host_env_key("QML2_IMPORT_PATH"));
        assert!(!should_strip_host_env_key("PATH"));
        assert!(!should_strip_host_env_key("HTTP_PROXY"));
    }
}
