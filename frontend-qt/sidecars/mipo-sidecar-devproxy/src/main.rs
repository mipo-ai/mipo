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

        let is_win_msix = cfg!(windows) && bundle_id.contains('!');
        if (exe_path.is_empty() || !Path::new(&exe_path).exists()) && !is_win_msix {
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

        if restart_if_running
            && !target_proc.is_empty()
            && !target_proc.to_ascii_lowercase().starts_with("mipo-ai")
            && !target_proc.to_ascii_lowercase().contains("mipo-memory")
        {
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            {
                let _ = Command::new("/usr/bin/pkill").args(["-x", &target_proc]).status();
            }
            #[cfg(windows)]
            {
                let mut k = Command::new("taskkill.exe");
                k.args(["/IM", &target_proc, "/F"]);
                hide_console_window(&mut k);
                let _ = k.status();
            }
            thread::sleep(Duration::from_millis(350));
        }

        let mut cmd = Command::new(&exe_path);
        if let Some(parent) = Path::new(&exe_path).parent() {
            cmd.current_dir(parent);
        }
        cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());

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

        let mut pid: u32 = 0;
        let mut started = false;
        if !exe_path.is_empty() && Path::new(&exe_path).exists() {
            if let Ok(child) = cmd.spawn() {
                pid = child.id();
                started = true;
            }
        }
        #[cfg(windows)]
        if !started && is_win_msix {
            let mut exp = Command::new("explorer.exe");
            exp.arg(format!("shell:AppsFolder\\{bundle_id}"));
            hide_console_window(&mut exp);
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
