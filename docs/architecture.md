# MIPO Open Core Architecture

MIPO follows a **single-core, dual-target** architecture (`opensource-core` vs `official-full`):

```
+-------------------------------------------------------------------+
|                     Qt 6 QML & C++ Desktop Shell                  |
|   CapabilityRegistry (mipoCapabilities) + AppRegistry + Sidecars  |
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

No duplicated codepaths or forked databases are maintained: commercial modules attach only behind `official-full` / `commercial-*` Cargo & CMake gates while sharing the exact same encrypted vault, MCP protocol, and `.mipoapp` SDK.
