//! MIPO DevStack (`mipo.devstack`) MAPS v4 native Rust sidecar.
//!
//! Full-stack native local development environment manager:
//! - Multi-runtime discovery, download & per-project version shims (9 languages)
//! - Native service supervisor & starter templates (14 Web/DB/Cache/Mail/Local-AI services)
//! - Local Sites, Reverse Proxy, RFC-1123 validated Nginx/Caddy/Apache vhosts
//! - Pure-Rust X.509 Local Root CA & multi-SAN HTTPS certificates (`rcgen`)
//! - Atomic managed system `hosts` block & pure-Rust UDP local DNS responder
//! - Project Startup Stacks & cross-platform port conflict inspector
//! - Isolated config editor (with `.bak` snapshots) & live log tailer
//! - Complete JSON-RPC 2.0 UI bridge + 12 MIPO MCP `apps.invoke` actions

mod catalog;
mod dns;
mod downloader;
mod hosts;
mod logs;
mod platform;
mod ports;
mod runtimes;
mod services;
mod sites;
mod ssl;
mod stacks;
mod state;

use catalog::full_catalog;
use dns::LocalDnsServer;
use downloader::install_catalog_package;
use hosts::{apply_hosts, get_hosts_state, preview_hosts_diff, system_hosts_path};
use logs::{
    clear_log_file, list_config_files, list_log_files, read_config_file, reset_config_file,
    tail_log_file, write_config_file,
};
use mipo_sidecar_rpc::{
    RpcContext, RpcErr, SidecarHandler, app_data_dir, normalize_local_path, now_ms, serve_stdio,
};
use ports::{default_dev_ports, kill_port_process, scan_listening_ports};
use runtimes::{
    discover_runtimes, generate_shims, list_php_extensions, resolve_project_runtimes,
    toggle_php_extension, write_project_runtime,
};
use serde_json::{Value, json};
use services::{
    list_ollama_models, list_services_status, pull_ollama_model, reload_service,
    remove_ollama_model, start_service, stop_all_managed_on_shutdown, stop_service,
    update_service_port,
};
use sites::{remove_site_vhost, validate_and_prepare_site};
use ssl::{ensure_root_ca, export_root_ca, get_ssl_status, issue_site_cert, trust_root_ca};
use stacks::{start_stack, stop_stack};
use state::{
    DevStackState, DnsConfig, HostsGroup, MirrorConfig, ServiceInstanceConfig, SiteConfig,
    StackConfig, WorkspacePaths, default_visible_modules,
};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

struct DevStackCore {
    ws: WorkspacePaths,
    state: Mutex<DevStackState>,
    dns: LocalDnsServer,
}

impl DevStackCore {
    fn new(root: PathBuf) -> Self {
        let ws = WorkspacePaths::from_root(root);
        let st = ws.load_state();
        Self {
            ws,
            state: Mutex::new(st),
            dns: LocalDnsServer::new(),
        }
    }

    fn build_full_state(&self) -> Result<Value, RpcErr> {
        let mut st = self
            .state
            .lock()
            .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
        let services = list_services_status(&self.ws, &mut st);
        let runtimes = discover_runtimes(&self.ws, &st);
        let ssl_status = get_ssl_status(&self.ws, &st.ssl_config.ca_common_name);
        let hosts_state = get_hosts_state(&system_hosts_path(), &st.hosts_groups);
        let dns_status = self.dns.status(&st.dns_config);
        let ports = scan_listening_ports(&default_dev_ports());
        let configs = list_config_files(&self.ws);
        let logs = list_log_files(&self.ws);

        Ok(json!({
            "ok": true,
            "platform": {
                "os": platform::host_os_name(),
                "arch": platform::host_arch_name(),
                "dataDir": self.ws.root.to_string_lossy(),
                "shimsDir": self.ws.shims_dir.to_string_lossy(),
            },
            "services": services,
            "runtimes": runtimes,
            "catalog": full_catalog(),
            "sites": st.sites,
            "stacks": st.stacks,
            "ssl": ssl_status,
            "hosts": hosts_state,
            "dns": dns_status,
            "dnsConfig": st.dns_config,
            "ports": ports,
            "configs": configs,
            "logs": logs,
            "settings": {
                "visibleModules": st.visible_modules,
                "keepRunningOnExit": st.keep_running_on_exit,
                "mirror": st.mirror_config,
                "customPaths": st.custom_paths,
                "defaultRuntimes": st.default_runtimes,
            }
        }))
    }
}

fn str_param(params: &Value, key: &str) -> String {
    params
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string()
}

fn bool_param(params: &Value, key: &str, default: bool) -> bool {
    params.get(key).and_then(Value::as_bool).unwrap_or(default)
}

fn u16_param(params: &Value, key: &str, default: u16) -> u16 {
    params
        .get(key)
        .and_then(Value::as_u64)
        .and_then(|v| u16::try_from(v).ok())
        .unwrap_or(default)
}

