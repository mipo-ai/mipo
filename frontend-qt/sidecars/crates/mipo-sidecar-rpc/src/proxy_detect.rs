//! Local HTTP/HTTPS/SOCKS5 proxy protocol probing & system proxy discovery.

#[cfg(windows)]
use crate::hide_console_window;
use serde_json::{Value, json};
#[cfg(target_os = "macos")]
use std::collections::BTreeMap;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
struct Candidate {
    host: String,
    port: u16,
    label: String,
    kind: String,
    process_name: String,
    is_system_proxy: bool,
    is_proxy_process: bool,
    priority: i32,
    latency_ms: u64,
    protocol_verified: bool,
    is_unknown_listener: bool,
}

/// Parse Windows `ProxyServer` registry strings (`127.0.0.1:7897`, `http=127.0.0.1:8080;socks=127.0.0.1:1080`, etc.).
pub fn parse_windows_proxy_server(raw: &str) -> Value {
    let mut http_host = String::new();
    let mut http_port: u16 = 0;
    let mut socks_host = String::new();
    let mut socks_port: u16 = 0;

    let trimmed = raw.trim();
    if !trimmed.is_empty() {
        for part in trimmed.split(';').map(str::trim).filter(|s| !s.is_empty()) {
            if let Some((proto, addr)) = part.split_once('=') {
                let p = proto.trim().to_ascii_lowercase();
                if let Some((h, port, _)) = split_host_port(addr) {
                    if p == "socks" || p == "socks5" || p == "socks5h" {
                        if socks_port == 0 {
                            socks_host = h;
                            socks_port = port;
                        }
                    } else if (p == "http" || p == "https") && http_port == 0 {
                        http_host = h;
                        http_port = port;
                    }
                }
            } else if let Some((h, port, scheme)) = split_host_port(part) {
                if scheme.starts_with("socks") {
                    if socks_port == 0 {
                        socks_host = h;
                        socks_port = port;
                    }
                } else if http_port == 0 {
                    http_host = h;
                    http_port = port;
                }
            }
        }
    }

    json!({
        "httpHost": if http_host.is_empty() { "127.0.0.1".to_owned() } else { http_host },
        "httpPort": http_port,
        "socksHost": if socks_host.is_empty() { "127.0.0.1".to_owned() } else { socks_host },
        "socksPort": socks_port,
    })
}

pub fn split_host_port(raw: &str) -> Option<(String, u16, String)> {
    let mut s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let mut scheme = String::new();
    if let Some((sc, rest)) = s.split_once("://") {
        scheme = sc.trim().to_ascii_lowercase();
        s = rest;
    }
    if let Some(idx) = s.find('/') {
        s = &s[..idx];
    }
    if let Some((_, right)) = s.rsplit_once('@') {
        s = right;
    }
    let (host, port_str) = if let Some(rest) = s.strip_prefix('[') {
        let (h, tail) = rest.split_once("]:")?;
        (h.trim(), tail.trim())
    } else {
        let (h, p) = s.rsplit_once(':')?;
        (h.trim(), p.trim())
    };
    let port: u16 = port_str.parse().ok()?;
    if port == 0 {
        return None;
    }
    let norm_host = match host {
        "" | "0.0.0.0" | "::" | "*" | "localhost" => "127.0.0.1".to_owned(),
        other => other.to_owned(),
    };
    Some((norm_host, port, scheme))
}

fn connect_local(host: &str, port: u16, timeout_ms: u64) -> Option<(TcpStream, u64)> {
    let start = Instant::now();
    let addrs: Vec<SocketAddr> = (host, port).to_socket_addrs().ok()?.collect();
    for addr in addrs {
        if let Ok(stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(timeout_ms)) {
            let _ = stream.set_read_timeout(Some(Duration::from_millis(timeout_ms)));
            let _ = stream.set_write_timeout(Some(Duration::from_millis(timeout_ms)));
            return Some((stream, start.elapsed().as_millis() as u64));
        }
    }
    None
}

