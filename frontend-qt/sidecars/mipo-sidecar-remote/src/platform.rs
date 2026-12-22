//! Cross-platform window automation & capture facade for `mipo-sidecar-remote`.

use serde_json::{Value, json};
#[cfg(target_os = "macos")]
use std::ffi::{CStr, CString, c_char, c_int};

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn mipo_remote_free_str(p: *mut c_char);
    fn mipo_mac_os_info() -> *mut c_char;
    fn mipo_mac_open_privacy_settings(pane: *const c_char, prompt_ax: c_int) -> c_int;
    fn mipo_mac_list_windows(names: *const c_char, bundles: *const c_char) -> *mut c_char;
    fn mipo_mac_front_window_title(names: *const c_char, bundles: *const c_char) -> *mut c_char;
    fn mipo_mac_focus_window(
        names: *const c_char,
        bundles: *const c_char,
        win_id: *const c_char,
        win_title: *const c_char,
    ) -> *mut c_char;
    fn mipo_mac_capture_window(
        names: *const c_char,
        bundles: *const c_char,
        win_id: *const c_char,
        win_title: *const c_char,
        max_width: c_int,
        quality: c_int,
        desktop_fallback: c_int,
    ) -> *mut c_char;
    fn mipo_mac_click_window(
        names: *const c_char,
        bundles: *const c_char,
        win_id: *const c_char,
        win_title: *const c_char,
        nx: f64,
        ny: f64,
        button: *const c_char,
        focus_first: c_int,
    ) -> *mut c_char;
    fn mipo_mac_scroll_window(
        names: *const c_char,
        bundles: *const c_char,
        win_id: *const c_char,
        win_title: *const c_char,
        nx: f64,
        ny: f64,
        dx: c_int,
        dy: c_int,
    ) -> *mut c_char;
    fn mipo_mac_send_window(
        names: *const c_char,
        bundles: *const c_char,
        win_id: *const c_char,
        win_title: *const c_char,
        mode: *const c_char,
        text: *const c_char,
        auto_submit: c_int,
        click_anchor: c_int,
        ax: f64,
        ay: f64,
    ) -> *mut c_char;
    fn mipo_mac_gui_inject(
        names: *const c_char,
        bundles: *const c_char,
        text: *const c_char,
        key_mode: *const c_char,
        auto_submit: c_int,
    ) -> *mut c_char;
    fn mipo_mac_inspect_dialogs(names: *const c_char, bundles: *const c_char) -> *mut c_char;
    fn mipo_mac_click_dialog(
        names: *const c_char,
        bundles: *const c_char,
        button: *const c_char,
        dialog_title: *const c_char,
    ) -> *mut c_char;
}

#[cfg(target_os = "macos")]
fn take_c_string(ptr: *mut c_char) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let s = unsafe { CStr::from_ptr(ptr) }
        .to_string_lossy()
        .into_owned();
    unsafe { mipo_remote_free_str(ptr) };
    s
}

#[cfg(target_os = "macos")]
fn take_json(ptr: *mut c_char) -> Value {
    let s = take_c_string(ptr);
    serde_json::from_str(&s).unwrap_or_else(|_| json!({}))
}

#[cfg(target_os = "macos")]
fn to_cstr(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_else(|_| CString::new("").unwrap())
}

pub struct MacOsInfo {
    pub major: i64,
    pub version: String,
    pub ax_granted: bool,
}