impl SidecarHandler for DevStackCore {
    fn on_shutdown(&self) {
        self.dns.stop();
        if let Ok(mut st) = self.state.lock() {
            stop_all_managed_on_shutdown(&self.ws, &mut st);
        }
    }

    fn handle(&self, ctx: &RpcContext, method: &str, params: Value) -> Result<Value, RpcErr> {
        match method {
            "getState" | "devstack.status" => self.build_full_state(),

            // ---- Runtimes ----
            "listRuntimes" | "devstack.list_runtimes" => {
                let st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                let runtimes = discover_runtimes(&self.ws, &st);
                let proj = str_param(&params, "projectDir");
                let project_resolved = if proj.is_empty() {
                    json!({})
                } else {
                    json!(resolve_project_runtimes(Path::new(&normalize_local_path(&proj))))
                };
                Ok(json!({
                    "ok": true,
                    "runtimes": runtimes,
                    "projectDir": proj,
                    "projectRuntimes": project_resolved,
                    "shimsDir": self.ws.shims_dir.to_string_lossy(),
                }))
            }
            "installPackage" => {
                let item_id = str_param(&params, "itemId");
                let version = str_param(&params, "version");
                let kind = str_param(&params, "kind");
                let mirror = self
                    .state
                    .lock()
                    .map(|s| s.mirror_config.clone())
                    .unwrap_or_default();
                let target_root = if kind == "service" {
                    &self.ws.services_dir
                } else {
                    &self.ws.runtimes_dir
                };
                let installed_path =
                    install_catalog_package(ctx, &item_id, &version, target_root, &mirror)
                        .map_err(|e| RpcErr::new("INSTALL_FAILED", e))?;
                Ok(json!({
                    "ok": true,
                    "itemId": item_id,
                    "version": version,
                    "path": installed_path.to_string_lossy(),
                }))
            }
            "setGlobalRuntime" => {
                let lang = str_param(&params, "langId");
                let version = str_param(&params, "version");
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                if version.is_empty() {
                    st.default_runtimes.remove(&lang);
                } else {
                    st.default_runtimes.insert(lang.clone(), version.clone());
                }
                self.ws
                    .save_state(&st)
                    .map_err(|e| RpcErr::new("SAVE_FAILED", e))?;
                let shims = generate_shims(&self.ws, &st)
                    .map_err(|e| RpcErr::new("SHIM_FAILED", e))?;
                Ok(json!({ "ok": true, "langId": lang, "version": version, "shims": shims }))
            }
            "setProjectRuntime" | "devstack.set_project_runtime" => {
                let dir_raw = normalize_local_path(&str_param(&params, "projectDir"));
                let lang = str_param(&params, "langId");
                let version = str_param(&params, "version");
                let stack_id = params.get("stackId").and_then(Value::as_str);
                let runtimes = write_project_runtime(Path::new(&dir_raw), &lang, &version, stack_id)
                    .map_err(|e| RpcErr::new("PROJECT_ENV_FAILED", e))?;
                Ok(json!({ "ok": true, "projectDir": dir_raw, "runtimes": runtimes }))
            }
            "generateShims" => {
                let st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                let res = generate_shims(&self.ws, &st)
                    .map_err(|e| RpcErr::new("SHIM_FAILED", e))?;
                Ok(json!({ "ok": true, "shims": res }))
            }
            "listPhpExtensions" => {
                let php_bin = str_param(&params, "phpBin");
                list_php_extensions(&php_bin)
                    .map(|res| json!({ "ok": true, "iniPath": res["iniPath"], "extensions": res["extensions"] }))
                    .map_err(|e| RpcErr::new("PHP_EXT_FAILED", e))
            }
            "togglePhpExtension" => {
                let ini_path = str_param(&params, "iniPath");
                let ext = str_param(&params, "extension");
                let enable = bool_param(&params, "enable", true);
                toggle_php_extension(&ini_path, &ext, enable)
                    .map(|ok| json!({ "ok": ok, "extension": ext, "enabled": enable }))
                    .map_err(|e| RpcErr::new("PHP_EXT_FAILED", e))
            }

            // ---- Services ----
            "listServices" | "devstack.list_services" => {
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                let list = list_services_status(&self.ws, &mut st);
                Ok(json!({ "ok": true, "services": list }))
            }
            "startService" => {
                let sid = str_param(&params, "serviceId");
                let ver = str_param(&params, "version");
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                let status = start_service(ctx, &self.ws, &mut st, &sid, &ver)
                    .map_err(|e| RpcErr::new("SERVICE_START_FAILED", e))?;
                Ok(json!({ "ok": true, "service": status }))
            }
            "stopService" => {
                let sid = str_param(&params, "serviceId");
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                stop_service(ctx, &self.ws, &mut st, &sid)
                    .map_err(|e| RpcErr::new("SERVICE_STOP_FAILED", e))?;
                Ok(json!({ "ok": true, "serviceId": sid }))
            }
            "restartService" => {
                let sid = str_param(&params, "serviceId");
                let ver = str_param(&params, "version");
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                stop_service(ctx, &self.ws, &mut st, &sid)
                    .map_err(|e| RpcErr::new("SERVICE_STOP_FAILED", e))?;
                let status = start_service(ctx, &self.ws, &mut st, &sid, &ver)
                    .map_err(|e| RpcErr::new("SERVICE_START_FAILED", e))?;
                Ok(json!({ "ok": true, "service": status }))
            }
            "reloadService" => {
                let sid = str_param(&params, "serviceId");
                let st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                let msg = reload_service(&self.ws, &st, &sid)
                    .map_err(|e| RpcErr::new("SERVICE_RELOAD_FAILED", e))?;
                Ok(json!({ "ok": true, "message": msg }))
            }
            "devstack.service_control" => {
                let sid = str_param(&params, "serviceId");
                let action = str_param(&params, "action");
                let ver = str_param(&params, "version");
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                match action.as_str() {
                    "start" => {
                        let status = start_service(ctx, &self.ws, &mut st, &sid, &ver)
                            .map_err(|e| RpcErr::new("SERVICE_START_FAILED", e))?;
                        Ok(json!({ "ok": true, "service": status }))
                    }
                    "stop" => {
                        stop_service(ctx, &self.ws, &mut st, &sid)
                            .map_err(|e| RpcErr::new("SERVICE_STOP_FAILED", e))?;
                        Ok(json!({ "ok": true, "serviceId": sid, "running": false }))
                    }
                    "restart" => {
                        stop_service(ctx, &self.ws, &mut st, &sid)
                            .map_err(|e| RpcErr::new("SERVICE_STOP_FAILED", e))?;
                        let status = start_service(ctx, &self.ws, &mut st, &sid, &ver)
                            .map_err(|e| RpcErr::new("SERVICE_START_FAILED", e))?;
                        Ok(json!({ "ok": true, "service": status }))
                    }
                    "reload" => {
                        let msg = reload_service(&self.ws, &st, &sid)
                            .map_err(|e| RpcErr::new("SERVICE_RELOAD_FAILED", e))?;
                        Ok(json!({ "ok": true, "message": msg }))
                    }
                    _ => Err(RpcErr::new(
                        "INVALID_ACTION",
                        "action must be start, stop, restart, or reload",
                    )),
                }
            }
            "saveServiceConfig" => {
                let sid = str_param(&params, "serviceId");
                let port = u16_param(&params, "port", 0);
                let ssl_port = u16_param(&params, "sslPort", 0);
                let preferred_version = str_param(&params, "preferredVersion");
                let auto_start = bool_param(&params, "autoStart", false);
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                let existing_vis = st
                    .service_configs
                    .get(&sid)
                    .map(|c| c.visible)
                    .unwrap_or_else(|| st.visible_modules.contains(&sid));
                st.service_configs.insert(
                    sid.clone(),
                    ServiceInstanceConfig {
                        service_id: sid.clone(),
                        preferred_version,
                        port,
                        ssl_port,
                        bind_addr: "127.0.0.1".into(),
                        auto_start,
                        visible: existing_vis,
                    },
                );
                self.ws
                    .save_state(&st)
                    .map_err(|e| RpcErr::new("SAVE_FAILED", e))?;
                Ok(json!({ "ok": true, "serviceId": sid }))
            }
            "updateServicePort" => {
                let sid = str_param(&params, "serviceId");
                let port = u16_param(&params, "port", 0);
                let ssl_port = params
                    .get("sslPort")
                    .and_then(Value::as_u64)
                    .and_then(|v| u16::try_from(v).ok());
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                let updated = update_service_port(ctx, &self.ws, &mut st, &sid, port, ssl_port)
                    .map_err(|e| RpcErr::new("PORT_UPDATE_FAILED", e))?;
                Ok(json!({ "ok": true, "service": updated }))
            }
            "addCustomPath" => {
                let dir = normalize_local_path(&str_param(&params, "path"));
                if dir.is_empty() || !Path::new(&dir).is_dir() {
                    return Err(RpcErr::new("INVALID_PATH", "Custom binary directory must exist"));
                }
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                if !st.custom_paths.contains(&dir) {
                    st.custom_paths.push(dir.clone());
                    self.ws
                        .save_state(&st)
                        .map_err(|e| RpcErr::new("SAVE_FAILED", e))?;
                }
                Ok(json!({ "ok": true, "customPaths": st.custom_paths }))
            }
            "removeCustomPath" => {
                let dir = normalize_local_path(&str_param(&params, "path"));
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                st.custom_paths.retain(|p| p != &dir);
                self.ws
                    .save_state(&st)
                    .map_err(|e| RpcErr::new("SAVE_FAILED", e))?;
                Ok(json!({ "ok": true, "customPaths": st.custom_paths }))
            }

            // ---- Ollama Local LLM Helpers ----
            "listOllamaModels" | "devstack.ollama_models" => {
                let port = u16_param(&params, "port", 11434);
                match list_ollama_models(port) {
                    Ok(models) => Ok(json!({ "ok": true, "online": true, "port": port, "models": models })),
                    Err(err) => Ok(json!({ "ok": true, "online": false, "port": port, "models": [], "message": err })),
                }
            }
            "pullOllamaModel" => {
                let model = str_param(&params, "model");
                let st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                pull_ollama_model(ctx, &self.ws, &st, &model)
                    .map_err(|e| RpcErr::new("OLLAMA_PULL_FAILED", e))
            }
            "removeOllamaModel" => {
                let model = str_param(&params, "model");
                let st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                remove_ollama_model(&self.ws, &st, &model)
                    .map_err(|e| RpcErr::new("OLLAMA_RM_FAILED", e))
            }

            // ---- Sites ----
            "listSites" | "devstack.list_sites" => {
                let st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                Ok(json!({ "ok": true, "sites": st.sites }))
            }
            "saveSite" | "devstack.create_site" => {
                let raw_site = params.get("site").cloned().unwrap_or(params.clone());
                let mut site: SiteConfig = serde_json::from_value(raw_site)
                    .map_err(|e| RpcErr::new("INVALID_SITE", e.to_string()))?;
                if site.id.trim().is_empty() {
                    site.id = format!("site-{}", uuid::Uuid::new_v4());
                }
                site.updated_at_ms = now_ms();

                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                validate_and_prepare_site(&self.ws, &st, &mut site)
                    .map_err(|e| RpcErr::new("SITE_INVALID", e))?;

                if let Some(pos) = st.sites.iter().position(|s| s.id == site.id || s.domain == site.domain) {
                    st.sites[pos] = site.clone();
                } else {
                    st.sites.push(site.clone());
                }
                self.ws
                    .save_state(&st)
                    .map_err(|e| RpcErr::new("SAVE_FAILED", e))?;
                Ok(json!({ "ok": true, "site": site }))
            }
            "deleteSite" => {
                let site_id = str_param(&params, "siteId");
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                if let Some(pos) = st.sites.iter().position(|s| s.id == site_id || s.domain == site_id) {
                    let removed = st.sites.remove(pos);
                    remove_site_vhost(&self.ws, &removed);
                    self.ws
                        .save_state(&st)
                        .map_err(|e| RpcErr::new("SAVE_FAILED", e))?;
                }
                Ok(json!({ "ok": true, "siteId": site_id }))
            }

            // ---- SSL / Root CA ----
            "getSslStatus" => {
                let st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                Ok(json!({
                    "ok": true,
                    "ssl": get_ssl_status(&self.ws, &st.ssl_config.ca_common_name),
                }))
            }
            "ensureRootCa" => {
                let cn = str_param(&params, "commonName");
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                if !cn.is_empty() {
                    st.ssl_config.ca_common_name = cn;
                    let _ = self.ws.save_state(&st);
                }
                ensure_root_ca(&self.ws, &st.ssl_config.ca_common_name)
                    .map_err(|e| RpcErr::new("SSL_CA_FAILED", e))?;
                Ok(json!({
                    "ok": true,
                    "ssl": get_ssl_status(&self.ws, &st.ssl_config.ca_common_name),
                }))
            }
            "issueSiteCert" => {
                let domain = str_param(&params, "domain");
                let st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                let (crt, key) = issue_site_cert(
                    &self.ws,
                    &domain,
                    &[],
                    &st.ssl_config.ca_common_name,
                )
                .map_err(|e| RpcErr::new("SSL_ISSUE_FAILED", e))?;
                Ok(json!({
                    "ok": true,
                    "domain": domain,
                    "certPath": crt.to_string_lossy(),
                    "keyPath": key.to_string_lossy(),
                }))
            }
            "trustRootCa" => {
                let st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                let msg = trust_root_ca(&self.ws, &st.ssl_config.ca_common_name)
                    .map_err(|e| RpcErr::new("SSL_TRUST_FAILED", e))?;
                Ok(json!({ "ok": true, "message": msg }))
            }
            "exportRootCa" => {
                let dst = normalize_local_path(&str_param(&params, "destPath"));
                let st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                let out = export_root_ca(&self.ws, &st.ssl_config.ca_common_name, Path::new(&dst))
                    .map_err(|e| RpcErr::new("SSL_EXPORT_FAILED", e))?;
                Ok(json!({ "ok": true, "path": out }))
            }

            // ---- Hosts ----
            "getHostsState" => {
                let st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                Ok(json!({
                    "ok": true,
                    "hosts": get_hosts_state(&system_hosts_path(), &st.hosts_groups),
                }))
            }
            "saveHostsGroups" => {
                let groups: Vec<HostsGroup> = serde_json::from_value(
                    params.get("groups").cloned().unwrap_or_else(|| json!([])),
                )
                .map_err(|e| RpcErr::new("INVALID_HOSTS_GROUPS", e.to_string()))?;
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                st.hosts_groups = groups;
                self.ws
                    .save_state(&st)
                    .map_err(|e| RpcErr::new("SAVE_FAILED", e))?;
                Ok(json!({ "ok": true }))
            }
            "previewHostsDiff" => {
                let st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                let site_domains: Vec<String> = st
                    .sites
                    .iter()
                    .filter(|s| s.enabled && s.sync_hosts)
                    .map(|s| s.domain.clone())
                    .collect();
                let (diff, _) =
                    preview_hosts_diff(&system_hosts_path(), &st.hosts_groups, &site_domains)
                        .map_err(|e| RpcErr::new("HOSTS_PREVIEW_FAILED", e))?;
                Ok(json!({ "ok": true, "diff": diff }))
            }
            "applyHosts" => {
                let st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                let site_domains: Vec<String> = st
                    .sites
                    .iter()
                    .filter(|s| s.enabled && s.sync_hosts)
                    .map(|s| s.domain.clone())
                    .collect();
                let lines =
                    apply_hosts(&self.ws, &system_hosts_path(), &st.hosts_groups, &site_domains)
                        .map_err(|e| RpcErr::new("HOSTS_APPLY_FAILED", e))?;
                Ok(json!({ "ok": true, "managedLines": lines }))
            }

            // ---- Local UDP DNS ----
            "getDnsStatus" | "devstack.dns_status" => {
                let st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                Ok(json!({
                    "ok": true,
                    "dns": self.dns.status(&st.dns_config),
                    "config": st.dns_config,
                }))
            }
            "saveDnsConfig" => {
                let cfg: DnsConfig = serde_json::from_value(
                    params.get("config").cloned().unwrap_or(params.clone()),
                )
                .map_err(|e| RpcErr::new("INVALID_DNS_CONFIG", e.to_string()))?;
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                st.dns_config = cfg.clone();
                self.ws
                    .save_state(&st)
                    .map_err(|e| RpcErr::new("SAVE_FAILED", e))?;
                Ok(json!({ "ok": true, "config": cfg }))
            }
            "startDns" => {
                let st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                let domains: Vec<String> = st
                    .sites
                    .iter()
                    .filter(|s| s.enabled)
                    .map(|s| s.domain.clone())
                    .collect();
                let status = self
                    .dns
                    .start(st.dns_config.clone(), domains)
                    .map_err(|e| RpcErr::new("DNS_START_FAILED", e))?;
                Ok(json!({ "ok": true, "dns": status }))
            }
            "stopDns" => {
                self.dns.stop();
                let st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                Ok(json!({ "ok": true, "dns": self.dns.status(&st.dns_config) }))
            }

            // ---- Project Stacks ----
            "listStacks" => {
                let st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                Ok(json!({ "ok": true, "stacks": st.stacks }))
            }
            "saveStack" => {
                let raw = params.get("stack").cloned().unwrap_or(params.clone());
                let mut stack: StackConfig = serde_json::from_value(raw)
                    .map_err(|e| RpcErr::new("INVALID_STACK", e.to_string()))?;
                if stack.id.trim().is_empty() {
                    stack.id = format!("stack-{}", uuid::Uuid::new_v4());
                }
                stack.updated_at_ms = now_ms();
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                if let Some(pos) = st.stacks.iter().position(|s| s.id == stack.id) {
                    st.stacks[pos] = stack.clone();
                } else {
                    st.stacks.push(stack.clone());
                }
                self.ws
                    .save_state(&st)
                    .map_err(|e| RpcErr::new("SAVE_FAILED", e))?;
                Ok(json!({ "ok": true, "stack": stack }))
            }
            "deleteStack" => {
                let id = str_param(&params, "stackId");
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                st.stacks.retain(|s| s.id != id);
                self.ws
                    .save_state(&st)
                    .map_err(|e| RpcErr::new("SAVE_FAILED", e))?;
                Ok(json!({ "ok": true, "stackId": id }))
            }
            "startStack" => {
                let id = str_param(&params, "stackId");
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                start_stack(ctx, &self.ws, &mut st, &self.dns, &id)
                    .map_err(|e| RpcErr::new("STACK_START_FAILED", e))
            }
            "stopStack" => {
                let id = str_param(&params, "stackId");
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                stop_stack(ctx, &self.ws, &mut st, &id)
                    .map_err(|e| RpcErr::new("STACK_STOP_FAILED", e))
            }
            "devstack.stack_control" => {
                let id = str_param(&params, "stackId");
                let action = str_param(&params, "action");
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                match action.as_str() {
                    "start" => start_stack(ctx, &self.ws, &mut st, &self.dns, &id)
                        .map_err(|e| RpcErr::new("STACK_START_FAILED", e)),
                    "stop" => stop_stack(ctx, &self.ws, &mut st, &id)
                        .map_err(|e| RpcErr::new("STACK_STOP_FAILED", e)),
                    "restart" => {
                        stop_stack(ctx, &self.ws, &mut st, &id)
                            .map_err(|e| RpcErr::new("STACK_STOP_FAILED", e))?;
                        start_stack(ctx, &self.ws, &mut st, &self.dns, &id)
                            .map_err(|e| RpcErr::new("STACK_START_FAILED", e))
                    }
                    _ => Err(RpcErr::new(
                        "INVALID_ACTION",
                        "action must be start, stop, or restart",
                    )),
                }
            }

            // ---- Ports ----
            "checkPorts" | "devstack.port_check" => {
                let custom_ports: Vec<u16> = params
                    .get("ports")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_u64().and_then(|n| u16::try_from(n).ok()))
                            .collect()
                    })
                    .unwrap_or_default();
                let show_all = bool_param(&params, "showAll", false);
                let filter = if show_all {
                    Vec::new()
                } else if !custom_ports.is_empty() {
                    custom_ports
                } else {
                    default_dev_ports()
                };
                let entries = scan_listening_ports(&filter);
                Ok(json!({ "ok": true, "ports": entries }))
            }
            "killPortProcess" => {
                let pid = params
                    .get("pid")
                    .and_then(Value::as_u64)
                    .and_then(|v| u32::try_from(v).ok())
                    .ok_or_else(|| RpcErr::new("INVALID_PID", "pid is required"))?;
                let pname = str_param(&params, "processName");
                kill_port_process(pid, &pname)
                    .map_err(|e| RpcErr::new("PORT_KILL_FAILED", e))?;
                Ok(json!({ "ok": true, "pid": pid }))
            }

            // ---- Config & Logs ----
            "listConfigFiles" => Ok(json!({ "ok": true, "files": list_config_files(&self.ws) })),
            "readConfigFile" => {
                let path = str_param(&params, "path");
                let content = read_config_file(&self.ws, &path)
                    .map_err(|e| RpcErr::new("CONFIG_READ_FAILED", e))?;
                Ok(json!({ "ok": true, "path": path, "content": content }))
            }
            "writeConfigFile" => {
                let path = str_param(&params, "path");
                let content = params
                    .get("content")
                    .and_then(Value::as_str)
                    .ok_or_else(|| RpcErr::new("INVALID_CONTENT", "content string required"))?;
                write_config_file(&self.ws, &path, content)
                    .map_err(|e| RpcErr::new("CONFIG_WRITE_FAILED", e))?;
                Ok(json!({ "ok": true, "path": path }))
            }
            "resetConfigFile" => {
                let path = str_param(&params, "path");
                let restored = reset_config_file(&self.ws, &path)
                    .map_err(|e| RpcErr::new("CONFIG_RESET_FAILED", e))?;
                Ok(json!({ "ok": true, "path": path, "content": restored }))
            }
            "listLogFiles" => Ok(json!({ "ok": true, "files": list_log_files(&self.ws) })),
            "tailLogFile" | "devstack.tail_logs" => {
                let mut path = str_param(&params, "path");
                let service_or_site = str_param(&params, "target");
                if path.is_empty() && !service_or_site.is_empty() {
                    let logs = list_log_files(&self.ws);
                    if let Some(found) = logs.into_iter().find(|f| {
                        f.service_or_site == service_or_site
                            || f.label.contains(&service_or_site)
                    }) {
                        path = found.path;
                    }
                }
                if path.is_empty() {
                    return Ok(json!({ "ok": true, "path": "", "lines": [] }));
                }
                let max_lines = params
                    .get("maxLines")
                    .and_then(Value::as_u64)
                    .unwrap_or(200) as usize;
                let filter = str_param(&params, "filter");
                let lines = tail_log_file(&self.ws, &path, max_lines, &filter)
                    .map_err(|e| RpcErr::new("LOG_READ_FAILED", e))?;
                Ok(json!({ "ok": true, "path": path, "lines": lines }))
            }
            "clearLogFile" => {
                let path = str_param(&params, "path");
                clear_log_file(&self.ws, &path)
                    .map_err(|e| RpcErr::new("LOG_CLEAR_FAILED", e))?;
                Ok(json!({ "ok": true, "path": path }))
            }

            // ---- Settings & Module Visibility ----
            "setVisibleModules" => {
                let mods: Vec<String> = params
                    .get("modules")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_else(default_visible_modules);
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                st.visible_modules = mods.clone();
                for cfg in st.service_configs.values_mut() {
                    cfg.visible = mods.contains(&cfg.service_id);
                }
                self.ws
                    .save_state(&st)
                    .map_err(|e| RpcErr::new("SAVE_FAILED", e))?;
                Ok(json!({ "ok": true, "visibleModules": mods }))
            }
            "saveSettings" => {
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                if let Some(keep) = params.get("keepRunningOnExit").and_then(Value::as_bool) {
                    st.keep_running_on_exit = keep;
                }
                if let Some(m) = params.get("mirror")
                    && let Ok(parsed) = serde_json::from_value::<MirrorConfig>(m.clone())
                {
                    st.mirror_config = parsed;
                }
                if let Some(cp) = params.get("customPaths").and_then(Value::as_array) {
                    st.custom_paths = cp
                        .iter()
                        .filter_map(|v| v.as_str().map(|s| normalize_local_path(s)))
                        .filter(|s| !s.is_empty())
                        .collect();
                }
                self.ws
                    .save_state(&st)
                    .map_err(|e| RpcErr::new("SAVE_FAILED", e))?;
                Ok(json!({ "ok": true }))
            }
            "revealDataDir" => {
                let sub = str_param(&params, "sub");
                let target = match sub.as_str() {
                    "certs" => &self.ws.certs_dir,
                    "logs" => &self.ws.logs_dir,
                    "sites" => &self.ws.sites_dir,
                    "shims" => &self.ws.shims_dir,
                    _ => &self.ws.root,
                };
                platform::reveal_path(target)
                    .map_err(|e| RpcErr::new("REVEAL_FAILED", e))?;
                Ok(json!({ "ok": true, "path": target.to_string_lossy() }))
            }

            "app.invoke" => {
                let action = params.get("action").and_then(Value::as_str).unwrap_or("").trim();
                let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
                if action.is_empty() || action == "app.invoke" {
                    return Err(RpcErr::new("ACTION_NOT_FOUND", "Missing DevStack action"));
                }
                self.handle(ctx, action, args)
            }

            _ => Err(RpcErr::new(
                "METHOD_NOT_FOUND",
                format!("Unsupported DevStack RPC method: {method}"),
            )),
        }
    }
}

