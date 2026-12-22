//! Android standalone SDK detection, virtualization check, proxy/mirror management,
//! and zero-Android-Studio setup installer (`cmdline-tools`, `platform-tools`, `emulator`, system images).

use crate::driver::{
    EnvStatus, extract_zip_archive, hidden_command, home_dir, host_arch_name, host_os_name,
    recommended_mobile_abi, run_hidden_output,
};
use mipo_sidecar_rpc::proxy_detect::detect_local_proxy_status;
use mipo_sidecar_rpc::{RpcContext, RpcErr, find_binary};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AndroidSdkConfig {
    pub sdk_root: String,
    pub avd_home: String,
    pub proxy_url: String,
    /// "official" | "tencent" | "bfsu"
    pub mirror: String,
    pub default_api: u32,
}

impl Default for AndroidSdkConfig {
    fn default() -> Self {
        Self {
            sdk_root: String::new(),
            avd_home: String::new(),
            proxy_url: String::new(),
            mirror: "official".to_owned(),
            default_api: 34,
        }
    }
}

pub fn default_mipo_sdk_root(data_dir: &Path) -> PathBuf {
    data_dir.join("android-sdk")
}

pub fn default_avd_home(cfg: &AndroidSdkConfig) -> PathBuf {
    if !cfg.avd_home.trim().is_empty() {
        return PathBuf::from(cfg.avd_home.trim());
    }
    if let Ok(env_avd) = std::env::var("ANDROID_AVD_HOME")
        && !env_avd.trim().is_empty()
    {
        return PathBuf::from(env_avd.trim());
    }
    home_dir().join(".android").join("avd")
}

pub fn candidate_sdk_roots(cfg: &AndroidSdkConfig, data_dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if !cfg.sdk_root.trim().is_empty() {
        out.push(PathBuf::from(cfg.sdk_root.trim()));
    }
    for var in ["ANDROID_HOME", "ANDROID_SDK_ROOT"] {
        if let Ok(v) = std::env::var(var)
            && !v.trim().is_empty()
        {
            out.push(PathBuf::from(v.trim()));
        }
    }
    out.push(default_mipo_sdk_root(data_dir));
    let home = home_dir();
    #[cfg(target_os = "macos")]
    {
        out.push(home.join("Library/Android/sdk"));
    }
    #[cfg(windows)]
    {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            out.push(PathBuf::from(local).join("Android").join("Sdk"));
        }
        out.push(home.join("AppData/Local/Android/Sdk"));
    }
    #[cfg(target_os = "linux")]
    {
        out.push(home.join("Android/Sdk"));
        out.push(PathBuf::from("/opt/android-sdk"));
    }
    out
}

