//! Conversation JSONL/brain scanning and CLI dispatch for `mipo.remote`.

use crate::wsl::{home_dir, is_test_mode, list_wsl_home_directories};
use mipo_sidecar_rpc::{hide_console_window, now_ms};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, UNIX_EPOCH};

fn is_boilerplate_prompt(raw: &str) -> bool {
    let t = raw.trim();
    t.is_empty()
        || t.starts_with("<environment_context>")
        || t.starts_with("<permissions")
        || t.starts_with("<app-context>")
        || t.starts_with("<multi_agent_role>")
        || t.starts_with("<INSTRUCTIONS")
        || t.starts_with("<turn_aborted")
        || t.starts_with("# AGENTS.md")
        || t.starts_with("<command-message>")
}

fn compact_title(raw: &str) -> String {
    let collapsed: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let chars: Vec<char> = collapsed.chars().collect();
    if chars.len() > 72 {
        let mut s: String = chars[..69].iter().collect();
        s.push_str("...");
        s
    } else {
        collapsed
    }
}

fn extract_first_text_field(val: &Value) -> String {
    if let Some(s) = val.as_str() {
        return if is_boilerplate_prompt(s) {
            String::new()
        } else {
            compact_title(s)
        };
    }
    if let Some(arr) = val.as_array() {
        for item in arr {
            if let Some(t) = item["text"].as_str()
                && !is_boilerplate_prompt(t)
            {
                return compact_title(t);
            }
        }
    }
    String::new()
}

fn file_mtime_ms(p: &Path) -> i64 {
    fs::metadata(p)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn collect_newest_jsonl_files(root: &Path, limit: usize) -> Vec<(PathBuf, i64)> {
    if !root.is_dir() {
        return Vec::new();
    }
    let mut files = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().and_then(|s| s.to_str()) == Some("jsonl") {
                files.push((p.clone(), file_mtime_ms(&p)));
            }
        }
    }
    files.sort_by(|a, b| b.1.cmp(&a.1));
    files.truncate(limit);
    files
}

fn parse_codex_session_file(path: &Path, mtime_ms: i64) -> Option<Value> {
    let f = File::open(path).ok()?;
    let reader = BufReader::new(f);
    let mut session_id = String::new();
    let mut cwd = String::new();
    let mut title = String::new();

    for line in reader.lines().take(40).flatten() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(obj) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        let kind = obj["type"].as_str().unwrap_or("");
        let payload = &obj["payload"];
        if kind == "session_meta" {
            if session_id.is_empty() {
                session_id = payload["session_id"]
                    .as_str()
                    .or_else(|| payload["id"].as_str())
                    .unwrap_or("")
                    .to_owned();
            }
            if cwd.is_empty() {
                cwd = payload["cwd"].as_str().unwrap_or("").to_owned();
            }
        } else if kind == "turn_context" && cwd.is_empty() {
            cwd = payload["cwd"].as_str().unwrap_or("").to_owned();
        } else if title.is_empty()
            && kind == "response_item"
            && payload["role"].as_str() == Some("user")
        {
            title = extract_first_text_field(&payload["content"]);
        } else if title.is_empty()
            && kind == "event_msg"
            && payload["type"].as_str() == Some("user_message")
        {
            let msg = payload["message"].as_str().unwrap_or("");
            if !is_boilerplate_prompt(msg) {
                title = compact_title(msg);
            }
        }
        if !session_id.is_empty() && !cwd.is_empty() && !title.is_empty() {
            break;
        }
    }

    if session_id.is_empty() {
        session_id = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_owned();
    }
    if title.is_empty() {
        let dir_name = Path::new(&cwd)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        title = if !dir_name.is_empty() {
            dir_name.to_owned()
        } else {
            session_id.chars().take(18).collect()
        };
    }

    Some(json!({
        "id": session_id,
        "title": title,
        "source": "codex",
        "projectDir": cwd,
        "windowTitle": "",
        "updatedAtMs": mtime_ms,
        "active": false
    }))
}

