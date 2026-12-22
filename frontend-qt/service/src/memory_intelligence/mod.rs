//! MIPO Memory Intelligence API (`mipo.memory.intel.v1`) & Provider Router.
//!
//! Architecture:
//! - Apache-2.0 Open Core ships `BasicMemoryProvider`, `SidecarMemoryProvider`,
//!   `MemoryIntelligenceRouter`, and Host-unified `governance` (proposals +
//!   pre-mutation revision snapshots + revert).
//! - Commercial Pro sidecars (`tier = "pro"`) require a valid Ed25519 license
//!   entitlement (`memory_intelligence_pro` or legacy unified `pro`) AND pass
//!   process/slice isolation boundaries.
//! - Whenever an external provider is missing, unlicensed, fails integrity or
//!   version checks, times out, or crashes, calls seamlessly fall back to the
//!   always-free `BasicMemoryProvider`.

#![allow(dead_code)]

pub mod basic;
#[cfg(test)]
pub mod benchmark;
pub mod governance;
pub mod protocol;
pub mod sidecar_client;

use crate::capabilities::current_build_target;
use crate::license;
use basic::BasicMemoryProvider;
use protocol::*;
use serde::Serialize;
use serde_json::{Value, json};
use sidecar_client::{SidecarConfig, SidecarMemoryProvider, load_signed_provider_manifest};
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

pub trait MemoryIntelligenceProvider: Send + Sync {
    fn capabilities(&self) -> ProviderCapabilities;
    fn capture_analyze(&self, req: &CaptureAnalyzeRequest) -> Result<CaptureAnalyzeResponse, String>;
    fn deduplicate(&self, req: &DeduplicateRequest) -> Result<DeduplicateResponse, String>;
    fn propose_merge(&self, req: &ProposeMergeRequest) -> Result<ProposeMergeResponse, String>;
    fn detect_conflict(&self, req: &DetectConflictRequest) -> Result<DetectConflictResponse, String>;
    fn rank_recall(&self, req: &RankRecallRequest) -> Result<RankRecallResponse, String>;
    fn evaluate_memory(&self, req: &EvaluateMemoryRequest) -> Result<EvaluateMemoryResponse, String>;
    fn extract_experience(
        &self,
        req: &ExtractExperienceRequest,
    ) -> Result<ExtractExperienceResponse, String>;
    fn evaluate_outcome(&self, req: &EvaluateOutcomeRequest) -> Result<EvaluateOutcomeResponse, String>;
    fn suggest_skill(&self, req: &SuggestSkillRequest) -> Result<SuggestSkillResponse, String>;
    fn evolve_skill(&self, req: &EvolveSkillRequest) -> Result<EvolveSkillResponse, String>;
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RouterExecutionMeta {
    pub protocol: String,
    pub provider_id: String,
    pub tier: String,
    pub fallback_used: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fallback_reason: Option<String>,
}

pub const ENTITY_RECALL_TELEMETRY: &str = "memory_recall_telemetry";

#[derive(Clone, Debug, PartialEq, Eq)]
struct CachedSidecarKey {
    bin_path: PathBuf,
    expected_sha256: Option<String>,
    manifest_path: Option<PathBuf>,
    require_signed: bool,
    tier: String,
}

struct CachedSidecarEntry {
    key: CachedSidecarKey,
    provider: Arc<SidecarMemoryProvider>,
    manifest_verified: bool,
    manifest_key_id: Option<String>,
}

static CACHED_SIDECAR: OnceLock<Mutex<Option<CachedSidecarEntry>>> = OnceLock::new();
static RECALL_HISTORY: OnceLock<Mutex<VecDeque<Value>>> = OnceLock::new();

fn cached_sidecar_pool() -> &'static Mutex<Option<CachedSidecarEntry>> {
    CACHED_SIDECAR.get_or_init(|| Mutex::new(None))
}

fn recall_history_pool() -> &'static Mutex<VecDeque<Value>> {
    RECALL_HISTORY.get_or_init(|| Mutex::new(VecDeque::with_capacity(50)))
}

fn evict_cached_sidecar() {
    if let Ok(mut guard) = cached_sidecar_pool().lock() {
        *guard = None;
    }
}

fn default_external_provider_filename() -> &'static str {
    if cfg!(windows) {
        "mipo-memory-pro.exe"
    } else {
        "mipo-memory-pro"
    }
}

fn discover_provider_binary_and_manifest() -> (Option<PathBuf>, Option<PathBuf>, bool) {
    let bin_env = std::env::var("MIPO_MEMORY_INTEL_PROVIDER_BIN")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    let manifest_env = std::env::var("MIPO_MEMORY_INTEL_PROVIDER_MANIFEST")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);

    if let Some(raw) = bin_env {
        if raw.eq_ignore_ascii_case("none") || raw.eq_ignore_ascii_case("disabled") {
            return (None, None, false);
        }
        let bin = PathBuf::from(raw);
        let companion_manifest = manifest_env.or_else(|| {
            bin.parent()
                .map(|p| p.join("provider-manifest.json"))
                .filter(|p| p.is_file())
        });
        return (Some(bin), companion_manifest, true);
    }

    let name = default_external_provider_filename();
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(exe_dir) = exe.parent()
    {
        candidates.push(exe_dir.join("providers").join(name));
        if let Some(contents_dir) = exe_dir.parent() {
            candidates.push(contents_dir.join("Resources").join("providers").join(name));
        }
    }
    for cand in candidates {
        if cand.is_file() {
            let companion = manifest_env.or_else(|| {
                cand.parent()
                    .map(|p| p.join("provider-manifest.json"))
                    .filter(|p| p.is_file())
            });
            return (Some(cand), companion, false);
        }
    }
    (None, None, false)
}

pub struct MemoryIntelligenceRouter {
    basic: BasicMemoryProvider,
    sidecar: Option<Arc<SidecarMemoryProvider>>,
    sidecar_tier: String,
    pro_binary_configured: bool,
    pro_binary_name: Option<String>,
    pro_entitled: bool,
    manifest_verified: bool,
    manifest_key_id: Option<String>,
    init_error: Option<String>,
}

impl MemoryIntelligenceRouter {
    pub fn basic_only() -> Self {
        Self {
            basic: BasicMemoryProvider,
            sidecar: None,
            sidecar_tier: "basic".to_owned(),
            pro_binary_configured: false,
            pro_binary_name: None,
            pro_entitled: false,
            manifest_verified: false,
            manifest_key_id: None,
            init_error: None,
        }
    }

    /// Initializes the router for a given license scope & device. Reuses a warm
    /// cached sidecar process across calls while validating protocol, SHA-256,
    /// optional Ed25519 manifest, and license entitlements.
    pub fn from_env(scope_id: &str, device_id: &str, is_offline: bool) -> Self {
        let pro_entitled = license::has_memory_intelligence_pro(scope_id, device_id, is_offline);
        let (bin_opt, manifest_path_opt, _explicit_env) = discover_provider_binary_and_manifest();
        let sha_raw = std::env::var("MIPO_MEMORY_INTEL_PROVIDER_SHA256")
            .ok()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
        let tier = std::env::var("MIPO_MEMORY_INTEL_PROVIDER_TIER")
            .ok()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| matches!(s.as_str(), "pro" | "third_party"))
            .unwrap_or_else(|| "pro".to_owned());
        let require_signed = std::env::var("MIPO_MEMORY_INTEL_REQUIRE_SIGNED")
            .ok()
            .is_some_and(|v| matches!(v.trim(), "1" | "true" | "yes"));

        let Some(bin_path) = bin_opt else {
            return Self {
                basic: BasicMemoryProvider,
                sidecar: None,
                sidecar_tier: "basic".to_owned(),
                pro_binary_configured: false,
                pro_binary_name: None,
                pro_entitled,
                manifest_verified: false,
                manifest_key_id: None,
                init_error: None,
            };
        };

        let bin_name = bin_path
            .file_name()
            .and_then(|n| n.to_str())
            .map(ToOwned::to_owned);
        let is_pro = tier == "pro";
        if is_pro && !pro_entitled {
            return Self {
                basic: BasicMemoryProvider,
                sidecar: None,
                sidecar_tier: "basic".to_owned(),
                pro_binary_configured: bin_path.is_file(),
                pro_binary_name: bin_name,
                pro_entitled,
                manifest_verified: false,
                manifest_key_id: None,
                init_error: Some("PRO_LICENSE_NOT_ENTITLED".to_owned()),
            };
        }

        let cache_key = CachedSidecarKey {
            bin_path: bin_path.clone(),
            expected_sha256: sha_raw.clone(),
            manifest_path: manifest_path_opt.clone(),
            require_signed,
            tier: tier.clone(),
        };
        if let Ok(mut guard) = cached_sidecar_pool().lock()
            && let Some(entry) = guard.as_ref()
            && entry.key == cache_key
        {
            if entry.provider.is_alive() {
                let caps = entry.provider.capabilities();
                return Self {
                    basic: BasicMemoryProvider,
                    sidecar: Some(Arc::clone(&entry.provider)),
                    sidecar_tier: caps.tier,
                    pro_binary_configured: true,
                    pro_binary_name: bin_name,
                    pro_entitled,
                    manifest_verified: entry.manifest_verified,
                    manifest_key_id: entry.manifest_key_id.clone(),
                    init_error: None,
                };
            }
            *guard = None;
        }

        let mut cfg = SidecarConfig::with_binary(&bin_path);
        cfg.expected_sha256 = sha_raw;
        cfg.tier = tier;
        cfg.require_signed_manifest = require_signed;
        let mut manifest_key_id = None;
        let mut manifest_verified = false;
        if let Some(ref mp) = manifest_path_opt {
            match load_signed_provider_manifest(mp) {
                Ok(parsed) => {
                    manifest_key_id = Some(parsed.key_id.clone());
                    cfg.signed_manifest = Some(parsed);
                    manifest_verified = true;
                }
                Err(err) => {
                    return Self {
                        basic: BasicMemoryProvider,
                        sidecar: None,
                        sidecar_tier: "basic".to_owned(),
                        pro_binary_configured: bin_path.is_file(),
                        pro_binary_name: bin_name,
                        pro_entitled,
                        manifest_verified: false,
                        manifest_key_id: None,
                        init_error: Some(err),
                    };
                }
            }
        }

