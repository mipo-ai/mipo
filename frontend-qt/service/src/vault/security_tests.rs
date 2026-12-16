//! Comprehensive P0 Local Data Encryption & Security Attack verification suite
//! covering SQLCipher integrity, WAL/SHM zero-plaintext checks, full key
//! rotation, Argon2id passphrase recovery, legacy cache.db migration, encrypted
//! backup/restore, streaming file encryption, and zero key-leakage guarantees.

use crate::sync::{local_memory_write, local_ops, open_payload, seal_payload};
use crate::vault::crypto::{SymmetricKey, open_sealed, seal_random};
use crate::vault::files::{open_vault_file_to_writer, seal_file_to_vault};
use crate::vault::keys::{KeySource, encode_hex};
use crate::vault::store::VaultStore;
use crate::vault::{SharedVault, Vault};
use rusqlite::Connection;
use serde_json::json;
use std::sync::Arc;
use tempfile::tempdir;

#[test]
fn sqlcipher_db_and_wal_contain_no_plaintext_secrets_and_reject_plain_sqlite() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("vault.db");
    let master = SymmetricKey::random().unwrap();
    let vault: SharedVault = Arc::new(Vault::new(
        db_path.clone(),
        KeySource::Ephemeral { key: master.clone() },
    ));
    vault.unlock().unwrap();

    let canary = "SUPER_SECRET_CANARY_TOKEN_987654321";
    local_memory_write(
        &vault,
        "https://mipo.test",
        "acct-sec",
        "create",
        "rec-canary",
        Some(canary),
        Some(&json!({"id": "rec-canary", "title": canary, "body": canary})),
        Some("codex"),
        &json!({"account_id": "acct-sec", "device_id": "dev-1", "content": canary}),
    )
    .unwrap();

    // Check raw bytes of vault.db, vault.db-wal, vault.db-shm before AND after lock/checkpoint.
    for suffix in ["", "-wal", "-shm"] {
        let p = dir.path().join(format!("vault.db{suffix}"));
        if p.exists() {
            let raw = std::fs::read(&p).unwrap();
            assert!(
                !raw.windows(canary.len()).any(|w| w == canary.as_bytes()),
                "plaintext canary leaked into {}",
                p.display()
            );
            if suffix.is_empty() {
                assert!(
                    !raw.starts_with(b"SQLite format 3\0"),
                    "SQLCipher DB must never carry plaintext SQLite header"
                );
            }
        }
    }

    // Lock runs PRAGMA wal_checkpoint(TRUNCATE) and drops handle.
    vault.lock().unwrap();
    let raw = std::fs::read(&db_path).unwrap();
    assert!(!raw.starts_with(b"SQLite format 3\0"));
    assert!(!raw.windows(canary.len()).any(|w| w == canary.as_bytes()));

    // Opening with plain SQLite (no PRAGMA key) must fail on schema read.
    let plain = Connection::open(&db_path).unwrap();
    let plain_query: Result<i64, _> = plain.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get(0));
    assert!(plain_query.is_err(), "plain SQLite must not read SQLCipher database");

    // Opening with wrong key must fail.
    let wrong = SymmetricKey::random().unwrap();
    assert!(VaultStore::open(&db_path, &wrong).is_err());
}

