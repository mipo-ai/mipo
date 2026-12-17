use super::manifest::{RawPluginManifest, user_plugins_dir, validate_plugin_dir};
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;

pub fn sanitize_plugin_id(raw: &str) -> Result<String, String> {
    let id = raw.trim().to_ascii_lowercase();
    if id.len() < 3 || id.len() > 48 {
        return Err("插件 ID 长度需在 3 到 48 个字符之间".to_owned());
    }
    if id.contains("..") || id.starts_with("mipo.core") || id.starts_with('.') {
        return Err("插件 ID 不能包含 '..' 或使用保留前缀".to_owned());
    }
    if !id
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
    {
        return Err("插件 ID 仅允许小写字母、数字、点(.)、下划线(_)与连字符(-)".to_owned());
    }
    Ok(id)
}

fn slug_from_id(id: &str) -> String {
    let tail = id.rsplit('.').next().unwrap_or(id);
    let mut s = String::with_capacity(tail.len());
    for c in tail.chars() {
        if c.is_ascii_alphanumeric() {
            s.push(c.to_ascii_lowercase());
        } else {
            s.push('_');
        }
    }
    let clean = s.trim_matches('_');
    if clean.is_empty() {
        "custom".to_owned()
    } else {
        clean.to_owned()
    }
}

fn sanitize_hex_color(raw: &str, fallback: &str) -> String {
    let s = raw.trim();
    if s.starts_with('#')
        && (s.len() == 7 || s.len() == 9)
        && s[1..].chars().all(|c| c.is_ascii_hexdigit())
    {
        return s.to_owned();
    }
    fallback.to_owned()
}

