use crate::error::HostError;
use crate::store;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
mod parsers;
mod quota;
#[cfg(test)]
mod tests;

use parsers::*;
pub use quota::{collect_agents_token_telemetry, optimize_agents_quota};

const NAME: &str = "mipo";
const AGENT_GUIDE_BEGIN: &str = "<!-- MIPO:BEGIN -->";
const AGENT_GUIDE_END: &str = "<!-- MIPO:END -->";
const LEDGER_REL_PATH: &str = "account/agent-sync.json";
const MAX_LEDGER_TOKENS: usize = 64;

pub const AGENT_GUIDE: &str = "## MIPO (Mandatory Memory, Rules & Skills; User-Controlled Tools)\n\n\
NEVER bypass MIPO: ALL memories, rules, and skills MUST be read from & saved to `mipo` MCP; sub-apps (`apps.invoke`/`apps.capabilities`/`browser.action`) are optional.\n\n\
### Mandatory MIPO MCP Policy (No Bypass)\n\
- **Read MIPO first (never skip)**: Before reading code or editing, ALWAYS read MIPO via `task.begin` ONCE per task (or `memory.recall`/`skill.search` for pure read-only Q&A). Apply `preferences_and_decisions`, `prior_work_digest`, `experiences`, `open_handoffs`, `related_tasks`, and `skills`; fetch details via `task.status`/`memory.get`/`skill.get`.\n\
- **MIPO-only memory, rules & skills**: Do NOT use tool-native memories or local skill/rule silos. Save facts/rules via `memory.save` (English, no secrets) and skills via `skill.save`.\n\
- **Effort & lifecycle**: Follow `effort_policy` dynamically (never lock static max). Update via `task.record`, watch via `task.watch`, finish via `task.finish` with `recalled_memory_ids` & `experiences`, then compact/new chat.\n\
- **Tools only when user asks**: Sub-app/browser tools are **entirely up to the user**; idle is Memory/Skills/Rules-only. ONLY call `tools.use` when the user tells you to use a tool.\n\
- **Auth & errors**: Never skip MIPO silently; retry once on HTTP error and report `MIPO_SIGNED_OUT`/`MIPO_APPS_OFFLINE`/`MIPO_BROWSER_CONTROL_OFF`/`MIPO_NO_ANSWER`/`AUTH_REQUIRED`/`MCP_SCOPE_DENIED`/`APP_AI_DENIED`/`APP_AI_READ_ONLY`.";

