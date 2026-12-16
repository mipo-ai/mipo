//! AI-registered verifiable background task watchers & countdown timers.
//!
//! Allows AI agents (or desktop users) to attach declarative, read-only probes
//! (`http_json`, `file_condition`, `git_condition`, `process_exit`, `deadline_checkin`)
//! to an open automation task. `mipo-ai-host --daemon` ticks active watchers every
//! 15 seconds, updating progress snapshots, finishing with verified receipts when
//! success conditions match, or moving the task into `"blocked"` (`待确认`) on failure
//! or timeout — never blindly guessing completion.

use crate::desktop_hub::DesktopHub;
use crate::sync::EngineError;
use crate::sync::local_mcp::{auto_pause_unverified_task, list_local_tasks, load_local_task, save_local_task};
use crate::vault::SharedVault;
use serde_json::{Value, json};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::process::Command;
use std::time::Duration;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

pub const MAX_ACTIVE_WATCHERS: usize = 20;
pub const MIN_INTERVAL_SECS: i64 = 15;
pub const DEFAULT_INTERVAL_SECS: i64 = 30;
pub const MAX_INTERVAL_SECS: i64 = 3600;
pub const MIN_WAIT_SECS: i64 = 30;
pub const DEFAULT_MAX_WAIT_SECS: i64 = 3600;
pub const MAX_LIFETIME_SECS: i64 = 24 * 3600;
const HTTP_TIMEOUT_SECS: u64 = 5;
const MAX_HTTP_BODY_BYTES: usize = 256 * 1024;
const MAX_FILE_TAIL_BYTES: usize = 64 * 1024;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbeOutcome {
    Pending(String),
    Completed {
        summary: String,
        validation: String,
        primary_override: Option<Value>,
    },
    NeedsConfirmation {
        status_tag: String,
        reason: String,
    },
}

pub fn validate_http_watch_url(raw: &str) -> Result<reqwest::Url, EngineError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(EngineError::new("INVALID_INPUT", "http_json watch requires a non-empty 'url'"));
    }
    let parsed = reqwest::Url::parse(trimmed)
        .map_err(|e| EngineError::new("INVALID_INPUT", format!("Invalid watch URL: {e}")))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(EngineError::new("INVALID_INPUT", "Only http:// and https:// watch URLs are permitted"));
    }
    let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
    if host.is_empty()
        || host == "0.0.0.0"
        || host == "169.254.169.254"
        || host == "metadata.google.internal"
        || host == "metadata.goog"
        || host.starts_with("169.254.")
        || host.starts_with("fe80:")
        || host.starts_with("[fe80:")
    {
        return Err(EngineError::new(
            "FORBIDDEN_WATCH_URL",
            format!("Watch URL host '{host}' is blocked by SSRF safety policy"),
        ));
    }
    Ok(parsed)
}

