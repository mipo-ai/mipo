import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "RemoteHelpers.js" as RemoteHelpers

Rectangle {
    id: sbRoot
    required property var remote

    property bool showOfflineDevices: false
    property bool showAdvancedTools: false

    function onlineDevices() {
        var list = RemoteHelpers._toList(sbRoot.remote.devicesList);
        var out = [];
        for (var i = 0; i < list.length; i++) {
            var d = list[i];
            if (d && (Boolean(d.online) || Boolean(d.isSelf))) out.push(d);
        }
        return out;
    }

    function offlineDevices() {
        var list = RemoteHelpers._toList(sbRoot.remote.devicesList);
        var out = [];
        for (var i = 0; i < list.length; i++) {
            var d = list[i];
            if (d && !d.online && !d.isSelf) out.push(d);
        }
        return out;
    }

    Layout.preferredWidth: 256
    Layout.fillHeight: true
    color: sbRoot.remote.cSidebar

    Rectangle {
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        anchors.right: parent.right
        width: 1
        color: sbRoot.remote.cBorder
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        // ToDesk-style Top Brand + Self Device Status Card
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: brandCol.implicitHeight + 20
            color: sbRoot.remote.cPanel

            Rectangle {
                anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom
                height: 1; color: sbRoot.remote.cBorder
            }

            ColumnLayout {
                id: brandCol
                anchors.fill: parent
                anchors.margins: 10
                spacing: 8

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8
                    Rectangle {
                        width: 28; height: 28; radius: 8
                        color: sbRoot.remote.cAccentSoft
                        border.width: 1; border.color: sbRoot.remote.cAccentBorder
                        Label {
                            anchors.centerIn: parent
                            text: "RD"
                            color: sbRoot.remote.cAccent
                            font.pixelSize: 10
                            font.bold: true
                        }
                    }
                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 1
                        Label {
                            text: qsTr("MIPO HUB 远程桌面")
                            color: sbRoot.remote.cText
                            font.pixelSize: 13
                            font.bold: true
                            elide: Text.ElideRight
                        }
                        Label {
                            text: qsTr("固定刷新 · 超低带宽")
                            color: sbRoot.remote.cMuted
                            font.pixelSize: 10
                            elide: Text.ElideRight
                        }
                    }
                    RemoteButton {
                        remote: sbRoot.remote
                        text: sbRoot.remote.devicesLoading ? "…" : "↻"
                        compact: true
                        variant: "ghost"
                        enabled: !sbRoot.remote.devicesLoading
                        onClicked: sbRoot.remote.refreshDevices()
                    }
                }

                Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: selfRow.implicitHeight + 12
                    radius: 8
                    color: sbRoot.remote.cPanelAlt
                    border.width: 1
                    border.color: sbRoot.remote.cBorder

                    RowLayout {
                        id: selfRow
                        anchors.fill: parent
                        anchors.margins: 8
                        spacing: 8
                        Rectangle {
                            width: 8; height: 8; radius: 4
                            color: sbRoot.remote.cSuccess
                        }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 1
                            Label {
                                text: sbRoot.remote.selfDeviceName || qsTr("本机工作台")
                                color: sbRoot.remote.cText
                                font.pixelSize: 11
                                font.bold: true
                                elide: Text.ElideRight
                                Layout.fillWidth: true
                            }
                            Label {
                                text: qsTr("同账号远程桌面已就绪")
                                color: sbRoot.remote.cMuted
                                font.pixelSize: 10
                                elide: Text.ElideRight
                                Layout.fillWidth: true
                            }
                        }
                        RemoteBadge {
                            remote: sbRoot.remote
                            text: qsTr("本机")
                            tone: "cyan"
                        }
                    }
                }
            }
        }

        // Scrollable Device List & Quick Tools
        ScrollView {
            id: sbScroll
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            contentWidth: availableWidth
            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff

            ColumnLayout {
                width: sbScroll.availableWidth - 20
                x: 10
                y: 10
                spacing: 12

                // Device List ("我的设备")
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 6

                    RowLayout {
                        Layout.fillWidth: true
                        Label {
                            text: qsTr("我的设备 (") + sbRoot.onlineDevices().length + ")"
                            color: sbRoot.remote.cMuted
                            font.pixelSize: 11
                            font.bold: true
                            Layout.fillWidth: true
                        }
                        Label {
                            text: sbRoot.remote.devicesLoading ? qsTr("刷新中…") : qsTr("在线")
                            color: sbRoot.remote.cSuccess
                            font.pixelSize: 10
                        }
                    }

                    Label {
                        Layout.fillWidth: true
                        visible: sbRoot.remote.devicesError.length > 0
                        text: sbRoot.remote.devicesError
                        color: sbRoot.remote.cWarning
                        font.pixelSize: 11
                        wrapMode: Text.WordWrap
                    }

                    Label {
                        Layout.fillWidth: true
                        visible: !sbRoot.remote.devicesLoading && !sbRoot.remote.devicesError && !sbRoot.remote.devicesLocalOnly
                            && sbRoot.onlineDevices().length === 1 && sbRoot.onlineDevices()[0].isSelf
                            && sbRoot.offlineDevices().length === 0
                        text: qsTr("其他电脑登录同一 MIPO 账号后将自动出现在这里，点击即可远程桌面控制。")
                        color: sbRoot.remote.cMuted
                        font.pixelSize: 11
                        wrapMode: Text.WordWrap
                    }

                    Repeater {
                        model: sbRoot.onlineDevices()
                        delegate: Rectangle {
                            id: devRow
                            required property var modelData
                            readonly property bool picked: sbRoot.remote.selectedDeviceId === modelData.deviceId
                            readonly property bool activeCtrl: picked && sbRoot.remote.remoteDesktopConnected
                            Layout.fillWidth: true
                            height: 44
                            radius: 9
                            color: activeCtrl ? sbRoot.remote.cAccentSoft : (picked ? sbRoot.remote.cPanelAlt : (devMa.containsMouse ? sbRoot.remote.cHover : sbRoot.remote.cCard))
                            border.width: 1
                            border.color: activeCtrl ? sbRoot.remote.cAccent : (picked ? sbRoot.remote.cAccentBorder : sbRoot.remote.cBorder)

                            RowLayout {
                                anchors.fill: parent
                                anchors.leftMargin: 10
                                anchors.rightMargin: 8
                                spacing: 8
                                Rectangle {
                                    width: 8; height: 8; radius: 4
                                    color: devRow.modelData.online ? sbRoot.remote.cSuccess : sbRoot.remote.cMuted
                                }
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 1
                                    Label {
                                        text: devRow.modelData.name || devRow.modelData.deviceId
                                        color: sbRoot.remote.cText
                                        font.pixelSize: 12
                                        font.bold: devRow.picked
                                        elide: Text.ElideRight
                                        Layout.fillWidth: true
                                    }
                                    Label {
                                        text: devRow.activeCtrl
                                            ? qsTr("远程控制中 · ") + sbRoot.remote.fixedRefreshIntervalLabel()
                                            : (devRow.modelData.isSelf ? qsTr("本机桌面调试") : qsTr("点击连接远程桌面"))
                                        color: devRow.activeCtrl ? sbRoot.remote.cAccent : sbRoot.remote.cMuted
                                        font.pixelSize: 10
                                        elide: Text.ElideRight
                                        Layout.fillWidth: true
                                    }
                                }
                                RemoteBadge {
                                    remote: sbRoot.remote
                                    text: devRow.activeCtrl ? qsTr("已连") : (devRow.modelData.isSelf ? qsTr("本机") : qsTr("控制"))
                                    tone: devRow.activeCtrl ? "success" : (devRow.modelData.isSelf ? "cyan" : "accent")
                                }
                            }

                            MouseArea {
                                id: devMa
                                anchors.fill: parent
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                onClicked: sbRoot.remote.connectRemoteDesktop(devRow.modelData.deviceId)
                            }
                        }
                    }

                    // Collapsible Offline Devices Toggle
                    Rectangle {
                        id: offlineToggle
                        visible: sbRoot.offlineDevices().length > 0
                        Layout.fillWidth: true
                        height: 24
                        radius: 6
                        color: offToggleMa.containsMouse ? sbRoot.remote.cHover : "transparent"

                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: 4
                            anchors.rightMargin: 4
                            spacing: 4
                            Label {
                                text: (sbRoot.showOfflineDevices ? "▾ " : "▸ ") + qsTr("离线设备 (") + sbRoot.offlineDevices().length + ")"
                                color: sbRoot.remote.cMuted
                                font.pixelSize: 11
                                Layout.fillWidth: true
                            }
                        }

                        MouseArea {
                            id: offToggleMa
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: sbRoot.showOfflineDevices = !sbRoot.showOfflineDevices
                        }
                    }

                    Repeater {
                        model: sbRoot.showOfflineDevices ? sbRoot.offlineDevices() : []
                        delegate: Rectangle {
                            id: offDevRow
                            required property var modelData
                            readonly property bool picked: sbRoot.remote.selectedDeviceId === modelData.deviceId
                            Layout.fillWidth: true
                            height: 30
                            radius: 7
                            opacity: 0.65
                            color: picked ? sbRoot.remote.cAccentSoft : (offMa.containsMouse ? sbRoot.remote.cHover : "transparent")
                            border.width: picked ? 1 : 0
                            border.color: sbRoot.remote.cBorder

                            RowLayout {
                                anchors.fill: parent
                                anchors.leftMargin: 9
                                anchors.rightMargin: 8
                                spacing: 7
                                Rectangle { width: 6; height: 6; radius: 3; color: sbRoot.remote.cMuted }
                                Label {
                                    text: offDevRow.modelData.name || offDevRow.modelData.deviceId
                                    color: sbRoot.remote.cMuted
                                    font.pixelSize: 11
                                    elide: Text.ElideRight
                                    Layout.fillWidth: true
                                }
                            }

                            MouseArea {
                                id: offMa
                                anchors.fill: parent
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                onClicked: sbRoot.remote.selectDevice(offDevRow.modelData.deviceId)
                            }
                        }
                    }
                }

                Rectangle { Layout.fillWidth: true; height: 1; color: sbRoot.remote.cBorder }

                // Compact ToDesk Toolbox
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 6

                    Label {
                        text: qsTr("快捷功能")
                        color: sbRoot.remote.cMuted
                        font.pixelSize: 11
                        font.bold: true
                    }

                    GridLayout {
                        Layout.fillWidth: true
                        columns: 2
                        columnSpacing: 6
                        rowSpacing: 6

                        RemoteButton {
                            remote: sbRoot.remote
                            Layout.fillWidth: true
                            text: qsTr("🖥 远程桌面")
                            compact: true
                            activeState: sbRoot.remote.viewMode === "window"
                            onClicked: sbRoot.remote.switchViewMode("window")
                        }
                        RemoteButton {
                            remote: sbRoot.remote
                            Layout.fillWidth: true
                            text: qsTr("💻 远程终端")
                            compact: true
                            activeState: sbRoot.remote.viewMode === "terminal"
                            onClicked: sbRoot.remote.switchViewMode("terminal")
                        }
                        RemoteButton {
                            remote: sbRoot.remote
                            Layout.fillWidth: true
                            text: qsTr("📱 手机控屏")
                            compact: true
                            activeState: sbRoot.remote.mobileModalOpen
                            onClicked: sbRoot.remote.mobileModalOpen = !sbRoot.remote.mobileModalOpen
                        }
                        RemoteButton {
                            remote: sbRoot.remote
                            Layout.fillWidth: true
                            text: qsTr("📊 流量详情")
                            compact: true
                            activeState: sbRoot.remote.screenPanelOpen
                            onClicked: sbRoot.remote.screenPanelOpen = !sbRoot.remote.screenPanelOpen
                        }
                    }
                }

                // Optional Advanced Tools (Collapsed by default so primary UX stays 100% ToDesk)
                Rectangle {
                    Layout.fillWidth: true
                    height: 24
                    radius: 6
                    color: advMa.containsMouse ? sbRoot.remote.cHover : "transparent"
                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: 4; anchors.rightMargin: 4
                        Label {
                            text: (sbRoot.showAdvancedTools ? "▾ " : "▸ ") + qsTr("高级工具（终端 / 目录 / 对话）")
                            color: sbRoot.remote.cMuted
                            font.pixelSize: 10
                            Layout.fillWidth: true
                        }
                    }
                    MouseArea {
                        id: advMa
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: sbRoot.showAdvancedTools = !sbRoot.showAdvancedTools
                    }
                }

                ColumnLayout {
                    visible: sbRoot.showAdvancedTools
                    Layout.fillWidth: true
                    spacing: 6

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 4
                        TextField {
                            Layout.fillWidth: true
                            Layout.preferredHeight: 28
                            placeholderText: qsTr("远程路径…")
                            text: sbRoot.remote.currentProjectDir
                            color: sbRoot.remote.cText
                            placeholderTextColor: sbRoot.remote.cMuted
                            font.family: sbRoot.remote.monoFont
                            font.pixelSize: 10
                            selectByMouse: true
                            onAccepted: sbRoot.remote.setProjectDir(text)
                            onEditingFinished: sbRoot.remote.setProjectDir(text)
                            background: Rectangle {
                                radius: 7
                                color: sbRoot.remote.cCard
                                border.color: parent.activeFocus ? sbRoot.remote.cAccent : sbRoot.remote.cBorder
                            }
                        }
                        RemoteButton {
                            remote: sbRoot.remote
                            text: sbRoot.remote.dirBrowserOpen ? qsTr("收起") : qsTr("浏览")
                            compact: true
                            onClicked: {
                                sbRoot.remote.dirBrowserOpen = !sbRoot.remote.dirBrowserOpen;
                                if (sbRoot.remote.dirBrowserOpen) sbRoot.remote.browseRemoteDir(sbRoot.remote.currentProjectDir);
                            }
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 6
                        RemoteButton {
                            remote: sbRoot.remote
                            Layout.fillWidth: true
                            text: qsTr("Agent 对话")
                            compact: true
                            activeState: sbRoot.remote.viewMode === "agent"
                            onClicked: sbRoot.remote.switchViewMode("agent")
                        }
                        RemoteButton {
                            remote: sbRoot.remote
                            Layout.fillWidth: true
                            text: sbRoot.remote.gitTotalChanged > 0
                                ? ("Diff (" + sbRoot.remote.gitTotalChanged + ")")
                                : "Diff"
                            compact: true
                            activeState: sbRoot.remote.viewMode === "diff"
                            onClicked: sbRoot.remote.switchViewMode("diff")
                        }
                    }
                }

                Item { Layout.preferredHeight: 8 }
            }
        }

        // Bottom Bandwidth Telemetry Footer
        Rectangle {
            Layout.fillWidth: true
            height: 36
            color: sbRoot.remote.cPanel

            Rectangle {
                anchors.left: parent.left; anchors.right: parent.right; anchors.top: parent.top
                height: 1; color: sbRoot.remote.cBorder
            }

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 10
                anchors.rightMargin: 10
                spacing: 6
                Rectangle {
                    width: 6; height: 6; radius: 3
                    color: sbRoot.remote.streamConnected ? sbRoot.remote.cSuccess : sbRoot.remote.cMuted
                }
                Label {
                    text: "↓ " + RemoteHelpers.formatBytes(sbRoot.remote.totalBytesReceived)
                        + " · ↑ " + RemoteHelpers.formatBytes(sbRoot.remote.totalBytesSent)
                    color: sbRoot.remote.cMuted
                    font.family: sbRoot.remote.monoFont
                    font.pixelSize: 10
                    elide: Text.ElideRight
                    Layout.fillWidth: true
                }
            }
        }
    }
}
