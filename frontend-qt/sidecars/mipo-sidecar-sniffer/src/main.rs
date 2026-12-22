//! MIPO Sniffer (`mipo.sniffer`) MAPS v4 native sidecar.
//! Local HTTP/1.1 & HTTPS CONNECT tunnel capture proxy with replay and HAR 1.2 export.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use mipo_sidecar_rpc::{
    RpcContext, RpcErr, SidecarHandler, normalize_local_path, now_iso_utc_ms, now_ms, serve_stdio,
};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use reqwest::{Method, Url};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::runtime::Runtime;
use tokio::sync::watch;

const MAX_BODY_PREVIEW_BYTES: usize = 256 * 1024;
const MAX_HEADER_BYTES: usize = 64 * 1024;

#[derive(Clone, Debug)]
struct CapturedFlow {
    id: i64,
    timestamp_ms: i64,
    timestamp_iso: String,
    method: String,
    protocol: String,
    host: String,
    port: u16,
    path: String,
    url: String,
    status: i64,
    status_text: String,
    content_type: String,
    req_bytes: i64,
    res_bytes: i64,
    duration_ms: f64,
    state: String,
    error: String,
    request_headers: String,
    request_body: String,
    response_headers: String,
    response_body: String,
    tls_sni_seen: bool,
}

impl CapturedFlow {
    fn summary_json(&self) -> Value {
        json!({
            "id": self.id,
            "timestampMs": self.timestamp_ms,
            "timestamp": self.timestamp_iso,
            "method": self.method,
            "protocol": self.protocol,
            "host": self.host,
            "port": self.port,
            "path": self.path,
            "url": self.url,
            "status": self.status,
            "statusText": self.status_text,
            "contentType": self.content_type,
            "reqBytes": self.req_bytes,
            "resBytes": self.res_bytes,
            "durationMs": self.duration_ms,
            "state": self.state,
            "error": self.error,
        })
    }

    fn detail_json(&self) -> Value {
        let mut v = self.summary_json();
        if let Some(obj) = v.as_object_mut() {
            obj.insert("requestHeaders".to_owned(), json!(self.request_headers));
            obj.insert("requestBody".to_owned(), json!(self.request_body));
            obj.insert("responseHeaders".to_owned(), json!(self.response_headers));
            obj.insert("responseBody".to_owned(), json!(self.response_body));
            obj.insert("tlsSniSeen".to_owned(), json!(self.tls_sni_seen));
        }
        v
    }
}

struct SnifferState {
    running: bool,
    port: u16,
    bind_address: String,
    max_flows: usize,
    next_flow_id: i64,
    last_error: String,
    flows: VecDeque<CapturedFlow>,
    stop_tx: Option<watch::Sender<bool>>,
}

impl Default for SnifferState {
    fn default() -> Self {
        Self {
            running: false,
            port: 8888,
            bind_address: "127.0.0.1".to_owned(),
            max_flows: 1000,
            next_flow_id: 1,
            last_error: String::new(),
            flows: VecDeque::new(),
            stop_tx: None,
        }
    }
}

impl SnifferState {
    fn status_json(&self) -> Value {
        json!({
            "running": self.running,
            "port": self.port,
            "bindAddress": self.bind_address,
            "proxyUrl": format!("http://127.0.0.1:{}", self.port),
            "flowCount": self.flows.len(),
            "maxFlows": self.max_flows,
            "lastError": self.last_error,
        })
    }

    fn append_flow(&mut self, mut flow: CapturedFlow) -> i64 {
        flow.id = self.next_flow_id;
        self.next_flow_id += 1;
        let id = flow.id;
        while self.flows.len() >= self.max_flows {
            self.flows.pop_front();
        }
        self.flows.push_back(flow);
        id
    }