pub fn validate_and_build_watch(args: &Value, _task: &Value, now: i64) -> Result<Value, EngineError> {
    let kind = args
        .get("kind")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            EngineError::new(
                "INVALID_INPUT",
                "watch.kind is required (http_json | file_condition | git_condition | process_exit | deadline_checkin)",
            )
        })?;
    if !matches!(
        kind,
        "http_json" | "file_condition" | "git_condition" | "process_exit" | "deadline_checkin"
    ) {
        return Err(EngineError::new(
            "INVALID_INPUT",
            format!(
                "Unsupported watch kind '{kind}'. Arbitrary shell watches are forbidden; use http_json, file_condition, git_condition, process_exit, or deadline_checkin."
            ),
        ));
    }

    let interval_secs = args
        .get("interval_secs")
        .or_else(|| args.get("intervalSecs"))
        .and_then(Value::as_i64)
        .unwrap_or(DEFAULT_INTERVAL_SECS)
        .clamp(MIN_INTERVAL_SECS, MAX_INTERVAL_SECS);
    let max_wait_seconds = if kind == "deadline_checkin" {
        args.get("after_seconds")
            .or_else(|| args.get("afterSeconds"))
            .or_else(|| args.get("max_wait_seconds"))
            .and_then(Value::as_i64)
            .unwrap_or(300)
            .clamp(MIN_WAIT_SECS, MAX_LIFETIME_SECS)
    } else {
        args.get("max_wait_seconds")
            .or_else(|| args.get("maxWaitSeconds"))
            .and_then(Value::as_i64)
            .unwrap_or(DEFAULT_MAX_WAIT_SECS)
            .clamp(MIN_WAIT_SECS, MAX_LIFETIME_SECS)
    };

    let mut watch = json!({
        "active": true,
        "kind": kind,
        "interval_secs": interval_secs,
        "max_wait_seconds": max_wait_seconds,
        "created_at": now,
        "next_check_at": if kind == "deadline_checkin" {
            now + max_wait_seconds * 1000
        } else {
            now + interval_secs * 1000
        },
        "expires_at": now + max_wait_seconds * 1000,
        "check_count": 0,
        "last_checked_at": Value::Null,
        "last_summary": "",
    });

    match kind {
        "http_json" => {
            let raw_url = args.get("url").and_then(Value::as_str).unwrap_or("");
            let parsed = validate_http_watch_url(raw_url)?;
            let complete_when = args.get("complete_when").or_else(|| args.get("completeWhen")).cloned();
            let fail_when = args.get("fail_when").or_else(|| args.get("failWhen")).cloned();
            if complete_when.is_none() && fail_when.is_none() {
                return Err(EngineError::new(
                    "INVALID_INPUT",
                    "http_json watch requires 'complete_when' and/or 'fail_when'",
                ));
            }
            watch["url"] = json!(parsed.as_str());
            if let Some(cw) = complete_when {
                watch["complete_when"] = cw;
            }
            if let Some(fw) = fail_when {
                watch["fail_when"] = fw;
            }
        }
        "file_condition" => {
            let file_path = args
                .get("path")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| EngineError::new("INVALID_INPUT", "file_condition watch requires 'path'"))?;
            let exists_flag = args.get("exists").and_then(Value::as_bool).unwrap_or(false);
            let complete_marker = args
                .get("complete_marker")
                .or_else(|| args.get("completeMarker"))
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            let fail_marker = args
                .get("fail_marker")
                .or_else(|| args.get("failMarker"))
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            if !exists_flag && complete_marker.is_empty() && fail_marker.is_empty() {
                return Err(EngineError::new(
                    "INVALID_INPUT",
                    "file_condition watch requires exists=true, complete_marker, or fail_marker",
                ));
            }
            watch["path"] = json!(file_path);
            watch["exists"] = json!(exists_flag);
            if !complete_marker.is_empty() {
                watch["complete_marker"] = json!(complete_marker);
            }
            if !fail_marker.is_empty() {
                watch["fail_marker"] = json!(fail_marker);
            }
        }
        "git_condition" => {
            let repo_path = args
                .get("repo_path")
                .or_else(|| args.get("repoPath"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| EngineError::new("INVALID_INPUT", "git_condition watch requires 'repo_path'"))?;
            let tag = args.get("tag").and_then(Value::as_str).map(str::trim).unwrap_or("");
            let commit = args.get("commit").and_then(Value::as_str).map(str::trim).unwrap_or("");
            let branch = args.get("branch").and_then(Value::as_str).map(str::trim).unwrap_or("");
            let merged_into = args
                .get("merged_into")
                .or_else(|| args.get("mergedInto"))
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            if tag.is_empty() && commit.is_empty() && (branch.is_empty() || merged_into.is_empty()) {
                return Err(EngineError::new(
                    "INVALID_INPUT",
                    "git_condition watch requires 'tag', 'commit', or ('branch' + 'merged_into')",
                ));
            }
            watch["repo_path"] = json!(repo_path);
            if !tag.is_empty() {
                watch["tag"] = json!(tag);
            }
            if !commit.is_empty() {
                watch["commit"] = json!(commit);
            }
            if !branch.is_empty() && !merged_into.is_empty() {
                watch["branch"] = json!(branch);
                watch["merged_into"] = json!(merged_into);
            }
        }
        "process_exit" => {
            let pid = args
                .get("pid")
                .and_then(Value::as_u64)
                .filter(|&p| p > 0 && p <= u32::MAX as u64)
                .ok_or_else(|| EngineError::new("INVALID_INPUT", "process_exit watch requires positive integer 'pid'"))?;
            watch["pid"] = json!(pid);
            if let Some(lf) = args.get("log_file").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
                watch["log_file"] = json!(lf);
            }
            if let Some(cm) = args.get("complete_marker").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
                watch["complete_marker"] = json!(cm);
            }
            if let Some(fm) = args.get("fail_marker").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
                watch["fail_marker"] = json!(fm);
            }
            watch["complete_on_exit"] = json!(args.get("complete_on_exit").and_then(Value::as_bool).unwrap_or(false));
        }
        "deadline_checkin" => {
            let on_timeout = args
                .get("on_timeout")
                .or_else(|| args.get("onTimeout"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| matches!(*s, "mark_needs_confirmation" | "finish_if_ready"))
                .unwrap_or("mark_needs_confirmation");
            watch["after_seconds"] = json!(max_wait_seconds);
            watch["on_timeout"] = json!(on_timeout);
            watch["last_summary"] = json!(format!("Scheduled deadline_checkin in {max_wait_seconds}s ({on_timeout})"));
        }
        _ => {}
    }

    if let Some(primary) = args.get("primary").filter(|v| v.is_object()) {
        watch["primary"] = primary.clone();
    }
    if let Some(vs) = args
        .get("validation_summary")
        .or_else(|| args.get("validationSummary"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        watch["validation_summary"] = json!(vs);
    }

    Ok(watch)
}

