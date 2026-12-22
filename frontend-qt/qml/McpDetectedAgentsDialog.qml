import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Effects

Dialog {
    id: dialog
    required property var actionsRoot

    width: Math.min(620, (Overlay.overlay ? Overlay.overlay.width : 760) - 48)
    height: Math.min(540, (Overlay.overlay ? Overlay.overlay.height : 680) - 64)
    modal: true
    dim: true
    padding: 20
    anchors.centerIn: Overlay.overlay
    background: Rectangle {
        radius: 16
        color: themeManager.colors.surfaceElevated
        border.color: themeManager.colors.borderStrong
        layer.enabled: true
        layer.effect: MultiEffect {
            shadowEnabled: true
            shadowColor: themeManager.colors.shadow
            shadowBlur: 0.55
            shadowVerticalOffset: 10
        }
    }

    contentItem: ColumnLayout {
        spacing: 12

        RowLayout {
            Layout.fillWidth: true
            spacing: 10
            Rectangle {
                Layout.preferredWidth: 34; Layout.preferredHeight: 34; radius: 9
                color: themeManager.colors.accentSurface
                border.color: themeManager.colors.accentBorder
                Icon { anchors.centerIn: parent; name: "agent"; size: 17; color: themeManager.colors.accent }
            }
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2
                Label {
                    text: qsTr("检测到本机已安装 ") + dialog.actionsRoot.detectedCount + qsTr(" 个 AI Agent 工具")
                    color: themeManager.colors.text
                    font.pixelSize: 16
                    font.bold: true
                }
                Label {
                    text: qsTr("勾选要写入配置的本机工具进行一键写入，或直接复制万能文案发给任意 Agent 让它自己完成导入与排查。")
                    color: themeManager.colors.muted
                    font.pixelSize: 12
                    wrapMode: Text.WordWrap
                    Layout.fillWidth: true
                }
            }
            MipoIconButton {
                iconName: "sync"
                iconSize: 15
                accessibleLabel: qsTr("重新检测")
                onClicked: dialog.actionsRoot.detectLocalAgents(true)
            }
        }

        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: themeManager.colors.borderSubtle }

        ScrollView {
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            contentWidth: availableWidth

            ColumnLayout {
                width: parent.width
                spacing: 8

                Label {
                    visible: dialog.actionsRoot.detectedToolsList().length === 0
                    Layout.fillWidth: true
                    Layout.topMargin: 24
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.WordWrap
                    color: themeManager.colors.muted
                    font.pixelSize: 13
                    text: qsTr("暂未在本机扫描到常见 CLI / IDE 目录。\n推荐直接点击下方「复制自导入文案」，将配置粘贴到你的 AI 助手对话框让它自己导入！")
                }

                Repeater {
                    model: dialog.actionsRoot.detectedToolsList()
                    delegate: Rectangle {
                        id: dlgRow
                        required property var modelData
                        readonly property bool canAuto: modelData.autoInstallSupported === true
                        readonly property bool picked: canAuto && dialog.actionsRoot.isBatchSelected(modelData.id)
                        Layout.fillWidth: true
                        Layout.preferredHeight: 62
                        radius: 11
                        color: picked ? themeManager.colors.accentSurface : themeManager.colors.surfaceRaised
                        border.color: picked ? themeManager.colors.accent : themeManager.colors.border

                        MouseArea {
                            anchors.fill: parent
                            enabled: dlgRow.canAuto
                            cursorShape: dlgRow.canAuto ? Qt.PointingHandCursor : Qt.ArrowCursor
                            onClicked: dialog.actionsRoot.toggleBatchSelection(dlgRow.modelData.id)
                        }

                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: 12
                            anchors.rightMargin: 12
                            spacing: 10

                            MipoCheckBox {
                                enabled: dlgRow.canAuto
                                checked: dlgRow.picked
                                onClicked: if (dlgRow.canAuto) dialog.actionsRoot.toggleBatchSelection(dlgRow.modelData.id)
                            }

                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 2
                                RowLayout {
                                    spacing: 6
                                    Label {
                                        text: dlgRow.modelData.name
                                        color: themeManager.colors.text
                                        font.pixelSize: 14
                                        font.bold: true
                                    }
                                    MipoBadge {
                                        visible: dlgRow.modelData.alreadyConfigured === true
                                        text: dlgRow.modelData.needsAccountSync === true ? qsTr("旧版/非本地地址") : qsTr("已配置")
                                        tone: dlgRow.modelData.needsAccountSync === true ? "warning" : "success"
                                        compact: true
                                    }
                                    MipoBadge {
                                        text: dlgRow.canAuto ? qsTr("支持直接写入") : qsTr("用复制文案自导入")
                                        tone: dlgRow.canAuto ? "info" : "neutral"
                                        compact: true
                                    }
                                }
                                Label {
                                    Layout.fillWidth: true
                                    elide: Text.ElideMiddle
                                    font.pixelSize: 11
                                    color: themeManager.colors.muted
                                    text: (dlgRow.modelData.detectedBy || qsTr("已检测到")) + qsTr(" · 目标：") + (dlgRow.modelData.configPath || "")
                                }
                            }
                        }
                    }
                }
            }
        }

        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: themeManager.colors.borderSubtle }

        RowLayout {
            Layout.fillWidth: true
            spacing: 8
            MipoButton {
                text: qsTr("复制文案让 Agent 自己导入")
                onClicked: {
                    if (dialog.actionsRoot.copySelfImportPrompt()) dialog.close();
                }
            }
            Item { Layout.fillWidth: true }
            MipoButton {
                text: qsTr("暂不导入")
                onClicked: dialog.close()
            }
            MipoButton {
                variant: "primary"
                loading: dialog.actionsRoot.batchInstalling
                enabled: dialog.actionsRoot.localMcpReady && dialog.actionsRoot.selectedBatchIds.length > 0
                text: qsTr("一键写入所选 (") + dialog.actionsRoot.selectedBatchIds.length + ")"
                onClicked: dialog.actionsRoot.installSelectedAgents()
            }
        }
    }
}
