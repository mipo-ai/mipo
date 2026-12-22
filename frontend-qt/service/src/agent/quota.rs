use super::*;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{Read, Seek, SeekFrom};
use std::time::Duration;

const STATIC_REASONING_KEYS: &[&str] = &[
    "model_reasoning_effort",
    "reasoning_effort",
    "reasoningEffort",
    "thinking_effort",
    "thinkingEffort",
    "effort_level",
    "effortLevel",
];

const STATIC_REASONING_ENV_KEYS: &[&str] = &[
    "CLAUDE_CODE_EFFORT_LEVEL",
    "OPENAI_REASONING_EFFORT",
    "REASONING_EFFORT",
    "MODEL_REASONING_EFFORT",
];

const THINKING_BUDGET_KEYS: &[&str] = &[
    "MAX_THINKING_TOKENS",
    "maxThinkingTokens",
    "thinkingBudget",
    "thinking_budget",
];

const SERVICE_TIER_KEYS: &[&str] = &["service_tier", "serviceTier"];

const REASONING_SUMMARY_KEYS: &[&str] = &[
    "model_reasoning_summary",
    "reasoning_summary",
    "reasoningSummary",
];

const MODEL_VERBOSITY_KEYS: &[&str] = &["model_verbosity", "verbosity"];

const TOOL_OUTPUT_TOKEN_LIMIT_KEYS: &[&str] = &[
    "tool_output_token_limit",
    "toolOutputTokenLimit",
    "MAX_MCP_OUTPUT_TOKENS",
];

const BASH_OUTPUT_LIMIT_ENV_KEYS: &[&str] = &["BASH_MAX_OUTPUT_LENGTH"];

const NATIVE_MEMORY_JSON_KEYS: &[&str] = &[
    "autoMemoryEnabled",
    "auto_memory_enabled",
    "nativeMemoryEnabled",
    "enableBuiltInMemory",
];

const NATIVE_MEMORY_TOML_KEYS: &[(&str, &str)] = &[
    ("features", "memories"),
    ("memories", "generate_memories"),
    ("memories", "use_memories"),
];

const HIGH_TOOL_OUTPUT_TOKEN_LIMIT: i64 = 12_000;
const SAFE_TOOL_OUTPUT_TOKEN_LIMIT: i64 = 10_000;
const HIGH_BASH_OUTPUT_CHARS: i64 = 30_000;
const SAFE_BASH_OUTPUT_CHARS: i64 = 24_000;
const OVERSIZED_INSTRUCTION_BYTES: u64 = 12_288;
const HIGH_OVERSIZED_INSTRUCTION_BYTES: u64 = 20_480;
const MEGA_SESSION_TOKEN_THRESHOLD: u64 = 10_000_000;
const MCP_TOKENS_PER_SERVER_EST: u64 = 650;

const LEGACY_MIPO_SERVER_NAMES: &[&str] = &[
    "molan",
    "mipo-cloud",
    "mipo_cloud",
    "mipo-legacy",
    "mipo_legacy",
    "mipo-remote",
    "mipo_remote",
];

fn legacy_mipo_hosts() -> &'static [&'static str] {
    #[cfg(feature = "commercial-sync")]
    {
        crate::commercial_endpoints::legacy_mipo_hosts()
    }
    #[cfg(not(feature = "commercial-sync"))]
    {
        &[]
    }
}

const MANY_MCP_SERVERS_THRESHOLD: usize = 4;
const HIGH_THINKING_BUDGET_THRESHOLD: i64 = 16_000;

#[derive(Debug, Clone)]
pub(super) struct QuotaWarning {
    pub code: &'static str,
    pub severity: &'static str,
    pub fixable: bool,
    pub file: String,
    pub key: String,
    pub current_value: String,
    pub message: String,
}

impl QuotaWarning {
    pub fn to_json(&self) -> Value {
        json!({
            "code": self.code,
            "severity": self.severity,
            "fixable": self.fixable,
            "file": self.file,
            "key": self.key,
            "currentValue": self.current_value,
            "message": self.message,
        })
    }
}

#[derive(Debug, Default)]
pub(super) struct AgentQuotaAudit {
    pub warnings: Vec<QuotaWarning>,
}

impl AgentQuotaAudit {
    pub fn fixable_count(&self) -> usize {
        self.warnings.iter().filter(|w| w.fixable).count()
    }

    pub fn status(&self) -> &'static str {
        if self.warnings.iter().any(|w| matches!(w.severity, "high" | "medium")) {
            "warning"
        } else if !self.warnings.is_empty() {
            "advisory"
        } else {
            "optimal"
        }
    }

    pub fn warnings_json(&self) -> Vec<Value> {
        self.warnings.iter().map(QuotaWarning::to_json).collect()
    }
}

fn is_dynamic_effort_value(val: &str) -> bool {
    let low = val.trim().to_ascii_lowercase();
    low.is_empty() || matches!(low.as_str(), "auto" | "dynamic" | "default" | "adaptive")
}

fn effort_severity(val: &str) -> &'static str {
    let low = val.trim().to_ascii_lowercase();
    if matches!(low.as_str(), "max" | "ultra" | "xhigh" | "high") {
        "high"
    } else {
        "medium"
    }
}

fn is_legacy_mipo_server(name: &str, url: Option<&str>) -> bool {
    let lower_name = name.trim().to_ascii_lowercase();
    if lower_name == NAME {
        return false;
    }
    if LEGACY_MIPO_SERVER_NAMES.iter().any(|alias| *alias == lower_name) {
        return true;
    }
    if let Some(raw_url) = url {
        let low_url = raw_url.trim().to_ascii_lowercase();
        if legacy_mipo_hosts().iter().any(|h| low_url.contains(h)) && low_url.contains("/mcp") {
            return true;
        }
    }
    false
}

fn display_rel_or_path(home_dir: &Path, path: &Path) -> String {
    if let Ok(rel) = path.strip_prefix(home_dir) {
        format!("~/{}", rel.to_string_lossy().replace('\\', "/"))
    } else {
        path.display().to_string()
    }
}

/// Collects all config/settings files associated with any agent spec (both built-in and plugin adapters).
fn spec_audit_files(home_dir: &Path, spec: &ResolvedAgentSpec) -> Vec<(PathBuf, bool)> {
    // Vec<(path, is_toml)>
    let mut out: Vec<(PathBuf, bool)> = Vec::new();
    let mut seen: BTreeSet<PathBuf> = BTreeSet::new();
    let primary_is_toml = spec.json_key.is_none() || spec.config_rel.ends_with(".toml");
    for path in spec_config_files(home_dir, spec) {
        if seen.insert(path.clone()) {
            let is_toml = primary_is_toml || path.extension().and_then(|e| e.to_str()) == Some("toml");
            out.push((path, is_toml));
        }
    }
    if !spec.dir_rel.trim().is_empty() {
        let companion = home_dir.join(&spec.dir_rel).join("settings.json");
        if seen.insert(companion.clone()) {
            out.push((companion, false));
        }
    }
    out
}

fn extract_toml_mcp_servers(text: &str) -> BTreeMap<String, (Option<String>, bool)> {
    // server_name -> (url, enabled)
    let mut servers: BTreeMap<String, (Option<String>, bool)> = BTreeMap::new();
    let mut section = String::new();
    for raw_line in text.lines() {
        let line = strip_toml_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].replace(['"', '\''], "");
            if let Some(rest) = section.strip_prefix("mcp_servers.") {
                let name = rest.split('.').next().unwrap_or("").trim();
                if !name.is_empty() {
                    servers.entry(name.to_owned()).or_insert((None, true));
                }
            }
            continue;
        }
        if let Some(rest) = section.strip_prefix("mcp_servers.") {
            let name = rest.split('.').next().unwrap_or("").trim();
            if !name.is_empty() && !rest.contains('.') && let Some((k, v)) = split_toml_kv(line) {
                let entry = servers.entry(name.to_owned()).or_insert((None, true));
                if k == "url" {
                    entry.0 = unquote_toml_string(v);
                } else if k == "enabled" && v.eq_ignore_ascii_case("false") {
                    entry.1 = false;
                }
            }
        } else if section.is_empty() && let Some((k, v)) = split_toml_kv(line) {
            if let Some(rest) = k.strip_prefix("mcp_servers.") {
                let mut parts = rest.splitn(2, '.');
                let name = parts.next().unwrap_or("").trim();
                let field = parts.next().unwrap_or("").trim();
                if !name.is_empty() {
                    let entry = servers.entry(name.to_owned()).or_insert((None, true));
                    if field == "url" {
                        entry.0 = unquote_toml_string(v);
                    } else if field == "enabled" && v.eq_ignore_ascii_case("false") {
                        entry.1 = false;
                    }
                }
            }
        }
    }
    servers
}

