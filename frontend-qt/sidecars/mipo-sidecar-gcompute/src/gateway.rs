use crate::parsers::{
    build_llm_python_script, build_media_python_script, diagnose_colab_error,
    extract_lost_session_name, extract_marked_json, sanitize_session_name, strip_ansi,
};
use crate::timeutil::{
    format_hms, format_md_hms, format_ymd, format_ymd_hm, generate_hex_token, now_ms, now_secs,
};
use base64::Engine;
use mipo_sidecar_rpc::{RpcContext, find_binary};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

const MAX_AUDIT_LOGS: usize = 60;
const MAX_HTTP_BODY_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiKeyRecord {
    id: String,
    key: String,
    label: String,
    #[serde(default = "default_true")]
    enabled: bool,
    #[serde(default = "default_true")]
    allow_chat: bool,
    #[serde(default = "default_true")]
    allow_media: bool,
    #[serde(default = "default_rpm")]
    rpm_limit: i64,
    #[serde(default = "default_daily")]
    daily_quota: i64,
    #[serde(default)]
    expires_at_ms: i64,
    #[serde(default)]
    created_at_ms: i64,
    #[serde(default)]
    last_used_at_ms: i64,
    #[serde(default)]
    total_requests: i64,
    #[serde(default)]
    today_requests: i64,
    #[serde(default)]
    today_date: String,
    #[serde(skip)]
    recent_minute_hits: VecDeque<i64>,
}

fn default_true() -> bool {
    true
}
fn default_rpm() -> i64 {
    20
}
fn default_daily() -> i64 {
    200
}

#[derive(Debug, Clone)]
struct VideoJobState {
    id: String,
    status: String,
    model: String,
    created_at_sec: i64,
    finished_at_sec: i64,
    local_file_path: String,
    error: String,
    file_token: String,
}

struct PendingJob {
    job_id: String,
    kind: String, // "chat" | "image" | "video"
    key_label: String,
    client_ip: String,
    model: String,
    path: String,
    stream: bool,
    started_at_ms: i64,
    payload: Value,
    stream_sock: Option<TcpStream>,
}

/// Optional deterministic test executor mode (used by unit tests & CTest without calling real `colab`).
#[derive(Debug, Clone, Default)]
pub enum TestExecMode {
    #[default]
    RealColab,
    /// Echoes mock chat reply ("Hello from mocked Colab GPU: <modelId>") and returns session_lost if first msg == "trigger-dead".
    MockEcho,
}

pub type ColabEnvProvider = Arc<dyn Fn() -> (Vec<String>, HashMap<String, String>) + Send + Sync>;
pub type PruneSessionFn = Arc<dyn Fn(&str) + Send + Sync>;

struct GatewayInner {
    data_dir: PathBuf,
    rpc_ctx: Option<RpcContext>,
    env_provider: Option<ColabEnvProvider>,
    prune_session: Option<PruneSessionFn>,

    // Preview server
    preview_running: Arc<AtomicBool>,
    preview_port: u16,
    preview_token: String,
    preview_registry: HashMap<String, Value>,

    // Gateway server
    gateway_running: Arc<AtomicBool>,
    gateway_port: u16,
    bind_lan: bool,
    configured_port: u16,
    session_name: String,
    default_model_id: String,
    quantization: String,
    trust_remote_code: bool,
    hf_token: String,

    // Tunnel
    tunnel_child: Option<Child>,
    public_tunnel_url: String,
    tunnel_error: String,

    // Keys, logs, jobs
    api_keys: Vec<ApiKeyRecord>,
    request_logs: VecDeque<Value>,
    job_queue: VecDeque<PendingJob>,
    worker_busy: bool,
    worker_started: bool,
    video_jobs: HashMap<String, VideoJobState>,
    shared_files_by_id: HashMap<String, String>,
    shared_file_tokens: HashMap<String, String>,

    test_mode: TestExecMode,
    last_observed_trust_remote_code: Option<bool>,
}

#[derive(Clone)]
pub struct ColabApiGateway {
    inner: Arc<(Mutex<GatewayInner>, Condvar)>,
}

impl ColabApiGateway {
    pub fn new(
        data_dir: PathBuf,
        rpc_ctx: Option<RpcContext>,
        env_provider: Option<ColabEnvProvider>,
        prune_session: Option<PruneSessionFn>,
    ) -> Self {
        let inner = GatewayInner {
            data_dir,
            rpc_ctx,
            env_provider,
            prune_session,
            preview_running: Arc::new(AtomicBool::new(false)),
            preview_port: 0,
            preview_token: generate_hex_token(20),
            preview_registry: HashMap::new(),
            gateway_running: Arc::new(AtomicBool::new(false)),
            gateway_port: 0,
            bind_lan: false,
            configured_port: 8787,
            session_name: String::new(),
            default_model_id: "Qwen/Qwen2.5-7B-Instruct".to_owned(),
            quantization: "auto".to_owned(),
            trust_remote_code: false,
            hf_token: String::new(),
            tunnel_child: None,
            public_tunnel_url: String::new(),
            tunnel_error: String::new(),
            api_keys: Vec::new(),
            request_logs: VecDeque::new(),
            job_queue: VecDeque::new(),
            worker_busy: false,
            worker_started: false,
            video_jobs: HashMap::new(),
            shared_files_by_id: HashMap::new(),
            shared_file_tokens: HashMap::new(),
            test_mode: TestExecMode::RealColab,
            last_observed_trust_remote_code: None,
        };
        let gw = Self {
            inner: Arc::new((Mutex::new(inner), Condvar::new())),
        };
        gw.load_state();
        gw
    }

    pub fn set_rpc_ctx(&self, ctx: RpcContext) {
        let mut guard = self.inner.0.lock().unwrap();
        guard.rpc_ctx = Some(ctx);
    }

    pub fn set_test_exec_mode(&self, mode: TestExecMode) {
        let mut guard = self.inner.0.lock().unwrap();
        guard.test_mode = mode;
        guard.last_observed_trust_remote_code = None;
    }

    pub fn last_observed_trust_remote_code(&self) -> Option<bool> {
        self.inner.0.lock().unwrap().last_observed_trust_remote_code
    }

    fn emit_changed(&self) {
        let ctx = self.inner.0.lock().unwrap().rpc_ctx.clone();
        if let Some(c) = ctx {
            c.notify("gatewayChanged", json!({}));
        }
    }

    fn config_file_path(data_dir: &Path) -> PathBuf {
        data_dir.join("mipo-colab-api-gateway.json")
    }

    fn preview_cache_dir(data_dir: &Path) -> PathBuf {
        let dir = data_dir.join("colab_previews");
        let _ = fs::create_dir_all(&dir);
        dir
    }

