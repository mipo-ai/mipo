//! Local-First Memory execution with automatic Cloud fallback.
//!
//! When the local MIPO client is open, signed in, and its encrypted local vault
//! is unlocked with local sync enabled:
//! - Both desktop `memory.call` and external AI agent MCP calls relayed over
//!   `/mcp/device` prefer the encrypted local SQLCipher vault first.
//! - Writes commit atomically to `memory_records` + `sync_outbox` in a single
//!   transaction and return immediately without waiting on the network.
//! - Whenever the local client is closed, locked, disabled, unhydrated (for
//!   reads), or cannot satisfy a cloud-only tool, calls fall back seamlessly to
//!   cloud memory.

use crate::api::MemoryClient;
use crate::sync::local_ops::{
    local_memory_get, local_memory_list_arc, local_memory_search, write_local_universal_memory,
};
use crate::sync::{EngineError, SCHEMA_VERSION, local_memory_write, to_engine_error};
use crate::vault::SharedVault;
use crate::vault::store::now_ms;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, OnceLock};

/// Returns true when the tool is a local-only automation task operation.
/// Automation tasks are stored strictly locally in encrypted SQLCipher (`vault-local.db`),
/// never sent to or synced with the cloud server, and remain universal across accounts.
pub fn is_local_only_task_tool(tool: &str) -> bool {
    matches!(
        tool,
        "task.begin"
            | "task.record"
            | "task.status"
            | "task.finish"
            | "task.watch"
            | "task.watch_cancel"
            | "task.watch_check"
            | "task.list"
            | "center.tasks"
    )
}

/// Returns true for core local workspace modules (AI Memory, Automation Tasks,
/// Local Skills, and Local Agent Permissions) that live in the machine-universal
/// encrypted `vault-local.db` and must NEVER be hidden, reset, or replaced when
/// signing out or switching email accounts.
pub fn is_machine_local_tool(tool: &str) -> bool {
    is_local_only_task_tool(tool)
        || matches!(
            tool,
            "memory.list"
                | "memory.get"
                | "memory.search"
                | "memory.recall"
                | "memory.projects"
                | "memory.save"
                | "memory.update"
                | "memory.correct"
                | "memory.delete"
                | "memory.reinforce"
                | "center.overview"
                | "center.day"
                | "center.active_days"
                | "center.trash"
                | "center.restore"
                | "center.skills"
                | "skill.search"
                | "skill.get"
                | "skill.save"
                | "center.skill_save"
                | "skill.delete"
                | "center.skill_delete"
                | "center.skill_status"
                | "center.set_agent"
                | "memory.pending_translation"
                | "dev.branch_register"
                | "dev.unmerged_radar"
                | "dev.work_summary"
        )
}

pub(crate) fn save_universal_entity(
    vault: &SharedVault,
    account_id: &str,
    entity_type: &str,
    entity_id: &str,
    deleted: bool,
    payload: &Value,
) -> Result<(), EngineError> {
    if let Some(universal) = vault.ensure_local_universal_vault() {
        return save_local_entity(&universal, "local", entity_type, entity_id, deleted, payload);
    }
    let target_acct = if vault
        .current_path()
        .file_name()
        .and_then(|n| n.to_str())
        == Some("vault-local.db")
        || account_id.trim().is_empty()
    {
        "local"
    } else {
        account_id
    };
    save_local_entity(vault, target_acct, entity_type, entity_id, deleted, payload)
}

pub(crate) fn load_universal_entity(
    vault: &SharedVault,
    account_id: &str,
    entity_type: &str,
    entity_id: &str,
) -> Result<Option<Value>, EngineError> {
    if let Some(universal) = vault.companion_local_vault()
        && let Some(found) = load_local_entity(&universal, "local", entity_type, entity_id)?
    {
        return Ok(Some(found));
    }
    if let Some(found) = load_local_entity(vault, "local", entity_type, entity_id)? {
        return Ok(Some(found));
    }
    if account_id != "local"
        && let Some(found) = load_local_entity(vault, account_id, entity_type, entity_id)?
    {
        return Ok(Some(found));
    }
    Ok(None)
}