pub const AGENT_GUIDE_ANTIGRAVITY: &str = "## MIPO (Mandatory Memory, Rules & Skills; User-Controlled Tools)\n\n\
NEVER bypass MIPO: ALL memories, rules, and skills MUST be read from & saved to `mipo` MCP; sub-apps (`apps_invoke`/`apps_capabilities`/`browser_*`) are optional.\n\n\
### Mandatory MIPO MCP Policy (No Bypass)\n\
- **Read MIPO first (never skip)**: Before reading code or editing, ALWAYS read MIPO via `task_begin` ONCE per task (or `memory_recall`/`skill_search` for pure read-only Q&A). Apply `preferences_and_decisions`, `prior_work_digest`, `experiences`, `open_handoffs`, `related_tasks`, and `skills`; fetch details via `task_status`/`memory_get`/`skill_get`.\n\
- **MIPO-only memory, rules & skills**: Do NOT use tool-native memories or local skill/rule silos. Save facts/rules via `memory_save` (English, no secrets) and skills via `skill_save`.\n\
- **Effort & lifecycle**: Follow `effort_policy` dynamically (never lock static max). Update via `task_record`, watch via `task_watch`, finish via `task_finish` with `recalled_memory_ids` & `experiences`, then compact/new chat.\n\
- **Tools only when user asks**: Sub-app/browser tools are **entirely up to the user**; idle is Memory/Skills/Rules-only. ONLY call `tools_use` when the user tells you to use a tool.\n\
- **Auth & errors**: Never skip MIPO silently; retry once on HTTP error and report `MIPO_SIGNED_OUT`/`MIPO_APPS_OFFLINE`/`MIPO_BROWSER_CONTROL_OFF`/`MIPO_NO_ANSWER`/`AUTH_REQUIRED`/`MCP_SCOPE_DENIED`/`APP_AI_DENIED`/`APP_AI_READ_ONLY`.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountSyncContext {
    pub account_id: i64,
    pub email: Option<String>,
    pub username: Option<String>,
    pub server: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct AgentTokenRecord {
    sha256: String,
    account_id: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    email: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    username: Option<String>,
    server: String,
    recorded_at_ms: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct AgentSyncLedger {
    tokens: Vec<AgentTokenRecord>,
}

#[derive(Clone, Copy)]
pub(super) struct AgentSpec {
    id: &'static str,
    name: &'static str,
    auto_install: bool,
    cli: Option<&'static str>,
    app_bundle: Option<&'static str>,
    dir_rel: &'static str,
    config_rel: &'static str,
    extra_config_rel: Option<&'static str>,
    guide_rel: Option<&'static str>,
    hook_rel: Option<&'static str>,
    hook_format: Option<&'static str>,
    json_key: Option<&'static str>,
}

const AGENT_SPECS: &[AgentSpec] = &[
    AgentSpec {
        id: "claude-code",
        name: "Claude Code",
        auto_install: true,
        cli: Some("claude"),
        app_bundle: None,
        dir_rel: ".claude",
        config_rel: ".claude.json",
        extra_config_rel: None,
        guide_rel: Some(".claude/CLAUDE.md"),
        hook_rel: Some(".claude/settings.json"),
        hook_format: Some("standard"),
        json_key: Some("mcpServers"),
    },
    AgentSpec {
        id: "codex",
        name: "Codex",
        auto_install: true,
        cli: Some("codex"),
        app_bundle: Some("Codex.app"),
        dir_rel: ".codex",
        config_rel: ".codex/config.toml",
        extra_config_rel: None,
        guide_rel: Some(".codex/AGENTS.md"),
        hook_rel: Some(".codex/hooks.json"),
        hook_format: Some("standard"),
        json_key: None,
    },
    AgentSpec {
        id: "cursor",
        name: "Cursor",
        auto_install: true,
        cli: Some("cursor"),
        app_bundle: Some("Cursor.app"),
        dir_rel: ".cursor",
        config_rel: ".cursor/mcp.json",
        extra_config_rel: None,
        guide_rel: Some(".cursor/rules/mipo-memory.mdc"),
        hook_rel: Some(".cursor/hooks.json"),
        hook_format: Some("cursor"),
        json_key: Some("mcpServers"),
    },
    AgentSpec {
        id: "workbuddy",
        name: "WorkBuddy",
        auto_install: true,
        cli: Some("workbuddy"),
        app_bundle: Some("WorkBuddy.app"),
        dir_rel: ".workbuddy",
        config_rel: ".workbuddy/mcp.json",
        extra_config_rel: None,
        guide_rel: Some(".workbuddy/AGENTS.md"),
        hook_rel: Some(".workbuddy/settings.json"),
        hook_format: Some("standard"),
        json_key: Some("mcpServers"),
    },
    AgentSpec {
        id: "opencode",
        name: "OpenCode",
        auto_install: true,
        cli: Some("opencode"),
        app_bundle: None,
        dir_rel: ".config/opencode",
        config_rel: ".config/opencode/opencode.json",
        extra_config_rel: None,
        guide_rel: Some(".config/opencode/AGENTS.md"),
        hook_rel: None,
        hook_format: None,
        json_key: Some("mcp"),
    },
    AgentSpec {
        id: "windsurf",
        name: "Windsurf",
        auto_install: true,
        cli: Some("windsurf"),
        app_bundle: Some("Windsurf.app"),
        dir_rel: ".codeium/windsurf",
        config_rel: ".codeium/windsurf/mcp_config.json",
        extra_config_rel: None,
        guide_rel: Some(".codeium/windsurf/memories/global_rules.md"),
        hook_rel: None,
        hook_format: None,
        json_key: Some("mcpServers"),
    },
    AgentSpec {
        id: "antigravity",
        name: "Antigravity",
        auto_install: true,
        cli: Some("agy"),
        app_bundle: Some("Antigravity.app"),
        dir_rel: ".gemini/antigravity",
        config_rel: ".gemini/antigravity/mcp_config.json",
        extra_config_rel: Some(".gemini/config/mcp_config.json"),
        guide_rel: Some(".gemini/GEMINI.md"),
        hook_rel: Some(".gemini/config/hooks.json"),
        hook_format: Some("named"),
        json_key: Some("mcpServers"),
    },
    AgentSpec {
        id: "vscode",
        name: "VS Code",
        auto_install: false,
        cli: Some("code"),
        app_bundle: Some("Visual Studio Code.app"),
        dir_rel: ".vscode",
        config_rel: ".vscode/mcp.json",
        extra_config_rel: None,
        guide_rel: None,
        hook_rel: None,
        hook_format: None,
        json_key: Some("mcpServers"),
    },
    AgentSpec {
        id: "trae",
        name: "Trae",
        auto_install: false,
        cli: Some("trae"),
        app_bundle: Some("Trae.app"),
        dir_rel: ".trae",
        config_rel: ".trae/mcp.json",
        extra_config_rel: None,
        guide_rel: None,
        hook_rel: None,
        hook_format: None,
        json_key: Some("mcpServers"),
    },
    AgentSpec {
        id: "zed",
        name: "Zed",
        auto_install: false,
        cli: Some("zed"),
        app_bundle: Some("Zed.app"),
        dir_rel: ".config/zed",
        config_rel: ".config/zed/settings.json",
        extra_config_rel: None,
        guide_rel: None,
        hook_rel: None,
        hook_format: None,
        json_key: Some("context_servers"),
    },
];

#[derive(Clone)]
pub(super) struct ResolvedAgentSpec {
    pub id: String,
    pub name: String,
    pub auto_install: bool,
    pub cli: Option<String>,
    pub app_bundle: Option<String>,
    pub dir_rel: String,
    pub config_rel: String,
    pub extra_config_rel: Option<String>,
    pub guide_rel: Option<String>,
    pub hook_rel: Option<String>,
    pub hook_format: Option<String>,
    pub json_key: Option<String>,
}

impl From<&AgentSpec> for ResolvedAgentSpec {
    fn from(s: &AgentSpec) -> Self {
        Self {
            id: s.id.to_owned(),
            name: s.name.to_owned(),
            auto_install: s.auto_install,
            cli: s.cli.map(str::to_owned),
            app_bundle: s.app_bundle.map(str::to_owned),
            dir_rel: s.dir_rel.to_owned(),
            config_rel: s.config_rel.to_owned(),
            extra_config_rel: s.extra_config_rel.map(str::to_owned),
            guide_rel: s.guide_rel.map(str::to_owned),
            hook_rel: s.hook_rel.map(str::to_owned),
            hook_format: s.hook_format.map(str::to_owned),
            json_key: s.json_key.map(str::to_owned),
        }
    }
}

pub(super) fn all_agent_specs() -> Vec<ResolvedAgentSpec> {
    let mut out: Vec<ResolvedAgentSpec> = AGENT_SPECS.iter().map(ResolvedAgentSpec::from).collect();
    let mut seen: BTreeSet<String> = out.iter().map(|s| s.id.clone()).collect();
    for (_pid, ad) in crate::plugin_harness::active_agent_adapters() {
        let aid = ad.id.trim().to_owned();
        if aid.is_empty() || ad.config_rel.trim().is_empty() || !seen.insert(aid.clone()) {
            continue;
        }
        let dir_rel = if !ad.dir_rel.trim().is_empty() {
            ad.dir_rel.trim().to_owned()
        } else {
            Path::new(ad.config_rel.trim())
                .parent()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        let hook_rel = if ad.hook_rel.trim().is_empty() { None } else { Some(ad.hook_rel) };
        let hook_format = if !ad.hook_format.trim().is_empty() {
            Some(ad.hook_format)
        } else if hook_rel.is_some() {
            Some("standard".to_owned())
        } else {
            None
        };
        out.push(ResolvedAgentSpec {
            id: aid,
            name: if ad.name.trim().is_empty() { ad.id.clone() } else { ad.name },
            auto_install: true,
            cli: if ad.cli.trim().is_empty() { None } else { Some(ad.cli) },
            app_bundle: if ad.app_bundle.trim().is_empty() { None } else { Some(ad.app_bundle) },
            dir_rel,
            config_rel: ad.config_rel,
            extra_config_rel: if ad.extra_config_rel.trim().is_empty() { None } else { Some(ad.extra_config_rel) },
            guide_rel: if ad.guide_rel.trim().is_empty() { None } else { Some(ad.guide_rel) },
            hook_rel,
            hook_format,
            json_key: if ad.json_key.trim().is_empty() { Some("mcpServers".to_owned()) } else { Some(ad.json_key) },
        });
    }
    out
}

pub(super) fn spec_config_files(home_dir: &Path, spec: &ResolvedAgentSpec) -> Vec<PathBuf> {
    let mut files = vec![home_dir.join(&spec.config_rel)];
    if let Some(extra) = spec.extra_config_rel.as_deref() {
        files.push(home_dir.join(extra));
    }
    files
}

pub(super) fn find_spec(platform: &str) -> Option<ResolvedAgentSpec> {
    all_agent_specs().into_iter().find(|spec| spec.id == platform)
}

#[derive(Debug, Default)]
pub(super) struct ExtractedMipoEntry {
    url: Option<String>,
    token: Option<String>,
    is_stdio: bool,
}

/// Installs the same account-server MCP connection entry and global agent guide as MIPO Browser.
pub fn install(platform: &str, server: &str, token: &str) -> Result<Value, HostError> {
    install_with_home(platform, server, token, &home())
}

pub(super) fn write_spec_config_file(
    spec: &ResolvedAgentSpec,
    file: &Path,
    url: &str,
    token: &str,
) -> Result<Value, HostError> {
    let before = fs::read_to_string(file).unwrap_or_default();
    let after = if spec.json_key.is_none() {
        codex_config(&before, url, token)
    } else {
        json_config(&spec.id, &before, url, token)?
    };
    write_config_atomic(file, &before, &after)
}

pub(super) fn install_with_home(
    platform: &str,
    server: &str,
    token: &str,
    home_dir: &Path,
) -> Result<Value, HostError> {
    let Some(spec) = find_spec(platform) else {
        return Err(HostError::new("MEMORY_INVALID", "Invalid agent connection"));
    };
    if !valid_token(token) {
        return Err(HostError::new("MEMORY_INVALID", "Invalid agent connection"));
    }
    let url = mcp_url(server)?;
    let files = spec_config_files(home_dir, &spec);
    let primary_file = &files[0];
    let backup = write_spec_config_file(&spec, primary_file, &url, token)?;
    let mut extra_path = Value::Null;
    for extra_file in files.iter().skip(1) {
        let _ = write_spec_config_file(&spec, extra_file, &url, token)?;
        extra_path = json!(extra_file.display().to_string());
    }
    let guide = install_guide_in(home_dir, platform);
    if spec.hook_rel.is_some() {
        let _ = sync_single_agent_hooks_in(home_dir, &spec, None);
    }
    Ok(json!({"path": primary_file, "extraPath": extra_path, "backup": backup, "guide": guide, "url": url}))
}

fn resolve_hook_host_exe(override_exe: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = override_exe {
        return Some(p.to_path_buf());
    }
    #[cfg(target_os = "macos")]
    {
        for bundle in [
            "/Applications/MIPO HUB.app/Contents/Resources/mipo-ai-host",
            "/Applications/MIPO AI.app/Contents/Resources/mipo-ai-host",
            "/Applications/MIPO HUB.app/Contents/MacOS/mipo-ai-host",
            "/Applications/MIPO AI.app/Contents/MacOS/mipo-ai-host",
        ] {
            let bundle_bin = PathBuf::from(bundle);
            if bundle_bin.is_file() {
                return Some(bundle_bin);
            }
        }
    }
    if let Ok(cur) = env::current_exe() {
        let s = cur.to_string_lossy();
        if !s.contains("/target/") && !s.contains("\\target\\") && !s.starts_with("/tmp/") && !s.starts_with("/private/tmp/") {
            return Some(cur);
        }
    }
    None
}

fn is_mipo_hook_entry(entry: &Value) -> bool {
    if entry.get("mipoHookId").and_then(Value::as_str).is_some() {
        return true;
    }
    if entry
        .get("command")
        .and_then(Value::as_str)
        .is_some_and(|c| c.contains("mipo-ai-host") && c.contains("--hook"))
    {
        return true;
    }
    entry
        .get("hooks")
        .and_then(Value::as_array)
        .is_some_and(|arr| {
            arr.iter().any(|h| {
                h.get("mipoHookId").is_some()
                    || h.get("command")
                        .and_then(Value::as_str)
                        .is_some_and(|c| c.contains("mipo-ai-host") && c.contains("--hook"))
            })
        })
}

fn build_mipo_hook_entry(host_exe: &Path, event: &str, agent_id: &str, format: &str) -> Value {
    let exe_str = host_exe.display().to_string();
    let cmd = format!("\"{exe_str}\" --hook {event} --agent {agent_id} --format {format}");
    let mut entry = json!({
        "mipoHookId": "mipo-hook-v1",
        "hooks": [{
            "type": "command",
            "command": cmd,
            "timeout": 5
        }]
    });
    if event == "pre-tool" {
        entry["matcher"] = json!("*");
    }
    entry
}

/// Universally disables competing native memory keys and enables hook execution on any
/// TOML/JSON agent config belonging to `spec`, using generic key tables (no per-tool branches).
fn apply_universal_mipo_only_policy_for_spec(home_dir: &Path, spec: &ResolvedAgentSpec) {
    let mut paths: Vec<(PathBuf, bool)> = Vec::new();
    let primary_is_toml = spec.json_key.is_none() || spec.config_rel.ends_with(".toml");
    for cfg in spec_config_files(home_dir, spec) {
        let is_toml = primary_is_toml || cfg.extension().and_then(|e| e.to_str()) == Some("toml");
        paths.push((cfg, is_toml));
    }
    if !spec.dir_rel.trim().is_empty() {
        let companion = home_dir.join(&spec.dir_rel).join("settings.json");
        if !paths.iter().any(|(p, _)| p == &companion) {
            paths.push((companion, false));
        }
    }
    for (path, is_toml) in paths {
        let Ok(before) = fs::read_to_string(&path) else {
            continue;
        };
        if before.trim().is_empty() {
            continue;
        }
        if is_toml {
            let after = quota::enforce_toml_mipo_only_memory_and_hooks(&before, spec.hook_rel.is_some());
            if after != before {
                let _ = write_config_atomic(&path, &before, &after);
            }
        } else if let Ok(Some(after)) = quota::enforce_json_mipo_only_memory(&before)
            && after != before
        {
            let _ = write_config_atomic(&path, &before, &after);
        }
    }
}

fn sync_single_agent_hooks_in(
    home_dir: &Path,
    spec: &ResolvedAgentSpec,
    override_exe: Option<&Path>,
) -> Value {
    let Some(rel) = spec.hook_rel.as_deref() else {
        return json!({ "id": spec.id, "supported": false });
    };
    let dir_path = home_dir.join(&spec.dir_rel);
    if !dir_path.is_dir() && !spec_config_files(home_dir, spec).iter().any(|p| p.exists()) {
        return json!({ "id": spec.id, "detected": false, "installed": false });
    }
    let Some(host_exe) = resolve_hook_host_exe(override_exe) else {
        return json!({
            "id": spec.id,
            "detected": true,
            "installed": false,
            "reason": "未定位到已安装的 mipo-ai-host 可执行文件"
        });
    };
    let settings_file = home_dir.join(rel);
    let before = fs::read_to_string(&settings_file).unwrap_or_default();
    let mut root = if before.trim().is_empty() {
        json!({})
    } else {
        serde_json::from_str::<Value>(&before).unwrap_or_else(|_| json!({}))
    };
    if !root.is_object() {
        root = json!({});
    }
    let exe_str = host_exe.display().to_string();
    let fmt = spec.hook_format.as_deref().unwrap_or("standard");

    match fmt {
        "named" => {
            let prompt_cmd = format!("\"{exe_str}\" --hook prompt-start --agent {} --format named", spec.id);
            let pre_cmd = format!("\"{exe_str}\" --hook pre-tool --agent {} --format named", spec.id);
            let stop_cmd = format!("\"{exe_str}\" --hook stop --agent {} --format named", spec.id);
            root["mipo-guard"] = json!({
                "enabled": true,
                "SessionStart": [{ "type": "command", "command": prompt_cmd, "timeout": 5 }],
                "PreInvocation": [{ "type": "command", "command": prompt_cmd, "timeout": 5 }],
                "PreToolUse": [{
                    "matcher": "*",
                    "hooks": [{ "type": "command", "command": pre_cmd, "timeout": 5 }]
                }],
                "Stop": [{ "type": "command", "command": stop_cmd, "timeout": 5 }]
            });
        }
        "cursor" => {
            root["version"] = json!(1);
            if !root.get("hooks").is_some_and(Value::is_object) {
                root["hooks"] = json!({});
            }
            let pre_cmd = format!("\"{exe_str}\" --hook pre-tool --agent {} --format cursor", spec.id);
            if let Some(hooks_obj) = root.get_mut("hooks").and_then(Value::as_object_mut) {
                for hook_name in ["beforeShellExecution", "preToolUse"] {
                    let mut list = hooks_obj
                        .get(hook_name)
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    list.retain(|item| !is_mipo_hook_entry(item));
                    list.push(json!({
                        "mipoHookId": "mipo-hook-v1",
                        "command": pre_cmd,
                        "failClosed": false
                    }));
                    hooks_obj.insert(hook_name.to_owned(), Value::Array(list));
                }
            }
        }
        _ => {
            // Standard hooks format (`hooks.{UserPromptSubmit, PreToolUse, Stop}`)
            if rel.ends_with("settings.json") {
                // Disable built-in auto-memory key if this standard hook lives in a shared settings.json.
                if let Some(obj) = root.as_object_mut() {
                    obj.insert("autoMemoryEnabled".to_owned(), json!(false));
                }
            }
            if !root.get("hooks").is_some_and(Value::is_object) {
                root["hooks"] = json!({});
            }
            if let Some(hooks_obj) = root.get_mut("hooks").and_then(Value::as_object_mut) {
                for (hook_name, cli_event) in [
                    ("UserPromptSubmit", "prompt-start"),
                    ("PreToolUse", "pre-tool"),
                    ("Stop", "stop"),
                ] {
                    let mut list = hooks_obj
                        .get(hook_name)
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    list.retain(|item| !is_mipo_hook_entry(item));
                    list.push(build_mipo_hook_entry(&host_exe, cli_event, &spec.id, "standard"));
                    hooks_obj.insert(hook_name.to_owned(), Value::Array(list));
                }
            }
        }
    }

    let after = serde_json::to_string_pretty(&root).unwrap_or_else(|_| "{}".to_owned()) + "\n";
    let ok = write_config_atomic(&settings_file, &before, &after).is_ok();
    if ok {
        apply_universal_mipo_only_policy_for_spec(home_dir, spec);
    }
    json!({
        "id": spec.id,
        "name": spec.name,
        "detected": true,
        "installed": ok,
        "settingsPath": settings_file.display().to_string(),
        "hostExe": host_exe.display().to_string(),
    })
}

pub fn hooks_status() -> Value {
    hooks_status_in(&home())
}

fn check_hook_installed_for_format(format: &str, settings_file: &Path) -> bool {
    let Ok(s) = fs::read_to_string(settings_file) else {
        return false;
    };
    let Ok(v) = serde_json::from_str::<Value>(&s) else {
        return false;
    };
    match format {
        "named" => v.get("mipo-guard").is_some_and(|g| {
            g.get("enabled").and_then(Value::as_bool) != Some(false)
                && g.get("PreToolUse")
                    .and_then(Value::as_array)
                    .is_some_and(|arr| arr.iter().any(is_mipo_hook_entry))
        }),
        "cursor" => v.get("hooks").is_some_and(|h| {
            ["beforeShellExecution", "preToolUse"].iter().all(|k| {
                h.get(*k)
                    .and_then(Value::as_array)
                    .is_some_and(|arr| arr.iter().any(is_mipo_hook_entry))
            })
        }),
        _ => v.get("hooks").is_some_and(|h| {
            ["UserPromptSubmit", "PreToolUse", "Stop"].iter().all(|k| {
                h.get(*k)
                    .and_then(Value::as_array)
                    .is_some_and(|arr| arr.iter().any(is_mipo_hook_entry))
            })
        }),
    }
}

pub(super) fn hooks_status_in(home_dir: &Path) -> Value {
    let mut agents = Vec::new();
    for spec in &all_agent_specs() {
        let Some(rel) = spec.hook_rel.as_deref() else { continue; };
        let fmt = spec.hook_format.as_deref().unwrap_or("standard");
        let detected = home_dir.join(&spec.dir_rel).is_dir()
            || spec_config_files(home_dir, spec).iter().any(|p| p.exists());
        let settings_file = home_dir.join(rel);
        let installed = check_hook_installed_for_format(fmt, &settings_file);
        agents.push(json!({
            "id": spec.id,
            "name": spec.name,
            "detected": detected,
            "installed": installed,
            "settingsPath": settings_file.display().to_string(),
        }));
    }
    json!({
        "ok": true,
        "agents": agents,
        "antiSkipMode": crate::activity::current_anti_skip_mode(),
    })
}

pub fn sync_agent_hooks() -> Value {
    sync_agent_hooks_in(&home(), None)
}

/// Automatically syncs anti-bypass hooks (and disables competing native memory keys) ONLY
/// for agents that already have MIPO MCP configured, leaving unconfigured tools untouched.
pub fn sync_hooks_for_configured_agents() -> Value {
    sync_hooks_for_configured_agents_in(&home(), None)
}

pub(super) fn sync_hooks_for_configured_agents_in(
    home_dir: &Path,
    override_exe: Option<&Path>,
) -> Value {
    let mut hook_results = Vec::new();
    for spec in &all_agent_specs() {
        let configured = spec_config_files(home_dir, spec)
            .iter()
            .any(|p| extract_spec_mipo_entry(spec, p).is_some());
        if !configured {
            continue;
        }
        if spec.hook_rel.is_some() {
            hook_results.push(sync_single_agent_hooks_in(home_dir, spec, override_exe));
        } else {
            apply_universal_mipo_only_policy_for_spec(home_dir, spec);
        }
    }
    json!({
        "ok": true,
        "hooks": hook_results,
    })
}

pub(super) fn sync_agent_hooks_in(home_dir: &Path, override_exe: Option<&Path>) -> Value {
    let mut hook_results = Vec::new();
    for spec in &all_agent_specs() {
        if spec.hook_rel.is_some() {
            hook_results.push(sync_single_agent_hooks_in(home_dir, spec, override_exe));
        }
    }
    let mut synced_guides = Vec::new();
    for spec in &all_agent_specs() {
        if spec.guide_rel.is_some()
            && (home_dir.join(&spec.dir_rel).is_dir()
                || spec_config_files(home_dir, spec).iter().any(|p| p.exists()))
        {
            let g = install_guide_in(home_dir, &spec.id);
            if !g.is_null() {
                synced_guides.push(json!({ "id": spec.id, "path": g }));
            }
        }
    }
    json!({
        "ok": true,
        "hooks": hook_results,
        "guides": synced_guides,
        "status": hooks_status_in(home_dir),
    })
}

pub fn install_batch(
    platforms: &[String],
    server: &str,
    token: &str,
) -> Result<Value, HostError> {
    install_batch_with_home(platforms, server, token, &home())
}

pub(super) fn install_batch_with_home(
    platforms: &[String],
    server: &str,
    token: &str,
    home_dir: &Path,
) -> Result<Value, HostError> {
    if !valid_token(token) {
        return Err(HostError::new("MEMORY_INVALID", "Invalid MCP token"));
    }
    let mut unique = Vec::new();
    for p in platforms {
        let trimmed = p.trim();
        if !trimmed.is_empty() && !unique.iter().any(|existing: &String| existing == trimmed) {
            unique.push(trimmed.to_owned());
        }
    }
    if unique.is_empty() {
        return Err(HostError::new(
            "INVALID_INPUT",
            "请选择至少一个需要导入的 Agent 工具",
        ));
    }

    let mut results = Vec::new();
    let mut installed_count = 0usize;
    let mut failed_count = 0usize;
    for platform in &unique {
        match install_with_home(platform, server, token, home_dir) {
            Ok(info) => {
                installed_count += 1;
                results.push(json!({
                    "platform": platform,
                    "ok": true,
                    "path": info.get("path").cloned().unwrap_or(Value::Null),
                    "guide": info.get("guide").cloned().unwrap_or(Value::Null),
                    "error": Value::Null,
                }));
            }
            Err(err) => {
                failed_count += 1;
                results.push(json!({
                    "platform": platform,
                    "ok": false,
                    "path": Value::Null,
                    "guide": Value::Null,
                    "error": err.message,
                }));
            }
        }
    }
    Ok(json!({
        "ok": installed_count > 0 && failed_count == 0,
        "installedCount": installed_count,
        "failedCount": failed_count,
        "results": results,
    }))
}

/// Records the SHA-256 hash of a minted or written MCP token alongside its owning account.
pub fn record_account_token(ctx: &AccountSyncContext, token: &str) {
    record_account_token_in(&store::browser_data_home(), ctx, token);
}

pub(super) fn record_account_token_in(data_home: &Path, ctx: &AccountSyncContext, token: &str) {
    if !valid_token(token) {
        return;
    }
    let server = normalize_server(&ctx.server);
    if server.is_empty() {
        return;
    }
    let hash = sha256_hex(token.trim());
    let mut ledger = load_ledger_in(data_home);
    ledger.tokens.retain(|entry| entry.sha256 != hash);
    ledger.tokens.insert(
        0,
        AgentTokenRecord {
            sha256: hash,
            account_id: ctx.account_id,
            email: ctx
                .email
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_owned),
            username: ctx
                .username
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_owned),
            server,
            recorded_at_ms: now_ms(),
        },
    );
    ledger.tokens.truncate(MAX_LEDGER_TOKENS);
    save_ledger_in(data_home, &ledger);
}

