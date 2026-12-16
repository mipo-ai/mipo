import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Item {
    id: root
    required property var page

    ColumnLayout {
        anchors.fill: parent
        spacing: 16

        RowLayout {
            Layout.fillWidth: true
            spacing: 12
            Repeater {
                model: [
                    {label: qsTr("已配置 Agent"), value: root.page.agents.length, icon: "agent", color: themeManager.colors.accent},
                    {label: qsTr("关联设备"), value: root.page.devices.length, icon: "database", color: themeManager.colors.info},
                    {label: qsTr("在线设备"), value: root.page.onlineDevices(), icon: "sync", color: themeManager.colors.success},
                    {label: qsTr("MCP 连接"), value: root.page.connections.length, icon: "layers", color: themeManager.colors.purple}
                ]
                delegate: MipoCard {
                    required property var modelData
                    Layout.fillWidth: true
                    Layout.preferredHeight: 112
                    elevated: true
                    radius: 16
                    ColumnLayout {
                        anchors.fill: parent
                        anchors.margins: 16
                        spacing: 10
                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 10
                            Rectangle {
                                Layout.preferredWidth: 32; Layout.preferredHeight: 32; radius: 9
                                color: Qt.alpha(modelData.color, themeManager.dark ? 0.16 : 0.12)
                                Icon { anchors.centerIn: parent; name: modelData.icon; size: 16; color: modelData.color }
                            }
                            Label { text: modelData.label; color: themeManager.colors.muted; font.pixelSize: 13; Layout.fillWidth: true }
                        }
                        Label { text: modelData.value; color: modelData.color; font.pixelSize: 28; font.bold: true }
                    }
                }
            }
        }

        // Compact Global Execution Rules Summary Strip
        MipoCard {
            Layout.fillWidth: true
            implicitHeight: rulesSummaryRow.implicitHeight + 24

            RowLayout {
                id: rulesSummaryRow
                anchors.fill: parent
                anchors.margins: 12
                spacing: 12

                Icon { name: "settings"; size: 16; color: themeManager.colors.accent }
                Label {
                    text: qsTr("当前全局运行规则")
                    color: themeManager.colors.text
                    font.pixelSize: 13
                    font.bold: true
                }
                MipoBadge {
                    text: qsTr("本机操控：") + (root.page.mcpPaused ? (root.page.mcpStopped ? qsTr("已停止") : qsTr("已暂停")) : qsTr("运行中"))
                    tone: root.page.mcpPaused ? "warning" : "success"
                    dot: true
                    compact: true
                }
                MipoBadge {
                    text: qsTr("任务建单：") + (root.page.mcpTaskMode === "direct" ? qsTr("免建单直接协作") : qsTr("强制独立建单"))
                    tone: root.page.mcpTaskMode === "direct" ? "success" : "accent"
                    compact: true
                }
                MipoBadge {
                    text: qsTr("动作确认：") + (root.page.mcpPermissionMode === "allow_all_actions" ? qsTr("免确认自动执行") : qsTr("每次动作前询问"))
                    tone: root.page.mcpPermissionMode === "allow_all_actions" ? "warning" : "info"
                    compact: true
                }
                Item { Layout.fillWidth: true }
                MipoButton {
                    implicitHeight: 28
                    text: qsTr("修改运行规则 →")
                    onClicked: root.page.routeRequested("agents.rules")
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 16

            MipoCard {
                Layout.fillWidth: true
                Layout.fillHeight: true
                ColumnLayout {
                    anchors.fill: parent
                    anchors.margins: 20
                    spacing: 14
                    RowLayout {
                        Layout.fillWidth: true
                        Icon { name: "layers"; size: 18; color: themeManager.colors.accent }
                        Label { text: qsTr("连接能力分布"); color: themeManager.colors.text; font.pixelSize: 17; font.bold: true; Layout.fillWidth: true }
                    }
                    Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }
                    RowLayout {
                        Layout.fillWidth: true
                        Label { text: "Memory MCP"; color: themeManager.colors.textSecondary; font.pixelSize: 14; Layout.fillWidth: true }
                        MipoBadge { text: root.page.memoryConnections().length + qsTr(" 个连接"); tone: "info" }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        Label { text: "Control MCP"; color: themeManager.colors.textSecondary; font.pixelSize: 14; Layout.fillWidth: true }
                        MipoBadge { text: root.page.controlConnections().length + qsTr(" 个连接"); tone: "purple" }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        Label { text: "Apps MCP"; color: themeManager.colors.textSecondary; font.pixelSize: 14; Layout.fillWidth: true }
                        MipoBadge { text: root.page.appsConnections().length + qsTr(" 个连接"); tone: "success" }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        Label { text: qsTr("已授权应用能力"); color: themeManager.colors.textSecondary; font.pixelSize: 14; Layout.fillWidth: true }
                        MipoBadge { text: root.page.authorizedCapabilityAppsCount() + " / " + root.page.installedCapabilities().length + qsTr(" 已安装应用 · ") + root.page.totalCapabilityActions() + qsTr(" 项动作"); tone: "accent" }
                    }
                    Label {
                        text: qsTr("仅展示 AI 记忆与已安装的 MIPO 子应用，可在「Agent 权限」按工具配置记忆读写与可操控子应用。")
                        color: themeManager.colors.muted
                        font.pixelSize: 12
                        lineHeight: 1.45
                        wrapMode: Text.WordWrap
                        Layout.fillWidth: true
                    }
                    MipoButton {
                        implicitHeight: 32
                        text: qsTr("查看全部应用权限清单")
                        onClicked: root.page.routeRequested("agents.permissions")
                    }
                    Item { Layout.fillHeight: true }
                }
            }

            MipoCard {
                Layout.fillWidth: true
                Layout.fillHeight: true
                elevated: true
                accentBordered: true
                ColumnLayout {
                    anchors.fill: parent
                    anchors.margins: 20
                    spacing: 12
                    RowLayout {
                        Layout.fillWidth: true
                        Icon { name: "database"; size: 18; color: themeManager.colors.accent }
                        Label { text: qsTr("设备状态"); color: themeManager.colors.accentText; font.pixelSize: 17; font.bold: true; Layout.fillWidth: true }
                        MipoBadge { text: root.page.devices.length + qsTr(" 台"); tone: "accent"; compact: true }
                    }
                    Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }
                    ListView {
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        clip: true
                        model: root.page.filteredDevices()
                        spacing: 8
                        delegate: Rectangle {
                            required property var modelData
                            width: ListView.view.width
                            height: 46
                            radius: 10
                            color: themeManager.colors.surface
                            border.color: themeManager.colors.border
                            RowLayout {
                                anchors.fill: parent
                                anchors.leftMargin: 12
                                anchors.rightMargin: 12
                                spacing: 10
                                Icon { name: "database"; size: 15; color: modelData.online ? themeManager.colors.success : themeManager.colors.faint }
                                Label { text: modelData.name || modelData.id; color: themeManager.colors.text; font.pixelSize: 13; Layout.fillWidth: true; elide: Text.ElideRight }
                                MipoBadge { text: modelData.online ? qsTr("在线") : qsTr("离线"); tone: modelData.online ? "success" : "neutral"; dot: true; compact: true }
                            }
                        }
                        Label {
                            anchors.centerIn: parent
                            visible: root.page.filteredDevices().length === 0
                            text: root.page.searchQuery.trim().length > 0 ? qsTr("没有匹配的设备") : qsTr("暂无设备状态")
                            color: themeManager.colors.faint
                            font.pixelSize: 13
                        }
                    }
                }
            }
        }
    }
}
