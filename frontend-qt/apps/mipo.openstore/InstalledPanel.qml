import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Dialogs 6.8
import QtQuick.Layouts 6.8
import "OpenStoreHelpers.js" as Helpers

ColumnLayout {
    id: pane
    required property var rootWin
    required property var colors
    spacing: 12

    property bool showImportBox: false
    property string jsonBuffer: ""

    readonly property bool hasPendingUpdates: {
        var list = rootWin.trackedApps || [];
        for (var i = 0; i < list.length; i++) {
            if (list[i] && list[i].hasUpdate) return true;
        }
        return false;
    }

    FileDialog {
        id: exportObtainiumDialog
        fileMode: FileDialog.SaveFile
        title: qsTr("导出 Obtainium 追踪清单 JSON")
        nameFilters: [qsTr("JSON 文件 (*.json)"), qsTr("所有文件 (*)")]
        onAccepted: {
            var raw = String(selectedFile || "").replace(/^file:\/\//, "");
            if (Qt.platform.os === "windows" && /^\/[A-Za-z]:/.test(raw)) raw = raw.substring(1);
            var res = rootWin.bridge.exportTrackedApps(decodeURIComponent(raw));
            rootWin.showToast(res && res.ok ? qsTr("已导出追踪清单文件") : ((res && res.message) || qsTr("导出失败")), !(res && res.ok));
        }
    }

    RowLayout {
        Layout.fillWidth: true
        spacing: 8
        ColumnLayout {
            Layout.fillWidth: true
            spacing: 2
            Text { text: qsTr("已追踪的开源软件与更新中心"); color: colors.text; font.pixelSize: 16; font.weight: Font.Bold }
            Text { text: qsTr("校验上游版本与 SHA-256 指纹，支持 Obtainium 标准 JSON 列表导入导出"); color: colors.muted; font.pixelSize: 12 }
        }
        Button { text: qsTr("检查全部更新"); onClicked: rootWin.checkAllUpdates() }
        Button {
            visible: pane.hasPendingUpdates
            text: rootWin.updatingAll ? qsTr("正在全部更新...") : qsTr("全部更新")
            enabled: !rootWin.updatingAll
            onClicked: rootWin.updateAllInstalled()
        }
        Button { text: qsTr("导入/导出列表"); onClicked: pane.showImportBox = !pane.showImportBox }
        Button { text: qsTr("打开下载目录"); onClicked: rootWin.openDownloadsDir() }
    }

    Rectangle {
        visible: pane.showImportBox
        Layout.fillWidth: true
        implicitHeight: impCol.implicitHeight + 20
        radius: 10
        color: colors.card
        border.width: 1
        border.color: colors.accent
        ColumnLayout {
            id: impCol
            anchors.fill: parent
            anchors.margins: 10
            spacing: 8
            TextArea {
                Layout.fillWidth: true
                Layout.preferredHeight: 110
                placeholderText: qsTr("在此粘贴 Obtainium JSON 清单内容，或点击下方「生成导出 JSON」...")
                text: pane.jsonBuffer
                onTextChanged: pane.jsonBuffer = text
                color: colors.text
                background: Rectangle { color: colors.cardAlt; radius: 6 }
            }
            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                Button {
                    text: qsTr("导入追踪清单")
                    enabled: pane.jsonBuffer.trim().length > 0
                    onClicked: rootWin.importObtainium(pane.jsonBuffer)
                }
                Button {
                    text: qsTr("生成导出 JSON")
                    onClicked: {
                        var res = rootWin.bridge.exportTrackedApps("");
                        if (res && res.ok) pane.jsonBuffer = String(res.exportJson || "");
                    }
                }
                Button {
                    text: qsTr("导出到文件...")
                    onClicked: exportObtainiumDialog.open()
                }
            }
        }
    }

    ScrollView {
        id: installedScroll
        Layout.fillWidth: true
        Layout.fillHeight: true
        contentWidth: availableWidth
        clip: true
        ColumnLayout {
            width: installedScroll.availableWidth
            spacing: 8

            Rectangle {
                visible: rootWin.trackedApps.length === 0
                Layout.fillWidth: true
                height: 110
                radius: 12
                color: colors.card
                border.width: 1
                border.color: colors.border
                Text {
                    anchors.centerIn: parent
                    text: qsTr("暂未追踪任何开源软件，可在探索页点击安装或「加入追踪」。")
                    color: colors.muted
                    font.pixelSize: 13
                }
            }

            Repeater {
                model: rootWin.trackedApps
                delegate: Rectangle {
                    required property var modelData
                    Layout.fillWidth: true
                    height: 68
                    radius: 10
                    color: colors.card
                    border.width: 1
                    border.color: modelData.hasUpdate ? colors.warning : colors.border

                    RowLayout {
                        anchors.fill: parent
                        anchors.margins: 12
                        spacing: 10

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2
                            RowLayout {
                                spacing: 8
                                Text { text: String(modelData.name || modelData.repoSlug); color: colors.text; font.pixelSize: 14; font.weight: Font.DemiBold }
                                Text {
                                    text: (modelData.installedVersion || qsTr("未记录版本"))
                                        + (modelData.hasUpdate ? (" -> " + modelData.latestVersion + qsTr(" (有新版本)")) : "")
                                    color: modelData.hasUpdate ? colors.warning : colors.success
                                    font.pixelSize: 12
                                }
                            }
                            Text {
                                text: String(modelData.repoSlug || "")
                                    + (modelData.installedSha256 ? (" · SHA-256 " + Helpers.shortSha(modelData.installedSha256)) : "")
                                color: colors.muted
                                font.pixelSize: 11
                                elide: Text.ElideMiddle
                                Layout.fillWidth: true
                            }
                        }

                        Button {
                            visible: String(modelData.installPath || "").length > 0
                            text: qsTr("打开应用")
                            onClicked: rootWin.launchInstalled(modelData.installPath)
                        }
                        Button {
                            text: modelData.hasUpdate ? qsTr("查看新版") : qsTr("查看发行版")
                            onClicked: rootWin.inspectRepo(modelData.repoSlug, modelData.forge, modelData.forgeBaseUrl || "", modelData.name)
                        }
                        Button {
                            text: qsTr("移除")
                            onClicked: rootWin.untrackRepo(modelData.id)
                        }
                    }
                }
            }
        }
    }
}
