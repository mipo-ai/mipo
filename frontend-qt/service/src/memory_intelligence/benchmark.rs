//! Memory Intelligence Benchmark Runner (`memory_benchmark_v1.json` & V2 `dev`/`sealed_test`).
//!
//! Evaluates real empirical metrics for `BasicMemoryProvider` across:
//! - Deduplication (Accuracy, Precision, Recall, F1, False Merge Rate + category breakdown)
//! - Multi-record consolidation cluster discovery
//! - Conflict Detection (Accuracy, Precision, Recall, F1, Hard-Negative FPR)
//! - Contextual Recall (Recall@5, Recall@10, Precision@5, MRR, P50/P95 latency)
//! - Low-quality / outdated record detection (Precision, Recall, F1)
//!
//! Prints dataset sizes and SHA-256 hashes for reproducibility so Pro algorithms
//! can later be evaluated strictly on the untouched sealed test split.

use super::MemoryIntelligenceProvider;
use super::basic::BasicMemoryProvider;
use super::protocol::*;
use super::sidecar_client::{SidecarConfig, SidecarMemoryProvider};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::time::Instant;

#[derive(Deserialize)]
struct BenchmarkFixtureV1 {
    corpus: Vec<Value>,
    dedup_cases: Vec<DedupCase>,
    conflict_cases: Vec<ConflictCase>,
    recall_cases: Vec<RecallCase>,
}

#[derive(Deserialize)]
#[allow(dead_code)]
struct BenchmarkFixtureV2 {
    split: String,
    version: String,
    corpus: Vec<Value>,
    dedup_cases: Vec<DedupCase>,
    #[serde(default)]
    merge_clusters: Vec<MergeClusterCase>,
    conflict_cases: Vec<ConflictCase>,
    recall_cases: Vec<RecallCase>,
    #[serde(default)]
    quality_cases: Vec<QualityCase>,
}

#[derive(Deserialize)]
#[allow(dead_code)]
struct DedupCase {
    id: String,
    category: String,
    expected_duplicate: bool,
    a: Value,
    b: Value,
}

#[derive(Deserialize)]
#[allow(dead_code)]
struct MergeClusterCase {
    id: String,
    project: String,
    min_cluster_size: usize,
    records: Vec<Value>,
}

#[derive(Deserialize)]
struct ConflictCase {
    id: String,
    expected_conflict: bool,
    category: String,
    older: Value,
    newer: Value,
}

#[derive(Deserialize)]
#[allow(dead_code)]
struct RecallCase {
    id: String,
    query: String,
    project: String,
    task_kind: String,
    agent: String,
    anchors: Vec<String>,
    relevant_ids: Vec<String>,
}

#[derive(Deserialize)]
#[allow(dead_code)]
struct QualityCase {
    id: String,
    record_id: String,
    expected_low_quality: bool,
    reason: String,
}

fn f1(p: f64, r: f64) -> f64 {
    if p + r <= 0.0 { 0.0 } else { (2.0 * p * r) / (p + r) }
}

fn ndcg_at_k(ranked_ids: &[&str], relevant: &HashSet<&str>, k: usize) -> f64 {
    if relevant.is_empty() || k == 0 {
        return 0.0;
    }
    let dcg: f64 = ranked_ids
        .iter()
        .take(k)
        .enumerate()
        .filter(|(_, id)| relevant.contains(**id))
        .map(|(idx, _)| 1.0 / (idx as f64 + 2.0).log2())
        .sum();
    let ideal_n = relevant.len().min(k);
    let idcg: f64 = (0..ideal_n)
        .map(|idx| 1.0 / (idx as f64 + 2.0).log2())
        .sum();
    if idcg <= 0.0 { 0.0 } else { dcg / idcg }
}

fn percentile_ms(sorted_ms: &[f64], p: f64) -> f64 {
    if sorted_ms.is_empty() {
        return 0.0;
    }
    let idx = ((sorted_ms.len() as f64 - 1.0) * p).round() as usize;
    sorted_ms[idx.min(sorted_ms.len() - 1)]
}