fn probe_socks5(host: &str, port: u16, timeout_ms: u64) -> Option<u64> {
    let (mut sock, elapsed) = connect_local(host, port, timeout_ms)?;
    // SOCKS5 greeting: VER=5, NMETHODS=2, METHODS=[0x00 (NoAuth), 0x02 (UserPass)]
    sock.write_all(&[0x05, 0x02, 0x00, 0x02]).ok()?;
    let _ = sock.flush();
    let mut resp = [0u8; 2];
    sock.read_exact(&mut resp).ok()?;
    if resp[0] == 0x05 && matches!(resp[1], 0x00 | 0x02 | 0xFF) {
        Some(elapsed)
    } else {
        None
    }
}

fn probe_http_proxy(host: &str, port: u16, timeout_ms: u64) -> Option<u64> {
    let (mut sock, elapsed) = connect_local(host, port, timeout_ms)?;
    // Send a safe non-routable CONNECT probe that HTTP proxies immediately answer with HTTP/1.x status.
    let req = b"CONNECT 0.0.0.0:0 HTTP/1.1\r\nHost: 0.0.0.0:0\r\nProxy-Connection: close\r\nConnection: close\r\n\r\n";
    sock.write_all(req).ok()?;
    let _ = sock.flush();
    let mut buf = [0u8; 256];
    let n = sock.read(&mut buf).ok()?;
    if n < 12 {
        return None;
    }
    let head = String::from_utf8_lossy(&buf[..n]);
    if !head.starts_with("HTTP/1.") && !head.starts_with("HTTP/2") {
        return None;
    }
    // Status codes 200, 400, 403, 405, 407, 502, 503, 504 on CONNECT distinguish HTTP proxies from random servers;
    // exclude generic 404/301 web servers unless proxy headers appear.
    let first_line = head.lines().next().unwrap_or("");
    let code: u16 = first_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let lower = head.to_ascii_lowercase();
    let is_html_web = lower.contains("content-type: text/html");
    let looks_like_proxy = !is_html_web
        && (matches!(code, 200 | 400 | 403 | 407 | 502 | 503 | 504)
            || lower.contains("proxy-authenticate")
            || lower.contains("proxy-agent")
            || lower.contains("x-proxy"));
    if looks_like_proxy {
        Some(elapsed)
    } else {
        None
    }
}

/// Probe a local `host:port` to determine whether it speaks `"mixed"`, `"http"`, `"socks"`, or `""`.
pub fn probe_proxy_protocol(host: &str, port: u16, timeout_ms: u64) -> (String, u64) {
    let socks = probe_socks5(host, port, timeout_ms);
    let http = probe_http_proxy(host, port, timeout_ms);
    match (http, socks) {
        (Some(h), Some(s)) => ("mixed".to_owned(), h.min(s)),
        (Some(h), None) => ("http".to_owned(), h),
        (None, Some(s)) => ("socks".to_owned(), s),
        (None, None) => (String::new(), 0),
    }
}

fn is_known_proxy_process(proc_name: &str) -> bool {
    let l = proc_name.to_ascii_lowercase();
    [
        "clash", "mihomo", "verge", "flclash", "v2ray", "xray", "sing-box", "singbox",
        "surge", "shadowrocket", "nekoray", "nekobox", "hiddify", "trojan", "naive",
        "privoxy", "charles", "fiddler", "mitm", "proxyman", "whistle", "sniffer", "mipo",
    ]
    .iter()
    .any(|kw| l.contains(kw))
}

