use crate::error::HostError;
use serde_json::{Value, json};
use std::env;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_LOG_BYTES: u64 = 4 * 1024 * 1024;
const MAX_ENTRIES: usize = 300;
const KEEP_MS: u64 = 7 * 24 * 60 * 60 * 1000;

struct RuntimeActivityState {
    paused: bool,
    stopped: bool,
    active_at: Option<u64>,
    permission_mode: String,
    task_mode: String,
    anti_skip_mode: String,
    tool_exposure_mode: String,
}

fn runtime_state() -> &'static Mutex<RuntimeActivityState> {
    static STATE: OnceLock<Mutex<RuntimeActivityState>> = OnceLock::new();
    STATE.get_or_init(|| {
        let (permission_mode, task_mode, anti_skip_mode, tool_exposure_mode) = load_persisted_modes();
        Mutex::new(RuntimeActivityState {
            paused: false,
            stopped: false,
            active_at: None,
            permission_mode,
            task_mode,
            anti_skip_mode,
            tool_exposure_mode,
        })
    })
}

#[cfg(test)]
fn test_task_mode_cell() -> &'static Mutex<String> {
    static TEST_TASK_MODE: OnceLock<Mutex<String>> = OnceLock::new();
    TEST_TASK_MODE.get_or_init(|| Mutex::new("isolated".to_owned()))
}

#[cfg(test)]
pub fn set_test_task_mode(mode: &str) {
    let norm = if mode == "direct" { "direct" } else { "isolated" };
    if let Ok(mut guard) = test_task_mode_cell().lock() {
        *guard = norm.to_owned();
    }
}

#[cfg(test)]
fn test_anti_skip_mode_cell() -> &'static Mutex<String> {
    static TEST_ANTI_SKIP_MODE: OnceLock<Mutex<String>> = OnceLock::new();
    TEST_ANTI_SKIP_MODE.get_or_init(|| Mutex::new("smart".to_owned()))
}

#[cfg(test)]
pub fn set_test_anti_skip_mode(mode: &str) {
    let norm = if matches!(mode, "smart" | "strict" | "remind_only") {
        mode
    } else {
        "smart"
    };
    if let Ok(mut guard) = test_anti_skip_mode_cell().lock() {
        *guard = norm.to_owned();
    }
}

#[cfg(test)]
fn test_tool_exposure_mode_cell() -> &'static Mutex<String> {
    static TEST_TOOL_EXPOSURE_MODE: OnceLock<Mutex<String>> = OnceLock::new();
    TEST_TOOL_EXPOSURE_MODE.get_or_init(|| Mutex::new("on_demand".to_owned()))
}

#[cfg(test)]
pub fn set_test_tool_exposure_mode(mode: &str) {
    let norm = if matches!(mode, "on_demand" | "memory_only" | "always") {
        mode
    } else {
        "on_demand"
    };
    if let Ok(mut guard) = test_tool_exposure_mode_cell().lock() {
        *guard = norm.to_owned();
    }
}

fn state_path() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        env::var_os("HOME")
            .map(PathBuf::from)
            .map(|home| home.join("Library/Application Support/MIPO/mcp-activity-state.json"))
    }
    #[cfg(target_os = "windows")]
    {
        return env::var_os("APPDATA")
            .map(PathBuf::from)
            .map(|dir| dir.join("MIPO/mcp-activity-state.json"));
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let config = env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")));
        return config.map(|dir| dir.join("MIPO/mcp-activity-state.json"));
    }
}

