//! Cross-platform native window/screen capture and input simulation for `mipo-ai-host`.
//! - macOS: ScreenCaptureKit (`SCScreenshotManager`, macOS 14+) + CoreGraphics/AXUIElement FFI (`native/remote_mac.m`)
//! - Windows: Pure-Rust Win32 FFI (`PrintWindow(PW_RENDERFULLCONTENT)` + `BitBlt` + `SendInput(KEYEVENTF_UNICODE)`)
//! - Linux: Pure-Rust `x11rb` (`_NET_CLIENT_LIST` + `GetImage` + `XTest`, zero external C libs)

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, RgbaImage};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

#[cfg(target_os = "macos")]
use std::ffi::{CStr, CString, c_char, c_int};

pub struct OsInfo {
    pub major: i64,
    pub version: String,
    pub ax_granted: bool,
    pub screen_granted: bool,
    pub adhoc_signed: bool,
}

/// Shared pure-Rust RGBA -> JPEG + 160px grayscale perceptual frame hash encoder
/// used by Windows and Linux capture backends.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) fn encode_rgba_frame(
    rgba: Vec<u8>,
    orig_w: u32,
    orig_h: u32,
    max_width: i32,
    quality: i32,
    scope: &str,
    backend: &str,
    win_id: &str,
    win_title: &str,
    bounds: Value,
) -> Value {
    let Some(img_buf) = RgbaImage::from_raw(orig_w, orig_h, rgba) else {
        return json!({ "ok": false, "code": "ENCODE_FAILED", "detail": "像素缓冲区尺寸无效" });
    };
    let dyn_img = DynamicImage::ImageRgba8(img_buf);
    let max_w = max_width.clamp(320, 1920) as u32;
    let scaled = if orig_w > max_w && orig_w > 0 {
        let dst_h = ((orig_h as f64) * (max_w as f64 / orig_w as f64))
            .round()
            .max(1.0) as u32;
        dyn_img.resize_exact(max_w, dst_h, FilterType::Triangle)
    } else {
        dyn_img
    };
    let dst_w = scaled.width();
    let dst_h = scaled.height();

    // 160px grayscale thumbnail for fast static-frame detection
    let th_w = dst_w.clamp(16, 160);
    let th_h = ((dst_h as f64) * (th_w as f64 / dst_w.max(1) as f64))
        .round()
        .max(1.0) as u32;
    let thumb_gray = scaled
        .resize_exact(th_w, th_h, FilterType::Nearest)
        .to_luma8();
    let thumb_b64 = B64.encode(thumb_gray.as_raw());

    let rgb = scaled.to_rgb8();
    let mut jpg_bytes = Vec::with_capacity((dst_w * dst_h / 6) as usize);
    let q = quality.clamp(20, 90) as u8;
    let mut enc = JpegEncoder::new_with_quality(&mut jpg_bytes, q);
    if enc
        .encode(rgb.as_raw(), dst_w, dst_h, image::ExtendedColorType::Rgb8)
        .is_err()
        || jpg_bytes.is_empty()
    {
        return json!({ "ok": false, "code": "ENCODE_FAILED", "detail": "JPEG 编码失败" });
    }

    json!({
        "ok": true,
        "captureScope": scope,
        "captureBackend": backend,
        "windowId": win_id,
        "windowTitle": win_title,
        "windowBounds": bounds,
        "width": dst_w,
        "height": dst_h,
        "jpegBase64": B64.encode(&jpg_bytes),
        "thumbBase64": thumb_b64
    })
}

pub fn frame_hash_from_thumb_b64(thumb_b64: &str) -> String {
    let bytes = B64.decode(thumb_b64).unwrap_or_default();
    let digest = Sha256::digest(&bytes);
    let mut hex = String::with_capacity(24);
    for b in digest.iter().take(12) {
        hex.push_str(&format!("{b:02x}"));
    }
    hex
}

// ============================================================================
// macOS Backend (native/remote_mac.m — ScreenCaptureKit + CGEvent + AX)
// ============================================================================
#[cfg(target_os = "macos")]
mod mac {
    use super::*;

