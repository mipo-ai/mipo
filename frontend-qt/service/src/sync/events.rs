//! MSP v1 event model shared by the client engine and reflected by the server.
//!
//! Wire event (canonical JSON, keys sorted):
//! ```json
//! {
//!   "event_id": "evt-…",
//!   "entity_type": "memory",
//!   "entity_id": "…",
//!   "operation": "create|patch|reinforce|correct|merge|delete|restore|
//!                 relation_add|relation_remove|tag_add|tag_remove",
//!   "base_revision": null | integer,
//!   "local_revision": integer,
//!   "device_seq": integer,
//!   "schema_version": 1,
//!   "payload": { … entity payload … },
//!   "payload_hash": "<sha256 of canonical payload json>",
//!   "signature_version": 2,
//!   "signature": "<Ed25519 over the v2 event digest>"
//! }
//! ```
//! The digest is SHA-256 over `mipo-msync-event-v2` plus a NUL byte,
//! followed by fields encoded as an eight-byte big-endian UTF-8 byte length
//! and UTF-8 bytes: event_id, device_id, entity_type, entity_id, operation,
//! base_revision (decimal or `null`), local_revision, device_seq,
//! schema_version and payload_hash. Integer values use decimal notation.
//! The payload hash is SHA-256 over compact JSON with object keys recursively
//! sorted in UTF-8 order; array order is preserved.

#![allow(dead_code)]
pub const SCHEMA_VERSION: i64 = 1;
pub const ENTITY_MEMORY: &str = "memory";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Create,
    Patch,
    Reinforce,
    Correct,
    Merge,
    Delete,
    Restore,
    RelationAdd,
    RelationRemove,
    TagAdd,
    TagRemove,
}

impl Operation {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Create => "create",
            Self::Patch => "patch",
            Self::Reinforce => "reinforce",
            Self::Correct => "correct",
            Self::Merge => "merge",
            Self::Delete => "delete",
            Self::Restore => "restore",
            Self::RelationAdd => "relation_add",
            Self::RelationRemove => "relation_remove",
            Self::TagAdd => "tag_add",
            Self::TagRemove => "tag_remove",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "create" => Self::Create,
            "patch" => Self::Patch,
            "reinforce" => Self::Reinforce,
            "correct" => Self::Correct,
            "merge" => Self::Merge,
            "delete" => Self::Delete,
            "restore" => Self::Restore,
            "relation_add" => Self::RelationAdd,
            "relation_remove" => Self::RelationRemove,
            "tag_add" => Self::TagAdd,
            "tag_remove" => Self::TagRemove,
            _ => return None,
        })
    }

    /// Tombstoned entities only accept restore (and an explicit new create).
    pub fn allowed_on_tombstone(self) -> bool {
        matches!(self, Self::Restore | Self::Create)
    }

    /// Write operations mutate the projection; read-like operations do not exist
    /// in MSP (reads go through normal APIs).
    pub fn is_write(self) -> bool {
        true
    }
}

/// Merge events must record their parent events (source provenance).
pub fn validate_event(event: &serde_json::Value) -> Result<(), String> {
    let event_id = event
        .get("event_id")
        .and_then(|value| value.as_str())
        .filter(|value| !value.trim().is_empty())
        .ok_or("event_id is required")?;
    if event_id.len() > 128 {
        return Err("event_id too long".to_string());
    }
    let operation = event
        .get("operation")
        .and_then(|value| value.as_str())
        .ok_or("operation is required")?;
    Operation::parse(operation).ok_or_else(|| format!("unknown operation: {operation}"))?;
    if operation == "merge" {
        let payload = event.get("payload").cloned().unwrap_or(serde_json::Value::Null);
        let has_parent = payload.get("parent_event_ids").is_some_and(|value| {
            value.as_array().is_some_and(|array| !array.is_empty())
        });
        if !has_parent {
            return Err("merge events must record parent_event_ids".to_string());
        }
    }
    if event.get("payload").and_then(|value| value.as_object()).is_none() {
        return Err("payload must be an object".to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn validates_merge_requires_parents() {
        let event = json!({"event_id": "e1", "operation": "merge", "entity_type": "memory",
            "entity_id": "r1", "payload": {"parent_event_ids": ["p1"]}});
        assert!(validate_event(&event).is_ok());
        let bad = json!({"event_id": "e1", "operation": "merge", "entity_type": "memory",
            "entity_id": "r1", "payload": {}});
        assert!(validate_event(&bad).is_err());
    }

    #[test]
    fn rejects_unknown_operations() {
        let event = json!({"event_id": "e1", "operation": "drop_table", "entity_type": "memory",
            "entity_id": "r1", "payload": {}});
        assert!(validate_event(&event).is_err());
    }

    #[test]
    fn operation_semantics() {
        assert!(Operation::Delete.allowed_on_tombstone() == false);
        assert!(Operation::Restore.allowed_on_tombstone());
        assert!(Operation::Create.allowed_on_tombstone());
    }
}
