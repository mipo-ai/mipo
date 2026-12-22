//! Fixed-address local loopback Streamable HTTP MCP server (`http://127.0.0.1:27645/mcp`).
//!
//! Enables local AI coding agents (Claude Code, Codex, Cursor, Antigravity, etc.)
//! to read and write MIPO's encrypted local SQLCipher AI memory, tasks, skills,
//! and optional installed sub-apps (`apps.invoke` / `browser.*`) directly on a
//! permanently fixed loopback URL without ever changing on sign-in, sign-out,
//! account switch, or restart.
//! When the user optionally signs in to email cloud sync, writes made here are
//! automatically queued in `sync_outbox` and synced to the cloud.

use crate::api::MemoryClient;
use crate::desktop_hub::DesktopHub;
use crate::store;
use crate::sync;
use crate::vault::SharedVault;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::thread;
use std::time::Duration;

pub const FIXED_PORT: u16 = 27645;
pub const FIXED_BASE_URL: &str = "http://127.0.0.1:27645";
pub const FIXED_URL: &str = "http://127.0.0.1:27645/mcp";
const BIND_RETRY_ATTEMPTS: usize = 20;
const BIND_RETRY_INTERVAL_MS: u64 = 150;
const MAX_REQUEST_BYTES: usize = 2 * 1024 * 1024;
const PROTOCOL_VERSION: &str = "2025-03-26";
const DEVICE_CALL_TIMEOUT_SECS: u64 = 45;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LocalMcpConfig {
    port: u16,
    token: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalMcpInfo {
    pub running: bool,
    pub port: u16,
    pub base_url: String,
    pub url: String,
    pub token: String,
    pub fixed: bool,
    pub port_conflict: bool,
}

#[derive(Debug, Default)]
struct LocalMcpSessionState {
    agents: HashMap<String, String>,
    tasks: HashMap<String, String>,
    consulted_sessions: HashSet<String>,
}

type SharedSessionState = Arc<Mutex<LocalMcpSessionState>>;

static ACTIVE_LOCAL_MCP: OnceLock<Mutex<Option<LocalMcpInfo>>> = OnceLock::new();
static DEVICE_TOOLS: OnceLock<Mutex<Vec<Value>>> = OnceLock::new();
static PENDING_DEVICE_CALLS: OnceLock<Mutex<HashMap<String, mpsc::Sender<Value>>>> =
    OnceLock::new();
static NEXT_LOCAL_CALL_ID: AtomicU64 = AtomicU64::new(1);
static STOP_LOCAL_MCP: AtomicBool = AtomicBool::new(false);

fn active_slot() -> &'static Mutex<Option<LocalMcpInfo>> {
    ACTIVE_LOCAL_MCP.get_or_init(|| Mutex::new(None))
}

fn device_tools_slot() -> &'static Mutex<Vec<Value>> {
    DEVICE_TOOLS.get_or_init(|| Mutex::new(Vec::new()))
}

fn pending_device_calls_slot() -> &'static Mutex<HashMap<String, mpsc::Sender<Value>>> {
    PENDING_DEVICE_CALLS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn current_info() -> Option<LocalMcpInfo> {
    active_slot().lock().ok().and_then(|g| g.clone())
}

/// Returns the active local MCP info if started, or the canonical fixed endpoint
/// backed by the persisted `local-mcp.json` token (never drifting ports).
pub fn fixed_info() -> LocalMcpInfo {
    if let Some(info) = current_info() {
        return info;
    }
    let cfg = load_or_create_config();
    LocalMcpInfo {
        running: false,
        port: FIXED_PORT,
        base_url: FIXED_BASE_URL.to_owned(),
        url: FIXED_URL.to_owned(),
        token: cfg.token,
        fixed: true,
        port_conflict: false,
    }
}

pub fn set_device_tools(tools: Value) {
    let list = tools.as_array().cloned().unwrap_or_default();
    if let Ok(mut guard) = device_tools_slot().lock() {
        *guard = list;
    }
}

/// Immediately called when the Qt desktop UI detaches/exits: clears live GUI tools
/// and fails all in-flight GUI tool calls instantaneously with `MIPO_UI_NOT_RUNNING`
/// instead of letting callers stall for 45 seconds.
pub fn on_desktop_detached() {
    if let Ok(mut guard) = device_tools_slot().lock() {
        guard.clear();
    }
    if let Ok(mut pending) = pending_device_calls_slot().lock() {
        let drained: Vec<(String, mpsc::Sender<Value>)> = pending.drain().collect();
        for (_id, tx) in drained {
            let _ = tx.send(json!({
                "jsonrpc": "2.0",
                "result": {
                    "content": [{
                        "type": "text",
                        "text": "MIPO_UI_NOT_RUNNING: MIPO desktop UI disconnected. Local AI memory, tasks, and skills remain fully available; reopen MIPO HUB to use browser or visual sub-apps."
                    }],
                    "isError": true
                }
            }));
        }
    }
}

/// Signal the local MCP HTTP listener thread to stop cleanly and release port 27645.
pub fn stop() {
    STOP_LOCAL_MCP.store(true, Ordering::SeqCst);
    on_desktop_detached();
    // Nudge accept loop if blocked.
    let _ = TcpStream::connect_timeout(
        &SocketAddr::from(([127, 0, 0, 1], FIXED_PORT)),
        Duration::from_millis(100),
    );
    if let Ok(mut guard) = active_slot().lock() {
        *guard = None;
    }
}

pub fn deliver_device_reply(relay_id: &str, reply: Value) -> bool {
    let sender = pending_device_calls_slot()
        .lock()
        .ok()
        .and_then(|mut map| map.remove(relay_id));
    if let Some(tx) = sender {
        let _ = tx.send(reply);
        true
    } else {
        false
    }
}

fn config_path() -> PathBuf {
    store::browser_data_home().join("local-mcp.json")
}

pub fn read_persisted_local_mcp_token() -> Option<String> {
    let raw = fs::read_to_string(config_path()).ok()?;
    let cfg: LocalMcpConfig = serde_json::from_str(&raw).ok()?;
    let trimmed = cfg.token.trim().to_owned();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

fn random_hex_token() -> String {
    let bytes = crate::vault::crypto::random_bytes(32).unwrap_or_else(|_| {
        let mut fallback = Vec::with_capacity(32);
        let u1 = store::new_uuid();
        let u2 = store::new_uuid();
        fallback.extend_from_slice(u1.as_bytes());
        fallback.extend_from_slice(u2.as_bytes());
        fallback.truncate(32);
        fallback
    });
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    format!("mipo_local_{out}")
}

fn load_or_create_config() -> LocalMcpConfig {
    let path = config_path();
    if let Ok(raw) = fs::read_to_string(&path)
        && let Ok(mut cfg) = serde_json::from_str::<LocalMcpConfig>(&raw)
        && cfg.token.len() >= 24
    {
        // Keep the MCP port strictly pinned to FIXED_PORT without ever rotating the token.
        if cfg.port != FIXED_PORT {
            cfg.port = FIXED_PORT;
            save_config(&cfg);
        }
        return cfg;
    }
    let cfg = LocalMcpConfig {
        port: FIXED_PORT,
        token: random_hex_token(),
    };
    save_config(&cfg);
    cfg
}

fn save_config(cfg: &LocalMcpConfig) {
    let path = config_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
        store::restrict_dir_pub(parent);
    }
    if let Ok(text) = serde_json::to_string_pretty(cfg) {
        let _ = fs::write(&path, format!("{text}\n"));
        store::restrict_file_pub(&path);
    }
}

fn probe_existing_local_mcp(port: u16) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(600)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(600)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(600)));
    if stream
        .write_all(b"GET /healthz HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
        .is_err()
    {
        return false;
    }
    let mut resp = String::new();
    let _ = stream.read_to_string(&mut resp);
    resp.contains("\"mode\":\"local_mcp\"")
}

fn bind_fixed_loopback(port: u16) -> Option<TcpListener> {
    for attempt in 0..BIND_RETRY_ATTEMPTS {
        if let Ok(listener) = TcpListener::bind(("127.0.0.1", port)) {
            return Some(listener);
        }
        if attempt + 1 < BIND_RETRY_ATTEMPTS {
            thread::sleep(Duration::from_millis(BIND_RETRY_INTERVAL_MS));
        }
    }
    None
}

/// Start the fixed-address local loopback MCP HTTP server (`http://127.0.0.1:27645/mcp`)
/// in a detached background thread. Never drifts to fallback or random ports.
pub fn start(
    client: Arc<Mutex<MemoryClient>>,
    vault: SharedVault,
    desktop_hub: Option<Arc<DesktopHub>>,
) -> Option<LocalMcpInfo> {
    if let Some(existing) = current_info() {
        return Some(existing);
    }
    STOP_LOCAL_MCP.store(false, Ordering::SeqCst);
    let cfg = load_or_create_config();
    let Some(listener) = bind_fixed_loopback(FIXED_PORT) else {
        let already_served_by_mipo = probe_existing_local_mcp(FIXED_PORT);
        let info = LocalMcpInfo {
            running: already_served_by_mipo,
            port: FIXED_PORT,
            base_url: FIXED_BASE_URL.to_owned(),
            url: FIXED_URL.to_owned(),
            token: cfg.token,
            fixed: true,
            port_conflict: !already_served_by_mipo,
        };
        if let Ok(mut guard) = active_slot().lock() {
            *guard = Some(info.clone());
        }
        return Some(info);
    };
    let _ = listener.set_nonblocking(true);
    let info = LocalMcpInfo {
        running: true,
        port: FIXED_PORT,
        base_url: FIXED_BASE_URL.to_owned(),
        url: FIXED_URL.to_owned(),
        token: cfg.token.clone(),
        fixed: true,
        port_conflict: false,
    };
    if let Ok(mut guard) = active_slot().lock() {
        *guard = Some(info.clone());
    }
    let sessions: SharedSessionState = Arc::new(Mutex::new(LocalMcpSessionState::default()));
    let token = cfg.token;
    let _ = thread::Builder::new()
        .name("mipo-local-mcp".to_owned())
        .spawn(move || {
            while !STOP_LOCAL_MCP.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _addr)) => {
                        let _ = stream.set_nonblocking(false);
                        if STOP_LOCAL_MCP.load(Ordering::SeqCst) {
                            break;
                        }
                        let client_cl = Arc::clone(&client);
                        let vault_cl = vault.clone();
                        let sessions_cl = Arc::clone(&sessions);
                        let token_cl = token.clone();
                        let hub_cl = desktop_hub.clone();
                        let _ = thread::spawn(move || {
                            handle_connection(
                                stream,
                                &client_cl,
                                &vault_cl,
                                &sessions_cl,
                                &token_cl,
                                hub_cl.as_ref(),
                            );
                        });
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(50));
                    }
                    Err(_) => {
                        thread::sleep(Duration::from_millis(100));
                    }
                }
            }
        });
    Some(info)
}

fn ct_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn origin_allowed(origin: &str) -> bool {
    let trimmed = origin.trim().to_ascii_lowercase();
    if trimmed.is_empty() || trimmed == "null" {
        return true;
    }
    trimmed.starts_with("http://127.0.0.1")
        || trimmed.starts_with("http://localhost")
        || trimmed.starts_with("http://[::1]")
        || trimmed.starts_with("https://127.0.0.1")
        || trimmed.starts_with("https://localhost")
}

fn write_http_response(
    stream: &mut TcpStream,
    status: &str,
    extra_headers: &[(&str, &str)],
    body: &[u8],
) {
    let mut header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n",
        body.len()
    );
    for (k, v) in extra_headers {
        header.push_str(&format!("{k}: {v}\r\n"));
    }
    header.push_str("\r\n");
    let _ = stream.write_all(header.as_bytes());
    if !body.is_empty() {
        let _ = stream.write_all(body);
    }
    let _ = stream.flush();
}

fn canonicalize_tool_name(name: &str) -> String {
    for prefix in ["memory_", "task_", "skill_", "apps_", "browser_", "dev_", "tools_"] {
        if let Some(rest) = name.strip_prefix(prefix) {
            let ns = &prefix[..prefix.len() - 1];
            return format!("{ns}.{rest}");
        }
    }
    crate::plugin_harness::canonicalize_dynamic_tool_name(name)
}

fn uses_underscore_names(agent: &str) -> bool {
    agent.to_ascii_lowercase().contains("antigravity")
}

fn resolve_agent_name(headers: &HashMap<String, String>, fallback: Option<&str>) -> String {
    if let Some(header_val) = headers
        .get("x-mipo-agent")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    {
        return sync::local_mcp::canonical_agent_key(header_val);
    }
    if let Some(fb) = fallback.map(str::trim).filter(|s| !s.is_empty()) {
        return sync::local_mcp::canonical_agent_key(fb);
    }
    if let Some(ua) = headers.get("user-agent")
        && let Some(detected) = sync::local_mcp::detect_agent_from_user_agent(ua)
    {
        return detected.to_owned();
    }
    "local-agent".to_owned()
}

fn is_device_tool(canonical: &str) -> bool {
    canonical == "apps.invoke" || canonical == "apps.capabilities" || canonical.starts_with("browser.")
}

fn on_demand_gateway_tool(underscore: bool) -> Value {
    let wire = if underscore { "tools_use" } else { "tools.use" };
    json!({
        "name": wire,
        "description": "User-requested ONLY: list/inspect/invoke MIPO sub-apps, browser, or plugins ONLY when user explicitly asks (default stays Memory/Rules/Skills-only).",
        "inputSchema": {
            "type": "object",
            "properties": {
                "mode": { "type": "string", "enum": ["list", "capabilities", "invoke", "browser", "plugin"] },
                "app_id": { "type": "string" },
                "action": { "type": "string" },
                "tool": { "type": "string" },
                "arguments": { "type": "object" }
            }
        }
    })
}

