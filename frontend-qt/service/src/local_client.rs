//! Local-only host client facade compiled when `commercial-sync` is disabled (`opensource-core`).
//!
//! Provides local encrypted vault status, local license verification/activation,
//! local agent MCP installation/hook management, local query caching, and local
//! offline workspace passcodes without any cloud sync or remote server coupling.

use crate::capabilities;
use crate::error::HostError;
use crate::license;
use crate::offline_auth;
use crate::server_config;
use crate::skill_files;
use crate::store;
use crate::sync;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;

const QUERY_CACHE_MAX_ENTRIES: usize = 160;

pub fn is_cacheable_read_tool(tool: &str, args: &Value) -> Option<i64> {
    match tool {
        "memory.get" | "skill.get" => Some(60_000),
        "memory.list"
        | "memory.search"
        | "memory.recall"
        | "memory.projects"
        | "memory.pending_translation"
        | "skill.search"
        | "task.list"
        | "task.status"
        | "center.usage"
        | "center.overview"
        | "center.day"
        | "center.active_days"
        | "center.agents"
        | "center.mcp_connections"
        | "center.history"
        | "center.trash"
        | "center.skills"
        | "center.tasks" => Some(25_000),
        "memory.review" => {
            if args.get("action").and_then(Value::as_str).unwrap_or("list") != "resolve" {
                Some(25_000)
            } else {
                None
            }
        }
        _ => None,
    }
}

struct CacheEntry {
    value: Value,
    expires_at_ms: i64,
    inserted_at_ms: i64,
}

#[derive(Default)]
pub struct QueryCache {
    entries: HashMap<String, CacheEntry>,
    generation: u64,
}

fn canonical_json_string(value: &Value) -> String {
    fn write_sorted(value: &Value, out: &mut String) {
        match value {
            Value::Object(map) => {
                out.push('{');
                let mut keys: Vec<&String> = map.keys().collect();
                keys.sort();
                for (idx, key) in keys.iter().enumerate() {
                    if idx > 0 {
                        out.push(',');
                    }
                    out.push_str(&serde_json::to_string(key).unwrap_or_default());
                    out.push(':');
                    write_sorted(&map[*key], out);
                }
                out.push('}');
            }
            Value::Array(items) => {
                out.push('[');
                for (idx, item) in items.iter().enumerate() {
                    if idx > 0 {
                        out.push(',');
                    }
                    write_sorted(item, out);
                }
                out.push(']');
            }
            other => out.push_str(&other.to_string()),
        }
    }
    let mut out = String::new();
    write_sorted(value, &mut out);
    out
}

impl QueryCache {
    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn cache_key(account_id: i64, server: &str, tool: &str, args: &Value) -> String {
        format!(
            "{}|{}|{}|{}",
            account_id,
            server.trim_end_matches('/'),
            tool,
            canonical_json_string(args)
        )
    }

    pub fn get(&mut self, key: &str, now: i64) -> Option<Value> {
        if let Some(entry) = self.entries.get(key)
            && now < entry.expires_at_ms
        {
            return Some(entry.value.clone());
        }
        self.entries.remove(key);
        None
    }

    pub fn put(&mut self, key: String, value: Value, ttl_ms: i64, now: i64, expected_gen: u64) {
        if self.generation != expected_gen {
            return;
        }
        self.entries.retain(|_, entry| now < entry.expires_at_ms);
        while self.entries.len() >= QUERY_CACHE_MAX_ENTRIES {
            if let Some(oldest_key) = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.inserted_at_ms)
                .map(|(k, _)| k.clone())
            {
                self.entries.remove(&oldest_key);
            } else {
                break;
            }
        }
        self.entries.insert(
            key,
            CacheEntry {
                value,
                expires_at_ms: now + ttl_ms,
                inserted_at_ms: now,
            },
        );
    }

    pub fn clear(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.entries.clear();
    }
}

