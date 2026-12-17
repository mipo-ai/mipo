//! Cross-platform local developer/browser/AI/desktop application scanner shared by DevProxy & AppGuard.

#[cfg(windows)]
use crate::hide_console_window;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AppProfile {
    pub category: &'static str,
    pub category_label: &'static str,
    pub recommended_mode: &'static str,
    pub target_group: &'static str,
    pub optimization_note: &'static str,
    pub dev_enhanced: bool,
    pub inject_chromium_flag: bool,
    pub priority: i32,
}

/// Classify a local application into the canonical 5 DevProxy UI categories:
/// `ide`, `api_dev`, `browser`, `desktop_app`, `general`.
pub(crate) fn classify_system_app(name: &str, exe: &str, bundle_id: &str) -> AppProfile {
    let hay = format!(
        "{} {} {}",
        name.to_ascii_lowercase(),
        exe.to_ascii_lowercase(),
        bundle_id.to_ascii_lowercase()
    );
    let has_any = |kws: &[&str]| kws.iter().any(|k| hay.contains(k));

    if has_any(&[
        "antigravity", "cursor", "windsurf", "trae", "visual studio code", "vscode", "zed",
        "xcode", "jetbrains", "intellij", "pycharm", "webstorm", "goland", "clion", "rider",
        "phpstorm", "rubymine", "rustrover", "android studio", "sublime", "openide", "fleet",
        "neovide", "devenv", "hbuilder", "kiro", "qoder",
    ]) || name.eq_ignore_ascii_case("code")
        || exe.eq_ignore_ascii_case("code")
        || exe.eq_ignore_ascii_case("code.exe")
        || exe.eq_ignore_ascii_case("idea64.exe")
        || exe.eq_ignore_ascii_case("studio64.exe")
    {
        return AppProfile {
            category: "ide",
            category_label: "代码 IDE",
            recommended_mode: "dev_enhanced",
            target_group: "dev",
            optimization_note: "注入 HTTP/HTTPS/SOCKS5 + Node 代理变量",
            dev_enhanced: true,
            inject_chromium_flag: has_any(&[
                "code", "cursor", "windsurf", "trae", "antigravity", "kiro", "qoder", "openide",
            ]),
            priority: 1,
        };
    }

    if has_any(&[
        "chrome", "chromium", "edge", "msedge", "brave", "arc", "firefox", "safari", "opera",
        "vivaldi", "zen browser", "dia", "tor browser", "orion", "sigmaos", "comet", "qqbrowser",
        "360chrome", "centbrowser", "waterfox", "librewolf",
    ]) {
        return AppProfile {
            category: "browser",
            category_label: "浏览器",
            recommended_mode: "proxy",
            target_group: "browser",
            optimization_note: "注入 --proxy-server 与环境变量",
            dev_enhanced: false,
            inject_chromium_flag: !has_any(&["firefox", "safari", "waterfox", "librewolf", "zen browser", "orion"]),
            priority: 3,
        };
    }

    if has_any(&[
        "postman", "apifox", "insomnia", "bruno", "hoppscotch", "docker", "orbstack",
        "github desktop", "sourcetree", "fork", "iterm", "warp", "kitty", "alacritty",
        "wezterm", "terminal", "datagrip", "tableplus", "navicat", "dbeaver", "powershell",
        "tabby", "electerm", "finalshell", "xshell", "mobaxterm", "termux", "termius",
        "rapidapi", "yaak", "httpie", "wireshark", "mongodb compass", "redis insight",
        "another redis", "sequel", "pgadmin",
    ]) || exe.eq_ignore_ascii_case("wt.exe")
    {
        return AppProfile {
            category: "api_dev",
            category_label: "终端与接口",
            recommended_mode: "dev_enhanced",
            target_group: "dev",
            optimization_note: "注入调试代理与开发环境变量",
            dev_enhanced: true,
            inject_chromium_flag: has_any(&[
                "postman", "apifox", "insomnia", "bruno", "github", "docker", "tabby", "electerm",
                "compass", "termius",
            ]),
            priority: 2,
        };
    }

    if has_any(&[
        "chatgpt", "claude", "codex", "deepseek", "ollama", "lm studio", "cherry studio",
        "workbuddy", "poe", "perplexity", "kimi", "doubao", "chatbox", "jan", "anythingllm",
        "slack", "discord", "telegram", "notion", "obsidian", "figma", "linear", "feishu",
        "lark", "wechat", "weixin", "qq", "dingtalk", "zoom", "whatsapp", "teams", "spotify",
        "steam", "epic games", "raycast", "craft", "logseq", "typora", "yuque", "wps",
        "thunderbird", "spark", "mailspring", "skype", "line", "signal", "viber", "twitter",
    ]) {
        let is_ai = has_any(&[
            "chatgpt", "claude", "codex", "deepseek", "ollama", "lm studio", "cherry studio",
            "workbuddy", "poe", "perplexity", "kimi", "doubao", "chatbox", "jan", "anythingllm",
        ]);
        return AppProfile {
            category: "desktop_app",
            category_label: "桌面客户端",
            recommended_mode: if is_ai { "dev_enhanced" } else { "proxy" },
            target_group: if is_ai { "ai" } else { "desktop" },
            optimization_note: if is_ai {
                "注入全协议代理环境变量并启用 Chromium 标志"
            } else {
                "进程级代理环境变量注入"
            },
            dev_enhanced: is_ai,
            inject_chromium_flag: is_ai
                || has_any(&[
                    "slack", "discord", "notion", "obsidian", "figma", "feishu", "lark", "linear",
                    "teams", "spotify",
                ]),
            priority: if is_ai { 2 } else { 4 },
        };
    }

    AppProfile {
        category: "general",
        category_label: "其他",
        recommended_mode: "proxy",
        target_group: "general",
        optimization_note: "进程级代理环境变量注入",
        dev_enhanced: false,
        inject_chromium_flag: false,
        priority: 50,
    }
}

pub(crate) fn is_excluded_utility(name: &str, exe: &str, bundle_id: &str) -> bool {
    let hay = format!(
        "{} {} {}",
        name.to_ascii_lowercase(),
        exe.to_ascii_lowercase(),
        bundle_id.to_ascii_lowercase()
    );
    if [
        "mipo", "clash", "mihomo", "proxybridge", "v2ray", "surge", "shadowrocket", "flclash",
        "stash", "loon", "quantumult", "sing-box", "hiddify", "nekoray", "nekobox",
        "proxifier", "uninstall", "unins000", "unins", "updater", "update.exe", "crashpad",
        "crashreporter", "helper", "installhelper", "installer", "elevate", "squirrel",
        "setup.exe", "vcredist", "dxsetup", "msiexec", "rundll32", "regsvr32", "conhost",
        "wscript", "cscript", "maintenancetool", "createdump", "qtwebengineprocess",
        "notification_helper", "chrome_pwa_launcher", "app-builder", "7za.exe", "7z.exe",
        "rg.exe", "ptyhost", "arpproducticon", "eula.exe", "mipo-app-runtime", "mipo-sidecar",
    ]
    .iter()
    .any(|kw| hay.contains(kw))
    {
        return true;
    }

    // Exclude noisy built-in macOS Apple system apps except Safari, Terminal, Xcode.
    let bid = bundle_id.to_ascii_lowercase();
    if bid.starts_with("com.apple.")
        && !matches!(
            bid.as_str(),
            "com.apple.safari" | "com.apple.terminal" | "com.apple.dt.xcode"
        )
    {
        return true;
    }

    false
}

#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PeBinaryInfo {
    pub is_dll: bool,
    pub has_entry_point: bool,
    pub subsystem: u16,
}

