//! Host-side unified write governance for Memory Intelligence proposals.
//!
//! Security & consistency guarantees (Phase 1.1 Hardened):
//! 1. Providers can only propose mutations (`GovernanceProposal`); Host performs all writes.
//! 2. Requires explicit user approval whenever `requires_approval` is true (always forced on
//!    merges, temporal supersession/conflicts, and skill drafts/updates).
//! 3. `apply_proposal` and `revert_snapshot` execute all memory writes, `RevisionSnapshot`
//!    creation/update, `GovernanceProposal` status transition, and optional `skill` writes
//!    inside ONE atomic SQLite `IMMEDIATE` transaction (`commit_governance_batch`).
//! 4. Optimistic concurrency control: `apply_proposal` checks live SQLCipher revisions and
//!    records `pre_apply_revisions` + `post_apply_revisions`; `revert_snapshot` verifies
//!    that no other Agent concurrently modified the touched records after apply (failing
//!    closed with `CONCURRENT_MODIFICATION` unless `force = true`).
//! 5. State machine idempotency: only `"pending_review"` can be applied; dismissed/applied/reverted
//!    proposals refuse double-apply cleanly; already-reverted snapshots refuse double-revert.
//! 6. Non-destructive open JSON format: original source records are preserved (`consolidated`
//!    or `historical`) and all records remain readable, editable, and exportable under Basic.

use super::protocol::{GovernanceProposal, RevisionSnapshot};
use crate::sync::EngineError;
use crate::sync::local_mcp::{
    list_local_entities, load_universal_entity, persist_universal_memory_write, save_universal_entity,
};
use crate::sync::local_ops::local_memory_get;
use crate::vault::SharedVault;
use crate::vault::crypto::seal_random;
use crate::vault::store::now_ms;
use crate::vault::store_ext::{GovernanceEntityWrite, GovernanceMemoryWrite};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};

pub const ENTITY_PROPOSAL: &str = "memory_proposal";
pub const ENTITY_SNAPSHOT: &str = "memory_revision_snapshot";

static GOVERNANCE_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

fn governance_lock() -> &'static Mutex<()> {
    GOVERNANCE_LOCK.get_or_init(|| Mutex::new(()))
}

fn universal_target(vault: &SharedVault, account_id: &str) -> (SharedVault, String) {
    if let Some(universal) = vault.ensure_local_universal_vault() {
        let _ = universal.unlock();
        return (universal, "local".to_owned());
    }
    let is_local_file = vault
        .current_path()
        .file_name()
        .and_then(|n| n.to_str())
        == Some("vault-local.db");
    let acct = if is_local_file || account_id.trim().is_empty() {
        "local".to_owned()
    } else {
        account_id.to_owned()
    };
    (vault.clone(), acct)
}

