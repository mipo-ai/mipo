//! Persistent server routing configuration with permanent official-server preservation,
//! official control plane separation, standalone offline edition lock, and strict per-server isolation.
//!
//! Product Editions & Modes:
//! 1. Standard Edition (`MIPO_EDITION=standard`, default Cargo features) — strictly 2 server modes:
//!    - Official Server (`official`, default): Must connect & sign in to the official server.
//!      Once signed in, offline read/write is allowed for 30 days (`OFFLINE_GRACE_DAYS`), after
//!      which re-signing in to the official server is required. Includes App Market & Skill Market.
//!    - Custom Server (`custom`, admin-enabled or Ed25519 one-time buyout): User business data is
//!      100% stored on & synced with the user's custom server (same 30-day offline grace against
//!      the custom server). Official server remains permanently built-in strictly as the Control
//!      Plane (licensing, major-version update control, optional separately-paid markets — ZERO
//!      user business data transmitted to the official server). Base custom-server buyout excludes
//!      both App Market & Skill Market unless separately purchased/granted.
//! 2. Standalone Offline Memory Edition (`--features offline-edition`):
//!    - Permanently locked to `local_only` pure local AI memory mode: zero network calls, zero
//!      30-day re-login limit, NO custom server configuration, NO App Market, NO Skill Market.
//!
//! Security & Isolation invariants:
//! - The official server URL is permanently preserved and NEVER cleared.
//! - All user business data calls go through `block_if_disallowed(target_url)`, which hard-blocks
//!   the official host in `custom` mode and ALL hosts in `offline-edition` or `manual_offline`.
//! - Control-plane calls (updater, license verification, paid markets when entitled) go through
//!   `block_control_plane_if_disallowed(target_url)`, which allows official control-plane access
//!   in `custom` mode while hard-blocking ALL network calls in `offline-edition` / `manual_offline`.
//! - Each server scope gets an isolated SQLCipher DB, store cache, outbox, and license store.

use crate::error::HostError;
use crate::store;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const IS_OFFLINE_EDITION: bool = cfg!(feature = "offline-edition");

pub const MODE_OFFICIAL: &str = "official";
pub const MODE_CUSTOM: &str = "custom";
pub const MODE_LOCAL_ONLY: &str = "local_only";

pub const POLICY_OFFICIAL_ONLY: &str = "official_only";
pub const POLICY_CUSTOM_SERVER: &str = "custom_server";
pub const POLICY_OFFLINE_EDITION: &str = "offline_edition";

pub const OFFLINE_GRACE_DAYS: i64 = 30;
pub const OFFLINE_GRACE_MS: i64 = OFFLINE_GRACE_DAYS * 24 * 60 * 60 * 1000;

/// Compile-time edition check (with test-only env hook so unit tests can exercise both editions).
pub fn is_offline_edition() -> bool {
    #[cfg(test)]
    {
        if std::env::var("MIPO_TEST_OFFLINE_EDITION")
            .is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        {
            return true;
        }
    }
    IS_OFFLINE_EDITION
}

pub fn edition_name() -> &'static str {
    if is_offline_edition() {
        "offline"
    } else {
        "standard"
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ServerConfig {
    /// Official server URL — permanently preserved and NEVER cleared.
    pub official_server: String,
    /// Active routing mode: `"official"` or `"custom"` in Standard Edition;
    /// permanently `"local_only"` in Standalone Offline Memory Edition.
    pub mode: String,
    /// Optional user-configured custom server URL (used when `mode == "custom"`).
    #[serde(default)]
    pub custom_server: Option<String>,
    /// User-chosen intentional offline toggle (stops remote calls without deleting mode).
    #[serde(default)]
    pub manual_offline: bool,
    /// Server-side informational entitlement mirror (final offline authority is the
    /// verified Ed25519 signed license in `license.rs`, not this boolean alone).
    #[serde(default)]
    pub allow_custom_server: bool,
    /// Separate paid App Market add-on mirror.
    #[serde(default)]
    pub allow_app_market: bool,
    /// Separate paid Skill Market add-on mirror.
    #[serde(default)]
    pub allow_skill_market: bool,
    /// Admin-controlled permission allowing buyout accounts to upgrade across major versions.
    #[serde(default)]
    pub allow_major_upgrade: bool,
    /// Global switch controlling whether App Market is open to all clients (including signed-out users).
    #[serde(default)]
    pub show_app_market_all: bool,
    #[serde(default)]
    pub entitlement_updated_at: i64,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            official_server: official_server_url(),
            mode: if is_offline_edition() {
                MODE_LOCAL_ONLY.to_owned()
            } else {
                MODE_OFFICIAL.to_owned()
            },
            custom_server: None,
            manual_offline: false,
            allow_custom_server: false,
            allow_app_market: false,
            allow_skill_market: false,
            allow_major_upgrade: false,
            show_app_market_all: false,
            entitlement_updated_at: 0,
        }
    }
}

/// Global (overseas) official API server.
pub fn official_global_server_url() -> String {
    #[cfg(feature = "commercial-sync")]
    {
        crate::commercial_endpoints::official_global_server_url()
    }
    #[cfg(not(feature = "commercial-sync"))]
    {
        String::new()
    }
}

/// Mainland China domestic official API server (Cloudflare edge route).
pub fn official_cn_server_url() -> String {
    #[cfg(feature = "commercial-sync")]
    {
        crate::commercial_endpoints::official_cn_server_url()
    }
    #[cfg(not(feature = "commercial-sync"))]
    {
        String::new()
    }
}

#[derive(Debug, Clone)]
struct OfficialRouteState {
    is_china: bool,
    use_failover: bool,
    last_probed_ms: i64,
    last_failed_probe_ms: i64,
}

