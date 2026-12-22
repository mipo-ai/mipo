//! In-app self-update service for the MIPO Qt Desktop Platform.

use crate::error::HostError;
use reqwest::blocking::Client;
use reqwest::redirect::Policy;
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
mod platform;
#[cfg(test)]
mod tests;

use platform::{hex_digest, stage_platform_installer};

const STORE_MANAGED_MESSAGE: &str = "当前为 Microsoft Store 托管版本，更新由 Microsoft Store 自动管理";

pub fn is_store_managed_path(path: &Path) -> bool {
    let normalized = path.to_string_lossy().to_ascii_lowercase().replace('\\', "/");
    normalized.contains("/windowsapps/")
}

pub fn is_store_managed_install() -> bool {
    if option_env!("MIPO_STORE_MANAGED_UPDATES")
        .is_some_and(|v| matches!(v.trim(), "1" | "true" | "TRUE"))
    {
        return true;
    }
    if std::env::var("MIPO_STORE_MANAGED_UPDATES")
        .ok()
        .is_some_and(|v| matches!(v.trim(), "1" | "true" | "TRUE"))
    {
        return true;
    }
    std::env::current_exe()
        .ok()
        .is_some_and(|exe| is_store_managed_path(&exe))
}

pub fn normalize_launch_mode(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "minimized" => "minimized",
        "tray" | "hidden" => "tray",
        _ => "normal",
    }
}

#[allow(dead_code)]
pub fn restart_and_apply() -> Result<Value, HostError> {
    restart_and_apply_with_mode("normal")
}

pub fn restart_and_apply_with_mode(launch_mode: &str) -> Result<Value, HostError> {
    if is_store_managed_install() {
        return Err(HostError::new("UPDATE_MANAGED_BY_STORE", STORE_MANAGED_MESSAGE));
    }
    platform::restart_and_apply_with_mode(normalize_launch_mode(launch_mode))
}

fn default_update_repo() -> String {
    "mipo-ai/mipo".to_owned()
}

fn github_api_base() -> String {
    "https://api.github.com".to_owned()
}

#[cfg(feature = "commercial-sync")]
fn default_mirror_repo() -> String {
    crate::commercial_endpoints::default_gitee_repo()
}

#[cfg(feature = "commercial-sync")]
fn mirror_api_base() -> String {
    crate::commercial_endpoints::mirror_api_base()
}
const MAX_RELEASE_JSON_BYTES: u64 = 1024 * 1024;
const MAX_PACKAGE_BYTES: u64 = 1024 * 1024 * 1024;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatus {
    pub state: String,
    pub current_version: String,
    pub latest_version: Option<String>,
    pub update_available: bool,
    pub release_title: Option<String>,
    pub release_notes: Option<String>,
    pub published_at: Option<String>,
    pub html_url: Option<String>,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
    pub asset_size: u64,
    pub sha256: Option<String>,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub progress_percent: u8,
    pub staged_path: Option<String>,
    pub install_script_path: Option<String>,
    pub verified: bool,
    pub major_upgrade_blocked: bool,
    pub entitled_major_version: Option<u32>,
    pub message: String,
    pub error_code: Option<String>,
    pub updated_at: u128,
}

static STATE: OnceLock<Mutex<UpdateStatus>> = OnceLock::new();
static DOWNLOAD_GEN: AtomicU64 = AtomicU64::new(0);
static PAUSE_REQUESTED: AtomicBool = AtomicBool::new(false);
static LAST_AUTO_FAIL: OnceLock<Mutex<(String, u128)>> = OnceLock::new();
const AUTO_DOWNLOAD_FAIL_COOLDOWN_MS: u128 = 5 * 60 * 1000;

struct DownloadJob {
    asset_name: String,
    asset_url: String,
    asset_size: u64,
    expected_sha256: Option<String>,
    latest_version: String,
    my_gen: u64,
}

fn auto_fail_lock() -> &'static Mutex<(String, u128)> {
    LAST_AUTO_FAIL.get_or_init(|| Mutex::new((String::new(), 0)))
}

fn record_auto_download_failure(version: &str) {
    if let Ok(mut guard) = auto_fail_lock().lock() {
        *guard = (version.to_owned(), now_millis());
    }
}

fn clear_auto_download_failure() {
    if let Ok(mut guard) = auto_fail_lock().lock() {
        guard.0.clear();
        guard.1 = 0;
    }
}

pub(crate) fn should_auto_download_for_check(silent: bool, latest_version: &str) -> bool {
    if crate::hardening::allow_dev_env_overrides()
        && std::env::var("MIPO_DISABLE_AUTO_DOWNLOAD")
            .ok()
            .is_some_and(|v| matches!(v.trim(), "1" | "true" | "TRUE"))
    {
        return false;
    }
    if !silent {
        return true;
    }
    if let Ok(guard) = auto_fail_lock().lock()
        && !guard.0.is_empty()
        && guard.0 == latest_version
        && now_millis().saturating_sub(guard.1) < AUTO_DOWNLOAD_FAIL_COOLDOWN_MS
    {
        return false;
    }
    true
}

