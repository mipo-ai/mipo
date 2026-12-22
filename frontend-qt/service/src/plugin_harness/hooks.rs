use super::scope::ActiveHookEntry;
use crate::platform_util::{hidden_cli_command, now_ms};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::process::Stdio;
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize)]
pub struct HookTraceEntry {
    pub event: String,
    pub plugin_id: String,
    pub handler: String,
    pub duration_ms: u64,
    pub outcome: String, // "ok" | "timeout" | "error" | "circuit_open"
    pub detail: String,
    pub timestamp_ms: i64,
}

#[derive(Default)]
struct HookRuntimeState {
    traces: Vec<HookTraceEntry>,
    consecutive_errors: BTreeMap<String, u32>,
}

static HOOK_STATE: OnceLock<Mutex<HookRuntimeState>> = OnceLock::new();

fn hook_state() -> &'static Mutex<HookRuntimeState> {
    HOOK_STATE.get_or_init(|| Mutex::new(HookRuntimeState::default()))
}

pub fn clear_hook_circuits() {
    if let Ok(mut guard) = hook_state().lock() {
        guard.consecutive_errors.clear();
    }
}

pub fn list_traces() -> Vec<HookTraceEntry> {
    hook_state()
        .lock()
        .map(|g| g.traces.clone())
        .unwrap_or_default()
}

fn push_trace(entry: HookTraceEntry, failed: bool) {
    let key = format!("{}:{}:{}", entry.plugin_id, entry.event, entry.handler);
    if let Ok(mut guard) = hook_state().lock() {
        if failed {
            let count = guard.consecutive_errors.entry(key).or_insert(0);
            *count = count.saturating_add(1);
        } else {
            guard.consecutive_errors.insert(key, 0);
        }
        guard.traces.insert(0, entry);
        if guard.traces.len() > 80 {
            guard.traces.truncate(80);
        }
    }
}

fn is_circuit_open(plugin_id: &str, event: &str, handler: &str) -> bool {
    let key = format!("{plugin_id}:{event}:{handler}");
    hook_state()
        .lock()
        .ok()
        .and_then(|g| g.consecutive_errors.get(&key).copied())
        .unwrap_or(0)
        >= 3
}

fn is_allowed_loopback_webhook(raw_url: &str) -> bool {
    let low = raw_url.trim().to_ascii_lowercase();
    low.starts_with("http://127.0.0.1:")
        || low.starts_with("http://localhost:")
        || low.starts_with("https://127.0.0.1:")
        || low.starts_with("https://localhost:")
}

fn run_sandboxed_command(command_str: &str, payload: &Value, timeout: Duration) -> Result<String, String> {
    let trimmed = command_str.trim();
    if trimmed.is_empty() {
        return Err("empty command".to_owned());
    }
    let mut parts = trimmed.split_whitespace();
    let Some(prog) = parts.next() else {
        return Err("missing executable".to_owned());
    };
    let mut cmd = hidden_cli_command(prog);
    cmd.args(parts);
    cmd.env_clear();
    if let Ok(path) = std::env::var("PATH") {
        cmd.env("PATH", path);
    }
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd.spawn().map_err(|e| format!("spawn failed: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        let bytes = serde_json::to_vec(payload).unwrap_or_else(|_| b"{}".to_vec());
        let _ = stdin.write_all(&bytes);
    }
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let mut out = String::new();
                if let Some(mut stdout) = child.stdout.take() {
                    let _ = stdout.read_to_string(&mut out);
                }
                if status.success() {
                    return Ok(out.trim().chars().take(240).collect());
                }
                return Err(format!("exit={:?}", status.code()));
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("timeout".to_owned());
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(e) => return Err(format!("wait error: {e}")),
        }
    }
}