    fn load_state(&self) {
        let path = {
            let g = self.inner.0.lock().unwrap();
            Self::config_file_path(&g.data_dir)
        };
        let Ok(meta) = fs::metadata(&path) else {
            return;
        };
        if meta.len() > 2 * 1024 * 1024 {
            return;
        }
        let Ok(raw) = fs::read(&path) else {
            return;
        };
        let Ok(root) = serde_json::from_slice::<Value>(&raw) else {
            return;
        };
        let Some(obj) = root.as_object() else {
            return;
        };
        let mut g = self.inner.0.lock().unwrap();
        g.bind_lan = obj.get("bindLan").and_then(Value::as_bool).unwrap_or(false);
        if let Some(p) = obj.get("port").and_then(Value::as_u64)
            && (1024..=65535).contains(&p)
        {
            g.configured_port = p as u16;
        }
        if let Some(m) = obj
            .get("defaultModelId")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            g.default_model_id = m.to_owned();
        }
        if let Some(q) = obj
            .get("quantization")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            g.quantization = q.to_owned();
        }
        g.trust_remote_code = obj
            .get("trustRemoteCode")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        g.api_keys.clear();
        if let Some(arr) = obj.get("apiKeys").and_then(Value::as_array) {
            for item in arr {
                if let Ok(rec) = serde_json::from_value::<ApiKeyRecord>(item.clone())
                    && !rec.id.is_empty()
                    && !rec.key.is_empty()
                {
                    g.api_keys.push(rec);
                }
            }
        }
    }

    fn save_state_locked(g: &GatewayInner) {
        let path = Self::config_file_path(&g.data_dir);
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let root = json!({
            "bindLan": g.bind_lan,
            "port": g.configured_port,
            "defaultModelId": g.default_model_id,
            "quantization": g.quantization,
            "trustRemoteCode": g.trust_remote_code,
            "apiKeys": g.api_keys,
        });
        if let Ok(bytes) = serde_json::to_vec_pretty(&root) {
            let tmp = path.with_extension("json.tmp");
            if fs::write(&tmp, &bytes).is_ok() {
                let _ = fs::rename(&tmp, &path);
            }
        }
    }

    pub fn ensure_preview_server(&self) -> bool {
        let mut g = self.inner.0.lock().unwrap();
        if g.preview_running.load(Ordering::SeqCst) && g.preview_port > 0 {
            return true;
        }
        let Ok(listener) = TcpListener::bind(("127.0.0.1", 0)) else {
            return false;
        };
        let Ok(addr) = listener.local_addr() else {
            return false;
        };
        let _ = listener.set_nonblocking(true);
        let running = Arc::new(AtomicBool::new(true));
        g.preview_running = running.clone();
        g.preview_port = addr.port();
        drop(g);

        let gw = self.clone();
        thread::spawn(move || {
            while running.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
                        let gw2 = gw.clone();
                        thread::spawn(move || {
                            gw2.handle_preview_connection(stream);
                        });
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(20));
                    }
                    Err(_) => break,
                }
            }
        });
        true
    }

    pub fn preview_page_url(&self, output_id: &str) -> String {
        let g = self.inner.0.lock().unwrap();
        if !g.preview_running.load(Ordering::SeqCst) || g.preview_port == 0 {
            return String::new();
        }
        format!(
            "http://127.0.0.1:{}/preview/{}?token={}",
            g.preview_port,
            percent_encode(output_id),
            g.preview_token
        )
    }

    pub fn preview_media_url(&self, output_id: &str) -> String {
        let g = self.inner.0.lock().unwrap();
        if !g.preview_running.load(Ordering::SeqCst) || g.preview_port == 0 {
            return String::new();
        }
        format!(
            "http://127.0.0.1:{}/preview/{}/media?token={}",
            g.preview_port,
            percent_encode(output_id),
            g.preview_token
        )
    }

    pub fn register_preview_file(&self, output_id: &str, meta: Value) {
        if output_id.is_empty() {
            return;
        }
        let mut g = self.inner.0.lock().unwrap();
        g.preview_registry.insert(output_id.to_owned(), meta);
    }

    pub fn status(&self) -> Value {
        let g = self.inner.0.lock().unwrap();
        let running = g.gateway_running.load(Ordering::SeqCst) && g.gateway_port > 0;
        let listen_port = if running {
            g.gateway_port
        } else {
            g.configured_port
        };
        let local_base = format!("http://127.0.0.1:{listen_port}/v1");
        let lan_ips = detect_lan_ipv4s();
        let lan_bases: Vec<String> = if g.bind_lan {
            lan_ips
                .iter()
                .map(|ip| format!("http://{ip}:{listen_port}/v1"))
                .collect()
        } else {
            Vec::new()
        };
        let cloudflared_bin = find_cloudflared_binary()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();
        let tunnel_running = g.tunnel_child.is_some();
        let public_base = if g.public_tunnel_url.is_empty() {
            String::new()
        } else {
            format!("{}/v1", g.public_tunnel_url)
        };
        json!({
            "running": running,
            "bindLan": g.bind_lan,
            "port": listen_port,
            "sessionName": g.session_name,
            "defaultModelId": g.default_model_id,
            "quantization": g.quantization,
            "trustRemoteCode": g.trust_remote_code,
            "localBaseUrl": local_base,
            "lanBaseUrls": lan_bases,
            "lanIps": lan_ips,
            "tunnelRunning": tunnel_running,
            "publicBaseUrl": public_base,
            "publicOrigin": g.public_tunnel_url,
            "tunnelError": g.tunnel_error,
            "cloudflaredInstalled": !cloudflared_bin.is_empty(),
            "cloudflaredPath": cloudflared_bin,
            "workerBusy": g.worker_busy,
            "queueLength": g.job_queue.len(),
            "apiKeys": Self::list_api_keys_locked(&g),
            "requestLogs": g.request_logs.iter().cloned().collect::<Vec<_>>(),
        })
    }

    pub fn start_gateway(&self, config: &Value) -> Value {
        let mut g = self.inner.0.lock().unwrap();
        if let Some(v) = config.get("bindLan").and_then(Value::as_bool) {
            g.bind_lan = v;
        }
        if let Some(p) = config.get("port").and_then(Value::as_u64)
            && (p == 0 || (1024..=65535).contains(&p))
        {
            g.configured_port = p as u16;
        }
        if let Some(s) = config.get("sessionName").and_then(Value::as_str) {
            g.session_name = sanitize_session_name(s);
        }
        if let Some(m) = config
            .get("defaultModelId")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            g.default_model_id = m.to_owned();
        }
        if let Some(q) = config
            .get("quantization")
            .and_then(Value::as_str)
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
        {
            g.quantization = q;
        }
        if let Some(t) = config.get("trustRemoteCode").and_then(Value::as_bool) {
            g.trust_remote_code = t;
        }
        if let Some(hf) = config.get("hfToken").and_then(Value::as_str) {
            g.hf_token = hf.trim().to_owned();
        }

        if g.session_name.is_empty() && matches!(g.test_mode, TestExecMode::RealColab) {
            return json!({
                "ok": false,
                "error": "请先创建并选择一个活跃的云端 GPU 会话，再启动算力 API 网关",
            });
        }

        // Stop previous listener if any
        g.gateway_running.store(false, Ordering::SeqCst);
        g.gateway_port = 0;

        let bind_host = if g.bind_lan { "0.0.0.0" } else { "127.0.0.1" };
        let req_port = g.configured_port;
        let listener = match TcpListener::bind((bind_host, req_port)) {
            Ok(l) => l,
            Err(e) => {
                return json!({
                    "ok": false,
                    "error": format!("无法监听端口 {req_port}：{e}"),
                });
            }
        };
        let actual_port = listener.local_addr().map(|a| a.port()).unwrap_or(req_port);
        let _ = listener.set_nonblocking(true);

        let running = Arc::new(AtomicBool::new(true));
        g.gateway_running = running.clone();
        g.gateway_port = actual_port;

        if g.api_keys.is_empty() {
            Self::create_api_key_locked(
                &mut g,
                &json!({
                    "label": "默认共享密钥",
                    "rpmLimit": 20,
                    "dailyQuota": 200,
                    "allowChat": true,
                    "allowMedia": true,
                }),
            );
        } else {
            Self::save_state_locked(&g);
        }

        let need_worker = !g.worker_started;
        if need_worker {
            g.worker_started = true;
        }
        drop(g);

        if need_worker {
            let gw_worker = self.clone();
            thread::spawn(move || gw_worker.worker_loop());
        }

        let gw_accept = self.clone();
        thread::spawn(move || {
            while running.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, peer)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
                        let gw2 = gw_accept.clone();
                        let peer_ip = peer.ip().to_string();
                        thread::spawn(move || {
                            gw2.handle_gateway_connection(stream, peer_ip);
                        });
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(15));
                    }
                    Err(_) => break,
                }
            }
        });

        self.emit_changed();
        let mut st = self.status();
        if let Some(obj) = st.as_object_mut() {
            obj.insert("ok".into(), Value::Bool(true));
        }
        st
    }

    pub fn stop_gateway(&self) -> Value {
        let _ = self.stop_public_tunnel();
        let drained: Vec<PendingJob> = {
            let mut g = self.inner.0.lock().unwrap();
            g.gateway_running.store(false, Ordering::SeqCst);
            g.gateway_port = 0;
            g.job_queue.drain(..).collect()
        };
        for job in drained {
            if let Some(mut sock) = job.stream_sock {
                send_json(
                    &mut sock,
                    503,
                    "Service Unavailable",
                    &json!({"error": {"message": "API gateway stopped", "type": "service_unavailable"}}),
                );
            }
        }
        self.emit_changed();
        json!({ "ok": true })
    }

    pub fn shutdown(&self) {
        let _ = self.stop_gateway();
        let g = self.inner.0.lock().unwrap();
        g.preview_running.store(false, Ordering::SeqCst);
    }

    pub fn start_public_tunnel(&self) -> Value {
        let listen_port = {
            let g = self.inner.0.lock().unwrap();
            if !g.gateway_running.load(Ordering::SeqCst) || g.gateway_port == 0 {
                return json!({
                    "ok": false,
                    "error": "请先启动算力 API 网关服务，再开启公网 HTTPS 隧道",
                });
            }
            g.gateway_port
        };
        let Some(bin) = find_cloudflared_binary() else {
            return json!({
                "ok": false,
                "error": "未检测到 cloudflared（macOS 可运行 brew install cloudflared 安装）",
            });
        };
        let _ = self.stop_public_tunnel();

        let mut cmd = Command::new(&bin);
        cmd.args([
            "tunnel",
            "--no-autoupdate",
            "--url",
            &format!("http://127.0.0.1:{listen_port}"),
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
        mipo_sidecar_rpc::hide_console_window(&mut cmd);

        let Ok(mut child) = cmd.spawn() else {
            return json!({ "ok": false, "error": "启动 cloudflared 进程失败" });
        };

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        {
            let mut g = self.inner.0.lock().unwrap();
            g.public_tunnel_url.clear();
            g.tunnel_error.clear();
            g.tunnel_child = Some(child);
        }

        let gw1 = self.clone();
        if let Some(out) = stdout {
            thread::spawn(move || gw1.watch_tunnel_stream(out));
        }
        let gw2 = self.clone();
        if let Some(err) = stderr {
            thread::spawn(move || gw2.watch_tunnel_stream(err));
        }

        self.emit_changed();
        json!({ "ok": true, "starting": true })
    }

    fn watch_tunnel_stream<R: Read>(&self, reader: R) {
        let mut br = BufReader::new(reader);
        let mut line = String::new();
        while br.read_line(&mut line).unwrap_or(0) > 0 {
            if let Some(url) = extract_trycloudflare_url(&line) {
                let changed = {
                    let mut g = self.inner.0.lock().unwrap();
                    if g.public_tunnel_url != url {
                        g.public_tunnel_url = url;
                        g.tunnel_error.clear();
                        true
                    } else {
                        false
                    }
                };
                if changed {
                    self.emit_changed();
                }
            }
            line.clear();
        }
    }

    pub fn stop_public_tunnel(&self) -> Value {
        let child = {
            let mut g = self.inner.0.lock().unwrap();
            g.public_tunnel_url.clear();
            g.tunnel_error.clear();
            g.tunnel_child.take()
        };
        if let Some(mut c) = child {
            let _ = c.kill();
            let _ = c.wait();
        }
        self.emit_changed();
        json!({ "ok": true })
    }

    fn list_api_keys_locked(g: &GatewayInner) -> Vec<Value> {
        let today = format_ymd();
        let now = now_ms();
        g.api_keys
            .iter()
            .map(|rec| {
                let expired = rec.expires_at_ms > 0 && now > rec.expires_at_ms;
                let expires_text = if rec.expires_at_ms <= 0 {
                    "永久有效".to_owned()
                } else {
                    format_ymd_hm(rec.expires_at_ms / 1000)
                };
                let last_used_text = if rec.last_used_at_ms <= 0 {
                    "尚未使用".to_owned()
                } else {
                    format_md_hms(rec.last_used_at_ms / 1000)
                };
                json!({
                    "id": rec.id,
                    "key": rec.key,
                    "maskedKey": mask_api_key(&rec.key),
                    "label": rec.label,
                    "enabled": rec.enabled,
                    "expired": expired,
                    "allowChat": rec.allow_chat,
                    "allowMedia": rec.allow_media,
                    "rpmLimit": rec.rpm_limit,
                    "dailyQuota": rec.daily_quota,
                    "expiresAtMs": rec.expires_at_ms,
                    "expiresText": expires_text,
                    "createdAtMs": rec.created_at_ms,
                    "lastUsedText": last_used_text,
                    "totalRequests": rec.total_requests,
                    "todayRequests": if rec.today_date == today { rec.today_requests } else { 0 },
                })
            })
            .collect()
    }

    fn create_api_key_locked(g: &mut GatewayInner, options: &Value) -> Value {
        let id = format!("key_{}", generate_hex_token(6));
        let key = format!("mipo-sk-{}", generate_hex_token(20));
        let label_raw = options
            .get("label")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        let label = if label_raw.is_empty() {
            format!("共享密钥 {}", g.api_keys.len() + 1)
        } else {
            label_raw.to_owned()
        };
        let created_at_ms = now_ms();
        let expire_hours = options
            .get("expireHours")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        let expires_at_ms = if expire_hours > 0 {
            created_at_ms + expire_hours * 3_600_000
        } else {
            options
                .get("expiresAtMs")
                .and_then(Value::as_i64)
                .filter(|&v| v > 0)
                .unwrap_or(0)
        };
        let rec = ApiKeyRecord {
            id: id.clone(),
            key: key.clone(),
            label: label.clone(),
            enabled: true,
            allow_chat: options
                .get("allowChat")
                .and_then(Value::as_bool)
                .unwrap_or(true),
            allow_media: options
                .get("allowMedia")
                .and_then(Value::as_bool)
                .unwrap_or(true),
            rpm_limit: options
                .get("rpmLimit")
                .and_then(Value::as_i64)
                .unwrap_or(20)
                .max(0),
            daily_quota: options
                .get("dailyQuota")
                .and_then(Value::as_i64)
                .unwrap_or(200)
                .max(0),
            expires_at_ms,
            created_at_ms,
            last_used_at_ms: 0,
            total_requests: 0,
            today_requests: 0,
            today_date: String::new(),
            recent_minute_hits: VecDeque::new(),
        };
        g.api_keys.insert(0, rec);
        Self::save_state_locked(g);
        json!({ "ok": true, "id": id, "key": key, "label": label })
    }

    pub fn create_api_key(&self, options: &Value) -> Value {
        let res = {
            let mut g = self.inner.0.lock().unwrap();
            Self::create_api_key_locked(&mut g, options)
        };
        self.emit_changed();
        res
    }

    pub fn toggle_api_key(&self, key_id: &str, enabled: bool) -> Value {
        let found = {
            let mut g = self.inner.0.lock().unwrap();
            let mut ok = false;
            for rec in &mut g.api_keys {
                if rec.id == key_id {
                    rec.enabled = enabled;
                    ok = true;
                    break;
                }
            }
            if ok {
                Self::save_state_locked(&g);
            }
            ok
        };
        if found {
            self.emit_changed();
            json!({ "ok": true, "id": key_id, "enabled": enabled })
        } else {
            json!({ "ok": false, "error": "未找到该 API Key" })
        }
    }

    pub fn revoke_api_key(&self, key_id: &str) -> Value {
        let found = {
            let mut g = self.inner.0.lock().unwrap();
            let before = g.api_keys.len();
            g.api_keys.retain(|r| r.id != key_id);
            let ok = g.api_keys.len() != before;
            if ok {
                Self::save_state_locked(&g);
            }
            ok
        };
        if found {
            self.emit_changed();
            json!({ "ok": true, "id": key_id })
        } else {
            json!({ "ok": false, "error": "未找到该 API Key" })
        }
    }

    pub fn clear_request_logs(&self) {
        self.inner.0.lock().unwrap().request_logs.clear();
        self.emit_changed();
    }

    fn record_audit_log_locked(
        g: &mut GatewayInner,
        key_label: &str,
        method: &str,
        path: &str,
        model: &str,
        status_code: u16,
        latency_ms: i64,
        client_ip: &str,
        error_text: &str,
    ) {
        g.request_logs.push_front(json!({
            "time": format_hms(),
            "keyLabel": key_label,
            "method": method,
            "path": path,
            "model": model,
            "status": status_code,
            "latencyMs": latency_ms,
            "clientIp": client_ip,
            "error": error_text,
        }));
        while g.request_logs.len() > MAX_AUDIT_LOGS {
            g.request_logs.pop_back();
        }
    }

    fn authenticate_key_locked(
        g: &mut GatewayInner,
        headers: &HashMap<String, String>,
        required_scope: &str,
    ) -> Result<(String, String), (u16, &'static str, String)> {
        let supplied = if let Some(auth) = headers.get("authorization") {
            let a = auth.trim();
            if let Some(rest) = a.strip_prefix("Bearer ").or_else(|| a.strip_prefix("bearer ")) {
                rest.trim().to_owned()
            } else {
                String::new()
            }
        } else if let Some(k) = headers.get("x-api-key") {
            k.trim().to_owned()
        } else {
            String::new()
        };

        if supplied.is_empty() {
            return Err((
                401,
                "missing_api_key",
                "Missing Authorization: Bearer <api_key> header".to_owned(),
            ));
        }

        let now = now_ms();
        let today = format_ymd();
        let mut matched_idx = None;
        for (i, rec) in g.api_keys.iter().enumerate() {
            if rec.key == supplied {
                matched_idx = Some(i);
                break;
            }
        }
        let Some(idx) = matched_idx else {
            return Err((401, "invalid_api_key", "Invalid API key".to_owned()));
        };

        let rec = &mut g.api_keys[idx];
        if !rec.enabled {
            return Err((
                403,
                "key_disabled",
                "API key has been disabled by owner".to_owned(),
            ));
        }
        if rec.expires_at_ms > 0 && now > rec.expires_at_ms {
            return Err((403, "key_expired", "API key has expired".to_owned()));
        }
        if required_scope == "chat" && !rec.allow_chat {
            return Err((
                403,
                "scope_denied",
                "This API key is not authorized for chat completions".to_owned(),
            ));
        }
        if required_scope == "media" && !rec.allow_media {
            return Err((
                403,
                "scope_denied",
                "This API key is not authorized for image/video generation".to_owned(),
            ));
        }

        if rec.rpm_limit > 0 && required_scope != "read" {
            let cutoff = now - 60_000;
            while let Some(&front) = rec.recent_minute_hits.front() {
                if front < cutoff {
                    rec.recent_minute_hits.pop_front();
                } else {
                    break;
                }
            }
            if rec.recent_minute_hits.len() as i64 >= rec.rpm_limit {
                return Err((
                    429,
                    "rate_limit_exceeded",
                    format!("Rate limit exceeded ({} req/min)", rec.rpm_limit),
                ));
            }
        }

        if rec.today_date != today {
            rec.today_date = today;
            rec.today_requests = 0;
        }
        if rec.daily_quota > 0 && required_scope != "read" && rec.today_requests >= rec.daily_quota
        {
            return Err((
                429,
                "daily_quota_exceeded",
                format!("Daily request quota exceeded ({}/day)", rec.daily_quota),
            ));
        }

        let key_id = rec.id.clone();
        let key_label = rec.label.clone();
        if required_scope != "read" {
            rec.recent_minute_hits.push_back(now);
            rec.today_requests += 1;
            rec.total_requests += 1;
            rec.last_used_at_ms = now;
            Self::save_state_locked(g);
        }
        Ok((key_id, key_label))
    }

    fn handle_preview_connection(&self, mut sock: TcpStream) {
        let Some(req) = read_http_request(&mut sock) else {
            return;
        };
        let (path, query) = split_path_query(&req.raw_path);
        let token = query_param(&query, "token").unwrap_or_default();

        let expected_token = self.inner.0.lock().unwrap().preview_token.clone();
        if token != expected_token {
            send_json(&mut sock, 403, "Forbidden", &json!({"error": "FORBIDDEN"}));
            return;
        }

        if let Some(rest) = path.strip_prefix("/preview/") {
            if let Some(encoded_id) = rest.strip_suffix("/media")
                && !encoded_id.contains('/')
            {
                let id = percent_decode(encoded_id);
                let meta = self.inner.0.lock().unwrap().preview_registry.get(&id).cloned();
                let Some(meta) = meta else {
                    send_json(&mut sock, 404, "Not Found", &json!({"error": "PREVIEW_NOT_FOUND"}));
                    return;
                };
                let preview_p = meta
                    .get("previewPath")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let local_p = meta.get("localPath").and_then(Value::as_str).unwrap_or("");
                let file_path = if !preview_p.is_empty() && Path::new(preview_p).exists() {
                    preview_p
                } else if !local_p.is_empty() && Path::new(local_p).exists() {
                    local_p
                } else {
                    send_json(&mut sock, 404, "Not Found", &json!({"error": "PREVIEW_NOT_FOUND"}));
                    return;
                };
                if req.method == "HEAD" {
                    let sz = fs::metadata(file_path).map(|m| m.len()).unwrap_or(0);
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nAccept-Ranges: bytes\r\nContent-Length: {sz}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
                        mime_for_path(file_path)
                    );
                    let _ = sock.write_all(resp.as_bytes());
                    let _ = sock.flush();
                    return;
                }
                send_file_response(&mut sock, file_path, mime_for_path(file_path), &req.headers, false);
                return;
            } else if !rest.contains('/') && !rest.is_empty() {
                let id = percent_decode(rest);
                let meta = self.inner.0.lock().unwrap().preview_registry.get(&id).cloned();
                let Some(meta) = meta else {
                    send_json(&mut sock, 404, "Not Found", &json!({"error": "PREVIEW_NOT_FOUND"}));
                    return;
                };
                let kind = meta.get("kind").and_then(Value::as_str).unwrap_or("video");
                let model = html_escape(meta.get("modelId").and_then(Value::as_str).unwrap_or(""));
                let gpu = html_escape(meta.get("gpuName").and_then(Value::as_str).unwrap_or(""));
                let prompt = html_escape(meta.get("prompt").and_then(Value::as_str).unwrap_or(""));
                let media_src = html_escape(&self.preview_media_url(&id));

                let body_html = if kind == "image" {
                    format!("<div class='stage'><img src='{media_src}' alt='Generated Image'/></div>")
                } else {
                    format!(
                        "<div class='stage'><video id='v' controls autoplay loop playsinline preload='auto' src='{media_src}'></video></div>\
                         <div class='bar'><span class='meta'>{model} · {gpu}</span>\
                         <div class='speeds'>\
                         <button onclick='setRate(0.5)'>0.5x</button>\
                         <button class='on' onclick='setRate(1)'>1.0x</button>\
                         <button onclick='setRate(1.5)'>1.5x</button>\
                         <button onclick='setRate(2)'>2.0x</button>\
                         </div></div>\
                         <script>function setRate(r){{var v=document.getElementById('v');if(v)v.playbackRate=r;\
                         document.querySelectorAll('.speeds button').forEach(function(b){{b.classList.toggle('on',parseFloat(b.textContent)===r);}});}}</script>"
                    )
                };
                let html = format!(
                    "<!doctype html><html><head><meta charset='utf-8'>\
                     <meta name='viewport' content='width=device-width,initial-scale=1'>\
                     <style>*{{box-sizing:border-box;margin:0;padding:0}}\
                     html,body{{width:100%;height:100%;background:#0b1020;color:#e5ebf5;font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',sans-serif;display:flex;flex-direction:column;overflow:hidden}}\
                     .stage{{flex:1;display:flex;align-items:center;justify-content:center;padding:12px;min-height:0;background:radial-gradient(circle at center,#141d38 0%,#090d1a 100%)}}\
                     video,img{{max-width:100%;max-height:100%;border-radius:10px;box-shadow:0 12px 40px rgba(0,0,0,.55);background:#000}}\
                     .bar{{display:flex;align-items:center;justify-content:space-between;gap:12px;padding:8px 14px;background:#10172b;border-top:1px solid rgba(255,255,255,.08);font-size:12px}}\
                     .meta{{color:#9fb0d0;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}}\
                     .speeds{{display:flex;gap:6px}}\
                     .speeds button{{background:#1b2542;color:#cdd8ee;border:1px solid rgba(255,255,255,.12);border-radius:6px;padding:3px 9px;font-size:11px;cursor:pointer}}\
                     .speeds button.on{{background:#3d5af1;border-color:#6382ff;color:#fff;font-weight:600}}\
                     .prompt{{padding:6px 14px 10px;background:#10172b;color:#7e90b3;font-size:11px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}}</style>\
                     </head><body>{body_html}<div class='prompt' title='{prompt}'>{prompt}</div></body></html>"
                );
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
                    html.len()
                );
                let _ = sock.write_all(resp.as_bytes());
                let _ = sock.write_all(html.as_bytes());
                let _ = sock.flush();
                return;
            }
        }
        send_json(&mut sock, 404, "Not Found", &json!({"error": "NOT_FOUND"}));
    }

    fn handle_gateway_connection(&self, mut sock: TcpStream, client_ip: String) {
        let Some(req) = read_http_request(&mut sock) else {
            send_json(
                &mut sock,
                400,
                "Bad Request",
                &json!({"error": {"message": "Malformed HTTP request"}}),
            );
            return;
        };
        let req_start = now_ms();
        let (path, query) = split_path_query(&req.raw_path);

        if req.method == "OPTIONS" {
            let resp = "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Allow-Headers: Authorization, Content-Type, X-API-Key\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
            let _ = sock.write_all(resp.as_bytes());
            let _ = sock.flush();
            return;
        }

        if req.method == "GET" && (path == "/health" || path == "/v1/health") {
            let g = self.inner.0.lock().unwrap();
            send_json(
                &mut sock,
                200,
                "OK",
                &json!({
                    "ok": true,
                    "service": "mipo-colab-api-gateway",
                    "session": g.session_name,
                    "default_model": g.default_model_id,
                    "busy": g.worker_busy,
                    "queue_length": g.job_queue.len(),
                }),
            );
            return;
        }

        // GET /v1/files/<id>
        if req.method == "GET"
            && let Some(file_id) = path.strip_prefix("/v1/files/")
            && !file_id.is_empty()
            && !file_id.contains('/')
        {
            let (allowed, file_path) = {
                let mut g = self.inner.0.lock().unwrap();
                let fp = g.shared_files_by_id.get(file_id).cloned().unwrap_or_default();
                let exp_tok = g.shared_file_tokens.get(file_id).cloned().unwrap_or_default();
                let tok = query_param(&query, "token").unwrap_or_default();
                let mut ok = !exp_tok.is_empty() && tok == exp_tok;
                if !ok && Self::authenticate_key_locked(&mut g, &req.headers, "read").is_ok() {
                    ok = true;
                }
                (ok, fp)
            };
            if !allowed {
                send_json(
                    &mut sock,
                    401,
                    "Unauthorized",
                    &json!({"error": {"message": "Unauthorized file access"}}),
                );
                return;
            }
            if file_path.is_empty() || !Path::new(&file_path).exists() {
                send_json(
                    &mut sock,
                    404,
                    "Not Found",
                    &json!({"error": {"message": "File not found"}}),
                );
                return;
            }
            send_file_response(&mut sock, &file_path, mime_for_path(&file_path), &req.headers, true);
            return;
        }

        // GET /v1/models
        if req.method == "GET" && path == "/v1/models" {
            let auth = {
                let mut g = self.inner.0.lock().unwrap();
                match Self::authenticate_key_locked(&mut g, &req.headers, "read") {
                    Ok((_, label)) => {
                        let def_model = g.default_model_id.clone();
                        Self::record_audit_log_locked(
                            &mut g,
                            &label,
                            &req.method,
                            &path,
                            "",
                            200,
                            now_ms() - req_start,
                            &client_ip,
                            "",
                        );
                        Ok(def_model)
                    }
                    Err((st, code, msg)) => {
                        Self::record_audit_log_locked(
                            &mut g,
                            "未授权",
                            &req.method,
                            &path,
                            "",
                            st,
                            now_ms() - req_start,
                            &client_ip,
                            &msg,
                        );
                        Err((st, code, msg))
                    }
                }
            };
            self.emit_changed();
            match auth {
                Err((st, code, msg)) => {
                    send_json(
                        &mut sock,
                        st,
                        status_text(st),
                        &json!({"error": {"code": code, "message": msg}}),
                    );
                }
                Ok(def_model) => {
                    let mut models = vec![
                        def_model,
                        "Qwen/Qwen2.5-3B-Instruct".to_owned(),
                        "Qwen/Qwen2.5-7B-Instruct".to_owned(),
                        "deepseek-ai/DeepSeek-R1-Distill-Qwen-7B".to_owned(),
                        "Qwen/Qwen2.5-Coder-7B-Instruct".to_owned(),
                        "sdxl-turbo".to_owned(),
                        "wan21-1.3b".to_owned(),
                        "ltx-video".to_owned(),
                    ];
                    let mut seen = Vec::new();
                    models.retain(|m| {
                        if seen.contains(m) {
                            false
                        } else {
                            seen.push(m.clone());
                            true
                        }
                    });
                    let created = now_secs();
                    let data: Vec<Value> = models
                        .into_iter()
                        .map(|m| {
                            json!({
                                "id": m,
                                "object": "model",
                                "created": created,
                                "owned_by": "mipo-colab-gpu",
                            })
                        })
                        .collect();
                    send_json(&mut sock, 200, "OK", &json!({"object": "list", "data": data}));
                }
            }
            return;
        }

        // POST /v1/chat/completions
        if req.method == "POST" && path == "/v1/chat/completions" {
            let auth = {
                let mut g = self.inner.0.lock().unwrap();
                match Self::authenticate_key_locked(&mut g, &req.headers, "chat") {
                    Ok((id, label)) => Ok((
                        id,
                        label,
                        g.session_name.clone(),
                        g.default_model_id.clone(),
                        g.quantization.clone(),
                        g.trust_remote_code,
                        g.hf_token.clone(),
                    )),
                    Err((st, code, msg)) => {
                        Self::record_audit_log_locked(
                            &mut g,
                            "拒绝",
                            &req.method,
                            &path,
                            "",
                            st,
                            now_ms() - req_start,
                            &client_ip,
                            &msg,
                        );
                        Err((st, code, msg))
                    }
                }
            };
            let (_, key_label, sess, def_model, quant, trust_rc, hf_tok) = match auth {
                Ok(v) => v,
                Err((st, code, msg)) => {
                    self.emit_changed();
                    send_json(
                        &mut sock,
                        st,
                        status_text(st),
                        &json!({"error": {"code": code, "message": msg}}),
                    );
                    return;
                }
            };

            let Ok(obj) = serde_json::from_slice::<Value>(&req.body) else {
                send_json(
                    &mut sock,
                    400,
                    "Bad Request",
                    &json!({"error": {"message": "Request body must be valid JSON"}}),
                );
                return;
            };
            let Some(raw_msgs) = obj.get("messages").and_then(Value::as_array) else {
                send_json(
                    &mut sock,
                    400,
                    "Bad Request",
                    &json!({"error": {"message": "messages array is required"}}),
                );
                return;
            };
            if raw_msgs.is_empty() {
                send_json(
                    &mut sock,
                    400,
                    "Bad Request",
                    &json!({"error": {"message": "messages array is required"}}),
                );
                return;
            }

            let req_model_raw = obj
                .get("model")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            let req_model =
                if req_model_raw.is_empty() || req_model_raw == "default" || req_model_raw == "colab-default" {
                    def_model
                } else {
                    req_model_raw.to_owned()
                };

            let mut sys_prompt = String::new();
            let mut conv_msgs = Vec::new();
            for mv in raw_msgs {
                let role = mv
                    .get("role")
                    .and_then(Value::as_str)
                    .map(|s| s.trim().to_ascii_lowercase())
                    .unwrap_or_default();
                let text = if let Some(s) = mv.get("content").and_then(Value::as_str) {
                    s.to_owned()
                } else if let Some(arr) = mv.get("content").and_then(Value::as_array) {
                    let mut buf = String::new();
                    for pv in arr {
                        if pv.get("type").and_then(Value::as_str) == Some("text")
                            && let Some(t) = pv.get("text").and_then(Value::as_str)
                        {
                            buf.push_str(t);
                        }
                    }
                    buf
                } else {
                    String::new()
                };
                if text.is_empty() {
                    continue;
                }
                if role == "system" {
                    if !sys_prompt.is_empty() {
                        sys_prompt.push('\n');
                    }
                    sys_prompt.push_str(&text);
                } else {
                    conv_msgs.push(json!({
                        "role": if role == "assistant" { "assistant" } else { "user" },
                        "text": text,
                    }));
                }
            }
            if conv_msgs.is_empty() {
                send_json(
                    &mut sock,
                    400,
                    "Bad Request",
                    &json!({"error": {"message": "At least one user message is required"}}),
                );
                return;
            }

            let job = PendingJob {
                job_id: format!("chatcmpl-{}", generate_hex_token(12)),
                kind: "chat".to_owned(),
                key_label,
                client_ip,
                model: req_model.clone(),
                path,
                stream: obj.get("stream").and_then(Value::as_bool).unwrap_or(false),
                started_at_ms: req_start,
                payload: json!({
                    "sessionName": sess,
                    "modelId": req_model,
                    "quantization": quant,
                    "systemPrompt": if sys_prompt.is_empty() { "You are a helpful AI assistant." } else { &sys_prompt },
                    "temperature": obj.get("temperature").and_then(Value::as_f64).unwrap_or(0.7),
                    "maxNewTokens": obj.get("max_tokens").and_then(Value::as_i64).unwrap_or(1024).clamp(32, 4096),
                    "messages": conv_msgs,
                    "preloadOnly": false,
                    // Admin-configured server policy only — never read from external caller JSON.
                    "trustRemoteCode": trust_rc,
                    "hfToken": hf_tok,
                }),
                stream_sock: Some(sock),
            };
            self.enqueue_job(job);
            return;
        }

        // POST /v1/images/generations
        if req.method == "POST" && path == "/v1/images/generations" {
            let auth = {
                let mut g = self.inner.0.lock().unwrap();
                match Self::authenticate_key_locked(&mut g, &req.headers, "media") {
                    Ok((_, label)) => Ok((label, g.session_name.clone(), g.hf_token.clone())),
                    Err((st, code, msg)) => {
                        Self::record_audit_log_locked(
                            &mut g,
                            "拒绝",
                            &req.method,
                            &path,
                            "",
                            st,
                            now_ms() - req_start,
                            &client_ip,
                            &msg,
                        );
                        Err((st, code, msg))
                    }
                }
            };
            let (key_label, sess, hf_tok) = match auth {
                Ok(v) => v,
                Err((st, code, msg)) => {
                    self.emit_changed();
                    send_json(
                        &mut sock,
                        st,
                        status_text(st),
                        &json!({"error": {"code": code, "message": msg}}),
                    );
                    return;
                }
            };
            let obj = serde_json::from_slice::<Value>(&req.body).unwrap_or_else(|_| json!({}));
            let prompt = obj
                .get("prompt")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            if prompt.is_empty() {
                send_json(
                    &mut sock,
                    400,
                    "Bad Request",
                    &json!({"error": {"message": "prompt is required"}}),
                );
                return;
            }
            let (mut w, mut h) = (512i64, 512i64);
            if let Some(sz) = obj.get("size").and_then(Value::as_str)
                && let Some((ws, hs)) = sz.split_once('x')
            {
                if let Ok(pw) = ws.parse::<i64>() {
                    w = pw.clamp(256, 1024);
                }
                if let Ok(ph) = hs.parse::<i64>() {
                    h = ph.clamp(256, 1024);
                }
            }
            let model = obj
                .get("model")
                .and_then(Value::as_str)
                .unwrap_or("sdxl-turbo")
                .to_owned();
            let job = PendingJob {
                job_id: format!("img_{}", generate_hex_token(10)),
                kind: "image".to_owned(),
                key_label,
                client_ip,
                model,
                path,
                stream: false,
                started_at_ms: req_start,
                payload: json!({
                    "sessionName": sess,
                    "presetId": "sdxl-turbo",
                    "taskType": "t2i",
                    "prompt": prompt,
                    "width": w,
                    "height": h,
                    "steps": obj.get("steps").and_then(Value::as_i64).unwrap_or(4).clamp(1, 20),
                    "responseFormat": obj.get("response_format").and_then(Value::as_str).unwrap_or("url"),
                    "hostHeader": req.headers.get("host").cloned().unwrap_or_default(),
                    "hfToken": hf_tok,
                }),
                stream_sock: Some(sock),
            };
            self.enqueue_job(job);
            return;
        }

        // POST /v1/videos/generations
        if req.method == "POST" && path == "/v1/videos/generations" {
            let auth = {
                let mut g = self.inner.0.lock().unwrap();
                match Self::authenticate_key_locked(&mut g, &req.headers, "media") {
                    Ok((_, label)) => Ok((label, g.session_name.clone(), g.hf_token.clone())),
                    Err((st, code, msg)) => {
                        Self::record_audit_log_locked(
                            &mut g,
                            "拒绝",
                            &req.method,
                            &path,
                            "",
                            st,
                            now_ms() - req_start,
                            &client_ip,
                            &msg,
                        );
                        Err((st, code, msg))
                    }
                }
            };
            let (key_label, sess, hf_tok) = match auth {
                Ok(v) => v,
                Err((st, code, msg)) => {
                    self.emit_changed();
                    send_json(
                        &mut sock,
                        st,
                        status_text(st),
                        &json!({"error": {"code": code, "message": msg}}),
                    );
                    return;
                }
            };
            let obj = serde_json::from_slice::<Value>(&req.body).unwrap_or_else(|_| json!({}));
            let prompt = obj
                .get("prompt")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            if prompt.is_empty() {
                send_json(
                    &mut sock,
                    400,
                    "Bad Request",
                    &json!({"error": {"message": "prompt is required"}}),
                );
                return;
            }
            let preset = obj
                .get("model")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("wan21-1.3b")
                .to_owned();
            let job_id = format!("vid_{}", generate_hex_token(10));
            let created = now_secs();
            {
                let mut g = self.inner.0.lock().unwrap();
                g.video_jobs.insert(
                    job_id.clone(),
                    VideoJobState {
                        id: job_id.clone(),
                        status: "queued".to_owned(),
                        model: preset.clone(),
                        created_at_sec: created,
                        finished_at_sec: 0,
                        local_file_path: String::new(),
                        error: String::new(),
                        file_token: generate_hex_token(16),
                    },
                );
                Self::record_audit_log_locked(
                    &mut g,
                    &key_label,
                    &req.method,
                    &path,
                    &preset,
                    202,
                    now_ms() - req_start,
                    &client_ip,
                    "",
                );
            }
            let job = PendingJob {
                job_id: job_id.clone(),
                kind: "video".to_owned(),
                key_label,
                client_ip,
                model: preset.clone(),
                path,
                stream: false,
                started_at_ms: req_start,
                payload: json!({
                    "sessionName": sess,
                    "presetId": preset,
                    "taskType": "t2v",
                    "prompt": prompt,
                    "negativePrompt": obj.get("negative_prompt").and_then(Value::as_str).unwrap_or(""),
                    "width": obj.get("width").and_then(Value::as_i64).unwrap_or(832).clamp(256, 1280),
                    "height": obj.get("height").and_then(Value::as_i64).unwrap_or(480).clamp(256, 1280),
                    "numFrames": obj.get("num_frames").and_then(Value::as_i64).unwrap_or(33).clamp(9, 65),
                    "fps": obj.get("fps").and_then(Value::as_i64).unwrap_or(16).clamp(6, 30),
                    "steps": obj.get("steps").and_then(Value::as_i64).unwrap_or(28).clamp(4, 60),
                    "guidanceScale": obj.get("guidance_scale").and_then(Value::as_f64).unwrap_or(5.0),
                    "seed": obj.get("seed").and_then(Value::as_i64).unwrap_or(-1),
                    "hfToken": hf_tok,
                }),
                stream_sock: None,
            };
            self.enqueue_job(job);
            send_json(
                &mut sock,
                202,
                "Accepted",
                &json!({
                    "id": job_id,
                    "object": "video.generation",
                    "status": "queued",
                    "model": preset,
                    "created": created,
                    "poll_url": format!("/v1/videos/generations/{job_id}"),
                }),
            );
            return;
        }

        // GET /v1/videos/generations/<jobId>
        if req.method == "GET"
            && let Some(job_id) = path.strip_prefix("/v1/videos/generations/")
            && !job_id.is_empty()
            && !job_id.contains('/')
        {
            let res = {
                let mut g = self.inner.0.lock().unwrap();
                match Self::authenticate_key_locked(&mut g, &req.headers, "read") {
                    Err((st, code, msg)) => Err((st, code, msg)),
                    Ok(_) => Ok((
                        g.video_jobs.get(job_id).cloned(),
                        g.public_tunnel_url.clone(),
                        g.gateway_port,
                    )),
                }
            };
            match res {
                Err((st, code, msg)) => {
                    send_json(
                        &mut sock,
                        st,
                        status_text(st),
                        &json!({"error": {"code": code, "message": msg}}),
                    );
                }
                Ok((None, _, _)) => {
                    send_json(
                        &mut sock,
                        404,
                        "Not Found",
                        &json!({"error": {"message": "Video job not found"}}),
                    );
                }
                Ok((Some(vs), tunnel_url, port)) => {
                    let mut out = json!({
                        "id": vs.id,
                        "object": "video.generation",
                        "status": vs.status,
                        "model": vs.model,
                        "created": vs.created_at_sec,
                    });
                    if vs.status == "completed" {
                        let host = req.headers.get("host").cloned().unwrap_or_default();
                        let origin = if !tunnel_url.is_empty() {
                            tunnel_url
                        } else if host.is_empty() {
                            format!("http://127.0.0.1:{port}")
                        } else {
                            format!("http://{host}")
                        };
                        if let Some(m) = out.as_object_mut() {
                            m.insert("finished".into(), json!(vs.finished_at_sec));
                            m.insert(
                                "video_url".into(),
                                json!(format!("{origin}/v1/files/{}?token={}", vs.id, vs.file_token)),
                            );
                        }
                    } else if vs.status == "failed"
                        && let Some(m) = out.as_object_mut()
                    {
                        m.insert("error".into(), json!(vs.error));
                    }
                    send_json(&mut sock, 200, "OK", &out);
                }
            }
            return;
        }

        send_json(
            &mut sock,
            404,
            "Not Found",
            &json!({
                "error": {
                    "code": "not_found",
                    "message": "Unsupported endpoint. Supported: /health, /v1/models, /v1/chat/completions, /v1/images/generations, /v1/videos/generations"
                }
            }),
        );
    }

    fn enqueue_job(&self, job: PendingJob) {
        {
            let mut g = self.inner.0.lock().unwrap();
            g.job_queue.push_back(job);
            self.inner.1.notify_one();
        }
        self.emit_changed();
    }

    fn worker_loop(&self) {
        loop {
            let job = {
                let mut g = self.inner.0.lock().unwrap();
                while g.job_queue.is_empty() {
                    g = self.inner.1.wait(g).unwrap();
                }
                let j = g.job_queue.pop_front().unwrap();
                g.worker_busy = true;
                if j.kind == "video"
                    && let Some(vs) = g.video_jobs.get_mut(&j.job_id)
                {
                    vs.status = "running".to_owned();
                }
                j
            };
            self.emit_changed();
            self.execute_job(job);
        }
    }

    fn execute_job(&self, mut job: PendingJob) {
        let (test_mode, data_dir, env_provider, prune_fn, default_sess) = {
            let g = self.inner.0.lock().unwrap();
            (
                g.test_mode.clone(),
                g.data_dir.clone(),
                g.env_provider.clone(),
                g.prune_session.clone(),
                g.session_name.clone(),
            )
        };

        let (ok, result, err_msg, err_http_status) = match test_mode {
            TestExecMode::MockEcho => {
                if let Some(trc) = job.payload.get("trustRemoteCode").and_then(Value::as_bool) {
                    self.inner.0.lock().unwrap().last_observed_trust_remote_code = Some(trc);
                }
                if job.kind == "chat" {
                    let first_text = job
                        .payload
                        .get("messages")
                        .and_then(Value::as_array)
                        .and_then(|a| a.first())
                        .and_then(|m| m.get("text"))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    if first_text == "trigger-dead" {
                        let err = "Session 'mipo-gpu' appears to be lost (not found in Colab).";
                        if let Some(ref pf) = prune_fn {
                            pf("mipo-gpu");
                        }
                        (false, json!({}), err.to_owned(), 503u16)
                    } else {
                        let model = job
                            .payload
                            .get("modelId")
                            .and_then(Value::as_str)
                            .unwrap_or("default");
                        (
                            true,
                            json!({
                                "ok": true,
                                "reply": format!("Hello from mocked Colab GPU: {model}"),
                                "tokensOut": 12,
                            }),
                            String::new(),
                            200u16,
                        )
                    }
                } else {
                    (false, json!({}), "unsupported".to_owned(), 502u16)
                }
            }
            TestExecMode::RealColab => {
                self.run_real_colab_job(&job, &data_dir, env_provider, prune_fn, &default_sess)
            }
        };

        let latency = now_ms() - job.started_at_ms;
        let err_status_text = if err_http_status == 503 {
            "Service Unavailable"
        } else {
            "Bad Gateway"
        };
        let err_type = if err_http_status == 503 {
            "session_unavailable"
        } else {
            "colab_execution_error"
        };

        if job.kind == "chat" {
            if ok {
                let reply = result
                    .get("reply")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let comp_tok = result.get("tokensOut").and_then(Value::as_i64).unwrap_or(0);
                {
                    let mut g = self.inner.0.lock().unwrap();
                    Self::record_audit_log_locked(
                        &mut g,
                        &job.key_label,
                        "POST",
                        &job.path,
                        &job.model,
                        200,
                        latency,
                        &job.client_ip,
                        "",
                    );
                }
                if let Some(mut sock) = job.stream_sock.take() {
                    if job.stream {
                        send_chat_sse(&mut sock, &job.job_id, &job.model, &reply);
                    } else {
                        send_json(
                            &mut sock,
                            200,
                            "OK",
                            &json!({
                                "id": job.job_id,
                                "object": "chat.completion",
                                "created": now_secs(),
                                "model": job.model,
                                "choices": [{
                                    "index": 0,
                                    "message": { "role": "assistant", "content": reply },
                                    "finish_reason": "stop"
                                }],
                                "usage": {
                                    "prompt_tokens": 0,
                                    "completion_tokens": comp_tok,
                                    "total_tokens": comp_tok
                                }
                            }),
                        );
                    }
                }
            } else {
                {
                    let mut g = self.inner.0.lock().unwrap();
                    Self::record_audit_log_locked(
                        &mut g,
                        &job.key_label,
                        "POST",
                        &job.path,
                        &job.model,
                        err_http_status,
                        latency,
                        &job.client_ip,
                        &err_msg,
                    );
                }
                if let Some(mut sock) = job.stream_sock.take() {
                    send_json(
                        &mut sock,
                        err_http_status,
                        err_status_text,
                        &json!({"error": {"type": err_type, "message": err_msg}}),
                    );
                }
            }
        } else if job.kind == "image" {
            if ok {
                let local_path = result
                    .get("localPath")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let tok = generate_hex_token(16);
                let (tunnel_url, port) = {
                    let mut g = self.inner.0.lock().unwrap();
                    g.shared_files_by_id
                        .insert(job.job_id.clone(), local_path.clone());
                    g.shared_file_tokens.insert(job.job_id.clone(), tok.clone());
                    Self::record_audit_log_locked(
                        &mut g,
                        &job.key_label,
                        "POST",
                        &job.path,
                        &job.model,
                        200,
                        latency,
                        &job.client_ip,
                        "",
                    );
                    (g.public_tunnel_url.clone(), g.gateway_port)
                };
                if let Some(mut sock) = job.stream_sock.take() {
                    let resp_fmt = job
                        .payload
                        .get("responseFormat")
                        .and_then(Value::as_str)
                        .unwrap_or("url");
                    let item = if resp_fmt == "b64_json" {
                        let b64 = fs::read(&local_path)
                            .map(|b| base64::engine::general_purpose::STANDARD.encode(b))
                            .unwrap_or_default();
                        json!({ "b64_json": b64 })
                    } else {
                        let host = job
                            .payload
                            .get("hostHeader")
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        let origin = if !tunnel_url.is_empty() {
                            tunnel_url
                        } else if host.is_empty() {
                            format!("http://127.0.0.1:{port}")
                        } else {
                            format!("http://{host}")
                        };
                        json!({ "url": format!("{origin}/v1/files/{}?token={tok}", job.job_id) })
                    };
                    send_json(
                        &mut sock,
                        200,
                        "OK",
                        &json!({ "created": now_secs(), "data": [item] }),
                    );
                }
            } else {
                {
                    let mut g = self.inner.0.lock().unwrap();
                    Self::record_audit_log_locked(
                        &mut g,
                        &job.key_label,
                        "POST",
                        &job.path,
                        &job.model,
                        err_http_status,
                        latency,
                        &job.client_ip,
                        &err_msg,
                    );
                }
                if let Some(mut sock) = job.stream_sock.take() {
                    send_json(
                        &mut sock,
                        err_http_status,
                        err_status_text,
                        &json!({"error": {"type": err_type, "message": err_msg}}),
                    );
                }
            }
        } else if job.kind == "video" {
            let mut g = self.inner.0.lock().unwrap();
            let mut file_tok_copy = None;
            let mut local_path_copy = None;
            if let Some(vs) = g.video_jobs.get_mut(&job.job_id) {
                vs.finished_at_sec = now_secs();
                if ok {
                    vs.status = "completed".to_owned();
                    vs.local_file_path = result
                        .get("localPath")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    file_tok_copy = Some(vs.file_token.clone());
                    local_path_copy = Some(vs.local_file_path.clone());
                } else {
                    vs.status = "failed".to_owned();
                    vs.error = err_msg.clone();
                }
            }
            if let (Some(lp), Some(ft)) = (local_path_copy, file_tok_copy) {
                g.shared_files_by_id.insert(job.job_id.clone(), lp);
                g.shared_file_tokens.insert(job.job_id.clone(), ft);
            }
            Self::record_audit_log_locked(
                &mut g,
                &job.key_label,
                "JOB",
                &job.path,
                &job.model,
                if ok { 200 } else { err_http_status },
                latency,
                &job.client_ip,
                if ok { "" } else { &err_msg },
            );
        }

        self.inner.0.lock().unwrap().worker_busy = false;
        self.emit_changed();
    }

    fn run_real_colab_job(
        &self,
        job: &PendingJob,
        data_dir: &Path,
        env_provider: Option<ColabEnvProvider>,
        prune_fn: Option<PruneSessionFn>,
        default_sess: &str,
    ) -> (bool, Value, String, u16) {
        let Some(colab_bin) = find_colab_binary() else {
            return (
                false,
                json!({}),
                "google-colab-cli is not installed on host".to_owned(),
                502,
            );
        };
        let sess_name = job
            .payload
            .get("sessionName")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or(default_sess);

        let ext = if job.kind == "image" { "png" } else { "mp4" };
        let pending_remote = format!("/content/mipo_api_outputs/{}.{ext}", job.job_id);
        let pending_local = Self::preview_cache_dir(data_dir).join(format!("api_{}.{ext}", job.job_id));
        let script_source = if job.kind == "chat" {
            build_llm_python_script(&job.payload)
        } else {
            build_media_python_script(&job.payload, "", &pending_remote)
        };

        let tmp_dir = std::env::temp_dir().join("mipo-colab-api-scripts");
        let _ = fs::create_dir_all(&tmp_dir);
        let tmp_script = tmp_dir.join(format!("{}.py", job.job_id));
        if fs::write(&tmp_script, script_source.as_bytes()).is_err() {
            return (
                false,
                json!({}),
                "Failed to write temporary Colab worker script".to_owned(),
                502,
            );
        }

        let (global_args, env_map) = env_provider
            .as_ref()
            .map(|p| p())
            .unwrap_or_else(|| (vec!["--auth".into(), "oauth2".into()], HashMap::new()));

        let mut args = global_args.clone();
        args.extend([
            "exec".to_owned(),
            "-s".to_owned(),
            sess_name.to_owned(),
            "-f".to_owned(),
            tmp_script.to_string_lossy().to_string(),
            "--timeout".to_owned(),
            "0".to_owned(),
        ]);
        if let Some(hf) = job
            .payload
            .get("hfToken")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            args.push("--env".to_owned());
            args.push(format!("HF_TOKEN={hf}"));
        }

        let mut cmd = Command::new(&colab_bin);
        cmd.args(&args).envs(&env_map);
        mipo_sidecar_rpc::hide_console_window(&mut cmd);
        let out = cmd.output();
        let _ = fs::remove_file(&tmp_script);

        let Ok(out) = out else {
            return (false, json!({}), "Failed to execute colab CLI".to_owned(), 502);
        };
        let stdout = strip_ansi(&String::from_utf8_lossy(&out.stdout));
        let stderr = strip_ansi(&String::from_utf8_lossy(&out.stderr));
        let parsed = extract_marked_json(&stdout).unwrap_or_else(|| json!({}));
        let exec_ok = out.status.success() && parsed.get("ok").and_then(Value::as_bool) == Some(true);
        if !exec_ok {
            let combined = format!("{stderr}\n{stdout}");
            let diag = diagnose_colab_error(&combined);
            let dead_name = extract_lost_session_name(&combined);
            let lower = combined.to_ascii_lowercase();
            let session_lost = !dead_name.is_empty()
                || lower.contains("appears to be lost")
                || (lower.contains("session") && lower.contains("not found"));
            if session_lost
                && let Some(ref pf) = prune_fn
            {
                let target = if dead_name.is_empty() {
                    sess_name
                } else {
                    &dead_name
                };
                pf(target);
            }
            let msg = if diag.is_empty() {
                "Colab execution failed".to_owned()
            } else {
                diag
            };
            return (false, json!({}), msg, if session_lost { 503 } else { 502 });
        }

        if job.kind == "chat" {
            return (true, parsed, String::new(), 200);
        }

        let remote = parsed
            .get("remotePath")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or(&pending_remote);
        let mut dl_args = global_args;
        dl_args.extend([
            "download".to_owned(),
            "-s".to_owned(),
            sess_name.to_owned(),
            remote.to_owned(),
            pending_local.to_string_lossy().to_string(),
        ]);
        let mut dl_cmd = Command::new(&colab_bin);
        dl_cmd.args(&dl_args).envs(&env_map);
        mipo_sidecar_rpc::hide_console_window(&mut dl_cmd);
        let dl_ok = dl_cmd
            .output()
            .map(|o| o.status.success() && pending_local.exists())
            .unwrap_or(false);
        if !dl_ok {
            return (
                false,
                json!({}),
                "Failed to retrieve generated media from Colab session".to_owned(),
                502,
            );
        }
        (
            true,
            json!({ "ok": true, "localPath": pending_local.to_string_lossy() }),
            String::new(),
            200,
        )
    }
}