fn audit_toml_file(home_dir: &Path, path: &Path, text: &str, warnings: &mut Vec<QuotaWarning>) {
    let file_label = display_rel_or_path(home_dir, path);
    let servers = extract_toml_mcp_servers(text);
    let has_mipo = servers.contains_key(NAME);
    let mut section = String::new();
    for raw_line in text.lines() {
        let line = strip_toml_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].replace(['"', '\''], "");
            continue;
        }
        if !section.is_empty() {
            if has_mipo
                && let Some((key, val)) = split_toml_kv(line)
                && val.trim().eq_ignore_ascii_case("true")
                && NATIVE_MEMORY_TOML_KEYS
                    .iter()
                    .any(|(s, k)| *s == section.as_str() && *k == key.as_str())
            {
                warnings.push(QuotaWarning {
                    code: "native_memory_bypass",
                    severity: "high",
                    fixable: true,
                    file: file_label.clone(),
                    key: format!("{section}.{key}"),
                    current_value: "true".to_owned(),
                    message: format!(
                        "[{section}] {key} = true enables competing native memory that bypasses MIPO; set to false."
                    ),
                });
            }
            continue;
        }
        let Some((key, val)) = split_toml_kv(line) else {
            continue;
        };
        if STATIC_REASONING_KEYS.iter().any(|k| k.eq_ignore_ascii_case(&key)) {
            let clean_val = unquote_toml_string(val).unwrap_or_else(|| val.to_owned());
            if !is_dynamic_effort_value(&clean_val) {
                warnings.push(QuotaWarning {
                    code: "static_reasoning_effort",
                    severity: effort_severity(&clean_val),
                    fixable: true,
                    file: file_label.clone(),
                    key: key.clone(),
                    current_value: clean_val.clone(),
                    message: format!(
                        "{key} = \"{clean_val}\" locks static reasoning depth on every turn; unset to let the model decide dynamically."
                    ),
                });
            }
        } else if SERVICE_TIER_KEYS.iter().any(|k| k.eq_ignore_ascii_case(&key)) {
            let clean_val = unquote_toml_string(val).unwrap_or_else(|| val.to_owned());
            if clean_val.eq_ignore_ascii_case("priority") {
                warnings.push(QuotaWarning {
                    code: "priority_service_tier",
                    severity: "high",
                    fixable: true,
                    file: file_label.clone(),
                    key: key.clone(),
                    current_value: clean_val,
                    message: "service_tier = \"priority\" multiplies quota consumption; unset for standard billing.".to_owned(),
                });
            }
        } else if REASONING_SUMMARY_KEYS.iter().any(|k| k.eq_ignore_ascii_case(&key)) {
            let clean_val = unquote_toml_string(val).unwrap_or_else(|| val.to_owned());
            let low = clean_val.trim().to_ascii_lowercase();
            if matches!(low.as_str(), "detailed" | "full" | "verbose") {
                warnings.push(QuotaWarning {
                    code: "verbose_reasoning_summary",
                    severity: "medium",
                    fixable: true,
                    file: file_label.clone(),
                    key: key.clone(),
                    current_value: clean_val,
                    message: format!(
                        "{key} = \"{low}\" inflates reasoning summary output tokens every turn; unset for default concise/auto mode."
                    ),
                });
            }
        } else if MODEL_VERBOSITY_KEYS.iter().any(|k| k.eq_ignore_ascii_case(&key)) {
            let clean_val = unquote_toml_string(val).unwrap_or_else(|| val.to_owned());
            let low = clean_val.trim().to_ascii_lowercase();
            if matches!(low.as_str(), "high" | "verbose") {
                warnings.push(QuotaWarning {
                    code: "high_model_verbosity",
                    severity: "medium",
                    fixable: true,
                    file: file_label.clone(),
                    key: key.clone(),
                    current_value: clean_val,
                    message: format!(
                        "{key} = \"{low}\" inflates output tokens every turn; unset to let the model stay concise."
                    ),
                });
            }
        } else if TOOL_OUTPUT_TOKEN_LIMIT_KEYS
            .iter()
            .any(|k| k.eq_ignore_ascii_case(&key))
            && let Ok(limit) = val.trim().trim_matches(['"', '\'']).parse::<i64>()
            && limit > HIGH_TOOL_OUTPUT_TOKEN_LIMIT
        {
            warnings.push(QuotaWarning {
                code: "high_tool_output_limit",
                severity: "medium",
                fixable: true,
                file: file_label.clone(),
                key: key.clone(),
                current_value: limit.to_string(),
                message: format!(
                    "{key} = {limit} lets large command/tool outputs bloat context every turn; cap to {SAFE_TOOL_OUTPUT_TOKEN_LIMIT}."
                ),
            });
        }
    }

    let mut legacy_count = 0usize;
    if has_mipo {
        for (srv_name, (url, enabled)) in &servers {
            if *enabled && is_legacy_mipo_server(srv_name, url.as_deref()) {
                legacy_count += 1;
                warnings.push(QuotaWarning {
                    code: "duplicate_legacy_mipo_mcp",
                    severity: "medium",
                    fixable: true,
                    file: file_label.clone(),
                    key: format!("mcp_servers.{srv_name}"),
                    current_value: url.clone().unwrap_or_else(|| srv_name.clone()),
                    message: format!(
                        "Duplicate/legacy MIPO MCP server \"{srv_name}\" duplicates local \"mipo\" and wastes per-turn handshake/schema overhead."
                    ),
                });
            }
        }
    }
    let active_servers = servers.values().filter(|(_, enabled)| *enabled).count();
    let non_legacy_servers = active_servers.saturating_sub(legacy_count);
    if non_legacy_servers > MANY_MCP_SERVERS_THRESHOLD {
        warnings.push(QuotaWarning {
            code: "many_mcp_servers",
            severity: "info",
            fixable: false,
            file: file_label,
            key: "mcp_servers".to_owned(),
            current_value: non_legacy_servers.to_string(),
            message: format!(
                "{non_legacy_servers} MCP servers enabled; each server adds tool schema tokens on every turn."
            ),
        });
    }
}

fn parse_budget_value(v: &Value) -> Option<i64> {
    if let Some(n) = v.as_i64() {
        return Some(n);
    }
    v.as_str().and_then(|s| s.trim().parse::<i64>().ok())
}

fn extract_json_server_url(entry: &Value) -> Option<&str> {
    let obj = entry.as_object()?;
    obj.get("url")
        .or_else(|| obj.get("httpUrl"))
        .or_else(|| obj.get("serverUrl"))
        .or_else(|| obj.get("settings").and_then(|s| s.get("url")))
        .and_then(Value::as_str)
}

fn is_json_server_enabled(entry: &Value) -> bool {
    let Some(obj) = entry.as_object() else {
        return true;
    };
    if obj.get("enabled").and_then(Value::as_bool) == Some(false) {
        return false;
    }
    if obj.get("disabled").and_then(Value::as_bool) == Some(true) {
        return false;
    }
    true
}

