import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "DevStackHelpers.js" as Helpers

ScrollView {
    id: pane
    required property var rootWin
    required property var colors
    contentWidth: availableWidth
    clip: true

    ColumnLayout {
        width: pane.availableWidth
        spacing: 16

        // KPI Row
        RowLayout {
            Layout.fillWidth: true
            spacing: 12

            Repeater {
                model: [
                    { title: qsTr("运行中服务"), value: String(rootWin.runningCount) + " / " + String(rootWin.services.length), sub: qsTr("原生零虚拟化进程"), col: colors.success },
                    { title: qsTr("本地站点"), value: String(rootWin.sites.length), sub: rootWin.sslStatus.caExists ? qsTr("本地根 CA 已就绪") : qsTr("可一键签发 HTTPS"), col: colors.accent },
                    { title: qsTr("项目启动栈"), value: String(rootWin.stacks.length), sub: qsTr("按拓扑顺序一键启停"), col: colors.info },
                    { title: qsTr("监听端口"), value: String(rootWin.ports.length), sub: rootWin.dnsStatus.running ? qsTr("本地 DNS 运行中") : qsTr("点击排查端口占用"), col: colors.warning }
                ]
                delegate: Rectangle {
                    required property var modelData
                    Layout.fillWidth: true
                    height: 92
                    radius: 12
                    color: colors.card
                    border.width: 1
                    border.color: colors.border

                    ColumnLayout {
                        anchors.fill: parent
                        anchors.margins: 14
                        spacing: 4
                        Text { text: modelData.title; color: colors.muted; font.pixelSize: 12 }
                        Text { text: modelData.value; color: modelData.col; font.pixelSize: 22; font.weight: Font.Bold }
                        Text { text: modelData.sub; color: colors.muted; font.pixelSize: 11; elide: Text.ElideRight; Layout.fillWidth: true }
                    }
                }
            }
        }

        // Quick Actions Bar
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: actionRow.implicitHeight + 24
            radius: 12
            color: colors.card
            border.width: 1
            border.color: colors.border

            Flow {
                id: actionRow
                anchors.fill: parent
                anchors.margins: 12
                spacing: 10

                Button {
                    text: qsTr("+ 新建本地站点")
                    onClicked: rootWin.activeTab = "sites"
                }
                Button {
                    text: qsTr("+ 新建项目栈")
                    onClicked: rootWin.activeTab = "stacks"
                }
                Button {
                    text: qsTr("安装 / 下载版本")
                    onClicked: rootWin.installDialogOpen = true
                }
                Button {
                    text: qsTr("生成并复制 PATH Shim")
                    onClicked: rootWin.generateShimsAndNotify()
                }
                Button {
                    text: qsTr("在 MIPO 终端打开")
                    onClicked: rootWin.openMipoSubApp("mipo.netcatty")
                }
                Button {
                    text: qsTr("在 openIDE 打开")
                    onClicked: rootWin.openMipoSubApp("mipo.openide")
                }
                Button {
                    text: qsTr("在抓包工具中调试")
                    onClicked: rootWin.openMipoSubApp("mipo.sniffer")
                }
            }
        }

        // Active Services Quick Strip
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: svcCol.implicitHeight + 28
            radius: 12
            color: colors.card
            border.width: 1
            border.color: colors.border

            ColumnLayout {
                id: svcCol
                anchors.fill: parent
                anchors.margins: 14
                spacing: 10

                RowLayout {
                    Layout.fillWidth: true
                    Text {
                        text: qsTr("常用本地服务状态")
                        color: colors.text
                        font.pixelSize: 15
                        font.weight: Font.DemiBold
                        Layout.fillWidth: true
                    }
                    Button {
                        text: qsTr("管理全部服务 →")
                        onClicked: rootWin.activeTab = "services"
                    }
                }

                Flow {
                    Layout.fillWidth: true
                    spacing: 10
                    Repeater {
                        model: rootWin.services
                        delegate: Rectangle {
                            required property var modelData
                            visible: modelData.visible !== false
                            width: 220
                            height: 76
                            radius: 10
                            color: colors.cardAlt
                            border.width: 1
                            border.color: modelData.running ? colors.success : colors.border

                            RowLayout {
                                anchors.fill: parent
                                anchors.margins: 10
                                spacing: 8
                                Rectangle {
                                    width: 10
                                    height: 10
                                    radius: 5
                                    color: modelData.running ? colors.success : (modelData.installed ? colors.muted : colors.warning)
                                }
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2
                                    Text {
                                        text: String(modelData.name || modelData.id)
                                        color: colors.text
                                        font.pixelSize: 13
                                        font.weight: Font.Medium
                                        elide: Text.ElideRight
                                        Layout.fillWidth: true
                                    }
                                    Text {
                                        text: modelData.installed
                                            ? (modelData.running ? (qsTr("运行中 · :") + modelData.port) : (String(modelData.activeVersion || qsTr("已就绪")) + " · :" + modelData.port))
                                            : qsTr("未发现二进制")
                                        color: colors.muted
                                        font.pixelSize: 11
                                        elide: Text.ElideRight
                                        Layout.fillWidth: true
                                    }
                                }
                                Button {
                                    text: modelData.running ? qsTr("停止") : qsTr("启动")
                                    enabled: modelData.installed
                                    onClicked: modelData.running ? rootWin.stopService(modelData.id) : rootWin.startService(modelData.id, modelData.activeVersion)
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
