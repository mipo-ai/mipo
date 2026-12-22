//! Built-in catalog of supported runtimes and native services across macOS, Windows, and Linux.

use crate::platform::{host_arch_name, host_os_name};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogItem {
    pub id: String,
    pub kind: String, // "runtime" | "service"
    pub category: String,
    pub name: String,
    pub default_port: u16,
    pub default_ssl_port: u16,
    pub versions: Vec<CatalogVersion>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogVersion {
    pub version: String,
    pub url: String,
    pub sha256: String,
    pub archive_type: String, // "tar.gz" | "zip" | "binary" | "system-pkg"
    pub brew_formula: String,
    pub scoop_pkg: String,
    pub apt_pkg: String,
}

fn ver(
    version: &str,
    url: String,
    archive_type: &str,
    brew: &str,
    scoop: &str,
    apt: &str,
) -> CatalogVersion {
    CatalogVersion {
        version: version.to_string(),
        url,
        sha256: String::new(),
        archive_type: archive_type.to_string(),
        brew_formula: brew.to_string(),
        scoop_pkg: scoop.to_string(),
        apt_pkg: apt.to_string(),
    }
}

pub fn full_catalog() -> Vec<CatalogItem> {
    let os = host_os_name();
    let arch = host_arch_name();
    let node_plat = match (os, arch) {
        ("macos", "arm64") => ("darwin-arm64", "tar.gz"),
        ("macos", _) => ("darwin-x64", "tar.gz"),
        ("windows", _) => ("win-x64", "zip"),
        (_, "arm64") => ("linux-arm64", "tar.gz"),
        _ => ("linux-x64", "tar.gz"),
    };
    let go_plat = match (os, arch) {
        ("macos", "arm64") => ("darwin-arm64", "tar.gz"),
        ("macos", _) => ("darwin-amd64", "tar.gz"),
        ("windows", _) => ("windows-amd64", "zip"),
        (_, "arm64") => ("linux-arm64", "tar.gz"),
        _ => ("linux-amd64", "tar.gz"),
    };
    let caddy_plat = match (os, arch) {
        ("macos", "arm64") => ("mac_arm64", "tar.gz"),
        ("macos", _) => ("mac_amd64", "tar.gz"),
        ("windows", _) => ("windows_amd64", "zip"),
        (_, "arm64") => ("linux_arm64", "tar.gz"),
        _ => ("linux_amd64", "tar.gz"),
    };
    let mailpit_plat = match (os, arch) {
        ("macos", "arm64") => ("darwin-arm64", "tar.gz"),
        ("macos", _) => ("darwin-amd64", "tar.gz"),
        ("windows", _) => ("windows-amd64", "zip"),
        (_, "arm64") => ("linux-arm64", "tar.gz"),
        _ => ("linux-amd64", "tar.gz"),
    };
    let bun_plat = match (os, arch) {
        ("macos", "arm64") => ("darwin-aarch64", "zip"),
        ("macos", _) => ("darwin-x64", "zip"),
        ("windows", _) => ("windows-x64", "zip"),
        (_, "arm64") => ("linux-aarch64", "zip"),
        _ => ("linux-x64", "zip"),
    };
    let deno_plat = match (os, arch) {
        ("macos", "arm64") => "aarch64-apple-darwin",
        ("macos", _) => "x86_64-apple-darwin",
        ("windows", _) => "x86_64-pc-windows-msvc",
        (_, "arm64") => "aarch64-unknown-linux-gnu",
        _ => "x86_64-unknown-linux-gnu",
    };
    let temurin_plat = match (os, arch) {
        ("macos", "arm64") => ("aarch64/mac", "tar.gz"),
        ("macos", _) => ("x64/mac", "tar.gz"),
        ("windows", _) => ("x64/windows", "zip"),
        (_, "arm64") => ("aarch64/linux", "tar.gz"),
        _ => ("x64/linux", "tar.gz"),
    };
    let etcd_plat = match (os, arch) {
        ("macos", "arm64") => ("darwin-arm64", "zip"),
        ("macos", _) => ("darwin-amd64", "zip"),
        ("windows", _) => ("windows-amd64", "zip"),
        (_, "arm64") => ("linux-arm64", "tar.gz"),
        _ => ("linux-amd64", "tar.gz"),
    };

    vec![
        // ---- Runtimes (9 languages) ----
        CatalogItem {
            id: "node".into(),
            kind: "runtime".into(),
            category: "runtime".into(),
            name: "Node.js".into(),
            default_port: 0,
            default_ssl_port: 0,
            versions: vec![
                ver(
                    "22.14.0",
                    format!(
                        "https://nodejs.org/dist/v22.14.0/node-v22.14.0-{}.{}",
                        node_plat.0, node_plat.1
                    ),
                    node_plat.1,
                    "node@22",
                    "nodejs-lts",
                    "nodejs",
                ),
                ver(
                    "20.19.0",
                    format!(
                        "https://nodejs.org/dist/v20.19.0/node-v20.19.0-{}.{}",
                        node_plat.0, node_plat.1
                    ),
                    node_plat.1,
                    "node@20",
                    "nodejs-lts",
                    "nodejs",
                ),
                ver(
                    "18.20.8",
                    format!(
                        "https://nodejs.org/dist/v18.20.8/node-v18.20.8-{}.{}",
                        node_plat.0, node_plat.1
                    ),
                    node_plat.1,
                    "node@18",
                    "nodejs",
                    "nodejs",
                ),
            ],
        },
        CatalogItem {
            id: "php".into(),
            kind: "runtime".into(),
            category: "runtime".into(),
            name: "PHP (+ PHP-FPM)".into(),
            default_port: 9000,
            default_ssl_port: 0,
            versions: vec![
                ver("8.4", String::new(), "system-pkg", "php@8.4", "php", "php8.4-fpm"),
                ver("8.3", String::new(), "system-pkg", "php@8.3", "php", "php8.3-fpm"),
                ver("8.2", String::new(), "system-pkg", "php@8.2", "php", "php8.2-fpm"),
                ver("8.1", String::new(), "system-pkg", "php@8.1", "php", "php8.1-fpm"),
                ver("7.4", String::new(), "system-pkg", "shivammathur/php/php@7.4", "php", "php7.4-fpm"),
            ],
        },
        CatalogItem {
            id: "python".into(),
            kind: "runtime".into(),
            category: "runtime".into(),
            name: "Python".into(),
            default_port: 0,
            default_ssl_port: 0,
            versions: vec![
                ver("3.13", String::new(), "system-pkg", "python@3.13", "python", "python3"),
                ver("3.12", String::new(), "system-pkg", "python@3.12", "python", "python3"),
                ver("3.11", String::new(), "system-pkg", "python@3.11", "python", "python3"),
            ],
        },
        CatalogItem {
            id: "go".into(),
            kind: "runtime".into(),
            category: "runtime".into(),
            name: "Go".into(),
            default_port: 0,
            default_ssl_port: 0,
            versions: vec![
                ver(
                    "1.24.2",
                    format!("https://go.dev/dl/go1.24.2.{}.{}", go_plat.0, go_plat.1),
                    go_plat.1,
                    "go",
                    "go",
                    "golang-go",
                ),
                ver(
                    "1.23.8",
                    format!("https://go.dev/dl/go1.23.8.{}.{}", go_plat.0, go_plat.1),
                    go_plat.1,
                    "go@1.23",
                    "go",
                    "golang-go",
                ),
            ],
        },
        CatalogItem {
            id: "java".into(),
            kind: "runtime".into(),
            category: "runtime".into(),
            name: "Java (Eclipse Temurin JDK)".into(),
            default_port: 0,
            default_ssl_port: 0,
            versions: vec![
                ver(
                    "21",
                    format!(
                        "https://api.adoptium.net/v3/binary/latest/21/ga/{}/jdk/hotspot/normal/eclipse",
                        temurin_plat.0
                    ),
                    temurin_plat.1,
                    "openjdk@21",
                    "temurin21-jdk",
                    "openjdk-21-jdk",
                ),
                ver(
                    "17",
                    format!(
                        "https://api.adoptium.net/v3/binary/latest/17/ga/{}/jdk/hotspot/normal/eclipse",
                        temurin_plat.0
                    ),
                    temurin_plat.1,
                    "openjdk@17",
                    "temurin17-jdk",
                    "openjdk-17-jdk",
                ),
            ],
        },
        CatalogItem {
            id: "rust".into(),
            kind: "runtime".into(),
            category: "runtime".into(),
            name: "Rust (Toolchain)".into(),
            default_port: 0,
            default_ssl_port: 0,
            versions: vec![
                ver("stable", String::new(), "system-pkg", "rustup-init", "rustup", "rustc"),
                ver("1.95.0", String::new(), "system-pkg", "rustup-init", "rustup", "rustc"),
            ],
        },
        CatalogItem {
            id: "ruby".into(),
            kind: "runtime".into(),
            category: "runtime".into(),
            name: "Ruby".into(),
            default_port: 0,
            default_ssl_port: 0,
            versions: vec![
                ver("3.4", String::new(), "system-pkg", "ruby", "ruby", "ruby-full"),
                ver("3.3", String::new(), "system-pkg", "ruby@3.3", "ruby", "ruby-full"),
            ],
        },
        CatalogItem {
            id: "bun".into(),
            kind: "runtime".into(),
            category: "runtime".into(),
            name: "Bun".into(),
            default_port: 0,
            default_ssl_port: 0,
            versions: vec![ver(
                "1.2.10",
                format!(
                    "https://github.com/oven-sh/bun/releases/download/bun-v1.2.10/bun-{}.zip",
                    bun_plat.0
                ),
                "zip",
                "oven-sh/bun/bun",
                "bun",
                "bun",
            )],
        },
        CatalogItem {
            id: "deno".into(),
            kind: "runtime".into(),
            category: "runtime".into(),
            name: "Deno".into(),
            default_port: 0,
            default_ssl_port: 0,
            versions: vec![ver(
                "2.2.8",
                format!(
                    "https://github.com/denoland/deno/releases/download/v2.2.8/deno-{}.zip",
                    deno_plat
                ),
                "zip",
                "deno",
                "deno",
                "deno",
            )],
        },
        // ---- Native Services (15 services) ----
        CatalogItem {
            id: "nginx".into(),
            kind: "service".into(),
            category: "web".into(),
            name: "Nginx".into(),
            default_port: 8080,
            default_ssl_port: 8443,
            versions: vec![ver("1.27", String::new(), "system-pkg", "nginx", "nginx", "nginx")],
        },
        CatalogItem {
            id: "php-fpm".into(),
            kind: "service".into(),
            category: "web".into(),
            name: "PHP-FPM".into(),
            default_port: 9000,
            default_ssl_port: 0,
            versions: vec![
                ver("8.4", String::new(), "system-pkg", "php@8.4", "php", "php8.4-fpm"),
                ver("8.3", String::new(), "system-pkg", "php@8.3", "php", "php8.3-fpm"),
                ver("8.2", String::new(), "system-pkg", "php@8.2", "php", "php8.2-fpm"),
                ver("8.1", String::new(), "system-pkg", "php@8.1", "php", "php8.1-fpm"),
                ver("7.4", String::new(), "system-pkg", "shivammathur/php/php@7.4", "php", "php7.4-fpm"),
            ],
        },
        CatalogItem {
            id: "caddy".into(),
            kind: "service".into(),
            category: "web".into(),
            name: "Caddy".into(),
            default_port: 8081,
            default_ssl_port: 8444,
            versions: vec![ver(
                "2.9.1",
                format!(
                    "https://github.com/caddyserver/caddy/releases/download/v2.9.1/caddy_2.9.1_{}.{}",
                    caddy_plat.0, caddy_plat.1
                ),
                caddy_plat.1,
                "caddy",
                "caddy",
                "caddy",
            )],
        },
        CatalogItem {
            id: "apache".into(),
            kind: "service".into(),
            category: "web".into(),
            name: "Apache HTTP Server".into(),
            default_port: 8082,
            default_ssl_port: 8445,
            versions: vec![ver("2.4", String::new(), "system-pkg", "httpd", "apache", "apache2")],
        },
        CatalogItem {
            id: "tomcat".into(),
            kind: "service".into(),
            category: "web".into(),
            name: "Apache Tomcat".into(),
            default_port: 8085,
            default_ssl_port: 0,
            versions: vec![ver(
                "10.1.40",
                "https://dlcdn.apache.org/tomcat/tomcat-10/v10.1.40/bin/apache-tomcat-10.1.40.tar.gz".into(),
                "tar.gz",
                "tomcat",
                "tomcat",
                "tomcat10",
            )],
        },
        CatalogItem {
            id: "mysql".into(),
            kind: "service".into(),
            category: "database".into(),
            name: "MySQL".into(),
            default_port: 3306,
            default_ssl_port: 0,
            versions: vec![
                ver("8.4", String::new(), "system-pkg", "mysql@8.4", "mysql", "mysql-server"),
                ver("8.0", String::new(), "system-pkg", "mysql@8.0", "mysql", "mysql-server"),
            ],
        },
        CatalogItem {
            id: "mariadb".into(),
            kind: "service".into(),
            category: "database".into(),
            name: "MariaDB".into(),
            default_port: 3307,
            default_ssl_port: 0,
            versions: vec![ver("11.4", String::new(), "system-pkg", "mariadb", "mariadb", "mariadb-server")],
        },
        CatalogItem {
            id: "postgresql".into(),
            kind: "service".into(),
            category: "database".into(),
            name: "PostgreSQL".into(),
            default_port: 5432,
            default_ssl_port: 0,
            versions: vec![
                ver("17", String::new(), "system-pkg", "postgresql@17", "postgresql", "postgresql"),
                ver("16", String::new(), "system-pkg", "postgresql@16", "postgresql", "postgresql"),
            ],
        },
        CatalogItem {
            id: "mongodb".into(),
            kind: "service".into(),
            category: "database".into(),
            name: "MongoDB".into(),
            default_port: 27017,
            default_ssl_port: 0,
            versions: vec![ver("8.0", String::new(), "system-pkg", "mongodb-community", "mongodb", "mongodb")],
        },
        CatalogItem {
            id: "redis".into(),
            kind: "service".into(),
            category: "cache_mail".into(),
            name: "Redis / Valkey".into(),
            default_port: 6379,
            default_ssl_port: 0,
            versions: vec![ver("7.4", String::new(), "system-pkg", "redis", "redis", "redis-server")],
        },
        CatalogItem {
            id: "memcached".into(),
            kind: "service".into(),
            category: "cache_mail".into(),
            name: "Memcached".into(),
            default_port: 11211,
            default_ssl_port: 0,
            versions: vec![ver("1.6", String::new(), "system-pkg", "memcached", "memcached", "memcached")],
        },
        CatalogItem {
            id: "rabbitmq".into(),
            kind: "service".into(),
            category: "cache_mail".into(),
            name: "RabbitMQ".into(),
            default_port: 5672,
            default_ssl_port: 15672,
            versions: vec![ver("4.0", String::new(), "system-pkg", "rabbitmq", "rabbitmq", "rabbitmq-server")],
        },
        CatalogItem {
            id: "etcd".into(),
            kind: "service".into(),
            category: "cache_mail".into(),
            name: "etcd".into(),
            default_port: 2379,
            default_ssl_port: 0,
            versions: vec![ver(
                "3.5.21",
                format!(
                    "https://github.com/etcd-io/etcd/releases/download/v3.5.21/etcd-v3.5.21-{}.{}",
                    etcd_plat.0, etcd_plat.1
                ),
                etcd_plat.1,
                "etcd",
                "etcd",
                "etcd-server",
            )],
        },
        CatalogItem {
            id: "mailpit".into(),
            kind: "service".into(),
            category: "cache_mail".into(),
            name: "Mailpit (SMTP / Web UI)".into(),
            default_port: 1025,
            default_ssl_port: 8025,
            versions: vec![ver(
                "1.24.1",
                format!(
                    "https://github.com/axllent/mailpit/releases/download/v1.24.1/mailpit-{}.{}",
                    mailpit_plat.0, mailpit_plat.1
                ),
                mailpit_plat.1,
                "mailpit",
                "mailpit",
                "mailpit",
            )],
        },
        CatalogItem {
            id: "ollama".into(),
            kind: "service".into(),
            category: "ai_local".into(),
            name: "Ollama (Local LLM)".into(),
            default_port: 11434,
            default_ssl_port: 0,
            versions: vec![ver("latest", String::new(), "system-pkg", "ollama", "ollama", "ollama")],
        },
    ]
}

pub fn find_catalog_item(id: &str) -> Option<CatalogItem> {
    full_catalog().into_iter().find(|item| item.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_contains_all_9_runtimes_and_15_services() {
        let items = full_catalog();
        let runtimes = items.iter().filter(|i| i.kind == "runtime").count();
        let services = items.iter().filter(|i| i.kind == "service").count();
        assert_eq!(runtimes, 9);
        assert_eq!(services, 15);
    }
}
