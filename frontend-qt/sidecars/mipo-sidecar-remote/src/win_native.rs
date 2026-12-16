//! Pure-Rust Windows Win32 window enumeration, focus, input injection, and app lookup
//! for `mipo-sidecar-remote` (zero C compiler needed when cross-compiling).

#![cfg(windows)]

use serde_json::{Value, json};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

type Hwnd = isize;
type Handle = *mut std::ffi::c_void;

const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
const INVALID_HANDLE_VALUE: Handle = -1isize as Handle;
const SW_RESTORE: i32 = 9;
const CF_UNICODETEXT: u32 = 13;
const GMEM_MOVEABLE: u32 = 0x0002;
const INPUT_MOUSE: u32 = 0;
const INPUT_KEYBOARD: u32 = 1;
const KEYEVENTF_KEYUP: u32 = 0x0002;
const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
const MOUSEEVENTF_LEFTUP: u32 = 0x0004;
const MOUSEEVENTF_RIGHTDOWN: u32 = 0x0008;
const MOUSEEVENTF_RIGHTUP: u32 = 0x0010;
const MOUSEEVENTF_WHEEL: u32 = 0x0800;

#[repr(C)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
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

#[repr(C)]
#[derive(Clone, Copy)]
struct MouseInput {
    dx: i32,
    dy: i32,
    mouse_data: u32,
    dw_flags: u32,
    time: u32,
    dw_extra_info: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct KeybdInput {
    w_vk: u16,
    w_scan: u16,
    dw_flags: u32,
    time: u32,
    dw_extra_info: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
union InputUnion {
    mi: MouseInput,
    ki: KeybdInput,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Input {
    r#type: u32,
    u: InputUnion,
}

unsafe extern "system" {
    fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> Handle;
    fn Process32FirstW(snapshot: Handle, entry: *mut ProcessEntry32W) -> i32;
    fn Process32NextW(snapshot: Handle, entry: *mut ProcessEntry32W) -> i32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
    fn QueryFullProcessImageNameW(
        process: Handle,
        flags: u32,
        exe_name: *mut u16,
        size: *mut u32,
    ) -> i32;
    fn CloseHandle(h: Handle) -> i32;

    fn EnumWindows(cb: extern "system" fn(Hwnd, isize) -> i32, lparam: isize) -> i32;
    fn IsWindowVisible(hwnd: Hwnd) -> i32;
    fn GetWindowTextW(hwnd: Hwnd, buf: *mut u16, max_count: i32) -> i32;
    fn GetWindowThreadProcessId(hwnd: Hwnd, pid: *mut u32) -> u32;
    fn GetWindowRect(hwnd: Hwnd, rect: *mut Rect) -> i32;
    fn GetForegroundWindow() -> Hwnd;
    fn ShowWindow(hwnd: Hwnd, cmd: i32) -> i32;
    fn SetForegroundWindow(hwnd: Hwnd) -> i32;
    fn SetCursorPos(x: i32, y: i32) -> i32;
    fn SendInput(c_inputs: u32, p_inputs: *const Input, cb_size: i32) -> u32;
    fn OpenClipboard(hwnd: Hwnd) -> i32;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(format: u32, mem: Handle) -> Handle;
    fn CloseClipboard() -> i32;
    fn GlobalAlloc(flags: u32, bytes: usize) -> Handle;
    fn GlobalLock(mem: Handle) -> *mut u8;
    fn GlobalUnlock(mem: Handle) -> i32;
}

fn from_wide_z(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

fn proc_exe_name(pid: u32) -> String {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return String::new();
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let out = if QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len) != 0 && len > 0 {
            let full = String::from_utf16_lossy(&buf[..len as usize]);
            Path::new(&full)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_owned()
        } else {
            String::new()
        };
        CloseHandle(h);
        out
    }
}

pub fn is_process_running_by_names(names: &[&str]) -> bool {
    let targets: Vec<String> = names
        .iter()
        .map(|s| s.trim().trim_end_matches(".exe").to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    if targets.is_empty() {
        return false;
    }
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE || snap.is_null() {
            return false;
        }
        let mut pe: ProcessEntry32W = std::mem::zeroed();
        pe.dw_size = std::mem::size_of::<ProcessEntry32W>() as u32;
        let mut found = false;
        if Process32FirstW(snap, &mut pe) != 0 {
            loop {
                let exe = from_wide_z(&pe.sz_exe_file)
                    .trim_end_matches(".exe")
                    .to_ascii_lowercase();
                if targets.iter().any(|t| t == &exe) {
                    found = true;
                    break;
                }
                if Process32NextW(snap, &mut pe) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
        found
    }
}

pub fn find_installed_app_exe(bundle_names: &[&str]) -> String {
    let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".to_owned());
    for raw in bundle_names {
        let base = raw.trim().trim_end_matches(".app").trim_end_matches(".exe");
        if base.is_empty() {
            continue;
        }
        let candidates = [
            format!(r"{local}\Programs\{base}\{base}.exe"),
            format!(r"{local}\{base}\{base}.exe"),
            format!(r"{pf}\{base}\{base}.exe"),
        ];
        for c in candidates {
            if Path::new(&c).is_file() {
                return c;
            }
        }
    }
    String::new()
}

struct EnumCtx {
    targets: Vec<String>,
    fg: Hwnd,
    out: Vec<Value>,
}

extern "system" fn enum_win_cb(hwnd: Hwnd, lparam: isize) -> i32 {
    unsafe {
        if IsWindowVisible(hwnd) == 0 {
            return 1;
        }
        let ctx = &mut *(lparam as *mut EnumCtx);
        let mut buf = [0u16; 512];
        let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if len <= 0 {
            return 1;
        }
        let title = String::from_utf16_lossy(&buf[..len as usize]);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        let exe = proc_exe_name(pid);
        let exe_low = exe.to_ascii_lowercase();
        let title_low = title.to_ascii_lowercase();
        if !ctx
            .targets
            .iter()
            .any(|t| exe_low == *t || title_low.contains(t))
        {
            return 1;
        }
        let mut r = Rect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetWindowRect(hwnd, &mut r) == 0 || (r.right - r.left) < 80 || (r.bottom - r.top) < 80 {
            return 1;
        }
        ctx.out.push(json!({
            "id": format!("{hwnd}"),
            "title": title,
            "appName": if exe.is_empty() { title.clone() } else { exe },
            "pid": pid,
            "focused": hwnd == ctx.fg,
            "bounds": {
                "x": r.left,
                "y": r.top,
                "width": r.right - r.left,
                "height": r.bottom - r.top
            }
        }));
        1
    }
}

pub fn list_windows(names: &[String]) -> Vec<Value> {
    let targets: Vec<String> = names
        .iter()
        .map(|s| {
            s.trim()
                .trim_end_matches(".exe")
                .trim_end_matches(".app")
                .to_ascii_lowercase()
        })
        .filter(|s| !s.is_empty())
        .collect();
    if targets.is_empty() {
        return Vec::new();
    }
    unsafe {
        let mut ctx = EnumCtx {
            targets,
            fg: GetForegroundWindow(),
            out: Vec::new(),
        };
        EnumWindows(enum_win_cb, &mut ctx as *mut EnumCtx as isize);
        ctx.out
    }
}

fn pick_win(wins: &[Value], win_id: &str, win_title: &str) -> Option<Value> {
    if wins.is_empty() {
        return None;
    }
    if !win_id.is_empty()
        && let Some(w) = wins.iter().find(|w| w["id"].as_str() == Some(win_id))
    {
        return Some(w.clone());
    }
    if !win_title.is_empty() {
        let low = win_title.to_ascii_lowercase();
        if let Some(w) = wins.iter().find(|w| {
            w["title"]
                .as_str()
                .map(|t| t.to_ascii_lowercase().contains(&low))
                .unwrap_or(false)
        }) {
            return Some(w.clone());
        }
    }
    Some(wins[0].clone())
}

fn focus_hwnd(hwnd: Hwnd) {
    unsafe {
        ShowWindow(hwnd, SW_RESTORE);
        SetForegroundWindow(hwnd);
    }
    std::thread::sleep(std::time::Duration::from_millis(60));
}

fn send_vk(vk: u16, ctrl: bool) {
    let mut seq = Vec::new();
    if ctrl {
        seq.push(Input {
            r#type: INPUT_KEYBOARD,
            u: InputUnion {
                ki: KeybdInput { w_vk: 0x11, w_scan: 0, dw_flags: 0, time: 0, dw_extra_info: 0 },
            },
        });
    }
    seq.push(Input {
        r#type: INPUT_KEYBOARD,
        u: InputUnion {
            ki: KeybdInput { w_vk: vk, w_scan: 0, dw_flags: 0, time: 0, dw_extra_info: 0 },
        },
    });
    seq.push(Input {
        r#type: INPUT_KEYBOARD,
        u: InputUnion {
            ki: KeybdInput { w_vk: vk, w_scan: 0, dw_flags: KEYEVENTF_KEYUP, time: 0, dw_extra_info: 0 },
        },
    });
    if ctrl {
        seq.push(Input {
            r#type: INPUT_KEYBOARD,
            u: InputUnion {
                ki: KeybdInput { w_vk: 0x11, w_scan: 0, dw_flags: KEYEVENTF_KEYUP, time: 0, dw_extra_info: 0 },
            },
        });
    }
    unsafe {
        SendInput(seq.len() as u32, seq.as_ptr(), std::mem::size_of::<Input>() as i32);
    }
}

fn paste_text_win(text: &str) {
    let wide: Vec<u16> = OsStr::new(text).encode_wide().chain(Some(0)).collect();
    let bytes = wide.len() * 2;
    unsafe {
        if OpenClipboard(0) != 0 {
            EmptyClipboard();
            let h = GlobalAlloc(GMEM_MOVEABLE, bytes);
            if !h.is_null() {
                let dst = GlobalLock(h);
                if !dst.is_null() {
                    std::ptr::copy_nonoverlapping(wide.as_ptr() as *const u8, dst, bytes);
                    GlobalUnlock(h);
                    SetClipboardData(CF_UNICODETEXT, h);
                }
            }
            CloseClipboard();
        }
    }
    std::thread::sleep(std::time::Duration::from_millis(35));
    send_vk(0x56, true); // Ctrl+V
}

pub fn focus_window(names: &[String], win_id: &str, win_title: &str) -> Value {
    let wins = list_windows(names);
    let Some(w) = pick_win(&wins, win_id, win_title) else {
        return json!({ "ok": false, "code": "TARGET_WINDOW_NOT_FOUND", "detail": "未找到目标应用窗口" });
    };
    if let Some(h) = w["id"].as_str().and_then(|s| s.parse::<Hwnd>().ok()) {
        focus_hwnd(h);
    }
    json!({
        "ok": true,
        "matchedApp": w["appName"],
        "windowId": w["id"],
        "windowTitle": w["title"]
    })
}

pub fn click_window(
    names: &[String],
    win_id: &str,
    win_title: &str,
    nx: f64,
    ny: f64,
    button: &str,
    focus_first: bool,
) -> Value {
    let wins = list_windows(names);
    let Some(w) = pick_win(&wins, win_id, win_title) else {
        return json!({ "ok": false, "code": "TARGET_WINDOW_NOT_FOUND", "detail": "未找到目标应用窗口" });
    };
    if focus_first
        && let Some(h) = w["id"].as_str().and_then(|s| s.parse::<Hwnd>().ok())
    {
        focus_hwnd(h);
    }
    let bx = w["bounds"]["x"].as_f64().unwrap_or(0.0);
    let by = w["bounds"]["y"].as_f64().unwrap_or(0.0);
    let bw = w["bounds"]["width"].as_f64().unwrap_or(0.0);
    let bh = w["bounds"]["height"].as_f64().unwrap_or(0.0);
    let px = (bx + bw * nx) as i32;
    let py = (by + bh * ny) as i32;
    let is_right = button.eq_ignore_ascii_case("right");
    let clicks = if button.eq_ignore_ascii_case("double") { 2 } else { 1 };
    unsafe {
        SetCursorPos(px, py);
        for _ in 0..clicks {
            let pair = [
                Input {
                    r#type: INPUT_MOUSE,
                    u: InputUnion {
                        mi: MouseInput {
                            dx: 0, dy: 0, mouse_data: 0,
                            dw_flags: if is_right { MOUSEEVENTF_RIGHTDOWN } else { MOUSEEVENTF_LEFTDOWN },
                            time: 0, dw_extra_info: 0,
                        },
                    },
                },
                Input {
                    r#type: INPUT_MOUSE,
                    u: InputUnion {
                        mi: MouseInput {
                            dx: 0, dy: 0, mouse_data: 0,
                            dw_flags: if is_right { MOUSEEVENTF_RIGHTUP } else { MOUSEEVENTF_LEFTUP },
                            time: 0, dw_extra_info: 0,
                        },
                    },
                },
            ];
            SendInput(2, pair.as_ptr(), std::mem::size_of::<Input>() as i32);
        }
    }
    json!({
        "ok": true,
        "matchedApp": w["appName"],
        "windowId": w["id"],
        "windowTitle": w["title"]
    })
}

pub fn scroll_window(
    names: &[String],
    win_id: &str,
    win_title: &str,
    nx: f64,
    ny: f64,
    dy: i32,
) -> Value {
    let wins = list_windows(names);
    let Some(w) = pick_win(&wins, win_id, win_title) else {
        return json!({ "ok": false, "code": "TARGET_WINDOW_NOT_FOUND", "detail": "未找到目标应用窗口" });
    };
    let bx = w["bounds"]["x"].as_f64().unwrap_or(0.0);
    let by = w["bounds"]["y"].as_f64().unwrap_or(0.0);
    let bw = w["bounds"]["width"].as_f64().unwrap_or(0.0);
    let bh = w["bounds"]["height"].as_f64().unwrap_or(0.0);
    unsafe {
        SetCursorPos((bx + bw * nx) as i32, (by + bh * ny) as i32);
        let inp = Input {
            r#type: INPUT_MOUSE,
            u: InputUnion {
                mi: MouseInput {
                    dx: 0, dy: 0, mouse_data: dy as u32,
                    dw_flags: MOUSEEVENTF_WHEEL, time: 0, dw_extra_info: 0,
                },
            },
        };
        SendInput(1, &inp, std::mem::size_of::<Input>() as i32);
    }
    json!({ "ok": true, "matchedApp": w["appName"], "windowId": w["id"], "windowTitle": w["title"] })
}

pub fn send_window(
    names: &[String],
    win_id: &str,
    win_title: &str,
    mode: &str,
    text: &str,
    auto_submit: bool,
    click_anchor: bool,
    ax: f64,
    ay: f64,
) -> Value {
    let wins = list_windows(names);
    let Some(w) = pick_win(&wins, win_id, win_title) else {
        return json!({ "ok": false, "code": "TARGET_WINDOW_NOT_FOUND", "detail": "未找到目标应用窗口" });
    };
    if let Some(h) = w["id"].as_str().and_then(|s| s.parse::<Hwnd>().ok()) {
        focus_hwnd(h);
    }
    if click_anchor && (0.0..=1.0).contains(&ax) && (0.0..=1.0).contains(&ay) {
        let _ = click_window(names, win_id, win_title, ax, ay, "left", false);
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    if mode.eq_ignore_ascii_case("key") {
        match text.to_ascii_lowercase().as_str() {
            "enter" | "return" => send_vk(0x0D, false),
            "escape" | "esc" => send_vk(0x1B, false),
            "tab" => send_vk(0x09, false),
            "new_chat" => send_vk(0x4E, true),
            _ => {}
        }
    } else if !text.is_empty() {
        paste_text_win(text);
        if auto_submit {
            std::thread::sleep(std::time::Duration::from_millis(40));
            send_vk(0x0D, false);
        }
    }
    json!({ "ok": true, "matchedApp": w["appName"], "windowId": w["id"], "windowTitle": w["title"] })
}

pub fn gui_inject(names: &[String], text: &str, key_mode: &str, auto_submit: bool) -> Value {
    let wins = list_windows(names);
    if wins.is_empty() {
        return json!({
            "ok": false,
            "code": "TARGET_APP_NOT_FOUND",
            "detail": names.first().cloned().unwrap_or_default()
        });
    }
    let m = if matches!(
        key_mode.to_ascii_lowercase().as_str(),
        "focus" | "enter" | "escape" | "new_chat"
    ) {
        "key"
    } else {
        "text"
    };
    let payload = if m == "key" { key_mode } else { text };
    send_window(names, "", "", m, payload, auto_submit, false, -1.0, -1.0)
}
