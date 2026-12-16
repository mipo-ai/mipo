//! Shared OS-level utility primitives for both Open Core and Official Full builds.

use crate::error::HostError;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

/// Prevent Windows GUI-subsystem host (`mipo-ai-host.exe`) from flashing visible
/// console windows whenever spawning CLI tools such as `wsl.exe` or `git`.
pub(crate) fn hide_console_window(cmd: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

/// Build a `std::process::Command` that executes `.cmd` / `.bat` wrappers via
/// `cmd.exe /C` on Windows while always applying `CREATE_NO_WINDOW`.
#[allow(dead_code)]
pub(crate) fn hidden_cli_command(program: &str) -> std::process::Command {
    #[cfg(windows)]
    {
        let low = program.trim().to_ascii_lowercase();
        let mut cmd = if low.ends_with(".cmd") || low.ends_with(".bat") {
            let mut c = std::process::Command::new("cmd.exe");
            c.args(["/C", program]);
            c
        } else {
            std::process::Command::new(program)
        };
        hide_console_window(&mut cmd);
        cmd
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new(program)
    }
}

pub(crate) fn normalize_http_proxy_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("socks") {
        return None;
    }
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return Some(trimmed.to_owned());
    }
    if trimmed.contains(':') && !trimmed.contains(' ') {
        return Some(format!("http://{trimmed}"));
    }
    None
}

#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
pub(crate) fn parse_windows_proxy_server_value(server: &str) -> Option<String> {
    let trimmed = server.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.contains('=') {
        let mut fallback = None;
        for entry in trimmed.split(';') {
            if let Some((proto, addr)) = entry.split_once('=') {
                let p = proto.trim().to_ascii_lowercase();
                if p == "https"
                    && let Some(u) = normalize_http_proxy_url(addr)
                {
                    return Some(u);
                }
                if (p == "http" || p == "all") && fallback.is_none() {
                    fallback = normalize_http_proxy_url(addr);
                }
            }
        }
        return fallback;
    }
    normalize_http_proxy_url(trimmed)
}

#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
pub(crate) fn parse_windows_reg_proxy_query(text: &str) -> Option<String> {
    let mut enabled = false;
    let mut server = String::new();
    let mut auto_config_url = String::new();
    for line in text.lines() {
        let trimmed = line.trim();
        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        if parts.len() < 3 {
            continue;
        }
        let key = parts[0];
        if key.eq_ignore_ascii_case("ProxyEnable") {
            let val = parts.last().copied().unwrap_or("");
            let hex_stripped = val
                .strip_prefix("0x")
                .or_else(|| val.strip_prefix("0X"))
                .unwrap_or(val);
            enabled = val == "0x1"
                || val == "1"
                || u64::from_str_radix(hex_stripped, 16).ok() == Some(1)
                || (parts[1].eq_ignore_ascii_case("REG_BINARY")
                    && hex_stripped.len() >= 2
                    && &hex_stripped[..2] != "00");
        } else if key.eq_ignore_ascii_case("ProxyServer") {
            server = parts[2..].join(" ");
        } else if key.eq_ignore_ascii_case("AutoConfigURL") {
            auto_config_url = parts[2..].join(" ");
        }
    }
    if enabled && let Some(u) = parse_windows_proxy_server_value(&server) {
        return Some(u);
    }
    if !auto_config_url.is_empty()
        && let Ok(parsed) = reqwest::Url::parse(auto_config_url.trim())
        && (parsed.scheme() == "http" || parsed.scheme() == "https")
        && let Some(host) = parsed.host_str()
        && matches!(host, "127.0.0.1" | "localhost" | "::1")
        && let Some(port) = parsed.port()
    {
        return Some(format!("http://{host}:{port}"));
    }
    None
}

pub(crate) fn is_proxy_endpoint_reachable(proxy_url: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(proxy_url) else {
        return false;
    };
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let is_loopback = matches!(host, "127.0.0.1" | "localhost" | "::1" | "[::1]");
    if !is_loopback {
        return true;
    }
    let Some(port) = parsed.port_or_known_default() else {
        return false;
    };
    let clean_host = host.trim_matches(['[', ']']);
    let Ok(addrs) = std::net::ToSocketAddrs::to_socket_addrs(&(clean_host, port)) else {
        return false;
    };
    let timeout = Duration::from_millis(180);
    for addr in addrs {
        if std::net::TcpStream::connect_timeout(&addr, timeout).is_ok() {
            return true;
        }
    }
    false
}

/// Detect an active HTTP/HTTPS proxy from environment variables or OS settings while
/// ignoring dead loopback proxy ports.
pub(crate) fn detect_system_http_proxy() -> Option<String> {
    detect_system_http_proxy_raw().filter(|url| is_proxy_endpoint_reachable(url))
}

