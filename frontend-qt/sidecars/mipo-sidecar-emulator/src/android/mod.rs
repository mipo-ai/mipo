//! Android device driver supporting:
//! - Managed standalone AOSP Emulator (gRPC multi-touch + high-FPS screenshot + Console TCP)
//! - External physical USB phones, Wi-Fi ADB devices, and Docker `redroid` containers

pub mod adb;
pub mod avd;
pub mod env;
pub mod grpc_client;

use crate::driver::{
    AppPackageInfo, BootOptions, CreateDeviceSpec, DeviceDriver, DeviceFileEntry, EnvStatus,
    FrameBytes, PlatformKind, PointerBatch, VirtualDevice, WheelInput, norm_to_px,
    pinch_endpoints, wheel_to_swipe_segment,
};
use env::AndroidSdkConfig;
use grpc_client::{EmulatorGrpcClient, GrpcTouchPoint};
use mipo_sidecar_rpc::{RpcContext, RpcErr};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Child;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

struct RunningInstance {
    console_port: u16,
    grpc_port: u16,
    render_mode: String,
    width: u32,
    height: u32,
    child: Option<Child>,
    grpc: Arc<EmulatorGrpcClient>,
}

pub struct AndroidDriver {
    data_dir: PathBuf,
    config: Mutex<AndroidSdkConfig>,
    running: Mutex<HashMap<String, RunningInstance>>,
    size_cache: Mutex<HashMap<String, (u32, u32)>>,
}

impl AndroidDriver {
    pub fn new(data_dir: PathBuf, config: AndroidSdkConfig) -> Self {
        Self {
            data_dir,
            config: Mutex::new(config),
            running: Mutex::new(HashMap::new()),
            size_cache: Mutex::new(HashMap::new()),
        }
    }

    pub fn update_config(&self, cfg: AndroidSdkConfig) {
        if let Ok(mut g) = self.config.lock() {
            *g = cfg;
        }
    }

