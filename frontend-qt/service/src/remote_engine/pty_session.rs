//! Persistent multi-session interactive PTY manager (VibeTunnel / Happy Coder pattern)
//! built on MIT-licensed `portable-pty`. Works headless / screen-locked with zero OS
//! accessibility or screen-recording permissions on macOS, Windows (ConPTY / WSL), and Linux.

use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;
use uuid::Uuid;

const MAX_BUFFER_CHUNKS: usize = 600;
const MAX_BUFFER_BYTES: usize = 192 * 1024;

pub type EventSink = Arc<dyn Fn(Value) + Send + Sync>;

struct PtyChunk {
    seq: u64,
    text: String,
}

struct PtySession {
    id: String,
    title: String,
    cwd: String,
    command: String,
    cols: u16,
    rows: u16,
    alive: Arc<Mutex<bool>>,
    exit_code: Arc<Mutex<Option<i32>>>,
    master: Arc<Mutex<Box<dyn MasterPty + Send>>>,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    child: Arc<Mutex<Box<dyn portable_pty::Child + Send + Sync>>>,
    chunks: Arc<Mutex<VecDeque<PtyChunk>>>,
    next_seq: Arc<Mutex<u64>>,
    created_at_ms: i64,
}

pub struct PtyManager {
    sessions: Mutex<HashMap<String, PtySession>>,
    sink: EventSink,
}

fn default_shell_command(env_id: &str, distro: &str) -> (String, Vec<String>) {
    #[cfg(windows)]
    {
        if env_id.starts_with("wsl:") || !distro.trim().is_empty() {
            let d = if !distro.trim().is_empty() {
                distro.trim().to_owned()
            } else {
                env_id.trim_start_matches("wsl:").to_owned()
            };
            if !d.is_empty() {
                return ("wsl.exe".to_owned(), vec!["-d".to_owned(), d]);
            }
            return ("wsl.exe".to_owned(), Vec::new());
        }
        if let Ok(comspec) = std::env::var("COMSPEC")
            && !comspec.trim().is_empty()
        {
            return ("powershell.exe".to_owned(), vec!["-NoLogo".to_owned()]);
        }
        ("cmd.exe".to_owned(), Vec::new())
    }
    #[cfg(not(windows))]
    {
        let _ = (env_id, distro);
        let shell = std::env::var("SHELL")
            .ok()
            .filter(|s| !s.trim().is_empty() && Path::new(s.trim()).exists())
            .unwrap_or_else(|| {
                if Path::new("/bin/zsh").exists() {
                    "/bin/zsh".to_owned()
                } else {
                    "/bin/bash".to_owned()
                }
            });
        (shell, vec!["-l".to_owned()])
    }
}

fn sanitize_ansi_for_plain_preview(input: &str) -> String {
    // Strip OSC/CSI escape sequences cleanly so plain QML TextArea renders crisp terminal text
    // while keeping raw ANSI intact in `raw` for full xterm renderers.
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            match chars.peek().copied() {
                Some('[') => {
                    chars.next();
                    while let Some(ch) = chars.next() {
                        if ('@'..='~').contains(&ch) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    chars.next();
                    while let Some(ch) = chars.next() {
                        if ch == '\x07' {
                            break;
                        }
                        if ch == '\x1b' && chars.peek() == Some(&'\\') {
                            chars.next();
                            break;
                        }
                    }
                }
                Some(_) => {
                    chars.next();
                }
                None => {}
            }
        } else if c == '\r' {
            if chars.peek() != Some(&'\n') {
                // carriage return overwrite indicator — skip bare CR
            }
        } else {
            out.push(c);
        }
    }
    out
}

impl PtyManager {
    pub fn new(sink: EventSink) -> Self {
        Self {
            sessions: Mutex::new(HashMap::new()),
            sink,
        }
    }

