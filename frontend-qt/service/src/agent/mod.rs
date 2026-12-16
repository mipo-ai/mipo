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
#[cfg(test)]
mod tests;

use parsers::*;

const NAME: &str = "mipo";
const AGENT_GUIDE_BEGIN: &str = "<!-- MIPO:BEGIN -->";
const AGENT_GUIDE_END: &str = "<!-- MIPO:END -->";
const LEDGER_REL_PATH: &str = "account/agent-sync.json";
const MAX_LEDGER_TOKENS: usize = 64;

pub const AGENT_GUIDE: &str = "## MIPO (AI memory & optional sub-apps)\n\n\
The `mipo` MCP server provides your account's long-term AI memory, plus optional user-installed MIPO sub-apps (`apps.invoke`) when the user chooses to use them.\n\n\
### Mandatory MIPO MCP Policy (AI Memory)\n\
- **AI memory & tasks**: Use the `mipo` MCP server for account AI memory and tasks (`task.begin`, `task.finish`, `memory.*`, `skill.*`). Never silently skip memory/task calls when `mipo` MCP fails due to connection or auth.\n\
- **Optional sub-apps (user-decided, never forced)**: Whether to use MIPO browser (`mipo.chromium`) or any MIPO sub-app (`apps.invoke` / `browser.*`) is **entirely up to the user**—do NOT force or default to MIPO sub-apps. Only invoke a MIPO sub-app when the user explicitly asks to use it and it is installed in MIPO; otherwise (or if a sub-app is not installed / absent from `tools/list` / returns `fallback_to_native: true` / `APP_NOT_FOUND`), directly use your own native/original browser, web-fetch, or local tools without reporting an error or asking the user to install anything.\n\
- **Connection failure (for memory/tasks or user-requested MIPO apps)**: If a single call fails with a transient HTTP/transport error (such as `Transport send error`, `HTTP request failed`, or an idle connection reset), retry that call once so the MCP client opens a fresh connection. If it still fails, or if the `mipo` MCP server cannot be reached, is signed out (`MIPO_SIGNED_OUT`), or reports the local MIPO client offline when operating a user-requested MIPO app (`MIPO_APPS_OFFLINE`, `MIPO_BROWSER_CONTROL_OFF`, `MIPO_NO_ANSWER`), STOP and report the disconnect clearly to the user. Explicitly ask **「是否继续？」** (`是/继续` = temporarily bypass MIPO restrictions for this session; `否/等待` = wait for MIPO to reconnect), and provide actionable recovery steps (restart MIPO Client, restart this AI tool / refresh MCP connection, Sign in, or re-import connection in MIPO `Agent 管理 → MCP 连接`).\n\
- **Permission / authorization denial**: If `mipo` MCP rejects a call due to missing authentication, revoked token, missing scope, or denied/read-only/paused permission (`AUTH_REQUIRED`, `MCP_SCOPE_DENIED`, `APP_AI_DENIED`, `APP_AI_READ_ONLY`, or paused/stopped control), tell the user the exact error code and which permission is missing so they can enable or approve it in MIPO (`Agent 管理 → MCP 连接 / 权限管理`).\n\n\
### AI memory\n\
- At the start of a real task, call `task.begin` with the repository name as `project`, a concise single-line `title` (<= 100 chars), a detailed `details` description (scope/background/plan), and a non-empty `steps` checklist. Never read `task.list` / `task.status` or perform writes/sub-app actions until you have created **your own** active task via `task.begin` (tasks belonging to other AI tools are read-only context and never replace your own task). Read and apply the returned preferences, experiences and related tasks.\n\
- As you progress through `steps`, call `task.record` on your own `task_id` to update `current_step`, completed `steps`, and `summary` (multi-step tasks require at least one `task.record` progress update before finishing).\n\
- When waiting on async builds/tests or setting an end-of-turn countdown, call `task.watch` (`http_json`, `file_condition`, `git_condition`, `process_exit`, or `deadline_checkin`) so MIPO's background daemon verifies completion or moves unfinished work to `待确认` without blocking.\n\
- Finish with `task.finish`: record one primary result and the experience the task taught.\n\
- Save lasting preferences, facts and decisions with `memory.save`; use `memory.recall` or `memory.search` as needed. Find reusable skills with `skill.search` and read them before use.\n\
- Memories are unified and shared across all authorized AI tools on this account while attributing `source_agent` to the writing tool, so you can build on, reinforce, or filter memories from any agent.\n\
- Save memory in English. Never save passwords, tokens, keys or cookies.\n\
- For possible_duplicate, choose NEW, REINFORCE or CORRECT with a target instead of saving a duplicate.\n\n\
### Optional MIPO Sub-Apps & Browser (`apps.invoke`, user-decided)\n\
- Using MIPO browser (`mipo.chromium`) or other MIPO sub-apps (`mipo.design`, `mipo.mindmap`, `mipo.photo`, `mipo.concat`, `mipo.solidcraft`, `mipo.openide`, `mipo.appguard`, `mipo.devproxy`, `mipo.remote`, `mipo.loadtest`, `mipo.sniffer`, `mipo.emulator`, or third-party `.mipoapp` packages) is completely optional and decided by the user.\n\
- Only call `apps.invoke` / `browser.*` when the user explicitly requests operating that MIPO sub-app and it is installed; for general web browsing, searching, or local tasks, use your own native/original tools freely without forcing MIPO sub-apps or asking the user to install them.\n\
- When the user explicitly asks to use an installed MIPO browser or sub-app, respect per-app permissions in MIPO Agent Management and pause if the user pauses control in MIPO.";