fn anchors_object_value(files: &[String], concepts: &[String]) -> Value {
    let mut obj = serde_json::Map::new();
    if !files.is_empty() {
        obj.insert("files".to_owned(), json!(files));
    }
    if !concepts.is_empty() {
        obj.insert("concepts".to_owned(), json!(concepts));
    }
    Value::Object(obj)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn persist_universal_memory_write(
    vault: &SharedVault,
    server: &str,
    account_id: &str,
    op: &str,
    id: &str,
    content: Option<&str>,
    meta: Option<&Value>,
    source_agent: Option<&str>,
    sync_payload: &Value,
) -> Result<Value, EngineError> {
    // When the active vault is a per-account cloud DB (`vault-acct-*.db`), commit
    // first into the separate machine-universal `vault-local.db` (`account_id = "local"`)
    // so every memory survives sign-out and switching between accounts, then best-effort
    // queue to the active account's cloud sync DB.
    if let Some(universal) = vault.ensure_local_universal_vault() {
        let rev = write_local_universal_memory(
            &universal,
            id,
            op == "delete",
            source_agent,
            content,
            meta,
        )
        .map_err(to_engine_error)?;

        #[cfg(feature = "commercial-sync")]
        let (event_id, queued) = {
            let mut event_id = Value::Null;
            let mut queued = false;
            let via_cfg = crate::sync::via_sync::load_config(vault);
            if via_cfg.auto_sync
                && via_cfg.items.memory
                && !server.trim().is_empty()
                && !account_id.trim().is_empty()
                && account_id != "local"
                && is_local_memory_ready(vault)
                && let Ok(res) = local_memory_write(
                    vault,
                    server,
                    account_id,
                    op,
                    id,
                    content,
                    meta,
                    source_agent,
                    sync_payload,
                )
            {
                event_id = res.get("event_id").cloned().unwrap_or(Value::Null);
                queued = true;
            }
            (event_id, queued)
        };
        #[cfg(not(feature = "commercial-sync"))]
        let (event_id, queued) = {
            let _ = (&server, &sync_payload);
            (Value::Null, false)
        };

        return Ok(json!({
            "revision": rev,
            "queued": queued,
            "event_id": event_id,
        }));
    }

    // Active vault is `vault-local.db`, a custom server DB, or a standalone vault.
    let is_local_db = vault
        .current_path()
        .file_name()
        .and_then(|n| n.to_str())
        == Some("vault-local.db");
    if !is_local_db && !server.trim().is_empty() && !account_id.trim().is_empty() && account_id != "local" {
        let res = local_memory_write(
            vault,
            server,
            account_id,
            op,
            id,
            content,
            meta,
            source_agent,
            sync_payload,
        )
        .map_err(to_engine_error)?;
        return Ok(json!({
            "revision": res["local_revision"],
            "queued": true,
            "event_id": res["event_id"],
        }));
    }

    let rev = write_local_universal_memory(
        vault,
        id,
        op == "delete",
        source_agent,
        content,
        meta,
    )
    .map_err(to_engine_error)?;
    Ok(json!({
        "revision": rev,
        "queued": false,
        "event_id": Value::Null,
    }))
}

/// Record activity for a local MCP client (e.g. Antigravity, Claude Code, Codex, Cursor)
/// into machine-universal `vault-local.db` so Agent Management stays populated and
/// completely independent of email account sign-in/switch.
pub fn record_local_agent_activity(vault: &SharedVault, agent_name: &str) {
    let trimmed = agent_name.trim();
    if trimmed.is_empty() {
        return;
    }
    let key = trimmed.to_ascii_lowercase();
    let now = now_ms();
    let mut entry = load_universal_entity(vault, "local", "local_agent", &key)
        .ok()
        .flatten()
        .unwrap_or_else(|| {
            json!({
                "id": key,
                "name": trimmed,
                "access": "allow",
                "projects": [],
                "call_count": 0,
                "transport": "local_mcp",
                "created_at": now,
            })
        });
    entry["id"] = json!(key);
    if entry.get("name").and_then(Value::as_str).unwrap_or("").is_empty() {
        entry["name"] = json!(trimmed);
    }
    let count = entry.get("call_count").and_then(Value::as_i64).unwrap_or(0) + 1;
    entry["call_count"] = json!(count);
    entry["last_seen"] = json!(now);
    entry["updated_at"] = json!(now);
    entry["transport"] = json!("local_mcp");
    let _ = save_universal_entity(vault, "local", "local_agent", &key, false, &entry);
}

/// Enforce per-agent memory access (`allow` / `read_only` / `deny`) and optional project
/// scope configured in Agent Management -> Permissions on local MCP tool calls.
pub fn check_local_agent_access(
    vault: &SharedVault,
    agent_name: &str,
    is_write: bool,
    project: Option<&str>,
) -> Result<(), EngineError> {
    let trimmed = agent_name.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    let key = trimmed.to_ascii_lowercase();
    let canon_key = canonical_agent_key(trimmed);
    let entry = load_universal_entity(vault, "local", "local_agent", &canon_key)
        .ok()
        .flatten()
        .or_else(|| {
            if canon_key != key {
                load_universal_entity(vault, "local", "local_agent", &key).ok().flatten()
            } else {
                None
            }
        });
    let Some(entry) = entry else {
        return Ok(());
    };
    let access = entry.get("access").and_then(Value::as_str).unwrap_or("allow");
    if access == "deny" {
        return Err(EngineError::new(
            "AGENT_ACCESS_DENIED",
            format!("Agent '{trimmed}' is denied access to MIPO local memory in Agent Management -> Permissions"),
        ));
    }
    if is_write && access == "read_only" {
        return Err(EngineError::new(
            "AGENT_READ_ONLY",
            format!("Agent '{trimmed}' is configured as read-only in Agent Management -> Permissions"),
        ));
    }
    if let Some(proj) = project.map(str::trim).filter(|s| !s.is_empty())
        && let Some(allowed) = entry.get("projects").and_then(Value::as_array)
        && !allowed.is_empty()
    {
        let p_low = proj.to_ascii_lowercase();
        let ok = allowed.iter().any(|v| {
            v.as_str()
                .map(|s| s.trim().to_ascii_lowercase() == p_low)
                .unwrap_or(false)
        });
        if !ok {
            return Err(EngineError::new(
                "AGENT_PROJECT_DENIED",
                format!("Agent '{trimmed}' is not allowed to access project '{proj}'"),
            ));
        }
    }
    Ok(())
}

pub fn list_local_agents(vault: &SharedVault, account_id: &str) -> Vec<Value> {
    let mut out = list_local_entities(vault, account_id, "local_agent").unwrap_or_default();
    out.sort_by(|a, b| {
        b.get("last_seen")
            .and_then(Value::as_i64)
            .unwrap_or(0)
            .cmp(&a.get("last_seen").and_then(Value::as_i64).unwrap_or(0))
    });
    out
}

pub fn build_local_mcp_connections(vault: &SharedVault, account_id: &str, device_id: &str) -> Value {
    let dev_id = if device_id.trim().is_empty() {
        crate::store::device_id()
    } else {
        device_id.to_owned()
    };
    let dev_name = crate::store::device_name();
    let now = now_ms();
    let agents = list_local_agents(vault, account_id);
    let mut connections = Vec::new();
    for ag in &agents {
        let name = ag.get("name").and_then(Value::as_str).unwrap_or("Agent");
        let last_seen = ag.get("last_seen").and_then(Value::as_i64).unwrap_or(now);
        connections.push(json!({
            "id": format!("local-mcp-{}", ag.get("id").and_then(Value::as_str).unwrap_or(name)),
            "name": name,
            "agent": name,
            "device_id": dev_id,
            "device_name": dev_name,
            "scopes": ["memory", "apps", "browser"],
            "transport": "local_mcp",
            "endpoint": crate::local_mcp_server::FIXED_URL,
            "online": true,
            "local": true,
            "last_used_at": last_seen,
            "last_seen": last_seen,
            "call_count": ag.get("call_count").and_then(Value::as_i64).unwrap_or(0),
        }));
    }
    let devices = vec![json!({
        "id": dev_id,
        "name": dev_name,
        "online": true,
        "local": true,
        "last_seen": now,
    })];
    json!({
        "connections": connections,
        "devices": devices,
        "source": "local",
    })
}

fn normalize_task_payload(mut task: Value) -> Value {
    let Some(obj) = task.as_object_mut() else {
        return task;
    };
    let tid = obj
        .get("task_id")
        .or_else(|| obj.get("id"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    if !tid.is_empty() {
        obj.entry("id".to_owned()).or_insert_with(|| json!(tid));
        obj.entry("task_id".to_owned()).or_insert_with(|| json!(tid));
    }
    let goal = obj
        .get("goal")
        .or_else(|| obj.get("title"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let title = obj
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| goal.clone());
    if !goal.is_empty() {
        obj.entry("goal".to_owned()).or_insert_with(|| json!(goal));
    }
    if !title.is_empty() {
        obj.insert("title".to_owned(), json!(title));
    }
    let detail_obj = obj
        .get("detail")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let details = obj
        .get("details")
        .or_else(|| detail_obj.get("details"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    obj.entry("details".to_owned()).or_insert_with(|| json!(details));
    let steps_val = obj
        .get("steps")
        .filter(|v| v.is_array())
        .cloned()
        .or_else(|| detail_obj.get("steps").filter(|v| v.is_array()).cloned())
        .unwrap_or_else(|| json!([]));
    obj.entry("steps".to_owned()).or_insert_with(|| steps_val.clone());
    let current_step = obj
        .get("current_step")
        .or_else(|| detail_obj.get("current_step"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    obj.entry("current_step".to_owned())
        .or_insert_with(|| json!(current_step));
    let status = obj
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let state = obj
        .get("state")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| match status.as_str() {
            "completed" | "sedimented" => "sedimented".to_owned(),
            "blocked" => "blocked".to_owned(),
            "handoff" | "verified_pending" => "verified_pending".to_owned(),
            _ => "pending".to_owned(),
        });
    obj.insert("state".to_owned(), json!(state));
    if status.is_empty() {
        let derived_status = match state.as_str() {
            "sedimented" => "completed",
            "blocked" => "blocked",
            "verified_pending" => "handoff",
            _ => "active",
        };
        obj.insert("status".to_owned(), json!(derived_status));
    }
    obj.entry("stage".to_owned())
        .or_insert_with(|| json!("implementation"));
    obj.entry("project".to_owned()).or_insert_with(|| json!(""));
    obj.entry("task_kind".to_owned()).or_insert_with(|| json!(""));
    obj.entry("task_class".to_owned())
        .or_insert_with(|| json!("normal"));
    obj.entry("anchors".to_owned()).or_insert_with(|| json!([]));
    obj.entry("records".to_owned()).or_insert_with(|| json!([]));
    let fallback_pct = if state == "sedimented" {
        100
    } else if let Some(arr) = obj.get("steps").and_then(Value::as_array) {
        let (p, _) = compute_progress_and_current_step(arr, None, None, false);
        p
    } else {
        0
    };
    let pct = obj
        .get("progress_percent")
        .or_else(|| obj.get("detail").and_then(|d| d.get("progress_percent")))
        .and_then(Value::as_i64)
        .unwrap_or(fallback_pct)
        .clamp(0, 100);
    obj.entry("progress_percent".to_owned())
        .or_insert_with(|| json!(pct));
    if !obj.get("detail").is_some_and(Value::is_object) {
        obj.insert("detail".to_owned(), json!({}));
    }
    obj.entry("blocked_reason".to_owned())
        .or_insert(Value::Null);
    obj.entry("receipt".to_owned()).or_insert(Value::Null);
    obj.insert("storage".to_owned(), json!("local"));
    task
}

fn normalize_step_status(raw: Option<&str>) -> &'static str {
    match raw.map(str::trim).unwrap_or("").to_ascii_lowercase().as_str() {
        "done" | "completed" | "finished" | "passed" => "done",
        "in_progress" | "active" | "running" | "current" => "in_progress",
        "blocked" | "failed" => "blocked",
        _ => "pending",
    }
}

pub(crate) fn normalize_task_steps(raw: Option<&Value>, mark_first_active_on_begin: bool) -> Vec<Value> {
    let Some(arr) = raw.and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut steps = Vec::new();
    for (idx, item) in arr.iter().take(50).enumerate() {
        match item {
            Value::String(s) => {
                let title = s.trim();
                if !title.is_empty() {
                    steps.push(json!({
                        "index": idx + 1,
                        "title": title.chars().take(240).collect::<String>(),
                        "status": "pending",
                        "note": "",
                    }));
                }
            }
            Value::Object(map) => {
                let title = map
                    .get("title")
                    .or_else(|| map.get("name"))
                    .or_else(|| map.get("step"))
                    .or_else(|| map.get("label"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or("");
                if !title.is_empty() {
                    let status = normalize_step_status(map.get("status").and_then(Value::as_str));
                    let note = map
                        .get("note")
                        .or_else(|| map.get("detail"))
                        .or_else(|| map.get("summary"))
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .unwrap_or("");
                    steps.push(json!({
                        "index": idx + 1,
                        "title": title.chars().take(240).collect::<String>(),
                        "status": status,
                        "note": note.chars().take(500).collect::<String>(),
                    }));
                }
            }
            _ => {}
        }
    }
    if mark_first_active_on_begin
        && !steps.is_empty()
        && !steps.iter().any(|s| {
            matches!(
                s.get("status").and_then(Value::as_str),
                Some("in_progress" | "done" | "blocked")
            )
        })
    {
        steps[0]["status"] = json!("in_progress");
    }
    steps
}

fn step_matches_selector(step: &Value, selector: &Value) -> bool {
    if let Some(num) = selector.as_u64() {
        return step.get("index").and_then(Value::as_u64) == Some(num);
    }
    if let Some(text) = selector.as_str().map(str::trim).filter(|s| !s.is_empty()) {
        if let Ok(num) = text.parse::<u64>()
            && step.get("index").and_then(Value::as_u64) == Some(num)
        {
            return true;
        }
        return step
            .get("title")
            .and_then(Value::as_str)
            .is_some_and(|t| t.eq_ignore_ascii_case(text));
    }
    false
}

fn apply_step_updates_on_record(existing_steps: &[Value], args: &Value) -> (Vec<Value>, bool) {
    if let Some(raw_steps) = args.get("steps").filter(|v| v.is_array()) {
        return (normalize_task_steps(Some(raw_steps), false), true);
    }
    let mut steps = existing_steps.to_vec();
    if steps.is_empty() {
        return (steps, false);
    }
    let mut changed = false;
    if let Some(completed_one) = args.get("completed_step") {
        for s in &mut steps {
            if step_matches_selector(s, completed_one) {
                s["status"] = json!("done");
                changed = true;
            }
        }
    }
    if let Some(completed_list) = args.get("completed_steps").and_then(Value::as_array) {
        for sel in completed_list {
            for s in &mut steps {
                if step_matches_selector(s, sel) {
                    s["status"] = json!("done");
                    changed = true;
                }
            }
        }
    }
    let mut explicit_active = false;
    if let Some(active_sel) = args.get("active_step") {
        explicit_active = true;
        for s in &mut steps {
            if step_matches_selector(s, active_sel) {
                s["status"] = json!("in_progress");
                changed = true;
            } else if s.get("status").and_then(Value::as_str) == Some("in_progress") {
                s["status"] = json!("pending");
            }
        }
    }
    if changed
        && !explicit_active
        && !steps
            .iter()
            .any(|s| s.get("status").and_then(Value::as_str) == Some("in_progress"))
        && let Some(next_pending) = steps
            .iter_mut()
            .find(|s| s.get("status").and_then(Value::as_str) == Some("pending"))
    {
        next_pending["status"] = json!("in_progress");
    }
    (steps, changed)
}

pub(crate) fn compute_progress_and_current_step(
    steps: &[Value],
    explicit_pct: Option<i64>,
    explicit_current: Option<&str>,
    finished_passed: bool,
) -> (i64, String) {
    if finished_passed {
        let cur = explicit_current
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Completed")
            .to_owned();
        return (100, cur);
    }
    let pct = if let Some(p) = explicit_pct {
        p.clamp(0, 100)
    } else if !steps.is_empty() {
        let done = steps
            .iter()
            .filter(|s| s.get("status").and_then(Value::as_str) == Some("done"))
            .count();
        let in_prog = steps
            .iter()
            .filter(|s| s.get("status").and_then(Value::as_str) == Some("in_progress"))
            .count();
        if done == steps.len() {
            95
        } else {
            (((done * 100) + if in_prog > 0 { 25 } else { 0 }) / steps.len()).clamp(0, 95) as i64
        }
    } else {
        0
    };
    let derived_cur = explicit_current
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| {
            steps
                .iter()
                .find(|s| s.get("status").and_then(Value::as_str) == Some("in_progress"))
                .and_then(|s| s.get("title").and_then(Value::as_str))
                .map(ToOwned::to_owned)
        })
        .or_else(|| {
            steps
                .iter()
                .find(|s| s.get("status").and_then(Value::as_str) == Some("blocked"))
                .and_then(|s| s.get("title").and_then(Value::as_str))
                .map(ToOwned::to_owned)
        })
        .or_else(|| {
            steps
                .iter()
                .find(|s| s.get("status").and_then(Value::as_str) == Some("pending"))
                .and_then(|s| s.get("title").and_then(Value::as_str))
                .map(ToOwned::to_owned)
        })
        .or_else(|| {
            steps
                .iter()
                .rfind(|s| s.get("status").and_then(Value::as_str) == Some("done"))
                .and_then(|s| s.get("title").and_then(Value::as_str))
                .map(ToOwned::to_owned)
        })
        .unwrap_or_default();
    (pct, derived_cur)
}

pub(crate) fn is_task_open(task: &Value) -> bool {
    let state = task.get("state").and_then(Value::as_str).unwrap_or("pending");
    state != "sedimented" && task.get("receipt").is_none_or(Value::is_null)
}

pub fn is_direct_task_mode() -> bool {
    crate::activity::current_task_mode() == "direct"
}

fn annotate_task_ownership(task: &mut Value, caller_canonical: &str) {
    let owner = canonical_agent_key(
        task.get("source_agent")
            .and_then(Value::as_str)
            .unwrap_or(""),
    );
    let direct = is_direct_task_mode();
    let owned = caller_canonical == "mipo" || direct || (!owner.is_empty() && owner == caller_canonical);
    if let Some(obj) = task.as_object_mut() {
        obj.insert("owned_by_caller".to_owned(), json!(owned));
        obj.insert("shared_task_mode".to_owned(), json!(direct));
    }
}

pub fn auto_pause_unverified_task(
    vault: &SharedVault,
    account_id: &str,
    mut task: Value,
    status_tag: &str,
    reason_summary: &str,
    now: i64,
) -> Result<Value, EngineError> {
    let tid = task
        .get("task_id")
        .or_else(|| task.get("id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| EngineError::new("INVALID_INPUT", "task_id is required"))?
        .to_owned();
    let stage = task
        .get("stage")
        .and_then(Value::as_str)
        .unwrap_or("implementation")
        .to_owned();
    let pct = task.get("progress_percent").and_then(Value::as_i64).unwrap_or(0);
    let pause_entry = json!({
        "kind": "pause",
        "stage": stage,
        "result": "blocked",
        "current_step": task.get("current_step").and_then(Value::as_str).unwrap_or(""),
        "progress_percent": pct,
        "summary": reason_summary,
        "blocked_reason": reason_summary,
        "auto_paused": true,
        "completion_verified": false,
        "unfinished_needs_review": true,
        "pause_reason_code": status_tag,
        "timestamp": now,
    });
    if !task.get("records").is_some_and(Value::is_array) {
        task["records"] = json!([]);
    }
    if let Some(arr) = task.get_mut("records").and_then(Value::as_array_mut) {
        arr.push(pause_entry.clone());
    }
    if !task.get("detail").is_some_and(Value::is_object) {
        task["detail"] = json!({});
    }
    if !task["detail"].get("progress_logs").is_some_and(Value::is_array) {
        task["detail"]["progress_logs"] = json!([]);
    }
    if let Some(logs) = task["detail"].get_mut("progress_logs").and_then(Value::as_array_mut) {
        logs.push(pause_entry);
    }
    task["state"] = json!("blocked");
    task["status"] = json!(status_tag);
    task["auto_paused"] = json!(true);
    task["completion_verified"] = json!(false);
    task["unfinished_needs_review"] = json!(true);
    task["blocked_reason"] = json!(reason_summary);
    task["paused_at"] = json!(now);
    let existing_updated_at = task.get("updated_at").and_then(Value::as_i64).unwrap_or(0);
    if existing_updated_at <= 0 {
        task["updated_at"] = json!(now);
    }
    save_local_task(vault, account_id, &tid, &task)?;
    Ok(task)
}

pub fn auto_pause_session_task(
    vault: &SharedVault,
    account_id: &str,
    task_id: &str,
    agent_name: &str,
) -> bool {
    let Ok(Some(task)) = load_local_task(vault, account_id, task_id) else {
        return false;
    };
    if !is_task_open(&task) {
        return false;
    }
    if task.get("state").and_then(Value::as_str) == Some("blocked") {
        return false;
    }
    if task.get("stage").and_then(Value::as_str) == Some("release") {
        return false;
    }
    let label = canonical_agent_key(if agent_name.trim().is_empty() { "agent" } else { agent_name });
    auto_pause_unverified_task(
        vault,
        account_id,
        task,
        "unverified_session_ended",
        &format!(
            "MCP 会话已结束（{label} 未调用 task_finish），已自动移出「进行中」待核对（未标记为已完成，AI 不可视作已完成）"
        ),
        now_ms(),
    )
    .is_ok()
}

pub fn reconcile_stale_open_tasks(
    vault: &SharedVault,
    account_id: &str,
    now: i64,
) -> Result<usize, EngineError> {
    const VERIFIED_IDLE_COMPLETE_MS: i64 = 15 * 60 * 1000;
    const TASK_VERIFIED_STALE_MS: i64 = 30 * 60 * 1000;
    const AGENT_SILENT_SUSPEND_MS: i64 = 20 * 60 * 1000;
    const TASK_UNTOUCHED_SUSPEND_MS: i64 = 60 * 60 * 1000;
    const RELEASE_GRACE_MS: i64 = 120 * 60 * 1000;

    let mut agent_last_seen_map: std::collections::HashMap<String, i64> =
        std::collections::HashMap::new();
    if let Ok(agent_entries) = list_local_entities(vault, "local", "local_agent") {
        for entry in agent_entries {
            let key = canonical_agent_key(
                entry
                    .get("id")
                    .or_else(|| entry.get("name"))
                    .and_then(Value::as_str)
                    .unwrap_or(""),
            );
            let ts = entry
                .get("last_seen")
                .or_else(|| entry.get("updated_at"))
                .and_then(Value::as_i64)
                .unwrap_or(0);
            if !key.is_empty() && ts > 0 {
                agent_last_seen_map
                    .entry(key)
                    .and_modify(|prev| *prev = (*prev).max(ts))
                    .or_insert(ts);
            }
        }
    }

    let tasks = list_local_tasks(vault, account_id)?;
    let mut reconciled = 0usize;
    for t in tasks {
        if !is_task_open(&t) {
            continue;
        }
        let t_state = t.get("state").and_then(Value::as_str).unwrap_or("pending");
        if t_state == "blocked" {
            continue;
        }
        if t.get("watch")
            .and_then(|w| w.get("active"))
            .and_then(Value::as_bool)
            == Some(true)
        {
            continue;
        }
        let owner = canonical_agent_key(t.get("source_agent").and_then(Value::as_str).unwrap_or(""));
        let updated_at = t
            .get("updated_at")
            .and_then(Value::as_i64)
            .or_else(|| t.get("created_at").and_then(Value::as_i64))
            .unwrap_or(0);
        if updated_at <= 0 || now <= updated_at {
            continue;
        }
        let task_idle_ms = now.saturating_sub(updated_at);
        let custom_lease_ms = t
            .get("lease_seconds")
            .and_then(Value::as_i64)
            .filter(|&s| s >= 120)
            .map(|s| s.clamp(120, 86400) * 1000);
        let agent_last_seen = agent_last_seen_map
            .get(&owner)
            .copied()
            .unwrap_or(updated_at)
            .max(updated_at);
        let agent_idle_ms = now.saturating_sub(agent_last_seen);
        let stage = t.get("stage").and_then(Value::as_str).unwrap_or("implementation");
        let task_class = t.get("task_class").and_then(Value::as_str).unwrap_or("normal");
        let pct = t.get("progress_percent").and_then(Value::as_i64).unwrap_or(0);
        let all_steps_done = t.get("steps").and_then(Value::as_array).is_some_and(|arr| {
            !arr.is_empty()
                && arr
                    .iter()
                    .all(|s| s.get("status").and_then(Value::as_str) == Some("done"))
        });

        let ready_to_review = t_state == "verified_pending"
            || task_class == "planning"
            || matches!(stage, "verification" | "local_verified")
            || all_steps_done
            || pct >= 90;

        if ready_to_review
            && (agent_idle_ms >= VERIFIED_IDLE_COMPLETE_MS
                || task_idle_ms >= TASK_VERIFIED_STALE_MS)
        {
            auto_pause_unverified_task(
                vault,
                account_id,
                t,
                "unverified_ready",
                "任务已推进至尾声但 AI 未调用 task_finish，已自动移出「进行中」等待确认（未标记为已完成，请核对剩余步骤或点击一键完成）",
                now,
            )?;
            reconciled += 1;
            continue;
        }

        let should_suspend = if let Some(lease_ms) = custom_lease_ms {
            agent_idle_ms >= lease_ms && task_idle_ms >= lease_ms
        } else if stage == "release" {
            task_idle_ms >= RELEASE_GRACE_MS && agent_idle_ms >= AGENT_SILENT_SUSPEND_MS
        } else {
            (agent_idle_ms >= AGENT_SILENT_SUSPEND_MS && task_idle_ms >= AGENT_SILENT_SUSPEND_MS)
                || task_idle_ms >= TASK_UNTOUCHED_SUSPEND_MS
        };
        if should_suspend {
            let reason = if stage == "release" {
                "发版任务已静默超过 2 小时（未确认完成，AI 不可视作已完成），请确认发版结果或点击一键完成"
            } else {
                "AI 会话已静默结束且未调用 task_finish（未确认完成，AI 不可视作已完成）；继续对话将自动恢复，也可核对后点击一键完成"
            };
            auto_pause_unverified_task(
                vault,
                account_id,
                t,
                "unverified_idle",
                reason,
                now,
            )?;
            reconciled += 1;
        }
    }
    Ok(reconciled)
}

pub(crate) fn find_active_open_task_for_agent(
    tasks: &[Value],
    caller_canonical: &str,
    max_age_ms: Option<i64>,
    now: i64,
) -> Option<String> {
    tasks.iter().find_map(|t| {
        if !is_task_open(t) {
            return None;
        }
        if t.get("state").and_then(Value::as_str) == Some("blocked") {
            return None;
        }
        let owner = canonical_agent_key(t.get("source_agent").and_then(Value::as_str).unwrap_or(""));
        if owner != caller_canonical {
            return None;
        }
        if let Some(limit_ms) = max_age_ms {
            let updated_at = t.get("updated_at").and_then(Value::as_i64).unwrap_or(0);
            if now.saturating_sub(updated_at) > limit_ms {
                return None;
            }
        }
        t.get("task_id")
            .or_else(|| t.get("id"))
            .and_then(Value::as_str)
            .map(ToOwned::to_owned)
    })
}

fn is_local_agent_read_only(vault: &SharedVault, caller_canonical: &str) -> bool {
    let key = caller_canonical.trim();
    if key.is_empty() {
        return false;
    }
    load_universal_entity(vault, "local", "local_agent", key)
        .ok()
        .flatten()
        .and_then(|e| e.get("access").and_then(Value::as_str).map(|a| a == "read_only"))
        .unwrap_or(false)
}

#[allow(clippy::too_many_arguments)]
pub fn check_external_mcp_task_policy(
    vault: &SharedVault,
    account_id: &str,
    caller_agent: &str,
    session_id: &str,
    session_task_id: Option<&str>,
    canonical_tool: &str,
    args: &Value,
    underscore: bool,
) -> Result<Option<String>, EngineError> {
    let caller = canonical_agent_key(caller_agent);
    if caller == "mipo" {
        return Ok(None);
    }
    let read_only = is_local_agent_read_only(vault, &caller);
    let direct_mode = is_direct_task_mode();
    let begin_name = if underscore { "task_begin" } else { "task.begin" };
    let record_name = if underscore { "task_record" } else { "task.record" };

    if canonical_tool == "task.begin" {
        let headline = args
            .get("title")
            .or_else(|| args.get("goal"))
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        let details = args
            .get("details")
            .or_else(|| args.get("description"))
            .or_else(|| args.get("plan"))
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        let steps = normalize_task_steps(args.get("steps"), true);
        if headline.is_empty()
            || headline.contains('\n')
            || headline.chars().count() > 100
            || details.chars().count() < 8
            || steps.is_empty()
        {
            return Err(EngineError::new(
                "TASK_DETAILS_REQUIRED",
                format!(
                    "TASK_DETAILS_REQUIRED: {begin_name} requires (1) a concise single-line 'title' (<= 100 chars; do NOT stuff details into title/goal), (2) a detailed 'details' description (>= 8 chars) of what will be done, and (3) a non-empty 'steps' array of execution steps."
                ),
            ));
        }
        return Ok(None);
    }

    if matches!(
        canonical_tool,
        "task.record" | "task.finish" | "task.status" | "task.watch" | "task.watch_cancel" | "task.watch_check"
    ) {
        let tid = args
            .get("task_id")
            .or_else(|| args.get("id"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if let Some(tid) = tid
            && let Some(task) = load_local_task(vault, account_id, tid)?
        {
            let owner = canonical_agent_key(
                task.get("source_agent")
                    .and_then(Value::as_str)
                    .unwrap_or(""),
            );
            if owner != caller && !direct_mode {
                if canonical_tool == "task.status" {
                    let has_own = if !session_id.is_empty() {
                        session_task_id
                            .and_then(|own_id| load_local_task(vault, account_id, own_id).ok().flatten())
                            .is_some_and(|t| {
                                is_task_open(&t)
                                    && canonical_agent_key(t["source_agent"].as_str().unwrap_or("")) == caller
                            })
                    } else {
                        let all = list_local_tasks(vault, account_id)?;
                        find_active_open_task_for_agent(&all, &caller, Some(12 * 3600 * 1000), now_ms())
                            .is_some()
                    };
                    if !has_own && !read_only {
                        return Err(EngineError::new(
                            "TASK_BEGIN_REQUIRED",
                            format!(
                                "TASK_BEGIN_REQUIRED: Agent '{caller}' cannot inspect another tool's task before starting its own task. Call {begin_name} FIRST with concise 'title', 'details', and 'steps'."
                            ),
                        ));
                    }
                    return Ok(None);
                }
                return Err(EngineError::new(
                    "TASK_OWNED_BY_OTHER_AGENT",
                    format!(
                        "TASK_OWNED_BY_OTHER_AGENT: Task '{tid}' belongs to '{owner}', not '{caller}'. Tasks from other AI tools are read-only; call {begin_name} to create and update your own task."
                    ),
                ));
            }
            if canonical_tool == "task.record" {
                let has_progress = args
                    .get("summary")
                    .or_else(|| args.get("note"))
                    .or_else(|| args.get("content"))
                    .and_then(Value::as_str)
                    .is_some_and(|s| !s.trim().is_empty())
                    || args
                        .get("current_step")
                        .and_then(Value::as_str)
                        .is_some_and(|s| !s.trim().is_empty())
                    || args.get("steps").is_some_and(|v| v.is_array())
                    || args.get("completed_step").is_some()
                    || args.get("completed_steps").is_some_and(|v| v.is_array())
                    || args.get("active_step").is_some()
                    || args
                        .get("blocked_reason")
                        .and_then(Value::as_str)
                        .is_some_and(|s| !s.trim().is_empty())
                    || args
                        .get("stage")
                        .and_then(Value::as_str)
                        .is_some_and(|s| !s.trim().is_empty());
                if !has_progress {
                    return Err(EngineError::new(
                        "TASK_PROGRESS_REQUIRED",
                        format!(
                            "TASK_PROGRESS_REQUIRED: {record_name} requires concrete progress (current_step, completed_step/steps, summary/note, or blocked_reason)."
                        ),
                    ));
                }
            }
            if canonical_tool == "task.finish" && !direct_mode {
                let raw_result = args
                    .get("result")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or("passed");
                let step_cnt = task
                    .get("steps")
                    .and_then(Value::as_array)
                    .map(Vec::len)
                    .or_else(|| {
                        task.get("detail")
                            .and_then(|d| d.get("steps"))
                            .and_then(Value::as_array)
                            .map(Vec::len)
                    })
                    .unwrap_or(0);
                let rec_cnt = task
                    .get("detail")
                    .and_then(|d| d.get("progress_record_count"))
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                if raw_result.eq_ignore_ascii_case("passed") && step_cnt >= 2 && rec_cnt == 0 {
                    return Err(EngineError::new(
                        "TASK_PROGRESS_RECORD_REQUIRED",
                        format!(
                            "TASK_PROGRESS_RECORD_REQUIRED: Task '{tid}' has {step_cnt} steps but zero intermediate progress updates. Call {record_name} on '{tid}' first to update completed steps and current_step before finishing."
                        ),
                    ));
                }
            }
            return Ok(if is_task_open(&task) {
                Some(tid.to_owned())
            } else {
                None
            });
        }
    }

    if direct_mode {
        return Ok(None);
    }

    let requires_own_task = matches!(
        canonical_tool,
        "task.list"
            | "task.status"
            | "task.record"
            | "task.finish"
            | "memory.save"
            | "memory.update"
            | "memory.correct"
            | "memory.delete"
            | "memory.feedback"
            | "skill.save"
            | "skill.promote"
            | "dev.branch_register"
            | "apps.invoke"
            | "apps.capabilities"
    ) || canonical_tool.starts_with("browser.");

    if !requires_own_task {
        return Ok(None);
    }
    if read_only && matches!(canonical_tool, "task.list" | "task.status") {
        return Ok(None);
    }

    let now = now_ms();
    let has_own_task = if !session_id.is_empty() {
        session_task_id
            .and_then(|tid| load_local_task(vault, account_id, tid).ok().flatten())
            .is_some_and(|t| {
                is_task_open(&t)
                    && canonical_agent_key(t["source_agent"].as_str().unwrap_or("")) == caller
            })
    } else {
        let all = list_local_tasks(vault, account_id)?;
        find_active_open_task_for_agent(&all, &caller, Some(12 * 3600 * 1000), now).is_some()
    };

    if !has_own_task {
        return Err(EngineError::new(
            "TASK_BEGIN_REQUIRED",
            format!(
                "TASK_BEGIN_REQUIRED: Agent '{caller}' has not started its own active automation task in MIPO for this session. Existing tasks created by other AI tools are read-only context and CANNOT replace your own task. Call {begin_name} FIRST with a concise single-line 'title' (<= 100 chars), a detailed 'details' description, and a non-empty 'steps' array."
            ),
        ));
    }
    Ok(None)
}

pub(crate) fn save_local_task(
    vault: &SharedVault,
    account_id: &str,
    task_id: &str,
    task: &Value,
) -> Result<(), EngineError> {
    if let Some(universal) = vault.ensure_local_universal_vault() {
        return save_local_entity(&universal, "local", "task", task_id, false, task);
    }
    let target_account = if vault
        .current_path()
        .file_name()
        .and_then(|n| n.to_str())
        == Some("vault-local.db")
    {
        "local"
    } else {
        account_id
    };
    save_local_entity(vault, target_account, "task", task_id, false, task)
}

pub(crate) fn load_local_task(
    vault: &SharedVault,
    account_id: &str,
    task_id: &str,
) -> Result<Option<Value>, EngineError> {
    if let Some(universal) = vault.companion_local_vault()
        && let Some(found) = load_local_entity(&universal, "local", "task", task_id)?
    {
        return Ok(Some(normalize_task_payload(found)));
    }
    if account_id != "local"
        && let Some(found) = load_local_entity(vault, "local", "task", task_id)?
    {
        return Ok(Some(normalize_task_payload(found)));
    }
    if let Some(found) = load_local_entity(vault, account_id, "task", task_id)? {
        return Ok(Some(normalize_task_payload(found)));
    }
    Ok(None)
}

pub(crate) fn normalize_epoch_ms(ts: i64) -> i64 {
    if ts <= 0 {
        0
    } else if ts < 10_000_000_000 {
        ts.saturating_mul(1000)
    } else {
        ts
    }
}

pub(crate) fn task_latest_timestamp_ms(task: &Value) -> i64 {
    let finished = normalize_epoch_ms(task.get("finished_at").and_then(Value::as_i64).unwrap_or(0));
    let updated = normalize_epoch_ms(task.get("updated_at").and_then(Value::as_i64).unwrap_or(0));
    let created = normalize_epoch_ms(task.get("created_at").and_then(Value::as_i64).unwrap_or(0));
    let mut best = finished.max(updated).max(created);
    if best == 0 {
        if let Some(logs) = task
            .get("detail")
            .and_then(|d| d.get("progress_logs"))
            .and_then(Value::as_array)
        {
            for entry in logs {
                if let Some(ts) = entry.get("timestamp").and_then(Value::as_i64) {
                    best = best.max(normalize_epoch_ms(ts));
                }
            }
        }
        if let Some(recs) = task.get("records").and_then(Value::as_array) {
            for entry in recs {
                if let Some(ts) = entry.get("timestamp").and_then(Value::as_i64) {
                    best = best.max(normalize_epoch_ms(ts));
                }
            }
        }
    }
    best
}

pub(crate) fn task_is_completed_for_sort(task: &Value) -> bool {
    task.get("state").and_then(Value::as_str) == Some("sedimented")
        || task.get("status").and_then(Value::as_str) == Some("completed")
}

pub(crate) fn compare_tasks_for_display(a: &Value, b: &Value) -> std::cmp::Ordering {
    let comp_a = task_is_completed_for_sort(a);
    let comp_b = task_is_completed_for_sort(b);
    comp_a
        .cmp(&comp_b)
        .then_with(|| task_latest_timestamp_ms(b).cmp(&task_latest_timestamp_ms(a)))
        .then_with(|| {
            let ca = normalize_epoch_ms(a.get("created_at").and_then(Value::as_i64).unwrap_or(0));
            let cb = normalize_epoch_ms(b.get("created_at").and_then(Value::as_i64).unwrap_or(0));
            cb.cmp(&ca)
        })
        .then_with(|| {
            let ia = a
                .get("task_id")
                .or_else(|| a.get("id"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let ib = b
                .get("task_id")
                .or_else(|| b.get("id"))
                .and_then(Value::as_str)
                .unwrap_or("");
            ib.cmp(ia)
        })
}

pub fn active_standing_rules_compact(
    vault: &SharedVault,
    account_id: &str,
    project_filter: &str,
    max_items: usize,
) -> (Vec<Value>, usize) {
    let Ok(all_mem) = local_memory_list_arc(vault, account_id, false) else {
        return (Vec::new(), 0);
    };
    let proj_low = project_filter.trim().to_ascii_lowercase();
    let mut global_rules: Vec<(i64, i64, Value)> = Vec::new();
    let mut project_rules: Vec<(i64, i64, Value)> = Vec::new();
    for rec in all_mem.iter() {
        let kind = rec.get("kind").and_then(Value::as_str).unwrap_or("");
        if !matches!(kind, "preference" | "decision" | "rule" | "project_rule") {
            continue;
        }
        let rp = rec.get("project").and_then(Value::as_str).unwrap_or("").trim();
        let is_global = rp.is_empty() || rp.eq_ignore_ascii_case("global");
        let matches_proj = proj_low.is_empty() || rp.eq_ignore_ascii_case(&proj_low);
        if !is_global && !matches_proj {
            continue;
        }
        let imp = rec.get("importance").and_then(Value::as_i64).unwrap_or(5);
        let upd = rec.get("updated_at").and_then(Value::as_i64).unwrap_or(0);
        let title = non_empty_str(rec.get("title"));
        let summary_src = non_empty_str(rec.get("summary"));
        let body_src = non_empty_str(rec.get("body"));
        let body_text = if !summary_src.is_empty() { summary_src } else { body_src };
        let item = json!({
            "id": rec.get("id").and_then(Value::as_str).unwrap_or(""),
            "kind": kind,
            "project": rp,
            "title": title,
            "summary": truncate_chars_clean(body_text, 180),
        });
        if is_global {
            global_rules.push((imp, upd, item));
        } else {
            project_rules.push((imp, upd, item));
        }
    }
    let total = global_rules.len() + project_rules.len();
    global_rules.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    project_rules.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));

    let half = (max_items / 2).max(1);
    let mut out = Vec::with_capacity(max_items);
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let first_take = if proj_low.is_empty() {
        global_rules.len().min(max_items.saturating_sub(2).max(half))
    } else {
        project_rules.len().min(half)
    };
    let (primary_iter, secondary_iter) = if proj_low.is_empty() {
        (global_rules, project_rules)
    } else {
        (project_rules, global_rules)
    };
    for (_, _, v) in primary_iter.into_iter().take(first_take) {
        let id = v.get("id").and_then(Value::as_str).unwrap_or("").to_owned();
        if id.is_empty() || seen.insert(id) {
            out.push(v);
        }
    }
    let rem = max_items.saturating_sub(out.len());
    for (_, _, v) in secondary_iter.into_iter().take(rem) {
        let id = v.get("id").and_then(Value::as_str).unwrap_or("").to_owned();
        if id.is_empty() || seen.insert(id) {
            out.push(v);
        }
    }
    (out, total)
}

pub fn active_skill_catalog_slugs(vault: &SharedVault, account_id: &str, limit: usize) -> (Vec<String>, usize) {
    let Ok(all_skills) = list_unified_skills(vault, account_id) else {
        return (Vec::new(), 0);
    };
    let active: Vec<String> = all_skills
        .iter()
        .filter(|s| s.get("deleted").and_then(Value::as_bool) != Some(true))
        .filter_map(|s| {
            let slug = non_empty_str(s.get("slug"));
            let name = non_empty_str(s.get("name"));
            let label = if !slug.is_empty() { slug } else { name };
            if label.is_empty() { None } else { Some(label.to_owned()) }
        })
        .collect();
    let total = active.len();
    (active.into_iter().take(limit).collect(), total)
}

/// Builds dynamic MCP `initialize.result.instructions` for ANY connected MCP client
/// (CLI, desktop app, IDE, or no-hook client) with live MIPO standing rules and skill catalog.
pub fn build_mcp_initialize_instructions(
    vault: &SharedVault,
    account_id: &str,
    underscore: bool,
) -> String {
    let (t_begin, t_record, t_watch, t_finish, m_recall, m_save, s_search, s_get, s_save, t_use) =
        if underscore {
            (
                "task_begin",
                "task_record",
                "task_watch",
                "task_finish",
                "memory_recall",
                "memory_save",
                "skill_search",
                "skill_get",
                "skill_save",
                "tools_use",
            )
        } else {
            (
                "task.begin",
                "task.record",
                "task.watch",
                "task.finish",
                "memory.recall",
                "memory.save",
                "skill.search",
                "skill.get",
                "skill.save",
                "tools.use",
            )
        };
    let mut out = format!(
        "MIPO Mandatory MCP (Memory, Rules & Skills): NEVER bypass MIPO or skip reading it. \
All memories, standing rules/preferences, and skills MUST be read from & saved to MIPO \
(call {t_begin} ONCE first before reading code/editing, or {m_recall}/{s_search} for pure read-only Q&A — \
NEVER use tool-native memory silos or local rule files). \
Save durable rules/facts via {m_save} and skills via {s_save}. \
Follow effort_policy dynamically; update via {t_record}, watch via {t_watch}, close via {t_finish}. \
Sub-app/browser/plugin tools stay unloaded when idle: ONLY call {t_use} when the user explicitly tells you to use a tool."
    );

    let (rules, rules_total) = active_standing_rules_compact(vault, account_id, "", 8);
    if !rules.is_empty() {
        out.push_str(&format!(
            "\n\nActive MIPO Standing Rules ({rules_total} total; read mipo://rules or call {m_recall} for full list):"
        ));
        let mut chars_used = 0usize;
        for r in &rules {
            let scope = r.get("project").and_then(Value::as_str).unwrap_or("").trim();
            let scope_tag = if scope.is_empty() { "GLOBAL" } else { scope };
            let title = r.get("title").and_then(Value::as_str).unwrap_or("").trim();
            let summary = r.get("summary").and_then(Value::as_str).unwrap_or("").trim();
            let text = if !summary.is_empty() && !summary.eq_ignore_ascii_case(title) {
                format!("{title} — {summary}")
            } else if !title.is_empty() {
                title.to_owned()
            } else {
                summary.to_owned()
            };
            let line = format!("\n- [{scope_tag}] {}", truncate_chars_clean(&text, 95));
            if chars_used + line.chars().count() > 900 {
                break;
            }
            chars_used += line.chars().count();
            out.push_str(&line);
        }
    }

    let (slugs, skills_total) = active_skill_catalog_slugs(vault, account_id, 20);
    if !slugs.is_empty() {
        out.push_str(&format!(
            "\n\nAvailable MIPO Skills ({skills_total}; call {s_get}(name) or read mipo://skills/<name> before following any workflow): {}",
            slugs.join(", ")
        ));
    }
    out
}

/// Renders standard MCP `resources/read` payloads (`mipo://rules`, `mipo://skills`, `mipo://skills/<slug>`, `mipo://memories/recent`).
pub fn render_mcp_resource(
    vault: &SharedVault,
    account_id: &str,
    uri: &str,
) -> Result<Option<(String, String)>, EngineError> {
    let trimmed = uri.trim();
    match trimmed {
        "mipo://rules" => {
            let (rules, total) = active_standing_rules_compact(vault, account_id, "", 40);
            let mut md = format!("# MIPO Active Standing Rules ({total} total)\n\n");
            if rules.is_empty() {
                md.push_str("_No standing rules or preferences recorded yet._\n");
            } else {
                for r in &rules {
                    let scope = r.get("project").and_then(Value::as_str).unwrap_or("").trim();
                    let tag = if scope.is_empty() { "GLOBAL" } else { scope };
                    let kind = r.get("kind").and_then(Value::as_str).unwrap_or("rule");
                    let title = r.get("title").and_then(Value::as_str).unwrap_or("");
                    let summary = r.get("summary").and_then(Value::as_str).unwrap_or("");
                    md.push_str(&format!("- **[{tag} · {kind}] {title}**: {summary}\n"));
                }
            }
            Ok(Some(("text/markdown".to_owned(), md)))
        }
        "mipo://skills" => {
            let all_skills = list_unified_skills(vault, account_id).unwrap_or_default();
            let active: Vec<&Value> = all_skills
                .iter()
                .filter(|s| s.get("deleted").and_then(Value::as_bool) != Some(true))
                .collect();
            let mut md = format!("# MIPO Skills Catalog ({} skills)\n\n", active.len());
            if active.is_empty() {
                md.push_str("_No skills recorded in MIPO yet._\n");
            } else {
                for s in active.iter().take(60) {
                    let slug = non_empty_str(s.get("slug"));
                    let name = non_empty_str(s.get("name"));
                    let key = if !slug.is_empty() { slug } else { name };
                    let desc = truncate_chars_clean(non_empty_str(s.get("description")), 160);
                    md.push_str(&format!("- **`{key}`**: {desc}\n"));
                }
            }
            Ok(Some(("text/markdown".to_owned(), md)))
        }
        "mipo://memories/recent" => {
            let all_mem = local_memory_list_arc(vault, account_id, false).unwrap_or_default();
            let mut items: Vec<&Value> = all_mem
                .iter()
                .filter(|r| {
                    let k = r.get("kind").and_then(Value::as_str).unwrap_or("");
                    !matches!(k, "preference" | "decision" | "rule" | "project_rule")
                })
                .collect();
            items.sort_by_key(|r| std::cmp::Reverse(r.get("updated_at").and_then(Value::as_i64).unwrap_or(0)));
            let mut md = "# MIPO Recent Memories & Experiences\n\n".to_owned();
            if items.is_empty() {
                md.push_str("_No recent memories recorded yet._\n");
            } else {
                for r in items.into_iter().take(20) {
                    let kind = r.get("kind").and_then(Value::as_str).unwrap_or("memory");
                    let proj = r.get("project").and_then(Value::as_str).unwrap_or("").trim();
                    let scope = if proj.is_empty() { "GLOBAL" } else { proj };
                    let title = non_empty_str(r.get("title"));
                    let summary = non_empty_str(r.get("summary"));
                    let body = non_empty_str(r.get("body"));
                    let text = truncate_chars_clean(if !summary.is_empty() { summary } else { body }, 180);
                    md.push_str(&format!("- **[{scope} · {kind}] {title}**: {text}\n"));
                }
            }
            Ok(Some(("text/markdown".to_owned(), md)))
        }
        _ if trimmed.starts_with("mipo://skills/") => {
            let target = trimmed.trim_start_matches("mipo://skills/").trim();
            if target.is_empty() {
                return Ok(None);
            }
            let all_skills = list_unified_skills(vault, account_id).unwrap_or_default();
            let found = all_skills.into_iter().find(|s| {
                s.get("deleted").and_then(Value::as_bool) != Some(true)
                    && (non_empty_str(s.get("slug")).eq_ignore_ascii_case(target)
                        || non_empty_str(s.get("name")).eq_ignore_ascii_case(target))
            });
            let Some(skill) = found else {
                return Ok(None);
            };
            let body = non_empty_str(skill.get("body"));
            let content = non_empty_str(skill.get("content"));
            let text = if !body.is_empty() {
                body.to_owned()
            } else if !content.is_empty() {
                content.to_owned()
            } else {
                non_empty_str(skill.get("description")).to_owned()
            };
            Ok(Some(("text/markdown".to_owned(), text)))
        }
        _ => Ok(None),
    }
}

/// Renders standard MCP `prompts/get` messages (`mipo_bootstrap` and `mipo_skill`).
pub fn render_mcp_prompt(
    vault: &SharedVault,
    account_id: &str,
    name: &str,
    args: &Value,
    underscore: bool,
) -> Result<Option<Value>, EngineError> {
    match name.trim() {
        "mipo_bootstrap" => {
            let project = args.get("project").and_then(Value::as_str).unwrap_or("").trim();
            let mut text = build_mcp_initialize_instructions(vault, account_id, underscore);
            if !project.is_empty() {
                let (proj_rules, _) = active_standing_rules_compact(vault, account_id, project, 12);
                if !proj_rules.is_empty() {
                    text.push_str(&format!("\n\nProject-scoped Rules ({project}):"));
                    for r in &proj_rules {
                        let title = r.get("title").and_then(Value::as_str).unwrap_or("");
                        let summary = r.get("summary").and_then(Value::as_str).unwrap_or("");
                        text.push_str(&format!("\n- {title}: {summary}"));
                    }
                }
            }
            Ok(Some(json!({
                "description": "MIPO mandatory rules, standing preferences, and skills bootstrap context.",
                "messages": [{
                    "role": "user",
                    "content": { "type": "text", "text": text }
                }]
            })))
        }
        "mipo_skill" => {
            let target = args.get("name").and_then(Value::as_str).unwrap_or("").trim();
            if target.is_empty() {
                return Ok(None);
            }
            let uri = format!("mipo://skills/{target}");
            let Some((_, body)) = render_mcp_resource(vault, account_id, &uri)? else {
                return Ok(None);
            };
            Ok(Some(json!({
                "description": format!("MIPO skill `{target}` instructions."),
                "messages": [{
                    "role": "user",
                    "content": { "type": "text", "text": body }
                }]
            })))
        }
        _ => Ok(None),
    }
}

pub(crate) fn list_local_tasks(vault: &SharedVault, account_id: &str) -> Result<Vec<Value>, EngineError> {
    let mut out = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut push_items = |items: &[Value]| {
        for raw in items {
            let item = normalize_task_payload(raw.clone());
            let tid = item
                .get("task_id")
                .or_else(|| item.get("id"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            if !tid.is_empty() && seen.insert(tid) {
                out.push(item);
            }
        }
    };
    if let Some(universal) = vault.companion_local_vault()
        && let Ok(local_items) = list_vault_entities_only(&universal, "local", "task")
    {
        push_items(&local_items);
    }
    if account_id != "local"
        && let Ok(local_items) = list_vault_entities_only(vault, "local", "task")
    {
        push_items(&local_items);
    }
    if let Ok(acct_items) = list_vault_entities_only(vault, account_id, "task") {
        push_items(&acct_items);
    }
    out.sort_by(compare_tasks_for_display);
    Ok(out)
}

fn collect_untracked_repo_alerts(
    vault: &SharedVault,
    tasks: &[Value],
    now: i64,
) -> Vec<Value> {
    const WINDOW_MS: i64 = 2 * 3600 * 1000;
    let Ok(repos) = list_local_entities(vault, "local", "dev_repo") else {
        return Vec::new();
    };
    let mut alerts = Vec::new();
    for repo in repos {
        let rname = repo.get("name").and_then(Value::as_str).map(str::trim).unwrap_or("");
        let rpath = repo.get("path").and_then(Value::as_str).map(str::trim).unwrap_or("");
        if rname.is_empty() && rpath.is_empty() {
            continue;
        }
        let head_log_mtime_ms = if !rpath.is_empty() {
            std::fs::metadata(std::path::Path::new(rpath).join(".git").join("logs").join("HEAD"))
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|st| st.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0)
        } else {
            0
        };
        let last_commit_at = repo
            .get("last_commit_at")
            .or_else(|| repo.get("lastCommitAtMs"))
            .and_then(Value::as_i64)
            .unwrap_or(0)
            .max(head_log_mtime_ms);
        if last_commit_at <= 0 || now.saturating_sub(last_commit_at) > WINDOW_MS {
            continue;
        }
        let latest_task_ts = tasks
            .iter()
            .filter(|t| {
                let tp = t.get("repo_path").and_then(Value::as_str).unwrap_or("").trim();
                let tproj = t.get("project").and_then(Value::as_str).unwrap_or("").trim();
                (!rpath.is_empty() && tp == rpath)
                    || (!rname.is_empty() && tproj.eq_ignore_ascii_case(rname))
            })
            .filter_map(|t| {
                t.get("updated_at")
                    .and_then(Value::as_i64)
                    .or_else(|| t.get("created_at").and_then(Value::as_i64))
            })
            .max()
            .unwrap_or(0);
        if last_commit_at > latest_task_ts + 5 * 60 * 1000 {
            alerts.push(json!({
                "repo_name": if rname.is_empty() { rpath } else { rname },
                "repo_path": rpath,
                "last_commit_at": last_commit_at,
                "latest_task_at": latest_task_ts,
            }));
            if alerts.len() >= 3 {
                break;
            }
        }
    }
    alerts
}

#[cfg(feature = "commercial-sync")]
static CLOUD_TASK_MIGRATION_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

#[cfg(feature = "commercial-sync")]
pub fn migrate_cloud_tasks_once_if_needed(
    client: &Arc<Mutex<MemoryClient>>,
    vault: &SharedVault,
) -> usize {
    if crate::server_config::is_local_only() || crate::server_config::is_manual_offline() {
        return 0;
    }
    let snapshot = {
        let Ok(mut guard) = client.lock() else {
            return 0;
        };
        if !guard.status().signed_in
            || guard.is_offline_mode()
            || guard.needs_online_reauth
            || guard.local_locked
        {
            return 0;
        }
        match guard.snapshot_call() {
            Ok(snap) => snap,
            Err(_) => return 0,
        }
    };
    let scope = crate::server_config::current_scope_id();
    let meta_key = format!("tasks.cloud_migrated.{scope}.{}", snapshot.account_id);

    let _ = vault.unlock();
    let target_vault = vault
        .ensure_local_universal_vault()
        .unwrap_or_else(|| vault.clone());
    let _ = target_vault.unlock();

    let already_done = target_vault
        .with_store_background(|store| Ok(store.meta_get(&meta_key)?.as_deref() == Some("1")))
        .unwrap_or(false);
    if already_done {
        return 0;
    }

    let lock = CLOUD_TASK_MIGRATION_LOCK.get_or_init(|| Mutex::new(()));
    let _flight = lock.lock().unwrap_or_else(|e| e.into_inner());

    let already_done_after_lock = target_vault
        .with_store_background(|store| Ok(store.meta_get(&meta_key)?.as_deref() == Some("1")))
        .unwrap_or(false);
    if already_done_after_lock {
        return 0;
    }

    let target_account = if target_vault
        .current_path()
        .file_name()
        .and_then(|n| n.to_str())
        == Some("vault-local.db")
    {
        "local".to_owned()
    } else {
        snapshot.account_id.to_string()
    };

    let mut offset: usize = 0;
    let mut imported: usize = 0;
    const PAGE_LIMIT: usize = 200;
    const MAX_PAGES: usize = 50;

    for _ in 0..MAX_PAGES {
        let resp = match crate::api::execute_encrypted_call(
            &snapshot,
            "center.tasks",
            &json!({
                "view": "all",
                "limit": PAGE_LIMIT,
                "offset": offset,
            }),
        ) {
            Ok(val) => val,
            Err(_) => return imported,
        };
        let Some(page) = resp.get("tasks").and_then(Value::as_array) else {
            break;
        };
        let total = resp
            .get("total")
            .and_then(Value::as_u64)
            .map(|v| v as usize)
            .unwrap_or(offset + page.len());

        for raw_task in page {
            let normalized = normalize_task_payload(raw_task.clone());
            let Some(tid) = normalized
                .get("task_id")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            let exists = load_local_entity(&target_vault, &target_account, "task", tid)
                .ok()
                .flatten()
                .is_some();
            if !exists
                && save_local_entity(&target_vault, &target_account, "task", tid, false, &normalized)
                    .is_ok()
            {
                imported += 1;
            }
        }

        if page.is_empty() {
            break;
        }
        offset = offset.saturating_add(page.len());
        if offset >= total || page.len() < PAGE_LIMIT {
            break;
        }
    }

    let _ = target_vault.with_store_background(|store| store.meta_set(&meta_key, "1"));
    imported
}

#[cfg(not(feature = "commercial-sync"))]
pub fn migrate_cloud_tasks_once_if_needed(
    _client: &Arc<Mutex<MemoryClient>>,
    _vault: &SharedVault,
) -> usize {
    0
}

/// True only when the local SQLCipher vault is currently unlocked AND local
/// sync/memory mode (`sync.enabled == "1"`) is enabled.
pub fn is_local_memory_ready(vault: &SharedVault) -> bool {
    vault
        .with_store_background(|store| Ok(store.meta_get("sync.enabled")?.as_deref() == Some("1")))
        .unwrap_or(false)
}

/// True when the local vault (or machine-universal `vault-local.db`) already has
/// synchronized history or at least one local record (so local reads are authoritative).
pub fn is_local_memory_hydrated(vault: &SharedVault, account_id: &str) -> bool {
    let check_one = |v: &SharedVault, acct: &str| -> bool {
        v.with_store_background(|store| {
            let cursor = store.cursor_get("last_acked_server_seq")?;
            if cursor > 0 {
                return Ok(true);
            }
            if store.meta_get("sync.parity")?.is_some() {
                return Ok(true);
            }
            let rows = store.list_sealed_memory_records(acct, true)?;
            Ok(!rows.is_empty())
        })
        .unwrap_or(false)
    };
    if check_one(vault, account_id) {
        return true;
    }
    if let Some(companion) = vault.companion_local_vault()
        && check_one(&companion, "local")
    {
        return true;
    }
    false
}

fn apply_task_branch_args(task: &mut Value, args: &Value) -> bool {
    let mut changed = false;
    if let Some(rp) = args
        .get("repo_path")
        .or_else(|| args.get("repoPath"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        task["repo_path"] = json!(rp);
        changed = true;
    }
    if let Some(br) = args
        .get("branch")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        task["branch"] = json!(br);
        changed = true;
    }
    if let Some(bb) = args
        .get("base_branch")
        .or_else(|| args.get("baseBranch"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        task["base_branch"] = json!(bb);
        changed = true;
    }
    if let Some(mt) = args
        .get("merge_targets")
        .or_else(|| args.get("mergeTargets"))
        .filter(|v| v.is_array())
    {
        task["merge_targets"] = mt.clone();
        changed = true;
    }
    changed
}

fn maybe_bind_task_branch(vault: &SharedVault, task: &Value, agent: &str) {
    let repo_path = task
        .get("repo_path")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if repo_path.is_empty() {
        return;
    }
    let goal = task
        .get("goal")
        .or_else(|| task.get("title"))
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let task_id = task
        .get("task_id")
        .or_else(|| task.get("id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let branch = task
        .get("branch")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let base_branch = task
        .get("base_branch")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let merge_targets = task.get("merge_targets").filter(|v| v.is_array());
    let mut bind_args = json!({
        "repoPath": repo_path,
        "title": goal,
        "taskId": task_id,
        "sourceAgent": if agent.is_empty() { "mipo" } else { agent },
    });
    if !branch.is_empty() {
        bind_args["branch"] = json!(branch);
    }
    if let Some(mt) = merge_targets.filter(|v| v.as_array().is_some_and(|a| !a.is_empty())) {
        bind_args["mergeTargets"] = mt.clone();
    } else if !base_branch.is_empty() {
        bind_args["mergeTargets"] = json!([base_branch]);
    }
    let _ = crate::dev_radar::bind_branch(vault, &bind_args);
}

fn truncate_chars_clean(raw: &str, max_chars: usize) -> String {
    let trimmed = raw.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_owned();
    }
    let prefix: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
    format!("{}…", prefix.trim_end())
}

fn non_empty_str(v: Option<&Value>) -> &str {
    v.and_then(Value::as_str).map(str::trim).unwrap_or("")
}

fn skill_has_body(skill: &Value) -> bool {
    !non_empty_str(skill.get("body")).is_empty() || !non_empty_str(skill.get("content")).is_empty()
}

fn skill_key_lowercase(skill: &Value) -> Option<String> {
    let s = non_empty_str(skill.get("slug"));
    if !s.is_empty() {
        return Some(s.to_ascii_lowercase());
    }
    let n = non_empty_str(skill.get("name"));
    if !n.is_empty() {
        return Some(n.to_ascii_lowercase());
    }
    None
}

fn hydrate_skill_from_fs(skill: &mut Value, fs_map: &HashMap<String, Value>) {
    // 1. Prefer the skill's explicit local_path on disk if available.
    let local_path = non_empty_str(skill.get("local_path")).to_owned();
    if !local_path.is_empty() {
        let p = std::path::Path::new(&local_path);
        if p.is_file()
            && let Ok(parsed) = crate::skill_files::read_skill(p, false)
            && let Some(obj) = skill.as_object_mut()
        {
            if !skill_has_body(&Value::Object(obj.clone()))
                && let Some(b) = parsed.get("body").cloned()
            {
                obj.insert("body".to_owned(), b.clone());
                obj.insert("content".to_owned(), b);
            }
            if obj
                .get("triggers")
                .and_then(Value::as_array)
                .is_none_or(Vec::is_empty)
                && let Some(tr) = parsed.get("triggers").cloned()
            {
                obj.insert("triggers".to_owned(), tr);
            }
            if let Some(parent) = p.parent()
                && let Ok(dir_parsed) = crate::skill_files::read_skill(parent, true)
                && let Some(files) = dir_parsed.get("files").filter(|f| f.as_array().is_some_and(|a| !a.is_empty()))
            {
                obj.insert("files".to_owned(), files.clone());
            }
        }
    }
    // 2. Fallback to filesystem skill dirs (~/.mipo/skills, ~/.codex/skills, etc.) by slug/name.
    let key = skill_key_lowercase(skill).or_else(|| {
        let name = non_empty_str(skill.get("name"));
        if name.is_empty() {
            None
        } else {
            Some(name.to_ascii_lowercase())
        }
    });
    let matched_fs = key.as_deref().and_then(|k| fs_map.get(k)).or_else(|| {
        let name_low = non_empty_str(skill.get("name")).to_ascii_lowercase();
        if name_low.is_empty() {
            None
        } else {
            fs_map.values().find(|fs_s| {
                non_empty_str(fs_s.get("name")).eq_ignore_ascii_case(&name_low)
                    || non_empty_str(fs_s.get("slug")).eq_ignore_ascii_case(&name_low)
            })
        }
    });
    if let Some(fs_skill) = matched_fs
        && let Some(obj) = skill.as_object_mut()
    {
        if !skill_has_body(&Value::Object(obj.clone()))
            && let Some(body) = fs_skill.get("body").cloned()
        {
            obj.insert("body".to_owned(), body.clone());
            obj.insert("content".to_owned(), body);
        }
        if non_empty_str(obj.get("local_path")).is_empty()
            && let Some(lp) = fs_skill.get("local_path").cloned()
        {
            obj.insert("local_path".to_owned(), lp);
        }
        if obj
            .get("triggers")
            .and_then(Value::as_array)
            .is_none_or(Vec::is_empty)
            && let Some(tr) = fs_skill.get("triggers").cloned()
        {
            obj.insert("triggers".to_owned(), tr);
        }
    }
}

fn build_dynamic_effort_policy(
    title: &str,
    details: &str,
    steps: &[Value],
    task_class: &str,
    anchors: &Value,
) -> Value {
    let step_count = steps.len();
    let anchor_count = anchors.as_array().map(Vec::len).unwrap_or(0);
    let class_lower = task_class.trim().to_ascii_lowercase();
    let hay = format!("{title} {details} {class_lower}").to_ascii_lowercase();

    let high_keywords = [
        "architecture",
        "refactor",
        "migration",
        "migrate",
        "security",
        "deadlock",
        "race condition",
        "concurrency",
        "root cause",
        "crash",
        "kernel",
        "protocol",
        "encrypt",
        "crypt",
        "performance",
        "optimize",
        "cross-platform",
        "multi-file",
        "debug",
        "架构",
        "重构",
        "迁移",
        "安全",
        "死锁",
        "竞态",
        "并发",
        "根因",
        "排查",
        "崩溃",
        "协议",
        "性能",
        "优化",
    ];
    let low_keywords = [
        "typo",
        "rename",
        "format",
        "lint",
        "status",
        "check",
        "list",
        "query",
        "summary",
        "daily",
        "report",
        "comment",
        "readme",
        "translate",
        "i18n",
        "错别字",
        "重命名",
        "格式化",
        "状态",
        "查询",
        "早报",
        "晚报",
        "摘要",
        "翻译",
        "文案",
    ];

    let is_high = matches!(
        class_lower.as_str(),
        "architecture" | "debug" | "refactor" | "security" | "release" | "incident"
    ) || step_count >= 5
        || anchor_count >= 5
        || high_keywords.iter().any(|kw| hay.contains(kw));

    let is_low = !is_high
        && step_count <= 2
        && details.chars().count() <= 160
        && low_keywords.iter().any(|kw| hay.contains(kw));

    let (recommended_effort, subagent_tier) = if is_high {
        ("high", "deep")
    } else if is_low {
        ("low", "fast")
    } else {
        ("medium", "balanced")
    };

    json!({
        "mode": "dynamic",
        "recommended_effort": recommended_effort,
        "subagent_tier": subagent_tier,
        "policy": "Model decides per turn: start at recommended_effort, drop to low for lookups/small edits, escalate to high only for deep debugging/architecture/blockers; never lock static max."
    })
}

fn compact_external_memory_record(rec: &Value, preview_only: bool) -> Value {
    let mut obj = serde_json::Map::new();
    for key in ["id", "kind", "project", "source_agent", "updated_at"] {
        if let Some(v) = rec.get(key)
            && !v.is_null()
        {
            obj.insert(key.to_owned(), v.clone());
        }
    }
    let title = non_empty_str(rec.get("title"));
    if !title.is_empty() {
        obj.insert("title".to_owned(), json!(truncate_chars_clean(title, 100)));
    }
    let summary = non_empty_str(rec.get("summary"));
    let body = non_empty_str(rec.get("body"));
    let summary_cap = if preview_only { 180 } else { 280 };
    if !summary.is_empty() {
        obj.insert("summary".to_owned(), json!(truncate_chars_clean(summary, summary_cap)));
    }
    if preview_only {
        if summary.is_empty() && !body.is_empty() {
            obj.insert("body_preview".to_owned(), json!(truncate_chars_clean(body, 160)));
        }
    } else if (summary.is_empty() || summary.chars().count() < 80) && !body.is_empty() {
        obj.insert("body".to_owned(), json!(truncate_chars_clean(body, 420)));
    }
    if let Some(anchors) = rec.get("anchors").and_then(Value::as_object) {
        let mut compact_anchors = serde_json::Map::new();
        for (k, v) in anchors {
            if let Some(arr) = v.as_array()
                && !arr.is_empty()
            {
                let cap = if preview_only { 4 } else { 8 };
                compact_anchors.insert(k.clone(), Value::Array(arr.iter().take(cap).cloned().collect()));
            }
        }
        if !compact_anchors.is_empty() {
            obj.insert("anchors".to_owned(), Value::Object(compact_anchors));
        }
    }
    Value::Object(obj)
}

fn compact_external_task_summary(task: &Value) -> Value {
    let mut obj = serde_json::Map::new();
    for key in [
        "task_id",
        "project",
        "state",
        "stage",
        "progress_percent",
        "source_agent",
        "owned_by_caller",
        "updated_at",
    ] {
        if let Some(v) = task.get(key)
            && !v.is_null()
        {
            obj.insert(key.to_owned(), v.clone());
        }
    }
    let title = non_empty_str(task.get("title"));
    if !title.is_empty() {
        obj.insert("title".to_owned(), json!(truncate_chars_clean(title, 96)));
    }
    let cur_step = non_empty_str(task.get("current_step"));
    if !cur_step.is_empty() {
        obj.insert("current_step".to_owned(), json!(truncate_chars_clean(cur_step, 90)));
    }
    let blocked = non_empty_str(task.get("blocked_reason"));
    if !blocked.is_empty() {
        obj.insert("blocked_reason".to_owned(), json!(truncate_chars_clean(blocked, 120)));
    }
    if task.get("shared_task_mode").and_then(Value::as_bool) == Some(true) {
        obj.insert("shared_task_mode".to_owned(), json!(true));
    }
    if task.get("auto_paused").and_then(Value::as_bool) == Some(true) {
        obj.insert("auto_paused".to_owned(), json!(true));
        if let Some(status) = task.get("status").and_then(Value::as_str)
            && !status.trim().is_empty()
        {
            obj.insert("status".to_owned(), json!(status));
        }
    }
    if task.get("unfinished_needs_review").and_then(Value::as_bool) == Some(true) {
        obj.insert("unfinished_needs_review".to_owned(), json!(true));
    }
    let summary = non_empty_str(task.get("summary"));
    if !summary.is_empty() {
        obj.insert("summary".to_owned(), json!(truncate_chars_clean(summary, 110)));
    }
    Value::Object(obj)
}

fn compact_skill_summary(skill: &Value) -> Value {
    let mut obj = serde_json::Map::new();
    for key in ["id", "slug", "name", "status", "origin", "source", "local_path", "updated_at"] {
        if let Some(v) = skill.get(key) {
            if v.as_str().is_some_and(|s| s.trim().is_empty()) {
                continue;
            }
            obj.insert(key.to_owned(), v.clone());
        }
    }
    let desc = non_empty_str(skill.get("description"));
    if !desc.is_empty() {
        obj.insert("description".to_owned(), json!(truncate_chars_clean(desc, 220)));
    }
    if let Some(tr) = skill.get("triggers").and_then(Value::as_array)
        && !tr.is_empty()
    {
        obj.insert("triggers".to_owned(), Value::Array(tr.clone()));
    }
    Value::Object(obj)
}

fn sanitize_skill_for_external_get(mut skill: Value) -> Value {
    if let Some(obj) = skill.as_object_mut() {
        if non_empty_str(obj.get("body")).is_empty()
            && let Some(content) = obj.get("content").cloned().filter(|v| !non_empty_str(Some(v)).is_empty())
        {
            obj.insert("body".to_owned(), content);
        }
        if !non_empty_str(obj.get("body")).is_empty() {
            obj.remove("content");
        }
    }
    skill
}

fn extract_context_terms(query: &str, anchors: &Value) -> Vec<String> {
    let mut terms: Vec<String> = Vec::new();
    for seg in query.split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-') {
        let trimmed = seg.trim();
        if trimmed.is_empty() {
            continue;
        }
        let non_ascii: Vec<char> = trimmed.chars().filter(|c| !c.is_ascii()).collect();
        if non_ascii.is_empty() {
            let low = trimmed.to_ascii_lowercase();
            if low.chars().count() >= 2 {
                terms.push(low);
            }
        } else {
            let low = trimmed.to_lowercase();
            if non_ascii.len() <= 4 {
                terms.push(low);
            }
            for win in non_ascii.windows(2) {
                terms.push(format!("{}{}", win[0], win[1]).to_lowercase());
            }
        }
    }
    if let Some(arr) = anchors.as_array() {
        for a in arr {
            if let Some(s) = a.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                terms.push(s.to_lowercase());
            }
        }
    }
    terms.sort();
    terms.dedup();
    terms.truncate(48);
    terms
}

fn normalize_dedup_title(raw: &str) -> String {
    let trimmed = raw.trim().to_lowercase();
    trimmed
        .strip_prefix("experience:")
        .map(str::trim)
        .unwrap_or(trimmed.as_str())
        .to_owned()
}

fn build_task_begin_context(
    vault: &SharedVault,
    account_id: &str,
    project: &str,
    query: &str,
    anchors: &Value,
    exclude_task_id: &str,
) -> Value {
    let proj_trim = project.trim();
    let proj_low = proj_trim.to_ascii_lowercase();
    let terms = extract_context_terms(query, anchors);

    let all_records = local_memory_list_arc(vault, account_id, false).unwrap_or_default();
    let is_active = |rec: &Value| -> bool {
        let deleted = rec.get("deleted").and_then(Value::as_bool) == Some(true)
            || rec.get("deleted_at").is_some_and(|v| !v.is_null());
        let status = rec.get("status").and_then(Value::as_str).unwrap_or("active");
        !deleted && status == "active"
    };
    let matches_proj_or_global = |rec: &Value| -> (bool, bool) {
        let rp = rec.get("project").and_then(Value::as_str).unwrap_or("").trim();
        let exact = !proj_low.is_empty() && rp.eq_ignore_ascii_case(proj_trim);
        let global = rp.is_empty();
        (exact || global || proj_low.is_empty(), exact)
    };

    let mut standing_scored: Vec<(bool, i64, i64, Value)> = Vec::new();
    let mut exp_scored: Vec<(u8, usize, bool, i64, i64, Value)> = Vec::new();
    let mut task_exp_map: std::collections::HashMap<String, (usize, String)> =
        std::collections::HashMap::new();

    for rec in all_records.iter() {
        if !is_active(rec) {
            continue;
        }
        let kind = rec.get("kind").and_then(Value::as_str).unwrap_or("");
        if kind == "experience"
            && let Some(rtid) = rec.get("task_id").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty())
        {
            let e_title = non_empty_str(rec.get("title"));
            let e_text = {
                let s = non_empty_str(rec.get("summary"));
                if !s.is_empty() { s } else { non_empty_str(rec.get("body")) }
            };
            let entry = task_exp_map.entry(rtid.to_owned()).or_insert((0, String::new()));
            entry.0 += 1;
            if entry.1.is_empty() && !e_title.is_empty() {
                entry.1 = truncate_chars_clean(&format!("{e_title}: {e_text}"), 200);
            }
        }
        let (visible, exact_proj) = matches_proj_or_global(rec);
        if !visible {
            continue;
        }
        let importance = rec.get("importance").and_then(Value::as_i64).unwrap_or(5);
        let updated_at = rec.get("updated_at").and_then(Value::as_i64).unwrap_or(0);
        let title = non_empty_str(rec.get("title"));
        let summary_raw = {
            let s = non_empty_str(rec.get("summary"));
            if !s.is_empty() { s } else { non_empty_str(rec.get("body")) }
        };

        if matches!(kind, "preference" | "decision" | "rule" | "project_rule") {
            let mut item = serde_json::Map::new();
            item.insert("id".to_owned(), json!(rec.get("id").and_then(Value::as_str).unwrap_or("")));
            item.insert("kind".to_owned(), json!(kind));
            let rproj = rec.get("project").and_then(Value::as_str).unwrap_or("").trim();
            if !rproj.is_empty() {
                item.insert("project".to_owned(), json!(rproj));
            }
            item.insert("title".to_owned(), json!(title));
            item.insert("summary".to_owned(), json!(truncate_chars_clean(summary_raw, 200)));
            standing_scored.push((
                exact_proj,
                importance,
                updated_at,
                Value::Object(item),
            ));
        } else if matches!(kind, "experience" | "case" | "task") {
            let outcome = rec.get("outcome").and_then(Value::as_str).unwrap_or("");
            if outcome == "REINFORCE"
                || rec.get("verification").and_then(Value::as_str) == Some("superseded")
            {
                continue;
            }
            let hay = format!("{} {} {}", title, summary_raw, rec.get("anchors").unwrap_or(&Value::Null))
                .to_lowercase();
            let hits = terms.iter().filter(|t| hay.contains(t.as_str())).count();
            if hits == 0 && !exact_proj && !terms.is_empty() {
                continue;
            }
            let kind_tier: u8 = match kind {
                "experience" => 2,
                "case" => 1,
                _ => 0,
            };
            let mut item = serde_json::Map::new();
            item.insert("id".to_owned(), json!(rec.get("id").and_then(Value::as_str).unwrap_or("")));
            item.insert("kind".to_owned(), json!(kind));
            let rproj = rec.get("project").and_then(Value::as_str).unwrap_or("").trim();
            if !rproj.is_empty() {
                item.insert("project".to_owned(), json!(rproj));
            }
            if let Some(tid) = rec.get("task_id").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
                item.insert("task_id".to_owned(), json!(tid));
            }
            item.insert("title".to_owned(), json!(title));
            item.insert("summary".to_owned(), json!(truncate_chars_clean(summary_raw, 120)));
            exp_scored.push((
                kind_tier,
                hits,
                exact_proj,
                importance,
                updated_at,
                Value::Object(item),
            ));
        }
    }

    let rules_total = standing_scored.len();
    let mut project_standing: Vec<_> = standing_scored
        .iter()
        .filter(|(exact_proj, _, _, _)| *exact_proj)
        .cloned()
        .collect();
    let mut global_standing: Vec<_> = standing_scored
        .into_iter()
        .filter(|(exact_proj, _, _, _)| !*exact_proj)
        .collect();
    project_standing.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.2.cmp(&a.2)));
    global_standing.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.2.cmp(&a.2)));
    let mut preferences_and_decisions: Vec<Value> = Vec::with_capacity(10);
    let mut seen_rule_ids: std::collections::HashSet<String> = std::collections::HashSet::new();
    // Always surface BOTH project rules (up to 5) AND global standing rules (up to 5) so global rules are never crowded out!
    for (_, _, _, v) in project_standing.into_iter().take(5).chain(global_standing.into_iter().take(5)) {
        let rid = v.get("id").and_then(Value::as_str).unwrap_or("").to_owned();
        if rid.is_empty() || seen_rule_ids.insert(rid) {
            preferences_and_decisions.push(v);
        }
    }

    exp_scored.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| b.1.cmp(&a.1))
            .then_with(|| b.2.cmp(&a.2))
            .then_with(|| b.3.cmp(&a.3))
            .then_with(|| b.4.cmp(&a.4))
    });
    let mut seen_exp_tasks: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut seen_exp_titles: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut experiences: Vec<Value> = Vec::new();
    for (_, _, _, _, _, v) in exp_scored {
        if experiences.len() >= 3 {
            break;
        }
        let norm_t = normalize_dedup_title(v.get("title").and_then(Value::as_str).unwrap_or(""));
        let tid = v.get("task_id").and_then(Value::as_str).unwrap_or("").trim();
        if !tid.is_empty() && !seen_exp_tasks.insert(tid.to_owned()) {
            continue;
        }
        if !norm_t.is_empty() && !seen_exp_titles.insert(norm_t) {
            continue;
        }
        experiences.push(v);
    }

    let skills_all = list_unified_skills(vault, account_id).unwrap_or_default();
    let active_skills: Vec<Value> = skills_all
        .into_iter()
        .filter(|s| s.get("deleted").and_then(Value::as_bool) != Some(true))
        .collect();
    let available_skills_count = active_skills.len();
    let skill_catalog: Vec<String> = active_skills
        .iter()
        .filter_map(|s| {
            let slug = non_empty_str(s.get("slug"));
            let name = non_empty_str(s.get("name"));
            let label = if !slug.is_empty() { slug } else { name };
            if label.is_empty() { None } else { Some(label.to_owned()) }
        })
        .take(15)
        .collect();
    let mut skill_scored: Vec<(usize, bool, Value)> = active_skills
        .into_iter()
        .filter_map(|s| {
            let name = non_empty_str(s.get("name"));
            let slug = non_empty_str(s.get("slug"));
            let desc = non_empty_str(s.get("description"));
            let triggers = s.get("triggers").cloned().unwrap_or_else(|| json!([]));
            let hay = format!("{} {} {} {}", name, slug, desc, triggers).to_lowercase();
            let hits = terms.iter().filter(|t| hay.contains(t.as_str())).count();
            let verified = s.get("status").and_then(Value::as_str) == Some("verified");
            if !terms.is_empty() && hits == 0 {
                return None;
            }
            if terms.is_empty() && !verified {
                return None;
            }
            let item = json!({
                "name": name,
                "slug": if slug.is_empty() { name } else { slug },
                "description": truncate_chars_clean(desc, 90),
                "triggers": triggers,
            });
            Some((hits, verified, item))
        })
        .collect();
    skill_scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    let skill_cap = 5;
    let skills: Vec<Value> = skill_scored.into_iter().take(skill_cap).map(|(_, _, v)| v).collect();

    let extract_changed_files = |t: &Value| -> Vec<String> {
        let mut files: Vec<String> = t
            .get("detail")
            .and_then(|d| d.get("changed_files"))
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        if files.is_empty()
            && let Some(recs) = t.get("records").and_then(Value::as_array)
        {
            for r in recs.iter().rev() {
                if let Some(arr) = r.get("changed_files").and_then(Value::as_array) {
                    for f in arr.iter().filter_map(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
                        let owned = f.to_owned();
                        if !files.contains(&owned) {
                            files.push(owned);
                        }
                    }
                }
                if !files.is_empty() {
                    break;
                }
            }
        }
        files.truncate(8);
        files
    };

    let mut related_tasks_raw: Vec<(usize, bool, i64, Value)> = Vec::new();
    let mut handoffs_raw: Vec<(i64, Value)> = Vec::new();
    if let Ok(tasks) = list_local_tasks(vault, account_id) {
        for t in tasks {
            let tid = t.get("task_id").or_else(|| t.get("id")).and_then(Value::as_str).unwrap_or("");
            if tid.is_empty() || tid == exclude_task_id {
                continue;
            }
            let tp = t.get("project").and_then(Value::as_str).unwrap_or("").trim();
            if !proj_low.is_empty() && !tp.eq_ignore_ascii_case(proj_trim) {
                continue;
            }
            let updated_at = t.get("updated_at").and_then(Value::as_i64).unwrap_or(0);
            let title = t.get("title").or_else(|| t.get("goal")).and_then(Value::as_str).unwrap_or("");
            let state = t.get("state").and_then(Value::as_str).unwrap_or("pending");
            let changed_area = t
                .get("changed_area")
                .or_else(|| t.get("detail").and_then(|d| d.get("changed_area")))
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            let validation_summary = t
                .get("validation_summary")
                .or_else(|| t.get("receipt").and_then(|r| r.get("validation_summary")))
                .or_else(|| t.get("detail").and_then(|d| d.get("validation_summary")))
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            let receipt_primary_summary = t
                .get("receipt")
                .and_then(|r| r.get("primary"))
                .and_then(|p| p.get("summary").or_else(|| p.get("body")))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("");
            let finish_log_summary = t
                .get("records")
                .and_then(Value::as_array)
                .and_then(|arr| arr.last())
                .and_then(|r| r.get("summary"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("");
            let best_summary = if !receipt_primary_summary.is_empty() {
                receipt_primary_summary
            } else if !finish_log_summary.is_empty() && finish_log_summary != "Task finished" {
                finish_log_summary
            } else {
                non_empty_str(t.get("details"))
            };
            let changed_files = extract_changed_files(&t);

            if state == "blocked" || t.get("status").and_then(Value::as_str) == Some("handoff") {
                let reason = non_empty_str(t.get("blocked_reason"));
                handoffs_raw.push((
                    updated_at,
                    json!({
                        "task_id": tid,
                        "title": title,
                        "state": state,
                        "blocked_reason": truncate_chars_clean(reason, 200),
                        "summary": truncate_chars_clean(best_summary, 200),
                    }),
                ));
                continue;
            }

            let is_completed = state == "sedimented"
                || t.get("completion_verified").and_then(Value::as_bool) == Some(true);
            let (exp_count, latest_lesson) = task_exp_map
                .get(tid)
                .cloned()
                .unwrap_or((0, String::new()));
            let hay = format!(
                "{} {} {} {} {}",
                title,
                best_summary,
                changed_area,
                validation_summary,
                changed_files.join(" ")
            )
            .to_ascii_lowercase();
            let hits = terms.iter().filter(|term| hay.contains(term.as_str())).count();
            let mut files_compact = changed_files;
            files_compact.truncate(5);
            let mut rt_obj = serde_json::Map::new();
            rt_obj.insert("task_id".to_owned(), json!(tid));
            rt_obj.insert("title".to_owned(), json!(title));
            rt_obj.insert("state".to_owned(), json!(state));
            if !changed_area.is_empty() {
                rt_obj.insert("changed_area".to_owned(), json!(truncate_chars_clean(changed_area, 120)));
            }
            if !files_compact.is_empty() {
                rt_obj.insert("changed_files".to_owned(), json!(files_compact));
            }
            if !validation_summary.is_empty() {
                rt_obj.insert("validation_summary".to_owned(), json!(truncate_chars_clean(validation_summary, 140)));
            }
            rt_obj.insert("summary".to_owned(), json!(truncate_chars_clean(best_summary, 140)));
            if exp_count > 0 {
                rt_obj.insert("experience_count".to_owned(), json!(exp_count));
            }
            if !latest_lesson.is_empty() && !seen_exp_tasks.contains(tid) {
                rt_obj.insert("latest_lesson".to_owned(), json!(truncate_chars_clean(&latest_lesson, 140)));
            }
            related_tasks_raw.push((
                hits,
                is_completed,
                updated_at,
                Value::Object(rt_obj),
            ));
        }
    }
    related_tasks_raw.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)).then_with(|| b.2.cmp(&a.2)));
    let has_task_hits = related_tasks_raw.iter().any(|(h, _, _, _)| *h > 0);
    let related_tasks: Vec<Value> = if has_task_hits {
        related_tasks_raw
            .into_iter()
            .filter(|(h, _, _, _)| *h > 0)
            .take(2)
            .map(|(_, _, _, v)| v)
            .collect()
    } else {
        related_tasks_raw
            .into_iter()
            .take(2)
            .map(|(_, _, _, v)| v)
            .collect()
    };
    handoffs_raw.sort_by(|a, b| b.0.cmp(&a.0));
    let open_handoffs: Vec<Value> = handoffs_raw.into_iter().take(2).map(|(_, v)| v).collect();

    let mut digest_lines: Vec<String> = Vec::new();
    for exp in experiences.iter().take(3) {
        let kind_tag = exp.get("kind").and_then(Value::as_str).unwrap_or("experience");
        let title = exp.get("title").and_then(Value::as_str).unwrap_or("");
        let summary = exp.get("summary").and_then(Value::as_str).unwrap_or("");
        digest_lines.push(format!(
            "- [{kind_tag}] {}: {}",
            truncate_chars_clean(title, 60),
            truncate_chars_clean(summary, 95)
        ));
    }
    for rt in related_tasks.iter().take(2) {
        let tid = rt.get("task_id").and_then(Value::as_str).unwrap_or("");
        let title = rt.get("title").and_then(Value::as_str).unwrap_or("");
        let lesson = rt.get("latest_lesson").and_then(Value::as_str).unwrap_or("");
        let summary = rt.get("summary").and_then(Value::as_str).unwrap_or("");
        let files: Vec<&str> = rt
            .get("changed_files")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).take(3).collect())
            .unwrap_or_default();
        let mut line = format!(
            "- [task:{}] {}: {}",
            truncate_chars_clean(tid, 16),
            truncate_chars_clean(title, 55),
            truncate_chars_clean(if !lesson.is_empty() { lesson } else { summary }, 90)
        );
        if !files.is_empty() {
            line.push_str(&format!(" [files: {}]", files.join(", ")));
        }
        digest_lines.push(line);
    }
    for h in open_handoffs.iter().take(2) {
        let title = h.get("title").and_then(Value::as_str).unwrap_or("");
        let reason = h.get("blocked_reason").and_then(Value::as_str).unwrap_or("");
        let summary = h.get("summary").and_then(Value::as_str).unwrap_or("");
        digest_lines.push(format!(
            "- [handoff] {}: {}",
            truncate_chars_clean(title, 55),
            truncate_chars_clean(if !reason.is_empty() { reason } else { summary }, 85)
        ));
    }
    let prior_work_digest = if digest_lines.is_empty() {
        String::new()
    } else {
        truncate_chars_clean(&digest_lines.join("\n"), 650)
    };

    json!({
        "preferences_and_decisions": preferences_and_decisions,
        "rules_total": rules_total,
        "experiences": experiences,
        "skills": skills,
        "available_skills_count": available_skills_count,
        "skill_catalog": skill_catalog,
        "open_handoffs": open_handoffs,
        "related_tasks": related_tasks,
        "prior_work_digest": prior_work_digest,
        "skill_hint": "All skills, rules, and memories come from MIPO: call skill.get(name) to read full SKILL.md for any relevant skill in skills/skill_catalog, and memory.recall for deeper rules/memories.",
    })
}