static OFFICIAL_ROUTE: OnceLock<RwLock<OfficialRouteState>> = OnceLock::new();
static OFFICIAL_PROBE_IN_FLIGHT: AtomicBool = AtomicBool::new(false);
const OFFICIAL_REGION_PROBE_TTL_MS: i64 = 10 * 60 * 1000;

pub(crate) fn is_china_timezone_name(raw: &str) -> bool {
    let lower = raw.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    lower.contains("asia/shanghai")
        || lower.contains("asia/chongqing")
        || lower.contains("asia/chungking")
        || lower.contains("asia/harbin")
        || lower.contains("asia/urumqi")
        || lower == "prc"
        || lower.ends_with("/prc")
        || lower == "china standard time"
        || lower.contains("中国标准时间")
}

#[cfg(target_os = "windows")]
fn detect_windows_china_hint() -> bool {
    #[repr(C)]
    struct SystemTimeWin {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }
    #[repr(C)]
    struct TimeZoneInformation {
        bias: i32,
        standard_name: [u16; 32],
        standard_date: SystemTimeWin,
        standard_bias: i32,
        daylight_name: [u16; 32],
        daylight_date: SystemTimeWin,
        daylight_bias: i32,
    }
    unsafe extern "system" {
        fn GetTimeZoneInformation(lp_time_zone_information: *mut TimeZoneInformation) -> u32;
        fn GetUserDefaultLocaleName(lp_locale_name: *mut u16, cch_locale_name: i32) -> i32;
    }
    let mut tzi = std::mem::MaybeUninit::<TimeZoneInformation>::zeroed();
    let tz_ok = unsafe { GetTimeZoneInformation(tzi.as_mut_ptr()) } != u32::MAX;
    if tz_ok {
        let tzi = unsafe { tzi.assume_init() };
        let end = tzi
            .standard_name
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(tzi.standard_name.len());
        let name = String::from_utf16_lossy(&tzi.standard_name[..end]);
        if is_china_timezone_name(&name) {
            return true;
        }
        // UTC+8 (Bias == -480 minutes) combined with zh-CN user locale strongly indicates mainland China.
        if tzi.bias == -480 {
            let mut loc = [0u16; 85];
            let len = unsafe { GetUserDefaultLocaleName(loc.as_mut_ptr(), loc.len() as i32) };
            if len > 1 {
                let locale = String::from_utf16_lossy(&loc[..(len as usize - 1)]).to_ascii_lowercase();
                if locale == "zh-cn" || locale.starts_with("zh-hans-cn") {
                    return true;
                }
            }
        }
    }
    false
}

fn detect_system_china_hint() -> bool {
    if let Ok(tz) = std::env::var("TZ")
        && is_china_timezone_name(&tz)
    {
        return true;
    }
    #[cfg(unix)]
    {
        if let Ok(link) = fs::read_link("/etc/localtime")
            && is_china_timezone_name(&link.to_string_lossy())
        {
            return true;
        }
        if let Ok(tz_file) = fs::read_to_string("/etc/timezone")
            && is_china_timezone_name(&tz_file)
        {
            return true;
        }
    }
    #[cfg(target_os = "windows")]
    {
        if detect_windows_china_hint() {
            return true;
        }
    }
    false
}

fn official_route_state() -> &'static RwLock<OfficialRouteState> {
    OFFICIAL_ROUTE.get_or_init(|| {
        let initial_china = if cfg!(test) {
            false
        } else {
            detect_system_china_hint()
        };
        RwLock::new(OfficialRouteState {
            is_china: initial_china,
            use_failover: false,
            last_probed_ms: 0,
            last_failed_probe_ms: 0,
        })
    })
}

pub fn parse_cf_trace_country(body: &str) -> Option<String> {
    for line in body.lines() {
        if let Some(raw) = line.trim().strip_prefix("loc=") {
            let code = raw.trim().to_ascii_uppercase();
            if code.len() == 2
                && code.bytes().all(|b| b.is_ascii_alphabetic())
                && code != "XX"
                && code != "T1"
            {
                return Some(code);
            }
        }
    }
    None
}

pub fn select_official_url_for_region(is_china: bool, use_failover: bool) -> String {
    if (is_china && !use_failover) || (!is_china && use_failover) {
        official_cn_server_url()
    } else {
        official_global_server_url()
    }
}

#[allow(dead_code)]
pub fn current_official_region() -> &'static str {
    let is_china = official_route_state()
        .read()
        .map(|s| s.is_china)
        .unwrap_or(false);
    if is_china { "cn" } else { "global" }
}

pub fn official_server_url() -> String {
    let (is_china, use_failover) = official_route_state()
        .read()
        .map(|s| (s.is_china, s.use_failover))
        .unwrap_or((false, false));
    select_official_url_for_region(is_china, use_failover)
}

fn has_dev_account_server_override() -> bool {
    crate::hardening::allow_dev_env_overrides()
        && std::env::var("MIPO_ACCOUNT_SERVER_URL")
            .or_else(|_| std::env::var("MIPO_ACCOUNT_SERVER"))
            .is_ok_and(|v| !v.trim().is_empty())
}

/// Resolves any official server URL (`api`, `api2`, `accounts`) to the active
/// region-selected official endpoint when running in Standard Edition official mode.
/// Custom servers and explicit dev overrides are returned unchanged.
pub fn resolve_effective_server_url(server: &str) -> String {
    if is_offline_edition() || has_dev_account_server_override() {
        return server.to_owned();
    }
    if load().mode == MODE_OFFICIAL && is_official_host(server) {
        return official_server_url();
    }
    server.to_owned()
}

