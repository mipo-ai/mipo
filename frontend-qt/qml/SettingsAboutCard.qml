import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

ColumnLayout {
    id: aboutRoot
    required property var page

    property string copyStatusText: ""

    spacing: 14

    function buildDiagnosticSummary() {
        var ver = page.currentVersionText();
        var osName = Qt.platform.os === "osx" ? "macOS" : (Qt.platform.os === "windows" ? "Windows" : Qt.platform.os);
        var lang = (typeof localeManager !== "undefined" && localeManager && localeManager.language) ? String(localeManager.language) : "zh-CN";
        var themeName = themeManager.dark ? "Dark" : "Light";
        var storageMode = page.storageText();
        var updateSt = page.updateBadgeText();
        return "Product: MIPO HUB Desktop\n"
            + "Version: " + ver + "\n"
            + "Platform: " + osName + "\n"
            + "Language: " + lang + "\n"
            + "Theme: " + themeName + "\n"
            + "Credential Storage: " + storageMode + "\n"
            + "Update Status: " + updateSt + "\n"
            + "Signed In: " + (page.signedIn ? "Yes" : "No");
    }

    function copyDiagnostics() {
        diagClipboardHelper.text = buildDiagnosticSummary();
        diagClipboardHelper.selectAll();
        diagClipboardHelper.copy();
        copyStatusText = qsTr("已复制诊断信息（不含任何密码、密钥或隐私数据）");
        if (page && page.notice !== undefined) {
            page.notice = copyStatusText;
        }
    }

    TextEdit {
        id: diagClipboardHelper
        visible: false
    }

    MipoLegalDialog {
        id: legalDialog
        appVersion: aboutRoot.page.currentVersionText()
    }

    // 1. Brand & Product Identity Hero Card
    MipoCard {
        Layout.fillWidth: true
        implicitHeight: heroCol.implicitHeight + 40
        radius: 16

        ColumnLayout {
            id: heroCol
            anchors.fill: parent
            anchors.margins: 20
            spacing: 14

            RowLayout {
                Layout.fillWidth: true
                spacing: 16

                MipoLogoTile {
                    size: 56
                    cornerRadius: 16
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 4
                    RowLayout {
                        spacing: 8
                        Label {
                            text: "MIPO HUB"
                            color: themeManager.colors.text
                            font.pixelSize: 20
                            font.bold: true
                        }
                        MipoBadge {
                            text: aboutRoot.page.currentVersionText()
                            tone: "accent"
                            compact: true
                        }
                        MipoBadge {
                            text: Qt.platform.os === "osx" ? qsTr("macOS 原生版") : (Qt.platform.os === "windows" ? qsTr("Windows 原生版") : qsTr("Linux 原生版"))
                            tone: "neutral"
                            compact: true
                        }
                    }
                    Label {
                        Layout.fillWidth: true
                        wrapMode: Text.WordWrap
                        color: themeManager.colors.textSecondary
                        font.pixelSize: 13
                        text: qsTr("跨端 AI 记忆中心、多 Agent MCP 权限治理与模块化原生应用工作台，致力于帮助个人与团队安全沉淀、检索并复用每一次 AI 协作成果。")
                    }
                }
            }

            Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

            Flow {
                Layout.fillWidth: true
                spacing: 8

                MipoButton {
                    implicitHeight: 34
                    variant: "primary"
                    iconName: "shield"
                    text: qsTr("阅读隐私政策")
                    onClicked: legalDialog.openDoc("privacy")
                }
                MipoButton {
                    implicitHeight: 34
                    iconName: "reader"
                    text: qsTr("用户服务协议")
                    onClicked: legalDialog.openDoc("terms")
                }
                MipoButton {
                    implicitHeight: 34
                    iconName: "layers"
                    text: qsTr("开源许可致谢")
                    onClicked: legalDialog.openDoc("licenses")
                }
                MipoButton {
                    implicitHeight: 34
                    iconName: "evidence"
                    text: qsTr("问题反馈")
                    onClicked: aboutRoot.page.activeSection = "feedback"
                }
            }
        }
    }

    // 2. Legal, Privacy, Security & Open-Source Compliance Card
    MipoCard {
        Layout.fillWidth: true
        implicitHeight: legalCol.implicitHeight + 40
        radius: 16

        ColumnLayout {
            id: legalCol
            anchors.fill: parent
            anchors.margins: 20
            spacing: 10

            RowLayout {
                Layout.fillWidth: true
                spacing: 10
                Rectangle {
                    Layout.preferredWidth: 34; Layout.preferredHeight: 34; radius: 10
                    color: themeManager.colors.accentSurface
                    border.color: themeManager.colors.accentBorder
                    border.width: 1
                    Icon { anchors.centerIn: parent; name: "shield"; size: 17; color: themeManager.colors.accent }
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2
                    Label { text: qsTr("法律合规、隐私保护与许可致谢"); color: themeManager.colors.text; font.pixelSize: 15; font.bold: true }
                    Label { text: qsTr("所有隐私条款、服务协议、安全权限边界与第三方开源声明均可在应用内随时查阅"); color: themeManager.colors.muted; font.pixelSize: 12; wrapMode: Text.WordWrap; Layout.fillWidth: true }
                }
            }

            Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

            Repeater {
                model: [
                    { id: "privacy", icon: "shield", title: qsTr("隐私政策（Privacy Policy）"), desc: qsTr("本地加密存储、云端同步机制、最小数据收集与用户删除/导出权利说明") },
                    { id: "terms", icon: "reader", title: qsTr("用户服务协议（Terms of Service）"), desc: qsTr("服务范围、账号与设备责任、用户数据归属权及合规使用规范") },
                    { id: "security", icon: "toolbox", title: qsTr("安全架构与系统权限声明"), desc: qsTr("文件访问、网络与本地回环端口、钥匙串凭据保护及 SHA-256 校验机制") },
                    { id: "licenses", icon: "layers", title: qsTr("开源软件与第三方许可致谢"), desc: qsTr("Qt 6、Rust 核心库、WebView 引擎及 openIDE 等开源组件许可证声明") }
                ]
                delegate: Rectangle {
                    id: docRow
                    required property var modelData
                    Layout.fillWidth: true
                    implicitHeight: docRowLayout.implicitHeight + 18
                    radius: 11
                    color: docHover.containsMouse ? themeManager.colors.hover : themeManager.colors.surfaceMuted
                    border.width: 1
                    border.color: docHover.containsMouse ? themeManager.colors.accentBorder : themeManager.colors.borderSubtle

                    RowLayout {
                        id: docRowLayout
                        anchors.fill: parent
                        anchors.leftMargin: 12; anchors.rightMargin: 12; anchors.topMargin: 9; anchors.bottomMargin: 9
                        spacing: 10
                        Icon { name: docRow.modelData.icon; size: 16; color: themeManager.colors.accent }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2
                            Label { text: docRow.modelData.title; color: themeManager.colors.text; font.pixelSize: 13; font.weight: Font.Medium }
                            Label { text: docRow.modelData.desc; color: themeManager.colors.muted; font.pixelSize: 11; wrapMode: Text.WordWrap; Layout.fillWidth: true }
                        }
                        Icon { name: "chevron-right"; size: 15; color: themeManager.colors.muted }
                    }

                    MouseArea {
                        id: docHover
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: legalDialog.openDoc(docRow.modelData.id)
                    }
                }
            }
        }
    }

    // 3. System Diagnostics, Data Portability & Support Card
    MipoCard {
        Layout.fillWidth: true
        implicitHeight: diagCol.implicitHeight + 40
        radius: 16

        ColumnLayout {
            id: diagCol
            anchors.fill: parent
            anchors.margins: 20
            spacing: 12

            RowLayout {
                Layout.fillWidth: true
                spacing: 10
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2
                    Label { text: qsTr("系统诊断、数据主权与技术支持"); color: themeManager.colors.text; font.pixelSize: 15; font.bold: true }
                    Label { text: qsTr("快速复制无隐私诊断环境信息、查看本地数据目录或导出全部个人数据"); color: themeManager.colors.muted; font.pixelSize: 12 }
                }
            }

            Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

            GridLayout {
                Layout.fillWidth: true
                columns: aboutRoot.page.compactLayout ? 1 : 2
                columnSpacing: 16
                rowSpacing: 8

                Label { text: qsTr("客户端版本：") + aboutRoot.page.currentVersionText(); color: themeManager.colors.textSecondary; font.pixelSize: 12 }
                Label { text: qsTr("运行架构：Qt 6 Quick + Rust 安全主机"); color: themeManager.colors.textSecondary; font.pixelSize: 12 }
                Label { text: qsTr("凭据保护：") + aboutRoot.page.storageText(); color: themeManager.colors.textSecondary; font.pixelSize: 12 }
                Label { text: qsTr("应用规范：MAPS v3 安全沙箱 + MCP 协议"); color: themeManager.colors.textSecondary; font.pixelSize: 12 }
            }

            Flow {
                Layout.fillWidth: true
                spacing: 8

                MipoButton {
                    implicitHeight: 34
                    iconName: "evidence"
                    text: qsTr("复制系统诊断信息")
                    onClicked: aboutRoot.copyDiagnostics()
                }
                MipoButton {
                    implicitHeight: 34
                    iconName: "folder"
                    text: qsTr("打开本地数据目录")
                    onClicked: {
                        if (typeof appRegistry !== "undefined" && appRegistry && typeof appRegistry.revealLocalDirectory === "function" && typeof appRegistry.platformDataRootPath === "function") {
                            var r = appRegistry.revealLocalDirectory(appRegistry.platformDataRootPath());
                            if (r && r.ok === false && r.message && aboutRoot.page) aboutRoot.page.notice = String(r.message);
                        }
                    }
                }
                MipoButton {
                    implicitHeight: 34
                    iconName: "database"
                    text: qsTr("导出我的全部数据")
                    onClicked: aboutRoot.page.routeRequested("memory.transfer")
                }
                MipoButton {
                    implicitHeight: 34
                    iconName: "star"
                    text: qsTr("重新查看新手指引")
                    onClicked: if (aboutRoot.page) aboutRoot.page.beginnerGuideRequested()
                }
                MipoButton {
                    implicitHeight: 34
                    iconName: "shield"
                    text: qsTr("安全与权限声明")
                    onClicked: legalDialog.openDoc("security")
                }
            }

            Label {
                visible: aboutRoot.copyStatusText.length > 0
                text: aboutRoot.copyStatusText
                color: themeManager.colors.success
                font.pixelSize: 11
            }

            Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

            RowLayout {
                Layout.fillWidth: true
                Label {
                    Layout.fillWidth: true
                    color: themeManager.colors.faint
                    font.pixelSize: 11
                    text: qsTr("© 2026 MIPO HUB. All rights reserved. · 尊重隐私 · 本地优先 · 开放协同")
                }
                Label {
                    color: themeManager.colors.faint
                    font.pixelSize: 11
                    text: "MAPS v3 · MCP Ready"
                }
            }
        }
    }
}