/// Parses standard COFF/PE32/PE32+ header fields to verify launchable Windows executables
/// and reject DLLs or resource-only MSI icon stubs (e.g. `ARPPRODUCTICON.exe`).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn parse_pe_binary_info(header: &[u8]) -> Option<PeBinaryInfo> {
    if header.len() < 0x40 || &header[0..2] != b"MZ" {
        return None;
    }
    let e_lfanew = u32::from_le_bytes(header[0x3C..0x40].try_into().ok()?) as usize;
    if e_lfanew.checked_add(24)? > header.len() {
        return None;
    }
    if &header[e_lfanew..e_lfanew + 4] != b"PE\0\0" {
        return None;
    }
    let coff = e_lfanew + 4;
    let characteristics = u16::from_le_bytes(header[coff + 18..coff + 20].try_into().ok()?);
    let size_of_optional_header =
        u16::from_le_bytes(header[coff + 16..coff + 18].try_into().ok()?) as usize;
    let opt = coff + 20;
    if size_of_optional_header < 72 || opt.checked_add(72)? > header.len() {
        return None;
    }
    let magic = u16::from_le_bytes(header[opt..opt + 2].try_into().ok()?);
    if magic != 0x10B && magic != 0x20B {
        return None;
    }
    let entry_point = u32::from_le_bytes(header[opt + 16..opt + 20].try_into().ok()?);
    let subsystem = u16::from_le_bytes(header[opt + 68..opt + 70].try_into().ok()?);
    const IMAGE_FILE_EXECUTABLE_IMAGE: u16 = 0x0002;
    const IMAGE_FILE_DLL: u16 = 0x2000;
    if (characteristics & IMAGE_FILE_EXECUTABLE_IMAGE) == 0 {
        return None;
    }
    Some(PeBinaryInfo {
        is_dll: (characteristics & IMAGE_FILE_DLL) != 0,
        has_entry_point: entry_point != 0,
        subsystem,
    })
}

#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn is_allowed_console_terminal_exe(exe_name: &str) -> bool {
    let low = exe_name.trim().to_ascii_lowercase();
    matches!(
        low.as_str(),
        "wt.exe"
            | "windowsterminal.exe"
            | "pwsh.exe"
            | "powershell.exe"
            | "alacritty.exe"
            | "wezterm.exe"
            | "wezterm-gui.exe"
            | "kitty.exe"
            | "tabby.exe"
            | "warp.exe"
            | "hyper.exe"
    )
}

#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn is_valid_windows_app_pe(header: &[u8], allow_console_terminal: bool) -> bool {
    let Some(info) = parse_pe_binary_info(header) else {
        return false;
    };
    if info.is_dll || !info.has_entry_point {
        return false;
    }
    const IMAGE_SUBSYSTEM_WINDOWS_GUI: u16 = 2;
    const IMAGE_SUBSYSTEM_WINDOWS_CUI: u16 = 3;
    match info.subsystem {
        IMAGE_SUBSYSTEM_WINDOWS_GUI => true,
        IMAGE_SUBSYSTEM_WINDOWS_CUI => allow_console_terminal,
        _ => false,
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn sanitize_app_display_name(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .trim_matches(|c: char| c == '\0' || c.is_whitespace())
        .chars()
        .filter(|c| !c.is_control())
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() || trimmed.contains('\u{FFFD}') {
        return None;
    }
    let low = trimmed.to_ascii_lowercase();
    if low.starts_with("ms-resource:") || low.starts_with("@{") {
        return None;
    }
    if trimmed.starts_with('{') && trimmed.ends_with('}') {
        return None;
    }
    if low.ends_with(".dll") || low.ends_with(".msi") || low.ends_with(".inf") {
        return None;
    }
    if trimmed.chars().count() < 2 && !trimmed.eq_ignore_ascii_case("r") {
        return None;
    }
    Some(trimmed.to_owned())
}

#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn is_windows_non_app_exe_path(path_str: &str) -> bool {
    let norm = path_str.trim().replace('\\', "/").to_ascii_lowercase();
    if norm.is_empty() {
        return true;
    }
    [
        "/windows/installer/",
        "/windows/winsxs/",
        "/windows/servicing/",
        "/windows/microsoft.net/",
        "/windows/temp/",
        "/windows/system32/",
        "/windows/syswow64/",
        "/program files/common files/",
        "/program files (x86)/common files/",
        "/package cache/",
    ]
    .iter()
    .any(|frag| norm.contains(frag))
}

#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn is_non_app_uninstall_record(
    display_name: &str,
    system_component: Option<u32>,
    parent_key_name: &str,
    release_type: &str,
    has_uninstall_string: bool,
) -> bool {
    if system_component == Some(1) {
        return true;
    }
    if !parent_key_name.trim().is_empty() || !release_type.trim().is_empty() {
        return true;
    }
    if !has_uninstall_string {
        return true;
    }
    let low = display_name.to_ascii_lowercase();
    [
        "microsoft visual c++",
        "microsoft .net",
        "windows software development kit",
        "windows sdk",
        "windows driver",
        "redistributable",
        "webview2",
        "click-to-run",
        "update health",
        "nvidia ",
        "amd ",
        "intel(r) ",
        "realtek ",
        "vulkan",
        "directx",
        "openal",
        "physx",
        "winpcap",
        "npcap",
        "bonjour",
        "host pack",
        "targeting pack",
        "intellisense",
        "language pack",
        "hotfix",
        "security update",
        "update for ",
        "运行库",
        "驱动",
        "组件",
        "补丁",
        "卸载",
    ]
    .iter()
    .any(|kw| low.contains(kw))
}

#[allow(dead_code)]
pub(crate) fn expand_win_env_vars(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after_first = &rest[start + 1..];
        if let Some(end) = after_first.find('%') {
            let var_name = &after_first[..end];
            if !var_name.is_empty()
                && let Some((_, val)) = std::env::vars().find(|(k, _)| k.eq_ignore_ascii_case(var_name))
            {
                out.push_str(&val);
                rest = &after_first[end + 1..];
                continue;
            }
            out.push('%');
            out.push_str(var_name);
            out.push('%');
            rest = &after_first[end + 1..];
        } else {
            out.push('%');
            rest = after_first;
            break;
        }
    }
    out.push_str(rest);
    out
}

#[allow(dead_code)]
fn decode_utf16le_cstring(slice: &[u8]) -> Option<String> {
    if slice.len() < 2 {
        return None;
    }
    let mut units = Vec::new();
    for pair in slice.chunks_exact(2) {
        let u = u16::from_le_bytes([pair[0], pair[1]]);
        if u == 0 {
            break;
        }
        units.push(u);
    }
    if units.is_empty() {
        return None;
    }
    String::from_utf16(&units).ok().map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}

#[allow(dead_code)]
fn decode_ascii_cstring(slice: &[u8]) -> Option<String> {
    let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
    let raw = &slice[..end];
    if raw.is_empty() {
        return None;
    }
    std::str::from_utf8(raw).ok().map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}

