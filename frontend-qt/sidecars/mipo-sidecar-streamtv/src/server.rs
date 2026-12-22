//! Authenticated loopback HTTP/1.1 server for the HTML5 video + 60fps Canvas Danmu player,
//! full multi-GB `206 Partial Content` Range streaming of local media files, and a CORS-free
//! HLS (`.m3u8`) rewriting proxy for WebView2 / WKWebView / WebKitGTK playback.

use crate::danmu::{DanmuComment, apply_danmu_settings};
use crate::state::StreamTvState;
use mipo_sidecar_rpc::proxy_detect;
use serde_json::{Value, json};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

#[derive(Clone)]
pub struct PlayerServer {
    pub base_url: String,
    pub token: String,
    shared: Arc<Mutex<PlayerShared>>,
}

#[derive(Default)]
pub struct PlayerShared {
    pub active_item_id: String,
    pub active_title: String,
    pub active_stream_url: String,
    pub active_is_local: bool,
    pub resume_sec: f64,
    pub use_proxy: bool,
    pub allowed_local_roots: Vec<PathBuf>,
    pub danmu: Vec<DanmuComment>,
    pub state_snapshot: StreamTvState,
}

impl PlayerServer {
    pub fn start() -> Result<Self, String> {
        let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
        let addr = listener.local_addr().map_err(|e| e.to_string())?;
        let token = uuid::Uuid::new_v4().to_string();
        let shared = Arc::new(Mutex::new(PlayerShared::default()));

        let srv = Self {
            base_url: format!("http://{addr}"),
            token: token.clone(),
            shared: Arc::clone(&shared),
        };

        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let tok = token.clone();
                let st = Arc::clone(&shared);
                thread::spawn(move || {
                    let _ = handle_client(stream, &tok, &st);
                });
            }
        });

        Ok(srv)
    }

    pub fn update_now_playing(
        &self,
        item_id: &str,
        title: &str,
        stream_url: &str,
        resume_sec: f64,
        use_proxy: bool,
        allowed_roots: Vec<PathBuf>,
        state: &StreamTvState,
    ) {
        if let Ok(mut g) = self.shared.lock() {
            g.active_item_id = item_id.to_string();
            g.active_title = title.to_string();
            g.active_stream_url = stream_url.to_string();
            g.active_is_local = Path::new(stream_url).is_file();
            g.resume_sec = resume_sec;
            g.use_proxy = use_proxy;
            g.allowed_local_roots = allowed_roots;
            g.state_snapshot = state.clone();
        }
    }

    /// Updates ONLY Danmu & player state snapshot without touching active playback URL/title.
    pub fn update_danmu_settings(&self, state: &StreamTvState) {
        if let Ok(mut g) = self.shared.lock() {
            g.state_snapshot = state.clone();
            g.use_proxy = state.use_stream_proxy;
        }
    }

    pub fn replace_danmu(&self, items: Vec<DanmuComment>, state: &StreamTvState) {
        if let Ok(mut g) = self.shared.lock() {
            g.danmu = items;
            g.state_snapshot = state.clone();
        }
    }

    pub fn push_live_danmu(&self, item: DanmuComment) {
        if let Ok(mut g) = self.shared.lock() {
            g.danmu.push(item);
        }
    }

    pub fn player_url(&self) -> String {
        format!("{}/player?token={}", self.base_url, self.token)
    }
}

