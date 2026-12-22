//! Native AI lifecycle hook evaluator (`UserPromptSubmit`, `PreToolUse`, `Stop`)
//! & MIPO disconnect interactive Yes/No bypass manager.
//!
//! Invoked either:
//! - In-process via `POST /internal/hook-eval` inside `local_mcp_server`, OR
//! - As an ultra-fast CLI subprocess (`mipo-ai-host --hook <event> --agent <id>`).
//!
//! When MIPO is connected, enforces the configured `anti_skip_mode` (`smart`, `strict`,
//! or `remind_only`) and gives a single-shot end-of-turn nudge (`Stop`) so AI agents
//! finish or attach a `task_watch` before exiting.
//! When MIPO is disconnected/unreachable, instead of silently bypassing, pauses mutating
//! actions, surfaces clear troubleshooting steps (restart MIPO client, restart AI tool,
//! or re-sync MCP config), and asks the user "是否继续？" (Yes/Continue -> temporary
//! session bypass; No/Wait -> keep paused awaiting MIPO reconnect).

use crate::activity;
use crate::local_mcp_server;
use crate::store;
use crate::sync::local_mcp::{
    canonical_agent_key, find_active_open_task_for_agent, is_direct_task_mode, list_local_tasks,
};
use crate::vault::SharedVault;
use crate::vault::store::now_ms;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

const BYPASS_TTL_MS: i64 = 4 * 3600 * 1000;
const STOP_NUDGE_COOLDOWN_MS: i64 = 30 * 60 * 1000;
const HOOK_EVAL_TIMEOUT_MS: u64 = 800;

static STOP_NUDGE_HISTORY: OnceLock<Mutex<HashMap<String, i64>>> = OnceLock::new();
static CONSULTATION_TRACKER: OnceLock<Mutex<MipoConsultationTracker>> = OnceLock::new();

const CONSULTATION_FRESH_MS: i64 = 30 * 60 * 1000;
const SESSION_GRACE_MS: i64 = 5_000;

#[derive(Default)]
struct MipoConsultationTracker {
    last_read_ms: HashMap<String, i64>,
    last_finish_ms: HashMap<String, i64>,
    session_first_seen_ms: HashMap<String, i64>,
}

fn consultation_slot() -> &'static Mutex<MipoConsultationTracker> {
    CONSULTATION_TRACKER.get_or_init(|| Mutex::new(MipoConsultationTracker::default()))
}

pub fn record_mipo_consultation(agent: &str, tool: &str) {
    let norm = canonical_agent_key(if agent.trim().is_empty() { "unknown" } else { agent });
    let low = tool.trim().to_ascii_lowercase();
    let is_read_or_begin = matches!(
        low.as_str(),
        "task.begin"
            | "task_begin"
            | "memory.recall"
            | "memory_recall"
            | "memory.search"
            | "memory_search"
            | "memory.list"
            | "memory_list"
            | "memory.get"
            | "memory_get"
            | "skill.search"
            | "skill_search"
            | "skill.get"
            | "skill_get"
            | "task.list"
            | "task_list"
            | "task.status"
            | "task_status"
    );
    if !is_read_or_begin {
        return;
    }
    if let Ok(mut guard) = consultation_slot().lock() {
        guard.last_read_ms.insert(norm, now_ms());
    }
}

pub fn record_mipo_task_finished(agent: &str) {
    let norm = canonical_agent_key(if agent.trim().is_empty() { "unknown" } else { agent });
    if let Ok(mut guard) = consultation_slot().lock() {
        guard.last_finish_ms.insert(norm, now_ms());
    }
}

#[cfg(test)]
pub fn reset_consultation_tracker_for_tests() {
    if let Ok(mut guard) = consultation_slot().lock() {
        guard.last_read_ms.clear();
        guard.last_finish_ms.clear();
        guard.session_first_seen_ms.clear();
    }
}

fn mark_session_seen(skey: &str, now: i64) -> i64 {
    if let Ok(mut guard) = consultation_slot().lock() {
        if guard.session_first_seen_ms.len() > 256 {
            guard
                .session_first_seen_ms
                .retain(|_, ts| now.saturating_sub(*ts) < 12 * 3600 * 1000);
        }
        return *guard.session_first_seen_ms.entry(skey.to_owned()).or_insert(now);
    }
    now
}

fn has_consulted_mipo(norm_agent: &str, skey: &str, own_active: bool, now: i64) -> bool {
    if own_active {
        return true;
    }
    let Ok(mut guard) = consultation_slot().lock() else {
        return false;
    };
    let since = *guard.session_first_seen_ms.entry(skey.to_owned()).or_insert(now);
    let after_finish = guard.last_finish_ms.get(norm_agent).copied().unwrap_or(0);
    let required_after = since.saturating_sub(SESSION_GRACE_MS).max(after_finish);
    guard.last_read_ms.get(norm_agent).copied().is_some_and(|ts| {
        ts >= required_after && now.saturating_sub(ts) <= CONSULTATION_FRESH_MS
    })
}