    pub fn open(&self, params: &Value) -> Value {
        let cols = params["cols"].as_u64().unwrap_or(110).clamp(40, 300) as u16;
        let rows = params["rows"].as_u64().unwrap_or(32).clamp(12, 120) as u16;
        let cwd = params["cwd"]
            .as_str()
            .or_else(|| params["projectDir"].as_str())
            .unwrap_or("")
            .trim()
            .to_owned();
        let env_id = params["envId"].as_str().unwrap_or("native").trim().to_owned();
        let distro = params["distro"].as_str().unwrap_or("").trim().to_owned();
        let startup_cmd = params["command"]
            .as_str()
            .unwrap_or("")
            .trim()
            .to_owned();
        let title = params["title"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| {
                if !startup_cmd.is_empty() {
                    startup_cmd.chars().take(36).collect()
                } else if !cwd.is_empty() {
                    Path::new(&cwd)
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Terminal")
                        .to_owned()
                } else {
                    "Terminal".to_owned()
                }
            });

        let pty_system = native_pty_system();
        let pair = match pty_system.openpty(PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        }) {
            Ok(p) => p,
            Err(e) => {
                return json!({
                    "ok": false,
                    "errorCode": "PTY_OPEN_FAILED",
                    "message": format!("无法创建远程交互终端: {e}")
                });
            }
        };

        let (prog, args) = default_shell_command(&env_id, &distro);
        let mut cmd = CommandBuilder::new(&prog);
        for a in &args {
            cmd.arg(a);
        }
        if !cwd.is_empty() && !env_id.starts_with("wsl:") && Path::new(&cwd).is_dir() {
            cmd.cwd(&cwd);
        } else if let Some(home) = dirs::home_dir() {
            cmd.cwd(home);
        }
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");

        let child = match pair.slave.spawn_command(cmd) {
            Ok(c) => c,
            Err(e) => {
                return json!({
                    "ok": false,
                    "errorCode": "PTY_SPAWN_FAILED",
                    "message": format!("启动远程 Shell ({prog}) 失败: {e}")
                });
            }
        };
        drop(pair.slave);

        let Ok(mut reader) = pair.master.try_clone_reader() else {
            return json!({
                "ok": false,
                "errorCode": "PTY_IO_FAILED",
                "message": "无法获取终端读取流"
            });
        };
        let Ok(mut writer) = pair.master.take_writer() else {
            return json!({
                "ok": false,
                "errorCode": "PTY_IO_FAILED",
                "message": "无法获取终端写入流"
            });
        };

        // Optional initial directory/command bootstrap
        if !startup_cmd.is_empty() {
            let line = format!("{startup_cmd}\n");
            let _ = writer.write_all(line.as_bytes());
            let _ = writer.flush();
        }

        let session_id = format!("pty_{}", &Uuid::new_v4().simple().to_string()[..12]);
        let alive = Arc::new(Mutex::new(true));
        let exit_code = Arc::new(Mutex::new(None));
        let chunks = Arc::new(Mutex::new(VecDeque::<PtyChunk>::new()));
        let next_seq = Arc::new(Mutex::new(1u64));
        let child_arc = Arc::new(Mutex::new(child));

        let sid_bg = session_id.clone();
        let alive_bg = Arc::clone(&alive);
        let exit_bg = Arc::clone(&exit_code);
        let chunks_bg = Arc::clone(&chunks);
        let seq_bg = Arc::clone(&next_seq);
        let child_bg = Arc::clone(&child_arc);
        let sink_bg = Arc::clone(&self.sink);

