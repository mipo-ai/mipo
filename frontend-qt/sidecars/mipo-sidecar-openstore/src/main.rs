//! MIPO OpenStore (`mipo.openstore`) MAPS v4 native Rust sidecar.
//!
//! Cross-platform multi-forge open-source release store:
//! - Discovers installable software across GitHub, Codeberg, Forgejo/Gitea, and Gitee
//! - Smart OS & architecture binary matching + source-only noise filtering
//! - Mirror/proxy acceleration + mandatory SHA-256 verification
//! - Tracked installed software, update checking, and Obtainium-compatible JSON import/export

mod catalog;
mod forges;
mod installer;
mod matcher;
mod state;
mod tracker;

use catalog::filter_curated_catalog;
use forges::{fetch_releases_cached, parse_repo_input, search_repositories, validate_repo_slug};
use installer::{download_and_install_asset, launch_path};
use matcher::current_platform_key;
use mipo_sidecar_rpc::{
    RpcContext, RpcErr, SidecarHandler, app_data_dir, normalize_local_path, now_ms, serve_stdio,
};
use serde_json::{Value, json};
use state::{
    DownloadRecord, ForgeEndpoint, MirrorConfig, OpenStoreState, StorePaths, TrackedApp,
};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tracker::{check_all_updates, export_obtainium_json, import_obtainium_json, upsert_tracked_app};

struct OpenStoreCore {
    paths: StorePaths,
    state: Mutex<OpenStoreState>,
}

impl OpenStoreCore {
    fn new(root: PathBuf) -> Self {
        let paths = StorePaths::from_root(root);
        let st = paths.load_state();
        Self {
            paths,
            state: Mutex::new(st),
        }
    }