fn prepare_download_job(
    guard: &mut UpdateStatus,
    auto_triggered: bool,
) -> Result<DownloadJob, HostError> {
    let Some(name) = guard.asset_name.clone() else {
        return Err(HostError::new("UPDATE_NOT_READY", "请先检查更新以获取安装包信息"));
    };
    let Some(url) = guard.asset_url.clone() else {
        return Err(HostError::new("UPDATE_NOT_READY", "未找到更新包下载地址"));
    };
    let version = guard
        .latest_version
        .clone()
        .unwrap_or_else(current_platform_version);
    let resuming = guard.state == "paused" && guard.downloaded_bytes > 0;
    PAUSE_REQUESTED.store(false, Ordering::SeqCst);
    let next_gen = DOWNLOAD_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    guard.state = "downloading".to_owned();
    guard.verified = false;
    guard.staged_path = None;
    guard.install_script_path = None;
    if !resuming {
        guard.downloaded_bytes = 0;
        guard.progress_percent = 0;
    }
    guard.total_bytes = guard.asset_size;
    guard.error_code = None;
    guard.message = if resuming {
        format!("正在断点续传 {name}…")
    } else if auto_triggered {
        format!("检测到新版本 v{version}，正在后台自动下载 {name}…")
    } else {
        format!("正在下载 {name}…")
    };
    guard.updated_at = now_millis();
    Ok(DownloadJob {
        asset_name: name,
        asset_url: url,
        asset_size: guard.asset_size,
        expected_sha256: guard.sha256.clone(),
        latest_version: version,
        my_gen: next_gen,
    })
}

fn spawn_download_job(job: DownloadJob) {
    std::thread::spawn(move || {
        match run_download_and_stage(
            &job.asset_name,
            &job.asset_url,
            job.asset_size,
            job.expected_sha256.as_deref(),
            &job.latest_version,
            job.my_gen,
        ) {
            Ok(()) => {
                clear_auto_download_failure();
            }
            Err(err) => {
                if DOWNLOAD_GEN.load(Ordering::SeqCst) == job.my_gen
                    && !PAUSE_REQUESTED.load(Ordering::SeqCst)
                {
                    record_auto_download_failure(&job.latest_version);
                    let mut guard = state_lock().lock().unwrap();
                    guard.state = "failed".to_owned();
                    guard.verified = false;
                    guard.staged_path = None;
                    guard.install_script_path = None;
                    guard.error_code = Some(err.code);
                    guard.message = err.message;
                    guard.updated_at = now_millis();
                }
            }
        }
    });
}

pub fn current_platform_version() -> String {
    if crate::hardening::allow_dev_env_overrides()
        && let Ok(value) = std::env::var("MIPO_PLATFORM_VERSION")
    {
        let normalized = normalize_version(&value);
        if !normalized.is_empty() {
            return normalized;
        }
    }
    normalize_version(env!("CARGO_PKG_VERSION"))
}

pub fn normalize_version(raw: &str) -> String {
    let trimmed = raw.trim();
    for prefix in ["qt-v", "qt-", "mipo-v", "v", "V"] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            return rest.trim().to_owned();
        }
    }
    trimmed.to_owned()
}

pub fn compare_versions(left: &str, right: &str) -> i32 {
    let parse = |version: &str| -> Vec<i64> {
        normalize_version(version)
            .split(['.', '-', '_'])
            .map(|part| part.parse::<i64>().unwrap_or(0))
            .collect()
    };
    let l = parse(left);
    let r = parse(right);
    let len = l.len().max(r.len());
    for index in 0..len {
        let lv = l.get(index).copied().unwrap_or(0);
        let rv = r.get(index).copied().unwrap_or(0);
        if lv != rv {
            return if lv > rv { 1 } else { -1 };
        }
    }
    0
}

fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0)
}

fn default_status() -> UpdateStatus {
    let version = current_platform_version();
    let store_managed = is_store_managed_install();
    UpdateStatus {
        state: if store_managed { "up_to_date" } else { "idle" }.to_owned(),
        current_version: version,
        latest_version: None,
        update_available: false,
        release_title: None,
        release_notes: None,
        published_at: None,
        html_url: None,
        asset_name: None,
        asset_url: None,
        asset_size: 0,
        sha256: None,
        downloaded_bytes: 0,
        total_bytes: 0,
        progress_percent: 0,
        staged_path: None,
        install_script_path: None,
        verified: false,
        major_upgrade_blocked: false,
        entitled_major_version: None,
        message: if store_managed {
            STORE_MANAGED_MESSAGE
        } else {
            "尚未检查更新"
        }
        .to_owned(),
        error_code: None,
        updated_at: now_millis(),
    }
}

fn state_lock() -> &'static Mutex<UpdateStatus> {
    STATE.get_or_init(|| Mutex::new(default_status()))
}

fn snapshot() -> Value {
    let mut guard = state_lock().lock().unwrap();
    guard.current_version = current_platform_version();
    serde_json::to_value(&*guard).unwrap_or_else(|_| json!({}))
}

pub fn status() -> Result<Value, HostError> {
    Ok(snapshot())
}

fn update_repo() -> String {
    if crate::hardening::allow_dev_env_overrides()
        && let Ok(value) = std::env::var("MIPO_QT_UPDATE_REPO")
    {
        let trimmed = value.trim();
        if !trimmed.is_empty() {
            return trimmed.to_owned();
        }
    }
    default_update_repo()
}

