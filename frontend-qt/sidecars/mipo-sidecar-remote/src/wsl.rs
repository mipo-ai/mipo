//! WSL path normalization, UNC/URI mapping, environment probing, directory listing,
//! CLI/app discovery, and workspace project scanning for `mipo.remote`.

use mipo_sidecar_rpc::find_binary;
#[cfg(windows)]
use mipo_sidecar_rpc::hide_console_window;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Debug, Default)]
pub struct WslPathInfo {
    pub is_wsl: bool,
    pub distro: String,
    pub linux_path: String,
    pub unc_path: String,
}

pub fn home_dir() -> PathBuf {
    if let Ok(h) = std::env::var("HOME")
        && !h.trim().is_empty()
    {
        return PathBuf::from(h);
    }
    if let Ok(h) = std::env::var("USERPROFILE")
        && !h.trim().is_empty()
    {
        return PathBuf::from(h);
    }
    PathBuf::from(".")
}

pub fn target_platform_name() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(windows) {
        "windows"
    } else {
        "linux"
    }
}

pub fn target_arch_name() -> &'static str {
    match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "x86_64" => "x64",
        other => other,
    }
}

pub fn is_test_mode() -> bool {
    if cfg!(test) {
        return true;
    }
    std::env::var("MIPO_TEST_MODE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

fn decode_wsl_cli_output(raw: &[u8]) -> String {
    if raw.is_empty() {
        return String::new();
    }
    let has_utf16_bom = raw.len() >= 2 && raw[0] == 0xFF && raw[1] == 0xFE;
    let txt = if has_utf16_bom || raw.contains(&0) {
        let start = if has_utf16_bom { 2 } else { 0 };
        let units: Vec<u16> = raw[start..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(raw).into_owned()
    };
    txt.strip_prefix('\u{FEFF}').unwrap_or(&txt).to_owned()
}

fn is_internal_docker_distro(name: &str) -> bool {
    let low = name.trim().to_ascii_lowercase();
    low == "docker-desktop" || low == "docker-desktop-data"
}

pub fn parse_wsl_distro_list_output(raw: &[u8]) -> Vec<String> {
    let decoded = decode_wsl_cli_output(raw);
    let mut distros = Vec::new();
    for line in decoded.split(['\r', '\n']) {
        let t = line.trim();
        if t.is_empty() || is_internal_docker_distro(t) {
            continue;
        }
        if !distros.iter().any(|d| d == t) {
            distros.push(t.to_owned());
        }
    }
    distros
}

pub fn normalize_linux_path(raw: &str) -> String {
    let mut s = raw.trim().replace('\\', "/");
    if s.is_empty() {
        return "/".to_owned();
    }
    if !s.starts_with('/') {
        s.insert(0, '/');
    }
    let mut parts: Vec<&str> = Vec::new();
    for seg in s.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            parts.pop();
        } else {
            parts.push(seg);
        }
    }
    if parts.is_empty() {
        "/".to_owned()
    } else {
        format!("/{}", parts.join("/"))
    }
}

pub fn parent_linux_path(linux_path: &str) -> String {
    let clean = normalize_linux_path(linux_path);
    if clean == "/" {
        return "/".to_owned();
    }
    match clean.rfind('/') {
        Some(idx) if idx > 0 => clean[..idx].to_owned(),
        _ => "/".to_owned(),
    }
}

pub fn build_wsl_unc_path(distro: &str, linux_path: &str, use_legacy_dollar: bool) -> String {
    let clean_distro = distro.trim();
    if clean_distro.is_empty() {
        return String::new();
    }
    let norm_linux = normalize_linux_path(linux_path);
    let host = if use_legacy_dollar {
        "wsl$"
    } else {
        "wsl.localhost"
    };
    let suffix = if norm_linux == "/" { "" } else { &norm_linux };
    format!("//{host}/{clean_distro}{suffix}")
}

pub fn parse_wsl_unc_path(raw: &str) -> WslPathInfo {
    let slash = raw.trim().replace('\\', "/");
    let low = slash.to_ascii_lowercase();
    let rest = if low.starts_with("//wsl.localhost/") {
        &slash["//wsl.localhost/".len()..]
    } else if low.starts_with("//wsl$/") {
        &slash["//wsl$/".len()..]
    } else {
        return WslPathInfo::default();
    };
    let (distro_raw, path_raw) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    let distro = distro_raw.trim();
    if distro.is_empty() {
        return WslPathInfo::default();
    }
    let linux_path = normalize_linux_path(path_raw);
    let unc_path = build_wsl_unc_path(distro, &linux_path, false);
    WslPathInfo {
        is_wsl: true,
        distro: distro.to_owned(),
        linux_path,
        unc_path,
    }
}

fn percent_encode(input: &str, allow_slash: bool) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for b in input.as_bytes() {
        let keep = matches!(
            *b,
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~'
        ) || (allow_slash && *b == b'/');
        if keep {
            out.push(*b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn build_vscode_remote_wsl_uri(distro: &str, linux_path: &str) -> String {
    let enc_distro = percent_encode(distro.trim(), false);
    let enc_path = percent_encode(&normalize_linux_path(linux_path), true);
    format!("vscode-remote://wsl+{enc_distro}{enc_path}")
}

fn uses_vscode_remote_uri(agent_id: &str) -> bool {
    matches!(agent_id, "cursor" | "antigravity" | "vscode")
}

pub fn build_desktop_open_project_command(
    agent_id: &str,
    project_path: &str,
    env_id: &str,
    distro: &str,
    app_path: &str,
    cli_path: &str,
    platform: &str,
) -> Value {
    let unc_info = parse_wsl_unc_path(project_path);
    let mut eff_distro = distro.trim().to_owned();
    if eff_distro.is_empty()
        && let Some(rest) = env_id.strip_prefix("wsl:")
    {
        eff_distro = rest.trim().to_owned();
    }
    if eff_distro.is_empty() && unc_info.is_wsl {
        eff_distro = unc_info.distro.clone();
    }
    let is_wsl = !eff_distro.is_empty() || env_id.starts_with("wsl:") || unc_info.is_wsl;
    let linux_target = if is_wsl {
        normalize_linux_path(if unc_info.is_wsl {
            &unc_info.linux_path
        } else {
            project_path
        })
    } else {
        project_path.trim().to_owned()
    };

    let launcher = if !cli_path.trim().is_empty() {
        cli_path.trim()
    } else {
        app_path.trim()
    };

    if platform == "macos" {
        let target_app = if !app_path.trim().is_empty() {
            app_path.trim()
        } else {
            agent_id
        };
        return json!({
            "ok": true,
            "mode": "mac-open",
            "program": "/usr/bin/open",
            "args": ["-a", target_app, project_path.trim()]
        });
    }

    if is_wsl && uses_vscode_remote_uri(agent_id) && !eff_distro.is_empty() {
        let uri = build_vscode_remote_wsl_uri(&eff_distro, &linux_target);
        let bin = if launcher.is_empty() { agent_id } else { launcher };
        return json!({
            "ok": true,
            "mode": "wsl-uri",
            "program": bin,
            "args": ["--folder-uri", uri],
            "uri": uri,
            "distro": eff_distro,
            "linuxPath": linux_target
        });
    }

    let target_path = if is_wsl && !eff_distro.is_empty() {
        build_wsl_unc_path(&eff_distro, &linux_target, false)
    } else {
        project_path.trim().to_owned()
    };
    let bin = if !app_path.trim().is_empty() {
        app_path.trim()
    } else {
        launcher
    };
    json!({
        "ok": !bin.is_empty(),
        "mode": if is_wsl { "wsl-unc" } else { "win-open" },
        "program": bin,
        "args": [target_path],
        "distro": eff_distro,
        "linuxPath": if is_wsl { linux_target } else { String::new() }
    })
}

pub fn find_remote_cli_executable(bin: &str) -> String {
    let home = home_dir().to_string_lossy().into_owned();
    #[cfg(windows)]
    {
        let appdata = std::env::var("APPDATA").unwrap_or_default();
        let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
        let extra = [
            format!("{appdata}\\npm"),
            format!("{local}\\Programs"),
            format!("{home}\\.local\\bin"),
            format!("{home}\\.cargo\\bin"),
            format!("{home}\\.npm-global"),
        ];
        for ext in ["", ".exe", ".cmd", ".bat"] {
            let name = format!("{bin}{ext}");
            let refs: Vec<&str> = extra.iter().map(String::as_str).collect();
            if let Some(p) = find_binary(&name, &refs) {
                return p.to_string_lossy().into_owned();
            }
        }
        String::new()
    }
    #[cfg(not(windows))]
    {
        let extra_owned = [
            "/opt/homebrew/bin".to_owned(),
            "/usr/local/bin".to_owned(),
            "/usr/bin".to_owned(),
            format!("{home}/.local/bin"),
            format!("{home}/.npm-global/bin"),
            format!("{home}/.cargo/bin"),
            "/Applications/ChatGPT.app/Contents/Resources/codex-cli/CodexCLI.app/Contents/MacOS"
                .to_owned(),
            "/Applications/ChatGPT.app/Contents/Resources/codex-cli/codex-path".to_owned(),
        ];
        let refs: Vec<&str> = extra_owned.iter().map(String::as_str).collect();
        find_binary(bin, &refs)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}

pub fn find_remote_app_bundle_path(bundle_names: &[&str]) -> String {
    #[cfg(target_os = "macos")]
    {
        let roots = [PathBuf::from("/Applications"), home_dir().join("Applications")];
        for root in &roots {
            for name in bundle_names {
                let cand = root.join(name);
                if cand.is_dir() {
                    return fs::canonicalize(&cand)
                        .unwrap_or(cand)
                        .to_string_lossy()
                        .into_owned();
                }
            }
        }
        String::new()
    }
    #[cfg(windows)]
    {
        crate::win_native::find_installed_app_exe(bundle_names)
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = bundle_names;
        String::new()
    }
}

pub fn is_remote_process_running_by_names(names: &[&str]) -> bool {
    #[cfg(target_os = "macos")]
    {
        for name in names {
            let clean = name.trim();
            if clean.is_empty() {
                continue;
            }
            if let Ok(st) = Command::new("/usr/bin/pgrep").args(["-i", "-x", clean]).status()
                && st.success()
            {
                return true;
            }
        }
        false
    }
    #[cfg(windows)]
    {
        crate::win_native::is_process_running_by_names(names)
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = names;
        false
    }
}

#[cfg(windows)]
pub fn detect_system_wsl_distros() -> Vec<String> {
    if is_test_mode() {
        return Vec::new();
    }
    let mut cmd = Command::new("wsl.exe");
    cmd.args(["-l", "-q"]);
    hide_console_window(&mut cmd);
    let Ok(out) = cmd.output() else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    parse_wsl_distro_list_output(&out.stdout)
}

fn resolve_wsl_home_for_distro(distro: &str) -> (String, String) {
    if distro.trim().is_empty() {
        return (String::new(), String::new());
    }
    #[allow(unused_mut)]
    let mut linux_home = String::new();
    #[cfg(windows)]
    {
        let mut cmd = Command::new("wsl.exe");
        cmd.args(["-d", distro, "--exec", "sh", "-lc", "printf %s \"$HOME\""]);
        hide_console_window(&mut cmd);
        if let Ok(out) = cmd.output()
            && out.status.success()
        {
            linux_home = decode_wsl_cli_output(&out.stdout).trim().to_owned();
        }
    }
    if linux_home.is_empty() || !linux_home.starts_with('/') {
        let unc_home_root = format!("//wsl.localhost/{distro}/home");
        if let Ok(rd) = fs::read_dir(&unc_home_root) {
            let mut users: Vec<String> = rd
                .flatten()
                .filter(|e| e.path().is_dir())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect();
            users.sort();
            if let Some(first) = users.first() {
                linux_home = format!("/home/{first}");
            } else {
                linux_home = "/home".to_owned();
            }
        } else {
            linux_home = "/home".to_owned();
        }
    }
    let norm = normalize_linux_path(&linux_home);
    let unc = build_wsl_unc_path(distro, &norm, false);
    (norm, unc)
}

fn resolve_existing_wsl_unc_path(distro: &str, linux_path: &str) -> String {
    let primary = build_wsl_unc_path(distro, linux_path, false);
    if Path::new(&primary).is_dir() {
        return primary;
    }
    let legacy = build_wsl_unc_path(distro, linux_path, true);
    if Path::new(&legacy).is_dir() {
        return legacy;
    }
    primary
}

pub fn scan_recent_workspace_projects() -> Vec<Value> {
    let home = home_dir();
    let roots = [
        home.join("project"),
        home.join("projects"),
        home.join("Projects"),
        home.join("workspace"),
        home.join("Workspace"),
        home.join("code"),
    ];
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for root in &roots {
        if !root.is_dir() {
            continue;
        }
        let Ok(rd) = fs::read_dir(root) else {
            continue;
        };
        let mut entries: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        entries.sort();
        for d in entries {
            let Some(name) = d.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if name.starts_with('.') {
                continue;
            }
            let canon = fs::canonicalize(&d)
                .unwrap_or_else(|_| d.clone())
                .to_string_lossy()
                .into_owned();
            if canon.is_empty() || !seen.insert(canon.clone()) {
                continue;
            }
            let is_git = Path::new(&canon).join(".git").exists();
            out.push(json!({
                "name": name,
                "path": canon,
                "isGit": is_git
            }));
            if out.len() >= 24 {
                return out;
            }
        }
    }
    out
}

pub fn probe_remote_environments() -> Vec<Value> {
    let mut envs = Vec::new();
    let home = home_dir().to_string_lossy().into_owned();
    #[cfg(windows)]
    {
        let mut drives = Vec::new();
        for letter in b'A'..=b'Z' {
            let drv = format!("{}:/", letter as char);
            if Path::new(&drv).exists() {
                drives.push(drv);
            }
        }
        envs.push(json!({
            "id": "native",
            "label": "Windows 本机",
            "kind": "windows",
            "homePath": home.replace('\\', "/"),
            "drives": drives
        }));
        for distro in detect_system_wsl_distros() {
            let (linux_home, unc_home) = resolve_wsl_home_for_distro(&distro);
            envs.push(json!({
                "id": format!("wsl:{distro}"),
                "label": format!("WSL: {distro}"),
                "kind": "wsl",
                "distro": distro,
                "homePath": linux_home,
                "uncHome": unc_home
            }));
        }
    }
    #[cfg(not(windows))]
    {
        let plat = target_platform_name();
        envs.push(json!({
            "id": "native",
            "label": if plat == "macos" { "macOS 本机" } else { "Linux 本机" },
            "kind": plat,
            "homePath": home
        }));
    }
    envs
}

fn build_directory_roots(envs: &[Value]) -> Vec<Value> {
    let mut roots = Vec::new();
    for env in envs {
        let eid = env["id"].as_str().unwrap_or("");
        let kind = env["kind"].as_str().unwrap_or("");
        roots.push(json!({
            "label": if kind == "wsl" { env["label"].as_str().unwrap_or("") } else { "主目录" },
            "path": env["homePath"].as_str().unwrap_or(""),
            "envId": eid,
            "distro": env["distro"].as_str().unwrap_or("")
        }));
        if let Some(drives) = env["drives"].as_array() {
            for dv in drives {
                if let Some(drv) = dv.as_str() {
                    roots.push(json!({
                        "label": drv,
                        "path": drv,
                        "envId": "native",
                        "distro": ""
                    }));
                }
            }
        }
    }
    roots
}

pub fn list_remote_directory(raw_path: &str, env_id: &str) -> Value {
    let mut clean_req = raw_path.trim().to_owned();
    let mut eff_env = if env_id.trim().is_empty() {
        "native".to_owned()
    } else {
        env_id.trim().to_owned()
    };
    let envs = probe_remote_environments();
    let roots = build_directory_roots(&envs);

    let unc_info = parse_wsl_unc_path(&clean_req);
    let mut distro = String::new();
    if let Some(rest) = eff_env.strip_prefix("wsl:") {
        distro = rest.trim().to_owned();
    } else if unc_info.is_wsl {
        distro = unc_info.distro.clone();
        eff_env = format!("wsl:{distro}");
    }
    #[cfg(windows)]
    {
        if distro.is_empty() && clean_req.starts_with('/') && !clean_req.starts_with("//") {
            let distros = detect_system_wsl_distros();
            if let Some(first) = distros.first() {
                distro = first.clone();
                eff_env = format!("wsl:{distro}");
            }
        }
    }

    if !distro.is_empty() {
        let mut target_linux = if unc_info.is_wsl {
            unc_info.linux_path
        } else {
            clean_req.clone()
        };
        if target_linux.is_empty() || target_linux == "~" {
            target_linux = resolve_wsl_home_for_distro(&distro).0;
        } else if let Some(rest) = target_linux.strip_prefix("~/") {
            let h = resolve_wsl_home_for_distro(&distro).0;
            target_linux = normalize_linux_path(&format!("{h}/{rest}"));
        } else {
            target_linux = normalize_linux_path(&target_linux);
        }
        let unc_dir = resolve_existing_wsl_unc_path(&distro, &target_linux);
        if !Path::new(&unc_dir).is_dir() {
            return json!({
                "ok": false,
                "errorCode": "DIR_NOT_FOUND",
                "message": format!("WSL({distro}) 目录不存在：{target_linux}")
            });
        }
        let mut entries: Vec<String> = fs::read_dir(&unc_dir)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().is_dir())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| !n.starts_with('.'))
            .collect();
        entries.sort();
        let dirs: Vec<Value> = entries
            .into_iter()
            .take(60)
            .map(|name| {
                let child_linux = if target_linux == "/" {
                    format!("/{name}")
                } else {
                    format!("{target_linux}/{name}")
                };
                let is_git = Path::new(&unc_dir).join(&name).join(".git").exists();
                json!({
                    "name": name,
                    "path": child_linux,
                    "uncPath": build_wsl_unc_path(&distro, &child_linux, false),
                    "envId": eff_env,
                    "distro": distro,
                    "isGit": is_git
                })
            })
            .collect();
        return json!({
            "ok": true,
            "currentPath": target_linux,
            "parentPath": parent_linux_path(&target_linux),
            "uncPath": unc_dir,
            "envId": eff_env,
            "distro": distro,
            "roots": roots,
            "dirs": dirs
        });
    }

    let home = home_dir().to_string_lossy().into_owned();
    if clean_req.is_empty() || clean_req == "~" {
        clean_req = home.clone();
    } else if let Some(rest) = clean_req.strip_prefix("~/") {
        clean_req = format!("{home}/{rest}");
    }
    let p = Path::new(&clean_req);
    if !p.is_dir() {
        return json!({
            "ok": false,
            "errorCode": "DIR_NOT_FOUND",
            "message": format!("目录不存在：{clean_req}")
        });
    }
    let canon_pb = fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let canon = canon_pb.to_string_lossy().into_owned();
    let parent = canon_pb
        .parent()
        .map(|pp| {
            fs::canonicalize(pp)
                .unwrap_or_else(|_| pp.to_path_buf())
                .to_string_lossy()
                .into_owned()
        })
        .unwrap_or_else(|| canon.clone());

    let mut entries: Vec<(String, PathBuf)> = fs::read_dir(&canon_pb)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .filter(|(n, _)| !n.starts_with('.'))
        .collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));

    let dirs: Vec<Value> = entries
        .into_iter()
        .take(60)
        .map(|(name, ep)| {
            let sub = fs::canonicalize(&ep)
                .unwrap_or_else(|_| ep.clone())
                .to_string_lossy()
                .into_owned();
            let is_git = ep.join(".git").exists();
            json!({
                "name": name,
                "path": sub,
                "envId": "native",
                "distro": "",
                "isGit": is_git
            })
        })
        .collect();

    json!({
        "ok": true,
        "currentPath": canon,
        "parentPath": parent,
        "envId": "native",
        "distro": "",
        "roots": roots,
        "dirs": dirs
    })
}

#[allow(unused_mut)]
pub fn scan_wsl_recent_projects() -> Vec<Value> {
    let mut out = Vec::new();
    #[cfg(windows)]
    {
        let mut seen = HashSet::new();
        for distro in detect_system_wsl_distros() {
            let (linux_home, _) = resolve_wsl_home_for_distro(&distro);
            for sub in ["project", "projects", "Projects", "workspace", "Workspace", "code"] {
                let linux_root = normalize_linux_path(&format!("{linux_home}/{sub}"));
                let unc_root = resolve_existing_wsl_unc_path(&distro, &linux_root);
                if !Path::new(&unc_root).is_dir() {
                    continue;
                }
                let Ok(rd) = fs::read_dir(&unc_root) else {
                    continue;
                };
                for entry in rd.flatten() {
                    if !entry.path().is_dir() {
                        continue;
                    }
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if name.starts_with('.') {
                        continue;
                    }
                    let linux_proj = format!("{linux_root}/{name}");
                    let key = format!("{distro}:{linux_proj}");
                    if !seen.insert(key) {
                        continue;
                    }
                    let is_git = entry.path().join(".git").exists();
                    out.push(json!({
                        "name": name,
                        "path": linux_proj,
                        "uncPath": build_wsl_unc_path(&distro, &linux_proj, false),
                        "envId": format!("wsl:{distro}"),
                        "distro": distro,
                        "isGit": is_git
                    }));
                    if out.len() >= 12 {
                        return out;
                    }
                }
            }
        }
    }
    out
}

#[allow(unused_mut)]
pub fn list_wsl_home_directories() -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    #[cfg(windows)]
    {
        for distro in detect_system_wsl_distros() {
            let (_, unc_home) = resolve_wsl_home_for_distro(&distro);
            if !unc_home.is_empty() && Path::new(&unc_home).is_dir() {
                out.push((unc_home, format!("wsl:{distro}"), distro));
            }
        }
    }
    out
}