fn extract_anchors_strings(val: Option<&Value>) -> Vec<String> {
    let mut out = Vec::new();
    match val {
        Some(Value::Array(arr)) => {
            for v in arr {
                if let Some(s) = v.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                    out.push(s.to_owned());
                }
            }
        }
        Some(Value::Object(map)) => {
            for arr in map.values().filter_map(Value::as_array) {
                for v in arr {
                    if let Some(s) = v.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                        out.push(s.to_owned());
                    }
                }
            }
        }
        _ => {}
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn validate_local_memory_write(
    hydrated: bool,
    device_id: &str,
    kind: &str,
    project: &str,
    title: &str,
    summary: &str,
    body: &str,
    anchors: &[String],
    source_agent: &str,
) -> Result<crate::memory_intelligence::protocol::CaptureAnalyzeResponse, EngineError> {
    let combined = format!("{title}\n{summary}\n{body}\n{}", anchors.join(" "));
    if crate::memory_intelligence::basic::contains_secret_pattern(&combined) {
        return Err(EngineError::new(
            "MEMORY_SENSITIVE_CONTENT",
            "Memory never keeps passwords, tokens, keys or cookies: remove them and save again",
        ));
    }
    let total_bytes = title.len() + summary.len() + body.len();
    if title.chars().count() > 200
        || summary.chars().count() > 2000
        || body.chars().count() > 60_000
        || total_bytes > 65_536
    {
        return Err(EngineError::new(
            "MEMORY_TOO_LARGE",
            "One memory holds at most 64 KB (title<=200, summary<=2000, body<=60000): keep the essentials",
        ));
    }
    if crate::memory_intelligence::basic::is_raw_log_dump(body) {
        return Err(EngineError::new(
            "MEMORY_LOW_VALUE",
            "This is a raw log: keep the conclusion drawn from it, not the log",
        ));
    }

    let scope = crate::server_config::current_scope_id();
    let router = crate::memory_intelligence::MemoryIntelligenceRouter::from_env(
        &scope,
        device_id,
        !hydrated,
    );
    match router.capture_analyze(&crate::memory_intelligence::protocol::CaptureAnalyzeRequest {
        kind: kind.to_owned(),
        project: project.to_owned(),
        title: title.to_owned(),
        summary: summary.to_owned(),
        body: body.to_owned(),
        anchors: anchors.to_vec(),
        source_agent: source_agent.to_owned(),
    }) {
        Ok((analysis, _)) => {
            if !analysis.accepted {
                let raw_code = analysis
                    .rejection_code
                    .as_deref()
                    .unwrap_or("MEMORY_LOW_VALUE");
                let code = if raw_code == "SECRET_DETECTED" {
                    "MEMORY_SENSITIVE_CONTENT"
                } else {
                    raw_code
                };
                let msg = analysis
                    .warnings
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "Memory rejected by pre-write quality gate".to_owned());
                return Err(EngineError::new(code, msg));
            }
            Ok(analysis)
        }
        Err(_) => Ok(crate::memory_intelligence::protocol::CaptureAnalyzeResponse {
            accepted: true,
            warnings: Vec::new(),
            rejection_code: None,
            suggested_anchors: anchors.to_vec(),
            normalized_fingerprint: String::new(),
            estimated_quality: 0.7,
        }),
    }
}