fn build_updater_http_client(
    total_timeout_secs: Option<u64>,
    proxy_url: Option<&str>,
    http1_only: bool,
) -> Result<Client, HostError> {
    let mut builder = Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .tcp_keepalive(Duration::from_secs(20))
        .user_agent(format!("MIPO-Qt-Updater/{}", current_platform_version()))
        .redirect(Policy::limited(8));
    if let Some(secs) = total_timeout_secs {
        builder = builder.timeout(Duration::from_secs(secs));
    }
    if http1_only {
        builder = builder.http1_only();
    }
    match proxy_url {
        Some(url) => {
            if let Ok(proxy) = reqwest::Proxy::all(url) {
                builder = builder.proxy(proxy);
            }
        }
        None => {
            builder = builder.no_proxy();
        }
    }
    builder
        .build()
        .map_err(|_| HostError::new("UPDATE_NETWORK_ERROR", "无法初始化更新网络客户端"))
}

fn http_client(timeout_secs: u64) -> Result<Client, HostError> {
    let proxy = crate::platform_util::detect_system_http_proxy();
    let total = if timeout_secs >= 300 { Some(900) } else { Some(timeout_secs) };
    build_updater_http_client(total, proxy.as_deref(), timeout_secs >= 300)
}

pub fn current_os_arch() -> (&'static str, &'static str) {
    let os = if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else {
        "linux"
    };
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x64"
    };
    (os, arch)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseAssetInfo {
    pub name: String,
    pub url: String,
    pub size: u64,
    pub sha256: Option<String>,
}

pub fn parse_sha256_from_digest(digest: Option<&str>) -> Option<String> {
    let raw = digest?.trim();
    let hex_part = raw.strip_prefix("sha256:").unwrap_or(raw).trim();
    if hex_part.len() == 64 && hex_part.chars().all(|ch| ch.is_ascii_hexdigit()) {
        Some(hex_part.to_ascii_lowercase())
    } else {
        None
    }
}