    pub fn config_snapshot(&self) -> AndroidSdkConfig {
        self.config.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn install_sdk(&self, ctx: &RpcContext, api_level: u32, variant: &str) -> Result<Value, RpcErr> {
        let cfg = self.config_snapshot();
        env::install_standalone_android_sdk(ctx, &cfg, &self.data_dir, api_level, variant)
    }

    pub fn connect_adb(&self, endpoint: &str) -> Result<Value, RpcErr> {
        let adb_bin = self.require_adb()?;
        let msg = adb::adb_connect(&adb_bin, endpoint)?;
        Ok(json!({ "ok": true, "message": msg, "endpoint": endpoint.trim() }))
    }

    pub fn disconnect_adb(&self, endpoint: &str) -> Result<(), RpcErr> {
        let adb_bin = self.require_adb()?;
        adb::adb_disconnect(&adb_bin, endpoint)
    }

    pub fn save_snapshot(&self, id: &str, name: &str) -> Result<String, RpcErr> {
        let port = self.console_port_for(id)?;
        avd::send_console_command(port, &format!("avd snapshot save {}", name.trim()))
    }

    pub fn load_snapshot(&self, id: &str, name: &str) -> Result<String, RpcErr> {
        let port = self.console_port_for(id)?;
        avd::send_console_command(port, &format!("avd snapshot load {}", name.trim()))
    }

    pub fn list_snapshots(&self, id: &str) -> Result<Vec<String>, RpcErr> {
        let port = self.console_port_for(id)?;
        let out = avd::send_console_command(port, "avd snapshot list")?;
        let mut names = Vec::new();
        for line in out.lines() {
            let t = line.trim();
            if t.is_empty() || t == "OK" || t.starts_with("List of") || t.starts_with("ID ") {
                continue;
            }
            let parts: Vec<&str> = t.split_whitespace().collect();
            if parts.len() >= 2 {
                names.push(parts[1].to_owned());
            }
        }
        Ok(names)
    }

    pub fn set_battery(&self, id: &str, level: u32, charging: bool) -> Result<(), RpcErr> {
        let port = self.console_port_for(id)?;
        let pct = level.min(100);
        let _ = avd::send_console_command(port, &format!("power capacity {pct}"))?;
        let status = if charging { "charging" } else { "discharging" };
        let _ = avd::send_console_command(port, &format!("power status {status}"));
        Ok(())
    }

    pub fn open_native_window(&self, id: &str) -> Result<VirtualDevice, RpcErr> {
        let _ = self.stop_device(id);
        thread::sleep(Duration::from_millis(450));
        self.start_device(
            id,
            &BootOptions {
                native_window: true,
                cold_boot: false,
                gpu_mode: "auto".to_owned(),
                snapshot: String::new(),
            },
        )
    }

    fn sdk_root(&self) -> PathBuf {
        let cfg = self.config_snapshot();
        env::resolve_sdk_root(&cfg, &self.data_dir)
    }

    fn avd_home(&self) -> PathBuf {
        let cfg = self.config_snapshot();
        env::default_avd_home(&cfg)
    }

    fn require_adb(&self) -> Result<PathBuf, RpcErr> {
        env::find_adb(&self.sdk_root()).ok_or_else(|| {
            RpcErr::new(
                "ADB_MISSING",
                "未找到 adb 工具，请先在「环境向导」中一键部署 Android SDK。",
            )
        })
    }

    fn require_emulator(&self) -> Result<PathBuf, RpcErr> {
        env::find_emulator_bin(&self.sdk_root()).ok_or_else(|| {
            RpcErr::new(
                "EMULATOR_MISSING",
                "未找到官方 Android Emulator 引擎，请先在「环境向导」中一键安装。",
            )
        })
    }

    fn allocate_ports(&self) -> (u16, u16) {
        let mut used_console = std::collections::HashSet::new();
        let mut used_grpc = std::collections::HashSet::new();
        if let Ok(guard) = self.running.lock() {
            for inst in guard.values() {
                used_console.insert(inst.console_port);
                used_grpc.insert(inst.grpc_port);
            }
        }
        let mut cport = 5554u16;
        while used_console.contains(&cport) && cport < 5680 {
            cport += 2;
        }
        let mut gport = 8554u16;
        while used_grpc.contains(&gport) && gport < 8700 {
            gport += 2;
        }
        (cport, gport)
    }

    fn console_port_for(&self, id: &str) -> Result<u16, RpcErr> {
        if let Ok(guard) = self.running.lock()
            && let Some(inst) = guard.get(id)
        {
            return Ok(inst.console_port);
        }
        if let Some(rest) = id.strip_prefix("emulator-")
            && let Ok(port) = rest.parse::<u16>()
        {
            return Ok(port);
        }
        Err(RpcErr::new(
            "NO_CONSOLE_PORT",
            "该设备未运行在受控 Android 模拟器控制台上（外部真机/redroid 不支持控制台指令）。",
        ))
    }

    fn grpc_client_for(&self, id: &str) -> Option<(Arc<EmulatorGrpcClient>, u32, u32)> {
        let guard = self.running.lock().ok()?;
        let inst = guard.get(id)?;
        Some((Arc::clone(&inst.grpc), inst.width, inst.height))
    }

    fn serial_for(&self, id: &str) -> String {
        if let Ok(guard) = self.running.lock()
            && let Some(inst) = guard.get(id)
        {
            return format!("emulator-{}", inst.console_port);
        }
        id.trim().to_owned()
    }

    fn display_size_for(&self, id: &str) -> (u32, u32) {
        if let Ok(guard) = self.running.lock()
            && let Some(inst) = guard.get(id)
            && inst.width > 0
            && inst.height > 0
        {
            return (inst.width, inst.height);
        }
        if let Ok(cache) = self.size_cache.lock()
            && let Some(&dims) = cache.get(id)
        {
            return dims;
        }
        if let Ok(adb_bin) = self.require_adb() {
            let serial = self.serial_for(id);
            let dims = adb::adb_query_display_size(&adb_bin, &serial);
            if let Ok(mut cache) = self.size_cache.lock() {
                cache.insert(id.to_owned(), dims);
            }
            return dims;
        }
        (1080, 2400)
    }

    fn reap_exited(&self) {
        if let Ok(mut guard) = self.running.lock() {
            guard.retain(|_, inst| {
                if let Some(ref mut ch) = inst.child {
                    matches!(ch.try_wait(), Ok(None))
                } else {
                    true
                }
            });
        }
    }
}

impl DeviceDriver for AndroidDriver {
    fn platform(&self) -> PlatformKind {
        PlatformKind::Android
    }

    fn probe_environment(&self) -> EnvStatus {
        let cfg = self.config_snapshot();
        env::probe_android_env(&cfg, &self.data_dir)
    }

