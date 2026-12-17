import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Effects

Dialog {
    id: dlg

    property string activeDoc: "privacy" // "privacy" | "terms" | "security" | "licenses"
    property string appVersion: Qt.application.version ? ("v" + Qt.application.version) : "v2.2.1"

    modal: true
    dim: true
    anchors.centerIn: Overlay.overlay
    width: Math.min(780, (Overlay.overlay ? Overlay.overlay.width : 860) - 48)
    height: Math.min(640, (Overlay.overlay ? Overlay.overlay.height : 700) - 48)
    padding: 20

    function openDoc(docId) {
        activeDoc = String(docId || "privacy");
        open();
    }

    function docTitle() {
        switch (activeDoc) {
        case "terms": return qsTr("MIPO HUB 用户服务协议");
        case "security": return qsTr("MIPO HUB 安全架构与系统权限声明");
        case "licenses": return qsTr("开源软件与第三方许可致谢");
        default: return qsTr("MIPO HUB 隐私政策");
        }
    }

    function docBody() {
        if (activeDoc === "terms") {
            return qsTr("更新日期：2026 年 12 月 3 日 · 适用版本：MIPO HUB 桌面端（") + appVersion + qsTr("）及官方扩展服务\n\n")
                + qsTr("一、服务说明与接受\n")
                + qsTr("欢迎使用 MIPO HUB。MIPO HUB 是一款跨平台 AI 记忆管理、多 Agent MCP 协同与模块化本地应用工作台软件。当您下载、安装、注册、登录或使用本软件时，即表示您已充分阅读、理解并同意遵守本协议。\n\n")
                + qsTr("二、账号安全与设备管理\n")
                + qsTr("1. 您使用邮箱注册并登录 MIPO HUB 账号后，可将本机设备绑定至账号以启用跨设备记忆同步与 MCP 令牌管理。\n")
                + qsTr("2. 您应妥善保管账号密码及签发的 API/MCP 令牌，不在不可信设备上留存会话。您可随时在「设置 → 存储与同步」或「Agent 管理」中撤销任意设备的登录状态或吊销令牌。\n\n")
                + qsTr("三、用户内容与知识产权归属\n")
                + qsTr("1. 您在 MIPO HUB 中记录的全部记忆、任务、经验、知识、技能（SKILL.md）及通过本地子应用创建的项目文件，其所有权与知识产权均完全归您本人所有。\n")
                + qsTr("2. MIPO HUB 不会将您的私人记忆或本地代码用于公开模型训练，也不会向任何第三方出售您的个人数据。\n\n")
                + qsTr("四、合规使用规范\n")
                + qsTr("1. 使用内置浏览器、终端、远控、压测、抓包、openIDE 或云端算力工坊（含算力 API 共享网关）等功能时，您应确保仅对本人拥有合法授权的目标系统、账号与网络环境进行操作，不得用于未授权渗透、拒绝服务攻击或违反适用法律法规的用途。\n")
                + qsTr("2. 第三方子应用（.mipoapp）由其对应发布者独立负责，请在安装前核对清单权限声明。\n\n")
                + qsTr("五、软件更新与服务变更\n")
                + qsTr("为持续提升安全性与稳定性，MIPO HUB 提供经 SHA-256 完整性校验的官方热更新与子应用增量更新。您可以在「设置 → 软件更新」中自主控制更新时机。\n\n")
                + qsTr("六、免责声明与责任限制\n")
                + qsTr("本软件按「现状」提供。对于因第三方云服务（如外部 AI 模型接口、Google Colab 算力配额波动）、不可抗力或用户本地硬件故障导致的间接损失，MIPO HUB 在法律允许的最大范围内不承担连带责任。建议定期使用内置数据导出功能保留本地备份。\n\n")
                + qsTr("七、协议更新与联系我们\n")
                + qsTr("当服务或法律要求发生变更时，我们会在软件内与官方渠道同步更新本协议。如有疑问，请通过「设置 → 问题反馈」联系我们。");
        }
        if (activeDoc === "security") {
            return qsTr("更新日期：2026 年 12 月 3 日 · 安全透明披露\n\n")
                + qsTr("MIPO HUB 遵循「最小权限、本地优先、显式授权、可审计可中止」四项安全原则：\n\n")
                + qsTr("1. 本地加密与凭据保护\n")
                + qsTr("   • 本地记忆库采用 SQLCipher 全库加密结合 XChaCha20-Poly1305 应用层认证加密保存。\n")
                + qsTr("   • 会话凭据优先存储于操作系统原生钥匙串（macOS Keychain / Windows Credential Manager / Linux Secret Service），本机设备私钥永不上传服务器。\n\n")
                + qsTr("2. 系统权限清单与用途说明\n")
                + qsTr("   • 文件系统访问：仅访问 MIPO 隔离应用数据目录及您通过系统原生文件/目录弹窗主动选择的路径（如自定义子应用安装目录、技能保存目录、openIDE 打开的项目/WSL 目录）。\n")
                + qsTr("   • 网络访问：用于与您的账号同步服务器通信、拉取官方应用商店与技能市场清单、以及按您显式指令运行代理/算力/浏览器功能。\n")
                + qsTr("   • 本地回环通信（127.0.0.1）：仅用于 MIPO 桌面端与内置 Rust 安全主机、授权子应用原生桥接及 MCP 协议通信，强制校验随机一次性令牌与 Origin 边界。\n")
                + qsTr("   • 剪贴板：仅在您主动点击「复制」或由您授权的编辑器操作时触发。\n\n")
                + qsTr("3. 多 Agent 与 MCP 权限矩阵\n")
                + qsTr("   • 本机已安装的 AI 编程工具扫描完全离线执行，仅核验配置存在性与对齐摘要，不读取或上传任何第三方 API Key。\n")
                + qsTr("   • 每个子应用与浏览器操作均受限于「允许 / 仅只读 / 禁止」细粒度权限及 AI 操作区实时暂停/停止控制，操作审计日志默认仅存本机并保留 7 天。\n\n")
                + qsTr("4. 包完整性与防篡改校验\n")
                + qsTr("   • 所有官方桌面安装包、热更新补丁及 MAPS v3 子应用（.mipoapp）均包含 checksums.json 与 SHA-256 完整性校验，校验失败自动中止安装。");
        }
        if (activeDoc === "licenses") {
            return qsTr("MIPO HUB 桌面端（") + appVersion + qsTr("）由以下优秀开源项目与标准组件协同构建，谨向所有开源社区贡献者致谢：\n\n")
                + "• Qt 6 Framework (QtCore, QtGui, QtQuick, QtQuickControls2, QtNetwork, QtWidgets, QtWebView)\n"
                + qsTr("  许可协议：LGPL-3.0 / GPL-3.0 · https://www.qt.io/\n\n")
                + qsTr("• Rust & 核心生态库（mipo-ai-host 安全主机）\n")
                + qsTr("  包括 tokio (MIT)、serde / serde_json (MIT/Apache-2.0)、reqwest (MIT/Apache-2.0)、rusqlite / SQLCipher (MIT/BSD-3-Clause)、chacha20poly1305 (MIT/Apache-2.0)、russh / russh-sftp (Apache-2.0)、portable-pty (MIT)、zip (MIT)。\n\n")
                + qsTr("• 原生网页渲染引擎\n")
                + qsTr("  macOS 系统 WKWebView / Windows Microsoft Edge WebView2 SDK (BSD-3-Clause) / Linux WebKitGTK (LGPL-2.1)。\n\n")
                + qsTr("• MIPO openIDE 子应用组件\n")
                + qsTr("  许可协议：Apache-2.0 · 完整声明见子应用包内 LICENSE 与 NOTICE 文件。\n\n")
                + qsTr("• Google Colab CLI 集成支持（可选外部工具）\n")
                + qsTr("  通过用户本机独立安装的 google-colab-cli (Apache-2.0) 调用，不内嵌专有闭源凭据。\n\n")
                + qsTr("完整许可证文本与第三方版权声明随安装包及开源文档提供；如对许可合规有任何反馈，请通过「设置 → 问题反馈」联系我们。");
        }
        // Default: Privacy Policy
        return qsTr("更新日期：2026 年 12 月 3 日 · MIPO HUB 隐私与数据安全承诺\n\n")
            + qsTr("我们高度重视您的隐私与数据主权。本隐私政策清晰说明 MIPO HUB 收集哪些信息、如何使用和保护这些信息，以及您对自身数据拥有的完整控制权。\n\n")
            + qsTr("一、我们如何处理记忆与同步数据\n")
            + qsTr("1. 本地优先与强加密存储：您的记忆、任务、经验与技能默认保存在本机，采用 SQLCipher 全库加密与 XChaCha20-Poly1305 应用层认证加密保护，本机主密钥与设备私钥绝不上传。\n")
            + qsTr("2. 云端同步透明说明：当您登录并开启云端同步时，同步数据通过 TLS 加密传输至可信 MIPO 服务器，用于跨设备同步、全文检索及本机离线/锁定时为授权 Agent 提供记忆回退。请知悉：云端同步属于可信服务器托管同步，而非零知识端到端加密存储。\n")
            + qsTr("3. 细粒度同步控制：您可在「设置 → 存储与同步」中按数据类型分别设为「自动同步」「暂停同步」或「仅本地保存」。\n\n")
            + qsTr("二、我们收集的最小必要信息\n")
            + qsTr("1. 账号信息：您注册登录时提供的邮箱地址、昵称、头像偏好及设备名称。\n")
            + qsTr("2. 问题反馈（可选）：仅在您主动提交反馈时发送您填写的描述内容；勾选「附带环境信息」时仅包含软件版本号与操作系统类型，不含个人文件或密钥。\n")
            + qsTr("3. 绝不收集的内容：我们不进行跨站广告追踪，不上传第三方 AI 工具的 API Key/Token，不扫描或上传您未主动选择的本地文件，隐私浏览窗口内的访问记录不写入本地审计日志。\n\n")
            + qsTr("三、您的隐私权利\n")
            + qsTr("您随时拥有以下完整权利：\n")
            + qsTr("• 查询与更正：在应用内查看、编辑或修正全部记忆与账号资料；\n")
            + qsTr("• 数据导出（可携带权）：通过「记忆迁移 / 导出」将您的记忆与技能导出为标准结构化文件；\n")
            + qsTr("• 删除与撤权：随时删除单条/批量记忆、吊销任意 MCP 令牌、解绑设备或联系我们注销账号并清除云端副本。\n\n")
            + qsTr("四、儿童隐私与政策更新\n")
            + qsTr("本软件面向具备完全民事行为能力的开发者与专业用户。若本隐私政策发生重大变更，我们将通过软件内更新提示与官网隐私页面明确告知。");
    }

    background: Rectangle {
        radius: 16
        color: themeManager.colors.surfaceElevated
        border.color: themeManager.colors.borderStrong
        border.width: 1
        layer.enabled: true
        layer.effect: MultiEffect {
            shadowEnabled: true
            shadowColor: themeManager.colors.shadow
            shadowBlur: 0.65
            shadowVerticalOffset: 12
        }
    }

    contentItem: ColumnLayout {
        spacing: 12

        RowLayout {
            Layout.fillWidth: true
            spacing: 10
            Rectangle {
                Layout.preferredWidth: 34; Layout.preferredHeight: 34; radius: 10
                color: themeManager.colors.accentSurface
                border.color: themeManager.colors.accentBorder
                border.width: 1
                Icon { anchors.centerIn: parent; name: dlg.activeDoc === "licenses" ? "layers" : (dlg.activeDoc === "terms" ? "reader" : "shield"); size: 17; color: themeManager.colors.accent }
            }
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 1
                Label { text: dlg.docTitle(); color: themeManager.colors.text; font.pixelSize: 16; font.bold: true }
                Label { text: qsTr("MIPO HUB 正规软件合规与透明度文档"); color: themeManager.colors.muted; font.pixelSize: 11 }
            }
            MipoButton { text: "×"; flat: true; implicitWidth: 32; implicitHeight: 32; leftPadding: 0; rightPadding: 0; onClicked: dlg.close() }
        }

        // Document Tab Switcher
        RowLayout {
            Layout.fillWidth: true
            spacing: 6
            Repeater {
                model: [
                    { id: "privacy", label: qsTr("隐私政策") },
                    { id: "terms", label: qsTr("用户服务协议") },
                    { id: "security", label: qsTr("安全与权限声明") },
                    { id: "licenses", label: qsTr("开源许可致谢") }
                ]
                delegate: MipoButton {
                    required property var modelData
                    implicitHeight: 30
                    leftPadding: 10; rightPadding: 10
                    highlighted: dlg.activeDoc === modelData.id
                    text: modelData.label
                    onClicked: dlg.activeDoc = modelData.id
                }
            }
            Item { Layout.fillWidth: true }
        }

        Rectangle {
            Layout.fillWidth: true
            Layout.fillHeight: true
            radius: 12
            color: themeManager.colors.surfaceMuted
            border.color: themeManager.colors.borderSubtle
            border.width: 1

            ScrollView {
                anchors.fill: parent
                anchors.margins: 12
                clip: true
                contentWidth: availableWidth

                TextEdit {
                    width: parent.width
                    readOnly: true
                    selectByMouse: true
                    wrapMode: TextEdit.WordWrap
                    color: themeManager.colors.textSecondary
                    font.pixelSize: 13
                    text: dlg.docBody()
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: 8
            Label {
                text: qsTr("以上条款同样适用于 MIPO HUB 官方桌面端与内置子应用")
                color: themeManager.colors.faint
                font.pixelSize: 11
            }
            Item { Layout.fillWidth: true }
            MipoButton {
                implicitHeight: 34
                variant: "primary"
                text: qsTr("我已知悉")
                onClicked: dlg.close()
            }
        }
    }
}