pub fn scaffold_plugin_on_disk(args: &Value) -> Result<(String, Value), String> {
    let raw_id = args.get("id").and_then(Value::as_str).unwrap_or("");
    let id = sanitize_plugin_id(raw_id)?;
    let template = args
        .get("template")
        .and_then(Value::as_str)
        .unwrap_or("widget_tool")
        .trim();
    let name = args
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&id)
        .to_owned();
    let description = args
        .get("description")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Created dynamically via MIPO Creator Mode")
        .to_owned();
    let slug = slug_from_id(&id);
    let accent = sanitize_hex_color(
        args.get("accent_color").and_then(Value::as_str).unwrap_or("#6D5EF9"),
        "#6D5EF9",
    );
    let hook_event = match args.get("hook_event").and_then(Value::as_str).unwrap_or("memory.after_save") {
        e @ ("memory.before_save" | "memory.after_save" | "memory.after_recall" | "task.after_finish") => e,
        _ => "memory.after_save",
    };

    let target_dir: PathBuf = user_plugins_dir().join(&id);
    let parent_dir = user_plugins_dir();
    fs::create_dir_all(&parent_dir).map_err(|e| format!("create plugins dir failed: {e}"))?;

    let stage_dir = parent_dir.join(format!(".staging-{id}"));
    if stage_dir.exists() {
        let _ = fs::remove_dir_all(&stage_dir);
    }
    fs::create_dir_all(&stage_dir).map_err(|e| format!("create staging dir failed: {e}"))?;

    let tool_name = format!("plugin.{slug}.run");
    let manifest_val = match template {
        "widget_tool" => {
            let widget_qml = r##"import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Rectangle {
    id: widgetRoot
    property var widgetMeta: ({})
    property var invokeTool: null
    property string lastReply: ""
    property bool alive: true
    Component.onDestruction: alive = false

    implicitHeight: innerCol.implicitHeight + 24
    radius: themeManager.cardRadius
    color: themeManager.colors.surface
    border.width: 1
    border.color: themeManager.colors.border

    ColumnLayout {
        id: innerCol
        anchors.fill: parent
        anchors.margins: 12
        spacing: 8

        RowLayout {
            Layout.fillWidth: true
            spacing: 8
            Rectangle {
                width: 8; height: 8; radius: 4
                color: themeManager.colors.accent
            }
            Label {
                text: String((widgetMeta && widgetMeta.title) || "Creator Widget")
                color: themeManager.colors.text
                font.pixelSize: 13
                font.bold: true
                Layout.fillWidth: true
                elide: Text.ElideRight
            }
            Button {
                id: runToolBtn
                text: qsTr("执行工具")
                onClicked: {
                    if (typeof widgetRoot.invokeTool === "function" && widgetRoot.alive) {
                        widgetRoot.invokeTool(String(widgetMeta.action_tool || ""), ({ action: "add", value: "ping" }), function(res) {
                            if (!widgetRoot || !widgetRoot.alive) return;
                            if (res) widgetRoot.lastReply = JSON.stringify(res);
                        });
                    }
                }
                background: Rectangle {
                    radius: 6
                    color: runToolBtn.hovered ? themeManager.colors.accentHover : themeManager.colors.accent
                }
                contentItem: Label {
                    text: runToolBtn.text
                    color: "#FFFFFF"
                    font.pixelSize: 11
                    horizontalAlignment: Text.AlignHCenter
                    verticalAlignment: Text.AlignVCenter
                }
            }
        }

        Label {
            visible: String((widgetMeta && widgetMeta.description) || "").length > 0
            text: String((widgetMeta && widgetMeta.description) || "")
            color: themeManager.colors.muted
            font.pixelSize: 11
            wrapMode: Text.WordWrap
            Layout.fillWidth: true
        }

        Label {
            visible: widgetRoot.lastReply.length > 0
            text: widgetRoot.lastReply
            color: themeManager.colors.success
            font.pixelSize: 11
            wrapMode: Text.WrapAnywhere
            Layout.fillWidth: true
        }
    }
}
"##;
            fs::write(stage_dir.join("Widget.qml"), widget_qml)
                .map_err(|e| format!("write Widget.qml failed: {e}"))?;
            json!({
                "schema_version": 3,
                "id": id,
                "kind": "plugin",
                "version": "1.0.0",
                "author": "creator-mode",
                "name": name,
                "description": description,
                "default_enabled": true,
                "requires": ["service.ui.slots", "service.mcp"],
                "contributes": {
                    "widgets": [{
                        "id": format!("{slug}_widget"),
                        "title": name,
                        "description": description,
                        "entry": "Widget.qml",
                        "size": "compact",
                        "action_tool": tool_name,
                        "action_label": "执行"
                    }],
                    "mcp_tools": [{
                        "name": tool_name,
                        "description": format!("{name} plugin action (list/add/clear)"),
                        "handler": "kv_store",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "action": { "type": "string", "enum": ["list", "add", "clear"] },
                                "value": { "type": "string" }
                            }
                        }
                    }]
                }
            })
        }
        "theme" => {
            json!({
                "schema_version": 3,
                "id": id,
                "kind": "theme",
                "version": "1.0.0",
                "author": "creator-mode",
                "name": name,
                "description": description,
                "default_enabled": true,
                "requires": ["service.theme"],
                "contributes": {
                    "themes": [{
                        "id": format!("plugin_{slug}"),
                        "name": name,
                        "description": description,
                        "dark": {
                            "accent": accent,
                            "accentHover": accent,
                            "accentSolid": accent,
                            "brandGradientStart": accent
                        },
                        "light": {
                            "accent": accent,
                            "accentHover": accent,
                            "accentSolid": accent,
                            "brandGradientStart": accent
                        },
                        "styleTokens": {
                            "cardRadius": 14,
                            "buttonRadius": 10
                        }
                    }]
                }
            })
        }
        "agent_adapter" => {
            let adapter_id = slug.replace('_', "-");
            let config_rel = format!(".{adapter_id}/mcp.json");
            json!({
                "schema_version": 3,
                "id": id,
                "kind": "agent_adapter",
                "version": "1.0.0",
                "author": "creator-mode",
                "name": name,
                "description": description,
                "default_enabled": true,
                "requires": ["service.agents"],
                "contributes": {
                    "agent_adapters": [{
                        "id": adapter_id,
                        "name": name,
                        "dir_rel": format!(".{adapter_id}"),
                        "config_rel": config_rel,
                        "json_key": "mcpServers"
                    }]
                }
            })
        }
        "memory_hook" => {
            json!({
                "schema_version": 3,
                "id": id,
                "kind": "hook",
                "version": "1.0.0",
                "author": "creator-mode",
                "name": name,
                "description": description,
                "default_enabled": true,
                "requires": ["service.memory.read"],
                "contributes": {
                    "hooks": [{
                        "event": hook_event,
                        "handler": "audit_note",
                        "priority": 50,
                        "tag": slug,
                        "timeout_ms": 200
                    }]
                }
            })
        }
        other => {
            let _ = fs::remove_dir_all(&stage_dir);
            return Err(format!("Unsupported Creator template: {other}"));
        }
    };

    let manifest_bytes = serde_json::to_vec_pretty(&manifest_val).map_err(|e| e.to_string())?;
    fs::write(stage_dir.join("mipo-plugin.json"), &manifest_bytes)
        .map_err(|e| format!("write mipo-plugin.json failed: {e}"))?;

    let parsed: RawPluginManifest = serde_json::from_slice(&manifest_bytes).map_err(|e| e.to_string())?;
    if let Err(err) = validate_plugin_dir(&stage_dir, &parsed) {
        let _ = fs::remove_dir_all(&stage_dir);
        return Err(err);
    }

    if target_dir.exists() {
        fs::remove_dir_all(&target_dir).map_err(|e| format!("replace existing plugin failed: {e}"))?;
    }
    fs::rename(&stage_dir, &target_dir).map_err(|e| format!("commit scaffolded plugin failed: {e}"))?;
    Ok((id, manifest_val))
}

pub fn remove_user_plugin_dir(plugin_id: &str) -> Result<(), String> {
    let clean_id = sanitize_plugin_id(plugin_id)?;
    let target = user_plugins_dir().join(&clean_id);
    if !target.exists() {
        return Err(format!("User plugin not found: {clean_id}"));
    }
    fs::remove_dir_all(&target).map_err(|e| format!("remove plugin dir failed: {e}"))?;
    let kv_file = user_plugins_dir().join(".kv").join(format!("{clean_id}.json"));
    if kv_file.exists() {
        let _ = fs::remove_file(&kv_file);
    }
    Ok(())
}
