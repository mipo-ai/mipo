//! OpenHarmony / HarmonyOS `hdc` command bridge:
//! - `hdc list targets`
//! - `snapshot_display` + `file recv` screenshot capture
//! - `uitest uiInput` (click, doubleClick, longClick, swipe, inputText, keyEvent)
//! - `uitest dumpLayout` for AI UI tree inspection
//! - `.hap` install, `bm dump -a`, `aa start`, `hilog`, `file send/recv`

use crate::driver::{AppPackageInfo, DeviceFileEntry, FrameBytes, run_hidden_output};
use mipo_sidecar_rpc::RpcErr;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

pub fn list_targets(hdc_path: &Path) -> Result<Vec<String>, RpcErr> {
    let out = run_hidden_output(&hdc_path.to_string_lossy(), &["list", "targets"], &[], None)?;
    if !out.status.success() {
        return Err(RpcErr::new(
            "HDC_FAILED",
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ));
    }
    Ok(parse_hdc_targets(&String::from_utf8_lossy(&out.stdout)))
}

pub fn parse_hdc_targets(raw: &str) -> Vec<String> {
    raw.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.eq_ignore_ascii_case("[Empty]"))
        .map(str::to_owned)
        .collect()
}

pub fn hdc_shell(hdc_path: &Path, target: &str, cmd: &str) -> Result<String, RpcErr> {
    let out = run_hidden_output(
        &hdc_path.to_string_lossy(),
        &["-t", target, "shell", cmd],
        &[],
        None,
    )?;
    if !out.status.success() {
        return Err(RpcErr::new(
            "HDC_SHELL_FAILED",
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

pub fn hdc_capture_frame(hdc_path: &Path, target: &str) -> Result<FrameBytes, RpcErr> {
    let remote = "/data/local/tmp/mipo_screen.jpeg";
    let _ = hdc_shell(hdc_path, target, &format!("snapshot_display -f {remote}"))?;
    let local = std::env::temp_dir().join(format!(
        "mipo-ohos-{}.jpeg",
        target.replace([':', '/', '\\'], "_")
    ));
    let out = run_hidden_output(
        &hdc_path.to_string_lossy(),
        &["-t", target, "file", "recv", remote, &local.to_string_lossy()],
        &[],
        None,
    )?;
    if !out.status.success() || !local.is_file() {
        return Err(RpcErr::new(
            "HDC_CAPTURE_FAILED",
            format!("鸿蒙截屏拉取失败: {}", String::from_utf8_lossy(&out.stderr).trim()),
        ));
    }
    let data = fs::read(&local).map_err(|e| RpcErr::new("FS_ERROR", e.to_string()))?;
    let _ = fs::remove_file(&local);
    let (w, h) = parse_jpeg_dimensions(&data).unwrap_or((1260, 2720));
    Ok(FrameBytes {
        mime: "image/jpeg",
        data,
        width: w,
        height: h,
    })
}

pub fn parse_jpeg_dimensions(data: &[u8]) -> Option<(u32, u32)> {
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 {
        return None;
    }
    let mut i = 2usize;
    while i + 9 < data.len() {
        if data[i] != 0xFF {
            i += 1;
            continue;
        }
        let marker = data[i + 1];
        i += 2;
        if marker == 0xD9 || marker == 0xDA {
            break;
        }
        if i + 2 > data.len() {
            break;
        }
        let seg_len = u16::from_be_bytes([data[i], data[i + 1]]) as usize;
        if matches!(marker, 0xC0 | 0xC1 | 0xC2) && i + 7 < data.len() {
            let h = u16::from_be_bytes([data[i + 3], data[i + 4]]) as u32;
            let w = u16::from_be_bytes([data[i + 5], data[i + 6]]) as u32;
            if w > 0 && h > 0 {
                return Some((w, h));
            }
        }
        if seg_len < 2 {
            break;
        }
        i += seg_len;
    }
    None
}

pub fn hdc_click(hdc_path: &Path, target: &str, x: i32, y: i32) -> Result<(), RpcErr> {
    let _ = hdc_shell(hdc_path, target, &format!("uitest uiInput click {x} {y}"))?;
    Ok(())
}

pub fn hdc_double_click(hdc_path: &Path, target: &str, x: i32, y: i32) -> Result<(), RpcErr> {
    let _ = hdc_shell(hdc_path, target, &format!("uitest uiInput doubleClick {x} {y}"))?;
    Ok(())
}

pub fn hdc_long_click(hdc_path: &Path, target: &str, x: i32, y: i32) -> Result<(), RpcErr> {
    let _ = hdc_shell(hdc_path, target, &format!("uitest uiInput longClick {x} {y}"))?;
    Ok(())
}

pub fn hdc_swipe(
    hdc_path: &Path,
    target: &str,
    x1: i32,
    y1: i32,
    x2: i32,
    y2: i32,
    velocity: u32,
) -> Result<(), RpcErr> {
    let vel = velocity.clamp(200, 15_000);
    let _ = hdc_shell(
        hdc_path,
        target,
        &format!("uitest uiInput swipe {x1} {y1} {x2} {y2} {vel}"),
    )?;
    Ok(())
}

pub fn map_harmony_key(key: &str) -> &'static str {
    match key.trim().to_ascii_lowercase().as_str() {
        "back" | "escape" | "esc" => "Back",
        "home" => "Home",
        "power" => "Power",
        "recents" | "overview" => "2078",
        "volume_up" | "vol_up" => "16",
        "volume_down" | "vol_down" => "17",
        "enter" | "return" => "2054",
        "backspace" | "del" => "2055",
        _ => "Home",
    }
}

pub fn hdc_keyevent(hdc_path: &Path, target: &str, key: &str) -> Result<(), RpcErr> {
    let mapped = map_harmony_key(key);
    let _ = hdc_shell(hdc_path, target, &format!("uitest uiInput keyEvent {mapped}"))?;
    Ok(())
}

pub fn hdc_input_text(hdc_path: &Path, target: &str, x: i32, y: i32, text: &str) -> Result<(), RpcErr> {
    let escaped = text.replace('\'', "'\\''");
    let _ = hdc_shell(
        hdc_path,
        target,
        &format!("uitest uiInput inputText {x} {y} '{escaped}'"),
    )?;
    Ok(())
}

pub fn hdc_install_hap(hdc_path: &Path, target: &str, pkg_path: &str) -> Result<Value, RpcErr> {
    let out = run_hidden_output(
        &hdc_path.to_string_lossy(),
        &["-t", target, "install", "-r", pkg_path],
        &[],
        None,
    )?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
    if !out.status.success() {
        return Err(RpcErr::new("HDC_INSTALL_FAILED", format!("{stdout} {stderr}").trim()));
    }
    Ok(json!({ "ok": true, "output": stdout }))
}

pub fn hdc_list_packages(hdc_path: &Path, target: &str) -> Result<Vec<AppPackageInfo>, RpcErr> {
    let out = hdc_shell(hdc_path, target, "bm dump -a")?;
    let mut list = Vec::new();
    for line in out.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with("ID:") || t.contains(' ') {
            continue;
        }
        let is_sys = t.starts_with("com.ohos.") || t.starts_with("com.huawei.hmos.");
        list.push(AppPackageInfo {
            package_id: t.to_owned(),
            label: t.rsplit('.').next().unwrap_or(t).to_owned(),
            system: is_sys,
        });
    }
    list.sort_by(|a, b| a.system.cmp(&b.system).then_with(|| a.package_id.cmp(&b.package_id)));
    Ok(list)
}

pub fn hdc_launch_bundle(hdc_path: &Path, target: &str, bundle_name: &str) -> Result<(), RpcErr> {
    let _ = hdc_shell(
        hdc_path,
        target,
        &format!("aa start -a EntryAbility -b {}", bundle_name.trim()),
    )?;
    Ok(())
}

pub fn hdc_uninstall_bundle(hdc_path: &Path, target: &str, bundle_name: &str) -> Result<(), RpcErr> {
    let out = run_hidden_output(
        &hdc_path.to_string_lossy(),
        &["-t", target, "uninstall", bundle_name.trim()],
        &[],
        None,
    )?;
    if !out.status.success() {
        return Err(RpcErr::new(
            "HDC_UNINSTALL_FAILED",
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ));
    }
    Ok(())
}

pub fn hdc_dump_layout(hdc_path: &Path, target: &str) -> Result<Value, RpcErr> {
    let remote = "/data/local/tmp/mipo_layout.json";
    let _ = hdc_shell(hdc_path, target, &format!("uitest dumpLayout -p {remote}"))?;
    let raw = hdc_shell(hdc_path, target, &format!("cat {remote}"))?;
    let parsed: Value = serde_json::from_str(&raw).unwrap_or_else(|_| json!({ "raw": raw }));
    Ok(json!({ "ok": true, "format": "harmony_uitest_json", "tree": parsed }))
}

pub fn hdc_read_hilog(hdc_path: &Path, target: &str, filter: &str, max_lines: usize) -> Result<Vec<String>, RpcErr> {
    let out = hdc_shell(hdc_path, target, "hilog -x")?;
    let kw = filter.trim().to_ascii_lowercase();
    let mut lines: Vec<String> = out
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

pub fn hdc_list_files(hdc_path: &Path, target: &str, remote_dir: &str) -> Result<Vec<DeviceFileEntry>, RpcErr> {
    let dir = if remote_dir.trim().is_empty() {
        "/data/local/tmp"
    } else {
        remote_dir.trim()
    };
    let out = hdc_shell(hdc_path, target, &format!("ls -la {dir}"))?;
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
        let name = parts[7..].join(" ");
        if name == "." || name == ".." {
            continue;
        }
        entries.push(DeviceFileEntry {
            name: name.clone(),
            path: format!("{}/{}", dir.trim_end_matches('/'), name),
            is_dir: parts[0].starts_with('d'),
            size: parts[4].parse::<u64>().unwrap_or(0),
        });
    }
    Ok(entries)
}

pub fn hdc_send_file(hdc_path: &Path, target: &str, local_path: &str, remote_dir: &str) -> Result<String, RpcErr> {
    let dest = if remote_dir.trim().is_empty() {
        "/data/local/tmp/"
    } else {
        remote_dir.trim()
    };
    let out = run_hidden_output(
        &hdc_path.to_string_lossy(),
        &["-t", target, "file", "send", local_path, dest],
        &[],
        None,
    )?;
    if !out.status.success() {
        return Err(RpcErr::new(
            "HDC_SEND_FAILED",
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ));
    }
    Ok(format!("已推送至 {dest}"))
}

pub fn hdc_recv_file(hdc_path: &Path, target: &str, remote_path: &str, local_dir: &str) -> Result<String, RpcErr> {
    let _ = fs::create_dir_all(local_dir);
    let out = run_hidden_output(
        &hdc_path.to_string_lossy(),
        &["-t", target, "file", "recv", remote_path, local_dir],
        &[],
        None,
    )?;
    if !out.status.success() {
        return Err(RpcErr::new(
            "HDC_RECV_FAILED",
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ));
    }
    Ok(local_dir.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hdc_targets_and_keys() {
        let parsed = parse_hdc_targets("127.0.0.1:5555\n  \n[Empty]\n192.168.1.9:8710\n");
        assert_eq!(parsed, vec!["127.0.0.1:5555", "192.168.1.9:8710"]);
        assert_eq!(map_harmony_key("back"), "Back");
        assert_eq!(map_harmony_key("home"), "Home");
        assert_eq!(map_harmony_key("volume_up"), "16");
    }
}
