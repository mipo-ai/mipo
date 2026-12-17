//! Local Site & Virtual Host engine with strict RFC-1123 domain validation
//! and isolated Nginx / Caddy / Apache vhost config generation.

use crate::ssl::{issue_site_cert, site_cert_paths};
use crate::state::{DevStackState, SiteConfig, WorkspacePaths};
use std::fs;
use std::path::{Path, PathBuf};

pub fn is_valid_domain(raw: &str) -> bool {
    let s = raw.trim().to_ascii_lowercase();
    if s.is_empty() || s.len() > 253 {
        return false;
    }
    if s == "localhost" {
        return true;
    }
    if !s.contains('.') {
        return false;
    }
    for label in s.split('.') {
        if label.is_empty() || label.len() > 63 {
            return false;
        }
        if label.starts_with('-') || label.ends_with('-') {
            return false;
        }
        if !label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return false;
        }
    }
    true
}

pub fn sanitize_rewrite_preset(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "laravel" => "laravel",
        "thinkphp" => "thinkphp",
        "wordpress" => "wordpress",
        "symfony" => "symfony",
        _ => "default",
    }
}

pub fn site_vhost_path(ws: &WorkspacePaths, site: &SiteConfig) -> PathBuf {
    let ext = match site.web_server.as_str() {
        "caddy" => "caddy",
        _ => "conf",
    };
    ws.sites_dir
        .join(&site.web_server)
        .join(format!("{}.{ext}", site.domain.trim().to_ascii_lowercase()))
}

pub fn validate_and_prepare_site(
    ws: &WorkspacePaths,
    state: &DevStackState,
    site: &mut SiteConfig,
) -> Result<(), String> {
    site.domain = site.domain.trim().to_ascii_lowercase();
    if !is_valid_domain(&site.domain) {
        return Err(format!("Invalid domain `{}`", site.domain));
    }
    site.aliases = site
        .aliases
        .iter()
        .map(|a| a.trim().to_ascii_lowercase())
        .filter(|a| !a.is_empty())
        .collect();
    for a in &site.aliases {
        if !is_valid_domain(a) {
            return Err(format!("Invalid alias domain `{a}`"));
        }
    }
    site.rewrite_preset = sanitize_rewrite_preset(&site.rewrite_preset).to_string();
    if site.port == 0 {
        site.port = 8080;
    }
    if site.ssl_port == 0 {
        site.ssl_port = 8443;
    }
    if site.site_type != "proxy" {
        let root = site.root_path.trim();
        if root.is_empty() {
            return Err("Site root directory is required".into());
        }
        if root.contains(['\r', '\n', ';', '{', '}']) {
            return Err("Invalid characters in site root path".into());
        }
        let p = Path::new(root);
        if !p.exists() {
            fs::create_dir_all(p)
                .map_err(|e| format!("Failed to create site root `{root}`: {e}"))?;
        }
    } else {
        let target = site.proxy_target.trim();
        if !(target.starts_with("http://") || target.starts_with("https://"))
            || target.contains(['\r', '\n', ';', '{', '}', ' '])
        {
            return Err("Reverse proxy upstream must be a valid http:// or https:// URL".into());
        }
    }

    if site.enable_ssl {
        let _ = issue_site_cert(
            ws,
            &site.domain,
            &site.aliases,
            &state.ssl_config.ca_common_name,
        )?;
    }

    write_site_vhost(ws, site, php_fpm_port_for_site(state, site))?;
    Ok(())
}

pub fn php_fpm_port_for_site(state: &DevStackState, site: &SiteConfig) -> u16 {
    let ver = site.php_version.trim();
    if !ver.is_empty()
        && let Some(cfg) = state.service_configs.get(&format!("php-fpm:{ver}"))
        && cfg.port > 0
    {
        return cfg.port;
    }
    state
        .service_configs
        .get("php-fpm")
        .map(|c| c.port)
        .filter(|&p| p > 0)
        .unwrap_or(9000)
}

pub fn write_site_vhost(
    ws: &WorkspacePaths,
    site: &SiteConfig,
    php_fpm_port: u16,
) -> Result<PathBuf, String> {
    let target = site_vhost_path(ws, site);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    if !site.enabled {
        let _ = fs::remove_file(&target);
        return Ok(target);
    }

    let (crt_path, key_path) = site_cert_paths(ws, &site.domain)?;
    let log_dir = ws.logs_dir.join("sites");
    fs::create_dir_all(&log_dir).map_err(|e| e.to_string())?;
    let access_log = log_dir.join(format!("{}.access.log", site.domain));
    let error_log = log_dir.join(format!("{}.error.log", site.domain));
    let fpm_port = if php_fpm_port == 0 { 9000 } else { php_fpm_port };

    let content = match site.web_server.as_str() {
        "caddy" => render_caddy_vhost(site, &crt_path, &key_path, &access_log, fpm_port),
        "apache" => render_apache_vhost(site, &crt_path, &key_path, &access_log, &error_log, fpm_port),
        _ => render_nginx_vhost(site, &crt_path, &key_path, &access_log, &error_log, fpm_port),
    };
    fs::write(&target, content).map_err(|e| e.to_string())?;
    Ok(target)
}

