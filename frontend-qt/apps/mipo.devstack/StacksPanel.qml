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

    property bool showEditor: false
    property string draftName: ""
    property string draftProjectDir: ""
    property string draftPhpVer: ""
    property string draftNodeVer: ""
    property var draftServices: ({ mysql: true, redis: true, nginx: true })
    property bool draftEnableDns: false
    property bool draftSyncHosts: true

    FolderDialog {
        id: dirPicker
        onAccepted: {
            var p = String(selectedFolder || "");
            if (p.indexOf("file://") === 0) p = p.slice(7);
            pane.draftProjectDir = p;
        }
    }

    RowLayout {
        Layout.fillWidth: true
        spacing: 10
        ColumnLayout {
            Layout.fillWidth: true
            spacing: 2
            Text { text: qsTr("项目启动栈（Startup Groups）"); color: colors.text; font.pixelSize: 16; font.weight: Font.Bold }
            Text { text: qsTr("绑定项目目录、运行时版本与整组依赖服务，按数据库 -> 缓存 -> PHP -> Web 顺序一键启停"); color: colors.muted; font.pixelSize: 12 }
        }
        Button {
            text: pane.showEditor ? qsTr("收起表单") : qsTr("+ 新建项目栈")
            onClicked: pane.showEditor = !pane.showEditor
        }
    }

    // Create Stack Editor Card
    Rectangle {
        visible: pane.showEditor
        Layout.fillWidth: true
        implicitHeight: editorCol.implicitHeight + 24
        radius: 12
        color: colors.card
        border.width: 1
        border.color: colors.accent

        ColumnLayout {
            id: editorCol
            anchors.fill: parent
            anchors.margins: 12
            spacing: 10

            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                TextField {
                    Layout.fillWidth: true
                    placeholderText: qsTr("启动栈名称（如：Laravel 电商后台）")
                    text: pane.draftName
                    onTextChanged: pane.draftName = text
                }
                TextField {
                    Layout.fillWidth: true
                    placeholderText: qsTr("项目目录路径")
                    text: pane.draftProjectDir
                    onTextChanged: pane.draftProjectDir = text
                }
                Button { text: qsTr("浏览目录"); onClicked: dirPicker.open() }
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                TextField {
                    Layout.preferredWidth: 160
                    placeholderText: qsTr("锁定 PHP 版本（如 8.3）")
                    text: pane.draftPhpVer
                    onTextChanged: pane.draftPhpVer = text
                }
                TextField {
                    Layout.preferredWidth: 160
                    placeholderText: qsTr("锁定 Node 版本（如 22）")
                    text: pane.draftNodeVer
                    onTextChanged: pane.draftNodeVer = text
                }
                CheckBox {
                    text: qsTr("联动启动本地 DNS")
                    checked: pane.draftEnableDns
                    onToggled: pane.draftEnableDns = checked
                }
                CheckBox {
                    text: qsTr("同步 Hosts")
                    checked: pane.draftSyncHosts
                    onToggled: pane.draftSyncHosts = checked
                }
            }

            Flow {
                Layout.fillWidth: true
                spacing: 8
                Repeater {
                    model: ["nginx", "caddy", "mysql", "mariadb", "postgresql", "redis", "mailpit", "ollama"]
                    delegate: CheckBox {
                        required property string modelData
                        text: modelData
                        checked: Boolean(pane.draftServices[modelData])
                        onToggled: {
                            var copy = Object.assign({}, pane.draftServices);
                            copy[modelData] = checked;
                            pane.draftServices = copy;
                        }
                    }
                }
            }

            RowLayout {
                Layout.fillWidth: true
                Item { Layout.fillWidth: true }
                Button {
                    text: qsTr("保存启动栈")
                    onClicked: {
                        var svcs = [];
                        for (var k in pane.draftServices) {
                            if (pane.draftServices[k]) svcs.push({ serviceId: k, version: "" });
                        }
                        var rt = {};
                        if (pane.draftPhpVer.trim()) rt.php = pane.draftPhpVer.trim();
                        if (pane.draftNodeVer.trim()) rt.node = pane.draftNodeVer.trim();
                        rootWin.saveStack({
                            id: "",
                            name: pane.draftName.trim() || qsTr("未命名项目栈"),
                            projectDir: pane.draftProjectDir.trim(),
                            description: "",
                            runtimes: rt,
                            services: svcs,
                            siteIds: [],
                            enableDns: pane.draftEnableDns,
                            syncHosts: pane.draftSyncHosts
                        });
                        pane.showEditor = false;
                        pane.draftName = "";
                    }
                }
            }
        }
    }

    ScrollView {
        id: stacksScroll
        Layout.fillWidth: true
        Layout.fillHeight: true
        contentWidth: availableWidth
        clip: true

        ColumnLayout {
            width: stacksScroll.availableWidth
            spacing: 10

            Rectangle {
                visible: rootWin.stacks.length === 0
                Layout.fillWidth: true
                height: 120
                radius: 12
                color: colors.card
                border.width: 1
                border.color: colors.border
                Text {
                    anchors.centerIn: parent
                    text: qsTr("暂无项目启动栈，点击右上角「+ 新建项目栈」即可将 Web / DB / 缓存 / 语言版本一键编排。")
                    color: colors.muted
                    font.pixelSize: 13
                }
            }

            Repeater {
                model: rootWin.stacks
                delegate: Rectangle {
                    required property var modelData
                    readonly property bool running: Helpers.isStackRunning(modelData, rootWin.services)
                    Layout.fillWidth: true
                    implicitHeight: cardCol.implicitHeight + 24
                    radius: 12
                    color: colors.card
                    border.width: 1
                    border.color: running ? colors.success : colors.border

                    ColumnLayout {
                        id: cardCol
                        anchors.fill: parent
                        anchors.margins: 12
                        spacing: 8

                        RowLayout {
                            Layout.fillWidth: true
                            Text {
                                text: String(modelData.name || qsTr("项目栈"))
                                color: colors.text
                                font.pixelSize: 15
                                font.weight: Font.DemiBold
                                Layout.fillWidth: true
                            }
                            Button {
                                text: running ? qsTr("停止整栈") : qsTr("一键启动整栈")
                                onClicked: running ? rootWin.stopStack(modelData.id) : rootWin.startStack(modelData.id)
                            }
                            Button {
                                text: qsTr("删除")
                                onClicked: rootWin.deleteStack(modelData.id)
                            }
                        }

                        Text {
                            visible: String(modelData.projectDir || "").length > 0
                            text: qsTr("项目目录：") + String(modelData.projectDir || "")
                            color: colors.muted
                            font.pixelSize: 12
                            elide: Text.ElideMiddle
                            Layout.fillWidth: true
                        }

                        Flow {
                            Layout.fillWidth: true
                            spacing: 6
                            Repeater {
                                model: Helpers.toList(modelData.services)
                                delegate: Rectangle {
                                    required property var modelData
                                    height: 24
                                    width: svcChip.implicitWidth + 16
                                    radius: 6
                                    color: colors.accentSoft
                                    Text {
                                        id: svcChip
                                        anchors.centerIn: parent
                                        text: String(modelData.serviceId || "")
                                        color: colors.accent
                                        font.pixelSize: 11
                                        font.weight: Font.Medium
                                    }
                                }
                            }
                        }

                        // Cross-app non-duplicate links
                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 8
                            Button { text: qsTr("在 MIPO 终端打开"); onClicked: rootWin.openMipoSubApp("mipo.netcatty") }
                            Button { text: qsTr("在 openIDE 打开"); onClicked: rootWin.openMipoSubApp("mipo.openide") }
                            Button { text: qsTr("在 MIPO 浏览器打开"); onClicked: rootWin.openMipoSubApp("mipo.browser") }
                        }
                    }
                }
            }
        }
    }
}
