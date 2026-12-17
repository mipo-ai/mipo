//! Cross-platform listening TCP port conflict scanner and safe process terminator.

use crate::platform::{command_hidden, force_kill_pid};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::net::TcpStream;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortProcessEntry {
    pub port: u16,
    pub pid: u32,
    pub process_name: String,
    pub listen_addr: String,
    pub protected_reason: String,
}

const PROTECTED_PROCESS_NAMES: &[&str] = &[
    "launchd",
    "systemd",
    "init",
    "kernel_task",
    "windowserver",
    "loginwindow",
    "system",
    "idle",
    "csrss.exe",
    "wininit.exe",
    "services.exe",
    "lsass.exe",
    "smss.exe",
    "mipo hub",
    "mipo-ai",
    "mipo-ai-host",
    "mipo ai",
    "mipo-ai-service",
    "mipo-sidecar-devstack",
];

pub fn check_tcp_port_open(port: u16) -> bool {
    if port == 0 {
        return false;
    }
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&addr, Duration::from_millis(120)).is_ok()
}

pub fn check_protected_pid(pid: u32, process_name: &str) -> Option<String> {
    if pid <= 1 {
        return Some("System init PID".into());
    }
    if pid == std::process::id() {
        return Some("MIPO DevStack sidecar process".into());
    }
    let lower = process_name.trim().to_ascii_lowercase();
    for &p in PROTECTED_PROCESS_NAMES {
        if lower == p || lower.starts_with("mipo-sidecar-") {
            return Some(format!("Protected process: {process_name}"));
        }
    }
    None
}

pub fn scan_listening_ports(filter_ports: &[u16]) -> Vec<PortProcessEntry> {
    let mut entries = scan_os_listening_ports();
    if !filter_ports.is_empty() {
        let wanted: BTreeSet<u16> = filter_ports.iter().copied().collect();
        entries.retain(|e| wanted.contains(&e.port));
    }
    entries.sort_by_key(|e| (e.port, e.pid));
    entries.dedup_by_key(|e| (e.port, e.pid));
    entries
}

pub fn default_dev_ports() -> Vec<u16> {
    vec![
        80, 443, 3000, 3306, 3307, 5173, 5353, 5432, 5672, 6379, 8000, 8025, 8080, 8081, 8082,
        8085, 8443, 8888, 9000, 11211, 11434, 15672, 27017,
    ]
}

pub fn kill_port_process(pid: u32, process_name: &str) -> Result<(), String> {
    if let Some(reason) = check_protected_pid(pid, process_name) {
        return Err(format!("Refusing to kill protected process ({reason})"));
    }
    force_kill_pid(pid)
}

fn scan_os_listening_ports() -> Vec<PortProcessEntry> {
    #[cfg(target_os = "macos")]
    {
        let Ok(out) = command_hidden("lsof")
            .args(["-nP", "-iTCP", "-sTCP:LISTEN", "-F", "pcn"])
            .output()
        else {
            return Vec::new();
        };
        return parse_lsof_f_output(&String::from_utf8_lossy(&out.stdout));
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(out) = command_hidden("ss").args(["-ltnp"]).output() {
            let parsed = parse_ss_output(&String::from_utf8_lossy(&out.stdout));
            if !parsed.is_empty() {
                return parsed;
            }
        }
        if let Ok(out) = command_hidden("lsof")
            .args(["-nP", "-iTCP", "-sTCP:LISTEN", "-F", "pcn"])
            .output()
        {
            return parse_lsof_f_output(&String::from_utf8_lossy(&out.stdout));
        }
        Vec::new()
    }
    #[cfg(target_os = "windows")]
    {
        let Ok(out) = command_hidden("netstat").args(["-ano", "-p", "TCP"]).output() else {
            return Vec::new();
        };
        let pid_names = read_windows_pid_names();
        parse_windows_netstat(&String::from_utf8_lossy(&out.stdout), &pid_names)
    }
}

pub fn parse_lsof_f_output(raw: &str) -> Vec<PortProcessEntry> {
    let mut out = Vec::new();
    let mut cur_pid: u32 = 0;
    let mut cur_cmd = String::new();
    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix('p') {
            cur_pid = rest.trim().parse().unwrap_or(0);
            cur_cmd.clear();
        } else if let Some(rest) = line.strip_prefix('c') {
            cur_cmd = rest.trim().to_string();
        } else if let Some(rest) = line.strip_prefix('n')
            && cur_pid > 0
            && let Some(port) = extract_trailing_port(rest.trim())
        {
            let prot = check_protected_pid(cur_pid, &cur_cmd).unwrap_or_default();
            out.push(PortProcessEntry {
                port,
                pid: cur_pid,
                process_name: cur_cmd.clone(),
                listen_addr: rest.trim().to_string(),
                protected_reason: prot,
            });
        }
    }
    out
}

