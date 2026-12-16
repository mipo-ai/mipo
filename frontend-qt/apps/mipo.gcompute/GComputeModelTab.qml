import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Dialogs
import "GComputeHelpers.js" as Helpers

Rectangle {
    id: modelTab
    required property var ctx

    visible: ctx.activeTab === 2
    Layout.fillWidth: true
    Layout.fillHeight: true
    color: ctx.cBg

    property int subMode: 0 // 0=对话实验, 1=批量推理
    property int modelIdx: 1 // gemini-2.5-flash default
    property string customModelId: ""
    property string systemPrompt: "You are a helpful AI assistant powered by cloud compute."
    property real temperature: 0.7
    property int maxTokens: 4096
    property bool useGoogleSearch: false
    property string chatInput: ""
    property string batchPromptsText: qsTr("用 3 句话解释为什么 MoE 架构能降低大模型推理算力成本\n列出适合在云端 T4 16GB 显存上微调的开源模型\n写一个使用 ffmpeg 将两段 mp4 无损拼接的命令")

    function activeModelId() {
        var c = customModelId.trim();
        if (c.length > 0) return c;
        var item = Helpers.LLM_MODELS[modelIdx] || Helpers.LLM_MODELS[0];
        return item.id;
    }

    FileDialog {
        id: exportBatchDialog
        fileMode: FileDialog.SaveFile
        defaultSuffix: "md"
        title: qsTr("导出批量推理结果")
        nameFilters: ["Markdown (*.md)", "JSON (*.json)"]
        onAccepted: modelTab.ctx.exportBatchResults(selectedFile.toString())
    }

    ColumnLayout {
        anchors.fill: parent; anchors.margins: 14; spacing: 10

        // Controls Bar
        Rectangle {
            Layout.fillWidth: true; implicitHeight: ctrlFlow.implicitHeight + 20
            radius: 12; color: modelTab.ctx.cCard; border.color: modelTab.ctx.cBorder

            Flow {
                id: ctrlFlow
                anchors.fill: parent; anchors.margins: 10; spacing: 8

                GComputeButton { ctx: modelTab.ctx; compact: true; text: qsTr("💬 对话实验"); activeState: modelTab.subMode === 0; onClicked: modelTab.subMode = 0 }
                GComputeButton { ctx: modelTab.ctx; compact: true; text: qsTr("⚡ 批量算力推理"); activeState: modelTab.subMode === 1; onClicked: modelTab.subMode = 1 }

                GComputeComboBox {
                    id: llmBox
                    ctx: modelTab.ctx
                    compact: true
                    implicitWidth: 230
                    model: Helpers.llmModels(typeof localeManager !== "undefined" ? localeManager.language : "")
                    textRole: "label"
                    currentIndex: modelTab.modelIdx
                    onActivated: function(idx) { modelTab.modelIdx = idx; modelTab.customModelId = ""; }
                }

                TextField {
                    implicitWidth: 180; implicitHeight: 28; leftPadding: 8; rightPadding: 8
                    placeholderText: qsTr("自定义模型 ID（可选）")
                    placeholderTextColor: modelTab.ctx.cMuted
                    color: modelTab.ctx.cText; font.pixelSize: 11
                    text: modelTab.customModelId
                    onTextChanged: modelTab.customModelId = text
                    background: Rectangle { radius: 7; color: modelTab.ctx.cPanelAlt; border.color: activeFocus ? modelTab.ctx.cAccent : modelTab.ctx.cBorder }
                }

                GComputeButton {
                    ctx: modelTab.ctx; compact: true
                    activeState: modelTab.useGoogleSearch
                    text: modelTab.useGoogleSearch ? qsTr("🌐 联网搜索增强: 开") : qsTr("🌐 搜索增强")
                    onClicked: modelTab.useGoogleSearch = !modelTab.useGoogleSearch
                }

                Label { text: qsTr("温度 ") + modelTab.temperature.toFixed(1); color: modelTab.ctx.cTextSec; font.pixelSize: 11; height: 28; verticalAlignment: Text.AlignVCenter }
                Slider {
                    implicitWidth: 90; from: 0.0; to: 1.5; stepSize: 0.1
                    value: modelTab.temperature
                    onMoved: modelTab.temperature = value
                }

                GComputeButton {
                    ctx: modelTab.ctx; compact: true; text: qsTr("检测可用模型")
                    onClicked: modelTab.ctx.fetchRemoteModels()
                }
            }
        }

        // Chat Workspace
        SplitView {
            visible: modelTab.subMode === 0
            Layout.fillWidth: true; Layout.fillHeight: true; orientation: Qt.Horizontal

            Rectangle {
                SplitView.fillWidth: true; SplitView.minimumWidth: 420
                radius: 12; color: modelTab.ctx.cCard; border.color: modelTab.ctx.cBorder

                ColumnLayout {
                    anchors.fill: parent; anchors.margins: 12; spacing: 10

                    RowLayout {
                        Layout.fillWidth: true
                        Label { text: qsTr("当前模型：") + modelTab.activeModelId(); color: modelTab.ctx.cText; font.pixelSize: 13; font.bold: true; Layout.fillWidth: true }
                        GComputeButton {
                            visible: modelTab.ctx.chatMessages.length > 0
                            ctx: modelTab.ctx; compact: true; text: qsTr("清空对话")
                            onClicked: modelTab.ctx.chatMessages = []
                        }
                    }

                    ListView {
                        Layout.fillWidth: true; Layout.fillHeight: true; clip: true; spacing: 8
                        model: modelTab.ctx.chatMessages
                        delegate: Rectangle {
                            required property var modelData
                            width: ListView.view.width
                            implicitHeight: msgCol.implicitHeight + 18
                            radius: 10
                            color: modelData.role === "user" ? modelTab.ctx.cAccentSoft : modelTab.ctx.cPanelAlt
                            border.color: modelData.role === "user" ? modelTab.ctx.cAccent : modelTab.ctx.cBorder

                            ColumnLayout {
                                id: msgCol
                                anchors.fill: parent; anchors.margins: 10; spacing: 4
                                RowLayout {
                                    Layout.fillWidth: true
                                    Label { text: modelData.role === "user" ? qsTr("你") : (modelData.model || "Cloud Model"); color: modelData.role === "user" ? modelTab.ctx.cAccent : modelTab.ctx.cTextSec; font.pixelSize: 11; font.bold: true; Layout.fillWidth: true }
                                    Label { visible: Boolean(modelData.meta); text: String(modelData.meta || ""); color: modelTab.ctx.cMuted; font.pixelSize: 10 }
                                    GComputeButton {
                                        ctx: modelTab.ctx; compact: true; text: qsTr("复制")
                                        onClicked: modelTab.ctx.copyToClipboard(modelData.text, qsTr("已复制回复内容"))
                                    }
                                }
                                TextEdit {
                                    Layout.fillWidth: true; readOnly: true; selectByMouse: true; wrapMode: TextEdit.Wrap
                                    color: modelTab.ctx.cText; font.pixelSize: 13
                                    text: String(modelData.text || "")
                                }
                            }
                        }

                        Label {
                            visible: parent.count === 0
                            anchors.centerIn: parent
                            text: qsTr("在下方输入问题（Ctrl/Cmd+Enter 发送），即可调用云端大模型算力推理")
                            color: modelTab.ctx.cMuted; font.pixelSize: 12
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true; spacing: 8
                        ScrollView {
                            Layout.fillWidth: true; Layout.preferredHeight: Math.min(110, Math.max(48, chatInputArea.contentHeight + 16))
                            TextArea {
                                id: chatInputArea
                                text: modelTab.chatInput
                                wrapMode: TextEdit.Wrap; selectByMouse: true
                                color: modelTab.ctx.cText; font.pixelSize: 13; padding: 10
                                placeholderText: qsTr("向云端大模型提问或下发算力推理指令… (Ctrl/Cmd + Enter 发送)")
                                placeholderTextColor: modelTab.ctx.cMuted
                                background: Rectangle { radius: 9; color: modelTab.ctx.cPanelAlt; border.color: activeFocus ? modelTab.ctx.cAccent : modelTab.ctx.cBorder }
                                onTextChanged: modelTab.chatInput = text
                                Keys.onPressed: function(ev) {
                                    if ((ev.key === Qt.Key_Return || ev.key === Qt.Key_Enter) && (ev.modifiers & (Qt.ControlModifier | Qt.MetaModifier))) {
                                        ev.accepted = true;
                                        if (!modelTab.ctx.llmBusy && modelTab.chatInput.trim().length > 0) {
                                            var p = modelTab.chatInput; modelTab.chatInput = "";
                                            modelTab.ctx.sendChatPrompt(modelTab.activeModelId(), p, modelTab.systemPrompt, { temperature: modelTab.temperature, maxTokens: modelTab.maxTokens, useSearch: modelTab.useGoogleSearch });
                                        }
                                    }
                                }
                            }
                        }
                        GComputeButton {
                            ctx: modelTab.ctx; variant: "primary"
                            enabled: !modelTab.ctx.llmBusy && modelTab.chatInput.trim().length > 0
                            text: modelTab.ctx.llmBusy ? qsTr("推理中…") : qsTr("发送 ↵")
                            onClicked: {
                                var p = modelTab.chatInput; modelTab.chatInput = "";
                                modelTab.ctx.sendChatPrompt(modelTab.activeModelId(), p, modelTab.systemPrompt, { temperature: modelTab.temperature, maxTokens: modelTab.maxTokens, useSearch: modelTab.useGoogleSearch });
                            }
                        }
                    }
                }
            }

            Rectangle {
                SplitView.preferredWidth: 270; SplitView.minimumWidth: 220
                radius: 12; color: modelTab.ctx.cCard; border.color: modelTab.ctx.cBorder
                ColumnLayout {
                    anchors.fill: parent; anchors.margins: 12; spacing: 8
                    Label { text: qsTr("系统提示词 (System Prompt)"); color: modelTab.ctx.cText; font.pixelSize: 13; font.bold: true }
                    ScrollView {
                        Layout.fillWidth: true; Layout.preferredHeight: 130
                        TextArea {
                            text: modelTab.systemPrompt; wrapMode: TextEdit.Wrap; selectByMouse: true
                            color: modelTab.ctx.cText; font.pixelSize: 12; padding: 8
                            background: Rectangle { radius: 8; color: modelTab.ctx.cPanelAlt; border.color: activeFocus ? modelTab.ctx.cAccent : modelTab.ctx.cBorder }
                            onTextChanged: modelTab.systemPrompt = text
                        }
                    }
                    Label { text: qsTr("最大输出 Token：") + modelTab.maxTokens; color: modelTab.ctx.cTextSec; font.pixelSize: 11 }
                    Slider { Layout.fillWidth: true; from: 512; to: 8192; stepSize: 512; value: modelTab.maxTokens; onMoved: modelTab.maxTokens = Math.round(value) }
                    Rectangle { Layout.fillWidth: true; height: 1; color: modelTab.ctx.cBorder }
                    Label { text: qsTr("远程探测到的模型 (") + modelTab.ctx.remoteModels.length + ")"; color: modelTab.ctx.cTextSec; font.pixelSize: 11; font.bold: true }
                    ListView {
                        Layout.fillWidth: true; Layout.fillHeight: true; clip: true; spacing: 4
                        model: modelTab.ctx.remoteModels
                        delegate: Rectangle {
                            required property string modelData
                            width: ListView.view.width; height: 26; radius: 6; color: modelTab.ctx.cPanelAlt
                            Label { anchors.fill: parent; anchors.leftMargin: 8; anchors.rightMargin: 8; verticalAlignment: Text.AlignVCenter; elide: Text.ElideRight; text: modelData; color: modelTab.ctx.cText; font.pixelSize: 11 }
                            MouseArea { anchors.fill: parent; cursorShape: Qt.PointingHandCursor; onClicked: modelTab.customModelId = modelData }
                        }
                    }
                }
            }
        }

        // Batch Runner Workspace
        SplitView {
            visible: modelTab.subMode === 1
            Layout.fillWidth: true; Layout.fillHeight: true; orientation: Qt.Horizontal

            Rectangle {
                SplitView.preferredWidth: 380; SplitView.minimumWidth: 300
                radius: 12; color: modelTab.ctx.cCard; border.color: modelTab.ctx.cBorder
                ColumnLayout {
                    anchors.fill: parent; anchors.margins: 12; spacing: 8
                    Label { text: qsTr("批量 Prompt 队列（每行一条指令）"); color: modelTab.ctx.cText; font.pixelSize: 13; font.bold: true }
                    ScrollView {
                        Layout.fillWidth: true; Layout.fillHeight: true
                        TextArea {
                            text: modelTab.batchPromptsText; wrapMode: TextEdit.Wrap; selectByMouse: true
                            color: modelTab.ctx.cText; font.pixelSize: 12; padding: 10
                            background: Rectangle { radius: 8; color: modelTab.ctx.cPanelAlt; border.color: activeFocus ? modelTab.ctx.cAccent : modelTab.ctx.cBorder }
                            onTextChanged: modelTab.batchPromptsText = text
                        }
                    }
                    GComputeButton {
                        ctx: modelTab.ctx
                        Layout.fillWidth: true; variant: "primary"
                        enabled: !modelTab.ctx.llmBusy && modelTab.batchPromptsText.trim().length > 0
                        text: modelTab.ctx.llmBusy ? qsTr("批量运行中…") : qsTr("⚡ 开始批量调用 ") + modelTab.activeModelId()
                        onClicked: modelTab.ctx.runBatchPrompts(modelTab.activeModelId(), modelTab.batchPromptsText, modelTab.systemPrompt, { temperature: modelTab.temperature, maxTokens: modelTab.maxTokens, useSearch: modelTab.useGoogleSearch })
                    }
                }
            }

            Rectangle {
                SplitView.fillWidth: true; SplitView.minimumWidth: 380
                radius: 12; color: modelTab.ctx.cCard; border.color: modelTab.ctx.cBorder
                ColumnLayout {
                    anchors.fill: parent; anchors.margins: 12; spacing: 8
                    RowLayout {
                        Layout.fillWidth: true
                        Label { text: qsTr("批量输出结果 (") + modelTab.ctx.batchResults.length + ")"; color: modelTab.ctx.cText; font.pixelSize: 13; font.bold: true; Layout.fillWidth: true }
                        GComputeButton {
                            visible: modelTab.ctx.batchResults.length > 0
                            ctx: modelTab.ctx; compact: true; text: qsTr("导出结果"); onClicked: exportBatchDialog.open()
                        }
                    }
                    ListView {
                        Layout.fillWidth: true; Layout.fillHeight: true; clip: true; spacing: 8
                        model: modelTab.ctx.batchResults
                        delegate: Rectangle {
                            required property var modelData
                            width: ListView.view.width; implicitHeight: bCol.implicitHeight + 18
                            radius: 9; color: modelTab.ctx.cPanelAlt; border.color: modelData.ok ? modelTab.ctx.cBorder : modelTab.ctx.cDanger
                            ColumnLayout {
                                id: bCol
                                anchors.fill: parent; anchors.margins: 10; spacing: 4
                                RowLayout {
                                    Layout.fillWidth: true
                                    Label { text: "#" + modelData.index + " · " + modelData.prompt; color: modelTab.ctx.cAccent; font.pixelSize: 11; font.bold: true; elide: Text.ElideRight; Layout.fillWidth: true }
                                    Label { text: modelData.meta || ""; color: modelTab.ctx.cMuted; font.pixelSize: 10 }
                                }
                                TextEdit {
                                    Layout.fillWidth: true; readOnly: true; selectByMouse: true; wrapMode: TextEdit.Wrap
                                    color: modelData.ok ? modelTab.ctx.cText : modelTab.ctx.cDanger; font.pixelSize: 12
                                    text: String(modelData.reply || modelData.error || "")
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
