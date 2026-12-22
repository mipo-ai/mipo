//! Host JSONL RPC handlers for vault administration, key rotation, backup/restore,
//! disk encryption inspection, MSP v1 sync control, conflict resolution,
//! policies, device management, and resumable chunked file sync.

use crate::api::MemoryClient;
use crate::error::HostError;
use crate::mcp_device::DeviceRelay;
use crate::sync;
use crate::vault::SharedVault;
use serde_json::{Value, json};
use std::path::PathBuf;
#[cfg(feature = "commercial-sync")]
use std::sync::{Arc, Mutex, TryLockError};
#[cfg(not(feature = "commercial-sync"))]
use std::sync::{Arc, Mutex};

#[cfg(feature = "commercial-sync")]
fn map_engine(error: sync::EngineError) -> HostError {
    HostError::new(&error.code, error.message)
}

fn map_vault(error: crate::vault::VaultError) -> HostError {
    HostError::new("VAULT_ERROR", error.to_string())
}

fn req_str<'a>(params: &'a Value, key: &str) -> Result<&'a str, HostError> {
    params
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| HostError::new("INVALID_INPUT", format!("{key} is required")))
}

/// Return current & default encrypted vault directories (lock-free local check).
pub fn vault_location_get(vault: &SharedVault) -> Result<Value, HostError> {
    let current_file = vault.db_path();
    let current_dir = current_file
        .parent()
        .map(std::path::Path::to_path_buf)
        .unwrap_or_else(crate::store::configured_vault_dir);
    let default_dir = crate::store::default_vault_dir();
    let is_custom = current_dir != default_dir;
    Ok(json!({
        "supported": crate::store::supports_custom_storage_paths(),
        "currentDir": current_dir.display().to_string(),
        "defaultDir": default_dir.display().to_string(),
        "vaultFile": current_file.display().to_string(),
        "isCustom": is_custom,
    }))
}

