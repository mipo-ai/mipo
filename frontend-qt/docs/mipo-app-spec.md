# MIPO 应用开发与第三方上架规范（Specification v2）

> 本文档定义 **MIPO AI 自动化平台** 应用市场（App Market）的官方应用包规范，同时适用于 MIPO 官方自研应用与第三方开发者创作并提交上架的应用。

---

## 1. 规范目标与核心能力

- **开放且统一**：只要遵循本规范，第三方开发者即可构建应用并在 MIPO 桌面端直接校验、本地试运行、打包为 `.mipoapp` 并提交至应用市场审核上架。
- **三运行时兼容**：支持 `qml`（跨平台推荐）、`web`（HTML5/JS 本地包）与 `native`（原生二进制 + `mipo-app-control-v1`）。
- **只上架可安装应用**：MIPO 应用中心仅向用户展示在当前系统/架构下可直接安装运行的应用包，拒绝空壳或不可用条目。
- **开箱即用安全隔离**：禁止符号链接与路径越界，严格限制权限范围与包体积，官方上架包均需通过 `.mipoapp` SHA-256 与 MIPO Ed25519 签名校验。

---

## 2. 目录结构规范

应用包必须为一个独立文件夹（打包时压缩为 `<app-id>-<version>.mipoapp` ZIP 归档，根目录下直接包含清单文件）：

```text
com.example.my-app/
├── mipo-app.json        # 必填：符合 Spec v2 的应用清单（UTF-8 JSON，≤ 1 MB）
├── main.qml             # runtime 为 qml 时的入口文件
├── assets/              # 可选：图片、图标或静态资源（使用相对路径引用）
└── README.md            # 可选：应用说明文档
```

> **禁止事项**：
> - 包内**禁止**包含 `.mipo-marketplace.json`（平台安装元数据保留文件）。
> - 包内**禁止**包含符号链接（Symlink）以及 `.git/` 等隐藏版本控制目录。
> - 单包文件数量上限 **5,000 个**，总解压体积上限 **100 MB**。

---

## 3. 清单规范 `mipo-app.json`（Schema v2）

### 3.1 完整字段说明

| 字段 | 类型 | 必填 | 说明 |
|---|---|---|---|
| `schema_version` | `number` | 是 | 清单规范版本，推荐填写 `2`（向后兼容 `1`）。 |
| `id` | `string` | 是 | 应用唯一标识，推荐反向域名格式（如 `com.dev.tool`）。仅允许 `[A-Za-z0-9._-]`，长度 1–48，不可包含 `..`，且**不可**使用系统保留 ID `mipo.browser` 及历史保留 ID `com.mipo.browser`。 |
| `name` | `string` \| `object` | 是 | 显示名称；支持多语言对象 `{"zh-CN": "中文名", "en-US": "English Name"}`。 |
| `version` | `string` | 是 | SemVer 三段式版本号 `major.minor.patch`（如 `1.0.0`）。 |
| `description` | `string` \| `object` | 推荐 | 应用功能简介（支持字符串或多语言对象）。 |
| `author` | `string` \| `object` | 推荐 | 开发者/团队署名（如 `"Alice"` 或 `{"name": "Alice", "url": "..."}`）。 |
| `category` | `string` | 推荐 | 分类标签，如 `design`、`productivity`、`media`、`developer`、`utility`、`other`。 |
| `icon` | `string` | 可选 | 内置图标标识（仅允许字母/数字/`_`/`-`，如 `layers`、`target`、`window`、`toolbox`、`bolt`、`chart`）。 |
| `runtime` | `string` | 推荐 | 运行时类型：`qml` \| `web` \| `native`（若省略则按 `entry` 后缀推断）。 |
| `entry` | `string` | 是 | 入口相对路径，必须位于包目录之内，不可包含 `..` 或绝对路径。 |
| `permissions` | `string[]` | 可选 | 所需能力权限白名单（详见第 5 节）。 |
| `min_platform_version` | `string` | 可选 | 最低兼容的 MIPO 桌面端版本号（如 `"1.1.0"`）。 |
| `official` | `boolean` | 可选 | 仅 MIPO 官方内建应用设为 `true`；第三方应用应省略或设为 `false`。 |
| `web_entry` / `web_url` | `string` | 可选 | 当 `runtime` 为 `web` 且 `entry` 非 `.html` 时指定网页入口。 |
| `automation` | `object` | 可选 | 声明 `mipo-app-control-v1` 本地自动化动作协议（详见第 6 节）。 |

---

## 4. 三种运行时规范（Runtime）

### 4.1 `runtime: "qml"`（跨平台原生推荐）
- 入口 `entry` 必须为包内 `.qml` 文件（如 `main.qml`）。
- 仅导入 Qt 6 标准公开模块（`QtQuick 6.8`、`QtQuick.Controls 6.8`、`QtQuick.Layouts 6.8`、`QtQuick.Dialogs 6.8`），不依赖私有或非标准原生插件，可在 **macOS (arm64/x64)、Windows x64、Linux x64** 原生 60fps 运行。
- 平台会在应用嵌入区通过 `Loader` 启动，并支持以下标准根属性与信号：
  - `property var appManifest: ({})` — 平台自动注入已解析的应用元数据。
  - `signal notifyRequested(string message)` — 向平台右上角/全局提示条发送操作状态消息。