/// Extracts a target `.exe` path from a Windows `[MS-SHLLINK]` `.lnk` file without spawning PowerShell.
#[allow(dead_code)]
pub(crate) fn parse_lnk_target_exe(bytes: &[u8]) -> Option<String> {
    if bytes.len() < 0x4C {
        return None;
    }
    let header_size = u32::from_le_bytes(bytes[0..4].try_into().ok()?);
    if header_size != 0x4C {
        return None;
    }
    let link_flags = u32::from_le_bytes(bytes[0x14..0x18].try_into().ok()?);
    const HAS_LINK_TARGET_ID_LIST: u32 = 0x01;
    const HAS_LINK_INFO: u32 = 0x02;

    let mut pos = 0x4Cusize;
    if (link_flags & HAS_LINK_TARGET_ID_LIST) != 0 {
        if pos + 2 > bytes.len() {
            return None;
        }
        let id_list_size = u16::from_le_bytes(bytes[pos..pos + 2].try_into().ok()?) as usize;
        pos = pos.checked_add(2 + id_list_size)?;
    }
    if (link_flags & HAS_LINK_INFO) == 0 || pos + 28 > bytes.len() {
        return None;
    }
    let info_size = u32::from_le_bytes(bytes[pos..pos + 4].try_into().ok()?) as usize;
    let info_header_size = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().ok()?) as usize;
    let info_flags = u32::from_le_bytes(bytes[pos + 8..pos + 12].try_into().ok()?);
    let info_end = pos.checked_add(info_size)?.min(bytes.len());
    if info_size < 28 || (info_flags & 0x01) == 0 {
        return None;
    }
    let info_slice = &bytes[pos..info_end];

    let base_unicode = if info_header_size >= 0x24 && info_slice.len() >= 0x24 {
        let off = u32::from_le_bytes(info_slice[0x1C..0x20].try_into().ok()?) as usize;
        if off > 0 && off < info_slice.len() {
            decode_utf16le_cstring(&info_slice[off..])
        } else {
            None
        }
    } else {
        None
    };
    let suffix_unicode = if info_header_size >= 0x24 && info_slice.len() >= 0x24 {
        let off = u32::from_le_bytes(info_slice[0x20..0x24].try_into().ok()?) as usize;
        if off > 0 && off < info_slice.len() {
            decode_utf16le_cstring(&info_slice[off..])
        } else {
            None
        }
    } else {
        None
    };

    let base_path = base_unicode.or_else(|| {
        let off = u32::from_le_bytes(info_slice[0x10..0x14].try_into().ok()?) as usize;
        if off > 0 && off < info_slice.len() {
            decode_ascii_cstring(&info_slice[off..])
        } else {
            None
        }
    })?;
    let suffix = suffix_unicode.or_else(|| {
        let off = u32::from_le_bytes(info_slice[0x18..0x1C].try_into().ok()?) as usize;
        if off > 0 && off < info_slice.len() {
            decode_ascii_cstring(&info_slice[off..])
        } else {
            None
        }
    });
    let combined = match suffix {
        Some(suf) if !suf.is_empty() && !base_path.to_ascii_lowercase().ends_with(".exe") => {
            if base_path.ends_with('\\') || base_path.ends_with('/') {
                format!("{base_path}{suf}")
            } else {
                format!("{base_path}\\{suf}")
            }
        }
        _ => base_path,
    };
    if combined.to_ascii_lowercase().ends_with(".exe") && !combined.contains('\u{FFFD}') {
        Some(combined)
    } else {
        None
    }
}

fn running_process_names() -> HashSet<String> {
    let mut set = HashSet::new();
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        if let Ok(out) = Command::new("/bin/ps").args(["-A", "-o", "comm="]).output()
            && out.status.success()
        {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                let t = line.trim();
                if t.is_empty() {
                    continue;
                }
                set.insert(t.to_ascii_lowercase());
                if let Some(base) = Path::new(t).file_name().and_then(|s| s.to_str()) {
                    set.insert(base.to_ascii_lowercase());
                }
            }
        }
    }
    #[cfg(windows)]
    {
        for (_, path) in win_running_process_paths() {
            let low = path.to_ascii_lowercase();
            set.insert(low.clone());
            if let Some(base) = Path::new(&path).file_name().and_then(|s| s.to_str()) {
                let b = base.to_ascii_lowercase();
                set.insert(b.clone());
                if let Some(stem) = b.strip_suffix(".exe") {
                    set.insert(stem.to_owned());
                }
            }
        }
    }
    set
}

#[cfg(target_os = "macos")]
fn extract_plist_key(xml: &str, key: &str) -> String {
    let needle = format!("<key>{key}</key>");
    let Some(idx) = xml.find(&needle) else {
        return String::new();
    };
    let rest = &xml[idx + needle.len()..];
    let Some(s_start) = rest.find("<string>") else {
        return String::new();
    };
    let after = &rest[s_start + 8..];
    let Some(s_end) = after.find("</string>") else {
        return String::new();
    };
    after[..s_end].trim().to_owned()
}

#[cfg(target_os = "macos")]
fn scan_mac_app_bundle(
    p: &Path,
    allow_general: bool,
    running: &HashSet<String>,
    seen_exe: &mut HashSet<String>,
    discovered: &mut Vec<(i32, String, Value)>,
) {
    if p.extension().and_then(|e| e.to_str()) != Some("app") || !p.is_dir() {
        return;
    }
    let base_name = p
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_owned();
    let plist_path = p.join("Contents/Info.plist");
    let plist_text = fs::read_to_string(&plist_path).unwrap_or_default();
    let mut exe_name = extract_plist_key(&plist_text, "CFBundleExecutable");
    let display_name = extract_plist_key(&plist_text, "CFBundleDisplayName");
    let bundle_name = extract_plist_key(&plist_text, "CFBundleName");
    let bundle_id = extract_plist_key(&plist_text, "CFBundleIdentifier");
    let version = extract_plist_key(&plist_text, "CFBundleShortVersionString");

    let macos_dir = p.join("Contents/MacOS");
    let exe_path = if !exe_name.is_empty() && macos_dir.join(&exe_name).is_file() {
        macos_dir.join(&exe_name)
    } else if !base_name.is_empty() && macos_dir.join(&base_name).is_file() {
        exe_name = base_name.clone();
        macos_dir.join(&base_name)
    } else {
        match fs::read_dir(&macos_dir)
            .ok()
            .and_then(|mut it| it.find_map(|e| e.ok().map(|x| x.path()).filter(|x| x.is_file())))
        {
            Some(found) => {
                exe_name = found
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_owned();
                found
            }
            None => return,
        }
    };

    let canon = fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let key = canon.to_string_lossy().into_owned();
    if !seen_exe.insert(key) {
        return;
    }
    let ui_name = if !base_name.is_empty() {
        base_name.clone()
    } else if !display_name.is_empty() {
        display_name
    } else if !bundle_name.is_empty() {
        bundle_name
    } else {
        exe_name.clone()
    };
    if is_excluded_utility(&ui_name, &exe_name, &bundle_id) {
        return;
    }
    let profile = classify_system_app(&ui_name, &exe_name, &bundle_id);
    if profile.category == "general" && !allow_general {
        return;
    }
    let exe_str = exe_path.to_string_lossy().into_owned();
    let is_running = running.contains(&exe_name.to_ascii_lowercase())
        || running.contains(&base_name.to_ascii_lowercase())
        || running.contains(&exe_str.to_ascii_lowercase());
    let id = if !bundle_id.is_empty() {
        bundle_id.clone()
    } else {
        format!("mac.{}", base_name.to_ascii_lowercase().replace(' ', "-"))
    };
    let item = json!({
        "id": id,
        "name": ui_name,
        "processName": exe_name,
        "bundleId": bundle_id,
        "bundlePath": p.to_string_lossy(),
        "executablePath": exe_str,
        "version": if version.is_empty() { "1.0" } else { version.as_str() },
        "category": profile.category,
        "categoryLabel": profile.category_label,
        "recommendedMode": profile.recommended_mode,
        "targetGroup": profile.target_group,
        "optimizationNote": profile.optimization_note,
        "devEnhanced": profile.dev_enhanced,
        "injectChromiumFlag": profile.inject_chromium_flag,
        "priority": profile.priority,
        "running": is_running,
    });
    discovered.push((profile.priority, ui_name.to_ascii_lowercase(), item));
}

#[cfg(windows)]
fn win_running_process_paths() -> Vec<(String, String)> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;

    const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const INVALID_HANDLE_VALUE: isize = -1;

    #[repr(C)]
    struct ProcessEntry32W {
        dw_size: u32,
        cnt_usage: u32,
        th32_process_id: u32,
        th32_default_heap_id: usize,
        th32_module_id: u32,
        cnt_threads: u32,
        th32_parent_process_id: u32,
        pc_pri_class_base: i32,
        dw_flags: u32,
        sz_exe_file: [u16; 260],
    }

    unsafe extern "system" {
        fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> isize;
        fn Process32FirstW(snapshot: isize, entry: *mut ProcessEntry32W) -> i32;
        fn Process32NextW(snapshot: isize, entry: *mut ProcessEntry32W) -> i32;
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
        fn QueryFullProcessImageNameW(
            process: isize,
            flags: u32,
            exe_name: *mut u16,
            size: *mut u32,
        ) -> i32;
        fn CloseHandle(handle: isize) -> i32;
    }

    let mut out = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == 0 || snap == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut entry = ProcessEntry32W {
            dw_size: std::mem::size_of::<ProcessEntry32W>() as u32,
            cnt_usage: 0,
            th32_process_id: 0,
            th32_default_heap_id: 0,
            th32_module_id: 0,
            cnt_threads: 0,
            th32_parent_process_id: 0,
            pc_pri_class_base: 0,
            dw_flags: 0,
            sz_exe_file: [0u16; 260],
        };
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, entry.th32_process_id);
                let mut resolved_path = String::new();
                if proc != 0 && proc != INVALID_HANDLE_VALUE {
                    let mut buf = [0u16; 520];
                    let mut len = buf.len() as u32;
                    if QueryFullProcessImageNameW(proc, 0, buf.as_mut_ptr(), &mut len) != 0
                        && len > 0
                    {
                        resolved_path = OsString::from_wide(&buf[..len as usize])
                            .to_string_lossy()
                            .into_owned();
                    }
                    CloseHandle(proc);
                }
                if resolved_path.is_empty() {
                    let z_len = entry
                        .sz_exe_file
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(entry.sz_exe_file.len());
                    if z_len > 0 {
                        resolved_path = OsString::from_wide(&entry.sz_exe_file[..z_len])
                            .to_string_lossy()
                            .into_owned();
                    }
                }
                if !resolved_path.is_empty() {
                    let stem = Path::new(&resolved_path)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_owned();
                    if !stem.is_empty() {
                        out.push((stem, resolved_path));
                    }
                }
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    out
}

