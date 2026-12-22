//! HarmonyOS / OpenHarmony DeviceDriver implementation.

pub mod env;
pub mod hdc;

use crate::driver::{
    AppPackageInfo, BootOptions, CreateDeviceSpec, DeviceDriver, DeviceFileEntry, EnvStatus,
    FrameBytes, PlatformKind, PointerBatch, VirtualDevice, WheelInput, hidden_command, norm_to_px,
    wheel_to_swipe_segment,
};
use env::HarmonyConfig;
use mipo_sidecar_rpc::RpcErr;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::{Child, Stdio};
use std::sync::Mutex;

pub struct HarmonyDriver {
    config: Mutex<HarmonyConfig>,
    running: Mutex<HashMap<String, Child>>,
    size_cache: Mutex<HashMap<String, (u32, u32)>>,
}

impl HarmonyDriver {
    pub fn new(config: HarmonyConfig) -> Self {
        Self {
            config: Mutex::new(config),
            running: Mutex::new(HashMap::new()),
            size_cache: Mutex::new(HashMap::new()),
        }
    }

    pub fn update_config(&self, cfg: HarmonyConfig) {
        if let Ok(mut g) = self.config.lock() {
            *g = cfg;
        }
    }

    pub fn config_snapshot(&self) -> HarmonyConfig {
        self.config.lock().map(|g| g.clone()).unwrap_or_default()
    }

    fn require_hdc(&self) -> Result<PathBuf, RpcErr> {
        let cfg = self.config_snapshot();
        env::find_hdc(&cfg).ok_or_else(|| {
            RpcErr::new(
                "HDC_MISSING",
                "未检测到鸿蒙 hdc 工具，请在设置中指定本机鸿蒙工具链路径。",
            )
        })
    }

    fn display_size(&self, id: &str) -> (u32, u32) {
        self.size_cache
            .lock()
            .ok()
            .and_then(|c| c.get(id).copied())
            .unwrap_or((1260, 2720))
    }
}

impl DeviceDriver for HarmonyDriver {
    fn platform(&self) -> PlatformKind {
        PlatformKind::HarmonyOS
    }

    fn probe_environment(&self) -> EnvStatus {
        env::probe_harmony_env(&self.config_snapshot())
    }

    fn list_devices(&self) -> Result<Vec<VirtualDevice>, RpcErr> {
        let cfg = self.config_snapshot();
        let deployed_dir = env::default_deployed_dir(&cfg);
        let deployed = env::scan_deployed_harmony_instances(&deployed_dir);
        let live_targets = env::find_hdc(&cfg)
            .and_then(|p| hdc::list_targets(&p).ok())
            .unwrap_or_default();

        let mut out = Vec::new();
        for (name, _) in deployed {
            let is_running = self
                .running
                .lock()
                .ok()
                .map(|g| g.contains_key(&name))
                .unwrap_or(false);
            let serial = if is_running {
                live_targets.first().cloned().unwrap_or_default()
            } else {
                String::new()
            };
            out.push(VirtualDevice {
                id: name.clone(),
                name,
                platform: "harmonyos".to_owned(),
                kind: "emulator".to_owned(),
                state: if is_running { "running" } else { "stopped" }.to_owned(),
                os_version: "HarmonyOS NEXT".to_owned(),
                abi: crate::driver::recommended_mobile_abi().to_owned(),
                width: 1260,
                height: 2720,
                dpi: 480,
                ram_mb: 4096,
                serial,
                grpc_port: 0,
                console_port: 0,
                render_mode: "embedded".to_owned(),
                acceleration: "鸿蒙模拟器引擎".to_owned(),
                supports_multi_touch: false,
            });
        }

        for target in live_targets {
            let is_remote = target.contains(':');
            out.push(VirtualDevice {
                id: target.clone(),
                name: format!("HarmonyOS ({target})"),
                platform: "harmonyos".to_owned(),
                kind: if is_remote { "emulator" } else { "usb" }.to_owned(),
                state: "running".to_owned(),
                os_version: "HarmonyOS / OpenHarmony".to_owned(),
                abi: "arm64-v8a".to_owned(),
                width: 1260,
                height: 2720,
                dpi: 480,
                ram_mb: 0,
                serial: target,
                grpc_port: 0,
                console_port: 0,
                render_mode: "embedded".to_owned(),
                acceleration: "hdc".to_owned(),
                supports_multi_touch: false,
            });
        }

        Ok(out)
    }

