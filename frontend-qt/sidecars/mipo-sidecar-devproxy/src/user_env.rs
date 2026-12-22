//! Hydrates fresh user/system environment variables for target apps launched by `mipo.devproxy`.
//!
//! MIPO's `SidecarManager` intentionally spawns sub-app sidecars with a minimal allowlisted
//! environment (`buildSanitizedSubprocessEnv`) so sidecars cannot accidentally read host secrets.
//! When `mipo.devproxy` launches an external user app (such as Codex, Cursor, VS Code, or Chrome),
//! inheriting that allowlisted environment strips user-configured variables such as
//! `APIFOX_ACCESS_TOKEN`, `OPENAI_API_KEY`, `GITHUB_TOKEN`, custom `PATH` entries, etc.
//!
//! This module reconstructs the user's normal desktop environment (Windows Machine + Volatile +
//! User registry hives via zero-dependency Win32 `advapi32` FFI, with PowerShell fallback if
//! registry enumeration returns empty; Linux systemd/environment.d) before `mipo.devproxy`
//! applies its proxy overrides/removals on top.

use std::collections::{HashMap, HashSet};
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegEnvEntry {
    pub name: String,
    pub value: String,
    pub expand: bool,
}

#[derive(Debug, Clone, Default)]
pub struct HydrationStats {
    pub machine_count: usize,
    pub user_count: usize,
    pub total_count: usize,
    pub source: &'static str,
}

/// Expands Windows `%VAR%` references case-insensitively against `lookup`.
/// Unknown `%VAR%` tokens are preserved verbatim (matching `ExpandEnvironmentStringsW`).
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub fn expand_windows_env_vars(raw: &str, lookup: &HashMap<String, (String, String)>) -> String {
    let mut current = raw.to_owned();
    for _ in 0..4 {
        let mut out = String::with_capacity(current.len());
        let bytes = current.as_bytes();
        let mut i = 0usize;
        let mut changed = false;
        while i < bytes.len() {
            if bytes[i] == b'%' {
                if let Some(rel_end) = current[i + 1..].find('%') {
                    let end = i + 1 + rel_end;
                    let var_name = &current[i + 1..end];
                    if !var_name.is_empty() && !var_name.chars().any(char::is_control) {
                        if let Some((_, val)) = lookup.get(&var_name.to_ascii_uppercase()) {
                            out.push_str(val);
                            i = end + 1;
                            changed = true;
                            continue;
                        }
                    }
                    // Keep `%var_name%` literal and advance past closing `%` when var_name is
                    // valid but undefined so `%A%%B%` still evaluates `%B%`.
                    if !var_name.is_empty()
                        && !var_name.contains(char::is_whitespace)
                        && !var_name.chars().any(char::is_control)
                    {
                        out.push_str(&current[i..=end]);
                        i = end + 1;
                        continue;
                    }
                }
            }
            let ch = current[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
        current = out;
        if !changed {
            break;
        }
    }
    current
}

/// Merges Windows Machine PATH, User PATH, and baseline process PATH in Explorer precedence order
/// (`Machine ; User ; extra baseline`), deduplicating case-insensitively.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub fn merge_windows_path(
    machine_path: Option<&str>,
    user_path: Option<&str>,
    process_path: Option<&str>,
) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for source in [machine_path, user_path, process_path].into_iter().flatten() {
        for raw_seg in source.split(';') {
            let seg = raw_seg.trim();
            if seg.is_empty() {
                continue;
            }
            let norm = seg
                .trim_matches('"')
                .trim_end_matches(['\\', '/'])
                .to_ascii_lowercase();
            if !norm.is_empty() && seen.insert(norm) {
                out.push(seg.to_owned());
            }
        }
    }
    out.join(";")
}

