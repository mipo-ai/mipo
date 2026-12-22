import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Window 6.8
import QtQuick.Dialogs 6.8
import "BrowserLiteParser.js" as LiteParser
import "BrowserState.js" as BrowserState
import "BrowserHook.js" as BrowserHook
import "BrowserMcpEngine.js" as McpEngine

Rectangle {
    id: root
    property var appManifest: ({})
    property bool workspaceActive: true
    property bool overlayOpen: false
    property bool aiSandboxMode: false
    property string lastAiActionText: ""
    property double lastAiActionAt: 0
    property bool aiPaused: false
    property bool aiStopped: false
    property bool aiControlPanelOpen: false
    property string mcpPermissionMode: "approve_actions"
    property bool confirmAllowAllOpen: false
    property bool bridgePaused: false
    property bool bridgeStopped: false
    readonly property bool effectiveAiPaused: root.aiPaused || root.bridgePaused
    readonly property bool effectiveAiStopped: root.aiStopped || root.bridgeStopped
    readonly property bool loading: {
        var index = findTabIndex(activeTabId);
        return index >= 0 && tabsModel.get(index).loading === true;
    }

    signal notifyRequested(string message)
    signal requestOpenAiZone()
    signal tabActivated(string tabId)
    signal mcpReplyReady(string relayRequestId, var replyObject)
    signal activityLogged(string toolName, string outcome, int durationMs, string errorCode, string host, var detail)

    readonly property bool isDark: typeof themeManager !== "undefined" ? themeManager.dark : false
    readonly property var tc: (typeof themeManager !== "undefined" && themeManager.colors) ? themeManager.colors : ({})
    readonly property color cCanvas: tc.canvas || (isDark ? "#070B16" : "#F3F6FC")
    readonly property color cSurface: tc.surface || (isDark ? "#0E1529" : "#FFFFFF")
    readonly property color cSurfaceAlt: tc.surfaceRaised || (isDark ? "#131C35" : "#F7F9FE")
    readonly property color cBorder: tc.border || (isDark ? "#202C4D" : "#DDE4F2")
    readonly property color cText: tc.text || (isDark ? "#F3F6FE" : "#0F172A")
    readonly property color cMuted: tc.muted || (isDark ? "#8A99BC" : "#61708F")
    readonly property color cAccent: tc.accent || (isDark ? "#6382FF" : "#3D5AF1")
    readonly property color cAccentBg: tc.accentSurface || (isDark ? "#141D3D" : "#EDF1FF")
    readonly property color cSuccess: tc.success || (isDark ? "#42C49E" : "#1D8A6B")
    readonly property color cDanger: tc.danger || (isDark ? "#E86A7D" : "#C83E52")

    color: cCanvas

    property int nextTabSeq: 1
    property int nextPrivateWinSeq: 1
    property string activeTabId: ""
    readonly property alias tabsModelRef: tabsModel
    property string searchEngineId: "bing"
    property var bookmarks: BrowserState.DEFAULT_BOOKMARKS.slice()
    property bool showBookmarksBar: true
    property bool restoreTabsOnStartup: true
    property var historyItems: []
    property var closedTabs: []
    property bool splitViewEnabled: false
    property string secondaryTabId: ""
    property bool findBarOpen: false
    property string findQuery: ""
    property string findStatusText: ""
    property bool historyPanelOpen: false
    property bool tabSearchOpen: false
    property bool menuOpen: false
    property bool debugDrawerOpen: false
    property int debugTabIndex: 0
    property var consoleEntries: []
    property var networkEntries: []

    property var dynamicWebViewComp: null
    property bool webViewSupported: false
    property var webViewByTabId: ({})
    property var litePagesByTabId: ({})
    property string liteViewMode: "reader"
    property var pendingMcpOps: ({})
    property var pendingShotHandlers: ({})
    property bool aiBusy: Object.keys(pendingMcpOps).length > 0
    property bool autoFitViewport: true
    property int fitTargetDesktopWidth: 1320
    property var manualZoomTabs: ({})
    property int lastViewportWidth: 0
    property string browserInstanceRole: "ai" // "ai" | "automation"
    property string storagePartitionId: ""
    property string activeAccountPartition: ""

    function effectivePartitionForNewTab() {
        if (root.activeAccountPartition && root.activeAccountPartition.length > 0) {
            return root.activeAccountPartition;
        }
        return String(root.storagePartitionId || "");
    }

    function syncMcpControlState() {
        if (typeof memoryBridge !== "undefined" && memoryBridge && memoryBridge.ready) memoryBridge.call("mcp.activity.read", {});
    }

    function sendMcpControl(action, extra) {
        if (typeof memoryBridge === "undefined" || !memoryBridge || !memoryBridge.ready) return;
        memoryBridge.call("mcp.activity.control", Object.assign({ action: action }, extra || ({})));
    }

    Connections {
        target: typeof memoryBridge !== "undefined" ? memoryBridge : null
        function onReadyChanged() {
            if (typeof memoryBridge !== "undefined" && memoryBridge && memoryBridge.ready) root.syncMcpControlState();
        }
        function onReply(id, method, result) {
            if ((method === "mcp.activity.read" || method === "mcp.activity.control") && result) {
                if (result.paused !== undefined) root.bridgePaused = result.paused === true;
                if (result.stopped !== undefined) root.bridgeStopped = result.stopped === true;
                if (result.permissionMode) root.mcpPermissionMode = String(result.permissionMode);
            }
        }
    }

    onAiPausedChanged: bridgePaused = aiPaused
    onAiStoppedChanged: bridgeStopped = aiStopped

    Connections {
        target: typeof browserHelper !== "undefined" ? browserHelper : null
        ignoreUnknownSignals: true
        function onScreenshotCaptured(respId, ok, b64, err) {
            var handler = root.pendingShotHandlers[respId];
            if (!handler) return;
            var next = Object.assign({}, root.pendingShotHandlers);
            delete next[respId];
            root.pendingShotHandlers = next;
            handler(ok, b64, err);
        }
        function onDevToolsShortcutRequested(nativeOpened) {
            if (!root.workspaceActive || !root.visible) return;
            if (!nativeOpened) root.toggleConsoleDrawer();
        }
        function onContextActionRequested(action, payload) {
            if (!root.workspaceActive || !root.visible) return;
            var act = String(action || "");
            if (act === "view_source") root.viewActivePageSource();
            else if (act === "save_page") root.saveActivePageHtml();
            else if (act === "print") root.printActivePage();
            else if (act === "toggle_console") root.toggleConsoleDrawer();
            else if (act === "copy_url") root.notifyRequested(qsTr("已复制当前网址"));
        }
    }

    ListModel { id: tabsModel }

    function normalizeUrl(raw) { return BrowserState.resolveInputToUrl(raw, searchEngineId); }
    function hostOf(urlStr) { return LiteParser.hostOf(urlStr); }
    function describeMcpAction(toolName, args) { return BrowserHook.describeMcpAction(toolName, args); }

    function createOneShot(name, intervalMs) {
        var t = Qt.createQmlObject('import QtQuick 6.8; Timer { repeat: false }', root, name);
        t.interval = intervalMs;
        return t;
    }

    function defaultWebUserAgent() {
        if (Qt.platform.os === "osx") {
            return "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.2 Safari/605.1.15";
        }
        if (Qt.platform.os === "windows") {
            return "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
        }
        return "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
    }

    function ensureWebViewComp() {
        if (dynamicWebViewComp !== null) return dynamicWebViewComp;
        try {
            var comp = Qt.createQmlObject('import QtQuick 6.8; import QtWebView; Component { WebView { anchors.fill: parent; visible: parent ? parent.visible : false } }', root, "MipoBrowserDynamicWebView");
            if (comp) { dynamicWebViewComp = comp; webViewSupported = true; return dynamicWebViewComp; }
        } catch (err) {
            console.warn("QtWebView unavailable, checking native WebView backend:", err);
        }
        if (typeof nativeWebViewAvailable !== "undefined" && nativeWebViewAvailable) {
            try {
                var nativeComp = Qt.createQmlObject('import QtQuick 6.8; import MipoNativeWebView 1.0; Component { NativeWebView { anchors.fill: parent; visible: parent ? parent.visible : false } }', root, "MipoBrowserNativeWebView");
                if (nativeComp) { dynamicWebViewComp = nativeComp; webViewSupported = true; return dynamicWebViewComp; }
            } catch (err2) {
                console.warn("NativeWebView unavailable:", err2);
            }
        }
        dynamicWebViewComp = null; webViewSupported = false;
        return dynamicWebViewComp;
    }

    function findTabIndex(tabId) {
        for (var i = 0; i < tabsModel.count; i++) if (tabsModel.get(i).tabId === tabId) return i;
        return -1;
    }

    function tabSnapshotObj(idx) {
        if (idx < 0 || idx >= tabsModel.count) return null;
        var row = tabsModel.get(idx);
        return {
            tab_id: row.tabId, window_id: row.windowId, url: row.url,
            title: row.title || (row.isBlank ? qsTr("新标签页") : (row.url || qsTr("加载中"))),
            active: row.tabId === root.activeTabId, loading: row.loading,
            can_go_back: row.canGoBack, can_go_forward: row.canGoForward,
            ai_group: row.aiGroup, private_window: row.isPrivate
        };
    }

    function activeTabObj() { return tabSnapshotObj(findTabIndex(activeTabId)); }
    function activeWebView() { return webViewByTabId[activeTabId] || null; }
    function activeLitePage() { return litePagesByTabId[activeTabId] || null; }
    function litePageFor(tabId) { return litePagesByTabId[tabId] || null; }
    function tabZoomFor(tabId) {
        var idx = findTabIndex(tabId);
        return idx >= 0 && tabsModel.get(idx).zoom ? Number(tabsModel.get(idx).zoom) : 100;
    }

    function syncAddressBarFromActive() {
        if (typeof navBar !== "undefined" && navBar) navBar.syncFromActive();
    }

    function stateFilePath() {
        if (typeof appRegistry === "undefined" || !appRegistry.appsRootPath) return "";
        if (root.aiSandboxMode) {
            var suffix = root.browserInstanceRole === "automation" ? "-automation" : "-ai";
            return appRegistry.appsRootPath() + "/.browser-state" + suffix + ".json";
        }
        return appRegistry.appsRootPath() + "/.browser-state.json";
    }

    function saveBrowserState() {
        var path = stateFilePath();
        if (!path || typeof appRegistry.writeTextFile !== "function") return;
        var session = root.aiSandboxMode ? null : BrowserState.serializeTabsForSession(tabListForFullState(), root.activeTabId);
        appRegistry.writeTextFile(path, JSON.stringify({
            searchEngineId: searchEngineId, bookmarks: bookmarks.slice(0, 60),
            showBookmarksBar: showBookmarksBar, restoreTabsOnStartup: restoreTabsOnStartup,
            savedSession: session, historyItems: historyItems.slice(0, 120)
        }, null, 2));
    }

    function loadBrowserState() {
        var path = stateFilePath();
        if (!path || typeof appRegistry.readTextFile !== "function") return null;
        var res = appRegistry.readTextFile(path);
        if (!res || !res.ok || !res.content) return null;
        try {
            var st = JSON.parse(String(res.content));
            if (st.searchEngineId) searchEngineId = String(st.searchEngineId);
            if (Array.isArray(st.bookmarks)) bookmarks = st.bookmarks.slice(0, 60);
            if (typeof st.showBookmarksBar === "boolean") showBookmarksBar = st.showBookmarksBar;
            if (typeof st.restoreTabsOnStartup === "boolean") restoreTabsOnStartup = st.restoreTabsOnStartup;
            if (Array.isArray(st.historyItems)) historyItems = st.historyItems.slice(0, 150);
            return st.savedSession || null;
        } catch (e) { return null; }
    }

    function tabListForFullState() {
        var out = [];
        for (var i = 0; i < tabsModel.count; i++) {
            var r = tabsModel.get(i);
            out.push({ tabId: r.tabId, url: r.url, title: r.title, pinned: r.pinned, isBlank: r.isBlank, isPrivate: r.isPrivate, aiGroup: r.aiGroup, zoom: r.zoom });
        }
        return out;
    }

    TextEdit { id: browserClipHelper; visible: false }
    function copyTextToClipboard(txt, toastMsg) { browserClipHelper.text = String(txt || ""); browserClipHelper.selectAll(); browserClipHelper.copy(); if (toastMsg) notifyRequested(toastMsg); }
    function isCurrentTabBookmarked() { var t = activeTabObj(); return t ? BrowserState.isBookmarked(bookmarks, t.url) : false; }
    function toggleBookmarkCurrent() {
        var t = activeTabObj();
        if (!t || !t.url) { notifyRequested(qsTr("当前为空白页，无法收藏")); return; }
        var res = BrowserState.toggleBookmark(bookmarks, { url: t.url, title: t.title });
        bookmarks = res.list; saveBrowserState();
        notifyRequested(res.added ? (qsTr("已收藏：") + (t.title || t.url)) : qsTr("已从书签移除"));
    }
    function addBookmarkEntry(title, rawUrl) {
        var url = normalizeUrl(rawUrl); if (!url) return;
        bookmarks = BrowserState.toggleBookmark(BrowserState.removeBookmark(bookmarks, url), { url: url, title: title || hostOf(url) }).list;
        saveBrowserState(); notifyRequested(qsTr("已添加到书签栏"));
    }
    function removeBookmark(url) { bookmarks = BrowserState.removeBookmark(bookmarks, url); saveBrowserState(); }
    function toggleBookmarksBar() { showBookmarksBar = !showBookmarksBar; saveBrowserState(); }
    function toggleRestoreTabsOnStartup() { restoreTabsOnStartup = !restoreTabsOnStartup; saveBrowserState(); notifyRequested(restoreTabsOnStartup ? qsTr("已开启启动恢复标签页") : qsTr("已关闭启动恢复标签页")); }
    function switchTabByOffset(delta) { if (tabsModel.count > 1) activateTab(tabsModel.get((Math.max(0, findTabIndex(activeTabId)) + delta + tabsModel.count) % tabsModel.count).tabId); }
    function switchTabByIndex(idx) { if (tabsModel.count > 0) activateTab(tabsModel.get(idx < 0 ? (tabsModel.count - 1) : Math.min(idx, tabsModel.count - 1)).tabId); }
    function closeTabsToRight(tabId) {
        var pivot = findTabIndex(tabId); if (pivot < 0) return;
        for (var i = tabsModel.count - 1; i > pivot; i--) if (tabsModel.get(i).pinned !== true) closeTab(tabsModel.get(i).tabId);
        activateTab(tabId);
    }
    function stopActiveTab() { if (webViewSupported) { var v = activeWebView(); if (v && typeof v.stop === "function") v.stop(); } }

    function recordVisitHistory(tabId, targetUrl, title) {
        var idx = findTabIndex(tabId);
        if (idx >= 0 && tabsModel.get(idx).isPrivate === true) return;
        if (!targetUrl || targetUrl === "about:blank") return;
        historyItems = BrowserState.appendHistory(historyItems, { url: targetUrl, title: title || hostOf(targetUrl), visitedAt: Date.now() });
        saveBrowserState();
    }

    function cycleSearchEngine() {
        searchEngineId = BrowserState.nextEngineId(searchEngineId);
        saveBrowserState();
        notifyRequested(qsTr("搜索引擎已切换为 ") + BrowserState.findEngine(searchEngineId).name);
    }

    function tabListForSearch() {
        var out = [];
        for (var i = 0; i < tabsModel.count; i++) {
            var row = tabsModel.get(i);
            out.push({ tabId: row.tabId, title: row.title, url: row.url, pinned: row.pinned === true, isBlank: row.isBlank === true });
        }
        return out;
    }

    function updateLiteHistoryMeta(tabId, pageObj) {
        var idxNow = findTabIndex(tabId);
        if (idxNow < 0 || !pageObj) return;
        tabsModel.setProperty(idxNow, "canGoBack", pageObj.historyIdx > 0);
        tabsModel.setProperty(idxNow, "canGoForward", pageObj.historyIdx >= 0 && pageObj.historyIdx < pageObj.history.length - 1);
    }

    function fetchLiteTab(tabId, targetUrl, pushHistory) {
        var idxNow = findTabIndex(tabId);
        if (idxNow < 0) return;
        var headersJson = JSON.stringify({
            "User-Agent": "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 MIPO-Browser/1.5",
            "Accept": "text/html,application/xhtml+xml,application/xml;q=0.9,application/json,*/*;q=0.8"
        });
        var res = (typeof appRegistry !== "undefined" && appRegistry.sendHttpRequest)
            ? appRegistry.sendHttpRequest("GET", targetUrl, headersJson, "", 12000)
            : { ok: false, statusCode: 0, error: qsTr("网络请求服务未就绪"), body: "", durationMs: 0 };
        var built = BrowserState.createLitePageRecord(targetUrl, res, litePagesByTabId[tabId], pushHistory, hostOf, LiteParser);
        var pageObj = built.pageObj;
        var nextLite = Object.assign({}, litePagesByTabId);
        nextLite[tabId] = pageObj;
        litePagesByTabId = nextLite;

        var idxAfter = findTabIndex(tabId);
        if (idxAfter >= 0) {
            tabsModel.setProperty(idxAfter, "url", targetUrl);
            tabsModel.setProperty(idxAfter, "title", pageObj.title);
            tabsModel.setProperty(idxAfter, "loading", false);
            tabsModel.setProperty(idxAfter, "loadProgress", 100);
            updateLiteHistoryMeta(tabId, pageObj);
        }

        var nextNet = (networkEntries || []).slice(-199);
        nextNet.push(built.netEntry);
        networkEntries = nextNet;
        if (built.errText) {
            var nextCons = (consoleEntries || []).slice(-199);
            nextCons.push({ level: "error", text: "GET " + targetUrl + " -> " + built.errText, ts: Date.now() });
            consoleEntries = nextCons;
        }
        recordVisitHistory(tabId, targetUrl, pageObj.title);
        if (tabId === activeTabId) syncAddressBarFromActive();
    }

    function createTab(initialUrl, options) {
        options = options || ({});
        var id = "tab_" + (nextTabSeq++);
        var windowId = String(options.windowId || (root.aiSandboxMode ? "win_ai" : "win_main"));
        var aiGroup = root.aiSandboxMode ? true : (options.aiGroup === true);
        var isPrivate = options.isPrivate === true;
        var pinned = options.pinned === true;
        var targetUrl = initialUrl ? normalizeUrl(initialUrl) : "";
        var isBlank = targetUrl.length === 0;
        var tabPartition = String(options.partition || root.effectivePartitionForNewTab() || "");
        tabsModel.append({
            tabId: id, windowId: windowId, url: targetUrl,
            title: isBlank ? (aiGroup ? qsTr("AI 沙箱标签页") : qsTr("新标签页")) : hostOf(targetUrl),
            isBlank: isBlank, loading: !isBlank, loadProgress: isBlank ? 0 : 12,
            canGoBack: false, canGoForward: false, aiGroup: aiGroup, isPrivate: isPrivate,
            pinned: pinned, zoom: Number(options.zoom || 100), partition: tabPartition
        });
        var shouldActivate = root.aiSandboxMode
            ? (options.activate !== false || activeTabId.length === 0)
            : (!aiGroup && (options.activate !== false || activeTabId.length === 0));
        if (shouldActivate || activeTabId.length === 0) {
            activeTabId = id;
            syncAddressBarFromActive();
        }
        if (!isBlank && !root.webViewSupported) Qt.callLater(function() { root.fetchLiteTab(id, targetUrl, true); });
        return id;
    }

    function closeTab(tabId) {
        var idx = findTabIndex(tabId);
        if (idx < 0) return false;
        var closing = tabsModel.get(idx);
        if (!closing.isBlank && !closing.isPrivate && closing.url) {
            var cList = closedTabs.slice();
            cList.unshift({ url: closing.url, title: closing.title || closing.url });
            if (cList.length > 25) cList = cList.slice(0, 25);
            closedTabs = cList;
        }
        var removingActive = (tabId === activeTabId);
        var removingSecondary = (tabId === secondaryTabId);
        var viewsCopy = Object.assign({}, webViewByTabId); delete viewsCopy[tabId]; webViewByTabId = viewsCopy;
        var liteCopy = Object.assign({}, litePagesByTabId); delete liteCopy[tabId]; litePagesByTabId = liteCopy;
        if (tabsModel.count <= 1) {
            tabsModel.set(0, { tabId: tabsModel.get(0).tabId, windowId: "win_main", url: "", title: qsTr("新标签页"), isBlank: true, loading: false, loadProgress: 0, canGoBack: false, canGoForward: false, aiGroup: false, isPrivate: false, pinned: false, zoom: 100 });
            splitViewEnabled = false; secondaryTabId = ""; syncAddressBarFromActive(); saveBrowserState();
            return true;
        }
        tabsModel.remove(idx, 1);
        if (removingSecondary) { splitViewEnabled = false; secondaryTabId = ""; }
        if (removingActive && tabsModel.count > 0) {
            activeTabId = tabsModel.get(Math.min(idx, tabsModel.count - 1)).tabId;
            if (activeTabId === secondaryTabId) { splitViewEnabled = false; secondaryTabId = ""; }
            syncAddressBarFromActive();
        }
        saveBrowserState();
        return true;
    }

    function togglePinTab(tabId) {
        var idx = findTabIndex(tabId);
        if (idx < 0) return;
        var nextPin = !(tabsModel.get(idx).pinned === true);
        tabsModel.setProperty(idx, "pinned", nextPin);
        var targetPos = 0;
        for (var i = 0; i < tabsModel.count; i++) {
            if (i !== idx && tabsModel.get(i).pinned === true) targetPos++;
        }
        if (nextPin && idx > targetPos) tabsModel.move(idx, targetPos, 1);
        else if (!nextPin && idx < targetPos) tabsModel.move(idx, targetPos, 1);
    }

    function duplicateTab(tabId) {
        var idx = findTabIndex(tabId);
        if (idx < 0) return;
        var row = tabsModel.get(idx);
        createTab(row.url, { activate: true, isPrivate: row.isPrivate, zoom: row.zoom });
    }

    function reopenClosedTab() {
        if (!closedTabs || closedTabs.length === 0) return;
        var next = closedTabs.slice();
        var item = next.shift();
        closedTabs = next;
        createTab(item.url, { activate: true });
    }

    function closeOtherTabs(keepTabId) {
        for (var i = tabsModel.count - 1; i >= 0; i--) {
            var row = tabsModel.get(i);
            if (row.tabId !== keepTabId && row.pinned !== true) closeTab(row.tabId);
        }
        activateTab(keepTabId);
    }

    function toggleSplitView() {
        if (splitViewEnabled) { splitViewEnabled = false; secondaryTabId = ""; return; }
        var other = "";
        for (var i = 0; i < tabsModel.count; i++) {
            if (tabsModel.get(i).tabId !== activeTabId) { other = tabsModel.get(i).tabId; break; }
        }
        if (!other) other = createTab("", { activate: false });
        secondaryTabId = other;
        splitViewEnabled = true;
    }

    function openTabInSplit(tabId) {
        if (tabId === activeTabId) { toggleSplitView(); return; }
        secondaryTabId = tabId;
        splitViewEnabled = true;
    }

    function swapSplitPanes() {
        if (!splitViewEnabled || !secondaryTabId) return;
        var oldA = activeTabId;
        activeTabId = secondaryTabId;
        secondaryTabId = oldA;
        syncAddressBarFromActive();
    }

    function computeAutoFitZoomForWidth(viewportWidth) {
        var w = Number(viewportWidth || root.lastViewportWidth || root.width || 0);
        if (!root.autoFitViewport || w <= 260) return 100;
        if (w >= root.fitTargetDesktopWidth - 20) return 100;
        return Math.max(55, Math.min(100, Math.floor((w / root.fitTargetDesktopWidth) * 100)));
    }

    function applyNativeOrCssZoom(tabId, pct) {
        if (!root.webViewSupported) return;
        var v = webViewByTabId[tabId];
        var usedNative = false;
        if (tabId === root.activeTabId
            && typeof browserHelper !== "undefined"
            && browserHelper
            && typeof browserHelper.setPageZoom === "function") {
            try {
                usedNative = browserHelper.setPageZoom(root.Window.window, pct / 100.0) === true;
            } catch (e) {
                usedNative = false;
            }
        }
        if (v && typeof v.runJavaScript === "function") {
            if (usedNative) {
                v.runJavaScript("if(document&&document.documentElement&&document.documentElement.style.zoom)document.documentElement.style.zoom='';", function() {});
            } else {
                v.runJavaScript("if(document&&document.documentElement)document.documentElement.style.zoom='" + (pct / 100.0) + "';", function() {});
            }
        }
    }

    function applyTabZoom(tabId, pct, isAuto) {
        var idx = findTabIndex(tabId);
        if (idx < 0) return;
        var clamped = BrowserState.clampZoom(pct);
        if (isAuto !== true) {
            var nextManual = Object.assign({}, root.manualZoomTabs);
            nextManual[String(tabId)] = true;
            root.manualZoomTabs = nextManual;
        }
        tabsModel.setProperty(idx, "zoom", clamped);
        applyNativeOrCssZoom(tabId, clamped);
    }

    function toggleAutoFitViewport() {
        root.autoFitViewport = !root.autoFitViewport;
        var nextManual = Object.assign({}, root.manualZoomTabs);
        delete nextManual[String(root.activeTabId)];
        root.manualZoomTabs = nextManual;
        syncAutoFitForTab(root.activeTabId, root.lastViewportWidth || root.width, true);
        notifyRequested(root.autoFitViewport ? qsTr("已开启页面自动适配（防止宽屏网页右侧裁切）") : qsTr("已切换为 100% 原始比例"));
    }

    function syncAutoFitForTab(tabId, viewportWidth, inspectOverflow) {
        var tid = String(tabId || root.activeTabId || "");
        if (!tid) return;
        var idx = findTabIndex(tid);
        if (idx < 0 || tabsModel.get(idx).isBlank === true) return;
        if (Number(viewportWidth || 0) > 200) root.lastViewportWidth = Math.round(Number(viewportWidth));

        if (root.manualZoomTabs[tid] === true) {
            applyNativeOrCssZoom(tid, tabZoomFor(tid));
            return;
        }
        var basePct = root.autoFitViewport ? computeAutoFitZoomForWidth(viewportWidth) : 100;
        applyTabZoom(tid, basePct, true);

        if (inspectOverflow === true && root.autoFitViewport && root.webViewSupported) {
            var v = webViewByTabId[tid];
            if (v && typeof v.runJavaScript === "function") {
                v.runJavaScript("(function(){try{var d=document.documentElement,b=document.body;var cw=(d&&d.clientWidth)||window.innerWidth||0;var sw=Math.max((d&&d.scrollWidth)||0,(b&&b.scrollWidth)||0);return {cw:cw,sw:sw};}catch(e){return {cw:0,sw:0};}})()", function(res) {
                    if (!res || !root.autoFitViewport || root.manualZoomTabs[tid] === true) return;
                    var cw = Number(res.cw || 0);
                    var sw = Number(res.sw || 0);
                    if (cw > 300 && sw > cw + 24 && sw <= 2400) {
                        var refined = Math.max(55, Math.min(basePct, Math.floor(basePct * (cw / sw) * 0.98)));
                        if (refined < basePct - 1) {
                            applyTabZoom(tid, refined, true);
                        }
                    }
                });
            }
        }
    }

    function toggleFindBar() {
        findBarOpen = !findBarOpen;
        if (findBarOpen) findBar.focusInput();
        else closeFindBar();
    }

    function closeFindBar() {
        findBarOpen = false; findStatusText = "";
        if (root.webViewSupported && activeWebView() && activeWebView().runJavaScript) {
            activeWebView().runJavaScript("if(window.getSelection)window.getSelection().removeAllRanges();", function() {});
        }
    }

    function findInActiveTab(forward) {
        var q = String(findQuery || "");
        if (!q) { findStatusText = ""; return; }
        if (root.webViewSupported) {
            var v = activeWebView();
            if (v && typeof v.runJavaScript === "function") {
                var js = "var found=window.find(" + JSON.stringify(q) + ",false," + (!forward ? "true" : "false") + ",true,false,false,false); var txt=(document.body&&document.body.innerText)||''; var re=new RegExp(" + JSON.stringify(q.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')) + ",'gi'); var m=txt.match(re); return {ok:!!found, total:m?m.length:0};";
                runViewScript(v, js, function(res) {
                    if (res.ok && res.value) root.findStatusText = qsTr("匹配 ") + (res.value.total || 0) + qsTr(" 处");
                });
                return;
            }
        }
        var p = activeLitePage();
        var n = p ? BrowserState.countTextMatches(p.plainText || p.html || "", q) : 0;
        findStatusText = n > 0 ? (qsTr("共找到 ") + n + qsTr(" 处")) : qsTr("无匹配");
    }

    function clearHistory() { historyItems = []; saveBrowserState(); notifyRequested(qsTr("已清空浏览历史")); }

    function viewActivePageSource() {
        if (!root.webViewSupported) { liteViewMode = "source"; return; }
        var v = activeWebView();
        if (!v) return;
        runViewScript(v, "return document.documentElement?document.documentElement.outerHTML:'';", function(res) {
            if (res.ok) {
                var html = String(res.value || "");
                var b64Url = "data:text/plain;charset=utf-8," + encodeURIComponent(html);
                createTab(b64Url, { activate: true });
            }
        });
    }

    function saveActivePageHtml() {
        if (typeof appRegistry === "undefined" || !appRegistry.writeTextFile) { notifyRequested(qsTr("当前环境不支持保存文件")); return; }
        saveHtmlDialog.open();
    }

    function exportHtmlToPath(localPath) {
        if (!localPath || typeof appRegistry === "undefined" || !appRegistry.writeTextFile) return;
        if (!root.webViewSupported) {
            var p = activeLitePage();
            var r1 = appRegistry.writeTextFile(localPath, p ? String(p.html || "") : "");
            notifyRequested(r1 && r1.ok ? (qsTr("已保存网页至 ") + localPath) : qsTr("保存失败"));
            return;
        }
        var v = activeWebView();
        if (!v) return;
        runViewScript(v, "return document.documentElement?document.documentElement.outerHTML:'';", function(res) {
            if (res.ok) { var r2 = appRegistry.writeTextFile(localPath, String(res.value || "")); notifyRequested(r2 && r2.ok ? (qsTr("已保存网页至 ") + localPath) : qsTr("保存失败")); }
        });
    }
    function printActivePage() { var v = activeWebView(); if (root.webViewSupported && v && typeof v.runJavaScript === "function") v.runJavaScript("window.print();", function() {}); else openActiveExternally(); }
    function openActiveExternally() { var t = activeTabObj(); if (t && t.url) Qt.openUrlExternally(t.url); }
    function toggleMenuPopup(anchorItem) { menuPopup.toggleForAnchor(anchorItem); }
    function openPageContextMenu(anchorItem, localX, localY) {
        if (menuPopup.opened) menuPopup.close();
        if (tabSearchPopup.opened) tabSearchPopup.close();
        pageContextMenu.openForTarget(anchorItem, localX, localY);
    }
    function toggleConsoleDrawer() {
        debugDrawerOpen = !debugDrawerOpen;
        if (debugDrawerOpen) refreshActiveDebugLogs();
    }
    function openDevTools(allowDrawerFallback) {
        var opened = false;
        var v = activeWebView();
        if (v && typeof v.openDevTools === "function") {
            try { opened = Boolean(v.openDevTools()); } catch (e) {}
        }
        if (!opened && typeof browserHelper !== "undefined" && browserHelper && typeof browserHelper.openDevTools === "function") {
            try { opened = Boolean(browserHelper.openDevTools(Window.window)); } catch (e2) {}
        }
        if (!opened && allowDrawerFallback !== false) {
            toggleConsoleDrawer();
        }
        return opened;
    }
    function evaluateConsoleExpression(expr) {
        var code = String(expr || "").trim();
        if (!code) return;
        var nextLog = (consoleEntries || []).slice(-198);
        nextLog.push({ level: "info", text: "> " + code, ts: Date.now() });
        consoleEntries = nextLog;
        var v = activeWebView();
        if (!v) {
            var noPage = (consoleEntries || []).slice(-198);
            noPage.push({ level: "warn", text: qsTr("当前为空白页，请先打开网页后再执行控制台表达式"), ts: Date.now() });
            consoleEntries = noPage;
            return;
        }
        runViewScript(v, "var __r = (0, eval)(" + JSON.stringify(code) + "); return (__r === undefined) ? 'undefined' : __r;", function(res) {
            var entries = (root.consoleEntries || []).slice(-198);
            if (res && res.ok) {
                var formatted = (typeof res.value === "string") ? res.value : JSON.stringify(res.value);
                entries.push({ level: "log", text: "← " + String(formatted), ts: Date.now() });
            } else {
                entries.push({ level: "error", text: String((res && res.error) || qsTr("执行失败")), ts: Date.now() });
            }
            root.consoleEntries = entries;
        });
    }

    function activateTab(tabId) {
        if (findTabIndex(tabId) < 0) return false;
        activeTabId = tabId;
        syncAddressBarFromActive();
        saveBrowserState();
        tabActivated(tabId);
        return true;
    }

    function navigateTab(tabId, rawUrl) {
        var target = normalizeUrl(rawUrl);
        if (!target) return false;
        var idx = findTabIndex(tabId);
        if (idx < 0) return false;
        tabsModel.setProperty(idx, "url", target); tabsModel.setProperty(idx, "isBlank", false);
        tabsModel.setProperty(idx, "loading", true); tabsModel.setProperty(idx, "loadProgress", 20);
        tabsModel.setProperty(idx, "title", hostOf(target));
        if (tabId === activeTabId) syncAddressBarFromActive();
        if (root.webViewSupported) { var view = webViewByTabId[tabId]; if (view && String(view.url || "") !== target) view.url = target; }
        else Qt.callLater(function() { root.fetchLiteTab(tabId, target, true); });
        saveBrowserState();
        return true;
    }

    function openBlankInActive() {
        var idx = findTabIndex(activeTabId);
        if (idx < 0) { createTab("", { activate: true }); return; }
        tabsModel.setProperty(idx, "url", ""); tabsModel.setProperty(idx, "title", qsTr("新标签页"));
        tabsModel.setProperty(idx, "isBlank", true); tabsModel.setProperty(idx, "loading", false); tabsModel.setProperty(idx, "loadProgress", 0);
        syncAddressBarFromActive();
    }

    function goBackTab(tabId) {
        if (root.webViewSupported) { var v = webViewByTabId[tabId]; if (v && v.canGoBack) v.goBack(); return; }
        var p = litePagesByTabId[tabId];
        if (p && p.history && p.historyIdx > 0) {
            var nextLite = Object.assign({}, litePagesByTabId);
            var copy = Object.assign({}, p); copy.historyIdx = p.historyIdx - 1; nextLite[tabId] = copy; litePagesByTabId = nextLite;
            fetchLiteTab(tabId, copy.history[copy.historyIdx], false);
        }
    }

    function goForwardTab(tabId) {
        if (root.webViewSupported) { var v = webViewByTabId[tabId]; if (v && v.canGoForward) v.goForward(); return; }
        var p = litePagesByTabId[tabId];
        if (p && p.history && p.historyIdx >= 0 && p.historyIdx < p.history.length - 1) {
            var nextLite = Object.assign({}, litePagesByTabId);
            var copy = Object.assign({}, p); copy.historyIdx = p.historyIdx + 1; nextLite[tabId] = copy; litePagesByTabId = nextLite;
            fetchLiteTab(tabId, copy.history[copy.historyIdx], false);
        }
    }

    function reloadActiveTab() {
        if (root.webViewSupported) { var view = activeWebView(); if (view && typeof view.reload === "function") view.reload(); return; }
        var idx = findTabIndex(activeTabId);
        if (idx >= 0) { var row = tabsModel.get(idx); if (!row.isBlank && row.url) fetchLiteTab(activeTabId, row.url, false); }
    }

    function injectHookIntoView(view) {
        if (view && typeof view.runJavaScript === "function") view.runJavaScript(BrowserHook.hookBootstrapScript(), function() {});
    }

    function runViewScript(view, bodyJs, callback) {
        if (!view || typeof view.runJavaScript !== "function") {
            callback({ ok: false, error: qsTr("当前标签页为空白页，请先使用 browser.open_tab 或 browser.navigate 打开网页") });
            return;
        }
        var script = BrowserHook.hookBootstrapScript() + ";(function(){try{return JSON.stringify((function(){" + bodyJs + "})());}catch(e){return JSON.stringify({__mipo_err:String(e&&e.message?e.message:e)});}})();";
        view.runJavaScript(script, function(raw) {
            if (raw === undefined || raw === null) { callback({ ok: true, value: null }); return; }
            if (typeof raw === "string") {
                try {
                    var parsed = JSON.parse(raw);
                    if (parsed && parsed.__mipo_err) callback({ ok: false, error: parsed.__mipo_err });
                    else callback({ ok: true, value: parsed });
                    return;
                } catch (e) { callback({ ok: true, value: raw }); return; }
            }
            if (raw && raw.__mipo_err) callback({ ok: false, error: raw.__mipo_err });
            else callback({ ok: true, value: raw });
        });
    }

    function refreshActiveDebugLogs() {
        var view = activeWebView();
        if (!view) { consoleEntries = []; networkEntries = []; return; }
        runViewScript(view, "return {c:window.__mipo.consoleLogs.slice(-80),n:window.__mipo.networkLogs.slice(-80).map(function(r){return {request_id:r.request_id,method:r.method,url:r.url,status:r.status,ok:r.ok,duration_ms:r.duration_ms};})};", function(res) {
            if (res.ok && res.value) { consoleEntries = res.value.c || []; networkEntries = res.value.n || []; }
        });
    }

    function resolveTargetTabId(args) {
        if (args && args.tab_id) {
            var explicitIdx = findTabIndex(String(args.tab_id));
            if (explicitIdx >= 0 && (root.aiSandboxMode || tabsModel.get(explicitIdx).aiGroup === true)) return String(args.tab_id);
        }
        if (root.aiSandboxMode) {
            if (activeTabId && findTabIndex(activeTabId) >= 0) return activeTabId;
            return createTab("", { activate: true, aiGroup: true });
        }
        for (var i = tabsModel.count - 1; i >= 0; i--) if (tabsModel.get(i).aiGroup === true) return tabsModel.get(i).tabId;
        return createTab("", { activate: false, aiGroup: true });
    }

    function clearShotHandler(relayRequestId) {
        var key = "shot_" + relayRequestId;
        if (!pendingShotHandlers[key]) return;
        var next = Object.assign({}, pendingShotHandlers); delete next[key]; pendingShotHandlers = next;
    }

    function takeOp(relayRequestId) {
        clearShotHandler(relayRequestId);
        var op = pendingMcpOps[relayRequestId];
        if (!op) return false;
        if (op.watchdog) { op.watchdog.stop(); op.watchdog.destroy(); }
        var next = Object.assign({}, pendingMcpOps); delete next[relayRequestId]; pendingMcpOps = next;
        return true;
    }

    function completeMcpText(relayRequestId, rpcId, toolName, startedAt, host, detail, dataObj) {
        if (!takeOp(relayRequestId)) return;
        var textOut = typeof dataObj === "string" ? dataObj : JSON.stringify(dataObj, null, 2);
        mcpReplyReady(relayRequestId, { jsonrpc: "2.0", id: rpcId, result: { content: [{ type: "text", text: textOut }], isError: false } });
        activityLogged(toolName, "succeeded", Math.max(0, Date.now() - startedAt), "", host || "", detail || ({}));
        if (debugDrawerOpen) Qt.callLater(refreshActiveDebugLogs);
    }

    function completeMcpImage(relayRequestId, rpcId, toolName, startedAt, host, detail, base64Png, caption) {
        if (!takeOp(relayRequestId)) return;
        mcpReplyReady(relayRequestId, { jsonrpc: "2.0", id: rpcId, result: { content: [{ type: "image", data: base64Png, mimeType: "image/png" }, { type: "text", text: caption }], isError: false } });
        activityLogged(toolName, "succeeded", Math.max(0, Date.now() - startedAt), "", host || "", detail || ({}));
    }

    function failMcpCall(relayRequestId, rpcId, toolName, startedAt, host, detail, code, message) {
        if (!takeOp(relayRequestId)) return;
        mcpReplyReady(relayRequestId, { jsonrpc: "2.0", id: rpcId, result: { content: [{ type: "text", text: String(code || "BROWSER_ERROR") + ": " + String(message || qsTr("操作失败")) }], isError: true } });
        activityLogged(toolName, "failed", Math.max(0, Date.now() - startedAt), String(code || "BROWSER_ERROR"), host || "", detail || ({}));
    }

    function waitForTabLoad(tabId, timeoutMs, callback) {
        var started = Date.now();
        function check() {
            var idx = findTabIndex(tabId);
            if (idx < 0) { callback({ ok: false, error: qsTr("标签页已关闭") }); return; }
            var row = tabsModel.get(idx);
            if (!row.loading || (Date.now() - started) >= timeoutMs) { callback({ ok: true, tab: tabSnapshotObj(idx) }); return; }
            var t = createOneShot("WaitLoadTimer", 120);
            t.triggered.connect(function() { t.destroy(); check(); });
            t.start();
        }
        var initTimer = createOneShot("InitLoadTimer", 180);
        initTimer.triggered.connect(function() { initTimer.destroy(); check(); });
        initTimer.start();
    }

    function executeBrowserMcpTool(relayRequestId, rpcId, toolName, args) {
        McpEngine.executeTool({
            browser: root,
            tabsModel: tabsModel,
            webViewport: webViewport,
            browserHelper: typeof browserHelper !== "undefined" ? browserHelper : null,
            appWindow: Window.window
        }, relayRequestId, rpcId, toolName, args);
    }

    property var qmlPendingReplies: ({})
    property var _registeredIds: []

    function _registeredBrowserAppId() {
        return String((root.appManifest && (root.appManifest.id || root.appManifest.app_id)) || "mipo.chromium");
    }

    function syncRegisteredActionApp() {
        if (typeof appRegistry === "undefined" || !appRegistry || typeof appRegistry.registerQmlActionApp !== "function") return;
        // Strict AI-zone isolation: ONLY the sandboxed browser inside AI Operation Zone
        // may register as the MCP action handler. Outside user browser windows must never
        // intercept or display AI MCP operations.
        if (!root.aiSandboxMode) {
            root.unregisterAllActionApps();
            return;
        }
        var primary = root._registeredBrowserAppId();
        var roleKey = "mipo.chromium:" + String(root.browserInstanceRole || "ai").toLowerCase();
        var wanted = [primary];
        if (wanted.indexOf("mipo.chromium") < 0) wanted.push("mipo.chromium");
        if (wanted.indexOf(roleKey) < 0) wanted.push(roleKey);
        for (var i = 0; i < wanted.length; i++) {
            var id = wanted[i];
            if (root._registeredIds.indexOf(id) < 0) {
                appRegistry.registerQmlActionApp(id);
            }
        }
        root._registeredIds = wanted;
    }

    function unregisterAllActionApps() {
        if (typeof appRegistry === "undefined" || !appRegistry || typeof appRegistry.unregisterQmlActionApp !== "function") return;
        var roleKey = "mipo.chromium:" + String(root.browserInstanceRole || "ai").toLowerCase();
        if (root.browserInstanceRole !== "ai" && root.aiSandboxMode) {
            appRegistry.unregisterQmlActionApp(roleKey);
            root._registeredIds = [];
            return;
        }
        var ids = root._registeredIds.slice();
        for (var i = 0; i < ids.length; i++) {
            appRegistry.unregisterQmlActionApp(ids[i]);
        }
        root._registeredIds = [];
    }

    function cleanupBeforeUnload() {
        root.workspaceActive = false;
        root.overlayOpen = true;
        var map = root.webViewByTabId || ({});
        var keys = Object.keys(map);
        for (var i = 0; i < keys.length; i++) {
            var v = map[keys[i]];
            if (v) {
                try { v.visible = false; } catch (e) {}
                try { if (typeof v.stop === "function") v.stop(); } catch (e2) {}
                try { v.destroy(); } catch (e3) {}
            }
        }
        root.webViewByTabId = ({});
        tabsModel.clear();
        root.unregisterAllActionApps();
    }

    onAppManifestChanged: syncRegisteredActionApp()
    onAiSandboxModeChanged: syncRegisteredActionApp()
    onBrowserInstanceRoleChanged: syncRegisteredActionApp()

    onMcpReplyReady: function(relayRequestId, replyObject) {
        var reqKey = String(relayRequestId || "");
        if (!root.qmlPendingReplies[reqKey]) return;
        var next = Object.assign({}, root.qmlPendingReplies);
        delete next[reqKey];
        root.qmlPendingReplies = next;
        if (typeof appRegistry === "undefined" || !appRegistry || typeof appRegistry.replyQmlAppAction !== "function") return;
        var resultObj = (replyObject && replyObject.result) ? replyObject.result : ({});
        var isErr = resultObj.isError === true;
        var content = resultObj.content;
        var firstText = "";
        if (content && content.length > 0 && content[0]) {
            firstText = String(content[0].text || "");
        }
        if (isErr) {
            appRegistry.replyQmlAppAction(reqKey, false, ({}), firstText || qsTr("操作失败"));
        } else {
            var parsed = firstText;
            try { parsed = JSON.parse(firstText); } catch (e) {}
            appRegistry.replyQmlAppAction(reqKey, true, parsed, "");
        }
    }

    Connections {
        target: typeof appRegistry !== "undefined" ? appRegistry : null
        ignoreUnknownSignals: true
        function onQmlAppActionRequested(requestId, appId, action, argumentsMap) {
            if (!root.aiSandboxMode) return;
            var gotId = String(appId || "");
            if (gotId !== root._registeredBrowserAppId() && gotId !== "mipo.chromium" && gotId !== "mipo.browser") return;
            var targetRole = String((argumentsMap && argumentsMap.browser_role) || "ai").toLowerCase();
            if (targetRole !== String(root.browserInstanceRole || "ai").toLowerCase()) return;
            var next = Object.assign({}, root.qmlPendingReplies);
            next[String(requestId)] = true;
            root.qmlPendingReplies = next;
            root.executeBrowserMcpTool(String(requestId), String(requestId), String(action || ""), argumentsMap || ({}));
        }
    }

    Component.onCompleted: {
        root.syncRegisteredActionApp();
        var savedSession = loadBrowserState();
        ensureWebViewComp();
        if (!root.aiSandboxMode && restoreTabsOnStartup && savedSession && Array.isArray(savedSession.tabs) && savedSession.tabs.length > 0) {
            var createdIds = [];
            for (var i = 0; i < savedSession.tabs.length; i++) {
                var item = savedSession.tabs[i];
                if (item && item.url) {
                    createdIds.push(createTab(item.url, { activate: false, pinned: item.pinned === true, zoom: item.zoom || 100 }));
                }
            }
            if (createdIds.length > 0) {
                var aIdx = Math.max(0, Math.min(createdIds.length - 1, Number(savedSession.activeIndex || 0)));
                activateTab(createdIds[aIdx]);
            }
        }
        if (tabsModel.count === 0) createTab("", { activate: true });
        Qt.callLater(syncMcpControlState);
    }

    Component.onDestruction: {
        root.cleanupBeforeUnload();
    }

    FileDialog {
        id: saveHtmlDialog
        title: qsTr("保存当前网页 HTML")
        fileMode: FileDialog.SaveFile
        nameFilters: [qsTr("HTML 文件 (*.html *.htm)"), qsTr("所有文件 (*)")]
        onAccepted: {
            if (typeof appRegistry !== "undefined" && appRegistry.urlToLocalPath) {
                var p = appRegistry.urlToLocalPath(selectedFile.toString());
                if (p) root.exportHtmlToPath(p);
            }
        }
    }

    BrowserShortcuts { browser: root; navBarRef: navBar }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        BrowserTabStrip {
            id: tabStrip
            Layout.fillWidth: true
            Layout.preferredHeight: 38
            browser: root
            tabsModelRef: tabsModel
        }

        BrowserNavBar {
            id: navBar
            Layout.fillWidth: true
            Layout.preferredHeight: 46
            browser: root
        }

        BrowserBookmarksBar {
            id: bookmarksBar
            visible: !root.aiSandboxMode && root.showBookmarksBar
            Layout.fillWidth: true
            browser: root
        }

        BrowserFindBar {
            id: findBar
            visible: root.findBarOpen
            Layout.fillWidth: true
            browser: root
        }

        // Live AI Action Indicator Bar
        Rectangle {
            visible: root.aiSandboxMode
            Layout.fillWidth: true; Layout.preferredHeight: 32
            color: root.aiBusy ? Qt.alpha(cAccent, 0.14) : Qt.alpha(cAccent, isDark ? 0.12 : 0.08)
            RowLayout {
                anchors.fill: parent; anchors.leftMargin: 12; anchors.rightMargin: 12; spacing: 8
                Rectangle { width: 8; height: 8; radius: 4; color: cAccent }
                Label {
                    Layout.fillWidth: true; elide: Text.ElideRight; font.pixelSize: 11; font.weight: Font.DemiBold
                    color: root.aiBusy ? cAccent : cText
                    text: root.lastAiActionText.length > 0 ? (qsTr("AI 操作轨迹：") + root.lastAiActionText) : qsTr("AI 专属沙箱就绪 · AI 仅在此区域内执行网页操作，您也可以直接在此点击或输入协同操作")
                }
                Label { text: qsTr("用户可随时手动接管"); color: cMuted; font.pixelSize: 10 }
            }
            Rectangle { anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom; height: 1; color: cBorder }
        }

        RowLayout {
            Layout.fillWidth: true; Layout.fillHeight: true; spacing: 0

            Item {
                id: webViewport
                Layout.fillWidth: true; Layout.fillHeight: true; clip: true

                Item {
                    id: primaryPaneHost
                    x: 0; y: 0
                    width: root.splitViewEnabled ? Math.floor(parent.width / 2) - 1 : parent.width
                    height: parent.height
                    readonly property int idx: root.findTabIndex(root.activeTabId)

                    BrowserNewTabView {
                        anchors.fill: parent
                        visible: (primaryPaneHost.idx < 0 || tabsModel.get(primaryPaneHost.idx).isBlank)
                        browser: root
                    }

                    BrowserLiteViewport {
                        anchors.fill: parent
                        visible: !root.webViewSupported && primaryPaneHost.idx >= 0 && !tabsModel.get(primaryPaneHost.idx).isBlank
                        browser: root
                    }
                }

                BrowserSplitPane {
                    anchors.fill: parent
                    visible: root.splitViewEnabled
                    browser: root
                    tabsModelRef: tabsModel
                }

                Repeater {
                    model: tabsModel
                    delegate: BrowserWebTabHost {
                        browser: root
                        tabsModelRef: tabsModel
                    }
                }
            }

            BrowserHistoryPanel {
                visible: root.historyPanelOpen
                Layout.preferredWidth: 310
                Layout.fillHeight: true
                browser: root
            }

            BrowserAiControlSidebar {
                visible: root.aiControlPanelOpen
                Layout.preferredWidth: 356
                Layout.fillHeight: true
                browser: root
            }
        }

        BrowserDebugDrawer {
            visible: root.debugDrawerOpen
            Layout.fillWidth: true
            Layout.preferredHeight: 210
            browser: root
        }
    }

    onTabSearchOpenChanged: {
        if (tabSearchOpen) {
            if (!tabSearchPopup.opened) tabSearchPopup.openSearch();
        } else if (tabSearchPopup.opened) {
            tabSearchPopup.close();
        }
    }

    BrowserTabSearchPopup {
        id: tabSearchPopup
        browser: root
    }

    BrowserMenuPopup {
        id: menuPopup
        browser: root
    }

    BrowserPageContextMenu {
        id: pageContextMenu
        browser: root
    }

    Connections {
        target: typeof windowController !== "undefined" ? windowController : null
        function onNativeClickOutsidePopups() {
            if (menuPopup.opened) menuPopup.close();
            if (pageContextMenu.opened) pageContextMenu.close();
            if (tabSearchPopup.opened) tabSearchPopup.close();
            if (typeof navBar !== "undefined" && navBar && typeof navBar.closePopups === "function") navBar.closePopups();
            if (typeof tabStrip !== "undefined" && tabStrip && typeof tabStrip.closePopups === "function") tabStrip.closePopups();
            if (typeof bookmarksBar !== "undefined" && bookmarksBar && typeof bookmarksBar.closePopups === "function") bookmarksBar.closePopups();
        }
    }
}