struct ParsedHttp {
    method: String,
    raw_path: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

fn read_http_request(sock: &mut TcpStream) -> Option<ParsedHttp> {
    let mut buf = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];
    let hdr_end = loop {
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
        if buf.len() > 65536 {
            return None;
        }
        let n = sock.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
    };

    let header_str = String::from_utf8_lossy(&buf[..hdr_end]);
    let mut lines = header_str.split('\n');
    let first = lines.next()?.trim();
    let mut parts = first.split_whitespace();
    let method = parts.next()?.to_ascii_uppercase();
    let raw_path = parts.next()?.to_owned();

    let mut headers = HashMap::new();
    let mut content_len: usize = 0;
    for line in lines {
        let t = line.trim();
        if let Some((k, v)) = t.split_once(':') {
            let kl = k.trim().to_ascii_lowercase();
            let vt = v.trim().to_owned();
            if kl == "content-length" {
                content_len = vt.parse::<usize>().unwrap_or(0);
            }
            headers.insert(kl, vt);
        }
    }
    if content_len > MAX_HTTP_BODY_BYTES {
        return None;
    }

    let needed = hdr_end + 4 + content_len;
    while buf.len() < needed {
        let n = sock.read(&mut chunk).ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    if buf.len() < needed {
        return None;
    }
    let body = buf[hdr_end + 4..needed].to_vec();
    Some(ParsedHttp {
        method,
        raw_path,
        headers,
        body,
    })
}

fn split_path_query(raw: &str) -> (String, String) {
    if let Some((p, q)) = raw.split_once('?') {
        (p.to_owned(), q.to_owned())
    } else {
        (raw.to_owned(), String::new())
    }
}

fn query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=')
            && k == key
        {
            return Some(percent_decode(v));
        }
    }
    None
}

fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(h), Some(l)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2]))
        {
            out.push((h << 4) | l);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn mime_for_path(p: &str) -> &'static str {
    let lower = p.to_ascii_lowercase();
    if lower.ends_with(".mp4") {
        "video/mp4"
    } else if lower.ends_with(".webm") {
        "video/webm"
    } else if lower.ends_with(".png") {
        "image/png"
    } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        "image/jpeg"
    } else if lower.ends_with(".webp") {
        "image/webp"
    } else {
        "application/octet-stream"
    }
}

fn status_text(code: u16) -> &'static str {
    match code {
        200 => "OK",
        202 => "Accepted",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        429 => "Too Many Requests",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        _ => "Error",
    }
}

fn mask_api_key(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    if chars.len() <= 14 {
        return key.to_owned();
    }
    let head: String = chars[..11].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{head}••••{tail}")
}

fn send_json(sock: &mut TcpStream, status: u16, reason: &str, obj: &Value) {
    let body = obj.to_string();
    let resp = format!(
        "HTTP/1.1 {status} {reason}\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n\
         Access-Control-Allow-Headers: Authorization, Content-Type, X-API-Key\r\n\
         Content-Type: application/json; charset=utf-8\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\r\n",
        body.len()
    );
    let _ = sock.write_all(resp.as_bytes());
    let _ = sock.write_all(body.as_bytes());
    let _ = sock.flush();
}

