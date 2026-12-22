//! MIPO Device Studio (`mipo.emulator`) native Rust sidecar.
//!
//! Unified cross-platform mobile emulator & simulator controller supporting:
//! - Android (standalone official AOSP Emulator gRPC + Console TCP + ADB / USB / redroid)
//! - HarmonyOS / OpenHarmony (Emulator CLI + hdc + uitest + hilog)
//! - iOS (macOS native `xcrun simctl` + `idb`; Windows/Linux routed via MIPO Remote Mac Bridge)
//!
//! Includes a loopback 60Hz HTTP/1.1 frame & input server plus desktop-grade
//! visual keymap profiles, operation recorder/loop replayer, and multi-instance synchronizer.

mod android;
mod automation;
mod driver;
mod frame_server;
mod harmony;
mod ios;

use android::AndroidDriver;
use android::env::AndroidSdkConfig;
use automation::{AutomationEngine, KeymapProfile};
use driver::{
    BootOptions, CreateDeviceSpec, DeviceDriver, FrameBytes, PlatformKind, PointerBatch,
    TouchPointer, WheelInput, host_arch_name, host_os_name, reveal_local_dir,
};
use frame_server::{FrameInputBackend, LocalFrameServer};
use harmony::HarmonyDriver;
use harmony::env::HarmonyConfig;
use ios::IosDriver;
use mipo_sidecar_rpc::{
    RpcContext, RpcErr, SidecarHandler, app_data_dir, normalize_local_path, now_ms, serve_stdio,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EmulatorAppConfig {
    #[serde(default)]
    android: AndroidSdkConfig,
    #[serde(default)]
    harmony: HarmonyConfig,
    #[serde(default = "default_right_click_back")]
    right_click_back: bool,
    #[serde(default)]
    natural_scroll: bool,
    #[serde(default = "default_target_fps")]
    target_fps: u32,
}

fn default_right_click_back() -> bool {
    true
}

fn default_target_fps() -> u32 {
    24
}

struct EmulatorCore {
    data_dir: PathBuf,
    shared_dir: PathBuf,
    screenshots_dir: PathBuf,
    config: Mutex<EmulatorAppConfig>,
    android: AndroidDriver,
    harmony: HarmonyDriver,
    ios: IosDriver,
    automation: Arc<AutomationEngine>,
}

impl EmulatorCore {
    fn new(data_dir: PathBuf) -> Arc<Self> {
        let _ = fs::create_dir_all(&data_dir);
        let shared_dir = data_dir.join("shared");
        let screenshots_dir = data_dir.join("screenshots");
        let _ = fs::create_dir_all(&shared_dir);
        let _ = fs::create_dir_all(&screenshots_dir);

        let cfg = Self::load_config(&data_dir);
        let android = AndroidDriver::new(data_dir.clone(), cfg.android.clone());
        let harmony = HarmonyDriver::new(cfg.harmony.clone());
        let ios = IosDriver::new();
        let automation = Arc::new(AutomationEngine::new(data_dir.join("automation")));

        Arc::new(Self {
            data_dir,
            shared_dir,
            screenshots_dir,
            config: Mutex::new(cfg),
            android,
            harmony,
            ios,
            automation,
        })
    }

    fn config_path(data_dir: &PathBuf) -> PathBuf {
        data_dir.join("emulator_config.json")
    }

    fn load_config(data_dir: &PathBuf) -> EmulatorAppConfig {
        let p = Self::config_path(data_dir);
        fs::read_to_string(&p)
            .ok()
            .and_then(|raw| serde_json::from_str::<EmulatorAppConfig>(&raw).ok())
            .unwrap_or_default()
    }

    fn save_config(&self, cfg: EmulatorAppConfig) {
        self.android.update_config(cfg.android.clone());
        self.harmony.update_config(cfg.harmony.clone());
        if let Ok(raw) = serde_json::to_string_pretty(&cfg) {
            let _ = fs::write(Self::config_path(&self.data_dir), raw);
        }
        if let Ok(mut g) = self.config.lock() {
            *g = cfg;
        }
    }

    fn driver_for(&self, platform: PlatformKind) -> &dyn DeviceDriver {
        match platform {
            PlatformKind::Android => &self.android,
            PlatformKind::HarmonyOS => &self.harmony,
            PlatformKind::Ios => &self.ios,
        }
    }

    fn dispatch_pointer(self: &Arc<Self>, platform: PlatformKind, device_id: &str, batch: PointerBatch) -> Result<(), RpcErr> {
        self.automation.record_pointer_batch(&batch);
        let res = self.driver_for(platform).send_pointer(device_id, &batch);
        let slaves = self.automation.slave_targets_for(platform, device_id);
        for (sp, sid) in slaves {
            let core = Arc::clone(self);
            let b = batch.clone();
            let _ = thread::spawn(move || {
                let _ = core.driver_for(sp).send_pointer(&sid, &b);
            });
        }
        res
    }

    fn dispatch_wheel(self: &Arc<Self>, platform: PlatformKind, device_id: &str, wheel: WheelInput) -> Result<(), RpcErr> {
        self.automation.record_wheel_input(&wheel);
        let res = self.driver_for(platform).send_wheel(device_id, &wheel);
        let slaves = self.automation.slave_targets_for(platform, device_id);
        for (sp, sid) in slaves {
            let core = Arc::clone(self);
            let w = wheel.clone();
            let _ = thread::spawn(move || {
                let _ = core.driver_for(sp).send_wheel(&sid, &w);
            });
        }
        res
    }

    fn dispatch_key(self: &Arc<Self>, platform: PlatformKind, device_id: &str, key: &str) -> Result<(), RpcErr> {
        self.automation.record_key(key);
        let res = self.driver_for(platform).send_key(device_id, key);
        let slaves = self.automation.slave_targets_for(platform, device_id);
        let k_owned = key.to_owned();
        for (sp, sid) in slaves {
            let core = Arc::clone(self);
            let k = k_owned.clone();
            let _ = thread::spawn(move || {
                let _ = core.driver_for(sp).send_key(&sid, &k);
            });
        }
        res
    }

    fn dispatch_text(self: &Arc<Self>, platform: PlatformKind, device_id: &str, text: &str) -> Result<(), RpcErr> {
        self.automation.record_text(text);
        let res = self.driver_for(platform).input_text(device_id, text);
        let slaves = self.automation.slave_targets_for(platform, device_id);
        let t_owned = text.to_owned();
        for (sp, sid) in slaves {
            let core = Arc::clone(self);
            let t = t_owned.clone();
            let _ = thread::spawn(move || {
                let _ = core.driver_for(sp).input_text(&sid, &t);
            });
        }
        res
    }

    fn save_screenshot_to_disk(&self, platform: PlatformKind, device_id: &str) -> Result<Value, RpcErr> {
        let frame = self.driver_for(platform).capture_frame(device_id)?;
        let ext = if frame.mime == "image/jpeg" { "jpg" } else { "png" };
        let clean_id: String = device_id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let file_name = format!("mipo_{}_{}_{}.{}", platform.as_str(), clean_id, now_ms(), ext);
        let out_path = self.screenshots_dir.join(file_name);
        fs::write(&out_path, &frame.data)
            .map_err(|e| RpcErr::new("FS_ERROR", format!("保存截图失败: {e}")))?;
        Ok(json!({
            "ok": true,
            "path": out_path.to_string_lossy(),
            "width": frame.width,
            "height": frame.height,
            "mime": frame.mime,
        }))
    }
}

struct BackendAdapter {
    core: Arc<EmulatorCore>,
}

impl FrameInputBackend for BackendAdapter {
    fn capture_frame(&self, platform: PlatformKind, device_id: &str) -> Result<FrameBytes, RpcErr> {
        self.core.driver_for(platform).capture_frame(device_id)
    }

    fn handle_pointer(&self, platform: PlatformKind, device_id: &str, batch: PointerBatch) -> Result<(), RpcErr> {
        self.core.dispatch_pointer(platform, device_id, batch)
    }

    fn handle_wheel(&self, platform: PlatformKind, device_id: &str, wheel: WheelInput) -> Result<(), RpcErr> {
        self.core.dispatch_wheel(platform, device_id, wheel)
    }

    fn handle_key(&self, platform: PlatformKind, device_id: &str, key: &str) -> Result<(), RpcErr> {
        self.core.dispatch_key(platform, device_id, key)
    }

    fn handle_text(&self, platform: PlatformKind, device_id: &str, text: &str) -> Result<(), RpcErr> {
        self.core.dispatch_text(platform, device_id, text)
    }
}

struct EmulatorSidecar {
    core: Arc<EmulatorCore>,
    frame_server: LocalFrameServer,
}

impl EmulatorSidecar {
    fn new(data_dir: PathBuf) -> Result<Self, RpcErr> {
        let core = EmulatorCore::new(data_dir);
        let backend: Arc<dyn FrameInputBackend> = Arc::new(BackendAdapter {
            core: Arc::clone(&core),
        });
        let frame_server = LocalFrameServer::start(backend)?;
        Ok(Self { core, frame_server })
    }

    fn parse_platform(params: &Value) -> PlatformKind {
        PlatformKind::parse(params["platform"].as_str().unwrap_or("android"))
    }

    fn parse_device_id(params: &Value) -> Result<String, RpcErr> {
        let id = params["deviceId"]
            .as_str()
            .or_else(|| params["id"].as_str())
            .unwrap_or("")
            .trim()
            .to_owned();
        if id.is_empty() {
            return Err(RpcErr::new("MISSING_DEVICE_ID", "请先选择一个模拟器或设备"));
        }
        Ok(id)
    }

    fn full_state(&self) -> Value {
        let cfg = self.core.config.lock().map(|g| g.clone()).unwrap_or_default();
        let envs = json!({
            "android": self.core.android.probe_environment(),
            "harmonyos": self.core.harmony.probe_environment(),
            "ios": self.core.ios.probe_environment(),
        });
        let android_devs = self.core.android.list_devices().unwrap_or_default();
        let harmony_devs = self.core.harmony.list_devices().unwrap_or_default();
        let ios_devs = self.core.ios.list_devices().unwrap_or_default();
        let proxy = mipo_sidecar_rpc::proxy_detect::detect_local_proxy_status("127.0.0.1", 0);

        json!({
            "ok": true,
            "hostOs": host_os_name(),
            "hostArch": host_arch_name(),
            "frameServerUrl": self.frame_server.base_url(),
            "frameToken": self.frame_server.token(),
            "sharedDir": self.core.shared_dir.to_string_lossy(),
            "screenshotsDir": self.core.screenshots_dir.to_string_lossy(),
            "config": cfg,
            "detectedProxy": proxy,
            "environments": envs,
            "devices": {
                "android": android_devs,
                "harmonyos": harmony_devs,
                "ios": ios_devs,
            },
            "scripts": self.core.automation.list_scripts(),
            "recording": self.core.automation.is_recording(),
            "replayingScriptId": self.core.automation.active_replay_id(),
            "sync": self.core.automation.sync_status(),
        })
    }
}

impl SidecarHandler for EmulatorSidecar {
    fn handle(&self, ctx: &RpcContext, method: &str, params: Value) -> Result<Value, RpcErr> {
        if method == "app.invoke" {
            let action = params["action"].as_str().unwrap_or("").trim();
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            return self.handle(ctx, action, args);
        }
        match method {
            "getState" | "emulator.status" => Ok(self.full_state()),

            "probeEnvironment" => {
                let p = Self::parse_platform(&params);
                Ok(json!({
                    "ok": true,
                    "env": self.core.driver_for(p).probe_environment(),
                }))
            }

            "setConfig" => {
                let mut cfg = self.core.config.lock().map(|g| g.clone()).unwrap_or_default();
                if let Some(a) = params.get("android") {
                    if let Some(v) = a["sdkRoot"].as_str() {
                        cfg.android.sdk_root = normalize_local_path(v);
                    }
                    if let Some(v) = a["avdHome"].as_str() {
                        cfg.android.avd_home = normalize_local_path(v);
                    }
                    if let Some(v) = a["proxyUrl"].as_str() {
                        cfg.android.proxy_url = v.trim().to_owned();
                    }
                    if let Some(v) = a["mirror"].as_str() {
                        cfg.android.mirror = v.trim().to_owned();
                    }
                    if let Some(v) = a["defaultApi"].as_u64() {
                        cfg.android.default_api = (v as u32).clamp(29, 36);
                    }
                }
                if let Some(h) = params.get("harmony") {
                    if let Some(v) = h["hdcPath"].as_str() {
                        cfg.harmony.hdc_path = normalize_local_path(v);
                    }
                    if let Some(v) = h["emulatorCliPath"].as_str() {
                        cfg.harmony.emulator_cli_path = normalize_local_path(v);
                    }
                    if let Some(v) = h["imageRoot"].as_str() {
                        cfg.harmony.image_root = normalize_local_path(v);
                    }
                    if let Some(v) = h["deployedDir"].as_str() {
                        cfg.harmony.deployed_dir = normalize_local_path(v);
                    }
                }
                if let Some(v) = params["rightClickBack"].as_bool() {
                    cfg.right_click_back = v;
                }
                if let Some(v) = params["naturalScroll"].as_bool() {
                    cfg.natural_scroll = v;
                }
                if let Some(v) = params["targetFps"].as_u64() {
                    cfg.target_fps = (v as u32).clamp(5, 60);
                }
                self.core.save_config(cfg.clone());
                Ok(json!({
                    "ok": true,
                    "config": cfg,
                    "environments": {
                        "android": self.core.android.probe_environment(),
                        "harmonyos": self.core.harmony.probe_environment(),
                        "ios": self.core.ios.probe_environment(),
                    }
                }))
            }

            "installAndroidSdk" => {
                let api = params["apiLevel"].as_u64().unwrap_or(34) as u32;
                let variant = params["variant"].as_str().unwrap_or("google_apis");
                self.core.android.install_sdk(ctx, api, variant)
            }

            "listDevices" | "emulator.list_devices" => {
                if let Some(p_str) = params["platform"].as_str()
                    && !p_str.trim().is_empty()
                    && p_str.trim() != "all"
                {
                    let p = PlatformKind::parse(p_str);
                    let list = self.core.driver_for(p).list_devices()?;
                    return Ok(json!({ "ok": true, "platform": p.as_str(), "devices": list }));
                }
                let mut all = Vec::new();
                all.extend(self.core.android.list_devices().unwrap_or_default());
                all.extend(self.core.harmony.list_devices().unwrap_or_default());
                all.extend(self.core.ios.list_devices().unwrap_or_default());
                Ok(json!({ "ok": true, "devices": all }))
            }

            "createDevice" => {
                let p = Self::parse_platform(&params);
                let spec = CreateDeviceSpec {
                    name: params["name"].as_str().unwrap_or("MIPO Device").to_owned(),
                    preset: params["preset"].as_str().unwrap_or("pixel_8").to_owned(),
                    system_image: params["systemImage"].as_str().unwrap_or("").to_owned(),
                    device_type: params["deviceType"].as_str().unwrap_or("").to_owned(),
                    runtime_id: params["runtimeId"].as_str().unwrap_or("").to_owned(),
                    width: params["width"].as_u64().unwrap_or(1080) as u32,
                    height: params["height"].as_u64().unwrap_or(2400) as u32,
                    dpi: params["dpi"].as_u64().unwrap_or(420) as u32,
                    ram_mb: params["ramMb"].as_u64().unwrap_or(4096) as u32,
                    disk_mb: params["diskMb"].as_u64().unwrap_or(6144) as u32,
                };
                let dev = self.core.driver_for(p).create_device(&spec)?;
                Ok(json!({ "ok": true, "device": dev }))
            }

            "cloneDevice" => {
                let p = Self::parse_platform(&params);
                let id = Self::parse_device_id(&params)?;
                let new_name = params["newName"]
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("{id}_clone"));
                let dev = self.core.driver_for(p).clone_device(&id, &new_name)?;
                Ok(json!({ "ok": true, "device": dev }))
            }

            "deleteDevice" => {
                let p = Self::parse_platform(&params);
                let id = Self::parse_device_id(&params)?;
                self.core.driver_for(p).delete_device(&id)?;
                Ok(json!({ "ok": true }))
            }

            "startDevice" | "emulator.start_device" => {
                let p = Self::parse_platform(&params);
                let id = Self::parse_device_id(&params)?;
                let opts = BootOptions {
                    native_window: params["nativeWindow"].as_bool().unwrap_or(false),
                    cold_boot: params["coldBoot"].as_bool().unwrap_or(false),
                    gpu_mode: params["gpuMode"].as_str().unwrap_or("auto").to_owned(),
                    snapshot: params["snapshot"].as_str().unwrap_or("").to_owned(),
                };
                let dev = self.core.driver_for(p).start_device(&id, &opts)?;
                Ok(json!({ "ok": true, "device": dev }))
            }

            "stopDevice" | "emulator.stop_device" => {
                let p = Self::parse_platform(&params);
                let id = Self::parse_device_id(&params)?;
                self.core.driver_for(p).stop_device(&id)?;
                Ok(json!({ "ok": true }))
            }

            "rebootDevice" => {
                let p = Self::parse_platform(&params);
                let id = Self::parse_device_id(&params)?;
                self.core.driver_for(p).reboot_device(&id)?;
                Ok(json!({ "ok": true }))
            }

            "openNativeWindow" => {
                let p = Self::parse_platform(&params);
                let id = Self::parse_device_id(&params)?;
                match p {
                    PlatformKind::Android => {
                        let dev = self.core.android.open_native_window(&id)?;
                        Ok(json!({ "ok": true, "device": dev }))
                    }
                    PlatformKind::Ios => {
                        self.core.ios.open_simulator_app(&id)?;
                        Ok(json!({ "ok": true }))
                    }
                    PlatformKind::HarmonyOS => {
                        let dev = self.core.harmony.start_device(
                            &id,
                            &BootOptions {
                                native_window: true,
                                ..Default::default()
                            },
                        )?;
                        Ok(json!({ "ok": true, "device": dev }))
                    }
                }
            }

            "connectAdb" => {
                let ep = params["endpoint"].as_str().unwrap_or("");
                self.core.android.connect_adb(ep)
            }

            "saveSnapshot" => {
                let id = Self::parse_device_id(&params)?;
                let name = params["name"].as_str().unwrap_or("quick_snap");
                let out = self.core.android.save_snapshot(&id, name)?;
                Ok(json!({ "ok": true, "output": out }))
            }

            "loadSnapshot" => {
                let id = Self::parse_device_id(&params)?;
                let name = params["name"].as_str().unwrap_or("quick_snap");
                let out = self.core.android.load_snapshot(&id, name)?;
                Ok(json!({ "ok": true, "output": out }))
            }

            "listSnapshots" => {
                let id = Self::parse_device_id(&params)?;
                let snaps = self.core.android.list_snapshots(&id)?;
                Ok(json!({ "ok": true, "snapshots": snaps }))
            }

            "setBattery" => {
                let id = Self::parse_device_id(&params)?;
                let level = params["level"].as_u64().unwrap_or(85) as u32;
                let charging = params["charging"].as_bool().unwrap_or(true);
                self.core.android.set_battery(&id, level, charging)?;
                Ok(json!({ "ok": true }))
            }

            // ---- High-level / MCP Input & Automation Actions ----
            "sendPointer" => {
                let p = Self::parse_platform(&params);
                let id = Self::parse_device_id(&params)?;
                let batch: PointerBatch = serde_json::from_value(params)
                    .map_err(|e| RpcErr::new("INVALID_PARAMS", format!("触控参数格式错误: {e}")))?;
                self.core.dispatch_pointer(p, &id, batch)?;
                Ok(json!({ "ok": true }))
            }

            "emulator.tap" => {
                let p = Self::parse_platform(&params);
                let id = Self::parse_device_id(&params)?;
                let nx = params["nx"].as_f64().unwrap_or(0.5);
                let ny = params["ny"].as_f64().unwrap_or(0.5);
                self.core
                    .dispatch_pointer(p, &id, AutomationEngine::make_tap_batch(nx, ny))?;
                Ok(json!({ "ok": true }))
            }

            "emulator.swipe" => {
                let p = Self::parse_platform(&params);
                let id = Self::parse_device_id(&params)?;
                let batch = PointerBatch {
                    action: "swipe".to_owned(),
                    pointers: vec![TouchPointer {
                        id: 0,
                        nx: params["startNx"].as_f64().unwrap_or(0.5),
                        ny: params["startNy"].as_f64().unwrap_or(0.75),
                        pressure: 1,
                    }],
                    end_nx: Some(params["endNx"].as_f64().unwrap_or(0.5)),
                    end_ny: Some(params["endNy"].as_f64().unwrap_or(0.25)),
                    duration_ms: Some(params["durationMs"].as_u64().unwrap_or(240) as u32),
                };
                self.core.dispatch_pointer(p, &id, batch)?;
                Ok(json!({ "ok": true }))
            }

            "sendKey" | "emulator.key" => {
                let p = Self::parse_platform(&params);
                let id = Self::parse_device_id(&params)?;
                let key = params["key"].as_str().unwrap_or("home");
                self.core.dispatch_key(p, &id, key)?;
                Ok(json!({ "ok": true }))
            }

            "inputText" | "emulator.input_text" => {
                let p = Self::parse_platform(&params);
                let id = Self::parse_device_id(&params)?;
                let text = params["text"].as_str().unwrap_or("");
                self.core.dispatch_text(p, &id, text)?;
                Ok(json!({ "ok": true }))
            }

            "takeScreenshot" | "emulator.screenshot" => {
                let p = Self::parse_platform(&params);
                let id = Self::parse_device_id(&params)?;
                self.core.save_screenshot_to_disk(p, &id)
            }

            "dumpUiTree" | "emulator.ui_tree" => {
                let p = Self::parse_platform(&params);
                let id = Self::parse_device_id(&params)?;
                self.core.driver_for(p).dump_ui_tree(&id)
            }

            "installPackage" | "emulator.install_app" => {
                let p = Self::parse_platform(&params);
                let id = Self::parse_device_id(&params)?;
                let pkg = normalize_local_path(
                    params["path"]
                        .as_str()
                        .or_else(|| params["packagePath"].as_str())
                        .unwrap_or(""),
                );
                self.core.driver_for(p).install_package(&id, &pkg)
            }

            "listPackages" => {
                let p = Self::parse_platform(&params);
                let id = Self::parse_device_id(&params)?;
                let pkgs = self.core.driver_for(p).list_packages(&id)?;
                Ok(json!({ "ok": true, "packages": pkgs }))
            }

            "launchPackage" | "emulator.launch_app" => {
                let p = Self::parse_platform(&params);
                let id = Self::parse_device_id(&params)?;
                let pkg = params["packageId"].as_str().unwrap_or("");
                self.core.driver_for(p).launch_package(&id, pkg)?;
                Ok(json!({ "ok": true }))
            }

            "uninstallPackage" => {
                let p = Self::parse_platform(&params);
                let id = Self::parse_device_id(&params)?;
                let pkg = params["packageId"].as_str().unwrap_or("");
                self.core.driver_for(p).uninstall_package(&id, pkg)?;
                Ok(json!({ "ok": true }))
            }

            "readLogs" | "emulator.logs" => {
                let p = Self::parse_platform(&params);
                let id = Self::parse_device_id(&params)?;
                let filter = params["filter"].as_str().unwrap_or("");
                let max_lines = params["maxLines"].as_u64().unwrap_or(200) as usize;
                let lines = self.core.driver_for(p).read_logs(&id, filter, max_lines)?;
                Ok(json!({ "ok": true, "lines": lines }))
            }

            "listFiles" => {
                let p = Self::parse_platform(&params);
                let id = Self::parse_device_id(&params)?;
                let dir = params["remoteDir"].as_str().unwrap_or("");
                let files = self.core.driver_for(p).list_files(&id, dir)?;
                Ok(json!({ "ok": true, "files": files }))
            }

            "pushFile" => {
                let p = Self::parse_platform(&params);
                let id = Self::parse_device_id(&params)?;
                let local = normalize_local_path(params["localPath"].as_str().unwrap_or(""));
                let remote = params["remoteDir"].as_str().unwrap_or("");
                let msg = self.core.driver_for(p).push_file(&id, &local, remote)?;
                Ok(json!({ "ok": true, "message": msg }))
            }

            "pullFile" => {
                let p = Self::parse_platform(&params);
                let id = Self::parse_device_id(&params)?;
                let remote = params["remotePath"].as_str().unwrap_or("");
                let local_dir = params["localDir"]
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
                    .map(normalize_local_path)
                    .unwrap_or_else(|| self.core.shared_dir.to_string_lossy().to_string());
                let saved = self.core.driver_for(p).pull_file(&id, remote, &local_dir)?;
                Ok(json!({ "ok": true, "path": saved }))
            }

            "openSharedFolder" => {
                let target = if params["kind"].as_str() == Some("screenshots") {
                    &self.core.screenshots_dir
                } else {
                    &self.core.shared_dir
                };
                reveal_local_dir(target)?;
                Ok(json!({ "ok": true, "path": target.to_string_lossy() }))
            }

            "setGps" => {
                let p = Self::parse_platform(&params);
                let id = Self::parse_device_id(&params)?;
                let lat = params["lat"].as_f64().unwrap_or(39.9042);
                let lon = params["lon"].as_f64().unwrap_or(116.4074);
                self.core.driver_for(p).set_gps(&id, lat, lon)?;
                Ok(json!({ "ok": true }))
            }

            "shake" => {
                let p = Self::parse_platform(&params);
                let id = Self::parse_device_id(&params)?;
                self.core.driver_for(p).shake(&id)?;
                Ok(json!({ "ok": true }))
            }

            "rotate" => {
                let p = Self::parse_platform(&params);
                let id = Self::parse_device_id(&params)?;
                let landscape = params["landscape"].as_bool().unwrap_or(false);
                self.core.driver_for(p).rotate(&id, landscape)?;
                Ok(json!({ "ok": true }))
            }

            "shell" | "emulator.shell" => {
                let p = Self::parse_platform(&params);
                let id = Self::parse_device_id(&params)?;
                let cmd = params["command"].as_str().unwrap_or("");
                self.core.driver_for(p).shell(&id, cmd)
            }

            // ---- Desktop Keymap, Recorder & Multi-Instance Sync ----
            "getKeymap" => {
                let p = Self::parse_platform(&params);
                let id = params["deviceId"].as_str().unwrap_or("default");
                Ok(json!({ "ok": true, "keymap": self.core.automation.get_keymap(p, id) }))
            }

            "saveKeymap" => {
                let profile: KeymapProfile = serde_json::from_value(params["keymap"].clone())
                    .map_err(|e| RpcErr::new("INVALID_KEYMAP", format!("键位配置格式错误: {e}")))?;
                let saved = self.core.automation.save_keymap(profile);
                Ok(json!({ "ok": true, "keymap": saved }))
            }

            "startRecording" => {
                let p = Self::parse_platform(&params);
                let name = params["name"].as_str().unwrap_or("");
                Ok(self.core.automation.start_recording(p, name))
            }

            "stopRecording" => {
                let script = self.core.automation.stop_recording()?;
                Ok(json!({ "ok": true, "script": script, "scripts": self.core.automation.list_scripts() }))
            }

            "listScripts" => Ok(json!({
                "ok": true,
                "scripts": self.core.automation.list_scripts(),
                "recording": self.core.automation.is_recording(),
                "replayingScriptId": self.core.automation.active_replay_id(),
            })),

            "deleteScript" => {
                let id = params["scriptId"].as_str().unwrap_or("");
                let removed = self.core.automation.delete_script(id);
                Ok(json!({ "ok": removed, "scripts": self.core.automation.list_scripts() }))
            }

            "playScript" | "emulator.play_script" => {
                let p = Self::parse_platform(&params);
                let dev_id = Self::parse_device_id(&params)?;
                let script_id = params["scriptId"].as_str().unwrap_or("");
                let loops = params["loops"].as_u64().unwrap_or(1) as u32;
                let speed = params["speed"].as_f64().unwrap_or(1.0);
                let interval_ms = params["intervalMs"].as_u64().unwrap_or(0);

                let core_ref = Arc::clone(&self.core);
                let dispatch = Arc::new(move |plat: PlatformKind, did: &str, kind: &str, payload: Value| {
                    match kind {
                        "pointer" => {
                            if let Ok(b) = serde_json::from_value::<PointerBatch>(payload) {
                                let _ = core_ref.dispatch_pointer(plat, did, b);
                            }
                        }
                        "wheel" => {
                            if let Ok(w) = serde_json::from_value::<WheelInput>(payload) {
                                let _ = core_ref.dispatch_wheel(plat, did, w);
                            }
                        }
                        "key" => {
                            if let Some(k) = payload["key"].as_str() {
                                let _ = core_ref.dispatch_key(plat, did, k);
                            }
                        }
                        "text" => {
                            if let Some(t) = payload["text"].as_str() {
                                let _ = core_ref.dispatch_text(plat, did, t);
                            }
                        }
                        _ => {}
                    }
                });
                self.core
                    .automation
                    .play_script(script_id, p, &dev_id, loops, speed, interval_ms, dispatch)
            }

            "stopReplay" => {
                self.core.automation.stop_replay();
                Ok(json!({ "ok": true }))
            }

            "setSyncState" => {
                let enabled = params["enabled"].as_bool().unwrap_or(false);
                let master = params.get("master").and_then(|m| {
                    let id = m["deviceId"].as_str()?.trim();
                    if id.is_empty() {
                        return None;
                    }
                    Some((PlatformKind::parse(m["platform"].as_str().unwrap_or("android")), id.to_owned()))
                });
                let targets = params["targets"]
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|t| {
                                let id = t["deviceId"].as_str()?.trim();
                                if id.is_empty() {
                                    return None;
                                }
                                Some((PlatformKind::parse(t["platform"].as_str().unwrap_or("android")), id.to_owned()))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                Ok(json!({
                    "ok": true,
                    "sync": self.core.automation.set_sync_state(enabled, master, targets),
                }))
            }

            "syncStatus" => Ok(json!({ "ok": true, "sync": self.core.automation.sync_status() })),

            _ => Err(RpcErr::new("UNKNOWN_METHOD", format!("不支持的方法: {method}"))),
        }
    }

    fn on_shutdown(&self) {
        self.core.automation.stop_replay();
        self.frame_server.stop();
        self.core.android.shutdown_all();
        self.core.harmony.shutdown_all();
        self.core.ios.shutdown_all();
    }
}

fn main() {
    let data_dir = app_data_dir("mipo-emulator");
    match EmulatorSidecar::new(data_dir) {
        Ok(handler) => serve_stdio(handler),
        Err(err) => {
            eprintln!("mipo-sidecar-emulator startup failed: {} ({})", err.message, err.code);
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpStream;

    #[test]
    fn sidecar_initializes_frame_server_and_validates_token() {
        let dir = tempfile::tempdir().unwrap();
        let sidecar = EmulatorSidecar::new(dir.path().to_path_buf()).unwrap();
        let ctx = RpcContext::new(Box::new(Vec::<u8>::new()));
        let state = sidecar.handle(&ctx, "getState", json!({})).unwrap();
        assert_eq!(state["ok"], true);
        let url = state["frameServerUrl"].as_str().unwrap();
        let token = state["frameToken"].as_str().unwrap();
        assert!(url.starts_with("http://127.0.0.1:"));
        assert_eq!(token.len(), 32);

        // Unauthorized request must get 401
        let port = sidecar.frame_server.port();
        let mut s1 = TcpStream::connect(format!("127.0.0.1:{port}")).unwrap();
        s1.write_all(b"GET /health?token=wrong HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").unwrap();
        let mut resp1 = String::new();
        let _ = s1.read_to_string(&mut resp1);
        assert!(resp1.contains("401 Unauthorized"), "got: {resp1}");

        // Valid token request gets 200 OK
        let mut s2 = TcpStream::connect(format!("127.0.0.1:{port}")).unwrap();
        let req = format!("GET /health?token={token} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
        s2.write_all(req.as_bytes()).unwrap();
        let mut resp2 = String::new();
        let _ = s2.read_to_string(&mut resp2);
        assert!(resp2.contains("200 OK"), "got: {resp2}");

        sidecar.on_shutdown();
    }

    #[test]
    fn automation_keymap_recorder_and_sync_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let sidecar = EmulatorSidecar::new(dir.path().to_path_buf()).unwrap();
        let ctx = RpcContext::new(Box::new(Vec::<u8>::new()));

        let km = sidecar
            .handle(&ctx, "getKeymap", json!({ "platform": "android", "deviceId": "dev1" }))
            .unwrap();
        assert!(km["keymap"]["items"].as_array().unwrap().len() >= 4);

        let _ = sidecar
            .handle(&ctx, "startRecording", json!({ "platform": "android", "name": "每日签到" }))
            .unwrap();
        sidecar.core.automation.record_key("home");
        let rec = sidecar.handle(&ctx, "stopRecording", json!({})).unwrap();
        assert_eq!(rec["script"]["name"], "每日签到");
        assert_eq!(rec["script"]["actions"].as_array().unwrap().len(), 1);

        let sync = sidecar
            .handle(
                &ctx,
                "setSyncState",
                json!({
                    "enabled": true,
                    "master": { "platform": "android", "deviceId": "emu1" },
                    "targets": [
                        { "platform": "android", "deviceId": "emu1" },
                        { "platform": "android", "deviceId": "emu2" },
                        { "platform": "harmonyos", "deviceId": "ohos1" }
                    ]
                }),
            )
            .unwrap();
        assert_eq!(sync["sync"]["enabled"], true);
        let slaves = sidecar
            .core
            .automation
            .slave_targets_for(PlatformKind::Android, "emu1");
        assert_eq!(slaves.len(), 2);

        let (wx, wy, active) = AutomationEngine::wasd_vector(0.2, 0.75, 0.1, true, false, false, true);
        assert!(active);
        assert!(wx > 0.2 && wy < 0.75);

        sidecar.on_shutdown();
    }
}