fn load_persisted_modes() -> (String, String, String, String) {
    let default_modes = (
        "approve_actions".to_owned(),
        "isolated".to_owned(),
        "smart".to_owned(),
        "on_demand".to_owned(),
    );
    #[cfg(test)]
    {
        return default_modes;
    }
    let Some(path) = state_path() else {
        return default_modes;
    };
    let Ok(bytes) = fs::read(&path) else {
        return default_modes;
    };
    let Ok(parsed) = serde_json::from_slice::<Value>(&bytes) else {
        return default_modes;
    };
    let permission_mode = parsed
        .get("permissionMode")
        .and_then(Value::as_str)
        .filter(|m| matches!(*m, "approve_actions" | "allow_all_actions"))
        .unwrap_or("approve_actions")
        .to_owned();
    let task_mode = parsed
        .get("taskMode")
        .and_then(Value::as_str)
        .filter(|m| matches!(*m, "isolated" | "direct"))
        .unwrap_or("isolated")
        .to_owned();
    let anti_skip_mode = parsed
        .get("antiSkipMode")
        .and_then(Value::as_str)
        .filter(|m| matches!(*m, "smart" | "strict" | "remind_only"))
        .unwrap_or("smart")
        .to_owned();
    let tool_exposure_mode = parsed
        .get("toolExposureMode")
        .and_then(Value::as_str)
        .filter(|m| matches!(*m, "on_demand" | "memory_only" | "always"))
        .unwrap_or("on_demand")
        .to_owned();
    (permission_mode, task_mode, anti_skip_mode, tool_exposure_mode)
}

fn save_persisted_modes(permission_mode: &str, task_mode: &str, anti_skip_mode: &str, tool_exposure_mode: &str) {
    #[cfg(test)]
    {
        let _ = (permission_mode, task_mode, anti_skip_mode, tool_exposure_mode);
        return;
    }
    let Some(path) = state_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(bytes) = serde_json::to_vec(&json!({
        "permissionMode": permission_mode,
        "taskMode": task_mode,
        "antiSkipMode": anti_skip_mode,
        "toolExposureMode": tool_exposure_mode,
    })) {
        let _ = fs::write(&path, bytes);
    }
}

pub fn current_tool_exposure_mode() -> String {
    #[cfg(test)]
    {
        if let Ok(guard) = test_tool_exposure_mode_cell().lock() {
            return guard.clone();
        }
        return "on_demand".to_owned();
    }
    #[cfg(not(test))]
    {
        if let Some(path) = state_path()
            && let Ok(bytes) = fs::read(&path)
            && let Ok(parsed) = serde_json::from_slice::<Value>(&bytes)
            && let Some(mode) = parsed
                .get("toolExposureMode")
                .and_then(Value::as_str)
                .filter(|m| matches!(*m, "on_demand" | "memory_only" | "always"))
        {
            return mode.to_owned();
        }
        if let Ok(guard) = runtime_state().lock() {
            return guard.tool_exposure_mode.clone();
        }
        "on_demand".to_owned()
    }
}

pub fn current_anti_skip_mode() -> String {
    #[cfg(test)]
    {
        if let Ok(guard) = test_anti_skip_mode_cell().lock() {
            return guard.clone();
        }
        return "smart".to_owned();
    }
    #[cfg(not(test))]
    {
        if let Some(path) = state_path()
            && let Ok(bytes) = fs::read(&path)
            && let Ok(parsed) = serde_json::from_slice::<Value>(&bytes)
            && let Some(mode) = parsed
                .get("antiSkipMode")
                .and_then(Value::as_str)
                .filter(|m| matches!(*m, "smart" | "strict" | "remind_only"))
        {
            return mode.to_owned();
        }
        if let Ok(guard) = runtime_state().lock() {
            return guard.anti_skip_mode.clone();
        }
        "smart".to_owned()
    }
}

pub fn current_task_mode() -> String {
    #[cfg(test)]
    {
        if let Ok(guard) = test_task_mode_cell().lock() {
            return guard.clone();
        }
        return "isolated".to_owned();
    }
    #[cfg(not(test))]
    {
        if let Some(path) = state_path()
            && let Ok(bytes) = fs::read(&path)
            && let Ok(parsed) = serde_json::from_slice::<Value>(&bytes)
            && let Some(mode) = parsed
                .get("taskMode")
                .and_then(Value::as_str)
                .filter(|m| matches!(*m, "isolated" | "direct"))
        {
            return mode.to_owned();
        }
        if let Ok(guard) = runtime_state().lock() {
            return guard.task_mode.clone();
        }
        "isolated".to_owned()
    }
}