/// Returns the sibling official API endpoint (`api2` <-> `api`) for transparent
/// automatic failover if the primary official endpoint has a transport or 5xx error.
pub fn alternate_official_server_url(server: &str) -> Option<String> {
    if is_offline_edition() || has_dev_account_server_override() {
        return None;
    }
    if load().mode != MODE_OFFICIAL || !is_official_host(server) {
        return None;
    }
    let host = url_host_lower(server)?;
    let cn_url = official_cn_server_url();
    let global_url = official_global_server_url();
    let cn_host = url_host_lower(&cn_url).unwrap_or_default();
    if host == cn_host {
        Some(global_url)
    } else {
        Some(cn_url)
    }
}

/// Record that `failed_server` failed while its sibling succeeded so subsequent calls
/// avoid repeated timeouts until the next scheduled region probe.
pub fn mark_official_failover(failed_server: &str) {
    let Some(failed_host) = url_host_lower(failed_server) else {
        return;
    };
    let cn_host = url_host_lower(&official_cn_server_url()).unwrap_or_default();
    let global_host = url_host_lower(&official_global_server_url()).unwrap_or_default();
    if let Ok(mut guard) = official_route_state().write() {
        let primary_is_cn = guard.is_china;
        if (primary_is_cn && failed_host == cn_host)
            || (!primary_is_cn && failed_host == global_host)
        {
            guard.use_failover = true;
            guard.last_probed_ms = now_ms();
        } else if (primary_is_cn && failed_host == global_host)
            || (!primary_is_cn && failed_host == cn_host)
        {
            guard.use_failover = false;
            guard.last_probed_ms = now_ms();
        }
    }
}

/// Probes Cloudflare's authoritative `/cdn-cgi/trace` (`loc=CN`) and `/healthz`
/// to confirm whether this user's network path is in Mainland China (`api2`) or
/// overseas (`api`), with automatic failover if the preferred host is unreachable.
/// Never runs in Offline Buyout Edition, custom server mode, or unit tests.
pub fn probe_official_region_if_needed(http: &reqwest::blocking::Client) {
    if cfg!(test)
        || is_offline_edition()
        || has_dev_account_server_override()
        || load().mode != MODE_OFFICIAL
    {
        return;
    }
    let now = now_ms();
    const OFFICIAL_REGION_FAIL_COOLDOWN_MS: i64 = 30_000;
    if let Ok(guard) = official_route_state().read() {
        if guard.last_probed_ms > 0
            && now.saturating_sub(guard.last_probed_ms) < OFFICIAL_REGION_PROBE_TTL_MS
        {
            return;
        }
        if guard.last_failed_probe_ms > 0
            && now.saturating_sub(guard.last_failed_probe_ms) < OFFICIAL_REGION_FAIL_COOLDOWN_MS
        {
            return;
        }
    }
    if OFFICIAL_PROBE_IN_FLIGHT
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }

    let cn_base = official_cn_server_url();
    let global_base = official_global_server_url();
    let probe_timeout = Duration::from_secs(2);

    let mut detected_country: Option<String> = None;
    let trace_url = format!("{}/cdn-cgi/trace", cn_base.trim_end_matches('/'));
    if let Ok(resp) = http.get(&trace_url).timeout(probe_timeout).send()
        && resp.status().is_success()
        && let Ok(text) = resp.text()
    {
        detected_country = parse_cf_trace_country(&text);
    }

    let health_ok = |base: &str| -> (bool, Option<String>) {
        let url = format!("{}/healthz", base.trim_end_matches('/'));
        match http.get(&url).timeout(probe_timeout).send() {
            Ok(resp) if resp.status().is_success() => {
                let country = resp
                    .json::<Value>()
                    .ok()
                    .and_then(|v| v.get("country").and_then(Value::as_str).map(|s| s.to_ascii_uppercase()));
                (true, country)
            }
            _ => (false, None),
        }
    };

    let mut is_china = match detected_country.as_deref() {
        Some("CN") => true,
        Some(_) => false,
        None => detect_system_china_hint(),
    };

    let mut any_ok = detected_country.is_some();
    let mut use_failover = false;
    if is_china {
        let (cn_ok, cn_country) = health_ok(&cn_base);
        any_ok |= cn_ok;
        if detected_country.is_none()
            && let Some(c) = cn_country
        {
            is_china = c == "CN";
        }
        if is_china && !cn_ok {
            let (global_ok, _) = health_ok(&global_base);
            any_ok |= global_ok;
            if global_ok {
                use_failover = true;
            }
        }
    } else {
        let (global_ok, global_country) = health_ok(&global_base);
        any_ok |= global_ok;
        if detected_country.is_none()
            && let Some(c) = global_country
            && c == "CN"
        {
            is_china = true;
            let (cn_ok, _) = health_ok(&cn_base);
            any_ok |= cn_ok;
            use_failover = !cn_ok;
        } else if !global_ok {
            let (cn_ok, _) = health_ok(&cn_base);
            any_ok |= cn_ok;
            if cn_ok {
                use_failover = true;
            }
        }
    }

    // Never poison the 10-minute probe cache when every endpoint probe failed;
    // instead record a short 30-second cooldown so offline startups/restores fail fast.
    if let Ok(mut guard) = official_route_state().write() {
        if any_ok {
            guard.is_china = is_china;
            guard.use_failover = use_failover;
            guard.last_probed_ms = now_ms();
            guard.last_failed_probe_ms = 0;
        } else {
            guard.last_failed_probe_ms = now_ms();
        }
    }
    OFFICIAL_PROBE_IN_FLIGHT.store(false, Ordering::Release);
}

