//! macOS native iOS Simulator driver (`xcrun simctl` + optional Meta `idb`).
//! On Windows and Linux, reports `remote_mac_required: true` so the QML UI
//! transparently routes iOS Simulator operations through MIPO Remote to any
//! online macOS device on the user's account.

use crate::driver::{
    AppPackageInfo, BootOptions, CreateDeviceSpec, DeviceDriver, DeviceFileEntry, EnvStatus,
    FrameBytes, PlatformKind, PointerBatch, VirtualDevice, WheelInput, host_arch_name,
    host_os_name, norm_to_px, run_hidden_output, wheel_to_swipe_segment,
};
use mipo_sidecar_rpc::{RpcErr, find_binary};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

pub struct IosDriver {
    size_cache: Mutex<HashMap<String, (u32, u32)>>,
}

impl IosDriver {
    pub fn new() -> Self {
        Self {
            size_cache: Mutex::new(HashMap::new()),
        }
    }

    fn find_xcrun() -> Option<PathBuf> {
        #[cfg(target_os = "macos")]
        {
            let p = PathBuf::from("/usr/bin/xcrun");
            if p.is_file() {
                return Some(p);
            }
            find_binary("xcrun", &["/usr/bin"])
        }
        #[cfg(not(target_os = "macos"))]
        {
            None
        }
    }

    fn find_idb() -> Option<PathBuf> {
        #[cfg(target_os = "macos")]
        {
            find_binary("idb", &["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"])
        }
        #[cfg(not(target_os = "macos"))]
        {
            None
        }
    }

    pub fn open_simulator_app(&self, udid: &str) -> Result<(), RpcErr> {
        #[cfg(target_os = "macos")]
        {
            let _ = run_hidden_output(
                "/usr/bin/open",
                &["-a", "Simulator", "--args", "-CurrentDeviceUDID", udid.trim()],
                &[],
                None,
            )?;
            Ok(())
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = udid;
            Err(RpcErr::new(
                "REMOTE_MAC_REQUIRED",
                "当前系统为非 macOS，请通过界面中的「连接我的远程 Mac」使用 iOS 模拟器。",
            ))
        }
    }

    fn require_xcrun(&self) -> Result<PathBuf, RpcErr> {
        Self::find_xcrun().ok_or_else(|| {
            if cfg!(target_os = "macos") {
                RpcErr::new(
                    "XCODE_MISSING",
                    "未检测到本机 iOS 模拟器工具链 (xcrun simctl)，请先安装系统开发者工具后重试。",
                )
            } else {
                RpcErr::new(
                    "REMOTE_MAC_REQUIRED",
                    "iOS 模拟器仅支持运行在 macOS 主机上；请通过 MIPO 远程连接同账号 Mac 控制。",
                )
            }
        })
    }

    fn display_size(&self, id: &str) -> (u32, u32) {
        self.size_cache
            .lock()
            .ok()
            .and_then(|c| c.get(id).copied())
            .unwrap_or((393, 852))
    }
}

