//! Shared JSON-RPC 2.0 stdio transport for MAPS v4 native sub-app sidecars.

pub mod proxy_detect;
pub mod sys_apps;

use serde_json::{Value, json};
use std::fs;
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone)]
pub struct RpcErr {
    pub code: String,
    pub message: String,
}

impl RpcErr {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

#[derive(Clone)]
pub struct RpcContext {
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
}

impl RpcContext {
    pub fn new(writer: Box<dyn Write + Send>) -> Self {
        Self {
            writer: Arc::new(Mutex::new(writer)),
        }
    }

    pub fn notify(&self, event: &str, payload: Value) {
        let frame = json!({
            "jsonrpc": "2.0",
            "method": event,
            "params": payload,
        });
        self.write_frame(&frame);
    }

    fn write_frame(&self, frame: &Value) {
        if let Ok(line) = serde_json::to_string(frame)
            && let Ok(mut guard) = self.writer.lock()
        {
            let _ = writeln!(guard, "{line}");
            let _ = guard.flush();
        }
    }
}

pub trait SidecarHandler: Send + Sync {
    fn handle(&self, ctx: &RpcContext, method: &str, params: Value) -> Result<Value, RpcErr>;
    fn on_shutdown(&self) {}
}

pub fn serve_stdio<H: SidecarHandler>(handler: H) {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let ctx = RpcContext::new(Box::new(stdout));
    serve_streams(BufReader::new(stdin.lock()), &ctx, &handler);
}

pub fn serve_streams<R: BufRead, H: SidecarHandler>(
    mut reader: R,
    ctx: &RpcContext,
    handler: &H,
) {
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let Ok(req) = serde_json::from_str::<Value>(trimmed) else {
                    continue;
                };
                let id = req.get("id").cloned();
                let method = req
                    .get("method")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_owned();
                let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

                if method == "sidecar.shutdown" {
                    handler.on_shutdown();
                    if let Some(req_id) = id
                        && !req_id.is_null()
                    {
                        ctx.write_frame(&json!({
                            "jsonrpc": "2.0",
                            "id": req_id,
                            "result": { "ok": true }
                        }));
                    }
                    break;
                }

                if method == "sidecar.ping" {
                    if let Some(req_id) = id
                        && !req_id.is_null()
                    {
                        ctx.write_frame(&json!({
                            "jsonrpc": "2.0",
                            "id": req_id,
                            "result": { "ok": true, "pong": true }
                        }));
                    }
                    continue;
                }

                let outcome = handler.handle(ctx, &method, params);
                if let Some(req_id) = id
                    && !req_id.is_null()
                {
                    match outcome {
                        Ok(result) => ctx.write_frame(&json!({
                            "jsonrpc": "2.0",
                            "id": req_id,
                            "result": result,
                        })),
                        Err(err) => ctx.write_frame(&json!({
                            "jsonrpc": "2.0",
                            "id": req_id,
                            "error": {
                                "code": -32000,
                                "message": err.message,
                                "data": { "errorCode": err.code }
                            }
                        })),
                    }
                }
            }
            Err(_) => break,
        }
    }
    handler.on_shutdown();
}

/// Convert `file://` URLs or raw local file paths into OS paths.
pub fn normalize_local_path(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("file://") {
        let decoded = percent_decode(rest);
        #[cfg(windows)]
        {
            // file:///C:/foo -> C:/foo
            let stripped = decoded.strip_prefix('/').unwrap_or(&decoded);
            return stripped.to_owned();
        }
        #[cfg(not(windows))]
        {
            if let Some(local) = decoded.strip_prefix("localhost/") {
                return format!("/{local}");
            }
            return decoded;
        }
    }
    trimmed.to_owned()
}

pub fn local_path_to_file_url(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('\\', "/");
    let mut encoded = String::with_capacity(raw.len() + 16);
    for b in raw.as_bytes() {
        match *b {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'~'
            | b'/'
            | b':' => encoded.push(*b as char),
            other => encoded.push_str(&format!("%{other:02X}")),
        }
    }
    if encoded.starts_with('/') {
        format!("file://{encoded}")
    } else {
        format!("file:///{encoded}")
    }
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| input.to_owned())
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Find an executable on PATH or common platform install directories.
pub fn find_binary(name: &str, extra_dirs: &[&str]) -> Option<PathBuf> {
    #[cfg(windows)]
    let exe_name = if name.to_ascii_lowercase().ends_with(".exe") {
        name.to_owned()
    } else {
        format!("{name}.exe")
    };
    #[cfg(not(windows))]
    let exe_name = name.to_owned();

    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let cand = dir.join(&exe_name);
            if is_exec(&cand) {
                return Some(fs::canonicalize(&cand).unwrap_or(cand));
            }
        }
    }
    for dir in extra_dirs {
        let cand = Path::new(dir).join(&exe_name);
        if is_exec(&cand) {
            return Some(fs::canonicalize(&cand).unwrap_or(cand));
        }
    }
    None
}

fn is_exec(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        (meta.permissions().mode() & 0o111) != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

pub fn hide_console_window(cmd: &mut Command) {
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

pub fn app_data_dir(fallback_subdir: &str) -> PathBuf {
    if let Ok(raw) = std::env::var("MIPO_APP_DATA_DIR")
        && !raw.trim().is_empty()
    {
        let p = PathBuf::from(raw.trim());
        let _ = fs::create_dir_all(&p);
        return p;
    }
    let p = std::env::temp_dir().join(fallback_subdir);
    let _ = fs::create_dir_all(&p);
    p
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn format_iso_utc(epoch_ms: i64, include_ms: bool) -> String {
    let secs = epoch_ms.div_euclid(1000);
    let ms = epoch_ms.rem_euclid(1000);
    let days = secs.div_euclid(86_400);
    let sec_of_day = secs.rem_euclid(86_400);
    let hour = sec_of_day / 3600;
    let minute = (sec_of_day % 3600) / 60;
    let second = sec_of_day % 60;

    // Howard Hinnant civil_from_days
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    if include_ms {
        format!("{year:04}-{m:02}-{d:02}T{hour:02}:{minute:02}:{second:02}.{ms:03}Z")
    } else {
        format!("{year:04}-{m:02}-{d:02}T{hour:02}:{minute:02}:{second:02}Z")
    }
}

pub fn now_iso_utc() -> String {
    format_iso_utc(now_ms(), false)
}

pub fn now_iso_utc_ms() -> String {
    format_iso_utc(now_ms(), true)
}
