# MIPO Open Core

Local-first AI memory, task orchestration, MCP gateway, and sandboxed `.mipoapp` plugin desktop runtime built with **Qt 6 (C++/QML)** and **Rust** (`mipo-ai-host`).

## Core Capabilities (100% Free & Local, Apache-2.0)

- **Local Encrypted Memory & Nebula Graph**: AES-256-GCM / SQLCipher-backed personal knowledge, tasks, experience, skills, and interactive nebula graph — with zero account or cloud server requirement.
- **AI Agent Management & MCP Server (`127.0.0.1:27645/mcp`)**: Local MCP gateway, per-agent permissions, execution hook guards, and AI Operation Zone.
- **Dev Tools**: Unlimited Git Branch Radar (Windows/WSL/macOS/Linux) and Work Summary.
- **Generic `.mipoapp` Plugin Runtime & SDK**: Local package validation, sandboxed per-app storage, 5-tier trust classification, strict environment allowlisting, SHA-256 binary approval, and C++/Rust/TypeScript SDKs (`frontend-qt/apps/_devkit/sdk`).
- **Offline Ed25519 Entitlement Engine**: Multi-key keyring verification supporting extensible Schema v1/v2 entitlements without mandatory lockouts.

> Commercial modules (official closed-source sub-apps, official App Store catalog, official Cloud Sync backend, Remote Desktop service, and Admin Operations Console) remain closed-source in the official MIPO build and are cleanly excluded via `CapabilityRegistry` when building `opensource-core`.

## Building from Source

The Open Core repository defaults cleanly to `opensource-core` (no commercial credentials, backend, or proprietary sub-apps required).

### Prerequisites
- CMake >= 3.21, Ninja (recommended)
- C++17 compiler (Clang / MSVC / GCC)
- Qt 6.8+ (`Core`, `Gui`, `Qml`, `Quick`, `QuickControls2`, `Network`, `Concurrent`, `Widgets`, `Svg`, `QuickTest`)
- Rust 1.90+ (`cargo`, `rustc`)
- Node.js 20+ (for test suite and QML/i18n gates)

### Configure & Build (`opensource-core` default)

```bash
cmake -S frontend-qt -B build -G Ninja -DMIPO_BUILD_TARGET=opensource-core
cmake --build build --parallel
```

### Run Tests

```bash
# Rust host service (defaults to opensource-core in OSS repo)
cargo test --locked --manifest-path frontend-qt/service/Cargo.toml --bin mipo-ai-host -- --test-threads=1

# QML/i18n/security JS test suite
node --test "frontend-qt/tests/"*.test.mjs

# Qt CTest targets (optional offscreen tests)
ctest --test-dir build --output-on-failure
```

## License

Copyright (c) 2026 chao Tian.

Licensed under the [Apache License, Version 2.0](LICENSE). See [NOTICE](NOTICE) and [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md) for attributions.