    fn list_devices(&self) -> Result<Vec<VirtualDevice>, RpcErr> {
        self.reap_exited();
        let avd_home = self.avd_home();
        let avds = avd::list_avds(&avd_home);
        let (virt_name, _) = env::check_host_virtualization();

        let adb_devices = env::find_adb(&self.sdk_root())
            .and_then(|p| adb::list_adb_devices(&p).ok())
            .unwrap_or_default();

        let mut out = Vec::new();
        let mut claimed_serials = std::collections::HashSet::new();

        for a in avds {
            let (state, serial, grpc_port, console_port, render_mode) = {
                if let Ok(guard) = self.running.lock()
                    && let Some(inst) = guard.get(&a.id)
                {
                    let ser = format!("emulator-{}", inst.console_port);
                    claimed_serials.insert(ser.clone());
                    let online = adb_devices
                        .iter()
                        .any(|d| d.serial == ser && d.state == "device");
                    (
                        if online { "running" } else { "booting" }.to_owned(),
                        ser,
                        inst.grpc_port,
                        inst.console_port,
                        inst.render_mode.clone(),
                    )
                } else {
                    ("stopped".to_owned(), String::new(), 0, 0, "embedded".to_owned())
                }
            };
            out.push(VirtualDevice {
                id: a.id,
                name: a.display_name,
                platform: "android".to_owned(),
                kind: "emulator".to_owned(),
                state,
                os_version: a.api_level,
                abi: a.abi,
                width: a.width,
                height: a.height,
                dpi: a.dpi,
                ram_mb: a.ram_mb,
                serial,
                grpc_port,
                console_port,
                render_mode,
                acceleration: virt_name.clone(),
                supports_multi_touch: true,
            });
        }

        // Also expose USB phones, Wi-Fi ADB devices, and Docker `redroid` instances
        for dev in adb_devices {
            if claimed_serials.contains(&dev.serial) {
                continue;
            }
            let is_remote = dev.serial.contains(':');
            let is_emu = dev.serial.starts_with("emulator-");
            let kind = if is_emu {
                "emulator"
            } else if is_remote {
                "remote_adb"
            } else {
                "usb"
            };
            let display = if !dev.model.is_empty() {
                format!("{} ({})", dev.model, dev.serial)
            } else {
                dev.serial.clone()
            };
            let state = if dev.state == "device" {
                "running"
            } else {
                "booting"
            };
            let (w, h) = self
                .size_cache
                .lock()
                .ok()
                .and_then(|c| c.get(&dev.serial).copied())
                .unwrap_or((1080, 2400));
            out.push(VirtualDevice {
                id: dev.serial.clone(),
                name: display,
                platform: "android".to_owned(),
                kind: kind.to_owned(),
                state: state.to_owned(),
                os_version: "Android ADB".to_owned(),
                abi: "auto".to_owned(),
                width: w,
                height: h,
                dpi: 420,
                ram_mb: 0,
                serial: dev.serial,
                grpc_port: 0,
                console_port: 0,
                render_mode: "embedded".to_owned(),
                acceleration: if is_remote {
                    "ADB / redroid".to_owned()
                } else {
                    "USB ADB".to_owned()
                },
                supports_multi_touch: false,
            });
        }

        Ok(out)
    }

    fn create_device(&self, spec: &CreateDeviceSpec) -> Result<VirtualDevice, RpcErr> {
        let sdk_root = self.sdk_root();
        let avd_home = self.avd_home();
        let images = env::scan_installed_system_images(&sdk_root);
        let rec = avd::create_avd(&sdk_root, &avd_home, spec, &images)?;
        let (virt_name, _) = env::check_host_virtualization();
        Ok(VirtualDevice {
            id: rec.id,
            name: rec.display_name,
            platform: "android".to_owned(),
            kind: "emulator".to_owned(),
            state: "stopped".to_owned(),
            os_version: rec.api_level,
            abi: rec.abi,
            width: rec.width,
            height: rec.height,
            dpi: rec.dpi,
            ram_mb: rec.ram_mb,
            serial: String::new(),
            grpc_port: 0,
            console_port: 0,
            render_mode: "embedded".to_owned(),
            acceleration: virt_name,
            supports_multi_touch: true,
        })
    }