fn sha256_str(raw: &str) -> String {
    let digest = Sha256::digest(raw.as_bytes());
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(digest.len() * 2);
    for &b in digest.iter() {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn eval_suite_with(
    provider: &dyn MemoryIntelligenceProvider,
    label: &str,
    raw_json: &str,
    corpus: &[Value],
    dedup_cases: &[DedupCase],
    merge_clusters: &[MergeClusterCase],
    conflict_cases: &[ConflictCase],
    recall_cases: &[RecallCase],
    quality_cases: &[QualityCase],
) {
    let fixture_sha = sha256_str(raw_json);

    // 1. Deduplication
    let (mut d_tp, mut d_fp, mut d_tn, mut d_fn) = (0usize, 0usize, 0usize, 0usize);
    let mut by_cat: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for case in dedup_cases {
        let cand = MemorySlice::from_record(&case.b, 2000);
        let existing = vec![MemorySlice::from_record(&case.a, 2000)];
        let res = provider
            .deduplicate(&DeduplicateRequest { candidate: cand, existing })
            .expect("deduplicate ok");
        let predicted_dup = matches!(res.verdict.as_str(), "REINFORCE" | "CORRECT");
        let entry = by_cat.entry(case.category.clone()).or_insert((0, 0));
        entry.1 += 1;
        if predicted_dup == case.expected_duplicate {
            entry.0 += 1;
        }
        match (case.expected_duplicate, predicted_dup) {
            (true, true) => d_tp += 1,
            (false, true) => d_fp += 1,
            (false, false) => d_tn += 1,
            (true, false) => d_fn += 1,
        }
    }
    let d_acc = (d_tp + d_tn) as f64 / dedup_cases.len().max(1) as f64;
    let d_prec = if d_tp + d_fp == 0 { 0.0 } else { d_tp as f64 / (d_tp + d_fp) as f64 };
    let d_rec = if d_tp + d_fn == 0 { 0.0 } else { d_tp as f64 / (d_tp + d_fn) as f64 };
    let d_f1 = f1(d_prec, d_rec);
    let false_merge_rate = if d_fp + d_tn == 0 { 0.0 } else { d_fp as f64 / (d_fp + d_tn) as f64 };

    // 2. Multi-record (>=3) consolidation cluster detection
    let mut clusters_multi_detected = 0usize;
    for mc in merge_clusters {
        let slices: Vec<MemorySlice> = mc.records.iter().map(|r| MemorySlice::from_record(r, 2000)).collect();
        let res = provider
            .propose_merge(&ProposeMergeRequest {
                project: mc.project.clone(),
                memories: slices,
                max_proposals: 10,
            })
            .expect("propose_merge ok");
        if res.proposals.iter().any(|p| p.target_memory_ids.len() >= mc.min_cluster_size) {
            clusters_multi_detected += 1;
        }
    }
    let cluster_rate = if merge_clusters.is_empty() {
        0.0
    } else {
        clusters_multi_detected as f64 / merge_clusters.len() as f64
    };

    // 3. Conflict detection + historical preservation (non-destructive proposal governance)
    let (mut c_tp, mut c_fp, mut c_tn, mut c_fn) = (0usize, 0usize, 0usize, 0usize);
    let mut historical_preserved = 0usize;
    let mut historical_total = 0usize;
    for case in conflict_cases {
        let memories = vec![
            MemorySlice::from_record(&case.older, 2000),
            MemorySlice::from_record(&case.newer, 2000),
        ];
        let res = provider
            .detect_conflict(&DetectConflictRequest {
                project: String::new(),
                memories,
                max_proposals: 5,
            })
            .expect("detect_conflict ok");
        let predicted = !res.proposals.is_empty();
        if case.expected_conflict {
            historical_total += 1;
            if res.proposals.iter().all(|p| p.reversible && p.target_memory_ids.len() >= 2) && !res.proposals.is_empty() {
                historical_preserved += 1;
            }
        }
        match (case.expected_conflict, predicted) {
            (true, true) => c_tp += 1,
            (false, true) => c_fp += 1,
            (false, false) => c_tn += 1,
            (true, false) => c_fn += 1,
        }
        let _ = (&case.id, &case.category);
    }
    let c_acc = (c_tp + c_tn) as f64 / conflict_cases.len().max(1) as f64;
    let c_prec = if c_tp + c_fp == 0 { 0.0 } else { c_tp as f64 / (c_tp + c_fp) as f64 };
    let c_rec = if c_tp + c_fn == 0 { 0.0 } else { c_tp as f64 / (c_tp + c_fn) as f64 };
    let c_f1 = f1(c_prec, c_rec);
    let c_fpr = if c_fp + c_tn == 0 { 0.0 } else { c_fp as f64 / (c_fp + c_tn) as f64 };
    let hist_retention = if historical_total == 0 {
        1.0
    } else {
        historical_preserved as f64 / historical_total as f64
    };

    // 4. Contextual recall + NDCG@5
    let corpus_slices: Vec<MemorySlice> = corpus.iter().map(|r| MemorySlice::from_record(r, 2000)).collect();
    let (mut sum_r5, mut sum_r10, mut sum_p5, mut sum_mrr, mut sum_ndcg5) = (0.0, 0.0, 0.0, 0.0, 0.0);
    let mut latencies_ms = Vec::with_capacity(recall_cases.len());

    for case in recall_cases {
        let t0 = Instant::now();
        let res = provider
            .rank_recall(&RankRecallRequest {
                query: case.query.clone(),
                project: case.project.clone(),
                task_kind: case.task_kind.clone(),
                agent: case.agent.clone(),
                anchors: case.anchors.clone(),
                top_k: 10,
                token_budget: 0,
                candidates: corpus_slices.clone(),
            })
            .expect("rank_recall ok");
        latencies_ms.push(t0.elapsed().as_secs_f64() * 1000.0);

        let rel: HashSet<&str> = case.relevant_ids.iter().map(String::as_str).collect();
        let top5: Vec<&str> = res.ranked.iter().take(5).map(|x| x.memory_id.as_str()).collect();
        let top10: Vec<&str> = res.ranked.iter().take(10).map(|x| x.memory_id.as_str()).collect();

        let hits5 = top5.iter().filter(|id| rel.contains(**id)).count();
        let hits10 = top10.iter().filter(|id| rel.contains(**id)).count();
        sum_r5 += hits5 as f64 / rel.len().max(1) as f64;
        sum_r10 += hits10 as f64 / rel.len().max(1) as f64;
        sum_p5 += hits5 as f64 / 5.0;
        sum_ndcg5 += ndcg_at_k(&top10, &rel, 5);

        let rr = top10
            .iter()
            .position(|id| rel.contains(*id))
            .map(|idx| 1.0 / (idx as f64 + 1.0))
            .unwrap_or(0.0);
        sum_mrr += rr;
    }
    latencies_ms.sort_by(|a, b| a.total_cmp(b));
    let n_recall = recall_cases.len().max(1) as f64;
    let r5 = sum_r5 / n_recall;
    let r10 = sum_r10 / n_recall;
    let p5 = sum_p5 / n_recall;
    let mrr = sum_mrr / n_recall;
    let ndcg5 = sum_ndcg5 / n_recall;
    let p50 = percentile_ms(&latencies_ms, 0.50);
    let p95 = percentile_ms(&latencies_ms, 0.95);

    // 5. Quality / aged / unhelpful detection
    let (mut q_tp, mut q_fp, mut q_tn, mut q_fn) = (0usize, 0usize, 0usize, 0usize);
    if !quality_cases.is_empty() {
        let eval_res = provider
            .evaluate_memory(&EvaluateMemoryRequest {
                memories: corpus_slices.clone(),
                now_ms: 1720500000000,
            })
            .expect("evaluate_memory ok");
        let by_id: BTreeMap<String, &MemoryQualityScore> = eval_res
            .scores
            .iter()
            .map(|s| (s.memory_id.clone(), s))
            .collect();
        for qc in quality_cases {
            let low = by_id
                .get(&qc.record_id)
                .map(|s| s.health_score < 0.7 || !s.flags.is_empty())
                .unwrap_or(false);
            match (qc.expected_low_quality, low) {
                (true, true) => q_tp += 1,
                (false, true) => q_fp += 1,
                (false, false) => q_tn += 1,
                (true, false) => q_fn += 1,
            }
        }
    }
    let q_prec = if q_tp + q_fp == 0 { 0.0 } else { q_tp as f64 / (q_tp + q_fp) as f64 };
    let q_rec = if q_tp + q_fn == 0 { 0.0 } else { q_tp as f64 / (q_tp + q_fn) as f64 };
    let q_f1 = f1(q_prec, q_rec);

    println!("=== {label} (sha256={fixture_sha}) ===");
    println!(
        "DEDUP (N={}): accuracy={:.4} precision={:.4} recall={:.4} f1={:.4} false_merge_rate={:.4}",
        dedup_cases.len(), d_acc, d_prec, d_rec, d_f1, false_merge_rate
    );
    for (cat, (ok, tot)) in &by_cat {
        println!("  dedup.{cat}: {ok}/{tot} ({:.2}%)", (*ok as f64 / *tot as f64) * 100.0);
    }
    if !merge_clusters.is_empty() {
        println!(
            "MERGE_CLUSTERS (>=3 records): {clusters_multi_detected}/{} (rate={:.4})",
            merge_clusters.len(), cluster_rate
        );
    }
    println!(
        "CONFLICT (N={}): accuracy={:.4} precision={:.4} recall={:.4} f1={:.4} fpr={:.4} hist_retention={:.4} (tp={c_tp} fp={c_fp} tn={c_tn} fn={c_fn})",
        conflict_cases.len(), c_acc, c_prec, c_rec, c_f1, c_fpr, hist_retention
    );
    println!(
        "RECALL (corpus={}, queries={}): recall@5={:.4} recall@10={:.4} precision@5={:.4} mrr={:.4} ndcg@5={:.4} p50_ms={:.3} p95_ms={:.3}",
        corpus_slices.len(), recall_cases.len(), r5, r10, p5, mrr, ndcg5, p50, p95
    );
    if !quality_cases.is_empty() {
        println!(
            "QUALITY (N={}): precision={:.4} recall={:.4} f1={:.4} (tp={q_tp} fp={q_fp} tn={q_tn} fn={q_fn})",
            quality_cases.len(), q_prec, q_rec, q_f1
        );
    }
    assert!(d_acc.is_finite() && c_acc.is_finite() && r5.is_finite() && p95.is_finite());
}

fn eval_suite(
    label: &str,
    raw_json: &str,
    corpus: &[Value],
    dedup_cases: &[DedupCase],
    merge_clusters: &[MergeClusterCase],
    conflict_cases: &[ConflictCase],
    recall_cases: &[RecallCase],
    quality_cases: &[QualityCase],
) {
    let provider = BasicMemoryProvider;
    eval_suite_with(
        &provider,
        label,
        raw_json,
        corpus,
        dedup_cases,
        merge_clusters,
        conflict_cases,
        recall_cases,
        quality_cases,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_basic_engine_benchmark_baseline() {
        let raw = include_str!("../../tests/fixtures/memory_benchmark_v1.json");
        let fixture: BenchmarkFixtureV1 = serde_json::from_str(raw).expect("valid v1 fixture");
        assert_eq!(fixture.dedup_cases.len(), 12);
        assert_eq!(fixture.conflict_cases.len(), 8);
        assert_eq!(fixture.recall_cases.len(), 20);
        eval_suite(
            "MIPO BASIC ENGINE BENCHMARK BASELINE (v1)",
            raw,
            &fixture.corpus,
            &fixture.dedup_cases,
            &[],
            &fixture.conflict_cases,
            &fixture.recall_cases,
            &[],
        );
    }

    #[test]
    fn run_basic_engine_benchmark_v2_baseline() {
        let raw_train = include_str!("../../tests/fixtures/memory_benchmark_v2_train.json");
        let train: BenchmarkFixtureV2 = serde_json::from_str(raw_train).expect("valid v2 train");
        assert_eq!(train.split, "train");

        let raw_dev = include_str!("../../tests/fixtures/memory_benchmark_v2_dev.json");
        let dev: BenchmarkFixtureV2 = serde_json::from_str(raw_dev).expect("valid v2 dev");
        assert_eq!(dev.split, "dev");

        let raw_test = include_str!("../../tests/fixtures/memory_benchmark_v2_test.json");
        let holdout: BenchmarkFixtureV2 = serde_json::from_str(raw_test).expect("valid v2 public_holdout");
        assert_eq!(holdout.split, "public_holdout");

        // Programmatically assert strict zero-leakage between train, dev, and sealed_test splits:
        let split_ids = |f: &BenchmarkFixtureV2| -> HashSet<String> {
            f.corpus
                .iter()
                .filter_map(|v| v.get("id").and_then(Value::as_str).map(ToOwned::to_owned))
                .collect()
        };
        let split_projects = |f: &BenchmarkFixtureV2| -> HashSet<String> {
            f.corpus
                .iter()
                .filter_map(|v| v.get("project").and_then(Value::as_str))
                .map(str::trim)
                .filter(|p| !p.is_empty() && *p != "global")
                .map(ToOwned::to_owned)
                .collect()
        };
        let (ids_tr, ids_dv, ids_ts) = (split_ids(&train), split_ids(&dev), split_ids(&holdout));
        assert!(ids_tr.is_disjoint(&ids_dv), "train/dev corpus IDs must be disjoint");
        assert!(ids_tr.is_disjoint(&ids_ts), "train/public_holdout corpus IDs must be disjoint");
        assert!(ids_dv.is_disjoint(&ids_ts), "dev/public_holdout corpus IDs must be disjoint");

        let (proj_tr, proj_dv, proj_ts) = (split_projects(&train), split_projects(&dev), split_projects(&holdout));
        assert!(proj_tr.is_disjoint(&proj_dv), "train/dev non-global projects must be disjoint");
        assert!(proj_tr.is_disjoint(&proj_ts), "train/public_holdout non-global projects must be disjoint");
        assert!(proj_dv.is_disjoint(&proj_ts), "dev/public_holdout non-global projects must be disjoint");

        eval_suite(
            "MIPO BASIC ENGINE BENCHMARK V2 [TRAIN SPLIT]",
            raw_train,
            &train.corpus,
            &train.dedup_cases,
            &train.merge_clusters,
            &train.conflict_cases,
            &train.recall_cases,
            &train.quality_cases,
        );
        eval_suite(
            "MIPO BASIC ENGINE BENCHMARK V2 [DEV SPLIT]",
            raw_dev,
            &dev.corpus,
            &dev.dedup_cases,
            &dev.merge_clusters,
            &dev.conflict_cases,
            &dev.recall_cases,
            &dev.quality_cases,
        );
        eval_suite(
            "MIPO BASIC ENGINE BENCHMARK V2 [PUBLIC HOLDOUT SPLIT]",
            raw_test,
            &holdout.corpus,
            &holdout.dedup_cases,
            &holdout.merge_clusters,
            &holdout.conflict_cases,
            &holdout.recall_cases,
            &holdout.quality_cases,
        );
    }

    fn eval_recall_pair(
        corpus: &[Value],
        recall_cases: &[RecallCase],
        use_legacy: bool,
    ) -> (f64, f64, f64, f64, f64, f64) {
        let provider = BasicMemoryProvider;
        let corpus_slices: Vec<MemorySlice> = corpus.iter().map(|r| MemorySlice::from_record(r, 2000)).collect();
        let (mut sum_r5, mut sum_r10, mut sum_p5, mut sum_mrr) = (0.0, 0.0, 0.0, 0.0);
        let mut lat = Vec::with_capacity(recall_cases.len());
        for case in recall_cases {
            let req = RankRecallRequest {
                query: case.query.clone(),
                project: case.project.clone(),
                task_kind: case.task_kind.clone(),
                agent: case.agent.clone(),
                anchors: case.anchors.clone(),
                top_k: 10,
                token_budget: 0,
                candidates: corpus_slices.clone(),
            };
            let t0 = Instant::now();
            let res = if use_legacy {
                super::super::basic::legacy_substring_rank_slices(&req)
            } else {
                provider.rank_recall(&req).expect("fts5 bm25 ok")
            };
            lat.push(t0.elapsed().as_secs_f64() * 1000.0);
            let rel: HashSet<&str> = case.relevant_ids.iter().map(String::as_str).collect();
            let top5: Vec<&str> = res.ranked.iter().take(5).map(|x| x.memory_id.as_str()).collect();
            let top10: Vec<&str> = res.ranked.iter().take(10).map(|x| x.memory_id.as_str()).collect();
            let hits5 = top5.iter().filter(|id| rel.contains(**id)).count();
            let hits10 = top10.iter().filter(|id| rel.contains(**id)).count();
            sum_r5 += hits5 as f64 / rel.len().max(1) as f64;
            sum_r10 += hits10 as f64 / rel.len().max(1) as f64;
            sum_p5 += hits5 as f64 / 5.0;
            let rr = top10
                .iter()
                .position(|id| rel.contains(*id))
                .map(|i| 1.0 / (i as f64 + 1.0))
                .unwrap_or(0.0);
            sum_mrr += rr;
        }
        lat.sort_by(|a, b| a.total_cmp(b));
        let n = recall_cases.len().max(1) as f64;
        (
            sum_r5 / n,
            sum_r10 / n,
            sum_p5 / n,
            sum_mrr / n,
            percentile_ms(&lat, 0.50),
            percentile_ms(&lat, 0.95),
        )
    }

    #[test]
    fn compare_legacy_substring_vs_basic_fts5_bm25_and_agent_mcp_paths() {
        let v1: BenchmarkFixtureV1 =
            serde_json::from_str(include_str!("../../tests/fixtures/memory_benchmark_v1.json")).unwrap();
        let tr: BenchmarkFixtureV2 =
            serde_json::from_str(include_str!("../../tests/fixtures/memory_benchmark_v2_train.json")).unwrap();
        let dv: BenchmarkFixtureV2 =
            serde_json::from_str(include_str!("../../tests/fixtures/memory_benchmark_v2_dev.json")).unwrap();
        let ho: BenchmarkFixtureV2 =
            serde_json::from_str(include_str!("../../tests/fixtures/memory_benchmark_v2_test.json")).unwrap();

        println!("=== BEFORE (LEGACY SUBSTRING) VS AFTER (IN-MEMORY FTS5 BM25) RECALL COMPARISON ===");
        for (name, corpus, cases) in [
            ("V1", &v1.corpus, &v1.recall_cases),
            ("V2_TRAIN", &tr.corpus, &tr.recall_cases),
            ("V2_DEV", &dv.corpus, &dv.recall_cases),
            ("V2_PUBLIC_HOLDOUT", &ho.corpus, &ho.recall_cases),
        ] {
            let before = eval_recall_pair(corpus, cases, true);
            let after = eval_recall_pair(corpus, cases, false);
            println!(
                "{name}: BEFORE(substring) R@5={:.4} P@5={:.4} MRR={:.4} p95={:.3}ms | AFTER(FTS5_BM25) R@5={:.4} P@5={:.4} MRR={:.4} p95={:.3}ms",
                before.0, before.2, before.3, before.5, after.0, after.2, after.3, after.5
            );
            assert!(
                after.0 >= before.0 && after.3 >= before.3,
                "FTS5 BM25 must never regress below legacy substring on {name}"
            );
            assert!(after.0 >= 0.85, "FTS5 BM25 R@5 should exceed 0.85 on {name}, got {:.4}", after.0);
        }

        // End-to-end production MCP path test across Codex, Claude Code, Cursor, Antigravity, WorkBuddy:
        let dir = tempfile::tempdir().expect("tempdir");
        let vault: crate::vault::SharedVault = std::sync::Arc::new(crate::vault::Vault::new(
            dir.path().join("vault-local.db"),
            crate::vault::keys::KeySource::Ephemeral {
                key: crate::vault::crypto::SymmetricKey::random().expect("key"),
            },
        ));
        vault.unlock().expect("unlock");

        let save_res = crate::sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-test",
            "codex",
            "memory.save",
            &serde_json::json!({
                "kind": "experience",
                "project": "compat-repo",
                "title": "Axum 0.8 HTTP/2 GOAWAY 502 fix",
                "summary": "Raise upstream idle timeout above Envoy drain period",
                "body": "网关 HTTP/2 偶发 502 报错是因为 Axum keepalive 比 Envoy drain 先断连，调整 timeout 后恢复。",
                "anchors": ["axum", "envoy", "502"],
                "importance": 3
            }),
            true,
        )
        .expect("save ok")
        .expect("local handled");
        let saved_id = save_res["record"]["id"]
            .as_str()
            .expect("record.id")
            .to_owned();

        for adapter in ["codex", "claude-code", "cursor", "antigravity", "workbuddy"] {
            // Non-contiguous multi-term query that previously returned 0 results with substring contains():
            let search = crate::sync::local_mcp::execute_local_memory_tool(
                &vault,
                "",
                "local",
                "dev-test",
                adapter,
                "memory.search",
                &serde_json::json!({"query": "envoy 502 keepalive", "limit": 5}),
                true,
            )
            .expect("search ok")
            .expect("local handled");
            let results = search["results"].as_array().expect("results array");
            assert!(
                results.iter().any(|r| r["id"] == saved_id),
                "adapter '{adapter}' memory.search must find non-contiguous FTS5 BM25 match"
            );

            // CJK non-contiguous query via memory.recall:
            let recall = crate::sync::local_mcp::execute_local_memory_tool(
                &vault,
                "",
                "local",
                "dev-test",
                adapter,
                "memory.recall",
                &serde_json::json!({"query": "网关 502 断连", "project": "compat-repo", "top_k": 5}),
                true,
            )
            .expect("recall ok")
            .expect("local handled");
            let records = recall["records"].as_array().expect("records array");
            assert!(
                records.iter().any(|r| r["id"] == saved_id),
                "adapter '{adapter}' memory.recall must find CJK FTS5 BM25 match"
            );

            // Single-word exact compatibility + memory.get still work identically:
            let got = crate::sync::local_mcp::execute_local_memory_tool(
                &vault,
                "",
                "local",
                "dev-test",
                adapter,
                "memory.get",
                &serde_json::json!({"id": saved_id}),
                true,
            )
            .expect("get ok")
            .expect("local handled");
            assert_eq!(got["record"]["id"], saved_id);
        }
    }

    #[test]
    fn benchmark_basic_vs_pro_comparison() {
        let Ok(raw_bin) = std::env::var("MIPO_BENCHMARK_PRO_BIN") else {
            eprintln!("Skipping benchmark_basic_vs_pro_comparison (MIPO_BENCHMARK_PRO_BIN unset)");
            return;
        };
        let bin_path = PathBuf::from(raw_bin.trim());
        assert!(bin_path.is_file(), "MIPO_BENCHMARK_PRO_BIN does not exist: {}", bin_path.display());

        let bin_size_bytes = std::fs::metadata(&bin_path).map(|m| m.len()).unwrap_or(0);
        let t_boot = Instant::now();
        let pro = SidecarMemoryProvider::spawn(SidecarConfig::with_binary(&bin_path))
            .expect("spawn external memory provider");
        let startup_ms = t_boot.elapsed().as_secs_f64() * 1000.0;
        let caps = pro.capabilities();
        assert_eq!(caps.tier, "pro");
        println!(
            "=== PROVIDER RESOURCE TELEMETRY: id={} version={} size_bytes={} ({:.2} MiB) cold_startup_ms={:.3} ===",
            caps.provider_id,
            caps.provider_version,
            bin_size_bytes,
            bin_size_bytes as f64 / (1024.0 * 1024.0),
            startup_ms
        );

        let raw_v1 = include_str!("../../tests/fixtures/memory_benchmark_v1.json");
        let v1: BenchmarkFixtureV1 = serde_json::from_str(raw_v1).unwrap();
        let raw_train = include_str!("../../tests/fixtures/memory_benchmark_v2_train.json");
        let train: BenchmarkFixtureV2 = serde_json::from_str(raw_train).unwrap();
        let raw_dev = include_str!("../../tests/fixtures/memory_benchmark_v2_dev.json");
        let dev: BenchmarkFixtureV2 = serde_json::from_str(raw_dev).unwrap();
        let raw_test = include_str!("../../tests/fixtures/memory_benchmark_v2_test.json");
        let holdout: BenchmarkFixtureV2 = serde_json::from_str(raw_test).unwrap();

        let basic = BasicMemoryProvider;
        for (split_label, raw_json, corpus, dedup, clusters, conflict, recall, quality) in [
            ("V1", raw_v1, &v1.corpus, &v1.dedup_cases, &[][..], &v1.conflict_cases, &v1.recall_cases, &[][..]),
            ("V2_TRAIN", raw_train, &train.corpus, &train.dedup_cases, &train.merge_clusters[..], &train.conflict_cases, &train.recall_cases, &train.quality_cases[..]),
            ("V2_DEV", raw_dev, &dev.corpus, &dev.dedup_cases, &dev.merge_clusters[..], &dev.conflict_cases, &dev.recall_cases, &dev.quality_cases[..]),
            ("V2_PUBLIC_HOLDOUT", raw_test, &holdout.corpus, &holdout.dedup_cases, &holdout.merge_clusters[..], &holdout.conflict_cases, &holdout.recall_cases, &holdout.quality_cases[..]),
        ] {
            eval_suite_with(
                &basic,
                &format!("BASIC [{split_label}]"),
                raw_json,
                corpus,
                dedup,
                clusters,
                conflict,
                recall,
                quality,
            );
            eval_suite_with(
                &pro,
                &format!("PRO [{split_label}]"),
                raw_json,
                corpus,
                dedup,
                clusters,
                conflict,
                recall,
                quality,
            );
        }

        // Batch latency & concurrent burst stability (40 parallel calls across 4 threads)
        let pro_arc = std::sync::Arc::new(pro);
        let sample_corpus: Vec<MemorySlice> = holdout.corpus.iter().map(|r| MemorySlice::from_record(r, 2000)).collect();
        let t_batch = Instant::now();
        let _ = pro_arc
            .propose_merge(&ProposeMergeRequest {
                project: String::new(),
                memories: sample_corpus.clone(),
                max_proposals: 15,
            })
            .expect("batch merge ok");
        let batch_merge_ms = t_batch.elapsed().as_secs_f64() * 1000.0;

        let t_burst = Instant::now();
        let mut handles = Vec::new();
        for tid in 0..4 {
            let p = std::sync::Arc::clone(&pro_arc);
            let c = sample_corpus.clone();
            handles.push(std::thread::spawn(move || {
                for j in 0..10 {
                    let q = if (tid + j) % 2 == 0 {
                        "Axum Envoy HTTP/2 502"
                    } else {
                        "PostgreSQL advisory lock transaction"
                    };
                    let out = p
                        .rank_recall(&RankRecallRequest {
                            query: q.to_owned(),
                            project: String::new(),
                            task_kind: String::new(),
                            agent: "codex".to_owned(),
                            anchors: vec![],
                            top_k: 5,
                            token_budget: 600,
                            candidates: c.clone(),
                        })
                        .expect("concurrent rank_recall ok");
                    assert!(!out.ranked.is_empty());
                }
            }));
        }
        for h in handles {
            h.join().expect("worker join");
        }
        let burst_ms = t_burst.elapsed().as_secs_f64() * 1000.0;
        println!(
            "CONCURRENCY_&_BATCH: batch_merge_ms={batch_merge_ms:.3} burst_40_calls_4_threads_ms={burst_ms:.3} errors=0"
        );
    }
}
