//! MIPO LoadTest (`mipo.loadtest`) MAPS v4 native sidecar.
//! Async HTTP/HTTPS concurrent load testing engine over JSON-RPC 2.0 stdio.

use mipo_sidecar_rpc::{
    RpcContext, RpcErr, SidecarHandler, normalize_local_path, now_iso_utc, serve_stdio,
};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use reqwest::{Method, Url};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::runtime::Runtime;
use tokio::sync::watch;

#[derive(Clone, Debug)]
struct TimelinePoint {
    sec: i64,
    rps: i64,
    p95_ms: f64,
    errors: i64,
}

struct RunState {
    running: bool,
    url: String,
    method: String,
    concurrency: i64,
    duration_sec: i64,
    total_requests: i64,
    started_at: Option<Instant>,
    final_elapsed_ms: i64,
    started: i64,
    completed: i64,
    succeeded: i64,
    failed: i64,
    bytes_received: i64,
    last_tick_completed: i64,
    last_tick_ms: i64,
    current_rps: f64,
    bucket_sec: i64,
    bucket_count: i64,
    bucket_errors: i64,
    bucket_latencies: Vec<f64>,
    latencies_ms: Vec<f64>,
    status_counts: BTreeMap<String, i64>,
    error_samples: Vec<String>,
    timeline: Vec<TimelinePoint>,
    last_error: String,
    stop_tx: Option<watch::Sender<bool>>,
    stopping: Arc<AtomicBool>,
    run_id: u64,
}

impl Default for RunState {
    fn default() -> Self {
        Self {
            running: false,
            url: String::new(),
            method: "GET".to_owned(),
            concurrency: 10,
            duration_sec: 15,
            total_requests: 0,
            started_at: None,
            final_elapsed_ms: 0,
            started: 0,
            completed: 0,
            succeeded: 0,
            failed: 0,
            bytes_received: 0,
            last_tick_completed: 0,
            last_tick_ms: 0,
            current_rps: 0.0,
            bucket_sec: 0,
            bucket_count: 0,
            bucket_errors: 0,
            bucket_latencies: Vec::new(),
            latencies_ms: Vec::new(),
            status_counts: BTreeMap::new(),
            error_samples: Vec::new(),
            timeline: Vec::new(),
            last_error: String::new(),
            stop_tx: None,
            stopping: Arc::new(AtomicBool::new(false)),
            run_id: 0,
        }
    }
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    if sorted.len() == 1 {
        return sorted[0];
    }
    let rank = p.clamp(0.0, 1.0) * (sorted.len() - 1) as f64;
    let lo = rank.floor() as usize;
    let hi = rank.ceil() as usize;
    let frac = rank - lo as f64;
    sorted[lo] * (1.0 - frac) + sorted[hi] * frac
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn is_loopback_host(host: &str) -> bool {
    let h = host.trim().to_ascii_lowercase();
    matches!(h.as_str(), "localhost" | "127.0.0.1" | "::1" | "[::1]")
}

fn parse_headers(raw: Option<&Value>) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let Some(val) = raw else {
        return out;
    };
    if let Some(obj) = val.as_object() {
        for (k, v) in obj {
            let kt = k.trim();
            if !kt.is_empty() {
                let vt = v
                    .as_str()
                    .map(|s| s.trim().to_owned())
                    .unwrap_or_else(|| v.to_string());
                out.push((kt.to_owned(), vt));
            }
        }
        return out;
    }
    if let Some(text) = val.as_str() {
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some(idx) = trimmed.find(':') {
                let k = trimmed[..idx].trim();
                let v = trimmed[idx + 1..].trim();
                if !k.is_empty() {
                    out.push((k.to_owned(), v.to_owned()));
                }
            }
        }
    }
    out
}

impl RunState {
    fn reset_counters(&mut self) {
        self.started_at = None;
        self.final_elapsed_ms = 0;
        self.started = 0;
        self.completed = 0;
        self.succeeded = 0;
        self.failed = 0;
        self.bytes_received = 0;
        self.last_tick_completed = 0;
        self.last_tick_ms = 0;
        self.current_rps = 0.0;
        self.bucket_sec = 0;
        self.bucket_count = 0;
        self.bucket_errors = 0;
        self.bucket_latencies.clear();
        self.latencies_ms.clear();
        self.status_counts.clear();
        self.error_samples.clear();
        self.timeline.clear();
        self.last_error.clear();
    }

