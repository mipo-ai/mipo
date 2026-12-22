pub mod creator;
pub mod hooks;
pub mod manifest;
pub mod profiles;
pub mod scope;
#[cfg(feature = "commercial-sync")]
pub mod worker;

#[cfg(not(feature = "commercial-sync"))]
pub mod worker {
    use serde_json::{Value, json};

    pub const AUTOMATION_PLUGIN_ID: &str = "mipo.plugin.ai-video-studio";

    pub fn stop() {}

    pub fn status(
        _signed_in: bool,
        _account_id: Option<&str>,
        _account_email: Option<&str>,
        _plugin_enabled: bool,
    ) -> Value {
        json!({
            "ok": true,
            "supported": false,
            "running": false,
            "signedIn": false,
            "pluginEnabled": false,
            "reason": "AUTOMATION_UNAVAILABLE_IN_EDITION",
        })
    }

    pub fn ensure(
        signed_in: bool,
        account_id: Option<&str>,
        account_email: Option<&str>,
        plugin_enabled: bool,
    ) -> Value {
        status(signed_in, account_id, account_email, plugin_enabled)
    }

    pub fn reconcile(
        _signed_in: bool,
        _account_id: Option<&str>,
        _account_email: Option<&str>,
        _plugin_enabled: bool,
    ) {
    }
}
#[cfg(test)]
mod tests;