fn stop_nudge_slot() -> &'static Mutex<HashMap<String, i64>> {
    STOP_NUDGE_HISTORY.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn bypass_state_path() -> PathBuf {
    store::browser_data_home().join("hook-session-bypass.json")
}

pub fn session_key_from_payload(agent: &str, payload: &Value) -> String {
    let norm_agent = canonical_agent_key(if agent.trim().is_empty() { "unknown" } else { agent });
    let sid = payload
        .get("session_id")
        .or_else(|| payload.get("sessionId"))
        .or_else(|| payload.get("conversationId"))
        .or_else(|| payload.get("conversation_id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if !sid.is_empty() {
        return format!("{norm_agent}:{sid}");
    }
    let cwd = payload
        .get("cwd")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("default");
    format!("{norm_agent}:{cwd}")
}

fn extract_tool_name(payload: &Value) -> String {
    payload
        .get("tool_name")
        .or_else(|| payload.get("toolName"))
        .or_else(|| payload.get("tool"))
        .or_else(|| payload.get("toolCall").and_then(|c| c.get("name")))
        .or_else(|| payload.get("tool_call").and_then(|c| c.get("name")))
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_owned()
}

fn extract_prompt_text(payload: &Value) -> &str {
    payload
        .get("prompt")
        .or_else(|| payload.get("user_prompt"))
        .or_else(|| payload.get("message"))
        .or_else(|| payload.get("lastUserInput"))
        .and_then(Value::as_str)
        .unwrap_or("")
}

fn is_mipo_tool_name(tool_name: &str) -> bool {
    let lower = tool_name.trim().to_ascii_lowercase();
    lower.starts_with("mcp__mipo")
        || lower.starts_with("mipo__")
        || lower.starts_with("mipo.")
        || lower.starts_with("mipo_")
        || lower.starts_with("task.")
        || lower.starts_with("task_")
        || lower.starts_with("memory.")
        || lower.starts_with("memory_")
        || lower.starts_with("skill.")
        || lower.starts_with("skill_")
        || lower.starts_with("tools.")
        || lower.starts_with("tools_")
        || lower.starts_with("apps.")
        || lower.starts_with("apps_")
        || lower.starts_with("browser.")
        || lower.starts_with("browser_")
        || lower.starts_with("plugin.")
        || lower.starts_with("plugin_")
        || lower.starts_with("dev.")
        || lower.starts_with("dev_")
}

fn is_mipo_tool_call(payload: &Value, tool_name: &str) -> bool {
    if is_mipo_tool_name(tool_name) {
        return true;
    }
    let tail = tool_name
        .trim()
        .rsplit("__")
        .next()
        .unwrap_or(tool_name)
        .to_ascii_lowercase();
    let args = payload
        .get("toolCall")
        .and_then(|c| c.get("args"))
        .or_else(|| payload.get("tool_call").and_then(|c| c.get("args")))
        .or_else(|| payload.get("tool_input"))
        .or_else(|| payload.get("arguments"));

    // Antigravity invokes lazy MCP tools via call_mcp_tool(ServerName="mipo", ToolName=...)
    if matches!(
        tail.as_str(),
        "call_mcp_tool" | "list_resources" | "read_resource"
    ) && let Some(srv) = args.and_then(|a| {
        a.get("ServerName")
            .or_else(|| a.get("serverName"))
            .or_else(|| a.get("server_name"))
            .and_then(Value::as_str)
    }) && srv.trim().eq_ignore_ascii_case("mipo")
    {
        return true;
    }
    // Allow reading MIPO's own MCP schema files before invoking call_mcp_tool.
    if matches!(tail.as_str(), "read_file" | "read" | "view_file")
        && let Some(path) = args.and_then(|a| {
            a.get("Path")
                .or_else(|| a.get("path"))
                .or_else(|| a.get("file_path"))
                .or_else(|| a.get("AbsolutePath"))
                .and_then(Value::as_str)
        })
    {
        let norm_path = path.replace('\\', "/").to_ascii_lowercase();
        if norm_path.contains("/mcp/mipo/") || norm_path.ends_with("/mcp/mipo") {
            return true;
        }
    }
    false
}

fn is_harmless_meta_tool(tool_name: &str) -> bool {
    let raw = tool_name.trim();
    if raw.is_empty() {
        return false;
    }
    let tail = raw.rsplit("__").next().unwrap_or(raw).to_ascii_lowercase();
    matches!(
        tail.as_str(),
        "update_focus"
            | "update_steps"
            | "ask_question"
            | "askuserquestion"
            | "todowrite"
            | "todoread"
            | "send_message"
            | "manage_task"
            | "manage_subagents"
            | "schedule"
            | "enterplanmode"
            | "exitplanmode"
            | "notify_user"
            | "tool_search"
            | "list_mcp_resources"
            | "list_mcp_resource_templates"
            | "read_mcp_resource"
    )
}

pub fn is_write_or_exec_tool(tool_name: &str) -> bool {
    let raw = tool_name.trim();
    if raw.is_empty() || is_mipo_tool_name(raw) {
        return false;
    }
    let tail = raw.rsplit("__").next().unwrap_or(raw).to_ascii_lowercase();
    matches!(
        tail.as_str(),
        "edit"
            | "write"
            | "multiedit"
            | "multi_edit"
            | "notebookedit"
            | "notebook_edit"
            | "bash"
            | "shell"
            | "shell_command"
            | "exec_command"
            | "write_stdin"
            | "execute"
            | "exec"
            | "run_command"
            | "runcommand"
            | "write_file"
            | "write_to_file"
            | "edit_file"
            | "replace_file_content"
            | "multi_replace_file_content"
            | "delete_file"
            | "create_file"
            | "str_replace_editor"
            | "str_replace_based_edit_tool"
            | "apply_patch"
            | "patch"
            | "terminal"
    ) || tail.contains("write_file")
        || tail.contains("edit_file")
        || tail.contains("run_shell")
}

/// Parses an explicit user reply to the MIPO disconnect confirmation prompt.
/// Rejections ("否 / 不继续 / 等待 / no / wait") are checked BEFORE affirmative words
/// so phrases like "不继续" never misclassify as "继续".
pub fn classify_user_disconnect_reply(prompt: &str) -> Option<bool> {
    let trimmed = prompt.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    let negative_exact = [
        "否", "不", "不要", "不继续", "不要继续", "别继续", "等待", "等一下", "先等待",
        "重连", "等待重连", "等待mipo", "等待 mipo", "no", "n", "wait", "stop", "cancel",
    ];
    if negative_exact.iter().any(|k| lower == *k) {
        return Some(false);
    }
    let negative_prefixes = [
        "不继续", "不要继续", "别继续", "否，", "否,", "先等", "等 mip", "等待 mip",
    ];
    if negative_prefixes.iter().any(|p| lower.starts_with(p)) {
        return Some(false);
    }

    let positive_exact = [
        "是", "是的", "好", "好的", "继续", "先继续", "继续执行", "直接继续", "绕过",
        "绕过mipo", "绕过 mipo", "跳过mipo", "跳过 mipo", "不用等", "yes", "y",
        "continue", "bypass", "proceed",
    ];
    if positive_exact.iter().any(|k| lower == *k) {
        return Some(true);
    }
    if lower.starts_with("继续") || lower.starts_with("绕过mipo") || lower.starts_with("绕过 mipo") {
        return Some(true);
    }
    None
}

pub fn build_disconnect_prompt_message(reason: &str) -> String {
    let detail = if reason.trim().is_empty() {
        "无法连接本机 MIPO MCP 服务（127.0.0.1:27645）"
    } else {
        reason.trim()
    };
    format!(
        "[MIPO 已断开连接] {detail}。\n\
         请立即停止执行修改或命令，先告知用户 MIPO 已断开连接，并明确询问：\n\
         「是否继续？（回复「是 / 继续」将本次会话临时绕过 MIPO 限制继续执行；回复「否 / 等待」则暂停并等待 MIPO 重新连接）」\n\
         请同时提供恢复办法：\n\
         1. 启动或重启 MIPO 客户端，等待本机服务就绪；\n\
         2. 若 MIPO 客户端已运行但仍显示断开，请重启当前 AI 工具或刷新 MCP 连接；\n\
         3. 若提示令牌失效，请打开 MIPO「Agent 管理 → MCP 连接」重新一键同步配置。"
    )
}

fn load_bypass_map(path: &Path, now: i64) -> HashMap<String, Value> {
    let Ok(bytes) = fs::read(path) else {
        return HashMap::new();
    };
    let Ok(Value::Object(map)) = serde_json::from_slice::<Value>(&bytes) else {
        return HashMap::new();
    };
    map.into_iter()
        .filter(|(_, v)| {
            v.get("expires_at_ms")
                .and_then(Value::as_i64)
                .is_none_or(|exp| exp > now)
        })
        .collect()
}

fn save_bypass_map(path: &Path, map: &HashMap<String, Value>) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(bytes) = serde_json::to_vec_pretty(&Value::Object(
        map.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
    )) {
        let tmp = path.with_extension("json.tmp");
        if fs::write(&tmp, bytes).is_ok() {
            store::restrict_file_permissions(&tmp);
            #[cfg(windows)]
            if path.exists() {
                let _ = fs::remove_file(path);
            }
            let _ = fs::rename(&tmp, path);
        }
    }
}

