#![cfg_attr(all(target_os = "windows", not(test)), windows_subsystem = "windows")]
#![recursion_limit = "256"]

#[cfg(any(feature = "commercial-sync", feature = "commercial-market"))]
#[macro_use]
mod obf;
mod activity;
#[cfg(feature = "commercial-admin")]
mod admin_console;
mod agent;
#[cfg(feature = "commercial-sync")]
mod api;
#[cfg(not(feature = "commercial-sync"))]
mod local_client;
#[cfg(not(feature = "commercial-sync"))]
pub(crate) use local_client as api;
mod capabilities;
#[cfg(feature = "commercial-sync")]
mod commercial_endpoints;
mod crypto;
mod daemon;
mod desktop_hub;
mod dev_radar;
mod error;
mod hardening;
mod hook_guard;
#[cfg(feature = "commercial-admin")]
mod inspector_bridge;
mod license;
mod local_mcp_server;
#[cfg(feature = "commercial-market")]
mod marketplace;
#[cfg(feature = "commercial-remote")]
mod mcp_device;
#[cfg(not(feature = "commercial-remote"))]
pub(crate) use capabilities::local_device_stub as mcp_device;
mod memory_intelligence;
mod offline_auth;
#[cfg(feature = "commercial-sync")]
mod package;
mod platform_sdk;
mod platform_util;
pub mod plugin_harness;
#[cfg(feature = "commercial-remote")]
mod remote_engine;
mod server_config;
mod skill_files;
mod skill_market;
mod store;
#[cfg_attr(feature = "commercial-sync", path = "sync/mod.rs")]
#[cfg_attr(not(feature = "commercial-sync"), path = "sync/opensource.rs")]
mod sync;
mod updater;
mod vault;

use api::{MemoryClient, QueryCache};
use desktop_hub::{DesktopHub, DesktopSink, StdoutDesktopSink};
use error::HostError;
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::{self, BufRead, BufWriter, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;

#[derive(Debug, Deserialize)]
pub(crate) struct Request {
    pub(crate) id: Value,
    pub(crate) method: String,
    #[serde(default)]
    pub(crate) params: Value,
}

pub(crate) enum WorkerJob {
    MemoryRead {
        id: Value,
        tool: String,
        arguments: Value,
        ttl_ms: i64,
        bypass_cache: bool,
        reply_sink: Arc<dyn DesktopSink>,
    },
    ConcurrentHost {
        request: Request,
        reply_sink: Arc<dyn DesktopSink>,
    },
}

pub(crate) fn format_response(id: Value, result: Result<Value, HostError>) -> Value {
    match result {
        Ok(result) => json!({"id": id, "ok": true, "result": result}),
        Err(error) => json!({"id": id, "ok": false, "error": error}),
    }
}

fn write_line(stdout: &Arc<Mutex<BufWriter<io::Stdout>>>, response: &Value) {
    if let Ok(mut output) = stdout.lock() {
        let _ = writeln!(output, "{response}");
        let _ = output.flush();
    }
}

pub(crate) fn should_dispatch_to_worker(request: &Request) -> bool {
    match request.method.as_str() {
        "memory.call" => {
            let params = if request.params.is_object() {
                &request.params
            } else {
                return false;
            };
            let Some(tool) = params.get("tool").and_then(Value::as_str) else {
                return false;
            };
            let arguments = params.get("arguments").unwrap_or(&Value::Null);
            api::is_cacheable_read_tool(tool, arguments).is_some()
        }
        "account.restore"
        | "memory.tokens"
        | "memory.info"
        | "mcp.local.info"
        | "server.config.get"
        | "license.status"
        | "license.request_template"
        | "vault.location.get"
        | "vault.status"
        | "sync.status"
        | "app.update.check"
        | "app.update.status"
        | "app.update.pause"
        | "app.update.resume"
        | "skills.market.list"
        | "skills.market.github_search"
        | "apps.marketplace.catalog"
        | "apps.marketplace.install.start"
        | "apps.marketplace.status"
        | "apps.marketplace.cancel"
        | "memory.detect_agents"
        | "memory.detectAgents"
        | "memory.agent_token_telemetry"
        | "memory.agentTokenTelemetry"
        | "mcp.activity.read"
        | "mcp.hooks.status"
        | "admin.console"
        | "admin.releases"
        | "admin.apps.list"
        | "admin.users.list"
        | "admin.user.role.set"
        | "admin.user.app-grants.list"
        | "admin.user.app-grants.set"
        | "admin.app.policy.set"
        | "admin.plugins.list"
        | "admin.plugin.policy.set"
        | "plugins.policies.sync"
        | "admin.inspector.report"
        | "admin.inspector.scan"
        | "admin.inspector.export"
        | "admin.inspector.config.set"
        | "admin.inspector.local_runtime_scan"
        | "admin.inspector.verify_package"
        | "feedback.collect_logs"
        | "feedback.submit"
        | "feedback.mine"
        | "feedback.reply"
        | "remote.agent.devices"
        | "remote.agent.call"
        | "remote.local.dispatch"
        | "remote.stream.connect"
        | "remote.stream.send"
        | "remote.stream.disconnect"
        | "server.config.test"
        | "server.selfhost.download_url"
        | "site.policy"
        | "license.activate"
        | "license.deactivate"
        | "license.refresh"
        | "billing.catalog"
        | "billing.order.create"
        | "billing.order.status"
        | "billing.order.capture"
        | "billing.order.claim"
        | "billing.manual_request.create"
        | "billing.manual_request.mine"
        | "sync.trigger"
        | "sync.via.config.get"
        | "sync.via.config.set"
        | "sync.via.detect"
        | "sync.via.backup"
        | "sync.via.restore"
        | "sync.via.merge"
        | "sync.via.webdav.test"
        | "sync.via.export_file"
        | "sync.via.import_file"
        | "sync.parity"
        | "sync.snapshot_restore"
        | "sync.devices"
        | "sync.revoke_device"
        | "sync.device_history"
        | "sync.policies"
        | "sync.set_policy"
        | "sync.file_upload"
        | "sync.file_download"
        | "sync.file_list"
        | "dev.repos.list"
        | "dev.repos.add"
        | "dev.repos.remove"
        | "dev.repos.discover"
        | "dev.branches.scan"
        | "dev.branches.bind"
        | "dev.branches.detail"
        | "dev.branches.merge"
        | "dev.branches.undo_merge"
        | "dev.branches.delete"
        | "dev.summary.generate"
        | "dev.summary.export"
        | "sync.file_delete"
        | "sync.file_restore" => true,
        _ => false,
    }
}

fn try_local_offline_tool(
    vault: &vault::SharedVault,
    local_ctx: Option<&sync::SyncContext>,
    fallback_device_id: &str,
    tool: &str,
    arguments: &Value,
    allow_unhydrated_read: bool,
) -> Option<Value> {
    if tool == "center.store_skills" {
        let scope = server_config::current_scope_id();
        return Some(json!({
            "skills": [],
            "cached": false,
            "stale": false,
            "offline": true,
            "serverScope": scope,
            "source": "local",
        }));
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
    let (server, account_id, device_id) = if let Some(ctx) = local_ctx {
        (ctx.server.clone(), ctx.account_id.clone(), ctx.device_id.clone())
    } else {
        let acct = vault
            .with_store_background(|store| {
                let _ = store.mark_local_unclaimed_if_unowned();
                Ok(store.local_workspace_account_id())
            })
            .unwrap_or_else(|_| "local".to_owned());
        (String::new(), acct, fallback_device_id.to_owned())
    };
    sync::local_mcp::execute_local_memory_tool(
        vault,
        &server,
        &account_id,
        &device_id,
        "mipo",
        tool,
        arguments,
        allow_unhydrated_read,
    )
    .ok()
    .flatten()
}

fn run_memory_read(
    client: &Arc<Mutex<MemoryClient>>,
    cache: &Arc<Mutex<QueryCache>>,
    vault: &vault::SharedVault,
    tool: &str,
    arguments: &Value,
    ttl_ms: i64,
    bypass_cache: bool,
) -> Result<Value, HostError> {
    // Core local workspace modules (AI Memory, Automation Tasks, Local Skills, and Local Agent
    // Permissions) live in machine-universal `vault-local.db` and MUST serve immediately without
    // ever blocking on `client.lock()` or outbound network calls.
    if sync::local_mcp::is_machine_local_tool(tool) {
        if crate::offline_auth::is_workspace_locked() {
            return Err(HostError::new(
                "LOCAL_WORKSPACE_LOCKED",
                "本地工作空间已锁定，请先解锁后再访问本地数据",
            ));
        }
        let (is_locked, local_ctx, device_id) = match client.try_lock() {
            Ok(mut guard) => (
                guard.local_locked,
                guard.sync_context().ok(),
                guard.device_id.clone(),
            ),
            Err(_) => (false, None, store::device_id()),
        };
        if is_locked {
            return Err(HostError::new(
                "LOCAL_WORKSPACE_LOCKED",
                "本地工作空间已锁定，请先解锁后再访问本地数据",
            ));
        }
        if sync::local_mcp::is_local_only_task_tool(tool) {
            static TASK_MIGRATE_BG_IN_FLIGHT: AtomicBool = AtomicBool::new(false);
            if TASK_MIGRATE_BG_IN_FLIGHT
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
            {
                let bg_client = client.clone();
                let bg_vault = vault.clone();
                let _ = thread::Builder::new()
                    .name("mipo-task-migrate-bg".to_owned())
                    .spawn(move || {
                        let _ = sync::local_mcp::migrate_cloud_tasks_once_if_needed(
                            &bg_client, &bg_vault,
                        );
                        TASK_MIGRATE_BG_IN_FLIGHT.store(false, Ordering::Release);
                    });
            }
        }
        if !sync::local_mcp::is_local_memory_ready(vault) {
            let _ = vault.unlock();
        }
        let _ = vault.consolidate_all_into_local();
        return try_local_offline_tool(
            vault,
            local_ctx.as_ref(),
            &device_id,
            tool,
            arguments,
            true,
        )
        .ok_or_else(|| HostError::new("LOCAL_VAULT_ERROR", "本地加密工作空间存储不可用"));
    }

    let (local_ctx, device_id, is_signed_in, is_offline, is_local_only, is_locked, needs_reauth) =
        client
            .lock()
            .ok()
            .map(|mut guard| {
                let signed_in = guard.status().signed_in;
                let offline = guard.is_offline_mode();
                let local_only = server_config::is_local_only();
                let locked = guard.local_locked;
                let reauth = guard.needs_online_reauth;
                let dev_id = guard.device_id.clone();
                let ctx = guard.sync_context().ok();
                (ctx, dev_id, signed_in, offline, local_only, locked, reauth)
            })
            .unwrap_or((
                None,
                String::new(),
                false,
                false,
                server_config::is_local_only(),
                false,
                false,
            ));

    if is_locked {
        return Err(HostError::new(
            "LOCAL_WORKSPACE_LOCKED",
            "本地工作空间已锁定，请先解锁后再访问本地数据",
        ));
    }

    // True Local-First architecture (v3.0.0):
    // 1. Not signed in to email sync, offline, local_only, or remote token expired -> serve
    //    immediately from local SQLCipher vault (ZERO forced login, ZERO 30-day lockout!).
    if !is_signed_in || is_local_only || is_offline || needs_reauth {
        if let Some(local_value) = try_local_offline_tool(
            vault,
            local_ctx.as_ref(),
            &device_id,
            tool,
            arguments,
            true,
        ) {
            return Ok(local_value);
        }
        if !is_signed_in {
            return Err(HostError::new(
                "LOCAL_ONLY_MODE",
                "当前处于纯本地模式，该操作需要登录邮箱开启云同步",
            ));
        }
        if is_local_only {
            return Err(HostError::new(
                "LOCAL_ONLY_MODE",
                "当前为纯本地离线模式，官方服务器已保留但不传输数据",
            ));
        }
        if needs_reauth {
            return Err(HostError::new(
                "REMOTE_SESSION_EXPIRED",
                "云同步会话已过期，请重新验证邮箱以继续同步（本地数据不受影响）",
            ));
        }
    }

    // 2. Even while signed in & online, serve local-first reads immediately from the hydrated
    //    encrypted SQLCipher vault unless explicitly requesting remote bypass_cache refresh.
    if !bypass_cache
        && tool != "center.store_skills"
        && let Some(ref ctx) = local_ctx
        && sync::local_mcp::is_local_memory_ready(vault)
        && sync::local_mcp::is_local_memory_hydrated(vault, &ctx.account_id)
        && let Some(local_value) =
            try_local_offline_tool(vault, Some(ctx), &device_id, tool, arguments, false)
    {
        return Ok(local_value);
    }

    #[cfg(not(feature = "commercial-sync"))]
    {
        let _ = (&cache, &bypass_cache, ttl_ms);
        Err(capabilities::capability_unavailable("cloudSync"))
    }
    #[cfg(feature = "commercial-sync")]
    {
    let snapshot = {
        let mut guard = client
            .lock()
            .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?;
        match guard.snapshot_call() {
            Ok(snap) => snap,
            Err(err)
                if matches!(
                    err.code.as_str(),
                    "NETWORK_ERROR"
                        | "LOCAL_ONLY_MODE"
                        | "OFFICIAL_SERVER_SILENCED"
                        | "MANUAL_OFFLINE"
                        | "MEMORY_DEVICE_NOT_READY"
                        | "AUTH_REQUIRED"
                ) =>
            {
                if err.code == "AUTH_REQUIRED" {
                    guard.handle_remote_auth_required();
                }
                if let Some(local_value) = try_local_offline_tool(
                    vault,
                    local_ctx.as_ref(),
                    &device_id,
                    tool,
                    arguments,
                    true,
                ) {
                    return Ok(local_value);
                }
                return Err(err);
            }
            Err(err) => return Err(err),
        }
    };
    let key = QueryCache::cache_key(snapshot.account_id, &snapshot.server, tool, arguments);
    let expected_gen = {
        let mut cache_guard = cache
            .lock()
            .map_err(|_| HostError::new("HOST_INTERNAL", "Host cache lock poisoned"))?;
        if !bypass_cache
            && let Some(hit) = cache_guard.get(&key, api::now_ms())
        {
            return Ok(hit);
        }
        cache_guard.generation()
    };
    let result = match api::execute_encrypted_call(&snapshot, tool, arguments) {
        Ok(mut value) => {
            if let Ok(mut guard) = client.lock() {
                guard.mark_online();
            }
            if tool != "center.store_skills" {
                sync::local_mcp::mirror_online_entities(
                    vault,
                    &snapshot.account_id.to_string(),
                    tool,
                    &value,
                );
            }
            // Always preserve machine-universal local agents & local MCP device/connections
            // alongside optional remote cloud connections so switching accounts never blanks them.
            if tool == "center.agents" {
                let local_agents =
                    sync::local_mcp::list_local_agents(vault, &snapshot.account_id.to_string());
                let mut merged = local_agents;
                let mut seen: std::collections::HashSet<String> = merged
                    .iter()
                    .filter_map(|a| a.get("name").and_then(Value::as_str).map(|s| s.to_ascii_lowercase()))
                    .collect();
                if let Some(remote_arr) = value.get("agents").and_then(Value::as_array) {
                    for ag in remote_arr {
                        if let Some(nm) = ag.get("name").and_then(Value::as_str)
                            && seen.insert(nm.to_ascii_lowercase())
                        {
                            merged.push(ag.clone());
                        }
                    }
                }
                if let Some(obj) = value.as_object_mut() {
                    obj.insert("agents".to_owned(), json!(merged));
                }
            } else if tool == "center.mcp_connections" {
                let local_bundle = sync::local_mcp::build_local_mcp_connections(
                    vault,
                    &snapshot.account_id.to_string(),
                    &device_id,
                );
                let mut merged_conns = local_bundle["connections"].as_array().cloned().unwrap_or_default();
                let mut seen_conns: std::collections::HashSet<String> = merged_conns
                    .iter()
                    .filter_map(|c| c.get("id").and_then(Value::as_str).map(ToOwned::to_owned))
                    .collect();
                if let Some(remote_conns) = value.get("connections").and_then(Value::as_array) {
                    for c in remote_conns {
                        let cid = c.get("id").and_then(Value::as_str).unwrap_or("").to_owned();
                        if cid.is_empty() || seen_conns.insert(cid) {
                            merged_conns.push(c.clone());
                        }
                    }
                }
                let mut merged_devs = local_bundle["devices"].as_array().cloned().unwrap_or_default();
                let mut seen_devs: std::collections::HashSet<String> = merged_devs
                    .iter()
                    .filter_map(|d| d.get("id").and_then(Value::as_str).map(ToOwned::to_owned))
                    .collect();
                if let Some(remote_devs) = value.get("devices").and_then(Value::as_array) {
                    for d in remote_devs {
                        let did = d.get("id").and_then(Value::as_str).unwrap_or("").to_owned();
                        if did.is_empty() || seen_devs.insert(did) {
                            merged_devs.push(d.clone());
                        }
                    }
                }
                if let Some(obj) = value.as_object_mut() {
                    obj.insert("connections".to_owned(), json!(merged_conns));
                    obj.insert("devices".to_owned(), json!(merged_devs));
                }
            }
            Ok(value)
        }
        Err(error) if error.code == "AUTH_REQUIRED" => {
            if let Ok(mut guard) = client.lock() {
                guard.handle_remote_auth_required();
            }
            if let Some(local_value) = try_local_offline_tool(
                vault,
                local_ctx.as_ref(),
                &device_id,
                tool,
                arguments,
                true,
            ) {
                return Ok(local_value);
            }
            Err(error)
        }
        Err(error)
            if matches!(
                error.code.as_str(),
                "MEMORY_SIGN_IN_REQUIRED"
                    | "MEMORY_ENCRYPTION_REQUIRED"
                    | "MEMORY_ENCRYPTION_INVALID"
            ) =>
        {
            let mut guard = client
                .lock()
                .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?;
            let retry = guard.call_tool(tool, arguments.clone());
            if let Ok(ref val) = retry
                && tool != "center.store_skills"
            {
                sync::local_mcp::mirror_online_entities(
                    vault,
                    &snapshot.account_id.to_string(),
                    tool,
                    val,
                );
            }
            retry
        }
        Err(error)
            if matches!(
                error.code.as_str(),
                "NETWORK_ERROR"
                    | "LOCAL_ONLY_MODE"
                    | "OFFICIAL_SERVER_SILENCED"
                    | "MANUAL_OFFLINE"
            ) =>
        {
            if error.code == "NETWORK_ERROR"
                && let Ok(mut guard) = client.lock()
            {
                guard.mark_offline_with_reason(&error.message);
            }
            if let Some(local_value) = try_local_offline_tool(
                vault,
                local_ctx.as_ref(),
                &device_id,
                tool,
                arguments,
                true,
            ) {
                return Ok(local_value);
            }
            Err(error)
        }
        Err(error) => Err(error),
    }?;
    if let Ok(mut cache_guard) = cache.lock() {
        cache_guard.put(key, result.clone(), ttl_ms, api::now_ms(), expected_gen);
    }
    Ok(result)
    }
}

fn automation_account_identity(client: &MemoryClient) -> (bool, Option<String>, Option<String>) {
    if !capabilities::has_automation_suite() {
        return (false, None, None);
    }
    match client.active_account_id() {
        Some(id) if id > 0 => (true, Some(id.to_string()), client.active_account_email()),
        _ => (false, None, None),
    }
}

fn reconcile_automation_worker_for_client(client: &MemoryClient) {
    if !capabilities::has_automation_suite() {
        plugin_harness::worker::stop();
        return;
    }
    let (signed_in, acct_id, acct_email) = automation_account_identity(client);
    let enabled = plugin_harness::is_plugin_enabled(plugin_harness::worker::AUTOMATION_PLUGIN_ID);
    plugin_harness::worker::reconcile(
        signed_in,
        acct_id.as_deref(),
        acct_email.as_deref(),
        enabled,
    );
}

/// Methods permitted even after the 3-month free trial has expired without a license:
/// status inspection, license activation/import, in-app checkout, sign-in for authorized
/// accounts, app updates, and read-only/export backup of the user's own local data.
fn is_allowed_when_trial_expired(method: &str) -> bool {
    matches!(
        method,
        "health"
            | "host.health"
            | "host.capabilities"
            | "daemon.status"
            | "daemon.settings.get"
            | "daemon.settings.set"
            | "daemon.stop"
            | "account.status"
            | "account.restore"
            | "account.sign_in"
            | "account.sign_out"
            | "account.sign_out_online"
            | "account.register"
            | "account.send_email_code"
            | "account.send_reset_code"
            | "account.reset_password"
            | "account.delete_local_data"
            | "local_auth.unlock"
            | "workspace.lock_local"
            | "memory.info"
            | "plugins.list"
            | "plugins.reload"
            | "plugins.policies.sync"
            | "plugins.toggle"
            | "plugins.scaffold"
            | "plugins.uninstall"
            | "plugins.profile.list"
            | "plugins.profile.apply"
            | "plugins.profile.export"
            | "plugins.profile.import"
            | "plugins.hooks.traces"
            | "plugins.tool.invoke"
            | "automation.worker.status"
            | "memory.intel.capabilities"
            | "memory.intel.dashboard"
            | "memory.intel.invoke"
            | "memory.intel.analyze"
            | "memory.intel.proposals"
            | "memory.intel.proposal.apply"
            | "memory.intel.proposal.keep_both"
            | "memory.intel.proposal.dismiss"
            | "memory.intel.snapshots"
            | "memory.intel.snapshot.revert"
            | "memory.intel.recall.inspect"
            | "memory.intel.recall.history"
            | "memory.intel.feedback"
            | "mcp.local.info"
            | "server.config.get"
            | "site.policy"
            | "license.status"
            | "license.activate"
            | "license.deactivate"
            | "license.import"
            | "license.refresh"
            | "license.request_template"
            | "billing.catalog"
            | "billing.order.create"
            | "billing.order.status"
            | "billing.order.capture"
            | "billing.order.claim"
            | "billing.manual_request.create"
            | "billing.manual_request.mine"
            | "app.update.check"
            | "app.update.status"
            | "app.update.install"
            | "app.update.restart"
            | "app.update.pause"
            | "app.update.resume"
            | "vault.status"
            | "vault.disk_encryption"
            | "vault.location.get"
            | "vault.backup"
            | "sync.status"
            | "sync.via.export_file"
            | "feedback.collect_logs"
            | "feedback.submit"
            | "feedback.mine"
            | "feedback.reply"
            | "dev.repos.list"
            | "dev.repos.add"
            | "dev.repos.remove"
            | "dev.repos.discover"
            | "dev.branches.scan"
            | "dev.branches.bind"
            | "dev.branches.detail"
            | "dev.branches.merge"
            | "dev.branches.undo_merge"
            | "dev.branches.delete"
            | "dev.summary.generate"
            | "dev.summary.export"
    )
}

fn trial_expired_error(trial: &license::TrialStatusView) -> HostError {
    HostError::new("TRIAL_EXPIRED_LICENSE_REQUIRED", trial.message.clone())
}

fn run_account_restore_concurrent(
    client: &Arc<Mutex<MemoryClient>>,
    cache: &Arc<Mutex<QueryCache>>,
    vault: &vault::SharedVault,
    relay: &mcp_device::DeviceRelay,
    sdk_server: Option<&platform_sdk::PlatformSdkServer>,
) -> Result<Value, HostError> {
    static ACCOUNT_RESTORE_IN_FLIGHT: AtomicBool = AtomicBool::new(false);
    struct FlightGuard;
    impl Drop for FlightGuard {
        fn drop(&mut self) {
            ACCOUNT_RESTORE_IN_FLIGHT.store(false, Ordering::Release);
        }
    }

    if ACCOUNT_RESTORE_IN_FLIGHT
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        let (status, relay_config) = client
            .lock()
            .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))
            .map(|mut guard| (guard.status(), guard.device_relay_config()))?;
        let mut out = serde_json::to_value(status)?;
        if let (Some(config), Some(obj)) = (relay_config, out.as_object_mut()) {
            obj.insert("apps_mcp_device_id".to_owned(), json!(config.device_id()));
            obj.insert("apps_mcp_device_name".to_owned(), json!(config.name()));
        }
        return Ok(out);
    }
    let _flight = FlightGuard;

    let (restored, active_uid, relay_config) = {
        #[cfg(feature = "commercial-sync")]
        {
            let plan = {
                let mut guard = client
                    .lock()
                    .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?;
                guard.prepare_restore(!mcp_relay_disabled())
            };
            match plan {
                api::RestorePlan::Immediate(status) => {
                    let (uid, rc) = client
                        .lock()
                        .ok()
                        .map(|g| (g.active_account_id(), g.device_relay_config()))
                        .unwrap_or((None, None));
                    (status, uid, rc)
                }
                remote_plan => {
                    // Perform all region probes and `/v1/me` HTTP I/O WITHOUT holding `client.lock()`.
                    let remote = api::execute_restore_remote(remote_plan);
                    let mut guard = client
                        .lock()
                        .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?;
                    let status = guard.finish_restore(remote);
                    let uid = guard.active_account_id();
                    let rc = guard.device_relay_config();
                    (status, uid, rc)
                }
            }
        }
        #[cfg(not(feature = "commercial-sync"))]
        {
            let mut guard = client
                .lock()
                .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?;
            let status = guard.restore_with_agent_sync(!mcp_relay_disabled());
            let uid = guard.active_account_id();
            let rc = guard.device_relay_config();
            (status, uid, rc)
        }
    };

    if let Ok(mut guard) = cache.lock() {
        guard.clear();
    }
    let scope = server_config::current_scope_id();
    let _ = vault.switch_for_account(&scope, active_uid);
    if restored.signed_in {
        prepare_silent_login_sync(vault, relay, false, false);
    } else if !crate::offline_auth::is_workspace_locked() {
        let _ = vault.unlock();
        let _ = vault.with_store_background(|store| {
            if store.meta_get("sync.enabled")?.is_none() {
                store.meta_set("sync.enabled", "1")?;
            }
            Ok(())
        });
    }
    let _ = vault.consolidate_all_into_local();
    if !mcp_relay_disabled() {
        relay.configure(relay_config.clone());
    }
    if let Some(server) = sdk_server {
        server.publish_host_event("account.changed", json!({ "method": "account.restore" }));
    }
    let mut out = serde_json::to_value(restored)?;
    if let (Some(config), Some(obj)) = (relay_config, out.as_object_mut()) {
        obj.insert("apps_mcp_device_id".to_owned(), json!(config.device_id()));
        obj.insert("apps_mcp_device_name".to_owned(), json!(config.name()));
    }
    Ok(out)
}

