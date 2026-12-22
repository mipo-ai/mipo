//! Android ADB command wrapper supporting embedded emulators, physical USB phones,
//! wireless ADB debugging, and Docker `redroid` containers.

use crate::driver::{AppPackageInfo, DeviceFileEntry, FrameBytes, extract_zip_archive, run_hidden_output};
use base64::Engine;
use mipo_sidecar_rpc::RpcErr;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct AdbDeviceEntry {
    pub serial: String,
    pub state: String,
    pub model: String,
}

pub fn list_adb_devices(adb_path: &Path) -> Result<Vec<AdbDeviceEntry>, RpcErr> {
    let out = run_hidden_output(&adb_path.to_string_lossy(), &["devices", "-l"], &[], None)?;
    if !out.status.success() {
        return Err(RpcErr::new(
            "ADB_FAILED",
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ));
    }
    Ok(parse_adb_devices_output(&String::from_utf8_lossy(&out.stdout)))
}

pub fn parse_adb_devices_output(raw: &str) -> Vec<AdbDeviceEntry> {
    let mut devices = Vec::new();
    for line in raw.lines().skip(1) {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('*') {
            continue;
        }
        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        if parts.len() < 2 {
            continue;
        }
        let serial = parts[0].to_owned();
        let state = parts[1].to_owned();
        let mut model = String::new();
        for tok in &parts[2..] {
            if let Some(m) = tok.strip_prefix("model:") {
                model = m.replace('_', " ");
            }
        }
        devices.push(AdbDeviceEntry {
            serial,
            state,
            model,
        });
    }
    devices
}

pub fn adb_connect(adb_path: &Path, endpoint: &str) -> Result<String, RpcErr> {
    let ep = endpoint.trim();
    if ep.is_empty() {
        return Err(RpcErr::new("INVALID_ENDPOINT", "请输入 ADB 地址（如 127.0.0.1:5555）"));
    }
    let out = run_hidden_output(&adb_path.to_string_lossy(), &["connect", ep], &[], None)?;
    let msg = format!(
        "{} {}",
        String::from_utf8_lossy(&out.stdout).trim(),
        String::from_utf8_lossy(&out.stderr).trim()
    )
    .trim()
    .to_owned();
    if !out.status.success() || msg.to_ascii_lowercase().contains("unable to connect") || msg.to_ascii_lowercase().contains("failed") {
        return Err(RpcErr::new("ADB_CONNECT_FAILED", msg));
    }
    Ok(msg)
}

pub fn adb_disconnect(adb_path: &Path, endpoint: &str) -> Result<(), RpcErr> {
    let _ = run_hidden_output(&adb_path.to_string_lossy(), &["disconnect", endpoint.trim()], &[], None)?;
    Ok(())
}

