//! Native service binary discovery, isolated config/data bootstrapping, lifecycle
//! supervision (`start`, `stop`, `restart`, `reload`), health probing, and Ollama model API.

use crate::catalog::full_catalog;
use crate::platform::{
    command_hidden, graceful_stop_pid, is_pid_alive, read_process_metrics,
};
use crate::ports::check_tcp_port_open;
use crate::state::{DevStackState, ManagedProcInfo, ServiceInstanceConfig, WorkspacePaths};
use mipo_sidecar_rpc::{RpcContext, now_ms};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::thread;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredServiceBinary {
    pub version: String,
    pub binary_path: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceStatusView {
    pub id: String,
    pub name: String,
    pub category: String,
    pub installed: bool,
    pub visible: bool,
    pub running: bool,
    pub port_open: bool,
    pub active_version: String,
    pub pid: u32,
    pub port: u16,
    pub ssl_port: u16,
    pub rss_mb: f64,
    pub cpu_percent: f64,
    pub binary_path: String,
    pub conf_path: String,
    pub log_path: String,
    pub versions: Vec<DiscoveredServiceBinary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OllamaModelInfo {
    pub name: String,
    pub size_bytes: u64,
    pub modified_at: String,
}

fn exe_suffix() -> &'static str {
    if cfg!(windows) { ".exe" } else { "" }
}

pub fn service_binary_names(service_id: &str) -> &'static [&'static str] {
    match service_id {
        "nginx" => &["nginx"],
        "caddy" => &["caddy"],
        "apache" => &["httpd", "apache2"],
        "tomcat" => &["catalina"],
        "mysql" => &["mysqld"],
        "mariadb" => &["mariadbd", "mysqld"],
        "postgresql" => &["postgres"],
        "mongodb" => &["mongod"],
        "redis" => &["redis-server", "valkey-server"],
        "memcached" => &["memcached"],
        "rabbitmq" => &["rabbitmq-server"],
        "etcd" => &["etcd"],
        "mailpit" => &["mailpit"],
        "ollama" => &["ollama"],
        "php-fpm" => &["php-fpm"],
        _ => &[],
    }
}

fn service_search_dirs(ws: &WorkspacePaths, service_id: &str, custom_paths: &[String]) -> Vec<(PathBuf, &'static str)> {
    let mut dirs = Vec::new();
    // 1. MIPO isolated downloads (runtimes/<id>/<ver> or services/<id>/<ver>/pkg)
    for base_root in [&ws.runtimes_dir, &ws.services_dir] {
        let svc_dir = base_root.join(service_id);
        if let Ok(entries) = fs::read_dir(&svc_dir) {
            for e in entries.flatten() {
                let p = e.path();
                for sub in ["", "bin", "sbin", "pkg", "pkg/bin"] {
                    let cand = if sub.is_empty() { p.clone() } else { p.join(sub) };
                    if cand.is_dir() {
                        dirs.push((cand, "managed"));
                    }
                }
            }
        }
    }

    // 2. Custom paths
    for raw in custom_paths {
        let p = PathBuf::from(raw.trim());
        if p.is_dir() {
            dirs.push((p, "custom"));
        }
    }

    // 3. Homebrew / OS / Scoop
    #[cfg(unix)]
    {
        for opt_root in ["/opt/homebrew/opt", "/usr/local/opt"] {
            if let Ok(entries) = fs::read_dir(opt_root) {
                for e in entries.flatten() {
                    let ep = e.path();
                    for sub in ["bin", "sbin", "libexec/bin"] {
                        let d = ep.join(sub);
                        if d.is_dir() {
                            dirs.push((d, "homebrew"));
                        }
                    }
                }
            }
        }
        for sys in [
            "/opt/homebrew/bin",
            "/opt/homebrew/sbin",
            "/usr/local/bin",
            "/usr/local/sbin",
            "/usr/bin",
            "/usr/sbin",
        ] {
            let p = PathBuf::from(sys);
            if p.is_dir() {
                dirs.push((p, "system"));
            }
        }
        if service_id == "ollama" {
            let app_bin = PathBuf::from("/Applications/Ollama.app/Contents/Resources");
            if app_bin.is_dir() {
                dirs.push((app_bin, "system"));
            }
        }
    }
    #[cfg(windows)]
    {
        if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
            let ollama_dir = PathBuf::from(local_app_data).join("Programs/Ollama");
            if ollama_dir.is_dir() {
                dirs.push((ollama_dir, "system"));
            }
        }
        if let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
            let scoop = home.join("scoop/apps");
            if let Ok(entries) = fs::read_dir(&scoop) {
                for e in entries.flatten() {
                    let cur = e.path().join("current");
                    if cur.join("bin").is_dir() {
                        dirs.push((cur.join("bin"), "toolchain"));
                    } else if cur.is_dir() {
                        dirs.push((cur, "toolchain"));
                    }
                }
            }
        }
        for base in [r"C:\Program Files", r"C:\tools"] {
            if let Ok(entries) = fs::read_dir(base) {
                for e in entries.flatten() {
                    let p = e.path();
                    if p.join("bin").is_dir() {
                        dirs.push((p.join("bin"), "system"));
                    }
                }
            }
        }
    }

    if let Some(path_os) = std::env::var_os("PATH") {
        for p in std::env::split_paths(&path_os) {
            if p.is_dir() && !p.ends_with("shims") {
                dirs.push((p, "system"));
            }
        }
    }

    dirs
}

