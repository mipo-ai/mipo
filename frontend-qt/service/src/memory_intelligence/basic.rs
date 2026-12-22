//! Always-free Apache-2.0 BasicMemoryProvider implementing `mipo.memory.intel.v1`.
//!
//! Uses purely deterministic local lexical rules and normalized matching —
//! zero external network calls, zero license checks, zero artificial limits.

#![allow(dead_code)]

use super::MemoryIntelligenceProvider;
use super::protocol::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

pub struct BasicMemoryProvider;

impl Default for BasicMemoryProvider {
    fn default() -> Self {
        Self
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub(crate) fn normalize_text(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn fingerprint_slice(kind: &str, title: &str, summary: &str, body: &str) -> String {
    let payload = format!(
        "{kind}\n{}\n{}\n{}",
        normalize_text(title),
        normalize_text(summary),
        normalize_text(body)
    );
    let digest = Sha256::digest(payload.as_bytes());
    hex::encode_lower(&digest)
}

mod hex {
    pub fn encode_lower(bytes: &[u8]) -> String {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut out = String::with_capacity(bytes.len() * 2);
        for &b in bytes {
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0f) as usize] as char);
        }
        out
    }
}

fn lexical_tokens(text: &str) -> HashSet<String> {
    let mut set = HashSet::new();
    let norm = normalize_text(text);
    for word in norm.split_whitespace() {
        if word.is_empty() {
            continue;
        }
        let non_ascii_cjk: Vec<char> = word.chars().filter(|c| !c.is_ascii()).collect();
        if non_ascii_cjk.is_empty() {
            set.insert(word.to_owned());
        } else {
            // Keep whole token plus CJK character bigrams so Chinese phrases
            // without whitespace still get basic lexical overlap.
            set.insert(word.to_owned());
            for ch in &non_ascii_cjk {
                set.insert(ch.to_string());
            }
            for win in non_ascii_cjk.windows(2) {
                set.insert(format!("{}{}", win[0], win[1]));
            }
        }
    }
    set
}

fn jaccard<T: Eq + std::hash::Hash>(a: &HashSet<T>, b: &HashSet<T>) -> f64 {
    if a.is_empty() && b.is_empty() {
        return 0.0;
    }
    let inter = a.intersection(b).count() as f64;
    let union = a.union(b).count() as f64;
    if union <= 0.0 { 0.0 } else { inter / union }
}

fn has_token_prefix_with_len(text: &str, prefix: &str, min_tail_len: usize, allow_dash_underscore: bool) -> bool {
    let mut start = 0;
    while let Some(pos) = text[start..].find(prefix) {
        let idx = start + pos;
        let boundary_ok = idx == 0
            || !text[..idx]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
        if boundary_ok {
            let tail = &text[idx + prefix.len()..];
            let tail_len = tail
                .bytes()
                .take_while(|b| {
                    b.is_ascii_alphanumeric()
                        || (allow_dash_underscore && (*b == b'-' || *b == b'_'))
                        || (!allow_dash_underscore && *b == b'_')
                })
                .count();
            if tail_len >= min_tail_len {
                return true;
            }
        }
        start = idx + prefix.len();
    }
    false
}

fn has_aws_akia_key(text: &str) -> bool {
    let mut start = 0;
    while let Some(pos) = text[start..].find("AKIA") {
        let idx = start + pos;
        let boundary_ok = idx == 0
            || !text[..idx]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphanumeric());
        let tail = &text[idx + 4..];
        let tail_ok = tail.len() >= 16
            && tail.bytes().take(16).all(|b| b.is_ascii_digit() || b.is_ascii_uppercase())
            && !tail.as_bytes().get(16).is_some_and(|b| b.is_ascii_alphanumeric());
        if boundary_ok && tail_ok {
            return true;
        }
        start = idx + 4;
    }
    false
}

fn has_jwt_token(text: &str) -> bool {
    let is_b64 = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'-';
    for token in text.split_whitespace() {
        let trimmed = token.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '.' && c != '_' && c != '-');
        let mut parts = trimmed.split('.');
        if let (Some(a), Some(b), Some(c), None) = (parts.next(), parts.next(), parts.next(), parts.next())
            && a.starts_with("eyJ")
            && b.starts_with("eyJ")
            && a.len() >= 10
            && b.len() >= 10
            && c.len() >= 10
            && a.bytes().all(is_b64)
            && b.bytes().all(is_b64)
            && c.bytes().all(is_b64)
        {
            return true;
        }
    }
    false
}

fn has_bearer_secret(lower: &str) -> bool {
    let is_tok = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'~' | b'+' | b'/' | b'-');
    let mut start = 0;
    while let Some(pos) = lower[start..].find("bearer") {
        let idx = start + pos;
        let boundary_ok = idx == 0
            || !lower[..idx]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
        let rest = &lower[idx + 6..];
        if boundary_ok && rest.bytes().next().is_some_and(|b| b.is_ascii_whitespace()) {
            let trimmed = rest.trim_start();
            let tok_len = trimmed.bytes().take_while(|b| is_tok(*b)).count();
            if tok_len >= 24 {
                return true;
            }
        }
        start = idx + 6;
    }
    false
}

