# MIPO — Open Core

[English](README.md) | [简体中文](README.zh-CN.md)

**Local-first encrypted AI memory, task orchestration, MCP gateway, developer workbench, and sandboxed `.mipoapp` plugin desktop runtime** built with **Qt 6 (C++/QML)** and **Rust** (`mipo-ai-host`).

---

## Official Website & Resources

- **Official Website**: [https://mipo.aivora.win](https://mipo.aivora.win)
- **Prebuilt Installers (macOS / Windows / Linux)**: [Official Downloads](https://mipo.aivora.win/#downloads) · [GitHub Releases](https://github.com/mipo-ai/mipo/releases)
- **User Guide & MCP Setup**: [https://mipo.aivora.win/docs.html](https://mipo.aivora.win/docs.html)
- **Sponsorship & Community Contribution Licensing**: [https://mipo.aivora.win/buy.html](https://mipo.aivora.win/buy.html)
- **Self-Hosting Overview**: [https://mipo.aivora.win/selfhost.html](https://mipo.aivora.win/selfhost.html)
- **Privacy & Security Policy**: [https://mipo.aivora.win/privacy.html](https://mipo.aivora.win/privacy.html)

---

## What is MIPO?

When you work across multiple AI coding and productivity assistants — such as **Claude Code, Codex CLI, Cursor, Antigravity, WorkBuddy, Windsurf, Trae, Cline, or OpenCode** — context, preferences, project decisions, and task progress are scattered across separate tools and sessions.

**MIPO** solves this by running a **local-first encrypted memory vault and MCP hub** right on your machine:

- **One shared memory across all AI tools** with source-agent attribution and instant deduplication.
- **No mandatory account, no cloud requirement, and no 90-day trial lockout** — core local capabilities are permanently free under **Apache-2.0**.
- **Built-in developer workflows & sandboxed app runtime** combining MCP orchestration, Git Branch Radar, Work Summaries, and isolated `.mipoapp` desktop sub-apps.

---

## Core Capabilities (100% Free & Open Source, Apache-2.0)

### 1. Encrypted Local AI Memory & 3D Nebula Graph
- **Zero-Plaintext Local Vault**: Uses **AES-256-GCM** authenticated encryption and **SQLCipher** (Argon2id passphrase & OS Keychain key wrapping) to encrypt memories, tasks, attachments, and backup archives on disk.
- **Structured Knowledge Categories**: Capture preferences, project facts, architectural decisions, debugging experiences, skills, evidence links, and review items — accessible offline at any time.
- **Interactive Nebula Graph**: Visualizes relationships between memories, projects, and recurring topics inside the Qt Quick canvas.
- **Local Export / Import & Sanitized Diagnostics**: One-click vault folder relocation, encrypted local snapshots, and sanitized problem log export (`mipo-desktop.log` with paths, tokens, JWTs, and emails stripped).

### 2. Task Center & Anti-Skip Lifecycle Guard
- **Structured Step Progress (`task_begin` / `task_record` / `task_finish`)**: Tracks ownership per AI tool, step checklists, completion ratios, and learned experience takeaways.
- **Needs-Review Protection**: Prevents unverified auto-completion when an agent switches tasks or closes a session without finishing; moves incomplete work into a "Needs Review" queue instead of falsely marking it passed.
- **Automated Task Watchers (`task_watch`)**: Supports declarative `http_json`, `file_condition`, `git_condition`, `process_exit`, and `deadline_checkin` background monitors (with built-in SSRF checks).
- **Native Hook Guards (`UserPromptSubmit` / `PreToolUse` / `Stop`)**: Configurable `smart`, `strict`, and `remind_only` anti-skip policies ensure connected coding agents initialize and close tasks reliably, with explicit human confirmation whenever MIPO is disconnected.

### 3. Local MCP Gateway & Agent Management
- **Embedded Streamable HTTP MCP Server (`127.0.0.1:27645/mcp`)**: Exposes local memory, task, skill, dev-radar, and app-control tools over loopback without external network access.
- **One-Click Agent Config Sync**: Automatically installs and updates MIPO MCP endpoints, rules (`MEMORY.md`, `.cursor/rules/mipo-memory.mdc`), and safety hooks across supported AI clients.
- **Per-Agent Permissions Workbench & Global Execution Rules**: Granular Master-Detail controls for per-agent memory scoping, sub-app execution mode (`isolated` vs. `direct`), and AI Operation Zone isolation (`pause` / `resume` / `stop`).

### 4. Developer Tools — Git Branch Radar & Work Summary
- **Unlimited Local Git & Windows WSL Branch Radar**: Scans local Git and WSL repositories (with zero repo-count caps), tracks unmerged branches against configurable baseline branches, runs conflict pre-checks, and performs one-click safe merges.
- **Dev Work Summary**: Aggregates daily/weekly multi-repo commits, active tasks, and engineering progress across projects.

### 5. Local Skills & Generic `.mipoapp` Plugin Runtime / SDK
- **Sandboxed Plugin Runtime**: Installs, launches, and manages standalone or embedded `.mipoapp` desktop plugins with system tray minimize and independent window lifecycle controls.
- **5-Tier Trust & Sidecar Security**:
  - Strict environment variable allowlisting (never leaks `AWS_*`, `GITHUB_TOKEN`, SSH keys, AI API keys, or session tokens to sidecars).
  - Canonical sandbox containment blocking `../` traversal and symlink escapes.
  - SHA-256 binary approval for third-party native sidecars.
- **Plugin SDK (`frontend-qt/apps/_devkit/sdk`)**: Build custom plugins using **C++**, **Rust**, or **TypeScript/QML** with `window.mipo` / `MipoAppContext` bridges.

### 6. Offline Ed25519 Entitlement Engine
- Multi-key Ed25519 signature verification supporting extensible Schema v1/v2 entitlements (per-app, bundle, perpetual, timed, and device-bound licenses) with graceful offline operation and zero mandatory locks.

---

## Open Core vs. Official Full Build

| Capability Area | MIPO Open Core (`mipo-ai/mipo`) | Official Full Build (`mipo-desktop`) |
| --- | --- | --- |
| Local Encrypted Vault, Nebula Graph, Tasks, Hook Guards | Included (Apache-2.0) | Included |
| Local MCP Server, Agent Management, Branch Radar, Skills | Included (Apache-2.0) | Included |
| Generic `.mipoapp` Plugin Runtime, Isolation & SDKs | Included (Apache-2.0) | Included |
| Ed25519 Offline License Verifier | Included (Apache-2.0) | Included |
| 14 Official Sub-Apps & Dedicated Native Sidecars | Excluded (Proprietary) | Included / Installable |
| Official App Store, Cloud Sync (`msync`), Remote Desktop, Admin Console | Excluded (Proprietary) | Included |

Commercial add-on modules remain closed-source in the official distribution. Users can unlock official commercial add-ons via **FlyEnv-style sponsorship** or **community contributions** (merged Pull Requests, original technical articles, or tutorial videos) — see [https://mipo.aivora.win/buy.html](https://mipo.aivora.win/buy.html) or the Authorization tab inside the desktop app.

---

## Download or Build from Source

If you just want to run MIPO without compiling, grab prebuilt installers for **macOS (Apple Silicon / Intel), Windows x64, and Linux x64** from:
- Website: [https://mipo.aivora.win/#downloads](https://mipo.aivora.win/#downloads)
- GitHub Releases: [https://github.com/mipo-ai/mipo/releases](https://github.com/mipo-ai/mipo/releases)

### Prerequisites (Building Open Core from Source)
- CMake >= 3.21, Ninja (recommended)
- C++17 compiler (Clang / MSVC / GCC)
- Qt 6.8+ (`Core`, `Gui`, `Qml`, `Quick`, `QuickControls2`, `Network`, `Concurrent`, `Widgets`, `Svg`, `QuickTest`)
- Rust 1.90+ (`cargo`, `rustc`)
- Node.js 20+ (for QML/i18n/security test suites)

### Configure & Build (`opensource-core` default)

The Open Core repository defaults cleanly to `opensource-core` (no commercial credentials, backend, or proprietary sub-apps required):

```bash
cmake -S frontend-qt -B build -G Ninja -DMIPO_BUILD_TARGET=opensource-core
cmake --build build --parallel
```

### Run Tests

```bash
# Rust host service (defaults to opensource-core in OSS repo)
cargo test --locked --manifest-path frontend-qt/service/Cargo.toml --bin mipo-ai-host -- --test-threads=1

# QML / i18n / security JS test suite
node --test "frontend-qt/tests/"*.test.mjs

# Qt CTest targets (offscreen UI/unit tests)
ctest --test-dir build --output-on-failure
```

---

## Contributing, Security & License

- **Contributing**: See [CONTRIBUTING.md](CONTRIBUTING.md)
- **Architecture & Plugin SDK Docs**: See [docs/architecture.md](docs/architecture.md) and [docs/plugin-sdk.md](docs/plugin-sdk.md)
- **Security Policy**: See [SECURITY.md](SECURITY.md)

Copyright (c) 2026 chao Tian.

Licensed under the [Apache License, Version 2.0](LICENSE). See [NOTICE](NOTICE) and [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md) for attributions.