    unsafe extern "C" {
        fn mipo_host_remote_free_str(p: *mut c_char);
        fn mipo_host_mac_os_info() -> *mut c_char;
        fn mipo_host_mac_open_privacy_settings(pane: *const c_char, prompt_ax: c_int) -> c_int;
        fn mipo_host_mac_stop_stream();
        fn mipo_host_mac_list_displays() -> *mut c_char;
        fn mipo_host_mac_list_windows(names: *const c_char, bundles: *const c_char) -> *mut c_char;
        fn mipo_host_mac_focus_window(
            names: *const c_char,
            bundles: *const c_char,
            win_id: *const c_char,
            win_title: *const c_char,
        ) -> *mut c_char;
        fn mipo_host_mac_capture_window(
            names: *const c_char,
            bundles: *const c_char,
            win_id: *const c_char,
            win_title: *const c_char,
            max_width: c_int,
            quality: c_int,
            desktop_fallback: c_int,
            display_index: c_int,
        ) -> *mut c_char;
        fn mipo_host_mac_click_window(
            names: *const c_char,
            bundles: *const c_char,
            win_id: *const c_char,
            win_title: *const c_char,
            nx: f64,
            ny: f64,
            button: *const c_char,
            focus_first: c_int,
            display_index: c_int,
        ) -> *mut c_char;
        fn mipo_host_mac_mouse_event(
            display_index: c_int,
            kind: *const c_char,
            nx: f64,
            ny: f64,
            button: *const c_char,
        ) -> *mut c_char;
        fn mipo_host_mac_clipboard_get() -> *mut c_char;
        fn mipo_host_mac_clipboard_set(text: *const c_char) -> *mut c_char;
        fn mipo_host_mac_scroll_window(
            names: *const c_char,
            bundles: *const c_char,
            win_id: *const c_char,
            win_title: *const c_char,
            nx: f64,
            ny: f64,
            dx: c_int,
            dy: c_int,
            display_index: c_int,
        ) -> *mut c_char;
        fn mipo_host_mac_send_window(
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
        fn mipo_host_mac_gui_inject(
            names: *const c_char,
            bundles: *const c_char,
            text: *const c_char,
            key_mode: *const c_char,
            auto_submit: c_int,
        ) -> *mut c_char;
        fn mipo_host_mac_inspect_dialogs(
            names: *const c_char,
            bundles: *const c_char,
        ) -> *mut c_char;
        fn mipo_host_mac_click_dialog(
            names: *const c_char,
            bundles: *const c_char,
            button: *const c_char,
            dialog_title: *const c_char,
        ) -> *mut c_char;
    }

    fn take_json(ptr: *mut c_char) -> Value {
        if ptr.is_null() {
            return json!({});
        }
        let s = unsafe { CStr::from_ptr(ptr) }.to_string_lossy().into_owned();
        unsafe { mipo_host_remote_free_str(ptr) };
        serde_json::from_str(&s).unwrap_or_else(|_| json!({}))
    }

    fn to_cstr(s: &str) -> CString {
        CString::new(s.replace('\0', "")).unwrap_or_else(|_| CString::new("").unwrap())
    }

    pub fn os_info() -> OsInfo {
        let v = take_json(unsafe { mipo_host_mac_os_info() });
        OsInfo {
            major: v["major"].as_i64().unwrap_or(0),
            version: v["version"].as_str().unwrap_or("").to_owned(),
            ax_granted: v["axGranted"].as_bool().unwrap_or(false),
            screen_granted: v["screenGranted"].as_bool().unwrap_or(false),
            adhoc_signed: v["adhocSigned"].as_bool().unwrap_or(false),
        }
    }

    pub fn open_privacy_settings(pane: &str, prompt: bool) -> bool {
        let p = to_cstr(pane);
        unsafe { mipo_host_mac_open_privacy_settings(p.as_ptr(), if prompt { 1 } else { 0 }) != 0 }
    }

    pub fn stop_capture_session() {
        unsafe { mipo_host_mac_stop_stream() };
    }

    pub fn list_displays() -> Vec<Value> {
        take_json(unsafe { mipo_host_mac_list_displays() })
            .as_array()
            .cloned()
            .unwrap_or_default()
    }

    pub fn list_windows(names: &[String], bundles: &[String]) -> Vec<Value> {
        let nj = to_cstr(&serde_json::to_string(names).unwrap_or_else(|_| "[]".to_owned()));
        let bj = to_cstr(&serde_json::to_string(bundles).unwrap_or_else(|_| "[]".to_owned()));
        take_json(unsafe { mipo_host_mac_list_windows(nj.as_ptr(), bj.as_ptr()) })
            .as_array()
            .cloned()
            .unwrap_or_default()
    }

    pub fn focus_window(names: &[String], bundles: &[String], win_id: &str, win_title: &str) -> Value {
        let nj = to_cstr(&serde_json::to_string(names).unwrap_or_else(|_| "[]".to_owned()));
        let bj = to_cstr(&serde_json::to_string(bundles).unwrap_or_else(|_| "[]".to_owned()));
        let wid = to_cstr(win_id);
        let wt = to_cstr(win_title);
        take_json(unsafe { mipo_host_mac_focus_window(nj.as_ptr(), bj.as_ptr(), wid.as_ptr(), wt.as_ptr()) })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn capture_window(
        names: &[String],
        bundles: &[String],
        win_id: &str,
        win_title: &str,
        max_width: i32,
        quality: i32,
        desktop_only: bool,
        display_index: i32,
    ) -> Value {
        let nj = to_cstr(&serde_json::to_string(names).unwrap_or_else(|_| "[]".to_owned()));
        let bj = to_cstr(&serde_json::to_string(bundles).unwrap_or_else(|_| "[]".to_owned()));
        let wid = to_cstr(win_id);
        let wt = to_cstr(win_title);
        take_json(unsafe {
            mipo_host_mac_capture_window(
                nj.as_ptr(),
                bj.as_ptr(),
                wid.as_ptr(),
                wt.as_ptr(),
                max_width,
                quality,
                if desktop_only { 1 } else { 0 },
                display_index,
            )
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn click_window(
        names: &[String],
        bundles: &[String],
        win_id: &str,
        win_title: &str,
        nx: f64,
        ny: f64,
        button: &str,
        focus_first: bool,
        display_index: i32,
    ) -> Value {
        let nj = to_cstr(&serde_json::to_string(names).unwrap_or_else(|_| "[]".to_owned()));
        let bj = to_cstr(&serde_json::to_string(bundles).unwrap_or_else(|_| "[]".to_owned()));
        let wid = to_cstr(win_id);
        let wt = to_cstr(win_title);
        let btn = to_cstr(button);
        take_json(unsafe {
            mipo_host_mac_click_window(
                nj.as_ptr(),
                bj.as_ptr(),
                wid.as_ptr(),
                wt.as_ptr(),
                nx,
                ny,
                btn.as_ptr(),
                if focus_first { 1 } else { 0 },
                display_index,
            )
        })
    }

    pub fn mouse_event(display_index: i32, kind: &str, nx: f64, ny: f64, button: &str) -> Value {
        let k = to_cstr(kind);
        let b = to_cstr(button);
        take_json(unsafe { mipo_host_mac_mouse_event(display_index, k.as_ptr(), nx, ny, b.as_ptr()) })
    }

    pub fn clipboard_get() -> Value {
        take_json(unsafe { mipo_host_mac_clipboard_get() })
    }

    pub fn clipboard_set(text: &str) -> Value {
        let tx = to_cstr(text);
        take_json(unsafe { mipo_host_mac_clipboard_set(tx.as_ptr()) })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn scroll_window(
        names: &[String],
        bundles: &[String],
        win_id: &str,
        win_title: &str,
        nx: f64,
        ny: f64,
        dx: i32,
        dy: i32,
        display_index: i32,
    ) -> Value {
        let nj = to_cstr(&serde_json::to_string(names).unwrap_or_else(|_| "[]".to_owned()));
        let bj = to_cstr(&serde_json::to_string(bundles).unwrap_or_else(|_| "[]".to_owned()));
        let wid = to_cstr(win_id);
        let wt = to_cstr(win_title);
        take_json(unsafe {
            mipo_host_mac_scroll_window(nj.as_ptr(), bj.as_ptr(), wid.as_ptr(), wt.as_ptr(), nx, ny, dx, dy, display_index)
        })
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
        let nj = to_cstr(&serde_json::to_string(names).unwrap_or_else(|_| "[]".to_owned()));
        let bj = to_cstr(&serde_json::to_string(bundles).unwrap_or_else(|_| "[]".to_owned()));
        let wid = to_cstr(win_id);
        let wt = to_cstr(win_title);
        let md = to_cstr(mode);
        let tx = to_cstr(text);
        take_json(unsafe {
            mipo_host_mac_send_window(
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

    pub fn gui_inject(
        names: &[String],
        bundles: &[String],
        text: &str,
        key_mode: &str,
        auto_submit: bool,
    ) -> Value {
        let nj = to_cstr(&serde_json::to_string(names).unwrap_or_else(|_| "[]".to_owned()));
        let bj = to_cstr(&serde_json::to_string(bundles).unwrap_or_else(|_| "[]".to_owned()));
        let tx = to_cstr(text);
        let km = to_cstr(key_mode);
        take_json(unsafe {
            mipo_host_mac_gui_inject(nj.as_ptr(), bj.as_ptr(), tx.as_ptr(), km.as_ptr(), if auto_submit { 1 } else { 0 })
        })
    }

    pub fn inspect_dialogs(names: &[String], bundles: &[String]) -> Vec<Value> {
        let nj = to_cstr(&serde_json::to_string(names).unwrap_or_else(|_| "[]".to_owned()));
        let bj = to_cstr(&serde_json::to_string(bundles).unwrap_or_else(|_| "[]".to_owned()));
        take_json(unsafe { mipo_host_mac_inspect_dialogs(nj.as_ptr(), bj.as_ptr()) })
            .as_array()
            .cloned()
            .unwrap_or_default()
    }

    pub fn click_dialog(names: &[String], bundles: &[String], button: &str, dialog_title: &str) -> Value {
        let nj = to_cstr(&serde_json::to_string(names).unwrap_or_else(|_| "[]".to_owned()));
        let bj = to_cstr(&serde_json::to_string(bundles).unwrap_or_else(|_| "[]".to_owned()));
        let bl = to_cstr(button);
        let dt = to_cstr(dialog_title);
        take_json(unsafe { mipo_host_mac_click_dialog(nj.as_ptr(), bj.as_ptr(), bl.as_ptr(), dt.as_ptr()) })
    }
}

// ============================================================================
// Windows Backend (Pure-Rust Win32 FFI — GDI PrintWindow + BitBlt + SendInput)
// ============================================================================
#[cfg(windows)]
mod win {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    type Hwnd = isize;
    type Hdc = isize;
    type Hbitmap = isize;
    type Hgdiobj = isize;
    type Handle = *mut std::ffi::c_void;

    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const SW_RESTORE: i32 = 9;
    const CF_UNICODETEXT: u32 = 13;
    const GMEM_MOVEABLE: u32 = 0x0002;
    const INPUT_MOUSE: u32 = 0;
    const INPUT_KEYBOARD: u32 = 1;
    const KEYEVENTF_KEYUP: u32 = 0x0002;
    const KEYEVENTF_UNICODE: u32 = 0x0004;
    const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
    const MOUSEEVENTF_LEFTUP: u32 = 0x0004;
    const MOUSEEVENTF_RIGHTDOWN: u32 = 0x0008;
    const MOUSEEVENTF_RIGHTUP: u32 = 0x0010;
    const MOUSEEVENTF_MIDDLEDOWN: u32 = 0x0020;
    const MOUSEEVENTF_MIDDLEUP: u32 = 0x0040;
    const MOUSEEVENTF_WHEEL: u32 = 0x0800;
    const SM_XVIRTUALSCREEN: i32 = 76;
    const SM_YVIRTUALSCREEN: i32 = 77;
    const SM_CXVIRTUALSCREEN: i32 = 78;
    const SM_CYVIRTUALSCREEN: i32 = 79;
    const SRCCOPY: u32 = 0x00CC0020;
    const CAPTUREBLT: u32 = 0x40000000;
    const PW_RENDERFULLCONTENT: u32 = 0x00000002;
    const BI_RGB: u32 = 0;
    const DIB_RGB_COLORS: u32 = 0;

    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct BitmapInfoHeader {
        bi_size: u32,
        bi_width: i32,
        bi_height: i32,
        bi_planes: u16,
        bi_bit_count: u16,
        bi_compression: u32,
        bi_size_image: u32,
        bi_x_pels_per_meter: i32,
        bi_y_pels_per_meter: i32,
        bi_clr_used: u32,
        bi_clr_important: u32,
    }

    #[repr(C)]
    struct BitmapInfo {
        header: BitmapInfoHeader,
        colors: [u32; 1],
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

    #[link(name = "user32")]
    unsafe extern "system" {
        fn EnumWindows(cb: extern "system" fn(Hwnd, isize) -> i32, lparam: isize) -> i32;
        fn EnumDisplayMonitors(
            hdc: Hdc,
            clip: *const Rect,
            cb: extern "system" fn(isize, Hdc, *mut Rect, isize) -> i32,
            lparam: isize,
        ) -> i32;
        fn IsWindowVisible(hwnd: Hwnd) -> i32;
        fn IsIconic(hwnd: Hwnd) -> i32;
        fn GetWindowTextW(hwnd: Hwnd, buf: *mut u16, max_count: i32) -> i32;
        fn GetWindowThreadProcessId(hwnd: Hwnd, pid: *mut u32) -> u32;
        fn GetWindowRect(hwnd: Hwnd, rect: *mut Rect) -> i32;
        fn GetForegroundWindow() -> Hwnd;
        fn ShowWindow(hwnd: Hwnd, cmd: i32) -> i32;
        fn SetForegroundWindow(hwnd: Hwnd) -> i32;
        fn SetCursorPos(x: i32, y: i32) -> i32;
        fn SendInput(c_inputs: u32, p_inputs: *const Input, cb_size: i32) -> u32;
        fn GetSystemMetrics(index: i32) -> i32;
        fn GetDC(hwnd: Hwnd) -> Hdc;
        fn ReleaseDC(hwnd: Hwnd, hdc: Hdc) -> i32;
        fn PrintWindow(hwnd: Hwnd, hdc: Hdc, flags: u32) -> i32;
        fn OpenClipboard(hwnd: Hwnd) -> i32;
        fn EmptyClipboard() -> i32;
        fn GetClipboardData(format: u32) -> Handle;
        fn SetClipboardData(format: u32, mem: Handle) -> Handle;
        fn CloseClipboard() -> i32;
    }

    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateCompatibleDC(hdc: Hdc) -> Hdc;
        fn DeleteDC(hdc: Hdc) -> i32;
        fn CreateCompatibleBitmap(hdc: Hdc, w: i32, h: i32) -> Hbitmap;
        fn SelectObject(hdc: Hdc, obj: Hgdiobj) -> Hgdiobj;
        fn DeleteObject(obj: Hgdiobj) -> i32;
        fn BitBlt(
            dst: Hdc,
            dx: i32,
            dy: i32,
            w: i32,
            h: i32,
            src: Hdc,
            sx: i32,
            sy: i32,
            rop: u32,
        ) -> i32;
        fn GetDIBits(
            hdc: Hdc,
            hbm: Hbitmap,
            start: u32,
            lines: u32,
            bits: *mut u8,
            bi: *mut BitmapInfo,
            usage: u32,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
        fn QueryFullProcessImageNameW(
            process: Handle,
            flags: u32,
            exe_name: *mut u16,
            size: *mut u32,
        ) -> i32;
        fn CloseHandle(h: Handle) -> i32;
        fn GlobalAlloc(flags: u32, bytes: usize) -> Handle;
        fn GlobalLock(mem: Handle) -> *mut u8;
        fn GlobalUnlock(mem: Handle) -> i32;
    }

    fn proc_exe_name(pid: u32) -> String {
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                return String::new();
            }
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let out = if QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len) != 0 && len > 0
            {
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

    struct EnumCtx {
        match_all: bool,
        targets: Vec<String>,
        fg: Hwnd,
        out: Vec<Value>,
    }

    extern "system" fn enum_win_cb(hwnd: Hwnd, lparam: isize) -> i32 {
        unsafe {
            if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
                return 1;
            }
            let ctx = &mut *(lparam as *mut EnumCtx);
            if ctx.out.len() >= 32 {
                return 0;
            }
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
            if !ctx.match_all
                && !ctx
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
            if GetWindowRect(hwnd, &mut r) == 0 || (r.right - r.left) < 80 || (r.bottom - r.top) < 80
            {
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
        let match_all = names.is_empty()
            || names.iter().any(|s| {
                let l = s.trim().to_ascii_lowercase();
                l == "*" || l == "desktop" || l == "all"
            });
        let targets: Vec<String> = names
            .iter()
            .map(|s| s.trim().trim_end_matches(".exe").to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        let mut ctx = EnumCtx {
            match_all,
            targets,
            fg: unsafe { GetForegroundWindow() },
            out: Vec::new(),
        };
        unsafe {
            EnumWindows(enum_win_cb, &mut ctx as *mut EnumCtx as isize);
        }
        ctx.out
    }

    fn pick_window<'a>(wins: &'a [Value], win_id: &str, win_title: &str) -> Option<&'a Value> {
        if wins.is_empty() {
            return None;
        }
        if !win_id.is_empty()
            && let Some(w) = wins.iter().find(|w| w["id"].as_str() == Some(win_id))
        {
            return Some(w);
        }
        if !win_title.is_empty() {
            let low = win_title.to_ascii_lowercase();
            if let Some(w) = wins.iter().find(|w| {
                w["title"]
                    .as_str()
                    .map(|t| t.to_ascii_lowercase().contains(&low))
                    .unwrap_or(false)
            }) {
                return Some(w);
            }
        }
        wins.first()
    }

    fn capture_gdi_region(hwnd: Option<Hwnd>, x: i32, y: i32, w: i32, h: i32) -> Option<Vec<u8>> {
        if w <= 0 || h <= 0 {
            return None;
        }
        unsafe {
            let screen_dc = GetDC(0);
            if screen_dc == 0 {
                return None;
            }
            let mem_dc = CreateCompatibleDC(screen_dc);
            if mem_dc == 0 {
                ReleaseDC(0, screen_dc);
                return None;
            }
            let hbm = CreateCompatibleBitmap(screen_dc, w, h);
            if hbm == 0 {
                DeleteDC(mem_dc);
                ReleaseDC(0, screen_dc);
                return None;
            }
            let old = SelectObject(mem_dc, hbm);
            let mut captured = false;
            if let Some(target_hwnd) = hwnd {
                captured = PrintWindow(target_hwnd, mem_dc, PW_RENDERFULLCONTENT) != 0;
            }
            if !captured {
                captured = BitBlt(mem_dc, 0, 0, w, h, screen_dc, x, y, SRCCOPY | CAPTUREBLT) != 0;
            }
            let mut out = None;
            if captured {
                let mut bi = BitmapInfo {
                    header: BitmapInfoHeader {
                        bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                        bi_width: w,
                        bi_height: -h, // top-down DIB
                        bi_planes: 1,
                        bi_bit_count: 32,
                        bi_compression: BI_RGB,
                        bi_size_image: 0,
                        bi_x_pels_per_meter: 0,
                        bi_y_pels_per_meter: 0,
                        bi_clr_used: 0,
                        bi_clr_important: 0,
                    },
                    colors: [0],
                };
                let mut bgra = vec![0u8; (w as usize) * (h as usize) * 4];
                if GetDIBits(
                    mem_dc,
                    hbm,
                    0,
                    h as u32,
                    bgra.as_mut_ptr(),
                    &mut bi,
                    DIB_RGB_COLORS,
                ) > 0
                {
                    // BGRA -> RGBA (opaque alpha)
                    for px in bgra.chunks_exact_mut(4) {
                        px.swap(0, 2);
                        px[3] = 255;
                    }
                    out = Some(bgra);
                }
            }
            SelectObject(mem_dc, old);
            DeleteObject(hbm);
            DeleteDC(mem_dc);
            ReleaseDC(0, screen_dc);
            out
        }
    }

    extern "system" fn enum_mon_cb(_hmon: isize, _hdc: Hdc, rc: *mut Rect, lparam: isize) -> i32 {
        unsafe {
            if !rc.is_null() {
                let r = &*rc;
                let out = &mut *(lparam as *mut Vec<(i32, i32, i32, i32)>);
                out.push((
                    r.left,
                    r.top,
                    (r.right - r.left).max(1),
                    (r.bottom - r.top).max(1),
                ));
            }
            1
        }
    }

    pub fn list_displays() -> Vec<Value> {
        let mut rects: Vec<(i32, i32, i32, i32)> = Vec::new();
        unsafe {
            EnumDisplayMonitors(0, std::ptr::null(), enum_mon_cb, &mut rects as *mut _ as isize);
        }
        if rects.is_empty() {
            let vx = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
            let vy = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
            let vw = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) }.max(1);
            let vh = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) }.max(1);
            rects.push((vx, vy, vw, vh));
        }
        rects
            .into_iter()
            .enumerate()
            .map(|(i, (x, y, w, h))| {
                let primary = x == 0 && y == 0;
                json!({
                    "index": i as i32,
                    "id": i as i32,
                    "name": if primary { format!("显示器 {} (主屏)", i + 1) } else { format!("显示器 {}", i + 1) },
                    "x": x,
                    "y": y,
                    "width": w,
                    "height": h,
                    "primary": primary
                })
            })
            .collect()
    }

    fn display_rect(display_index: i32) -> (i32, i32, i32, i32) {
        if display_index >= 0 {
            let disps = list_displays();
            if let Some(d) = disps.get(display_index as usize) {
                return (
                    d["x"].as_i64().unwrap_or(0) as i32,
                    d["y"].as_i64().unwrap_or(0) as i32,
                    d["width"].as_i64().unwrap_or(1) as i32,
                    d["height"].as_i64().unwrap_or(1) as i32,
                );
            }
        }
        let vx = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
        let vy = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
        let vw = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) }.max(1);
        let vh = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) }.max(1);
        (vx, vy, vw, vh)
    }

    pub fn capture_window(
        names: &[String],
        win_id: &str,
        win_title: &str,
        max_width: i32,
        quality: i32,
        desktop_only: bool,
        display_index: i32,
    ) -> Value {
        if !desktop_only {
            let wins = list_windows(names);
            if let Some(target) = pick_window(&wins, win_id, win_title)
                && let Ok(hwnd) = target["id"].as_str().unwrap_or("").parse::<Hwnd>()
            {
                let b = &target["bounds"];
                let x = b["x"].as_i64().unwrap_or(0) as i32;
                let y = b["y"].as_i64().unwrap_or(0) as i32;
                let w = b["width"].as_i64().unwrap_or(0) as i32;
                let h = b["height"].as_i64().unwrap_or(0) as i32;
                if let Some(rgba) = capture_gdi_region(Some(hwnd), x, y, w, h) {
                    return encode_rgba_frame(
                        rgba,
                        w as u32,
                        h as u32,
                        max_width,
                        quality,
                        "window",
                        "win32-printwindow",
                        target["id"].as_str().unwrap_or(""),
                        target["title"].as_str().unwrap_or(""),
                        b.clone(),
                    );
                }
            }
        }
        let (vx, vy, vw, vh) = display_rect(display_index);
        let Some(rgba) = capture_gdi_region(None, vx, vy, vw, vh) else {
            return json!({ "ok": false, "code": "CAPTURE_UNAVAILABLE", "detail": "Windows 画面抓取失败（可能处于锁屏或 UAC 安全桌面）" });
        };
        encode_rgba_frame(
            rgba,
            vw as u32,
            vh as u32,
            max_width,
            quality,
            "desktop",
            "win32-bitblt",
            "desktop",
            "Desktop",
            json!({ "x": vx, "y": vy, "width": vw, "height": vh }),
        )
    }

    pub fn focus_window(names: &[String], win_id: &str, win_title: &str) -> Value {
        let wins = list_windows(names);
        let Some(target) = pick_window(&wins, win_id, win_title) else {
            return json!({ "ok": false, "code": "TARGET_WINDOW_NOT_FOUND", "detail": "未找到目标应用窗口" });
        };
        let hwnd: Hwnd = target["id"].as_str().unwrap_or("0").parse().unwrap_or(0);
        unsafe {
            ShowWindow(hwnd, SW_RESTORE);
            SetForegroundWindow(hwnd);
        }
        std::thread::sleep(std::time::Duration::from_millis(60));
        json!({
            "ok": true,
            "matchedApp": target["appName"].as_str().unwrap_or(""),
            "windowId": target["id"].as_str().unwrap_or(""),
            "windowTitle": target["title"].as_str().unwrap_or("")
        })
    }

    fn send_vk(vk: u16, up: bool) {
        let inp = Input {
            r#type: INPUT_KEYBOARD,
            u: InputUnion {
                ki: KeybdInput {
                    w_vk: vk,
                    w_scan: 0,
                    dw_flags: if up { KEYEVENTF_KEYUP } else { 0 },
                    time: 0,
                    dw_extra_info: 0,
                },
            },
        };
        unsafe {
            SendInput(1, &inp, std::mem::size_of::<Input>() as i32);
        }
    }

    fn type_unicode_text(text: &str) {
        let units: Vec<u16> = text.encode_utf16().collect();
        let mut inputs = Vec::with_capacity(units.len() * 2);
        for u in units {
            inputs.push(Input {
                r#type: INPUT_KEYBOARD,
                u: InputUnion {
                    ki: KeybdInput {
                        w_vk: 0,
                        w_scan: u,
                        dw_flags: KEYEVENTF_UNICODE,
                        time: 0,
                        dw_extra_info: 0,
                    },
                },
            });
            inputs.push(Input {
                r#type: INPUT_KEYBOARD,
                u: InputUnion {
                    ki: KeybdInput {
                        w_vk: 0,
                        w_scan: u,
                        dw_flags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                        time: 0,
                        dw_extra_info: 0,
                    },
                },
            });
        }
        if !inputs.is_empty() {
            unsafe {
                SendInput(
                    inputs.len() as u32,
                    inputs.as_ptr(),
                    std::mem::size_of::<Input>() as i32,
                );
            }
        }
    }

    fn paste_text(text: &str) {
        if text.is_empty() {
            return;
        }
        if text.chars().count() <= 160 && !text.contains('\n') {
            type_unicode_text(text);
            return;
        }
        let wide: Vec<u16> = OsStr::new(text).encode_wide().chain(Some(0)).collect();
        let bytes = wide.len() * 2;
        unsafe {
            if OpenClipboard(0) != 0 {
                EmptyClipboard();
                let mem = GlobalAlloc(GMEM_MOVEABLE, bytes);
                if !mem.is_null() {
                    let dst = GlobalLock(mem) as *mut u16;
                    if !dst.is_null() {
                        std::ptr::copy_nonoverlapping(wide.as_ptr(), dst, wide.len());
                        GlobalUnlock(mem);
                        SetClipboardData(CF_UNICODETEXT, mem);
                    }
                }
                CloseClipboard();
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(30));
        send_vk(0x11, false); // VK_CONTROL
        send_vk(0x56, false); // 'V'
        std::thread::sleep(std::time::Duration::from_millis(20));
        send_vk(0x56, true);
        send_vk(0x11, true);
    }

    fn resolve_target_rect(names: &[String], win_id: &str, win_title: &str, focus_first: bool, display_index: i32) -> (i32, i32, i32, i32, Value) {
        if win_id != "desktop" {
            let wins = list_windows(names);
            if let Some(target) = pick_window(&wins, win_id, win_title) {
                let hwnd: Hwnd = target["id"].as_str().unwrap_or("0").parse().unwrap_or(0);
                if focus_first && hwnd != 0 {
                    unsafe {
                        ShowWindow(hwnd, SW_RESTORE);
                        SetForegroundWindow(hwnd);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(60));
                }
                let b = &target["bounds"];
                return (
                    b["x"].as_i64().unwrap_or(0) as i32,
                    b["y"].as_i64().unwrap_or(0) as i32,
                    b["width"].as_i64().unwrap_or(1) as i32,
                    b["height"].as_i64().unwrap_or(1) as i32,
                    target.clone(),
                );
            }
        }
        let (vx, vy, vw, vh) = display_rect(display_index);
        (vx, vy, vw, vh, json!({ "id": "desktop", "title": "Desktop", "appName": "Desktop" }))
    }

    pub fn click_window(
        names: &[String],
        win_id: &str,
        win_title: &str,
        nx: f64,
        ny: f64,
        button: &str,
        focus_first: bool,
        display_index: i32,
    ) -> Value {
        let (x, y, w, h, target) = resolve_target_rect(names, win_id, win_title, focus_first, display_index);
        let px = x + ((w as f64) * nx) as i32;
        let py = y + ((h as f64) * ny) as i32;
        let btn = button.to_ascii_lowercase();
        let (dn, up, clicks) = if btn == "right" {
            (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 1)
        } else if btn == "middle" {
            (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 1)
        } else if btn == "double" {
            (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 2)
        } else {
            (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 1)
        };
        unsafe {
            SetCursorPos(px, py);
            for c in 0..clicks {
                let d_inp = Input {
                    r#type: INPUT_MOUSE,
                    u: InputUnion {
                        mi: MouseInput { dx: 0, dy: 0, mouse_data: 0, dw_flags: dn, time: 0, dw_extra_info: 0 },
                    },
                };
                let u_inp = Input {
                    r#type: INPUT_MOUSE,
                    u: InputUnion {
                        mi: MouseInput { dx: 0, dy: 0, mouse_data: 0, dw_flags: up, time: 0, dw_extra_info: 0 },
                    },
                };
                SendInput(1, &d_inp, std::mem::size_of::<Input>() as i32);
                std::thread::sleep(std::time::Duration::from_millis(18));
                SendInput(1, &u_inp, std::mem::size_of::<Input>() as i32);
                if c + 1 < clicks {
                    std::thread::sleep(std::time::Duration::from_millis(30));
                }
            }
        }
        json!({
            "ok": true,
            "matchedApp": target["appName"].as_str().unwrap_or(""),
            "windowId": target["id"].as_str().unwrap_or(""),
            "windowTitle": target["title"].as_str().unwrap_or("")
        })
    }

    pub fn mouse_event(display_index: i32, kind: &str, nx: f64, ny: f64, button: &str) -> Value {
        let (x, y, w, h) = display_rect(display_index);
        let px = x + ((w as f64) * nx) as i32;
        let py = y + ((h as f64) * ny) as i32;
        unsafe {
            SetCursorPos(px, py);
        }
        let k = kind.to_ascii_lowercase();
        let b = button.to_ascii_lowercase();
        let flag = match (k.as_str(), b.as_str()) {
            ("down", "right") => Some(MOUSEEVENTF_RIGHTDOWN),
            ("down", "middle") => Some(MOUSEEVENTF_MIDDLEDOWN),
            ("down", _) => Some(MOUSEEVENTF_LEFTDOWN),
            ("up", "right") => Some(MOUSEEVENTF_RIGHTUP),
            ("up", "middle") => Some(MOUSEEVENTF_MIDDLEUP),
            ("up", _) => Some(MOUSEEVENTF_LEFTUP),
            _ => None,
        };
        if let Some(dw_flags) = flag {
            let inp = Input {
                r#type: INPUT_MOUSE,
                u: InputUnion {
                    mi: MouseInput { dx: 0, dy: 0, mouse_data: 0, dw_flags, time: 0, dw_extra_info: 0 },
                },
            };
            unsafe {
                SendInput(1, &inp, std::mem::size_of::<Input>() as i32);
            }
        }
        json!({ "ok": true, "matchedApp": "Desktop", "windowId": "desktop", "windowTitle": "Desktop" })
    }

    pub fn clipboard_get() -> Value {
        let mut text = String::new();
        unsafe {
            if OpenClipboard(0) != 0 {
                let h = GetClipboardData(CF_UNICODETEXT);
                if !h.is_null() {
                    let ptr = GlobalLock(h) as *const u16;
                    if !ptr.is_null() {
                        let mut len = 0usize;
                        while len < 65536 && *ptr.add(len) != 0 {
                            len += 1;
                        }
                        let slice = std::slice::from_raw_parts(ptr, len);
                        text = String::from_utf16_lossy(slice);
                        GlobalUnlock(h);
                    }
                }
                CloseClipboard();
            }
        }
        json!({ "ok": true, "text": text })
    }

    pub fn clipboard_set(text: &str) -> Value {
        let truncated: String = text.chars().take(65536).collect();
        let wide: Vec<u16> = OsStr::new(&truncated).encode_wide().chain(Some(0)).collect();
        let bytes = wide.len() * 2;
        let mut ok = false;
        unsafe {
            if OpenClipboard(0) != 0 {
                EmptyClipboard();
                let mem = GlobalAlloc(GMEM_MOVEABLE, bytes);
                if !mem.is_null() {
                    let dst = GlobalLock(mem) as *mut u16;
                    if !dst.is_null() {
                        std::ptr::copy_nonoverlapping(wide.as_ptr(), dst, wide.len());
                        GlobalUnlock(mem);
                        SetClipboardData(CF_UNICODETEXT, mem);
                        ok = true;
                    }
                }
                CloseClipboard();
            }
        }
        json!({ "ok": ok, "length": truncated.chars().count() })
    }

    pub fn scroll_window(names: &[String], win_id: &str, win_title: &str, nx: f64, ny: f64, dy: i32, display_index: i32) -> Value {
        let (x, y, w, h, target) = resolve_target_rect(names, win_id, win_title, false, display_index);
        let px = x + ((w as f64) * nx) as i32;
        let py = y + ((h as f64) * ny) as i32;
        unsafe {
            SetCursorPos(px, py);
            let sc = Input {
                r#type: INPUT_MOUSE,
                u: InputUnion {
                    mi: MouseInput {
                        dx: 0,
                        dy: 0,
                        mouse_data: dy as u32,
                        dw_flags: MOUSEEVENTF_WHEEL,
                        time: 0,
                        dw_extra_info: 0,
                    },
                },
            };
            SendInput(1, &sc, std::mem::size_of::<Input>() as i32);
        }
        json!({
            "ok": true,
            "matchedApp": target["appName"].as_str().unwrap_or(""),
            "windowId": target["id"].as_str().unwrap_or(""),
            "windowTitle": target["title"].as_str().unwrap_or("")
        })
    }

    fn dispatch_key(mode: &str, text: &str, auto_submit: bool) {
        let send_chord = |mods: &[u16], vk: u16| {
            for &m in mods {
                send_vk(m, false);
            }
            send_vk(vk, false);
            send_vk(vk, true);
            for &m in mods.iter().rev() {
                send_vk(m, true);
            }
        };
        match mode.to_ascii_lowercase().as_str() {
            "focus" => {}
            "enter" | "return" => { send_vk(0x0D, false); send_vk(0x0D, true); }
            "escape" | "esc" => { send_vk(0x1B, false); send_vk(0x1B, true); }
            "tab" => { send_vk(0x09, false); send_vk(0x09, true); }
            "backspace" => { send_vk(0x08, false); send_vk(0x08, true); }
            "space" => { send_vk(0x20, false); send_vk(0x20, true); }
            "delete" => { send_vk(0x2E, false); send_vk(0x2E, true); }
            "up" => { send_vk(0x26, false); send_vk(0x26, true); }
            "down" => { send_vk(0x28, false); send_vk(0x28, true); }
            "left" => { send_vk(0x25, false); send_vk(0x25, true); }
            "right" => { send_vk(0x27, false); send_vk(0x27, true); }
            "home" => { send_vk(0x24, false); send_vk(0x24, true); }
            "end" => { send_vk(0x23, false); send_vk(0x23, true); }
            "pageup" => { send_vk(0x21, false); send_vk(0x21, true); }
            "pagedown" => { send_vk(0x22, false); send_vk(0x22, true); }
            "new_chat" => send_chord(&[0x11], 0x4E),
            "copy" | "ctrl+c" | "cmd+c" => send_chord(&[0x11], 0x43),
            "paste" | "ctrl+v" | "cmd+v" => send_chord(&[0x11], 0x56),
            "cut" | "ctrl+x" | "cmd+x" => send_chord(&[0x11], 0x58),
            "select_all" | "ctrl+a" | "cmd+a" => send_chord(&[0x11], 0x41),
            "undo" | "ctrl+z" | "cmd+z" => send_chord(&[0x11], 0x5A),
            "redo" | "ctrl+y" | "cmd+shift+z" => send_chord(&[0x11], 0x59),
            "save" | "ctrl+s" | "cmd+s" => send_chord(&[0x11], 0x53),
            "cmd+enter" | "ctrl+enter" => send_chord(&[0x11], 0x0D),
            "switch_app" | "alt+tab" | "cmd+tab" => send_chord(&[0x12], 0x09),
            "close_window" | "alt+f4" | "cmd+w" => send_chord(&[0x12], 0x73),
            "win" | "meta" | "spotlight" => { send_vk(0x5B, false); send_vk(0x5B, true); }
            "show_desktop" => send_chord(&[0x5B], 0x44),
            "lock_screen" => send_chord(&[0x5B], 0x4C),
            "task_manager" => send_chord(&[0x11, 0x10], 0x1B),
            _ => {
                paste_text(text);
                if auto_submit {
                    std::thread::sleep(std::time::Duration::from_millis(35));
                    send_vk(0x0D, false);
                    send_vk(0x0D, true);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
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
        let (x, y, w, h, target) = resolve_target_rect(names, win_id, win_title, true, 0);
        if click_anchor && (0.0..=1.0).contains(&ax) && (0.0..=1.0).contains(&ay) {
            let px = x + ((w as f64) * ax) as i32;
            let py = y + ((h as f64) * ay) as i32;
            unsafe {
                SetCursorPos(px, py);
                let d_inp = Input {
                    r#type: INPUT_MOUSE,
                    u: InputUnion {
                        mi: MouseInput { dx: 0, dy: 0, mouse_data: 0, dw_flags: MOUSEEVENTF_LEFTDOWN, time: 0, dw_extra_info: 0 },
                    },
                };
                let u_inp = Input {
                    r#type: INPUT_MOUSE,
                    u: InputUnion {
                        mi: MouseInput { dx: 0, dy: 0, mouse_data: 0, dw_flags: MOUSEEVENTF_LEFTUP, time: 0, dw_extra_info: 0 },
                    },
                };
                SendInput(1, &d_inp, std::mem::size_of::<Input>() as i32);
                std::thread::sleep(std::time::Duration::from_millis(18));
                SendInput(1, &u_inp, std::mem::size_of::<Input>() as i32);
            }
            std::thread::sleep(std::time::Duration::from_millis(45));
        }
        if mode.eq_ignore_ascii_case("key") {
            dispatch_key(text, "", false);
        } else {
            dispatch_key("paste", text, auto_submit);
        }
        json!({
            "ok": true,
            "matchedApp": target["appName"].as_str().unwrap_or(""),
            "windowId": target["id"].as_str().unwrap_or(""),
            "windowTitle": target["title"].as_str().unwrap_or("")
        })
    }

    pub fn gui_inject(names: &[String], text: &str, key_mode: &str, auto_submit: bool) -> Value {
        let focused = focus_window(names, "", "");
        if !focused["ok"].as_bool().unwrap_or(false) {
            return focused;
        }
        dispatch_key(key_mode, text, auto_submit);
        focused
    }
}

// ============================================================================
// Linux Backend (Pure-Rust x11rb — X11 GetImage + XTest, zero external C libs)
// ============================================================================
#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, ImageFormat, InputFocus, Window};
    use x11rb::protocol::xtest::ConnectionExt as _;

    fn read_window_title(conn: &impl Connection, win: Window) -> String {
        let utf8 = conn.intern_atom(false, b"UTF8_STRING").ok().and_then(|c| c.reply().ok()).map(|r| r.atom);
        let net_wm_name = conn.intern_atom(false, b"_NET_WM_NAME").ok().and_then(|c| c.reply().ok()).map(|r| r.atom);
        if let (Some(prop), Some(ty)) = (net_wm_name, utf8)
            && let Ok(cookie) = conn.get_property(false, win, prop, ty, 0, 256)
            && let Ok(reply) = cookie.reply()
            && !reply.value.is_empty()
        {
            return String::from_utf8_lossy(&reply.value).trim().to_owned();
        }
        if let Ok(cookie) = conn.get_property(false, win, AtomEnum::WM_NAME, AtomEnum::STRING, 0, 256)
            && let Ok(reply) = cookie.reply()
            && !reply.value.is_empty()
        {
            return String::from_utf8_lossy(&reply.value).trim().to_owned();
        }
        String::new()
    }

    pub fn list_windows(names: &[String]) -> Vec<Value> {
        let Ok((conn, screen_num)) = x11rb::connect(None) else {
            return Vec::new();
        };
        let screen = &conn.setup().roots[screen_num];
        let root = screen.root;
        let match_all = names.is_empty()
            || names.iter().any(|s| matches!(s.trim().to_ascii_lowercase().as_str(), "*" | "desktop" | "all"));
        let targets: Vec<String> = names.iter().map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty()).collect();

        let Ok(list_atom) = conn.intern_atom(false, b"_NET_CLIENT_LIST").and_then(|c| Ok(c)) else {
            return Vec::new();
        };
        let Ok(list_atom) = list_atom.reply().map(|r| r.atom) else {
            return Vec::new();
        };
        let Ok(reply) = conn.get_property(false, root, list_atom, AtomEnum::WINDOW, 0, 1024).and_then(|c| Ok(c)) else {
            return Vec::new();
        };
        let Ok(reply) = reply.reply() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if let Some(wins) = reply.value32() {
            for w in wins {
                let title = read_window_title(&conn, w);
                if title.is_empty() {
                    continue;
                }
                let low = title.to_ascii_lowercase();
                if !match_all && !targets.iter().any(|t| low.contains(t)) {
                    continue;
                }
                let Ok(geom) = conn.get_geometry(w).and_then(|c| Ok(c)) else { continue };
                let Ok(geom) = geom.reply() else { continue };
                if geom.width < 80 || geom.height < 80 {
                    continue;
                }
                let coords = conn
                    .translate_coordinates(w, root, 0, 0)
                    .ok()
                    .and_then(|c| c.reply().ok());
                let (x, y) = coords.map(|c| (c.dst_x as i32, c.dst_y as i32)).unwrap_or((geom.x as i32, geom.y as i32));
                out.push(json!({
                    "id": format!("{w}"),
                    "title": title,
                    "appName": title,
                    "pid": 0,
                    "focused": false,
                    "bounds": { "x": x, "y": y, "width": geom.width, "height": geom.height }
                }));
                if out.len() >= 32 {
                    break;
                }
            }
        }
        out
    }

    pub fn capture_window(
        names: &[String],
        win_id: &str,
        win_title: &str,
        max_width: i32,
        quality: i32,
        desktop_only: bool,
    ) -> Value {
        let Ok((conn, screen_num)) = x11rb::connect(None) else {
            return json!({ "ok": false, "code": "CAPTURE_UNAVAILABLE", "detail": "未检测到 X11 DISPLAY（Wayland/无头环境请优先使用「Agent 对话」或「远程终端」模式）" });
        };
        let screen = &conn.setup().roots[screen_num];
        let mut target_win = screen.root;
        let mut scope = "desktop";
        let mut out_id = "desktop".to_owned();
        let mut out_title = "Desktop".to_owned();
        let mut bounds = json!({ "x": 0, "y": 0, "width": screen.width_in_pixels, "height": screen.height_in_pixels });
        let mut w = screen.width_in_pixels;
        let mut h = screen.height_in_pixels;

        if !desktop_only {
            let wins = list_windows(names);
            let picked = if !win_id.is_empty() {
                wins.iter().find(|v| v["id"].as_str() == Some(win_id)).or_else(|| wins.first())
            } else if !win_title.is_empty() {
                let low = win_title.to_ascii_lowercase();
                wins.iter().find(|v| v["title"].as_str().is_some_and(|t| t.to_ascii_lowercase().contains(&low))).or_else(|| wins.first())
            } else {
                wins.first()
            };
            if let Some(p) = picked
                && let Ok(parsed) = p["id"].as_str().unwrap_or("").parse::<Window>()
                && let Ok(Ok(geom)) = conn.get_geometry(parsed).map(|c| c.reply())
                && geom.width >= 32
                && geom.height >= 32
            {
                target_win = parsed;
                scope = "window";
                out_id = p["id"].as_str().unwrap_or("").to_owned();
                out_title = p["title"].as_str().unwrap_or("").to_owned();
                bounds = p["bounds"].clone();
                w = geom.width;
                h = geom.height;
            }
        }

        let Ok(Ok(img)) = conn.get_image(ImageFormat::Z_PIXMAP, target_win, 0, 0, w, h, u32::MAX).map(|c| c.reply()) else {
            return json!({ "ok": false, "code": "CAPTURE_UNAVAILABLE", "detail": "X11 画面读取失败" });
        };
        let mut rgba = img.data;
        if rgba.len() != (w as usize) * (h as usize) * 4 {
            return json!({ "ok": false, "code": "CAPTURE_UNAVAILABLE", "detail": "不支持的 X11 色深格式" });
        }
        for px in rgba.chunks_exact_mut(4) {
            px.swap(0, 2);
            px[3] = 255;
        }
        encode_rgba_frame(rgba, w as u32, h as u32, max_width, quality, scope, "x11rb", &out_id, &out_title, bounds)
    }

    pub fn focus_window(names: &[String], win_id: &str, win_title: &str) -> Value {
        let Ok((conn, _)) = x11rb::connect(None) else {
            return json!({ "ok": false, "code": "UNSUPPORTED_PLATFORM", "detail": "未连接到 X11 显示服务" });
        };
        let wins = list_windows(names);
        let picked = wins.iter().find(|v| v["id"].as_str() == Some(win_id) || (!win_title.is_empty() && v["title"].as_str().is_some_and(|t| t.contains(win_title)))).or_else(|| wins.first());
        let Some(target) = picked else {
            return json!({ "ok": false, "code": "TARGET_WINDOW_NOT_FOUND", "detail": "未找到目标应用窗口" });
        };
        if let Ok(w) = target["id"].as_str().unwrap_or("").parse::<Window>() {
            let _ = conn.set_input_focus(InputFocus::POINTER_ROOT, w, x11rb::CURRENT_TIME);
            let _ = conn.flush();
        }
        json!({ "ok": true, "matchedApp": target["appName"], "windowId": target["id"], "windowTitle": target["title"] })
    }

    pub fn list_displays() -> Vec<Value> {
        let Ok((conn, screen_num)) = x11rb::connect(None) else {
            return Vec::new();
        };
        let screen = &conn.setup().roots[screen_num];
        vec![json!({
            "index": 0,
            "id": 0,
            "name": "主显示器",
            "x": 0,
            "y": 0,
            "width": screen.width_in_pixels,
            "height": screen.height_in_pixels,
            "primary": true
        })]
    }

    pub fn click_window(names: &[String], win_id: &str, win_title: &str, nx: f64, ny: f64, button: &str) -> Value {
        let Ok((conn, screen_num)) = x11rb::connect(None) else {
            return json!({ "ok": false, "code": "UNSUPPORTED_PLATFORM", "detail": "未连接到 X11 显示服务" });
        };
        let screen = &conn.setup().roots[screen_num];
        let mut x = 0i32;
        let mut y = 0i32;
        let mut w = screen.width_in_pixels as i32;
        let mut h = screen.height_in_pixels as i32;
        let mut target = json!({ "id": "desktop", "title": "Desktop", "appName": "Desktop" });
        if win_id != "desktop" {
            let wins = list_windows(names);
            if let Some(p) = wins.iter().find(|v| v["id"].as_str() == Some(win_id) || (!win_title.is_empty() && v["title"].as_str().is_some_and(|t| t.contains(win_title)))).or_else(|| wins.first()) {
                let b = &p["bounds"];
                x = b["x"].as_i64().unwrap_or(0) as i32;
                y = b["y"].as_i64().unwrap_or(0) as i32;
                w = b["width"].as_i64().unwrap_or(w as i64) as i32;
                h = b["height"].as_i64().unwrap_or(h as i64) as i32;
                target = p.clone();
            }
        }
        let px = (x + ((w as f64) * nx) as i32).clamp(0, i16::MAX as i32) as i16;
        let py = (y + ((h as f64) * ny) as i32).clamp(0, i16::MAX as i32) as i16;
        let detail = if button.eq_ignore_ascii_case("right") { 3u8 } else if button.eq_ignore_ascii_case("middle") { 2u8 } else { 1u8 };
        let clicks = if button.eq_ignore_ascii_case("double") { 2 } else { 1 };
        let _ = conn.xtest_fake_input(x11rb::protocol::xproto::MOTION_NOTIFY_EVENT, 0, 0, screen.root, px, py, 0);
        for _ in 0..clicks {
            let _ = conn.xtest_fake_input(x11rb::protocol::xproto::BUTTON_PRESS_EVENT, detail, 0, screen.root, px, py, 0);
            let _ = conn.xtest_fake_input(x11rb::protocol::xproto::BUTTON_RELEASE_EVENT, detail, 0, screen.root, px, py, 0);
        }
        let _ = conn.flush();
        json!({ "ok": true, "matchedApp": target["appName"], "windowId": target["id"], "windowTitle": target["title"] })
    }

    pub fn mouse_event(kind: &str, nx: f64, ny: f64, button: &str) -> Value {
        let Ok((conn, screen_num)) = x11rb::connect(None) else {
            return json!({ "ok": false, "code": "UNSUPPORTED_PLATFORM", "detail": "未连接到 X11 显示服务" });
        };
        let screen = &conn.setup().roots[screen_num];
        let px = ((screen.width_in_pixels as f64) * nx).clamp(0.0, i16::MAX as f64) as i16;
        let py = ((screen.height_in_pixels as f64) * ny).clamp(0.0, i16::MAX as f64) as i16;
        let detail = if button.eq_ignore_ascii_case("right") { 3u8 } else if button.eq_ignore_ascii_case("middle") { 2u8 } else { 1u8 };
        let _ = conn.xtest_fake_input(x11rb::protocol::xproto::MOTION_NOTIFY_EVENT, 0, 0, screen.root, px, py, 0);
        if kind.eq_ignore_ascii_case("down") {
            let _ = conn.xtest_fake_input(x11rb::protocol::xproto::BUTTON_PRESS_EVENT, detail, 0, screen.root, px, py, 0);
        } else if kind.eq_ignore_ascii_case("up") {
            let _ = conn.xtest_fake_input(x11rb::protocol::xproto::BUTTON_RELEASE_EVENT, detail, 0, screen.root, px, py, 0);
        }
        let _ = conn.flush();
        json!({ "ok": true, "matchedApp": "Desktop", "windowId": "desktop", "windowTitle": "Desktop" })
    }

    pub fn clipboard_get() -> Value {
        for (bin, args) in [("wl-paste", ["-n"].as_slice()), ("xclip", ["-o", "-selection", "clipboard"].as_slice()), ("xsel", ["-ob"].as_slice())] {
            if let Ok(out) = std::process::Command::new(bin).args(args).output()
                && out.status.success()
            {
                let text: String = String::from_utf8_lossy(&out.stdout).chars().take(65536).collect();
                return json!({ "ok": true, "text": text });
            }
        }
        json!({ "ok": true, "text": "" })
    }

    pub fn clipboard_set(text: &str) -> Value {
        use std::io::Write;
        let truncated: String = text.chars().take(65536).collect();
        for (bin, args) in [("wl-copy", [].as_slice()), ("xclip", ["-i", "-selection", "clipboard"].as_slice()), ("xsel", ["-ib"].as_slice())] {
            if let Ok(mut child) = std::process::Command::new(bin)
                .args(args)
                .stdin(std::process::Stdio::piped())
                .spawn()
            {
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(truncated.as_bytes());
                }
                if let Ok(st) = child.wait()
                    && st.success()
                {
                    return json!({ "ok": true, "length": truncated.chars().count() });
                }
            }
        }
        json!({ "ok": false, "code": "CLIPBOARD_UNAVAILABLE", "detail": "Linux 剪贴板工具不可用（需安装 wl-copy/xclip/xsel）" })
    }

    pub fn scroll_window(names: &[String], win_id: &str, win_title: &str, nx: f64, ny: f64, dy: i32) -> Value {
        let Ok((conn, screen_num)) = x11rb::connect(None) else {
            return json!({ "ok": false, "code": "UNSUPPORTED_PLATFORM", "detail": "未连接到 X11 显示服务" });
        };
        let screen = &conn.setup().roots[screen_num];
        let _ = (names, win_id, win_title);
        let px = ((screen.width_in_pixels as f64) * nx) as i16;
        let py = ((screen.height_in_pixels as f64) * ny) as i16;
        let btn = if dy >= 0 { 4u8 } else { 5u8 };
        let _ = conn.xtest_fake_input(x11rb::protocol::xproto::MOTION_NOTIFY_EVENT, 0, 0, screen.root, px, py, 0);
        let _ = conn.xtest_fake_input(x11rb::protocol::xproto::BUTTON_PRESS_EVENT, btn, 0, screen.root, px, py, 0);
        let _ = conn.xtest_fake_input(x11rb::protocol::xproto::BUTTON_RELEASE_EVENT, btn, 0, screen.root, px, py, 0);
        let _ = conn.flush();
        json!({ "ok": true, "matchedApp": "Desktop", "windowId": "desktop", "windowTitle": "Desktop" })
    }
}

// ============================================================================
// Public Cross-Platform Facade
// ============================================================================
pub fn os_info() -> OsInfo {
    #[cfg(target_os = "macos")]
    {
        mac::os_info()
    }
    #[cfg(not(target_os = "macos"))]
    {
        OsInfo {
            major: 0,
            version: std::env::consts::OS.to_owned(),
            ax_granted: true,
            screen_granted: true,
            adhoc_signed: false,
        }
    }
}

pub fn open_privacy_settings(pane: &str, prompt: bool) -> bool {
    #[cfg(target_os = "macos")]
    {
        mac::open_privacy_settings(pane, prompt)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (pane, prompt);
        false
    }
}

pub fn list_displays() -> Vec<Value> {
    #[cfg(target_os = "macos")]
    {
        mac::list_displays()
    }
    #[cfg(windows)]
    {
        win::list_displays()
    }
    #[cfg(target_os = "linux")]
    {
        linux::list_displays()
    }
}

pub fn list_windows(names: &[String], bundles: &[String]) -> Vec<Value> {
    #[cfg(target_os = "macos")]
    {
        mac::list_windows(names, bundles)
    }
    #[cfg(windows)]
    {
        let _ = bundles;
        win::list_windows(names)
    }
    #[cfg(target_os = "linux")]
    {
        let _ = bundles;
        linux::list_windows(names)
    }
}

pub fn focus_window(names: &[String], bundles: &[String], win_id: &str, win_title: &str) -> Value {
    #[cfg(target_os = "macos")]
    {
        mac::focus_window(names, bundles, win_id, win_title)
    }
    #[cfg(windows)]
    {
        let _ = bundles;
        win::focus_window(names, win_id, win_title)
    }
    #[cfg(target_os = "linux")]
    {
        let _ = bundles;
        linux::focus_window(names, win_id, win_title)
    }
}

#[allow(clippy::too_many_arguments)]
pub fn capture_window(
    names: &[String],
    bundles: &[String],
    win_id: &str,
    win_title: &str,
    max_width: i32,
    quality: i32,
    desktop_only: bool,
    display_index: i32,
) -> Value {
    #[cfg(target_os = "macos")]
    {
        mac::capture_window(names, bundles, win_id, win_title, max_width, quality, desktop_only, display_index)
    }
    #[cfg(windows)]
    {
        let _ = bundles;
        win::capture_window(names, win_id, win_title, max_width, quality, desktop_only, display_index)
    }
    #[cfg(target_os = "linux")]
    {
        let _ = (bundles, display_index);
        linux::capture_window(names, win_id, win_title, max_width, quality, desktop_only)
    }
}

#[allow(clippy::too_many_arguments)]
pub fn click_window(
    names: &[String],
    bundles: &[String],
    win_id: &str,
    win_title: &str,
    nx: f64,
    ny: f64,
    button: &str,
    focus_first: bool,
    display_index: i32,
) -> Value {
    #[cfg(target_os = "macos")]
    {
        mac::click_window(names, bundles, win_id, win_title, nx, ny, button, focus_first, display_index)
    }
    #[cfg(windows)]
    {
        let _ = bundles;
        win::click_window(names, win_id, win_title, nx, ny, button, focus_first, display_index)
    }
    #[cfg(target_os = "linux")]
    {
        let _ = (bundles, focus_first, display_index);
        linux::click_window(names, win_id, win_title, nx, ny, button)
    }
}

pub fn mouse_event(display_index: i32, kind: &str, nx: f64, ny: f64, button: &str) -> Value {
    #[cfg(target_os = "macos")]
    {
        mac::mouse_event(display_index, kind, nx, ny, button)
    }
    #[cfg(windows)]
    {
        win::mouse_event(display_index, kind, nx, ny, button)
    }
    #[cfg(target_os = "linux")]
    {
        let _ = display_index;
        linux::mouse_event(kind, nx, ny, button)
    }
}

pub fn clipboard_get() -> Value {
    #[cfg(target_os = "macos")]
    {
        mac::clipboard_get()
    }
    #[cfg(windows)]
    {
        win::clipboard_get()
    }
    #[cfg(target_os = "linux")]
    {
        linux::clipboard_get()
    }
}

pub fn clipboard_set(text: &str) -> Value {
    #[cfg(target_os = "macos")]
    {
        mac::clipboard_set(text)
    }
    #[cfg(windows)]
    {
        win::clipboard_set(text)
    }
    #[cfg(target_os = "linux")]
    {
        linux::clipboard_set(text)
    }
}

#[allow(clippy::too_many_arguments)]
pub fn scroll_window(
    names: &[String],
    bundles: &[String],
    win_id: &str,
    win_title: &str,
    nx: f64,
    ny: f64,
    dx: i32,
    dy: i32,
    display_index: i32,
) -> Value {
    #[cfg(target_os = "macos")]
    {
        mac::scroll_window(names, bundles, win_id, win_title, nx, ny, dx, dy, display_index)
    }
    #[cfg(windows)]
    {
        let _ = (bundles, dx);
        win::scroll_window(names, win_id, win_title, nx, ny, dy, display_index)
    }
    #[cfg(target_os = "linux")]
    {
        let _ = (bundles, dx, display_index);
        linux::scroll_window(names, win_id, win_title, nx, ny, dy)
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
        mac::send_window(names, bundles, win_id, win_title, mode, text, auto_submit, click_anchor, ax, ay)
    }
    #[cfg(windows)]
    {
        let _ = bundles;
        win::send_window(names, win_id, win_title, mode, text, auto_submit, click_anchor, ax, ay)
    }
    #[cfg(target_os = "linux")]
    {
        let _ = (names, bundles, win_id, win_title, mode, text, auto_submit, click_anchor, ax, ay);
        json!({ "ok": false, "code": "UNSUPPORTED_PLATFORM", "detail": "Linux 窗口键入请使用「远程终端」或「Agent 对话」模式" })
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
        mac::gui_inject(names, bundles, text, key_mode, auto_submit)
    }
    #[cfg(windows)]
    {
        let _ = bundles;
        win::gui_inject(names, text, key_mode, auto_submit)
    }
    #[cfg(target_os = "linux")]
    {
        let _ = (names, bundles, text, key_mode, auto_submit);
        json!({ "ok": false, "code": "UNSUPPORTED_PLATFORM", "detail": "Linux 请使用「Agent 对话」或「远程终端」模式，无需 GUI 注入" })
    }
}

pub fn inspect_dialogs(names: &[String], bundles: &[String]) -> Vec<Value> {
    #[cfg(target_os = "macos")]
    {
        mac::inspect_dialogs(names, bundles)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (names, bundles);
        Vec::new()
    }
}

pub fn click_dialog(names: &[String], bundles: &[String], button: &str, dialog_title: &str) -> Value {
    #[cfg(target_os = "macos")]
    {
        mac::click_dialog(names, bundles, button, dialog_title)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (names, bundles, button, dialog_title);
        json!({ "ok": false, "code": "UNSUPPORTED_PLATFORM", "detail": "当前系统暂不支持远程弹窗点击" })
    }
}

pub fn stop_capture_session() {
    #[cfg(target_os = "macos")]
    {
        mac::stop_capture_session();
    }
}
