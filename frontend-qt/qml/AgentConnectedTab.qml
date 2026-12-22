import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Item {
    id: root
    required property var page

    ScrollView {
        id: connectedScroll
        anchors.fill: parent
        clip: true
        contentWidth: availableWidth

        ColumnLayout {
            width: connectedScroll.availableWidth
            spacing: 16

            // Card 1: Connected Devices & Associated MCP Connections
            MipoCard {
                Layout.fillWidth: true
                implicitHeight: devGroupCol.implicitHeight + 36
                elevated: true

                ColumnLayout {
                    id: devGroupCol
                    anchors.fill: parent
                    anchors.margins: 18
                    spacing: 12

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 10
                        Icon { name: "database"; size: 18; color: themeManager.colors.accent }
                        Label {
                            text: qsTr("已连接设备与关联 Agent")
                            color: themeManager.colors.text
                            font.pixelSize: 17
                            font.bold: true
                            Layout.fillWidth: true
                        }
                        MipoBadge {
                            visible: root.page.searchQuery.trim().length > 0
                            text: qsTr("筛选：") + root.page.searchQuery.trim()
                            tone: "accent"
                            compact: true
                        }
                        MipoBadge {
                            text: root.page.onlineDevices() + " / " + root.page.devices.length + qsTr(" 在线")
                            tone: root.page.onlineDevices() > 0 ? "success" : "neutral"
                            dot: true
                            compact: true
                        }
                        MipoBadge {
                            text: qsTr("活跃连接 ") + root.page.filteredConnections().length + qsTr(" 个")
                            tone: root.page.filteredConnections().length > 0 ? "purple" : "neutral"
                            compact: true
                        }
                        MipoButton {
                            variant: "primary"
                            implicitHeight: 30
                            text: qsTr("接入新 Agent")
                            onClicked: root.page.routeRequested("agents.mcp")
                        }
                    }

                    Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

                    Repeater {
                        model: root.page.sortedFilteredDevices()
                        delegate: Rectangle {
                            id: devCard
                            required property var modelData
                            readonly property var devConns: root.page.connectionsForDevice(devCard.modelData.id)
                            readonly property bool devOnline: devCard.modelData.online === true
                            readonly property bool devLocal: root.page.isLocalDevice(devCard.modelData)
                            Layout.fillWidth: true
                            implicitHeight: devCardCol.implicitHeight + 24
                            radius: 12
                            color: themeManager.colors.surfaceRaised
                            border.color: devOnline ? themeManager.colors.successBorder : themeManager.colors.border

                            ColumnLayout {
                                id: devCardCol
                                anchors.fill: parent
                                anchors.margins: 12
                                spacing: 10

                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: 8
                                    Icon {
                                        name: "database"
                                        size: 16
                                        color: devCard.devOnline ? themeManager.colors.success : themeManager.colors.faint
                                    }
                                    Label {
                                        text: devCard.modelData.name || devCard.modelData.id || qsTr("未命名设备")
                                        color: themeManager.colors.text
                                        font.pixelSize: 14
                                        font.bold: true
                                        elide: Text.ElideRight
                                    }
                                    MipoBadge { visible: devCard.devLocal; text: qsTr("此电脑"); tone: "accent"; compact: true }
                                    MipoBadge {
                                        text: devCard.devOnline ? qsTr("在线") : qsTr("离线")
                                        tone: devCard.devOnline ? "success" : "neutral"
                                        dot: true
                                        compact: true
                                    }
                                    MipoBadge {
                                        visible: devCard.devConns.length > 0
                                        text: qsTr("关联连接 ") + devCard.devConns.length
                                        tone: "purple"
                                        compact: true
                                    }
                                    Item { Layout.fillWidth: true }
                                    Label {
                                        visible: Boolean(devCard.modelData.last_seen)
                                        text: qsTr("最近在线：") + root.page.formatTimestamp(devCard.modelData.last_seen)
                                        color: themeManager.colors.faint
                                        font.pixelSize: 11
                                    }
                                }

                                Repeater {
                                    model: devCard.devConns
                                    delegate: Rectangle {
                                        id: devConnRow
                                        required property var modelData
                                        Layout.fillWidth: true
                                        implicitHeight: 52
                                        radius: 9
                                        color: themeManager.colors.surface
                                        border.color: themeManager.colors.borderSubtle

                                        RowLayout {
                                            anchors.fill: parent
                                            anchors.leftMargin: 12
                                            anchors.rightMargin: 10
                                            spacing: 10
                                            Icon {
                                                name: root.page.toList(devConnRow.modelData.scopes).indexOf("browser") >= 0
                                                    ? "agent"
                                                    : (root.page.toList(devConnRow.modelData.scopes).indexOf("apps") >= 0 ? "layers" : "database")
                                                size: 15
                                                color: root.page.toList(devConnRow.modelData.scopes).indexOf("browser") >= 0
                                                    ? themeManager.colors.purple
                                                    : (root.page.toList(devConnRow.modelData.scopes).indexOf("apps") >= 0 ? themeManager.colors.success : themeManager.colors.info)
                                            }
                                            ColumnLayout {
                                                Layout.fillWidth: true
                                                spacing: 2
                                                Label {
                                                    text: devConnRow.modelData.name || devConnRow.modelData.id
                                                    color: themeManager.colors.text
                                                    font.pixelSize: 13
                                                    font.weight: Font.Medium
                                                    elide: Text.ElideRight
                                                    Layout.fillWidth: true
                                                }
                                                Label {
                                                    text: root.page.scopesText(devConnRow.modelData) + qsTr(" · 上次使用：") + (devConnRow.modelData.last_used_at ? root.page.formatTimestamp(devConnRow.modelData.last_used_at) : qsTr("未使用"))
                                                    color: themeManager.colors.faint
                                                    font.pixelSize: 11
                                                    elide: Text.ElideRight
                                                    Layout.fillWidth: true
                                                }
                                            }
                                            MipoButton {
                                                variant: "danger"
                                                implicitHeight: 28
                                                text: qsTr("断开")
                                                onClicked: root.page.toolRequested("center.revoke_mcp_connection", {id: devConnRow.modelData.id})
                                            }
                                        }
                                    }
                                }

                                Label {
                                    visible: devCard.devConns.length === 0
                                    text: qsTr("该设备暂无活跃的 MCP 连接")
                                    color: themeManager.colors.faint
                                    font.pixelSize: 12
                                    Layout.leftMargin: 2
                                }
                            }
                        }
                    }

                    // Fallback: Orphan connections whose device_id is not in devices list
                    Rectangle {
                        visible: root.page.orphanConnections().length > 0
                        Layout.fillWidth: true
                        implicitHeight: orphanCol.implicitHeight + 24
                        radius: 12
                        color: themeManager.colors.surfaceRaised
                        border.color: themeManager.colors.border

                        ColumnLayout {
                            id: orphanCol
                            anchors.fill: parent
                            anchors.margins: 12
                            spacing: 8
                            Label {
                                text: qsTr("其他未匹配设备的 MCP 连接")
                                color: themeManager.colors.textSecondary
                                font.pixelSize: 13
                                font.bold: true
                            }
                            Repeater {
                                model: root.page.orphanConnections()
                                delegate: Rectangle {
                                    id: orphanConnRow
                                    required property var modelData
                                    Layout.fillWidth: true
                                    implicitHeight: 52
                                    radius: 9
                                    color: themeManager.colors.surface
                                    border.color: themeManager.colors.borderSubtle
                                    RowLayout {
                                        anchors.fill: parent
                                        anchors.leftMargin: 12
                                        anchors.rightMargin: 10
                                        spacing: 10
                                        Icon { name: "agent"; size: 15; color: themeManager.colors.accent }
                                        ColumnLayout {
                                            Layout.fillWidth: true
                                            spacing: 2
                                            Label {
                                                text: orphanConnRow.modelData.name || orphanConnRow.modelData.id
                                                color: themeManager.colors.text
                                                font.pixelSize: 13
                                                font.weight: Font.Medium
                                                elide: Text.ElideRight
                                                Layout.fillWidth: true
                                            }
                                            Label {
                                                text: root.page.scopesText(orphanConnRow.modelData) + qsTr(" · 上次使用：") + (orphanConnRow.modelData.last_used_at ? root.page.formatTimestamp(orphanConnRow.modelData.last_used_at) : qsTr("未使用"))
                                                color: themeManager.colors.faint
                                                font.pixelSize: 11
                                                elide: Text.ElideRight
                                                Layout.fillWidth: true
                                            }
                                        }
                                        MipoButton {
                                            variant: "danger"
                                            implicitHeight: 28
                                            text: qsTr("断开")
                                            onClicked: root.page.toolRequested("center.revoke_mcp_connection", {id: orphanConnRow.modelData.id})
                                        }
                                    }
                                }
                            }
                        }
                    }

                    Label {
                        visible: root.page.sortedFilteredDevices().length === 0 && root.page.orphanConnections().length === 0
                        Layout.fillWidth: true
                        Layout.preferredHeight: 72
                        horizontalAlignment: Text.AlignHCenter
                        verticalAlignment: Text.AlignVCenter
                        text: root.page.searchQuery.trim().length > 0 ? qsTr("没有匹配的设备或连接") : qsTr("暂无已连接设备，在客户端登录或通过「MCP 服务」接入后会自动显示")
                        color: themeManager.colors.faint
                        font.pixelSize: 12
                    }
                }
            }

            // Card 2: Authorized AI Agent List
            MipoCard {
                Layout.fillWidth: true
                implicitHeight: agentListCol.implicitHeight + 36

                ColumnLayout {
                    id: agentListCol
                    anchors.fill: parent
                    anchors.margins: 18
                    spacing: 12

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 10
                        Icon { name: "agent"; size: 18; color: themeManager.colors.accent }
                        Label {
                            text: qsTr("已授权的 AI Agent")
                            color: themeManager.colors.text
                            font.pixelSize: 17
                            font.bold: true
                            Layout.fillWidth: true
                        }
                        MipoBadge {
                            visible: root.page.searchQuery.trim().length > 0
                            text: qsTr("筛选：") + root.page.searchQuery.trim()
                            tone: "accent"
                            compact: true
                        }
                        MipoBadge { text: root.page.filteredAgents().length + qsTr(" 个"); tone: "neutral"; compact: true }
                    }

                    Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

                    Repeater {
                        model: root.page.filteredAgents()
                        delegate: Rectangle {
                            id: agentRowCard
                            required property var modelData
                            Layout.fillWidth: true
                            implicitHeight: 76
                            radius: 12
                            color: themeManager.colors.surfaceRaised
                            border.color: themeManager.colors.border

                            RowLayout {
                                anchors.fill: parent
                                anchors.margins: 13
                                spacing: 12
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 4
                                    RowLayout {
                                        Layout.fillWidth: true
                                        spacing: 8
                                        Icon { name: "agent"; size: 16; color: themeManager.colors.accent }
                                        Label {
                                            text: agentRowCard.modelData.name || "Agent"
                                            color: themeManager.colors.text
                                            font.pixelSize: 14
                                            font.bold: true
                                            Layout.fillWidth: true
                                        }
                                        MipoBadge {
                                            text: agentRowCard.modelData.access || "read_only"
                                            tone: root.page.accessTone(agentRowCard.modelData.access)
                                            compact: true
                                        }
                                    }
                                    Label {
                                        text: qsTr("项目范围：") + (root.page.toList(agentRowCard.modelData.projects).length ? root.page.toList(agentRowCard.modelData.projects).join(", ") + qsTr("（含全局记忆）") : qsTr("不限项目")) + qsTr(" · 最近活动：") + root.page.formatTimestamp(agentRowCard.modelData.last_seen_at)
                                        color: themeManager.colors.muted
                                        font.pixelSize: 11
                                        elide: Text.ElideRight
                                        Layout.fillWidth: true
                                    }
                                }
                                MipoButton {
                                    implicitHeight: 30
                                    text: qsTr("配置权限 →")
                                    onClicked: {
                                        root.page.selectedPermissionAgent = String(agentRowCard.modelData.name || "__default__");
                                        root.page.routeRequested("agents.permissions");
                                    }
                                }
                            }
                        }
                    }

                    Label {
                        visible: root.page.filteredAgents().length === 0
                        Layout.fillWidth: true
                        Layout.preferredHeight: 68
                        horizontalAlignment: Text.AlignHCenter
                        verticalAlignment: Text.AlignVCenter
                        text: root.page.searchQuery.trim().length > 0 ? qsTr("没有匹配的 Agent") : qsTr("暂无 Agent")
                        color: themeManager.colors.faint
                        font.pixelSize: 12
                    }
                }
            }
        }
    }
}