pub fn discover_service_binaries(
    ws: &WorkspacePaths,
    service_id: &str,
    custom_paths: &[String],
) -> Vec<DiscoveredServiceBinary> {
    let bin_names = service_binary_names(service_id);
    let dirs = service_search_dirs(ws, service_id, custom_paths);
    let mut found = Vec::new();
    let mut seen = BTreeSet::new();

    for (dir, source) in dirs {
        for &bin_name in bin_names {
            let target_name = if cfg!(windows) && service_id == "tomcat" {
                "catalina.bat".to_string()
            } else if service_id == "tomcat" {
                "catalina.sh".to_string()
            } else {
                format!("{bin_name}{}", exe_suffix())
            };
            let cand = dir.join(&target_name);
            if !cand.is_file() {
                continue;
            }
            let canon = fs::canonicalize(&cand).unwrap_or(cand);
            let canon_str = canon.to_string_lossy().into_owned();
            if !seen.insert(canon_str.clone()) {
                continue;
            }
            let version = probe_service_version(service_id, &canon)
                .unwrap_or_else(|| "detected".into());
            found.push(DiscoveredServiceBinary {
                version,
                binary_path: canon_str,
                source: source.to_string(),
            });
        }
    }
    found
}

fn probe_service_version(service_id: &str, exe: &Path) -> Option<String> {
    let args: &[&str] = match service_id {
        "nginx" | "apache" => &["-v"],
        "caddy" => &["version"],
        "tomcat" => &["version"],
        "mysql" | "mariadb" | "postgresql" | "redis" | "mongodb" | "ollama" | "etcd" => {
            &["--version"]
        }
        "mailpit" => &["version"],
        "memcached" => &["-V"],
        "php-fpm" => &["-v"],
        _ => return None,
    };
    let out = command_hidden(exe).args(args).output().ok()?;
    let txt = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    crate::runtimes::extract_semver_token(&txt)
}

pub fn list_services_status(ws: &WorkspacePaths, state: &mut DevStackState) -> Vec<ServiceStatusView> {
    let items: Vec<_> = full_catalog()
        .into_iter()
        .filter(|c| c.kind == "service")
        .collect();

    let mut stale_keys = Vec::new();
    let mut views = Vec::with_capacity(items.len());

    for item in items {
        let versions = discover_service_binaries(ws, &item.id, &state.custom_paths);
        let cfg = state.service_configs.get(&item.id);
        let default_port = cfg.map(|c| c.port).filter(|&p| p > 0).unwrap_or(item.default_port);
        let default_ssl_port = cfg
            .map(|c| c.ssl_port)
            .filter(|&p| p > 0)
            .unwrap_or(item.default_ssl_port);
        let visible = cfg
            .map(|c| c.visible)
            .unwrap_or_else(|| state.visible_modules.contains(&item.id));

        let managed = state.managed_pids.get(&item.id).cloned();
        let pid_alive = managed
            .as_ref()
            .is_some_and(|m| is_pid_alive(m.pid));

        if managed.is_some() && !pid_alive {
            stale_keys.push(item.id.clone());
        }

        let port_open = default_port > 0 && check_tcp_port_open(default_port);
        let running = pid_alive || port_open;
        let metrics = managed
            .as_ref()
            .filter(|_| pid_alive)
            .map(|m| read_process_metrics(m.pid))
            .unwrap_or_default();

        let active_version = managed
            .as_ref()
            .map(|m| m.version.clone())
            .filter(|v| !v.is_empty())
            .or_else(|| cfg.map(|c| c.preferred_version.clone()).filter(|v| !v.is_empty()))
            .or_else(|| versions.first().map(|v| v.version.clone()))
            .unwrap_or_default();

        let inst_ver_dir = if active_version.is_empty() {
            "default".to_string()
        } else {
            active_version.clone()
        };
        let (_, conf_file, log_file) = service_paths(ws, &item.id, &inst_ver_dir);
        let rel_conf = conf_file
            .strip_prefix(&ws.root)
            .unwrap_or(&conf_file)
            .to_string_lossy()
            .replace('\\', "/");
        let rel_log = log_file
            .strip_prefix(&ws.root)
            .unwrap_or(&log_file)
            .to_string_lossy()
            .replace('\\', "/");

        views.push(ServiceStatusView {
            id: item.id,
            name: item.name,
            category: item.category,
            installed: !versions.is_empty(),
            visible,
            running,
            port_open,
            active_version,
            pid: if pid_alive { managed.as_ref().map(|m| m.pid).unwrap_or(0) } else { 0 },
            port: default_port,
            ssl_port: default_ssl_port,
            rss_mb: metrics.rss_mb,
            cpu_percent: metrics.cpu_percent,
            binary_path: managed
                .as_ref()
                .map(|m| m.binary_path.clone())
                .filter(|b| !b.is_empty())
                .or_else(|| versions.first().map(|v| v.binary_path.clone()))
                .unwrap_or_default(),
            conf_path: if conf_file.is_file() { rel_conf } else { String::new() },
            log_path: if log_file.is_file() { rel_log } else { String::new() },
            versions,
        });
    }

    if !stale_keys.is_empty() {
        for k in stale_keys {
            state.managed_pids.remove(&k);
        }
        let _ = ws.save_state(state);
    }

    views
}

