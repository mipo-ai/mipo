//! Comprehensive Sync, Security Attack, Local-First/Cloud-Fallback, and
//! Real Two-Device + Third-Device End-to-End Consistency Test Suite.
//!
//! Spawns a real compiled `mipo-account-server` binary on a local ephemeral
//! port backed by an isolated temp SQLite database and drives three independent
//! SQLCipher `Vault` instances through full bidirectional MSP v1 sync.

use crate::sync::{
    SCHEMA_VERSION, SyncContext, WireEvent, ensure_device_keys, files, local_mcp, local_ops,
    payload_hash_hex, sign_event, sync_once_with_context, verify_pulled_event,
};
use crate::vault::crypto::SymmetricKey;
use crate::vault::files::open_vault_file_to_writer;
use crate::vault::keys::KeySource;
use crate::vault::{SharedVault, Vault};
use serde_json::{Value, json};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tempfile::tempdir;

fn make_vault(path: PathBuf, master: SymmetricKey) -> SharedVault {
    let vault: SharedVault = Arc::new(Vault::new(path, KeySource::Ephemeral { key: master }));
    vault.unlock().unwrap();
    vault
        .with_store(|s| s.meta_set("sync.enabled", "1"))
        .unwrap();
    vault
}

struct ChildGuard(Child);
impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn backend_binary_path() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let debug = manifest.join("../../backend/target/debug/mipo-account-server");
    if debug.is_file() {
        return debug;
    }
    let release = manifest.join("../../backend/target/release/mipo-account-server");
    if release.is_file() {
        return release;
    }
    debug
}

fn try_spawn_real_backend(data_dir: &std::path::Path) -> Option<(ChildGuard, String, reqwest::blocking::Client)> {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let bin = backend_binary_path();
    if !bin.is_file() {
        // Standalone `frontend-qt`-only packaging archive (no sibling `backend/` workspace).
        if !manifest.join("../../backend/Cargo.toml").is_file() {
            eprintln!("skipping live-backend E2E test in standalone frontend-qt packaging archive");
            return None;
        }
        panic!(
            "real backend binary not found at {}; run `cd backend && cargo build --bin mipo-account-server` first",
            bin.display()
        );
    }
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);

    let child = Command::new(&bin)
        .env("MIPO_SERVER_HOST", "127.0.0.1")
        .env("MIPO_SERVER_PORT", port.to_string())
        .env("MIPO_SERVER_DATA_DIR", data_dir)
        .env("MIPO_SERVER_OPEN_REGISTRATION", "1")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn mipo-account-server");
    let guard = ChildGuard(child);
    let base = format!("http://127.0.0.1:{port}");
    let http = reqwest::blocking::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap();

    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if let Ok(resp) = http.get(format!("{base}/healthz")).send()
            && resp.status().is_success()
        {
            return Some((guard, base, http));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("mipo-account-server did not become healthy on {base}");
}

fn sign_in_session(http: &reqwest::blocking::Client, server: &str, password: &str, device_name: &str) -> (String, String) {
    let resp: Value = http
        .post(format!("{server}/v1/auth/sign-in"))
        .json(&json!({
            "email": "2422536461@qq.com",
            "password": password,
            "device_name": device_name,
        }))
        .send()
        .expect("sign-in request")
        .json()
        .expect("sign-in json");
    let token = resp["token"]
        .as_str()
        .unwrap_or_else(|| panic!("sign-in failed: {resp}"))
        .to_owned();
    let account_id = resp["user"]["id"]
        .as_i64()
        .unwrap_or(1)
        .to_string();
    (token, account_id)
}

