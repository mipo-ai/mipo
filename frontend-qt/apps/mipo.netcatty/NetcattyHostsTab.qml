import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "NetcattyHelpers.js" as H

Item {
    id: hostsTab
    required property var hostRoot

    property string selectedGroup: qsTr("全部")
    property string searchQuery: ""
    property string quickSpec: ""
    property string quickPassword: ""
    property string quickProto: "ssh"
    property var groupsList: H.collectGroups(hostRoot.hostsList)
    property var visibleHosts: H.filterHosts(hostRoot.hostsList, selectedGroup, searchQuery)

    onSelectedGroupChanged: visibleHosts = H.filterHosts(hostRoot.hostsList, selectedGroup, searchQuery)
    onSearchQueryChanged: visibleHosts = H.filterHosts(hostRoot.hostsList, selectedGroup, searchQuery)

    Connections {
        target: hostRoot
        function onHostsListChanged() {
            hostsTab.groupsList = H.collectGroups(hostRoot.hostsList);
            hostsTab.visibleHosts = H.filterHosts(hostRoot.hostsList, hostsTab.selectedGroup, hostsTab.searchQuery);
        }
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 16
        spacing: 14

        // Quick Connect & Local Shell Bar
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 62
            radius: 12
            color: hostRoot.cCard
            border.width: 1
            border.color: hostRoot.cBorder

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 14
                anchors.rightMargin: 14
                spacing: 10

                Rectangle {
                    width: 34; height: 34; radius: 9
                    color: hostRoot.cAccentSoft
                    Text {
                        anchors.centerIn: parent
                        text: ">_"
                        font.family: hostRoot.monoFont
                        font.pixelSize: 13
                        font.bold: true
                        color: hostRoot.cAccent
                    }
                }

                ComboBox {
                    id: protoCombo
                    Layout.preferredWidth: 94
                    implicitHeight: 34
                    model: ["SSH", "Telnet"]
                    currentIndex: hostsTab.quickProto === "telnet" ? 1 : 0
                    onActivated: hostsTab.quickProto = currentIndex === 1 ? "telnet" : "ssh"
                }

                NetcattyInput {
                    id: quickSpecField
                    Layout.fillWidth: true
                    placeholderText: qsTr("快速连接：例如 root@192.168.1.10:22 或 10.0.0.5")
                    text: hostsTab.quickSpec
                    cBg: hostRoot.cCardAlt
                    cBorder: hostRoot.cBorder
                    cAccent: hostRoot.cAccent
                    cText: hostRoot.cText
                    cMuted: hostRoot.cMuted
                    onTextChanged: hostsTab.quickSpec = text
                    onAccepted: hostRoot.quickConnectRequested(hostsTab.quickSpec, hostsTab.quickPassword, hostsTab.quickProto)
                }

                NetcattyInput {
                    id: quickPwField
                    Layout.preferredWidth: 168
                    placeholderText: qsTr("密码（可选）")
                    echoMode: TextInput.Password
                    text: hostsTab.quickPassword
                    cBg: hostRoot.cCardAlt
                    cBorder: hostRoot.cBorder
                    cAccent: hostRoot.cAccent
                    cText: hostRoot.cText
                    cMuted: hostRoot.cMuted
                    onTextChanged: hostsTab.quickPassword = text
                    onAccepted: hostRoot.quickConnectRequested(hostsTab.quickSpec, hostsTab.quickPassword, hostsTab.quickProto)
                }

                NetcattyButton {
                    text: qsTr("立即连接")
                    variant: "primary"
                    cAccent: hostRoot.cAccent
                    cAccentHover: hostRoot.cAccentHover
                    onClicked: hostRoot.quickConnectRequested(hostsTab.quickSpec, hostsTab.quickPassword, hostsTab.quickProto)
                }

                Rectangle { width: 1; height: 26; color: hostRoot.cBorder }

                NetcattyButton {
                    text: qsTr("+ 本机终端")
                    cBg: hostRoot.cCardAlt
                    cHover: hostRoot.cHover
                    cBorder: hostRoot.cBorder
                    cText: hostRoot.cText
                    onClicked: hostRoot.openLocalTerminalRequested()
                }
            }
        }

        // Toolbar: Groups + Search + Import + Add Host
        RowLayout {
            Layout.fillWidth: true
            spacing: 10

            Flickable {
                Layout.fillWidth: true
                implicitHeight: 34
                contentWidth: groupRow.implicitWidth
                contentHeight: 34
                clip: true

                Row {
                    id: groupRow
                    spacing: 6
                    Repeater {
                        model: hostsTab.groupsList
                        delegate: Rectangle {
                            required property string modelData
                            readonly property bool active: hostsTab.selectedGroup === modelData
                            height: 30
                            width: grpLabel.implicitWidth + 22
                            radius: 15
                            color: active ? hostRoot.cAccentSoft : hostRoot.cCard
                            border.width: 1
                            border.color: active ? hostRoot.cAccent : hostRoot.cBorder

                            Text {
                                id: grpLabel
                                anchors.centerIn: parent
                                text: modelData
                                font.pixelSize: 12
                                font.weight: active ? Font.DemiBold : Font.Normal
                                color: active ? hostRoot.cAccent : hostRoot.cTextSec
                            }
                            MouseArea {
                                anchors.fill: parent
                                cursorShape: Qt.PointingHandCursor
                                onClicked: hostsTab.selectedGroup = modelData
                            }
                        }
                    }
                }
            }

            NetcattyInput {
                Layout.preferredWidth: 220
                placeholderText: qsTr("搜索名称 / IP / 用户名...")
                text: hostsTab.searchQuery
                cBg: hostRoot.cCard
                cBorder: hostRoot.cBorder
                cAccent: hostRoot.cAccent
                cText: hostRoot.cText
                cMuted: hostRoot.cMuted
                onTextChanged: hostsTab.searchQuery = text
            }

            NetcattyButton {
                text: qsTr("导入 SSH Config")
                cBg: hostRoot.cCard
                cHover: hostRoot.cHover
                cBorder: hostRoot.cBorder
                cText: hostRoot.cText
                onClicked: hostRoot.importSshConfigRequested()
            }

            NetcattyButton {
                text: qsTr("+ 新建主机")
                variant: "primary"
                cAccent: hostRoot.cAccent
                cAccentHover: hostRoot.cAccentHover
                onClicked: hostRoot.openHostEditorRequested(null)
            }
        }

        // Host Cards Grid or Empty State
        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true

            GridView {
                id: hostGrid
                anchors.fill: parent
                visible: hostsTab.visibleHosts.length > 0
                clip: true
                cellWidth: Math.max(300, Math.floor(width / Math.max(1, Math.floor(width / 320))))
                cellHeight: 138
                model: hostsTab.visibleHosts
                ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }

                delegate: Item {
                    required property var modelData
                    width: hostGrid.cellWidth
                    height: hostGrid.cellHeight

                    Rectangle {
                        id: card
                        anchors.fill: parent
                        anchors.margins: 6
                        radius: 12
                        color: cardHover.containsMouse ? hostRoot.cCardAlt : hostRoot.cCard
                        border.width: 1
                        border.color: cardHover.containsMouse ? hostRoot.cAccent : hostRoot.cBorder

                        MouseArea {
                            id: cardHover
                            anchors.fill: parent
                            hoverEnabled: true
                            acceptedButtons: Qt.LeftButton
                            onDoubleClicked: hostRoot.connectHostRequested(String(modelData.id || ""))
                        }

                        ColumnLayout {
                            anchors.fill: parent
                            anchors.margins: 12
                            spacing: 8

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 8

                                Rectangle {
                                    width: 44; height: 22; radius: 6
                                    color: String(modelData.protocol || "ssh") === "telnet"
                                        ? hostRoot.cWarningSoft : hostRoot.cAccentSoft
                                    Text {
                                        anchors.centerIn: parent
                                        text: H.protocolBadgeLabel(modelData.protocol)
                                        font.pixelSize: 10
                                        font.bold: true
                                        color: String(modelData.protocol || "ssh") === "telnet"
                                            ? hostRoot.cWarning : hostRoot.cAccent
                                    }
                                }

                                Text {
                                    Layout.fillWidth: true
                                    text: String(modelData.label || modelData.hostname || qsTr("未命名主机"))
                                    font.pixelSize: 13
                                    font.bold: true
                                    color: hostRoot.cText
                                    elide: Text.ElideRight
                                }

                                Rectangle {
                                    height: 20
                                    width: grpBadge.implicitWidth + 12
                                    radius: 10
                                    color: hostRoot.cCardAlt
                                    border.width: 1
                                    border.color: hostRoot.cBorder
                                    Text {
                                        id: grpBadge
                                        anchors.centerIn: parent
                                        text: String(modelData.group || qsTr("默认分组"))
                                        font.pixelSize: 10
                                        color: hostRoot.cMuted
                                    }
                                }
                            }

                            Text {
                                Layout.fillWidth: true
                                text: (modelData.username ? (String(modelData.username) + "@") : "")
                                    + String(modelData.hostname || "")
                                    + ":" + String(modelData.port || 22)
                                font.family: hostRoot.monoFont
                                font.pixelSize: 12
                                color: hostRoot.cTextSec
                                elide: Text.ElideMiddle
                            }

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 6

                                Text {
                                    Layout.fillWidth: true
                                    text: modelData.hasKey ? qsTr("密钥认证") : (modelData.hasPassword ? qsTr("密码已加密保存") : qsTr("交互/默认密钥"))
                                    font.pixelSize: 11
                                    color: hostRoot.cMuted
                                    elide: Text.ElideRight
                                }

                                NetcattyButton {
                                    text: qsTr("终端")
                                    compact: true
                                    variant: "primary"
                                    cAccent: hostRoot.cAccent
                                    cAccentHover: hostRoot.cAccentHover
                                    onClicked: hostRoot.connectHostRequested(String(modelData.id || ""))
                                }

                                NetcattyButton {
                                    text: "SFTP"
                                    compact: true
                                    visible: String(modelData.protocol || "ssh") === "ssh"
                                    cBg: hostRoot.cCardAlt
                                    cHover: hostRoot.cHover
                                    cBorder: hostRoot.cBorder
                                    cText: hostRoot.cText
                                    onClicked: hostRoot.openSftpHostRequested(String(modelData.id || ""))
                                }

                                NetcattyButton {
                                    text: qsTr("编辑")
                                    compact: true
                                    cBg: hostRoot.cCardAlt
                                    cHover: hostRoot.cHover
                                    cBorder: hostRoot.cBorder
                                    cText: hostRoot.cText
                                    onClicked: hostRoot.openHostEditorRequested(modelData)
                                }

                                NetcattyButton {
                                    text: qsTr("删")
                                    compact: true
                                    variant: "ghost"
                                    cHover: hostRoot.cDangerSoft
                                    cText: hostRoot.cDanger
                                    onClicked: hostRoot.deleteHostRequested(String(modelData.id || ""))
                                }
                            }
                        }
                    }
                }
            }

            // Empty state card
            Rectangle {
                visible: hostsTab.visibleHosts.length === 0
                anchors.centerIn: parent
                width: Math.min(parent.width - 40, 460)
                height: 210
                radius: 14
                color: hostRoot.cCard
                border.width: 1
                border.color: hostRoot.cBorder

                ColumnLayout {
                    anchors.centerIn: parent
                    width: parent.width - 48
                    spacing: 10

                    Text {
                        Layout.alignment: Qt.AlignHCenter
                        text: hostRoot.hostsList.length === 0 ? qsTr("开始使用 MIPO 终端") : qsTr("没有匹配的主机")
                        font.pixelSize: 16
                        font.bold: true
                        color: hostRoot.cText
                    }
                    Text {
                        Layout.fillWidth: true
                        horizontalAlignment: Text.AlignHCenter
                        wrapMode: Text.WordWrap
                        text: hostRoot.hostsList.length === 0
                            ? qsTr("添加你的 SSH / Telnet 服务器（凭据本地 AES-256-GCM 加密存储），或一键导入 ~/.ssh/config、直接启动本机 PTY 终端。")
                            : qsTr("尝试调整分组筛选或搜索关键词。")
                        font.pixelSize: 12
                        color: hostRoot.cMuted
                    }
                    RowLayout {
                        Layout.alignment: Qt.AlignHCenter
                        Layout.topMargin: 6
                        spacing: 10

                        NetcattyButton {
                            text: qsTr("+ 添加主机")
                            variant: "primary"
                            cAccent: hostRoot.cAccent
                            cAccentHover: hostRoot.cAccentHover
                            onClicked: hostRoot.openHostEditorRequested(null)
                        }
                        NetcattyButton {
                            text: qsTr("导入 SSH Config")
                            cBg: hostRoot.cCardAlt
                            cHover: hostRoot.cHover
                            cBorder: hostRoot.cBorder
                            cText: hostRoot.cText
                            onClicked: hostRoot.importSshConfigRequested()
                        }
                        NetcattyButton {
                            text: qsTr("打开本机终端")
                            cBg: hostRoot.cCardAlt
                            cHover: hostRoot.cHover
                            cBorder: hostRoot.cBorder
                            cText: hostRoot.cText
                            onClicked: hostRoot.openLocalTerminalRequested()
                        }
                    }
                }
            }
        }
    }
}