pub fn open_project_in_remote_desktop(
    agent_id: &str,
    project_path: &str,
    env_id: &str,
    distro: &str,
    app_path: &str,
    cli_path: &str,
    custom_app_name: &str,
) -> Value {
    if project_path.trim().is_empty() {
        return json!({
            "ok": false,
            "errorCode": "EMPTY_PROJECT_DIR",
            "message": "请先选择要打开的项目目录"
        });
    }
    let platform = target_platform_name();
    let eff_app = if custom_app_name.trim().is_empty() {
        app_path
    } else {
        custom_app_name.trim()
    };
    let cmd = build_desktop_open_project_command(
        agent_id,
        project_path,
        env_id,
        distro,
        eff_app,
        cli_path,
        platform,
    );
    if !cmd["ok"].as_bool().unwrap_or(false) {
        return json!({
            "ok": false,
            "errorCode": "TARGET_APP_NOT_FOUND",
            "message": "未找到桌面应用可执行程序，请先在本机安装对应应用"
        });
    }
    let program = cmd["program"].as_str().unwrap_or("").to_owned();
    let args: Vec<String> = cmd["args"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();

    if !is_test_mode() {
        let mut c = Command::new(&program);
        c.args(&args);
        if c.spawn().is_err() {
            return json!({
                "ok": false,
                "errorCode": "LAUNCH_FAILED",
                "message": format!("无法通过桌面端打开目录：{program}")
            });
        }
    }
    let res_distro = cmd["distro"].as_str().unwrap_or("");
    let eff_env = if env_id.trim().is_empty() {
        "native"
    } else {
        env_id.trim()
    };
    let msg = if res_distro.is_empty() {
        format!("已在远程桌面端打开项目：{}", project_path.trim())
    } else {
        format!("已通过 WSL ({res_distro}) 在远程桌面端打开：{}", project_path.trim())
    };
    json!({
        "ok": true,
        "launched": true,
        "mode": cmd["mode"],
        "program": program,
        "args": args,
        "projectDir": project_path.trim(),
        "envId": eff_env,
        "distro": res_distro,
        "message": msg
    })
}