fn main() {
    let data_dir = app_data_dir("mipo.devstack");
    let core = DevStackCore::new(data_dir);
    serve_stdio(core);
}

#[cfg(test)]
mod tests {
    use super::*;
    use mipo_sidecar_rpc::serve_streams;
    use std::io::{BufReader, Cursor};
    use std::sync::{Arc, Mutex as StdMutex};

    #[derive(Clone, Default)]
    struct SharedVec(Arc<StdMutex<Vec<u8>>>);

    impl std::io::Write for SharedVec {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn run_rpc_batch(core: &DevStackCore, requests: Vec<Value>) -> Vec<Value> {
        let mut input = String::new();
        for req in requests {
            input.push_str(&serde_json::to_string(&req).unwrap());
            input.push('\n');
        }
        let sink = SharedVec::default();
        let ctx = RpcContext::new(Box::new(sink.clone()));
        serve_streams(BufReader::new(Cursor::new(input.into_bytes())), &ctx, core);
        let raw = String::from_utf8(sink.0.lock().unwrap().clone()).unwrap();
        raw.lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .collect()
    }

    #[test]
    fn json_rpc_and_mcp_actions_end_to_end() {
        let tmp = tempfile::tempdir().unwrap();
        let project_dir = tmp.path().join("my-laravel-app");
        std::fs::create_dir_all(&project_dir).unwrap();
        let site_root = project_dir.join("public");

        let core = DevStackCore::new(tmp.path().join("data"));
        let replies = run_rpc_batch(
            &core,
            vec![
                json!({"jsonrpc":"2.0","id":1,"method":"devstack.status","params":{}}),
                json!({"jsonrpc":"2.0","id":2,"method":"devstack.list_services","params":{}}),
                json!({"jsonrpc":"2.0","id":3,"method":"devstack.list_runtimes","params":{"projectDir": project_dir}}),
                json!({"jsonrpc":"2.0","id":4,"method":"devstack.set_project_runtime","params":{"projectDir": project_dir,"langId":"php","version":"8.3"}}),
                json!({"jsonrpc":"2.0","id":5,"method":"devstack.create_site","params":{
                    "domain":"app.devstack.test",
                    "siteType":"php",
                    "webServer":"nginx",
                    "rootPath": site_root,
                    "rewritePreset":"laravel",
                    "enableSsl":true
                }}),
                json!({"jsonrpc":"2.0","id":6,"method":"devstack.list_sites","params":{}}),
                json!({"jsonrpc":"2.0","id":7,"method":"devstack.port_check","params":{}}),
                json!({"jsonrpc":"2.0","id":8,"method":"devstack.dns_status","params":{}}),
                json!({"jsonrpc":"2.0","id":9,"method":"devstack.ollama_models","params":{"port": 59999}}),
                json!({"jsonrpc":"2.0","id":10,"method":"saveStack","params":{
                    "id":"stk-demo",
                    "name":"Laravel Stack",
                    "projectDir": project_dir,
                    "runtimes":{"php":"8.3"},
                    "services":[],
                    "syncHosts":false
                }}),
                json!({"jsonrpc":"2.0","id":11,"method":"devstack.stack_control","params":{"stackId":"stk-demo","action":"start"}}),
                json!({"jsonrpc":"2.0","id":12,"method":"devstack.tail_logs","params":{}}),
                json!({"jsonrpc":"2.0","id":13,"method":"devstack.service_control","params":{"serviceId":"nginx","action":"invalid"}}),
                json!({"jsonrpc":"2.0","id":14,"method":"sidecar.ping","params":{}}),
                json!({"jsonrpc":"2.0","id":15,"method":"app.invoke","params":{"action":"devstack.status","arguments":{}}}),
                json!({"jsonrpc":"2.0","id":16,"method":"app.invoke","params":{"action":"devstack.list_services","arguments":{}}}),
            ],
        );

        let by_id = |id: u64| -> Value {
            replies
                .iter()
                .find(|r| r.get("id").and_then(Value::as_u64) == Some(id))
                .cloned()
                .unwrap()
        };

        assert_eq!(by_id(1)["result"]["ok"], json!(true));
        assert!(by_id(2)["result"]["services"].as_array().unwrap().len() >= 14);
        assert!(by_id(3)["result"]["runtimes"].as_array().unwrap().len() >= 9);
        assert_eq!(by_id(4)["result"]["runtimes"]["php"], json!("8.3"));
        assert_eq!(by_id(5)["result"]["site"]["domain"], json!("app.devstack.test"));
        assert_eq!(by_id(6)["result"]["sites"].as_array().unwrap().len(), 1);
        assert_eq!(by_id(7)["result"]["ok"], json!(true));
        assert_eq!(by_id(8)["result"]["ok"], json!(true));
        assert_eq!(by_id(9)["result"]["ok"], json!(true));
        assert_eq!(by_id(10)["result"]["stack"]["id"], json!("stk-demo"));
        assert_eq!(by_id(11)["result"]["ok"], json!(true));
        assert_eq!(by_id(12)["result"]["ok"], json!(true));
        assert_eq!(by_id(13)["error"]["data"]["errorCode"], json!("INVALID_ACTION"));
        assert_eq!(by_id(14)["result"]["pong"], json!(true));
        assert_eq!(by_id(15)["result"]["ok"], json!(true));
        assert!(by_id(16)["result"]["services"].as_array().unwrap().len() >= 14);
    }