fn send_chat_sse(sock: &mut TcpStream, completion_id: &str, model: &str, content: &str) {
    let created = now_secs();
    let mut sse = String::new();
    let role_chunk = json!({
        "id": completion_id,
        "object": "chat.completion.chunk",
        "created": created,
        "model": model,
        "choices": [{
            "index": 0,
            "delta": { "role": "assistant" },
            "finish_reason": null
        }]
    });
    sse.push_str(&format!("data: {role_chunk}\n\n"));

    let chars: Vec<char> = content.chars().collect();
    for slice in chars.chunks(64) {
        let piece: String = slice.iter().collect();
        let delta_chunk = json!({
            "id": completion_id,
            "object": "chat.completion.chunk",
            "created": created,
            "model": model,
            "choices": [{
                "index": 0,
                "delta": { "content": piece },
                "finish_reason": null
            }]
        });
        sse.push_str(&format!("data: {delta_chunk}\n\n"));
    }

    let end_chunk = json!({
        "id": completion_id,
        "object": "chat.completion.chunk",
        "created": created,
        "model": model,
        "choices": [{
            "index": 0,
            "delta": {},
            "finish_reason": "stop"
        }]
    });
    sse.push_str(&format!("data: {end_chunk}\n\n"));
    sse.push_str("data: [DONE]\n\n");

    let resp = format!(
        "HTTP/1.1 200 OK\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Headers: Authorization, Content-Type, X-API-Key\r\n\
         Content-Type: text/event-stream; charset=utf-8\r\n\
         Cache-Control: no-cache\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\r\n",
        sse.len()
    );
    let _ = sock.write_all(resp.as_bytes());
    let _ = sock.write_all(sse.as_bytes());
    let _ = sock.flush();
}