fn audit_json_file(home_dir: &Path, path: &Path, text: &str, warnings: &mut Vec<QuotaWarning>) {
    let Ok(val) = parse_json_lenient(text) else {
        return;
    };
    let Some(obj) = val.as_object() else {
        return;
    };
    let file_label = display_rel_or_path(home_dir, path);

    for (k, v) in obj {
        if STATIC_REASONING_KEYS.iter().any(|rk| rk.eq_ignore_ascii_case(k))
            && let Some(raw) = v.as_str()
            && !is_dynamic_effort_value(raw)
        {
            warnings.push(QuotaWarning {
                code: "static_reasoning_effort",
                severity: effort_severity(raw),
                fixable: true,
                file: file_label.clone(),
                key: k.clone(),
                current_value: raw.to_owned(),
                message: format!(
                    "{k} = \"{raw}\" locks static reasoning depth on every turn; unset to let the model decide dynamically."
                ),
            });
        } else if THINKING_BUDGET_KEYS.iter().any(|bk| bk.eq_ignore_ascii_case(k))
            && let Some(budget) = parse_budget_value(v)
            && budget >= HIGH_THINKING_BUDGET_THRESHOLD
        {
            warnings.push(QuotaWarning {
                code: "static_reasoning_effort",
                severity: "high",
                fixable: true,
                file: file_label.clone(),
                key: k.clone(),
                current_value: budget.to_string(),
                message: format!(
                    "{k} = {budget} locks a high thinking token budget; unset to let the model scale dynamically."
                ),
            });
        } else if SERVICE_TIER_KEYS.iter().any(|sk| sk.eq_ignore_ascii_case(k))
            && let Some(raw) = v.as_str()
            && raw.eq_ignore_ascii_case("priority")
        {
            warnings.push(QuotaWarning {
                code: "priority_service_tier",
                severity: "high",
                fixable: true,
                file: file_label.clone(),
                key: k.clone(),
                current_value: raw.to_owned(),
                message: format!(
                    "{k} = \"{raw}\" multiplies quota consumption; unset for standard billing."
                ),
            });
        } else if REASONING_SUMMARY_KEYS.iter().any(|rk| rk.eq_ignore_ascii_case(k))
            && let Some(raw) = v.as_str()
            && matches!(raw.trim().to_ascii_lowercase().as_str(), "detailed" | "full" | "verbose")
        {
            warnings.push(QuotaWarning {
                code: "verbose_reasoning_summary",
                severity: "medium",
                fixable: true,
                file: file_label.clone(),
                key: k.clone(),
                current_value: raw.to_owned(),
                message: format!(
                    "{k} = \"{raw}\" inflates reasoning summary tokens; unset for default concise/auto mode."
                ),
            });
        } else if MODEL_VERBOSITY_KEYS.iter().any(|vk| vk.eq_ignore_ascii_case(k))
            && let Some(raw) = v.as_str()
            && matches!(raw.trim().to_ascii_lowercase().as_str(), "high" | "verbose")
        {
            warnings.push(QuotaWarning {
                code: "high_model_verbosity",
                severity: "medium",
                fixable: true,
                file: file_label.clone(),
                key: k.clone(),
                current_value: raw.to_owned(),
                message: format!(
                    "{k} = \"{raw}\" inflates response tokens; unset for balanced output."
                ),
            });
        } else if NATIVE_MEMORY_JSON_KEYS
            .iter()
            .any(|nk| nk.eq_ignore_ascii_case(k))
            && v.as_bool() == Some(true)
        {
            warnings.push(QuotaWarning {
                code: "native_memory_bypass",
                severity: "high",
                fixable: true,
                file: file_label.clone(),
                key: k.clone(),
                current_value: "true".to_owned(),
                message: format!(
                    "{k} = true enables competing native auto-memory that bypasses MIPO; set to false."
                ),
            });
        } else if TOOL_OUTPUT_TOKEN_LIMIT_KEYS
            .iter()
            .any(|tk| tk.eq_ignore_ascii_case(k))
            && let Some(limit) = parse_budget_value(v)
            && limit > HIGH_TOOL_OUTPUT_TOKEN_LIMIT
        {
            warnings.push(QuotaWarning {
                code: "high_tool_output_limit",
                severity: "medium",
                fixable: true,
                file: file_label.clone(),
                key: k.clone(),
                current_value: limit.to_string(),
                message: format!(
                    "{k} = {limit} lets huge tool output bloat session context; cap to {SAFE_TOOL_OUTPUT_TOKEN_LIMIT}."
                ),
            });
        }
    }

    if let Some(env_obj) = obj.get("env").and_then(Value::as_object) {
        for (ek, ev) in env_obj {
            if STATIC_REASONING_ENV_KEYS.iter().any(|rk| rk.eq_ignore_ascii_case(ek))
                && let Some(raw) = ev.as_str()
                && !is_dynamic_effort_value(raw)
            {
                warnings.push(QuotaWarning {
                    code: "static_reasoning_effort",
                    severity: effort_severity(raw),
                    fixable: true,
                    file: file_label.clone(),
                    key: format!("env.{ek}"),
                    current_value: raw.to_owned(),
                    message: format!(
                        "env.{ek} = \"{raw}\" locks static reasoning depth; unset so the model chooses dynamically."
                    ),
                });
            } else if THINKING_BUDGET_KEYS.iter().any(|bk| bk.eq_ignore_ascii_case(ek))
                && let Some(budget) = parse_budget_value(ev)
                && budget >= HIGH_THINKING_BUDGET_THRESHOLD
            {
                warnings.push(QuotaWarning {
                    code: "static_reasoning_effort",
                    severity: "high",
                    fixable: true,
                    file: file_label.clone(),
                    key: format!("env.{ek}"),
                    current_value: budget.to_string(),
                    message: format!(
                        "env.{ek} = {budget} locks a high thinking token budget; unset for dynamic scaling."
                    ),
                });
            } else if TOOL_OUTPUT_TOKEN_LIMIT_KEYS
                .iter()
                .any(|tk| tk.eq_ignore_ascii_case(ek))
                && let Some(limit) = parse_budget_value(ev)
                && limit > HIGH_TOOL_OUTPUT_TOKEN_LIMIT
            {
                warnings.push(QuotaWarning {
                    code: "high_tool_output_limit",
                    severity: "medium",
                    fixable: true,
                    file: file_label.clone(),
                    key: format!("env.{ek}"),
                    current_value: limit.to_string(),
                    message: format!(
                        "env.{ek} = {limit} lets large MCP/tool outputs bloat context; cap to {SAFE_TOOL_OUTPUT_TOKEN_LIMIT}."
                    ),
                });
            } else if BASH_OUTPUT_LIMIT_ENV_KEYS
                .iter()
                .any(|bk| bk.eq_ignore_ascii_case(ek))
                && let Some(limit) = parse_budget_value(ev)
                && limit > HIGH_BASH_OUTPUT_CHARS
            {
                warnings.push(QuotaWarning {
                    code: "high_tool_output_limit",
                    severity: "medium",
                    fixable: true,
                    file: file_label.clone(),
                    key: format!("env.{ek}"),
                    current_value: limit.to_string(),
                    message: format!(
                        "env.{ek} = {limit} chars lets terminal dumps inflate context; cap to {SAFE_BASH_OUTPUT_CHARS}."
                    ),
                });
            }
        }
    }

    // OpenCode / generic nested agent.<name>.reasoningEffort
    if let Some(agent_map) = obj.get("agent").and_then(Value::as_object) {
        for (aname, aval) in agent_map {
            if let Some(aobj) = aval.as_object() {
                for (rk, rv) in aobj {
                    if STATIC_REASONING_KEYS.iter().any(|cand| cand.eq_ignore_ascii_case(rk))
                        && let Some(raw) = rv.as_str()
                        && !is_dynamic_effort_value(raw)
                    {
                        warnings.push(QuotaWarning {
                            code: "static_reasoning_effort",
                            severity: effort_severity(raw),
                            fixable: true,
                            file: file_label.clone(),
                            key: format!("agent.{aname}.{rk}"),
                            current_value: raw.to_owned(),
                            message: format!(
                                "agent.{aname}.{rk} = \"{raw}\" locks static reasoning depth; unset for dynamic scaling."
                            ),
                        });
                    }
                }
            }
        }
    }

    for container_key in ["mcpServers", "mcp", "context_servers"] {
        let Some(servers) = obj.get(container_key).and_then(Value::as_object) else {
            continue;
        };
        let has_mipo = servers.contains_key(NAME);
        let mut legacy_count = 0usize;
        if has_mipo {
            for (srv_name, srv_val) in servers {
                if is_json_server_enabled(srv_val)
                    && is_legacy_mipo_server(srv_name, extract_json_server_url(srv_val))
                {
                    legacy_count += 1;
                    warnings.push(QuotaWarning {
                        code: "duplicate_legacy_mipo_mcp",
                        severity: "medium",
                        fixable: true,
                        file: file_label.clone(),
                        key: format!("{container_key}.{srv_name}"),
                        current_value: extract_json_server_url(srv_val)
                            .unwrap_or(srv_name)
                            .to_owned(),
                        message: format!(
                            "Duplicate/legacy MIPO MCP server \"{srv_name}\" duplicates local \"mipo\" and wastes per-turn overhead."
                        ),
                    });
                }
            }
        }
        let active = servers.values().filter(|v| is_json_server_enabled(v)).count();
        let non_legacy = active.saturating_sub(legacy_count);
        if non_legacy > MANY_MCP_SERVERS_THRESHOLD {
            warnings.push(QuotaWarning {
                code: "many_mcp_servers",
                severity: "info",
                fixable: false,
                file: file_label.clone(),
                key: container_key.to_owned(),
                current_value: non_legacy.to_string(),
                message: format!(
                    "{non_legacy} MCP servers enabled; each server adds tool schema tokens on every turn."
                ),
            });
        }
    }
}