fn log_path() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        env::var_os("HOME")
            .map(PathBuf::from)
            .map(|home| home.join("Library/Application Support/MIPO/mcp-activity.json"))
    }
    #[cfg(target_os = "windows")]
    {
        return env::var_os("APPDATA")
            .map(PathBuf::from)
            .map(|dir| dir.join("MIPO/mcp-activity.json"));
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let config = env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")));
        return config.map(|dir| dir.join("MIPO/mcp-activity.json"));
    }
}

fn clipped(value: &str, max: usize) -> String {
    value.chars().take(max).collect()
}

fn safe_detail(entry: &Value) -> Value {
    let Some(detail) = entry.get("detail").and_then(Value::as_object) else {
        return json!({});
    };
    let mut safe = serde_json::Map::new();
    for key in ["target", "key", "modifiers", "direction", "operation", "url", "origin", "query", "command", "path", "agreement", "app_id", "action", "agent"] {
        if let Some(value) = detail.get(key).and_then(Value::as_str) {
            safe.insert(key.to_string(), Value::String(clipped(value, 120)));
        }
    }
    for key in ["characters", "files"] {
        if let Some(value) = detail.get(key).and_then(Value::as_u64) {
            safe.insert(key.to_string(), Value::from(value.min(100_000)));
        }
    }
    Value::Object(safe)
}

fn safe_host(entry: &Value) -> Option<String> {
    let url = entry.get("tab")?.get("url")?.as_str()?;
    let authority = url.split_once("://").map(|(_, rest)| rest).unwrap_or(url);
    let host = authority
        .split(['/', '?', '#'])
        .next()?
        .split('@')
        .next_back()?;
    let host = host.split(':').next().unwrap_or(host);
    if host.is_empty() {
        None
    } else {
        Some(clipped(host, 160))
    }
}

