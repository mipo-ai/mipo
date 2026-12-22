//! Structured Streaming AI Agent Engine (Phase 2) supporting:
//! 1. Claude Code native NDJSON stream (`claude -p --output-format stream-json --verbose [--resume]`)
//! 2. OpenAI Codex native JSONL stream (`codex exec --json` / `codex exec resume <id> --json`)
//! 3. ACP (Agent Client Protocol) bidirectional JSON-RPC 2.0 over stdio (`opencode acp`, `gemini --experimental-acp`, `goose acp`, etc.)
//!    including live remote `session/request_permission` approval/rejection!
//! 4. Async non-blocking generic CLI streaming fallback (never hits the old 38s timeout).

use super::probe;
use super::pty_session::EventSink;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use uuid::Uuid;

const MAX_SESSION_EVENTS: usize = 500;

struct AgentSession {
    id: String,
    agent_id: String,
    protocol: String,
    project_dir: String,
    cli_path: String,
    custom_cli: String,
    external_session_id: Arc<Mutex<String>>,
    acp_session_id: Arc<Mutex<String>>,
    status: Arc<Mutex<String>>, // "idle" | "running" | "waiting_permission" | "done" | "error"
    events: Arc<Mutex<Vec<Value>>>,
    next_seq: Arc<Mutex<u64>>,
    active_child: Arc<Mutex<Option<Child>>>,
    acp_stdin: Arc<Mutex<Option<ChildStdin>>>,
    acp_next_rpc_id: Arc<Mutex<u64>>,
    created_at_ms: i64,
}

pub struct AgentSessionManager {
    sessions: Mutex<HashMap<String, AgentSession>>,
    sink: EventSink,
}

fn push_event(
    events: &Arc<Mutex<Vec<Value>>>,
    next_seq: &Arc<Mutex<u64>>,
    sink: &EventSink,
    session_id: &str,
    mut ev: Value,
) {
    let seq = {
        let mut s = next_seq.lock().unwrap();
        let cur = *s;
        *s += 1;
        cur
    };
    if let Some(obj) = ev.as_object_mut() {
        obj.insert("seq".to_owned(), json!(seq));
        obj.insert("sessionId".to_owned(), json!(session_id));
        obj.insert("atMs".to_owned(), json!(crate::api::now_ms()));
    }
    {
        let mut list = events.lock().unwrap();
        list.push(ev.clone());
        if list.len() > MAX_SESSION_EVENTS {
            let drain = list.len() - MAX_SESSION_EVENTS;
            list.drain(0..drain);
        }
    }
    (sink)(json!({
        "kind": "agent_event",
        "sessionId": session_id,
        "event": ev,
    }));
}

fn detect_protocol(agent_id: &str, cli_path: &str, custom_cli: &str) -> String {
    if !custom_cli.trim().is_empty() {
        let low = custom_cli.to_ascii_lowercase();
        if low.contains("acp") {
            return "acp".to_owned();
        }
        return "cli".to_owned();
    }
    if let Some(spec) = probe::find_spec(agent_id) {
        if !cli_path.is_empty() && spec.protocol != "gui" {
            return spec.protocol.to_owned();
        }
    }
    "cli".to_owned()
}

