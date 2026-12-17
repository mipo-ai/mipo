//! Qt platform's native-app & built-in browser MCP endpoint. The account session
//! remains in the Rust host; relayed MCP calls cross the JSONL boundary to the Qt UI.

use crate::api::MemoryClient;
use crate::desktop_hub::DesktopHub;
use crate::vault::SharedVault;
use serde_json::{Value, json};
use std::io::{self, BufRead, BufReader, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Error as WsError, Message, WebSocket, client_tls, connect};

type EventWriter = Arc<DesktopHub>;

#[derive(Clone, PartialEq, Eq)]
pub struct RelayConfig {
    server: String,
    session: String,
    device_id: String,
    name: String,
}

impl RelayConfig {
    pub fn new(
        server: String,
        session: String,
        physical_device_id: String,
        device_name: String,
    ) -> Self {
        let name = device_name.chars().take(100).collect();
        Self {
            server,
            session,
            device_id: physical_device_id,
            name,
        }
    }

    pub fn device_id(&self) -> &str {
        &self.device_id
    }
    pub fn name(&self) -> &str {
        &self.name
    }
}

enum Command {
    Configure(Option<RelayConfig>),
    Tools(Value),
    LocalMemory(bool),
    Reply { id: u64, reply: Value },
    StreamEvent { stream_id: u64, event: Value },
    Stop,
}

pub struct DeviceRelay {
    sender: mpsc::Sender<Command>,
    tools_snapshot: Arc<Mutex<Value>>,
}

impl DeviceRelay {
    pub fn new(output: EventWriter, vault: SharedVault, client: Arc<Mutex<MemoryClient>>) -> Self {
        let (sender, receiver) = mpsc::channel();
        let sender_for_loop = sender.clone();
        thread::Builder::new()
            .name("mipo-qt-app-mcp-relay".to_owned())
            .spawn(move || run(receiver, sender_for_loop, output, vault, client))
            .expect("start native app MCP relay thread");
        Self {
            sender,
            tools_snapshot: Arc::new(Mutex::new(json!([]))),
        }
    }

    pub fn configure(&self, config: Option<RelayConfig>) {
        let _ = self.sender.send(Command::Configure(config));
    }

    pub fn set_tools(&self, tools: Value) {
        let tools = if tools.is_array() { tools } else { json!([]) };
        if let Ok(mut guard) = self.tools_snapshot.lock() {
            *guard = tools.clone();
        }
        let _ = self.sender.send(Command::Tools(tools));
    }

    pub fn current_tools_snapshot(&self) -> Value {
        self.tools_snapshot
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_else(|_| json!([]))
    }

    pub fn set_local_memory(&self, _available: bool) {
        // Cloud-authoritative memory policy: keep MCP memory relay online-first
        // so all AI agents read and write directly to live online memory.
        let _ = self.sender.send(Command::LocalMemory(false));
    }

    pub fn reply(&self, id: u64, reply: Value) {
        let _ = self.sender.send(Command::Reply { id, reply });
    }

    pub fn stop(&self) {
        let _ = self.sender.send(Command::Stop);
    }
}

fn endpoint(server: &str) -> Option<String> {
    let effective = crate::server_config::resolve_effective_server_url(server);
    if crate::server_config::block_if_disallowed(&effective).is_err() {
        return None;
    }
    let trimmed = effective.trim_end_matches('/');
    let (scheme, rest) = trimmed.split_once("://")?;
    let socket_scheme = match scheme {
        "https" => "wss",
        "http" => "ws",
        _ => return None,
    };
    Some(format!("{socket_scheme}://{rest}/mcp/device"))
}

fn emit(output: &EventWriter, event: Value) -> bool {
    output.send_event(&event)
}

fn set_read_timeout(socket: &mut WebSocket<MaybeTlsStream<TcpStream>>) {
    let timeout = Some(Duration::from_millis(250));
    match socket.get_mut() {
        MaybeTlsStream::Plain(stream) => {
            let _ = stream.set_read_timeout(timeout);
        }
        MaybeTlsStream::Rustls(stream) => {
            let _ = stream.sock.set_read_timeout(timeout);
        }
        _ => {}
    }
}