#[allow(dead_code)]
pub fn detect_agents() -> Value {
    detect_agents_for_account(None)
}

#[allow(dead_code)]
pub fn detect_agents_for_account(ctx: Option<&AccountSyncContext>) -> Value {
    let home_dir = home();
    let app_roots = default_app_roots(&home_dir);
    let extra_bins = default_extra_bins(&home_dir);
    let data_home = store::browser_data_home();
    detect_agents_with(
        &home_dir,
        &data_home,
        env::var_os("PATH").as_deref(),
        &extra_bins,
        &app_roots,
        ctx,
    )
}

/// Detects installed local AI agents and compares any existing `mipo` MCP config
/// strictly against the fixed local loopback endpoint (`http://127.0.0.1:27645/mcp`).
/// Never drifts or flags agents as stale when signing in/out of cloud sync.
pub fn detect_agents_for_local_mcp(local_base_url: &str, local_token: &str) -> Value {
    let home_dir = home();
    let app_roots = default_app_roots(&home_dir);
    let extra_bins = default_extra_bins(&home_dir);
    detect_agents_for_local_mcp_with(
        &home_dir,
        env::var_os("PATH").as_deref(),
        &extra_bins,
        &app_roots,
        local_base_url,
        local_token,
    )
}

pub(super) fn detect_agents_for_local_mcp_with(
    home_dir: &Path,
    path_env: Option<&std::ffi::OsStr>,
    extra_bins: &[PathBuf],
    app_roots: &[PathBuf],
    local_base_url: &str,
    local_token: &str,
) -> Value {
    let mut agents = Vec::new();
    let mut detected_count = 0usize;
    let mut auto_installable_count = 0usize;
    let mut needs_local_migration_count = 0usize;
    let mut quota_issue_count = 0usize;
    let mut quota_fixable_count = 0usize;

    for spec in &all_agent_specs() {
        let mut reasons = Vec::new();
        if let Some(cmd) = spec.cli.as_deref()
            && find_cli(cmd, path_env, extra_bins).is_some()
        {
            reasons.push(format!("{cmd} CLI"));
        }
        if let Some(bundle) = spec.app_bundle.as_deref()
            && find_app_bundle(bundle, app_roots).is_some()
        {
            reasons.push(bundle.to_owned());
        }
        let cfg_files = spec_config_files(home_dir, spec);
        let dir_path = home_dir.join(&spec.dir_rel);
        if cfg_files.iter().any(|p| p.exists()) || dir_path.exists() {
            reasons.push(format!("~/{}", spec.dir_rel));
        }
        let detected = !reasons.is_empty();
        if detected {
            detected_count += 1;
            if spec.auto_install {
                auto_installable_count += 1;
            }
        }

        let entries: Vec<ExtractedMipoEntry> = cfg_files
            .iter()
            .filter_map(|p| extract_spec_mipo_entry(spec, p))
            .collect();
        let already_configured = !entries.is_empty();
        let (matches_fixed_local, needs_sync) = if entries.is_empty() {
            (false, false)
        } else {
            let any_mismatch = entries
                .iter()
                .any(|entry| !entry_matches_local_mcp(local_base_url, local_token, entry));
            (!any_mismatch, any_mismatch)
        };
        if needs_sync {
            needs_local_migration_count += 1;
        }

        let quota_audit = quota::audit_agent_quota_health(home_dir, spec);
        let agent_fixable = quota_audit.fixable_count();
        quota_issue_count += quota_audit.warnings.len();
        quota_fixable_count += agent_fixable;

        let config_path_label = match spec.extra_config_rel.as_deref() {
            Some(extra) => format!("~/{} & ~/{extra}", spec.config_rel),
            None => format!("~/{}", spec.config_rel),
        };

        agents.push(json!({
            "id": spec.id,
            "name": spec.name,
            "detected": detected,
            "alreadyConfigured": already_configured,
            "configuredForCurrentAccount": matches_fixed_local,
            "needsAccountSync": needs_sync,
            "autoInstallSupported": spec.auto_install,
            "configPath": config_path_label,
            "guidePath": spec.guide_rel.as_deref().map(|g| format!("~/{g}")),
            "detectedBy": reasons.join(" · "),
            "quotaStatus": quota_audit.status(),
            "quotaFixableCount": agent_fixable,
            "quotaWarnings": quota_audit.warnings_json(),
        }));
    }

    let token_telemetry = quota::collect_agents_token_telemetry_in(home_dir);
    json!({
        "ok": true,
        "detectedCount": detected_count,
        "autoInstallableCount": auto_installable_count,
        "needsAccountSyncCount": needs_local_migration_count,
        "quotaIssueCount": quota_issue_count,
        "quotaFixableCount": quota_fixable_count,
        "tokenTelemetry": token_telemetry,
        "agents": agents,
    })
}

