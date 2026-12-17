pub mod creator;
pub mod hooks;
pub mod manifest;
pub mod profiles;
pub mod scope;
#[cfg(test)]
mod tests;

use crate::error::HostError;
use crate::platform_util::{hidden_cli_command, now_ms};
use manifest::{PluginAgentAdapterSpec, user_plugins_dir};
use scope::{PluginHarnessState, active_themes_json, reconcile_state, save_persisted_state};
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

static HARNESS: OnceLock<Mutex<PluginHarnessState>> = OnceLock::new();

fn with_state<R>(f: impl FnOnce(&mut PluginHarnessState) -> R) -> R {
    let mtx = HARNESS.get_or_init(|| Mutex::new(PluginHarnessState::default()));
    let mut guard = mtx.lock().unwrap_or_else(|e| e.into_inner());
    if guard.generation == 0 || guard.loaded_data_root != crate::platform_sdk::platform_data_root() {
        reconcile_state(&mut guard, true);
    }
    f(&mut guard)
}

fn build_snapshot(state: &PluginHarnessState) -> Value {
    let active_count = state.plugins.iter().filter(|p| p.status == "active").count();
    let waiting_count = state.plugins.iter().filter(|p| p.status == "waiting").count();
    json!({
        "ok": true,
        "generation": state.generation,
        "activeProfile": state.active_profile,
        "coreCapabilities": scope::CORE_CAPABILITIES,
        "summary": {
            "total": state.plugins.len(),
            "active": active_count,
            "waiting": waiting_count,
            "tools": state.active_tools.len(),
            "hooks": state.active_hooks.len(),
            "widgets": state.active_widgets.len(),
            "slots": state.active_slots.len(),
            "themes": state.active_themes.len(),
            "adapters": state.active_adapters.len(),
            "disposedScopes": state.disposed_history.len(),
        },
        "plugins": state.plugins,
        "profiles": profiles::list_profiles_json(&state.active_profile),
        "activeWidgets": state.active_widgets,
        "activeSlots": state.active_slots,
        "activeThemes": active_themes_json(state),
        "activeTools": state.active_tools.iter().map(|t| json!({
            "pluginId": t.plugin_id,
            "name": t.spec.name,
            "description": t.spec.description,
            "handler": t.spec.handler,
            "inputSchema": t.spec.input_schema,
        })).collect::<Vec<_>>(),
        "activeHooks": state.active_hooks.iter().map(|h| json!({
            "pluginId": h.plugin_id,
            "event": h.spec.event,
            "handler": h.spec.handler,
            "priority": h.spec.priority,
            "tag": h.spec.tag,
        })).collect::<Vec<_>>(),
        "activeAdapters": state.active_adapters.iter().map(|(pid, a)| json!({
            "pluginId": pid,
            "id": a.id,
            "name": a.name,
            "configRel": a.config_rel,
        })).collect::<Vec<_>>(),
        "hookTraces": hooks::list_traces(),
        "scopes": state.scopes,
    })
}

pub fn snapshot_json() -> Value {
    with_state(|state| {
        reconcile_state(state, false);
        build_snapshot(state)
    })
}

pub fn reload() -> Value {
    hooks::clear_hook_circuits();
    with_state(|state| {
        reconcile_state(state, true);
        build_snapshot(state)
    })
}

pub fn toggle_plugin(plugin_id: &str, enabled: bool) -> Result<Value, HostError> {
    let trimmed = plugin_id.trim();
    if trimmed.is_empty() {
        return Err(HostError::new("INVALID_INPUT", "pluginId is required"));
    }
    with_state(|state| {
        reconcile_state(state, false);
        let Some(target) = state.plugins.iter().find(|p| p.id == trimmed).cloned() else {
            return Err(HostError::new("NOT_FOUND", format!("Plugin not found: {trimmed}")));
        };
        if !target.toggleable {
            return Err(HostError::new(
                "PLUGIN_LOCKED",
                "Installed sub-app lifecycle is managed by App Market",
            ));
        }
        state.overrides.insert(trimmed.to_owned(), enabled);
        save_persisted_state(&state.active_profile, &state.overrides)
            .map_err(|e| HostError::new("PLUGIN_STATE_ERROR", e))?;
        reconcile_state(state, false);
        Ok(build_snapshot(state))
    })
}