/// Merges Windows environment layers in Explorer precedence order:
/// 1. `baseline` (current process env minus host-internal keys)
/// 2. `machine` (`HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment`)
/// 3. `volatile_user` (`HKCU\Volatile Environment`)
/// 4. `user` (`HKCU\Environment`) — highest precedence for custom user keys & tokens
/// 5. Expands `REG_EXPAND_SZ` values (`expand == true`) without touching literal `REG_SZ` values
/// 6. Concatenates `Machine PATH + User PATH + extra baseline PATH`
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub fn merge_windows_env_layers(
    baseline: &[(String, String)],
    machine: &[RegEnvEntry],
    volatile_user: &[RegEnvEntry],
    user: &[RegEnvEntry],
    strip_key: fn(&str) -> bool,
) -> Vec<(String, String)> {
    // Uppercase key -> (canonical name, value)
    let mut map: HashMap<String, (String, String)> = HashMap::new();
    let mut expand_keys: HashSet<String> = HashSet::new();
    let mut baseline_path: Option<String> = None;
    let mut machine_path: Option<(String, bool)> = None;
    let mut user_path: Option<(String, bool)> = None;

    for (k, v) in baseline {
        let name = k.trim();
        if name.is_empty() || strip_key(name) {
            continue;
        }
        let upper = name.to_ascii_uppercase();
        if upper == "PATH" {
            baseline_path = Some(v.clone());
            continue;
        }
        map.insert(upper, (name.to_owned(), v.clone()));
    }

    for entry in machine {
        let name = entry.name.trim();
        if name.is_empty() || strip_key(name) {
            continue;
        }
        let upper = name.to_ascii_uppercase();
        if upper == "PATH" {
            machine_path = Some((entry.value.clone(), entry.expand));
            continue;
        }
        // Keep user/session TEMP & TMP instead of clobbering them with C:\Windows\TEMP.
        if (upper == "TEMP" || upper == "TMP") && map.contains_key(&upper) {
            continue;
        }
        map.insert(upper.clone(), (name.to_owned(), entry.value.clone()));
        if entry.expand {
            expand_keys.insert(upper);
        } else {
            expand_keys.remove(&upper);
        }
    }

    for entry in volatile_user {
        let name = entry.name.trim();
        if name.is_empty() || strip_key(name) {
            continue;
        }
        let upper = name.to_ascii_uppercase();
        if upper == "PATH" {
            continue;
        }
        map.insert(upper.clone(), (name.to_owned(), entry.value.clone()));
        if entry.expand {
            expand_keys.insert(upper);
        } else {
            expand_keys.remove(&upper);
        }
    }

    for entry in user {
        let name = entry.name.trim();
        if name.is_empty() || strip_key(name) {
            continue;
        }
        let upper = name.to_ascii_uppercase();
        if upper == "PATH" {
            user_path = Some((entry.value.clone(), entry.expand));
            continue;
        }
        map.insert(upper.clone(), (name.to_owned(), entry.value.clone()));
        if entry.expand {
            expand_keys.insert(upper);
        } else {
            expand_keys.remove(&upper);
        }
    }

    // Expand REG_EXPAND_SZ values against the merged variable table.
    let snapshot = map.clone();
    for upper in &expand_keys {
        if let Some((canon, raw_val)) = map.get(upper).cloned() {
            let expanded = expand_windows_env_vars(&raw_val, &snapshot);
            map.insert(upper.clone(), (canon, expanded));
        }
    }
    // Second pass in case an expanded variable referenced another REG_EXPAND_SZ variable.
    let snapshot2 = map.clone();
    for upper in &expand_keys {
        if let Some((canon, raw_val)) = map.get(upper).cloned() {
            let expanded = expand_windows_env_vars(&raw_val, &snapshot2);
            map.insert(upper.clone(), (canon, expanded));
        }
    }

    let expanded_machine_path = machine_path.map(|(v, exp)| {
        if exp {
            expand_windows_env_vars(&v, &map)
        } else {
            v
        }
    });
    let expanded_user_path = user_path.map(|(v, exp)| {
        if exp {
            expand_windows_env_vars(&v, &map)
        } else {
            v
        }
    });
    let merged_path = merge_windows_path(
        expanded_machine_path.as_deref(),
        expanded_user_path.as_deref(),
        baseline_path.as_deref(),
    );
    if !merged_path.is_empty() {
        map.insert("PATH".to_owned(), ("Path".to_owned(), merged_path));
    }

    let mut out: Vec<(String, String)> = map.into_values().collect();
    out.sort_by(|a, b| a.0.to_ascii_uppercase().cmp(&b.0.to_ascii_uppercase()));
    out
}

/// Parses `KEY=VALUE` lines from `systemctl --user show-environment` or `environment.d/*.conf`.
#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
pub fn parse_posix_env_lines(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        let mut val = v.trim().to_owned();
        if val.len() >= 2
            && ((val.starts_with('"') && val.ends_with('"'))
                || (val.starts_with('\'') && val.ends_with('\'')))
        {
            val = val[1..val.len() - 1].to_owned();
        }
        out.push((key.to_owned(), val));
    }
    out
}

#[cfg(windows)]
mod win_reg {
    use super::RegEnvEntry;
    use mipo_sidecar_rpc::hide_console_window;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::process::Command;