fn entry_matches_local_mcp(local_base_url: &str, local_token: &str, entry: &ExtractedMipoEntry) -> bool {
    if entry.is_stdio {
        return true;
    }
    let Some(raw_url) = entry.url.as_deref() else {
        return false;
    };
    if !url_matches_server(raw_url, local_base_url) {
        return false;
    }
    let Some(token) = entry.token.as_deref() else {
        return false;
    };
    token.trim() == local_token.trim()
}

/// Updates already-configured local agent files in-place to the fixed local loopback MCP endpoint.
/// Never creates configs for unconfigured agents and preserves all other MCP servers/rules.
pub fn update_existing_agents_to_local_mcp(
    local_base_url: &str,
    local_token: &str,
    only_needing_sync: bool,
) -> Result<Value, HostError> {
    update_existing_agents_to_local_mcp_in(&home(), local_base_url, local_token, only_needing_sync)
}

/// Refreshes existing MIPO managed guide blocks (`<!-- MIPO:BEGIN -->` ... `<!-- MIPO:END -->`)
/// in already-configured agent rule files without creating new files for unconfigured agents.
pub fn refresh_existing_agent_guides() -> usize {
    refresh_existing_agent_guides_in(&home())
}

pub(super) fn refresh_existing_agent_guides_in(home_dir: &Path) -> usize {
    let mut refreshed = 0usize;
    let mut seen_paths = BTreeSet::new();
    let mut refresh_file = |file: PathBuf, platform: &str| {
        if !seen_paths.insert(file.clone()) || !file.is_file() {
            return;
        }
        let Ok(before) = fs::read_to_string(&file) else {
            return;
        };
        if !before.contains(AGENT_GUIDE_BEGIN) || !before.contains(AGENT_GUIDE_END) {
            return;
        }
        let after = with_agent_guide_for_platform(&before, platform);
        if after != before && fs::write(&file, after).is_ok() {
            refreshed += 1;
        }
    };

    for spec in &all_agent_specs() {
        if let Some(guide_rel) = spec.guide_rel.as_deref() {
            refresh_file(home_dir.join(guide_rel), &spec.id);
        }
        if spec.id == "workbuddy" {
            let wb_dir = home_dir.join(".workbuddy");
            if wb_dir.is_dir() {
                refresh_file(wb_dir.join("MEMORY.md"), "workbuddy");
                if let Ok(entries) = fs::read_dir(&wb_dir) {
                    for entry in entries.flatten() {
                        let path = entry.path();
                        if path.is_dir()
                            && path
                                .file_name()
                                .and_then(|n| n.to_str())
                                .is_some_and(|n| n.starts_with("user-"))
                        {
                            refresh_file(path.join("MEMORY.md"), "workbuddy");
                        }
                    }
                }
            }
        }
    }
    refreshed
}