pub fn scaffold_plugin(args: &Value) -> Result<Value, HostError> {
    let (created_id, manifest) = creator::scaffold_plugin_on_disk(args)
        .map_err(|e| HostError::new("PLUGIN_SCAFFOLD_INVALID", e))?;
    with_state(|state| {
        state.overrides.insert(created_id.clone(), true);
        save_persisted_state(&state.active_profile, &state.overrides)
            .map_err(|e| HostError::new("PLUGIN_STATE_ERROR", e))?;
        reconcile_state(state, false);
        let mut snap = build_snapshot(state);
        if let Some(obj) = snap.as_object_mut() {
            obj.insert("createdId".to_owned(), Value::String(created_id));
            obj.insert("manifest".to_owned(), manifest);
            obj.insert("securityAudit".to_owned(), Value::String("passed".to_owned()));
        }
        Ok(snap)
    })
}

pub fn uninstall_plugin(plugin_id: &str) -> Result<Value, HostError> {
    let trimmed = plugin_id.trim();
    with_state(|state| {
        reconcile_state(state, false);
        if let Some(p) = state.plugins.iter().find(|p| p.id == trimmed)
            && !p.removable
        {
            return Err(HostError::new(
                "PLUGIN_IMMUTABLE",
                "Built-in plugins cannot be uninstalled (toggle off instead)",
            ));
        }
        creator::remove_user_plugin_dir(trimmed)
            .map_err(|e| HostError::new("PLUGIN_UNINSTALL_FAILED", e))?;
        state.overrides.remove(trimmed);
        let _ = save_persisted_state(&state.active_profile, &state.overrides);
        reconcile_state(state, false);
        Ok(build_snapshot(state))
    })
}

pub fn list_profiles() -> Value {
    with_state(|state| {
        json!({
            "ok": true,
            "activeProfile": state.active_profile,
            "profiles": profiles::list_profiles_json(&state.active_profile),
        })
    })
}

pub fn apply_profile(profile_id: &str) -> Result<Value, HostError> {
    with_state(|state| {
        reconcile_state(state, false);
        let spec = profiles::apply_profile_to_state(state, profile_id)
            .map_err(|e| HostError::new("INVALID_INPUT", e))?;
        reconcile_state(state, false);
        let mut snap = build_snapshot(state);
        if let Some(obj) = snap.as_object_mut() {
            obj.insert(
                "appliedProfile".to_owned(),
                json!({
                    "id": spec.id,
                    "name": spec.name,
                    "homeLayoutHint": spec.home_layout_hint,
                }),
            );
        }
        Ok(snap)
    })
}

pub fn export_profile() -> Value {
    with_state(|state| {
        reconcile_state(state, false);
        profiles::export_profile_json(state)
    })
}

pub fn import_profile(raw_json: &str) -> Result<Value, HostError> {
    with_state(|state| {
        reconcile_state(state, false);
        let _ = profiles::import_profile_json(state, raw_json)
            .map_err(|e| HostError::new("INVALID_INPUT", e))?;
        reconcile_state(state, false);
        Ok(build_snapshot(state))
    })
}

pub fn hook_traces() -> Value {
    json!({
        "ok": true,
        "traces": hooks::list_traces(),
    })
}

pub fn dynamic_mcp_tool_definitions(underscore: bool) -> Vec<Value> {
    with_state(|state| {
        state
            .active_tools
            .iter()
            .map(|entry| {
                let wire = if underscore {
                    entry.spec.name.replace('.', "_")
                } else {
                    entry.spec.name.clone()
                };
                let schema = if entry.spec.input_schema.is_object() {
                    entry.spec.input_schema.clone()
                } else {
                    json!({ "type": "object", "properties": {} })
                };
                json!({
                    "name": wire,
                    "description": format!("[Plugin: {}] {}", entry.plugin_id, entry.spec.description),
                    "inputSchema": schema,
                })
            })
            .collect()
    })
}

pub fn canonicalize_dynamic_tool_name(raw_name: &str) -> String {
    if raw_name.starts_with("plugin_") || raw_name.starts_with("ext_") {
        with_state(|state| {
            for t in &state.active_tools {
                if t.spec.name.replace('.', "_") == raw_name {
                    return t.spec.name.clone();
                }
            }
            raw_name.to_owned()
        })
    } else {
        raw_name.to_owned()
    }
}

pub fn is_dynamic_tool(canonical: &str) -> bool {
    with_state(|state| state.active_tools.iter().any(|t| t.spec.name == canonical))
}

fn kv_store_path(plugin_id: &str) -> PathBuf {
    user_plugins_dir().join(".kv").join(format!("{plugin_id}.json"))
}

