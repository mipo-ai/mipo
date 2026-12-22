//! Opt-in LAN mobile companion HTTP server (OFF by default).
//! Allows phones on the same LAN to push a TVBox/M3U URL, search keyword, or stream URL.

use mipo_sidecar_rpc::{RpcContext, now_ms};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::{IpAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LanPushStatus {
    pub running: bool,
    pub lan_url: String,
    pub port: u16,
}

pub struct LanPushServer {
    running: Arc<AtomicBool>,
    lan_url: Arc<Mutex<String>>,
    port: Arc<Mutex<u16>>,
    handle: Mutex<Option<JoinHandle<()>>>,
}

impl LanPushServer {
    pub fn new() -> Self {
        Self {
            running: Arc::new(AtomicBool::new(false)),
            lan_url: Arc::new(Mutex::new(String::new())),
            port: Arc::new(Mutex::new(0)),
            handle: Mutex::new(None),
        }
    }

    pub fn status(&self) -> LanPushStatus {
        LanPushStatus {
            running: self.running.load(Ordering::Relaxed),
            lan_url: self.lan_url.lock().map(|g| g.clone()).unwrap_or_default(),
            port: self.port.lock().map(|g| *g).unwrap_or(0),
        }
    }

    pub fn start<F>(&self, ctx: RpcContext, requested_port: u16, on_push: F) -> Result<LanPushStatus, String>
    where
        F: Fn(String, String, i64) + Send + Sync + 'static,
    {
        self.stop();

        let bind_port = requested_port;
        let listener = TcpListener::bind(("0.0.0.0", bind_port))
            .map_err(|e| format!("Failed to start LAN remote push server: {e}"))?;
        let actual_port = listener.local_addr().map(|a| a.port()).unwrap_or(bind_port);
        let _ = listener.set_nonblocking(true);

        let lan_ip = detect_lan_ip().unwrap_or_else(|| "127.0.0.1".into());
        let url = format!("http://{lan_ip}:{actual_port}");

        self.running.store(true, Ordering::SeqCst);
        if let Ok(mut g) = self.lan_url.lock() {
            *g = url;
        }
        if let Ok(mut g) = self.port.lock() {
            *g = actual_port;
        }

        let running_flag = Arc::clone(&self.running);
        let cb = Arc::new(on_push);

        let jh = thread::spawn(move || {
            while running_flag.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let c = ctx.clone();
                        let hook = Arc::clone(&cb);
                        thread::spawn(move || {
                            let _ = handle_lan_http(stream, &c, &*hook);
                        });
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(80));
                    }
                    Err(_) => break,
                }
            }
        });

        if let Ok(mut g) = self.handle.lock() {
            *g = Some(jh);
        }
        Ok(self.status())
    }

    pub fn stop(&self) {
        self.running.store(false, Ordering::SeqCst);
        if let Ok(mut g) = self.handle.lock()
            && let Some(jh) = g.take()
        {
            let _ = jh.join();
        }
    }
}

impl Drop for LanPushServer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn handle_lan_http(
    mut stream: TcpStream,
    ctx: &RpcContext,
    on_push: &dyn Fn(String, String, i64),
) -> Result<(), String> {
    let mut buf = [0u8; 4096];
    let n = stream.read(&mut buf).map_err(|e| e.to_string())?;
    if n == 0 {
        return Ok(());
    }
    let req = String::from_utf8_lossy(&buf[..n]);
    let line = req.lines().next().unwrap_or("");
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("GET");
    let path = parts.next().unwrap_or("/");

    if method == "POST" && path == "/push" {
        let body = req.split("\r\n\r\n").nth(1).unwrap_or("");
        if let Ok(v) = serde_json::from_str::<Value>(body) {
            let kind = v.get("kind").and_then(Value::as_str).unwrap_or("search").to_string();
            let value = v.get("value").and_then(Value::as_str).unwrap_or("").trim().to_string();
            if !value.is_empty() {
                let ts = now_ms();
                on_push(kind.clone(), value.clone(), ts);
                ctx.notify(
                    "lan.push",
                    json!({ "kind": kind, "value": value, "timestampMs": ts }),
                );
            }
        }
        let resp = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{\"ok\":true}";
        stream.write_all(resp.as_bytes()).map_err(|e| e.to_string())?;
        return Ok(());
    }

    let html = r#"<!doctype html>
<html>
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>MIPO StreamTV Remote Push</title>
<style>
  body { font-family: -apple-system, sans-serif; background:#090e1c; color:#f3f6fe; padding:20px; max-width:480px; margin:auto; }
  h2 { margin-top:0; }
  select, input, button { width:100%; box-sizing:border-box; padding:12px; margin-top:10px; border-radius:8px; border:1px solid #2b3a63; background:#11192d; color:#fff; font-size:15px; }
  button { background:#e11d48; border:none; font-weight:600; cursor:pointer; }
</style>
</head>
<body>
  <h2>MIPO StreamTV Mobile Remote</h2>
  <select id="kind">
    <option value="source">Subscription / TVBox / M3U URL</option>
    <option value="play">Direct Stream URL</option>
    <option value="search">Search Keyword</option>
  </select>
  <input id="val" placeholder="Paste URL or keyword..." />
  <button onclick="send()">Push to Desktop</button>
  <p id="msg"></p>
<script>
async function send() {
  const kind = document.getElementById('kind').value;
  const value = document.getElementById('val').value;
  const r = await fetch('/push', { method:'POST', headers:{'Content-Type':'application/json'}, body: JSON.stringify({kind, value}) });
  document.getElementById('msg').innerText = r.ok ? 'Sent!' : 'Failed';
}
</script>
</body>
</html>"#;
    let hdr = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        html.len()
    );
    stream.write_all(hdr.as_bytes()).map_err(|e| e.to_string())?;
    stream.write_all(html.as_bytes()).map_err(|e| e.to_string())?;
    Ok(())
}

fn detect_lan_ip() -> Option<String> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("8.8.8.8:80").ok()?;
    match sock.local_addr().ok()?.ip() {
        IpAddr::V4(v4) => Some(v4.to_string()),
        IpAddr::V6(v6) => Some(v6.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lan_push_server_accepts_remote_push_and_stops() {
        let srv = LanPushServer::new();
        let ctx = RpcContext::new(Box::new(std::io::sink()));
        let captured = Arc::new(Mutex::new(Vec::<(String, String)>::new()));
        let cap_clone = Arc::clone(&captured);

        let st = srv
            .start(ctx, 0, move |k, v, _| {
                cap_clone.lock().unwrap().push((k, v));
            })
            .unwrap();
        assert!(st.running);

        let client = reqwest::blocking::Client::builder().no_proxy().build().unwrap();
        let res = client
            .post(format!("http://127.0.0.1:{}/push", st.port))
            .json(&json!({ "kind": "source", "value": "https://example.org/list.m3u" }))
            .send()
            .unwrap();
        assert_eq!(res.status().as_u16(), 200);

        let got = captured.lock().unwrap().clone();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].1, "https://example.org/list.m3u");
        srv.stop();
        assert!(!srv.status().running);
    }
}
