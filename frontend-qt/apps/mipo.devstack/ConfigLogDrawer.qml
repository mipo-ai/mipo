import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Rectangle {
    id: drawer
    required property var rootWin
    required property var colors

    visible: rootWin.drawerOpen
    width: 460
    color: colors.sidebar
    border.width: 1
    border.color: colors.border

    property int modeTab: 0 // 0: Configs, 1: Logs
    property string activeConfigPath: ""
    property string configText: ""
    property string activeLogPath: ""
    property string logFilter: ""
    property var logLines: []

    function loadConfig(relPath) {
        activeConfigPath = relPath;
        modeTab = 0;
        var res = rootWin.bridge.readConfigFile(relPath);
        if (res && res.ok) configText = String(res.content || "");
        else rootWin.showToast((res && res.message) || qsTr("读取配置文件失败"), true);
    }

    function loadLog(relPath) {
        activeLogPath = relPath;
        modeTab = 1;
        var res = rootWin.bridge.tailLogFile(relPath, 300, logFilter);
        if (res && res.ok) logLines = res.lines || [];
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 12
        spacing: 10

        RowLayout {
            Layout.fillWidth: true
            Text { text: qsTr("配置文件与实时日志中心"); color: colors.text; font.pixelSize: 15; font.weight: Font.Bold; Layout.fillWidth: true }
            Button { text: qsTr("关闭"); onClicked: rootWin.drawerOpen = false }
        }

        RowLayout {
            spacing: 8
            Button { text: qsTr("配置文件"); onClicked: drawer.modeTab = 0 }
            Button { text: qsTr("运行日志"); onClicked: drawer.modeTab = 1 }
        }

        // Config editor
        ColumnLayout {
            visible: drawer.modeTab === 0
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 8

            ComboBox {
                Layout.fillWidth: true
                model: rootWin.configFiles.map(function(f) { return f.path; })
                onActivated: drawer.loadConfig(currentText)
            }

            ScrollView {
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                TextArea {
                    text: drawer.configText
                    onTextChanged: drawer.configText = text
                    font.family: Qt.platform.os === "osx" ? "Menlo" : (Qt.platform.os === "windows" ? "Consolas" : "monospace")
                    font.pixelSize: 12
                    color: colors.text
                    background: Rectangle { color: colors.card; radius: 8; border.width: 1; border.color: colors.border }
                }
            }

            RowLayout {
                Layout.fillWidth: true
                Button {
                    text: qsTr("还原备份/默认")
                    enabled: drawer.activeConfigPath.length > 0
                    onClicked: {
                        var res = rootWin.bridge.resetConfigFile(drawer.activeConfigPath);
                        if (res && res.ok) {
                            drawer.configText = String(res.content || "");
                            rootWin.showToast(qsTr("已还原配置备份"), false);
                        } else {
                            rootWin.showToast((res && res.message) || qsTr("无可用备份"), true);
                        }
                    }
                }
                Item { Layout.fillWidth: true }
                Button {
                    text: qsTr("保存配置（自动 .bak）")
                    enabled: drawer.activeConfigPath.length > 0
                    onClicked: {
                        var res = rootWin.bridge.writeConfigFile(drawer.activeConfigPath, drawer.configText);
                        rootWin.showToast(res && res.ok ? qsTr("配置已保存，请重载对应服务使其生效") : ((res && res.message) || qsTr("保存失败")), !(res && res.ok));
                    }
                }
            }
        }

        // Log viewer
        ColumnLayout {
            visible: drawer.modeTab === 1
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 8

            ComboBox {
                Layout.fillWidth: true
                model: rootWin.logFiles.map(function(f) { return f.path; })
                onActivated: drawer.loadLog(currentText)
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 6
                TextField {
                    Layout.fillWidth: true
                    placeholderText: qsTr("按关键词过滤日志...")
                    text: drawer.logFilter
                    onTextChanged: drawer.logFilter = text
                }
                Button { text: qsTr("刷新"); onClicked: if (drawer.activeLogPath) drawer.loadLog(drawer.activeLogPath) }
                Button {
                    text: qsTr("清空")
                    onClicked: if (drawer.activeLogPath) { rootWin.bridge.clearLogFile(drawer.activeLogPath); drawer.loadLog(drawer.activeLogPath); }
                }
            }

            ScrollView {
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                TextArea {
                    readOnly: true
                    text: (drawer.logLines || []).join("\n")
                    font.family: Qt.platform.os === "osx" ? "Menlo" : (Qt.platform.os === "windows" ? "Consolas" : "monospace")
                    font.pixelSize: 11
                    color: colors.text
                    background: Rectangle { color: colors.card; radius: 8; border.width: 1; border.color: colors.border }
                }
            }
        }
    }
}