pub fn remove_site_vhost(ws: &WorkspacePaths, site: &SiteConfig) {
    let p = site_vhost_path(ws, site);
    let _ = fs::remove_file(p);
}

fn nginx_rewrite_block(preset: &str) -> &'static str {
    match preset {
        "laravel" => "    location / {\n        try_files $uri $uri/ /index.php?$query_string;\n    }\n",
        "thinkphp" => "    location / {\n        if (!-e $request_filename) {\n            rewrite ^(.*)$ /index.php?s=/$1 last;\n        }\n    }\n",
        "wordpress" => "    location / {\n        try_files $uri $uri/ /index.php?$args;\n    }\n",
        "symfony" => "    location / {\n        try_files $uri /index.php$is_args$args;\n    }\n",
        _ => "    location / {\n        try_files $uri $uri/ /index.html /index.php?$query_string;\n    }\n",
    }
}

pub fn render_nginx_vhost(
    site: &SiteConfig,
    crt: &Path,
    key: &Path,
    access_log: &Path,
    error_log: &Path,
    php_fpm_port: u16,
) -> String {
    let mut names = vec![site.domain.clone()];
    names.extend(site.aliases.clone());
    let server_name = names.join(" ");
    let root_norm = site.root_path.replace('\\', "/");

    let body = if site.site_type == "proxy" {
        format!(
            "    location / {{\n        proxy_pass {};\n        proxy_http_version 1.1;\n        proxy_set_header Host $host;\n        proxy_set_header X-Real-IP $remote_addr;\n        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;\n        proxy_set_header X-Forwarded-Proto $scheme;\n        proxy_set_header Upgrade $http_upgrade;\n        proxy_set_header Connection \"upgrade\";\n    }}\n",
            site.proxy_target
        )
    } else if site.site_type == "php" {
        format!(
            "    root \"{}\";\n    index index.php index.html index.htm;\n{}    location ~ \\.php$ {{\n        fastcgi_pass 127.0.0.1:{};\n        fastcgi_index index.php;\n        fastcgi_param SCRIPT_FILENAME $document_root$fastcgi_script_name;\n        include fastcgi_params;\n    }}\n",
            root_norm,
            nginx_rewrite_block(&site.rewrite_preset),
            php_fpm_port
        )
    } else {
        format!(
            "    root \"{}\";\n    index index.html index.htm;\n    location / {{\n        try_files $uri $uri/ /index.html =404;\n    }}\n",
            root_norm
        )
    };

    let mut out = format!(
        "# MIPO DevStack Site: {}\nserver {{\n    listen 127.0.0.1:{};\n    server_name {};\n    access_log \"{}\";\n    error_log \"{}\";\n{}}}\n",
        site.domain,
        site.port,
        server_name,
        access_log.to_string_lossy().replace('\\', "/"),
        error_log.to_string_lossy().replace('\\', "/"),
        body
    );

    if site.enable_ssl {
        out.push_str(&format!(
            "\nserver {{\n    listen 127.0.0.1:{} ssl;\n    server_name {};\n    ssl_certificate \"{}\";\n    ssl_certificate_key \"{}\";\n    ssl_protocols TLSv1.2 TLSv1.3;\n    access_log \"{}\";\n    error_log \"{}\";\n{}}}\n",
            site.ssl_port,
            server_name,
            crt.to_string_lossy().replace('\\', "/"),
            key.to_string_lossy().replace('\\', "/"),
            access_log.to_string_lossy().replace('\\', "/"),
            error_log.to_string_lossy().replace('\\', "/"),
            body
        ));
    }
    out
}

