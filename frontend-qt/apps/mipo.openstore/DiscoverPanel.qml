import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "OpenStoreHelpers.js" as Helpers

ColumnLayout {
    id: pane
    required property var rootWin
    required property var colors
    spacing: 12

    property string searchQuery: ""
    property string categoryFilter: "all"
    property string forgeFilter: "all"
    property string customRepoInput: ""
    property bool liveForgeSearch: false

    RowLayout {
        Layout.fillWidth: true
        spacing: 8
        TextField {
            Layout.fillWidth: true
            placeholderText: qsTr("搜索开源软件名称、描述或仓库名...")
            text: pane.searchQuery
            onTextChanged: pane.searchQuery = text
            onAccepted: rootWin.searchApps(pane.searchQuery, pane.categoryFilter, pane.liveForgeSearch, pane.forgeFilter)
        }
        ComboBox {
            visible: pane.liveForgeSearch
            model: ["all", "github", "codeberg", "gitee", "forgejo"]
            onActivated: pane.forgeFilter = currentText
        }
        CheckBox {
            text: qsTr("联网检索多代码托管平台")
            checked: pane.liveForgeSearch
            onToggled: pane.liveForgeSearch = checked
        }
        Button {
            text: rootWin.searching ? qsTr("检索中...") : qsTr("搜索")
            enabled: !rootWin.searching
            onClicked: rootWin.searchApps(pane.searchQuery, pane.categoryFilter, pane.liveForgeSearch, pane.forgeFilter)
        }
    }

    // Direct owner/repo or URL add bar (auto-detects GitHub/Codeberg/Gitee/custom Forgejo)
    RowLayout {
        Layout.fillWidth: true
        spacing: 8
        TextField {
            Layout.fillWidth: true
            placeholderText: qsTr("粘贴任意仓库完整网址或 owner/repo（自动识别托管平台）...")
            text: pane.customRepoInput
            onTextChanged: pane.customRepoInput = text
            onAccepted: if (pane.customRepoInput.trim()) rootWin.inspectRepo(pane.customRepoInput.trim(), "", "", "", false)
        }
        Button {
            text: qsTr("读取发行版")
            enabled: pane.customRepoInput.trim().length > 0
            onClicked: rootWin.inspectRepo(pane.customRepoInput.trim(), "", "", "", false)
        }
    }

    // Category filter pills
    Flow {
        Layout.fillWidth: true
        spacing: 8
        Repeater {
            model: [
                { key: "all", label: qsTr("全部") },
                { key: "developer", label: qsTr("开发工具") },
                { key: "ai", label: qsTr("本地 AI") },
                { key: "productivity", label: qsTr("效率笔记") },
                { key: "privacy", label: qsTr("隐私安全") },
                { key: "media", label: qsTr("影音媒体") },
                { key: "network", label: qsTr("网络传输") },
                { key: "terminal", label: qsTr("终端工具") },
                { key: "utilities", label: qsTr("实用工具") }
            ]
            delegate: Rectangle {
                required property var modelData
                readonly property bool sel: pane.categoryFilter === modelData.key
                height: 28
                width: catTxt.implicitWidth + 20
                radius: 14
                color: sel ? colors.accent : colors.card
                border.width: 1
                border.color: sel ? colors.accent : colors.border
                Text { id: catTxt; anchors.centerIn: parent; text: modelData.label; color: sel ? "#FFFFFF" : colors.text; font.pixelSize: 12 }
                MouseArea {
                    anchors.fill: parent
                    cursorShape: Qt.PointingHandCursor
                    onClicked: {
                        pane.categoryFilter = modelData.key;
                        rootWin.searchApps(pane.searchQuery, pane.categoryFilter, false, pane.forgeFilter);
                    }
                }
            }
        }
    }

    ScrollView {
        id: discoverScroll
        Layout.fillWidth: true
        Layout.fillHeight: true
        contentWidth: availableWidth
        clip: true

        ColumnLayout {
            width: discoverScroll.availableWidth
            spacing: 12

            // Curated list
            GridLayout {
                Layout.fillWidth: true
                columns: Math.max(1, Math.floor(pane.width / 340))
                columnSpacing: 10
                rowSpacing: 10

                Repeater {
                    model: rootWin.discoverApps
                    delegate: Rectangle {
                        required property var modelData
                        Layout.fillWidth: true
                        implicitHeight: cardCol.implicitHeight + 24
                        radius: 12
                        color: colors.card
                        border.width: 1
                        border.color: colors.border

                        ColumnLayout {
                            id: cardCol
                            anchors.fill: parent
                            anchors.margins: 12
                            spacing: 8

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 10
                                Rectangle {
                                    width: 36
                                    height: 36
                                    radius: 9
                                    color: colors.accentSoft
                                    Text {
                                        anchors.centerIn: parent
                                        text: Helpers.monogram(modelData.name)
                                        color: colors.accent
                                        font.pixelSize: 13
                                        font.weight: Font.Bold
                                    }
                                }
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2
                                    RowLayout {
                                        spacing: 6
                                        Text { text: String(modelData.name || modelData.repoSlug); color: colors.text; font.pixelSize: 14; font.weight: Font.DemiBold; elide: Text.ElideRight; Layout.fillWidth: true }
                                        Rectangle {
                                            height: 18
                                            width: fgTxt.implicitWidth + 10
                                            radius: 4
                                            color: colors.cardAlt
                                            Text { id: fgTxt; anchors.centerIn: parent; text: String(modelData.forge || "git"); color: colors.muted; font.pixelSize: 10 }
                                        }
                                    }
                                    Text { text: String(modelData.repoSlug || ""); color: colors.muted; font.pixelSize: 11; elide: Text.ElideRight; Layout.fillWidth: true }
                                }
                            }

                            Text {
                                text: String(modelData.summary || modelData.description || "")
                                color: colors.muted
                                font.pixelSize: 12
                                wrapMode: Text.WordWrap
                                maximumLineCount: 2
                                elide: Text.ElideRight
                                Layout.fillWidth: true
                            }

                            RowLayout {
                                Layout.fillWidth: true
                                Text {
                                    text: modelData.license ? String(modelData.license) : (modelData.language || "")
                                    color: colors.muted
                                    font.pixelSize: 11
                                    Layout.fillWidth: true
                                }
                                Button {
                                    text: qsTr("查看发行版 / 安装")
                                    onClicked: rootWin.inspectRepo(modelData.repoSlug, modelData.forge, modelData.forgeBaseUrl || "", modelData.name || modelData.repoSlug)
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