pub fn resolve_sdk_root(cfg: &AndroidSdkConfig, data_dir: &Path) -> PathBuf {
    for cand in candidate_sdk_roots(cfg, data_dir) {
        if cand.join("platform-tools").is_dir()
            || cand.join("emulator").is_dir()
            || cand.join("cmdline-tools").is_dir()
        {
            return cand;
        }
    }
    if !cfg.sdk_root.trim().is_empty() {
        PathBuf::from(cfg.sdk_root.trim())
    } else {
        default_mipo_sdk_root(data_dir)
    }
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

fn script_suffix(name: &str) -> String {
    #[cfg(windows)]
    {
        format!("{name}.bat")
    }
    #[cfg(not(windows))]
    {
        name.to_owned()
    }
}

pub fn find_adb(sdk_root: &Path) -> Option<PathBuf> {
    let direct = sdk_root.join("platform-tools").join(exe_suffix("adb"));
    if direct.is_file() {
        return Some(direct);
    }
    find_binary("adb", &["/usr/local/bin", "/opt/homebrew/bin", "/usr/bin"])
}

pub fn find_emulator_bin(sdk_root: &Path) -> Option<PathBuf> {
    let direct = sdk_root.join("emulator").join(exe_suffix("emulator"));
    if direct.is_file() {
        return Some(direct);
    }
    find_binary("emulator", &[])
}

pub fn find_sdkmanager(sdk_root: &Path) -> Option<PathBuf> {
    let candidates = [
        sdk_root
            .join("cmdline-tools")
            .join("latest")
            .join("bin")
            .join(script_suffix("sdkmanager")),
        sdk_root
            .join("cmdline-tools")
            .join("bin")
            .join(script_suffix("sdkmanager")),
        sdk_root
            .join("tools")
            .join("bin")
            .join(script_suffix("sdkmanager")),
    ];
    for c in candidates {
        if c.is_file() {
            return Some(c);
        }
    }
    find_binary("sdkmanager", &[])
}

#[allow(dead_code)]
pub fn find_avdmanager(sdk_root: &Path) -> Option<PathBuf> {
    let candidates = [
        sdk_root
            .join("cmdline-tools")
            .join("latest")
            .join("bin")
            .join(script_suffix("avdmanager")),
        sdk_root
            .join("cmdline-tools")
            .join("bin")
            .join(script_suffix("avdmanager")),
    ];
    for c in candidates {
        if c.is_file() {
            return Some(c);
        }
    }
    find_binary("avdmanager", &[])
}

pub fn find_java_home(data_dir: &Path) -> Option<PathBuf> {
    if let Ok(jh) = std::env::var("JAVA_HOME")
        && !jh.trim().is_empty()
    {
        let p = PathBuf::from(jh.trim());
        if p.join("bin").join(exe_suffix("java")).is_file() {
            return Some(p);
        }
    }
    // Check MIPO portable JRE
    let portable = data_dir.join("jre");
    if portable.join("bin").join(exe_suffix("java")).is_file() {
        return Some(portable);
    }
    if portable.join("Contents/Home/bin/java").is_file() {
        return Some(portable.join("Contents/Home"));
    }
    // Check Android Studio bundled JBR if present
    #[cfg(target_os = "macos")]
    {
        let studio_jbr = PathBuf::from("/Applications/Android Studio.app/Contents/jbr/Contents/Home");
        if studio_jbr.join("bin/java").is_file() {
            return Some(studio_jbr);
        }
        if let Ok(out) = run_hidden_output("/usr/libexec/java_home", &[], &[], None)
            && out.status.success()
        {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
            let p = PathBuf::from(s);
            if p.join("bin/java").is_file() {
                return Some(p);
            }
        }
    }
    #[cfg(windows)]
    {
        let studio_jbr = PathBuf::from(r"C:\Program Files\Android\Android Studio\jbr");
        if studio_jbr.join("bin\\java.exe").is_file() {
            return Some(studio_jbr);
        }
    }
    if let Some(java_bin) = find_binary("java", &["/opt/homebrew/opt/openjdk/bin", "/usr/bin"])
        && let Some(home) = java_bin.parent().and_then(Path::parent)
    {
        return Some(home.to_path_buf());
    }
    None
}

pub fn scan_installed_system_images(sdk_root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let root = sdk_root.join("system-images");
    let Ok(apis) = fs::read_dir(&root) else {
        return found;
    };
    for api_entry in apis.flatten() {
        let api_name = api_entry.file_name().to_string_lossy().to_string();
        let Ok(variants) = fs::read_dir(api_entry.path()) else {
            continue;
        };
        for var_entry in variants.flatten() {
            let var_name = var_entry.file_name().to_string_lossy().to_string();
            let Ok(abis) = fs::read_dir(var_entry.path()) else {
                continue;
            };
            for abi_entry in abis.flatten() {
                let abi_name = abi_entry.file_name().to_string_lossy().to_string();
                let sys_path = abi_entry.path();
                if sys_path.join("system.img").is_file()
                    || sys_path.join("kernel-ranchu").is_file()
                    || sys_path.join("source.properties").is_file()
                {
                    found.push(format!("system-images;{api_name};{var_name};{abi_name}"));
                }
            }
        }
    }
    found.sort();
    found
}

pub fn check_host_virtualization() -> (String, bool) {
    #[cfg(target_os = "macos")]
    {
        if let Ok(out) = run_hidden_output("/usr/sbin/sysctl", &["-n", "kern.hv_support"], &[], None)
            && out.status.success()
            && String::from_utf8_lossy(&out.stdout).trim() == "1"
        {
            return ("Hypervisor.framework (HVF)".to_owned(), true);
        }
        return ("Hypervisor.framework 未检测到".to_owned(), false);
    }
    #[cfg(target_os = "linux")]
    {
        if Path::new("/dev/kvm").exists() {
            return ("Linux KVM (/dev/kvm)".to_owned(), true);
        }
        return ("未检测到 /dev/kvm（请开启 BIOS 虚拟化并加入 kvm 用户组）".to_owned(), false);
    }
    #[cfg(windows)]
    {
        // Fast check for WHPX / Hyper-V platform
        if let Ok(out) = run_hidden_output(
            "powershell.exe",
            &[
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "(Get-CimInstance Win32_ComputerSystem).HypervisorPresent",
            ],
            &[],
            None,
        ) && out.status.success()
        {
            let txt = String::from_utf8_lossy(&out.stdout).trim().to_ascii_lowercase();
            if txt.contains("true") {
                return ("Windows Hypervisor Platform (WHPX)".to_owned(), true);
            }
        }
        return ("Windows WHPX / AEHD（首次启动时可自动检测）".to_owned(), true);
    }
}

pub fn probe_android_env(cfg: &AndroidSdkConfig, data_dir: &Path) -> EnvStatus {
    let sdk_root = resolve_sdk_root(cfg, data_dir);
    let adb = find_adb(&sdk_root);
    let emu = find_emulator_bin(&sdk_root);
    let sdkmgr = find_sdkmanager(&sdk_root);
    let java = find_java_home(data_dir);
    let images = scan_installed_system_images(&sdk_root);
    let (virt_name, virt_ok) = check_host_virtualization();

    let mut missing = Vec::new();
    let mut hints = Vec::new();
    if adb.is_none() {
        missing.push("platform-tools (adb)".to_owned());
    }
    if emu.is_none() {
        missing.push("Android Emulator 引擎".to_owned());
    }
    if images.is_empty() {
        missing.push(format!(
            "Android 系统镜像 (API {} / {})",
            cfg.default_api,
            recommended_mobile_abi()
        ));
    }
    if sdkmgr.is_none() {
        missing.push("cmdline-tools (sdkmanager)".to_owned());
    }
    if java.is_none() {
        hints.push("未检测到本机 JDK 17+，一键部署时需使用 Java 环境运行 sdkmanager。".to_owned());
    }
    if !virt_ok {
        hints.push(format!("硬件虚拟化未就绪：{virt_name}"));
    }
    if adb.is_some() && emu.is_none() {
        hints.push("已检测到 adb，您可直接连接 USB 真机或局域网/Docker redroid，无需等待模拟器下载。".to_owned());
    }

    let ready = adb.is_some() && emu.is_some() && !images.is_empty();
    EnvStatus {
        platform: "android".to_owned(),
        host_os: host_os_name().to_owned(),
        host_arch: host_arch_name().to_owned(),
        recommended_abi: recommended_mobile_abi().to_owned(),
        virtualization: virt_name,
        virtualization_ok: virt_ok,
        ready,
        sdk_root: sdk_root.to_string_lossy().to_string(),
        tool_path: adb.map(|p| p.to_string_lossy().to_string()).unwrap_or_default(),
        engine_path: emu.map(|p| p.to_string_lossy().to_string()).unwrap_or_default(),
        extra_tool_path: sdkmgr.map(|p| p.to_string_lossy().to_string()).unwrap_or_default(),
        installed_images: images,
        missing_components: missing,
        hints,
        remote_mac_required: false,
    }
}

pub fn cmdline_tools_download_url(mirror: &str) -> String {
    let file = match host_os_name() {
        "macos" => "commandlinetools-mac-11076708_latest.zip",
        "windows" => "commandlinetools-win-11076708_latest.zip",
        _ => "commandlinetools-linux-11076708_latest.zip",
    };
    let base = match mirror.trim().to_ascii_lowercase().as_str() {
        "tencent" => "https://mirrors.cloud.tencent.com/AndroidSDK",
        "bfsu" => "https://mirrors.bfsu.edu.cn/android/repository",
        _ => "https://dl.google.com/android/repository",
    };
    format!("{base}/{file}")
}

fn build_http_client(proxy_url: &str) -> Result<reqwest::blocking::Client, RpcErr> {
    let mut builder = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(600));
    let trimmed = proxy_url.trim();
    if !trimmed.is_empty() {
        let proxy = reqwest::Proxy::all(trimmed)
            .map_err(|e| RpcErr::new("INVALID_PROXY", format!("代理地址无效: {e}")))?;
        builder = builder.proxy(proxy);
    }
    builder
        .build()
        .map_err(|e| RpcErr::new("HTTP_CLIENT_ERR", format!("初始化下载器失败: {e}")))
}