#[cfg(test)]
pub fn set_official_region_for_tests(is_china: bool, use_failover: bool) {
    if let Ok(mut guard) = official_route_state().write() {
        guard.is_china = is_china;
        guard.use_failover = use_failover;
        guard.last_probed_ms = now_ms();
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

fn config_path() -> PathBuf {
    store::browser_data_home().join("server-config.json")
}

const SERVER_CONFIG_DOMAIN: &[u8] = b"mipo-server-config-v2\0";

static CONFIG_CACHE: OnceLock<Mutex<Option<(PathBuf, ServerConfig)>>> = OnceLock::new();

fn cache() -> &'static Mutex<Option<(PathBuf, ServerConfig)>> {
    CONFIG_CACHE.get_or_init(|| Mutex::new(None))
}

#[cfg(test)]
pub fn clear_cache_for_tests() {
    if let Ok(mut guard) = cache().lock() {
        *guard = None;
    }
}

fn sanitize(mut cfg: ServerConfig) -> ServerConfig {
    // Official server MUST ALWAYS be preserved internally and never cleared.
    cfg.official_server = official_server_url();
    // Manual offline toggle has been removed; offline mode is strictly automatic on network failure.
    cfg.manual_offline = false;
    cfg.custom_server = cfg
        .custom_server
        .as_deref()
        .and_then(|raw| normalize_custom_server_url(raw).ok())
        .filter(|url| !(is_offline_edition() && is_official_host(url)));
    if is_offline_edition() {
        // Offline Buyout Edition: supports pure local (`local_only`) AND custom self-hosted (`custom`)
        // with NO backend configuration required; NEVER connects to the official server.
        if !matches!(cfg.mode.as_str(), MODE_LOCAL_ONLY | MODE_CUSTOM) {
            cfg.mode = MODE_LOCAL_ONLY.to_owned();
        }
        if cfg.mode == MODE_CUSTOM && cfg.custom_server.is_none() {
            cfg.mode = MODE_LOCAL_ONLY.to_owned();
        }
        return cfg;
    }
    // Standard Edition: strictly 2 modes (`official` | `custom`).
    if !matches!(cfg.mode.as_str(), MODE_OFFICIAL | MODE_CUSTOM) {
        cfg.mode = MODE_OFFICIAL.to_owned();
    }
    if cfg.mode == MODE_CUSTOM && cfg.custom_server.is_none() {
        cfg.mode = MODE_OFFICIAL.to_owned();
    }
    cfg
}

pub fn load() -> ServerConfig {
    let path = config_path();
    if let Ok(guard) = cache().lock()
        && let Some((cached_path, cached_cfg)) = guard.as_ref()
        && cached_path == &path
    {
        return sanitize(cached_cfg.clone());
    }
    let mut needs_migration = false;
    let loaded = fs::read_to_string(&path)
        .ok()
        .and_then(|raw| {
            if crate::hardening::is_sealed_envelope(&raw) {
                let plain = crate::hardening::open_hardware_bound(SERVER_CONFIG_DOMAIN, &raw).ok()?;
                let text = String::from_utf8(plain.to_vec()).ok()?;
                serde_json::from_str::<ServerConfig>(&text).ok()
            } else {
                needs_migration = true;
                serde_json::from_str::<ServerConfig>(&raw).ok()
            }
        })
        .map(sanitize)
        .unwrap_or_default();
    if let Ok(mut guard) = cache().lock() {
        *guard = Some((path, loaded.clone()));
    }
    if needs_migration {
        let _ = save(&loaded);
    }
    loaded
}

pub fn save(cfg: &ServerConfig) -> Result<ServerConfig, HostError> {
    let clean = sanitize(cfg.clone());
    let path = config_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|_| HostError::new("IO_ERROR", "Unable to create server config directory"))?;
        store::restrict_dir_pub(parent);
    }
    let serialized = serde_json::to_string_pretty(&clean)?;
    let sealed = crate::hardening::seal_hardware_bound(SERVER_CONFIG_DOMAIN, serialized.as_bytes())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, format!("{sealed}\n"))
        .map_err(|_| HostError::new("IO_ERROR", "Unable to write server configuration"))?;
    store::restrict_file_pub(&tmp);
    #[cfg(windows)]
    if path.exists() {
        let _ = fs::remove_file(&path);
    }
    fs::rename(&tmp, &path)
        .map_err(|_| HostError::new("IO_ERROR", "Unable to persist server configuration"))?;
    store::restrict_file_pub(&path);
    if let Ok(mut guard) = cache().lock() {
        *guard = Some((path, clean.clone()));
    }
    Ok(clean)
}

pub fn update_entitlements(
    allow_custom_server: bool,
    allow_app_market: bool,
    allow_skill_market: bool,
    allow_major_upgrade: bool,
) {
    let mut cfg = load();
    if cfg.allow_custom_server == allow_custom_server
        && cfg.allow_app_market == allow_app_market
        && cfg.allow_skill_market == allow_skill_market
        && cfg.allow_major_upgrade == allow_major_upgrade
        && cfg.entitlement_updated_at > 0
    {
        return;
    }
    cfg.allow_custom_server = allow_custom_server;
    cfg.allow_app_market = allow_app_market;
    cfg.allow_skill_market = allow_skill_market;
    cfg.allow_major_upgrade = allow_major_upgrade;
    cfg.entitlement_updated_at = now_ms();
    let _ = save(&cfg);
}

pub fn update_global_market_policy(show_app_market_all: bool) {
    let mut cfg = load();
    if cfg.show_app_market_all == show_app_market_all {
        return;
    }
    cfg.show_app_market_all = show_app_market_all;
    let _ = save(&cfg);
}

