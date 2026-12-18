<div align="center">

<img src="docs/assets/mipo-logo.png" width="96" alt="MIPO Logo" />

# MIPO HUB — Open Core

**Local-First Encrypted AI Memory, Task Orchestration, Local MCP Gateway & `.mipoapp` Desktop Runtime**

[English](README.md) · [简体中文](README.zh-CN.md)

[![Official Website](https://img.shields.io/badge/Website-Official_Home-2563eb?style=for-the-badge)](https://mipo.aivora.win)
[![License](https://img.shields.io/badge/License-Apache--2.0-10b981?style=for-the-badge)](LICENSE)
[![Stack](https://img.shields.io/badge/Qt_6_%2B_Rust-Native_Desktop-6366f1?style=for-the-badge)](#download-or-build-from-source)
[![Platforms](https://img.shields.io/badge/macOS_%7C_Windows_%7C_Linux-Download-0f172a?style=for-the-badge)](https://github.com/mipo-ai/mipo/releases)
[![QQ Group](https://img.shields.io/badge/QQ_Group-1138175054-0ea5e9?style=for-the-badge)](#official-website--community)

<br />

<img src="docs/assets/app-platform-home.png" alt="MIPO Platform Home Desktop Screenshot (Liquid Glass Dark)" width="100%" />

</div>

---

## Real Desktop App Screenshots

> All screenshots below are captured directly from the live Qt 6 MIPO HUB Desktop application.

### 1. Customizable Platform Home (`Liquid Glass` Default & `Light Dynamic Island + Dock`)
Opens onto a focused **Platform Home** showing localhost MCP Gateway status (`127.0.0.1:27645`), connected AI tools, built-in **AI Memory** with live 3D nebula preview, Git Branch Radar, Task Pulse, and 12 curated sub-apps (see hero screenshot above). Switch between **10 live dark/light themes × 7 workspace layouts** anytime in Settings (below: **Light Mode + Dynamic Island & Floating Dock**):

<p align="center">
  <img src="docs/assets/app-home-dock-light.png" alt="MIPO Platform Home Light Mode with Floating Dock" width="96%" />
</p>

### 2. 3D Memory Nebula & Encrypted Cross-Agent Memory (`AI Memory`)
Unifies preferences, architectural decisions, debugging lessons, tasks, and evidence across **Claude Code, Codex CLI, Cursor, Antigravity, WorkBuddy**, and more — persisted locally with **AES-256-GCM + SQLCipher** zero-plaintext encryption and visualized in an interactive Qt Quick 3D graph:

<p align="center">
  <img src="docs/assets/app-memory-nebula.png" alt="MIPO 3D Memory Nebula Screenshot" width="96%" />
</p>

### 3. Agent Management & Local MCP Control Hub
Inspect all connected AI tools, Memory / Control / Apps MCP channel counts, device statuses, and global execution guardrails (`Pause` / `Resume` / `Stop`) from one clean control hub:

<p align="center">
  <img src="docs/assets/app-agent-mcp.png" alt="MIPO Agent and MCP Control Hub Screenshot" width="96%" />
</p>

### 4. App Market (`17 Official Sub-Apps`, 100% Free & Apache-2.0)
**Zero 90-day trial lockouts and zero per-sub-app fees.** All 17 official sub-apps (**Browser, DevProxy Launcher, Device Emulator, Cloud GPU Workshop, Remote Desktop, AppGuard, Concat Video Editor, Design Studio, Load Test, MindMap, MIPO Terminal, Photo Editor, Sniffer, SolidCraft 3D CAD, Full-Stack DevStack, Open Source App Store, StreamTV** plus **openIDE**) and **14 Rust sidecars** ship under Apache-2.0:

<p align="center">
  <img src="docs/assets/app-market.png" alt="MIPO HUB App Market 2-Column Bento Screenshot" width="96%" />
</p>

#### Official Sub-Apps Open-Source Attribution & Technical References

| Sub-App (`ID`) | Sidecar Binary | Open-Source References & Core Dependencies | License |
| --- | --- | --- | --- |
| **MIPO DevStack (`mipo.devstack`)** | `mipo-sidecar-devstack` | Inspired by **[FlyEnv](https://github.com/xpf0000/FlyEnv)**; Pure-Rust `rcgen`, `reqwest`, `flate2`/`tar`/`zip` | Apache-2.0 / MIT |
| **MIPO OpenStore (`mipo.openstore`)** | `mipo-sidecar-openstore` | Inspired by **[Komi Store](https://github.com/komi-store/komi-store)** (renamed successor of `Github-Store`) + **[Obtainium](https://github.com/ImranR98/Obtainium)** JSON schema | Apache-2.0 |
| **MIPO StreamTV (`mipo.streamtv`)** | `mipo-sidecar-streamtv` | Inspired by **[PandaTv](https://github.com/7788dev/PandaTv)**; `hls.js` + HTML5 Canvas danmu for user-configured M3U/TXT/TVBox sources | Apache-2.0 / MIT |
| **openIDE (`mipo.openide`)** | `mipo-sidecar-openide` | Adapted from **[OpenIDEA](https://github.com/l0ng-ai/openidea)** (JetBrains IntelliJ Platform & `microsoft/vscode-loc`) | Apache-2.0 |
| **Remote Desktop (`mipo.remote`)** | `mipo-sidecar-remote` | References multi-mode remote desktop & relay patterns from **[RustDesk](https://github.com/rustdesk/rustdesk)**, written cleanly with Rust `tungstenite` / `x11rb` | Apache-2.0 |
| **Concat Video Editor (`mipo.concat`)** | `mipo-sidecar-concat` | Qt Quick timeline + sandboxed user-installed **FFmpeg** CLI | Apache-2.0 |
| **Browser (`mipo.browser`)** | In-process | Qt WebEngine (macOS/Linux) & Microsoft Edge WebView2 SDK (Windows, BSD-3-Clause) | Apache-2.0 |
| **Device Studio (`mipo.emulator`)** | `mipo-sidecar-emulator` | Orchestrates local Android SDK (`adb`/`emulator`), HarmonyOS HDC, and Apple `xcrun simctl` | Apache-2.0 |
| **MIPO Terminal (`mipo.netcatty`)** | `mipo-sidecar-netcatty` | Qt Quick terminal canvas + Rust SSH2/SFTP & serial subprocess driver | Apache-2.0 |
| **DevProxy (`mipo.devproxy`)** | `mipo-sidecar-devproxy` | System proxy probe + isolated browser/IDE process env injection | Apache-2.0 |
| **AppGuard (`mipo.appguard`)** | `mipo-sidecar-appguard` | Local filesystem & process access compliance monitor | Apache-2.0 |
| **Cloud GPU Workshop (`mipo.gcompute`)** | `mipo-sidecar-gcompute` | Async Rust tunnel & GPU compute workspace bridge | Apache-2.0 |
| **Load Test (`mipo.loadtest`)** | `mipo-sidecar-loadtest` | Rust `tokio` + `reqwest` concurrent HTTP/WS load generator | Apache-2.0 |
| **Network Sniffer (`mipo.sniffer`)** | `mipo-sidecar-sniffer` | Local HTTP/HTTPS traffic inspection & replay workbench | Apache-2.0 |
| **SolidCraft 3D (`mipo.solidcraft`)** | `mipo-sidecar-solidcraft` | Qt Quick 3D + Rust parametric CSG solid geometry engine | Apache-2.0 |
| **Design (`mipo.design`)** | Pure QML (no sidecar) | Native Qt Quick / Canvas vector UI & prototype studio | Apache-2.0 |
| **MindMap (`mipo.mindmap`)** | Pure QML (no sidecar) | Native Qt Quick / Canvas outline & mind-map studio | Apache-2.0 |
| **Photo Editor (`mipo.photo`)** | Pure QML (no sidecar) | Native Qt Quick image cropping, color filters & export tool | Apache-2.0 |

### 5. Settings — `10 Visual Themes` × `7 Home Layouts`
Appearance themes and Platform Home layouts live in dedicated Settings panels, updating window chrome, card geometry, borders, and 3D Nebula tokens in real time:

<p align="center">
  <img src="docs/assets/app-settings-themes.png" alt="MIPO Settings 10 Visual Themes Screenshot" width="96%" />
</p>

---

## Official Website & Community (`https://mipo.aivora.win`)

Visit **[https://mipo.aivora.win](https://mipo.aivora.win)** (10 languages supported) and connect via our two official community channels: **GitHub** ([`mipo-ai/mipo`](https://github.com/mipo-ai/mipo)) and **QQ Group `1138175054`**.

### Official Site Map

| Page | URL | What You Can Find |
| --- | --- | --- |
| **Home & Downloads** | [https://mipo.aivora.win](https://mipo.aivora.win) | Product overview, platform installers, checksums, and community links |
| **User Guide** | [https://mipo.aivora.win/guide.html](https://mipo.aivora.win/guide.html) | Step-by-step onboarding, token-saving workflows, and sub-app walkthroughs |
| **Docs & FAQ** | [https://mipo.aivora.win/docs.html](https://mipo.aivora.win/docs.html) | MCP connection setup for 9+ AI tools and macOS/Windows trust tips |
| **Sponsor & Entitlements** | [https://mipo.aivora.win/buy.html](https://mipo.aivora.win/buy.html) | Free local core guarantee plus sponsorship & contribution pathways |
| **Self-Hosting Overview** | [https://mipo.aivora.win/selfhost.html](https://mipo.aivora.win/selfhost.html) | Team self-hosted deployment and offline bundle guide |
| **Privacy & Security** | [https://mipo.aivora.win/privacy.html](https://mipo.aivora.win/privacy.html) | Local encryption model and data privacy policy |

---

## What is MIPO?

When you switch between **Claude Code, Codex CLI, Cursor, Antigravity, WorkBuddy, Windsurf, Trae, Cline, or OpenCode**, project context, conventions, debugging lessons, and task states get trapped in isolated chat histories.

**MIPO** unifies them with a **local-first encrypted memory vault and MCP hub** running directly on your machine:

- **One shared memory across all AI agents** with automatic deduplication and `source_agent` attribution.
- **Forever free Open Core (Apache-2.0)** — no mandatory account, no cloud requirement, and no 90-day trial lockout.
- **Complete local developer workbench** combining encrypted knowledge, structured task anti-skip guardrails, Git/WSL Branch Radar, and a sandboxed `.mipoapp` desktop plugin runtime.

---

## System Architecture

<p align="center">
  <img src="docs/assets/architecture.svg" alt="MIPO Open Core Architecture Diagram" width="100%" />
</p>

---

## Core Capabilities (100% Free & Open Source, Apache-2.0)

### 1. Encrypted Local AI Memory & Nebula Graph
- **Zero-Plaintext Local Vault**: Uses **AES-256-GCM** authenticated encryption and **SQLCipher** (Argon2id recovery passphrase & OS Keychain wrapping) to protect memories, tasks, attachments, and local backups on disk.
- **Structured Knowledge Categories**: Capture preferences, project facts, architectural decisions, debugging experiences, skills, evidence links, and review queues — always accessible offline.
- **Interactive Nebula Graph**: Visualizes connections across memories, projects, and topics right inside Qt Quick.
- **Vault Portability & Sanitized Log Export**: One-click vault relocation, encrypted backup/restore, and automatic credential/path redaction when previewing or sending problem logs (`mipo-desktop.log`).

### 2. Task Center & Anti-Skip Lifecycle Guard
- **Structured Step Progress (`task_begin` / `task_record` / `task_finish`)**: Tracks agent ownership, step checklists, completion ratios, and learned experience takeaways.
- **"Needs Review" Safety State**: Prevents unverified auto-completion when an agent switches tasks or closes an MCP session mid-flight; incomplete tasks move safely into Needs Review without falsifying step states.
- **Background Condition Watchers (`task_watch`)**: Supports `http_json`, `file_condition`, `git_condition`, `process_exit`, and `deadline_checkin` background probes with SSRF protection.
- **Native Hook Guardrails (`UserPromptSubmit` / `PreToolUse` / `Stop`)**: Configurable `smart`, `strict`, and `remind_only` modes prevent agents from silently skipping task tracking, with explicit user confirmation whenever MIPO is disconnected.

### 3. Local MCP Gateway & Agent Management
- **Loopback Streamable HTTP MCP Server (`127.0.0.1:27645/mcp`)**: Serves memory, task, skill, dev-radar, and local control tools over localhost with zero external network calls.
- **One-Click Multi-Agent Sync**: Configures MCP connections, rule files (`MEMORY.md`, `.cursor/rules/mipo-memory.mdc`), and execution hooks across supported AI clients.
- **Per-Agent Permissions & Global Execution Rules**: Master-Detail workbench controlling per-agent memory access, `isolated` vs. `direct` task ownership, sub-app permissions, and AI Operation Zone isolation (`pause` / `resume` / `stop`).

### 4. Developer Tools — Git Branch Radar & Work Summary
- **Unlimited Local Git & Windows WSL Branch Radar**: Scans local Git and WSL repositories with zero repo caps, tracks unmerged branches against baselines, runs conflict pre-checks, and executes one-click safe merges.
- **Work Summary**: Summarizes multi-repo Git commits, tasks, and engineering milestones automatically.

### 5. Customizable Platform Home (10 Skins × 7 Layouts), 17 Official Sub-Apps, 14 Sidecars & `.mipoapp` SDK
- **Universal Plugin Harness & Customizable Home (`v4.5.1`)**: Starts on a streamlined Platform Home highlighting **AI Memory** (with a live 3D nebula preview) and 12 top sub-apps, now powered by a reversible microkernel **Plugin Center** (located directly after Skill Market in top-level navigation): toggle showcase plugins (Quick Notes widget, Cyber Neon dynamic theme, Cline/Roo agent adapters) and installed sub-apps, switch workspace profiles (`standard`, `minimal_memory`, `developer_harness`), export/import `mipo.profile.json`, or create live plugins in **Creator Mode** (`docs/plugin-harness.md`). Customize **10 live dark/light visual skins** plus plugin themes and **7 workspace layouts** alongside upgraded 2-column Bento Skill & App Markets.
- **Full Sub-App & Sidecar Source Open**: All 17 built-in/official `.mipoapp` sub-apps (`mipo.*`, plus `openIDE`) and all 14 Rust sidecars (`frontend-qt/sidecars/`) are included under Apache-2.0 with zero per-app fees.
- **Standalone & Embedded App Windows**: Installs, manages, and minimizes plugins cleanly into the system tray.
- **5-Tier Trust & Sidecar Sandbox Security**:
  - Strict subprocess environment allowlisting (strips `AWS_*`, `GITHUB_TOKEN`, SSH keys, AI keys, and session tokens).
  - Canonical sandbox containment blocking `../` traversal and symlink escapes.
  - SHA-256 bound user approval for third-party native executables.
- **Multi-Language Plugin SDK (`frontend-qt/apps/_devkit/sdk`)**: Author `.mipoapp` plugins using **C++**, **Rust**, or **TypeScript/QML**.

### 6. Offline Ed25519 Entitlement Engine
- Multi-key Ed25519 signature verification supporting Schema v1/v2 entitlements (per-app, bundle, perpetual, timed, and device-bound) with zero effect on free local features when offline.

---

## Download or Build from Source

Grab prebuilt installers for **macOS (Apple Silicon / Intel), Windows x64, and Linux x64** from:
- Official Website: [https://mipo.aivora.win/#downloads](https://mipo.aivora.win/#downloads)
- GitHub Releases: [https://github.com/mipo-ai/mipo/releases](https://github.com/mipo-ai/mipo/releases)

### Prerequisites (Building Open Core from Source)
- CMake >= 3.21, Ninja (recommended)
- C++17 compiler (Clang / MSVC / GCC)
- Qt 6.8+ (`Core`, `Gui`, `Qml`, `Quick`, `QuickControls2`, `Network`, `Concurrent`, `Widgets`, `Svg`, `QuickTest`)
- Rust 1.90+ (`cargo`, `rustc`)
- Node.js 20+ (for QML/i18n/security JS test suites)

### Configure & Build (`opensource-core` default)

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

# Qt CTest targets
ctest --test-dir build --output-on-failure
```

---

## Contributing, Security & License

- **Contributing**: [CONTRIBUTING.md](CONTRIBUTING.md)
- **Architecture & Plugin SDK**: [docs/architecture.md](docs/architecture.md) · [docs/plugin-sdk.md](docs/plugin-sdk.md)
- **Security Policy**: [SECURITY.md](SECURITY.md)

Copyright (c) 2026 chao Tian.

Licensed under the [Apache License, Version 2.0](LICENSE). See [NOTICE](NOTICE) and [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md) for attributions.
