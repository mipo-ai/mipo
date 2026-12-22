import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Dialogs
import "DevStackHelpers.js" as Helpers

ColumnLayout {
    id: pane
    required property var rootWin
    required property var colors
    spacing: 12

    property string projectDirInput: ""
    property var projectResolved: ({})
    property string selectedLangId: "php"
    property string selectedPinVersion: ""
    property string customPathInput: ""
    property var phpExtensions: []
    property string phpIniPath: ""

    FolderDialog {
        id: projPicker
        onAccepted: {
            var p = String(selectedFolder || "");
            if (p.indexOf("file://") === 0) p = p.slice(7);
            pane.projectDirInput = p;
            pane.refreshProjectEnv();
        }
    }

    function refreshProjectEnv() {
        if (!pane.projectDirInput.trim()) {
            pane.projectResolved = ({});
            return;
        }
        var res = rootWin.bridge.listRuntimes(pane.projectDirInput.trim());
        if (res && res.ok) {
            pane.projectResolved = res.projectRuntimes || ({});
        }
    }

    RowLayout {
        Layout.fillWidth: true
        spacing: 8
        ColumnLayout {
            Layout.fillWidth: true
            spacing: 2
            Text { text: qsTr("多语言运行时与目录级版本隔离（9 大语言）"); color: colors.text; font.pixelSize: 16; font.weight: Font.Bold }
            Text { text: qsTr("自动发现本机系统、Homebrew、nvm/fnm/uv/rustup 及隔离下载版本，生成跨平台 PATH Shim"); color: colors.muted; font.pixelSize: 12 }
        }
        Button { text: qsTr("生成并刷新 Shims"); onClicked: rootWin.generateShimsAndNotify() }
        Button { text: qsTr("下载便携运行时"); onClicked: rootWin.installDialogOpen = true }
    }

    // Per-project version pin card
    Rectangle {
        Layout.fillWidth: true
        implicitHeight: pinCol.implicitHeight + 20
        radius: 12
        color: colors.card
        border.width: 1
        border.color: colors.border

        ColumnLayout {
            id: pinCol
            anchors.fill: parent
            anchors.margins: 10
            spacing: 8

            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                Text { text: qsTr("项目目录版本隔离（.mipo-env.json）："); color: colors.text; font.pixelSize: 13; font.weight: Font.Medium }
                TextField {
                    Layout.fillWidth: true
                    placeholderText: qsTr("选择或输入项目目录路径")
                    text: pane.projectDirInput
                    onTextChanged: pane.projectDirInput = text
                }
                Button { text: qsTr("浏览"); onClicked: projPicker.open() }
                Button { text: qsTr("探测生效版本"); onClicked: pane.refreshProjectEnv() }
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                ComboBox {
                    model: ["php", "node", "python", "go", "java", "rust", "ruby", "bun", "deno"]
                    onActivated: pane.selectedLangId = currentText
                }
                TextField {
                    Layout.preferredWidth: 160
                    placeholderText: qsTr("版本号（如 8.3 或 22）")
                    text: pane.selectedPinVersion
                    onTextChanged: pane.selectedPinVersion = text
                }
                Button {
                    text: qsTr("写入项目锁定")
                    onClicked: {
                        var res = rootWin.bridge.setProjectRuntime(pane.projectDirInput.trim(), pane.selectedLangId, pane.selectedPinVersion.trim(), "");
                        if (res && res.ok) {
                            pane.projectResolved = res.runtimes || ({});
                            rootWin.showToast(qsTr("已写入 .mipo-env.json"), false);
                        } else {
                            rootWin.showToast((res && res.message) || qsTr("写入失败"), true);
                        }
                    }
                }
                Item { Layout.fillWidth: true }
                Text {
                    text: qsTr("Shim 目录：") + String(rootWin.platformInfo.shimsDir || "")
                    color: colors.muted
                    font.pixelSize: 11
                    elide: Text.ElideMiddle
                    Layout.maximumWidth: 320
                }
            }
        }
    }

    ScrollView {
        id: runtimesScroll
        Layout.fillWidth: true
        Layout.fillHeight: true
        contentWidth: availableWidth
        clip: true

        ColumnLayout {
            width: runtimesScroll.availableWidth
            spacing: 10

            Repeater {
                model: rootWin.runtimes
                delegate: Rectangle {
                    required property var modelData
                    readonly property var versionsList: Helpers.toList(modelData.versions)
                    Layout.fillWidth: true
                    implicitHeight: rtCol.implicitHeight + 22
                    radius: 12
                    color: colors.card
                    border.width: 1
                    border.color: colors.border

                    ColumnLayout {
                        id: rtCol
                        anchors.fill: parent
                        anchors.margins: 11
                        spacing: 8

                        RowLayout {
                            Layout.fillWidth: true
                            Text {
                                text: String(modelData.name || modelData.id)
                                color: colors.text
                                font.pixelSize: 14
                                font.weight: Font.DemiBold
                            }
                            Rectangle {
                                visible: String(modelData.defaultVersion || "").length > 0
                                height: 20
                                width: defTxt.implicitWidth + 12
                                radius: 5
                                color: colors.accentSoft
                                Text {
                                    id: defTxt
                                    anchors.centerIn: parent
                                    text: qsTr("默认: ") + String(modelData.defaultVersion || "")
                                    color: colors.accent
                                    font.pixelSize: 11
                                }
                            }
                            Rectangle {
                                visible: Boolean(pane.projectResolved[modelData.id])
                                height: 20
                                width: pinTxt.implicitWidth + 12
                                radius: 5
                                color: colors.successSoft
                                Text {
                                    id: pinTxt
                                    anchors.centerIn: parent
                                    text: qsTr("项目锁定: ") + String(pane.projectResolved[modelData.id] || "")
                                    color: colors.success
                                    font.pixelSize: 11
                                }
                            }
                            Item { Layout.fillWidth: true }
                            Text {
                                text: versionsList.length + qsTr(" 个已发现版本")
                                color: colors.muted
                                font.pixelSize: 11
                            }
                        }

                        Text {
                            visible: versionsList.length === 0
                            text: qsTr("本机暂未检测到该语言版本，可在右上角点击「下载便携运行时」或通过系统包管理器安装。")
                            color: colors.muted
                            font.pixelSize: 12
                        }

                        Repeater {
                            model: versionsList
                            delegate: Rectangle {
                                required property var modelData
                                Layout.fillWidth: true
                                height: 36
                                radius: 8
                                color: colors.cardAlt
                                RowLayout {
                                    anchors.fill: parent
                                    anchors.leftMargin: 10
                                    anchors.rightMargin: 10
                                    spacing: 8
                                    Text {
                                        text: String(modelData.version || "")
                                        color: colors.text
                                        font.pixelSize: 12
                                        font.weight: Font.Medium
                                        Layout.preferredWidth: 90
                                    }
                                    Rectangle {
                                        height: 18
                                        width: srcLbl.implicitWidth + 10
                                        radius: 4
                                        color: colors.card
                                        Text { id: srcLbl; anchors.centerIn: parent; text: String(modelData.source || ""); color: colors.muted; font.pixelSize: 10 }
                                    }
                                    Text {
                                        text: String(modelData.executable || "")
                                        color: colors.muted
                                        font.pixelSize: 11
                                        elide: Text.ElideMiddle
                                        Layout.fillWidth: true
                                    }
                                    Button {
                                        visible: modelData.langId === "php"
                                        text: qsTr("查看 PHP 扩展")
                                        onClicked: {
                                            var r = rootWin.bridge.listPhpExtensions(modelData.executable);
                                            if (r && r.ok) {
                                                pane.phpIniPath = String(r.iniPath || "");
                                                pane.phpExtensions = Helpers.toList(r.extensions);
                                            }
                                        }
                                    }
                                    Button {
                                        text: modelData.isDefault ? qsTr("当前全局默认") : qsTr("设为全局默认")
                                        enabled: !modelData.isDefault
                                        onClicked: rootWin.setGlobalRuntime(modelData.langId, modelData.version)
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // PHP Extensions card (when inspected)
            Rectangle {
                visible: pane.phpExtensions.length > 0
                Layout.fillWidth: true
                implicitHeight: phpCol.implicitHeight + 22
                radius: 12
                color: colors.card
                border.width: 1
                border.color: colors.accent

                ColumnLayout {
                    id: phpCol
                    anchors.fill: parent
                    anchors.margins: 12
                    spacing: 8
                    RowLayout {
                        Layout.fillWidth: true
                        Text {
                            text: qsTr("PHP 扩展管理") + (pane.phpIniPath ? (" · " + pane.phpIniPath) : "")
                            color: colors.text
                            font.pixelSize: 13
                            font.weight: Font.DemiBold
                            Layout.fillWidth: true
                            elide: Text.ElideMiddle
                        }
                        Button { text: qsTr("关闭"); onClicked: pane.phpExtensions = [] }
                    }
                    Flow {
                        Layout.fillWidth: true
                        spacing: 6
                        Repeater {
                            model: pane.phpExtensions
                            delegate: CheckBox {
                                required property var modelData
                                text: String(modelData.name || "")
                                checked: Boolean(modelData.enabled)
                                enabled: pane.phpIniPath.length > 0
                                onToggled: {
                                    var res = rootWin.bridge.togglePhpExtension(pane.phpIniPath, modelData.name, checked);
                                    rootWin.showToast(res && res.ok ? qsTr("已更新 php.ini 扩展配置") : ((res && res.message) || qsTr("修改失败")), !(res && res.ok));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