/// Parse one NDJSON line emitted by `claude -p --output-format stream-json --verbose`.
pub(crate) fn parse_claude_stream_line(line: &str) -> (Option<String>, Vec<Value>) {
    let Ok(v) = serde_json::from_str::<Value>(line.trim()) else {
        return (None, Vec::new());
    };
    let ext_sid = v["session_id"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let kind = v["type"].as_str().unwrap_or("");
    let mut out = Vec::new();
    match kind {
        "assistant" => {
            if let Some(arr) = v["message"]["content"].as_array() {
                for block in arr {
                    match block["type"].as_str().unwrap_or("") {
                        "text" => {
                            if let Some(t) = block["text"].as_str()
                                && !t.is_empty()
                            {
                                out.push(json!({ "type": "assistant_text", "text": t }));
                            }
                        }
                        "thinking" => {
                            if let Some(t) = block["thinking"].as_str()
                                && !t.is_empty()
                            {
                                out.push(json!({ "type": "thinking", "text": t }));
                            }
                        }
                        "tool_use" => {
                            out.push(json!({
                                "type": "tool_call",
                                "name": block["name"].as_str().unwrap_or("tool"),
                                "input": block["input"],
                            }));
                        }
                        _ => {}
                    }
                }
            }
        }
        "user" => {
            if let Some(arr) = v["message"]["content"].as_array() {
                for block in arr {
                    if block["type"].as_str() == Some("tool_result") {
                        let content = block["content"]
                            .as_str()
                            .map(ToOwned::to_owned)
                            .unwrap_or_else(|| block["content"].to_string());
                        out.push(json!({
                            "type": "tool_result",
                            "isError": block["is_error"].as_bool().unwrap_or(false),
                            "output": content.chars().take(1200).collect::<String>(),
                        }));
                    }
                }
            }
        }
        "result" => {
            let text = v["result"].as_str().unwrap_or("");
            let is_err = v["is_error"].as_bool().unwrap_or(false);
            out.push(json!({
                "type": if is_err { "error" } else { "turn_done" },
                "text": text,
                "durationMs": v["duration_ms"].as_i64().unwrap_or(0),
                "costUsd": v["total_cost_usd"].as_f64().unwrap_or(0.0),
            }));
        }
        _ => {}
    }
    (ext_sid, out)
}

/// Parse one JSONL line emitted by `codex exec --json`.
pub(crate) fn parse_codex_stream_line(line: &str) -> (Option<String>, Vec<Value>) {
    let Ok(v) = serde_json::from_str::<Value>(line.trim()) else {
        return (None, Vec::new());
    };
    let ext_sid = v["thread_id"]
        .as_str()
        .or_else(|| v["session_id"].as_str())
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let kind = v["type"].as_str().unwrap_or("");
    let mut out = Vec::new();
    match kind {
        "item.completed" | "item.started" => {
            let item = &v["item"];
            let item_type = item["type"].as_str().unwrap_or("");
            if item_type == "agent_message"
                && let Some(t) = item["text"].as_str()
                && !t.is_empty()
            {
                out.push(json!({ "type": "assistant_text", "text": t }));
            } else if item_type == "reasoning"
                && let Some(t) = item["text"].as_str()
                && !t.is_empty()
            {
                out.push(json!({ "type": "thinking", "text": t }));
            } else if item_type == "command_execution" {
                let cmd_str = item["command"].as_str().unwrap_or("");
                if kind == "item.started" {
                    out.push(json!({ "type": "tool_call", "name": "shell", "input": { "command": cmd_str } }));
                } else {
                    out.push(json!({
                        "type": "tool_result",
                        "isError": item["exit_code"].as_i64().unwrap_or(0) != 0,
                        "output": item["aggregated_output"].as_str().unwrap_or("").chars().take(1200).collect::<String>(),
                    }));
                }
            } else if item_type == "file_change" {
                out.push(json!({
                    "type": "tool_call",
                    "name": "file_change",
                    "input": item["changes"],
                }));
            }
        }
        "turn.completed" => {
            out.push(json!({ "type": "turn_done", "text": "" }));
        }
        "error" | "turn.failed" => {
            let msg = v["message"]
                .as_str()
                .or_else(|| v["error"]["message"].as_str())
                .unwrap_or("Codex 执行失败");
            out.push(json!({ "type": "error", "text": msg }));
        }
        _ => {}
    }
    (ext_sid, out)
}

impl AgentSessionManager {
    pub fn new(sink: EventSink) -> Self {
        Self {
            sessions: Mutex::new(HashMap::new()),
            sink,
        }
    }

    pub fn start(&self, params: &Value) -> Value {
        let agent_id = params["agentId"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("claude-code")
            .to_owned();
        let project_dir = params["projectDir"]
            .as_str()
            .unwrap_or("")
            .trim()
            .to_owned();
        let custom_cli = params["cliCommand"]
            .as_str()
            .unwrap_or("")
            .trim()
            .to_owned();
        let resume_id = params["resumeSessionId"]
            .as_str()
            .or_else(|| params["conversationId"].as_str())
            .unwrap_or("")
            .trim()
            .to_owned();

        let cli_path = if !custom_cli.is_empty() {
            custom_cli
                .split_whitespace()
                .next()
                .map(probe::find_cli_executable)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| custom_cli.split_whitespace().next().unwrap_or("").to_owned())
        } else {
            probe::find_spec(&agent_id)
                .and_then(|s| s.cli_bins.iter().map(|b| probe::find_cli_executable(b)).find(|p| !p.is_empty()))
                .unwrap_or_default()
        };

        if cli_path.is_empty() {
            return json!({
                "ok": false,
                "errorCode": "CLI_NOT_FOUND",
                "message": format!("目标电脑未检测到 {agent_id} CLI，请确认已安装或切换到「远程终端」/「窗口直控」模式")
            });
        }

        let protocol = detect_protocol(&agent_id, &cli_path, &custom_cli);
        let session_id = format!("ag_{}", &Uuid::new_v4().simple().to_string()[..12]);
        let created_at_ms = crate::api::now_ms();

        let sess = AgentSession {
            id: session_id.clone(),
            agent_id: agent_id.clone(),
            protocol: protocol.clone(),
            project_dir: project_dir.clone(),
            cli_path: cli_path.clone(),
            custom_cli,
            external_session_id: Arc::new(Mutex::new(resume_id)),
            acp_session_id: Arc::new(Mutex::new(String::new())),
            status: Arc::new(Mutex::new("idle".to_owned())),
            events: Arc::new(Mutex::new(Vec::new())),
            next_seq: Arc::new(Mutex::new(1)),
            active_child: Arc::new(Mutex::new(None)),
            acp_stdin: Arc::new(Mutex::new(None)),
            acp_next_rpc_id: Arc::new(Mutex::new(1)),
            created_at_ms,
        };

        if protocol == "acp" {
            self.bootstrap_acp_process(&sess);
        }

        self.sessions.lock().unwrap().insert(session_id.clone(), sess);

        json!({
            "ok": true,
            "sessionId": session_id,
            "agentId": agent_id,
            "protocol": protocol,
            "cliPath": cli_path,
            "projectDir": project_dir,
            "createdAtMs": created_at_ms,
        })
    }

    fn bootstrap_acp_process(&self, sess: &AgentSession) {
        let mut cmd = super::hidden_cli_command(&sess.cli_path);
        if !sess.custom_cli.is_empty() {
            let parts: Vec<&str> = sess.custom_cli.split_whitespace().collect();
            for a in parts.iter().skip(1) {
                cmd.arg(a);
            }
        } else if sess.agent_id == "opencode" {
            cmd.arg("acp");
        } else if sess.agent_id == "gemini" {
            cmd.arg("--experimental-acp");
        } else {
            cmd.arg("acp");
        }
        if !sess.project_dir.is_empty() && Path::new(&sess.project_dir).is_dir() {
            cmd.current_dir(&sess.project_dir);
        }
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let Ok(mut child) = cmd.spawn() else {
            *sess.status.lock().unwrap() = "error".to_owned();
            push_event(
                &sess.events,
                &sess.next_seq,
                &self.sink,
                &sess.id,
                json!({ "type": "error", "text": format!("无法启动 ACP 进程 ({})", sess.cli_path) }),
            );
            return;
        };

        let mut stdin = child.stdin.take();
        let stdout = child.stdout.take();
        let cwd = if sess.project_dir.is_empty() {
            probe::home_dir().to_string_lossy().into_owned()
        } else {
            sess.project_dir.clone()
        };

        // Send ACP JSON-RPC 2.0 initialize + session/new handshake
        if let Some(ref mut sin) = stdin {
            let init_msg = json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": {
                    "protocolVersion": 1,
                    "clientInfo": { "name": "MIPO Remote", "version": env!("CARGO_PKG_VERSION") },
                    "clientCapabilities": {}
                }
            });
            let new_sess_msg = json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "session/new",
                "params": { "cwd": cwd, "mcpServers": [] }
            });
            let _ = writeln!(sin, "{init_msg}");
            let _ = writeln!(sin, "{new_sess_msg}");
            let _ = sin.flush();
            *sess.acp_next_rpc_id.lock().unwrap() = 3;
        }

        *sess.acp_stdin.lock().unwrap() = stdin;
        *sess.active_child.lock().unwrap() = Some(child);

        if let Some(out) = stdout {
            let sid = sess.id.clone();
            let events = Arc::clone(&sess.events);
            let next_seq = Arc::clone(&sess.next_seq);
            let status = Arc::clone(&sess.status);
            let acp_sid = Arc::clone(&sess.acp_session_id);
            let sink = Arc::clone(&self.sink);
            let _ = thread::Builder::new()
                .name(format!("mipo-acp-{}", &sid[3..9]))
                .spawn(move || {
                    for line in BufReader::new(out).lines().flatten() {
                        let trimmed = line.trim();
                        if trimmed.is_empty() {
                            continue;
                        }
                        let Ok(msg) = serde_json::from_str::<Value>(trimmed) else {
                            continue;
                        };
                        // Capture session/new result
                        if msg["id"].as_u64() == Some(2)
                            && let Some(new_id) = msg["result"]["sessionId"].as_str()
                        {
                            *acp_sid.lock().unwrap() = new_id.to_owned();
                            push_event(
                                &events,
                                &next_seq,
                                &sink,
                                &sid,
                                json!({ "type": "status", "status": "idle", "text": format!("ACP 会话已就绪 ({new_id})") }),
                            );
                            continue;
                        }
                        let method = msg["method"].as_str().unwrap_or("");
                        if method == "session/update" {
                            let update = &msg["params"]["update"];
                            let utype = update["sessionUpdate"].as_str().unwrap_or("");
                            if utype == "agent_message_chunk"
                                && let Some(t) = update["content"]["text"].as_str()
                            {
                                push_event(&events, &next_seq, &sink, &sid, json!({ "type": "assistant_text", "text": t }));
                            } else if utype == "agent_thought_chunk"
                                && let Some(t) = update["content"]["text"].as_str()
                            {
                                push_event(&events, &next_seq, &sink, &sid, json!({ "type": "thinking", "text": t }));
                            } else if utype == "tool_call" || utype == "tool_call_update" {
                                push_event(
                                    &events,
                                    &next_seq,
                                    &sink,
                                    &sid,
                                    json!({
                                        "type": "tool_call",
                                        "name": update["title"].as_str().unwrap_or("tool"),
                                        "status": update["status"].as_str().unwrap_or(""),
                                        "input": update,
                                    }),
                                );
                            }
                        } else if method == "session/request_permission" {
                            *status.lock().unwrap() = "waiting_permission".to_owned();
                            push_event(
                                &events,
                                &next_seq,
                                &sink,
                                &sid,
                                json!({
                                    "type": "permission_request",
                                    "rpcId": msg["id"],
                                    "title": msg["params"]["toolCall"]["title"].as_str().unwrap_or("请求执行操作"),
                                    "options": msg["params"]["options"],
                                }),
                            );
                        } else if msg.get("result").is_some() && msg["id"].as_u64().unwrap_or(0) >= 3 {
                            *status.lock().unwrap() = "idle".to_owned();
                            push_event(&events, &next_seq, &sink, &sid, json!({ "type": "turn_done", "text": "" }));
                        } else if let Some(err) = msg.get("error") {
                            *status.lock().unwrap() = "error".to_owned();
                            push_event(
                                &events,
                                &next_seq,
                                &sink,
                                &sid,
                                json!({ "type": "error", "text": err["message"].as_str().unwrap_or("ACP 错误") }),
                            );
                        }
                    }
                    *status.lock().unwrap() = "done".to_owned();
                });
        }
    }

    pub fn send(&self, params: &Value) -> Value {
        let prompt = params["prompt"]
            .as_str()
            .or_else(|| params["text"].as_str())
            .unwrap_or("")
            .trim()
            .to_owned();
        if prompt.is_empty() {
            return json!({ "ok": false, "errorCode": "EMPTY_INPUT", "message": "发送内容不能为空" });
        }

        let sid = params["sessionId"].as_str().unwrap_or("").trim().to_owned();
        let effective_sid = if !sid.is_empty() && self.sessions.lock().unwrap().contains_key(&sid) {
            sid
        } else {
            let started = self.start(params);
            if !started["ok"].as_bool().unwrap_or(false) {
                return started;
            }
            started["sessionId"].as_str().unwrap_or("").to_owned()
        };

        let (protocol, cli_path, custom_cli, project_dir, ext_sid, acp_sid, status, events, next_seq, active_child, acp_stdin, acp_rpc_id) = {
            let map = self.sessions.lock().unwrap();
            let Some(s) = map.get(&effective_sid) else {
                return json!({ "ok": false, "errorCode": "SESSION_NOT_FOUND", "message": "Agent 会话不存在" });
            };
            (
                s.protocol.clone(),
                s.cli_path.clone(),
                s.custom_cli.clone(),
                s.project_dir.clone(),
                Arc::clone(&s.external_session_id),
                Arc::clone(&s.acp_session_id),
                Arc::clone(&s.status),
                Arc::clone(&s.events),
                Arc::clone(&s.next_seq),
                Arc::clone(&s.active_child),
                Arc::clone(&s.acp_stdin),
                Arc::clone(&s.acp_next_rpc_id),
            )
        };

        push_event(
            &events,
            &next_seq,
            &self.sink,
            &effective_sid,
            json!({ "type": "user_message", "text": prompt }),
        );
        *status.lock().unwrap() = "running".to_owned();

        if protocol == "acp" {
            let rpc_id = {
                let mut g = acp_rpc_id.lock().unwrap();
                let id = *g;
                *g += 1;
                id
            };
            let target_acp_sid = acp_sid.lock().unwrap().clone();
            let req = json!({
                "jsonrpc": "2.0",
                "id": rpc_id,
                "method": "session/prompt",
                "params": {
                    "sessionId": target_acp_sid,
                    "prompt": [{ "type": "text", "text": prompt }]
                }
            });
            let mut stdin_guard = acp_stdin.lock().unwrap();
            if let Some(ref mut sin) = *stdin_guard
                && writeln!(sin, "{req}").and_then(|_| sin.flush()).is_ok()
            {
                return json!({
                    "ok": true,
                    "sessionId": effective_sid,
                    "protocol": "acp",
                    "streaming": true,
                });
            }
            *status.lock().unwrap() = "error".to_owned();
            return json!({ "ok": false, "errorCode": "ACP_WRITE_FAILED", "message": "ACP 会话进程已断开，请新建会话" });
        }

        // Spawn non-blocking streaming worker for Claude / Codex / Generic CLI
        let sink = Arc::clone(&self.sink);
        let sid_bg = effective_sid.clone();
        let protocol_bg = protocol.clone();
        let _ = thread::Builder::new()
            .name(format!("mipo-ag-{}", &effective_sid[3..9]))
            .spawn(move || {
                let mut cmd = super::hidden_cli_command(&cli_path);
                let prev_ext_sid = ext_sid.lock().unwrap().clone();
                if protocol_bg == "claude_stream" {
                    cmd.args(["-p", &prompt, "--output-format", "stream-json", "--verbose"]);
                    if !prev_ext_sid.is_empty() {
                        cmd.args(["--resume", &prev_ext_sid]);
                    }
                } else if protocol_bg == "codex_stream" {
                    if !prev_ext_sid.is_empty() {
                        cmd.args(["exec", "resume", &prev_ext_sid, "--json", &prompt]);
                    } else {
                        cmd.args(["exec", "--json", "--skip-git-repo-check", &prompt]);
                    }
                } else {
                    let parts: Vec<&str> = custom_cli.split_whitespace().collect();
                    for a in parts.iter().skip(1) {
                        cmd.arg(a);
                    }
                    cmd.arg(&prompt);
                }

                if !project_dir.is_empty() && Path::new(&project_dir).is_dir() {
                    cmd.current_dir(&project_dir);
                }
                cmd.stdin(Stdio::null())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped());

                let mut child = match cmd.spawn() {
                    Ok(c) => c,
                    Err(e) => {
                        *status.lock().unwrap() = "error".to_owned();
                        push_event(
                            &events,
                            &next_seq,
                            &sink,
                            &sid_bg,
                            json!({ "type": "error", "text": format!("启动 {cli_path} 失败: {e}") }),
                        );
                        return;
                    }
                };
                let stdout = child.stdout.take();
                let stderr = child.stderr.take();
                *active_child.lock().unwrap() = Some(child);

                // Drain stderr in parallel so it never deadlocks the pipe
                let stderr_handle = stderr.map(|se| {
                    thread::spawn(move || {
                        let mut lines = Vec::new();
                        for l in BufReader::new(se).lines().take(80).flatten() {
                            if !l.trim().is_empty() {
                                lines.push(l);
                            }
                        }
                        lines.join("\n")
                    })
                });

                let mut emitted_turn_done = false;
                if let Some(so) = stdout {
                    for line in BufReader::new(so).lines().flatten() {
                        if protocol_bg == "claude_stream" {
                            let (maybe_sid, parsed) = parse_claude_stream_line(&line);
                            if let Some(s) = maybe_sid {
                                *ext_sid.lock().unwrap() = s;
                            }
                            for ev in parsed {
                                if ev["type"] == "turn_done" || ev["type"] == "error" {
                                    emitted_turn_done = true;
                                }
                                push_event(&events, &next_seq, &sink, &sid_bg, ev);
                            }
                        } else if protocol_bg == "codex_stream" {
                            let (maybe_sid, parsed) = parse_codex_stream_line(&line);
                            if let Some(s) = maybe_sid {
                                *ext_sid.lock().unwrap() = s;
                            }
                            for ev in parsed {
                                if ev["type"] == "turn_done" || ev["type"] == "error" {
                                    emitted_turn_done = true;
                                }
                                push_event(&events, &next_seq, &sink, &sid_bg, ev);
                            }
                        } else if !line.trim().is_empty() {
                            push_event(
                                &events,
                                &next_seq,
                                &sink,
                                &sid_bg,
                                json!({ "type": "assistant_text", "text": format!("{line}\n") }),
                            );
                        }
                    }
                }

                let exit_code = active_child
                    .lock()
                    .unwrap()
                    .take()
                    .and_then(|mut c| c.wait().ok())
                    .and_then(|s| s.code())
                    .unwrap_or(0);
                let err_tail = stderr_handle
                    .and_then(|h| h.join().ok())
                    .unwrap_or_default();

                if exit_code != 0 && !emitted_turn_done {
                    *status.lock().unwrap() = "error".to_owned();
                    let msg = if err_tail.trim().is_empty() {
                        format!("进程异常退出 (exit={exit_code})")
                    } else {
                        err_tail.chars().take(1200).collect()
                    };
                    push_event(&events, &next_seq, &sink, &sid_bg, json!({ "type": "error", "text": msg }));
                } else {
                    *status.lock().unwrap() = "idle".to_owned();
                    if !emitted_turn_done {
                        push_event(&events, &next_seq, &sink, &sid_bg, json!({ "type": "turn_done", "text": "" }));
                    }
                }
            });

        json!({
            "ok": true,
            "sessionId": effective_sid,
            "protocol": protocol,
            "streaming": true,
        })
    }

    pub fn approve(&self, params: &Value) -> Value {
        let sid = params["sessionId"].as_str().unwrap_or("").trim();
        let rpc_id = params
            .get("rpcId")
            .or_else(|| params.get("requestId"))
            .cloned()
            .unwrap_or(Value::Null);
        let option_id = if let Some(explicit) = params["optionId"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
            explicit
        } else if params["approve"].as_bool() == Some(false) {
            "cancelled"
        } else {
            "allow_once"
        };
        let outcome = if option_id == "cancelled" || option_id == "reject" {
            json!({ "outcome": "cancelled" })
        } else {
            json!({ "outcome": "selected", "optionId": option_id })
        };
        let map = self.sessions.lock().unwrap();
        let Some(s) = map.get(sid) else {
            return json!({ "ok": false, "errorCode": "SESSION_NOT_FOUND", "message": "会话不存在" });
        };
        let resp = json!({
            "jsonrpc": "2.0",
            "id": rpc_id,
            "result": { "outcome": outcome }
        });
        let mut sin_guard = s.acp_stdin.lock().unwrap();
        if let Some(ref mut sin) = *sin_guard
            && writeln!(sin, "{resp}").and_then(|_| sin.flush()).is_ok()
        {
            *s.status.lock().unwrap() = "running".to_owned();
            return json!({ "ok": true, "sessionId": sid, "optionId": option_id });
        }
        json!({ "ok": false, "errorCode": "ACP_APPROVE_FAILED", "message": "无法向 ACP 进程发送审批响应" })
    }

    pub fn stop(&self, params: &Value) -> Value {
        let sid = params["sessionId"].as_str().unwrap_or("").trim();
        let map = self.sessions.lock().unwrap();
        let Some(s) = map.get(sid) else {
            return json!({ "ok": true, "stopped": false });
        };
        if let Some(mut child) = s.active_child.lock().unwrap().take() {
            let _ = child.kill();
        }
        *s.acp_stdin.lock().unwrap() = None;
        *s.status.lock().unwrap() = "idle".to_owned();
        push_event(
            &s.events,
            &s.next_seq,
            &self.sink,
            sid,
            json!({ "type": "status", "status": "idle", "text": "已手动中止当前任务" }),
        );
        json!({ "ok": true, "sessionId": sid, "stopped": true })
    }

    pub fn close(&self, params: &Value) -> Value {
        let sid = params["sessionId"].as_str().unwrap_or("").trim();
        let mut map = self.sessions.lock().unwrap();
        if let Some(s) = map.remove(sid) {
            if let Some(mut child) = s.active_child.lock().unwrap().take() {
                let _ = child.kill();
            }
            *s.acp_stdin.lock().unwrap() = None;
            return json!({ "ok": true, "sessionId": sid, "closed": true });
        }
        json!({ "ok": true, "sessionId": sid, "closed": false })
    }

    pub fn read(&self, params: &Value) -> Value {
        let sid = params["sessionId"].as_str().unwrap_or("").trim();
        let after_seq = params["afterSeq"]
            .as_u64()
            .or_else(|| params["sinceSeq"].as_u64())
            .unwrap_or(0);
        let map = self.sessions.lock().unwrap();
        let Some(s) = map.get(sid) else {
            return json!({ "ok": false, "errorCode": "SESSION_NOT_FOUND", "message": "Agent 会话不存在" });
        };
        let list = s.events.lock().unwrap();
        let filtered: Vec<Value> = list
            .iter()
            .filter(|ev| ev["seq"].as_u64().unwrap_or(0) > after_seq)
            .cloned()
            .collect();
        let last_seq = list
            .last()
            .and_then(|e| e["seq"].as_u64())
            .unwrap_or(after_seq);
        json!({
            "ok": true,
            "sessionId": sid,
            "agentId": s.agent_id,
            "protocol": s.protocol,
            "status": s.status.lock().unwrap().clone(),
            "externalSessionId": s.external_session_id.lock().unwrap().clone(),
            "lastSeq": last_seq,
            "events": filtered,
        })
    }

    pub fn list(&self) -> Value {
        let map = self.sessions.lock().unwrap();
        let mut items: Vec<Value> = map
            .values()
            .map(|s| {
                json!({
                    "sessionId": s.id,
                    "agentId": s.agent_id,
                    "protocol": s.protocol,
                    "projectDir": s.project_dir,
                    "status": s.status.lock().unwrap().clone(),
                    "createdAtMs": s.created_at_ms,
                })
            })
            .collect();
        items.sort_by(|a, b| b["createdAtMs"].as_i64().cmp(&a["createdAtMs"].as_i64()));
        json!({ "ok": true, "sessions": items })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_claude_and_codex_streaming_ndjson_events() {
        let claude_line = r#"{"type":"assistant","session_id":"sess-42","message":{"content":[{"type":"text","text":"Hello world"},{"type":"tool_use","name":"Bash","input":{"command":"ls"}}]}}"#;
        let (sid, evs) = parse_claude_stream_line(claude_line);
        assert_eq!(sid.as_deref(), Some("sess-42"));
        assert_eq!(evs.len(), 2);
        assert_eq!(evs[0]["type"], "assistant_text");
        assert_eq!(evs[1]["type"], "tool_call");
        assert_eq!(evs[1]["name"], "Bash");

        let codex_line = r#"{"type":"item.completed","thread_id":"thr-99","item":{"type":"agent_message","text":"Done refactoring"}}"#;
        let (tsid, cevs) = parse_codex_stream_line(codex_line);
        assert_eq!(tsid.as_deref(), Some("thr-99"));
        assert_eq!(cevs.len(), 1);
        assert_eq!(cevs[0]["text"], "Done refactoring");
    }
}