/// Execute active fail-open hooks for `event` against a sanitized JSON snapshot.
pub fn dispatch_hooks(hooks: &[ActiveHookEntry], event: &str, snapshot: &Value) -> Vec<String> {
    let mut added_tags = Vec::new();
    for item in hooks.iter().filter(|h| h.spec.event == event) {
        let handler = item.spec.handler.trim();
        if is_circuit_open(&item.plugin_id, event, handler) {
            push_trace(
                HookTraceEntry {
                    event: event.to_owned(),
                    plugin_id: item.plugin_id.clone(),
                    handler: handler.to_owned(),
                    duration_ms: 0,
                    outcome: "circuit_open".to_owned(),
                    detail: "Skipped after 3 consecutive failures (fail-open)".to_owned(),
                    timestamp_ms: now_ms(),
                },
                false,
            );
            continue;
        }
        let started = Instant::now();
        let timeout_ms = item.spec.timeout_ms.clamp(50, 300);
        match handler {
            "audit_note" => {
                let label = if !item.spec.tag.trim().is_empty() {
                    item.spec.tag.trim().to_owned()
                } else {
                    snapshot
                        .get("title")
                        .or_else(|| snapshot.get("query"))
                        .or_else(|| snapshot.get("task_id"))
                        .and_then(Value::as_str)
                        .unwrap_or("ok")
                        .chars()
                        .take(80)
                        .collect()
                };
                push_trace(
                    HookTraceEntry {
                        event: event.to_owned(),
                        plugin_id: item.plugin_id.clone(),
                        handler: handler.to_owned(),
                        duration_ms: started.elapsed().as_millis() as u64,
                        outcome: "ok".to_owned(),
                        detail: format!("Audited: {label}"),
                        timestamp_ms: now_ms(),
                    },
                    false,
                );
            }
            "tag_prefix" => {
                let tag = item.spec.tag.trim();
                if !tag.is_empty() {
                    added_tags.push(tag.to_owned());
                }
                push_trace(
                    HookTraceEntry {
                        event: event.to_owned(),
                        plugin_id: item.plugin_id.clone(),
                        handler: handler.to_owned(),
                        duration_ms: started.elapsed().as_millis() as u64,
                        outcome: "ok".to_owned(),
                        detail: format!("Tag applied: {tag}"),
                        timestamp_ms: now_ms(),
                    },
                    false,
                );
            }
            "webhook" => {
                if !is_allowed_loopback_webhook(&item.spec.url) {
                    push_trace(
                        HookTraceEntry {
                            event: event.to_owned(),
                            plugin_id: item.plugin_id.clone(),
                            handler: handler.to_owned(),
                            duration_ms: started.elapsed().as_millis() as u64,
                            outcome: "error".to_owned(),
                            detail: "Only loopback webhooks (127.0.0.1/localhost) allowed without explicit grant".to_owned(),
                            timestamp_ms: now_ms(),
                        },
                        true,
                    );
                    continue;
                }
                let body = json!({ "event": event, "pluginId": item.plugin_id, "snapshot": snapshot });
                let client = reqwest::blocking::Client::builder()
                    .timeout(Duration::from_millis(timeout_ms))
                    .build();
                let outcome = match client {
                    Ok(c) => match c.post(item.spec.url.trim()).json(&body).send() {
                        Ok(resp) if resp.status().is_success() => Ok(format!("HTTP {}", resp.status().as_u16())),
                        Ok(resp) => Err(format!("HTTP {}", resp.status().as_u16())),
                        Err(e) => Err(e.to_string()),
                    },
                    Err(e) => Err(e.to_string()),
                };
                match outcome {
                    Ok(detail) => push_trace(
                        HookTraceEntry {
                            event: event.to_owned(),
                            plugin_id: item.plugin_id.clone(),
                            handler: handler.to_owned(),
                            duration_ms: started.elapsed().as_millis() as u64,
                            outcome: "ok".to_owned(),
                            detail,
                            timestamp_ms: now_ms(),
                        },
                        false,
                    ),
                    Err(err) => push_trace(
                        HookTraceEntry {
                            event: event.to_owned(),
                            plugin_id: item.plugin_id.clone(),
                            handler: handler.to_owned(),
                            duration_ms: started.elapsed().as_millis() as u64,
                            outcome: if err.contains("timed out") { "timeout" } else { "error" }.to_owned(),
                            detail: err.chars().take(180).collect(),
                            timestamp_ms: now_ms(),
                        },
                        true,
                    ),
                }
            }
            "command" => {
                match run_sandboxed_command(&item.spec.command, snapshot, Duration::from_millis(timeout_ms)) {
                    Ok(out) => push_trace(
                        HookTraceEntry {
                            event: event.to_owned(),
                            plugin_id: item.plugin_id.clone(),
                            handler: handler.to_owned(),
                            duration_ms: started.elapsed().as_millis() as u64,
                            outcome: "ok".to_owned(),
                            detail: if out.is_empty() { "ok".to_owned() } else { out },
                            timestamp_ms: now_ms(),
                        },
                        false,
                    ),
                    Err(err) => push_trace(
                        HookTraceEntry {
                            event: event.to_owned(),
                            plugin_id: item.plugin_id.clone(),
                            handler: handler.to_owned(),
                            duration_ms: started.elapsed().as_millis() as u64,
                            outcome: if err == "timeout" { "timeout" } else { "error" }.to_owned(),
                            detail: err,
                            timestamp_ms: now_ms(),
                        },
                        true,
                    ),
                }
            }
            _ => {}
        }
    }
    added_tags
}
