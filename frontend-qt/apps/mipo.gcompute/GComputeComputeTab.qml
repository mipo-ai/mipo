import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Dialogs
import "GComputeHelpers.js" as Helpers

ScrollView {
    id: cfgTab
    required property var ctx
    property string pendingNotebookTemplate: "llm"
    property bool showOfflineTools: false
    property var colabEnv: ({})
    property bool _unloading: false

    visible: ctx.activeTab === 3
    Layout.fillWidth: true
    Layout.fillHeight: true
    clip: true
    contentWidth: availableWidth

    function refreshColabEnv() {
        if (cfgTab._unloading || !cfgTab.visible) return;
        if (cfgTab.ctx && cfgTab.ctx.colab) {
            var nextEnv = cfgTab.ctx.colab.environment();
            if (!cfgTab._unloading) colabEnv = nextEnv;
        }
    }

    onVisibleChanged: {
        if (visible && !cfgTab._unloading) Qt.callLater(cfgTab.refreshColabEnv);
    }

    Component.onCompleted: {
        if (visible) Qt.callLater(cfgTab.refreshColabEnv);
    }
    Component.onDestruction: cfgTab._unloading = true

    Connections {
        target: cfgTab.ctx.colab
        enabled: cfgTab.ctx.colab !== null
        function onStateChanged() {
            if (cfgTab.visible && !cfgTab._unloading) Qt.callLater(cfgTab.refreshColabEnv);
        }
    }

    FileDialog {
        id: exportIpynbDialog
        fileMode: FileDialog.SaveFile
        defaultSuffix: "ipynb"
        title: qsTr("导出云端 GPU 算力笔记本 (.ipynb)")
        nameFilters: ["Jupyter Notebook (*.ipynb)"]
        onAccepted: {
            if (typeof appRegistry === "undefined" || !appRegistry.writeTextFile) return;
            var content = Helpers.buildColabNotebookJson(cfgTab.pendingNotebookTemplate);
            var res = appRegistry.writeTextFile(selectedFile.toString(), content);
            cfgTab.ctx.showToast(res && res.ok ? (qsTr("已导出云端算力笔记本：") + res.path) : qsTr("导出失败"), !(res && res.ok));
        }
    }

    Item {
        width: cfgTab.availableWidth
        implicitHeight: cfgCol.implicitHeight + 36

        ColumnLayout {
            id: cfgCol
            width: Math.min(parent.width - 36, 900)
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.top: parent.top; anchors.topMargin: 14
            spacing: 14

            // Card 1: Colab CLI & HuggingFace Token
            Rectangle {
                Layout.fillWidth: true; Layout.preferredHeight: cliCardCol.implicitHeight + 28
                radius: 12; color: cfgTab.ctx.cCard; border.color: cfgTab.ctx.cBorder
                ColumnLayout {
                    id: cliCardCol
                    anchors.fill: parent; anchors.margins: 14; spacing: 10

                    RowLayout {
                        Layout.fillWidth: true; spacing: 8
                        Label { text: qsTr("云端算力 CLI 与模型仓库令牌"); color: cfgTab.ctx.cText; font.pixelSize: 14; font.bold: true; Layout.fillWidth: true }
                        Rectangle {
                            radius: 6
                            Layout.preferredHeight: 24
                            Layout.preferredWidth: cliStatusLbl.implicitWidth + 14
                            color: cfgTab.colabEnv.colabInstalled ? cfgTab.ctx.cSuccessSoft : cfgTab.ctx.cDangerSoft
                            Label {
                                id: cliStatusLbl; anchors.centerIn: parent; font.pixelSize: 11; font.bold: true
                                color: cfgTab.colabEnv.colabInstalled ? cfgTab.ctx.cSuccess : cfgTab.ctx.cDanger
                                text: cfgTab.colabEnv.colabInstalled
                                    ? (qsTr("✓ 算力 CLI v") + String(cfgTab.colabEnv.colabVersion || "ready"))
                                    : qsTr("✕ 未安装算力 CLI")
                            }
                        }
                        GComputeButton {
                            visible: !Boolean(cfgTab.colabEnv.colabInstalled) || Boolean(cfgTab.colabEnv.colabUpdateAvailable)
                            ctx: cfgTab.ctx; compact: true; variant: "primary"
                            enabled: !Boolean(cfgTab.colabEnv.running) && cfgTab.ctx.colab !== null
                            text: Boolean(cfgTab.colabEnv.colabUpdateAvailable)
                                ? (qsTr("⬆ 升级到 v") + String(cfgTab.colabEnv.latestColabVersion || ""))
                                : qsTr("⬇ 一键安装算力 CLI")
                            onClicked: {
                                if (!cfgTab.ctx.colab) return;
                                var r = cfgTab.ctx.colab.installCli();
                                if (!r || !r.ok) cfgTab.ctx.showToast((r && r.error) ? r.error : qsTr("安装失败"), true);
                                else {
                                    cfgTab.ctx.activeTab = 0;
                                    cfgTab.ctx.showToast(qsTr("正在安装/升级云端算力 CLI…"), false);
                                }
                            }
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true; spacing: 8
                        Label { text: qsTr("模型仓库令牌"); color: cfgTab.ctx.cTextSec; font.pixelSize: 12; Layout.preferredWidth: 124 }
                        TextField {
                            Layout.fillWidth: true; implicitHeight: 32; leftPadding: 10; rightPadding: 10
                            echoMode: TextInput.Password; selectByMouse: true
                            placeholderText: qsTr("可选，仅受限开源模型需要")
                            placeholderTextColor: cfgTab.ctx.cMuted
                            color: cfgTab.ctx.cText; font.pixelSize: 12
                            text: cfgTab.ctx.hfToken
                            onTextChanged: cfgTab.ctx.hfToken = text
                            onEditingFinished: cfgTab.ctx.saveConfig()
                            background: Rectangle { radius: 8; color: cfgTab.ctx.cPanelAlt; border.color: activeFocus ? cfgTab.ctx.cAccent : cfgTab.ctx.cBorder }
                        }
                        GComputeButton {
                            ctx: cfgTab.ctx; compact: true
                            text: qsTr("保存")
                            onClicked: {
                                cfgTab.ctx.saveConfig();
                                cfgTab.ctx.showToast(qsTr("已保存模型仓库令牌到本机配置"), false);
                            }
                        }
                    }
                }
            }

            // Card 2: Local Proxy Routing
            Rectangle {
                Layout.fillWidth: true; Layout.preferredHeight: proxyCol.implicitHeight + 28
                radius: 12; color: cfgTab.ctx.cCard; border.color: cfgTab.ctx.cBorder
                ColumnLayout {
                    id: proxyCol
                    anchors.fill: parent; anchors.margins: 14; spacing: 10

                    RowLayout {
                        Layout.fillWidth: true; spacing: 8
                        Label { text: qsTr("网络代理（推荐在需要代理的环境开启）"); color: cfgTab.ctx.cText; font.pixelSize: 14; font.bold: true; Layout.fillWidth: true }
                        GComputeButton {
                            ctx: cfgTab.ctx; compact: true
                            activeState: cfgTab.ctx.useProxy
                            text: cfgTab.ctx.useProxy ? qsTr("代理已开启") : qsTr("直连")
                            onClicked: { cfgTab.ctx.useProxy = !cfgTab.ctx.useProxy; cfgTab.ctx.saveConfig(); }
                        }
                        GComputeButton { ctx: cfgTab.ctx; compact: true; variant: "primary"; text: qsTr("探测本机代理"); onClicked: cfgTab.ctx.detectLocalProxy(false) }
                    }

                    RowLayout {
                        Layout.fillWidth: true; spacing: 8
                        Label { text: qsTr("代理地址"); color: cfgTab.ctx.cTextSec; font.pixelSize: 12 }
                        TextField {
                            Layout.preferredWidth: 140; implicitHeight: 32; leftPadding: 10; rightPadding: 10
                            color: cfgTab.ctx.cText; font.pixelSize: 12
                            text: cfgTab.ctx.proxyHost
                            onEditingFinished: { cfgTab.ctx.proxyHost = text.trim() || "127.0.0.1"; cfgTab.ctx.saveConfig(); }
                            background: Rectangle { radius: 8; color: cfgTab.ctx.cPanelAlt; border.color: activeFocus ? cfgTab.ctx.cAccent : cfgTab.ctx.cBorder }
                        }
                        Label { text: ":"; color: cfgTab.ctx.cMuted; font.bold: true }
                        TextField {
                            Layout.preferredWidth: 82; implicitHeight: 32; leftPadding: 10; rightPadding: 10
                            color: cfgTab.ctx.cText; font.pixelSize: 12
                            text: String(cfgTab.ctx.proxyPort)
                            onEditingFinished: { var n = parseInt(text, 10); if (!isNaN(n) && n > 0 && n <= 65535) cfgTab.ctx.proxyPort = n; cfgTab.ctx.saveConfig(); }
                            background: Rectangle { radius: 8; color: cfgTab.ctx.cPanelAlt; border.color: activeFocus ? cfgTab.ctx.cAccent : cfgTab.ctx.cBorder }
                        }
                        Label { Layout.fillWidth: true; elide: Text.ElideRight; color: cfgTab.ctx.cMuted; font.pixelSize: 11; text: cfgTab.ctx.proxyStatusText }
                    }

                    Flow {
                        visible: cfgTab.ctx.detectedProxies.length > 0
                        Layout.fillWidth: true; spacing: 6
                        Repeater {
                            model: cfgTab.ctx.detectedProxies
                            delegate: GComputeButton {
                                required property var modelData
                                ctx: cfgTab.ctx; compact: true
                                activeState: Number(modelData.port) === Number(cfgTab.ctx.proxyPort) && cfgTab.ctx.useProxy
                                text: (modelData.label || qsTr("代理")) + " :" + modelData.port
                                onClicked: {
                                    cfgTab.ctx.proxyHost = String(modelData.host || "127.0.0.1");
                                    cfgTab.ctx.proxyPort = Number(modelData.port || 7897);
                                    cfgTab.ctx.useProxy = true;
                                    cfgTab.ctx.saveConfig();
                                }
                            }
                        }
                    }
                }
            }

            // Card 3: Google AI Studio / Vertex AI Provider
            Rectangle {
                Layout.fillWidth: true; Layout.preferredHeight: provCol.implicitHeight + 28
                radius: 12; color: cfgTab.ctx.cCard; border.color: cfgTab.ctx.cBorder
                ColumnLayout {
                    id: provCol
                    anchors.fill: parent; anchors.margins: 14; spacing: 10

                    RowLayout {
                        Layout.fillWidth: true
                        ColumnLayout {
                            Layout.fillWidth: true; spacing: 2
                            Label { text: qsTr("云端 API 凭据配置"); color: cfgTab.ctx.cText; font.pixelSize: 14; font.bold: true }
                            Label { text: qsTr("仅「☁️ 云端 API」模式需要；云端 GPU 直连模式免 API Key"); color: cfgTab.ctx.cMuted; font.pixelSize: 11 }
                        }
                        GComputeButton { ctx: cfgTab.ctx; compact: true; text: qsTr("API Key 直连模式"); activeState: cfgTab.ctx.provider === "aistudio"; onClicked: { cfgTab.ctx.provider = "aistudio"; cfgTab.ctx.saveConfig(); } }
                        GComputeButton { ctx: cfgTab.ctx; compact: true; text: qsTr("企业云项目凭据"); activeState: cfgTab.ctx.provider === "vertex"; onClicked: { cfgTab.ctx.provider = "vertex"; cfgTab.ctx.saveConfig(); } }
                    }

                    RowLayout {
                        visible: cfgTab.ctx.provider === "aistudio"
                        Layout.fillWidth: true; spacing: 8
                        Label { text: qsTr("云端 API Key"); color: cfgTab.ctx.cTextSec; font.pixelSize: 12; Layout.preferredWidth: 124 }
                        TextField {
                            Layout.fillWidth: true; implicitHeight: 34; leftPadding: 10; rightPadding: 10
                            echoMode: TextInput.Password; selectByMouse: true
                            placeholderText: qsTr("输入云端算力 API Key")
                            placeholderTextColor: cfgTab.ctx.cMuted
                            color: cfgTab.ctx.cText; font.pixelSize: 12
                            text: cfgTab.ctx.apiKey
                            onTextChanged: cfgTab.ctx.apiKey = text
                            onEditingFinished: cfgTab.ctx.saveConfig()
                            background: Rectangle { radius: 8; color: cfgTab.ctx.cPanelAlt; border.color: activeFocus ? cfgTab.ctx.cAccent : cfgTab.ctx.cBorder }
                        }
                        GComputeButton { ctx: cfgTab.ctx; text: qsTr("测试连通性"); variant: "primary"; onClicked: cfgTab.ctx.testConnection() }
                    }

                    ColumnLayout {
                        visible: cfgTab.ctx.provider === "vertex"
                        Layout.fillWidth: true; spacing: 8
                        RowLayout {
                            Layout.fillWidth: true; spacing: 8
                            Label { text: qsTr("云项目 ID"); color: cfgTab.ctx.cTextSec; font.pixelSize: 12; Layout.preferredWidth: 110 }
                            TextField {
                                Layout.fillWidth: true; implicitHeight: 32; leftPadding: 10; rightPadding: 10
                                placeholderText: "my-cloud-project-id"
                                placeholderTextColor: cfgTab.ctx.cMuted; color: cfgTab.ctx.cText; font.pixelSize: 12
                                text: cfgTab.ctx.vertexProjectId
                                onTextChanged: cfgTab.ctx.vertexProjectId = text
                                onEditingFinished: cfgTab.ctx.saveConfig()
                                background: Rectangle { radius: 8; color: cfgTab.ctx.cPanelAlt; border.color: activeFocus ? cfgTab.ctx.cAccent : cfgTab.ctx.cBorder }
                            }
                            Label { text: qsTr("区域"); color: cfgTab.ctx.cTextSec; font.pixelSize: 12 }
                            GComputeComboBox {
                                id: vertexRegionCombo
                                ctx: cfgTab.ctx
                                Layout.preferredWidth: 150; implicitHeight: 32
                                model: Helpers.VERTEX_REGIONS
                                currentIndex: Math.max(0, Helpers.VERTEX_REGIONS.indexOf(cfgTab.ctx.vertexRegion))
                                onActivated: { cfgTab.ctx.vertexRegion = currentText; cfgTab.ctx.saveConfig(); }
                            }
                        }
                        RowLayout {
                            Layout.fillWidth: true; spacing: 8
                            Label { text: "Access Token"; color: cfgTab.ctx.cTextSec; font.pixelSize: 12; Layout.preferredWidth: 110 }
                            TextField {
                                Layout.fillWidth: true; implicitHeight: 32; leftPadding: 10; rightPadding: 10
                                echoMode: TextInput.Password; selectByMouse: true
                                placeholderText: qsTr("输入访问令牌，或点击右侧从本机 CLI 自动获取")
                                placeholderTextColor: cfgTab.ctx.cMuted; color: cfgTab.ctx.cText; font.pixelSize: 12
                                text: cfgTab.ctx.vertexAccessToken
                                onTextChanged: cfgTab.ctx.vertexAccessToken = text
                                onEditingFinished: cfgTab.ctx.saveConfig()
                                background: Rectangle { radius: 8; color: cfgTab.ctx.cPanelAlt; border.color: activeFocus ? cfgTab.ctx.cAccent : cfgTab.ctx.cBorder }
                            }
                            GComputeButton { ctx: cfgTab.ctx; compact: true; text: qsTr("从本机 CLI 获取"); onClicked: cfgTab.ctx.fetchGcloudAccessToken() }
                            GComputeButton { ctx: cfgTab.ctx; compact: true; variant: "primary"; text: qsTr("测试"); onClicked: cfgTab.ctx.testConnection() }
                        }
                    }
                }
            }

            // Card 4: Collapsible Offline Notebook Templates & External Portals (Collapsed by default)
            Rectangle {
                Layout.fillWidth: true; Layout.preferredHeight: hubCol.implicitHeight + 24
                radius: 12; color: cfgTab.ctx.cCard; border.color: cfgTab.ctx.cBorder
                ColumnLayout {
                    id: hubCol
                    anchors.fill: parent; anchors.margins: 12; spacing: 10

                    RowLayout {
                        Layout.fillWidth: true
                        Label {
                            text: (cfgTab.showOfflineTools ? "▾ " : "▸ ") + qsTr("离线 Notebook 模板与外部云算力入口")
                            color: cfgTab.ctx.cText; font.pixelSize: 13; font.bold: true; Layout.fillWidth: true
                            MouseArea {
                                anchors.fill: parent
                                cursorShape: Qt.PointingHandCursor
                                onClicked: cfgTab.showOfflineTools = !cfgTab.showOfflineTools
                            }
                        }
                        GComputeButton {
                            ctx: cfgTab.ctx; compact: true; variant: "ghost"
                            text: cfgTab.showOfflineTools ? qsTr("收起") : qsTr("展开")
                            onClicked: cfgTab.showOfflineTools = !cfgTab.showOfflineTools
                        }
                    }

                    ColumnLayout {
                        visible: cfgTab.showOfflineTools
                        Layout.fillWidth: true; spacing: 10

                        Flow {
                            Layout.fillWidth: true; spacing: 8
                            GComputeButton { ctx: cfgTab.ctx; compact: true; variant: "primary"; text: qsTr("导出大模型 GPU Notebook (.ipynb)"); onClicked: { cfgTab.pendingNotebookTemplate = "llm"; exportIpynbDialog.open(); } }
                            GComputeButton { ctx: cfgTab.ctx; compact: true; text: qsTr("导出开源视频生成 Notebook"); onClicked: { cfgTab.pendingNotebookTemplate = "video"; exportIpynbDialog.open(); } }
                            GComputeButton { ctx: cfgTab.ctx; compact: true; text: qsTr("导出云端视频 API 脚本 Notebook"); onClicked: { cfgTab.pendingNotebookTemplate = "veo"; exportIpynbDialog.open(); } }
                        }

                        GridLayout {
                            Layout.fillWidth: true
                            columns: cfgCol.width < 720 ? 1 : 3
                            columnSpacing: 10; rowSpacing: 10
                            Repeater {
                                model: Helpers.computePortals(typeof localeManager !== "undefined" ? localeManager.language : "")
                                delegate: Rectangle {
                                    required property var modelData
                                    Layout.fillWidth: true; Layout.preferredHeight: 112; radius: 10
                                    color: cfgTab.ctx.cPanelAlt; border.color: cfgTab.ctx.cBorder
                                    ColumnLayout {
                                        anchors.fill: parent; anchors.margins: 10; spacing: 5
                                        RowLayout {
                                            Layout.fillWidth: true
                                            Label { text: modelData.title; color: cfgTab.ctx.cText; font.pixelSize: 13; font.bold: true; Layout.fillWidth: true; elide: Text.ElideRight }
                                            GComputeButton { ctx: cfgTab.ctx; compact: true; text: qsTr("打开 ↗"); onClicked: Qt.openUrlExternally(modelData.url) }
                                        }
                                        Label { text: modelData.badge; color: cfgTab.ctx.cAccent; font.pixelSize: 11; font.bold: true }
                                        Label { text: modelData.desc; color: cfgTab.ctx.cMuted; font.pixelSize: 11; wrapMode: Text.WordWrap; Layout.fillWidth: true; maximumLineCount: 2; elide: Text.ElideRight }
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