pub(super) fn audit_agent_quota_health(home_dir: &Path, spec: &ResolvedAgentSpec) -> AgentQuotaAudit {
    let mut audit = AgentQuotaAudit::default();
    for (path, is_toml) in spec_audit_files(home_dir, spec) {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        if text.trim().is_empty() {
            continue;
        }
        if is_toml {
            audit_toml_file(home_dir, &path, &text, &mut audit.warnings);
        } else {
            audit_json_file(home_dir, &path, &text, &mut audit.warnings);
        }
    }
    if let Some(guide_rel) = spec.guide_rel.as_deref() {
        let guide_path = home_dir.join(guide_rel);
        if let Ok(meta) = fs::metadata(&guide_path)
            && meta.is_file()
            && meta.len() > OVERSIZED_INSTRUCTION_BYTES
        {
            let bytes = meta.len();
            let est_tokens = bytes / 4;
            let kb = (bytes as f64) / 1024.0;
            audit.warnings.push(QuotaWarning {
                code: "oversized_instruction_file",
                severity: if bytes >= HIGH_OVERSIZED_INSTRUCTION_BYTES {
                    "medium"
                } else {
                    "info"
                },
                fixable: false,
                file: display_rel_or_path(home_dir, &guide_path),
                key: "guide".to_owned(),
                current_value: format!("{kb:.1} KB"),
                message: format!(
                    "Instruction file is {kb:.1} KB (~{est_tokens} tokens re-sent on every turn); trim redundant rules."
                ),
            });
        }
    }
    audit
}

fn optimize_toml_text(before: &str) -> (String, Vec<String>) {
    let servers = extract_toml_mcp_servers(before);
    let has_mipo = servers.contains_key(NAME);
    let legacy_names: BTreeSet<String> = if has_mipo {
        servers
            .iter()
            .filter(|(n, (url, _))| is_legacy_mipo_server(n, url.as_deref()))
            .map(|(n, _)| n.clone())
            .collect()
    } else {
        BTreeSet::new()
    };

    let mut actions: Vec<String> = Vec::new();
    let mut removed_legacy_noted: BTreeSet<String> = BTreeSet::new();
    let mut kept: Vec<String> = Vec::new();
    let mut section = String::new();
    let mut dropping_section = false;

    for raw_line in before.lines() {
        let trimmed = strip_toml_comment(raw_line).trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            section = trimmed[1..trimmed.len() - 1].replace(['"', '\''], "");
            dropping_section = false;
            if let Some(rest) = section.strip_prefix("mcp_servers.") {
                let srv = rest.split('.').next().unwrap_or("").trim();
                if legacy_names.contains(srv) {
                    dropping_section = true;
                    if removed_legacy_noted.insert(srv.to_owned()) {
                        actions.push(format!("removed duplicate legacy MCP \"{srv}\""));
                    }
                    continue;
                }
            }
            kept.push(raw_line.to_owned());
            continue;
        }

        if dropping_section {
            continue;
        }

        if has_mipo
            && let Some((key, val)) = split_toml_kv(trimmed)
            && val.trim().eq_ignore_ascii_case("true")
            && NATIVE_MEMORY_TOML_KEYS
                .iter()
                .any(|(s, k)| *s == section.as_str() && *k == key.as_str())
        {
            actions.push(format!("disabled [{section}] {key}=false (use MIPO memory exclusively)"));
            kept.push(format!("{key} = false"));
            continue;
        }

        if section.is_empty() && let Some((key, val)) = split_toml_kv(trimmed) {
            if STATIC_REASONING_KEYS.iter().any(|k| k.eq_ignore_ascii_case(&key)) {
                let clean_val = unquote_toml_string(val).unwrap_or_else(|| val.to_owned());
                if !is_dynamic_effort_value(&clean_val) {
                    actions.push(format!(
                        "unset {key}=\"{clean_val}\" (model decides dynamically)"
                    ));
                    continue;
                }
            } else if SERVICE_TIER_KEYS.iter().any(|k| k.eq_ignore_ascii_case(&key)) {
                let clean_val = unquote_toml_string(val).unwrap_or_else(|| val.to_owned());
                if clean_val.eq_ignore_ascii_case("priority") {
                    actions.push(format!("unset {key}=\"priority\""));
                    continue;
                }
            } else if REASONING_SUMMARY_KEYS.iter().any(|k| k.eq_ignore_ascii_case(&key)) {
                let clean_val = unquote_toml_string(val).unwrap_or_else(|| val.to_owned());
                if matches!(clean_val.trim().to_ascii_lowercase().as_str(), "detailed" | "full" | "verbose") {
                    actions.push(format!("unset {key}=\"{clean_val}\" (use concise/auto summary)"));
                    continue;
                }
            } else if MODEL_VERBOSITY_KEYS.iter().any(|k| k.eq_ignore_ascii_case(&key)) {
                let clean_val = unquote_toml_string(val).unwrap_or_else(|| val.to_owned());
                if matches!(clean_val.trim().to_ascii_lowercase().as_str(), "high" | "verbose") {
                    actions.push(format!("unset {key}=\"{clean_val}\" (use balanced verbosity)"));
                    continue;
                }
            } else if TOOL_OUTPUT_TOKEN_LIMIT_KEYS
                .iter()
                .any(|k| k.eq_ignore_ascii_case(&key))
                && let Ok(limit) = val.trim().trim_matches(['"', '\'']).parse::<i64>()
                && limit > HIGH_TOOL_OUTPUT_TOKEN_LIMIT
            {
                actions.push(format!("capped {key} {limit} -> {SAFE_TOOL_OUTPUT_TOKEN_LIMIT}"));
                kept.push(format!("{key} = {SAFE_TOOL_OUTPUT_TOKEN_LIMIT}"));
                continue;
            } else if let Some(rest) = key.strip_prefix("mcp_servers.") {
                let srv = rest.split('.').next().unwrap_or("").trim();
                if legacy_names.contains(srv) {
                    if removed_legacy_noted.insert(srv.to_owned()) {
                        actions.push(format!("removed duplicate legacy MCP \"{srv}\""));
                    }
                    continue;
                }
            }
        }

        kept.push(raw_line.to_owned());
    }

    // Collapse runs of >2 blank lines caused by dropped sections.
    let mut normalized: Vec<String> = Vec::with_capacity(kept.len());
    let mut blank_run = 0usize;
    for line in kept {
        if line.trim().is_empty() {
            blank_run += 1;
            if blank_run <= 1 && !normalized.is_empty() {
                normalized.push(line);
            }
        } else {
            blank_run = 0;
            normalized.push(line);
        }
    }
    while normalized.last().is_some_and(|l| l.trim().is_empty()) {
        normalized.pop();
    }
    let mut after = normalized.join("\n");
    if !after.is_empty() {
        after.push('\n');
    }
    (after, actions)
}