    fn sample_tick(&mut self) {
        if !self.running {
            return;
        }
        let elapsed = self
            .started_at
            .map(|t| t.elapsed().as_millis() as i64)
            .unwrap_or(0);
        let dt = (elapsed - self.last_tick_ms).max(1);
        let delta_done = self.completed - self.last_tick_completed;
        self.current_rps = delta_done as f64 * 1000.0 / dt as f64;
        self.last_tick_completed = self.completed;
        self.last_tick_ms = elapsed;

        let sec = elapsed / 1000;
        if sec > self.bucket_sec {
            let mut sorted_bucket = self.bucket_latencies.clone();
            sorted_bucket.sort_by(|a, b| a.total_cmp(b));
            if self.timeline.len() >= 300 {
                self.timeline.remove(0);
            }
            self.timeline.push(TimelinePoint {
                sec: self.bucket_sec + 1,
                rps: self.bucket_count,
                p95_ms: round1(percentile(&sorted_bucket, 0.95)),
                errors: self.bucket_errors,
            });
            self.bucket_sec = sec;
            self.bucket_count = 0;
            self.bucket_errors = 0;
            self.bucket_latencies.clear();
        }
    }

    fn flush_final_bucket(&mut self) {
        if self.bucket_count > 0 && self.timeline.len() < 300 {
            let mut sorted_bucket = self.bucket_latencies.clone();
            sorted_bucket.sort_by(|a, b| a.total_cmp(b));
            self.timeline.push(TimelinePoint {
                sec: self.bucket_sec + 1,
                rps: self.bucket_count,
                p95_ms: round1(percentile(&sorted_bucket, 0.95)),
                errors: self.bucket_errors,
            });
            self.bucket_count = 0;
            self.bucket_errors = 0;
            self.bucket_latencies.clear();
        }
    }

    fn snapshot(&self) -> Value {
        let elapsed_ms = if self.running {
            self.started_at
                .map(|t| t.elapsed().as_millis() as i64)
                .unwrap_or(0)
        } else {
            self.final_elapsed_ms
        };
        let effective_ms = (elapsed_ms.max(1)) as f64;

        let mut sorted = self.latencies_ms.clone();
        sorted.sort_by(|a, b| a.total_cmp(b));

        let sum_ms: f64 = sorted.iter().sum();
        let min_ms = sorted.first().copied().unwrap_or(0.0);
        let max_ms = sorted.last().copied().unwrap_or(0.0);
        let avg_ms = if sorted.is_empty() {
            0.0
        } else {
            sum_ms / sorted.len() as f64
        };
        let p50_ms = percentile(&sorted, 0.50);
        let p95_ms = percentile(&sorted, 0.95);
        let p99_ms = percentile(&sorted, 0.99);
        let avg_rps = if self.completed > 0 {
            self.completed as f64 * 1000.0 / effective_ms
        } else {
            0.0
        };
        let success_rate = if self.completed > 0 {
            round2(self.succeeded as f64 * 100.0 / self.completed as f64)
        } else {
            0.0
        };

        let mut status_map = Map::new();
        for (k, v) in &self.status_counts {
            status_map.insert(k.clone(), json!(v));
        }

        let timeline: Vec<Value> = self
            .timeline
            .iter()
            .map(|pt| {
                json!({
                    "sec": pt.sec,
                    "rps": pt.rps,
                    "p95Ms": pt.p95_ms,
                    "errors": pt.errors,
                })
            })
            .collect();

        json!({
            "running": self.running,
            "url": self.url,
            "method": self.method,
            "concurrency": self.concurrency,
            "durationSec": self.duration_sec,
            "totalRequests": self.total_requests,
            "elapsedMs": elapsed_ms,
            "started": self.started,
            "completed": self.completed,
            "succeeded": self.succeeded,
            "failed": self.failed,
            "successRate": success_rate,
            "bytesReceived": self.bytes_received,
            "currentRps": round2(self.current_rps),
            "avgRps": round2(avg_rps),
            "minMs": round2(min_ms),
            "avgMs": round2(avg_ms),
            "p50Ms": round2(p50_ms),
            "p95Ms": round2(p95_ms),
            "p99Ms": round2(p99_ms),
            "maxMs": round2(max_ms),
            "statusCounts": Value::Object(status_map),
            "errorSamples": self.error_samples,
            "timeline": timeline,
            "lastError": self.last_error,
        })
    }
}