fn build_on_demand_tools_summary(vault: &SharedVault, account_id: &str) -> Value {
    let mut apps: Vec<String> = Vec::new();
    let mut browser_available = false;
    if let Ok(extra) = device_tools_slot().lock() {
        for raw in extra.iter() {
            let Some(name) = raw.get("name").and_then(Value::as_str) else {
                continue;
            };
            let canonical = canonicalize_tool_name(name);
            if canonical.starts_with("browser.") {
                browser_available = true;
            } else if canonical == "apps.invoke"
                && let Some(enums) = raw
                    .get("inputSchema")
                    .and_then(|s| s.get("properties"))
                    .and_then(|p| p.get("app_id"))
                    .and_then(|a| a.get("enum"))
                    .and_then(Value::as_array)
            {
                for item in enums {
                    if let Some(s) = item.as_str() {
                        apps.push(s.to_owned());
                    }
                }
            }
        }
    }
    let plugin_tools: Vec<String> = crate::plugin_harness::dynamic_mcp_tool_definitions(false)
        .into_iter()
        .filter_map(|t| t.get("name").and_then(Value::as_str).map(str::to_owned))
        .collect();
    let (standing_rules, _) = sync::local_mcp::active_standing_rules_compact(vault, account_id, "", 6);
    let (skill_catalog, _) = sync::local_mcp::active_skill_catalog_slugs(vault, account_id, 15);
    json!({
        "ok": true,
        "exposureMode": crate::activity::current_tool_exposure_mode(),
        "apps": apps,
        "browserAvailable": browser_available,
        "pluginTools": plugin_tools,
        "standing_rules": standing_rules,
        "skill_catalog": skill_catalog,
        "hint": "ONLY invoke sub-app/browser/plugin tools when explicitly requested by the user. Call tools.use(mode='capabilities', app_id=...) to inspect actions, mode='invoke' to run a sub-app action, mode='browser' for browser actions, or mode='plugin' for plugin tools."
    })
}

fn tool_definitions(underscore: bool) -> Vec<Value> {
    let s = || json!({"type": "string"});
    let i = || json!({"type": "integer"});
    let b = || json!({"type": "boolean"});
    let sa = || json!({"type": "array", "items": {"type": "string"}});
    let specs: &[(&str, &str, Value)] = &[
        (
            "memory.save",
            "Save rule/fact.",
            json!({
                "type": "object",
                "properties": {
                    "title": s(), "body": s(), "summary": s(), "kind": s(),
                    "project": s(), "importance": i(), "confidence": s(),
                    "outcome": s(), "target": s()
                },
                "required": ["title", "body"]
            }),
        ),
        (
            "memory.search",
            "Search.",
            json!({
                "type": "object",
                "properties": { "query": s(), "project": s(), "kind": s(), "limit": i() }
            }),
        ),
        (
            "memory.recall",
            "Read-only first: MIPO rules/memories/skills.",
            json!({
                "type": "object",
                "properties": { "query": s(), "project": s(), "anchors": sa(), "limit": i(), "token_budget": i() }
            }),
        ),
        (
            "memory.get",
            "Get.",
            json!({ "type": "object", "properties": { "id": s() }, "required": ["id"] }),
        ),
        (
            "memory.list",
            "List.",
            json!({
                "type": "object",
                "properties": { "project": s(), "kind": s(), "limit": i(), "offset": i() }
            }),
        ),
        (
            "memory.projects",
            "Projects.",
            json!({ "type": "object", "properties": {} }),
        ),
        (
            "memory.update",
            "Update.",
            json!({
                "type": "object",
                "properties": { "id": s(), "title": s(), "body": s(), "summary": s() },
                "required": ["id"]
            }),
        ),
        (
            "memory.correct",
            "Correct.",
            json!({
                "type": "object",
                "properties": { "id": s(), "title": s(), "body": s(), "summary": s() },
                "required": ["id"]
            }),
        ),
        (
            "memory.delete",
            "Delete.",
            json!({ "type": "object", "properties": { "id": s() }, "required": ["id"] }),
        ),
        (
            "task.begin",
            "MUST call first: start task & load MIPO rules/skills.",
            json!({
                "type": "object",
                "properties": {
                    "title": {"type": "string", "maxLength": 100},
                    "details": s(), "steps": sa(), "project": s(),
                    "task_kind": s(), "task_class": s(),
                    "anchors": sa(), "repo_path": s(), "branch": s(), "base_branch": s(),
                    "merge_targets": sa(), "watch": {"type": "object"}
                },
                "required": ["title", "details", "steps"]
            }),
        ),
        (
            "task.record",
            "Progress.",
            json!({
                "type": "object",
                "properties": {
                    "task_id": s(), "stage": s(), "result": s(),
                    "blocked_reason": s(), "current_step": s(), "completed_step": i(),
                    "active_step": i(), "progress_percent": i(), "summary": s(),
                    "changed_files": sa(), "validation_summary": s()
                },
                "required": ["task_id"]
            }),
        ),
        (
            "task.watch",
            "Watch.",
            json!({
                "type": "object",
                "properties": {
                    "task_id": s(), "kind": s(),
                    "interval_secs": i(), "max_wait_seconds": i(), "after_seconds": i(),
                    "on_timeout": s(), "url": s(), "path": s(),
                    "repo_path": s(), "branch": s(), "pid": i()
                },
                "required": ["task_id", "kind"]
            }),
        ),
        (
            "task.watch_cancel",
            "Unwatch.",
            json!({ "type": "object", "properties": { "task_id": s() }, "required": ["task_id"] }),
        ),
        (
            "task.status",
            "Status.",
            json!({ "type": "object", "properties": { "task_id": s() }, "required": ["task_id"] }),
        ),
        (
            "task.list",
            "Tasks.",
            json!({
                "type": "object",
                "properties": { "project": s(), "source_agent": s(), "view": s(), "query": s(), "limit": i() }
            }),
        ),
        (
            "task.finish",
            "Finish.",
            json!({
                "type": "object",
                "properties": {
                    "task_id": s(),
                    "result": s(),
                    "blocked_reason": s(), "primary": {"type": "object"},
                    "experiences": {"type": "array"}, "recalled_memory_ids": sa(),
                    "validation_summary": s(), "changed_area": s()
                },
                "required": ["task_id", "primary"]
            }),
        ),
        (
            "skill.search",
            "Search MIPO skills.",
            json!({ "type": "object", "properties": { "query": s(), "limit": i() } }),
        ),
        (
            "skill.get",
            "Get MIPO skill.",
            json!({ "type": "object", "properties": { "name": s() }, "required": ["name"] }),
        ),
        (
            "skill.save",
            "Save MIPO skill.",
            json!({
                "type": "object",
                "properties": { "name": s(), "description": s(), "triggers": sa(), "body": s() },
                "required": ["name", "description", "body"]
            }),
        ),
        (
            "dev.branch_register",
            "Bind branch.",
            json!({
                "type": "object",
                "properties": { "repo_path": s(), "branch": s(), "title": s(), "note": s(), "task_id": s(), "merge_targets": sa() },
                "required": ["repo_path", "title"]
            }),
        ),
        (
            "dev.unmerged_radar",
            "Unmerged.",
            json!({
                "type": "object",
                "properties": { "repo_path": s(), "target_branches": sa(), "include_conflict_check": b() }
            }),
        ),
        (
            "dev.work_summary",
            "Summary.",
            json!({
                "type": "object",
                "properties": { "repo_path": s(), "range": s(), "author_only": b() }
            }),
        ),
        (
            "plugin.manage",
            "Plugins.",
            json!({
                "type": "object",
                "properties": { "action": s(), "pluginId": s(), "enabled": b(), "profileId": s(), "spec": {"type": "object"} },
                "required": ["action"]
            }),
        ),
    ];
    let mut tools: Vec<Value> = specs
        .iter()
        .map(|(name, desc, schema)| {
            let wire = if underscore {
                name.replace('.', "_")
            } else {
                (*name).to_owned()
            };
            json!({
                "name": wire,
                "description": desc,
                "inputSchema": schema,
            })
        })
        .collect();

    let mut seen: HashSet<String> = specs.iter().map(|(n, _, _)| (*n).to_owned()).collect();
    if let Ok(extra) = device_tools_slot().lock() {
        for raw in extra.iter() {
            let Some(obj) = raw.as_object() else {
                continue;
            };
            let Some(orig_name) = obj.get("name").and_then(Value::as_str) else {
                continue;
            };
            let canonical = canonicalize_tool_name(orig_name);
            if !seen.insert(canonical.clone()) {
                continue;
            }
            let wire = if underscore {
                canonical.replace('.', "_")
            } else {
                canonical
            };
            let mut cloned = obj.clone();
            cloned.insert("name".to_owned(), Value::String(wire));
            tools.push(Value::Object(cloned));
        }
    }
    for dyn_tool in crate::plugin_harness::dynamic_mcp_tool_definitions(underscore) {
        if let Some(name) = dyn_tool.get("name").and_then(Value::as_str)
            && seen.insert(canonicalize_tool_name(name))
        {
            tools.push(dyn_tool);
        }
    }
    tools
}

fn ui_not_running_reply(rpc_id: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": rpc_id,
        "result": {
            "content": [{
                "type": "text",
                "text": "MIPO_UI_NOT_RUNNING: MIPO desktop UI is currently closed. Local AI memory, tasks, and skills remain fully available; open MIPO HUB to operate browser or visual sub-apps."
            }],
            "isError": true
        }
    })
}

fn dispatch_local_device_call(
    desktop_hub: Option<&Arc<DesktopHub>>,
    agent_name: &str,
    rpc_id: Value,
    canonical_name: &str,
    arguments: Value,
) -> Value {
    let Some(hub) = desktop_hub else {
        return ui_not_running_reply(rpc_id);
    };
    if !hub.is_attached() && !hub.try_auto_wake_ui(Duration::from_secs(8)) {
        return ui_not_running_reply(rpc_id);
    }
    let seq = NEXT_LOCAL_CALL_ID.fetch_add(1, Ordering::Relaxed);
    let relay_id = format!("local-{seq}");
    let (tx, rx) = mpsc::channel();
    if let Ok(mut pending) = pending_device_calls_slot().lock() {
        pending.insert(relay_id.clone(), tx);
    }
    let event = json!({
        "event": "mcp.device.call",
        "relay_id": relay_id,
        "agent": agent_name,
        "message": {
            "jsonrpc": "2.0",
            "id": rpc_id,
            "method": "tools/call",
            "params": {
                "name": canonical_name,
                "arguments": arguments,
            }
        }
    });
    if !hub.send_event(&event) {
        if let Ok(mut pending) = pending_device_calls_slot().lock() {
            pending.remove(&relay_id);
        }
        return ui_not_running_reply(rpc_id);
    }
    match rx.recv_timeout(Duration::from_secs(DEVICE_CALL_TIMEOUT_SECS)) {
        Ok(mut reply) => {
            if reply.get("id").is_none()
                && let Some(obj) = reply.as_object_mut()
            {
                obj.insert("id".to_owned(), rpc_id);
            }
            reply
        }
        Err(_) => {
            if let Ok(mut pending) = pending_device_calls_slot().lock() {
                pending.remove(&relay_id);
            }
            json!({
                "jsonrpc": "2.0",
                "id": rpc_id,
                "result": {
                    "content": [{ "type": "text", "text": "MIPO_NO_ANSWER: Timed out waiting for local MIPO sub-app response." }],
                    "isError": true
                }
            })
        }
    }
}

fn is_write_tool(canonical: &str) -> bool {
    matches!(
        canonical,
        "memory.save"
            | "memory.update"
            | "memory.correct"
            | "memory.delete"
            | "skill.save"
            | "dev.branch_register"
    )
}