fn send_file_response(
    sock: &mut TcpStream,
    file_path: &str,
    content_type: &str,
    headers: &HashMap<String, String>,
    include_cors: bool,
) {
    let Ok(mut file) = File::open(file_path) else {
        send_json(sock, 404, "Not Found", &json!({"error": "FILE_OPEN_FAILED"}));
        return;
    };
    let total = file.metadata().map(|m| m.len()).unwrap_or(0);
    let mut start: u64 = 0;
    let mut end: u64 = total.saturating_sub(1);
    let mut partial = false;
    let mut invalid_range = false;

    if let Some(range_hdr) = headers.get("range")
        && let Some(spec_all) = range_hdr.trim().strip_prefix("bytes=")
        && total > 0
    {
        let spec = spec_all.split(',').next().unwrap_or("").trim();
        if let Some((s_part, e_part)) = spec.split_once('-') {
            let s_trim = s_part.trim();
            let e_trim = e_part.trim();
            if !s_trim.is_empty() {
                if let Ok(s) = s_trim.parse::<u64>() {
                    start = s;
                    end = if !e_trim.is_empty() {
                        e_trim.parse::<u64>().unwrap_or(total - 1)
                    } else {
                        total - 1
                    };
                    if start >= total || end < start {
                        invalid_range = true;
                    } else {
                        end = end.min(total - 1);
                        partial = true;
                    }
                }
            } else if !e_trim.is_empty()
                && let Ok(suffix) = e_trim.parse::<u64>()
                && suffix > 0
            {
                start = total.saturating_sub(suffix);
                end = total - 1;
                partial = true;
            }
        }
    }

    if invalid_range {
        let resp = format!(
            "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{total}\r\nConnection: close\r\n\r\n"
        );
        let _ = sock.write_all(resp.as_bytes());
        let _ = sock.flush();
        return;
    }

    let len = if total > 0 { end - start + 1 } else { 0 };
    let mut resp = String::new();
    resp.push_str(if partial {
        "HTTP/1.1 206 Partial Content\r\n"
    } else {
        "HTTP/1.1 200 OK\r\n"
    });
    if include_cors {
        resp.push_str("Access-Control-Allow-Origin: *\r\n");
        resp.push_str("Access-Control-Allow-Headers: Authorization, Content-Type\r\n");
    }
    resp.push_str(&format!("Content-Type: {content_type}\r\n"));
    resp.push_str("Accept-Ranges: bytes\r\n");
    if partial {
        resp.push_str(&format!("Content-Range: bytes {start}-{end}/{total}\r\n"));
    }
    resp.push_str(&format!("Content-Length: {len}\r\n"));
    resp.push_str("Cache-Control: no-store\r\n");
    resp.push_str("Connection: close\r\n\r\n");
    let _ = sock.write_all(resp.as_bytes());

    if len > 0 && file.seek(SeekFrom::Start(start)).is_ok() {
        let mut remaining = len;
        let mut buf = vec![0u8; 64 * 1024];
        while remaining > 0 {
            let to_read = (remaining as usize).min(buf.len());
            match file.read(&mut buf[..to_read]) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if sock.write_all(&buf[..n]).is_err() {
                        break;
                    }
                    remaining -= n as u64;
                }
            }
        }
    }
    let _ = sock.flush();
}

