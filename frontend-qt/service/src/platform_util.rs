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

pub fn sanitize_log_text(raw: &str) -> String {
    let mut out = Vec::new();
    for line in raw.replace("\r\n", "\n").lines() {
        out.push(sanitize_log_line(line));
    }
    out.join("\n")
}

fn sanitize_log_line(line: &str) -> String {
    let mut s = mask_home_paths(line);
    s = mask_auth_headers(&s);
    s = mask_token_prefixes(&s);
    s = mask_sensitive_kv(&s);
    s = mask_urls(&s);
    mask_emails(&s)
}

fn mask_home_paths(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let lower = line.to_ascii_lowercase();
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let rem_low = &lower[i..];
        let prefix_len = if rem_low.starts_with("/users/") || rem_low.starts_with("/home/") {
            Some(if rem_low.starts_with("/users/") { 7 } else { 6 })
        } else if rem_low.len() >= 10
            && bytes[i].is_ascii_alphabetic()
            && bytes[i + 1] == b':'
            && (rem_low[2..].starts_with("\\users\\") || rem_low[2..].starts_with("/users/"))
        {
            Some(9)
        } else {
            None
        };
        if let Some(plen) = prefix_len {
            let user_start = i + plen;
            let mut end = user_start;
            while end < bytes.len()
                && !matches!(bytes[end], b'/' | b'\\' | b' ' | b'\t' | b'"' | b'\'' | b':' | b',' | b';' | b')' | b']' | b'}')
            {
                end += 1;
            }
            if end > user_start {
                out.push('~');
                i = end;
                continue;
            }
        }
        let ch = line[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn is_token_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'+' | b'/' | b'=' | b'~')
}

fn mask_auth_headers(line: &str) -> String {
    let mut out = line.to_owned();
    for header in ["authorization:", "cookie:", "set-cookie:", "x-api-key:", "x-auth-token:"] {
        let low = out.to_ascii_lowercase();
        if let Some(pos) = low.find(header) {
            let prefix = &out[..pos + header.len()];
            out = format!("{prefix} [REDACTED]");
            break;
        }
    }
    let low = out.to_ascii_lowercase();
    if let Some(pos) = low.find("bearer ") {
        let tok_start = pos + 7;
        let bytes = out.as_bytes();
        let mut tok_end = tok_start;
        while tok_end < bytes.len() && is_token_char(bytes[tok_end]) {
            tok_end += 1;
        }
        if tok_end > tok_start {
            return format!("{}Bearer [REDACTED]{}", &out[..pos], &out[tok_end..]);
        }
    }
    out
}

fn mask_token_prefixes(line: &str) -> String {
    let mut s = line.to_owned();
    for prefix in ["eyJ", "ghp_", "github_pat_", "gho_", "ghu_", "AIza", "sk-", "mipo_pat_"] {
        loop {
            let Some(pos) = s.find(prefix) else { break };
            let bytes = s.as_bytes();
            let mut end = pos + prefix.len();
            while end < bytes.len() && is_token_char(bytes[end]) {
                end += 1;
            }
            let min_len = if prefix == "eyJ" { 24 } else { 14 };
            if end - pos >= min_len && (prefix != "eyJ" || s[pos..end].matches('.').count() >= 2) {
                let replacement = if prefix == "eyJ" { "[REDACTED_JWT]" } else { "[REDACTED_TOKEN]" };
                s = format!("{}{}{}", &s[..pos], replacement, &s[end..]);
            } else {
                break;
            }
        }
    }
    s
}

fn mask_sensitive_kv(line: &str) -> String {
    let mut out = line.to_owned();
    let keys = [
        "session_token", "memory_token", "refresh_token", "access_token",
        "license_key", "private_key", "access_key", "secret_key",
        "api_key", "apikey", "password", "passwd", "secret", "token",
    ];
    let mut search_from = 0usize;
    while search_from < out.len() {
        let low = out.to_ascii_lowercase();
        let mut best: Option<(usize, &str)> = None;
        for &k in &keys {
            if let Some(rel) = low[search_from..].find(k) {
                let idx = search_from + rel;
                if best.is_none_or(|b| idx < b.0) {
                    best = Some((idx, k));
                }
            }
        }
        let Some((pos, key)) = best else { break };
        let key_end = pos + key.len();
        let after = &out[key_end..];
        let trimmed = after.trim_start_matches(['"', '\'', ' ']);
        let ws_skipped = after.len() - trimmed.len();
        let sep = trimmed.chars().next();
        if !matches!(sep, Some('=') | Some(':')) {
            search_from = key_end;
            continue;
        }
        let val_start = key_end + ws_skipped + 1;
        let bytes = out.as_bytes();
        let mut p = val_start;
        while p < bytes.len() && bytes[p] == b' ' {
            p += 1;
        }
        if p >= bytes.len() {
            break;
        }
        let (rep_start, rep_end) = if bytes[p] == b'"' || bytes[p] == b'\'' {
            let q = bytes[p];
            let start = p + 1;
            let mut end = start;
            while end < bytes.len() && bytes[end] != q {
                end += 1;
            }
            (start, end)
        } else {
            let start = p;
            let mut end = start;
            while end < bytes.len()
                && !matches!(bytes[end], b' ' | b'\t' | b',' | b';' | b'&' | b')' | b']' | b'}')
            {
                end += 1;
            }
            (start, end)
        };
        if rep_end > rep_start && &out[rep_start..rep_end] != "[REDACTED]" {
            out = format!("{}[REDACTED]{}", &out[..rep_start], &out[rep_end..]);
            search_from = rep_start + "[REDACTED]".len();
        } else {
            search_from = key_end;
        }
    }
    out
}

