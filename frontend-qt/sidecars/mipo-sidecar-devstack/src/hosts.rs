//! Safe system `hosts` file manager using strict `# >>> MIPO DEVSTACK MANAGED >>>` markers.
//! Always preserves external user entries and saves timestamped backups before writing.

use crate::platform::apply_privileged_file_copy;
use crate::sites::is_valid_domain;
use crate::state::{HostsEntry, HostsGroup, WorkspacePaths};
use serde::{Deserialize, Serialize};
use std::fs;
use std::net::IpAddr;
use std::path::{Path, PathBuf};

pub const BLOCK_START: &str = "# >>> MIPO DEVSTACK MANAGED >>>";
pub const BLOCK_END: &str = "# <<< MIPO DEVSTACK MANAGED <<<";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostsState {
    pub hosts_path: String,
    pub writable_direct: bool,
    pub managed_lines: Vec<String>,
    pub external_preview: Vec<String>,
    pub groups: Vec<HostsGroup>,
}

pub fn system_hosts_path() -> PathBuf {
    #[cfg(windows)]
    {
        PathBuf::from(r"C:\Windows\System32\drivers\etc\hosts")
    }
    #[cfg(not(windows))]
    {
        PathBuf::from("/etc/hosts")
    }
}

pub fn validate_ip(ip: &str) -> Result<String, String> {
    let trimmed = ip.trim();
    trimmed
        .parse::<IpAddr>()
        .map(|parsed| parsed.to_string())
        .map_err(|_| format!("Invalid IP address: `{trimmed}`"))
}

pub fn render_managed_hosts_content(
    existing_raw: &str,
    groups: &[HostsGroup],
    site_domains: &[String],
) -> Result<String, String> {
    let line_ending = if existing_raw.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };

    let stripped = strip_managed_block(existing_raw);
    let mut managed = Vec::new();
    managed.push(BLOCK_START.to_string());

    let mut seen = std::collections::BTreeSet::new();
    for dom in site_domains {
        let d = dom.trim().to_ascii_lowercase();
        if !d.is_empty() && is_valid_domain(&d) && seen.insert(("127.0.0.1".to_string(), d.clone()))
        {
            managed.push(format!("127.0.0.1\t{d}\t# MIPO DevStack Site"));
        }
    }

    for group in groups {
        if !group.enabled {
            continue;
        }
        for entry in &group.entries {
            if !entry.enabled {
                continue;
            }
            let ip = validate_ip(&entry.ip)?;
            let dom = entry.domain.trim().to_ascii_lowercase();
            if !is_valid_domain(&dom) {
                return Err(format!("Invalid domain in hosts group: `{}`", entry.domain));
            }
            if seen.insert((ip.clone(), dom.clone())) {
                let cmt = entry.comment.trim().replace(['\r', '\n'], " ");
                if cmt.is_empty() {
                    managed.push(format!("{ip}\t{dom}\t# {}", group.name.replace(['\r', '\n'], " ")));
                } else {
                    managed.push(format!("{ip}\t{dom}\t# {cmt}"));
                }
            }
        }
    }
    managed.push(BLOCK_END.to_string());

    let mut out = stripped.trim_end_matches(['\r', '\n']).to_string();
    if !out.is_empty() {
        out.push_str(line_ending);
        out.push_str(line_ending);
    }
    out.push_str(&managed.join(line_ending));
    out.push_str(line_ending);
    Ok(out)
}

pub fn strip_managed_block(raw: &str) -> String {
    let mut kept = Vec::new();
    let mut inside = false;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed == BLOCK_START {
            inside = true;
            continue;
        }
        if trimmed == BLOCK_END {
            inside = false;
            continue;
        }
        if !inside {
            kept.push(line);
        }
    }
    kept.join("\n")
}

pub fn extract_managed_lines(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut inside = false;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed == BLOCK_START {
            inside = true;
            continue;
        }
        if trimmed == BLOCK_END {
            inside = false;
            continue;
        }
        if inside && !trimmed.is_empty() {
            out.push(trimmed.to_string());
        }
    }
    out
}

pub fn get_hosts_state(hosts_file: &Path, groups: &[HostsGroup]) -> HostsState {
    let raw = fs::read_to_string(hosts_file).unwrap_or_default();
    let managed_lines = extract_managed_lines(&raw);
    let external_preview: Vec<String> = strip_managed_block(&raw)
        .lines()
        .map(str::to_string)
        .collect();
    let writable_direct = fs::OpenOptions::new().write(true).open(hosts_file).is_ok();
    HostsState {
        hosts_path: hosts_file.to_string_lossy().into_owned(),
        writable_direct,
        managed_lines,
        external_preview,
        groups: groups.to_vec(),
    }
}

