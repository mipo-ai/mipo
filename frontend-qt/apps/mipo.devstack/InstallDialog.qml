import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "DevStackHelpers.js" as Helpers

Rectangle {
    id: dlg
    required property var rootWin
    required property var colors

    visible: rootWin.installDialogOpen
    anchors.fill: parent
    color: "#88000000"
    z: 90

    MouseArea { anchors.fill: parent }

    Rectangle {
        anchors.centerIn: parent
        width: Math.min(760, parent.width - 48)
        height: Math.min(560, parent.height - 48)
        radius: 14
        color: colors.card
        border.width: 1
        border.color: colors.border

        ColumnLayout {
            anchors.fill: parent
            anchors.margins: 16
            spacing: 12

            RowLayout {
                Layout.fillWidth: true
                Text { text: qsTr("安装便携运行时与原生服务版本"); color: colors.text; font.pixelSize: 16; font.weight: Font.Bold; Layout.fillWidth: true }
                Button { text: qsTr("关闭"); onClicked: rootWin.installDialogOpen = false }
            }

            ProgressBar {
                visible: rootWin.installing
                Layout.fillWidth: true
                from: 0
                to: 100
                value: rootWin.installPercent
            }
            Text {
                visible: rootWin.installMessage.length > 0
                text: rootWin.installMessage
                color: colors.accent
                font.pixelSize: 12
            }

            ScrollView {
                id: installScroll
                Layout.fillWidth: true
                Layout.fillHeight: true
                contentWidth: availableWidth
                clip: true

                ColumnLayout {
                    width: installScroll.availableWidth
                    spacing: 8
                    Repeater {
                        model: rootWin.catalog
                        delegate: Rectangle {
                            required property var modelData
                            Layout.fillWidth: true
                            implicitHeight: catRow.implicitHeight + 18
                            radius: 10
                            color: colors.cardAlt
                            border.width: 1
                            border.color: colors.border

                            ColumnLayout {
                                id: catRow
                                anchors.fill: parent
                                anchors.margins: 9
                                spacing: 6

                                RowLayout {
                                    Layout.fillWidth: true
                                    Text { text: String(modelData.name || modelData.id); color: colors.text; font.pixelSize: 13; font.weight: Font.DemiBold; Layout.fillWidth: true }
                                    Text { text: modelData.kind === "runtime" ? qsTr("语言运行时") : qsTr("本地服务"); color: colors.muted; font.pixelSize: 11 }
                                }

                                Flow {
                                    id: verFlow
                                    Layout.fillWidth: true
                                    spacing: 8
                                    property string catItemId: String(modelData.id || "")
                                    property string catItemKind: String(modelData.kind || "runtime")
                                    Repeater {
                                        model: Helpers.toList(modelData.versions)
                                        delegate: Button {
                                            required property var modelData
                                            text: String(modelData.version || "") + (modelData.archiveType === "system-pkg" ? (" · " + (modelData.brewFormula || modelData.aptPkg)) : qsTr(" · 一键下载"))
                                            onClicked: {
                                                rootWin.installCatalogItem(verFlow.catItemId, modelData.version, verFlow.catItemKind);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