#[cfg(windows)]
fn extract_win_registry_exe_path(raw: &str) -> Option<PathBuf> {
    let mut s = raw.trim().to_owned();
    if s.is_empty() {
        return None;
    }
    if let Some(stripped) = s.strip_prefix('"') {
        if let Some(end) = stripped.find('"') {
            s = stripped[..end].to_owned();
        }
    } else if let Some(comma) = s.rfind(',') {
        // DisplayIcon often looks like `C:\Path\App.exe,0`
        let tail = s[comma + 1..].trim();
        if tail.chars().all(|c| c.is_ascii_digit() || c == '-') {
            s = s[..comma].trim().to_owned();
        }
    }
    let lower = s.to_ascii_lowercase();
    if let Some(idx) = lower.find(".exe") {
        let candidate = s[..idx + 4].trim_matches('"').trim();
        let p = PathBuf::from(candidate);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

#[cfg(windows)]
fn find_primary_exe_in_dir(dir: &Path, display_name: &str) -> Option<PathBuf> {
    let rd = fs::read_dir(dir).ok()?;
    let norm_name = display_name
        .to_ascii_lowercase()
        .replace([' ', '-', '_'], "");
    let mut fallback: Option<PathBuf> = None;
    for entry in rd.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let is_exe = p
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"));
        if !is_exe {
            continue;
        }
        let fname = p
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if is_excluded_utility(&fname, &fname, "") {
            continue;
        }
        let stem = p
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .replace([' ', '-', '_'], "");
        if !norm_name.is_empty() && (stem == norm_name || norm_name.contains(&stem) || stem.contains(&norm_name)) {
            return Some(p);
        }
        if fallback.is_none() {
            fallback = Some(p);
        }
    }
    fallback
}

#[cfg(windows)]
mod win_reg {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    pub const HKEY_CURRENT_USER: isize = 0x8000_0001_u32 as i32 as isize;
    pub const HKEY_LOCAL_MACHINE: isize = 0x8000_0002_u32 as i32 as isize;
    pub const KEY_READ: u32 = 0x0002_0019;
    pub const KEY_WOW64_64KEY: u32 = 0x0100;
    pub const KEY_WOW64_32KEY: u32 = 0x0200;
    const REG_SZ: u32 = 1;
    const REG_EXPAND_SZ: u32 = 2;
    const REG_DWORD: u32 = 4;
    const ERROR_SUCCESS: i32 = 0;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegOpenKeyExW(
            hkey: isize,
            lp_sub_key: *const u16,
            ul_options: u32,
            sam_desired: u32,
            phk_result: *mut isize,
        ) -> i32;
        fn RegEnumKeyExW(
            hkey: isize,
            dw_index: u32,
            lp_name: *mut u16,
            lpcch_name: *mut u32,
            lp_reserved: *mut u32,
            lp_class: *mut u16,
            lpcch_class: *mut u32,
            lpft_last_write_time: *mut u64,
        ) -> i32;
        fn RegQueryValueExW(
            hkey: isize,
            lp_value_name: *const u16,
            lp_reserved: *mut u32,
            lp_type: *mut u32,
            lp_data: *mut u8,
            lpcb_data: *mut u32,
        ) -> i32;
        fn RegCloseKey(hkey: isize) -> i32;
    }

    pub struct RegKeyGuard(pub isize);
    impl Drop for RegKeyGuard {
        fn drop(&mut self) {
            if self.0 != 0 {
                unsafe {
                    RegCloseKey(self.0);
                }
            }
        }
    }

    fn to_wide_z(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    pub fn open_key(root: isize, sub_key: &str, sam: u32) -> Option<RegKeyGuard> {
        let w = to_wide_z(sub_key);
        let mut handle: isize = 0;
        let rc = unsafe { RegOpenKeyExW(root, w.as_ptr(), 0, sam, &mut handle) };
        if rc == ERROR_SUCCESS && handle != 0 {
            Some(RegKeyGuard(handle))
        } else {
            None
        }
    }

    pub fn enum_subkeys(hkey: isize) -> Vec<String> {
        let mut out = Vec::new();
        let mut idx: u32 = 0;
        loop {
            let mut buf = [0u16; 512];
            let mut cch = buf.len() as u32;
            let rc = unsafe {
                RegEnumKeyExW(
                    hkey,
                    idx,
                    buf.as_mut_ptr(),
                    &mut cch,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            };
            if rc != ERROR_SUCCESS {
                break;
            }
            if let Ok(name) = String::from_utf16(&buf[..cch as usize]) {
                out.push(name);
            }
            idx += 1;
        }
        out
    }

    pub fn read_string(hkey: isize, value_name: Option<&str>) -> Option<String> {
        let w_name = value_name.map(to_wide_z);
        let name_ptr = w_name.as_ref().map_or(std::ptr::null(), |v| v.as_ptr());
        let mut vtype: u32 = 0;
        let mut cb_data: u32 = 0;
        let rc = unsafe {
            RegQueryValueExW(
                hkey,
                name_ptr,
                std::ptr::null_mut(),
                &mut vtype,
                std::ptr::null_mut(),
                &mut cb_data,
            )
        };
        if rc != ERROR_SUCCESS || cb_data == 0 || cb_data > 64 * 1024 {
            return None;
        }
        if vtype != REG_SZ && vtype != REG_EXPAND_SZ {
            return None;
        }
        let mut buf = vec![0u8; cb_data as usize];
        let rc2 = unsafe {
            RegQueryValueExW(
                hkey,
                name_ptr,
                std::ptr::null_mut(),
                &mut vtype,
                buf.as_mut_ptr(),
                &mut cb_data,
            )
        };
        if rc2 != ERROR_SUCCESS {
            return None;
        }
        let units: Vec<u16> = buf[..cb_data as usize]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|&u| u != 0)
            .collect();
        let text = String::from_utf16(&units).ok()?;
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return None;
        }
        if vtype == REG_EXPAND_SZ {
            Some(super::expand_win_env_vars(trimmed))
        } else {
            Some(trimmed.to_owned())
        }
    }

    pub fn read_dword(hkey: isize, value_name: &str) -> Option<u32> {
        let w_name = to_wide_z(value_name);
        let mut vtype: u32 = 0;
        let mut data: u32 = 0;
        let mut cb_data: u32 = std::mem::size_of::<u32>() as u32;
        let rc = unsafe {
            RegQueryValueExW(
                hkey,
                w_name.as_ptr(),
                std::ptr::null_mut(),
                &mut vtype,
                (&mut data as *mut u32).cast::<u8>(),
                &mut cb_data,
            )
        };
        if rc == ERROR_SUCCESS && vtype == REG_DWORD && cb_data == 4 {
            Some(data)
        } else {
            None
        }
    }
}

#[cfg(windows)]
fn is_real_windows_app_exe(path: &Path, name_hint: &str) -> bool {
    let path_str = path.to_string_lossy();
    if is_windows_non_app_exe_path(&path_str) {
        return false;
    }
    let exe_name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
    if !exe_name.to_ascii_lowercase().ends_with(".exe") {
        return false;
    }
    if is_excluded_utility(name_hint, exe_name, &path_str) {
        return false;
    }
    let Ok(mut file) = fs::File::open(path) else {
        return false;
    };
    use std::io::Read;
    let mut header = [0u8; 1024];
    let Ok(n) = file.read(&mut header) else {
        return false;
    };
    is_valid_windows_app_pe(&header[..n], is_allowed_console_terminal_exe(exe_name))
}

