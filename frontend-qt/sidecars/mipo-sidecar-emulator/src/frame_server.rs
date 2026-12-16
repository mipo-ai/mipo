//! Zero-dependency local loopback HTTP/1.1 frame & high-frequency input server.
//!
//! Binds strictly to `127.0.0.1:<ephemeral_port>` and requires a per-session random
//! 32-char hex token on every request. Allows QML's double-buffered `Image` viewport
//! to render binary JPEG/PNG frames at 20-30 FPS without JSON/Base64 overhead, and
//! delivers 60Hz mouse down/move/up, scroll wheel, and dual-finger pinch events with
//! sub-10ms latency.

use crate::driver::{FrameBytes, PlatformKind, PointerBatch, WheelInput};
use mipo_sidecar_rpc::RpcErr;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use uuid::Uuid;

pub trait FrameInputBackend: Send + Sync {
    fn capture_frame(&self, platform: PlatformKind, device_id: &str) -> Result<FrameBytes, RpcErr>;
    fn handle_pointer(&self, platform: PlatformKind, device_id: &str, batch: PointerBatch) -> Result<(), RpcErr>;
    fn handle_wheel(&self, platform: PlatformKind, device_id: &str, wheel: WheelInput) -> Result<(), RpcErr>;
    fn handle_key(&self, platform: PlatformKind, device_id: &str, key: &str) -> Result<(), RpcErr>;
    fn handle_text(&self, platform: PlatformKind, device_id: &str, text: &str) -> Result<(), RpcErr>;
}

struct CachedFrame {
    at: Instant,
    frame: FrameBytes,
}

pub struct LocalFrameServer {
    port: u16,
    token: String,
    stop: Arc<AtomicBool>,
}

impl LocalFrameServer {
    pub fn start(backend: Arc<dyn FrameInputBackend>) -> Result<Self, RpcErr> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .map_err(|e| RpcErr::new("FRAME_SERVER_BIND_FAILED", format!("本地帧服务绑定失败: {e}")))?;
        let port = listener
            .local_addr()
            .map_err(|e| RpcErr::new("FRAME_SERVER_ADDR_FAILED", e.to_string()))?
            .port();
        let _ = listener.set_nonblocking(true);

        let token = Uuid::new_v4().simple().to_string();
        let token_bg = token.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let cache: Arc<Mutex<HashMap<String, CachedFrame>>> = Arc::new(Mutex::new(HashMap::new()));

        let _ = thread::Builder::new()
            .name("mipo-emu-frame-srv".to_owned())
            .spawn(move || {
                while !stop_bg.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _addr)) => {
                            let b = Arc::clone(&backend);
                            let t = token_bg.clone();
                            let c = Arc::clone(&cache);
                            let _ = thread::spawn(move || {
                                handle_connection(stream, &b, &t, &c);
                            });
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(6));
                        }
                        Err(_) => {
                            thread::sleep(Duration::from_millis(20));
                        }
                    }
                }
            });

        Ok(Self { port, token, stop })
    }

    pub fn base_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    pub fn token(&self) -> &str {
        &self.token
    }

    #[allow(dead_code)]
    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for LocalFrameServer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn parse_query(qs: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in qs.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        map.insert(percent_decode_simple(k), percent_decode_simple(v));
    }
    map
}

fn percent_decode_simple(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
            if let Ok(val) = u8::from_str_radix(hex, 16) {
                out.push(val);
                i += 3;
                continue;
            }
            out.push(bytes[i]);
            i += 1;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| raw.to_owned())
}

fn write_http_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    extra_headers: &[(&str, String)],
    body: &[u8],
) {
    let mut head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store, no-cache\r\nConnection: close\r\n",
        body.len()
    );
    for (k, v) in extra_headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn write_json(stream: &mut TcpStream, status: &str, val: &Value) {
    let body = serde_json::to_vec(val).unwrap_or_else(|_| b"{}".to_vec());
    write_http_response(stream, status, "application/json; charset=utf-8", &[], &body);
}

