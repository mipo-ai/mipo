# MIPO HUB Universal Plugin Harness (`v4.5.0`)

MIPO HUB `v4.5.0` introduces a reversible, microkernel-style **Universal Plugin Harness** ("万物皆可插件"):

- **Single Entry Control**: `插件中心` (`plugins.center`, right after `技能市场` in navigation).
- **Zero-Blot Opt-In Defaults**: Built-in showcase plugins (`mipo.plugin.quick-notes`, `mipo.plugin.cyber-neon-theme`, `mipo.plugin.custom-agent-kit`) ship with `default_enabled: false` so the default Platform Home (`standard` profile) remains clean and fast.

## 1. Plugin Manifest Schema v3 (`mipo-plugin.json`)

Every plugin declares its capabilities in `mipo-plugin.json`:

```json
{
  "schema_version": 3,
  "id": "mipo.plugin.quick-notes",
  "name": "随手灵感便签",
  "description": "在首页添加迷你灵感便签卡片，并暴露本地 MCP 工具供 AI 读取或追加记录。",
  "version": "1.0.0",
  "kind": "extension",
  "default_enabled": false,
  "requires": ["service.ui.slots", "service.mcp"],
  "provides": ["ui.widget.quick_notes"],
  "contributes": {
    "widgets": [{ "id": "quick_notes_card", "title": "随手灵感便签", "entry": "Widget.qml", "action_tool": "plugin.quick_notes.note" }],
    "ui_slots": [{ "slot": "topbar.status_pill", "id": "quick_notes_pill", "title": "便签扩展", "badge": "便签", "action_route": "plugins.center" }],
    "mcp_tools": [{ "name": "plugin.quick_notes.note", "description": "Read/add/clear notes", "handler": "kv_store" }],
    "hooks": [{ "event": "memory.after_save", "handler": "audit_note", "priority": 20 }],
    "themes": [],
    "agent_adapters": []
  }
}
```

### Spatial Composability (`requires` / `provides`)
- Core host capabilities: `service.memory.read`, `service.memory.write`, `service.tasks`, `service.skills`, `service.mcp`, `service.theme`, `service.ui.slots`, `service.agents`.
- A plugin stays in `"waiting"` state until every dependency in `requires` is satisfied, preventing broken runtime state.
- Disabling or uninstalling a plugin disposes its `ScopeHandle` in **LIFO order**, cleanly unregistering its widgets, slots, themes, tools, hooks, and agent adapters with zero leftover state.

## 2. Fail-Open Lifecycle Hooks & Circuit Breaker

Supported lifecycle events (firing on sanitized read-only payload snapshots):
- `memory.before_save`
- `memory.after_save`
- `memory.after_recall`
- `task.after_finish`

Every webhook/command hook enforces a strict `<= 300 ms` budget and a 3-strike circuit breaker so faulty plugins never crash or stall core memory/task operations.

## 3. Workspace Profiles (`mipo.profile.json`)

Built-in 1-click profiles:
- `standard`: Clean MIPO default workspace.
- `minimal_memory`: Focused distraction-free memory workbench.
- `developer_harness`: Activates quick notes widget, topbar slot pill, Cyber Neon dynamic theme, and extended Agent adapters (`Cline` / `Roo Code`).

Current workspace states can be exported and imported via `plugins.profile.export` / `plugins.profile.import` (`mipo.profile.v1`).

## 4. Creator Mode (`plugins.scaffold`)

Create real plugins live from `插件中心 → 现场造插件` using 4 templates (`widget_tool`, `theme`, `agent_adapter`, `memory_hook`). All manifests and QML payloads undergo path-traversal, symlink, reserved-tool, and command security auditing before atomic installation.