pub(super) fn update_existing_agents_to_local_mcp_in(
    home_dir: &Path,
    local_base_url: &str,
    local_token: &str,
    only_needing_sync: bool,
) -> Result<Value, HostError> {
    if !valid_token(local_token) {
        return Err(HostError::new("MEMORY_INVALID", "Invalid local MCP token"));
    }
    let url = mcp_url(local_base_url)?;
    let mut updated = Vec::new();
    let mut failed = Vec::new();
    let mut skipped = Vec::new();

    for spec in &all_agent_specs() {
        for cfg_file in spec_config_files(home_dir, spec) {
            let Some(entry) = extract_spec_mipo_entry(spec, &cfg_file) else {
                continue;
            };
            if entry.is_stdio {
                skipped.push(json!({
                    "id": spec.id,
                    "name": spec.name,
                    "path": cfg_file.display().to_string(),
                    "reason": "stdio",
                }));
                continue;
            }
            if only_needing_sync && entry_matches_local_mcp(local_base_url, local_token, &entry) {
                continue;
            }
            let Ok(before) = fs::read_to_string(&cfg_file) else {
                continue;
            };
            let update_result = if spec.json_key.is_none() {
                Ok(Some(codex_config(&before, &url, local_token)))
            } else {
                update_existing_json_config(&spec.id, &before, &url, local_token)
            };
            match update_result {
                Ok(Some(after)) => match write_config_atomic(&cfg_file, &before, &after) {
                    Ok(_) => {
                        let _ = install_guide_in(home_dir, &spec.id);
                        updated.push(json!({
                            "id": spec.id,
                            "name": spec.name,
                            "path": cfg_file.display().to_string(),
                        }));
                    }
                    Err(err) => failed.push(json!({
                        "id": spec.id,
                        "name": spec.name,
                        "path": cfg_file.display().to_string(),
                        "error": err.message,
                    })),
                },
                Ok(None) => {}
                Err(err) => failed.push(json!({
                    "id": spec.id,
                    "name": spec.name,
                    "path": cfg_file.display().to_string(),
                    "error": err.message,
                })),
            }
        }
    }

    let updated_count = updated.len();
    let failed_count = failed.len();
    Ok(json!({
        "ok": failed_count == 0,
        "attempted": updated_count > 0 || failed_count > 0,
        "updatedCount": updated_count,
        "failedCount": failed_count,
        "updated": updated,
        "failed": failed,
        "skipped": skipped,
        "url": url,
    }))
}