use crate::error::HostError;
use crate::platform_util::{hidden_cli_command, now_ms};
use manifest::{PluginAgentAdapterSpec, discover_all_plugins, user_plugins_dir};
use scope::{
    PluginHarnessState, PluginVisibilityPolicy, PluginVisibilitySnapshot, active_themes_json,
    clear_visibility_file, reconcile_state, save_persisted_state, save_visibility_snapshot,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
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

fn empty_disabled_snapshot() -> Value {
    json!({
        "ok": true,
        "supported": false,
        "generation": 0,
        "activeProfile": "opensource-core",
        "coreCapabilities": [],
        "summary": {
            "total": 0, "active": 0, "waiting": 0,
            "tools": 0, "hooks": 0, "widgets": 0, "slots": 0,
            "themes": 0, "adapters": 0, "disposedScopes": 0
        },
        "plugins": [],
        "profiles": [],
        "activeWidgets": [],
        "activeSlots": [],
        "activeThemes": [],
        "activeTools": [],
        "activeHooks": [],
        "activeAdapters": [],
        "hookTraces": [],
        "scopes": [],
    })
}

pub fn snapshot_json() -> Value {
    if !crate::capabilities::has_plugin_system() {
        return empty_disabled_snapshot();
    }
    with_state(|state| {
        reconcile_state(state, false);
        build_snapshot(state)
    })
}

pub fn reload() -> Value {
    if !crate::capabilities::has_plugin_system() {
        return empty_disabled_snapshot();
    }
    hooks::clear_hook_circuits();
    with_state(|state| {
        reconcile_state(state, true);
        build_snapshot(state)
    })
}

pub fn plugin_dir(plugin_id: &str) -> Option<PathBuf> {
    if !crate::capabilities::has_plugin_system() {
        return None;
    }
    let from_state = with_state(|state| {
        state
            .plugins
            .iter()
            .find(|p| p.id == plugin_id && !p.dir.trim().is_empty())
            .map(|p| PathBuf::from(&p.dir))
    });
    if let Some(p) = from_state
        && p.is_dir()
    {
        return Some(p);
    }
    discover_all_plugins()
        .into_iter()
        .find(|p| p.id == plugin_id)
        .map(|p| p.dir)
}

pub fn is_plugin_enabled(plugin_id: &str) -> bool {
    if !crate::capabilities::has_plugin_system() {
        return false;
    }
    with_state(|state| {
        reconcile_state(state, false);
        if let Some(p) = state.plugins.iter().find(|p| p.id == plugin_id) {
            return p.enabled && p.status != "disabled";
        }
        // Built-in automation worker backs the top-level Official Automation Center;
        // if omitted from Plugin Center solely due to defaultHidden=true without an explicit
        // user disable or explicit per-plugin deny policy, allow it to run for signed-in users.
        if plugin_id == worker::AUTOMATION_PLUGIN_ID {
            let persisted = scope::load_persisted_state();
            if persisted.overrides.get(plugin_id) == Some(&false) {
                return false;
            }
            if state.visibility.enforced && !state.visibility.viewer_is_admin {
                if let Some(pol) = state.visibility.policies.get(plugin_id) {
                    if pol.visible_to_me == Some(false)
                        || !pol.store_visible
                        || pol.visibility_scope == "hidden"
                    {
                        return false;
                    }
                }
            }
            return true;
        }
        false
    })
}

fn parse_policy_obj(v: &Value) -> PluginVisibilityPolicy {
    let raw_scope = v
        .get("visibilityScope")
        .or_else(|| v.get("visibility_scope"))
        .and_then(Value::as_str)
        .unwrap_or("hidden")
        .trim()
        .to_owned();
    let visibility_scope = match raw_scope.as_str() {
        "all" | "specific" | "hidden" => raw_scope,
        _ => "hidden".to_owned(),
    };
    let store_visible = v
        .get("storeVisible")
        .or_else(|| v.get("store_visible"))
        .and_then(Value::as_bool)
        .unwrap_or(visibility_scope != "hidden");
    let visible_users: Vec<String> = v
        .get("visibleUsers")
        .or_else(|| v.get("visible_users"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let visible_to_me = v
        .get("visibleToMe")
        .or_else(|| v.get("visible_to_me"))
        .and_then(Value::as_bool);
    let updated_at = v
        .get("updatedAt")
        .or_else(|| v.get("updated_at"))
        .and_then(Value::as_i64);
    PluginVisibilityPolicy {
        store_visible,
        visibility_scope,
        visible_users,
        visible_to_me,
        updated_at,
    }
}

pub fn apply_server_visibility(payload: &Value) -> Value {
    let default_hidden = payload
        .get("defaultHidden")
        .or_else(|| payload.get("default_hidden"))
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let viewer = payload.get("viewer");
    let viewer_username = viewer
        .and_then(|v| v.get("username"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let viewer_is_admin = viewer
        .and_then(|v| v.get("isAdmin").or_else(|| v.get("is_admin")))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mut policies = BTreeMap::new();
    if let Some(arr) = payload.get("policies").and_then(Value::as_array) {
        for item in arr {
            let pid = item
                .get("pluginId")
                .or_else(|| item.get("plugin_id"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if pid.is_empty() {
                continue;
            }
            policies.insert(pid.to_owned(), parse_policy_obj(item));
        }
    }
    let snapshot = PluginVisibilitySnapshot {
        enforced: true,
        default_hidden,
        viewer_username,
        viewer_is_admin,
        policies,
    };
    with_state(|state| {
        state.visibility = snapshot.clone();
        let _ = save_visibility_snapshot(&state.visibility);
        reconcile_state(state, false);
        build_snapshot(state)
    })
}

pub fn apply_single_policy_update(payload: &Value) {
    let plugin_id = payload
        .get("pluginId")
        .or_else(|| payload.get("plugin_id"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_owned();
    if plugin_id.is_empty() {
        return;
    }
    let policy_val = payload.get("policy").unwrap_or(payload);
    let mut pol = parse_policy_obj(policy_val);
    with_state(|state| {
        // Recompute viewer visibility when admin updates policy in-place.
        if state.visibility.enforced {
            let visible = if !pol.store_visible || pol.visibility_scope == "hidden" {
                false
            } else if pol.visibility_scope == "all" {
                true
            } else if pol.visibility_scope == "specific" {
                state.visibility.viewer_is_admin
                    || (!state.visibility.viewer_username.is_empty()
                        && pol
                            .visible_users
                            .iter()
                            .any(|u| u.eq_ignore_ascii_case(&state.visibility.viewer_username)))
            } else {
                false
            };
            pol.visible_to_me = Some(visible);
            state.visibility.policies.insert(plugin_id, pol);
            let _ = save_visibility_snapshot(&state.visibility);
            reconcile_state(state, false);
        }
    });
}

pub fn clear_server_visibility() {
    clear_visibility_file();
    with_state(|state| {
        state.visibility = PluginVisibilitySnapshot::default();
        reconcile_state(state, false);
    });
}

fn plugin_metadata_json(plugin: &manifest::LoadedPlugin) -> Value {
    let mut badges = Vec::new();
    if !plugin.contributes.widgets.is_empty() {
        badges.push("Widget");
    }
    if !plugin.contributes.ui_slots.is_empty() {
        badges.push("UI Slot");
    }
    if !plugin.contributes.mcp_tools.is_empty() {
        badges.push("MCP Tool");
    }
    if !plugin.contributes.hooks.is_empty() {
        badges.push("Hook");
    }
    if !plugin.contributes.themes.is_empty() {
        badges.push("Theme");
    }
    if !plugin.contributes.agent_adapters.is_empty() {
        badges.push("Agent");
    }
    if !plugin.contributes.skills.is_empty() {
        badges.push("Skill");
    }
    json!({
        "id": plugin.id,
        "name": plugin.name,
        "description": plugin.description,
        "version": plugin.version,
        "source": plugin.source,
        "kind": plugin.kind,
        "capabilityBadges": badges,
        "requires": plugin.requires,
    })
}

fn default_policy_json() -> Value {
    json!({
        "storeVisible": false,
        "visibilityScope": "hidden",
        "visibleUsers": [],
        "updatedAt": Value::Null,
    })
}

/// Merge locally discovered built-in plugins with backend persisted `plugin_policies`
/// so Admin Console can manage visibility for every official plugin (defaulting to hidden).
pub fn admin_manageable_plugins_json(server_res: &Value) -> Value {
    let mut server_map: BTreeMap<String, Value> = BTreeMap::new();
    if let Some(arr) = server_res.get("plugins").and_then(Value::as_array) {
        for item in arr {
            let pid = item
                .get("pluginId")
                .or_else(|| item.get("plugin_id"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if pid.is_empty() {
                continue;
            }
            if let Some(pol) = item.get("policy") {
                server_map.insert(pid.to_owned(), pol.clone());
            }
        }
    }

    let discovered = discover_all_plugins();
    let mut out = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for plugin in discovered {
        if plugin.source != "builtin" {
            continue;
        }
        seen.insert(plugin.id.clone());
        let policy = server_map
            .remove(&plugin.id)
            .unwrap_or_else(default_policy_json);
        out.push(json!({
            "plugin": plugin_metadata_json(&plugin),
            "policy": policy,
        }));
    }
    for (pid, policy) in server_map {
        if seen.contains(&pid) {
            continue;
        }
        out.push(json!({
            "plugin": {
                "id": pid,
                "name": pid,
                "description": "",
                "version": "",
                "source": "server",
                "kind": "plugin",
                "capabilityBadges": [],
                "requires": [],
            },
            "policy": policy,
        }));
    }
    out.sort_by(|a, b| {
        let aid = a["plugin"]["id"].as_str().unwrap_or("");
        let bid = b["plugin"]["id"].as_str().unwrap_or("");
        aid.cmp(bid)
    });
    json!({
        "ok": true,
        "plugins": out,
    })
}

pub fn enrich_admin_plugin_policy_reply(server_reply: &Value) -> Value {
    let pid = server_reply
        .get("pluginId")
        .or_else(|| server_reply.get("plugin_id"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let discovered = discover_all_plugins();
    let plugin_meta = discovered
        .iter()
        .find(|p| p.id == pid)
        .map(plugin_metadata_json)
        .unwrap_or_else(|| {
            json!({
                "id": pid,
                "name": pid,
                "description": "",
                "version": "",
                "source": "server",
                "kind": "plugin",
                "capabilityBadges": [],
                "requires": [],
            })
        });
    json!({
        "pluginId": pid,
        "plugin": plugin_meta,
        "policy": server_reply.get("policy").cloned().unwrap_or_else(default_policy_json),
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
    if !crate::capabilities::has_plugin_system() {
        return Vec::new();
    }
    with_state(|state| state.active_adapters.clone())
}

/// Fire fail-open lifecycle hooks (`memory.before_save`, `memory.after_save`,
/// `memory.after_recall`, `task.after_finish`) on a cloned sanitized snapshot.
pub fn fire_hook(event: &str, snapshot: &Value) -> Vec<String> {
    if !crate::capabilities::has_plugin_system() {
        return Vec::new();
    }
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