fn resolve_local_save_verification(
    requested: Option<&str>,
    body: &str,
    analysis: &crate::memory_intelligence::protocol::CaptureAnalyzeResponse,
    trusted_verified: bool,
) -> &'static str {
    let quality_ok = analysis.accepted
        && analysis.warnings.is_empty()
        && analysis.estimated_quality >= 0.65
        && crate::memory_intelligence::basic::weighted_body_length(body) >= 40;
    if trusted_verified && analysis.accepted && crate::memory_intelligence::basic::weighted_body_length(body) >= 24 {
        return "verified";
    }
    match requested.map(str::trim) {
        Some("verified") if quality_ok => "verified",
        _ => "candidate",
    }
}

struct TaskFinishMemoryOutcome {
    primary_record_id: Option<String>,
    experience_ids: Vec<String>,
    auto_distilled_experience: bool,
}

#[allow(clippy::too_many_arguments)]
fn persist_task_finish_memories(
    vault: &SharedVault,
    server: &str,
    account_id: &str,
    device_id: &str,
    hydrated: bool,
    caller: &str,
    task: &Value,
    task_id: &str,
    args: &Value,
    is_blocked: bool,
    is_handoff: bool,
    changed_area: &str,
    validation_summary: &str,
    finish_summary: &str,
    now: i64,
) -> Result<TaskFinishMemoryOutcome, EngineError> {
    let project = task.get("project").and_then(Value::as_str).unwrap_or("").trim();
    let changed_files: Vec<String> = args
        .get("changed_files")
        .or_else(|| task.get("detail").and_then(|d| d.get("changed_files")))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let passed = !is_blocked && !is_handoff;
    let verification = if passed { "verified" } else { "candidate" };
    let mut primary_record_id = None;
    let mut experience_ids = Vec::new();
    let mut auto_distilled_experience = false;

    let save_single = |kind: &str,
                           rec_proj: &str,
                           title: &str,
                           summary: &str,
                           body: &str,
                           anchors_val: Option<&Value>,
                           importance: i64,
                           auto_distilled: bool,
                           strict: bool|
     -> Result<Option<String>, EngineError> {
        let anchors_vec = extract_anchors_strings(anchors_val);
        let analysis = match validate_local_memory_write(
            hydrated,
            device_id,
            kind,
            rec_proj,
            title,
            summary,
            body,
            &anchors_vec,
            caller,
        ) {
            Ok(a) => a,
            Err(e) => {
                if strict {
                    return Err(e);
                }
                return Ok(None);
            }
        };
        let rec_ver = if passed && strict {
            resolve_local_save_verification(Some("verified"), body, &analysis, true)
        } else if passed && auto_distilled {
            resolve_local_save_verification(Some("verified"), body, &analysis, false)
        } else {
            verification
        };
        let id = crate::store::new_uuid();
        let mut record = json!({
            "id": id,
            "kind": kind,
            "project": rec_proj,
            "title": title,
            "summary": summary,
            "body": body,
            "status": "active",
            "verification": rec_ver,
            "source_agent": caller,
            "task_id": task_id,
            "importance": importance,
            "created_at": now,
            "updated_at": now,
        });
        if let Some(av) = anchors_val.filter(|v| v.is_object()) {
            record["anchors"] = av.clone();
        } else if !anchors_vec.is_empty() {
            record["anchors"] = anchors_object_value(&[], &anchors_vec);
        } else if !analysis.suggested_anchors.is_empty() {
            record["anchors"] = anchors_object_value(&[], &analysis.suggested_anchors);
        }
        if auto_distilled {
            record["auto_distilled"] = json!(true);
        }
        let sync_payload = json!({
            "account_id": account_id,
            "device_id": device_id,
            "schema_version": SCHEMA_VERSION,
            "format": "mipo.memory.create.v1",
            "record": record,
            "content": body,
            "source_agent": caller,
        });
        persist_universal_memory_write(
            vault,
            server,
            account_id,
            "create",
            &id,
            Some(body),
            Some(&record),
            Some(caller),
            &sync_payload,
        )?;
        Ok(Some(id))
    };

    let primary_obj = args.get("primary").and_then(Value::as_object);
    let primary_title = primary_obj
        .and_then(|p| p.get("title"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| task.get("title").and_then(Value::as_str).map(str::trim))
        .unwrap_or("Completed task")
        .to_owned();
    let primary_summary = primary_obj
        .and_then(|p| p.get("summary"))
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_owned();
    let primary_body = primary_obj
        .and_then(|p| p.get("body"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(finish_summary)
        .to_owned();
    let primary_proj = primary_obj
        .and_then(|p| p.get("project"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(project)
        .to_owned();
    if let Some(p) = primary_obj {
        let default_kind = if passed { "task" } else { "handoff" };
        let p_kind = p
            .get("kind")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(default_kind);
        let p_imp = p.get("importance").and_then(Value::as_i64).unwrap_or(2);
        let p_anchors = p.get("anchors");
        if !primary_body.is_empty() {
            primary_record_id = save_single(
                p_kind,
                &primary_proj,
                &primary_title,
                &primary_summary,
                &primary_body,
                p_anchors,
                p_imp,
                false,
                true,
            )?;
        }
    }

    if let Some(arr) = args.get("experiences").and_then(Value::as_array) {
        for item in arr.iter().take(20) {
            let e_title = item.get("title").and_then(Value::as_str).map(str::trim).unwrap_or("");
            let e_summary = item.get("summary").and_then(Value::as_str).map(str::trim).unwrap_or("");
            let e_body = item.get("body").and_then(Value::as_str).map(str::trim).unwrap_or("");
            if e_title.is_empty() || e_body.is_empty() {
                continue;
            }
            let e_proj = item
                .get("project")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&primary_proj);
            let e_imp = item.get("importance").and_then(Value::as_i64).unwrap_or(4);
            if let Some(eid) = save_single(
                "experience",
                e_proj,
                e_title,
                e_summary,
                e_body,
                item.get("anchors"),
                e_imp,
                false,
                true,
            )? {
                experience_ids.push(eid);
            }
        }
    }

    if passed && experience_ids.is_empty() {
        let mut exp_body = primary_body.clone();
        if !changed_area.is_empty() && !exp_body.contains(changed_area) {
            exp_body.push_str(&format!("\nChanged area: {changed_area}"));
        }
        if !changed_files.is_empty() {
            let files_str = changed_files
                .iter()
                .take(8)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ");
            exp_body.push_str(&format!("\nChanged files: {files_str}"));
        }
        if !validation_summary.is_empty() && !exp_body.contains(validation_summary) {
            exp_body.push_str(&format!("\nValidation: {validation_summary}"));
        }
        let exp_body = truncate_chars_clean(&exp_body, 2000);
        if crate::memory_intelligence::basic::weighted_body_length(&exp_body) >= 40 {
            let exp_title = truncate_chars_clean(&format!("Experience: {primary_title}"), 180);
            let exp_summary = if !primary_summary.is_empty() {
                primary_summary
            } else {
                truncate_chars_clean(finish_summary, 280)
            };
            let candidate_norm = crate::memory_intelligence::basic::normalize_text(&format!(
                "{exp_title} {exp_body}"
            ));
            let already_exists = local_memory_list_arc(vault, account_id, false)
                .map(|all| {
                    all.iter().any(|rec| {
                        rec.get("kind").and_then(Value::as_str) == Some("experience")
                            && rec.get("deleted_at").is_none_or(Value::is_null)
                            && crate::memory_intelligence::basic::normalize_text(&format!(
                                "{} {}",
                                rec.get("title").and_then(Value::as_str).unwrap_or(""),
                                rec.get("body").and_then(Value::as_str).unwrap_or("")
                            )) == candidate_norm
                    })
                })
                .unwrap_or(false);
            if !already_exists {
                let mut merged_anchors = primary_obj
                    .map(|p| extract_anchors_strings(p.get("anchors")))
                    .unwrap_or_default();
                for f in changed_files.iter().take(6) {
                    if !merged_anchors.contains(f) {
                        merged_anchors.push(f.clone());
                    }
                }
                let anchors_val = if merged_anchors.is_empty() {
                    None
                } else {
                    Some(anchors_object_value(&changed_files, &merged_anchors))
                };
                if let Some(eid) = save_single(
                    "experience",
                    &primary_proj,
                    &exp_title,
                    &exp_summary,
                    &exp_body,
                    anchors_val.as_ref(),
                    3,
                    true,
                    false,
                )? {
                    experience_ids.push(eid);
                    auto_distilled_experience = true;
                }
            }
        }
    }

    Ok(TaskFinishMemoryOutcome {
        primary_record_id,
        experience_ids,
        auto_distilled_experience,
    })
}

/// Execute a core `memory.*` (or `center.restore`) tool against the local
/// encrypted SQLCipher vault.
///
/// Returns `Ok(Some(value))` when handled locally, or `Ok(None)` when the
/// caller should transparently fall back to cloud memory.
#[allow(clippy::too_many_arguments)]
pub fn execute_local_memory_tool(
    vault: &SharedVault,
    server: &str,
    account_id: &str,
    device_id: &str,
    agent: &str,
    tool: &str,
    args: &Value,
    allow_unhydrated_read: bool,
) -> Result<Option<Value>, EngineError> {
    if is_local_only_task_tool(tool)
        || (allow_unhydrated_read
            && (is_machine_local_tool(tool)
                || matches!(tool, "center.agents" | "center.mcp_connections")))
    {
        // Core local workspace modules (AI Memory, Tasks, Skills, Local Agents) always run
        // locally in encrypted `vault-local.db` when explicitly invoked from local host RPCs
        // (after workspace lock checks), without re-unlocking an explicitly locked vault on
        // relayed/opt-in calls (`allow_unhydrated_read == false`).
        let _ = vault.unlock();
        if let Some(universal) = vault.ensure_local_universal_vault() {
            let _ = universal.unlock();
        }
    } else if !is_local_memory_ready(vault) {
        return Ok(None);
    }
    let hydrated = allow_unhydrated_read || is_local_memory_hydrated(vault, account_id);
    let external_caller = !agent.trim().is_empty() && canonical_agent_key(agent) != "mipo";
    match tool {
        "memory.list" => {
            if !hydrated {
                return Ok(None);
            }
            let want_deleted = args.get("deleted").and_then(Value::as_bool).unwrap_or(false);
            let all = local_memory_list_arc(vault, account_id, want_deleted).map_err(to_engine_error)?;
            let skills_opt = if args.get("has_relations").and_then(Value::as_bool).is_some() {
                list_local_entities(vault, account_id, "skill").ok()
            } else {
                None
            };
            let filtered = filter_records_refs(&all, args, skills_opt.as_deref());
            let total = filtered.len();
            let offset = args.get("offset").and_then(Value::as_u64).unwrap_or(0) as usize;
            let default_limit = if external_caller { 15 } else { 50 };
            let max_limit = if external_caller { 40 } else { 200 };
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(default_limit)
                .clamp(1, max_limit) as usize;
            if external_caller {
                let page: Vec<Value> = filtered
                    .into_iter()
                    .skip(offset)
                    .take(limit)
                    .map(|rec| compact_external_memory_record(rec, true))
                    .collect();
                Ok(Some(json!({
                    "records": page,
                    "total": total,
                    "hint": "Call memory.get(id) for full body.",
                    "source": "local",
                })))
            } else {
                let page: Vec<Value> = filtered.into_iter().skip(offset).take(limit).cloned().collect();
                Ok(Some(json!({
                    "records": page,
                    "total": total,
                    "source": "local",
                })))
            }
        }
        "memory.get" => {
            let id = args
                .get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| EngineError::new("INVALID_INPUT", "id is required"))?;
            match local_memory_get(vault, account_id, id).map_err(to_engine_error)? {
                Some(rec) => {
                    let history = crate::memory_intelligence::governance::history_entries_for_record(
                        vault, account_id, id,
                    );
                    Ok(Some(json!({
                        "record": rec,
                        "history": history,
                        "source": "local",
                    })))
                }
                None if !allow_unhydrated_read => Ok(None),
                None => Err(EngineError::new("NOT_FOUND", "Memory record not found in local vault")),
            }
        }
        "memory.search" => {
            if !hydrated {
                return Ok(None);
            }
            let query = args.get("query").and_then(Value::as_str).unwrap_or("");
            let default_limit = if external_caller { 10 } else { 50 };
            let max_limit = if external_caller { 30 } else { 200 };
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(default_limit)
                .clamp(1, max_limit) as usize;
            let want_deleted = args.get("deleted").and_then(Value::as_bool).unwrap_or(false);
            let matches: Vec<Value> = if want_deleted {
                let needle = query.trim().to_ascii_lowercase();
                let all_deleted = local_memory_list_arc(vault, account_id, true).map_err(to_engine_error)?;
                all_deleted
                    .iter()
                    .filter(|rec| {
                        if needle.is_empty() {
                            return true;
                        }
                        let hay = format!(
                            "{} {} {} {}",
                            rec.get("title").and_then(Value::as_str).unwrap_or(""),
                            rec.get("summary").and_then(Value::as_str).unwrap_or(""),
                            rec.get("body").and_then(Value::as_str).unwrap_or(""),
                            rec.get("project").and_then(Value::as_str).unwrap_or(""),
                        )
                        .to_ascii_lowercase();
                        hay.contains(&needle)
                    })
                    .cloned()
                    .collect()
            } else {
                local_memory_search(vault, account_id, query, 200).map_err(to_engine_error)?
            };
            let skills_opt = if args.get("has_relations").and_then(Value::as_bool).is_some() {
                list_local_entities(vault, account_id, "skill").ok()
            } else {
                None
            };
            let filtered = filter_records_refs(&matches, args, skills_opt.as_deref());
            let total = filtered.len();
            if external_caller {
                let page: Vec<Value> = filtered
                    .into_iter()
                    .take(limit)
                    .map(|rec| compact_external_memory_record(rec, true))
                    .collect();
                Ok(Some(json!({
                    "results": page,
                    "total": total,
                    "hint": "Call memory.get(id) for full body.",
                    "source": "local",
                })))
            } else {
                let page: Vec<Value> = filtered.into_iter().take(limit).cloned().collect();
                Ok(Some(json!({
                    "results": page,
                    "total": total,
                    "source": "local",
                })))
            }
        }
        "memory.recall" => {
            if !hydrated {
                return Ok(None);
            }
            let query = args.get("query").and_then(Value::as_str).unwrap_or("");
            let default_top_k = if external_caller { 6 } else { 10 };
            let max_top_k = if external_caller { 15 } else { 20 };
            let top_k = args
                .get("top_k")
                .or_else(|| args.get("limit"))
                .and_then(Value::as_u64)
                .unwrap_or(default_top_k)
                .clamp(1, max_top_k) as usize;
            let anchors_vec: Vec<String> = args
                .get("anchors")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(|s| s.trim().to_owned())
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            let req_project = args.get("project").and_then(Value::as_str).unwrap_or("").trim();
            let req_task_kind = args.get("task_kind").and_then(Value::as_str).unwrap_or("").trim();
            let mut matches = local_memory_search(vault, account_id, query, 200).map_err(to_engine_error)?;
            // Mirror backend `recall.rs` fallback: supplement by project/task_kind/anchors
            // when pure text query alone has fewer than `top_k * 2` candidates.
            if matches.len() < top_k * 2
                && (!req_project.is_empty() || !req_task_kind.is_empty() || !anchors_vec.is_empty())
                && let Ok(all) = local_memory_list_arc(vault, account_id, false)
            {
                let mut seen: std::collections::HashSet<String> = matches
                    .iter()
                    .filter_map(|r| r.get("id").and_then(Value::as_str).map(ToOwned::to_owned))
                    .collect();
                for rec in all.iter() {
                    if matches.len() >= 200 {
                        break;
                    }
                    let id = rec.get("id").and_then(Value::as_str).unwrap_or("");
                    if id.is_empty() || seen.contains(id) {
                        continue;
                    }
                    let proj = rec.get("project").and_then(Value::as_str).unwrap_or("");
                    let tkind = rec.get("task_kind").and_then(Value::as_str).unwrap_or("");
                    let proj_hit = !req_project.is_empty() && (proj == req_project || proj.is_empty() || proj == "global");
                    let kind_hit = !req_task_kind.is_empty() && tkind == req_task_kind;
                    let anc_hit = !anchors_vec.is_empty()
                        && rec
                            .get("anchors")
                            .and_then(Value::as_array)
                            .is_some_and(|arr| {
                                arr.iter().filter_map(Value::as_str).any(|a| {
                                    anchors_vec.iter().any(|want| want.eq_ignore_ascii_case(a))
                                })
                            });
                    if proj_hit || kind_hit || anc_hit {
                        seen.insert(id.to_owned());
                        matches.push(rec.clone());
                    }
                }
            }
            // Day-1 historical recall: surface completed prior tasks even if they finished with 0 experiences.
            let mut filtered = filter_records_refs(&matches, args, None);
            let existing_task_ids: std::collections::HashSet<String> = matches
                .iter()
                .filter_map(|r| {
                    let kind = r.get("kind").and_then(Value::as_str).unwrap_or("");
                    if matches!(kind, "experience" | "task" | "case") {
                        r.get("task_id")
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(ToOwned::to_owned)
                    } else {
                        None
                    }
                })
                .collect();
            let mut virtual_task_records: Vec<Value> = Vec::new();
            let want_task_kind = args
                .get("kind")
                .and_then(Value::as_str)
                .map(|k| k == "task")
                .unwrap_or(true);
            if want_task_kind
                && matches.len() < 200
                && let Ok(all_tasks) = list_local_tasks(vault, account_id)
            {
                let q_low = query.trim().to_ascii_lowercase();
                let q_words: Vec<&str> = q_low.split_whitespace().filter(|w| w.chars().count() >= 2).collect();
                for t in all_tasks {
                    if matches.len() + virtual_task_records.len() >= 200 {
                        break;
                    }
                    let tid = t.get("task_id").or_else(|| t.get("id")).and_then(Value::as_str).unwrap_or("").trim();
                    if tid.is_empty() || existing_task_ids.contains(tid) {
                        continue;
                    }
                    let state = t.get("state").and_then(Value::as_str).unwrap_or("");
                    let completed = state == "sedimented"
                        || t.get("completion_verified").and_then(Value::as_bool) == Some(true)
                        || t.get("receipt").and_then(|r| r.get("result")).and_then(Value::as_str) == Some("passed");
                    if !completed {
                        continue;
                    }
                    let t_proj = t.get("project").and_then(Value::as_str).unwrap_or("").trim();
                    if !req_project.is_empty() && !t_proj.eq_ignore_ascii_case(req_project) && !t_proj.is_empty() {
                        continue;
                    }
                    let t_title = t.get("title").or_else(|| t.get("goal")).and_then(Value::as_str).unwrap_or("").trim();
                    let t_details = t.get("details").and_then(Value::as_str).unwrap_or("").trim();
                    let t_area = t.get("changed_area").or_else(|| t.get("detail").and_then(|d| d.get("changed_area"))).and_then(Value::as_str).unwrap_or("").trim();
                    let t_val = t.get("validation_summary").or_else(|| t.get("receipt").and_then(|r| r.get("validation_summary"))).and_then(Value::as_str).unwrap_or("").trim();
                    let t_primary = t
                        .get("receipt")
                        .and_then(|r| r.get("primary"))
                        .and_then(|p| p.get("summary").or_else(|| p.get("body")))
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim();
                    let t_files: Vec<String> = t
                        .get("detail")
                        .and_then(|d| d.get("changed_files"))
                        .and_then(Value::as_array)
                        .map(|a| a.iter().filter_map(Value::as_str).map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).take(8).collect())
                        .unwrap_or_default();
                    let body = [
                        if !t_primary.is_empty() { t_primary } else { t_details },
                        if !t_area.is_empty() { t_area } else { "" },
                        if !t_val.is_empty() { t_val } else { "" },
                    ]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" | ");
                    let hay = format!("{t_title} {body} {}", t_files.join(" ")).to_ascii_lowercase();
                    let term_hit = q_words.is_empty() || q_words.iter().any(|w| hay.contains(w));
                    let anc_hit = !anchors_vec.is_empty()
                        && anchors_vec.iter().any(|a| hay.contains(&a.to_ascii_lowercase()));
                    let proj_only_hit = q_words.is_empty() && !req_project.is_empty() && t_proj.eq_ignore_ascii_case(req_project);
                    if !(term_hit || anc_hit || proj_only_hit) {
                        continue;
                    }
                    let summary = if !t_primary.is_empty() { t_primary } else { t_details };
                    let updated_at = t.get("updated_at").and_then(Value::as_i64).unwrap_or(0);
                    virtual_task_records.push(json!({
                        "id": format!("task:{tid}"),
                        "kind": "task",
                        "task_id": tid,
                        "project": t_proj,
                        "title": t_title,
                        "summary": truncate_chars_clean(summary, 280),
                        "body": truncate_chars_clean(&body, 1200),
                        "anchors": t_files,
                        "status": "active",
                        "verification": "verified",
                        "importance": 2,
                        "source_agent": t.get("source_agent").and_then(Value::as_str).unwrap_or("mipo"),
                        "updated_at": updated_at,
                    }));
                }
            }
            if !virtual_task_records.is_empty() {
                for vt in &virtual_task_records {
                    filtered.push(vt);
                }
            }
            let candidates: Vec<crate::memory_intelligence::protocol::MemorySlice> = filtered
                .iter()
                .map(|rec| crate::memory_intelligence::protocol::MemorySlice::from_record(rec, 2000))
                .collect();
            let default_budget = if external_caller { 1500 } else { 0 };
            let token_budget = args
                .get("token_budget")
                .or_else(|| args.get("tokenBudget"))
                .and_then(Value::as_u64)
                .unwrap_or(default_budget)
                .clamp(0, 64_000) as usize;
            let scope = crate::server_config::current_scope_id();
            let router = crate::memory_intelligence::MemoryIntelligenceRouter::from_env(
                &scope,
                device_id,
                !hydrated,
            );
            let t_recall = std::time::Instant::now();
            let (ordered_refs, telemetry_opt, budget_truncated_count): (Vec<&Value>, Option<Value>, usize) = match router.rank_recall(
                &crate::memory_intelligence::protocol::RankRecallRequest {
                    query: query.to_owned(),
                    project: req_project.to_owned(),
                    task_kind: req_task_kind.to_owned(),
                    agent: agent.to_owned(),
                    anchors: anchors_vec,
                    top_k,
                    token_budget,
                    candidates,
                },
            ) {
                Ok((ranked_res, meta)) => {
                    let latency_ms = t_recall.elapsed().as_secs_f64() * 1000.0;
                    let by_id: HashMap<&str, &Value> = filtered
                        .iter()
                        .filter_map(|rec| rec.get("id").and_then(Value::as_str).map(|id| (id, *rec)))
                        .collect();
                    let mut out = Vec::with_capacity(ranked_res.ranked.len().min(top_k));
                    let mut top_preview = Vec::new();
                    for item in &ranked_res.ranked {
                        if let Some(rec) = by_id.get(item.memory_id.as_str()) {
                            out.push(*rec);
                            if top_preview.len() < 5 {
                                top_preview.push(json!({
                                    "memory_id": item.memory_id,
                                    "title": rec.get("title").and_then(Value::as_str).unwrap_or(""),
                                    "score": item.score,
                                    "confidence_band": item.confidence_band,
                                    "explanation": item.explanation,
                                }));
                            }
                        }
                    }
                    let btrunc = ranked_res.budget_truncated;
                    let entry = json!({
                        "recall_id": format!("rec_{}", &crate::store::new_uuid()[..12]),
                        "timestamp": now_ms(),
                        "query": query,
                        "project": req_project,
                        "agent": agent,
                        "provider_id": meta.provider_id,
                        "tier": meta.tier,
                        "result_count": out.len(),
                        "filtered_count": ranked_res.filtered_out.len(),
                        "total_tokens": ranked_res.total_tokens,
                        "budget_truncated": btrunc,
                        "latency_ms": latency_ms,
                        "top_results": top_preview,
                    });
                    if out.is_empty() && !filtered.is_empty() {
                        (filtered.into_iter().take(top_k).collect(), Some(entry), btrunc)
                    } else {
                        (out, Some(entry), btrunc)
                    }
                }
                Err(_) => (filtered.into_iter().take(top_k).collect(), None, 0),
            };
            if let Some(telem) = telemetry_opt {
                crate::memory_intelligence::record_recall_telemetry(vault, account_id, telem);
            }
            let _ = crate::plugin_harness::fire_hook(
                "memory.after_recall",
                &json!({ "query": query, "project": req_project, "result_count": ordered_refs.len() }),
            );
            let mut deduped_refs: Vec<&Value> = Vec::with_capacity(ordered_refs.len().min(top_k));
            let mut seen_recall_tasks: std::collections::HashSet<String> = std::collections::HashSet::new();
            let mut seen_recall_titles: std::collections::HashSet<String> = std::collections::HashSet::new();
            for rec in ordered_refs {
                if deduped_refs.len() >= top_k {
                    break;
                }
                let kind = rec.get("kind").and_then(Value::as_str).unwrap_or("");
                let raw_tid = rec
                    .get("task_id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .or_else(|| {
                        rec.get("id")
                            .and_then(Value::as_str)
                            .and_then(|id| id.strip_prefix("task:"))
                    })
                    .unwrap_or("");
                let norm_title = normalize_dedup_title(
                    rec.get("title").and_then(Value::as_str).unwrap_or(""),
                );
                if !raw_tid.is_empty() && seen_recall_tasks.contains(raw_tid) && kind == "task" {
                    continue;
                }
                if !norm_title.is_empty() && seen_recall_titles.contains(&norm_title) {
                    continue;
                }
                if !raw_tid.is_empty() {
                    seen_recall_tasks.insert(raw_tid.to_owned());
                }
                if !norm_title.is_empty() {
                    seen_recall_titles.insert(norm_title);
                }
                deduped_refs.push(rec);
            }
            let page: Vec<Value> = if external_caller {
                deduped_refs
                    .into_iter()
                    .map(|rec| compact_external_memory_record(rec, false))
                    .collect()
            } else {
                deduped_refs.into_iter().cloned().collect()
            };
            let mut resp = json!({
                "records": page,
                "source": "local",
            });
            if external_caller {
                // Universally deliver active standing rules (project + global) and skill catalog
                // on memory.recall too, so even read-only callers never miss MIPO rules & skills!
                if let Ok(all_mem) = local_memory_list_arc(vault, account_id, false) {
                    let req_proj_low = req_project.to_ascii_lowercase();
                    let mut proj_rules: Vec<(i64, i64, Value)> = Vec::new();
                    let mut glob_rules: Vec<(i64, i64, Value)> = Vec::new();
                    for rec in all_mem.iter() {
                        let kind = rec.get("kind").and_then(Value::as_str).unwrap_or("");
                        if !matches!(kind, "preference" | "decision" | "rule" | "project_rule") {
                            continue;
                        }
                        let rp = rec.get("project").and_then(Value::as_str).unwrap_or("").trim();
                        let is_global = rp.is_empty() || rp.eq_ignore_ascii_case("global");
                        let is_proj = !req_proj_low.is_empty() && rp.eq_ignore_ascii_case(&req_proj_low);
                        if !is_global && !is_proj {
                            continue;
                        }
                        let imp = rec.get("importance").and_then(Value::as_i64).unwrap_or(5);
                        let upd = rec.get("updated_at").and_then(Value::as_i64).unwrap_or(0);
                        let summary_src = non_empty_str(rec.get("summary"));
                        let body_src = non_empty_str(rec.get("body"));
                        let item = json!({
                            "id": rec.get("id").and_then(Value::as_str).unwrap_or(""),
                            "kind": kind,
                            "project": rp,
                            "title": non_empty_str(rec.get("title")),
                            "summary": truncate_chars_clean(if !summary_src.is_empty() { summary_src } else { body_src }, 180),
                        });
                        if is_proj {
                            proj_rules.push((imp, upd, item));
                        } else {
                            glob_rules.push((imp, upd, item));
                        }
                    }
                    proj_rules.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
                    glob_rules.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
                    let standing: Vec<Value> = proj_rules
                        .into_iter()
                        .take(4)
                        .chain(glob_rules.into_iter().take(4))
                        .map(|(_, _, v)| v)
                        .collect();
                    if !standing.is_empty() {
                        resp["standing_rules"] = json!(standing);
                    }
                }
                if let Ok(all_skills) = list_unified_skills(vault, account_id) {
                    let catalog: Vec<String> = all_skills
                        .iter()
                        .filter(|s| s.get("deleted").and_then(Value::as_bool) != Some(true))
                        .filter_map(|s| {
                            let slug = non_empty_str(s.get("slug"));
                            let name = non_empty_str(s.get("name"));
                            let label = if !slug.is_empty() { slug } else { name };
                            if label.is_empty() { None } else { Some(label.to_owned()) }
                        })
                        .take(15)
                        .collect();
                    if !catalog.is_empty() {
                        resp["skill_catalog"] = json!(catalog);
                    }
                }
            }
            if budget_truncated_count > 0 {
                resp["budget_truncated"] = json!(true);
            }
            Ok(Some(resp))
        }
        "memory.projects" => {
            if !hydrated {
                return Ok(None);
            }
            let all = local_memory_list_arc(vault, account_id, false).map_err(to_engine_error)?;
            let mut counts: BTreeMap<String, usize> = BTreeMap::new();
            for rec in all.iter() {
                let proj = rec
                    .get("project")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                *counts.entry(proj).or_insert(0) += 1;
            }
            let projects: Vec<Value> = counts
                .into_iter()
                .map(|(project, count)| json!({"project": project, "count": count}))
                .collect();
            Ok(Some(json!({
                "projects": projects,
                "source": "local",
            })))
        }
        "center.overview" => {
            if !hydrated {
                return Ok(None);
            }
            let all = local_memory_list_arc(vault, account_id, false).map_err(to_engine_error)?;
            let tasks = list_local_tasks(vault, account_id).unwrap_or_default();
            let skills = list_local_entities(vault, account_id, "skill").unwrap_or_default();
            Ok(Some(build_local_overview(&all, &tasks, &skills)))
        }
        "center.trash" => {
            if !hydrated {
                return Ok(None);
            }
            let all = local_memory_list_arc(vault, account_id, true).map_err(to_engine_error)?;
            let trashed: Vec<&Value> = all
                .iter()
                .filter(|r| r.get("deleted").and_then(Value::as_bool) == Some(true) || r.get("deleted_at").and_then(Value::as_i64).is_some())
                .collect();
            let total = trashed.len();
            let offset = args.get("offset").and_then(Value::as_u64).unwrap_or(0) as usize;
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(50).clamp(1, 200) as usize;
            let page: Vec<Value> = trashed.into_iter().skip(offset).take(limit).cloned().collect();
            Ok(Some(json!({
                "records": page,
                "total": total,
                "source": "local",
            })))
        }
        "center.day" => {
            if !hydrated {
                return Ok(None);
            }
            let from = args.get("from").and_then(Value::as_i64).unwrap_or(0);
            let to = args.get("to").and_then(Value::as_i64).unwrap_or_else(now_ms);
            let all = local_memory_list_arc(vault, account_id, false).map_err(to_engine_error)?;
            let mut items = Vec::new();
            for rec in all.iter() {
                let updated = rec.get("updated_at").and_then(Value::as_i64).unwrap_or(0);
                let created = rec.get("created_at").and_then(Value::as_i64).unwrap_or(updated);
                if (created >= from && created < to) || (updated >= from && updated < to) {
                    items.push(json!({
                        "id": rec.get("id").and_then(Value::as_str).unwrap_or(""),
                        "title": rec.get("title").and_then(Value::as_str).unwrap_or(""),
                        "summary": rec.get("summary").and_then(Value::as_str).unwrap_or(""),
                        "kind": rec.get("kind").and_then(Value::as_str).unwrap_or("fact"),
                        "project": rec.get("project").and_then(Value::as_str).unwrap_or(""),
                        "source_agent": rec.get("source_agent").and_then(Value::as_str).unwrap_or(""),
                        "created": created >= from && created < to,
                        "updated_at": updated,
                    }));
                }
            }
            items.sort_by(|a, b| {
                b["updated_at"].as_i64().unwrap_or(0).cmp(&a["updated_at"].as_i64().unwrap_or(0))
            });
            items.truncate(200);
            let tasks: Vec<Value> = list_local_tasks(vault, account_id)
                .unwrap_or_default()
                .into_iter()
                .filter(|t| {
                    let updated = t.get("updated_at").and_then(Value::as_i64).unwrap_or(0);
                    let created = t.get("created_at").and_then(Value::as_i64).unwrap_or(updated);
                    (created >= from && created < to) || (updated >= from && updated < to)
                })
                .take(100)
                .collect();
            let skills: Vec<Value> = list_local_entities(vault, account_id, "skill")
                .unwrap_or_default()
                .into_iter()
                .filter(|s| {
                    let updated = s.get("updated_at").and_then(Value::as_i64).unwrap_or(0);
                    let created = s.get("created_at").and_then(Value::as_i64).unwrap_or(updated);
                    (created >= from && created < to) || (updated >= from && updated < to)
                })
                .take(100)
                .collect();
            Ok(Some(json!({
                "tasks": tasks,
                "records": items,
                "skills": skills,
                "source": "local",
            })))
        }
        "center.active_days" => {
            if !hydrated {
                return Ok(None);
            }
            let from = args.get("from").and_then(Value::as_i64).unwrap_or(0);
            let to = args.get("to").and_then(Value::as_i64).unwrap_or_else(now_ms);
            let offset_min = args.get("offset_minutes").and_then(Value::as_i64).unwrap_or(0);
            let all = local_memory_list_arc(vault, account_id, false).map_err(to_engine_error)?;
            let mut counts: BTreeMap<String, i64> = BTreeMap::new();
            for rec in all.iter() {
                let updated = rec.get("updated_at").and_then(Value::as_i64).unwrap_or(0);
                let created = rec.get("created_at").and_then(Value::as_i64).unwrap_or(updated);
                for ts in [created, updated] {
                    if ts >= from && ts < to {
                        let key = format_local_day(ts, offset_min);
                        *counts.entry(key).or_insert(0) += 1;
                        if created == updated {
                            break;
                        }
                    }
                }
            }
            let days: Vec<Value> = counts
                .into_iter()
                .map(|(day, count)| json!({"day": day, "count": count}))
                .collect();
            Ok(Some(json!({
                "days": days,
                "source": "local",
            })))
        }
        "memory.reinforce" => {
            let id = args
                .get("id")
                .or_else(|| args.get("target"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| EngineError::new("INVALID_INPUT", "id is required"))?;
            let existing = local_memory_get(vault, account_id, id).map_err(to_engine_error)?;
            let Some(mut record) = existing else {
                if !allow_unhydrated_read {
                    return Ok(None);
                }
                return Err(EngineError::new("NOT_FOUND", "Memory record not found in local vault"));
            };
            let next_reinforced = record.get("reinforced").and_then(Value::as_i64).unwrap_or(0) + 1;
            record["reinforced"] = json!(next_reinforced);
            record["updated_at"] = json!(now_ms());
            let body_str = record.get("body").and_then(Value::as_str).unwrap_or("").to_owned();
            let source_agent = record
                .get("source_agent")
                .and_then(Value::as_str)
                .unwrap_or(if agent.is_empty() { "mipo" } else { agent })
                .to_owned();
            let sync_payload = json!({
                "account_id": account_id,
                "device_id": device_id,
                "schema_version": SCHEMA_VERSION,
                "format": "mipo.memory.reinforce.v1",
                "record": record,
                "content": body_str,
                "source_agent": source_agent,
            });
            let queued = persist_universal_memory_write(
                vault,
                server,
                account_id,
                "reinforce",
                id,
                Some(&body_str),
                Some(&record),
                Some(&source_agent),
                &sync_payload,
            )?;
            Ok(Some(json!({
                "result": "reinforced",
                "record": record,
                "source": "local",
                "queued": queued["queued"],
                "event_id": queued["event_id"],
            })))
        }
        "memory.save" => {
            let title = args
                .get("title")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| EngineError::new("INVALID_INPUT", "title is required"))?;
            let body = args
                .get("body")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| EngineError::new("INVALID_INPUT", "body is required"))?;
            let kind = args.get("kind").and_then(Value::as_str).unwrap_or("fact");
            let project = args.get("project").and_then(Value::as_str).unwrap_or("");
            let summary = args.get("summary").and_then(Value::as_str).unwrap_or("");
            let source_agent = args
                .get("source_agent")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(if agent.is_empty() { "mipo" } else { agent });
            let anchors_vec = extract_anchors_strings(args.get("anchors"));
            let analysis = validate_local_memory_write(
                hydrated,
                device_id,
                kind,
                project,
                title,
                summary,
                body,
                &anchors_vec,
                source_agent,
            )?;
            let verification = resolve_local_save_verification(
                args.get("verification").and_then(Value::as_str),
                body,
                &analysis,
                false,
            );
            let id = args
                .get("id")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(str::to_owned)
                .unwrap_or_else(crate::store::new_uuid);
            let now = now_ms();
            let mut record = json!({
                "id": id,
                "kind": kind,
                "project": project,
                "title": title,
                "summary": summary,
                "body": body,
                "status": "active",
                "verification": verification,
                "source_agent": source_agent,
                "created_at": now,
                "updated_at": now,
            });
            for extra in ["anchors", "applies_when", "does_not_apply_when", "importance", "confidence", "task_kind"] {
                if let Some(v) = args.get(extra) {
                    record[extra] = v.clone();
                }
            }
            if args.get("anchors").is_none() && !analysis.suggested_anchors.is_empty() {
                record["anchors"] = anchors_object_value(&[], &analysis.suggested_anchors);
            }
            let added_tags = crate::plugin_harness::fire_hook("memory.before_save", &record);
            if !added_tags.is_empty() {
                let mut existing_anchors: Vec<Value> = record
                    .get("anchors")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                for tag in added_tags {
                    let tv = Value::String(tag);
                    if !existing_anchors.contains(&tv) {
                        existing_anchors.push(tv);
                    }
                }
                record["anchors"] = Value::Array(existing_anchors);
            }
            let sync_payload = json!({
                "account_id": account_id,
                "device_id": device_id,
                "schema_version": SCHEMA_VERSION,
                "format": "mipo.memory.create.v1",
                "record": record,
                "content": body,
                "source_agent": source_agent,
            });
            let queued = persist_universal_memory_write(
                vault,
                server,
                account_id,
                "create",
                &id,
                Some(body),
                Some(&record),
                Some(source_agent),
                &sync_payload,
            )?;
            let scope = crate::server_config::current_scope_id();
            let proposals_created = crate::memory_intelligence::run_save_intelligence_hooks(
                vault,
                &record,
                &scope,
                device_id,
                !hydrated,
                account_id,
            );
            let _ = crate::plugin_harness::fire_hook("memory.after_save", &record);
            let mut reply = json!({
                "result": "created",
                "record": record,
                "capture_analysis": {
                    "accepted": analysis.accepted,
                    "estimated_quality": analysis.estimated_quality,
                    "warnings": analysis.warnings,
                },
                "source": "local",
                "queued": queued["queued"],
                "event_id": queued["event_id"],
            });
            if proposals_created > 0 {
                reply["intel_proposals_created"] = json!(proposals_created);
            }
            Ok(Some(reply))
        }
        "memory.update" | "memory.correct" => {
            let id = args
                .get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| EngineError::new("INVALID_INPUT", "id is required"))?;
            let existing = local_memory_get(vault, account_id, id).map_err(to_engine_error)?;
            let Some(mut record) = existing else {
                if !allow_unhydrated_read {
                    return Ok(None);
                }
                return Err(EngineError::new("NOT_FOUND", "Memory record not found in local vault"));
            };
            for field in ["title", "summary", "body", "kind", "project", "anchors", "importance", "confidence"] {
                if let Some(v) = args.get(field) {
                    record[field] = v.clone();
                }
            }
            let next_title = record.get("title").and_then(Value::as_str).unwrap_or("").to_owned();
            let next_summary = record.get("summary").and_then(Value::as_str).unwrap_or("").to_owned();
            let next_body = record
                .get("body")
                .or_else(|| record.get("content"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let next_kind = record.get("kind").and_then(Value::as_str).unwrap_or("fact").to_owned();
            let next_project = record.get("project").and_then(Value::as_str).unwrap_or("").to_owned();
            let next_anchors = extract_anchors_strings(record.get("anchors"));
            let source_agent = record
                .get("source_agent")
                .and_then(Value::as_str)
                .unwrap_or(if agent.is_empty() { "mipo" } else { agent })
                .to_owned();
            let analysis = validate_local_memory_write(
                hydrated,
                device_id,
                &next_kind,
                &next_project,
                &next_title,
                &next_summary,
                &next_body,
                &next_anchors,
                &source_agent,
            )?;
            let cur_ver = record
                .get("verification")
                .and_then(Value::as_str)
                .unwrap_or("candidate")
                .to_owned();
            let req_ver = args.get("verification").and_then(Value::as_str).unwrap_or(&cur_ver);
            record["verification"] = json!(resolve_local_save_verification(
                Some(req_ver),
                &next_body,
                &analysis,
                cur_ver == "verified" && args.get("verification").is_none() && analysis.estimated_quality >= 0.5,
            ));
            record["updated_at"] = json!(now_ms());
            let body_str = next_body;
            let (op, format) = if tool == "memory.correct" {
                ("correct", "mipo.memory.correct.v1")
            } else {
                ("patch", "mipo.memory.patch.v1")
            };
            let sync_payload = json!({
                "account_id": account_id,
                "device_id": device_id,
                "schema_version": SCHEMA_VERSION,
                "format": format,
                "record": record,
                "content": body_str,
                "source_agent": source_agent,
            });
            let queued = persist_universal_memory_write(
                vault,
                server,
                account_id,
                op,
                id,
                Some(&body_str),
                Some(&record),
                Some(&source_agent),
                &sync_payload,
            )?;
            let mut reply = json!({
                "record": record,
                "capture_analysis": {
                    "accepted": analysis.accepted,
                    "estimated_quality": analysis.estimated_quality,
                    "warnings": analysis.warnings,
                },
                "source": "local",
                "queued": queued["queued"],
                "event_id": queued["event_id"],
            });
            if tool == "memory.correct" {
                reply["result"] = json!("corrected");
            }
            Ok(Some(reply))
        }
        "memory.delete" => {
            let id = args
                .get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| EngineError::new("INVALID_INPUT", "id is required"))?;
            let now = now_ms();
            let mut tomb = local_memory_get(vault, account_id, id)
                .ok()
                .flatten()
                .unwrap_or_else(|| json!({ "id": id }));
            tomb["deleted"] = json!(true);
            tomb["deleted_at"] = json!(now);
            tomb["updated_at"] = json!(now);
            let body_owned = tomb
                .get("body")
                .or_else(|| tomb.get("content"))
                .and_then(Value::as_str)
                .map(ToOwned::to_owned);
            let sync_payload = json!({
                "account_id": account_id,
                "device_id": device_id,
                "schema_version": SCHEMA_VERSION,
                "format": "mipo.memory.delete.v1",
            });
            let queued = persist_universal_memory_write(
                vault,
                server,
                account_id,
                "delete",
                id,
                body_owned.as_deref(),
                Some(&tomb),
                Some(if agent.is_empty() { "mipo" } else { agent }),
                &sync_payload,
            )?;
            Ok(Some(json!({
                "deleted": true,
                "restorable_for_days": 30,
                "source": "local",
                "queued": queued["queued"],
                "event_id": queued["event_id"],
            })))
        }
        "memory.feedback" => {
            if !hydrated {
                return Ok(None);
            }
            let id = args
                .get("memory_id")
                .or_else(|| args.get("id"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| EngineError::new("INVALID_INPUT", "memory_id is required"))?;
            let helpful = args
                .get("helpful")
                .and_then(Value::as_bool)
                .ok_or_else(|| EngineError::new("INVALID_INPUT", "helpful boolean is required"))?;
            let note = args.get("note").and_then(Value::as_str).unwrap_or("");
            let res = crate::memory_intelligence::record_memory_feedback_local(
                vault,
                server,
                account_id,
                device_id,
                id,
                helpful,
                note,
            )?;
            Ok(Some(res))
        }
        "center.restore" => {
            let id = args
                .get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| EngineError::new("INVALID_INPUT", "id is required"))?;
            let mut existing = local_memory_get(vault, account_id, id).map_err(to_engine_error)?;
            if let Some(ref mut rec) = existing {
                rec["deleted"] = json!(false);
                if let Some(map) = rec.as_object_mut() {
                    map.remove("deleted_at");
                }
                rec["updated_at"] = json!(now_ms());
            }
            let sync_payload = json!({
                "account_id": account_id,
                "device_id": device_id,
                "schema_version": SCHEMA_VERSION,
                "format": "mipo.memory.restore.v1",
                "record": existing,
            });
            let queued = persist_universal_memory_write(
                vault,
                server,
                account_id,
                "restore",
                id,
                existing.as_ref().and_then(|r| r.get("body").and_then(Value::as_str)),
                existing.as_ref(),
                Some(if agent.is_empty() { "mipo" } else { agent }),
                &sync_payload,
            )?;
            Ok(Some(json!({
                "restored": true,
                "record": existing,
                "source": "local",
                "queued": queued["queued"],
                "event_id": queued["event_id"],
            })))
        }
        "center.store_skills" => {
            if !allow_unhydrated_read {
                return Ok(None);
            }
            let scope = crate::server_config::current_scope_id();
            Ok(Some(json!({
                "skills": [],
                "cached": false,
                "stale": false,
                "offline": true,
                "serverScope": scope,
                "source": "local",
            })))
        }
        "task.begin" => {
            let id = args
                .get("id")
                .or_else(|| args.get("task_id"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .unwrap_or_else(crate::store::new_uuid);
            let raw_title = args
                .get("title")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let raw_goal = args
                .get("goal")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let title = raw_title.or(raw_goal).unwrap_or("Untitled Task");
            let goal = raw_title.unwrap_or_else(|| raw_goal.unwrap_or("Untitled Task"));
            let details = args
                .get("details")
                .or_else(|| args.get("description"))
                .or_else(|| args.get("plan"))
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            let steps = normalize_task_steps(args.get("steps"), true);
            let (progress_percent, current_step) = compute_progress_and_current_step(
                &steps,
                args.get("progress_percent").and_then(Value::as_i64),
                args.get("current_step").and_then(Value::as_str).map(str::trim),
                false,
            );
            let project = args
                .get("project")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            let task_kind = args
                .get("task_kind")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            let task_class = args
                .get("task_class")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("normal");
            let anchors = args
                .get("anchors")
                .cloned()
                .filter(Value::is_array)
                .unwrap_or_else(|| json!([]));
            let repo_path = args
                .get("repo_path")
                .or_else(|| args.get("repoPath"))
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            let branch = args
                .get("branch")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            let base_branch = args
                .get("base_branch")
                .or_else(|| args.get("baseBranch"))
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            let merge_targets = args
                .get("merge_targets")
                .or_else(|| args.get("mergeTargets"))
                .cloned()
                .filter(Value::is_array)
                .unwrap_or_else(|| json!([]));
            let caller_agent = canonical_agent_key(if agent.is_empty() { "mipo" } else { agent });
            let now = now_ms();
            let init_summary = if !details.is_empty() { details } else { title };
            let init_entry = json!({
                "kind": "begin",
                "stage": "implementation",
                "result": "passed",
                "current_step": current_step,
                "progress_percent": progress_percent,
                "summary": init_summary,
                "changed_area": "",
                "validation_summary": "",
                "blocked_reason": Value::Null,
                "timestamp": now,
            });
            let mut task = json!({
                "id": id,
                "task_id": id,
                "project": project,
                "title": title,
                "goal": goal,
                "details": details,
                "steps": steps,
                "current_step": current_step,
                "progress_percent": progress_percent,
                "task_kind": task_kind,
                "task_class": task_class,
                "anchors": anchors,
                "repo_path": repo_path,
                "branch": branch,
                "base_branch": base_branch,
                "merge_targets": merge_targets,
                "stage": "implementation",
                "state": "pending",
                "status": "active",
                "blocked_reason": Value::Null,
                "source_agent": caller_agent,
                "owned_by_caller": true,
                "records": [init_entry],
                "detail": {
                    "title": title,
                    "details": details,
                    "steps": steps,
                    "current_step": current_step,
                    "progress_percent": progress_percent,
                    "progress_record_count": 0,
                    "progress_logs": [init_entry],
                },
                "result": Value::Null,
                "receipt": Value::Null,
                "experience": Value::Null,
                "storage": "local",
                "created_at": now,
                "updated_at": now,
            });
            if let Some(lease_secs) = args
                .get("lease_seconds")
                .or_else(|| args.get("leaseSeconds"))
                .and_then(Value::as_i64)
            {
                task["lease_seconds"] = json!(lease_secs.clamp(120, 86400));
            }
            if let Some(watch_args) = args.get("watch").filter(|v| v.is_object()) {
                if super::task_watcher::count_active_watchers(vault, account_id)
                    >= super::task_watcher::MAX_ACTIVE_WATCHERS
                {
                    return Err(EngineError::new(
                        "WATCHER_LIMIT_REACHED",
                        "Maximum number of active background task watchers (20) reached",
                    ));
                }
                let built_watch = super::task_watcher::validate_and_build_watch(watch_args, &task, now)?;
                task["watch"] = built_watch;
            }
            save_local_task(vault, account_id, &id, &task)?;
            maybe_bind_task_branch(vault, &task, &caller_agent);

            let keep_previous = args
                .get("keep_previous_open")
                .or_else(|| args.get("parallel"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let mut auto_paused_task_ids: Vec<String> = Vec::new();
            if !keep_previous
                && let Ok(existing_tasks) = list_local_tasks(vault, account_id)
            {
                for prev in existing_tasks {
                    if !is_task_open(&prev) {
                        continue;
                    }
                    let prev_id = prev
                        .get("task_id")
                        .or_else(|| prev.get("id"))
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    if prev_id.is_empty() || prev_id == id {
                        continue;
                    }
                    let prev_state = prev.get("state").and_then(Value::as_str).unwrap_or("pending");
                    if prev_state == "blocked" {
                        continue;
                    }
                    if prev.get("stage").and_then(Value::as_str) == Some("release") {
                        continue;
                    }
                    let prev_owner = canonical_agent_key(
                        prev.get("source_agent").and_then(Value::as_str).unwrap_or(""),
                    );
                    let prev_proj = prev.get("project").and_then(Value::as_str).unwrap_or("").trim();
                    if prev_owner == caller_agent && prev_proj.eq_ignore_ascii_case(project.trim()) {
                        let reason = format!(
                            "{caller_agent} 开启了新任务「{title}」，原任务未收到 task_finish 已移至「等待处理」待核对（未标记为已完成，请勿误判为已完成）"
                        );
                        if auto_pause_unverified_task(
                            vault,
                            account_id,
                            prev,
                            "unverified_superseded",
                            &reason,
                            now,
                        )
                        .is_ok()
                        {
                            auto_paused_task_ids.push(prev_id);
                        }
                    }
                }
            }

            let unfinished_warning = if auto_paused_task_ids.is_empty() {
                Value::Null
            } else {
                json!(
                    "Previous open task(s) from this agent in the same project were moved to state='blocked' (auto_paused=true, unfinished_needs_review=true) and were NOT marked completed. Verify whether prior work remains before ignoring them."
                )
            };

            let context_query = if !details.is_empty() {
                format!("{title} {details}")
            } else {
                title.to_owned()
            };
            let context = build_task_begin_context(
                vault,
                account_id,
                project,
                &context_query,
                &anchors,
                &id,
            );
            let effort_policy =
                build_dynamic_effort_policy(title, details, &steps, task_class, &anchors);
            let mut compact_task = serde_json::Map::new();
            compact_task.insert("id".to_owned(), json!(id));
            compact_task.insert("task_id".to_owned(), json!(id));
            compact_task.insert("project".to_owned(), json!(project));
            compact_task.insert("title".to_owned(), json!(title));
            compact_task.insert("state".to_owned(), json!("pending"));
            compact_task.insert("stage".to_owned(), json!("implementation"));
            compact_task.insert("source_agent".to_owned(), json!(caller_agent));

            if external_caller {
                let mut begin_resp = json!({
                    "task_id": id,
                    "title": title,
                    "steps": steps,
                    "current_step": current_step,
                    "progress_percent": progress_percent,
                    "caller_agent": caller_agent,
                    "owned_by_caller": true,
                    "state": "pending",
                    "stage": "implementation",
                    "auto_closed_task_ids": [],
                    "effort_policy": effort_policy,
                    "context": context,
                    "task": Value::Object(compact_task),
                    "next": "Reuse context.prior_work_digest before wide scans; scale reasoning dynamically per effort_policy; update via task.record; close via task.finish with recalled_memory_ids & experiences.",
                    "source": "local",
                });
                if !auto_paused_task_ids.is_empty() {
                    begin_resp["auto_paused_task_ids"] = json!(auto_paused_task_ids);
                }
                if !unfinished_warning.is_null() {
                    begin_resp["unfinished_warning"] = unfinished_warning;
                }
                Ok(Some(begin_resp))
            } else {
                Ok(Some(json!({
                    "task_id": id,
                    "title": title,
                    "details": details,
                    "steps": steps,
                    "current_step": current_step,
                    "progress_percent": progress_percent,
                    "caller_agent": caller_agent,
                    "owned_by_caller": true,
                    "state": "pending",
                    "stage": "implementation",
                    "auto_paused_task_ids": auto_paused_task_ids,
                    "auto_closed_task_ids": [],
                    "unfinished_warning": unfinished_warning,
                    "effort_policy": effort_policy,
                    "context": context,
                    "task": Value::Object(compact_task),
                    "next": "Apply context.prior_work_digest, experiences, and related_tasks (call task.status(task_id) when deeper receipt details are needed) + skill.get(name) BEFORE wide scans; scale reasoning dynamically per effort_policy; execute steps via task.record, and close via task.finish with reusable experiences.",
                    "source": "local",
                    "offline": true,
                })))
            }
        }
        "task.record" => {
            let task_id = args
                .get("task_id")
                .or_else(|| args.get("id"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| EngineError::new("INVALID_INPUT", "task_id is required"))?;
            let Some(mut task) = load_local_task(vault, account_id, task_id)? else {
                return Err(EngineError::new("NOT_FOUND", "Task not found in local vault"));
            };
            let caller = canonical_agent_key(if agent.is_empty() { "mipo" } else { agent });
            let owner = canonical_agent_key(task.get("source_agent").and_then(Value::as_str).unwrap_or(""));
            if !is_direct_task_mode() && caller != "mipo" && !owner.is_empty() && owner != caller {
                return Err(EngineError::new(
                    "TASK_OWNED_BY_OTHER_AGENT",
                    format!(
                        "TASK_OWNED_BY_OTHER_AGENT: Task '{task_id}' belongs to '{owner}', not '{caller}'. Call task.begin to create and update your own task."
                    ),
                ));
            }
            let now = now_ms();
            let stage = args
                .get("stage")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let record_result = args
                .get("result")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            let blocked_reason = args
                .get("blocked_reason")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let validation_summary = args
                .get("validation_summary")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            let changed_area = args
                .get("changed_area")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            let summary = args
                .get("summary")
                .or_else(|| args.get("note"))
                .or_else(|| args.get("content"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let existing_steps = task
                .get("steps")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let (updated_steps, _) = apply_step_updates_on_record(&existing_steps, args);
            let (progress_percent, current_step) = compute_progress_and_current_step(
                &updated_steps,
                args.get("progress_percent").and_then(Value::as_i64),
                args.get("current_step").and_then(Value::as_str).map(str::trim),
                false,
            );
            let next_stage = stage.unwrap_or_else(|| task["stage"].as_str().unwrap_or("implementation")).to_owned();
            let entry = json!({
                "kind": args.get("kind").and_then(Value::as_str).unwrap_or("progress"),
                "stage": next_stage,
                "result": if record_result.is_empty() { "passed" } else { record_result },
                "current_step": current_step,
                "progress_percent": progress_percent,
                "summary": summary,
                "validation_summary": validation_summary,
                "changed_area": changed_area,
                "changed_files": args.get("changed_files").cloned().filter(Value::is_array).unwrap_or_else(|| json!([])),
                "blocked_reason": blocked_reason,
                "timestamp": now,
            });
            if !task.get("records").is_some_and(Value::is_array) {
                task["records"] = json!([]);
            }
            if let Some(arr) = task.get_mut("records").and_then(Value::as_array_mut) {
                arr.push(entry.clone());
            }
            if !task.get("detail").is_some_and(Value::is_object) {
                task["detail"] = json!({});
            }
            if let Some(new_details) = args
                .get("details")
                .or_else(|| args.get("description"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                task["details"] = json!(new_details);
                task["detail"]["details"] = json!(new_details);
            }
            task["steps"] = json!(updated_steps);
            task["current_step"] = json!(current_step);
            task["progress_percent"] = json!(progress_percent);
            if !changed_area.is_empty() {
                task["changed_area"] = json!(changed_area);
                task["detail"]["changed_area"] = json!(changed_area);
            }
            if !validation_summary.is_empty() {
                task["validation_summary"] = json!(validation_summary);
                task["detail"]["validation_summary"] = json!(validation_summary);
            }
            if let Some(files) = args.get("changed_files").filter(|v| v.is_array()) {
                task["detail"]["changed_files"] = files.clone();
            }
            task["detail"]["steps"] = task["steps"].clone();
            task["detail"]["current_step"] = task["current_step"].clone();
            task["detail"]["progress_percent"] = task["progress_percent"].clone();
            let next_rec_cnt = task["detail"]["progress_record_count"].as_u64().unwrap_or(0) + 1;
            task["detail"]["progress_record_count"] = json!(next_rec_cnt);
            if !task["detail"].get("progress_logs").is_some_and(Value::is_array) {
                task["detail"]["progress_logs"] = json!([]);
            }
            if let Some(logs) = task["detail"].get_mut("progress_logs").and_then(Value::as_array_mut) {
                logs.push(entry.clone());
            }
            if let Some(st) = stage {
                task["stage"] = json!(st);
            }
            if record_result == "blocked" || args.get("state").and_then(Value::as_str) == Some("blocked") {
                task["state"] = json!("blocked");
                task["status"] = json!("blocked");
                if let Some(reason) = blocked_reason {
                    task["blocked_reason"] = json!(reason);
                }
            } else if let Some(explicit_state) = args.get("state").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
                task["state"] = json!(explicit_state);
                if explicit_state != "blocked" {
                    task["blocked_reason"] = Value::Null;
                }
            } else if blocked_reason.is_none() {
                if task["state"].as_str() == Some("blocked") {
                    task["state"] = json!("pending");
                    task["status"] = json!("active");
                }
                task["auto_paused"] = json!(false);
                task["unfinished_needs_review"] = json!(false);
                task["blocked_reason"] = Value::Null;
            }
            let has_branch_fields = apply_task_branch_args(&mut task, args);
            if let Some(lease_secs) = args
                .get("lease_seconds")
                .or_else(|| args.get("leaseSeconds"))
                .and_then(Value::as_i64)
            {
                task["lease_seconds"] = json!(lease_secs.clamp(120, 86400));
            }
            if let Some(watch_args) = args.get("watch").filter(|v| v.is_object()) {
                let already_active = task
                    .get("watch")
                    .and_then(|w| w.get("active"))
                    .and_then(Value::as_bool)
                    == Some(true);
                if !already_active
                    && super::task_watcher::count_active_watchers(vault, account_id)
                        >= super::task_watcher::MAX_ACTIVE_WATCHERS
                {
                    return Err(EngineError::new(
                        "WATCHER_LIMIT_REACHED",
                        "Maximum number of active background task watchers (20) reached",
                    ));
                }
                let built_watch = super::task_watcher::validate_and_build_watch(watch_args, &task, now)?;
                task["watch"] = built_watch;
            }
            annotate_task_ownership(&mut task, &caller);
            task["updated_at"] = json!(now);
            save_local_task(vault, account_id, task_id, &task)?;
            if has_branch_fields {
                maybe_bind_task_branch(vault, &task, &caller);
            }
            if external_caller {
                Ok(Some(json!({
                    "task_id": task_id,
                    "recorded": true,
                    "progress_percent": progress_percent,
                    "current_step": current_step,
                    "task": {
                        "task_id": task_id,
                        "state": task["state"],
                        "stage": task["stage"],
                        "current_step": current_step,
                        "progress_percent": progress_percent,
                        "auto_paused": task.get("auto_paused").cloned().unwrap_or(json!(false)),
                        "unfinished_needs_review": task.get("unfinished_needs_review").cloned().unwrap_or(json!(false)),
                        "steps": task["steps"],
                    },
                    "source": "local",
                })))
            } else {
                Ok(Some(json!({
                    "task_id": task_id,
                    "recorded": true,
                    "progress_percent": progress_percent,
                    "current_step": current_step,
                    "entry": entry,
                    "task": task,
                    "source": "local",
                })))
            }
        }
        "task.watch" => {
            let task_id = args
                .get("task_id")
                .or_else(|| args.get("id"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| EngineError::new("INVALID_INPUT", "task_id is required"))?;
            let Some(mut task) = load_local_task(vault, account_id, task_id)? else {
                return Err(EngineError::new("NOT_FOUND", "Task not found in local vault"));
            };
            let caller = canonical_agent_key(if agent.is_empty() { "mipo" } else { agent });
            let owner = canonical_agent_key(task.get("source_agent").and_then(Value::as_str).unwrap_or(""));
            if !is_direct_task_mode() && caller != "mipo" && !owner.is_empty() && owner != caller {
                return Err(EngineError::new(
                    "TASK_OWNED_BY_OTHER_AGENT",
                    format!(
                        "TASK_OWNED_BY_OTHER_AGENT: Task '{task_id}' belongs to '{owner}', not '{caller}'."
                    ),
                ));
            }
            let already_active = task
                .get("watch")
                .and_then(|w| w.get("active"))
                .and_then(Value::as_bool)
                == Some(true);
            if !already_active
                && super::task_watcher::count_active_watchers(vault, account_id)
                    >= super::task_watcher::MAX_ACTIVE_WATCHERS
            {
                return Err(EngineError::new(
                    "WATCHER_LIMIT_REACHED",
                    "Maximum number of active background task watchers (20) reached",
                ));
            }
            let now = now_ms();
            let watch = super::task_watcher::validate_and_build_watch(args, &task, now)?;
            if task["state"].as_str() == Some("blocked") {
                task["state"] = json!("pending");
                task["status"] = json!("active");
                task["auto_paused"] = json!(false);
                task["unfinished_needs_review"] = json!(false);
                task["blocked_reason"] = Value::Null;
            }
            let watch_kind = watch["kind"].as_str().unwrap_or("").to_owned();
            let watch_entry = json!({
                "kind": "watch_registered",
                "stage": task.get("stage").and_then(Value::as_str).unwrap_or("implementation"),
                "result": "passed",
                "current_step": task.get("current_step").and_then(Value::as_str).unwrap_or(""),
                "progress_percent": task.get("progress_percent").and_then(Value::as_i64).unwrap_or(0),
                "summary": format!("Registered background watcher: {watch_kind}"),
                "timestamp": now,
            });
            if !task.get("records").is_some_and(Value::is_array) {
                task["records"] = json!([]);
            }
            if let Some(arr) = task.get_mut("records").and_then(Value::as_array_mut) {
                arr.push(watch_entry.clone());
            }
            if !task.get("detail").is_some_and(Value::is_object) {
                task["detail"] = json!({});
            }
            if !task["detail"].get("progress_logs").is_some_and(Value::is_array) {
                task["detail"]["progress_logs"] = json!([]);
            }
            if let Some(logs) = task["detail"].get_mut("progress_logs").and_then(Value::as_array_mut) {
                logs.push(watch_entry);
            }
            task["watch"] = watch.clone();
            task["updated_at"] = json!(now);
            annotate_task_ownership(&mut task, &caller);
            save_local_task(vault, account_id, task_id, &task)?;
            Ok(Some(json!({
                "task_id": task_id,
                "watching": true,
                "watch": watch,
                "task": task,
                "source": "local",
            })))
        }
        "task.watch_cancel" => {
            let task_id = args
                .get("task_id")
                .or_else(|| args.get("id"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| EngineError::new("INVALID_INPUT", "task_id is required"))?;
            let Some(mut task) = load_local_task(vault, account_id, task_id)? else {
                return Err(EngineError::new("NOT_FOUND", "Task not found in local vault"));
            };
            let caller = canonical_agent_key(if agent.is_empty() { "mipo" } else { agent });
            let owner = canonical_agent_key(task.get("source_agent").and_then(Value::as_str).unwrap_or(""));
            if !is_direct_task_mode() && caller != "mipo" && !owner.is_empty() && owner != caller {
                return Err(EngineError::new(
                    "TASK_OWNED_BY_OTHER_AGENT",
                    format!(
                        "TASK_OWNED_BY_OTHER_AGENT: Task '{task_id}' belongs to '{owner}', not '{caller}'."
                    ),
                ));
            }
            let now = now_ms();
            if let Some(w) = task.get_mut("watch").and_then(Value::as_object_mut) {
                w.insert("active".to_owned(), json!(false));
                w.insert("cancelled_at".to_owned(), json!(now));
                w.insert("last_summary".to_owned(), json!("Cancelled by user or agent"));
            }
            task["updated_at"] = json!(now);
            annotate_task_ownership(&mut task, &caller);
            save_local_task(vault, account_id, task_id, &task)?;
            Ok(Some(json!({
                "task_id": task_id,
                "cancelled": true,
                "task": task,
                "source": "local",
            })))
        }
        "task.watch_check" => {
            let task_id = args
                .get("task_id")
                .or_else(|| args.get("id"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| EngineError::new("INVALID_INPUT", "task_id is required"))?;
            let mut updated = super::task_watcher::check_single_task_watcher_now(
                vault,
                account_id,
                task_id,
                now_ms(),
                None,
            )?;
            let caller = canonical_agent_key(if agent.is_empty() { "mipo" } else { agent });
            annotate_task_ownership(&mut updated, &caller);
            Ok(Some(json!({
                "task_id": task_id,
                "checked": true,
                "task": updated,
                "source": "local",
            })))
        }
        "task.status" => {
            let task_id = args
                .get("task_id")
                .or_else(|| args.get("id"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| EngineError::new("INVALID_INPUT", "task_id is required"))?;
            let caller = canonical_agent_key(if agent.is_empty() { "mipo" } else { agent });
            match load_local_task(vault, account_id, task_id)? {
                Some(mut task) => {
                    annotate_task_ownership(&mut task, &caller);
                    Ok(Some(json!({
                        "task": task,
                        "source": "local",
                    })))
                }
                None => Err(EngineError::new("NOT_FOUND", "Task not found in local vault")),
            }
        }
        "task.finish" => {
            let task_id = args
                .get("task_id")
                .or_else(|| args.get("id"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| EngineError::new("INVALID_INPUT", "task_id is required"))?;
            let Some(mut task) = load_local_task(vault, account_id, task_id)? else {
                return Err(EngineError::new("NOT_FOUND", "Task not found in local vault"));
            };
            let caller = canonical_agent_key(if agent.is_empty() { "mipo" } else { agent });
            let owner = canonical_agent_key(task.get("source_agent").and_then(Value::as_str).unwrap_or(""));
            if !is_direct_task_mode() && caller != "mipo" && !owner.is_empty() && owner != caller {
                return Err(EngineError::new(
                    "TASK_OWNED_BY_OTHER_AGENT",
                    format!(
                        "TASK_OWNED_BY_OTHER_AGENT: Task '{task_id}' belongs to '{owner}', not '{caller}'. Call task.begin to create and finish your own task."
                    ),
                ));
            }
            let now = now_ms();
            let raw_result = args
                .get("result")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("passed");
            let is_blocked = raw_result.eq_ignore_ascii_case("blocked");
            let is_handoff = raw_result.eq_ignore_ascii_case("handoff");
            let next_state = if is_blocked {
                "blocked"
            } else if is_handoff {
                "verified_pending"
            } else {
                "sedimented"
            };
            let next_status = args
                .get("status")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(if is_blocked {
                    "blocked"
                } else if is_handoff {
                    "handoff"
                } else {
                    "completed"
                });
            let next_stage = if is_blocked {
                task["stage"].as_str().unwrap_or("implementation").to_owned()
            } else {
                "local_verified".to_owned()
            };
            let blocked_reason = args
                .get("blocked_reason")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned);
            let validation_summary = args
                .get("validation_summary")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            let changed_area = args
                .get("changed_area")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            let experiences_count = args
                .get("experiences")
                .and_then(Value::as_array)
                .map(|arr| arr.len())
                .unwrap_or(0);
            let mut steps = task
                .get("steps")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            if !is_blocked && !is_handoff {
                for s in &mut steps {
                    s["status"] = json!("done");
                }
            } else if is_blocked {
                for s in &mut steps {
                    if s.get("status").and_then(Value::as_str) == Some("in_progress") {
                        s["status"] = json!("blocked");
                    }
                }
            }
            let (progress_percent, current_step) = compute_progress_and_current_step(
                &steps,
                None,
                None,
                !is_blocked && !is_handoff,
            );
            let finish_summary = args
                .get("primary")
                .and_then(|p| p.get("summary").or_else(|| p.get("body")))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| {
                    if !validation_summary.is_empty() {
                        validation_summary
                    } else {
                        "Task finished"
                    }
                });
            let persisted_mem = persist_task_finish_memories(
                vault,
                server,
                account_id,
                device_id,
                hydrated,
                &caller,
                &task,
                task_id,
                args,
                is_blocked,
                is_handoff,
                changed_area,
                validation_summary,
                finish_summary,
                now,
            )?;
            let persisted_experiences_count = if persisted_mem.experience_ids.is_empty() {
                experiences_count
            } else {
                persisted_mem.experience_ids.len()
            };
            let finish_entry = json!({
                "kind": "finish",
                "stage": next_stage,
                "result": if is_blocked { "blocked" } else if is_handoff { "handoff" } else { "passed" },
                "current_step": current_step,
                "progress_percent": progress_percent,
                "summary": finish_summary,
                "validation_summary": validation_summary,
                "changed_area": changed_area,
                "blocked_reason": blocked_reason,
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
            task["steps"] = json!(steps);
            task["current_step"] = json!(current_step);
            task["progress_percent"] = json!(progress_percent);
            if !changed_area.is_empty() {
                task["changed_area"] = json!(changed_area);
                task["detail"]["changed_area"] = json!(changed_area);
            }
            if !validation_summary.is_empty() {
                task["validation_summary"] = json!(validation_summary);
                task["detail"]["validation_summary"] = json!(validation_summary);
            }
            task["detail"]["steps"] = task["steps"].clone();
            task["detail"]["current_step"] = task["current_step"].clone();
            task["detail"]["progress_percent"] = task["progress_percent"].clone();
            if !task["detail"].get("progress_logs").is_some_and(Value::is_array) {
                task["detail"]["progress_logs"] = json!([]);
            }
            if let Some(logs) = task["detail"].get_mut("progress_logs").and_then(Value::as_array_mut) {
                logs.push(finish_entry);
            }
            let receipt = json!({
                "task_id": task_id,
                "title": task.get("title").cloned().unwrap_or_else(|| task["goal"].clone()),
                "details": task.get("details").cloned().unwrap_or_else(|| json!("")),
                "steps": task["steps"].clone(),
                "progress_percent": progress_percent,
                "result": if is_blocked { "blocked" } else if is_handoff { "handoff" } else { "passed" },
                "state": next_state,
                "stage": next_stage,
                "validation_summary": validation_summary,
                "changed_area": changed_area,
                "blocked_reason": blocked_reason,
                "primary": args.get("primary").cloned().unwrap_or(Value::Null),
                "primary_record_id": persisted_mem.primary_record_id,
                "experience_ids": persisted_mem.experience_ids,
                "auto_distilled_experience": persisted_mem.auto_distilled_experience,
                "experiences_count": persisted_experiences_count,
                "finished_at": now,
                "storage": "local",
            });
            if let Some(w) = task.get_mut("watch").and_then(Value::as_object_mut) {
                w.insert("active".to_owned(), json!(false));
                w.insert("completed_at".to_owned(), json!(now));
            }
            task["state"] = json!(next_state);
            task["status"] = json!(next_status);
            task["stage"] = json!(next_stage);
            task["auto_paused"] = json!(false);
            task["unfinished_needs_review"] = json!(is_blocked || is_handoff);
            task["completion_verified"] = json!(!is_blocked && !is_handoff);
            task["blocked_reason"] = blocked_reason.map(Value::String).unwrap_or(Value::Null);
            if let Some(res) = args.get("result") {
                task["result"] = res.clone();
            }
            if let Some(exp) = args.get("experience") {
                task["experience"] = exp.clone();
            }
            let has_branch_fields = apply_task_branch_args(&mut task, args);
            annotate_task_ownership(&mut task, &caller);
            task["receipt"] = receipt.clone();
            task["finished_at"] = json!(now);
            task["updated_at"] = json!(now);
            save_local_task(vault, account_id, task_id, &task)?;
            if has_branch_fields {
                maybe_bind_task_branch(vault, &task, &caller);
            }
            // Closed-loop Step 7: evaluate task outcome & reinforce/demote recalled memories locally.
            let recalled_ids: Vec<String> = args
                .get("recalled_memory_ids")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(|s| s.trim().to_owned())
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            if !recalled_ids.is_empty() && !is_handoff {
                let scope = crate::server_config::current_scope_id();
                let router = crate::memory_intelligence::MemoryIntelligenceRouter::from_env(
                    &scope,
                    device_id,
                    !hydrated,
                );
                if let Ok((eval, _)) = router.evaluate_outcome(
                    &crate::memory_intelligence::protocol::EvaluateOutcomeRequest {
                        task_id: task_id.to_owned(),
                        result: if is_blocked { "blocked" } else { "passed" }.to_owned(),
                        validation_summary: validation_summary.to_owned(),
                        blocked_reason: task["blocked_reason"].as_str().map(ToOwned::to_owned),
                        recalled_memory_ids: recalled_ids,
                    },
                ) && !eval.outcome_class.eq_ignore_ascii_case("handoff")
                {
                    for (mid, helpful) in eval.suggested_feedback {
                        let _ = crate::memory_intelligence::record_memory_feedback_local(
                            vault,
                            server,
                            account_id,
                            device_id,
                            &mid,
                            helpful,
                            &eval.summary,
                        );
                    }
                }
            }
            if external_caller {
                let mut compact_receipt = serde_json::Map::new();
                for k in [
                    "task_id",
                    "result",
                    "state",
                    "stage",
                    "primary_record_id",
                    "experience_ids",
                    "auto_distilled_experience",
                    "experiences_count",
                    "finished_at",
                    "storage",
                ] {
                    if let Some(v) = receipt.get(k) {
                        compact_receipt.insert(k.to_owned(), v.clone());
                    }
                }
                let mut finish_resp = json!({
                    "result": if is_blocked { "blocked" } else if is_handoff { "handoff" } else { "finished" },
                    "task_id": task_id,
                    "finished": !is_blocked,
                    "receipt": Value::Object(compact_receipt),
                    "task": {
                        "task_id": task_id,
                        "state": task["state"],
                        "stage": task["stage"],
                        "completion_verified": task["completion_verified"],
                        "unfinished_needs_review": task["unfinished_needs_review"],
                        "progress_percent": progress_percent,
                        "steps": task["steps"],
                    },
                    "source": "local",
                });
                if !is_blocked {
                    finish_resp["context_hygiene"] = json!(
                        "Sedimented in MIPO. Start a fresh chat or compact context for unrelated next work to avoid quadratic history re-sends."
                    );
                }
                Ok(Some(finish_resp))
            } else {
                Ok(Some(json!({
                    "result": if is_blocked { "blocked" } else if is_handoff { "handoff" } else { "finished" },
                    "task_id": task_id,
                    "finished": !is_blocked,
                    "receipt": receipt,
                    "task": task,
                    "source": "local",
                })))
            }
        }
        "dev.branch_register" => {
            let mut merged = if args.is_object() { args.clone() } else { json!({}) };
            if merged.get("sourceAgent").is_none()
                && merged.get("source_agent").is_none()
                && !agent.is_empty()
            {
                merged["sourceAgent"] = json!(agent);
            }
            let res = crate::dev_radar::bind_branch(vault, &merged)
                .map_err(|e| EngineError::new(&e.code, e.message))?;
            Ok(Some(res))
        }
        "dev.unmerged_radar" => {
            let res = crate::dev_radar::scan_branches(vault, args)
                .map_err(|e| EngineError::new(&e.code, e.message))?;
            Ok(Some(res))
        }
        "dev.work_summary" => {
            let res = crate::dev_radar::build_work_summary(vault, args)
                .map_err(|e| EngineError::new(&e.code, e.message))?;
            Ok(Some(res))
        }
        "center.tasks" | "task.list" => {
            let _ = reconcile_stale_open_tasks(vault, account_id, now_ms());
            let project = args
                .get("project")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let status_filter = args
                .get("status")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let state_filter = args
                .get("state")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let source_agent_filter = args
                .get("source_agent")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let view = args
                .get("view")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("all");
            let query = args
                .get("query")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("")
                .to_ascii_lowercase();
            let caller = canonical_agent_key(if agent.is_empty() { "mipo" } else { agent });
            let now_ts = now_ms();
            let mut tasks = list_local_tasks(vault, account_id)?;
            let untracked_repo_alerts = collect_untracked_repo_alerts(vault, &tasks, now_ts);
            let caller_active_task_id = if caller == "mipo" {
                None
            } else {
                find_active_open_task_for_agent(&tasks, &caller, None, now_ts)
            };
            let unverified_paused_count = tasks
                .iter()
                .filter(|t| {
                    if let Some(p) = project
                        && t.get("project").and_then(Value::as_str) != Some(p)
                    {
                        return false;
                    }
                    if let Some(sa) = source_agent_filter {
                        let target_sa = canonical_agent_key(sa);
                        let row_sa = canonical_agent_key(
                            t.get("source_agent").and_then(Value::as_str).unwrap_or(""),
                        );
                        if row_sa != target_sa {
                            return false;
                        }
                    }
                    t.get("state").and_then(Value::as_str) == Some("blocked")
                        && t.get("auto_paused").and_then(Value::as_bool) == Some(true)
                })
                .count();
            tasks.retain(|t| {
                if let Some(p) = project
                    && t.get("project").and_then(Value::as_str) != Some(p)
                {
                    return false;
                }
                if let Some(sa) = source_agent_filter {
                    let target_sa = canonical_agent_key(sa);
                    let row_sa = canonical_agent_key(
                        t.get("source_agent").and_then(Value::as_str).unwrap_or(""),
                    );
                    if row_sa != target_sa {
                        return false;
                    }
                }
                if let Some(st) = status_filter
                    && t.get("status").and_then(Value::as_str) != Some(st)
                    && t.get("state").and_then(Value::as_str) != Some(st)
                {
                    return false;
                }
                if let Some(st) = state_filter
                    && t.get("state").and_then(Value::as_str) != Some(st)
                {
                    return false;
                }
                let t_state = t.get("state").and_then(Value::as_str).unwrap_or("pending");
                let has_blocked = t
                    .get("blocked_reason")
                    .and_then(Value::as_str)
                    .is_some_and(|s| !s.trim().is_empty());
                match view {
                    "running" if !matches!(t_state, "pending" | "verified_pending") => return false,
                    "waiting" if t_state != "blocked" && !has_blocked => return false,
                    "completed" if t_state != "sedimented" => return false,
                    "runs" if t.get("receipt").is_none_or(Value::is_null) => return false,
                    _ => {}
                }
                if !query.trim().is_empty() {
                    let hay = format!(
                        "{} {} {} {} {} {} {}",
                        t.get("task_id").and_then(Value::as_str).unwrap_or(""),
                        t.get("goal").and_then(Value::as_str).unwrap_or(""),
                        t.get("title").and_then(Value::as_str).unwrap_or(""),
                        t.get("details").and_then(Value::as_str).unwrap_or(""),
                        t.get("project").and_then(Value::as_str).unwrap_or(""),
                        t.get("source_agent").and_then(Value::as_str).unwrap_or(""),
                        t.get("blocked_reason").and_then(Value::as_str).unwrap_or(""),
                    )
                    .to_ascii_lowercase();
                    if !hay.contains(&query) {
                        return false;
                    }
                }
                true
            });
            tasks.sort_by(compare_tasks_for_display);
            let total = tasks.len();
            let offset = args.get("offset").and_then(Value::as_u64).unwrap_or(0) as usize;
            let default_limit = if external_caller { 12 } else { 50 };
            let max_limit = if external_caller { 30 } else { 200 };
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(default_limit)
                .clamp(1, max_limit) as usize;
            let mut page: Vec<Value> = tasks.into_iter().skip(offset).take(limit).collect();
            for item in &mut page {
                annotate_task_ownership(item, &caller);
            }
            if external_caller {
                let compact_page: Vec<Value> = page
                    .iter()
                    .map(compact_external_task_summary)
                    .collect();
                let direct_mode = is_direct_task_mode();
                let mut resp = json!({
                    "tasks": compact_page,
                    "total": total,
                    "caller_agent": caller,
                    "caller_active_task_id": caller_active_task_id,
                    "task_mode": if direct_mode { "direct" } else { "isolated" },
                    "hint": "Call task.status(task_id) for full steps/records/receipt.",
                    "source": "local",
                });
                if unverified_paused_count > 0 {
                    resp["unverified_paused_count"] = json!(unverified_paused_count);
                    resp["unverified_tasks_notice"] = json!(
                        "Paused tasks (auto_paused=true) were not finished via task.finish; verify remaining steps via task.status before assuming complete."
                    );
                }
                if !untracked_repo_alerts.is_empty() {
                    resp["untracked_repo_alerts"] = json!(untracked_repo_alerts);
                }
                return Ok(Some(resp));
            }
            let direct_mode = is_direct_task_mode();
            let ownership_notice = if direct_mode {
                "Shared direct task mode is enabled in MIPO Agent Management: authorized agents may inspect, update, and finish tasks across agents directly."
            } else {
                "Tasks with owned_by_caller=false belong to other AI tools and are read-only context; never use them as a substitute for your own task.begin."
            };
            let unverified_tasks_notice = if unverified_paused_count > 0 {
                "WARNING: Tasks with state='blocked' and auto_paused=true (unfinished_needs_review=true) were moved out of 'in_progress' because an AI session ended, went idle, or started another task WITHOUT calling task.finish. They are NOT verified complete — inspect their remaining steps before assuming work is done."
            } else {
                ""
            };
            Ok(Some(json!({
                "tasks": page,
                "total": total,
                "caller_agent": caller,
                "caller_active_task_id": caller_active_task_id,
                "unverified_paused_count": unverified_paused_count,
                "unverified_tasks_notice": unverified_tasks_notice,
                "untracked_repo_alerts": untracked_repo_alerts,
                "task_mode": if direct_mode { "direct" } else { "isolated" },
                "ownership_notice": ownership_notice,
                "offline": true,
                "source": "local",
            })))
        }
        "skill.save" | "center.skill_save" => {
            let name = args
                .get("name")
                .or_else(|| args.get("slug"))
                .or_else(|| args.get("title"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| EngineError::new("INVALID_INPUT", "skill name is required"))?;
            let id = args
                .get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| format!("local-skill-{}", name.to_ascii_lowercase().replace(' ', "-")));
            let now = now_ms();
            let mut skill = load_universal_entity(vault, account_id, "skill", &id)?
                .unwrap_or_else(|| json!({ "id": id, "created_at": now }));
            skill["id"] = json!(id);
            skill["name"] = json!(name);
            skill["slug"] = json!(args.get("slug").and_then(Value::as_str).unwrap_or(name));
            skill["title"] = json!(args.get("title").and_then(Value::as_str).unwrap_or(name));
            skill["description"] = json!(args.get("description").or_else(|| args.get("summary")).and_then(Value::as_str).unwrap_or(""));
            skill["content"] = json!(args.get("content").or_else(|| args.get("body")).and_then(Value::as_str).unwrap_or(""));
            skill["body"] = skill["content"].clone();
            skill["project"] = json!(args.get("project").and_then(Value::as_str).unwrap_or(""));
            if let Some(tags) = args.get("tags") {
                skill["tags"] = tags.clone();
            }
            if let Some(triggers) = args.get("triggers") {
                skill["triggers"] = triggers.clone();
            }
            skill["updated_at"] = json!(now);
            save_universal_entity(vault, account_id, "skill", &id, false, &skill)?;
            if !server.trim().is_empty() && account_id != "local" && is_local_memory_ready(vault) {
                let _ = crate::sync::local_ops::local_entity_write(
                    vault,
                    server,
                    account_id,
                    device_id,
                    "skills",
                    &id,
                    "upsert",
                    &skill,
                );
            }
            Ok(Some(json!({
                "saved": true,
                "skill": skill,
                "source": "local",
            })))
        }
        "center.skill_status" => {
            let needle = args
                .get("id")
                .or_else(|| args.get("slug"))
                .or_else(|| args.get("name"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| EngineError::new("INVALID_INPUT", "skill name or id is required"))?;
            let status = args
                .get("status")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("verified");
            let all = list_local_entities(vault, account_id, "skill").unwrap_or_default();
            let mut skill = all
                .into_iter()
                .find(|s| {
                    s.get("id").and_then(Value::as_str) == Some(needle)
                        || s.get("slug").and_then(Value::as_str) == Some(needle)
                        || s.get("name").and_then(Value::as_str) == Some(needle)
                })
                .unwrap_or_else(|| json!({
                    "id": format!("local-skill-{}", needle.to_ascii_lowercase().replace(' ', "-")),
                    "name": needle,
                    "slug": needle,
                    "title": needle,
                    "created_at": now_ms(),
                }));
            let sid = skill
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or(needle)
                .to_owned();
            skill["status"] = json!(status);
            skill["updated_at"] = json!(now_ms());
            save_universal_entity(vault, account_id, "skill", &sid, false, &skill)?;
            Ok(Some(json!({
                "updated": true,
                "skill": skill,
                "source": "local",
            })))
        }
        "center.skill_delete" | "skill.delete" => {
            let needle = args
                .get("id")
                .or_else(|| args.get("slug"))
                .or_else(|| args.get("name"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| EngineError::new("INVALID_INPUT", "id or name is required"))?;
            let all = list_local_entities(vault, account_id, "skill").unwrap_or_default();
            let matched = all.into_iter().find(|s| {
                s.get("id").and_then(Value::as_str) == Some(needle)
                    || s.get("slug").and_then(Value::as_str) == Some(needle)
                    || s.get("name").and_then(Value::as_str) == Some(needle)
            });
            let target_id = matched
                .as_ref()
                .and_then(|s| s.get("id").and_then(Value::as_str))
                .unwrap_or(needle)
                .to_owned();
            let existing = matched.unwrap_or_else(|| json!({ "id": target_id, "name": needle }));
            save_universal_entity(vault, account_id, "skill", &target_id, true, &existing)?;
            if !server.trim().is_empty() && account_id != "local" && is_local_memory_ready(vault) {
                let _ = crate::sync::local_ops::local_entity_write(
                    vault,
                    server,
                    account_id,
                    device_id,
                    "skills",
                    &target_id,
                    "delete",
                    &existing,
                );
            }
            Ok(Some(json!({
                "deleted": true,
                "id": target_id,
                "source": "local",
            })))
        }
        "skill.get" => {
            let id = args
                .get("id")
                .or_else(|| args.get("slug"))
                .or_else(|| args.get("name"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| EngineError::new("INVALID_INPUT", "skill id or name is required"))?;
            let fs_map: HashMap<String, Value> = scan_filesystem_skills()
                .into_iter()
                .filter_map(|s| skill_key_lowercase(&s).map(|k| (k, s)))
                .collect();
            let found_opt = if let Some(mut skill) = load_universal_entity(vault, account_id, "skill", id)? {
                hydrate_skill_from_fs(&mut skill, &fs_map);
                Some(skill)
            } else {
                let all = list_unified_skills(vault, account_id)?;
                all.into_iter().find(|s| {
                    s.get("id").and_then(Value::as_str) == Some(id)
                        || s.get("slug").and_then(Value::as_str).is_some_and(|v| v.eq_ignore_ascii_case(id))
                        || s.get("name").and_then(Value::as_str).is_some_and(|v| v.eq_ignore_ascii_case(id))
                }).map(|mut s| {
                    hydrate_skill_from_fs(&mut s, &fs_map);
                    s
                })
            };
            if let Some(skill) = found_opt {
                if !skill_has_body(&skill) && !allow_unhydrated_read {
                    return Ok(None);
                }
                let out_skill = if external_caller {
                    sanitize_skill_for_external_get(skill)
                } else {
                    skill
                };
                return Ok(Some(json!({ "skill": out_skill, "source": "local" })));
            }
            if !allow_unhydrated_read {
                return Ok(None);
            }
            Err(EngineError::new("NOT_FOUND", "Skill not found in local vault or filesystem"))
        }
        "center.skills" | "skill.search" => {
            if !hydrated {
                return Ok(None);
            }
            let query = args
                .get("query")
                .and_then(Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase())
                .unwrap_or_default();
            let project = args.get("project").and_then(Value::as_str).filter(|s| !s.is_empty());
            let mut skills = list_unified_skills(vault, account_id)?;
            skills.retain(|s| {
                if let Some(p) = project
                    && s.get("project").and_then(Value::as_str) != Some(p)
                {
                    return false;
                }
                if !query.is_empty() && !s.to_string().to_ascii_lowercase().contains(&query) {
                    return false;
                }
                true
            });
            let total = skills.len();
            if external_caller && tool == "skill.search" {
                let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(15).clamp(1, 50) as usize;
                let compact_skills: Vec<Value> = skills
                    .into_iter()
                    .take(limit)
                    .map(|s| compact_skill_summary(&s))
                    .collect();
                Ok(Some(json!({
                    "skills": compact_skills,
                    "total": total,
                    "hint": "Call skill.get(name) to read full SKILL.md.",
                    "offline": true,
                    "source": "local",
                })))
            } else {
                Ok(Some(json!({
                    "skills": skills,
                    "total": total,
                    "offline": true,
                    "source": "local",
                })))
            }
        }
        "center.usage" => {
            if !allow_unhydrated_read {
                return Ok(None);
            }
            Ok(Some(json!({
                "usage": {},
                "offline": true,
                "source": "local",
            })))
        }
        "center.set_agent" => {
            let name = args
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| EngineError::new("INVALID_INPUT", "agent name is required"))?;
            let access = args
                .get("access")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| matches!(*s, "allow" | "read_only" | "deny"))
                .unwrap_or("allow");
            let projects: Vec<String> = args
                .get("projects")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(|s| s.trim().to_ascii_lowercase())
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            let key = name.to_ascii_lowercase();
            let now = now_ms();
            let mut entry = load_universal_entity(vault, account_id, "local_agent", &key)?
                .unwrap_or_else(|| json!({ "id": key, "name": name, "created_at": now, "call_count": 0 }));
            entry["id"] = json!(key);
            entry["name"] = json!(name);
            entry["access"] = json!(access);
            entry["projects"] = json!(projects);
            entry["transport"] = json!("local_mcp");
            entry["updated_at"] = json!(now);
            if entry.get("last_seen").and_then(Value::as_i64).is_none() {
                entry["last_seen"] = json!(now);
            }
            save_universal_entity(vault, account_id, "local_agent", &key, false, &entry)?;
            Ok(Some(json!({
                "ok": true,
                "agent": entry,
                "agents": list_local_agents(vault, account_id),
                "source": "local",
            })))
        }
        "center.agents" => {
            if !allow_unhydrated_read {
                return Ok(None);
            }
            let agents = list_local_agents(vault, account_id);
            Ok(Some(json!({
                "agents": agents,
                "source": "local",
            })))
        }
        "center.mcp_connections" => {
            if !allow_unhydrated_read {
                return Ok(None);
            }
            Ok(Some(build_local_mcp_connections(vault, account_id, device_id)))
        }
        "memory.pending_translation" => {
            if !allow_unhydrated_read {
                return Ok(None);
            }
            Ok(Some(json!({
                "records": [],
                "total": 0,
                "offline": true,
                "source": "local",
            })))
        }
        "memory.review" if args.get("action").and_then(Value::as_str).unwrap_or("list") != "resolve" => {
            if !allow_unhydrated_read {
                return Ok(None);
            }
            Ok(Some(json!({
                "reviews": [],
                "offline": true,
                "source": "local",
            })))
        }
        _ => Ok(None),
    }
}

/// Handle a relayed MCP `tools/call` for `memory.*` inside the Rust Security
/// Host. Returns a standard JSON-RPC MCP reply when served locally, or
/// `{"fallback": true}` so the cloud MCP server transparently falls back to
/// cloud memory.
pub fn handle_relayed_mcp_memory_call(
    vault: &SharedVault,
    client: &Arc<Mutex<MemoryClient>>,
    agent: &str,
    message: &Value,
) -> Value {
    let fallback = |reason: &str| json!({"fallback": true, "reason": reason});
    if !is_local_memory_ready(vault) {
        return fallback("LOCAL_MEMORY_UNAVAILABLE");
    }
    if message.get("method").and_then(Value::as_str) != Some("tools/call") {
        return fallback("UNSUPPORTED_METHOD");
    }
    let id = message.get("id").cloned().unwrap_or(Value::Null);
    let tool = message["params"]["name"].as_str().unwrap_or_default();
    let args = message["params"]
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    let ctx = match client.lock().ok().and_then(|mut c| c.sync_context().ok()) {
        Some(ctx) => ctx,
        None => return fallback("NOT_SIGNED_IN"),
    };
    match execute_local_memory_tool(
        vault,
        &ctx.server,
        &ctx.account_id,
        &ctx.device_id,
        agent,
        tool,
        &args,
        false,
    ) {
        Ok(Some(value)) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "content": [{"type": "text", "text": value.to_string()}],
                "structuredContent": value,
                "isError": false,
            }
        }),
        Ok(None) => fallback("FALLBACK_TO_CLOUD"),
        Err(_) => fallback("LOCAL_MEMORY_ERROR"),
    }
}

pub fn canonical_agent_key(raw: &str) -> String {
    let trimmed: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(64)
        .collect();
    if trimmed.is_empty() {
        return "local-agent".to_owned();
    }
    let normalized: String = trimmed
        .to_ascii_lowercase()
        .chars()
        .map(|ch| if ch == '_' || ch.is_whitespace() { '-' } else { ch })
        .collect();
    if matches!(
        normalized.as_str(),
        "claude-code" | "claude-cli" | "claude-desktop" | "claude"
    ) || normalized.starts_with("claude-code")
    {
        return "claude-code".to_owned();
    }
    if matches!(normalized.as_str(), "codex" | "codex-cli" | "openai-codex")
        || normalized.starts_with("codex")
    {
        return "codex".to_owned();
    }
    if matches!(normalized.as_str(), "cursor" | "cursor-vscode" | "cursor-ide")
        || normalized.starts_with("cursor")
    {
        return "cursor".to_owned();
    }
    if matches!(
        normalized.as_str(),
        "antigravity" | "google-antigravity" | "agy"
    ) || normalized.starts_with("antigravity")
    {
        return "antigravity".to_owned();
    }
    if matches!(
        normalized.as_str(),
        "workbuddy" | "work-buddy" | "workbuddy-ai"
    ) || normalized.starts_with("workbuddy")
    {
        return "workbuddy".to_owned();
    }
    if matches!(
        normalized.as_str(),
        "deepseek" | "deepseek-cli" | "deepseek-desktop"
    ) || normalized.starts_with("deepseek")
    {
        return "deepseek".to_owned();
    }
    if matches!(normalized.as_str(), "opencode" | "open-code")
        || normalized.starts_with("opencode")
    {
        return "opencode".to_owned();
    }
    if matches!(normalized.as_str(), "windsurf" | "codeium-windsurf")
        || normalized.starts_with("windsurf")
    {
        return "windsurf".to_owned();
    }
    if matches!(normalized.as_str(), "gemini" | "gemini-cli")
        || normalized.starts_with("gemini-cli")
    {
        return "gemini-cli".to_owned();
    }
    if matches!(
        normalized.as_str(),
        "vscode" | "vs-code" | "visual-studio-code" | "copilot" | "github-copilot"
    ) {
        return "vscode".to_owned();
    }
    if matches!(normalized.as_str(), "trae" | "trae-ide") || normalized.starts_with("trae") {
        return "trae".to_owned();
    }
    if matches!(normalized.as_str(), "zed" | "zed-editor") {
        return "zed".to_owned();
    }
    if matches!(
        normalized.as_str(),
        "mipo" | "mipo-ai" | "mipo-browser" | "mipo-account-center"
    ) {
        return "mipo".to_owned();
    }
    trimmed.to_ascii_lowercase()
}

pub fn detect_agent_from_user_agent(ua: &str) -> Option<&'static str> {
    let lower = ua.to_ascii_lowercase();
    if lower.contains("claude-code") || lower.contains("claude code") || lower.contains("claude/") {
        return Some("claude-code");
    }
    if lower.contains("codex") {
        return Some("codex");
    }
    if lower.contains("cursor") {
        return Some("cursor");
    }
    if lower.contains("antigravity") {
        return Some("antigravity");
    }
    if lower.contains("workbuddy") || lower.contains("work-buddy") {
        return Some("workbuddy");
    }
    if lower.contains("deepseek") {
        return Some("deepseek");
    }
    if lower.contains("opencode") {
        return Some("opencode");
    }
    if lower.contains("windsurf") {
        return Some("windsurf");
    }
    if lower.contains("gemini-cli") || lower.contains("gemini cli") {
        return Some("gemini-cli");
    }
    if lower.contains("trae") {
        return Some("trae");
    }
    if lower.contains("zed/") {
        return Some("zed");
    }
    None
}

fn collect_anchor_values(rec: &Value) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(anchors) = rec.get("anchors").and_then(Value::as_object) {
        for v in anchors.values() {
            match v {
                Value::Array(arr) => {
                    for item in arr {
                        if let Some(s) = item.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                            out.push(s.to_owned());
                        }
                    }
                }
                Value::String(s) if !s.trim().is_empty() => out.push(s.trim().to_owned()),
                _ => {}
            }
        }
    }
    match rec.get("tags") {
        Some(Value::Array(arr)) => {
            for item in arr {
                if let Some(s) = item.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                    out.push(s.to_owned());
                }
            }
        }
        Some(Value::String(s)) if !s.trim().is_empty() => out.push(s.trim().to_owned()),
        _ => {}
    }
    out
}

fn parse_filter_date_ms(value: &Value, end_of_day: bool) -> Option<i64> {
    match value {
        Value::Number(num) => num.as_i64(),
        Value::String(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return None;
            }
            if let Ok(ms) = trimmed.parse::<i64>() {
                return Some(ms);
            }
            let parts: Vec<&str> = trimmed.split('-').collect();
            if parts.len() != 3 {
                return None;
            }
            let year: i64 = parts[0].parse().ok()?;
            let month: u32 = parts[1].parse().ok()?;
            let day: u32 = parts[2].parse().ok()?;
            if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
                return None;
            }
            let y = year - i64::from(month <= 2);
            let era = if y >= 0 { y } else { y - 399 } / 400;
            let yoe = y - era * 400;
            let m = i64::from(month);
            let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(day) - 1;
            let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
            let days = era * 146_097 + doe - 719_468;
            let base_ms = days * 86_400_000;
            Some(if end_of_day {
                base_ms + 86_399_999
            } else {
                base_ms
            })
        }
        _ => None,
    }
}

fn record_has_relations(rec: &Value, skills: Option<&[Value]>) -> bool {
    if rec
        .get("task_id")
        .and_then(Value::as_str)
        .is_some_and(|s| !s.trim().is_empty())
    {
        return true;
    }
    let rec_id = rec.get("id").and_then(Value::as_str).unwrap_or("");
    if rec
        .get("canonical_id")
        .and_then(Value::as_str)
        .is_some_and(|cid| !cid.trim().is_empty() && cid != rec_id)
    {
        return true;
    }
    if !rec_id.is_empty()
        && let Some(skill_list) = skills
    {
        for sk in skill_list {
            if let Some(arr) = sk.get("from_experiences").and_then(Value::as_array)
                && arr.iter().any(|v| v.as_str() == Some(rec_id))
            {
                return true;
            }
        }
    }
    false
}

fn filter_records_refs<'a>(
    records: &'a [Value],
    args: &Value,
    skills: Option<&[Value]>,
) -> Vec<&'a Value> {
    let want_deleted = args.get("deleted").and_then(Value::as_bool).unwrap_or(false);
    let want_status = args
        .get("status")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let want_verification = args
        .get("verification")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let include_superseded = args
        .get("include_superseded")
        .and_then(Value::as_bool)
        .unwrap_or(false)
        || want_verification == Some("superseded");
    let project = args.get("project").and_then(Value::as_str).filter(|s| !s.is_empty());
    let source_agent = args
        .get("source_agent")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(canonical_agent_key);
    let kind_single = args.get("kind").and_then(Value::as_str).filter(|s| !s.is_empty());
    let kind_list: Option<Vec<&str>> = args
        .get("kind")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(Value::as_str).collect());
    let task_id = args
        .get("task_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let anchor_needle = args
        .get("anchor")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase());
    let created_after = args
        .get("created_after")
        .and_then(|v| parse_filter_date_ms(v, false));
    let updated_before = args
        .get("updated_before")
        .and_then(|v| parse_filter_date_ms(v, true));
    let has_anchors = args
        .get("has_anchors")
        .or_else(|| args.get("has_evidence"))
        .and_then(Value::as_bool);
    let has_relations = args.get("has_relations").and_then(Value::as_bool);

    records
        .iter()
        .filter(|rec| {
            let is_del = rec.get("deleted").and_then(Value::as_bool) == Some(true)
                || rec.get("deleted_at").and_then(Value::as_i64).is_some();
            if want_deleted != is_del {
                return false;
            }
            let rec_status = rec
                .get("status")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("active");
            match want_status {
                Some(st) if rec_status != st => return false,
                None if rec_status != "active" => return false,
                _ => {}
            }
            let rec_ver = rec
                .get("verification")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("verified");
            if !include_superseded && rec_ver == "superseded" {
                return false;
            }
            if let Some(v) = want_verification
                && rec_ver != v
            {
                return false;
            }
            if let Some(p) = project
                && rec.get("project").and_then(Value::as_str) != Some(p)
            {
                return false;
            }
            if let Some(ref a) = source_agent {
                let rec_agent = rec
                    .get("source_agent")
                    .and_then(Value::as_str)
                    .map(canonical_agent_key)
                    .unwrap_or_default();
                if rec_agent != *a {
                    return false;
                }
            }
            if let Some(k) = kind_single
                && rec.get("kind").and_then(Value::as_str) != Some(k)
            {
                return false;
            }
            if let Some(ref kinds) = kind_list
                && !kinds.is_empty()
                && !rec
                    .get("kind")
                    .and_then(Value::as_str)
                    .is_some_and(|rk| kinds.contains(&rk))
            {
                return false;
            }
            if let Some(tid) = task_id
                && rec.get("task_id").and_then(Value::as_str) != Some(tid)
            {
                return false;
            }
            if let Some(after) = created_after {
                let created = rec
                    .get("created_at")
                    .or_else(|| rec.get("updated_at"))
                    .and_then(Value::as_i64)
                    .unwrap_or(0);
                if created < after {
                    return false;
                }
            }
            if let Some(before) = updated_before {
                let updated = rec
                    .get("updated_at")
                    .or_else(|| rec.get("created_at"))
                    .and_then(Value::as_i64)
                    .unwrap_or(0);
                if updated > before {
                    return false;
                }
            }
            if anchor_needle.is_some() || has_anchors.is_some() {
                let anchor_vals = collect_anchor_values(rec);
                if let Some(want_a) = has_anchors
                    && anchor_vals.is_empty() == want_a
                {
                    return false;
                }
                if let Some(ref needle) = anchor_needle {
                    let hay = anchor_vals.join(" ").to_ascii_lowercase();
                    if !hay.contains(needle) {
                        return false;
                    }
                }
            }
            if let Some(want_rel) = has_relations
                && record_has_relations(rec, skills) != want_rel
            {
                return false;
            }
            true
        })
        .collect()
}