#[test]
fn local_first_memory_prefers_local_when_unlocked_and_falls_back_when_locked() {
    let dir = tempdir().unwrap();
    let master = SymmetricKey::random().unwrap();
    let vault: SharedVault = Arc::new(Vault::new(
        dir.path().join("vault.db"),
        KeySource::Ephemeral { key: master },
    ));

    // Locked vault -> returns Ok(None) so caller falls back to cloud.
    let res = local_mcp::execute_local_memory_tool(
        &vault, "https://mipo.test", "acct-1", "dev-1", "codex", "memory.list", &json!({}), false,
    )
    .unwrap();
    assert!(res.is_none());

    // Unlocked but sync not enabled -> STILL returns Ok(None) (opt-in required).
    vault.unlock().unwrap();
    let res = local_mcp::execute_local_memory_tool(
        &vault, "https://mipo.test", "acct-1", "dev-1", "codex", "memory.list", &json!({}), false,
    )
    .unwrap();
    assert!(res.is_none());

    // Enable local memory -> writes & reads execute locally with source="local".
    vault.with_store(|s| s.meta_set("sync.enabled", "1")).unwrap();
    let saved = local_mcp::execute_local_memory_tool(
        &vault,
        "https://mipo.test",
        "acct-1",
        "dev-1",
        "codex",
        "memory.save",
        &json!({
            "id": "rec-local-1",
            "title": "Local first rule",
            "body": "When local MIPO client is open and unlocked, prefer local encrypted vault first.",
            "project": "mipo",
        }),
        false,
    )
    .unwrap()
    .unwrap();
    assert_eq!(saved["source"], "local");
    assert_eq!(saved["queued"], true);

    let listed = local_mcp::execute_local_memory_tool(
        &vault, "https://mipo.test", "acct-1", "dev-1", "codex", "memory.list", &json!({"project": "mipo"}), false,
    )
    .unwrap()
    .unwrap();
    assert_eq!(listed["source"], "local");
    assert_eq!(listed["total"], 1);

    let found = local_mcp::execute_local_memory_tool(
        &vault, "https://mipo.test", "acct-1", "dev-1", "codex", "memory.search", &json!({"query": "SQLCipher", "limit": 5}), false,
    )
    .unwrap()
    .unwrap();
    assert_eq!(found["source"], "local");

    let got = local_mcp::execute_local_memory_tool(
        &vault, "https://mipo.test", "acct-1", "dev-1", "codex", "memory.get", &json!({"id": "rec-local-1"}), false,
    )
    .unwrap()
    .unwrap();
    assert_eq!(got["record"]["title"], "Local first rule");

    // Lock vault -> immediately falls back to cloud again!
    vault.lock().unwrap();
    let fallback = local_mcp::execute_local_memory_tool(
        &vault, "https://mipo.test", "acct-1", "dev-1", "codex", "memory.list", &json!({}), false,
    )
    .unwrap();
    assert!(fallback.is_none());
}

#[test]
fn inbound_pull_rejects_forged_signature_tampered_payload_and_key_substitution() {
    let dir_a = tempdir().unwrap();
    let dir_b = tempdir().unwrap();
    let vault_a = make_vault(dir_a.path().join("a.db"), SymmetricKey::random().unwrap());
    let vault_b = make_vault(dir_b.path().join("b.db"), SymmetricKey::random().unwrap());

    let (pub_a, sign_a) = ensure_device_keys(&vault_a).unwrap();
    let mut payload = json!({"content": "authentic note", "account_id": "acct-1", "device_id": "dev-a"});
    payload.sort_all_objects();
    let canonical = payload.to_string();
    let hash = payload_hash_hex(&canonical);
    let envelope = json!({
        "event_id": "ev-verify-1",
        "entity_type": "memory",
        "entity_id": "rec-1",
        "operation": "create",
        "base_revision": null,
        "local_revision": 1,
        "device_seq": 1,
        "schema_version": SCHEMA_VERSION,
        "payload_hash": hash,
    });
    let sig = sign_event(&sign_a, "dev-a", &envelope);
    let valid = WireEvent {
        server_seq: 1,
        event_id: "ev-verify-1".into(),
        device_id: "dev-a".into(),
        entity_type: "memory".into(),
        entity_id: "rec-1".into(),
        operation: "create".into(),
        base_revision: None,
        local_revision: 1,
        device_seq: 1,
        schema_version: 1,
        object_revision: Some(1),
        payload: canonical.clone(),
        payload_hash: Some(hash.clone()),
        signature: Some(sig.clone()),
        signature_version: Some(2),
        device_public_key: Some(pub_a.clone()),
    };

    // Valid event verifies and pins dev-a's public key in vault_b.
    verify_pulled_event(&vault_b, "acct-1", &valid).unwrap();

    // Wrong signature version rejected.
    let mut bad_ver = WireEvent { signature_version: Some(1), ..valid };
    assert_eq!(verify_pulled_event(&vault_b, "acct-1", &bad_ver).unwrap_err().code, "SYNC_SIGNATURE_VERSION");
    bad_ver.signature_version = Some(2);

    // Tampered payload rejected before signature check.
    bad_ver.payload = r#"{"account_id":"acct-1","content":"tampered!","device_id":"dev-a"}"#.into();
    assert_eq!(verify_pulled_event(&vault_b, "acct-1", &bad_ver).unwrap_err().code, "SYNC_PAYLOAD_HASH_MISMATCH");
    bad_ver.payload = canonical;

    // Forged signature rejected.
    bad_ver.signature = Some(format!("{}ff", &sig[..sig.len() - 2]));
    assert_eq!(verify_pulled_event(&vault_b, "acct-1", &bad_ver).unwrap_err().code, "SYNC_SIGNATURE_INVALID");
    bad_ver.signature = Some(sig);

    // Key substitution attack for already-pinned dev-a rejected!
    let (pub_other, _) = ensure_device_keys(&vault_b).unwrap();
    bad_ver.device_public_key = Some(pub_other);
    assert_eq!(verify_pulled_event(&vault_b, "acct-1", &bad_ver).unwrap_err().code, "SYNC_DEVICE_KEY_MISMATCH");
}

