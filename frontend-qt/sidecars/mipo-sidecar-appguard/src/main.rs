//! MIPO App Guard (`mipo.appguard`) MAPS v4 native sidecar.
//! Cross-platform file-handle monitoring, suspicious debugger detection, ACL hardening,
//! protected-process termination guard, and audit reporting.

use mipo_sidecar_rpc::{
    RpcContext, RpcErr, SidecarHandler, app_data_dir, normalize_local_path, now_iso_utc, now_ms,
    serve_stdio, sys_apps,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use uuid::Uuid;

const MAX_ALERTS: usize = 600;
const ALERT_COOLDOWN_MS: i64 = 15_000;
#[cfg(windows)]
const MAX_FILES_PER_WIN_SCAN: usize = 120;

#[cfg(unix)]
unsafe extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
    fn getppid() -> i32;
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GuardRule {
    id: String,
    name: String,
    paths: Vec<String>,
    #[serde(default)]
    trusted_processes: Vec<String>,
    #[serde(default = "default_true")]
    enabled: bool,
    #[serde(default)]
    hardened: bool,
    #[serde(default)]
    created_at: String,
    #[serde(skip)]
    last_scan_at: String,
    #[serde(skip)]
    alert_count: i64,
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug)]
struct GuardAlert {
    id: i64,
    timestamp_ms: i64,
    timestamp_iso: String,
    rule_id: String,
    rule_name: String,
    pid: i64,
    process_name: String,
    executable_path: String,
    command_line: String,
    accessed_path: String,
    access_kind: String,
    severity: String,
    status: String,
    note: String,
}

#[derive(Clone, Debug)]
struct ObservedAccess {
    pid: i64,
    process_name: String,
    executable_path: String,
    command_line: String,
    accessed_path: String,
    access_kind: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedConfig {
    schema: i32,
    interval_ms: i64,
    rules: Vec<GuardRule>,
}

struct GuardState {
    storage_path: PathBuf,
    monitoring: bool,
    interval_ms: i64,
    total_scans: i64,
    last_scan_iso: String,
    last_error: String,
    next_alert_id: i64,
    rules: Vec<GuardRule>,
    alerts: Vec<GuardAlert>,
    recent_alert_dedup_ms: HashMap<String, i64>,
    monitor_stop: Option<Arc<AtomicBool>>,
}

fn fail_result(code: &str, message: impl Into<String>) -> Value {
    json!({
        "ok": false,
        "errorCode": code,
        "message": message.into()
    })
}

fn normalize_proc_token(raw: &str) -> String {
    let mut s = raw.trim().to_ascii_lowercase();
    if let Some(stripped) = s.strip_suffix(".exe") {
        s = stripped.to_owned();
    }
    if let Some(stripped) = s.strip_suffix(".app") {
        s = stripped.to_owned();
    }
    if let Some(idx) = s.rfind(['/', '\\']) {
        s = s[idx + 1..].to_owned();
    }
    s
}

fn current_ppid() -> i64 {
    #[cfg(unix)]
    {
        unsafe { getppid() as i64 }
    }
    #[cfg(not(unix))]
    {
        0
    }
}

fn is_self_or_mipo_process(pid: i64, process_name: &str) -> bool {
    if pid <= 0 {
        return true;
    }
    if pid == std::process::id() as i64 {
        return true;
    }
    let ppid = current_ppid();
    if ppid > 0 && pid == ppid {
        return true;
    }
    let norm = normalize_proc_token(process_name);
    matches!(
        norm.as_str(),
        "mipo-ai"
            | "mipo-ai-host"
            | "mipo-app-runtime"
            | "mipo-sidecar-appguard"
            | "mipo-ai-app-registry-test"
            | "lsof"
            | "ps"
            | "icacls"
    )
}

fn is_protected_system_process(pid: i64, process_name: &str) -> bool {
    if pid <= 4 || pid == std::process::id() as i64 {
        return true;
    }
    let ppid = current_ppid();
    if ppid > 0 && pid == ppid {
        return true;
    }
    let norm = normalize_proc_token(process_name);
    matches!(
        norm.as_str(),
        "system"
            | "idle"
            | "smss"
            | "csrss"
            | "wininit"
            | "winlogon"
            | "services"
            | "lsass"
            | "svchost"
            | "dwm"
            | "explorer"
            | "launchd"
            | "kernel_task"
            | "windowserver"
            | "loginwindow"
            | "finder"
            | "dock"
            | "systemd"
            | "init"
            | "dbus-daemon"
            | "mipo-ai"
            | "mipo-ai-host"
            | "mipo-app-runtime"
            | "mipo-sidecar-appguard"
    )
}

fn home_dir() -> PathBuf {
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

fn expand_and_clean_path(raw: &str) -> String {
    let norm = normalize_local_path(raw);
    if norm.is_empty() {
        return String::new();
    }
    if norm == "~" {
        return home_dir().to_string_lossy().into_owned();
    }
    if let Some(rest) = norm.strip_prefix("~/").or_else(|| norm.strip_prefix("~\\")) {
        return home_dir().join(rest).to_string_lossy().into_owned();
    }
    norm
}

fn canonical_or_clean_path(raw: &str) -> String {
    let cleaned = expand_and_clean_path(raw);
    if cleaned.is_empty() {
        return String::new();
    }
    match fs::canonicalize(&cleaned) {
        Ok(c) => {
            let s = c.to_string_lossy().into_owned();
            #[cfg(windows)]
            {
                return s.strip_prefix(r"\\?\").unwrap_or(&s).to_owned();
            }
            #[cfg(not(windows))]
            {
                s
            }
        }
        Err(_) => cleaned,
    }
}

fn parse_whoami_user_sid(raw: &str) -> Option<String> {
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        // `whoami /user /fo csv /nh` outputs: `"HOST\User","S-1-5-21-..."`
        for token in trimmed.split(',') {
            let clean = token.trim().trim_matches('"').trim();
            if clean.starts_with("S-1-") && clean.len() >= 8 {
                return Some(format!("*{clean}"));
            }
        }
    }
    None
}

fn classify_windows_icacls_output(out: &str) -> (&'static str, bool, &'static str, &'static str) {
    let low = out.to_ascii_lowercase();
    let exposed = low.contains("everyone")
        || low.contains("builtin\\users")
        || low.contains("authenticated users")
        || low.contains("s-1-1-0")
        || low.contains("s-1-5-32-545")
        || low.contains("s-1-5-11");
    if exposed {
        return (
            "exposed",
            false,
            "NTFS 宽松（含 Users/Everyone）",
            "其他本机账户或继承权限可读取，建议点击「收紧权限」",
        );
    }
    // Check whether current user ACE is read-only (RX without F/M/W)
    let mut saw_non_system_rx = false;
    let mut saw_non_system_write = false;
    for line in low.lines() {
        let l = line.trim();
        if l.is_empty() || l.contains("nt authority\\system") || l.contains("s-1-5-18") {
            continue;
        }
        if l.contains("(f)") || l.contains("(m)") || l.contains("(w)") {
            saw_non_system_write = true;
        } else if l.contains("(rx)") || l.contains("(r)") {
            saw_non_system_rx = true;
        }
    }
    let read_only = saw_non_system_rx && !saw_non_system_write;
    if read_only {
        (
            "safe",
            true,
            "NTFS 已收紧（仅当前用户只读锁）",
            "仅当前用户只读与 SYSTEM 可访问",
        )
    } else {
        (
            "safe",
            false,
            "NTFS 已收紧（仅当前用户）",
            "仅当前用户与 SYSTEM 可访问",
        )
    }
}

#[cfg(windows)]
fn resolve_windows_user_principal() -> Option<String> {
    let mut cmd = Command::new("whoami");
    cmd.args(["/user", "/fo", "csv", "/nh"]);
    mipo_sidecar_rpc::hide_console_window(&mut cmd);
    if let Ok(out) = cmd.output()
        && out.status.success()
        && let Some(sid) = parse_whoami_user_sid(&String::from_utf8_lossy(&out.stdout))
    {
        return Some(sid);
    }
    let user = std::env::var("USERNAME").unwrap_or_default();
    let user = user.trim();
    if user.is_empty() {
        return None;
    }
    if let Ok(domain) = std::env::var("USERDOMAIN")
        && !domain.trim().is_empty()
    {
        return Some(format!("{}\\{user}", domain.trim()));
    }
    Some(user.to_owned())
}

#[cfg(windows)]
fn format_icacls_error(o: &std::process::Output) -> String {
    let stderr = String::from_utf8_lossy(&o.stderr).trim().to_owned();
    let stdout = String::from_utf8_lossy(&o.stdout).trim().to_owned();
    let detail = if !stderr.is_empty() { stderr } else { stdout };
    if detail.is_empty() {
        format!(
            "exit code {}（请确认当前账户拥有该目录所有权或该分区为 NTFS）",
            o.status.code().unwrap_or(-1)
        )
    } else {
        detail
    }
}

fn inspect_path_security(raw_path: &str) -> Value {
    let path = canonical_or_clean_path(raw_path);
    let p = Path::new(&path);
    if path.is_empty() || !p.exists() {
        return json!({
            "path": path,
            "exists": false,
            "risk": "missing",
            "modeText": "路径不存在",
            "summary": "目标路径不存在或已移动"
        });
    }

    #[cfg(windows)]
    {
        let mut cmd = Command::new("icacls");
        cmd.arg(&path);
        mipo_sidecar_rpc::hide_console_window(&mut cmd);
        let out = cmd
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default();
        let (risk, read_only_locked, mode_text, summary) = classify_windows_icacls_output(&out);
        return json!({
            "path": path,
            "exists": true,
            "isDir": p.is_dir(),
            "readOnlyLocked": read_only_locked,
            "risk": risk,
            "modeText": mode_text,
            "summary": summary
        });
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let Ok(meta) = fs::metadata(p) else {
            return json!({
                "path": path,
                "exists": true,
                "risk": "warning",
                "modeText": "无法读取权限",
                "summary": "无法检查文件系统权限位"
            });
        };
        let perm_bits = meta.permissions().mode() & 0o777;
        let group_or_other = (perm_bits & 0o077) != 0;
        let owner_write = (perm_bits & 0o200) != 0;
        let octal = format!("0{perm_bits:03o}");
        let mode_text = if group_or_other {
            format!("POSIX {octal}（组/其他用户可读）")
        } else if !owner_write {
            format!("POSIX {octal}（仅本人只读锁定）")
        } else {
            format!("POSIX {octal}（仅当前用户私有）")
        };
        json!({
            "path": path,
            "exists": true,
            "isDir": meta.is_dir(),
            "modeOctal": octal,
            "readOnlyLocked": !owner_write,
            "risk": if group_or_other { "exposed" } else { "safe" },
            "modeText": mode_text,
            "summary": if group_or_other {
                "权限偏宽松，建议点击「收紧权限」限制为仅当前用户可访问"
            } else {
                "已收紧为仅当前用户可访问"
            }
        })
    }
}

#[cfg(unix)]
fn walk_tree_entries(root: &Path, limit: usize) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            if out.len() >= limit {
                return out;
            }
            let p = entry.path();
            let Ok(meta) = fs::symlink_metadata(&p) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            out.push(p.clone());
            if meta.is_dir() {
                stack.push(p);
            }
        }
    }
    out
}

