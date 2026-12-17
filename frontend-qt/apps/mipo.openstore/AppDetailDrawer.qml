import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "OpenStoreHelpers.js" as Helpers

Rectangle {
    id: drawer
    required property var rootWin
    required property var colors

    visible: rootWin.detailOpen
    width: 470
    color: colors.sidebar
    border.width: 1
    border.color: colors.border

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 14
        spacing: 10

        RowLayout {
            Layout.fillWidth: true
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2
                Text { text: rootWin.selectedRepoName || rootWin.selectedRepoSlug; color: colors.text; font.pixelSize: 16; font.weight: Font.Bold; elide: Text.ElideRight; Layout.fillWidth: true }
                Text {
                    text: rootWin.selectedRepoSlug + " · " + rootWin.selectedRepoForge + (rootWin.selectedFromCache ? qsTr(" · 已缓存 (15分钟)") : "")
                    color: colors.muted
                    font.pixelSize: 11
                }
            }
            Button {
                text: qsTr("刷新")
                enabled: !rootWin.loadingReleases
                onClicked: rootWin.inspectRepo(rootWin.selectedRepoSlug, rootWin.selectedRepoForge, rootWin.selectedRepoBaseUrl, rootWin.selectedRepoName, true)
            }
            Button {
                text: qsTr("加入追踪")
                onClicked: rootWin.trackRepo(rootWin.selectedRepoSlug, rootWin.selectedRepoForge, rootWin.selectedRepoBaseUrl, rootWin.selectedRepoName)
            }
            Button { text: qsTr("关闭"); onClicked: rootWin.detailOpen = false }
        }

        ProgressBar {
            visible: rootWin.downloading
            Layout.fillWidth: true
            from: 0
            to: 100
            value: rootWin.downloadPercent
        }
        Text {
            visible: rootWin.downloadMessage.length > 0
            text: rootWin.downloadMessage
            color: colors.accent
            font.pixelSize: 12
        }

        Text {
            visible: rootWin.loadingReleases
            text: qsTr("正在从代码托管平台获取可用发行版并匹配本机架构...")
            color: colors.muted
            font.pixelSize: 12
        }

        ScrollView {
            id: detailScroll
            Layout.fillWidth: true
            Layout.fillHeight: true
            contentWidth: availableWidth
            clip: true

            ColumnLayout {
                width: detailScroll.availableWidth
                spacing: 10

                Repeater {
                    model: rootWin.selectedReleases
                    delegate: Rectangle {
                        required property var modelData
                        readonly property string relTag: String(modelData.tagName || "")
                        Layout.fillWidth: true
                        implicitHeight: relCol.implicitHeight + 20
                        radius: 10
                        color: colors.card
                        border.width: 1
                        border.color: colors.border

                        ColumnLayout {
                            id: relCol
                            anchors.fill: parent
                            anchors.margins: 10
                            spacing: 6

                            RowLayout {
                                Layout.fillWidth: true
                                Text { text: String(modelData.name || modelData.tagName); color: colors.text; font.pixelSize: 14; font.weight: Font.DemiBold; Layout.fillWidth: true; elide: Text.ElideRight }
                                Text { text: String(modelData.tagName || ""); color: colors.accent; font.pixelSize: 12 }
                            }

                            Repeater {
                                model: Helpers.toList(modelData.assets)
                                delegate: Rectangle {
                                    required property var modelData
                                    Layout.fillWidth: true
                                    height: 44
                                    radius: 8
                                    color: modelData.isRecommended ? colors.accentSoft : colors.cardAlt
                                    border.width: modelData.isRecommended ? 1 : 0
                                    border.color: modelData.isRecommended ? colors.accent : "transparent"

                                    RowLayout {
                                        anchors.fill: parent
                                        anchors.leftMargin: 10
                                        anchors.rightMargin: 10
                                        spacing: 8
                                        ColumnLayout {
                                            Layout.fillWidth: true
                                            spacing: 1
                                            Text { text: String(modelData.name || ""); color: colors.text; font.pixelSize: 12; elide: Text.ElideRight; Layout.fillWidth: true }
                                            Text {
                                                text: String(modelData.detectedPlatform || "")
                                                    + " · " + Helpers.formatBytes(modelData.sizeBytes)
                                                    + (modelData.isRecommended ? qsTr(" · 推荐匹配") : "")
                                                    + (modelData.expectedSha256 ? qsTr(" · 含 SHA-256") : "")
                                                color: colors.muted
                                                font.pixelSize: 10
                                            }
                                        }
                                        Button {
                                            text: qsTr("下载安装")
                                            enabled: !rootWin.downloading
                                            onClicked: rootWin.installAsset(relTag, modelData)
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