#[derive(Debug, Serialize)]
pub struct Status {
    pub signed_in: bool,
    pub local_signed_in: bool,
    pub local_locked: bool,
    pub online_authenticated: bool,
    pub account_id: Option<i64>,
    pub username: Option<String>,
    pub email: Option<String>,
    pub avatar: Option<String>,
    pub display_name: Option<String>,
    pub role: Option<String>,
    pub super_admin: bool,
    pub server: Option<String>,
    pub expires_at: Option<i64>,
    pub session_expired: bool,
    pub device_ready: bool,
    pub device_bound: bool,
    pub device_id: String,
    pub device_name: String,
    pub offline_mode: bool,
    pub manual_offline: bool,
    pub sync_paused: bool,
    pub network_state: String,
    pub needs_online_reauth: bool,
    pub edition: String,
    pub build_target: String,
    pub is_opensource_core: bool,
    pub is_offline_edition: bool,
    pub allow_custom_server: bool,
    pub allow_app_market: bool,
    pub show_app_market_all: bool,
    pub user_allow_app_market: bool,
    pub app_market_open: bool,
    pub unlocked_subapps: Vec<String>,
    pub pro_includes_paid_subapps: bool,
    pub allow_skill_market: bool,
    pub allow_major_upgrade: bool,
    pub storage_used: i64,
    pub storage_quota: i64,
    pub storage_upgrade_enabled: bool,
    pub entitled_major_version: Option<u32>,
    pub server_policy: String,
    pub offline_grace_unlimited: bool,
    pub offline_grace_expired: bool,
    pub offline_grace_days_remaining: i64,
    pub offline_grace_expires_at: i64,
    pub server_mode: String,
    pub server_scope: String,
    pub official_server_preserved: bool,
    pub official_server_transmitting: bool,
    pub official_control_plane_active: bool,
    pub offline_login_cached: bool,
    pub has_local_passcode: bool,
    pub is_local_only_account: bool,
    pub software_licensed: bool,
    pub trial_state: String,
    pub trial_days_total: i64,
    pub trial_days_used: i64,
    pub trial_days_remaining: i64,
    pub trial_first_used_at_ms: i64,
    pub trial_expires_at_ms: i64,
    pub trial_expired: bool,
    pub requires_license: bool,
    pub trial_clock_rollback: bool,
    pub trial_message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent_sync: Option<Value>,
}

pub struct MemoryClient {
    pub(crate) device_id: String,
    pub(crate) device_name: String,
    pub(crate) local_locked: bool,
    pub(crate) needs_online_reauth: bool,
}

impl MemoryClient {
    pub fn new() -> Self {
        let device_id = store::device_id();
        let device_name = store::device_name();
        let scope = server_config::current_scope_id();
        let has_pass = offline_auth::has_local_passcode(&scope, None);
        let locked = has_pass && offline_auth::is_workspace_locked();
        Self {
            device_id,
            device_name,
            local_locked: locked,
            needs_online_reauth: false,
        }
    }

    pub fn active_account_id(&self) -> Option<i64> {
        None
    }

    pub fn active_account_email(&self) -> Option<String> {
        None
    }

    pub fn is_offline_mode(&self) -> bool {
        true
    }

    pub fn current_network_state(&self) -> String {
        "local_only".to_owned()
    }

    fn is_software_licensed_for_scope(&self, scope: &str) -> bool {
        license::has_software_license(scope, &self.device_id, true)
            || !license::load_all_stored_activation_keys(scope).is_empty()
    }

    pub fn trial_status(&self) -> license::TrialStatusView {
        let scope = server_config::current_scope_id();
        let software_licensed = self.is_software_licensed_for_scope(&scope);
        license::evaluate_trial_status(software_licensed)
    }