#[cfg(windows)]
mod win_probe {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    type Hmodule = *mut std::ffi::c_void;
    type Handle = *mut std::ffi::c_void;

    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const PROCESS_TERMINATE: u32 = 0x0001;
    const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
    const ERROR_SUCCESS: u32 = 0;
    const ERROR_MORE_DATA: u32 = 234;
    const INVALID_HANDLE_VALUE: Handle = -1isize as Handle;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct FileTime {
        low: u32,
        high: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct RmUniqueProcess {
        pid: u32,
        start_time: FileTime,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct RmProcessInfo {
        process: RmUniqueProcess,
        app_name: [u16; 256],
        service_short_name: [u16; 64],
        app_type: u32,
        app_status: u32,
        ts_session_id: u32,
        restartable: i32,
    }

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

    type FnRmStartSession = unsafe extern "system" fn(*mut u32, u32, *mut u16) -> u32;
    type FnRmRegisterResources = unsafe extern "system" fn(
        u32,
        u32,
        *const *const u16,
        u32,
        *const RmUniqueProcess,
        u32,
        *const *const u16,
    ) -> u32;
    type FnRmGetList = unsafe extern "system" fn(
        u32,
        *mut u32,
        *mut u32,
        *mut RmProcessInfo,
        *mut u32,
    ) -> u32;
    type FnRmEndSession = unsafe extern "system" fn(u32) -> u32;

    unsafe extern "system" {
        fn LoadLibraryW(name: *const u16) -> Hmodule;
        fn FreeLibrary(lib: Hmodule) -> i32;
        fn GetProcAddress(lib: Hmodule, proc_name: *const u8) -> *const std::ffi::c_void;
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
        fn QueryFullProcessImageNameW(
            process: Handle,
            flags: u32,
            exe_name: *mut u16,
            size: *mut u32,
        ) -> i32;
        fn TerminateProcess(process: Handle, exit_code: u32) -> i32;
        fn CloseHandle(handle: Handle) -> i32;
        fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> Handle;
        fn Process32FirstW(snapshot: Handle, entry: *mut ProcessEntry32W) -> i32;
        fn Process32NextW(snapshot: Handle, entry: *mut ProcessEntry32W) -> i32;
    }

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    fn from_wide_z(buf: &[u16]) -> String {
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..end])
    }

    pub fn process_image_path(pid: u32) -> String {
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                return String::new();
            }
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let out = if QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len) != 0 && len > 0
            {
                String::from_utf16_lossy(&buf[..len as usize])
            } else {
                String::new()
            };
            CloseHandle(h);
            out
        }
    }

    pub fn terminate_pid(pid: u32) -> Result<(), String> {
        unsafe {
            let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
            if h.is_null() {
                return Err("无法打开目标进程（可能需要管理员权限或进程已退出）".to_owned());
            }
            let ok = TerminateProcess(h, 1) != 0;
            CloseHandle(h);
            if ok {
                Ok(())
            } else {
                Err("终止进程失败（系统拒绝访问）".to_owned())
            }
        }
    }

    pub fn probe_path_handles(canonical_target: &str) -> Vec<ObservedAccess> {
        let mut found = Vec::new();
        let target_path = Path::new(canonical_target);
        let mut files = Vec::new();
        if target_path.is_file() {
            files.push(canonical_target.replace('/', "\\"));
        } else if target_path.is_dir() {
            let mut stack = vec![target_path.to_path_buf()];
            while let Some(d) = stack.pop() {
                if files.len() >= MAX_FILES_PER_WIN_SCAN {
                    break;
                }
                if let Ok(rd) = fs::read_dir(&d) {
                    for e in rd.flatten() {
                        if files.len() >= MAX_FILES_PER_WIN_SCAN {
                            break;
                        }
                        let p = e.path();
                        if p.is_dir() {
                            stack.push(p);
                        } else if p.is_file() {
                            files.push(p.to_string_lossy().replace('/', "\\"));
                        }
                    }
                }
            }
        }
        if files.is_empty() {
            return found;
        }

        unsafe {
            let dll_w = to_wide("Rstrtmgr.dll");
            let lib = LoadLibraryW(dll_w.as_ptr());
            if lib.is_null() {
                return found;
            }
            let p_start = GetProcAddress(lib, b"RmStartSession\0".as_ptr());
            let p_reg = GetProcAddress(lib, b"RmRegisterResources\0".as_ptr());
            let p_list = GetProcAddress(lib, b"RmGetList\0".as_ptr());
            let p_end = GetProcAddress(lib, b"RmEndSession\0".as_ptr());
            if !p_start.is_null() && !p_reg.is_null() && !p_list.is_null() && !p_end.is_null() {
                let fn_start: FnRmStartSession = std::mem::transmute(p_start);
                let fn_reg: FnRmRegisterResources = std::mem::transmute(p_reg);
                let fn_list: FnRmGetList = std::mem::transmute(p_list);
                let fn_end: FnRmEndSession = std::mem::transmute(p_end);
                let mut session = 0u32;
                let mut key = [0u16; 64];
                if fn_start(&mut session, 0, key.as_mut_ptr()) == ERROR_SUCCESS {
                    let wide_files: Vec<Vec<u16>> = files.iter().map(|s| to_wide(s)).collect();
                    let ptrs: Vec<*const u16> = wide_files.iter().map(|v| v.as_ptr()).collect();
                    if fn_reg(
                        session,
                        ptrs.len() as u32,
                        ptrs.as_ptr(),
                        0,
                        std::ptr::null(),
                        0,
                        std::ptr::null(),
                    ) == ERROR_SUCCESS
                    {
                        let mut needed = 0u32;
                        let mut count = 0u32;
                        let mut reason = 0u32;
                        let rc = fn_list(
                            session,
                            &mut needed,
                            &mut count,
                            std::ptr::null_mut(),
                            &mut reason,
                        );
                        if rc == ERROR_MORE_DATA && needed > 0 {
                            let mut infos = vec![
                                RmProcessInfo {
                                    process: RmUniqueProcess {
                                        pid: 0,
                                        start_time: FileTime { low: 0, high: 0 },
                                    },
                                    app_name: [0; 256],
                                    service_short_name: [0; 64],
                                    app_type: 0,
                                    app_status: 0,
                                    ts_session_id: 0,
                                    restartable: 0,
                                };
                                needed as usize
                            ];
                            count = needed;
                            if fn_list(
                                session,
                                &mut needed,
                                &mut count,
                                infos.as_mut_ptr(),
                                &mut reason,
                            ) == ERROR_SUCCESS
                            {
                                let mut seen = HashSet::new();
                                for info in infos.iter().take(count as usize) {
                                    let pid = info.process.pid as i64;
                                    let exe = process_image_path(info.process.pid);
                                    let app_name = from_wide_z(&info.app_name);
                                    let proc_name = if !exe.is_empty() {
                                        Path::new(&exe)
                                            .file_name()
                                            .and_then(|s| s.to_str())
                                            .unwrap_or(&app_name)
                                            .to_owned()
                                    } else {
                                        app_name
                                    };
                                    if is_self_or_mipo_process(pid, &proc_name) || !seen.insert(pid)
                                    {
                                        continue;
                                    }
                                    found.push(ObservedAccess {
                                        pid,
                                        process_name: proc_name,
                                        executable_path: exe,
                                        command_line: String::new(),
                                        accessed_path: canonical_target.to_owned(),
                                        access_kind: "file_handle".to_owned(),
                                    });
                                }
                            }
                        }
                    }
                    fn_end(session);
                }
            }
            FreeLibrary(lib);
        }
        found
    }

    pub fn probe_debuggers(rule_first_path: &str, debugger_tools: &[&str]) -> Vec<ObservedAccess> {
        let mut found = Vec::new();
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap == INVALID_HANDLE_VALUE || snap.is_null() {
                return found;
            }
            let mut pe: ProcessEntry32W = std::mem::zeroed();
            pe.dw_size = std::mem::size_of::<ProcessEntry32W>() as u32;
            if Process32FirstW(snap, &mut pe) != 0 {
                loop {
                    let pid = pe.th32_process_id as i64;
                    let name = from_wide_z(&pe.sz_exe_file);
                    let norm = normalize_proc_token(&name);
                    if !is_self_or_mipo_process(pid, &name) {
                        for &dbg in debugger_tools {
                            if norm.contains(dbg) {
                                found.push(ObservedAccess {
                                    pid,
                                    process_name: name.clone(),
                                    executable_path: process_image_path(pe.th32_process_id),
                                    command_line: String::new(),
                                    accessed_path: rule_first_path.to_owned(),
                                    access_kind: "debugger_suspect".to_owned(),
                                });
                                break;
                            }
                        }
                    }
                    if Process32NextW(snap, &mut pe) == 0 {
                        break;
                    }
                }
            }
            CloseHandle(snap);
        }
        found
    }
}