fn has_key_value_secret(lower: &str) -> bool {
    const KEYS: &[&str] = &[
        "password",
        "passwd",
        "pwd",
        "secret_key",
        "secret",
        "api_key",
        "api-key",
        "access_token",
        "access-token",
        "auth_token",
        "auth-token",
    ];
    for key in KEYS {
        let mut start = 0;
        while let Some(pos) = lower[start..].find(key) {
            let idx = start + pos;
            let boundary_ok = idx == 0
                || !lower[..idx]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
            let mut rest = &lower[idx + key.len()..];
            if boundary_ok {
                rest = rest.trim_start_matches([' ', '\t']);
                if let Some(after_sep) = rest.strip_prefix(':').or_else(|| rest.strip_prefix('=')) {
                    let val = after_sep.trim_start_matches([' ', '\t', '"', '\'']);
                    let val_len = val
                        .bytes()
                        .take_while(|b| !b.is_ascii_whitespace() && *b != b'"' && *b != b'\'' && *b != b',')
                        .count();
                    if val_len >= 6 {
                        return true;
                    }
                }
            }
            start = idx + key.len();
        }
    }
    false
}

fn has_cookie_header(lower: &str) -> bool {
    for line in lower.lines() {
        let trimmed = line.trim_start();
        let rest = trimmed
            .strip_prefix("set-cookie")
            .or_else(|| trimmed.strip_prefix("cookie"));
        if let Some(r) = rest {
            let r = r.trim_start_matches([' ', '\t']);
            if let Some(after_colon) = r.strip_prefix(':') {
                let kv = after_colon.trim();
                if let Some(eq_idx) = kv.find('=')
                    && eq_idx > 0
                    && !kv[..eq_idx].contains(char::is_whitespace)
                    && eq_idx + 1 < kv.len()
                {
                    return true;
                }
            }
        }
    }
    false
}

pub(crate) fn contains_secret_pattern(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    if lower.contains("-----begin") && lower.contains("private key-----") {
        return true;
    }
    if has_aws_akia_key(text) || has_jwt_token(text) || has_bearer_secret(&lower) || has_cookie_header(&lower) {
        return true;
    }
    for prefix in ["ghp_", "gho_", "ghu_", "ghs_", "ghr_"] {
        if has_token_prefix_with_len(text, prefix, 20, false) {
            return true;
        }
    }
    if has_token_prefix_with_len(text, "github_pat_", 30, true)
        || has_token_prefix_with_len(text, "sk-ant-", 20, true)
        || has_token_prefix_with_len(text, "sk-proj-", 20, true)
        || has_token_prefix_with_len(text, "sk-", 24, true)
    {
        return true;
    }
    for prefix in ["xoxa-", "xoxb-", "xoxp-", "xoxr-", "xoxs-"] {
        if has_token_prefix_with_len(text, prefix, 10, true) {
            return true;
        }
    }
    has_key_value_secret(&lower)
}

fn looks_like_log_line(line: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return false;
    }
    if (trimmed.starts_with("at ") && trimmed.contains('(') && trimmed.contains(')'))
        || (trimmed.starts_with("File ") && trimmed.contains(", line "))
        || trimmed.starts_with("Traceback")
        || (trimmed.starts_with('#') && trimmed.contains(" 0x"))
    {
        return true;
    }
    for prefix in ["[DEBUG]", "[INFO]", "[WARN]", "[WARNING]", "[ERROR]", "[TRACE]", "DEBUG ", "INFO ", "WARN ", "ERROR ", "TRACE "] {
        if trimmed.starts_with(prefix) {
            return true;
        }
    }
    // Timestamped line YYYY-MM-DD HH:MM or YYYY-MM-DDTHH:MM
    let b = trimmed.as_bytes();
    if b.len() >= 16
        && b[0..4].iter().all(|c| c.is_ascii_digit())
        && b[4] == b'-'
        && b[5..7].iter().all(|c| c.is_ascii_digit())
        && b[7] == b'-'
        && b[8..10].iter().all(|c| c.is_ascii_digit())
        && (b[10] == b'T' || b[10] == b' ')
        && b[11..13].iter().all(|c| c.is_ascii_digit())
        && b[13] == b':'
        && b[14..16].iter().all(|c| c.is_ascii_digit())
    {
        return true;
    }
    false
}

pub(crate) fn is_raw_log_dump(body: &str) -> bool {
    let lines: Vec<&str> = body.lines().filter(|l| !l.trim().is_empty()).collect();
    if lines.len() < 5 {
        return false;
    }
    let log_lines = lines.iter().filter(|l| looks_like_log_line(l)).count();
    log_lines * 10 >= lines.len() * 8
}

pub(crate) fn weighted_body_length(body: &str) -> usize {
    body.trim()
        .chars()
        .map(|c| {
            let latin = c.is_ascii_alphabetic() || ('\u{00C0}'..='\u{024F}').contains(&c);
            if c.is_alphabetic() && !latin { 3 } else { 1 }
        })
        .sum()
}

fn make_proposal_id(prefix: &str, ids: &[String]) -> String {
    let mut sorted = ids.to_vec();
    sorted.sort();
    let digest = Sha256::digest(format!("{prefix}:{}", sorted.join("|")).as_bytes());
    format!("prop_{prefix}_{}", &hex::encode_lower(&digest)[..16])
}

fn slice_is_active(m: &MemorySlice) -> bool {
    !matches!(m.status.as_str(), "consolidated" | "historical" | "reverted")
}

fn shared_anchor_count(a: &MemorySlice, b: &MemorySlice) -> usize {
    let sa: HashSet<String> = a.anchors.iter().map(|s| s.to_ascii_lowercase()).collect();
    let sb: HashSet<String> = b.anchors.iter().map(|s| s.to_ascii_lowercase()).collect();
    sa.intersection(&sb).count()
}

