import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "AiZoneHelpers.js" as Helpers

Rectangle {
    id: zone

    readonly property bool hasAutomationSuite: typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasAutomationSuite !== false
    property bool open: false
    property bool aiSandboxWarm: false
    property bool aiBrowserKeepAlive: false
    property bool signedIn: false
    property bool overlayOpen: false
    property bool aiPaused: false
    property bool aiStopped: false
    property int activeTab: 0 // 0: AI 操作画布(独立浏览器/子应用), 1: 自动化模块(步骤台 / 自动化浏览器), 2: 操作记录, 3: 高级调试
    property bool automationBrowserOpen: false
    property string activeWorkspaceAppId: "__overview__"
    property string lastActionBanner: ""
    property string lastActionTool: ""
    property double lastActionAt: 0
    property var lastAppInvoke: null

    // Live automation status synced by AiZoneAutomationTab
    property bool automationOnline: false
    property int automationEpisodeCount: 0
    property int automationPendingCount: 0
    property bool automationTakeoverActive: false

    // Activity log state synced with mcp.activity.read
    property var entries: []
    property string permissionMode: "approve_actions"
    property double activeAt: 0
    property double nowTickMs: Date.now()
    property string activityReqId: ""
    property string controlReqId: ""

    // Manual sandbox app controller state
    property var installedApps: []
    property string selectedSandboxAppId: ""
    property string selectedSandboxActionId: ""
    property string sandboxActionArgs: "{}"
    property string sandboxActionResult: ""
    property bool sandboxActionError: false

    readonly property bool working: activeAt > 0 && (nowTickMs - activeAt < 4000)

    onActiveAtChanged: nowTickMs = Date.now()

    Timer {
        id: workingDecayTimer
        interval: 1500
        repeat: true
        running: zone.open && zone.activeAt > 0 && zone.working
        onTriggered: zone.nowTickMs = Date.now()
    }
    readonly property var currentWorkspaceApp: workspaceAppById(activeWorkspaceAppId)
    readonly property bool currentWorkspaceIsBrowser: isBrowserWorkspaceApp(currentWorkspaceApp)
    readonly property var browserWorkspaceApp: findBrowserWorkspaceApp()
    readonly property string browserLiveQmlEntry: (browserWorkspaceApp
        && String(browserWorkspaceApp.displayMode || "") === "qml"
        && browserWorkspaceApp.entryUrl)
        ? String(browserWorkspaceApp.entryUrl)
        : ""
    readonly property string currentLiveQmlEntry: (currentWorkspaceApp
        && String(currentWorkspaceApp.displayMode || "") === "qml"
        && currentWorkspaceApp.entryUrl)
        ? String(currentWorkspaceApp.entryUrl)
        : ""
    readonly property bool showingAutomationBrowser: activeTab === 1 && automationBrowserOpen
    readonly property bool showingBrowserStage: (activeTab === 0 && currentWorkspaceIsBrowser) || showingAutomationBrowser

    signal closeRequested()
    signal openAppInMainRequested(var appData)
    signal openAdminApprovalsRequested()
    signal bindEmailRequested(string reason)
    signal notifyRequested(string message)

    visible: open
    clip: true
    color: themeManager.colors.surface

    function isBrowserWorkspaceApp(appMeta) {
        if (!appMeta) return false;
        var idLower = String(appMeta.id || "").toLowerCase();
        var catLower = String(appMeta.category || "").toLowerCase();
        return idLower === "mipo.chromium" || idLower === "mipo.browser" || catLower === "browser";
    }

    function findBrowserWorkspaceApp() {
        for (var i = 0; i < installedApps.length; i++) {
            if (isBrowserWorkspaceApp(installedApps[i])) return installedApps[i];
        }
        if (typeof appRegistry !== "undefined" && appRegistry && typeof appRegistry.appById === "function") {
            var ids = ["mipo.chromium", "mipo.browser"];
            for (var j = 0; j < ids.length; j++) {
                var app = appRegistry.appById(ids[j]);
                if (app && app.id && app.enabled !== false) return app;
            }
        }
        return null;
    }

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

    function ensureBrowserStageVisible(forAutomation) {
        var bApp = findBrowserWorkspaceApp();
        if (!bApp || !bApp.id) return false;
        var bid = String(bApp.id);
        zone.activeWorkspaceAppId = bid;
        zone.aiBrowserKeepAlive = true;
        zone.aiSandboxWarm = true;
        zone.selectSandboxApp(bid);
        if (forAutomation === true) {
            zone.activeTab = 1;
            zone.automationBrowserOpen = true;
        } else {
            zone.activeTab = 0;
        }
        return true;
    }

    function openAutomationConsole() {
        zone.activeTab = 1;
        zone.automationBrowserOpen = false;
    }

    function openAutomationBrowser() {
        return ensureBrowserStageVisible(true);
    }

    function syncAllBrowserVisibility() {
        if (workspaceTab && typeof workspaceTab.syncAllBrowserVisibility === "function") {
            workspaceTab.syncAllBrowserVisibility();
        }
    }

    function prepareBackgroundWorkspaceApp(appId) {
        var target = String(appId || "");
        if (!target || target === "__overview__") return;
        refreshInstalledApps();
        var meta = workspaceAppById(target);
        if (meta === null) return;
        zone.activeTab = 0;
        zone.activeWorkspaceAppId = target;
        zone.selectSandboxApp(target);
        zone.aiSandboxWarm = true;
        if (zone.isBrowserWorkspaceApp(meta)) zone.aiBrowserKeepAlive = true;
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
            if (zone.isBrowserWorkspaceApp(zone.workspaceAppById(target))) {
                zone.aiBrowserKeepAlive = true;
                zone.aiSandboxWarm = true;
            }
        } else if (!zone.aiBrowserKeepAlive) {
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
        if (aiBrowserKeepAlive && findBrowserWorkspaceApp() === null) {
            aiBrowserKeepAlive = false;
        }
        if (open && activeWorkspaceAppId === "__overview__") {
            var bApp = findBrowserWorkspaceApp();
            if (bApp && bApp.id) {
                activeWorkspaceAppId = String(bApp.id);
                aiBrowserKeepAlive = true;
                aiSandboxWarm = true;
            }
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
        var tool = String(toolName || "");
        lastActionTool = tool;
        lastActionBanner = String(summaryText || tool);
        lastActionAt = Date.now();
        if (appInvokePayload) {
            lastAppInvoke = appInvokePayload;
            if (appInvokePayload.appId) {
                var targetId = String(appInvokePayload.appId);
                refreshInstalledApps();
                var invokedMeta = workspaceAppById(targetId);
                if (invokedMeta !== null) {
                    zone.activeWorkspaceAppId = targetId;
                    zone.selectSandboxApp(targetId);
                    zone.aiSandboxWarm = true;
                    if (zone.isBrowserWorkspaceApp(invokedMeta)) zone.aiBrowserKeepAlive = true;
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
            if (activeWorkspaceAppId === "__overview__") ensureBrowserStageVisible(false);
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

        // Clean Module Navigation Bar: AI 操作画布 | 自动化 (independent peer modules, each with its own full-width browser view!)
        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 42
            color: themeManager.colors.surface

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 14
                anchors.rightMargin: 14
                spacing: 10

                MipoIconTabStrip {
                    activeKey: zone.activeTab
                    items: {
                        var list = [
                            {
                                key: 0,
                                icon: "globe",
                                label: qsTr("AI 操作画布"),
                                group: "primary"
                            }
                        ];
                        if (zone.hasAutomationSuite) {
                            list.push({
                                key: 1,
                                icon: "sparkles",
                                label: qsTr("自动化"),
                                badge: zone.automationTakeoverActive ? "!" : "",
                                badgeDot: zone.automationTakeoverActive || zone.automationPendingCount > 0,
                                group: "primary"
                            });
                        }
                        list.push({
                            key: 2,
                            icon: "history",
                            label: qsTr("操作记录"),
                            badge: zone.entries.length > 0 ? String(zone.entries.length) : "",
                            badgeDot: zone.entries.length > 0,
                            group: "tools"
                        });
                        list.push({
                            key: 3,
                            icon: "bolt",
                            label: qsTr("高级调试"),
                            group: "tools"
                        });
                        return list;
                    }
                    onItemSelected: function(key) {
                        var tabIdx = Number(key);
                        zone.activeTab = tabIdx;
                        if (tabIdx === 2) zone.refreshActivity();
                    }
                }

                // Inline sub-switcher ONLY when inside the Automation module (lets user switch cleanly between Steps & Automation Browser at full width!)
                RowLayout {
                    visible: zone.hasAutomationSuite && zone.activeTab === 1
                    spacing: 4

                    Rectangle { width: 1; height: 16; color: themeManager.colors.border }

                    MipoButton {
                        implicitHeight: 26
                        leftPadding: 10
                        rightPadding: 10
                        font.pixelSize: 11
                        highlighted: !zone.automationBrowserOpen
                        text: qsTr("步骤控制台")
                        onClicked: zone.automationBrowserOpen = false
                    }

                    MipoButton {
                        implicitHeight: 26
                        leftPadding: 10
                        rightPadding: 10
                        font.pixelSize: 11
                        iconName: "globe"
                        iconSize: 12
                        highlighted: zone.automationBrowserOpen
                        variant: zone.automationBrowserOpen ? "primary" : ""
                        text: qsTr("自动化浏览器")
                        onClicked: zone.openAutomationBrowser()
                    }
                }

                Item { Layout.fillWidth: true }

                // Direct jump to Admin Automation Approvals (Official only)
                MipoButton {
                    visible: zone.hasAutomationSuite
                    implicitHeight: 28
                    leftPadding: 10
                    rightPadding: 10
                    font.pixelSize: 12
                    iconName: "checkbox"
                    iconSize: 13
                    highlighted: zone.automationPendingCount > 0
                    variant: zone.automationPendingCount > 0 ? "primary" : ""
                    text: zone.automationPendingCount > 0
                        ? (qsTr("后台审批 (") + zone.automationPendingCount + ")")
                        : qsTr("后台审批")
                    onClicked: zone.openAdminApprovalsRequested()
                }

                MipoBadge {
                    text: zone.aiStopped
                        ? qsTr("已停止")
                        : (zone.aiPaused ? qsTr("已暂停") : (zone.working ? qsTr("AI 操作中") : qsTr("已就绪")))
                    tone: zone.aiStopped || zone.aiPaused ? "warning" : (zone.working ? "accent" : "success")
                    dot: true
                    compact: true
                }
            }

            Rectangle {
                anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom
                height: 1; color: themeManager.colors.border
            }
        }

        // Full-Width Content Stage (Zero cramped sidebar — every module & browser gets 100% width!)
        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true

            // Shared Full-Width Live Workspace & Dual-Context Browser Stage
            // Active when on Tab 0 (AI 操作画布) OR Tab 1 -> 自动化浏览器
            AiZoneWorkspaceTab {
                id: workspaceTab
                anchors.fill: parent
                zone: zone
                automationTabRef: automationTabLoader.item
                visible: zone.activeTab === 0 || zone.showingAutomationBrowser
            }

            // Tab 1 (Console Mode): Spacious Full-Width Automation Module (Official only)
            Loader {
                id: automationTabLoader
                anchors.fill: parent
                active: zone.hasAutomationSuite
                visible: zone.hasAutomationSuite && zone.activeTab === 1 && !zone.automationBrowserOpen
                source: active ? "AiZoneAutomationTab.qml" : ""
                onLoaded: {
                    if (item) item.zone = zone;
                }
            }

            // Tab 2: Activity Log
            AiZoneActivityTab {
                anchors.fill: parent
                zone: zone
                visible: zone.activeTab === 2
            }

            // Tab 3: Developer Sandbox Debug
            AiZoneSandboxTab {
                anchors.fill: parent
                zone: zone
                visible: zone.activeTab === 3
            }
        }
    }
}