fn probe_accesses_for_path(target_path: &str) -> Vec<ObservedAccess> {
    let p = Path::new(target_path);
    if !p.exists() {
        return Vec::new();
    }
    let canonical_target = canonical_or_clean_path(target_path);

    #[cfg(target_os = "macos")]
    {
        let mut found = Vec::new();
        let lsof_bin = if Path::new("/usr/sbin/lsof").exists() {
            "/usr/sbin/lsof"
        } else {
            "lsof"
        };
        let mut cmd = Command::new(lsof_bin);
        cmd.args(["-F", "pcn", "-w"]);
        if Path::new(&canonical_target).is_dir() {
            cmd.args(["+D", &canonical_target]);
        } else {
            cmd.args(["--", &canonical_target]);
        }
        let Ok(out) = cmd.output() else {
            return found;
        };
        let text = String::from_utf8_lossy(&out.stdout);
        let mut cur_pid = 0i64;
        let mut cur_comm = String::new();
        let mut dedup: HashSet<String> = HashSet::new();
        for line in text.lines() {
            if line.is_empty() {
                continue;
            }
            let (tag, val) = line.split_at(1);
            let val = val.trim();
            match tag {
                "p" => {
                    cur_pid = val.parse::<i64>().unwrap_or(0);
                    cur_comm.clear();
                }
                "c" => {
                    cur_comm = val.to_owned();
                }
                "n" if cur_pid > 0 => {
                    if is_self_or_mipo_process(cur_pid, &cur_comm) {
                        continue;
                    }
                    if !val.starts_with(&canonical_target) {
                        continue;
                    }
                    let key = format!("{cur_pid}|{val}");
                    if !dedup.insert(key) {
                        continue;
                    }
                    let mut cmd_line = String::new();
                    let mut exe_path = String::new();
                    if let Ok(ps_out) = Command::new("/bin/ps")
                        .args(["-p", &cur_pid.to_string(), "-o", "args="])
                        .output()
                    {
                        cmd_line = String::from_utf8_lossy(&ps_out.stdout).trim().to_owned();
                        exe_path = cmd_line
                            .split_whitespace()
                            .next()
                            .unwrap_or("")
                            .to_owned();
                    }
                    let pname = if cur_comm.is_empty() {
                        format!("pid-{cur_pid}")
                    } else {
                        cur_comm.clone()
                    };
                    found.push(ObservedAccess {
                        pid: cur_pid,
                        process_name: pname,
                        executable_path: exe_path,
                        command_line: cmd_line,
                        accessed_path: val.to_owned(),
                        access_kind: "file_handle".to_owned(),
                    });
                }
                _ => {}
            }
        }
        return found;
    }

    #[cfg(target_os = "linux")]
    {
        let mut found = Vec::new();
        let Ok(rd) = fs::read_dir("/proc") else {
            return found;
        };
        let mut dedup: HashSet<String> = HashSet::new();
        let target_prefix = format!("{canonical_target}/");
        for entry in rd.flatten() {
            let fname = entry.file_name();
            let Ok(pid) = fname.to_string_lossy().parse::<i64>() else {
                continue;
            };
            if pid <= 0 {
                continue;
            }
            let comm = fs::read_to_string(format!("/proc/{pid}/comm"))
                .unwrap_or_default()
                .trim()
                .to_owned();
            if is_self_or_mipo_process(pid, &comm) {
                continue;
            }
            let exe_path = fs::read_link(format!("/proc/{pid}/exe"))
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
            let cmd_line = fs::read(format!("/proc/{pid}/cmdline"))
                .map(|mut b| {
                    for x in &mut b {
                        if *x == 0 {
                            *x = b' ';
                        }
                    }
                    String::from_utf8_lossy(&b).trim().to_owned()
                })
                .unwrap_or_default();

            let mut check_link = |link_path: PathBuf| {
                let Ok(resolved) = fs::read_link(&link_path) else {
                    return;
                };
                let clean = resolved.to_string_lossy().into_owned();
                if clean != canonical_target && !clean.starts_with(&target_prefix) {
                    return;
                }
                let key = format!("{pid}|{clean}");
                if !dedup.insert(key) {
                    return;
                }
                let pname = if comm.is_empty() {
                    Path::new(&exe_path)
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_owned()
                } else {
                    comm.clone()
                };
                found.push(ObservedAccess {
                    pid,
                    process_name: pname,
                    executable_path: exe_path.clone(),
                    command_line: cmd_line.clone(),
                    accessed_path: clean,
                    access_kind: "file_handle".to_owned(),
                });
            };

            check_link(PathBuf::from(format!("/proc/{pid}/cwd")));
            if let Ok(fds) = fs::read_dir(format!("/proc/{pid}/fd")) {
                for fd in fds.flatten() {
                    check_link(fd.path());
                }
            }
        }
        return found;
    }

    #[cfg(windows)]
    {
        return win_probe::probe_path_handles(&canonical_target);
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
    {
        let _ = canonical_target;
        Vec::new()
    }
}

fn probe_suspicious_debuggers(rule: &GuardRule) -> Vec<ObservedAccess> {
    const DEBUGGER_TOOLS: &[&str] = &[
        "procdump",
        "cheatengine",
        "x64dbg",
        "x32dbg",
        "ollydbg",
        "processhacker",
        "frida",
        "mimikatz",
    ];
    let target_token = normalize_proc_token(&rule.name);
    if target_token.len() < 3 {
        return Vec::new();
    }
    let first_path = rule.paths.first().cloned().unwrap_or_default();

    #[cfg(windows)]
    {
        win_probe::probe_debuggers(&first_path, DEBUGGER_TOOLS)
    }
    #[cfg(not(windows))]
    {
        let mut found = Vec::new();
        let Ok(out) = Command::new("/bin/ps")
            .args(["-ax", "-o", "pid=,comm=,args="])
            .output()
        else {
            return found;
        };
        let text = String::from_utf8_lossy(&out.stdout);
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() {
                continue;
            }
            let Some(sp1) = line.find(' ') else {
                continue;
            };
            let pid = line[..sp1].parse::<i64>().unwrap_or(0);
            let rest = line[sp1 + 1..].trim();
            let (comm, args) = match rest.find(' ') {
                Some(sp2) => (&rest[..sp2], rest[sp2 + 1..].trim()),
                None => (rest, rest),
            };
            if is_self_or_mipo_process(pid, comm) {
                continue;
            }
            let lower_comm = normalize_proc_token(comm);
            let lower_args = args.to_ascii_lowercase();
            for &dbg in DEBUGGER_TOOLS {
                if lower_comm.contains(dbg)
                    && (lower_args.contains(&target_token) || lower_args.contains("-p"))
                {
                    let pname = Path::new(comm)
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or(comm)
                        .to_owned();
                    found.push(ObservedAccess {
                        pid,
                        process_name: pname,
                        executable_path: comm.to_owned(),
                        command_line: args.to_owned(),
                        accessed_path: first_path.clone(),
                        access_kind: "debugger_suspect".to_owned(),
                    });
                    break;
                }
            }
        }
        found
    }
}

fn is_process_trusted(rule: &GuardRule, process_name: &str, executable_path: &str) -> bool {
    let norm_proc = normalize_proc_token(process_name);
    let norm_exe = normalize_proc_token(executable_path);
    let exe_low = executable_path.to_ascii_lowercase();
    for allowed in &rule.trusted_processes {
        let norm_allowed = normalize_proc_token(allowed);
        if norm_allowed.is_empty() {
            continue;
        }
        if norm_proc == norm_allowed || norm_exe == norm_allowed {
            return true;
        }
        if !exe_low.is_empty() && exe_low.contains(&allowed.to_ascii_lowercase()) {
            return true;
        }
    }
    false
}