    fn update_flow<F: FnOnce(&mut CapturedFlow)>(&mut self, id: i64, f: F) {
        for flow in self.flows.iter_mut().rev() {
            if flow.id == id {
                f(flow);
                return;
            }
        }
    }
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

fn decode_chunked_body(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < raw.len() && out.len() < MAX_BODY_PREVIEW_BYTES {
        let Some(rel_end) = raw[pos..].windows(2).position(|w| w == b"\r\n") else {
            break;
        };
        let line_end = pos + rel_end;
        let size_line = String::from_utf8_lossy(&raw[pos..line_end]);
        let size_hex = size_line.split(';').next().unwrap_or("").trim();
        let Ok(chunk_len) = usize::from_str_radix(size_hex, 16) else {
            break;
        };
        if chunk_len == 0 {
            break;
        }
        let data_start = line_end + 2;
        if data_start >= raw.len() {
            break;
        }
        let avail = raw.len() - data_start;
        let take = chunk_len.min(avail).min(MAX_BODY_PREVIEW_BYTES - out.len());
        out.extend_from_slice(&raw[data_start..data_start + take]);
        pos = data_start.saturating_add(chunk_len).saturating_add(2);
    }
    out
}

fn looks_text_content(content_type: &str, sample: &[u8]) -> bool {
    let ct = content_type.to_ascii_lowercase();
    if ct.contains("text/")
        || ct.contains("json")
        || ct.contains("xml")
        || ct.contains("javascript")
        || ct.contains("form-urlencoded")
        || ct.contains("html")
    {
        return true;
    }
    if sample.is_empty() {
        return true;
    }
    let n = sample.len().min(512);
    let non_printable = sample[..n]
        .iter()
        .filter(|&&c| c == 0 || c < 0x09 || (c > 0x0d && c < 0x20))
        .count();
    non_printable * 10 <= n
}

fn format_body_preview(bytes: &[u8], content_type: &str) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    if !looks_text_content(content_type, bytes) {
        let preview_slice = &bytes[..bytes.len().min(1024)];
        return format!(
            "[二进制负载 · {} 字节 · Base64 预览]\n{}",
            bytes.len(),
            B64.encode(preview_slice)
        );
    }
    let slice = &bytes[..bytes.len().min(MAX_BODY_PREVIEW_BYTES)];
    String::from_utf8_lossy(slice).into_owned()
}

fn schedule_flows_changed(
    notify_pending: &Arc<AtomicBool>,
    ctx: &RpcContext,
    rt_handle: &tokio::runtime::Handle,
) {
    if notify_pending
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_ok()
    {
        let flag = notify_pending.clone();
        let ctx_c = ctx.clone();
        rt_handle.spawn(async move {
            tokio::time::sleep(Duration::from_millis(60)).await;
            flag.store(false, Ordering::SeqCst);
            ctx_c.notify("flowsChanged", json!({}));
        });
    }
}