fn service_paths(ws: &WorkspacePaths, service_id: &str, version: &str) -> (PathBuf, PathBuf, PathBuf) {
    let base = ws.services_dir.join(service_id).join(version);
    let conf_dir = base.join("conf");
    let data_dir = base.join("data");
    let logs_dir = base.join("logs");
    let run_dir = base.join("run");
    for d in [&conf_dir, &data_dir, &logs_dir, &run_dir] {
        let _ = fs::create_dir_all(d);
    }
    let conf_file = match service_id {
        "nginx" => conf_dir.join("nginx.conf"),
        "caddy" => conf_dir.join("Caddyfile"),
        "apache" => conf_dir.join("httpd.conf"),
        "mysql" | "mariadb" => conf_dir.join("my.cnf"),
        "postgresql" => data_dir.join("postgresql.conf"),
        "mongodb" => conf_dir.join("mongod.conf"),
        "redis" => conf_dir.join("redis.conf"),
        "php-fpm" => conf_dir.join("php-fpm.conf"),
        _ => conf_dir.join(format!("{service_id}.conf")),
    };
    let log_file = logs_dir.join(format!("{service_id}.log"));
    (base, conf_file, log_file)
}

pub(crate) fn ensure_service_bootstrapped(
    ws: &WorkspacePaths,
    service_id: &str,
    version: &str,
    exe: &Path,
    port: u16,
) -> Result<(PathBuf, PathBuf, PathBuf), String> {
    let (base, conf_file, log_file) = service_paths(ws, service_id, version);
    let conf_dir = base.join("conf");
    let data_dir = base.join("data");
    let logs_dir = base.join("logs");
    let run_dir = base.join("run");

    if !log_file.is_file() {
        let _ = fs::write(&log_file, "");
    }

    match service_id {
        "nginx" => {
            let mime_file = conf_dir.join("mime.types");
            if !mime_file.is_file() {
                let sys_mime = exe
                    .parent()
                    .and_then(|p| p.parent())
                    .map(|root| root.join("conf/mime.types"))
                    .filter(|p| p.is_file());
                if let Some(src) = sys_mime {
                    let _ = fs::copy(src, &mime_file);
                } else {
                    let _ = fs::write(
                        &mime_file,
                        "types {\n    text/html                             html htm shtml;\n    text/css                              css;\n    application/javascript                js mjs;\n    application/json                      json;\n    image/png                             png;\n    image/jpeg                            jpeg jpg;\n    image/svg+xml                         svg svgz;\n    image/webp                            webp;\n    font/woff2                            woff2;\n    application/octet-stream              bin exe dll;\n}\n",
                    );
                }
            }
            let fcgi_file = conf_dir.join("fastcgi_params");
            if !fcgi_file.is_file() {
                let sys_fcgi = exe
                    .parent()
                    .and_then(|p| p.parent())
                    .map(|root| root.join("conf/fastcgi_params"))
                    .filter(|p| p.is_file());
                if let Some(src) = sys_fcgi {
                    let _ = fs::copy(src, &fcgi_file);
                } else {
                    let _ = fs::write(
                        &fcgi_file,
                        "fastcgi_param  QUERY_STRING       $query_string;\n\
fastcgi_param  REQUEST_METHOD     $request_method;\n\
fastcgi_param  CONTENT_TYPE       $content_type;\n\
fastcgi_param  CONTENT_LENGTH     $content_length;\n\
fastcgi_param  SCRIPT_NAME        $fastcgi_script_name;\n\
fastcgi_param  REQUEST_URI        $request_uri;\n\
fastcgi_param  DOCUMENT_URI       $document_uri;\n\
fastcgi_param  DOCUMENT_ROOT      $document_root;\n\
fastcgi_param  SERVER_PROTOCOL    $server_protocol;\n\
fastcgi_param  REQUEST_SCHEME     $scheme;\n\
fastcgi_param  REMOTE_ADDR        $remote_addr;\n\
fastcgi_param  REMOTE_PORT        $remote_port;\n\
fastcgi_param  SERVER_ADDR        $server_addr;\n\
fastcgi_param  SERVER_PORT        $server_port;\n\
fastcgi_param  SERVER_NAME        $server_name;\n",
                    );
                }
            }
            if !conf_file.is_file() {
                let sites_glob = ws.sites_dir.join("nginx/*.conf");
                let tpl = format!(
                    "worker_processes 1;\n\
daemon off;\n\
pid \"{}\";\n\
error_log \"{}\";\n\
events {{ worker_connections 1024; }}\n\
http {{\n\
    include \"{}\";\n\
    default_type application/octet-stream;\n\
    sendfile on;\n\
    access_log \"{}\";\n\
    server {{\n\
        listen 127.0.0.1:{};\n\
        server_name localhost;\n\
        location / {{ return 200 'MIPO DevStack Nginx Ready'; add_header Content-Type text/plain; }}\n\
    }}\n\
    include \"{}\";\n\
}}\n",
                    run_dir.join("nginx.pid").to_string_lossy().replace('\\', "/"),
                    log_file.to_string_lossy().replace('\\', "/"),
                    mime_file.to_string_lossy().replace('\\', "/"),
                    logs_dir.join("access.log").to_string_lossy().replace('\\', "/"),
                    port,
                    sites_glob.to_string_lossy().replace('\\', "/")
                );
                fs::write(&conf_file, tpl).map_err(|e| e.to_string())?;
            }
        }
        "caddy" if !conf_file.is_file() => {
            let sites_glob = ws.sites_dir.join("caddy/*.caddy");
            let tpl = format!(
                "{{\n    admin 127.0.0.1:2019\n}}\nhttp://127.0.0.1:{port} {{\n    respond \"MIPO DevStack Caddy Ready\"\n}}\nimport {}\n",
                sites_glob.to_string_lossy().replace('\\', "/")
            );
            fs::write(&conf_file, tpl).map_err(|e| e.to_string())?;
        }
        "apache" if !conf_file.is_file() => {
            let sites_glob = ws.sites_dir.join("apache/*.conf");
            let tpl = format!(
                "ServerRoot \"{}\"\n\
Listen 127.0.0.1:{}\n\
ServerName localhost:{}\n\
PidFile \"{}\"\n\
DocumentRoot \"{}\"\n\
<Directory \"{}\">\n\
    Options Indexes FollowSymLinks\n\
    AllowOverride All\n\
    Require all granted\n\
</Directory>\n\
ErrorLog \"{}\"\n\
LogLevel warn\n\
IncludeOptional \"{}\"\n",
                base.to_string_lossy().replace('\\', "/"),
                port,
                port,
                run_dir.join("httpd.pid").to_string_lossy().replace('\\', "/"),
                data_dir.to_string_lossy().replace('\\', "/"),
                data_dir.to_string_lossy().replace('\\', "/"),
                log_file.to_string_lossy().replace('\\', "/"),
                sites_glob.to_string_lossy().replace('\\', "/"),
            );
            fs::write(&conf_file, tpl).map_err(|e| e.to_string())?;
        }
        "redis" if !conf_file.is_file() => {
            let tpl = format!(
                "bind 127.0.0.1\nport {port}\ndaemonize no\ndir \"{}\"\nlogfile \"{}\"\n",
                data_dir.to_string_lossy().replace('\\', "/"),
                log_file.to_string_lossy().replace('\\', "/")
            );
            fs::write(&conf_file, tpl).map_err(|e| e.to_string())?;
        }
        "mysql" | "mariadb" => {
            if !conf_file.is_file() {
                let tpl = format!(
                    "[mysqld]\nbind-address=127.0.0.1\nport={port}\ndatadir={}\nlog-error={}\n",
                    data_dir.to_string_lossy().replace('\\', "/"),
                    log_file.to_string_lossy().replace('\\', "/")
                );
                fs::write(&conf_file, tpl).map_err(|e| e.to_string())?;
            }
            if !data_dir.join("mysql").is_dir() {
                let is_mariadb = service_id == "mariadb"
                    || exe
                        .file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.to_ascii_lowercase().contains("mariadb"))
                    || command_hidden(exe)
                        .arg("--version")
                        .output()
                        .ok()
                        .is_some_and(|o| {
                            String::from_utf8_lossy(&o.stdout)
                                .to_ascii_lowercase()
                                .contains("mariadb")
                        });
                if is_mariadb {
                    let install_db = exe
                        .parent()
                        .and_then(|p| {
                            for name in ["mariadb-install-db", "mysql_install_db"] {
                                let cand = p.join(format!("{name}{}", exe_suffix()));
                                if cand.is_file() {
                                    return Some(cand);
                                }
                            }
                            None
                        })
                        .unwrap_or_else(|| PathBuf::from("mariadb-install-db"));
                    let status = command_hidden(install_db)
                        .args([&format!("--datadir={}", data_dir.display())])
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status();
                    if let Ok(st) = status
                        && !st.success()
                    {
                        return Err("MariaDB datadir initialization failed".into());
                    }
                } else {
                    let status = command_hidden(exe)
                        .args([
                            "--initialize-insecure",
                            &format!("--datadir={}", data_dir.display()),
                        ])
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status();
                    if let Ok(st) = status
                        && !st.success()
                    {
                        return Err("MySQL datadir initialization failed".into());
                    }
                }
            }
        }
        "postgresql" => {
            if !data_dir.join("PG_VERSION").is_file() {
                let initdb = exe
                    .parent()
                    .map(|p| p.join(format!("initdb{}", exe_suffix())))
                    .filter(|p| p.is_file())
                    .unwrap_or_else(|| PathBuf::from("initdb"));
                let st = command_hidden(initdb)
                    .args(["-D", &data_dir.to_string_lossy(), "-U", "postgres", "-A", "trust"])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .map_err(|e| format!("Failed to run PostgreSQL initdb: {e}"))?;
                if !st.success() {
                    return Err("PostgreSQL initdb failed".into());
                }
            }
        }
        "php-fpm" if !conf_file.is_file() => {
            let eff_port = if port == 0 { 9000 } else { port };
            let tpl = format!(
                "[global]\npid = {}\nerror_log = {}\ndaemonize = no\n\n[www]\nlisten = 127.0.0.1:{}\npm = dynamic\npm.max_children = 10\npm.start_servers = 2\npm.min_spare_servers = 1\npm.max_spare_servers = 4\n",
                run_dir.join("php-fpm.pid").to_string_lossy().replace('\\', "/"),
                log_file.to_string_lossy().replace('\\', "/"),
                eff_port
            );
            fs::write(&conf_file, tpl).map_err(|e| e.to_string())?;
        }
        _ => {}
    }

    Ok((base, conf_file, log_file))
}