fn parse_claude_session_file(path: &Path, mtime_ms: i64) -> Option<Value> {
    let f = File::open(path).ok()?;
    let reader = BufReader::new(f);
    let mut session_id = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_owned();
    let mut cwd = String::new();
    let mut custom_title = String::new();
    let mut first_prompt = String::new();

    for line in reader.lines().take(30).flatten() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(obj) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        let kind = obj["type"].as_str().unwrap_or("");
        if let Some(sid) = obj["sessionId"].as_str()
            && !sid.is_empty()
        {
            session_id = sid.to_owned();
        }
        if cwd.is_empty()
            && let Some(c) = obj["cwd"].as_str()
        {
            cwd = c.to_owned();
        }
        if kind == "custom-title" && custom_title.is_empty() {
            custom_title = compact_title(obj["customTitle"].as_str().unwrap_or(""));
        } else if kind == "user" && first_prompt.is_empty() {
            first_prompt = extract_first_text_field(&obj["message"]["content"]);
        }
    }

    let title = if !custom_title.is_empty() {
        custom_title
    } else if !first_prompt.is_empty() {
        first_prompt
    } else {
        session_id.chars().take(18).collect()
    };

    Some(json!({
        "id": session_id,
        "title": title,
        "source": "claude-code",
        "projectDir": cwd,
        "windowTitle": "",
        "updatedAtMs": mtime_ms,
        "active": false
    }))
}

