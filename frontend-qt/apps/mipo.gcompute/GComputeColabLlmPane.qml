import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "GComputeHelpers.js" as Helpers

Rectangle {
    id: llmPane
    required property var ctx
    required property var colabTab

    Layout.fillWidth: true
    Layout.fillHeight: true
    color: ctx.cBg

    property int presetIdx: 0
    property string customModelId: ""
    property int quantIdx: 0
    property bool trustRemoteCode: false
    property bool showParamsDrawer: false
    property string systemPrompt: "You are a helpful AI assistant running directly on Google Colab cloud GPU. Reply clearly and concisely."
    property real temperature: 0.7
    property int maxNewTokens: 1024
    property string chatInput: ""
    property bool lastActionWasPreload: true

    function activeModelId() {
        var c = customModelId.trim();
        if (c.length > 0) return c;
        var p = Helpers.COLAB_LLM_PRESETS[presetIdx] || Helpers.COLAB_LLM_PRESETS[0];
        return p.id;
    }

    function activeQuantId() {
        var q = Helpers.COLAB_QUANT_MODES[quantIdx] || Helpers.COLAB_QUANT_MODES[0];
        return q.id;
    }

    function inferErrorKind(msg) {
        if (!msg) return "";
        var k = String(msg.errorKind || "").trim();
        if (k.length > 0) return k;
        var t = String(msg.text || "").toLowerCase();
        if (t.indexOf("trust_remote_code") >= 0 || /自定义代码/.test(t)) return "trust_remote_code";
        if (t.indexOf("transformers") >= 0 || t.indexOf("does not recognize") >= 0 || /模型架构/.test(t)) return "transformers_arch";
        if (t.indexOf("cuda oom") >= 0 || t.indexOf("out of memory") >= 0 || t.indexOf("meta tensor") >= 0 || /显存不足/.test(t)) return "cuda_oom";
        if (t.indexOf("gated repo") >= 0 || t.indexOf("gatedrepoerror") >= 0 || t.indexOf("hf_token") >= 0 || /受限模型/.test(t)) return "gated_repo";
        if (/回收|启动\s*gpu/.test(t)) return "session_lost";
        if (t.indexOf("pip install") >= 0 || /缺少/.test(t)) return "missing_pkgs";
        return "";
    }

    function inferMissingPkgs(msg) {
        if (!msg) return [];
        var list = colabTab.toList(msg.missingPkgs);
        if (list.length > 0) return list;
        var t = String(msg.text || "");
        var m = t.match(/pip install\s+([A-Za-z0-9._\-\s]+)/i);
        if (!m || !m[1]) return [];
        var parts = m[1].trim().split(/\s+/);
        var out = [];
        for (var i = 0; i < parts.length; i++) {
            var tok = parts[i].replace(/[`'"，。；：)]+$/g, "");
            if (tok.length > 0 && /^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$/.test(tok)) out.push(tok);
        }
        return out;
    }

    function _dispatchLlmChat(msgs, preloadOnly) {
        if (!ctx.colab || colabTab.isBusy) return;
        if (colabTab.activeSessionName.length === 0) {
            ctx.showToast(qsTr("请先点击顶部「⚡ 启动 GPU」创建或选择一个云端 GPU 会话"), true);
            return;
        }
        lastActionWasPreload = Boolean(preloadOnly);
        var res = ctx.colab.runColabLlmChat({
            sessionName: colabTab.activeSessionName,
            modelId: activeModelId(),
            quantization: activeQuantId(),
            trustRemoteCode: trustRemoteCode,
            messages: msgs,
            systemPrompt: systemPrompt,
            temperature: temperature,
            maxNewTokens: maxNewTokens,
            hfToken: ctx.hfToken,
            preloadOnly: Boolean(preloadOnly)
        });
        if (!res || !res.ok) {
            ctx.showToast((res && res.error) ? res.error : (preloadOnly ? qsTr("预加载失败") : qsTr("调用云端 GPU 推理失败")), true);
        } else if (preloadOnly) {
            colabTab.consoleExpanded = true;
        }
    }

    function sendMessage() {
        if (!ctx.colab || colabTab.isBusy) return;
        var text = chatInput.trim();
        if (text.length === 0) return;
        colabTab.beginUserAction();
        if (colabTab.activeSessionName.length === 0) {
            if (colabTab.canAutoReprovision()) {
                var queuedMsgs = colabTab.colabChatMessages.concat([{ role: "user", text: text, model: activeModelId(), meta: qsTr("重建算力中…") }]);
                colabTab.colabChatMessages = queuedMsgs;
                chatInput = "";
                lastActionWasPreload = false;
                colabTab.triggerAutoReprovision("llm", null, qsTr("当前无活跃会话"), false);
                return;
            }
            ctx.showToast(qsTr("请先点击顶部「⚡ 启动 GPU」创建或选择一个云端 GPU 会话"), true);
            return;
        }
        var nextMsgs = colabTab.colabChatMessages.concat([{ role: "user", text: text, model: activeModelId(), meta: qsTr("发送中…") }]);
        colabTab.colabChatMessages = nextMsgs;
        chatInput = "";
        _dispatchLlmChat(nextMsgs, false);
    }

    function preloadModel() {
        if (!ctx.colab || colabTab.isBusy) return;
        colabTab.beginUserAction();
        if (colabTab.activeSessionName.length === 0) {
            if (colabTab.canAutoReprovision()) {
                lastActionWasPreload = true;
                colabTab.triggerAutoReprovision("llm", null, qsTr("当前无活跃会话"), false);
                return;
            }
            ctx.showToast(qsTr("请先点击顶部「⚡ 启动 GPU」创建或选择一个云端 GPU 会话"), true);
            return;
        }
        _dispatchLlmChat([], true);
    }

    function openExternalLink(url) {
        var u = String(url || "").trim();
        if (!u) return;
        if (ctx.colab && typeof ctx.colab.openExternalUrl === "function") {
            ctx.colab.openExternalUrl(u);
        } else {
            Qt.openUrlExternally(u);
        }
    }

    function openHfTokenDrawer() {
        showParamsDrawer = true;
        Qt.callLater(function() {
            paramsScroll.contentY = Math.max(0, paramsScroll.contentHeight - paramsScroll.height);
            hfTokenField.forceActiveFocus();
        });
    }

    function retryLastAction(isAutoRetry) {
        if (colabTab.isBusy) return;
        if (!isAutoRetry) {
            colabTab.beginUserAction();
        }
        if (colabTab.activeSessionName.length === 0) {
            if (!isAutoRetry && colabTab.canAutoReprovision()) {
                colabTab.triggerAutoReprovision("llm", null, qsTr("当前无活跃会话"), false);
                return;
            }
            ctx.showToast(qsTr("请先点击顶部「⚡ 启动 GPU」创建或选择一个云端 GPU 会话"), true);
            return;
        }
        if (lastActionWasPreload) {
            _dispatchLlmChat([], true);
            return;
        }
        var clean = [];
        var src = colabTab.colabChatMessages || [];
        for (var i = 0; i < src.length; i++) {
            var item = src[i];
            if (!item) continue;
            if (item.isError || item.meta === qsTr("错误")) continue;
            clean.push(item);
        }
        if (clean.length === 0 || clean[clean.length - 1].role !== "user") {
            _dispatchLlmChat([], true);
            return;
        }
        _dispatchLlmChat(clean, false);
    }

    ColumnLayout {
        anchors.fill: parent; anchors.margins: 12; spacing: 10

        // Compact Top Controls Bar
        Rectangle {
            Layout.fillWidth: true; Layout.preferredHeight: 46
            radius: 12; color: llmPane.ctx.cCard; border.color: llmPane.ctx.cBorder

            RowLayout {
                anchors.fill: parent; anchors.leftMargin: 10; anchors.rightMargin: 10; spacing: 8

                GComputeComboBox {
                    id: modelBox
                    ctx: llmPane.ctx
                    compact: true
                    Layout.fillWidth: true; Layout.maximumWidth: 360
                    model: Helpers.colabLlmPresets(typeof localeManager !== "undefined" ? localeManager.language : "")
                    textRole: "label"
                    currentIndex: llmPane.presetIdx
                    onActivated: function(idx) { llmPane.presetIdx = idx; llmPane.customModelId = ""; }
                }

                GComputeComboBox {
                    id: quantBox
                    ctx: llmPane.ctx
                    compact: true
                    Layout.preferredWidth: 224
                    model: Helpers.colabQuantModes(typeof localeManager !== "undefined" ? localeManager.language : "")
                    textRole: "label"
                    currentIndex: llmPane.quantIdx
                    onActivated: function(idx) { llmPane.quantIdx = idx; }
                }

                GComputeButton {
                    ctx: llmPane.ctx; compact: true; variant: "primary"
                    enabled: !llmPane.colabTab.isBusy && (llmPane.colabTab.activeSessionName.length > 0 || llmPane.colabTab.canAutoReprovision())
                    text: qsTr("⚡ 预加载")
                    onClicked: llmPane.preloadModel()
                }

                Item { Layout.fillWidth: true }

                GComputeButton {
                    ctx: llmPane.ctx; compact: true
                    activeState: llmPane.showParamsDrawer || llmPane.customModelId.trim().length > 0 || llmPane.trustRemoteCode
                    text: llmPane.showParamsDrawer ? qsTr("⚙ 收起参数") : qsTr("⚙ 参数")
                    onClicked: llmPane.showParamsDrawer = !llmPane.showParamsDrawer
                }
            }
        }

        // Main Chat + Collapsible Parameters Drawer
        RowLayout {
            Layout.fillWidth: true; Layout.fillHeight: true; spacing: 10

            // Full-width Chat Card
            Rectangle {
                Layout.fillWidth: true; Layout.fillHeight: true
                radius: 12; color: llmPane.ctx.cCard; border.color: llmPane.ctx.cBorder

                ColumnLayout {
                    anchors.fill: parent; anchors.margins: 12; spacing: 8

                    RowLayout {
                        Layout.fillWidth: true; spacing: 6
                        Label {
                            text: qsTr("云端常驻开源模型：") + llmPane.activeModelId()
                            color: llmPane.ctx.cText; font.pixelSize: 13; font.bold: true; Layout.fillWidth: true; elide: Text.ElideRight
                        }
                        Rectangle {
                            visible: llmPane.trustRemoteCode
                            radius: 5; Layout.preferredHeight: 20; Layout.preferredWidth: trcLbl.implicitWidth + 10
                            color: llmPane.ctx.cAccentSoft
                            Label { id: trcLbl; anchors.centerIn: parent; font.pixelSize: 10; font.bold: true; color: llmPane.ctx.cAccent; text: "trust_remote_code" }
                        }
                        GComputeButton {
                            visible: llmPane.colabTab.colabChatMessages.length > 0
                            ctx: llmPane.ctx; compact: true; text: qsTr("清空对话")
                            onClicked: llmPane.colabTab.colabChatMessages = []
                        }
                    }

                    ListView {
                        id: chatList
                        Layout.fillWidth: true; Layout.fillHeight: true; clip: true; spacing: 8
                        model: llmPane.colabTab.colabChatMessages
                        onCountChanged: Qt.callLater(function() { chatList.positionViewAtEnd(); })

                        delegate: Rectangle {
                            required property var modelData
                            readonly property bool isErrMsg: Boolean(modelData.isError) || modelData.meta === qsTr("错误")
                            readonly property string errKind: isErrMsg ? llmPane.inferErrorKind(modelData) : ""
                            readonly property var errMissingPkgs: isErrMsg ? llmPane.inferMissingPkgs(modelData) : []
                            width: ListView.view.width
                            implicitHeight: msgCol.implicitHeight + 18
                            radius: 10
                            color: modelData.role === "user"
                                ? llmPane.ctx.cAccentSoft
                                : (isErrMsg ? llmPane.ctx.cDangerSoft : llmPane.ctx.cPanelAlt)
                            border.color: modelData.role === "user"
                                ? llmPane.ctx.cAccent
                                : (isErrMsg ? llmPane.ctx.cDanger : llmPane.ctx.cBorder)

                            ColumnLayout {
                                id: msgCol
                                anchors.fill: parent; anchors.margins: 10; spacing: 6
                                RowLayout {
                                    Layout.fillWidth: true
                                    Label {
                                        text: modelData.role === "user" ? qsTr("你") : (modelData.model || "Cloud GPU Model")
                                        color: modelData.role === "user"
                                            ? llmPane.ctx.cAccent
                                            : (isErrMsg ? llmPane.ctx.cDanger : llmPane.ctx.cTextSec)
                                        font.pixelSize: 11; font.bold: true; Layout.fillWidth: true
                                    }
                                    Label {
                                        visible: Boolean(modelData.meta)
                                        text: String(modelData.meta || "")
                                        color: isErrMsg ? llmPane.ctx.cDanger : llmPane.ctx.cMuted
                                        font.pixelSize: 10
                                    }
                                    GComputeButton {
                                        ctx: llmPane.ctx; compact: true; text: qsTr("复制")
                                        onClicked: llmPane.ctx.copyToClipboard(modelData.text, qsTr("已复制回复"))
                                    }
                                }
                                TextEdit {
                                    Layout.fillWidth: true; readOnly: true; selectByMouse: true; wrapMode: TextEdit.Wrap
                                    color: llmPane.ctx.cText; font.pixelSize: 13
                                    text: String(modelData.text || "")
                                }

                                Label {
                                    visible: isErrMsg && errKind === "gated_repo"
                                    Layout.fillWidth: true
                                    wrapMode: Text.WordWrap
                                    font.pixelSize: 11
                                    color: llmPane.ctx.cTextSec
                                    text: qsTr("操作步骤：① 点击「打开模型页同意协议」完成条款确认 → ② 点击「获取访问令牌」创建 Read 权限令牌 → ③ 点击「填写访问令牌」粘贴保存后再点「重试」。")
                                }

                                // Contextual One-Click Recovery Bar directly on Error Cards
                                Flow {
                                    visible: isErrMsg
                                    Layout.fillWidth: true
                                    Layout.topMargin: 2
                                    spacing: 6

                                    GComputeButton {
                                        visible: errKind === "transformers_arch"
                                        ctx: llmPane.ctx; compact: true; variant: "primary"
                                        enabled: !llmPane.colabTab.isBusy && llmPane.colabTab.activeSessionName.length > 0
                                        text: qsTr("🚀 源码升级 Transformers 并重启内核")
                                        onClicked: llmPane.colabTab.upgradeTransformersAndRestart(true, true)
                                    }
                                    GComputeButton {
                                        visible: errKind === "transformers_arch"
                                        ctx: llmPane.ctx; compact: true
                                        enabled: !llmPane.colabTab.isBusy && llmPane.colabTab.activeSessionName.length > 0
                                        text: qsTr("⬆ 升级正式版并重启内核")
                                        onClicked: llmPane.colabTab.upgradeTransformersAndRestart(false, true)
                                    }
                                    GComputeButton {
                                        visible: errKind === "transformers_arch"
                                        ctx: llmPane.ctx; compact: true
                                        enabled: !llmPane.colabTab.isBusy && llmPane.colabTab.activeSessionName.length > 0
                                        text: qsTr("↻ 仅重启内核并重试")
                                        onClicked: llmPane.colabTab.restartKernelAction(true)
                                    }
                                    GComputeButton {
                                        visible: errKind === "missing_pkgs" && errMissingPkgs.length > 0
                                        ctx: llmPane.ctx; compact: true; variant: "primary"
                                        enabled: !llmPane.colabTab.isBusy && llmPane.colabTab.activeSessionName.length > 0
                                        text: qsTr("📦 安装 ") + errMissingPkgs.join(" ") + qsTr(" 并重试")
                                        onClicked: llmPane.colabTab.installPackagesAndRestart(errMissingPkgs, true, true, true)
                                    }
                                    GComputeButton {
                                        visible: errKind === "trust_remote_code"
                                        ctx: llmPane.ctx; compact: true; variant: "primary"
                                        enabled: !llmPane.colabTab.isBusy && llmPane.colabTab.activeSessionName.length > 0
                                        text: qsTr("✓ 允许 trust_remote_code 并重试")
                                        onClicked: {
                                            llmPane.trustRemoteCode = true;
                                            llmPane.retryLastAction();
                                        }
                                    }
                                    GComputeButton {
                                        visible: errKind === "cuda_oom"
                                        ctx: llmPane.ctx; compact: true; variant: "primary"
                                        enabled: !llmPane.colabTab.isBusy && llmPane.colabTab.activeSessionName.length > 0
                                        text: qsTr("⚡ 切换 4-bit 量化并重试")
                                        onClicked: {
                                            llmPane.quantIdx = 1;
                                            llmPane.retryLastAction();
                                        }
                                    }
                                    GComputeButton {
                                        visible: errKind === "cuda_oom"
                                        ctx: llmPane.ctx; compact: true
                                        enabled: !llmPane.colabTab.isBusy && llmPane.colabTab.activeSessionName.length > 0
                                        text: qsTr("🧹 卸载显存")
                                        onClicked: llmPane.colabTab.unloadModels()
                                    }
                                    GComputeButton {
                                        visible: errKind === "gated_repo"
                                        ctx: llmPane.ctx; compact: true; variant: "primary"
                                        text: qsTr("🔗 ① 打开模型页同意协议")
                                        onClicked: {
                                            var mid = String(modelData.model || llmPane.activeModelId() || "").trim();
                                            if (mid.indexOf("/") > 0) {
                                                llmPane.openExternalLink("https://huggingface.co/" + mid);
                                            } else {
                                                llmPane.openExternalLink("https://huggingface.co/models");
                                            }
                                        }
                                    }
                                    GComputeButton {
                                        visible: errKind === "gated_repo"
                                        ctx: llmPane.ctx; compact: true
                                        text: qsTr("🔑 ② 获取访问令牌")
                                        onClicked: llmPane.openExternalLink("https://huggingface.co/settings/tokens/new?tokenType=read")
                                    }
                                    GComputeButton {
                                        visible: errKind === "gated_repo"
                                        ctx: llmPane.ctx; compact: true
                                        text: qsTr("⚙ ③ 填写访问令牌")
                                        onClicked: llmPane.openHfTokenDrawer()
                                    }
                                    GComputeButton {
                                        visible: errKind === "gated_repo"
                                        ctx: llmPane.ctx; compact: true; variant: "ghost"
                                        enabled: !llmPane.colabTab.isBusy
                                        text: qsTr("⚡ 切换免授权 Qwen2.5-7B")
                                        onClicked: {
                                            llmPane.presetIdx = 1;
                                            llmPane.customModelId = "";
                                            llmPane.ctx.showToast(qsTr("已切换为无需授权的 Qwen2.5-7B-Instruct，点击「重试」或直接发送即可"), false);
                                        }
                                    }
                                    GComputeButton {
                                        visible: errKind === "session_lost" && llmPane.colabTab.hasSavedSpecReady()
                                        ctx: llmPane.ctx; compact: true; variant: "primary"
                                        enabled: !llmPane.colabTab.isBusy
                                        text: qsTr("🔄 按上次配置重建并重试")
                                        onClicked: llmPane.colabTab.triggerAutoReprovision("llm", null, "", true)
                                    }
                                    GComputeButton {
                                        visible: errKind === "session_lost"
                                        ctx: llmPane.ctx; compact: true
                                        variant: llmPane.colabTab.hasSavedSpecReady() ? "default" : "primary"
                                        enabled: !llmPane.colabTab.isBusy
                                        text: llmPane.colabTab.hasSavedSpecReady() ? qsTr("⚡ 更换 GPU 启动") : qsTr("⚡ 重新启动 GPU")
                                        onClicked: llmPane.colabTab.openLaunchGpuPopup()
                                    }
                                    GComputeButton {
                                        visible: errKind !== "session_lost"
                                        ctx: llmPane.ctx; compact: true
                                        enabled: !llmPane.colabTab.isBusy && llmPane.colabTab.activeSessionName.length > 0
                                        text: qsTr("↻ 重试")
                                        onClicked: llmPane.retryLastAction()
                                    }
                                    GComputeButton {
                                        visible: !llmPane.colabTab.consoleExpanded
                                        ctx: llmPane.ctx; compact: true; variant: "ghost"
                                        text: qsTr("📋 展开终端日志")
                                        onClicked: llmPane.colabTab.consoleExpanded = true
                                    }
                                }
                            }
                        }

                        Label {
                            visible: parent.count === 0
                            anchors.centerIn: parent
                            width: Math.min(parent.width - 40, 440)
                            horizontalAlignment: Text.AlignHCenter; wrapMode: Text.WordWrap
                            text: qsTr("完全在云端 GPU 上加载开源权重推理（免 API Key）。\n首次对话会自动下载并常驻在云端内核显存中，后续多轮对话无需重载，几秒即可回复。")
                            color: llmPane.ctx.cMuted; font.pixelSize: 12
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true; spacing: 8
                        ScrollView {
                            Layout.fillWidth: true; Layout.preferredHeight: Math.min(110, Math.max(46, llmInput.contentHeight + 16))
                            TextArea {
                                id: llmInput
                                text: llmPane.chatInput
                                wrapMode: TextEdit.Wrap; selectByMouse: true
                                color: llmPane.ctx.cText; font.pixelSize: 13; padding: 10
                                placeholderText: qsTr("向云端 GPU 上的开源大模型提问… (Ctrl/Cmd + Enter 发送)")
                                placeholderTextColor: llmPane.ctx.cMuted
                                background: Rectangle { radius: 9; color: llmPane.ctx.cPanelAlt; border.color: activeFocus ? llmPane.ctx.cAccent : llmPane.ctx.cBorder }
                                onTextChanged: llmPane.chatInput = text
                                Keys.onPressed: function(ev) {
                                    if ((ev.key === Qt.Key_Return || ev.key === Qt.Key_Enter) && (ev.modifiers & (Qt.ControlModifier | Qt.MetaModifier))) {
                                        ev.accepted = true;
                                        llmPane.sendMessage();
                                    }
                                }
                            }
                        }
                        GComputeButton {
                            ctx: llmPane.ctx; variant: "primary"
                            enabled: !llmPane.colabTab.isBusy && llmPane.chatInput.trim().length > 0 && (llmPane.colabTab.activeSessionName.length > 0 || llmPane.colabTab.canAutoReprovision())
                            text: llmPane.colabTab.isBusy ? qsTr("推理中…") : qsTr("发送 ↵")
                            onClicked: llmPane.sendMessage()
                        }
                    }
                }
            }

            // Collapsible Right Parameters Drawer
            Rectangle {
                visible: llmPane.showParamsDrawer
                Layout.preferredWidth: 292
                Layout.fillHeight: true
                radius: 12; color: llmPane.ctx.cCard; border.color: llmPane.ctx.cBorder
                clip: true

                Flickable {
                    id: paramsScroll
                    anchors.fill: parent
                    anchors.margins: 10
                    clip: true
                    boundsBehavior: Flickable.StopAtBounds
                    contentWidth: width
                    contentHeight: paramsCol.implicitHeight + 12
                    ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }

                    ColumnLayout {
                        id: paramsCol
                        x: 2
                        y: 4
                        width: Math.max(120, paramsScroll.width - 10)
                        spacing: 8

                        Label { text: qsTr("自定义开源模型仓库 ID"); color: llmPane.ctx.cText; font.pixelSize: 12; font.bold: true; Layout.fillWidth: true; elide: Text.ElideRight }
                        TextField {
                            Layout.fillWidth: true; implicitHeight: 30; leftPadding: 8; rightPadding: 8
                            placeholderText: qsTr("留空则使用左侧预设（如 Qwen/Qwen3-8B）")
                            placeholderTextColor: llmPane.ctx.cMuted; color: llmPane.ctx.cText; font.pixelSize: 11
                            text: llmPane.customModelId
                            onTextChanged: llmPane.customModelId = text
                            background: Rectangle { radius: 7; color: llmPane.ctx.cPanelAlt; border.color: activeFocus ? llmPane.ctx.cAccent : llmPane.ctx.cBorder }
                        }

                        GComputeButton {
                            ctx: llmPane.ctx; compact: true; Layout.fillWidth: true
                            activeState: llmPane.trustRemoteCode
                            text: llmPane.trustRemoteCode
                                ? qsTr("✓ 允许执行仓库自定义代码 (trust_remote_code)")
                                : qsTr("允许执行仓库自定义代码 (trust_remote_code)")
                            onClicked: llmPane.trustRemoteCode = !llmPane.trustRemoteCode
                        }
                        Label {
                            Layout.fillWidth: true; wrapMode: Text.WordWrap; font.pixelSize: 10; color: llmPane.ctx.cMuted
                            text: qsTr("仅对可信的开源模型仓库开启（部分最新开源架构需要此选项才能加载）。")
                        }

                        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: llmPane.ctx.cBorder }

                        Label { text: qsTr("系统提示词 (System Prompt)"); color: llmPane.ctx.cText; font.pixelSize: 12; font.bold: true }
                        ScrollView {
                            Layout.fillWidth: true; Layout.preferredHeight: 92
                            TextArea {
                                text: llmPane.systemPrompt; wrapMode: TextEdit.Wrap; selectByMouse: true
                                color: llmPane.ctx.cText; font.pixelSize: 11; padding: 8
                                background: Rectangle { radius: 8; color: llmPane.ctx.cPanelAlt; border.color: activeFocus ? llmPane.ctx.cAccent : llmPane.ctx.cBorder }
                                onTextChanged: llmPane.systemPrompt = text
                            }
                        }

                        Label { text: qsTr("温度 (Temperature)：") + llmPane.temperature.toFixed(1); color: llmPane.ctx.cTextSec; font.pixelSize: 11 }
                        Slider {
                            id: tempSlider
                            Layout.fillWidth: true; implicitHeight: 22
                            from: 0.0; to: 1.5; stepSize: 0.1; value: llmPane.temperature
                            onMoved: llmPane.temperature = value
                            background: Rectangle {
                                x: tempSlider.leftPadding; y: tempSlider.topPadding + tempSlider.availableHeight / 2 - height / 2
                                width: tempSlider.availableWidth; height: 4; radius: 2
                                color: llmPane.ctx.cBorder
                                Rectangle {
                                    width: tempSlider.visualPosition * parent.width; height: parent.height; radius: 2
                                    color: llmPane.ctx.cAccent
                                }
                            }
                            handle: Rectangle {
                                x: tempSlider.leftPadding + tempSlider.visualPosition * (tempSlider.availableWidth - width)
                                y: tempSlider.topPadding + tempSlider.availableHeight / 2 - height / 2
                                implicitWidth: 14; implicitHeight: 14; radius: 7
                                color: llmPane.ctx.cCard
                                border.width: 2; border.color: llmPane.ctx.cAccent
                            }
                        }

                        Label { text: qsTr("最大生成 Token：") + llmPane.maxNewTokens; color: llmPane.ctx.cTextSec; font.pixelSize: 11 }
                        Slider {
                            id: tokenSlider
                            Layout.fillWidth: true; implicitHeight: 22
                            from: 128; to: 4096; stepSize: 128; value: llmPane.maxNewTokens
                            onMoved: llmPane.maxNewTokens = Math.round(value)
                            background: Rectangle {
                                x: tokenSlider.leftPadding; y: tokenSlider.topPadding + tokenSlider.availableHeight / 2 - height / 2
                                width: tokenSlider.availableWidth; height: 4; radius: 2
                                color: llmPane.ctx.cBorder
                                Rectangle {
                                    width: tokenSlider.visualPosition * parent.width; height: parent.height; radius: 2
                                    color: llmPane.ctx.cAccent
                                }
                            }
                            handle: Rectangle {
                                x: tokenSlider.leftPadding + tokenSlider.visualPosition * (tokenSlider.availableWidth - width)
                                y: tokenSlider.topPadding + tokenSlider.availableHeight / 2 - height / 2
                                implicitWidth: 14; implicitHeight: 14; radius: 7
                                color: llmPane.ctx.cCard
                                border.width: 2; border.color: llmPane.ctx.cAccent
                            }
                        }

                        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: llmPane.ctx.cBorder }

                        RowLayout {
                            Layout.fillWidth: true; spacing: 6
                            Label { text: qsTr("模型仓库访问令牌（可选）"); color: llmPane.ctx.cTextSec; font.pixelSize: 11; font.bold: true; Layout.fillWidth: true }
                            Label {
                                visible: llmPane.ctx.hfToken.trim().length > 0
                                text: qsTr("✓ 已填写")
                                color: llmPane.ctx.cSuccess
                                font.pixelSize: 10; font.bold: true
                            }
                        }
                        TextField {
                            id: hfTokenField
                            Layout.fillWidth: true; implicitHeight: 30; leftPadding: 8; rightPadding: 8
                            echoMode: TextInput.Password; selectByMouse: true
                            placeholderText: qsTr("受限模型访问令牌（可选）")
                            placeholderTextColor: llmPane.ctx.cMuted; color: llmPane.ctx.cText; font.pixelSize: 11
                            text: llmPane.ctx.hfToken
                            onTextChanged: llmPane.ctx.hfToken = text
                            onEditingFinished: llmPane.ctx.saveConfig()
                            background: Rectangle { radius: 7; color: llmPane.ctx.cPanelAlt; border.width: activeFocus ? 1.5 : 1; border.color: activeFocus ? llmPane.ctx.cAccent : llmPane.ctx.cBorder }
                        }
                        RowLayout {
                            Layout.fillWidth: true; spacing: 6
                            GComputeButton {
                                ctx: llmPane.ctx; compact: true; Layout.fillWidth: true
                                text: qsTr("🔗 申请当前模型权限")
                                onClicked: {
                                    var mid = llmPane.activeModelId();
                                    llmPane.openExternalLink(mid.indexOf("/") > 0 ? ("https://huggingface.co/" + mid) : "https://huggingface.co/models");
                                }
                            }
                            GComputeButton {
                                ctx: llmPane.ctx; compact: true; Layout.fillWidth: true
                                text: qsTr("🔑 创建访问令牌")
                                onClicked: llmPane.openExternalLink("https://huggingface.co/settings/tokens/new?tokenType=read")
                            }
                        }

                        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: llmPane.ctx.cBorder }

                        Label { text: qsTr("云端环境与内核维护"); color: llmPane.ctx.cTextSec; font.pixelSize: 11; font.bold: true }
                        GComputeButton {
                            ctx: llmPane.ctx; compact: true; Layout.fillWidth: true
                            activeState: llmPane.ctx.autoReprovisionOnReclaim && llmPane.ctx.hasSavedSessionSpec
                            text: qsTr("🔄 自动恢复与初始化配置")
                            onClicked: llmPane.colabTab.openAutoRecoverModal()
                        }
                        GComputeButton {
                            ctx: llmPane.ctx; compact: true; Layout.fillWidth: true
                            enabled: !llmPane.colabTab.isBusy && llmPane.colabTab.activeSessionName.length > 0
                            text: qsTr("🚀 源码升级 Transformers + 重启内核")
                            onClicked: llmPane.colabTab.upgradeTransformersAndRestart(true, false)
                        }
                        RowLayout {
                            Layout.fillWidth: true; spacing: 6
                            GComputeButton {
                                ctx: llmPane.ctx; compact: true; Layout.fillWidth: true
                                enabled: !llmPane.colabTab.isBusy && llmPane.colabTab.activeSessionName.length > 0
                                text: qsTr("↻ 重启内核")
                                onClicked: llmPane.colabTab.restartKernelAction(false)
                            }
                            GComputeButton {
                                ctx: llmPane.ctx; compact: true; Layout.fillWidth: true
                                enabled: !llmPane.colabTab.isBusy && llmPane.colabTab.activeSessionName.length > 0
                                text: qsTr("🧹 卸载显存")
                                onClicked: llmPane.colabTab.unloadModels()
                            }
                        }

                        Label {
                            Layout.fillWidth: true; wrapMode: Text.WordWrap; font.pixelSize: 11; color: llmPane.ctx.cMuted
                            text: qsTr("提示：升级 transformers 等库后必须重启内核，内存中的旧版本才会刷新；大多数开源权重无需访问令牌。")
                        }
                    }
                }
            }
        }
    }
}