fn handle_connection(
    mut stream: TcpStream,
    backend: &Arc<dyn FrameInputBackend>,
    expected_token: &str,
    cache: &Arc<Mutex<HashMap<String, CachedFrame>>>,
) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(4)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(4)));

    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });

    let mut req_line = String::new();
    if reader.read_line(&mut req_line).unwrap_or(0) == 0 {
        return;
    }
    let parts: Vec<&str> = req_line.split_whitespace().collect();
    if parts.len() < 2 {
        return;
    }
    let method = parts[0];
    let target = parts[1];
    let (path, qs) = target.split_once('?').unwrap_or((target, ""));
    let query = parse_query(qs);

    let mut content_length: usize = 0;
    let mut header_token = String::new();
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line).unwrap_or(0);
        if n == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            let kl = k.trim().to_ascii_lowercase();
            let vt = v.trim();
            if kl == "content-length" {
                content_length = vt.parse::<usize>().unwrap_or(0).min(2 * 1024 * 1024);
            } else if kl == "x-mipo-token" {
                header_token = vt.to_owned();
            }
        }
    }

    let provided_token = if !header_token.is_empty() {
        header_token.as_str()
    } else {
        query.get("token").map(String::as_str).unwrap_or("")
    };
    if provided_token != expected_token {
        write_json(
            &mut stream,
            "401 Unauthorized",
            &json!({ "ok": false, "errorCode": "UNAUTHORIZED", "message": "Invalid frame server token" }),
        );
        return;
    }

    if method == "GET" && path == "/health" {
        write_json(&mut stream, "200 OK", &json!({ "ok": true }));
        return;
    }

    if method == "GET" && path == "/frame" {
        let platform = PlatformKind::parse(query.get("platform").map(String::as_str).unwrap_or("android"));
        let dev_id = query.get("id").map(String::as_str).unwrap_or("").trim();
        if dev_id.is_empty() {
            write_json(&mut stream, "400 Bad Request", &json!({ "ok": false, "message": "Missing device id" }));
            return;
        }
        let cache_key = format!("{}:{dev_id}", platform.as_str());
        if let Ok(guard) = cache.lock()
            && let Some(entry) = guard.get(&cache_key)
            && entry.at.elapsed() < Duration::from_millis(28)
        {
            let f = &entry.frame;
            write_http_response(
                &mut stream,
                "200 OK",
                f.mime,
                &[
                    ("X-Device-Width", f.width.to_string()),
                    ("X-Device-Height", f.height.to_string()),
                ],
                &f.data,
            );
            return;
        }
        match backend.capture_frame(platform, dev_id) {
            Ok(frame) => {
                let mime = frame.mime;
                let w = frame.width;
                let h = frame.height;
                let data = frame.data.clone();
                if let Ok(mut guard) = cache.lock() {
                    guard.insert(
                        cache_key,
                        CachedFrame {
                            at: Instant::now(),
                            frame,
                        },
                    );
                }
                write_http_response(
                    &mut stream,
                    "200 OK",
                    mime,
                    &[
                        ("X-Device-Width", w.to_string()),
                        ("X-Device-Height", h.to_string()),
                    ],
                    &data,
                );
            }
            Err(err) => {
                write_json(
                    &mut stream,
                    "503 Service Unavailable",
                    &json!({ "ok": false, "errorCode": err.code, "message": err.message }),
                );
            }
        }
        return;
    }

    if method == "POST" && path.starts_with("/input/") {
        let mut body = vec![0u8; content_length];
        if content_length > 0 && reader.read_exact(&mut body).is_err() {
            write_json(&mut stream, "400 Bad Request", &json!({ "ok": false, "message": "Incomplete request body" }));
            return;
        }
        let payload: Value = serde_json::from_slice(&body).unwrap_or_else(|_| json!({}));
        let platform = PlatformKind::parse(
            payload["platform"]
                .as_str()
                .or_else(|| query.get("platform").map(String::as_str))
                .unwrap_or("android"),
        );
        let dev_id = payload["deviceId"]
            .as_str()
            .or_else(|| payload["id"].as_str())
            .or_else(|| query.get("id").map(String::as_str))
            .unwrap_or("")
            .trim()
            .to_owned();
        if dev_id.is_empty() {
            write_json(&mut stream, "400 Bad Request", &json!({ "ok": false, "message": "Missing deviceId" }));
            return;
        }

        let res = match path {
            "/input/pointer" => {
                match serde_json::from_value::<PointerBatch>(payload) {
                    Ok(batch) => backend.handle_pointer(platform, &dev_id, batch),
                    Err(e) => Err(RpcErr::new("INVALID_INPUT", format!("触控参数错误: {e}"))),
                }
            }
            "/input/wheel" => {
                match serde_json::from_value::<WheelInput>(payload) {
                    Ok(wheel) => backend.handle_wheel(platform, &dev_id, wheel),
                    Err(e) => Err(RpcErr::new("INVALID_INPUT", format!("滚轮参数错误: {e}"))),
                }
            }
            "/input/key" => {
                let key = payload["key"].as_str().unwrap_or("").trim();
                backend.handle_key(platform, &dev_id, key)
            }
            "/input/text" => {
                let text = payload["text"].as_str().unwrap_or("");
                backend.handle_text(platform, &dev_id, text)
            }
            _ => Err(RpcErr::new("NOT_FOUND", format!("Unknown input endpoint: {path}"))),
        };
        match res {
            Ok(()) => write_json(&mut stream, "200 OK", &json!({ "ok": true })),
            Err(err) => write_json(
                &mut stream,
                "400 Bad Request",
                &json!({ "ok": false, "errorCode": err.code, "message": err.message }),
            ),
        }
        return;
    }

    write_json(&mut stream, "404 Not Found", &json!({ "ok": false, "message": "Not found" }));
}