- 可调用平台全局上下文对象：
  - `themeManager.dark` / `themeManager.colors.*` — 自动跟随 MIPO 深色/浅色主题。
  - `appRegistry.urlToLocalPath(fileUrl)` — 将 `FileDialog` 返回的 `file://` URL 转为本地路径。
  - `appRegistry.readTextFile(pathOrUrl)` — 安全读取 UTF-8 文本文件（≤ 10 MB）。
  - `appRegistry.writeTextFile(pathOrUrl, content)` — 保存 JSON / Markdown / SVG 等导出文件（≤ 10 MB）。
  - `appRegistry.saveDataUrlImage(pathOrUrl, dataUrl)` — 解码 Base64 图像并保存为 PNG/JPEG（≤ 50 MB）。

### 4.2 `runtime: "web"`
- `entry` 指向本地 `.html` 文件，或提供 `web_entry` / HTTPS `web_url`。
- 适用于需要前端构建产物的富交互 Web 工具；在支持 Qt WebView 的环境内嵌运行。

### 4.3 `runtime: "native"`
- `entry` 指向平台原生可执行文件或 macOS `.app` 包。
- 支持通过独立窗口拉起运行，并配合 `mipo-app-control-v1` 暴露本地自动化操作。

---

## 5. 权限白名单（Permissions）

`permissions` 数组仅接受以下 6 项系统声明：

| 权限值 | 用途说明 |
|---|---|
| `files` | 在用户通过文件对话框授权后读写本地文档/工程/图片导出 |
| `clipboard` | 读写系统剪贴板 |
| `network` | 访问受限网络接口或外部 API |
| `cloud` | 接入 MIPO 账号云端同步能力 |
| `memory` | 结合当前已登录账号访问或沉淀 AI 记忆条目 |
| `automation` | 注册并通过 `mipo-app-control-v1` 暴露 AI MCP 操作动作 |

---

## 6. 本地 AI 自动化协议（`mipo-app-control-v1`）

支持 AI Agent 通过 MCP 工具 `apps.invoke` 安全调用应用的声明式操作：

```json
"automation": {
  "protocol": "mipo-app-control-v1",
  "actions": [
    {
      "id": "export_report",
      "title": "导出分析报告",
      "input_schema": {
        "type": "object",
        "properties": {
          "format": { "type": "string", "enum": ["markdown", "json"] }
        },
        "required": ["format"],
        "additionalProperties": false
      }
    }
  ]
}
```

平台校验参数 Schema（最多嵌套 8 层，默认拒绝未声明字段）后，通过本地 Unix Socket / Named Pipe（名称为 `mipo-app-` + `SHA-256(app.id)` 前 20 位小写十六进制）发送 JSONL 请求。

---

## 7. 第三方开发、本地校验与提交上架流程

1. 按本规范创建应用目录（含 `mipo-app.json` 与 `main.qml` 或入口文件）。
2. 在 MIPO 桌面端进入 **「应用中心 → 开发规范与上传应用」**：
   - 点击 **「选择应用目录并校验规范」**：实时核验清单字段、版本号、权限白名单、无符号链接、文件数量/大小及 SHA-256 摘要。
   - 点击 **「安装到本机试运行」**：以第三方本地应用身份安装并在 MIPO 窗口内即时调试。
   - 点击 **「打包并提交到应用市场」**：由 Rust Host 打包生成标准 `<id>-<version>.mipoapp` ZIP 归档并提交平台审核；归档输出保存在 `~/.mipo-memory/submissions/` 目录下。

---

## 8. 最小可运行 QML 第三方应用模板

`mipo-app.json`:

```json
{
  "schema_version": 2,
  "id": "com.example.hello-studio",
  "name": {
    "zh-CN": "示例工作台",
    "en-US": "Hello Studio"
  },
  "version": "1.0.0",
  "description": {
    "zh-CN": "遵循 MIPO App Spec v2 的最小 QML 原生应用示例",
    "en-US": "Minimal QML app compliant with MIPO App Spec v2"
  },
  "author": "Community Developer",
  "category": "utility",
  "icon": "window",
  "runtime": "qml",
  "entry": "main.qml",
  "permissions": ["files"],
  "min_platform_version": "1.1.0"
}
```

`main.qml`:

```qml
import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Rectangle {
    id: root
    property var appManifest: ({})
    signal notifyRequested(string message)

    readonly property bool isDark: typeof themeManager !== "undefined" ? themeManager.dark : false
    color: isDark ? "#121417" : "#f8fafc"

    ColumnLayout {
        anchors.centerIn: parent
        spacing: 12
        Label {
            Layout.alignment: Qt.AlignHCenter
            text: root.appManifest.name || "Hello Studio"
            font.pixelSize: 22
            font.bold: true
            color: root.isDark ? "#f1f5f9" : "#0f172a"
        }
        Button {
            Layout.alignment: Qt.AlignHCenter
            text: "发送平台通知"
            highlighted: true
            onClicked: root.notifyRequested("来自第三方应用的问候！")
        }
    }
}
```