pub fn adb_shell(adb_path: &Path, serial: &str, args: &[&str]) -> Result<String, RpcErr> {
    let mut full = vec!["-s", serial, "shell"];
    full.extend_from_slice(args);
    let out = run_hidden_output(&adb_path.to_string_lossy(), &full, &[], None)?;
    if !out.status.success() {
        return Err(RpcErr::new(
            "ADB_SHELL_FAILED",
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

pub fn adb_query_display_size(adb_path: &Path, serial: &str) -> (u32, u32) {
    if let Ok(out) = adb_shell(adb_path, serial, &["wm", "size"]) {
        for line in out.lines().rev() {
            if let Some((_, dims)) = line.rsplit_once(':')
                && let Some((w, h)) = dims.trim().split_once('x')
                && let (Ok(wi), Ok(hi)) = (w.trim().parse::<u32>(), h.trim().parse::<u32>())
                && wi > 0
                && hi > 0
            {
                return (wi, hi);
            }
        }
    }
    (1080, 2400)
}

pub fn adb_screencap(adb_path: &Path, serial: &str, width: u32, height: u32) -> Result<FrameBytes, RpcErr> {
    let out = run_hidden_output(
        &adb_path.to_string_lossy(),
        &["-s", serial, "exec-out", "screencap", "-p"],
        &[],
        None,
    )?;
    if !out.status.success() || out.stdout.len() < 8 {
        return Err(RpcErr::new(
            "ADB_SCREENCAP_FAILED",
            format!("ADB 截屏失败: {}", String::from_utf8_lossy(&out.stderr).trim()),
        ));
    }
    let (w, h) = parse_png_dimensions(&out.stdout).unwrap_or((width, height));
    Ok(FrameBytes {
        mime: "image/png",
        data: out.stdout,
        width: w,
        height: h,
    })
}

pub fn parse_png_dimensions(png: &[u8]) -> Option<(u32, u32)> {
    if png.len() >= 24 && &png[0..8] == b"\x89PNG\r\n\x1a\n" {
        let w = u32::from_be_bytes([png[16], png[17], png[18], png[19]]);
        let h = u32::from_be_bytes([png[20], png[21], png[22], png[23]]);
        if w > 0 && h > 0 {
            return Some((w, h));
        }
    }
    None
}

pub fn adb_tap(adb_path: &Path, serial: &str, x: i32, y: i32) -> Result<(), RpcErr> {
    let xs = x.to_string();
    let ys = y.to_string();
    let _ = adb_shell(adb_path, serial, &["input", "tap", &xs, &ys])?;
    Ok(())
}

pub fn adb_swipe(adb_path: &Path, serial: &str, x1: i32, y1: i32, x2: i32, y2: i32, dur_ms: u32) -> Result<(), RpcErr> {
    let x1s = x1.to_string();
    let y1s = y1.to_string();
    let x2s = x2.to_string();
    let y2s = y2.to_string();
    let ds = dur_ms.max(40).to_string();
    let _ = adb_shell(adb_path, serial, &["input", "swipe", &x1s, &y1s, &x2s, &y2s, &ds])?;
    Ok(())
}

pub fn adb_keyevent(adb_path: &Path, serial: &str, key: &str) -> Result<(), RpcErr> {
    let code = map_android_keycode(key);
    let _ = adb_shell(adb_path, serial, &["input", "keyevent", code])?;
    Ok(())
}

pub fn map_android_keycode(key: &str) -> &'static str {
    match key.trim().to_ascii_lowercase().as_str() {
        "back" | "escape" | "esc" => "4",
        "home" => "3",
        "recents" | "app_switch" | "overview" => "187",
        "power" => "26",
        "volume_up" | "vol_up" => "24",
        "volume_down" | "vol_down" => "25",
        "volume_mute" | "mute" => "164",
        "enter" | "return" => "66",
        "backspace" | "del" => "67",
        "tab" => "61",
        "space" => "62",
        "up" | "arrowup" => "19",
        "down" | "arrowdown" => "20",
        "left" | "arrowleft" => "21",
        "right" | "arrowright" => "22",
        "menu" => "82",
        "camera" => "27",
        "paste" => "279",
        _ => "66",
    }
}

/// Supports both pure ASCII fast-path and Chinese/Unicode clipboard+paste injection!
pub fn adb_input_text(adb_path: &Path, serial: &str, text: &str) -> Result<(), RpcErr> {
    if text.is_empty() {
        return Ok(());
    }
    if text.is_ascii() && !text.contains('\'') && !text.contains('"') && !text.contains('\\') {
        let escaped = text.replace(' ', "%s");
        let _ = adb_shell(adb_path, serial, &["input", "text", &escaped])?;
        return Ok(());
    }
    // Unicode / Chinese text bridge:
    // 1) Try ADBKeyboard broadcast if installed (instant UTF-8 input)
    let b64 = base64::engine::general_purpose::STANDARD.encode(text.as_bytes());
    let _ = adb_shell(
        adb_path,
        serial,
        &[
            "am",
            "broadcast",
            "-a",
            "ADB_INPUT_B64",
            "--es",
            "msg",
            &b64,
        ],
    );
    // 2) Also set Android system clipboard via `cmd clipboard` / `service call` fallback + KEYCODE_PASTE (279)
    let safe_single = text.replace('\'', "'\\''");
    let clip_cmd = format!("cmd clipboard set-text '{safe_single}' 2>/dev/null || true");
    let _ = adb_shell(adb_path, serial, &["sh", "-c", &clip_cmd]);
    let _ = adb_shell(adb_path, serial, &["input", "keyevent", "279"]);
    Ok(())
}

pub fn adb_install_package(adb_path: &Path, serial: &str, pkg_path: &str) -> Result<Value, RpcErr> {
    let path = PathBuf::from(pkg_path);
    if !path.is_file() {
        return Err(RpcErr::new("FILE_NOT_FOUND", format!("安装包不存在: {pkg_path}")));
    }
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    if ext == "xapk" || ext == "apks" {
        let tmp_dir = std::env::temp_dir().join(format!("mipo-xapk-{}", uuid::Uuid::new_v4().simple()));
        extract_zip_archive(&path, &tmp_dir)?;
        let mut apks: Vec<String> = Vec::new();
        collect_apks(&tmp_dir, &mut apks);
        if apks.is_empty() {
            let _ = fs::remove_dir_all(&tmp_dir);
            return Err(RpcErr::new("NO_APK_IN_ARCHIVE", "XAPK/APKS 压缩包内未找到 .apk 文件"));
        }
        let mut args: Vec<String> = vec![
            "-s".to_owned(),
            serial.to_owned(),
            "install-multiple".to_owned(),
            "-r".to_owned(),
            "-d".to_owned(),
        ];
        args.extend(apks);
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let out = run_hidden_output(&adb_path.to_string_lossy(), &arg_refs, &[], None)?;
        let _ = fs::remove_dir_all(&tmp_dir);
        if !out.status.success() {
            return Err(RpcErr::new(
                "ADB_INSTALL_FAILED",
                format!(
                    "{} {}",
                    String::from_utf8_lossy(&out.stdout).trim(),
                    String::from_utf8_lossy(&out.stderr).trim()
                ),
            ));
        }
        return Ok(json!({ "ok": true, "output": String::from_utf8_lossy(&out.stdout).trim() }));
    }

    let out = run_hidden_output(
        &adb_path.to_string_lossy(),
        &["-s", serial, "install", "-r", "-d", pkg_path],
        &[],
        None,
    )?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
    if !out.status.success() || !stdout.contains("Success") {
        return Err(RpcErr::new("ADB_INSTALL_FAILED", format!("{stdout} {stderr}").trim()));
    }
    Ok(json!({ "ok": true, "output": stdout }))
}

fn collect_apks(dir: &Path, out: &mut Vec<String>) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_apks(&p, out);
        } else if p
            .extension()
            .and_then(|s| s.to_str())
            .map(|e| e.eq_ignore_ascii_case("apk"))
            .unwrap_or(false)
        {
            out.push(p.to_string_lossy().to_string());
        }
    }
}

