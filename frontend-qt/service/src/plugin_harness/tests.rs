use super::*;
use serde_json::json;
use std::fs;
use std::path::Path;
use std::sync::Mutex;
use tempfile::tempdir;

static PLUGIN_TEST_ENV_LOCK: Mutex<()> = Mutex::new(());

#[test]
fn scaffold_toggle_cascade_and_disposable_scope_lifo_cleanup() {
    if !crate::capabilities::has_plugin_system() {
        let snap = snapshot_json();
        assert_eq!(snap["supported"], json!(false));
        assert!(snap["plugins"].as_array().unwrap().is_empty());
        return;
    }
    let _guard = PLUGIN_TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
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

#[test]
fn discovers_installed_apps_with_object_author_current_json_and_custom_dir() {
    if !crate::capabilities::has_plugin_system() {
        return;
    }
    let _guard = PLUGIN_TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempdir().unwrap();
    let custom_apps_dir = dir.path().join("custom_apps");
    let prev_root = std::env::var_os("MIPO_DATA_ROOT");
    let prev_builtin = std::env::var_os("MIPO_BUILTIN_PLUGINS_DIR");
    unsafe {
        std::env::set_var("MIPO_DATA_ROOT", dir.path());
        std::env::set_var("MIPO_BUILTIN_PLUGINS_DIR", dir.path().join("no_builtin"));
    }

    // 1. Default applications/<id>/<activeVersion> with object "author" and current.json
    let openide_ver = dir.path().join("applications").join("mipo.openide").join("2.1.5");
    fs::create_dir_all(&openide_ver).unwrap();
    fs::write(
        dir.path().join("applications").join("mipo.openide").join("current.json"),
        serde_json::to_vec(&json!({ "activeVersion": "2.1.5" })).unwrap(),
    )
    .unwrap();
    fs::write(
        openide_ver.join("mipo-app.json"),
        serde_json::to_vec(&json!({
            "schema_version": 3,
            "id": "mipo.openide",
            "name": { "zh-CN": "openIDE", "en-US": "openIDE" },
            "version": "2.1.5",
            "author": { "name": "MIPO", "url": "https://example.test" }
        }))
        .unwrap(),
    )
    .unwrap();

    // 2. Custom applicationsDir configured via platform/storage-paths.json
    let remote_ver = custom_apps_dir.join("mipo.remote").join("2.5.0");
    fs::create_dir_all(&remote_ver).unwrap();
    fs::create_dir_all(dir.path().join("platform")).unwrap();
    fs::write(
        dir.path().join("platform").join("storage-paths.json"),
        serde_json::to_vec(&json!({ "applicationsDir": custom_apps_dir.to_string_lossy() })).unwrap(),
    )
    .unwrap();
    fs::write(
        remote_ver.join("mipo-app.json"),
        serde_json::to_vec(&json!({
            "schema_version": 4,
            "id": "mipo.remote",
            "name": { "zh-CN": "远程桌面" },
            "version": "2.5.0",
            "author": { "name": "MIPO Official" }
        }))
        .unwrap(),
    )
    .unwrap();

    let snap = reload();
    let plugins = snap["plugins"].as_array().unwrap();
    let openide = plugins.iter().find(|p| p["id"] == "mipo.openide").expect("mipo.openide must be discovered");
    assert_eq!(openide["status"], "active");
    assert_eq!(openide["source"], "installed_app");
    assert_eq!(openide["version"], "2.1.5");

    let remote = plugins.iter().find(|p| p["id"] == "mipo.remote").expect("mipo.remote from custom dir must be discovered");
    assert_eq!(remote["status"], "active");
    assert_eq!(remote["source"], "installed_app");
    assert_eq!(remote["version"], "2.5.0");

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
fn bundled_video_and_commerce_plugins_validate_and_require_chromium() {
    if !crate::capabilities::has_plugin_system() {
        return;
    }
    let _guard = PLUGIN_TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempdir().unwrap();
    let prev_root = std::env::var_os("MIPO_DATA_ROOT");
    let prev_builtin = std::env::var_os("MIPO_BUILTIN_PLUGINS_DIR");
    let builtin_plugins = Path::new(env!("CARGO_MANIFEST_DIR")).join("../plugins");

    unsafe {
        std::env::set_var("MIPO_DATA_ROOT", dir.path());
        std::env::set_var("MIPO_BUILTIN_PLUGINS_DIR", &builtin_plugins);
    }

    // Without mipo.chromium installed, both plugins validate cleanly and wait on plugin.mipo.chromium
    let snap_before = reload();
    let plugins_before = snap_before["plugins"].as_array().unwrap();
    let video_before = plugins_before
        .iter()
        .find(|p| p["id"] == "mipo.plugin.ai-video-studio")
        .expect("mipo.plugin.ai-video-studio must be discovered");
    let commerce_before = plugins_before
        .iter()
        .find(|p| p["id"] == "mipo.plugin.commerce")
        .expect("mipo.plugin.commerce must be discovered");
    assert_eq!(video_before["status"], "waiting");
    assert_eq!(commerce_before["status"], "waiting");
    assert!(!is_dynamic_tool("plugin.video_studio.produce"));
    assert!(!is_dynamic_tool("plugin.commerce.calc_profit"));

    // Once mipo.chromium is installed, both plugins activate and register their dynamic HTTP MCP tools
    let chromium_ver = dir.path().join("applications").join("mipo.chromium").join("2.1.5");
    fs::create_dir_all(&chromium_ver).unwrap();
    fs::write(
        dir.path().join("applications").join("mipo.chromium").join("current.json"),
        serde_json::to_vec(&json!({ "activeVersion": "2.1.5" })).unwrap(),
    )
    .unwrap();
    fs::write(
        chromium_ver.join("mipo-app.json"),
        serde_json::to_vec(&json!({
            "schema_version": 3,
            "id": "mipo.chromium",
            "name": { "zh-CN": "MIPO 浏览器", "en-US": "MIPO Chromium" },
            "version": "2.1.5"
        }))
        .unwrap(),
    )
    .unwrap();

    let snap_after = reload();
    let plugins_after = snap_after["plugins"].as_array().unwrap();
    let video_after = plugins_after.iter().find(|p| p["id"] == "mipo.plugin.ai-video-studio").unwrap();
    let commerce_after = plugins_after.iter().find(|p| p["id"] == "mipo.plugin.commerce").unwrap();
    assert_eq!(video_after["status"], "active");
    assert_eq!(commerce_after["status"], "active");
    assert!(is_dynamic_tool("plugin.video_studio.status"));
    assert!(is_dynamic_tool("plugin.video_studio.produce"));
    assert!(is_dynamic_tool("plugin.video_studio.publish"));
    assert!(is_dynamic_tool("plugin.commerce.dashboard"));
    assert!(is_dynamic_tool("plugin.commerce.calc_profit"));
    assert!(is_dynamic_tool("plugin.commerce.compliance"));
    assert!(is_dynamic_tool("plugin.commerce.source"));
    assert!(is_dynamic_tool("plugin.commerce.publish_draft"));

    // Enforce backend visibility policies: default hidden hides all builtin plugins, widgets, and MCP tools
    let snap_hidden = apply_server_visibility(&json!({
        "defaultHidden": true,
        "viewer": { "username": "bob", "isAdmin": false, "superAdmin": false },
        "policies": [{
            "pluginId": "mipo.plugin.commerce",
            "storeVisible": true,
            "visibilityScope": "specific",
            "visibleUsers": [],
            "visibleToMe": false
        }]
    }));
    assert!(snap_hidden["plugins"].as_array().unwrap().iter().all(|p| p["id"] != "mipo.plugin.commerce"));
    assert!(snap_hidden["plugins"].as_array().unwrap().iter().all(|p| p["id"] != "mipo.plugin.ai-video-studio"));
    assert!(!is_dynamic_tool("plugin.commerce.calc_profit"));
    assert!(!is_dynamic_tool("plugin.video_studio.produce"));
    assert_eq!(snap_hidden["activeWidgets"].as_array().unwrap().len(), 0);

    // Grant specific user access to alice -> commerce activates while ai-video-studio stays hidden
    let snap_alice = apply_server_visibility(&json!({
        "defaultHidden": true,
        "viewer": { "username": "alice", "isAdmin": false, "superAdmin": false },
        "policies": [{
            "pluginId": "mipo.plugin.commerce",
            "storeVisible": true,
            "visibilityScope": "specific",
            "visibleUsers": [],
            "visibleToMe": true
        }]
    }));
    assert!(snap_alice["plugins"].as_array().unwrap().iter().any(|p| p["id"] == "mipo.plugin.commerce" && p["status"] == "active"));
    assert!(snap_alice["plugins"].as_array().unwrap().iter().all(|p| p["id"] != "mipo.plugin.ai-video-studio"));
    assert!(is_dynamic_tool("plugin.commerce.calc_profit"));
    assert!(!is_dynamic_tool("plugin.video_studio.produce"));

    // Admin manageable catalog lists every builtin plugin with default hidden policy if unset on server
    let admin_catalog = admin_manageable_plugins_json(&json!({
        "plugins": [{
            "pluginId": "mipo.plugin.commerce",
            "policy": { "storeVisible": true, "visibilityScope": "specific", "visibleUsers": ["alice"] }
        }]
    }));
    let admin_plugins = admin_catalog["plugins"].as_array().unwrap();
    let admin_commerce = admin_plugins.iter().find(|p| p["plugin"]["id"] == "mipo.plugin.commerce").unwrap();
    assert_eq!(admin_commerce["policy"]["visibilityScope"], "specific");
    let admin_video = admin_plugins.iter().find(|p| p["plugin"]["id"] == "mipo.plugin.ai-video-studio").unwrap();
    assert_eq!(admin_video["policy"]["visibilityScope"], "hidden");

    // Clear visibility on sign-out restores local mode cleanly
    clear_server_visibility();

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
