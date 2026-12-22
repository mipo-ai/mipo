import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "RemoteHelpers.js" as RemoteHelpers

ColumnLayout {
    id: codexRoot
    required property var remote
    spacing: 0

    // Top Codex-Style Session Header
    Rectangle {
        Layout.fillWidth: true
        Layout.preferredHeight: 54
        color: codexRoot.remote.cPanel
        Rectangle { anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom; height: 1; color: codexRoot.remote.cBorder }

        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 16
            anchors.rightMargin: 16
            spacing: 8

            Rectangle {
                Layout.preferredWidth: 28
                Layout.preferredHeight: 28
                radius: 7
                color: codexRoot.remote.activeAgentObj().accent || codexRoot.remote.cAccent
                Label {
                    anchors.centerIn: parent
                    text: codexRoot.remote.activeAgentObj().shortTag || "CDX"
                    color: "#ffffff"
                    font.pixelSize: 10
                    font.bold: true
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 1
                RowLayout {
                    spacing: 6
                    Label {
                        text: codexRoot.remote.activeAgentObj().name + qsTr(" · 镜像工作台")
                        color: codexRoot.remote.cText
                        font.pixelSize: 13
                        font.bold: true
                    }
                    RemoteBadge {
                        remote: codexRoot.remote
                        text: codexRoot.remote.selectedDeviceLabel()
                        tone: codexRoot.remote.targetOnline ? "success" : "warning"
                    }
                    RemoteBadge {
                        remote: codexRoot.remote
                        text: RemoteHelpers.channelLabel(codexRoot.remote.currentChannel)
                        tone: "cyan"
                    }
                    RemoteBadge {
                        remote: codexRoot.remote
                        text: qsTr("当前对话：") + (codexRoot.remote.activeConversationTitle || qsTr("新对话"))
                        tone: "accent"
                    }
                }
                Label {
                    text: qsTr("目录：") + (codexRoot.remote.currentProjectDir || qsTr("未选择项目目录"))
                    color: codexRoot.remote.cMuted
                    font.family: codexRoot.remote.monoFont
                    font.pixelSize: 10
                    elide: Text.ElideMiddle
                    Layout.fillWidth: true
                }
            }

            RemoteButton {
                remote: codexRoot.remote
                text: qsTr("+ 新对话")
                compact: true
                onClicked: codexRoot.remote.startNewConversation()
            }
            RemoteButton {
                remote: codexRoot.remote
                text: qsTr("通道: ") + RemoteHelpers.channelLabel(codexRoot.remote.currentChannel)
                compact: true
                onClicked: codexRoot.remote.cycleChannel()
            }
            RemoteButton {
                remote: codexRoot.remote
                text: qsTr("切换紧凑样式")
                compact: true
                onClicked: codexRoot.remote.setUiStyle("antigravity")
            }
            RemoteButton {
                remote: codexRoot.remote
                text: codexRoot.remote.screenPanelOpen ? qsTr("隐藏画面") : qsTr("远程画面")
                compact: true
                activeState: codexRoot.remote.screenPanelOpen
                onClicked: codexRoot.remote.screenPanelOpen = !codexRoot.remote.screenPanelOpen
            }
        }
    }

    // Center Mirrored Codex Thread & Composer
    Rectangle {
        Layout.fillWidth: true
        Layout.fillHeight: true
        color: codexRoot.remote.cBg

        ColumnLayout {
            anchors.fill: parent
            anchors.margins: 16
            spacing: 12

            // Status / Accessibility Banner
            Rectangle {
                visible: codexRoot.remote.statusBanner.length > 0
                Layout.fillWidth: true
                implicitHeight: Math.max(36, codexBannerRow.implicitHeight + 12)
                radius: 8
                color: codexRoot.remote.statusError ? codexRoot.remote.cDangerSoft : codexRoot.remote.cAccentSoft
                border.color: codexRoot.remote.statusError ? codexRoot.remote.cDanger : codexRoot.remote.cAccentBorder
                border.width: 1
                RowLayout {
                    id: codexBannerRow
                    anchors.fill: parent
                    anchors.leftMargin: 10
                    anchors.rightMargin: 10
                    spacing: 8
                    Label {
                        text: codexRoot.remote.statusBanner
                        color: codexRoot.remote.statusError ? codexRoot.remote.cDanger : codexRoot.remote.cText
                        font.pixelSize: 11
                        wrapMode: Text.WordWrap
                        Layout.fillWidth: true
                    }
                    RemoteButton {
                        remote: codexRoot.remote
                        visible: codexRoot.remote.statusPermissionPane.length > 0
                        text: qsTr("一键打开系统授权")
                        variant: "primary"
                        compact: true
                        onClicked: codexRoot.remote.openTargetPermissionSettings()
                    }
                    RemoteButton { remote: codexRoot.remote; text: "×"; compact: true; variant: "ghost"; onClicked: { codexRoot.remote.statusBanner = ""; codexRoot.remote.statusPermissionPane = ""; } }
                }
            }

            // Interactive Remote Popups / Dialogs
            RemoteDialogBanner { remote: codexRoot.remote }

            // Task / Conversation Stream
            ListView {
                id: codexMsgList
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                spacing: 10
                model: codexRoot.remote.currentMessages
                onCountChanged: Qt.callLater(function() { codexMsgList.positionViewAtEnd(); })

                delegate: Rectangle {
                    id: msgBox
                    required property var modelData
                    readonly property bool isUser: modelData.role === "user"
                    width: ListView.view.width
                    implicitHeight: msgCol.implicitHeight + 20
                    radius: 11
                    color: isUser ? codexRoot.remote.cPanel : codexRoot.remote.cCard
                    border.width: 1
                    border.color: modelData.ok === false ? codexRoot.remote.cDanger : (isUser ? codexRoot.remote.cAccentBorder : codexRoot.remote.cBorder)

                    ColumnLayout {
                        id: msgCol
                        anchors.fill: parent
                        anchors.margins: 10
                        spacing: 5

                        RowLayout {
                            Layout.fillWidth: true
                            RemoteBadge {
                                remote: codexRoot.remote
                                text: msgBox.isUser ? qsTr("指令输入") : (msgBox.modelData.agentName || qsTr("远程回传"))
                                tone: msgBox.isUser ? "accent" : (msgBox.modelData.ok === false ? "danger" : "success")
                            }
                            Label {
                                text: msgBox.modelData.meta || ""
                                color: codexRoot.remote.cMuted
                                font.pixelSize: 10
                                Layout.fillWidth: true
                                elide: Text.ElideRight
                            }
                            Label {
                                text: msgBox.modelData.bytesLabel || ""
                                color: codexRoot.remote.cCyan
                                font.family: codexRoot.remote.monoFont
                                font.pixelSize: 10
                            }
                        }

                        TextEdit {
                            Layout.fillWidth: true
                            readOnly: true
                            selectByMouse: true
                            wrapMode: TextEdit.Wrap
                            text: msgBox.modelData.text || ""
                            color: codexRoot.remote.cText
                            font.family: msgBox.isUser ? "" : codexRoot.remote.monoFont
                            font.pixelSize: 12
                        }
                    }
                }

                // Codex Empty Task Welcome State
                ColumnLayout {
                    anchors.centerIn: parent
                    width: Math.min(480, parent.width - 40)
                    visible: codexRoot.remote.currentMessages.length === 0
                    spacing: 10
                    Label {
                        Layout.alignment: Qt.AlignHCenter
                        text: qsTr("对话镜像远程输入框已就绪")
                        color: codexRoot.remote.cText
                        font.pixelSize: 17
                        font.bold: true
                    }
                    Label {
                        Layout.fillWidth: true
                        horizontalAlignment: Text.AlignHCenter
                        wrapMode: Text.WordWrap
                        color: codexRoot.remote.cMuted
                        font.pixelSize: 12
                        text: qsTr("在此输入需求、代码修改指令或调试命令，将仅以纯文本 JSON（约百字节）同步至远程电脑对应位置，彻底省去视频流带宽。")
                    }
                }
            }

            // Codex Rounded Composer Card
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: composerCol.implicitHeight + 18
                radius: 14
                color: codexRoot.remote.cPanel
                border.width: promptArea.activeFocus ? 1.5 : 1
                border.color: promptArea.activeFocus ? codexRoot.remote.cAccent : codexRoot.remote.cBorderStrong

                ColumnLayout {
                    id: composerCol
                    anchors.fill: parent
                    anchors.margins: 10
                    spacing: 8

                    ScrollView {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 82
                        clip: true
                        TextArea {
                            id: promptArea
                            wrapMode: TextEdit.Wrap
                            selectByMouse: true
                            placeholderText: qsTr("向远程「") + codexRoot.remote.activeAgentObj().name + qsTr("」输入指令…（Enter 发送，Shift+Enter 换行）")
                            placeholderTextColor: codexRoot.remote.cMuted
                            color: codexRoot.remote.cText
                            font.pixelSize: 13
                            text: codexRoot.remote.draftText
                            onTextChanged: codexRoot.remote.onDraftEdited(text)
                            background: Rectangle { color: "transparent" }
                            Keys.onReturnPressed: function(event) {
                                if (event.modifiers & Qt.ShiftModifier) {
                                    event.accepted = false;
                                } else {
                                    event.accepted = true;
                                    codexRoot.remote.sendPrompt();
                                }
                            }
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 6

                        RemoteButton { remote: codexRoot.remote; text: qsTr("聚焦窗口"); compact: true; onClicked: codexRoot.remote.triggerQuickAction("focus") }
                        RemoteButton { remote: codexRoot.remote; text: qsTr("继续"); compact: true; onClicked: codexRoot.remote.triggerQuickAction("continue") }
                        RemoteButton { remote: codexRoot.remote; text: qsTr("允许(Enter)"); compact: true; onClicked: codexRoot.remote.triggerQuickAction("approve") }
                        RemoteButton { remote: codexRoot.remote; text: qsTr("停止(Esc)"); compact: true; variant: "danger"; onClicked: codexRoot.remote.triggerQuickAction("stop") }
                        RemoteButton { remote: codexRoot.remote; text: qsTr("同步回复"); compact: true; onClicked: codexRoot.remote.readRemoteOutput() }

                        Item { Layout.fillWidth: true }

                        CheckBox {
                            checked: codexRoot.remote.liveMirrorDraft
                            text: qsTr("实时映射预览")
                            font.pixelSize: 11
                            onToggled: codexRoot.remote.liveMirrorDraft = checked
                        }
                        CheckBox {
                            checked: codexRoot.remote.autoSubmitOnSend
                            text: qsTr("自动提交")
                            font.pixelSize: 11
                            onToggled: codexRoot.remote.autoSubmitOnSend = checked
                        }
                        RemoteButton {
                            remote: codexRoot.remote
                            text: codexRoot.remote.sending ? qsTr("发送中…") : qsTr("发送 ↵")
                            variant: "primary"
                            enabled: !codexRoot.remote.sending && codexRoot.remote.draftText.trim().length > 0
                            onClicked: codexRoot.remote.sendPrompt()
                        }
                    }
                }
            }
        }
    }
}