pub fn parse_simctl_devices_json(raw: &str) -> Vec<VirtualDevice> {
    let Ok(root) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    let Some(devices_obj) = root.get("devices").and_then(Value::as_object) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (runtime_key, list_val) in devices_obj {
        // e.g. "com.apple.CoreSimulator.SimRuntime.iOS-18-2" -> "iOS 18.2"
        let os_label = runtime_key
            .rsplit('.')
            .next()
            .unwrap_or(runtime_key)
            .replace("iOS-", "iOS ")
            .replace('-', ".");
        if !runtime_key.contains("iOS") {
            continue;
        }
        let Some(arr) = list_val.as_array() else {
            continue;
        };
        for item in arr {
            if !item["isAvailable"].as_bool().unwrap_or(true) {
                continue;
            }
            let udid = item["udid"].as_str().unwrap_or("").trim().to_owned();
            if udid.is_empty() {
                continue;
            }
            let name = item["name"].as_str().unwrap_or("iPhone").to_owned();
            let raw_state = item["state"].as_str().unwrap_or("Shutdown");
            let state = match raw_state {
                "Booted" => "running",
                "Booting" | "Creating" => "booting",
                _ => "stopped",
            };
            let (w, h) = if name.contains("iPad") {
                (820, 1180)
            } else if name.contains("Pro Max") || name.contains("Plus") {
                (430, 932)
            } else {
                (393, 852)
            };
            out.push(VirtualDevice {
                id: udid.clone(),
                name,
                platform: "ios".to_owned(),
                kind: "simulator".to_owned(),
                state: state.to_owned(),
                os_version: os_label.clone(),
                abi: host_arch_name().to_owned(),
                width: w,
                height: h,
                dpi: 460,
                ram_mb: 0,
                serial: udid,
                grpc_port: 0,
                console_port: 0,
                render_mode: "embedded".to_owned(),
                acceleration: "macOS 原生模拟器引擎".to_owned(),
                supports_multi_touch: false,
            });
        }
    }
    out.sort_by(|a, b| {
        let ra = if a.state == "running" { 0 } else { 1 };
        let rb = if b.state == "running" { 0 } else { 1 };
        ra.cmp(&rb).then_with(|| a.name.cmp(&b.name))
    });
    out
}

pub fn parse_simctl_runtimes_json(raw: &str) -> Vec<String> {
    let Ok(root) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(arr) = root.get("runtimes").and_then(Value::as_array) {
        for r in arr {
            if r["isAvailable"].as_bool().unwrap_or(false)
                && let Some(id) = r["identifier"].as_str()
                && id.contains("iOS")
            {
                let name = r["name"].as_str().unwrap_or(id);
                out.push(format!("{name}|{id}"));
            }
        }
    }
    out
}

impl DeviceDriver for IosDriver {
    fn platform(&self) -> PlatformKind {
        PlatformKind::Ios
    }

    fn probe_environment(&self) -> EnvStatus {
        let is_mac = cfg!(target_os = "macos");
        if !is_mac {
            return EnvStatus {
                platform: "ios".to_owned(),
                host_os: host_os_name().to_owned(),
                host_arch: host_arch_name().to_owned(),
                recommended_abi: host_arch_name().to_owned(),
                virtualization: "macOS 原生 iOS 模拟器 (仅限 macOS)".to_owned(),
                virtualization_ok: false,
                ready: false,
                sdk_root: String::new(),
                tool_path: String::new(),
                engine_path: String::new(),
                extra_tool_path: String::new(),
                installed_images: Vec::new(),
                missing_components: vec!["需要连接一台同账号的在线 macOS 主机".to_owned()],
                hints: vec![
                    "受系统环境限制，iOS 模拟器只能运行在 macOS 上；在左侧选择您已登录同一 MIPO 账号的 Mac 即可远程操控其 iOS 模拟器。".to_owned(),
                ],
                remote_mac_required: true,
            };
        }

        let xcrun = Self::find_xcrun();
        let idb = Self::find_idb();
        let mut runtimes = Vec::new();
        let mut simctl_ok = false;
        if let Some(ref xc) = xcrun
            && let Ok(out) = run_hidden_output(&xc.to_string_lossy(), &["simctl", "list", "runtimes", "-j"], &[], None)
            && out.status.success()
        {
            simctl_ok = true;
            runtimes = parse_simctl_runtimes_json(&String::from_utf8_lossy(&out.stdout));
        }

        let mut missing = Vec::new();
        let mut hints = Vec::new();
        if !simctl_ok {
            missing.push("iOS 模拟器运行工具链 (xcrun simctl)".to_owned());
            hints.push("请先在 macOS 上安装系统开发者命令行工具并配置模拟器组件。".to_owned());
        } else if runtimes.is_empty() {
            missing.push("iOS Runtime 镜像".to_owned());
            hints.push("请在 macOS 开发者组件设置中下载一个 iOS 模拟器 Runtime。".to_owned());
        }
        if idb.is_none() {
            hints.push("可选：安装 idb 触控桥接工具即可启用画布内直接点击/滑动与 AI 控件树读取；未安装时可一键弹出原生模拟器窗口。".to_owned());
        }

        EnvStatus {
            platform: "ios".to_owned(),
            host_os: "macos".to_owned(),
            host_arch: host_arch_name().to_owned(),
            recommended_abi: host_arch_name().to_owned(),
            virtualization: "macOS 原生模拟器进程（零虚拟化损耗）".to_owned(),
            virtualization_ok: true,
            ready: simctl_ok && !runtimes.is_empty(),
            sdk_root: "/Applications/Xcode.app".to_owned(),
            tool_path: xcrun.map(|p| p.to_string_lossy().to_string()).unwrap_or_default(),
            engine_path: if simctl_ok { "xcrun simctl".to_owned() } else { String::new() },
            extra_tool_path: idb.map(|p| p.to_string_lossy().to_string()).unwrap_or_default(),
            installed_images: runtimes,
            missing_components: missing,
            hints,
            remote_mac_required: false,
        }
    }