/// Clear active-account session privilege flags on sign-out so Account A's
/// server-config entitlements never leak into signed-out or Account B sessions.
pub fn clear_session_entitlements() {
    let mut cfg = load();
    if !cfg.allow_custom_server
        && !cfg.allow_app_market
        && !cfg.allow_skill_market
        && !cfg.allow_major_upgrade
    {
        return;
    }
    cfg.allow_custom_server = false;
    cfg.allow_app_market = false;
    cfg.allow_skill_market = false;
    cfg.allow_major_upgrade = false;
    cfg.entitlement_updated_at = now_ms();
    let _ = save(&cfg);
}

#[allow(dead_code)]
pub fn update_entitlement(allow_custom_server: bool) {
    let cfg = load();
    update_entitlements(
        allow_custom_server,
        cfg.allow_app_market,
        cfg.allow_skill_market,
        cfg.allow_major_upgrade,
    );
}

pub fn is_local_only() -> bool {
    load().mode == MODE_LOCAL_ONLY
}

pub fn is_manual_offline() -> bool {
    false
}

/// Whether user business data transmission to the official server is silenced.
/// True in `custom` mode (official stays strictly as control plane) or Offline Edition.
pub fn is_official_silenced() -> bool {
    if is_offline_edition() {
        return true;
    }
    load().mode == MODE_CUSTOM
}

/// Whether the official Control Plane (updates, license authority, separately-purchased markets)
/// is allowed to communicate with official endpoints.
#[allow(dead_code)]
pub fn is_control_plane_silenced() -> bool {
    is_offline_edition()
}

/// Stable per-server isolation identifier used to separate SQLCipher databases,
/// sync outboxes, offline accounts, and licenses across servers.
pub fn current_scope_id() -> String {
    let cfg = load();
    scope_id_for_mode(&cfg.mode, cfg.custom_server.as_deref())
}

pub fn scope_id_for_mode(mode: &str, custom_server: Option<&str>) -> String {
    match mode {
        MODE_LOCAL_ONLY => MODE_LOCAL_ONLY.to_owned(),
        MODE_CUSTOM => {
            let normalized = custom_server
                .unwrap_or_default()
                .trim()
                .trim_end_matches('/')
                .to_ascii_lowercase();
            let digest = Sha256::digest(normalized.as_bytes());
            let hex: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
            format!("custom-{hex}")
        }
        _ => MODE_OFFICIAL.to_owned(),
    }
}

/// Machine-universal pure-local offline SQLCipher database path (Decision 1A).
/// Never bound to a cloud `sync.owner` and always accessible signed-out or under any account.
pub fn local_vault_db_path() -> PathBuf {
    store::configured_vault_dir().join("vault-local.db")
}

/// Per-account isolated cloud sync SQLCipher database path (Decision 1A).
/// Prevents `SyncOwnerMismatch` and cross-account cloud data leaks when switching accounts.
pub fn vault_db_path_for_account(scope_id: &str, user_id: i64) -> PathBuf {
    let base = store::configured_vault_dir();
    if user_id <= 0 {
        return local_vault_db_path();
    }
    let clean_scope = if scope_id.trim().is_empty() {
        MODE_OFFICIAL
    } else {
        scope_id.trim()
    };
    base.join(format!("vault-acct-{clean_scope}-{user_id}.db"))
}

/// Isolated SQLCipher vault database path for the current server scope.
/// - `"official"` preserves legacy `vault.db` path lookup for backward compatibility.
/// - `"local_only"` (Offline Edition) uses `vault-local_only.db`.
/// - Each custom server gets its own `vault-custom-<hash>.db`.
pub fn vault_db_path_for_scope(scope_id: &str) -> PathBuf {
    let base = store::configured_vault_dir();
    if scope_id == MODE_OFFICIAL {
        base.join("vault.db")
    } else {
        base.join(format!("vault-{scope_id}.db"))
    }
}

pub fn active_server_url() -> Result<Option<String>, HostError> {
    let cfg = load();
    match cfg.mode.as_str() {
        MODE_LOCAL_ONLY => Ok(None),
        MODE_CUSTOM => {
            let url = cfg.custom_server.ok_or_else(|| {
                HostError::new(
                    "SERVER_URL_INVALID",
                    "Custom server mode is enabled without a custom server URL",
                )
            })?;
            Ok(Some(url))
        }
        _ => {
            if is_offline_edition() {
                return Ok(None);
            }
            if crate::hardening::allow_dev_env_overrides()
                && let Ok(env_url) = std::env::var("MIPO_ACCOUNT_SERVER_URL")
                    .or_else(|_| std::env::var("MIPO_ACCOUNT_SERVER"))
                && !env_url.trim().is_empty()
            {
                return Ok(Some(normalize_custom_server_url(&env_url)?));
            }
            Ok(Some(cfg.official_server))
        }
    }
}

pub(crate) fn url_host_lower(url: &str) -> Option<String> {
    reqwest::Url::parse(url.trim())
        .ok()
        .and_then(|u| u.host_str().map(|h| h.to_ascii_lowercase()))
}

pub fn is_official_host(target_url: &str) -> bool {
    #[cfg(feature = "commercial-sync")]
    {
        let Some(host) = url_host_lower(target_url) else {
            return false;
        };
        crate::commercial_endpoints::is_official_host(&host)
    }
    #[cfg(not(feature = "commercial-sync"))]
    {
        let _ = target_url;
        false
    }
}

