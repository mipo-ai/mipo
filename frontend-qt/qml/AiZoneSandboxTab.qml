import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

ScrollView {
    id: appSandboxScroll
    required property var zone

    Layout.fillWidth: true
    Layout.fillHeight: true
    clip: true
    contentWidth: availableWidth

    Item {
        width: appSandboxScroll.availableWidth
        implicitHeight: tab1Col.implicitHeight + 32

        ColumnLayout {
            id: tab1Col
            width: Math.max(0, parent.width - 36)
            anchors.horizontalCenter: parent.horizontalCenter
            y: 16
            spacing: 12

            // Latest AI App Invoke Card
            MipoCard {
                Layout.fillWidth: true
                radius: 12
                Layout.preferredHeight: latestInvokeCol.implicitHeight + 24

                ColumnLayout {
                    id: latestInvokeCol
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.leftMargin: 14
                    anchors.rightMargin: 14
                    spacing: 8

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        Icon { name: "bolt"; size: 15; color: themeManager.colors.accent }
                        Label {
                            text: qsTr("AI 最近一次应用操控状态")
                            color: themeManager.colors.text
                            font.pixelSize: 13
                            font.bold: true
                            Layout.fillWidth: true
                        }
                        MipoBadge {
                            text: appSandboxScroll.zone.lastAppInvoke
                                ? (appSandboxScroll.zone.lastAppInvoke.ok ? qsTr("执行成功") : qsTr("执行失败"))
                                : qsTr("等待 AI 调用")
                            tone: appSandboxScroll.zone.lastAppInvoke ? (appSandboxScroll.zone.lastAppInvoke.ok ? "success" : "danger") : "neutral"
                            compact: true
                        }
                    }

                    Label {
                        Layout.fillWidth: true
                        wrapMode: Text.WordWrap
                        color: themeManager.colors.textSecondary
                        font.pixelSize: 12
                        text: appSandboxScroll.zone.lastAppInvoke
                            ? (qsTr("目标应用：") + (appSandboxScroll.zone.lastAppInvoke.appId || "") + qsTr("  ·  动作：") + (appSandboxScroll.zone.lastAppInvoke.action || "")
                               + qsTr("\n参数：") + (appSandboxScroll.zone.lastAppInvoke.argsText || "{}")
                               + qsTr("\n结果：") + (appSandboxScroll.zone.lastAppInvoke.resultText || ""))
                            : qsTr("当 AI 工具通过 apps.invoke 操控本软件内的应用（如设计、思维导图、openide、图片编辑、三维建模、开发代理启动器、压测工具、抓包工具、Concat）时，操作详情会实时展示在此并同步切换实时工作区画面。")
                    }
                }
            }

            // Manual Interactive App Sandbox
            MipoCard {
                Layout.fillWidth: true
                radius: 12
                Layout.preferredHeight: manualSandboxCol.implicitHeight + 28

                ColumnLayout {
                    id: manualSandboxCol
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.leftMargin: 14
                    anchors.rightMargin: 14
                    spacing: 10

                    RowLayout {
                        Layout.fillWidth: true
                        Label {
                            text: qsTr("软件内应用交互沙箱（用户可直接调试）")
                            color: themeManager.colors.text
                            font.pixelSize: 13
                            font.bold: true
                            Layout.fillWidth: true
                        }
                        MipoButton {
                            visible: appSandboxScroll.zone.currentSandboxApp() !== null
                            implicitHeight: 26
                            leftPadding: 9
                            rightPadding: 9
                            text: qsTr("在实时工作区展示")
                            onClicked: if (appSandboxScroll.zone.currentSandboxApp()) appSandboxScroll.zone.switchToWorkspaceApp(String(appSandboxScroll.zone.currentSandboxApp().id || ""))
                        }
                        MipoButton {
                            visible: appSandboxScroll.zone.currentSandboxApp() !== null
                            implicitHeight: 26
                            leftPadding: 9
                            rightPadding: 9
                            text: qsTr("在主工作区打开")
                            onClicked: if (appSandboxScroll.zone.currentSandboxApp()) appSandboxScroll.zone.openAppInMainRequested(appSandboxScroll.zone.currentSandboxApp())
                        }
                    }

                    Label {
                        Layout.fillWidth: true
                        wrapMode: Text.WordWrap
                        text: qsTr("选择 MIPO 已安装应用，可在此独立区域直接查看或执行应用自动化动作：")
                        color: themeManager.colors.muted
                        font.pixelSize: 11
                    }

                    Flow {
                        Layout.fillWidth: true
                        spacing: 6
                        Repeater {
                            model: appSandboxScroll.zone.installedApps
                            delegate: MipoButton {
                                required property var modelData
                                implicitHeight: 28
                                leftPadding: 10
                                rightPadding: 10
                                highlighted: appSandboxScroll.zone.selectedSandboxAppId === String(modelData.id || "")
                                variant: appSandboxScroll.zone.selectedSandboxAppId === String(modelData.id || "") ? "primary" : ""
                                text: String(modelData.name || modelData.id)
                                onClicked: appSandboxScroll.zone.selectSandboxApp(String(modelData.id || ""))
                            }
                        }
                    }

                    Label {
                        visible: appSandboxScroll.zone.currentSandboxActions().length > 0
                        text: qsTr("可执行动作：")
                        color: themeManager.colors.muted
                        font.pixelSize: 11
                    }

                    Flow {
                        visible: appSandboxScroll.zone.currentSandboxActions().length > 0
                        Layout.fillWidth: true
                        spacing: 6
                        Repeater {
                            model: appSandboxScroll.zone.currentSandboxActions()
                            delegate: MipoButton {
                                required property var modelData
                                implicitHeight: 26
                                leftPadding: 8
                                rightPadding: 8
                                highlighted: appSandboxScroll.zone.selectedSandboxActionId === String(modelData.id || "")
                                text: (modelData.title || modelData.id) + " (" + modelData.id + ")"
                                onClicked: appSandboxScroll.zone.selectedSandboxActionId = String(modelData.id || "")
                            }
                        }
                    }

                    MipoTextArea {
                        visible: appSandboxScroll.zone.currentSandboxActions().length > 0
                        Layout.fillWidth: true
                        Layout.preferredHeight: 68
                        text: appSandboxScroll.zone.sandboxActionArgs
                        onTextChanged: appSandboxScroll.zone.sandboxActionArgs = text
                    }

                    RowLayout {
                        visible: appSandboxScroll.zone.currentSandboxActions().length > 0
                        Layout.fillWidth: true
                        Item { Layout.fillWidth: true }
                        MipoButton {
                            variant: "primary"
                            implicitHeight: 30
                            text: qsTr("在此工作区执行动作")
                            enabled: appSandboxScroll.zone.selectedSandboxActionId.length > 0
                            onClicked: appSandboxScroll.zone.executeSandboxAppAction()
                        }
                    }

                    Rectangle {
                        visible: appSandboxScroll.zone.sandboxActionResult.length > 0
                        Layout.fillWidth: true
                        Layout.preferredHeight: sandboxOutLabel.implicitHeight + 18
                        radius: 8
                        color: appSandboxScroll.zone.sandboxActionError ? themeManager.colors.dangerSurface : themeManager.colors.surfaceRaised
                        border.color: appSandboxScroll.zone.sandboxActionError ? themeManager.colors.dangerBorder : themeManager.colors.border
                        Label {
                            id: sandboxOutLabel
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.verticalCenter: parent.verticalCenter
                            anchors.leftMargin: 10
                            anchors.rightMargin: 10
                            text: appSandboxScroll.zone.sandboxActionResult
                            color: appSandboxScroll.zone.sandboxActionError ? themeManager.colors.dangerText : themeManager.colors.textSecondary
                            font.pixelSize: 11
                            wrapMode: Text.WrapAnywhere
                        }
                    }
                }
            }
        }
    }
}
