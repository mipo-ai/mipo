import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Window 6.8

Window {
    id: ideWin

    property string appId: (typeof mipoStandaloneAppId === "string" && mipoStandaloneAppId.length > 0)
        ? mipoStandaloneAppId
        : ((typeof mipoRuntimeAppId === "string" && mipoRuntimeAppId.length > 0) ? mipoRuntimeAppId : "mipo.openide")
    property var windowSpec: ({})
    property bool standaloneHostMode: false
    property var appIdentity: (typeof mipoOpenIdeIdentity !== "undefined" && mipoOpenIdeIdentity) ? mipoOpenIdeIdentity : ({})
    property bool serverStarting: false
    property string serverError: ""
    property bool missingAppMode: false

    readonly property string windowId: windowSpec && windowSpec.windowId ? String(windowSpec.windowId) : ""
    readonly property string windowLabel: windowSpec && windowSpec.windowLabel ? String(windowSpec.windowLabel) : windowId
    property string rawTargetUrl: windowSpec && windowSpec.url ? String(windowSpec.url) : ""
    property var dynamicWebViewComponent: null
    property var innerView: null
    property bool webViewSupported: false
    property bool closedNotified: false
    property bool shortcutCreated: false
    property string inlineToastText: ""

    signal closedWindow(string closedWindowId)
    signal retryServerRequested()

    flags: Qt.Window
    transientParent: null
    visible: true
    color: themeManager.colors.canvas
    minimumWidth: 820
    minimumHeight: 540
    width: Math.min(1340, Math.max(920, (Screen.desktopAvailableWidth || 1440) - 100))
    height: Math.min(860, Math.max(620, (Screen.desktopAvailableHeight || 900) - 90))
    title: (windowSpec && windowSpec.title && String(windowSpec.title).length > 0)
        ? String(windowSpec.title)
        : "MIPO openIDE"

    readonly property int openWindowCount: (typeof openIdeWindowManager !== "undefined" && openIdeWindowManager && openIdeWindowManager.windows)
        ? openIdeWindowManager.windows.length
        : 1

    function showToast(msg) {
        if (!msg) return;
        inlineToastText = String(msg);
        toastHideTimer.restart();
    }

    function refreshShortcutState() {
        if (typeof appRegistry === "undefined" || !appRegistry || typeof appRegistry.standaloneShortcutStatus !== "function") return;
        var st = appRegistry.standaloneShortcutStatus(ideWin.appId);
        ideWin.shortcutCreated = Boolean(st && st.exists === true);
    }

    function syncPlatformIdentity() {
        if (typeof windowController === "undefined" || !windowController || typeof windowController.applyAppWindowIdentity !== "function") return;
        var ident = ideWin.appIdentity || ({});
        if ((!ident.appId || !ident.iconPath) && typeof appRegistry !== "undefined" && appRegistry && typeof appRegistry.appPlatformIdentity === "function") {
            ident = appRegistry.appPlatformIdentity(ideWin.appId);
            ideWin.appIdentity = ident;
        }
        windowController.applyAppWindowIdentity(
            ideWin,
            String(ident.appId || ideWin.appId),
            String(ident.displayTitle || ideWin.title || ideWin.appId),
            String(ident.iconPath || ""),
            String(ident.relaunchCommand || "")
        );
    }

    function decoratedWindowUrl(urlStr) {
        var base = String(urlStr || "");
        if (!base) return "";
        var hashIdx = base.indexOf("#");
        if (hashIdx >= 0) base = base.slice(0, hashIdx);
        var hostTheme = themeManager.dark ? "dark" : "light";
        var hostLocale = (localeManager && localeManager.language) ? String(localeManager.language) : "zh-CN";
        var suffix = "#mipo_theme=" + encodeURIComponent(hostTheme)
                   + "&mipo_locale=" + encodeURIComponent(hostLocale)
                   + "&mipo_win_id=" + encodeURIComponent(ideWin.windowId);
        if (typeof appRegistry !== "undefined" && appRegistry && typeof appRegistry.nativeWebBridgeInfo === "function") {
            var bridge = appRegistry.nativeWebBridgeInfo();
            if (bridge && bridge.ok === true && bridge.url && bridge.token) {
                suffix += "&mipo_bridge=" + encodeURIComponent(String(bridge.url))
                        + "&mipo_bridge_token=" + encodeURIComponent(String(bridge.token));
            }
        }
        return base + suffix;
    }

    function setTargetUrl(urlStr) {
        ideWin.rawTargetUrl = String(urlStr || "");
        if (ideWin.rawTargetUrl.length === 0) return;
        if (!ideWin.innerView) {
            var comp = ensureWebViewComponent();
            if (comp) {
                ideWin.innerView = comp.createObject(webContainer);
                if (ideWin.innerView && typeof ideWin.innerView.loadingChanged === "function") {
                    ideWin.innerView.loadingChanged.connect(function() {
                        if (!ideWin.innerView.loading) ideWin.syncHostStateToWeb();
                    });
                }
            }
        }
        if (ideWin.innerView) {
            var fullUrl = ideWin.decoratedWindowUrl(ideWin.rawTargetUrl);
            if (fullUrl.length > 0) ideWin.innerView.url = fullUrl;
        }
    }

    function syncHostStateToWeb() {
        if (!ideWin.innerView || typeof ideWin.innerView.runJavaScript !== "function") return;
        var payload = JSON.stringify({
            theme: themeManager.dark ? "dark" : "light",
            locale: (localeManager && localeManager.language) ? String(localeManager.language) : "zh-CN"
        });
        try {
            ideWin.innerView.runJavaScript("if (window.__mipoSyncHostState) window.__mipoSyncHostState(" + payload + ");");
        } catch (err) {}
    }

    function ensureWebViewComponent() {
        if (dynamicWebViewComponent !== null) return dynamicWebViewComponent;
        try {
            var comp = Qt.createQmlObject(
                'import QtQuick 6.8; import QtWebView; Component { WebView { anchors.fill: parent } }',
                ideWin,
                "OpenIdeWindowWebView"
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
                    ideWin,
                    "OpenIdeWindowNativeWebView"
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

    function focusSelf() {
        if (typeof windowController !== "undefined" && windowController && typeof windowController.focusNativeWindow === "function") {
            windowController.focusNativeWindow(ideWin);
            return;
        }
        if (ideWin.visibility === Window.Minimized) {
            ideWin.showNormal();
        } else if (!ideWin.visible) {
            ideWin.show();
        }
        ideWin.raise();
        ideWin.requestActivate();
    }

    function performWindowAction(action) {
        var act = String(action || "");
        if (act === "minimize") {
            ideWin.showMinimized();
        } else if (act === "unminimize" || act === "focus") {
            ideWin.focusSelf();
        } else if (act === "maximize") {
            if (typeof windowController !== "undefined" && windowController) {
                if (ideWin.visibility !== Window.Maximized) windowController.toggleMaximize(ideWin);
            } else {
                ideWin.showMaximized();
            }
        } else if (act === "unmaximize") {
            if (typeof windowController !== "undefined" && windowController) {
                windowController.toggleMaximize(ideWin);
            } else {
                ideWin.showNormal();
            }
        } else if (act === "toggleMaximize") {
            if (typeof windowController !== "undefined" && windowController) {
                windowController.toggleMaximize(ideWin);
            } else if (ideWin.visibility === Window.Maximized) {
                ideWin.showNormal();
            } else {
                ideWin.showMaximized();
            }
        } else if (act === "toggleFullscreen") {
            if (typeof windowController !== "undefined" && windowController) {
                windowController.toggleFullScreen(ideWin);
            } else if (ideWin.visibility === Window.FullScreen) {
                ideWin.showNormal();
            } else {
                ideWin.showFullScreen();
            }
        } else if (act === "close") {
            ideWin.close();
        }
    }

    function openNewBlankWindow() {
        if (typeof openIdeWindowManager === "undefined" || !openIdeWindowManager) return;
        var res = openIdeWindowManager.openWindow({ blank: true, allowPendingServer: true });
        if (!res || res.ok !== true) {
            ideWin.showToast((res && res.message) ? String(res.message) : qsTr("无法打开新的 openIDE 窗口"));
        }
    }

    function pickProjectForNewWindow() {
        if (typeof appRegistry === "undefined" || !appRegistry || typeof openIdeWindowManager === "undefined" || !openIdeWindowManager) return;
        var res = appRegistry.pickNativePath({
            directory: true,
            title: qsTr("选择要在新窗口打开的项目目录")
        });
        if (res && res.ok === true && !res.cancelled && res.path) {
            var opened = openIdeWindowManager.openWindow({
                project: String(res.path),
                allowPendingServer: true
            });
            if (opened && opened.kind === "focused") {
                ideWin.showToast(qsTr("该项目已在独立窗口打开，已为你切换至对应窗口"));
            } else if (!opened || opened.ok !== true) {
                ideWin.showToast((opened && opened.message) ? String(opened.message) : qsTr("无法打开新的 openIDE 窗口"));
            }
        }
    }

    function pickAndImportIdeaProject() {
        if (typeof appRegistry === "undefined" || !appRegistry) return;
        var res = appRegistry.pickNativePath({
            directory: true,
            title: qsTr("选择包含 .idea 配置的项目目录")
        });
        if (!res || res.ok !== true || res.cancelled || !res.path) return;
        var imported = appRegistry.importIdeaProject(String(res.path), true);
        if (!imported || imported.ok !== true) {
            ideWin.showToast(qsTr("解析 .idea 配置失败"));
            return;
        }
        if (imported.detected !== true) {
            ideWin.showToast(qsTr("所选目录中未检测到 .idea 配置目录"));
            return;
        }
        ideWin.showToast(imported.summary ? String(imported.summary) : qsTr("已导入 .idea 配置至 .openide"));
    }

    function applyInitialCascadePosition() {
        var availW = Screen.desktopAvailableWidth || 1440;
        var availH = Screen.desktopAvailableHeight || 900;
        var availX = Screen.virtualX || 0;
        var availY = Screen.virtualY || 0;
        var step = (windowSpec && typeof windowSpec.cascadeIndex === "number") ? (windowSpec.cascadeIndex % 8) : 0;
        var centeredX = availX + Math.round((availW - ideWin.width) / 2);
        var centeredY = availY + Math.round((availH - ideWin.height) / 2);
        var targetX = centeredX + step * 28;
        var targetY = centeredY + step * 24;
        var maxX = availX + Math.max(0, availW - ideWin.width - 16);
        var maxY = availY + Math.max(0, availH - ideWin.height - 16);
        ideWin.x = Math.max(availX + 16, Math.min(maxX, targetX));
        ideWin.y = Math.max(availY + 16, Math.min(maxY, targetY));
    }

    Shortcut {
        sequences: ["Ctrl+Shift+N"]
        context: Qt.WindowShortcut
        onActivated: ideWin.openNewBlankWindow()
    }
    Shortcut {
        sequences: ["Ctrl+Shift+O"]
        context: Qt.WindowShortcut
        onActivated: ideWin.pickProjectForNewWindow()
    }
    Shortcut {
        sequences: ["Ctrl+`"]
        context: Qt.WindowShortcut
        onActivated: if (typeof openIdeWindowManager !== "undefined" && openIdeWindowManager) openIdeWindowManager.cycleWindow(ideWin.windowId, true)
    }

    Timer {
        id: toastHideTimer
        interval: 3500
        repeat: false
        onTriggered: ideWin.inlineToastText = ""
    }

    Component.onCompleted: {
        applyInitialCascadePosition();
        refreshShortcutState();
        if (typeof windowController !== "undefined" && windowController) {
            if (typeof windowController.rememberInitialGeometry === "function") {
                windowController.rememberInitialGeometry(ideWin);
            }
            if (typeof windowController.styleAuxiliaryWindow === "function") {
                windowController.styleAuxiliaryWindow(ideWin, themeManager.dark);
            }
        }
        ideWin.syncPlatformIdentity();
        if (!ideWin.missingAppMode && ideWin.rawTargetUrl.length > 0) {
            ideWin.setTargetUrl(ideWin.rawTargetUrl);
        }
        Qt.callLater(function() {
            if (typeof windowController !== "undefined" && windowController) {
                if (typeof windowController.rememberInitialGeometry === "function") {
                    windowController.rememberInitialGeometry(ideWin);
                }
                if (typeof windowController.styleAuxiliaryWindow === "function") {
                    windowController.styleAuxiliaryWindow(ideWin, themeManager.dark);
                }
            }
            ideWin.syncPlatformIdentity();
            ideWin.focusSelf();
        });
    }

    onVisibleChanged: {
        if (visible) {
            ideWin.syncPlatformIdentity();
        }
    }

    onActiveChanged: {
        if (typeof openIdeWindowManager !== "undefined" && openIdeWindowManager && ideWin.windowId) {
            openIdeWindowManager.notifyWindowState(ideWin.windowId, ideWin.active, ideWin.visibility === Window.Minimized);
        }
    }

    onVisibilityChanged: {
        if (typeof openIdeWindowManager !== "undefined" && openIdeWindowManager && ideWin.windowId) {
            openIdeWindowManager.notifyWindowState(ideWin.windowId, ideWin.active, ideWin.visibility === Window.Minimized);
        }
    }

    onClosing: function(close) {
        if (!ideWin.closedNotified) {
            ideWin.closedNotified = true;
            if (typeof windowController !== "undefined" && windowController && typeof windowController.clearAppWindowIdentity === "function") {
                windowController.clearAppWindowIdentity(ideWin);
            }
            if (typeof openIdeWindowManager !== "undefined" && openIdeWindowManager && ideWin.windowId) {
                openIdeWindowManager.notifyWindowClosed(ideWin.windowId);
            }
            ideWin.closedWindow(ideWin.windowId);
        }
    }

    Connections {
        target: themeManager
        function onThemeChanged() {
            if (typeof windowController !== "undefined" && windowController && typeof windowController.styleAuxiliaryWindow === "function") {
                windowController.styleAuxiliaryWindow(ideWin, themeManager.dark);
            }
            ideWin.syncHostStateToWeb();
        }
    }

    Connections {
        target: localeManager
        function onLanguageChanged() {
            ideWin.syncHostStateToWeb();
        }
    }

    Connections {
        target: typeof appRegistry !== "undefined" ? appRegistry : null
        function onAppsChanged() {
            ideWin.refreshShortcutState();
        }
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        // Slim OpenIDE Multi-Window Management Bar (double-click to toggle maximize / restore to initial size)
        Rectangle {
            id: ideTopBar
            Layout.fillWidth: true
            Layout.preferredHeight: 36
            color: themeManager.colors.chrome

            MouseArea {
                anchors.fill: parent
                acceptedButtons: Qt.LeftButton
                onDoubleClicked: function(mouse) {
                    if (typeof windowController !== "undefined" && windowController) {
                        windowController.toggleMaximize(ideWin);
                    }
                    mouse.accepted = true;
                }
            }

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 12
                anchors.rightMargin: 10
                spacing: 6

                Rectangle {
                    width: 20
                    height: 20
                    radius: 6
                    color: "#4658DF"
                    Label {
                        anchors.centerIn: parent
                        text: "O"
                        color: "#FFFFFF"
                        font.pixelSize: 11
                        font.bold: true
                    }
                }

                Label {
                    text: ideWin.title
                    color: themeManager.colors.text
                    font.pixelSize: 12
                    font.bold: true
                    elide: Text.ElideMiddle
                    Layout.maximumWidth: Math.max(160, ideTopBar.width * 0.36)
                }

                Item { Layout.fillWidth: true }

                // + New Window
                Rectangle {
                    id: newWinBtn
                    objectName: "openIdeWinNewButton"
                    visible: !ideWin.missingAppMode && typeof openIdeWindowManager !== "undefined" && openIdeWindowManager !== null
                    implicitWidth: newWinLbl.implicitWidth + 16
                    implicitHeight: 24
                    radius: 6
                    color: newWinMouse.pressed ? themeManager.colors.active : (newWinMouse.containsMouse ? themeManager.colors.hover : themeManager.colors.surfaceRaised)
                    border.width: 1
                    border.color: themeManager.colors.border
                    Label {
                        id: newWinLbl
                        anchors.centerIn: parent
                        text: "+ " + qsTr("新窗口")
                        color: themeManager.colors.text
                        font.pixelSize: 11
                    }
                    MouseArea {
                        id: newWinMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: ideWin.openNewBlankWindow()
                    }
                    ToolTip.visible: newWinMouse.containsMouse
                    ToolTip.text: qsTr("打开一个新的独立 OpenIDE 窗口（统一归属 OpenIDE 应用图标）")
                    ToolTip.delay: 350
                }

                // Open Project in New Window
                Rectangle {
                    id: openProjBtn
                    objectName: "openIdeWinOpenProjectButton"
                    visible: !ideWin.missingAppMode && typeof openIdeWindowManager !== "undefined" && openIdeWindowManager !== null
                    implicitWidth: openProjLbl.implicitWidth + 16
                    implicitHeight: 24
                    radius: 6
                    color: openProjMouse.pressed ? themeManager.colors.active : (openProjMouse.containsMouse ? themeManager.colors.hover : themeManager.colors.surfaceRaised)
                    border.width: 1
                    border.color: themeManager.colors.border
                    Label {
                        id: openProjLbl
                        anchors.centerIn: parent
                        text: qsTr("打开项目…")
                        color: themeManager.colors.text
                        font.pixelSize: 11
                    }
                    MouseArea {
                        id: openProjMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: ideWin.pickProjectForNewWindow()
                    }
                    ToolTip.visible: openProjMouse.containsMouse
                    ToolTip.text: qsTr("选择项目目录并在新的独立 OpenIDE 窗口中打开")
                    ToolTip.delay: 350
                }

                // Window Switcher
                Rectangle {
                    id: switcherBtn
                    objectName: "openIdeWinSwitcherButton"
                    visible: !ideWin.missingAppMode && typeof openIdeWindowManager !== "undefined" && openIdeWindowManager !== null
                    implicitWidth: switcherLbl.implicitWidth + 16
                    implicitHeight: 24
                    radius: 6
                    color: (ideWindowsPopup.visible || switcherMouse.containsMouse)
                        ? themeManager.colors.accentSurface
                        : themeManager.colors.surfaceRaised
                    border.width: 1
                    border.color: (ideWindowsPopup.visible || ideWin.openWindowCount > 1)
                        ? themeManager.colors.accentBorder
                        : themeManager.colors.border
                    Label {
                        id: switcherLbl
                        anchors.centerIn: parent
                        text: qsTr("窗口") + " (" + ideWin.openWindowCount + ")"
                        color: (ideWindowsPopup.visible || ideWin.openWindowCount > 1) ? themeManager.colors.accentText : themeManager.colors.text
                        font.pixelSize: 11
                        font.bold: ideWin.openWindowCount > 1
                    }
                    MouseArea {
                        id: switcherMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: {
                            if (ideWindowsPopup.visible) {
                                ideWindowsPopup.close();
                            } else {
                                ideShortcutPopup.close();
                                var pos = switcherBtn.mapToItem(ideTopBar, 0, switcherBtn.height + 6);
                                ideWindowsPopup.x = Math.max(12, Math.min(ideWin.width - ideWindowsPopup.width - 12, pos.x - ideWindowsPopup.width + switcherBtn.width));
                                ideWindowsPopup.y = ideTopBar.height + 4;
                                ideWindowsPopup.open();
                            }
                        }
                    }
                    ToolTip.visible: switcherMouse.containsMouse
                    ToolTip.text: qsTr("查看、切换或关闭所有 OpenIDE 窗口，或在新窗口打开项目")
                    ToolTip.delay: 350
                }

                // Import .idea
                Rectangle {
                    id: ideaBtn
                    objectName: "openIdeWinIdeaImportButton"
                    visible: !ideWin.missingAppMode
                    implicitWidth: ideaLbl.implicitWidth + 14
                    implicitHeight: 24
                    radius: 6
                    color: ideaMouse.pressed ? themeManager.colors.active : (ideaMouse.containsMouse ? themeManager.colors.hover : themeManager.colors.surfaceRaised)
                    border.width: 1
                    border.color: themeManager.colors.border
                    Label {
                        id: ideaLbl
                        anchors.centerIn: parent
                        text: qsTr("解析 .idea")
                        color: themeManager.colors.textSecondary
                        font.pixelSize: 11
                    }
                    MouseArea {
                        id: ideaMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: ideWin.pickAndImportIdeaProject()
                    }
                    ToolTip.visible: ideaMouse.containsMouse
                    ToolTip.text: qsTr("扫描项目目录中的 .idea 配置（部署、SSH、数据源、运行配置、排除目录等）并无损导入至 OpenIDE")
                    ToolTip.delay: 350
                }

                // Standalone Shortcut Management
                Rectangle {
                    id: shortcutBtn
                    objectName: "openIdeWinShortcutButton"
                    visible: ideWin.standaloneHostMode && !ideWin.missingAppMode
                    implicitWidth: shortcutLbl.implicitWidth + 14
                    implicitHeight: 24
                    radius: 6
                    color: (ideShortcutPopup.visible || shortcutMouse.containsMouse)
                        ? themeManager.colors.hover
                        : (ideWin.shortcutCreated ? themeManager.colors.accentSurface : themeManager.colors.surfaceRaised)
                    border.width: 1
                    border.color: ideWin.shortcutCreated ? themeManager.colors.accentBorder : themeManager.colors.border
                    Label {
                        id: shortcutLbl
                        anchors.centerIn: parent
                        text: ideWin.shortcutCreated ? qsTr("独立图标 ✓") : qsTr("独立图标")
                        color: ideWin.shortcutCreated ? themeManager.colors.accentText : themeManager.colors.textSecondary
                        font.pixelSize: 11
                    }
                    MouseArea {
                        id: shortcutMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: {
                            if (!ideWin.shortcutCreated) {
                                var res = appRegistry.createStandaloneShortcut(ideWin.appId, true);
                                ideWin.refreshShortcutState();
                                ideWin.showToast(res && res.ok ? qsTr("已为 OpenIDE 创建独立桌面与应用图标") : ((res && res.message) || qsTr("创建独立图标失败")));
                                return;
                            }
                            if (ideShortcutPopup.visible) {
                                ideShortcutPopup.close();
                            } else {
                                ideWindowsPopup.close();
                                var pos = shortcutBtn.mapToItem(ideTopBar, 0, shortcutBtn.height + 6);
                                ideShortcutPopup.x = Math.max(12, Math.min(ideWin.width - ideShortcutPopup.width - 12, pos.x - ideShortcutPopup.width + shortcutBtn.width));
                                ideShortcutPopup.y = ideTopBar.height + 4;
                                ideShortcutPopup.open();
                            }
                        }
                    }
                }

                // Open MIPO HUB Main App (independent app identity)
                Rectangle {
                    id: mainPlatformBtn
                    objectName: "openIdeWinMainPlatformButton"
                    visible: ideWin.standaloneHostMode
                    implicitWidth: mainPlatformLbl.implicitWidth + 16
                    implicitHeight: 24
                    radius: 6
                    color: mainPlatformMouse.pressed
                        ? Qt.darker(themeManager.colors.accentSolid, 1.12)
                        : (mainPlatformMouse.containsMouse ? themeManager.colors.accentHover : themeManager.colors.accentSolid)
                    Label {
                        id: mainPlatformLbl
                        anchors.centerIn: parent
                        text: "MIPO HUB"
                        color: themeManager.colors.accentOnSolid
                        font.pixelSize: 11
                        font.bold: true
                    }
                    MouseArea {
                        id: mainPlatformMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: {
                            if (typeof appRegistry !== "undefined" && appRegistry) {
                                var res = appRegistry.launchMainPlatform(true);
                                if (!res || res.ok !== true) {
                                    ideWin.showToast((res && res.message) ? String(res.message) : qsTr("无法打开 MIPO HUB 主应用"));
                                }
                            }
                        }
                    }
                    ToolTip.visible: mainPlatformMouse.containsMouse
                    ToolTip.text: qsTr("打开或切换至 MIPO HUB 主应用")
                    ToolTip.delay: 350
                }
            }

            Rectangle {
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.bottom: parent.bottom
                height: 1
                color: themeManager.colors.border
            }
        }

        // Main WebView & Status Stage
        Item {
            id: webContainer
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true

            // Loading state while openide-server boots
            Rectangle {
                id: loadingOverlay
                anchors.fill: parent
                z: 5
                visible: !ideWin.missingAppMode && ideWin.serverError.length === 0 && ideWin.rawTargetUrl.length === 0
                color: themeManager.colors.canvas

                ColumnLayout {
                    anchors.centerIn: parent
                    spacing: 10
                    BusyIndicator {
                        Layout.alignment: Qt.AlignHCenter
                        running: loadingOverlay.visible
                    }
                    Label {
                        Layout.alignment: Qt.AlignHCenter
                        text: qsTr("正在启动 OpenIDE…")
                        color: themeManager.colors.text
                        font.pixelSize: 14
                        font.bold: true
                    }
                }
            }

            // Server error state
            Rectangle {
                anchors.fill: parent
                z: 6
                visible: !ideWin.missingAppMode && ideWin.serverError.length > 0
                color: themeManager.colors.canvas

                ColumnLayout {
                    anchors.centerIn: parent
                    width: Math.min(parent.width - 48, 460)
                    spacing: 12
                    Label {
                        Layout.alignment: Qt.AlignHCenter
                        text: qsTr("OpenIDE 启动失败")
                        color: themeManager.colors.danger
                        font.pixelSize: 16
                        font.bold: true
                    }
                    Label {
                        Layout.fillWidth: true
                        horizontalAlignment: Text.AlignHCenter
                        wrapMode: Text.WordWrap
                        text: ideWin.serverError
                        color: themeManager.colors.muted
                        font.pixelSize: 12
                    }
                    Button {
                        Layout.alignment: Qt.AlignHCenter
                        text: qsTr("重试启动")
                        onClicked: ideWin.retryServerRequested()
                    }
                }
            }

            // Missing installation state
            Rectangle {
                anchors.fill: parent
                z: 7
                visible: ideWin.missingAppMode
                color: themeManager.colors.canvas

                ColumnLayout {
                    anchors.centerIn: parent
                    width: Math.min(parent.width - 48, 480)
                    spacing: 12
                    Label {
                        Layout.alignment: Qt.AlignHCenter
                        text: qsTr("未找到已安装的 OpenIDE")
                        color: themeManager.colors.text
                        font.pixelSize: 16
                        font.bold: true
                    }
                    Label {
                        Layout.fillWidth: true
                        horizontalAlignment: Text.AlignHCenter
                        wrapMode: Text.WordWrap
                        text: qsTr("该应用当前未在本机 MIPO HUB 应用目录中安装或已被卸载。请打开 MIPO HUB 主应用，在「应用市场」安装后再启动。")
                        color: themeManager.colors.muted
                        font.pixelSize: 12
                    }
                    Button {
                        Layout.alignment: Qt.AlignHCenter
                        text: qsTr("打开 MIPO 主应用")
                        onClicked: if (typeof appRegistry !== "undefined" && appRegistry) appRegistry.launchMainPlatform(true)
                    }
                }
            }

            // WebView unavailable fallback
            ColumnLayout {
                visible: !ideWin.missingAppMode && ideWin.serverError.length === 0 && ideWin.rawTargetUrl.length > 0 && !ideWin.webViewSupported
                anchors.centerIn: parent
                width: Math.min(parent.width - 48, 460)
                spacing: 12

                Label {
                    Layout.alignment: Qt.AlignHCenter
                    text: ideWin.title
                    color: themeManager.colors.text
                    font.pixelSize: 16
                    font.bold: true
                }
                Label {
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.WordWrap
                    text: ideWin.rawTargetUrl
                    color: themeManager.colors.muted
                    font.pixelSize: 12
                }
                Button {
                    Layout.alignment: Qt.AlignHCenter
                    text: qsTr("在系统浏览器中打开")
                    onClicked: if (ideWin.rawTargetUrl) Qt.openUrlExternally(ideWin.rawTargetUrl)
                }
            }

            // Inline Toast Notification
            Rectangle {
                visible: ideWin.inlineToastText.length > 0
                z: 30
                anchors.horizontalCenter: parent.horizontalCenter
                anchors.bottom: parent.bottom
                anchors.bottomMargin: 18
                width: Math.min(parent.width - 40, toastLabel.implicitWidth + 28)
                height: toastLabel.implicitHeight + 16
                radius: 8
                color: themeManager.colors.surfaceElevated
                border.width: 1
                border.color: themeManager.colors.accentBorder

                Label {
                    id: toastLabel
                    anchors.centerIn: parent
                    width: Math.min(ideWin.width - 68, implicitWidth)
                    text: ideWin.inlineToastText
                    color: themeManager.colors.text
                    font.pixelSize: 12
                    elide: Text.ElideRight
                }
            }
        }
    }

    // Multi-Window Switcher Popup
    Popup {
        id: ideWindowsPopup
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
                Label {
                    text: ideWin.openWindowCount + qsTr(" 个窗口")
                    color: themeManager.colors.muted
                    font.pixelSize: 11
                }
            }
            RowLayout {
                Layout.fillWidth: true
                spacing: 6
                Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: 28
                    radius: 7
                    color: popOpenProjMouse.containsMouse ? themeManager.colors.accentHover : themeManager.colors.accentSolid
                    Label {
                        anchors.centerIn: parent
                        text: qsTr("在新窗口打开项目…")
                        color: themeManager.colors.accentOnSolid
                        font.pixelSize: 11
                        font.bold: true
                    }
                    MouseArea {
                        id: popOpenProjMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: {
                            ideWindowsPopup.close();
                            ideWin.pickProjectForNewWindow();
                        }
                    }
                }
                Rectangle {
                    implicitWidth: popBlankLbl.implicitWidth + 18
                    implicitHeight: 28
                    radius: 7
                    color: popBlankMouse.containsMouse ? themeManager.colors.hover : themeManager.colors.surfaceRaised
                    border.width: 1
                    border.color: themeManager.colors.border
                    Label {
                        id: popBlankLbl
                        anchors.centerIn: parent
                        text: qsTr("空窗口")
                        color: themeManager.colors.text
                        font.pixelSize: 11
                    }
                    MouseArea {
                        id: popBlankMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: {
                            ideWindowsPopup.close();
                            ideWin.openNewBlankWindow();
                        }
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
                            required property var modelData
                            readonly property bool isCurrentWindow: String(modelData.windowId || "") === ideWin.windowId
                            Layout.fillWidth: true
                            implicitHeight: 46
                            radius: 8
                            color: rowHover.containsMouse ? themeManager.colors.hover : themeManager.colors.surface
                            border.color: isCurrentWindow ? themeManager.colors.accent : themeManager.colors.border
                            border.width: 1

                            MouseArea {
                                id: rowHover
                                anchors.fill: parent
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                onClicked: {
                                    ideWindowsPopup.close();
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
                                        : (isCurrentWindow ? themeManager.colors.success : themeManager.colors.accent)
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
                                        Label {
                                            visible: isCurrentWindow
                                            text: qsTr("当前")
                                            color: themeManager.colors.success
                                            font.pixelSize: 10
                                            font.bold: true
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
                                Rectangle {
                                    visible: !modelData.isEmbedded
                                    width: 22
                                    height: 22
                                    radius: 5
                                    color: closeItemMouse.containsMouse ? themeManager.colors.dangerSurface : "transparent"
                                    Label {
                                        anchors.centerIn: parent
                                        text: "×"
                                        color: closeItemMouse.containsMouse ? themeManager.colors.danger : themeManager.colors.muted
                                        font.pixelSize: 14
                                    }
                                    MouseArea {
                                        id: closeItemMouse
                                        anchors.fill: parent
                                        hoverEnabled: true
                                        cursorShape: Qt.PointingHandCursor
                                        onClicked: {
                                            ideWindowsPopup.close();
                                            if (typeof openIdeWindowManager !== "undefined" && openIdeWindowManager) {
                                                openIdeWindowManager.requestWindowAction(String(modelData.windowId || ""), "close");
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // Standalone Shortcut Popup
    Popup {
        id: ideShortcutPopup
        width: 210
        padding: 8
        modal: false
        focus: true
        popupType: Qt.platform.os === "osx" ? Popup.Window : Popup.Item
        closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
        background: Rectangle {
            radius: 10
            color: themeManager.colors.surfaceElevated
            border.color: themeManager.colors.borderStrong
            border.width: 1
        }
        contentItem: ColumnLayout {
            spacing: 4
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: 30
                radius: 6
                color: revealMouse.containsMouse ? themeManager.colors.hover : "transparent"
                Label {
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.left: parent.left
                    anchors.leftMargin: 10
                    text: qsTr("在文件管理器中显示图标")
                    color: themeManager.colors.text
                    font.pixelSize: 12
                }
                MouseArea {
                    id: revealMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: {
                        ideShortcutPopup.close();
                        appRegistry.revealStandaloneShortcut(ideWin.appId);
                    }
                }
            }
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: 30
                radius: 6
                color: removeMouse.containsMouse ? themeManager.colors.dangerSurface : "transparent"
                Label {
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.left: parent.left
                    anchors.leftMargin: 10
                    text: qsTr("移除独立图标")
                    color: themeManager.colors.danger
                    font.pixelSize: 12
                }
                MouseArea {
                    id: removeMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: {
                        ideShortcutPopup.close();
                        var res = appRegistry.removeStandaloneShortcut(ideWin.appId);
                        ideWin.refreshShortcutState();
                        ideWin.showToast(res && res.ok ? qsTr("已移除 OpenIDE 独立图标") : ((res && res.message) || qsTr("移除独立图标失败")));
                    }
                }
            }
        }
    }
}
