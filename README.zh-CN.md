# MIPO — Open Core 开源核心版

[English](README.md) | [简体中文](README.zh-CN.md)

**本地优先、端到端加密的跨 AI 工具共享记忆、任务编排、本地 MCP 网关、开发者效率工作台与沙箱化 `.mipoapp` 桌面插件运行时**，基于 **Qt 6 (C++/QML)** 与 **Rust** (`mipo-ai-host`) 构建。

---

## 官方网站与常用入口

- **MIPO 官方网站**：[https://mipo.aivora.win](https://mipo.aivora.win)
- **全平台安装包下载（macOS / Windows / Linux）**：[官网下载专区](https://mipo.aivora.win/#downloads) · [GitHub Releases](https://github.com/mipo-ai/mipo/releases)
- **使用手册与 MCP 接入指南**：[https://mipo.aivora.win/docs.html](https://mipo.aivora.win/docs.html)
- **赞赏支持与开源贡献兑换授权**：[https://mipo.aivora.win/buy.html](https://mipo.aivora.win/buy.html)
- **私有部署说明**：[https://mipo.aivora.win/selfhost.html](https://mipo.aivora.win/selfhost.html)
- **隐私与安全白皮书**：[https://mipo.aivora.win/privacy.html](https://mipo.aivora.win/privacy.html)

---

## MIPO 解决什么问题？

当你同时使用 **Claude Code、Codex CLI、Cursor、Antigravity、WorkBuddy、Windsurf、Trae、Cline、OpenCode** 等多个 AI 编程与效率助手时，个人偏好、项目架构决策、避坑经验和任务进度往往分散在互不互通的对话里。

**MIPO** 在本机运行一套**本地优先的加密记忆库与 MCP 中枢**，让所有 AI 工具共享同一套持久上下文：

- **跨 AI 工具共享记忆与协作**：统一写入、自动去重、清晰标注写入来源 Agent 与主机。
- **永久免费、免登录、离线可用**：已彻底取消 90 天强制限制，不强制登录账号、不强制联网即可长期使用全部 Open Core 核心能力（Apache-2.0）。
- **不止于记忆**：内置结构化任务生命周期防漏护栏、Git / Windows WSL 需求分支雷达、开发工作总结与隔离沙箱式 `.mipoapp` 子应用运行时。

---

## 核心功能一览（Apache-2.0 永久免费）

### 1. 本机加密 AI 记忆库与 3D 星云图谱
- **零明文落盘存储**：采用 **AES-256-GCM** 认证加密与 **SQLCipher**（支持 Argon2id 恢复口令与系统钥匙串保护），本地记忆、任务、附件和快照均密文保存。
- **结构化知识沉淀**：沉淀用户偏好、项目事实、技术决策、踩坑经验、本地 Skill、证据与审查列表，离线状态立即可查。
- **星云知识图谱**：直观浏览记忆节点、项目分支与主题关联。
- **自由迁移与脱敏日志**：支持随时更换本机金库存储路径、导入导出加密快照，并在设置页预览、复制或手动发送自动脱敏的诊断日志（`mipo-desktop.log`，自动抹除本机路径、Token、JWT 与邮箱）。

### 2. 任务中心与防 AI 跳过生命周期护栏
- **结构化步骤与真实进度（`task_begin` / `task_record` / `task_finish`）**：按 AI 工具追踪归属、拆解步骤清单、实时完成百分比与经验总结。
- **「待确认」防误判保护**：AI 切换任务或断开会话但未正式完成时，系统不再擅自标为已完成，而是保留真实步骤进度并转入「待确认」队列，防止漏做或伪完成。
- **智能后台条件盯守（`task_watch`）**：支持 `http_json`、`file_condition`、`git_condition`、`process_exit`、`deadline_checkin` 五类条件探测器（内置 SSRF 校验）。
- **原生 Hook 防跳过护栏（`UserPromptSubmit` / `PreToolUse` / `Stop`）**：提供 `smart` / `strict` / `remind_only` 模式约束 AI 工具先建任务再改动文件；当 MIPO 断开连接时暂停放行并给出排查指南，由用户明确确认后才允许继续或等待重连。

### 3. 本地 MCP 网关与 Agent 管理
- **内置 Streamable HTTP MCP 服务端（`127.0.0.1:27645/mcp`）**：为本机接入的各类 AI 工具提供记忆、任务、分支雷达、Skill 与应用协同工具。
- **一键多端规则 / MCP / Hook 同步**：支持为 Claude Code、Codex、Cursor、WorkBuddy 等主流 AI 工具一键写入与更新规则（`MEMORY.md`、`.cursor/rules/mipo-memory.mdc`）、MCP 配置与安全 Hook。
- **分 Agent 权限工作台与全局安全规则**：主从左右分栏管理每个 AI 工具的记忆读写范围、子应用控制权、`isolated / direct` 任务模式与 AI 独立操作区（暂停 / 恢复 / 急停）。

### 4. 开发者效率工具：Git 分支雷达 & 工作总结
- **不限仓库数量的 Git 与 Windows WSL 分支雷达**：同时纳管本地 Git 与 WSL 发行版仓库，实时追踪各分支相对基线分支的未合并提交、执行无感冲突预检与一键安全合并。
- **开发工作总结**：按项目、提交与任务自动生成每日 / 阶段工程工作总结。

### 5. 本地 Skill 与通用 `.mipoapp` 插件运行时 / SDK
- **独立 / 内嵌多形态应用窗口**：支持通用 `.mipoapp` 插件的安装、卸载、独立窗口弹出与最小化缩入系统托盘。
- **5 级信任体系与沙箱安全隔离**：
  - 严格的子进程环境变量白名单（绝不向 Sidecar 透传 `AWS_*`、`GITHUB_TOKEN`、SSH 密钥、AI 密钥或会话凭证）。
  - 规范路径沙箱 containment，拦截 `../` 越权与软链接逃逸。
  - 第三方原生可执行文件强绑定 SHA-256 摘要的用户确认机制。
- **开发者插件 SDK（`frontend-qt/apps/_devkit/sdk`）**：提供 C++ / Rust / TypeScript 与 QML 通信桥接文档。

### 6. 离线 Ed25519 多密钥授权校验引擎
- 支持可拓展的 Schema v1/v2 授权模型（单应用、组合权益、永久买断、按期授权与设备绑定），服务端不可用时完全不影响本地免费功能与已激活离线授权。

---

## 开源核心版 vs 官方完整版对比

| 功能模块 | MIPO 开源核心版（`mipo-ai/mipo`） | 官方发布完整版（`mipo-desktop`） |
| --- | --- | --- |
| 本机加密记忆、星云图谱、任务中心、防跳过护栏 | 完整开源（Apache-2.0） | 包含 |
| 本地 MCP 网关、Agent 管理、分支雷达、工作总结、本地 Skill | 完整开源（Apache-2.0） | 包含 |
| 通用 `.mipoapp` 运行时、安全沙箱、插件 SDK | 完整开源（Apache-2.0） | 包含 |
| Ed25519 离线多密钥授权引擎 | 完整开源（Apache-2.0） | 包含 |
| 14 个官方商业子应用源码及专属 Sidecar | 闭源 | 内置 / 应用商店安装 |
| 官方应用商店、多端云同步（`msync`）、远程控制、运营后台 | 闭源 | 包含 |

官方商业子应用与云端增值能力采用 **FlyEnv 风格的赞赏支持 / 开源贡献兑换授权**机制：欢迎通过提交高质量 PR、原创技术文章或评测视频免费兑换官方授权，详见官网 [https://mipo.aivora.win/buy.html](https://mipo.aivora.win/buy.html) 或客户端内「设置 → 授权管理」。

---

## 直接下载或从源码编译

如果你只是想直接使用 MIPO 桌面端（无需自己搭建编译环境），可直接从官网或 GitHub Releases 下载 **macOS（Apple Silicon / Intel）、Windows x64 与 Linux x64** 预编译安装包：
- 官方网站：[https://mipo.aivora.win/#downloads](https://mipo.aivora.win/#downloads)
- GitHub Releases：[https://github.com/mipo-ai/mipo/releases](https://github.com/mipo-ai/mipo/releases)

### 源码构建环境要求（`opensource-core`）
- CMake >= 3.21、Ninja（推荐）
- C++17 编译器（Clang / MSVC / GCC）
- Qt 6.8+（`Core`、`Gui`、`Qml`、`Quick`、`QuickControls2`、`Network`、`Concurrent`、`Widgets`、`Svg`、`QuickTest`）
- Rust 1.90+（`cargo`、`rustc`）
- Node.js 20+（用于 QML / 国际化 / 安全静态测试）

### 配置与编译

开源仓库默认构建 `opensource-core`，无需任何闭源依赖、私有服务器或商业凭据：

```bash
cmake -S frontend-qt -B build -G Ninja -DMIPO_BUILD_TARGET=opensource-core
cmake --build build --parallel
```

### 运行测试

```bash
# Rust 本地宿主服务测试（默认 opensource-core）
cargo test --locked --manifest-path frontend-qt/service/Cargo.toml --bin mipo-ai-host -- --test-threads=1

# QML / i18n / 安全规则 JS 测试集
node --test "frontend-qt/tests/"*.test.mjs

# Qt CTest 套件
ctest --test-dir build --output-on-failure
```

---

## 参与贡献、安全与开源协议

- **贡献指南**：见 [CONTRIBUTING.md](CONTRIBUTING.md)
- **架构与插件开发文档**：见 [docs/architecture.md](docs/architecture.md) 与 [docs/plugin-sdk.md](docs/plugin-sdk.md)
- **安全响应政策**：见 [SECURITY.md](SECURITY.md)

Copyright (c) 2026 chao Tian.

依据 [Apache License, Version 2.0](LICENSE) 开源许可发布；署名与第三方依赖声明详见 [NOTICE](NOTICE) 与 [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md)。