pub fn adb_list_packages(adb_path: &Path, serial: &str) -> Result<Vec<AppPackageInfo>, RpcErr> {
    let out = adb_shell(adb_path, serial, &["pm", "list", "packages", "-3"])?;
    let mut list = Vec::new();
    for line in out.lines() {
        if let Some(pkg) = line.trim().strip_prefix("package:") {
            let p = pkg.trim();
            if !p.is_empty() {
                list.push(AppPackageInfo {
                    package_id: p.to_owned(),
                    label: p.rsplit('.').next().unwrap_or(p).to_owned(),
                    system: false,
                });
            }
        }
    }
    list.sort_by(|a, b| a.package_id.cmp(&b.package_id));
    Ok(list)
}

pub fn adb_launch_package(adb_path: &Path, serial: &str, package_id: &str) -> Result<(), RpcErr> {
    let _ = adb_shell(
        adb_path,
        serial,
        &["monkey", "-p", package_id.trim(), "-c", "android.intent.category.LAUNCHER", "1"],
    )?;
    Ok(())
}

pub fn adb_uninstall_package(adb_path: &Path, serial: &str, package_id: &str) -> Result<(), RpcErr> {
    let out = run_hidden_output(
        &adb_path.to_string_lossy(),
        &["-s", serial, "uninstall", package_id.trim()],
        &[],
        None,
    )?;
    if !out.status.success() {
        return Err(RpcErr::new(
            "ADB_UNINSTALL_FAILED",
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ));
    }
    Ok(())
}