fn sanitize(entry: &Value) -> Option<Value> {
    let at = entry.get("at")?.as_u64()?;
    let tool = entry.get("toolName")?.as_str()?;
    let cutoff = now_ms().saturating_sub(KEEP_MS);
    if at < cutoff {
        return None;
    }
    Some(json!({
        "id": entry.get("id").and_then(Value::as_str).map(|value| clipped(value, 80)).unwrap_or_default(),
        "at": at,
        "timestamp": at,
        "toolName": clipped(tool, 100),
        "outcome": if entry.get("outcome").and_then(Value::as_str) == Some("failed") { "failed" } else { "succeeded" },
        "errorCode": entry.get("errorCode").and_then(Value::as_str).map(|value| clipped(value, 80)),
        "durationMs": entry.get("durationMs").and_then(Value::as_u64).unwrap_or_default().min(3_600_000),
        "host": safe_host(entry),
        "detail": safe_detail(entry)
    }))
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn current_flags() -> (bool, bool, Option<u64>, String, String, String, String) {
    let task_mode = current_task_mode();
    let anti_skip_mode = current_anti_skip_mode();
    let tool_exposure_mode = current_tool_exposure_mode();
    if let Ok(guard) = runtime_state().lock() {
        (
            guard.paused,
            guard.stopped,
            guard.active_at,
            guard.permission_mode.clone(),
            task_mode,
            anti_skip_mode,
            tool_exposure_mode,
        )
    } else {
        (false, false, None, "approve_actions".to_owned(), task_mode, anti_skip_mode, tool_exposure_mode)
    }
}

fn read_raw_entries() -> Vec<Value> {
    let Some(path) = log_path() else {
        return Vec::new();
    };
    let Ok(metadata) = fs::metadata(&path) else {
        return Vec::new();
    };
    if metadata.len() > MAX_LOG_BYTES {
        return Vec::new();
    }
    let Ok(bytes) = fs::read(&path) else {
        return Vec::new();
    };
    let Ok(parsed) = serde_json::from_slice::<Value>(&bytes) else {
        return Vec::new();
    };
    let Some(items) = parsed.as_array() else {
        return Vec::new();
    };
    let cutoff = now_ms().saturating_sub(KEEP_MS);
    items
        .iter()
        .filter(|entry| entry.get("at").and_then(Value::as_u64).is_some_and(|at| at >= cutoff))
        .cloned()
        .collect()
}

fn write_raw_entries(entries: &[Value]) -> Result<(), HostError> {
    let Some(path) = log_path() else {
        return Ok(());
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let bytes = serde_json::to_vec(entries)
        .map_err(|error| HostError::new("ACTIVITY_WRITE_FAILED", error.to_string()))?;
    fs::write(&path, bytes)
        .map_err(|error| HostError::new("ACTIVITY_WRITE_FAILED", error.to_string()))?;
    Ok(())
}

pub fn is_paused_or_stopped() -> Option<&'static str> {
    if let Ok(guard) = runtime_state().lock() {
        if guard.stopped {
            return Some("AI_CONTROL_STOPPED");
        }
        if guard.paused {
            return Some("AI_CONTROL_PAUSED");
        }
    }
    None
}

pub fn read() -> Result<Value, HostError> {
    let (paused, stopped, active_at, permission_mode, task_mode, anti_skip_mode, tool_exposure_mode) = current_flags();
    let Some(path) = log_path() else {
        return Ok(json!({
            "available": true,
            "paused": paused,
            "stopped": stopped,
            "activeAt": active_at,
            "permissionMode": permission_mode,
            "taskMode": task_mode,
            "antiSkipMode": anti_skip_mode,
            "toolExposureMode": tool_exposure_mode,
            "entries": []
        }));
    };
    let metadata = match fs::metadata(&path) {
        Ok(value) => value,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(json!({
                "available": true,
                "paused": paused,
                "stopped": stopped,
                "activeAt": active_at,
                "permissionMode": permission_mode,
                "taskMode": task_mode,
                "antiSkipMode": anti_skip_mode,
                "toolExposureMode": tool_exposure_mode,
                "entries": []
            }));
        }
        Err(error) => return Err(HostError::new("ACTIVITY_READ_FAILED", error.to_string())),
    };
    if metadata.len() > MAX_LOG_BYTES {
        return Err(HostError::new(
            "ACTIVITY_TOO_LARGE",
            "MCP activity log exceeds the safe read limit",
        ));
    }
    let bytes = fs::read(&path)
        .map_err(|error| HostError::new("ACTIVITY_READ_FAILED", error.to_string()))?;
    let parsed: Value = serde_json::from_slice(&bytes)
        .map_err(|_| HostError::new("ACTIVITY_INVALID", "MCP activity log is not valid JSON"))?;
    let Some(items) = parsed.as_array() else {
        return Err(HostError::new(
            "ACTIVITY_INVALID",
            "MCP activity log must be a JSON array",
        ));
    };
    let entries: Vec<Value> = items
        .iter()
        .filter_map(sanitize)
        .rev()
        .take(MAX_ENTRIES)
        .collect();
    let latest_at = active_at.or_else(|| entries.first().and_then(|e| e.get("at")).and_then(Value::as_u64));
    Ok(json!({
        "available": true,
        "paused": paused,
        "stopped": stopped,
        "activeAt": latest_at,
        "permissionMode": permission_mode,
        "taskMode": task_mode,
        "antiSkipMode": anti_skip_mode,
        "toolExposureMode": tool_exposure_mode,
        "entries": entries
    }))
}