fn handle_internal_account_state(
    stream: &mut TcpStream,
    reader: &mut BufReader<TcpStream>,
    method: &str,
    path: &str,
    content_length: usize,
    client: &Arc<Mutex<MemoryClient>>,
    vault: &SharedVault,
) {
    if !crate::capabilities::has_automation_suite() {
        write_http_response(
            stream,
            "403 Forbidden",
            &[],
            b"{\"ok\":false,\"error\":\"CAPABILITY_NOT_AVAILABLE\"}",
        );
        return;
    }
    let key = path.trim_start_matches("/internal/account-state/").trim();
    if key.is_empty()
        || key.len() > 64
        || !key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
    {
        write_http_response(
            stream,
            "400 Bad Request",
            &[],
            b"{\"ok\":false,\"error\":\"INVALID_STATE_KEY\"}",
        );
        return;
    }

    #[cfg(not(feature = "commercial-sync"))]
    {
        let _ = (reader, method, content_length, client, vault);
        write_http_response(
            stream,
            "403 Forbidden",
            &[],
            b"{\"ok\":false,\"signedIn\":false,\"error\":\"CAPABILITY_NOT_AVAILABLE\"}",
        );
    }

    #[cfg(feature = "commercial-sync")]
    {
        let sync_ctx = client
            .lock()
            .ok()
            .and_then(|mut guard| guard.sync_context().ok())
            .filter(|ctx| !ctx.account_id.trim().is_empty() && ctx.account_id != "local");
        let Some(ctx) = sync_ctx else {
            write_http_response(
                stream,
                "401 Unauthorized",
                &[],
                b"{\"ok\":false,\"signedIn\":false,\"error\":\"ACCOUNT_SIGN_IN_REQUIRED\"}",
            );
            return;
        };

        let entity_id = format!("account_state:{key}");
        if method == "GET" {
            let loaded: Result<Option<Value>, String> = (|| {
                let memory_key = vault.memory_key().map_err(|e| e.to_string())?;
                let row = vault
                    .with_store_background(|s| {
                        s.sealed_entity(&ctx.account_id, "app_preferences", &entity_id)
                    })
                    .map_err(|e| e.to_string())?;
                let Some((deleted, Some(sealed), Some(aad))) = row else {
                    return Ok(None);
                };
                if deleted {
                    return Ok(None);
                }
                let plain =
                    crate::vault::crypto::open_sealed(&memory_key, &sealed, aad.as_bytes())
                        .map_err(|e| e.to_string())?;
                let parsed: Value = serde_json::from_slice(&plain).map_err(|e| e.to_string())?;
                Ok(Some(parsed))
            })();
            match loaded {
                Ok(state_opt) => {
                    let body = json!({
                        "ok": true,
                        "signedIn": true,
                        "accountId": ctx.account_id,
                        "key": key,
                        "state": state_opt.unwrap_or(Value::Null),
                    })
                    .to_string();
                    write_http_response(stream, "200 OK", &[], body.as_bytes());
                }
                Err(err) => {
                    let body = json!({
                        "ok": false,
                        "signedIn": true,
                        "error": err,
                    })
                    .to_string();
                    write_http_response(stream, "500 Internal Server Error", &[], body.as_bytes());
                }
            }
            return;
        }

        if content_length > MAX_REQUEST_BYTES {
            write_http_response(
                stream,
                "413 Payload Too Large",
                &[],
                b"{\"ok\":false,\"error\":\"PAYLOAD_TOO_LARGE\"}",
            );
            return;
        }
        let mut buf = vec![0u8; content_length];
        if content_length > 0 && reader.read_exact(&mut buf).is_err() {
            write_http_response(
                stream,
                "400 Bad Request",
                &[],
                b"{\"ok\":false,\"error\":\"INVALID_BODY\"}",
            );
            return;
        }
        let parsed: Value = match serde_json::from_slice(&buf) {
            Ok(v) => v,
            Err(_) => {
                write_http_response(
                    stream,
                    "400 Bad Request",
                    &[],
                    b"{\"ok\":false,\"error\":\"INVALID_JSON\"}",
                );
                return;
            }
        };
        let state_val = parsed.get("state").cloned().unwrap_or(parsed);
        let existing_active = vault
            .with_store_background(|s| {
                s.sealed_entity(&ctx.account_id, "app_preferences", &entity_id)
            })
            .ok()
            .flatten()
            .is_some_and(|(deleted, _, _)| !deleted);
        let op = if existing_active { "update" } else { "create" };
        match sync::local_ops::local_entity_write(
            vault,
            &ctx.server,
            &ctx.account_id,
            &ctx.device_id,
            "app_preferences",
            &entity_id,
            op,
            &state_val,
        ) {
            Ok(meta) => {
                let body = json!({
                    "ok": true,
                    "signedIn": true,
                    "accountId": ctx.account_id,
                    "key": key,
                    "sync": meta,
                })
                .to_string();
                write_http_response(stream, "200 OK", &[], body.as_bytes());
            }
            Err(err) => {
                let body = json!({
                    "ok": false,
                    "signedIn": true,
                    "error": err.to_string(),
                })
                .to_string();
                write_http_response(stream, "500 Internal Server Error", &[], body.as_bytes());
            }
        }
    }
}

