import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "RemoteHelpers.js" as RemoteHelpers

Rectangle {
    id: scrRoot
    required property var remote

    visible: scrRoot.remote.screenPanelOpen
    Layout.preferredWidth: scrRoot.remote.screenPanelWide ? 470 : 350
    Layout.fillHeight: true
    color: scrRoot.remote.cPanel

    Rectangle {
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        anchors.left: parent.left
        width: 1
        color: scrRoot.remote.cBorder
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.leftMargin: 1
        spacing: 0

        // Panel Header + Tab Switcher
        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 54
            color: scrRoot.remote.cPanelAlt
            Rectangle { anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom; height: 1; color: scrRoot.remote.cBorder }

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 10
                anchors.rightMargin: 10
                spacing: 6

                Label { text: qsTr("远程画面信息"); color: scrRoot.remote.cText; font.pixelSize: 12; font.bold: true }
                Item { Layout.fillWidth: true }

                Repeater {
                    model: [
                        { idx: 0, label: qsTr("位置映射") },
                        { idx: 1, label: qsTr("静态画面") },
                        { idx: 2, label: qsTr("省流统计") }
                    ]
                    delegate: RemoteButton {
                        required property var modelData
                        remote: scrRoot.remote
                        text: modelData.label
                        compact: true
                        variant: "ghost"
                        activeState: scrRoot.remote.screenTab === modelData.idx
                        onClicked: scrRoot.remote.screenTab = modelData.idx
                    }
                }

                RemoteButton {
                    remote: scrRoot.remote
                    text: scrRoot.remote.screenPanelWide ? qsTr("收窄") : qsTr("加宽")
                    compact: true
                    onClicked: scrRoot.remote.screenPanelWide = !scrRoot.remote.screenPanelWide
                }
            }
        }

        // TAB 0: Input Position Mapping + Remote Window Text (Zero Video Traffic)
        ColumnLayout {
            visible: scrRoot.remote.screenTab === 0
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.margins: 12
            spacing: 10

            // Visual Mock of Target Agent Window with Live Mapped Input Position
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: mirrorWinCol.implicitHeight + 20
                radius: 12
                color: scrRoot.remote.cBg
                border.color: scrRoot.remote.cAccentBorder
                border.width: 1

                ColumnLayout {
                    id: mirrorWinCol
                    anchors.fill: parent
                    anchors.margins: 10
                    spacing: 8

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 6
                        Rectangle { width: 8; height: 8; radius: 4; color: "#ef4444" }
                        Rectangle { width: 8; height: 8; radius: 4; color: "#f59e0b" }
                        Rectangle { width: 8; height: 8; radius: 4; color: "#10b981" }
                        Label {
                            text: scrRoot.remote.activeConversationTitle.length > 0
                                ? (scrRoot.remote.activeAgentObj().name + " · " + scrRoot.remote.activeConversationTitle)
                                : (scrRoot.remote.remoteWindowTitle.length > 0
                                    ? scrRoot.remote.remoteWindowTitle
                                    : (scrRoot.remote.selectedDeviceLabel() + " · " + scrRoot.remote.activeAgentObj().name))
                            color: scrRoot.remote.cText
                            font.pixelSize: 11
                            font.bold: true
                            elide: Text.ElideRight
                            Layout.fillWidth: true
                        }
                        RemoteBadge {
                            remote: scrRoot.remote
                            visible: scrRoot.remote.remoteDialogs.length > 0
                            text: qsTr("🔔 有弹框待处理")
                            tone: "warning"
                        }
                        RemoteBadge { remote: scrRoot.remote; text: qsTr("0 视频流"); tone: "success" }
                    }

                    Rectangle {
                        Layout.fillWidth: true
                        implicitHeight: 24
                        radius: 6
                        color: scrRoot.remote.cPanelAlt
                        Label {
                            anchors.fill: parent
                            anchors.leftMargin: 8
                            anchors.rightMargin: 8
                            verticalAlignment: Text.AlignVCenter
                            text: qsTr("项目位置：") + (scrRoot.remote.currentProjectDir || "~")
                            color: scrRoot.remote.cMuted
                            font.family: scrRoot.remote.monoFont
                            font.pixelSize: 10
                            elide: Text.ElideMiddle
                        }
                    }

                    // Mirrored Input Box at Corresponding Position
                    Rectangle {
                        Layout.fillWidth: true
                        implicitHeight: Math.max(66, mappedTextLbl.implicitHeight + 26)
                        radius: 8
                        color: scrRoot.remote.cCard
                        border.width: 1.5
                        border.color: scrRoot.remote.draftText.length > 0 ? scrRoot.remote.cAccent : scrRoot.remote.cBorderStrong

                        ColumnLayout {
                            anchors.fill: parent
                            anchors.margins: 8
                            spacing: 4
                            RowLayout {
                                Layout.fillWidth: true
                                Label {
                                    text: qsTr("↳ 目标输入框实时同步位置")
                                    color: scrRoot.remote.cAccent
                                    font.pixelSize: 10
                                    font.bold: true
                                    Layout.fillWidth: true
                                }
                                Label {
                                    text: scrRoot.remote.draftSyncedLength + qsTr(" 字符")
                                    color: scrRoot.remote.cMuted
                                    font.pixelSize: 10
                                }
                            }
                            Label {
                                id: mappedTextLbl
                                Layout.fillWidth: true
                                wrapMode: Text.Wrap
                                text: scrRoot.remote.draftText.length > 0
                                    ? scrRoot.remote.draftText
                                    : (scrRoot.remote.lastInjectedEcho.length > 0
                                        ? (qsTr("最近已写入远程输入框：\n") + scrRoot.remote.lastInjectedEcho)
                                        : qsTr("在左侧输入文字后，将实时对应展示在此目标位置…"))
                                color: scrRoot.remote.draftText.length > 0 ? scrRoot.remote.cText : scrRoot.remote.cMuted
                                font.pixelSize: 12
                            }
                        }
                    }
                }
            }

            RowLayout {
                Layout.fillWidth: true
                Label { text: qsTr("远程窗口状态与输出回传"); color: scrRoot.remote.cText; font.pixelSize: 12; font.bold: true; Layout.fillWidth: true }
                RemoteButton {
                    remote: scrRoot.remote
                    text: qsTr("↻ 读取远程文本")
                    compact: true
                    onClicked: scrRoot.remote.readRemoteOutput()
                }
            }

            Rectangle {
                Layout.fillWidth: true
                Layout.fillHeight: true
                radius: 10
                color: scrRoot.remote.cCard
                border.color: scrRoot.remote.cBorder
                border.width: 1

                ScrollView {
                    anchors.fill: parent
                    anchors.margins: 8
                    clip: true
                    TextArea {
                        readOnly: true
                        selectByMouse: true
                        wrapMode: TextEdit.Wrap
                        text: scrRoot.remote.remoteOutputFeed
                        color: scrRoot.remote.cTextSec
                        font.family: scrRoot.remote.monoFont
                        font.pixelSize: 11
                        background: Rectangle { color: "transparent" }
                    }
                }
            }
        }

        // TAB 1: On-Demand Compressed JPEG Snapshot
        ColumnLayout {
            visible: scrRoot.remote.screenTab === 1
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.margins: 12
            spacing: 10

            RowLayout {
                Layout.fillWidth: true
                spacing: 6
                RemoteButton {
                    remote: scrRoot.remote
                    text: scrRoot.remote.snapshotLoading ? qsTr("抓取中…") : qsTr("📷 抓取一帧压缩画面")
                    variant: "primary"
                    compact: true
                    enabled: !scrRoot.remote.snapshotLoading
                    onClicked: scrRoot.remote.captureRemoteSnapshot()
                }
                RemoteButton {
                    remote: scrRoot.remote
                    text: scrRoot.remote.snapshotQualityLabel()
                    compact: true
                    onClicked: scrRoot.remote.cycleSnapshotQuality()
                }
                RemoteButton {
                    remote: scrRoot.remote
                    text: scrRoot.remote.snapshotIntervalSec === 0 ? qsTr("手动抓取") : (qsTr("每 ") + scrRoot.remote.snapshotIntervalSec + "s")
                    compact: true
                    activeState: scrRoot.remote.snapshotIntervalSec > 0
                    onClicked: scrRoot.remote.cycleSnapshotInterval()
                }
            }

            Rectangle {
                Layout.fillWidth: true
                Layout.fillHeight: true
                radius: 10
                color: scrRoot.remote.isDark ? "#05070d" : "#e2e8f0"
                border.color: scrRoot.remote.cBorder
                border.width: 1
                clip: true

                Image {
                    anchors.fill: parent
                    anchors.margins: 4
                    visible: scrRoot.remote.lastSnapshotDataUrl.length > 0
                    source: scrRoot.remote.lastSnapshotDataUrl
                    fillMode: Image.PreserveAspectFit
                    smooth: true
                }

                ColumnLayout {
                    anchors.centerIn: parent
                    width: parent.width - 36
                    visible: scrRoot.remote.lastSnapshotDataUrl.length === 0
                    spacing: 6
                    Label {
                        Layout.alignment: Qt.AlignHCenter
                        text: qsTr("按需静态快照模式（平时 0 画面流量）")
                        color: scrRoot.remote.cText
                        font.pixelSize: 13
                        font.bold: true
                    }
                    Label {
                        Layout.fillWidth: true
                        horizontalAlignment: Text.AlignHCenter
                        wrapMode: Text.WordWrap
                        color: scrRoot.remote.cMuted
                        font.pixelSize: 11
                        text: qsTr("仅当点击上方「抓取一帧压缩画面」时，才将远程屏幕压缩为几十 KB 的静态 JPEG 回传核对。")
                    }
                }
            }

            RowLayout {
                Layout.fillWidth: true
                Label {
                    text: scrRoot.remote.lastSnapshotMeta.length > 0 ? scrRoot.remote.lastSnapshotMeta : qsTr("尚未抓取画面快照")
                    color: scrRoot.remote.cMuted
                    font.family: scrRoot.remote.monoFont
                    font.pixelSize: 10
                    Layout.fillWidth: true
                }
            }
        }

        // TAB 2: Bandwidth Telemetry & Log
        ColumnLayout {
            visible: scrRoot.remote.screenTab === 2
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.margins: 12
            spacing: 10

            GridLayout {
                Layout.fillWidth: true
                columns: 2
                columnSpacing: 8
                rowSpacing: 8

                Repeater {
                    model: [
                        { title: qsTr("累计发送"), val: RemoteHelpers.formatBytes(scrRoot.remote.totalBytesSent), tone: scrRoot.remote.cAccent },
                        { title: qsTr("累计接收"), val: RemoteHelpers.formatBytes(scrRoot.remote.totalBytesReceived), tone: scrRoot.remote.cCyan },
                        { title: qsTr("对比传统视频流"), val: RemoteHelpers.formatBytes(RemoteHelpers.estimateVideoBytes(scrRoot.remote.elapsedSeconds)), tone: scrRoot.remote.cMuted },
                        { title: qsTr("节省带宽比例"), val: RemoteHelpers.bandwidthSavedPercent(scrRoot.remote.totalBytesSent + scrRoot.remote.totalBytesReceived, scrRoot.remote.elapsedSeconds), tone: scrRoot.remote.cSuccess }
                    ]
                    delegate: Rectangle {
                        required property var modelData
                        Layout.fillWidth: true
                        Layout.preferredWidth: 1
                        height: 62
                        radius: 9
                        color: scrRoot.remote.cCard
                        border.color: scrRoot.remote.cBorder
                        ColumnLayout {
                            anchors.fill: parent
                            anchors.margins: 8
                            spacing: 2
                            Label { text: modelData.title; color: scrRoot.remote.cMuted; font.pixelSize: 10 }
                            Label { text: modelData.val; color: modelData.tone; font.pixelSize: 15; font.bold: true }
                        }
                    }
                }
            }

            ListView {
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                spacing: 4
                model: scrRoot.remote.transferLogs
                delegate: Rectangle {
                    required property var modelData
                    width: ListView.view.width
                    height: 30
                    radius: 6
                    color: scrRoot.remote.cCard
                    border.color: scrRoot.remote.cBorder
                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: 8
                        anchors.rightMargin: 8
                        spacing: 6
                        Label { text: modelData.time; color: scrRoot.remote.cMuted; font.family: scrRoot.remote.monoFont; font.pixelSize: 10 }
                        Label { text: modelData.action; color: scrRoot.remote.cText; font.family: scrRoot.remote.monoFont; font.pixelSize: 10; Layout.fillWidth: true }
                        Label { text: modelData.detail; color: scrRoot.remote.cSuccess; font.family: scrRoot.remote.monoFont; font.pixelSize: 10 }
                    }
                }
            }
        }
    }
}