fn extract_trycloudflare_url(line: &str) -> Option<String> {
    let start = line.find("https://")?;
    let rest = &line[start..];
    let end = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, ':' | '/' | '.' | '-')))
        .unwrap_or(rest.len());
    let url = &rest[..end];
    if url.ends_with(".trycloudflare.com") {
        Some(url.to_owned())
    } else {
        None
    }
}

pub fn find_colab_binary() -> Option<PathBuf> {
    find_binary_with_common_paths("colab")
}

pub fn find_cloudflared_binary() -> Option<PathBuf> {
    find_binary_with_common_paths("cloudflared")
}

pub fn find_binary_with_common_paths(name: &str) -> Option<PathBuf> {
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_default();
    let mut dirs: Vec<String> = Vec::new();
    #[cfg(windows)]
    {
        if !home.is_empty() {
            dirs.push(format!("{home}\\.local\\bin"));
            dirs.push(format!("{home}\\.cargo\\bin"));
            dirs.push(format!("{home}\\AppData\\Local\\Programs\\uv"));
        }
    }
    #[cfg(not(windows))]
    {
        if !home.is_empty() {
            dirs.push(format!("{home}/.local/bin"));
            dirs.push(format!("{home}/.cargo/bin"));
            dirs.push(format!("{home}/Library/Python/3.13/bin"));
            dirs.push(format!("{home}/Library/Python/3.12/bin"));
            dirs.push(format!("{home}/Library/Python/3.11/bin"));
            dirs.push(format!("{home}/google-cloud-sdk/bin"));
        }
        dirs.push("/opt/homebrew/bin".to_owned());
        dirs.push("/usr/local/bin".to_owned());
        dirs.push("/opt/homebrew/share/google-cloud-sdk/bin".to_owned());
    }
    let refs: Vec<&str> = dirs.iter().map(String::as_str).collect();
    find_binary(name, &refs)
}