impl GuardState {
    fn default_storage_path() -> PathBuf {
        let app_dir = app_data_dir("mipo-appguard");
        let target = app_dir.join("appguard-rules.json");
        if !target.exists()
            && let Ok(root) = std::env::var("MIPO_DATA_ROOT")
            && !root.trim().is_empty()
        {
            let legacy = PathBuf::from(root.trim())
                .join("platform")
                .join("appguard-rules.json");
            if legacy.exists() {
                let _ = fs::copy(&legacy, &target);
            }
        }
        target
    }

    fn new() -> Self {
        let mut st = Self {
            storage_path: Self::default_storage_path(),
            monitoring: false,
            interval_ms: 2000,
            total_scans: 0,
            last_scan_iso: String::new(),
            last_error: String::new(),
            next_alert_id: 1,
            rules: Vec::new(),
            alerts: Vec::new(),
            recent_alert_dedup_ms: HashMap::new(),
            monitor_stop: None,
        };
        st.load_config();
        st
    }

    fn load_config(&mut self) {
        if self.storage_path.as_os_str().is_empty() {
            return;
        }
        let Ok(raw) = fs::read_to_string(&self.storage_path) else {
            return;
        };
        let Ok(cfg) = serde_json::from_str::<PersistedConfig>(&raw) else {
            return;
        };
        self.interval_ms = cfg.interval_ms.clamp(1000, 30_000);
        self.rules.clear();
        for mut r in cfg.rules {
            r.id = r.id.trim().to_owned();
            r.name = r.name.trim().to_owned();
            let mut clean_paths = Vec::new();
            for p in r.paths {
                let np = expand_and_clean_path(&p);
                if !np.is_empty() && !clean_paths.contains(&np) {
                    clean_paths.push(np);
                }
            }
            r.paths = clean_paths;
            let mut clean_trusted = Vec::new();
            for t in r.trusted_processes {
                let nt = t.trim().to_owned();
                if !nt.is_empty()
                    && !clean_trusted
                        .iter()
                        .any(|x: &String| x.eq_ignore_ascii_case(&nt))
                {
                    clean_trusted.push(nt);
                }
            }
            r.trusted_processes = clean_trusted;
            if !r.id.is_empty() && !r.name.is_empty() && !r.paths.is_empty() {
                self.rules.push(r);
            }
        }
    }

    fn save_config(&self) {
        if self.storage_path.as_os_str().is_empty() {
            return;
        }
        if let Some(parent) = self.storage_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let cfg = PersistedConfig {
            schema: 1,
            interval_ms: self.interval_ms,
            rules: self.rules.clone(),
        };
        if let Ok(text) = serde_json::to_string_pretty(&cfg) {
            let _ = fs::write(&self.storage_path, text.as_bytes());
        }
    }

    fn rule_to_json(&self, rule: &GuardRule) -> Value {
        let mut path_details = Vec::new();
        let mut all_safe = !rule.paths.is_empty();
        for p in &rule.paths {
            let sec = inspect_path_security(p);
            if sec["risk"].as_str() != Some("safe") {
                all_safe = false;
            }
            path_details.push(sec);
        }
        json!({
            "id": rule.id,
            "name": rule.name,
            "paths": rule.paths,
            "pathDetails": path_details,
            "trustedProcesses": rule.trusted_processes,
            "enabled": rule.enabled,
            "hardened": rule.hardened || all_safe,
            "createdAt": rule.created_at,
            "lastScanAt": rule.last_scan_at,
            "alertCount": rule.alert_count,
        })
    }

    fn alert_to_json(alert: &GuardAlert) -> Value {
        json!({
            "id": alert.id,
            "timestampMs": alert.timestamp_ms,
            "timestampIso": alert.timestamp_iso,
            "ruleId": alert.rule_id,
            "ruleName": alert.rule_name,
            "pid": alert.pid,
            "processName": alert.process_name,
            "executablePath": alert.executable_path,
            "commandLine": alert.command_line,
            "accessedPath": alert.accessed_path,
            "accessKind": alert.access_kind,
            "severity": alert.severity,
            "status": alert.status,
            "note": alert.note,
            "canTerminate": !is_protected_system_process(alert.pid, &alert.process_name),
        })
    }

    fn status_json(&self) -> Value {
        let enabled_rules = self.rules.iter().filter(|r| r.enabled).count();
        let active_alerts = self.alerts.iter().filter(|a| a.status == "active").count();
        let platform = if cfg!(windows) {
            "windows"
        } else if cfg!(target_os = "macos") {
            "macos"
        } else {
            "linux"
        };
        json!({
            "monitoring": self.monitoring,
            "intervalMs": self.interval_ms,
            "ruleCount": self.rules.len(),
            "enabledRuleCount": enabled_rules,
            "alertCount": self.alerts.len(),
            "activeAlertCount": active_alerts,
            "totalScans": self.total_scans,
            "lastScanIso": self.last_scan_iso,
            "lastError": self.last_error,
            "platform": platform,
        })
    }
}

struct AppGuardSidecar {
    state: Arc<Mutex<GuardState>>,
    #[cfg_attr(not(windows), allow(dead_code))]
    bg_acl_jobs: Arc<Mutex<HashSet<String>>>,
}