    fn delete_device(&self, id: &str) -> Result<(), RpcErr> {
        let _ = self.stop_device(id);
        avd::delete_avd(&self.avd_home(), id)
    }

    fn clone_device(&self, id: &str, new_name: &str) -> Result<VirtualDevice, RpcErr> {
        let rec = avd::clone_avd(&self.avd_home(), id, new_name)?;
        let (virt_name, _) = env::check_host_virtualization();
        Ok(VirtualDevice {
            id: rec.id,
            name: rec.display_name,
            platform: "android".to_owned(),
            kind: "emulator".to_owned(),
            state: "stopped".to_owned(),
            os_version: rec.api_level,
            abi: rec.abi,
            width: rec.width,
            height: rec.height,
            dpi: rec.dpi,
            ram_mb: rec.ram_mb,
            serial: String::new(),
            grpc_port: 0,
            console_port: 0,
            render_mode: "embedded".to_owned(),
            acceleration: virt_name,
            supports_multi_touch: true,
        })
    }

    fn start_device(&self, id: &str, opts: &BootOptions) -> Result<VirtualDevice, RpcErr> {
        self.reap_exited();
        if let Ok(guard) = self.running.lock()
            && guard.contains_key(id)
        {
            if let Some(dev) = self.list_devices()?.into_iter().find(|d| d.id == id) {
                return Ok(dev);
            }
        }
        let emu_bin = self.require_emulator()?;
        let sdk_root = self.sdk_root();
        let avd_home = self.avd_home();
        let avd_rec = avd::list_avds(&avd_home)
            .into_iter()
            .find(|a| a.id == id)
            .ok_or_else(|| RpcErr::new("AVD_NOT_FOUND", format!("未找到 AVD 设备: {id}")))?;

        let (console_port, grpc_port) = self.allocate_ports();
        let child = avd::spawn_emulator_process(
            &emu_bin,
            &sdk_root,
            &avd_home,
            &avd_rec.id,
            console_port,
            grpc_port,
            opts,
        )?;
        let render_mode = if opts.native_window {
            "native_window".to_owned()
        } else {
            "embedded".to_owned()
        };
        let grpc = Arc::new(EmulatorGrpcClient::new(grpc_port, String::new()));

        if let Ok(mut guard) = self.running.lock() {
            guard.insert(
                avd_rec.id.clone(),
                RunningInstance {
                    console_port,
                    grpc_port,
                    render_mode: render_mode.clone(),
                    width: avd_rec.width,
                    height: avd_rec.height,
                    child: Some(child),
                    grpc,
                },
            );
        }

        let (virt_name, _) = env::check_host_virtualization();
        Ok(VirtualDevice {
            id: avd_rec.id,
            name: avd_rec.display_name,
            platform: "android".to_owned(),
            kind: "emulator".to_owned(),
            state: "booting".to_owned(),
            os_version: avd_rec.api_level,
            abi: avd_rec.abi,
            width: avd_rec.width,
            height: avd_rec.height,
            dpi: avd_rec.dpi,
            ram_mb: avd_rec.ram_mb,
            serial: format!("emulator-{console_port}"),
            grpc_port,
            console_port,
            render_mode,
            acceleration: virt_name,
            supports_multi_touch: true,
        })
    }

    fn stop_device(&self, id: &str) -> Result<(), RpcErr> {
        let mut removed = None;
        if let Ok(mut guard) = self.running.lock() {
            removed = guard.remove(id);
        }
        if let Some(mut inst) = removed {
            let _ = avd::send_console_command(inst.console_port, "kill");
            if let Some(ref mut ch) = inst.child {
                let _ = ch.kill();
                let _ = ch.wait();
            }
            return Ok(());
        }
        if id.contains(':') {
            return self.disconnect_adb(id);
        }
        if let Ok(port) = self.console_port_for(id) {
            let _ = avd::send_console_command(port, "kill");
        }
        Ok(())
    }

    fn reboot_device(&self, id: &str) -> Result<(), RpcErr> {
        let adb_bin = self.require_adb()?;
        let serial = self.serial_for(id);
        let _ = crate::driver::run_hidden_output(
            &adb_bin.to_string_lossy(),
            &["-s", &serial, "reboot"],
            &[],
            None,
        )?;
        Ok(())
    }