pub fn control(params: &Value) -> Result<Value, HostError> {
    let action = params
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    match action {
        "pause" => {
            if let Ok(mut guard) = runtime_state().lock() {
                guard.paused = true;
            }
        }
        "resume" => {
            if let Ok(mut guard) = runtime_state().lock() {
                guard.paused = false;
                guard.stopped = false;
            }
        }
        "stop" => {
            if let Ok(mut guard) = runtime_state().lock() {
                guard.paused = true;
                guard.stopped = true;
            }
        }
        "clear" => {
            let _ = write_raw_entries(&[]);
            if let Ok(mut guard) = runtime_state().lock() {
                guard.active_at = None;
            }
        }
        "set_permission_mode" => {
            let mode = params
                .get("permissionMode")
                .or_else(|| params.get("mode"))
                .and_then(Value::as_str)
                .filter(|m| matches!(*m, "approve_actions" | "allow_all_actions"))
                .unwrap_or("approve_actions");
            let (task_mode, anti_skip, tool_exp) = if let Ok(mut guard) = runtime_state().lock() {
                guard.permission_mode = mode.to_owned();
                (guard.task_mode.clone(), guard.anti_skip_mode.clone(), guard.tool_exposure_mode.clone())
            } else {
                ("isolated".to_owned(), "smart".to_owned(), "on_demand".to_owned())
            };
            save_persisted_modes(mode, &task_mode, &anti_skip, &tool_exp);
        }
        "set_task_mode" => {
            let mode = params
                .get("taskMode")
                .or_else(|| params.get("mode"))
                .and_then(Value::as_str)
                .filter(|m| matches!(*m, "isolated" | "direct"))
                .unwrap_or("isolated");
            let (perm_mode, anti_skip, tool_exp) = if let Ok(mut guard) = runtime_state().lock() {
                guard.task_mode = mode.to_owned();
                (guard.permission_mode.clone(), guard.anti_skip_mode.clone(), guard.tool_exposure_mode.clone())
            } else {
                ("approve_actions".to_owned(), "smart".to_owned(), "on_demand".to_owned())
            };
            #[cfg(test)]
            set_test_task_mode(mode);
            save_persisted_modes(&perm_mode, mode, &anti_skip, &tool_exp);
        }
        "set_anti_skip_mode" => {
            let mode = params
                .get("antiSkipMode")
                .or_else(|| params.get("mode"))
                .and_then(Value::as_str)
                .filter(|m| matches!(*m, "smart" | "strict" | "remind_only"))
                .unwrap_or("smart");
            let (perm_mode, task_mode, tool_exp) = if let Ok(mut guard) = runtime_state().lock() {
                guard.anti_skip_mode = mode.to_owned();
                (guard.permission_mode.clone(), guard.task_mode.clone(), guard.tool_exposure_mode.clone())
            } else {
                ("approve_actions".to_owned(), "isolated".to_owned(), "on_demand".to_owned())
            };
            #[cfg(test)]
            set_test_anti_skip_mode(mode);
            save_persisted_modes(&perm_mode, &task_mode, mode, &tool_exp);
        }
        "set_tool_exposure_mode" => {
            let mode = params
                .get("toolExposureMode")
                .or_else(|| params.get("mode"))
                .and_then(Value::as_str)
                .filter(|m| matches!(*m, "on_demand" | "memory_only" | "always"))
                .unwrap_or("on_demand");
            let (perm_mode, task_mode, anti_skip) = if let Ok(mut guard) = runtime_state().lock() {
                guard.tool_exposure_mode = mode.to_owned();
                (guard.permission_mode.clone(), guard.task_mode.clone(), guard.anti_skip_mode.clone())
            } else {
                ("approve_actions".to_owned(), "isolated".to_owned(), "smart".to_owned())
            };
            #[cfg(test)]
            set_test_tool_exposure_mode(mode);
            save_persisted_modes(&perm_mode, &task_mode, &anti_skip, mode);
        }
        _ => {
            return Err(HostError::new(
                "INVALID_INPUT",
                "Unsupported MCP activity control action",
            ));
        }
    }
    read()
}

