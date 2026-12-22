import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Dialogs 6.8
import QtQuick.Layouts 6.8
import "DevStackHelpers.js" as Helpers

ColumnLayout {
    id: pane
    required property var rootWin
    required property var colors
    spacing: 12

    property string categoryFilter: "all"
    property string searchQuery: ""
    property bool showHidden: false
    property string ollamaPullInput: ""

    FolderDialog {
        id: customBinFolderDialog
        title: qsTr("添加自定义服务/运行时二进制目录")
        onAccepted: {
            var raw = String(selectedFolder || "").replace(/^file:\/\//, "");
            if (Qt.platform.os === "windows" && /^\/[A-Za-z]:/.test(raw)) raw = raw.substring(1);
            rootWin.addCustomPath(decodeURIComponent(raw));
        }
    }

    RowLayout {
        Layout.fillWidth: true
        spacing: 8
        Text { text: qsTr("原生本地服务编排（15 类服务按需显隐）"); color: colors.text; font.pixelSize: 16; font.weight: Font.Bold; Layout.fillWidth: true }
        TextField {
            Layout.preferredWidth: 200
            placeholderText: qsTr("搜索服务名...")
            text: pane.searchQuery
            onTextChanged: pane.searchQuery = text
        }
        CheckBox {
            text: qsTr("显示已隐藏模块")
            checked: pane.showHidden
            onToggled: pane.showHidden = checked
        }
        Button {
            text: qsTr("+ 自定义路径")
            onClicked: customBinFolderDialog.open()
        }
        Button {
            text: qsTr("安装服务 / 版本")
            onClicked: rootWin.installDialogOpen = true
        }
    }

    // Category filter pills
    Flow {
        Layout.fillWidth: true
        spacing: 8
        Repeater {
            model: [
                { key: "all", label: qsTr("全部") },
                { key: "web", label: qsTr("Web 服务") },
                { key: "database", label: qsTr("数据库") },
                { key: "cache_mail", label: qsTr("缓存 / 队列 / 邮件") },
                { key: "ai_local", label: qsTr("本机大模型") }
            ]
            delegate: Rectangle {
                required property var modelData
                readonly property bool sel: pane.categoryFilter === modelData.key
                height: 30
                width: catTxt.implicitWidth + 22
                radius: 15
                color: sel ? colors.accent : colors.card
                border.width: 1
                border.color: sel ? colors.accent : colors.border
                Text {
                    id: catTxt
                    anchors.centerIn: parent
                    text: modelData.label
                    color: sel ? "#FFFFFF" : colors.text
                    font.pixelSize: 12
                }
                MouseArea {
                    anchors.fill: parent
                    cursorShape: Qt.PointingHandCursor
                    onClicked: pane.categoryFilter = modelData.key
                }
            }
        }
    }

    ScrollView {
        id: servicesScroll
        Layout.fillWidth: true
        Layout.fillHeight: true
        contentWidth: availableWidth
        clip: true

        ColumnLayout {
            width: servicesScroll.availableWidth
            spacing: 10

            Repeater {
                model: Helpers.filterServicesByCategory(rootWin.services, pane.categoryFilter, pane.searchQuery, pane.showHidden)
                delegate: Rectangle {
                    required property var modelData
                    readonly property var discoveredVersions: Helpers.toList(modelData.versions)
                    property string pickedVersion: String(modelData.activeVersion || "")
                    property string draftPort: modelData.port > 0 ? String(modelData.port) : ""
                    Layout.fillWidth: true
                    implicitHeight: svcCardCol.implicitHeight + 24
                    radius: 12
                    color: colors.card
                    border.width: 1
                    border.color: modelData.running ? colors.success : colors.border

                    ColumnLayout {
                        id: svcCardCol
                        anchors.fill: parent
                        anchors.margins: 12
                        spacing: 8

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 10

                            Rectangle {
                                width: 38
                                height: 38
                                radius: 10
                                color: modelData.running ? colors.successSoft : colors.cardAlt
                                Text {
                                    anchors.centerIn: parent
                                    text: Helpers.serviceBadgeText(modelData.id)
                                    color: modelData.running ? colors.success : colors.muted
                                    font.pixelSize: 11
                                    font.weight: Font.Bold
                                }
                            }

                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 2
                                RowLayout {
                                    spacing: 8
                                    Text { text: String(modelData.name || modelData.id); color: colors.text; font.pixelSize: 14; font.weight: Font.DemiBold }
                                    Rectangle {
                                        height: 20
                                        width: stLabel.implicitWidth + 12
                                        radius: 5
                                        color: modelData.running ? colors.successSoft : (modelData.installed ? colors.accentSoft : colors.warningSoft)
                                        Text {
                                            id: stLabel
                                            anchors.centerIn: parent
                                            text: modelData.running ? qsTr("运行中") : (modelData.installed ? qsTr("已就绪") : qsTr("未安装"))
                                            color: modelData.running ? colors.success : (modelData.installed ? colors.accent : colors.warning)
                                            font.pixelSize: 11
                                        }
                                    }
                                    Text {
                                        visible: modelData.running && Number(modelData.pid || 0) > 0
                                        text: "PID " + modelData.pid + " · " + Number(modelData.rssMb || 0).toFixed(1) + " MB"
                                        color: colors.muted
                                        font.pixelSize: 11
                                    }
                                }
                                Text {
                                    text: qsTr("端口: ") + String(modelData.port || "-")
                                        + (modelData.sslPort > 0 ? (" / " + modelData.sslPort) : "")
                                        + (modelData.binaryPath ? ("  ·  " + String(modelData.binaryPath)) : qsTr("  ·  可通过「安装/下载版本」获取或在「语言运行时」添加路径"))
                                    color: colors.muted
                                    font.pixelSize: 11
                                    elide: Text.ElideMiddle
                                    Layout.fillWidth: true
                                }
                            }

                            ComboBox {
                                visible: discoveredVersions.length > 1
                                Layout.preferredWidth: 108
                                model: discoveredVersions
                                textRole: "version"
                                valueRole: "version"
                                onActivated: pickedVersion = String(currentValue || "")
                            }

                            RowLayout {
                                visible: Number(modelData.port || 0) > 0
                                spacing: 4
                                TextField {
                                    Layout.preferredWidth: 70
                                    text: draftPort
                                    onTextChanged: draftPort = text
                                    onAccepted: rootWin.updateServicePort(modelData.id, Number(draftPort || 0))
                                }
                                Button {
                                    text: qsTr("改端口")
                                    enabled: Number(draftPort || 0) > 0 && Number(draftPort || 0) !== Number(modelData.port || 0)
                                    onClicked: rootWin.updateServicePort(modelData.id, Number(draftPort || 0))
                                }
                            }

                            Button {
                                visible: (modelData.id === "mailpit" || modelData.id === "rabbitmq") && modelData.running
                                text: qsTr("打开控制台")
                                onClicked: rootWin.openSiteUrl("http://127.0.0.1:" + (modelData.sslPort || (modelData.id === "rabbitmq" ? 15672 : 8025)))
                            }
                            Button {
                                visible: modelData.running && (modelData.id === "nginx" || modelData.id === "caddy")
                                text: qsTr("热重载")
                                onClicked: rootWin.reloadService(modelData.id)
                            }
                            Button {
                                text: qsTr("配置与日志")
                                onClicked: {
                                    if (modelData.confPath) rootWin.openConfigFile(modelData.confPath);
                                    else if (modelData.logPath) rootWin.openLogFile(modelData.logPath);
                                    rootWin.drawerOpen = true;
                                }
                            }
                            Button {
                                text: modelData.running ? qsTr("停止") : qsTr("启动")
                                enabled: modelData.installed
                                onClicked: modelData.running ? rootWin.stopService(modelData.id) : rootWin.startService(modelData.id, pickedVersion || modelData.activeVersion)
                            }
                            Button {
                                visible: modelData.running
                                text: qsTr("重启")
                                onClicked: rootWin.restartService(modelData.id, pickedVersion || modelData.activeVersion)
                            }
                        }

                        // Dedicated Local Ollama Model Bar + 1-click Sync to MIPO `agents.models`
                        Rectangle {
                            visible: modelData.id === "ollama"
                            Layout.fillWidth: true
                            implicitHeight: olCol.implicitHeight + 16
                            radius: 8
                            color: colors.cardAlt
                            border.width: 1
                            border.color: colors.border

                            ColumnLayout {
                                id: olCol
                                anchors.fill: parent
                                anchors.margins: 8
                                spacing: 8

                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: 8
                                    Text {
                                        text: qsTr("本机 Ollama 模型管理（") + rootWin.ollamaModels.length + qsTr(" 个模型）")
                                        color: colors.text
                                        font.pixelSize: 12
                                        font.weight: Font.Medium
                                        Layout.fillWidth: true
                                    }
                                    TextField {
                                        Layout.preferredWidth: 180
                                        placeholderText: qsTr("如 qwen2.5:7b")
                                        text: pane.ollamaPullInput
                                        onTextChanged: pane.ollamaPullInput = text
                                    }
                                    Button {
                                        text: qsTr("拉取模型")
                                        enabled: modelData.installed && pane.ollamaPullInput.trim().length > 0
                                        onClicked: {
                                            rootWin.pullOllamaModel(pane.ollamaPullInput.trim());
                                            pane.ollamaPullInput = "";
                                        }
                                    }
                                    Button {
                                        text: qsTr("刷新模型")
                                        onClicked: rootWin.refreshOllamaModels()
                                    }
                                    Button {
                                        text: qsTr("同步到 MIPO 模型与提供商")
                                        onClicked: rootWin.syncOllamaModelsToMipo()
                                    }
                                }

                                Flow {
                                    Layout.fillWidth: true
                                    spacing: 6
                                    visible: rootWin.ollamaModels.length > 0
                                    Repeater {
                                        model: rootWin.ollamaModels
                                        delegate: Rectangle {
                                            required property var modelData
                                            height: 26
                                            width: omRow.implicitWidth + 14
                                            radius: 6
                                            color: colors.card
                                            border.width: 1
                                            border.color: colors.border
                                            RowLayout {
                                                id: omRow
                                                anchors.centerIn: parent
                                                spacing: 6
                                                Text { text: String(modelData.name || ""); color: colors.text; font.pixelSize: 11 }
                                                Text {
                                                    text: Helpers.formatBytes(modelData.sizeBytes)
                                                    color: colors.muted
                                                    font.pixelSize: 10
                                                }
                                                Text {
                                                    text: "×"
                                                    color: colors.danger
                                                    font.pixelSize: 12
                                                    font.weight: Font.Bold
                                                    MouseArea {
                                                        anchors.fill: parent
                                                        cursorShape: Qt.PointingHandCursor
                                                        onClicked: rootWin.removeOllamaModel(String(modelData.name || ""))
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
    }
}
