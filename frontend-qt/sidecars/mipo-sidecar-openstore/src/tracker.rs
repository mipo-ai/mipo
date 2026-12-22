//! Installed app tracking, batch update checking, integrity drift guard,
//! and Obtainium-compatible JSON import/export.

use crate::forges::{fetch_releases_cached, validate_repo_slug};
use crate::matcher::current_platform_key;
use crate::state::{OpenStoreState, StorePaths, TrackedApp};
use mipo_sidecar_rpc::now_ms;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ObtainiumEntry {
    id: String,
    url: String,
    name: String,
    #[serde(default)]
    installed_version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ObtainiumExport {
    apps: Vec<ObtainiumEntry>,
}

pub fn normalize_tag_version(raw: &str) -> Vec<u64> {
    raw.trim()
        .trim_start_matches('v')
        .trim_start_matches('V')
        .split(|c: char| c == '.' || c == '-' || c == '_')
        .filter_map(|p| p.parse::<u64>().ok())
        .collect()
}

pub fn is_newer_version(installed: &str, latest: &str) -> bool {
    let i_clean = installed.trim().trim_start_matches('v');
    let l_clean = latest.trim().trim_start_matches('v');
    if l_clean.is_empty() || i_clean == l_clean {
        return false;
    }
    if i_clean.is_empty() {
        return true;
    }
    let a = normalize_tag_version(i_clean);
    let b = normalize_tag_version(l_clean);
    if a.is_empty() || b.is_empty() {
        return i_clean != l_clean;
    }
    let max_len = a.len().max(b.len());
    for idx in 0..max_len {
        let av = *a.get(idx).unwrap_or(&0);
        let bv = *b.get(idx).unwrap_or(&0);
        if bv != av {
            return bv > av;
        }
    }
    false
}

pub fn upsert_tracked_app(state: &mut OpenStoreState, app: TrackedApp) {
    if let Some(pos) = state
        .tracked_apps
        .iter()
        .position(|t| t.id == app.id || (t.forge == app.forge && t.repo_slug.eq_ignore_ascii_case(&app.repo_slug)))
    {
        state.tracked_apps[pos] = app;
    } else {
        state.tracked_apps.push(app);
    }
}

pub fn check_all_updates(
    paths: &StorePaths,
    state: &mut OpenStoreState,
    force_refresh: bool,
) -> Result<Value, String> {
    let plat = if state.platform_override.is_empty() {
        current_platform_key().to_string()
    } else {
        state.platform_override.clone()
    };
    let mut updated_count = 0usize;
    let mut errors = Vec::new();
    let now = now_ms();
    let forges_snapshot = state.forges.clone();

    for app in &mut state.tracked_apps {
        let token = forges_snapshot
            .iter()
            .find(|f| f.kind == app.forge && f.base_url.eq_ignore_ascii_case(&app.forge_base_url))
            .or_else(|| forges_snapshot.iter().find(|f| f.kind == app.forge))
            .map(|f| f.api_token.as_str())
            .unwrap_or("");
        match fetch_releases_cached(
            Some(paths),
            &app.forge,
            &app.forge_base_url,
            &app.repo_slug,
            &plat,
            state.include_prereleases,
            state.mirror.use_system_proxy,
            token,
            force_refresh,
        ) {
            Ok((rels, _cached)) => {
                if let Some(latest) = rels.first() {
                    app.latest_version = latest.tag_name.clone();
                    app.has_update = is_newer_version(&app.installed_version, &latest.tag_name);
                    if app.has_update {
                        updated_count += 1;
                    }
                    app.integrity_warning.clear();
                }
                app.last_checked_ms = now;
            }
            Err(err) => {
                errors.push(format!("{}: {err}", app.repo_slug));
            }
        }
    }
    paths.save_state(state)?;
    Ok(json!({
        "ok": true,
        "updatesAvailable": updated_count,
        "tracked": state.tracked_apps,
        "errors": errors,
    }))
}

pub fn export_obtainium_json(state: &OpenStoreState, dest_file: Option<&Path>) -> Result<Value, String> {
    let apps: Vec<ObtainiumEntry> = state
        .tracked_apps
        .iter()
        .map(|t| {
            let host = match t.forge.as_str() {
                "codeberg" => "https://codeberg.org",
                "gitee" => "https://gitee.com",
                _ => "https://github.com",
            };
            ObtainiumEntry {
                id: t.id.clone(),
                url: format!("{host}/{}", t.repo_slug),
                name: t.name.clone(),
                installed_version: t.installed_version.clone(),
            }
        })
        .collect();
    let payload = serde_json::to_value(ObtainiumExport { apps }).map_err(|e| e.to_string())?;
    if let Some(path) = dest_file {
        let pretty = serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?;
        fs::write(path, pretty).map_err(|e| e.to_string())?;
    }
    Ok(payload)
}

pub fn import_obtainium_json(state: &mut OpenStoreState, raw_json: &str) -> Result<usize, String> {
    let val: Value = serde_json::from_str(raw_json).map_err(|e| format!("Invalid JSON: {e}"))?;
    let arr = val
        .get("apps")
        .and_then(Value::as_array)
        .or_else(|| val.as_array())
        .ok_or_else(|| "Expected `{ \"apps\": [...] }` array".to_string())?;

    let mut imported = 0usize;
    for item in arr {
        let url = item.get("url").and_then(Value::as_str).unwrap_or("").trim();
        let (forge, base, slug_raw) = if url.contains("codeberg.org/") {
            ("codeberg", "https://codeberg.org/api/v1", url.split("codeberg.org/").nth(1).unwrap_or(""))
        } else if url.contains("gitee.com/") {
            ("gitee", "https://gitee.com/api/v5", url.split("gitee.com/").nth(1).unwrap_or(""))
        } else {
            ("github", "https://api.github.com", url.split("github.com/").nth(1).unwrap_or(url))
        };
        let Ok(slug) = validate_repo_slug(slug_raw) else {
            continue;
        };
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&slug)
            .to_string();
        let installed = item
            .get("installedVersion")
            .or_else(|| item.get("installed_version"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();

        upsert_tracked_app(
            state,
            TrackedApp {
                id: format!("{forge}:{slug}"),
                forge: forge.into(),
                forge_base_url: base.into(),
                repo_slug: slug,
                name,
                category: String::new(),
                installed_version: installed,
                latest_version: String::new(),
                has_update: false,
                installed_asset_name: String::new(),
                installed_sha256: String::new(),
                install_path: String::new(),
                last_checked_ms: 0,
                integrity_warning: String::new(),
            },
        );
        imported += 1;
    }
    Ok(imported)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_and_obtainium_roundtrip_work() {
        assert!(is_newer_version("1.2.0", "v1.3.0"));
        assert!(!is_newer_version("v2.0.0", "v1.9.9"));
        assert!(!is_newer_version("v1.5.0", "1.5.0"));

        let mut st = OpenStoreState::default();
        let raw = r#"{"apps":[{"id":"a1","url":"https://github.com/localsend/localsend","name":"LocalSend","installedVersion":"1.15.0"}]}"#;
        let count = import_obtainium_json(&mut st, raw).unwrap();
        assert_eq!(count, 1);
        let exported = export_obtainium_json(&st, None).unwrap();
        assert_eq!(exported["apps"][0]["name"], json!("LocalSend"));
        assert_eq!(exported["apps"][0]["url"], json!("https://github.com/localsend/localsend"));
    }
}
