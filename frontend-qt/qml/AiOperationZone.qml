import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "AiZoneHelpers.js" as Helpers

Rectangle {
    id: zone

    property bool open: false
    property bool aiSandboxWarm: false
    property bool signedIn: false
    property bool overlayOpen: false
    property bool aiPaused: false
    property bool aiStopped: false
    property int activeTab: 0 // 0: AI 实时工作区, 1: 指令与沙箱调试, 2: 操作记录
    property string activeWorkspaceAppId: "__overview__"
    property string lastActionBanner: ""
    property string lastActionTool: ""
    property double lastActionAt: 0
    property var lastAppInvoke: null

    // Activity log state synced with mcp.activity.read
    property var entries: []
    property string permissionMode: "approve_actions"
    property double activeAt: 0
    property string activityReqId: ""
    property string controlReqId: ""

    // Manual sandbox app controller state
    property var installedApps: []
    property string selectedSandboxAppId: ""
    property string selectedSandboxActionId: ""
    property string sandboxActionArgs: "{}"
    property string sandboxActionResult: ""
    property bool sandboxActionError: false

    readonly property bool working: activeAt > 0 && (Date.now() - activeAt < 4000)
    readonly property var currentWorkspaceApp: workspaceAppById(activeWorkspaceAppId)
    readonly property string currentLiveQmlEntry: (currentWorkspaceApp
        && String(currentWorkspaceApp.displayMode || "") === "qml"
        && currentWorkspaceApp.entryUrl)
        ? String(currentWorkspaceApp.entryUrl)
        : ""

    signal closeRequested()
    signal openAppInMainRequested(var appData)
    signal bindEmailRequested(string reason)
    signal notifyRequested(string message)

    visible: open
    clip: true
    color: themeManager.colors.surface

    function workspaceAppById(appId) {
        var target = String(appId || "");
        if (!target || target === "__overview__") return null;
        for (var i = 0; i < installedApps.length; i++) {
            if (String(installedApps[i].id || "") === target) return installedApps[i];
        }
        if (typeof appRegistry !== "undefined" && appRegistry) {
            var direct = appRegistry.appById(target);
            if (direct && direct.id) return direct;
        }
        return null;
    }

    function prepareBackgroundWorkspaceApp(appId) {
        var target = String(appId || "");
        if (!target || target === "__overview__") return;
        refreshInstalledApps();
        if (workspaceAppById(target) === null) return;
        zone.activeTab = 0;
        zone.activeWorkspaceAppId = target;
        zone.selectSandboxApp(target);
        zone.aiSandboxWarm = true;
    }

    function entriesForApp(appId) {
        var target = String(appId || "");
        if (!target || !entries || typeof entries.length !== "number") return [];
        var appMeta = workspaceAppById(target);
        var aliases = (appMeta && Array.isArray(appMeta.aliases)) ? appMeta.aliases : [];
        var toolPrefixes = (appMeta && Array.isArray(appMeta.toolPrefixes)) ? appMeta.toolPrefixes : [];
        var isBrowserCat = appMeta && String(appMeta.category || "").toLowerCase() === "browser";
        var out = [];
        for (var i = 0; i < entries.length; i++) {
            var e = entries[i];
            if (!e) continue;
            var d = e.detail || ({});
            var entryApp = String(d.app_id || e.host || "");
            var toolName = String(e.toolName || "");
            var matchesAlias = aliases.indexOf(entryApp) >= 0;
            var matchesPrefix = false;
            for (var p = 0; p < toolPrefixes.length; p++) {
                if (toolPrefixes[p] && toolName.indexOf(String(toolPrefixes[p])) === 0) {
                    matchesPrefix = true;
                    break;
                }
            }
            var isTarget = entryApp === target
                || matchesAlias
                || matchesPrefix
                || (isBrowserCat && (entryApp === "mipo.browser" || toolName.indexOf("browser.") === 0));
            if (isTarget) out.push(e);
        }
        return out;
    }

    function switchToWorkspaceApp(appId) {
        var target = String(appId || "__overview__");
        zone.activeTab = 0;
        zone.activeWorkspaceAppId = target;
        if (target !== "__overview__") {
            zone.selectSandboxApp(target);
        } else {
            zone.aiSandboxWarm = false;
        }
    }

    function latestWorkspaceTargetAppId() {
        if (zone.lastAppInvoke && zone.lastAppInvoke.appId && zone.workspaceAppById(String(zone.lastAppInvoke.appId)) !== null) {
            return String(zone.lastAppInvoke.appId);
        }
        if (zone.entries && zone.entries.length > 0) {
            var first = zone.entries[0];
            if (first && first.detail && first.detail.app_id && zone.workspaceAppById(String(first.detail.app_id)) !== null) {
                return String(first.detail.app_id);
            }
        }
        return "";
    }

    function refreshActivity() {
        if (typeof memoryBridge === "undefined" || !memoryBridge || !memoryBridge.ready) return;
        activityReqId = memoryBridge.call("mcp.activity.read", {});
    }

    function sendControl(action, extra) {
        if (typeof memoryBridge === "undefined" || !memoryBridge || !memoryBridge.ready) return;
        var payload = Object.assign({ action: action }, extra || ({}));
        controlReqId = memoryBridge.call("mcp.activity.control", payload);
    }

    property string _installedAppsSig: ""

    function refreshInstalledApps() {
        var raw = appRegistry.listInstalledApps();
        var list = [];
        var sigParts = [];
        if (raw && typeof raw === "object" && typeof raw.length === "number") {
            for (var i = 0; i < raw.length; i++) {
                var a = raw[i];
                if (a && a.id && String(a.id) !== "mipo.memory" && a.enabled !== false) {
                    var copy = Object.assign({}, a);
                    list.push(copy);
                    sigParts.push([
                        String(copy.id || ""),
                        String(copy.name || ""),
                        String(copy.version || ""),
                        String(copy.displayMode || ""),
                        String(copy.entryUrl || "")
                    ].join("|"));
                }
            }
        }
        var nextSig = sigParts.join(";;");
        if (nextSig !== _installedAppsSig) {
            _installedAppsSig = nextSig;
            installedApps = list;
        }
        if (selectedSandboxAppId.length === 0 && list.length > 0) {
            selectSandboxApp(String(list[0].id));
        }
        if (activeWorkspaceAppId !== "__overview__" && workspaceAppById(activeWorkspaceAppId) === null) {
            activeWorkspaceAppId = "__overview__";
        }
    }

    function currentSandboxApp() {
        for (var i = 0; i < installedApps.length; i++) {
            if (String(installedApps[i].id || "") === selectedSandboxAppId) return installedApps[i];
        }
        return null;
    }

    function currentSandboxActions() {
        var app = currentSandboxApp();
        var raw = app && app.automation ? app.automation.actions : null;
        if (!raw || typeof raw !== "object" || typeof raw.length !== "number") return [];
        var out = [];
        for (var i = 0; i < raw.length; i++) out.push(raw[i]);
        return out;
    }

    function selectSandboxApp(appId) {
        selectedSandboxAppId = String(appId || "");
        sandboxActionResult = "";
        sandboxActionError = false;
        var actions = currentSandboxActions();
        selectedSandboxActionId = actions.length > 0 ? String(actions[0].id || "") : "";
        sandboxActionArgs = "{}";
    }

    function executeSandboxAppAction() {
        if (!selectedSandboxAppId || !selectedSandboxActionId) return;
        var parsed = {};
        try {
            parsed = sandboxActionArgs.trim().length > 0 ? JSON.parse(sandboxActionArgs) : {};
        } catch (e) {
            sandboxActionError = true;
            sandboxActionResult = qsTr("JSON 参数格式错误：") + e.message;
            return;
        }
        var res = appRegistry.invokeAppAction(selectedSandboxAppId, selectedSandboxActionId, parsed);
        sandboxActionError = res.ok !== true;
        var formatted = "";
        try {
            formatted = JSON.stringify(res, null, 2);
        } catch (err) {
            formatted = String(res.message || res.ok);
        }
        sandboxActionResult = formatted;
        lastAppInvoke = {
            appId: selectedSandboxAppId,
            action: selectedSandboxActionId,
            ok: res.ok === true,
            argsText: sandboxActionArgs,
            resultText: formatted
        };
        lastActionTool = "apps.invoke";
        lastActionBanner = qsTr("工作区沙箱执行 · ") + selectedSandboxAppId + " · " + selectedSandboxActionId;
        lastActionAt = Date.now();
    }

    function recordExternalAiAction(toolName, summaryText, appInvokePayload) {
        lastActionTool = String(toolName || "");
        lastActionBanner = String(summaryText || toolName || "");
        lastActionAt = Date.now();
        if (appInvokePayload) {
            lastAppInvoke = appInvokePayload;
            if (appInvokePayload.appId) {
                var targetId = String(appInvokePayload.appId);
                refreshInstalledApps();
                if (workspaceAppById(targetId) !== null) {
                    zone.activeTab = 0;
                    zone.activeWorkspaceAppId = targetId;
                    zone.selectSandboxApp(targetId);
                    zone.aiSandboxWarm = true;
                }
            }
        }
        refreshActivity();
    }

    function formatTime(value) { return Helpers.formatTime(value); }
    function appCategoryLabel(appData) { return Helpers.appCategoryLabel(appData); }
    function entryTitle(entry) { return Helpers.entryTitle(entry); }

    Component.onCompleted: {
        refreshInstalledApps();
        Qt.callLater(refreshActivity);
    }

    onOpenChanged: {
        if (open) {
            refreshInstalledApps();
            refreshActivity();
        }
    }

    Timer {
        interval: 2200
        repeat: true
        running: zone.open && typeof windowController !== "undefined" && windowController && windowController.autoRefreshEnabled === true
        onTriggered: zone.refreshActivity()
    }

    Connections {
        target: appRegistry
        function onAppsChanged() { zone.refreshInstalledApps(); }
    }

    Connections {
        target: typeof memoryBridge !== "undefined" ? memoryBridge : null
        function onReadyChanged() {
            if (memoryBridge.ready) zone.refreshActivity();
        }
        function onReply(id, method, result) {
            if ((method === "mcp.activity.read" || method === "mcp.activity.control" || method === "mcp.activity.record") && result) {
                if (result.paused !== undefined) zone.aiPaused = result.paused === true;
                if (result.stopped !== undefined) zone.aiStopped = result.stopped === true;
                if (result.activeAt !== undefined) zone.activeAt = Number(result.activeAt || 0);
                if (result.permissionMode) zone.permissionMode = String(result.permissionMode);
                if (result.entries) zone.entries = result.entries;
            }
        }
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        // 1. Dedicated AI Workspace Top Header
        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 48
            color: themeManager.colors.surfaceElevated

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 12
                anchors.rightMargin: 10
                spacing: 8

                Rectangle {
                    Layout.preferredWidth: 28; Layout.preferredHeight: 28; radius: 8
                    color: zone.aiPaused || zone.aiStopped
                        ? Qt.alpha(themeManager.colors.warning, 0.16)
                        : themeManager.colors.accentSurface
                    border.color: zone.aiPaused || zone.aiStopped
                        ? themeManager.colors.warning
                        : themeManager.colors.accentBorder
                    border.width: 1
                    Icon {
                        anchors.centerIn: parent
                        name: "agent"
                        size: 16
                        color: zone.aiPaused || zone.aiStopped ? themeManager.colors.warning : themeManager.colors.accent
                    }
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 1
                    RowLayout {
                        spacing: 6
                        Label {
                            text: qsTr("AI 独立工作区")
                            color: themeManager.colors.text
                            font.pixelSize: 13
                            font.bold: true
                        }
                        MipoBadge {
                            text: zone.aiStopped
                                ? qsTr("已停止")
                                : (zone.aiPaused ? qsTr("已暂停") : (zone.working ? qsTr("AI 操作中…") : qsTr("多应用沙箱就绪")))
                            tone: zone.aiStopped || zone.aiPaused ? "warning" : (zone.working ? "accent" : "success")
                            dot: true
                            compact: true
                        }
                    }
                    Label {
                        text: qsTr("展示并隔离 AI 对记忆、原生应用与浏览器的实时操作 · 不干扰主工作区，您可随时接管协同")
                        color: themeManager.colors.muted
                        font.pixelSize: 10
                        elide: Text.ElideRight
                        Layout.fillWidth: true
                    }
                }

                MipoButton {
                    implicitHeight: 26; leftPadding: 8; rightPadding: 8
                    variant: zone.aiPaused ? "primary" : ""
                    text: zone.aiPaused ? qsTr("继续 AI") : qsTr("暂停 AI")
                    onClicked: zone.sendControl(zone.aiPaused ? "resume" : "pause")
                }

                MipoButton {
                    implicitHeight: 26; leftPadding: 8; rightPadding: 8
                    variant: "danger"
                    enabled: !zone.aiStopped
                    text: qsTr("停止")
                    onClicked: zone.sendControl("stop")
                }

                MipoButton {
                    implicitHeight: 28; leftPadding: 9; rightPadding: 9
                    iconName: "fullscreen"
                    highlighted: windowController.fullScreen
                    text: windowController.fullScreen ? qsTr("退出全屏") : qsTr("全屏")
                    onClicked: {
                        var w = ApplicationWindow.window;
                        if (w) windowController.toggleFullScreen(w);
                    }
                }

                MipoButton {
                    implicitHeight: 28; leftPadding: 10; rightPadding: 10; flat: true
                    iconName: "back"
                    text: qsTr("返回工作区")
                    onClicked: zone.closeRequested()
                }
            }

            Rectangle {
                anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom
                height: 1; color: themeManager.colors.border
            }
        }

        // 2. Mode Switcher Tabs (Scheme 3: active expands text, inactive distinct icons + tooltip)
        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 40
            color: themeManager.colors.surface

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 14
                anchors.rightMargin: 14
                spacing: 8

                MipoIconTabStrip {
                    activeKey: zone.activeTab
                    items: [
                        { key: 0, icon: "layers", label: qsTr("AI 实时工作区") },
                        { key: 1, icon: "bolt", label: qsTr("指令与沙箱调试") },
                        { key: 2, icon: "history", label: qsTr("操作记录"), badge: zone.entries.length, badgeDot: zone.entries.length > 0 }
                    ]
                    onItemSelected: function(key) {
                        var tabIdx = Number(key);
                        zone.activeTab = tabIdx;
                        if (tabIdx === 2) zone.refreshActivity();
                    }
                }

                Item { Layout.fillWidth: true }
            }

            Rectangle {
                anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom
                height: 1; color: themeManager.colors.border
            }
        }

        // 3. Main Interactive AI Workspace Content Area
        StackLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            currentIndex: zone.activeTab

            AiZoneWorkspaceTab { id: workspaceTab; zone: zone }
            AiZoneSandboxTab { zone: zone }
            AiZoneActivityTab { zone: zone }
        }

        // 4. Persistent Bottom Live Action Feed Strip
        Rectangle {
            visible: zone.activeTab !== 2
            Layout.fillWidth: true
            Layout.preferredHeight: 54
            color: themeManager.colors.chrome

            Rectangle {
                anchors.left: parent.left; anchors.right: parent.right; anchors.top: parent.top
                height: 1; color: themeManager.colors.border
            }

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 12
                anchors.rightMargin: 10
                spacing: 8

                Rectangle {
                    Layout.preferredWidth: 22; Layout.preferredHeight: 22; radius: 6
                    color: themeManager.colors.accentSurface
                    Icon { anchors.centerIn: parent; name: "bolt"; size: 13; color: themeManager.colors.accent }
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2
                    Label {
                        Layout.fillWidth: true; elide: Text.ElideRight; font.pixelSize: 11; font.weight: Font.DemiBold
                        color: themeManager.colors.text
                        text: zone.entries.length > 0
                            ? (qsTr("最近 AI 操作：") + zone.entryTitle(zone.entries[0]))
                            : (zone.lastActionBanner.length > 0
                                ? (qsTr("最近 AI 操作：") + zone.lastActionBanner)
                                : qsTr("最近 AI 操作：尚无操作 · 支持记忆、内置浏览器及全部已安装应用"))
                    }
                    Label {
                        Layout.fillWidth: true; elide: Text.ElideRight; font.pixelSize: 10
                        color: themeManager.colors.muted
                        text: zone.entries.length > 0
                            ? ([zone.formatTime(zone.entries[0].timestamp), zone.entries[0].host || "", (zone.entries[0].durationMs || 0) + " ms"].filter(Boolean).join(" · "))
                            : qsTr("可在上方选择「工作区总览」或任意应用实时查看与协同操作")
                    }
                }

                MipoButton {
                    implicitHeight: 26; leftPadding: 8; rightPadding: 8; flat: true
                    text: qsTr("全部记录 (") + zone.entries.length + ")"
                    onClicked: {
                        zone.activeTab = 2;
                        zone.refreshActivity();
                    }
                }
            }
        }
    }
}
