//! Isolated atomic state persistence for `mipo.devstack`.
//! Strictly restricted to `app_data_dir("mipo.devstack")` — never accesses MIPO main Vault DB or keys.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceInstanceConfig {
    pub service_id: String,
    #[serde(default)]
    pub preferred_version: String,
    #[serde(default)]
    pub port: u16,
    #[serde(default)]
    pub ssl_port: u16,
    #[serde(default)]
    pub bind_addr: String,
    #[serde(default)]
    pub auto_start: bool,
    #[serde(default = "default_true")]
    pub visible: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManagedProcInfo {
    pub service_id: String,
    pub version: String,
    pub pid: u32,
    pub port: u16,
    #[serde(default)]
    pub started_at_ms: i64,
    #[serde(default)]
    pub binary_path: String,
    #[serde(default)]
    pub conf_path: String,
    #[serde(default)]
    pub log_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteConfig {
    #[serde(default)]
    pub id: String,
    pub domain: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    /// "static" | "php" | "proxy"
    pub site_type: String,
    /// "nginx" | "caddy" | "apache"
    #[serde(default = "default_nginx")]
    pub web_server: String,
    #[serde(default)]
    pub root_path: String,
    #[serde(default)]
    pub php_version: String,
    /// "default" | "laravel" | "thinkphp" | "wordpress" | "symfony"
    #[serde(default = "default_rewrite")]
    pub rewrite_preset: String,
    #[serde(default)]
    pub proxy_target: String,
    #[serde(default = "default_http_port")]
    pub port: u16,
    #[serde(default = "default_https_port")]
    pub ssl_port: u16,
    #[serde(default)]
    pub enable_ssl: bool,
    #[serde(default = "default_true")]
    pub sync_hosts: bool,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub stack_id: String,
    #[serde(default)]
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StackServiceItem {
    pub service_id: String,
    #[serde(default)]
    pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StackConfig {
    #[serde(default)]
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub project_dir: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub runtimes: BTreeMap<String, String>,
    #[serde(default)]
    pub services: Vec<StackServiceItem>,
    #[serde(default)]
    pub site_ids: Vec<String>,
    #[serde(default)]
    pub enable_dns: bool,
    #[serde(default = "default_true")]
    pub sync_hosts: bool,
    #[serde(default)]
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostsEntry {
    pub ip: String,
    pub domain: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub comment: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostsGroup {
    pub id: String,
    pub name: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub entries: Vec<HostsEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DnsConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_dns_listen")]
    pub listen_addr: String,
    #[serde(default = "default_dns_port")]
    pub port: u16,
    #[serde(default = "default_dns_suffixes")]
    pub wildcard_suffixes: Vec<String>,
    #[serde(default = "default_dns_target_ip")]
    pub target_ip: String,
    #[serde(default = "default_dns_upstream")]
    pub upstream: String,
}

impl Default for DnsConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            listen_addr: default_dns_listen(),
            port: default_dns_port(),
            wildcard_suffixes: default_dns_suffixes(),
            target_ip: default_dns_target_ip(),
            upstream: default_dns_upstream(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct MirrorConfig {
    #[serde(default = "default_mirror_mode")]
    pub mode: String,
    #[serde(default)]
    pub custom_base_url: String,
    #[serde(default = "default_true")]
    pub use_system_proxy: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SslConfig {
    #[serde(default = "default_ca_cn")]
    pub ca_common_name: String,
    #[serde(default)]
    pub auto_issue_for_new_sites: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DevStackState {
    #[serde(default = "default_visible_modules")]
    pub visible_modules: Vec<String>,
    #[serde(default)]
    pub service_configs: BTreeMap<String, ServiceInstanceConfig>,
    #[serde(default)]
    pub managed_pids: BTreeMap<String, ManagedProcInfo>,
    #[serde(default)]
    pub sites: Vec<SiteConfig>,
    #[serde(default)]
    pub stacks: Vec<StackConfig>,
    #[serde(default)]
    pub hosts_groups: Vec<HostsGroup>,
    #[serde(default)]
    pub dns_config: DnsConfig,
    #[serde(default)]
    pub mirror_config: MirrorConfig,
    #[serde(default)]
    pub ssl_config: SslConfig,
    #[serde(default)]
    pub keep_running_on_exit: bool,
    #[serde(default)]
    pub default_runtimes: BTreeMap<String, String>,
    #[serde(default)]
    pub pinned_projects: Vec<String>,
    #[serde(default)]
    pub custom_paths: Vec<String>,
    #[serde(default)]
    pub installed_catalog_versions: BTreeMap<String, Vec<String>>,
}

impl Default for DevStackState {
    fn default() -> Self {
        Self {
            visible_modules: default_visible_modules(),
            service_configs: BTreeMap::new(),
            managed_pids: BTreeMap::new(),
            sites: Vec::new(),
            stacks: Vec::new(),
            hosts_groups: Vec::new(),
            dns_config: DnsConfig::default(),
            mirror_config: MirrorConfig::default(),
            ssl_config: SslConfig {
                ca_common_name: default_ca_cn(),
                auto_issue_for_new_sites: true,
            },
            keep_running_on_exit: false,
            default_runtimes: BTreeMap::new(),
            pinned_projects: Vec::new(),
            custom_paths: Vec::new(),
            installed_catalog_versions: BTreeMap::new(),
        }
    }
}

fn default_true() -> bool {
    true
}
fn default_nginx() -> String {
    "nginx".to_string()
}
fn default_rewrite() -> String {
    "default".to_string()
}
fn default_http_port() -> u16 {
    8080
}
fn default_https_port() -> u16 {
    8443
}
fn default_dns_listen() -> String {
    "127.0.0.1".to_string()
}
fn default_dns_port() -> u16 {
    5353
}
fn default_dns_suffixes() -> Vec<String> {
    vec!["test".to_string(), "local.test".to_string()]
}
fn default_dns_target_ip() -> String {
    "127.0.0.1".to_string()
}
fn default_dns_upstream() -> String {
    "1.1.1.1:53".to_string()
}
fn default_mirror_mode() -> String {
    "official".to_string()
}
fn default_ca_cn() -> String {
    "MIPO DevStack Local Root CA".to_string()
}

pub fn default_visible_modules() -> Vec<String> {
    vec![
        "nginx",
        "caddy",
        "apache",
        "tomcat",
        "php-fpm",
        "mysql",
        "mariadb",
        "postgresql",
        "mongodb",
        "redis",
        "memcached",
        "rabbitmq",
        "etcd",
        "mailpit",
        "ollama",
    ]
    .into_iter()
    .map(str::to_string)
    .collect()
}

#[derive(Debug, Clone)]
pub struct WorkspacePaths {
    pub root: PathBuf,
    pub runtimes_dir: PathBuf,
    pub services_dir: PathBuf,
    pub sites_dir: PathBuf,
    pub certs_dir: PathBuf,
    pub logs_dir: PathBuf,
    pub shims_dir: PathBuf,
    pub backups_dir: PathBuf,
    pub state_file: PathBuf,
}

impl WorkspacePaths {
    pub fn from_root(root: PathBuf) -> Self {
        let paths = Self {
            runtimes_dir: root.join("runtimes"),
            services_dir: root.join("services"),
            sites_dir: root.join("sites"),
            certs_dir: root.join("certs"),
            logs_dir: root.join("logs"),
            shims_dir: root.join("shims"),
            backups_dir: root.join("backups"),
            state_file: root.join("state.json"),
            root,
        };
        for dir in [
            &paths.root,
            &paths.runtimes_dir,
            &paths.services_dir,
            &paths.sites_dir,
            &paths.certs_dir,
            &paths.logs_dir,
            &paths.shims_dir,
            &paths.backups_dir,
        ] {
            let _ = fs::create_dir_all(dir);
        }
        paths
    }

    pub fn load_state(&self) -> DevStackState {
        let Ok(raw) = fs::read_to_string(&self.state_file) else {
            return DevStackState::default();
        };
        serde_json::from_str::<DevStackState>(&raw).unwrap_or_default()
    }

    pub fn save_state(&self, state: &DevStackState) -> Result<(), String> {
        save_json_atomic(&self.state_file, state)
    }
}

pub fn save_json_atomic<T: Serialize>(target: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = target.with_extension(format!("json.tmp.{}", uuid::Uuid::new_v4()));
    let payload = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    fs::write(&tmp, payload).map_err(|e| e.to_string())?;
    fs::rename(&tmp, target).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        e.to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_roundtrip_is_atomic_and_isolated() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = WorkspacePaths::from_root(tmp.path().to_path_buf());
        let mut st = DevStackState::default();
        st.keep_running_on_exit = true;
        st.sites.push(SiteConfig {
            id: "site-1".into(),
            domain: "demo.test".into(),
            aliases: vec![],
            site_type: "php".into(),
            web_server: "nginx".into(),
            root_path: "/tmp/demo".into(),
            php_version: "8.3".into(),
            rewrite_preset: "laravel".into(),
            proxy_target: String::new(),
            port: 8080,
            ssl_port: 8443,
            enable_ssl: true,
            sync_hosts: true,
            enabled: true,
            stack_id: String::new(),
            updated_at_ms: 123,
        });
        ws.save_state(&st).unwrap();
        let loaded = ws.load_state();
        assert!(loaded.keep_running_on_exit);
        assert_eq!(loaded.sites.len(), 1);
        assert_eq!(loaded.sites[0].domain, "demo.test");
    }
}
