import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "GComputeHelpers.js" as Helpers

SplitView {
    id: apiPane
    required property var ctx
    required property var colabTab

    Layout.fillWidth: true
    Layout.fillHeight: true
    orientation: Qt.Horizontal

    property bool bindLan: false
    property int listenPort: 8787
    property int modelIdx: 1 // default Qwen2.5-7B-Instruct
    property string customModelId: ""
    property int quantIdx: 0
    property bool trustRemoteCode: false
    property bool showKeyAdvanced: false

    // New key creation fields
    property string newKeyLabel: ""
    property int newKeyRpm: 20
    property int newKeyDaily: 200
    property int newKeyExpireIdx: 0 // 0=永久, 1=24h, 2=7d, 3=30d
    property bool newKeyAllowChat: true
    property bool newKeyAllowMedia: true

    readonly property var gw: colabTab.gatewayInfo || ({})
    readonly property bool gwRunning: Boolean(gw.running)
    readonly property var apiKeysList: gw.apiKeys || []
    readonly property var logsList: gw.requestLogs || []

    Component.onCompleted: {
        if (gw && gw.trustRemoteCode !== undefined) {
            trustRemoteCode = Boolean(gw.trustRemoteCode);
        }
    }

    function activeBaseUrl() {
        if (gw.publicBaseUrl && String(gw.publicBaseUrl).length > 0) return String(gw.publicBaseUrl);
        if (gw.lanBaseUrls && gw.lanBaseUrls.length > 0) return String(gw.lanBaseUrls[0]);
        return String(gw.localBaseUrl || ("http://127.0.0.1:" + listenPort + "/v1"));
    }

    function firstActiveKey() {
        for (var i = 0; i < apiKeysList.length; i++) {
            var k = apiKeysList[i];
            if (k && k.enabled && !k.expired && k.key) return String(k.key);
        }
        return "mipo-sk-YOUR_API_KEY";
    }

    function activeModelId() {
        var c = customModelId.trim();
        if (c.length > 0) return c;
        var p = Helpers.COLAB_LLM_PRESETS[modelIdx] || Helpers.COLAB_LLM_PRESETS[0];
        return p.id;
    }

    function activeQuantId() {
        var q = Helpers.COLAB_QUANT_MODES[quantIdx] || Helpers.COLAB_QUANT_MODES[0];
        return q.id;
    }

    function expireHoursForIndex(idx) {
        if (idx === 1) return 24;
        if (idx === 2) return 24 * 7;
        if (idx === 3) return 24 * 30;
        return 0;
    }

    function toggleGateway() {
        if (!ctx.colab) return;
        if (gwRunning) {
            ctx.colab.stopApiGateway();
            ctx.showToast(qsTr("已停止云端算力 API 共享网关"), false);
            return;
        }
        if (!colabTab.activeSessionName) {
            ctx.showToast(qsTr("请先点击顶部「⚡ 启动 GPU」创建一个活跃的云端 GPU 会话"), true);
            return;
        }
        var res = ctx.colab.startApiGateway({
            bindLan: bindLan,
            port: listenPort,
            sessionName: colabTab.activeSessionName,
            defaultModelId: activeModelId(),
            quantization: activeQuantId(),
            trustRemoteCode: trustRemoteCode,
            hfToken: ctx.hfToken || ""
        });
        if (res && res.ok) {
            ctx.showToast(qsTr("算力 API 网关已启动：") + activeBaseUrl(), false);
        } else {
            ctx.showToast((res && res.error) ? String(res.error) : qsTr("启动 API 网关失败"), true);
        }
    }

    // Left: Gateway Controls, Exposure & SDK Snippets
    ScrollView {
        id: apiLeftScroll
        SplitView.preferredWidth: 448
        SplitView.minimumWidth: 360
        clip: true
        contentWidth: availableWidth
        ScrollBar.horizontal.policy: ScrollBar.AlwaysOff

        Rectangle {
            width: apiLeftScroll.availableWidth
            implicitHeight: leftCol.implicitHeight + 24
            color: apiPane.ctx.cBg

            ColumnLayout {
                id: leftCol
                anchors.left: parent.left; anchors.right: parent.right; anchors.top: parent.top
                anchors.margins: 12
                spacing: 10

                // Card 1: Gateway Service Config
                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: cfgCol.implicitHeight + 24
                    radius: 12; color: apiPane.ctx.cCard; border.width: 1
                    border.color: apiPane.gwRunning ? apiPane.ctx.cSuccess : apiPane.ctx.cBorder

                    ColumnLayout {
                        id: cfgCol
                        anchors.fill: parent; anchors.margins: 12; spacing: 9

                        RowLayout {
                            Layout.fillWidth: true; spacing: 8
                            Label { text: qsTr("云端算力对外共享 API 网关"); color: apiPane.ctx.cText; font.pixelSize: 14; font.bold: true; Layout.fillWidth: true }
                            Rectangle {
                                radius: 6; Layout.preferredHeight: 22; Layout.preferredWidth: gwBadgeLbl.implicitWidth + 14
                                color: apiPane.gwRunning ? apiPane.ctx.cSuccessSoft : apiPane.ctx.cPanelAlt
                                Label {
                                    id: gwBadgeLbl; anchors.centerIn: parent; font.pixelSize: 10; font.bold: true
                                    color: apiPane.gwRunning ? apiPane.ctx.cSuccess : apiPane.ctx.cMuted
                                    text: apiPane.gwRunning
                                        ? (apiPane.gw.workerBusy ? qsTr("● 运行中 (推理中)") : qsTr("● 运行中"))
                                        : qsTr("○ 未启动")
                                }
                            }
                        }

                        // Clear warning banner when no active GPU session
                        Rectangle {
                            visible: !apiPane.colabTab.activeSessionName && !apiPane.gwRunning
                            Layout.fillWidth: true; Layout.preferredHeight: noSessWarnLbl.implicitHeight + 14
                            radius: 8; color: apiPane.ctx.cDangerSoft; border.width: 1; border.color: apiPane.ctx.cDanger
                            Label {
                                id: noSessWarnLbl; anchors.fill: parent; anchors.margins: 7; wrapMode: Text.WordWrap
                                font.pixelSize: 11; font.bold: true; color: apiPane.ctx.cDanger
                                text: qsTr("⚠ 当前未启动云端 GPU 会话：请先点击顶部「⚡ 启动 GPU」创建会话，再启动 API 网关。")
                            }
                        }

                        Label {
                            Layout.fillWidth: true; wrapMode: Text.WordWrap; font.pixelSize: 11; color: apiPane.ctx.cMuted
                            text: qsTr("封装当前云端 GPU 为标准兼容推理接口（对话含流式 SSE、文生图、视频生成），仅暴露推理端点并强制多 Key 鉴权与限流。")
                        }

                        RowLayout {
                            Layout.fillWidth: true; spacing: 8
                            Label { text: qsTr("绑定会话"); color: apiPane.ctx.cTextSec; font.pixelSize: 11; Layout.preferredWidth: 52 }
                            Label {
                                Layout.fillWidth: true; font.pixelSize: 11; font.bold: true
                                color: apiPane.colabTab.activeSessionName ? apiPane.ctx.cSuccess : apiPane.ctx.cDanger
                                text: apiPane.colabTab.activeSessionName
                                    ? ("[" + apiPane.colabTab.activeSessionName + "]")
                                    : qsTr("未绑定活跃会话")
                            }
                        }

                        RowLayout {
                            Layout.fillWidth: true; spacing: 8
                            Label { text: qsTr("访问范围"); color: apiPane.ctx.cTextSec; font.pixelSize: 11; Layout.preferredWidth: 52 }
                            Flow {
                                Layout.fillWidth: true; spacing: 6
                                GComputeButton {
                                    ctx: apiPane.ctx; compact: true; enabled: !apiPane.gwRunning
                                    activeState: !apiPane.bindLan; text: qsTr("仅本机 (127.0.0.1)")
                                    onClicked: apiPane.bindLan = false
                                }
                                GComputeButton {
                                    ctx: apiPane.ctx; compact: true; enabled: !apiPane.gwRunning
                                    activeState: apiPane.bindLan; text: qsTr("局域网共享 (0.0.0.0)")
                                    onClicked: apiPane.bindLan = true
                                }
                            }
                        }

                        RowLayout {
                            Layout.fillWidth: true; spacing: 8
                            Label { text: qsTr("端口"); color: apiPane.ctx.cTextSec; font.pixelSize: 11; Layout.preferredWidth: 52 }
                            GComputeSpinBox {
                                ctx: apiPane.ctx
                                enabled: !apiPane.gwRunning
                                implicitWidth: 118
                                from: 1024; to: 65535; value: apiPane.listenPort
                                onValueModified: function(v) { apiPane.listenPort = v; }
                            }
                            Item { Layout.fillWidth: true }
                        }

                        Label { text: qsTr("默认推理模型 & 量化"); color: apiPane.ctx.cTextSec; font.pixelSize: 11; font.bold: true }
                        GComputeComboBox {
                            id: gwModelCombo
                            ctx: apiPane.ctx
                            compact: true
                            Layout.fillWidth: true; implicitHeight: 30; enabled: !apiPane.gwRunning
                            model: Helpers.colabLlmPresets(typeof localeManager !== "undefined" ? localeManager.language : "")
                            textRole: "label"
                            currentIndex: apiPane.modelIdx
                            onActivated: function(idx) { apiPane.modelIdx = idx; apiPane.customModelId = ""; }
                        }

                        RowLayout {
                            Layout.fillWidth: true; spacing: 6
                            TextField {
                                Layout.fillWidth: true; Layout.minimumWidth: 120; implicitHeight: 28; leftPadding: 8; rightPadding: 8
                                enabled: !apiPane.gwRunning
                                placeholderText: qsTr("或自定义默认 HF 模型 ID")
                                placeholderTextColor: apiPane.ctx.cMuted; color: apiPane.ctx.cText; font.pixelSize: 11
                                text: apiPane.customModelId
                                onTextChanged: apiPane.customModelId = text
                                background: Rectangle { radius: 7; color: apiPane.ctx.cPanelAlt; border.width: 1; border.color: activeFocus ? apiPane.ctx.cAccent : apiPane.ctx.cBorder }
                            }
                            GComputeComboBox {
                                id: gwQuantCombo
                                ctx: apiPane.ctx
                                compact: true
                                Layout.preferredWidth: 152; Layout.minimumWidth: 120; enabled: !apiPane.gwRunning
                                model: Helpers.colabQuantModes(typeof localeManager !== "undefined" ? localeManager.language : "")
                                textRole: "label"
                                currentIndex: apiPane.quantIdx
                                onActivated: function(idx) { apiPane.quantIdx = idx; }
                            }
                        }

                        // Admin-only trust_remote_code option
                        RowLayout {
                            Layout.fillWidth: true; spacing: 8
                            GComputeButton {
                                ctx: apiPane.ctx; compact: true
                                enabled: !apiPane.gwRunning
                                activeState: apiPane.trustRemoteCode
                                text: apiPane.trustRemoteCode ? qsTr("✓ 允许 trust_remote_code") : qsTr("允许 trust_remote_code")
                                onClicked: apiPane.trustRemoteCode = !apiPane.trustRemoteCode
                            }
                            Label {
                                Layout.fillWidth: true; wrapMode: Text.WordWrap; font.pixelSize: 10; color: apiPane.ctx.cMuted
                                text: qsTr("仅管理员可开启，外部 API 调用方无法覆盖")
                            }
                        }

                        RowLayout {
                            Layout.fillWidth: true; spacing: 8
                            GComputeButton {
                                ctx: apiPane.ctx; Layout.fillWidth: true; Layout.minimumWidth: 140
                                enabled: apiPane.gwRunning || apiPane.colabTab.activeSessionName.length > 0
                                variant: apiPane.gwRunning ? "danger" : "primary"
                                text: apiPane.gwRunning ? qsTr("⏹ 停止算力 API 网关") : qsTr("🚀 启动算力 API 网关")
                                onClicked: apiPane.toggleGateway()
                            }
                            GComputeButton {
                                ctx: apiPane.ctx; compact: true; implicitHeight: 34
                                enabled: apiPane.gwRunning
                                variant: apiPane.gw.tunnelRunning ? "danger" : "default"
                                text: apiPane.gw.tunnelRunning ? qsTr("关闭公网隧道") : qsTr("🌐 公网 HTTPS")
                                onClicked: {
                                    if (!apiPane.ctx.colab) return;
                                    if (apiPane.gw.tunnelRunning) {
                                        apiPane.ctx.colab.stopPublicTunnel();
                                        apiPane.ctx.showToast(qsTr("已关闭公网隧道"), false);
                                    } else {
                                        var r = apiPane.ctx.colab.startPublicTunnel();
                                        if (r && r.ok) apiPane.ctx.showToast(qsTr("正在建立 Cloudflare 公网 HTTPS 隧道…"), false);
                                        else apiPane.ctx.showToast((r && r.error) ? String(r.error) : qsTr("启动公网隧道失败"), true);
                                    }
                                }
                            }
                        }

                        Label {
                            visible: Boolean(apiPane.gw.tunnelError)
                            Layout.fillWidth: true; wrapMode: Text.WordWrap; font.pixelSize: 11; color: apiPane.ctx.cDanger
                            text: String(apiPane.gw.tunnelError || "")
                        }
                    }
                }

                // Card 2: Access Endpoints & Unified Copy Example Dropdown
                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: epCol.implicitHeight + 24
                    radius: 12; color: apiPane.ctx.cCard; border.width: 1; border.color: apiPane.ctx.cBorder

                    ColumnLayout {
                        id: epCol
                        anchors.fill: parent; anchors.margins: 12; spacing: 8

                        RowLayout {
                            Layout.fillWidth: true
                            Label { text: qsTr("接入地址与调用示例"); color: apiPane.ctx.cText; font.pixelSize: 13; font.bold: true; Layout.fillWidth: true }
                            GComputeButton {
                                id: copyExampleBtn
                                ctx: apiPane.ctx; compact: true
                                text: qsTr("📋 复制调用示例 ▾")
                                onClicked: copyExamplePopup.open()
                            }
                        }

                        RowLayout {
                            Layout.fillWidth: true; spacing: 6
                            Label { text: qsTr("本机地址"); color: apiPane.ctx.cMuted; font.pixelSize: 11; Layout.preferredWidth: 56 }
                            Label { Layout.fillWidth: true; elide: Text.ElideMiddle; font.pixelSize: 11; color: apiPane.ctx.cText; text: String(apiPane.gw.localBaseUrl || ("http://127.0.0.1:" + apiPane.listenPort + "/v1")) }
                            GComputeButton { ctx: apiPane.ctx; compact: true; text: qsTr("复制"); onClicked: apiPane.ctx.copyToClipboard(String(apiPane.gw.localBaseUrl || ("http://127.0.0.1:" + apiPane.listenPort + "/v1")), qsTr("已复制本机 Base URL")) }
                        }

                        Repeater {
                            model: apiPane.gw.lanBaseUrls || []
                            delegate: RowLayout {
                                required property string modelData
                                Layout.fillWidth: true; spacing: 6
                                Label { text: qsTr("局域网"); color: apiPane.ctx.cAccent; font.pixelSize: 11; Layout.preferredWidth: 56 }
                                Label { Layout.fillWidth: true; elide: Text.ElideMiddle; font.pixelSize: 11; color: apiPane.ctx.cText; text: modelData }
                                GComputeButton { ctx: apiPane.ctx; compact: true; text: qsTr("复制"); onClicked: apiPane.ctx.copyToClipboard(modelData, qsTr("已复制局域网 Base URL")) }
                            }
                        }

                        RowLayout {
                            visible: Boolean(apiPane.gw.publicBaseUrl)
                            Layout.fillWidth: true; spacing: 6
                            Label { text: qsTr("公网HTTPS"); color: apiPane.ctx.cSuccess; font.pixelSize: 11; font.bold: true; Layout.preferredWidth: 56 }
                            Label { Layout.fillWidth: true; elide: Text.ElideMiddle; font.pixelSize: 11; color: apiPane.ctx.cSuccess; text: String(apiPane.gw.publicBaseUrl || "") }
                            GComputeButton { ctx: apiPane.ctx; compact: true; variant: "primary"; text: qsTr("复制"); onClicked: apiPane.ctx.copyToClipboard(String(apiPane.gw.publicBaseUrl || ""), qsTr("已复制公网 HTTPS Base URL")) }
                        }
                    }

                    Popup {
                        id: copyExamplePopup
                        parent: copyExampleBtn
                        y: copyExampleBtn.height + 4
                        x: Math.min(0, copyExampleBtn.width - width)
                        width: 210
                        padding: 6
                        closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutsideParent
                        background: Rectangle {
                            radius: 9
                            color: apiPane.ctx.cCard
                            border.width: 1
                            border.color: apiPane.ctx.cBorderStrong
                        }
                        contentItem: ColumnLayout {
                            spacing: 4
                            GComputeButton {
                                ctx: apiPane.ctx; compact: true; variant: "ghost"; Layout.fillWidth: true
                                text: qsTr("📋 复制 cURL 对话命令")
                                onClicked: {
                                    copyExamplePopup.close();
                                    var cmd = "curl " + apiPane.activeBaseUrl() + "/chat/completions \\\n"
                                        + "  -H 'Authorization: Bearer " + apiPane.firstActiveKey() + "' \\\n"
                                        + "  -H 'Content-Type: application/json' \\\n"
                                        + "  -d '{\"model\":\"" + apiPane.activeModelId() + qsTr("\",\"stream\":false,\"messages\":[{\"role\":\"user\",\"content\":\"你好，请介绍一下你自己\"}]}'");
                                    apiPane.ctx.copyToClipboard(cmd, qsTr("已复制 cURL 对话示例"));
                                }
                            }
                            GComputeButton {
                                ctx: apiPane.ctx; compact: true; variant: "ghost"; Layout.fillWidth: true
                                text: qsTr("🐍 复制 Python SDK 示例")
                                onClicked: {
                                    copyExamplePopup.close();
                                    var py = "from openai import OpenAI\n"
                                        + "client = OpenAI(base_url=\"" + apiPane.activeBaseUrl() + "\", api_key=\"" + apiPane.firstActiveKey() + "\")\n"
                                        + "resp = client.chat.completions.create(model=\"" + apiPane.activeModelId() + "\", messages=[{\"role\":\"user\",\"content\":\"Hello!\"}])\n"
                                        + "print(resp.choices[0].message.content)";
                                    apiPane.ctx.copyToClipboard(py, qsTr("已复制 Python SDK 示例"));
                                }
                            }
                            GComputeButton {
                                ctx: apiPane.ctx; compact: true; variant: "ghost"; Layout.fillWidth: true
                                text: qsTr("🎬 复制视频生成 API")
                                onClicked: {
                                    copyExamplePopup.close();
                                    var vcmd = "curl -X POST " + apiPane.activeBaseUrl() + "/videos/generations \\\n"
                                        + "  -H 'Authorization: Bearer " + apiPane.firstActiveKey() + "' \\\n"
                                        + "  -H 'Content-Type: application/json' \\\n"
                                        + "  -d '{\"model\":\"wan21-1.3b\",\"prompt\":\"A glowing cybernetic river in Kyoto at dusk\"}'";
                                    apiPane.ctx.copyToClipboard(vcmd, qsTr("已复制异步视频生成 API 示例"));
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // Right: Compact Multi-Key Auth Management + Live Request Audit Log
    Rectangle {
        SplitView.fillWidth: true
        SplitView.minimumWidth: 380
        color: apiPane.ctx.cBg

        ColumnLayout {
            anchors.fill: parent; anchors.margins: 12; spacing: 10

            // Compact Issue New API Key Bar
            Rectangle {
                Layout.fillWidth: true; Layout.preferredHeight: keyCreateCol.implicitHeight + 20
                radius: 12; color: apiPane.ctx.cCard; border.width: 1; border.color: apiPane.ctx.cBorder

                ColumnLayout {
                    id: keyCreateCol
                    anchors.fill: parent; anchors.margins: 10; spacing: 8

                    RowLayout {
                        Layout.fillWidth: true
                        Label { text: qsTr("共享 API Key（") + apiPane.apiKeysList.length + "）"; color: apiPane.ctx.cText; font.pixelSize: 13; font.bold: true; Layout.fillWidth: true }
                        GComputeButton {
                            ctx: apiPane.ctx; compact: true; variant: "ghost"
                            text: (apiPane.showKeyAdvanced ? "▾ " : "▸ ") + qsTr("权限与限流")
                            onClicked: apiPane.showKeyAdvanced = !apiPane.showKeyAdvanced
                        }
                    }

                    // Single-row primary key creation bar
                    RowLayout {
                        Layout.fillWidth: true; spacing: 8
                        TextField {
                            Layout.fillWidth: true; implicitHeight: 28; leftPadding: 8; rightPadding: 8
                            placeholderText: qsTr("备注（如：给团队用）")
                            placeholderTextColor: apiPane.ctx.cMuted; color: apiPane.ctx.cText; font.pixelSize: 11
                            text: apiPane.newKeyLabel
                            onTextChanged: apiPane.newKeyLabel = text
                            background: Rectangle { radius: 7; color: apiPane.ctx.cPanelAlt; border.width: 1; border.color: activeFocus ? apiPane.ctx.cAccent : apiPane.ctx.cBorder }
                        }
                        GComputeComboBox {
                            id: expCombo
                            ctx: apiPane.ctx
                            compact: true
                            Layout.preferredWidth: 100
                            model: [qsTr("永久有效"), qsTr("24 小时"), qsTr("7 天"), qsTr("30 天")]
                            currentIndex: apiPane.newKeyExpireIdx
                            onActivated: function(idx) { apiPane.newKeyExpireIdx = idx; }
                        }
                        GComputeButton {
                            ctx: apiPane.ctx; compact: true; variant: "primary"; text: qsTr("+ 签发 Key")
                            onClicked: {
                                if (!apiPane.ctx.colab) return;
                                var r = apiPane.ctx.colab.createApiKey({
                                    label: apiPane.newKeyLabel,
                                    rpmLimit: apiPane.newKeyRpm,
                                    dailyQuota: apiPane.newKeyDaily,
                                    expireHours: apiPane.expireHoursForIndex(apiPane.newKeyExpireIdx),
                                    allowChat: apiPane.newKeyAllowChat,
                                    allowMedia: apiPane.newKeyAllowMedia
                                });
                                if (r && r.ok) {
                                    apiPane.newKeyLabel = "";
                                    apiPane.ctx.copyToClipboard(String(r.key || ""), qsTr("已签发并复制新 API Key"));
                                }
                            }
                        }
                    }

                    // Collapsible Rate Limit & Permissions Row
                    Flow {
                        visible: apiPane.showKeyAdvanced
                        Layout.fillWidth: true; spacing: 8
                        Row {
                            spacing: 6
                            Label { text: "RPM"; color: apiPane.ctx.cTextSec; font.pixelSize: 11; height: 28; verticalAlignment: Text.AlignVCenter }
                            GComputeSpinBox {
                                ctx: apiPane.ctx
                                implicitWidth: 104
                                from: 0; to: 600; value: apiPane.newKeyRpm
                                onValueModified: function(v) { apiPane.newKeyRpm = v; }
                            }
                        }
                        Row {
                            spacing: 6
                            Label { text: qsTr("日配额"); color: apiPane.ctx.cTextSec; font.pixelSize: 11; height: 28; verticalAlignment: Text.AlignVCenter }
                            GComputeSpinBox {
                                ctx: apiPane.ctx
                                implicitWidth: 114
                                from: 0; to: 50000; stepSize: 50; value: apiPane.newKeyDaily
                                onValueModified: function(v) { apiPane.newKeyDaily = v; }
                            }
                        }
                        GComputeButton {
                            ctx: apiPane.ctx; compact: true; activeState: apiPane.newKeyAllowChat
                            text: apiPane.newKeyAllowChat ? qsTr("✓ 对话") : qsTr("对话")
                            onClicked: apiPane.newKeyAllowChat = !apiPane.newKeyAllowChat
                        }
                        GComputeButton {
                            ctx: apiPane.ctx; compact: true; activeState: apiPane.newKeyAllowMedia
                            text: apiPane.newKeyAllowMedia ? qsTr("✓ 视频/生图") : qsTr("视频/生图")
                            onClicked: apiPane.newKeyAllowMedia = !apiPane.newKeyAllowMedia
                        }
                    }
                }
            }

            // Active API Keys List
            ListView {
                Layout.fillWidth: true; Layout.fillHeight: true; Layout.minimumHeight: 130
                clip: true; spacing: 6
                model: apiPane.apiKeysList
                delegate: Rectangle {
                    required property var modelData
                    width: ListView.view.width
                    implicitHeight: kCol.implicitHeight + 16
                    radius: 10; color: apiPane.ctx.cCard; border.width: 1
                    border.color: (modelData.enabled && !modelData.expired) ? apiPane.ctx.cBorder : apiPane.ctx.cDanger

                    ColumnLayout {
                        id: kCol
                        anchors.fill: parent; anchors.margins: 8; spacing: 4
                        RowLayout {
                            Layout.fillWidth: true; spacing: 6
                            Label { text: String(modelData.label || qsTr("未命名")); color: apiPane.ctx.cText; font.pixelSize: 12; font.bold: true }
                            Label { text: String(modelData.maskedKey || ""); color: apiPane.ctx.cAccent; font.pixelSize: 11; font.family: "Menlo" }
                            Label {
                                font.pixelSize: 10; font.bold: true
                                color: modelData.expired ? apiPane.ctx.cDanger : (modelData.enabled ? apiPane.ctx.cSuccess : apiPane.ctx.cMuted)
                                text: modelData.expired ? qsTr("已过期") : (modelData.enabled ? qsTr("已启用") : qsTr("已暂停"))
                            }
                            Item { Layout.fillWidth: true }
                            GComputeButton { ctx: apiPane.ctx; compact: true; text: qsTr("复制 Key"); onClicked: apiPane.ctx.copyToClipboard(String(modelData.key || ""), qsTr("已复制完整 API Key")) }
                            GComputeButton {
                                ctx: apiPane.ctx; compact: true; text: modelData.enabled ? qsTr("暂停") : qsTr("启用")
                                onClicked: if (apiPane.ctx.colab) apiPane.ctx.colab.toggleApiKey(modelData.id, !modelData.enabled)
                            }
                            GComputeButton {
                                ctx: apiPane.ctx; compact: true; variant: "danger"; text: qsTr("吊销")
                                onClicked: if (apiPane.ctx.colab) apiPane.ctx.colab.revokeApiKey(modelData.id)
                            }
                        }
                        Label {
                            Layout.fillWidth: true; elide: Text.ElideRight; font.pixelSize: 10; color: apiPane.ctx.cMuted
                            text: qsTr("权限：") + (modelData.allowChat ? qsTr("对话 ") : "") + (modelData.allowMedia ? qsTr("图像/视频 ") : "")
                                + qsTr("· 限流 ") + (modelData.rpmLimit > 0 ? (modelData.rpmLimit + qsTr("/分")) : qsTr("不限"))
                                + qsTr(" · 今日 ") + String(modelData.todayRequests || 0) + "/" + (modelData.dailyQuota > 0 ? String(modelData.dailyQuota) : "∞")
                                + qsTr(" · 累计 ") + String(modelData.totalRequests || 0)
                                + qsTr(" · 有效期 ") + String(modelData.expiresText || qsTr("永久"))
                                + qsTr(" · 最近 ") + String(modelData.lastUsedText || qsTr("尚未使用"))
                        }
                    }
                }
            }

            // Live API Call Audit Log
            Rectangle {
                Layout.fillWidth: true; Layout.preferredHeight: 165
                radius: 12; color: apiPane.ctx.cCard; border.width: 1; border.color: apiPane.ctx.cBorder

                ColumnLayout {
                    anchors.fill: parent; anchors.margins: 10; spacing: 6
                    RowLayout {
                        Layout.fillWidth: true
                        Label { text: qsTr("实时调用审计日志 (") + apiPane.logsList.length + ")"; color: apiPane.ctx.cText; font.pixelSize: 12; font.bold: true; Layout.fillWidth: true }
                        GComputeButton { ctx: apiPane.ctx; compact: true; variant: "ghost"; text: qsTr("清空日志"); onClicked: if (apiPane.ctx.colab) apiPane.ctx.colab.clearApiLogs() }
                    }
                    ListView {
                        Layout.fillWidth: true; Layout.fillHeight: true; clip: true; spacing: 4
                        model: apiPane.logsList
                        delegate: RowLayout {
                            required property var modelData
                            width: ListView.view.width; spacing: 6
                            Label { text: String(modelData.time || ""); color: apiPane.ctx.cMuted; font.pixelSize: 10; font.family: "Menlo" }
                            Label {
                                text: String(modelData.status || "")
                                font.pixelSize: 10; font.bold: true
                                color: Number(modelData.status || 0) < 400 ? apiPane.ctx.cSuccess : apiPane.ctx.cDanger
                            }
                            Label { text: String(modelData.keyLabel || ""); color: apiPane.ctx.cAccent; font.pixelSize: 10 }
                            Label {
                                Layout.fillWidth: true; elide: Text.ElideRight; font.pixelSize: 10; color: apiPane.ctx.cTextSec
                                text: String(modelData.method || "") + " " + String(modelData.path || "")
                                    + (modelData.model ? (" [" + modelData.model + "]") : "")
                                    + (modelData.error ? (" · " + modelData.error) : "")
                            }
                            Label { text: String(modelData.latencyMs || 0) + "ms"; color: apiPane.ctx.cMuted; font.pixelSize: 10 }
                        }
                        Label {
                            visible: parent.count === 0
                            anchors.centerIn: parent; color: apiPane.ctx.cMuted; font.pixelSize: 11
                            text: qsTr("启动 API 网关后，外部调用记录与耗时将实时显示在此")
                        }
                    }
                }
            }
        }
    }
}
