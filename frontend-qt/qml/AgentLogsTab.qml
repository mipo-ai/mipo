import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Item {
    id: root
    required property var page

    MipoCard {
        anchors.fill: parent
        ColumnLayout {
            anchors.fill: parent
            anchors.margins: 20
            spacing: 12

            RowLayout {
                Layout.fillWidth: true
                spacing: 12
                Label {
                    text: root.page.connectionManageTab === 1 ? qsTr("访问密钥 Token") : qsTr("连接日志")
                    color: themeManager.colors.text
                    font.pixelSize: 17
                    font.bold: true
                    Layout.fillWidth: true
                }
                MipoIconTabStrip {
                    alwaysShowLabels: true
                    activeKey: root.page.connectionManageTab === 1 ? 1 : 0
                    items: [
                        { key: 0, icon: "list", label: qsTr("连接记录"), badge: String(root.page.filteredConnections().length) },
                        { key: 1, icon: "key", label: qsTr("访问密钥 Token"), badge: String(root.page.filteredTokens().length) }
                    ]
                    onItemSelected: function(key) { root.page.connectionManageTab = Number(key); }
                }
            }

            Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

            // Tab 0: Connection History
            ListView {
                visible: root.page.connectionManageTab !== 1
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                model: root.page.filteredConnections()
                spacing: 8
                delegate: Rectangle {
                    id: logConnRow
                    required property var modelData
                    readonly property bool isThisMac: Boolean((root.page.deviceId && logConnRow.modelData.device_id === root.page.deviceId) || (root.page.appsMcpDeviceId && logConnRow.modelData.device_id === root.page.appsMcpDeviceId))
                    width: ListView.view.width
                    height: 72
                    radius: 12
                    color: themeManager.colors.surfaceRaised
                    border.color: themeManager.colors.border
                    RowLayout {
                        anchors.fill: parent
                        anchors.margins: 13
                        spacing: 12
                        Icon { name: "history"; size: 17; color: themeManager.colors.accent }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 3
                            RowLayout {
                                spacing: 8
                                Label { text: logConnRow.modelData.name || logConnRow.modelData.id; color: themeManager.colors.text; font.pixelSize: 14; font.weight: Font.Medium; elide: Text.ElideRight }
                                MipoBadge {
                                    visible: Boolean(logConnRow.modelData.device_name || logConnRow.isThisMac)
                                    text: logConnRow.isThisMac
                                        ? (qsTr("此电脑 (") + (logConnRow.modelData.device_name || root.page.deviceName || qsTr("本机")) + ")")
                                        : String(logConnRow.modelData.device_name || "")
                                    tone: logConnRow.isThisMac ? "accent" : "neutral"
                                    compact: true
                                }
                                MipoBadge { text: root.page.scopesText(logConnRow.modelData); tone: "info"; compact: true }
                                Item { Layout.fillWidth: true }
                            }
                            Label {
                                text: qsTr("创建：") + root.page.formatTimestamp(logConnRow.modelData.created_at) + qsTr(" · 最近使用：") + root.page.formatTimestamp(logConnRow.modelData.last_used_at)
                                color: themeManager.colors.faint
                                font.pixelSize: 11
                                Layout.fillWidth: true
                                elide: Text.ElideRight
                            }
                        }
                        MipoButton {
                            variant: "danger"
                            implicitHeight: 30
                            text: qsTr("断开")
                            onClicked: root.page.toolRequested("center.revoke_mcp_connection", {id: logConnRow.modelData.id})
                        }
                    }
                }
                Label {
                    anchors.centerIn: parent
                    visible: root.page.filteredConnections().length === 0
                    text: root.page.searchQuery.trim().length > 0 ? qsTr("没有匹配的连接记录") : qsTr("暂无连接日志")
                    color: themeManager.colors.faint
                }
            }

            // Tab 1: Access Tokens
            ListView {
                visible: root.page.connectionManageTab === 1
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                model: root.page.filteredTokens()
                spacing: 8
                delegate: Rectangle {
                    id: logTokRow
                    required property var modelData
                    width: ListView.view.width
                    height: 64
                    radius: 12
                    color: themeManager.colors.surfaceRaised
                    border.color: themeManager.colors.border
                    RowLayout {
                        anchors.fill: parent
                        anchors.margins: 13
                        spacing: 12
                        Icon { name: "shield"; size: 16; color: logTokRow.modelData.revoked ? themeManager.colors.faint : themeManager.colors.info }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2
                            Label { text: logTokRow.modelData.name || logTokRow.modelData.device_name || logTokRow.modelData.id || "Token"; color: themeManager.colors.text; font.pixelSize: 13; Layout.fillWidth: true; elide: Text.ElideRight }
                            Label {
                                text: (root.page.scopesText(logTokRow.modelData) || "Memory MCP") + qsTr(" · 最近使用：") + (logTokRow.modelData.last_used_at ? root.page.formatTimestamp(logTokRow.modelData.last_used_at) : qsTr("未使用"))
                                color: themeManager.colors.faint
                                font.pixelSize: 11
                                Layout.fillWidth: true
                                elide: Text.ElideRight
                            }
                        }
                        MipoBadge { visible: logTokRow.modelData.revoked === true; text: qsTr("已撤销"); tone: "neutral"; compact: true }
                        MipoButton {
                            visible: logTokRow.modelData.revoked !== true
                            variant: "danger"
                            implicitHeight: 30
                            text: qsTr("撤销")
                            onClicked: root.page.hostRequested("memory.revoke_token", {id: logTokRow.modelData.id})
                        }
                    }
                }
                Label {
                    anchors.centerIn: parent
                    visible: root.page.filteredTokens().length === 0
                    text: root.page.searchQuery.trim().length > 0 ? qsTr("没有匹配的 Token") : qsTr("暂无访问密钥，完成接入或登录设备后会自动生成")
                    color: themeManager.colors.faint
                }
            }
        }
    }
}