    fn capture_frame(&self, id: &str) -> Result<FrameBytes, RpcErr> {
        // Fast path: Android Emulator gRPC getScreenshot (15-30 FPS, ~15-30ms)
        if let Some((grpc, w, h)) = self.grpc_client_for(id)
            && let Ok(shot) = grpc.get_screenshot(w.min(1080), h.min(1920))
        {
            let fw = if shot.width > 0 { shot.width } else { w };
            let fh = if shot.height > 0 { shot.height } else { h };
            return Ok(FrameBytes {
                mime: "image/png",
                data: shot.png_bytes,
                width: fw,
                height: fh,
            });
        }
        // Fallback: ADB screencap (works on USB phones, Wi-Fi ADB, Docker redroid, or during gRPC warmup)
        let adb_bin = self.require_adb()?;
        let serial = self.serial_for(id);
        let (w, h) = self.display_size_for(id);
        let frame = adb::adb_screencap(&adb_bin, &serial, w, h)?;
        if let Ok(mut cache) = self.size_cache.lock() {
            cache.insert(id.to_owned(), (frame.width, frame.height));
        }
        Ok(frame)
    }

    fn send_pointer(&self, id: &str, batch: &PointerBatch) -> Result<(), RpcErr> {
        let (w, h) = self.display_size_for(id);

        // Fast multi-touch & real-time drag path via gRPC sendTouch!
        if let Some((grpc, gw, gh)) = self.grpc_client_for(id) {
            let eff_w = if gw > 0 { gw } else { w };
            let eff_h = if gh > 0 { gh } else { h };
            match batch.action.as_str() {
                "down" | "move" | "up" => {
                    let touches: Vec<GrpcTouchPoint> = batch
                        .pointers
                        .iter()
                        .map(|p| {
                            let (px, py) = norm_to_px(p.nx, p.ny, eff_w, eff_h);
                            GrpcTouchPoint {
                                x: px,
                                y: py,
                                identifier: p.id,
                                pressure: if batch.action == "up" { 0 } else { p.pressure.max(1) },
                            }
                        })
                        .collect();
                    if grpc.send_touch(&touches, 0).is_ok() {
                        return Ok(());
                    }
                }
                "tap" => {
                    if let Some(p) = batch.pointers.first() {
                        let (px, py) = norm_to_px(p.nx, p.ny, eff_w, eff_h);
                        let down = [GrpcTouchPoint { x: px, y: py, identifier: p.id, pressure: 1 }];
                        let up = [GrpcTouchPoint { x: px, y: py, identifier: p.id, pressure: 0 }];
                        if grpc.send_touch(&down, 0).is_ok() {
                            thread::sleep(Duration::from_millis(24));
                            let _ = grpc.send_touch(&up, 0);
                            return Ok(());
                        }
                    }
                }
                _ => {}
            }
        }

        // ADB fallback for USB/redroid or swipe/long_press/double_tap
        let adb_bin = self.require_adb()?;
        let serial = self.serial_for(id);
        let Some(p0) = batch.pointers.first() else {
            return Ok(());
        };
        let (x1, y1) = norm_to_px(p0.nx, p0.ny, w, h);
        match batch.action.as_str() {
            "tap" => adb::adb_tap(&adb_bin, &serial, x1, y1),
            "double_tap" => {
                adb::adb_tap(&adb_bin, &serial, x1, y1)?;
                thread::sleep(Duration::from_millis(65));
                adb::adb_tap(&adb_bin, &serial, x1, y1)
            }
            "long_press" => {
                let dur = batch.duration_ms.unwrap_or(550);
                adb::adb_swipe(&adb_bin, &serial, x1, y1, x1, y1, dur)
            }
            "swipe" => {
                let (x2, y2) = norm_to_px(
                    batch.end_nx.unwrap_or(p0.nx),
                    batch.end_ny.unwrap_or(p0.ny),
                    w,
                    h,
                );
                adb::adb_swipe(&adb_bin, &serial, x1, y1, x2, y2, batch.duration_ms.unwrap_or(200))
            }
            "down" | "move" | "up" => Ok(()),
            _ => adb::adb_tap(&adb_bin, &serial, x1, y1),
        }
    }

