//! Remote Mac iOS Simulator Bridge for `mipo.emulator`.
//!
//! Enables Windows and Linux MIPO clients to list, boot, stream frames from,
//! and send touch/text/URL/GPS inputs to Xcode iOS Simulators running on any
//! online macOS host signed into the same MIPO account.

use serde_json::{Value, json};
#[cfg(target_os = "macos")]
use base64::Engine;
#[cfg(target_os = "macos")]
use std::io::Write;
#[cfg(target_os = "macos")]
use std::path::PathBuf;
#[cfg(target_os = "macos")]
use std::process::{Command, Stdio};

pub fn dispatch(payload: &Value) -> Value {
    #[cfg(not(target_os = "macos"))]
    {
        let _ = payload;
        json!({
            "ok": false,
            "errorCode": "MACOS_HOST_REQUIRED",
            "message": "目标主机不是 macOS，无法运行 Xcode iOS Simulator；请选择一台在线的 Mac 主机。",
        })
    }

    #[cfg(target_os = "macos")]
    {
        dispatch_macos(payload)
    }
}

#[cfg(target_os = "macos")]
fn find_idb() -> Option<PathBuf> {
    for dir in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"] {
        let p = PathBuf::from(dir).join("idb");
        if p.is_file() {
            return Some(p);
        }
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let cand = dir.join("idb");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

#[cfg(target_os = "macos")]
fn run_xcrun(args: &[&str]) -> Result<std::process::Output, String> {
    Command::new("/usr/bin/xcrun")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("执行 xcrun 失败: {e}"))
}

#[cfg(target_os = "macos")]
fn dispatch_macos(payload: &Value) -> Value {
    let op = payload["op"]
        .as_str()
        .or_else(|| payload["subAction"].as_str())
        .unwrap_or("list")
        .trim()
        .to_ascii_lowercase();
    let udid = payload["udid"]
        .as_str()
        .or_else(|| payload["deviceId"].as_str())
        .unwrap_or("")
        .trim();

    match op.as_str() {
        "list" => {
            let Ok(out) = run_xcrun(&["simctl", "list", "devices", "-j"]) else {
                return json!({ "ok": false, "errorCode": "XCODE_MISSING", "message": "目标 Mac 未安装 Xcode Simulator (xcrun simctl)" });
            };
            if !out.status.success() {
                return json!({ "ok": false, "errorCode": "SIMCTL_FAILED", "message": String::from_utf8_lossy(&out.stderr).trim() });
            }
            let raw = String::from_utf8_lossy(&out.stdout);
            let devices = parse_simctl_list(&raw);
            json!({
                "ok": true,
                "devices": devices,
                "idbInstalled": find_idb().is_some(),
            })
        }
        "boot" => {
            if udid.is_empty() {
                return json!({ "ok": false, "errorCode": "MISSING_UDID", "message": "缺少 iOS Simulator UDID" });
            }
            let _ = run_xcrun(&["simctl", "boot", udid]);
            json!({ "ok": true, "udid": udid })
        }
        "shutdown" => {
            if udid.is_empty() {
                return json!({ "ok": false, "errorCode": "MISSING_UDID", "message": "缺少 iOS Simulator UDID" });
            }
            let _ = run_xcrun(&["simctl", "shutdown", udid]);
            json!({ "ok": true, "udid": udid })
        }
        "screenshot" => {
            if udid.is_empty() {
                return json!({ "ok": false, "errorCode": "MISSING_UDID", "message": "缺少 iOS Simulator UDID" });
            }
            match run_xcrun(&["simctl", "io", udid, "screenshot", "--type=jpeg", "-"]) {
                Ok(out) if out.status.success() && out.stdout.len() > 16 => {
                    let b64 = base64::engine::general_purpose::STANDARD.encode(&out.stdout);
                    json!({
                        "ok": true,
                        "dataUrl": format!("data:image/jpeg;base64,{b64}"),
                        "bytes": out.stdout.len(),
                    })
                }
                Ok(out) => json!({
                    "ok": false,
                    "errorCode": "SCREENSHOT_FAILED",
                    "message": String::from_utf8_lossy(&out.stderr).trim(),
                }),
                Err(e) => json!({ "ok": false, "errorCode": "EXEC_FAILED", "message": e }),
            }
        }
        "tap" | "swipe" | "key" => {
            let Some(idb) = find_idb() else {
                return json!({
                    "ok": false,
                    "errorCode": "IDB_MISSING",
                    "message": "远程 Mac 尚未安装 Meta idb（`brew install idb-companion && pip3 install fb-idb`），暂无法直接注入触控。",
                });
            };
            let w = payload["logicalWidth"].as_f64().unwrap_or(393.0).max(320.0);
            let h = payload["logicalHeight"].as_f64().unwrap_or(852.0).max(480.0);
            let x1 = (payload["nx"].as_f64().unwrap_or(0.5).clamp(0.0, 1.0) * w).round() as i32;
            let y1 = (payload["ny"].as_f64().unwrap_or(0.5).clamp(0.0, 1.0) * h).round() as i32;
            let res = if op == "tap" {
                Command::new(&idb)
                    .args(["ui", "tap", "--udid", udid, &x1.to_string(), &y1.to_string()])
                    .output()
            } else if op == "swipe" {
                let x2 = (payload["endNx"].as_f64().unwrap_or(0.5).clamp(0.0, 1.0) * w).round() as i32;
                let y2 = (payload["endNy"].as_f64().unwrap_or(0.5).clamp(0.0, 1.0) * h).round() as i32;
                Command::new(&idb)
                    .args([
                        "ui",
                        "swipe",
                        "--udid",
                        udid,
                        "--duration",
                        "0.22",
                        &x1.to_string(),
                        &y1.to_string(),
                        &x2.to_string(),
                        &y2.to_string(),
                    ])
                    .output()
            } else {
                let btn = match payload["key"].as_str().unwrap_or("home").to_ascii_lowercase().as_str() {
                    "power" | "lock" => "LOCK",
                    "siri" => "SIRI",
                    _ => "HOME",
                };
                Command::new(&idb)
                    .args(["ui", "button", "--udid", udid, btn])
                    .output()
            };
            match res {
                Ok(out) if out.status.success() => json!({ "ok": true }),
                Ok(out) => json!({ "ok": false, "errorCode": "IDB_FAILED", "message": String::from_utf8_lossy(&out.stderr).trim() }),
                Err(e) => json!({ "ok": false, "errorCode": "EXEC_FAILED", "message": e.to_string() }),
            }
        }
        "text" => {
            let text = payload["text"].as_str().unwrap_or("");
            if let Ok(mut ch) = Command::new("/usr/bin/xcrun")
                .args(["simctl", "pbcopy", udid])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                if let Some(mut stdin) = ch.stdin.take() {
                    let _ = stdin.write_all(text.as_bytes());
                }
                let _ = ch.wait();
            }
            if text.is_ascii()
                && let Some(idb) = find_idb()
            {
                let _ = Command::new(idb)
                    .args(["ui", "text", "--udid", udid, text])
                    .output();
            }
            json!({ "ok": true })
        }
        "openurl" => {
            let url = payload["url"].as_str().unwrap_or("").trim();
            let _ = run_xcrun(&["simctl", "openurl", udid, url]);
            json!({ "ok": true })
        }
        "gps" => {
            let lat = payload["lat"].as_f64().unwrap_or(39.9042);
            let lon = payload["lon"].as_f64().unwrap_or(116.4074);
            let coord = format!("{lat:.6},{lon:.6}");
            let _ = run_xcrun(&["simctl", "location", udid, "set", &coord]);
            json!({ "ok": true })
        }
        "logs" => {
            let filter = payload["filter"].as_str().unwrap_or("").to_ascii_lowercase();
            match run_xcrun(&["simctl", "spawn", udid, "log", "show", "--last", "30s", "--style", "compact"]) {
                Ok(out) => {
                    let mut lines: Vec<String> = String::from_utf8_lossy(&out.stdout)
                        .lines()
                        .filter(|l| filter.is_empty() || l.to_ascii_lowercase().contains(&filter))
                        .map(str::to_owned)
                        .collect();
                    if lines.len() > 200 {
                        lines = lines.split_off(lines.len() - 200);
                    }
                    json!({ "ok": true, "lines": lines })
                }
                Err(e) => json!({ "ok": false, "errorCode": "EXEC_FAILED", "message": e }),
            }
        }
        _ => json!({ "ok": false, "errorCode": "UNKNOWN_IOS_OP", "message": format!("不支持的远程 iOS 操作: {op}") }),
    }
}