fn effective_proxy_url(cfg: &AndroidSdkConfig) -> String {
    if !cfg.proxy_url.trim().is_empty() {
        return cfg.proxy_url.trim().to_owned();
    }
    let detected = detect_local_proxy_status("127.0.0.1", 0);
    if detected["online"].as_bool().unwrap_or(false) {
        return detected["httpProxy"].as_str().unwrap_or("").to_owned();
    }
    String::new()
}

/// Standalone zero-Android-Studio installer for Android SDK + Emulator + System Image.
pub fn install_standalone_android_sdk(
    ctx: &RpcContext,
    cfg: &AndroidSdkConfig,
    data_dir: &Path,
    api_level: u32,
    variant: &str,
) -> Result<Value, RpcErr> {
    let sdk_root = resolve_sdk_root(cfg, data_dir);
    fs::create_dir_all(&sdk_root)
        .map_err(|e| RpcErr::new("FS_ERROR", format!("无法创建 SDK 目录: {e}")))?;

    let proxy = effective_proxy_url(cfg);
    let abi = recommended_mobile_abi();
    let img_variant = if variant.trim().is_empty() {
        "google_apis"
    } else {
        variant.trim()
    };
    let image_pkg = format!("system-images;android-{api_level};{img_variant};{abi}");

    ctx.notify(
        "task.progress",
        json!({ "stage": "prepare", "percent": 5, "message": format!("目标目录: {}", sdk_root.display()) }),
    );
    ctx.notify(
        "task.log",
        json!({ "line": format!("[Android SDK] 目标目录: {} | 镜像源: {} | 代理: {}", sdk_root.display(), cfg.mirror, if proxy.is_empty() { "直连" } else { &proxy }) }),
    );

    // 1. Download cmdline-tools if missing
    if find_sdkmanager(&sdk_root).is_none() {
        let url = cmdline_tools_download_url(&cfg.mirror);
        ctx.notify(
            "task.progress",
            json!({ "stage": "cmdline-tools", "percent": 12, "message": "正在下载 Android Command-line Tools..." }),
        );
        ctx.notify("task.log", json!({ "line": format!("[下载] {url}") }));

        let client = build_http_client(&proxy)?;
        let mut resp = client
            .get(&url)
            .send()
            .map_err(|e| RpcErr::new("DOWNLOAD_FAILED", format!("下载 cmdline-tools 失败: {e}")))?;
        if !resp.status().is_success() {
            return Err(RpcErr::new(
                "DOWNLOAD_HTTP_ERROR",
                format!("下载 cmdline-tools 返回 HTTP {}", resp.status()),
            ));
        }

        let total = resp.content_length().unwrap_or(150 * 1024 * 1024);
        let zip_path = sdk_root.join(".cmdline-tools.zip");
        let mut file = fs::File::create(&zip_path)
            .map_err(|e| RpcErr::new("FS_ERROR", format!("无法写入安装包: {e}")))?;
        let mut buf = [0u8; 64 * 1024];
        let mut downloaded = 0u64;
        let mut last_pct = 0u64;
        loop {
            let n = resp
                .read(&mut buf)
                .map_err(|e| RpcErr::new("DOWNLOAD_IO", format!("下载中断: {e}")))?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n])
                .map_err(|e| RpcErr::new("FS_ERROR", format!("写入磁盘失败: {e}")))?;
            downloaded += n as u64;
            let pct = 12 + (downloaded * 28 / total.max(1)).min(28);
            if pct > last_pct {
                last_pct = pct;
                ctx.notify(
                    "task.progress",
                    json!({
                        "stage": "cmdline-tools",
                        "percent": pct,
                        "message": format!("正在下载 cmdline-tools ({:.1} MB)...", downloaded as f64 / (1024.0 * 1024.0)),
                    }),
                );
            }
        }
        drop(file);

        ctx.notify(
            "task.progress",
            json!({ "stage": "extract", "percent": 42, "message": "正在解压 cmdline-tools..." }),
        );
        let stage_dir = sdk_root.join(".cmdline-extract");
        let _ = fs::remove_dir_all(&stage_dir);
        extract_zip_archive(&zip_path, &stage_dir)?;
        let _ = fs::remove_file(&zip_path);

        let latest_dir = sdk_root.join("cmdline-tools").join("latest");
        fs::create_dir_all(latest_dir.parent().unwrap())
            .map_err(|e| RpcErr::new("FS_ERROR", format!("创建 cmdline-tools 目录失败: {e}")))?;
        let _ = fs::remove_dir_all(&latest_dir);
        let extracted_inner = stage_dir.join("cmdline-tools");
        if extracted_inner.is_dir() {
            fs::rename(&extracted_inner, &latest_dir)
                .map_err(|e| RpcErr::new("FS_ERROR", format!("移动 cmdline-tools 失败: {e}")))?;
        } else {
            fs::rename(&stage_dir, &latest_dir)
                .map_err(|e| RpcErr::new("FS_ERROR", format!("移动 cmdline-tools 失败: {e}")))?;
        }
        let _ = fs::remove_dir_all(&stage_dir);
    }

    let sdkmgr = find_sdkmanager(&sdk_root)
        .ok_or_else(|| RpcErr::new("SDKMANAGER_MISSING", "解压后未找到 sdkmanager，请检查磁盘权限"))?;
    let java_home = find_java_home(data_dir).ok_or_else(|| {
        RpcErr::new(
            "JAVA_MISSING",
            "本机未检测到 JDK 17+，请安装 OpenJDK 17 或设置 JAVA_HOME 后重试。",
        )
    })?;

    let mut proxy_args: Vec<String> = Vec::new();
    if !proxy.is_empty()
        && let Some((ph, pp, sc)) = mipo_sidecar_rpc::proxy_detect::split_host_port(&proxy)
    {
        let ptype = if sc.starts_with("socks") { "socks" } else { "http" };
        proxy_args.push(format!("--proxy={ptype}"));
        proxy_args.push(format!("--proxy_host={ph}"));
        proxy_args.push(format!("--proxy_port={pp}"));
    }

    // 2. Accept SDK licenses automatically
    ctx.notify(
        "task.progress",
        json!({ "stage": "licenses", "percent": 48, "message": "正在接受 Android SDK 开源协议..." }),
    );
    let sdk_root_str = sdk_root.to_string_lossy().to_string();
    let java_home_str = java_home.to_string_lossy().to_string();

    let mut lic_cmd = hidden_command(&sdkmgr.to_string_lossy());
    lic_cmd
        .arg(format!("--sdk_root={sdk_root_str}"))
        .arg("--licenses")
        .args(&proxy_args)
        .env("JAVA_HOME", &java_home_str)
        .env("ANDROID_HOME", &sdk_root_str)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Ok(mut child) = lic_cmd.spawn() {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(&b"y\n".repeat(32));
        }
        let _ = child.wait();
    }

    // 3. Install platform-tools + emulator + system image
    let packages = [
        ("platform-tools", 62u64, "正在安装 ADB 平台工具 (platform-tools)..."),
        ("emulator", 78u64, "正在安装官方 Android Emulator 引擎..."),
        (image_pkg.as_str(), 96u64, "正在下载 Android 系统镜像（约 1~1.5 GB，请耐心等待）..."),
    ];
    for (pkg, pct, label) in packages {
        ctx.notify(
            "task.progress",
            json!({ "stage": pkg, "percent": pct.saturating_sub(12), "message": label }),
        );
        ctx.notify("task.log", json!({ "line": format!("[sdkmanager] 安装 {pkg}") }));

        let mut cmd = hidden_command(&sdkmgr.to_string_lossy());
        cmd.arg(format!("--sdk_root={sdk_root_str}"))
            .args(&proxy_args)
            .arg("--install")
            .arg(pkg)
            .env("JAVA_HOME", &java_home_str)
            .env("ANDROID_HOME", &sdk_root_str)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = cmd
            .spawn()
            .map_err(|e| RpcErr::new("SDKMANAGER_SPAWN", format!("启动 sdkmanager 失败: {e}")))?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(&b"y\n".repeat(16));
        }
        let out = child
            .wait_with_output()
            .map_err(|e| RpcErr::new("SDKMANAGER_WAIT", format!("等待 sdkmanager 失败: {e}")))?;
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        for line in stdout.lines().chain(stderr.lines()).take(20) {
            if !line.trim().is_empty() {
                ctx.notify("task.log", json!({ "line": line.trim() }));
            }
        }
        if !out.status.success() {
            return Err(RpcErr::new(
                "SDK_INSTALL_FAILED",
                format!("安装 {pkg} 失败: {}", stderr.trim()),
            ));
        }
        ctx.notify(
            "task.progress",
            json!({ "stage": pkg, "percent": pct, "message": format!("已完成 {pkg}") }),
        );
    }

    ctx.notify(
        "task.progress",
        json!({ "stage": "done", "percent": 100, "message": "Android 模拟器引擎与系统镜像安装完成！" }),
    );
    let env = probe_android_env(cfg, data_dir);
    Ok(json!({ "ok": true, "env": env }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_mirror_download_urls() {
        let off = cmdline_tools_download_url("official");
        assert!(off.starts_with("https://dl.google.com/android/repository/commandlinetools-"));
        let tc = cmdline_tools_download_url("tencent");
        assert!(tc.starts_with("https://mirrors.cloud.tencent.com/AndroidSDK/commandlinetools-"));
        let bf = cmdline_tools_download_url("bfsu");
        assert!(bf.starts_with("https://mirrors.bfsu.edu.cn/android/repository/commandlinetools-"));
    }

    #[test]
    fn scans_synthetic_system_image_tree() {
        let dir = tempfile::tempdir().unwrap();
        let img = dir
            .path()
            .join("system-images/android-34/google_apis/arm64-v8a");
        fs::create_dir_all(&img).unwrap();
        fs::write(img.join("system.img"), b"stub").unwrap();
        let found = scan_installed_system_images(dir.path());
        assert_eq!(found, vec!["system-images;android-34;google_apis;arm64-v8a"]);
    }
}