impl AppGuardSidecar {
    fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(GuardState::new())),
            bg_acl_jobs: Arc::new(Mutex::new(HashSet::new())),
        }
    }

    fn platform_security_posture(&self) -> Value {
        let mut items = Vec::new();
        #[cfg(target_os = "macos")]
        {
            items.push(json!({
                "title": "文件句柄实时扫描 (lsof)",
                "status": "ready",
                "detail": "实时识别打开受保护软件目录或文件的外部进程 PID、进程名与完整路径，支持一键终止或加入白名单。"
            }));
            items.push(json!({
                "title": "POSIX 0700/0600 权限收紧与防篡改",
                "status": "ready",
                "detail": "一键将受保护目录收紧为仅当前用户可读写（0700/0600），并支持只读锁定防止第三方静默篡改。"
            }));
            items.push(json!({
                "title": "macOS 系统级进程隔离 (SIP / TCC)",
                "status": "info",
                "detail": "macOS 系统已由 SIP 与 Hardened Runtime 阻止普通软件读取已签名应用内存；用户态无需内核驱动即可完成目录权限与未授权访问监测。"
            }));
        }
        #[cfg(windows)]
        {
            items.push(json!({
                "title": "Windows 进程句柄与占用检测 (RestartManager + Toolhelp)",
                "status": "ready",
                "detail": "原生调用 Win32 Restart Manager 与进程快照监测占用受保护文件的外部程序，并检测可疑调试/内存转储工具。"
            }));
            items.push(json!({
                "title": "NTFS ACL 权限收紧 (icacls)",
                "status": "ready",
                "detail": "一键移除受保护目录对 Users / Everyone 的读取权限，仅保留当前用户与 SYSTEM 访问。"
            }));
            items.push(json!({
                "title": "无驱动安全边界说明",
                "status": "info",
                "detail": "本应用采用纯用户态零驱动架构（不会引发蓝屏或误报）。可监测并拦截非白名单访问，若需阻止同账户管理员权限程序强制读文件，请结合独立系统账号或系统加密。"
            }));
        }
        #[cfg(target_os = "linux")]
        {
            let yama_state = match fs::read_to_string("/proc/sys/kernel/yama/ptrace_scope") {
                Ok(raw) => match raw.trim() {
                    "0" => "ptrace_scope=0（宽松，建议设为 1）".to_owned(),
                    "1" => "ptrace_scope=1（已阻止非父进程附加调试）".to_owned(),
                    v => format!("ptrace_scope={v}（严格隔离）"),
                },
                Err(_) => "未检测到 Yama".to_owned(),
            };
            items.push(json!({
                "title": "/proc 文件描述符原生实时监测",
                "status": "ready",
                "detail": "直接扫描 /proc/<pid>/fd 与 cwd，零额外依赖即时发现读取受保护路径的外部进程。"
            }));
            items.push(json!({
                "title": "POSIX 0700/0600 权限收紧",
                "status": "ready",
                "detail": "一键收紧目录为 0700、文件为 0600，防止同机其他账户与低权限沙箱读取。"
            }));
            items.push(json!({
                "title": "Linux Yama 进程内存保护",
                "status": "info",
                "detail": yama_state
            }));
        }
        json!({ "ok": true, "items": items })
    }

    fn set_storage_path(&self, ctx: &RpcContext, file_path: &str) -> Value {
        let mut st = self.state.lock().unwrap();
        st.storage_path = PathBuf::from(expand_and_clean_path(file_path));
        st.rules.clear();
        st.alerts.clear();
        st.recent_alert_dedup_ms.clear();
        if !st.storage_path.as_os_str().is_empty() {
            st.load_config();
        }
        let status = st.status_json();
        drop(st);
        ctx.notify("rulesChanged", json!({}));
        ctx.notify("alertsChanged", json!({}));
        ctx.notify("stateChanged", status);
        json!({ "ok": true })
    }

    fn list_rules(&self) -> Value {
        let st = self.state.lock().unwrap();
        Value::Array(st.rules.iter().map(|r| st.rule_to_json(r)).collect())
    }

    fn add_rule(&self, ctx: &RpcContext, input: &Value) -> Value {
        let name = input["name"].as_str().unwrap_or("").trim().to_owned();
        if name.is_empty() {
            return fail_result("INVALID_NAME", "请输入要保护的软件或目标名称");
        }
        let mut raw_paths = Vec::new();
        if let Some(p_str) = input["paths"].as_str() {
            raw_paths.push(p_str.to_owned());
        } else if let Some(arr) = input["paths"].as_array() {
            for v in arr {
                if let Some(s) = v.as_str() {
                    raw_paths.push(s.to_owned());
                }
            }
        }
        if let Some(single) = input["path"].as_str()
            && !single.trim().is_empty()
        {
            raw_paths.push(single.to_owned());
        }

        let mut clean_paths = Vec::new();
        for rp in raw_paths {
            let p = expand_and_clean_path(&rp);
            if p.is_empty() {
                continue;
            }
            if !Path::new(&p).exists() {
                return fail_result("PATH_NOT_FOUND", format!("受保护路径不存在：{p}"));
            }
            let canon = canonical_or_clean_path(&p);
            if !clean_paths.contains(&canon) {
                clean_paths.push(canon);
            }
        }
        if clean_paths.is_empty() {
            return fail_result("PATH_REQUIRED", "请至少选择一个存在的受保护目录或文件");
        }

        let mut trusted = Vec::new();
        if let Some(arr) = input["trustedProcesses"].as_array() {
            for tv in arr {
                if let Some(tok) = tv.as_str().map(str::trim).filter(|s| !s.is_empty())
                    && !trusted.iter().any(|x: &String| x.eq_ignore_ascii_case(tok))
                {
                    trusted.push(tok.to_owned());
                }
            }
        }

        let rule = GuardRule {
            id: format!("guard-{}", &Uuid::new_v4().simple().to_string()[..12]),
            name,
            paths: clean_paths,
            trusted_processes: trusted,
            enabled: input["enabled"].as_bool().unwrap_or(true),
            hardened: false,
            created_at: now_iso_utc(),
            last_scan_at: String::new(),
            alert_count: 0,
        };

        let (rule_json, status) = {
            let mut st = self.state.lock().unwrap();
            let rj = st.rule_to_json(&rule);
            st.rules.push(rule);
            st.save_config();
            (rj, st.status_json())
        };
        ctx.notify("rulesChanged", json!({}));
        ctx.notify("stateChanged", status);
        json!({ "ok": true, "rule": rule_json })
    }

    fn update_rule(&self, ctx: &RpcContext, rule_id: &str, patch: &Value) -> Value {
        let mut st = self.state.lock().unwrap();
        let Some(idx) = st.rules.iter().position(|r| r.id == rule_id) else {
            return fail_result("RULE_NOT_FOUND", "未找到该保护规则");
        };
        if let Some(n) = patch.get("name").and_then(Value::as_str).map(str::trim)
            && !n.is_empty()
        {
            st.rules[idx].name = n.to_owned();
        }
        if let Some(en) = patch.get("enabled").and_then(Value::as_bool) {
            st.rules[idx].enabled = en;
        }
        if let Some(arr) = patch.get("paths").and_then(Value::as_array) {
            let mut next = Vec::new();
            for pv in arr {
                if let Some(s) = pv.as_str() {
                    let p = canonical_or_clean_path(s);
                    if !p.is_empty() && Path::new(&p).exists() && !next.contains(&p) {
                        next.push(p);
                    }
                }
            }
            if !next.is_empty() {
                st.rules[idx].paths = next;
            }
        }
        if let Some(arr) = patch.get("trustedProcesses").and_then(Value::as_array) {
            let mut next = Vec::new();
            for tv in arr {
                if let Some(t) = tv.as_str().map(str::trim).filter(|s| !s.is_empty())
                    && !next.iter().any(|x: &String| x.eq_ignore_ascii_case(t))
                {
                    next.push(t.to_owned());
                }
            }
            st.rules[idx].trusted_processes = next;
        }
        st.save_config();
        let rj = st.rule_to_json(&st.rules[idx]);
        let status = st.status_json();
        drop(st);
        ctx.notify("rulesChanged", json!({}));
        ctx.notify("stateChanged", status);
        json!({ "ok": true, "rule": rj })
    }

    fn remove_rule(&self, ctx: &RpcContext, rule_id: &str) -> Value {
        let mut st = self.state.lock().unwrap();
        let Some(idx) = st.rules.iter().position(|r| r.id == rule_id) else {
            return fail_result("RULE_NOT_FOUND", "未找到该保护规则");
        };
        st.rules.remove(idx);
        st.save_config();
        let status = st.status_json();
        drop(st);
        ctx.notify("rulesChanged", json!({}));
        ctx.notify("stateChanged", status);
        json!({ "ok": true })
    }

    fn trust_process(&self, ctx: &RpcContext, rule_id: &str, process_name: &str) -> Value {
        let cleaned = process_name.trim();
        if cleaned.is_empty() {
            return fail_result("INVALID_PROCESS", "进程名不能为空");
        }
        let mut st = self.state.lock().unwrap();
        let Some(idx) = st.rules.iter().position(|r| r.id == rule_id) else {
            return fail_result("RULE_NOT_FOUND", "未找到该保护规则");
        };
        if !st.rules[idx]
            .trusted_processes
            .iter()
            .any(|x| x.eq_ignore_ascii_case(cleaned))
        {
            st.rules[idx].trusted_processes.push(cleaned.to_owned());
        }
        let mut changed_alerts = false;
        let norm_target = normalize_proc_token(cleaned);
        for a in &mut st.alerts {
            if a.rule_id == rule_id
                && normalize_proc_token(&a.process_name) == norm_target
                && a.status == "active"
            {
                a.status = "trusted".to_owned();
                a.note = "已加入白名单".to_owned();
                changed_alerts = true;
            }
        }
        st.save_config();
        let rj = st.rule_to_json(&st.rules[idx]);
        let status = st.status_json();
        drop(st);
        ctx.notify("rulesChanged", json!({}));
        if changed_alerts {
            ctx.notify("alertsChanged", json!({}));
        }
        ctx.notify("stateChanged", status);
        json!({ "ok": true, "rule": rj })
    }

    fn untrust_process(&self, ctx: &RpcContext, rule_id: &str, process_name: &str) -> Value {
        let norm = normalize_proc_token(process_name);
        let mut st = self.state.lock().unwrap();
        let Some(idx) = st.rules.iter().position(|r| r.id == rule_id) else {
            return fail_result("RULE_NOT_FOUND", "未找到该保护规则");
        };
        st.rules[idx]
            .trusted_processes
            .retain(|item| normalize_proc_token(item) != norm);
        st.save_config();
        let rj = st.rule_to_json(&st.rules[idx]);
        drop(st);
        ctx.notify("rulesChanged", json!({}));
        json!({ "ok": true, "rule": rj })
    }

    fn scan_now_inner(state: &Arc<Mutex<GuardState>>, ctx: &RpcContext) -> Value {
        let now = now_ms();
        let now_iso = now_iso_utc();
        let enabled_rules: Vec<GuardRule> = {
            let st = state.lock().unwrap();
            st.rules.iter().filter(|r| r.enabled).cloned().collect()
        };

        let mut all_observations: Vec<(String, String, Vec<ObservedAccess>)> = Vec::new();
        for rule in &enabled_rules {
            let mut obs = Vec::new();
            for p in &rule.paths {
                obs.extend(probe_accesses_for_path(p));
            }
            obs.extend(probe_suspicious_debuggers(rule));
            all_observations.push((rule.id.clone(), rule.name.clone(), obs));
        }

        let mut new_alerts = 0i64;
        let status = {
            let mut st = state.lock().unwrap();
            for (rule_id, rule_name, observations) in all_observations {
                let Some(rule_idx) = st.rules.iter().position(|r| r.id == rule_id) else {
                    continue;
                };
                st.rules[rule_idx].last_scan_at = now_iso.clone();
                for obs in observations {
                    if is_process_trusted(
                        &st.rules[rule_idx],
                        &obs.process_name,
                        &obs.executable_path,
                    ) {
                        continue;
                    }
                    let dedup_key = format!(
                        "{}|{}|{}|{}",
                        rule_id, obs.pid, obs.access_kind, obs.accessed_path
                    );
                    if let Some(&prev) = st.recent_alert_dedup_ms.get(&dedup_key)
                        && (now - prev) < ALERT_COOLDOWN_MS
                    {
                        continue;
                    }
                    st.recent_alert_dedup_ms.insert(dedup_key, now);

                    let alert_id = st.next_alert_id;
                    st.next_alert_id += 1;
                    let alert = GuardAlert {
                        id: alert_id,
                        timestamp_ms: now,
                        timestamp_iso: now_iso.clone(),
                        rule_id: rule_id.clone(),
                        rule_name: rule_name.clone(),
                        pid: obs.pid,
                        process_name: obs.process_name,
                        executable_path: obs.executable_path,
                        command_line: obs.command_line,
                        accessed_path: obs.accessed_path,
                        access_kind: obs.access_kind,
                        severity: "high".to_owned(),
                        status: "active".to_owned(),
                        note: String::new(),
                    };
                    st.alerts.insert(0, alert);
                    if st.alerts.len() > MAX_ALERTS {
                        st.alerts.truncate(MAX_ALERTS);
                    }
                    st.rules[rule_idx].alert_count += 1;
                    new_alerts += 1;
                }
            }
            st.total_scans += 1;
            st.last_scan_iso = now_iso;
            st.status_json()
        };

        if new_alerts > 0 {
            ctx.notify("alertsChanged", json!({}));
            ctx.notify("rulesChanged", json!({}));
        }
        ctx.notify("stateChanged", status.clone());
        json!({
            "ok": true,
            "newAlerts": new_alerts,
            "status": status
        })
    }

    fn start_monitoring(&self, ctx: &RpcContext, interval_ms: i64) -> Value {
        let clamped = interval_ms.clamp(1000, 30_000);
        let stop_flag = Arc::new(AtomicBool::new(false));
        let status = {
            let mut st = self.state.lock().unwrap();
            if let Some(prev) = st.monitor_stop.take() {
                prev.store(true, Ordering::SeqCst);
            }
            st.interval_ms = clamped;
            st.monitoring = true;
            st.last_error.clear();
            st.monitor_stop = Some(stop_flag.clone());
            st.save_config();
            st.status_json()
        };
        ctx.notify("stateChanged", status);

        let _ = Self::scan_now_inner(&self.state, ctx);

        let state_bg = self.state.clone();
        let ctx_bg = ctx.clone();
        std::thread::spawn(move || {
            while !stop_flag.load(Ordering::SeqCst) {
                let mut slept = 0i64;
                while slept < clamped && !stop_flag.load(Ordering::SeqCst) {
                    let step = (clamped - slept).min(200);
                    std::thread::sleep(Duration::from_millis(step as u64));
                    slept += step;
                }
                if stop_flag.load(Ordering::SeqCst) {
                    break;
                }
                let _ = Self::scan_now_inner(&state_bg, &ctx_bg);
            }
        });

        let final_status = self.state.lock().unwrap().status_json();
        json!({ "ok": true, "status": final_status })
    }

    fn stop_monitoring(&self, ctx: &RpcContext) -> Value {
        let status = {
            let mut st = self.state.lock().unwrap();
            st.monitoring = false;
            if let Some(prev) = st.monitor_stop.take() {
                prev.store(true, Ordering::SeqCst);
            }
            st.status_json()
        };
        ctx.notify("stateChanged", status.clone());
        json!({ "ok": true, "status": status })
    }

    fn list_alerts(&self, rule_id: &str, status_filter: &str) -> Value {
        let r_filter = rule_id.trim();
        let s_filter = status_filter.trim().to_ascii_lowercase();
        let st = self.state.lock().unwrap();
        let out: Vec<Value> = st
            .alerts
            .iter()
            .filter(|a| {
                (r_filter.is_empty() || r_filter == "all" || a.rule_id == r_filter)
                    && (s_filter.is_empty() || s_filter == "all" || a.status == s_filter)
            })
            .map(GuardState::alert_to_json)
            .collect();
        Value::Array(out)
    }

    fn dismiss_alert(&self, ctx: &RpcContext, alert_id: i64) -> Value {
        let mut st = self.state.lock().unwrap();
        let Some(a) = st.alerts.iter_mut().find(|a| a.id == alert_id) else {
            return fail_result("ALERT_NOT_FOUND", "未找到该告警记录");
        };
        a.status = "dismissed".to_owned();
        a.note = "已忽略".to_owned();
        let status = st.status_json();
        drop(st);
        ctx.notify("alertsChanged", json!({}));
        ctx.notify("stateChanged", status);
        json!({ "ok": true })
    }

    fn clear_alerts(&self, ctx: &RpcContext) -> Value {
        let status = {
            let mut st = self.state.lock().unwrap();
            st.alerts.clear();
            st.recent_alert_dedup_ms.clear();
            for r in &mut st.rules {
                r.alert_count = 0;
            }
            st.status_json()
        };
        ctx.notify("alertsChanged", json!({}));
        ctx.notify("rulesChanged", json!({}));
        ctx.notify("stateChanged", status);
        json!({ "ok": true })
    }

    fn terminate_process(&self, ctx: &RpcContext, pid: i64, force: bool) -> Value {
        let mut detected_name = {
            let st = self.state.lock().unwrap();
            st.alerts
                .iter()
                .find(|a| a.pid == pid && !a.process_name.is_empty())
                .map(|a| a.process_name.clone())
                .unwrap_or_default()
        };
        if detected_name.is_empty() && pid > 0 {
            #[cfg(windows)]
            {
                let exe = win_probe::process_image_path(pid as u32);
                if let Some(f) = Path::new(&exe).file_name().and_then(|s| s.to_str()) {
                    detected_name = f.to_owned();
                }
            }
            #[cfg(not(windows))]
            {
                if let Ok(out) = Command::new("/bin/ps")
                    .args(["-p", &pid.to_string(), "-o", "comm="])
                    .output()
                {
                    detected_name = String::from_utf8_lossy(&out.stdout).trim().to_owned();
                }
            }
        }

        if is_protected_system_process(pid, &detected_name) {
            return fail_result(
                "PROTECTED_SYSTEM_PROCESS",
                "为保证系统稳定，拒绝终止系统核心进程或 MIPO 自身进程",
            );
        }

        #[cfg(windows)]
        {
            if let Err(err_msg) = win_probe::terminate_pid(pid as u32) {
                return fail_result("TERMINATE_FAILED", err_msg);
            }
        }
        #[cfg(unix)]
        {
            let sig = if force { 9 } else { 15 }; // SIGKILL : SIGTERM
            let rc = unsafe { kill(pid as i32, sig) };
            if rc != 0 {
                let err_no = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
                // ESRCH == 3 on macOS & Linux (process already exited)
                if err_no != 3 {
                    return fail_result(
                        "TERMINATE_FAILED",
                        format!("无法终止进程 PID {pid}（权限不足或进程受系统保护）"),
                    );
                }
            }
        }

        let status = {
            let mut st = self.state.lock().unwrap();
            for a in &mut st.alerts {
                if a.pid == pid && a.status == "active" {
                    a.status = "terminated".to_owned();
                    a.note = if force {
                        "已强制终止进程".to_owned()
                    } else {
                        "已终止可疑进程".to_owned()
                    };
                }
            }
            st.status_json()
        };
        ctx.notify("alertsChanged", json!({}));
        ctx.notify("stateChanged", status);
        json!({ "ok": true, "pid": pid })
    }

    fn harden_path_permissions(
        &self,
        ctx: &RpcContext,
        raw_path: &str,
        read_only_lock: bool,
    ) -> Value {
        let path = canonical_or_clean_path(raw_path);
        let p = Path::new(&path);
        if path.is_empty() || !p.exists() {
            return fail_result("PATH_NOT_FOUND", "目标路径不存在");
        }

        #[cfg(windows)]
        {
            let Some(user_principal) = resolve_windows_user_principal() else {
                return fail_result("USER_UNKNOWN", "无法识别当前 Windows 用户名或安全标识符");
            };
            let is_dir = p.is_dir();
            let user_perm = if is_dir {
                if read_only_lock {
                    "(OI)(CI)RX"
                } else {
                    "(OI)(CI)F"
                }
            } else if read_only_lock {
                "RX"
            } else {
                "F"
            };
            let sys_perm = if is_dir { "(OI)(CI)F" } else { "F" };
            let user_grant = format!("{user_principal}:{user_perm}");
            let sys_grant = format!("*S-1-5-18:{sys_perm}");

            // Step 1: Lock root path immediately without `/T` (<50ms) so giant data folders
            // (e.g. D:\WeChat Files with 50k+ files) never block the UI or time out the RPC.
            let mut cmd = Command::new("icacls");
            cmd.args([
                &path,
                "/inheritance:r",
                "/grant:r",
                &user_grant,
                "/grant:r",
                &sys_grant,
                "/C",
            ]);
            mipo_sidecar_rpc::hide_console_window(&mut cmd);
            match cmd.output() {
                Ok(o) if o.status.success() => {}
                Ok(o) => {
                    let post = inspect_path_security(&path);
                    if post["risk"].as_str() != Some("safe") {
                        return fail_result(
                            "ACL_FAILED",
                            format!("收紧 NTFS 权限失败：{}", format_icacls_error(&o)),
                        );
                    }
                }
                Err(e) => {
                    return fail_result("ACL_FAILED", format!("收紧 NTFS 权限失败：{e}"));
                }
            }

            // Step 2: Propagate ACLs recursively to subdirectories/files in a deduplicated
            // background thread without blocking JSON-RPC; locked files are skipped via `/C`.
            if is_dir {
                let job_key = format!("harden:{}", path.to_ascii_lowercase());
                let should_spawn = {
                    let mut jobs = self.bg_acl_jobs.lock().unwrap();
                    jobs.insert(job_key.clone())
                };
                if should_spawn {
                    let jobs_ref = Arc::clone(&self.bg_acl_jobs);
                    let path_bg = path.clone();
                    let user_grant_bg = user_grant.clone();
                    let sys_grant_bg = sys_grant.clone();
                    let _ = std::thread::Builder::new()
                        .name("appguard-acl-harden".to_owned())
                        .spawn(move || {
                            let mut rec = Command::new("icacls");
                            rec.args([
                                &path_bg,
                                "/inheritance:r",
                                "/grant:r",
                                &user_grant_bg,
                                "/grant:r",
                                &sys_grant_bg,
                                "/T",
                                "/C",
                                "/Q",
                            ]);
                            mipo_sidecar_rpc::hide_console_window(&mut rec);
                            let _ = rec.output();
                            if let Ok(mut jobs) = jobs_ref.lock() {
                                jobs.remove(&job_key);
                            }
                        });
                }
            }
        }

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let apply_unix_perm = |entry_path: &Path, is_dir: bool| -> bool {
                let Ok(meta) = fs::symlink_metadata(entry_path) else {
                    return false;
                };
                if meta.file_type().is_symlink() {
                    return true;
                }
                let target_mode = if is_dir {
                    if read_only_lock { 0o500 } else { 0o700 }
                } else {
                    let exec_bit = (meta.permissions().mode() & 0o100) != 0;
                    if read_only_lock {
                        if exec_bit { 0o500 } else { 0o400 }
                    } else if exec_bit {
                        0o700
                    } else {
                        0o600
                    }
                };
                fs::set_permissions(entry_path, fs::Permissions::from_mode(target_mode)).is_ok()
            };

            if p.is_dir() {
                let _ = fs::set_permissions(p, fs::Permissions::from_mode(0o700));
                let entries = walk_tree_entries(p, 5000);
                let mut sub_dirs = Vec::new();
                for child in entries {
                    if child.is_dir() {
                        if !read_only_lock {
                            let _ = apply_unix_perm(&child, true);
                        }
                        sub_dirs.push(child);
                    } else {
                        let _ = apply_unix_perm(&child, false);
                    }
                }
                if read_only_lock {
                    sub_dirs.sort_by(|a, b| b.as_os_str().len().cmp(&a.as_os_str().len()));
                    for d in sub_dirs {
                        let _ = apply_unix_perm(&d, true);
                    }
                }
                if !apply_unix_perm(p, true) {
                    return fail_result("CHMOD_FAILED", "无法修改目录权限位");
                }
            } else if !apply_unix_perm(p, false) {
                return fail_result("CHMOD_FAILED", "无法修改文件权限位");
            }
        }

        {
            let mut st = self.state.lock().unwrap();
            for r in &mut st.rules {
                if r.paths.contains(&path) {
                    r.hardened = true;
                }
            }
            st.save_config();
        }
        ctx.notify("rulesChanged", json!({}));
        json!({ "ok": true, "security": inspect_path_security(&path) })
    }

    fn restore_path_permissions(&self, ctx: &RpcContext, raw_path: &str) -> Value {
        let path = canonical_or_clean_path(raw_path);
        let p = Path::new(&path);
        if path.is_empty() || !p.exists() {
            return fail_result("PATH_NOT_FOUND", "目标路径不存在");
        }

        #[cfg(windows)]
        {
            let is_dir = p.is_dir();
            let mut cmd = Command::new("icacls");
            cmd.args([&path, "/inheritance:e", "/reset", "/C"]);
            mipo_sidecar_rpc::hide_console_window(&mut cmd);
            match cmd.output() {
                Ok(o) if o.status.success() => {}
                Ok(o) => {
                    return fail_result(
                        "ACL_FAILED",
                        format!("恢复默认 NTFS 权限失败：{}", format_icacls_error(&o)),
                    );
                }
                Err(e) => return fail_result("ACL_FAILED", format!("恢复默认 NTFS 权限失败：{e}")),
            }
            if is_dir {
                let job_key = format!("restore:{}", path.to_ascii_lowercase());
                let should_spawn = {
                    let mut jobs = self.bg_acl_jobs.lock().unwrap();
                    jobs.insert(job_key.clone())
                };
                if should_spawn {
                    let jobs_ref = Arc::clone(&self.bg_acl_jobs);
                    let path_bg = path.clone();
                    let _ = std::thread::Builder::new()
                        .name("appguard-acl-restore".to_owned())
                        .spawn(move || {
                            let mut rec = Command::new("icacls");
                            rec.args([&path_bg, "/reset", "/T", "/C", "/Q"]);
                            mipo_sidecar_rpc::hide_console_window(&mut rec);
                            let _ = rec.output();
                            if let Ok(mut jobs) = jobs_ref.lock() {
                                jobs.remove(&job_key);
                            }
                        });
                }
            }
        }

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if p.is_dir() {
                let _ = fs::set_permissions(p, fs::Permissions::from_mode(0o700));
                for child in walk_tree_entries(p, 5000) {
                    let Ok(meta) = fs::symlink_metadata(&child) else {
                        continue;
                    };
                    if meta.file_type().is_symlink() {
                        continue;
                    }
                    if meta.is_dir() {
                        let _ = fs::set_permissions(&child, fs::Permissions::from_mode(0o700));
                    } else {
                        let mode = if (meta.permissions().mode() & 0o100) != 0 {
                            0o700
                        } else {
                            0o600
                        };
                        let _ = fs::set_permissions(&child, fs::Permissions::from_mode(mode));
                    }
                }
            } else {
                let _ = fs::set_permissions(p, fs::Permissions::from_mode(0o600));
            }
        }

        ctx.notify("rulesChanged", json!({}));
        json!({ "ok": true, "security": inspect_path_security(&path) })
    }

    fn suggest_app_data_dirs(&self, app_name: &str, bundle_or_process: &str) -> Value {
        let mut names: Vec<String> = Vec::new();
        let n1 = app_name.trim();
        let n2 = bundle_or_process.trim();
        if !n1.is_empty() {
            names.push(n1.to_owned());
        }
        if !n2.is_empty() && !names.iter().any(|x| x.eq_ignore_ascii_case(n2)) {
            names.push(n2.to_owned());
        }
        let slug = normalize_proc_token(if !n1.is_empty() { n1 } else { n2 });
        if !slug.is_empty() && !names.iter().any(|x| x.eq_ignore_ascii_case(&slug)) {
            names.push(slug);
        }

        let home = home_dir();
        let mut candidates: Vec<PathBuf> = Vec::new();
        #[cfg(target_os = "macos")]
        {
            for n in &names {
                candidates.push(home.join("Library/Application Support").join(n));
                candidates.push(home.join("Library/Containers").join(n));
                candidates.push(home.join(".config").join(n.to_ascii_lowercase()));
                candidates.push(home.join(format!(".{}", n.to_ascii_lowercase())));
            }
        }
        #[cfg(windows)]
        {
            let app_data = std::env::var("APPDATA").unwrap_or_default();
            let local_app_data = std::env::var("LOCALAPPDATA").unwrap_or_default();
            for n in &names {
                if !app_data.is_empty() {
                    candidates.push(PathBuf::from(&app_data).join(n));
                }
                if !local_app_data.is_empty() {
                    candidates.push(PathBuf::from(&local_app_data).join(n));
                }
                candidates.push(home.join(format!(".{}", n.to_ascii_lowercase())));
            }
        }
        #[cfg(target_os = "linux")]
        {
            for n in &names {
                candidates.push(home.join(".config").join(n));
                candidates.push(home.join(".config").join(n.to_ascii_lowercase()));
                candidates.push(home.join(".local/share").join(n));
                candidates.push(home.join(".local/share").join(n.to_ascii_lowercase()));
                candidates.push(home.join(format!(".{}", n.to_ascii_lowercase())));
            }
        }

        let mut found = Vec::new();
        let mut seen = HashSet::new();
        for c in candidates {
            if !c.exists() {
                continue;
            }
            let canon = canonical_or_clean_path(&c.to_string_lossy());
            if canon.is_empty() || !seen.insert(canon.clone()) {
                continue;
            }
            found.push(inspect_path_security(&canon));
        }
        Value::Array(found)
    }

    fn export_audit_report(&self, file_path: &str) -> Value {
        let dest_str = expand_and_clean_path(file_path);
        if dest_str.is_empty() {
            return fail_result("INVALID_PATH", "请选择有效的导出文件路径");
        }
        let dest = Path::new(&dest_str);
        if let Some(parent) = dest.parent()
            && !parent.as_os_str().is_empty()
        {
            let _ = fs::create_dir_all(parent);
        }

        let report = {
            let st = self.state.lock().unwrap();
            let rules: Vec<Value> = st.rules.iter().map(|r| st.rule_to_json(r)).collect();
            let alerts: Vec<Value> = st.alerts.iter().map(GuardState::alert_to_json).collect();
            json!({
                "exportedAt": now_iso_utc(),
                "status": st.status_json(),
                "rules": rules,
                "alerts": alerts,
            })
        };
        let text = serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".to_owned());
        if let Err(err) = fs::write(dest, text.as_bytes()) {
            return fail_result("WRITE_FAILED", format!("无法写入审计报告：{err}"));
        }
        json!({ "ok": true, "path": dest_str })
    }
}