        let binary_present = cfg.binary_path.is_file();
        match SidecarMemoryProvider::spawn(cfg) {
            Ok(sidecar) => {
                let actual_tier = sidecar.capabilities().tier;
                let arc = Arc::new(sidecar);
                if let Ok(mut guard) = cached_sidecar_pool().lock() {
                    *guard = Some(CachedSidecarEntry {
                        key: cache_key,
                        provider: Arc::clone(&arc),
                        manifest_verified,
                        manifest_key_id: manifest_key_id.clone(),
                    });
                }
                Self {
                    basic: BasicMemoryProvider,
                    sidecar: Some(arc),
                    sidecar_tier: actual_tier,
                    pro_binary_configured: binary_present,
                    pro_binary_name: bin_name,
                    pro_entitled,
                    manifest_verified,
                    manifest_key_id,
                    init_error: None,
                }
            }
            Err(err) => Self {
                basic: BasicMemoryProvider,
                sidecar: None,
                sidecar_tier: "basic".to_owned(),
                pro_binary_configured: binary_present,
                pro_binary_name: bin_name,
                pro_entitled,
                manifest_verified: false,
                manifest_key_id: None,
                init_error: Some(err),
            },
        }
    }

    pub fn with_sidecar_config(config: SidecarConfig, pro_entitled: bool) -> Self {
        let bin_name = config
            .binary_path
            .file_name()
            .and_then(|n| n.to_str())
            .map(ToOwned::to_owned);
        let is_pro = config.tier == "pro";
        if is_pro && !pro_entitled {
            return Self {
                basic: BasicMemoryProvider,
                sidecar: None,
                sidecar_tier: "basic".to_owned(),
                pro_binary_configured: config.binary_path.is_file(),
                pro_binary_name: bin_name,
                pro_entitled,
                manifest_verified: false,
                manifest_key_id: None,
                init_error: Some("PRO_LICENSE_NOT_ENTITLED".to_owned()),
            };
        }
        let binary_present = config.binary_path.is_file();
        let m_key = config.signed_manifest.as_ref().map(|m| m.key_id.clone());
        let m_has = config.signed_manifest.is_some();
        match SidecarMemoryProvider::spawn(config.clone()) {
            Ok(sidecar) => {
                let actual_tier = sidecar.capabilities().tier;
                Self {
                    basic: BasicMemoryProvider,
                    sidecar: Some(Arc::new(sidecar)),
                    sidecar_tier: actual_tier,
                    pro_binary_configured: binary_present,
                    pro_binary_name: bin_name,
                    pro_entitled,
                    manifest_verified: m_has,
                    manifest_key_id: m_key,
                    init_error: None,
                }
            }
            Err(err) => Self {
                basic: BasicMemoryProvider,
                sidecar: None,
                sidecar_tier: "basic".to_owned(),
                pro_binary_configured: binary_present,
                pro_binary_name: bin_name,
                pro_entitled,
                manifest_verified: false,
                manifest_key_id: None,
                init_error: Some(err),
            },
        }
    }

    pub(crate) fn with_sidecar_instance(sidecar: Result<SidecarMemoryProvider, String>, pro_entitled: bool) -> Self {
        match sidecar {
            Ok(sc) => {
                let caps = sc.capabilities();
                if caps.tier == "pro" && !pro_entitled {
                    return Self {
                        basic: BasicMemoryProvider,
                        sidecar: None,
                        sidecar_tier: "basic".to_owned(),
                        pro_binary_configured: true,
                        pro_binary_name: None,
                        pro_entitled,
                        manifest_verified: false,
                        manifest_key_id: None,
                        init_error: Some("PRO_LICENSE_NOT_ENTITLED".to_owned()),
                    };
                }
                Self {
                    basic: BasicMemoryProvider,
                    sidecar: Some(Arc::new(sc)),
                    sidecar_tier: caps.tier,
                    pro_binary_configured: true,
                    pro_binary_name: None,
                    pro_entitled,
                    manifest_verified: false,
                    manifest_key_id: None,
                    init_error: None,
                }
            }
            Err(err) => Self {
                basic: BasicMemoryProvider,
                sidecar: None,
                sidecar_tier: "basic".to_owned(),
                pro_binary_configured: false,
                pro_binary_name: None,
                pro_entitled,
                manifest_verified: false,
                manifest_key_id: None,
                init_error: Some(err),
            },
        }
    }

    pub fn active_capabilities(&self) -> ProviderCapabilities {
        if let Some(ref sc) = self.sidecar {
            sc.capabilities()
        } else {
            self.basic.capabilities()
        }
    }

    pub fn status_json(&self) -> Value {
        let caps = self.active_capabilities();
        let basic_caps = self.basic.capabilities();
        json!({
            "protocol": PROTOCOL_VERSION,
            "protocolMajor": PROTOCOL_MAJOR,
            "protocolCompatible": is_compatible_protocol(&caps),
            "buildTarget": current_build_target().as_str(),
            "activeProvider": caps,
            "basicProvider": basic_caps,
            "basicAvailable": true,
            "proBinaryAvailable": self.pro_binary_configured,
            "proBinaryName": self.pro_binary_name,
            "proEntitled": self.pro_entitled,
            "manifestVerified": self.manifest_verified,
            "manifestKeyId": self.manifest_key_id,
            "fallbackActive": self.sidecar.is_none(),
            "fallbackReason": self.init_error,
            "licenseMode": if self.pro_entitled { "licensed_pro_perpetual_or_grant" } else { "open_core_basic" },
        })
    }

    fn route<T, F, B>(&self, external_fn: F, basic_fn: B) -> Result<(T, RouterExecutionMeta), String>
    where
        F: FnOnce(&SidecarMemoryProvider) -> Result<T, String>,
        B: FnOnce(&BasicMemoryProvider) -> Result<T, String>,
    {
        if let Some(ref sc) = self.sidecar {
            match external_fn(sc) {
                Ok(out) => {
                    let caps = sc.capabilities();
                    return Ok((
                        out,
                        RouterExecutionMeta {
                            protocol: PROTOCOL_VERSION.to_owned(),
                            provider_id: caps.provider_id,
                            tier: self.sidecar_tier.clone(),
                            fallback_used: false,
                            fallback_reason: None,
                        },
                    ));
                }
                Err(err) => {
                    // Evict crashed/timed-out cached handle cleanly before fallback to Basic.
                    evict_cached_sidecar();
                    let out = basic_fn(&self.basic)?;
                    return Ok((
                        out,
                        RouterExecutionMeta {
                            protocol: PROTOCOL_VERSION.to_owned(),
                            provider_id: "mipo.basic".to_owned(),
                            tier: "basic".to_owned(),
                            fallback_used: true,
                            fallback_reason: Some(err),
                        },
                    ));
                }
            }
        }
        let out = basic_fn(&self.basic)?;
        Ok((
            out,
            RouterExecutionMeta {
                protocol: PROTOCOL_VERSION.to_owned(),
                provider_id: "mipo.basic".to_owned(),
                tier: "basic".to_owned(),
                fallback_used: self.init_error.is_some(),
                fallback_reason: self.init_error.clone(),
            },
        ))
    }

    pub fn rank_recall(&self, req: &RankRecallRequest) -> Result<(RankRecallResponse, RouterExecutionMeta), String> {
        self.route(|sc| sc.rank_recall(req), |b| b.rank_recall(req))
    }

    pub fn propose_merge(&self, req: &ProposeMergeRequest) -> Result<(ProposeMergeResponse, RouterExecutionMeta), String> {
        self.route(|sc| sc.propose_merge(req), |b| b.propose_merge(req))
    }

    pub fn detect_conflict(&self, req: &DetectConflictRequest) -> Result<(DetectConflictResponse, RouterExecutionMeta), String> {
        self.route(|sc| sc.detect_conflict(req), |b| b.detect_conflict(req))
    }

    pub fn evaluate_memory(&self, req: &EvaluateMemoryRequest) -> Result<(EvaluateMemoryResponse, RouterExecutionMeta), String> {
        self.route(|sc| sc.evaluate_memory(req), |b| b.evaluate_memory(req))
    }

    pub fn capture_analyze(&self, req: &CaptureAnalyzeRequest) -> Result<(CaptureAnalyzeResponse, RouterExecutionMeta), String> {
        self.route(|sc| sc.capture_analyze(req), |b| b.capture_analyze(req))
    }

    pub fn deduplicate(&self, req: &DeduplicateRequest) -> Result<(DeduplicateResponse, RouterExecutionMeta), String> {
        self.route(|sc| sc.deduplicate(req), |b| b.deduplicate(req))
    }

    pub fn extract_experience(&self, req: &ExtractExperienceRequest) -> Result<(ExtractExperienceResponse, RouterExecutionMeta), String> {
        self.route(|sc| sc.extract_experience(req), |b| b.extract_experience(req))
    }

    pub fn evaluate_outcome(&self, req: &EvaluateOutcomeRequest) -> Result<(EvaluateOutcomeResponse, RouterExecutionMeta), String> {
        self.route(|sc| sc.evaluate_outcome(req), |b| b.evaluate_outcome(req))
    }

    pub fn suggest_skill(&self, req: &SuggestSkillRequest) -> Result<(SuggestSkillResponse, RouterExecutionMeta), String> {
        self.route(|sc| sc.suggest_skill(req), |b| b.suggest_skill(req))
    }

    pub fn evolve_skill(&self, req: &EvolveSkillRequest) -> Result<(EvolveSkillResponse, RouterExecutionMeta), String> {
        self.route(|sc| sc.evolve_skill(req), |b| b.evolve_skill(req))
    }
}

fn map_engine_err(err: crate::sync::EngineError) -> crate::error::HostError {
    crate::error::HostError::new(&err.code, err.message)
}

/// Record bounded recall telemetry entry into the ring buffer + local vault entity
/// so Adaptive Recall inspection & history remain persistent offline without slowing hot recall.
pub fn record_recall_telemetry(vault: &crate::vault::SharedVault, account_id: &str, entry: Value) {
    if let Ok(mut pool) = recall_history_pool().lock() {
        pool.push_front(entry.clone());
        while pool.len() > 50 {
            pool.pop_back();
        }
    }
    let existing = crate::sync::local_mcp::load_universal_entity(
        vault,
        account_id,
        ENTITY_RECALL_TELEMETRY,
        "recent",
    )
    .ok()
    .flatten();
    let mut items: Vec<Value> = existing
        .and_then(|v| v.get("items").and_then(Value::as_array).cloned())
        .unwrap_or_default();
    items.insert(0, entry);
    items.truncate(50);
    let _ = crate::sync::local_mcp::save_universal_entity(
        vault,
        account_id,
        ENTITY_RECALL_TELEMETRY,
        "recent",
        false,
        &json!({ "items": items, "updated_at": crate::vault::store::now_ms() }),
    );
}

pub fn list_recall_telemetry(
    vault: &crate::vault::SharedVault,
    account_id: &str,
    limit: usize,
) -> Vec<Value> {
    let cap = limit.clamp(1, 50);
    if let Ok(Some(v)) = crate::sync::local_mcp::load_universal_entity(
        vault,
        account_id,
        ENTITY_RECALL_TELEMETRY,
        "recent",
    ) && let Some(arr) = v.get("items").and_then(Value::as_array)
    {
        return arr.iter().take(cap).cloned().collect();
    }
    recall_history_pool()
        .lock()
        .map(|p| p.iter().take(cap).cloned().collect())
        .unwrap_or_default()
}