fn format_local_day(ts_ms: i64, offset_minutes: i64) -> String {
    let adjusted_secs = ts_ms.div_euclid(1_000) + offset_minutes * 60;
    let z = adjusted_secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    format!("{year:04}-{m:02}-{d:02}")
}

fn build_local_overview(records: &[Value], tasks: &[Value], skills: &[Value]) -> Value {
    const BASE_KINDS: [&str; 7] = [
        "fact",
        "preference",
        "decision",
        "experience",
        "constraint",
        "project_rule",
        "other",
    ];
    let mut kinds: BTreeMap<String, (i64, i64, i64, i64, i64)> = BASE_KINDS
        .iter()
        .map(|k| ((*k).to_owned(), (0, 0, 0, 0, 0)))
        .collect();
    let mut projects: BTreeMap<String, (i64, BTreeMap<String, i64>)> = BTreeMap::new();
    let mut agents: BTreeMap<String, (i64, i64, i64)> = BTreeMap::new();

    for rec in records {
        let kind = rec
            .get("kind")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or("fact")
            .to_owned();
        let status = rec.get("status").and_then(Value::as_str).unwrap_or("active");
        let verification = rec
            .get("verification")
            .and_then(Value::as_str)
            .unwrap_or("verified");
        let entry = kinds.entry(kind.clone()).or_insert((0, 0, 0, 0, 0));
        let is_active = if status == "needs_english" {
            entry.4 += 1;
            false
        } else if verification == "superseded" {
            entry.3 += 1;
            false
        } else if verification == "candidate" {
            entry.0 += 1;
            entry.2 += 1;
            true
        } else {
            entry.0 += 1;
            entry.1 += 1;
            true
        };

        if is_active {
            let proj = rec
                .get("project")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_owned();
            let p_entry = projects.entry(proj).or_insert_with(|| (0, BTreeMap::new()));
            p_entry.0 += 1;
            *p_entry.1.entry(kind).or_insert(0) += 1;
        }

        let agent = rec
            .get("source_agent")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or("mipo")
            .to_owned();
        agents.entry(agent).or_insert((0, 0, 0)).0 += 1;
    }

    // Match backend `overview.rs` schema 1:1: `tasks` grouped by state and `skills` grouped
    // by status WITHOUT a synthetic `"total"` key (which caused `GraphLoad.sumCounts()` and
    // `MemoryOverviewPage.mapTotal()` to double-count every task!).
    let mut tasks_by_state: BTreeMap<String, i64> = BTreeMap::new();
    for task in tasks {
        let state = task
            .get("state")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| match task.get("status").and_then(Value::as_str).unwrap_or("") {
                "completed" | "sedimented" => "sedimented",
                "blocked" => "blocked",
                "handoff" | "verified_pending" => "verified_pending",
                _ => "pending",
            })
            .to_owned();
        *tasks_by_state.entry(state).or_insert(0) += 1;
        let agent = task
            .get("source_agent")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or("mipo")
            .to_owned();
        agents.entry(agent).or_insert((0, 0, 0)).1 += 1;
    }

    let mut skills_by_status: BTreeMap<String, i64> = BTreeMap::new();
    for skill in skills {
        let status = skill
            .get("status")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("verified")
            .to_owned();
        *skills_by_status.entry(status).or_insert(0) += 1;
        let agent = skill
            .get("source_agent")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or("mipo")
            .to_owned();
        agents.entry(agent).or_insert((0, 0, 0)).2 += 1;
    }

    let kinds_json: Vec<Value> = kinds
        .into_iter()
        .map(|(kind, (active, verified, candidate, superseded, needs_english))| {
            json!({
                "kind": kind,
                "active": active,
                "verified": verified,
                "candidate": candidate,
                "superseded": superseded,
                "needs_english": needs_english,
            })
        })
        .collect();
    let projects_json: Vec<Value> = projects
        .into_iter()
        .map(|(project, (total, kinds_map))| {
            json!({
                "project": project,
                "total": total,
                "kinds": kinds_map,
            })
        })
        .collect();
    let mut agents_json: Vec<Value> = agents
        .into_iter()
        .map(|(agent, (records_count, tasks_count, skills_count))| {
            json!({
                "agent": agent,
                "records": records_count,
                "tasks": tasks_count,
                "skills": skills_count,
                "total": records_count + tasks_count + skills_count,
            })
        })
        .collect();
    agents_json.sort_by(|a, b| {
        b["total"]
            .as_i64()
            .unwrap_or(0)
            .cmp(&a["total"].as_i64().unwrap_or(0))
            .then_with(|| {
                a["agent"]
                    .as_str()
                    .unwrap_or("")
                    .cmp(b["agent"].as_str().unwrap_or(""))
            })
    });

    json!({
        "kinds": kinds_json,
        "projects": projects_json,
        "skills": skills_by_status,
        "tasks": tasks_by_state,
        "source_agents": agents_json,
        "open_reviews": 0,
        "agents": agents_json.len(),
        "devices": 1,
        "source": "local",
    })
}

