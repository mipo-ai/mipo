//! Public versioned Memory Intelligence API protocol (`mipo.memory.intel.v1`).
//!
//! Defines stable request/response DTOs, capability discovery payloads,
//! auditable governance proposals, and revision snapshots shared between
//! MIPO Open Core (`BasicMemoryProvider`), optional commercial Pro sidecars,
//! and third-party compatible providers over JSON-RPC 2.0 stdio.

#![allow(dead_code)]

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub const PROTOCOL_VERSION: &str = "mipo.memory.intel.v1";
pub const PROTOCOL_MAJOR: u32 = 1;

pub const METHOD_CAPABILITIES: &str = "intel.capabilities";
pub const METHOD_CAPTURE_ANALYZE: &str = "intel.capture_analyze";
pub const METHOD_DEDUPLICATE: &str = "intel.deduplicate";
pub const METHOD_PROPOSE_MERGE: &str = "intel.propose_merge";
pub const METHOD_DETECT_CONFLICT: &str = "intel.detect_conflict";
pub const METHOD_RANK_RECALL: &str = "intel.rank_recall";
pub const METHOD_EVALUATE_MEMORY: &str = "intel.evaluate_memory";
pub const METHOD_EXTRACT_EXPERIENCE: &str = "intel.extract_experience";
pub const METHOD_EVALUATE_OUTCOME: &str = "intel.evaluate_outcome";
pub const METHOD_SUGGEST_SKILL: &str = "intel.suggest_skill";
pub const METHOD_EVOLVE_SKILL: &str = "intel.evolve_skill";

pub const ALL_METHODS: [&str; 11] = [
    METHOD_CAPABILITIES,
    METHOD_CAPTURE_ANALYZE,
    METHOD_DEDUPLICATE,
    METHOD_PROPOSE_MERGE,
    METHOD_DETECT_CONFLICT,
    METHOD_RANK_RECALL,
    METHOD_EVALUATE_MEMORY,
    METHOD_EXTRACT_EXPERIENCE,
    METHOD_EVALUATE_OUTCOME,
    METHOD_SUGGEST_SKILL,
    METHOD_EVOLVE_SKILL,
];

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub struct ProviderCapabilities {
    pub protocol: String,
    pub protocol_major: u32,
    pub provider_id: String,
    pub provider_version: String,
    /// `"basic"` | `"pro"` | `"third_party"`
    pub tier: String,
    pub offline_only: bool,
    #[serde(default)]
    pub supported_methods: Vec<String>,
    #[serde(default)]
    pub notes: String,
}

/// Checks whether a reported provider capability payload matches our supported
/// major protocol version (`mipo.memory.intel.v1`).
pub fn is_compatible_protocol(caps: &ProviderCapabilities) -> bool {
    caps.protocol.trim() == PROTOCOL_VERSION && caps.protocol_major == PROTOCOL_MAJOR
}

/// Minimal-data memory slice passed to providers. Never includes database paths,
/// SQLCipher keys, master keys, or local-only credential fields.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub struct MemorySlice {
    pub id: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub anchors: Vec<String>,
    #[serde(default)]
    pub source_agent: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub verification: String,
    #[serde(default)]
    pub task_kind: String,
    #[serde(default)]
    pub importance: Option<f64>,
    #[serde(default)]
    pub confidence: Option<f64>,
    #[serde(default)]
    pub reinforced: i64,
    #[serde(default)]
    pub successes: i64,
    #[serde(default)]
    pub failures: i64,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
    #[serde(default)]
    pub applies_when: Value,
    #[serde(default)]
    pub does_not_apply_when: Value,
}

