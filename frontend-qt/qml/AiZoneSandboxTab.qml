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
        implicitHeight: tab1Col.implicitHeight + 40

        ColumnLayout {
            id: tab1Col
            width: Math.min(1040, Math.max(0, parent.width - 40))
            anchors.horizontalCenter: parent.horizontalCenter
            y: 20
            spacing: 14

            // Latest AI App Invoke Card (compact)
            MipoCard {
                Layout.fillWidth: true
                Layout.preferredHeight: latestInvokeCol.implicitHeight + 24

                ColumnLayout {
                    id: latestInvokeCol
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.leftMargin: 16
                    anchors.rightMargin: 16
                    spacing: 6

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        Icon { name: "bolt"; size: 15; color: themeManager.colors.accent }
                        Label {
                            text: qsTr("最近一次应用动作调用")
                            color: themeManager.colors.text
                            font.pixelSize: 13
                            font.bold: true
                            Layout.fillWidth: true
                        }
                        MipoBadge {
                            text: appSandboxScroll.zone.lastAppInvoke
                                ? (appSandboxScroll.zone.lastAppInvoke.ok ? qsTr("成功") : qsTr("失败"))
                                : qsTr("等待调用")
                            tone: appSandboxScroll.zone.lastAppInvoke ? (appSandboxScroll.zone.lastAppInvoke.ok ? "success" : "danger") : "neutral"
                            compact: true
                        }
                    }

                    Label {
                        Layout.fillWidth: true
                        wrapMode: Text.WordWrap
                        maximumLineCount: 4
                        elide: Text.ElideRight
                        color: themeManager.colors.textSecondary
                        font.pixelSize: 12
                        text: appSandboxScroll.zone.lastAppInvoke
                            ? ((appSandboxScroll.zone.lastAppInvoke.appId || "") + " · " + (appSandboxScroll.zone.lastAppInvoke.action || "")
                               + "\n" + (appSandboxScroll.zone.lastAppInvoke.resultText || ""))
                            : qsTr("AI 通过 apps.invoke 或浏览器动作调用本地应用时，最近一次执行详情会同步展示在这里。")
                    }
                }
            }

            // Manual Interactive App Sandbox
            MipoCard {
                Layout.fillWidth: true
                Layout.preferredHeight: manualSandboxCol.implicitHeight + 28

                ColumnLayout {
                    id: manualSandboxCol
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.leftMargin: 16
                    anchors.rightMargin: 16
                    spacing: 10

                    RowLayout {
                        Layout.fillWidth: true
                        Label {
                            text: qsTr("手动指令调试台")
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
                            font.pixelSize: 11
                            text: qsTr("查看实时画面")
                            onClicked: if (appSandboxScroll.zone.currentSandboxApp()) appSandboxScroll.zone.switchToWorkspaceApp(String(appSandboxScroll.zone.currentSandboxApp().id || ""))
                        }
                        MipoButton {
                            visible: appSandboxScroll.zone.currentSandboxApp() !== null
                            implicitHeight: 26
                            leftPadding: 9
                            rightPadding: 9
                            font.pixelSize: 11
                            flat: true
                            text: qsTr("主窗口打开")
                            onClicked: if (appSandboxScroll.zone.currentSandboxApp()) appSandboxScroll.zone.openAppInMainRequested(appSandboxScroll.zone.currentSandboxApp())
                        }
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
                                font.pixelSize: 12
                                highlighted: appSandboxScroll.zone.selectedSandboxAppId === String(modelData.id || "")
                                variant: appSandboxScroll.zone.selectedSandboxAppId === String(modelData.id || "") ? "primary" : ""
                                text: String(modelData.name || modelData.id)
                                onClicked: appSandboxScroll.zone.selectSandboxApp(String(modelData.id || ""))
                            }
                        }
                    }

                    Rectangle {
                        visible: appSandboxScroll.zone.currentSandboxActions().length > 0
                        Layout.fillWidth: true
                        height: 1
                        color: themeManager.colors.borderSubtle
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
                                font.pixelSize: 11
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
                            leftPadding: 14
                            rightPadding: 14
                            font.pixelSize: 12
                            text: qsTr("执行动作")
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
