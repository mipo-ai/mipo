import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Rectangle {
    id: termStage
    required property var remote

    property string cmdDraft: ""

    color: remote.cBg

    function currentOutputText() {
        var sid = termStage.remote.activePtyId;
        if (!sid) return "";
        return String(termStage.remote.ptyOutputById[sid] || "");
    }

    function sendCommandLine() {
        var line = cmdDraft;
        cmdDraft = "";
        termStage.remote.writePtyInput(line + "\r");
    }

    Connections {
        target: termStage.remote
        function onPtyOutputByIdChanged() {
            Qt.callLater(function() {
                if (termScroll.ScrollBar.vertical) {
                    termScroll.ScrollBar.vertical.position = Math.max(0, 1.0 - termScroll.ScrollBar.vertical.size);
                }
            });
        }
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        RemoteModeBar { remote: termStage.remote }

        // PTY Session Tabs & Quick Launch Bar
        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 44
            color: termStage.remote.cPanelAlt
            Rectangle { anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom; height: 1; color: termStage.remote.cBorder }

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 12
                anchors.rightMargin: 12
                spacing: 6

                ScrollView {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    clip: true
                    ScrollBar.vertical.policy: ScrollBar.AlwaysOff
                    Row {
                        anchors.verticalCenter: parent.verticalCenter
                        spacing: 6
                        Repeater {
                            model: termStage.remote.ptySessions
                            delegate: Rectangle {
                                id: tabChip
                                required property var modelData
                                readonly property bool picked: termStage.remote.activePtyId === String(modelData.sessionId || "")
                                height: 28
                                width: chipRow.implicitWidth + 14
                                radius: 7
                                color: picked ? termStage.remote.cAccentSoft : termStage.remote.cCard
                                border.width: 1
                                border.color: picked ? termStage.remote.cAccent : termStage.remote.cBorder

                                RowLayout {
                                    id: chipRow
                                    anchors.centerIn: parent
                                    spacing: 6
                                    Rectangle {
                                        width: 6; height: 6; radius: 3
                                        color: tabChip.modelData.alive !== false ? termStage.remote.cSuccess : termStage.remote.cMuted
                                    }
                                    Label {
                                        text: String(tabChip.modelData.title || tabChip.modelData.sessionId || "shell")
                                        color: termStage.remote.cText
                                        font.pixelSize: 11
                                        font.bold: tabChip.picked
                                    }
                                    Label {
                                        text: "✕"
                                        color: termStage.remote.cMuted
                                        font.pixelSize: 10
                                        MouseArea {
                                            anchors.fill: parent
                                            cursorShape: Qt.PointingHandCursor
                                            onClicked: termStage.remote.closePtySession(String(tabChip.modelData.sessionId || ""))
                                        }
                                    }
                                }

                                MouseArea {
                                    anchors.fill: parent
                                    z: -1
                                    cursorShape: Qt.PointingHandCursor
                                    onClicked: termStage.remote.selectPtySession(String(tabChip.modelData.sessionId || ""))
                                }
                            }
                        }
                    }
                }

                RemoteButton {
                    remote: termStage.remote
                    text: qsTr("+ Shell")
                    variant: "primary"
                    compact: true
                    onClicked: termStage.remote.openPtySession("", "")
                }
                Repeater {
                    model: {
                        var out = [];
                        var list = termStage.remote.agentsList || [];
                        for (var i = 0; i < list.length; i++) {
                            var a = list[i];
                            if (!a || a.id === "desktop") continue;
                            var cmd = String(a.cliCommand || a.cliBin || a.cliPath || "").trim();
                            if (cmd.length > 0 || a.cliAvailable === true) {
                                out.push({ name: String(a.name || a.id), cmd: cmd || String(a.id) });
                            }
                            if (out.length >= 3) break;
                        }
                        return out;
                    }
                    delegate: RemoteButton {
                        required property var modelData
                        remote: termStage.remote
                        text: modelData.name
                        compact: true
                        onClicked: termStage.remote.openPtySession(modelData.cmd, modelData.name + " PTY")
                    }
                }
            }
        }

        // Terminal Output Viewport
        Rectangle {
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.margins: 10
            radius: 10
            color: termStage.remote.isDark ? "#060a14" : "#0f172a"
            border.width: 1
            border.color: termStage.remote.cBorder
            clip: true

            ScrollView {
                id: termScroll
                anchors.fill: parent
                anchors.margins: 10
                visible: termStage.remote.activePtyId.length > 0
                clip: true

                TextArea {
                    id: termOutputArea
                    readOnly: true
                    selectByMouse: true
                    wrapMode: TextEdit.WrapAnywhere
                    text: termStage.currentOutputText()
                    color: "#e2e8f0"
                    font.family: termStage.remote.monoFont
                    font.pixelSize: 12
                    background: null
                }
            }

            // Empty Terminal Launcher
            ColumnLayout {
                anchors.centerIn: parent
                width: Math.min(parent.width - 48, 460)
                visible: termStage.remote.activePtyId.length === 0
                spacing: 12

                Label {
                    Layout.alignment: Qt.AlignHCenter
                    text: qsTr("交互式远程终端已就绪")
                    color: "#f8fafc"
                    font.pixelSize: 16
                    font.bold: true
                }
                Label {
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.WordWrap
                    color: "#94a3b8"
                    font.pixelSize: 12
                    text: qsTr("基于持久 PTY 伪终端（macOS / Windows ConPTY / Linux / WSL），无需 GUI 辅助功能权限，可直接在远程目录运行 Shell 或交互式 CLI Agent。")
                }
                RowLayout {
                    Layout.alignment: Qt.AlignHCenter
                    spacing: 8
                    RemoteButton {
                        remote: termStage.remote
                        text: qsTr("打开远程 Shell")
                        variant: "primary"
                        onClicked: termStage.remote.openPtySession("", "")
                    }
                }
            }
        }

        // Quick Control Keys & Interactive Command Input
        Rectangle {
            Layout.fillWidth: true
            Layout.margins: 10
            Layout.topMargin: 0
            implicitHeight: termInputCol.implicitHeight + 14
            radius: 10
            color: termStage.remote.cCard
            border.width: 1
            border.color: termStage.remote.cBorder

            ColumnLayout {
                id: termInputCol
                anchors.fill: parent
                anchors.margins: 8
                spacing: 6

                Flow {
                    Layout.fillWidth: true
                    spacing: 6
                    RemoteButton { remote: termStage.remote; text: "Ctrl+C"; compact: true; variant: "danger"; enabled: termStage.remote.activePtyId.length > 0; onClicked: termStage.remote.writePtyInput("\u0003") }
                    RemoteButton { remote: termStage.remote; text: "Ctrl+D"; compact: true; enabled: termStage.remote.activePtyId.length > 0; onClicked: termStage.remote.writePtyInput("\u0004") }
                    RemoteButton { remote: termStage.remote; text: "Tab"; compact: true; enabled: termStage.remote.activePtyId.length > 0; onClicked: termStage.remote.writePtyInput("\t") }
                    RemoteButton { remote: termStage.remote; text: "Enter"; compact: true; enabled: termStage.remote.activePtyId.length > 0; onClicked: termStage.remote.writePtyInput("\r") }
                    RemoteButton { remote: termStage.remote; text: "↑"; compact: true; enabled: termStage.remote.activePtyId.length > 0; onClicked: termStage.remote.writePtyInput("\u001b[A") }
                    RemoteButton { remote: termStage.remote; text: "↓"; compact: true; enabled: termStage.remote.activePtyId.length > 0; onClicked: termStage.remote.writePtyInput("\u001b[B") }
                    RemoteButton { remote: termStage.remote; text: qsTr("清空屏幕"); compact: true; enabled: termStage.remote.activePtyId.length > 0; onClicked: termStage.remote.clearActivePtyOutput() }
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8

                    TextField {
                        id: cmdField
                        Layout.fillWidth: true
                        Layout.preferredHeight: 36
                        text: termStage.cmdDraft
                        placeholderText: termStage.remote.activePtyId.length > 0
                            ? qsTr("输入命令按 Enter 发送到远程 PTY…")
                            : qsTr("先点击上方「+ Shell」启动远程终端")
                        placeholderTextColor: termStage.remote.cMuted
                        color: termStage.remote.cText
                        font.family: termStage.remote.monoFont
                        font.pixelSize: 12
                        enabled: termStage.remote.activePtyId.length > 0
                        background: Rectangle { radius: 8; color: termStage.remote.cPanelAlt; border.color: cmdField.activeFocus ? termStage.remote.cAccent : termStage.remote.cBorder }
                        onTextChanged: termStage.cmdDraft = text
                        onAccepted: termStage.sendCommandLine()
                    }

                    RemoteButton {
                        remote: termStage.remote
                        text: qsTr("执行 ↵")
                        variant: "primary"
                        enabled: termStage.remote.activePtyId.length > 0
                        onClicked: termStage.sendCommandLine()
                    }
                }
            }
        }
    }
}
