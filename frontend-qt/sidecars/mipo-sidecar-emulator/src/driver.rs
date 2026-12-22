//! Unified cross-platform mobile device driver abstraction supporting:
//! - Android (AOSP standalone Emulator gRPC + ADB + USB/Wi-Fi/redroid)
//! - HarmonyOS / OpenHarmony (DevEco Emulator / OpenHarmony QEMU + hdc)
//! - iOS (macOS native `xcrun simctl` + Meta `idb`; Windows/Linux via MIPO Remote Mac Bridge)

use mipo_sidecar_rpc::RpcErr;
#[cfg(windows)]
use mipo_sidecar_rpc::hide_console_window;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlatformKind {
    Android,
    #[serde(alias = "harmony")]
    HarmonyOS,
    Ios,
}

impl PlatformKind {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "harmony" | "harmonyos" | "openharmony" | "ohos" => Self::HarmonyOS,
            "ios" | "iphone" | "ipad" => Self::Ios,
            _ => Self::Android,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Android => "android",
            Self::HarmonyOS => "harmonyos",
            Self::Ios => "ios",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvStatus {
    pub platform: String,
    pub host_os: String,
    pub host_arch: String,
    pub recommended_abi: String,
    pub virtualization: String,
    pub virtualization_ok: bool,
    pub ready: bool,
    pub sdk_root: String,
    pub tool_path: String,
    pub engine_path: String,
    pub extra_tool_path: String,
    pub installed_images: Vec<String>,
    pub missing_components: Vec<String>,
    pub hints: Vec<String>,
    pub remote_mac_required: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VirtualDevice {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub kind: String,       // "emulator" | "usb" | "remote_adb" | "simulator" | "remote_mac"
    pub state: String,      // "stopped" | "booting" | "running"
    pub os_version: String,
    pub abi: String,
    pub width: u32,
    pub height: u32,
    pub dpi: u32,
    pub ram_mb: u32,
    pub serial: String,
    pub grpc_port: u16,
    pub console_port: u16,
    pub render_mode: String, // "embedded" | "native_window"
    pub acceleration: String,
    pub supports_multi_touch: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateDeviceSpec {
    pub name: String,
    pub preset: String,
    pub system_image: String,
    pub device_type: String,
    pub runtime_id: String,
    pub width: u32,
    pub height: u32,
    pub dpi: u32,
    pub ram_mb: u32,
    pub disk_mb: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BootOptions {
    pub native_window: bool,
    pub cold_boot: bool,
    pub gpu_mode: String,
    pub snapshot: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TouchPointer {
    pub id: i32,
    /// Normalized coordinate in `[0.0, 1.0]`.
    pub nx: f64,
    /// Normalized coordinate in `[0.0, 1.0]`.
    pub ny: f64,
    /// `> 0` while pressing/moving, `0` on release.
    pub pressure: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PointerBatch {
    pub action: String, // "down" | "move" | "up" | "tap" | "double_tap" | "long_press" | "swipe"
    pub pointers: Vec<TouchPointer>,
    pub end_nx: Option<f64>,
    pub end_ny: Option<f64>,
    pub duration_ms: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WheelInput {
    pub nx: f64,
    pub ny: f64,
    pub delta_x: f64,
    pub delta_y: f64,
    pub pinch: bool,
    pub natural: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrameBytes {
    pub mime: &'static str,
    pub data: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppPackageInfo {
    pub package_id: String,
    pub label: String,
    pub system: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceFileEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
}

pub fn host_os_name() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "macos"
    }
    #[cfg(windows)]
    {
        "windows"
    }
    #[cfg(target_os = "linux")]
    {
        "linux"
    }
}

pub fn host_arch_name() -> &'static str {
    std::env::consts::ARCH
}

pub fn recommended_mobile_abi() -> &'static str {
    match std::env::consts::ARCH {
        "aarch64" => "arm64-v8a",
        _ => "x86_64",
    }
}

pub fn home_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(p) = std::env::var("USERPROFILE")
            && !p.trim().is_empty()
        {
            return PathBuf::from(p);
        }
    }
    if let Ok(p) = std::env::var("HOME")
        && !p.trim().is_empty()
    {
        return PathBuf::from(p);
    }
    std::env::temp_dir()
}

pub fn hidden_command(program: &str) -> Command {
    #[cfg(windows)]
    {
        let low = program.trim().to_ascii_lowercase();
        let mut cmd = if low.ends_with(".cmd") || low.ends_with(".bat") {
            let mut c = Command::new("cmd.exe");
            c.args(["/C", program]);
            c
        } else {
            Command::new(program)
        };
        hide_console_window(&mut cmd);
        cmd
    }
    #[cfg(not(windows))]
    {
        Command::new(program)
    }
}

pub fn run_hidden_output(
    program: &str,
    args: &[&str],
    envs: &[(&str, &str)],
    cwd: Option<&Path>,
) -> Result<Output, RpcErr> {
    let mut cmd = hidden_command(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in envs {
        cmd.env(k, v);
    }
    if let Some(dir) = cwd
        && dir.is_dir()
    {
        cmd.current_dir(dir);
    }
    cmd.output()
        .map_err(|e| RpcErr::new("EXEC_FAILED", format!("执行 {program} 失败: {e}")))
}

pub fn norm_to_px(nx: f64, ny: f64, width: u32, height: u32) -> (i32, i32) {
    let w = width.max(1) as f64;
    let h = height.max(1) as f64;
    let x = (nx.clamp(0.0, 1.0) * (w - 1.0)).round() as i32;
    let y = (ny.clamp(0.0, 1.0) * (h - 1.0)).round() as i32;
    (x, y)
}

/// Convert a wheel scroll delta into a normalized swipe segment centered at `(nx, ny)`.
pub fn wheel_to_swipe_segment(input: &WheelInput) -> (f64, f64, f64, f64, u32) {
    let sign = if input.natural { 1.0 } else { -1.0 };
    let cx = input.nx.clamp(0.1, 0.9);
    let cy = input.ny.clamp(0.1, 0.9);
    let dx = (input.delta_x / 480.0).clamp(-0.32, 0.32) * sign;
    let dy = (input.delta_y / 480.0).clamp(-0.32, 0.32) * sign;
    let start_x = (cx - dx * 0.45).clamp(0.04, 0.96);
    let start_y = (cy - dy * 0.45).clamp(0.04, 0.96);
    let end_x = (cx + dx * 0.55).clamp(0.04, 0.96);
    let end_y = (cy + dy * 0.55).clamp(0.04, 0.96);
    let dist = ((end_x - start_x).hypot(end_y - start_y)).clamp(0.02, 0.6);
    let dur = (70.0 + dist * 220.0).round() as u32;
    (start_x, start_y, end_x, end_y, dur.clamp(65, 220))
}

/// Compute symmetric dual-finger pinch endpoints around `(cx, cy)` given zoom scale delta.
pub fn pinch_endpoints(cx: f64, cy: f64, zoom_in: bool, span: f64) -> [(f64, f64, f64, f64); 2] {
    let c_x = cx.clamp(0.15, 0.85);
    let c_y = cy.clamp(0.15, 0.85);
    let r_near = 0.06;
    let r_far = (0.14 + span.clamp(0.03, 0.22)).clamp(0.12, 0.34);
    let (r0, r1) = if zoom_in { (r_near, r_far) } else { (r_far, r_near) };
    [
        (
            (c_x - r0 * 0.7).clamp(0.03, 0.97),
            (c_y - r0 * 0.7).clamp(0.03, 0.97),
            (c_x - r1 * 0.7).clamp(0.03, 0.97),
            (c_y - r1 * 0.7).clamp(0.03, 0.97),
        ),
        (
            (c_x + r0 * 0.7).clamp(0.03, 0.97),
            (c_y + r0 * 0.7).clamp(0.03, 0.97),
            (c_x + r1 * 0.7).clamp(0.03, 0.97),
            (c_y + r1 * 0.7).clamp(0.03, 0.97),
        ),
    ]
}

/// Extract a `.zip` archive cleanly without adding an external zip crate dependency.
pub fn extract_zip_archive(zip_path: &Path, dest_dir: &Path) -> Result<(), RpcErr> {
    std::fs::create_dir_all(dest_dir)
        .map_err(|e| RpcErr::new("FS_ERROR", format!("无法创建目录: {e}")))?;
    #[cfg(windows)]
    {
        let zp = zip_path.to_string_lossy().replace('\'', "''");
        let dp = dest_dir.to_string_lossy().replace('\'', "''");
        let script = format!("Expand-Archive -LiteralPath '{zp}' -DestinationPath '{dp}' -Force");
        let out = run_hidden_output(
            "powershell.exe",
            &["-NoProfile", "-NonInteractive", "-Command", &script],
            &[],
            None,
        )?;
        if !out.status.success() {
            return Err(RpcErr::new(
                "EXTRACT_FAILED",
                format!(
                    "解压失败: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                ),
            ));
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let out = run_hidden_output(
            "/usr/bin/unzip",
            &[
                "-oq",
                &zip_path.to_string_lossy(),
                "-d",
                &dest_dir.to_string_lossy(),
            ],
            &[],
            None,
        )
        .or_else(|_| {
            run_hidden_output(
                "unzip",
                &[
                    "-oq",
                    &zip_path.to_string_lossy(),
                    "-d",
                    &dest_dir.to_string_lossy(),
                ],
                &[],
                None,
            )
        })?;
        if !out.status.success() {
            return Err(RpcErr::new(
                "EXTRACT_FAILED",
                format!(
                    "解压失败: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                ),
            ));
        }
        Ok(())
    }
}

pub fn reveal_local_dir(path: &Path) -> Result<(), RpcErr> {
    std::fs::create_dir_all(path)
        .map_err(|e| RpcErr::new("FS_ERROR", format!("无法创建目录: {e}")))?;
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("/usr/bin/open").arg(path).spawn();
    }
    #[cfg(windows)]
    {
        let _ = Command::new("explorer.exe").arg(path).spawn();
    }
    #[cfg(target_os = "linux")]
    {
        let _ = Command::new("xdg-open").arg(path).spawn();
    }
    Ok(())
}

pub trait DeviceDriver: Send + Sync {
    #[allow(dead_code)]
    fn platform(&self) -> PlatformKind;
    fn probe_environment(&self) -> EnvStatus;
    fn list_devices(&self) -> Result<Vec<VirtualDevice>, RpcErr>;
    fn create_device(&self, spec: &CreateDeviceSpec) -> Result<VirtualDevice, RpcErr>;
    fn delete_device(&self, id: &str) -> Result<(), RpcErr>;
    fn clone_device(&self, id: &str, new_name: &str) -> Result<VirtualDevice, RpcErr>;
    fn start_device(&self, id: &str, opts: &BootOptions) -> Result<VirtualDevice, RpcErr>;
    fn stop_device(&self, id: &str) -> Result<(), RpcErr>;
    fn reboot_device(&self, id: &str) -> Result<(), RpcErr>;
    fn capture_frame(&self, id: &str) -> Result<FrameBytes, RpcErr>;
    fn send_pointer(&self, id: &str, batch: &PointerBatch) -> Result<(), RpcErr>;
    fn send_wheel(&self, id: &str, input: &WheelInput) -> Result<(), RpcErr>;
    fn send_key(&self, id: &str, key: &str) -> Result<(), RpcErr>;
    fn input_text(&self, id: &str, text: &str) -> Result<(), RpcErr>;
    fn install_package(&self, id: &str, pkg_path: &str) -> Result<Value, RpcErr>;
    fn list_packages(&self, id: &str) -> Result<Vec<AppPackageInfo>, RpcErr>;
    fn launch_package(&self, id: &str, package_id: &str) -> Result<(), RpcErr>;
    fn uninstall_package(&self, id: &str, package_id: &str) -> Result<(), RpcErr>;
    fn dump_ui_tree(&self, id: &str) -> Result<Value, RpcErr>;
    fn read_logs(&self, id: &str, filter: &str, max_lines: usize) -> Result<Vec<String>, RpcErr>;
    fn list_files(&self, id: &str, remote_dir: &str) -> Result<Vec<DeviceFileEntry>, RpcErr>;
    fn push_file(&self, id: &str, local_path: &str, remote_dir: &str) -> Result<String, RpcErr>;
    fn pull_file(&self, id: &str, remote_path: &str, local_dir: &str) -> Result<String, RpcErr>;
    fn set_gps(&self, id: &str, lat: f64, lon: f64) -> Result<(), RpcErr>;
    fn shake(&self, id: &str) -> Result<(), RpcErr>;
    fn rotate(&self, id: &str, landscape: bool) -> Result<(), RpcErr>;
    fn shell(&self, id: &str, command: &str) -> Result<Value, RpcErr>;
    fn shutdown_all(&self);
}
