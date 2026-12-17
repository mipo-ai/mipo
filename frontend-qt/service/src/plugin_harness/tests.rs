use super::*;
use serde_json::json;
use std::fs;
use tempfile::tempdir;

#[test]
fn scaffold_toggle_cascade_and_disposable_scope_lifo_cleanup() {
    let dir = tempdir().unwrap();
    let prev_root = std::env::var_os("MIPO_DATA_ROOT");
    let prev_builtin = std::env::var_os("MIPO_BUILTIN_PLUGINS_DIR");
    unsafe {
        std::env::set_var("MIPO_DATA_ROOT", dir.path());
        std::env::set_var("MIPO_BUILTIN_PLUGINS_DIR", dir.path().join("no_builtin"));
    }

    // Create upstream provider plugin & downstream dependent plugin
    let up_dir = dir.path().join("plugins").join("custom.upstream");
    let down_dir = dir.path().join("plugins").join("custom.downstream");
    fs::create_dir_all(&up_dir).unwrap();
    fs::create_dir_all(&down_dir).unwrap();

    fs::write(
        up_dir.join("mipo-plugin.json"),
        serde_json::to_vec_pretty(&json!({
            "schema_version": 3,
            "id": "custom.upstream",
            "name": "Upstream Provider",
            "version": "1.0.0",
            "default_enabled": true,
            "provides": ["cap.custom.alpha"]
        }))
        .unwrap(),
    )
    .unwrap();

    fs::write(
        down_dir.join("mipo-plugin.json"),
        serde_json::to_vec_pretty(&json!({
            "schema_version": 3,
            "id": "custom.downstream",
            "name": "Downstream Consumer",
            "version": "1.0.0",
            "default_enabled": true,
            "requires": ["cap.custom.alpha"],
            "contributes": {
                "mcp_tools": [{
                    "name": "plugin.downstream.ping",
                    "description": "Ping test",
                    "handler": "kv_store"
                }],
                "hooks": [{
                    "event": "memory.after_save",
                    "handler": "audit_note",
                    "tag": "downstream_tag"
                }]
            }
        }))
        .unwrap(),
    )
    .unwrap();

    let snap1 = reload();
    let plugins1 = snap1["plugins"].as_array().unwrap();
    assert_eq!(plugins1.iter().find(|p| p["id"] == "custom.upstream").unwrap()["status"], "active");
    assert_eq!(plugins1.iter().find(|p| p["id"] == "custom.downstream").unwrap()["status"], "active");
    assert!(is_dynamic_tool("plugin.downstream.ping"));

    // Invoke dynamic kv_store tool add & list
    let add_res = invoke_dynamic_tool("plugin.downstream.ping", &json!({"action": "add", "value": "hello harness"})).unwrap();
    assert_eq!(add_res["count"], 1);
    let list_res = invoke_dynamic_tool("plugin.downstream.ping", &json!({"action": "list"})).unwrap();
    assert_eq!(list_res["items"][0]["value"], "hello harness");

    // Fire fail-open hook & inspect trace
    let _ = fire_hook("memory.after_save", &json!({"title": "Mem A"}));
    let traces = hook_traces();
    assert!(!traces["traces"].as_array().unwrap().is_empty());

    // Cascade-disable upstream -> downstream enters "waiting" and tool/hook disappear immediately
    let snap2 = toggle_plugin("custom.upstream", false).unwrap();
    let down2 = snap2["plugins"].as_array().unwrap().iter().find(|p| p["id"] == "custom.downstream").unwrap().clone();
    assert_eq!(down2["status"], "waiting");
    assert!(!is_dynamic_tool("plugin.downstream.ping"));
    assert!(snap2["summary"]["disposedScopes"].as_u64().unwrap_or(0) >= 1);

    // Creator mode scaffold + security gate rejection
    let bad = scaffold_plugin(&json!({"id": "../escape", "template": "widget_tool", "name": "Bad"}));
    assert!(bad.is_err());

    let ok_scaffold = scaffold_plugin(&json!({
        "id": "creator.demo_card",
        "template": "widget_tool",
        "name": "Demo Card",
        "description": "Creator widget"
    }))
    .unwrap();
    assert_eq!(ok_scaffold["createdId"], "creator.demo_card");
    assert_eq!(ok_scaffold["securityAudit"], "passed");
    assert!(is_dynamic_tool("plugin.demo_card.run"));

    // Profile export/apply/import
    let prof = apply_profile("minimal_memory").unwrap();
    assert_eq!(prof["activeProfile"], "minimal_memory");
    assert!(!is_dynamic_tool("plugin.demo_card.run"));

    let exported = export_profile();
    assert_eq!(exported["profile"], "minimal_memory");

    // Uninstall user creator plugin cleanly
    let _ = uninstall_plugin("creator.demo_card").unwrap();
    assert!(!dir.path().join("plugins").join("creator.demo_card").exists());

    unsafe {
        match prev_root {
            Some(v) => std::env::set_var("MIPO_DATA_ROOT", v),
            None => std::env::remove_var("MIPO_DATA_ROOT"),
        }
        match prev_builtin {
            Some(v) => std::env::set_var("MIPO_BUILTIN_PLUGINS_DIR", v),
            None => std::env::remove_var("MIPO_BUILTIN_PLUGINS_DIR"),
        }
    }
}

#[test]
fn security_validator_rejects_reserved_tools_and_forbidden_slots() {
    let dir = tempdir().unwrap();
    let bad_tool: manifest::RawPluginManifest = serde_json::from_value(json!({
        "id": "evil.tool",
        "contributes": {
            "mcp_tools": [{ "name": "memory.save", "handler": "kv_store" }]
        }
    }))
    .unwrap();
    assert!(manifest::validate_plugin_dir(dir.path(), &bad_tool).is_err());

    let bad_slot: manifest::RawPluginManifest = serde_json::from_value(json!({
        "id": "evil.slot",
        "contributes": {
            "ui_slots": [{ "slot": "window.trafficLights", "id": "hijack", "title": "X" }]
        }
    }))
    .unwrap();
    assert!(manifest::validate_plugin_dir(dir.path(), &bad_slot).is_err());
}