pub const AGENT_GUIDE_ANTIGRAVITY: &str = "## MIPO (AI memory & optional sub-apps)\n\n\
The `mipo` MCP server provides your account's long-term AI memory, plus optional user-installed MIPO sub-apps (`apps_invoke`) when the user chooses to use them.\n\n\
### Mandatory MIPO MCP Policy (AI Memory)\n\
- **AI memory & tasks**: Use the `mipo` MCP server for account AI memory and tasks (`task_begin`, `task_finish`, `memory_*`, `skill_*`). Never silently skip memory/task calls when `mipo` MCP fails due to connection or auth.\n\
- **Optional sub-apps (user-decided, never forced)**: Whether to use MIPO browser (`mipo.chromium`) or any MIPO sub-app (`apps_invoke` / `browser_*`) is **entirely up to the user**—do NOT force or default to MIPO sub-apps. Only invoke a MIPO sub-app when the user explicitly asks to use it and it is installed in MIPO; otherwise (or if a sub-app is not installed / absent from `tools/list` / returns `fallback_to_native: true` / `APP_NOT_FOUND`), directly use your own native/original browser, web-fetch, or local tools without reporting an error or asking the user to install anything.\n\
- **Connection failure (for memory/tasks or user-requested MIPO apps)**: If a single call fails with a transient HTTP/transport error (such as `Transport send error`, `HTTP request failed`, or an idle connection reset), retry that call once so the MCP client opens a fresh connection. If it still fails, or if the `mipo` MCP server cannot be reached, is signed out (`MIPO_SIGNED_OUT`), or reports the local MIPO client offline when operating a user-requested MIPO app (`MIPO_APPS_OFFLINE`, `MIPO_BROWSER_CONTROL_OFF`, `MIPO_NO_ANSWER`), STOP and report the disconnect clearly to the user. Explicitly ask **「是否继续？」** (`是/继续` = temporarily bypass MIPO restrictions for this session; `否/等待` = wait for MIPO to reconnect), and provide actionable recovery steps (restart MIPO Client, restart this AI tool / refresh MCP connection, Sign in, or re-import connection in MIPO `Agent 管理 → MCP 连接`).\n\
- **Permission / authorization denial**: If `mipo` MCP rejects a call due to missing authentication, revoked token, missing scope, or denied/read-only/paused permission (`AUTH_REQUIRED`, `MCP_SCOPE_DENIED`, `APP_AI_DENIED`, `APP_AI_READ_ONLY`, or paused/stopped control), tell the user the exact error code and which permission is missing so they can enable or approve it in MIPO (`Agent 管理 → MCP 连接 / 权限管理`).\n\n\
### AI memory\n\
- At the start of a real task, call `task_begin` with the repository name as `project`, a concise single-line `title` (<= 100 chars), a detailed `details` description (scope/background/plan), and a non-empty `steps` checklist. Never read `task_list` / `task_status` or perform writes/sub-app actions until you have created **your own** active task via `task_begin` (tasks belonging to other AI tools are read-only context and never replace your own task). Read and apply the returned preferences, experiences and related tasks.\n\
- As you progress through `steps`, call `task_record` on your own `task_id` to update `current_step`, completed `steps`, and `summary` (multi-step tasks require at least one `task_record` progress update before finishing).\n\
- When waiting on async builds/tests or setting an end-of-turn countdown, call `task_watch` (`http_json`, `file_condition`, `git_condition`, `process_exit`, or `deadline_checkin`) so MIPO's background daemon verifies completion or moves unfinished work to `待确认` without blocking.\n\
- Finish with `task_finish`: record one primary result and the experience the task taught.\n\
- Save lasting preferences, facts and decisions with `memory_save`; use `memory_recall` or `memory_search` as needed. Find reusable skills with `skill_search` and read them before use.\n\
- Memories are unified and shared across all authorized AI tools on this account while attributing `source_agent` to the writing tool, so you can build on, reinforce, or filter memories from any agent.\n\
- Save memory in English. Never save passwords, tokens, keys or cookies.\n\
- For possible_duplicate, choose NEW, REINFORCE or CORRECT with a target instead of saving a duplicate.\n\n\
### Optional MIPO Sub-Apps & Browser (`apps_invoke`, user-decided)\n\
- Using MIPO browser (`mipo.chromium`) or other MIPO sub-apps (`mipo.design`, `mipo.mindmap`, `mipo.photo`, `mipo.concat`, `mipo.solidcraft`, `mipo.openide`, `mipo.appguard`, `mipo.devproxy`, `mipo.remote`, `mipo.loadtest`, `mipo.sniffer`, `mipo.emulator`, or third-party `.mipoapp` packages) is completely optional and decided by the user.\n\
- Only call `apps_invoke` / `browser_*` when the user explicitly requests operating that MIPO sub-app and it is installed; for general web browsing, searching, or local tasks, use your own native/original tools freely without forcing MIPO sub-apps or asking the user to install them.\n\
- When the user explicitly asks to use an installed MIPO browser or sub-app, respect per-app permissions in MIPO Agent Management and pause if the user pauses control in MIPO.";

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
        json_key: Some("context_servers"),
    },
];