fn entity_aad(entity_type: &str, account_id: &str, entity_id: &str) -> String {
    format!("mipo/vault/v1/entity/{entity_type}/{account_id}/{entity_id}")
}

pub fn save_local_entity(
    vault: &SharedVault,
    account_id: &str,
    entity_type: &str,
    entity_id: &str,
    deleted: bool,
    payload: &Value,
) -> Result<(), EngineError> {
    let key = vault.memory_key().map_err(to_engine_error)?;
    let aad = entity_aad(entity_type, account_id, entity_id);
    let plain = serde_json::to_vec(payload)
        .map_err(|e| EngineError::new("ENCODE_ERROR", e.to_string()))?;
    let sealed = crate::vault::crypto::seal_random(&key, &plain, aad.as_bytes())
        .map_err(|e| EngineError::new("VAULT_CRYPTO", e.to_string()))?;
    vault
        .with_store(|store| {
            store.upsert_local_entity(
                account_id,
                entity_type,
                entity_id,
                deleted,
                Some(&sealed),
                Some(&aad),
            )
        })
        .map_err(to_engine_error)
}

pub fn load_local_entity(
    vault: &SharedVault,
    account_id: &str,
    entity_type: &str,
    entity_id: &str,
) -> Result<Option<Value>, EngineError> {
    let key = vault.memory_key().map_err(to_engine_error)?;
    let row = vault
        .with_store(|store| store.sealed_entity(account_id, entity_type, entity_id))
        .map_err(to_engine_error)?;
    let Some((deleted, sealed, aad)) = row else {
        return Ok(None);
    };
    if deleted {
        return Ok(None);
    }
    let (Some(blob), Some(aad_str)) = (sealed, aad) else {
        return Ok(None);
    };
    let plain = crate::vault::crypto::open_sealed(&key, &blob, aad_str.as_bytes())
        .map_err(|e| EngineError::new("VAULT_CRYPTO", e.to_string()))?;
    let parsed: Value = serde_json::from_slice(&plain)
        .map_err(|e| EngineError::new("DECODE_ERROR", e.to_string()))?;
    Ok(Some(parsed))
}

