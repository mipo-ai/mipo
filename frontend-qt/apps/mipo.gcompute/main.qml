import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "GComputeHelpers.js" as Helpers

Rectangle {
    id: root
    property var appManifest: ({})
    signal notifyRequested(string message)

    readonly property bool isDark: (typeof themeManager !== "undefined" && themeManager) ? themeManager.dark : true
    readonly property var tc: (typeof themeManager !== "undefined" && themeManager.colors) ? themeManager.colors : ({})
    readonly property color cBg: tc.canvas || (isDark ? "#070B16" : "#F3F6FC")
    readonly property color cPanel: tc.sidebar || (isDark ? "#090E1C" : "#F6F8FD")
    readonly property color cCard: tc.surface || (isDark ? "#0E1529" : "#FFFFFF")
    readonly property color cPanelAlt: tc.surfaceRaised || (isDark ? "#131C35" : "#F7F9FE")
    readonly property color cHover: tc.hover || (isDark ? "#1A2544" : "#E8EEFA")
    readonly property color cBorder: tc.border || (isDark ? "#202C4D" : "#DDE4F2")
    readonly property color cBorderStrong: tc.borderStrong || (isDark ? "#314372" : "#C2CEE6")
    readonly property color cText: tc.text || (isDark ? "#F3F6FE" : "#0F172A")
    readonly property color cTextSec: tc.textSecondary || (isDark ? "#CBD5EC" : "#36425C")
    readonly property color cMuted: tc.muted || (isDark ? "#8A99BC" : "#61708F")
    readonly property color cAccent: tc.accent || (isDark ? "#6382FF" : "#3D5AF1")
    readonly property color cAccentHover: tc.accentHover || (isDark ? "#7B97FF" : "#2F4AE0")
    readonly property color cAccentSoft: tc.accentSurface || (isDark ? "#141D3D" : "#EDF1FF")
    readonly property color cSuccess: tc.success || (isDark ? "#42C49E" : "#1D8A6B")
    readonly property color cSuccessSoft: tc.successSurface || (isDark ? "#0F2426" : "#E8F7F2")
    readonly property color cDanger: tc.danger || (isDark ? "#E86A7D" : "#C83E52")
    readonly property color cDangerSoft: tc.dangerSurface || (isDark ? "#281520" : "#FCECEF")

    color: cBg
    clip: true

    property int activeTab: 0 // 0=Colab Cloud GPU, 1=Veo Video API, 2=LLM API Runner, 3=Settings
    property int colabSubMode: 0 // 0=Media, 1=LLM, 2=Share API, 3=Scripts & Files
    GComputeSidecarBridge { id: gcomputeSidecar }
    readonly property var colab: gcomputeSidecar
    property string provider: "aistudio" // aistudio | vertex
    property string apiKey: ""
    property string hfToken: ""
    property string vertexProjectId: ""
    property string vertexRegion: "us-central1"
    property string vertexAccessToken: ""
    property bool useProxy: true
    property string proxyHost: "127.0.0.1"
    property int proxyPort: 7897
    property bool autoReprovisionOnReclaim: true
    property bool bootstrapEnabled: false
    property bool bootstrapRestartKernel: true
    property string bootstrapScript: ""
    property string lastSessionName: "mipo-gpu"
    property string lastAccelKind: "gpu"
    property string lastAccelName: "L4"
    property bool lastHighMem: false
    property bool hasSavedSessionSpec: false
    property string proxyStatusText: qsTr("未探测本地代理")
    property var detectedProxies: []

    property bool videoSubmitting: false
    property bool llmBusy: false
    property var videoJobs: []
    property var chatMessages: []
    property var batchResults: []
    property var remoteModels: []
    property string toastText: ""
    property bool toastIsError: false
    property bool _unloading: false

    TextEdit { id: clipHelper; visible: false }

    function copyToClipboard(txt, msg) {
        clipHelper.text = String(txt || "");
        clipHelper.selectAll();
        clipHelper.copy();
        if (msg) showToast(msg, false);
    }

    function showToast(msg, isErr) {
        toastText = String(msg || "");
        toastIsError = Boolean(isErr);
        toastTimer.restart();
        notifyRequested(toastText);
    }

    function currentCfg() {
        return {
            provider: provider,
            apiKey: apiKey,
            vertexProjectId: vertexProjectId,
            vertexRegion: vertexRegion,
            vertexAccessToken: vertexAccessToken
        };
    }

    function activeProxyHost() { return useProxy ? (proxyHost.trim() || "127.0.0.1") : ""; }
    function activeProxyPort() { return useProxy ? proxyPort : 0; }

    function hasCredentials() {
        if (provider === "vertex") return vertexProjectId.trim().length > 0 && vertexAccessToken.trim().length > 0;
        return apiKey.trim().length > 0;
    }

    function configPath() {
        if (typeof appRegistry === "undefined" || !appRegistry.appsRootPath) return "";
        return appRegistry.appsRootPath() + "/.mipo-gcompute-config.json";
    }

    function syncColabProxy() {
        if (colab && colab.setProxyConfig) {
            colab.setProxyConfig(useProxy, proxyHost, proxyPort);
        }
    }

    function saveConfig() {
        syncColabProxy();
        var p = configPath();
        if (!p || typeof appRegistry === "undefined" || !appRegistry.writeTextFile) return;
        appRegistry.writeTextFile(p, JSON.stringify({
            provider: provider, apiKey: apiKey, hfToken: hfToken, vertexProjectId: vertexProjectId,
            vertexRegion: vertexRegion, vertexAccessToken: vertexAccessToken,
            useProxy: useProxy, proxyHost: proxyHost, proxyPort: proxyPort,
            autoReprovisionOnReclaim: autoReprovisionOnReclaim,
            bootstrapEnabled: bootstrapEnabled,
            bootstrapRestartKernel: bootstrapRestartKernel,
            bootstrapScript: bootstrapScript,
            lastSessionName: lastSessionName,
            lastAccelKind: lastAccelKind,
            lastAccelName: lastAccelName,
            lastHighMem: lastHighMem,
            hasSavedSessionSpec: hasSavedSessionSpec,
            videoJobs: videoJobs.slice(0, 20)
        }, null, 2));
    }

    function loadConfig() {
        var p = configPath();
        if (!p || typeof appRegistry === "undefined" || !appRegistry.readTextFile) return;
        var res = appRegistry.readTextFile(p);
        if (!res || !res.ok || !res.content) { syncColabProxy(); return; }
        try {
            var doc = JSON.parse(String(res.content));
            if (doc.provider) provider = String(doc.provider);
            if (doc.apiKey !== undefined) apiKey = String(doc.apiKey || "");
            if (doc.hfToken !== undefined) hfToken = String(doc.hfToken || "");
            if (doc.vertexProjectId !== undefined) vertexProjectId = String(doc.vertexProjectId || "");
            if (doc.vertexRegion) vertexRegion = String(doc.vertexRegion);
            if (doc.vertexAccessToken !== undefined) vertexAccessToken = String(doc.vertexAccessToken || "");
            if (doc.useProxy !== undefined) useProxy = Boolean(doc.useProxy);
            if (doc.proxyHost) proxyHost = String(doc.proxyHost);
            if (doc.proxyPort) proxyPort = Number(doc.proxyPort);
            if (doc.autoReprovisionOnReclaim !== undefined) autoReprovisionOnReclaim = Boolean(doc.autoReprovisionOnReclaim);
            if (doc.bootstrapEnabled !== undefined) bootstrapEnabled = Boolean(doc.bootstrapEnabled);
            if (doc.bootstrapRestartKernel !== undefined) bootstrapRestartKernel = Boolean(doc.bootstrapRestartKernel);
            if (doc.bootstrapScript !== undefined) bootstrapScript = String(doc.bootstrapScript || "");
            if (doc.lastSessionName) lastSessionName = String(doc.lastSessionName);
            if (doc.lastAccelKind) lastAccelKind = String(doc.lastAccelKind);
            if (doc.lastAccelName !== undefined) lastAccelName = String(doc.lastAccelName || "");
            if (doc.lastHighMem !== undefined) lastHighMem = Boolean(doc.lastHighMem);
            if (doc.hasSavedSessionSpec !== undefined) hasSavedSessionSpec = Boolean(doc.hasSavedSessionSpec);
            if (Array.isArray(doc.videoJobs)) videoJobs = doc.videoJobs.slice(0, 20);
        } catch (e) {}
        syncColabProxy();
    }

    function detectLocalProxy(silent) {
        if (root._unloading || !colab) return;
        var applyProxyResult = function(st) {
            if (root._unloading) return;
            var rawPorts = (st && st.openPorts && typeof st.openPorts === "object" && typeof st.openPorts.length === "number") ? st.openPorts : [];
            var list = [];
            for (var pi = 0; pi < rawPorts.length; pi++) list.push(rawPorts[pi]);
            detectedProxies = list;
            if (list.length > 0) {
                proxyHost = String(list[0].host || st.host || "127.0.0.1");
                proxyPort = Number(list[0].port || st.activePort || 7897);
                proxyStatusText = qsTr("已探测：") + String(st.source || (proxyHost + ":" + proxyPort));
                saveConfig();
                if (!silent) showToast(qsTr("已自动配置本地代理：") + proxyHost + ":" + proxyPort, false);
            } else {
                proxyStatusText = qsTr("未检测到本地代理监听");
                if (!silent) showToast(qsTr("未检测到本地代理，可直连或手动输入地址端口"), true);
            }
        };
        if (typeof colab.detectLocalProxyStatusAsync === "function") {
            colab.detectLocalProxyStatusAsync(proxyHost, proxyPort, applyProxyResult);
            return;
        }
        if (typeof colab.detectLocalProxyStatus === "function") {
            applyProxyResult(colab.detectLocalProxyStatus(proxyHost, proxyPort));
        }
    }

    function performApiCall(reqObj) {
        if (typeof appRegistry === "undefined" || !appRegistry.sendHttpRequestEx) {
            return { ok: false, statusCode: 0, error: qsTr("当前运行环境不支持扩展 HTTP 请求"), body: "" };
        }
        return appRegistry.sendHttpRequestEx(
            reqObj.method, reqObj.url, JSON.stringify(reqObj.headers || ({})),
            reqObj.body || "", 90000, activeProxyHost(), activeProxyPort()
        );
    }

    function testConnection() {
        if (!hasCredentials()) {
            showToast(provider === "vertex" ? qsTr("请先填写云项目 ID 与访问令牌") : qsTr("请先填写云端算力 API Key"), true);
            activeTab = 3;
            return;
        }
        var res = performApiCall(Helpers.buildModelsListRequest(currentCfg()));
        if (res && res.ok) {
            fetchRemoteModels();
            showToast(qsTr("云端算力接口连接成功（HTTP ") + res.statusCode + " · " + res.durationMs + "ms）", false);
        } else {
            showToast(qsTr("连接失败：") + ((res && res.error) ? res.error : ("HTTP " + (res ? res.statusCode : 0))), true);
        }
    }

    function fetchRemoteModels() {
        if (!hasCredentials()) return;
        var res = performApiCall(Helpers.buildModelsListRequest(currentCfg()));
        if (!res || !res.ok || !res.body) {
            showToast(qsTr("获取模型列表失败：") + ((res && res.error) ? res.error : ""), true);
            return;
        }
        try {
            var doc = JSON.parse(String(res.body));
            var arr = Array.isArray(doc.models) ? doc.models : [];
            var out = [];
            for (var i = 0; i < arr.length; i++) {
                var rawName = String(arr[i].name || "");
                var clean = rawName.split("/").pop();
                if (clean) out.push(clean);
            }
            remoteModels = out;
            showToast(qsTr("已获取 ") + out.length + qsTr(" 个可用云端模型"), false);
        } catch (e) {}
    }

    function fetchGcloudAccessToken() {
        if (typeof appRegistry === "undefined" || !appRegistry.runWorkspaceCommand) return;
        var res = appRegistry.runWorkspaceCommand("", "gcloud auth print-access-token", 8000);
        if (res && res.ok && String(res.stdout || "").trim().length > 10) {
            vertexAccessToken = String(res.stdout).trim();
            saveConfig();
            showToast(qsTr("已从本机云 CLI 获取访问令牌"), false);
        } else {
            showToast(qsTr("未能从本机 CLI 获取令牌，请确认已完成命令行登录授权"), true);
        }
    }

    function submitVideoJob(input) {
        if (!hasCredentials()) {
            showToast(qsTr("请先配置云端算力 API Key 或企业云凭据"), true);
            activeTab = 3;
            return;
        }
        videoSubmitting = true;
        var res = performApiCall(Helpers.buildVideoSubmitRequest(currentCfg(), input));
        videoSubmitting = false;
        if (!res || !res.ok || !res.body) {
            showToast(qsTr("提交视频生成失败：") + ((res && res.error) ? res.error : ("HTTP " + (res ? res.statusCode : 0))), true);
            return;
        }
        try {
            var doc = JSON.parse(String(res.body));
            var opName = String(doc.name || "");
            if (!opName) throw new Error(qsTr("服务端未返回 operation name"));
            var now = new Date();
            var ts = String(now.getHours()).padStart(2, "0") + ":" + String(now.getMinutes()).padStart(2, "0") + ":" + String(now.getSeconds()).padStart(2, "0");
            var job = {
                id: "veo_" + Date.now(), operationName: opName, modelId: input.modelId,
                prompt: input.prompt, aspectRatio: input.aspectRatio, durationSeconds: input.durationSeconds,
                status: "running", videoUri: "", videoBase64: "", localPath: "", error: "", createdAt: ts
            };
            videoJobs = [job].concat(videoJobs.slice(0, 19));
            saveConfig();
            showToast(qsTr("云端视频任务已提交，正在云端 GPU/TPU 集群生成…"), false);
        } catch (e) {
            showToast(qsTr("解析云端视频任务响应失败：") + String(e && e.message ? e.message : e), true);
        }
    }

    function updateJobAt(idx, patch) {
        var copy = videoJobs.slice();
        copy[idx] = Object.assign({}, copy[idx], patch);
        videoJobs = copy;
        saveConfig();
    }

    function pollSingleJob(jobId) {
        for (var i = 0; i < videoJobs.length; i++) {
            var j = videoJobs[i];
            if (j.id !== jobId) continue;
            var res = performApiCall(Helpers.buildVideoPollRequest(currentCfg(), j));
            if (!res || !res.body) return;
            var parsed = Helpers.extractVideoResult(res.body);
            if (!parsed.done) return;
            if (parsed.ok) {
                updateJobAt(i, { status: "succeeded", videoUri: parsed.videoUri, videoBase64: parsed.videoBase64, error: "" });
                showToast(qsTr("云端视频生成完成，可立即下载 MP4！"), false);
            } else {
                updateJobAt(i, { status: "failed", error: parsed.error || qsTr("生成失败") });
                showToast(qsTr("云端视频任务失败：") + (parsed.error || qsTr("生成失败")), true);
            }
            return;
        }
    }

    function pollAllPendingJobs(manual) {
        var pending = 0;
        for (var i = 0; i < videoJobs.length; i++) {
            if (videoJobs[i].status === "running") {
                pending++;
                pollSingleJob(videoJobs[i].id);
            }
        }
        if (manual && pending === 0) showToast(qsTr("当前没有运行中的视频任务"), false);
    }

    function clearFinishedJobs() {
        videoJobs = videoJobs.filter(function(j) { return j.status === "running"; });
        saveConfig();
    }

    function saveJobVideoToPath(job, urlOrPath) {
        if (!job) return;
        var res;
        if (job.videoBase64 && String(job.videoBase64).length > 0 && appRegistry.saveBase64ToFile) {
            res = appRegistry.saveBase64ToFile(urlOrPath, String(job.videoBase64));
        } else if (job.videoUri && appRegistry.downloadFileToPath) {
            res = appRegistry.downloadFileToPath(
                String(job.videoUri), urlOrPath, JSON.stringify(Helpers.authHeaders(currentCfg(), false)),
                120000, activeProxyHost(), activeProxyPort()
            );
        } else {
            showToast(qsTr("无可下载的视频数据"), true);
            return;
        }
        if (res && res.ok) {
            for (var i = 0; i < videoJobs.length; i++) {
                if (videoJobs[i].id === job.id) { updateJobAt(i, { localPath: String(res.path), videoBase64: "" }); break; }
            }
            showToast(qsTr("视频已保存：") + res.path, false);
        } else {
            showToast(qsTr("保存视频失败：") + ((res && res.message) ? res.message : ((res && res.error) || "")), true);
        }
    }

    function sendChatPrompt(modelId, userPrompt, sysPrompt, opts) {
        if (!hasCredentials()) {
            showToast(qsTr("请先配置云端算力 API Key 或企业云凭据"), true);
            activeTab = 3;
            return;
        }
        var nextMsgs = chatMessages.concat([{ role: "user", text: userPrompt, model: modelId, meta: "" }]);
        chatMessages = nextMsgs;
        llmBusy = true;
        var res = performApiCall(Helpers.buildGenerateContentRequest(currentCfg(), modelId, nextMsgs, sysPrompt, opts));
        llmBusy = false;
        var parsed = (res && res.body) ? Helpers.extractModelReply(res.body) : { ok: false, error: (res && res.error) || qsTr("请求失败") };
        if (res && res.ok && parsed.ok) {
            var u = parsed.usage || ({});
            var meta = (res.durationMs || 0) + "ms" + (u.totalTokenCount ? (" · " + u.totalTokenCount + " tokens") : "");
            chatMessages = chatMessages.concat([{ role: "assistant", text: parsed.text || qsTr("(空回复)"), model: modelId, meta: meta }]);
        } else {
            var errMsg = parsed.error || (res && res.error) || ("HTTP " + (res ? res.statusCode : 0));
            chatMessages = chatMessages.concat([{ role: "assistant", text: qsTr("[调用失败] ") + errMsg, model: modelId, meta: qsTr("错误") }]);
            showToast(errMsg, true);
        }
    }

    function runBatchPrompts(modelId, rawLines, sysPrompt, opts) {
        if (!hasCredentials()) {
            showToast(qsTr("请先配置云端算力 API Key 或企业云凭据"), true);
            activeTab = 3;
            return;
        }
        var lines = String(rawLines || "").split("\n").map(function(s) { return s.trim(); }).filter(function(s) { return s.length > 0; });
        if (lines.length === 0) return;
        llmBusy = true;
        var out = [];
        for (var i = 0; i < lines.length; i++) {
            var res = performApiCall(Helpers.buildGenerateContentRequest(currentCfg(), modelId, [{ role: "user", text: lines[i] }], sysPrompt, opts));
            var parsed = (res && res.body) ? Helpers.extractModelReply(res.body) : { ok: false, error: (res && res.error) || qsTr("请求失败") };
            var u = parsed.usage || ({});
            out.push({
                index: i + 1,
                prompt: lines[i],
                ok: Boolean(res && res.ok && parsed.ok),
                reply: parsed.text || "",
                error: parsed.error || (res && res.error) || "",
                meta: (res ? res.durationMs : 0) + "ms" + (u.totalTokenCount ? (" · " + u.totalTokenCount + " tok") : "")
            });
        }
        llmBusy = false;
        batchResults = out;
        showToast(qsTr("批量推理完成（共 ") + out.length + qsTr(" 条）"), false);
    }

    function exportBatchResults(urlOrPath) {
        if (typeof appRegistry === "undefined" || !appRegistry.writeTextFile) return;
        var isJson = String(urlOrPath).toLowerCase().endsWith(".json");
        var textOut = isJson
            ? JSON.stringify(batchResults, null, 2)
            : batchResults.map(function(r) { return "## #" + r.index + " " + r.prompt + "\n\n" + (r.ok ? r.reply : ("Error: " + r.error)) + "\n"; }).join("\n---\n\n");
        var res = appRegistry.writeTextFile(urlOrPath, textOut);
        showToast(res && res.ok ? (qsTr("已导出结果：") + res.path) : qsTr("导出失败"), !(res && res.ok));
    }

    function hasRunningJobs() {
        for (var i = 0; i < videoJobs.length; i++) if (videoJobs[i].status === "running") return true;
        return false;
    }

    Timer { id: toastTimer; interval: 4200; repeat: false; onTriggered: root.toastText = "" }
    Timer {
        id: pollTimer
        interval: 8000; repeat: true
        running: root.visible && root.hasRunningJobs()
        onTriggered: root.pollAllPendingJobs(false)
    }

    function cleanupBeforeUnload() {
        root._unloading = true;
        if (colab) {
            colab._unloading = true;
            if (typeof colab.clearPendingCallbacks === "function") colab.clearPendingCallbacks();
        }
    }

    Component.onCompleted: {
        Qt.callLater(function() {
            if (root._unloading) return;
            loadConfig();
            if (root._unloading) return;
            if (proxyStatusText === qsTr("未探测本地代理")) detectLocalProxy(true);
        });
    }
    Component.onDestruction: cleanupBeforeUnload()

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        // Row 1: Primary Navigation Bar (46px)
        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 46
            color: root.cPanel
            Rectangle { anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom; height: 1; color: root.cBorder }

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 14
                anchors.rightMargin: 14
                spacing: 8

                Label {
                    text: qsTr("云端算力工坊")
                    color: root.cText
                    font.pixelSize: 14
                    font.bold: true
                    Layout.rightMargin: 4
                }

                GComputeButton {
                    ctx: root; compact: true
                    text: qsTr("🎬 视频/图像")
                    variant: (root.activeTab === 0 && root.colabSubMode === 0) ? "primary" : "ghost"
                    onClicked: { root.activeTab = 0; root.colabSubMode = 0; }
                }
                GComputeButton {
                    ctx: root; compact: true
                    text: qsTr("🧠 大模型")
                    variant: (root.activeTab === 0 && root.colabSubMode === 1) ? "primary" : "ghost"
                    onClicked: { root.activeTab = 0; root.colabSubMode = 1; }
                }
                GComputeButton {
                    ctx: root; compact: true
                    text: (colabTabView.gatewayInfo && colabTabView.gatewayInfo.running)
                        ? qsTr("🟢 共享 API")
                        : qsTr("🔌 共享 API")
                    variant: (root.activeTab === 0 && root.colabSubMode === 2) ? "primary" : "ghost"
                    onClicked: { root.activeTab = 0; root.colabSubMode = 2; }
                }
                GComputeButton {
                    ctx: root; compact: true
                    text: qsTr("💻 脚本文件")
                    variant: (root.activeTab === 0 && root.colabSubMode === 3) ? "primary" : "ghost"
                    onClicked: { root.activeTab = 0; root.colabSubMode = 3; }
                }

                Item { Layout.fillWidth: true }

                GComputeButton {
                    id: googleApiBtn
                    ctx: root; compact: true
                    variant: (root.activeTab === 1 || root.activeTab === 2) ? "primary" : "ghost"
                    text: root.activeTab === 1
                        ? qsTr("☁️ 视频 API ▾")
                        : (root.activeTab === 2 ? qsTr("☁️ 模型 API ▾") : qsTr("☁️ 云端 API ▾"))
                    onClicked: googleApiPopup.open()
                }

                Rectangle {
                    id: settingsBtn
                    radius: 7
                    implicitHeight: 28
                    implicitWidth: settingsBtnRow.implicitWidth + 18
                    color: root.activeTab === 3
                        ? root.cAccentSoft
                        : (settingsMouse.containsMouse ? root.cHover : "transparent")
                    border.width: (root.activeTab === 3 || settingsMouse.containsMouse) ? 1 : 0
                    border.color: root.activeTab === 3 ? root.cAccent : root.cBorderStrong

                    RowLayout {
                        id: settingsBtnRow
                        anchors.centerIn: parent
                        spacing: 6
                        Rectangle {
                            Layout.preferredWidth: 7
                            Layout.preferredHeight: 7
                            radius: 4
                            color: root.useProxy ? root.cSuccess : root.cMuted
                        }
                        Label {
                            text: qsTr("⚙ 设置")
                            color: root.activeTab === 3 ? root.cAccent : root.cText
                            font.pixelSize: 11
                            font.weight: root.activeTab === 3 ? Font.Bold : Font.Medium
                        }
                    }
                    MouseArea {
                        id: settingsMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: root.activeTab = 3
                    }
                    ToolTip.visible: settingsMouse.containsMouse
                    ToolTip.delay: 450
                    ToolTip.text: root.useProxy
                        ? (qsTr("代理已开启：") + root.proxyHost + ":" + root.proxyPort)
                        : qsTr("当前为直连模式 · 点击管理设置")
                }
            }

            Popup {
                id: googleApiPopup
                parent: googleApiBtn
                y: googleApiBtn.height + 6
                x: Math.min(0, googleApiBtn.width - width)
                width: 236
                padding: 8
                closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutsideParent
                background: Rectangle {
                    radius: 10
                    color: root.cCard
                    border.width: 1
                    border.color: root.cBorderStrong
                }
                contentItem: ColumnLayout {
                    spacing: 4
                    Label {
                        text: qsTr("云端 API 模式（需 API Key）")
                        color: root.cMuted
                        font.pixelSize: 10
                        font.bold: true
                        Layout.leftMargin: 6
                        Layout.bottomMargin: 2
                    }
                    GComputeButton {
                        ctx: root; compact: true
                        Layout.fillWidth: true
                        variant: root.activeTab === 1 ? "primary" : "ghost"
                        text: qsTr("🎬 云端视频生成 API")
                        onClicked: { root.activeTab = 1; googleApiPopup.close(); }
                    }
                    GComputeButton {
                        ctx: root; compact: true
                        Layout.fillWidth: true
                        variant: root.activeTab === 2 ? "primary" : "ghost"
                        text: qsTr("🤖 云端模型推理 API")
                        onClicked: { root.activeTab = 2; googleApiPopup.close(); }
                    }
                    Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: root.cBorder; Layout.topMargin: 2; Layout.bottomMargin: 2 }
                    RowLayout {
                        Layout.fillWidth: true
                        Layout.leftMargin: 6
                        Layout.rightMargin: 4
                        spacing: 6
                        Rectangle {
                            Layout.preferredWidth: 7
                            Layout.preferredHeight: 7
                            radius: 4
                            color: root.hasCredentials() ? root.cSuccess : root.cDanger
                        }
                        Label {
                            Layout.fillWidth: true
                            elide: Text.ElideRight
                            font.pixelSize: 10
                            color: root.hasCredentials() ? root.cTextSec : root.cDanger
                            text: root.hasCredentials()
                                ? (root.provider === "vertex" ? "Vertex AI" : "AI Studio")
                                : qsTr("API 凭据未配置")
                        }
                        GComputeButton {
                            ctx: root; compact: true; variant: "ghost"
                            text: qsTr("配置")
                            onClicked: { root.activeTab = 3; googleApiPopup.close(); }
                        }
                    }
                }
            }
        }

        // Toast Banner
        Rectangle {
            visible: root.toastText.length > 0
            Layout.fillWidth: true
            Layout.preferredHeight: visible ? 36 : 0
            Layout.minimumHeight: visible ? 36 : 0
            Layout.maximumHeight: visible ? 36 : 0
            clip: true
            color: root.toastIsError ? root.cDangerSoft : root.cSuccessSoft
            Rectangle { anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom; height: 1; color: root.cBorder }
            RowLayout {
                anchors.fill: parent; anchors.leftMargin: 16; anchors.rightMargin: 16; spacing: 8
                Label { text: root.toastText; color: root.toastIsError ? root.cDanger : root.cSuccess; font.pixelSize: 12; font.bold: true; elide: Text.ElideRight; Layout.fillWidth: true }
                GComputeButton { ctx: root; compact: true; variant: "ghost"; text: "✕"; onClicked: root.toastText = "" }
            }
        }

        GComputeColabTab { id: colabTabView; ctx: root }
        GComputeVideoTab { ctx: root }
        GComputeModelTab { ctx: root }
        GComputeComputeTab { ctx: root }
    }
}