#[cfg(windows)]
fn scan_windows_uninstall_registry() -> Vec<(String, PathBuf, String)> {
    let mut results = Vec::new();
    let roots = [
        (win_reg::HKEY_CURRENT_USER, win_reg::KEY_READ),
        (win_reg::HKEY_LOCAL_MACHINE, win_reg::KEY_READ | win_reg::KEY_WOW64_64KEY),
        (win_reg::HKEY_LOCAL_MACHINE, win_reg::KEY_READ | win_reg::KEY_WOW64_32KEY),
    ];
    let subkey = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
    for (hive, sam) in roots {
        let Some(parent) = win_reg::open_key(hive, subkey, sam) else {
            continue;
        };
        for child_name in win_reg::enum_subkeys(parent.0) {
            let Some(child) = win_reg::open_key(parent.0, &child_name, sam) else {
                continue;
            };
            let Some(raw_name) = win_reg::read_string(child.0, Some("DisplayName")) else {
                continue;
            };
            let Some(disp_name) = sanitize_app_display_name(&raw_name) else {
                continue;
            };
            let sys_comp = win_reg::read_dword(child.0, "SystemComponent");
            let parent_key = win_reg::read_string(child.0, Some("ParentKeyName")).unwrap_or_default();
            let release_type = win_reg::read_string(child.0, Some("ReleaseType")).unwrap_or_default();
            let has_uninstall = win_reg::read_string(child.0, Some("UninstallString")).is_some()
                || win_reg::read_string(child.0, Some("QuietUninstallString")).is_some();
            if is_non_app_uninstall_record(
                &disp_name,
                sys_comp,
                &parent_key,
                &release_type,
                has_uninstall,
            ) {
                continue;
            }
            let disp_ver = win_reg::read_string(child.0, Some("DisplayVersion")).unwrap_or_default();
            let disp_icon = win_reg::read_string(child.0, Some("DisplayIcon")).unwrap_or_default();
            let install_loc = win_reg::read_string(child.0, Some("InstallLocation")).unwrap_or_default();
            let exe = extract_win_registry_exe_path(&disp_icon)
                .filter(|p| is_real_windows_app_exe(p, &disp_name))
                .or_else(|| {
                    let loc = install_loc.trim().trim_matches('"');
                    if loc.is_empty() {
                        None
                    } else {
                        find_primary_exe_in_dir(Path::new(loc), &disp_name)
                            .filter(|p| is_real_windows_app_exe(p, &disp_name))
                    }
                });
            if let Some(exe_path) = exe {
                results.push((
                    disp_name,
                    exe_path,
                    if disp_ver.is_empty() { "1.0".to_owned() } else { disp_ver },
                ));
            }
        }
    }
    results
}

#[cfg(windows)]
fn scan_windows_app_paths() -> Vec<(String, PathBuf)> {
    let mut results = Vec::new();
    let roots = [
        (win_reg::HKEY_CURRENT_USER, win_reg::KEY_READ),
        (win_reg::HKEY_LOCAL_MACHINE, win_reg::KEY_READ | win_reg::KEY_WOW64_64KEY),
        (win_reg::HKEY_LOCAL_MACHINE, win_reg::KEY_READ | win_reg::KEY_WOW64_32KEY),
    ];
    let subkey = r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths";
    for (hive, sam) in roots {
        let Some(parent) = win_reg::open_key(hive, subkey, sam) else {
            continue;
        };
        for child_name in win_reg::enum_subkeys(parent.0) {
            if !child_name.to_ascii_lowercase().ends_with(".exe") {
                continue;
            }
            let Some(child) = win_reg::open_key(parent.0, &child_name, sam) else {
                continue;
            };
            let Some(raw_exe) = win_reg::read_string(child.0, None) else {
                continue;
            };
            let Some(exe_path) = extract_win_registry_exe_path(&raw_exe) else {
                continue;
            };
            let raw_stem = Path::new(&child_name)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            if let Some(clean_name) = sanitize_app_display_name(raw_stem)
                && is_real_windows_app_exe(&exe_path, &clean_name)
            {
                results.push((clean_name, exe_path));
            }
        }
    }
    results
}

#[cfg(windows)]
fn scan_windows_start_menu_shortcuts() -> Vec<(String, PathBuf)> {
    let mut results = Vec::new();
    let app_data = std::env::var("APPDATA").unwrap_or_default();
    let prog_data = std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".to_owned());
    let roots = [
        PathBuf::from(prog_data).join(r"Microsoft\Windows\Start Menu\Programs"),
        PathBuf::from(app_data).join(r"Microsoft\Windows\Start Menu\Programs"),
    ];
    fn visit_dir(dir: &Path, depth: usize, out: &mut Vec<(String, PathBuf)>) {
        if depth > 2 {
            return;
        }
        let Ok(rd) = fs::read_dir(dir) else {
            return;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                visit_dir(&p, depth + 1, out);
                continue;
            }
            if !p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("lnk")) {
                continue;
            }
            let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("").trim();
            let low_stem = stem.to_ascii_lowercase();
            if [
                "uninstall", "卸载", "help", "帮助", "website", "官网", "manual", "readme", "release notes",
            ]
            .iter()
            .any(|kw| low_stem.contains(kw))
            {
                continue;
            }
            let Some(clean_name) = sanitize_app_display_name(stem) else {
                continue;
            };
            let Ok(bytes) = fs::read(&p) else {
                continue;
            };
            let Some(target) = parse_lnk_target_exe(&bytes) else {
                continue;
            };
            let exe_path = PathBuf::from(&target);
            if exe_path.is_file() && is_real_windows_app_exe(&exe_path, &clean_name) {
                out.push((clean_name, exe_path));
            }
        }
    }
    for root in roots {
        if root.is_dir() {
            visit_dir(&root, 0, &mut results);
        }
    }
    results
}

#[cfg(windows)]
fn extract_xml_attr(tag: &str, attr: &str) -> String {
    let needle = format!("{attr}=\"");
    let Some(start) = tag.find(&needle) else {
        return String::new();
    };
    let rest = &tag[start + needle.len()..];
    let Some(end) = rest.find('"') else {
        return String::new();
    };
    rest[..end].trim().to_owned()
}

#[cfg(windows)]
fn scan_windows_msix_packages() -> Vec<(String, PathBuf, String, String)> {
    let mut results = Vec::new();
    let relevant = [
        "chatgpt", "openai", "codex", "claude", "anthropic", "deepseek", "cursor", "antigravity",
        "windsurf", "vscode", "terminal", "slack", "discord", "notion", "figma", "firefox",
        "chrome", "edge", "obsidian", "postman", "docker", "wechat", "feishu", "dingtalk",
        "telegram", "whatsapp", "qq",
    ];
    let key = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages";
    let Some(parent) = win_reg::open_key(win_reg::HKEY_CURRENT_USER, key, win_reg::KEY_READ) else {
        return results;
    };
    for current_pkg in win_reg::enum_subkeys(parent.0) {
        let pkg_low = current_pkg.to_ascii_lowercase();
        if !relevant.iter().any(|k| pkg_low.contains(k)) {
            continue;
        }
        let Some(child) = win_reg::open_key(parent.0, &current_pkg, win_reg::KEY_READ) else {
            continue;
        };
        let Some(root_dir) = win_reg::read_string(child.0, Some("PackageRootFolder")) else {
            continue;
        };
        let manifest_path = Path::new(&root_dir).join("AppxManifest.xml");
        let Ok(xml) = fs::read_to_string(&manifest_path) else {
            continue;
        };
        let app_id = extract_xml_attr(&xml, "Id");
        let exe_rel = extract_xml_attr(&xml, "Executable");
        let raw_disp = extract_xml_attr(&xml, "DisplayName");
        let fallback_pkg_name = current_pkg.split('_').next().unwrap_or(&current_pkg);
        let Some(disp_name) = sanitize_app_display_name(&raw_disp)
            .or_else(|| sanitize_app_display_name(fallback_pkg_name))
        else {
            continue;
        };
        let parts: Vec<&str> = current_pkg.split('_').collect();
        let aumid = if parts.len() >= 2 && !app_id.is_empty() {
            format!("{}_{}!{}", parts[0], parts[parts.len() - 1], app_id)
        } else {
            String::new()
        };
        let exe_path = if !exe_rel.is_empty() {
            Path::new(&root_dir).join(exe_rel)
        } else {
            PathBuf::from(&root_dir)
        };
        results.push((disp_name, exe_path, "1.0".to_owned(), aumid));
    }
    results
}