    pub const HKEY_CURRENT_USER: isize = 0x8000_0001_u32 as i32 as isize;
    pub const HKEY_LOCAL_MACHINE: isize = 0x8000_0002_u32 as i32 as isize;
    const KEY_READ: u32 = 0x0002_0019;
    const KEY_WOW64_64KEY: u32 = 0x0100;
    const REG_SZ: u32 = 1;
    const REG_EXPAND_SZ: u32 = 2;
    const ERROR_SUCCESS: i32 = 0;
    const ERROR_MORE_DATA: i32 = 234;
    const ERROR_NO_MORE_ITEMS: i32 = 259;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegOpenKeyExW(
            hkey: isize,
            lp_sub_key: *const u16,
            ul_options: u32,
            sam_desired: u32,
            phk_result: *mut isize,
        ) -> i32;
        fn RegEnumValueW(
            hkey: isize,
            dw_index: u32,
            lp_value_name: *mut u16,
            lpcch_value_name: *mut u32,
            lp_reserved: *mut u32,
            lp_type: *mut u32,
            lp_data: *mut u8,
            lpcb_data: *mut u32,
        ) -> i32;
        fn RegCloseKey(hkey: isize) -> i32;
    }

    struct RegKeyGuard(isize);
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

    fn decode_utf16_bytes(bytes: &[u8]) -> String {
        let mut units: Vec<u16> = bytes
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        while units.last() == Some(&0) {
            units.pop();
        }
        String::from_utf16_lossy(&units)
    }

    pub fn read_env_key(root: isize, sub_key: &str) -> Vec<RegEnvEntry> {
        let wide_sub = to_wide_z(sub_key);
        let mut hkey: isize = 0;
        let rc = unsafe { RegOpenKeyExW(root, wide_sub.as_ptr(), 0, KEY_READ | KEY_WOW64_64KEY, &mut hkey) };
        if rc != ERROR_SUCCESS || hkey == 0 {
            return Vec::new();
        }
        let _guard = RegKeyGuard(hkey);

        let mut out = Vec::new();
        let mut name_buf: Vec<u16> = vec![0u16; 512];
        let mut data_buf: Vec<u8> = vec![0u8; 4096];
        let mut index: u32 = 0;

        loop {
            let mut retries = 0u32;
            let enum_rc = loop {
                let mut name_len = name_buf.len() as u32;
                let mut data_len = data_buf.len() as u32;
                let mut val_type: u32 = 0;
                let r = unsafe {
                    RegEnumValueW(
                        hkey,
                        index,
                        name_buf.as_mut_ptr(),
                        &mut name_len,
                        std::ptr::null_mut(),
                        &mut val_type,
                        data_buf.as_mut_ptr(),
                        &mut data_len,
                    )
                };
                if r == ERROR_MORE_DATA && retries < 8 {
                    retries += 1;
                    let next_data = (data_len as usize).max(data_buf.len().saturating_mul(2)).min(1024 * 1024);
                    if next_data > data_buf.len() {
                        data_buf.resize(next_data, 0);
                    }
                    if (name_len as usize) + 1 >= name_buf.len() && name_buf.len() < 32768 {
                        let next_name = (name_buf.len() * 2).min(32768);
                        name_buf.resize(next_name, 0);
                    }
                    continue;
                }
                break (r, name_len, data_len, val_type);
            };

            let (r, name_len, data_len, val_type) = enum_rc;
            if r == ERROR_NO_MORE_ITEMS {
                break;
            }
            index = index.saturating_add(1);
            if r != ERROR_SUCCESS {
                continue;
            }
            if val_type != REG_SZ && val_type != REG_EXPAND_SZ {
                continue;
            }
            let n_end = (name_len as usize).min(name_buf.len());
            let name = String::from_utf16_lossy(&name_buf[..n_end])
                .trim_end_matches('\0')
                .to_owned();
            if name.is_empty() {
                continue;
            }
            let d_end = (data_len as usize).min(data_buf.len());
            let value = decode_utf16_bytes(&data_buf[..d_end]);
            out.push(RegEnvEntry {
                name,
                value,
                expand: val_type == REG_EXPAND_SZ,
            });
        }
        out
    }

    /// Fallback via PowerShell `.NET` `[Environment]::GetEnvironmentVariables(scope)` if direct
    /// registry enumeration ever yields zero entries (e.g. policy-restricted registry handle).
    pub fn read_env_scope_powershell(scope: &str) -> Vec<RegEnvEntry> {
        let script = format!(
            "$h=@{{}};[Environment]::GetEnvironmentVariables('{scope}').GetEnumerator()|%{{$h[$_.Key]=[string]$_.Value}};$h|ConvertTo-Json -Compress"
        );
        let mut cmd = Command::new("powershell.exe");
        cmd.args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &script]);
        hide_console_window(&mut cmd);
        let Ok(out) = cmd.output() else {
            return Vec::new();
        };
        if !out.status.success() {
            return Vec::new();
        }
        let Ok(val) = serde_json::from_slice::<serde_json::Value>(&out.stdout) else {
            return Vec::new();
        };
        let Some(obj) = val.as_object() else {
            return Vec::new();
        };
        obj.iter()
            .filter_map(|(k, v)| {
                v.as_str().map(|s| RegEnvEntry {
                    name: k.clone(),
                    value: s.to_owned(),
                    expand: false,
                })
            })
            .collect()
    }
}