pub fn clear_session_bypass_at(state_path: &Path, session_key: &str, now: i64) {
    let mut map = load_bypass_map(state_path, now);
    let had = map.remove(session_key).is_some();
    if had || map.is_empty() && state_path.exists() {
        save_bypass_map(state_path, &map);
    }
}

pub fn clear_session_bypass(state_path: &Path, session_key: &str) {
    clear_session_bypass_at(state_path, session_key, now_ms());
}

pub fn evaluate_disconnected_hook(
    state_path: &Path,
    event: &str,
    agent: &str,
    payload: &Value,
    disconnect_reason: &str,
    now: i64,
) -> Value {
    let skey = session_key_from_payload(agent, payload);
    let mut map = load_bypass_map(state_path, now);
    let cur_state = map
        .get(&skey)
        .and_then(|v| v.get("state"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let anti_skip_mode = activity::current_anti_skip_mode();

    match event {
        "bypass-enable" => {
            map.insert(
                skey,
                json!({
                    "state": "bypassed",
                    "updated_at_ms": now,
                    "expires_at_ms": now + BYPASS_TTL_MS,
                    "reason": disconnect_reason,
                }),
            );
            save_bypass_map(state_path, &map);
            json!({ "ok": true, "state": "bypassed" })
        }
        "bypass-clear" => {
            map.remove(&skey);
            save_bypass_map(state_path, &map);
            json!({ "ok": true, "state": "cleared" })
        }
        "prompt-start" => {
            if payload
                .get("invocationNum")
                .and_then(Value::as_i64)
                .is_some_and(|n| n > 0)
            {
                return json!({});
            }
            let prompt = extract_prompt_text(payload);
            if cur_state == "awaiting_user_decision"
                && let Some(choice) = classify_user_disconnect_reply(prompt)
            {
                if choice {
                    map.insert(
                        skey,
                        json!({
                            "state": "bypassed",
                            "updated_at_ms": now,
                            "expires_at_ms": now + BYPASS_TTL_MS,
                            "reason": disconnect_reason,
                        }),
                    );
                    save_bypass_map(state_path, &map);
                    return json!({
                        "systemMessage": "[MIPO 已临时放行] 用户已确认在 MIPO 断开连接的情况下继续本次会话（将临时绕过 MIPO 限制，直到 MIPO 重新连接后自动恢复）。"
                    });
                }
                return json!({
                    "systemMessage": "[MIPO 等待重连] 用户选择暂停并等待 MIPO 重新连接。请勿执行文件修改或命令操作，提示用户按以下方法恢复：\n1. 启动或重启 MIPO 客户端；\n2. 重启当前 AI 工具或刷新 MCP 连接；\n3. 必要时在 MIPO「Agent 管理 → MCP 连接」重新一键同步配置。"
                });
            }
            if cur_state == "bypassed" {
                return json!({});
            }
            map.insert(
                skey,
                json!({
                    "state": "awaiting_user_decision",
                    "updated_at_ms": now,
                    "expires_at_ms": now + BYPASS_TTL_MS,
                    "reason": disconnect_reason,
                }),
            );
            save_bypass_map(state_path, &map);
            json!({ "systemMessage": build_disconnect_prompt_message(disconnect_reason) })
        }
        "pre-tool" => {
            let tool_name = extract_tool_name(payload);
            if cur_state == "bypassed"
                || anti_skip_mode == "remind_only"
                || is_mipo_tool_call(payload, &tool_name)
                || is_harmless_meta_tool(&tool_name)
            {
                return json!({});
            }
            let msg = build_disconnect_prompt_message(disconnect_reason);
            if anti_skip_mode == "strict" || is_write_or_exec_tool(&tool_name) {
                map.insert(
                    skey,
                    json!({
                        "state": "awaiting_user_decision",
                        "updated_at_ms": now,
                        "expires_at_ms": now + BYPASS_TTL_MS,
                        "reason": disconnect_reason,
                    }),
                );
                save_bypass_map(state_path, &map);
                return json!({
                    "hookSpecificOutput": {
                        "hookEventName": "PreToolUse",
                        "permissionDecision": "deny",
                        "permissionDecisionReason": msg,
                    },
                    "systemMessage": msg,
                });
            }
            json!({ "systemMessage": msg })
        }
        "stop" => json!({}),
        _ => json!({}),
    }
}

pub fn evaluate_hook(
    vault: &SharedVault,
    account_id: &str,
    event: &str,
    agent: &str,
    payload: &Value,
) -> Value {
    let norm_agent = canonical_agent_key(if agent.trim().is_empty() { "unknown" } else { agent });
    let anti_skip_mode = activity::current_anti_skip_mode();
    let direct_mode = is_direct_task_mode();
    let tasks = list_local_tasks(vault, account_id).unwrap_or_default();
    let now = now_ms();

    let own_active_id = find_active_open_task_for_agent(&tasks, &norm_agent, Some(12 * 3600 * 1000), now);
    let any_active_task = tasks.iter().find(|t| {
        let st = t.get("state").and_then(Value::as_str).unwrap_or("pending");
        matches!(st, "pending" | "verified_pending")
    });
    let active_task = own_active_id
        .as_deref()
        .and_then(|tid| tasks.iter().find(|t| t.get("task_id").and_then(Value::as_str) == Some(tid)))
        .or_else(|| if direct_mode { any_active_task } else { None });
    let unverified_paused_count = tasks
        .iter()
        .filter(|t| {
            t.get("state").and_then(Value::as_str) == Some("blocked")
                && t.get("auto_paused").and_then(Value::as_bool) == Some(true)
        })
        .count();

    let skey = session_key_from_payload(&norm_agent, payload);
    let own_active = own_active_id.is_some();
    let agent_consulted = has_consulted_mipo(&norm_agent, &skey, own_active, now);

    match event {
        "prompt-start" => {
            if payload
                .get("invocationNum")
                .and_then(Value::as_i64)
                .is_some_and(|n| n > 0)
            {
                return json!({});
            }
            mark_session_seen(&skey, now);
            if agent_consulted {
                return json!({});
            }
            let paused_hint = if unverified_paused_count > 0 {
                format!(
                    "（注意：当前另有 {unverified_paused_count} 条「待确认」任务尚未确认完成，请勿误判为已完成）"
                )
            } else {
                String::new()
            };
            json!({
                "systemMessage": format!(
                    "[MIPO 强制规则] 禁止绕过 MIPO：记忆、技能与规则的读取和使用必须全部通过 MIPO（执行任务/改代码前先调用 task_begin，纯只读问答至少先调用 memory_recall / skill_search），严禁跳过读取或使用工具自带本地记忆。MIPO 子应用/浏览器工具仅在用户明确告知使用时才通过 tools_use 调用。{paused_hint}"
                )
            })
        }
        "pre-tool" => {
            if anti_skip_mode == "remind_only" {
                return json!({});
            }
            let tool_name = extract_tool_name(payload);
            if is_mipo_tool_call(payload, &tool_name) || is_harmless_meta_tool(&tool_name) {
                return json!({});
            }
            if anti_skip_mode == "strict" {
                if !own_active && active_task.is_none() || !agent_consulted {
                    let msg = "[MIPO 严格防绕过守卫] 禁止绕过 MIPO！在读取项目文件、检索代码或执行任何操作前，必须先调用 MIPO 的 task_begin(project, title, details, steps) 读取 MIPO 规则、记忆与技能并建立任务单。";
                    return json!({
                        "hookSpecificOutput": {
                            "hookEventName": "PreToolUse",
                            "permissionDecision": "deny",
                            "permissionDecisionReason": msg,
                        },
                        "systemMessage": msg,
                    });
                }
                return json!({});
            }
            // Smart mode:
            // 1. NEVER allow skipping MIPO on read OR write before this agent reads MIPO in this session.
            if !agent_consulted {
                let msg = "[MIPO 强制读取守卫] 禁止绕过 MIPO！在读取项目文件、检索代码或执行修改前，必须先通过 MIPO MCP 读取记忆、规则与技能（任务/修改先调用 task_begin，纯只读问答至少先调用 memory_recall 或 skill_search）。MIPO 子应用/浏览器工具仅在用户明确告知使用时才调用。";
                return json!({
                    "hookSpecificOutput": {
                        "hookEventName": "PreToolUse",
                        "permissionDecision": "deny",
                        "permissionDecisionReason": msg,
                    },
                    "systemMessage": msg,
                });
            }
            // 2. Write / shell / mutating tools still require an active MIPO task.
            if active_task.is_none() && is_write_or_exec_tool(&tool_name) {
                let msg = "[MIPO 防跳过守卫] 你尚未在 MIPO 建立当前任务的记录单。请先调用 mipo 的 task_begin(project, title, details, steps) 创建任务单，再执行文件修改或命令操作。";
                return json!({
                    "hookSpecificOutput": {
                        "hookEventName": "PreToolUse",
                        "permissionDecision": "deny",
                        "permissionDecisionReason": msg,
                    },
                    "systemMessage": msg,
                });
            }
            json!({})
        }
        "stop" => {
            if payload
                .get("continuationActive")
                .and_then(Value::as_bool)
                == Some(true)
            {
                return json!({});
            }
            let Some(task) = active_task else {
                return json!({});
            };
            if task.get("state").and_then(Value::as_str) != Some("pending") {
                return json!({});
            }
            if task
                .get("watch")
                .and_then(|w| w.get("active"))
                .and_then(Value::as_bool)
                == Some(true)
            {
                return json!({});
            }
            let tid = task.get("task_id").and_then(Value::as_str).unwrap_or("");
            if tid.is_empty() {
                return json!({});
            }
            let skey = session_key_from_payload(&norm_agent, payload);
            let nudge_key = format!("{skey}:{tid}");
            if let Ok(mut guard) = stop_nudge_slot().lock() {
                guard.retain(|_, ts| now.saturating_sub(*ts) < STOP_NUDGE_COOLDOWN_MS);
                if guard.contains_key(&nudge_key) {
                    return json!({});
                }
                guard.insert(nudge_key, now);
            }
            let title = task.get("title").and_then(Value::as_str).unwrap_or(tid);
            let pct = task.get("progress_percent").and_then(Value::as_i64).unwrap_or(0);
            let msg = format!(
                "[MIPO 任务收口提醒] 进行中任务「{title}」（当前进度 {pct}%）尚未闭环。请根据实际情况选择：\n\
                 1) 已完成并验证 -> 调用 task_finish；\n\
                 2) 需等待后台构建/测试/倒计时 -> 调用 task_watch；\n\
                 3) 需等用户确认 -> 调用 task_record(result='blocked', blocked_reason=...)。"
            );
            json!({
                "decision": "block",
                "reason": msg,
                "systemMessage": msg,
            })
        }
        _ => json!({}),
    }
}

/// Adapts canonical hook output to the requested generic hook protocol dialect
/// (`standard` | `named` | `cursor`) — zero agent-name hardcoding.
pub fn format_hook_output(format: &str, event: &str, canonical: &Value) -> Value {
    let fmt = format.trim().to_ascii_lowercase();
    let msg = canonical
        .get("systemMessage")
        .or_else(|| canonical.get("reason"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let is_deny = canonical
        .get("hookSpecificOutput")
        .and_then(|h| h.get("permissionDecision"))
        .and_then(Value::as_str)
        == Some("deny");
    let is_stop_block = canonical.get("decision").and_then(Value::as_str) == Some("block");

    match fmt.as_str() {
        "named" => match event {
            "pre-tool" => {
                if is_deny {
                    json!({ "decision": "deny", "reason": msg })
                } else {
                    json!({})
                }
            }
            "prompt-start" => {
                if msg.is_empty() {
                    json!({})
                } else {
                    json!({
                        "injectSteps": [{
                            "systemMessage": { "systemMessage": msg }
                        }]
                    })
                }
            }
            "stop" => {
                if is_stop_block {
                    json!({ "decision": "continue", "reason": msg })
                } else {
                    json!({})
                }
            }
            _ => json!({}),
        },
        "cursor" => match event {
            "pre-tool" => {
                if is_deny {
                    json!({
                        "permission": "deny",
                        "user_message": msg,
                        "agent_message": msg,
                    })
                } else {
                    json!({ "permission": "allow" })
                }
            }
            _ => json!({}),
        },
        _ => canonical.clone(),
    }
}

pub fn run_hook_cli(args: &[String]) -> i32 {
    let mut event = "pre-tool".to_owned();
    let mut agent = "unknown".to_owned();
    let mut format = "standard".to_owned();
    let mut session_override = String::new();
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--hook" if i + 1 < args.len() => {
                event = args[i + 1].trim().to_owned();
                i += 2;
            }
            "--agent" if i + 1 < args.len() => {
                agent = args[i + 1].trim().to_owned();
                i += 2;
            }
            "--format" if i + 1 < args.len() => {
                format = args[i + 1].trim().to_owned();
                i += 2;
            }
            "--session" if i + 1 < args.len() => {
                session_override = args[i + 1].trim().to_owned();
                i += 2;
            }
            _ => i += 1,
        }
    }

    let mut stdin_buf = String::new();
    let _ = std::io::stdin().read_to_string(&mut stdin_buf);
    let mut payload: Value = if stdin_buf.trim().is_empty() {
        json!({})
    } else {
        serde_json::from_str(&stdin_buf).unwrap_or_else(|_| json!({}))
    };
    if !session_override.is_empty() && payload.is_object() {
        payload["session_id"] = json!(session_override);
    }

    let emit = |canonical: &Value| {
        let formatted = format_hook_output(&format, &event, canonical);
        println!("{}", serde_json::to_string(&formatted).unwrap_or_else(|_| "{}".to_owned()));
    };

    let state_path = bypass_state_path();
    let now = now_ms();
    if matches!(event.as_str(), "bypass-enable" | "bypass-clear") {
        let out = evaluate_disconnected_hook(&state_path, &event, &agent, &payload, "manual", now);
        println!("{}", serde_json::to_string(&out).unwrap_or_else(|_| "{}".to_owned()));
        return 0;
    }

    let Some(token) = local_mcp_server::read_persisted_local_mcp_token() else {
        let out = evaluate_disconnected_hook(
            &state_path,
            &event,
            &agent,
            &payload,
            "未检测到本机 MIPO MCP 访问令牌（服务可能尚未启动）",
            now,
        );
        emit(&out);
        return 0;
    };

    let url = format!("{}/internal/hook-eval", local_mcp_server::FIXED_BASE_URL);
    let client = reqwest::blocking::Client::builder()
        .no_proxy()
        .timeout(Duration::from_millis(HOOK_EVAL_TIMEOUT_MS))
        .build();
    let res = client.ok().and_then(|c| {
        c.post(&url)
            .bearer_auth(&token)
            .json(&json!({
                "event": event,
                "agent": agent,
                "payload": payload,
            }))
            .send()
            .ok()
    });

    match res {
        Some(r) if r.status().is_success() => {
            if let Ok(val) = r.json::<Value>() {
                clear_session_bypass(&state_path, &session_key_from_payload(&agent, &payload));
                emit(&val);
                return 0;
            }
            let out = evaluate_disconnected_hook(
                &state_path,
                &event,
                &agent,
                &payload,
                "本机 MIPO Hook 接口返回了无效响应",
                now,
            );
            emit(&out);
        }
        Some(r) => {
            let status = r.status().as_u16();
            let reason = if status == 401 {
                "本机 MIPO MCP 鉴权已失效（HTTP 401）"
            } else {
                "本机 MIPO MCP 服务返回异常状态"
            };
            let out = evaluate_disconnected_hook(&state_path, &event, &agent, &payload, reason, now);
            emit(&out);
        }
        None => {
            let out = evaluate_disconnected_hook(
                &state_path,
                &event,
                &agent,
                &payload,
                "无法连接 MIPO 本机服务（127.0.0.1:27645），MIPO 客户端可能已关闭或断开",
                now,
            );
            emit(&out);
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::local_mcp::execute_local_memory_tool;
    use std::sync::Arc;
    use tempfile::tempdir;

    #[test]
    fn disconnect_requires_user_yes_no_decision_and_recovers_troubleshoot_steps() {
        let dir = tempdir().unwrap();
        let state_path = dir.path().join("hook-session-bypass.json");
        let now = 1_790_000_000_000i64;
        let base_payload = json!({
            "session_id": "wb-sess-1",
            "tool_name": "Edit"
        });

        // 1. MIPO disconnected -> PreToolUse Edit is DENIED with disconnect prompt, Yes/No question, and recovery instructions
        let r1 = evaluate_disconnected_hook(
            &state_path,
            "pre-tool",
            "workbuddy",
            &base_payload,
            "连接超时",
            now,
        );
        assert_eq!(r1["hookSpecificOutput"]["permissionDecision"], "deny");
        let msg = r1["systemMessage"].as_str().unwrap();
        assert!(msg.contains("是否继续"));
        assert!(msg.contains("重启 MIPO 客户端"));
        assert!(msg.contains("重启当前 AI 工具"));

        // 2. User replies "否 / 等待" -> stays awaiting decision, PreToolUse Edit STILL denied
        let r_wait = evaluate_disconnected_hook(
            &state_path,
            "prompt-start",
            "workbuddy",
            &json!({"session_id": "wb-sess-1", "prompt": "否，我先等待连接"}),
            "连接超时",
            now + 1000,
        );
        assert!(r_wait["systemMessage"].as_str().unwrap().contains("等待 MIPO 重新连接"));
        let r_still_denied = evaluate_disconnected_hook(
            &state_path,
            "pre-tool",
            "workbuddy",
            &base_payload,
            "连接超时",
            now + 2000,
        );
        assert_eq!(r_still_denied["hookSpecificOutput"]["permissionDecision"], "deny");

        // 3. User replies "是" -> temporary session bypass granted; PreToolUse Edit now allowed ({})
        let r_yes = evaluate_disconnected_hook(
            &state_path,
            "prompt-start",
            "workbuddy",
            &json!({"session_id": "wb-sess-1", "prompt": "是"}),
            "连接超时",
            now + 3000,
        );
        assert!(r_yes["systemMessage"].as_str().unwrap().contains("临时绕过"));
        let r_allowed = evaluate_disconnected_hook(
            &state_path,
            "pre-tool",
            "workbuddy",
            &base_payload,
            "连接超时",
            now + 4000,
        );
        assert!(r_allowed.get("hookSpecificOutput").is_none());

        // 4. Ambiguous negative phrase "不继续" must NEVER bypass
        assert_eq!(classify_user_disconnect_reply("不继续"), Some(false));
        assert_eq!(classify_user_disconnect_reply("继续"), Some(true));

        // 5. Reconnecting MIPO clears session bypass so protection resumes
        clear_session_bypass_at(&state_path, &session_key_from_payload("workbuddy", &base_payload), now + 4500);
        let r_reblocked = evaluate_disconnected_hook(
            &state_path,
            "pre-tool",
            "workbuddy",
            &base_payload,
            "再次断开",
            now + 5000,
        );
        assert_eq!(r_reblocked["hookSpecificOutput"]["permissionDecision"], "deny");
    }

    #[test]
    fn connected_pre_tool_blocks_bypass_read_and_write_then_allows_after_mipo_read_and_task() {
        activity::set_test_anti_skip_mode("smart");
        activity::set_test_task_mode("isolated");
        reset_consultation_tracker_for_tests();
        let dir = tempdir().unwrap();
        let vault = Arc::new(crate::vault::Vault::new(
            dir.path().join("vault.db"),
            crate::vault::keys::KeySource::Ephemeral {
                key: crate::vault::crypto::SymmetricKey::from_bytes([44u8; 32]),
            },
        ));
        vault.unlock().unwrap();

        let sess = "wb-guard-1";
        // 1. Fresh session: even Read is DENIED until agent reads MIPO!
        let r_read_before = evaluate_hook(
            &vault,
            "local",
            "pre-tool",
            "workbuddy",
            &json!({"session_id": sess, "tool_name": "Read"}),
        );
        assert_eq!(r_read_before["hookSpecificOutput"]["permissionDecision"], "deny");

        // MIPO tools & Antigravity call_mcp_tool(ServerName="mipo") & schema reads are ALWAYS allowed.
        let r_mipo = evaluate_hook(
            &vault,
            "local",
            "pre-tool",
            "workbuddy",
            &json!({"session_id": sess, "tool_name": "mcp__mipo__memory_recall"}),
        );
        assert!(r_mipo.get("hookSpecificOutput").is_none());
        let r_ag_mcp = evaluate_hook(
            &vault,
            "local",
            "pre-tool",
            "antigravity",
            &json!({"conversationId": "ag-1", "toolCall": {"name": "call_mcp_tool", "args": {"ServerName": "mipo", "ToolName": "task_begin"}}}),
        );
        assert!(r_ag_mcp.get("hookSpecificOutput").is_none());
        let r_ag_schema = evaluate_hook(
            &vault,
            "local",
            "pre-tool",
            "antigravity",
            &json!({"conversationId": "ag-1", "toolCall": {"name": "read_file", "args": {"Path": "/Users/u/.gemini/antigravity/mcp/mipo/task_begin.json"}}}),
        );
        assert!(r_ag_schema.get("hookSpecificOutput").is_none());

        // 2. After consulting MIPO (memory.recall), Read is ALLOWED, while Edit/Bash STILL requires task.begin!
        record_mipo_consultation("workbuddy", "memory.recall");
        let r_read_after = evaluate_hook(
            &vault,
            "local",
            "pre-tool",
            "workbuddy",
            &json!({"session_id": sess, "tool_name": "Read"}),
        );
        assert!(r_read_after.get("hookSpecificOutput").is_none());

        let r_edit = evaluate_hook(
            &vault,
            "local",
            "pre-tool",
            "workbuddy",
            &json!({"session_id": sess, "tool_name": "Edit"}),
        );
        assert_eq!(r_edit["hookSpecificOutput"]["permissionDecision"], "deny");

        // 3. Create WorkBuddy task -> Edit is now allowed!
        let begun = execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "workbuddy",
            "task.begin",
            &json!({
                "project": "Demo Workspace",
                "title": "Fix bug",
                "details": "Fix test bug safely.",
                "steps": ["Edit file", "Verify"]
            }),
            true,
        )
        .unwrap()
        .unwrap();
        let tid = begun["task_id"].as_str().unwrap().to_owned();

        let r_edit_ok = evaluate_hook(
            &vault,
            "local",
            "pre-tool",
            "workbuddy",
            &json!({"session_id": sess, "tool_name": "Edit"}),
        );
        assert!(r_edit_ok.get("hookSpecificOutput").is_none());

        // 4. Even in direct task mode, another agent (codex) with NO MIPO read of its own is STILL denied!
        activity::set_test_task_mode("direct");
        let r_codex_bypass = evaluate_hook(
            &vault,
            "local",
            "pre-tool",
            "codex",
            &json!({"session_id": "codex-s1", "tool_name": "exec_command"}),
        );
        assert_eq!(r_codex_bypass["hookSpecificOutput"]["permissionDecision"], "deny");
        activity::set_test_task_mode("isolated");

        // 5. Generic hook dialect formatters (named / cursor / standard) emit exact protocol shapes; PreInvocation > 0 stays silent.
        let ag_deny = format_hook_output("named", "pre-tool", &r_edit);
        assert_eq!(ag_deny["decision"], "deny");
        assert!(ag_deny["reason"].as_str().is_some_and(|s| !s.is_empty()));
        let cursor_deny = format_hook_output("cursor", "pre-tool", &r_edit);
        assert_eq!(cursor_deny["permission"], "deny");
        assert!(cursor_deny["agent_message"].as_str().is_some_and(|s| !s.is_empty()));
        let ag_followup = evaluate_hook(
            &vault,
            "local",
            "prompt-start",
            "antigravity",
            &json!({"conversationId": "ag-2", "invocationNum": 1}),
        );
        assert_eq!(ag_followup, json!({}));

        // 6. Stop nudges ONCE for pending task without active watcher, second Stop passes cleanly
        let stop_1 = evaluate_hook(
            &vault,
            "local",
            "stop",
            "workbuddy",
            &json!({"session_id": "s-stop-1"}),
        );
        assert_eq!(stop_1["decision"], "block");
        let ag_stop = format_hook_output("named", "stop", &stop_1);
        assert_eq!(ag_stop["decision"], "continue");
        let stop_2 = evaluate_hook(
            &vault,
            "local",
            "stop",
            "workbuddy",
            &json!({"session_id": "s-stop-1"}),
        );
        assert!(stop_2.get("decision").is_none());

        // Task with active watcher is never blocked by Stop
        execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "workbuddy",
            "task.watch",
            &json!({"task_id": tid, "kind": "deadline_checkin", "after_seconds": 120}),
            true,
        )
        .unwrap();
        let stop_with_watch = evaluate_hook(
            &vault,
            "local",
            "stop",
            "workbuddy",
            &json!({"session_id": "s-stop-2"}),
        );
        assert!(stop_with_watch.get("decision").is_none());
    }
}