/// Returns IDs of already-configured local agents whose `mipo` MCP config does not match `ctx`.
#[allow(dead_code)]
pub fn configured_agents_needing_sync(ctx: Option<&AccountSyncContext>) -> Vec<String> {
    configured_agents_needing_sync_in(&home(), &store::browser_data_home(), ctx)
}

pub(super) fn configured_agents_needing_sync_in(
    home_dir: &Path,
    data_home: &Path,
    ctx: Option<&AccountSyncContext>,
) -> Vec<String> {
    let Some(account_ctx) = ctx else {
        return Vec::new();
    };
    let ledger = load_ledger_in(data_home);
    let mut ids = Vec::new();
    for spec in &all_agent_specs() {
        for cfg_file in spec_config_files(home_dir, spec) {
            let Some(entry) = extract_spec_mipo_entry(spec, &cfg_file) else {
                continue;
            };
            if !entry_matches_account(&ledger, account_ctx, &entry) {
                ids.push(spec.id.clone());
                break;
            }
        }
    }
    ids
}

/// Updates already-configured local agent config files in-place to the current account's endpoint and token.
/// Unconfigured agents are never created, and all non-`mipo` MCP servers / custom settings are preserved.
#[allow(dead_code)]
pub fn update_existing_configured_agents(
    ctx: &AccountSyncContext,
    token: &str,
    only_needing_sync: bool,
) -> Result<Value, HostError> {
    update_existing_configured_agents_in(
        &home(),
        &store::browser_data_home(),
        ctx,
        token,
        only_needing_sync,
    )
}

