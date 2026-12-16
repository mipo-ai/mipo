//! Controller-side full-duplex remote stream client.
//! - For local device (`deviceId == "local"` or `selfDeviceId`): connects in-memory
//!   directly to `remote_engine::global_engine()` with 0 ms latency.
//! - For remote devices: opens a persistent WebSocket to `wss://<server>/v1/remote-agent/stream`,
//!   forwarding commands instantly and emitting every target event to Qt via `DesktopHub`
//!   (`"event": "remote.stream.event"`).

use crate::error::HostError;
use serde_json::{Value, json};
use std::io;
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::thread;
use std::time::{Duration, Instant};
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Error as WsError, Message, WebSocket, client_tls, connect};

pub type StreamEventForwarder = Arc<dyn Fn(Value) + Send + Sync>;

enum StreamControl {
    Send(Value),
    Close,
}

enum ActiveConn {
    Local {
        stream_id: u64,
    },
    Remote {
        tx: mpsc::Sender<StreamControl>,
    },
}

struct StreamController {
    device_id: String,
    conn: Option<ActiveConn>,
}

static CONTROLLER: OnceLock<Mutex<StreamController>> = OnceLock::new();
static NEXT_LOCAL_STREAM_ID: AtomicU64 = AtomicU64::new(900_000_000);

fn controller() -> &'static Mutex<StreamController> {
    CONTROLLER.get_or_init(|| {
        Mutex::new(StreamController {
            device_id: String::new(),
            conn: None,
        })
    })
}

fn stream_ws_url(server: &str) -> Option<String> {
    let effective = crate::server_config::resolve_effective_server_url(server);
    let trimmed = effective.trim_end_matches('/');
    let (scheme, rest) = trimmed.split_once("://")?;
    let ws_scheme = match scheme {
        "https" => "wss",
        "http" => "ws",
        _ => return None,
    };
    Some(format!("{ws_scheme}://{rest}/v1/remote-agent/stream"))
}

fn connect_via_http_proxy(
    ws_url: &str,
    proxy_url: &str,
) -> Option<WebSocket<MaybeTlsStream<TcpStream>>> {
    use std::io::{BufRead, BufReader, Write};
    let target = reqwest::Url::parse(ws_url).ok()?;
    let target_host = target.host_str()?;
    let target_port = target.port_or_known_default()?;
    let proxy = reqwest::Url::parse(proxy_url).ok()?;
    let proxy_host = proxy.host_str()?;
    let proxy_port = proxy.port_or_known_default()?;
    let addr = (proxy_host, proxy_port).to_socket_addrs().ok()?.next()?;
    let mut tcp = TcpStream::connect_timeout(&addr, Duration::from_secs(8)).ok()?;
    let _ = tcp.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = tcp.set_write_timeout(Some(Duration::from_secs(10)));
    let req = format!(
        "CONNECT {target_host}:{target_port} HTTP/1.1\r\nHost: {target_host}:{target_port}\r\nProxy-Connection: Keep-Alive\r\n\r\n"
    );
    tcp.write_all(req.as_bytes()).ok()?;
    tcp.flush().ok()?;
    let mut reader = BufReader::new(tcp.try_clone().ok()?);
    let mut status = String::new();
    reader.read_line(&mut status).ok()?;
    if !status.contains(" 200") {
        return None;
    }
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line).ok()?;
        if n == 0 || line == "\r\n" || line == "\n" {
            break;
        }
    }
    drop(reader);
    let _ = tcp.set_read_timeout(None);
    let _ = tcp.set_write_timeout(None);
    let (socket, _) = client_tls(ws_url, tcp).ok()?;
    Some(socket)
}

fn open_ws(ws_url: &str) -> Option<WebSocket<MaybeTlsStream<TcpStream>>> {
    if let Some(proxy_url) = crate::marketplace::detect_system_http_proxy()
        && let Some(sock) = connect_via_http_proxy(ws_url, &proxy_url)
    {
        return Some(sock);
    }
    connect(ws_url).ok().map(|(s, _)| s)
}