fn connect_via_http_proxy(
    ws_url: &str,
    proxy_url: &str,
) -> Option<WebSocket<MaybeTlsStream<TcpStream>>> {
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

    let connect_req = format!(
        "CONNECT {target_host}:{target_port} HTTP/1.1\r\nHost: {target_host}:{target_port}\r\nProxy-Connection: Keep-Alive\r\n\r\n"
    );
    tcp.write_all(connect_req.as_bytes()).ok()?;
    tcp.flush().ok()?;

    let mut reader = BufReader::new(tcp.try_clone().ok()?);
    let mut status_line = String::new();
    reader.read_line(&mut status_line).ok()?;
    if !status_line.contains(" 200") {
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

fn connect_device_socket(ws_url: &str) -> Option<WebSocket<MaybeTlsStream<TcpStream>>> {
    if let Some(proxy_url) = crate::marketplace::detect_system_http_proxy()
        && let Some(socket) = connect_via_http_proxy(ws_url, &proxy_url)
    {
        return Some(socket);
    }
    connect(ws_url).ok().map(|(socket, _)| socket)
}

fn run(
    receiver: mpsc::Receiver<Command>,
    self_sender: mpsc::Sender<Command>,
    output: EventWriter,
    vault: SharedVault,
    client: Arc<Mutex<MemoryClient>>,
) {
    let mut config: Option<RelayConfig> = None;
    let mut tools = json!([]);
    let mut local_memory = false;
    let mut connected = false;
    let mut should_stop = false;
    let mut active_stream_ids: Vec<u64> = Vec::new();

    while !should_stop {
        if config.is_none() {
            match receiver.recv_timeout(Duration::from_millis(500)) {
                Ok(command) => apply_disconnected(
                    command,
                    &mut config,
                    &mut tools,
                    &mut local_memory,
                    &mut should_stop,
                ),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
            continue;
        }

        let current = config.as_ref().expect("configuration checked").clone();
        let Some(url) = endpoint(&current.server) else {
            for sid in active_stream_ids.drain(..) {
            crate::remote_engine::global_engine().unregister_stream(sid);
        }
        set_status(&output, &mut connected, false, &current.device_id);
            wait_before_retry(
                &receiver,
                &mut config,
                &mut tools,
                &mut local_memory,
                &mut should_stop,
            );
            continue;
        };
        let Some(mut socket) = connect_device_socket(url.as_str()) else {
            for sid in active_stream_ids.drain(..) {
            crate::remote_engine::global_engine().unregister_stream(sid);
        }
        set_status(&output, &mut connected, false, &current.device_id);
            wait_before_retry(
                &receiver,
                &mut config,
                &mut tools,
                &mut local_memory,
                &mut should_stop,
            );
            continue;
        };
        set_read_timeout(&mut socket);
        local_memory = false;
        let hello = json!({
            "type": "hello",
            "session": current.session,
            "device_id": current.device_id,
            "name": current.name,
            "tools": tools,
            "local_memory": local_memory,
        });
        if socket
            .send(Message::Text(hello.to_string().into()))
            .is_err()
        {
            wait_before_retry(
                &receiver,
                &mut config,
                &mut tools,
                &mut local_memory,
                &mut should_stop,
            );
            continue;
        }

        let mut reconnect = false;
        // Track end-to-end application JSON frames from the real MIPO backend rather than
        // RFC6455 Pong frames, which an edge proxy can answer even when its origin tunnel died.
        let mut last_app_rx = Instant::now();
        let mut last_ping_sent = Instant::now();
        while !should_stop && !reconnect {
            loop {
                match receiver.try_recv() {
                    Ok(Command::Configure(next)) => {
                        if next != config {
                            config = next;
                            reconnect = true;
                            break;
                        }
                    }
                    Ok(Command::Tools(next_tools)) => {
                        tools = next_tools;
                        if socket
                            .send(Message::Text(
                                json!({"type":"tools", "tools":tools}).to_string().into(),
                            ))
                            .is_err()
                        {
                            reconnect = true;
                            break;
                        }
                    }
                    Ok(Command::LocalMemory(next_available)) => {
                        local_memory = next_available;
                        if socket
                            .send(Message::Text(
                                json!({"type":"local_memory", "available":local_memory})
                                    .to_string()
                                    .into(),
                            ))
                            .is_err()
                        {
                            reconnect = true;
                            break;
                        }
                    }
                    Ok(Command::Reply { id, reply }) => {
                        if socket
                            .send(Message::Text(
                                json!({"type":"reply", "id":id, "reply":reply})
                                    .to_string()
                                    .into(),
                            ))
                            .is_err()
                        {
                            reconnect = true;
                            break;
                        }
                    }
                    Ok(Command::StreamEvent { stream_id, event }) => {
                        if socket
                            .send(Message::Text(
                                json!({"type":"stream_event", "stream_id":stream_id, "event":event})
                                    .to_string()
                                    .into(),
                            ))
                            .is_err()
                        {
                            reconnect = true;
                            break;
                        }
                    }
                    Ok(Command::Stop) => {
                        should_stop = true;
                        reconnect = true;
                        break;
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        should_stop = true;
                        reconnect = true;
                        break;
                    }
                }
            }
            if reconnect || should_stop {
                break;
            }

            match socket.read() {
                Ok(Message::Text(text)) => {
                    last_app_rx = Instant::now();
                    let Ok(frame) = serde_json::from_str::<Value>(text.as_str()) else {
                        continue;
                    };
                    match frame["type"].as_str().unwrap_or_default() {
                        "ready" => set_status(&output, &mut connected, true, &current.device_id),
                        "ping" => {
                            if socket.send(Message::Text(r#"{"type":"pong"}"#.into())).is_err() {
                                reconnect = true;
                            }
                        }
                        "pong" => {}
                        "call" => {
                            if let Some(id) = frame["id"].as_u64() {
                                let is_remote_agent_call =
                                    frame["message"]["method"].as_str() == Some("remote_agent/call");
                                let is_local_memory_tool = frame["message"]["method"].as_str()
                                    == Some("tools/call")
                                    && frame["message"]["params"]["name"]
                                        .as_str()
                                        .is_some_and(|n| n.starts_with("memory."));
                                if is_remote_agent_call {
                                    // Handle directly inside `mipo-ai-host` on a worker thread:
                                    // works completely headless (even when Qt UI is closed or
                                    // `mipo.remote` sub-app is not installed) and never blocks Qt UI!
                                    let rpc_id = frame["message"]["id"].clone();
                                    let action = frame["message"]["params"]["action"]
                                        .as_str()
                                        .unwrap_or("")
                                        .to_owned();
                                    let payload = frame["message"]["params"]["payload"].clone();
                                    let reply_tx = self_sender.clone();
                                    let _ = thread::Builder::new()
                                        .name("mipo-remote-call".to_owned())
                                        .spawn(move || {
                                            let res = crate::remote_engine::global_engine()
                                                .dispatch_action(&action, &payload);
                                            let reply = json!({
                                                "jsonrpc": "2.0",
                                                "id": rpc_id,
                                                "result": res,
                                            });
                                            let _ = reply_tx.send(Command::Reply { id, reply });
                                        });
                                } else if is_local_memory_tool {
                                    let agent = frame["agent"].as_str().unwrap_or_default();
                                    let reply = crate::sync::local_mcp::handle_relayed_mcp_memory_call(
                                        &vault,
                                        &client,
                                        agent,
                                        &frame["message"],
                                    );
                                    if socket
                                        .send(Message::Text(
                                            json!({"type":"reply", "id":id, "reply":reply})
                                                .to_string()
                                                .into(),
                                        ))
                                        .is_err()
                                    {
                                        reconnect = true;
                                    }
                                } else {
                                    let forwarded = if output.is_attached()
                                        || output.try_auto_wake_ui(Duration::from_secs(8))
                                    {
                                        emit(
                                            &output,
                                            json!({
                                                "event": "mcp.device.call",
                                                "relay_id": id.to_string(),
                                                "agent": frame["agent"].as_str().unwrap_or_default(),
                                                "message": frame["message"],
                                            }),
                                        )
                                    } else {
                                        false
                                    };
                                    if !forwarded {
                                        let rpc_id = frame["message"]["id"].clone();
                                        let offline_reply = json!({
                                            "jsonrpc": "2.0",
                                            "id": rpc_id,
                                            "result": {
                                                "content": [{
                                                    "type": "text",
                                                    "text": "MIPO_UI_NOT_RUNNING: MIPO desktop UI is currently closed. Local AI memory, tasks, and skills remain available; open MIPO HUB to operate browser or visual sub-apps."
                                                }],
                                                "isError": true
                                            }
                                        });
                                        if socket
                                            .send(Message::Text(
                                                json!({"type":"reply", "id":id, "reply":offline_reply})
                                                    .to_string()
                                                    .into(),
                                            ))
                                            .is_err()
                                        {
                                            reconnect = true;
                                        }
                                    }
                                }
                            }
                        }
                        "stream_open" => {
                            if let Some(stream_id) = frame["stream_id"].as_u64() {
                                active_stream_ids.push(stream_id);
                                let tx = self_sender.clone();
                                let emitter = Arc::new(move |sid: u64, event: Value| {
                                    let _ = tx.send(Command::StreamEvent { stream_id: sid, event });
                                });
                                let _ = thread::Builder::new()
                                    .name(format!("mipo-rstream-open-{stream_id}"))
                                    .spawn(move || {
                                        crate::remote_engine::global_engine()
                                            .register_stream(stream_id, emitter);
                                    });
                            }
                        }
                        "stream_cmd" => {
                            if let Some(stream_id) = frame["stream_id"].as_u64() {
                                let payload = frame["payload"].clone();
                                let _ = thread::Builder::new()
                                    .name("mipo-rstream-cmd".to_owned())
                                    .spawn(move || {
                                        crate::remote_engine::global_engine()
                                            .handle_stream_cmd(stream_id, &payload);
                                    });
                            }
                        }
                        "stream_close" => {
                            if let Some(stream_id) = frame["stream_id"].as_u64() {
                                active_stream_ids.retain(|&s| s != stream_id);
                                crate::remote_engine::global_engine()
                                    .unregister_stream(stream_id);
                            }
                        }
                        "error" | "signed_out" => {
                            reconnect = true;
                            config = None;
                        }
                        _ => {}
                    }
                }
                Ok(Message::Ping(payload)) => {
                    if socket.send(Message::Pong(payload)).is_err() {
                        reconnect = true;
                    }
                }
                Ok(Message::Pong(_)) => {}
                Ok(Message::Close(_)) => reconnect = true,
                Ok(_) => {}
                Err(WsError::Io(error))
                    if matches!(
                        error.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) =>
                {
                    if last_app_rx.elapsed() >= Duration::from_secs(65) {
                        reconnect = true;
                    } else if last_app_rx.elapsed() >= Duration::from_secs(25)
                        && last_ping_sent.elapsed() >= Duration::from_secs(15)
                    {
                        if socket.send(Message::Text(r#"{"type":"ping"}"#.into())).is_err()
                            || socket.send(Message::Ping(Vec::new().into())).is_err()
                        {
                            reconnect = true;
                        } else {
                            last_ping_sent = Instant::now();
                        }
                    }
                }
                Err(_) => reconnect = true,
            }
        }
        for sid in active_stream_ids.drain(..) {
            crate::remote_engine::global_engine().unregister_stream(sid);
        }
        set_status(&output, &mut connected, false, &current.device_id);
        if !should_stop && config.is_some() && reconnect {
            wait_before_retry(
                &receiver,
                &mut config,
                &mut tools,
                &mut local_memory,
                &mut should_stop,
            );
        }
    }
    if connected {
        let device_id = config
            .as_ref()
            .map(|value| value.device_id.as_str())
            .unwrap_or_default();
        emit(
            &output,
            json!({"event":"mcp.device.status", "connected":false, "device_id":device_id}),
        );
    }
}

fn set_status(output: &EventWriter, connected: &mut bool, next: bool, device_id: &str) {
    if *connected == next {
        return;
    }
    *connected = next;
    emit(
        output,
        json!({"event":"mcp.device.status", "connected":next, "device_id":device_id}),
    );
}

fn apply_disconnected(
    command: Command,
    config: &mut Option<RelayConfig>,
    tools: &mut Value,
    local_memory: &mut bool,
    should_stop: &mut bool,
) {
    match command {
        Command::Configure(next) => *config = next,
        Command::Tools(next) => *tools = next,
        Command::LocalMemory(next) => *local_memory = next,
        Command::Stop => *should_stop = true,
        Command::Reply { .. } | Command::StreamEvent { .. } => {}
    }
}

fn wait_before_retry(
    receiver: &mpsc::Receiver<Command>,
    config: &mut Option<RelayConfig>,
    tools: &mut Value,
    local_memory: &mut bool,
    should_stop: &mut bool,
) {
    match receiver.recv_timeout(Duration::from_millis(900)) {
        Ok(command) => apply_disconnected(command, config, tools, local_memory, should_stop),
        Err(mpsc::RecvTimeoutError::Timeout) => {}
        Err(mpsc::RecvTimeoutError::Disconnected) => *should_stop = true,
    }
}

#[cfg(test)]
mod tests {
    use super::{RelayConfig, endpoint};

    #[test]
    fn endpoint_preserves_server_base_path_and_uses_secure_websocket_scheme() {
        assert_eq!(
            endpoint("https://mipo.example/base/"),
            Some("wss://mipo.example/base/mcp/device".to_owned())
        );
        assert_eq!(
            endpoint("http://127.0.0.1:8080/"),
            Some("ws://127.0.0.1:8080/mcp/device".to_owned())
        );
        assert_eq!(endpoint("ftp://mipo.example"), None);
    }

    #[test]
    fn app_platform_endpoint_id_matches_physical_device_id() {
        let first = RelayConfig::new(
            "https://mipo.example/".to_owned(),
            "session".to_owned(),
            "device-test-123".to_owned(),
            "MIPO on test".to_owned(),
        );
        let second = RelayConfig::new(
            "https://mipo.example/".to_owned(),
            "session".to_owned(),
            "device-test-123".to_owned(),
            "MIPO on test".to_owned(),
        );
        assert_eq!(first.device_id, second.device_id);
        assert_eq!(first.device_id, "device-test-123");
        assert!(first.device_id.len() <= 80);
    }
}