fn excerpt_of(m: &MemorySlice) -> String {
    let base = if m.summary.trim().is_empty() { &m.body } else { &m.summary };
    base.chars().take(160).collect()
}

impl MemoryIntelligenceProvider for BasicMemoryProvider {
    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            protocol: PROTOCOL_VERSION.to_owned(),
            protocol_major: PROTOCOL_MAJOR,
            provider_id: "mipo.basic".to_owned(),
            provider_version: env!("CARGO_PKG_VERSION").to_owned(),
            tier: "basic".to_owned(),
            offline_only: true,
            supported_methods: ALL_METHODS.iter().map(|s| (*s).to_owned()).collect(),
            notes: "Apache-2.0 Open Core local lexical baseline provider".to_owned(),
        }
    }

    fn capture_analyze(&self, req: &CaptureAnalyzeRequest) -> Result<CaptureAnalyzeResponse, String> {
        let mut warnings = Vec::new();
        let combined = format!("{}\n{}\n{}\n{}", req.title, req.summary, req.body, req.anchors.join(" "));
        if contains_secret_pattern(&combined) {
            return Ok(CaptureAnalyzeResponse {
                accepted: false,
                warnings: vec!["Detected credential/secret material in memory payload".to_owned()],
                rejection_code: Some("MEMORY_SENSITIVE_CONTENT".to_owned()),
                suggested_anchors: Vec::new(),
                normalized_fingerprint: String::new(),
                estimated_quality: 0.0,
            });
        }
        let total_bytes = req.title.len() + req.summary.len() + req.body.len();
        if req.title.chars().count() > 200
            || req.summary.chars().count() > 2000
            || req.body.chars().count() > 60_000
            || total_bytes > 65_536
        {
            return Ok(CaptureAnalyzeResponse {
                accepted: false,
                warnings: vec!["Memory payload exceeds maximum length/size bounds (64 KB)".to_owned()],
                rejection_code: Some("MEMORY_TOO_LARGE".to_owned()),
                suggested_anchors: Vec::new(),
                normalized_fingerprint: String::new(),
                estimated_quality: 0.0,
            });
        }
        let trimmed_body = req.body.trim();
        if is_raw_log_dump(trimmed_body) {
            return Ok(CaptureAnalyzeResponse {
                accepted: false,
                warnings: vec!["This looks like a raw log dump; keep the conclusion drawn from it instead".to_owned()],
                rejection_code: Some("MEMORY_LOW_VALUE".to_owned()),
                suggested_anchors: Vec::new(),
                normalized_fingerprint: String::new(),
                estimated_quality: 0.1,
            });
        }
        let mut quality: f64 = 0.72;
        if req.title.trim().is_empty() {
            warnings.push("Title is empty".to_owned());
            quality -= 0.25;
        }
        let weighted = weighted_body_length(trimmed_body);
        if weighted < 40 {
            warnings.push("Body is short; include context and applicability".to_owned());
            quality -= 0.25;
        }
        let mut anchors: BTreeSet<String> = req
            .anchors
            .iter()
            .map(|a| a.trim().to_ascii_lowercase())
            .filter(|a| !a.is_empty())
            .collect();
        if !req.project.trim().is_empty() {
            anchors.insert(req.project.trim().to_ascii_lowercase());
        }
        Ok(CaptureAnalyzeResponse {
            accepted: true,
            warnings,
            rejection_code: None,
            suggested_anchors: anchors.into_iter().take(12).collect(),
            normalized_fingerprint: fingerprint_slice(&req.kind, &req.title, &req.summary, &req.body),
            estimated_quality: quality.clamp(0.1, 1.0),
        })
    }

    fn deduplicate(&self, req: &DeduplicateRequest) -> Result<DeduplicateResponse, String> {
        let cand_fp = fingerprint_slice(
            &req.candidate.kind,
            &req.candidate.title,
            &req.candidate.summary,
            &req.candidate.body,
        );
        let cand_tokens = lexical_tokens(&format!(
            "{} {} {}",
            req.candidate.title, req.candidate.summary, req.candidate.body
        ));
        let mut matches = Vec::new();
        for existing in &req.existing {
            if !slice_is_active(existing) {
                continue;
            }
            let ex_fp = fingerprint_slice(
                &existing.kind,
                &existing.title,
                &existing.summary,
                &existing.body,
            );
            if ex_fp == cand_fp {
                matches.push(DeduplicateMatch {
                    memory_id: existing.id.clone(),
                    similarity: 1.0,
                    reason: "Exact normalized fingerprint match".to_owned(),
                });
                continue;
            }
            let ex_tokens = lexical_tokens(&format!(
                "{} {} {}",
                existing.title, existing.summary, existing.body
            ));
            let sim = jaccard(&cand_tokens, &ex_tokens);
            if sim >= 0.45 {
                matches.push(DeduplicateMatch {
                    memory_id: existing.id.clone(),
                    similarity: sim,
                    reason: "Basic lexical token overlap".to_owned(),
                });
            }
        }
        matches.sort_by(|a, b| b.similarity.total_cmp(&a.similarity));
        let top = matches.first().cloned();
        match top {
            Some(best) if best.similarity >= 0.85 => Ok(DeduplicateResponse {
                verdict: "REINFORCE".to_owned(),
                confidence: best.similarity,
                matched_id: Some(best.memory_id.clone()),
                matches,
                reason: best.reason,
            }),
            Some(best) if best.similarity >= 0.55 => Ok(DeduplicateResponse {
                verdict: "CORRECT".to_owned(),
                confidence: best.similarity,
                matched_id: Some(best.memory_id.clone()),
                matches,
                reason: best.reason,
            }),
            _ => Ok(DeduplicateResponse {
                verdict: "NEW".to_owned(),
                confidence: 0.9,
                matched_id: None,
                matches,
                reason: "No high-overlap lexical duplicate found in Basic provider".to_owned(),
            }),
        }
    }

    fn propose_merge(&self, req: &ProposeMergeRequest) -> Result<ProposeMergeResponse, String> {
        let cap = if req.max_proposals == 0 { 20 } else { req.max_proposals };
        let mut active: Vec<&MemorySlice> = req
            .memories
            .iter()
            .filter(|m| slice_is_active(m) && (req.project.is_empty() || m.project == req.project))
            .collect();
        active.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));

        let now = now_ms();
        let mut proposals = Vec::new();
        let mut paired = HashSet::new();

        for i in 0..active.len() {
            if proposals.len() >= cap {
                break;
            }
            let a = active[i];
            if paired.contains(&a.id) {
                continue;
            }
            let ta = lexical_tokens(&format!("{} {} {}", a.title, a.summary, a.body));
            let title_a = normalize_text(&a.title);
            for b in active.iter().skip(i + 1) {
                if paired.contains(&b.id) || a.kind != b.kind || a.project != b.project {
                    continue;
                }
                let tb = lexical_tokens(&format!("{} {} {}", b.title, b.summary, b.body));
                let sim = jaccard(&ta, &tb);
                let title_b = normalize_text(&b.title);
                let same_title = !title_a.is_empty() && title_a == title_b;
                if (same_title && sim >= 0.55) || sim >= 0.80 {
                    paired.insert(a.id.clone());
                    paired.insert(b.id.clone());
                    let ids = vec![a.id.clone(), b.id.clone()];
                    let mut merged_anchors: BTreeSet<String> = a.anchors.iter().cloned().collect();
                    merged_anchors.extend(b.anchors.iter().cloned());
                    let primary = if a.updated_at >= b.updated_at { a } else { b };
                    let proposed_record = json!({
                        "kind": primary.kind,
                        "project": primary.project,
                        "title": primary.title,
                        "summary": primary.summary,
                        "body": primary.body,
                        "anchors": merged_anchors.into_iter().collect::<Vec<_>>(),
                        "source_memory_ids": ids,
                    });
                    proposals.push(GovernanceProposal {
                        proposal_id: make_proposal_id("merge", &ids),
                        kind: "merge".to_owned(),
                        status: "pending_review".to_owned(),
                        provider_id: "mipo.basic".to_owned(),
                        protocol: PROTOCOL_VERSION.to_owned(),
                        target_memory_ids: ids,
                        active_memory_id: Some(primary.id.clone()),
                        confidence: sim.max(if same_title { 0.82 } else { 0.80 }).min(0.99),
                        reason: format!("Basic lexical match detected near-duplicate memories (Jaccard {:.2}).", sim),
                        evidence: vec![
                            EvidenceItem {
                                memory_id: a.id.clone(),
                                timestamp: a.updated_at,
                                source_agent: a.source_agent.clone(),
                                excerpt: excerpt_of(a),
                            },
                            EvidenceItem {
                                memory_id: b.id.clone(),
                                timestamp: b.updated_at,
                                source_agent: b.source_agent.clone(),
                                excerpt: excerpt_of(b),
                            },
                        ],
                        requires_approval: true,
                        reversible: true,
                        conflict_type: String::new(),
                        relation_class: "duplicate".to_owned(),
                        quality_score: None,
                        proposed_record: Some(proposed_record),
                        proposed_skill: None,
                        snapshot_id: None,
                        created_at: now,
                        updated_at: now,
                        resolution_note: String::new(),
                    });
                    break;
                }
            }
        }
        Ok(ProposeMergeResponse { proposals })
    }

    fn detect_conflict(&self, req: &DetectConflictRequest) -> Result<DetectConflictResponse, String> {
        let cap = if req.max_proposals == 0 { 20 } else { req.max_proposals };
        let mut active: Vec<&MemorySlice> = req
            .memories
            .iter()
            .filter(|m| slice_is_active(m) && (req.project.is_empty() || m.project == req.project))
            .collect();
        active.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));

        let now = now_ms();
        let mut proposals = Vec::new();
        let mut seen_pairs = HashSet::new();

        for i in 0..active.len() {
            if proposals.len() >= cap {
                break;
            }
            let newer = active[i];
            let title_n = normalize_text(&newer.title);
            let body_n = lexical_tokens(&format!("{} {}", newer.summary, newer.body));
            for older in active.iter().skip(i + 1) {
                if proposals.len() >= cap {
                    break;
                }
                if newer.kind != older.kind || newer.project != older.project {
                    continue;
                }
                let mut pair_key = vec![newer.id.clone(), older.id.clone()];
                pair_key.sort();
                let key_str = pair_key.join(":");
                if seen_pairs.contains(&key_str) {
                    continue;
                }
                let title_o = normalize_text(&older.title);
                let same_title = !title_n.is_empty() && title_n == title_o;
                let shared_anchors = shared_anchor_count(newer, older);
                if !same_title && shared_anchors < 2 {
                    continue;
                }
                let body_o = lexical_tokens(&format!("{} {}", older.summary, older.body));
                let body_sim = jaccard(&body_n, &body_o);
                if body_sim < 0.45 && newer.updated_at > older.updated_at {
                    seen_pairs.insert(key_str);
                    let ids = vec![newer.id.clone(), older.id.clone()];
                    proposals.push(GovernanceProposal {
                        proposal_id: make_proposal_id("conflict", &ids),
                        kind: "temporal_supersede".to_owned(),
                        status: "pending_review".to_owned(),
                        provider_id: "mipo.basic".to_owned(),
                        protocol: PROTOCOL_VERSION.to_owned(),
                        target_memory_ids: ids,
                        active_memory_id: Some(newer.id.clone()),
                        confidence: if same_title { 0.72 } else { 0.62 },
                        reason: "Basic rule check found matching title/anchors with diverging statements across timestamps.".to_owned(),
                        evidence: vec![
                            EvidenceItem {
                                memory_id: newer.id.clone(),
                                timestamp: newer.updated_at,
                                source_agent: newer.source_agent.clone(),
                                excerpt: excerpt_of(newer),
                            },
                            EvidenceItem {
                                memory_id: older.id.clone(),
                                timestamp: older.updated_at,
                                source_agent: older.source_agent.clone(),
                                excerpt: excerpt_of(older),
                            },
                        ],
                        requires_approval: true,
                        reversible: true,
                        conflict_type: "temporal_supersede".to_owned(),
                        relation_class: "conflicting".to_owned(),
                        quality_score: None,
                        proposed_record: None,
                        proposed_skill: None,
                        snapshot_id: None,
                        created_at: now,
                        updated_at: now,
                        resolution_note: String::new(),
                    });
                }
            }
        }
        Ok(DetectConflictResponse { proposals })
    }

    fn rank_recall(&self, req: &RankRecallRequest) -> Result<RankRecallResponse, String> {
        fts5_bm25_rank_slices(req)
    }

    fn evaluate_memory(&self, req: &EvaluateMemoryRequest) -> Result<EvaluateMemoryResponse, String> {
        let mut scores = Vec::with_capacity(req.memories.len());
        for m in &req.memories {
            let mut flags = Vec::new();
            let mut health: f64 = 0.85;
            if m.title.trim().is_empty() {
                flags.push("missing_title".to_owned());
                health -= 0.25;
            }
            if m.body.trim().chars().count() < 24 {
                flags.push("short_body".to_owned());
                health -= 0.25;
            }
            if m.failures >= 3 && m.failures > m.successes {
                flags.push("unhelpful_feedback".to_owned());
                health -= 0.35;
            }
            if req.now_ms > m.updated_at && (req.now_ms - m.updated_at) > 180 * 24 * 60 * 60 * 1000 {
                flags.push("aged_over_180d".to_owned());
                health -= 0.1;
            }
            scores.push(MemoryQualityScore {
                memory_id: m.id.clone(),
                health_score: health.clamp(0.05, 1.0),
                flags,
                note: "Basic rule evaluation".to_owned(),
            });
        }
        Ok(EvaluateMemoryResponse { scores })
    }

    fn extract_experience(
        &self,
        req: &ExtractExperienceRequest,
    ) -> Result<ExtractExperienceResponse, String> {
        let body = if !req.explicit_experience.trim().is_empty() {
            req.explicit_experience.trim().to_owned()
        } else if !req.validation_summary.trim().is_empty() {
            req.validation_summary.trim().to_owned()
        } else {
            return Ok(ExtractExperienceResponse { candidates: Vec::new() });
        };
        let title = if req.goal.trim().is_empty() {
            format!("Task {} note", req.task_id)
        } else {
            req.goal.chars().take(100).collect()
        };
        let mut anchors = Vec::new();
        if !req.project.trim().is_empty() {
            anchors.push(req.project.trim().to_owned());
        }
        Ok(ExtractExperienceResponse {
            candidates: vec![ExperienceCandidate {
                title,
                body,
                repeatability_score: if req.result.eq_ignore_ascii_case("passed") { 0.6 } else { 0.4 },
                anchors,
            }],
        })
    }

    fn evaluate_outcome(&self, req: &EvaluateOutcomeRequest) -> Result<EvaluateOutcomeResponse, String> {
        let normalized = req.result.trim().to_ascii_lowercase();
        let mut suggested_feedback = std::collections::BTreeMap::new();
        let (outcome_class, verified) = if normalized == "handoff" {
            ("handoff".to_owned(), false)
        } else if matches!(normalized.as_str(), "blocked" | "failed" | "error") {
            for id in &req.recalled_memory_ids {
                suggested_feedback.insert(id.clone(), false);
            }
            ("blocked".to_owned(), false)
        } else if matches!(normalized.as_str(), "passed" | "succeeded" | "completed" | "ok") {
            for id in &req.recalled_memory_ids {
                suggested_feedback.insert(id.clone(), true);
            }
            ("passed".to_owned(), true)
        } else {
            let cls = if normalized.is_empty() {
                "unknown".to_owned()
            } else {
                normalized
            };
            (cls, false)
        };
        Ok(EvaluateOutcomeResponse {
            outcome_class,
            verified,
            summary: if !req.validation_summary.trim().is_empty() {
                req.validation_summary.trim().to_owned()
            } else if let Some(reason) = &req.blocked_reason {
                reason.clone()
            } else {
                format!("Task {} finished with {}", req.task_id, req.result)
            },
            suggested_feedback,
        })
    }

    fn suggest_skill(&self, req: &SuggestSkillRequest) -> Result<SuggestSkillResponse, String> {
        let q_tokens = lexical_tokens(&req.query);
        let q_lower = req.query.trim().to_ascii_lowercase();
        let mut list: Vec<(f64, SuggestedSkill)> = Vec::new();
        for sk in &req.skills {
            let hay = format!("{} {} {}", sk.name, sk.description, sk.triggers.join(" "));
            let sim = jaccard(&q_tokens, &lexical_tokens(&hay));
            let bonus = if !q_lower.is_empty() && hay.to_ascii_lowercase().contains(&q_lower) {
                0.35
            } else {
                0.0
            };
            let score = sim + bonus;
            if score > 0.0 || q_lower.is_empty() {
                list.push((
                    score,
                    SuggestedSkill {
                        skill_id: sk.id.clone(),
                        score,
                        reason: "Basic keyword match".to_owned(),
                    },
                ));
            }
        }
        list.sort_by(|a, b| b.0.total_cmp(&a.0));
        let cap = if req.limit == 0 { 6 } else { req.limit };
        Ok(SuggestSkillResponse {
            suggestions: list.into_iter().take(cap).map(|x| x.1).collect(),
        })
    }

    fn evolve_skill(&self, _req: &EvolveSkillRequest) -> Result<EvolveSkillResponse, String> {
        // Basic Open Core provider does not synthesize new Skill drafts automatically.
        Ok(EvolveSkillResponse { proposals: Vec::new() })
    }
}