async fn handle_client(
    mut client: TcpStream,
    state: Arc<Mutex<SnifferState>>,
    notify_pending: Arc<AtomicBool>,
    ctx: RpcContext,
) {
    let rt_handle = tokio::runtime::Handle::current();
    let timer = Instant::now();
    let mut req_buf: Vec<u8> = Vec::with_capacity(4096);
    let mut tmp = [0u8; 8192];

    let header_end = loop {
        match client.read(&mut tmp).await {
            Ok(0) => return,
            Ok(n) => {
                req_buf.extend_from_slice(&tmp[..n]);
                if let Some(pos) = find_header_end(&req_buf) {
                    break pos;
                }
                if req_buf.len() > MAX_HEADER_BYTES {
                    return;
                }
            }
            Err(_) => return,
        }
    };

    let req_bytes_initial = req_buf.len() as i64;
    let header_raw = String::from_utf8_lossy(&req_buf[..header_end]).into_owned();
    let trailing = req_buf[header_end + 4..].to_vec();
    let mut lines = header_raw.lines();
    let Some(first_line) = lines.next() else {
        return;
    };
    let parts: Vec<&str> = first_line.trim().split_whitespace().collect();
    if parts.len() < 2 {
        return;
    }

    let method = parts[0].to_ascii_uppercase();
    let target_raw = parts[1].to_owned();
    let mut host_hdr = String::new();
    let mut content_type_hdr = String::new();
    let mut fwd_headers: Vec<(String, String)> = Vec::new();
    let mut header_lines: Vec<String> = Vec::new();
    let mut content_length: Option<usize> = None;

    for raw_line in lines {
        let clean = raw_line.trim();
        if clean.is_empty() {
            continue;
        }
        header_lines.push(clean.to_owned());
        let Some(colon) = clean.find(':') else {
            continue;
        };
        let name = clean[..colon].trim();
        let val = clean[colon + 1..].trim();
        let low = name.to_ascii_lowercase();
        if low == "host" {
            host_hdr = val.to_owned();
        }
        if low == "content-type" {
            content_type_hdr = val.to_owned();
        }
        if low == "content-length" {
            content_length = val.parse::<usize>().ok();
        }
        if matches!(
            low.as_str(),
            "proxy-connection" | "connection" | "proxy-authorization"
        ) {
            continue;
        }
        fwd_headers.push((name.to_owned(), val.to_owned()));
    }
    let req_headers_text = header_lines.join("\n");

    if method == "CONNECT" {
        let (mut target_host, target_port) = if let Some(sep) = target_raw.rfind(':') {
            let h = &target_raw[..sep];
            let p = target_raw[sep + 1..].parse::<u16>().unwrap_or(443);
            (h.to_owned(), if p == 0 { 443 } else { p })
        } else {
            (target_raw.clone(), 443)
        };
        if target_host.starts_with('[') && target_host.ends_with(']') && target_host.len() >= 2 {
            target_host = target_host[1..target_host.len() - 1].to_owned();
        }

        let flow = CapturedFlow {
            id: 0,
            timestamp_ms: now_ms(),
            timestamp_iso: now_iso_utc_ms(),
            method: "CONNECT".to_owned(),
            protocol: "HTTPS-TUNNEL".to_owned(),
            host: target_host.clone(),
            port: target_port,
            path: "(TLS 加密隧道)".to_owned(),
            url: format!("https://{target_host}:{target_port}"),
            status: 0,
            status_text: String::new(),
            content_type: String::new(),
            req_bytes: req_bytes_initial,
            res_bytes: 0,
            duration_ms: 0.0,
            state: "active".to_owned(),
            error: String::new(),
            request_headers: req_headers_text,
            request_body: String::new(),
            response_headers: String::new(),
            response_body: String::new(),
            tls_sni_seen: false,
        };
        let flow_id = state.lock().unwrap().append_flow(flow);
        schedule_flows_changed(&notify_pending, &ctx, &rt_handle);

        let connect_addr = format!("{target_host}:{target_port}");
        let mut upstream = match TcpStream::connect(&connect_addr).await {
            Ok(s) => s,
            Err(err) => {
                let err_s = err.to_string();
                {
                    let mut st = state.lock().unwrap();
                    st.update_flow(flow_id, |f| {
                        if f.status == 0 {
                            f.status = 502;
                        }
                        f.state = "error".to_owned();
                        f.error = err_s;
                    });
                }
                schedule_flows_changed(&notify_pending, &ctx, &rt_handle);
                let _ = client
                    .write_all(b"HTTP/1.1 502 Bad Gateway\r\nConnection: close\r\n\r\n")
                    .await;
                return;
            }
        };

        let _ = client
            .write_all(
                b"HTTP/1.1 200 Connection Established\r\nProxy-Agent: MIPO-Sniffer/1.0\r\n\r\n",
            )
            .await;
        let ms = round2(timer.elapsed().as_secs_f64() * 1000.0);
        {
            let mut st = state.lock().unwrap();
            st.update_flow(flow_id, |f| {
                f.status = 200;
                f.status_text = "Connection Established".to_owned();
                f.response_body =
                    "已建立端到端加密 TLS 隧道（透传模式，未解密密文负载）".to_owned();
                f.duration_ms = ms;
            });
        }
        schedule_flows_changed(&notify_pending, &ctx, &rt_handle);

        let (mut cr, mut cw) = client.split();
        let (mut ur, mut uw) = upstream.split();
        let mut req_total = req_bytes_initial;
        let mut res_total = 0i64;
        let mut sni_seen = false;
        let mut cbuf = [0u8; 16384];
        let mut ubuf = [0u8; 16384];

        let state_c = state.clone();
        let np_c = notify_pending.clone();
        let ctx_c = ctx.clone();
        let rt_c = rt_handle.clone();
        let c_to_u = async {
            loop {
                match cr.read(&mut cbuf).await {
                    Ok(0) | Err(_) => {
                        let _ = uw.shutdown().await;
                        break;
                    }
                    Ok(n) => {
                        req_total += n as i64;
                        if !sni_seen && cbuf[0] == 0x16 {
                            sni_seen = true;
                        }
                        if uw.write_all(&cbuf[..n]).await.is_err() {
                            break;
                        }
                        let ms_now = round2(timer.elapsed().as_secs_f64() * 1000.0);
                        {
                            let mut st = state_c.lock().unwrap();
                            st.update_flow(flow_id, |f| {
                                f.req_bytes = req_total;
                                f.duration_ms = ms_now;
                                if sni_seen {
                                    f.tls_sni_seen = true;
                                }
                            });
                        }
                        schedule_flows_changed(&np_c, &ctx_c, &rt_c);
                    }
                }
            }
        };

        let state_u = state.clone();
        let np_u = notify_pending.clone();
        let ctx_u = ctx.clone();
        let rt_u = rt_handle.clone();
        let u_to_c = async {
            loop {
                match ur.read(&mut ubuf).await {
                    Ok(0) | Err(_) => {
                        let _ = cw.shutdown().await;
                        break;
                    }
                    Ok(n) => {
                        res_total += n as i64;
                        if cw.write_all(&ubuf[..n]).await.is_err() {
                            break;
                        }
                        let ms_now = round2(timer.elapsed().as_secs_f64() * 1000.0);
                        {
                            let mut st = state_u.lock().unwrap();
                            st.update_flow(flow_id, |f| {
                                f.res_bytes = res_total;
                                f.duration_ms = ms_now;
                            });
                        }
                        schedule_flows_changed(&np_u, &ctx_u, &rt_u);
                    }
                }
            }
        };

        let _ = tokio::join!(c_to_u, u_to_c);
        let ms_end = round2(timer.elapsed().as_secs_f64() * 1000.0);
        {
            let mut st = state.lock().unwrap();
            st.update_flow(flow_id, |f| {
                if f.state == "active" {
                    f.state = "complete".to_owned();
                }
                f.duration_ms = ms_end;
            });
        }
        schedule_flows_changed(&notify_pending, &ctx, &rt_handle);
        return;
    }

    // Plain HTTP request forwarding
    let parsed_url = Url::parse(&target_raw).ok().filter(|u| !u.scheme().is_empty()).or_else(|| {
        let path_part = if target_raw.starts_with('/') {
            target_raw.clone()
        } else {
            format!("/{target_raw}")
        };
        Url::parse(&format!("http://{host_hdr}{path_part}")).ok()
    });
    let Some(parsed) = parsed_url else {
        return;
    };
    let target_host = parsed.host_str().unwrap_or("").to_owned();
    let target_port = parsed.port().unwrap_or(80);
    if target_host.is_empty() {
        return;
    }

    let mut req_path = parsed.path().to_owned();
    if req_path.is_empty() {
        req_path = "/".to_owned();
    }
    if let Some(q) = parsed.query() {
        req_path.push('?');
        req_path.push_str(q);
    }

    // If Content-Length specifies more body bytes than already buffered, read remaining body
    let mut full_req_body = trailing;
    let mut req_total = req_bytes_initial;
    if let Some(cl) = content_length {
        while full_req_body.len() < cl {
            let need = (cl - full_req_body.len()).min(tmp.len());
            match client.read(&mut tmp[..need]).await {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    req_total += n as i64;
                    full_req_body.extend_from_slice(&tmp[..n]);
                }
            }
        }
    }

    let mut outbound = Vec::with_capacity(512 + full_req_body.len());
    outbound.extend_from_slice(format!("{method} {req_path} HTTP/1.1\r\n").as_bytes());
    let mut has_host = false;
    for (k, v) in &fwd_headers {
        if k.eq_ignore_ascii_case("host") {
            has_host = true;
        }
        outbound.extend_from_slice(format!("{k}: {v}\r\n").as_bytes());
    }
    if !has_host {
        if target_port != 80 {
            outbound.extend_from_slice(format!("Host: {target_host}:{target_port}\r\n").as_bytes());
        } else {
            outbound.extend_from_slice(format!("Host: {target_host}\r\n").as_bytes());
        }
    }
    outbound.extend_from_slice(b"Connection: close\r\n\r\n");
    outbound.extend_from_slice(&full_req_body);

    let flow = CapturedFlow {
        id: 0,
        timestamp_ms: now_ms(),
        timestamp_iso: now_iso_utc_ms(),
        method: method.clone(),
        protocol: "HTTP".to_owned(),
        host: target_host.clone(),
        port: target_port,
        path: req_path,
        url: parsed.to_string(),
        status: 0,
        status_text: String::new(),
        content_type: String::new(),
        req_bytes: req_total,
        res_bytes: 0,
        duration_ms: 0.0,
        state: "active".to_owned(),
        error: String::new(),
        request_headers: req_headers_text,
        request_body: format_body_preview(&full_req_body, &content_type_hdr),
        response_headers: String::new(),
        response_body: String::new(),
        tls_sni_seen: false,
    };
    let flow_id = state.lock().unwrap().append_flow(flow);
    schedule_flows_changed(&notify_pending, &ctx, &rt_handle);

    let addr = format!("{target_host}:{target_port}");
    let mut upstream = match TcpStream::connect(&addr).await {
        Ok(s) => s,
        Err(err) => {
            let err_s = err.to_string();
            {
                let mut st = state.lock().unwrap();
                st.update_flow(flow_id, |f| {
                    f.status = 502;
                    f.state = "error".to_owned();
                    f.error = err_s;
                });
            }
            schedule_flows_changed(&notify_pending, &ctx, &rt_handle);
            let _ = client
                .write_all(b"HTTP/1.1 502 Bad Gateway\r\nConnection: close\r\n\r\n")
                .await;
            return;
        }
    };

    if let Err(err) = upstream.write_all(&outbound).await {
        let err_s = err.to_string();
        {
            let mut st = state.lock().unwrap();
            st.update_flow(flow_id, |f| {
                f.status = 502;
                f.state = "error".to_owned();
                f.error = err_s;
            });
        }
        schedule_flows_changed(&notify_pending, &ctx, &rt_handle);
        return;
    }

    let mut res_buf: Vec<u8> = Vec::new();
    let mut res_total: i64 = 0;
    let max_cap = MAX_HEADER_BYTES + MAX_BODY_PREVIEW_BYTES;
    let mut buf = [0u8; 16384];
    loop {
        match upstream.read(&mut buf).await {
            Ok(0) => break,
            Ok(n) => {
                res_total += n as i64;
                if res_buf.len() < max_cap {
                    let take = n.min(max_cap - res_buf.len());
                    res_buf.extend_from_slice(&buf[..take]);
                }
                if client.write_all(&buf[..n]).await.is_err() {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    let _ = client.shutdown().await;

    let mut status_code = 0i64;
    let mut status_text = String::new();
    let mut res_hdrs = String::new();
    let mut res_ct = String::new();
    let mut chunked = false;
    let mut body_bytes: Vec<u8> = Vec::new();

    if let Some(end) = find_header_end(&res_buf) {
        let htext = String::from_utf8_lossy(&res_buf[..end]).into_owned();
        let mut hlines = htext.lines();
        if let Some(sline) = hlines.next() {
            let trimmed = sline.trim();
            if let Some(sp1) = trimmed.find(' ') {
                let rest = trimmed[sp1 + 1..].trim();
                if let Some(sp2) = rest.find(' ') {
                    status_code = rest[..sp2].parse::<i64>().unwrap_or(0);
                    status_text = rest[sp2 + 1..].trim().to_owned();
                } else {
                    status_code = rest.parse::<i64>().unwrap_or(0);
                }
            }
        }
        let mut out_lines = Vec::new();
        for l in hlines {
            let clean = l.trim();
            if clean.is_empty() {
                continue;
            }
            out_lines.push(clean.to_owned());
            if let Some(c) = clean.find(':') {
                let k = clean[..c].trim().to_ascii_lowercase();
                let v = clean[c + 1..].trim();
                if k == "content-type" {
                    res_ct = v.to_owned();
                }
                if k == "transfer-encoding" && v.to_ascii_lowercase().contains("chunked") {
                    chunked = true;
                }
            }
        }
        res_hdrs = out_lines.join("\n");
        body_bytes = res_buf[end + 4..].to_vec();
        if chunked {
            body_bytes = decode_chunked_body(&body_bytes);
        }
    }

    let ms = round2(timer.elapsed().as_secs_f64() * 1000.0);
    {
        let mut st = state.lock().unwrap();
        st.update_flow(flow_id, |f| {
            f.status = status_code;
            f.status_text = status_text;
            f.content_type = res_ct.clone();
            f.res_bytes = res_total;
            f.duration_ms = ms;
            f.response_headers = res_hdrs;
            f.response_body = format_body_preview(&body_bytes, &res_ct);
            f.state = "complete".to_owned();
        });
    }
    schedule_flows_changed(&notify_pending, &ctx, &rt_handle);
}

struct SnifferSidecar {
    rt: Runtime,
    state: Arc<Mutex<SnifferState>>,
    notify_pending: Arc<AtomicBool>,
    replay_client: reqwest::Client,
}

impl SnifferSidecar {
    fn new() -> Self {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .worker_threads(4)
            .thread_name("mipo-sniffer")
            .build()
            .expect("tokio runtime");
        let replay_client = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(15))
            .build()
            .expect("reqwest replay client");
        Self {
            rt,
            state: Arc::new(Mutex::new(SnifferState::default())),
            notify_pending: Arc::new(AtomicBool::new(false)),
            replay_client,
        }
    }

    fn start(&self, ctx: &RpcContext, config: &Value) -> Value {
        {
            let st = self.state.lock().unwrap();
            if st.running {
                let mut out = st.status_json();
                if let Some(obj) = out.as_object_mut() {
                    obj.insert("ok".to_owned(), Value::Bool(true));
                }
                return out;
            }
        }

        let req_port = config["port"].as_i64().unwrap_or(8888).clamp(0, 65535) as u16;
        let bind_all = config["bindAll"].as_bool().unwrap_or(false);
        let max_flows = config["maxFlows"].as_i64().unwrap_or(1000).clamp(50, 2000) as usize;
        let bind_addr = if bind_all { "0.0.0.0" } else { "127.0.0.1" };
        let listen_spec = format!("{bind_addr}:{req_port}");

        let listener = match self.rt.block_on(TcpListener::bind(&listen_spec)) {
            Ok(l) => l,
            Err(err) => {
                let msg = err.to_string();
                self.state.lock().unwrap().last_error = msg.clone();
                return json!({
                    "ok": false,
                    "code": "LISTEN_FAILED",
                    "message": format!("无法监听抓包代理端口：{msg}")
                });
            }
        };
        let actual_port = listener.local_addr().map(|a| a.port()).unwrap_or(req_port);
        let (stop_tx, mut stop_rx) = watch::channel(false);

        let status = {
            let mut st = self.state.lock().unwrap();
            st.running = true;
            st.port = actual_port;
            st.bind_address = bind_addr.to_owned();
            st.max_flows = max_flows;
            st.last_error.clear();
            st.stop_tx = Some(stop_tx);
            st.status_json()
        };

        let state_arc = self.state.clone();
        let np_arc = self.notify_pending.clone();
        let ctx_clone = ctx.clone();

        self.rt.spawn(async move {
            loop {
                tokio::select! {
                    biased;
                    _ = stop_rx.changed() => {
                        if *stop_rx.borrow() {
                            break;
                        }
                    }
                    accepted = listener.accept() => {
                        match accepted {
                            Ok((stream, _)) => {
                                let st_c = state_arc.clone();
                                let np_c = np_arc.clone();
                                let ctx_c = ctx_clone.clone();
                                tokio::spawn(handle_client(stream, st_c, np_c, ctx_c));
                            }
                            Err(_) => break,
                        }
                    }
                }
            }
        });

        ctx.notify("stateChanged", status.clone());
        let mut out = status;
        if let Some(obj) = out.as_object_mut() {
            obj.insert("ok".to_owned(), Value::Bool(true));
        }
        out
    }

    fn stop(&self, ctx: &RpcContext) -> Value {
        let (was_running, status) = {
            let mut st = self.state.lock().unwrap();
            let was = st.running;
            if let Some(tx) = st.stop_tx.take() {
                let _ = tx.send(true);
            }
            st.running = false;
            (was, st.status_json())
        };
        if was_running {
            ctx.notify("stateChanged", status.clone());
        }
        let mut out = status;
        if let Some(obj) = out.as_object_mut() {
            obj.insert("ok".to_owned(), Value::Bool(true));
        }
        out
    }

    fn status(&self) -> Value {
        self.state.lock().unwrap().status_json()
    }

    fn list_flows(&self, filter: &str, method: &str, status_group: &str) -> Value {
        let needle = filter.trim().to_ascii_lowercase();
        let m_filter = method.trim().to_ascii_uppercase();
        let s_filter = status_group.trim().to_ascii_lowercase();
        let st = self.state.lock().unwrap();
        let mut out = Vec::new();
        for f in st.flows.iter().rev() {
            if !m_filter.is_empty() && m_filter != "ALL" && f.method != m_filter {
                continue;
            }
            if !s_filter.is_empty() && s_filter != "all" {
                if s_filter == "2xx" && !(200..300).contains(&f.status) {
                    continue;
                }
                if s_filter == "3xx" && !(300..400).contains(&f.status) {
                    continue;
                }
                if s_filter == "4xx" && !(400..500).contains(&f.status) {
                    continue;
                }
                if s_filter == "5xx" && f.status < 500 && f.error.is_empty() {
                    continue;
                }
            }
            if !needle.is_empty() {
                let hay = format!("{} {} {} {}", f.url, f.host, f.path, f.content_type)
                    .to_ascii_lowercase();
                if !hay.contains(&needle) {
                    continue;
                }
            }
            out.push(f.summary_json());
        }
        Value::Array(out)
    }

    fn flow_detail(&self, id: i64) -> Value {
        let st = self.state.lock().unwrap();
        for f in &st.flows {
            if f.id == id {
                return f.detail_json();
            }
        }
        json!({})
    }

    fn clear_flows(&self, ctx: &RpcContext) -> Value {
        self.state.lock().unwrap().flows.clear();
        ctx.notify("flowsChanged", json!({}));
        json!({ "ok": true })
    }

    fn replay_flow(&self, ctx: &RpcContext, id: i64) -> Value {
        let target = {
            let st = self.state.lock().unwrap();
            st.flows.iter().find(|f| f.id == id).cloned()
        };
        let Some(target) = target else {
            return json!({
                "ok": false,
                "code": "FLOW_NOT_FOUND",
                "message": "未找到要重放的抓包记录"
            });
        };
        if target.protocol != "HTTP" {
            return json!({
                "ok": false,
                "code": "TUNNEL_REPLAY_UNSUPPORTED",
                "message": "HTTPS 透传隧道请求无法直接明文重放，仅支持 HTTP 请求重放"
            });
        }

        let method = Method::from_bytes(target.method.as_bytes()).unwrap_or(Method::GET);
        let mut hdrs = HeaderMap::new();
        for line in target.request_headers.lines() {
            let trimmed = line.trim();
            if let Some(idx) = trimmed.find(':') {
                let k = trimmed[..idx].trim();
                let v = trimmed[idx + 1..].trim();
                let low = k.to_ascii_lowercase();
                if matches!(low.as_str(), "host" | "content-length" | "connection") {
                    continue;
                }
                if let (Ok(hn), Ok(hv)) = (
                    HeaderName::from_bytes(k.as_bytes()),
                    HeaderValue::from_str(v),
                ) {
                    hdrs.insert(hn, hv);
                }
            }
        }

        let client = self.replay_client.clone();
        let url = target.url.clone();
        let body = target.request_body.clone().into_bytes();
        let timer = Instant::now();

        let (status_code, reason, err_text, res_bytes, ct, res_hdr_lines) =
            self.rt.block_on(async move {
                let mut rb = client.request(method.clone(), &url).headers(hdrs);
                if !body.is_empty() && !matches!(method, Method::GET | Method::HEAD) {
                    rb = rb.body(body);
                }
                match rb.send().await {
                    Ok(resp) => {
                        let code = resp.status().as_u16() as i64;
                        let reason = resp
                            .status()
                            .canonical_reason()
                            .unwrap_or("")
                            .to_owned();
                        let ct = resp
                            .headers()
                            .get(reqwest::header::CONTENT_TYPE)
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or("")
                            .to_owned();
                        let mut rh = Vec::new();
                        for (k, v) in resp.headers() {
                            if let Ok(vs) = v.to_str() {
                                rh.push(format!("{k}: {vs}"));
                            }
                        }
                        match resp.bytes().await {
                            Ok(b) => (code, reason, String::new(), b.to_vec(), ct, rh),
                            Err(e) => (code, reason, e.to_string(), Vec::new(), ct, rh),
                        }
                    }
                    Err(e) => (0, String::new(), e.to_string(), Vec::new(), String::new(), Vec::new()),
                }
            });

        let ms = round2(timer.elapsed().as_secs_f64() * 1000.0);
        let mut replay_entry = target;
        replay_entry.timestamp_ms = now_ms();
        replay_entry.timestamp_iso = now_iso_utc_ms();
        replay_entry.status = status_code;
        replay_entry.status_text = reason;
        replay_entry.content_type = ct.clone();
        replay_entry.res_bytes = res_bytes.len() as i64;
        replay_entry.duration_ms = ms;
        replay_entry.response_headers = res_hdr_lines.join("\n");
        replay_entry.response_body = format_body_preview(&res_bytes, &ct);
        replay_entry.state = if err_text.is_empty() {
            "complete".to_owned()
        } else {
            "error".to_owned()
        };
        replay_entry.error = err_text.clone();

        let new_id = self.state.lock().unwrap().append_flow(replay_entry);
        ctx.notify("flowsChanged", json!({}));

        json!({
            "ok": err_text.is_empty(),
            "flowId": new_id,
            "status": status_code,
            "durationMs": ms,
            "error": err_text,
        })
    }

    fn export_har(&self, file_path: &str) -> Value {
        let path = normalize_local_path(file_path);
        if path.is_empty() {
            return json!({
                "ok": false,
                "code": "INVALID_PATH",
                "message": "请先选择 HAR 导出路径"
            });
        }
        let dest = Path::new(&path);
        if let Some(parent) = dest.parent()
            && !parent.as_os_str().is_empty()
        {
            let _ = fs::create_dir_all(parent);
        }

        let to_har_headers = |raw: &str| -> Vec<Value> {
            raw.lines()
                .filter_map(|line| {
                    let idx = line.find(':')?;
                    let name = line[..idx].trim();
                    if name.is_empty() {
                        return None;
                    }
                    Some(json!({
                        "name": name,
                        "value": line[idx + 1..].trim()
                    }))
                })
                .collect()
        };

        let entries: Vec<Value> = {
            let st = self.state.lock().unwrap();
            st.flows
                .iter()
                .map(|f| {
                    json!({
                        "startedDateTime": f.timestamp_iso,
                        "time": f.duration_ms,
                        "request": {
                            "method": f.method,
                            "url": f.url,
                            "httpVersion": "HTTP/1.1",
                            "headers": to_har_headers(&f.request_headers),
                            "headersSize": -1,
                            "bodySize": f.req_bytes,
                            "postData": {
                                "mimeType": "text/plain",
                                "text": f.request_body
                            }
                        },
                        "response": {
                            "status": f.status,
                            "statusText": f.status_text,
                            "httpVersion": "HTTP/1.1",
                            "headers": to_har_headers(&f.response_headers),
                            "content": {
                                "size": f.res_bytes,
                                "mimeType": f.content_type,
                                "text": f.response_body
                            },
                            "headersSize": -1,
                            "bodySize": f.res_bytes
                        },
                        "timings": {
                            "send": 0,
                            "wait": f.duration_ms,
                            "receive": 0
                        }
                    })
                })
                .collect()
        };

        let count = entries.len();
        let har = json!({
            "log": {
                "version": "1.2",
                "creator": {
                    "name": "MIPO Sniffer",
                    "version": "1.0.0"
                },
                "entries": entries
            }
        });
        let text = serde_json::to_string_pretty(&har).unwrap_or_else(|_| "{}".to_owned());
        if let Err(err) = fs::write(dest, text.as_bytes()) {
            return json!({
                "ok": false,
                "code": "WRITE_FAILED",
                "message": format!("无法写入 HAR 文件：{err}")
            });
        }
        json!({
            "ok": true,
            "path": path,
            "count": count
        })
    }
}

impl SidecarHandler for SnifferSidecar {
    fn handle(&self, ctx: &RpcContext, method: &str, params: Value) -> Result<Value, RpcErr> {
        match method {
            "start" => Ok(self.start(ctx, params.get("config").unwrap_or(&params))),
            "stop" => Ok(self.stop(ctx)),
            "status" => Ok(self.status()),
            "listFlows" => Ok(self.list_flows(
                params["filter"].as_str().unwrap_or(""),
                params["method"].as_str().unwrap_or(""),
                params["statusGroup"].as_str().unwrap_or(""),
            )),
            "flowDetail" => Ok(self.flow_detail(params["id"].as_i64().unwrap_or(0))),
            "clearFlows" => Ok(self.clear_flows(ctx)),
            "replayFlow" => Ok(self.replay_flow(ctx, params["id"].as_i64().unwrap_or(0))),
            "exportHar" => {
                let fp = params["filePath"]
                    .as_str()
                    .or_else(|| params["path"].as_str())
                    .unwrap_or("");
                Ok(self.export_har(fp))
            }
            "app.invoke" => {
                let action = params["action"].as_str().unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
                match action {
                    "sniffer.start" => Ok(self.start(ctx, &args)),
                    "sniffer.stop" => Ok(self.stop(ctx)),
                    "sniffer.list_flows" => Ok(json!({
                        "ok": true,
                        "flows": self.list_flows(
                            args["filter"].as_str().unwrap_or(""),
                            args["method"].as_str().unwrap_or(""),
                            args["statusGroup"].as_str().unwrap_or(""),
                        )
                    })),
                    "sniffer.export_har" => Ok(self.export_har(
                        args["filePath"]
                            .as_str()
                            .or_else(|| args["path"].as_str())
                            .unwrap_or(""),
                    )),
                    _ => Err(RpcErr::new(
                        "ACTION_NOT_SUPPORTED",
                        format!("Unsupported sniffer action: {action}"),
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
        if let Some(tx) = st.stop_tx.take() {
            let _ = tx.send(true);
        }
        st.running = false;
    }
}

fn main() {
    serve_stdio(SnifferSidecar::new());
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::{TcpListener as StdTcpListener, TcpStream as StdTcpStream};

    #[test]
    fn sniffer_captures_http_replays_and_exports_har() {
        let upstream = StdTcpListener::bind("127.0.0.1:0").unwrap();
        let up_port = upstream.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in upstream.incoming().flatten() {
                std::thread::spawn(move || {
                    let mut s = stream;
                    let mut buf = [0u8; 2048];
                    let _ = s.read(&mut buf);
                    let resp = "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 10\r\nConnection: close\r\n\r\nok-sniffer";
                    let _ = s.write_all(resp.as_bytes());
                });
            }
        });

        let sidecar = SnifferSidecar::new();
        let ctx = RpcContext::new(Box::new(Vec::<u8>::new()));
        let started = sidecar.start(&ctx, &json!({ "port": 0 }));
        assert_eq!(started["ok"], true);
        let proxy_port = started["port"].as_u64().unwrap() as u16;
        assert!(proxy_port > 0);

        let mut client = StdTcpStream::connect(("127.0.0.1", proxy_port)).unwrap();
        let raw_req = format!(
            "GET http://127.0.0.1:{up_port}/hello?x=1 HTTP/1.1\r\nHost: 127.0.0.1:{up_port}\r\nUser-Agent: SnifferTest/1.0\r\n\r\n"
        );
        client.write_all(raw_req.as_bytes()).unwrap();
        let mut resp_str = String::new();
        let _ = client.read_to_string(&mut resp_str);
        assert!(resp_str.contains("ok-sniffer"));

        let deadline = Instant::now() + Duration::from_secs(3);
        let flow_id = loop {
            let list = sidecar.list_flows("", "", "");
            if let Some(arr) = list.as_array()
                && !arr.is_empty()
                && arr[0]["status"].as_i64().unwrap_or(0) == 200
            {
                assert_eq!(arr[0]["method"], "GET");
                break arr[0]["id"].as_i64().unwrap();
            }
            assert!(Instant::now() < deadline, "sniffer capture timeout");
            std::thread::sleep(Duration::from_millis(20));
        };

        let detail = sidecar.flow_detail(flow_id);
        assert!(
            detail["responseBody"]
                .as_str()
                .unwrap_or("")
                .contains("ok-sniffer")
        );

        let replayed = sidecar.replay_flow(&ctx, flow_id);
        assert_eq!(replayed["ok"], true);
        assert_eq!(replayed["status"], 200);

        let tmp = tempfile::tempdir().unwrap();
        let har_path = tmp.path().join("capture.har");
        let exp = sidecar.export_har(har_path.to_str().unwrap());
        assert_eq!(exp["ok"], true);
        let har_val: Value =
            serde_json::from_str(&fs::read_to_string(&har_path).unwrap()).unwrap();
        assert!(har_val["log"]["entries"].as_array().unwrap().len() >= 2);
        let _ = sidecar.stop(&ctx);
    }
}
