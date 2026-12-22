use super::manifest::{
    LoadedPlugin, PluginAgentAdapterSpec, PluginHookSpec, PluginMcpToolSpec, PluginThemeSpec,
    discover_all_plugins, user_plugins_dir,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

pub const CORE_CAPABILITIES: &[&str] = &[
    "service.memory.read",
    "service.memory.write",
    "service.tasks",
    "service.skills",
    "service.mcp",
    "service.theme",
    "service.ui.slots",
    "service.agents",
];

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PersistedPluginState {
    pub profile: String,
    pub overrides: BTreeMap<String, bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PluginVisibilityPolicy {
    #[serde(alias = "store_visible")]
    pub store_visible: bool,
    #[serde(alias = "visibility_scope")]
    pub visibility_scope: String,
    #[serde(alias = "visible_users")]
    pub visible_users: Vec<String>,
    #[serde(alias = "visible_to_me")]
    pub visible_to_me: Option<bool>,
    #[serde(alias = "updated_at")]
    pub updated_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PluginVisibilitySnapshot {
    pub enforced: bool,
    pub default_hidden: bool,
    pub viewer_username: String,
    pub viewer_is_admin: bool,
    pub policies: BTreeMap<String, PluginVisibilityPolicy>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ActiveWidgetEntry {
    pub plugin_id: String,
    pub id: String,
    pub title: String,
    pub description: String,
    pub entry_url: String,
    pub size: String,
    pub action_tool: String,
    pub action_label: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ActiveSlotEntry {
    pub plugin_id: String,
    pub slot: String,
    pub id: String,
    pub title: String,
    pub badge: String,
    pub action_route: String,
    pub action_tool: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ActiveHookEntry {
    pub plugin_id: String,
    pub spec: PluginHookSpec,
}

#[derive(Debug, Clone, Serialize)]
pub struct ActiveToolEntry {
    pub plugin_id: String,
    pub spec: PluginMcpToolSpec,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScopeHandle {
    pub plugin_id: String,
    pub generation: u64,
    pub disposed: bool,
    pub registered_tools: Vec<String>,
    pub registered_hooks: usize,
    pub registered_widgets: usize,
    pub registered_slots: usize,
    pub registered_themes: usize,
    pub registered_adapters: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResolvedPluginView {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub kind: String,
    pub source: String,
    pub trust_tier: String,
    pub removable: bool,
    pub toggleable: bool,
    pub enabled: bool,
    pub status: String, // "active" | "waiting" | "disabled"
    pub provides: Vec<String>,
    pub requires: Vec<String>,
    pub missing_requires: Vec<String>,
    pub capability_badges: Vec<String>,
    pub dir: String,
    pub generation: u64,
    pub visibility_scope: String,
}

#[derive(Debug, Default)]
pub struct PluginHarnessState {
    pub generation: u64,
    pub active_profile: String,
    pub overrides: BTreeMap<String, bool>,
    pub visibility: PluginVisibilitySnapshot,
    pub plugins: Vec<ResolvedPluginView>,
    pub scopes: Vec<ScopeHandle>,
    pub disposed_history: Vec<ScopeHandle>,
    pub active_tools: Vec<ActiveToolEntry>,
    pub active_hooks: Vec<ActiveHookEntry>,
    pub active_widgets: Vec<ActiveWidgetEntry>,
    pub active_slots: Vec<ActiveSlotEntry>,
    pub active_themes: Vec<(String, PluginThemeSpec)>,
    pub active_adapters: Vec<(String, PluginAgentAdapterSpec)>,
    pub loaded_data_root: PathBuf,
}

pub fn state_file_path() -> PathBuf {
    user_plugins_dir().join("state.json")
}

pub fn visibility_policy_file_path() -> PathBuf {
    user_plugins_dir().join("visibility-policy.json")
}

pub fn load_visibility_snapshot() -> PluginVisibilitySnapshot {
    let path = visibility_policy_file_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return PluginVisibilitySnapshot::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save_visibility_snapshot(snapshot: &PluginVisibilitySnapshot) -> Result<(), String> {
    let path = visibility_policy_file_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create plugin dir failed: {e}"))?;
    }
    let json_bytes = serde_json::to_vec_pretty(snapshot).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json_bytes).map_err(|e| format!("write plugin visibility failed: {e}"))?;
    fs::rename(&tmp, &path).map_err(|e| format!("commit plugin visibility failed: {e}"))?;
    Ok(())
}

pub fn clear_visibility_file() {
    let _ = fs::remove_file(visibility_policy_file_path());
}

pub fn is_plugin_visible(plugin: &LoadedPlugin, vis: &PluginVisibilitySnapshot) -> bool {
    if !vis.enforced {
        return true;
    }
    // Installed sub-apps are already governed by App Market app_policies.
    if plugin.source == "installed_app" {
        return true;
    }
    if let Some(policy) = vis.policies.get(&plugin.id) {
        if let Some(v) = policy.visible_to_me {
            return v;
        }
        if !policy.store_visible || policy.visibility_scope == "hidden" {
            return false;
        }
        if policy.visibility_scope == "all" {
            return true;
        }
        if policy.visibility_scope == "specific" {
            if vis.viewer_is_admin {
                return true;
            }
            let me = vis.viewer_username.trim();
            return !me.is_empty()
                && policy
                    .visible_users
                    .iter()
                    .any(|u| u.eq_ignore_ascii_case(me));
        }
        return false;
    }
    if plugin.source == "builtin" {
        !vis.default_hidden
    } else {
        // User-crafted local plugins remain visible unless explicitly targeted by a server policy.
        true
    }
}

pub fn plugin_visibility_scope_label(plugin: &LoadedPlugin, vis: &PluginVisibilitySnapshot) -> String {
    if !vis.enforced {
        return "local".to_owned();
    }
    if let Some(policy) = vis.policies.get(&plugin.id) {
        if !policy.store_visible || policy.visibility_scope == "hidden" {
            return "hidden".to_owned();
        }
        if policy.visibility_scope == "specific" {
            return "specific".to_owned();
        }
        if policy.visibility_scope == "all" {
            return "all".to_owned();
        }
    }
    if plugin.source == "builtin" && vis.default_hidden {
        "hidden".to_owned()
    } else {
        "local".to_owned()
    }
}

pub fn load_persisted_state() -> PersistedPluginState {
    let path = state_file_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return PersistedPluginState {
            profile: "standard".to_owned(),
            overrides: BTreeMap::new(),
        };
    };
    let mut parsed: PersistedPluginState = serde_json::from_str(&raw).unwrap_or_default();
    if parsed.profile.trim().is_empty() {
        parsed.profile = "standard".to_owned();
    }
    parsed
}

pub fn save_persisted_state(profile: &str, overrides: &BTreeMap<String, bool>) -> Result<(), String> {
    let path = state_file_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create plugin dir failed: {e}"))?;
    }
    let payload = PersistedPluginState {
        profile: profile.to_owned(),
        overrides: overrides.clone(),
    };
    let json_bytes = serde_json::to_vec_pretty(&payload).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json_bytes).map_err(|e| format!("write plugin state failed: {e}"))?;
    fs::rename(&tmp, &path).map_err(|e| format!("commit plugin state failed: {e}"))?;
    Ok(())
}

fn capability_badges_for(p: &LoadedPlugin) -> Vec<String> {
    let mut badges = Vec::new();
    if !p.contributes.widgets.is_empty() {
        badges.push("Widget".to_owned());
    }
    if !p.contributes.ui_slots.is_empty() {
        badges.push("UI Slot".to_owned());
    }
    if !p.contributes.mcp_tools.is_empty() {
        badges.push("MCP Tool".to_owned());
    }
    if !p.contributes.hooks.is_empty() {
        badges.push("Hook".to_owned());
    }
    if !p.contributes.themes.is_empty() {
        badges.push("Theme".to_owned());
    }
    if !p.contributes.agent_adapters.is_empty() {
        badges.push("Agent".to_owned());
    }
    if !p.contributes.skills.is_empty() {
        badges.push("Skill".to_owned());
    }
    if p.kind == "subapp" {
        badges.push("SubApp".to_owned());
    }
    badges
}

fn to_file_url(dir: &PathBuf, rel: &str) -> String {
    let trimmed = rel.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let abs = dir.join(trimmed);
    let normalized = abs.to_string_lossy().replace('\\', "/");
    if normalized.starts_with('/') {
        format!("file://{normalized}")
    } else {
        format!("file:///{normalized}")
    }
}

/// Dispose existing scopes in LIFO order before rebuilding active graph cleanly.
pub fn dispose_existing_scopes(state: &mut PluginHarnessState) {
    while let Some(mut handle) = state.scopes.pop() {
        handle.disposed = true;
        state.disposed_history.push(handle);
    }
    if state.disposed_history.len() > 64 {
        let drop_n = state.disposed_history.len() - 64;
        state.disposed_history.drain(0..drop_n);
    }
    state.active_tools.clear();
    state.active_hooks.clear();
    state.active_widgets.clear();
    state.active_slots.clear();
    state.active_themes.clear();
    state.active_adapters.clear();
}

/// Reconcile discovered manifests + persisted overrides via topological `requires` convergence.
pub fn reconcile_state(state: &mut PluginHarnessState, reload_from_disk: bool) {
    if reload_from_disk || state.loaded_data_root != crate::platform_sdk::platform_data_root() {
        let persisted = load_persisted_state();
        state.active_profile = persisted.profile;
        state.overrides = persisted.overrides;
        state.visibility = load_visibility_snapshot();
        state.loaded_data_root = crate::platform_sdk::platform_data_root();
    }
    dispose_existing_scopes(state);
    state.generation = state.generation.saturating_add(1);
    let current_gen = state.generation;

    let discovered = discover_all_plugins();
    let visible_flags: Vec<bool> = discovered
        .iter()
        .map(|p| is_plugin_visible(p, &state.visibility))
        .collect();
    let mut wanted_enabled: Vec<bool> = discovered
        .iter()
        .enumerate()
        .map(|(idx, p)| {
            if !visible_flags[idx] {
                false
            } else if !p.toggleable {
                true
            } else {
                state.overrides.get(&p.id).copied().unwrap_or(p.default_enabled)
            }
        })
        .collect();

    // Spatial composability (`ctx.inject` fixed-point resolution over `requires`).
    let mut active_caps: BTreeSet<String> = CORE_CAPABILITIES.iter().map(|s| (*s).to_owned()).collect();
    let mut active_flags = vec![false; discovered.len()];
    loop {
        let mut changed = false;
        for (idx, plugin) in discovered.iter().enumerate() {
            if active_flags[idx] || !wanted_enabled[idx] {
                continue;
            }
            if plugin.requires.iter().all(|req| active_caps.contains(req)) {
                active_flags[idx] = true;
                for cap in &plugin.provides {
                    active_caps.insert(cap.clone());
                }
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }

    let mut views = Vec::with_capacity(discovered.len());
    for (idx, plugin) in discovered.iter().enumerate() {
        if !visible_flags[idx] {
            continue;
        }
        let is_enabled = wanted_enabled[idx];
        let is_active = active_flags[idx];
        let missing_requires: Vec<String> = if !is_enabled || is_active {
            Vec::new()
        } else {
            plugin
                .requires
                .iter()
                .filter(|r| !active_caps.contains(*r))
                .cloned()
                .collect()
        };
        let status = if !is_enabled {
            "disabled".to_owned()
        } else if is_active {
            "active".to_owned()
        } else {
            "waiting".to_owned()
        };

        if is_active {
            let mut reg_tools = Vec::new();
            for tool in &plugin.contributes.mcp_tools {
                reg_tools.push(tool.name.clone());
                state.active_tools.push(ActiveToolEntry {
                    plugin_id: plugin.id.clone(),
                    spec: tool.clone(),
                });
            }
            for hook in &plugin.contributes.hooks {
                state.active_hooks.push(ActiveHookEntry {
                    plugin_id: plugin.id.clone(),
                    spec: hook.clone(),
                });
            }
            for w in &plugin.contributes.widgets {
                state.active_widgets.push(ActiveWidgetEntry {
                    plugin_id: plugin.id.clone(),
                    id: w.id.clone(),
                    title: w.title.clone(),
                    description: w.description.clone(),
                    entry_url: to_file_url(&plugin.dir, &w.entry),
                    size: if w.size.is_empty() { "compact".to_owned() } else { w.size.clone() },
                    action_tool: w.action_tool.clone(),
                    action_label: w.action_label.clone(),
                });
            }
            for slot in &plugin.contributes.ui_slots {
                state.active_slots.push(ActiveSlotEntry {
                    plugin_id: plugin.id.clone(),
                    slot: slot.slot.clone(),
                    id: slot.id.clone(),
                    title: slot.title.clone(),
                    badge: slot.badge.clone(),
                    action_route: slot.action_route.clone(),
                    action_tool: slot.action_tool.clone(),
                });
            }
            for th in &plugin.contributes.themes {
                state.active_themes.push((plugin.id.clone(), th.clone()));
            }
            for ad in &plugin.contributes.agent_adapters {
                state.active_adapters.push((plugin.id.clone(), ad.clone()));
            }
            state.scopes.push(ScopeHandle {
                plugin_id: plugin.id.clone(),
                generation: current_gen,
                disposed: false,
                registered_tools: reg_tools,
                registered_hooks: plugin.contributes.hooks.len(),
                registered_widgets: plugin.contributes.widgets.len(),
                registered_slots: plugin.contributes.ui_slots.len(),
                registered_themes: plugin.contributes.themes.len(),
                registered_adapters: plugin.contributes.agent_adapters.len(),
            });
        }

        views.push(ResolvedPluginView {
            id: plugin.id.clone(),
            name: plugin.name.clone(),
            description: plugin.description.clone(),
            version: plugin.version.clone(),
            kind: plugin.kind.clone(),
            source: plugin.source.clone(),
            trust_tier: plugin.trust_tier.clone(),
            removable: plugin.removable,
            toggleable: plugin.toggleable,
            enabled: is_enabled,
            status,
            provides: plugin.provides.clone(),
            requires: plugin.requires.clone(),
            missing_requires,
            capability_badges: capability_badges_for(plugin),
            dir: plugin.dir.to_string_lossy().into_owned(),
            generation: if is_active { current_gen } else { 0 },
            visibility_scope: plugin_visibility_scope_label(plugin, &state.visibility),
        });
        let _ = wanted_enabled.get_mut(idx);
    }

    // Sort active hooks by ascending priority, deterministic by plugin_id.
    state
        .active_hooks
        .sort_by(|a, b| a.spec.priority.cmp(&b.spec.priority).then_with(|| a.plugin_id.cmp(&b.plugin_id)));
    state.plugins = views;
}

pub fn active_themes_json(state: &PluginHarnessState) -> Vec<Value> {
    state
        .active_themes
        .iter()
        .map(|(plugin_id, t)| {
            json!({
                "pluginId": plugin_id,
                "id": t.id,
                "name": t.name,
                "description": t.description,
                "dark": t.dark,
                "light": t.light,
                "styleTokens": t.style_tokens,
            })
        })
        .collect()
}