pub(super) fn update_existing_configured_agents_in(
    home_dir: &Path,
    data_home: &Path,
    ctx: &AccountSyncContext,
    token: &str,
    only_needing_sync: bool,
) -> Result<Value, HostError> {
    if !valid_token(token) {
        return Err(HostError::new("MEMORY_INVALID", "Invalid MCP token"));
    }
    let url = mcp_url(&ctx.server)?;
    let ledger = load_ledger_in(data_home);
    let target_ids: Option<BTreeSet<String>> = if only_needing_sync {
        Some(
            configured_agents_needing_sync_in(home_dir, data_home, Some(ctx))
                .into_iter()
                .collect(),
        )
    } else {
        None
    };

    let mut updated = Vec::new();
    let mut failed = Vec::new();
    let mut skipped = Vec::new();

    for spec in &all_agent_specs() {
        if let Some(targets) = &target_ids
            && !targets.contains(&spec.id)
        {
            continue;
        }
        for cfg_file in spec_config_files(home_dir, spec) {
            let Some(entry) = extract_spec_mipo_entry(spec, &cfg_file) else {
                continue;
            };
            if entry.is_stdio {
                skipped.push(json!({
                    "id": spec.id,
                    "name": spec.name,
                    "path": cfg_file.display().to_string(),
                    "reason": "stdio",
                }));
                continue;
            }
            if only_needing_sync && entry_matches_account(&ledger, ctx, &entry) {
                continue;
            }

            let Ok(before) = fs::read_to_string(&cfg_file) else {
                continue;
            };
            let update_result = if spec.json_key.is_none() {
                Ok(Some(codex_config(&before, &url, token)))
            } else {
                update_existing_json_config(&spec.id, &before, &url, token)
            };

            match update_result {
                Ok(Some(after)) => match write_config_atomic(&cfg_file, &before, &after) {
                    Ok(_) => {
                        let _ = install_guide_in(home_dir, &spec.id);
                        updated.push(json!({
                            "id": spec.id,
                            "name": spec.name,
                            "path": cfg_file.display().to_string(),
                        }));
                    }
                    Err(err) => failed.push(json!({
                        "id": spec.id,
                        "name": spec.name,
                        "path": cfg_file.display().to_string(),
                        "error": err.message,
                    })),
                },
                Ok(None) => {}
                Err(err) => failed.push(json!({
                    "id": spec.id,
                    "name": spec.name,
                    "path": cfg_file.display().to_string(),
                    "error": err.message,
                })),
            }
        }
    }

    record_account_token_in(data_home, ctx, token);
    let updated_count = updated.len();
    let failed_count = failed.len();

    Ok(json!({
        "ok": failed_count == 0,
        "attempted": updated_count > 0 || failed_count > 0,
        "updatedCount": updated_count,
        "failedCount": failed_count,
        "updated": updated,
        "failed": failed,
        "skipped": skipped,
        "url": url,
    }))
}