#[cfg(target_os = "linux")]
fn scan_linux_desktop_entries() -> Vec<(String, PathBuf)> {
    let home = std::env::var("HOME").unwrap_or_default();
    let dirs = [
        PathBuf::from("/usr/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
        PathBuf::from(&home).join(".local/share/applications"),
        PathBuf::from("/var/lib/flatpak/exports/share/applications"),
    ];
    let mut out = Vec::new();
    for dir in dirs {
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) != Some("desktop") || !p.is_file() {
                continue;
            }
            let Ok(text) = fs::read_to_string(&p) else {
                continue;
            };
            let mut in_main = false;
            let mut name = String::new();
            let mut exec_raw = String::new();
            let mut no_display = false;
            let mut app_type = String::new();
            for line in text.lines() {
                let t = line.trim();
                if t.starts_with('[') {
                    in_main = t == "[Desktop Entry]";
                    continue;
                }
                if !in_main {
                    continue;
                }
                if let Some(v) = t.strip_prefix("Name=") {
                    if name.is_empty() {
                        name = v.trim().to_owned();
                    }
                } else if let Some(v) = t.strip_prefix("Exec=") {
                    if exec_raw.is_empty() {
                        exec_raw = v.trim().to_owned();
                    }
                } else if let Some(v) = t.strip_prefix("Type=") {
                    app_type = v.trim().to_owned();
                } else if t.eq_ignore_ascii_case("NoDisplay=true") || t.eq_ignore_ascii_case("Hidden=true") {
                    no_display = true;
                }
            }
            if no_display || app_type != "Application" || name.is_empty() || exec_raw.is_empty() {
                continue;
            }
            let token = exec_raw
                .split_whitespace()
                .find(|s| !s.contains('='))
                .unwrap_or("")
                .trim_matches('"');
            if token.is_empty() {
                continue;
            }
            let resolved = if Path::new(token).is_file() {
                Some(PathBuf::from(token))
            } else {
                crate::find_binary(token, &["/usr/bin", "/usr/local/bin", "/snap/bin"])
            };
            if let Some(exe) = resolved {
                out.push((name, exe));
            }
        }
    }
    out
}