fn discover_local_listeners() -> Vec<(String, u16, String)> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    #[cfg(target_os = "macos")]
    {
        let mut cmd = Command::new("/usr/sbin/lsof");
        cmd.args(["-nP", "-iTCP", "-sTCP:LISTEN"]);
        if let Ok(res) = cmd.output()
            && res.status.success()
        {
            for line in String::from_utf8_lossy(&res.stdout).lines().skip(1) {
                let parts: Vec<&str> = line.split_whitespace().collect();
                if parts.len() < 9 {
                    continue;
                }
                let proc_name = parts[0].to_owned();
                let addr_part = parts[parts.len() - 2];
                if let Some((h, p, _)) = split_host_port(addr_part)
                    && matches!(h.as_str(), "127.0.0.1" | "::1")
                    && seen.insert((h.clone(), p))
                {
                    out.push((h, p, proc_name));
                }
            }
        }
    }

    #[cfg(target_os = "linux")]
    {
        let mut cmd = Command::new("ss");
        cmd.args(["-tlnp"]);
        if let Ok(res) = cmd.output()
            && res.status.success()
        {
            for line in String::from_utf8_lossy(&res.stdout).lines().skip(1) {
                let parts: Vec<&str> = line.split_whitespace().collect();
                if parts.len() < 4 {
                    continue;
                }
                if let Some((h, p, _)) = split_host_port(parts[3])
                    && matches!(h.as_str(), "127.0.0.1" | "::1")
                    && seen.insert((h.clone(), p))
                {
                    let proc_name = parts.get(5).copied().unwrap_or("").to_owned();
                    out.push((h, p, proc_name));
                }
            }
        }
        // Fallback when `ss` (iproute2) is absent (e.g. minimal Linux/container environments):
        // parse kernel /proc/net/tcp and /proc/net/tcp6 for TCP_LISTEN (state 0A) loopback/wildcard sockets.
        if out.is_empty() {
            for (path, is_v6) in [("/proc/net/tcp", false), ("/proc/net/tcp6", true)] {
                let Ok(text) = fs::read_to_string(path) else {
                    continue;
                };
                for line in text.lines().skip(1) {
                    let parts: Vec<&str> = line.split_whitespace().collect();
                    if parts.len() < 4 || !parts[3].eq_ignore_ascii_case("0A") {
                        continue;
                    }
                    let Some((ip_hex, port_hex)) = parts[1].split_once(':') else {
                        continue;
                    };
                    let Ok(port) = u16::from_str_radix(port_hex, 16) else {
                        continue;
                    };
                    if port == 0 {
                        continue;
                    }
                    let host_opt: Option<&str> = if !is_v6 {
                        u32::from_str_radix(ip_hex, 16).ok().and_then(|raw| {
                            let ip = if cfg!(target_endian = "little") {
                                std::net::Ipv4Addr::from(raw.swap_bytes())
                            } else {
                                std::net::Ipv4Addr::from(raw)
                            };
                            if ip.is_loopback() || ip.is_unspecified() {
                                Some("127.0.0.1")
                            } else {
                                None
                            }
                        })
                    } else {
                        let upper = ip_hex.to_ascii_uppercase();
                        if upper == "00000000000000000000000000000000"
                            || upper == "0000000000000000FFFF00000100007F"
                            || upper == "00000000000000000000FFFF7F000001"
                        {
                            Some("127.0.0.1")
                        } else if upper == "00000000000000000000000001000000"
                            || upper == "00000000000000000000000000000001"
                        {
                            Some("::1")
                        } else {
                            None
                        }
                    };
                    if let Some(h) = host_opt
                        && seen.insert((h.to_owned(), port))
                    {
                        out.push((h.to_owned(), port, String::new()));
                    }
                }
            }
        }
    }

    #[cfg(windows)]
    {
        let mut cmd = Command::new("netstat.exe");
        cmd.args(["-ano", "-p", "TCP"]);
        hide_console_window(&mut cmd);
        if let Ok(res) = cmd.output()
            && res.status.success()
        {
            for line in String::from_utf8_lossy(&res.stdout).lines() {
                let parts: Vec<&str> = line.split_whitespace().collect();
                if parts.len() >= 4
                    && parts[0].eq_ignore_ascii_case("TCP")
                    && parts[3].eq_ignore_ascii_case("LISTENING")
                    && let Some((h, p, _)) = split_host_port(parts[1])
                    && matches!(h.as_str(), "127.0.0.1" | "::1")
                    && seen.insert((h.clone(), p))
                {
                    out.push((h, p, String::new()));
                }
            }
        }
    }

    out
}