pub fn start_service(
    ctx: &RpcContext,
    ws: &WorkspacePaths,
    state: &mut DevStackState,
    service_id: &str,
    requested_version: &str,
) -> Result<ServiceStatusView, String> {
    if let Some(existing) = state.managed_pids.get(service_id)
        && is_pid_alive(existing.pid)
    {
        return Ok(list_services_status(ws, state)
            .into_iter()
            .find(|s| s.id == service_id)
            .ok_or_else(|| format!("Service `{service_id}` not found"))?);
    }

    let item = full_catalog()
        .into_iter()
        .find(|i| i.id == service_id && i.kind == "service")
        .ok_or_else(|| format!("Unknown service `{service_id}`"))?;
    let versions = discover_service_binaries(ws, service_id, &state.custom_paths);
    let chosen = if !requested_version.trim().is_empty() {
        versions
            .iter()
            .find(|v| v.version == requested_version.trim())
            .or_else(|| versions.first())
    } else {
        versions.first()
    }
    .ok_or_else(|| format!("No binary installed for `{service_id}`. Install or configure custom path first."))?;

    let port = state
        .service_configs
        .get(service_id)
        .map(|c| c.port)
        .filter(|&p| p > 0)
        .unwrap_or(item.default_port);
    if port > 0 && check_tcp_port_open(port) {
        return Err(format!(
            "Port {port} is already occupied before starting `{service_id}`. Use Port Inspector to free it or change service port."
        ));
    }

    let exe = Path::new(&chosen.binary_path);
    let (base_dir, conf_file, log_file) =
        ensure_service_bootstrapped(ws, service_id, &chosen.version, exe, port)?;

    let log_out = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_file)
        .map_err(|e| e.to_string())?;
    let log_err = log_out.try_clone().map_err(|e| e.to_string())?;

    let mut cmd = command_hidden(exe);
    cmd.stdout(Stdio::from(log_out))
        .stderr(Stdio::from(log_err));

    let data_dir = base_dir.join("data");
    let conf_str = conf_file.to_string_lossy().into_owned();
    let data_str = data_dir.to_string_lossy().into_owned();

    match service_id {
        "nginx" => {
            let check = command_hidden(exe)
                .args(["-t", "-c", &conf_str])
                .output()
                .map_err(|e| format!("Failed to run `nginx -t`: {e}"))?;
            if !check.status.success() {
                return Err(format!(
                    "Nginx config validation failed: {}",
                    String::from_utf8_lossy(&check.stderr)
                ));
            }
            cmd.args(["-c", &conf_str]);
        }
        "caddy" => {
            cmd.args(["run", "--config", &conf_str, "--adapter", "caddyfile"]);
        }
        "apache" => {
            cmd.args(["-DFOREGROUND", "-f", &conf_str]);
        }
        "tomcat" => {
            cmd.args(["run"]);
        }
        "mysql" | "mariadb" => {
            cmd.args([
                &format!("--defaults-file={conf_str}"),
                &format!("--port={port}"),
                "--bind-address=127.0.0.1",
            ]);
        }
        "postgresql" => {
            cmd.args([
                "-D",
                &data_str,
                "-p",
                &port.to_string(),
                "-h",
                "127.0.0.1",
            ]);
        }
        "mongodb" => {
            cmd.args([
                "--dbpath",
                &data_str,
                "--port",
                &port.to_string(),
                "--bind_ip",
                "127.0.0.1",
            ]);
        }
        "redis" => {
            cmd.args([&conf_str]);
        }
        "memcached" => {
            cmd.args(["-p", &port.to_string(), "-l", "127.0.0.1"]);
        }
        "etcd" => {
            cmd.args([
                "--data-dir",
                &data_str,
                "--listen-client-urls",
                &format!("http://127.0.0.1:{port}"),
                "--advertise-client-urls",
                &format!("http://127.0.0.1:{port}"),
            ]);
        }
        "mailpit" => {
            let web_port = item.default_ssl_port.max(8025);
            cmd.args([
                "--smtp",
                &format!("127.0.0.1:{port}"),
                "--listen",
                &format!("127.0.0.1:{web_port}"),
            ]);
        }
        "ollama" => {
            cmd.env("OLLAMA_HOST", format!("127.0.0.1:{port}"));
            cmd.args(["serve"]);
        }
        "php-fpm" => {
            cmd.args(["-F", "-y", &conf_str]);
        }
        _ => {}
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to spawn `{service_id}`: {e}"))?;
    let pid = child.id();

    // Brief health check: ensure it did not exit immediately
    thread::sleep(Duration::from_millis(250));
    if let Ok(Some(exit)) = child.try_wait() {
        let tail = crate::logs::tail_log_file(
            ws,
            &log_file.to_string_lossy(),
            12,
            "",
        )
        .unwrap_or_default()
        .join("\n");
        return Err(format!(
            "`{service_id}` exited immediately with {exit}. Recent log:\n{tail}"
        ));
    }

    // Wait briefly for port readiness (best-effort up to 1.5s)
    if port > 0 {
        for _ in 0..10 {
            if check_tcp_port_open(port) {
                break;
            }
            thread::sleep(Duration::from_millis(120));
        }
    }

    state.managed_pids.insert(
        service_id.to_string(),
        ManagedProcInfo {
            service_id: service_id.to_string(),
            version: chosen.version.clone(),
            pid,
            port,
            started_at_ms: now_ms(),
            binary_path: chosen.binary_path.clone(),
            conf_path: conf_str,
            log_path: log_file.to_string_lossy().into_owned(),
        },
    );
    ws.save_state(state)?;

    ctx.notify(
        "service.status",
        json!({ "serviceId": service_id, "running": true, "pid": pid, "port": port }),
    );

    list_services_status(ws, state)
        .into_iter()
        .find(|s| s.id == service_id)
        .ok_or_else(|| "Service status lookup failed".into())
}

