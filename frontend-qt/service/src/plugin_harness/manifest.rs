use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PluginWidgetSpec {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub entry: String,
    #[serde(default = "default_widget_size")]
    pub size: String,
    #[serde(default)]
    pub action_tool: String,
    #[serde(default)]
    pub action_label: String,
}

fn default_widget_size() -> String {
    "compact".to_owned()
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PluginUiSlotSpec {
    pub slot: String,
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub badge: String,
    #[serde(default)]
    pub action_route: String,
    #[serde(default)]
    pub action_tool: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PluginThemeSpec {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub dark: Map<String, Value>,
    #[serde(default)]
    pub light: Map<String, Value>,
    #[serde(default, rename = "styleTokens")]
    pub style_tokens: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PluginMcpToolSpec {
    pub name: String,
    pub description: String,
    #[serde(default, rename = "inputSchema")]
    pub input_schema: Value,
    #[serde(default = "default_tool_handler")]
    pub handler: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub command: String,
    #[serde(default)]
    pub payload: Value,
}

fn default_tool_handler() -> String {
    "kv_store".to_owned()
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PluginHookSpec {
    pub event: String,
    #[serde(default = "default_hook_handler")]
    pub handler: String,
    #[serde(default)]
    pub priority: i32,
    #[serde(default)]
    pub tag: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub command: String,
    #[serde(default = "default_hook_timeout")]
    pub timeout_ms: u64,
}

fn default_hook_handler() -> String {
    "audit_note".to_owned()
}

fn default_hook_timeout() -> u64 {
    300
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PluginAgentAdapterSpec {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub dir_rel: String,
    pub config_rel: String,
    #[serde(default)]
    pub extra_config_rel: String,
    #[serde(default)]
    pub guide_rel: String,
    #[serde(default)]
    pub hook_rel: String,
    #[serde(default)]
    pub hook_format: String,
    #[serde(default = "default_json_key")]
    pub json_key: String,
    #[serde(default)]
    pub cli: String,
    #[serde(default)]
    pub app_bundle: String,
}

fn default_json_key() -> String {
    "mcpServers".to_owned()
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PluginSkillSpec {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub file: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PluginContributes {
    #[serde(default)]
    pub widgets: Vec<PluginWidgetSpec>,
    #[serde(default)]
    pub ui_slots: Vec<PluginUiSlotSpec>,
    #[serde(default)]
    pub themes: Vec<PluginThemeSpec>,
    #[serde(default)]
    pub mcp_tools: Vec<PluginMcpToolSpec>,
    #[serde(default)]
    pub hooks: Vec<PluginHookSpec>,
    #[serde(default)]
    pub agent_adapters: Vec<PluginAgentAdapterSpec>,
    #[serde(default)]
    pub skills: Vec<PluginSkillSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct RawPluginManifest {
    pub id: String,
    pub app_id: String,
    pub schema_version: Option<u32>,
    pub kind: String,
    pub version: String,
    pub name: Value,
    pub description: Value,
    pub category: String,
    pub official: Option<bool>,
    pub default_enabled: Option<bool>,
    pub author: Value,
    pub provides: Vec<String>,
    pub requires: Vec<String>,
    pub contributes: PluginContributes,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoadedPlugin {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub kind: String,
    pub source: String, // "builtin" | "creator" | "user" | "installed_app"
    pub trust_tier: String,
    pub removable: bool,
    pub toggleable: bool,
    pub default_enabled: bool,
    pub dir: PathBuf,
    pub provides: Vec<String>,
    pub requires: Vec<String>,
    pub contributes: PluginContributes,
}

pub fn pick_localized_text(val: &Value, fallback: &str) -> String {
    if let Some(s) = val.as_str() {
        let trimmed = s.trim();
        if !trimmed.is_empty() {
            return trimmed.to_owned();
        }
    }
    if let Some(obj) = val.as_object() {
        for key in ["zh-CN", "zh_CN", "en-US", "en"] {
            if let Some(s) = obj.get(key).and_then(Value::as_str)
                && !s.trim().is_empty()
            {
                return s.trim().to_owned();
            }
        }
        for v in obj.values() {
            if let Some(s) = v.as_str()
                && !s.trim().is_empty()
            {
                return s.trim().to_owned();
            }
        }
    }
    fallback.to_owned()
}

pub fn user_plugins_dir() -> PathBuf {
    crate::platform_sdk::platform_data_root().join("plugins")
}

pub fn builtin_plugins_dir() -> Option<PathBuf> {
    if let Ok(raw) = std::env::var("MIPO_BUILTIN_PLUGINS_DIR") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            if p.is_dir() {
                return Some(p);
            }
        }
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(exe_dir) = exe.parent()
    {
        for rel in ["plugins", "../Resources/plugins", "../plugins", "../../plugins"] {
            let cand = exe_dir.join(rel);
            if cand.is_dir() {
                return Some(cand);
            }
        }
    }
    let manifest_rel = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("plugins");
    if manifest_rel.is_dir() {
        return Some(manifest_rel);
    }
    None
}

fn is_safe_relative_path(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return true;
    }
    if trimmed.starts_with('/') || trimmed.starts_with('\\') || trimmed.contains(':') {
        return false;
    }
    let p = Path::new(trimmed);
    for comp in p.components() {
        match comp {
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return false,
            Component::Normal(_) | Component::CurDir => {}
        }
    }
    true
}

fn contains_symlink_recursive(dir: &Path, depth: u8) -> bool {
    if depth > 4 {
        return false;
    }
    let Ok(rd) = fs::read_dir(dir) else {
        return false;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if let Ok(meta) = fs::symlink_metadata(&p) {
            if meta.file_type().is_symlink() {
                return true;
            }
            if meta.is_dir() && contains_symlink_recursive(&p, depth + 1) {
                return true;
            }
        }
    }
    false
}

fn is_reserved_tool_name(name: &str) -> bool {
    let low = name.trim().to_ascii_lowercase();
    for prefix in [
        "memory.",
        "task.",
        "skill.",
        "dev.",
        "browser.",
        "apps.",
        "plugin.manage",
        "plugin.list",
        "plugin.toggle",
        "plugin.scaffold",
        "plugin.profile.",
    ] {
        if low.starts_with(prefix) || low == prefix.trim_end_matches('.') {
            return true;
        }
    }
    false
}

fn is_forbidden_ui_slot(slot: &str) -> bool {
    let low = slot.trim().to_ascii_lowercase();
    low.contains("traffic")
        || low.contains("caption")
        || low.contains("account")
        || low.contains("auth")
        || low.contains("vault")
        || low.contains("lock")
}

fn has_dangerous_command(cmd: &str) -> bool {
    let low = cmd.to_ascii_lowercase();
    ["rm -rf", "sudo ", "vault.db", "vault-local.db", "credentials.json", ".key"]
        .iter()
        .any(|pat| low.contains(pat))
}

pub fn validate_plugin_dir(dir: &Path, manifest: &RawPluginManifest) -> Result<(), String> {
    validate_plugin_dir_with_options(dir, manifest, false)
}

pub fn validate_plugin_dir_with_options(
    dir: &Path,
    manifest: &RawPluginManifest,
    allow_internal_symlinks: bool,
) -> Result<(), String> {
    if let Ok(meta) = fs::symlink_metadata(dir)
        && meta.file_type().is_symlink()
    {
        return Err("Plugin root cannot be a symlink".to_owned());
    }
    if !allow_internal_symlinks && contains_symlink_recursive(dir, 0) {
        return Err("Plugin directory contains forbidden symlinks".to_owned());
    }
    let id = if !manifest.id.trim().is_empty() {
        manifest.id.trim()
    } else {
        manifest.app_id.trim()
    };
    if id.is_empty()
        || id.contains("..")
        || !id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
    {
        return Err(format!("Invalid plugin id: '{id}'"));
    }
    for w in &manifest.contributes.widgets {
        if !is_safe_relative_path(&w.entry) {
            return Err(format!("Unsafe widget entry path: '{}'", w.entry));
        }
    }
    for s in &manifest.contributes.ui_slots {
        if is_forbidden_ui_slot(&s.slot) {
            return Err(format!("Forbidden UI slot: '{}'", s.slot));
        }
    }
    for t in &manifest.contributes.mcp_tools {
        if is_reserved_tool_name(&t.name) {
            return Err(format!("Reserved MCP tool name: '{}'", t.name));
        }
        if !t.command.trim().is_empty() && has_dangerous_command(&t.command) {
            return Err(format!("Forbidden command in tool '{}'", t.name));
        }
    }
    for h in &manifest.contributes.hooks {
        if !h.command.trim().is_empty() && has_dangerous_command(&h.command) {
            return Err(format!("Forbidden command in hook '{}'", h.event));
        }
    }
    for a in &manifest.contributes.agent_adapters {
        if !is_safe_relative_path(&a.config_rel)
            || !is_safe_relative_path(&a.guide_rel)
            || !is_safe_relative_path(&a.dir_rel)
            || !is_safe_relative_path(&a.extra_config_rel)
        {
            return Err(format!("Unsafe path in agent adapter '{}'", a.id));
        }
    }
    for sk in &manifest.contributes.skills {
        if !is_safe_relative_path(&sk.file) {
            return Err(format!("Unsafe skill path: '{}'", sk.file));
        }
    }
    Ok(())
}

fn extract_author_name(val: &Value) -> String {
    if let Some(s) = val.as_str() {
        return s.trim().to_owned();
    }
    if let Some(obj) = val.as_object() {
        for key in ["name", "id", "publisher"] {
            if let Some(s) = obj.get(key).and_then(Value::as_str)
                && !s.trim().is_empty()
            {
                return s.trim().to_owned();
            }
        }
    }
    String::new()
}

fn load_plugin_from_dir(dir: &Path, default_source: &str) -> Option<LoadedPlugin> {
    let manifest_path = if dir.join("mipo-plugin.json").is_file() {
        dir.join("mipo-plugin.json")
    } else if dir.join("mipo-app.json").is_file() {
        dir.join("mipo-app.json")
    } else if dir.join("manifest.json").is_file() {
        dir.join("manifest.json")
    } else {
        return None;
    };
    let raw_str = fs::read_to_string(&manifest_path).ok()?;
    let raw: RawPluginManifest = serde_json::from_str(&raw_str).ok()?;
    let allow_internal_symlinks = default_source == "installed_app";
    if validate_plugin_dir_with_options(dir, &raw, allow_internal_symlinks).is_err() {
        return None;
    }
    let id = if !raw.id.trim().is_empty() {
        raw.id.trim().to_owned()
    } else {
        raw.app_id.trim().to_owned()
    };
    let name = pick_localized_text(&raw.name, &id);
    let description = pick_localized_text(&raw.description, "");
    let version = if raw.version.trim().is_empty() {
        "1.0.0".to_owned()
    } else {
        raw.version.trim().to_owned()
    };
    let kind = if !raw.kind.trim().is_empty() {
        raw.kind.trim().to_owned()
    } else if default_source == "installed_app" {
        "subapp".to_owned()
    } else {
        "plugin".to_owned()
    };
    let source = if default_source == "user" && extract_author_name(&raw.author) == "creator-mode" {
        "creator".to_owned()
    } else {
        default_source.to_owned()
    };
    let is_official = raw.official.unwrap_or(default_source == "builtin" || id.starts_with("mipo."));
    let trust_tier = if default_source == "builtin" {
        "builtin".to_owned()
    } else if is_official {
        "official".to_owned()
    } else if source == "creator" {
        "creator".to_owned()
    } else {
        "community".to_owned()
    };
    let default_enabled = raw.default_enabled.unwrap_or(true);
    let mut provides = raw.provides.clone();
    let self_cap = format!("plugin.{id}");
    if !provides.contains(&self_cap) {
        provides.push(self_cap);
    }
    let removable = matches!(source.as_str(), "user" | "creator");
    let toggleable = source != "installed_app";

    Some(LoadedPlugin {
        id,
        name,
        description,
        version,
        kind,
        source,
        trust_tier,
        removable,
        toggleable,
        default_enabled,
        dir: dir.to_path_buf(),
        provides,
        requires: raw.requires,
        contributes: raw.contributes,
    })
}

fn scan_plugins_root(root: &Path, source: &str, seen: &mut BTreeSet<String>, out: &mut Vec<LoadedPlugin>) {
    let Ok(rd) = fs::read_dir(root) else {
        return;
    };
    let mut dirs: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_dir()
                && p.file_name()
                    .and_then(|s| s.to_str())
                    .is_some_and(|n| !n.starts_with('.'))
        })
        .collect();
    dirs.sort();
    for dir in dirs {
        if let Some(plugin) = load_plugin_from_dir(&dir, source)
            && seen.insert(plugin.id.clone())
        {
            out.push(plugin);
        }
    }
}

fn installed_apps_candidate_roots() -> Vec<PathBuf> {
    let data_root = crate::platform_sdk::platform_data_root();
    let mut roots = Vec::new();
    let storage_cfg = data_root.join("platform").join("storage-paths.json");
    if let Ok(raw) = fs::read_to_string(&storage_cfg)
        && let Ok(parsed) = serde_json::from_str::<Value>(&raw)
        && let Some(custom) = parsed.get("applicationsDir").and_then(Value::as_str)
    {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            if p.is_absolute() && p.is_dir() {
                roots.push(p);
            }
        }
    }
    let default_root = data_root.join("applications");
    if !roots.contains(&default_root) {
        roots.push(default_root);
    }
    roots
}

fn pick_installed_app_version_dir(app_dir: &Path) -> Option<PathBuf> {
    let current_json = app_dir.join("current.json");
    if let Ok(raw) = fs::read_to_string(&current_json)
        && let Ok(parsed) = serde_json::from_str::<Value>(&raw)
        && let Some(active_ver) = parsed.get("activeVersion").and_then(Value::as_str)
    {
        let ver = active_ver.trim();
        if !ver.is_empty() && !ver.contains("..") && !ver.contains('/') && !ver.contains('\\') {
            let cand = app_dir.join(ver);
            if cand.is_dir() {
                return Some(cand);
            }
        }
    }
    let active_txt = app_dir.join(".active-version");
    if let Ok(ver) = fs::read_to_string(&active_txt) {
        let ver = ver.trim();
        if !ver.is_empty() && !ver.contains("..") && !ver.contains('/') && !ver.contains('\\') {
            let cand = app_dir.join(ver);
            if cand.is_dir() {
                return Some(cand);
            }
        }
    }
    if let Ok(sub_rd) = fs::read_dir(app_dir) {
        let mut vers: Vec<PathBuf> = sub_rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir() && (p.join("mipo-app.json").is_file() || p.join("manifest.json").is_file()))
            .collect();
        vers.sort();
        if let Some(latest) = vers.pop() {
            return Some(latest);
        }
    }
    if app_dir.join("mipo-app.json").is_file() || app_dir.join("manifest.json").is_file() {
        return Some(app_dir.to_path_buf());
    }
    None
}

fn scan_installed_apps_as_nodes(seen: &mut BTreeSet<String>, out: &mut Vec<LoadedPlugin>) {
    for apps_root in installed_apps_candidate_roots() {
        let Ok(rd) = fs::read_dir(&apps_root) else {
            continue;
        };
        let mut dirs: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_dir()
                    && p.file_name()
                        .and_then(|s| s.to_str())
                        .is_some_and(|n| !n.starts_with('.'))
            })
            .collect();
        dirs.sort();
        for app_dir in dirs {
            if let Some(dir) = pick_installed_app_version_dir(&app_dir)
                && let Some(plugin) = load_plugin_from_dir(&dir, "installed_app")
                && seen.insert(plugin.id.clone())
            {
                out.push(plugin);
            }
        }
    }
}

pub fn discover_all_plugins() -> Vec<LoadedPlugin> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    if let Some(builtin) = builtin_plugins_dir() {
        scan_plugins_root(&builtin, "builtin", &mut seen, &mut out);
    }
    let user_dir = user_plugins_dir();
    scan_plugins_root(&user_dir, "user", &mut seen, &mut out);
    scan_installed_apps_as_nodes(&mut seen, &mut out);
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}
