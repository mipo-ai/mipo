# MIPO AI 自动化平台 · 官方安装包发布仓库

本仓库用于发布 **MIPO AI 自动化平台（MIPO AI Platform）** 的跨平台桌面安装包与校验清单。
源码研发与开发文档位于主代码仓库：**[rovdex-1/Nexora](https://github.com/rovdex-1/Nexora)**。

---

## 核心特性

- **AI 永久记忆与 3D 图谱**：端到端加密云端记忆（X25519 + AES-256-GCM），支持 3D 记忆星云与关系网络、今日回溯、审查队列与跨工具导入导出。
- **Agent 管理与 MCP 一键连接**：注册登录后可依据引导快速生成 MCP Token 并接入 Claude Code、Codex、Cursor、OpenCode、Gemini CLI、Windsurf 等 AI 编程工具。
- **应用中心与自研原生应用**：
  - **设计**：自研矢量画板、图层检查器、SVG / PNG / JSON 导出。
  - **思维导图**：支持多布局结构、主题配色、Markdown 大纲互转与 PNG 导出。
  - **图片编辑**：支持裁剪、旋转、光影调色、滤镜、一键去背景、文字水印与画笔标注。
  - **第三方开放规范（App Spec v2）**：支持外部开发者按规范构建 `.mipoapp` 应用并在应用中心校验、试运行与提交上架。
- **开源 Top 10 技能市场与技能组装台**：精选 GitHub 高星开源 AI Agent Skills 前 10 名，支持单项一键安装或自由组合成自定义 `SKILL.md` 工作流。
- **客户端内部热更新**：支持在客户端「设置」或右上角账号菜单一键检查更新、校验 SHA-256 并自动重启升级。

---

## 安装包下载

前往 **[Releases 页面](https://github.com/rovdex-1/mipo/releases)** 下载最新版本（当前最新正式版：`v1.1.0`）：

| 操作系统 | 芯片架构 | 安装包文件 | 说明 |
|---|---|---|---|
| **macOS** | Apple Silicon (M1/M2/M3/M4) | `MIPO-<version>-macos-arm64.dmg` | 双击打开并将应用拖入「应用程序」 |
| **macOS** | Intel (x86_64) | `MIPO-<version>-macos-x64.dmg` | 双击打开并将应用拖入「应用程序」 |
| **Windows** | x64 安装版 | `MIPO-<version>-windows-x64-Setup.exe` | 标准安装向导（推荐） |
| **Windows** | x64 便携版 | `MIPO-<version>-windows-x64.zip` | 解压即用，无需安装 |
| **Linux** | Ubuntu / Debian (x64) | `MIPO-<version>-linux-x64.deb` | `sudo apt install ./MIPO-<version>-linux-x64.deb` |
| **Linux** | 通用便携版 (x64) | `MIPO-<version>-linux-x64.zip` | 解压后运行 `./run-mipo.sh` |
| **校验清单** | 全平台通用 | `SHA256SUMS.txt` | 用于核对安装包完整性 |

---

## 完整性校验（SHA-256）

下载对应安装包与同目录下的 `SHA256SUMS.txt` 后，可执行以下命令验证文件未被篡改或损坏：

- **macOS**：
  ```sh
  shasum -a 256 -c SHA256SUMS.txt --ignore-missing
  ```
- **Linux**：
  ```sh
  sha256sum -c SHA256SUMS.txt --ignore-missing
  ```
- **Windows (PowerShell)**：
  ```powershell
  Get-FileHash .\MIPO-*-windows-x64-Setup.exe -Algorithm SHA256
  ```

### macOS 首次打开提示说明

如首次启动时系统弹窗提示“无法验证开发者”或“已损坏”，请打开终端对已拖入 `/Applications` 的应用执行清除隔离属性命令后再次打开：

```sh
xattr -cr "/Applications/mipo-memory-desktop.app"
```

---

## 快速上手

1. **启动与账号入口**：打开客户端后窗口将在屏幕正中显示。可先通过**访客模式**只读浏览平台界面；使用**邮箱密码登录**或**注册新邮箱**可绑定当前设备并开启云端同步与操作权限。
2. **连接 AI 记忆工具（MCP）**：新用户注册成功后会自动进入 **Agent 管理 → 新手连接指引**，按提示完成创建 MCP Token、一键注入本地 Agent 配置与历史记忆导入，即可在 Claude Code / Codex / Cursor 等工具中持久化沉淀工作记忆。
3. **版本升级**：后续新版发布至本仓库后，只需在桌面端 **「设置 → 软件版本与内部更新」** 点击检查更新并一键重启，即可完成升级。

---

## 相关链接

- **源码主仓库**：https://github.com/rovdex-1/Nexora
- **MIPO 第三方应用开发规范（Spec v2）**：https://github.com/rovdex-1/Nexora/blob/main/frontend-qt/docs/mipo-app-spec.md
- **所有版本列表**：https://github.com/rovdex-1/mipo/releases