pub fn parse_sha256sums_for_asset(content: &str, asset_name: &str) -> Option<String> {
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let hash = parts.next()?;
        if hash.len() != 64 || !hash.chars().all(|ch| ch.is_ascii_hexdigit()) {
            continue;
        }
        let rest = trimmed[hash.len()..].trim_start();
        let file = rest.strip_prefix('*').unwrap_or(rest).trim();
        let basename = Path::new(file)
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or(file);
        if basename.eq_ignore_ascii_case(asset_name) {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

pub fn select_platform_asset(
    assets: &[Value],
    target_os: &str,
    target_arch: &str,
) -> Option<ReleaseAssetInfo> {
    let mut candidates: Vec<(i32, ReleaseAssetInfo)> = Vec::new();
    for item in assets {
        let Some(name) = item.get("name").and_then(Value::as_str) else {
            continue;
        };
        let Some(url) = item
            .get("browser_download_url")
            .and_then(Value::as_str)
            .filter(|value| value.starts_with("https://"))
        else {
            continue;
        };
        let size = item.get("size").and_then(Value::as_u64).unwrap_or(0);
        let lower = name.to_ascii_lowercase();
        if lower.contains("sha256sums") || lower.contains("-app-") || lower.ends_with(".mipoapp") {
            continue;
        }
        let os_matches = match target_os {
            "macos" => lower.contains("macos") || lower.contains("darwin"),
            "windows" => lower.contains("windows") || lower.contains("win32") || lower.contains("win64"),
            "linux" => lower.contains("linux"),
            _ => false,
        };
        if !os_matches {
            continue;
        }
        let arch_matches = match target_arch {
            "arm64" => lower.contains("arm64") || lower.contains("aarch64") || lower.contains("universal"),
            "x64" => lower.contains("x64") || lower.contains("amd64") || lower.contains("x86_64") || lower.contains("universal"),
            _ => false,
        };
        if !arch_matches {
            continue;
        }
        let format_rank = match target_os {
            "macos" => {
                if lower.ends_with(".dmg") {
                    0
                } else if lower.ends_with(".zip") {
                    1
                } else {
                    continue;
                }
            }
            "windows" => {
                if lower.ends_with("-setup.exe") || lower.ends_with(".exe") {
                    0
                } else if lower.ends_with(".zip") {
                    1
                } else {
                    continue;
                }
            }
            "linux" => {
                if lower.ends_with(".zip") {
                    0
                } else if lower.ends_with(".deb") {
                    1
                } else {
                    continue;
                }
            }
            _ => continue,
        };
        let sha256 = parse_sha256_from_digest(item.get("digest").and_then(Value::as_str));
        candidates.push((
            format_rank,
            ReleaseAssetInfo {
                name: name.to_owned(),
                url: url.to_owned(),
                size,
                sha256,
            },
        ));
    }
    candidates.sort_by_key(|(rank, _)| *rank);
    candidates.into_iter().map(|(_, asset)| asset).next()
}

fn check_update_entitlement(
    current_version: &str,
    target_version: &str,
    is_super_admin: bool,
    allow_major_upgrade: bool,
    device_id: &str,
) -> crate::license::UpdateEntitlementDecision {
    let scope = crate::server_config::current_scope_id();
    let cfg = crate::server_config::load();
    crate::license::check_update_version_allowed(
        current_version,
        target_version,
        is_super_admin,
        allow_major_upgrade || cfg.allow_major_upgrade,
        &scope,
        device_id,
        false,
    )
}

#[allow(dead_code)]
pub fn check() -> Result<Value, HostError> {
    check_with_options(false, false, "", false)
}

#[allow(dead_code)]
pub fn check_with_context(
    is_super_admin: bool,
    allow_major_upgrade: bool,
    device_id: &str,
) -> Result<Value, HostError> {
    check_with_options(is_super_admin, allow_major_upgrade, device_id, false)
}

fn fetch_release_json_from(
    client: &Client,
    url: &str,
    accept_header: Option<&str>,
) -> Result<Value, (String, String)> {
    let mut req = client.get(url);
    if let Some(acc) = accept_header {
        req = req.header("Accept", acc);
    }
    let response = req.send().map_err(|err| {
        (
            "UPDATE_CHECK_NETWORK".to_owned(),
            crate::error::sanitize_user_error(&format!("检查更新失败：{err}")),
        )
    })?;
    if !response.status().is_success() {
        let code = response.status().as_u16();
        return Err((format!("HTTP_{code}"), format!("更新服务返回 HTTP {code}")));
    }
    let mut body = Vec::new();
    response
        .take(MAX_RELEASE_JSON_BYTES + 1)
        .read_to_end(&mut body)
        .map_err(|_| ("UPDATE_READ_FAILED".to_owned(), "读取更新清单失败".to_owned()))?;
    if body.len() as u64 > MAX_RELEASE_JSON_BYTES {
        return Err((
            "UPDATE_MANIFEST_TOO_LARGE".to_owned(),
            "更新清单超过大小限制".to_owned(),
        ));
    }
    serde_json::from_slice(&body)
        .map_err(|_| ("UPDATE_MANIFEST_INVALID".to_owned(), "更新清单 JSON 格式无效".to_owned()))
}

fn fetch_latest_release_with_fallback(
    repo: &str,
    os: &str,
    arch: &str,
) -> Result<(Value, Client), (String, String)> {
    let proxy = crate::platform_util::detect_system_http_proxy();
    let primary_client = build_updater_http_client(Some(20), proxy.as_deref(), false)
        .map_err(|e| (e.code, e.message))?;
    let gh_url = format!("{}/repos/{repo}/releases/latest", github_api_base());

    let mut last_err = match fetch_release_json_from(
        &primary_client,
        &gh_url,
        Some("application/vnd.github+json"),
    ) {
        Ok(rel) => return Ok((rel, primary_client)),
        Err(err) => err,
    };

    // If a system proxy was configured and failed, retry GitHub directly once.
    if proxy.is_some()
        && let Ok(direct_client) = build_updater_http_client(Some(20), None, false)
    {
        match fetch_release_json_from(&direct_client, &gh_url, Some("application/vnd.github+json")) {
            Ok(rel) => return Ok((rel, direct_client)),
            Err(err) => last_err = err,
        }
    }

    // Commercial regional fallback when GitHub API is unreachable or rate-limited
    #[cfg(feature = "commercial-sync")]
    {
        let using_default_repo = repo == default_update_repo();
        if using_default_repo {
            let mirror_url = format!(
                "{}/repos/{}/releases/latest",
                mirror_api_base(),
                default_mirror_repo()
            );
            let mirror_client = build_updater_http_client(Some(20), None, false)
                .unwrap_or_else(|_| primary_client.clone());
            if let Ok(rel) = fetch_release_json_from(&mirror_client, &mirror_url, None) {
                let has_asset = rel
                    .get("assets")
                    .and_then(Value::as_array)
                    .is_some_and(|arr| select_platform_asset(arr, os, arch).is_some());
                if has_asset {
                    return Ok((rel, mirror_client));
                }
            }
        }
    }

    Err(last_err)
}

fn apply_check_failure(
    guard: &mut UpdateStatus,
    prev_snapshot: UpdateStatus,
    silent: bool,
    code: String,
    msg: String,
) {
    let preserve_existing = silent
        || prev_snapshot.state == "available"
        || prev_snapshot.state == "ready_to_restart";
    if preserve_existing {
        *guard = prev_snapshot;
        return;
    }
    guard.state = "failed".to_owned();
    guard.error_code = Some(code);
    guard.message = msg;
    guard.updated_at = now_millis();
}

pub fn check_with_options(
    is_super_admin: bool,
    allow_major_upgrade: bool,
    device_id: &str,
    silent: bool,
) -> Result<Value, HostError> {
    if let Err(err) =
        crate::server_config::block_control_plane_if_disallowed(&crate::server_config::official_server_url())
    {
        let mut guard = state_lock().lock().unwrap();
        if silent && (guard.state == "available" || guard.state == "ready_to_restart") {
            return Ok(serde_json::to_value(&*guard).unwrap_or_else(|_| json!({})));
        }
        guard.state = "idle".to_owned();
        guard.current_version = current_platform_version();
        guard.update_available = false;
        guard.major_upgrade_blocked = false;
        guard.error_code = Some(err.code);
        guard.message = err.message;
        guard.updated_at = now_millis();
        return Ok(serde_json::to_value(&*guard).unwrap_or_else(|_| json!({})));
    }
    if is_store_managed_install() {
        let mut guard = state_lock().lock().unwrap();
        guard.state = "up_to_date".to_owned();
        guard.current_version = current_platform_version();
        guard.update_available = false;
        guard.error_code = None;
        guard.message = STORE_MANAGED_MESSAGE.to_owned();
        guard.updated_at = now_millis();
        return Ok(serde_json::to_value(&*guard).unwrap_or_else(|_| json!({})));
    }
    let prev_snapshot = {
        let mut guard = state_lock().lock().unwrap();
        if guard.state == "downloading"
            || guard.state == "verifying"
            || guard.state == "restarting"
            || guard.state == "paused"
        {
            return Ok(serde_json::to_value(&*guard).unwrap_or_else(|_| json!({})));
        }
        let snap = guard.clone();
        if !silent {
            guard.state = "checking".to_owned();
            guard.current_version = current_platform_version();
            guard.error_code = None;
            guard.message = "正在检查最新官方版本…".to_owned();
            guard.updated_at = now_millis();
        }
        snap
    };

    let repo = update_repo();
    let (os, arch) = current_os_arch();
    let (release, client) = match fetch_latest_release_with_fallback(&repo, os, arch) {
        Ok(pair) => pair,
        Err((code, msg)) => {
            let mut guard = state_lock().lock().unwrap();
            apply_check_failure(&mut guard, prev_snapshot, silent, code, msg);
            return Ok(serde_json::to_value(&*guard).unwrap_or_else(|_| json!({})));
        }
    };

    let tag_name = release
        .get("tag_name")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let latest_version = normalize_version(tag_name);
    if latest_version.is_empty() {
        return Err(HostError::new("UPDATE_MANIFEST_INVALID", "未找到有效版本号"));
    }

    let current = current_platform_version();
    let assets = release
        .get("assets")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut selected = select_platform_asset(&assets, os, arch);

    // If digest wasn't in GitHub API response, check SHA256SUMS.txt asset if available
    if let Some(ref mut asset) = selected
        && asset.sha256.is_none()
        && let Some(sums_url) = assets.iter().find_map(|item| {
            let name = item.get("name").and_then(Value::as_str)?;
            if name.eq_ignore_ascii_case("SHA256SUMS.txt") {
                item.get("browser_download_url").and_then(Value::as_str)
            } else {
                None
            }
        })
        && let Ok(sums_resp) = client.get(sums_url).send()
        && sums_resp.status().is_success()
    {
        let mut sums_bytes = Vec::new();
        let _ = sums_resp.take(64 * 1024).read_to_end(&mut sums_bytes);
        if let Ok(sums_text) = String::from_utf8(sums_bytes) {
            asset.sha256 = parse_sha256sums_for_asset(&sums_text, &asset.name);
        }
    }

    let has_newer = compare_versions(&latest_version, &current) > 0;
    let mut guard = state_lock().lock().unwrap();
    if guard.state == "downloading"
        || guard.state == "verifying"
        || guard.state == "restarting"
    {
        return Ok(serde_json::to_value(&*guard).unwrap_or_else(|_| json!({})));
    }
    if guard.state == "ready_to_restart"
        && guard.verified
        && guard.latest_version.as_deref() == Some(latest_version.as_str())
        && guard
            .staged_path
            .as_ref()
            .is_some_and(|p| Path::new(p).exists())
        && guard
            .install_script_path
            .as_ref()
            .is_some_and(|p| Path::new(p).exists())
    {
        return Ok(serde_json::to_value(&*guard).unwrap_or_else(|_| json!({})));
    }

    guard.current_version = current.clone();
    guard.latest_version = Some(latest_version.clone());
    guard.release_title = release
        .get("name")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    guard.release_notes = release
        .get("body")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    guard.published_at = release
        .get("published_at")
        .or_else(|| release.get("created_at"))
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    guard.html_url = None;
    guard.verified = false;
    guard.staged_path = None;
    guard.install_script_path = None;
    guard.downloaded_bytes = 0;
    guard.progress_percent = 0;

    let decision = check_update_entitlement(
        &current,
        &latest_version,
        is_super_admin,
        allow_major_upgrade,
        device_id,
    );
    guard.entitled_major_version = decision.entitled_major_version;
    guard.major_upgrade_blocked = has_newer && !decision.allowed;

    let mut auto_download_job: Option<DownloadJob> = None;
    if let Some(asset) = selected {
        guard.asset_name = Some(asset.name.clone());
        guard.asset_url = Some(asset.url);
        guard.asset_size = asset.size;
        guard.total_bytes = asset.size;
        guard.sha256 = asset.sha256;
        if has_newer && !decision.allowed {
            guard.update_available = false;
            guard.state = "major_upgrade_blocked".to_owned();
            guard.error_code = Some("MAJOR_UPGRADE_NOT_ENTITLED".to_owned());
            guard.message = decision.reason;
        } else if has_newer {
            guard.update_available = true;
            guard.state = "available".to_owned();
            guard.message = format!("发现新版本 v{latest_version}（当前 v{current}），正在准备自动下载更新");
            if should_auto_download_for_check(silent, &latest_version) {
                if !silent {
                    clear_auto_download_failure();
                }
                if let Ok(job) = prepare_download_job(&mut guard, true) {
                    auto_download_job = Some(job);
                }
            }
        } else {
            guard.update_available = false;
            guard.state = "up_to_date".to_owned();
            guard.message = format!("当前已是最新版本 v{current}");
        }
    } else {
        guard.total_bytes = 0;
        guard.update_available = false;
        guard.state = if has_newer && !decision.allowed {
            "major_upgrade_blocked"
        } else if has_newer {
            "unavailable"
        } else {
            "up_to_date"
        }
        .to_owned();
        guard.message = if has_newer && !decision.allowed {
            guard.error_code = Some("MAJOR_UPGRADE_NOT_ENTITLED".to_owned());
            decision.reason
        } else if has_newer {
            format!("发现新版本 v{latest_version}，但未找到当前平台 ({os}-{arch}) 的安装包")
        } else {
            format!("当前已是最新版本 v{current}")
        };
    }
    guard.updated_at = now_millis();
    let result = serde_json::to_value(&*guard).unwrap_or_else(|_| json!({}));
    drop(guard);
    if let Some(job) = auto_download_job {
        spawn_download_job(job);
    }
    Ok(result)
}

pub fn validate_downloaded_artifact(
    artifact_path: &Path,
    asset_name: &str,
    downloaded: u64,
    content_length: Option<u64>,
    expected_size: u64,
    actual_sha256: &str,
    expected_sha256: Option<&str>,
) -> Result<(), HostError> {
    if downloaded == 0 {
        return Err(HostError::new(
            "UPDATE_INCOMPLETE_DOWNLOAD",
            "更新包下载内容为空，请重试",
        ));
    }
    if let Some(cl) = content_length.filter(|len| *len > 0)
        && downloaded != cl
    {
        return Err(HostError::new(
            "UPDATE_INCOMPLETE_DOWNLOAD",
            format!("更新包下载不完整（已下载 {downloaded} / {cl} 字节），请重试"),
        ));
    }
    if expected_size > 0 && downloaded != expected_size {
        return Err(HostError::new(
            "UPDATE_INCOMPLETE_DOWNLOAD",
            format!("更新包大小与官方清单不一致（已下载 {downloaded} / {expected_size} 字节），请重试"),
        ));
    }
    let disk_len = fs::metadata(artifact_path)
        .map_err(|_| HostError::new("UPDATE_IO_ERROR", "无法读取已下载的更新文件信息"))?
        .len();
    if disk_len != downloaded {
        return Err(HostError::new(
            "UPDATE_INCOMPLETE_DOWNLOAD",
            format!("更新包写入不完整（磁盘 {disk_len} / 期望 {downloaded} 字节），请重试"),
        ));
    }
    if asset_name.to_ascii_lowercase().ends_with(".exe") {
        let mut magic = [0u8; 2];
        let mut fh = File::open(artifact_path)
            .map_err(|_| HostError::new("UPDATE_IO_ERROR", "无法校验 Windows 安装包文件头"))?;
        if fh.read_exact(&mut magic).is_err() || &magic != b"MZ" {
            return Err(HostError::new(
                "UPDATE_INVALID_EXECUTABLE",
                "下载的 Windows 安装包文件头无效或未下载完整，请重试",
            ));
        }
    }
    if let Some(expected) = expected_sha256
        && !expected.trim().is_empty()
        && !actual_sha256.eq_ignore_ascii_case(expected.trim())
    {
        return Err(HostError::new(
            "UPDATE_HASH_MISMATCH",
            format!("安装包 SHA-256 校验不匹配（期望 {expected}，实际 {actual_sha256}）"),
        ));
    }
    Ok(())
}

pub fn pause() -> Result<Value, HostError> {
    if is_store_managed_install() {
        return Err(HostError::new("UPDATE_MANAGED_BY_STORE", STORE_MANAGED_MESSAGE));
    }
    let mut guard = state_lock().lock().unwrap();
    if guard.state == "downloading" {
        PAUSE_REQUESTED.store(true, Ordering::SeqCst);
        guard.state = "paused".to_owned();
        guard.message = format!(
            "已暂停下载 {}（{:.1} MB / {:.1} MB），可随时断点续传",
            guard.asset_name.as_deref().unwrap_or("更新包"),
            guard.downloaded_bytes as f64 / (1024.0 * 1024.0),
            guard.total_bytes.max(guard.downloaded_bytes) as f64 / (1024.0 * 1024.0),
        );
        guard.updated_at = now_millis();
    }
    Ok(serde_json::to_value(&*guard).unwrap_or_else(|_| json!({})))
}

#[allow(dead_code)]
pub fn resume() -> Result<Value, HostError> {
    install()
}

pub fn resume_with_context(
    is_super_admin: bool,
    allow_major_upgrade: bool,
    device_id: &str,
) -> Result<Value, HostError> {
    install_with_context(is_super_admin, allow_major_upgrade, device_id)
}

#[allow(dead_code)]
pub fn install() -> Result<Value, HostError> {
    install_with_context(false, false, "")
}

pub fn install_with_context(
    is_super_admin: bool,
    allow_major_upgrade: bool,
    device_id: &str,
) -> Result<Value, HostError> {
    crate::server_config::block_control_plane_if_disallowed(
        &crate::server_config::official_server_url(),
    )?;
    if is_store_managed_install() {
        return Err(HostError::new("UPDATE_MANAGED_BY_STORE", STORE_MANAGED_MESSAGE));
    }
    clear_auto_download_failure();
    let job = {
        let mut guard = state_lock().lock().unwrap();
        if let Some(ref target_ver) = guard.latest_version {
            let cur_ver = current_platform_version();
            let decision = check_update_entitlement(
                &cur_ver,
                target_ver,
                is_super_admin,
                allow_major_upgrade,
                device_id,
            );
            if !decision.allowed {
                guard.major_upgrade_blocked = true;
                guard.entitled_major_version = decision.entitled_major_version;
                guard.update_available = false;
                guard.state = "major_upgrade_blocked".to_owned();
                guard.error_code = Some("MAJOR_UPGRADE_NOT_ENTITLED".to_owned());
                guard.message = decision.reason.clone();
                guard.updated_at = now_millis();
                return Err(HostError::new("MAJOR_UPGRADE_NOT_ENTITLED", decision.reason));
            }
        }
        if guard.state == "downloading"
            || guard.state == "verifying"
            || guard.state == "restarting"
        {
            return Ok(serde_json::to_value(&*guard).unwrap_or_else(|_| json!({})));
        }
        if guard.state == "ready_to_restart"
            && guard.verified
            && guard.progress_percent == 100
            && guard.downloaded_bytes > 0
            && guard
                .staged_path
                .as_ref()
                .is_some_and(|p| Path::new(p).exists())
            && guard
                .install_script_path
                .as_ref()
                .is_some_and(|p| Path::new(p).exists())
        {
            return Ok(serde_json::to_value(&*guard).unwrap_or_else(|_| json!({})));
        }
        prepare_download_job(&mut guard, false)?
    };

    spawn_download_job(job);

    Ok(snapshot())
}

fn sha256_file_hex(path: &Path) -> Result<String, HostError> {
    let mut fh = File::open(path)
        .map_err(|_| HostError::new("UPDATE_IO_ERROR", "无法读取已下载更新包以计算校验值"))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = fh
            .read(&mut buf)
            .map_err(|_| HostError::new("UPDATE_IO_ERROR", "读取更新包计算校验值失败"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex_digest(&hasher.finalize()))
}

pub(crate) fn download_resumable_to_path(
    client: &Client,
    asset_url: &str,
    part_path: &Path,
    expected_size: u64,
    pause_check: impl Fn() -> bool,
    mut on_progress: impl FnMut(u64, u64),
) -> Result<(u64, Option<u64>, bool), HostError> {
    let existing = fs::metadata(part_path).map(|m| m.len()).unwrap_or(0);
    let want_resume = existing > 0 && (expected_size == 0 || existing < expected_size);
    let mut req = client.get(asset_url);
    if want_resume {
        req = req.header(reqwest::header::RANGE, format!("bytes={existing}-"));
    }
    let mut response = req
        .send()
        .map_err(|err| HostError::new("UPDATE_DOWNLOAD_FAILED", format!("下载更新包失败：{err}")))?;

    let status = response.status();
    if status == reqwest::StatusCode::RANGE_NOT_SATISFIABLE && existing > 0 && expected_size > 0 && existing == expected_size {
        return Ok((existing, Some(existing), false));
    }
    if !status.is_success() {
        return Err(HostError::new(
            "UPDATE_DOWNLOAD_HTTP",
            format!("下载安装包返回 HTTP {}", status.as_u16()),
        ));
    }

    let is_partial = want_resume && status == reqwest::StatusCode::PARTIAL_CONTENT;
    let resp_len = response.content_length().filter(|len| *len > 0);
    let (mut downloaded, content_length) = if is_partial {
        (existing, resp_len.map(|len| existing.saturating_add(len)))
    } else {
        (0u64, resp_len)
    };
    let total = content_length.unwrap_or(expected_size);
    if total > MAX_PACKAGE_BYTES {
        return Err(HostError::new("UPDATE_TOO_LARGE", "更新包大小超出安全上限"));
    }

    let mut file = if is_partial {
        OpenOptions::new()
            .write(true)
            .append(true)
            .open(part_path)
            .map_err(|_| HostError::new("UPDATE_IO_ERROR", "无法以续传模式打开更新缓存文件"))?
    } else {
        File::create(part_path)
            .map_err(|_| HostError::new("UPDATE_IO_ERROR", "无法写入下载的更新包"))?
    };

    let mut buffer = [0u8; 64 * 1024];
    loop {
        if pause_check() {
            let _ = file.flush();
            let _ = file.sync_all();
            return Ok((downloaded, content_length, true));
        }
        let count = response.read(&mut buffer).map_err(|err| {
            let _ = file.flush();
            HostError::new("UPDATE_DOWNLOAD_READ", format!("读取下载流失败：{err}"))
        })?;
        if count == 0 {
            break;
        }
        downloaded += count as u64;
        if downloaded > MAX_PACKAGE_BYTES {
            return Err(HostError::new("UPDATE_TOO_LARGE", "下载数据超出大小上限"));
        }
        file.write_all(&buffer[..count])
            .map_err(|_| HostError::new("UPDATE_IO_ERROR", "写入更新文件失败"))?;
        on_progress(downloaded, total.max(downloaded));
    }
    file.flush()
        .and_then(|_| file.sync_all())
        .map_err(|_| HostError::new("UPDATE_IO_ERROR", "刷新更新文件缓存失败"))?;
    Ok((downloaded, content_length, false))
}

fn run_download_and_stage(
    asset_name: &str,
    asset_url: &str,
    expected_size: u64,
    expected_sha256: Option<&str>,
    latest_version: &str,
    my_gen: u64,
) -> Result<(), HostError> {
    let update_dir = std::env::temp_dir()
        .join("mipo-qt-updater")
        .join(format!("v{latest_version}"));
    fs::create_dir_all(&update_dir)
        .map_err(|_| HostError::new("UPDATE_IO_ERROR", "无法创建临时更新目录"))?;

    let part_path = update_dir.join(format!("{asset_name}.part"));
    let artifact_path = update_dir.join(asset_name);

    let mut routes: Vec<(Client, String)> = Vec::new();
    let proxy = crate::platform_util::detect_system_http_proxy();
    if proxy.is_some() {
        routes.push((http_client(600)?, asset_url.to_owned()));
    }
    let direct = build_updater_http_client(Some(900), None, true)?;
    routes.push((direct.clone(), asset_url.to_owned()));
    #[cfg(feature = "commercial-sync")]
    for mirror_url in crate::commercial_endpoints::official_cdn_mirror_urls(asset_url) {
        routes.push((direct.clone(), mirror_url));
    }

    let mut download_result: Result<(u64, Option<u64>, bool), HostError> = Err(HostError::new(
        "UPDATE_DOWNLOAD_FAILED",
        "无法下载更新包，请检查网络后重试",
    ));
    'route_loop: for (route_client, route_url) in routes {
        let mut zero_progress_retries = 0u8;
        for _leg in 0..16u8 {
            let before = fs::metadata(&part_path).map(|m| m.len()).unwrap_or(0);
            match download_resumable_to_path(
                &route_client,
                &route_url,
                &part_path,
                expected_size,
                || PAUSE_REQUESTED.load(Ordering::SeqCst) || DOWNLOAD_GEN.load(Ordering::SeqCst) != my_gen,
                |dl, total| {
                    let percent = dl
                        .saturating_mul(100)
                        .checked_div(total)
                        .map_or(50, |pct| pct.min(99) as u8);
                    let mut guard = state_lock().lock().unwrap();
                    if guard.state == "downloading" {
                        guard.downloaded_bytes = dl;
                        guard.total_bytes = total;
                        guard.progress_percent = percent;
                        guard.message = format!(
                            "正在下载 {asset_name}（{:.1} MB / {:.1} MB）…",
                            dl as f64 / (1024.0 * 1024.0),
                            total.max(dl) as f64 / (1024.0 * 1024.0)
                        );
                        guard.updated_at = now_millis();
                    }
                },
            ) {
                Ok((dl, cl, paused)) => {
                    if paused || expected_size == 0 || dl >= expected_size {
                        download_result = Ok((dl, cl, paused));
                        break 'route_loop;
                    }
                    // Partial short read — resume if progress was made
                    if dl > before {
                        zero_progress_retries = 0;
                        continue;
                    }
                    zero_progress_retries += 1;
                    if zero_progress_retries >= 3 {
                        download_result = Err(HostError::new("UPDATE_INCOMPLETE_DOWNLOAD", "更新包下载中断，正在切换路线重试"));
                        break;
                    }
                }
                Err(err) => {
                    let after = fs::metadata(&part_path).map(|m| m.len()).unwrap_or(0);
                    download_result = Err(err);
                    if PAUSE_REQUESTED.load(Ordering::SeqCst) || DOWNLOAD_GEN.load(Ordering::SeqCst) != my_gen {
                        break 'route_loop;
                    }
                    if after > before {
                        zero_progress_retries = 0;
                        std::thread::sleep(Duration::from_millis(600));
                        continue;
                    }
                    zero_progress_retries += 1;
                    if zero_progress_retries >= 2 {
                        break;
                    }
                    std::thread::sleep(Duration::from_secs(1));
                }
            }
        }
    }
    let (downloaded, content_length, paused) = download_result?;

    if PAUSE_REQUESTED.load(Ordering::SeqCst) {
        let mut guard = state_lock().lock().unwrap();
        let total = content_length.unwrap_or(expected_size).max(downloaded);
        guard.state = "paused".to_owned();
        guard.downloaded_bytes = downloaded;
        guard.total_bytes = total;
        guard.progress_percent = downloaded
            .saturating_mul(100)
            .checked_div(total)
            .map_or(0, |pct| pct.min(99) as u8);
        guard.message = format!(
            "已暂停下载 {asset_name}（{:.1} MB / {:.1} MB），点击「继续下载」可断点续传",
            downloaded as f64 / (1024.0 * 1024.0),
            total as f64 / (1024.0 * 1024.0)
        );
        guard.updated_at = now_millis();
        return Ok(());
    }
    if paused || DOWNLOAD_GEN.load(Ordering::SeqCst) != my_gen {
        return Ok(());
    }

    fs::rename(&part_path, &artifact_path)
        .map_err(|_| HostError::new("UPDATE_IO_ERROR", "无法完成更新包落盘"))?;
    let total = content_length.unwrap_or(expected_size).max(downloaded);

    {
        let mut guard = state_lock().lock().unwrap();
        guard.state = "verifying".to_owned();
        guard.downloaded_bytes = downloaded;
        guard.total_bytes = total;
        guard.progress_percent = 99;
        guard.message = "正在校验 SHA-256 完整性与签名…".to_owned();
        guard.updated_at = now_millis();
    }

    let actual_sha256 = sha256_file_hex(&artifact_path)?;
    if let Err(err) = validate_downloaded_artifact(
        &artifact_path,
        asset_name,
        downloaded,
        content_length,
        expected_size,
        &actual_sha256,
        expected_sha256,
    ) {
        let _ = fs::remove_dir_all(&update_dir);
        return Err(err);
    }

    let script_path = match stage_platform_installer(&update_dir, &artifact_path) {
        Ok(path) => path,
        Err(err) => {
            let _ = fs::remove_dir_all(&update_dir);
            return Err(err);
        }
    };

    if DOWNLOAD_GEN.load(Ordering::SeqCst) != my_gen {
        let _ = fs::remove_dir_all(&update_dir);
        return Ok(());
    }

    let mut guard = state_lock().lock().unwrap();
    guard.verified = true;
    guard.state = "ready_to_restart".to_owned();
    guard.progress_percent = 100;
    guard.downloaded_bytes = downloaded;
    guard.total_bytes = total;
    guard.sha256 = Some(actual_sha256);
    guard.staged_path = Some(artifact_path.to_string_lossy().into_owned());
    guard.install_script_path = Some(script_path.to_string_lossy().into_owned());
    guard.message = format!("v{latest_version} 更新已就绪，退出软件或无操作 10 分钟后将自动重启更新，也可立即重启");
    guard.updated_at = now_millis();
    Ok(())
}

