import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Window 6.8
import QtQuick.Effects
import Qt.labs.platform as Platform
import Mipo.Ai 1.0
import "GraphData.js" as GraphData
import "GraphLoad.js" as GraphLoad
import "MemoryState.js" as MemoryState
import "PagedRequests.js" as PagedRequests
import "RecordQueries.js" as RecordQueries
import "MainReplyHandler.js" as MainReplyHandler
import "MainActions.js" as MainActions
import "MainSession.js" as MainSession
import "MainHelpers.js" as MainHelpers
import "PageLoadState.js" as PageLoadState

ApplicationWindow {
    id: window
    width: 1280
    height: 820
    minimumWidth: 960
    minimumHeight: 620
    visible: !startInTray && !startMinimized
    title: {
        var embeddedName = (window.activeEmbeddedApp && window.activeEmbeddedApp.name) ? String(window.activeEmbeddedApp.name) : "";
        if (window.standaloneMode) {
            var baseName = embeddedName || window.standaloneAppId;
            return baseName.indexOf("MIPO") === 0 ? baseName : ("MIPO " + baseName);
        }
        if (window.activeApp === "embedded" && embeddedName.length > 0) {
            return embeddedName + " · MIPO";
        }
        return localeManager.catalog["app.title"] || qsTr("MIPO HUB · 自动化平台");
    }
    flags: Qt.FramelessWindowHint | Qt.Window
    color: themeManager.colors.canvas
    readonly property bool isOfflineEdition: typeof mipoOfflineEdition === "boolean" ? mipoOfflineEdition : false
    readonly property string standaloneAppId: typeof mipoStandaloneAppId === "string" ? mipoStandaloneAppId : ""
    readonly property bool standaloneMode: standaloneAppId.length > 0
    readonly property bool standaloneHasCustomIcon: standaloneMode
        && Boolean(activeEmbeddedApp && activeEmbeddedApp.standaloneShortcutCreated)
    property bool standaloneMinimizedInTray: false
    readonly property string standaloneDisplayName: (activeEmbeddedApp && activeEmbeddedApp.name)
        ? String(activeEmbeddedApp.name)
        : (standaloneAppId || "MIPO HUB")
    readonly property string standaloneRawIconPath: typeof mipoStandaloneIconPath === "string" ? mipoStandaloneIconPath : ""
    readonly property string standaloneTrayIconUrl: {
        var raw = String(standaloneRawIconPath || "").trim();
        if (!raw) return "";
        if (raw.indexOf("file://") === 0 || raw.indexOf("qrc:/") === 0) return raw;
        var norm = raw.replace(/\\/g, "/");
        return (norm.indexOf("/") === 0 ? "file://" : "file:///") + norm;
    }
    readonly property bool forceMemoryHome: typeof mipoForceMemoryHome === "boolean" ? mipoForceMemoryHome : false
    readonly property bool startMinimized: typeof mipoStartMinimized === "boolean" ? mipoStartMinimized : false
    readonly property bool startInTray: typeof mipoStartInTray === "boolean" ? mipoStartInTray : false
    readonly property bool isWindowsPlatform: Qt.platform.os === "windows"
    readonly property bool isMacPlatform: Qt.platform.os === "osx"
    property bool exitApproved: false
    property bool updateRestartPending: false
    property bool updateExitStarted: false
    property bool exitPendingAfterUpdate: false
    property double lastIdleAutoRestartFailAt: 0
    readonly property int autoUpdateIdleMs: 10 * 60 * 1000
    palette.window: themeManager.colors.canvas
    palette.windowText: themeManager.colors.text
    palette.button: themeManager.colors.surfaceElevated
    palette.buttonText: themeManager.colors.text
    palette.base: themeManager.colors.input
    palette.text: themeManager.colors.text
    palette.highlight: themeManager.colors.accentSurface
    palette.highlightedText: themeManager.colors.accentText

    Timer {
        id: graphClusterDebounce
        interval: 90
        repeat: false
        onTriggered: GraphLoad.loadCluster(window, window.pendingGraphClusterKind, window.pendingGraphClusterPage, window.pendingGraphClusterProject)
    }
    Shortcut {
        sequences: Qt.platform.os === "osx" ? ["Meta+Ctrl+F"] : ["F11"]
        onActivated: windowController.toggleFullScreen(window)
    }
    Shortcut {
        sequences: [StandardKey.Close]
        context: Qt.WindowShortcut
        onActivated: window.close()
    }
    Shortcut {
        enabled: window.isMacPlatform
        sequences: ["Ctrl+M"]
        context: Qt.WindowShortcut
        onActivated: windowController.minimizeWindow(window)
    }
    Connections {
        target: windowController
        function onActivationRequested(focusMemoryHome) {
            window.restoreFromTray();
            if (focusMemoryHome && !window.standaloneMode) window.returnToPlatformHome();
        }
        function onMinimizeToTrayRequested() {
            window.minimizeToTray(false);
        }
        function onMacTrayOpenRequested() {
            window.restoreFromTray();
        }
        function onMacTrayQuitRequested() {
            window.exitApplication();
        }
        function onMacTrayMenuOpening() {
            window.refreshTodayTraySummary(false);
        }
        function onMacTrayActionTriggered(action, payload) {
            window.handleTrayAction(action, payload);
        }
        function onExternalAppCloseActionChanged() {
            window.syncStandaloneMinimizePolicy();
        }
    }

    property string activeApp: "home"
    property string activePage: "platform.home"
    property var activeEmbeddedApp: null
    property var returnEmbeddedApp: null
    readonly property bool anyOverlayOpen: notificationsOpen
        || accountMenuOpen
        || syncActionDialog.visible
        || memoryEditor.open
        || historyDialog.open
        || taskEditor.open
        || skillEditor.open
        || identityEntry.visible
        || licenseGateOverlay.visible
        || closeDialog.visible
        || featureLaunchDialog.visible
        || storageUpgradeDialog.visible
        || beginnerGuideOverlay.open
        || windowChrome.popupOpen
        || launcherUninstallDialog.visible

    property bool beginnerGuideAutoTriggered: false

    property string memoryRoute: "memory.graph"
    property string taskRoute: "tasks.overview"
    property string agentRoute: "agents.overview"
    property string adminRoute: "admin.orders"
    property bool notificationsOpen: false
    property bool accountMenuOpen: false
    property bool signedIn: false
    property bool localLocked: false
    property bool offlineMode: false
    property bool onlineAuthenticated: false
    property bool needsOnlineReauth: false
    property bool isLocalOnlyAccount: false
    property bool allowAppMarket: false
    property bool showAppMarketAll: false
    property bool userAllowAppMarket: false
    property var unlockedSubApps: []
    property var catalogBillingById: ({})
    property string accountId: ""
    property bool proIncludesPaidSubapps: true
    property bool allowCustomServer: false
    property bool proLicensed: false
    property bool softwareLicensed: false
    property string trialState: "active"
    property int trialDaysTotal: 90
    property int trialDaysRemaining: 90
    property double trialExpiresAtMs: 0
    property bool trialExpired: false
    property bool requiresLicense: false
    property bool trialClockRollback: false
    property string trialMessage: ""
    property bool trialBannerDismissed: false
    readonly property bool appMarketOpen: !window.isOfflineEdition
        && (typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasOfficialMarket)
        && (
            window.superAdmin
            || window.showAppMarketAll
            || window.userAllowAppMarket
            || window.proLicensed
            || (window.unlockedSubApps && window.unlockedSubApps.length > 0)
        )
    property bool allowSkillMarket: true
    property bool allowMajorUpgrade: false
    property double storageUsedBytes: 0
    property double storageQuotaBytes: 500 * 1024 * 1024
    property bool storageUpgradeEnabled: false
    property bool offlineGraceUnlimited: true
    property bool offlineGraceExpired: false
    property int offlineGraceDaysRemaining: 30
    property string networkState: "signed_out"
    property string serverMode: "official"
    property var connectingRequestIds: ({})
    property bool backgroundPolicyRefresh: false
    property bool restoreInFlight: false
    property bool sitePolicyInFlight: false
    property double lastOfflineReconnectAt: 0
    property int connectionPollTick: 0
    property var featureLaunchFeatures: []
    property bool syncingCloud: false
    property bool syncDiffDetected: false
    property string lastSyncDetectNoticeKey: ""
    property string settingsInitialSection: ""
    readonly property bool serverConnecting: Object.keys(connectingRequestIds).length > 0 || initialRestorePending
    readonly property string serverConnectionState: {
        if (isOfflineEdition && serverMode === "local_only") return signedIn ? "offline" : "none";
        if (syncingCloud || (serverConnecting && signedIn)) return "connecting";
        if (!signedIn) return "none";
        if (networkState === "online") return "online";
        return "offline";
    }
    property bool platformEntered: true
    property bool initialRestorePending: false
    property bool guestMode: false
    property bool identityPageOpen: false
    property bool guestEntryPending: false
    property bool busy: false
    property int pageLoadGeneration: 0
    property var pageLoadRequests: ({})
    readonly property bool currentPageLoading: PageLoadState.loading(window)
    property string notice: ""
    property string errorText: ""
    property var overview: ({})
    property var usage: ({})
    property var records: []
    property var graphRecords: []
    property int recordsTotal: 0
    property int recordsPage: 0
    property bool recordsPartial: false
    property bool recordsLoading: false
    property var advancedFilters: ({exactId: "", anchor: "", taskId: "", kind: "", verification: "", createdAfter: "", updatedBefore: "", hasEvidence: false, hasRelations: false})
    property int filterScanGeneration: 0
    property var recordScanRequests: ({})
    property var recordScanState: null
    property string exactIdRequestId: ""
    property string selectedRecordRequestId: ""
    property int translationPage: 0
    property int pendingTranslationTotal: 0
    property bool pendingTranslationLoading: false
    property var pendingTranslationPageCache: ({})
    property string pendingTranslationLoadedKey: ""
    property string pendingTranslationRequestKey: ""
    property var pendingTranslationRequestId: null
    property string recordsRequestId: ""
    property var graphRequests: ({})
    property int graphLoadGeneration: 0
    property var graphPageCache: ({})
    property string graphRefreshMode: ""
    property string graphRefreshKind: ""
    property int graphRefreshPage: 0
    property string graphRefreshProject: ""
    property string pendingGraphClusterKind: ""
    property int pendingGraphClusterPage: 0
    property string pendingGraphClusterProject: ""
    property int graphTotal: 0
    property int graphMemoryTotal: 0
    property string graphMode: "global"
    property var graphTypeCounts: ({})
    property var graphSourceTotals: ({})
    property var graphTrendDays: ({})
    property bool graphTrendLoaded: false
    property string graphTrendRequestId: ""
    property bool graphSummaryLoading: false
    property bool graphSummaryReady: false
    property int graphSummaryPending: 0
    property string graphClusterKind: ""
    property string graphClusterProject: ""
    property int graphClusterPage: 0
    property int graphClusterPageSize: 25
    property int graphClusterTotal: 0
    property var graphClusterTasks: []
    property var graphClusterSkills: []
    property var graphClusterBatch: null
    property var graphSearchResults: []
    property bool graphSearchLoading: false
    property bool graphSearchDone: false
    property int graphSearchGeneration: 0
    property var graphSearchRequests: ({})
    property var pagedRequests: ({})
    property var taskPageCache: ({})
    property string tasksLoadedKey: ""
    property string tasksRequestKey: ""
    property int tasksPage: 0
    property string taskSearchQuery: ""
    property var apiTimingStarts: ({})
    property var pageTimingStarts: ({})
    property var pageTimingReported: ({})
    property string pendingPaintRoute: ""
    property bool graphLoading: false
    property string graphError: ""
    property var tasks: []
    property int tasksTotal: 0
    property bool tasksLoading: false
    property var untrackedRepoAlerts: []
    property var skills: []
    property var storeSkills: []
    property int skillsTotal: 0
    property int skillsPage: 0
    property bool skillsLoading: false
    property bool skillsLoaded: false
    property var graphNodes: []
    property var graphEdges: []
    property var selectedRecord: null
    property string graphSelectionId: ""
    property var selectedHistory: []
    property var projects: []
    property var agents: []
    property var connections: []
    property var devices: []
    property var reviews: []
    property var pendingTranslation: []
    property var dayData: ({})
    property var todayTrayData: ({})
    property string todayTrayRequestId: ""
    property double todayTrayLoadedAt: 0
    property var dynamicTrayMenuObjects: []
    property var activeDays: ({})
    property var hostResults: ({})
    property string lastHostMethod: ""
    property var pluginRegistryState: ({})
    property var pendingPluginToolCallbacks: ({})
    property string searchQuery: ""
    property string marketSearchQuery: ""
    property string skillMarketSearchQuery: ""
    property string pluginSearchQuery: ""
    property bool syncingChromeSearch: false
    property string newToken: ""
    property var tokens: []
    property var skillDetail: null
    property var selectedTask: null
    property string knowledgeKind: ""
    property string recordsKindFilter: ""
    property string knowledgeProject: ""
    property string selectedSourceAgent: ""
    property bool showTrash: false
    property bool memoryTranslationMode: false
    property string memoryEditId: ""
    property int memoryEditVersion: 0
    property var memoryDuplicateCandidates: []
    property string skillEditId: ""
    property string selectedSkillName: ""
    property bool skillDetailLoading: false
    property var skillDetailsCache: ({})
    property var skillDetailRequests: ({})
    property string taskMode: "begin"
    property string silentTaskStatusId: ""
    property bool initialSessionLoaded: false
    property string server: ""
    property double sessionExpiresAt: 0
    property string deviceId: ""
    property string deviceName: ""
    property bool deviceBound: false
    property string appsMcpDeviceId: ""
    property string appsMcpDeviceName: ""
    property string username: ""
    property string email: ""
    property string avatar: "person"
    property string displayName: ""
    property string accountRole: ""
    property bool superAdmin: false
    property string registrationEmail: ""
    property string pendingRegistrationPassword: ""
    property bool onboardingGuideActive: false
    property bool onboardingAgentInstalled: false
    property string onboardingInstallSummary: ""
    property bool aiControlPaused: false
    property bool aiControlStopped: false
    property bool aiZoneOpen: false
    readonly property bool anyNativeWebViewAllowed: window.platformEntered
        && !window.anyOverlayOpen
        && (
            (window.aiZoneOpen && aiOperationZone && aiOperationZone.showingBrowserStage)
            || (!window.aiZoneOpen && window.activeEmbeddedApp !== null
                && (String(window.activeEmbeddedApp.displayMode || "") === "webview"
                    || String(window.activeEmbeddedApp.id || "") === "mipo.chromium"
                    || String(window.activeEmbeddedApp.id || "") === "mipo.browser"))
        )
    function syncWindowWebViewSuppression() {
        var allowed = window.anyNativeWebViewAllowed;
        if (!allowed) {
            if (aiOperationZone && typeof aiOperationZone.syncAllBrowserVisibility === "function") {
                aiOperationZone.syncAllBrowserVisibility();
            }
            if (typeof browserHelper !== "undefined" && browserHelper && typeof browserHelper.setWindowWebViewsSuppressed === "function") {
                browserHelper.setWindowWebViewsSuppressed(window, true);
                Qt.callLater(function() {
                    if (!window.anyNativeWebViewAllowed && browserHelper && typeof browserHelper.setWindowWebViewsSuppressed === "function") {
                        browserHelper.setWindowWebViewsSuppressed(window, true);
                    }
                });
            }
        } else {
            if (typeof browserHelper !== "undefined" && browserHelper && typeof browserHelper.setWindowWebViewsSuppressed === "function") {
                browserHelper.setWindowWebViewsSuppressed(window, false);
            }
            if (aiOperationZone && typeof aiOperationZone.syncAllBrowserVisibility === "function") {
                aiOperationZone.syncAllBrowserVisibility();
            }
        }
    }
    onAnyNativeWebViewAllowedChanged: syncWindowWebViewSuppression()
    onVisibleChanged: if (visible) Qt.callLater(window.syncWindowWebViewSuppression)
    property bool startupDefaultApplied: false
    property int appListRevision: 0
    property var launcherUninstallTarget: null
    property string lastSubAppUpdateNoticeKey: ""
    property string lastAvatarUpdateToastSignature: ""
    property double lastAutoUpdateCheckAt: 0
    property bool autoMarketCatalogSynced: false
    property int notificationHostRevision: 0
    readonly property var notificationState: MainHelpers.notificationSummary(
        window,
        appRegistry.listInstalledApps(),
        appRegistry.listOfficialCatalogApps(),
        window.appListRevision,
        window.notificationHostRevision,
        window.errorText,
        window.tasks,
        window.devices
    )
    onNotificationStateChanged: {
        window.maybeShowAvatarUpdateToast();
        window.maybeAutoRestartOnIdle();
    }
    onPlatformEnteredChanged: if (platformEntered) window.maybeShowAvatarUpdateToast()
    onAccountMenuOpenChanged: {
        if (accountMenuOpen) {
            updateAvatarToast.dismiss();
            window.reconnectOnlineIfOffline(false);
        }
    }
    onNotificationsOpenChanged: {
        if (notificationsOpen) {
            updateAvatarToast.dismiss();
            window.runBackgroundUpdateCheck(false);
        }
    }
    onAppMarketOpenChanged: {
        if (appMarketOpen && memoryBridge.ready && !window.standaloneMode && !window.isOfflineEdition && !window.autoMarketCatalogSynced) {
            window.autoMarketCatalogSynced = true;
            window.call("apps.marketplace.catalog", {});
        }
    }

    function runBackgroundUpdateCheck(forceCheck) {
        if (!memoryBridge.ready || window.standaloneMode || window.isOfflineEdition) return;
        var mainUpd = (window.notificationState && window.notificationState.mainUpdate) || ({});
        if (mainUpd.inProgress || mainUpd.paused || mainUpd.state === "checking") return;
        var now = Date.now();
        if (!forceCheck && window.lastAutoUpdateCheckAt > 0 && (now - window.lastAutoUpdateCheckAt) < 120000) return;
        window.lastAutoUpdateCheckAt = now;
        window.call("app.update.check", {silent: true});
        if (!window.sitePolicyInFlight) {
            window.sitePolicyInFlight = true;
            memoryBridge.call("site.policy", {});
        }
        if (window.appMarketOpen) {
            window.autoMarketCatalogSynced = true;
            window.call("apps.marketplace.catalog", {});
        }
    }

    function maybeShowAvatarUpdateToast() {
        if (window.standaloneMode || !window.platformEntered || window.identityPageOpen || !window.visible) return;
        if (window.accountMenuOpen || window.notificationsOpen || beginnerGuideOverlay.open) return;
        var payload = MainHelpers.buildUpdateToastPayload(window.notificationState);
        if (!payload || !payload.signature) return;
        if (payload.signature === window.lastAvatarUpdateToastSignature) return;
        window.lastAvatarUpdateToastSignature = payload.signature;
        updateAvatarToast.showPayload(payload);
    }

    function currentUpdateLaunchMode() {
        var nativeMin = (typeof windowController !== "undefined" && windowController && typeof windowController.isWindowMinimized === "function")
            ? windowController.isWindowMinimized(window)
            : false;
        return MainHelpers.resolveUpdateLaunchMode({
            visible: window.visible,
            hidden: window.visibility === Window.Hidden,
            minimized: window.visibility === Window.Minimized || nativeMin
        });
    }

    function maybeAutoRestartOnIdle() {
        if (!memoryBridge.ready) return;
        var mainUpd = (window.notificationState && window.notificationState.mainUpdate) || ({});
        var idleMs = (typeof windowController !== "undefined" && windowController && typeof windowController.userIdleMs === "function")
            ? Number(windowController.userIdleMs())
            : 0;
        var hasOpenEditor = Boolean(memoryEditor.open || taskEditor.open || skillEditor.open || closeDialog.visible || beginnerGuideOverlay.open);
        if (!MainHelpers.shouldAutoRestartForIdle({
            readyToRestart: Boolean(mainUpd.readyToRestart),
            standaloneMode: window.standaloneMode,
            isOfflineEdition: window.isOfflineEdition,
            updateRestartPending: window.updateRestartPending,
            updateExitStarted: window.updateExitStarted,
            syncingCloud: window.syncingCloud,
            hasOpenEditor: hasOpenEditor,
            idleMs: idleMs,
            thresholdMs: window.autoUpdateIdleMs,
            lastFailAt: window.lastIdleAutoRestartFailAt,
            nowMs: Date.now()
        })) {
            return;
        }
        window.call("app.update.restart", {
            launchMode: window.currentUpdateLaunchMode(),
            reason: "idle"
        });
    }

    function mainCtx() {
        return {
            Qt: Qt, appRegistry: appRegistry, memoryBridge: memoryBridge, localeManager: localeManager,
            themeManager: themeManager, windowController: windowController, MainHelpers: MainHelpers, GraphData: GraphData, GraphLoad: GraphLoad,
            MemoryState: MemoryState, PagedRequests: PagedRequests, RecordQueries: RecordQueries,
            identityEntry: identityEntry, accountMenu: accountMenu, memoryEditor: memoryEditor,
            historyDialog: historyDialog, taskEditor: taskEditor, skillEditor: skillEditor,
            workspacePages: workspacePages, windowChrome: windowChrome, aiOperationZone: aiOperationZone
        };
    }

    Timer {
        id: trayHideTimer
        interval: 30
        repeat: false
        onTriggered: if (!window.isWindowsPlatform && !window.isMacPlatform && window.visible && window.visibility !== Window.Minimized) trayIcon.visible = false
    }
    function syncStandaloneMinimizePolicy() {
        if (!window.standaloneMode) return;
        var closeMode = (typeof windowController !== "undefined" && windowController)
            ? String(windowController.externalAppCloseAction || "ask")
            : "ask";
        var wantTrayOnMin = window.isMacPlatform || (closeMode === "minimize") || window.standaloneHasCustomIcon;
        if (typeof windowController !== "undefined" && windowController) {
            if (typeof windowController.setMinimizeToTrayOnMinimize === "function") {
                windowController.setMinimizeToTrayOnMinimize(wantTrayOnMin);
            }
            if (window.isMacPlatform && typeof windowController.setMinimizeToTrayOnMac === "function") {
                windowController.setMinimizeToTrayOnMac(wantTrayOnMin);
            }
        }
        window.syncTrayMenu();
        Qt.callLater(window.syncWindowWebViewSuppression);
    }
    onStandaloneHasCustomIconChanged: window.syncStandaloneMinimizePolicy()

    function minimizeExternalSubApp(showHint) {
        closeDialog.close();
        if (trayIcon.available || window.isWindowsPlatform || window.isMacPlatform) {
            window.minimizeToTray(showHint);
            return;
        }
        if (typeof windowController !== "undefined" && windowController && typeof windowController.minimizeWindowToTaskbar === "function") {
            windowController.minimizeWindowToTaskbar(window);
        } else {
            window.showMinimized();
        }
    }

    function minimizeToTray(showHint) {
        trayHideTimer.stop(); closeDialog.close();
        if (window.standaloneMode) {
            window.standaloneMinimizedInTray = true;
            trayMenuSyncTimer.stop();
            window.syncTrayMenuNow();
        }
        if (!window.isMacPlatform) trayIcon.visible = true;
        window.hide();
        if (window.isMacPlatform) {
            windowController.setDockIconVisible(false);
        }
        if (showHint === true && !window.isMacPlatform && (trayIcon.available || window.isWindowsPlatform)) {
            var trayTitle = window.standaloneMode ? window.standaloneDisplayName : "MIPO HUB";
            var trayBody = window.standaloneMode
                ? (window.standaloneDisplayName + qsTr(" 已缩小到系统托盘，点击托盘图标可随时打开。"))
                : (localeManager.catalog["app.minimizedToTrayToast"] || qsTr("MIPO HUB 已缩小到系统托盘，点击托盘图标可随时打开。"));
            trayIcon.showMessage(trayTitle, trayBody);
        }
    }
    function restoreFromTray() {
        if (typeof windowController !== "undefined" && windowController && typeof windowController.noteUserActivity === "function") {
            windowController.noteUserActivity();
        }
        if (window.standaloneMode) {
            window.standaloneMinimizedInTray = false;
            trayMenuSyncTimer.stop();
            window.syncTrayMenuNow();
            if (!window.isMacPlatform) trayIcon.visible = false;
        }
        if (window.isMacPlatform) {
            windowController.setDockIconVisible(true);
        }
        windowController.bringToFront(window);
        if (!window.standaloneMode && !window.isWindowsPlatform && !window.isMacPlatform) trayHideTimer.restart();
    }
    function refreshTodayTraySummary(force) {
        if (standaloneMode || !memoryBridge.ready) return;
        var nowMs = Date.now();
        if (force !== true && todayTrayLoadedAt > 0 && (nowMs - todayTrayLoadedAt) < 60000) return;
        var start = new Date();
        start.setHours(0, 0, 0, 0);
        var end = new Date(start.getTime() + 86400000);
        todayTrayRequestId = String(callTool("center.day", {from: start.getTime(), to: end.getTime()}) || "");
    }
    function handleTrayAction(action, payload) {
        if (typeof windowController !== "undefined" && windowController && typeof windowController.noteUserActivity === "function") {
            windowController.noteUserActivity();
        }
        var act = String(action || "");
        var data = payload || ({});
        if (act === "open") {
            window.restoreFromTray();
            return;
        }
        if (act === "quit") {
            window.exitApplication();
            return;
        }
        window.restoreFromTray();
        window.aiZoneOpen = false;
        window.accountMenuOpen = false;
        window.notificationsOpen = false;
        if (act === "route") {
            window.selectRoute(String(data.route || "memory.graph"));
        } else if (act === "selectApp") {
            window.selectApp(String(data.app || "market"));
        } else if (act === "openApp") {
            var targetApp = appRegistry.appById(String(data.appId || ""));
            if (targetApp && targetApp.id) window.openEmbeddedApp(targetApp);
            else window.selectApp("market");
        } else if (act === "openMemoryItem") {
            if (data.item) window.openDataItem(data.item);
            else window.selectRoute("memory.day");
        }
    }
    function populatePlatformTrayMenu(targetMenu, items, ownedObjects) {
        if (!targetMenu || !items) return;
        for (var i = 0; i < items.length; i++) {
            var entry = items[i];
            if (!entry) continue;
            var kind = String(entry.type || "item");
            if (kind === "separator") {
                var sep = trayMenuSeparatorComponent.createObject(targetMenu);
                if (sep) {
                    targetMenu.addItem(sep);
                    ownedObjects.push(sep);
                }
                continue;
            }
            if (kind === "header") {
                var hdr = trayMenuItemComponent.createObject(targetMenu, {
                    text: String(entry.title || ""),
                    enabled: false
                });
                if (hdr) {
                    targetMenu.addItem(hdr);
                    ownedObjects.push(hdr);
                }
                continue;
            }
            if (kind === "submenu") {
                var sub = traySubMenuComponent.createObject(targetMenu, {
                    title: String(entry.title || ""),
                    enabled: entry.enabled !== false
                });
                if (sub) {
                    populatePlatformTrayMenu(sub, entry.children || [], ownedObjects);
                    targetMenu.addMenu(sub);
                    ownedObjects.push(sub);
                }
                continue;
            }
            var mi = trayMenuItemComponent.createObject(targetMenu, {
                text: String(entry.title || ""),
                enabled: entry.enabled !== false && String(entry.action || "").length > 0,
                actionName: String(entry.action || ""),
                actionPayload: entry.payload || ({})
            });
            if (mi) {
                targetMenu.addItem(mi);
                ownedObjects.push(mi);
            }
        }
    }
    Timer {
        id: trayMenuSyncTimer
        interval: 150
        repeat: false
        onTriggered: window.syncTrayMenuNow()
    }
    function syncTrayMenu() {
        trayMenuSyncTimer.restart();
    }
    function syncTrayMenuNow() {
        if (window.standaloneMode) {
            var appTitle = window.standaloneDisplayName;
            var openLbl = qsTr("打开 ") + appTitle;
            var quitLbl = qsTr("退出 ") + appTitle;
            var standaloneItems = [
                { type: "item", title: openLbl, action: "open", symbol: "macwindow" },
                { type: "separator" },
                { type: "item", title: quitLbl, action: "quit", symbol: "power" }
            ];
            if (window.isMacPlatform) {
                var showStandaloneMacTray = window.standaloneMinimizedInTray && !window.exitApproved;
                windowController.setMacTrayIcon(
                    showStandaloneMacTray,
                    appTitle,
                    openLbl,
                    quitLbl,
                    window.standaloneRawIconPath
                );
                if (showStandaloneMacTray) {
                    windowController.setMacTrayMenuItems(standaloneItems);
                }
                return;
            }
            trayMenu.clear();
            var prevStandalone = window.dynamicTrayMenuObjects || [];
            for (var sp = 0; sp < prevStandalone.length; sp++) {
                if (prevStandalone[sp] && typeof prevStandalone[sp].destroy === "function") prevStandalone[sp].destroy();
            }
            var nextStandalone = [];
            window.populatePlatformTrayMenu(trayMenu, standaloneItems, nextStandalone);
            window.dynamicTrayMenuObjects = nextStandalone;
            return;
        }
        var cat = localeManager.catalog || ({});
        var trFn = function(key, fallback) {
            if (cat && cat[key] && String(cat[key]).length > 0) return String(cat[key]);
            if (typeof localeManager !== "undefined" && localeManager && typeof localeManager.t === "function") {
                var translated = localeManager.t(String(fallback || ""));
                if (translated && translated.length > 0) return translated;
            }
            return String(fallback || key || "");
        };
        var launcherApps = appRegistry.listLauncherApps() || [];
        var totalMem = Number(window.graphMemoryTotal || (window.overview && (window.overview.total || window.overview.memories || window.overview.memory_count)) || 0);
        var items = MainHelpers.buildTrayMenuItems({
            signedIn: window.signedIn,
            isOfflineEdition: window.isOfflineEdition,
            allowAppMarket: !window.isOfflineEdition && window.allowAppMarket,
            totalMemories: totalMem,
            todayData: window.todayTrayData,
            launcherApps: launcherApps,
            tr: trFn,
            resolveAccentColor: function(app) {
                if (!app) return "";
                var direct = themeManager.dark ? app.brandColorDark : app.brandColor;
                if (direct && String(direct).length > 0) return String(direct);
                var palette = appRegistry.appBrandColors(String(app.id || ""), String(app.category || ""));
                var fetched = themeManager.dark ? palette.darkPrimary : palette.primary;
                return fetched ? String(fetched) : "";
            }
        });
        if (window.isMacPlatform) {
            windowController.setMacTrayIcon(
                !window.exitApproved,
                trFn("app.title", "MIPO HUB"),
                trFn("tray.open", qsTr("打开 MIPO")),
                trFn("tray.quit", qsTr("退出 MIPO"))
            );
            if (!window.exitApproved) {
                windowController.setMacTrayMenuItems(items);
            }
            return;
        }
        trayMenu.clear();
        var prev = window.dynamicTrayMenuObjects || [];
        for (var p = 0; p < prev.length; p++) {
            if (prev[p] && typeof prev[p].destroy === "function") prev[p].destroy();
        }
        var nextOwned = [];
        window.populatePlatformTrayMenu(trayMenu, items, nextOwned);
        window.dynamicTrayMenuObjects = nextOwned;
    }
    function closeAllOpenIdeWindows() {
        var ids = Object.keys(openIdeWindowInstances);
        for (var i = 0; i < ids.length; i++) {
            var win = openIdeWindowInstances[ids[i]];
            if (win) {
                try { win.close(); } catch (err) {}
            }
        }
        openIdeWindowInstances = ({});
    }
    Timer {
        id: exitUpdateFallbackTimer
        interval: 2500
        repeat: false
        onTriggered: {
            if (window.exitPendingAfterUpdate) {
                window.exitPendingAfterUpdate = false;
                window.finishExitApplication();
            }
        }
    }
    function openBeginnerGuide() {
        if (window.standaloneMode) return;
        window.accountMenuOpen = false;
        window.notificationsOpen = false;
        window.aiZoneOpen = false;
        windowChrome.closePopups();
        if (window.activeApp === "embedded") {
            window.closeEmbeddedApp();
        }
        beginnerGuideOverlay.openGuide(0);
    }
    function handleBeginnerGuideAction(action) {
        var act = String(action || "");
        if (act === "open_mcp") {
            window.aiZoneOpen = false;
            window.selectRoute("agents.mcp");
            window.onboardingGuideActive = true;
        } else if (act === "open_sync") {
            window.syncCloudNow();
        }
    }
    function finishExitApplication() {
        exitUpdateFallbackTimer.stop();
        window.exitPendingAfterUpdate = false;
        closeAllOpenIdeWindows();
        exitApproved = true;
        if (window.isMacPlatform) windowController.setMacTrayIcon(false, "", "", "");
        trayIcon.visible = false;
        closeDialog.close();
        Qt.quit();
    }
    function exitApplication() {
        if (!window.standaloneMode && !window.isOfflineEdition && !window.updateExitStarted && memoryBridge.ready) {
            var mainUpd = (window.notificationState && window.notificationState.mainUpdate) || ({});
            if (mainUpd.readyToRestart) {
                window.exitPendingAfterUpdate = true;
                if (!window.updateRestartPending) {
                    window.call("app.update.restart", {
                        launchMode: window.currentUpdateLaunchMode(),
                        reason: "exit"
                    });
                }
                exitUpdateFallbackTimer.restart();
                return;
            }
        }
        window.finishExitApplication();
    }

    property var openIdeWindowInstances: ({})
    Component {
        id: openIdeWindowComponent
        OpenIdeWindow {}
    }
    Connections {
        target: typeof openIdeWindowManager !== "undefined" ? openIdeWindowManager : null
        function onOpenWindowRequested(windowSpec) {
            if (!windowSpec || !windowSpec.windowId) return;
            var wid = String(windowSpec.windowId);
            if (window.openIdeWindowInstances[wid]) {
                window.openIdeWindowInstances[wid].focusSelf();
                return;
            }
            var win = openIdeWindowComponent.createObject(null, { windowSpec: windowSpec });
            if (!win) return;
            var nextMap = Object.assign({}, window.openIdeWindowInstances);
            nextMap[wid] = win;
            window.openIdeWindowInstances = nextMap;
            win.closedWindow.connect(function(closedId) {
                var updated = Object.assign({}, window.openIdeWindowInstances);
                var ref = updated[closedId];
                delete updated[closedId];
                window.openIdeWindowInstances = updated;
                if (ref) ref.destroy();
            });
        }
        function onFocusWindowRequested(windowId) {
            var wid = String(windowId || "");
            if (wid === "main") {
                window.restoreFromTray();
                return;
            }
            var targetWin = window.openIdeWindowInstances[wid];
            if (targetWin) targetWin.focusSelf();
        }
        function onCloseWindowRequested(windowId) {
            var targetWin = window.openIdeWindowInstances[String(windowId || "")];
            if (targetWin) targetWin.close();
        }
        function onWindowTitleUpdated(windowId, title) {
            var targetWin = window.openIdeWindowInstances[String(windowId || "")];
            if (targetWin && title) targetWin.title = String(title);
        }
        function onWindowActionRequested(windowId, action) {
            var wid = String(windowId || "");
            if (wid === "main") {
                if (action === "minimize") windowController.minimizeWindow(window);
                else if (action === "toggleMaximize" || action === "maximize" || action === "unmaximize") windowController.toggleMaximize(window);
                else if (action === "toggleFullscreen") windowController.toggleFullScreen(window);
                else if (action === "focus" || action === "unminimize") window.restoreFromTray();
                return;
            }
            var targetWin = window.openIdeWindowInstances[wid];
            if (targetWin) targetWin.performWindowAction(action);
        }
    }
    onActiveChanged: {
        if (window.active) {
            window.reconnectOnlineIfOffline(false);
        }
        if (window.active && !window.standaloneMode && !window.isOfflineEdition && memoryBridge.ready) {
            if (window.lastAutoUpdateCheckAt === 0 || (Date.now() - window.lastAutoUpdateCheckAt) >= 300000) {
                window.runBackgroundUpdateCheck(false);
            }
        }
        if (typeof openIdeWindowManager !== "undefined" && openIdeWindowManager
            && window.activeApp === "embedded" && window.activeEmbeddedApp
            && Boolean(window.activeEmbeddedApp.multiWindow === true || (window.activeEmbeddedApp.runtimeConfig && window.activeEmbeddedApp.runtimeConfig.multiWindow === true))) {
            openIdeWindowManager.notifyWindowState("main", window.active, window.visibility === Window.Minimized);
        }
    }
    onVisibilityChanged: {
        var standaloneTrayOnMin = window.isMacPlatform || window.standaloneHasCustomIcon
            || (typeof windowController !== "undefined" && windowController && String(windowController.externalAppCloseAction || "") === "minimize");
        if (window.standaloneMode && standaloneTrayOnMin && !window.exitApproved && !window.standaloneMinimizedInTray
            && window.visibility === Window.Minimized) {
            Qt.callLater(function() {
                if (window.standaloneMode && !window.exitApproved && !window.standaloneMinimizedInTray
                    && window.visibility === Window.Minimized) {
                    window.minimizeToTray(false);
                }
            });
        }
        if (typeof openIdeWindowManager !== "undefined" && openIdeWindowManager
            && window.activeApp === "embedded" && window.activeEmbeddedApp
            && Boolean(window.activeEmbeddedApp.multiWindow === true || (window.activeEmbeddedApp.runtimeConfig && window.activeEmbeddedApp.runtimeConfig.multiWindow === true))) {
            openIdeWindowManager.notifyWindowState("main", window.active, window.visibility === Window.Minimized);
        }
    }

    onClosing: function(closeEvent) {
        if (exitApproved) { exitApproved = true; return; }
        if (window.standaloneMode) {
            var extAction = typeof windowController.refreshExternalAppCloseAction === "function"
                ? windowController.refreshExternalAppCloseAction()
                : String(windowController.externalAppCloseAction || "ask");
            if (extAction === "quit") { closeEvent.accepted = true; window.exitApplication(); return; }
            if (extAction === "minimize") { closeEvent.accepted = false; window.minimizeExternalSubApp(false); return; }
            closeEvent.accepted = false;
            closeDialog.openWithDefaultChoice();
            return;
        }
        var savedAction = typeof windowController.refreshCloseAction === "function"
            ? windowController.refreshCloseAction()
            : windowController.closeAction;
        if (savedAction === "quit") { closeEvent.accepted = true; window.exitApplication(); return; }
        if (savedAction === "tray" && (trayIcon.available || window.isWindowsPlatform || window.isMacPlatform)) { closeEvent.accepted = false; window.minimizeToTray(false); return; }
        closeEvent.accepted = false;
        closeDialog.openWithDefaultChoice();
    }

    function applyStartupDefaultApp() { MainActions.applyStartupDefaultApp(window, mainCtx()); }
    function call(method, params) {
        var payload = params ? Object.assign({}, params) : ({});
        if (method === "app.update.restart") {
            if (updateRestartPending || updateExitStarted) return null;
            if (!payload.launchMode) payload.launchMode = window.currentUpdateLaunchMode();
            updateRestartPending = true;
        }
        var startedAt = Date.now();
        var requestId = memoryBridge.call(method, payload);
        var next = Object.assign({}, apiTimingStarts);
        next[String(requestId)] = {method: method, startedAt: startedAt};
        apiTimingStarts = next;
        return requestId;
    }
    function callTool(tool, arguments, bypassCache) { return call("memory.call", {tool: tool, arguments: arguments || {}, bypass_cache: bypassCache === true}); }
    function invokePluginTool(toolName, args, callback) {
        var reqId = call("plugins.tool.invoke", { tool: String(toolName || ""), arguments: args || ({}) });
        if (typeof callback === "function" && reqId !== null && reqId !== undefined) {
            var nextCbs = Object.assign({}, pendingPluginToolCallbacks);
            nextCbs[String(reqId)] = callback;
            pendingPluginToolCallbacks = nextCbs;
        }
        return reqId;
    }
    function syncAppsMcpTools() {
        if (memoryBridge.ready) memoryBridge.call("mcp.device.tools", {tools: appRegistry.browserMcpTools().concat(appRegistry.mcpTools())});
    }
    function handleAppsMcpCall(relayRequestId, message) { MainActions.handleAppsMcpCall(window, mainCtx(), relayRequestId, message); }
    function handleUpdateFailure(method, code, message) { MainReplyHandler.handleUpdateFailure(window, method, code, message); }
    function beginPageRequest(requestId, method, params) { PageLoadState.begin(window, requestId, method, params); }
    function completePageRequest(requestId) { PageLoadState.complete(window, requestId); }
    function trackConnectionRequest(requestId, method) {
        if (method === "account.restore" && backgroundPolicyRefresh) return;
        if (method === "account.restore" || method === "account.sign_in"
            || method === "server.config.set" || method === "server.config.test") {
            var next = Object.assign({}, connectingRequestIds);
            next[String(requestId)] = method;
            connectingRequestIds = next;
        }
    }
    function finishConnectionRequest(requestId) {
        var key = String(requestId);
        if (connectingRequestIds[key] !== undefined) {
            var next = Object.assign({}, connectingRequestIds);
            delete next[key];
            connectingRequestIds = next;
        }
    }
    function checkFeatureLaunchAnnouncements() {
        if (window.isOfflineEdition || window.standaloneMode || !window.signedIn || !window.platformEntered) return;
        if (typeof windowController === "undefined" || !windowController || typeof windowController.featureAnnouncementSeen !== "function") return;
        var acctKey = String(window.email || window.username || "").trim().toLowerCase();
        if (acctKey.length === 0) return;
        var newly = [];
        if (window.allowAppMarket) {
            if (!windowController.featureAnnouncementSeen(acctKey, "app_market")) {
                newly.push("app_market");
            }
        } else {
            windowController.setFeatureAnnouncementSeen(acctKey, "app_market", false);
        }
        if (window.allowSkillMarket) {
            if (!windowController.featureAnnouncementSeen(acctKey, "skill_market")) {
                newly.push("skill_market");
            }
        } else {
            windowController.setFeatureAnnouncementSeen(acctKey, "skill_market", false);
        }
        if (newly.length > 0 && !featureLaunchDialog.visible) {
            window.featureLaunchFeatures = newly;
            featureLaunchDialog.open();
        }
    }
    function acknowledgeFeatureLaunch(targetApp) {
        var acctKey = String(window.email || window.username || "").trim().toLowerCase();
        if (acctKey.length > 0 && typeof windowController !== "undefined" && windowController && typeof windowController.setFeatureAnnouncementSeen === "function") {
            for (var i = 0; i < window.featureLaunchFeatures.length; i++) {
                windowController.setFeatureAnnouncementSeen(acctKey, String(window.featureLaunchFeatures[i]), true);
            }
        }
        featureLaunchDialog.close();
        if (targetApp && targetApp.length > 0) {
            window.selectApp(targetApp);
        }
    }
    function recordApiTiming(requestId, method, outcome) { MainHelpers.recordApiTiming(window, requestId, method, outcome); }
    function beginPageTiming(page) { MainHelpers.beginPageTiming(window, page); }
    function notePageContent(page) { MainHelpers.notePageContent(window, page); }
    function notePageResponse(method) { MainHelpers.notePageResponse(window, method); }
    function reportFirstPageFrame() { MainHelpers.reportFirstPageFrame(window); }
    function clearRecordSelection() { selectedRecord = null; selectedHistory = []; graphSelectionId = ""; selectedRecordRequestId = ""; }
    function syncAppRegistryEntitlements() {
        if (typeof appRegistry === "undefined" || !appRegistry || typeof appRegistry.setEntitlementContext !== "function") return;
        var modes = ({});
        var billingMap = window.catalogBillingById || ({});
        var keys = Object.keys(billingMap);
        for (var i = 0; i < keys.length; i++) {
            var k = keys[i];
            var entry = billingMap[k];
            var mode = (typeof entry === "string")
                ? entry
                : String((entry && (entry.billingMode || entry.billing_mode)) || "free");
            modes[k] = mode;
        }
        appRegistry.setEntitlementContext(
            modes,
            window.unlockedSubApps || [],
            window.proIncludesPaidSubapps === true,
            window.proLicensed === true
        );
    }
    function isSubAppUnlocked(appId) {
        var id = String(appId || "").trim().toLowerCase();
        if (!id || id === "mipo.memory") return true;
        if (window.superAdmin) return true;
        var billing = window.catalogBillingById && window.catalogBillingById[id];
        var mode = billing ? String(typeof billing === "string" ? billing : (billing.billingMode || billing.billing_mode || "free")).trim().toLowerCase() : "free";
        if (mode !== "one_time" && mode !== "buyout") return true;
        if (!window.signedIn) return false;
        if (window.proLicensed && window.proIncludesPaidSubapps) return true;
        var list = window.unlockedSubApps || [];
        for (var i = 0; i < list.length; i++) {
            if (String(list[i] || "").trim().toLowerCase() === id) return true;
        }
        return false;
    }
    function tr(key, fallback) {
        return (localeManager && localeManager.catalog && localeManager.catalog[key]) ? localeManager.catalog[key] : fallback;
    }
    function triggerBackgroundAccountSync(includeSitePolicy) {
        if (!memoryBridge.ready) return;
        if (!window.restoreInFlight) {
            window.restoreInFlight = true;
            window.backgroundPolicyRefresh = true;
            memoryBridge.call("account.restore", {});
            window.backgroundPolicyRefresh = false;
        }
        if (includeSitePolicy === true && !window.isOfflineEdition && !window.sitePolicyInFlight) {
            window.sitePolicyInFlight = true;
            memoryBridge.call("site.policy", {});
        }
    }
    function reconnectOnlineIfOffline(forceImmediate) {
        if (window.standaloneMode || !window.signedIn || window.isLocalOnlyAccount || window.localLocked) return;
        if (window.isOfflineEdition && window.serverMode === "local_only") return;
        if (window.needsOnlineReauth || window.networkState === "remote_session_expired" || window.networkState === "offline_grace_expired") return;
        if (window.serverConnectionState !== "offline" || !memoryBridge.ready) return;
        if (!forceImmediate && window.restoreInFlight) return;
        var now = Date.now();
        if (!forceImmediate && window.lastOfflineReconnectAt > 0 && (now - window.lastOfflineReconnectAt) < 8000) return;
        window.lastOfflineReconnectAt = now;
        window.restoreInFlight = true;
        if (forceImmediate) {
            call("account.restore", {});
        } else {
            window.backgroundPolicyRefresh = true;
            memoryBridge.call("account.restore", {});
            window.backgroundPolicyRefresh = false;
        }
    }
    function refresh() {
        // True local-first startup: load instant local account & vault snapshot first
        // so local memories and the 3D graph render immediately even when network/proxy fails.
        call("account.status", {});
        memoryBridge.call("apps.billing.snapshot", {});
        if (window.isOfflineEdition) {
            if (!window.restoreInFlight) {
                window.restoreInFlight = true;
                call("account.restore", {});
            }
        } else {
            window.triggerBackgroundAccountSync(true);
        }
    }
    function refreshCurrentPage() {
        PageLoadState.reset(window);
        headerRefreshFeedback.begin();
        if (window.signedIn && window.serverConnectionState === "offline" && !window.needsOnlineReauth) {
            window.reconnectOnlineIfOffline(true);
        }
        if (activePage === "skills.market") {
            loadSkills(true, skillsPage);
            if (signedIn) callTool("center.store_skills", {}, true);
        }
        workspacePages.refreshCurrentPage();
    }
    function syncCloudNow() {
        accountMenuOpen = false;
        notificationsOpen = false;
        windowChrome.closePopups();
        syncActionDialog.openDialog();
    }
    function openLicenseSettings() {
        accountMenuOpen = false;
        notificationsOpen = false;
        aiZoneOpen = false;
        windowChrome.closePopups();
        settingsInitialSection = "license";
        selectRoute("settings");
    }
    function openSyncSettings() {
        syncCloudNow();
    }
    function syncChromeSearchText() {
        syncingChromeSearch = true;
        if (activeApp === "market") windowChrome.searchText = marketSearchQuery;
        else if (activeApp === "skill_market") windowChrome.searchText = skillMarketSearchQuery;
        else if (activeApp === "plugins") windowChrome.searchText = pluginSearchQuery;
        else if (activeApp === "tasks") windowChrome.searchText = taskSearchQuery;
        else if (activeApp === "memory" || activeApp === "agents") windowChrome.searchText = searchQuery;
        syncingChromeSearch = false;
    }
    function selectApp(app) { MainActions.selectApp(window, app); }
    function openAppMarketUpdates(targetAppId) {
        if (!window.appMarketOpen) return;
        notificationsOpen = false;
        accountMenuOpen = false;
        aiZoneOpen = false;
        marketSearchQuery = "";
        var focusId = String(targetAppId || "");
        workspacePages.openAppMarketTab(0, focusId);
        selectApp("market");
        Qt.callLater(function() { workspacePages.openAppMarketTab(0, focusId); });
    }
    function returnFromFocusedSection() {
        if (returnEmbeddedApp && returnEmbeddedApp.id) {
            var targetId = String(returnEmbeddedApp.id);
            var live = appRegistry.appById(targetId);
            returnEmbeddedApp = null;
            if (live && live.id && live.enabled !== false) {
                openEmbeddedApp(live);
                return;
            }
        }
        selectApp("memory");
    }
    function returnToPlatformHome() { aiZoneOpen = false; returnEmbeddedApp = null; activeEmbeddedApp = null; selectRoute("platform.home"); }
    function openEmbeddedApp(appData) { MainActions.openEmbeddedApp(window, mainCtx(), appData); }
    function closeEmbeddedApp() {
        var wasViewingEmbedded = activePage === "apps.view";
        returnEmbeddedApp = null; activeEmbeddedApp = null;
        if (wasViewingEmbedded) selectRoute("platform.home");
    }
    function launchExternalApp(appData) { MainHelpers.launchExternalApp(window, appRegistry, appData); }
    function syncActiveEmbeddedAppMetadata(appId) { MainHelpers.syncActiveEmbeddedAppMetadata(window, appRegistry, appId); }
    function reconcileEmbeddedAppState() { MainHelpers.reconcileEmbeddedAppState(window, appRegistry); }
    property var _browserMcpWakeQueue: []
    property int _browserMcpWakeAttempts: 0
    function resolveWorkspaceBrowserAppId() {
        if (typeof appRegistry === "undefined" || !appRegistry) return "";
        if (typeof appRegistry.isQmlActionAppReady === "function" && appRegistry.isQmlActionAppReady("mipo.chromium")) {
            return "mipo.chromium";
        }
        if (typeof appRegistry.listApps === "function") {
            var all = appRegistry.listApps() || [];
            for (var i = 0; i < all.length; i++) {
                var a = all[i];
                if (!a || !a.installed) continue;
                var hasBrowserAlias = false;
                if (a.aliases && typeof a.aliases.length === "number") {
                    for (var j = 0; j < a.aliases.length; j++) {
                        if (String(a.aliases[j] || "") === "mipo.browser") {
                            hasBrowserAlias = true;
                            break;
                        }
                    }
                }
                if (String(a.category || "").toLowerCase() === "browser" || hasBrowserAlias) {
                    return String(a.id || "");
                }
            }
        }
        return "";
    }
    function isBrowserRoleReady(targetId, browserRole) {
        if (typeof appRegistry === "undefined" || !appRegistry || typeof appRegistry.isQmlActionAppReady !== "function") {
            return false;
        }
        var role = String(browserRole || "ai").toLowerCase();
        if (role === "automation") {
            return appRegistry.isQmlActionAppReady("mipo.chromium:automation");
        }
        return targetId.length > 0 && appRegistry.isQmlActionAppReady(targetId);
    }
    Timer {
        id: browserMcpWakeTimer
        interval: 80
        repeat: true
        onTriggered: {
            window._browserMcpWakeAttempts += 1;
            var targetId = window.resolveWorkspaceBrowserAppId();
            var timedOut = window._browserMcpWakeAttempts >= 60;
            var remaining = [];
            var toFire = [];
            for (var i = 0; i < window._browserMcpWakeQueue.length; i++) {
                var item = window._browserMcpWakeQueue[i];
                var role = (item && item.role) ? String(item.role) : "ai";
                var cb = typeof item === "function" ? item : (item && item.cb);
                var ready = window.isBrowserRoleReady(targetId, role);
                if (ready || timedOut) {
                    toFire.push({ cb: cb, ready: ready });
                } else {
                    remaining.push(item);
                }
            }
            window._browserMcpWakeQueue = remaining;
            if (remaining.length === 0 || timedOut) {
                browserMcpWakeTimer.stop();
                window._browserMcpWakeAttempts = 0;
            }
            for (var j = 0; j < toFire.length; j++) {
                try { if (typeof toFire[j].cb === "function") toFire[j].cb(toFire[j].ready); } catch (e) {}
            }
        }
    }
    function wakeBrowserAndRetryMcp(callback, browserRole) {
        if (typeof callback !== "function") return;
        var role = String(browserRole || "ai").toLowerCase();
        var targetId = window.resolveWorkspaceBrowserAppId();
        if (window.isBrowserRoleReady(targetId, role)) {
            callback(true);
            return;
        }
        var wakeId = targetId.length > 0 ? targetId : "mipo.chromium";
        if (aiOperationZone) {
            if (role === "automation") {
                aiOperationZone.refreshInstalledApps();
                aiOperationZone.aiBrowserKeepAlive = true;
                aiOperationZone.aiSandboxWarm = true;
            } else if (typeof aiOperationZone.prepareBackgroundWorkspaceApp === "function") {
                aiOperationZone.prepareBackgroundWorkspaceApp(wakeId);
            } else if (typeof aiOperationZone.switchToWorkspaceApp === "function") {
                aiOperationZone.switchToWorkspaceApp(wakeId);
            }
        }
        var next = window._browserMcpWakeQueue.slice();
        next.push({ cb: callback, role: role });
        window._browserMcpWakeQueue = next;
        if (!browserMcpWakeTimer.running) {
            window._browserMcpWakeAttempts = 0;
            browserMcpWakeTimer.start();
        }
    }
    function launchStandaloneApp(appData) { MainActions.launchStandaloneApp(window, mainCtx(), appData); }
    function launchMainPlatform() {
        var res = appRegistry.launchMainPlatform(true);
        if (!res || res.ok !== true) notify((res && res.message) ? res.message : qsTr("无法打开 MIPO HUB 主应用"));
    }
    function createStandaloneShortcut(appData) { MainHelpers.createStandaloneShortcut(window, appRegistry, appData); }
    function toggleDefaultAppFromLauncher(appData) {
        if (!appData || !appData.id) return;
        var currentDef = appRegistry.defaultAppId();
        var nextId = currentDef === String(appData.id) ? "mipo.memory" : String(appData.id);
        var res = appRegistry.setDefaultAppId(nextId);
        if (res && res.ok) {
            notify(nextId === "mipo.memory"
                ? qsTr("已取消启动默认，下次打开将进入 AI 记忆")
                : (qsTr("已将「") + (appData.name || appData.id) + qsTr("」设为启动默认")));
        } else {
            notify((res && res.message) ? res.message : qsTr("设置启动默认失败"));
        }
    }
    function stopSubAppFromLauncher(appData) {
        if (!appData || !appData.id) return;
        var targetId = String(appData.id);
        appRegistry.stopApp(targetId);
        var isCurrentActive = activeEmbeddedApp && String(activeEmbeddedApp.id || "") === targetId;
        var isCurrentReturn = returnEmbeddedApp && String(returnEmbeddedApp.id || "") === targetId;
        if (isCurrentActive) {
            closeEmbeddedApp();
        } else if (isCurrentReturn) {
            returnEmbeddedApp = null;
        }
        notify(qsTr("已停止「") + (appData.name || targetId) + qsTr("」的应用内打开实例，外部独立窗口不会受到影响"));
    }
    function requestUninstallFromLauncher(appData) {
        if (!appData || !appData.id || appData.builtIn === true) return;
        launcherUninstallTarget = Object.assign({}, appData);
        launcherUninstallDialog.open();
    }
    function revealStandaloneShortcut(appData) { MainHelpers.revealStandaloneShortcut(window, appRegistry, appData); }
    function removeStandaloneShortcut(appData) { MainHelpers.removeStandaloneShortcut(window, appRegistry, appData); }
    function handleSearchEdited(value) {
        if (syncingChromeSearch) return;
        if (activeApp === "market") { marketSearchQuery = value; return; }
        if (activeApp === "skill_market") { skillMarketSearchQuery = value; return; }
        if (activeApp === "plugins") { pluginSearchQuery = value; return; }
        if (activeApp === "agents" || activePage === "memory.graph") searchQuery = value;
    }
    function submitSearch(value) { MainActions.submitSearch(window, value); }
    function selectRoute(route) { MainActions.selectRoute(window, route); }
    function openAiZoneAutomationBrowser() {
        window.aiZoneOpen = true;
        if (aiOperationZone && typeof aiOperationZone.openAutomationBrowser === "function") {
            aiOperationZone.openAutomationBrowser();
        }
    }
    function refreshMemory(force) {
        var forceReload = force !== false;
        recordsPage = 0;
        if (forceReload) {
            graphSummaryReady = false;
            graphPageCache = ({});
            graphTrendLoaded = false;
            skillsLoaded = false;
            pendingTranslationPageCache = ({});
            invalidateTaskPages();
        }
        loadPageData(activePage, forceReload);
    }
    function loadOverview(force) {
        var skipCache = force === true;
        callTool("center.overview", {}, skipCache); callTool("center.usage", {}, skipCache);
        callTool("center.mcp_connections", {}, skipCache);
        call("memory.info", {});
        loadRecords(undefined, skipCache);
    }
    function loadRecords(page, bypassCache) { RecordQueries.load(window, page, bypassCache === true); }
    function loadGraphTrend(force) {
        if (graphTrendLoaded && force !== true) return;
        var now = new Date();
        var end = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1).getTime();
        graphTrendRequestId = callTool("center.active_days", {from: end - 30 * 86400000, to: end, offset_minutes: -now.getTimezoneOffset()}, force === true);
    }
    function loadGraphRecords(force) { GraphLoad.load(window, force === true); loadGraphTrend(force === true); }
    function loadGraphCluster(kind, page, project) {
        graphLoadGeneration++; graphRequests = ({}); graphClusterBatch = null; graphLoading = true; graphError = "";
        pendingGraphClusterKind = kind; pendingGraphClusterPage = Math.max(0, Number(page || 0)); pendingGraphClusterProject = String(project || "");
        graphClusterDebounce.restart();
    }
    function showGlobalGraph() { graphClusterDebounce.stop(); pendingGraphClusterKind = ""; pendingGraphClusterProject = ""; GraphLoad.showGlobal(window); }
    function searchGraph(query) {
        var normalized = String(query || "").trim();
        graphSearchGeneration++; graphSearchRequests = ({}); graphSearchResults = []; graphSearchLoading = false; graphSearchDone = normalized.length < 2;
        if (normalized.length < 2) return;
        graphSearchLoading = true;
        var next = ({});
        next[String(callTool("memory.search", {query: normalized, limit: 12, offset: 0}))] = {generation: graphSearchGeneration, query: normalized};
        graphSearchRequests = next;
    }
    function focusMemoryInGraph(recordData) {
        if (!recordData || !recordData.id) return;
        if (activePage !== "memory.graph") selectRoute("memory.graph");
        var kind = GraphData.recordKind(recordData);
        graphClusterKind = kind; graphMode = "single"; graphClusterPage = 0;
        graphClusterTotal = Number(graphTypeCounts[kind] || 0); graphClusterTasks = []; graphClusterSkills = [];
        graphRecords = [recordData]; selectedRecord = recordData; selectedHistory = []; graphSelectionId = "record:" + recordData.id;
        rebuildGraph();
        selectedRecordRequestId = callTool("memory.get", {id: recordData.id});
    }
    function invalidateTaskPages() { taskPageCache = ({}); tasksLoadedKey = ""; }
    function loadTasks(force, page, silent) { MainSession.loadTasks(window, mainCtx(), force, page, silent); }
    function setSkillMarketTab(tabIndex) {
        if (workspacePages && typeof workspacePages.setSkillMarketTab === "function") {
            workspacePages.setSkillMarketTab(tabIndex);
        }
    }
    function skillMarketActiveTab() {
        return (workspacePages && typeof workspacePages.skillMarketActiveTab === "function")
            ? workspacePages.skillMarketActiveTab()
            : -1;
    }
    function loadSkills(force, page) {
        if (page !== undefined) skillsPage = Math.max(0, Number(page) || 0);
        if (force !== true && (skillsLoaded || skillsLoading)) return;
        if (force === true && (activePage === "agents.skills" || activePage === "skills.market")) beginPageTiming(activePage);
        PagedRequests.requestPage(window, "skills", "center.skills", {brief: true}, "skills", skillsPage, 50, force === true);
    }
    function prefetchSkillDetail(skill) {
        if (!skill || !skill.name) return;
        var name = String(skill.name);
        if (skillDetailsCache[name] || skillDetailRequests[name]) return;
        if (skill.body) { var cached = Object.assign({}, skillDetailsCache); cached[name] = skill; skillDetailsCache = cached; return; }
        var requests = Object.assign({}, skillDetailRequests); requests[name] = callTool("skill.get", {name: name}); skillDetailRequests = requests;
    }
    function selectSkill(skill) {
        if (!skill || !skill.name) return;
        var targetName = String(skill.name);
        var onSkillsLibrary = (activePage === "agents.skills")
            || (activePage === "skills.market" && skillMarketActiveTab() === 4);
        if (onSkillsLibrary && selectedSkillName === targetName && skillDetail !== null) {
            skillDetail = null; selectedSkillName = ""; skillDetailLoading = false; return;
        }
        selectRoute("skills.library");
        selectedSkillName = targetName;
        var cached = skillDetailsCache[selectedSkillName];
        skillDetail = cached || skill;
        skillDetailLoading = !cached && !skill.body;
        if (!cached) prefetchSkillDetail(skill);
    }
    function loadAgents() { callTool("center.agents"); callTool("center.mcp_connections"); if (signedIn) call("memory.tokens", {}); }
    function loadTranslation(page, force) { MainSession.loadTranslation(window, mainCtx(), page, force); }
    function loadReviews() {
        callTool("memory.review", {action: "list"});
        loadTranslation(0, true);
        call("memory.intel.capabilities", {});
        call("memory.intel.dashboard", {});
        call("memory.intel.proposals", {});
        call("memory.intel.snapshots", {});
        call("memory.intel.recall.history", { limit: 20 });
    }
    function loadDay() {
        callTool("center.day", {from: new Date(new Date().setHours(0, 0, 0, 0)).getTime(), to: new Date(new Date().setHours(24, 0, 0, 0)).getTime()});
        callTool("center.active_days", {from: new Date(new Date().getFullYear(), new Date().getMonth(), 1).getTime(), to: new Date(new Date().getFullYear(), new Date().getMonth() + 1, 1).getTime(), offset_minutes: -new Date().getTimezoneOffset()});
    }
    function notify(message) {
        var text = String(message || "");
        if (typeof localeManager !== "undefined" && localeManager && typeof localeManager.translateMessage === "function") {
            text = localeManager.translateMessage("", text);
        }
        notice = text;
        noticeTimer.restart();
    }
    function openMemoryEditor(record) {
        errorText = ""; memoryDuplicateCandidates = [];
        memoryEditId = record ? record.id : ""; memoryEditVersion = record ? (record.version || 0) : 0;
        memoryTranslationMode = record && record.status === "needs_english";
        memoryEditor.recordId = memoryEditId; memoryEditor.recordVersion = memoryEditVersion;
        memoryEditor.recordData = record; memoryEditor.translationMode = memoryTranslationMode; memoryEditor.open = true;
    }
    function saveMemoryPayload(arguments) {
        errorText = ""; memoryDuplicateCandidates = [];
        if (memoryTranslationMode) callTool("memory.submit_translation", arguments);
        else if (memoryEditId.length > 0) callTool("memory.update", arguments);
        else callTool("memory.save", arguments);
        busy = true;
    }
    function selectTask(task) {
        if (!task || !task.task_id) { selectedTask = null; return; }
        if (selectedTask && selectedTask.task_id === task.task_id) { selectedTask = null; return; }
        selectedTask = task; taskMode = "record"; silentTaskStatusId = callTool("task.status", {task_id: task.task_id});
    }
    function openDataItem(item) {
        if (!item) return;
        if (item.task_id && !item.id) { selectRoute("tasks.overview"); selectTask(item); return; }
        if (item.kind === "skill" || (!item.id && (item.name || item.title))) {
            var skillName = String(item.name || item.title || "");
            if (skillName.length > 0) selectSkill(Object.assign({}, item, {name: skillName}));
            return;
        }
        if (item.id) {
            var listPages = ["memory.records", "memory.knowledge", "memory.evidence", "memory.experience"];
            if (listPages.indexOf(activePage) >= 0 && selectedRecord && selectedRecord.id === item.id) { clearRecordSelection(); return; }
            if (["memory.overview", "memory.day", "memory.translate", "memory.review"].indexOf(activePage) >= 0) selectRoute("memory.records");
            selectedRecord = item; graphSelectionId = "record:" + item.id; selectedRecordRequestId = callTool("memory.get", {id: item.id});
        }
    }
    function openTaskEditorFor(task, mode) {
        errorText = ""; selectedTask = task || null; taskMode = mode || "record";
        taskEditor.task = selectedTask; taskEditor.mode = taskMode; taskEditor.open = true;
    }
    function beginTaskPayload(arguments) { errorText = ""; callTool("task.begin", arguments); busy = true; }
    function recordTaskPayload(arguments) { errorText = ""; callTool("task.record", arguments); busy = true; }
    function finishTaskPayload(arguments) { errorText = ""; callTool("task.finish", arguments); busy = true; }
    function openSkillEditor(skill) {
        errorText = ""; skillEditId = skill ? (skill.id || "") : "";
        skillEditor.skillId = skillEditId; skillEditor.skill = skill; skillEditor.open = true;
    }
    function saveSkillPayload(arguments) { errorText = ""; callTool("center.skill_save", arguments); busy = true; }
    function deleteSelectedSkill() { if (skillDetail && skillDetail.name) callTool("center.skill_delete", {name: skillDetail.name}); }
    function setSelectedSkillStatus(status) { if (skillDetail && skillDetail.name) callTool("center.skill_status", {name: skillDetail.name, status: status}); }
    function restoreRecord(id) { callTool("center.restore", {id: id}); busy = true; }
    function feedbackRecord(useful) { if (selectedRecord) callTool("memory.feedback", {id: selectedRecord.id, useful: useful, note: useful ? "Useful from MIPO workspace" : "Needs review from MIPO workspace"}); }
    function resolveReview(reviewId, resolution) { callTool("memory.review", {action: "resolve", review_id: reviewId, resolution: resolution}); busy = true; }
    function requireSignedInForAction(reason) {
        if (signedIn) return true;
        accountMenuOpen = false; notificationsOpen = false; windowChrome.closePopups();
        openBindEmailPage(reason || qsTr("该功能需要登录邮箱开启云同步后使用（本地记忆与技能市场无需登录）。"));
        return false;
    }
    function signOut() { platformEntered = true; guestMode = false; accountMenuOpen = false; busy = true; call("account.sign_out", {}); }
    function enterAsGuest() {
        closeBindEmailPage();
    }
    function forceReLogin(reason) {
        signedIn = false; guestMode = false; platformEntered = true; sessionExpiresAt = 0;
        networkState = "remote_session_expired";
        notify((reason && String(reason).length > 0) ? String(reason) : qsTr("云同步登录已过期，本地工作空间与加密记忆已完整保留，可随时重新登录恢复同步。"));
        errorText = "";
    }
    function openIdentityPage(mode) { accountMenuOpen = false; notificationsOpen = false; windowChrome.closePopups(); identityPageOpen = true; guestMode = false; platformEntered = true; identityEntry.mode = mode || "signIn"; errorText = ""; identityEntry.noticeText = ""; identityEntry.passwordValue = ""; }
    function openBindEmailPage(reason) {
        accountMenuOpen = false; notificationsOpen = false; windowChrome.closePopups();
        identityEntry.mode = "signIn"; identityEntry.usernameValue = ""; identityEntry.emailValue = ""; identityEntry.clearSecrets();
        identityEntry.noticeText = (reason && String(reason).length > 0) ? String(reason) : ""; errorText = ""; identityPageOpen = true;
        if (!deviceId) { call("account.status", {}); }
    }
    function closeBindEmailPage() { identityPageOpen = false; identityEntry.mode = "signIn"; identityEntry.clearSecrets(); identityEntry.noticeText = ""; errorText = ""; }
    function signIn(emailValue, passwordValue) { busy = true; errorText = ""; call("account.sign_in", {email: emailValue, password: passwordValue, auth_method: "password", device_name: deviceName || "MIPO HUB"}); }
    function createLocalAccount(displayNameValue, emailValue, passwordValue) {
        busy = true;
        errorText = "";
        call("account.create_local", {
            display_name: displayNameValue,
            email: emailValue,
            password: passwordValue
        });
    }
    function unlockLocalWorkspace(emailValue, passwordValue) {
        busy = true;
        errorText = "";
        call("local_auth.unlock", {
            email: emailValue,
            password: passwordValue
        });
    }
    function offlineStatusStripText() {
        var s = window.networkState;
        var graceSuffix = (!window.offlineGraceUnlimited && window.offlineGraceDaysRemaining > 0 && s !== "offline_grace_expired")
            ? (" · " + (localeManager.catalog["offline.banner.graceRemainingPrefix"] || qsTr("离线宽限剩余 ")) + window.offlineGraceDaysRemaining + (localeManager.catalog["offline.banner.graceRemainingSuffix"] || qsTr(" 天")))
            : "";
        if (s === "offline_grace_expired") return localeManager.catalog["offline.banner.graceExpired"] || qsTr("当前账号已超过 30 天未联网校验 · 请重新登录以继续同步与使用");
        if (s === "remote_session_expired") return (localeManager.catalog["offline.banner.sessionExpired"] || qsTr("远程在线会话已失效 · 本地工作空间在宽限期内可用，可按需重新在线认证")) + graceSuffix;
        return "";
    }
    function requestVerificationCode(emailValue) { busy = true; errorText = ""; identityEntry.noticeText = ""; call("account.send_email_code", {email: emailValue, language: localeManager.language}); }
    function requestPasswordResetCode(emailValue) { busy = true; errorText = ""; identityEntry.noticeText = ""; call("account.send_reset_code", {email: emailValue, language: localeManager.language}); }
    function confirmPasswordReset(emailValue, verificationCodeValue, passwordValue) { busy = true; errorText = ""; identityEntry.noticeText = ""; call("account.reset_password", {email: emailValue, verificationCode: verificationCodeValue, password: passwordValue}); }
    function registerAccount(emailValue, passwordValue, usernameValue, verificationCodeValue) {
        busy = true; errorText = ""; registrationEmail = emailValue; pendingRegistrationPassword = passwordValue;
        call("account.register", {username: usernameValue, password: passwordValue, display_name: usernameValue, email: emailValue, verification_code: verificationCodeValue});
    }
    function updateProfile(usernameValue, avatarValue) { if (!requireSignedInForAction()) return; busy = true; errorText = ""; call("account.update_profile", {username: usernameValue, avatar: avatarValue}); }
    function hasNotificationAlerts() { return notificationState.hasAlerts; }
    function clearSessionData() { MainSession.clearSessionData(window, mainCtx()); }
    function clearAccountOnlyData() { MainSession.clearAccountOnlyData(window, mainCtx()); }
    function loadPageData(page, force) { MainActions.loadPageData(window, mainCtx(), page, force === true); }
    function rebuildGraph() { MainSession.rebuildGraph(window, mainCtx()); }
    function selectGraphNode(id) { MainSession.selectGraphNode(window, id); }
    function handleReply(requestId, method, result) { MainReplyHandler.handleReply(window, mainCtx(), requestId, method, result); }

    onActivePageChanged: {
        PageLoadState.reset(window);
        loadPageData(activePage);
    }
    onTasksChanged: if (activePage === "memory.tasks" || activePage.indexOf("tasks.") === 0) notePageContent(activePage)
    onSkillsChanged: if (activePage === "agents.skills" || activePage === "skills.market") notePageContent(activePage)
    onPendingTranslationChanged: if (activePage === "memory.translate") notePageContent(activePage)
    onGraphNodesChanged: if (activePage === "memory.graph") notePageContent(activePage)
    onRecordsChanged: if (["memory.records", "memory.knowledge", "memory.evidence", "memory.experience"].indexOf(activePage) >= 0) notePageContent(activePage)
    onOverviewChanged: {
        if (activePage === "memory.overview") notePageContent(activePage);
        syncTrayMenu();
    }
    onDayDataChanged: if (activePage === "memory.day") notePageContent(activePage)
    onSignedInChanged: { syncTrayMenu(); syncAppRegistryEntitlements(); }
    onSuperAdminChanged: { syncAppRegistryEntitlements(); syncAppsMcpTools(); }
    onProLicensedChanged: syncAppRegistryEntitlements()
    onProIncludesPaidSubappsChanged: syncAppRegistryEntitlements()
    onUnlockedSubAppsChanged: syncAppRegistryEntitlements()
    onCatalogBillingByIdChanged: syncAppRegistryEntitlements()
    onAllowAppMarketChanged: syncTrayMenu()
    onGraphMemoryTotalChanged: syncTrayMenu()
    onTodayTrayDataChanged: syncTrayMenu()
    onAppListRevisionChanged: syncTrayMenu()

    Connections {
        target: appRegistry
        function onAppsChanged() {
            window.appListRevision += 1;
            if (window.standaloneMode && window.standaloneAppId.length > 0) {
                window.syncActiveEmbeddedAppMetadata(window.standaloneAppId);
                window.syncStandaloneMinimizePolicy();
            } else {
                window.reconcileEmbeddedAppState();
            }
        }
    }
    Connections {
        target: localeManager
        function onLanguageChanged() {
            window.reconcileEmbeddedAppState();
            window.syncTrayMenu();
            Qt.callLater(window.syncWindowWebViewSuppression);
        }
    }
    Connections {
        target: themeManager
        function onThemeChanged() { window.syncTrayMenu(); }
    }
    MainBridgeConnections {
        mainWindow: window
        workspacePagesRef: workspacePages
        historyDialogRef: historyDialog
    }

    Timer {
        id: offlineReconnectTimer
        interval: 20000
        repeat: true
        running: window.platformEntered
            && window.signedIn
            && !window.isLocalOnlyAccount
            && !window.localLocked
            && !window.needsOnlineReauth
            && !window.standaloneMode
            && !(window.isOfflineEdition && window.serverMode === "local_only")
            && window.serverConnectionState === "offline"
            && memoryBridge.ready
        onTriggered: window.reconnectOnlineIfOffline(false)
    }

    Timer {
        id: connectionStatusPollTimer
        interval: 15000
        repeat: true
        running: window.platformEntered
            && window.signedIn
            && !(window.isOfflineEdition && window.serverMode === "local_only")
            && !window.standaloneMode
            && !window.localLocked
            && memoryBridge.ready
            && typeof windowController !== "undefined"
            && windowController
            && windowController.autoRefreshEnabled === true
        onTriggered: {
            memoryBridge.call("sync.status", {});
            window.connectionPollTick += 1;
            if (!window.isOfflineEdition && (window.connectionPollTick % 2 === 0)) {
                window.triggerBackgroundAccountSync(true);
            }
        }
    }

    RefreshFeedback {
        id: headerRefreshFeedback
        busy: window.currentPageLoading || workspacePages.hasVisiblePageLoader()
        scopeKey: window.activePage + ":" + (window.activeEmbeddedApp ? String(window.activeEmbeddedApp.id || "") : "")
    }

    Component.onCompleted: {
        appRegistry.setAccountContext("", "", false);
        syncAppRegistryEntitlements();
        if (window.isMacPlatform && !window.standaloneMode) {
            windowController.setMinimizeToTrayOnMac(true);
        }
        if (standaloneMode) {
            platformEntered = true;
            var initialStandaloneApp = appRegistry.appById(standaloneAppId);
            if (initialStandaloneApp && initialStandaloneApp.id) {
                activeEmbeddedApp = initialStandaloneApp;
                selectRoute("apps.view");
                workspacePages.prepareEmbeddedApp(initialStandaloneApp);
            } else {
                activeEmbeddedApp = null;
                selectRoute("apps.view");
            }
            window.syncStandaloneMinimizePolicy();
        }
        window.syncTrayMenu();
        Qt.callLater(window.syncWindowWebViewSuppression);
        if (!window.standaloneMode && window.startInTray) {
            window.minimizeToTray(false);
        } else if (!window.standaloneMode && window.startMinimized) {
            windowController.startWindowMinimized(window);
        }
        if (memoryBridge.ready) refresh();
    }

    Rectangle {
        id: rootFrame
        anchors.fill: parent
        color: themeManager.colors.canvas
        clip: true

        MipoToolTipHost {
            id: mipoToolTipHost
            objectName: "mipoToolTipHost"
            targetWindow: window
        }

        WindowChrome {
            id: windowChrome
            anchors.left: parent.left; anchors.right: parent.right; anchors.top: parent.top
            activeApp: window.activeApp; activePage: window.activePage; activeEmbeddedApp: window.activeEmbeddedApp; returnEmbeddedApp: window.returnEmbeddedApp
            signedIn: window.signedIn; guestMode: window.guestMode; accountMenuOpen: window.accountMenuOpen; deviceBound: window.deviceBound
            connectionState: window.serverConnectionState
            avatar: window.avatar; displayName: window.displayName; username: window.username; email: window.email
            hasAlerts: window.hasNotificationAlerts()
            updateBadgeCount: window.notificationState.updateCount
            mainUpdateLatestVersion: (window.notificationState.mainUpdate && (window.notificationState.mainUpdate.available || window.notificationState.mainUpdate.readyToRestart))
                ? String(window.notificationState.mainUpdate.latestVersion || "") : ""
            mainUpdateReady: Boolean(window.notificationState.mainUpdate && window.notificationState.mainUpdate.readyToRestart)
            mainUpdateInProgress: Boolean(window.notificationState.mainUpdate && window.notificationState.mainUpdate.inProgress)
            mainUpdateProgress: Number((window.notificationState.mainUpdate && window.notificationState.mainUpdate.progressPercent) || 0)
            pageLoading: headerRefreshFeedback.active || window.currentPageLoading || workspacePages.hasVisiblePageLoader()
            searchPlaceholder: window.activeApp === "market" ? qsTr("搜索应用...") : (window.activeApp === "skill_market" ? (localeManager.catalog["skills.search"] || qsTr("搜索技能...")) : (window.activeApp === "plugins" ? qsTr("搜索插件...") : (window.activeApp === "tasks" ? qsTr("搜索任务...") : (window.activeApp === "agents" ? qsTr("搜索 Agent...") : qsTr("搜索记忆、任务、经验、知识...")))))
            adminMode: window.signedIn && window.superAdmin
            allowAppMarket: window.appMarketOpen
            appMarketLicensed: window.proLicensed || window.superAdmin
            proIncludesPaidSubapps: window.proIncludesPaidSubapps
            catalogBillingById: window.catalogBillingById
            unlockedSubApps: window.unlockedSubApps
            allowSkillMarket: !window.isOfflineEdition
            accountRole: window.accountRole; entryGate: !window.platformEntered; standaloneMode: window.standaloneMode; aiZoneOpen: window.aiZoneOpen
            aiZoneActive: aiOperationZone.working || window.aiControlPaused
            aiZonePaused: aiOperationZone.aiPaused
            aiZoneStopped: aiOperationZone.aiStopped
            aiZoneWorking: aiOperationZone.working
            aiZoneFullScreen: typeof windowController !== "undefined" && windowController ? windowController.fullScreen : false
            pluginRegistryState: window.pluginRegistryState
            onPluginSlotTriggered: function(slot) {
                if (!slot) return;
                var route = String(slot.action_route || "");
                var tool = String(slot.action_tool || "");
                if (tool.length > 0) {
                    window.invokePluginTool(tool, { action: "list" }, null);
                }
                if (route.length > 0) {
                    window.selectRoute(route);
                }
            }
            onAppSelected: function(app) { window.selectApp(app); }
            onEmbeddedAppRequested: function(appData) { window.openEmbeddedApp(appData); }
            onEmbeddedAppCloseRequested: window.closeEmbeddedApp()
            onEmbeddedAppReloadRequested: window.refreshCurrentPage()
            onExternalAppLaunchRequested: function(appData) { window.launchExternalApp(appData); }
            onStandaloneAppLaunchRequested: function(appData) { window.launchStandaloneApp(appData); }
            onStandaloneShortcutCreateRequested: function(appData) { window.createStandaloneShortcut(appData); }
            onStandaloneShortcutRevealRequested: function(appData) { window.revealStandaloneShortcut(appData); }
            onStandaloneShortcutRemoveRequested: function(appData) { window.removeStandaloneShortcut(appData); }
            onAppToggleDefaultRequested: function(appData) { window.toggleDefaultAppFromLauncher(appData); }
            onAppStopRequested: function(appData) { window.stopSubAppFromLauncher(appData); }
            onAppUninstallRequested: function(appData) { window.requestUninstallFromLauncher(appData); }
            onMainPlatformLaunchRequested: window.launchMainPlatform()
            onBackFromSectionRequested: window.returnFromFocusedSection()
            onPlatformHomeRequested: window.returnToPlatformHome()
            onSearchEdited: function(value) { window.handleSearchEdited(value); }
            onSearchSubmitted: function(value) { window.submitSearch(value); }
            onRefreshRequested: {
                if (window.aiZoneOpen) {
                    aiOperationZone.refreshInstalledApps();
                    aiOperationZone.refreshActivity();
                } else {
                    window.refreshCurrentPage();
                }
            }
            onBindEmailRequested: function(reason) { window.requireSignedInForAction(reason); }
            onNotificationRequested: {
                window.accountMenuOpen = false;
                if (window.notificationsOpen) window.notificationsOpen = false;
                else if (Date.now() - notificationDrawer.lastClosedAt > 300) window.notificationsOpen = true;
            }
            onAiZoneToggleRequested: { window.accountMenuOpen = false; window.notificationsOpen = false; window.aiZoneOpen = !window.aiZoneOpen; }
            onAiZonePauseToggleRequested: aiOperationZone.sendControl(aiOperationZone.aiPaused ? "resume" : "pause")
            onAiZoneStopRequested: aiOperationZone.sendControl("stop")
            onAiZoneFullscreenToggleRequested: windowController.toggleFullScreen(window)
            onAiZoneCloseRequested: window.aiZoneOpen = false
            onAppearanceSettingsRequested: { window.accountMenuOpen = false; window.notificationsOpen = false; window.aiZoneOpen = false; window.settingsInitialSection = "appearance"; window.selectRoute("settings"); }
            onAccountRequested: {
                window.notificationsOpen = false;
                if (window.accountMenuOpen) window.accountMenuOpen = false;
                else if (Date.now() - accountMenu.lastClosedAt > 300) window.accountMenuOpen = true;
            }
            onPopupOpening: { window.notificationsOpen = false; window.accountMenuOpen = false; updateAvatarToast.dismiss(); }
            onOpenIdeNewWindowRequested: workspacePages.openNewOpenIdeWindow("")
            onOpenIdePickProjectWindowRequested: workspacePages.pickProjectForNewOpenIdeWindow()
            onOpenIdeIdeaImportRequested: workspacePages.pickAndImportIdeaProject()
            onOperationCompleted: function(message) { window.notify(message); }
        }

        Connections {
            target: windowController
            function onNativeClickOutsidePopups() {
                windowChrome.closePopups();
                window.accountMenuOpen = false;
                window.notificationsOpen = false;
                updateAvatarToast.dismiss();
            }
        }

        PlatformNavRail {
            id: platformNavRail
            visible: window.platformEntered && !window.standaloneMode && window.activeApp !== "embedded" && themeManager.usesLeftRail
            anchors.left: parent.left
            anchors.top: windowChrome.bottom
            anchors.bottom: parent.bottom
            z: 4
            activeApp: window.activeApp
            activePage: window.activePage
            activeEmbeddedAppId: window.activeEmbeddedApp ? String(window.activeEmbeddedApp.id || "") : ""
            signedIn: window.signedIn
            allowAppMarket: window.appMarketOpen
            allowSkillMarket: !window.isOfflineEdition
            accountRole: window.accountRole
            appListRevision: window.appListRevision
            connectedAgentsCount: {
                var list = window.connections || [];
                var c = 0;
                for (var i = 0; i < list.length; i++) if (list[i]) c++;
                return Math.min(5, c > 0 ? c : (window.agents ? window.agents.length : 0));
            }
            alertsBadgeCount: (window.untrackedRepoAlerts ? window.untrackedRepoAlerts.length : 0)
                + (window.tasks ? window.tasks.filter(function(t) { return t && String(t.status || "").toLowerCase() !== "completed"; }).length : 0)
            onAppSelected: function(app) { window.selectApp(app); }
            onRouteSelected: function(route) { window.selectRoute(route); }
            onEmbeddedAppRequested: function(appData) { window.openEmbeddedApp(appData); }
            onAppearanceSettingsRequested: {
                window.aiZoneOpen = false;
                window.settingsInitialSection = "appearance";
                window.selectRoute("settings");
            }
        }

        // Actionable auth recovery banner only (live online/connecting/offline state is shown on the avatar outer ring)
        Rectangle {
            id: offlineStatusBanner
            visible: window.platformEntered && !window.standaloneMode && window.activeApp !== "embedded" && window.signedIn && !window.localLocked
                && (window.networkState === "offline_grace_expired" || window.networkState === "remote_session_expired")
                && window.offlineStatusStripText().length > 0
            anchors.left: platformNavRail.visible ? platformNavRail.right : parent.left; anchors.right: parent.right; anchors.top: windowChrome.bottom
            height: 34; z: 4
            color: window.networkState === "offline_grace_expired"
                ? themeManager.colors.dangerSurface
                : themeManager.colors.warningSurface
            RowLayout {
                anchors.fill: parent; anchors.leftMargin: 16; anchors.rightMargin: 12; spacing: 10
                Icon {
                    name: "database"
                    size: 14
                    color: window.networkState === "offline_grace_expired" ? themeManager.colors.danger : themeManager.colors.warning
                }
                Label {
                    Layout.fillWidth: true
                    text: window.offlineStatusStripText()
                    color: themeManager.colors.text
                    font.pixelSize: 12
                    elide: Text.ElideRight
                }
                MipoButton {
                    visible: window.networkState === "remote_session_expired" || window.networkState === "offline_grace_expired"
                    variant: "primary"
                    implicitHeight: 24
                    text: localeManager.catalog["offline.banner.reauthOnline"] || qsTr("重新在线认证")
                    onClicked: window.openIdentityPage("signIn")
                }
                MipoButton {
                    flat: true
                    implicitHeight: 24
                    text: localeManager.catalog["offline.banner.settings"] || qsTr("连接设置")
                    onClicked: window.selectRoute("settings")
                }
            }
            Rectangle { anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom; height: 1; color: themeManager.colors.borderSubtle }
        }

        // Gentle trial expiry warning strip during the final 15 days of the 3-month free trial
        Rectangle {
            id: trialExpiringBanner
            visible: window.platformEntered && !window.standaloneMode && window.activeApp !== "embedded" && !window.localLocked
                && !window.requiresLicense && !window.softwareLicensed
                && window.trialState === "expiring_soon" && !window.trialBannerDismissed
            anchors.left: platformNavRail.visible ? platformNavRail.right : parent.left; anchors.right: parent.right
            anchors.top: offlineStatusBanner.visible ? offlineStatusBanner.bottom : windowChrome.bottom
            height: 34; z: 4
            color: themeManager.colors.warningSurface
            RowLayout {
                anchors.fill: parent; anchors.leftMargin: 16; anchors.rightMargin: 12; spacing: 10
                Icon {
                    name: "shield"
                    size: 14
                    color: themeManager.colors.warning
                }
                Label {
                    Layout.fillWidth: true
                    text: window.trialMessage.length > 0
                        ? window.trialMessage
                        : (window.tr("trial.banner.prefix", "免费使用期剩余 ") + window.trialDaysRemaining + window.tr("trial.banner.suffix", " 天，到期后需激活永久授权继续使用。"))
                    color: themeManager.colors.text
                    font.pixelSize: 12
                    elide: Text.ElideRight
                }
                MipoButton {
                    variant: "primary"
                    implicitHeight: 24
                    text: window.tr("trial.banner.activate", "激活永久授权")
                    onClicked: window.openLicenseSettings()
                }
                MipoButton {
                    flat: true
                    implicitHeight: 24
                    text: "×"
                    onClicked: window.trialBannerDismissed = true
                }
            }
            Rectangle { anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom; height: 1; color: themeManager.colors.borderSubtle }
        }

        SectionSubTabBar {
            id: sectionSubTabBar
            visible: window.platformEntered && !window.standaloneMode && window.activePage !== "settings"
                && (window.activeApp === "memory" || window.activeApp === "tasks" || window.activeApp === "agents"
                    || (window.activeApp === "admin" && window.signedIn && window.accountRole === "admin"))
            anchors.left: platformNavRail.visible ? platformNavRail.right : parent.left; anchors.right: parent.right
            anchors.top: trialExpiringBanner.visible
                ? trialExpiringBanner.bottom
                : (offlineStatusBanner.visible ? offlineStatusBanner.bottom : windowChrome.bottom)
            z: 3
            activeApp: window.activeApp; activeRoute: window.activePage; signedIn: window.signedIn; guestMode: window.guestMode
            syncing: window.syncingCloud; syncDiffDetected: window.syncDiffDetected
            floatingMode: platformNavRail.visible
            onRouteSelected: function(route) { window.selectRoute(route); }
            onBindEmailRequested: function(reason) { window.requireSignedInForAction(reason); }
            onSyncRequested: window.syncCloudNow()
        }

        MainWorkspaceHost {
            id: workspacePages
            mainWindow: window
            historyDialogRef: historyDialog
            refreshing: headerRefreshFeedback.active
            anchors.left: platformNavRail.visible ? platformNavRail.right : parent.left; anchors.right: parent.right
            anchors.top: sectionSubTabBar.visible
                ? sectionSubTabBar.bottom
                : (trialExpiringBanner.visible
                    ? trialExpiringBanner.bottom
                    : (offlineStatusBanner.visible ? offlineStatusBanner.bottom : windowChrome.bottom))
            anchors.bottom: parent.bottom
        }

        AiOperationZone {
            id: aiOperationZone
            anchors.left: parent.left; anchors.right: parent.right; anchors.top: windowChrome.bottom; anchors.bottom: parent.bottom
            z: 6
            open: window.platformEntered && window.aiZoneOpen; signedIn: window.signedIn; overlayOpen: window.anyOverlayOpen
            aiPaused: window.aiControlPaused; aiStopped: window.aiControlStopped
            onCloseRequested: window.aiZoneOpen = false
            onOpenAppInMainRequested: function(appData) { window.openEmbeddedApp(appData); }
            onOpenAdminApprovalsRequested: {
                window.aiZoneOpen = false;
                window.selectRoute("automation.approvals");
            }
            onBindEmailRequested: function(reason) { window.requireSignedInForAction(reason); }
            onNotifyRequested: function(msg) { window.notify(msg); }
        }

        MemoryEditor {
            id: memoryEditor
            recordId: window.memoryEditId; recordVersion: window.memoryEditVersion; errorText: window.errorText; duplicateCandidates: window.memoryDuplicateCandidates
            onSaveRequested: function(payload) { window.saveMemoryPayload(payload); }
            onClosed: { window.memoryTranslationMode = false; window.memoryDuplicateCandidates = []; window.errorText = ""; }
        }
        MemoryHistoryDialog {
            id: historyDialog
            entries: window.selectedHistory
            onRevertSnapshotRequested: function(snapshotId) {
                if (snapshotId) window.call("memory.intel.snapshot.revert", { snapshotId: snapshotId });
            }
            onClosed: historyDialog.loading = false
        }
        TaskEditor {
            id: taskEditor; errorText: window.errorText
            onBeginRequested: function(payload) { window.beginTaskPayload(payload); }
            onRecordRequested: function(payload) { window.recordTaskPayload(payload); }
            onFinishRequested: function(payload) { window.finishTaskPayload(payload); }
            onClosed: window.errorText = ""
        }
        SkillEditor { id: skillEditor; errorText: window.errorText; onSaveRequested: function(payload) { window.saveSkillPayload(payload); } onClosed: window.errorText = "" }
        NotificationDrawer {
            id: notificationDrawer
            anchors.top: windowChrome.bottom; anchors.right: parent.right; anchors.topMargin: 10; anchors.rightMargin: 18
            notice: window.notice; errorText: window.errorText; tasks: window.tasks; connections: window.connections; devices: window.devices; open: window.notificationsOpen
            mainUpdate: window.notificationState.mainUpdate
            updatableSubApps: window.notificationState.subAppUpdates
            onCloseRequested: window.notificationsOpen = false
            onRouteRequested: function(route) { window.notificationsOpen = false; window.aiZoneOpen = false; window.selectRoute(route); }
            onCheckUpdatesRequested: { window.errorText = ""; window.call("app.update.check", {}); if (window.appMarketOpen) window.call("apps.marketplace.catalog", {force: true}); }
            onMainUpdateInstallRequested: { window.notificationsOpen = false; window.call("app.update.install", {}); }
            onMainUpdateRestartRequested: { window.notificationsOpen = false; window.call("app.update.restart", {}); }
            onOpenAppUpdatesRequested: function(appId) { window.openAppMarketUpdates(appId); }
            onOpenUpdateSettingsRequested: { window.notificationsOpen = false; window.aiZoneOpen = false; window.settingsInitialSection = "updates"; window.selectRoute("settings"); }
        }
        UpdateAvatarToast {
            id: updateAvatarToast
            y: windowChrome.y + windowChrome.height + 6
            anchorCenterX: windowChrome.bellCenterX
            dismissIntervalMs: 8000
            onActionRequested: function(kind, mainReadyToRestart) {
                if (kind === "main" && mainReadyToRestart) {
                    window.call("app.update.restart", {});
                } else if (kind === "subapps") {
                    var firstSubId = (updateAvatarToast.subApps && updateAvatarToast.subApps.length > 0)
                        ? String(updateAvatarToast.subApps[0].id || "")
                        : "";
                    window.openAppMarketUpdates(firstSubId);
                } else {
                    window.accountMenuOpen = false;
                    window.notificationsOpen = true;
                }
            }
        }
        AccountMenu {
            id: accountMenu
            anchors.top: windowChrome.bottom; anchors.right: parent.right; anchors.topMargin: 10; anchors.rightMargin: 18
            open: window.accountMenuOpen; signedIn: window.signedIn; guestMode: window.guestMode; email: window.email; avatar: window.avatar
            isOfflineEdition: window.isOfflineEdition
            proLicensed: window.proLicensed || window.superAdmin
            connectionState: window.serverConnectionState
            needsOnlineReauth: window.needsOnlineReauth
            storageUsedBytes: window.storageUsedBytes
            storageQuotaBytes: window.storageQuotaBytes
            storageUpgradeEnabled: window.storageUpgradeEnabled
            displayName: window.displayName; accountRole: window.accountRole; superAdmin: window.superAdmin; deviceName: window.deviceName
            currentVersion: String((window.hostResults["app.update.status"] && window.hostResults["app.update.status"].currentVersion) || (window.hostResults["memory.info"] && window.hostResults["memory.info"].version) || Qt.application.version || "3.1.0")
            updateAvailable: Boolean(window.hostResults["app.update.status"] && window.hostResults["app.update.status"].updateAvailable)
            latestVersion: String((window.hostResults["app.update.status"] && window.hostResults["app.update.status"].latestVersion) || "")
            updateState: String((window.hostResults["app.update.status"] && window.hostResults["app.update.status"].state) || "idle")
            updateProgressPercent: Number((window.hostResults["app.update.status"] && window.hostResults["app.update.status"].progressPercent) || 0)
            updateReadyToRestart: {
                var u = window.hostResults["app.update.status"];
                return Boolean(u && u.state === "ready_to_restart" && u.verified === true
                    && Number(u.progressPercent || 0) >= 100 && Number(u.downloadedBytes || 0) > 0
                    && u.stagedPath && u.installScriptPath);
            }
            onCloseRequested: window.accountMenuOpen = false
            onSignOutRequested: window.signOut()
            onSettingsRequested: { window.aiZoneOpen = false; window.settingsInitialSection = ""; window.selectRoute("settings"); }
            onGuideRequested: window.openBeginnerGuide()
            onLicenseRequested: window.openLicenseSettings()
            onSyncSettingsRequested: window.openSyncSettings()
            onSyncNowRequested: window.syncCloudNow()
            onStorageUpgradeRequested: storageUpgradeDialog.open()
            onUpdateCheckRequested: window.call("app.update.check", {})
            onUpdateInstallRequested: window.call("app.update.install", {})
            onUpdateRestartRequested: window.call("app.update.restart", {})
            onProfileSaveRequested: function(userName, profileAvatar) { window.updateProfile(userName, profileAvatar); }
            onSignInRequested: window.openIdentityPage("signIn")
            onReconnectRequested: window.reconnectOnlineIfOffline(true)
        }
        Popup {
            id: featureLaunchDialog
            anchors.centerIn: parent
            width: Math.min(460, parent.width - 48)
            modal: true
            focus: true
            popupType: Qt.platform.os === "osx" ? Popup.Window : Popup.Item
            padding: 24
            closePolicy: Popup.CloseOnEscape
            background: Rectangle {
                radius: 16
                color: themeManager.colors.surfaceElevated
                border.color: themeManager.colors.accentBorder
                border.width: 1
            }
            contentItem: ColumnLayout {
                spacing: 14
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 10
                    Rectangle {
                        Layout.preferredWidth: 38; Layout.preferredHeight: 38; radius: 11
                        color: themeManager.colors.accentSurface
                        border.color: themeManager.colors.accentBorder
                        Icon { anchors.centerIn: parent; name: "layers"; size: 18; color: themeManager.colors.accent }
                    }
                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 2
                        Label {
                            text: qsTr("上线了新功能")
                            color: themeManager.colors.text
                            font.pixelSize: 17
                            font.bold: true
                        }
                        Label {
                            text: {
                                var hasApp = window.featureLaunchFeatures.indexOf("app_market") >= 0;
                                var hasSkill = window.featureLaunchFeatures.indexOf("skill_market") >= 0;
                                if (hasApp && hasSkill) return qsTr("「应用市场」与「技能市场」已正式为您开放！");
                                if (hasApp) return qsTr("「应用市场」已正式为您开放！");
                                if (hasSkill) return qsTr("「技能市场」已正式为您开放！");
                                return qsTr("新功能已正式开放！");
                            }
                            color: themeManager.colors.accent
                            font.pixelSize: 13
                            font.weight: Font.DemiBold
                            wrapMode: Text.WordWrap
                            Layout.fillWidth: true
                        }
                    }
                }
                Label {
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    color: themeManager.colors.muted
                    font.pixelSize: 13
                    text: {
                        var hasApp = window.featureLaunchFeatures.indexOf("app_market") >= 0;
                        var hasSkill = window.featureLaunchFeatures.indexOf("skill_market") >= 0;
                        if (hasApp && hasSkill) return qsTr("您现在可以在左上角导航菜单中浏览并安装官方子应用，或在技能市场一键装配 AI 技能包。");
                        if (hasApp) return qsTr("您现在可以在左上角导航菜单进入「应用市场」，发现并安装丰富的工作流子应用。");
                        return qsTr("您现在可以在左上角导航菜单进入「技能市场」，浏览并一键装配专业 AI 技能包。");
                    }
                }
                RowLayout {
                    Layout.fillWidth: true
                    Layout.topMargin: 4
                    spacing: 8
                    MipoButton {
                        visible: window.featureLaunchFeatures.indexOf("app_market") >= 0
                        Layout.fillWidth: true
                        variant: "primary"
                        text: qsTr("前往应用市场")
                        onClicked: window.acknowledgeFeatureLaunch("market")
                    }
                    MipoButton {
                        visible: window.featureLaunchFeatures.indexOf("skill_market") >= 0
                        Layout.fillWidth: true
                        variant: window.featureLaunchFeatures.indexOf("app_market") >= 0 ? "" : "primary"
                        text: qsTr("前往技能市场")
                        onClicked: window.acknowledgeFeatureLaunch("skill_market")
                    }
                    MipoButton {
                        flat: true
                        text: qsTr("知道了")
                        onClicked: window.acknowledgeFeatureLaunch("")
                    }
                }
            }
        }
        Popup {
            id: storageUpgradeDialog
            anchors.centerIn: parent
            width: Math.min(440, parent.width - 48)
            modal: true
            focus: true
            popupType: Qt.platform.os === "osx" ? Popup.Window : Popup.Item
            padding: 24
            closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
            background: Rectangle {
                radius: 16
                color: themeManager.colors.surfaceElevated
                border.color: themeManager.colors.borderStrong
                border.width: 1
            }
            contentItem: ColumnLayout {
                spacing: 14
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 10
                    Icon { name: "database"; size: 20; color: themeManager.colors.accent }
                    Label {
                        text: qsTr("升级云存储空间")
                        color: themeManager.colors.text
                        font.pixelSize: 17
                        font.bold: true
                        Layout.fillWidth: true
                    }
                }
                Label {
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    color: themeManager.colors.muted
                    font.pixelSize: 13
                    text: qsTr("您的云存储空间已达到当前配额上限（")
                        + Math.round(window.storageQuotaBytes / (1024 * 1024))
                        + qsTr(" MB）。扩容升级可提升您的云端记忆、文档与附件容量，请联系管理员或前往「设置 → 问题反馈」申请扩容升级。")
                }
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8
                    Item { Layout.fillWidth: true }
                    MipoButton {
                        flat: true
                        text: qsTr("关闭")
                        onClicked: storageUpgradeDialog.close()
                    }
                    MipoButton {
                        variant: "primary"
                        text: qsTr("前往设置反馈")
                        onClicked: {
                            storageUpgradeDialog.close();
                            window.selectRoute("settings");
                        }
                    }
                }
            }
        }
        Item {
            id: identityEntry
            anchors.left: parent.left; anchors.right: parent.right; anchors.top: windowChrome.bottom; anchors.bottom: parent.bottom; z: 100
            visible: (typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasOfficialAccount)
                && (window.identityPageOpen || window.localLocked) && !window.standaloneMode
            property string mode: "signIn"
            property string noticeText: ""
            property string passwordValue: ""
            property string usernameValue: ""
            property string emailValue: ""
            onModeChanged: if (identityEntryLoader.item) identityEntryLoader.item.mode = mode
            onNoticeTextChanged: if (identityEntryLoader.item) identityEntryLoader.item.noticeText = noticeText
            onPasswordValueChanged: if (identityEntryLoader.item) identityEntryLoader.item.passwordValue = passwordValue
            onUsernameValueChanged: if (identityEntryLoader.item) identityEntryLoader.item.usernameValue = usernameValue
            onEmailValueChanged: if (identityEntryLoader.item) identityEntryLoader.item.emailValue = emailValue
            function clearSecrets() {
                passwordValue = "";
                if (identityEntryLoader.item && typeof identityEntryLoader.item.clearSecrets === "function") {
                    identityEntryLoader.item.clearSecrets();
                }
            }
            function tr(key, fallback) {
                return (identityEntryLoader.item && typeof identityEntryLoader.item.tr === "function")
                    ? identityEntryLoader.item.tr(key, fallback)
                    : fallback;
            }
            function syncBindings() {
                var item = identityEntryLoader.item;
                if (!item) return;
                item.canDismiss = !window.localLocked;
                item.busy = window.busy;
                item.errorText = window.errorText;
                item.deviceReady = window.deviceId.length > 0;
                item.isOfflineEdition = window.isOfflineEdition;
                item.serverMode = window.serverMode;
                item.customServerUrl = String((window.hostResults["server.config.get"] && window.hostResults["server.config.get"].customServer) || "");
                item.offlineGraceExpired = window.offlineGraceExpired;
                item.offlineGraceDaysRemaining = window.offlineGraceDaysRemaining;
                item.mode = identityEntry.mode;
                item.noticeText = identityEntry.noticeText;
                item.passwordValue = identityEntry.passwordValue;
                item.usernameValue = identityEntry.usernameValue;
                item.emailValue = identityEntry.emailValue;
            }
            Loader {
                id: identityEntryLoader
                anchors.fill: parent
                active: typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasOfficialAccount
                source: active ? "AccountEntryPage.qml" : ""
                onLoaded: identityEntry.syncBindings()
            }
            Connections {
                target: window
                function onLocalLockedChanged() { identityEntry.syncBindings(); }
                function onBusyChanged() { identityEntry.syncBindings(); }
                function onErrorTextChanged() { identityEntry.syncBindings(); }
                function onDeviceIdChanged() { identityEntry.syncBindings(); }
                function onServerModeChanged() { identityEntry.syncBindings(); }
                function onHostResultsChanged() { identityEntry.syncBindings(); }
                function onOfflineGraceExpiredChanged() { identityEntry.syncBindings(); }
                function onOfflineGraceDaysRemainingChanged() { identityEntry.syncBindings(); }
            }
            Connections {
                target: identityEntryLoader.item
                ignoreUnknownSignals: true
                function onEmailValueChanged() { if (identityEntryLoader.item) identityEntry.emailValue = identityEntryLoader.item.emailValue; }
                function onGuestRequested() { window.enterAsGuest(); }
                function onBackRequested() { window.closeBindEmailPage(); }
                function onClearErrorRequested() { window.errorText = ""; }
                function onOfflineServerModeRequested(modeVal, urlVal) {
                    window.call("server.config.set", { mode: modeVal, customServer: String(urlVal || "").trim() });
                }
                function onSignInRequested(emailAddress, secret) { window.signIn(emailAddress, secret); }
                function onCreateLocalRequested(displayNameValue, emailAddress, secret) { window.createLocalAccount(displayNameValue, emailAddress, secret); }
                function onUnlockLocalRequested(emailAddress, secret) { window.unlockLocalWorkspace(emailAddress, secret); }
                function onVerificationCodeRequested(emailAddress) { window.requestVerificationCode(emailAddress); }
                function onRegisterRequested(emailAddress, secret, userName, verificationCode) { window.registerAccount(emailAddress, secret, userName, verificationCode); }
                function onPasswordResetCodeRequested(emailAddress) { window.requestPasswordResetCode(emailAddress); }
                function onPasswordResetConfirmRequested(emailAddress, verificationCode, secret) { window.confirmPasswordReset(emailAddress, verificationCode, secret); }
            }
        }
        BeginnerGuideOverlay {
            id: beginnerGuideOverlay
            allowAppMarket: window.appMarketOpen
            targetRectProvider: function(targetKey, coordItem) {
                return windowChrome.guideTargetRect(targetKey, coordItem);
            }
            onCompleted: {
                window.beginnerGuideAutoTriggered = true;
                if (typeof windowController !== "undefined" && windowController && typeof windowController.setBeginnerGuideCompleted === "function") {
                    windowController.setBeginnerGuideCompleted(true);
                }
            }
            onSkipped: {
                window.beginnerGuideAutoTriggered = true;
                if (typeof windowController !== "undefined" && windowController && typeof windowController.setBeginnerGuideCompleted === "function") {
                    windowController.setBeginnerGuideCompleted(true);
                }
            }
            onActionRequested: function(action) { window.handleBeginnerGuideAction(action); }
        }
        Timer {
            id: beginnerGuideAutoOpenTimer
            interval: 900
            repeat: false
            running: window.platformEntered
                && !window.standaloneMode
                && !window.startInTray
                && !window.startMinimized
                && window.visible
                && !window.identityPageOpen
                && !window.localLocked
                && !window.requiresLicense
                && !window.initialRestorePending
                && !window.beginnerGuideAutoTriggered
                && !beginnerGuideOverlay.open
                && typeof windowController !== "undefined"
                && windowController
                && windowController.beginnerGuideCompleted === false
            onTriggered: {
                if (!window.beginnerGuideAutoTriggered
                    && !beginnerGuideOverlay.open
                    && window.visible
                    && !window.identityPageOpen
                    && !window.localLocked
                    && !window.requiresLicense
                    && windowController.beginnerGuideCompleted === false) {
                    window.beginnerGuideAutoTriggered = true;
                    window.openBeginnerGuide();
                }
            }
        }
        Item {
            id: licenseGateOverlay
            anchors.left: parent.left; anchors.right: parent.right; anchors.top: windowChrome.bottom; anchors.bottom: parent.bottom; z: 110
            readonly property bool gateEnabled: (typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasTrialGate !== false)
            readonly property bool showGate: gateEnabled
                && window.requiresLicense
                && !window.softwareLicensed
                && !window.superAdmin
                && !window.identityPageOpen
                && !window.localLocked
            visible: showGate
            function syncBindings() {
                var item = licenseGateLoader.item;
                if (!item) return;
                item.deviceId = window.deviceId;
                item.busy = window.busy;
                item.errorText = window.errorText;
                item.trialMessage = window.trialMessage;
                item.trialDaysTotal = window.trialDaysTotal;
                item.clockRollback = window.trialClockRollback;
            }
            Loader {
                id: licenseGateLoader
                anchors.fill: parent
                active: licenseGateOverlay.showGate
                source: active ? "LicenseGateOverlay.qml" : ""
                onLoaded: licenseGateOverlay.syncBindings()
            }
            Connections {
                target: window
                function onDeviceIdChanged() { licenseGateOverlay.syncBindings(); }
                function onBusyChanged() { licenseGateOverlay.syncBindings(); }
                function onErrorTextChanged() { licenseGateOverlay.syncBindings(); }
                function onTrialMessageChanged() { licenseGateOverlay.syncBindings(); }
                function onTrialDaysTotalChanged() { licenseGateOverlay.syncBindings(); }
                function onTrialClockRollbackChanged() { licenseGateOverlay.syncBindings(); }
            }
            Connections {
                target: licenseGateLoader.item
                ignoreUnknownSignals: true
                function onActivateKeyRequested(licenseKey) {
                    window.errorText = "";
                    window.call("license.activate", { licenseKey: licenseKey });
                }
                function onImportLicenseRequested(licenseJson) {
                    window.errorText = "";
                    window.call("license.import", { licenseJson: licenseJson });
                }
                function onSignInRequested() { window.openIdentityPage("signIn"); }
                function onRefreshRequested() {
                    window.call("license.status", {});
                    window.call("account.restore", {});
                }
                function onLicenseUnlocked() {
                    window.errorText = "";
                    window.call("license.status", {});
                    window.call("account.restore", {});
                }
                function onNotifyRequested(msg) { window.notify(msg); }
            }
        }
        Timer {
            id: startupRestoreGuardTimer
            interval: 6000
            repeat: false
            running: window.initialRestorePending
            onTriggered: window.initialRestorePending = false
        }
        MipoLoadingOverlay {
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: windowChrome.bottom
            anchors.bottom: parent.bottom
            z: 60
            showDelayMs: window.initialRestorePending ? 0 : 260
            active: (window.initialRestorePending
                || ((window.currentPageLoading || headerRefreshFeedback.active) && window.platformEntered))
                && !window.standaloneMode
                && window.activeApp !== "embedded"
                && (window.initialRestorePending || !workspacePages.hasVisiblePageLoader())
            dimBackground: true
            orbSize: 140
            title: window.initialRestorePending
                ? qsTr("正在验证登录并进入记忆图谱…")
                : (localeManager.catalog["loading.title"] || qsTr("正在加载…"))
        }
        Rectangle {
            id: globalToast
            visible: notice.length > 0
            readonly property bool inEmbeddedChrome: window.activeApp === "embedded"
            z: 65
            width: Math.min(inEmbeddedChrome ? Math.max(220, parent.width - 420) : 440,
                            Math.max(200, toastRow.implicitWidth + 30))
            height: inEmbeddedChrome ? 30 : 42
            radius: inEmbeddedChrome ? 10 : 12
            x: inEmbeddedChrome
                ? Math.round((parent.width - width) / 2)
                : Math.max(16, parent.width - width - 16)
            y: inEmbeddedChrome
                ? Math.round((windowChrome.height - height) / 2)
                : Math.max(windowChrome.height + 16, parent.height - height - 16)
            color: themeManager.colors.surfaceElevated; border.color: themeManager.colors.successBorder; border.width: 1
            layer.enabled: true; layer.effect: MultiEffect { shadowEnabled: true; shadowColor: themeManager.colors.shadow; shadowBlur: 0.45; shadowVerticalOffset: 8 }
            RowLayout {
                id: toastRow; anchors.fill: parent; anchors.leftMargin: 12; anchors.rightMargin: 12; spacing: 8
                Rectangle { width: 8; height: 8; radius: 4; color: themeManager.colors.success }
                Label { Layout.fillWidth: true; text: notice; color: themeManager.colors.text; font.pixelSize: 12; font.weight: Font.Medium; elide: Text.ElideRight }
            }
        }
        Timer { id: noticeTimer; interval: 4200; onTriggered: window.notice = "" }
        Timer {
            id: startupUpdateCheckTimer
            interval: 2500
            repeat: false
            running: memoryBridge.ready && !window.standaloneMode && !window.isOfflineEdition
            onTriggered: window.runBackgroundUpdateCheck(true)
        }
        Timer {
            id: startupUpdateRetryTimer
            interval: 30000
            repeat: false
            running: memoryBridge.ready && !window.standaloneMode && !window.isOfflineEdition
            onTriggered: {
                var st = String((window.hostResults["app.update.status"] && window.hostResults["app.update.status"].state) || "idle");
                if (st === "idle" || st === "failed") {
                    window.runBackgroundUpdateCheck(true);
                }
            }
        }
        Timer {
            id: periodicUpdateCheckTimer
            interval: 600000
            repeat: true
            running: memoryBridge.ready && !window.standaloneMode && !window.isOfflineEdition
            onTriggered: window.runBackgroundUpdateCheck(false)
        }
        Timer {
            id: updateProgressPollTimer
            interval: 900
            repeat: true
            running: memoryBridge.ready && !window.standaloneMode && !window.isOfflineEdition
                && Boolean(window.notificationState.mainUpdate && (window.notificationState.mainUpdate.inProgress || window.notificationState.mainUpdate.state === "checking"))
            onTriggered: window.call("app.update.status", {})
        }
        Timer {
            id: idleAutoUpdateTimer
            interval: 10000
            repeat: true
            running: memoryBridge.ready
                && !window.standaloneMode
                && !window.isOfflineEdition
                && !window.updateRestartPending
                && !window.updateExitStarted
                && Boolean(window.notificationState.mainUpdate && window.notificationState.mainUpdate.readyToRestart)
            onTriggered: window.maybeAutoRestartOnIdle()
        }
        Timer {
            interval: 60000; repeat: true
            running: window.signedIn
                && memoryBridge.ready
                && typeof windowController !== "undefined"
                && windowController
                && windowController.autoRefreshEnabled === true
            onTriggered: {
                if (window.sessionExpiresAt > 0 && Date.now() >= window.sessionExpiresAt) {
                    window.forceReLogin(qsTr("云同步登录已过期，本地工作空间与加密记忆已完整保留，可随时重新登录恢复同步。"));
                    window.triggerBackgroundAccountSync(false);
                    return;
                }
                window.triggerBackgroundAccountSync(!window.isOfflineEdition);
            }
        }
        MainResizeHandles { anchors.fill: parent; mainWindow: window }

        Rectangle {
            id: windowInnerBorder
            z: 199
            anchors.fill: parent
            anchors.margins: 1
            enabled: false
            color: "transparent"
            antialiasing: windowController.nativeWindowBorder
            radius: windowController.nativeWindowBorder ? 7 : 0
            border.width: 1
            border.color: themeManager.colors.windowInnerHighlight || "transparent"
            visible: windowOuterBorder.visible
        }

        Rectangle {
            id: windowOuterBorder
            z: 200
            anchors.fill: parent
            enabled: false
            color: "transparent"
            antialiasing: windowController.nativeWindowBorder
            radius: windowController.nativeWindowBorder ? 8 : 0
            border.width: 1
            opacity: windowController.nativeWindowBorder ? 0.45 : 1.0
            border.color: window.active
                ? (themeManager.colors.windowBorder || themeManager.colors.borderStrong)
                : (themeManager.colors.windowBorderInactive || themeManager.colors.border)
            visible: Qt.platform.os !== "osx"
                && !windowController.maximized
                && !windowController.fullScreen
                && window.visibility !== Window.Maximized
                && window.visibility !== Window.FullScreen
        }
    }

    Component {
        id: trayMenuItemComponent
        Platform.MenuItem {
            property string actionName: ""
            property var actionPayload: ({})
            onTriggered: window.handleTrayAction(actionName, actionPayload)
        }
    }
    Component {
        id: trayMenuSeparatorComponent
        Platform.MenuSeparator {}
    }
    Component {
        id: traySubMenuComponent
        Platform.Menu {}
    }

    Platform.SystemTrayIcon {
        id: trayIcon
        visible: window.standaloneMode
            ? (!window.isMacPlatform && window.standaloneMinimizedInTray && !window.exitApproved)
            : window.isWindowsPlatform
        icon.source: (window.standaloneMode && window.standaloneTrayIconUrl.length > 0)
            ? window.standaloneTrayIconUrl
            : (window.isWindowsPlatform
                ? "qrc:/qt/qml/MipoAi/assets/mipo-win-icon.png"
                : "qrc:/qt/qml/MipoAi/assets/mipo-logo.png")
        tooltip: window.standaloneMode
            ? window.standaloneDisplayName
            : (localeManager.catalog["app.title"] || "MIPO HUB")
        menu: Platform.Menu {
            id: trayMenu
            onAboutToShow: window.refreshTodayTraySummary(false)
            Platform.MenuItem { text: window.standaloneMode ? (qsTr("打开 ") + window.standaloneDisplayName) : (localeManager.catalog["tray.open"] || qsTr("打开 MIPO HUB")); onTriggered: window.restoreFromTray() }
            Platform.MenuItem { text: window.standaloneMode ? (qsTr("退出 ") + window.standaloneDisplayName) : (localeManager.catalog["tray.quit"] || qsTr("退出 MIPO HUB")); onTriggered: window.exitApplication() }
        }
        onActivated: function(reason) { if (reason === Platform.SystemTrayIcon.Trigger || reason === Platform.SystemTrayIcon.DoubleClick) window.restoreFromTray(); }
    }

    MainCloseDialog {
        id: closeDialog
        mainWindow: window
        trayAvailable: trayIcon.available || window.isMacPlatform
    }

    Item {
        id: syncActionDialog
        visible: syncDialogLoader.item ? Boolean(syncDialogLoader.item.visible) : false
        function openDialog() {
            if (syncDialogLoader.item && typeof syncDialogLoader.item.openDialog === "function") {
                syncDialogLoader.item.openDialog();
            }
        }
        Loader {
            id: syncDialogLoader
            active: typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasCloudSync
            source: active ? "SyncActionDialog.qml" : ""
            onLoaded: if (item) item.mainWindow = window
        }
    }

    Dialog {
        id: launcherUninstallDialog
        width: 420
        modal: true
        dim: true
        popupType: Qt.platform.os === "osx" ? Popup.Window : Popup.Item
        padding: 22
        anchors.centerIn: Overlay.overlay
        background: Rectangle {
            radius: 14
            color: themeManager.colors.surfaceElevated
            border.color: themeManager.colors.borderStrong
            border.width: 1
        }
        contentItem: ColumnLayout {
            spacing: 14
            Label {
                text: qsTr("确认卸载应用")
                color: themeManager.colors.text
                font.pixelSize: 16
                font.bold: true
            }
            Label {
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                text: window.launcherUninstallTarget
                    ? (qsTr("将从本机移除“") + (window.launcherUninstallTarget.name || window.launcherUninstallTarget.id) + qsTr("”及其安装文件。"))
                    : ""
                color: themeManager.colors.muted
                font.pixelSize: 13
            }
            RowLayout {
                Layout.fillWidth: true
                spacing: 10
                Item { Layout.fillWidth: true }
                MipoButton {
                    text: qsTr("取消")
                    onClicked: launcherUninstallDialog.close()
                }
                MipoButton {
                    variant: "danger"
                    text: qsTr("确认卸载")
                    onClicked: {
                        var target = window.launcherUninstallTarget;
                        launcherUninstallDialog.close();
                        if (!target || !target.id) return;
                        var appId = String(target.id);
                        if (window.returnEmbeddedApp && String(window.returnEmbeddedApp.id || "") === appId) {
                            window.returnEmbeddedApp = null;
                        }
                        if (window.activeEmbeddedApp && String(window.activeEmbeddedApp.id || "") === appId) {
                            window.closeEmbeddedApp();
                        }
                        var res = appRegistry.uninstallApp(appId);
                        if (typeof window.reconcileEmbeddedAppState === "function") {
                            window.reconcileEmbeddedAppState();
                        }
                        window.notify((res && res.ok)
                            ? (qsTr("已卸载「") + (target.name || appId) + "」")
                            : ((res && res.message) ? res.message : qsTr("卸载失败")));
                        window.launcherUninstallTarget = null;
                    }
                }
            }
        }
    }
}