pub fn scan_local_system_apps() -> Vec<Value> {
    let running = running_process_names();
    let mut discovered: Vec<(i32, String, Value)> = Vec::new();
    let mut seen_exe: HashSet<String> = HashSet::new();

    #[cfg(target_os = "macos")]
    {
        let home = std::env::var("HOME").unwrap_or_default();
        // User app roots allow `general` apps; `/System/Applications` keeps only classified apps.
        let search_dirs: [(PathBuf, bool, bool); 4] = [
            (PathBuf::from("/Applications"), true, true),
            (PathBuf::from(&home).join("Applications"), true, true),
            (PathBuf::from("/System/Applications/Utilities"), false, false),
            (PathBuf::from("/System/Applications"), false, false),
        ];
        for (dir, allow_general, recurse_one_level) in search_dirs {
            let Ok(rd) = fs::read_dir(&dir) else {
                continue;
            };
            for entry in rd.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) == Some("app") && p.is_dir() {
                    scan_mac_app_bundle(&p, allow_general, &running, &mut seen_exe, &mut discovered);
                } else if recurse_one_level && p.is_dir() {
                    let dir_name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                    // Skip MIPO standalone shortcut folder and hidden dirs
                    if dir_name.starts_with('.') || dir_name.eq_ignore_ascii_case("MIPO Apps") {
                        continue;
                    }
                    if let Ok(sub_rd) = fs::read_dir(&p) {
                        for sub in sub_rd.flatten() {
                            let sp = sub.path();
                            if sp.extension().and_then(|e| e.to_str()) == Some("app") && sp.is_dir() {
                                scan_mac_app_bundle(&sp, allow_general, &running, &mut seen_exe, &mut discovered);
                            }
                        }
                    }
                }
            }
        }
    }

    #[cfg(windows)]
    {
        let local_app_data = std::env::var("LOCALAPPDATA").unwrap_or_default();
        let app_data = std::env::var("APPDATA").unwrap_or_default();
        let pf = std::env::var("ProgramFiles").unwrap_or_default();
        let pf86 = std::env::var("ProgramFiles(x86)").unwrap_or_default();
        let mut seen_names: HashSet<String> = HashSet::new();

        let mut add_win_app =
            |name: &str, p: PathBuf, version: &str, bundle_id_override: &str, allow_general: bool| {
                let is_msix = bundle_id_override.contains('!');
                let Some(ui_name_owned) = sanitize_app_display_name(name) else {
                    return;
                };
                let ui_name = ui_name_owned.as_str();
                if !is_msix {
                    if !p.exists() || !is_real_windows_app_exe(&p, ui_name) {
                        return;
                    }
                }
                let canon = fs::canonicalize(&p).unwrap_or(p);
                let exe_str = canon
                    .to_string_lossy()
                    .trim_start_matches(r"\\?\")
                    .replace('\\', "/");
                if is_windows_non_app_exe_path(&exe_str) {
                    return;
                }
                let exe_name = canon
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_owned();
                if is_excluded_utility(ui_name, &exe_name, bundle_id_override) {
                    return;
                }
                let profile = classify_system_app(ui_name, &exe_name, bundle_id_override);
                if profile.category == "general" && !allow_general {
                    return;
                }
                let dedup_key = if !exe_str.is_empty() {
                    exe_str.to_ascii_lowercase()
                } else {
                    bundle_id_override.to_ascii_lowercase()
                };
                if !seen_exe.insert(dedup_key) || !seen_names.insert(ui_name.to_ascii_lowercase()) {
                    return;
                }
                let bid = if !bundle_id_override.is_empty() {
                    bundle_id_override.to_owned()
                } else {
                    exe_name.to_ascii_lowercase()
                };
                let is_running = running.contains(&exe_name.to_ascii_lowercase())
                    || running.contains(&exe_str.to_ascii_lowercase());
                discovered.push((
                    profile.priority,
                    ui_name.to_ascii_lowercase(),
                    json!({
                        "id": bid,
                        "name": ui_name,
                        "processName": exe_name,
                        "bundleId": bid,
                        "bundlePath": canon.parent().map(|x| x.to_string_lossy().trim_start_matches(r"\\?\").replace('\\', "/")).unwrap_or_default(),
                        "executablePath": exe_str,
                        "version": if version.is_empty() { "1.0" } else { version },
                        "category": profile.category,
                        "categoryLabel": profile.category_label,
                        "recommendedMode": profile.recommended_mode,
                        "targetGroup": profile.target_group,
                        "optimizationNote": profile.optimization_note,
                        "devEnhanced": profile.dev_enhanced,
                        "injectChromiumFlag": profile.inject_chromium_flag,
                        "priority": profile.priority,
                        "running": is_running,
                    }),
                ));
            };

        // 1. Known high-value developer, AI, browser, and desktop binaries
        let known: Vec<(&str, PathBuf)> = vec![
            ("Visual Studio Code", PathBuf::from(&local_app_data).join("Programs/Microsoft VS Code/Code.exe")),
            ("Visual Studio Code", PathBuf::from(&pf).join("Microsoft VS Code/Code.exe")),
            ("Cursor", PathBuf::from(&local_app_data).join("Programs/cursor/Cursor.exe")),
            ("Windsurf", PathBuf::from(&local_app_data).join("Programs/Windsurf/Windsurf.exe")),
            ("Antigravity", PathBuf::from(&local_app_data).join("Programs/Antigravity/Antigravity.exe")),
            ("Trae", PathBuf::from(&local_app_data).join("Programs/Trae/Trae.exe")),
            ("Kiro", PathBuf::from(&local_app_data).join("Programs/Kiro/Kiro.exe")),
            ("Android Studio", PathBuf::from(&pf).join("Android/Android Studio/bin/studio64.exe")),
            ("ChatGPT", PathBuf::from(&local_app_data).join("Programs/ChatGPT/ChatGPT.exe")),
            ("ChatGPT", PathBuf::from(&local_app_data).join("Microsoft/WindowsApps/ChatGPT.exe")),
            ("ChatGPT", PathBuf::from(&pf).join("ChatGPT/ChatGPT.exe")),
            ("Codex", PathBuf::from(&local_app_data).join("Programs/Codex/Codex.exe")),
            ("Codex", PathBuf::from(&local_app_data).join("Microsoft/WindowsApps/Codex.exe")),
            ("Claude", PathBuf::from(&local_app_data).join("AnthropicClaude/claude.exe")),
            ("Claude", PathBuf::from(&local_app_data).join("Programs/Claude/Claude.exe")),
            ("DeepSeek", PathBuf::from(&local_app_data).join("Programs/DeepSeek/DeepSeek.exe")),
            ("WorkBuddy", PathBuf::from(&local_app_data).join("Programs/WorkBuddy/WorkBuddy.exe")),
            ("Cherry Studio", PathBuf::from(&local_app_data).join("Programs/Cherry Studio/Cherry Studio.exe")),
            ("LM Studio", PathBuf::from(&local_app_data).join("Programs/LM Studio/LM Studio.exe")),
            ("Ollama", PathBuf::from(&local_app_data).join("Programs/Ollama/ollama app.exe")),
            ("Google Chrome", PathBuf::from(&pf).join("Google/Chrome/Application/chrome.exe")),
            ("Google Chrome", PathBuf::from(&pf86).join("Google/Chrome/Application/chrome.exe")),
            ("Google Chrome", PathBuf::from(&local_app_data).join("Google/Chrome/Application/chrome.exe")),
            ("Microsoft Edge", PathBuf::from(&pf86).join("Microsoft/Edge/Application/msedge.exe")),
            ("Microsoft Edge", PathBuf::from(&pf).join("Microsoft/Edge/Application/msedge.exe")),
            ("Brave", PathBuf::from(&pf).join("BraveSoftware/Brave-Browser/Application/brave.exe")),
            ("Brave", PathBuf::from(&local_app_data).join("BraveSoftware/Brave-Browser/Application/brave.exe")),
            ("Mozilla Firefox", PathBuf::from(&pf).join("Mozilla Firefox/firefox.exe")),
            ("Mozilla Firefox", PathBuf::from(&pf86).join("Mozilla Firefox/firefox.exe")),
            ("Postman", PathBuf::from(&local_app_data).join("Postman/Postman.exe")),
            ("Apifox", PathBuf::from(&local_app_data).join("Programs/apifox/Apifox.exe")),
            ("Insomnia", PathBuf::from(&local_app_data).join("insomnia/Insomnia.exe")),
            ("GitHub Desktop", PathBuf::from(&local_app_data).join("GitHubDesktop/GitHubDesktop.exe")),
            ("Docker Desktop", PathBuf::from(&pf).join("Docker/Docker/Docker Desktop.exe")),
            ("Windows Terminal", PathBuf::from(&local_app_data).join("Microsoft/WindowsApps/wt.exe")),
            ("Notion", PathBuf::from(&local_app_data).join("Programs/Notion/Notion.exe")),
            ("Obsidian", PathBuf::from(&local_app_data).join("Obsidian/Obsidian.exe")),
            ("Figma", PathBuf::from(&local_app_data).join("Figma/Figma.exe")),
            ("Telegram", PathBuf::from(&app_data).join("Telegram Desktop/Telegram.exe")),
            ("WeChat", PathBuf::from(&pf).join("Tencent/WeChat/WeChat.exe")),
            ("WeChat", PathBuf::from(&pf86).join("Tencent/WeChat/WeChat.exe")),
            ("QQ", PathBuf::from(&pf).join("Tencent/QQNT/QQ.exe")),
            ("Feishu", PathBuf::from(&local_app_data).join("Feishu/Feishu.exe")),
            ("DingTalk", PathBuf::from(&pf86).join("DingDing/DingtalkLauncher.exe")),
        ];
        for (name, p) in known {
            add_win_app(name, p, "1.0", "", true);
        }

        // Resolve Discord latest `app-*/Discord.exe` instead of Squirrel `Update.exe`
        let discord_root = PathBuf::from(&local_app_data).join("Discord");
        if let Ok(rd) = fs::read_dir(&discord_root) {
            let mut app_dirs: Vec<PathBuf> = rd
                .flatten()
                .map(|e| e.path())
                .filter(|d| {
                    d.is_dir()
                        && d.file_name()
                            .and_then(|s| s.to_str())
                            .is_some_and(|n| n.starts_with("app-"))
                })
                .collect();
            app_dirs.sort();
            if let Some(latest_dir) = app_dirs.pop() {
                add_win_app("Discord", latest_dir.join("Discord.exe"), "1.0", "", true);
            }
        }

        // 2. Shallow scan of `%LOCALAPPDATA%\Programs` for user-installed desktop apps
        let user_programs = PathBuf::from(&local_app_data).join("Programs");
        if let Ok(rd) = fs::read_dir(&user_programs) {
            for entry in rd.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    let folder_name = p.file_name().and_then(|s| s.to_str()).unwrap_or("").to_owned();
                    if let Some(exe) = find_primary_exe_in_dir(&p, &folder_name) {
                        add_win_app(&folder_name, exe, "1.0", "", true);
                    }
                }
            }
        }

        // 3. Windows Start Menu `.lnk` shortcuts + Registered `App Paths` + Uninstall Registry (UTF-16 Wide APIs)
        for (lnk_name, exe_path) in scan_windows_start_menu_shortcuts() {
            add_win_app(&lnk_name, exe_path, "1.0", "", true);
        }
        for (ap_name, exe_path) in scan_windows_app_paths() {
            add_win_app(&ap_name, exe_path, "1.0", "", true);
        }
        for (disp_name, exe_path, ver) in scan_windows_uninstall_registry() {
            add_win_app(&disp_name, exe_path, &ver, "", true);
        }

        // 4. Windows MSIX / Store Packages (`AppxManifest.xml`)
        for (disp_name, exe_path, ver, aumid) in scan_windows_msix_packages() {
            add_win_app(&disp_name, exe_path, &ver, &aumid, false);
        }

        // 5. Running processes (via Win32 Toolhelp32, zero console popups)
        for (stem, full_path) in win_running_process_paths() {
            let p = PathBuf::from(&full_path);
            let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if classify_system_app(&stem, fname, &full_path).category != "general" {
                add_win_app(&stem, p, "1.0", "", false);
            }
        }
    }

    #[cfg(target_os = "linux")]
    {
        let mut add_linux = |name: &str, full: PathBuf, allow_general: bool| {
            let exe_str = full.to_string_lossy().into_owned();
            let bin = full
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(name)
                .to_owned();
            if is_excluded_utility(name, &bin, &exe_str) {
                return;
            }
            let profile = classify_system_app(name, &bin, &exe_str);
            if profile.category == "general" && !allow_general {
                return;
            }
            if !seen_exe.insert(exe_str.clone()) {
                return;
            }
            discovered.push((
                profile.priority,
                name.to_ascii_lowercase(),
                json!({
                    "id": bin.to_ascii_lowercase(),
                    "name": name,
                    "processName": bin,
                    "bundleId": bin,
                    "bundlePath": exe_str,
                    "executablePath": exe_str,
                    "version": "1.0",
                    "category": profile.category,
                    "categoryLabel": profile.category_label,
                    "recommendedMode": profile.recommended_mode,
                    "targetGroup": profile.target_group,
                    "optimizationNote": profile.optimization_note,
                    "devEnhanced": profile.dev_enhanced,
                    "injectChromiumFlag": profile.inject_chromium_flag,
                    "priority": profile.priority,
                    "running": running.contains(&bin.to_ascii_lowercase()),
                }),
            ));
        };

        for bin in [
            "code", "cursor", "windsurf", "antigravity", "zed", "google-chrome", "chromium",
            "brave-browser", "firefox", "postman", "insomnia", "apifox", "obsidian", "discord",
            "slack", "telegram-desktop",
        ] {
            if let Some(full) = crate::find_binary(bin, &["/usr/bin", "/usr/local/bin", "/snap/bin"]) {
                add_linux(bin, full, true);
            }
        }
        for (name, exe) in scan_linux_desktop_entries() {
            add_linux(&name, exe, true);
        }
    }

    if discovered.is_empty() {
        let profile = classify_system_app("Visual Studio Code", "Code", "com.microsoft.VSCode");
        discovered.push((
            profile.priority,
            "visual studio code".to_owned(),
            json!({
                "id": "com.microsoft.VSCode",
                "name": "Visual Studio Code",
                "processName": "Code",
                "bundleId": "com.microsoft.VSCode",
                "bundlePath": "/Applications/Visual Studio Code.app",
                "executablePath": "/Applications/Visual Studio Code.app/Contents/MacOS/Electron",
                "version": "1.0",
                "category": profile.category,
                "categoryLabel": profile.category_label,
                "recommendedMode": profile.recommended_mode,
                "targetGroup": profile.target_group,
                "optimizationNote": profile.optimization_note,
                "devEnhanced": profile.dev_enhanced,
                "injectChromiumFlag": profile.inject_chromium_flag,
                "priority": profile.priority,
                "running": false,
            }),
        ));
    }

    discovered.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    discovered.into_iter().map(|(_, _, v)| v).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifications_match_devproxy_ui_categories() {
        let allowed = ["ide", "api_dev", "browser", "desktop_app", "general"];
        let cases = [
            ("Visual Studio Code", "Code", "com.microsoft.VSCode", "ide"),
            ("Cursor", "Cursor", "com.todesktop.cursor", "ide"),
            ("Antigravity", "Antigravity", "com.google.antigravity", "ide"),
            ("Postman", "Postman", "com.postmanlabs.mac", "api_dev"),
            ("iTerm2", "iTerm2", "com.googlecode.iterm2", "api_dev"),
            ("Google Chrome", "Google Chrome", "com.google.Chrome", "browser"),
            ("ChatGPT", "ChatGPT", "com.openai.chat", "desktop_app"),
            ("Claude", "Claude", "com.anthropic.claudefordesktop", "desktop_app"),
            ("WeChat", "WeChat", "com.tencent.xinWeChat", "desktop_app"),
            ("Slack", "Slack", "com.tinyspeck.slackmacgap", "desktop_app"),
            ("RandomUserApp", "RandomUserApp", "com.example.random", "general"),
        ];
        for (name, exe, bid, expected) in cases {
            let p = classify_system_app(name, exe, bid);
            assert!(allowed.contains(&p.category), "unexpected category {}", p.category);
            assert_eq!(p.category, expected, "mismatch for {name}");
        }
    }

    #[test]
    fn excludes_proxy_and_apple_system_utilities() {
        assert!(is_excluded_utility("Clash Verge", "clash-verge", "io.github.clash"));
        assert!(is_excluded_utility("MIPO HUB", "mipo-ai-qt", "dev.mipo.hub"));
        assert!(is_excluded_utility("MIPO AI", "mipo-ai-qt", "com.mipo.ai"));
        assert!(is_excluded_utility("Calculator", "Calculator", "com.apple.calculator"));
        assert!(!is_excluded_utility("Safari", "Safari", "com.apple.Safari"));
        assert!(!is_excluded_utility("Terminal", "Terminal", "com.apple.Terminal"));
    }

    #[test]
    fn scan_returns_valid_non_empty_entries() {
        let apps = scan_local_system_apps();
        assert!(!apps.is_empty());
        let allowed = ["ide", "api_dev", "browser", "desktop_app", "general"];
        for app in &apps {
            let cat = app["category"].as_str().unwrap_or("");
            assert!(allowed.contains(&cat), "invalid category {cat}");
            let name = app["name"].as_str().unwrap_or("");
            assert!(!name.is_empty());
            assert!(!name.contains('\u{FFFD}'), "mojibake name found: {name}");
        }
    }

    #[test]
    fn sanitizes_mojibake_and_validates_windows_pe_headers_and_uninstall_filters() {
        assert_eq!(sanitize_app_display_name("微信"), Some("微信".to_owned()));
        assert_eq!(sanitize_app_display_name("QQ"), Some("QQ".to_owned()));
        assert_eq!(sanitize_app_display_name("Cursor"), Some("Cursor".to_owned()));
        assert_eq!(sanitize_app_display_name("Tencent\u{FFFD}\u{FFFD}"), None);
        assert_eq!(sanitize_app_display_name("ms-resource:DisplayName"), None);
        assert_eq!(sanitize_app_display_name("{12345678-1234-1234-1234-1234567890AB}"), None);
        assert_eq!(sanitize_app_display_name("foo.dll"), None);

        let make_pe = |characteristics: u16, entry_rva: u32, subsystem: u16, magic: u16| -> Vec<u8> {
            let mut buf = vec![0u8; 0x200];
            buf[0..2].copy_from_slice(b"MZ");
            buf[0x3C..0x40].copy_from_slice(&(0x80u32).to_le_bytes());
            buf[0x80..0x84].copy_from_slice(b"PE\0\0");
            let coff = 0x84;
            buf[coff + 16..coff + 18].copy_from_slice(&(0xF0u16).to_le_bytes());
            buf[coff + 18..coff + 20].copy_from_slice(&characteristics.to_le_bytes());
            let opt = coff + 20;
            buf[opt..opt + 2].copy_from_slice(&magic.to_le_bytes());
            buf[opt + 16..opt + 20].copy_from_slice(&entry_rva.to_le_bytes());
            buf[opt + 68..opt + 70].copy_from_slice(&subsystem.to_le_bytes());
            buf
        };

        let pe_gui_64 = make_pe(0x0022, 0x1000, 2, 0x20B);
        assert!(is_valid_windows_app_pe(&pe_gui_64, false));

        let pe_gui_32 = make_pe(0x0102, 0x1000, 2, 0x10B);
        assert!(is_valid_windows_app_pe(&pe_gui_32, false));

        let pe_cui = make_pe(0x0022, 0x1000, 3, 0x20B);
        assert!(!is_valid_windows_app_pe(&pe_cui, false));
        assert!(is_valid_windows_app_pe(&pe_cui, true));

        let pe_dll = make_pe(0x2022, 0x1000, 2, 0x20B);
        assert!(!is_valid_windows_app_pe(&pe_dll, true));

        let pe_msi_icon_stub = make_pe(0x0002, 0, 2, 0x20B);
        assert!(!is_valid_windows_app_pe(&pe_msi_icon_stub, true));

        assert!(is_non_app_uninstall_record(
            "Microsoft Visual C++ 2022 X64 Minimum Runtime",
            Some(0),
            "",
            "",
            true
        ));
        assert!(is_non_app_uninstall_record("WeChat", Some(1), "", "", true));
        assert!(is_non_app_uninstall_record("Security Update for Windows", Some(0), "", "", true));
        assert!(is_non_app_uninstall_record("Microsoft Edge WebView2 Runtime", None, "", "", true));
        assert!(!is_non_app_uninstall_record("Google Chrome", None, "", "", true));

        assert!(is_windows_non_app_exe_path(r"C:\Windows\Installer\{1234}\ARPPRODUCTICON.exe"));
        assert!(is_windows_non_app_exe_path(r"C:\Windows\System32\conhost.exe"));
        assert!(is_excluded_utility("Discord", "Update.exe", r"C:\Users\u\AppData\Local\Discord\Update.exe"));
        assert!(!is_windows_non_app_exe_path(r"C:\Program Files\Google\Chrome\Application\chrome.exe"));
        assert!(!is_excluded_utility("Discord", "Discord.exe", r"C:\Users\u\AppData\Local\Discord\app-1.0.9001\Discord.exe"));
    }
}