const FTS_STOPWORDS: &[&str] = &[
    "the", "and", "for", "with", "that", "this", "from", "when", "then", "into", "before", "after",
    "use", "using", "not", "are", "was", "were", "its", "has", "have", "about", "only", "than",
];

/// Prepare indexable text preserving both normalized identifiers and CJK character bigrams
/// so SQLite FTS5 `unicode61` handles English, code tokens, versions, and unspaced CJK queries.
fn expand_for_fts5(text: &str) -> String {
    let norm = normalize_text(text);
    let mut parts: Vec<String> = Vec::new();
    for word in norm.split_whitespace() {
        if word.is_empty() {
            continue;
        }
        parts.push(word.to_owned());
        let non_ascii: Vec<char> = word.chars().filter(|c| !c.is_ascii()).collect();
        if !non_ascii.is_empty() {
            for win in non_ascii.windows(2) {
                parts.push(format!("{}{}", win[0], win[1]));
            }
        }
    }
    parts.join(" ")
}

fn build_fts5_or_query(query: &str) -> Option<String> {
    let expanded = expand_for_fts5(query);
    let mut seen = HashSet::new();
    let mut primary = Vec::new();
    let mut secondary = Vec::new();
    for raw in expanded.split_whitespace() {
        let cleaned = raw.trim();
        let is_cjk = cleaned.chars().any(|c| !c.is_ascii());
        let min_len = if is_cjk { 1 } else { 2 };
        if cleaned.chars().count() < min_len {
            continue;
        }
        if !seen.insert(cleaned.to_owned()) {
            continue;
        }
        let quoted = format!("\"{}\"", cleaned.replace('"', "\"\""));
        if FTS_STOPWORDS.contains(&cleaned) {
            secondary.push(quoted);
        } else {
            primary.push(quoted);
        }
    }
    primary.extend(secondary);
    primary.truncate(24);
    (!primary.is_empty()).then(|| primary.join(" OR "))
}