pub fn parse_simctl_list(raw: &str) -> Vec<Value> {
    let Ok(root) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    let Some(devices_obj) = root.get("devices").and_then(Value::as_object) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (runtime, arr_val) in devices_obj {
        if !runtime.contains("iOS") {
            continue;
        }
        let os_label = runtime
            .rsplit('.')
            .next()
            .unwrap_or(runtime)
            .replace("iOS-", "iOS ")
            .replace('-', ".");
        let Some(arr) = arr_val.as_array() else {
            continue;
        };
        for item in arr {
            if !item["isAvailable"].as_bool().unwrap_or(true) {
                continue;
            }
            let udid = item["udid"].as_str().unwrap_or("").trim();
            if udid.is_empty() {
                continue;
            }
            let name = item["name"].as_str().unwrap_or("iPhone");
            let state = match item["state"].as_str().unwrap_or("Shutdown") {
                "Booted" => "running",
                "Booting" => "booting",
                _ => "stopped",
            };
            out.push(json!({
                "id": udid,
                "name": name,
                "platform": "ios",
                "kind": "remote_mac",
                "state": state,
                "osVersion": os_label,
                "width": if name.contains("iPad") { 820 } else { 393 },
                "height": if name.contains("iPad") { 1180 } else { 852 },
                "serial": udid,
                "acceleration": "MIPO Remote Mac",
                "supportsMultiTouch": false,
            }));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_remote_simctl_json() {
        let sample = r#"{
            "devices": {
                "com.apple.CoreSimulator.SimRuntime.iOS-18-1": [
                    { "udid": "AA-BB", "name": "iPhone 16", "state": "Booted", "isAvailable": true }
                ]
            }
        }"#;
        let devs = parse_simctl_list(sample);
        assert_eq!(devs.len(), 1);
        assert_eq!(devs[0]["kind"], "remote_mac");
        assert_eq!(devs[0]["state"], "running");
        assert_eq!(devs[0]["osVersion"], "iOS 18.1");
    }
}