    pub fn status(&mut self) -> Status {
        let scope = server_config::current_scope_id();
        let software_licensed = self.is_software_licensed_for_scope(&scope);
        let trial = license::evaluate_trial_status(software_licensed);
        let has_pass = offline_auth::has_local_passcode(&scope, None);
        self.local_locked = has_pass && offline_auth::is_workspace_locked();
        let unlocked = license::unlocked_subapps(&scope, &self.device_id, true);
        let major_cap = license::entitled_major_version_cap(&scope, &self.device_id, true);
        Status {
            signed_in: false,
            local_signed_in: !self.local_locked,
            local_locked: self.local_locked,
            online_authenticated: false,
            account_id: None,
            username: Some("local".to_owned()),
            email: None,
            avatar: None,
            display_name: Some("Local Workspace".to_owned()),
            role: Some("user".to_owned()),
            super_admin: false,
            server: None,
            expires_at: None,
            session_expired: false,
            device_ready: true,
            device_bound: false,
            device_id: self.device_id.clone(),
            device_name: self.device_name.clone(),
            offline_mode: true,
            manual_offline: false,
            sync_paused: false,
            network_state: "local_only".to_owned(),
            needs_online_reauth: false,
            edition: "opensource-core".to_owned(),
            build_target: capabilities::current_build_target().as_str().to_owned(),
            is_opensource_core: true,
            is_offline_edition: false,
            allow_custom_server: true,
            allow_app_market: false,
            show_app_market_all: false,
            user_allow_app_market: false,
            app_market_open: false,
            unlocked_subapps: unlocked,
            pro_includes_paid_subapps: false,
            allow_skill_market: false,
            allow_major_upgrade: license::has_valid_scope("major_upgrade", &scope, &self.device_id, true),
            storage_used: 0,
            storage_quota: 0,
            storage_upgrade_enabled: false,
            entitled_major_version: major_cap,
            server_policy: "opensource_core".to_owned(),
            offline_grace_unlimited: true,
            offline_grace_expired: false,
            offline_grace_days_remaining: i64::MAX,
            offline_grace_expires_at: 0,
            server_mode: server_config::MODE_LOCAL_ONLY.to_owned(),
            server_scope: scope,
            official_server_preserved: false,
            official_server_transmitting: false,
            official_control_plane_active: false,
            offline_login_cached: false,
            has_local_passcode: has_pass,
            is_local_only_account: true,
            software_licensed,
            trial_state: trial.state,
            trial_days_total: trial.trial_days_total,
            trial_days_used: trial.trial_days_used,
            trial_days_remaining: trial.trial_days_remaining,
            trial_first_used_at_ms: trial.first_used_at_ms,
            trial_expires_at_ms: trial.expires_at_ms,
            trial_expired: trial.expired,
            requires_license: trial.requires_license,
            trial_clock_rollback: trial.clock_rollback,
            trial_message: trial.message,
            agent_sync: None,
        }
    }

    pub fn restore_with_agent_sync(&mut self, _allow_agent_sync: bool) -> Status {
        self.status()
    }

    pub fn info(&self) -> Value {
        json!({
            "version": env!("CARGO_PKG_VERSION"),
            "edition": "opensource-core",
            "buildTarget": capabilities::current_build_target().as_str(),
            "deviceId": self.device_id,
            "deviceName": self.device_name,
            "dataRoot": store::browser_data_home().to_string_lossy(),
            "capabilities": capabilities::capabilities_json()["capabilities"],
        })
    }

    pub fn server_config_get(&self) -> Value {
        let scope = server_config::current_scope_id();
        json!({
            "mode": server_config::MODE_LOCAL_ONLY,
            "scope": scope,
            "isOpenSourceCore": true,
            "allowAppMarket": false,
            "allowCloudSync": false,
            "allowCustomServer": true,
            "selfHostDeploymentEnabled": true,
            "allowOnlineBilling": false,
        })
    }

    pub fn site_policy(&self) -> Value {
        json!({
            "showAppMarketAll": false,
            "isOpenSourceCore": true,
        })
    }

    pub fn license_status(&self) -> Value {
        let scope = server_config::current_scope_id();
        license::status_json(&scope, &self.device_id, true)
    }