    fn list_devices(&self) -> Result<Vec<VirtualDevice>, RpcErr> {
        let Ok(xc) = self.require_xcrun() else {
            return Ok(Vec::new());
        };
        let out = run_hidden_output(&xc.to_string_lossy(), &["simctl", "list", "devices", "-j"], &[], None)?;
        if !out.status.success() {
            return Ok(Vec::new());
        }
        Ok(parse_simctl_devices_json(&String::from_utf8_lossy(&out.stdout)))
    }

    fn create_device(&self, spec: &CreateDeviceSpec) -> Result<VirtualDevice, RpcErr> {
        let xc = self.require_xcrun()?;
        let dev_type = if spec.device_type.trim().is_empty() {
            "com.apple.CoreSimulator.SimDeviceType.iPhone-16-Pro"
        } else {
            spec.device_type.trim()
        };
        let mut args = vec!["simctl", "create", spec.name.trim(), dev_type];
        if !spec.runtime_id.trim().is_empty() {
            args.push(spec.runtime_id.trim());
        }
        let out = run_hidden_output(&xc.to_string_lossy(), &args, &[], None)?;
        if !out.status.success() {
            return Err(RpcErr::new(
                "SIMCTL_CREATE_FAILED",
                String::from_utf8_lossy(&out.stderr).trim().to_owned(),
            ));
        }
        let udid = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        Ok(VirtualDevice {
            id: udid.clone(),
            name: spec.name.trim().to_owned(),
            platform: "ios".to_owned(),
            kind: "simulator".to_owned(),
            state: "stopped".to_owned(),
            os_version: "iOS".to_owned(),
            abi: host_arch_name().to_owned(),
            width: 393,
            height: 852,
            dpi: 460,
            ram_mb: 0,
            serial: udid,
            grpc_port: 0,
            console_port: 0,
            render_mode: "embedded".to_owned(),
            acceleration: "Apple CoreSimulator".to_owned(),
            supports_multi_touch: false,
        })
    }

    fn delete_device(&self, id: &str) -> Result<(), RpcErr> {
        let xc = self.require_xcrun()?;
        let _ = run_hidden_output(&xc.to_string_lossy(), &["simctl", "shutdown", id], &[], None);
        let out = run_hidden_output(&xc.to_string_lossy(), &["simctl", "delete", id], &[], None)?;
        if !out.status.success() {
            return Err(RpcErr::new(
                "SIMCTL_DELETE_FAILED",
                String::from_utf8_lossy(&out.stderr).trim().to_owned(),
            ));
        }
        Ok(())
    }

    fn clone_device(&self, id: &str, new_name: &str) -> Result<VirtualDevice, RpcErr> {
        let xc = self.require_xcrun()?;
        let out = run_hidden_output(&xc.to_string_lossy(), &["simctl", "clone", id, new_name.trim()], &[], None)?;
        if !out.status.success() {
            return Err(RpcErr::new(
                "SIMCTL_CLONE_FAILED",
                String::from_utf8_lossy(&out.stderr).trim().to_owned(),
            ));
        }
        let udid = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        Ok(VirtualDevice {
            id: udid.clone(),
            name: new_name.trim().to_owned(),
            platform: "ios".to_owned(),
            kind: "simulator".to_owned(),
            state: "stopped".to_owned(),
            os_version: "iOS".to_owned(),
            abi: host_arch_name().to_owned(),
            width: 393,
            height: 852,
            dpi: 460,
            ram_mb: 0,
            serial: udid,
            grpc_port: 0,
            console_port: 0,
            render_mode: "embedded".to_owned(),
            acceleration: "Apple CoreSimulator".to_owned(),
            supports_multi_touch: false,
        })
    }