pub fn scan_remote_conversations(
    agent_id: &str,
    window_list: &[Value],
    active_window_title: &str,
    selected_conv_id: &str,
    base_home_dir: &str,
) -> Vec<Value> {
    let home = if base_home_dir.trim().is_empty() {
        home_dir()
    } else {
        PathBuf::from(base_home_dir.trim())
    };
    let mut out = Vec::new();
    let mut seen_ids = HashSet::new();

    if !is_test_mode() {
        let now = now_ms();
        for w in window_list {
            let title = w["title"].as_str().unwrap_or("").trim();
            if title.is_empty() {
                continue;
            }
            let id = format!("win:{title}");
            if !seen_ids.insert(id.clone()) {
                continue;
            }
            let is_current = if selected_conv_id.is_empty() {
                w["focused"].as_bool().unwrap_or(false) || title == active_window_title
            } else {
                selected_conv_id == id
            };
            out.push(json!({
                "id": id,
                "title": compact_title(title),
                "source": "window",
                "projectDir": "",
                "windowTitle": title,
                "updatedAtMs": now,
                "active": is_current
            }));
        }
    }

    if agent_id == "codex" {
        let mut scan_root = |root: &Path, env_id: &str, distro: &str| {
            for (p, mt) in collect_newest_jsonl_files(&root.join(".codex/sessions"), 14) {
                if let Some(mut item) = parse_codex_session_file(&p, mt) {
                    let id = item["id"].as_str().unwrap_or("").to_owned();
                    if id.is_empty() || !seen_ids.insert(id.clone()) {
                        continue;
                    }
                    if let Some(obj) = item.as_object_mut() {
                        obj.insert(
                            "active".to_owned(),
                            Value::Bool(!selected_conv_id.is_empty() && selected_conv_id == id),
                        );
                        if !env_id.is_empty() {
                            obj.insert("envId".to_owned(), json!(env_id));
                        }
                        if !distro.is_empty() {
                            obj.insert("distro".to_owned(), json!(distro));
                        }
                    }
                    out.push(item);
                }
            }
        };
        scan_root(&home, "", "");
        if base_home_dir.trim().is_empty() {
            for (unc_home, env_id, distro) in list_wsl_home_directories() {
                scan_root(Path::new(&unc_home), &env_id, &distro);
            }
        }
    } else if agent_id == "claude-code" {
        let mut scan_root = |root: &Path, env_id: &str, distro: &str| {
            for (p, mt) in collect_newest_jsonl_files(&root.join(".claude/projects"), 14) {
                if let Some(mut item) = parse_claude_session_file(&p, mt) {
                    let id = item["id"].as_str().unwrap_or("").to_owned();
                    if id.is_empty() || !seen_ids.insert(id.clone()) {
                        continue;
                    }
                    if let Some(obj) = item.as_object_mut() {
                        obj.insert(
                            "active".to_owned(),
                            Value::Bool(!selected_conv_id.is_empty() && selected_conv_id == id),
                        );
                        if !env_id.is_empty() {
                            obj.insert("envId".to_owned(), json!(env_id));
                        }
                        if !distro.is_empty() {
                            obj.insert("distro".to_owned(), json!(distro));
                        }
                    }
                    out.push(item);
                }
            }
        };
        scan_root(&home, "", "");
        if base_home_dir.trim().is_empty() {
            for (unc_home, env_id, distro) in list_wsl_home_directories() {
                scan_root(Path::new(&unc_home), &env_id, &distro);
            }
        }
    } else if agent_id == "antigravity" {
        let brain_dir = home.join(".gemini/antigravity/brain");
        if let Ok(rd) = fs::read_dir(&brain_dir) {
            let mut dirs: Vec<(PathBuf, i64)> = rd
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .map(|p| {
                    let mt = file_mtime_ms(&p);
                    (p, mt)
                })
                .collect();
            dirs.sort_by(|a, b| b.1.cmp(&a.1));
            for (d, mt) in dirs {
                let id = d
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_owned();
                if id.is_empty() || id == "tempmediaStorage" || !seen_ids.insert(id.clone()) {
                    continue;
                }
                let mut title = format!("对话 {}", id.chars().take(8).collect::<String>());
                let tf = d.join(".system_generated/logs/transcript.jsonl");
                if let Ok(f) = File::open(&tf) {
                    for line in BufReader::new(f).lines().take(12).flatten() {
                        if let Ok(row) = serde_json::from_str::<Value>(&line)
                            && row["role"].as_str() == Some("user")
                        {
                            let txt = extract_first_text_field(&row["text"]);
                            if !txt.is_empty() {
                                title = txt;
                                break;
                            }
                        }
                    }
                }
                out.push(json!({
                    "id": id,
                    "title": title,
                    "source": "antigravity",
                    "projectDir": "",
                    "windowTitle": "",
                    "updatedAtMs": mt,
                    "active": !selected_conv_id.is_empty() && selected_conv_id == id
                }));
                if out.len() >= 15 {
                    break;
                }
            }
        }
    }

    out.sort_by(|a, b| {
        let aa = a["active"].as_bool().unwrap_or(false);
        let ab = b["active"].as_bool().unwrap_or(false);
        if aa != ab {
            return ab.cmp(&aa);
        }
        let wa = a["source"].as_str() == Some("window");
        let wb = b["source"].as_str() == Some("window");
        if wa != wb {
            return wb.cmp(&wa);
        }
        b["updatedAtMs"]
            .as_i64()
            .unwrap_or(0)
            .cmp(&a["updatedAtMs"].as_i64().unwrap_or(0))
    });
    out.truncate(15);
    out
}