    fn send_wheel(&self, id: &str, input: &WheelInput) -> Result<(), RpcErr> {
        let (w, h) = self.display_size_for(id);

        // Ctrl/Cmd + Wheel => true dual-finger pinch via gRPC sendTouch!
        if input.pinch {
            let zoom_in = input.delta_y > 0.0;
            let span = (input.delta_y.abs() / 600.0).clamp(0.05, 0.22);
            let segs = pinch_endpoints(input.nx, input.ny, zoom_in, span);
            if let Some((grpc, gw, gh)) = self.grpc_client_for(id) {
                let eff_w = if gw > 0 { gw } else { w };
                let eff_h = if gh > 0 { gh } else { h };
                let steps = 6;
                for s in 0..=steps {
                    let t = (s as f64) / (steps as f64);
                    let f0x = segs[0].0 + (segs[0].2 - segs[0].0) * t;
                    let f0y = segs[0].1 + (segs[0].3 - segs[0].1) * t;
                    let f1x = segs[1].0 + (segs[1].2 - segs[1].0) * t;
                    let f1y = segs[1].1 + (segs[1].3 - segs[1].1) * t;
                    let (p0x, p0y) = norm_to_px(f0x, f0y, eff_w, eff_h);
                    let (p1x, p1y) = norm_to_px(f1x, f1y, eff_w, eff_h);
                    let _ = grpc.send_touch(
                        &[
                            GrpcTouchPoint { x: p0x, y: p0y, identifier: 0, pressure: 1 },
                            GrpcTouchPoint { x: p1x, y: p1y, identifier: 1, pressure: 1 },
                        ],
                        0,
                    );
                    thread::sleep(Duration::from_millis(12));
                }
                let (e0x, e0y) = norm_to_px(segs[0].2, segs[0].3, eff_w, eff_h);
                let (e1x, e1y) = norm_to_px(segs[1].2, segs[1].3, eff_w, eff_h);
                let _ = grpc.send_touch(
                    &[
                        GrpcTouchPoint { x: e0x, y: e0y, identifier: 0, pressure: 0 },
                        GrpcTouchPoint { x: e1x, y: e1y, identifier: 1, pressure: 0 },
                    ],
                    0,
                );
                return Ok(());
            }
        }

        // Standard mouse wheel scrolling -> smooth inertial swipe
        let (sx, sy, ex, ey, dur) = wheel_to_swipe_segment(input);
        if let Some((grpc, gw, gh)) = self.grpc_client_for(id) {
            let eff_w = if gw > 0 { gw } else { w };
            let eff_h = if gh > 0 { gh } else { h };
            let steps = 5;
            for s in 0..=steps {
                let t = (s as f64) / (steps as f64);
                let (px, py) = norm_to_px(sx + (ex - sx) * t, sy + (ey - sy) * t, eff_w, eff_h);
                let _ = grpc.send_touch(
                    &[GrpcTouchPoint { x: px, y: py, identifier: 0, pressure: 1 }],
                    0,
                );
                thread::sleep(Duration::from_millis(10));
            }
            let (ex_px, ey_px) = norm_to_px(ex, ey, eff_w, eff_h);
            let _ = grpc.send_touch(
                &[GrpcTouchPoint { x: ex_px, y: ey_px, identifier: 0, pressure: 0 }],
                0,
            );
            return Ok(());
        }

        let adb_bin = self.require_adb()?;
        let serial = self.serial_for(id);
        let (x1, y1) = norm_to_px(sx, sy, w, h);
        let (x2, y2) = norm_to_px(ex, ey, w, h);
        adb::adb_swipe(&adb_bin, &serial, x1, y1, x2, y2, dur)
    }

    fn send_key(&self, id: &str, key: &str) -> Result<(), RpcErr> {
        let adb_bin = self.require_adb()?;
        let serial = self.serial_for(id);
        adb::adb_keyevent(&adb_bin, &serial, key)
    }

    fn input_text(&self, id: &str, text: &str) -> Result<(), RpcErr> {
        if text.is_ascii()
            && let Some((grpc, _, _)) = self.grpc_client_for(id)
            && grpc.send_key("", text, 2).is_ok()
        {
            return Ok(());
        }
        let adb_bin = self.require_adb()?;
        let serial = self.serial_for(id);
        adb::adb_input_text(&adb_bin, &serial, text)
    }

    fn install_package(&self, id: &str, pkg_path: &str) -> Result<Value, RpcErr> {
        let adb_bin = self.require_adb()?;
        let serial = self.serial_for(id);
        adb::adb_install_package(&adb_bin, &serial, pkg_path)
    }