    fn start_device(&self, id: &str, opts: &BootOptions) -> Result<VirtualDevice, RpcErr> {
        let xc = self.require_xcrun()?;
        let _ = run_hidden_output(&xc.to_string_lossy(), &["simctl", "boot", id], &[], None);
        if opts.native_window {
            let _ = self.open_simulator_app(id);
        }
        let dev = self
            .list_devices()?
            .into_iter()
            .find(|d| d.id == id)
            .unwrap_or_else(|| VirtualDevice {
                id: id.to_owned(),
                name: id.to_owned(),
                platform: "ios".to_owned(),
                kind: "simulator".to_owned(),
                state: "running".to_owned(),
                os_version: "iOS".to_owned(),
                abi: host_arch_name().to_owned(),
                width: 393,
                height: 852,
                dpi: 460,
                ram_mb: 0,
                serial: id.to_owned(),
                grpc_port: 0,
                console_port: 0,
                render_mode: if opts.native_window { "native_window" } else { "embedded" }.to_owned(),
                acceleration: "macOS 原生模拟器引擎".to_owned(),
                supports_multi_touch: false,
            });
        Ok(dev)
    }

    fn stop_device(&self, id: &str) -> Result<(), RpcErr> {
        let xc = self.require_xcrun()?;
        let _ = run_hidden_output(&xc.to_string_lossy(), &["simctl", "shutdown", id], &[], None)?;
        Ok(())
    }

    fn reboot_device(&self, id: &str) -> Result<(), RpcErr> {
        self.stop_device(id)?;
        let _ = self.start_device(id, &BootOptions::default())?;
        Ok(())
    }

    fn capture_frame(&self, id: &str) -> Result<FrameBytes, RpcErr> {
        let xc = self.require_xcrun()?;
        // Direct stdout JPEG stream — zero temp file I/O!
        let out = run_hidden_output(
            &xc.to_string_lossy(),
            &["simctl", "io", id, "screenshot", "--type=jpeg", "-"],
            &[],
            None,
        )?;
        if !out.status.success() || out.stdout.len() < 16 {
            return Err(RpcErr::new(
                "SIMCTL_SCREENSHOT_FAILED",
                format!("iOS 截屏失败: {}", String::from_utf8_lossy(&out.stderr).trim()),
            ));
        }
        let (w, h) = crate::harmony::hdc::parse_jpeg_dimensions(&out.stdout).unwrap_or((1179, 2556));
        // Convert logical points for idb (typical 3x retina on iPhone, 2x on iPad)
        let scale = if w >= 1600 { 2 } else { 3 };
        if let Ok(mut cache) = self.size_cache.lock() {
            cache.insert(id.to_owned(), ((w / scale).max(320), (h / scale).max(480)));
        }
        Ok(FrameBytes {
            mime: "image/jpeg",
            data: out.stdout,
            width: w,
            height: h,
        })
    }