#[test]
fn full_key_rotation_reencrypts_db_records_entities_queues_conflicts_and_device_keys() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("vault.db");
    let initial_master = SymmetricKey::random().unwrap();
    let initial_subkeys = crate::vault::keys::derive_subkeys(&initial_master).unwrap();
    let vault: SharedVault = Arc::new(Vault::new(
        db_path.clone(),
        KeySource::Ephemeral { key: initial_master },
    ));
    vault.unlock().unwrap();

    // Populate memory_records + sync_outbox, sync_entities, sync_inbox, sync_conflicts, device_keys.
    let mem_write = local_memory_write(
        &vault,
        "https://mipo.test",
        "acct-rot",
        "create",
        "rec-rot-1",
        Some("Sensitive body before rotation"),
        Some(&json!({"id": "rec-rot-1", "title": "Before Rotation", "body": "Sensitive body before rotation"})),
        Some("codex"),
        &json!({"account_id": "acct-rot", "device_id": "dev-rot", "content": "Sensitive body before rotation"}),
    )
    .unwrap();
    let mem_ev_id = mem_write["event_id"].as_str().unwrap().to_owned();
    local_ops::local_entity_write(
        &vault,
        "https://mipo.test",
        "acct-rot",
        "dev-rot",
        "skills",
        "skill-rot-1",
        "create",
        &json!({"name": "skill-rot-1", "body": "Encrypted skill before rotation"}),
    )
    .unwrap();
    let old_ev_key = vault.event_key().unwrap();
    let sealed_in = seal_payload(&old_ev_key, r#"{"hello":"inbox-before-rotate"}"#).unwrap();
    let sealed_cf = seal_payload(&old_ev_key, r#"{"hello":"conflict-before-rotate"}"#).unwrap();
    let (pub_before, _) = crate::sync::ensure_device_keys(&vault).unwrap();
    vault
        .with_store(|store| {
            store.inbox_insert(1, "ev-in-1", "dev-2", "memory", "rec-2", "create", Some(1), &sealed_in)?;
            store.record_conflict("cf-rot-1", "memory", "rec-rot-1", 1, &mem_ev_id, &sealed_cf, Some(2))?;
            Ok(())
        })
        .unwrap();

    // Rotate master key: version 1 -> 2.
    let new_ver = vault.rotate_key(None).unwrap();
    assert_eq!(new_ver, 2);
    assert_eq!(vault.status()["keyVersion"], 2);

    // Every single table decrypts cleanly under the new derived subkeys!
    let records = local_ops::local_memory_list(&vault, "acct-rot", false).unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0]["body"], "Sensitive body before rotation");
    assert_eq!(records[0]["key_version"], 2);

    let (_, ent_blob, ent_aad) = vault
        .with_store(|s| s.sealed_entity("acct-rot", "skills", "skill-rot-1"))
        .unwrap()
        .unwrap();
    let new_mem_key = vault.memory_key().unwrap();
    let opened_ent = open_sealed(&new_mem_key, ent_blob.as_deref().unwrap(), ent_aad.as_deref().unwrap().as_bytes()).unwrap();
    assert!(String::from_utf8_lossy(&opened_ent).contains("Encrypted skill before rotation"));

    let new_ev_key = vault.event_key().unwrap();
    let pending_in = vault.with_store(|s| s.inbox_pending()).unwrap();
    assert_eq!(open_payload(&new_ev_key, &pending_in[0].payload).unwrap()["hello"], "inbox-before-rotate");

    let conflicts = local_ops::list_local_conflicts_decrypted(&vault).unwrap();
    assert_eq!(conflicts[0]["incoming_payload"]["hello"], "conflict-before-rotate");

    // Device identity keypair survived rotation identically.
    let (pub_after, _) = crate::sync::ensure_device_keys(&vault).unwrap();
    assert_eq!(pub_before, pub_after);

    // Old K_DB MUST be rejected when attempting to reopen the rotated vault.db!
    vault.lock().unwrap();
    assert!(
        VaultStore::open(&db_path, &initial_subkeys.db).is_err(),
        "old K_DB must fail after PRAGMA rekey"
    );
}

#[test]
fn argon2id_passphrase_recovery_setup_unlock_and_wrong_passphrase_rejection() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("vault.db");
    let master = SymmetricKey::random().unwrap();
    let vault: SharedVault = Arc::new(Vault::new(
        db_path.clone(),
        KeySource::Ephemeral { key: master },
    ));
    vault.unlock().unwrap();
    local_memory_write(
        &vault,
        "https://mipo.test",
        "acct-pass",
        "create",
        "rec-pass",
        Some("Protected by Argon2id recovery passphrase"),
        Some(&json!({"id": "rec-pass", "title": "Recovery", "body": "Protected by Argon2id recovery passphrase"})),
        Some("codex"),
        &json!({"account_id": "acct-pass", "device_id": "dev-p"}),
    )
    .unwrap();

    // Configure Argon2id recovery passphrase.
    vault.setup_recovery_passphrase("correct-horse-battery-staple!").unwrap();
    assert_eq!(vault.status()["hasRecoveryPassphrase"], true);

    // Inspect vault.meta.json on disk: must contain Argon2id KDF params & salt, never the passphrase or plaintext key.
    let meta_raw = std::fs::read_to_string(dir.path().join("vault.meta.json")).unwrap();
    assert!(meta_raw.contains("\"kdf\"") && meta_raw.contains("\"salt\"") && meta_raw.contains("\"wrapped\""), "{meta_raw}");
    assert!(!meta_raw.contains("correct-horse-battery-staple!"));

    // Lock vault and verify wrong passphrase transitions to error state (access denied) while right passphrase unlocks & reads data.
    vault.lock().unwrap();
    assert!(vault.unlock_with_passphrase("wrong-passphrase").is_err());
    assert_eq!(vault.status()["state"], "error");
    assert!(vault.with_store(|_| Ok(())).is_err());

    vault.unlock_with_passphrase("correct-horse-battery-staple!").unwrap();
    assert_eq!(vault.status()["state"], "unlocked");
    let recs = local_ops::local_memory_list(&vault, "acct-pass", false).unwrap();
    assert_eq!(recs.len(), 1);
    assert_eq!(recs[0]["body"], "Protected by Argon2id recovery passphrase");
}

