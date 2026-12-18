<div align="center">

<img src="docs/assets/mipo-logo.png" width="96" alt="MIPO Logo" />

# MIPO HUB — Open Core 开源核心版

**本地优先的跨 AI 工具共享加密记忆、任务防漏编排、本地 MCP 网关与 `.mipoapp` 桌面插件运行时**

[English](README.md) · [简体中文](README.zh-CN.md)

[![官方网站](https://img.shields.io/badge/官方网站-前往官网-2563eb?style=for-the-badge)](https://mipo.aivora.win)
[![开源协议](https://img.shields.io/badge/License-Apache--2.0-10b981?style=for-the-badge)](LICENSE)
[![技术栈](https://img.shields.io/badge/Qt_6_%2B_Rust-原生桌面端-6366f1?style=for-the-badge)](#直接下载与从源码编译)
[![支持平台](https://img.shields.io/badge/macOS_%7C_Windows_%7C_Linux-下载安装包-0f172a?style=for-the-badge)](https://github.com/mipo-ai/mipo/releases)
[![QQ 交流群](https://img.shields.io/badge/QQ群-1138175054-0ea5e9?style=for-the-badge)](#官方网站与社区)

<br />

<img src="docs/assets/app-platform-home.png" alt="MIPO 平台首页真实软件截图（液态玻璃深色工作台）" width="100%" />

</div>

---

## 真实软件界面预览（MIPO HUB Desktop）

> 以下所有截图均由 MIPO HUB Qt 6 原生桌面端真实窗口直接抓取。

### 1. 平台首页工作台（液态玻璃·默认工作台 & 灵动岛浅色模式）
默认进入**液态玻璃·悬浮视界**平台首页：顶部实时显示本机 MCP 网关状态（`127.0.0.1:27645`）与已接入 AI 工具数，居中置顶系统自带 **AI 记忆** 卡片（带实时 3D 星云预览），配合 Git 分支雷达、自动化任务脉搏与精选 **12 款开源子应用**（完整图见上方主图）；也可在设置中随时切换 **10 套实时视觉皮肤 × 7 种工作台布局**（下图为 **浅色模式 + 灵动岛悬浮 Dock 布局**）：

<p align="center">
  <img src="docs/assets/app-home-dock-light.png" alt="MIPO 平台首页（浅色灵动岛与悬浮 Dock 布局）" width="96%" />
</p>

### 2. 3D 记忆星云与跨工具长期记忆（AI 记忆核心应用）
统一沉淀 **Claude Code、Codex CLI、Cursor、Antigravity、WorkBuddy** 等跨 AI 工具的偏好、决策、调试经验、任务与证据，本机 **AES-256-GCM + SQLCipher** 零明文加密落盘，并在 Qt Quick 3D 画布中直观探索知识脉络：

<p align="center">
  <img src="docs/assets/app-memory-nebula.png" alt="MIPO HUB AI 记忆 3D 星云图谱真实截图" width="96%" />
</p>

### 3. Agent 管理与本地 MCP 协同中枢
统一管理本机接管的所有 AI 工具、Memory / Control / Apps MCP 通道分布、关联设备状态，以及 AI 操作区全局运行规则（支持一键暂停 / 恢复 / 急停）：

<p align="center">
  <img src="docs/assets/app-agent-mcp.png" alt="MIPO Agent 与 MCP 管理界面真实截图" width="96%" />
</p>

### 4. 应用市场（17 款 Apache-2.0 官方子应用永久免费免登录）
**已彻底取消 90 天强制限制与全部子应用单独收费**——包含 **浏览器、开发代理启动器、设备模拟器、云端算力工坊、远程桌面、应用守护、Concat 视频剪辑、设计、压测工具、思维导图、MIPO 终端、图片编辑、抓包工具、三维建模、全栈环境工坊、开源软件商店、星幕影院**（以及独立适配的 **openIDE**）与 **14 个 Rust Sidecar** 在内的完整插件生态均随主仓开源且免登录即装即用：

<p align="center">
  <img src="docs/assets/app-market.png" alt="MIPO HUB 应用市场双列 Bento 界面真实截图" width="96%" />
</p>

#### 官方子应用开源项目与技术参考一览

| 子应用 (`ID`) | 后端进程 | 参考开源项目与核心技术依赖 | 开源协议 |
| --- | --- | --- | --- |
| **全栈环境工坊 (`mipo.devstack`)** | `mipo-sidecar-devstack` | 架构与体验参考 **[FlyEnv](https://github.com/xpf0000/FlyEnv)**；集成 Pure-Rust `rcgen` 证书、`reqwest`、`flate2`/`tar`/`zip` 与系统包管理器 | Apache-2.0 / MIT |
| **开源软件商店 (`mipo.openstore`)** | `mipo-sidecar-openstore` | 理念参考 **[Komi Store](https://github.com/komi-store/komi-store)**（原 `Github-Store` 官方升级版）并兼容 **[Obtainium](https://github.com/ImranR98/Obtainium)** JSON 清单 | Apache-2.0 |
| **星幕影院 (`mipo.streamtv`)** | `mipo-sidecar-streamtv` | 交互参考 **[PandaTv](https://github.com/7788dev/PandaTv)**；结合 `hls.js` 与 HTML5 Canvas 弹幕，支持 M3U/TXT/TVBox 用户自配源 | Apache-2.0 / MIT |
| **openIDE (`mipo.openide`)** | `mipo-sidecar-openide` | 基于 **[OpenIDEA](https://github.com/l0ng-ai/openidea)**（JetBrains IntelliJ Platform 与 `microsoft/vscode-loc` 中文词表）深度适配 | Apache-2.0 |
| **远程桌面 (`mipo.remote`)** | `mipo-sidecar-remote` | 参考 **[RustDesk](https://github.com/rustdesk/rustdesk)** 的多模式与中继控制思路，配合 Rust `tungstenite` / `x11rb` 独立实现 | Apache-2.0 |
| **Concat 视频剪辑 (`mipo.concat`)** | `mipo-sidecar-concat` | Qt Quick 多轨时间轴 + 本地受控调用用户本机 **FFmpeg** CLI | Apache-2.0 |
| **浏览器 (`mipo.browser`)** | 主程序内嵌 | Qt WebEngine（macOS / Linux）与 Microsoft Edge WebView2 SDK（Windows，BSD-3-Clause） | Apache-2.0 |
| **设备模拟器 (`mipo.emulator`)** | `mipo-sidecar-emulator` | 统一编排本机 Android SDK (`adb`/`emulator`)、HarmonyOS HDC 与 Apple `xcrun simctl` | Apache-2.0 |
| **MIPO 终端 (`mipo.netcatty`)** | `mipo-sidecar-netcatty` | Qt Quick 原生终端画布 + Rust SSH2 / SFTP 与串口子进程驱动 | Apache-2.0 |
| **开发代理 (`mipo.devproxy`)** | `mipo-sidecar-devproxy` | 系统代理探测与独立浏览器/CLI 进程环境变量隔离注入 | Apache-2.0 |
| **应用守护 (`mipo.appguard`)** | `mipo-sidecar-appguard` | 跨平台系统目录与进程访问合规审计工具 | Apache-2.0 |
| **云端算力工坊 (`mipo.gcompute`)** | `mipo-sidecar-gcompute` | Rust 异步通道与本地算力隧道管理工作台 | Apache-2.0 |
| **压测工具 (`mipo.loadtest`)** | `mipo-sidecar-loadtest` | Rust `tokio` + `reqwest` 高并发 HTTP/WebSocket 压测与延迟统计 | Apache-2.0 |
| **抓包工具 (`mipo.sniffer`)** | `mipo-sidecar-sniffer` | Rust 本地 HTTP/HTTPS 与接口流量分析调试面板 | Apache-2.0 |
| **三维建模 (`mipo.solidcraft`)** | `mipo-sidecar-solidcraft` | Qt Quick 3D + Rust 参数化实体与 CSG 几何引擎 | Apache-2.0 |
| **设计 (`mipo.design`)** | 无 Sidecar（纯 QML） | 原生 Qt Quick / Canvas 矢量原型画布 | Apache-2.0 |
| **思维导图 (`mipo.mindmap`)** | 无 Sidecar（纯 QML） | 原生 Qt Quick / Canvas 脑图与大纲布局引擎 | Apache-2.0 |
| **图片编辑 (`mipo.photo`)** | 无 Sidecar（纯 QML） | 原生 Qt Quick 图像裁剪、滤镜与导出工作台 | Apache-2.0 |

### 5. 设置中心：10 套实时皮肤 × 7 种工作台布局
外观皮肤与平台首页布局拆分为独立分类：10 套深浅双色视觉风格与 7 种工作台形态实时切换生效，同时作用于窗体配色、圆角边框与 3D 记忆星云图谱：

<p align="center">
  <img src="docs/assets/app-settings-themes.png" alt="MIPO 设置外观与主题 10 套视觉皮肤真实截图" width="96%" />
</p>

---

## 官方网站与社区（[`https://mipo.aivora.win`](https://mipo.aivora.win)）

欢迎访问 **MIPO HUB** 官方网站 **[https://mipo.aivora.win](https://mipo.aivora.win)**（支持 **10 种语言**），或加入仅有的两个官方社区渠道：**GitHub**（[`mipo-ai/mipo`](https://github.com/mipo-ai/mipo)）与 **QQ 交流群 `1138175054`**。官网提供全平台安装包下载（**macOS Apple Silicon / Intel**、**Windows x64**、**Linux x64**）、分步使用指南、MCP 多客户端接入教程与私有部署说明。

### 官网主要栏目导航

| 官网栏目 | 访问地址 | 页面内容说明 |
| --- | --- | --- |
| **官网首页与下载** | [https://mipo.aivora.win](https://mipo.aivora.win) | 产品核心介绍、全平台安装包下载、校验值与社区入口 |
| **使用指南（教程）** | [https://mipo.aivora.win/guide.html](https://mipo.aivora.win/guide.html) | 从零上手接入 AI 工具、省 Token 记忆规范与子应用实战 |
| **文档与常见问题** | [https://mipo.aivora.win/docs.html](https://mipo.aivora.win/docs.html) | Claude Code / Codex / Cursor / Antigravity 接入与信任提示排查 |
| **赞赏与授权** | [https://mipo.aivora.win/buy.html](https://mipo.aivora.win/buy.html) | 永久免费承诺，PR / 技术文章 / 视频贡献与赞赏授权兑换指引 |
| **私有部署说明** | [https://mipo.aivora.win/selfhost.html](https://mipo.aivora.win/selfhost.html) | 团队自建服务端与离线部署指南 |
| **隐私与安全声明** | [https://mipo.aivora.win/privacy.html](https://mipo.aivora.win/privacy.html) | 本地加密存储承诺与数据隐私政策 |

---

## MIPO 解决什么痛点？

当你同时使用 **Claude Code、Codex CLI、Cursor、Antigravity、WorkBuddy、Windsurf、Trae、Cline、OpenCode** 等多个 AI 工具时，偏好习惯、项目约定、排错经验和任务上下文往往散落在互不互通的聊天记录里，切换工具就要反复重新交代背景。

**MIPO** 在本机运行一套**端到端加密的本地共享记忆与 MCP 协同中枢**：

- **跨 AI 工具记忆互通**：自动去重与冲突检测，保留 `source_agent` 来源标注。
- **永久免费、免登录、无 90 天锁定**：核心功能全部开源（Apache-2.0），离线直接可用。
- **开发全流程工具集成**：融合加密知识库、任务防跳过护栏、Git / WSL 需求分支雷达与安全隔离的 `.mipoapp` 插件系统。

---

## 系统架构图

<p align="center">
  <img src="docs/assets/architecture.svg" alt="MIPO Open Core 系统架构图" width="100%" />
</p>

---

## 核心功能详细说明（Apache-2.0 永久免费）

### 1. 本机加密 AI 记忆库与 3D 星云图谱
- **零明文落盘存储**：采用 **AES-256-GCM** 认证加密与 **SQLCipher**（支持 Argon2id 恢复口令与系统钥匙串保护），本机记忆、任务、附件和快照均密文落盘。
- **结构化知识沉淀**：覆盖偏好、项目事实、架构决策、调试经验、本地 Skill、证据与待审查项，离线立即可用。
- **星云知识图谱**：在 Qt Quick 画布中直观展示记忆节点、项目分支与关键主题的关联脉络。
- **金库迁移与脱敏问题日志**：支持自定义本机保存目录、加密导入导出，以及在设置页一键生成、预览、复制并发送自动抹除路径/Token/JWT/邮箱的诊断日志（`mipo-desktop.log`）。

### 2. 任务中心与防 AI 跳过生命周期护栏
- **结构化步骤与进度（`task_begin` / `task_record` / `task_finish`）**：追踪不同 AI 工具归属、真实步骤完成状态与经验沉淀。
- **「待确认」防误判机制**：AI 切换任务或结束会话却未正式完成时，系统不再擅自标为通过，而是保留真实步骤转入「待确认」，杜绝遗漏。
- **智能后台条件盯守（`task_watch`）**：支持 `http_json`、`file_condition`、`git_condition`、`process_exit`、`deadline_checkin` 五类条件自动跟踪（内置 SSRF 防护）。
- **原生 Hook 防跳过护栏（`UserPromptSubmit` / `PreToolUse` / `Stop`）**：支持 `smart` / `strict` / `remind_only` 三种策略；若 MIPO 断开连接则明确提示排查步骤并等待用户确认是否继续。

### 3. 本地 MCP 网关与 Agent 管理
- **本地 Streamable HTTP MCP 服务端（`127.0.0.1:27645/mcp`）**：仅在本机回环端口提供记忆、任务、分支雷达、Skill 与协同工具。
- **一键多客户端配置同步**：自动写入和更新规则（`MEMORY.md`、`.cursor/rules/mipo-memory.mdc`）、MCP 地址与安全 Hook。
- **分 Agent 权限工作台与全局安全规则**：主从分栏细粒度配置每个 AI 工具的记忆读写、`isolated / direct` 任务模式与 AI 独立操作区（暂停 / 恢复 / 急停）。

### 4. 开发者工具：Git 分支雷达 & 工作总结
- **不限仓库数量的 Git 与 Windows WSL 分支雷达**：同时纳管本机与 WSL 仓库，自动识别未合并分支、基线差异、冲突预检与一键安全合并。
- **开发工作总结**：按项目、提交和任务自动梳理阶段开发总结。

### 5. 平台工作台、10 套主题皮肤 × 7 种布局、17 款开源子应用与 `.mipoapp` SDK
- **万物皆可插件与模块化工作台（`v4.5.1`）**：默认保持清爽的「液态玻璃·悬浮视界」平台首页（内置 `AI 记忆` + 精选 12 款子应用），并在「技能市场」之后的独立「插件中心」提供可逆插件微内核：统一编排已安装子应用、首页扩展卡、顶栏状态槽、动态视觉主题（如赛博霓虹）、扩展 Agent 适配器与 Fail-Open 生命周期 Hook，一键切换场景 Profile（默认工作台 / 极简纯记忆 / 极客全能工坊），支持导出/导入 `mipo.profile.json` 与 **Creator Mode 现场造插件**（详见 [`docs/plugin-harness.md`](docs/plugin-harness.md)）。同时内置 **10 套视觉皮肤**（支持插件动态追加）、**7 种工作台布局**与全局防遮挡悬浮提示系统。
- **子应用与 Sidecar 源码全量开放**：`frontend-qt/apps/mipo.*` 全部 **17 款官方子应用**（含 `openIDE` 适配）与 `frontend-qt/sidecars/` 全部 **14 个 Rust Sidecar** 按 Apache-2.0 随主仓一并开源免费使用，无子应用单独收费；技能市场与应用市场采用悬浮玻璃导航与双列 Bento 卡片网格。
- **独立弹窗与系统托盘最小化**：支持插件内嵌打开或独立窗口弹出，点击关闭最小化无缝缩入系统托盘。
- **5 级信任与安全沙箱**：
  - 子进程环境变量白名单（屏蔽 `AWS_*`、`GITHUB_TOKEN`、SSH 密钥、AI API Key 与会话令牌）；
  - 规范化沙箱路径检查（防 `../` 越权与软链接逃逸）；
  - 第三方原生 Sidecar 强绑定 SHA-256 指纹审批。
- **多语言插件 SDK（`frontend-qt/apps/_devkit/sdk`）**：支持使用 **C++**、**Rust** 或 **TypeScript / QML** 开发扩展插件。

### 6. 离线 Ed25519 多密钥授权引擎
- 支持可拓展的 Schema v1/v2 授权格式（单应用、组合权益、永久、按期、设备绑定），无网环境下完全不影响开源本地功能与已激活授权。

---

## 直接下载与从源码编译

### 直接下载安装包
- 官方网站：[https://mipo.aivora.win/#downloads](https://mipo.aivora.win/#downloads)
- GitHub Releases：[https://github.com/mipo-ai/mipo/releases](https://github.com/mipo-ai/mipo/releases)

### 源码构建环境要求（`opensource-core` 默认构建）
- CMake >= 3.21、Ninja（推荐）
- C++17 编译器（Clang / MSVC / GCC）
- Qt 6.8+（`Core`、`Gui`、`Qml`、`Quick`、`QuickControls2`、`Network`、`Concurrent`、`Widgets`、`Svg`、`QuickTest`）
- Rust 1.90+（`cargo`、`rustc`）
- Node.js 20+（运行 JS / QML / i18n 安全回归测试）

### 配置与编译

```bash
cmake -S frontend-qt -B build -G Ninja -DMIPO_BUILD_TARGET=opensource-core
cmake --build build --parallel
```

### 运行测试

```bash
# Rust 本地宿主服务测试（默认 opensource-core）
cargo test --locked --manifest-path frontend-qt/service/Cargo.toml --bin mipo-ai-host -- --test-threads=1

# QML / i18n / 安全规则测试集
node --test "frontend-qt/tests/"*.test.mjs

# Qt CTest 测试套件
ctest --test-dir build --output-on-failure
```

---

## 参与贡献、安全响应与开源协议

- **贡献指南**：[CONTRIBUTING.md](CONTRIBUTING.md)
- **架构与插件开发文档**：[docs/architecture.md](docs/architecture.md) · [docs/plugin-sdk.md](docs/plugin-sdk.md)
- **安全政策**：[SECURITY.md](SECURITY.md)

Copyright (c) 2026 chao Tian.

依据 [Apache License, Version 2.0](LICENSE) 开源许可发布；详细声明见 [NOTICE](NOTICE) 与 [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md)。
