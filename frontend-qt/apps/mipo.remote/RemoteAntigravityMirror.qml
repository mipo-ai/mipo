import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "RemoteHelpers.js" as RemoteHelpers

ColumnLayout {
    id: agRoot
    required property var remote
    spacing: 0

    // Top Antigravity-Style Header
    Rectangle {
        Layout.fillWidth: true
        Layout.preferredHeight: 54
        color: agRoot.remote.cPanel
        Rectangle { anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom; height: 1; color: agRoot.remote.cBorder }

        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 16
            anchors.rightMargin: 16
            spacing: 8

            Rectangle {
                Layout.preferredWidth: 28
                Layout.preferredHeight: 28
                radius: 14
                gradient: Gradient {
                    GradientStop { position: 0.0; color: "#6366f1" }
                    GradientStop { position: 1.0; color: "#8b5cf6" }
                }
                Label { anchors.centerIn: parent; text: "✦"; color: "#ffffff"; font.pixelSize: 13 }
            }

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 1
                RowLayout {
                    spacing: 6
                    Label {
                        text: agRoot.remote.activeAgentObj().name + qsTr(" · 紧凑镜像")
                        color: agRoot.remote.cText
                        font.pixelSize: 13
                        font.bold: true
                    }
                    RemoteBadge {
                        remote: agRoot.remote
                        text: agRoot.remote.selectedDeviceLabel()
                        tone: agRoot.remote.targetOnline ? "success" : "warning"
                    }
                    RemoteBadge { remote: agRoot.remote; text: qsTr("低带宽对话流"); tone: "accent" }
                    RemoteBadge {
                        remote: agRoot.remote
                        text: qsTr("当前对话：") + (agRoot.remote.activeConversationTitle || qsTr("新对话"))
                        tone: "cyan"
                    }
                }
                Label {
                    text: qsTr("工作区：") + (agRoot.remote.currentProjectDir || qsTr("未指定"))
                    color: agRoot.remote.cMuted
                    font.family: agRoot.remote.monoFont
                    font.pixelSize: 10
                    elide: Text.ElideMiddle
                    Layout.fillWidth: true
                }
            }

            RemoteButton {
                remote: agRoot.remote
                text: qsTr("+ 新对话")
                compact: true
                onClicked: agRoot.remote.startNewConversation()
            }
            RemoteButton {
                remote: agRoot.remote
                text: qsTr("通道: ") + RemoteHelpers.channelLabel(agRoot.remote.currentChannel)
                compact: true
                onClicked: agRoot.remote.cycleChannel()
            }
            RemoteButton {
                remote: agRoot.remote
                text: qsTr("切换对话样式")
                compact: true
                onClicked: agRoot.remote.setUiStyle("codex")
            }
            RemoteButton {
                remote: agRoot.remote
                text: agRoot.remote.screenPanelOpen ? qsTr("隐藏画面") : qsTr("远程画面")
                compact: true
                activeState: agRoot.remote.screenPanelOpen
                onClicked: agRoot.remote.screenPanelOpen = !agRoot.remote.screenPanelOpen
            }
        }
    }

    Rectangle {
        Layout.fillWidth: true
        Layout.fillHeight: true
        color: agRoot.remote.cBg

        ColumnLayout {
            anchors.fill: parent
            anchors.margins: 16
            spacing: 12

            Rectangle {
                visible: agRoot.remote.statusBanner.length > 0
                Layout.fillWidth: true
                implicitHeight: Math.max(36, agBannerRow.implicitHeight + 12)
                radius: 8
                color: agRoot.remote.statusError ? agRoot.remote.cDangerSoft : agRoot.remote.cAccentSoft
                border.color: agRoot.remote.statusError ? agRoot.remote.cDanger : agRoot.remote.cAccentBorder
                border.width: 1
                RowLayout {
                    id: agBannerRow
                    anchors.fill: parent
                    anchors.leftMargin: 10
                    anchors.rightMargin: 10
                    spacing: 8
                    Label {
                        text: agRoot.remote.statusBanner
                        color: agRoot.remote.statusError ? agRoot.remote.cDanger : agRoot.remote.cText
                        font.pixelSize: 11
                        wrapMode: Text.WordWrap
                        Layout.fillWidth: true
                    }
                    RemoteButton {
                        remote: agRoot.remote
                        visible: agRoot.remote.statusPermissionPane.length > 0
                        text: qsTr("一键打开系统授权")
                        variant: "primary"
                        compact: true
                        onClicked: agRoot.remote.openTargetPermissionSettings()
                    }
                    RemoteButton { remote: agRoot.remote; text: "×"; compact: true; variant: "ghost"; onClicked: { agRoot.remote.statusBanner = ""; agRoot.remote.statusPermissionPane = ""; } }
                }
            }

            RemoteDialogBanner { remote: agRoot.remote }

            ListView {
                id: agMsgList
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                spacing: 10
                model: agRoot.remote.currentMessages
                onCountChanged: Qt.callLater(function() { agMsgList.positionViewAtEnd(); })

                delegate: Rectangle {
                    id: agBubble
                    required property var modelData
                    readonly property bool isUser: modelData.role === "user"
                    width: ListView.view.width
                    implicitHeight: agCol.implicitHeight + 20
                    radius: 12
                    color: isUser ? agRoot.remote.cAccentSoft : agRoot.remote.cCard
                    border.width: 1
                    border.color: modelData.ok === false ? agRoot.remote.cDanger : (isUser ? agRoot.remote.cAccentBorder : agRoot.remote.cBorder)

                    ColumnLayout {
                        id: agCol
                        anchors.fill: parent
                        anchors.margins: 10
                        spacing: 6
                        RowLayout {
                            Layout.fillWidth: true
                            RemoteBadge {
                                remote: agRoot.remote
                                text: agBubble.isUser ? qsTr("已映射输入") : "✦ " + (agBubble.modelData.agentName || "Agent")
                                tone: agBubble.isUser ? "accent" : (agBubble.modelData.ok === false ? "danger" : "cyan")
                            }
                            Label {
                                text: agBubble.modelData.meta || ""
                                color: agRoot.remote.cMuted
                                font.pixelSize: 10
                                Layout.fillWidth: true
                                elide: Text.ElideRight
                            }
                            Label {
                                text: agBubble.modelData.bytesLabel || ""
                                color: agRoot.remote.cSuccess
                                font.family: agRoot.remote.monoFont
                                font.pixelSize: 10
                            }
                        }
                        TextEdit {
                            Layout.fillWidth: true
                            readOnly: true
                            selectByMouse: true
                            wrapMode: TextEdit.Wrap
                            text: agBubble.modelData.text || ""
                            color: agRoot.remote.cText
                            font.pixelSize: 13
                        }
                    }
                }

                ColumnLayout {
                    anchors.centerIn: parent
                    width: Math.min(480, parent.width - 40)
                    visible: agRoot.remote.currentMessages.length === 0
                    spacing: 10
                    Label {
                        Layout.alignment: Qt.AlignHCenter
                        text: qsTr("紧凑镜像远程协作视图")
                        color: agRoot.remote.cText
                        font.pixelSize: 17
                        font.bold: true
                    }
                    Label {
                        Layout.fillWidth: true
                        horizontalAlignment: Text.AlignHCenter
                        wrapMode: Text.WordWrap
                        color: agRoot.remote.cMuted
                        font.pixelSize: 12
                        text: qsTr("支持直接将输入文字注入远程已打开的 AI 工具窗口输入框，并在右侧「远程画面信息」实时确认输入映射与按需查看压缩画面。")
                    }
                }
            }

            // Antigravity Input Composer
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: agCompCol.implicitHeight + 18
                radius: 14
                color: agRoot.remote.cPanel
                border.width: agInput.activeFocus ? 1.5 : 1
                border.color: agInput.activeFocus ? agRoot.remote.cAccent : agRoot.remote.cBorderStrong

                ColumnLayout {
                    id: agCompCol
                    anchors.fill: parent
                    anchors.margins: 10
                    spacing: 8

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 6
                        RemoteBadge { remote: agRoot.remote; text: "Agent: " + agRoot.remote.activeAgentObj().name; tone: "accent" }
                        RemoteButton { remote: agRoot.remote; text: qsTr("✓ 同意/Enter"); compact: true; variant: "success"; onClicked: agRoot.remote.triggerQuickAction("approve") }
                        RemoteButton { remote: agRoot.remote; text: qsTr("继续"); compact: true; onClicked: agRoot.remote.triggerQuickAction("continue") }
                        RemoteButton { remote: agRoot.remote; text: qsTr("■ 停止"); compact: true; variant: "danger"; onClicked: agRoot.remote.triggerQuickAction("stop") }
                        RemoteButton { remote: agRoot.remote; text: qsTr("↻ 抓取状态"); compact: true; onClicked: agRoot.remote.readRemoteOutput() }
                        Item { Layout.fillWidth: true }
                    }

                    ScrollView {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 76
                        clip: true
                        TextArea {
                            id: agInput
                            wrapMode: TextEdit.Wrap
                            selectByMouse: true
                            placeholderText: qsTr("输入要远程注入到 ") + agRoot.remote.activeAgentObj().name + qsTr(" 的任务说明…")
                            placeholderTextColor: agRoot.remote.cMuted
                            color: agRoot.remote.cText
                            font.pixelSize: 13
                            text: agRoot.remote.draftText
                            onTextChanged: agRoot.remote.onDraftEdited(text)
                            background: Rectangle { color: "transparent" }
                            Keys.onReturnPressed: function(event) {
                                if (event.modifiers & Qt.ShiftModifier) {
                                    event.accepted = false;
                                } else {
                                    event.accepted = true;
                                    agRoot.remote.sendPrompt();
                                }
                            }
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        CheckBox {
                            checked: agRoot.remote.liveMirrorDraft
                            text: qsTr("实时映射预览")
                            font.pixelSize: 11
                            onToggled: agRoot.remote.liveMirrorDraft = checked
                        }
                        CheckBox {
                            checked: agRoot.remote.autoSubmitOnSend
                            text: qsTr("自动提交")
                            font.pixelSize: 11
                            onToggled: agRoot.remote.autoSubmitOnSend = checked
                        }
                        Item { Layout.fillWidth: true }
                        RemoteButton {
                            remote: agRoot.remote
                            text: agRoot.remote.sending ? qsTr("注入中…") : qsTr("发送并注入 ↵")
                            variant: "primary"
                            enabled: !agRoot.remote.sending && agRoot.remote.draftText.trim().length > 0
                            onClicked: agRoot.remote.sendPrompt()
                        }
                    }
                }
            }
        }
    }
}