impl MemorySlice {
    /// Converts a decrypted vault record JSON value into a bounded `MemorySlice`,
    /// truncating `body` to `max_body_chars` to enforce minimal IPC exposure.
    pub fn from_record(rec: &Value, max_body_chars: usize) -> Self {
        let anchors = match rec.get("anchors") {
            Some(Value::Array(items)) => items
                .iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .collect(),
            Some(Value::Object(map)) => map
                .values()
                .filter_map(Value::as_str)
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .collect(),
            _ => Vec::new(),
        };
        let raw_body = rec
            .get("body")
            .or_else(|| rec.get("content"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let body = if max_body_chars == 0 {
            raw_body.to_owned()
        } else {
            raw_body.chars().take(max_body_chars).collect()
        };
        Self {
            id: rec.get("id").and_then(Value::as_str).unwrap_or("").to_owned(),
            kind: rec.get("kind").and_then(Value::as_str).unwrap_or("fact").to_owned(),
            project: rec.get("project").and_then(Value::as_str).unwrap_or("").to_owned(),
            title: rec.get("title").and_then(Value::as_str).unwrap_or("").to_owned(),
            summary: rec.get("summary").and_then(Value::as_str).unwrap_or("").to_owned(),
            body,
            anchors,
            source_agent: rec.get("source_agent").and_then(Value::as_str).unwrap_or("").to_owned(),
            status: rec.get("status").and_then(Value::as_str).unwrap_or("active").to_owned(),
            verification: rec.get("verification").and_then(Value::as_str).unwrap_or("verified").to_owned(),
            task_kind: rec.get("task_kind").and_then(Value::as_str).unwrap_or("").to_owned(),
            importance: rec.get("importance").and_then(Value::as_f64),
            confidence: rec.get("confidence").and_then(Value::as_f64),
            reinforced: rec.get("reinforced").and_then(Value::as_i64).unwrap_or(0),
            successes: rec.get("successes").and_then(Value::as_i64).unwrap_or(0),
            failures: rec.get("failures").and_then(Value::as_i64).unwrap_or(0),
            created_at: rec.get("created_at").and_then(Value::as_i64).unwrap_or(0),
            updated_at: rec.get("updated_at").and_then(Value::as_i64).unwrap_or(0),
            applies_when: rec.get("applies_when").cloned().unwrap_or(Value::Null),
            does_not_apply_when: rec.get("does_not_apply_when").cloned().unwrap_or(Value::Null),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub struct SkillSlice {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub triggers: Vec<String>,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub updated_at: i64,
}

impl SkillSlice {
    pub fn from_entity(val: &Value) -> Self {
        let triggers = val
            .get("triggers")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        Self {
            id: val
                .get("id")
                .or_else(|| val.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
            name: val.get("name").and_then(Value::as_str).unwrap_or("").to_owned(),
            description: val.get("description").and_then(Value::as_str).unwrap_or("").to_owned(),
            triggers,
            status: val.get("status").and_then(Value::as_str).unwrap_or("active").to_owned(),
            updated_at: val.get("updated_at").and_then(Value::as_i64).unwrap_or(0),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub struct EvidenceItem {
    pub memory_id: String,
    #[serde(default)]
    pub timestamp: i64,
    #[serde(default)]
    pub source_agent: String,
    #[serde(default)]
    pub excerpt: String,
}

/// Proposed mutation returned by an intelligence provider. Providers NEVER mutate
/// Vault directly; Host validates, persists, requests user approval when required,
/// snapshots affected records before applying, and supports full revert.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub struct GovernanceProposal {
    pub proposal_id: String,
    /// `"merge"` | `"temporal_supersede"` | `"contradiction"` | `"skill_draft"` | `"skill_update"` | `"archive_low_value"`
    pub kind: String,
    /// `"pending_review"` | `"applied"` | `"dismissed"` | `"reverted"`
    pub status: String,
    #[serde(default)]
    pub provider_id: String,
    #[serde(default)]
    pub protocol: String,
    #[serde(default)]
    pub target_memory_ids: Vec<String>,
    #[serde(default)]
    pub active_memory_id: Option<String>,
    #[serde(default)]
    pub confidence: f64,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub evidence: Vec<EvidenceItem>,
    pub requires_approval: bool,
    pub reversible: bool,
    #[serde(default)]
    pub conflict_type: String,
    #[serde(default)]
    pub relation_class: String,
    #[serde(default)]
    pub quality_score: Option<f64>,
    #[serde(default)]
    pub proposed_record: Option<Value>,
    #[serde(default)]
    pub proposed_skill: Option<Value>,
    #[serde(default)]
    pub snapshot_id: Option<String>,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
    #[serde(default)]
    pub resolution_note: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub struct RevisionSnapshot {
    pub snapshot_id: String,
    pub proposal_id: String,
    pub operation: String,
    pub created_at: i64,
    #[serde(default)]
    pub reverted_at: Option<i64>,
    #[serde(default)]
    pub records_before: Vec<Value>,
    #[serde(default)]
    pub created_memory_ids: Vec<String>,
    #[serde(default)]
    pub created_skill_ids: Vec<String>,
    #[serde(default)]
    pub pre_apply_revisions: BTreeMap<String, i64>,
    #[serde(default)]
    pub post_apply_revisions: BTreeMap<String, i64>,
}

// ---------------------------------------------------------------------------
// Method 1: intel.capture_analyze
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct CaptureAnalyzeRequest {
    pub kind: String,
    pub project: String,
    pub title: String,
    pub summary: String,
    pub body: String,
    #[serde(default)]
    pub anchors: Vec<String>,
    #[serde(default)]
    pub source_agent: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct CaptureAnalyzeResponse {
    pub accepted: bool,
    #[serde(default)]
    pub warnings: Vec<String>,
    #[serde(default)]
    pub rejection_code: Option<String>,
    #[serde(default)]
    pub suggested_anchors: Vec<String>,
    #[serde(default)]
    pub normalized_fingerprint: String,
    #[serde(default)]
    pub estimated_quality: f64,
}

// ---------------------------------------------------------------------------
// Method 2: intel.deduplicate
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct DeduplicateRequest {
    pub candidate: MemorySlice,
    #[serde(default)]
    pub existing: Vec<MemorySlice>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub struct DeduplicateMatch {
    pub memory_id: String,
    pub similarity: f64,
    pub reason: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct DeduplicateResponse {
    /// `"NEW"` | `"REINFORCE"` | `"CORRECT"`
    pub verdict: String,
    pub confidence: f64,
    #[serde(default)]
    pub matched_id: Option<String>,
    #[serde(default)]
    pub matches: Vec<DeduplicateMatch>,
    #[serde(default)]
    pub reason: String,
}

// ---------------------------------------------------------------------------
// Method 3: intel.propose_merge
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct ProposeMergeRequest {
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub memories: Vec<MemorySlice>,
    #[serde(default)]
    pub max_proposals: usize,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct ProposeMergeResponse {
    #[serde(default)]
    pub proposals: Vec<GovernanceProposal>,
}

// ---------------------------------------------------------------------------
// Method 4: intel.detect_conflict
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct DetectConflictRequest {
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub memories: Vec<MemorySlice>,
    #[serde(default)]
    pub max_proposals: usize,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct DetectConflictResponse {
    #[serde(default)]
    pub proposals: Vec<GovernanceProposal>,
}

// ---------------------------------------------------------------------------
// Method 5: intel.rank_recall
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct RankRecallRequest {
    #[serde(default)]
    pub query: String,
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub task_kind: String,
    #[serde(default)]
    pub agent: String,
    #[serde(default)]
    pub anchors: Vec<String>,
    pub top_k: usize,
    #[serde(default)]
    pub token_budget: usize,
    #[serde(default)]
    pub candidates: Vec<MemorySlice>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub struct RankedMemoryItem {
    pub memory_id: String,
    pub score: f64,
    #[serde(default)]
    pub anchor_hits: usize,
    #[serde(default)]
    pub explanation: String,
    #[serde(default)]
    pub confidence_band: String,
    #[serde(default)]
    pub token_estimate: usize,
    #[serde(default)]
    pub score_breakdown: Value,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub struct FilteredCandidate {
    pub memory_id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub score: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct RankRecallResponse {
    #[serde(default)]
    pub ranked: Vec<RankedMemoryItem>,
    #[serde(default)]
    pub filtered_out: Vec<FilteredCandidate>,
    #[serde(default)]
    pub total_tokens: usize,
    #[serde(default)]
    pub budget_truncated: usize,
}

// ---------------------------------------------------------------------------
// Method 6: intel.evaluate_memory
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct EvaluateMemoryRequest {
    #[serde(default)]
    pub memories: Vec<MemorySlice>,
    pub now_ms: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct MemoryQualityScore {
    pub memory_id: String,
    pub health_score: f64,
    #[serde(default)]
    pub flags: Vec<String>,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct EvaluateMemoryResponse {
    #[serde(default)]
    pub scores: Vec<MemoryQualityScore>,
}

// ---------------------------------------------------------------------------
// Method 7: intel.extract_experience
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct ExtractExperienceRequest {
    pub task_id: String,
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub goal: String,
    #[serde(default)]
    pub result: String,
    #[serde(default)]
    pub validation_summary: String,
    #[serde(default)]
    pub explicit_experience: String,
    #[serde(default)]
    pub step_notes: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct ExperienceCandidate {
    pub title: String,
    pub body: String,
    pub repeatability_score: f64,
    #[serde(default)]
    pub anchors: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct ExtractExperienceResponse {
    #[serde(default)]
    pub candidates: Vec<ExperienceCandidate>,
}

// ---------------------------------------------------------------------------
// Method 8: intel.evaluate_outcome
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct EvaluateOutcomeRequest {
    pub task_id: String,
    pub result: String,
    #[serde(default)]
    pub validation_summary: String,
    #[serde(default)]
    pub blocked_reason: Option<String>,
    #[serde(default)]
    pub recalled_memory_ids: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct EvaluateOutcomeResponse {
    pub outcome_class: String,
    pub verified: bool,
    pub summary: String,
    #[serde(default)]
    pub suggested_feedback: BTreeMap<String, bool>,
}

// ---------------------------------------------------------------------------
// Method 9: intel.suggest_skill
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct SuggestSkillRequest {
    #[serde(default)]
    pub query: String,
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub skills: Vec<SkillSlice>,
    pub limit: usize,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct SuggestedSkill {
    pub skill_id: String,
    pub score: f64,
    #[serde(default)]
    pub reason: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct SuggestSkillResponse {
    #[serde(default)]
    pub suggestions: Vec<SuggestedSkill>,
}

// ---------------------------------------------------------------------------
// Method 10: intel.evolve_skill
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct EvolveSkillRequest {
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub experiences: Vec<MemorySlice>,
    #[serde(default)]
    pub existing_skills: Vec<SkillSlice>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct EvolveSkillResponse {
    #[serde(default)]
    pub proposals: Vec<GovernanceProposal>,
}

pub fn slice_metadata_summary(slices: &[MemorySlice]) -> Value {
    json!({
        "count": slices.len(),
        "protocol": PROTOCOL_VERSION,
    })
}