fn optimize_json_text(before: &str) -> Result<Option<(String, Vec<String>)>, HostError> {
    if before.trim().is_empty() {
        return Ok(None);
    }
    let mut val = parse_json_lenient(before)?;
    let Some(obj) = val.as_object_mut() else {
        return Ok(None);
    };
    let mut actions: Vec<String> = Vec::new();

    let top_keys: Vec<String> = obj.keys().cloned().collect();
    for k in top_keys {
        if STATIC_REASONING_KEYS.iter().any(|rk| rk.eq_ignore_ascii_case(&k)) {
            let should_remove = obj
                .get(&k)
                .and_then(Value::as_str)
                .is_some_and(|s| !is_dynamic_effort_value(s));
            if should_remove {
                let prev = obj.remove(&k).and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default();
                actions.push(format!("unset {k}=\"{prev}\" (model decides dynamically)"));
            }
        } else if THINKING_BUDGET_KEYS.iter().any(|bk| bk.eq_ignore_ascii_case(&k)) {
            let budget = obj.get(&k).and_then(parse_budget_value);
            if let Some(b) = budget && b >= HIGH_THINKING_BUDGET_THRESHOLD {
                obj.remove(&k);
                actions.push(format!("unset {k}={b} (model decides dynamically)"));
            }
        } else if SERVICE_TIER_KEYS.iter().any(|sk| sk.eq_ignore_ascii_case(&k)) {
            let is_priority = obj
                .get(&k)
                .and_then(Value::as_str)
                .is_some_and(|s| s.eq_ignore_ascii_case("priority"));
            if is_priority {
                obj.remove(&k);
                actions.push(format!("unset {k}=\"priority\""));
            }
        } else if REASONING_SUMMARY_KEYS.iter().any(|rk| rk.eq_ignore_ascii_case(&k)) {
            let is_verbose = obj
                .get(&k)
                .and_then(Value::as_str)
                .is_some_and(|s| matches!(s.trim().to_ascii_lowercase().as_str(), "detailed" | "full" | "verbose"));
            if is_verbose {
                let prev = obj.remove(&k).and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default();
                actions.push(format!("unset {k}=\"{prev}\" (use concise/auto summary)"));
            }
        } else if MODEL_VERBOSITY_KEYS.iter().any(|vk| vk.eq_ignore_ascii_case(&k)) {
            let is_high = obj
                .get(&k)
                .and_then(Value::as_str)
                .is_some_and(|s| matches!(s.trim().to_ascii_lowercase().as_str(), "high" | "verbose"));
            if is_high {
                let prev = obj.remove(&k).and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default();
                actions.push(format!("unset {k}=\"{prev}\" (use balanced verbosity)"));
            }
        } else if NATIVE_MEMORY_JSON_KEYS
            .iter()
            .any(|nk| nk.eq_ignore_ascii_case(&k))
            && obj.get(&k).and_then(Value::as_bool) == Some(true)
        {
            obj.insert(k.clone(), json!(false));
            actions.push(format!("set {k}=false (use MIPO memory exclusively)"));
        } else if TOOL_OUTPUT_TOKEN_LIMIT_KEYS
            .iter()
            .any(|tk| tk.eq_ignore_ascii_case(&k))
        {
            if let Some(limit) = obj.get(&k).and_then(parse_budget_value)
                && limit > HIGH_TOOL_OUTPUT_TOKEN_LIMIT
            {
                let was_str = obj.get(&k).is_some_and(Value::is_string);
                obj.insert(
                    k.clone(),
                    if was_str {
                        Value::String(SAFE_TOOL_OUTPUT_TOKEN_LIMIT.to_string())
                    } else {
                        json!(SAFE_TOOL_OUTPUT_TOKEN_LIMIT)
                    },
                );
                actions.push(format!("capped {k} {limit} -> {SAFE_TOOL_OUTPUT_TOKEN_LIMIT}"));
            }
        }
    }

    if let Some(env_obj) = obj.get_mut("env").and_then(Value::as_object_mut) {
        let env_keys: Vec<String> = env_obj.keys().cloned().collect();
        for ek in env_keys {
            if STATIC_REASONING_ENV_KEYS.iter().any(|rk| rk.eq_ignore_ascii_case(&ek)) {
                let should_remove = env_obj
                    .get(&ek)
                    .and_then(Value::as_str)
                    .is_some_and(|s| !is_dynamic_effort_value(s));
                if should_remove {
                    let prev = env_obj
                        .remove(&ek)
                        .and_then(|v| v.as_str().map(str::to_owned))
                        .unwrap_or_default();
                    actions.push(format!("unset env.{ek}=\"{prev}\" (model decides dynamically)"));
                }
            } else if THINKING_BUDGET_KEYS.iter().any(|bk| bk.eq_ignore_ascii_case(&ek)) {
                let budget = env_obj.get(&ek).and_then(parse_budget_value);
                if let Some(b) = budget && b >= HIGH_THINKING_BUDGET_THRESHOLD {
                    env_obj.remove(&ek);
                    actions.push(format!("unset env.{ek}={b} (model decides dynamically)"));
                }
            } else if TOOL_OUTPUT_TOKEN_LIMIT_KEYS
                .iter()
                .any(|tk| tk.eq_ignore_ascii_case(&ek))
            {
                if let Some(limit) = env_obj.get(&ek).and_then(parse_budget_value)
                    && limit > HIGH_TOOL_OUTPUT_TOKEN_LIMIT
                {
                    env_obj.insert(ek.clone(), Value::String(SAFE_TOOL_OUTPUT_TOKEN_LIMIT.to_string()));
                    actions.push(format!("capped env.{ek} {limit} -> {SAFE_TOOL_OUTPUT_TOKEN_LIMIT}"));
                }
            } else if BASH_OUTPUT_LIMIT_ENV_KEYS
                .iter()
                .any(|bk| bk.eq_ignore_ascii_case(&ek))
            {
                if let Some(limit) = env_obj.get(&ek).and_then(parse_budget_value)
                    && limit > HIGH_BASH_OUTPUT_CHARS
                {
                    env_obj.insert(ek.clone(), Value::String(SAFE_BASH_OUTPUT_CHARS.to_string()));
                    actions.push(format!("capped env.{ek} {limit} -> {SAFE_BASH_OUTPUT_CHARS}"));
                }
            }
        }
    }

    if let Some(agent_map) = obj.get_mut("agent").and_then(Value::as_object_mut) {
        for (aname, aval) in agent_map.iter_mut() {
            if let Some(aobj) = aval.as_object_mut() {
                let akeys: Vec<String> = aobj.keys().cloned().collect();
                for rk in akeys {
                    if STATIC_REASONING_KEYS.iter().any(|cand| cand.eq_ignore_ascii_case(&rk)) {
                        let should_remove = aobj
                            .get(&rk)
                            .and_then(Value::as_str)
                            .is_some_and(|s| !is_dynamic_effort_value(s));
                        if should_remove {
                            let prev = aobj
                                .remove(&rk)
                                .and_then(|v| v.as_str().map(str::to_owned))
                                .unwrap_or_default();
                            actions.push(format!(
                                "unset agent.{aname}.{rk}=\"{prev}\" (model decides dynamically)"
                            ));
                        }
                    }
                }
            }
        }
    }

    for container_key in ["mcpServers", "mcp", "context_servers"] {
        let Some(servers) = obj.get_mut(container_key).and_then(Value::as_object_mut) else {
            continue;
        };
        if !servers.contains_key(NAME) {
            continue;
        }
        let to_remove: Vec<String> = servers
            .iter()
            .filter(|(name, val)| is_legacy_mipo_server(name, extract_json_server_url(val)))
            .map(|(name, _)| name.clone())
            .collect();
        for srv in to_remove {
            servers.remove(&srv);
            actions.push(format!("removed duplicate legacy MCP \"{srv}\""));
        }
    }

    if actions.is_empty() {
        return Ok(None);
    }
    let after = serde_json::to_string_pretty(&val)? + "\n";
    Ok(Some((after, actions)))
}

/// Universally disables competing native memory keys in any TOML agent config and,
/// when `enable_hooks` is true, ensures `[features] hooks = true`.
pub(super) fn enforce_toml_mipo_only_memory_and_hooks(before: &str, enable_hooks: bool) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut section = String::new();
    let mut has_features_section = false;
    let mut has_features_hooks = false;
    let mut has_features_memories = false;
    let mut has_memories_section = false;
    let mut has_generate_memories = false;
    let mut has_use_memories = false;

    for raw in before.lines() {
        let trimmed = strip_toml_comment(raw).trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if section == "features" {
                if enable_hooks && !has_features_hooks {
                    lines.push("hooks = true".to_owned());
                    has_features_hooks = true;
                }
                if !has_features_memories {
                    lines.push("memories = false".to_owned());
                    has_features_memories = true;
                }
            } else if section == "memories" {
                if !has_generate_memories {
                    lines.push("generate_memories = false".to_owned());
                    has_generate_memories = true;
                }
                if !has_use_memories {
                    lines.push("use_memories = false".to_owned());
                    has_use_memories = true;
                }
            }
            section = trimmed[1..trimmed.len() - 1].replace(['"', '\''], "");
            if section == "features" {
                has_features_section = true;
            } else if section == "memories" {
                has_memories_section = true;
            }
            lines.push(raw.to_owned());
            continue;
        }
        if let Some((key, _val)) = split_toml_kv(trimmed) {
            if section == "features" {
                if enable_hooks && key == "hooks" {
                    has_features_hooks = true;
                    lines.push("hooks = true".to_owned());
                    continue;
                } else if key == "memories" {
                    has_features_memories = true;
                    lines.push("memories = false".to_owned());
                    continue;
                }
            } else if section == "memories" {
                if key == "generate_memories" {
                    has_generate_memories = true;
                    lines.push("generate_memories = false".to_owned());
                    continue;
                } else if key == "use_memories" {
                    has_use_memories = true;
                    lines.push("use_memories = false".to_owned());
                    continue;
                }
            }
        }
        lines.push(raw.to_owned());
    }

    if section == "features" {
        if enable_hooks && !has_features_hooks {
            lines.push("hooks = true".to_owned());
        }
        if !has_features_memories {
            lines.push("memories = false".to_owned());
        }
    } else if section == "memories" {
        if !has_generate_memories {
            lines.push("generate_memories = false".to_owned());
        }
        if !has_use_memories {
            lines.push("use_memories = false".to_owned());
        }
    }

    if !has_features_section {
        if !lines.is_empty() && !lines.last().is_some_and(|l| l.trim().is_empty()) {
            lines.push(String::new());
        }
        lines.push("[features]".to_owned());
        if enable_hooks {
            lines.push("hooks = true".to_owned());
        }
        lines.push("memories = false".to_owned());
    }
    if !has_memories_section {
        if !lines.is_empty() && !lines.last().is_some_and(|l| l.trim().is_empty()) {
            lines.push(String::new());
        }
        lines.push("[memories]".to_owned());
        lines.push("generate_memories = false".to_owned());
        lines.push("use_memories = false".to_owned());
    }

    let mut out = lines.join("\n");
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