struct LoadTestSidecar {
    rt: Runtime,
    state: Arc<Mutex<RunState>>,
}

impl LoadTestSidecar {
    fn new() -> Self {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .worker_threads(4)
            .thread_name("mipo-loadtest")
            .build()
            .expect("tokio runtime");
        Self {
            rt,
            state: Arc::new(Mutex::new(RunState::default())),
        }
    }

    fn start(&self, ctx: &RpcContext, config: &Value) -> Value {
        let raw_url = config["url"].as_str().unwrap_or("").trim();
        let Ok(parsed) = Url::parse(raw_url) else {
            return json!({
                "ok": false,
                "code": "INVALID_URL",
                "message": "请输入合法的 HTTP 或 HTTPS 目标地址"
            });
        };
        let scheme = parsed.scheme().to_ascii_lowercase();
        let Some(host_str) = parsed.host_str() else {
            return json!({
                "ok": false,
                "code": "INVALID_URL",
                "message": "请输入合法的 HTTP 或 HTTPS 目标地址"
            });
        };
        if (scheme != "http" && scheme != "https") || host_str.is_empty() {
            return json!({
                "ok": false,
                "code": "INVALID_URL",
                "message": "请输入合法的 HTTP 或 HTTPS 目标地址"
            });
        }

        let req_method_str = config["method"]
            .as_str()
            .unwrap_or("GET")
            .trim()
            .to_ascii_uppercase();
        let method = match req_method_str.as_str() {
            "GET" => Method::GET,
            "POST" => Method::POST,
            "PUT" => Method::PUT,
            "DELETE" => Method::DELETE,
            "PATCH" => Method::PATCH,
            "HEAD" => Method::HEAD,
            _ => {
                return json!({
                    "ok": false,
                    "code": "INVALID_METHOD",
                    "message": "不支持的 HTTP 请求方法"
                });
            }
        };

        let headers_list = parse_headers(config.get("headers"));
        let body_bytes = config["body"].as_str().unwrap_or("").as_bytes().to_vec();
        let concurrency = config["concurrency"].as_i64().unwrap_or(10).clamp(1, 100);
        let duration_sec = config["durationSec"].as_i64().unwrap_or(15).clamp(1, 300);
        let total_requests = config["totalRequests"]
            .as_i64()
            .unwrap_or(0)
            .clamp(0, 100_000);
        let timeout_ms = config["timeoutMs"]
            .as_i64()
            .unwrap_or(10_000)
            .clamp(500, 60_000) as u64;
        let bypass_proxy = config["bypassSystemProxy"].as_bool().unwrap_or(true);
        let url_string = parsed.to_string();
        let no_proxy = bypass_proxy || is_loopback_host(host_str);

        let mut header_map = HeaderMap::new();
        let mut has_ua = false;
        let mut has_ct = false;
        for (k, v) in headers_list {
            let low = k.to_ascii_lowercase();
            if low == "user-agent" {
                has_ua = true;
            }
            if low == "content-type" {
                has_ct = true;
            }
            if let (Ok(hn), Ok(hv)) = (
                HeaderName::from_bytes(k.as_bytes()),
                HeaderValue::from_str(&v),
            ) {
                header_map.insert(hn, hv);
            }
        }
        if !has_ua {
            header_map.insert(
                reqwest::header::USER_AGENT,
                HeaderValue::from_static("MIPO-LoadTest/1.0"),
            );
        }
        if !has_ct && !body_bytes.is_empty() {
            header_map.insert(
                reqwest::header::CONTENT_TYPE,
                HeaderValue::from_static("application/json; charset=utf-8"),
            );
        }

        let mut builder = reqwest::Client::builder()
            .timeout(Duration::from_millis(timeout_ms))
            .default_headers(header_map)
            .pool_max_idle_per_host(concurrency as usize);
        if no_proxy {
            builder = builder.no_proxy();
        }
        let client = match builder.build() {
            Ok(c) => c,
            Err(err) => {
                return json!({
                    "ok": false,
                    "code": "CLIENT_INIT_FAILED",
                    "message": format!("无法初始化 HTTP 客户端：{err}")
                });
            }
        };

        let (stop_tx, stop_rx) = watch::channel(false);
        let stopping = Arc::new(AtomicBool::new(false));
        let run_id: u64;
        let snap: Value;

        {
            let mut st = self.state.lock().unwrap();
            if st.running {
                return json!({
                    "ok": false,
                    "code": "ALREADY_RUNNING",
                    "message": "压测任务正在运行中，请先停止当前任务"
                });
            }
            st.reset_counters();
            st.url = url_string.clone();
            st.method = req_method_str.clone();
            st.concurrency = concurrency;
            st.duration_sec = duration_sec;
            st.total_requests = total_requests;
            st.running = true;
            st.started_at = Some(Instant::now());
            st.stop_tx = Some(stop_tx.clone());
            st.stopping = stopping.clone();
            st.run_id += 1;
            run_id = st.run_id;
            snap = st.snapshot();
        }

        ctx.notify("progressChanged", snap.clone());

        let state_arc = self.state.clone();
        let ctx_clone = ctx.clone();
        let started_counter = Arc::new(AtomicU64::new(0));
        let body_arc = Arc::new(body_bytes);

        self.rt.spawn(async move {
            // Optional duration deadline timer
            if total_requests <= 0 {
                let tx_dl = stop_tx.clone();
                let stopping_dl = stopping.clone();
                let mut rx_dl = stop_rx.clone();
                tokio::spawn(async move {
                    tokio::select! {
                        _ = tokio::time::sleep(Duration::from_secs(duration_sec as u64)) => {
                            stopping_dl.store(true, Ordering::SeqCst);
                            let _ = tx_dl.send(true);
                        }
                        _ = rx_dl.changed() => {}
                    }
                });
            }

            // Periodic 250ms sampler
            let state_tick = state_arc.clone();
            let ctx_tick = ctx_clone.clone();
            let mut rx_tick = stop_rx.clone();
            let ticker = tokio::spawn(async move {
                let mut interval = tokio::time::interval(Duration::from_millis(250));
                interval.tick().await; // skip immediate first tick
                loop {
                    tokio::select! {
                        _ = interval.tick() => {
                            let snap_opt = {
                                let mut st = state_tick.lock().unwrap();
                                if !st.running || st.run_id != run_id {
                                    None
                                } else {
                                    st.sample_tick();
                                    Some(st.snapshot())
                                }
                            };
                            if let Some(s) = snap_opt {
                                ctx_tick.notify("progressChanged", s);
                            } else {
                                break;
                            }
                        }
                        _ = rx_tick.changed() => {
                            if *rx_tick.borrow() {
                                break;
                            }
                        }
                    }
                }
            });

            // Concurrency worker pool
            let mut handles = Vec::with_capacity(concurrency as usize);
            let limit = total_requests as u64;
            for _ in 0..concurrency {
                let client_w = client.clone();
                let url_w = url_string.clone();
                let method_w = method.clone();
                let body_w = body_arc.clone();
                let state_w = state_arc.clone();
                let started_w = started_counter.clone();
                let stopping_w = stopping.clone();
                let mut rx_w = stop_rx.clone();

                handles.push(tokio::spawn(async move {
                    loop {
                        if stopping_w.load(Ordering::SeqCst) || *rx_w.borrow() {
                            break;
                        }
                        if limit > 0 {
                            let prev = started_w.fetch_add(1, Ordering::SeqCst);
                            if prev >= limit {
                                break;
                            }
                        } else {
                            started_w.fetch_add(1, Ordering::SeqCst);
                        }

                        {
                            let mut st = state_w.lock().unwrap();
                            if st.run_id == run_id {
                                st.started += 1;
                            }
                        }

                        let req_start = Instant::now();
                        let mut rb = client_w.request(method_w.clone(), &url_w);
                        if !body_w.is_empty() && !matches!(method_w, Method::GET | Method::HEAD) {
                            rb = rb.body(body_w.as_ref().clone());
                        }

                        let outcome = tokio::select! {
                            biased;
                            _ = rx_w.changed(), if !*rx_w.borrow() => {
                                if *rx_w.borrow() {
                                    break;
                                }
                                continue;
                            }
                            res = async {
                                match rb.send().await {
                                    Ok(resp) => {
                                        let code = resp.status().as_u16() as i64;
                                        let reason = resp.status().canonical_reason().unwrap_or("").to_owned();
                                        match resp.bytes().await {
                                            Ok(bytes) => Ok((code, reason, bytes.len() as i64)),
                                            Err(err) => Err((code, err.to_string())),
                                        }
                                    }
                                    Err(err) => Err((0, err.to_string())),
                                }
                            } => res,
                        };

                        if stopping_w.load(Ordering::SeqCst) {
                            // If stop() was triggered while request was in flight and errored, skip
                            if outcome.is_err() {
                                break;
                            }
                        }

                        let latency_ms = req_start.elapsed().as_secs_f64() * 1000.0;
                        let mut st = state_w.lock().unwrap();
                        if st.run_id != run_id {
                            break;
                        }
                        st.completed += 1;
                        st.latencies_ms.push(latency_ms);
                        st.bucket_latencies.push(latency_ms);
                        st.bucket_count += 1;

                        match outcome {
                            Ok((code, reason, nbytes)) => {
                                st.bytes_received += nbytes;
                                let key = code.to_string();
                                *st.status_counts.entry(key).or_insert(0) += 1;
                                if (200..400).contains(&code) {
                                    st.succeeded += 1;
                                } else {
                                    st.failed += 1;
                                    st.bucket_errors += 1;
                                    let msg = format!("HTTP {code}: {reason}");
                                    st.last_error = msg.clone();
                                    if st.error_samples.len() < 20
                                        && !st.error_samples.contains(&msg)
                                    {
                                        st.error_samples.push(msg);
                                    }
                                }
                            }
                            Err((code, err_text)) => {
                                let key = if code > 0 {
                                    code.to_string()
                                } else {
                                    "ERR".to_owned()
                                };
                                *st.status_counts.entry(key).or_insert(0) += 1;
                                st.failed += 1;
                                st.bucket_errors += 1;
                                let msg = if code > 0 {
                                    format!("HTTP {code}: {err_text}")
                                } else if err_text.is_empty() {
                                    "网络请求失败".to_owned()
                                } else {
                                    err_text
                                };
                                st.last_error = msg.clone();
                                if st.error_samples.len() < 20 && !st.error_samples.contains(&msg) {
                                    st.error_samples.push(msg);
                                }
                            }
                        }
                    }
                }));
            }

            for h in handles {
                let _ = h.await;
            }
            let _ = stop_tx.send(true);
            ticker.abort();

            let final_snap = {
                let mut st = state_arc.lock().unwrap();
                if st.run_id != run_id || !st.running {
                    return;
                }
                st.final_elapsed_ms = st
                    .started_at
                    .map(|t| t.elapsed().as_millis() as i64)
                    .unwrap_or(st.last_tick_ms);
                st.flush_final_bucket();
                st.running = false;
                st.stop_tx = None;
                st.snapshot()
            };
            ctx_clone.notify("progressChanged", final_snap.clone());
            ctx_clone.notify("finished", final_snap);
        });

        let mut out = snap;
        if let Some(obj) = out.as_object_mut() {
            obj.insert("ok".to_owned(), Value::Bool(true));
        }
        out
    }