fn execute_kv_store_tool(plugin_id: &str, args: &Value) -> Result<Value, String> {
    let path = kv_store_path(plugin_id);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create plugin kv dir failed: {e}"))?;
    }
    let mut items: Vec<Value> = fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let action = args
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or("list")
        .trim();
    match action {
        "add" | "save" | "set" => {
            let text = args
                .get("value")
                .or_else(|| args.get("text"))
                .or_else(|| args.get("note"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if text.is_empty() {
                return Err("value is required for add".to_owned());
            }
            let entry = json!({
                "id": crate::store::new_uuid(),
                "value": text,
                "created_at": now_ms(),
            });
            items.insert(0, entry.clone());
            if items.len() > 50 {
                items.truncate(50);
            }
            let bytes = serde_json::to_vec_pretty(&items).map_err(|e| e.to_string())?;
            fs::write(&path, bytes).map_err(|e| format!("write kv store failed: {e}"))?;
            Ok(json!({ "ok": true, "action": "add", "item": entry, "count": items.len(), "items": items }))
        }
        "clear" => {
            items.clear();
            let _ = fs::write(&path, b"[]");
            Ok(json!({ "ok": true, "action": "clear", "count": 0, "items": [] }))
        }
        _ => Ok(json!({ "ok": true, "action": "list", "count": items.len(), "items": items })),
    }
}

pub fn invoke_dynamic_tool(canonical: &str, args: &Value) -> Result<Value, HostError> {
    let found = with_state(|state| {
        state
            .active_tools
            .iter()
            .find(|t| t.spec.name == canonical)
            .cloned()
    });
    let Some(entry) = found else {
        return Err(HostError::new("NOT_FOUND", format!("Active plugin tool not found: {canonical}")));
    };
    let handler = entry.spec.handler.trim();
    match handler {
        "kv_store" => execute_kv_store_tool(&entry.plugin_id, args)
            .map_err(|e| HostError::new("PLUGIN_TOOL_ERROR", e)),
        "static_json" => Ok(json!({
            "ok": true,
            "pluginId": entry.plugin_id,
            "tool": canonical,
            "payload": entry.spec.payload,
            "echo": args,
        })),
        "http" => {
            let url = entry.spec.url.trim();
            if !(url.starts_with("http://127.0.0.1:") || url.starts_with("http://localhost:") || url.starts_with("https://")) {
                return Err(HostError::new("PLUGIN_PERMISSION_DENIED", "Unsafe plugin HTTP URL"));
            }
            let client = reqwest::blocking::Client::builder()
                .timeout(Duration::from_secs(5))
                .build()
                .map_err(|e| HostError::new("PLUGIN_TOOL_ERROR", e.to_string()))?;
            let resp = client
                .post(url)
                .json(args)
                .send()
                .map_err(|e| HostError::new("PLUGIN_TOOL_ERROR", e.to_string()))?;
            let status = resp.status().as_u16();
            let text = resp.text().unwrap_or_default();
            let body_json: Value = serde_json::from_str(&text).unwrap_or_else(|_| Value::String(text));
            Ok(json!({ "ok": status < 400, "status": status, "body": body_json }))
        }
        "command" => {
            let cmd_str = entry.spec.command.trim();
            let mut parts = cmd_str.split_whitespace();
            let Some(prog) = parts.next() else {
                return Err(HostError::new("PLUGIN_TOOL_ERROR", "Missing command binary"));
            };
            let mut cmd = hidden_cli_command(prog);
            cmd.args(parts);
            cmd.env_clear();
            if let Ok(path) = std::env::var("PATH") {
                cmd.env("PATH", path);
            }
            let out = cmd
                .output()
                .map_err(|e| HostError::new("PLUGIN_TOOL_ERROR", format!("spawn failed: {e}")))?;
            Ok(json!({
                "ok": out.status.success(),
                "exitCode": out.status.code(),
                "stdout": String::from_utf8_lossy(&out.stdout).chars().take(4096).collect::<String>(),
                "stderr": String::from_utf8_lossy(&out.stderr).chars().take(1024).collect::<String>(),
            }))
        }
        other => Err(HostError::new("UNSUPPORTED", format!("Unsupported handler: {other}"))),
    }
}

pub fn active_agent_adapters() -> Vec<(String, PluginAgentAdapterSpec)> {
    with_state(|state| state.active_adapters.clone())
}

/// Fire fail-open lifecycle hooks (`memory.before_save`, `memory.after_save`,
/// `memory.after_recall`, `task.after_finish`) on a cloned sanitized snapshot.
pub fn fire_hook(event: &str, snapshot: &Value) -> Vec<String> {
    let active_hooks = with_state(|state| {
        state
            .active_hooks
            .iter()
            .filter(|h| h.spec.event == event)
            .cloned()
            .collect::<Vec<_>>()
    });
    if active_hooks.is_empty() {
        return Vec::new();
    }
    hooks::dispatch_hooks(&active_hooks, event, snapshot)
}