/// Update `successes` / `failures` / `reinforced` on a local Vault memory record cleanly.
pub fn record_memory_feedback_local(
    vault: &crate::vault::SharedVault,
    server: &str,
    account_id: &str,
    device_id: &str,
    memory_id: &str,
    helpful: bool,
    note: &str,
) -> Result<Value, crate::sync::EngineError> {
    let Some(mut rec) = crate::sync::local_ops::local_memory_get(vault, account_id, memory_id)
        .map_err(crate::sync::to_engine_error)?
    else {
        return Err(crate::sync::EngineError::new(
            "NOT_FOUND",
            format!("Memory '{memory_id}' not found in local vault"),
        ));
    };
    let now = crate::vault::store::now_ms();
    if helpful {
        let prev = rec.get("successes").and_then(Value::as_i64).unwrap_or(0);
        let reinf = rec.get("reinforced").and_then(Value::as_i64).unwrap_or(0);
        rec["successes"] = json!(prev + 1);
        rec["reinforced"] = json!(reinf + 1);
    } else {
        let prev = rec.get("failures").and_then(Value::as_i64).unwrap_or(0);
        rec["failures"] = json!(prev + 1);
    }
    if !note.trim().is_empty() {
        rec["last_feedback_note"] = json!(note.trim());
    }
    rec["last_feedback_at"] = json!(now);
    rec["updated_at"] = json!(now);
    let body = rec
        .get("body")
        .or_else(|| rec.get("content"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let source_agent = rec
        .get("source_agent")
        .and_then(Value::as_str)
        .unwrap_or("mipo")
        .to_owned();
    let sync_payload = json!({
        "account_id": account_id,
        "device_id": device_id,
        "schema_version": crate::sync::SCHEMA_VERSION,
        "format": "mipo.memory.feedback.v1",
        "memory_id": memory_id,
        "helpful": helpful,
        "note": note.trim(),
        "record": rec,
    });
    let queued = crate::sync::local_mcp::persist_universal_memory_write(
        vault,
        server,
        account_id,
        "patch",
        memory_id,
        Some(&body),
        Some(&rec),
        Some(&source_agent),
        &sync_payload,
    )?;
    Ok(json!({
        "recorded": true,
        "memory_id": memory_id,
        "helpful": helpful,
        "record": rec,
        "queued": queued["queued"],
    }))
}

/// Best-effort post-write Intelligence hook invoked on `memory.save`: runs
/// `deduplicate` -> `propose_merge`, and `detect_conflict` over a bounded active window
/// of same-project/global records and persists novel `pending_review` proposals without
/// ever blocking or mutating existing records directly (pre-write `capture_analyze`
/// gating is enforced before persistence in `local_mcp.rs`).
pub fn run_save_intelligence_hooks(
    vault: &crate::vault::SharedVault,
    saved_record: &Value,
    scope_id: &str,
    device_id: &str,
    is_offline: bool,
    account_id: &str,
) -> usize {
    let Some(saved_id) = saved_record.get("id").and_then(Value::as_str) else {
        return 0;
    };
    let saved_project = saved_record
        .get("project")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let saved_slice = MemorySlice::from_record(saved_record, 2000);
    let Ok(all) = crate::sync::local_ops::local_memory_list_arc(vault, account_id, false) else {
        return 0;
    };
    let mut existing_slices: Vec<MemorySlice> = Vec::new();
    for rec in all.iter() {
        let rid = rec.get("id").and_then(Value::as_str).unwrap_or("");
        if rid.is_empty() || rid == saved_id {
            continue;
        }
        let status = rec.get("status").and_then(Value::as_str).unwrap_or("active");
        if matches!(status, "consolidated" | "historical" | "archived" | "reverted") {
            continue;
        }
        let rproj = rec.get("project").and_then(Value::as_str).unwrap_or("");
        if !saved_project.is_empty() && !rproj.is_empty() && rproj != saved_project {
            continue;
        }
        existing_slices.push(MemorySlice::from_record(rec, 2000));
        if existing_slices.len() >= 60 {
            break;
        }
    }
    if existing_slices.is_empty() {
        return 0;
    }

    let router = MemoryIntelligenceRouter::from_env(scope_id, device_id, is_offline);

    let mut pending_sigs: BTreeSet<(String, Vec<String>)> = governance::list_proposals(
        vault,
        account_id,
        Some("pending_review"),
    )
    .unwrap_or_default()
    .into_iter()
    .map(|p| {
        let mut ids = p.target_memory_ids;
        ids.sort();
        (p.kind, ids)
    })
    .collect();

    let mut created = 0usize;
    let mut focus_pool = vec![saved_slice.clone()];

    if let Ok((dedup_res, _)) = router.deduplicate(&DeduplicateRequest {
        candidate: saved_slice.clone(),
        existing: existing_slices.clone(),
    }) && !dedup_res.matches.is_empty()
    {
        for m in dedup_res.matches.iter().take(4) {
            if let Some(ex) = existing_slices.iter().find(|s| s.id == m.memory_id) {
                focus_pool.push(ex.clone());
            }
        }
    }

    if focus_pool.len() >= 2
        && let Ok((merge_res, _)) = router.propose_merge(&ProposeMergeRequest {
            project: saved_project.clone(),
            memories: focus_pool.clone(),
            max_proposals: 2,
        })
    {
        for p in merge_res.proposals {
            if !p.target_memory_ids.iter().any(|id| id == saved_id) {
                continue;
            }
            let mut key_ids = p.target_memory_ids.clone();
            key_ids.sort();
            if pending_sigs.insert((p.kind.clone(), key_ids))
                && governance::save_proposal(vault, account_id, p).is_ok()
            {
                created += 1;
            }
        }
    }

    let mut conflict_pool = vec![saved_slice];
    for s in existing_slices.into_iter().take(25) {
        conflict_pool.push(s);
    }
    if let Ok((conf_res, _)) = router.detect_conflict(&DetectConflictRequest {
        project: saved_project,
        memories: conflict_pool,
        max_proposals: 3,
    }) {
        for p in conf_res.proposals {
            if !p.target_memory_ids.iter().any(|id| id == saved_id) {
                continue;
            }
            let mut key_ids = p.target_memory_ids.clone();
            key_ids.sort();
            if pending_sigs.insert((p.kind.clone(), key_ids))
                && governance::save_proposal(vault, account_id, p).is_ok()
            {
                created += 1;
            }
        }
    }
    created
}

/// Host JSONL RPC dispatcher for Open Core `memory.intel.*` methods.
pub fn handle_host_rpc(
    method: &str,
    params: &Value,
    vault: &crate::vault::SharedVault,
    scope_id: &str,
    device_id: &str,
    is_offline: bool,
    account_id: &str,
    server: &str,
) -> Option<Result<Value, crate::error::HostError>> {
    let outcome = match method {
        "memory.intel.capabilities" => {
            let router = MemoryIntelligenceRouter::from_env(scope_id, device_id, is_offline);
            Ok(router.status_json())
        }
        "memory.intel.invoke" => (|| {
            let provider_method = params
                .get("providerMethod")
                .or_else(|| params.get("provider_method"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| crate::error::HostError::new("INVALID_INPUT", "providerMethod is required"))?;
            let sub_params = params.get("params").cloned().unwrap_or_else(|| json!({}));
            let router = MemoryIntelligenceRouter::from_env(scope_id, device_id, is_offline);
            match provider_method {
                METHOD_CAPABILITIES => Ok(json!({
                    "result": router.active_capabilities(),
                    "meta": {
                        "protocol": PROTOCOL_VERSION,
                        "provider_id": router.active_capabilities().provider_id,
                        "tier": router.active_capabilities().tier,
                        "fallback_used": false,
                    }
                })),
                METHOD_DEDUPLICATE => {
                    let req: DeduplicateRequest = serde_json::from_value(sub_params)
                        .map_err(|e| crate::error::HostError::new("INVALID_INPUT", e.to_string()))?;
                    let (res, meta) = router
                        .deduplicate(&req)
                        .map_err(|e| crate::error::HostError::new("INTEL_ERROR", e))?;
                    Ok(json!({ "result": res, "meta": meta }))
                }
                METHOD_PROPOSE_MERGE => {
                    let req: ProposeMergeRequest = serde_json::from_value(sub_params)
                        .map_err(|e| crate::error::HostError::new("INVALID_INPUT", e.to_string()))?;
                    let (res, meta) = router
                        .propose_merge(&req)
                        .map_err(|e| crate::error::HostError::new("INTEL_ERROR", e))?;
                    Ok(json!({ "result": res, "meta": meta }))
                }
                METHOD_DETECT_CONFLICT => {
                    let req: DetectConflictRequest = serde_json::from_value(sub_params)
                        .map_err(|e| crate::error::HostError::new("INVALID_INPUT", e.to_string()))?;
                    let (res, meta) = router
                        .detect_conflict(&req)
                        .map_err(|e| crate::error::HostError::new("INTEL_ERROR", e))?;
                    Ok(json!({ "result": res, "meta": meta }))
                }
                METHOD_RANK_RECALL => {
                    let req: RankRecallRequest = serde_json::from_value(sub_params)
                        .map_err(|e| crate::error::HostError::new("INVALID_INPUT", e.to_string()))?;
                    let (res, meta) = router
                        .rank_recall(&req)
                        .map_err(|e| crate::error::HostError::new("INTEL_ERROR", e))?;
                    Ok(json!({ "result": res, "meta": meta }))
                }
                METHOD_EVALUATE_MEMORY => {
                    let req: EvaluateMemoryRequest = serde_json::from_value(sub_params)
                        .map_err(|e| crate::error::HostError::new("INVALID_INPUT", e.to_string()))?;
                    let (res, meta) = router
                        .evaluate_memory(&req)
                        .map_err(|e| crate::error::HostError::new("INTEL_ERROR", e))?;
                    Ok(json!({ "result": res, "meta": meta }))
                }
                other => Err(crate::error::HostError::new(
                    "METHOD_NOT_FOUND",
                    format!("Unsupported read-only provider method: {other}"),
                )),
            }
        })(),
        "memory.intel.analyze" => (|| {
            let project = params
                .get("project")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_owned();
            let persist = params
                .get("persist")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let max_proposals = params
                .get("maxProposals")
                .or_else(|| params.get("max_proposals"))
                .and_then(Value::as_u64)
                .unwrap_or(20)
                .clamp(1, 50) as usize;

            let all = crate::sync::local_ops::local_memory_list_arc(vault, account_id, false)
                .map_err(|e| crate::error::HostError::new("VAULT_ERROR", e.to_string()))?;
            let slices: Vec<MemorySlice> = all
                .iter()
                .take(250)
                .map(|r| MemorySlice::from_record(r, 2000))
                .collect();

            let router = MemoryIntelligenceRouter::from_env(scope_id, device_id, is_offline);
            let (merge_res, merge_meta) = router
                .propose_merge(&ProposeMergeRequest {
                    project: project.clone(),
                    memories: slices.clone(),
                    max_proposals,
                })
                .map_err(|e| crate::error::HostError::new("INTEL_ERROR", e))?;
            let (conflict_res, conflict_meta) = router
                .detect_conflict(&DetectConflictRequest {
                    project,
                    memories: slices.clone(),
                    max_proposals,
                })
                .map_err(|e| crate::error::HostError::new("INTEL_ERROR", e))?;
            let now = crate::vault::store::now_ms();
            let (eval_res, _) = router
                .evaluate_memory(&EvaluateMemoryRequest {
                    memories: slices,
                    now_ms: now,
                })
                .map_err(|e| crate::error::HostError::new("INTEL_ERROR", e))?;

            let mut proposals = merge_res.proposals;
            proposals.extend(conflict_res.proposals);
            if persist {
                let mut saved = Vec::with_capacity(proposals.len());
                for p in proposals {
                    saved.push(governance::save_proposal(vault, account_id, p).map_err(map_engine_err)?);
                }
                proposals = saved;
            }
            Ok(json!({
                "proposals": proposals,
                "scores": eval_res.scores,
                "persisted": persist,
                "meta": {
                    "merge": merge_meta,
                    "conflict": conflict_meta,
                }
            }))
        })(),
        "memory.intel.proposals" => (|| {
            let status = params.get("status").and_then(Value::as_str);
            let items = governance::list_proposals(vault, account_id, status).map_err(map_engine_err)?;
            let enriched: Vec<Value> = items
                .into_iter()
                .map(|p| {
                    let mut obj = serde_json::to_value(&p).unwrap_or_else(|_| json!({}));
                    let targets: Vec<Value> = p
                        .target_memory_ids
                        .iter()
                        .filter_map(|tid| {
                            crate::sync::local_ops::local_memory_get(vault, account_id, tid)
                                .ok()
                                .flatten()
                                .map(|rec| serde_json::to_value(MemorySlice::from_record(&rec, 240)).unwrap_or(rec))
                        })
                        .collect();
                    obj["target_records"] = json!(targets);
                    obj
                })
                .collect();
            Ok(json!({ "proposals": enriched }))
        })(),
        "memory.intel.proposal.apply" => (|| {
            let proposal_id = params
                .get("proposalId")
                .or_else(|| params.get("proposal_id"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| crate::error::HostError::new("INVALID_INPUT", "proposalId is required"))?;
            let approved = params
                .get("approved")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let chosen = params
                .get("chosenActiveMemoryId")
                .or_else(|| params.get("chosen_active_memory_id"))
                .and_then(Value::as_str);
            governance::apply_proposal_with_choice(
                vault,
                server,
                account_id,
                device_id,
                proposal_id,
                approved,
                chosen,
            )
            .map_err(map_engine_err)
        })(),
        "memory.intel.proposal.keep_both" => (|| {
            let proposal_id = params
                .get("proposalId")
                .or_else(|| params.get("proposal_id"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| crate::error::HostError::new("INVALID_INPUT", "proposalId is required"))?;
            let note = params.get("note").and_then(Value::as_str).unwrap_or("");
            governance::keep_both_proposal(vault, server, account_id, device_id, proposal_id, note)
                .map_err(map_engine_err)
        })(),
        "memory.intel.proposal.dismiss" => (|| {
            let proposal_id = params
                .get("proposalId")
                .or_else(|| params.get("proposal_id"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| crate::error::HostError::new("INVALID_INPUT", "proposalId is required"))?;
            let note = params.get("note").and_then(Value::as_str).unwrap_or("");
            let prop = governance::dismiss_proposal(vault, account_id, proposal_id, note)
                .map_err(map_engine_err)?;
            Ok(json!({ "dismissed": true, "proposal": prop }))
        })(),
        "memory.intel.snapshots" => (|| {
            let items = governance::list_snapshots(vault, account_id).map_err(map_engine_err)?;
            Ok(json!({ "snapshots": items }))
        })(),
        "memory.intel.snapshot.revert" => (|| {
            let snapshot_id = params
                .get("snapshotId")
                .or_else(|| params.get("snapshot_id"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| crate::error::HostError::new("INVALID_INPUT", "snapshotId is required"))?;
            let force = params
                .get("force")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let confirmed_force = params
                .get("confirmedForce")
                .or_else(|| params.get("confirmed_force"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            governance::revert_snapshot(
                vault,
                server,
                account_id,
                device_id,
                snapshot_id,
                force,
                confirmed_force,
            )
            .map_err(map_engine_err)
        })(),
        "memory.intel.dashboard" => (|| {
            let router = MemoryIntelligenceRouter::from_env(scope_id, device_id, is_offline);
            let status = router.status_json();
            let all = crate::sync::local_ops::local_memory_list_arc(vault, account_id, false)
                .map_err(|e| crate::error::HostError::new("VAULT_ERROR", e.to_string()))?;
            let slices: Vec<MemorySlice> = all
                .iter()
                .take(250)
                .map(|r| MemorySlice::from_record(r, 1200))
                .collect();
            let by_id: HashMap<&str, &Value> = all
                .iter()
                .filter_map(|r| r.get("id").and_then(Value::as_str).map(|id| (id, r)))
                .collect();
            let now = crate::vault::store::now_ms();
            let (eval_res, _) = router
                .evaluate_memory(&EvaluateMemoryRequest {
                    memories: slices,
                    now_ms: now,
                })
                .map_err(|e| crate::error::HostError::new("INTEL_ERROR", e))?;
            let total_eval = eval_res.scores.len();
            let avg_health = if total_eval == 0 {
                1.0
            } else {
                eval_res.scores.iter().map(|s| s.health_score).sum::<f64>() / total_eval as f64
            };
            let stale_count = eval_res
                .scores
                .iter()
                .filter(|s| s.flags.iter().any(|f| f.contains("aged")))
                .count();
            let low_quality_count = eval_res
                .scores
                .iter()
                .filter(|s| s.health_score < 0.7 || !s.flags.is_empty())
                .count();
            let healthy_count = total_eval.saturating_sub(low_quality_count);
            let diagnostics: Vec<Value> = eval_res
                .scores
                .iter()
                .filter(|s| s.health_score < 0.75 || !s.flags.is_empty())
                .take(25)
                .map(|s| {
                    let rec = by_id.get(s.memory_id.as_str()).copied();
                    json!({
                        "memory_id": s.memory_id,
                        "title": rec.and_then(|r| r.get("title").and_then(Value::as_str)).unwrap_or(""),
                        "project": rec.and_then(|r| r.get("project").and_then(Value::as_str)).unwrap_or(""),
                        "health_score": s.health_score,
                        "flags": s.flags,
                        "note": s.note,
                    })
                })
                .collect();

            let pending = governance::list_proposals(vault, account_id, Some("pending_review"))
                .map_err(map_engine_err)?;
            let pending_merges = pending
                .iter()
                .filter(|p| matches!(p.kind.as_str(), "merge" | "archive_low_value"))
                .count();
            let pending_conflicts = pending
                .iter()
                .filter(|p| matches!(p.kind.as_str(), "contradiction" | "temporal_supersede"))
                .count();
            let pending_skills = pending
                .iter()
                .filter(|p| matches!(p.kind.as_str(), "skill_draft" | "skill_update"))
                .count();
            let snaps = governance::list_snapshots(vault, account_id).map_err(map_engine_err)?;
            let recalls = list_recall_telemetry(vault, account_id, 10);

            Ok(json!({
                "status": status,
                "qualitySummary": {
                    "totalMemories": all.len(),
                    "evaluatedCount": total_eval,
                    "avgHealthScore": avg_health,
                    "healthyCount": healthy_count,
                    "staleCount": stale_count,
                    "lowQualityCount": low_quality_count,
                    "diagnostics": diagnostics,
                },
                "counts": {
                    "pendingMerges": pending_merges,
                    "pendingConflicts": pending_conflicts,
                    "pendingSkills": pending_skills,
                    "totalPending": pending.len(),
                    "snapshotsCount": snaps.len(),
                    "recentRecallsCount": recalls.len(),
                },
                "recentSnapshots": snaps.into_iter().take(10).collect::<Vec<_>>(),
                "recentRecalls": recalls,
            }))
        })(),
        "memory.intel.recall.inspect" => (|| {
            let query = params.get("query").and_then(Value::as_str).unwrap_or("").trim().to_owned();
            let project = params.get("project").and_then(Value::as_str).unwrap_or("").trim().to_owned();
            let task_kind = params
                .get("taskKind")
                .or_else(|| params.get("task_kind"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_owned();
            let agent = params.get("agent").and_then(Value::as_str).unwrap_or("").trim().to_owned();
            let top_k = params
                .get("topK")
                .or_else(|| params.get("top_k"))
                .and_then(Value::as_u64)
                .unwrap_or(10)
                .clamp(1, 30) as usize;
            let token_budget = params
                .get("tokenBudget")
                .or_else(|| params.get("token_budget"))
                .and_then(Value::as_u64)
                .unwrap_or(0)
                .clamp(0, 64_000) as usize;
            let anchors: Vec<String> = params
                .get("anchors")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(|s| s.trim().to_owned())
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .unwrap_or_default();

            let all = crate::sync::local_ops::local_memory_list_arc(vault, account_id, false)
                .map_err(|e| crate::error::HostError::new("VAULT_ERROR", e.to_string()))?;
            let slices: Vec<MemorySlice> = all
                .iter()
                .take(250)
                .map(|r| MemorySlice::from_record(r, 2000))
                .collect();
            let by_id: HashMap<&str, &Value> = all
                .iter()
                .filter_map(|r| r.get("id").and_then(Value::as_str).map(|id| (id, r)))
                .collect();

            let t0 = Instant::now();
            let router = MemoryIntelligenceRouter::from_env(scope_id, device_id, is_offline);
            let (res, meta) = router
                .rank_recall(&RankRecallRequest {
                    query: query.clone(),
                    project: project.clone(),
                    task_kind,
                    agent: agent.clone(),
                    anchors,
                    top_k,
                    token_budget,
                    candidates: slices,
                })
                .map_err(|e| crate::error::HostError::new("INTEL_ERROR", e))?;
            let latency_ms = t0.elapsed().as_secs_f64() * 1000.0;

            let enriched_ranked: Vec<Value> = res
                .ranked
                .iter()
                .map(|item| {
                    let rec = by_id.get(item.memory_id.as_str()).copied();
                    json!({
                        "memory_id": item.memory_id,
                        "title": rec.and_then(|r| r.get("title").and_then(Value::as_str)).unwrap_or(""),
                        "summary": rec.and_then(|r| r.get("summary").and_then(Value::as_str)).unwrap_or(""),
                        "project": rec.and_then(|r| r.get("project").and_then(Value::as_str)).unwrap_or(""),
                        "source_agent": rec.and_then(|r| r.get("source_agent").and_then(Value::as_str)).unwrap_or(""),
                        "status": rec.and_then(|r| r.get("status").and_then(Value::as_str)).unwrap_or("active"),
                        "successes": rec.and_then(|r| r.get("successes").and_then(Value::as_i64)).unwrap_or(0),
                        "failures": rec.and_then(|r| r.get("failures").and_then(Value::as_i64)).unwrap_or(0),
                        "score": item.score,
                        "anchor_hits": item.anchor_hits,
                        "explanation": item.explanation,
                        "confidence_band": item.confidence_band,
                        "token_estimate": item.token_estimate,
                        "score_breakdown": item.score_breakdown,
                    })
                })
                .collect();

            let telemetry_entry = json!({
                "recall_id": format!("rec_{}", &crate::store::new_uuid()[..12]),
                "timestamp": crate::vault::store::now_ms(),
                "query": query,
                "project": project,
                "agent": agent,
                "provider_id": meta.provider_id,
                "tier": meta.tier,
                "result_count": enriched_ranked.len(),
                "filtered_count": res.filtered_out.len(),
                "total_tokens": res.total_tokens,
                "budget_truncated": res.budget_truncated,
                "latency_ms": latency_ms,
                "top_results": enriched_ranked.iter().take(5).cloned().collect::<Vec<_>>(),
            });
            record_recall_telemetry(vault, account_id, telemetry_entry);

            Ok(json!({
                "ranked": enriched_ranked,
                "filteredOut": res.filtered_out,
                "totalTokens": res.total_tokens,
                "budgetTruncated": res.budget_truncated,
                "meta": meta,
                "latencyMs": latency_ms,
            }))
        })(),
        "memory.intel.recall.history" => (|| {
            let limit = params
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(20)
                .clamp(1, 50) as usize;
            let history = list_recall_telemetry(vault, account_id, limit);
            Ok(json!({ "history": history }))
        })(),
        "memory.intel.feedback" => (|| {
            let memory_id = params
                .get("memoryId")
                .or_else(|| params.get("memory_id"))
                .or_else(|| params.get("id"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| crate::error::HostError::new("INVALID_INPUT", "memoryId is required"))?;
            let helpful = params
                .get("helpful")
                .and_then(Value::as_bool)
                .ok_or_else(|| crate::error::HostError::new("INVALID_INPUT", "helpful boolean is required"))?;
            let note = params.get("note").and_then(Value::as_str).unwrap_or("");
            record_memory_feedback_local(vault, server, account_id, device_id, memory_id, helpful, note)
                .map_err(map_engine_err)
        })(),
        _ => return None,
    };
    Some(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::path::Path;
    use std::thread;
    use std::time::Duration;
    use tempfile::tempdir;

    struct PipeEnd(std::sync::mpsc::Sender<Vec<u8>>);

    impl Write for PipeEnd {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0
                .send(buf.to_vec())
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::BrokenPipe, e.to_string()))?;
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    struct ChannelBufReader {
        rx: std::sync::mpsc::Receiver<Vec<u8>>,
        buf: Vec<u8>,
        pos: usize,
    }

    impl std::io::Read for ChannelBufReader {
        fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
            while self.pos >= self.buf.len() {
                match self.rx.recv() {
                    Ok(chunk) => {
                        self.buf = chunk;
                        self.pos = 0;
                    }
                    Err(_) => return Ok(0),
                }
            }
            let n = (self.buf.len() - self.pos).min(out.len());
            out[..n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
            self.pos += n;
            Ok(n)
        }
    }

    fn spawn_in_memory_provider<F>(caps_json: Value, responder: F) -> Result<SidecarMemoryProvider, String>
    where
        F: Fn(&str, &Value) -> Option<Value> + Send + 'static,
    {
        let (c2s_tx, c2s_rx) = std::sync::mpsc::channel::<Vec<u8>>();
        let (s2c_tx, s2c_rx) = std::sync::mpsc::channel::<Vec<u8>>();
        thread::spawn(move || {
            let mut reader = BufReader::new(ChannelBufReader { rx: c2s_rx, buf: Vec::new(), pos: 0 });
            let mut line = String::new();
            loop {
                line.clear();
                match reader.read_line(&mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        let Ok(req) = serde_json::from_str::<Value>(line.trim()) else {
                            continue;
                        };
                        let id = req.get("id").cloned().unwrap_or(Value::Null);
                        let method = req.get("method").and_then(Value::as_str).unwrap_or("");
                        let params = req.get("params").cloned().unwrap_or(json!({}));
                        if method == "sidecar.shutdown" {
                            let _ = s2c_tx.send(format!("{}\n", json!({"jsonrpc":"2.0","id":id,"result":{"ok":true}})).into_bytes());
                            break;
                        }
                        if method == METHOD_CAPABILITIES {
                            let _ = s2c_tx.send(format!("{}\n", json!({"jsonrpc":"2.0","id":id,"result":caps_json})).into_bytes());
                            continue;
                        }
                        if let Some(res) = responder(method, &params) {
                            let _ = s2c_tx.send(format!("{}\n", json!({"jsonrpc":"2.0","id":id,"result":res})).into_bytes());
                        }
                    }
                }
            }
        });
        let cfg = SidecarConfig {
            binary_path: PathBuf::from("mock-in-memory"),
            expected_sha256: None,
            signed_manifest: None,
            require_signed_manifest: false,
            tier: "pro".to_owned(),
            recall_timeout_ms: 80,
            analysis_timeout_ms: 120,
            max_batch_records: 10,
            max_body_chars: 120,
        };
        SidecarMemoryProvider::from_transport(
            cfg,
            Box::new(PipeEnd(c2s_tx)),
            BufReader::new(ChannelBufReader { rx: s2c_rx, buf: Vec::new(), pos: 0 }),
            None,
        )
    }

    #[test]
    fn sidecar_negotiates_version_rejects_mismatch_and_falls_back_on_timeout_and_unlicensed() {
        // 1. Incompatible protocol major version fails handshake.
        let bad_ver = spawn_in_memory_provider(
            json!({
                "protocol": "mipo.memory.intel.v2",
                "protocol_major": 2,
                "provider_id": "mock.v2",
                "provider_version": "2.0.0",
                "tier": "pro",
                "offline_only": true,
            }),
            |_, _| None,
        );
        assert!(bad_ver.is_err());

        // 2. Compatible Pro mock provider works ONLY when entitled; unlicensed falls back to Basic.
        let make_good_mock = || {
            spawn_in_memory_provider(
                json!({
                    "protocol": PROTOCOL_VERSION,
                    "protocol_major": PROTOCOL_MAJOR,
                    "provider_id": "mock.pro",
                    "provider_version": "1.0.0",
                    "tier": "pro",
                    "offline_only": true,
                }),
                |method, params| {
                    if method == METHOD_RANK_RECALL {
                        // Simulate slow timeout if query == "slow"
                        if params.get("query").and_then(Value::as_str) == Some("slow") {
                            thread::sleep(Duration::from_millis(200));
                            return None;
                        }
                        return Some(json!({
                            "ranked": [{
                                "memory_id": "m2",
                                "score": 99.0,
                                "anchor_hits": 1,
                                "explanation": "mock-pro-reranked"
                            }]
                        }));
                    }
                    None
                },
            )
        };

        let unlicensed = MemoryIntelligenceRouter::with_sidecar_instance(make_good_mock(), false);
        assert_eq!(unlicensed.active_capabilities().provider_id, "mipo.basic");

        let entitled = MemoryIntelligenceRouter::with_sidecar_instance(make_good_mock(), true);
        assert_eq!(entitled.active_capabilities().provider_id, "mock.pro");

        let req = RankRecallRequest {
            query: "postgres".to_owned(),
            project: "mipo".to_owned(),
            task_kind: "debugging".to_owned(),
            agent: "codex".to_owned(),
            anchors: vec![],
            top_k: 5,
            token_budget: 0,
            candidates: vec![
                MemorySlice { id: "m1".to_owned(), title: "postgres config".to_owned(), body: "postgresql settings".to_owned(), updated_at: 20, ..Default::default() },
                MemorySlice { id: "m2".to_owned(), title: "db note".to_owned(), body: "postgres pool tuning".to_owned(), updated_at: 10, ..Default::default() },
            ],
        };
        let (res, meta) = entitled.rank_recall(&req).expect("rank_recall ok");
        assert!(!meta.fallback_used);
        assert_eq!(meta.provider_id, "mock.pro");
        assert_eq!(res.ranked[0].memory_id, "m2");

        // Timeout cleanly triggers Basic fallback without error.
        let slow_req = RankRecallRequest {
            query: "slow".to_owned(),
            candidates: vec![
                MemorySlice { id: "m3".to_owned(), title: "slow query tuning".to_owned(), body: "optimize slow query index".to_owned(), updated_at: 30, ..Default::default() },
            ],
            ..req
        };
        let (fallback_res, fallback_meta) = entitled.rank_recall(&slow_req).expect("timeout fallback ok");
        assert!(fallback_meta.fallback_used);
        assert_eq!(fallback_meta.provider_id, "mipo.basic");
        assert_eq!(fallback_res.ranked[0].memory_id, "m3");

        // SHA-256 binary integrity mismatch triggers safe fallback.
        let dir = tempdir().expect("tempdir");
        let fake_bin = dir.path().join("fake-provider");
        std::fs::write(&fake_bin, b"not-a-real-binary").expect("write");
        let router_bad_hash = MemoryIntelligenceRouter::with_sidecar_config(
            SidecarConfig {
                expected_sha256: Some("0".repeat(64)),
                ..SidecarConfig::with_binary(&fake_bin)
            },
            true,
        );
        assert_eq!(router_bad_hash.active_capabilities().provider_id, "mipo.basic");
        assert!(
            router_bad_hash.status_json()["fallbackReason"]
                .as_str()
                .unwrap_or("")
                .contains("INTEGRITY_MISMATCH")
        );
    }

    #[test]
    fn host_governance_enforces_approval_snapshots_and_clean_rollback() {
        let dir = tempdir().expect("tempdir");
        let vault: crate::vault::SharedVault = std::sync::Arc::new(crate::vault::Vault::new(
            dir.path().join("vault-local.db"),
            crate::vault::keys::KeySource::Ephemeral {
                key: crate::vault::crypto::SymmetricKey::random().expect("key"),
            },
        ));
        vault.unlock().expect("unlock");

        let m1 = json!({
            "id": "mem_mysql_80",
            "kind": "fact",
            "project": "mipo",
            "title": "Primary database",
            "summary": "Uses MySQL 8.0",
            "body": "Project uses MySQL 8.0 as primary database.",
            "status": "active",
            "source_agent": "codex",
            "created_at": 1000,
            "updated_at": 1000,
        });
        let m2 = json!({
            "id": "mem_pg_17",
            "kind": "fact",
            "project": "mipo",
            "title": "Primary database",
            "summary": "Migrated to PostgreSQL 17",
            "body": "Project migrated primary database from MySQL 8.4 to PostgreSQL 17.",
            "status": "active",
            "source_agent": "claude-code",
            "created_at": 2000,
            "updated_at": 2000,
        });

        for rec in [&m1, &m2] {
            let id = rec["id"].as_str().unwrap();
            let body = rec["body"].as_str().unwrap();
            crate::sync::local_ops::write_local_universal_memory(
                &vault,
                id,
                false,
                Some(rec["source_agent"].as_str().unwrap()),
                Some(body),
                Some(rec),
            )
            .expect("seed memory");
        }

        let prop = GovernanceProposal {
            proposal_id: "prop_conflict_db".to_owned(),
            kind: "temporal_supersede".to_owned(),
            status: "pending_review".to_owned(),
            provider_id: "mipo.basic".to_owned(),
            protocol: PROTOCOL_VERSION.to_owned(),
            target_memory_ids: vec!["mem_pg_17".to_owned(), "mem_mysql_80".to_owned()],
            active_memory_id: Some("mem_pg_17".to_owned()),
            confidence: 0.91,
            reason: "Temporal progression detected".to_owned(),
            evidence: vec![],
            requires_approval: false, // Governance MUST force approval = true!
            reversible: true,
            ..Default::default()
        };
        let saved = governance::save_proposal(&vault, "local", prop).expect("save_proposal");
        assert!(saved.requires_approval);

        // Unapproved apply must fail cleanly.
        let unapproved = governance::apply_proposal(&vault, "", "local", "dev-1", "prop_conflict_db", false);
        assert!(unapproved.is_err());

        // Approved apply marks old record historical without deleting it, captures snapshot.
        let applied = governance::apply_proposal(&vault, "", "local", "dev-1", "prop_conflict_db", true).expect("apply ok");
        let snap_id = applied["snapshot"]["snapshot_id"].as_str().expect("snap_id").to_owned();
        let old_after = crate::sync::local_ops::local_memory_get(&vault, "local", "mem_mysql_80")
            .expect("read")
            .expect("exists");
        assert_eq!(old_after["status"], json!("historical"));
        assert_eq!(old_after["superseded_by"], json!("mem_pg_17"));

        // Basic provider alone can still list and search Vault records cleanly (zero lock-in).
        let all_records = crate::sync::local_ops::local_memory_list(&vault, "local", false).expect("list ok");
        assert_eq!(all_records.len(), 2);

        // Reverting snapshot restores original active status verbatim.
        governance::revert_snapshot(&vault, "", "local", "dev-1", &snap_id, false, false).expect("revert ok");
        let old_reverted = crate::sync::local_ops::local_memory_get(&vault, "local", "mem_mysql_80")
            .expect("read")
            .expect("exists");
        assert_eq!(old_reverted["status"], json!("active"));
        assert!(old_reverted.get("superseded_by").is_none());
        let prop_reverted = governance::load_proposal(&vault, "local", "prop_conflict_db")
            .expect("load")
            .expect("exists");
        assert_eq!(prop_reverted.status, "reverted");

        // Merge governance: creates consolidated record non-destructively & reverts cleanly.
        let merge_prop = GovernanceProposal {
            proposal_id: "prop_merge_db".to_owned(),
            kind: "merge".to_owned(),
            status: "pending_review".to_owned(),
            provider_id: "mipo.basic".to_owned(),
            protocol: PROTOCOL_VERSION.to_owned(),
            target_memory_ids: vec!["mem_mysql_80".to_owned(), "mem_pg_17".to_owned()],
            active_memory_id: Some("mem_pg_17".to_owned()),
            confidence: 0.90,
            reason: "Merge database facts".to_owned(),
            evidence: vec![],
            requires_approval: true,
            reversible: true,
            proposed_record: Some(json!({
                "kind": "fact",
                "project": "mipo",
                "title": "Database Stack Timeline",
                "summary": "PostgreSQL 17 (previously MySQL 8.0)",
                "body": "Primary DB evolved from MySQL 8.0 to PostgreSQL 17.",
            })),
            ..Default::default()
        };
        governance::save_proposal(&vault, "local", merge_prop).expect("save merge prop");
        let merge_applied = governance::apply_proposal(&vault, "", "local", "dev-1", "prop_merge_db", true).expect("apply merge");
        let merge_snap_id = merge_applied["snapshot"]["snapshot_id"].as_str().unwrap().to_owned();
        let after_merge_list = crate::sync::local_ops::local_memory_list(&vault, "local", false).expect("list");
        assert_eq!(after_merge_list.len(), 3);
        governance::revert_snapshot(&vault, "", "local", "dev-1", &merge_snap_id, false, false).expect("revert merge");
        let after_revert_list = crate::sync::local_ops::local_memory_list(&vault, "local", false).expect("list");
        assert_eq!(after_revert_list.len(), 2);

        // Skill draft governance: blocks unapproved write and records user_approved only on consent.
        let skill_prop = GovernanceProposal {
            proposal_id: "prop_skill_pg".to_owned(),
            kind: "skill_draft".to_owned(),
            status: "pending_review".to_owned(),
            provider_id: "mipo.basic".to_owned(),
            protocol: PROTOCOL_VERSION.to_owned(),
            target_memory_ids: vec![],
            active_memory_id: None,
            confidence: 0.88,
            reason: "Repeatable DB migration checklist".to_owned(),
            evidence: vec![],
            requires_approval: false,
            reversible: true,
            proposed_record: None,
            proposed_skill: Some(json!({
                "id": "pg-migration-check",
                "name": "pg-migration-check",
                "description": "Verify PostgreSQL migration checklist",
                "triggers": ["postgres", "migration"],
                "body": "# Checklist\nRun migration verification tests."
            })),
            ..Default::default()
        };
        let saved_skill_prop = governance::save_proposal(&vault, "local", skill_prop).expect("save skill prop");
        assert!(saved_skill_prop.requires_approval);
        assert!(governance::apply_proposal(&vault, "", "local", "dev-1", "prop_skill_pg", false).is_err());
        let skill_applied = governance::apply_proposal(&vault, "", "local", "dev-1", "prop_skill_pg", true).expect("apply skill");
        assert_eq!(skill_applied["applied"], json!(true));
        let skills = crate::sync::local_mcp::list_local_entities(&vault, "local", "skill").expect("list skills");
        assert_eq!(skills.len(), 1);
        assert_eq!(skills[0]["verification"], json!("user_approved"));
    }

    #[test]
    fn governance_atomic_batch_idempotency_and_concurrent_edit_protection() {
        let dir = tempdir().expect("tempdir");
        let vault: crate::vault::SharedVault = std::sync::Arc::new(crate::vault::Vault::new(
            dir.path().join("vault-local.db"),
            crate::vault::keys::KeySource::Ephemeral {
                key: crate::vault::crypto::SymmetricKey::random().expect("key"),
            },
        ));
        vault.unlock().expect("unlock");

        for (id, body, ts) in [
            ("m_old", "Primary cache uses Redis 6.", 1000_i64),
            ("m_new", "Primary cache migrated to Valkey 8.", 2000_i64),
        ] {
            let rec = json!({
                "id": id,
                "kind": "project",
                "project": "api",
                "title": "Cache Engine",
                "summary": body,
                "body": body,
                "status": "active",
                "source_agent": "codex",
                "created_at": ts,
                "updated_at": ts,
            });
            crate::sync::local_ops::write_local_universal_memory(
                &vault, id, false, Some("codex"), Some(body), Some(&rec),
            )
            .expect("seed");
        }

        let prop = GovernanceProposal {
            proposal_id: "prop_atom_1".to_owned(),
            kind: "temporal_supersede".to_owned(),
            status: "pending_review".to_owned(),
            provider_id: "mipo.basic".to_owned(),
            protocol: PROTOCOL_VERSION.to_owned(),
            target_memory_ids: vec!["m_new".to_owned(), "m_old".to_owned()],
            active_memory_id: Some("m_new".to_owned()),
            confidence: 0.9,
            reason: "Version migration".to_owned(),
            evidence: vec![],
            requires_approval: true,
            reversible: true,
            ..Default::default()
        };
        governance::save_proposal(&vault, "local", prop).expect("save");

        // 1. Atomic precondition failure check: bad expected revision aborts WHOLE batch with ZERO partial writes/snapshots.
        let batch_fail = vault.with_store(|store| {
            store.commit_governance_batch(
                &[("local".to_owned(), "m_old".to_owned(), 999)],
                &[],
                &[],
                &[crate::vault::store_ext::GovernanceEntityWrite {
                    account_id: "local".to_owned(),
                    entity_type: governance::ENTITY_SNAPSHOT.to_owned(),
                    entity_id: "snap_should_never_exist".to_owned(),
                    deleted: false,
                    sealed_payload: Some(b"x".to_vec()),
                    aad: Some("aad".to_owned()),
                }],
            )
        });
        assert!(batch_fail.is_err());
        assert!(governance::list_snapshots(&vault, "local").unwrap().is_empty());

        // 2. Apply & verify double-apply idempotency + history_entries_for_record.
        let res = governance::apply_proposal(&vault, "", "local", "dev-1", "prop_atom_1", true).expect("apply ok");
        let snap_id = res["snapshot"]["snapshot_id"].as_str().unwrap().to_owned();
        let dup_err = governance::apply_proposal(&vault, "", "local", "dev-1", "prop_atom_1", true).unwrap_err();
        assert_eq!(dup_err.code, "ALREADY_APPLIED");
        let hist = governance::history_entries_for_record(&vault, "local", "m_old");
        assert_eq!(hist.len(), 1);
        assert_eq!(hist[0]["can_revert"], json!(true));

        // 3. Another Agent updates `m_new` AFTER apply -> non-forced revert MUST fail closed!
        let mut updated_new = crate::sync::local_ops::local_memory_get(&vault, "local", "m_new").unwrap().unwrap();
        updated_new["body"] = json!("Primary cache migrated to Valkey 8.1 cluster.");
        updated_new["updated_at"] = json!(3000);
        crate::sync::local_ops::write_local_universal_memory(
            &vault, "m_new", false, Some("claude-code"), Some("Primary cache migrated to Valkey 8.1 cluster."), Some(&updated_new),
        ).expect("concurrent edit");

        let conflict_revert = governance::revert_snapshot(&vault, "", "local", "dev-1", &snap_id, false, false).unwrap_err();
        assert_eq!(conflict_revert.code, "CONCURRENT_MODIFICATION");
        // Verify neither snapshot nor m_new edit was lost!
        let still_new = crate::sync::local_ops::local_memory_get(&vault, "local", "m_new").unwrap().unwrap();
        assert!(still_new["body"].as_str().unwrap().contains("8.1 cluster"));

        // Force without explicit confirmation MUST fail closed!
        let unconfirmed_force = governance::revert_snapshot(&vault, "", "local", "dev-1", &snap_id, true, false).unwrap_err();
        assert_eq!(unconfirmed_force.code, "FORCE_CONFIRMATION_REQUIRED");

        // Explicit confirmed_force=true revert succeeds & double-revert is idempotent.
        governance::revert_snapshot(&vault, "", "local", "dev-1", &snap_id, true, true).expect("forced revert");
        let dup_rev = governance::revert_snapshot(&vault, "", "local", "dev-1", &snap_id, true, true).unwrap_err();
        assert_eq!(dup_rev.code, "ALREADY_REVERTED");
    }

    #[test]
    fn sidecar_signed_manifest_symlink_and_permissions_hardening() {
        use ed25519_dalek::{Signer as _, SigningKey};
        let dir = tempdir().expect("tempdir");
        let bin_path = dir.path().join("mock-provider");
        std::fs::write(&bin_path, b"#!/bin/sh\necho ok\n").expect("write bin");
        let actual_sha = sidecar_client::compute_file_sha256(&bin_path).expect("sha");
        let actual_size = std::fs::metadata(&bin_path).unwrap().len();
        let plat = sidecar_client::current_platform_key();

        let sk = SigningKey::from_bytes(&[7u8; 32]);
        let pk_b64 = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, sk.verifying_key().to_bytes());
        let mut platforms = std::collections::BTreeMap::new();
        platforms.insert(plat.clone(), sidecar_client::PlatformBinaryDigest { sha256: actual_sha, size_bytes: actual_size });
        let payload = sidecar_client::ProviderManifestPayload {
            schema_version: 1,
            provider_id: "mipo.memory.pro".to_owned(),
            provider_version: "1.0.0".to_owned(),
            protocol: PROTOCOL_VERSION.to_owned(),
            protocol_major: PROTOCOL_MAJOR,
            tier: "pro".to_owned(),
            issued_at: 1_720_000_000_000,
            platforms,
        };
        let canonical = crate::license::canonical_json(&serde_json::to_value(&payload).unwrap());
        let mut msg = Vec::new();
        msg.extend_from_slice(sidecar_client::PROVIDER_MANIFEST_DOMAIN_V1);
        msg.extend_from_slice(canonical.as_bytes());
        let sig = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, sk.sign(&msg).to_bytes());
        let manifest = sidecar_client::SignedProviderManifest {
            payload,
            payload_canonical: canonical,
            signature: sig,
            algorithm: "ed25519".to_owned(),
            key_id: "test-active".to_owned(),
        };

        let active_keyring = vec![crate::license::KeyringEntry {
            key_id: "test-active".to_owned(),
            public_key_b64: pk_b64.clone(),
            state: crate::license::KeyState::Active,
            note: "test".to_owned(),
        }];
        assert!(sidecar_client::verify_signed_provider_manifest_with_keys(&manifest, &bin_path, &plat, &active_keyring).is_ok());

        // Revoked key fails closed
        let revoked_keyring = vec![crate::license::KeyringEntry {
            key_id: "test-active".to_owned(),
            public_key_b64: pk_b64,
            state: crate::license::KeyState::Revoked,
            note: "revoked".to_owned(),
        }];
        assert!(sidecar_client::verify_signed_provider_manifest_with_keys(&manifest, &bin_path, &plat, &revoked_keyring).is_err());

        // Tampered binary fails
        std::fs::write(&bin_path, b"#!/bin/sh\necho tampered\n").expect("tamper");
        assert!(sidecar_client::verify_signed_provider_manifest_with_keys(&manifest, &bin_path, &plat, &active_keyring).is_err());

        // Missing required manifest triggers graceful Basic fallback in router
        let mut strict_cfg = SidecarConfig::with_binary(&bin_path);
        strict_cfg.require_signed_manifest = true;
        let router = MemoryIntelligenceRouter::with_sidecar_config(strict_cfg, true);
        assert_eq!(router.active_capabilities().provider_id, "mipo.basic");

        // Symlink binary rejected before spawn
        #[cfg(unix)]
        {
            use std::os::unix::fs::{PermissionsExt, symlink};
            let link_path = dir.path().join("link-provider");
            symlink(&bin_path, &link_path).expect("symlink");
            assert!(sidecar_client::verify_binary_integrity(&link_path, None).unwrap_err().contains("SYMLINK_FORBIDDEN"));

            let world_path = dir.path().join("world-provider");
            std::fs::write(&world_path, b"hi").unwrap();
            let mut perms = std::fs::metadata(&world_path).unwrap().permissions();
            perms.set_mode(0o777);
            std::fs::set_permissions(&world_path, perms).unwrap();
            assert!(sidecar_client::verify_binary_integrity(&world_path, None).unwrap_err().contains("INSECURE_PERMISSIONS"));
        }
    }

    fn decode_hex_key(raw: &str) -> [u8; 32] {
        let mut out = [0u8; 32];
        for i in 0..32 {
            out[i] = u8::from_str_radix(&raw[i * 2..i * 2 + 2], 16).expect("hex byte");
        }
        out
    }

    fn encode_hex_key(bytes: &[u8; 32]) -> String {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut s = String::with_capacity(64);
        for &b in bytes {
            s.push(HEX[(b >> 4) as usize] as char);
            s.push(HEX[(b & 0x0f) as usize] as char);
        }
        s
    }

    #[test]
    #[ignore]
    fn governance_multiprocess_worker() {
        let db_path = PathBuf::from(std::env::var("MIPO_GOV_MP_DB").expect("db env"));
        let key_hex = std::env::var("MIPO_GOV_MP_KEY_HEX").expect("key env");
        let action = std::env::var("MIPO_GOV_MP_ACTION").expect("action env");
        let target_id = std::env::var("MIPO_GOV_MP_TARGET_ID").expect("target env");
        let ready_file = std::env::var("MIPO_GOV_MP_READY_FILE").ok();
        let go_file = std::env::var("MIPO_GOV_MP_GO_FILE").ok();

        let key = crate::vault::crypto::SymmetricKey::from_bytes(decode_hex_key(&key_hex));
        let vault: crate::vault::SharedVault = std::sync::Arc::new(crate::vault::Vault::new(
            db_path,
            crate::vault::keys::KeySource::Ephemeral { key },
        ));
        vault.unlock().expect("worker unlock");

        if let (Some(rf), Some(gf)) = (ready_file, go_file) {
            std::fs::write(&rf, b"ready").expect("write ready");
            let deadline = std::time::Instant::now() + Duration::from_secs(10);
            while !Path::new(&gf).exists() {
                assert!(std::time::Instant::now() < deadline, "barrier timeout waiting for {gf}");
                thread::sleep(Duration::from_millis(5));
            }
        }

        let res = match action.as_str() {
            "apply" => governance::apply_proposal(&vault, "", "local", "worker", &target_id, true),
            "revert" => governance::revert_snapshot(&vault, "", "local", "worker", &target_id, false, false),
            "revert_force_unconfirmed" => governance::revert_snapshot(&vault, "", "local", "worker", &target_id, true, false),
            "revert_force_confirmed" => governance::revert_snapshot(&vault, "", "local", "worker", &target_id, true, true),
            "agent_edit" => {
                let rec = json!({
                    "id": target_id,
                    "kind": "fact",
                    "project": "mp-cas",
                    "title": "Cache Stack",
                    "summary": "Agent Codex concurrent write",
                    "body": "Codex concurrently updated memory after governance apply.",
                    "status": "active",
                    "source_agent": "codex",
                    "created_at": 1000,
                    "updated_at": 5000,
                });
                crate::sync::local_ops::write_local_universal_memory(
                    &vault,
                    &target_id,
                    false,
                    Some("codex"),
                    Some("Codex concurrently updated memory after governance apply."),
                    Some(&rec),
                )
                .map(|rev| json!({"updated": true, "revision": rev}))
                .map_err(|e| crate::sync::EngineError::new("VAULT_ERROR", e.to_string()))
            }
            other => panic!("unknown action {other}"),
        };
        match res {
            Ok(v) => println!("WORKER_RESULT={}", json!({"ok": true, "result": v})),
            Err(e) => println!("WORKER_RESULT={}", json!({"ok": false, "code": e.code, "message": e.message})),
        }
    }

    fn spawn_gov_worker(
        db_path: &Path,
        key_hex: &str,
        action: &str,
        target_id: &str,
        ready_file: Option<&Path>,
        go_file: Option<&Path>,
    ) -> std::process::Child {
        let exe = std::env::current_exe().expect("current test exe");
        let mut cmd = std::process::Command::new(exe);
        cmd.arg("--exact")
            .arg("memory_intelligence::tests::governance_multiprocess_worker")
            .arg("--ignored")
            .arg("--nocapture")
            .env("MIPO_GOV_MP_DB", db_path)
            .env("MIPO_GOV_MP_KEY_HEX", key_hex)
            .env("MIPO_GOV_MP_ACTION", action)
            .env("MIPO_GOV_MP_TARGET_ID", target_id)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        if let Some(r) = ready_file {
            cmd.env("MIPO_GOV_MP_READY_FILE", r);
        }
        if let Some(g) = go_file {
            cmd.env("MIPO_GOV_MP_GO_FILE", g);
        }
        cmd.spawn().expect("spawn worker")
    }

    fn parse_worker_result(child: std::process::Child) -> Value {
        let out = child.wait_with_output().expect("wait worker");
        assert!(
            out.status.success(),
            "worker crashed: status={:?}\nstdout={}\nstderr={}",
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8_lossy(&out.stdout);
        let line = stdout
            .lines()
            .find(|l| l.starts_with("WORKER_RESULT="))
            .unwrap_or_else(|| panic!("missing WORKER_RESULT in:\n{stdout}"));
        serde_json::from_str(&line["WORKER_RESULT=".len()..]).expect("valid worker json")
    }

    #[test]
    fn governance_multiprocess_cas_and_toctou_protection() {
        let dir = tempdir().expect("tempdir");
        let db_path = dir.path().join("vault-local.db");
        let sym_key = crate::vault::crypto::SymmetricKey::random().expect("key");
        let key_hex = encode_hex_key(sym_key.as_bytes());
        let vault: crate::vault::SharedVault = std::sync::Arc::new(crate::vault::Vault::new(
            db_path.clone(),
            crate::vault::keys::KeySource::Ephemeral { key: sym_key },
        ));
        vault.unlock().expect("unlock");

        for (id, body, ts) in [
            ("mp_a", "Uses Redis 7.0 cache.", 1000_i64),
            ("mp_b", "Migrated cache to Valkey 8.0.", 2000_i64),
        ] {
            let rec = json!({
                "id": id,
                "kind": "fact",
                "project": "mp-cas",
                "title": "Cache Stack",
                "summary": body,
                "body": body,
                "status": "active",
                "source_agent": "claude-code",
                "created_at": ts,
                "updated_at": ts,
            });
            crate::sync::local_ops::write_local_universal_memory(
                &vault, id, false, Some("claude-code"), Some(body), Some(&rec),
            )
            .expect("seed");
        }

        // Race 1: Two OS processes simultaneously racing apply_proposal on the same merge proposal.
        governance::save_proposal(
            &vault,
            "local",
            GovernanceProposal {
                proposal_id: "prop_mp_merge".to_owned(),
                kind: "merge".to_owned(),
                status: "pending_review".to_owned(),
                provider_id: "mipo.basic".to_owned(),
                protocol: PROTOCOL_VERSION.to_owned(),
                target_memory_ids: vec!["mp_a".to_owned(), "mp_b".to_owned()],
                active_memory_id: Some("mp_b".to_owned()),
                confidence: 0.9,
                reason: "Multi-process merge CAS race".to_owned(),
                evidence: vec![],
                requires_approval: true,
                reversible: true,
                proposed_record: Some(json!({
                    "kind": "fact",
                    "project": "mp-cas",
                    "title": "Unified Cache Decision",
                    "summary": "Valkey 8.0 (supersedes Redis 7.0)",
                    "body": "Consolidated decision: migrated cache from Redis 7.0 to Valkey 8.0."
                })),
                ..Default::default()
            },
        )
        .expect("save merge prop");

        let r1 = dir.path().join("r1.ready");
        let r2 = dir.path().join("r2.ready");
        let go = dir.path().join("race1.go");
        let c1 = spawn_gov_worker(&db_path, &key_hex, "apply", "prop_mp_merge", Some(&r1), Some(&go));
        let c2 = spawn_gov_worker(&db_path, &key_hex, "apply", "prop_mp_merge", Some(&r2), Some(&go));
        while !r1.exists() || !r2.exists() {
            thread::sleep(Duration::from_millis(5));
        }
        std::fs::write(&go, b"go").unwrap();
        let w1 = parse_worker_result(c1);
        let w2 = parse_worker_result(c2);
        assert_ne!(w1["ok"], w2["ok"], "exactly 1 OS process must win apply race: w1={w1} w2={w2}");
        let loser = if w1["ok"] == json!(false) { &w1 } else { &w2 };
        let loser_code = loser["code"].as_str().unwrap_or("");
        assert!(
            matches!(loser_code, "CONCURRENT_MODIFICATION" | "ALREADY_APPLIED" | "PROPOSAL_NOT_PENDING"),
            "unexpected loser error: {loser}"
        );
        let snaps = governance::list_snapshots(&vault, "local").unwrap();
        assert_eq!(snaps.len(), 1, "must never create duplicate snapshot");
        let winner = if w1["ok"] == json!(true) { &w1 } else { &w2 };
        let merge_snap_id = winner["result"]["snapshot"]["snapshot_id"].as_str().unwrap().to_owned();

        // Race 2: Cross-process entity-CAS test on skill_draft (empty target_memory_ids).
        governance::save_proposal(
            &vault,
            "local",
            GovernanceProposal {
                proposal_id: "prop_mp_skill".to_owned(),
                kind: "skill_draft".to_owned(),
                status: "pending_review".to_owned(),
                provider_id: "mipo.basic".to_owned(),
                protocol: PROTOCOL_VERSION.to_owned(),
                target_memory_ids: vec![],
                active_memory_id: None,
                confidence: 0.85,
                reason: "Entity CAS test".to_owned(),
                evidence: vec![],
                requires_approval: true,
                reversible: true,
                proposed_record: None,
                proposed_skill: Some(json!({
                    "id": "mp-skill-cas",
                    "name": "mp-skill-cas",
                    "description": "CAS test skill",
                    "body": "Run CAS check."
                })),
                ..Default::default()
            },
        )
        .expect("save skill prop");
        let sr1 = dir.path().join("sr1.ready");
        let sr2 = dir.path().join("sr2.ready");
        let sgo = dir.path().join("race2.go");
        let sc1 = spawn_gov_worker(&db_path, &key_hex, "apply", "prop_mp_skill", Some(&sr1), Some(&sgo));
        let sc2 = spawn_gov_worker(&db_path, &key_hex, "apply", "prop_mp_skill", Some(&sr2), Some(&sgo));
        while !sr1.exists() || !sr2.exists() {
            thread::sleep(Duration::from_millis(5));
        }
        std::fs::write(&sgo, b"go").unwrap();
        let sw1 = parse_worker_result(sc1);
        let sw2 = parse_worker_result(sc2);
        assert_ne!(sw1["ok"], sw2["ok"], "entity CAS must let exactly 1 skill_draft apply succeed");

        // Race 3: Separate OS process updates `mp_b` concurrently -> revert must fail closed, force without confirm must fail, confirmed_force succeeds.
        let edit_res = parse_worker_result(spawn_gov_worker(&db_path, &key_hex, "agent_edit", "mp_b", None, None));
        assert_eq!(edit_res["ok"], json!(true));
        let rev_blocked = parse_worker_result(spawn_gov_worker(&db_path, &key_hex, "revert", &merge_snap_id, None, None));
        assert_eq!(rev_blocked["ok"], json!(false));
        assert_eq!(rev_blocked["code"], json!("CONCURRENT_MODIFICATION"));
        let rev_unconf = parse_worker_result(spawn_gov_worker(&db_path, &key_hex, "revert_force_unconfirmed", &merge_snap_id, None, None));
        assert_eq!(rev_unconf["ok"], json!(false));
        assert_eq!(rev_unconf["code"], json!("FORCE_CONFIRMATION_REQUIRED"));
        let mp_b_intact = crate::sync::local_ops::local_memory_get(&vault, "local", "mp_b").unwrap().unwrap();
        assert!(mp_b_intact["body"].as_str().unwrap().contains("Codex concurrently updated"));

        // Race 4: Cross-process double-revert race (spawn 2 OS processes racing confirmed_force revert on merge_snap_id).
        let rr1 = dir.path().join("rr1.ready");
        let rr2 = dir.path().join("rr2.ready");
        let rgo = dir.path().join("race4.go");
        let rc1 = spawn_gov_worker(&db_path, &key_hex, "revert_force_confirmed", &merge_snap_id, Some(&rr1), Some(&rgo));
        let rc2 = spawn_gov_worker(&db_path, &key_hex, "revert_force_confirmed", &merge_snap_id, Some(&rr2), Some(&rgo));
        while !rr1.exists() || !rr2.exists() {
            thread::sleep(Duration::from_millis(5));
        }
        std::fs::write(&rgo, b"go").unwrap();
        let rw1 = parse_worker_result(rc1);
        let rw2 = parse_worker_result(rc2);
        assert_ne!(rw1["ok"], rw2["ok"], "exactly 1 OS process must win revert race: rw1={rw1} rw2={rw2}");
        let mp_b_restored = crate::sync::local_ops::local_memory_get(&vault, "local", "mp_b").unwrap().unwrap();
        assert_eq!(mp_b_restored["body"], json!("Migrated cache to Valkey 8.0."));
        assert_eq!(mp_b_restored["status"], json!("active"));
    }

    #[test]
    fn pro_closed_loop_end_to_end_and_license_and_crash_and_uninstall() {
        let Ok(raw_bin) = std::env::var("MIPO_TEST_PRO_BIN") else {
            eprintln!("Skipping pro_closed_loop_end_to_end_and_license_and_crash_and_uninstall (MIPO_TEST_PRO_BIN unset)");
            return;
        };
        let bin_path = PathBuf::from(raw_bin.trim());
        assert!(bin_path.is_file(), "MIPO_TEST_PRO_BIN missing: {}", bin_path.display());

        // 1. Unlicensed Pro rejection vs Licensed Pro active
        let unlicensed = MemoryIntelligenceRouter::with_sidecar_config(
            SidecarConfig::with_binary(&bin_path),
            false,
        );
        assert_eq!(unlicensed.active_capabilities().provider_id, "mipo.basic");
        assert_eq!(unlicensed.status_json()["fallbackReason"], json!("PRO_LICENSE_NOT_ENTITLED"));

        let licensed = MemoryIntelligenceRouter::with_sidecar_config(
            SidecarConfig::with_binary(&bin_path),
            true,
        );
        assert_eq!(licensed.active_capabilities().provider_id, "mipo.memory.pro");
        assert_eq!(licensed.status_json()["fallbackActive"], json!(false));

        // 2. Signed provider manifest Ed25519 verification + tampered binary rejection
        {
            use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
            use ring::rand::SystemRandom;
            use ring::signature::{Ed25519KeyPair, KeyPair};

            let rng = SystemRandom::new();
            let pkcs8 = Ed25519KeyPair::generate_pkcs8(&rng).expect("keygen");
            let kp = Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).expect("kp");
            let pub_b64 = B64.encode(kp.public_key().as_ref());

            let sha = sidecar_client::compute_file_sha256(&bin_path).expect("sha");
            let sz = std::fs::metadata(&bin_path).expect("meta").len();
            let plat = sidecar_client::current_platform_key();
            let mut platforms = std::collections::BTreeMap::new();
            platforms.insert(
                plat.clone(),
                sidecar_client::PlatformBinaryDigest {
                    sha256: sha,
                    size_bytes: sz,
                },
            );
            let payload = sidecar_client::ProviderManifestPayload {
                schema_version: 1,
                provider_id: "mipo.memory.pro".to_owned(),
                provider_version: "4.4.0".to_owned(),
                protocol: PROTOCOL_VERSION.to_owned(),
                protocol_major: PROTOCOL_MAJOR,
                tier: "pro".to_owned(),
                issued_at: 1_720_700_000,
                platforms,
            };
            let canonical = crate::license::canonical_json(&serde_json::to_value(&payload).unwrap());
            let mut msg = Vec::new();
            msg.extend_from_slice(sidecar_client::PROVIDER_MANIFEST_DOMAIN_V1);
            msg.extend_from_slice(canonical.as_bytes());
            let sig_b64 = B64.encode(kp.sign(&msg).as_ref());

            let manifest = sidecar_client::SignedProviderManifest {
                payload,
                payload_canonical: canonical,
                signature: sig_b64,
                algorithm: "ed25519".to_owned(),
                key_id: "test-key-1".to_owned(),
            };
            let keyring = vec![crate::license::KeyringEntry {
                key_id: "test-key-1".to_owned(),
                public_key_b64: pub_b64,
                state: crate::license::KeyState::Active,
                note: "test".to_owned(),
            }];
            sidecar_client::verify_signed_provider_manifest_with_keys(
                &manifest,
                &bin_path,
                &plat,
                &keyring,
            )
            .expect("valid signed manifest must verify");

            // Tamper copied binary by appending 1 byte -> must fail closed!
            let tamper_dir = tempdir().expect("tamper_dir");
            let tampered_bin = tamper_dir.path().join("mipo-memory-pro-tampered");
            let mut bytes = std::fs::read(&bin_path).expect("read");
            bytes.push(0x41);
            std::fs::write(&tampered_bin, &bytes).expect("write tampered");
            let tamper_err = sidecar_client::verify_signed_provider_manifest_with_keys(
                &manifest,
                &tampered_bin,
                &plat,
                &keyring,
            )
            .expect_err("tampered binary must fail verification");
            assert!(tamper_err.contains("INTEGRITY_MISMATCH") || tamper_err.contains("SIZE_MISMATCH"));
        }

        // 3. Full 7-step closed loop over local Vault + keep_both + chosenActiveMemoryId + feedback + task.finish + uninstall continuity + backup/restore
        let dir = tempdir().expect("tempdir");
        let db_path = dir.path().join("vault-local.db");
        let master_key = crate::vault::crypto::SymmetricKey::random().expect("key");
        let vault: crate::vault::SharedVault = std::sync::Arc::new(crate::vault::Vault::new(
            db_path.clone(),
            crate::vault::keys::KeySource::Ephemeral { key: master_key.clone() },
        ));
        vault.unlock().expect("unlock");

        let save_a = crate::sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-cl",
            "codex",
            "memory.save",
            &json!({
                "kind": "project",
                "project": "closed-loop",
                "title": "Cache runtime backend",
                "summary": "Uses Redis 7.0",
                "body": "The closed-loop service currently uses Redis 7.0 as distributed cache.",
                "anchors": ["cache", "redis"],
                "importance": 0.9,
            }),
            true,
        )
        .expect("save a ok")
        .unwrap();
        let id_a = save_a["record"]["id"].as_str().unwrap().to_owned();
        std::thread::sleep(std::time::Duration::from_millis(5));

        // Save conflicting stack migration memory -> hook automatically creates pending proposal
        let save_b = crate::sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-cl",
            "claude-code",
            "memory.save",
            &json!({
                "kind": "project",
                "project": "closed-loop",
                "title": "Cache runtime backend",
                "summary": "Migrated to Valkey 8.0",
                "body": "The closed-loop service migrated from Redis 7.0 to Valkey 8.0.",
                "anchors": ["cache", "valkey"],
                "importance": 0.95,
            }),
            true,
        )
        .expect("save b ok")
        .unwrap();
        let id_b = save_b["record"]["id"].as_str().unwrap().to_owned();
        assert!(save_b["intel_proposals_created"].as_u64().unwrap_or(0) >= 1);

        // Save near-duplicate of id_b -> hook creates pending merge proposal
        let _save_dup = crate::sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-cl",
            "cursor",
            "memory.save",
            &json!({
                "kind": "project",
                "project": "closed-loop",
                "title": "Cache backend uses Valkey 8.0",
                "summary": "Migrated to Valkey 8.0 cache",
                "body": "The closed-loop service migrated from Redis 7.0 to Valkey 8.0 for licensing freedom.",
                "anchors": ["cache", "valkey"],
                "importance": 0.9,
            }),
            true,
        )
        .expect("save dup ok")
        .unwrap();

        let pending = governance::list_proposals(&vault, "local", Some("pending_review")).expect("list pending");
        assert!(!pending.is_empty(), "expected pending proposals from memory.save hooks");

        // Resolve conflict proposal via `keep_both`, then verify coexisting metadata and revert!
        let conflict_prop = pending
            .iter()
            .find(|p| matches!(p.kind.as_str(), "temporal_supersede" | "contradiction"))
            .expect("conflict proposal created on save");
        let keep_res = handle_host_rpc(
            "memory.intel.proposal.keep_both",
            &json!({ "proposalId": conflict_prop.proposal_id, "note": "Keep staging + prod history" }),
            &vault,
            "official",
            "dev-cl",
            true,
            "local",
            "",
        )
        .expect("handled")
        .expect("keep_both ok");
        assert_eq!(keep_res["keepBoth"], json!(true));
        let rec_a_co = crate::sync::local_ops::local_memory_get(&vault, "local", &id_a).unwrap().unwrap();
        assert_eq!(rec_a_co["status"], json!("active"));
        assert_eq!(rec_a_co["conflict_resolved_mode"], json!("keep_both"));

        let keep_snap_id = keep_res["snapshot"]["snapshot_id"].as_str().unwrap().to_owned();
        handle_host_rpc(
            "memory.intel.snapshot.revert",
            &json!({ "snapshotId": keep_snap_id }),
            &vault,
            "official",
            "dev-cl",
            true,
            "local",
            "",
        )
        .expect("handled")
        .expect("revert keep_both ok");
        let rec_a_restored = crate::sync::local_ops::local_memory_get(&vault, "local", &id_a).unwrap().unwrap();
        assert!(rec_a_restored.get("conflict_resolved_mode").is_none());

        // Apply again with explicit chosenActiveMemoryId (choose id_b!)
        let conflict_re_saved = governance::save_proposal(
            &vault,
            "local",
            GovernanceProposal {
                proposal_id: "prop_reapply_choice".to_owned(),
                kind: "contradiction".to_owned(),
                status: "pending_review".to_owned(),
                provider_id: "mipo.memory.pro".to_owned(),
                protocol: PROTOCOL_VERSION.to_owned(),
                target_memory_ids: vec![id_a.clone(), id_b.clone()],
                active_memory_id: Some(id_a.clone()),
                confidence: 0.9,
                reason: "Choose final active fact".to_owned(),
                requires_approval: true,
                reversible: true,
                ..Default::default()
            },
        )
        .unwrap();
        let choice_apply = handle_host_rpc(
            "memory.intel.proposal.apply",
            &json!({
                "proposalId": conflict_re_saved.proposal_id,
                "approved": true,
                "chosenActiveMemoryId": id_b,
            }),
            &vault,
            "official",
            "dev-cl",
            true,
            "local",
            "",
        )
        .unwrap()
        .expect("chosen apply ok");
        assert_eq!(choice_apply["applied"], json!(true));
        let rec_a_hist = crate::sync::local_ops::local_memory_get(&vault, "local", &id_a).unwrap().unwrap();
        assert_eq!(rec_a_hist["status"], json!("historical"));
        assert_eq!(rec_a_hist["superseded_by"], json!(id_b));

        // Step 6 & 7: Recall inspect -> recall history -> local memory.feedback -> task.finish outcome
        let inspect = handle_host_rpc(
            "memory.intel.recall.inspect",
            &json!({ "query": "Valkey 8.0 cache", "project": "closed-loop", "topK": 5, "tokenBudget": 500 }),
            &vault,
            "official",
            "dev-cl",
            true,
            "local",
            "",
        )
        .unwrap()
        .expect("inspect ok");
        assert!(!inspect["ranked"].as_array().unwrap().is_empty());

        let hist = handle_host_rpc(
            "memory.intel.recall.history",
            &json!({ "limit": 10 }),
            &vault,
            "official",
            "dev-cl",
            true,
            "local",
            "",
        )
        .unwrap()
        .expect("history ok");
        assert!(!hist["history"].as_array().unwrap().is_empty());

        let fb_res = crate::sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-cl",
            "codex",
            "memory.feedback",
            &json!({ "memory_id": id_b, "helpful": true, "note": "Solved Redis license migration" }),
            true,
        )
        .expect("feedback ok")
        .unwrap();
        assert_eq!(fb_res["record"]["successes"], json!(1));

        let dash = handle_host_rpc(
            "memory.intel.dashboard",
            &json!({}),
            &vault,
            "official",
            "dev-cl",
            true,
            "local",
            "",
        )
        .unwrap()
        .expect("dashboard ok");
        assert!(dash["qualitySummary"]["totalMemories"].as_u64().unwrap_or(0) >= 3);

        // Task finish with recalled_memory_ids triggers evaluate_outcome & increments successes again!
        let began = crate::sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-cl",
            "codex",
            "task.begin",
            &json!({ "project": "closed-loop", "goal": "Verify cache switch" }),
            true,
        )
        .unwrap()
        .unwrap();
        let tid = began["task_id"].as_str().unwrap().to_owned();
        let _finished = crate::sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-cl",
            "codex",
            "task.finish",
            &json!({
                "task_id": tid,
                "result": "passed",
                "validation_summary": "Valkey verified",
                "recalled_memory_ids": [id_b],
            }),
            true,
        )
        .unwrap()
        .unwrap();
        let rec_b_after = crate::sync::local_ops::local_memory_get(&vault, "local", &id_b).unwrap().unwrap();
        assert_eq!(rec_b_after["successes"], json!(2));

        // Handoff outcome must remain unverified and MUST NOT award positive feedback.
        let basic_handoff = BasicMemoryProvider
            .evaluate_outcome(&EvaluateOutcomeRequest {
                task_id: "t-handoff".into(),
                result: "handoff".into(),
                validation_summary: "Handed off before verification".into(),
                blocked_reason: None,
                recalled_memory_ids: vec![id_b.clone()],
            })
            .unwrap();
        assert_eq!(basic_handoff.outcome_class, "handoff");
        assert!(!basic_handoff.verified);
        assert!(basic_handoff.suggested_feedback.is_empty());

        let begun_handoff = crate::sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-cl",
            "codex",
            "task.begin",
            &json!({ "project": "closed-loop", "goal": "Partial handoff task" }),
            true,
        )
        .unwrap()
        .unwrap();
        let tid_handoff = begun_handoff["task_id"].as_str().unwrap().to_owned();
        let _finished_handoff = crate::sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-cl",
            "codex",
            "task.finish",
            &json!({
                "task_id": tid_handoff,
                "result": "handoff",
                "blocked_reason": "Need human sign-off before deployment",
                "recalled_memory_ids": [id_b.clone()],
            }),
            true,
        )
        .unwrap()
        .unwrap();
        let rec_b_after_handoff = crate::sync::local_ops::local_memory_get(&vault, "local", &id_b).unwrap().unwrap();
        assert_eq!(
            rec_b_after_handoff["successes"],
            json!(2),
            "handoff must not increment recalled memory successes"
        );

        // Uninstall Pro / Basic-only continuity + Vault backup/restore verification
        let exported_before = crate::sync::local_ops::local_memory_list(&vault, "local", false).unwrap();
        assert!(exported_before.len() >= 3);
        let backup_path = dir.path().join("vault-backup.db");
        vault.lock().expect("lock for backup");
        std::fs::copy(&db_path, &backup_path).expect("copy backup db");
        vault.unlock().expect("re-unlock");
        let restored_vault: crate::vault::SharedVault = std::sync::Arc::new(crate::vault::Vault::new(
            backup_path,
            crate::vault::keys::KeySource::Ephemeral { key: master_key },
        ));
        restored_vault.unlock().expect("unlock backup");
        let exported_after_restore = crate::sync::local_ops::local_memory_list(&restored_vault, "local", false).unwrap();
        assert_eq!(exported_after_restore.len(), exported_before.len());
    }
}