pub fn stop_service(
    ctx: &RpcContext,
    ws: &WorkspacePaths,
    state: &mut DevStackState,
    service_id: &str,
) -> Result<(), String> {
    if let Some(proc_info) = state.managed_pids.remove(service_id) {
        if is_pid_alive(proc_info.pid) {
            graceful_stop_pid(proc_info.pid)?;
        }
        ws.save_state(state)?;
    }
    ctx.notify(
        "service.status",
        json!({ "serviceId": service_id, "running": false }),
    );
    Ok(())
}

pub fn reload_service(
    ws: &WorkspacePaths,
    state: &DevStackState,
    service_id: &str,
) -> Result<String, String> {
    let Some(proc_info) = state.managed_pids.get(service_id) else {
        return Err(format!("Service `{service_id}` is not running under MIPO DevStack"));
    };
    if !is_pid_alive(proc_info.pid) {
        return Err(format!("Service `{service_id}` process exited"));
    }
    match service_id {
        "nginx" => {
            let check = command_hidden(&proc_info.binary_path)
                .args(["-t", "-c", &proc_info.conf_path])
                .output()
                .map_err(|e| e.to_string())?;
            if !check.status.success() {
                return Err(format!(
                    "nginx config test failed: {}",
                    String::from_utf8_lossy(&check.stderr)
                ));
            }
            #[cfg(unix)]
            {
                command_hidden("/bin/kill")
                    .args(["-HUP", &proc_info.pid.to_string()])
                    .status()
                    .map_err(|e| e.to_string())?;
            }
            Ok("Nginx config validated & reloaded".into())
        }
        "caddy" => {
            let out = command_hidden(&proc_info.binary_path)
                .args(["reload", "--config", &proc_info.conf_path])
                .output()
                .map_err(|e| e.to_string())?;
            if out.status.success() {
                Ok("Caddy reloaded".into())
            } else {
                Err(String::from_utf8_lossy(&out.stderr).into_owned())
            }
        }
        _ => {
            let _ = ws;
            Ok(format!("Service `{service_id}` active"))
        }
    }
}