fn handle_connection(
    mut stream: TcpStream,
    client: &Arc<Mutex<MemoryClient>>,
    vault: &SharedVault,
    sessions: &SharedSessionState,
    expected_token: &str,
    desktop_hub: Option<&Arc<DesktopHub>>,
) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(60)));

    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });

    let mut request_line = String::new();
    if reader.read_line(&mut request_line).unwrap_or(0) == 0 {
        return;
    }
    let parts: Vec<&str> = request_line.trim().split_whitespace().collect();
    if parts.len() < 2 {
        write_http_response(&mut stream, "400 Bad Request", &[], b"{\"error\":\"BAD_REQUEST\"}");
        return;
    }
    let method = parts[0];
    let path = parts[1].split('?').next().unwrap_or(parts[1]);

    let mut headers: HashMap<String, String> = HashMap::new();
    let mut content_length = 0usize;
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line).unwrap_or(0);
        if n == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim().to_owned();
            if key == "content-length" {
                content_length = val.parse::<usize>().unwrap_or(0);
            }
            headers.insert(key, val);
        }
    }

    if let Some(origin) = headers.get("origin")
        && !origin_allowed(origin)
    {
        write_http_response(&mut stream, "403 Forbidden", &[], b"{\"error\":\"ORIGIN_FORBIDDEN\"}");
        return;
    }

    if method == "GET" && path == "/healthz" {
        write_http_response(
            &mut stream,
            "200 OK",
            &[],
            b"{\"status\":\"ok\",\"mode\":\"local_mcp\"}",
        );
        return;
    }

    if path != "/mcp" && path != "/internal/hook-eval" && !path.starts_with("/internal/account-state/") {
        write_http_response(&mut stream, "404 Not Found", &[], b"{\"error\":\"NOT_FOUND\"}");
        return;
    }

    let is_account_state = path.starts_with("/internal/account-state/");

    if path == "/internal/hook-eval" && method != "POST" {
        write_http_response(
            &mut stream,
            "405 Method Not Allowed",
            &[("Allow", "POST")],
            b"{\"error\":\"METHOD_NOT_ALLOWED\"}",
        );
        return;
    }

    if is_account_state && method != "GET" && method != "PUT" {
        write_http_response(
            &mut stream,
            "405 Method Not Allowed",
            &[("Allow", "GET, PUT")],
            b"{\"error\":\"METHOD_NOT_ALLOWED\"}",
        );
        return;
    }

    if !is_account_state && method == "GET" {
        write_http_response(
            &mut stream,
            "405 Method Not Allowed",
            &[("Allow", "POST")],
            b"{\"error\":\"METHOD_NOT_ALLOWED\"}",
        );
        return;
    }

    if !is_account_state && method != "POST" && method != "DELETE" {
        write_http_response(
            &mut stream,
            "405 Method Not Allowed",
            &[("Allow", "POST, DELETE")],
            b"{\"error\":\"METHOD_NOT_ALLOWED\"}",
        );
        return;
    }

    let provided = headers
        .get("authorization")
        .and_then(|v| v.strip_prefix("Bearer ").or_else(|| v.strip_prefix("bearer ")))
        .map(str::trim)
        .unwrap_or("");
    if !ct_eq(provided, expected_token) {
        write_http_response(
            &mut stream,
            "401 Unauthorized",
            &[("WWW-Authenticate", "Bearer")],
            b"{\"error\":{\"code\":\"AUTH_REQUIRED\",\"message\":\"Invalid local MCP bearer token\"}}",
        );
        return;
    }

    if is_account_state {
        handle_internal_account_state(
            &mut stream,
            &mut reader,
            method,
            path,
            content_length,
            client,
            vault,
        );
        return;
    }

    if method == "DELETE" {
        let session_id = headers
            .get("mcp-session-id")
            .cloned()
            .unwrap_or_default();
        let mut closed_tid: Option<String> = None;
        let mut closed_agent = String::new();
        if !session_id.is_empty()
            && let Ok(mut guard) = sessions.lock()
        {
            closed_agent = guard.agents.remove(&session_id).unwrap_or_default();
            closed_tid = guard.tasks.remove(&session_id);
        }
        if let Some(tid) = closed_tid {
            let agent_label = resolve_agent_name(
                &headers,
                if closed_agent.is_empty() { None } else { Some(closed_agent.as_str()) },
            );
            let account_id = client
                .lock()
                .ok()
                .and_then(|mut guard| guard.sync_context().ok().map(|ctx| ctx.account_id))
                .unwrap_or_else(|| {
                    vault
                        .with_store_background(|store| Ok(store.local_workspace_account_id()))
                        .unwrap_or_else(|_| "local".to_owned())
                });
            if sync::local_mcp::auto_pause_session_task(vault, &account_id, &tid, &agent_label)
                && let Some(hub) = desktop_hub
            {
                let _ = hub.send_event(&json!({
                    "event": "local.mcp.mutated",
                    "tool": "task.pause",
                    "agent": agent_label,
                    "taskId": tid,
                }));
            }
        }
        write_http_response(&mut stream, "200 OK", &[], b"{\"ok\":true}");
        return;
    }

    if content_length > MAX_REQUEST_BYTES {
        write_http_response(
            &mut stream,
            "413 Payload Too Large",
            &[],
            b"{\"error\":\"PAYLOAD_TOO_LARGE\"}",
        );
        return;
    }

    let mut body_buf = vec![0u8; content_length];
    if content_length > 0 && reader.read_exact(&mut body_buf).is_err() {
        write_http_response(&mut stream, "400 Bad Request", &[], b"{\"error\":\"TRUNCATED_BODY\"}");
        return;
    }
    let Ok(message) = serde_json::from_slice::<Value>(&body_buf) else {
        write_http_response(&mut stream, "400 Bad Request", &[], b"{\"error\":\"INVALID_JSON\"}");
        return;
    };

    if path == "/internal/hook-eval" {
        let account_id = client
            .lock()
            .ok()
            .and_then(|mut guard| guard.sync_context().ok().map(|ctx| ctx.account_id))
            .unwrap_or_else(|| {
                vault
                    .with_store_background(|store| Ok(store.local_workspace_account_id()))
                    .unwrap_or_else(|_| "local".to_owned())
            });
        let event = message.get("event").and_then(Value::as_str).unwrap_or("");
        let agent = message.get("agent").and_then(Value::as_str).unwrap_or("unknown");
        let payload = message.get("payload").cloned().unwrap_or_else(|| json!({}));
        let out = crate::hook_guard::evaluate_hook(vault, &account_id, event, agent, &payload);
        let bytes = serde_json::to_vec(&out).unwrap_or_else(|_| b"{}".to_vec());
        write_http_response(&mut stream, "200 OK", &[], &bytes);
        return;
    }

    let rpc_method = message.get("method").and_then(Value::as_str).unwrap_or("");
    let id = message.get("id").cloned().unwrap_or(Value::Null);
    let session_id = headers
        .get("mcp-session-id")
        .cloned()
        .unwrap_or_default();

    if rpc_method.starts_with("notifications/") {
        write_http_response(&mut stream, "202 Accepted", &[], b"");
        return;
    }

    let resolve_account_id = || -> String {
        client
            .lock()
            .ok()
            .and_then(|mut guard| guard.sync_context().ok().map(|ctx| ctx.account_id))
            .unwrap_or_else(|| {
                vault
                    .with_store_background(|store| Ok(store.local_workspace_account_id()))
                    .unwrap_or_else(|_| "local".to_owned())
            })
    };

    match rpc_method {
        "initialize" => {
            let new_session = store::new_uuid();
            let client_name = resolve_agent_name(
                &headers,
                message["params"]["clientInfo"]["name"].as_str(),
            );
            sync::local_mcp::record_local_agent_activity(vault, &client_name);
            if let Ok(mut guard) = sessions.lock() {
                if guard.agents.len() > 128 {
                    guard.agents.clear();
                    guard.tasks.clear();
                    guard.consulted_sessions.clear();
                }
                guard.agents.insert(new_session.clone(), client_name.clone());
            }
            let underscore = uses_underscore_names(&client_name);
            let account_id = resolve_account_id();
            let instructions = sync::local_mcp::build_mcp_initialize_instructions(
                vault,
                &account_id,
                underscore,
            );
            let reply = json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "protocolVersion": message["params"]["protocolVersion"].as_str().unwrap_or(PROTOCOL_VERSION),
                    "capabilities": {
                        "tools": { "listChanged": false },
                        "resources": { "subscribe": false, "listChanged": false },
                        "prompts": { "listChanged": false }
                    },
                    "serverInfo": { "name": "mipo-local", "version": env!("CARGO_PKG_VERSION") },
                    "instructions": instructions,
                }
            });
            let bytes = serde_json::to_vec(&reply).unwrap_or_default();
            write_http_response(&mut stream, "200 OK", &[("mcp-session-id", &new_session)], &bytes);
        }
        "ping" => {
            let reply = json!({ "jsonrpc": "2.0", "id": id, "result": {} });
            let bytes = serde_json::to_vec(&reply).unwrap_or_default();
            write_http_response(&mut stream, "200 OK", &[], &bytes);
        }
        "resources/list" => {
            let reply = json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "resources": [
                        {
                            "uri": "mipo://rules",
                            "name": "MIPO Standing Rules",
                            "description": "All active global and project rules/preferences managed by MIPO.",
                            "mimeType": "text/markdown"
                        },
                        {
                            "uri": "mipo://skills",
                            "name": "MIPO Skills Catalog",
                            "description": "All reusable skills managed by MIPO with descriptions.",
                            "mimeType": "text/markdown"
                        },
                        {
                            "uri": "mipo://memories/recent",
                            "name": "MIPO Recent Memories",
                            "description": "Recent verified experiences and durable memories in MIPO.",
                            "mimeType": "text/markdown"
                        }
                    ]
                }
            });
            let bytes = serde_json::to_vec(&reply).unwrap_or_default();
            write_http_response(&mut stream, "200 OK", &[], &bytes);
        }
        "resources/read" => {
            let uri = message["params"]["uri"].as_str().unwrap_or("").trim();
            let account_id = resolve_account_id();
            let session_agent = sessions
                .lock()
                .ok()
                .and_then(|g| g.agents.get(&session_id).cloned());
            let agent_name = resolve_agent_name(&headers, session_agent.as_deref());
            match sync::local_mcp::render_mcp_resource(vault, &account_id, uri) {
                Ok(Some((mime, text))) => {
                    crate::hook_guard::record_mipo_consultation(&agent_name, "memory.recall");
                    if !session_id.is_empty()
                        && let Ok(mut guard) = sessions.lock()
                    {
                        guard.consulted_sessions.insert(session_id.clone());
                    }
                    let reply = json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "contents": [{
                                "uri": uri,
                                "mimeType": mime,
                                "text": text
                            }]
                        }
                    });
                    let bytes = serde_json::to_vec(&reply).unwrap_or_default();
                    write_http_response(&mut stream, "200 OK", &[], &bytes);
                }
                Ok(None) => {
                    let reply = json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "error": { "code": -32602, "message": format!("Unknown MIPO resource URI: {uri}") }
                    });
                    let bytes = serde_json::to_vec(&reply).unwrap_or_default();
                    write_http_response(&mut stream, "200 OK", &[], &bytes);
                }
                Err(err) => {
                    let reply = json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "error": { "code": -32000, "message": err.message }
                    });
                    let bytes = serde_json::to_vec(&reply).unwrap_or_default();
                    write_http_response(&mut stream, "200 OK", &[], &bytes);
                }
            }
        }
        "prompts/list" => {
            let reply = json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "prompts": [
                        {
                            "name": "mipo_bootstrap",
                            "description": "Load active MIPO standing rules, skill catalog, and mandatory MIPO-first policy into any MCP client.",
                            "arguments": [
                                { "name": "project", "description": "Optional workspace project name", "required": false }
                            ]
                        },
                        {
                            "name": "mipo_skill",
                            "description": "Load a MIPO skill's full SKILL.md instructions.",
                            "arguments": [
                                { "name": "name", "description": "Skill slug or name from MIPO", "required": true }
                            ]
                        }
                    ]
                }
            });
            let bytes = serde_json::to_vec(&reply).unwrap_or_default();
            write_http_response(&mut stream, "200 OK", &[], &bytes);
        }
        "prompts/get" => {
            let pname = message["params"]["name"].as_str().unwrap_or("");
            let pargs = message["params"]["arguments"].clone();
            let account_id = resolve_account_id();
            let session_agent = sessions
                .lock()
                .ok()
                .and_then(|g| g.agents.get(&session_id).cloned());
            let agent_name = resolve_agent_name(&headers, session_agent.as_deref());
            let underscore = uses_underscore_names(&agent_name);
            match sync::local_mcp::render_mcp_prompt(vault, &account_id, pname, &pargs, underscore) {
                Ok(Some(res)) => {
                    crate::hook_guard::record_mipo_consultation(&agent_name, "memory.recall");
                    if !session_id.is_empty()
                        && let Ok(mut guard) = sessions.lock()
                    {
                        guard.consulted_sessions.insert(session_id.clone());
                    }
                    let reply = json!({ "jsonrpc": "2.0", "id": id, "result": res });
                    let bytes = serde_json::to_vec(&reply).unwrap_or_default();
                    write_http_response(&mut stream, "200 OK", &[], &bytes);
                }
                Ok(None) => {
                    let reply = json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "error": { "code": -32602, "message": format!("Unknown MIPO prompt or missing argument: {pname}") }
                    });
                    let bytes = serde_json::to_vec(&reply).unwrap_or_default();
                    write_http_response(&mut stream, "200 OK", &[], &bytes);
                }
                Err(err) => {
                    let reply = json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "error": { "code": -32000, "message": err.message }
                    });
                    let bytes = serde_json::to_vec(&reply).unwrap_or_default();
                    write_http_response(&mut stream, "200 OK", &[], &bytes);
                }
            }
        }
        "tools/list" => {
            let session_agent = sessions
                .lock()
                .ok()
                .and_then(|g| g.agents.get(&session_id).cloned());
            let agent_name = resolve_agent_name(&headers, session_agent.as_deref());
            let underscore = uses_underscore_names(&agent_name);
            let mut tools = tool_definitions(underscore);
            let exposure = crate::activity::current_tool_exposure_mode();
            let paused = crate::activity::is_paused_or_stopped().is_some();
            if paused || exposure == "memory_only" {
                tools.retain(|tool| {
                    tool.get("name")
                        .and_then(Value::as_str)
                        .map(canonicalize_tool_name)
                        .is_none_or(|canonical| {
                            !is_device_tool(&canonical)
                                && !crate::plugin_harness::is_dynamic_tool(&canonical)
                                && !(exposure == "memory_only" && canonical == "plugin.manage")
                        })
                });
            } else if exposure == "on_demand" {
                let mut had_optional = false;
                tools.retain(|tool| {
                    let Some(canonical) = tool
                        .get("name")
                        .and_then(Value::as_str)
                        .map(canonicalize_tool_name)
                    else {
                        return true;
                    };
                    if is_device_tool(&canonical) || crate::plugin_harness::is_dynamic_tool(&canonical) {
                        had_optional = true;
                        false
                    } else {
                        true
                    }
                });
                if had_optional {
                    tools.push(on_demand_gateway_tool(underscore));
                }
            }
            let reply = json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": { "tools": tools }
            });
            let bytes = serde_json::to_vec(&reply).unwrap_or_default();
            write_http_response(&mut stream, "200 OK", &[], &bytes);
        }
        "tools/call" => {
            if let Ok(guard) = client.lock() {
                let trial = guard.trial_status();
                if trial.requires_license {
                    let reply = json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{
                                "type": "text",
                                "text": format!("TRIAL_EXPIRED_LICENSE_REQUIRED: {}", trial.message)
                            }],
                            "isError": true
                        }
                    });
                    let bytes = serde_json::to_vec(&reply).unwrap_or_default();
                    write_http_response(&mut stream, "200 OK", &[], &bytes);
                    return;
                }
            }
            let raw_name = message["params"]["name"].as_str().unwrap_or("");
            let mut canonical = canonicalize_tool_name(raw_name);
            let mut arguments = message["params"]["arguments"]
                .as_object()
                .map(|_| message["params"]["arguments"].clone())
                .unwrap_or_else(|| json!({}));

            let exposure_mode = crate::activity::current_tool_exposure_mode();
            if exposure_mode == "memory_only"
                && (canonical == "tools.use"
                    || is_device_tool(&canonical)
                    || crate::plugin_harness::is_dynamic_tool(&canonical))
            {
                let reply = json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "content": [{
                            "type": "text",
                            "text": "MEMORY_ONLY_MODE: MIPO is currently in strict Memory-Only mode; sub-app, browser, and plugin tools are disabled. Switch to On-Demand or Always in Agent Management -> Execution Rules to operate tools."
                        }],
                        "isError": true
                    }
                });
                let bytes = serde_json::to_vec(&reply).unwrap_or_default();
                write_http_response(&mut stream, "200 OK", &[], &bytes);
                return;
            }

            if canonical == "tools.use" {
                let mode = arguments
                    .get("mode")
                    .and_then(Value::as_str)
                    .unwrap_or("list")
                    .trim()
                    .to_ascii_lowercase();
                match mode.as_str() {
                    "list" | "" => {
                        let account_id = resolve_account_id();
                        let summary = build_on_demand_tools_summary(vault, &account_id);
                        let reply = json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "result": {
                                "content": [{ "type": "text", "text": summary.to_string() }],
                                "isError": false
                            }
                        });
                        let bytes = serde_json::to_vec(&reply).unwrap_or_default();
                        write_http_response(&mut stream, "200 OK", &[], &bytes);
                        return;
                    }
                    "capabilities" => {
                        canonical = "apps.capabilities".to_owned();
                        let mut next_args = serde_json::Map::new();
                        if let Some(aid) = arguments.get("app_id").or_else(|| arguments.get("appId")).and_then(Value::as_str) {
                            next_args.insert("app_id".to_owned(), Value::String(aid.to_owned()));
                        }
                        arguments = Value::Object(next_args);
                    }
                    "invoke" => {
                        canonical = "apps.invoke".to_owned();
                        let mut next_args = serde_json::Map::new();
                        if let Some(aid) = arguments.get("app_id").or_else(|| arguments.get("appId")) {
                            next_args.insert("app_id".to_owned(), aid.clone());
                        }
                        if let Some(act) = arguments.get("action") {
                            next_args.insert("action".to_owned(), act.clone());
                        }
                        if let Some(sub) = arguments.get("arguments") {
                            next_args.insert("arguments".to_owned(), sub.clone());
                        }
                        arguments = Value::Object(next_args);
                    }
                    "browser" => {
                        canonical = "browser.action".to_owned();
                        let mut next_args = arguments
                            .get("arguments")
                            .and_then(Value::as_object)
                            .cloned()
                            .unwrap_or_default();
                        if let Some(act) = arguments.get("action") {
                            next_args.insert("action".to_owned(), act.clone());
                        }
                        arguments = Value::Object(next_args);
                    }
                    "plugin" => {
                        let target_tool = arguments
                            .get("tool")
                            .or_else(|| arguments.get("action"))
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .trim();
                        if target_tool.is_empty() {
                            let reply = json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": {
                                    "content": [{ "type": "text", "text": "INVALID_ARGS: tools.use(mode='plugin') requires `tool` name." }],
                                    "isError": true
                                }
                            });
                            let bytes = serde_json::to_vec(&reply).unwrap_or_default();
                            write_http_response(&mut stream, "200 OK", &[], &bytes);
                            return;
                        }
                        canonical = canonicalize_tool_name(target_tool);
                        arguments = arguments.get("arguments").cloned().unwrap_or_else(|| json!({}));
                    }
                    _ => {
                        let reply = json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "result": {
                                "content": [{ "type": "text", "text": format!("INVALID_ARGS: Unsupported tools.use mode `{mode}`; expected list|capabilities|invoke|browser|plugin.") }],
                                "isError": true
                            }
                        });
                        let bytes = serde_json::to_vec(&reply).unwrap_or_default();
                        write_http_response(&mut stream, "200 OK", &[], &bytes);
                        return;
                    }
                }
            }
            let (session_agent, session_task) = sessions
                .lock()
                .ok()
                .map(|g| (g.agents.get(&session_id).cloned(), g.tasks.get(&session_id).cloned()))
                .unwrap_or((None, None));
            let agent_name = resolve_agent_name(&headers, session_agent.as_deref());

            // Enforce Argon2id local workspace lock & vault idle auto-lock before any tool work.
            let workspace_locked = client
                .lock()
                .ok()
                .is_some_and(|guard| guard.local_locked)
                || crate::offline_auth::is_workspace_locked()
                || vault.is_idle_locked();
            if workspace_locked {
                let reply = json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "content": [{
                            "type": "text",
                            "text": "LOCAL_WORKSPACE_LOCKED: MIPO local workspace is locked. Please open MIPO HUB and unlock with your local passcode or account password."
                        }],
                        "isError": true
                    }
                });
                let bytes = serde_json::to_vec(&reply).unwrap_or_default();
                write_http_response(&mut stream, "200 OK", &[], &bytes);
                return;
            }

            if !sync::local_mcp::is_local_memory_ready(vault) {
                let _ = vault.unlock();
                let _ = vault.with_store_background(|store| {
                    if store.meta_get("sync.enabled")?.is_none() {
                        store.meta_set("sync.enabled", "1")?;
                    }
                    Ok(())
                });
            }

            let (server, account_id, device_id, signed_in) = client
                .lock()
                .ok()
                .map(|mut guard| {
                    let dev = guard.device_id.clone();
                    if let Ok(ctx) = guard.sync_context() {
                        (ctx.server, ctx.account_id, ctx.device_id, true)
                    } else {
                        let acct = vault
                            .with_store_background(|store| {
                                let _ = store.mark_local_unclaimed_if_unowned();
                                Ok(store.local_workspace_account_id())
                            })
                            .unwrap_or_else(|_| "local".to_owned());
                        (String::new(), acct, dev, false)
                    }
                })
                .unwrap_or_else(|| (String::new(), "local".to_owned(), store::device_id(), false));

            let _ = vault.consolidate_all_into_local();
            sync::local_mcp::record_local_agent_activity(vault, &agent_name);

            // Enforce mandatory per-agent task ownership & structured task details/progress gate.
            match sync::local_mcp::check_external_mcp_task_policy(
                vault,
                &account_id,
                &agent_name,
                &session_id,
                session_task.as_deref(),
                &canonical,
                &arguments,
                uses_underscore_names(&agent_name),
            ) {
                Ok(Some(bound_tid)) if !session_id.is_empty() => {
                    if let Ok(mut guard) = sessions.lock() {
                        guard.tasks.insert(session_id.clone(), bound_tid);
                    }
                }
                Ok(_) => {}
                Err(policy_err) => {
                    let reply = json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{ "type": "text", "text": json!({"error": {"code": policy_err.code, "message": policy_err.message}}).to_string() }],
                            "isError": true
                        }
                    });
                    let bytes = serde_json::to_vec(&reply).unwrap_or_default();
                    write_http_response(&mut stream, "200 OK", &[], &bytes);
                    return;
                }
            }

            if is_device_tool(&canonical) {
                let target_app_id = if matches!(canonical.as_str(), "apps.invoke" | "apps.capabilities") {
                    arguments
                        .get("app_id")
                        .or_else(|| arguments.get("appId"))
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                } else if canonical.starts_with("browser.") {
                    Some("mipo.chromium")
                } else {
                    None
                };
                let owned_browser_action;
                let target_action = if canonical == "apps.invoke" {
                    arguments
                        .get("action")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .unwrap_or("")
                } else if canonical == "browser.action" {
                    let raw = arguments
                        .get("action")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .unwrap_or("");
                    if raw.is_empty() {
                        "browser.action"
                    } else if raw.starts_with("browser.") {
                        raw
                    } else {
                        owned_browser_action = format!("browser.{raw}");
                        owned_browser_action.as_str()
                    }
                } else {
                    canonical.as_str()
                };
                if let Some(block_code) = crate::activity::is_paused_or_stopped() {
                    let app_label = target_app_id.unwrap_or("MIPO");
                    let target_label = if target_action.is_empty() {
                        app_label.to_owned()
                    } else {
                        format!("{app_label} · {target_action}")
                    };
                    let _ = crate::activity::record(&json!({
                        "toolName": canonical,
                        "outcome": "failed",
                        "durationMs": 0,
                        "errorCode": block_code,
                        "host": app_label,
                        "detail": {
                            "app_id": app_label,
                            "action": target_action,
                            "agent": agent_name,
                            "target": target_label,
                        }
                    }));
                    let msg = if block_code == "AI_CONTROL_STOPPED" {
                        "AI_CONTROL_STOPPED: User stopped AI control in MIPO HUB Operation Zone."
                    } else {
                        "AI_CONTROL_PAUSED: User paused AI control in MIPO HUB Operation Zone."
                    };
                    let reply = json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{ "type": "text", "text": msg }],
                            "isError": true
                        }
                    });
                    let bytes = serde_json::to_vec(&reply).unwrap_or_default();
                    write_http_response(&mut stream, "200 OK", &[], &bytes);
                    return;
                }
                if let Some(app_id) = target_app_id
                    && let Ok(guard) = client.lock()
                {
                    let decision = guard.check_subapp_entitlement(app_id, None);
                    if !decision.allowed {
                        let target_label = if target_action.is_empty() {
                            app_id.to_owned()
                        } else {
                            format!("{app_id} · {target_action}")
                        };
                        let _ = crate::activity::record(&json!({
                            "toolName": canonical,
                            "outcome": "failed",
                            "durationMs": 0,
                            "errorCode": decision.reason_code,
                            "host": app_id,
                            "detail": {
                                "app_id": app_id,
                                "action": target_action,
                                "agent": agent_name,
                                "target": target_label,
                            }
                        }));
                        let reply = json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "result": {
                                "content": [{
                                    "type": "text",
                                    "text": format!("{}: {}", decision.reason_code, decision.message)
                                }],
                                "isError": true
                            }
                        });
                        let bytes = serde_json::to_vec(&reply).unwrap_or_default();
                        write_http_response(&mut stream, "200 OK", &[], &bytes);
                        return;
                    }
                }
                let reply = dispatch_local_device_call(desktop_hub, &agent_name, id, &canonical, arguments);
                let bytes = serde_json::to_vec(&reply).unwrap_or_default();
                write_http_response(&mut stream, "200 OK", &[], &bytes);
                return;
            }

            if sync::local_mcp::is_local_only_task_tool(&canonical) {
                let _ = sync::local_mcp::migrate_cloud_tasks_once_if_needed(client, vault);
            }

            let req_project = arguments.get("project").and_then(Value::as_str);
            if let Err(access_err) = sync::local_mcp::check_local_agent_access(
                vault,
                &agent_name,
                is_write_tool(&canonical),
                req_project,
            ) {
                let reply = json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "content": [{ "type": "text", "text": json!({"error": {"code": access_err.code, "message": access_err.message}}).to_string() }],
                        "isError": true
                    }
                });
                let bytes = serde_json::to_vec(&reply).unwrap_or_default();
                write_http_response(&mut stream, "200 OK", &[], &bytes);
                return;
            }

            let plugin_builtin_res = match canonical.as_str() {
                "plugin.manage" => {
                    let act = arguments.get("action").and_then(Value::as_str).unwrap_or("list");
                    match act {
                        "toggle" => {
                            let pid = arguments.get("pluginId").or_else(|| arguments.get("id")).and_then(Value::as_str).unwrap_or("");
                            let en = arguments.get("enabled").and_then(Value::as_bool).unwrap_or(true);
                            Some(crate::plugin_harness::toggle_plugin(pid, en))
                        }
                        "scaffold" => {
                            let spec_val = arguments.get("spec").filter(|v| v.is_object()).unwrap_or(&arguments);
                            Some(crate::plugin_harness::scaffold_plugin(spec_val))
                        }
                        "profile" | "profile_apply" => {
                            let pid = arguments.get("profileId").or_else(|| arguments.get("profile")).and_then(Value::as_str).unwrap_or("");
                            Some(crate::plugin_harness::apply_profile(pid))
                        }
                        _ => Some(Ok(crate::plugin_harness::snapshot_json())),
                    }
                }
                "plugin.list" => Some(Ok(crate::plugin_harness::snapshot_json())),
                "plugin.toggle" => {
                    let pid = arguments.get("pluginId").or_else(|| arguments.get("id")).and_then(Value::as_str).unwrap_or("");
                    let en = arguments.get("enabled").and_then(Value::as_bool).unwrap_or(true);
                    Some(crate::plugin_harness::toggle_plugin(pid, en))
                }
                "plugin.scaffold" => Some(crate::plugin_harness::scaffold_plugin(&arguments)),
                "plugin.profile.apply" => {
                    let pid = arguments.get("profileId").or_else(|| arguments.get("profile")).and_then(Value::as_str).unwrap_or("");
                    Some(crate::plugin_harness::apply_profile(pid))
                }
                _ if crate::plugin_harness::is_dynamic_tool(&canonical) => {
                    Some(crate::plugin_harness::invoke_dynamic_tool(&canonical, &arguments))
                }
                _ => None,
            };
            if let Some(res) = plugin_builtin_res {
                let (text, is_err, outcome, err_code) = match res {
                    Ok(v) => (serde_json::to_string(&v).unwrap_or_else(|_| "{}".to_owned()), false, "ok", ""),
                    Err(e) => (json!({"error": {"code": e.code, "message": e.message}}).to_string(), true, "failed", "PLUGIN_TOOL_ERROR"),
                };
                let _ = crate::activity::record(&json!({
                    "toolName": canonical,
                    "outcome": outcome,
                    "durationMs": 0,
                    "errorCode": err_code,
                    "host": "plugin_harness",
                    "detail": { "agent": agent_name }
                }));
                let reply = json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "content": [{ "type": "text", "text": text }],
                        "isError": is_err
                    }
                });
                let bytes = serde_json::to_vec(&reply).unwrap_or_default();
                write_http_response(&mut stream, "200 OK", &[], &bytes);
                return;
            }

            match sync::local_mcp::execute_local_memory_tool(
                vault,
                &server,
                &account_id,
                &device_id,
                &agent_name,
                &canonical,
                &arguments,
                true,
            ) {
                Ok(Some(val)) => {
                    crate::hook_guard::record_mipo_consultation(&agent_name, &canonical);
                    if canonical == "task.finish" {
                        crate::hook_guard::record_mipo_task_finished(&agent_name);
                    }
                    if !session_id.is_empty()
                        && let Ok(mut guard) = sessions.lock()
                    {
                        if matches!(
                            canonical.as_str(),
                            "task.begin"
                                | "memory.recall"
                                | "memory.search"
                                | "memory.list"
                                | "memory.get"
                                | "skill.search"
                                | "skill.get"
                                | "task.list"
                                | "task.status"
                        ) {
                            guard.consulted_sessions.insert(session_id.clone());
                        }
                        if canonical == "task.begin"
                            && let Some(tid) = val.get("task_id").and_then(Value::as_str)
                        {
                            guard.tasks.insert(session_id.clone(), tid.to_owned());
                        } else if canonical == "task.finish" {
                            guard.tasks.remove(&session_id);
                            guard.consulted_sessions.remove(&session_id);
                        }
                    }
                    if signed_in && is_write_tool(&canonical) {
                        sync::notify_sync_engine();
                    }
                    if (is_write_tool(&canonical)
                        || canonical.starts_with("task.")
                        || canonical.starts_with("memory.")
                        || canonical.starts_with("skill."))
                        && let Some(hub) = desktop_hub
                    {
                        let _ = hub.send_event(&json!({
                            "event": "local.mcp.mutated",
                            "tool": canonical,
                            "agent": agent_name,
                            "taskId": val.get("task_id").and_then(Value::as_str).unwrap_or(""),
                        }));
                    }
                    let text = serde_json::to_string(&val).unwrap_or_else(|_| "{}".to_owned());
                    let reply = json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{ "type": "text", "text": text }],
                            "isError": false
                        }
                    });
                    let bytes = serde_json::to_vec(&reply).unwrap_or_default();
                    write_http_response(&mut stream, "200 OK", &[], &bytes);
                }
                Ok(None) => {
                    let reply = json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "error": {
                            "code": -32601,
                            "message": format!("Unsupported local MCP tool: {raw_name}")
                        }
                    });
                    let bytes = serde_json::to_vec(&reply).unwrap_or_default();
                    write_http_response(&mut stream, "200 OK", &[], &bytes);
                }
                Err(err) => {
                    let reply = json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{ "type": "text", "text": json!({"error": {"code": err.code, "message": err.message}}).to_string() }],
                            "isError": true
                        }
                    });
                    let bytes = serde_json::to_vec(&reply).unwrap_or_default();
                    write_http_response(&mut stream, "200 OK", &[], &bytes);
                }
            }
        }
        _ => {
            let reply = json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": format!("Unknown MCP method: {rpc_method}") }
            });
            let bytes = serde_json::to_vec(&reply).unwrap_or_default();
            write_http_response(&mut stream, "200 OK", &[], &bytes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn local_mcp_serves_memory_tools_without_account_login() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("vault.db");
        let vault = Arc::new(crate::vault::Vault::new(
            db_path,
            crate::vault::keys::KeySource::Ephemeral {
                key: crate::vault::crypto::SymmetricKey::from_bytes([7u8; 32]),
            },
        ));
        vault.unlock().unwrap();
        vault
            .with_store_background(|s| {
                s.meta_set("sync.enabled", "1")?;
                Ok(())
            })
            .unwrap();
        #[allow(unused_mut)]
        let mut mc = MemoryClient::new();
        #[cfg(feature = "commercial-sync")]
        {
            mc.credentials = None;
        }
        let client = Arc::new(Mutex::new(mc));
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let token = "mipo_local_test_token_0123456789abcdef".to_owned();
        let sessions = Arc::new(Mutex::new(LocalMcpSessionState::default()));

        let client_bg = Arc::clone(&client);
        let vault_bg = vault.clone();
        let sessions_bg = Arc::clone(&sessions);
        let token_bg = token.clone();
        thread::spawn(move || {
            for incoming in listener.incoming().take(13) {
                if let Ok(stream) = incoming {
                    handle_connection(stream, &client_bg, &vault_bg, &sessions_bg, &token_bg, None);
                }
            }
        });

        let http = reqwest::blocking::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        let url = format!("http://127.0.0.1:{port}/mcp");

        // 1. Wrong bearer token -> 401
        let unauth = http
            .post(&url)
            .bearer_auth("wrong-token")
            .json(&json!({"jsonrpc":"2.0","id":1,"method":"ping"}))
            .send()
            .unwrap();
        assert_eq!(unauth.status().as_u16(), 401);

        // 2. Initialize as Antigravity (underscore tool names)
        let init = http
            .post(&url)
            .bearer_auth(&token)
            .json(&json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "initialize",
                "params": { "clientInfo": { "name": "antigravity" } }
            }))
            .send()
            .unwrap();
        assert_eq!(init.status().as_u16(), 200);
        let session_id = init
            .headers()
            .get("mcp-session-id")
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned();

        // 3. tools/list returns underscore names for Antigravity
        let list: Value = http
            .post(&url)
            .bearer_auth(&token)
            .header("mcp-session-id", &session_id)
            .json(&json!({"jsonrpc":"2.0","id":3,"method":"tools/list"}))
            .send()
            .unwrap()
            .json()
            .unwrap();
        let names: Vec<&str> = list["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t["name"].as_str())
            .collect();
        assert!(names.contains(&"memory_save") && names.contains(&"task_begin"));

        // 4. Write before task_begin in this session -> TASK_BEGIN_REQUIRED
        let blocked_save: Value = http
            .post(&url)
            .bearer_auth(&token)
            .header("mcp-session-id", &session_id)
            .json(&json!({
                "jsonrpc": "2.0",
                "id": 4,
                "method": "tools/call",
                "params": {
                    "name": "memory_save",
                    "arguments": {
                        "title": "Premature memory save",
                        "body": "Must be blocked until task_begin creates an own task.",
                        "project": "demo-workspace"
                    }
                }
            }))
            .send()
            .unwrap()
            .json()
            .unwrap();
        assert_eq!(blocked_save["result"]["isError"], true, "{blocked_save}");
        assert!(
            blocked_save["result"]["content"][0]["text"]
                .as_str()
                .unwrap_or_default()
                .contains("TASK_BEGIN_REQUIRED"),
            "{blocked_save}"
        );

        // 4b. Begin own structured task -> unlocks session writes
        let begun: Value = http
            .post(&url)
            .bearer_auth(&token)
            .header("mcp-session-id", &session_id)
            .json(&json!({
                "jsonrpc": "2.0",
                "id": 40,
                "method": "tools/call",
                "params": {
                    "name": "task_begin",
                    "arguments": {
                        "project": "demo-workspace",
                        "title": "Verify local SQLCipher memory",
                        "details": "Create an active Antigravity task and verify offline SQLCipher memory persistence.",
                        "steps": ["Save local decision memory", "Search and verify offline recall"]
                    }
                }
            }))
            .send()
            .unwrap()
            .json()
            .unwrap();
        assert_eq!(begun["result"]["isError"], false, "{begun}");

        // 4c. Save memory without any account login
        let saved: Value = http
            .post(&url)
            .bearer_auth(&token)
            .header("mcp-session-id", &session_id)
            .json(&json!({
                "jsonrpc": "2.0",
                "id": 41,
                "method": "tools/call",
                "params": {
                    "name": "memory_save",
                    "arguments": {
                        "title": "Local-first architecture preference",
                        "body": "Always store AI memory locally in SQLCipher without forcing user login.",
                        "project": "demo-workspace",
                        "kind": "decision"
                    }
                }
            }))
            .send()
            .unwrap()
            .json()
            .unwrap();
        assert_eq!(saved["result"]["isError"], false, "{saved}");

        // 5. Search saved local memory immediately
        let found: Value = http
            .post(&url)
            .bearer_auth(&token)
            .header("mcp-session-id", &session_id)
            .json(&json!({
                "jsonrpc": "2.0",
                "id": 5,
                "method": "tools/call",
                "params": {
                    "name": "memory_search",
                    "arguments": { "query": "SQLCipher" }
                }
            }))
            .send()
            .unwrap()
            .json()
            .unwrap();
        let text = found["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("Local-first architecture preference"), "{text}");

        // 6. X-Mipo-Agent header & on-demand vs memory-only vs always exposure of device_tools
        set_device_tools(json!([
            {
                "name": "apps.invoke",
                "description": "Invoke an installed local MIPO sub-app",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "app_id": { "type": "string", "enum": ["mipo.openide", "mipo.devproxy"] }
                    }
                }
            },
            {
                "name": "browser.open_tab",
                "description": "Open a browser tab in MIPO",
                "inputSchema": { "type": "object" }
            }
        ]));
        // 6a. Default `on_demand`: tools/list stays Memory-only + single compact `tools_use` gateway
        crate::activity::set_test_tool_exposure_mode("on_demand");
        let list_on_demand: Value = http
            .post(&url)
            .bearer_auth(&token)
            .header("X-Mipo-Agent", "antigravity")
            .json(&json!({"jsonrpc":"2.0","id":60,"method":"tools/list"}))
            .send()
            .unwrap()
            .json()
            .unwrap();
        let od_names: Vec<&str> = list_on_demand["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t["name"].as_str())
            .collect();
        assert!(od_names.contains(&"tools_use"), "{od_names:?}");
        assert!(!od_names.contains(&"apps_invoke"), "on_demand must prune apps_invoke: {od_names:?}");
        assert!(!od_names.contains(&"browser_open_tab"), "on_demand must prune browser_open_tab: {od_names:?}");

        let list_gateway: Value = http
            .post(&url)
            .bearer_auth(&token)
            .header("X-Mipo-Agent", "antigravity")
            .json(&json!({"jsonrpc":"2.0","id":61,"method":"tools/call","params":{"name":"tools_use","arguments":{"mode":"list"}}}))
            .send()
            .unwrap()
            .json()
            .unwrap();
        let gw_text = list_gateway["result"]["content"][0]["text"].as_str().unwrap();
        assert!(gw_text.contains("mipo.openide"), "{gw_text}");
        assert!(gw_text.contains("\"browserAvailable\":true"), "{gw_text}");

        // 6b. Strict `memory_only`: hides even `tools_use` and rejects sub-app calls
        crate::activity::set_test_tool_exposure_mode("memory_only");
        let list_mem_only: Value = http
            .post(&url)
            .bearer_auth(&token)
            .header("X-Mipo-Agent", "antigravity")
            .json(&json!({"jsonrpc":"2.0","id":62,"method":"tools/list"}))
            .send()
            .unwrap()
            .json()
            .unwrap();
        let mo_names: Vec<&str> = list_mem_only["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t["name"].as_str())
            .collect();
        assert!(!mo_names.contains(&"tools_use"), "{mo_names:?}");
        assert!(!mo_names.contains(&"apps_invoke"), "{mo_names:?}");
        let blocked_call: Value = http
            .post(&url)
            .bearer_auth(&token)
            .header("X-Mipo-Agent", "antigravity")
            .json(&json!({"jsonrpc":"2.0","id":63,"method":"tools/call","params":{"name":"tools_use","arguments":{"mode":"list"}}}))
            .send()
            .unwrap()
            .json()
            .unwrap();
        assert_eq!(blocked_call["result"]["isError"], true);
        assert!(blocked_call["result"]["content"][0]["text"].as_str().unwrap().contains("MEMORY_ONLY_MODE"));

        // 6c. `always`: exposes full apps_invoke & browser_open_tab schemas
        crate::activity::set_test_tool_exposure_mode("always");
        let list_with_header: Value = http
            .post(&url)
            .bearer_auth(&token)
            .header("X-Mipo-Agent", "antigravity")
            .json(&json!({"jsonrpc":"2.0","id":6,"method":"tools/list"}))
            .send()
            .unwrap()
            .json()
            .unwrap();
        let hdr_names: Vec<&str> = list_with_header["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t["name"].as_str())
            .collect();
        assert!(hdr_names.contains(&"apps_invoke"), "{hdr_names:?}");
        assert!(hdr_names.contains(&"browser_open_tab"), "{hdr_names:?}");
        crate::activity::set_test_tool_exposure_mode("on_demand");
        set_device_tools(json!([]));

        // Fixed port & canonical local URL constants remain strictly pinned.
        assert_eq!(FIXED_PORT, 27645);
        assert_eq!(FIXED_URL, "http://127.0.0.1:27645/mcp");

        // deliver_device_reply resolves pending local-* calls cleanly.
        let (tx, rx) = mpsc::channel();
        pending_device_calls_slot()
            .lock()
            .unwrap()
            .insert("local-test-1".to_owned(), tx);
        assert!(deliver_device_reply("local-test-1", json!({"ok": true})));
        assert_eq!(rx.recv_timeout(Duration::from_secs(1)).unwrap(), json!({"ok": true}));

        // on_desktop_detached immediately drains pending GUI calls with MIPO_UI_NOT_RUNNING
        // and clears DEVICE_TOOLS without waiting 45s.
        set_device_tools(json!([{"name": "browser.open_tab"}]));
        let (tx2, rx2) = mpsc::channel();
        pending_device_calls_slot()
            .lock()
            .unwrap()
            .insert("local-test-detach".to_owned(), tx2);
        on_desktop_detached();
        let drained = rx2.recv_timeout(Duration::from_millis(500)).unwrap();
        assert_eq!(drained["result"]["isError"], true);
        assert!(
            drained["result"]["content"][0]["text"]
                .as_str()
                .unwrap_or_default()
                .contains("MIPO_UI_NOT_RUNNING"),
            "{drained}"
        );
        assert!(device_tools_slot().lock().unwrap().is_empty());

        // Lock enforcement: when client.local_locked == true, local MCP MUST refuse
        // and NEVER silently unlock the vault!
        {
            let mut guard = client.lock().unwrap();
            guard.local_locked = true;
        }
        let _ = vault.lock();
        let locked_resp: Value = http
            .post(&url)
            .bearer_auth(&token)
            .json(&json!({
                "jsonrpc": "2.0",
                "id": 99,
                "method": "tools/call",
                "params": { "name": "memory.list", "arguments": {} }
            }))
            .send()
            .unwrap()
            .json()
            .unwrap();
        assert_eq!(locked_resp["result"]["isError"], true, "{locked_resp}");
        assert!(
            locked_resp["result"]["content"][0]["text"]
                .as_str()
                .unwrap_or_default()
                .contains("LOCAL_WORKSPACE_LOCKED"),
            "{locked_resp}"
        );
        assert_eq!(vault.state(), crate::vault::VaultState::Locked);
        {
            let mut guard = client.lock().unwrap();
            guard.local_locked = false;
        }
    }

    #[test]
    fn workbuddy_enforces_own_task_begin_blocks_hijack_and_tracks_live_step_progress() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("vault.db");
        let vault = Arc::new(crate::vault::Vault::new(
            db_path,
            crate::vault::keys::KeySource::Ephemeral {
                key: crate::vault::crypto::SymmetricKey::from_bytes([9u8; 32]),
            },
        ));
        vault.unlock().unwrap();
        vault
            .with_store_background(|s| {
                s.meta_set("sync.enabled", "1")?;
                Ok(())
            })
            .unwrap();
        #[allow(unused_mut)]
        let mut mc = MemoryClient::new();
        #[cfg(feature = "commercial-sync")]
        {
            mc.credentials = None;
        }
        let client = Arc::new(Mutex::new(mc));
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let token = "mipo_local_workbuddy_test_token_012345".to_owned();
        let sessions = Arc::new(Mutex::new(LocalMcpSessionState::default()));

        let client_bg = Arc::clone(&client);
        let vault_bg = vault.clone();
        let sessions_bg = Arc::clone(&sessions);
        let token_bg = token.clone();
        let srv = thread::spawn(move || {
            for incoming in listener.incoming().take(13) {
                if let Ok(stream) = incoming {
                    handle_connection(stream, &client_bg, &vault_bg, &sessions_bg, &token_bg, None);
                }
            }
        });

        let http = reqwest::blocking::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        let url = format!("http://127.0.0.1:{port}/mcp");

        // 1. Antigravity initializes and creates an active pending task.
        let ag_init = http
            .post(&url)
            .bearer_auth(&token)
            .json(&json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": { "clientInfo": { "name": "antigravity" } }
            }))
            .send()
            .unwrap();
        let ag_session = ag_init
            .headers()
            .get("mcp-session-id")
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned();
        let ag_begun: Value = http
            .post(&url)
            .bearer_auth(&token)
            .header("mcp-session-id", &ag_session)
            .json(&json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": {
                    "name": "task_begin",
                    "arguments": {
                        "project": "demo-workspace",
                        "title": "Antigravity baseline task",
                        "details": "Implement desktop release automation scripts cleanly.",
                        "steps": ["Build installers", "Publish release"]
                    }
                }
            }))
            .send()
            .unwrap()
            .json()
            .unwrap();
        let ag_parsed: Value = serde_json::from_str(
            ag_begun["result"]["content"][0]["text"].as_str().unwrap(),
        )
        .unwrap();
        let ag_task_id = ag_parsed["task_id"].as_str().unwrap().to_owned();

        // Helper for WorkBuddy stateless/User-Agent & explicit X-Mipo-Agent calls
        let call_wb = |id: i64, method: &str, args: Value, with_header: bool| -> (Value, String) {
            let mut req = http.post(&url).bearer_auth(&token);
            if with_header {
                req = req.header("X-Mipo-Agent", "WorkBuddy");
            } else {
                req = req.header("User-Agent", "WorkBuddy/1.4.0");
            }
            let resp: Value = req
                .json(&json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "method": "tools/call",
                    "params": { "name": method, "arguments": args }
                }))
                .send()
                .unwrap()
                .json()
                .unwrap();
            let text = resp["result"]["content"][0]["text"]
                .as_str()
                .unwrap_or("")
                .to_owned();
            (resp, text)
        };

        // 2. WorkBuddy cannot read other tools' tasks or write memory before starting its own task!
        let (r_list, t_list) = call_wb(3, "task.list", json!({ "project": "demo-workspace" }), false);
        assert_eq!(r_list["result"]["isError"], true, "{r_list}");
        assert!(t_list.contains("TASK_BEGIN_REQUIRED"), "{t_list}");

        let (r_stat, t_stat) = call_wb(4, "task.status", json!({ "task_id": ag_task_id }), false);
        assert_eq!(r_stat["result"]["isError"], true, "{r_stat}");
        assert!(t_stat.contains("TASK_BEGIN_REQUIRED"), "{t_stat}");

        let (r_mem, t_mem) = call_wb(
            5,
            "memory.save",
            json!({ "title": "Skip test", "body": "Attempt save without own task." }),
            true,
        );
        assert_eq!(r_mem["result"]["isError"], true, "{r_mem}");
        assert!(t_mem.contains("TASK_BEGIN_REQUIRED"), "{t_mem}");

        // 3. WorkBuddy cannot modify or close Antigravity's task!
        let (r_rec_hijack, t_rec_hijack) = call_wb(
            6,
            "task.record",
            json!({ "task_id": ag_task_id, "summary": "Hijack attempt" }),
            true,
        );
        assert_eq!(r_rec_hijack["result"]["isError"], true, "{r_rec_hijack}");
        assert!(t_rec_hijack.contains("TASK_OWNED_BY_OTHER_AGENT"), "{t_rec_hijack}");

        let (r_fin_hijack, t_fin_hijack) = call_wb(
            7,
            "task.finish",
            json!({ "task_id": ag_task_id, "result": "passed", "primary": { "title": "X", "body": "Y" } }),
            true,
        );
        assert_eq!(r_fin_hijack["result"]["isError"], true, "{r_fin_hijack}");
        assert!(t_fin_hijack.contains("TASK_OWNED_BY_OTHER_AGENT"), "{t_fin_hijack}");

        // 4. WorkBuddy stuffing >100 chars into title without details/steps is rejected!
        let crammed_title = "Very long title that stuffs all implementation details, filenames, versions, and instructions directly into the headline instead of details".to_owned();
        let (r_bad_begin, t_bad_begin) =
            call_wb(8, "task.begin", json!({ "goal": crammed_title }), true);
        assert_eq!(r_bad_begin["result"]["isError"], true, "{r_bad_begin}");
        assert!(t_bad_begin.contains("TASK_DETAILS_REQUIRED"), "{t_bad_begin}");

        // 5. WorkBuddy starts its OWN properly structured 3-step task!
        let (r_wb_begin, t_wb_begin) = call_wb(
            9,
            "task.begin",
            json!({
                "project": "demo-workspace",
                "title": "Enforce WorkBuddy MCP task ownership",
                "details": "Add per-agent task gate and step-by-step live progress tracking in MIPO.",
                "steps": ["Inspect task gate", "Implement progress logs", "Verify tests"]
            }),
            false,
        );
        assert_eq!(r_wb_begin["result"]["isError"], false, "{t_wb_begin}");
        let wb_begun: Value = serde_json::from_str(&t_wb_begin).unwrap();
        assert_eq!(wb_begun["caller_agent"], "workbuddy");
        assert_eq!(wb_begun["steps"][0]["status"], "in_progress");
        assert_eq!(wb_begun["current_step"], "Inspect task gate");
        let wb_task_id = wb_begun["task_id"].as_str().unwrap().to_owned();

        // 6. Now WorkBuddy CAN list tasks and clearly sees owned_by_caller per task!
        let (r_wb_list, t_wb_list) = call_wb(10, "task.list", json!({ "project": "demo-workspace" }), false);
        assert_eq!(r_wb_list["result"]["isError"], false, "{t_wb_list}");
        let wb_list: Value = serde_json::from_str(&t_wb_list).unwrap();
        let listed_tasks = wb_list["tasks"].as_array().unwrap();
        let own_item = listed_tasks.iter().find(|t| t["task_id"] == wb_task_id).unwrap();
        let other_item = listed_tasks.iter().find(|t| t["task_id"] == ag_task_id).unwrap();
        assert_eq!(own_item["owned_by_caller"], true);
        assert_eq!(other_item["owned_by_caller"], false);

        // 7. Finishing a 3-step task before recording progress -> TASK_PROGRESS_RECORD_REQUIRED
        let (r_early_fin, t_early_fin) = call_wb(
            11,
            "task.finish",
            json!({
                "task_id": wb_task_id,
                "result": "passed",
                "primary": { "kind": "task", "title": "Done", "body": "Attempted early finish" }
            }),
            true,
        );
        assert_eq!(r_early_fin["result"]["isError"], true, "{t_early_fin}");
        assert!(t_early_fin.contains("TASK_PROGRESS_RECORD_REQUIRED"), "{t_early_fin}");

        // 8. Record intermediate step progress -> updates steps, current_step, and progress_percent
        let (r_rec, t_rec) = call_wb(
            12,
            "task.record",
            json!({
                "task_id": wb_task_id,
                "completed_steps": [1, 2],
                "summary": "Implemented MCP gate and progress logs cleanly.",
                "changed_area": "local_mcp_server.rs"
            }),
            true,
        );
        assert_eq!(r_rec["result"]["isError"], false, "{t_rec}");
        let wb_rec: Value = serde_json::from_str(&t_rec).unwrap();
        assert_eq!(wb_rec["task"]["steps"][0]["status"], "done");
        assert_eq!(wb_rec["task"]["steps"][1]["status"], "done");
        assert_eq!(wb_rec["task"]["steps"][2]["status"], "in_progress");
        assert_eq!(wb_rec["current_step"], "Verify tests");
        assert!(wb_rec["progress_percent"].as_i64().unwrap() > 50);

        // 9. Finish task cleanly -> progress_percent == 100 and all steps done
        let (r_fin, t_fin) = call_wb(
            13,
            "task.finish",
            json!({
                "task_id": wb_task_id,
                "result": "passed",
                "validation_summary": "cargo test green",
                "primary": {
                    "kind": "task",
                    "project": "demo-workspace",
                    "title": "Enforced WorkBuddy MCP task ownership",
                    "body": "Enforced task.begin gate and live step tracking for external AI tools."
                }
            }),
            true,
        );
        assert_eq!(r_fin["result"]["isError"], false, "{t_fin}");
        let wb_fin: Value = serde_json::from_str(&t_fin).unwrap();
        assert_eq!(wb_fin["result"], "finished");
        assert_eq!(wb_fin["task"]["progress_percent"], 100);
        assert_eq!(wb_fin["task"]["steps"][2]["status"], "done");
        let _ = srv.join();
    }

    #[test]
    fn direct_task_mode_allows_cross_agent_task_and_tool_operations() {
        struct TaskModeReset;
        impl Drop for TaskModeReset {
            fn drop(&mut self) {
                crate::activity::set_test_task_mode("isolated");
            }
        }
        let _guard = TaskModeReset;

        let dir = tempdir().unwrap();
        let db_path = dir.path().join("vault.db");
        let vault = Arc::new(crate::vault::Vault::new(
            db_path,
            crate::vault::keys::KeySource::Ephemeral {
                key: crate::vault::crypto::SymmetricKey::from_bytes([11u8; 32]),
            },
        ));
        vault.unlock().unwrap();
        vault
            .with_store_background(|s| {
                s.meta_set("sync.enabled", "1")?;
                Ok(())
            })
            .unwrap();
        #[allow(unused_mut)]
        let mut mc = MemoryClient::new();
        #[cfg(feature = "commercial-sync")]
        {
            mc.credentials = None;
        }
        let client = Arc::new(Mutex::new(mc));
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let token = "mipo_local_direct_mode_test_token_012345".to_owned();
        let sessions = Arc::new(Mutex::new(LocalMcpSessionState::default()));

        let client_bg = Arc::clone(&client);
        let vault_bg = vault.clone();
        let sessions_bg = Arc::clone(&sessions);
        let token_bg = token.clone();
        let srv = thread::spawn(move || {
            for incoming in listener.incoming().take(6) {
                if let Ok(stream) = incoming {
                    handle_connection(stream, &client_bg, &vault_bg, &sessions_bg, &token_bg, None);
                }
            }
        });

        let http = reqwest::blocking::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        let url = format!("http://127.0.0.1:{port}/mcp");

        // 1. Antigravity creates a task while isolated mode is active
        crate::activity::set_test_task_mode("isolated");
        let ag_init = http
            .post(&url)
            .bearer_auth(&token)
            .json(&json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": { "clientInfo": { "name": "antigravity" } }
            }))
            .send()
            .unwrap();
        let ag_session = ag_init
            .headers()
            .get("mcp-session-id")
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned();
        let ag_begun: Value = http
            .post(&url)
            .bearer_auth(&token)
            .header("mcp-session-id", &ag_session)
            .json(&json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": {
                    "name": "task_begin",
                    "arguments": {
                        "project": "demo-workspace",
                        "title": "Antigravity task for cross-agent test",
                        "details": "Created in isolated mode before switching Agent Management to direct task mode.",
                        "steps": ["Step 1", "Step 2"]
                    }
                }
            }))
            .send()
            .unwrap()
            .json()
            .unwrap();
        assert_eq!(ag_begun["result"]["isError"], false, "{ag_begun}");
        let ag_parsed: Value = serde_json::from_str(
            ag_begun["result"]["content"][0]["text"].as_str().unwrap(),
        )
        .unwrap();
        let ag_task_id = ag_parsed["task_id"].as_str().unwrap().to_owned();

        // 2. Switch Agent Management task mode to "direct"
        crate::activity::set_test_task_mode("direct");

        let call_wb = |id: i64, method: &str, args: Value| -> (Value, String) {
            let resp: Value = http
                .post(&url)
                .bearer_auth(&token)
                .header("X-Mipo-Agent", "WorkBuddy")
                .json(&json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "method": "tools/call",
                    "params": { "name": method, "arguments": args }
                }))
                .send()
                .unwrap()
                .json()
                .unwrap();
            let text = resp["result"]["content"][0]["text"]
                .as_str()
                .unwrap_or("")
                .to_owned();
            (resp, text)
        };

        // 3. WorkBuddy can inspect tasks and save memory directly WITHOUT calling task_begin
        let (r_list, t_list) = call_wb(3, "task_list", json!({ "project": "demo-workspace" }));
        assert_eq!(r_list["result"]["isError"], false, "{t_list}");
        assert!(!t_list.contains("TASK_BEGIN_REQUIRED"), "{t_list}");
        let list_val: Value = serde_json::from_str(&t_list).unwrap();
        assert_eq!(list_val["task_mode"], "direct");
        let shared_item = list_val["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["task_id"] == ag_task_id)
            .unwrap();
        assert_eq!(shared_item["owned_by_caller"], true);
        assert_eq!(shared_item["shared_task_mode"], true);

        let (r_mem, t_mem) = call_wb(
            4,
            "memory_save",
            json!({
                "project": "demo-workspace",
                "kind": "fact",
                "title": "Direct task mode test",
                "body": "WorkBuddy saved memory directly while direct task mode is active."
            }),
        );
        assert_eq!(r_mem["result"]["isError"], false, "{t_mem}");
        assert!(!t_mem.contains("TASK_BEGIN_REQUIRED"), "{t_mem}");

        // 4. WorkBuddy can directly record progress and finish Antigravity's task
        let (r_rec, t_rec) = call_wb(
            5,
            "task_record",
            json!({
                "task_id": ag_task_id,
                "completed_steps": [1],
                "summary": "WorkBuddy directly updated Antigravity task progress."
            }),
        );
        assert_eq!(r_rec["result"]["isError"], false, "{t_rec}");
        assert!(!t_rec.contains("TASK_OWNED_BY_OTHER_AGENT"), "{t_rec}");

        let (r_fin, t_fin) = call_wb(
            6,
            "task_finish",
            json!({
                "task_id": ag_task_id,
                "result": "passed",
                "primary": {
                    "kind": "task",
                    "title": "Completed cross-agent task directly",
                    "body": "WorkBuddy finished Antigravity task directly in direct mode."
                }
            }),
        );
        assert_eq!(r_fin["result"]["isError"], false, "{t_fin}");
        assert!(!t_fin.contains("TASK_OWNED_BY_OTHER_AGENT"), "{t_fin}");
        let _ = srv.join();
    }

    #[test]
    fn task_begin_supersedes_prior_task_and_reconciler_clears_stale_pending_tasks() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("vault.db");
        let vault = Arc::new(crate::vault::Vault::new(
            db_path,
            crate::vault::keys::KeySource::Ephemeral {
                key: crate::vault::crypto::SymmetricKey::from_bytes([21u8; 32]),
            },
        ));
        vault.unlock().unwrap();
        vault
            .with_store_background(|s| {
                s.meta_set("sync.enabled", "1")?;
                Ok(())
            })
            .unwrap();

        // 1. Agent "codex" starts Task A, then starts Task B in the same project -> Task A moves to blocked (auto_paused + unfinished_needs_review), NEVER sedimented/passed!
        let a_res = sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "codex",
            "task.begin",
            &json!({
                "project": "demo-workspace",
                "title": "First Codex task left open",
                "details": "Started and superseded when user started another Codex task.",
                "steps": ["Step 1", "Step 2"]
            }),
            true,
        )
        .unwrap()
        .unwrap();
        let a_id = a_res["task_id"].as_str().unwrap().to_owned();

        let b_res = sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "codex",
            "task.begin",
            &json!({
                "project": "demo-workspace",
                "title": "Second Codex task supersedes first",
                "details": "Must auto-pause first task cleanly without marking it completed.",
                "steps": ["Work", "Verify"]
            }),
            true,
        )
        .unwrap()
        .unwrap();
        let paused_ids = b_res["auto_paused_task_ids"].as_array().unwrap();
        assert!(paused_ids.iter().any(|v| v.as_str() == Some(a_id.as_str())));
        assert!(b_res["auto_closed_task_ids"].as_array().unwrap().is_empty());
        assert!(!b_res["unfinished_warning"].as_str().unwrap_or("").is_empty());

        let a_loaded = sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "codex",
            "task.status",
            &json!({ "task_id": a_id }),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(a_loaded["task"]["state"], "blocked");
        assert_eq!(a_loaded["task"]["status"], "unverified_superseded");
        assert_eq!(a_loaded["task"]["auto_paused"], true);
        assert_eq!(a_loaded["task"]["completion_verified"], false);
        assert_eq!(a_loaded["task"]["unfinished_needs_review"], true);
        assert!(a_loaded["task"]["receipt"].is_null());
        assert!(
            a_loaded["task"]["steps"]
                .as_array()
                .unwrap()
                .iter()
                .any(|s| s.get("status").and_then(Value::as_str) != Some("done")),
            "auto-paused task must never rewrite unfinished steps to done"
        );

        // 2. Stale verified-stage task AND stale mid-progress task (> 25m idle) both auto-pause to blocked ("unverified_*"), NEVER sedimented/passed
        let b_id = b_res["task_id"].as_str().unwrap().to_owned();
        let now = crate::platform_util::now_ms();
        let old_ts = now - 25 * 60 * 1000;
        let mut stale_mid = a_loaded["task"].clone();
        stale_mid["id"] = json!("stale-mid-1");
        stale_mid["task_id"] = json!("stale-mid-1");
        stale_mid["state"] = json!("pending");
        stale_mid["status"] = json!("active");
        stale_mid["stage"] = json!("implementation");
        stale_mid["progress_percent"] = json!(25);
        stale_mid["steps"] = json!([
            { "index": 1, "title": "Init", "status": "in_progress", "note": "" },
            { "index": 2, "title": "Finish", "status": "pending", "note": "" }
        ]);
        stale_mid["receipt"] = Value::Null;
        stale_mid["finished_at"] = Value::Null;
        stale_mid["updated_at"] = json!(old_ts);
        sync::local_mcp::save_universal_entity(&vault, "local", "task", "stale-mid-1", false, &stale_mid).unwrap();

        let mut stale_ver = b_res["task"].clone();
        stale_ver["updated_at"] = json!(old_ts);
        stale_ver["progress_percent"] = json!(95);
        stale_ver["steps"] = json!([
            { "index": 1, "title": "Work", "status": "done", "note": "" },
            { "index": 2, "title": "Verify", "status": "done", "note": "" }
        ]);
        sync::local_mcp::save_universal_entity(&vault, "local", "task", &b_id, false, &stale_ver).unwrap();

        let count = sync::local_mcp::reconcile_stale_open_tasks(&vault, "local", now).unwrap();
        assert!(count >= 2);

        let mid_after = sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "codex",
            "task.status",
            &json!({ "task_id": "stale-mid-1" }),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(mid_after["task"]["state"], "blocked");
        assert_eq!(mid_after["task"]["status"], "unverified_idle");
        assert_eq!(mid_after["task"]["auto_paused"], true);
        assert_eq!(mid_after["task"]["completion_verified"], false);
        assert_eq!(mid_after["task"]["unfinished_needs_review"], true);
        assert!(mid_after["task"]["receipt"].is_null());

        let ver_after = sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "codex",
            "task.status",
            &json!({ "task_id": b_id }),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(ver_after["task"]["state"], "blocked");
        assert_eq!(ver_after["task"]["status"], "unverified_ready");
        assert_eq!(ver_after["task"]["auto_paused"], true);
        assert_eq!(ver_after["task"]["completion_verified"], false);
        assert_eq!(ver_after["task"]["unfinished_needs_review"], true);
        assert!(ver_after["task"]["receipt"].is_null());

        // 3. task.list reports unverified_paused_count & unverified_tasks_notice, and does NOT treat paused tasks as active
        let list_res = sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "codex",
            "task.list",
            &json!({ "project": "demo-workspace" }),
            true,
        )
        .unwrap()
        .unwrap();
        assert!(list_res["unverified_paused_count"].as_u64().unwrap() >= 2);
        assert!(!list_res["unverified_tasks_notice"].as_str().unwrap_or("").is_empty());
        assert!(list_res["caller_active_task_id"].is_null());

        // 4. auto_pause_session_task pauses without marking completed; task.record resumes; explicit task.finish verifies completion
        let resumed = sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "codex",
            "task.record",
            &json!({ "task_id": "stale-mid-1", "summary": "Resumed after user returned." }),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(resumed["task"]["state"], "pending");
        assert_eq!(resumed["task"]["auto_paused"], false);
        assert_eq!(resumed["task"]["unfinished_needs_review"], false);

        assert!(sync::local_mcp::auto_pause_session_task(&vault, "local", "stale-mid-1", "codex"));
        let sess_paused = sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "codex",
            "task.status",
            &json!({ "task_id": "stale-mid-1" }),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(sess_paused["task"]["state"], "blocked");
        assert_eq!(sess_paused["task"]["status"], "unverified_session_ended");
        assert_eq!(sess_paused["task"]["completion_verified"], false);

        let finished = sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "codex",
            "task.finish",
            &json!({
                "task_id": "stale-mid-1",
                "result": "passed",
                "validation_summary": "Verified explicitly by agent.",
                "primary": { "id": "stale-mid-1", "kind": "feature", "title": "Done", "summary": "Verified" }
            }),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(finished["task"]["state"], "sedimented");
        assert_eq!(finished["task"]["completion_verified"], true);
        assert_eq!(finished["task"]["unfinished_needs_review"], false);
    }

    #[test]
    fn internal_hook_eval_and_task_watch_endpoints_work_with_bearer_auth() {
        crate::activity::set_test_anti_skip_mode("smart");
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("vault.db");
        let vault = Arc::new(crate::vault::Vault::new(
            db_path,
            crate::vault::keys::KeySource::Ephemeral {
                key: crate::vault::crypto::SymmetricKey::from_bytes([55u8; 32]),
            },
        ));
        vault.unlock().unwrap();
        vault
            .with_store_background(|s| {
                s.meta_set("sync.enabled", "1")?;
                Ok(())
            })
            .unwrap();
        #[allow(unused_mut)]
        let mut mc = MemoryClient::new();
        #[cfg(feature = "commercial-sync")]
        {
            mc.credentials = None;
        }
        let client = Arc::new(Mutex::new(mc));
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let token = "mipo_hook_test_token_0123456789abcd".to_owned();
        let sessions = Arc::new(Mutex::new(LocalMcpSessionState::default()));

        let client_bg = Arc::clone(&client);
        let vault_bg = vault.clone();
        let sessions_bg = Arc::clone(&sessions);
        let token_bg = token.clone();
        let srv = thread::spawn(move || {
            for incoming in listener.incoming().take(5) {
                if let Ok(stream) = incoming {
                    handle_connection(stream, &client_bg, &vault_bg, &sessions_bg, &token_bg, None);
                }
            }
        });

        let http = reqwest::blocking::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        let hook_url = format!("http://127.0.0.1:{port}/internal/hook-eval");
        let mcp_url = format!("http://127.0.0.1:{port}/mcp");

        // 1. Wrong bearer token -> 401
        let unauth = http
            .post(&hook_url)
            .bearer_auth("bad")
            .json(&json!({"event":"pre-tool","agent":"workbuddy","payload":{"tool_name":"Edit"}}))
            .send()
            .unwrap();
        assert_eq!(unauth.status().as_u16(), 401);

        // 2. Edit without active task -> deny
        let denied: Value = http
            .post(&hook_url)
            .bearer_auth(&token)
            .json(&json!({"event":"pre-tool","agent":"workbuddy","payload":{"tool_name":"Edit"}}))
            .send()
            .unwrap()
            .json()
            .unwrap();
        assert_eq!(denied["hookSpecificOutput"]["permissionDecision"], "deny");

        // 3. Call task_begin + task_watch via /mcp
        let init: Value = http
            .post(&mcp_url)
            .bearer_auth(&token)
            .header("x-mipo-agent", "workbuddy")
            .json(&json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"clientInfo":{"name":"workbuddy"}}}))
            .send()
            .unwrap()
            .json()
            .unwrap();
        assert!(init["result"]["instructions"].as_str().unwrap().contains("task.watch"));

        let begun: Value = http
            .post(&mcp_url)
            .bearer_auth(&token)
            .header("x-mipo-agent", "workbuddy")
            .json(&json!({
                "jsonrpc":"2.0",
                "id":2,
                "method":"tools/call",
                "params":{
                    "name":"task_begin",
                    "arguments":{
                        "project":"Demo Workspace",
                        "title":"Hook endpoint test",
                        "details":"Verify hook-eval and task_watch HTTP integration.",
                        "steps":["Start","Watch"]
                    }
                }
            }))
            .send()
            .unwrap()
            .json()
            .unwrap();
        let begun_text = begun["result"]["content"][0]["text"].as_str().unwrap();
        let begun_val: Value = serde_json::from_str(begun_text).unwrap();
        let tid = begun_val["task_id"].as_str().unwrap().to_owned();
        assert!(!tid.is_empty());

        // 4. Edit with active WorkBuddy task -> allowed ({})
        let allowed: Value = http
            .post(&hook_url)
            .bearer_auth(&token)
            .json(&json!({"event":"pre-tool","agent":"workbuddy","payload":{"tool_name":"Edit"}}))
            .send()
            .unwrap()
            .json()
            .unwrap();
        assert!(allowed.get("hookSpecificOutput").is_none());
        let _ = srv.join();
    }

    #[test]
    fn tool_definitions_stay_token_compact() {
        let defs = tool_definitions(false);
        assert_eq!(defs.len(), 23);
        let bytes = serde_json::to_vec(&defs).unwrap();
        assert!(
            bytes.len() < 6000,
            "core 23 MCP tools serialized size {} exceeds 6000 byte budget",
            bytes.len()
        );
    }

    #[test]
    fn pure_mcp_delivers_live_rules_skills_resources_and_prompts_without_cli_hooks() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("vault.db");
        let vault = Arc::new(crate::vault::Vault::new(
            db_path,
            crate::vault::keys::KeySource::Ephemeral {
                key: crate::vault::crypto::SymmetricKey::from_bytes([19u8; 32]),
            },
        ));
        vault.unlock().unwrap();
        vault
            .with_store_background(|s| {
                s.meta_set("sync.enabled", "1")?;
                Ok(())
            })
            .unwrap();
        // Seed a standing global rule + a skill directly into the MIPO vault.
        let _ = sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-pure-mcp",
            "mipo",
            "memory.save",
            &json!({
                "title": "All branches start from main",
                "summary": "Always cut new Git branches from main only.",
                "body": "Always cut new Git branches from main only.",
                "kind": "rule",
                "project": "",
                "importance": 10
            }),
            false,
        )
        .unwrap();
        let _ = sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-pure-mcp",
            "mipo",
            "skill.save",
            &json!({
                "name": "pure-mcp-release",
                "description": "Release workflow managed exclusively in MIPO.",
                "body": "# Pure MCP Release\n1. Verify tests.\n2. Cut release."
            }),
            false,
        )
        .unwrap();

        let client = Arc::new(Mutex::new(MemoryClient::new()));
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let token = "mipo_local_pure_mcp_test_token_0123456789".to_owned();
        let sessions = Arc::new(Mutex::new(LocalMcpSessionState::default()));

        let client_bg = Arc::clone(&client);
        let vault_bg = vault.clone();
        let sessions_bg = Arc::clone(&sessions);
        let token_bg = token.clone();
        let srv = thread::spawn(move || {
            for incoming in listener.incoming().take(6) {
                if let Ok(stream) = incoming {
                    handle_connection(stream, &client_bg, &vault_bg, &sessions_bg, &token_bg, None);
                }
            }
        });

        let http = reqwest::blocking::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        let url = format!("http://127.0.0.1:{port}/mcp");

        // 1. Any non-CLI MCP client connects -> initialize dynamically injects standing rules & skill index + advertises resources & prompts!
        let init: Value = http
            .post(&url)
            .bearer_auth(&token)
            .json(&json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": { "clientInfo": { "name": "generic-desktop-ide" } }
            }))
            .send()
            .unwrap()
            .json()
            .unwrap();
        let instr = init["result"]["instructions"].as_str().unwrap();
        assert!(instr.contains("All branches start from main"), "missing standing rule in initialize: {instr}");
        assert!(instr.contains("pure-mcp-release"), "missing skill in initialize: {instr}");
        assert!(init["result"]["capabilities"]["resources"].is_object());
        assert!(init["result"]["capabilities"]["prompts"].is_object());

        // 2. resources/list & resources/read(mipo://rules) & resources/read(mipo://skills/pure-mcp-release)
        let rlist: Value = http
            .post(&url)
            .bearer_auth(&token)
            .json(&json!({"jsonrpc":"2.0","id":2,"method":"resources/list"}))
            .send()
            .unwrap()
            .json()
            .unwrap();
        assert_eq!(rlist["result"]["resources"].as_array().unwrap().len(), 3);

        let r_rules: Value = http
            .post(&url)
            .bearer_auth(&token)
            .json(&json!({"jsonrpc":"2.0","id":3,"method":"resources/read","params":{"uri":"mipo://rules"}}))
            .send()
            .unwrap()
            .json()
            .unwrap();
        let rules_md = r_rules["result"]["contents"][0]["text"].as_str().unwrap();
        assert!(rules_md.contains("All branches start from main"), "{rules_md}");

        let r_skill: Value = http
            .post(&url)
            .bearer_auth(&token)
            .json(&json!({"jsonrpc":"2.0","id":4,"method":"resources/read","params":{"uri":"mipo://skills/pure-mcp-release"}}))
            .send()
            .unwrap()
            .json()
            .unwrap();
        let skill_md = r_skill["result"]["contents"][0]["text"].as_str().unwrap();
        assert!(skill_md.contains("Pure MCP Release"), "{skill_md}");

        // 3. prompts/list & prompts/get(mipo_bootstrap)
        let plist: Value = http
            .post(&url)
            .bearer_auth(&token)
            .json(&json!({"jsonrpc":"2.0","id":5,"method":"prompts/list"}))
            .send()
            .unwrap()
            .json()
            .unwrap();
        assert_eq!(plist["result"]["prompts"].as_array().unwrap().len(), 2);

        let pget: Value = http
            .post(&url)
            .bearer_auth(&token)
            .json(&json!({"jsonrpc":"2.0","id":6,"method":"prompts/get","params":{"name":"mipo_bootstrap","arguments":{}}}))
            .send()
            .unwrap()
            .json()
            .unwrap();
        let ptext = pget["result"]["messages"][0]["content"]["text"].as_str().unwrap();
        assert!(ptext.contains("All branches start from main"), "{ptext}");
        assert!(ptext.contains("pure-mcp-release"), "{ptext}");

        let _ = srv.join();
    }
}