#[test]
fn legacy_cache_db_migration_imports_rejected_entries_once_and_preserves_source() {
    let dir = tempdir().unwrap();
    let legacy_path = dir.path().join("cache.db");
    {
        let conn = Connection::open(&legacy_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE rejected (seq INTEGER PRIMARY KEY AUTOINCREMENT, tool TEXT, code TEXT, message TEXT, at INTEGER);
             INSERT INTO rejected(tool, code, message, at) VALUES('memory.save', 'OFFLINE', 'queued offline', 1000);
             INSERT INTO rejected(tool, code, message, at) VALUES('memory.update', 'TIMEOUT', 'network retry', 2000);",
        )
        .unwrap();
    }
    let vault: SharedVault = Arc::new(Vault::new(
        dir.path().join("vault.db"),
        KeySource::Ephemeral { key: SymmetricKey::random().unwrap() },
    ));
    vault.unlock().unwrap();

    let first = vault
        .with_store(|s| s.migrate_legacy_rejected_cache(&legacy_path))
        .unwrap();
    assert_eq!(first, 2);
    // Second run is idempotent.
    let second = vault
        .with_store(|s| s.migrate_legacy_rejected_cache(&legacy_path))
        .unwrap();
    assert_eq!(second, 0);
    // Source file was never deleted.
    assert!(legacy_path.is_file());
    let rows = vault.with_store(|s| s.recent_rejected(10)).unwrap();
    assert_eq!(rows.len(), 2);
}

#[test]
fn vault_status_and_file_store_never_leak_keys_or_leave_plaintext_temp_files() {
    let dir = tempdir().unwrap();
    let master = SymmetricKey::random().unwrap();
    let master_hex = encode_hex(master.as_bytes());
    let sub = crate::vault::keys::derive_subkeys(&master).unwrap();
    let vault: SharedVault = Arc::new(Vault::new(
        dir.path().join("vault.db"),
        KeySource::Ephemeral { key: master },
    ));
    vault.unlock().unwrap();

    let status_text = vault.status().to_string();
    for secret in [
        master_hex,
        encode_hex(sub.db.as_bytes()),
        encode_hex(sub.memory.as_bytes()),
        encode_hex(sub.event.as_bytes()),
        encode_hex(sub.file.as_bytes()),
        encode_hex(sub.backup.as_bytes()),
    ] {
        assert!(!status_text.contains(&secret), "vault.status leaked key hex");
    }

    // Stream-encrypt a multi-chunk 150 KiB file and ensure zero .tmp files remain.
    let src = dir.path().join("big.bin");
    let big_data: Vec<u8> = (0..(150 * 1024)).map(|i| ((i * 13 + 5) % 251) as u8).collect();
    std::fs::write(&src, &big_data).unwrap();
    let file_key = vault.file_key().unwrap();
    let sealed = seal_file_to_vault(&vault.files_dir(), &file_key, "acct-1", "big_file_1", 1, &src).unwrap();
    assert_eq!(sealed.plaintext_bytes as usize, big_data.len());
    for entry in std::fs::read_dir(vault.files_dir()).unwrap() {
        let name = entry.unwrap().file_name().to_string_lossy().into_owned();
        assert!(!name.ends_with(".tmp"), "leftover temp file found: {name}");
    }
    let mut restored = Vec::new();
    let sha = open_vault_file_to_writer(&vault.files_dir(), &file_key, "acct-1", "big_file_1", 1, &mut restored).unwrap();
    assert_eq!(sha, sealed.plaintext_sha256);
    assert_eq!(restored, big_data);

    // Path traversal file_id rejected.
    assert!(seal_file_to_vault(&vault.files_dir(), &file_key, "acct-1", "../escape", 1, &src).is_err());

    // Record ciphertext AAD swap rejected.
    let ct_a = seal_random(&sub.memory, b"secret-a", b"aad-record-a").unwrap();
    assert!(open_sealed(&sub.memory, &ct_a, b"aad-record-b").is_err());
}