fn mask_urls(line: &str) -> String {
    let mut out = line.to_owned();
    let mut search_from = 0usize;
    while search_from < out.len() {
        let low = out.to_ascii_lowercase();
        let http = low[search_from..].find("http://");
        let https = low[search_from..].find("https://");
        let rel = match (http, https) {
            (Some(a), Some(b)) => a.min(b),
            (Some(a), None) => a,
            (None, Some(b)) => b,
            (None, None) => break,
        };
        let start = search_from + rel;
        let bytes = out.as_bytes();
        let mut end = start;
        while end < bytes.len()
            && !matches!(bytes[end], b' ' | b'\t' | b'"' | b'\'' | b'<' | b'>' | b')' | b']' | b'}' | b',')
        {
            end += 1;
        }
        let url_slice = &out[start..end];
        let scheme_len = if url_slice.to_ascii_lowercase().starts_with("https://") { 8 } else { 7 };
        let after_scheme = &url_slice[scheme_len..];
        let masked = if after_scheme.contains('@') || url_slice.contains('?') {
            let host_part = after_scheme
                .rsplit('@')
                .next()
                .unwrap_or(after_scheme)
                .split(['/', '?'])
                .next()
                .unwrap_or("[REDACTED]");
            if url_slice.contains('?') {
                format!("{}{}/?[REDACTED_QUERY]", &url_slice[..scheme_len], host_part)
            } else {
                format!("{}[REDACTED]@{}", &url_slice[..scheme_len], host_part)
            }
        } else {
            url_slice.to_owned()
        };
        if masked != url_slice {
            out = format!("{}{}{}", &out[..start], masked, &out[end..]);
            search_from = start + masked.len();
        } else {
            search_from = end;
        }
    }
    out
}

fn mask_emails(line: &str) -> String {
    let mut tokens: Vec<String> = Vec::new();
    for part in line.split(' ') {
        if let Some((user, domain)) = part.split_once('@')
            && !user.is_empty()
            && domain.contains('.')
            && !part.contains("://")
        {
            let prefix = user
                .chars()
                .take_while(|c| !c.is_ascii_alphanumeric() && *c != '.' && *c != '_' && *c != '-')
                .collect::<String>();
            let suffix = domain
                .chars()
                .rev()
                .take_while(|c| matches!(c, ',' | '.' | ';' | ':' | ')' | ']' | '}' | '"' | '\'' | '>'))
                .collect::<String>()
                .chars()
                .rev()
                .collect::<String>();
            tokens.push(format!("{prefix}[REDACTED_EMAIL]{suffix}"));
        } else {
            tokens.push(part.to_owned());
        }
    }
    tokens.join(" ")
}

pub fn truncate_utf8_tail(raw: &str, max_bytes: usize) -> String {
    if raw.len() <= max_bytes {
        return raw.to_owned();
    }
    let mut start = raw.len().saturating_sub(max_bytes);
    while start < raw.len() && !raw.is_char_boundary(start) {
        start += 1;
    }
    let sliced = &raw[start..];
    if let Some(nl) = sliced.find('\n')
        && nl + 1 < sliced.len()
    {
        return format!("...[truncated]\n{}", &sliced[nl + 1..]);
    }
    format!("...[truncated]\n{sliced}")
}

fn read_log_tail_sanitized(path: &Path, max_file_bytes: usize) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    let slice = if bytes.len() > max_file_bytes {
        &bytes[bytes.len() - max_file_bytes..]
    } else {
        &bytes[..]
    };
    let text = String::from_utf8_lossy(slice);
    let body = if bytes.len() > max_file_bytes {
        if let Some(idx) = text.find('\n') {
            &text[idx + 1..]
        } else {
            text.as_ref()
        }
    } else {
        text.as_ref()
    };
    let cleaned = sanitize_log_text(body).trim().to_owned();
    if cleaned.is_empty() { None } else { Some(cleaned) }
}

