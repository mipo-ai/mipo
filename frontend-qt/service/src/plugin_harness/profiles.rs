use super::scope::{PluginHarnessState, save_persisted_state};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceProfileSpec {
    pub id: String,
    pub name: String,
    pub description: String,
    pub home_layout_hint: String,
    pub overrides: BTreeMap<String, bool>,
}

pub fn builtin_profiles() -> Vec<WorkspaceProfileSpec> {
    vec![
        WorkspaceProfileSpec {
            id: "standard".to_owned(),
            name: "标准全能工作台".to_owned(),
            description: "默认清爽体验：保留核心记忆、任务与已安装子应用，隐藏可选极客演示插件。".to_owned(),
            home_layout_hint: "".to_owned(),
            overrides: BTreeMap::from([
                ("mipo.plugin.quick-notes".to_owned(), false),
                ("mipo.plugin.cyber-neon-theme".to_owned(), false),
                ("mipo.plugin.custom-agent-kit".to_owned(), false),
            ]),
        },
        WorkspaceProfileSpec {
            id: "minimal_memory".to_owned(),
            name: "极简纯记忆专注模式".to_owned(),
            description: "收拢可选视觉插件与扩展挂件，专注于跨 Agent 记忆沉淀与任务护栏。".to_owned(),
            home_layout_hint: "minimal_rail".to_owned(),
            overrides: BTreeMap::from([
                ("mipo.plugin.quick-notes".to_owned(), false),
                ("mipo.plugin.cyber-neon-theme".to_owned(), false),
                ("mipo.plugin.custom-agent-kit".to_owned(), false),
            ]),
        },
        WorkspaceProfileSpec {
            id: "developer_harness".to_owned(),
            name: "极客全能插件工坊".to_owned(),
            description: "一键激活随手记首页卡片、动态 MCP 工具、记忆审计 Hook、赛博霓虹皮肤与扩展 Agent 适配器。".to_owned(),
            home_layout_hint: "".to_owned(),
            overrides: BTreeMap::from([
                ("mipo.plugin.quick-notes".to_owned(), true),
                ("mipo.plugin.cyber-neon-theme".to_owned(), true),
                ("mipo.plugin.custom-agent-kit".to_owned(), true),
            ]),
        },
    ]
}

pub fn list_profiles_json(active_profile: &str) -> Vec<Value> {
    builtin_profiles()
        .into_iter()
        .map(|p| {
            json!({
                "id": p.id,
                "name": p.name,
                "description": p.description,
                "homeLayoutHint": p.home_layout_hint,
                "active": p.id == active_profile,
                "overrides": p.overrides,
            })
        })
        .collect()
}

pub fn apply_profile_to_state(state: &mut PluginHarnessState, profile_id: &str) -> Result<WorkspaceProfileSpec, String> {
    let target = builtin_profiles()
        .into_iter()
        .find(|p| p.id == profile_id.trim())
        .ok_or_else(|| format!("Unknown workspace profile: {profile_id}"))?;
    state.active_profile = target.id.clone();
    for (k, v) in &target.overrides {
        state.overrides.insert(k.clone(), *v);
    }
    // In minimal_memory, disable non-core toggleable user/builtin plugins too.
    if target.id == "minimal_memory" {
        let toggleable_ids: Vec<String> = state
            .plugins
            .iter()
            .filter(|p| p.toggleable)
            .map(|p| p.id.clone())
            .collect();
        for id in toggleable_ids {
            state.overrides.insert(id, false);
        }
    } else if target.id == "developer_harness" {
        let toggleable_ids: Vec<String> = state
            .plugins
            .iter()
            .filter(|p| p.toggleable)
            .map(|p| p.id.clone())
            .collect();
        for id in toggleable_ids {
            state.overrides.insert(id, true);
        }
    }
    save_persisted_state(&state.active_profile, &state.overrides)?;
    Ok(target)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ExportedProfileDoc {
    pub schema: String,
    pub profile: String,
    pub overrides: BTreeMap<String, bool>,
}

impl Default for ExportedProfileDoc {
    fn default() -> Self {
        Self {
            schema: "mipo.profile.v1".to_owned(),
            profile: "custom".to_owned(),
            overrides: BTreeMap::new(),
        }
    }
}

pub fn export_profile_json(state: &PluginHarnessState) -> Value {
    let mut ov = BTreeMap::new();
    for p in &state.plugins {
        if p.toggleable {
            ov.insert(p.id.clone(), p.enabled);
        }
    }
    json!({
        "schema": "mipo.profile.v1",
        "profile": if state.active_profile.is_empty() { "standard" } else { state.active_profile.as_str() },
        "overrides": ov,
    })
}

pub fn import_profile_json(state: &mut PluginHarnessState, raw_json: &str) -> Result<String, String> {
    let doc: ExportedProfileDoc = serde_json::from_str(raw_json.trim())
        .map_err(|e| format!("Invalid mipo.profile JSON: {e}"))?;
    if !doc.schema.trim().is_empty() && !doc.schema.starts_with("mipo.profile") {
        return Err(format!("Unsupported profile schema: {}", doc.schema));
    }
    state.active_profile = if doc.profile.trim().is_empty() {
        "custom".to_owned()
    } else {
        doc.profile.trim().to_owned()
    };
    for (k, v) in doc.overrides {
        let trimmed = k.trim();
        if !trimmed.is_empty()
            && !trimmed.contains("..")
            && trimmed
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
        {
            state.overrides.insert(trimmed.to_owned(), v);
        }
    }
    save_persisted_state(&state.active_profile, &state.overrides)?;
    Ok(state.active_profile.clone())
}