pub(super) fn spec_config_files(home_dir: &Path, spec: &AgentSpec) -> Vec<PathBuf> {
    let mut files = vec![home_dir.join(spec.config_rel)];
    if let Some(extra) = spec.extra_config_rel {
        files.push(home_dir.join(extra));
    }
    files
}

pub(super) fn find_spec(platform: &str) -> Option<&'static AgentSpec> {
    AGENT_SPECS.iter().find(|spec| spec.id == platform)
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
    spec: &AgentSpec,
    file: &Path,
    url: &str,
    token: &str,
) -> Result<Value, HostError> {
    let before = fs::read_to_string(file).unwrap_or_default();
    let after = if spec.json_key.is_none() {
        codex_config(&before, url, token)
    } else {
        json_config(spec.id, &before, url, token)?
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
    let files = spec_config_files(home_dir, spec);
    let primary_file = &files[0];
    let backup = write_spec_config_file(spec, primary_file, &url, token)?;
    let mut extra_path = Value::Null;
    for extra_file in files.iter().skip(1) {
        let _ = write_spec_config_file(spec, extra_file, &url, token)?;
        extra_path = json!(extra_file.display().to_string());
    }
    let guide = install_guide_in(home_dir, platform);
    if matches!(platform, "workbuddy" | "claude-code") {
        let _ = sync_single_agent_hooks_in(home_dir, platform, None);
    }
    Ok(json!({"path": primary_file, "extraPath": extra_path, "backup": backup, "guide": guide, "url": url}))
}

fn resolve_hook_host_exe(override_exe: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = override_exe {
        return Some(p.to_path_buf());
    }
    #[cfg(target_os = "macos")]
    {
        let bundle_bin = PathBuf::from("/Applications/MIPO AI.app/Contents/MacOS/mipo-ai-host");
        if bundle_bin.is_file() {
            return Some(bundle_bin);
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

fn hook_settings_rel(platform: &str) -> Option<&'static str> {
    match platform {
        "workbuddy" => Some(".workbuddy/settings.json"),
        "claude-code" => Some(".claude/settings.json"),
        _ => None,
    }
}

fn is_mipo_hook_entry(entry: &Value) -> bool {
    if entry.get("mipoHookId").and_then(Value::as_str).is_some() {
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

fn build_mipo_hook_entry(host_exe: &Path, event: &str, platform: &str) -> Value {
    let exe_str = host_exe.display().to_string();
    let cmd = format!("\"{exe_str}\" --hook {event} --agent {platform}");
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

fn sync_single_agent_hooks_in(
    home_dir: &Path,
    platform: &str,
    override_exe: Option<&Path>,
) -> Value {
    let Some(rel) = hook_settings_rel(platform) else {
        return json!({ "id": platform, "supported": false });
    };
    let Some(spec) = find_spec(platform) else {
        return json!({ "id": platform, "supported": false });
    };
    let dir_path = home_dir.join(spec.dir_rel);
    if !dir_path.is_dir() {
        return json!({ "id": platform, "detected": false, "installed": false });
    }
    let Some(host_exe) = resolve_hook_host_exe(override_exe) else {
        return json!({
            "id": platform,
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
            list.push(build_mipo_hook_entry(&host_exe, cli_event, platform));
            hooks_obj.insert(hook_name.to_owned(), Value::Array(list));
        }
    }
    let after = serde_json::to_string_pretty(&root).unwrap_or_else(|_| "{}".to_owned()) + "\n";
    let ok = write_config_atomic(&settings_file, &before, &after).is_ok();
    json!({
        "id": platform,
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

pub(super) fn hooks_status_in(home_dir: &Path) -> Value {
    let mut agents = Vec::new();
    for platform in ["workbuddy", "claude-code"] {
        let Some(spec) = find_spec(platform) else { continue; };
        let Some(rel) = hook_settings_rel(platform) else { continue; };
        let detected = home_dir.join(spec.dir_rel).is_dir();
        let settings_file = home_dir.join(rel);
        let installed = fs::read_to_string(&settings_file)
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .and_then(|v| v.get("hooks").cloned())
            .is_some_and(|h| {
                ["UserPromptSubmit", "PreToolUse", "Stop"].iter().all(|k| {
                    h.get(*k)
                        .and_then(Value::as_array)
                        .is_some_and(|arr| arr.iter().any(is_mipo_hook_entry))
                })
            });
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

pub(super) fn sync_agent_hooks_in(home_dir: &Path, override_exe: Option<&Path>) -> Value {
    let mut hook_results = Vec::new();
    for platform in ["workbuddy", "claude-code"] {
        hook_results.push(sync_single_agent_hooks_in(home_dir, platform, override_exe));
    }
    let mut synced_guides = Vec::new();
    for spec in AGENT_SPECS {
        if spec.guide_rel.is_some()
            && (home_dir.join(spec.dir_rel).is_dir()
                || spec_config_files(home_dir, spec).iter().any(|p| p.exists()))
        {
            let g = install_guide_in(home_dir, spec.id);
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

    for spec in AGENT_SPECS {
        let mut reasons = Vec::new();
        if let Some(cmd) = spec.cli
            && find_cli(cmd, path_env, extra_bins).is_some()
        {
            reasons.push(format!("{cmd} CLI"));
        }
        if let Some(bundle) = spec.app_bundle
            && find_app_bundle(bundle, app_roots).is_some()
        {
            reasons.push(bundle.to_owned());
        }
        let cfg_files = spec_config_files(home_dir, spec);
        let dir_path = home_dir.join(spec.dir_rel);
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

        let config_path_label = match spec.extra_config_rel {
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
            "guidePath": spec.guide_rel.map(|g| format!("~/{g}")),
            "detectedBy": reasons.join(" · "),
        }));
    }

    json!({
        "ok": true,
        "detectedCount": detected_count,
        "autoInstallableCount": auto_installable_count,
        "needsAccountSyncCount": needs_local_migration_count,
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

    for spec in AGENT_SPECS {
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
                update_existing_json_config(spec.id, &before, &url, local_token)
            };
            match update_result {
                Ok(Some(after)) => match write_config_atomic(&cfg_file, &before, &after) {
                    Ok(_) => {
                        let _ = install_guide_in(home_dir, spec.id);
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
    for spec in AGENT_SPECS {
        for cfg_file in spec_config_files(home_dir, spec) {
            let Some(entry) = extract_spec_mipo_entry(spec, &cfg_file) else {
                continue;
            };
            if !entry_matches_account(&ledger, account_ctx, &entry) {
                ids.push(spec.id.to_owned());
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

    for spec in AGENT_SPECS {
        if let Some(targets) = &target_ids
            && !targets.contains(spec.id)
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
                update_existing_json_config(spec.id, &before, &url, token)
            };

            match update_result {
                Ok(Some(after)) => match write_config_atomic(&cfg_file, &before, &after) {
                    Ok(_) => {
                        let _ = install_guide_in(home_dir, spec.id);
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

    for spec in AGENT_SPECS {
        let mut reasons = Vec::new();
        if let Some(cmd) = spec.cli
            && find_cli(cmd, path_env, extra_bins).is_some()
        {
            reasons.push(format!("{cmd} CLI"));
        }
        if let Some(bundle) = spec.app_bundle
            && find_app_bundle(bundle, app_roots).is_some()
        {
            reasons.push(bundle.to_owned());
        }
        let cfg_files = spec_config_files(home_dir, spec);
        let dir_path = home_dir.join(spec.dir_rel);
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

        let config_path_label = match spec.extra_config_rel {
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
            "guidePath": spec.guide_rel.map(|g| format!("~/{g}")),
            "detectedBy": reasons.join(" · "),
        }));
    }

    json!({
        "ok": true,
        "detectedCount": detected_count,
        "autoInstallableCount": auto_installable_count,
        "needsAccountSyncCount": needs_account_sync_count,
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