fn json_path_lookup<'a>(root: &'a Value, path: &str) -> Option<&'a Value> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Some(root);
    }
    let mut cur = root;
    for part in trimmed.split('.') {
        if let Ok(idx) = part.parse::<usize>()
            && let Some(arr) = cur.as_array()
        {
            cur = arr.get(idx)?;
            continue;
        }
        cur = cur.get(part)?;
    }
    Some(cur)
}

fn match_single_condition(root: &Value, cond: &Value) -> bool {
    let path = cond.get("path").and_then(Value::as_str).unwrap_or("");
    let val_opt = json_path_lookup(root, path);
    if let Some(want_exists) = cond.get("exists").and_then(Value::as_bool) {
        let is_present = val_opt.is_some_and(|v| !v.is_null());
        if is_present != want_exists {
            return false;
        }
    }
    if let Some(eq_val) = cond.get("eq") {
        let Some(actual) = val_opt else {
            return false;
        };
        if actual != eq_val {
            return false;
        }
    }
    if let Some(ne_val) = cond.get("ne") {
        let actual = val_opt.unwrap_or(&Value::Null);
        if actual == ne_val {
            return false;
        }
    }
    if let Some(substr) = cond.get("contains").and_then(Value::as_str) {
        let Some(actual) = val_opt else {
            return false;
        };
        let as_text = match actual {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        if !as_text.contains(substr) {
            return false;
        }
    }
    // Require at least one predicate if exists/eq/ne/contains weren't all empty
    cond.get("exists").is_some()
        || cond.get("eq").is_some()
        || cond.get("ne").is_some()
        || cond.get("contains").is_some()
}

fn match_conditions(root: &Value, spec: Option<&Value>) -> bool {
    let Some(v) = spec else {
        return false;
    };
    if let Some(arr) = v.as_array() {
        !arr.is_empty() && arr.iter().all(|item| match_single_condition(root, item))
    } else if v.is_object() {
        match_single_condition(root, v)
    } else {
        false
    }
}

fn read_file_tail(path: &Path) -> std::io::Result<String> {
    let mut f = File::open(path)?;
    let len = f.metadata()?.len();
    if len > MAX_FILE_TAIL_BYTES as u64 {
        let _ = f.seek(SeekFrom::Start(len - MAX_FILE_TAIL_BYTES as u64));
    }
    let mut buf = Vec::new();
    f.take(MAX_FILE_TAIL_BYTES as u64).read_to_end(&mut buf)?;
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

fn run_git_readonly(repo_path: &str, args: &[&str]) -> Result<(bool, String), String> {
    let mut cmd = Command::new("git");
    cmd.args(["-C", repo_path, "-c", "safe.directory=*"]).args(args);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd.output().map_err(|e| e.to_string())?;
    Ok((
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).trim().to_owned(),
    ))
}

fn is_pid_alive(pid: u32) -> bool {
    #[cfg(unix)]
    {
        Command::new("kill")
            .args(["-0", &pid.to_string()])
            .status()
            .is_ok_and(|s| s.success())
    }
    #[cfg(windows)]
    {
        let mut cmd = Command::new("tasklist");
        cmd.args(["/FI", &format!("PID eq {pid}"), "/NH"]);
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd.output()
            .map(|o| {
                let txt = String::from_utf8_lossy(&o.stdout);
                txt.contains(&pid.to_string())
            })
            .unwrap_or(false)
    }
}

pub fn evaluate_probe_for_task(watch: &Value, task: &Value, now: i64) -> ProbeOutcome {
    let kind = watch.get("kind").and_then(Value::as_str).unwrap_or("");
    let expires_at = watch.get("expires_at").and_then(Value::as_i64).unwrap_or(0);
    let presigned_primary = watch.get("primary").cloned().filter(|v| v.is_object());
    let presigned_val = watch
        .get("validation_summary")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_owned();

    match kind {
        "http_json" => {
            let raw_url = watch.get("url").and_then(Value::as_str).unwrap_or("");
            let Ok(parsed) = validate_http_watch_url(raw_url) else {
                return ProbeOutcome::NeedsConfirmation {
                    status_tag: "unverified_watch_invalid".to_owned(),
                    reason: format!("Watch URL 校验失败，已移至「待确认」：{raw_url}"),
                };
            };
            let client = match reqwest::blocking::Client::builder()
                .timeout(Duration::from_secs(HTTP_TIMEOUT_SECS))
                .redirect(reqwest::redirect::Policy::none())
                .build()
            {
                Ok(c) => c,
                Err(e) => return ProbeOutcome::Pending(format!("HTTP client init failed: {e}")),
            };
            let resp = match client.get(parsed.clone()).send() {
                Ok(r) => r,
                Err(e) => {
                    if expires_at > 0 && now >= expires_at {
                        return ProbeOutcome::NeedsConfirmation {
                            status_tag: "unverified_watch_timeout".to_owned(),
                            reason: format!("巡检超时且接口不可达（{e}），请核对或点击一键完成"),
                        };
                    }
                    return ProbeOutcome::Pending(format!("Waiting for {parsed}: {e}"));
                }
            };
            if !resp.status().is_success() {
                return ProbeOutcome::Pending(format!("HTTP {}", resp.status().as_u16()));
            }
            let mut body_buf = Vec::new();
            if resp.take((MAX_HTTP_BODY_BYTES + 1) as u64).read_to_end(&mut body_buf).is_err() {
                return ProbeOutcome::Pending("Failed reading HTTP response body".to_owned());
            }
            if body_buf.len() > MAX_HTTP_BODY_BYTES {
                return ProbeOutcome::NeedsConfirmation {
                    status_tag: "unverified_watch_oversized".to_owned(),
                    reason: "巡检接口响应超过 256KB 安全限制，已停止轮询并移至「待确认」".to_owned(),
                };
            }
            let Ok(json_body) = serde_json::from_slice::<Value>(&body_buf) else {
                return ProbeOutcome::Pending("Response is not valid JSON yet".to_owned());
            };
            if match_conditions(&json_body, watch.get("fail_when")) {
                return ProbeOutcome::NeedsConfirmation {
                    status_tag: "unverified_watch_failed".to_owned(),
                    reason: format!("http_json 巡检命中失败条件（{parsed}），未标记完成，请核对处理"),
                };
            }
            if match_conditions(&json_body, watch.get("complete_when")) {
                return ProbeOutcome::Completed {
                    summary: format!("http_json probe verified completion via {parsed}"),
                    validation: if presigned_val.is_empty() {
                        format!("Verified by task_watch(http_json): {parsed}")
                    } else {
                        presigned_val
                    },
                    primary_override: presigned_primary,
                };
            }
            if expires_at > 0 && now >= expires_at {
                return ProbeOutcome::NeedsConfirmation {
                    status_tag: "unverified_watch_timeout".to_owned(),
                    reason: format!("http_json 巡检超过最大等待时间仍未满足完成条件（{parsed}），已移至「待确认」"),
                };
            }
            ProbeOutcome::Pending(format!("Checked {parsed} at {now}: still pending"))
        }
        "file_condition" => {
            let p_str = watch.get("path").and_then(Value::as_str).unwrap_or("");
            let path = Path::new(p_str);
            let exists_req = watch.get("exists").and_then(Value::as_bool).unwrap_or(false);
            let complete_marker = watch.get("complete_marker").and_then(Value::as_str).unwrap_or("");
            let fail_marker = watch.get("fail_marker").and_then(Value::as_str).unwrap_or("");
            if path.exists() {
                if !fail_marker.is_empty() || !complete_marker.is_empty() {
                    if let Ok(content) = read_file_tail(path) {
                        if !fail_marker.is_empty() && content.contains(fail_marker) {
                            return ProbeOutcome::NeedsConfirmation {
                                status_tag: "unverified_watch_failed".to_owned(),
                                reason: format!("文件 {p_str} 命中失败标记 `{fail_marker}`，请核对失败原因"),
                            };
                        }
                        if !complete_marker.is_empty() && content.contains(complete_marker) {
                            return ProbeOutcome::Completed {
                                summary: format!("file_condition probe matched '{complete_marker}' in {p_str}"),
                                validation: if presigned_val.is_empty() {
                                    format!("Verified file marker '{complete_marker}' in {p_str}")
                                } else {
                                    presigned_val
                                },
                                primary_override: presigned_primary,
                            };
                        }
                    }
                } else if exists_req {
                    return ProbeOutcome::Completed {
                        summary: format!("file_condition probe verified file exists: {p_str}"),
                        validation: if presigned_val.is_empty() {
                            format!("Verified file exists: {p_str}")
                        } else {
                            presigned_val
                        },
                        primary_override: presigned_primary,
                    };
                }
            }
            if expires_at > 0 && now >= expires_at {
                return ProbeOutcome::NeedsConfirmation {
                    status_tag: "unverified_watch_timeout".to_owned(),
                    reason: format!("文件巡检超时仍未满足条件（{p_str}），已移至「待确认」"),
                };
            }
            ProbeOutcome::Pending(format!("Waiting for file condition on {p_str}"))
        }
        "git_condition" => {
            let repo = watch.get("repo_path").and_then(Value::as_str).unwrap_or("");
            let tag = watch.get("tag").and_then(Value::as_str).unwrap_or("");
            let commit = watch.get("commit").and_then(Value::as_str).unwrap_or("");
            let branch = watch.get("branch").and_then(Value::as_str).unwrap_or("");
            let merged_into = watch.get("merged_into").and_then(Value::as_str).unwrap_or("");

            let matched = if !tag.is_empty() {
                let ref_arg = format!("refs/tags/{tag}");
                run_git_readonly(repo, &["rev-parse", "--verify", &ref_arg]).is_ok_and(|(ok, _)| ok)
            } else if !commit.is_empty() {
                let obj_arg = format!("{commit}^{{commit}}");
                run_git_readonly(repo, &["cat-file", "-e", &obj_arg]).is_ok_and(|(ok, _)| ok)
            } else if !branch.is_empty() && !merged_into.is_empty() {
                run_git_readonly(repo, &["merge-base", "--is-ancestor", branch, merged_into])
                    .is_ok_and(|(ok, _)| ok)
            } else {
                false
            };

            if matched {
                return ProbeOutcome::Completed {
                    summary: format!("git_condition verified in {repo}"),
                    validation: if presigned_val.is_empty() {
                        format!("Verified Git condition in {repo}")
                    } else {
                        presigned_val
                    },
                    primary_override: presigned_primary,
                };
            }
            if expires_at > 0 && now >= expires_at {
                return ProbeOutcome::NeedsConfirmation {
                    status_tag: "unverified_watch_timeout".to_owned(),
                    reason: format!("Git 巡检超时未检测到目标引用/合并（{repo}），已移至「待确认」"),
                };
            }
            ProbeOutcome::Pending(format!("Waiting for Git condition in {repo}"))
        }
        "process_exit" => {
            let pid = watch.get("pid").and_then(Value::as_u64).unwrap_or(0) as u32;
            if pid > 0 && is_pid_alive(pid) {
                if expires_at > 0 && now >= expires_at {
                    return ProbeOutcome::NeedsConfirmation {
                        status_tag: "unverified_watch_timeout".to_owned(),
                        reason: format!("进程 PID {pid} 等待超时仍在运行，已移至「待确认」"),
                    };
                }
                return ProbeOutcome::Pending(format!("Process PID {pid} is still running"));
            }
            let log_file = watch.get("log_file").and_then(Value::as_str).unwrap_or("");
            let fail_marker = watch.get("fail_marker").and_then(Value::as_str).unwrap_or("");
            let complete_marker = watch.get("complete_marker").and_then(Value::as_str).unwrap_or("");
            let complete_on_exit = watch.get("complete_on_exit").and_then(Value::as_bool).unwrap_or(false);
            if !log_file.is_empty()
                && let Ok(content) = read_file_tail(Path::new(log_file))
            {
                if !fail_marker.is_empty() && content.contains(fail_marker) {
                    return ProbeOutcome::NeedsConfirmation {
                        status_tag: "unverified_watch_failed".to_owned(),
                        reason: format!("进程 PID {pid} 已退出且日志出现 `{fail_marker}`，请核对失败原因"),
                    };
                }
                if !complete_marker.is_empty() && content.contains(complete_marker) {
                    return ProbeOutcome::Completed {
                        summary: format!("Process PID {pid} exited and matched '{complete_marker}'"),
                        validation: if presigned_val.is_empty() {
                            format!("Process {pid} exited with '{complete_marker}'")
                        } else {
                            presigned_val
                        },
                        primary_override: presigned_primary,
                    };
                }
            }
            if complete_marker.is_empty() && complete_on_exit {
                return ProbeOutcome::Completed {
                    summary: format!("Process PID {pid} exited (complete_on_exit=true)"),
                    validation: if presigned_val.is_empty() {
                        format!("Process {pid} exited cleanly")
                    } else {
                        presigned_val
                    },
                    primary_override: presigned_primary,
                };
            }
            ProbeOutcome::NeedsConfirmation {
                status_tag: "unverified_process_exited".to_owned(),
                reason: format!("进程 PID {pid} 已退出但未匹配明确完成标记，已移至「待确认」"),
            }
        }
        "deadline_checkin" => {
            if now < expires_at {
                let rem = (expires_at - now) / 1000;
                return ProbeOutcome::Pending(format!("Countdown active: ~{rem}s remaining"));
            }
            let on_timeout = watch
                .get("on_timeout")
                .and_then(Value::as_str)
                .unwrap_or("mark_needs_confirmation");
            let all_steps_done = task.get("steps").and_then(Value::as_array).is_some_and(|arr| {
                !arr.is_empty()
                    && arr
                        .iter()
                        .all(|s| s.get("status").and_then(Value::as_str) == Some("done"))
            });
            let has_presigned_primary = presigned_primary
                .as_ref()
                .and_then(|p| p.get("title").and_then(Value::as_str))
                .is_some_and(|s| !s.trim().is_empty());
            if on_timeout == "finish_if_ready"
                && all_steps_done
                && has_presigned_primary
                && !presigned_val.is_empty()
            {
                return ProbeOutcome::Completed {
                    summary: "deadline_checkin expired with all steps done & pre-signed validation receipt".to_owned(),
                    validation: presigned_val,
                    primary_override: presigned_primary,
                };
            }
            ProbeOutcome::NeedsConfirmation {
                status_tag: "unverified_watch_timeout".to_owned(),
                reason: "AI 预设的定时巡检已到期（存在未完成步骤或未预签校验回执），已自动移至「待确认」等待核对（未标记为已完成）".to_owned(),
            }
        }
        _ => ProbeOutcome::NeedsConfirmation {
            status_tag: "unverified_watch_invalid".to_owned(),
            reason: "未知的后台巡检类型，已移至「待确认」".to_owned(),
        },
    }
}

pub fn count_active_watchers(vault: &SharedVault, account_id: &str) -> usize {
    list_local_tasks(vault, account_id)
        .unwrap_or_default()
        .into_iter()
        .filter(|t| {
            matches!(t.get("state").and_then(Value::as_str), Some("pending" | "verified_pending"))
                && t.get("watch")
                    .and_then(|w| w.get("active"))
                    .and_then(Value::as_bool)
                    == Some(true)
        })
        .count()
}

pub fn complete_task_from_watcher(
    vault: &SharedVault,
    account_id: &str,
    mut task: Value,
    kind: &str,
    summary: &str,
    validation: &str,
    primary_override: Option<Value>,
    now: i64,
) -> Result<Value, EngineError> {
    let tid = task
        .get("task_id")
        .or_else(|| task.get("id"))
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
        .ok_or_else(|| EngineError::new("INVALID_INPUT", "task_id is required"))?;
    let mut steps = task
        .get("steps")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for s in &mut steps {
        s["status"] = json!("done");
    }
    let title = task
        .get("title")
        .or_else(|| task.get("goal"))
        .and_then(Value::as_str)
        .unwrap_or("Untitled Task")
        .to_owned();
    let details = task.get("details").and_then(Value::as_str).unwrap_or("").to_owned();
    if let Some(w) = task.get_mut("watch").and_then(Value::as_object_mut) {
        w.insert("active".to_owned(), json!(false));
        w.insert("last_checked_at".to_owned(), json!(now));
        w.insert("last_summary".to_owned(), json!(summary));
        w.insert("completed_at".to_owned(), json!(now));
    }
    let primary = primary_override.unwrap_or_else(|| {
        json!({
            "id": tid,
            "kind": format!("watcher_{kind}"),
            "title": title,
            "summary": summary,
        })
    });
    let finish_entry = json!({
        "kind": "finish",
        "stage": "local_verified",
        "result": "passed",
        "current_step": "Completed",
        "progress_percent": 100,
        "summary": summary,
        "validation_summary": validation,
        "verified_by": format!("watcher:{kind}"),
        "timestamp": now,
    });
    if !task.get("records").is_some_and(Value::is_array) {
        task["records"] = json!([]);
    }
    if let Some(arr) = task.get_mut("records").and_then(Value::as_array_mut) {
        arr.push(finish_entry.clone());
    }
    if !task.get("detail").is_some_and(Value::is_object) {
        task["detail"] = json!({});
    }
    if !task["detail"].get("progress_logs").is_some_and(Value::is_array) {
        task["detail"]["progress_logs"] = json!([]);
    }
    if let Some(logs) = task["detail"].get_mut("progress_logs").and_then(Value::as_array_mut) {
        logs.push(finish_entry);
    }
    task["steps"] = json!(steps);
    task["current_step"] = json!("Completed");
    task["progress_percent"] = json!(100);
    task["detail"]["steps"] = task["steps"].clone();
    task["detail"]["current_step"] = json!("Completed");
    task["detail"]["progress_percent"] = json!(100);
    let receipt = json!({
        "task_id": tid,
        "title": title,
        "details": details,
        "steps": task["steps"].clone(),
        "progress_percent": 100,
        "result": "passed",
        "state": "sedimented",
        "stage": "local_verified",
        "validation_summary": validation,
        "verified_by": format!("watcher:{kind}"),
        "primary": primary,
        "finished_at": now,
        "storage": "local",
    });
    task["state"] = json!("sedimented");
    task["status"] = json!("completed");
    task["stage"] = json!("local_verified");
    task["auto_paused"] = json!(false);
    task["completion_verified"] = json!(true);
    task["unfinished_needs_review"] = json!(false);
    task["verified_by"] = json!(format!("watcher:{kind}"));
    task["blocked_reason"] = Value::Null;
    task["result"] = json!("passed");
    task["receipt"] = receipt;
    task["finished_at"] = json!(now);
    task["updated_at"] = json!(now);
    save_local_task(vault, account_id, &tid, &task)?;
    Ok(task)
}

pub fn tick_task_watchers(
    vault: &SharedVault,
    account_id: &str,
    now: i64,
    desktop_hub: Option<&DesktopHub>,
    force_task_id: Option<&str>,
) -> Result<usize, EngineError> {
    let mut updated_count = 0usize;
    if force_task_id.is_none()
        && let Ok(paused) = super::local_mcp::reconcile_stale_open_tasks(vault, account_id, now)
        && paused > 0
    {
        updated_count += paused;
        if let Some(hub) = desktop_hub {
            let _ = hub.send_event(&json!({
                "event": "local.mcp.mutated",
                "tool": "task.pause",
                "agent": "daemon",
                "taskId": "",
            }));
        }
    }

    let tasks = list_local_tasks(vault, account_id)?;
    for mut t in tasks {
        let state = t.get("state").and_then(Value::as_str).unwrap_or("pending");
        if !matches!(state, "pending" | "verified_pending") {
            continue;
        }
        let Some(tid) = t.get("task_id").or_else(|| t.get("id")).and_then(Value::as_str).map(ToOwned::to_owned) else {
            continue;
        };
        if let Some(target_tid) = force_task_id
            && tid != target_tid
        {
            continue;
        }
        let Some(watch) = t.get("watch").cloned().filter(|w| w.get("active").and_then(Value::as_bool) == Some(true)) else {
            continue;
        };
        let next_check_at = watch.get("next_check_at").and_then(Value::as_i64).unwrap_or(0);
        if force_task_id.is_none() && now < next_check_at {
            continue;
        }
        let kind = watch.get("kind").and_then(Value::as_str).unwrap_or("").to_owned();
        let owner = t.get("source_agent").and_then(Value::as_str).unwrap_or("").to_owned();
        match evaluate_probe_for_task(&watch, &t, now) {
            ProbeOutcome::Completed {
                summary,
                validation,
                primary_override,
            } => {
                let _ = complete_task_from_watcher(
                    vault,
                    account_id,
                    t,
                    &kind,
                    &summary,
                    &validation,
                    primary_override,
                    now,
                )?;
                updated_count += 1;
                if let Some(hub) = desktop_hub {
                    let _ = hub.send_event(&json!({
                        "event": "local.mcp.mutated",
                        "tool": "task.finish",
                        "agent": owner,
                        "taskId": tid,
                    }));
                }
            }
            ProbeOutcome::NeedsConfirmation { status_tag, reason } => {
                if let Some(w) = t.get_mut("watch").and_then(Value::as_object_mut) {
                    w.insert("active".to_owned(), json!(false));
                    w.insert("last_checked_at".to_owned(), json!(now));
                    w.insert("last_summary".to_owned(), json!(reason.clone()));
                }
                let _ = auto_pause_unverified_task(vault, account_id, t, &status_tag, &reason, now)?;
                updated_count += 1;
                if let Some(hub) = desktop_hub {
                    let _ = hub.send_event(&json!({
                        "event": "local.mcp.mutated",
                        "tool": "task.pause",
                        "agent": owner,
                        "taskId": tid,
                    }));
                }
            }
            ProbeOutcome::Pending(summary) => {
                let interval_secs = watch
                    .get("interval_secs")
                    .and_then(Value::as_i64)
                    .unwrap_or(DEFAULT_INTERVAL_SECS)
                    .clamp(MIN_INTERVAL_SECS, MAX_INTERVAL_SECS);
                let prev_count = watch.get("check_count").and_then(Value::as_i64).unwrap_or(0);
                if let Some(w) = t.get_mut("watch").and_then(Value::as_object_mut) {
                    w.insert("last_checked_at".to_owned(), json!(now));
                    w.insert("next_check_at".to_owned(), json!(now + interval_secs * 1000));
                    w.insert("check_count".to_owned(), json!(prev_count + 1));
                    w.insert("last_summary".to_owned(), json!(summary));
                }
                t["updated_at"] = json!(now);
                save_local_task(vault, account_id, &tid, &t)?;
                if force_task_id.is_some() {
                    updated_count += 1;
                }
            }
        }
    }
    Ok(updated_count)
}

pub fn check_single_task_watcher_now(
    vault: &SharedVault,
    account_id: &str,
    task_id: &str,
    now: i64,
    desktop_hub: Option<&DesktopHub>,
) -> Result<Value, EngineError> {
    let Some(task) = load_local_task(vault, account_id, task_id)? else {
        return Err(EngineError::new("NOT_FOUND", "Task not found"));
    };
    if task.get("watch").and_then(|w| w.get("active")).and_then(Value::as_bool) != Some(true) {
        return Err(EngineError::new("NO_ACTIVE_WATCHER", "Task has no active background watcher"));
    }
    let _ = tick_task_watchers(vault, account_id, now, desktop_hub, Some(task_id))?;
    load_local_task(vault, account_id, task_id)?
        .ok_or_else(|| EngineError::new("NOT_FOUND", "Task not found after watch check"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;
    use std::sync::Arc;
    use tempfile::tempdir;

    #[test]
    fn http_json_watch_verifies_completion_failure_and_blocks_ssrf() {
        assert!(validate_http_watch_url("http://169.254.169.254/latest/meta-data").is_err());
        assert!(validate_http_watch_url("http://metadata.google.internal/").is_err());

        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for (idx, stream) in listener.incoming().take(2).enumerate() {
                if let Ok(mut s) = stream {
                    let mut buf = [0u8; 512];
                    let _ = s.read(&mut buf);
                    let body = if idx == 0 {
                        r#"{"activeRun":null,"lastReleasedVersion":"4.3.1"}"#
                    } else {
                        r#"{"status":"failed","error":"build broken"}"#
                    };
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = s.write_all(resp.as_bytes());
                }
            }
        });

        let dir = tempdir().unwrap();
        let vault = Arc::new(crate::vault::Vault::new(
            dir.path().join("vault.db"),
            crate::vault::keys::KeySource::Ephemeral {
                key: crate::vault::crypto::SymmetricKey::from_bytes([33u8; 32]),
            },
        ));
        vault.unlock().unwrap();

        let now = 1_790_000_000_000i64;
        let t1 = json!({
            "id": "watch-http-1",
            "task_id": "watch-http-1",
            "project": "Demo Workspace",
            "title": "Release 4.3.1",
            "state": "pending",
            "status": "active",
            "source_agent": "codex",
            "steps": [{"index": 1, "title": "Build", "status": "in_progress"}],
            "watch": {
                "active": true,
                "kind": "http_json",
                "interval_secs": 15,
                "url": format!("http://127.0.0.1:{port}/healthz"),
                "complete_when": [
                    {"path": "activeRun", "eq": null},
                    {"path": "lastReleasedVersion", "eq": "4.3.1"}
                ],
                "next_check_at": now - 1000,
                "expires_at": now + 60_000
            },
            "created_at": now - 5000,
            "updated_at": now - 5000
        });
        save_local_task(&vault, "local", "watch-http-1", &t1).unwrap();

        let ticked = tick_task_watchers(&vault, "local", now, None, Some("watch-http-1")).unwrap();
        assert_eq!(ticked, 1);
        let done = load_local_task(&vault, "local", "watch-http-1").unwrap().unwrap();
        assert_eq!(done["state"], "sedimented");
        assert_eq!(done["completion_verified"], true);
        assert_eq!(done["watch"]["active"], false);

        // Second request hits fail_when -> moves to blocked ("待确认")
        let t2 = json!({
            "id": "watch-http-2",
            "task_id": "watch-http-2",
            "project": "Demo Workspace",
            "title": "Failed build",
            "state": "pending",
            "status": "active",
            "source_agent": "codex",
            "steps": [{"index": 1, "title": "Build", "status": "in_progress"}],
            "watch": {
                "active": true,
                "kind": "http_json",
                "interval_secs": 15,
                "url": format!("http://127.0.0.1:{port}/status"),
                "complete_when": {"path": "status", "eq": "ok"},
                "fail_when": {"path": "status", "eq": "failed"},
                "next_check_at": now - 1000,
                "expires_at": now + 60_000
            },
            "created_at": now - 5000,
            "updated_at": now - 5000
        });
        save_local_task(&vault, "local", "watch-http-2", &t2).unwrap();
        let _ = tick_task_watchers(&vault, "local", now, None, Some("watch-http-2")).unwrap();
        let paused = load_local_task(&vault, "local", "watch-http-2").unwrap().unwrap();
        assert_eq!(paused["state"], "blocked");
        assert_eq!(paused["auto_paused"], true);
        assert_eq!(paused["unfinished_needs_review"], true);
    }

    #[test]
    fn file_condition_and_deadline_checkin_enforce_safety_gates() {
        let dir = tempdir().unwrap();
        let log_path = dir.path().join("build.log");
        std::fs::write(&log_path, "step 1 ok\nALL_TESTS_PASSED\n").unwrap();

        let now = 1_790_000_000_000i64;
        let w_file = validate_and_build_watch(
            &json!({
                "kind": "file_condition",
                "path": log_path.to_string_lossy(),
                "complete_marker": "ALL_TESTS_PASSED",
                "fail_marker": "FATAL"
            }),
            &json!({}),
            now,
        )
        .unwrap();
        assert!(matches!(
            evaluate_probe_for_task(&w_file, &json!({}), now + 100),
            ProbeOutcome::Completed { .. }
        ));

        // deadline_checkin without all steps done MUST NOT auto-complete even if on_timeout="finish_if_ready"
        let incomplete_task = json!({
            "steps": [{"index": 1, "title": "Work", "status": "in_progress"}]
        });
        let w_deadline = validate_and_build_watch(
            &json!({
                "kind": "deadline_checkin",
                "after_seconds": 60,
                "on_timeout": "finish_if_ready",
                "validation_summary": "Pre-signed tests",
                "primary": {"title": "Ready"}
            }),
            &incomplete_task,
            now,
        )
        .unwrap();
        assert!(matches!(
            evaluate_probe_for_task(&w_deadline, &incomplete_task, now + 61_000),
            ProbeOutcome::NeedsConfirmation { .. }
        ));

        // deadline_checkin WITH all steps done AND pre-signed receipt DOES complete
        let ready_task = json!({
            "steps": [{"index": 1, "title": "Work", "status": "done"}]
        });
        assert!(matches!(
            evaluate_probe_for_task(&w_deadline, &ready_task, now + 61_000),
            ProbeOutcome::Completed { .. }
        ));
    }
}