fn applicability_list<'a>(val: &'a Value, key: &str) -> Vec<&'a str> {
    val.get(key)
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default()
}

fn slice_applies(rec: &MemorySlice, project: &str, task_kind: &str, anchors: &[String]) -> bool {
    let req_anchors: HashSet<String> = anchors.iter().map(|s| s.trim().to_ascii_lowercase()).collect();
    if let Value::Object(_) = rec.applies_when {
        let yes_proj = applicability_list(&rec.applies_when, "projects");
        if !yes_proj.is_empty() && !project.is_empty() && !yes_proj.iter().any(|p| *p == project) {
            return false;
        }
        let yes_kind = applicability_list(&rec.applies_when, "task_kinds");
        if !yes_kind.is_empty() && !task_kind.is_empty() && !yes_kind.iter().any(|k| *k == task_kind) {
            return false;
        }
        let yes_anc = applicability_list(&rec.applies_when, "anchors");
        if !yes_anc.is_empty()
            && !req_anchors.is_empty()
            && yes_anc.iter().any(|a| !req_anchors.contains(&a.to_ascii_lowercase()))
        {
            return false;
        }
    }
    if let Value::Object(_) = rec.does_not_apply_when {
        let no_proj = applicability_list(&rec.does_not_apply_when, "projects");
        if !project.is_empty() && no_proj.iter().any(|p| *p == project) {
            return false;
        }
        let no_kind = applicability_list(&rec.does_not_apply_when, "task_kinds");
        if !task_kind.is_empty() && no_kind.iter().any(|k| *k == task_kind) {
            return false;
        }
        let no_anc = applicability_list(&rec.does_not_apply_when, "anchors");
        if no_anc.iter().any(|a| req_anchors.contains(&a.to_ascii_lowercase())) {
            return false;
        }
    }
    true
}