pub fn mac_os_info() -> MacOsInfo {
    #[cfg(target_os = "macos")]
    {
        let v = take_json(unsafe { mipo_mac_os_info() });
        MacOsInfo {
            major: v["major"].as_i64().unwrap_or(0),
            version: v["version"].as_str().unwrap_or("").to_owned(),
            ax_granted: v["axGranted"].as_bool().unwrap_or(false),
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        MacOsInfo {
            major: 0,
            version: String::new(),
            ax_granted: false,
        }
    }
}

pub fn open_mac_privacy_settings(pane: &str, prompt: bool) -> bool {
    #[cfg(target_os = "macos")]
    {
        let p = to_cstr(pane);
        unsafe { mipo_mac_open_privacy_settings(p.as_ptr(), if prompt { 1 } else { 0 }) != 0 }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (pane, prompt);
        false
    }
}

pub fn list_windows(names: &[String], bundles: &[String]) -> Vec<Value> {
    #[cfg(target_os = "macos")]
    {
        let nj = to_cstr(&serde_json::to_string(names).unwrap_or_else(|_| "[]".to_owned()));
        let bj = to_cstr(&serde_json::to_string(bundles).unwrap_or_else(|_| "[]".to_owned()));
        let v = take_json(unsafe { mipo_mac_list_windows(nj.as_ptr(), bj.as_ptr()) });
        v.as_array().cloned().unwrap_or_default()
    }
    #[cfg(windows)]
    {
        let _ = bundles;
        crate::win_native::list_windows(names)
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = (names, bundles);
        Vec::new()
    }
}

pub fn front_window_title(names: &[String], bundles: &[String]) -> String {
    #[cfg(target_os = "macos")]
    {
        let nj = to_cstr(&serde_json::to_string(names).unwrap_or_else(|_| "[]".to_owned()));
        let bj = to_cstr(&serde_json::to_string(bundles).unwrap_or_else(|_| "[]".to_owned()));
        take_c_string(unsafe { mipo_mac_front_window_title(nj.as_ptr(), bj.as_ptr()) })
    }
    #[cfg(windows)]
    {
        let _ = bundles;
        crate::win_native::list_windows(names)
            .first()
            .and_then(|w| w["title"].as_str())
            .unwrap_or("")
            .to_owned()
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = (names, bundles);
        String::new()
    }
}

pub fn focus_window(names: &[String], bundles: &[String], win_id: &str, win_title: &str) -> Value {
    #[cfg(target_os = "macos")]
    {
        let nj = to_cstr(&serde_json::to_string(names).unwrap_or_else(|_| "[]".to_owned()));
        let bj = to_cstr(&serde_json::to_string(bundles).unwrap_or_else(|_| "[]".to_owned()));
        let wid = to_cstr(win_id);
        let wt = to_cstr(win_title);
        take_json(unsafe { mipo_mac_focus_window(nj.as_ptr(), bj.as_ptr(), wid.as_ptr(), wt.as_ptr()) })
    }
    #[cfg(windows)]
    {
        let _ = bundles;
        crate::win_native::focus_window(names, win_id, win_title)
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = (names, bundles, win_id, win_title);
        json!({ "ok": false, "code": "UNSUPPORTED_PLATFORM", "detail": "当前平台暂不支持原生窗口聚焦" })
    }
}

pub fn capture_window(
    names: &[String],
    bundles: &[String],
    win_id: &str,
    win_title: &str,
    max_width: i32,
    quality: i32,
    desktop_only: bool,
) -> Value {
    #[cfg(target_os = "macos")]
    {
        let nj = to_cstr(&serde_json::to_string(names).unwrap_or_else(|_| "[]".to_owned()));
        let bj = to_cstr(&serde_json::to_string(bundles).unwrap_or_else(|_| "[]".to_owned()));
        let wid = to_cstr(win_id);
        let wt = to_cstr(win_title);
        take_json(unsafe {
            mipo_mac_capture_window(
                nj.as_ptr(),
                bj.as_ptr(),
                wid.as_ptr(),
                wt.as_ptr(),
                max_width,
                quality,
                if desktop_only { 1 } else { 0 },
            )
        })
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (names, bundles, win_id, win_title, max_width, quality, desktop_only);
        json!({
            "ok": false,
            "code": "CAPTURE_UNAVAILABLE",
            "detail": "当前环境无法抓取桌面画面（请检查系统屏幕录制权限）"
        })
    }
}

pub fn click_window(
    names: &[String],
    bundles: &[String],
    win_id: &str,
    win_title: &str,
    nx: f64,
    ny: f64,
    button: &str,
    focus_first: bool,
) -> Value {
    #[cfg(target_os = "macos")]
    {
        let nj = to_cstr(&serde_json::to_string(names).unwrap_or_else(|_| "[]".to_owned()));
        let bj = to_cstr(&serde_json::to_string(bundles).unwrap_or_else(|_| "[]".to_owned()));
        let wid = to_cstr(win_id);
        let wt = to_cstr(win_title);
        let btn = to_cstr(button);
        take_json(unsafe {
            mipo_mac_click_window(
                nj.as_ptr(),
                bj.as_ptr(),
                wid.as_ptr(),
                wt.as_ptr(),
                nx,
                ny,
                btn.as_ptr(),
                if focus_first { 1 } else { 0 },
            )
        })
    }
    #[cfg(windows)]
    {
        let _ = bundles;
        crate::win_native::click_window(names, win_id, win_title, nx, ny, button, focus_first)
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = (names, bundles, win_id, win_title, nx, ny, button, focus_first);
        json!({ "ok": false, "code": "UNSUPPORTED_PLATFORM", "detail": "当前平台暂不支持窗口点击" })
    }
}

pub fn scroll_window(
    names: &[String],
    bundles: &[String],
    win_id: &str,
    win_title: &str,
    nx: f64,
    ny: f64,
    dx: i32,
    dy: i32,
) -> Value {
    #[cfg(target_os = "macos")]
    {
        let nj = to_cstr(&serde_json::to_string(names).unwrap_or_else(|_| "[]".to_owned()));
        let bj = to_cstr(&serde_json::to_string(bundles).unwrap_or_else(|_| "[]".to_owned()));
        let wid = to_cstr(win_id);
        let wt = to_cstr(win_title);
        take_json(unsafe {
            mipo_mac_scroll_window(nj.as_ptr(), bj.as_ptr(), wid.as_ptr(), wt.as_ptr(), nx, ny, dx, dy)
        })
    }
    #[cfg(windows)]
    {
        let _ = (bundles, dx);
        crate::win_native::scroll_window(names, win_id, win_title, nx, ny, dy)
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = (names, bundles, win_id, win_title, nx, ny, dx, dy);
        json!({ "ok": false, "code": "UNSUPPORTED_PLATFORM", "detail": "当前平台暂不支持窗口滚动" })
    }
}

#[allow(clippy::too_many_arguments)]
pub fn send_window(
    names: &[String],
    bundles: &[String],
    win_id: &str,
    win_title: &str,
    mode: &str,
    text: &str,
    auto_submit: bool,
    click_anchor: bool,
    ax: f64,
    ay: f64,
) -> Value {
    #[cfg(target_os = "macos")]
    {
        let nj = to_cstr(&serde_json::to_string(names).unwrap_or_else(|_| "[]".to_owned()));
        let bj = to_cstr(&serde_json::to_string(bundles).unwrap_or_else(|_| "[]".to_owned()));
        let wid = to_cstr(win_id);
        let wt = to_cstr(win_title);
        let md = to_cstr(mode);
        let tx = to_cstr(text);
        take_json(unsafe {
            mipo_mac_send_window(
                nj.as_ptr(),
                bj.as_ptr(),
                wid.as_ptr(),
                wt.as_ptr(),
                md.as_ptr(),
                tx.as_ptr(),
                if auto_submit { 1 } else { 0 },
                if click_anchor { 1 } else { 0 },
                ax,
                ay,
            )
        })
    }
    #[cfg(windows)]
    {
        let _ = bundles;
        crate::win_native::send_window(
            names,
            win_id,
            win_title,
            mode,
            text,
            auto_submit,
            click_anchor,
            ax,
            ay,
        )
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = (
            names,
            bundles,
            win_id,
            win_title,
            mode,
            text,
            auto_submit,
            click_anchor,
            ax,
            ay,
        );
        json!({ "ok": false, "code": "UNSUPPORTED_PLATFORM", "detail": "当前平台暂不支持窗口输入" })
    }
}

pub fn gui_inject(
    names: &[String],
    bundles: &[String],
    text: &str,
    key_mode: &str,
    auto_submit: bool,
) -> Value {
    #[cfg(target_os = "macos")]
    {
        let nj = to_cstr(&serde_json::to_string(names).unwrap_or_else(|_| "[]".to_owned()));
        let bj = to_cstr(&serde_json::to_string(bundles).unwrap_or_else(|_| "[]".to_owned()));
        let tx = to_cstr(text);
        let km = to_cstr(key_mode);
        take_json(unsafe {
            mipo_mac_gui_inject(
                nj.as_ptr(),
                bj.as_ptr(),
                tx.as_ptr(),
                km.as_ptr(),
                if auto_submit { 1 } else { 0 },
            )
        })
    }
    #[cfg(windows)]
    {
        let _ = bundles;
        crate::win_native::gui_inject(names, text, key_mode, auto_submit)
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = (names, bundles, text, key_mode, auto_submit);
        json!({ "ok": false, "code": "UNSUPPORTED_PLATFORM", "detail": "当前目标电脑操作系统暂不支持原生 GUI 窗口注入，请切换为 CLI 通道" })
    }
}

pub fn inspect_dialogs(names: &[String], bundles: &[String]) -> Vec<Value> {
    #[cfg(target_os = "macos")]
    {
        let nj = to_cstr(&serde_json::to_string(names).unwrap_or_else(|_| "[]".to_owned()));
        let bj = to_cstr(&serde_json::to_string(bundles).unwrap_or_else(|_| "[]".to_owned()));
        let v = take_json(unsafe { mipo_mac_inspect_dialogs(nj.as_ptr(), bj.as_ptr()) });
        v.as_array().cloned().unwrap_or_default()
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (names, bundles);
        Vec::new()
    }
}

pub fn click_dialog(
    names: &[String],
    bundles: &[String],
    button_label: &str,
    dialog_title: &str,
) -> Value {
    #[cfg(target_os = "macos")]
    {
        let nj = to_cstr(&serde_json::to_string(names).unwrap_or_else(|_| "[]".to_owned()));
        let bj = to_cstr(&serde_json::to_string(bundles).unwrap_or_else(|_| "[]".to_owned()));
        let bl = to_cstr(button_label);
        let dt = to_cstr(dialog_title);
        take_json(unsafe {
            mipo_mac_click_dialog(nj.as_ptr(), bj.as_ptr(), bl.as_ptr(), dt.as_ptr())
        })
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (names, bundles, button_label, dialog_title);
        json!({ "ok": false, "code": "UNSUPPORTED_PLATFORM", "detail": "当前目标电脑暂不支持远程弹窗点击" })
    }
}