fn candidate_log_dirs() -> Vec<std::path::PathBuf> {
    let mut raw_dirs = Vec::new();
    if let Ok(test_dir) = std::env::var("MIPO_TEST_LOGS_DIR")
        && !test_dir.trim().is_empty()
    {
        return vec![std::path::PathBuf::from(test_dir.trim())];
    }
    if let Ok(data_root) = std::env::var("MIPO_DATA_ROOT")
        && !data_root.trim().is_empty()
    {
        raw_dirs.push(std::path::PathBuf::from(data_root.trim()).join("logs"));
    }
    raw_dirs.push(crate::store::browser_data_home().join("logs"));
    if let Some(data_local) = dirs::data_local_dir() {
        raw_dirs.push(data_local.join("MIPO").join("MIPO HUB").join("logs"));
        raw_dirs.push(data_local.join("MIPO HUB").join("logs"));
        raw_dirs.push(data_local.join("MIPO").join("MIPO AI").join("logs"));
        raw_dirs.push(data_local.join("MIPO AI").join("logs"));
        raw_dirs.push(data_local.join("MIPO").join("logs"));
    }
    let mut deduped = Vec::new();
    for dir in raw_dirs {
        let canon = fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
        if !deduped.iter().any(|existing: &std::path::PathBuf| {
            fs::canonicalize(existing).unwrap_or_else(|_| existing.clone()) == canon
        }) {
            deduped.push(dir);
        }
    }
    deduped
}

pub fn collect_sanitized_logs_from_dirs(dirs: &[std::path::PathBuf], max_bytes: usize) -> Value {
    let mut files_meta: Vec<(SystemTime, String, std::path::PathBuf)> = Vec::new();
    for dir in dirs {
        let Ok(entries) = fs::read_dir(dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(fname) = path.file_name().and_then(|n| n.to_str()) else { continue };
            let low = fname.to_ascii_lowercase();
            if !low.ends_with(".log") && !low.ends_with(".log.prev") {
                continue;
            }
            let modified = entry
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(UNIX_EPOCH);
            files_meta.push((modified, fname.to_owned(), path));
        }
    }
    files_meta.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    files_meta.truncate(8);

    let mut sections = Vec::new();
    let mut included_files = Vec::new();
    for (_, name, path) in files_meta {
        if let Some(cleaned) = read_log_tail_sanitized(&path, 24 * 1024) {
            included_files.push(name.clone());
            sections.push(format!("=== {name} ===\n{cleaned}"));
        }
    }
    if sections.is_empty() {
        sections.push(format!(
            "=== runtime-summary ===\n[info] version={} os={} arch={} (no recent runtime log files found)",
            crate::updater::current_platform_version(),
            std::env::consts::OS,
            std::env::consts::ARCH
        ));
    }
    let combined = sections.join("\n\n");
    let truncated = combined.len() > max_bytes;
    let bounded = truncate_utf8_tail(&combined, max_bytes);
    let line_count = bounded.lines().count();
    let byte_size = bounded.len();
    json!({
        "ok": true,
        "log": bounded,
        "files": included_files,
        "lineCount": line_count,
        "byteSize": byte_size,
        "truncated": truncated,
        "collectedAtMs": now_ms(),
    })
}

pub fn collect_sanitized_logs(max_bytes: usize) -> Value {
    let dirs = candidate_log_dirs();
    collect_sanitized_logs_from_dirs(&dirs, max_bytes)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_log_text_strips_credentials_and_paths() {
        let fake_pat = format!("{}{}", "ghp_", "1234567890abcdef123456");
        let raw = format!(
            "2026-12-16 user=/Users/alice/work/app\n\
Authorization: Bearer secret-bearer-123456\n\
jwt=eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTYifQ.sig123456\n\
{fake_pat} token=\"my-secret-tok\" email=alice@example.com\n\
connect https://user:pass@api.example.com/v1/sync?token=abc\n"
        );
        let clean = sanitize_log_text(&raw);
        assert!(!clean.contains("alice"));
        assert!(!clean.contains("secret-bearer-123456"));
        assert!(!clean.contains("my-secret-tok"));
        assert!(!clean.contains("sig123456"));
        assert!(!clean.contains(&fake_pat[..10]));
        assert!(!clean.contains("1234567890abcdef"));
        assert!(!clean.contains("user:pass"));
        assert!(!clean.contains("token=abc"));
        assert!(clean.contains("~/work/app"));
        assert!(clean.contains("[REDACTED]"));
        assert!(clean.contains("[REDACTED_EMAIL]"));
    }

    #[test]
    fn collect_sanitized_logs_bounds_utf8_tail_safely() {
        let dir = tempfile::tempdir().unwrap();
        let log_path = dir.path().join("mipo-desktop.log");
        let long_cn = "中文日志内容测试一行\n".repeat(400);
        fs::write(&log_path, long_cn).unwrap();
        let res = collect_sanitized_logs_from_dirs(&[dir.path().to_path_buf()], 2048);
        assert_eq!(res["ok"], json!(true));
        let log_str = res["log"].as_str().unwrap();
        assert!(log_str.len() <= 2064);
        assert_eq!(res["truncated"], json!(true));
        assert_eq!(res["files"], json!(["mipo-desktop.log"]));
    }
}
