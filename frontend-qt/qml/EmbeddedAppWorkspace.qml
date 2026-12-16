import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "LocaleStrings.js" as Strings

Item {
    id: page

    property var app: null
    property bool active: false
    property bool refreshing: false
    property bool overlayOpen: false
    property bool aiPaused: false
    property bool aiStopped: false
    property bool standaloneMode: false
    property string missingStandaloneAppId: ""
    property string selectedActionId: ""
    property string actionArgsText: "{}"
    property string actionOutput: ""
    property bool actionError: false
    property string defaultAppId: ""
    property var catalog: localeManager.catalog
    function tr(key, fallback) { return Strings.text(page.catalog, key, fallback); }

    readonly property string displayMode: app && app.displayMode ? String(app.displayMode) : "native"
    readonly property string currentAppId: app && app.id ? String(app.id) : ""
    readonly property bool isMultiWindowApp: app !== null && Boolean(app.multiWindow === true || (app.runtimeConfig && app.runtimeConfig.multiWindow === true) || currentAppId === "mipo.openide")
    readonly property bool isOpenIdeApp: isMultiWindowApp
    readonly property bool isWebApp: app !== null && displayMode === "webview"
    readonly property bool isLocalWebApp: app !== null && app.hasLocalWebServer === true
    readonly property bool isQmlApp: app !== null && displayMode === "qml"
    readonly property bool isNativeApp: app !== null && displayMode === "native"
    readonly property bool floatingMode: !page.standaloneMode && themeManager.usesLeftRail
    property string localServerUrl: ""
    property bool localServerStarting: false
    property string localServerError: ""
    function decoratedLocalWebUrl(rawUrl) {
        var base = String(rawUrl || "");
        if (!base) return "";
        var hashIdx = base.indexOf("#");
        if (hashIdx >= 0) base = base.slice(0, hashIdx);
        var hostTheme = themeManager.dark ? "dark" : "light";
        var hostLocale = (localeManager && localeManager.language) ? String(localeManager.language) : "zh-CN";
        var suffix = "#mipo_theme=" + encodeURIComponent(hostTheme) + "&mipo_locale=" + encodeURIComponent(hostLocale);
        if (page.isOpenIdeApp) {
            suffix += "&mipo_win_id=main";
        }
        if (typeof appRegistry !== "undefined" && appRegistry && typeof appRegistry.nativeWebBridgeInfo === "function") {
            var bridge = appRegistry.nativeWebBridgeInfo();
            if (bridge && bridge.ok === true && bridge.url && bridge.token) {
                suffix += "&mipo_bridge=" + encodeURIComponent(String(bridge.url))
                        + "&mipo_bridge_token=" + encodeURIComponent(String(bridge.token));
            }
        }
        return base + suffix;
    }
    function openNewOpenIdeWindow(projectPath) {
        if (!page.isOpenIdeApp) return;
        // Never spawn OpenIDE native windows under MIPO AI's main process icon;
        // always route to OpenIDE's own single-instance standalone app process.
        if (!page.standaloneMode && typeof appRegistry !== "undefined" && appRegistry
            && typeof appRegistry.launchStandaloneAppWithOptions === "function") {
            var launchOpts = { newWindow: true };
            if (projectPath && String(projectPath).length > 0) {
                launchOpts.project = String(projectPath);
            } else {
                launchOpts.blank = true;
            }
            var launched = appRegistry.launchStandaloneAppWithOptions(page.currentAppId || "mipo.openide", launchOpts);
            if (!launched || launched.ok !== true) {
                page.operationCompleted((launched && launched.message) ? String(launched.message) : qsTr("无法打开新的 openIDE 窗口"));
            }
            return;
        }
        if (typeof openIdeWindowManager === "undefined" || !openIdeWindowManager) return;
        var baseUrl = page.localServerUrl;
        if (!baseUrl) {
            var ensureRes = appRegistry.ensureLocalWebApp(page.currentAppId || "mipo.openide");
            if (ensureRes && ensureRes.ok === true && ensureRes.url) {
                baseUrl = String(ensureRes.url);
                page.localServerUrl = baseUrl;
            }
        }
        var req = { baseUrl: baseUrl };
        if (projectPath && String(projectPath).length > 0) {
            req.project = String(projectPath);
        } else {
            req.blank = true;
        }
        var res = openIdeWindowManager.openWindow(req);
        if (!res || res.ok !== true) {
            page.operationCompleted((res && res.message) ? String(res.message) : qsTr("无法打开新的 openIDE 窗口"));
            return;
        }
        if (res.kind === "focused") {
            page.operationCompleted(qsTr("该项目已在独立窗口打开，已为你切换至对应窗口"));
        }
    }
    function pickProjectForNewOpenIdeWindow() {
        if (!page.isOpenIdeApp || typeof appRegistry === "undefined" || !appRegistry) return;
        var res = appRegistry.pickNativePath({
            directory: true,
            title: qsTr("选择要在新窗口打开的项目目录")
        });
        if (res && res.ok === true && !res.cancelled && res.path) {
            page.openNewOpenIdeWindow(String(res.path));
        }
    }
    function pickAndImportIdeaProject() {
        if (!page.isOpenIdeApp || typeof appRegistry === "undefined" || !appRegistry) return;
        var res = appRegistry.pickNativePath({
            directory: true,
            title: qsTr("选择包含 .idea 配置的项目目录")
        });
        if (!res || res.ok !== true || res.cancelled || !res.path) return;
        var imported = appRegistry.importIdeaProject(String(res.path), true);
        if (!imported || imported.ok !== true) {
            page.operationCompleted(qsTr("解析 .idea 配置失败"));
            return;
        }
        if (imported.detected !== true) {
            page.operationCompleted(qsTr("所选目录中未检测到 .idea 配置目录"));
            return;
        }
        page.operationCompleted(imported.summary ? String(imported.summary) : qsTr("已导入 .idea 配置至 .openide"));
    }
    function syncWebHostThemeAndLocale() {
        if (!page.isLocalWebApp || !page.activeSubAppView || !page.activeSubAppView.innerView) return;
        var view = page.activeSubAppView.innerView;
        if (typeof view.runJavaScript !== "function") return;
        var payload = JSON.stringify({
            theme: themeManager.dark ? "dark" : "light",
            locale: (localeManager && localeManager.language) ? String(localeManager.language) : "zh-CN"
        });
        try {
            view.runJavaScript("if (window.__mipoSyncHostState) window.__mipoSyncHostState(" + payload + ");");
        } catch (err) {}
    }
    readonly property string effectiveWebUrl: isLocalWebApp
        ? decoratedLocalWebUrl(localServerUrl)
        : (app && app.embedUrl ? String(app.embedUrl) : "")
    readonly property var activeSubAppView: subAppViewLoader.item
    readonly property bool loading: {
        if (isQmlApp) return qmlAppLoader.status === Loader.Loading;
        if (isWebApp) return localServerStarting
            || (subAppViewLoader.active && (subAppViewLoader.status === Loader.Loading
                || (activeSubAppView !== null && activeSubAppView.loading === true)));
        return false;
    }

    signal backRequested()
    signal marketRequested()
    signal closeAppRequested()
    signal stopAppRequested(var app)
    signal mainPlatformLaunchRequested()
    signal routeRequested(string route)
    signal externalLaunchRequested(var app)
    signal standaloneLaunchRequested(var app)
    signal standaloneShortcutCreateRequested(var app)
    signal standaloneShortcutRevealRequested(var app)
    signal standaloneShortcutRemoveRequested(var app)
    signal openAiZoneRequested()
    signal operationCompleted(string message)

    function refreshDefaultState() { defaultAppId = appRegistry.defaultAppId(); }
    function appLogoColor(appData) {
        if (!appData) return themeManager.colors.accent;
        var direct = themeManager.dark ? appData.brandColorDark : appData.brandColor;
        if (direct && String(direct).length > 0) return String(direct);
        var palette = appRegistry.appBrandColors(String(appData.id || ""), String(appData.category || ""));
        var fetched = themeManager.dark ? palette.darkPrimary : palette.primary;
        return fetched && String(fetched).length > 0 ? String(fetched) : themeManager.colors.accent;
    }

    function prepareForApp(appData) {
        var targetApp = appData || page.app;
        actionOutput = "";
        actionError = false;
        selectedActionId = "";
        actionArgsText = "{}";
        localServerError = "";
        refreshDefaultState();
        if (!targetApp) {
            localServerUrl = "";
            localServerStarting = false;
            if (typeof openIdeWindowManager !== "undefined" && openIdeWindowManager) {
                openIdeWindowManager.unregisterEmbeddedWindow();
            }
            return;
        }
        var targetIsMulti = Boolean(targetApp.multiWindow === true || (targetApp.runtimeConfig && targetApp.runtimeConfig.multiWindow === true) || String(targetApp.id || "") === "mipo.openide");
        if (!targetIsMulti
            && typeof openIdeWindowManager !== "undefined" && openIdeWindowManager) {
            openIdeWindowManager.unregisterEmbeddedWindow();
        }
        var mode = targetApp.displayMode ? String(targetApp.displayMode) : "native";
        if (targetApp.hasLocalWebServer === true) {
            var res = appRegistry.ensureLocalWebApp(String(targetApp.id || ""));
            if (res && res.ok === true && res.ready === true && res.url) {
                localServerStarting = false;
                localServerUrl = String(res.url);
                if (targetIsMulti
                    && typeof openIdeWindowManager !== "undefined" && openIdeWindowManager) {
                    openIdeWindowManager.registerEmbeddedWindow(localServerUrl, "", String(targetApp.name || targetApp.id || "MIPO App"));
                }
                if (page.activeSubAppView) page.activeSubAppView.url = page.effectiveWebUrl;
            } else if (res && res.ok === true) {
                localServerUrl = "";
                localServerStarting = true;
            } else {
                localServerStarting = false;
                localServerUrl = "";
                localServerError = (res && res.message) ? String(res.message) : qsTr("本地应用运行引擎启动失败");
            }
        } else {
            localServerStarting = false;
            localServerUrl = "";
            if (mode === "webview" && targetApp.embedUrl) {
                if (page.activeSubAppView) page.activeSubAppView.url = targetApp.embedUrl;
            } else if (targetApp.automation && targetApp.automation.actions && targetApp.automation.actions.length > 0) {
                selectedActionId = targetApp.automation.actions[0].id || "";
            }
        }
    }

    function syncLoadedQmlState() {
        var it = qmlAppLoader.item;
        if (!it) return;
        if (it.hasOwnProperty("workspaceActive")) it.workspaceActive = page.active && !page.overlayOpen && !page.refreshing;
        if (it.hasOwnProperty("overlayOpen")) it.overlayOpen = page.overlayOpen;
        if (it.hasOwnProperty("aiPaused")) it.aiPaused = page.aiPaused;
        if (it.hasOwnProperty("aiStopped")) it.aiStopped = page.aiStopped;
    }

    onAppChanged: prepareForApp(page.app)
    onActiveChanged: syncLoadedQmlState()
    onOverlayOpenChanged: syncLoadedQmlState()
    onRefreshingChanged: syncLoadedQmlState()
    onAiPausedChanged: syncLoadedQmlState()
    onAiStoppedChanged: syncLoadedQmlState()

    function declaredActions() {
        var raw = app && app.automation ? app.automation.actions : null;
        if (!raw || typeof raw !== "object" || typeof raw.length !== "number") return [];
        var list = [];
        for (var i = 0; i < raw.length; i++) list.push(raw[i]);
        return list;
    }

    function runSelectedAction() {
        if (!app || !selectedActionId) return;
        var parsed = {};
        try {
            parsed = actionArgsText.trim().length > 0 ? JSON.parse(actionArgsText) : {};
        } catch (err) {
            actionError = true;
            actionOutput = qsTr("参数不是有效的 JSON 对象：") + err.message;
            return;
        }
        var result = appRegistry.invokeAppAction(app.id, selectedActionId, parsed);
        actionError = result.ok !== true;
        try {
            actionOutput = JSON.stringify(result, null, 2);
        } catch (e) {
            actionOutput = String(result.message || result.ok);
        }
        operationCompleted(result.ok === true ? qsTr("已执行操作：") + selectedActionId : (result.message || qsTr("应用操作执行失败")));
    }

    function toggleDefaultApp() {
        if (!app) return;
        var nextId = defaultAppId === app.id ? "mipo.memory" : app.id;
        var result = appRegistry.setDefaultAppId(nextId);
        refreshDefaultState();
        operationCompleted(result.ok
            ? (nextId !== "mipo.memory"
                ? (qsTr("已设为启动默认应用：") + app.name + qsTr("（下次打开软件将默认进入）"))
                : qsTr("已恢复启动默认应用：AI 记忆"))
            : (result.message || qsTr("设置失败")));
    }

    function reloadCurrent() {
        if (isLocalWebApp && (!effectiveWebUrl || localServerError.length > 0)) {
            prepareForApp(page.app);
            return;
        }
        if (isWebApp && activeSubAppView) activeSubAppView.reload();
        else if (isQmlApp && app && app.entryUrl) qmlAppLoader.reload();
    }

    property var dynamicWebViewComponent: null
    property bool webViewSupported: false

    function ensureWebViewComponent() {
        if (dynamicWebViewComponent !== null) return dynamicWebViewComponent;
        try {
            var comp = Qt.createQmlObject('import QtQuick 6.8; import QtWebView; Component { WebView { anchors.fill: parent } }', page, "DynamicWebView");
            if (comp) {
                dynamicWebViewComponent = comp;
                webViewSupported = true;
                return dynamicWebViewComponent;
            }
        } catch (err) {
            console.warn("QtWebView unavailable, checking native WebView backend:", err);
        }
        if (typeof nativeWebViewAvailable !== "undefined" && nativeWebViewAvailable) {
            try {
                var nativeComp = Qt.createQmlObject('import QtQuick 6.8; import MipoNativeWebView 1.0; Component { NativeWebView { anchors.fill: parent } }', page, "DynamicNativeWebView");
                if (nativeComp) {
                    dynamicWebViewComponent = nativeComp;
                    webViewSupported = true;
                    return dynamicWebViewComponent;
                }
            } catch (err2) {
                console.warn("NativeWebView unavailable:", err2);
            }
        }
        dynamicWebViewComponent = null;
        webViewSupported = false;
        return dynamicWebViewComponent;
    }

    Component.onCompleted: {
        ensureWebViewComponent();
        refreshDefaultState();
        if (page.app && page.isLocalWebApp && !page.localServerUrl && !page.localServerStarting) {
            prepareForApp(page.app);
        }
    }
    Connections {
        target: themeManager
        function onThemeChanged() { page.syncWebHostThemeAndLocale(); }
    }
    Connections {
        target: localeManager
        function onLanguageChanged() {
            page.syncWebHostThemeAndLocale();
            if (page.app && page.app.id && typeof appRegistry !== "undefined" && appRegistry) {
                var refreshed = appRegistry.appById(String(page.app.id));
                if (refreshed && refreshed.id) {
                    page.app = refreshed;
                    if (qmlAppLoader.item && qmlAppLoader.item.hasOwnProperty("appManifest")) {
                        qmlAppLoader.item.appManifest = refreshed;
                    }
                }
            }
            if (qmlAppLoader.item && typeof qmlAppLoader.item.refreshLocale === "function") {
                qmlAppLoader.item.refreshLocale();
            }
        }
    }
    Connections {
        target: appRegistry
        function onAppsChanged() { page.refreshDefaultState() }
        function onLocalWebAppReady(appId, url) {
            if (!page.app || String(page.app.id || "") !== String(appId || "")) return;
            page.localServerStarting = false;
            page.localServerError = "";
            page.localServerUrl = String(url || "");
            if (page.isOpenIdeApp && typeof openIdeWindowManager !== "undefined" && openIdeWindowManager) {
                openIdeWindowManager.registerEmbeddedWindow(page.localServerUrl, "", String(page.app.name || "MIPO openIDE"));
            }
            if (page.activeSubAppView && page.effectiveWebUrl.length > 0) {
                page.activeSubAppView.url = page.effectiveWebUrl;
            }
        }
        function onLocalWebAppFailed(appId, message) {
            if (!page.app || String(page.app.id || "") !== String(appId || "")) return;
            page.localServerStarting = false;
            page.localServerUrl = "";
            page.localServerError = String(message || qsTr("本地应用运行引擎启动失败"));
        }
    }

    Component {
        id: subAppWebViewComponent
        Item {
            id: subWrapper
            anchors.fill: parent
            visible: page.active && page.isWebApp && !page.loading && !page.refreshing && !page.overlayOpen
            property var innerView: null
            property string url: page.effectiveWebUrl
            readonly property bool loading: innerView ? Boolean(innerView.loading) : false
            readonly property int loadProgress: innerView ? Number(innerView.loadProgress || 0) : 0
            function reload() { if (innerView && innerView.reload) innerView.reload(); }
            onUrlChanged: {
                if (innerView && url.length > 0) innerView.url = url;
            }
            Component.onCompleted: {
                var comp = page.ensureWebViewComponent();
                if (comp) {
                    innerView = comp.createObject(subWrapper);
                    if (innerView) {
                        if (typeof innerView.loadingChanged === "function") {
                            innerView.loadingChanged.connect(function() {
                                if (!innerView.loading) page.syncWebHostThemeAndLocale();
                            });
                        }
                        if (subWrapper.url.length > 0) innerView.url = subWrapper.url;
                    }
                }
            }
            Component.onDestruction: {
                if (innerView) {
                    try { innerView.visible = false; } catch (e) {}
                    try { if (typeof innerView.stop === "function") innerView.stop(); } catch (e2) {}
                    try { innerView.destroy(); } catch (e3) {}
                    innerView = null;
                }
            }
            ColumnLayout {
                visible: !page.webViewSupported
                anchors.centerIn: parent
                width: Math.min(parent.width - 48, 460)
                spacing: 12
                Icon { Layout.alignment: Qt.AlignHCenter; name: "globe"; size: 32; color: themeManager.colors.accent }
                Label {
                    Layout.alignment: Qt.AlignHCenter
                    text: page.app ? String(page.app.name || qsTr("网页应用")) : qsTr("网页应用")
                    color: themeManager.colors.text; font.pixelSize: 16; font.bold: true
                }
                Label {
                    Layout.fillWidth: true; horizontalAlignment: Text.AlignHCenter; wrapMode: Text.WordWrap
                    text: subWrapper.url; color: themeManager.colors.muted; font.pixelSize: 12
                }
                MipoButton {
                    Layout.alignment: Qt.AlignHCenter; variant: "primary"; iconName: "fullscreen"; text: qsTr("在系统浏览器中打开")
                    onClicked: if (subWrapper.url) Qt.openUrlExternally(subWrapper.url)
                }
            }
        }
    }

    Rectangle { anchors.fill: parent; color: themeManager.colors.canvas }

    Rectangle {
        id: embeddedShellFrame
        anchors.fill: parent
        anchors.topMargin: page.floatingMode ? 10 : 0
        anchors.bottomMargin: page.floatingMode ? 10 : 0
        anchors.rightMargin: page.floatingMode ? 10 : 0
        anchors.leftMargin: page.floatingMode ? 6 : 0
        radius: page.floatingMode ? themeManager.cardRadius : 0
        color: themeManager.colors.surface
        border.width: page.floatingMode ? 1 : 0
        border.color: themeManager.colors.border
        clip: true

        Rectangle {
            visible: page.floatingMode && themeManager.dark
            anchors.top: parent.top
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.leftMargin: parent.radius
            anchors.rightMargin: parent.radius
            height: 1
            color: Qt.rgba(1, 1, 1, themeManager.stylePreset === "apple" ? 0.11 : 0.06)
            z: 5
        }

        ColumnLayout {
            anchors.fill: parent
            spacing: 0

            // In-App Embedded Header Bar
            Rectangle {
                id: inAppHeaderBar
                visible: !page.standaloneMode && page.app !== null
                Layout.fillWidth: true; Layout.preferredHeight: 40; color: "transparent"

                RowLayout {
                    anchors.fill: parent; anchors.leftMargin: 14; anchors.rightMargin: 12; spacing: 8

                    MipoLogoTile {
                        size: 24
                        accentColor: page.appLogoColor(page.app)
                        officialLogo: Boolean(page.app && page.app.id === "mipo.memory")
                    }

                    Label {
                        text: (page.app && page.app.name) ? String(page.app.name) : qsTr("应用")
                        color: themeManager.colors.text; font.pixelSize: 13; font.bold: true
                    }

                    MipoBadge {
                        visible: page.app !== null && Boolean(page.app.version)
                        text: "v" + ((page.app && page.app.version) || ""); tone: "neutral"; compact: true
                    }

                    MipoBadge { text: qsTr("运行中"); tone: "success"; dot: true; compact: true }

                    MipoBadge {
                        visible: Boolean(page.app && page.app.standaloneShortcutCreated)
                        text: qsTr("已生成独立子应用"); tone: "info"; compact: true
                    }

                    Item { Layout.fillWidth: true }

                    MipoButton {
                        id: openIdeNewWindowButton
                        objectName: "openIdeNewWindowButton"
                        visible: page.isOpenIdeApp && typeof openIdeWindowManager !== "undefined" && openIdeWindowManager !== null
                        implicitHeight: 28; leftPadding: 9; rightPadding: 9; cornerRadius: 8
                        iconName: "window"
                        text: qsTr("新窗口")
                        onClicked: page.openNewOpenIdeWindow("")
                        ToolTip.visible: hovered
                        ToolTip.text: qsTr("打开一个新的独立 OpenIDE 窗口（统一归属 OpenIDE 应用图标）")
                        ToolTip.delay: 350
                    }

                    MipoButton {
                        id: openIdeWindowSwitcherButton
                        objectName: "openIdeWindowSwitcherButton"
                        visible: page.isOpenIdeApp && typeof openIdeWindowManager !== "undefined" && openIdeWindowManager !== null
                        readonly property int totalWindowCount: (typeof openIdeWindowManager !== "undefined" && openIdeWindowManager)
                            ? openIdeWindowManager.windows.length : 0
                        implicitHeight: 28; leftPadding: 9; rightPadding: 9; cornerRadius: 8
                        iconName: "layers"
                        highlighted: (typeof openIdeWindowManager !== "undefined" && openIdeWindowManager)
                            ? openIdeWindowManager.independentWindowCount > 0 : false
                        text: qsTr("窗口") + (totalWindowCount > 0 ? (" (" + totalWindowCount + ")") : "")
                        onClicked: {
                            if (openIdeWindowsPopup.visible) {
                                openIdeWindowsPopup.close();
                            } else {
                                var pos = openIdeWindowSwitcherButton.mapToItem(page, 0, openIdeWindowSwitcherButton.height + 4);
                                openIdeWindowsPopup.x = Math.max(12, Math.min(page.width - openIdeWindowsPopup.width - 12, pos.x - openIdeWindowsPopup.width + openIdeWindowSwitcherButton.width));
                                openIdeWindowsPopup.y = Math.max(44, pos.y);
                                openIdeWindowsPopup.open();
                            }
                        }
                        ToolTip.visible: hovered
                        ToolTip.text: qsTr("查看、切换或关闭所有 OpenIDE 窗口，或在新窗口打开项目")
                        ToolTip.delay: 350
                    }

                    MipoButton {
                        id: openIdeIdeaImportButton
                        objectName: "openIdeIdeaImportButton"
                        visible: page.isOpenIdeApp
                        implicitHeight: 28; leftPadding: 9; rightPadding: 9; cornerRadius: 8
                        iconName: "bolt"
                        text: qsTr("解析 .idea")
                        onClicked: page.pickAndImportIdeaProject()
                        ToolTip.visible: hovered
                        ToolTip.text: qsTr("扫描项目目录中的 .idea 配置（部署、SSH、数据源、运行配置、排除目录等）并无损导入至 OpenIDE")
                        ToolTip.delay: 350
                    }

                    MipoButton {
                        id: inAppShortcutButton
                        visible: page.app !== null && page.app.supportsStandalone !== false
                        readonly property bool hasShortcut: Boolean(page.app && page.app.standaloneShortcutCreated)
                        implicitHeight: 28; leftPadding: 9; rightPadding: 9; cornerRadius: 8
                        flat: !hasShortcut
                        iconName: hasShortcut ? "checkbox" : "plus"; highlighted: hasShortcut
                        text: hasShortcut ? qsTr("独立子应用 ✓") : qsTr("独立图标")
                        onClicked: {
                            if (!page.app) return;
                            if (!hasShortcut) {
                                page.standaloneShortcutCreateRequested(page.app);
                                return;
                            }
                            if (inAppShortcutPopup.visible) {
                                inAppShortcutPopup.close();
                            } else {
                                var pos = inAppShortcutButton.mapToItem(page, 0, inAppShortcutButton.height + 4);
                                inAppShortcutPopup.x = Math.max(12, Math.min(page.width - inAppShortcutPopup.width - 12, pos.x));
                                inAppShortcutPopup.y = Math.max(44, pos.y);
                                inAppShortcutPopup.open();
                            }
                        }
                        ToolTip.visible: hovered
                        ToolTip.text: inAppShortcutButton.hasShortcut
                            ? qsTr("已生成独立子应用图标（桌面与应用程序目录），点击管理或启动独立子应用")
                            : qsTr("生成独立桌面/应用图标，使其成为单独的子应用")
                        ToolTip.delay: 350
                    }

                    MipoButton {
                        flat: true
                        implicitHeight: 28; leftPadding: 9; rightPadding: 9; cornerRadius: 8
                        iconName: "fullscreen"; text: qsTr("外部展示")
                        onClicked: if (page.app) page.standaloneLaunchRequested(page.app)
                        ToolTip.visible: hovered; ToolTip.text: qsTr("主动在外部窗口展示此应用，当前主窗口返回平台首页"); ToolTip.delay: 350
                    }

                    MipoButton {
                        objectName: "inAppStopButton"
                        implicitHeight: 28; leftPadding: 9; rightPadding: 9; cornerRadius: 8
                        iconName: "stop"; variant: "danger"; text: qsTr("停止")
                        onClicked: if (page.app) page.stopAppRequested(page.app)
                        ToolTip.visible: hovered
                        ToolTip.text: qsTr("停止此应用在 MIPO 内部运行的实例并返回平台首页（不影响外部独立窗口）")
                        ToolTip.delay: 350
                    }

                    MipoButton {
                        implicitHeight: 28; leftPadding: 10; rightPadding: 10; cornerRadius: 8
                        variant: "primary"; iconName: "back"; text: qsTr("返回首页")
                        onClicked: page.closeAppRequested()
                    }
                }

                Rectangle {
                    anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom
                    height: 1; color: themeManager.colors.border; opacity: 0.75
                }
            }

        // Slim WebView Navigation Bar
        Rectangle {
            visible: page.isWebApp && !(page.app && page.app.hideWebNavBar === true)
            Layout.fillWidth: true; Layout.preferredHeight: 42; color: themeManager.colors.chrome

            RowLayout {
                anchors.fill: parent; anchors.leftMargin: 14; anchors.rightMargin: 14; spacing: 8

                MipoIconButton {
                    iconName: "back"; iconSize: 15; accessibleLabel: qsTr("后退")
                    enabled: page.activeSubAppView !== null && page.activeSubAppView.canGoBack
                    onClicked: if (page.activeSubAppView) page.activeSubAppView.goBack()
                }
                Label {
                    text: page.app && page.app.embedUrl ? String(page.app.embedUrl) : ""
                    color: themeManager.colors.muted; font.pixelSize: 12; elide: Text.ElideMiddle; Layout.fillWidth: true
                }
                MipoBadge {
                    visible: page.activeSubAppView !== null && page.activeSubAppView.loading
                    text: qsTr("加载中 ") + (page.activeSubAppView ? page.activeSubAppView.loadProgress : 0) + "%"
                    tone: "accent"; compact: true
                }
            }

            Rectangle {
                anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom
                height: 1; color: themeManager.colors.border
            }
        }

        // Main Workspace Area
        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true

            // 1. Web/HTML Sub-App Packages (including managed local web-server apps like openIDE)
            Loader {
                id: subAppViewLoader
                anchors.fill: parent
                active: page.active && page.isWebApp && page.app !== null && page.effectiveWebUrl.length > 0 && page.localServerError.length === 0
                sourceComponent: subAppWebViewComponent
            }

            Item {
                anchors.fill: parent
                visible: page.isLocalWebApp && page.localServerError.length > 0
                ColumnLayout {
                    anchors.centerIn: parent; width: Math.min(parent.width - 48, 480); spacing: 12
                    Icon { Layout.alignment: Qt.AlignHCenter; name: "warning"; size: 32; color: themeManager.colors.danger }
                    Label {
                        Layout.alignment: Qt.AlignHCenter
                        text: (page.app ? String(page.app.name || page.app.id) : qsTr("应用")) + qsTr(" 启动失败")
                        color: themeManager.colors.text; font.pixelSize: 16; font.bold: true
                    }
                    Label {
                        Layout.fillWidth: true; horizontalAlignment: Text.AlignHCenter; wrapMode: Text.WordWrap
                        text: page.localServerError
                        color: themeManager.colors.danger; font.pixelSize: 12
                    }
                    RowLayout {
                        Layout.alignment: Qt.AlignHCenter; spacing: 10
                        MipoButton { text: qsTr("重试启动"); variant: "primary"; onClicked: page.prepareForApp(page.app) }
                        MipoButton { text: page.tr("apps.backToMarket", "返回应用中心"); onClicked: page.marketRequested() }
                    }
                }
            }

            // 2. Native QML App Runtime
            AppViewLoader {
                id: qmlAppLoader
                objectName: "qml-app-loader"
                anchors.fill: parent
                visible: page.active && page.isQmlApp && status === Loader.Ready
                active: page.active && page.isQmlApp && page.app !== null && String(page.app.entryUrl || "").length > 0
                sourceUrl: active ? String(page.app.entryUrl || "") : ""
                appId: active && page.app ? String(page.app.id || "") : ""
                onLoaded: {
                    if (!item) return;
                    if (item.hasOwnProperty("appManifest")) item.appManifest = page.app;
                    page.syncLoadedQmlState();
                    if (typeof item.notifyRequested === "function") {
                        item.notifyRequested.connect(function(msg) { if (msg) page.operationCompleted(String(msg)); });
                    }
                }
            }

            Item {
                anchors.fill: parent
                visible: page.standaloneMode && page.app === null
                ColumnLayout {
                    anchors.centerIn: parent; width: Math.min(parent.width - 48, 480); spacing: 12
                    Icon { Layout.alignment: Qt.AlignHCenter; name: "warning"; size: 32; color: themeManager.colors.accent }
                    Label {
                        Layout.alignment: Qt.AlignHCenter
                        text: qsTr("未找到独立应用") + (page.missingStandaloneAppId ? "（" + page.missingStandaloneAppId + "）" : "")
                        color: themeManager.colors.text; font.pixelSize: 16; font.bold: true
                    }
                    Label {
                        Layout.fillWidth: true; horizontalAlignment: Text.AlignHCenter; wrapMode: Text.WordWrap
                        text: qsTr("该应用当前未在本机 MIPO AI 应用目录中安装或已被卸载。请打开 MIPO AI 主应用，在「应用市场」安装后再启动。")
                        color: themeManager.colors.muted; font.pixelSize: 12
                    }
                    MipoButton {
                        Layout.alignment: Qt.AlignHCenter; variant: "primary"; iconName: "database"; text: qsTr("打开 MIPO 主应用")
                        onClicked: page.mainPlatformLaunchRequested()
                    }
                }
            }

            Item {
                anchors.fill: parent
                visible: page.isQmlApp && qmlAppLoader.status === Loader.Error
                ColumnLayout {
                    anchors.centerIn: parent; width: Math.min(parent.width - 48, 480); spacing: 12
                    Icon { Layout.alignment: Qt.AlignHCenter; name: "warning"; size: 32; color: themeManager.colors.danger }
                    Label { Layout.alignment: Qt.AlignHCenter; text: page.tr("apps.loadFailed", "无法加载应用界面"); color: themeManager.colors.text; font.pixelSize: 16; font.bold: true }
                    Label {
                        Layout.fillWidth: true; horizontalAlignment: Text.AlignHCenter; wrapMode: Text.WordWrap
                        text: page.app ? String(page.app.name || page.app.id || "") + "\n" + String(page.app.entryUrl || "") : ""
                        color: themeManager.colors.muted; font.pixelSize: 12
                    }
                    Label {
                        Layout.fillWidth: true; Layout.maximumHeight: 180; elide: Text.ElideRight
                        horizontalAlignment: Text.AlignHCenter; wrapMode: Text.WrapAnywhere
                        text: qmlAppLoader.errorText
                            || page.tr("apps.createFailed", "应用组件创建失败，请查看应用日志。")
                        color: themeManager.colors.danger; font.pixelSize: 11
                    }
                    RowLayout {
                        Layout.alignment: Qt.AlignHCenter; spacing: 10
                        MipoButton { text: page.tr("apps.reload", "重新加载"); variant: "primary"; onClicked: page.reloadCurrent() }
                        MipoButton { text: page.tr("apps.backToMarket", "返回应用中心"); onClicked: page.marketRequested() }
                    }
                }
            }

            MipoLoadingOverlay {
                objectName: "embedded-loading-overlay"
                anchors.fill: parent
                active: page.active && (page.loading || page.refreshing)
                title: page.localServerStarting
                    ? (qsTr("正在启动 ") + (page.app && page.app.name ? String(page.app.name) : qsTr("应用")) + "…")
                    : (qsTr("正在加载 ") + (page.app && page.app.name ? String(page.app.name) : qsTr("应用")) + "…")
            }

            EmbeddedNativeAppPanel {
                anchors.fill: parent
                visible: page.isNativeApp
                page: page
            }
        }
        }
    }

    Popup {
        id: openIdeWindowsPopup
        width: 340
        padding: 12
        modal: false
        focus: true
        popupType: Qt.platform.os === "osx" ? Popup.Window : Popup.Item
        closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
        background: Rectangle {
            radius: 12
            color: themeManager.colors.surfaceElevated
            border.color: themeManager.colors.borderStrong
            border.width: 1
        }
        contentItem: ColumnLayout {
            spacing: 8
            RowLayout {
                Layout.fillWidth: true
                spacing: 6
                Label {
                    text: qsTr("OpenIDE 窗口管理")
                    color: themeManager.colors.text
                    font.pixelSize: 13
                    font.bold: true
                    Layout.fillWidth: true
                }
                MipoBadge {
                    text: ((typeof openIdeWindowManager !== "undefined" && openIdeWindowManager) ? openIdeWindowManager.windows.length : 0) + qsTr(" 个窗口")
                    tone: "neutral"
                    compact: true
                }
            }
            RowLayout {
                Layout.fillWidth: true
                spacing: 6
                MipoButton {
                    Layout.fillWidth: true
                    implicitHeight: 30
                    variant: "primary"
                    iconName: "folder"
                    text: qsTr("在新窗口打开项目…")
                    onClicked: {
                        openIdeWindowsPopup.close();
                        page.pickProjectForNewOpenIdeWindow();
                    }
                }
                MipoButton {
                    implicitHeight: 30
                    leftPadding: 10
                    rightPadding: 10
                    iconName: "plus"
                    text: qsTr("空窗口")
                    onClicked: {
                        openIdeWindowsPopup.close();
                        page.openNewOpenIdeWindow("");
                    }
                }
            }
            Rectangle {
                Layout.fillWidth: true
                Layout.preferredHeight: 1
                color: themeManager.colors.border
            }
            Flickable {
                Layout.fillWidth: true
                Layout.preferredHeight: Math.min(260, Math.max(44, winListCol.implicitHeight))
                contentHeight: winListCol.implicitHeight
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                ColumnLayout {
                    id: winListCol
                    width: parent.width
                    spacing: 4
                    Repeater {
                        model: (typeof openIdeWindowManager !== "undefined" && openIdeWindowManager) ? openIdeWindowManager.windows : []
                        delegate: Rectangle {
                            Layout.fillWidth: true
                            implicitHeight: 46
                            radius: 8
                            color: rowHover.containsMouse ? themeManager.colors.surfaceHover : themeManager.colors.surface
                            border.color: modelData.active ? themeManager.colors.accent : themeManager.colors.border
                            border.width: 1

                            MouseArea {
                                id: rowHover
                                anchors.fill: parent
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                onClicked: {
                                    openIdeWindowsPopup.close();
                                    if (typeof openIdeWindowManager !== "undefined" && openIdeWindowManager) {
                                        openIdeWindowManager.focusWindow({ windowId: String(modelData.windowId || "") });
                                    }
                                }
                            }

                            RowLayout {
                                anchors.fill: parent
                                anchors.leftMargin: 10
                                anchors.rightMargin: 8
                                spacing: 8
                                Rectangle {
                                    width: 8
                                    height: 8
                                    radius: 4
                                    color: modelData.minimized
                                        ? themeManager.colors.warning
                                        : (modelData.active ? themeManager.colors.success : themeManager.colors.accent)
                                }
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 1
                                    RowLayout {
                                        Layout.fillWidth: true
                                        spacing: 6
                                        Label {
                                            text: String(modelData.projectName || modelData.title || "MIPO openIDE")
                                            color: themeManager.colors.text
                                            font.pixelSize: 12
                                            font.bold: true
                                            elide: Text.ElideRight
                                            Layout.fillWidth: true
                                        }
                                        MipoBadge {
                                            text: modelData.isEmbedded ? qsTr("主窗口") : qsTr("独立窗口")
                                            tone: modelData.isEmbedded ? "neutral" : "info"
                                            compact: true
                                        }
                                    }
                                    Label {
                                        text: modelData.project ? String(modelData.project) : qsTr("欢迎页 / 未打开项目")
                                        color: themeManager.colors.muted
                                        font.pixelSize: 10
                                        elide: Text.ElideMiddle
                                        Layout.fillWidth: true
                                    }
                                }
                                MipoIconButton {
                                    visible: !modelData.isEmbedded
                                    iconName: "minus"
                                    iconSize: 12
                                    implicitWidth: 24
                                    implicitHeight: 24
                                    accessibleLabel: qsTr("关闭此窗口")
                                    onClicked: {
                                        if (typeof openIdeWindowManager !== "undefined" && openIdeWindowManager) {
                                            openIdeWindowManager.requestWindowAction(String(modelData.windowId || ""), "close");
                                        }
                                    }
                                }
                            }
                        }
                    }
                    Label {
                        visible: (typeof openIdeWindowManager === "undefined" || !openIdeWindowManager || openIdeWindowManager.windows.length === 0)
                        text: qsTr("当前暂无已注册的 OpenIDE 窗口")
                        color: themeManager.colors.muted
                        font.pixelSize: 12
                        Layout.alignment: Qt.AlignHCenter
                        Layout.topMargin: 8
                        Layout.bottomMargin: 8
                    }
                }
            }
        }
    }

    StandaloneShortcutPopup {
        id: inAppShortcutPopup
        targetApp: page.app
        onOpenStandaloneRequested: function(appData) { page.standaloneLaunchRequested(appData); }
        onRevealRequested: function(appData) { page.standaloneShortcutRevealRequested(appData); }
        onCreateRequested: function(appData) { page.standaloneShortcutCreateRequested(appData); }
        onRemoveRequested: function(appData) { page.standaloneShortcutRemoveRequested(appData); }
    }

    Connections {
        target: typeof windowController !== "undefined" ? windowController : null
        function onNativeClickOutsidePopups() {
            if (inAppShortcutPopup.visible) inAppShortcutPopup.close();
            if (openIdeWindowsPopup.visible) openIdeWindowsPopup.close();
        }
    }
}