    fn stop(&self) -> Value {
        let st = self.state.lock().unwrap();
        if st.running {
            st.stopping.store(true, Ordering::SeqCst);
            if let Some(tx) = st.stop_tx.as_ref() {
                let _ = tx.send(true);
            }
        }
        let mut out = st.snapshot();
        if let Some(obj) = out.as_object_mut() {
            obj.insert("ok".to_owned(), Value::Bool(true));
        }
        out
    }

    fn reset(&self, ctx: &RpcContext) -> Value {
        let snap = {
            let mut st = self.state.lock().unwrap();
            if st.running {
                st.stopping.store(true, Ordering::SeqCst);
                if let Some(tx) = st.stop_tx.as_ref() {
                    let _ = tx.send(true);
                }
                st.running = false;
                st.stop_tx = None;
                st.run_id += 1;
            }
            st.reset_counters();
            st.snapshot()
        };
        ctx.notify("progressChanged", snap.clone());
        let mut out = snap;
        if let Some(obj) = out.as_object_mut() {
            obj.insert("ok".to_owned(), Value::Bool(true));
        }
        out
    }

    fn status(&self) -> Value {
        self.state.lock().unwrap().snapshot()
    }

    fn export_report(&self, file_path: &str) -> Value {
        let path = normalize_local_path(file_path);
        if path.is_empty() {
            return json!({
                "ok": false,
                "code": "INVALID_PATH",
                "message": "请先选择导出路径"
            });
        }
        let dest = Path::new(&path);
        if let Some(parent) = dest.parent()
            && !parent.as_os_str().is_empty()
        {
            let _ = fs::create_dir_all(parent);
        }

        let mut snap = self.status();
        let content = if path.to_ascii_lowercase().ends_with(".csv") {
            let mut csv = String::from("second,rps,p95_ms,errors\n");
            if let Some(tl) = snap["timeline"].as_array() {
                for row in tl {
                    csv.push_str(&format!(
                        "{},{},{},{}\n",
                        row["sec"].as_i64().unwrap_or(0),
                        row["rps"].as_i64().unwrap_or(0),
                        row["p95Ms"].as_f64().unwrap_or(0.0),
                        row["errors"].as_i64().unwrap_or(0),
                    ));
                }
            }
            csv
        } else {
            if let Some(obj) = snap.as_object_mut() {
                obj.insert("exportedAt".to_owned(), json!(now_iso_utc()));
            }
            serde_json::to_string_pretty(&snap).unwrap_or_else(|_| "{}".to_owned())
        };

        if let Err(err) = fs::write(dest, content.as_bytes()) {
            return json!({
                "ok": false,
                "code": "WRITE_FAILED",
                "message": format!("无法写入压测报告文件：{err}")
            });
        }
        json!({
            "ok": true,
            "path": path
        })
    }
}