    fn effective_platform(&self, st: &OpenStoreState) -> String {
        if st.platform_override.trim().is_empty() {
            current_platform_key().to_string()
        } else {
            st.platform_override.trim().to_string()
        }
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

impl SidecarHandler for OpenStoreCore {
    fn handle(&self, ctx: &RpcContext, method: &str, params: Value) -> Result<Value, RpcErr> {
        match method {
            "getState" | "openstore.status" => {
                let st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                let plat = self.effective_platform(&st);
                let curated = filter_curated_catalog("all", "", &plat);
                let safe_forges: Vec<Value> = st.forges.iter().map(ForgeEndpoint::sanitized_view).collect();
                Ok(json!({
                    "ok": true,
                    "platform": plat,
                    "detectedPlatform": current_platform_key(),
                    "downloadsDir": self.paths.downloads_dir.to_string_lossy(),
                    "curated": curated,
                    "forges": safe_forges,
                    "tracked": st.tracked_apps,
                    "history": st.download_history,
                    "settings": {
                        "mirror": st.mirror,
                        "platformOverride": st.platform_override,
                        "includePrereleases": st.include_prereleases,
                        "requireSha256": st.require_sha256_when_available,
                    }
                }))
            }

            "searchApps" | "openstore.search" => {
                let query = str_param(&params, "query");
                let category = str_param(&params, "category");
                let forge_filter = str_param(&params, "forge");
                let live_remote = bool_param(&params, "live", false);

                let st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                let plat = {
                    let p = str_param(&params, "platform");
                    if p.is_empty() {
                        self.effective_platform(&st)
                    } else {
                        p
                    }
                };

                let curated = filter_curated_catalog(&category, &query, &plat);
                let mut remote_results = Vec::new();
                let mut remote_errors = Vec::new();

                if live_remote && !query.is_empty() {
                    for ep in &st.forges {
                        if !ep.enabled {
                            continue;
                        }
                        if !forge_filter.is_empty() && forge_filter != "all" && ep.kind != forge_filter {
                            continue;
                        }
                        match search_repositories(ep, &query, st.mirror.use_system_proxy) {
                            Ok(mut items) => remote_results.append(&mut items),
                            Err(err) => remote_errors.push(format!("{}: {err}", ep.name)),
                        }
                    }
                }

                Ok(json!({
                    "ok": true,
                    "platform": plat,
                    "curated": curated,
                    "remote": remote_results,
                    "remoteErrors": remote_errors,
                }))
            }

            "parseRepoInput" => {
                let input = str_param(&params, "input");
                let st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                let parsed = parse_repo_input(&input, &st.forges)
                    .map_err(|e| RpcErr::new("INVALID_REPO", e))?;
                Ok(json!({
                    "ok": true,
                    "forge": parsed.forge,
                    "forgeBaseUrl": parsed.forge_base_url,
                    "repoSlug": parsed.repo_slug,
                }))
            }

            "fetchReleases" | "openstore.get_releases" => {
                let raw_repo = str_param(&params, "repoSlug");
                let force_refresh = bool_param(&params, "forceRefresh", false);
                let st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                let parsed_opt = if raw_repo.contains("://") {
                    parse_repo_input(&raw_repo, &st.forges).ok()
                } else {
                    None
                };
                let repo_slug = parsed_opt
                    .as_ref()
                    .map(|p| p.repo_slug.clone())
                    .unwrap_or(raw_repo);
                let forge = {
                    let f = str_param(&params, "forge");
                    if !f.is_empty() {
                        f
                    } else if let Some(ref p) = parsed_opt {
                        p.forge.clone()
                    } else {
                        "github".into()
                    }
                };
                let base_url = {
                    let b = str_param(&params, "forgeBaseUrl");
                    if !b.is_empty() {
                        b
                    } else if let Some(ref p) = parsed_opt {
                        p.forge_base_url.clone()
                    } else {
                        st.forges
                            .iter()
                            .find(|ep| ep.kind == forge)
                            .map(|ep| ep.base_url.clone())
                            .unwrap_or_else(|| "https://api.github.com".into())
                    }
                };
                let token = st
                    .forges
                    .iter()
                    .find(|ep| ep.kind == forge && ep.base_url.eq_ignore_ascii_case(&base_url))
                    .or_else(|| st.forges.iter().find(|ep| ep.kind == forge))
                    .map(|ep| ep.api_token.clone())
                    .unwrap_or_default();
                let plat = {
                    let p = str_param(&params, "platform");
                    if p.is_empty() {
                        self.effective_platform(&st)
                    } else {
                        p
                    }
                };
                let (releases, from_cache) = fetch_releases_cached(
                    Some(&self.paths),
                    &forge,
                    &base_url,
                    &repo_slug,
                    &plat,
                    st.include_prereleases,
                    st.mirror.use_system_proxy,
                    &token,
                    force_refresh,
                )
                .map_err(|e| RpcErr::new("RELEASE_FETCH_FAILED", e))?;

                Ok(json!({
                    "ok": true,
                    "repoSlug": repo_slug,
                    "forge": forge,
                    "forgeBaseUrl": base_url,
                    "platform": plat,
                    "fromCache": from_cache,
                    "releases": releases,
                }))
            }

            "installAsset" | "openstore.install_release" => {
                let repo_slug = validate_repo_slug(&str_param(&params, "repoSlug"))
                    .map_err(|e| RpcErr::new("INVALID_REPO", e))?;
                let version = str_param(&params, "version");
                let asset_name = str_param(&params, "assetName");
                let download_url = str_param(&params, "downloadUrl");
                let expected_sha = str_param(&params, "expectedSha256");
                let forge = {
                    let f = str_param(&params, "forge");
                    if f.is_empty() { "github".into() } else { f }
                };
                let forge_base = {
                    let b = str_param(&params, "forgeBaseUrl");
                    if b.is_empty() { "https://api.github.com".into() } else { b }
                };
                let app_name = {
                    let n = str_param(&params, "name");
                    if n.is_empty() { repo_slug.clone() } else { n }
                };
                let auto_launch = bool_param(&params, "autoLaunch", true);

                let mirror = self
                    .state
                    .lock()
                    .map(|s| s.mirror.clone())
                    .unwrap_or_default();

                let res = download_and_install_asset(
                    ctx,
                    &self.paths,
                    &repo_slug,
                    &version,
                    &asset_name,
                    &download_url,
                    &expected_sha,
                    &mirror,
                    auto_launch,
                )
                .map_err(|e| RpcErr::new("INSTALL_FAILED", e))?;

                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                upsert_tracked_app(
                    &mut st,
                    TrackedApp {
                        id: format!("{forge}:{repo_slug}"),
                        forge,
                        forge_base_url: forge_base,
                        repo_slug: repo_slug.clone(),
                        name: app_name,
                        category: str_param(&params, "category"),
                        installed_version: version.clone(),
                        latest_version: version.clone(),
                        has_update: false,
                        installed_asset_name: asset_name.clone(),
                        installed_sha256: res.sha256.clone(),
                        install_path: res.install_path.clone(),
                        last_checked_ms: now_ms(),
                        integrity_warning: String::new(),
                    },
                );
                st.download_history.insert(
                    0,
                    DownloadRecord {
                        repo_slug,
                        version,
                        asset_name,
                        sha256: res.sha256.clone(),
                        path: res.file_path.clone(),
                        timestamp_ms: now_ms(),
                    },
                );
                if st.download_history.len() > 50 {
                    st.download_history.truncate(50);
                }
                self.paths
                    .save_state(&st)
                    .map_err(|e| RpcErr::new("SAVE_FAILED", e))?;

                Ok(json!({
                    "ok": true,
                    "filePath": res.file_path,
                    "installPath": res.install_path,
                    "sha256": res.sha256,
                    "verified": res.verified_against_expected,
                    "launched": res.launched,
                    "note": res.note,
                }))
            }

            "listTracked" | "openstore.list_tracked" => {
                let st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                Ok(json!({ "ok": true, "tracked": st.tracked_apps }))
            }

            "trackRepo" | "openstore.track_repo" => {
                let repo_slug = validate_repo_slug(&str_param(&params, "repoSlug"))
                    .map_err(|e| RpcErr::new("INVALID_REPO", e))?;
                let forge = {
                    let f = str_param(&params, "forge");
                    if f.is_empty() { "github".into() } else { f }
                };
                let forge_base = {
                    let b = str_param(&params, "forgeBaseUrl");
                    if b.is_empty() { "https://api.github.com".into() } else { b }
                };
                let name = {
                    let n = str_param(&params, "name");
                    if n.is_empty() { repo_slug.clone() } else { n }
                };
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                upsert_tracked_app(
                    &mut st,
                    TrackedApp {
                        id: format!("{forge}:{repo_slug}"),
                        forge,
                        forge_base_url: forge_base,
                        repo_slug: repo_slug.clone(),
                        name,
                        category: str_param(&params, "category"),
                        installed_version: str_param(&params, "installedVersion"),
                        latest_version: String::new(),
                        has_update: false,
                        installed_asset_name: String::new(),
                        installed_sha256: String::new(),
                        install_path: String::new(),
                        last_checked_ms: 0,
                        integrity_warning: String::new(),
                    },
                );
                self.paths
                    .save_state(&st)
                    .map_err(|e| RpcErr::new("SAVE_FAILED", e))?;
                Ok(json!({ "ok": true, "tracked": st.tracked_apps }))
            }

            "untrackRepo" => {
                let id = str_param(&params, "id");
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                st.tracked_apps.retain(|t| t.id != id && t.repo_slug != id);
                self.paths
                    .save_state(&st)
                    .map_err(|e| RpcErr::new("SAVE_FAILED", e))?;
                Ok(json!({ "ok": true, "tracked": st.tracked_apps }))
            }

            "checkUpdates" | "checkAllUpdates" | "openstore.check_updates" => {
                let force_refresh = bool_param(&params, "forceRefresh", true);
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                check_all_updates(&self.paths, &mut st, force_refresh)
                    .map_err(|e| RpcErr::new("UPDATE_CHECK_FAILED", e))
            }

            "updateAllInstalled" => {
                let (apps_to_update, plat, include_pre, mirror, forges) = {
                    let st = self
                        .state
                        .lock()
                        .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                    let list: Vec<TrackedApp> = st
                        .tracked_apps
                        .iter()
                        .filter(|a| a.has_update)
                        .cloned()
                        .collect();
                    (
                        list,
                        self.effective_platform(&st),
                        st.include_prereleases,
                        st.mirror.clone(),
                        st.forges.clone(),
                    )
                };

                let mut updated = Vec::new();
                let mut errors = Vec::new();
                for app in apps_to_update {
                    let token = forges
                        .iter()
                        .find(|f| f.kind == app.forge && f.base_url.eq_ignore_ascii_case(&app.forge_base_url))
                        .map(|f| f.api_token.as_str())
                        .unwrap_or("");
                    match fetch_releases_cached(
                        Some(&self.paths),
                        &app.forge,
                        &app.forge_base_url,
                        &app.repo_slug,
                        &plat,
                        include_pre,
                        mirror.use_system_proxy,
                        token,
                        true,
                    ) {
                        Ok((rels, _)) => {
                            if let Some(latest) = rels.first()
                                && let Some(best) = latest.assets.first()
                            {
                                match download_and_install_asset(
                                    ctx,
                                    &self.paths,
                                    &app.repo_slug,
                                    &latest.tag_name,
                                    &best.name,
                                    &best.download_url,
                                    &best.expected_sha256,
                                    &mirror,
                                    false,
                                ) {
                                    Ok(res) => {
                                        let mut st = self
                                            .state
                                            .lock()
                                            .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                                        let mut next = app.clone();
                                        next.installed_version = latest.tag_name.clone();
                                        next.latest_version = latest.tag_name.clone();
                                        next.has_update = false;
                                        next.installed_asset_name = best.name.clone();
                                        next.installed_sha256 = res.sha256.clone();
                                        next.install_path = res.install_path.clone();
                                        next.last_checked_ms = now_ms();
                                        upsert_tracked_app(&mut st, next);
                                        let _ = self.paths.save_state(&st);
                                        updated.push(app.repo_slug.clone());
                                    }
                                    Err(err) => errors.push(format!("{}: {err}", app.repo_slug)),
                                }
                            } else {
                                errors.push(format!("{}: no compatible binary asset found", app.repo_slug));
                            }
                        }
                        Err(err) => errors.push(format!("{}: {err}", app.repo_slug)),
                    }
                }
                let st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                Ok(json!({
                    "ok": true,
                    "updated": updated,
                    "errors": errors,
                    "tracked": st.tracked_apps,
                }))
            }

            "importTrackedApps" | "importObtainium" => {
                let raw = params
                    .get("json")
                    .and_then(Value::as_str)
                    .ok_or_else(|| RpcErr::new("INVALID_JSON", "json string is required"))?;
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                let imported = import_obtainium_json(&mut st, raw)
                    .map_err(|e| RpcErr::new("IMPORT_FAILED", e))?;
                self.paths
                    .save_state(&st)
                    .map_err(|e| RpcErr::new("SAVE_FAILED", e))?;
                Ok(json!({ "ok": true, "imported": imported, "tracked": st.tracked_apps }))
            }

            "exportTrackedApps" | "exportObtainium" | "openstore.export_tracked" => {
                let dest_raw = normalize_local_path(&str_param(&params, "destPath"));
                let st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                let dest = if dest_raw.is_empty() {
                    None
                } else {
                    Some(Path::new(&dest_raw))
                };
                let data = export_obtainium_json(&st, dest)
                    .map_err(|e| RpcErr::new("EXPORT_FAILED", e))?;
                Ok(json!({
                    "ok": true,
                    "exportJson": serde_json::to_string_pretty(&data).unwrap_or_default(),
                    "data": data,
                }))
            }

            "addForge" => {
                let name = str_param(&params, "name");
                let kind = {
                    let k = str_param(&params, "kind").to_ascii_lowercase();
                    if k.is_empty() { "forgejo".into() } else { k }
                };
                let base_url = str_param(&params, "baseUrl").trim_end_matches('/').to_string();
                if !(base_url.starts_with("https://") || base_url.starts_with("http://")) {
                    return Err(RpcErr::new("INVALID_URL", "Forge baseUrl must start with http:// or https://"));
                }
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                let id = {
                    let req_id = str_param(&params, "id");
                    if req_id.is_empty() {
                        format!("{kind}-{}", uuid::Uuid::new_v4())
                    } else {
                        req_id
                    }
                };
                let ep = ForgeEndpoint {
                    id: id.clone(),
                    name: if name.is_empty() { base_url.clone() } else { name },
                    kind,
                    base_url,
                    enabled: bool_param(&params, "enabled", true),
                    api_token: str_param(&params, "apiToken"),
                };
                st.forges.push(ep);
                self.paths
                    .save_state(&st)
                    .map_err(|e| RpcErr::new("SAVE_FAILED", e))?;
                let safe_forges: Vec<Value> = st.forges.iter().map(ForgeEndpoint::sanitized_view).collect();
                Ok(json!({ "ok": true, "id": id, "forges": safe_forges }))
            }

            "updateForge" => {
                let id = str_param(&params, "id");
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                let Some(f) = st.forges.iter_mut().find(|x| x.id == id) else {
                    return Err(RpcErr::new("NOT_FOUND", "Forge not found"));
                };
                if let Some(n) = params.get("name").and_then(Value::as_str)
                    && !n.trim().is_empty()
                {
                    f.name = n.trim().to_string();
                }
                if let Some(b) = params.get("baseUrl").and_then(Value::as_str)
                    && (b.trim().starts_with("http://") || b.trim().starts_with("https://"))
                {
                    f.base_url = b.trim().trim_end_matches('/').to_string();
                }
                if let Some(en) = params.get("enabled").and_then(Value::as_bool) {
                    f.enabled = en;
                }
                self.paths
                    .save_state(&st)
                    .map_err(|e| RpcErr::new("SAVE_FAILED", e))?;
                let safe_forges: Vec<Value> = st.forges.iter().map(ForgeEndpoint::sanitized_view).collect();
                Ok(json!({ "ok": true, "forges": safe_forges }))
            }

            "removeForge" => {
                let id = str_param(&params, "id");
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                if matches!(id.as_str(), "github" | "codeberg" | "gitee") {
                    return Err(RpcErr::new("FORGE_BUILTIN", "Built-in forges cannot be deleted (disable instead)"));
                }
                st.forges.retain(|x| x.id != id);
                self.paths
                    .save_state(&st)
                    .map_err(|e| RpcErr::new("SAVE_FAILED", e))?;
                let safe_forges: Vec<Value> = st.forges.iter().map(ForgeEndpoint::sanitized_view).collect();
                Ok(json!({ "ok": true, "forges": safe_forges }))
            }

            "setForgeToken" => {
                let id = str_param(&params, "id");
                let token = str_param(&params, "apiToken");
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                let Some(f) = st.forges.iter_mut().find(|x| x.id == id || x.kind == id) else {
                    return Err(RpcErr::new("NOT_FOUND", "Forge not found"));
                };
                f.api_token = token;
                self.paths
                    .save_state(&st)
                    .map_err(|e| RpcErr::new("SAVE_FAILED", e))?;
                let safe_forges: Vec<Value> = st.forges.iter().map(ForgeEndpoint::sanitized_view).collect();
                Ok(json!({ "ok": true, "forges": safe_forges }))
            }

            "saveSettings" => {
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                if let Some(m) = params.get("mirror")
                    && let Ok(parsed) = serde_json::from_value::<MirrorConfig>(m.clone())
                {
                    st.mirror = parsed;
                }
                if let Some(p) = params.get("platformOverride").and_then(Value::as_str) {
                    st.platform_override = p.trim().to_string();
                }
                if let Some(pre) = params.get("includePrereleases").and_then(Value::as_bool) {
                    st.include_prereleases = pre;
                }
                if let Some(forges) = params.get("forges")
                    && let Ok(parsed) = serde_json::from_value::<Vec<ForgeEndpoint>>(forges.clone())
                    && !parsed.is_empty()
                {
                    let prev_tokens: std::collections::HashMap<String, String> = st
                        .forges
                        .iter()
                        .map(|f| (f.id.clone(), f.api_token.clone()))
                        .collect();
                    st.forges = parsed
                        .into_iter()
                        .map(|mut f| {
                            if f.api_token.trim().is_empty()
                                && let Some(prev) = prev_tokens.get(&f.id)
                            {
                                f.api_token = prev.clone();
                            }
                            f
                        })
                        .collect();
                }
                self.paths
                    .save_state(&st)
                    .map_err(|e| RpcErr::new("SAVE_FAILED", e))?;
                Ok(json!({ "ok": true }))
            }

            "openDownloadsDir" => {
                launch_path(&self.paths.downloads_dir)
                    .map_err(|e| RpcErr::new("OPEN_FAILED", e))?;
                Ok(json!({ "ok": true, "path": self.paths.downloads_dir.to_string_lossy() }))
            }
            "launchInstalled" | "launchInstalledApp" => {
                let p = normalize_local_path(&str_param(&params, "path"));
                launch_path(Path::new(&p)).map_err(|e| RpcErr::new("LAUNCH_FAILED", e))?;
                Ok(json!({ "ok": true }))
            }

            "app.invoke" => {
                let action = params.get("action").and_then(Value::as_str).unwrap_or("").trim();
                let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
                if action.is_empty() || action == "app.invoke" {
                    return Err(RpcErr::new("ACTION_NOT_FOUND", "Missing OpenStore action"));
                }
                self.handle(ctx, action, args)
            }

            _ => Err(RpcErr::new(
                "METHOD_NOT_FOUND",
                format!("Unsupported OpenStore RPC method: {method}"),
            )),
        }
    }
}

fn main() {
    let data_dir = app_data_dir("mipo.openstore");
    let core = OpenStoreCore::new(data_dir);
    serve_stdio(core);
}

#[cfg(test)]
mod tests {
    use super::*;
    use mipo_sidecar_rpc::serve_streams;
    use std::io::{BufReader, Cursor};
    use std::sync::{Arc, Mutex as StdMutex};

    #[derive(Clone, Default)]
    struct Sink(Arc<StdMutex<Vec<u8>>>);

    impl std::io::Write for Sink {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn openstore_jsonrpc_and_mcp_actions_end_to_end() {
        let tmp = tempfile::tempdir().unwrap();
        let core = OpenStoreCore::new(tmp.path().join("store"));
        let reqs = [
            json!({"jsonrpc":"2.0","id":1,"method":"openstore.status","params":{}}),
            json!({"jsonrpc":"2.0","id":2,"method":"openstore.search","params":{"query":"LocalSend","category":"utilities"}}),
            json!({"jsonrpc":"2.0","id":3,"method":"openstore.track_repo","params":{"repoSlug":"localsend/localsend","name":"LocalSend","installedVersion":"1.15.0"}}),
            json!({"jsonrpc":"2.0","id":4,"method":"openstore.list_tracked","params":{}}),
            json!({"jsonrpc":"2.0","id":5,"method":"openstore.export_tracked","params":{}}),
            json!({"jsonrpc":"2.0","id":6,"method":"importTrackedApps","params":{"json":"{\"apps\":[{\"id\":\"x\",\"url\":\"https://codeberg.org/Freeyourgadget/Gadgetbridge\",\"name\":\"Gadgetbridge\"}]}"}}),
            json!({"jsonrpc":"2.0","id":7,"method":"parseRepoInput","params":{"input":"https://git.myorg.dev/org/app"}}),
            json!({"jsonrpc":"2.0","id":8,"method":"addForge","params":{"id":"mygit","name":"My Forgejo","kind":"forgejo","baseUrl":"https://git.myorg.dev/api/v1","apiToken":"secret-tok"}}),
            json!({"jsonrpc":"2.0","id":9,"method":"getState","params":{}}),
            json!({"jsonrpc":"2.0","id":10,"method":"removeForge","params":{"id":"mygit"}}),
            json!({"jsonrpc":"2.0","id":11,"method":"sidecar.ping","params":{}}),
        ];
        let mut raw = String::new();
        for r in reqs {
            raw.push_str(&serde_json::to_string(&r).unwrap());
            raw.push('\n');
        }
        let sink = Sink::default();
        let ctx = RpcContext::new(Box::new(sink.clone()));
        serve_streams(BufReader::new(Cursor::new(raw.into_bytes())), &ctx, &core);
        let out = String::from_utf8(sink.0.lock().unwrap().clone()).unwrap();
        let replies: Vec<Value> = out.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
        let get = |id: u64| replies.iter().find(|r| r["id"] == json!(id)).cloned().unwrap();

        assert_eq!(get(1)["result"]["ok"], json!(true));
        assert!(get(2)["result"]["curated"].as_array().unwrap().len() >= 1);
        assert_eq!(get(3)["result"]["tracked"][0]["repoSlug"], json!("localsend/localsend"));
        assert_eq!(get(4)["result"]["tracked"].as_array().unwrap().len(), 1);
        assert_eq!(get(5)["result"]["data"]["apps"].as_array().unwrap().len(), 1);
        assert_eq!(get(6)["result"]["imported"], json!(1));
        assert_eq!(get(7)["result"]["forge"], json!("forgejo"));
        assert_eq!(get(7)["result"]["repoSlug"], json!("org/app"));
        assert_eq!(get(8)["result"]["forges"].as_array().unwrap().len(), 4);
        let state_text = serde_json::to_string(&get(9)).unwrap();
        assert!(!state_text.contains("secret-tok"));
        assert_eq!(get(10)["result"]["forges"].as_array().unwrap().len(), 3);
        assert_eq!(get(11)["result"]["pong"], json!(true));
    }
}
