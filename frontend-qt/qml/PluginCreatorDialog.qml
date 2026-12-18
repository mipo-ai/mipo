import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Dialog {
    id: creatorDialog
    property var hostRequestedCallback: null

    width: Math.min(560, parent ? parent.width - 40 : 560)
    modal: true
    dim: true
    padding: 20
    anchors.centerIn: Overlay.overlay

    property string selectedTemplate: "widget_tool"
    property string pluginIdInput: "creator.quick_status"
    property string pluginNameInput: qsTr("自定义工作台状态卡")
    property string pluginDescInput: qsTr("通过 Creator Mode 现场生成的首页卡片与动态 MCP 工具")
    property string accentColorInput: "#6D5EF9"
    property string hookEventInput: "memory.after_save"
    property string validationMessage: ""

    function resetDefaults() {
        selectedTemplate = "widget_tool";
        pluginIdInput = "creator.quick_status";
        pluginNameInput = qsTr("自定义工作台状态卡");
        pluginDescInput = qsTr("通过 Creator Mode 现场生成的首页卡片与动态 MCP 工具");
        accentColorInput = "#6D5EF9";
        hookEventInput = "memory.after_save";
        validationMessage = "";
    }

    background: Rectangle {
        radius: themeManager.cardRadius
        color: themeManager.colors.surfaceElevated
        border.width: 1
        border.color: themeManager.colors.borderStrong
    }

    contentItem: ColumnLayout {
        spacing: 14

        RowLayout {
            Layout.fillWidth: true
            spacing: 10
            Rectangle {
                width: 32
                height: 32
                radius: 9
                color: themeManager.colors.accentSurface
                Icon {
                    anchors.centerIn: parent
                    name: "sparkles"
                    size: 16
                    color: themeManager.colors.accentText
                }
            }
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2
                Label {
                    text: qsTr("Creator Mode · 现场造插件")
                    color: themeManager.colors.text
                    font.pixelSize: 16
                    font.bold: true
                }
                Label {
                    text: qsTr("自动生成标准化插件清单并通过安全门禁，一键热挂载且可随时卸载回滚")
                    color: themeManager.colors.muted
                    font.pixelSize: 12
                    elide: Text.ElideRight
                    Layout.fillWidth: true
                }
            }
        }

        // Template Selector
        ColumnLayout {
            Layout.fillWidth: true
            spacing: 6
            Label {
                text: qsTr("插件能力模板")
                color: themeManager.colors.textSecondary
                font.pixelSize: 12
                font.weight: Font.DemiBold
            }
            GridLayout {
                Layout.fillWidth: true
                columns: 2
                columnSpacing: 8
                rowSpacing: 8
                Repeater {
                    model: [
                        { id: "widget_tool", title: qsTr("首页卡片 + MCP 工具"), sub: qsTr("QML 卡片与持久化 kv_store 工具") },
                        { id: "theme", title: qsTr("声明式视觉皮肤"), sub: qsTr("生成双色皮肤并热注入外观设置") },
                        { id: "agent_adapter", title: qsTr("AI Agent 适配器"), sub: qsTr("扩展本机 AI 工具检测与接入") },
                        { id: "memory_hook", title: qsTr("记忆生命周期 Hook"), sub: qsTr("在记忆写入/召回后安全触发审计") }
                    ]
                    delegate: MipoCard {
                        id: tplTile
                        required property var modelData
                        readonly property bool chosen: creatorDialog.selectedTemplate === tplTile.modelData.id
                        Layout.fillWidth: true
                        implicitHeight: 54
                        active: tplTile.chosen
                        hovered: tplMa.containsMouse
                        ColumnLayout {
                            anchors.fill: parent
                            anchors.margins: 10
                            spacing: 2
                            Label {
                                text: tplTile.modelData.title
                                color: tplTile.chosen ? themeManager.colors.accentText : themeManager.colors.text
                                font.pixelSize: 12
                                font.weight: Font.DemiBold
                                elide: Text.ElideRight
                                Layout.fillWidth: true
                            }
                            Label {
                                text: tplTile.modelData.sub
                                color: themeManager.colors.muted
                                font.pixelSize: 11
                                elide: Text.ElideRight
                                Layout.fillWidth: true
                            }
                        }
                        MouseArea {
                            id: tplMa
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: creatorDialog.selectedTemplate = tplTile.modelData.id
                        }
                    }
                }
            }
        }

        // Plugin Metadata Fields
        ColumnLayout {
            Layout.fillWidth: true
            spacing: 8

            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 4
                    Label { text: qsTr("插件 ID（唯一标识）"); color: themeManager.colors.textSecondary; font.pixelSize: 12 }
                    TextField {
                        id: idField
                        Layout.fillWidth: true
                        implicitHeight: 34
                        text: creatorDialog.pluginIdInput
                        onTextChanged: creatorDialog.pluginIdInput = text
                        color: themeManager.colors.text
                        font.pixelSize: 12
                        background: Rectangle {
                            radius: 7
                            color: themeManager.colors.input
                            border.width: 1
                            border.color: idField.activeFocus ? themeManager.colors.accent : themeManager.colors.border
                        }
                    }
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 4
                    Label { text: qsTr("显示名称"); color: themeManager.colors.textSecondary; font.pixelSize: 12 }
                    TextField {
                        id: nameField
                        Layout.fillWidth: true
                        implicitHeight: 34
                        text: creatorDialog.pluginNameInput
                        onTextChanged: creatorDialog.pluginNameInput = text
                        color: themeManager.colors.text
                        font.pixelSize: 12
                        background: Rectangle {
                            radius: 7
                            color: themeManager.colors.input
                            border.width: 1
                            border.color: nameField.activeFocus ? themeManager.colors.accent : themeManager.colors.border
                        }
                    }
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 4
                Label { text: qsTr("功能说明"); color: themeManager.colors.textSecondary; font.pixelSize: 12 }
                TextField {
                    id: descField
                    Layout.fillWidth: true
                    implicitHeight: 34
                    text: creatorDialog.pluginDescInput
                    onTextChanged: creatorDialog.pluginDescInput = text
                    color: themeManager.colors.text
                    font.pixelSize: 12
                    background: Rectangle {
                        radius: 7
                        color: themeManager.colors.input
                        border.width: 1
                        border.color: descField.activeFocus ? themeManager.colors.accent : themeManager.colors.border
                    }
                }
            }

            RowLayout {
                visible: creatorDialog.selectedTemplate === "theme"
                Layout.fillWidth: true
                spacing: 8
                Label { text: qsTr("主强调色 (Hex)："); color: themeManager.colors.textSecondary; font.pixelSize: 12 }
                TextField {
                    id: accentField
                    Layout.preferredWidth: 140
                    implicitHeight: 32
                    text: creatorDialog.accentColorInput
                    onTextChanged: creatorDialog.accentColorInput = text
                    color: themeManager.colors.text
                    font.pixelSize: 12
                    background: Rectangle {
                        radius: 7
                        color: themeManager.colors.input
                        border.width: 1
                        border.color: accentField.activeFocus ? themeManager.colors.accent : themeManager.colors.border
                    }
                }
                Rectangle {
                    width: 24
                    height: 24
                    radius: 6
                    color: /^#[0-9a-fA-F]{6}$/.test(creatorDialog.accentColorInput)
                        ? creatorDialog.accentColorInput
                        : themeManager.colors.accent
                    border.width: 1
                    border.color: themeManager.colors.border
                }
            }

            RowLayout {
                visible: creatorDialog.selectedTemplate === "memory_hook"
                Layout.fillWidth: true
                spacing: 8
                Label { text: qsTr("监听生命周期事件："); color: themeManager.colors.textSecondary; font.pixelSize: 12 }
                MipoComboBox {
                    id: hookEventCombo
                    Layout.fillWidth: true
                    model: ["memory.after_save", "memory.before_save", "memory.after_recall", "task.after_finish"]
                    onCurrentTextChanged: creatorDialog.hookEventInput = currentText
                }
            }
        }

        Label {
            visible: creatorDialog.validationMessage.length > 0
            text: creatorDialog.validationMessage
            color: themeManager.colors.dangerText
            font.pixelSize: 12
            wrapMode: Text.WordWrap
            Layout.fillWidth: true
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: 8
            Item { Layout.fillWidth: true }
            MipoButton {
                text: qsTr("取消")
                onClicked: creatorDialog.close()
            }
            MipoButton {
                objectName: "creatorConfirmScaffoldButton"
                variant: "primary"
                iconName: "sparkles"
                text: qsTr("一键生成并热挂载")
                onClicked: {
                    var cleanId = String(creatorDialog.pluginIdInput || "").trim();
                    var cleanName = String(creatorDialog.pluginNameInput || "").trim();
                    if (cleanId.length < 3 || cleanName.length === 0) {
                        creatorDialog.validationMessage = qsTr("请填写合法的插件 ID（不少于 3 个字符）与显示名称。");
                        return;
                    }
                    creatorDialog.validationMessage = "";
                    if (typeof creatorDialog.hostRequestedCallback === "function") {
                        creatorDialog.hostRequestedCallback("plugins.scaffold", {
                            id: cleanId,
                            template: creatorDialog.selectedTemplate,
                            name: cleanName,
                            description: String(creatorDialog.pluginDescInput || "").trim(),
                            accent_color: String(creatorDialog.accentColorInput || "#6D5EF9").trim(),
                            hook_event: String(creatorDialog.hookEventInput || "memory.after_save")
                        });
                    }
                    creatorDialog.close();
                }
            }
        }
    }
}