/// Hard network gate for USER BUSINESS DATA (memories, tasks, skills sync, auth, relay).
/// Executed BEFORE DNS lookup, socket connect, or HTTP/WS send.
/// - Offline Buyout Edition: NEVER contacts the official host; blocks all traffic in `local_only`
///   and allows the user's configured self-hosted server in `custom` mode.
/// - Standard Edition: blocks official host in `custom` mode.
pub fn block_if_disallowed(target_url: &str) -> Result<(), HostError> {
    let cfg = load();
    if is_offline_edition() {
        if is_official_host(target_url) {
            return Err(HostError::new(
                "OFFICIAL_SERVER_SILENCED",
                "离线买断版不连接官方服务器，仅支持本地离线或自建服务器",
            ));
        }
        if cfg.mode == MODE_LOCAL_ONLY {
            return Err(HostError::new(
                "LOCAL_ONLY_MODE",
                "当前处于纯本地离线模式，已禁用远端网络传输",
            ));
        }
        return Ok(());
    }
    if cfg.mode == MODE_CUSTOM && is_official_host(target_url) {
        return Err(HostError::new(
            "OFFICIAL_SERVER_SILENCED",
            "已切换至自建服务器；业务数据仅传输至自建服务器",
        ));
    }
    Ok(())
}

/// Network gate for OFFICIAL CONTROL PLANE requests ONLY (software updates, license checks,
/// and App/Skill Market catalogs). Hard-blocked in Offline Buyout Edition.
pub fn block_control_plane_if_disallowed(_target_url: &str) -> Result<(), HostError> {
    if is_offline_edition() {
        return Err(HostError::new(
            "EDITION_UNSUPPORTED",
            "离线买断版不包含应用商店、技能商店或在线控制平面功能",
        ));
    }
    Ok(())
}

pub fn is_local_or_lan_host(host: &str) -> bool {
    let lower = host.trim().to_ascii_lowercase();
    if matches!(lower.as_str(), "localhost" | "127.0.0.1" | "[::1]" | "::1")
        || lower.ends_with(".local")
        || lower.ends_with(".lan")
        || lower.ends_with(".internal")
    {
        return true;
    }
    let unbracketed = lower.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = unbracketed.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => {
                let o = v4.octets();
                v4.is_loopback()
                    || o[0] == 10
                    || (o[0] == 172 && (16..=31).contains(&o[1]))
                    || (o[0] == 192 && o[1] == 168)
                    || (o[0] == 169 && o[1] == 254)
            }
            IpAddr::V6(v6) => {
                v6.is_loopback() || (v6.segments()[0] & 0xfe00) == 0xfc00
            }
        };
    }
    false
}

pub fn normalize_custom_server_url(raw: &str) -> Result<String, HostError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(HostError::new(
            "SERVER_URL_INVALID",
            "Server URL is required",
        ));
    }
    let parsed = reqwest::Url::parse(trimmed)
        .map_err(|_| HostError::new("SERVER_URL_INVALID", "Invalid server URL"))?;
    let host = parsed.host_str().unwrap_or_default();
    let allow_insecure_env = crate::hardening::allow_dev_env_overrides()
        && std::env::var("MIPO_ALLOW_INSECURE_HTTP")
            .is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
    let scheme_ok = parsed.scheme() == "https"
        || (parsed.scheme() == "http" && (is_local_or_lan_host(host) || allow_insecure_env));
    if host.is_empty()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
        || !scheme_ok
    {
        return Err(HostError::new(
            "SERVER_URL_INVALID",
            "请使用 HTTPS 地址，或使用本机/局域网 HTTP 地址（如 http://127.0.0.1:8787）",
        ));
    }
    let mut normalized = parsed.to_string();
    if !normalized.ends_with('/') {
        normalized.push('/');
    }
    Ok(normalized)
}

/// Custom server authorization:
/// - Offline Buyout Edition: ALWAYS `true` (buyout — no backend configuration needed!).
/// - Standard Edition: requires backend authorization (`allow_custom_server`), Ed25519
///   signed license (`custom_server` scope), super-admin role, or dev/test override.
pub fn can_configure_custom_server(
    is_super_admin: bool,
    device_id: &str,
    is_offline: bool,
) -> bool {
    if is_offline_edition() {
        return true;
    }
    if is_super_admin || load().allow_custom_server {
        return true;
    }
    if crate::hardening::allow_dev_env_overrides()
        && std::env::var("MIPO_ALLOW_CUSTOM_SERVER")
            .is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
    {
        return true;
    }
    let scope_id = current_scope_id();
    crate::license::has_valid_scope("custom_server", &scope_id, device_id, is_offline)
        || crate::license::has_valid_scope("pro", &scope_id, device_id, is_offline)
}

/// App Market download/install/use entitlement for paid sub-apps (v3.1.0):
/// - Free sub-apps (`billing_mode == "free"`) can be downloaded/installed/used by anyone
///   when App Market is open (`is_app_market_open`).
/// - Paid sub-apps (`one_time` / `buyout`) require a verified main perpetual buyout license
///   (`pro` / `app_market`), a dedicated per-subapp license (`subapp:<app_id>`), or super-admin.
pub fn can_access_app_market(
    is_super_admin: bool,
    account_allow_app_market: bool,
    device_id: &str,
    is_offline: bool,
) -> bool {
    if is_offline_edition() {
        return false;
    }
    if is_super_admin || account_allow_app_market {
        return true;
    }
    let scope_id = current_scope_id();
    crate::license::has_valid_scope("app_market", &scope_id, device_id, is_offline)
        || crate::license::has_valid_scope("pro", &scope_id, device_id, is_offline)
}