/// Zero-disk-plaintext In-Memory SQLite FTS5 BM25 scorer mirroring production
/// `backend/src/memory/recall.rs` (`bm25(..., 4.0, 2.0, 1.0, 3.0)` + anchors/recency/feedback).
pub fn fts5_bm25_rank_slices(req: &RankRecallRequest) -> Result<RankRecallResponse, String> {
    let cap = if req.top_k == 0 { 10 } else { req.top_k };
    if req.candidates.is_empty() {
        return Ok(RankRecallResponse::default());
    }

    let query_trimmed = req.query.trim();
    let needle_lower = query_trimmed.to_ascii_lowercase();
    let anchor_needles: Vec<String> = req
        .anchors
        .iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    let now = now_ms();

    let mut bm25_scores: HashMap<usize, f64> = HashMap::new();
    if let Some(fts) = build_fts5_or_query(query_trimmed)
        && let Ok(conn) = rusqlite::Connection::open_in_memory()
        && conn
            .execute_batch(
                "CREATE VIRTUAL TABLE mem_fts USING fts5(title, summary, body, anchors, tokenize='unicode61');",
            )
            .is_ok()
    {
        if let Ok(mut ins) = conn.prepare(
            "INSERT INTO mem_fts(rowid, title, summary, body, anchors) VALUES(?1, ?2, ?3, ?4, ?5)",
        ) {
            for (idx, rec) in req.candidates.iter().enumerate() {
                let rowid = (idx + 1) as i64;
                let t = expand_for_fts5(&rec.title);
                let s = expand_for_fts5(&rec.summary);
                let b = expand_for_fts5(&rec.body);
                let a = expand_for_fts5(&rec.anchors.join(" "));
                let _ = ins.execute(rusqlite::params![rowid, t, s, b, a]);
            }
        }
        if let Ok(mut stmt) = conn.prepare(
            "SELECT rowid, bm25(mem_fts, 4.0, 2.0, 1.0, 3.0) FROM mem_fts WHERE mem_fts MATCH ?1 ORDER BY bm25(mem_fts, 4.0, 2.0, 1.0, 3.0) LIMIT ?2",
        )
            && let Ok(rows) = stmt.query_map(rusqlite::params![fts, req.candidates.len() as i64], |r| {
                Ok((r.get::<_, i64>(0)?, -r.get::<_, f64>(1)?))
            })
        {
            for row in rows.flatten() {
                if row.0 > 0 {
                    bm25_scores.insert((row.0 - 1) as usize, row.1.max(0.01));
                }
            }
        }
    }

    let mut filtered_out: Vec<FilteredCandidate> = Vec::new();
    let mut scored: Vec<(f64, i64, usize, RankedMemoryItem)> = Vec::new();
    for (idx, rec) in req.candidates.iter().enumerate() {
        if !slice_applies(rec, &req.project, &req.task_kind, &req.anchors) {
            filtered_out.push(FilteredCandidate {
                memory_id: rec.id.clone(),
                title: rec.title.clone(),
                reason: "excluded by applicability constraints".to_owned(),
                score: 0.0,
            });
            continue;
        }
        let hay_lower = format!(
            "{} {} {} {}",
            rec.title, rec.summary, rec.body, rec.project
        )
        .to_ascii_lowercase();
        let rec_full_lower = format!("{} {}", hay_lower, rec.anchors.join(" ")).to_ascii_lowercase();

        let anchor_hits = anchor_needles
            .iter()
            .filter(|a| rec_full_lower.contains(a.as_str()))
            .count();
        let bm25 = bm25_scores.get(&idx).copied();
        let phrase_hit = !needle_lower.is_empty() && hay_lower.contains(&needle_lower);

        if !needle_lower.is_empty() && bm25.is_none() && !phrase_hit && anchor_hits == 0 {
            filtered_out.push(FilteredCandidate {
                memory_id: rec.id.clone(),
                title: rec.title.clone(),
                reason: "no FTS5 BM25 or anchor match".to_owned(),
                score: 0.0,
            });
            continue;
        }

        let project_match = !req.project.is_empty() && rec.project == req.project;
        let task_kind_match = !req.task_kind.is_empty() && rec.task_kind == req.task_kind;
        let age_days = ((now - rec.updated_at).max(0) as f64) / 86_400_000.0;
        let status_adj = match rec.status.as_str() {
            "historical" | "consolidated" => -12.0,
            _ => 0.0,
        };
        let bm25_val = bm25.unwrap_or(0.0);
        let feedback_val = (rec.successes * 2 - rec.failures * 2) as f64;
        let kind_bonus = match rec.kind.as_str() {
            "experience" => 6.0,
            "case" => 3.5,
            "decision" | "preference" => 2.5,
            "task" => 1.0,
            _ => 0.0,
        };
        let verification_bonus = if rec.verification == "verified" { 3.0 } else { 0.0 };
        let score = (anchor_hits as f64) * 100.0
            + bm25_val * 10.0
            + if phrase_hit { 12.0 } else { 0.0 }
            + if project_match { 8.0 } else { 0.0 }
            + if task_kind_match { 6.0 } else { 0.0 }
            + kind_bonus
            + verification_bonus
            + rec.importance.unwrap_or(0.0) * 2.0
            + (rec.reinforced.min(10) as f64)
            + feedback_val
            + 3.0 / (1.0 + age_days / 30.0)
            + status_adj;

        let approx_tokens = (format!("{} {} {}", rec.title, rec.summary, rec.body).chars().count() / 3).max(8);
        let confidence_band = if score >= 35.0 {
            "high"
        } else if score >= 12.0 {
            "medium"
        } else {
            "low"
        };
        scored.push((
            score,
            rec.updated_at,
            idx,
            RankedMemoryItem {
                memory_id: rec.id.clone(),
                score,
                anchor_hits,
                explanation: if bm25.is_some() {
                    "In-memory SQLite FTS5 BM25 + anchor & feedback ranking".to_owned()
                } else {
                    "Lexical fallback + anchor ranking".to_owned()
                },
                confidence_band: confidence_band.to_owned(),
                token_estimate: approx_tokens,
                score_breakdown: json!({
                    "bm25": bm25_val,
                    "anchor_hits": anchor_hits,
                    "project_match": project_match,
                    "feedback_score": feedback_val,
                    "status_adj": status_adj,
                }),
            },
        ));
    }

    scored.sort_by(|a, b| {
        b.0.total_cmp(&a.0)
            .then_with(|| b.1.cmp(&a.1))
            .then_with(|| a.2.cmp(&b.2))
    });
    let mut ranked = Vec::new();
    let mut total_tokens = 0usize;
    let mut budget_truncated = 0usize;
    for (_, _, _, item) in scored {
        if ranked.len() >= cap {
            break;
        }
        if req.token_budget > 0 && !ranked.is_empty() && total_tokens + item.token_estimate > req.token_budget {
            budget_truncated += 1;
            filtered_out.push(FilteredCandidate {
                memory_id: item.memory_id,
                title: String::new(),
                reason: format!("excluded by context token_budget ({})", req.token_budget),
                score: item.score,
            });
            continue;
        }
        total_tokens += item.token_estimate;
        ranked.push(item);
    }
    Ok(RankRecallResponse {
        ranked,
        filtered_out,
        total_tokens,
        budget_truncated,
    })
}