fn read_config_port_hints() -> Vec<(String, u16, String)> {
    let mut hints = Vec::new();
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from);
    let Some(home_dir) = home else {
        return hints;
    };
    let yaml_files = [
        home_dir.join(".config/clash/config.yaml"),
        home_dir.join(".config/mihomo/config.yaml"),
        home_dir.join("Library/Application Support/io.github.clash-verge-rev.clash-verge-rev/clash-verge.yaml"),
        home_dir.join("Library/Application Support/clash-verge/clash-verge.yaml"),
    ];
    for fp in yaml_files {
        let Ok(text) = fs::read_to_string(&fp) else {
            continue;
        };
        for line in text.lines() {
            let t = line.trim();
            for (prefix, label) in [
                ("mixed-port:", "Clash Mixed"),
                ("port:", "Clash HTTP"),
                ("socks-port:", "Clash SOCKS5"),
            ] {
                if let Some(rest) = t.strip_prefix(prefix)
                    && let Ok(port) = rest.trim().parse::<u16>()
                    && port > 0
                {
                    hints.push(("127.0.0.1".to_owned(), port, format!("{label} ({port})")));
                }
            }
        }
    }
    hints
}

pub fn detect_local_proxy_status(custom_host: &str, custom_port: u16) -> Value {
    let host = if custom_host.trim().is_empty() {
        "127.0.0.1"
    } else {
        custom_host.trim()
    };
    let mut map: HashMap<(String, u16), Candidate> = HashMap::new();
    let mut add = |cand_host: &str,
                   cand_port: u16,
                   label: String,
                   kind: &str,
                   proc_name: String,
                   is_sys: bool,
                   is_proc: bool,
                   prio: i32,
                   is_unknown: bool| {
        if cand_port == 0 {
            return;
        }
        let h = if cand_host.trim().is_empty() {
            host.to_owned()
        } else {
            cand_host.trim().to_owned()
        };
        let key = (h.to_ascii_lowercase(), cand_port);
        if let Some(ex) = map.get_mut(&key) {
            ex.is_system_proxy |= is_sys;
            ex.is_proxy_process |= is_proc;
            if !is_unknown {
                ex.is_unknown_listener = false;
            }
            ex.priority = ex.priority.min(prio);
            if (is_sys || (is_proc && ex.label.is_empty())) && !label.is_empty() {
                ex.label = label;
            }
            if ex.process_name.is_empty() && !proc_name.is_empty() {
                ex.process_name = proc_name;
            }
        } else {
            map.insert(
                key,
                Candidate {
                    host: h,
                    port: cand_port,
                    label,
                    kind: kind.to_owned(),
                    process_name: proc_name,
                    is_system_proxy: is_sys,
                    is_proxy_process: is_proc,
                    priority: prio,
                    latency_ms: 0,
                    protocol_verified: false,
                    is_unknown_listener: is_unknown,
                },
            );
        }
    };

    #[allow(unused_mut)]
    let mut system_proxy_enabled = false;

    // 1. Platform system proxy
    #[cfg(target_os = "macos")]
    {
        let mut cmd = Command::new("/usr/sbin/scutil");
        cmd.arg("--proxy");
        if let Ok(out) = cmd.output()
            && out.status.success()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            let mut kv = BTreeMap::new();
            for line in text.lines() {
                if let Some((k, v)) = line.split_once(':') {
                    kv.insert(k.trim().to_owned(), v.trim().to_owned());
                }
            }
            let read_u16 = |k: &str| kv.get(k).and_then(|v| v.parse::<u16>().ok()).unwrap_or(0);
            let read_on = |k: &str| kv.get(k).map(String::as_str) == Some("1");
            let https_on = read_on("HTTPSEnable");
            let http_on = read_on("HTTPEnable");
            let socks_on = read_on("SOCKSEnable");
            system_proxy_enabled = https_on || http_on || socks_on;
            let https_p = read_u16("HTTPSPort");
            if https_p > 0 {
                let h = kv.get("HTTPSProxy").map(String::as_str).unwrap_or(host);
                add(
                    h,
                    https_p,
                    format!("macOS 系统 HTTPS 代理 ({https_p})"),
                    "http",
                    String::new(),
                    https_on,
                    true,
                    if https_on { 1 } else { 8 },
                    false,
                );
            }
            let http_p = read_u16("HTTPPort");
            if http_p > 0 {
                let h = kv.get("HTTPProxy").map(String::as_str).unwrap_or(host);
                add(
                    h,
                    http_p,
                    format!("macOS 系统 HTTP 代理 ({http_p})"),
                    "http",
                    String::new(),
                    http_on,
                    true,
                    if http_on { 2 } else { 9 },
                    false,
                );
            }
            let socks_p = read_u16("SOCKSPort");
            if socks_p > 0 {
                let h = kv.get("SOCKSProxy").map(String::as_str).unwrap_or(host);
                add(
                    h,
                    socks_p,
                    format!("macOS 系统 SOCKS5 代理 ({socks_p})"),
                    "socks",
                    String::new(),
                    socks_on,
                    true,
                    if socks_on { 3 } else { 10 },
                    false,
                );
            }
        }
    }

    #[cfg(windows)]
    {
        let mut cmd = Command::new("reg.exe");
        cmd.args([
            "query",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings",
        ]);
        hide_console_window(&mut cmd);
        if let Ok(out) = cmd.output()
            && out.status.success()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            let mut enabled = false;
            let mut server = String::new();
            for line in text.lines() {
                let t = line.trim();
                if t.starts_with("ProxyEnable") && (t.ends_with("0x1") || t.ends_with(" 1")) {
                    enabled = true;
                } else if t.starts_with("ProxyServer") {
                    if let Some(val) = t.split("REG_SZ").nth(1) {
                        server = val.trim().to_owned();
                    }
                }
            }
            system_proxy_enabled = enabled;
            if !server.is_empty() {
                let parsed = parse_windows_proxy_server(&server);
                let hp = parsed["httpPort"].as_u64().unwrap_or(0) as u16;
                let sp = parsed["socksPort"].as_u64().unwrap_or(0) as u16;
                if hp > 0 {
                    add(
                        parsed["httpHost"].as_str().unwrap_or(host),
                        hp,
                        format!("Windows 系统代理 ({hp})"),
                        "http",
                        String::new(),
                        enabled,
                        true,
                        if enabled { 1 } else { 8 },
                        false,
                    );
                }
                if sp > 0 {
                    add(
                        parsed["socksHost"].as_str().unwrap_or(host),
                        sp,
                        format!("Windows 系统 SOCKS5 ({sp})"),
                        "socks",
                        String::new(),
                        enabled,
                        true,
                        if enabled { 2 } else { 9 },
                        false,
                    );
                }
            }
        }
    }

    // 2. Environment variables
    for (var, kind) in [
        ("HTTPS_PROXY", "http"),
        ("HTTP_PROXY", "http"),
        ("ALL_PROXY", "socks"),
    ] {
        if let Ok(val) = std::env::var(var)
            && let Some((h, p, sc)) = split_host_port(&val)
        {
            let k = if sc.starts_with("socks") { "socks" } else { kind };
            add(&h, p, format!("环境变量 {var} ({p})"), k, String::new(), false, true, 5, false);
        }
    }

    // 3. Explicit custom port
    if custom_port > 0 {
        add(
            host,
            custom_port,
            format!("自定义代理端口 ({custom_port})"),
            "mixed",
            String::new(),
            false,
            false,
            4,
            false,
        );
    }

    // 4. Config hints + common local proxy ports
    for (h, p, lbl) in read_config_port_hints() {
        add(&h, p, lbl, "mixed", String::new(), false, true, 7, false);
    }
    for (p, lbl) in [
        (7890u16, "Clash / Mihomo (7890)"),
        (7897, "Clash Verge (7897)"),
        (8888, "MIPO Sniffer / Charles (8888)"),
        (10808, "v2rayN SOCKS (10808)"),
        (10809, "v2rayN HTTP (10809)"),
        (1080, "SOCKS5 (1080)"),
        (6152, "Surge HTTP (6152)"),
        (6153, "Surge SOCKS5 (6153)"),
        (20171, "v2rayA (20171)"),
    ] {
        add(host, p, lbl.to_owned(), "mixed", String::new(), false, false, 20, false);
    }

    // 5. Live local TCP listeners (auto-discovers custom-port proxies!)
    for (lh, lp, proc_name) in discover_local_listeners() {
        let is_proxy_proc = is_known_proxy_process(&proc_name);
        let lbl = if proc_name.is_empty() {
            format!("本机监听端口 ({lp})")
        } else {
            format!("{proc_name} ({lp})")
        };
        add(
            &lh,
            lp,
            lbl,
            "mixed",
            proc_name,
            false,
            is_proxy_proc,
            if is_proxy_proc { 6 } else { 30 },
            !is_proxy_proc,
        );
    }

    // Probe candidates with tight timeouts
    let mut verified: Vec<Candidate> = Vec::new();
    for mut cand in map.into_values() {
        if cand.port == 27645 {
            continue; // Never probe MIPO local MCP port
        }
        let timeout_ms = if cand.is_unknown_listener { 160 } else { 250 };
        let (detected_kind, latency) = probe_proxy_protocol(&cand.host, cand.port, timeout_ms);
        if !detected_kind.is_empty() {
            cand.kind = detected_kind;
            cand.latency_ms = latency;
            cand.protocol_verified = true;
            verified.push(cand);
        }
    }

    verified.sort_by(|a, b| {
        a.priority
            .cmp(&b.priority)
            .then_with(|| a.latency_ms.cmp(&b.latency_ms))
            .then_with(|| a.port.cmp(&b.port))
    });

    let mut open_ports = Vec::new();
    let mut detected_http = String::new();
    let mut detected_socks = String::new();
    let mut active_host = host.to_owned();
    let mut active_port: u16 = if custom_port > 0 { custom_port } else { 8888 };
    let mut source = String::new();

    for c in &verified {
        if detected_http.is_empty() && (c.kind == "mixed" || c.kind == "http") {
            detected_http = format!("http://{}:{}", c.host, c.port);
        }
        if detected_socks.is_empty() && (c.kind == "mixed" || c.kind == "socks") {
            detected_socks = format!("socks5://{}:{}", c.host, c.port);
        }
        if source.is_empty() {
            active_host = c.host.clone();
            active_port = c.port;
            source = c.label.clone();
        }
        open_ports.push(json!({
            "host": c.host,
            "port": c.port,
            "label": c.label,
            "kind": c.kind,
            "processName": c.process_name,
            "isSystemProxy": c.is_system_proxy,
            "isProxyProcess": c.is_proxy_process,
            "latencyMs": c.latency_ms,
            "protocolVerified": c.protocol_verified,
        }));
    }

    let online = !verified.is_empty();
    let fallback_port = if custom_port > 0 { custom_port } else { 8888 };

    json!({
        "ok": true,
        "online": online,
        "detected": online,
        "host": active_host,
        "port": active_port,
        "activeHost": active_host,
        "activePort": active_port,
        "httpProxy": if !detected_http.is_empty() { detected_http } else { format!("http://{host}:{fallback_port}") },
        "socksProxy": if !detected_socks.is_empty() { detected_socks } else { format!("socks5://{host}:{fallback_port}") },
        "noProxy": "localhost,127.0.0.1,::1,*.local",
        "source": if !source.is_empty() { source } else { format!("未检测到通过协议验证的本地代理（当前配置 {host}:{fallback_port}）") },
        "systemProxyEnabled": system_proxy_enabled,
        "openPorts": open_ports,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn parses_windows_proxy_server_variants() {
        let single = parse_windows_proxy_server("127.0.0.1:7897");
        assert_eq!(single["httpHost"], "127.0.0.1");
        assert_eq!(single["httpPort"], 7897);

        let split = parse_windows_proxy_server("http=127.0.0.1:8080;https=127.0.0.1:8443;socks=127.0.0.1:10808");
        assert_eq!(split["httpPort"], 8080);
        assert_eq!(split["socksPort"], 10808);
    }

    #[test]
    fn probes_mock_socks5_and_http_mixed_proxy() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let h = thread::spawn(move || {
            for _ in 0..4 {
                if let Ok((mut s, _)) = listener.accept() {
                    let mut buf = [0u8; 64];
                    if let Ok(n) = s.read(&mut buf) {
                        if n >= 2 && buf[0] == 0x05 {
                            let _ = s.write_all(&[0x05, 0x00]);
                        } else if n >= 7 && buf.starts_with(b"CONNECT") {
                            let _ = s.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n");
                        }
                    }
                }
            }
        });
        let (kind, _) = probe_proxy_protocol("127.0.0.1", port, 500);
        assert_eq!(kind, "mixed");
        let st = detect_local_proxy_status("127.0.0.1", port);
        assert_eq!(st["online"], true);
        let _ = h.join();
    }
}
