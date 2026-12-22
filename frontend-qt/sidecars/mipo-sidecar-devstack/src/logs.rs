//! Isolated config file manager (with `.bak` snapshots & reset) and log file tailer.
//! All reads and writes are canonically confined to `app_data/mipo.devstack/` (SEC-005).

use crate::platform::validate_safe_subpath;
use crate::state::WorkspacePaths;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManagedFileEntry {
    pub id: String,
    pub label: String,
    pub kind: String, // "config" | "log"
    pub service_or_site: String,
    pub path: String,
    pub size_bytes: u64,
    pub has_backup: bool,
}

fn collect_files_recursive(dir: &Path, exts: &[&str], out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_files_recursive(&p, exts, out);
        } else if p.is_file() {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if !name.ends_with(".bak")
                && (exts.is_empty() || exts.iter().any(|e| name.ends_with(e)))
            {
                out.push(p);
            }
        }
    }
}

pub fn list_config_files(ws: &WorkspacePaths) -> Vec<ManagedFileEntry> {
    let mut raw = Vec::new();
    collect_files_recursive(
        &ws.services_dir,
        &[".conf", ".ini", ".cnf", "Caddyfile", ".yaml", ".json", ".properties", ".xml"],
        &mut raw,
    );
    collect_files_recursive(&ws.sites_dir, &[".conf", ".caddy"], &mut raw);
    raw.sort();
    raw.into_iter()
        .map(|p| to_file_entry(ws, &p, "config"))
        .collect()
}

pub fn list_log_files(ws: &WorkspacePaths) -> Vec<ManagedFileEntry> {
    let mut raw = Vec::new();
    collect_files_recursive(&ws.logs_dir, &[".log", ".txt"], &mut raw);
    collect_files_recursive(&ws.services_dir, &[".log"], &mut raw);
    raw.sort();
    raw.into_iter()
        .map(|p| to_file_entry(ws, &p, "log"))
        .collect()
}

fn to_file_entry(ws: &WorkspacePaths, path: &Path, kind: &str) -> ManagedFileEntry {
    let rel = path
        .strip_prefix(&ws.root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/");
    let size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let label = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(&rel)
        .to_string();
    let service_or_site = rel.split('/').nth(1).unwrap_or("devstack").to_string();
    let bak = path.with_extension(format!(
        "{}.bak",
        path.extension().and_then(|e| e.to_str()).unwrap_or("cfg")
    ));
    ManagedFileEntry {
        id: rel.clone(),
        label,
        kind: kind.to_string(),
        service_or_site,
        path: rel,
        size_bytes: size,
        has_backup: bak.is_file(),
    }
}

pub fn resolve_confined_file(ws: &WorkspacePaths, rel_or_abs: &str) -> Result<PathBuf, String> {
    let cand = Path::new(rel_or_abs.trim());
    let joined = if cand.is_absolute() {
        cand.to_path_buf()
    } else {
        ws.root.join(cand)
    };
    validate_safe_subpath(&ws.root, &joined)
}

pub fn read_config_file(ws: &WorkspacePaths, rel_path: &str) -> Result<String, String> {
    let target = resolve_confined_file(ws, rel_path)?;
    if !target.is_file() {
        return Err(format!("Config file not found: {rel_path}"));
    }
    fs::read_to_string(&target).map_err(|e| e.to_string())
}

pub fn write_config_file(
    ws: &WorkspacePaths,
    rel_path: &str,
    content: &str,
) -> Result<(), String> {
    let target = resolve_confined_file(ws, rel_path)?;
    if let Ok(existing) = fs::read_to_string(&target) {
        let default_bak = target.with_extension(format!(
            "{}.default.bak",
            target.extension().and_then(|e| e.to_str()).unwrap_or("cfg")
        ));
        if !default_bak.is_file() {
            let _ = fs::write(&default_bak, &existing);
        }
        let latest_bak = target.with_extension(format!(
            "{}.bak",
            target.extension().and_then(|e| e.to_str()).unwrap_or("cfg")
        ));
        let _ = fs::write(&latest_bak, &existing);
    }
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(&target, content).map_err(|e| e.to_string())
}

pub fn reset_config_file(ws: &WorkspacePaths, rel_path: &str) -> Result<String, String> {
    let target = resolve_confined_file(ws, rel_path)?;
    let default_bak = target.with_extension(format!(
        "{}.default.bak",
        target.extension().and_then(|e| e.to_str()).unwrap_or("cfg")
    ));
    let latest_bak = target.with_extension(format!(
        "{}.bak",
        target.extension().and_then(|e| e.to_str()).unwrap_or("cfg")
    ));
    let src = if default_bak.is_file() {
        default_bak
    } else if latest_bak.is_file() {
        latest_bak
    } else {
        return Err("No backup snapshot available for this config file".into());
    };
    let restored = fs::read_to_string(&src).map_err(|e| e.to_string())?;
    fs::write(&target, &restored).map_err(|e| e.to_string())?;
    Ok(restored)
}

pub fn tail_log_file(
    ws: &WorkspacePaths,
    rel_path: &str,
    max_lines: usize,
    filter: &str,
) -> Result<Vec<String>, String> {
    let target = resolve_confined_file(ws, rel_path)?;
    if !target.is_file() {
        return Ok(Vec::new());
    }
    let raw = fs::read_to_string(&target).map_err(|e| e.to_string())?;
    let kw = filter.trim().to_ascii_lowercase();
    let mut lines: Vec<String> = raw
        .lines()
        .filter(|l| kw.is_empty() || l.to_ascii_lowercase().contains(&kw))
        .map(str::to_string)
        .collect();
    let limit = max_lines.clamp(1, 2000);
    if lines.len() > limit {
        lines = lines.split_off(lines.len() - limit);
    }
    Ok(lines)
}

pub fn clear_log_file(ws: &WorkspacePaths, rel_path: &str) -> Result<(), String> {
    let target = resolve_confined_file(ws, rel_path)?;
    if target.is_file() {
        fs::write(&target, "").map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_backup_restore_and_traversal_guard_work() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = WorkspacePaths::from_root(tmp.path().to_path_buf());
        let cfg = ws.services_dir.join("nginx/1.27/conf/nginx.conf");
        fs::create_dir_all(cfg.parent().unwrap()).unwrap();
        fs::write(&cfg, "worker_processes 1;\n").unwrap();

        write_config_file(&ws, "services/nginx/1.27/conf/nginx.conf", "worker_processes 4;\n")
            .unwrap();
        assert_eq!(
            read_config_file(&ws, "services/nginx/1.27/conf/nginx.conf").unwrap(),
            "worker_processes 4;\n"
        );
        let restored = reset_config_file(&ws, "services/nginx/1.27/conf/nginx.conf").unwrap();
        assert_eq!(restored, "worker_processes 1;\n");

        // Escape attempts must fail
        assert!(read_config_file(&ws, "../../etc/passwd").is_err());
        assert!(write_config_file(&ws, "../outside.conf", "x").is_err());
    }
}