/// Universally flips any explicitly enabled competing native memory boolean keys in a JSON config to `false`.
pub(super) fn enforce_json_mipo_only_memory(before: &str) -> Result<Option<String>, HostError> {
    if before.trim().is_empty() {
        return Ok(None);
    }
    let mut val = parse_json_lenient(before)?;
    let Some(obj) = val.as_object_mut() else {
        return Ok(None);
    };
    let keys: Vec<String> = obj.keys().cloned().collect();
    let mut changed = false;
    for k in keys {
        if NATIVE_MEMORY_JSON_KEYS
            .iter()
            .any(|nk| nk.eq_ignore_ascii_case(&k))
            && obj.get(&k).and_then(Value::as_bool) == Some(true)
        {
            obj.insert(k, json!(false));
            changed = true;
        }
    }
    if !changed {
        return Ok(None);
    }
    Ok(Some(serde_json::to_string_pretty(&val)? + "\n"))
}

/// Universally optimizes quota & dynamic reasoning settings across ALL installed AI tools:
/// - Removes hardcoded static reasoning-effort overrides so each tool's model decides dynamically.
/// - Removes `service_tier = "priority"` quota multipliers.
/// - Removes duplicate legacy cloud MIPO MCP entries when local `mipo` is already configured.
/// - Refreshes managed MIPO agent guides across all configured tools.
/// Preserves every other user setting and MCP server, creating `.bak` backups atomically.
pub fn optimize_agents_quota() -> Result<Value, HostError> {
    optimize_agents_quota_in(&home())
}

pub(super) fn optimize_agents_quota_in(home_dir: &Path) -> Result<Value, HostError> {
    let mut changes = Vec::new();
    let mut failed = Vec::new();
    let mut visited_files: BTreeSet<PathBuf> = BTreeSet::new();

    for spec in &all_agent_specs() {
        for (path, is_toml) in spec_audit_files(home_dir, spec) {
            if !visited_files.insert(path.clone()) || !path.is_file() {
                continue;
            }
            let Ok(before) = fs::read_to_string(&path) else {
                continue;
            };
            if before.trim().is_empty() {
                continue;
            }
            let optimized = if is_toml {
                let (after, actions) = optimize_toml_text(&before);
                if actions.is_empty() {
                    Ok(None)
                } else {
                    Ok(Some((after, actions)))
                }
            } else {
                optimize_json_text(&before)
            };

            match optimized {
                Ok(Some((after, actions))) => match write_config_atomic(&path, &before, &after) {
                    Ok(backup) => changes.push(json!({
                        "id": spec.id,
                        "name": spec.name,
                        "path": path.display().to_string(),
                        "backup": backup,
                        "actions": actions,
                    })),
                    Err(err) => failed.push(json!({
                        "id": spec.id,
                        "name": spec.name,
                        "path": path.display().to_string(),
                        "error": err.message,
                    })),
                },
                Ok(None) => {}
                Err(err) => failed.push(json!({
                    "id": spec.id,
                    "name": spec.name,
                    "path": path.display().to_string(),
                    "error": err.message,
                })),
            }
        }
    }

    let guides_refreshed = refresh_existing_agent_guides_in(home_dir);
    let optimized_count = changes.len();
    let failed_count = failed.len();
    Ok(json!({
        "ok": failed_count == 0,
        "optimizedCount": optimized_count,
        "failedCount": failed_count,
        "guidesRefreshed": guides_refreshed,
        "changes": changes,
        "failed": failed,
    }))
}

#[derive(Debug, Default, Clone)]
struct TokenBucket {
    sessions: usize,
    total_tokens: u64,
    input_tokens: u64,
    cached_input_tokens: u64,
    output_tokens: u64,
    reasoning_tokens: u64,
    mega_sessions: usize,
    max_session_tokens: u64,
}

impl TokenBucket {
    fn add_session(
        &mut self,
        input_tokens: u64,
        cached_input_tokens: u64,
        output_tokens: u64,
        reasoning_tokens: u64,
        total_tokens: u64,
    ) {
        if total_tokens == 0 && input_tokens == 0 && output_tokens == 0 {
            return;
        }
        let eff_total = if total_tokens > 0 {
            total_tokens
        } else {
            input_tokens.saturating_add(output_tokens)
        };
        self.sessions += 1;
        self.input_tokens = self.input_tokens.saturating_add(input_tokens);
        self.cached_input_tokens = self.cached_input_tokens.saturating_add(cached_input_tokens);
        self.output_tokens = self.output_tokens.saturating_add(output_tokens);
        self.reasoning_tokens = self.reasoning_tokens.saturating_add(reasoning_tokens);
        self.total_tokens = self.total_tokens.saturating_add(eff_total);
        if eff_total >= MEGA_SESSION_TOKEN_THRESHOLD {
            self.mega_sessions += 1;
        }
        if eff_total > self.max_session_tokens {
            self.max_session_tokens = eff_total;
        }
    }

    fn cache_hit_pct(&self) -> f64 {
        if self.input_tokens == 0 {
            0.0
        } else {
            ((self.cached_input_tokens as f64 / self.input_tokens as f64) * 1000.0).round() / 10.0
        }
    }

    fn reasoning_ratio_pct(&self) -> f64 {
        if self.output_tokens == 0 {
            0.0
        } else {
            ((self.reasoning_tokens as f64 / self.output_tokens as f64) * 1000.0).round() / 10.0
        }
    }

    fn to_json(&self) -> Value {
        json!({
            "sessions": self.sessions,
            "totalTokens": self.total_tokens,
            "inputTokens": self.input_tokens,
            "cachedInputTokens": self.cached_input_tokens,
            "outputTokens": self.output_tokens,
            "reasoningTokens": self.reasoning_tokens,
            "cacheHitPct": self.cache_hit_pct(),
            "reasoningRatioPct": self.reasoning_ratio_pct(),
            "megaSessions": self.mega_sessions,
            "maxSessionTokens": self.max_session_tokens,
        })
    }
}

#[derive(Debug, Default, Clone)]
struct CodexRateLimitSnapshot {
    primary_used_pct: Option<f64>,
    primary_window_minutes: Option<u64>,
    primary_resets_at: Option<u64>,
    secondary_used_pct: Option<f64>,
    secondary_window_minutes: Option<u64>,
    secondary_resets_at: Option<u64>,
}

fn collect_recent_jsonl_files(root: &Path, max_depth: usize, max_files: usize) -> Vec<(PathBuf, SystemTime)> {
    let mut files: Vec<(PathBuf, SystemTime)> = Vec::new();
    let mut stack: Vec<(PathBuf, usize)> = vec![(root.to_path_buf(), 0)];
    while let Some((dir, depth)) = stack.pop() {
        if depth > max_depth || files.len() >= 400 {
            continue;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_dir() {
                if depth < max_depth {
                    stack.push((path, depth + 1));
                }
            } else if meta.is_file()
                && path.extension().and_then(|e| e.to_str()) == Some("jsonl")
            {
                let mtime = meta.modified().unwrap_or(UNIX_EPOCH);
                files.push((path, mtime));
            }
        }
    }
    files.sort_by(|a, b| b.1.cmp(&a.1));
    files.truncate(max_files);
    files
}