fn detect_lan_ipv4s() -> Vec<String> {
    // Non-invasive UDP connect trick to find primary LAN IPv4 without external crates.
    let mut ips = Vec::new();
    if let Ok(sock) = std::net::UdpSocket::bind("0.0.0.0:0")
        && sock.connect("8.8.8.8:80").is_ok()
        && let Ok(addr) = sock.local_addr()
        && let std::net::IpAddr::V4(v4) = addr.ip()
    {
        let s = v4.to_string();
        if !v4.is_loopback() && !s.starts_with("169.254.") {
            ips.push(s);
        }
    }
    ips
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn send_raw_http(port: u16, req: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        s.write_all(req.as_bytes()).unwrap();
        s.flush().unwrap();
        let mut resp = Vec::new();
        let _ = s.read_to_end(&mut resp);
        String::from_utf8_lossy(&resp).into_owned()
    }

    #[test]
    fn gateway_auth_rate_limit_chat_sse_range206_trust_remote_code_and_503() {
        let tmp = TempDir::new().unwrap();
        let pruned = Arc::new(Mutex::new(Vec::<String>::new()));
        let pruned_c = pruned.clone();
        let gw = ColabApiGateway::new(
            tmp.path().to_path_buf(),
            None,
            None,
            Some(Arc::new(move |name| {
                pruned_c.lock().unwrap().push(name.to_owned());
            })),
        );
        gw.set_test_exec_mode(TestExecMode::MockEcho);

        let started = gw.start_gateway(&json!({
            "bindLan": false,
            "port": 0,
            "sessionName": "mipo-gpu",
            "defaultModelId": "Qwen/Qwen2.5-7B-Instruct",
        }));
        assert_eq!(started["ok"], true);
        let port = started["port"].as_u64().unwrap() as u16;
        assert!(port > 0);

        let key_res = gw.create_api_key(&json!({
            "label": "unit-key",
            "rpmLimit": 2,
            "dailyQuota": 10,
            "allowChat": true,
            "allowMedia": false,
        }));
        assert_eq!(key_res["ok"], true);
        let api_key = key_res["key"].as_str().unwrap().to_owned();
        assert!(api_key.starts_with("mipo-sk-"));

        // 401 on unauthenticated /v1/models
        let unauth = send_raw_http(port, "GET /v1/models HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
        assert!(unauth.starts_with("HTTP/1.1 401"), "{unauth}");

        // 200 on authenticated /v1/models
        let models = send_raw_http(
            port,
            &format!("GET /v1/models HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {api_key}\r\n\r\n"),
        );
        assert!(models.starts_with("HTTP/1.1 200"), "{models}");
        assert!(models.contains("Qwen/Qwen2.5-7B-Instruct"));

        // 403 media scope denied
        let vid_body = r#"{"model":"wan21-1.3b","prompt":"neon river"}"#;
        let denied = send_raw_http(
            port,
            &format!(
                "POST /v1/videos/generations HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {api_key}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{vid_body}",
                vid_body.len()
            ),
        );
        assert!(denied.starts_with("HTTP/1.1 403"), "{denied}");

        // 200 chat JSON (hit 1/2 RPM)
        let chat_body = r#"{"model":"default","messages":[{"role":"user","content":"hi"}]}"#;
        let chat_resp = send_raw_http(
            port,
            &format!(
                "POST /v1/chat/completions HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {api_key}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{chat_body}",
                chat_body.len()
            ),
        );
        assert!(chat_resp.starts_with("HTTP/1.1 200"), "{chat_resp}");
        assert!(chat_resp.contains("Hello from mocked Colab GPU"));

        // 200 chat SSE (hit 2/2 RPM)
        let sse_body = r#"{"model":"default","stream":true,"messages":[{"role":"user","content":"stream"}]}"#;
        let sse_resp = send_raw_http(
            port,
            &format!(
                "POST /v1/chat/completions HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {api_key}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{sse_body}",
                sse_body.len()
            ),
        );
        assert!(sse_resp.starts_with("HTTP/1.1 200"), "{sse_resp}");
        assert!(sse_resp.contains("text/event-stream"));
        assert!(sse_resp.contains("data: [DONE]"));

        // 429 RPM exceeded (hit 3/2)
        let rate_resp = send_raw_http(
            port,
            &format!(
                "POST /v1/chat/completions HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {api_key}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{chat_body}",
                chat_body.len()
            ),
        );
        assert!(rate_resp.starts_with("HTTP/1.1 429"), "{rate_resp}");

        // Preview server Range 206 streaming
        assert!(gw.ensure_preview_server());
        let dummy_mp4 = tmp.path().join("sample.mp4");
        fs::write(&dummy_mp4, b"0123456789ABCDEFGHIJ").unwrap();
        gw.register_preview_file(
            "out_unit_1",
            json!({
                "id": "out_unit_1",
                "kind": "video",
                "previewPath": dummy_mp4.to_string_lossy(),
            }),
        );
        let media_url = gw.preview_media_url("out_unit_1");
        let after_scheme = media_url.strip_prefix("http://127.0.0.1:").unwrap();
        let (p_str, path_q) = after_scheme.split_once('/').unwrap();
        let prev_port: u16 = p_str.parse().unwrap();
        let range_resp = send_raw_http(
            prev_port,
            &format!("GET /{path_q} HTTP/1.1\r\nHost: 127.0.0.1\r\nRange: bytes=2-7\r\n\r\n"),
        );
        assert!(range_resp.starts_with("HTTP/1.1 206"), "{range_resp}");
        assert!(range_resp.contains("Content-Range: bytes 2-7/20"));
        assert!(range_resp.ends_with("234567"));

        assert_eq!(gw.revoke_api_key(key_res["id"].as_str().unwrap())["ok"], true);
        assert_eq!(gw.stop_gateway()["ok"], true);

        // Admin trustRemoteCode & 503 session_unavailable
        let started2 = gw.start_gateway(&json!({
            "bindLan": false,
            "port": 0,
            "sessionName": "mipo-gpu",
            "defaultModelId": "Qwen/Qwen2.5-7B-Instruct",
            "trustRemoteCode": true,
        }));
        assert_eq!(started2["ok"], true);
        assert_eq!(gw.status()["trustRemoteCode"], true);
        let port2 = started2["port"].as_u64().unwrap() as u16;
        let key2 = gw.create_api_key(&json!({"label": "k2", "rpmLimit": 10}))["key"]
            .as_str()
            .unwrap()
            .to_owned();
        let ok2 = send_raw_http(
            port2,
            &format!(
                "POST /v1/chat/completions HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {key2}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{chat_body}",
                chat_body.len()
            ),
        );
        assert!(ok2.starts_with("HTTP/1.1 200"), "{ok2}");
        assert_eq!(gw.last_observed_trust_remote_code(), Some(true));

        let dead_body = r#"{"model":"default","messages":[{"role":"user","content":"trigger-dead"}]}"#;
        let dead_resp = send_raw_http(
            port2,
            &format!(
                "POST /v1/chat/completions HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {key2}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{dead_body}",
                dead_body.len()
            ),
        );
        assert!(dead_resp.starts_with("HTTP/1.1 503"), "{dead_resp}");
        assert!(dead_resp.contains("session_unavailable"));
        assert!(pruned.lock().unwrap().iter().any(|s| s == "mipo-gpu"));

        gw.shutdown();
    }
}