    fn send_pointer(&self, id: &str, batch: &PointerBatch) -> Result<(), RpcErr> {
        let Some(idb) = Self::find_idb() else {
            return Err(RpcErr::new(
                "IDB_MISSING",
                "未安装 idb 触控桥接工具，画布内触控需要 idb 支持；您可点击右侧栏「弹出原生窗口」直接操作模拟器。",
            ));
        };
        let (pw, ph) = self.display_size(id);
        let Some(p0) = batch.pointers.first() else {
            return Ok(());
        };
        let (x1, y1) = norm_to_px(p0.nx, p0.ny, pw, ph);
        let x1s = x1.to_string();
        let y1s = y1.to_string();
        match batch.action.as_str() {
            "tap" | "double_tap" => {
                let _ = run_hidden_output(&idb.to_string_lossy(), &["ui", "tap", "--udid", id, &x1s, &y1s], &[], None)?;
                Ok(())
            }
            "long_press" => {
                let dur = format!("{:.2}", (batch.duration_ms.unwrap_or(600) as f64) / 1000.0);
                let _ = run_hidden_output(
                    &idb.to_string_lossy(),
                    &["ui", "tap", "--udid", id, "--duration", &dur, &x1s, &y1s],
                    &[],
                    None,
                )?;
                Ok(())
            }
            "swipe" => {
                let (x2, y2) = norm_to_px(
                    batch.end_nx.unwrap_or(p0.nx),
                    batch.end_ny.unwrap_or(p0.ny),
                    pw,
                    ph,
                );
                let x2s = x2.to_string();
                let y2s = y2.to_string();
                let dur = format!("{:.2}", (batch.duration_ms.unwrap_or(200) as f64) / 1000.0);
                let _ = run_hidden_output(
                    &idb.to_string_lossy(),
                    &["ui", "swipe", "--udid", id, "--duration", &dur, &x1s, &y1s, &x2s, &y2s],
                    &[],
                    None,
                )?;
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn send_wheel(&self, id: &str, input: &WheelInput) -> Result<(), RpcErr> {
        let (sx, sy, ex, ey, dur) = wheel_to_swipe_segment(input);
        self.send_pointer(
            id,
            &PointerBatch {
                action: "swipe".to_owned(),
                pointers: vec![crate::driver::TouchPointer {
                    id: 0,
                    nx: sx,
                    ny: sy,
                    pressure: 1,
                }],
                end_nx: Some(ex),
                end_ny: Some(ey),
                duration_ms: Some(dur),
            },
        )
    }

    fn send_key(&self, id: &str, key: &str) -> Result<(), RpcErr> {
        let Some(idb) = Self::find_idb() else {
            return Err(RpcErr::new("IDB_MISSING", "按键注入需要安装 Meta idb 或使用原生 Simulator 窗口。"));
        };
        let btn = match key.trim().to_ascii_lowercase().as_str() {
            "home" => "HOME",
            "power" | "lock" => "LOCK",
            "siri" => "SIRI",
            _ => "HOME",
        };
        let _ = run_hidden_output(&idb.to_string_lossy(), &["ui", "button", "--udid", id, btn], &[], None)?;
        Ok(())
    }

    fn input_text(&self, id: &str, text: &str) -> Result<(), RpcErr> {
        let xc = self.require_xcrun()?;
        // First copy to iOS simulator pasteboard (supports Chinese UTF-8!)
        let mut cmd = crate::driver::hidden_command(&xc.to_string_lossy());
        cmd.args(["simctl", "pbcopy", id])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        if let Ok(mut ch) = cmd.spawn() {
            if let Some(mut stdin) = ch.stdin.take() {
                use std::io::Write;
                let _ = stdin.write_all(text.as_bytes());
            }
            let _ = ch.wait();
        }
        if text.is_ascii()
            && let Some(idb) = Self::find_idb()
        {
            let _ = run_hidden_output(&idb.to_string_lossy(), &["ui", "text", "--udid", id, text], &[], None);
        }
        Ok(())
    }

    fn install_package(&self, id: &str, pkg_path: &str) -> Result<Value, RpcErr> {
        let xc = self.require_xcrun()?;
        let out = run_hidden_output(&xc.to_string_lossy(), &["simctl", "install", id, pkg_path], &[], None)?;
        if !out.status.success() {
            return Err(RpcErr::new(
                "SIMCTL_INSTALL_FAILED",
                String::from_utf8_lossy(&out.stderr).trim().to_owned(),
            ));
        }
        Ok(json!({ "ok": true }))
    }

    fn list_packages(&self, id: &str) -> Result<Vec<AppPackageInfo>, RpcErr> {
        let xc = self.require_xcrun()?;
        let out = run_hidden_output(&xc.to_string_lossy(), &["simctl", "listapps", id], &[], None)?;
        let raw = String::from_utf8_lossy(&out.stdout);
        let mut list = Vec::new();
        for line in raw.lines() {
            let t = line.trim();
            if t.starts_with("CFBundleIdentifier = ") {
                let bid = t
                    .trim_start_matches("CFBundleIdentifier = ")
                    .trim_end_matches(';')
                    .trim_matches('"')
                    .to_owned();
                if !bid.is_empty() {
                    let is_sys = bid.starts_with("com.apple.");
                    list.push(AppPackageInfo {
                        label: bid.rsplit('.').next().unwrap_or(&bid).to_owned(),
                        package_id: bid,
                        system: is_sys,
                    });
                }
            }
        }
        list.sort_by(|a, b| a.system.cmp(&b.system).then_with(|| a.package_id.cmp(&b.package_id)));
        Ok(list)
    }

    fn launch_package(&self, id: &str, package_id: &str) -> Result<(), RpcErr> {
        let xc = self.require_xcrun()?;
        let out = run_hidden_output(&xc.to_string_lossy(), &["simctl", "launch", id, package_id.trim()], &[], None)?;
        if !out.status.success() {
            return Err(RpcErr::new(
                "SIMCTL_LAUNCH_FAILED",
                String::from_utf8_lossy(&out.stderr).trim().to_owned(),
            ));
        }
        Ok(())
    }

    fn uninstall_package(&self, id: &str, package_id: &str) -> Result<(), RpcErr> {
        let xc = self.require_xcrun()?;
        let out = run_hidden_output(&xc.to_string_lossy(), &["simctl", "uninstall", id, package_id.trim()], &[], None)?;
        if !out.status.success() {
            return Err(RpcErr::new(
                "SIMCTL_UNINSTALL_FAILED",
                String::from_utf8_lossy(&out.stderr).trim().to_owned(),
            ));
        }
        Ok(())
    }

    fn dump_ui_tree(&self, id: &str) -> Result<Value, RpcErr> {
        let Some(idb) = Self::find_idb() else {
            return Err(RpcErr::new(
                "IDB_MISSING",
                "读取 iOS Accessibility 控件树需要安装 Meta idb。",
            ));
        };
        let out = run_hidden_output(&idb.to_string_lossy(), &["ui", "describe-all", "--udid", id, "--json"], &[], None)?;
        let raw = String::from_utf8_lossy(&out.stdout);
        let parsed: Value = serde_json::from_str(&raw).unwrap_or_else(|_| json!({ "raw": raw }));
        Ok(json!({ "ok": true, "format": "ios_idb_accessibility", "tree": parsed }))
    }

    fn read_logs(&self, id: &str, filter: &str, max_lines: usize) -> Result<Vec<String>, RpcErr> {
        let xc = self.require_xcrun()?;
        let out = run_hidden_output(
            &xc.to_string_lossy(),
            &["simctl", "spawn", id, "log", "show", "--last", "30s", "--style", "compact"],
            &[],
            None,
        )?;
        let kw = filter.trim().to_ascii_lowercase();
        let mut lines: Vec<String> = String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter(|l| kw.is_empty() || l.to_ascii_lowercase().contains(&kw))
            .map(str::to_owned)
            .collect();
        let limit = max_lines.clamp(20, 1000);
        if lines.len() > limit {
            lines = lines.split_off(lines.len() - limit);
        }
        Ok(lines)
    }

    fn list_files(&self, id: &str, _remote_dir: &str) -> Result<Vec<DeviceFileEntry>, RpcErr> {
        let xc = self.require_xcrun()?;
        let out = run_hidden_output(&xc.to_string_lossy(), &["simctl", "get_app_container", id, "com.apple.mobilesafari", "data"], &[], None)?;
        let root = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        if root.is_empty() {
            return Ok(Vec::new());
        }
        let mut entries = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&root) {
            for e in rd.flatten() {
                let p = e.path();
                let meta = e.metadata().ok();
                entries.push(DeviceFileEntry {
                    name: e.file_name().to_string_lossy().to_string(),
                    path: p.to_string_lossy().to_string(),
                    is_dir: meta.as_ref().map(|m| m.is_dir()).unwrap_or(false),
                    size: meta.as_ref().map(|m| m.len()).unwrap_or(0),
                });
            }
        }
        Ok(entries)
    }

    fn push_file(&self, id: &str, local_path: &str, _remote_dir: &str) -> Result<String, RpcErr> {
        let xc = self.require_xcrun()?;
        // Adds image/video into iOS Photos gallery seamlessly
        let out = run_hidden_output(&xc.to_string_lossy(), &["simctl", "addmedia", id, local_path], &[], None)?;
        if !out.status.success() {
            return Err(RpcErr::new(
                "SIMCTL_ADDMEDIA_FAILED",
                String::from_utf8_lossy(&out.stderr).trim().to_owned(),
            ));
        }
        Ok("已导入 iOS 模拟器相册/媒体库".to_owned())
    }

    fn pull_file(&self, _id: &str, remote_path: &str, local_dir: &str) -> Result<String, RpcErr> {
        let src = PathBuf::from(remote_path);
        if !src.is_file() {
            return Err(RpcErr::new("FILE_NOT_FOUND", format!("文件不存在: {remote_path}")));
        }
        std::fs::create_dir_all(local_dir).map_err(|e| RpcErr::new("FS_ERROR", e.to_string()))?;
        let dst = PathBuf::from(local_dir).join(src.file_name().unwrap_or_default());
        std::fs::copy(&src, &dst).map_err(|e| RpcErr::new("FS_ERROR", e.to_string()))?;
        Ok(dst.to_string_lossy().to_string())
    }

    fn set_gps(&self, id: &str, lat: f64, lon: f64) -> Result<(), RpcErr> {
        let xc = self.require_xcrun()?;
        let coord = format!("{lat:.6},{lon:.6}");
        let out = run_hidden_output(&xc.to_string_lossy(), &["simctl", "location", id, "set", &coord], &[], None)?;
        if !out.status.success() {
            return Err(RpcErr::new(
                "SIMCTL_GPS_FAILED",
                String::from_utf8_lossy(&out.stderr).trim().to_owned(),
            ));
        }
        Ok(())
    }

    fn shake(&self, id: &str) -> Result<(), RpcErr> {
        let xc = self.require_xcrun()?;
        let _ = run_hidden_output(
            &xc.to_string_lossy(),
            &["simctl", "spawn", id, "notifyutil", "-p", "com.apple.UIKit.SimulatorShake"],
            &[],
            None,
        );
        Ok(())
    }

    fn rotate(&self, _id: &str, _landscape: bool) -> Result<(), RpcErr> {
        Ok(())
    }

    fn shell(&self, id: &str, command: &str) -> Result<Value, RpcErr> {
        let xc = self.require_xcrun()?;
        let out = run_hidden_output(&xc.to_string_lossy(), &["simctl", "spawn", id, "/bin/sh", "-c", command], &[], None)?;
        Ok(json!({
            "ok": out.status.success(),
            "stdout": String::from_utf8_lossy(&out.stdout),
            "stderr": String::from_utf8_lossy(&out.stderr),
        }))
    }

    fn shutdown_all(&self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_simctl_devices_and_runtimes() {
        let sample = r#"{
            "devices": {
                "com.apple.CoreSimulator.SimRuntime.iOS-18-2": [
                    { "udid": "1111-2222", "name": "iPhone 16 Pro", "state": "Booted", "isAvailable": true },
                    { "udid": "3333-4444", "name": "iPad Air", "state": "Shutdown", "isAvailable": true },
                    { "udid": "9999-0000", "name": "Unavailable", "state": "Shutdown", "isAvailable": false }
                ],
                "com.apple.CoreSimulator.SimRuntime.watchOS-11-0": [
                    { "udid": "5555-6666", "name": "Apple Watch", "state": "Shutdown", "isAvailable": true }
                ]
            }
        }"#;
        let devs = parse_simctl_devices_json(sample);
        assert_eq!(devs.len(), 2);
        assert_eq!(devs[0].name, "iPhone 16 Pro");
        assert_eq!(devs[0].state, "running");
        assert_eq!(devs[0].os_version, "iOS 18.2");
        assert_eq!(devs[1].width, 820);
    }
}