/// Applies the full hydrated user desktop environment to `cmd`, stripping MIPO/Qt host keys.
/// Proxy injection/removal overrides should be applied AFTER calling this function.
pub fn hydrate_user_launch_env(cmd: &mut Command, strip_key: fn(&str) -> bool) -> HydrationStats {
    #[cfg(windows)]
    {
        let baseline: Vec<(String, String)> = std::env::vars_os()
            .map(|(k, v)| (k.to_string_lossy().into_owned(), v.to_string_lossy().into_owned()))
            .collect();
        let mut machine = win_reg::read_env_key(
            win_reg::HKEY_LOCAL_MACHINE,
            r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment",
        );
        let volatile_user = win_reg::read_env_key(win_reg::HKEY_CURRENT_USER, "Volatile Environment");
        let mut user = win_reg::read_env_key(win_reg::HKEY_CURRENT_USER, "Environment");
        let mut source = "win32_registry";
        if user.is_empty() {
            let ps_user = win_reg::read_env_scope_powershell("User");
            if !ps_user.is_empty() {
                user = ps_user;
                source = "powershell_env";
            }
        }
        if machine.is_empty() {
            let ps_machine = win_reg::read_env_scope_powershell("Machine");
            if !ps_machine.is_empty() {
                machine = ps_machine;
                if source == "win32_registry" {
                    source = "win32_registry+powershell";
                }
            }
        }
        let machine_count = machine.len();
        let user_count = user.len();
        let merged = merge_windows_env_layers(&baseline, &machine, &volatile_user, &user, strip_key);
        let total_count = merged.len();
        if !merged.is_empty() {
            cmd.env_clear();
            for (k, v) in merged {
                cmd.env(k, v);
            }
            return HydrationStats {
                machine_count,
                user_count,
                total_count,
                source,
            };
        }
    }

    #[cfg(target_os = "linux")]
    {
        let mut map: HashMap<String, String> = HashMap::new();
        for (k, v) in std::env::vars_os() {
            let ks = k.to_string_lossy().into_owned();
            if !strip_key(&ks) {
                map.insert(ks, v.to_string_lossy().into_owned());
            }
        }
        let before = map.len();
        if let Ok(out) = Command::new("systemctl")
            .args(["--user", "show-environment"])
            .output()
            && out.status.success()
        {
            for (k, v) in parse_posix_env_lines(&String::from_utf8_lossy(&out.stdout)) {
                if !strip_key(&k) {
                    map.entry(k).or_insert(v);
                }
            }
        }
        if let Some(home) = std::env::var_os("HOME") {
            let env_d = std::path::PathBuf::from(home).join(".config/environment.d");
            if let Ok(rd) = std::fs::read_dir(&env_d) {
                let mut files: Vec<std::path::PathBuf> = rd
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("conf"))
                    .collect();
                files.sort();
                for f in files {
                    if let Ok(txt) = std::fs::read_to_string(&f) {
                        for (k, v) in parse_posix_env_lines(&txt) {
                            if !strip_key(&k) {
                                map.entry(k).or_insert(v);
                            }
                        }
                    }
                }
            }
        }
        let total_count = map.len();
        let added = total_count.saturating_sub(before);
        if !map.is_empty() {
            cmd.env_clear();
            for (k, v) in map {
                cmd.env(k, v);
            }
            return HydrationStats {
                machine_count: 0,
                user_count: added,
                total_count,
                source: "linux_systemd",
            };
        }
    }

    // Fallback (macOS direct binary fallback or empty hydration): strip MIPO/Qt host keys only.
    let mut kept = 0usize;
    for (k, _) in std::env::vars_os() {
        let s = k.to_string_lossy();
        if strip_key(&s) {
            cmd.env_remove(&k);
        } else {
            kept += 1;
        }
    }
    HydrationStats {
        machine_count: 0,
        user_count: 0,
        total_count: kept,
        source: "inherited_sanitized",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_strip(k: &str) -> bool {
        let u = k.trim().to_ascii_uppercase();
        u.starts_with("MIPO_") || u.starts_with("QT_") || u.starts_with("QML")
    }

    #[test]
    fn hydrates_windows_user_tokens_and_merges_machine_and_user_paths() {
        let baseline = vec![
            ("SystemRoot".to_owned(), r"C:\Windows".to_owned()),
            ("USERPROFILE".to_owned(), r"C:\Users\devuser".to_owned()),
            ("LOCALAPPDATA".to_owned(), r"C:\Users\devuser\AppData\Local".to_owned()),
            ("TEMP".to_owned(), r"C:\Users\devuser\AppData\Local\Temp".to_owned()),
            ("Path".to_owned(), r"C:\Windows\System32;C:\Extra\Bin".to_owned()),
            ("MIPO_APP_ID".to_owned(), "mipo.devproxy".to_owned()),
            ("QT_PLUGIN_PATH".to_owned(), r"C:\MIPO\plugins".to_owned()),
        ];
        let machine = vec![
            RegEnvEntry {
                name: "Path".to_owned(),
                value: r"%SystemRoot%\System32;C:\Program Files\nodejs".to_owned(),
                expand: true,
            },
            RegEnvEntry {
                name: "TEMP".to_owned(),
                value: r"%SystemRoot%\TEMP".to_owned(),
                expand: true,
            },
            RegEnvEntry {
                name: "SHARED_VAR".to_owned(),
                value: "from_machine".to_owned(),
                expand: false,
            },
            RegEnvEntry {
                name: "MACHINE_ONLY".to_owned(),
                value: "ok".to_owned(),
                expand: false,
            },
        ];
        let volatile_user = vec![RegEnvEntry {
            name: "APPDATA".to_owned(),
            value: r"C:\Users\devuser\AppData\Roaming".to_owned(),
            expand: false,
        }];
        let user = vec![
            RegEnvEntry {
                name: "APIFOX_ACCESS_TOKEN".to_owned(),
                value: "APS-secret%20token".to_owned(),
                expand: false,
            },
            RegEnvEntry {
                name: "SHARED_VAR".to_owned(),
                value: "from_user".to_owned(),
                expand: false,
            },
            RegEnvEntry {
                name: "Path".to_owned(),
                value: r"%USERPROFILE%\.local\bin;%APPDATA%\npm".to_owned(),
                expand: true,
            },
        ];

        let merged = merge_windows_env_layers(&baseline, &machine, &volatile_user, &user, test_strip);
        let as_map: HashMap<String, String> = merged
            .iter()
            .map(|(k, v)| (k.to_ascii_uppercase(), v.clone()))
            .collect();

        // User token stripped by SidecarManager is restored verbatim (literal `%` untouched for REG_SZ)
        assert_eq!(as_map.get("APIFOX_ACCESS_TOKEN").map(String::as_str), Some("APS-secret%20token"));
        // User overrides Machine; Machine-only survives; baseline TEMP not clobbered by C:\Windows\TEMP
        assert_eq!(as_map.get("SHARED_VAR").map(String::as_str), Some("from_user"));
        assert_eq!(as_map.get("MACHINE_ONLY").map(String::as_str), Some("ok"));
        assert_eq!(as_map.get("TEMP").map(String::as_str), Some(r"C:\Users\devuser\AppData\Local\Temp"));
        // MIPO & QT host keys are stripped
        assert!(!as_map.contains_key("MIPO_APP_ID"));
        assert!(!as_map.contains_key("QT_PLUGIN_PATH"));
        // PATH merges Machine + User + extra baseline, expands %SystemRoot% / %USERPROFILE% / %APPDATA%, and deduplicates
        let path_val = as_map.get("PATH").unwrap();
        assert_eq!(
            path_val,
            r"C:\Windows\System32;C:\Program Files\nodejs;C:\Users\devuser\.local\bin;C:\Users\devuser\AppData\Roaming\npm;C:\Extra\Bin"
        );
    }

    #[test]
    fn parses_posix_env_lines_cleanly() {
        let parsed = parse_posix_env_lines(
            "# comment\nAPIFOX_ACCESS_TOKEN=APS-123\nOPENAI_API_KEY=\"sk-abc\"\nINVALID KEY=1\n",
        );
        assert_eq!(
            parsed,
            vec![
                ("APIFOX_ACCESS_TOKEN".to_owned(), "APS-123".to_owned()),
                ("OPENAI_API_KEY".to_owned(), "sk-abc".to_owned()),
            ]
        );
    }
}
