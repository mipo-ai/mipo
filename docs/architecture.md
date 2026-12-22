# MIPO Open Core Architecture

MIPO follows a **single-core, dual-target** Open Core architecture (`opensource-core` vs `official-full`):

- **Open Core (`Apache-2.0`)**: The Qt 6 desktop shell, SQLCipher local memory vault, local MCP gateway (`127.0.0.1:27645`), `MemoryIntelligenceProvider v1` interface & `BasicMemoryProvider`, **all 17 open-source sub-apps (`frontend-qt/apps/mipo.*`)**, **all 14 Rust sidecars (`frontend-qt/sidecars/`)**, `.mipoapp` runtime/SDK, and offline/self-hosted server deployment (`hasSelfHostDeployment = true`, permanently exempt from trial lockouts).
- **Commercial Pro Engine (`proprietary`)**: Optional out-of-process **Memory Intelligence Pro** sidecar adhering strictly to [`mipo.memory.intel.v1`](./memory-intelligence-protocol.md) (no Vault access, no master key access, reversible Host-governed proposals, automatic Basic fallback).
- **Official Commercial Extensions (`proprietary`)**: Official App Market, Plugin Center, Automation Approvals & AI Video/Commerce Studio, Official Cloud Sync/Relay backend (`backend/`), Admin Console, and Official Website (`website/`) remain closed-source and excluded from Open Core.

```
+-------------------------------------------------------------------+
|                     Qt 6 QML & C++ Desktop Shell                  |
|   CapabilityRegistry + AppRegistry + 17 Official Sub-Apps + Sidecars |
+-------------------------------------------------------------------+
                                 | JSON-RPC over stdio
                                 v
+-------------------------------------------------------------------+
|                 Rust Host Process (`mipo-ai-host`)                |
|  - Vault & SQLCipher local storage (`vault/`, `sync/local_*.rs`)  |
|  - Memory Intelligence API (`memory_intelligence/`, `v1`)         |
|    * BasicMemoryProvider (always-on, Apache-2.0)                  |
|    * SidecarMemoryProvider (bounded slices, auto-fallback)        |
|    * Host Governance (proposals, snapshots, one-click revert)     |
|  - Local MCP server (`local_mcp_server.rs`) & Hook Guard          |
|  - Git Branch Radar & Work Summary (`dev_radar.rs`)               |
|  - Multi-Key Ed25519 License Engine (`license.rs`)                |
+-------------------------------------------------------------------+
```

No duplicated UI codepaths or forked databases are maintained: hosted cloud services and Pro intelligence attach through public capability & protocol boundaries while sharing one encrypted vault, MCP protocol, official sub-apps, and `.mipoapp` SDK.
