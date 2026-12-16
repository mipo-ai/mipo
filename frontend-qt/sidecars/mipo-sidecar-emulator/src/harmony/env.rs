//! HarmonyOS / OpenHarmony SDK & DevEco Studio Emulator CLI detection.

use crate::driver::{EnvStatus, home_dir, host_arch_name, host_os_name, recommended_mobile_abi};
use mipo_sidecar_rpc::find_binary;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HarmonyConfig {
    pub hdc_path: String,
    pub emulator_cli_path: String,
    pub image_root: String,
    pub deployed_dir: String,
}

fn exe_suffix(name: &str) -> String {
    #[cfg(windows)]
    {
        format!("{name}.exe")
    }
    #[cfg(not(windows))]
    {
        name.to_owned()
    }
}

pub fn find_hdc(cfg: &HarmonyConfig) -> Option<PathBuf> {
    if !cfg.hdc_path.trim().is_empty() {
        let p = PathBuf::from(cfg.hdc_path.trim());
        if p.is_file() {
            return Some(p);
        }
    }
    if let Ok(sdk) = std::env::var("DEVECO_SDK_HOME") {
        let p = PathBuf::from(&sdk)
            .join("default/openharmony/toolchains")
            .join(exe_suffix("hdc"));
        if p.is_file() {
            return Some(p);
        }
    }
    let home = home_dir();
    let mut dirs: Vec<PathBuf> = Vec::new();
    #[cfg(target_os = "macos")]
    {
        dirs.push(PathBuf::from("/Applications/DevEco-Studio.app/Contents/sdk/default/openharmony/toolchains"));
        dirs.push(home.join("Library/Huawei/Sdk/openharmony/toolchains"));
        dirs.push(home.join("Library/OpenHarmony/Sdk/toolchains"));
    }
    #[cfg(windows)]
    {
        dirs.push(PathBuf::from(r"C:\Program Files\Huawei\DevEco Studio\sdk\default\openharmony\toolchains"));
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            dirs.push(PathBuf::from(&local).join(r"Huawei\Sdk\openharmony\toolchains"));
            dirs.push(PathBuf::from(&local).join(r"OpenHarmony\Sdk\toolchains"));
        }
    }
    #[cfg(target_os = "linux")]
    {
        dirs.push(home.join("OpenHarmony/Sdk/toolchains"));
        dirs.push(PathBuf::from("/opt/openharmony/toolchains"));
    }
    for d in dirs {
        let cand = d.join(exe_suffix("hdc"));
        if cand.is_file() {
            return Some(cand);
        }
    }
    find_binary("hdc", &["/usr/local/bin", "/opt/homebrew/bin"])
}

pub fn find_deveco_emulator_cli(cfg: &HarmonyConfig) -> Option<PathBuf> {
    if !cfg.emulator_cli_path.trim().is_empty() {
        let p = PathBuf::from(cfg.emulator_cli_path.trim());
        if p.is_file() {
            return Some(p);
        }
    }
    let home = home_dir();
    let mut cands: Vec<PathBuf> = Vec::new();
    #[cfg(target_os = "macos")]
    {
        cands.push(PathBuf::from("/Applications/DevEco-Studio.app/Contents/tools/emulator/Emulator"));
        cands.push(home.join("Library/Huawei/Emulator/Emulator"));
    }
    #[cfg(windows)]
    {
        cands.push(PathBuf::from(r"C:\Program Files\Huawei\DevEco Studio\tools\emulator\Emulator.exe"));
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            cands.push(PathBuf::from(&local).join(r"Huawei\Emulator\Emulator.exe"));
        }
    }
    #[cfg(target_os = "linux")]
    {
        cands.push(home.join("OpenHarmony/emulator/Emulator"));
    }
    for c in cands {
        if c.is_file() {
            return Some(c);
        }
    }
    find_binary("Emulator", &[])
}

pub fn default_deployed_dir(cfg: &HarmonyConfig) -> PathBuf {
    if !cfg.deployed_dir.trim().is_empty() {
        return PathBuf::from(cfg.deployed_dir.trim());
    }
    let home = home_dir();
    #[cfg(target_os = "macos")]
    {
        home.join("Library/Huawei/Emulator/deployed")
    }
    #[cfg(windows)]
    {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            PathBuf::from(local).join(r"Huawei\Emulator\deployed")
        } else {
            home.join(r"AppData\Local\Huawei\Emulator\deployed")
        }
    }
    #[cfg(target_os = "linux")]
    {
        home.join(".openharmony/emulator/deployed")
    }
}

pub fn scan_deployed_harmony_instances(deployed_dir: &Path) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(deployed_dir) else {
        return out;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.starts_with('.') {
                out.push((name, p));
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

pub fn probe_harmony_env(cfg: &HarmonyConfig) -> EnvStatus {
    let hdc = find_hdc(cfg);
    let emu_cli = find_deveco_emulator_cli(cfg);
    let deployed = default_deployed_dir(cfg);
    let (virt_name, virt_ok) = crate::android::env::check_host_virtualization();

    let mut missing = Vec::new();
    let mut hints = Vec::new();
    if hdc.is_none() {
        missing.push("鸿蒙 hdc 命令行工具".to_owned());
        hints.push("请配置本机鸿蒙 SDK 或 hdc 工具路径后即可直接使用。".to_owned());
    }
    if emu_cli.is_none() {
        missing.push("鸿蒙模拟器引擎".to_owned());
        if host_os_name() == "linux" {
            hints.push("Linux 平台支持通过 hdc 连接 OpenHarmony 镜像或真机调试。".to_owned());
        } else {
            hints.push("Windows / macOS 可复用本机已安装的鸿蒙模拟器引擎与系统镜像。".to_owned());
        }
    }
    let ready = hdc.is_some();
    EnvStatus {
        platform: "harmonyos".to_owned(),
        host_os: host_os_name().to_owned(),
        host_arch: host_arch_name().to_owned(),
        recommended_abi: recommended_mobile_abi().to_owned(),
        virtualization: virt_name,
        virtualization_ok: virt_ok,
        ready,
        sdk_root: deployed.to_string_lossy().to_string(),
        tool_path: hdc.map(|p| p.to_string_lossy().to_string()).unwrap_or_default(),
        engine_path: emu_cli.map(|p| p.to_string_lossy().to_string()).unwrap_or_default(),
        extra_tool_path: cfg.image_root.clone(),
        installed_images: scan_deployed_harmony_instances(&deployed)
            .into_iter()
            .map(|(n, _)| n)
            .collect(),
        missing_components: missing,
        hints,
        remote_mac_required: false,
    }
}