fn handle_client(
    mut stream: TcpStream,
    token: &str,
    shared: &Arc<Mutex<PlayerShared>>,
) -> Result<(), String> {
    let mut buf = [0u8; 8192];
    let n = stream.read(&mut buf).map_err(|e| e.to_string())?;
    if n == 0 {
        return Ok(());
    }
    let req_str = String::from_utf8_lossy(&buf[..n]);
    let mut lines = req_str.lines();
    let first_line = lines.next().unwrap_or("");
    let mut first_parts = first_line.split_whitespace();
    let method = first_parts.next().unwrap_or("GET");
    let full_path = first_parts.next().unwrap_or("/");

    let mut range_header = None;
    let mut content_len = 0usize;
    let mut auth_header = String::new();
    for line in lines {
        if line.is_empty() {
            break;
        }
        let lower = line.to_ascii_lowercase();
        if let Some(val) = lower.strip_prefix("range:") {
            range_header = Some(val.trim().to_string());
        } else if let Some(val) = lower.strip_prefix("content-length:") {
            content_len = val.trim().parse().unwrap_or(0);
        } else if lower.starts_with("x-mipo-token:") {
            auth_header = line.split(':').nth(1).unwrap_or("").trim().to_string();
        }
    }

    let (path_only, query) = full_path.split_once('?').unwrap_or((full_path, ""));
    let q_token = query_param(query, "token").unwrap_or_default();
    if q_token != token && auth_header != token {
        return write_response(&mut stream, "401 Unauthorized", "text/plain", b"Unauthorized");
    }

    match (method, path_only) {
        ("OPTIONS", _) => write_cors_preflight(&mut stream),
        ("GET", "/player") => {
            let html = render_player_html(token, shared);
            write_response(&mut stream, "200 OK", "text/html; charset=utf-8", html.as_bytes())
        }
        ("GET", "/api/danmu") => {
            let payload = if let Ok(g) = shared.lock() {
                let filtered = apply_danmu_settings(g.danmu.clone(), &g.state_snapshot.danmu_settings);
                json!({
                    "ok": true,
                    "settings": g.state_snapshot.danmu_settings,
                    "comments": filtered,
                })
            } else {
                json!({ "ok": false, "comments": [] })
            };
            let bytes = serde_json::to_vec(&payload).unwrap_or_default();
            write_response(&mut stream, "200 OK", "application/json", &bytes)
        }
        ("POST", "/api/danmu") => {
            let body_bytes = read_post_body(&req_str, &mut stream, content_len);
            if let Ok(v) = serde_json::from_slice::<Value>(&body_bytes)
                && let Some(txt) = v.get("text").and_then(Value::as_str)
                && !txt.trim().is_empty()
            {
                let comment = DanmuComment {
                    time_sec: v.get("timeSec").and_then(Value::as_f64).unwrap_or(0.0),
                    mode: 1,
                    color: v.get("color").and_then(Value::as_str).unwrap_or("#FFFFFF").to_string(),
                    text: txt.trim().to_string(),
                };
                if let Ok(mut g) = shared.lock() {
                    g.danmu.push(comment);
                }
            }
            write_response(&mut stream, "200 OK", "application/json", br#"{"ok":true}"#)
        }
        ("POST", "/api/progress") => {
            let body_bytes = read_post_body(&req_str, &mut stream, content_len);
            if let Ok(v) = serde_json::from_slice::<Value>(&body_bytes)
                && let Some(pos) = v.get("positionSec").and_then(Value::as_f64)
                && let Ok(mut g) = shared.lock()
            {
                g.resume_sec = pos;
                let cur_id = g.active_item_id.clone();
                if let Some(h) = g.state_snapshot.history.iter_mut().find(|h| h.item_id == cur_id) {
                    h.position_sec = pos;
                    if let Some(dur) = v.get("durationSec").and_then(Value::as_f64) {
                        h.duration_sec = dur;
                    }
                }
            }
            write_response(&mut stream, "200 OK", "application/json", br#"{"ok":true}"#)
        }
        ("GET", "/media") => serve_local_media(&mut stream, shared, range_header.as_deref(), false),
        ("HEAD", "/media") => serve_local_media(&mut stream, shared, range_header.as_deref(), true),
        ("GET", "/proxy") => {
            let target_url = query_param(query, "url").unwrap_or_default();
            serve_proxied_media(&mut stream, token, &target_url, range_header.as_deref())
        }
        _ => write_response(&mut stream, "404 Not Found", "text/plain", b"Not Found"),
    }
}

fn read_post_body(req_str: &str, stream: &mut TcpStream, content_len: usize) -> Vec<u8> {
    let body_str = req_str.split("\r\n\r\n").nth(1).unwrap_or("");
    let mut body_bytes = body_str.as_bytes().to_vec();
    while body_bytes.len() < content_len && body_bytes.len() < 8192 {
        let mut extra = [0u8; 1024];
        match stream.read(&mut extra) {
            Ok(0) | Err(_) => break,
            Ok(k) => body_bytes.extend_from_slice(&extra[..k]),
        }
    }
    body_bytes
}

fn query_param(query: &str, key: &str) -> Option<String> {
    let prefix = format!("{key}=");
    query
        .split('&')
        .find_map(|kv| kv.strip_prefix(&prefix))
        .map(percent_decode)
}

fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(b) = u8::from_str_radix(hex, 16)
        {
            out.push(b);
            i += 3;
            continue;
        }
        if bytes[i] == b'+' {
            out.push(b' ');
        } else {
            out.push(bytes[i]);
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn percent_encode(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for &b in raw.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn resolve_relative_url(base_url: &str, rel: &str) -> String {
    let r = rel.trim();
    if r.starts_with("http://") || r.starts_with("https://") {
        return r.to_string();
    }
    if r.starts_with("//") {
        let scheme = base_url.split("://").next().unwrap_or("https");
        return format!("{scheme}:{r}");
    }
    let Some((scheme, rest)) = base_url.split_once("://") else {
        return r.to_string();
    };
    let host_end = rest.find('/').unwrap_or(rest.len());
    let origin = format!("{scheme}://{}", &rest[..host_end]);
    if r.starts_with('/') {
        return format!("{origin}{r}");
    }
    let base_no_q = base_url.split('?').next().unwrap_or(base_url);
    let dir = match base_no_q.rfind('/') {
        Some(pos) if pos > origin.len() => &base_no_q[..=pos],
        _ => return format!("{origin}/{r}"),
    };
    format!("{dir}{r}")
}

/// Rewrites relative/absolute `.m3u8` URIs through the loopback CORS-free `/proxy` endpoint.
pub fn rewrite_m3u8_playlist(base_url: &str, body: &str, token: &str) -> String {
    let mut out = String::with_capacity(body.len() + 256);
    for line in body.lines() {
        let t = line.trim();
        if t.is_empty() {
            out.push('\n');
            continue;
        }
        if t.starts_with('#') {
            if let Some(pos) = t.find("URI=\"") {
                let start = pos + 5;
                if let Some(end_rel) = t[start..].find('"') {
                    let uri = &t[start..start + end_rel];
                    let abs = resolve_relative_url(base_url, uri);
                    let proxied = format!("/proxy?token={token}&url={}", percent_encode(&abs));
                    out.push_str(&t[..start]);
                    out.push_str(&proxied);
                    out.push_str(&t[start + end_rel..]);
                    out.push('\n');
                    continue;
                }
            }
            out.push_str(line);
            out.push('\n');
            continue;
        }
        let abs = resolve_relative_url(base_url, t);
        out.push_str(&format!("/proxy?token={token}&url={}\n", percent_encode(&abs)));
    }
    out
}

fn serve_proxied_media(
    stream: &mut TcpStream,
    token: &str,
    target_url: &str,
    range_hdr: Option<&str>,
) -> Result<(), String> {
    let clean = target_url.trim();
    if !(clean.starts_with("http://") || clean.starts_with("https://")) {
        return write_response(stream, "400 Bad Request", "text/plain", b"Invalid target URL");
    }
    let is_loopback = clean.starts_with("http://127.0.0.1")
        || clean.starts_with("http://localhost")
        || clean.starts_with("http://[::1]");
    let mut b = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(30))
        .user_agent("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 MIPO-StreamTV/1.0");
    if is_loopback {
        b = b.no_proxy();
    } else {
        let st = proxy_detect::detect_local_proxy_status("127.0.0.1", 7897);
        if let Some(proxy_url) = st.get("httpProxy").and_then(Value::as_str)
            && !proxy_url.is_empty()
            && let Ok(p) = reqwest::Proxy::all(proxy_url)
        {
            b = b.proxy(p);
        }
    }
    let client = b.build().map_err(|e| e.to_string())?;
    let mut req = client.get(clean);
    if let Some(rh) = range_hdr {
        req = req.header("Range", rh);
    }
    let mut resp = req.send().map_err(|e| e.to_string())?;
    let status_code = resp.status();
    if !status_code.is_success() && status_code.as_u16() != 206 {
        return write_response(stream, "502 Bad Gateway", "text/plain", b"Upstream stream error");
    }
    let ctype = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("application/octet-stream")
        .to_string();
    let final_url = resp.url().to_string();
    let is_m3u8 = final_url.to_ascii_lowercase().contains(".m3u8")
        || ctype.to_ascii_lowercase().contains("mpegurl");

    if is_m3u8 {
        let raw = resp.text().map_err(|e| e.to_string())?;
        let rewritten = rewrite_m3u8_playlist(&final_url, &raw, token);
        return write_response(
            stream,
            "200 OK",
            "application/vnd.apple.mpegurl; charset=utf-8",
            rewritten.as_bytes(),
        );
    }

    let status_line = if status_code.as_u16() == 206 {
        "206 Partial Content"
    } else {
        "200 OK"
    };
    let mut hdr = format!(
        "HTTP/1.1 {status_line}\r\nContent-Type: {ctype}\r\nAccess-Control-Allow-Origin: *\r\n"
    );
    if let Some(cl) = resp.content_length() {
        hdr.push_str(&format!("Content-Length: {cl}\r\n"));
    }
    if let Some(cr) = resp.headers().get("content-range").and_then(|v| v.to_str().ok()) {
        hdr.push_str(&format!("Content-Range: {cr}\r\n"));
    }
    hdr.push_str("Connection: close\r\n\r\n");
    stream.write_all(hdr.as_bytes()).map_err(|e| e.to_string())?;

    let mut chunk = [0u8; 64 * 1024];
    loop {
        let n = resp.read(&mut chunk).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        stream.write_all(&chunk[..n]).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn serve_local_media(
    stream: &mut TcpStream,
    shared: &Arc<Mutex<PlayerShared>>,
    range_hdr: Option<&str>,
    head_only: bool,
) -> Result<(), String> {
    let (file_path, allowed_roots) = {
        let g = shared.lock().map_err(|_| "Lock error".to_string())?;
        (PathBuf::from(&g.active_stream_url), g.allowed_local_roots.clone())
    };
    let Ok(canon) = fs::canonicalize(&file_path) else {
        return write_response(stream, "404 Not Found", "text/plain", b"Media file missing");
    };
    if !allowed_roots
        .iter()
        .filter_map(|r| fs::canonicalize(r).ok())
        .any(|r| canon.starts_with(&r))
    {
        return write_response(stream, "403 Forbidden", "text/plain", b"Media outside configured folder");
    }

    let mime = match canon
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "mov" => "video/quicktime",
        "m3u8" => "application/vnd.apple.mpegurl",
        "ts" => "video/mp2t",
        _ => "video/mp4",
    };

    let mut f = File::open(&canon).map_err(|e| e.to_string())?;
    let total = f.metadata().map_err(|e| e.to_string())?.len();
    if total == 0 {
        return write_response(stream, "200 OK", mime, b"");
    }

    let (start, end, is_partial) = if let Some(rh) = range_hdr
        && let Some(spec) = rh.strip_prefix("bytes=")
    {
        let (s_str, e_str) = spec.split_once('-').unwrap_or((spec, ""));
        let start = s_str.trim().parse::<u64>().unwrap_or(0).min(total - 1);
        let parsed_end = e_str
            .trim()
            .parse::<u64>()
            .ok()
            .unwrap_or(total - 1);
        let end = parsed_end.min(total - 1).max(start);
        (start, end, true)
    } else {
        (0, total - 1, false)
    };

    let remaining_len = end - start + 1;
    let status_line = if is_partial { "206 Partial Content" } else { "200 OK" };
    let header = if is_partial {
        format!(
            "HTTP/1.1 {status_line}\r\nContent-Type: {mime}\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {start}-{end}/{total}\r\nContent-Length: {remaining_len}\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n"
        )
    } else {
        format!(
            "HTTP/1.1 {status_line}\r\nContent-Type: {mime}\r\nAccept-Ranges: bytes\r\nContent-Length: {remaining_len}\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n"
        )
    };
    stream.write_all(header.as_bytes()).map_err(|e| e.to_string())?;
    if head_only {
        return Ok(());
    }

    f.seek(SeekFrom::Start(start)).map_err(|e| e.to_string())?;
    let mut left = remaining_len;
    let mut chunk = [0u8; 64 * 1024];
    while left > 0 {
        let to_read = (left as usize).min(chunk.len());
        let n = f.read(&mut chunk[..to_read]).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        stream.write_all(&chunk[..n]).map_err(|e| e.to_string())?;
        left -= n as u64;
    }
    Ok(())
}

fn write_cors_preflight(stream: &mut TcpStream) -> Result<(), String> {
    let hdr = "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, POST, HEAD, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type, Range, X-Mipo-Token\r\nConnection: close\r\n\r\n";
    stream.write_all(hdr.as_bytes()).map_err(|e| e.to_string())
}

fn write_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
) -> Result<(), String> {
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes()).map_err(|e| e.to_string())?;
    stream.write_all(body).map_err(|e| e.to_string())?;
    Ok(())
}

fn render_player_html(token: &str, shared: &Arc<Mutex<PlayerShared>>) -> String {
    let (title, raw_src, is_local, use_proxy, resume_sec) = if let Ok(g) = shared.lock() {
        (
            g.active_title.clone(),
            g.active_stream_url.clone(),
            g.active_is_local,
            g.use_proxy,
            g.resume_sec,
        )
    } else {
        (String::new(), String::new(), false, false, 0.0)
    };
    let direct_url = if is_local {
        format!("/media?token={token}&t={}", mipo_sidecar_rpc::now_ms())
    } else {
        raw_src.clone()
    };
    let proxy_url = if is_local {
        direct_url.clone()
    } else if raw_src.is_empty() {
        String::new()
    } else {
        format!("/proxy?token={token}&url={}", percent_encode(&raw_src))
    };
    let initial_url = if use_proxy && !proxy_url.is_empty() {
        proxy_url.clone()
    } else {
        direct_url.clone()
    };
    let esc_title = title.replace('<', "&lt;").replace('>', "&gt;");
    let esc_init = initial_url.replace('"', "&quot;");
    let esc_direct = direct_url.replace('"', "&quot;");
    let esc_proxy = proxy_url.replace('"', "&quot;");

    let tpl = r##"<!doctype html>
<html>
<head>
<meta charset="utf-8" />
<title>MIPO StreamTV Player</title>
<style>
  html, body { margin:0; padding:0; width:100%; height:100%; background:#06080f; color:#f3f6fe; font-family: -apple-system, BlinkMacSystemFont, sans-serif; overflow:hidden; }
  #wrap { position:relative; width:100%; height:100%; display:flex; align-items:center; justify-content:center; }
  video { width:100%; height:100%; background:#000; object-fit:contain; }
  canvas { position:absolute; top:0; left:0; width:100%; height:100%; pointer-events:none; }
  #hud { position:absolute; top:12px; left:16px; padding:6px 12px; background:rgba(10,14,28,0.68); border-radius:8px; font-size:13px; display:flex; align-items:center; gap:10px; backdrop-filter: blur(8px); }
  #speedSelect { background:#111936; color:#f3f6fe; border:1px solid #2b3b6b; border-radius:6px; padding:2px 6px; font-size:12px; }
  #statusPill { font-size:11px; color:#93c5fd; }
</style>
</head>
<body>
<div id="wrap">
  <video id="vid" controls autoplay playsinline crossorigin="anonymous"></video>
  <canvas id="danmu"></canvas>
  <div id="hud">
    <span id="titleText">__TITLE__</span>
    <select id="speedSelect" title="Playback Speed">
      <option value="0.75">0.75x</option>
      <option value="1" selected>1.0x</option>
      <option value="1.25">1.25x</option>
      <option value="1.5">1.5x</option>
      <option value="2">2.0x</option>
    </select>
    <span id="statusPill"></span>
  </div>
</div>
<script>
const TOKEN = "__TOKEN__";
const DIRECT_URL = "__DIRECT__";
const PROXY_URL = "__PROXY__";
const RESUME_SEC = __RESUME__;
let activeSrc = "__INIT__";
let triedFallback = false;

const video = document.getElementById("vid");
const canvas = document.getElementById("danmu");
const ctx = canvas.getContext("2d");
const speedSelect = document.getElementById("speedSelect");
const statusPill = document.getElementById("statusPill");

let comments = [];
let settings = { enabled: true, fontSize: 22, opacity: 0.88, speedSec: 8.5, displayArea: 0.75 };
let activeTracks = [];
let spawnedKeys = new Set();
let hlsInstance = null;

function setSource(url) {
  if (!url) return;
  activeSrc = url;
  const isM3u8 = url.toLowerCase().includes(".m3u8") || url.toLowerCase().includes("/proxy?");
  const canNativeHls = video.canPlayType("application/vnd.apple.mpegurl") !== "";
  if (isM3u8 && !canNativeHls && window.Hls && window.Hls.isSupported()) {
    if (hlsInstance) { hlsInstance.destroy(); hlsInstance = null; }
    hlsInstance = new window.Hls();
    hlsInstance.loadSource(url);
    hlsInstance.attachMedia(video);
  } else {
    video.src = url;
  }
}

if (activeSrc.toLowerCase().includes(".m3u8") && video.canPlayType("application/vnd.apple.mpegurl") === "") {
  const s = document.createElement("script");
  s.src = "https://cdn.jsdelivr.net/npm/hls.js@1/dist/hls.min.js";
  s.onload = () => setSource(activeSrc);
  s.onerror = () => setSource(activeSrc);
  document.head.appendChild(s);
} else {
  setSource(activeSrc);
}

video.addEventListener("loadedmetadata", () => {
  if (RESUME_SEC > 3 && video.duration && RESUME_SEC < video.duration - 3) {
    video.currentTime = RESUME_SEC;
    statusPill.textContent = "Resumed";
    setTimeout(() => { statusPill.textContent = ""; }, 2500);
  }
});

video.addEventListener("error", () => {
  if (!triedFallback && PROXY_URL && activeSrc === DIRECT_URL && PROXY_URL !== DIRECT_URL) {
    triedFallback = true;
    statusPill.textContent = "Switching via CORS proxy...";
    setSource(PROXY_URL);
  }
});

speedSelect.addEventListener("change", () => {
  video.playbackRate = Number(speedSelect.value || 1);
});

window.addEventListener("keydown", (e) => {
  if (["INPUT", "TEXTAREA", "SELECT"].includes(document.activeElement && document.activeElement.tagName)) return;
  if (e.code === "Space") { e.preventDefault(); if (video.paused) video.play(); else video.pause(); }
  else if (e.code === "ArrowRight") { video.currentTime = Math.min(video.duration || 1e9, video.currentTime + 5); }
  else if (e.code === "ArrowLeft") { video.currentTime = Math.max(0, video.currentTime - 5); }
  else if (e.code === "ArrowUp") { e.preventDefault(); video.volume = Math.min(1, video.volume + 0.1); }
  else if (e.code === "ArrowDown") { e.preventDefault(); video.volume = Math.max(0, video.volume - 0.1); }
  else if (e.key === "f" || e.key === "F") { if (document.fullscreenElement) document.exitFullscreen(); else document.getElementById("wrap").requestFullscreen(); }
  else if (e.key === "d" || e.key === "D") { settings.enabled = !settings.enabled; }
});

setInterval(() => {
  if (!video.paused && video.currentTime > 1) {
    fetch("/api/progress?token=" + encodeURIComponent(TOKEN), {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ positionSec: video.currentTime, durationSec: video.duration || 0 })
    }).catch(() => {});
  }
}, 5000);

function resizeCanvas() {
  canvas.width = canvas.clientWidth || 1280;
  canvas.height = canvas.clientHeight || 720;
}
window.addEventListener("resize", resizeCanvas);
resizeCanvas();

async function refreshDanmu() {
  try {
    const r = await fetch("/api/danmu?token=" + encodeURIComponent(TOKEN));
    const j = await r.json();
    if (j && j.ok) {
      comments = j.comments || [];
      if (j.settings) settings = j.settings;
    }
  } catch (_) {}
}
refreshDanmu();
setInterval(refreshDanmu, 2000);

function tick() {
  ctx.clearRect(0, 0, canvas.width, canvas.height);
  if (settings.enabled && comments.length > 0) {
    const cur = video.currentTime || 0;
    const maxY = Math.max(80, canvas.height * (settings.displayArea || 0.75));
    const fs = settings.fontSize || 22;
    comments.forEach((c, idx) => {
      const k = idx + ":" + c.text;
      if (!spawnedKeys.has(k) && (Math.abs((c.timeSec || 0) - cur) < 0.8 || (c.timeSec || 0) === 0)) {
        spawnedKeys.add(k);
        const lane = idx % Math.max(1, Math.floor(maxY / (fs + 10)));
        activeTracks.push({
          text: c.text,
          color: c.color || "#FFFFFF",
          x: canvas.width + 20,
          y: 28 + lane * (fs + 10),
          speed: (canvas.width + 300) / ((settings.speedSec || 8.5) * 60),
          alpha: settings.opacity || 0.88
        });
      }
    });
    ctx.font = "600 " + fs + "px sans-serif";
    ctx.shadowColor = "rgba(0,0,0,0.8)";
    ctx.shadowBlur = 4;
    activeTracks = activeTracks.filter(t => t.x > -600);
    for (const t of activeTracks) {
      ctx.globalAlpha = t.alpha;
      ctx.fillStyle = t.color;
      ctx.fillText(t.text, t.x, t.y);
      t.x -= t.speed;
    }
    ctx.globalAlpha = 1.0;
  }
  requestAnimationFrame(tick);
}
requestAnimationFrame(tick);
</script>
</body>
</html>"##;
    tpl.replace("__INIT__", &esc_init)
        .replace("__DIRECT__", &esc_direct)
        .replace("__PROXY__", &esc_proxy)
        .replace("__RESUME__", &format!("{resume_sec:.2}"))
        .replace("__TITLE__", &esc_title)
        .replace("__TOKEN__", token)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::MediaSource;

    #[test]
    fn range_streaming_full_200_and_danmu_api_work_and_block_outside_paths() {
        let srv = PlayerServer::start().unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let vid = tmp.path().join("sample.mp4");
        fs::write(&vid, b"0123456789ABCDEF").unwrap();

        let mut st = StreamTvState::default();
        st.sources.push(MediaSource {
            id: "s1".into(),
            name: "Local".into(),
            kind: "local_dir".into(),
            uri_or_path: tmp.path().to_string_lossy().into_owned(),
            enabled: true,
            item_count: 1,
            last_synced_ms: 0,
            last_error: String::new(),
        });
        srv.update_now_playing(
            "item-1",
            "Sample Video",
            &vid.to_string_lossy(),
            0.0,
            false,
            vec![tmp.path().to_path_buf()],
            &st,
        );

        let client = reqwest::blocking::Client::builder().no_proxy().build().unwrap();
        let full_resp = client
            .get(format!("{}/media?token={}", srv.base_url, srv.token))
            .send()
            .unwrap();
        assert_eq!(full_resp.status().as_u16(), 200);
        assert_eq!(full_resp.text().unwrap(), "0123456789ABCDEF");

        let range_resp = client
            .get(format!("{}/media?token={}", srv.base_url, srv.token))
            .header("Range", "bytes=2-5")
            .send()
            .unwrap();
        assert_eq!(range_resp.status().as_u16(), 206);
        assert_eq!(range_resp.text().unwrap(), "2345");

        let danmu_resp = client
            .post(format!("{}/api/danmu?token={}", srv.base_url, srv.token))
            .json(&json!({"text":"Awesome","timeSec":1.5,"color":"#FF0000"}))
            .send()
            .unwrap();
        assert_eq!(danmu_resp.status().as_u16(), 200);

        let outside = tmp.path().with_file_name("outside.mp4");
        fs::write(&outside, b"secret").unwrap();
        srv.update_now_playing(
            "item-x",
            "Outside",
            &outside.to_string_lossy(),
            0.0,
            false,
            vec![tmp.path().to_path_buf()],
            &st,
        );
        let blocked = client
            .get(format!("{}/media?token={}", srv.base_url, srv.token))
            .send()
            .unwrap();
        assert_eq!(blocked.status().as_u16(), 403);
        let _ = fs::remove_file(&outside);
    }

    #[test]
    fn rewrites_m3u8_segments_and_save_danmu_preserves_playback() {
        let m3u8 = "#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI=\"keys/k.bin\"\nseg001.ts\nhttps://cdn.example/seg002.ts\n";
        let out = rewrite_m3u8_playlist("https://live.example/hls/index.m3u8", m3u8, "tok-1");
        assert!(out.contains("URI=\"/proxy?token=tok-1&url=https%3A%2F%2Flive.example%2Fhls%2Fkeys%2Fk.bin\""));
        assert!(out.contains("/proxy?token=tok-1&url=https%3A%2F%2Flive.example%2Fhls%2Fseg001.ts"));
        assert!(out.contains("/proxy?token=tok-1&url=https%3A%2F%2Fcdn.example%2Fseg002.ts"));

        let srv = PlayerServer::start().unwrap();
        let mut st = StreamTvState::default();
        srv.update_now_playing("i1", "Keep Title", "https://cdn.example/a.m3u8", 12.0, false, vec![], &st);
        st.danmu_settings.color_mode = "rainbow".into();
        srv.update_danmu_settings(&st);
        let g = srv.shared.lock().unwrap();
        assert_eq!(g.active_title, "Keep Title");
        assert_eq!(g.active_stream_url, "https://cdn.example/a.m3u8");
        assert_eq!(g.state_snapshot.danmu_settings.color_mode, "rainbow");
    }
}