        let _ = thread::Builder::new()
            .name(format!("mipo-pty-{}", &session_id[4..10]))
            .spawn(move || {
                let mut buf = [0u8; 4096];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            let raw = String::from_utf8_lossy(&buf[..n]).into_owned();
                            let plain = sanitize_ansi_for_plain_preview(&raw);
                            let seq = {
                                let mut s = seq_bg.lock().unwrap();
                                let cur = *s;
                                *s += 1;
                                cur
                            };
                            {
                                let mut q = chunks_bg.lock().unwrap();
                                q.push_back(PtyChunk {
                                    seq,
                                    text: plain.clone(),
                                });
                                let mut total_bytes: usize =
                                    q.iter().map(|c| c.text.len()).sum();
                                while q.len() > MAX_BUFFER_CHUNKS || total_bytes > MAX_BUFFER_BYTES {
                                    if let Some(popped) = q.pop_front() {
                                        total_bytes = total_bytes.saturating_sub(popped.text.len());
                                    } else {
                                        break;
                                    }
                                }
                            }
                            (sink_bg)(json!({
                                "kind": "pty_output",
                                "sessionId": sid_bg,
                                "seq": seq,
                                "data": plain,
                                "raw": raw,
                            }));
                        }
                        Err(_) => break,
                    }
                }
                let code = child_bg
                    .lock()
                    .ok()
                    .and_then(|mut c| c.wait().ok())
                    .map(|st| st.exit_code() as i32);
                if let Ok(mut ec) = exit_bg.lock() {
                    *ec = code;
                }
                if let Ok(mut a) = alive_bg.lock() {
                    *a = false;
                }
                (sink_bg)(json!({
                    "kind": "pty_exit",
                    "sessionId": sid_bg,
                    "exitCode": code.unwrap_or(0),
                }));
            });

        let created_at_ms = crate::api::now_ms();
        let session = PtySession {
            id: session_id.clone(),
            title: title.clone(),
            cwd: cwd.clone(),
            command: if startup_cmd.is_empty() { prog } else { startup_cmd },
            cols,
            rows,
            alive,
            exit_code,
            master: Arc::new(Mutex::new(pair.master)),
            writer: Arc::new(Mutex::new(writer)),
            child: child_arc,
            chunks,
            next_seq,
            created_at_ms,
        };
        if let Ok(mut map) = self.sessions.lock() {
            // Keep at most 12 active PTY sessions per host
            if map.len() >= 12 {
                let oldest_dead = map
                    .values()
                    .find(|s| !*s.alive.lock().unwrap())
                    .map(|s| s.id.clone());
                if let Some(id) = oldest_dead {
                    map.remove(&id);
                }
            }
            map.insert(session_id.clone(), session);
        }

        json!({
            "ok": true,
            "sessionId": session_id,
            "title": title,
            "cwd": cwd,
            "cols": cols,
            "rows": rows,
            "createdAtMs": created_at_ms,
        })
    }

    pub fn write(&self, params: &Value) -> Value {
        let sid = params["sessionId"].as_str().unwrap_or("").trim();
        let data = params["data"].as_str().unwrap_or("");
        if sid.is_empty() {
            return json!({ "ok": false, "errorCode": "INVALID_INPUT", "message": "缺少 sessionId" });
        }
        let writer = {
            let map = self.sessions.lock().unwrap();
            map.get(sid).map(|s| Arc::clone(&s.writer))
        };
        let Some(writer) = writer else {
            return json!({ "ok": false, "errorCode": "PTY_NOT_FOUND", "message": "远程终端会话不存在或已关闭" });
        };
        let mut guard = writer.lock().unwrap();
        if let Err(e) = guard.write_all(data.as_bytes()).and_then(|_| guard.flush()) {
            return json!({ "ok": false, "errorCode": "PTY_WRITE_FAILED", "message": format!("写入终端失败: {e}") });
        }
        json!({ "ok": true, "sessionId": sid, "written": data.len() })
    }

    pub fn resize(&self, params: &Value) -> Value {
        let sid = params["sessionId"].as_str().unwrap_or("").trim();
        let cols = params["cols"].as_u64().unwrap_or(110).clamp(40, 300) as u16;
        let rows = params["rows"].as_u64().unwrap_or(32).clamp(12, 120) as u16;
        let master = {
            let mut map = self.sessions.lock().unwrap();
            if let Some(s) = map.get_mut(sid) {
                s.cols = cols;
                s.rows = rows;
                Some(Arc::clone(&s.master))
            } else {
                None
            }
        };
        let Some(master) = master else {
            return json!({ "ok": false, "errorCode": "PTY_NOT_FOUND", "message": "远程终端会话不存在" });
        };
        let _ = master.lock().unwrap().resize(PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        });
        json!({ "ok": true, "sessionId": sid, "cols": cols, "rows": rows })
    }

    pub fn read(&self, params: &Value) -> Value {
        let sid = params["sessionId"].as_str().unwrap_or("").trim();
        let after_seq = params["afterSeq"].as_u64().unwrap_or(0);
        let map = self.sessions.lock().unwrap();
        let Some(s) = map.get(sid) else {
            return json!({ "ok": false, "errorCode": "PTY_NOT_FOUND", "message": "远程终端会话不存在" });
        };
        let q = s.chunks.lock().unwrap();
        let mut combined = String::new();
        let mut last_seq = after_seq;
        for ch in q.iter() {
            if ch.seq > after_seq {
                combined.push_str(&ch.text);
                last_seq = last_seq.max(ch.seq);
            }
        }
        let alive = *s.alive.lock().unwrap();
        let exit_code = *s.exit_code.lock().unwrap();
        let head_seq = (*s.next_seq.lock().unwrap()).saturating_sub(1);
        json!({
            "ok": true,
            "sessionId": sid,
            "alive": alive,
            "exitCode": exit_code,
            "lastSeq": last_seq.max(head_seq),
            "data": combined,
        })
    }

    pub fn list(&self) -> Value {
        let map = self.sessions.lock().unwrap();
        let mut items: Vec<Value> = map
            .values()
            .map(|s| {
                json!({
                    "sessionId": s.id,
                    "title": s.title,
                    "cwd": s.cwd,
                    "command": s.command,
                    "cols": s.cols,
                    "rows": s.rows,
                    "alive": *s.alive.lock().unwrap(),
                    "exitCode": *s.exit_code.lock().unwrap(),
                    "createdAtMs": s.created_at_ms,
                })
            })
            .collect();
        items.sort_by(|a, b| {
            b["createdAtMs"]
                .as_i64()
                .cmp(&a["createdAtMs"].as_i64())
        });
        json!({ "ok": true, "sessions": items })
    }

    pub fn close(&self, params: &Value) -> Value {
        let sid = params["sessionId"].as_str().unwrap_or("").trim();
        let removed = self.sessions.lock().unwrap().remove(sid);
        if let Some(sess) = removed {
            if let Ok(mut child) = sess.child.lock() {
                let _ = child.kill();
            }
            return json!({ "ok": true, "sessionId": sid, "closed": true });
        }
        json!({ "ok": true, "sessionId": sid, "closed": false })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_ansi_strips_csi_and_osc_cleanly() {
        let raw = "\x1b]0;zsh\x07\x1b[32mhello\x1b[0m world\r\n";
        assert_eq!(sanitize_ansi_for_plain_preview(raw), "hello world\n");
    }

    #[test]
    fn pty_manager_opens_writes_reads_and_closes_session() {
        let sink: EventSink = Arc::new(|_| {});
        let mgr = PtyManager::new(sink);
        let opened = mgr.open(&json!({ "cols": 80, "rows": 24 }));
        assert_eq!(opened["ok"], true);
        let sid = opened["sessionId"].as_str().unwrap().to_owned();

        let w = mgr.write(&json!({ "sessionId": sid, "data": "echo MIPO_PTY_OK\n" }));
        assert_eq!(w["ok"], true);

        let mut seen = String::new();
        for _ in 0..25 {
            std::thread::sleep(std::time::Duration::from_millis(80));
            let r = mgr.read(&json!({ "sessionId": sid, "afterSeq": 0 }));
            seen = r["data"].as_str().unwrap_or("").to_owned();
            if seen.contains("MIPO_PTY_OK") {
                break;
            }
        }
        assert!(seen.contains("MIPO_PTY_OK"), "expected PTY output, got: {seen:?}");

        let closed = mgr.close(&json!({ "sessionId": sid }));
        assert_eq!(closed["closed"], true);
    }
}
