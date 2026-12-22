import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Rectangle {
    id: sidebar
    required property var rootWin
    required property var colors

    width: 218
    color: colors.sidebar
    border.width: 1
    border.color: colors.border

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 12
        spacing: 8

        RowLayout {
            Layout.fillWidth: true
            spacing: 10
            Rectangle {
                width: 32
                height: 32
                radius: 8
                gradient: Gradient {
                    GradientStop { position: 0.0; color: "#0F766E" }
                    GradientStop { position: 1.0; color: "#14B8A6" }
                }
                Text {
                    anchors.centerIn: parent
                    text: "DS"
                    color: "#FFFFFF"
                    font.pixelSize: 13
                    font.weight: Font.Bold
                }
            }
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 1
                Text {
                    text: qsTr("全栈环境工坊")
                    color: colors.text
                    font.pixelSize: 14
                    font.weight: Font.DemiBold
                    elide: Text.ElideRight
                    Layout.fillWidth: true
                }
                Text {
                    text: rootWin.platformInfo.os ? (String(rootWin.platformInfo.os) + " / " + String(rootWin.platformInfo.arch)) : qsTr("原生环境编排")
                    color: colors.muted
                    font.pixelSize: 11
                }
            }
        }

        Rectangle {
            Layout.fillWidth: true
            height: 1
            color: colors.border
        }

        Repeater {
            model: [
                { key: "overview", label: qsTr("环境总览"), badge: String(rootWin.runningCount) },
                { key: "stacks", label: qsTr("项目启动栈"), badge: String(rootWin.stacks.length) },
                { key: "sites", label: qsTr("本地站点"), badge: String(rootWin.sites.length) },
                { key: "services", label: qsTr("服务管理"), badge: String(rootWin.services.length) },
                { key: "runtimes", label: qsTr("语言运行时"), badge: String(rootWin.runtimes.length) },
                { key: "tools", label: qsTr("网络与诊断"), badge: String(rootWin.ports.length) }
            ]
            delegate: Rectangle {
                required property var modelData
                readonly property bool selected: rootWin.activeTab === modelData.key
                Layout.fillWidth: true
                height: 36
                radius: 8
                color: selected ? colors.accentSoft : (navMa.containsMouse ? colors.hover : "transparent")
                border.width: selected ? 1 : 0
                border.color: selected ? colors.accent : "transparent"

                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 10
                    anchors.rightMargin: 10
                    Text {
                        text: modelData.label
                        color: selected ? colors.accent : colors.text
                        font.pixelSize: 13
                        font.weight: selected ? Font.DemiBold : Font.Normal
                        Layout.fillWidth: true
                        elide: Text.ElideRight
                    }
                    Rectangle {
                        visible: Number(modelData.badge || 0) > 0
                        height: 20
                        width: Math.max(22, badgeTxt.implicitWidth + 10)
                        radius: 10
                        color: selected ? colors.accent : colors.cardAlt
                        Text {
                            id: badgeTxt
                            anchors.centerIn: parent
                            text: modelData.badge
                            color: selected ? "#FFFFFF" : colors.muted
                            font.pixelSize: 11
                            font.weight: Font.Medium
                        }
                    }
                }

                MouseArea {
                    id: navMa
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: rootWin.activeTab = modelData.key
                }
            }
        }

        Item { Layout.fillHeight: true }

        // Keep running toggle
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: keepCol.implicitHeight + 16
            radius: 8
            color: colors.card
            border.width: 1
            border.color: colors.border

            ColumnLayout {
                id: keepCol
                anchors.fill: parent
                anchors.margins: 8
                spacing: 6
                RowLayout {
                    Layout.fillWidth: true
                    Text {
                        text: qsTr("退出保留服务")
                        color: colors.text
                        font.pixelSize: 12
                        Layout.fillWidth: true
                    }
                    CheckBox {
                        checked: rootWin.keepRunningOnExit
                        onToggled: rootWin.toggleKeepRunningOnExit(checked)
                    }
                }
                Button {
                    Layout.fillWidth: true
                    text: qsTr("配置与日志抽屉")
                    onClicked: rootWin.drawerOpen = true
                }
                Button {
                    Layout.fillWidth: true
                    text: qsTr("模块显隐定制")
                    onClicked: rootWin.modulesDialogOpen = true
                }
                Button {
                    Layout.fillWidth: true
                    text: qsTr("打开数据目录")
                    onClicked: rootWin.openDataFolder("")
                }
            }
        }
    }
}