fn detect_system_http_proxy_raw() -> Option<String> {
    for key in [
        "HTTPS_PROXY",
        "https_proxy",
        "HTTP_PROXY",
        "http_proxy",
        "ALL_PROXY",
        "all_proxy",
    ] {
        if let Ok(val) = std::env::var(key)
            && let Some(url) = normalize_http_proxy_url(&val)
        {
            return Some(url);
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(out) = std::process::Command::new("/usr/sbin/scutil")
            .arg("--proxy")
            .output()
            && out.status.success()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            let mut https_en = false;
            let mut https_host = String::new();
            let mut https_port = String::new();
            let mut http_en = false;
            let mut http_host = String::new();
            let mut http_port = String::new();
            for line in text.lines() {
                let Some((k, v)) = line.split_once(':') else {
                    continue;
                };
                let key = k.trim();
                let val = v.trim();
                match key {
                    "HTTPSEnable" => https_en = val == "1",
                    "HTTPSProxy" => https_host = val.to_owned(),
                    "HTTPSPort" => https_port = val.to_owned(),
                    "HTTPEnable" => http_en = val == "1",
                    "HTTPProxy" => http_host = val.to_owned(),
                    "HTTPPort" => http_port = val.to_owned(),
                    _ => {}
                }
            }
            if https_en && !https_host.is_empty() && !https_port.is_empty() {
                return Some(format!("http://{https_host}:{https_port}"));
            }
            if http_en && !http_host.is_empty() && !http_port.is_empty() {
                return Some(format!("http://{http_host}:{http_port}"));
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        if let Ok(out) = std::process::Command::new("reg")
            .args([
                "query",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            && out.status.success()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            if let Some(url) = parse_windows_reg_proxy_query(&text) {
                return Some(url);
            }
        }
        if let Ok(out) = std::process::Command::new("netsh")
            .args(["winhttp", "show", "proxy"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            && out.status.success()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                if let Some((_, rhs)) = line.split_once(':')
                    && let Some(url) = parse_windows_proxy_server_value(rhs)
                {
                    return Some(url);
                }
            }
        }
    }

    None
}

fn valid_version_segment(version: &str) -> bool {
    !version.is_empty()
        && version.len() <= 64
        && !version.contains("..")
        && !version.contains('/')
        && !version.contains('\\')
        && version
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

/// Roll back a multi-version local `.mipoapp` installation directory to a previous installed version.
pub fn rollback_installed_app_version(
    app_root: &Path,
    target_version: Option<&str>,
) -> Result<Value, HostError> {
    let state_path = app_root.join("current.json");
    let state_bytes = fs::read(&state_path).map_err(|_| {
        HostError::new(
            "ROLLBACK_UNAVAILABLE",
            "No multi-version history found for this app",
        )
    })?;
    let state = serde_json::from_slice::<Value>(&state_bytes).map_err(|_| {
        HostError::new(
            "ROLLBACK_UNAVAILABLE",
            "No multi-version history found for this app",
        )
    })?;
    let current = state["activeVersion"].as_str().unwrap_or_default().to_owned();
    let target = target_version
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            state["previousVersion"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        })
        .ok_or_else(|| {
            HostError::new(
                "ROLLBACK_UNAVAILABLE",
                "No previous version is available to roll back",
            )
        })?;
    if !valid_version_segment(&target) || target == current {
        return Err(HostError::new(
            "ROLLBACK_UNAVAILABLE",
            "Target rollback version is invalid or already active",
        ));
    }
    let target_dir = app_root.join(&target);
    let target_manifest = target_dir.join("manifest.json");
    if !target_dir.is_dir() || !target_manifest.is_file() {
        return Err(HostError::new(
            "ROLLBACK_UNAVAILABLE",
            "Target version files are missing or corrupted",
        ));
    }
    let mut versions: Vec<String> = state["versions"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .filter(|v| valid_version_segment(v) && app_root.join(v).is_dir())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    if !versions.iter().any(|v| v == &target) {
        versions.push(target.clone());
    }
    let prev = (!current.is_empty() && app_root.join(&current).is_dir()).then_some(current.as_str());
    let next_state = json!({
        "activeVersion": target,
        "previousVersion": prev,
        "versions": versions,
        "updatedAt": now_ms(),
    });
    let serialized = serde_json::to_vec_pretty(&next_state)
        .map_err(|e| HostError::new("IO_ERROR", format!("Serialize current.json failed: {e}")))?;
    fs::write(&state_path, serialized)
        .map_err(|e| HostError::new("IO_ERROR", format!("Write current.json failed: {e}")))?;
    Ok(json!({
        "ok": true,
        "activeVersion": target,
        "previousVersion": prev,
        "versions": versions,
    }))
}