pub fn execute_remote_cli_command(
    agent_id: &str,
    cli_path: &str,
    custom_cmd: &str,
    project_dir: &str,
    text: &str,
    conversation_id: &str,
) -> (Value, String, String) {
    let conv_id = conversation_id.trim();
    let has_resumable = !conv_id.is_empty() && !conv_id.starts_with("win:");
    let mut program = cli_path.to_owned();
    #[allow(unused_mut)]
    let mut args: Vec<String>;

    if !custom_cmd.trim().is_empty() {
        #[cfg(windows)]
        {
            program = "cmd.exe".to_owned();
            let escaped = text.replace('"', "\"\"");
            let cmd_str = if custom_cmd.contains("{prompt}") {
                custom_cmd.replace("{prompt}", &format!("\"{escaped}\""))
            } else {
                format!("{custom_cmd} \"{escaped}\"")
            };
            args = vec!["/c".to_owned(), cmd_str];
        }
        #[cfg(not(windows))]
        {
            program = "/bin/sh".to_owned();
            let escaped = text.replace('\'', "'\\''");
            let cmd_str = if custom_cmd.contains("{prompt}") {
                custom_cmd.replace("{prompt}", &format!("'{escaped}'"))
            } else {
                format!("{custom_cmd} '{escaped}'")
            };
            args = vec!["-c".to_owned(), cmd_str];
        }
    } else if agent_id == "codex" {
        args = if has_resumable {
            vec![
                "exec".to_owned(),
                "resume".to_owned(),
                conv_id.to_owned(),
                text.to_owned(),
            ]
        } else {
            vec!["exec".to_owned(), text.to_owned()]
        };
    } else if agent_id == "claude-code" {
        args = if has_resumable {
            vec![
                "--resume".to_owned(),
                conv_id.to_owned(),
                "-p".to_owned(),
                text.to_owned(),
            ]
        } else {
            vec!["-p".to_owned(), text.to_owned()]
        };
    } else {
        args = vec![text.to_owned()];
    }

    #[cfg(windows)]
    {
        let low = program.to_ascii_lowercase();
        if custom_cmd.trim().is_empty() && (low.ends_with(".cmd") || low.ends_with(".bat")) {
            let orig = program;
            program = "cmd.exe".to_owned();
            args.insert(0, orig);
            args.insert(0, "/c".to_owned());
        }
    }

    let mut cmd = Command::new(&program);
    cmd.args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    hide_console_window(&mut cmd);
    if !project_dir.trim().is_empty() && Path::new(project_dir.trim()).is_dir() {
        cmd.current_dir(project_dir.trim());
    }

    let timer = Instant::now();
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(_) => {
            return (
                json!({
                    "ok": false,
                    "errorCode": "CLI_START_FAILED",
                    "message": format!("无法启动 CLI：{program}")
                }),
                String::new(),
                String::new(),
            );
        }
    };

    let deadline = Instant::now() + Duration::from_secs(25);
    let mut timed_out = false;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if Instant::now() >= deadline {
                    timed_out = true;
                    let _ = child.kill();
                    break;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(_) => break,
        }
    }

    let output = child.wait_with_output();
    let (exit_code, out_s, err_s) = match output {
        Ok(o) => (
            if timed_out {
                -1
            } else {
                o.status.code().unwrap_or(-1)
            },
            String::from_utf8_lossy(&o.stdout).trim().to_owned(),
            String::from_utf8_lossy(&o.stderr).trim().to_owned(),
        ),
        Err(_) => (-1, String::new(), String::new()),
    };

    let combined = if out_s.is_empty() {
        err_s.clone()
    } else if err_s.is_empty() {
        out_s.clone()
    } else {
        format!("{out_s}\n{err_s}")
    };
    let last_out: String = combined.chars().take(12000).collect();
    let cli_label = Path::new(&program)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(&program)
        .to_owned();
    let ok = !timed_out && exit_code == 0;
    let res = json!({
        "ok": ok,
        "channelUsed": "cli",
        "exitCode": exit_code,
        "timedOut": timed_out,
        "output": out_s.chars().take(8000).collect::<String>(),
        "stderr": err_s.chars().take(4000).collect::<String>(),
        "durationMs": timer.elapsed().as_millis() as i64,
        "echoedText": text,
        "message": if ok {
            "CLI 执行完成".to_owned()
        } else if err_s.is_empty() {
            "CLI 执行超时或返回非零状态".to_owned()
        } else {
            err_s
        }
    });
    (res, last_out, cli_label)
}