pub fn parse_ss_output(raw: &str) -> Vec<PortProcessEntry> {
    let mut out = Vec::new();
    for line in raw.lines().skip(1) {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 5 {
            continue;
        }
        let local_addr = cols[3];
        let Some(port) = extract_trailing_port(local_addr) else {
            continue;
        };
        let proc_col = cols.get(5..).map(|s| s.join(" ")).unwrap_or_default();
        let pid = proc_col
            .split("pid=")
            .nth(1)
            .and_then(|s| s.split(',').next())
            .and_then(|s| s.trim().parse::<u32>().ok())
            .unwrap_or(0);
        let name = proc_col
            .split("((\"")
            .nth(1)
            .and_then(|s| s.split('"').next())
            .unwrap_or("")
            .to_string();
        if pid > 0 {
            let prot = check_protected_pid(pid, &name).unwrap_or_default();
            out.push(PortProcessEntry {
                port,
                pid,
                process_name: name,
                listen_addr: local_addr.to_string(),
                protected_reason: prot,
            });
        }
    }
    out
}

#[allow(dead_code)]
fn read_windows_pid_names() -> BTreeMap<u32, String> {
    let mut map = BTreeMap::new();
    let Ok(out) = command_hidden("tasklist")
        .args(["/FO", "CSV", "/NH"])
        .output()
    else {
        return map;
    };
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let parts: Vec<&str> = line.split("\",\"").collect();
        if parts.len() >= 2 {
            let name = parts[0].trim_matches('"').to_string();
            if let Ok(pid) = parts[1].trim_matches('"').trim().parse::<u32>() {
                map.insert(pid, name);
            }
        }
    }
    map
}

#[allow(dead_code)]
pub fn parse_windows_netstat(raw: &str, pid_names: &BTreeMap<u32, String>) -> Vec<PortProcessEntry> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() >= 5 && cols[0].eq_ignore_ascii_case("TCP") && cols[3].eq_ignore_ascii_case("LISTENING") {
            if let Some(port) = extract_trailing_port(cols[1])
                && let Ok(pid) = cols[4].parse::<u32>()
            {
                let name = pid_names.get(&pid).cloned().unwrap_or_default();
                let prot = check_protected_pid(pid, &name).unwrap_or_default();
                out.push(PortProcessEntry {
                    port,
                    pid,
                    process_name: name,
                    listen_addr: cols[1].to_string(),
                    protected_reason: prot,
                });
            }
        }
    }
    out
}

fn extract_trailing_port(endpoint: &str) -> Option<u16> {
    let cleaned = endpoint.split("->").next()?.trim();
    let port_str = cleaned.rsplit(':').next()?;
    port_str.parse::<u16>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lsof_ss_and_windows_netstat_and_guards_critical_pids() {
        let lsof = "p1234\ncnginx\nn127.0.0.1:8080\np1\nclaunchd\nn*:80\n";
        let entries = parse_lsof_f_output(lsof);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].port, 8080);
        assert_eq!(entries[0].process_name, "nginx");
        assert!(entries[0].protected_reason.is_empty());
        assert!(!entries[1].protected_reason.is_empty());
        assert!(kill_port_process(1, "launchd").is_err());

        let ss = "State Recv-Q Send-Q Local Address:Port Peer Address:Port Process\nLISTEN 0 511 127.0.0.1:6379 0.0.0.0:* users:((\"redis-server\",pid=900,fd=6))\n";
        let ss_entries = parse_ss_output(ss);
        assert_eq!(ss_entries.len(), 1);
        assert_eq!(ss_entries[0].port, 6379);
        assert_eq!(ss_entries[0].pid, 900);

        let mut names = BTreeMap::new();
        names.insert(444, "mysqld.exe".to_string());
        let win = "  TCP    127.0.0.1:3306         0.0.0.0:0              LISTENING       444\n";
        let win_entries = parse_windows_netstat(win, &names);
        assert_eq!(win_entries.len(), 1);
        assert_eq!(win_entries[0].process_name, "mysqld.exe");
    }
}