    fn create_device(&self, spec: &CreateDeviceSpec) -> Result<VirtualDevice, RpcErr> {
        let cfg = self.config_snapshot();
        if env::find_deveco_emulator_cli(&cfg).is_none() {
            return Err(RpcErr::new(
                "DEVECO_EMULATOR_MISSING",
                "请先就绪本地鸿蒙模拟器引擎与系统镜像，随后即可在此一键创建与启动。",
            ));
        }
        let deployed = env::default_deployed_dir(&cfg);
        let dir = deployed.join(spec.name.trim());
        std::fs::create_dir_all(&dir)
            .map_err(|e| RpcErr::new("FS_ERROR", format!("创建鸿蒙实例目录失败: {e}")))?;
        Ok(VirtualDevice {
            id: spec.name.trim().to_owned(),
            name: spec.name.trim().to_owned(),
            platform: "harmonyos".to_owned(),
            kind: "emulator".to_owned(),
            state: "stopped".to_owned(),
            os_version: "HarmonyOS NEXT".to_owned(),
            abi: crate::driver::recommended_mobile_abi().to_owned(),
            width: spec.width.max(1080),
            height: spec.height.max(2340),
            dpi: spec.dpi.max(420),
            ram_mb: spec.ram_mb.max(4096),
            serial: String::new(),
            grpc_port: 0,
            console_port: 0,
            render_mode: "embedded".to_owned(),
            acceleration: "DevEco Emulator".to_owned(),
            supports_multi_touch: false,
        })
    }

    fn delete_device(&self, id: &str) -> Result<(), RpcErr> {
        let _ = self.stop_device(id);
        let deployed = env::default_deployed_dir(&self.config_snapshot()).join(id);
        if deployed.is_dir() {
            std::fs::remove_dir_all(&deployed)
                .map_err(|e| RpcErr::new("FS_ERROR", format!("删除鸿蒙设备目录失败: {e}")))?;
        }
        Ok(())
    }

    fn clone_device(&self, id: &str, new_name: &str) -> Result<VirtualDevice, RpcErr> {
        let _ = (id, new_name);
        Err(RpcErr::new(
            "UNSUPPORTED",
            "鸿蒙模拟器暂不支持直接克隆实例，请新建实例使用。",
        ))
    }

