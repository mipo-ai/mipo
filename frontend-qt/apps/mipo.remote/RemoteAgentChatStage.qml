import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "RemoteHelpers.js" as RemoteHelpers

Rectangle {
    id: agentStage
    required property var remote

    property string promptDraft: ""
    property bool autoScrollToBottom: true

    color: remote.cBg

    function submitAgentPrompt() {
        var text = promptDraft.trim();
        if (!text || agentStage.remote.agentRunning) return;
        promptDraft = "";
        agentStage.remote.sendAgentPrompt(text);
    }

    Connections {
        target: agentStage.remote
        function onAgentEventsChanged() {
            if (agentStage.autoScrollToBottom) {
                Qt.callLater(function() {
                    if (timelineList.count > 0) timelineList.positionViewAtEnd();
                });
            }
        }
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        RemoteModeBar { remote: agentStage.remote }

        // Agent Sub-Header: active tool + slim controls
        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 38
            color: agentStage.remote.cPanelAlt
            Rectangle { anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom; height: 1; color: agentStage.remote.cBorder }

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 12
                anchors.rightMargin: 12
                spacing: 8

                Rectangle {
                    Layout.preferredWidth: 22; Layout.preferredHeight: 22; radius: 6
                    color: agentStage.remote.activeAgentObj().accent || agentStage.remote.cAccent
                    Label { anchors.centerIn: parent; text: String(agentStage.remote.activeAgentObj().shortTag || "AI").slice(0, 2); color: "#ffffff"; font.pixelSize: 9; font.bold: true }
                }

                Label {
                    text: agentStage.remote.activeAgentObj().name
                    color: agentStage.remote.cText
                    font.pixelSize: 12
                    font.bold: true
                }

                RemoteBadge {
                    remote: agentStage.remote
                    visible: agentStage.remote.agentProtocol.length > 0
                    text: RemoteHelpers.streamProtocolLabel(agentStage.remote.agentProtocol)
                    tone: "accent"
                }

                RemoteBadge {
                    remote: agentStage.remote
                    visible: agentStage.remote.agentRunning
                    text: qsTr("执行中…")
                    tone: "warning"
                }

                RemoteBadge {
                    remote: agentStage.remote
                    visible: agentStage.remote.pendingPermissions.length > 0
                    text: qsTr("待审批")
                    tone: "danger"
                }

                Item { Layout.fillWidth: true }

                RemoteButton {
                    remote: agentStage.remote
                    visible: !agentStage.remote.gitUnsupported
                    text: agentStage.remote.useWorktreeForAgent ? qsTr("隔离 Worktree ✓") : qsTr("隔离 Worktree")
                    compact: true
                    variant: "ghost"
                    activeState: agentStage.remote.useWorktreeForAgent
                    onClicked: agentStage.remote.useWorktreeForAgent = !agentStage.remote.useWorktreeForAgent
                }
                RemoteButton {
                    remote: agentStage.remote
                    visible: agentStage.remote.gitTotalChanged > 0
                    text: qsTr("Diff (") + agentStage.remote.gitTotalChanged + ")"
                    compact: true
                    onClicked: agentStage.remote.switchViewMode("diff")
                }
                RemoteButton {
                    remote: agentStage.remote
                    text: qsTr("新会话")
                    compact: true
                    variant: "ghost"
                    onClicked: agentStage.remote.resetAgentSession()
                }
                RemoteButton {
                    remote: agentStage.remote
                    visible: agentStage.remote.agentRunning
                    text: qsTr("■ 停止")
                    variant: "danger"
                    compact: true
                    onClicked: agentStage.remote.stopAgentSession()
                }
            }
        }

        // Status / Error Banner
        Rectangle {
            visible: agentStage.remote.statusBanner.length > 0
            Layout.fillWidth: true
            implicitHeight: errBannerRow.implicitHeight + 14
            color: agentStage.remote.statusError ? agentStage.remote.cDangerSoft : agentStage.remote.cAccentSoft
            Rectangle { anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom; height: 1; color: agentStage.remote.cBorder }

            RowLayout {
                id: errBannerRow
                anchors.fill: parent
                anchors.margins: 8
                spacing: 8
                Label {
                    text: agentStage.remote.statusBanner
                    color: agentStage.remote.statusError ? agentStage.remote.cDanger : agentStage.remote.cText
                    font.pixelSize: 12
                    wrapMode: Text.WordWrap
                    Layout.fillWidth: true
                }
                RemoteButton {
                    remote: agentStage.remote
                    text: "✕"
                    compact: true
                    onClicked: agentStage.remote.statusBanner = ""
                }
            }
        }

        // Interactive ACP Permission Approval Banner(s)
        Repeater {
            model: agentStage.remote.pendingPermissions
            delegate: Rectangle {
                id: permCard
                required property var modelData
                Layout.fillWidth: true
                Layout.margins: 10
                Layout.bottomMargin: 0
                implicitHeight: permCol.implicitHeight + 18
                radius: 10
                color: agentStage.remote.cWarningSoft
                border.width: 1
                border.color: agentStage.remote.cWarning

                ColumnLayout {
                    id: permCol
                    anchors.fill: parent
                    anchors.margins: 10
                    spacing: 6

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        RemoteBadge { remote: agentStage.remote; text: qsTr("远程权限审批"); tone: "warning" }
                        Label {
                            text: String(permCard.modelData.title || qsTr("远程 Agent 请求执行操作"))
                            color: agentStage.remote.cText
                            font.pixelSize: 12
                            font.bold: true
                            wrapMode: Text.WordWrap
                            Layout.fillWidth: true
                        }
                    }

                    Label {
                        visible: String(permCard.modelData.detail || "").length > 0
                        text: String(permCard.modelData.detail || "")
                        color: agentStage.remote.cTextSec
                        font.family: agentStage.remote.monoFont
                        font.pixelSize: 11
                        wrapMode: Text.WrapAnywhere
                        Layout.fillWidth: true
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        Item { Layout.fillWidth: true }
                        RemoteButton {
                            remote: agentStage.remote
                            text: qsTr("拒绝")
                            variant: "danger"
                            compact: true
                            onClicked: agentStage.remote.approveAgentPermission(permCard.modelData, false)
                        }
                        RemoteButton {
                            remote: agentStage.remote
                            text: qsTr("✓ 允许执行")
                            variant: "success"
                            compact: true
                            onClicked: agentStage.remote.approveAgentPermission(permCard.modelData, true)
                        }
                    }
                }
            }
        }

        // Streaming Conversation Timeline
        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true

            ListView {
                id: timelineList
                anchors.fill: parent
                anchors.margins: 14
                spacing: 10
                clip: true
                model: agentStage.remote.agentEvents
                ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }

                delegate: Item {
                    id: evItem
                    required property var modelData
                    readonly property string evType: String(modelData.type || "assistant_text")
                    width: timelineList.width
                    implicitHeight: cardRect.implicitHeight

                    Rectangle {
                        id: cardRect
                        width: evItem.evType === "user" ? Math.min(parent.width * 0.82, Math.max(220, msgCol.implicitWidth + 24)) : parent.width
                        anchors.right: evItem.evType === "user" ? parent.right : undefined
                        anchors.left: evItem.evType === "user" ? undefined : parent.left
                        implicitHeight: msgCol.implicitHeight + 18
                        radius: 11
                        color: {
                            if (evItem.evType === "user") return agentStage.remote.cAccentSoft;
                            if (evItem.evType === "error") return agentStage.remote.cDangerSoft;
                            if (evItem.evType === "tool_call" || evItem.evType === "tool_result") return agentStage.remote.cPanelAlt;
                            if (evItem.evType === "thinking") return agentStage.remote.cPanel;
                            return agentStage.remote.cCard;
                        }
                        border.width: 1
                        border.color: {
                            if (evItem.evType === "user") return agentStage.remote.cAccentBorder;
                            if (evItem.evType === "error") return agentStage.remote.cDanger;
                            return agentStage.remote.cBorder;
                        }

                        ColumnLayout {
                            id: msgCol
                            anchors.fill: parent
                            anchors.margins: 10
                            spacing: 5

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 6
                                RemoteBadge {
                                    remote: agentStage.remote
                                    text: {
                                        if (evItem.evType === "user") return qsTr("指令");
                                        if (evItem.evType === "thinking") return qsTr("思考过程");
                                        if (evItem.evType === "tool_call") return qsTr("工具调用") + (evItem.modelData.name ? (": " + evItem.modelData.name) : "");
                                        if (evItem.evType === "tool_result") return evItem.modelData.ok === false ? qsTr("工具报错") : qsTr("工具返回");
                                        if (evItem.evType === "error") return qsTr("错误");
                                        if (evItem.evType === "status") return qsTr("状态");
                                        return agentStage.remote.activeAgentObj().name;
                                    }
                                    tone: {
                                        if (evItem.evType === "user") return "accent";
                                        if (evItem.evType === "tool_call") return "cyan";
                                        if (evItem.evType === "tool_result") return evItem.modelData.ok === false ? "danger" : "success";
                                        if (evItem.evType === "error") return "danger";
                                        return "neutral";
                                    }
                                }
                                Label {
                                    visible: String(evItem.modelData.meta || "").length > 0
                                    text: String(evItem.modelData.meta || "")
                                    color: agentStage.remote.cMuted
                                    font.pixelSize: 10
                                    elide: Text.ElideRight
                                    Layout.fillWidth: true
                                }
                            }

                            TextEdit {
                                Layout.fillWidth: true
                                readOnly: true
                                selectByMouse: true
                                wrapMode: TextEdit.Wrap
                                text: String(evItem.modelData.text || evItem.modelData.input || "")
                                color: evItem.evType === "error"
                                    ? agentStage.remote.cDanger
                                    : (evItem.evType === "thinking" ? agentStage.remote.cMuted : agentStage.remote.cText)
                                font.family: (evItem.evType === "tool_call" || evItem.evType === "tool_result") ? agentStage.remote.monoFont : ""
                                font.pixelSize: (evItem.evType === "tool_call" || evItem.evType === "tool_result" || evItem.evType === "thinking") ? 11 : 13
                            }
                        }
                    }
                }
            }

            // Clean Empty Ready State
            ColumnLayout {
                anchors.centerIn: parent
                width: Math.min(parent.width - 48, 480)
                visible: agentStage.remote.agentEvents.length === 0
                spacing: 10

                Rectangle {
                    Layout.alignment: Qt.AlignHCenter
                    width: 42
                    height: 42
                    radius: 12
                    color: agentStage.remote.activeAgentObj().accent || agentStage.remote.cAccent
                    Label {
                        anchors.centerIn: parent
                        text: String(agentStage.remote.activeAgentObj().shortTag || "AI").slice(0, 3)
                        color: "#ffffff"
                        font.pixelSize: 13
                        font.bold: true
                    }
                }

                Label {
                    Layout.alignment: Qt.AlignHCenter
                    text: qsTr("已就绪 · ") + agentStage.remote.activeAgentObj().name
                    color: agentStage.remote.cText
                    font.pixelSize: 15
                    font.bold: true
                }
                Label {
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.WordWrap
                    color: agentStage.remote.cMuted
                    font.pixelSize: 12
                    text: qsTr("在下方直接输入任务发送至「") + agentStage.remote.selectedDeviceLabel() + qsTr("」，或在左侧切换设备、项目目录与工具。")
                }
            }
        }

        // Bottom Prompt Composer
        Rectangle {
            Layout.fillWidth: true
            Layout.margins: 12
            Layout.topMargin: 4
            implicitHeight: agentComposerRow.implicitHeight + 16
            radius: 12
            color: agentStage.remote.cCard
            border.color: agentInput.activeFocus ? agentStage.remote.cAccent : agentStage.remote.cBorder
            border.width: 1

            RowLayout {
                id: agentComposerRow
                anchors.fill: parent
                anchors.margins: 8
                spacing: 8

                ScrollView {
                    Layout.fillWidth: true
                    Layout.preferredHeight: Math.min(120, Math.max(46, agentInput.contentHeight + 14))
                    clip: true
                    TextArea {
                        id: agentInput
                        text: agentStage.promptDraft
                        placeholderText: qsTr("向远程「") + agentStage.remote.activeAgentObj().name + qsTr("」发送任务（Enter 发送，Shift+Enter 换行）")
                        placeholderTextColor: agentStage.remote.cMuted
                        color: agentStage.remote.cText
                        font.pixelSize: 13
                        wrapMode: TextEdit.Wrap
                        selectByMouse: true
                        background: Rectangle { radius: 8; color: agentStage.remote.cPanelAlt; border.color: agentStage.remote.cBorder }
                        onTextChanged: agentStage.promptDraft = text
                        Keys.onPressed: function(ev) {
                            if (ev.key === Qt.Key_Return || ev.key === Qt.Key_Enter) {
                                if (ev.modifiers & Qt.ShiftModifier) {
                                    ev.accepted = false;
                                } else {
                                    ev.accepted = true;
                                    agentStage.submitAgentPrompt();
                                }
                            }
                        }
                    }
                }

                RemoteButton {
                    remote: agentStage.remote
                    text: agentStage.remote.agentRunning ? qsTr("执行中…") : qsTr("发送 ↵")
                    variant: "primary"
                    enabled: !agentStage.remote.agentRunning && agentStage.promptDraft.trim().length > 0
                    onClicked: agentStage.submitAgentPrompt()
                }
            }
        }
    }
}