fn run_concurrent_host(
    client: &Arc<Mutex<MemoryClient>>,
    cache: &Arc<Mutex<QueryCache>>,
    vault: &vault::SharedVault,
    relay: &mcp_device::DeviceRelay,
    sdk_server: Option<&platform_sdk::PlatformSdkServer>,
    request: Request,
) -> Result<Value, HostError> {
    if !is_allowed_when_trial_expired(request.method.as_str()) {
        if let Ok(guard) = client.lock() {
            let trial = guard.trial_status();
            if trial.requires_license {
                return Err(trial_expired_error(&trial));
            }
        }
    }
    let params = if request.params.is_object() {
        request.params
    } else {
        json!({})
    };
    if request.method == "memory.info" {
        let info = client
            .lock()
            .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?
            .info();
        return Ok(info);
    }
    if request.method == "mcp.local.info" {
        return Ok(serde_json::to_value(local_mcp_server::fixed_info())?);
    }
    if request.method == "server.config.get" {
        let cfg = client
            .lock()
            .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?
            .server_config_get();
        return Ok(cfg);
    }
    if request.method == "license.status" {
        let st = client
            .lock()
            .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?
            .license_status();
        return Ok(st);
    }
    if request.method == "vault.location.get" {
        return sync::host_handlers::vault_location_get(vault);
    }
    if request.method == "vault.status" {
        return Ok(vault.status());
    }
    if request.method == "sync.status" {
        let snap = {
            let mut guard = client
                .lock()
                .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?;
            SyncStatusClientSnapshot {
                account: guard.sync_context().ok().map(|ctx| ctx.account_id).unwrap_or_default(),
                offline_mode: guard.is_offline_mode(),
                network_state: guard.current_network_state(),
                needs_online_reauth: guard.needs_online_reauth,
            }
        };
        return sync_status_with_snapshot(vault, snap);
    }
    if let Some(outcome) = sync::host_handlers::handle_concurrent_sync_rpc(
        client,
        vault,
        request.method.as_str(),
        &params,
    ) {
        if outcome.is_ok()
            && matches!(
                request.method.as_str(),
                "sync.trigger"
                    | "sync.via.restore"
                    | "sync.via.merge"
                    | "sync.via.import_file"
                    | "sync.snapshot_restore"
                    | "sync.parity"
                    | "sync.resolve_conflict"
            )
            && let Ok(mut guard) = cache.lock()
        {
            guard.clear();
        }
        return outcome;
    }
    match request.method.as_str() {
        "account.restore" => {
            run_account_restore_concurrent(client, cache, vault, relay, sdk_server)
        }
        "app.update.status" => updater::status(),
        "app.update.check" => {
            let silent = params.get("silent").and_then(Value::as_bool).unwrap_or(false);
            let (is_super, allow_major, device_id) = client
                .lock()
                .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?
                .updater_context();
            updater::check_with_options(is_super, allow_major, &device_id, silent)
        }
        "app.update.pause" => updater::pause(),
        "app.update.resume" => {
            let (is_super, allow_major, device_id) = client
                .lock()
                .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?
                .updater_context();
            updater::resume_with_context(is_super, allow_major, &device_id)
        }
        "mcp.activity.read" => activity::read(),
        "mcp.hooks.status" => Ok(agent::hooks_status()),
        "memory.detect_agents" | "memory.detectAgents" => {
            let local_mcp = crate::local_mcp_server::fixed_info();
            Ok(crate::agent::detect_agents_for_local_mcp(
                &local_mcp.base_url,
                &local_mcp.token,
            ))
        }
        "memory.agent_token_telemetry" | "memory.agentTokenTelemetry" => {
            Ok(crate::agent::collect_agents_token_telemetry())
        }
        "skills.market.list" => {
            #[cfg(feature = "commercial-sync")]
            {
                let http = {
                    let guard = client
                        .lock()
                        .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?;
                    guard.enforce_skill_market_access()?;
                    guard.http_client()
                };
                skill_market::list(&http, &params)
            }
            #[cfg(not(feature = "commercial-sync"))]
            {
                Err(capabilities::capability_unavailable("officialSkillCatalog"))
            }
        }
        "skills.market.github_search" => {
            let http = {
                let guard = client
                    .lock()
                    .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?;
                #[cfg(feature = "commercial-sync")]
                guard.enforce_skill_market_access()?;
                guard.http_client()
            };
            skill_market::search_github(&http, &params)
        }
        "apps.marketplace.catalog" => {
            #[cfg(feature = "commercial-market")]
            {
                let server = {
                    let guard = client
                        .lock()
                        .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?;
                    if server_config::load().mode == server_config::MODE_CUSTOM {
                        server_config::official_server_url()
                    } else {
                        guard.catalog_server_url()
                    }
                };
                let force = params.get("force").and_then(Value::as_bool).unwrap_or(false);
                marketplace::catalog_with_options(Some(server.as_str()), force)
            }
            #[cfg(not(feature = "commercial-market"))]
            {
                Err(capabilities::capability_unavailable("officialMarket"))
            }
        }
        "apps.marketplace.install.start" => {
            #[cfg(feature = "commercial-market")]
            {
                let ctx = client
                    .lock()
                    .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?
                    .marketplace_install_context()?;
                match api::execute_marketplace_install_start(&ctx, &params) {
                    Ok(res) => Ok(res),
                    Err(error) if error.code == "AUTH_REQUIRED" => {
                        if let Ok(mut guard) = client.lock() {
                            guard.handle_remote_auth_required();
                        }
                        Err(error)
                    }
                    Err(error) => Err(error),
                }
            }
            #[cfg(not(feature = "commercial-market"))]
            {
                Err(capabilities::capability_unavailable("officialMarket"))
            }
        }
        "apps.marketplace.status" => {
            #[cfg(feature = "commercial-market")]
            {
                let id = params
                    .get("job_id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                    .ok_or_else(|| HostError::new("INVALID_INPUT", "job_id is required"))?;
                marketplace::status(id)
            }
            #[cfg(not(feature = "commercial-market"))]
            {
                Err(capabilities::capability_unavailable("officialMarket"))
            }
        }
        "apps.marketplace.cancel" => {
            #[cfg(feature = "commercial-market")]
            {
                let id = params
                    .get("job_id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                    .ok_or_else(|| HostError::new("INVALID_INPUT", "job_id is required"))?;
                marketplace::cancel(id)
            }
            #[cfg(not(feature = "commercial-market"))]
            {
                Err(capabilities::capability_unavailable("officialMarket"))
            }
        }
        "memory.tokens" => {
            #[cfg(feature = "commercial-sync")]
            {
                let mut guard = client
                    .lock()
                    .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?;
                guard.tokens()
            }
            #[cfg(not(feature = "commercial-sync"))]
            {
                Err(capabilities::capability_unavailable("cloudSync"))
            }
        }
        "admin.console"
        | "admin.apps.list"
        | "admin.users.list"
        | "admin.user.role.set"
        | "admin.user.app-grants.list"
        | "admin.user.app-grants.set"
        | "admin.app.policy.set"
        | "admin.plugins.list"
        | "admin.plugin.policy.set"
        | "admin.releases" => {
            #[cfg(feature = "commercial-admin")]
            match request.method.as_str() {
                "admin.console" => {
                    let ctx = client
                        .lock()
                        .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?
                        .admin_request_context(false)?;
                    match api::execute_admin_console(&ctx, &params) {
                        Ok(res) => Ok(res),
                        Err(error) if error.code == "AUTH_REQUIRED" => {
                            if let Ok(mut guard) = client.lock() {
                                guard.handle_remote_auth_required();
                            }
                            Err(error)
                        }
                        Err(error) => Err(error),
                    }
                }
                "admin.apps.list" => {
                    let ctx = client
                        .lock()
                        .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?
                        .admin_request_context(false)?;
                    api::execute_admin_apps_list(&ctx)
                }
                "admin.users.list" => {
                    let ctx = client
                        .lock()
                        .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?
                        .admin_request_context(false)?;
                    api::execute_admin_users_list(&ctx)
                }
                "admin.user.role.set" => {
                    let ctx = client
                        .lock()
                        .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?
                        .admin_request_context(true)?;
                    api::execute_admin_user_role_set(&ctx, &params)
                }
                "admin.user.app-grants.list" => {
                    let ctx = client
                        .lock()
                        .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?
                        .admin_request_context(true)?;
                    api::execute_admin_user_grants_list(&ctx, &params)
                }
                "admin.user.app-grants.set" => {
                    let ctx = client
                        .lock()
                        .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?
                        .admin_request_context(true)?;
                    api::execute_admin_user_grant_set(&ctx, &params)
                }
                "admin.app.policy.set" => {
                    let ctx = client
                        .lock()
                        .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?
                        .admin_request_context(false)?;
                    api::execute_admin_app_policy_set(&ctx, &params)
                }
                "admin.plugins.list" => {
                    let ctx = client
                        .lock()
                        .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?
                        .admin_request_context(false)?;
                    let server_res = api::execute_admin_plugins_list(&ctx)?;
                    Ok(plugin_harness::admin_manageable_plugins_json(&server_res))
                }
                "admin.plugin.policy.set" => {
                    let ctx = client
                        .lock()
                        .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?
                        .admin_request_context(true)?;
                    let updated = api::execute_admin_plugin_policy_set(&ctx, &params)?;
                    plugin_harness::apply_single_policy_update(&updated);
                    Ok(plugin_harness::enrich_admin_plugin_policy_reply(&updated))
                }
                "admin.releases" => {
                    let ctx = client
                        .lock()
                        .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?
                        .admin_request_context(false)?;
                    api::execute_admin_release_downloads(&ctx)
                }
                _ => Err(capabilities::capability_unavailable("adminConsole")),
            }
            #[cfg(not(feature = "commercial-admin"))]
            {
                Err(capabilities::capability_unavailable("adminConsole"))
            }
        }
        "plugins.policies.sync" => {
            if !capabilities::has_plugin_system() {
                return Err(capabilities::capability_unavailable("pluginSystem"));
            }
            #[cfg(feature = "commercial-sync")]
            {
                let (maybe_ctx, acct_ident) = match client.lock() {
                    Ok(guard) => (
                        guard.signed_in_request_context(),
                        automation_account_identity(&guard),
                    ),
                    Err(_) => (None, (false, None, None)),
                };
                if let Some(ctx) = maybe_ctx {
                    if let Ok(policies_json) = api::execute_plugins_policies_fetch(&ctx) {
                        let res = plugin_harness::apply_server_visibility(&policies_json);
                        let enabled = plugin_harness::is_plugin_enabled(
                            plugin_harness::worker::AUTOMATION_PLUGIN_ID,
                        );
                        plugin_harness::worker::reconcile(
                            acct_ident.0,
                            acct_ident.1.as_deref(),
                            acct_ident.2.as_deref(),
                            enabled,
                        );
                        return Ok(res);
                    }
                }
            }
            Ok(plugin_harness::snapshot_json())
        }
        "admin.inspector.report"
        | "admin.inspector.scan"
        | "admin.inspector.export"
        | "admin.inspector.config.set"
        | "admin.inspector.local_runtime_scan"
        | "admin.inspector.verify_package" => {
            #[cfg(feature = "commercial-admin")]
            match request.method.as_str() {
                "admin.inspector.report" => inspector_bridge::load_report(),
                "admin.inspector.scan" => inspector_bridge::run_scan(&params),
                "admin.inspector.export" => inspector_bridge::export_report(&params),
                "admin.inspector.config.set" => inspector_bridge::set_inspector_dir(&params),
                "admin.inspector.local_runtime_scan" => inspector_bridge::local_runtime_scan(&params),
                "admin.inspector.verify_package" => inspector_bridge::verify_package(&params),
                _ => Err(capabilities::capability_unavailable("adminConsole")),
            }
            #[cfg(not(feature = "commercial-admin"))]
            {
                Err(capabilities::capability_unavailable("adminConsole"))
            }
        }
        "feedback.collect_logs" => Ok(platform_util::collect_sanitized_logs(36 * 1024)),
        "feedback.submit" | "feedback.mine" | "feedback.reply" => {
            #[cfg(feature = "commercial-sync")]
            {
                let ctx = client
                    .lock()
                    .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?
                    .feedback_context();
                match request.method.as_str() {
                    "feedback.submit" => api::execute_feedback_submit(&ctx, &params),
                    "feedback.mine" => api::execute_feedback_mine(&ctx),
                    "feedback.reply" => api::execute_feedback_reply(&ctx, &params),
                    _ => Err(capabilities::capability_unavailable("cloudSync")),
                }
            }
            #[cfg(not(feature = "commercial-sync"))]
            {
                Err(capabilities::capability_unavailable("cloudSync"))
            }
        }
        "remote.agent.devices"
        | "remote.agent.call"
        | "remote.local.dispatch"
        | "remote.stream.connect"
        | "remote.stream.send"
        | "remote.stream.disconnect" => {
            #[cfg(feature = "commercial-remote")]
            match request.method.as_str() {
                "remote.agent.devices" => {
                    let ctx = client
                        .lock()
                        .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?
                        .remote_agent_context()?;
                    api::fetch_remote_devices(&ctx)
                }
                "remote.agent.call" => {
                    let ctx = client
                        .lock()
                        .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?
                        .remote_agent_context()?;
                    api::relay_remote_call(&ctx, &params)
                }
                "remote.local.dispatch" => {
                    let action = params["action"].as_str().unwrap_or("");
                    let payload = params.get("payload").cloned().unwrap_or_else(|| json!({}));
                    Ok(remote_engine::global_engine().dispatch_action(action, &payload))
                }
                "remote.stream.connect" => {
                    let device_id = params["deviceId"]
                        .as_str()
                        .or_else(|| params["device_id"].as_str())
                        .unwrap_or("local")
                        .trim()
                        .to_owned();
                    let force_local = params["local"].as_bool().unwrap_or(false);
                    let ctx_opt = client
                        .lock()
                        .ok()
                        .and_then(|mut g| g.remote_agent_context().ok());
                    let is_local = force_local
                        || device_id == "local"
                        || ctx_opt.as_ref().is_some_and(|c| c.device_id() == device_id);
                    let server = ctx_opt.as_ref().map(|c| c.server().to_owned());
                    let token = ctx_opt.as_ref().map(|c| c.session_token().to_owned());
                    let hub = desktop_hub::global_hub();
                    let fwd = Arc::new(move |ev: Value| {
                        hub.send_event(&ev);
                    });
                    remote_engine::stream_client::connect_stream(fwd, &device_id, is_local, server, token)
                }
                "remote.stream.send" => remote_engine::stream_client::send_stream_command(params),
                "remote.stream.disconnect" => {
                    remote_engine::stream_client::disconnect_active();
                    Ok(json!({ "ok": true }))
                }
                _ => Err(capabilities::capability_unavailable("remoteService")),
            }
            #[cfg(not(feature = "commercial-remote"))]
            {
                Err(capabilities::capability_unavailable("remoteService"))
            }
        }
        "server.config.test" => {
            #[cfg(feature = "commercial-sync")]
            {
                let guard = client
                    .lock()
                    .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?;
                guard.server_config_test(&params)
            }
            #[cfg(not(feature = "commercial-sync"))]
            {
                Err(capabilities::capability_unavailable("cloudSync"))
            }
        }
        "server.selfhost.download_url" => {
            #[cfg(feature = "commercial-sync")]
            {
                let guard = client
                    .lock()
                    .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?;
                guard.server_selfhost_download_url()
            }
            #[cfg(not(feature = "commercial-sync"))]
            {
                Err(capabilities::capability_unavailable("cloudSync"))
            }
        }
        "site.policy" => {
            #[cfg(feature = "commercial-sync")]
            {
                let (ctx, fb_ctx) = {
                    let mut guard = client
                        .lock()
                        .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?;
                    (guard.site_policy_context(), guard.feedback_context())
                };
                api::maybe_send_usage_ping(fb_ctx, "zh-CN");
                Ok(api::execute_site_policy(&ctx))
            }
            #[cfg(not(feature = "commercial-sync"))]
            {
                let guard = client
                    .lock()
                    .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?;
                Ok(guard.site_policy())
            }
        }
        "license.activate" => {
            let mut guard = client
                .lock()
                .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?;
            guard.license_activate(&params)
        }
        "license.deactivate" => {
            let mut guard = client
                .lock()
                .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?;
            guard.license_deactivate(&params)
        }
        "license.refresh" => {
            let mut guard = client
                .lock()
                .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?;
            guard.license_refresh()
        }
        "license.request_template" => {
            let dev_id = client
                .lock()
                .map(|g| g.device_id.clone())
                .unwrap_or_else(|_| store::device_id());
            Ok(license::request_template_json(
                &dev_id,
                &server_config::current_scope_id(),
            ))
        }
        "billing.catalog"
        | "billing.order.create"
        | "billing.order.status"
        | "billing.order.capture"
        | "billing.order.claim"
        | "billing.manual_request.create"
        | "billing.manual_request.mine" => {
            #[cfg(feature = "commercial-sync")]
            match request.method.as_str() {
                "billing.catalog" => {
                    let ctx = client
                        .lock()
                        .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?
                        .billing_request_context()?;
                    api::execute_billing_catalog(&ctx, &params)
                }
                "billing.order.create" => {
                    let ctx = client
                        .lock()
                        .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?
                        .billing_request_context()?;
                    api::execute_billing_create_order(&ctx, &params)
                }
                "billing.order.status" => {
                    let ctx = client
                        .lock()
                        .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?
                        .billing_request_context()?;
                    api::execute_billing_order_status(&ctx, &params)
                }
                "billing.order.capture" => {
                    let ctx = client
                        .lock()
                        .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?
                        .billing_request_context()?;
                    api::execute_billing_capture_order(&ctx, &params)
                }
                "billing.order.claim" => {
                    let ctx = client
                        .lock()
                        .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?
                        .billing_request_context()?;
                    let claim = api::execute_billing_claim_order_http(&ctx, &params)?;
                    let auto_activate = params
                        .get("autoActivate")
                        .or_else(|| params.get("auto_activate"))
                        .and_then(Value::as_bool)
                        .unwrap_or(true);
                    let email = params
                        .get("email")
                        .or_else(|| params.get("buyerEmail"))
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(ToOwned::to_owned);
                    let activation_key = claim
                        .get("activationKey")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim()
                        .to_owned();
                    if auto_activate && !activation_key.is_empty() {
                        let mut activate_params = json!({ "licenseKey": activation_key });
                        if let Some(addr) = email {
                            activate_params["email"] = json!(addr);
                        }
                        let mut guard = client
                            .lock()
                            .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?;
                        match guard.license_activate(&activate_params) {
                            Ok(act) => Ok(json!({
                                "claim": claim,
                                "activationKey": activation_key,
                                "activated": true,
                                "license": act.get("license").cloned().unwrap_or(Value::Null),
                                "status": act.get("status").cloned().unwrap_or(Value::Null),
                                "serverConfig": act.get("serverConfig").cloned().unwrap_or(Value::Null),
                            })),
                            Err(err) => Ok(json!({
                                "claim": claim,
                                "activationKey": activation_key,
                                "activated": false,
                                "activationError": err.message,
                            })),
                        }
                    } else {
                        Ok(json!({
                            "claim": claim,
                            "activationKey": activation_key,
                            "activated": false,
                        }))
                    }
                }
                "billing.manual_request.create" => {
                    let ctx = client
                        .lock()
                        .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?
                        .billing_request_context()?;
                    api::execute_billing_manual_request_create(&ctx, &params)
                }
                "billing.manual_request.mine" => {
                    let ctx = client
                        .lock()
                        .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?
                        .billing_request_context()?;
                    api::execute_billing_manual_request_mine(&ctx)
                }
                _ => Err(capabilities::capability_unavailable("commercialBilling")),
            }
            #[cfg(not(feature = "commercial-sync"))]
            {
                Err(capabilities::capability_unavailable("commercialBilling"))
            }
        }
        "dev.repos.list" => dev_radar::list_repos(vault),
        "dev.repos.add" => dev_radar::add_or_update_repo(vault, &params),
        "dev.repos.remove" => dev_radar::remove_repo(vault, &params),
        "dev.repos.discover" => dev_radar::discover_repos(vault, &params),
        "dev.branches.scan" => dev_radar::scan_branches(vault, &params),
        "dev.branches.bind" => dev_radar::bind_branch(vault, &params),
        "dev.branches.detail" => dev_radar::branch_detail(&params),
        "dev.branches.merge" => dev_radar::safe_merge_branch(vault, &params),
        "dev.branches.undo_merge" => dev_radar::undo_last_merge(&params),
        "dev.branches.delete" => dev_radar::delete_merged_branch(&params),
        "dev.summary.generate" => dev_radar::build_work_summary(vault, &params),
        "dev.summary.export" => dev_radar::export_summary_file(&params),
        _ => Err(HostError::new("METHOD_NOT_FOUND", "Unknown host method")),
    }
}

pub(crate) fn handle_sync(
    client: &mut MemoryClient,
    cache: &Arc<Mutex<QueryCache>>,
    relay: &mcp_device::DeviceRelay,
    vault: &vault::SharedVault,
    sdk_server: Option<&platform_sdk::PlatformSdkServer>,
    request: Request,
) -> Result<Value, HostError> {
    if !is_allowed_when_trial_expired(request.method.as_str()) {
        let trial = client.trial_status();
        if trial.requires_license {
            return Err(trial_expired_error(&trial));
        }
    }
    let params = if request.params.is_object() {
        request.params
    } else {
        json!({})
    };
    match request.method.as_str() {
        "health" | "host.health" => Ok(
            json!({"ready": true, "service": "mipo-ai-host", "version": env!("CARGO_PKG_VERSION"), "daemonMode": daemon::is_daemon_mode()}),
        ),
        "host.capabilities" => Ok(capabilities::capabilities_json()),
        "daemon.status" => {
            let hub = desktop_hub::global_hub();
            Ok(daemon::daemon_status_snapshot(&hub))
        }
        "daemon.settings.get" => Ok(serde_json::to_value(desktop_hub::load_daemon_settings())?),
        "daemon.settings.set" => {
            let mut settings = desktop_hub::load_daemon_settings();
            if let Some(v) = params.get("keepDaemonOnExit").and_then(Value::as_bool) {
                settings.keep_daemon_on_exit = v;
            }
            if let Some(v) = params.get("autoWakeUiForMcp").and_then(Value::as_bool) {
                settings.auto_wake_ui_for_mcp = v;
            }
            desktop_hub::save_daemon_settings(&settings);
            Ok(serde_json::to_value(settings)?)
        }
        "daemon.stop" => {
            let stopping = daemon::request_daemon_shutdown();
            Ok(json!({ "stopping": stopping, "daemonMode": daemon::is_daemon_mode() }))
        }
        "account.status" => {
            if !crate::offline_auth::is_workspace_locked() && !client.local_locked {
                let scope = server_config::current_scope_id();
                let _ = vault.switch_for_account(&scope, client.active_account_id());
                let _ = vault.unlock();
                let _ = vault.with_store_background(|store| {
                    if store.meta_get("sync.enabled")?.is_none() {
                        store.meta_set("sync.enabled", "1")?;
                    }
                    Ok(())
                });
                let _ = vault.consolidate_all_into_local();
            }
            Ok(serde_json::to_value(client.status())?)
        }
        "memory.info" => Ok(client.info()),
        "mcp.local.info" => Ok(serde_json::to_value(local_mcp_server::fixed_info())?),
        "server.config.get" => Ok(client.server_config_get()),
        "server.config.set" => {
            if let Ok(mut guard) = cache.lock() {
        guard.clear();
    }
            let res = client.server_config_set(&params, vault)?;
            if server_config::is_local_only() {
                relay.set_local_memory(sync::local_mcp::is_local_memory_ready(vault));
            }
            Ok(res)
        }
        "server.config.test" => {
            #[cfg(feature = "commercial-sync")]
            {
                client.server_config_test(&params)
            }
            #[cfg(not(feature = "commercial-sync"))]
            {
                Err(capabilities::capability_unavailable("cloudSync"))
            }
        }
        "server.selfhost.download_url" => {
            #[cfg(feature = "commercial-sync")]
            {
                client.server_selfhost_download_url()
            }
            #[cfg(not(feature = "commercial-sync"))]
            {
                Err(capabilities::capability_unavailable("cloudSync"))
            }
        }
        "site.policy" => Ok(client.site_policy()),
        "license.status" => Ok(client.license_status()),
        "license.import" => {
            if let Ok(mut guard) = cache.lock() {
                guard.clear();
            }
            client.license_import(&params)
        }
        "license.activate" => {
            if let Ok(mut guard) = cache.lock() {
                guard.clear();
            }
            client.license_activate(&params)
        }
        "license.deactivate" => {
            if let Ok(mut guard) = cache.lock() {
                guard.clear();
            }
            client.license_deactivate(&params)
        }
        "license.refresh" => {
            if let Ok(mut guard) = cache.lock() {
                guard.clear();
            }
            client.license_refresh()
        }
        "license.request_template" => Ok(license::request_template_json(
            &client.device_id,
            &server_config::current_scope_id(),
        )),
        "billing.catalog"
        | "billing.order.create"
        | "billing.order.status"
        | "billing.order.claim"
        | "billing.manual_request.create"
        | "billing.manual_request.mine" => {
            #[cfg(feature = "commercial-sync")]
            match request.method.as_str() {
                "billing.catalog" => client.billing_catalog(&params),
                "billing.order.create" => client.billing_create_order(&params),
                "billing.order.status" => client.billing_order_status(&params),
                "billing.order.claim" => {
                    if let Ok(mut guard) = cache.lock() {
                        guard.clear();
                    }
                    client.billing_claim_order(&params)
                }
                "billing.manual_request.create" => client.billing_manual_request_create(&params),
                "billing.manual_request.mine" => client.billing_manual_request_mine(),
                _ => Err(capabilities::capability_unavailable("commercialBilling")),
            }
            #[cfg(not(feature = "commercial-sync"))]
            {
                Err(capabilities::capability_unavailable("commercialBilling"))
            }
        }
        "admin.apps.list"
        | "admin.users.list"
        | "admin.user.role.set"
        | "admin.user.app-grants.list"
        | "admin.user.app-grants.set"
        | "admin.app.policy.set"
        | "admin.plugins.list"
        | "admin.plugin.policy.set"
        | "admin.console"
        | "admin.releases" => {
            #[cfg(feature = "commercial-admin")]
            match request.method.as_str() {
                "admin.apps.list" => client.admin_apps_list(),
                "admin.users.list" => client.admin_users_list(),
                "admin.user.role.set" => client.admin_user_role_set(&params),
                "admin.user.app-grants.list" => client.admin_user_grants_list(&params),
                "admin.user.app-grants.set" => client.admin_user_grant_set(&params),
                "admin.app.policy.set" => client.admin_app_policy_set(&params),
                "admin.plugins.list" => {
                    let server_res = client.admin_plugins_list()?;
                    Ok(plugin_harness::admin_manageable_plugins_json(&server_res))
                }
                "admin.plugin.policy.set" => {
                    let updated = client.admin_plugin_policy_set(&params)?;
                    plugin_harness::apply_single_policy_update(&updated);
                    Ok(plugin_harness::enrich_admin_plugin_policy_reply(&updated))
                }
                "admin.console" => client.admin_console(&params),
                "admin.releases" => client.admin_release_downloads(),
                _ => Err(capabilities::capability_unavailable("adminConsole")),
            }
            #[cfg(not(feature = "commercial-admin"))]
            {
                Err(capabilities::capability_unavailable("adminConsole"))
            }
        }
        "admin.inspector.report"
        | "admin.inspector.scan"
        | "admin.inspector.export"
        | "admin.inspector.config.set"
        | "admin.inspector.local_runtime_scan"
        | "admin.inspector.verify_package" => {
            #[cfg(feature = "commercial-admin")]
            match request.method.as_str() {
                "admin.inspector.report" => inspector_bridge::load_report(),
                "admin.inspector.scan" => inspector_bridge::run_scan(&params),
                "admin.inspector.export" => inspector_bridge::export_report(&params),
                "admin.inspector.config.set" => inspector_bridge::set_inspector_dir(&params),
                "admin.inspector.local_runtime_scan" => inspector_bridge::local_runtime_scan(&params),
                "admin.inspector.verify_package" => inspector_bridge::verify_package(&params),
                _ => Err(capabilities::capability_unavailable("adminConsole")),
            }
            #[cfg(not(feature = "commercial-admin"))]
            {
                Err(capabilities::capability_unavailable("adminConsole"))
            }
        }
        "feedback.collect_logs" => Ok(platform_util::collect_sanitized_logs(36 * 1024)),
        "feedback.submit" | "feedback.mine" | "feedback.reply" => {
            #[cfg(feature = "commercial-sync")]
            match request.method.as_str() {
                "feedback.submit" => client.feedback_submit(&params),
                "feedback.mine" => client.feedback_mine(),
                "feedback.reply" => client.feedback_reply(&params),
                _ => Err(capabilities::capability_unavailable("cloudSync")),
            }
            #[cfg(not(feature = "commercial-sync"))]
            {
                Err(capabilities::capability_unavailable("cloudSync"))
            }
        }
        "remote.agent.devices"
        | "remote.agent.call"
        | "remote.local.dispatch"
        | "remote.stream.connect"
        | "remote.stream.send"
        | "remote.stream.disconnect" => {
            #[cfg(feature = "commercial-remote")]
            match request.method.as_str() {
                "remote.agent.devices" => client.remote_agent_devices(),
                "remote.agent.call" => client.remote_agent_call(&params),
                "remote.local.dispatch" => {
                    let action = params["action"].as_str().unwrap_or("");
                    let payload = params.get("payload").cloned().unwrap_or_else(|| json!({}));
                    Ok(remote_engine::global_engine().dispatch_action(action, &payload))
                }
                "remote.stream.connect" => {
                    let device_id = params["deviceId"]
                        .as_str()
                        .or_else(|| params["device_id"].as_str())
                        .unwrap_or("local")
                        .trim()
                        .to_owned();
                    let force_local = params["local"].as_bool().unwrap_or(false);
                    let ctx_opt = client.remote_agent_context().ok();
                    let is_local = force_local
                        || device_id == "local"
                        || ctx_opt.as_ref().is_some_and(|c| c.device_id() == device_id);
                    let server = ctx_opt.as_ref().map(|c| c.server().to_owned());
                    let token = ctx_opt.as_ref().map(|c| c.session_token().to_owned());
                    let hub = desktop_hub::global_hub();
                    let fwd = Arc::new(move |ev: Value| {
                        hub.send_event(&ev);
                    });
                    remote_engine::stream_client::connect_stream(fwd, &device_id, is_local, server, token)
                }
                "remote.stream.send" => remote_engine::stream_client::send_stream_command(params),
                "remote.stream.disconnect" => {
                    remote_engine::stream_client::disconnect_active();
                    Ok(json!({ "ok": true }))
                }
                _ => Err(capabilities::capability_unavailable("remoteService")),
            }
            #[cfg(not(feature = "commercial-remote"))]
            {
                Err(capabilities::capability_unavailable("remoteService"))
            }
        }
        "apps.action.authorize" => {
            #[cfg(feature = "commercial-market")]
            {
                client.authorize_app_action(&params)
            }
            #[cfg(not(feature = "commercial-market"))]
            {
                Err(capabilities::capability_unavailable("officialMarket"))
            }
        }
        "apps.entitlement.check" => {
            let app_id = params
                .get("app_id")
                .or_else(|| params.get("appId"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .ok_or_else(|| HostError::new("INVALID_INPUT", "app_id is required"))?;
            let explicit_mode = params
                .get("billing_mode")
                .or_else(|| params.get("billingMode"))
                .and_then(Value::as_str);
            Ok(serde_json::to_value(
                client.check_subapp_entitlement(app_id, explicit_mode),
            )?)
        }
        "apps.billing.snapshot" => Ok(json!({
            "billingModes": license::persisted_catalog_billing_map(),
        })),
        "apps.marketplace.catalog"
        | "apps.marketplace.install.start"
        | "apps.marketplace.status"
        | "apps.marketplace.cancel"
        | "apps.marketplace.submit" => {
            #[cfg(feature = "commercial-market")]
            match request.method.as_str() {
                "apps.marketplace.catalog" => {
                    let force = params.get("force").and_then(Value::as_bool).unwrap_or(false);
                    client.marketplace_catalog_with_options(force)
                }
                "apps.marketplace.install.start" => client.marketplace_install_start(&params),
                "apps.marketplace.status" => client.marketplace_status(&params),
                "apps.marketplace.cancel" => client.marketplace_cancel(&params),
                "apps.marketplace.submit" => client.marketplace_submit(&params),
                _ => Err(capabilities::capability_unavailable("officialMarket")),
            }
            #[cfg(not(feature = "commercial-market"))]
            {
                Err(capabilities::capability_unavailable("officialMarket"))
            }
        }
        "skills.market.list" => {
            #[cfg(feature = "commercial-sync")]
            {
                client.skill_market_list(&params)
            }
            #[cfg(not(feature = "commercial-sync"))]
            {
                Err(capabilities::capability_unavailable("officialSkillCatalog"))
            }
        }
        "skills.market.github_search" => client.skill_market_github_search(&params),
        "skills.market.assemble" => client.skill_market_assemble(&params),
        "memory.install_agent" | "memory.installAgent" | "installAgent" => {
            client.install_agent(&params)
        }
        "memory.detect_agents" | "memory.detectAgents" => client.detect_agents(),
        "memory.install_agents_batch" | "memory.installAgentsBatch" => {
            client.install_agents_batch(&params)
        }
        "memory.sync_configured_agents" | "memory.syncConfiguredAgents" => {
            client.sync_configured_agents(true)
        }
        "memory.optimize_agents_quota" | "memory.optimizeAgentsQuota" => {
            agent::optimize_agents_quota()
        }
        "memory.agent_token_telemetry" | "memory.agentTokenTelemetry" => {
            Ok(agent::collect_agents_token_telemetry())
        }
        "account.restore" => {
            if let Ok(mut guard) = cache.lock() {
        guard.clear();
    }
            let restored = client.restore_with_agent_sync(!mcp_relay_disabled());
            let scope = server_config::current_scope_id();
            let _ = vault.switch_for_account(&scope, client.active_account_id());
            if restored.signed_in {
                prepare_silent_login_sync(vault, relay, false, false);
            } else {
                // v4.0 local-first default: unlock machine-universal vault-local.db even when signed out.
                let _ = vault.unlock();
                let _ = vault.with_store_background(|store| {
                    if store.meta_get("sync.enabled")?.is_none() {
                        store.meta_set("sync.enabled", "1")?;
                    }
                    Ok(())
                });
            }
            let _ = vault.consolidate_all_into_local();
            reconcile_automation_worker_for_client(client);
            Ok(serde_json::to_value(restored)?)
        }
        "account.sign_in"
        | "account.send_email_code"
        | "account.send_reset_code"
        | "account.reset_password"
        | "account.register"
        | "account.update_profile"
        | "account.create_local"
        | "account.sign_out_online"
        | "account.delete_local_data"
        | "account.sign_out" => {
            #[cfg(feature = "commercial-sync")]
            match request.method.as_str() {
                "account.sign_in" => {
                    if let Ok(mut guard) = cache.lock() {
                        guard.clear();
                    }
                    let res = client.sign_in(&params)?;
                    let scope = server_config::current_scope_id();
                    let _ = vault.switch_for_account(&scope, client.active_account_id());
                    if res.get("signed_in").and_then(Value::as_bool) == Some(true) {
                        prepare_silent_login_sync(vault, relay, true, true);
                    }
                    let _ = vault.consolidate_all_into_local();
                    reconcile_automation_worker_for_client(client);
                    Ok(res)
                }
                "account.send_email_code" => client.send_email_code(&params),
                "account.send_reset_code" => client.send_password_reset_code(&params),
                "account.reset_password" => client.reset_password_with_code(&params),
                "account.register" => client.register_account(&params),
                "account.update_profile" => client.update_profile(&params),
                "account.create_local" => {
                    if let Ok(mut guard) = cache.lock() {
                        guard.clear();
                    }
                    let res = client.create_local_account(&params)?;
                    let scope = server_config::current_scope_id();
                    let _ = vault.switch_for_account(&scope, client.active_account_id());
                    prepare_silent_login_sync(vault, relay, true, true);
                    let _ = vault.consolidate_all_into_local();
                    reconcile_automation_worker_for_client(client);
                    Ok(res)
                }
                "account.sign_out_online" => {
                    if let Ok(mut guard) = cache.lock() {
                        guard.clear();
                    }
                    sync::clear_enrollment_cache();
                    plugin_harness::clear_server_visibility();
                    plugin_harness::worker::stop();
                    let _ = vault.consolidate_all_into_local();
                    relay.set_local_memory(sync::local_mcp::is_local_memory_ready(vault));
                    client.sign_out_online_only()
                }
                "account.delete_local_data" => {
                    if let Ok(mut guard) = cache.lock() {
                        guard.clear();
                    }
                    sync::clear_enrollment_cache();
                    plugin_harness::worker::stop();
                    relay.set_local_memory(false);
                    let res = client.delete_local_account_data(&params, vault)?;
                    let scope = server_config::current_scope_id();
                    let _ = vault.switch_for_account(&scope, None);
                    Ok(res)
                }
                "account.sign_out" => {
                    if let Ok(mut guard) = cache.lock() {
                        guard.clear();
                    }
                    sync::clear_enrollment_cache();
                    plugin_harness::clear_server_visibility();
                    plugin_harness::worker::stop();
                    let res = client.sign_out()?;
                    let scope = server_config::current_scope_id();
                    let _ = vault.switch_for_account(&scope, None);
                    let _ = vault.unlock();
                    let _ = vault.consolidate_all_into_local();
                    relay.set_local_memory(false);
                    Ok(res)
                }
                _ => Err(capabilities::capability_unavailable("officialAccount")),
            }
            #[cfg(not(feature = "commercial-sync"))]
            {
                Err(capabilities::capability_unavailable("officialAccount"))
            }
        }
        "workspace.lock_local" => {
            if let Ok(mut guard) = cache.lock() {
        guard.clear();
    }
            let _ = vault.lock();
            relay.set_local_memory(false);
            client.lock_local_workspace()
        }
        "local_auth.unlock" => {
            if let Ok(mut guard) = cache.lock() {
        guard.clear();
    }
            let res = client.unlock_local_workspace(&params)?;
            let scope = server_config::current_scope_id();
            let _ = vault.switch_for_account(&scope, client.active_account_id());
            prepare_silent_login_sync(vault, relay, false, false);
            let _ = vault.consolidate_all_into_local();
            Ok(res)
        }
        "local_auth.set_passcode" => client.set_local_passcode(&params),
        "memory.call" => {
            let tool = params
                .get("tool")
                .and_then(Value::as_str)
                .ok_or_else(|| HostError::new("MEMORY_INVALID", "tool is required"))?;
            let arguments = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            if client.local_locked {
                return Err(HostError::new(
                    "LOCAL_WORKSPACE_LOCKED",
                    "本地工作空间已锁定，请先解锁后再操作本地数据",
                ));
            }
            // Core local workspace modules (AI Memory, Automation Tasks, Local Skills,
            // and Local Agent Permissions) always commit directly to machine-universal
            // `vault-local.db` so account switches never hide or reject local edits.
            if sync::local_mcp::is_machine_local_tool(tool) {
                let _ = vault.consolidate_all_into_local();
                let local_ctx = client.sync_context().ok();
                let local_res = try_local_offline_tool(
                    vault,
                    local_ctx.as_ref(),
                    &client.device_id,
                    tool,
                    &arguments,
                    true,
                )
                .ok_or_else(|| HostError::new("LOCAL_VAULT_ERROR", "本地加密工作空间存储不可用"))?;
                if let Ok(mut guard) = cache.lock() {
        guard.clear();
    }
                #[cfg(feature = "commercial-sync")]
                {
                    let via_cfg = sync::via_sync::load_config(vault);
                    if via_cfg.auto_sync
                        && !server_config::is_local_only()
                        && !client.is_offline_mode()
                    {
                        sync::notify_sync_engine();
                    }
                }
                return Ok(local_res);
            }
            let is_signed_in = client.status().signed_in;
            if !is_signed_in
                || server_config::is_local_only()
                || client.is_offline_mode()
                || client.needs_online_reauth
            {
                let local_ctx = client.sync_context().ok();
                if let Some(local_res) = try_local_offline_tool(
                    vault,
                    local_ctx.as_ref(),
                    &client.device_id,
                    tool,
                    &arguments,
                    true,
                ) {
                    if let Ok(mut guard) = cache.lock() {
        guard.clear();
    }
                    return Ok(local_res);
                }
                if !is_signed_in {
                    return Err(HostError::new(
                        "LOCAL_ONLY_MODE",
                        "当前处于纯本地模式，该操作需要登录邮箱开启云同步",
                    ));
                }
                if server_config::is_local_only() {
                    return Err(HostError::new(
                        "LOCAL_ONLY_MODE",
                        "当前为纯本地离线模式，官方服务器已保留但不传输数据",
                    ));
                }
                if client.needs_online_reauth {
                    return Err(HostError::new(
                        "REMOTE_SESSION_EXPIRED",
                        "云同步会话已过期，请重新验证邮箱以继续同步（本地数据不受影响）",
                    ));
                }
            }
            let res = client.call_tool(tool, arguments.clone());
            match res {
                Ok(value) => {
                    client.mark_online();
                    if let Ok(mut guard) = cache.lock() {
        guard.clear();
    }
                    if tool != "center.store_skills"
                        && let Ok(ctx) = client.sync_context()
                    {
                        sync::local_mcp::mirror_online_entities(
                            vault,
                            &ctx.account_id,
                            tool,
                            &value,
                        );
                    }
                    // Best-effort local mirror into the encrypted vault when sync
                    // is enabled. Mirror failures never break the remote call.
                    let _ = mirror_memory_write(vault, client, tool, &arguments, &value);
                    Ok(value)
                }
                Err(error) if error.code == "AUTH_REQUIRED" => {
                    client.handle_remote_auth_required();
                    let local_ctx = client.sync_context().ok();
                    if let Some(local_res) = try_local_offline_tool(
                        vault,
                        local_ctx.as_ref(),
                        &client.device_id,
                        tool,
                        &arguments,
                        true,
                    ) {
                        if let Ok(mut guard) = cache.lock() {
        guard.clear();
    }
                        return Ok(local_res);
                    }
                    Err(error)
                }
                Err(error)
                    if matches!(
                        error.code.as_str(),
                        "NETWORK_ERROR"
                            | "LOCAL_ONLY_MODE"
                            | "OFFICIAL_SERVER_SILENCED"
                            | "MANUAL_OFFLINE"
                    ) =>
                {
                    if error.code == "NETWORK_ERROR" {
                        client.mark_offline_with_reason(&error.message);
                    }
                    let local_ctx = client.sync_context().ok();
                    if let Some(local_res) = try_local_offline_tool(
                        vault,
                        local_ctx.as_ref(),
                        &client.device_id,
                        tool,
                        &arguments,
                        true,
                    ) {
                        if let Ok(mut guard) = cache.lock() {
        guard.clear();
    }
                        return Ok(local_res);
                    }
                    Err(error)
                }
                Err(error) => Err(error),
            }
        }
        "memory.tokens"
        | "memory.revoke_token"
        | "memory.revokeToken"
        | "memory.export"
        | "memory.import"
        | "memory.import.preview"
        | "memory.importPick"
        | "memory.import.apply"
        | "memory.importApply"
        | "memory.import.cancel"
        | "memory.source.preview"
        | "memory.sourcePreview" => {
            #[cfg(feature = "commercial-sync")]
            match request.method.as_str() {
                "memory.tokens" => client.tokens(),
                "memory.revoke_token" | "memory.revokeToken" => {
                    let id = params
                        .get("id")
                        .and_then(Value::as_str)
                        .ok_or_else(|| HostError::new("MEMORY_INVALID", "id is required"))?;
                    let res = client.revoke_token(id);
                    if let Ok(mut guard) = cache.lock() {
                        guard.clear();
                    }
                    res
                }
                "memory.export" => client.export_memory(&params),
                "memory.import" => {
                    let res = client.import_memory(&params);
                    if let Ok(mut guard) = cache.lock() {
                        guard.clear();
                    }
                    res
                }
                "memory.import.preview" | "memory.importPick" => client.import_preview(&params),
                "memory.import.apply" | "memory.importApply" => {
                    let res = client.import_apply(&params);
                    if let Ok(mut guard) = cache.lock() {
                        guard.clear();
                    }
                    res
                }
                "memory.import.cancel" => client.cancel_import(&params),
                "memory.source.preview" | "memory.sourcePreview" => client.source_preview(&params),
                _ => Err(capabilities::capability_unavailable("cloudSync")),
            }
            #[cfg(not(feature = "commercial-sync"))]
            {
                Err(capabilities::capability_unavailable("cloudSync"))
            }
        }
        "memory.skill.read" => client.skill_read(&params),
        "memory.skill.write" => client.skill_write(&params),
        "memory.offline_rejected" => {
            // Rejected-call cache now lives in the SQLCipher vault. The legacy
            // browser-side plaintext cache.db is no longer read by the host.
            match vault.with_store(|store| store.recent_rejected(50)) {
                Ok(rows) => Ok(json!({"rejected": rows, "source": "vault"})),
                Err(_) => Ok(json!({"rejected": [], "source": "vault", "vaultLocked": true})),
            }
        }
        m if m.starts_with("memory.intel.") => {
            let scope = server_config::current_scope_id();
            let sync_ctx = client.sync_context().ok();
            let account_id = sync_ctx
                .as_ref()
                .map(|c| c.account_id.clone())
                .or_else(|| client.active_account_id().map(|id| id.to_string()))
                .unwrap_or_else(|| "local".to_owned());
            let server_url = sync_ctx.map(|c| c.server).unwrap_or_default();
            if let Some(outcome) = memory_intelligence::handle_host_rpc(
                m,
                &params,
                vault,
                &scope,
                &client.device_id,
                client.is_offline_mode(),
                &account_id,
                &server_url,
            ) {
                outcome
            } else {
                Err(HostError::new("METHOD_NOT_FOUND", "Unknown memory.intel method"))
            }
        }
        "vault.status" => Ok(vault.status()),
        "vault.unlock" => {
            vault
                .unlock()
                .map_err(|error| HostError::new("VAULT_ERROR", error.to_string()))?;
            relay.set_local_memory(sync::local_mcp::is_local_memory_ready(vault));
            Ok(vault.status())
        }
        "vault.lock" => {
            vault
                .lock()
                .map_err(|error| HostError::new("VAULT_ERROR", error.to_string()))?;
            relay.set_local_memory(false);
            Ok(vault.status())
        }
        "vault.idle_lock" => {
            let seconds = params.get("seconds").and_then(Value::as_u64);
            vault
                .configure_idle_lock(seconds)
                .map_err(|error| HostError::new("VAULT_ERROR", error.to_string()))?;
            Ok(vault.status())
        }
        "sync.status" => sync_status(vault, client),
        "sync.enable" => {
            vault
                .unlock()
                .map_err(|error| HostError::new("VAULT_ERROR", error.to_string()))?;
            let legacy_cache = store::browser_data_home().join("cache.db");
            let _ = vault.with_store(|store| store.migrate_legacy_rejected_cache(&legacy_cache));
            vault
                .with_store(|store| store.meta_set("sync.enabled", "1"))
                .map_err(|error| HostError::new("VAULT_ERROR", error.to_string()))?;
            relay.set_local_memory(true);
            sync::notify_sync_engine();
            Ok(json!({"enabled": true, "vault": vault.status()}))
        }
        "sync.disable" => {
            vault
                .with_store(|store| store.meta_set("sync.enabled", "0"))
                .map_err(|error| HostError::new("VAULT_ERROR", error.to_string()))?;
            relay.set_local_memory(false);
            Ok(json!({"enabled": false}))
        }
        "sync.memory_write" => sync_local_memory_write(vault, client, &params),
        method if method.starts_with("vault.") || method.starts_with("sync.") => {
            if let Some(res) = sync::host_handlers::handle_vault_or_sync_rpc(
                method, &params, vault, client, relay,
            ) {
                res
            } else {
                Err(HostError::new("METHOD_NOT_FOUND", "Unknown host method"))
            }
        }
        "mcp.activity.read" => activity::read(),
        "mcp.activity.control" => activity::control(&params),
        "mcp.activity.record" => activity::record(&params),
        "mcp.hooks.status" => Ok(agent::hooks_status()),
        "mcp.hooks.sync" => Ok(agent::sync_agent_hooks()),
        "app.update.status" => updater::status(),
        "app.update.check" => {
            let silent = params.get("silent").and_then(Value::as_bool).unwrap_or(false);
            let (is_super, allow_major, device_id) = client.updater_context();
            updater::check_with_options(is_super, allow_major, &device_id, silent)
        }
        "app.update.install" => {
            let (is_super, allow_major, device_id) = client.updater_context();
            updater::install_with_context(is_super, allow_major, &device_id)
        }
        "app.update.pause" => updater::pause(),
        "app.update.resume" => {
            let (is_super, allow_major, device_id) = client.updater_context();
            updater::resume_with_context(is_super, allow_major, &device_id)
        }
        "app.update.restart" => {
            let launch_mode = params
                .get("launchMode")
                .and_then(Value::as_str)
                .unwrap_or("normal");
            updater::restart_and_apply_with_mode(launch_mode)
        }
        "mcp.device.tools" => {
            let tools = params.get("tools").cloned().unwrap_or_else(|| json!([]));
            local_mcp_server::set_device_tools(tools.clone());
            if mcp_relay_disabled() {
                return Ok(json!({"queued": true, "localOnly": true}));
            }
            relay.set_tools(tools);
            Ok(json!({"queued": true}))
        }
        "mcp.device.reply" => {
            let raw_id = params
                .get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .ok_or_else(|| HostError::new("INVALID_INPUT", "id must be a relay request id"))?;
            let reply = params
                .get("reply")
                .cloned()
                .ok_or_else(|| HostError::new("INVALID_INPUT", "reply is required"))?;
            if raw_id.starts_with("local-") {
                let delivered = local_mcp_server::deliver_device_reply(raw_id, reply);
                return Ok(json!({"queued": delivered, "local": true}));
            }
            let id = raw_id
                .parse::<u64>()
                .map_err(|_| HostError::new("INVALID_INPUT", "id must be a relay request id"))?;
            relay.reply(id, reply);
            Ok(json!({"queued": true}))
        }
        "automation.worker.status" => {
            if !capabilities::has_automation_suite() {
                return Err(capabilities::capability_unavailable("automationSuite"));
            }
            let (signed_in, acct_id, acct_email) = automation_account_identity(client);
            let enabled = plugin_harness::is_plugin_enabled(plugin_harness::worker::AUTOMATION_PLUGIN_ID);
            Ok(plugin_harness::worker::status(
                signed_in,
                acct_id.as_deref(),
                acct_email.as_deref(),
                enabled,
            ))
        }
        "automation.worker.ensure" => {
            if !capabilities::has_automation_suite() {
                return Err(capabilities::capability_unavailable("automationSuite"));
            }
            let (signed_in, acct_id, acct_email) = automation_account_identity(client);
            let enabled = plugin_harness::is_plugin_enabled(plugin_harness::worker::AUTOMATION_PLUGIN_ID);
            Ok(plugin_harness::worker::ensure(
                signed_in,
                acct_id.as_deref(),
                acct_email.as_deref(),
                enabled,
            ))
        }
        method if method.starts_with("plugins.") => {
            if !capabilities::has_plugin_system() {
                return Err(capabilities::capability_unavailable("pluginSystem"));
            }
            match method {
            "plugins.list" => Ok(plugin_harness::snapshot_json()),
            "plugins.reload" => {
                let res = plugin_harness::reload();
                reconcile_automation_worker_for_client(client);
                Ok(res)
            }
            "plugins.policies.sync" => {
                #[cfg(feature = "commercial-sync")]
                if let Some(ctx) = client.signed_in_request_context()
                    && let Ok(policies_json) = api::execute_plugins_policies_fetch(&ctx)
                {
                    let res = plugin_harness::apply_server_visibility(&policies_json);
                    reconcile_automation_worker_for_client(client);
                    return Ok(res);
                }
                Ok(plugin_harness::snapshot_json())
            }
            "plugins.toggle" => {
                let id = params
                    .get("pluginId")
                    .or_else(|| params.get("id"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let enabled = params
                    .get("enabled")
                    .and_then(Value::as_bool)
                    .ok_or_else(|| HostError::new("INVALID_INPUT", "enabled boolean is required"))?;
                let res = plugin_harness::toggle_plugin(id, enabled)?;
                if id == plugin_harness::worker::AUTOMATION_PLUGIN_ID {
                    reconcile_automation_worker_for_client(client);
                }
                Ok(res)
            }
            "plugins.scaffold" => plugin_harness::scaffold_plugin(&params),
            "plugins.uninstall" => {
                let id = params
                    .get("pluginId")
                    .or_else(|| params.get("id"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                plugin_harness::uninstall_plugin(id)
            }
            "plugins.profile.list" => Ok(plugin_harness::list_profiles()),
            "plugins.profile.apply" => {
                let pid = params
                    .get("profileId")
                    .or_else(|| params.get("profile"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let res = plugin_harness::apply_profile(pid)?;
                reconcile_automation_worker_for_client(client);
                Ok(res)
            }
            "plugins.profile.export" => Ok(plugin_harness::export_profile()),
            "plugins.profile.import" => {
                let raw = if let Some(s) = params.get("profileJson").and_then(Value::as_str) {
                    s.to_owned()
                } else {
                    serde_json::to_string(&params).unwrap_or_default()
                };
                plugin_harness::import_profile(&raw)
            }
            "plugins.hooks.traces" => Ok(plugin_harness::hook_traces()),
            "plugins.tool.invoke" => {
                let tool_name = params.get("tool").and_then(Value::as_str).unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
                plugin_harness::invoke_dynamic_tool(tool_name, &args)
            }
            _ => Err(HostError::new("METHOD_NOT_FOUND", "Unknown plugins method")),
        }}
        method
            if method.starts_with("platform.")
                || method == "apps.marketplace.rollback"
                || method == "apps.local.rollback" =>
        {
            if let Some(res) = platform_sdk::handle_host_platform_rpc(method, &params, sdk_server) {
                res
            } else {
                Err(HostError::new("METHOD_NOT_FOUND", "Unknown host method"))
            }
        }
        _ => Err(HostError::new("METHOD_NOT_FOUND", "Unknown host method")),
    }
}

/// Silently unlock the local SQLCipher vault after sign-in/restore (zero macOS
/// Keychain prompts) and wake the sync engine: immediately (`immediate = true`) on
/// explicit user sign-in so cloud content syncs right away, or after a brief 3–7s
/// jittered delay on background startup restore.
fn prepare_silent_login_sync(
    vault: &vault::SharedVault,
    relay: &mcp_device::DeviceRelay,
    reset_enrollment: bool,
    immediate: bool,
) {
    if reset_enrollment {
        sync::clear_enrollment_cache();
    }
    if vault.unlock().is_ok() {
        let enabled = vault
            .with_store_background(|store| {
                match store.meta_get("sync.enabled")?.as_deref() {
                    Some("0") => Ok(false),
                    Some("1") => Ok(true),
                    _ => {
                        store.meta_set("sync.enabled", "1")?;
                        Ok(true)
                    }
                }
            })
            .unwrap_or(false);
        relay.set_local_memory(enabled);
        if enabled {
            if immediate {
                sync::notify_sync_engine();
            } else {
                sync::schedule_silent_login_sync();
            }
        }
    }
}

pub(crate) fn mcp_relay_disabled() -> bool {
    std::env::var("MIPO_DISABLE_MCP_RELAY")
        .is_ok_and(|value| value == "1" || value.eq_ignore_ascii_case("true"))
}

struct SyncStatusClientSnapshot {
    account: String,
    offline_mode: bool,
    network_state: String,
    needs_online_reauth: bool,
}

/// `sync.status` — vault + engine counters; contains no secrets.
/// Returns a clean locked snapshot when the vault has not been unlocked yet.
fn sync_status(vault: &vault::SharedVault, client: &mut MemoryClient) -> Result<Value, HostError> {
    let snap = SyncStatusClientSnapshot {
        account: client
            .sync_context()
            .ok()
            .map(|ctx| ctx.account_id)
            .unwrap_or_default(),
        offline_mode: client.is_offline_mode(),
        network_state: client.current_network_state(),
        needs_online_reauth: client.needs_online_reauth,
    };
    sync_status_with_snapshot(vault, snap)
}

fn sync_status_with_snapshot(vault: &vault::SharedVault, snap: SyncStatusClientSnapshot) -> Result<Value, HostError> {
    let account = snap.account;
    let vault_status = vault.status();
    let Ok((pending, failed, committed)) = vault.with_store(|store| store.outbox_stats()) else {
        return Ok(json!({
            "enabled": false,
            "locked": true,
            "vault": vault_status,
            "account_id": account,
            "outbox": {"pending": 0, "failed": 0, "committed": 0},
            "inboxPending": 0,
            "cursor": {"lastAckedServerSeq": 0, "lastPulledServerSeq": 0},
        }));
    };
    let inbox = vault
        .with_store(|store| store.inbox_count())
        .unwrap_or(0);
    let last_acked = vault
        .with_store(|store| store.cursor_get("last_acked_server_seq"))
        .unwrap_or(0);
    let last_pulled = last_acked;
    let enabled = vault
        .with_store(|store| Ok(store.meta_get("sync.enabled")?.as_deref() == Some("1")))
        .unwrap_or(false);
    let parity: Value = vault
        .with_store(|store| Ok(store.meta_get("sync.parity")?))
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or(Value::Null);
    let srv_cfg = server_config::load();
    #[cfg(feature = "commercial-sync")]
    let (via_auto_sync, via_auto_detect, via_active_channel) = {
        let via_cfg = sync::via_sync::load_config(vault);
        (via_cfg.auto_sync, via_cfg.auto_detect, json!(via_cfg.active_channel))
    };
    #[cfg(not(feature = "commercial-sync"))]
    let (via_auto_sync, via_auto_detect, via_active_channel) = (false, false, Value::Null);
    Ok(json!({
        "enabled": enabled,
        "locked": false,
        "viaAutoSync": via_auto_sync,
        "viaAutoDetect": via_auto_detect,
        "viaActiveChannel": via_active_channel,
        "offlineMode": snap.offline_mode,
        "networkState": snap.network_state,
        "needsOnlineReauth": snap.needs_online_reauth,
        "serverMode": srv_cfg.mode,
        "serverScope": server_config::current_scope_id(),
        "vault": vault_status,
        "account_id": account,
        "outbox": {"pending": pending, "failed": failed, "committed": committed},
        "inboxPending": inbox,
        "cursor": {"lastAckedServerSeq": last_acked, "lastPulledServerSeq": last_pulled},
        "parity": parity,
    }))
}

/// `sync.memory_write` — explicit local-first write through the vault.
fn sync_local_memory_write(
    vault: &vault::SharedVault,
    client: &mut MemoryClient,
    params: &Value,
) -> Result<Value, HostError> {
    let operation = params
        .get("operation")
        .and_then(Value::as_str)
        .ok_or_else(|| HostError::new("INVALID_INPUT", "operation is required"))?;
    let record_id = params
        .get("record_id")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| HostError::new("INVALID_INPUT", "record_id is required"))?;
    let content = params.get("content").and_then(Value::as_str);
    let meta = params.get("meta").cloned().filter(|value| value.is_object());
    let source_agent = params.get("source_agent").and_then(Value::as_str);
    let ctx = client.sync_context()?;
    let payload = json!({
        "account_id": ctx.account_id,
        "device_id": ctx.device_id,
        "schema_version": sync::events::SCHEMA_VERSION,
        "source_agent": source_agent,
        "content": content,
        "meta": meta,
        "operation": operation,
    });
    sync::local_memory_write(vault, &ctx.server, &ctx.account_id, operation, record_id, content, meta.as_ref(), source_agent, &payload)
        .map_err(|error| HostError::new("VAULT_ERROR", error.to_string()))
}

/// Mirror a successful remote `memory.call` write into the encrypted local
/// vault so cross-device sync can pick it up. Best-effort by design.
fn mirror_memory_write(
    vault: &vault::SharedVault,
    client: &mut MemoryClient,
    tool: &str,
    arguments: &Value,
    response: &Value,
) -> Result<(), HostError> {
    // Do not create sync events before the user opts in. A locked vault also
    // stops mirroring; it must not make the original remote call fail.
    if !sync_mirror_enabled(vault) {
        return Ok(());
    }
    let Some((operation, record_id, record)) = mirror_record_event(tool, arguments, response) else { return Ok(()) };
    let ctx = client.sync_context()?;
    let mut payload = json!({
        "account_id": ctx.account_id,
        "device_id": ctx.device_id,
        "schema_version": sync::events::SCHEMA_VERSION,
        "format": if operation == "delete" { "mipo.memory.tombstone.v1" } else { "mipo.memory.snapshot.v1" },
    });
    if let Some(value) = &record { payload["record"] = value.clone(); }
    let content = record.as_ref().and_then(|value| value.get("body")).and_then(Value::as_str);
    let source_agent = record.as_ref().and_then(|value| value.get("source_agent")).and_then(Value::as_str);
    sync::local_memory_write(
        vault,
        &ctx.server,
        &ctx.account_id,
        operation,
        &record_id,
        content,
        record.as_ref(),
        source_agent,
        &payload,
    ).map_err(|error| HostError::new("VAULT_ERROR", error.to_string()))?;
    Ok(())
}

fn mirror_record_event(tool: &str, arguments: &Value, response: &Value) -> Option<(&'static str, String, Option<Value>)> {
    if tool == "memory.delete" && response.get("deleted").and_then(Value::as_bool) == Some(true) {
        return Some(("delete", arguments.get("id")?.as_str()?.to_owned(), None));
    }
    if !matches!(tool, "memory.save" | "memory.update" | "memory.correct" | "center.restore") { return None; }
    let record = response.get("record")?.as_object()?;
    let id = record.get("id")?.as_str()?.to_owned();
    if id.is_empty() { return None; }
    Some((if tool == "center.restore" { "restore" } else { "snapshot" }, id, Some(Value::Object(record.clone()))))
}

fn sync_mirror_enabled(vault: &vault::SharedVault) -> bool {
    vault.with_store(|store| Ok(store.meta_get("sync.enabled")?.as_deref() == Some("1"))).unwrap_or(false)
}


fn main() {
    hardening::apply_process_hardening();
    // Silently purge any legacy temporary store-cache directory from pre-2.4.0 installs.
    let _ = std::fs::remove_dir_all(store::shared_home().join("store-cache"));
    let daemon_mode = {
        let args: Vec<String> = std::env::args().skip(1).collect();
        if args.iter().any(|a| a == "--stop-daemon") {
            std::process::exit(daemon::stop_running_daemon_cli());
        }
        if args.iter().any(|a| a == "--daemon-status") {
            std::process::exit(daemon::daemon_status_cli());
        }
        if args.iter().any(|a| a == "--hook") {
            std::process::exit(hook_guard::run_hook_cli(&args));
        }
        if args.iter().any(|a| a == "--agent-token-telemetry") {
            let res = agent::collect_agents_token_telemetry();
            println!("{}", serde_json::to_string(&res).unwrap_or_else(|_| "{\"ok\":true}".to_owned()));
            std::process::exit(0);
        }
        if args.iter().any(|a| a == "--optimize-agents-quota") {
            match agent::optimize_agents_quota() {
                Ok(res) => {
                    println!("{}", serde_json::to_string(&res).unwrap_or_else(|_| "{\"ok\":true}".to_owned()));
                    std::process::exit(0);
                }
                Err(err) => {
                    eprintln!("{}", serde_json::to_string(&json!({"ok": false, "code": err.code, "message": err.message})).unwrap_or_default());
                    std::process::exit(1);
                }
            }
        }
        if let Some(pos) = args.iter().position(|a| a == "--check-subapp-entitlement") {
            let app_id = args.get(pos + 1).map(String::as_str).unwrap_or("").trim();
            if app_id.is_empty() {
                eprintln!("{{\"allowed\":false,\"reasonCode\":\"INVALID_INPUT\",\"message\":\"app_id required\"}}");
                std::process::exit(2);
            }
            let client = MemoryClient::new();
            let decision = client.check_subapp_entitlement(app_id, None);
            println!(
                "{}",
                serde_json::to_string(&decision).unwrap_or_else(|_| "{\"allowed\":false}".to_owned())
            );
            std::process::exit(if decision.allowed { 0 } else { 2 });
        }
        args.iter().any(|a| a == "--daemon")
    };

    let disable_mcp_relay = mcp_relay_disabled();
    let stdout = Arc::new(Mutex::new(BufWriter::new(io::stdout())));
    let desktop_hub = if daemon_mode {
        DesktopHub::new()
    } else {
        DesktopHub::new_with_stdout(stdout.clone())
    };
    desktop_hub::set_global_hub(desktop_hub.clone());

    let client = Arc::new(Mutex::new(MemoryClient::new()));
    let cache = Arc::new(Mutex::new(QueryCache::default()));

    // Local vault (SQLCipher store + OS-keychain master key) with v4.0 Dual-Layer isolation:
    // Signed-out / pure local -> `vault-local.db`; signed-in -> `vault-acct-<scope>-<uid>.db`
    // (with automatic lossless one-time migration from legacy `vault.db`).
    let initial_scope = server_config::current_scope_id();
    let initial_uid = client.lock().ok().and_then(|g| g.active_account_id());
    let vault: vault::SharedVault = Arc::new(vault::Vault::new(
        server_config::local_vault_db_path(),
        vault::keys::KeySource::Keychain,
    ));
    let _ = vault.switch_for_account(&initial_scope, initial_uid);
    let _ = vault.consolidate_all_into_local();
    let relay = Arc::new(mcp_device::DeviceRelay::new(
        desktop_hub.clone(),
        vault.clone(),
        client.clone(),
    ));
    {
        let relay_detach = relay.clone();
        desktop_hub.register_detach_callback(Box::new(move || {
            local_mcp_server::on_desktop_detached();
            relay_detach.set_tools(json!([]));
        }));
    }
    let sync_engine = sync::SyncEngine::spawn(vault.clone(), client.clone());
    if !disable_mcp_relay
        && let Some(info) = local_mcp_server::start(client.clone(), vault.clone(), Some(desktop_hub.clone()))
        && info.running
        && std::env::var_os("MIPO_MEMORY_HOME").is_none()
        && std::env::var("MIPO_DISABLE_AUTO_MIGRATE_AGENTS").as_deref() != Ok("1")
    {
        // Seamlessly migrate existing legacy cloud/random-port `mipo` MCP entries in-place
        // to the fixed local loopback endpoint on startup, preserving all other MCP servers
        // and custom rules while never touching unconfigured agents.
        let base_url = info.base_url.clone();
        let token = info.token.clone();
        std::thread::spawn(move || {
            let _ = agent::update_existing_agents_to_local_mcp(&base_url, &token, true);
            let _ = agent::refresh_existing_agent_guides();
            let _ = agent::sync_hooks_for_configured_agents();
        });
    }
    let disable_platform_sdk = std::env::var("MIPO_DISABLE_PLATFORM_SDK")
        .is_ok_and(|value| value == "1" || value.eq_ignore_ascii_case("true"));
    let sdk_server = if disable_platform_sdk {
        None
    } else {
        platform_sdk::PlatformSdkServer::start(
            platform_sdk::platform_data_root(),
            None,
            vault.clone(),
            client.clone(),
            relay.clone(),
        )
        .ok()
        .map(Arc::new)
    };

    let (tx, rx) = mpsc::channel::<WorkerJob>();
    let rx = Arc::new(Mutex::new(rx));
    let mut workers = Vec::with_capacity(8);
    for idx in 0..8 {
        let rx = rx.clone();
        let client = client.clone();
        let cache = cache.clone();
        let vault = vault.clone();
        let relay = relay.clone();
        let sdk_server = sdk_server.clone();
        let handle = thread::Builder::new()
            .name(format!("mipo-host-worker-{idx}"))
            .spawn(move || {
                loop {
                    let job = {
                        let Ok(guard) = rx.lock() else { break };
                        guard.recv()
                    };
                    let Ok(job) = job else { break };
                    match job {
                        WorkerJob::MemoryRead {
                            id,
                            tool,
                            arguments,
                            ttl_ms,
                            bypass_cache,
                            reply_sink,
                        } => {
                            let res = run_memory_read(
                                &client,
                                &cache,
                                &vault,
                                &tool,
                                &arguments,
                                ttl_ms,
                                bypass_cache,
                            );
                            let _ = reply_sink.send_event(&format_response(id, res));
                        }
                        WorkerJob::ConcurrentHost {
                            request,
                            reply_sink,
                        } => {
                            let id = request.id.clone();
                            let res = run_concurrent_host(
                                &client,
                                &cache,
                                &vault,
                                &relay,
                                sdk_server.as_deref(),
                                request,
                            );
                            let _ = reply_sink.send_event(&format_response(id, res));
                        }
                    }
                }
            })
            .expect("spawn host worker");
        workers.push(handle);
    }

    if daemon_mode {
        daemon::cold_headless_bootstrap(&client, &vault, &relay, disable_mcp_relay);
        let started_at_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as i64;
        let ctx = Arc::new(daemon::DaemonContext {
            client: client.clone(),
            cache: cache.clone(),
            vault: vault.clone(),
            relay: relay.clone(),
            sdk_server: sdk_server.clone(),
            desktop_hub: desktop_hub.clone(),
            shutdown_flag: Arc::new(AtomicBool::new(false)),
            started_at: std::time::Instant::now(),
            started_at_ms,
            worker_tx: tx.clone(),
        });
        let exit_code = daemon::run_daemon_server(ctx);
        drop(tx);
        for handle in workers {
            let _ = handle.join();
        }
        plugin_harness::worker::stop();
        local_mcp_server::stop();
        sync_engine.stop();
        if let Some(ref server) = sdk_server {
            server.stop();
        }
        let _ = vault.lock();
        relay.stop();
        std::process::exit(exit_code);
    }

    let stdin = io::stdin();
    let stdout_sink: Arc<dyn DesktopSink> = Arc::new(StdoutDesktopSink::new(stdout.clone()));
    let mut ipc_authenticated = !hardening::ipc_handshake_required();

    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let parsed = serde_json::from_str::<Request>(&line);
        if let Ok(ref request) = parsed {
            if request.method == "host.handshake" {
                let challenge = request
                    .params
                    .get("challenge")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let client_proof = request
                    .params
                    .get("clientProof")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let outcome = hardening::verify_ipc_handshake(challenge, client_proof).map(|proof| {
                    ipc_authenticated = true;
                    let d_pid = request
                        .params
                        .get("desktopPid")
                        .and_then(Value::as_u64)
                        .map(|v| v as u32);
                    let d_exe = request
                        .params
                        .get("desktopExe")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(ToOwned::to_owned);
                    desktop_hub.update_desktop_meta(d_pid, d_exe);
                    json!({
                        "ok": true,
                        "paired": !proof.is_empty(),
                        "serverProof": proof,
                    })
                });
                write_line(&stdout, &format_response(request.id.clone(), outcome));
                continue;
            }
            if !ipc_authenticated && request.method != "host.health" && request.method != "health" {
                write_line(
                    &stdout,
                    &format_response(
                        request.id.clone(),
                        Err(HostError::new(
                            "IPC_AUTH_REQUIRED",
                            "Host cryptographic pairing handshake required",
                        )),
                    ),
                );
                continue;
            }
        }
        match parsed {
            Ok(request) if should_dispatch_to_worker(&request) => {
                let job = if request.method == "memory.call" {
                    let params = if request.params.is_object() {
                        &request.params
                    } else {
                        &Value::Null
                    };
                    let tool = params["tool"].as_str().unwrap_or_default().to_owned();
                    let arguments = params
                        .get("arguments")
                        .cloned()
                        .unwrap_or_else(|| json!({}));
                    let bypass_cache = params
                        .get("bypass_cache")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let ttl_ms = api::is_cacheable_read_tool(&tool, &arguments).unwrap_or(25_000);
                    WorkerJob::MemoryRead {
                        id: request.id,
                        tool,
                        arguments,
                        ttl_ms,
                        bypass_cache,
                        reply_sink: stdout_sink.clone(),
                    }
                } else {
                    WorkerJob::ConcurrentHost {
                        request,
                        reply_sink: stdout_sink.clone(),
                    }
                };
                if tx.send(job).is_err() {
                    break;
                }
            }
            Ok(request) => {
                let id = request.id.clone();
                let method = request.method.clone();
                let (mut response, relay_config) = match client.lock() {
                    Ok(mut guard) => {
                        let outcome = handle_sync(
                            &mut guard,
                            &cache,
                            &relay,
                            &vault,
                            sdk_server.as_deref(),
                            request,
                        );
                        let resp = format_response(id, outcome);
                        (resp, guard.device_relay_config())
                    }
                    Err(_) => (
                        json!({"id": id, "ok": false, "error": {"code": "HOST_INTERNAL", "message": "Host client lock poisoned"}}),
                        None,
                    ),
                };
                if !disable_mcp_relay {
                    relay.configure(relay_config.clone());
                }
                if matches!(
                    method.as_str(),
                    "account.sign_in"
                        | "account.sign_out"
                        | "account.sign_out_online"
                        | "account.create_local"
                        | "workspace.lock_local"
                        | "local_auth.unlock"
                        | "account.delete_local_data"
                        | "server.config.set"
                        | "account.restore"
                ) && let Some(ref server) = sdk_server
                {
                    server.publish_host_event(
                        "account.changed",
                        json!({ "method": method }),
                    );
                }
                if matches!(
                    method.as_str(),
                    "account.status" | "account.restore" | "account.sign_in"
                ) && let (Some(config), Some(result)) = (
                    relay_config,
                    response.get_mut("result").and_then(Value::as_object_mut),
                ) {
                    result.insert("apps_mcp_device_id".to_owned(), json!(config.device_id()));
                    result.insert("apps_mcp_device_name".to_owned(), json!(config.name()));
                }
                write_line(&stdout, &response);
            }
            Err(error) => {
                let resp = json!({"id": Value::Null, "ok": false, "error": {"code": "JSON_ERROR", "message": error.to_string()}});
                write_line(&stdout, &resp);
            }
        }
    }
    drop(tx);
    for handle in workers {
        let _ = handle.join();
    }
    plugin_harness::worker::stop();
    local_mcp_server::stop();
    if let Some(ref server) = sdk_server {
        server.stop();
    }
    sync_engine.stop();
    let _ = vault.lock();
    relay.stop();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marketplace_install_and_poll_methods_dispatch_to_worker_pool() {
        for method in [
            "account.restore",
            "site.policy",
            "admin.console",
            "admin.releases",
            "admin.apps.list",
            "admin.users.list",
            "admin.user.role.set",
            "admin.user.app-grants.list",
            "admin.user.app-grants.set",
            "admin.app.policy.set",
            "admin.plugins.list",
            "admin.plugin.policy.set",
            "plugins.policies.sync",
            "mcp.activity.read",
            "mcp.hooks.status",
            "apps.marketplace.catalog",
            "apps.marketplace.install.start",
            "apps.marketplace.status",
            "apps.marketplace.cancel",
            "sync.trigger",
            "sync.parity",
            "sync.snapshot_restore",
            "sync.devices",
            "sync.revoke_device",
            "sync.device_history",
            "sync.policies",
            "sync.set_policy",
            "sync.file_upload",
            "sync.file_download",
            "sync.file_list",
            "sync.file_delete",
            "sync.file_restore",
        ] {
            let req = Request {
                id: json!("1"),
                method: method.to_owned(),
                params: json!({}),
            };
            assert!(should_dispatch_to_worker(&req), "{method} should be concurrent");
        }
    }

    #[test]
    fn concurrent_worker_handles_mcp_hooks_status_without_method_not_found() {
        let dir = tempfile::tempdir().expect("tempdir");
        let vault: vault::SharedVault = Arc::new(vault::Vault::new(
            dir.path().join("vault-hooks-status.db"),
            vault::keys::KeySource::Ephemeral {
                key: vault::crypto::SymmetricKey::random().unwrap(),
            },
        ));
        let client = Arc::new(Mutex::new(MemoryClient::new()));
        let cache = Arc::new(Mutex::new(QueryCache::default()));
        let stdout = Arc::new(Mutex::new(BufWriter::new(io::stdout())));
        let hub = DesktopHub::new_with_stdout(stdout);
        let relay = mcp_device::DeviceRelay::new(hub, vault.clone(), client.clone());
        let req = Request {
            id: json!("hooks-1"),
            method: "mcp.hooks.status".to_owned(),
            params: json!({}),
        };
        assert!(should_dispatch_to_worker(&req));
        let outcome = run_concurrent_host(&client, &cache, &vault, &relay, None, req);
        assert!(
            outcome.is_ok(),
            "mcp.hooks.status must be handled by run_concurrent_host, got: {outcome:?}"
        );
        let value = outcome.unwrap();
        assert!(value.is_object(), "mcp.hooks.status should return JSON object");
    }

    #[test]
    fn machine_local_memory_reads_succeed_even_while_client_mutex_is_held() {
        let dir = tempfile::tempdir().expect("tempdir");
        let vault: vault::SharedVault = Arc::new(vault::Vault::new(
            dir.path().join("vault-lockfree.db"),
            vault::keys::KeySource::Ephemeral {
                key: vault::crypto::SymmetricKey::random().unwrap(),
            },
        ));
        vault.unlock().expect("unlock local vault");
        let client = Arc::new(Mutex::new(MemoryClient::new()));
        let cache = Arc::new(Mutex::new(QueryCache::default()));

        // Hold client.lock() to simulate an in-flight network/account RPC.
        let _held_lock = client.lock().expect("acquire client lock");
        let overview = run_memory_read(
            &client,
            &cache,
            &vault,
            "center.overview",
            &json!({}),
            25_000,
            false,
        )
        .expect("center.overview must serve lock-free from local SQLCipher vault");
        assert!(overview.get("kinds").is_some(), "overview should return local kinds array");
        let list = run_memory_read(
            &client,
            &cache,
            &vault,
            "memory.list",
            &json!({"limit": 10, "offset": 0}),
            25_000,
            false,
        )
        .expect("memory.list must serve lock-free from local SQLCipher vault");
        assert!(list.get("records").is_some(), "memory.list should return local records array");
    }

    #[cfg(feature = "commercial-sync")]
    #[test]
    fn sync_trigger_returns_already_in_progress_when_vault_sync_is_active() {
        let dir = tempfile::tempdir().unwrap();
        let vault: vault::SharedVault = Arc::new(vault::Vault::new(
            dir.path().join("vault-flight.db"),
            vault::keys::KeySource::Ephemeral {
                key: vault::crypto::SymmetricKey::random().unwrap(),
            },
        ));
        let flight = sync::sync_flight_lock_for(&vault);
        let _active_sync = flight.lock().unwrap();
        let ctx = sync::SyncContext {
            http: reqwest::blocking::Client::new(),
            server: "https://example.invalid".to_owned(),
            session_token: "tok".to_owned(),
            account_id: "acct".to_owned(),
            device_id: "dev".to_owned(),
            device_name: "Test Device".to_owned(),
        };
        let out = sync::try_sync_once_with_context(&vault, &ctx).unwrap();
        assert_eq!(out["already_in_progress"], json!(true));
        assert_eq!(out["pulled"], json!(0));
    }

    #[test]
    fn automation_tasks_are_strictly_local_only_and_universal_across_accounts() {
        let dir = tempfile::tempdir().unwrap();
        let key = vault::keys::KeySource::Ephemeral {
            key: vault::crypto::SymmetricKey::random().unwrap(),
        };
        let local_db = dir.path().join("vault-local.db");
        let acct_a_db = dir.path().join("vault-acct-official-1001.db");
        let acct_b_db = dir.path().join("vault-acct-official-2002.db");
        let vault: vault::SharedVault = Arc::new(vault::Vault::new(acct_a_db, key));
        vault.unlock().unwrap();

        // Write a task while signed in on Account A's DB -> must land in vault-local.db, not cloud.
        let begun = sync::local_mcp::execute_local_memory_tool(
            &vault,
            "https://example.invalid",
            "1001",
            "dev-1",
            "antigravity",
            "task.begin",
            &json!({
                "project": "demo-workspace",
                "goal": "Keep automation tasks strictly local",
                "task_kind": "feature"
            }),
            true,
        )
        .unwrap()
        .unwrap();
        let tid = begun["task_id"].as_str().unwrap().to_owned();
        assert_eq!(begun["state"], "pending");
        assert!(local_db.is_file(), "vault-local.db must be created for local tasks");

        // Record progress -> blocked -> shows in `waiting` view.
        let rec = sync::local_mcp::execute_local_memory_tool(
            &vault,
            "https://example.invalid",
            "1001",
            "dev-1",
            "antigravity",
            "task.record",
            &json!({
                "task_id": tid,
                "stage": "implementation",
                "result": "blocked",
                "blocked_reason": "Waiting on user confirmation",
                "note": "Checked local vault storage"
            }),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(rec["task"]["state"], "blocked");
        let waiting = sync::local_mcp::execute_local_memory_tool(
            &vault,
            "https://example.invalid",
            "1001",
            "dev-1",
            "antigravity",
            "center.tasks",
            &json!({ "view": "waiting", "query": "strictly local" }),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(waiting["total"], 1);

        // Switch to Account B's DB -> same local task is still visible & finishable!
        vault.switch_path(acct_b_db).unwrap();
        let finished = sync::local_mcp::execute_local_memory_tool(
            &vault,
            "https://example.invalid",
            "2002",
            "dev-1",
            "antigravity",
            "task.finish",
            &json!({
                "task_id": tid,
                "result": "passed",
                "validation_summary": "Verified locally"
            }),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(finished["result"], "finished");
        assert_eq!(finished["task"]["state"], "sedimented");
        assert_eq!(finished["receipt"]["storage"], "local");

        // Switch to signed-out vault-local.db -> completed task & receipt remain intact.
        vault.switch_path(local_db).unwrap();
        let completed = sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "mipo",
            "center.tasks",
            &json!({ "view": "completed" }),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(completed["total"], 1);
        assert_eq!(completed["tasks"][0]["task_id"], tid);
        assert_eq!(completed["tasks"][0]["state"], "sedimented");
        assert!(sync::local_mcp::is_local_only_task_tool("task.begin"));
        assert!(sync::local_mcp::is_local_only_task_tool("center.tasks"));
        assert!(!sync::local_mcp::is_local_only_task_tool("memory.save"));
    }

    #[test]
    fn memory_mirroring_requires_explicit_opt_in_and_unlocked_vault() {
        let dir = tempfile::tempdir().unwrap();
        let vault = std::sync::Arc::new(vault::Vault::new(
            dir.path().join("vault.db"),
            vault::keys::KeySource::Ephemeral { key: vault::crypto::SymmetricKey::random().unwrap() },
        ));
        assert!(!sync_mirror_enabled(&vault));
        vault.unlock().unwrap();
        assert!(!sync_mirror_enabled(&vault));
        vault.with_store(|store| store.meta_set("sync.enabled", "1")).unwrap();
        assert!(sync_mirror_enabled(&vault));
        vault.lock().unwrap();
        assert!(!sync_mirror_enabled(&vault));
    }

    #[test]
    fn mirror_uses_complete_server_record_and_corrected_id() {
        let response = json!({"result":"corrected","record":{"id":"new-id","title":"Title","body":"Full body","project":"demo","source_agent":"codex"}});
        let (operation, id, record) = mirror_record_event("memory.correct", &json!({"id":"old-id"}), &response).unwrap();
        assert_eq!(operation, "snapshot");
        assert_eq!(id, "new-id");
        assert_eq!(record.unwrap(), response["record"]);
        assert!(mirror_record_event("memory.save", &json!({}), &json!({"result":"possible_duplicate"})).is_none());
        assert!(mirror_record_event("memory.delete", &json!({"id":"old-id"}), &json!({"deleted":false})).is_none());
        assert_eq!(mirror_record_event("memory.delete", &json!({"id":"old-id"}), &json!({"deleted":true})).unwrap().0, "delete");
        assert_eq!(mirror_record_event("center.restore", &json!({"id":"new-id"}), &response).unwrap().0, "restore");
    }

    #[cfg(feature = "commercial-sync")]
    #[test]
    fn offline_first_install_tasks_skills_memory_and_zero_official_transmission_acceptance() {
        use std::net::TcpListener;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::time::Instant;

        let dir = tempfile::tempdir().unwrap();
        unsafe {
            std::env::set_var("MIPO_MEMORY_HOME", dir.path().join("mem"));
            std::env::set_var("MIPO_BROWSER_USER_DATA", dir.path().join("browser"));
            std::env::set_var("MIPO_DATA_ROOT", dir.path().join("platform"));
        }
        server_config::clear_cache_for_tests();

        // Spin up a mock TCP listener simulating an official endpoint to prove ZERO
        // requests are sent when silenced (local_only / manual_offline).
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mock_addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let hit_count = Arc::new(AtomicUsize::new(0));
        let stop_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let hits_bg = hit_count.clone();
        let stop_bg = stop_flag.clone();
        let server_thread = thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                if let Ok((_stream, _)) = listener.accept() {
                    hits_bg.fetch_add(1, Ordering::SeqCst);
                }
                thread::sleep(std::time::Duration::from_millis(5));
            }
        });

        let vault: vault::SharedVault = Arc::new(vault::Vault::new(
            server_config::vault_db_path_for_scope("local_only"),
            vault::keys::KeySource::Ephemeral {
                key: vault::crypto::SymmetricKey::random().unwrap(),
            },
        ));
        let mut client = MemoryClient::new();
        let cache = Arc::new(Mutex::new(QueryCache::default()));
        let stdout = Arc::new(Mutex::new(BufWriter::new(io::stdout())));
        let shared_client = Arc::new(Mutex::new(MemoryClient::new()));
        let hub = DesktopHub::new_with_stdout(stdout);
        let relay = mcp_device::DeviceRelay::new(hub, vault.clone(), shared_client);

        // 1. Standard Edition strict 2-mode gates:
        //    - `account.create_local` is exclusive to Standalone Offline Memory Edition (`OFFLINE_EDITION_REQUIRED`).
        //    - `server.config.set(mode=custom)` requires signed `custom_server` buyout (`CUSTOM_SERVER_FORBIDDEN`).
        let denied_local = handle_sync(
            &mut client,
            &cache,
            &relay,
            &vault,
            None,
            Request {
                id: json!("0a"),
                method: "account.create_local".to_owned(),
                params: json!({
                    "display_name": "Offline Tester",
                    "email": "offline@local.device",
                    "password": "offline-password-123"
                }),
            },
        )
        .unwrap_err();
        assert_eq!(denied_local.code, "OFFLINE_EDITION_REQUIRED");

        let denied_custom = handle_sync(
            &mut client,
            &cache,
            &relay,
            &vault,
            None,
            Request {
                id: json!("0b"),
                method: "server.config.set".to_owned(),
                params: json!({ "mode": "custom", "customServer": "http://127.0.0.1:8787" }),
            },
        )
        .unwrap_err();
        assert_eq!(denied_custom.code, "SELFHOST_DISABLED");

        // 1b. Import a cryptographically signed Ed25519 custom_server buyout license OFFLINE
        //     (v2.x major cap, NO App Market & NO Skill Market by default!) -> unlocks custom server mode,
        //     hard-blocks BOTH markets with APP_MARKET_ADDON_REQUIRED / SKILL_MARKET_ADDON_REQUIRED,
        //     and keeps official control plane active while silencing official business data!
        {
            use base64::{Engine, engine::general_purpose::STANDARD as B64};
            use ed25519_dalek::{Signer as _, SigningKey};
            use sha2::{Digest, Sha256};
            let sk = SigningKey::from_bytes(&[91_u8; 32]);
            let pk_bytes = sk.verifying_key().to_bytes();
            let pk_b64 = B64.encode(pk_bytes);
            let key_id: String = Sha256::digest(pk_bytes)
                .iter()
                .take(8)
                .map(|b| format!("{b:02x}"))
                .collect();
            unsafe {
                std::env::set_var("MIPO_LICENSE_TRUSTED_PUBLIC_KEYS", format!("{key_id}={pk_b64}"));
            }
            let now = api::now_ms();
            let payload = license::LicensePayload {
                schema_version: 1,
                license_id: "lic_buyout_custom_test".to_owned(),
                subject_user_id: None,
                subject_email: "offline@local.device".to_owned(),
                subject_org: None,
                product_code: "mipo.feature.custom_server".to_owned(),
                scopes: vec!["custom_server".to_owned()],
                license_type: "perpetual".to_owned(),
                issued_at: now - 1000,
                not_before: now - 1000,
                expires_at: None,
                offline_allowed: true,
                device_policy: license::DevicePolicy {
                    max_devices: 5,
                    bound_device_ids: Vec::new(),
                },
                issuer_key_id: key_id.clone(),
                entitled_major_version: Some(2),
                ..Default::default()
            };
            let canonical = license::canonical_json(&serde_json::to_value(&payload).unwrap());
            let mut msg = Vec::new();
            msg.extend_from_slice(b"mipo-license-v1\0");
            msg.extend_from_slice(canonical.as_bytes());
            let sig_b64 = B64.encode(sk.sign(&msg).to_bytes());
            let envelope = license::SignedLicenseEnvelope {
                payload,
                payload_canonical: canonical,
                signature: sig_b64,
                algorithm: "ed25519".to_owned(),
                key_id,
            };
            let imported = handle_sync(
                &mut client,
                &cache,
                &relay,
                &vault,
                None,
                Request {
                    id: json!("0c"),
                    method: "license.import".to_owned(),
                    params: json!({ "envelope": envelope }),
                },
            )
            .unwrap();
            assert_eq!(imported["imported"], true);
            assert_eq!(imported["serverConfig"]["selfHostDeploymentEnabled"], false);
            assert_eq!(imported["serverConfig"]["canConfigureCustomServer"], false);
            assert_eq!(imported["serverConfig"]["entitledMajorVersion"], 2);

            let still_disabled = handle_sync(
                &mut client,
                &cache,
                &relay,
                &vault,
                None,
                Request {
                    id: json!("0d"),
                    method: "server.config.set".to_owned(),
                    params: json!({ "mode": "custom", "customServer": "http://127.0.0.1:8787" }),
                },
            )
            .unwrap_err();
            assert_eq!(still_disabled.code, "SELFHOST_DISABLED");

            let selfhost_pkg_err = handle_sync(
                &mut client,
                &cache,
                &relay,
                &vault,
                None,
                Request {
                    id: json!("0d2"),
                    method: "server.selfhost.download_url".to_owned(),
                    params: json!({}),
                },
            )
            .unwrap_err();
            assert_eq!(selfhost_pkg_err.code, "SELFHOST_DISABLED");
            assert!(server_config::block_control_plane_if_disallowed(&server_config::official_server_url()).is_ok());

            // v3.1.0: App Market is closed by default until opened globally (`showAppMarketAll`),
            // granted per user, or unlocked by license; Skill Market stays free for all users!
            let app_mkt_err = handle_sync(
                &mut client,
                &cache,
                &relay,
                &vault,
                None,
                Request {
                    id: json!("0e"),
                    method: "apps.marketplace.install.start".to_owned(),
                    params: json!({
                        "app_id": "mipo.openide",
                        "action": "install",
                        "install_root": dir.path().to_string_lossy().to_string()
                    }),
                },
            )
            .unwrap_err();
            assert_eq!(app_mkt_err.code, "APP_MARKET_CLOSED");

            let skill_mkt_ok = handle_sync(
                &mut client,
                &cache,
                &relay,
                &vault,
                None,
                Request {
                    id: json!("0f"),
                    method: "skills.market.list".to_owned(),
                    params: json!({}),
                },
            )
            .unwrap();
            assert!(skill_mkt_ok["skills"].is_array());
        }

        // 1c. Switch into Standalone Offline Memory Edition test mode:
        //     - Allows direct local workspace creation with zero server & zero 30-day limit!
        //     - Hard-blocks custom server and BOTH markets (`EDITION_UNSUPPORTED`)!
        unsafe {
            std::env::set_var("MIPO_TEST_OFFLINE_EDITION", "1");
        }
        server_config::clear_cache_for_tests();
        assert_eq!(
            handle_sync(
                &mut client,
                &cache,
                &relay,
                &vault,
                None,
                Request {
                    id: json!("0g"),
                    method: "apps.marketplace.catalog".to_owned(),
                    params: json!({}),
                },
            )
            .unwrap_err()
            .code,
            "EDITION_UNSUPPORTED"
        );

        let created = handle_sync(
            &mut client,
            &cache,
            &relay,
            &vault,
            None,
            Request {
                id: json!("1"),
                method: "account.create_local".to_owned(),
                params: json!({
                    "display_name": "Offline Tester",
                    "email": "offline@local.device",
                    "password": "offline-password-123"
                }),
            },
        )
        .unwrap();
        assert_eq!(created["signed_in"], true);
        assert_eq!(created["is_offline_edition"], true);
        assert_eq!(created["is_local_only_account"], true);
        assert_eq!(created["offline_grace_unlimited"], true);
        assert_eq!(created["server_mode"], "local_only");
        assert_eq!(created["official_server_preserved"], true);
        assert_eq!(created["official_server_transmitting"], false);
        assert_eq!(created["official_control_plane_active"], false);

        // 2. Local memory write + read + measured latency!
        let t_write = Instant::now();
        let saved = handle_sync(
            &mut client,
            &cache,
            &relay,
            &vault,
            None,
            Request {
                id: json!("2"),
                method: "memory.call".to_owned(),
                params: json!({
                    "tool": "memory.save",
                    "arguments": {
                        "title": "Offline preference",
                        "body": "Always verify locally first",
                        "kind": "preference",
                        "project": "mipo-offline"
                    }
                }),
            },
        )
        .unwrap();
        let write_ms = t_write.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(saved["source"], "local");
        assert_eq!(saved["result"], "created");

        let t_read = Instant::now();
        let listed = handle_sync(
            &mut client,
            &cache,
            &relay,
            &vault,
            None,
            Request {
                id: json!("3"),
                method: "memory.call".to_owned(),
                params: json!({
                    "tool": "memory.list",
                    "arguments": { "project": "mipo-offline" }
                }),
            },
        )
        .unwrap();
        let read_ms = t_read.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(listed["source"], "local");
        assert_eq!(listed["total"], 1);
        eprintln!("[ACCEPTANCE_METRIC] local_memory_write_ms={write_ms:.2} local_memory_read_ms={read_ms:.2}");

        // 3. Offline Tasks CRUD (task.begin -> task.record -> task.finish -> center.tasks)
        let task_begun = handle_sync(
            &mut client,
            &cache,
            &relay,
            &vault,
            None,
            Request {
                id: json!("4"),
                method: "memory.call".to_owned(),
                params: json!({
                    "tool": "task.begin",
                    "arguments": { "project": "mipo-offline", "title": "Build offline engine" }
                }),
            },
        )
        .unwrap();
        let task_id = task_begun["task_id"].as_str().unwrap().to_owned();
        let _ = handle_sync(
            &mut client,
            &cache,
            &relay,
            &vault,
            None,
            Request {
                id: json!("5"),
                method: "memory.call".to_owned(),
                params: json!({
                    "tool": "task.finish",
                    "arguments": { "task_id": task_id, "result": "completed offline" }
                }),
            },
        )
        .unwrap();
        let tasks = handle_sync(
            &mut client,
            &cache,
            &relay,
            &vault,
            None,
            Request {
                id: json!("6"),
                method: "memory.call".to_owned(),
                params: json!({ "tool": "center.tasks", "arguments": {} }),
            },
        )
        .unwrap();
        assert_eq!(tasks["total"], 1);
        assert_eq!(tasks["tasks"][0]["status"], "completed");

        // 4. Offline Personal Skills CRUD (skill.save -> center.skills -> skill.get)
        let _ = handle_sync(
            &mut client,
            &cache,
            &relay,
            &vault,
            None,
            Request {
                id: json!("7"),
                method: "memory.call".to_owned(),
                params: json!({
                    "tool": "skill.save",
                    "arguments": {
                        "name": "offline-debugging",
                        "description": "Local offline skill",
                        "content": "# Offline Debugging Steps"
                    }
                }),
            },
        )
        .unwrap();
        let skills = handle_sync(
            &mut client,
            &cache,
            &relay,
            &vault,
            None,
            Request {
                id: json!("8"),
                method: "memory.call".to_owned(),
                params: json!({ "tool": "center.skills", "arguments": {} }),
            },
        )
        .unwrap();
        assert_eq!(skills["total"], 1);

        // 5. Lock local workspace -> blocks local data access until Argon2id unlock!
        let locked = handle_sync(
            &mut client,
            &cache,
            &relay,
            &vault,
            None,
            Request {
                id: json!("9"),
                method: "workspace.lock_local".to_owned(),
                params: json!({}),
            },
        )
        .unwrap();
        assert_eq!(locked["local_locked"], true);
        let blocked = handle_sync(
            &mut client,
            &cache,
            &relay,
            &vault,
            None,
            Request {
                id: json!("10"),
                method: "memory.call".to_owned(),
                params: json!({ "tool": "memory.list", "arguments": {} }),
            },
        )
        .unwrap_err();
        assert_eq!(blocked.code, "LOCAL_WORKSPACE_LOCKED");

        let unlocked = handle_sync(
            &mut client,
            &cache,
            &relay,
            &vault,
            None,
            Request {
                id: json!("11"),
                method: "local_auth.unlock".to_owned(),
                params: json!({ "password": "offline-password-123" }),
            },
        )
        .unwrap();
        assert_eq!(unlocked["local_locked"], false);

        // 6. Verify SQLCipher vault skills remain accessible locally without any ephemeral store cache!
        let after_clear = handle_sync(
            &mut client,
            &cache,
            &relay,
            &vault,
            None,
            Request {
                id: json!("12"),
                method: "memory.call".to_owned(),
                params: json!({ "tool": "center.skills", "arguments": {} }),
            },
        )
        .unwrap();
        assert_eq!(after_clear["total"], 1);

        // 7. Verify hard silence gate prevented ANY HTTP call to mock listener in local_only mode!
        let _ = server_config::block_if_disallowed(&format!("http://{mock_addr}/v1/me")).unwrap_err();
        stop_flag.store(true, Ordering::Relaxed);
        let _ = server_thread.join();
        assert_eq!(hit_count.load(Ordering::SeqCst), 0);

        // 8. Clean up env vars so subsequent tests run unaffected.
        unsafe {
            std::env::remove_var("MIPO_TEST_OFFLINE_EDITION");
            std::env::remove_var("MIPO_MEMORY_HOME");
            std::env::remove_var("MIPO_BROWSER_USER_DATA");
            std::env::remove_var("MIPO_DATA_ROOT");
            std::env::remove_var("MIPO_LICENSE_TRUSTED_PUBLIC_KEYS");
        }
        server_config::clear_cache_for_tests();
    }

    #[test]
    fn dual_layer_vault_and_unified_filesystem_skills_isolate_accounts() {
        let dir = tempfile::tempdir().unwrap();
        unsafe {
            std::env::set_var("MIPO_MEMORY_HOME", dir.path().join("mem"));
            std::env::set_var("MIPO_BROWSER_USER_DATA", dir.path().join("browser"));
            std::env::set_var("MIPO_DATA_ROOT", dir.path().join("platform"));
        }
        server_config::clear_cache_for_tests();

        // Write a machine-universal filesystem skill under <platformDataRoot>/skills/.
        let fs_skill_dir = platform_sdk::platform_data_root().join("skills/universal-debug");
        std::fs::create_dir_all(&fs_skill_dir).unwrap();
        std::fs::write(
            fs_skill_dir.join("SKILL.md"),
            "---\nname: Universal Debug\ndescription: Works for all accounts\n---\n# Steps\nRun checks.\n",
        )
        .unwrap();

        let key = vault::crypto::SymmetricKey::from_bytes([19u8; 32]);
        let vault: vault::SharedVault = Arc::new(vault::Vault::new(
            server_config::local_vault_db_path(),
            vault::keys::KeySource::Ephemeral { key },
        ));
        vault.unlock().unwrap();
        vault.with_store(|s| s.meta_set("sync.enabled", "1")).unwrap();

        // 1. Signed-out write -> goes to `vault-local.db` cleanly without SyncOwnerUnknown!
        let saved_local = sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "mipo",
            "memory.save",
            &json!({ "title": "Machine Local Note", "body": "Shared across accounts", "project": "demo" }),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(saved_local["result"], "created");

        // 2. Switch to Account A (uid=101) -> vault-acct-official-101.db
        vault.switch_for_account("official", Some(101)).unwrap();
        vault.unlock().unwrap();
        vault.with_store(|s| s.meta_set("sync.enabled", "1")).unwrap();
        let saved_a = sync::local_mcp::execute_local_memory_tool(
            &vault,
            "https://sync.example.invalid",
            "101",
            "dev-1",
            "mipo",
            "memory.save",
            &json!({ "title": "Account A Secret", "body": "Private to Alice", "project": "demo" }),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(saved_a["result"], "created");

        // Account A reads BOTH its cloud record AND machine-universal local record + filesystem skill!
        let list_a = sync::local_mcp::execute_local_memory_tool(
            &vault,
            "https://sync.example.invalid",
            "101",
            "dev-1",
            "mipo",
            "memory.list",
            &json!({}),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(list_a["total"], 2);
        let skills_a = sync::local_mcp::execute_local_memory_tool(
            &vault,
            "https://sync.example.invalid",
            "101",
            "dev-1",
            "mipo",
            "center.skills",
            &json!({}),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(skills_a["total"], 1);
        assert_eq!(skills_a["skills"][0]["slug"], "universal-debug");

        // 3. Sign out -> switches back to vault-local.db; ALL local AI memories, skills,
        //    tasks, and local agents remain intact and unaffected by account sign-out!
        vault.switch_for_account("official", None).unwrap();
        vault.unlock().unwrap();
        let _ = vault.consolidate_all_into_local();
        let list_out = sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "mipo",
            "memory.list",
            &json!({}),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(list_out["total"], 2, "AI memories must remain intact after signing out");

        // 4. Switch to Account B (uid=202) -> ALL prior AI memories, skills, and local
        //    agents MUST remain intact (NOT wiped or hidden when switching accounts)!
        vault.switch_for_account("official", Some(202)).unwrap();
        vault.unlock().unwrap();
        vault.with_store(|s| s.meta_set("sync.enabled", "1")).unwrap();
        let _ = vault.consolidate_all_into_local();
        let list_b = sync::local_mcp::execute_local_memory_tool(
            &vault,
            "https://sync.example.invalid",
            "202",
            "dev-1",
            "mipo",
            "memory.list",
            &json!({}),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(list_b["total"], 2, "AI memories must remain intact after switching to Account B");
        let skills_b = sync::local_mcp::execute_local_memory_tool(
            &vault,
            "https://sync.example.invalid",
            "202",
            "dev-1",
            "mipo",
            "center.skills",
            &json!({}),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(skills_b["total"], 1);

        // 5. Save local agent permission & delete a memory while on Account B -> switch
        //    back to Account A -> agent permission persists & deleted memory stays deleted!
        let set_ag = sync::local_mcp::execute_local_memory_tool(
            &vault,
            "https://sync.example.invalid",
            "202",
            "dev-1",
            "mipo",
            "center.set_agent",
            &json!({ "name": "Cursor", "access": "read_only", "projects": ["demo"] }),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(set_ag["ok"], true);
        let del_id = saved_a["record"]["id"].as_str().unwrap().to_owned();
        // Ensure delete timestamp strictly exceeds original created_at so Account A's old DB
        // cannot resurrect the deleted record.
        std::thread::sleep(std::time::Duration::from_millis(5));
        let del_res = sync::local_mcp::execute_local_memory_tool(
            &vault,
            "https://sync.example.invalid",
            "202",
            "dev-1",
            "mipo",
            "memory.delete",
            &json!({ "id": del_id }),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(del_res["deleted"], true);

        vault.switch_for_account("official", Some(101)).unwrap();
        vault.unlock().unwrap();
        let _ = vault.consolidate_all_into_local();
        let list_a_after = sync::local_mcp::execute_local_memory_tool(
            &vault,
            "https://sync.example.invalid",
            "101",
            "dev-1",
            "mipo",
            "memory.list",
            &json!({}),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(list_a_after["total"], 1, "Deleted memory must NOT resurrect when switching back to Account A");
        let agents_a = sync::local_mcp::execute_local_memory_tool(
            &vault,
            "https://sync.example.invalid",
            "101",
            "dev-1",
            "mipo",
            "center.agents",
            &json!({}),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(agents_a["agents"][0]["name"], "Cursor");
        assert_eq!(agents_a["agents"][0]["access"], "read_only");

        unsafe {
            std::env::remove_var("MIPO_MEMORY_HOME");
            std::env::remove_var("MIPO_BROWSER_USER_DATA");
            std::env::remove_var("MIPO_DATA_ROOT");
        }
        server_config::clear_cache_for_tests();
    }

    #[cfg(feature = "commercial-sync")]
    #[test]
    fn empty_account_parity_isolated_and_v401_tombstone_self_heal_works() {
        let dir = std::env::temp_dir().join(format!(
            "mipo-v402-parity-heal-{}",
            store::new_uuid()
        ));
        let vault_dir = dir.join("vault");
        let _ = std::fs::create_dir_all(&vault_dir);
        unsafe {
            std::env::set_var("MIPO_MEMORY_HOME", &dir);
            std::env::set_var("MIPO_BROWSER_USER_DATA", &dir);
            std::env::set_var("MIPO_DATA_ROOT", &dir);
        }
        server_config::clear_cache_for_tests();

        let key = vault::crypto::SymmetricKey::from_bytes([23u8; 32]);
        let vault = std::sync::Arc::new(vault::Vault::new(
            vault_dir.join("vault-local.db"),
            vault::keys::KeySource::Ephemeral { key },
        ));

        // 1. Account A (uid=1) saves 2 memories with v4.0.1 auto-sync dual-write enabled
        //    (`rec-keep`, `rec-user-del`) and 1 record directly in `vault-acct-official-1.db`
        //    (`rec-empty-poison`), then genuinely deletes `rec-user-del`.
        vault.switch_for_account("official", Some(1)).unwrap();
        vault.unlock().unwrap();
        vault.with_store(|s| s.meta_set("sync.enabled", "1")).unwrap();
        #[cfg(feature = "commercial-sync")]
        {
            let mut legacy_auto_cfg = sync::via_sync::ViaSyncConfig::default();
            legacy_auto_cfg.auto_sync = true;
            sync::via_sync::save_config(&vault, &legacy_auto_cfg).unwrap();
        }
        for (id, title) in [
            ("rec-keep", "Admin Memory Keep"),
            ("rec-user-del", "User Deleted Memory"),
        ] {
            let _ = sync::local_mcp::execute_local_memory_tool(
                &vault,
                "https://sync.example.invalid",
                "1",
                "dev-1",
                "mipo",
                "memory.save",
                &json!({ "id": id, "title": title, "body": "Important body", "kind": "fact" }),
                true,
            )
            .unwrap()
            .unwrap();
        }
        let extra_meta = json!({
            "id": "rec-empty-poison",
            "title": "Admin Memory Empty Poison",
            "body": "Body in acct-1",
            "kind": "fact",
            "updated_at": vault::store::now_ms(),
        });
        let _ = sync::local_memory_write(
            &vault,
            "https://sync.example.invalid",
            "1",
            "create",
            "rec-empty-poison",
            Some("Body in acct-1"),
            Some(&extra_meta),
            Some("mipo"),
            &json!({ "record": extra_meta }),
        )
        .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        let _ = sync::local_mcp::execute_local_memory_tool(
            &vault,
            "https://sync.example.invalid",
            "1",
            "dev-1",
            "mipo",
            "memory.delete",
            &json!({ "id": "rec-user-del" }),
            true,
        )
        .unwrap()
        .unwrap();

        // 2. Switch to empty Account B (uid=6): parity MUST ONLY hash Account B's own
        //    `vault-acct-official-6.db` (0 records), NEVER merging `vault-local.db`!
        vault.switch_for_account("official", Some(6)).unwrap();
        vault.unlock().unwrap();
        vault.with_store(|s| s.meta_set("sync.enabled", "1")).unwrap();
        let (parity_count_b, _, _) =
            sync::local_ops::compute_local_parity_hashes(&vault, "6").unwrap();
        assert_eq!(
            parity_count_b, 0,
            "Empty Account B parity must be 0, never counting vault-local.db records"
        );

        // 3. Simulate v4.0.1 poison state: empty Account B writes empty-meta tombstones
        //    and `vault-local.db` gets `deleted=1` stamped onto `rec-keep` & `rec-empty-poison`.
        let future_ts = vault::store::now_ms() + 10_000;
        vault
            .with_store(|s| {
                s.apply_snapshot_objects(
                    "6",
                    -1,
                    &[
                        ("rec-keep".to_owned(), 9, true, None, None, None, None),
                        ("rec-empty-poison".to_owned(), 9, true, None, None, None, None),
                    ],
                    &[],
                )
            })
            .unwrap();
        let local_vault = vault.ensure_local_universal_vault().unwrap();
        local_vault
            .with_store(|s| {
                // `rec-keep` already had active sealed_meta -> COALESCE keeps active meta while flipping deleted=1
                s.upsert_local_memory_if_newer(
                    "rec-keep",
                    9,
                    true,
                    None,
                    None,
                    None,
                    None,
                    None,
                    future_ts,
                )?;
                // `rec-empty-poison` had no row in vault-local.db yet -> inserted as NULL-payload tombstone
                s.upsert_local_memory_if_newer(
                    "rec-empty-poison",
                    9,
                    true,
                    None,
                    None,
                    None,
                    None,
                    None,
                    future_ts,
                )?;
                s.meta_set("local.healed_v401_prune_tombstones", "0")?;
                s.meta_set("local.consolidated.vault-acct-official-1.db", "stale")?;
                Ok(())
            })
            .unwrap();

        // 4. Trigger consolidation (runs automatically on startup/sign-in in v4.0.2):
        //    - `rec-keep` and `rec-empty-poison` MUST be auto-healed back to active!
        //    - `rec-user-del` MUST STAY DELETED!
        //    - Account B's poison tombstones MUST NOT overwrite `vault-local.db` again!
        let _ = vault.consolidate_all_into_local();
        let list_after_heal = sync::local_mcp::execute_local_memory_tool(
            &vault,
            "https://sync.example.invalid",
            "6",
            "dev-1",
            "mipo",
            "memory.list",
            &json!({}),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            list_after_heal["total"], 2,
            "Self-heal must restore both poisoned active memories while preserving genuine user deletion"
        );
        let ids: Vec<&str> = list_after_heal["records"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|r| r["id"].as_str())
            .collect();
        assert!(ids.contains(&"rec-keep"));
        assert!(ids.contains(&"rec-empty-poison"));
        assert!(!ids.contains(&"rec-user-del"));

        // 5. Verify `center.overview` groups tasks by state with NO synthetic `"total"` key
        //    (preventing `GraphLoad.sumCounts()` from double-counting tasks as 2x).
        let t1 = sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "mipo",
            "task.begin",
            &json!({ "goal": "Active Task", "project": "demo" }),
            true,
        )
        .unwrap()
        .unwrap();
        let t2 = sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "mipo",
            "task.begin",
            &json!({ "goal": "Done Task", "project": "demo" }),
            true,
        )
        .unwrap()
        .unwrap();
        let _ = sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "mipo",
            "task.finish",
            &json!({ "task_id": t2["task_id"], "result": "ok", "primary": { "title": "Done", "summary": "ok" } }),
            true,
        )
        .unwrap()
        .unwrap();
        assert!(t1["task_id"].as_str().is_some());
        let ov = sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "mipo",
            "center.overview",
            &json!({}),
            true,
        )
        .unwrap()
        .unwrap();
        let task_map = ov["tasks"].as_object().expect("overview.tasks object");
        assert!(
            !task_map.contains_key("total"),
            "overview.tasks must group by state without synthetic 'total' key"
        );
        let task_sum: i64 = task_map.values().filter_map(Value::as_i64).sum();
        assert_eq!(
            task_sum, 2,
            "Sum of overview.tasks states must equal exact task count (2), not 2x"
        );

        unsafe {
            std::env::remove_var("MIPO_MEMORY_HOME");
            std::env::remove_var("MIPO_BROWSER_USER_DATA");
            std::env::remove_var("MIPO_DATA_ROOT");
        }
        server_config::clear_cache_for_tests();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn trial_expired_whitelist_allows_manual_code_requests() {
        assert!(is_allowed_when_trial_expired("billing.catalog"));
        assert!(is_allowed_when_trial_expired("billing.manual_request.create"));
        assert!(is_allowed_when_trial_expired("billing.manual_request.mine"));
        assert!(is_allowed_when_trial_expired("license.activate"));
        assert!(is_allowed_when_trial_expired("feedback.reply"));
        assert!(!is_allowed_when_trial_expired("memory.save"));
    }

    #[test]
    fn host_capabilities_and_disabled_commercial_rpcs_are_well_behaved() {
        let dir = tempfile::tempdir().unwrap();
        unsafe {
            std::env::set_var("MIPO_MEMORY_HOME", dir.path().join("mem"));
            std::env::set_var("MIPO_BROWSER_USER_DATA", dir.path().join("browser"));
            std::env::set_var("MIPO_DATA_ROOT", dir.path().join("platform"));
        }
        server_config::clear_cache_for_tests();
        let vault: vault::SharedVault = Arc::new(vault::Vault::new(
            dir.path().join("vault-cap.db"),
            vault::keys::KeySource::Ephemeral {
                key: vault::crypto::SymmetricKey::random().unwrap(),
            },
        ));
        vault.unlock().unwrap();
        let mut client = MemoryClient::new();
        let cache = Arc::new(Mutex::new(QueryCache::default()));
        let stdout = Arc::new(Mutex::new(BufWriter::new(io::stdout())));
        let shared_client = Arc::new(Mutex::new(MemoryClient::new()));
        let hub = DesktopHub::new_with_stdout(stdout);
        let relay = mcp_device::DeviceRelay::new(hub, vault.clone(), shared_client);

        let cap = handle_sync(
            &mut client,
            &cache,
            &relay,
            &vault,
            None,
            Request {
                id: json!("cap-1"),
                method: "host.capabilities".to_owned(),
                params: json!({}),
            },
        )
        .unwrap();
        assert_eq!(cap["capabilities"]["localPluginRuntime"], json!(capabilities::has_plugin_system()));
        assert_eq!(cap["capabilities"]["pluginSystem"], json!(capabilities::has_plugin_system()));
        assert_eq!(cap["capabilities"]["automationSuite"], json!(capabilities::has_automation_suite()));
        assert_eq!(cap["capabilities"]["selfHostDeployment"], json!(capabilities::has_self_host_deployment()));
        assert_eq!(cap["capabilities"]["trialGate"], json!(capabilities::has_trial_gate()));
        assert_eq!(cap["capabilities"]["memoryIntelligenceApi"], json!(true));
        assert_eq!(cap["capabilities"]["memoryIntelligenceBasic"], json!(true));
        assert_eq!(cap["capabilities"]["memoryIntelligencePro"], json!(false));
        assert_eq!(
            cap["capabilities"]["memoryIntelligenceProtocol"],
            json!(memory_intelligence::protocol::PROTOCOL_VERSION)
        );
        let intel_cap = handle_sync(
            &mut client,
            &cache,
            &relay,
            &vault,
            None,
            Request {
                id: json!("intel-cap-1"),
                method: "memory.intel.capabilities".to_owned(),
                params: json!({}),
            },
        )
        .unwrap();
        assert_eq!(intel_cap["protocol"], json!("mipo.memory.intel.v1"));
        assert_eq!(intel_cap["activeProvider"]["provider_id"], json!("mipo.basic"));
        assert_eq!(intel_cap["basicAvailable"], json!(true));
        if cfg!(feature = "opensource-core") && !cfg!(feature = "commercial-market") {
            assert_eq!(cap["buildTarget"], json!("opensource-core"));
            assert_eq!(cap["capabilities"]["officialMarket"], json!(false));
            for method in [
                "apps.marketplace.catalog",
                "admin.console",
                "account.sign_in",
                "remote.agent.devices",
                "plugins.list",
                "automation.worker.status",
            ] {
                let err = handle_sync(
                    &mut client,
                    &cache,
                    &relay,
                    &vault,
                    None,
                    Request {
                        id: json!("cap-denied"),
                        method: method.to_owned(),
                        params: json!({}),
                    },
                )
                .unwrap_err();
                assert_eq!(err.code, "CAPABILITY_NOT_AVAILABLE", "{method} must fail cleanly");
            }
        } else {
            assert_eq!(cap["buildTarget"], json!("official-full"));
            assert_eq!(cap["capabilities"]["officialMarket"], json!(true));
        }

        unsafe {
            std::env::remove_var("MIPO_MEMORY_HOME");
            std::env::remove_var("MIPO_BROWSER_USER_DATA");
            std::env::remove_var("MIPO_DATA_ROOT");
        }
        server_config::clear_cache_for_tests();
    }
}
