import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Window 6.8
import Qt.labs.platform as Platform

ApplicationWindow {
    id: runtimeWin
    visible: true
    width: 1200
    height: 780
    minimumWidth: 760
    minimumHeight: 520
    readonly property bool isMacPlatform: Qt.platform.os === "osx"
    readonly property bool isWindowsPlatform: Qt.platform.os === "windows"
    property bool exitApproved: false
    property bool runtimeHasStandaloneIcon: false
    property bool runtimeMinimizedInTray: false
    property string localizedAppName: mipoRuntimeAppName
    readonly property string rawRuntimeIconPath: typeof mipoRuntimeIconPath === "string" ? mipoRuntimeIconPath : ""
    readonly property string runtimeTrayIconUrl: {
        var raw = String(rawRuntimeIconPath || "").trim();
        if (!raw) return "";
        if (raw.indexOf("file://") === 0 || raw.indexOf("qrc:/") === 0) return raw;
        var norm = raw.replace(/\\/g, "/");
        return (norm.indexOf("/") === 0 ? "file://" : "file:///") + norm;
    }
    title: localizedAppName + (mipoRuntimeAppVersion ? (" v" + mipoRuntimeAppVersion) : "")
    color: themeManager.colors.canvas

    Timer {
        id: runtimeTrayHideTimer
        interval: 30
        repeat: false
        onTriggered: if (!runtimeWin.isWindowsPlatform && !runtimeWin.isMacPlatform && runtimeWin.visible && runtimeWin.visibility !== Window.Minimized) runtimeTrayIcon.visible = false
    }

    function refreshRuntimeShortcutStatus() {
        if (typeof appRegistry !== "undefined" && appRegistry && mipoRuntimeAppId
            && typeof appRegistry.standaloneShortcutStatus === "function") {
            var st = appRegistry.standaloneShortcutStatus(mipoRuntimeAppId);
            runtimeWin.runtimeHasStandaloneIcon = Boolean(st && st.exists === true);
        } else {
            runtimeWin.runtimeHasStandaloneIcon = false;
        }
        var closeMode = (typeof windowController !== "undefined" && windowController)
            ? String(windowController.externalAppCloseAction || "ask")
            : "ask";
        var wantTrayOnMin = runtimeWin.isMacPlatform || (closeMode === "minimize") || runtimeWin.runtimeHasStandaloneIcon;
        if (typeof windowController !== "undefined" && windowController) {
            if (typeof windowController.setMinimizeToTrayOnMinimize === "function") {
                windowController.setMinimizeToTrayOnMinimize(wantTrayOnMin);
            }
            if (runtimeWin.isMacPlatform && typeof windowController.setMinimizeToTrayOnMac === "function") {
                windowController.setMinimizeToTrayOnMac(wantTrayOnMin);
            }
        }
        runtimeWin.syncRuntimeTrayMenu();
    }

    function syncRuntimeTrayMenu() {
        var appTitle = String(runtimeWin.localizedAppName || mipoRuntimeAppName || mipoRuntimeAppId || "MIPO");
        var openLbl = qsTr("打开 ") + appTitle;
        var quitLbl = qsTr("退出 ") + appTitle;
        if (runtimeWin.isMacPlatform && typeof windowController !== "undefined" && windowController) {
            var showMacTray = runtimeWin.runtimeMinimizedInTray && !runtimeWin.exitApproved;
            windowController.setMacTrayIcon(
                showMacTray,
                appTitle,
                openLbl,
                quitLbl,
                runtimeWin.rawRuntimeIconPath
            );
            if (showMacTray) {
                windowController.setMacTrayMenuItems([
                    { type: "item", title: openLbl, action: "open", symbol: "macwindow" },
                    { type: "separator" },
                    { type: "item", title: quitLbl, action: "quit", symbol: "power" }
                ]);
            }
        }
    }

    function minimizeExternalSubApp(showHint) {
        runtimeCloseDialog.close();
        if (runtimeTrayIcon.available || runtimeWin.isWindowsPlatform || runtimeWin.isMacPlatform) {
            runtimeWin.minimizeToTray(showHint);
            return;
        }
        if (typeof windowController !== "undefined" && windowController && typeof windowController.minimizeWindowToTaskbar === "function") {
            windowController.minimizeWindowToTaskbar(runtimeWin);
        } else {
            runtimeWin.showMinimized();
        }
    }

    function minimizeToTray(showHint) {
        runtimeTrayHideTimer.stop();
        runtimeCloseDialog.close();
        runtimeWin.runtimeMinimizedInTray = true;
        runtimeWin.syncRuntimeTrayMenu();
        if (!runtimeWin.isMacPlatform) runtimeTrayIcon.visible = true;
        runtimeWin.hide();
        if (runtimeWin.isMacPlatform && typeof windowController !== "undefined" && windowController) {
            windowController.setDockIconVisible(false);
        }
        if (showHint === true && !runtimeWin.isMacPlatform && (runtimeTrayIcon.available || runtimeWin.isWindowsPlatform)) {
            var appTitle = String(runtimeWin.localizedAppName || mipoRuntimeAppName || "MIPO");
            runtimeTrayIcon.showMessage(appTitle, appTitle + qsTr(" 已缩小到系统托盘，点击托盘图标可随时打开。"));
        }
    }

    function restoreFromTray() {
        runtimeWin.runtimeMinimizedInTray = false;
        runtimeWin.syncRuntimeTrayMenu();
        if (!runtimeWin.isMacPlatform) runtimeTrayIcon.visible = false;
        if (typeof windowController !== "undefined" && windowController) {
            if (typeof windowController.noteUserActivity === "function") windowController.noteUserActivity();
            if (runtimeWin.isMacPlatform) windowController.setDockIconVisible(true);
            windowController.bringToFront(runtimeWin);
        } else {
            runtimeWin.show();
            runtimeWin.raise();
            runtimeWin.requestActivate();
        }
    }

    function exitRuntimeApp() {
        var ids = Object.keys(openIdeWindowInstances);
        for (var i = 0; i < ids.length; i++) {
            var w = openIdeWindowInstances[ids[i]];
            if (w) {
                try { w.close(); } catch (err) {}
            }
        }
        openIdeWindowInstances = ({});
        exitApproved = true;
        if (runtimeWin.isMacPlatform && typeof windowController !== "undefined" && windowController) {
            windowController.setMacTrayIcon(false, "", "", "");
        }
        runtimeTrayIcon.visible = false;
        runtimeCloseDialog.close();
        Qt.quit();
    }

    onVisibilityChanged: {
        var closeMode = (typeof windowController !== "undefined" && windowController)
            ? String(windowController.externalAppCloseAction || "ask")
            : "ask";
        var wantTrayOnMin = runtimeWin.isMacPlatform || (closeMode === "minimize") || runtimeWin.runtimeHasStandaloneIcon;
        if (runtimeWin.visibility === Window.Minimized && wantTrayOnMin && !runtimeWin.exitApproved && !runtimeWin.runtimeMinimizedInTray) {
            Qt.callLater(function() {
                if (runtimeWin.visibility === Window.Minimized && !runtimeWin.exitApproved && !runtimeWin.runtimeMinimizedInTray) {
                    runtimeWin.minimizeToTray(false);
                }
            });
        }
    }

    onClosing: function(closeEvent) {
        if (exitApproved) {
            exitApproved = true;
            return;
        }
        runtimeWin.refreshRuntimeShortcutStatus();
        var savedAction = "ask";
        if (typeof windowController !== "undefined" && windowController) {
            savedAction = typeof windowController.refreshExternalAppCloseAction === "function"
                ? windowController.refreshExternalAppCloseAction()
                : String(windowController.externalAppCloseAction || "ask");
        }
        if (savedAction === "quit") {
            closeEvent.accepted = true;
            runtimeWin.exitRuntimeApp();
            return;
        }
        if (savedAction === "minimize") {
            closeEvent.accepted = false;
            runtimeWin.minimizeExternalSubApp(false);
            return;
        }
        closeEvent.accepted = false;
        runtimeRememberChoice.checked = true;
        runtimeCloseDialog.open();
    }

    Component.onCompleted: {
        runtimeWin.refreshRuntimeShortcutStatus();
    }

    Connections {
        target: typeof appRegistry !== "undefined" ? appRegistry : null
        ignoreUnknownSignals: true
        function onAppsChanged() {
            runtimeWin.refreshRuntimeShortcutStatus();
        }
    }

    Connections {
        target: typeof localeManager !== "undefined" ? localeManager : null
        ignoreUnknownSignals: true
        function onLanguageChanged() {
            if (typeof appRegistry !== "undefined" && appRegistry && mipoRuntimeAppId) {
                var refreshed = appRegistry.appById(mipoRuntimeAppId);
                if (refreshed && refreshed.name) {
                    runtimeWin.localizedAppName = String(refreshed.name);
                }
            }
            runtimeWin.syncRuntimeTrayMenu();
            if (qmlHost.item && typeof qmlHost.item.refreshLocale === "function") {
                qmlHost.item.refreshLocale();
            }
        }
    }

    property bool appLoaded: false
    property string loadError: ""
    property var dynamicWebViewComponent: null
    property bool webViewSupported: false

    signal smokeOutcome(bool ok, string detail)

    function ensureWebViewComponent() {
        if (dynamicWebViewComponent !== null) return dynamicWebViewComponent;
        try {
            var comp = Qt.createQmlObject(
                'import QtQuick 6.8; import QtWebView; Component { WebView { anchors.fill: parent } }',
                runtimeWin,
                "RuntimeWebView"
            );
            if (comp) {
                dynamicWebViewComponent = comp;
                webViewSupported = true;
                return dynamicWebViewComponent;
            }
        } catch (err) {}
        if (typeof nativeWebViewAvailable !== "undefined" && nativeWebViewAvailable) {
            try {
                var nativeComp = Qt.createQmlObject(
                    'import QtQuick 6.8; import MipoNativeWebView 1.0; Component { NativeWebView { anchors.fill: parent } }',
                    runtimeWin,
                    "RuntimeNativeWebView"
                );
                if (nativeComp) {
                    dynamicWebViewComponent = nativeComp;
                    webViewSupported = true;
                    return dynamicWebViewComponent;
                }
            } catch (err2) {}
        }
        dynamicWebViewComponent = null;
        webViewSupported = false;
        return dynamicWebViewComponent;
    }

    // QML App Host (loaded strictly from disk under applications/<appId>/<version>/)
    Loader {
        id: qmlHost
        anchors.fill: parent
        active: mipoRuntimeAppType === "qml" && mipoRuntimeEntryUrl.length > 0
        source: active ? mipoRuntimeEntryUrl : ""
        asynchronous: false
        onStatusChanged: {
            if (status === Loader.Ready) {
                runtimeWin.appLoaded = true;
                runtimeWin.loadError = "";
                runtimeWin.smokeOutcome(true, "QML app loaded from disk: " + mipoRuntimeEntryUrl);
            } else if (status === Loader.Error) {
                runtimeWin.appLoaded = false;
                runtimeWin.loadError = qsTr("无法加载独立应用界面：") + mipoRuntimeEntryUrl;
                runtimeWin.smokeOutcome(false, runtimeWin.loadError);
            }
        }
    }

    // Isolated Web App Host
    Item {
        id: webHost
        anchors.fill: parent
        visible: mipoRuntimeAppType === "web"
        property var innerView: null
        property string activeWebUrl: mipoRuntimeEmbedUrl

        function decoratedLocalWebUrl(rawUrl) {
            var base = String(rawUrl || "");
            if (!base) return "";
            var hashIdx = base.indexOf("#");
            if (hashIdx >= 0) base = base.slice(0, hashIdx);
            var hostTheme = themeManager.dark ? "dark" : "light";
            var hostLocale = (localeManager && localeManager.language) ? String(localeManager.language) : "zh-CN";
            var suffix = "#mipo_theme=" + encodeURIComponent(hostTheme) + "&mipo_locale=" + encodeURIComponent(hostLocale);
            var isMultiWin = (typeof mipoRuntimeMultiWindow !== "undefined" && mipoRuntimeMultiWindow === true);
            if (isMultiWin) {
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

        function syncHostStateToWeb() {
            if (!innerView || typeof innerView.runJavaScript !== "function") return;
            var payload = JSON.stringify({
                theme: themeManager.dark ? "dark" : "light",
                locale: (localeManager && localeManager.language) ? String(localeManager.language) : "zh-CN"
            });
            try {
                innerView.runJavaScript("if (window.__mipoSyncHostState) window.__mipoSyncHostState(" + payload + ");");
            } catch (err) {}
        }

        function applyWebUrl(urlStr) {
            activeWebUrl = String(urlStr || "");
            if (innerView && activeWebUrl.length > 0) {
                innerView.url = activeWebUrl;
            }
        }

        Component.onCompleted: {
            if (mipoRuntimeAppType !== "web") return;
            var comp = runtimeWin.ensureWebViewComponent();
            if (comp) {
                innerView = comp.createObject(webHost);
                if (innerView && typeof innerView.loadingChanged === "function") {
                    innerView.loadingChanged.connect(function() {
                        if (!innerView.loading) webHost.syncHostStateToWeb();
                    });
                }
            }
            if (typeof mipoRuntimeHasLocalWebServer !== "undefined" && mipoRuntimeHasLocalWebServer === true
                && typeof appRegistry !== "undefined" && appRegistry && typeof appRegistry.ensureLocalWebApp === "function") {
                var res = appRegistry.ensureLocalWebApp(mipoRuntimeAppId);
                if (res && res.ok === true && res.ready === true && res.url) {
                    if (typeof mipoRuntimeMultiWindow !== "undefined" && mipoRuntimeMultiWindow === true
                        && typeof openIdeWindowManager !== "undefined" && openIdeWindowManager) {
                        openIdeWindowManager.registerEmbeddedWindow(String(res.url), "", mipoRuntimeAppName);
                    }
                    applyWebUrl(decoratedLocalWebUrl(String(res.url)));
                } else if (!res || res.ok !== true) {
                    runtimeWin.loadError = (res && res.message) ? String(res.message) : qsTr("本地应用引擎启动失败");
                }
            } else if (mipoRuntimeEmbedUrl.length > 0) {
                applyWebUrl(mipoRuntimeEmbedUrl);
            }
            runtimeWin.appLoaded = true;
            runtimeWin.smokeOutcome(true, (comp ? "Web app loaded in isolated WebView: " : "Web app fallback view ready: ") + activeWebUrl);
        }

        Connections {
            target: themeManager
            function onThemeChanged() { webHost.syncHostStateToWeb(); }
        }
        Connections {
            target: localeManager
            function onLanguageChanged() { webHost.syncHostStateToWeb(); }
        }
        Connections {
            target: appRegistry
            function onLocalWebAppReady(appId, url) {
                if (String(appId || "") !== String(mipoRuntimeAppId || "")) return;
                if (typeof mipoRuntimeMultiWindow !== "undefined" && mipoRuntimeMultiWindow === true
                    && typeof openIdeWindowManager !== "undefined" && openIdeWindowManager) {
                    openIdeWindowManager.registerEmbeddedWindow(String(url || ""), "", mipoRuntimeAppName);
                }
                webHost.applyWebUrl(webHost.decoratedLocalWebUrl(String(url || "")));
            }
            function onLocalWebAppFailed(appId, message) {
                if (String(appId || "") !== String(mipoRuntimeAppId || "")) return;
                runtimeWin.loadError = String(message || qsTr("本地应用引擎启动失败"));
            }
        }

        ColumnLayout {
            visible: webHost.visible && !runtimeWin.webViewSupported
            anchors.centerIn: parent
            width: Math.min(parent.width - 48, 480)
            spacing: 12

            Label {
                Layout.alignment: Qt.AlignHCenter
                text: mipoRuntimeAppName
                color: themeManager.colors.text
                font.pixelSize: 18
                font.bold: true
            }
            Label {
                Layout.fillWidth: true
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.WordWrap
                text: webHost.activeWebUrl
                color: themeManager.colors.muted
                font.pixelSize: 12
            }
            Button {
                Layout.alignment: Qt.AlignHCenter
                text: qsTr("在系统浏览器中打开")
                onClicked: if (webHost.activeWebUrl) Qt.openUrlExternally(webHost.activeWebUrl)
            }
        }
    }

    // Error Fallback
    Rectangle {
        anchors.fill: parent
        visible: runtimeWin.loadError.length > 0
        color: themeManager.colors.canvas

        ColumnLayout {
            anchors.centerIn: parent
            width: Math.min(parent.width - 48, 520)
            spacing: 10

            Label {
                Layout.alignment: Qt.AlignHCenter
                text: qsTr("独立应用启动失败")
                color: themeManager.colors.danger
                font.pixelSize: 17
                font.bold: true
            }
            Label {
                Layout.fillWidth: true
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.WordWrap
                text: runtimeWin.loadError
                color: themeManager.colors.muted
                font.pixelSize: 13
            }
        }
    }

    property var openIdeWindowInstances: ({})
    Component {
        id: runtimeOpenIdeWindowComponent
        OpenIdeWindow {}
    }
    Connections {
        target: typeof openIdeWindowManager !== "undefined" ? openIdeWindowManager : null
        function onOpenWindowRequested(windowSpec) {
            if (!windowSpec || !windowSpec.windowId) return;
            var wid = String(windowSpec.windowId);
            if (runtimeWin.openIdeWindowInstances[wid]) {
                runtimeWin.openIdeWindowInstances[wid].focusSelf();
                return;
            }
            var win = runtimeOpenIdeWindowComponent.createObject(null, {
                windowSpec: windowSpec,
                standaloneHostMode: true
            });
            if (!win) return;
            var nextMap = Object.assign({}, runtimeWin.openIdeWindowInstances);
            nextMap[wid] = win;
            runtimeWin.openIdeWindowInstances = nextMap;
            win.closedWindow.connect(function(closedId) {
                var updated = Object.assign({}, runtimeWin.openIdeWindowInstances);
                var ref = updated[closedId];
                delete updated[closedId];
                runtimeWin.openIdeWindowInstances = updated;
                if (ref) ref.destroy();
            });
        }
        function onWindowUrlReady(windowId, url) {
            var targetWin = runtimeWin.openIdeWindowInstances[String(windowId || "")];
            if (targetWin && url) targetWin.setTargetUrl(String(url));
        }
        function onFocusWindowRequested(windowId) {
            var wid = String(windowId || "");
            if (wid === "main") {
                runtimeWin.show();
                runtimeWin.raise();
                runtimeWin.requestActivate();
                return;
            }
            var targetWin = runtimeWin.openIdeWindowInstances[wid];
            if (targetWin) targetWin.focusSelf();
        }
        function onCloseWindowRequested(windowId) {
            var targetWin = runtimeWin.openIdeWindowInstances[String(windowId || "")];
            if (targetWin) targetWin.close();
        }
        function onWindowTitleUpdated(windowId, title) {
            var targetWin = runtimeWin.openIdeWindowInstances[String(windowId || "")];
            if (targetWin && title) targetWin.title = String(title);
        }
        function onWindowActionRequested(windowId, action) {
            var wid = String(windowId || "");
            if (wid === "main") {
                if (action === "minimize") runtimeWin.showMinimized();
                else if (action === "toggleMaximize" || action === "maximize") runtimeWin.showMaximized();
                else if (action === "unmaximize") runtimeWin.showNormal();
                else if (action === "toggleFullscreen") {
                    if (runtimeWin.visibility === Window.FullScreen) runtimeWin.showNormal();
                    else runtimeWin.showFullScreen();
                } else if (action === "focus" || action === "unminimize") {
                    runtimeWin.showNormal();
                    runtimeWin.raise();
                    runtimeWin.requestActivate();
                }
                return;
            }
            var targetWin = runtimeWin.openIdeWindowInstances[wid];
            if (targetWin) targetWin.performWindowAction(action);
        }
    }

    Connections {
        target: windowController
        function onActivationRequested() {
            runtimeWin.restoreFromTray();
        }
        function onMinimizeToTrayRequested() {
            runtimeWin.minimizeToTray(false);
        }
        function onMacTrayOpenRequested() {
            runtimeWin.restoreFromTray();
        }
        function onMacTrayQuitRequested() {
            runtimeWin.exitRuntimeApp();
        }
        function onExternalAppCloseActionChanged() {
            runtimeWin.refreshRuntimeShortcutStatus();
        }
    }

    Platform.SystemTrayIcon {
        id: runtimeTrayIcon
        visible: !runtimeWin.isMacPlatform && runtimeWin.runtimeMinimizedInTray && !runtimeWin.exitApproved
        icon.source: runtimeWin.runtimeTrayIconUrl
        tooltip: String(runtimeWin.localizedAppName || mipoRuntimeAppName || "MIPO")
        menu: Platform.Menu {
            Platform.MenuItem {
                text: qsTr("打开 ") + String(runtimeWin.localizedAppName || mipoRuntimeAppName || "MIPO")
                onTriggered: runtimeWin.restoreFromTray()
            }
            Platform.MenuSeparator {}
            Platform.MenuItem {
                text: qsTr("退出 ") + String(runtimeWin.localizedAppName || mipoRuntimeAppName || "MIPO")
                onTriggered: runtimeWin.exitRuntimeApp()
            }
        }
        onActivated: function(reason) {
            if (reason === Platform.SystemTrayIcon.Trigger || reason === Platform.SystemTrayIcon.DoubleClick) {
                runtimeWin.restoreFromTray();
            }
        }
    }

    Dialog {
        id: runtimeCloseDialog
        modal: true
        focus: true
        dim: true
        padding: 22
        width: 420
        anchors.centerIn: Overlay.overlay
        closePolicy: Popup.CloseOnEscape

        background: Rectangle {
            radius: 16
            color: themeManager.colors.surfaceElevated || themeManager.colors.surface
            border.color: themeManager.colors.borderStrong || themeManager.colors.border
            border.width: 1
        }

        contentItem: ColumnLayout {
            spacing: 12

            Label {
                Layout.fillWidth: true
                text: qsTr("关闭 ") + String(runtimeWin.localizedAppName || mipoRuntimeAppName || "MIPO") + qsTr("？")
                color: themeManager.colors.text
                font.pixelSize: 17
                font.bold: true
            }
            Label {
                Layout.fillWidth: true
                text: qsTr("选择最小化到系统托盘继续在后台运行，或完全退出当前子应用。")
                color: themeManager.colors.muted
                font.pixelSize: 12
                wrapMode: Text.WordWrap
            }
            CheckBox {
                id: runtimeRememberChoice
                checked: true
                text: qsTr("记住我的选择，下次不再提示")
                contentItem: Label {
                    text: runtimeRememberChoice.text
                    color: themeManager.colors.text
                    font.pixelSize: 12
                    leftPadding: runtimeRememberChoice.indicator.width + runtimeRememberChoice.spacing
                    verticalAlignment: Text.AlignVCenter
                }
            }
            Label {
                Layout.fillWidth: true
                text: qsTr("之后可随时在主应用「设置 → 外部子应用关闭行为」中重新调整。")
                color: themeManager.colors.muted
                font.pixelSize: 11
                wrapMode: Text.WordWrap
            }
            Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.border }
            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                Button {
                    Layout.fillWidth: true
                    text: qsTr("最小化到托盘")
                    onClicked: {
                        if (runtimeRememberChoice.checked && typeof windowController !== "undefined" && windowController) {
                            windowController.setExternalAppCloseAction("minimize");
                        }
                        runtimeWin.minimizeExternalSubApp(true);
                    }
                }
                Button {
                    Layout.fillWidth: true
                    text: qsTr("退出 ") + String(runtimeWin.localizedAppName || mipoRuntimeAppName || "MIPO")
                    onClicked: {
                        if (runtimeRememberChoice.checked && typeof windowController !== "undefined" && windowController) {
                            windowController.setExternalAppCloseAction("quit");
                        }
                        runtimeWin.exitRuntimeApp();
                    }
                }
                Button {
                    Layout.preferredWidth: 76
                    text: qsTr("取消")
                    onClicked: runtimeCloseDialog.close()
                }
            }
        }
    }
}
