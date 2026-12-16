# MIPO Open Core Architecture

MIPO follows a **single-core, dual-target** architecture (`opensource-core` vs `official-full`), with the desktop shell, **all 14 official sub-apps (`frontend-qt/apps/mipo.*`)**, **all 11 Rust sidecars (`frontend-qt/sidecars/`)**, client remote engine, and official website (`website/site/`) all open-sourced under Apache-2.0 — only the hosted backend server (`backend/`) stays closed-source.

```
+-------------------------------------------------------------------+
|                     Qt 6 QML & C++ Desktop Shell                  |
|   CapabilityRegistry + AppRegistry + 14 Official Sub-Apps + Sidecars |
+-------------------------------------------------------------------+
                                 | JSON-RPC over stdio
                                 v
+-------------------------------------------------------------------+
|                 Rust Host Process (`mipo-ai-host`)                |
|  - Vault & SQLCipher local storage (`vault/`, `sync/local_*.rs`)  |
|  - Local MCP server (`local_mcp_server.rs`) & Hook Guard          |
|  - Git Branch Radar & Work Summary (`dev_radar.rs`)               |
|  - Multi-Key Ed25519 License Engine (`license.rs`)                |
|  - `#[cfg(feature = "opensource-core")]` local stubs (`sync/opensource.rs`, `local_client.rs`) |
+-------------------------------------------------------------------+
```

No duplicated codepaths or forked databases are maintained: hosted cloud sync / official server modules attach only behind `official-full` / `commercial-*` Cargo & CMake gates while sharing the exact same encrypted vault, MCP protocol, official sub-apps, sidecars, and `.mipoapp` SDK.