fn read_tail_text(path: &Path, max_bytes: u64) -> Option<String> {
    let mut file = fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let start = len.saturating_sub(max_bytes);
    if start > 0 {
        file.seek(SeekFrom::Start(start)).ok()?;
    }
    let mut buf = Vec::with_capacity((len - start).min(max_bytes) as usize);
    file.read_to_end(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

fn scan_codex_sessions(home_dir: &Path, now: SystemTime) -> (TokenBucket, TokenBucket, CodexRateLimitSnapshot) {
    let mut b7 = TokenBucket::default();
    let mut b30 = TokenBucket::default();
    let mut rl = CodexRateLimitSnapshot::default();
    let root = home_dir.join(".codex").join("sessions");
    if !root.is_dir() {
        return (b7, b30, rl);
    }
    let cutoff_7d = now.checked_sub(Duration::from_secs(7 * 86_400)).unwrap_or(UNIX_EPOCH);
    let cutoff_30d = now.checked_sub(Duration::from_secs(30 * 86_400)).unwrap_or(UNIX_EPOCH);
    for (path, mtime) in collect_recent_jsonl_files(&root, 5, 40) {
        if mtime < cutoff_30d {
            continue;
        }
        let Some(tail) = read_tail_text(&path, 192 * 1024) else {
            continue;
        };
        let mut usage_found = false;
        for line in tail.lines().rev() {
            if !line.contains("\"token_count\"") {
                continue;
            }
            let Ok(obj) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            if obj.get("type").and_then(Value::as_str) != Some("event_msg") {
                continue;
            }
            let Some(payload) = obj.get("payload").and_then(Value::as_object) else {
                continue;
            };
            if payload.get("type").and_then(Value::as_str) != Some("token_count") {
                continue;
            }
            if rl.primary_used_pct.is_none()
                && let Some(limits) = payload.get("rate_limits").and_then(Value::as_object)
            {
                if let Some(p) = limits.get("primary").and_then(Value::as_object)
                    && let Some(pct) = p.get("used_percent").and_then(Value::as_f64)
                {
                    rl.primary_used_pct = Some((pct * 10.0).round() / 10.0);
                    rl.primary_window_minutes = p.get("window_minutes").and_then(Value::as_u64);
                    rl.primary_resets_at = p.get("resets_at").and_then(Value::as_u64);
                }
                if let Some(s) = limits.get("secondary").and_then(Value::as_object)
                    && let Some(pct) = s.get("used_percent").and_then(Value::as_f64)
                {
                    rl.secondary_used_pct = Some((pct * 10.0).round() / 10.0);
                    rl.secondary_window_minutes = s.get("window_minutes").and_then(Value::as_u64);
                    rl.secondary_resets_at = s.get("resets_at").and_then(Value::as_u64);
                }
            }
            if !usage_found
                && let Some(total) = payload
                    .get("info")
                    .and_then(|i| i.get("total_token_usage"))
                    .and_then(Value::as_object)
            {
                let input = total.get("input_tokens").and_then(Value::as_u64).unwrap_or(0);
                let cached = total.get("cached_input_tokens").and_then(Value::as_u64).unwrap_or(0);
                let output = total.get("output_tokens").and_then(Value::as_u64).unwrap_or(0);
                let reasoning = total
                    .get("reasoning_output_tokens")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                let total_tok = total
                    .get("total_tokens")
                    .and_then(Value::as_u64)
                    .unwrap_or_else(|| input.saturating_add(output));
                b30.add_session(input, cached, output, reasoning, total_tok);
                if mtime >= cutoff_7d {
                    b7.add_session(input, cached, output, reasoning, total_tok);
                }
                usage_found = true;
            }
            if usage_found && rl.primary_used_pct.is_some() {
                break;
            }
        }
    }
    (b7, b30, rl)
}

fn extract_claude_usage_tuple(usage: &serde_json::Map<String, Value>) -> (u64, u64, u64, u64) {
    let mut input = usage.get("input_tokens").and_then(Value::as_u64).unwrap_or(0);
    let mut cache_read = usage
        .get("cache_read_input_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let mut cache_create = usage
        .get("cache_creation_input_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let mut output = usage.get("output_tokens").and_then(Value::as_u64).unwrap_or(0);
    let thinking = usage
        .get("output_tokens_details")
        .and_then(|d| d.get("thinking_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    if input == 0
        && cache_read == 0
        && cache_create == 0
        && output == 0
        && let Some(iters) = usage.get("iterations").and_then(Value::as_array)
    {
        for iter in iters {
            let Some(iobj) = iter.as_object() else {
                continue;
            };
            input = input.saturating_add(iobj.get("input_tokens").and_then(Value::as_u64).unwrap_or(0));
            cache_read = cache_read.saturating_add(
                iobj.get("cache_read_input_tokens")
                    .and_then(Value::as_u64)
                    .unwrap_or(0),
            );
            cache_create = cache_create.saturating_add(
                iobj.get("cache_creation_input_tokens")
                    .and_then(Value::as_u64)
                    .unwrap_or(0),
            );
            output = output.saturating_add(iobj.get("output_tokens").and_then(Value::as_u64).unwrap_or(0));
        }
    }
    let total_input = input.saturating_add(cache_read).saturating_add(cache_create);
    (total_input, cache_read, output, thinking)
}

fn scan_claude_sessions(home_dir: &Path, now: SystemTime) -> (TokenBucket, TokenBucket) {
    let mut b7 = TokenBucket::default();
    let mut b30 = TokenBucket::default();
    let root = home_dir.join(".claude").join("projects");
    if !root.is_dir() {
        return (b7, b30);
    }
    let cutoff_7d = now.checked_sub(Duration::from_secs(7 * 86_400)).unwrap_or(UNIX_EPOCH);
    let cutoff_30d = now.checked_sub(Duration::from_secs(30 * 86_400)).unwrap_or(UNIX_EPOCH);
    for (path, mtime) in collect_recent_jsonl_files(&root, 4, 30) {
        if mtime < cutoff_30d {
            continue;
        }
        let Some(text) = read_tail_text(&path, 2 * 1024 * 1024) else {
            continue;
        };
        let mut by_msg: HashMap<String, (u64, u64, u64, u64)> = HashMap::new();
        let mut anon_idx = 0usize;
        for line in text.lines() {
            if !line.contains("\"usage\"") {
                continue;
            }
            let Ok(obj) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            let Some(msg) = obj.get("message").and_then(Value::as_object) else {
                continue;
            };
            let Some(usage) = msg.get("usage").and_then(Value::as_object) else {
                continue;
            };
            let tuple = extract_claude_usage_tuple(usage);
            if tuple.0 == 0 && tuple.2 == 0 {
                continue;
            }
            let key = msg
                .get("id")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    anon_idx += 1;
                    format!("anon-{anon_idx}")
                });
            let entry = by_msg.entry(key).or_insert((0, 0, 0, 0));
            entry.0 = entry.0.max(tuple.0);
            entry.1 = entry.1.max(tuple.1);
            entry.2 = entry.2.max(tuple.2);
            entry.3 = entry.3.max(tuple.3);
        }
        let mut s_in = 0u64;
        let mut s_cached = 0u64;
        let mut s_out = 0u64;
        let mut s_think = 0u64;
        for (i, c, o, t) in by_msg.values() {
            s_in = s_in.saturating_add(*i);
            s_cached = s_cached.saturating_add(*c);
            s_out = s_out.saturating_add(*o);
            s_think = s_think.saturating_add(*t);
        }
        let s_total = s_in.saturating_add(s_out);
        b30.add_session(s_in, s_cached, s_out, s_think, s_total);
        if mtime >= cutoff_7d {
            b7.add_session(s_in, s_cached, s_out, s_think, s_total);
        }
    }
    (b7, b30)
}

fn count_active_mcp_servers_for_spec(home_dir: &Path, spec: &ResolvedAgentSpec) -> usize {
    let mut names: BTreeSet<String> = BTreeSet::new();
    for (path, is_toml) in spec_audit_files(home_dir, spec) {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        if text.trim().is_empty() {
            continue;
        }
        if is_toml {
            for (srv, (_, enabled)) in extract_toml_mcp_servers(&text) {
                if enabled {
                    names.insert(srv);
                }
            }
        } else if let Ok(val) = parse_json_lenient(&text)
            && let Some(obj) = val.as_object()
        {
            for container_key in ["mcpServers", "mcp", "context_servers"] {
                if let Some(servers) = obj.get(container_key).and_then(Value::as_object) {
                    for (srv, sval) in servers {
                        if is_json_server_enabled(sval) {
                            names.insert(srv.clone());
                        }
                    }
                }
            }
        }
    }
    names.len()
}

/// Collects real multi-agent token consumption telemetry (Codex & Claude session JSONLs,
/// Codex 5h/7d rate-limit windows, per-tool instruction & MCP schema per-turn overhead,
/// and prioritized optimization recommendations).
pub fn collect_agents_token_telemetry() -> Value {
    collect_agents_token_telemetry_in(&home())
}

pub(super) fn collect_agents_token_telemetry_in(home_dir: &Path) -> Value {
    let now = SystemTime::now();
    let (codex_7d, codex_30d, codex_rl) = scan_codex_sessions(home_dir, now);
    let (claude_7d, claude_30d) = scan_claude_sessions(home_dir, now);

    let mut total_7d = TokenBucket::default();
    let mut total_30d = TokenBucket::default();
    for src in [&codex_7d, &claude_7d] {
        total_7d.sessions += src.sessions;
        total_7d.total_tokens = total_7d.total_tokens.saturating_add(src.total_tokens);
        total_7d.input_tokens = total_7d.input_tokens.saturating_add(src.input_tokens);
        total_7d.cached_input_tokens = total_7d.cached_input_tokens.saturating_add(src.cached_input_tokens);
        total_7d.output_tokens = total_7d.output_tokens.saturating_add(src.output_tokens);
        total_7d.reasoning_tokens = total_7d.reasoning_tokens.saturating_add(src.reasoning_tokens);
        total_7d.mega_sessions += src.mega_sessions;
        total_7d.max_session_tokens = total_7d.max_session_tokens.max(src.max_session_tokens);
    }
    for src in [&codex_30d, &claude_30d] {
        total_30d.sessions += src.sessions;
        total_30d.total_tokens = total_30d.total_tokens.saturating_add(src.total_tokens);
        total_30d.input_tokens = total_30d.input_tokens.saturating_add(src.input_tokens);
        total_30d.cached_input_tokens = total_30d.cached_input_tokens.saturating_add(src.cached_input_tokens);
        total_30d.output_tokens = total_30d.output_tokens.saturating_add(src.output_tokens);
        total_30d.reasoning_tokens = total_30d.reasoning_tokens.saturating_add(src.reasoning_tokens);
        total_30d.mega_sessions += src.mega_sessions;
        total_30d.max_session_tokens = total_30d.max_session_tokens.max(src.max_session_tokens);
    }

    let active_window_days: u64 = if total_7d.total_tokens > 0 { 7 } else { 30 };
    let active_total = if active_window_days == 7 {
        &total_7d
    } else {
        &total_30d
    };

    let mut tools: Vec<Value> = Vec::new();
    let mut recommendations: Vec<Value> = Vec::new();
    let mut total_fixable = 0usize;

    for spec in &all_agent_specs() {
        let audit = audit_agent_quota_health(home_dir, spec);
        let fixable = audit.fixable_count();
        total_fixable += fixable;
        let active_mcp_servers = count_active_mcp_servers_for_spec(home_dir, spec);
        let guide_bytes = spec
            .guide_rel
            .as_deref()
            .and_then(|rel| fs::metadata(home_dir.join(rel)).ok())
            .filter(|m| m.is_file())
            .map(|m| m.len())
            .unwrap_or(0);
        let guide_tokens = guide_bytes / 4;
        let mcp_schema_tokens = (active_mcp_servers as u64) * MCP_TOKENS_PER_SERVER_EST;
        let fixed_tokens_per_turn = guide_tokens.saturating_add(mcp_schema_tokens);

        let (bucket_opt, has_session_telemetry) = match spec.id.as_str() {
            "codex" => (
                Some(if active_window_days == 7 { &codex_7d } else { &codex_30d }),
                true,
            ),
            "claude-code" => (
                Some(if active_window_days == 7 { &claude_7d } else { &claude_30d }),
                true,
            ),
            _ => (None, false),
        };

        let config_present = spec_config_files(home_dir, spec).iter().any(|p| p.is_file())
            || (!spec.dir_rel.trim().is_empty() && home_dir.join(&spec.dir_rel).is_dir());
        let has_tokens = bucket_opt.is_some_and(|b| b.total_tokens > 0);
        if !config_present && !has_tokens && guide_bytes == 0 && active_mcp_servers == 0 {
            continue;
        }

        if active_mcp_servers > MANY_MCP_SERVERS_THRESHOLD {
            recommendations.push(json!({
                "id": format!("trim_mcp_{}", spec.id),
                "severity": "medium",
                "tool": spec.name,
                "actionable": false,
                "title": format!("{} 启用了 {} 个 MCP 服务", spec.name, active_mcp_servers),
                "detail": format!("每轮对话额外注入约 {} tokens 工具定义，建议停用低频 MCP 服务。", mcp_schema_tokens),
            }));
        }
        if guide_bytes > OVERSIZED_INSTRUCTION_BYTES {
            let kb = (guide_bytes as f64) / 1024.0;
            recommendations.push(json!({
                "id": format!("trim_guide_{}", spec.id),
                "severity": if guide_bytes >= HIGH_OVERSIZED_INSTRUCTION_BYTES { "medium" } else { "info" },
                "tool": spec.name,
                "actionable": false,
                "title": format!("{} 规则文件偏大 ({:.1} KB)", spec.name, kb),
                "detail": format!("每轮重复注入约 {} tokens，精简规则文件可直接降低所有会话消耗。", guide_tokens),
            }));
        }

        let mut row = json!({
            "id": spec.id,
            "name": spec.name,
            "hasSessionTelemetry": has_session_telemetry,
            "activeMcpServers": active_mcp_servers,
            "mcpSchemaTokensPerTurn": mcp_schema_tokens,
            "guideBytes": guide_bytes,
            "guideTokensPerTurn": guide_tokens,
            "fixedTokensPerTurn": fixed_tokens_per_turn,
            "quotaStatus": audit.status(),
            "quotaFixableCount": fixable,
            "quotaWarnings": audit.warnings_json(),
        });
        if let Some(bucket) = bucket_opt
            && let Some(map) = row.as_object_mut()
        {
            map.insert("usage".to_owned(), bucket.to_json());
        }
        if spec.id == "codex"
            && let Some(map) = row.as_object_mut()
        {
            map.insert(
                "rateLimits".to_owned(),
                json!({
                    "primaryUsedPct": codex_rl.primary_used_pct,
                    "primaryWindowMinutes": codex_rl.primary_window_minutes,
                    "primaryResetsAt": codex_rl.primary_resets_at,
                    "secondaryUsedPct": codex_rl.secondary_used_pct,
                    "secondaryWindowMinutes": codex_rl.secondary_window_minutes,
                    "secondaryResetsAt": codex_rl.secondary_resets_at,
                }),
            );
        }
        tools.push(row);
    }

    if total_fixable > 0 {
        recommendations.insert(
            0,
            json!({
                "id": "optimize_fixable_configs",
                "severity": "high",
                "tool": "All Agents",
                "actionable": true,
                "title": format!("发现 {} 项高耗配置可一键自动优化", total_fixable),
                "detail": "解除锁死的推理强度/高冗长输出/超大工具返回上限与重复旧版 MCP，改由模型动态缩放。",
            }),
        );
    }
    if active_total.mega_sessions > 0 {
        let peak_m = (active_total.max_session_tokens as f64) / 1_000_000.0;
        recommendations.push(json!({
            "id": "compact_mega_sessions",
            "severity": "high",
            "tool": "Codex / Claude",
            "actionable": false,
            "title": format!("检测到 {} 个超长会话（单会话峰值 {:.1}M tokens）", active_total.mega_sessions, peak_m),
            "detail": "超长会话会在每轮重复重放历史上下文；建议单任务结束后调用 task_finish 并使用 /compact 或开启新对话。",
        }));
    }
    if active_total.output_tokens >= 10_000 && active_total.reasoning_ratio_pct() >= 35.0 {
        recommendations.push(json!({
            "id": "high_reasoning_share",
            "severity": "medium",
            "tool": "Codex / Claude",
            "actionable": total_fixable > 0,
            "title": format!("深度思考输出占比偏高（{:.1}%）", active_total.reasoning_ratio_pct()),
            "detail": "确保未锁死高推理档位，并让 MIPO task_begin 动态下发 effort_policy 按复杂度自适应调节。",
        }));
    }

    tools.sort_by(|a, b| {
        let at = a.get("usage").and_then(|u| u.get("totalTokens")).and_then(Value::as_u64).unwrap_or(0);
        let bt = b.get("usage").and_then(|u| u.get("totalTokens")).and_then(Value::as_u64).unwrap_or(0);
        bt.cmp(&at).then_with(|| {
            let af = a.get("fixedTokensPerTurn").and_then(Value::as_u64).unwrap_or(0);
            let bf = b.get("fixedTokensPerTurn").and_then(Value::as_u64).unwrap_or(0);
            bf.cmp(&af)
        })
    });

    json!({
        "ok": true,
        "collectedAtMs": now_ms(),
        "activeWindowDays": active_window_days,
        "summary": active_total.to_json(),
        "window7d": total_7d.to_json(),
        "window30d": total_30d.to_json(),
        "codexRateLimits": {
            "primaryUsedPct": codex_rl.primary_used_pct,
            "primaryWindowMinutes": codex_rl.primary_window_minutes,
            "primaryResetsAt": codex_rl.primary_resets_at,
            "secondaryUsedPct": codex_rl.secondary_used_pct,
            "secondaryWindowMinutes": codex_rl.secondary_window_minutes,
            "secondaryResetsAt": codex_rl.secondary_resets_at,
        },
        "totalFixableCount": total_fixable,
        "tools": tools,
        "recommendations": recommendations,
    })
}