impl SidecarHandler for AppGuardSidecar {
    fn handle(&self, ctx: &RpcContext, method: &str, params: Value) -> Result<Value, RpcErr> {
        match method {
            "status" => Ok(self.state.lock().unwrap().status_json()),
            "platformSecurityPosture" => Ok(self.platform_security_posture()),
            "setStoragePath" => Ok(self.set_storage_path(
                ctx,
                params["filePath"]
                    .as_str()
                    .or_else(|| params["path"].as_str())
                    .unwrap_or(""),
            )),
            "listRules" => Ok(self.list_rules()),
            "addRule" => Ok(self.add_rule(ctx, params.get("rule").unwrap_or(&params))),
            "updateRule" => Ok(self.update_rule(
                ctx,
                params["ruleId"].as_str().unwrap_or(""),
                params.get("patch").unwrap_or(&params),
            )),
            "removeRule" => Ok(self.remove_rule(ctx, params["ruleId"].as_str().unwrap_or(""))),
            "setRuleEnabled" => Ok(self.update_rule(
                ctx,
                params["ruleId"].as_str().unwrap_or(""),
                &json!({ "enabled": params["enabled"].as_bool().unwrap_or(true) }),
            )),
            "trustProcessForRule" => Ok(self.trust_process(
                ctx,
                params["ruleId"].as_str().unwrap_or(""),
                params["processName"].as_str().unwrap_or(""),
            )),
            "untrustProcessForRule" => Ok(self.untrust_process(
                ctx,
                params["ruleId"].as_str().unwrap_or(""),
                params["processName"].as_str().unwrap_or(""),
            )),
            "startMonitoring" => {
                Ok(self.start_monitoring(ctx, params["intervalMs"].as_i64().unwrap_or(2000)))
            }
            "stopMonitoring" => Ok(self.stop_monitoring(ctx)),
            "scanNow" => Ok(Self::scan_now_inner(&self.state, ctx)),
            "listAlerts" => Ok(self.list_alerts(
                params["ruleId"].as_str().unwrap_or(""),
                params["statusFilter"].as_str().unwrap_or(""),
            )),
            "dismissAlert" => {
                Ok(self.dismiss_alert(ctx, params["alertId"].as_i64().unwrap_or(0)))
            }
            "clearAlerts" => Ok(self.clear_alerts(ctx)),
            "terminateProcess" => Ok(self.terminate_process(
                ctx,
                params["pid"].as_i64().unwrap_or(0),
                params["force"].as_bool().unwrap_or(false),
            )),
            "inspectPathSecurity" => Ok(inspect_path_security(
                params["path"]
                    .as_str()
                    .or_else(|| params["rawPath"].as_str())
                    .unwrap_or(""),
            )),
            "hardenPathPermissions" => Ok(self.harden_path_permissions(
                ctx,
                params["path"]
                    .as_str()
                    .or_else(|| params["rawPath"].as_str())
                    .unwrap_or(""),
                params["readOnlyLock"].as_bool().unwrap_or(false),
            )),
            "restorePathPermissions" => Ok(self.restore_path_permissions(
                ctx,
                params["path"]
                    .as_str()
                    .or_else(|| params["rawPath"].as_str())
                    .unwrap_or(""),
            )),
            "suggestAppDataDirs" => Ok(self.suggest_app_data_dirs(
                params["appName"].as_str().unwrap_or(""),
                params["bundleOrProcess"].as_str().unwrap_or(""),
            )),
            "exportAuditReport" => Ok(self.export_audit_report(
                params["filePath"]
                    .as_str()
                    .or_else(|| params["path"].as_str())
                    .unwrap_or(""),
            )),
            "isProtectedSystemProcess" => {
                let pid = params["pid"].as_i64().unwrap_or(0);
                let name = params["processName"].as_str().unwrap_or("");
                Ok(json!({ "protected": is_protected_system_process(pid, name) }))
            }
            "scanLocalSystemApps" => Ok(Value::Array(sys_apps::scan_local_system_apps())),
            "app.invoke" => {
                let action = params["action"].as_str().unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
                match action {
                    "appguard.status" => Ok(self.state.lock().unwrap().status_json()),
                    "appguard.list_rules" => Ok(json!({
                        "ok": true,
                        "rules": self.list_rules()
                    })),
                    "appguard.scan_now" => Ok(Self::scan_now_inner(&self.state, ctx)),
                    "appguard.list_alerts" => Ok(json!({
                        "ok": true,
                        "alerts": self.list_alerts(
                            args["ruleId"].as_str().unwrap_or(""),
                            args["statusFilter"].as_str().unwrap_or(""),
                        )
                    })),
                    _ => Err(RpcErr::new(
                        "ACTION_NOT_SUPPORTED",
                        format!("Unsupported appguard action: {action}"),
                    )),
                }
            }
            _ => Err(RpcErr::new(
                "UNKNOWN_METHOD",
                format!("Unknown method: {method}"),
            )),
        }
    }