pub fn render_caddy_vhost(
    site: &SiteConfig,
    crt: &Path,
    key: &Path,
    access_log: &Path,
    php_fpm_port: u16,
) -> String {
    let handler = if site.site_type == "proxy" {
        format!("    reverse_proxy {}\n", site.proxy_target)
    } else if site.site_type == "php" {
        format!(
            "    root * \"{}\"\n    php_fastcgi 127.0.0.1:{}\n    file_server\n",
            site.root_path.replace('\\', "/"),
            php_fpm_port
        )
    } else {
        format!(
            "    root * \"{}\"\n    file_server\n",
            site.root_path.replace('\\', "/")
        )
    };
    let mut hosts = vec![format!("http://{}:{}", site.domain, site.port)];
    if site.enable_ssl {
        hosts.push(format!("https://{}:{}", site.domain, site.ssl_port));
    }
    let tls_line = if site.enable_ssl {
        format!(
            "    tls \"{}\" \"{}\"\n",
            crt.to_string_lossy().replace('\\', "/"),
            key.to_string_lossy().replace('\\', "/")
        )
    } else {
        String::new()
    };
    format!(
        "{} {{\n{}    log {{\n        output file \"{}\"\n    }}\n{}}}\n",
        hosts.join(", "),
        tls_line,
        access_log.to_string_lossy().replace('\\', "/"),
        handler
    )
}

pub fn render_apache_vhost(
    site: &SiteConfig,
    crt: &Path,
    key: &Path,
    access_log: &Path,
    error_log: &Path,
    php_fpm_port: u16,
) -> String {
    let root_norm = site.root_path.replace('\\', "/");
    let inner = if site.site_type == "proxy" {
        format!(
            "    ProxyPreserveHost On\n    ProxyPass / {}/\n    ProxyPassReverse / {}/\n",
            site.proxy_target.trim_end_matches('/'),
            site.proxy_target.trim_end_matches('/')
        )
    } else if site.site_type == "php" {
        format!(
            "    DocumentRoot \"{}\"\n    <Directory \"{}\">\n        Options Indexes FollowSymLinks\n        AllowOverride All\n        Require all granted\n    </Directory>\n    ProxyPassMatch \"^/(.*\\.php(/.*)?)$\" \"fcgi://127.0.0.1:{}/{}/$1\"\n",
            root_norm, root_norm, php_fpm_port, root_norm
        )
    } else {
        format!(
            "    DocumentRoot \"{}\"\n    <Directory \"{}\">\n        Options Indexes FollowSymLinks\n        AllowOverride All\n        Require all granted\n    </Directory>\n",
            root_norm, root_norm
        )
    };
    let mut out = format!(
        "<VirtualHost 127.0.0.1:{}>\n    ServerName {}\n{}    ErrorLog \"{}\"\n    CustomLog \"{}\" common\n</VirtualHost>\n",
        site.port,
        site.domain,
        inner,
        error_log.to_string_lossy().replace('\\', "/"),
        access_log.to_string_lossy().replace('\\', "/")
    );
    if site.enable_ssl {
        out.push_str(&format!(
            "\n<VirtualHost 127.0.0.1:{}>\n    ServerName {}\n    SSLEngine on\n    SSLCertificateFile \"{}\"\n    SSLCertificateKeyFile \"{}\"\n{}    ErrorLog \"{}\"\n    CustomLog \"{}\" common\n</VirtualHost>\n",
            site.ssl_port,
            site.domain,
            crt.to_string_lossy().replace('\\', "/"),
            key.to_string_lossy().replace('\\', "/"),
            inner,
            error_log.to_string_lossy().replace('\\', "/"),
            access_log.to_string_lossy().replace('\\', "/")
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domain_validation_blocks_config_injection() {
        assert!(is_valid_domain("app.test"));
        assert!(is_valid_domain("api-v2.shop.local"));
        assert!(is_valid_domain("localhost"));
        assert!(!is_valid_domain("bad;rm -rf /"));
        assert!(!is_valid_domain("evil.test\n}"));
        assert!(!is_valid_domain("-bad.test"));
    }

    #[test]
    fn renders_nginx_laravel_and_ssl_vhost() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = WorkspacePaths::from_root(tmp.path().to_path_buf());
        let docroot = tmp.path().join("public");
        let st = DevStackState::default();
        let mut site = SiteConfig {
            id: "s1".into(),
            domain: "blog.test".into(),
            aliases: vec!["www.blog.test".into()],
            site_type: "php".into(),
            web_server: "nginx".into(),
            root_path: docroot.to_string_lossy().into_owned(),
            php_version: "8.3".into(),
            rewrite_preset: "laravel".into(),
            proxy_target: String::new(),
            port: 8080,
            ssl_port: 8443,
            enable_ssl: true,
            sync_hosts: true,
            enabled: true,
            stack_id: String::new(),
            updated_at_ms: 0,
        };
        validate_and_prepare_site(&ws, &st, &mut site).unwrap();
        let conf_path = site_vhost_path(&ws, &site);
        let conf = fs::read_to_string(conf_path).unwrap();
        assert!(conf.contains("server_name blog.test www.blog.test;"));
        assert!(conf.contains("try_files $uri $uri/ /index.php?$query_string;"));
        assert!(conf.contains("ssl_certificate"));
    }
}