/// Dispatch extended `vault.*` and `sync.*` host RPC methods. Returns `None`
/// if `method` is not handled here.
pub fn handle_vault_or_sync_rpc(
    method: &str,
    params: &Value,
    vault: &SharedVault,
    client: &mut MemoryClient,
    relay: &DeviceRelay,
) -> Option<Result<Value, HostError>> {
    let result = match method {
        "vault.setup_passphrase" => (|| {
            let pass = req_str(params, "passphrase")?;
            vault.setup_recovery_passphrase(pass).map_err(map_vault)?;
            Ok(vault.status())
        })(),
        "vault.unlock_passphrase" => (|| {
            let pass = req_str(params, "passphrase")?;
            vault.unlock_with_passphrase(pass).map_err(map_vault)?;
            relay.set_local_memory(sync::local_mcp::is_local_memory_ready(vault));
            Ok(vault.status())
        })(),
        "vault.rotate_key" => (|| {
            let pass = params.get("passphrase").and_then(Value::as_str);
            let new_version = vault.rotate_key(pass).map_err(map_vault)?;
            Ok(json!({"rotated": true, "keyVersion": new_version, "vault": vault.status()}))
        })(),
        "vault.backup" => (|| {
            let dest = params
                .get("path")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| {
                    let ts = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    let base = std::env::var_os("HOME")
                        .map(|h| PathBuf::from(h).join("Documents"))
                        .unwrap_or_else(|| crate::store::browser_data_home().join("backups"));
                    let _ = std::fs::create_dir_all(&base);
                    base.join(format!("MIPO-Vault-Backup-{ts}.mbackup"))
                });
            let meta = vault.create_backup(&dest).map_err(map_vault)?;
            Ok(json!({
                "path": meta.path,
                "bytes": meta.bytes,
                "sha256": meta.sha256,
                "createdAt": meta.created_at,
            }))
        })(),
        "vault.restore" => (|| {
            let src = PathBuf::from(req_str(params, "path")?);
            vault.restore_backup(&src).map_err(map_vault)?;
            relay.set_local_memory(sync::local_mcp::is_local_memory_ready(vault));
            Ok(json!({"restored": true, "vault": vault.status()}))
        })(),
        "vault.disk_encryption" => Ok(crate::vault::disk::detect().to_json()),
        "vault.location.get" => vault_location_get(vault),
        "vault.location.set" => (|| {
            if !crate::store::supports_custom_storage_paths() {
                return Err(HostError::new(
                    "PLATFORM_UNSUPPORTED",
                    "自定义 AI 记忆保存目录仅支持 Windows 平台",
                ));
            }
            let reset = params
                .get("reset")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let target_dir = if reset {
                crate::store::default_vault_dir()
            } else {
                let raw = req_str(params, "path")?;
                PathBuf::from(raw)
            };
            let new_db = vault.relocate_to_dir(&target_dir).map_err(map_vault)?;
            let persisted_dir = crate::store::save_configured_vault_dir(if reset {
                None
            } else {
                Some(new_db.parent().unwrap_or(target_dir.as_path()))
            })?;
            let default_dir = crate::store::default_vault_dir();
            Ok(json!({
                "ok": true,
                "supported": true,
                "currentDir": persisted_dir.display().to_string(),
                "defaultDir": default_dir.display().to_string(),
                "vaultFile": new_db.display().to_string(),
                "isCustom": persisted_dir != default_dir,
                "vault": vault.status(),
            }))
        })(),
        "vault.migrate_legacy_cache" => (|| {
            let path = params
                .get("path")
                .and_then(Value::as_str)
                .map(PathBuf::from)
                .unwrap_or_else(|| crate::store::browser_data_home().join("cache.db"));
            let imported = vault
                .with_store(|store| store.migrate_legacy_rejected_cache(&path))
                .map_err(map_vault)?;
            Ok(json!({"imported": imported, "path": path.display().to_string()}))
        })(),
        "sync.trigger" => {
            #[cfg(feature = "commercial-sync")]
            {
                (|| {
                    let ctx = client.sync_context()?;
                    sync::try_sync_once_with_context(vault, &ctx).map_err(map_engine)
                })()
            }
            #[cfg(not(feature = "commercial-sync"))]
            {
                let _ = client;
                Err(crate::capabilities::capability_unavailable("cloudSync"))
            }
        }
        "sync.parity" => {
            #[cfg(feature = "commercial-sync")]
            {
                (|| {
                    let ctx = client.sync_context()?;
                    sync::local_ops::check_and_reconcile_parity(vault, &ctx).map_err(map_engine)
                })()
            }
            #[cfg(not(feature = "commercial-sync"))]
            {
                let _ = client;
                Err(crate::capabilities::capability_unavailable("cloudSync"))
            }
        }
        "sync.memory_list" => (|| {
            let account = params
                .get("account_id")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .or_else(|| client.sync_context().ok().map(|c| c.account_id))
                .ok_or_else(|| HostError::new("AUTH_REQUIRED", "Sign in or specify account_id"))?;
            let include_deleted = params
                .get("include_deleted")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let records = sync::local_ops::local_memory_list(vault, &account, include_deleted)
                .map_err(map_vault)?;
            Ok(json!({"records": records, "source": "local"}))
        })(),
        "sync.memory_get" => (|| {
            let id = req_str(params, "id")?;
            let account = params
                .get("account_id")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .or_else(|| client.sync_context().ok().map(|c| c.account_id))
                .ok_or_else(|| HostError::new("AUTH_REQUIRED", "Sign in or specify account_id"))?;
            let record = sync::local_ops::local_memory_get(vault, &account, id).map_err(map_vault)?;
            Ok(json!({"record": record, "source": "local"}))
        })(),
        "sync.memory_search" => (|| {
            let query = params.get("query").and_then(Value::as_str).unwrap_or("");
            let limit = params.get("limit").and_then(Value::as_u64).unwrap_or(50) as usize;
            let account = params
                .get("account_id")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .or_else(|| client.sync_context().ok().map(|c| c.account_id))
                .ok_or_else(|| HostError::new("AUTH_REQUIRED", "Sign in or specify account_id"))?;
            let results = sync::local_ops::local_memory_search(vault, &account, query, limit)
                .map_err(map_vault)?;
            Ok(json!({"results": results, "source": "local"}))
        })(),
        "sync.entity_write" => (|| {
            let entity_type = req_str(params, "entity_type")?;
            let entity_id = req_str(params, "entity_id")?;
            let operation = req_str(params, "operation")?;
            let payload = params.get("payload").cloned().unwrap_or_else(|| json!({}));
            let ctx = client.sync_context()?;
            sync::local_ops::local_entity_write(
                vault,
                &ctx.server,
                &ctx.account_id,
                &ctx.device_id,
                entity_type,
                entity_id,
                operation,
                &payload,
            )
            .map_err(map_vault)
        })(),
        "sync.conflicts" => {
            #[cfg(feature = "commercial-sync")]
            {
                (|| {
                    let ctx = client.sync_context().ok();
                    let conflicts =
                        sync::local_ops::list_enriched_conflicts(vault, ctx.as_ref()).map_err(map_vault)?;
                    Ok(json!({"conflicts": conflicts}))
                })()
            }
            #[cfg(not(feature = "commercial-sync"))]
            (|| {
                let conflicts =
                    sync::local_ops::list_local_conflicts_decrypted(vault).map_err(map_vault)?;
                Ok(json!({"conflicts": conflicts}))
            })()
        }
        #[cfg(feature = "commercial-sync")]
        "sync.resolve_conflict" => (|| {
            let conflict_id = req_str(params, "conflict_id")?;
            let entity_id = req_str(params, "entity_id")?;
            let incoming_event_id = req_str(params, "incoming_event_id")?;
            let ctx = client.sync_context()?;
            let server_event_id = match params
                .get("server_event_id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                Some(id) => id.to_owned(),
                None => sync::local_ops::list_server_conflicts(vault, &ctx)
                    .map_err(map_engine)?
                    .into_iter()
                    .find(|c| c.get("conflict_id").and_then(Value::as_str) == Some(conflict_id))
                    .and_then(|c| {
                        c.get("server_event_id")
                            .and_then(Value::as_str)
                            .map(str::to_owned)
                    })
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        HostError::new("INVALID_INPUT", "server_event_id is required")
                    })?,
            };
            let merged_record = if let Some(obj) = params.get("merged_record").filter(|v| v.is_object()) {
                obj.clone()
            } else if let Some(body) = params
                .get("merged_body")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let mut base = sync::local_ops::local_memory_get(vault, &ctx.account_id, entity_id)
                    .ok()
                    .flatten()
                    .unwrap_or_else(|| json!({"id": entity_id, "source_agent": "mipo"}));
                if let Some(map) = base.as_object_mut() {
                    map.insert("id".to_owned(), json!(entity_id));
                    map.insert("body".to_owned(), json!(body));
                }
                base
            } else {
                return Err(HostError::new(
                    "INVALID_INPUT",
                    "merged_record object or merged_body text is required",
                ));
            };
            sync::local_ops::resolve_conflict_with_merge(
                vault,
                &ctx,
                conflict_id,
                entity_id,
                &merged_record,
                &server_event_id,
                incoming_event_id,
            )
            .map_err(map_engine)
        })(),
        #[cfg(feature = "commercial-sync")]
        "sync.snapshot_restore" => (|| {
            let ctx = client.sync_context()?;
            sync::local_ops::restore_from_snapshot(vault, &ctx).map_err(map_engine)
        })(),
        #[cfg(feature = "commercial-sync")]
        "sync.set_policy" => (|| {
            let category = req_str(params, "category")?;
            let mode = req_str(params, "mode")?;
            let ctx = client.sync_context().ok();
            sync::local_ops::set_policy(vault, ctx.as_ref(), category, mode).map_err(map_engine)
        })(),
        #[cfg(feature = "commercial-sync")]
        "sync.devices" => (|| {
            let ctx = client.sync_context()?;
            sync::local_ops::list_devices(&ctx).map_err(map_engine)
        })(),
        #[cfg(feature = "commercial-sync")]
        "sync.revoke_device" => (|| {
            let id = params
                .get("id")
                .and_then(Value::as_i64)
                .ok_or_else(|| HostError::new("INVALID_INPUT", "numeric device row id is required"))?;
            let ctx = client.sync_context()?;
            sync::local_ops::revoke_device(&ctx, id).map_err(map_engine)
        })(),
        #[cfg(feature = "commercial-sync")]
        "sync.device_history" => (|| {
            let id = params
                .get("id")
                .and_then(Value::as_i64)
                .ok_or_else(|| HostError::new("INVALID_INPUT", "numeric device row id is required"))?;
            let ctx = client.sync_context()?;
            sync::local_ops::device_history(&ctx, id).map_err(map_engine)
        })(),
        #[cfg(feature = "commercial-sync")]
        "sync.file_upload" => (|| {
            let file_id = req_str(params, "file_id")?;
            let file_name = req_str(params, "file_name")?;
            let mime_type = params.get("mime_type").and_then(Value::as_str).unwrap_or("application/octet-stream");
            let source_path = PathBuf::from(req_str(params, "path")?);
            let chunk_size = params.get("chunk_size").and_then(Value::as_u64).map(|v| v as usize);
            let ctx = client.sync_context()?;
            sync::files::upload_file(vault, &ctx, file_id, file_name, mime_type, &source_path, chunk_size, None)
                .map_err(map_engine)
        })(),
        #[cfg(feature = "commercial-sync")]
        "sync.file_pause" => (|| {
            let file_id = req_str(params, "file_id")?;
            let ctx = client.sync_context()?;
            let paused = sync::files::pause_upload(vault, &ctx.account_id, file_id).map_err(map_engine)?;
            Ok(json!({"paused": paused, "file_id": file_id}))
        })(),
        #[cfg(feature = "commercial-sync")]
        "sync.file_download" => (|| {
            let file_id = req_str(params, "file_id")?;
            let ctx = client.sync_context()?;
            sync::files::download_file_to_vault(vault, &ctx, file_id).map_err(map_engine)
        })(),
        #[cfg(feature = "commercial-sync")]
        "sync.file_list" => (|| {
            let include_deleted = params
                .get("include_deleted")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let ctx = client.sync_context()?;
            sync::files::list_remote_files(vault, &ctx, include_deleted).map_err(map_engine)
        })(),
        #[cfg(feature = "commercial-sync")]
        "sync.file_delete" => (|| {
            let file_id = req_str(params, "file_id")?;
            let ctx = client.sync_context()?;
            sync::files::delete_remote_file(vault, &ctx, file_id).map_err(map_engine)
        })(),
        #[cfg(feature = "commercial-sync")]
        "sync.file_restore" => (|| {
            let file_id = req_str(params, "file_id")?;
            let ctx = client.sync_context()?;
            sync::files::restore_remote_file(vault, &ctx, file_id).map_err(map_engine)
        })(),
        #[cfg(not(feature = "commercial-sync"))]
        "sync.resolve_conflict"
        | "sync.snapshot_restore"
        | "sync.set_policy"
        | "sync.devices"
        | "sync.revoke_device"
        | "sync.device_history"
        | "sync.file_upload"
        | "sync.file_pause"
        | "sync.file_download"
        | "sync.file_list"
        | "sync.file_delete"
        | "sync.file_restore" => Err(crate::capabilities::capability_unavailable("cloudSync")),
        "sync.policies" => (|| {
            let policies = vault
                .with_store(|store| store.policies_list())
                .map_err(map_vault)?;
            Ok(json!({"policies": policies}))
        })(),
        _ => return None,
    };
    Some(result)
}

