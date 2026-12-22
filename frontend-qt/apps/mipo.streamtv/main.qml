import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "StreamTvHelpers.js" as Helpers

Rectangle {
    id: root
    property var appManifest: ({})
    property string embeddedAppId: "mipo.streamtv"
    property string embeddedAppName: qsTr("星幕影院")
    property bool closeableSurface: false
    signal closeRequested()
    signal notifyRequested(string message)

    readonly property bool isDark: (typeof themeManager !== "undefined" && themeManager) ? themeManager.dark : true
    readonly property var tc: (typeof themeManager !== "undefined" && themeManager.colors) ? themeManager.colors : ({})
    readonly property var themeColors: ({
        bg: tc.canvas || (isDark ? "#070B16" : "#F3F6FC"),
        sidebar: tc.sidebar || (isDark ? "#090E1C" : "#F6F8FD"),
        card: tc.surface || (isDark ? "#0E1529" : "#FFFFFF"),
        cardAlt: tc.surfaceRaised || (isDark ? "#131C35" : "#F7F9FE"),
        hover: tc.hover || (isDark ? "#1A2544" : "#E8EEFA"),
        border: tc.border || (isDark ? "#202C4D" : "#DDE4F2"),
        text: tc.text || (isDark ? "#F3F6FE" : "#0F172A"),
        muted: tc.muted || (isDark ? "#8A99BC" : "#61708F"),
        accent: "#E11D48",
        accentSoft: isDark ? "#2D1220" : "#FFF1F2",
        success: tc.success || (isDark ? "#42C49E" : "#1D8A6B"),
        warning: tc.warning || (isDark ? "#F5C469" : "#B87A14"),
        danger: tc.danger || (isDark ? "#E86A7D" : "#C83E52")
    })

    color: themeColors.bg
    clip: true
    focus: true

    StreamTvSidecarBridge {
        id: sidecar
        onLanPushReceived: function(payload) {
            var kind = String((payload && payload.kind) || "");
            var val = String((payload && payload.value) || "");
            if (kind === "stream_url" && val.length > 0) {
                root.playStreamUrl(val, qsTr("手机推送视频"), "");
            } else if (kind === "danmu" && val.length > 0) {
                root.sendDanmu(val, "#FFFFFF");
            }
        }
    }
    readonly property var bridge: sidecar

    property string playerUrl: ""
    property string activeTitle: ""
    property string activeStreamUrl: ""
    property var activeAltUrls: []
    property string currentItemId: ""
    property bool useStreamProxy: false
    property var sources: []
    property var items: []
    property var favorites: []
    property var history: []
    property var vodResults: []
    property bool vodLoading: false
    property var selectedVodEntry: null
    property var danmuSettings: ({ enabled: true, colorMode: "original", fontSize: 22, opacity: 0.88, speedSec: 8.5, displayArea: 0.75 })
    property bool lanRunning: false
    property string lanUrl: ""
    property bool lanDialogOpen: false
    property string toastText: ""
    property bool toastError: false
    property bool _unloading: false

    readonly property var vodSites: {
        var out = [];
        for (var i = 0; i < items.length; i++) {
            if (items[i] && String(items[i].kind || "") === "vod_site" && String(items[i].streamUrl || "").indexOf("http") === 0) {
                out.push(items[i]);
            }
        }
        return out;
    }

    readonly property var tvboxRoutes: {
        var out = [];
        for (var i = 0; i < items.length; i++) {
            if (items[i] && String(items[i].kind || "") === "tvbox_route" && String(items[i].streamUrl || "").indexOf("http") === 0) {
                out.push(items[i]);
            }
        }
        return out;
    }

    function showToast(msg, isErr) {
        toastText = String(msg || "");
        toastError = !!isErr;
        toastTimer.restart();
    }

    function refreshAll() {
        if (_unloading) return;
        sidecar.getStateAsync(function(res) {
            if (!res || !res.ok) return;
            playerUrl = String(res.playerUrl || "");
            sources = Helpers.toList(res.sources);
            items = Helpers.toList(res.items);
            favorites = Helpers.toList(res.favorites);
            history = Helpers.toList(res.history);
            if (res.currentItemId && String(res.currentItemId).length > 0) {
                currentItemId = String(res.currentItemId);
            }
            useStreamProxy = Boolean(res.useStreamProxy);
            if (res.danmuSettings) danmuSettings = res.danmuSettings;
            if (res.lanStatus) {
                lanRunning = Boolean(res.lanStatus.running);
                lanUrl = String(res.lanStatus.url || "");
            }
        });
    }

    function openAddSourcePrompt(kind) {
        sourcesPanel.draftSourceKind = kind || "m3u";
        sourcesPanel.addSourceOpen = true;
    }

    function openLocalVideoPrompt() {
        sourcesPanel.openLocalVideoPicker();
    }

    function addSource(spec) {
        sidecar.addSourceAsync(spec, function(res) {
            if (res && res.ok) {
                showToast(qsTr("已导入片源（新增 ") + String(res.addedItems || 0) + qsTr(" 个节目）"), false);
                refreshAll();
            } else {
                showToast((res && res.message) || qsTr("导入片源失败"), true);
            }
        });
    }

    function loadTvboxRoute(routeUrl, routeName) {
        sidecar.loadTvboxRouteAsync(routeUrl, routeName, function(res) {
            if (res && res.ok) {
                showToast(qsTr("已加载线路（新增 ") + String(res.addedItems || 0) + qsTr(" 个项目）"), false);
                refreshAll();
            } else {
                showToast((res && res.message) || qsTr("加载线路失败"), true);
            }
        });
    }

    function queryVodSite(apiUrl, keyword, page) {
        if (!apiUrl) {
            showToast(qsTr("请先选择一个点播站点"), true);
            return;
        }
        vodLoading = true;
        selectedVodEntry = null;
        sidecar.queryVodSiteAsync(apiUrl, keyword, page || 1, function(res) {
            vodLoading = false;
            if (res && res.ok) {
                vodResults = Helpers.toList(res.entries);
                if (vodResults.length === 0) showToast(qsTr("未找到匹配的影视条目"), false);
            } else {
                vodResults = [];
                showToast((res && res.message) || qsTr("查询影视站点失败"), true);
            }
        });
    }

    function openLocalVideoFile(filePath) {
        sidecar.openLocalVideoFileAsync(filePath, function(res) {
            if (res && res.ok) {
                currentItemId = String(res.itemId || "");
                activeTitle = String(res.title || "");
                activeStreamUrl = String(res.streamUrl || "");
                activeAltUrls = activeStreamUrl ? [activeStreamUrl] : [];
                playerUrl = String(res.playerUrl || playerUrl || "");
                refreshAll();
            } else {
                showToast((res && res.message) || qsTr("无法打开本地视频文件"), true);
            }
        });
    }

    function removeSource(sourceId) {
        var res = sidecar.removeSource(sourceId);
        if (res && res.ok) {
            showToast(qsTr("已移除片源"), false);
            refreshAll();
        }
    }

    function refreshSource(sourceId) {
        sidecar.refreshSourceAsync(sourceId, function(res) {
            if (res && res.ok) {
                showToast(qsTr("片源已更新"), false);
                refreshAll();
            } else {
                showToast((res && res.message) || qsTr("刷新片源失败"), true);
            }
        });
    }

    function playItem(item) {
        if (!item) return;
        var k = String(item.kind || "");
        if (k === "tvbox_route") {
            loadTvboxRoute(String(item.streamUrl || ""), String(item.title || ""));
            return;
        }
        if (k === "vod_site") {
            sourcesPanel.sideTab = "vod";
            sourcesPanel.selectedVodApi = String(item.streamUrl || "");
            queryVodSite(String(item.streamUrl || ""), sourcesPanel.vodSearchQuery, 1);
            return;
        }
        playStreamUrl(String(item.streamUrl || ""), String(item.title || ""), String(item.id || ""), Helpers.toList(item.altUrls));
    }

    function playStreamUrl(streamUrl, title, itemId, altUrls) {
        sidecar.playItemAsync({
            itemId: itemId || "",
            streamUrl: streamUrl || "",
            title: title || ""
        }, function(res) {
            if (res && res.ok) {
                currentItemId = String(res.itemId || "");
                activeTitle = String(res.title || title || "");
                activeStreamUrl = String(res.streamUrl || streamUrl || "");
                var returnedAlts = Helpers.toList(res.altUrls);
                activeAltUrls = returnedAlts.length > 0 ? returnedAlts : (Helpers.toList(altUrls).length > 0 ? Helpers.toList(altUrls) : (activeStreamUrl ? [activeStreamUrl] : []));
                playerUrl = String(res.playerUrl || playerUrl || "");
                refreshAll();
            } else {
                showToast((res && res.message) || qsTr("无法播放该内容"), true);
            }
        });
    }

    function setProxyMode(enabled) {
        var res = sidecar.setPlayerProxyMode(enabled);
        if (res && res.ok) {
            useStreamProxy = Boolean(res.useStreamProxy);
            playerUrl = String(res.playerUrl || playerUrl || "");
            showToast(useStreamProxy ? qsTr("已开启防跨域代理播放") : qsTr("已切换为直连播放"), false);
        }
    }

    function loadDanmuFile(filePath) {
        var res = sidecar.loadDanmuFile(filePath);
        if (res && res.ok) {
            showToast(qsTr("已导入 ") + String(res.count || 0) + qsTr(" 条弹幕"), false);
        } else {
            showToast((res && res.message) || qsTr("导入弹幕文件失败"), true);
        }
    }

    function openExternalPlayer(streamUrl) {
        var res = sidecar.openExternalPlayer(streamUrl);
        if (res && res.ok) showToast(qsTr("已调用系统播放器打开"), false);
        else showToast((res && res.message) || qsTr("未找到可用的系统播放器"), true);
    }

    function toggleFavorite(itemId) {
        var res = sidecar.toggleFavorite(itemId);
        if (res && res.ok) {
            favorites = Helpers.toList(res.favorites);
            showToast(res.favorited ? qsTr("已加入收藏") : qsTr("已取消收藏"), false);
        }
    }

    function clearHistory() {
        var res = sidecar.clearHistory();
        if (res && res.ok) {
            history = [];
            showToast(qsTr("观看记录已清空"), false);
        }
    }

    function sendDanmu(text, color) {
        var res = sidecar.sendDanmu(text, color || "#FFFFFF", 0);
        if (res && res.ok) showToast(qsTr("弹幕已发送"), false);
    }

    function updateDanmuSetting(patch) {
        var next = Object.assign({}, danmuSettings, patch || {});
        danmuSettings = next;
        sidecar.saveDanmuSettings(next);
    }

    function startLanPush() {
        var res = sidecar.startLanPush(0);
        if (res && res.ok && res.lanStatus) {
            lanRunning = Boolean(res.lanStatus.running);
            lanUrl = String(res.lanStatus.url || "");
            showToast(qsTr("手机推屏服务已开启"), false);
        } else {
            showToast((res && res.message) || qsTr("开启手机推屏失败"), true);
        }
    }

    function stopLanPush() {
        var res = sidecar.stopLanPush();
        if (res && res.ok) {
            lanRunning = false;
            lanUrl = "";
            showToast(qsTr("已关闭手机推屏"), false);
        }
    }

    Component.onCompleted: refreshAll()
    Component.onDestruction: {
        _unloading = true;
        sidecar.clearPendingCallbacks();
    }

    RowLayout {
        anchors.fill: parent
        spacing: 0

        SourcesPanel {
            id: sourcesPanel
            visible: !playerPane.sidebarCollapsed
            Layout.preferredWidth: 276
            Layout.fillHeight: true
            rootWin: root
            colors: root.themeColors
        }

        PlayerPane {
            id: playerPane
            Layout.fillWidth: true
            Layout.fillHeight: true
            rootWin: root
            colors: root.themeColors
        }
    }

    LanPushDialog {
        rootWin: root
        colors: root.themeColors
    }

    Timer {
        id: toastTimer
        interval: 3200
        onTriggered: root.toastText = ""
    }

    Rectangle {
        visible: root.toastText.length > 0
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.margins: 14
        height: 36
        width: toastLbl.implicitWidth + 28
        radius: 10
        color: root.toastError ? themeColors.danger : themeColors.cardAlt
        border.width: 1
        border.color: root.toastError ? themeColors.danger : themeColors.accent
        z: 99

        Text {
            id: toastLbl
            anchors.centerIn: parent
            text: root.toastText
            color: root.toastError ? "#FFFFFF" : themeColors.text
            font.pixelSize: 12
        }
    }
}