#[test]
fn two_device_real_server_bidirectional_sync_conflict_merge_files_snapshot_and_revoke_e2e() {
    let server_dir = tempdir().unwrap();
    let Some((_guard, server_url, http)) = try_spawn_real_backend(server_dir.path()) else {
        return;
    };
    let password = std::fs::read_to_string(server_dir.path().join("initial-admin-password.txt"))
        .expect("initial admin password")
        .trim()
        .to_owned();

    let (token_a, acct_id) = sign_in_session(&http, &server_url, &password, "MacBook Pro A");
    let (token_b, _) = sign_in_session(&http, &server_url, &password, "Workstation B");
    let (token_c, _) = sign_in_session(&http, &server_url, &password, "Fresh Laptop C");

    let dir_a = tempdir().unwrap();
    let dir_b = tempdir().unwrap();
    let dir_c = tempdir().unwrap();
    let master_a = SymmetricKey::random().unwrap();
    let master_b = SymmetricKey::random().unwrap();
    let master_c = SymmetricKey::random().unwrap();

    let vault_a = make_vault(dir_a.path().join("vault.db"), master_a.clone());
    let vault_b = make_vault(dir_b.path().join("vault.db"), master_b);
    let vault_c = make_vault(dir_c.path().join("vault.db"), master_c);

    let ctx_a = SyncContext {
        http: http.clone(),
        server: server_url.clone(),
        session_token: token_a,
        account_id: acct_id.clone(),
        device_id: "e2e-device-a".into(),
        device_name: "MacBook Pro A".into(),
    };
    let ctx_b = SyncContext {
        http: http.clone(),
        server: server_url.clone(),
        session_token: token_b,
        account_id: acct_id.clone(),
        device_id: "e2e-device-b".into(),
        device_name: "Workstation B".into(),
    };
    let ctx_c = SyncContext {
        http: http.clone(),
        server: server_url.clone(),
        session_token: token_c,
        account_id: acct_id.clone(),
        device_id: "e2e-device-c".into(),
        device_name: "Fresh Laptop C".into(),
    };

    // 1. Device A creates memory locally -> pushes -> Device B pulls & verifies A's Ed25519 signature.
    let saved = local_mcp::execute_local_memory_tool(
        &vault_a,
        &ctx_a.server,
        &acct_id,
        &ctx_a.device_id,
        "codex",
        "memory.save",
        &json!({
            "id": "mem-e2e-001",
            "kind": "fact",
            "project": "mipo-sync",
            "title": "Use SQLCipher for all local MIPO storage",
            "body": "Device A initial verified memory body about SQLCipher encryption and MSP v1 sync.",
        }),
        false,
    )
    .unwrap()
    .unwrap();
    assert_eq!(saved["source"], "local");

    let s1 = sync_once_with_context(&vault_a, &ctx_a).unwrap();
    assert_eq!(s1["pushed"], 1, "{s1}");
    let s2 = sync_once_with_context(&vault_b, &ctx_b).unwrap();
    assert_eq!(s2["pulled"], 1, "{s2}");

    let rec_b = local_ops::local_memory_get(&vault_b, &acct_id, "mem-e2e-001").unwrap().unwrap();
    assert_eq!(
        rec_b["body"],
        "Device A initial verified memory body about SQLCipher encryption and MSP v1 sync."
    );
    assert_eq!(rec_b["revision"], 1);

    // 2. Device B updates -> pushes -> Device A pulls -> converges to rev 2.
    local_mcp::execute_local_memory_tool(
        &vault_b,
        &ctx_b.server,
        &acct_id,
        &ctx_b.device_id,
        "claude-code",
        "memory.update",
        &json!({
            "id": "mem-e2e-001",
            "body": "Device B updated memory body with XChaCha20-Poly1305 field encryption.",
        }),
        false,
    )
    .unwrap()
    .unwrap();
    assert_eq!(sync_once_with_context(&vault_b, &ctx_b).unwrap()["pushed"], 1);
    sync_once_with_context(&vault_a, &ctx_a).unwrap();
    let rec_a = local_ops::local_memory_get(&vault_a, &acct_id, "mem-e2e-001").unwrap().unwrap();
    assert_eq!(
        rec_a["body"],
        "Device B updated memory body with XChaCha20-Poly1305 field encryption."
    );
    assert_eq!(rec_a["revision"], 2);

    // 3. Offline concurrent edits -> server records REVISION_CONFLICT (no silent overwrite) -> semantic merge -> converge!
    let ev_a_offline = local_mcp::execute_local_memory_tool(
        &vault_a,
        &ctx_a.server,
        &acct_id,
        &ctx_a.device_id,
        "codex",
        "memory.update",
        &json!({
            "id": "mem-e2e-001",
            "body": "Device A offline edit adding Keychain + Argon2id fallback details.",
        }),
        false,
    )
    .unwrap()
    .unwrap();
    let ev_b_offline = local_mcp::execute_local_memory_tool(
        &vault_b,
        &ctx_b.server,
        &acct_id,
        &ctx_b.device_id,
        "claude-code",
        "memory.update",
        &json!({
            "id": "mem-e2e-001",
            "body": "Device B offline edit adding Ed25519 device request signing details.",
        }),
        false,
    )
    .unwrap()
    .unwrap();
    let b_event_id = ev_b_offline["event_id"].as_str().unwrap().to_owned();
    let a_event_id = ev_a_offline["event_id"].as_str().unwrap().to_owned();

    // B reconnects first -> commits rev 3.
    assert_eq!(sync_once_with_context(&vault_b, &ctx_b).unwrap()["pushed"], 1);
    // A reconnects -> pulls B's rev 3, then A's push is preserved as a conflict (NOT overwritten)!
    let a_sync = sync_once_with_context(&vault_a, &ctx_a).unwrap();
    assert_eq!(a_sync["conflicts"], 1, "{a_sync}");

    let open_conflicts = local_ops::list_local_conflicts_decrypted(&vault_a).unwrap();
    assert_eq!(open_conflicts.len(), 1);
    let conflict_id = open_conflicts[0]["conflict_id"].as_str().unwrap().to_owned();

    // A resolves the conflict semantically via a merge event referencing BOTH parent events.
    let merged_record = json!({
        "id": "mem-e2e-001",
        "kind": "fact",
        "project": "mipo-sync",
        "title": "Use SQLCipher for all local MIPO storage",
        "body": "Merged: Keychain + Argon2id fallback AND Ed25519 device request signing.",
        "source_agent": "codex",
    });
    let resolved = local_ops::resolve_conflict_with_merge(
        &vault_a,
        &ctx_a,
        &conflict_id,
        "mem-e2e-001",
        &merged_record,
        &b_event_id,
        &a_event_id,
    )
    .unwrap();
    assert_eq!(resolved["resolved"], true);
    assert!(local_ops::list_local_conflicts_decrypted(&vault_a).unwrap().is_empty());

    // B pulls the merge event -> BOTH A and B hold identical merged memory & revision!
    sync_once_with_context(&vault_b, &ctx_b).unwrap();
    let final_a = local_ops::local_memory_get(&vault_a, &acct_id, "mem-e2e-001").unwrap().unwrap();
    let final_b = local_ops::local_memory_get(&vault_b, &acct_id, "mem-e2e-001").unwrap().unwrap();
    assert_eq!(final_a["body"], final_b["body"]);
    assert_eq!(
        final_b["body"],
        "Merged: Keychain + Argon2id fallback AND Ed25519 device request signing."
    );
    assert_eq!(final_a["revision"], final_b["revision"]);

    // 4. Delete & Restore propagation across devices.
    local_mcp::execute_local_memory_tool(
        &vault_a, &ctx_a.server, &acct_id, &ctx_a.device_id, "codex", "memory.delete",
        &json!({"id": "mem-e2e-001"}), false,
    )
    .unwrap()
    .unwrap();
    sync_once_with_context(&vault_a, &ctx_a).unwrap();
    sync_once_with_context(&vault_b, &ctx_b).unwrap();
    assert_eq!(local_ops::local_memory_get(&vault_b, &acct_id, "mem-e2e-001").unwrap().unwrap()["deleted"], true);

    local_mcp::execute_local_memory_tool(
        &vault_a, &ctx_a.server, &acct_id, &ctx_a.device_id, "codex", "center.restore",
        &json!({"id": "mem-e2e-001"}), false,
    )
    .unwrap()
    .unwrap();
    sync_once_with_context(&vault_a, &ctx_a).unwrap();
    sync_once_with_context(&vault_b, &ctx_b).unwrap();
    assert_eq!(local_ops::local_memory_get(&vault_b, &acct_id, "mem-e2e-001").unwrap().unwrap()["deleted"], false);

    // 5. Multi-category entity sync + local-only secret guard + local_only policy.
    assert!(
        local_ops::local_entity_write(
            &vault_a, &ctx_a.server, &acct_id, &ctx_a.device_id, "agent_config", "bad-cfg", "create",
            &json!({"api_key": "sk-never-sync-this"})
        )
        .is_err()
    );
    local_ops::local_entity_write(
        &vault_a, &ctx_a.server, &acct_id, &ctx_a.device_id, "skills", "skill-e2e-1", "create",
        &json!({"name": "skill-e2e-1", "body": "Cross-device encrypted skill"}),
    )
    .unwrap();
    local_ops::set_policy(&vault_a, Some(&ctx_a), "app_preferences", "local_only").unwrap();
    let local_pref = local_ops::local_entity_write(
        &vault_a, &ctx_a.server, &acct_id, &ctx_a.device_id, "app_preferences", "pref-local", "create",
        &json!({"theme": "obsidian"}),
    )
    .unwrap();
    assert_eq!(local_pref["queued"], false);

    sync_once_with_context(&vault_a, &ctx_a).unwrap();
    sync_once_with_context(&vault_b, &ctx_b).unwrap();
    assert!(
        vault_b
            .with_store(|s| s.sealed_entity(&acct_id, "skills", "skill-e2e-1"))
            .unwrap()
            .is_some()
    );
    assert!(
        vault_b
            .with_store(|s| s.sealed_entity(&acct_id, "app_preferences", "pref-local"))
            .unwrap()
            .is_none()
    );

    // 6. Crash / restart recovery on Device A (drop & reopen SQLCipher vault from disk).
    let seq_before = vault_a.with_store(|s| s.cursor_get("last_acked_server_seq")).unwrap();
    vault_a.lock().unwrap();
    drop(vault_a);
    let vault_a = make_vault(dir_a.path().join("vault.db"), master_a);
    assert_eq!(vault_a.with_store(|s| s.cursor_get("last_acked_server_seq")).unwrap(), seq_before);
    assert_eq!(
        local_ops::local_memory_get(&vault_a, &acct_id, "mem-e2e-001").unwrap().unwrap()["body"],
        "Merged: Keychain + Argon2id fallback AND Ed25519 device request signing."
    );

    // 7. Resumable chunked file sync across two devices (pause after chunk 0 -> resume -> B downloads into encrypted vault).
    let file_data: Vec<u8> = (0..(160 * 1024)).map(|i| ((i * 29 + 11) % 251) as u8).collect();
    let src_file = dir_a.path().join("attachment.bin");
    std::fs::write(&src_file, &file_data).unwrap();
    let paused = files::upload_file(
        &vault_a, &ctx_a, "doc_e2e_1", "attachment.bin", "application/octet-stream",
        &src_file, Some(64 * 1024), Some(1),
    )
    .unwrap();
    assert_eq!(paused["paused"], true);
    assert_eq!(paused["uploaded_chunks"], json!([0]));

    let completed = files::upload_file(
        &vault_a, &ctx_a, "doc_e2e_1", "attachment.bin", "application/octet-stream",
        &src_file, Some(64 * 1024), None,
    )
    .unwrap();
    assert_eq!(completed["completed"], true);

    let dl = files::download_file_to_vault(&vault_b, &ctx_b, "doc_e2e_1").unwrap();
    assert_eq!(dl["size_bytes"], file_data.len());
    let mut b_plain = Vec::new();
    open_vault_file_to_writer(
        &vault_b.files_dir(),
        &vault_b.file_key().unwrap(),
        &acct_id,
        "doc_e2e_1",
        1,
        &mut b_plain,
    )
    .unwrap();
    assert_eq!(b_plain, file_data);
    files::delete_remote_file(&vault_b, &ctx_b, "doc_e2e_1").unwrap();
    files::restore_remote_file(&vault_b, &ctx_b, "doc_e2e_1").unwrap();

    // 8. Brand-new Device C recovers full state via paginated snapshot restore!
    let snap = local_ops::restore_from_snapshot(&vault_c, &ctx_c).unwrap();
    assert_eq!(snap["restored"], true);
    assert!(snap["objects"].as_u64().unwrap() >= 2);
    let rec_c = local_ops::local_memory_get(&vault_c, &acct_id, "mem-e2e-001").unwrap().unwrap();
    assert_eq!(rec_c["body"], final_b["body"]);
    assert!(
        vault_c
            .with_store(|s| s.sealed_entity(&acct_id, "skills", "skill-e2e-1"))
            .unwrap()
            .is_some()
    );

    // 9. Device revocation & audit history: B revokes A -> A rejected, B keeps syncing!
    let devs = local_ops::list_devices(&ctx_b).unwrap();
    let dev_a_row = devs["devices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["device_id"] == "e2e-device-a")
        .unwrap()["id"]
        .as_i64()
        .unwrap();
    let hist = local_ops::device_history(&ctx_b, dev_a_row).unwrap();
    assert_eq!(hist["device"]["device_id"], "e2e-device-a");
    local_ops::revoke_device(&ctx_b, dev_a_row).unwrap();
    assert!(
        sync_once_with_context(&vault_a, &ctx_a).is_err(),
        "revoked device A must be rejected"
    );
    sync_once_with_context(&vault_b, &ctx_b).unwrap();
}

#[test]
fn local_reads_stay_local_and_dual_write_converges_with_exact_parity() {
    let server_dir = tempdir().unwrap();
    let Some((_guard, server_url, http)) = try_spawn_real_backend(server_dir.path()) else {
        return;
    };
    let password = std::fs::read_to_string(server_dir.path().join("initial-admin-password.txt"))
        .expect("initial admin password")
        .trim()
        .to_owned();
    let (token, acct_id) = sign_in_session(&http, &server_url, &password, "Parity Mac");

    let dir = tempdir().unwrap();
    let vault = make_vault(dir.path().join("vault.db"), SymmetricKey::random().unwrap());
    let ctx = SyncContext {
        http: http.clone(),
        server: server_url,
        session_token: token,
        account_id: acct_id.clone(),
        device_id: "parity-device-a".to_owned(),
        device_name: "Parity Mac".to_owned(),
    };

    // 1. Dual-write local-first create: commits to SQLCipher immediately and queues async upload.
    let saved = local_mcp::execute_local_memory_tool(
        &vault,
        &ctx.server,
        &acct_id,
        &ctx.device_id,
        "codex",
        "memory.save",
        &json!({
            "kind": "fact",
            "project": "mipo",
            "title": "Dual-write parity rule",
            "summary": "Writes go local synchronously and online asynchronously.",
            "body": "Every memory write saves into encrypted local SQLCipher immediately and pushes asynchronously to the online server so local and online stay identical."
        }),
        false,
    )
    .unwrap()
    .unwrap();
    assert_eq!(saved["source"], "local");
    assert_eq!(saved["queued"], true);
    let rec_id = saved["record"]["id"].as_str().unwrap().to_owned();

    // 2. Desktop reads stay 100% local (never query online).
    let overview = local_mcp::execute_local_memory_tool(
        &vault, &ctx.server, &acct_id, &ctx.device_id, "mipo", "center.overview", &json!({}), false,
    )
    .unwrap()
    .unwrap();
    assert_eq!(overview["source"], "local");
    assert_eq!(overview["projects"][0]["project"], "mipo");
    assert_eq!(overview["projects"][0]["total"], 1);

    let now = crate::vault::store::now_ms();
    let day = local_mcp::execute_local_memory_tool(
        &vault, &ctx.server, &acct_id, &ctx.device_id, "mipo", "center.day",
        &json!({"from": now - 60_000, "to": now + 60_000}), false,
    )
    .unwrap()
    .unwrap();
    assert_eq!(day["source"], "local");
    assert_eq!(day["records"].as_array().unwrap().len(), 1);

    let active_days = local_mcp::execute_local_memory_tool(
        &vault, &ctx.server, &acct_id, &ctx.device_id, "mipo", "center.active_days",
        &json!({"from": now - 86_400_000, "to": now + 86_400_000, "offset_minutes": 480}), false,
    )
    .unwrap()
    .unwrap();
    assert_eq!(active_days["source"], "local");
    assert!(!active_days["days"].as_array().unwrap().is_empty());

    // 3. Async push to online server + cryptographic SHA-256 parity check guarantees local == online!
    let synced = sync_once_with_context(&vault, &ctx).unwrap();
    assert_eq!(synced["pushed"], 1);
    let parity = local_ops::check_and_reconcile_parity(&vault, &ctx).unwrap();
    assert_eq!(parity["inSync"], true, "{parity}");
    assert_eq!(parity["localCount"], 1);
    assert_eq!(parity["remoteCount"], 1);
    assert_eq!(parity["localFingerprint"], parity["remoteFingerprint"]);

    // 4. Local delete -> local trash shows it locally -> async push -> online == local (0 active).
    let del = local_mcp::execute_local_memory_tool(
        &vault, &ctx.server, &acct_id, &ctx.device_id, "mipo", "memory.delete",
        &json!({"id": rec_id}), false,
    )
    .unwrap()
    .unwrap();
    assert_eq!(del["source"], "local");
    let trash = local_mcp::execute_local_memory_tool(
        &vault, &ctx.server, &acct_id, &ctx.device_id, "mipo", "center.trash", &json!({}), false,
    )
    .unwrap()
    .unwrap();
    assert_eq!(trash["source"], "local");
    assert_eq!(trash["total"], 1);

    sync_once_with_context(&vault, &ctx).unwrap();
    let parity_after_del = local_ops::check_and_reconcile_parity(&vault, &ctx).unwrap();
    assert_eq!(parity_after_del["inSync"], true, "{parity_after_del}");
    assert_eq!(parity_after_del["localCount"], 0);
    assert_eq!(parity_after_del["remoteCount"], 0);
    assert_eq!(parity_after_del["localFingerprint"], parity_after_del["remoteFingerprint"]);
}

#[test]
fn bandwidth_pacer_is_unthrottled_by_default_and_supports_opt_in_rate() {
    // Default pacer imposes zero artificial delay even on large bulk pages.
    let mut default_pacer = crate::sync::BandwidthPacer::new();
    assert_eq!(default_pacer.record_and_delay_ms(128 * 1024, true), 0);
    assert_eq!(default_pacer.record_and_delay_ms(512 * 1024, true), 0);

    let mut pacer = crate::sync::BandwidthPacer::with_rate(16 * 1024);
    // Small burst (<= 16 KiB) always runs at 0ms delay.
    assert_eq!(pacer.record_and_delay_ms(4 * 1024, true), 0);
    assert_eq!(pacer.record_and_delay_ms(8 * 1024, true), 0);
    // Once past 16 KiB allowance with more pages following, pace smoothly at 16 KiB/s.
    let delay = pacer.record_and_delay_ms(16 * 1024, true);
    assert_eq!(delay, 1_000, "16 KiB at 16 KiB/s should sleep 1000ms");
    // Final page (more_following == false) never sleeps.
    assert_eq!(pacer.record_and_delay_ms(16 * 1024, false), 0);
    // Very large single page delay is bounded to MAX_PACE_DELAY_MS (2500ms).
    let capped = pacer.record_and_delay_ms(128 * 1024, true);
    assert_eq!(capped, 2_500);
}

#[test]
fn silent_low_bandwidth_parity_fast_path_and_targeted_delta_repair() {
    let server_dir = tempdir().unwrap();
    let Some((_guard, server_url, http)) = try_spawn_real_backend(server_dir.path()) else {
        return;
    };
    let password = std::fs::read_to_string(server_dir.path().join("initial-admin-password.txt"))
        .expect("initial admin password")
        .trim()
        .to_owned();
    let (token_a, acct_id) = sign_in_session(&http, &server_url, &password, "LowBW Device A");
    let (token_b, _) = sign_in_session(&http, &server_url, &password, "LowBW Device B");

    let dir_a = tempdir().unwrap();
    let dir_b = tempdir().unwrap();
    let vault_a = make_vault(dir_a.path().join("vault.db"), SymmetricKey::random().unwrap());
    let vault_b = make_vault(dir_b.path().join("vault.db"), SymmetricKey::random().unwrap());
    let ctx_a = SyncContext {
        http: http.clone(),
        server: server_url.clone(),
        session_token: token_a,
        account_id: acct_id.clone(),
        device_id: "lowbw-dev-a".to_owned(),
        device_name: "LowBW Device A".to_owned(),
    };
    let ctx_b = SyncContext {
        http: http.clone(),
        server: server_url,
        session_token: token_b,
        account_id: acct_id.clone(),
        device_id: "lowbw-dev-b".to_owned(),
        device_name: "LowBW Device B".to_owned(),
    };

    // 1. Seed 25 genuinely distinct memories on Device A and push (exercises small PUSH_BATCH=20 pacing).
    let topics = [
        ("rust-lifetimes", "Borrow checker lifetime elision rules", "Explicit lifetime annotations clarify references across struct boundaries in Rust."),
        ("sqlcipher-kdf", "SQLCipher PBKDF2 page encryption setup", "Configure PRAGMA key with 256-bit hex material and verify cipher_version on every open."),
        ("nginx-gzip", "Nginx reverse proxy gzip compression", "Enable gzip_types application/json and gzip_comp_level 5 to shrink API traffic on narrow uplinks."),
        ("ed25519-verify", "Ed25519 signature pinning per device", "Pin each enrolled device public key in SQLCipher to stop key substitution attacks."),
        ("qt-frameless", "Qt macOS rounded zoomed window corners", "Keep frameless window corner radius intact when zooming on macOS Sequoia displays."),
        ("docker-compose", "Docker compose selective server deploy", "Rebuild only server and nginx containers without touching release mirror artifacts."),
        ("http-range", "Resumable HTTP Range installer downloads", "Persist partial bytes and verify full SHA-256 digest before staging desktop upgrades."),
        ("argon2id-wrap", "Argon2id recovery passphrase key wrapping", "Wrap vault master keys using random 16-byte salts and AES-256-GCM authenticated metadata."),
        ("mcp-relay", "WebSocket MCP device relay routing", "Prefer local unlocked MIPO SQLCipher over cloud fallback whenever the desktop host is reachable."),
        ("condvar-wake", "Zero-latency Condvar sync thread wakeups", "Signal the background sync worker immediately on local mutations instead of tight polling loops."),
        ("xchacha-aad", "XChaCha20-Poly1305 record context binding", "Bind account, device, entity type, and record identifier inside AAD to block cross-row swaps."),
        ("stream-be32", "STREAM BE32 chunked file encryption", "Encrypt large attachments in 64 KiB frames with monotonic counters and final-chunk authentication."),
        ("sqlite-wal", "SQLite WAL checkpoint before vault lock", "Run wal_checkpoint TRUNCATE prior to closing SQLCipher handles so zero plaintext lingers."),
        ("github-skills", "Live GitHub repository skill discovery", "Query GitHub API repositories for SKILL.md definitions alongside curated marketplace items."),
        ("electron-cdp", "Browser subapp blank tab watchdog recovery", "Monitor render-process-gone events and reload unresponsive webviews cleanly without losing URLs."),
        ("cmake-ctest", "CMake Qt headless test execution", "Run ctest with QT_QPA_PLATFORM offscreen to validate QML components in CI environments."),
        ("openapi-utoipa", "Utoipa OpenAPI route registration check", "Ensure every Axum HTTP handler carries a utoipa path macro matching the mounted router."),
        ("rate-limiting", "Nginx limit_rate_after burst allowance", "Permit small 16 KiB interactive packets at wire speed while throttling multi-record bulk streams."),
        ("token-bucket", "Client-side background bandwidth pacer", "Insert bounded inter-page delays after burst budget so 1 Mbps links stay responsive for all users."),
        ("conflict-merge", "Semantic merge conflict parent lineage", "Record both server_event_id and incoming_event_id when resolving concurrent offline edits."),
        ("filevault-check", "Operating system disk encryption detector", "Inspect macOS FileVault, Windows BitLocker, and Linux dm-crypt status without elevated privileges."),
        ("backup-verify", "Encrypted backup archive SHA-256 sidecar", "Emit deterministic checksum files alongside AES-256-CBC archives and verify before restore."),
        ("admin-isolation", "Admin console strict cloud-only boundary", "Keep user management and app visibility controls online without persisting admin tables locally."),
        ("zeroize-memory", "Sensitive key buffer zeroization on drop", "Wrap symmetric keys in Zeroizing containers to clear raw key bytes promptly upon vault lock."),
        ("jitter-backoff", "Post-login randomized parity sync jitter", "Delay initial silent parity checks by 15 to 30 seconds to prevent thundering herds after reconnect."),
    ];
    let mut ids = Vec::new();
    for (proj, title, body) in topics {
        let saved = local_mcp::execute_local_memory_tool(
            &vault_a,
            &ctx_a.server,
            &acct_id,
            &ctx_a.device_id,
            "codex",
            "memory.save",
            &json!({
                "kind": "fact",
                "project": proj,
                "title": title,
                "summary": title,
                "body": body,
            }),
            false,
        )
        .unwrap()
        .unwrap();
        ids.push(saved["record"]["id"].as_str().unwrap().to_owned());
    }
    let s1 = sync_once_with_context(&vault_a, &ctx_a).unwrap();
    assert_eq!(s1["pushed"], 25, "{s1}");

    // 2. Second sync on Device A when already caught up MUST take the ~120-byte fast parity path!
    let fast = sync_once_with_context(&vault_a, &ctx_a).unwrap();
    assert_eq!(fast["fast_path"], true, "{fast}");
    assert_eq!(fast["pulled"], 0, "{fast}");
    assert_eq!(fast["pushed"], 0, "{fast}");
    assert_eq!(fast["parity"]["inSync"], true, "{fast}");
    assert_eq!(fast["parity"]["fastPath"], true, "{fast}");
    assert_eq!(fast["parity"]["localCount"], 25, "{fast}");

    // 3. Device B syncs all 25 records in small paced pages (PULL_LIMIT=20 -> 2 pages).
    let sb = sync_once_with_context(&vault_b, &ctx_b).unwrap();
    assert_eq!(sb["pulled"], 25, "{sb}");
    assert_eq!(sb["parity"]["inSync"], true, "{sb}");

    // 4. Introduce localized drift on Device B without outbox:
    //    - mark 1 valid record locally deleted (missing from local active set)
    //    - inject 1 stale phantom record locally that does not exist on server
    let dropped_id = ids[7].clone();
    let phantom_id = "phantom-stale-record-999".to_owned();
    let mem_key = vault_b.memory_key().unwrap();
    let phantom_meta = json!({
        "id": phantom_id,
        "kind": "fact",
        "project": "mipo-lowbw",
        "title": "Stale phantom record",
        "summary": "Should be pruned locally with 0 download bytes.",
        "body": "Stale phantom body",
    });
    let aad = format!("mipo/vault/v1/memory|account={acct_id}|device=lowbw-dev-b|record={phantom_id}|entity=memory|schema=1|key=1");
    let sealed_content = crate::vault::crypto::seal_random(&mem_key, b"Stale phantom body", aad.as_bytes()).unwrap();
    let sealed_meta = crate::vault::crypto::seal_random(&mem_key, phantom_meta.to_string().as_bytes(), aad.as_bytes()).unwrap();
    vault_b
        .with_store(|store| {
            store.apply_snapshot_objects(
                &acct_id,
                -1,
                &[
                    (dropped_id.clone(), 9, true, None, None, None, None),
                    (phantom_id.clone(), 1, false, Some("mipo".to_owned()), Some(sealed_content), Some(sealed_meta), Some(aad)),
                ],
                &[],
            )
        })
        .unwrap();

    // 5. Targeted 2-phase parity repair MUST fetch ONLY the 1 drifted record and prune ONLY the 1 stale record!
    let repaired = local_ops::check_and_reconcile_parity(&vault_b, &ctx_b).unwrap();
    assert_eq!(repaired["inSync"], true, "{repaired}");
    assert_eq!(repaired["reconciled"], true, "{repaired}");
    assert_eq!(repaired["deltaFetched"], 1, "must download ONLY 1 differing record, not all 25: {repaired}");
    assert_eq!(repaired["deltaPruned"], 1, "must prune ONLY 1 stale local record: {repaired}");
    assert_eq!(repaired["localCount"], 25, "{repaired}");
    assert_eq!(repaired["remoteCount"], 25, "{repaired}");
    assert_eq!(repaired["localFingerprint"], repaired["remoteFingerprint"]);
    assert_eq!(
        local_ops::local_memory_get(&vault_b, &acct_id, &dropped_id).unwrap().unwrap()["deleted"],
        false
    );
    assert_eq!(
        local_ops::local_memory_get(&vault_b, &acct_id, &phantom_id).unwrap().unwrap()["deleted"],
        true
    );
    assert!(
        !local_ops::local_memory_list(&vault_b, &acct_id, false)
            .unwrap()
            .iter()
            .any(|r| r["id"] == phantom_id)
    );
}