type EntityCacheKey = (String, String, String);

#[derive(Clone)]
struct CachedEntitiesOnly {
    fingerprint: (i64, i64, i64, i64, i64),
    key_bytes: crate::vault::crypto::SymmetricKey,
    items: Arc<Vec<Value>>,
}

#[derive(Clone)]
struct CachedEntitiesWithTombstones {
    fingerprint: (i64, i64, i64, i64, i64),
    key_bytes: crate::vault::crypto::SymmetricKey,
    items: Arc<Vec<(String, bool, Value, i64)>>,
}

fn entities_only_cache() -> &'static Mutex<HashMap<EntityCacheKey, CachedEntitiesOnly>> {
    static CACHE: OnceLock<Mutex<HashMap<EntityCacheKey, CachedEntitiesOnly>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn entities_tombstone_cache() -> &'static Mutex<HashMap<EntityCacheKey, CachedEntitiesWithTombstones>> {
    static CACHE: OnceLock<Mutex<HashMap<EntityCacheKey, CachedEntitiesWithTombstones>>> =
        OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn list_vault_entities_only(
    vault: &SharedVault,
    account_id: &str,
    entity_type: &str,
) -> Result<Arc<Vec<Value>>, EngineError> {
    let key = vault.memory_key().map_err(to_engine_error)?;
    let cache_key = (
        vault.db_path().to_string_lossy().into_owned(),
        account_id.to_owned(),
        entity_type.to_owned(),
    );
    let fingerprint = vault
        .with_store(|store| store.entities_fingerprint(account_id, entity_type, false))
        .map_err(to_engine_error)?;
    if let Ok(guard) = entities_only_cache().lock()
        && let Some(hit) = guard.get(&cache_key)
        && hit.fingerprint == fingerprint
        && hit.key_bytes == key
    {
        return Ok(Arc::clone(&hit.items));
    }

    let rows = vault
        .with_store(|store| store.list_sealed_entities(account_id, entity_type, false))
        .map_err(to_engine_error)?;
    let mut out = Vec::with_capacity(rows.len());
    for (_id, _deleted, sealed, aad, _updated_at) in rows {
        let (Some(blob), Some(aad_str)) = (sealed, aad) else {
            continue;
        };
        if let Ok(plain) = crate::vault::crypto::open_sealed(&key, &blob, aad_str.as_bytes())
            && let Ok(parsed) = serde_json::from_slice::<Value>(&plain)
        {
            out.push(parsed);
        }
    }
    let arc_out = Arc::new(out);
    if let Ok(mut guard) = entities_only_cache().lock() {
        if guard.len() >= 64 {
            guard.clear();
        }
        guard.insert(
            cache_key,
            CachedEntitiesOnly {
                fingerprint,
                key_bytes: key,
                items: Arc::clone(&arc_out),
            },
        );
    }
    Ok(arc_out)
}

