//! Project Startup Groups (Stacks): binds project path + runtime versions + dependent services + sites,
//! starting dependencies in topological order (`databases/caches -> php-fpm -> web -> dns -> hosts`).

use crate::dns::LocalDnsServer;
use crate::hosts::{apply_hosts, system_hosts_path};
use crate::runtimes::write_project_runtime;
use crate::services::{start_service, stop_service};
use crate::state::{DevStackState, StackConfig, StackServiceItem, WorkspacePaths};
use mipo_sidecar_rpc::RpcContext;
use serde_json::{Value, json};
use std::path::Path;

pub fn service_start_tier(service_id: &str) -> u8 {
    match service_id {
        "mysql" | "mariadb" | "postgresql" | "mongodb" | "redis" | "memcached" | "rabbitmq"
        | "etcd" | "mailpit" | "ollama" => 1,
        "php-fpm" => 2,
        "nginx" | "caddy" | "apache" | "tomcat" => 3,
        _ => 4,
    }
}

pub fn sort_stack_services_start_order(services: &[StackServiceItem]) -> Vec<StackServiceItem> {
    let mut ordered = services.to_vec();
    ordered.sort_by_key(|s| (service_start_tier(&s.service_id), s.service_id.clone()));
    ordered
}

pub fn start_stack(
    ctx: &RpcContext,
    ws: &WorkspacePaths,
    state: &mut DevStackState,
    dns: &LocalDnsServer,
    stack_id: &str,
) -> Result<Value, String> {
    let stack: StackConfig = state
        .stacks
        .iter()
        .find(|s| s.id == stack_id)
        .cloned()
        .ok_or_else(|| format!("Stack `{stack_id}` not found"))?;

    let ordered = sort_stack_services_start_order(&stack.services);
    let total = ordered.len().max(1);
    let mut started = Vec::new();

    // Sync project runtime pins if project directory exists
    if !stack.project_dir.trim().is_empty() && Path::new(&stack.project_dir).is_dir() {
        for (lang, ver) in &stack.runtimes {
            let _ = write_project_runtime(Path::new(&stack.project_dir), lang, ver, Some(&stack.id));
        }
    }

    for (idx, item) in ordered.iter().enumerate() {
        let pct = ((idx + 1) * 85) / total;
        ctx.notify(
            "task.progress",
            json!({
                "taskId": format!("stack-start-{}", stack.id),
                "percent": pct,
                "message": format!("Starting {} ({})...", item.service_id, stack.name),
            }),
        );
        start_service(ctx, ws, state, &item.service_id, &item.version)?;
        started.push(item.service_id.clone());
    }

    if stack.enable_dns && !dns.is_running() {
        let domains: Vec<String> = state
            .sites
            .iter()
            .filter(|s| s.enabled)
            .map(|s| s.domain.clone())
            .collect();
        let _ = dns.start(state.dns_config.clone(), domains);
    }

    if stack.sync_hosts {
        let domains: Vec<String> = state
            .sites
            .iter()
            .filter(|s| s.enabled && s.sync_hosts)
            .map(|s| s.domain.clone())
            .collect();
        if !domains.is_empty() {
            let _ = apply_hosts(ws, &system_hosts_path(), &state.hosts_groups, &domains);
        }
    }

    ctx.notify(
        "task.progress",
        json!({
            "taskId": format!("stack-start-{}", stack.id),
            "percent": 100,
            "message": format!("Stack `{}` started", stack.name),
        }),
    );

    Ok(json!({
        "ok": true,
        "stackId": stack.id,
        "startedServices": started,
    }))
}

pub fn stop_stack(
    ctx: &RpcContext,
    ws: &WorkspacePaths,
    state: &mut DevStackState,
    stack_id: &str,
) -> Result<Value, String> {
    let stack: StackConfig = state
        .stacks
        .iter()
        .find(|s| s.id == stack_id)
        .cloned()
        .ok_or_else(|| format!("Stack `{stack_id}` not found"))?;

    let mut ordered = sort_stack_services_start_order(&stack.services);
    ordered.reverse();
    let mut stopped = Vec::new();
    for item in ordered {
        stop_service(ctx, ws, state, &item.service_id)?;
        stopped.push(item.service_id);
    }

    Ok(json!({
        "ok": true,
        "stackId": stack.id,
        "stoppedServices": stopped,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stack_services_sort_databases_before_web_servers() {
        let input = vec![
            StackServiceItem { service_id: "nginx".into(), version: "1.27".into() },
            StackServiceItem { service_id: "redis".into(), version: "7.4".into() },
            StackServiceItem { service_id: "php-fpm".into(), version: "8.3".into() },
            StackServiceItem { service_id: "mysql".into(), version: "8.4".into() },
        ];
        let ordered = sort_stack_services_start_order(&input);
        let ids: Vec<String> = ordered.into_iter().map(|s| s.service_id).collect();
        assert_eq!(ids, vec!["mysql", "redis", "php-fpm", "nginx"]);
    }
}