/// Whether the App Market entrance itself is open & visible to this client (v3.1.0):
/// - Controlled by global switch (`show_app_market_all`, works even when signed out),
///   per-user switch (`user_allow_app_market`), active perpetual/sub-app license, or super-admin.
pub fn is_app_market_open(
    is_super_admin: bool,
    user_allow_app_market: bool,
    device_id: &str,
    is_offline: bool,
) -> bool {
    if is_offline_edition() {
        return false;
    }
    if is_super_admin || user_allow_app_market || load().show_app_market_all {
        return true;
    }
    let scope_id = current_scope_id();
    crate::license::has_valid_scope("app_market", &scope_id, device_id, is_offline)
        || crate::license::has_valid_scope("pro", &scope_id, device_id, is_offline)
        || !crate::license::unlocked_subapps(&scope_id, device_id, is_offline).is_empty()
}

/// Whether this device is entitled to download, install, update, and run a specific sub-app (v3.1.0):
/// - `free`: always allowed when App Market is supported.
/// - `one_time` / `buyout`: requires super-admin, main buyout license (`pro`/`app_market`),
///   or a dedicated single-subapp activation key (`subapp:<app_id>`).
#[cfg(test)]
pub fn can_use_subapp(
    app_id: &str,
    billing_mode: &str,
    is_super_admin: bool,
    device_id: &str,
    is_offline: bool,
) -> bool {
    if is_offline_edition() {
        return false;
    }
    if is_super_admin || billing_mode == "free" {
        return true;
    }
    let scope_id = current_scope_id();
    crate::license::has_subapp_license(app_id, &scope_id, device_id, is_offline)
}

/// Skill Market visibility & entitlement (v3.0.0):
/// Completely free and open to every user without requiring login or a paid license.
pub fn can_access_skill_market(
    _is_super_admin: bool,
    _account_allow_skill_market: bool,
    _device_id: &str,
    _is_offline: bool,
) -> bool {
    !is_offline_edition()
}

/// Whether cross-major-version upgrades are permitted on a one-time buyout license.
pub fn can_major_upgrade(
    is_super_admin: bool,
    account_allow_major_upgrade: bool,
    device_id: &str,
    is_offline: bool,
) -> bool {
    if is_offline_edition() {
        return false;
    }
    if is_super_admin || account_allow_major_upgrade || load().allow_major_upgrade {
        return true;
    }
    let scope_id = current_scope_id();
    crate::license::has_valid_scope("major_upgrade", &scope_id, device_id, is_offline)
}

pub fn effective_server_policy(
    is_super_admin: bool,
    device_id: &str,
    is_offline: bool,
) -> &'static str {
    if is_offline_edition() {
        POLICY_OFFLINE_EDITION
    } else if can_configure_custom_server(is_super_admin, device_id, is_offline) {
        POLICY_CUSTOM_SERVER
    } else {
        POLICY_OFFICIAL_ONLY
    }
}