/// Shared local search & ranking helper built on ephemeral In-Memory SQLite FTS5 BM25
/// so `memory.search`, `memory.recall`, and CLI/MCP Agent adapters never degrade.
pub fn search_and_rank_values(
    records: &[Value],
    query: &str,
    project: &str,
    anchors: &[String],
    limit: usize,
) -> Vec<Value> {
    let cap = limit.clamp(1, 200);
    if query.trim().is_empty() && project.trim().is_empty() && anchors.is_empty() {
        return records.iter().take(cap).cloned().collect();
    }
    let candidates: Vec<MemorySlice> = records
        .iter()
        .map(|rec| MemorySlice::from_record(rec, 2000))
        .collect();
    let req = RankRecallRequest {
        query: query.to_owned(),
        project: project.to_owned(),
        task_kind: String::new(),
        agent: String::new(),
        anchors: anchors.to_vec(),
        top_k: cap,
        token_budget: 0,
        candidates,
    };
    let Ok(res) = fts5_bm25_rank_slices(&req) else {
        return records.iter().take(cap).cloned().collect();
    };
    let by_id: HashMap<&str, &Value> = records
        .iter()
        .filter_map(|rec| rec.get("id").and_then(Value::as_str).map(|id| (id, rec)))
        .collect();
    res.ranked
        .into_iter()
        .filter_map(|item| by_id.get(item.memory_id.as_str()).map(|r| (*r).clone()))
        .collect()
}