#[cfg(feature = "commercial-sync")]
pub fn handle_concurrent_sync_rpc(
    client: &Arc<Mutex<MemoryClient>>,
    vault: &SharedVault,
    method: &str,
    params: &Value,
) -> Option<Result<Value, HostError>> {
    let lock_ctx = || -> Result<sync::SyncContext, HostError> {
        client
            .lock()
            .map_err(|_| HostError::new("HOST_INTERNAL", "Host client lock poisoned"))?
            .sync_context()
    };
    let result = match method {
        "sync.trigger" => (|| {
            sync::via_sync::merge(vault, client, params).map_err(map_engine)
        })(),
        "sync.via.config.get" => Ok(sync::via_sync::get_config_snapshot(vault, client)),
        "sync.via.config.set" => {
            sync::via_sync::update_config_from_params(vault, client, params).map_err(map_engine)
        }
        "sync.via.detect" => sync::via_sync::detect(vault, client, params).map_err(map_engine),
        "sync.via.backup" => sync::via_sync::backup(vault, client, params).map_err(map_engine),
        "sync.via.restore" => sync::via_sync::restore(vault, client, params).map_err(map_engine),
        "sync.via.merge" => sync::via_sync::merge(vault, client, params).map_err(map_engine),
        "sync.via.webdav.test" => sync::via_sync::test_webdav(vault, params).map_err(map_engine),
        "sync.via.export_file" => sync::via_sync::export_file(vault, params).map_err(map_engine),
        "sync.via.import_file" => sync::via_sync::import_file(vault, params).map_err(map_engine),
        "sync.parity" => (|| {
            let ctx = lock_ctx()?;
            sync::local_ops::check_and_reconcile_parity(vault, &ctx).map_err(map_engine)
        })(),
        "sync.snapshot_restore" => (|| {
            let ctx = lock_ctx()?;
            let flight = sync::sync_flight_lock_for(vault);
            let _guard = match flight.try_lock() {
                Ok(guard) => guard,
                Err(TryLockError::WouldBlock) => {
                    return Ok(json!({
                        "restored": false,
                        "already_in_progress": true,
                        "objects": 0,
                    }));
                }
                Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            };
            sync::local_ops::restore_from_snapshot(vault, &ctx).map_err(map_engine)
        })(),
        "sync.policies" => (|| {
            let policies = vault
                .with_store(|store| store.policies_list())
                .map_err(map_vault)?;
            Ok(json!({"policies": policies}))
        })(),
        "sync.set_policy" => (|| {
            let category = req_str(params, "category")?;
            let mode = req_str(params, "mode")?;
            let ctx = lock_ctx().ok();
            sync::local_ops::set_policy(vault, ctx.as_ref(), category, mode).map_err(map_engine)
        })(),
        "sync.devices" => (|| {
            let ctx = lock_ctx()?;
            sync::local_ops::list_devices(&ctx).map_err(map_engine)
        })(),
        "sync.revoke_device" => (|| {
            let id = params
                .get("id")
                .and_then(Value::as_i64)
                .ok_or_else(|| HostError::new("INVALID_INPUT", "numeric device row id is required"))?;
            let ctx = lock_ctx()?;
            sync::local_ops::revoke_device(&ctx, id).map_err(map_engine)
        })(),
        "sync.device_history" => (|| {
            let id = params
                .get("id")
                .and_then(Value::as_i64)
                .ok_or_else(|| HostError::new("INVALID_INPUT", "numeric device row id is required"))?;
            let ctx = lock_ctx()?;
            sync::local_ops::device_history(&ctx, id).map_err(map_engine)
        })(),
        "sync.file_upload" => (|| {
            let file_id = req_str(params, "file_id")?;
            let file_name = req_str(params, "file_name")?;
            let mime_type = params
                .get("mime_type")
                .and_then(Value::as_str)
                .unwrap_or("application/octet-stream");
            let source_path = PathBuf::from(req_str(params, "path")?);
            let chunk_size = params
                .get("chunk_size")
                .and_then(Value::as_u64)
                .map(|v| v as usize);
            let ctx = lock_ctx()?;
            sync::files::upload_file(vault, &ctx, file_id, file_name, mime_type, &source_path, chunk_size, None)
                .map_err(map_engine)
        })(),
        "sync.file_download" => (|| {
            let file_id = req_str(params, "file_id")?;
            let ctx = lock_ctx()?;
            sync::files::download_file_to_vault(vault, &ctx, file_id).map_err(map_engine)
        })(),
        "sync.file_list" => (|| {
            let include_deleted = params
                .get("include_deleted")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let ctx = lock_ctx()?;
            sync::files::list_remote_files(vault, &ctx, include_deleted).map_err(map_engine)
        })(),
        "sync.file_delete" => (|| {
            let file_id = req_str(params, "file_id")?;
            let ctx = lock_ctx()?;
            sync::files::delete_remote_file(vault, &ctx, file_id).map_err(map_engine)
        })(),
        #[cfg(feature = "commercial-sync")]
        "sync.file_restore" => (|| {
            let file_id = req_str(params, "file_id")?;
            let ctx = lock_ctx()?;
            sync::files::restore_remote_file(vault, &ctx, file_id).map_err(map_engine)
        })(),
        _ => return None,
    };
    Some(result)
}

#[cfg(not(feature = "commercial-sync"))]
pub fn handle_concurrent_sync_rpc(
    _client: &Arc<Mutex<MemoryClient>>,
    vault: &SharedVault,
    method: &str,
    _params: &Value,
) -> Option<Result<Value, HostError>> {
    match method {
        "sync.policies" => Some((|| {
            let policies = vault
                .with_store(|store| store.policies_list())
                .map_err(map_vault)?;
            Ok(json!({"policies": policies}))
        })()),
        m if m.starts_with("sync.") => Some(Err(crate::capabilities::capability_unavailable("cloudSync"))),
        _ => None,
    }
}