pub fn stop_all_managed_on_shutdown(ws: &WorkspacePaths, state: &mut DevStackState) {
    if state.keep_running_on_exit {
        return;
    }
    let keys: Vec<String> = state.managed_pids.keys().cloned().collect();
    for k in keys {
        if let Some(info) = state.managed_pids.remove(&k)
            && is_pid_alive(info.pid)
        {
            let _ = graceful_stop_pid(info.pid);
        }
    }
    let _ = ws.save_state(state);
}

pub fn update_service_port(
    ctx: &RpcContext,
    ws: &WorkspacePaths,
    state: &mut DevStackState,
    service_id: &str,
    new_port: u16,
    new_ssl_port: Option<u16>,
) -> Result<ServiceStatusView, String> {
    if new_port == 0 {
        return Err("Port must be between 1 and 65535".into());
    }
    let item = full_catalog()
        .into_iter()
        .find(|i| i.id == service_id && i.kind == "service")
        .ok_or_else(|| format!("Unknown service `{service_id}`"))?;

    let was_running_ver = state
        .managed_pids
        .get(service_id)
        .filter(|m| is_pid_alive(m.pid))
        .map(|m| m.version.clone());

    let cfg = state
        .service_configs
        .entry(service_id.to_string())
        .or_insert_with(|| ServiceInstanceConfig {
            service_id: service_id.to_string(),
            preferred_version: String::new(),
            port: item.default_port,
            ssl_port: item.default_ssl_port,
            bind_addr: "127.0.0.1".into(),
            auto_start: false,
            visible: true,
        });
    cfg.port = new_port;
    if let Some(sp) = new_ssl_port
        && sp > 0
    {
        cfg.ssl_port = sp;
    }

    // Update generated config file for active/known version if present
    let ver_hint = was_running_ver
        .clone()
        .or_else(|| {
            if cfg.preferred_version.is_empty() {
                None
            } else {
                Some(cfg.preferred_version.clone())
            }
        })
        .unwrap_or_else(|| "default".to_string());
    let (_, conf_file, _) = service_paths(ws, service_id, &ver_hint);
    if conf_file.is_file()
        && let Ok(text) = fs::read_to_string(&conf_file)
    {
        let rewritten = rewrite_conf_listen_port(service_id, &text, new_port);
        if rewritten != text {
            let _ = fs::write(&conf_file, rewritten);
        }
    }

    ws.save_state(state)?;

    if let Some(ver) = was_running_ver {
        stop_service(ctx, ws, state, service_id)?;
        return start_service(ctx, ws, state, service_id, &ver);
    }

    list_services_status(ws, state)
        .into_iter()
        .find(|s| s.id == service_id)
        .ok_or_else(|| "Service status lookup failed".into())
}