/// Pre-Phase-1.1 contiguous substring matcher kept strictly for Before/After comparison tests.
#[cfg(test)]
pub(crate) fn legacy_substring_rank_slices(req: &RankRecallRequest) -> RankRecallResponse {
    let needle = req.query.trim().to_ascii_lowercase();
    let anchor_needles: Vec<String> = req
        .anchors
        .iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    let mut scored: Vec<(usize, i64, usize, RankedMemoryItem)> = Vec::new();
    for (idx, rec) in req.candidates.iter().enumerate() {
        let hay = format!("{} {} {} {}", rec.title, rec.summary, rec.body, rec.project)
            .to_ascii_lowercase();
        if !needle.is_empty() && !hay.contains(&needle) {
            continue;
        }
        let anchor_hits = if anchor_needles.is_empty() {
            0
        } else {
            let rec_full = format!("{} {:?}", hay, rec.anchors).to_ascii_lowercase();
            anchor_needles.iter().filter(|a| rec_full.contains(a.as_str())).count()
        };
        let score = (anchor_hits as f64) * 10.0 + 1.0;
        scored.push((
            anchor_hits,
            rec.updated_at,
            idx,
            RankedMemoryItem {
                memory_id: rec.id.clone(),
                score,
                anchor_hits,
                explanation: "Legacy contiguous substring match".to_owned(),
                confidence_band: "low".to_owned(),
                token_estimate: 0,
                score_breakdown: Value::Null,
            },
        ));
    }
    scored.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| b.1.cmp(&a.1))
            .then_with(|| a.2.cmp(&b.2))
    });
    let cap = if req.top_k == 0 { 10 } else { req.top_k };
    RankRecallResponse {
        ranked: scored.into_iter().take(cap).map(|x| x.3).collect(),
        ..Default::default()
    }
}

/// Counts exact-case token overlap for debugging/benchmarks when needed.
#[allow(dead_code)]
pub(crate) fn _token_map(text: &str) -> HashMap<String, usize> {
    let mut map = HashMap::new();
    for tok in lexical_tokens(text) {
        *map.entry(tok).or_insert(0) += 1;
    }
    map
}