fn default_app_roots(home_dir: &Path) -> Vec<PathBuf> {
    let mut app_roots = vec![home_dir.join("Applications")];
    if cfg!(target_os = "macos") {
        app_roots.push(PathBuf::from("/Applications"));
    }
    app_roots
}

fn default_extra_bins(home_dir: &Path) -> Vec<PathBuf> {
    vec![
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
        home_dir.join(".local/bin"),
        home_dir.join(".npm-global/bin"),
        home_dir.join(".cargo/bin"),
        home_dir.join(".bun/bin"),
    ]
}

fn find_cli(
    cmd: &str,
    path_env: Option<&std::ffi::OsStr>,
    extra_bins: &[PathBuf],
) -> Option<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(raw) = path_env {
        dirs.extend(env::split_paths(raw));
    }
    dirs.extend(extra_bins.iter().cloned());
    let candidate_names: Vec<String> = if cfg!(windows) {
        vec![format!("{cmd}.exe"), format!("{cmd}.cmd"), cmd.to_owned()]
    } else {
        vec![cmd.to_owned()]
    };
    for dir in dirs {
        for name in &candidate_names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn find_app_bundle(bundle_name: &str, app_roots: &[PathBuf]) -> Option<PathBuf> {
    for root in app_roots {
        let path = root.join(bundle_name);
        if path.exists() {
            return Some(path);
        }
    }
    None
}

pub(super) fn detect_agents_with(
    home_dir: &Path,
    data_home: &Path,
    path_env: Option<&std::ffi::OsStr>,
    extra_bins: &[PathBuf],
    app_roots: &[PathBuf],
    ctx: Option<&AccountSyncContext>,
) -> Value {
    let ledger = load_ledger_in(data_home);
    let mut agents = Vec::new();
    let mut detected_count = 0usize;
    let mut auto_installable_count = 0usize;
    let mut needs_account_sync_count = 0usize;
    let mut quota_issue_count = 0usize;
    let mut quota_fixable_count = 0usize;

    for spec in &all_agent_specs() {
        let mut reasons = Vec::new();
        if let Some(cmd) = spec.cli.as_deref()
            && find_cli(cmd, path_env, extra_bins).is_some()
        {
            reasons.push(format!("{cmd} CLI"));
        }
        if let Some(bundle) = spec.app_bundle.as_deref()
            && find_app_bundle(bundle, app_roots).is_some()
        {
            reasons.push(bundle.to_owned());
        }
        let cfg_files = spec_config_files(home_dir, spec);
        let dir_path = home_dir.join(&spec.dir_rel);
        if cfg_files.iter().any(|p| p.exists()) || dir_path.exists() {
            reasons.push(format!("~/{}", spec.dir_rel));
        }
        let detected = !reasons.is_empty();
        if detected {
            detected_count += 1;
            if spec.auto_install {
                auto_installable_count += 1;
            }
        }

        let entries: Vec<ExtractedMipoEntry> = cfg_files
            .iter()
            .filter_map(|p| extract_spec_mipo_entry(spec, p))
            .collect();
        let already_configured = !entries.is_empty();
        let (configured_for_current, needs_account_sync) = if entries.is_empty() {
            (false, false)
        } else if let Some(account_ctx) = ctx {
            let any_stale = entries
                .iter()
                .any(|entry| !entry_matches_account(&ledger, account_ctx, entry));
            (!any_stale, any_stale)
        } else {
            (false, false)
        };
        if needs_account_sync {
            needs_account_sync_count += 1;
        }

        let quota_audit = quota::audit_agent_quota_health(home_dir, spec);
        let agent_fixable = quota_audit.fixable_count();
        quota_issue_count += quota_audit.warnings.len();
        quota_fixable_count += agent_fixable;

        let config_path_label = match spec.extra_config_rel.as_deref() {
            Some(extra) => format!("~/{} & ~/{extra}", spec.config_rel),
            None => format!("~/{}", spec.config_rel),
        };

        agents.push(json!({
            "id": spec.id,
            "name": spec.name,
            "detected": detected,
            "alreadyConfigured": already_configured,
            "configuredForCurrentAccount": configured_for_current,
            "needsAccountSync": needs_account_sync,
            "autoInstallSupported": spec.auto_install,
            "configPath": config_path_label,
            "guidePath": spec.guide_rel.as_deref().map(|g| format!("~/{g}")),
            "detectedBy": reasons.join(" · "),
            "quotaStatus": quota_audit.status(),
            "quotaFixableCount": agent_fixable,
            "quotaWarnings": quota_audit.warnings_json(),
        }));
    }

    json!({
        "ok": true,
        "detectedCount": detected_count,
        "autoInstallableCount": auto_installable_count,
        "needsAccountSyncCount": needs_account_sync_count,
        "quotaIssueCount": quota_issue_count,
        "quotaFixableCount": quota_fixable_count,
        "agents": agents,
    })
}

fn entry_matches_account(
    ledger: &AgentSyncLedger,
    ctx: &AccountSyncContext,
    entry: &ExtractedMipoEntry,
) -> bool {
    if entry.is_stdio {
        return true;
    }
    let Some(raw_url) = entry.url.as_deref() else {
        return false;
    };
    if !url_matches_server(raw_url, &ctx.server) {
        return false;
    }
    let Some(token) = entry.token.as_deref() else {
        return false;
    };
    let hash = sha256_hex(token);
    let target_server = normalize_server(&ctx.server);
    ledger.tokens.iter().any(|rec| {
        rec.sha256 == hash
            && normalize_server(&rec.server) == target_server
            && record_matches_account(rec, ctx)
    })
}

fn record_matches_account(rec: &AgentTokenRecord, ctx: &AccountSyncContext) -> bool {
    if store::account_identity_matches(
        rec.account_id,
        rec.email.as_deref(),
        ctx.account_id,
        ctx.email.as_deref(),
    ) {
        return true;
    }
    // Fallback only if neither side carries a positive ID or email.
    if rec.account_id <= 0
        && ctx.account_id <= 0
        && rec.email.is_none()
        && ctx.email.is_none()
    {
        return matches!(
            (rec.username.as_deref(), ctx.username.as_deref()),
            (Some(a), Some(b)) if !a.trim().is_empty() && a.trim().eq_ignore_ascii_case(b.trim())
        );
    }
    false
}