    pub fn license_import(&self, params: &Value) -> Result<Value, HostError> {
        let raw = params
            .get("envelope")
            .map(|v| {
                if let Some(s) = v.as_str() {
                    s.to_owned()
                } else {
                    v.to_string()
                }
            })
            .or_else(|| params.get("licenseJson").and_then(Value::as_str).map(ToOwned::to_owned))
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| HostError::new("INVALID_INPUT", "请提供有效的签名授权内容"))?;
        let scope = server_config::current_scope_id();
        let verified = license::import_license_json(&scope, &raw, &self.device_id, true)?;
        Ok(json!({
            "imported": true,
            "license": verified,
            "status": self.license_status(),
            "serverConfig": self.server_config_get(),
        }))
    }

    pub fn license_activate(&mut self, params: &Value) -> Result<Value, HostError> {
        if params.get("envelope").is_some() || params.get("licenseJson").is_some() {
            return self.license_import(params);
        }
        Err(capabilities::capability_unavailable("officialLicenseServer"))
    }

    pub fn license_deactivate(&mut self, params: &Value) -> Result<Value, HostError> {
        let scope = server_config::current_scope_id();
        let requested_id = params
            .get("licenseId")
            .or_else(|| params.get("license_id"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        license::remove_activated_key(&scope, requested_id)?;
        Ok(json!({
            "deactivated": true,
            "offlineNotice": "Local device binding removed. Pure offline Ed25519 keys do not notify an external server.",
            "status": self.license_status(),
            "serverConfig": self.server_config_get(),
        }))
    }

    pub fn license_refresh(&mut self) -> Result<Value, HostError> {
        Ok(json!({
            "refreshed": false,
            "offline": true,
            "status": self.license_status(),
            "serverConfig": self.server_config_get(),
        }))
    }

    pub fn updater_context(&self) -> (bool, bool, String) {
        (false, true, self.device_id.clone())
    }

    pub fn check_subapp_entitlement(
        &self,
        app_id: &str,
        explicit_billing_mode: Option<&str>,
    ) -> license::SubAppEntitlementDecision {
        let mode = explicit_billing_mode.unwrap_or("free");
        if mode == "free" || mode.trim().is_empty() {
            return license::SubAppEntitlementDecision {
                allowed: true,
                app_id: app_id.trim().to_ascii_lowercase(),
                billing_mode: "free".to_owned(),
                account_bound: false,
                requires_sign_in: false,
                reason_code: "ALLOWED_FREE".to_owned(),
                message: "Open-source core allows free local plugins.".to_owned(),
            };
        }
        license::check_subapp_entitlement(
            app_id,
            None,
            false,
            explicit_billing_mode,
            &self.device_id,
            true,
        )
    }

    pub fn sync_context(&mut self) -> Result<sync::SyncContext, HostError> {
        Ok(sync::SyncContext {
            account_id: "local".to_owned(),
            device_id: self.device_id.clone(),
            server: String::new(),
        })
    }

    pub fn install_agent(&self, params: &Value) -> Result<Value, HostError> {
        let platform = params
            .get("platform")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| HostError::new("INVALID_INPUT", "platform is required"))?;
        let local_mcp = crate::local_mcp_server::fixed_info();
        crate::agent::install(platform, &local_mcp.base_url, &local_mcp.token)
    }

    pub fn detect_agents(&self) -> Result<Value, HostError> {
        let local_mcp = crate::local_mcp_server::fixed_info();
        Ok(crate::agent::detect_agents_for_local_mcp(
            &local_mcp.base_url,
            &local_mcp.token,
        ))
    }

    pub fn install_agents_batch(&self, params: &Value) -> Result<Value, HostError> {
        let platforms: Vec<String> = params
            .get("platforms")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        let local_mcp = crate::local_mcp_server::fixed_info();
        crate::agent::install_batch(&platforms, &local_mcp.base_url, &local_mcp.token)
    }

    pub fn sync_configured_agents(&mut self, force_all_configured: bool) -> Result<Value, HostError> {
        let local_mcp = crate::local_mcp_server::fixed_info();
        crate::agent::update_existing_agents_to_local_mcp(
            &local_mcp.base_url,
            &local_mcp.token,
            !force_all_configured,
        )
    }

    pub fn skill_read(&self, params: &Value) -> Result<Value, HostError> {
        let path = params
            .get("path")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| HostError::new("INVALID_INPUT", "path is required"))?;
        let folder = params.get("folder").and_then(Value::as_bool).unwrap_or(false);
        skill_files::read_skill(Path::new(path), folder)
    }

    pub fn skill_write(&self, params: &Value) -> Result<Value, HostError> {
        let parent = params
            .get("parent")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| HostError::new("INVALID_INPUT", "parent is required"))?;
        let skill = params.get("skill").unwrap_or(params);
        skill_files::write_skill(Path::new(parent), skill)
    }

    pub fn http_client(&self) -> reqwest::blocking::Client {
        reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(20))
            .build()
            .unwrap_or_else(|_| reqwest::blocking::Client::new())
    }

    pub fn skill_market_github_search(&self, params: &Value) -> Result<Value, HostError> {
        crate::skill_market::search_github(&self.http_client(), params)
    }

    pub fn skill_market_assemble(&self, params: &Value) -> Result<Value, HostError> {
        crate::skill_market::assemble(params)
    }

    pub fn server_config_set(
        &mut self,
        params: &Value,
        vault: &crate::vault::SharedVault,
    ) -> Result<Value, HostError> {
        let mode = params
            .get("mode")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or(server_config::MODE_LOCAL_ONLY);
        if mode != server_config::MODE_LOCAL_ONLY && mode != server_config::MODE_CUSTOM {
            return Err(HostError::new(
                "INVALID_INPUT",
                "Open-source core supports local_only mode (or custom local vault scope).",
            ));
        }
        let custom_server = if mode == server_config::MODE_CUSTOM {
            let raw = params
                .get("customServer")
                .or_else(|| params.get("custom_server"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .ok_or_else(|| HostError::new("SERVER_URL_INVALID", "customServer is required"))?;
            Some(server_config::normalize_custom_server_url(raw)?)
        } else {
            None
        };
        let mut cfg = server_config::load();
        cfg.mode = mode.to_owned();
        cfg.custom_server = custom_server;
        cfg.manual_offline = params
            .get("manualOffline")
            .or_else(|| params.get("manual_offline"))
            .and_then(Value::as_bool)
            .unwrap_or(cfg.manual_offline);
        let saved = server_config::save(&cfg)?;
        let scope = server_config::current_scope_id();
        let _ = vault.switch_for_account(&scope, None);
        let _ = vault.unlock();
        let _ = vault.consolidate_all_into_local();
        Ok(serde_json::to_value(saved)?)
    }

    pub fn lock_local_workspace(&mut self) -> Result<Value, HostError> {
        offline_auth::set_workspace_locked(true);
        self.local_locked = true;
        Ok(json!({ "locked": true }))
    }

    pub fn unlock_local_workspace(&mut self, params: &Value) -> Result<Value, HostError> {
        let scope = server_config::current_scope_id();
        if !offline_auth::has_local_passcode(&scope, None) {
            offline_auth::set_workspace_locked(false);
            self.local_locked = false;
            return Ok(json!({ "locked": false }));
        }
        let passcode = params.get("passcode").and_then(Value::as_str).unwrap_or("");
        let email = params
            .get("email")
            .and_then(Value::as_str)
            .unwrap_or("local");
        if offline_auth::verify_and_load(&scope, email, passcode)?.is_none() {
            return Err(HostError::new("INVALID_PASSCODE", "Invalid local unlock passcode"));
        }
        offline_auth::set_workspace_locked(false);
        self.local_locked = false;
        Ok(json!({ "locked": false }))
    }

    pub fn set_local_passcode(&mut self, _params: &Value) -> Result<Value, HostError> {
        Err(capabilities::capability_unavailable("officialAccount"))
    }

    pub fn device_relay_config(&self) -> Option<crate::mcp_device::RelayConfig> {
        None
    }

    pub fn call_tool(&mut self, _tool: &str, _arguments: Value) -> Result<Value, HostError> {
        Err(capabilities::capability_unavailable("cloudSync"))
    }

    pub fn mark_online(&mut self) {}
    pub fn handle_remote_auth_required(&mut self) {}
    pub fn mark_offline_with_reason(&mut self, _reason: &str) {}
}