fn set_read_timeout(socket: &mut WebSocket<MaybeTlsStream<TcpStream>>) {
    let t = Some(Duration::from_millis(80));
    match socket.get_mut() {
        MaybeTlsStream::Plain(s) => {
            let _ = s.set_read_timeout(t);
        }
        MaybeTlsStream::Rustls(s) => {
            let _ = s.sock.set_read_timeout(t);
        }
        _ => {}
    }
}

pub fn disconnect_active() {
    let prev = {
        let mut g = controller().lock().unwrap();
        g.device_id.clear();
        g.conn.take()
    };
    if let Some(conn) = prev {
        match conn {
            ActiveConn::Local { stream_id } => {
                super::global_engine().unregister_stream(stream_id);
            }
            ActiveConn::Remote { tx } => {
                let _ = tx.send(StreamControl::Close);
            }
        }
    }
}

pub fn connect_stream(
    forwarder: StreamEventForwarder,
    device_id: &str,
    is_local: bool,
    server: Option<String>,
    session_token: Option<String>,
) -> Result<Value, HostError> {
    disconnect_active();
    let target_id = device_id.trim().to_owned();
    if target_id.is_empty() {
        return Err(HostError::new("INVALID_INPUT", "deviceId is required"));
    }

    if is_local || target_id == "local" {
        let sid = NEXT_LOCAL_STREAM_ID.fetch_add(1, Ordering::Relaxed);
        let fwd_clone = Arc::clone(&forwarder);
        let dev_clone = target_id.clone();
        let emitter = Arc::new(move |_id: u64, event: Value| {
            (fwd_clone)(json!({
                "event": "remote.stream.event",
                "deviceId": dev_clone,
                "mode": "local",
                "payload": event,
            }));
        });
        {
            let mut g = controller().lock().unwrap();
            g.device_id = target_id.clone();
            g.conn = Some(ActiveConn::Local { stream_id: sid });
        }
        super::global_engine().register_stream(sid, emitter);
        (forwarder)(json!({
            "event": "remote.stream.event",
            "deviceId": target_id,
            "mode": "local",
            "payload": { "kind": "connected", "deviceId": target_id, "mode": "local" },
        }));
        return Ok(json!({ "ok": true, "mode": "local", "deviceId": target_id, "streamId": sid }));
    }

    let srv = server
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| HostError::new("AUTH_REQUIRED", "请先登录 MIPO 账号再连接远程设备"))?;
    let tok = session_token
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| HostError::new("AUTH_REQUIRED", "请先登录 MIPO 账号再连接远程设备"))?;
    let ws_url = stream_ws_url(&srv)
        .ok_or_else(|| HostError::new("INVALID_SERVER", "服务器地址不支持 WebSocket 流"))?;

    let (tx, rx) = mpsc::channel::<StreamControl>();
    {
        let mut g = controller().lock().unwrap();
        g.device_id = target_id.clone();
        g.conn = Some(ActiveConn::Remote { tx });
    }

    let dev_bg = target_id.clone();
    let _ = thread::Builder::new()
        .name("mipo-remote-stream-client".to_owned())
        .spawn(move || {
            let Some(mut sock) = open_ws(&ws_url) else {
                (forwarder)(json!({
                    "event": "remote.stream.event",
                    "deviceId": dev_bg,
                    "mode": "relay",
                    "payload": {
                        "kind": "disconnected",
                        "code": "CONNECT_FAILED",
                        "message": "无法建立远程流式通道，请检查网络或服务器连接",
                    }
                }));
                return;
            };
            set_read_timeout(&mut sock);
            let hello = json!({
                "type": "hello",
                "session": tok,
                "deviceId": dev_bg,
            });
            if sock.send(Message::Text(hello.to_string().into())).is_err() {
                (forwarder)(json!({
                    "event": "remote.stream.event",
                    "deviceId": dev_bg,
                    "mode": "relay",
                    "payload": { "kind": "disconnected", "code": "HANDSHAKE_FAILED", "message": "远程流握手失败" }
                }));
                return;
            }

            let mut last_rx = Instant::now();
            let mut last_ping = Instant::now();
            loop {
                while let Ok(ctl) = rx.try_recv() {
                    match ctl {
                        StreamControl::Close => {
                            let _ = sock.close(None);
                            return;
                        }
                        StreamControl::Send(payload) => {
                            let frame = json!({ "type": "cmd", "payload": payload });
                            if sock.send(Message::Text(frame.to_string().into())).is_err() {
                                (forwarder)(json!({
                                    "event": "remote.stream.event",
                                    "deviceId": dev_bg,
                                    "mode": "relay",
                                    "payload": { "kind": "disconnected", "code": "SEND_FAILED", "message": "远程流发送失败，连接已断开" }
                                }));
                                return;
                            }
                        }
                    }
                }
                match sock.read() {
                    Ok(Message::Text(text)) => {
                        last_rx = Instant::now();
                        let Ok(frame) = serde_json::from_str::<Value>(text.as_str()) else {
                            continue;
                        };
                        match frame["type"].as_str().unwrap_or_default() {
                            "ready" => {
                                (forwarder)(json!({
                                    "event": "remote.stream.event",
                                    "deviceId": dev_bg,
                                    "mode": "relay",
                                    "payload": {
                                        "kind": "connected",
                                        "deviceId": dev_bg,
                                        "streamId": frame["streamId"],
                                        "mode": "relay",
                                    }
                                }));
                            }
                            "event" => {
                                (forwarder)(json!({
                                    "event": "remote.stream.event",
                                    "deviceId": dev_bg,
                                    "mode": "relay",
                                    "payload": frame["event"],
                                }));
                            }
                            "ping" => {
                                let _ = sock.send(Message::Text(r#"{"type":"pong"}"#.into()));
                            }
                            "pong" => {}
                            "error" | "closed" => {
                                (forwarder)(json!({
                                    "event": "remote.stream.event",
                                    "deviceId": dev_bg,
                                    "mode": "relay",
                                    "payload": {
                                        "kind": "disconnected",
                                        "code": frame["code"].as_str().unwrap_or("CLOSED"),
                                        "message": frame["message"].as_str().unwrap_or("目标设备已断开连接"),
                                    }
                                }));
                                return;
                            }
                            _ => {}
                        }
                    }
                    Ok(Message::Ping(p)) => {
                        let _ = sock.send(Message::Pong(p));
                    }
                    Ok(Message::Close(_)) => break,
                    Ok(_) => {}
                    Err(WsError::Io(e))
                        if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) =>
                    {
                        if last_rx.elapsed() >= Duration::from_secs(65) {
                            break;
                        }
                        if last_rx.elapsed() >= Duration::from_secs(25)
                            && last_ping.elapsed() >= Duration::from_secs(15)
                        {
                            if sock.send(Message::Text(r#"{"type":"ping"}"#.into())).is_err() {
                                break;
                            }
                            last_ping = Instant::now();
                        }
                    }
                    Err(_) => break,
                }
            }
            (forwarder)(json!({
                "event": "remote.stream.event",
                "deviceId": dev_bg,
                "mode": "relay",
                "payload": { "kind": "disconnected", "code": "CLOSED", "message": "远程流连接已断开" }
            }));
        });

    Ok(json!({ "ok": true, "mode": "relay", "deviceId": target_id }))
}

pub fn send_stream_command(cmd: Value) -> Result<Value, HostError> {
    let g = controller().lock().unwrap();
    let Some(ref conn) = g.conn else {
        return Err(HostError::new("STREAM_NOT_CONNECTED", "当前未建立远程流连接"));
    };
    match conn {
        ActiveConn::Local { stream_id } => {
            let sid = *stream_id;
            drop(g);
            let _ = thread::Builder::new()
                .name("mipo-local-stream-cmd".to_owned())
                .spawn(move || {
                    super::global_engine().handle_stream_cmd(sid, &cmd);
                });
            Ok(json!({ "ok": true, "mode": "local" }))
        }
        ActiveConn::Remote { tx } => {
            tx.send(StreamControl::Send(cmd))
                .map_err(|_| HostError::new("STREAM_NOT_CONNECTED", "远程流已断开"))?;
            Ok(json!({ "ok": true, "mode": "relay" }))
        }
    }
}