    fn start_device(&self, id: &str, _opts: &BootOptions) -> Result<VirtualDevice, RpcErr> {
        let cfg = self.config_snapshot();
        let cli = env::find_deveco_emulator_cli(&cfg).ok_or_else(|| {
            RpcErr::new(
                "DEVECO_EMULATOR_MISSING",
                "未找到鸿蒙模拟器引擎 CLI，请先安装并在设置中指定路径。",
            )
        })?;
        let deployed = env::default_deployed_dir(&cfg);
        let mut cmd = hidden_command(&cli.to_string_lossy());
        cmd.args(["-hvd", id, "-path", &deployed.to_string_lossy()]);
        if !cfg.image_root.trim().is_empty() {
            cmd.args(["-imageRoot", cfg.image_root.trim()]);
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let child = cmd
            .spawn()
            .map_err(|e| RpcErr::new("HARMONY_START_FAILED", format!("启动鸿蒙模拟器失败: {e}")))?;
        if let Ok(mut guard) = self.running.lock() {
            guard.insert(id.to_owned(), child);
        }
        Ok(VirtualDevice {
            id: id.to_owned(),
            name: id.to_owned(),
            platform: "harmonyos".to_owned(),
            kind: "emulator".to_owned(),
            state: "booting".to_owned(),
            os_version: "HarmonyOS NEXT".to_owned(),
            abi: crate::driver::recommended_mobile_abi().to_owned(),
            width: 1260,
            height: 2720,
            dpi: 480,
            ram_mb: 4096,
            serial: String::new(),
            grpc_port: 0,
            console_port: 0,
            render_mode: "native_window".to_owned(),
            acceleration: "DevEco Emulator".to_owned(),
            supports_multi_touch: false,
        })
    }

    fn stop_device(&self, id: &str) -> Result<(), RpcErr> {
        if let Ok(mut guard) = self.running.lock()
            && let Some(mut ch) = guard.remove(id)
        {
            let _ = ch.kill();
            let _ = ch.wait();
        }
        Ok(())
    }

    fn reboot_device(&self, id: &str) -> Result<(), RpcErr> {
        let hdc_bin = self.require_hdc()?;
        let _ = crate::driver::run_hidden_output(
            &hdc_bin.to_string_lossy(),
            &["-t", id, "target", "boot"],
            &[],
            None,
        )?;
        Ok(())
    }

    fn capture_frame(&self, id: &str) -> Result<FrameBytes, RpcErr> {
        let hdc_bin = self.require_hdc()?;
        let frame = hdc::hdc_capture_frame(&hdc_bin, id)?;
        if let Ok(mut cache) = self.size_cache.lock() {
            cache.insert(id.to_owned(), (frame.width, frame.height));
        }
        Ok(frame)
    }

    fn send_pointer(&self, id: &str, batch: &PointerBatch) -> Result<(), RpcErr> {
        let hdc_bin = self.require_hdc()?;
        let (w, h) = self.display_size(id);
        let Some(p0) = batch.pointers.first() else {
            return Ok(());
        };
        let (x1, y1) = norm_to_px(p0.nx, p0.ny, w, h);
        match batch.action.as_str() {
            "tap" => hdc::hdc_click(&hdc_bin, id, x1, y1),
            "double_tap" => hdc::hdc_double_click(&hdc_bin, id, x1, y1),
            "long_press" => hdc::hdc_long_click(&hdc_bin, id, x1, y1),
            "swipe" => {
                let (x2, y2) = norm_to_px(
                    batch.end_nx.unwrap_or(p0.nx),
                    batch.end_ny.unwrap_or(p0.ny),
                    w,
                    h,
                );
                hdc::hdc_swipe(&hdc_bin, id, x1, y1, x2, y2, 1800)
            }
            _ => Ok(()),
        }
    }

    fn send_wheel(&self, id: &str, input: &WheelInput) -> Result<(), RpcErr> {
        let hdc_bin = self.require_hdc()?;
        let (w, h) = self.display_size(id);
        let (sx, sy, ex, ey, _) = wheel_to_swipe_segment(input);
        let (x1, y1) = norm_to_px(sx, sy, w, h);
        let (x2, y2) = norm_to_px(ex, ey, w, h);
        hdc::hdc_swipe(&hdc_bin, id, x1, y1, x2, y2, 2400)
    }

    fn send_key(&self, id: &str, key: &str) -> Result<(), RpcErr> {
        let hdc_bin = self.require_hdc()?;
        hdc::hdc_keyevent(&hdc_bin, id, key)
    }

    fn input_text(&self, id: &str, text: &str) -> Result<(), RpcErr> {
        let hdc_bin = self.require_hdc()?;
        let (w, h) = self.display_size(id);
        hdc::hdc_input_text(&hdc_bin, id, (w / 2) as i32, (h / 2) as i32, text)
    }

    fn install_package(&self, id: &str, pkg_path: &str) -> Result<Value, RpcErr> {
        let hdc_bin = self.require_hdc()?;
        hdc::hdc_install_hap(&hdc_bin, id, pkg_path)
    }

    fn list_packages(&self, id: &str) -> Result<Vec<AppPackageInfo>, RpcErr> {
        let hdc_bin = self.require_hdc()?;
        hdc::hdc_list_packages(&hdc_bin, id)
    }

    fn launch_package(&self, id: &str, package_id: &str) -> Result<(), RpcErr> {
        let hdc_bin = self.require_hdc()?;
        hdc::hdc_launch_bundle(&hdc_bin, id, package_id)
    }

    fn uninstall_package(&self, id: &str, package_id: &str) -> Result<(), RpcErr> {
        let hdc_bin = self.require_hdc()?;
        hdc::hdc_uninstall_bundle(&hdc_bin, id, package_id)
    }

    fn dump_ui_tree(&self, id: &str) -> Result<Value, RpcErr> {
        let hdc_bin = self.require_hdc()?;
        hdc::hdc_dump_layout(&hdc_bin, id)
    }

    fn read_logs(&self, id: &str, filter: &str, max_lines: usize) -> Result<Vec<String>, RpcErr> {
        let hdc_bin = self.require_hdc()?;
        hdc::hdc_read_hilog(&hdc_bin, id, filter, max_lines)
    }

    fn list_files(&self, id: &str, remote_dir: &str) -> Result<Vec<DeviceFileEntry>, RpcErr> {
        let hdc_bin = self.require_hdc()?;
        hdc::hdc_list_files(&hdc_bin, id, remote_dir)
    }

    fn push_file(&self, id: &str, local_path: &str, remote_dir: &str) -> Result<String, RpcErr> {
        let hdc_bin = self.require_hdc()?;
        hdc::hdc_send_file(&hdc_bin, id, local_path, remote_dir)
    }

    fn pull_file(&self, id: &str, remote_path: &str, local_dir: &str) -> Result<String, RpcErr> {
        let hdc_bin = self.require_hdc()?;
        hdc::hdc_recv_file(&hdc_bin, id, remote_path, local_dir)
    }

    fn set_gps(&self, _id: &str, _lat: f64, _lon: f64) -> Result<(), RpcErr> {
        Err(RpcErr::new("UNSUPPORTED", "请在鸿蒙模拟器的虚拟传感器面板设置 GPS 坐标"))
    }

    fn shake(&self, _id: &str) -> Result<(), RpcErr> {
        Ok(())
    }

    fn rotate(&self, id: &str, landscape: bool) -> Result<(), RpcErr> {
        let hdc_bin = self.require_hdc()?;
        let mode = if landscape { "1" } else { "0" };
        let _ = hdc::hdc_shell(&hdc_bin, id, &format!("param set const.window.orientation {mode}"));
        Ok(())
    }

    fn shell(&self, id: &str, command: &str) -> Result<Value, RpcErr> {
        let hdc_bin = self.require_hdc()?;
        let out = hdc::hdc_shell(&hdc_bin, id, command)?;
        Ok(json!({ "ok": true, "stdout": out }))
    }

    fn shutdown_all(&self) {
        if let Ok(mut guard) = self.running.lock() {
            for (_, mut ch) in guard.drain() {
                let _ = ch.kill();
                let _ = ch.wait();
            }
        }
    }
}