pub fn record(params: &Value) -> Result<Value, HostError> {
    let tool = params
        .get("toolName")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("apps.invoke");
    let now = now_ms();
    if let Ok(mut guard) = runtime_state().lock() {
        guard.active_at = Some(now);
    }
    let mut items = read_raw_entries();
    let entry = json!({
        "id": format!("qt-{now}-{}", items.len() + 1),
        "at": now,
        "toolName": clipped(tool, 100),
        "outcome": if params.get("outcome").and_then(Value::as_str) == Some("failed") { "failed" } else { "succeeded" },
        "errorCode": params.get("errorCode").and_then(Value::as_str).map(|s| clipped(s, 80)),
        "durationMs": params.get("durationMs").and_then(Value::as_u64).unwrap_or(0),
        "tab": params.get("host").and_then(Value::as_str).map(|h| json!({"title": h, "url": h})),
        "detail": params.get("detail").cloned().unwrap_or_else(|| json!({}))
    });
    items.push(entry);
    if items.len() > 1000 {
        let drop_count = items.len() - 1000;
        items.drain(0..drop_count);
    }
    let _ = write_raw_entries(&items);
    read()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_permission_mode_accepts_permission_mode_and_mode_keys() {
        let prev = runtime_state()
            .lock()
            .map(|g| g.permission_mode.clone())
            .unwrap_or_else(|_| "approve_actions".to_owned());

        let r1 = control(&json!({ "action": "set_permission_mode", "permissionMode": "allow_all_actions" })).unwrap();
        assert_eq!(r1["permissionMode"], "allow_all_actions");

        let r2 = control(&json!({ "action": "set_permission_mode", "mode": "approve_actions" })).unwrap();
        assert_eq!(r2["permissionMode"], "approve_actions");

        let r3 = control(&json!({ "action": "set_permission_mode", "permissionMode": "allow_all_actions" })).unwrap();
        assert_eq!(r3["permissionMode"], "allow_all_actions");

        let _ = control(&json!({ "action": "set_permission_mode", "permissionMode": prev }));
    }

    #[test]
    fn set_task_mode_switches_isolated_and_direct_preserving_permission_mode() {
        let (prev_perm, prev_task) = if let Ok(g) = runtime_state().lock() {
            (g.permission_mode.clone(), g.task_mode.clone())
        } else {
            ("approve_actions".to_owned(), "isolated".to_owned())
        };

        let _ = control(&json!({ "action": "set_permission_mode", "permissionMode": "allow_all_actions" })).unwrap();
        let r1 = control(&json!({ "action": "set_task_mode", "taskMode": "direct" })).unwrap();
        assert_eq!(r1["taskMode"], "direct");
        assert_eq!(r1["permissionMode"], "allow_all_actions");

        let r2 = control(&json!({ "action": "set_task_mode", "mode": "isolated" })).unwrap();
        assert_eq!(r2["taskMode"], "isolated");
        assert_eq!(r2["permissionMode"], "allow_all_actions");

        let _ = control(&json!({ "action": "set_task_mode", "taskMode": prev_task }));
        let _ = control(&json!({ "action": "set_permission_mode", "permissionMode": prev_perm }));
    }

    #[test]
    fn set_anti_skip_mode_switches_cleanly_preserving_other_modes() {
        let (prev_perm, prev_task, prev_anti) = if let Ok(g) = runtime_state().lock() {
            (g.permission_mode.clone(), g.task_mode.clone(), g.anti_skip_mode.clone())
        } else {
            ("approve_actions".to_owned(), "isolated".to_owned(), "smart".to_owned())
        };

        let r1 = control(&json!({ "action": "set_anti_skip_mode", "antiSkipMode": "strict" })).unwrap();
        assert_eq!(r1["antiSkipMode"], "strict");
        let r2 = control(&json!({ "action": "set_anti_skip_mode", "mode": "remind_only" })).unwrap();
        assert_eq!(r2["antiSkipMode"], "remind_only");
        assert_eq!(r2["taskMode"], prev_task);

        let _ = control(&json!({ "action": "set_anti_skip_mode", "antiSkipMode": prev_anti }));
        let _ = control(&json!({ "action": "set_permission_mode", "permissionMode": prev_perm }));
    }
}
