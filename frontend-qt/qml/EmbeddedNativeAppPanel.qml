import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

ScrollView {
    id: nativeScroll
    required property var page

    clip: true
    contentWidth: availableWidth

    Item {
        width: nativeScroll.availableWidth
        implicitHeight: nativeCol.implicitHeight + 48

        ColumnLayout {
            id: nativeCol
            width: Math.min(parent.width - 56, 1020)
            anchors.horizontalCenter: parent.horizontalCenter
            y: 24
            spacing: 18

            MipoCard {
                Layout.fillWidth: true
                Layout.preferredHeight: Math.max(128, heroCol.implicitHeight + 48)
                accentBordered: true

                ColumnLayout {
                    id: heroCol
                    anchors.left: parent.left; anchors.right: parent.right; anchors.verticalCenter: parent.verticalCenter
                    anchors.leftMargin: 24; anchors.rightMargin: 24
                    spacing: 16

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 16

                        MipoLogoTile {
                            size: 58
                            accentColor: nativeScroll.page.appLogoColor(nativeScroll.page.app)
                            officialLogo: Boolean(nativeScroll.page.app && nativeScroll.page.app.id === "mipo.memory")
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 6

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 8
                                Label {
                                    text: nativeScroll.page.app ? nativeScroll.page.app.name : qsTr("应用工作区")
                                    color: themeManager.colors.text; font.pixelSize: 22; font.bold: true
                                }
                                MipoBadge {
                                    visible: nativeScroll.page.app !== null && Boolean(nativeScroll.page.app.version)
                                    text: "v" + (nativeScroll.page.app ? nativeScroll.page.app.version : "")
                                    tone: "accent"; compact: true
                                }
                                MipoBadge {
                                    text: nativeScroll.page.app && nativeScroll.page.app.automatable ? qsTr("支持本地控制协议") : qsTr("原生桌面应用")
                                    tone: nativeScroll.page.app && nativeScroll.page.app.automatable ? "success" : "neutral"
                                    dot: true; compact: true
                                }
                                MipoBadge {
                                    visible: nativeScroll.page.app !== null && nativeScroll.page.app.id === nativeScroll.page.defaultAppId
                                    text: qsTr("启动默认"); tone: "info"; compact: true
                                }
                                Item { Layout.fillWidth: true }
                            }

                            Label {
                                text: nativeScroll.page.app && nativeScroll.page.app.description ? nativeScroll.page.app.description : qsTr("已注册到 MIPO HUB 的本机原生应用。")
                                color: themeManager.colors.muted; font.pixelSize: 13
                                wrapMode: Text.WordWrap; Layout.fillWidth: true
                            }
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 10

                        MipoButton {
                            variant: "primary"; iconName: "fullscreen"; text: qsTr("在独立窗口启动")
                            onClicked: nativeScroll.page.externalLaunchRequested(nativeScroll.page.app)
                        }
                        MipoButton {
                            text: nativeScroll.page.app && nativeScroll.page.app.id === nativeScroll.page.defaultAppId ? qsTr("取消启动默认") : qsTr("设为启动默认")
                            onClicked: nativeScroll.page.toggleDefaultApp()
                        }
                        MipoButton {
                            visible: typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasOfficialMarket
                            text: qsTr("应用中心"); iconName: "layers"; flat: true
                            onClicked: nativeScroll.page.marketRequested()
                        }
                        Item { Layout.fillWidth: true }
                        MipoButton {
                            text: qsTr("返回 MIPO HUB")
                            onClicked: nativeScroll.page.backRequested()
                        }
                    }
                }
            }

            MipoCard {
                Layout.fillWidth: true
                Layout.preferredHeight: Math.max(120, metaCol.implicitHeight + 36)

                ColumnLayout {
                    id: metaCol
                    anchors.left: parent.left; anchors.right: parent.right; anchors.verticalCenter: parent.verticalCenter
                    anchors.leftMargin: 18; anchors.rightMargin: 18
                    spacing: 10

                    Label { text: qsTr("应用信息"); color: themeManager.colors.text; font.pixelSize: 15; font.bold: true }
                    Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: themeManager.colors.borderSubtle }
                    RowLayout {
                        Layout.fillWidth: true
                        Label { text: qsTr("应用标识"); color: themeManager.colors.muted; Layout.preferredWidth: 110; font.pixelSize: 12 }
                        Label { text: nativeScroll.page.app ? (nativeScroll.page.app.id || "") : ""; color: themeManager.colors.textSecondary; font.pixelSize: 12; Layout.fillWidth: true; elide: Text.ElideMiddle }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        Label { text: qsTr("安装路径"); color: themeManager.colors.muted; Layout.preferredWidth: 110; font.pixelSize: 12 }
                        Label { text: nativeScroll.page.app ? (nativeScroll.page.app.installedPath || nativeScroll.page.app.entryPath || qsTr("受管目录")) : ""; color: themeManager.colors.textSecondary; font.pixelSize: 12; Layout.fillWidth: true; elide: Text.ElideMiddle }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        Label { text: qsTr("运行方式"); color: themeManager.colors.muted; Layout.preferredWidth: 110; font.pixelSize: 12 }
                        Label {
                            text: qsTr("该应用为原生可执行包（未声明 HTML/Web 内嵌入口）；当前在应用内展示工作区与控制面板，点击“在独立窗口启动”可拉起原生窗口。")
                            color: themeManager.colors.muted; font.pixelSize: 12
                            wrapMode: Text.WordWrap; Layout.fillWidth: true
                        }
                    }
                }
            }

            MipoCard {
                visible: nativeScroll.page.declaredActions().length > 0
                Layout.fillWidth: true
                Layout.preferredHeight: Math.max(180, actionCol.implicitHeight + 40)

                ColumnLayout {
                    id: actionCol
                    anchors.left: parent.left; anchors.right: parent.right; anchors.verticalCenter: parent.verticalCenter
                    anchors.leftMargin: 20; anchors.rightMargin: 20
                    spacing: 12

                    RowLayout {
                        Layout.fillWidth: true
                        Icon { name: "bolt"; size: 17; color: themeManager.colors.accent }
                        Label { text: qsTr("应用内本地自动化控制（mipo-app-control-v1）"); color: themeManager.colors.text; font.pixelSize: 15; font.bold: true; Layout.fillWidth: true }
                        MipoBadge { text: nativeScroll.page.declaredActions().length + qsTr(" 个声明动作"); tone: "accent"; compact: true }
                    }

                    Flow {
                        Layout.fillWidth: true
                        spacing: 8
                        Repeater {
                            model: nativeScroll.page.declaredActions()
                            delegate: MipoButton {
                                id: actionButton
                                required property var modelData
                                text: (actionButton.modelData.title || actionButton.modelData.id) + " (" + actionButton.modelData.id + ")"
                                highlighted: nativeScroll.page.selectedActionId === actionButton.modelData.id
                                Accessible.checked: nativeScroll.page.selectedActionId === actionButton.modelData.id
                                Accessible.role: Accessible.RadioButton
                                onClicked: nativeScroll.page.selectedActionId = actionButton.modelData.id
                            }
                        }
                    }

                    Label { text: qsTr("调用参数（JSON 对象）"); color: themeManager.colors.muted; font.pixelSize: 12 }
                    MipoTextArea {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 84
                        text: nativeScroll.page.actionArgsText
                        onTextChanged: nativeScroll.page.actionArgsText = text
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        Item { Layout.fillWidth: true }
                        MipoButton {
                            variant: "primary"; text: qsTr("执行操作")
                            enabled: nativeScroll.page.selectedActionId.length > 0
                            onClicked: nativeScroll.page.runSelectedAction()
                        }
                    }

                    Rectangle {
                        visible: nativeScroll.page.actionOutput.length > 0
                        Layout.fillWidth: true
                        Layout.preferredHeight: outputLabel.implicitHeight + 24
                        radius: 10
                        color: nativeScroll.page.actionError ? themeManager.colors.dangerSurface : themeManager.colors.surfaceRaised
                        border.color: nativeScroll.page.actionError ? themeManager.colors.dangerBorder : themeManager.colors.border
                        Label {
                            id: outputLabel
                            anchors.left: parent.left; anchors.right: parent.right; anchors.verticalCenter: parent.verticalCenter
                            anchors.leftMargin: 12; anchors.rightMargin: 12
                            text: nativeScroll.page.actionOutput
                            color: nativeScroll.page.actionError ? themeManager.colors.dangerText : themeManager.colors.textSecondary
                            font.pixelSize: 12; wrapMode: Text.WrapAnywhere
                        }
                    }
                }
            }
        }
    }
}