pub fn preview_hosts_diff(
    hosts_file: &Path,
    groups: &[HostsGroup],
    site_domains: &[String],
) -> Result<(Vec<String>, String), String> {
    let existing = fs::read_to_string(hosts_file).unwrap_or_default();
    let current_managed = extract_managed_lines(&existing);
    let next_full = render_managed_hosts_content(&existing, groups, site_domains)?;
    let next_managed = extract_managed_lines(&next_full);
    let mut diff = Vec::new();
    for old in &current_managed {
        if !next_managed.contains(old) {
            diff.push(format!("- {old}"));
        }
    }
    for new in &next_managed {
        if !current_managed.contains(new) {
            diff.push(format!("+ {new}"));
        }
    }
    if diff.is_empty() {
        diff.push("= No changes inside managed MIPO DevStack block".into());
    }
    Ok((diff, next_full))
}

pub fn apply_hosts(
    ws: &WorkspacePaths,
    hosts_file: &Path,
    groups: &[HostsGroup],
    site_domains: &[String],
) -> Result<Vec<String>, String> {
    let existing = fs::read_to_string(hosts_file).unwrap_or_default();
    let (_, next_full) = preview_hosts_diff(hosts_file, groups, site_domains)?;

    let backup_path = ws.backups_dir.join(format!(
        "hosts.{}.bak",
        mipo_sidecar_rpc::now_ms()
    ));
    let _ = fs::write(&backup_path, &existing);

    let staged = tempfile::NamedTempFile::new_in(&ws.backups_dir).map_err(|e| e.to_string())?;
    fs::write(staged.path(), &next_full).map_err(|e| e.to_string())?;

    if hosts_file == system_hosts_path() {
        apply_privileged_file_copy(staged.path(), hosts_file)?;
    } else {
        fs::copy(staged.path(), hosts_file).map_err(|e| e.to_string())?;
    }

    Ok(extract_managed_lines(&next_full))
}

#[allow(dead_code)]
pub fn default_hosts_group(domain: &str) -> HostsGroup {
    HostsGroup {
        id: "default-local".into(),
        name: "Local Dev".into(),
        enabled: true,
        entries: vec![HostsEntry {
            ip: "127.0.0.1".into(),
            domain: domain.to_string(),
            enabled: true,
            comment: "MIPO DevStack".into(),
        }],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn managed_hosts_upsert_preserves_external_entries_and_is_idempotent() {
        let initial = "127.0.0.1 localhost\n::1 localhost\n10.0.0.5 custom.internal\n";
        let groups = vec![HostsGroup {
            id: "g1".into(),
            name: "Project A".into(),
            enabled: true,
            entries: vec![HostsEntry {
                ip: "127.0.0.1".into(),
                domain: "api.myapp.test".into(),
                enabled: true,
                comment: "Backend".into(),
            }],
        }];
        let first = render_managed_hosts_content(
            initial,
            &groups,
            &["web.myapp.test".to_string()],
        )
        .unwrap();
        assert!(first.contains("10.0.0.5 custom.internal"));
        assert!(first.contains("127.0.0.1\tweb.myapp.test"));
        assert!(first.contains("127.0.0.1\tapi.myapp.test"));

        let second = render_managed_hosts_content(
            &first,
            &groups,
            &["web.myapp.test".to_string()],
        )
        .unwrap();
        assert_eq!(first, second);
        assert_eq!(first.matches(BLOCK_START).count(), 1);
    }

    #[test]
    fn apply_hosts_updates_mock_file_and_creates_backup() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = WorkspacePaths::from_root(tmp.path().to_path_buf());
        let hosts_file = tmp.path().join("hosts");
        fs::write(&hosts_file, "127.0.0.1 localhost\n").unwrap();

        let applied = apply_hosts(&ws, &hosts_file, &[], &["shop.test".to_string()]).unwrap();
        assert_eq!(applied.len(), 1);
        let updated = fs::read_to_string(&hosts_file).unwrap();
        assert!(updated.contains("127.0.0.1 localhost"));
        assert!(updated.contains("shop.test"));
        assert!(fs::read_dir(&ws.backups_dir).unwrap().next().is_some());
    }
}