fn build_memory_write(
    vault: &SharedVault,
    target_acct: &str,
    record: &Value,
    deleted: bool,
) -> Result<GovernanceMemoryWrite, EngineError> {
    let id = record
        .get("id")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| EngineError::new("INVALID_INPUT", "record.id missing"))?;
    let body = record
        .get("body")
        .or_else(|| record.get("content"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let source_agent = record
        .get("source_agent")
        .and_then(Value::as_str)
        .unwrap_or("mipo")
        .to_owned();
    let key = vault.memory_key().map_err(crate::sync::to_engine_error)?;
    let c_aad = format!("mipo/vault/v1/content|account={target_acct}|record={id}|schema=1");
    let m_aad = format!("mipo/vault/v1/meta|account={target_acct}|record={id}|schema=1");
    let sealed_content = seal_random(&key, body.as_bytes(), c_aad.as_bytes())
        .map_err(|e| EngineError::new("VAULT_CRYPTO", e.to_string()))?;
    let sealed_meta = seal_random(&key, record.to_string().as_bytes(), m_aad.as_bytes())
        .map_err(|e| EngineError::new("VAULT_CRYPTO", e.to_string()))?;
    Ok(GovernanceMemoryWrite {
        account_id: target_acct.to_owned(),
        record_id: id.to_owned(),
        deleted,
        source_agent: Some(source_agent),
        sealed_content: Some(sealed_content),
        sealed_meta: Some(sealed_meta),
        content_aad: Some(c_aad),
        meta_aad: Some(m_aad),
    })
}

fn build_entity_write(
    vault: &SharedVault,
    target_acct: &str,
    entity_type: &str,
    entity_id: &str,
    deleted: bool,
    payload: &Value,
) -> Result<GovernanceEntityWrite, EngineError> {
    let key = vault.memory_key().map_err(crate::sync::to_engine_error)?;
    let aad = format!("mipo/vault/v1/entity/{entity_type}/{target_acct}/{entity_id}");
    let plain = serde_json::to_vec(payload)
        .map_err(|e| EngineError::new("ENCODE_ERROR", e.to_string()))?;
    let sealed = seal_random(&key, &plain, aad.as_bytes())
        .map_err(|e| EngineError::new("VAULT_CRYPTO", e.to_string()))?;
    Ok(GovernanceEntityWrite {
        account_id: target_acct.to_owned(),
        entity_type: entity_type.to_owned(),
        entity_id: entity_id.to_owned(),
        deleted,
        sealed_payload: Some(sealed),
        aad: Some(aad),
    })
}

fn map_vault_commit_error(err: crate::vault::VaultError) -> EngineError {
    let msg = err.to_string();
    if msg.contains("CONCURRENT_MODIFICATION:") {
        return EngineError::new("CONCURRENT_MODIFICATION", msg);
    }
    EngineError::new("VAULT_ERROR", msg)
}

fn mirror_cloud_outbox_best_effort(
    vault: &SharedVault,
    server: &str,
    account_id: &str,
    device_id: &str,
    records: &[(&str, Value)],
) {
    if server.trim().is_empty() || account_id.trim().is_empty() || account_id == "local" {
        return;
    }
    if vault.ensure_local_universal_vault().is_none() {
        return;
    }
    for (op, rec) in records {
        let Some(id) = rec.get("id").and_then(Value::as_str) else {
            continue;
        };
        let body = rec
            .get("body")
            .or_else(|| rec.get("content"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let source_agent = rec
            .get("source_agent")
            .and_then(Value::as_str)
            .unwrap_or("mipo");
        let sync_payload = json!({
            "account_id": account_id,
            "device_id": device_id,
            "schema_version": crate::sync::SCHEMA_VERSION,
            "format": if *op == "create" {
                "mipo.memory.create.v1"
            } else if *op == "delete" {
                "mipo.memory.delete.v1"
            } else {
                "mipo.memory.patch.v1"
            },
            "record": rec,
            "content": body,
            "source_agent": source_agent,
        });
        let _ = persist_universal_memory_write(
            vault,
            server,
            account_id,
            op,
            id,
            Some(body),
            Some(&rec),
            Some(source_agent),
            &sync_payload,
        );
    }
}

fn validate_proposal_for_save(
    vault: &SharedVault,
    account_id: &str,
    mut prop: GovernanceProposal,
) -> Result<GovernanceProposal, EngineError> {
    prop.proposal_id = prop.proposal_id.trim().to_owned();
    if prop.proposal_id.is_empty() {
        prop.proposal_id = format!("prop_{}", crate::store::new_uuid());
    }
    if prop.protocol.trim().is_empty() {
        prop.protocol = super::protocol::PROTOCOL_VERSION.to_owned();
    }
    if prop.status.trim().is_empty() {
        prop.status = "pending_review".to_owned();
    }
    let is_skill_op = matches!(prop.kind.as_str(), "skill_draft" | "skill_update");
    if !is_skill_op && prop.target_memory_ids.is_empty() {
        return Err(EngineError::new(
            "INVALID_PROPOSAL",
            "Memory mutation proposal must reference at least one target_memory_ids entry",
        ));
    }
    for tid in &prop.target_memory_ids {
        let found = local_memory_get(vault, account_id, tid)
            .map_err(crate::sync::to_engine_error)?;
        if found.is_none() {
            return Err(EngineError::new(
                "NOT_FOUND",
                format!("Proposal references missing memory '{tid}'"),
            ));
        }
    }
    if matches!(
        prop.kind.as_str(),
        "merge" | "temporal_supersede" | "contradiction" | "skill_draft" | "skill_update"
    ) {
        prop.requires_approval = true;
    }
    let now = now_ms();
    if prop.created_at == 0 {
        prop.created_at = now;
    }
    prop.updated_at = now;
    Ok(prop)
}

pub fn save_proposal(
    vault: &SharedVault,
    account_id: &str,
    proposal: GovernanceProposal,
) -> Result<GovernanceProposal, EngineError> {
    let validated = validate_proposal_for_save(vault, account_id, proposal)?;
    let val = serde_json::to_value(&validated)
        .map_err(|e| EngineError::new("ENCODE_ERROR", e.to_string()))?;
    save_universal_entity(
        vault,
        account_id,
        ENTITY_PROPOSAL,
        &validated.proposal_id,
        false,
        &val,
    )?;
    Ok(validated)
}

pub fn load_proposal(
    vault: &SharedVault,
    account_id: &str,
    proposal_id: &str,
) -> Result<Option<GovernanceProposal>, EngineError> {
    let Some(val) = load_universal_entity(vault, account_id, ENTITY_PROPOSAL, proposal_id)? else {
        return Ok(None);
    };
    let parsed: GovernanceProposal = serde_json::from_value(val)
        .map_err(|e| EngineError::new("DECODE_ERROR", e.to_string()))?;
    Ok(Some(parsed))
}

pub fn list_proposals(
    vault: &SharedVault,
    account_id: &str,
    status_filter: Option<&str>,
) -> Result<Vec<GovernanceProposal>, EngineError> {
    let raw = list_local_entities(vault, account_id, ENTITY_PROPOSAL)?;
    let want = status_filter.map(str::trim).filter(|s| !s.is_empty());
    let mut out = Vec::new();
    for item in raw {
        if let Ok(prop) = serde_json::from_value::<GovernanceProposal>(item)
            && want.is_none_or(|w| prop.status == w)
        {
            out.push(prop);
        }
    }
    out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    Ok(out)
}

pub fn dismiss_proposal(
    vault: &SharedVault,
    account_id: &str,
    proposal_id: &str,
    note: &str,
) -> Result<GovernanceProposal, EngineError> {
    let _guard = governance_lock()
        .lock()
        .map_err(|_| EngineError::new("HOST_LOCK_POISONED", "Governance lock poisoned"))?;
    let (target_vault, target_acct) = universal_target(vault, account_id);
    let mut prop = load_proposal(vault, account_id, proposal_id)?
        .ok_or_else(|| EngineError::new("NOT_FOUND", format!("Proposal '{proposal_id}' not found")))?;
    if prop.status != "pending_review" {
        return Err(EngineError::new(
            "PROPOSAL_NOT_PENDING",
            format!("Proposal '{proposal_id}' is '{}' and cannot be dismissed", prop.status),
        ));
    }
    let ent_keys = vec![(ENTITY_PROPOSAL.to_owned(), prop.proposal_id.clone())];
    let ent_revs = target_vault
        .with_store(|store| store.entity_revisions(&target_acct, &ent_keys))
        .map_err(crate::sync::to_engine_error)?;
    let prop_rev = *ent_revs
        .get(&(ENTITY_PROPOSAL.to_owned(), prop.proposal_id.clone()))
        .unwrap_or(&0);
    if prop_rev <= 0 {
        return Err(EngineError::new("NOT_FOUND", format!("Proposal '{proposal_id}' missing in primary store")));
    }
    prop.status = "dismissed".to_owned();
    prop.resolution_note = note.trim().to_owned();
    prop.updated_at = now_ms();
    let val = serde_json::to_value(&prop)
        .map_err(|e| EngineError::new("ENCODE_ERROR", e.to_string()))?;
    let ew = build_entity_write(&target_vault, &target_acct, ENTITY_PROPOSAL, &prop.proposal_id, false, &val)?;
    let expected_ent = vec![(target_acct.clone(), ENTITY_PROPOSAL.to_owned(), prop.proposal_id.clone(), prop_rev)];
    target_vault
        .with_store(|store| store.commit_governance_batch(&[], &expected_ent, &[], &[ew]))
        .map_err(map_vault_commit_error)?;
    Ok(prop)
}

pub fn list_snapshots(
    vault: &SharedVault,
    account_id: &str,
) -> Result<Vec<RevisionSnapshot>, EngineError> {
    let raw = list_local_entities(vault, account_id, ENTITY_SNAPSHOT)?;
    let mut out = Vec::new();
    for item in raw {
        if let Ok(snap) = serde_json::from_value::<RevisionSnapshot>(item) {
            out.push(snap);
        }
    }
    out.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    Ok(out)
}

/// Build open-format version history entries for `MemoryHistoryDialog.qml` from local
/// governance revision snapshots whenever `memory.get` reads a local memory record.
pub fn history_entries_for_record(
    vault: &SharedVault,
    account_id: &str,
    record_id: &str,
) -> Vec<Value> {
    let Ok(snapshots) = list_snapshots(vault, account_id) else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    let mut ver_counter = 1usize;
    for snap in &snapshots {
        let touched_before = snap
            .records_before
            .iter()
            .find(|r| r.get("id").and_then(Value::as_str) == Some(record_id));
        let touched_created = snap.created_memory_ids.iter().any(|id| id == record_id);
        if touched_before.is_none() && !touched_created {
            continue;
        }
        let prop_opt = load_proposal(vault, account_id, &snap.proposal_id).ok().flatten();
        let note = match prop_opt.as_ref() {
            Some(p) if snap.reverted_at.is_some() => {
                format!("{}（已撤销）: {}", p.kind, p.reason)
            }
            Some(p) => format!("{}: {}", p.kind, p.reason),
            None => snap.operation.clone(),
        };
        let agent = touched_before
            .and_then(|r| r.get("source_agent").and_then(Value::as_str))
            .unwrap_or("mipo.governance");
        let snapshot_obj = touched_before.cloned().unwrap_or_else(|| {
            json!({
                "title": format!("Governance {} ({})", snap.operation, record_id),
                "summary": note,
                "status": if snap.reverted_at.is_some() { "reverted" } else { "active" },
            })
        });
        entries.push(json!({
            "version": ver_counter,
            "at": snap.created_at,
            "agent": agent,
            "note": note,
            "snapshot_id": snap.snapshot_id,
            "proposal_id": snap.proposal_id,
            "reverted_at": snap.reverted_at,
            "can_revert": snap.reverted_at.is_none(),
            "snapshot": snapshot_obj,
        }));
        ver_counter += 1;
    }
    entries
}

/// Applies an approved `GovernanceProposal` inside a single atomic SQLite `IMMEDIATE`
/// transaction (`commit_governance_batch`), capturing `RevisionSnapshot` + optimistic
/// revision preconditions so partial failures or concurrent edits never corrupt Vault.
pub fn apply_proposal(
    vault: &SharedVault,
    server: &str,
    account_id: &str,
    device_id: &str,
    proposal_id: &str,
    approved_by_user: bool,
) -> Result<Value, EngineError> {
    apply_proposal_with_choice(
        vault,
        server,
        account_id,
        device_id,
        proposal_id,
        approved_by_user,
        None,
    )
}

pub fn apply_proposal_with_choice(
    vault: &SharedVault,
    server: &str,
    account_id: &str,
    device_id: &str,
    proposal_id: &str,
    approved_by_user: bool,
    chosen_active_memory_id: Option<&str>,
) -> Result<Value, EngineError> {
    let _guard = governance_lock()
        .lock()
        .map_err(|_| EngineError::new("HOST_LOCK_POISONED", "Governance lock poisoned"))?;
    let mut prop = load_proposal(vault, account_id, proposal_id)?
        .ok_or_else(|| EngineError::new("NOT_FOUND", format!("Proposal '{proposal_id}' not found")))?;
    if prop.status == "applied" {
        return Err(EngineError::new("ALREADY_APPLIED", "Proposal has already been applied"));
    }
    if prop.status != "pending_review" {
        return Err(EngineError::new(
            "PROPOSAL_NOT_PENDING",
            format!("Proposal '{proposal_id}' is '{}' and cannot be applied", prop.status),
        ));
    }
    if prop.requires_approval && !approved_by_user {
        return Err(EngineError::new(
            "APPROVAL_REQUIRED",
            format!("Proposal '{proposal_id}' ({}) requires explicit user approval", prop.kind),
        ));
    }
    if let Some(chosen) = chosen_active_memory_id.map(str::trim).filter(|s| !s.is_empty()) {
        if !prop.target_memory_ids.iter().any(|tid| tid == chosen) {
            return Err(EngineError::new(
                "INVALID_INPUT",
                format!("chosenActiveMemoryId '{chosen}' is not in target_memory_ids"),
            ));
        }
        prop.active_memory_id = Some(chosen.to_owned());
    }

    let now = now_ms();
    let mut records_before = Vec::with_capacity(prop.target_memory_ids.len());
    for tid in &prop.target_memory_ids {
        let rec = local_memory_get(vault, account_id, tid)
            .map_err(crate::sync::to_engine_error)?
            .ok_or_else(|| EngineError::new("NOT_FOUND", format!("Target memory '{tid}' missing")))?;
        records_before.push(rec);
    }

    let (target_vault, target_acct) = universal_target(vault, account_id);
    let rev_map = target_vault
        .with_store(|store| store.memory_record_revisions(&target_acct, &prop.target_memory_ids))
        .map_err(crate::sync::to_engine_error)?;

    let mut pre_apply_revisions = BTreeMap::new();
    let mut expected_revisions = Vec::with_capacity(prop.target_memory_ids.len() + 1);
    for tid in &prop.target_memory_ids {
        let rev = *rev_map.get(tid).unwrap_or(&0);
        if rev <= 0 {
            return Err(EngineError::new(
                "NOT_FOUND",
                format!("Target memory '{tid}' revision missing in primary store"),
            ));
        }
        pre_apply_revisions.insert(tid.clone(), rev);
        expected_revisions.push((target_acct.clone(), tid.clone(), rev));
    }

    let snapshot_id = format!("snap_{}", crate::store::new_uuid());
    let ent_keys = vec![
        (ENTITY_PROPOSAL.to_owned(), prop.proposal_id.clone()),
        (ENTITY_SNAPSHOT.to_owned(), snapshot_id.clone()),
    ];
    let ent_revs = target_vault
        .with_store(|store| store.entity_revisions(&target_acct, &ent_keys))
        .map_err(crate::sync::to_engine_error)?;
    let prop_rev = *ent_revs
        .get(&(ENTITY_PROPOSAL.to_owned(), prop.proposal_id.clone()))
        .unwrap_or(&0);
    if prop_rev <= 0 {
        return Err(EngineError::new(
            "NOT_FOUND",
            format!("Proposal '{}' missing entity revision in primary store", prop.proposal_id),
        ));
    }
    let expected_entity_revisions = vec![
        (target_acct.clone(), ENTITY_PROPOSAL.to_owned(), prop.proposal_id.clone(), prop_rev),
        (target_acct.clone(), ENTITY_SNAPSHOT.to_owned(), snapshot_id.clone(), 0),
    ];

    let mut created_memory_ids = Vec::new();
    let mut created_skill_ids = Vec::new();
    let mut memory_writes = Vec::new();
    let mut entity_writes = Vec::new();
    let mut mirror_ops: Vec<(&'static str, Value)> = Vec::new();

    match prop.kind.as_str() {
        "merge" => {
            let mut merged = prop.proposed_record.clone().unwrap_or_else(|| {
                records_before.first().cloned().unwrap_or_else(|| json!({}))
            });
            let merged_id = format!("mem_merged_{}", &crate::store::new_uuid()[..12]);
            merged["id"] = json!(merged_id.clone());
            merged["status"] = json!("active");
            merged["verification"] = json!("verified");
            merged["source_memory_ids"] = json!(prop.target_memory_ids);
            merged["consolidated_from_proposal"] = json!(prop.proposal_id);
            merged["snapshot_id"] = json!(snapshot_id);
            merged["created_at"] = json!(now);
            merged["updated_at"] = json!(now);
            if merged.get("source_agent").and_then(Value::as_str).unwrap_or("").is_empty() {
                merged["source_agent"] = json!("mipo");
            }
            expected_revisions.push((target_acct.clone(), merged_id.clone(), 0));
            memory_writes.push(build_memory_write(&target_vault, &target_acct, &merged, false)?);
            mirror_ops.push(("create", merged));
            created_memory_ids.push(merged_id.clone());

            for mut src in records_before.clone() {
                src["status"] = json!("consolidated");
                src["consolidated_into"] = json!(merged_id.clone());
                src["updated_at"] = json!(now);
                memory_writes.push(build_memory_write(&target_vault, &target_acct, &src, false)?);
                mirror_ops.push(("patch", src));
            }
        }
        "temporal_supersede" | "contradiction" => {
            let active_id = prop
                .active_memory_id
                .clone()
                .or_else(|| prop.target_memory_ids.first().cloned())
                .unwrap_or_default();
            for mut src in records_before.clone() {
                let id = src.get("id").and_then(Value::as_str).unwrap_or("").to_owned();
                if id == active_id {
                    src["status"] = json!("active");
                    src["conflict_resolved_by_proposal"] = json!(prop.proposal_id);
                    src["updated_at"] = json!(now);
                } else {
                    src["status"] = json!("historical");
                    src["superseded_by"] = json!(active_id);
                    src["superseded_at"] = json!(now);
                    src["updated_at"] = json!(now);
                }
                memory_writes.push(build_memory_write(&target_vault, &target_acct, &src, false)?);
                mirror_ops.push(("patch", src));
            }
        }
        "skill_draft" | "skill_update" => {
            let Some(mut skill) = prop.proposed_skill.clone() else {
                return Err(EngineError::new("INVALID_PROPOSAL", "proposed_skill is required for skill proposal"));
            };
            let skill_id = skill
                .get("id")
                .or_else(|| skill.get("name"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| format!("skill_{}", &crate::store::new_uuid()[..12]));
            skill["id"] = json!(skill_id.clone());
            skill["status"] = json!("active");
            skill["verification"] = json!("user_approved");
            skill["origin_proposal_id"] = json!(prop.proposal_id);
            skill["updated_at"] = json!(now);
            entity_writes.push(build_entity_write(
                &target_vault,
                &target_acct,
                "skill",
                &skill_id,
                false,
                &skill,
            )?);
            created_skill_ids.push(skill_id);
        }
        "archive_low_value" => {
            for mut src in records_before.clone() {
                src["status"] = json!("archived");
                src["archived_by_proposal"] = json!(prop.proposal_id);
                src["updated_at"] = json!(now);
                memory_writes.push(build_memory_write(&target_vault, &target_acct, &src, false)?);
                mirror_ops.push(("patch", src));
            }
        }
        other => {
            return Err(EngineError::new(
                "UNSUPPORTED_PROPOSAL_KIND",
                format!("Unsupported proposal kind: {other}"),
            ));
        }
    }

    let mut post_apply_revisions = BTreeMap::new();
    for (tid, pre_rev) in &pre_apply_revisions {
        post_apply_revisions.insert(tid.clone(), pre_rev + 1);
    }
    for cid in &created_memory_ids {
        post_apply_revisions.insert(cid.clone(), 1);
    }

    let snapshot = RevisionSnapshot {
        snapshot_id: snapshot_id.clone(),
        proposal_id: prop.proposal_id.clone(),
        operation: prop.kind.clone(),
        created_at: now,
        reverted_at: None,
        records_before,
        created_memory_ids,
        created_skill_ids,
        pre_apply_revisions,
        post_apply_revisions,
    };
    let snap_val = serde_json::to_value(&snapshot)
        .map_err(|e| EngineError::new("ENCODE_ERROR", e.to_string()))?;
    entity_writes.push(build_entity_write(
        &target_vault,
        &target_acct,
        ENTITY_SNAPSHOT,
        &snapshot_id,
        false,
        &snap_val,
    )?);

    prop.status = "applied".to_owned();
    prop.snapshot_id = Some(snapshot_id);
    prop.updated_at = now;
    let prop_val = serde_json::to_value(&prop)
        .map_err(|e| EngineError::new("ENCODE_ERROR", e.to_string()))?;
    entity_writes.push(build_entity_write(
        &target_vault,
        &target_acct,
        ENTITY_PROPOSAL,
        &prop.proposal_id,
        false,
        &prop_val,
    )?);

    target_vault
        .with_store(|store| {
            store.commit_governance_batch(
                &expected_revisions,
                &expected_entity_revisions,
                &memory_writes,
                &entity_writes,
            )
        })
        .map_err(map_vault_commit_error)?;

    let mirror_refs: Vec<(&str, Value)> = mirror_ops.iter().map(|(op, v)| (*op, v.clone())).collect();
    mirror_cloud_outbox_best_effort(vault, server, account_id, device_id, &mirror_refs);

    Ok(json!({
        "applied": true,
        "proposal": prop,
        "snapshot": snapshot,
    }))
}

/// Resolves a conflict proposal non-destructively by keeping ALL versions active and
/// traceable side-by-side (`coexisting_versions`), protected by atomic SQL CAS +
/// reversible `RevisionSnapshot`.
pub fn keep_both_proposal(
    vault: &SharedVault,
    server: &str,
    account_id: &str,
    device_id: &str,
    proposal_id: &str,
    note: &str,
) -> Result<Value, EngineError> {
    let _guard = governance_lock()
        .lock()
        .map_err(|_| EngineError::new("HOST_LOCK_POISONED", "Governance lock poisoned"))?;
    let mut prop = load_proposal(vault, account_id, proposal_id)?
        .ok_or_else(|| EngineError::new("NOT_FOUND", format!("Proposal '{proposal_id}' not found")))?;
    if prop.status == "applied" {
        return Err(EngineError::new("ALREADY_APPLIED", "Proposal has already been applied"));
    }
    if prop.status != "pending_review" {
        return Err(EngineError::new(
            "PROPOSAL_NOT_PENDING",
            format!("Proposal '{proposal_id}' is '{}' and cannot be resolved", prop.status),
        ));
    }
    if !matches!(prop.kind.as_str(), "contradiction" | "temporal_supersede") {
        return Err(EngineError::new(
            "INVALID_INPUT",
            format!("keep_both only applies to conflict proposals, got '{}'", prop.kind),
        ));
    }

    let now = now_ms();
    let mut records_before = Vec::with_capacity(prop.target_memory_ids.len());
    for tid in &prop.target_memory_ids {
        let rec = local_memory_get(vault, account_id, tid)
            .map_err(crate::sync::to_engine_error)?
            .ok_or_else(|| EngineError::new("NOT_FOUND", format!("Target memory '{tid}' missing")))?;
        records_before.push(rec);
    }

    let (target_vault, target_acct) = universal_target(vault, account_id);
    let rev_map = target_vault
        .with_store(|store| store.memory_record_revisions(&target_acct, &prop.target_memory_ids))
        .map_err(crate::sync::to_engine_error)?;

    let mut pre_apply_revisions = BTreeMap::new();
    let mut post_apply_revisions = BTreeMap::new();
    let mut expected_revisions = Vec::with_capacity(prop.target_memory_ids.len());
    for tid in &prop.target_memory_ids {
        let rev = *rev_map.get(tid).unwrap_or(&0);
        if rev <= 0 {
            return Err(EngineError::new(
                "NOT_FOUND",
                format!("Target memory '{tid}' revision missing in primary store"),
            ));
        }
        pre_apply_revisions.insert(tid.clone(), rev);
        post_apply_revisions.insert(tid.clone(), rev + 1);
        expected_revisions.push((target_acct.clone(), tid.clone(), rev));
    }

    let snapshot_id = format!("snap_{}", crate::store::new_uuid());
    let ent_keys = vec![
        (ENTITY_PROPOSAL.to_owned(), prop.proposal_id.clone()),
        (ENTITY_SNAPSHOT.to_owned(), snapshot_id.clone()),
    ];
    let ent_revs = target_vault
        .with_store(|store| store.entity_revisions(&target_acct, &ent_keys))
        .map_err(crate::sync::to_engine_error)?;
    let prop_rev = *ent_revs
        .get(&(ENTITY_PROPOSAL.to_owned(), prop.proposal_id.clone()))
        .unwrap_or(&0);
    if prop_rev <= 0 {
        return Err(EngineError::new(
            "NOT_FOUND",
            format!("Proposal '{}' missing entity revision in primary store", prop.proposal_id),
        ));
    }
    let expected_entity_revisions = vec![
        (target_acct.clone(), ENTITY_PROPOSAL.to_owned(), prop.proposal_id.clone(), prop_rev),
        (target_acct.clone(), ENTITY_SNAPSHOT.to_owned(), snapshot_id.clone(), 0),
    ];

    let mut memory_writes = Vec::new();
    let mut mirror_ops: Vec<(&'static str, Value)> = Vec::new();
    for mut src in records_before.clone() {
        src["status"] = json!("active");
        src["conflict_resolved_mode"] = json!("keep_both");
        src["conflict_resolved_by_proposal"] = json!(prop.proposal_id);
        src["coexisting_versions"] = json!(prop.target_memory_ids);
        src["updated_at"] = json!(now);
        memory_writes.push(build_memory_write(&target_vault, &target_acct, &src, false)?);
        mirror_ops.push(("patch", src));
    }

    let snapshot = RevisionSnapshot {
        snapshot_id: snapshot_id.clone(),
        proposal_id: prop.proposal_id.clone(),
        operation: "keep_both".to_owned(),
        created_at: now,
        reverted_at: None,
        records_before,
        created_memory_ids: Vec::new(),
        created_skill_ids: Vec::new(),
        pre_apply_revisions,
        post_apply_revisions,
    };
    let mut entity_writes = Vec::new();
    let snap_val = serde_json::to_value(&snapshot)
        .map_err(|e| EngineError::new("ENCODE_ERROR", e.to_string()))?;
    entity_writes.push(build_entity_write(
        &target_vault,
        &target_acct,
        ENTITY_SNAPSHOT,
        &snapshot_id,
        false,
        &snap_val,
    )?);

    prop.status = "applied".to_owned();
    prop.active_memory_id = None;
    prop.resolution_note = if note.trim().is_empty() {
        "keep_both: preserved multiple fact versions concurrently".to_owned()
    } else {
        format!("keep_both: {}", note.trim())
    };
    prop.snapshot_id = Some(snapshot_id);
    prop.updated_at = now;
    let prop_val = serde_json::to_value(&prop)
        .map_err(|e| EngineError::new("ENCODE_ERROR", e.to_string()))?;
    entity_writes.push(build_entity_write(
        &target_vault,
        &target_acct,
        ENTITY_PROPOSAL,
        &prop.proposal_id,
        false,
        &prop_val,
    )?);

    target_vault
        .with_store(|store| {
            store.commit_governance_batch(
                &expected_revisions,
                &expected_entity_revisions,
                &memory_writes,
                &entity_writes,
            )
        })
        .map_err(map_vault_commit_error)?;

    let mirror_refs: Vec<(&str, Value)> = mirror_ops.iter().map(|(op, v)| (*op, v.clone())).collect();
    mirror_cloud_outbox_best_effort(vault, server, account_id, device_id, &mirror_refs);

    Ok(json!({
        "applied": true,
        "keepBoth": true,
        "proposal": prop,
        "snapshot": snapshot,
    }))
}

/// Reverts a previously applied proposal using its captured `RevisionSnapshot`
/// inside a single atomic transaction with SQL Conditional CAS (`WHERE revision = ?`).
/// - When `force` is false (default), enforces optimistic revision checks against
///   `snapshot.post_apply_revisions` so concurrent edits made by other Agents are
///   never overwritten.
/// - When `force` is true, REQUIRES explicit user confirmation (`confirmed_force = true`),
///   returning `FORCE_CONFIRMATION_REQUIRED` otherwise.
pub fn revert_snapshot(
    vault: &SharedVault,
    server: &str,
    account_id: &str,
    device_id: &str,
    snapshot_id: &str,
    force: bool,
    confirmed_force: bool,
) -> Result<Value, EngineError> {
    if force && !confirmed_force {
        return Err(EngineError::new(
            "FORCE_CONFIRMATION_REQUIRED",
            "Force revert will overwrite concurrent Agent edits and requires explicit user confirmation (confirmedForce=true)",
        ));
    }
    let _guard = governance_lock()
        .lock()
        .map_err(|_| EngineError::new("HOST_LOCK_POISONED", "Governance lock poisoned"))?;
    let val = load_universal_entity(vault, account_id, ENTITY_SNAPSHOT, snapshot_id)?
        .ok_or_else(|| EngineError::new("NOT_FOUND", format!("Snapshot '{snapshot_id}' not found")))?;
    let mut snapshot: RevisionSnapshot = serde_json::from_value(val)
        .map_err(|e| EngineError::new("DECODE_ERROR", e.to_string()))?;
    if snapshot.reverted_at.is_some() {
        return Err(EngineError::new("ALREADY_REVERTED", "Snapshot has already been reverted"));
    }

    let (target_vault, target_acct) = universal_target(vault, account_id);
    let now = now_ms();

    let ent_keys = vec![
        (ENTITY_SNAPSHOT.to_owned(), snapshot_id.to_owned()),
        (ENTITY_PROPOSAL.to_owned(), snapshot.proposal_id.clone()),
    ];
    let ent_revs = target_vault
        .with_store(|store| store.entity_revisions(&target_acct, &ent_keys))
        .map_err(crate::sync::to_engine_error)?;
    let snap_rev = *ent_revs
        .get(&(ENTITY_SNAPSHOT.to_owned(), snapshot_id.to_owned()))
        .unwrap_or(&0);
    if snap_rev <= 0 {
        return Err(EngineError::new(
            "NOT_FOUND",
            format!("Snapshot '{snapshot_id}' revision missing in primary store"),
        ));
    }
    let mut expected_entity_revisions = vec![
        (target_acct.clone(), ENTITY_SNAPSHOT.to_owned(), snapshot_id.to_owned(), snap_rev),
    ];

    let mut expected_revisions = Vec::new();
    if !force && !snapshot.post_apply_revisions.is_empty() {
        for (rid, post_rev) in &snapshot.post_apply_revisions {
            expected_revisions.push((target_acct.clone(), rid.clone(), *post_rev));
        }
    }

    let mut memory_writes = Vec::new();
    let mut mirror_ops: Vec<(&'static str, Value)> = Vec::new();

    for orig in &snapshot.records_before {
        let mut restored = orig.clone();
        let prev_ts = restored.get("updated_at").and_then(Value::as_i64).unwrap_or(0);
        restored["updated_at"] = json!(now.max(prev_ts + 1));
        memory_writes.push(build_memory_write(&target_vault, &target_acct, &restored, false)?);
        mirror_ops.push(("patch", restored));
    }

    for created_id in &snapshot.created_memory_ids {
        if let Ok(Some(mut rec)) = local_memory_get(vault, account_id, created_id) {
            rec["deleted"] = json!(true);
            rec["deleted_at"] = json!(now);
            rec["status"] = json!("reverted");
            rec["updated_at"] = json!(now);
            memory_writes.push(build_memory_write(&target_vault, &target_acct, &rec, true)?);
            mirror_ops.push(("delete", rec));
        }
    }

    let mut entity_writes = Vec::new();
    for skill_id in &snapshot.created_skill_ids {
        entity_writes.push(build_entity_write(
            &target_vault,
            &target_acct,
            "skill",
            skill_id,
            true,
            &json!({"id": skill_id, "reverted_at": now}),
        )?);
    }

    snapshot.reverted_at = Some(now);
    let snap_val = serde_json::to_value(&snapshot)
        .map_err(|e| EngineError::new("ENCODE_ERROR", e.to_string()))?;
    entity_writes.push(build_entity_write(
        &target_vault,
        &target_acct,
        ENTITY_SNAPSHOT,
        snapshot_id,
        false,
        &snap_val,
    )?);

    if let Ok(Some(mut prop)) = load_proposal(vault, account_id, &snapshot.proposal_id) {
        if let Some(&prop_rev) = ent_revs.get(&(ENTITY_PROPOSAL.to_owned(), prop.proposal_id.clone()))
            && prop_rev > 0
        {
            expected_entity_revisions.push((
                target_acct.clone(),
                ENTITY_PROPOSAL.to_owned(),
                prop.proposal_id.clone(),
                prop_rev,
            ));
        }
        prop.status = "reverted".to_owned();
        prop.updated_at = now;
        let prop_val = serde_json::to_value(&prop)
            .map_err(|e| EngineError::new("ENCODE_ERROR", e.to_string()))?;
        entity_writes.push(build_entity_write(
            &target_vault,
            &target_acct,
            ENTITY_PROPOSAL,
            &prop.proposal_id,
            false,
            &prop_val,
        )?);
    }

    target_vault
        .with_store(|store| {
            store.commit_governance_batch(
                &expected_revisions,
                &expected_entity_revisions,
                &memory_writes,
                &entity_writes,
            )
        })
        .map_err(map_vault_commit_error)?;

    let mirror_refs: Vec<(&str, Value)> = mirror_ops.iter().map(|(op, v)| (*op, v.clone())).collect();
    mirror_cloud_outbox_best_effort(vault, server, account_id, device_id, &mirror_refs);

    Ok(json!({
        "reverted": true,
        "snapshot": snapshot,
    }))
}