pub fn adb_dump_ui_tree(adb_path: &Path, serial: &str) -> Result<Value, RpcErr> {
    let xml = adb_shell(
        adb_path,
        serial,
        &[
            "sh",
            "-c",
            "uiautomator dump /sdcard/.mipo_ui.xml >/dev/null 2>&1 && cat /sdcard/.mipo_ui.xml",
        ],
    )?;
    Ok(json!({ "ok": true, "format": "uiautomator_xml", "xml": xml }))
}

pub fn adb_read_logs(adb_path: &Path, serial: &str, filter: &str, max_lines: usize) -> Result<Vec<String>, RpcErr> {
    let limit = max_lines.clamp(20, 1000).to_string();
    let out = run_hidden_output(
        &adb_path.to_string_lossy(),
        &["-s", serial, "logcat", "-d", "-t", &limit],
        &[],
        None,
    )?;
    let kw = filter.trim().to_ascii_lowercase();
    let lines: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|l| kw.is_empty() || l.to_ascii_lowercase().contains(&kw))
        .map(str::to_owned)
        .collect();
    Ok(lines)
}

pub fn adb_list_files(adb_path: &Path, serial: &str, remote_dir: &str) -> Result<Vec<DeviceFileEntry>, RpcErr> {
    let dir = if remote_dir.trim().is_empty() {
        "/sdcard/Download"
    } else {
        remote_dir.trim()
    };
    let out = adb_shell(adb_path, serial, &["ls", "-la", dir])?;
    let mut entries = Vec::new();
    for line in out.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with("total") {
            continue;
        }
        let parts: Vec<&str> = t.split_whitespace().collect();
        if parts.len() < 8 {
            continue;
        }
        let perms = parts[0];
        let is_dir = perms.starts_with('d');
        let size = parts[4].parse::<u64>().unwrap_or(0);
        let name = parts[7..].join(" ");
        if name == "." || name == ".." {
            continue;
        }
        let full = format!("{}/{}", dir.trim_end_matches('/'), name);
        entries.push(DeviceFileEntry {
            name,
            path: full,
            is_dir,
            size,
        });
    }
    Ok(entries)
}

pub fn adb_push_file(adb_path: &Path, serial: &str, local_path: &str, remote_dir: &str) -> Result<String, RpcErr> {
    let target = if remote_dir.trim().is_empty() {
        "/sdcard/Download/"
    } else {
        remote_dir.trim()
    };
    let out = run_hidden_output(
        &adb_path.to_string_lossy(),
        &["-s", serial, "push", local_path, target],
        &[],
        None,
    )?;
    if !out.status.success() {
        return Err(RpcErr::new(
            "ADB_PUSH_FAILED",
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ));
    }
    Ok(format!("已推送到 {target}"))
}

pub fn adb_pull_file(adb_path: &Path, serial: &str, remote_path: &str, local_dir: &str) -> Result<String, RpcErr> {
    let _ = fs::create_dir_all(local_dir);
    let out = run_hidden_output(
        &adb_path.to_string_lossy(),
        &["-s", serial, "pull", remote_path, local_dir],
        &[],
        None,
    )?;
    if !out.status.success() {
        return Err(RpcErr::new(
            "ADB_PULL_FAILED",
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ));
    }
    Ok(local_dir.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_adb_devices_l_output() {
        let sample = "\
List of devices attached
emulator-5554          device product:sdk_gphone64_arm64 model:Pixel_9_Pro device:emu64a transport_id:1
192.168.1.55:5555      device product:redroid model:Redroid_14 device:redroid transport_id:2
R3CW123456             unauthorized transport_id:3
";
        let list = parse_adb_devices_output(sample);
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].serial, "emulator-5554");
        assert_eq!(list[0].model, "Pixel 9 Pro");
        assert_eq!(list[1].serial, "192.168.1.55:5555");
        assert_eq!(list[2].state, "unauthorized");
    }

    #[test]
    fn maps_ldplayer_android_keycodes() {
        assert_eq!(map_android_keycode("back"), "4");
        assert_eq!(map_android_keycode("home"), "3");
        assert_eq!(map_android_keycode("recents"), "187");
        assert_eq!(map_android_keycode("volume_up"), "24");
        assert_eq!(map_android_keycode("volume_down"), "25");
    }
}