pub fn to_status_json(
    is_super_admin: bool,
    account_allow_app_market: bool,
    account_allow_skill_market: bool,
    account_allow_major_upgrade: bool,
    device_id: &str,
    is_offline: bool,
) -> Value {
    let cfg = load();
    let scope_id = current_scope_id();
    let offline_ed = is_offline_edition();
    let custom_licensed = !offline_ed
        && crate::license::has_valid_scope("custom_server", &scope_id, device_id, is_offline);
    let can_configure = can_configure_custom_server(is_super_admin, device_id, is_offline);
    let allow_app_market =
        can_access_app_market(is_super_admin, account_allow_app_market, device_id, is_offline);
    let app_market_open =
        is_app_market_open(is_super_admin, account_allow_app_market, device_id, is_offline);
    let unlocked_subapps = crate::license::unlocked_subapps(&scope_id, device_id, is_offline);
    let allow_skill_market =
        can_access_skill_market(is_super_admin, account_allow_skill_market, device_id, is_offline);
    let allow_major_upgrade =
        can_major_upgrade(is_super_admin, account_allow_major_upgrade, device_id, is_offline);
    let entitled_major_version =
        crate::license::entitled_major_version_cap(&scope_id, device_id, is_offline);
    let server_policy = effective_server_policy(is_super_admin, device_id, is_offline);
    let active_server = if offline_ed {
        String::new()
    } else {
        match cfg.mode.as_str() {
            MODE_CUSTOM => cfg.custom_server.clone().unwrap_or_default(),
            _ => active_server_url().ok().flatten().unwrap_or_default(),
        }
    };
    json!({
        "edition": edition_name(),
        "isOfflineEdition": offline_ed,
        "mode": cfg.mode,
        "scopeId": scope_id,
        "customServer": cfg.custom_server.unwrap_or_default(),
        "activeServer": if cfg.mode == MODE_CUSTOM { active_server } else { String::new() },
        "serverPolicy": server_policy,
        "offlineGraceDays": if offline_ed { -1 } else { OFFLINE_GRACE_DAYS },
        "allowCustomServer": can_configure,
        "customServerLicensed": custom_licensed,
        "canConfigureCustomServer": can_configure,
        "allowAppMarket": allow_app_market,
        "showAppMarketAll": cfg.show_app_market_all,
        "appMarketOpen": app_market_open,
        "unlockedSubApps": unlocked_subapps,
        "allowSkillMarket": allow_skill_market,
        "allowMajorUpgrade": allow_major_upgrade,
        "entitledMajorVersion": entitled_major_version,
        "entitlementUpdatedAt": cfg.entitlement_updated_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[cfg(feature = "commercial-sync")]
    #[test]
    fn standard_two_mode_isolates_business_data_while_keeping_official_control_plane() {
        let dir = tempdir().unwrap();
        unsafe {
            std::env::set_var("MIPO_BROWSER_USER_DATA", dir.path());
            std::env::remove_var("MIPO_TEST_OFFLINE_EDITION");
        }
        clear_cache_for_tests();

        let initial = load();
        assert_eq!(initial.mode, MODE_OFFICIAL);
        assert_eq!(current_scope_id(), "official");
        assert!(block_if_disallowed(&initial.official_server).is_ok());
        // App Market download/install requires license or admin; Skill Market is completely free (v3.0.0)!
        assert!(!can_access_app_market(false, false, "dev-1", false));
        assert!(can_access_skill_market(false, false, "dev-1", false));
        assert!(can_access_app_market(true, false, "dev-1", false));
        assert!(can_access_skill_market(true, false, "dev-1", false));

        // Switching to custom mode:
        // 1. Official server URL is permanently preserved.
        // 2. Business data to official host is HARD BLOCKED (`OFFICIAL_SERVER_SILENCED`).
        // 3. Official Control Plane (`block_control_plane_if_disallowed`) remains active for updates/licensing!
        // 4. Both App Market & Skill Market are EXCLUDED by default in custom mode!
        let custom_saved = save(&ServerConfig {
            official_server: String::new(),
            mode: MODE_CUSTOM.to_owned(),
            custom_server: Some("http://192.168.1.50:8787".to_owned()),
            manual_offline: false,
            allow_custom_server: true,
            allow_app_market: false,
            allow_skill_market: false,
            allow_major_upgrade: false,
            show_app_market_all: false,
            entitlement_updated_at: 123,
        })
        .unwrap();
        assert_eq!(custom_saved.official_server, official_server_url());
        let custom_scope = current_scope_id();
        assert!(custom_scope.starts_with("custom-"));
        assert_ne!(
            vault_db_path_for_scope("official"),
            vault_db_path_for_scope(&custom_scope)
        );
        assert_eq!(
            block_if_disallowed(&official_server_url()).unwrap_err().code,
            "OFFICIAL_SERVER_SILENCED"
        );
        assert!(block_if_disallowed("http://192.168.1.50:8787/v1/me").is_ok());
        assert!(block_control_plane_if_disallowed(&official_server_url()).is_ok());
        assert!(!can_access_app_market(false, false, "dev-1", false));
        assert!(can_access_skill_market(false, false, "dev-1", false));
        // App Market download/use requires grant/license; Skill Market stays free:
        assert!(can_access_app_market(false, true, "dev-1", false));
        assert!(can_access_skill_market(false, false, "dev-1", false));

        // Verify server-config.json on disk is hardware-bound AEAD ciphertext (zero plaintext flags/URLs).
        let raw_on_disk = fs::read_to_string(config_path()).expect("saved config exists");
        assert!(crate::hardening::is_sealed_envelope(&raw_on_disk));
        assert!(!raw_on_disk.contains("allowCustomServer"));
        assert!(!raw_on_disk.contains("192.168.1.50"));

        // Standard edition NEVER allows `local_only` mode (normalizes back to `official`)
        // and manual_offline is permanently disabled (offline is strictly automatic on network failure).
        let normalized = save(&ServerConfig {
            mode: MODE_LOCAL_ONLY.to_owned(),
            manual_offline: true,
            ..custom_saved.clone()
        })
        .unwrap();
        assert_eq!(normalized.mode, MODE_OFFICIAL);
        assert!(!normalized.manual_offline);
        assert!(!is_manual_offline());

        // Offline Buyout Edition supports pure local (`local_only`) AND custom self-hosted (`custom`)
        // without backend authorization, while ALWAYS blocking the official host and both markets!
        unsafe {
            std::env::set_var("MIPO_TEST_OFFLINE_EDITION", "1");
        }
        clear_cache_for_tests();
        let offline_cfg = load();
        assert_eq!(offline_cfg.mode, MODE_LOCAL_ONLY);
        assert!(is_local_only());
        assert_eq!(current_scope_id(), "local_only");
        assert!(can_configure_custom_server(false, "dev-1", true));
        assert!(!can_access_app_market(true, true, "dev-1", true));
        assert!(!can_access_skill_market(true, true, "dev-1", true));
        assert_eq!(
            block_if_disallowed(&official_server_url()).unwrap_err().code,
            "OFFICIAL_SERVER_SILENCED"
        );
        assert_eq!(
            block_if_disallowed("http://192.168.1.50:8787/v1/me").unwrap_err().code,
            "LOCAL_ONLY_MODE"
        );
        // Switching Offline Buyout Edition to user's self-hosted server works without backend grant,
        // while still strictly blocking official server and control plane!
        let offline_custom = save(&ServerConfig {
            mode: MODE_CUSTOM.to_owned(),
            custom_server: Some("http://192.168.1.50:8787".to_owned()),
            ..offline_cfg
        })
        .unwrap();
        assert_eq!(offline_custom.mode, MODE_CUSTOM);
        assert!(!is_local_only());
        assert!(current_scope_id().starts_with("custom-"));
        assert!(block_if_disallowed("http://192.168.1.50:8787/v1/me").is_ok());
        assert_eq!(
            block_if_disallowed(&official_server_url()).unwrap_err().code,
            "OFFICIAL_SERVER_SILENCED"
        );
        assert_eq!(
            block_control_plane_if_disallowed(&official_server_url())
                .unwrap_err()
                .code,
            "EDITION_UNSUPPORTED"
        );

        unsafe {
            std::env::remove_var("MIPO_TEST_OFFLINE_EDITION");
            std::env::remove_var("MIPO_MEMORY_HOME");
            std::env::remove_var("MIPO_BROWSER_USER_DATA");
        }
        clear_cache_for_tests();
    }
}
