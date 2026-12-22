import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Item {
    id: tabHost
    required property var browser
    required property var tabsModelRef
    required property int index
    required property string tabId
    required property string url
    required property bool isBlank
    property string partition: ""

    readonly property bool inPrimary: tabHost.tabId === browser.activeTabId
    readonly property bool inSecondary: browser.splitViewEnabled && tabHost.tabId === browser.secondaryTabId

    x: inSecondary ? (Math.floor(parent.width / 2) + 1) : 0
    y: inSecondary ? 28 : 0
    width: inSecondary ? (parent.width - Math.floor(parent.width / 2) - 1) : (browser.splitViewEnabled ? Math.floor(parent.width / 2) - 1 : parent.width)
    height: inSecondary ? (parent.height - 28) : parent.height
    visible: browser.webViewSupported && browser.workspaceActive && !browser.overlayOpen && !tabHost.isBlank && (inPrimary || inSecondary)

    Rectangle {
        id: opaqueBackdrop
        anchors.fill: parent
        z: -1
        color: (typeof themeManager !== "undefined" && themeManager.dark) ? "#0f172a" : "#ffffff"

        ColumnLayout {
            anchors.centerIn: parent
            spacing: 10
            visible: !tabHost.innerView || Boolean(tabHost.innerView.loading)
            BusyIndicator {
                Layout.alignment: Qt.AlignHCenter
                running: parent.visible
                implicitWidth: 28
                implicitHeight: 28
            }
            Label {
                Layout.alignment: Qt.AlignHCenter
                text: qsTr("正在加载页面…")
                color: (typeof themeManager !== "undefined" && themeManager.colors) ? themeManager.colors.muted : "#64748b"
                font.pixelSize: 12
            }
        }
    }

    property var innerView: null
    property var _recentStarts: []
    property string _lastStartHost: ""

    Timer {
        id: resizeFitTimer
        interval: 140
        repeat: false
        onTriggered: {
            if (tabHost.visible && !tabHost.isBlank && tabHost.width > 200) {
                browser.syncAutoFitForTab(tabHost.tabId, tabHost.width, true);
            }
        }
    }

    Timer {
        id: postLoadFitTimer
        interval: 550
        repeat: false
        onTriggered: {
            if (tabHost.visible && !tabHost.isBlank && tabHost.width > 200) {
                browser.syncAutoFitForTab(tabHost.tabId, tabHost.width, true);
            }
        }
    }

    onWidthChanged: {
        if (tabHost.visible && !tabHost.isBlank && tabHost.width > 200) {
            resizeFitTimer.restart();
        }
    }

    onVisibleChanged: {
        if (innerView) {
            try { innerView.visible = tabHost.visible; } catch (e) {}
        }
        if (tabHost.visible && !tabHost.isBlank && tabHost.width > 200) {
            resizeFitTimer.restart();
        }
    }

    function ensureViewCreated() {
        if (tabHost.isBlank || innerView !== null) return;
        var comp = browser.ensureWebViewComp();
        if (!comp) return;
        if (typeof browserHelper !== "undefined" && browserHelper && typeof browserHelper.prepareNextWebViewPartition === "function") {
            var partId = String(tabHost.partition || "");
            if (!partId && typeof browser.effectivePartitionForNewTab === "function") partId = String(browser.effectivePartitionForNewTab() || "");
            else if (!partId && browser.storagePartitionId) partId = String(browser.storagePartitionId || "");
            browserHelper.prepareNextWebViewPartition(partId);
        }
        var v = comp.createObject(tabHost);
        if (!v) return;
        try { v.visible = tabHost.visible; } catch (e) {}
        if (v.hasOwnProperty("httpUserAgent") && typeof browser.defaultWebUserAgent === "function") {
            try { v.httpUserAgent = browser.defaultWebUserAgent(); } catch (e) {}
        }
        innerView = v;
        var nextMap = Object.assign({}, browser.webViewByTabId);
        nextMap[tabHost.tabId] = v;
        browser.webViewByTabId = nextMap;

        v.urlChanged.connect(function() {
            var u = String(v.url || "");
            var idxNow = browser.findTabIndex(tabHost.tabId);
            if (idxNow >= 0 && u.length > 0 && u !== "about:blank") {
                tabsModelRef.setProperty(idxNow, "url", u);
                if (tabHost.tabId === browser.activeTabId) browser.syncAddressBarFromActive();
            }
        });
        v.titleChanged.connect(function() {
            var idxNow = browser.findTabIndex(tabHost.tabId);
            if (idxNow >= 0) { var t = String(v.title || "").trim(); if (t.length > 0) tabsModelRef.setProperty(idxNow, "title", t); }
        });
        v.loadProgressChanged.connect(function() {
            var idxNow = browser.findTabIndex(tabHost.tabId);
            if (idxNow >= 0) tabsModelRef.setProperty(idxNow, "loadProgress", Number(v.loadProgress || 0));
        });
        if (v.newWindowRequested && typeof v.newWindowRequested.connect === "function") {
            v.newWindowRequested.connect(function(targetUrl) {
                var u = String(targetUrl || "");
                if (u.length > 0) browser.createTab(u, { activate: true });
            });
        }
        v.loadingChanged.connect(function(loadRequest) {
            var idxNow = browser.findTabIndex(tabHost.tabId);
            if (idxNow >= 0) {
                var status = loadRequest ? Number(loadRequest.status) : -1;
                var started = status === 0;
                var failed = status === 3;
                var stopped = status === 1;
                var succeeded = status === 2;
                if (started) {
                    var reqUrl = loadRequest && loadRequest.url ? String(loadRequest.url) : String(v.url || "");
                    var h = browser.hostOf(reqUrl);
                    var now = Date.now();
                    if (h && h === tabHost._lastStartHost) {
                        var recent = tabHost._recentStarts.filter(function(ts) { return now - ts < 4000; });
                        recent.push(now);
                        tabHost._recentStarts = recent;
                        if (recent.length > 10) {
                            tabHost._recentStarts = [];
                            if (typeof v.stop === "function") v.stop();
                            tabsModelRef.setProperty(idxNow, "loading", false);
                            tabsModelRef.setProperty(idxNow, "loadProgress", 0);
                            browser.notifyRequested(qsTr("页面重定向次数过多，已自动停止刷新"));
                            return;
                        }
                    } else {
                        tabHost._lastStartHost = h;
                        tabHost._recentStarts = [now];
                    }
                }
                var stillLoading = failed || stopped || succeeded ? false : Boolean(v.loading);
                tabsModelRef.setProperty(idxNow, "loading", stillLoading);
                if (failed || stopped || succeeded) {
                    tabsModelRef.setProperty(idxNow, "loadProgress", succeeded ? 100 : 0);
                }
                tabsModelRef.setProperty(idxNow, "canGoBack", Boolean(v.canGoBack));
                tabsModelRef.setProperty(idxNow, "canGoForward", Boolean(v.canGoForward));
                if (failed) {
                    var errMsg = loadRequest && loadRequest.errorString ? String(loadRequest.errorString) : qsTr("网页加载失败");
                    browser.notifyRequested(qsTr("加载失败：") + errMsg);
                } else if (!stillLoading || succeeded) {
                    browser.injectHookIntoView(v);
                    browser.syncAutoFitForTab(tabHost.tabId, tabHost.width, true);
                    postLoadFitTimer.restart();
                    var loadedUrl = String(v.url || tabsModelRef.get(idxNow).url || "");
                    var loadedTitle = String(v.title || tabsModelRef.get(idxNow).title || loadedUrl);
                    browser.recordVisitHistory(tabHost.tabId, loadedUrl, loadedTitle);
                    if (browser.debugDrawerOpen && tabHost.tabId === browser.activeTabId) browser.refreshActiveDebugLogs();
                }
            }
        });
        if (tabHost.url.length > 0) v.url = tabHost.url;
    }

    onIsBlankChanged: {
        if (!isBlank) ensureViewCreated();
        else if (innerView !== null) {
            try { innerView.visible = false; } catch (e) {}
            innerView.destroy(); innerView = null;
            var cleaned = Object.assign({}, browser.webViewByTabId); delete cleaned[tabHost.tabId]; browser.webViewByTabId = cleaned;
        }
    }
    Component.onCompleted: ensureViewCreated()
    Component.onDestruction: {
        if (innerView !== null) {
            try { innerView.visible = false; } catch (e) {}
            innerView.destroy(); innerView = null;
        }
        var cleaned = Object.assign({}, browser.webViewByTabId); delete cleaned[tabHost.tabId]; browser.webViewByTabId = cleaned;
    }
}