    #[test]
    fn bootstraps_nginx_apache_phpfpm_and_updates_port_dynamically() {
        let tmp = tempfile::tempdir().unwrap();
        let core = DevStackCore::new(tmp.path().join("data"));

        let fake_exe = tmp.path().join("bin/nginx");
        std::fs::create_dir_all(fake_exe.parent().unwrap()).unwrap();
        std::fs::write(&fake_exe, b"").unwrap();

        let (nginx_base, nginx_conf, _) =
            services::ensure_service_bootstrapped(&core.ws, "nginx", "1.27", &fake_exe, 8080)
                .unwrap();
        assert!(nginx_base.join("conf/mime.types").is_file());
        assert!(nginx_base.join("conf/fastcgi_params").is_file());
        let conf_txt = std::fs::read_to_string(&nginx_conf).unwrap();
        assert!(conf_txt.contains("mime.types"));

        let (_, apache_conf, _) =
            services::ensure_service_bootstrapped(&core.ws, "apache", "2.4", &fake_exe, 8082)
                .unwrap();
        let apache_txt = std::fs::read_to_string(&apache_conf).unwrap();
        assert!(apache_txt.contains("Listen 127.0.0.1:8082"));

        let (_, fpm_conf, _) =
            services::ensure_service_bootstrapped(&core.ws, "php-fpm", "8.3", &fake_exe, 9083)
                .unwrap();
        assert!(std::fs::read_to_string(&fpm_conf).unwrap().contains("127.0.0.1:9083"));

        let replies = run_rpc_batch(
            &core,
            vec![
                json!({"jsonrpc":"2.0","id":1,"method":"updateServicePort","params":{"serviceId":"php-fpm","port":9123}}),
                json!({"jsonrpc":"2.0","id":2,"method":"saveSite","params":{
                    "domain":"php9123.test",
                    "siteType":"php",
                    "webServer":"nginx",
                    "rootPath": tmp.path().join("site"),
                    "phpVersion":"8.3"
                }}),
            ],
        );
        assert_eq!(replies[0]["result"]["service"]["port"], json!(9123));
        assert_eq!(replies[1]["result"]["ok"], json!(true));
        let vhost = std::fs::read_to_string(core.ws.sites_dir.join("nginx/php9123.test.conf")).unwrap();
        assert!(vhost.contains("fastcgi_pass 127.0.0.1:9123;"));
    }
}