    fn on_shutdown(&self) {
        let mut st = self.state.lock().unwrap();
        st.monitoring = false;
        if let Some(prev) = st.monitor_stop.take() {
            prev.store(true, Ordering::SeqCst);
        }
    }
}

fn main() {
    serve_stdio(AppGuardSidecar::new());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appguard_rule_crud_protected_process_acl_and_audit() {
        let tmp = tempfile::tempdir().unwrap();
        let guarded_dir = tmp.path().join("secret-vault");
        fs::create_dir_all(&guarded_dir).unwrap();
        let guarded_file = guarded_dir.join("token.dat");
        fs::write(&guarded_file, b"super-secret-data-payload").unwrap();

        let sidecar = AppGuardSidecar::new();
        let ctx = RpcContext::new(Box::new(Vec::<u8>::new()));
        let state_path = tmp.path().join("appguard-state.json");
        sidecar.set_storage_path(&ctx, state_path.to_str().unwrap());

        let added = sidecar.add_rule(
            &ctx,
            &json!({
                "name": "Test Vault",
                "paths": [guarded_dir.to_str().unwrap()],
                "trustedProcesses": []
            }),
        );
        assert_eq!(added["ok"], true);
        let rule_id = added["rule"]["id"].as_str().unwrap().to_owned();
        assert!(!rule_id.is_empty());
        assert_eq!(sidecar.list_rules().as_array().unwrap().len(), 1);

        assert!(is_protected_system_process(1, "launchd"));
        assert_eq!(sidecar.terminate_process(&ctx, 1, false)["ok"], false);

        #[cfg(unix)]
        {
            let mut reader = Command::new("/bin/sh")
                .args([
                    "-c",
                    "exec 3< \"$1\"; sleep 12",
                    "sh",
                    guarded_file.to_str().unwrap(),
                ])
                .spawn()
                .unwrap();
            let reader_pid = reader.id() as i64;
            std::thread::sleep(Duration::from_millis(250));

            let scan = AppGuardSidecar::scan_now_inner(&sidecar.state, &ctx);
            assert_eq!(scan["ok"], true);
            let alerts = sidecar.list_alerts(&rule_id, "");
            assert!(
                alerts
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|a| a["pid"].as_i64() == Some(reader_pid)),
                "Expected reader pid {reader_pid} in alerts: {alerts}"
            );

            let term = sidecar.terminate_process(&ctx, reader_pid, true);
            assert_eq!(term["ok"], true);
            let _ = reader.wait();

            let hardened =
                sidecar.harden_path_permissions(&ctx, guarded_dir.to_str().unwrap(), true);
            assert_eq!(hardened["ok"], true);
            let posture = inspect_path_security(guarded_dir.to_str().unwrap());
            assert_eq!(posture["risk"], "safe");
            assert_eq!(posture["readOnlyLocked"], true);

            let restored = sidecar.restore_path_permissions(&ctx, guarded_dir.to_str().unwrap());
            assert_eq!(restored["ok"], true);
            let after = inspect_path_security(guarded_dir.to_str().unwrap());
            assert_eq!(after["readOnlyLocked"], false);
        }

        let report = tmp.path().join("audit-report.json");
        let exp = sidecar.export_audit_report(report.to_str().unwrap());
        assert_eq!(exp["ok"], true);
        let parsed: Value = serde_json::from_str(&fs::read_to_string(&report).unwrap()).unwrap();
        assert_eq!(parsed["rules"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn parses_windows_whoami_sid_and_classifies_icacls() {
        let whoami_csv = "\"DESKTOP-8BKOURG\\Administrator\",\"S-1-5-21-1234567890-987654321-111111-500\"\r\n";
        assert_eq!(
            parse_whoami_user_sid(whoami_csv).as_deref(),
            Some("*S-1-5-21-1234567890-987654321-111111-500")
        );

        let exposed_out = "D:\\WeChat Files BUILTIN\\Users:(I)(OI)(CI)(RX)\r\n                 NT AUTHORITY\\SYSTEM:(I)(OI)(CI)(F)\r\n";
        let (risk, ro, _, _) = classify_windows_icacls_output(exposed_out);
        assert_eq!(risk, "exposed");
        assert!(!ro);

        let hardened_rw = "D:\\WeChat Files DESKTOP-8BKOURG\\Administrator:(OI)(CI)(F)\r\n                 NT AUTHORITY\\SYSTEM:(OI)(CI)(F)\r\n";
        let (risk, ro, _, _) = classify_windows_icacls_output(hardened_rw);
        assert_eq!(risk, "safe");
        assert!(!ro);

        let hardened_ro = "D:\\WeChat Files DESKTOP-8BKOURG\\Administrator:(OI)(CI)(RX)\r\n                 NT AUTHORITY\\SYSTEM:(OI)(CI)(F)\r\n";
        let (risk, ro, _, _) = classify_windows_icacls_output(hardened_ro);
        assert_eq!(risk, "safe");
        assert!(ro);
    }
}