    fn list_packages(&self, id: &str) -> Result<Vec<AppPackageInfo>, RpcErr> {
        let adb_bin = self.require_adb()?;
        let serial = self.serial_for(id);
        adb::adb_list_packages(&adb_bin, &serial)
    }

    fn launch_package(&self, id: &str, package_id: &str) -> Result<(), RpcErr> {
        let adb_bin = self.require_adb()?;
        let serial = self.serial_for(id);
        adb::adb_launch_package(&adb_bin, &serial, package_id)
    }

    fn uninstall_package(&self, id: &str, package_id: &str) -> Result<(), RpcErr> {
        let adb_bin = self.require_adb()?;
        let serial = self.serial_for(id);
        adb::adb_uninstall_package(&adb_bin, &serial, package_id)
    }

    fn dump_ui_tree(&self, id: &str) -> Result<Value, RpcErr> {
        let adb_bin = self.require_adb()?;
        let serial = self.serial_for(id);
        adb::adb_dump_ui_tree(&adb_bin, &serial)
    }

    fn read_logs(&self, id: &str, filter: &str, max_lines: usize) -> Result<Vec<String>, RpcErr> {
        let adb_bin = self.require_adb()?;
        let serial = self.serial_for(id);
        adb::adb_read_logs(&adb_bin, &serial, filter, max_lines)
    }

    fn list_files(&self, id: &str, remote_dir: &str) -> Result<Vec<DeviceFileEntry>, RpcErr> {
        let adb_bin = self.require_adb()?;
        let serial = self.serial_for(id);
        adb::adb_list_files(&adb_bin, &serial, remote_dir)
    }

    fn push_file(&self, id: &str, local_path: &str, remote_dir: &str) -> Result<String, RpcErr> {
        let adb_bin = self.require_adb()?;
        let serial = self.serial_for(id);
        adb::adb_push_file(&adb_bin, &serial, local_path, remote_dir)
    }

    fn pull_file(&self, id: &str, remote_path: &str, local_dir: &str) -> Result<String, RpcErr> {
        let adb_bin = self.require_adb()?;
        let serial = self.serial_for(id);
        adb::adb_pull_file(&adb_bin, &serial, remote_path, local_dir)
    }

    fn set_gps(&self, id: &str, lat: f64, lon: f64) -> Result<(), RpcErr> {
        if let Some((grpc, _, _)) = self.grpc_client_for(id)
            && grpc.set_gps(lat, lon, 10.0).is_ok()
        {
            return Ok(());
        }
        let port = self.console_port_for(id)?;
        let _ = avd::send_console_command(port, &format!("geo fix {lon:.6} {lat:.6}"))?;
        Ok(())
    }

    fn shake(&self, id: &str) -> Result<(), RpcErr> {
        let port = self.console_port_for(id)?;
        for vec in ["16:0:9.8", "-16:0:9.8", "14:6:9.8", "-14:-6:9.8", "0:0:9.81"] {
            let _ = avd::send_console_command(port, &format!("sensor set acceleration {vec}"));
            thread::sleep(Duration::from_millis(75));
        }
        Ok(())
    }

    fn rotate(&self, id: &str, landscape: bool) -> Result<(), RpcErr> {
        let adb_bin = self.require_adb()?;
        let serial = self.serial_for(id);
        let _ = adb::adb_shell(&adb_bin, &serial, &["settings", "put", "system", "accelerometer_rotation", "0"]);
        let val = if landscape { "1" } else { "0" };
        let _ = adb::adb_shell(&adb_bin, &serial, &["settings", "put", "system", "user_rotation", val])?;
        if let Ok(mut cache) = self.size_cache.lock() {
            cache.remove(id);
        }
        Ok(())
    }

    fn shell(&self, id: &str, command: &str) -> Result<Value, RpcErr> {
        let adb_bin = self.require_adb()?;
        let serial = self.serial_for(id);
        let out = adb::adb_shell(&adb_bin, &serial, &["sh", "-c", command])?;
        Ok(json!({ "ok": true, "stdout": out }))
    }

    fn shutdown_all(&self) {
        if let Ok(mut guard) = self.running.lock() {
            for (_, mut inst) in guard.drain() {
                let _ = avd::send_console_command(inst.console_port, "kill");
                if let Some(ref mut ch) = inst.child {
                    let _ = ch.kill();
                    let _ = ch.wait();
                }
            }
        }
    }
}