fn rewrite_conf_listen_port(service_id: &str, content: &str, new_port: u16) -> String {
    content
        .lines()
        .map(|line| {
            let t = line.trim();
            match service_id {
                "nginx" if t.starts_with("listen 127.0.0.1:") => {
                    format!("        listen 127.0.0.1:{new_port};")
                }
                "apache" if t.starts_with("Listen 127.0.0.1:") => {
                    format!("Listen 127.0.0.1:{new_port}")
                }
                "apache" if t.starts_with("ServerName localhost:") => {
                    format!("ServerName localhost:{new_port}")
                }
                "redis" if t.starts_with("port ") => format!("port {new_port}"),
                "mysql" | "mariadb" if t.starts_with("port=") => format!("port={new_port}"),
                "php-fpm" if t.starts_with("listen = 127.0.0.1:") => {
                    format!("listen = 127.0.0.1:{new_port}")
                }
                _ => line.to_string(),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}

// ---- Local Ollama Management Helpers (links into MIPO `agents.models`) ----

pub fn list_ollama_models(port: u16) -> Result<Vec<OllamaModelInfo>, String> {
    let p = if port == 0 { 11434 } else { port };
    let url = format!("http://127.0.0.1:{p}/api/tags");
    let client = reqwest::blocking::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(3))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client.get(&url).send().map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("Ollama HTTP {}", resp.status()));
    }
    let body: Value = resp.json().map_err(|e| e.to_string())?;
    let models = body
        .get("models")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|m| {
                    let name = m.get("name").and_then(Value::as_str)?.to_string();
                    let size_bytes = m.get("size").and_then(Value::as_u64).unwrap_or(0);
                    let modified_at = m
                        .get("modified_at")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    Some(OllamaModelInfo {
                        name,
                        size_bytes,
                        modified_at,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(models)
}

pub fn pull_ollama_model(
    ctx: &RpcContext,
    ws: &WorkspacePaths,
    state: &DevStackState,
    model_name: &str,
) -> Result<Value, String> {
    let model = model_name.trim();
    if model.is_empty()
        || !model
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '.' | '-' | '_' | '/'))
    {
        return Err("Invalid Ollama model name".into());
    }
    let bins = discover_service_binaries(ws, "ollama", &state.custom_paths);
    let exe = bins
        .first()
        .map(|b| b.binary_path.clone())
        .ok_or_else(|| "Ollama binary not found on this machine".to_string())?;

    let task_id = format!("ollama-pull-{model}");
    ctx.notify(
        "task.progress",
        json!({ "taskId": task_id, "itemId": "ollama", "percent": 5, "message": format!("Pulling model {model}...") }),
    );
    let mut child = command_hidden(&exe)
        .args(["pull", model])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to invoke ollama pull: {e}"))?;

    if let Some(stderr) = child.stderr.take() {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            if !line.trim().is_empty() {
                ctx.notify("task.log", json!({ "line": line }));
            }
        }
    }
    let st = child.wait().map_err(|e| e.to_string())?;
    if !st.success() {
        return Err(format!("`ollama pull {model}` failed with {st}"));
    }
    ctx.notify(
        "task.progress",
        json!({ "taskId": task_id, "itemId": "ollama", "percent": 100, "message": format!("Pulled {model}") }),
    );
    Ok(json!({ "ok": true, "model": model }))
}

pub fn remove_ollama_model(
    ws: &WorkspacePaths,
    state: &DevStackState,
    model_name: &str,
) -> Result<Value, String> {
    let model = model_name.trim();
    if model.is_empty()
        || !model
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '.' | '-' | '_' | '/'))
    {
        return Err("Invalid Ollama model name".into());
    }
    let bins = discover_service_binaries(ws, "ollama", &state.custom_paths);
    let exe = bins
        .first()
        .map(|b| b.binary_path.clone())
        .ok_or_else(|| "Ollama binary not found".to_string())?;
    let out = command_hidden(&exe)
        .args(["rm", model])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    Ok(json!({ "ok": true, "removed": model }))
}