impl SidecarHandler for LoadTestSidecar {
    fn handle(&self, ctx: &RpcContext, method: &str, params: Value) -> Result<Value, RpcErr> {
        match method {
            "start" => Ok(self.start(ctx, params.get("config").unwrap_or(&params))),
            "stop" => Ok(self.stop()),
            "reset" => Ok(self.reset(ctx)),
            "status" => Ok(self.status()),
            "exportReport" => {
                let fp = params["filePath"]
                    .as_str()
                    .or_else(|| params["path"].as_str())
                    .unwrap_or("");
                Ok(self.export_report(fp))
            }
            "app.invoke" => {
                let action = params["action"].as_str().unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
                match action {
                    "loadtest.start" => Ok(self.start(ctx, &args)),
                    "loadtest.stop" => Ok(self.stop()),
                    "loadtest.status" => Ok(self.status()),
                    _ => Err(RpcErr::new(
                        "ACTION_NOT_SUPPORTED",
                        format!("Unsupported loadtest action: {action}"),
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
        let _ = self.stop();
    }
}

fn main() {
    serve_stdio(LoadTestSidecar::new());
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[test]
    fn loadtest_runs_real_http_benchmark_and_exports_reports() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                std::thread::spawn(move || {
                    let mut s = stream;
                    let mut buf = [0u8; 1024];
                    let _ = s.read(&mut buf);
                    let resp = "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 4\r\nConnection: close\r\n\r\npong";
                    let _ = s.write_all(resp.as_bytes());
                });
            }
        });

        let sidecar = LoadTestSidecar::new();
        let sink: Vec<u8> = Vec::new();
        let ctx = RpcContext::new(Box::new(sink));
        let started = sidecar.start(
            &ctx,
            &json!({
                "url": format!("http://127.0.0.1:{port}/bench"),
                "method": "GET",
                "concurrency": 4,
                "totalRequests": 12,
                "timeoutMs": 5000,
                "bypassSystemProxy": true
            }),
        );
        assert_eq!(started["ok"], true);

        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let st = sidecar.status();
            if st["running"] == false && st["completed"].as_i64().unwrap_or(0) == 12 {
                assert_eq!(st["succeeded"], 12);
                assert_eq!(st["failed"], 0);
                assert_eq!(st["statusCounts"]["200"], 12);
                break;
            }
            assert!(Instant::now() < deadline, "loadtest timed out: {st}");
            std::thread::sleep(Duration::from_millis(30));
        }

        let tmp = tempfile::tempdir().unwrap();
        let json_path = tmp.path().join("report.json");
        let csv_path = tmp.path().join("report.csv");
        assert_eq!(
            sidecar.export_report(json_path.to_str().unwrap())["ok"],
            true
        );
        assert_eq!(
            sidecar.export_report(csv_path.to_str().unwrap())["ok"],
            true
        );
        assert!(json_path.exists());
        assert!(csv_path.exists());
    }
}