fn list_vault_entities_with_tombstones(
    vault: &SharedVault,
    account_id: &str,
    entity_type: &str,
) -> Result<Arc<Vec<(String, bool, Value, i64)>>, EngineError> {
    let key = vault.memory_key().map_err(to_engine_error)?;
    let cache_key = (
        vault.db_path().to_string_lossy().into_owned(),
        account_id.to_owned(),
        entity_type.to_owned(),
    );
    let fingerprint = vault
        .with_store(|store| store.entities_fingerprint(account_id, entity_type, true))
        .map_err(to_engine_error)?;
    if let Ok(guard) = entities_tombstone_cache().lock()
        && let Some(hit) = guard.get(&cache_key)
        && hit.fingerprint == fingerprint
        && hit.key_bytes == key
    {
        return Ok(Arc::clone(&hit.items));
    }

    let rows = vault
        .with_store(|store| store.list_sealed_entities(account_id, entity_type, true))
        .map_err(to_engine_error)?;
    let mut out = Vec::with_capacity(rows.len());
    for (id, deleted, sealed, aad, updated_at) in rows {
        let parsed = match (sealed, aad) {
            (Some(blob), Some(aad_str)) => crate::vault::crypto::open_sealed(&key, &blob, aad_str.as_bytes())
                .ok()
                .and_then(|plain| serde_json::from_slice::<Value>(&plain).ok())
                .unwrap_or_else(|| json!({ "id": id })),
            _ => json!({ "id": id }),
        };
        out.push((id, deleted, parsed, updated_at));
    }
    let arc_out = Arc::new(out);
    if let Ok(mut guard) = entities_tombstone_cache().lock() {
        if guard.len() >= 64 {
            guard.clear();
        }
        guard.insert(
            cache_key,
            CachedEntitiesWithTombstones {
                fingerprint,
                key_bytes: key,
                items: Arc::clone(&arc_out),
            },
        );
    }
    Ok(arc_out)
}

pub fn list_local_entities(
    vault: &SharedVault,
    account_id: &str,
    entity_type: &str,
) -> Result<Vec<Value>, EngineError> {
    let mut by_id: std::collections::HashMap<String, (bool, Value, i64)> =
        std::collections::HashMap::new();
    let mut merge = |items: &[(String, bool, Value, i64)], mark_local: bool| {
        for (id, deleted, val, ts) in items {
            let should_insert = match by_id.get(id.as_str()) {
                Some((_, _, old_ts)) => *ts > *old_ts,
                None => true,
            };
            if should_insert {
                let mut cloned = val.clone();
                if mark_local {
                    cloned["origin"] = json!("local");
                }
                by_id.insert(id.clone(), (*deleted, cloned, *ts));
            }
        }
    };

    if let Some(companion) = vault.companion_local_vault() {
        if let Ok(local_items) = list_vault_entities_with_tombstones(&companion, "local", entity_type) {
            merge(&local_items, true);
        }
        if let Ok(acct_items) = list_vault_entities_with_tombstones(vault, account_id, entity_type) {
            merge(&acct_items, false);
        }
    } else {
        if let Ok(local_items) = list_vault_entities_with_tombstones(vault, "local", entity_type) {
            merge(&local_items, true);
        }
        if account_id != "local"
            && let Ok(acct_items) = list_vault_entities_with_tombstones(vault, account_id, entity_type)
        {
            merge(&acct_items, false);
        }
    }

    let mut out: Vec<(Value, i64)> = by_id
        .into_values()
        .filter(|(deleted, _, _)| !*deleted)
        .map(|(_, val, ts)| (val, ts))
        .collect();
    out.sort_by(|a, b| b.1.cmp(&a.1));
    Ok(out.into_iter().map(|(v, _)| v).collect())
}

/// Scans machine-universal filesystem skill directories (unrestricted across accounts)
/// and merges them with Vault skills so local MCP `skill_search`/`skill_get` sees everything.
fn scan_filesystem_skills() -> Vec<Value> {
    let mut roots: Vec<std::path::PathBuf> = Vec::new();
    let platform_skills = crate::platform_sdk::platform_data_root().join("skills");
    roots.push(platform_skills);
    let isolated_sandbox = std::env::var_os("MIPO_MEMORY_HOME").is_some()
        && std::env::var("MIPO_INCLUDE_HOME_SKILLS").as_deref() != Ok("1");
    if !isolated_sandbox
        && let Some(home) = dirs::home_dir()
    {
        for rel in [
            ".mipo/skills",
            ".claude/skills",
            ".codex/skills",
            ".cursor/skills",
            ".gemini/antigravity/skills",
        ] {
            roots.push(home.join(rel));
        }
    }
    let mut out = Vec::new();
    let mut seen_slugs: std::collections::HashSet<String> = std::collections::HashSet::new();
    for root in roots {
        let Ok(entries) = std::fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let skill_md = path.join("SKILL.md");
            if !skill_md.is_file() {
                continue;
            }
            let Some(slug) = path.file_name().and_then(|n| n.to_str()).map(str::trim) else {
                continue;
            };
            if slug.is_empty() || !seen_slugs.insert(slug.to_ascii_lowercase()) {
                continue;
            }
            let Ok(raw) = std::fs::read_to_string(&skill_md) else {
                continue;
            };
            if raw.len() > 256 * 1024 {
                continue;
            }
            let mut title = slug.to_owned();
            let mut description = String::new();
            if let Some(rest) = raw.strip_prefix("---\n").or_else(|| raw.strip_prefix("---\r\n"))
                && let Some(end) = rest.find("\n---")
            {
                for line in rest[..end].lines() {
                    if let Some((k, v)) = line.split_once(':') {
                        let key = k.trim().to_ascii_lowercase();
                        let val = v.trim().trim_matches('"').trim_matches('\'');
                        if key == "name" && !val.is_empty() {
                            title = val.to_owned();
                        } else if key == "description" && !val.is_empty() {
                            description = val.to_owned();
                        }
                    }
                }
            }
            out.push(json!({
                "id": format!("fs-skill-{slug}"),
                "slug": slug,
                "name": title,
                "title": title,
                "description": description,
                "content": raw,
                "body": raw,
                "project": "",
                "source": "filesystem",
                "local_path": skill_md.display().to_string(),
            }));
        }
    }
    out
}

fn list_unified_skills(vault: &SharedVault, account_id: &str) -> Result<Vec<Value>, EngineError> {
    let mut skills = list_local_entities(vault, account_id, "skill")?;
    let fs_skills = scan_filesystem_skills();
    let mut fs_map: HashMap<String, Value> = HashMap::new();
    for fs_s in &fs_skills {
        if let Some(slug) = skill_key_lowercase(fs_s) {
            fs_map.insert(slug, fs_s.clone());
        }
    }
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    for skill in &mut skills {
        hydrate_skill_from_fs(skill, &fs_map);
        if let Some(k) = skill_key_lowercase(skill) {
            seen.insert(k);
        }
    }
    for fs_skill in fs_skills {
        if let Some(slug) = skill_key_lowercase(&fs_skill)
            && seen.insert(slug)
        {
            skills.push(fs_skill);
        }
    }
    Ok(skills)
}

/// Best-effort mirror of online `skill.*` responses into local SQLCipher
/// `sync_entities` so users have immediate offline read/write continuity.
/// (Automation tasks are strictly local-only and never fetched from or uploaded to the cloud.)
pub fn mirror_online_entities(
    vault: &SharedVault,
    account_id: &str,
    tool: &str,
    response: &Value,
) {
    if !is_local_memory_ready(vault) {
        return;
    }
    match tool {
        "center.skills" | "skill.search" => {
            if let Some(arr) = response.get("skills").and_then(Value::as_array) {
                for skill in arr {
                    if let Some(id) = skill
                        .get("id")
                        .or_else(|| skill.get("slug"))
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                    {
                        let mut merged = skill.clone();
                        if !skill_has_body(&merged)
                            && let Ok(Some(existing)) = load_universal_entity(vault, account_id, "skill", id)
                            && let Some(obj) = merged.as_object_mut()
                        {
                            for field in ["body", "content", "files", "local_path"] {
                                if let Some(val) = existing.get(field)
                                    && !non_empty_str(Some(val)).is_empty()
                                {
                                    obj.entry(field.to_owned()).or_insert_with(|| val.clone());
                                } else if field == "files"
                                    && let Some(arr) = existing.get("files").filter(|f| f.as_array().is_some_and(|a| !a.is_empty()))
                                {
                                    obj.entry("files".to_owned()).or_insert_with(|| arr.clone());
                                }
                            }
                        }
                        let _ = save_local_entity(vault, account_id, "skill", id, false, &merged);
                    }
                }
            }
        }
        "skill.save" | "center.skill_save" | "skill.get" => {
            if let Some(skill) = response.get("skill")
                && let Some(id) = skill
                    .get("id")
                    .or_else(|| skill.get("slug"))
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
            {
                let _ = save_local_entity(vault, account_id, "skill", id, false, skill);
            }
        }
        "center.skill_delete" | "skill.delete" => {
            if let Some(id) = response.get("id").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                let _ = save_local_entity(vault, account_id, "skill", id, true, &json!({"id": id}));
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::Vault;
    use crate::vault::crypto::SymmetricKey;
    use crate::vault::keys::KeySource;
    use tempfile::tempdir;

    fn test_vault() -> (tempfile::TempDir, SharedVault) {
        let dir = tempdir().unwrap();
        let db = dir.path().join("vault-local.db");
        let key = SymmetricKey::from_bytes([13u8; 32]);
        let vault = Arc::new(Vault::new(db, KeySource::Ephemeral { key }));
        vault.unlock().unwrap();
        vault
            .with_store_background(|s| {
                s.meta_set("sync.enabled", "1")?;
                Ok(())
            })
            .unwrap();
        (dir, vault)
    }

    #[test]
    fn task_begin_returns_context_and_external_calls_are_token_compact() {
        let (_dir, vault) = test_vault();
        // Save a standing preference, an experience, and a related prior task.
        let _ = execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "mipo",
            "memory.save",
            &json!({
                "title": "Use compact MCP replies",
                "body": "Always keep MCP responses concise for external AI tools.",
                "kind": "preference",
                "project": "demo-proj",
                "importance": 9
            }),
            true,
        )
        .unwrap();
        let _ = execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "mipo",
            "memory.save",
            &json!({
                "title": "Hydrate skill bodies before coding",
                "body": "Check skill.get when vault only cached summary metadata. Full details preserved here.",
                "summary": "Check skill.get for full instructions.",
                "kind": "experience",
                "project": "demo-proj",
                "importance": 8
            }),
            true,
        )
        .unwrap();

        let begun = execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "codex",
            "task.begin",
            &json!({
                "project": "demo-proj",
                "title": "Optimize token usage",
                "details": "Restore task.begin context capsule and hydrate skill body.",
                "steps": ["Inspect", "Fix"]
            }),
            true,
        )
        .unwrap()
        .unwrap();
        let ctx = &begun["context"];
        assert!(ctx["preferences_and_decisions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["title"] == "Use compact MCP replies"));
        assert!(ctx["experiences"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["title"] == "Hydrate skill bodies before coding"));
        assert!(ctx["skill_hint"].as_str().unwrap().contains("skill.get"));

        let recalled = execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "codex",
            "memory.recall",
            &json!({ "query": "skill", "project": "demo-proj", "limit": 1 }),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(recalled["records"].as_array().unwrap().len(), 1);
        assert!(recalled["records"][0].get("applies_when").is_none());

        let searched = execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "codex",
            "memory.search",
            &json!({ "query": "compact", "project": "demo-proj" }),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(searched["hint"], "Call memory.get(id) for full body.");
    }

    #[test]
    fn skill_get_hydrates_from_filesystem_and_mirror_preserves_body() {
        let (dir, vault) = test_vault();
        let skill_dir = dir.path().join("fs-skills/hydrate-demo-skill");
        std::fs::create_dir_all(&skill_dir).unwrap();
        let skill_md = skill_dir.join("SKILL.md");
        std::fs::write(
            &skill_md,
            "---\nname: hydrate-demo-skill\ndescription: Debug backend issues\ntriggers:\n  - debug\n---\n\n# Steps\n1. Inspect logs.\n",
        )
        .unwrap();

        // Save vault skill with full body and local_path pointing to SKILL.md.
        save_universal_entity(
            &vault,
            "local",
            "skill",
            "skill-01",
            false,
            &json!({
                "id": "skill-01",
                "slug": "hydrate-demo-skill",
                "name": "hydrate-demo-skill",
                "description": "Debug backend issues",
                "body": "# Steps\n1. Inspect logs.\n",
                "content": "# Steps\n1. Inspect logs.\n",
                "local_path": skill_md.to_string_lossy(),
                "status": "verified"
            }),
        )
        .unwrap();

        // Mirror metadata-only summary: must NOT erase existing body or local_path!
        mirror_online_entities(
            &vault,
            "local",
            "skill.search",
            &json!({
                "skills": [{
                    "id": "skill-01",
                    "name": "hydrate-demo-skill",
                    "description": "Debug backend issues",
                    "size": 7917,
                    "status": "verified"
                }]
            }),
        );
        let preserved = load_universal_entity(&vault, "local", "skill", "skill-01")
            .unwrap()
            .unwrap();
        assert!(skill_has_body(&preserved));

        // Even if vault record has empty body, local_path hydration restores SKILL.md body on skill.get!
        save_universal_entity(
            &vault,
            "local",
            "skill",
            "skill-02",
            false,
            &json!({
                "id": "skill-02",
                "slug": "hydrate-demo-skill",
                "name": "hydrate-demo-skill-fs",
                "description": "Empty vault body with filesystem backing",
                "local_path": skill_md.to_string_lossy(),
                "status": "verified"
            }),
        )
        .unwrap();
        let got = execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "codex",
            "skill.get",
            &json!({ "name": "hydrate-demo-skill-fs" }),
            true,
        )
        .unwrap()
        .unwrap();
        assert!(got["skill"]["body"].as_str().unwrap().contains("Inspect logs."));
        assert!(got["skill"].get("content").is_none());

        // skill.search returns metadata only (no body/content) for external caller
        let listed = execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "codex",
            "skill.search",
            &json!({ "query": "hydrate-demo-skill", "limit": 5 }),
            true,
        )
        .unwrap()
        .unwrap();
        assert!(listed["skills"][0].get("body").is_none());
        assert!(listed["skills"][0].get("content").is_none());
    }

    #[test]
    fn local_memory_save_blocks_secrets_raw_logs_and_defaults_to_candidate() {
        let (_dir, vault) = test_vault();

        // 1. Secrets must be hard-rejected BEFORE writing to vault or sync queue.
        let bad_bodies = [
            format!(
                "Push using token {} right now",
                ["ghp_", "abcdefghijklmnopqrstuvwxyz0123456789"].concat()
            ),
            "password: hunter22supersecret".to_owned(),
            ["-----BEGIN ", "OPENSSH PRIVATE KEY-----\nAAAA"].concat(),
            "Cookie: session=abc123xyz".to_owned(),
        ];
        for bad_body in &bad_bodies {
            let err = execute_local_memory_tool(
                &vault,
                "",
                "local",
                "dev-1",
                "codex",
                "memory.save",
                &json!({
                    "title": "Should be rejected",
                    "body": bad_body,
                    "project": "sec-proj",
                }),
                true,
            )
            .unwrap_err();
            assert_eq!(err.code, "MEMORY_SENSITIVE_CONTENT");
        }

        // 2. Raw log dump rejected with MEMORY_LOW_VALUE.
        let raw_log = "2026-10-01 10:00:01 ERROR failed\n\
                       2026-10-01 10:00:02 ERROR failed\n\
                       2026-10-01 10:00:03 ERROR failed\n\
                       2026-10-01 10:00:04 ERROR failed\n\
                       2026-10-01 10:00:05 ERROR failed";
        let log_err = execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "codex",
            "memory.save",
            &json!({
                "title": "Raw server log dump",
                "body": raw_log,
                "project": "sec-proj",
            }),
            true,
        )
        .unwrap_err();
        assert_eq!(log_err.code, "MEMORY_LOW_VALUE");
        assert_eq!(local_memory_list_arc(&vault, "local", false).unwrap().len(), 0);

        // 3. Normal save defaults to verification = "candidate" and includes capture_analysis.
        let ok = execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "codex",
            "memory.save",
            &json!({
                "title": "Prefer SQLite WAL mode for concurrent reads",
                "body": "Always enable PRAGMA journal_mode = WAL with busy_timeout = 5000 before spawning reader connections.",
                "project": "sec-proj",
            }),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(ok["record"]["verification"], json!("candidate"));
        assert_eq!(ok["capture_analysis"]["accepted"], json!(true));
    }

    #[test]
    fn task_finish_auto_distills_experience_and_recalls_prior_tasks_with_digest() {
        let (_dir, vault) = test_vault();

        // Pre-existing legacy completed task saved with 0 memory records.
        save_local_task(
            &vault,
            "local",
            "legacy-task-01",
            &json!({
                "id": "legacy-task-01",
                "task_id": "legacy-task-01",
                "project": "quota-proj",
                "title": "Audit approval reject endpoint",
                "details": "Verified /api/approval/reject permission guard in backend controller.",
                "state": "sedimented",
                "completion_verified": true,
                "changed_area": "approval-controller",
                "detail": {
                    "changed_files": ["backend/src/routes/approval.rs"]
                },
                "validation_summary": "Integration test passed",
                "receipt": {
                    "result": "passed",
                    "primary": {
                        "summary": "Confirmed /api/approval/reject enforces role_admin check before state transition."
                    }
                },
                "updated_at": 1_700_000_000_000i64
            }),
        )
        .unwrap();

        // Day-1 recall surfaces the legacy 0-experience completed task right away.
        let day1_recall = execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "codex",
            "memory.recall",
            &json!({ "query": "approval reject", "project": "quota-proj", "limit": 5 }),
            true,
        )
        .unwrap()
        .unwrap();
        assert!(
            day1_recall["records"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["id"] == "task:legacy-task-01" && r["kind"] == "task"),
            "legacy completed task must be recalled before wide scans: {day1_recall}"
        );

        // Next task starts -> task.begin returns legacy task in prior_work_digest & related_tasks!
        let begun = execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "codex",
            "task.begin",
            &json!({
                "project": "quota-proj",
                "title": "Add bulk approval reject",
                "details": "Reuse existing approval reject role_admin checks.",
                "steps": ["Review approval.rs", "Implement batch endpoint"]
            }),
            true,
        )
        .unwrap()
        .unwrap();
        let tid = begun["task_id"].as_str().unwrap().to_owned();
        let ctx = &begun["context"];
        assert!(ctx["prior_work_digest"].as_str().unwrap().contains("legacy-task-01"));
        assert!(ctx["related_tasks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["task_id"] == "legacy-task-01"
                && t["changed_files"] == json!(["backend/src/routes/approval.rs"])));

        // Finish task WITHOUT explicit experiences -> auto-distills verified experience!
        let _ = execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "codex",
            "task.record",
            &json!({
                "task_id": tid,
                "completed_step": 0,
                "summary": "Verified role_admin middleware",
                "changed_files": ["backend/src/routes/approval.rs", "backend/src/routes/bulk.rs"]
            }),
            true,
        )
        .unwrap();
        let finished = execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "codex",
            "task.finish",
            &json!({
                "task_id": tid,
                "result": "passed",
                "changed_area": "bulk-approval",
                "validation_summary": "cargo test passed",
                "primary": {
                    "title": "Added batch approval reject endpoint",
                    "summary": "Shared role_admin validator extracted cleanly for batch rejection.",
                    "body": "Refactored role_admin check into shared guard so both single and bulk approval reject paths share identical authorization checks."
                }
            }),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(finished["receipt"]["auto_distilled_experience"], json!(true));
        assert!(finished["receipt"]["experiences_count"].as_u64().unwrap() >= 1);

        // Next task sees both the auto-distilled experience and changed_files in related_tasks & recall!
        let recall_after = execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "codex",
            "memory.recall",
            &json!({ "query": "role_admin batch", "project": "quota-proj", "limit": 5 }),
            true,
        )
        .unwrap()
        .unwrap();
        assert!(
            recall_after["records"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["kind"] == "experience"
                    && r["title"]
                        .as_str()
                        .unwrap_or("")
                        .contains("Added batch approval reject endpoint")),
            "auto-distilled experience must be recallable: {recall_after}"
        );
    }

    #[test]
    fn external_mcp_receipts_stay_compact_filter_irrelevant_skills_and_dedup_recall() {
        let (_dir, vault) = test_vault();

        // Save 2 skills: 1 matching Chinese CJK query ("跨境电商"), 1 completely unrelated ("taro-miniapp")
        save_universal_entity(
            &vault,
            "local",
            "skill",
            "sk-commerce",
            false,
            &json!({
                "id": "sk-commerce",
                "slug": "cb-sourcing-profit",
                "name": "cb-sourcing-profit",
                "description": "跨境电商 FBA 利润核算",
                "triggers": ["跨境电商", "fba"],
                "body": "# FBA Profit",
                "status": "verified"
            }),
        )
        .unwrap();
        save_universal_entity(
            &vault,
            "local",
            "skill",
            "sk-taro",
            false,
            &json!({
                "id": "sk-taro",
                "slug": "taro",
                "name": "taro",
                "description": "Build Taro WeChat mini programs",
                "triggers": ["taro", "miniapp"],
                "body": "# Taro",
                "status": "verified"
            }),
        )
        .unwrap();

        let begun = execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "codex",
            "task.begin",
            &json!({
                "project": "ecom-proj",
                "title": "跨境电商选品",
                "details": "核算跨境电商FBA首单利润和安全库存",
                "steps": ["选品", "测算"]
            }),
            true,
        )
        .unwrap()
        .unwrap();
        let begin_skills = begun["context"]["skills"].as_array().unwrap();
        assert!(begin_skills.iter().any(|s| s["name"] == "cb-sourcing-profit"));
        assert!(!begin_skills.iter().any(|s| s["name"] == "taro"));
        assert!(begun.get("details").is_none());

        let tid = begun["task_id"].as_str().unwrap().to_owned();
        let rec_reply = execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "codex",
            "task.record",
            &json!({ "task_id": tid, "completed_step": 0, "summary": "选品完成" }),
            true,
        )
        .unwrap()
        .unwrap();
        assert!(rec_reply["task"].get("records").is_none());
        assert!(rec_reply["task"].get("detail").is_none());
        assert!(rec_reply.get("entry").is_none());
        assert!(rec_reply.to_string().len() < 1200);

        let fin_reply = execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "codex",
            "task.finish",
            &json!({
                "task_id": tid,
                "result": "passed",
                "validation_summary": "Unit tests green",
                "primary": {
                    "title": "Finished e-commerce profit baseline",
                    "summary": "Verified FBA margin formula and 1688 sourcing cost."
                }
            }),
            true,
        )
        .unwrap()
        .unwrap();
        assert!(fin_reply["task"].get("records").is_none());
        assert!(fin_reply["task"].get("receipt").is_none());
        assert!(fin_reply["receipt"].get("steps").is_none());
        assert!(fin_reply.to_string().len() < 1200);

        // Save an experience for the same task and ensure recall deduplicates same-task records
        let recall = execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "codex",
            "memory.recall",
            &json!({ "query": "FBA margin", "project": "ecom-proj", "top_k": 10 }),
            true,
        )
        .unwrap()
        .unwrap();
        let recs = recall["records"].as_array().unwrap();
        let same_task_count = recs
            .iter()
            .filter(|r| {
                r.get("task_id").and_then(Value::as_str) == Some(tid.as_str())
                    || r.get("id").and_then(Value::as_str) == Some(&format!("task:{tid}"))
            })
            .count();
        assert!(same_task_count <= 1, "same-task records must deduplicate: {recall}");
    }

    #[test]
    fn compare_tasks_for_display_puts_unfinished_first_and_sorts_by_latest_timestamp_desc() {
        let mut items = vec![
            json!({
                "task_id": "done-new",
                "state": "sedimented",
                "created_at": 1_700_000_000_000_i64,
                "updated_at": 1_700_009_000_000_i64,
                "finished_at": 1_700_010_000_000_i64
            }),
            json!({
                "task_id": "open-old-sec",
                "state": "pending",
                "created_at": 1_700_001_000_i64,
                "updated_at": 1_700_002_000_i64
            }),
            json!({
                "task_id": "open-newer",
                "state": "pending",
                "created_at": 1_700_000_000_000_i64,
                "updated_at": 1_700_005_000_000_i64
            }),
            json!({
                "task_id": "blocked-mid",
                "state": "blocked",
                "auto_paused": true,
                "created_at": 1_700_003_000_000_i64,
                "updated_at": 1_700_003_000_000_i64
            }),
            json!({
                "task_id": "done-older",
                "state": "sedimented",
                "created_at": 1_700_008_000_000_i64,
                "updated_at": 1_700_008_500_000_i64
            }),
        ];
        items.sort_by(compare_tasks_for_display);
        let ids: Vec<&str> = items
            .iter()
            .filter_map(|v| v["task_id"].as_str())
            .collect();
        assert_eq!(
            ids,
            vec!["open-newer", "blocked-mid", "open-old-sec", "done-new", "done-older"]
        );

        let (_dir, vault) = test_vault();
        let old_abandoned = json!({
            "task_id": "old-abandoned",
            "title": "Old abandoned task",
            "state": "pending",
            "status": "active",
            "source_agent": "codex",
            "created_at": 1_700_000_000_000_i64,
            "updated_at": 1_700_001_000_000_i64,
            "detail": { "progress_logs": [] },
            "records": []
        });
        let paused = auto_pause_unverified_task(
            &vault,
            "local",
            old_abandoned,
            "unverified_idle",
            "paused",
            1_700_999_000_000_i64,
        )
        .unwrap();
        assert_eq!(paused["updated_at"], json!(1_700_001_000_000_i64));
        assert_eq!(paused["paused_at"], json!(1_700_999_000_000_i64));
    }

    #[test]
    fn dynamic_effort_policy_and_compact_external_payloads_work_universally() {
        let low = build_dynamic_effort_policy(
            "Fix README typo",
            "Update one spelling typo in README.",
            &[json!({"text": "Fix typo"})],
            "normal",
            &json!([]),
        );
        assert_eq!(low["mode"], "dynamic");
        assert_eq!(low["recommended_effort"], "low");
        assert_eq!(low["subagent_tier"], "fast");

        let med = build_dynamic_effort_policy(
            "Add status badge to card",
            "Wire badge visibility prop on settings card and verify UI rendering.",
            &[json!({"text": "Edit QML"}), json!({"text": "Update i18n"}), json!({"text": "Test"})],
            "normal",
            &json!([]),
        );
        assert_eq!(med["mode"], "dynamic");
        assert_eq!(med["recommended_effort"], "medium");
        assert_eq!(med["subagent_tier"], "balanced");

        let high = build_dynamic_effort_policy(
            "Debug cross-platform deadlock in sync protocol",
            "Investigate root cause of race condition across SQLite WAL and IPC worker.",
            &[json!({"text": "Reproduce"}), json!({"text": "Fix"})],
            "debug",
            &json!([]),
        );
        assert_eq!(high["mode"], "dynamic");
        assert_eq!(high["recommended_effort"], "high");
        assert_eq!(high["subagent_tier"], "deep");

        let (_dir, vault) = test_vault();
        let begin_res = execute_local_memory_tool(
            &vault,
            "http://127.0.0.1:27645",
            "local",
            "dev-1",
            "codex",
            "task.begin",
            &json!({
                "project": "Demo",
                "title": "Check daily summary status",
                "details": "Verify daily report status output.",
                "steps": ["Check status"]
            }),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(begin_res["effort_policy"]["mode"], "dynamic");
        assert_eq!(begin_res["effort_policy"]["recommended_effort"], "low");
        let tid = begin_res["task_id"].as_str().unwrap().to_owned();

        let fin_res = execute_local_memory_tool(
            &vault,
            "http://127.0.0.1:27645",
            "local",
            "dev-1",
            "codex",
            "task.finish",
            &json!({
                "task_id": tid,
                "result": "passed",
                "primary": { "title": "Checked status", "body": "All green." }
            }),
            true,
        )
        .unwrap()
        .unwrap();
        assert!(
            fin_res["context_hygiene"]
                .as_str()
                .is_some_and(|s| s.contains("fresh chat") || s.contains("compact")),
            "expected context_hygiene hint on finish: {fin_res}"
        );
    }
}
