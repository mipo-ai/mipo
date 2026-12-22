import QtQuick 6.8

/// Single-process multi-window host for standalone MIPO openIDE.
/// Runs under OpenIDE's own OS app identity & icon (separate from MIPO HUB main app)
/// and owns all peer native OpenIdeWindow top-level windows inside one process.
QtObject {
    id: host

    readonly property string appId: (typeof mipoStandaloneAppId === "string" && mipoStandaloneAppId.length > 0)
        ? mipoStandaloneAppId
        : "mipo.openide"
    property var windowInstances: ({})
    property string localServerUrl: ""
    property bool serverStarting: false
    property string serverError: ""
    property bool appMissing: false
    property bool shuttingDown: false
    property var openIdeAppMeta: null
    property var appIdentity: (typeof mipoOpenIdeIdentity !== "undefined" && mipoOpenIdeIdentity)
        ? mipoOpenIdeIdentity
        : ((typeof appRegistry !== "undefined" && appRegistry) ? appRegistry.appPlatformIdentity(host.appId) : ({}))

    property Component windowComponent: Component {
        OpenIdeWindow { appId: host.appId }
    }

    function refreshAppMeta() {
        if (typeof appRegistry === "undefined" || !appRegistry) {
            host.openIdeAppMeta = null;
            host.appMissing = true;
            return;
        }
        var meta = appRegistry.appById(host.appId);
        if (meta && meta.id) {
            host.openIdeAppMeta = meta;
            host.appMissing = false;
        } else {
            host.openIdeAppMeta = null;
            host.appMissing = true;
        }
    }

    function startOpenIdeServer() {
        host.refreshAppMeta();
        if (host.appMissing) {
            host.serverStarting = false;
            host.serverError = "";
            return;
        }
        host.serverError = "";
        var res = appRegistry.ensureLocalWebApp(host.appId);
        if (res && res.ok === true && res.ready === true && res.url) {
            host.serverStarting = false;
            host.localServerUrl = String(res.url);
            if (openIdeWindowManager) openIdeWindowManager.setServerBaseUrl(host.localServerUrl);
        } else if (res && res.ok === true) {
            host.serverStarting = true;
        } else {
            host.serverStarting = false;
            host.serverError = (res && res.message) ? String(res.message) : qsTr("本地应用运行引擎启动失败");
            host.syncServerStateToWindows();
        }
    }

    function syncServerStateToWindows() {
        var ids = Object.keys(host.windowInstances);
        for (var i = 0; i < ids.length; i++) {
            var win = host.windowInstances[ids[i]];
            if (!win) continue;
            win.serverStarting = host.serverStarting;
            win.serverError = host.serverError;
            win.missingAppMode = host.appMissing;
        }
    }

    function createNativeWindow(windowSpec) {
        if (!windowSpec || !windowSpec.windowId) return null;
        var wid = String(windowSpec.windowId);
        if (host.windowInstances[wid]) {
            host.windowInstances[wid].focusSelf();
            return host.windowInstances[wid];
        }
        var win = host.windowComponent.createObject(null, {
            windowSpec: windowSpec,
            standaloneHostMode: true,
            appIdentity: host.appIdentity,
            serverStarting: host.serverStarting,
            serverError: host.serverError,
            missingAppMode: host.appMissing
        });
        if (!win) return null;

        var nextMap = Object.assign({}, host.windowInstances);
        nextMap[wid] = win;
        host.windowInstances = nextMap;

        win.retryServerRequested.connect(function() {
            host.startOpenIdeServer();
        });
        win.closedWindow.connect(function(closedId) {
            var updated = Object.assign({}, host.windowInstances);
            var ref = updated[closedId];
            delete updated[closedId];
            host.windowInstances = updated;
            if (ref) ref.destroy();
            if (!host.shuttingDown && Object.keys(host.windowInstances).length === 0) {
                host.shuttingDown = true;
                if (typeof appRegistry !== "undefined" && appRegistry) {
                    appRegistry.stopLocalWebApp(host.appId);
                }
                Qt.quit();
            }
        });
        return win;
    }

    function openInitialWindow() {
        host.refreshAppMeta();
        if (host.appMissing) {
            host.createNativeWindow({
                windowId: "openide-missing",
                windowLabel: "openide-missing",
                title: "MIPO openIDE",
                project: "",
                projectName: "",
                url: "",
                cascadeIndex: 0
            });
            return;
        }
        host.startOpenIdeServer();
        var initProj = (typeof mipoInitialOpenIdeProject === "string") ? mipoInitialOpenIdeProject : "";
        var initFiles = (typeof mipoInitialOpenIdeFiles !== "undefined" && mipoInitialOpenIdeFiles)
            ? mipoInitialOpenIdeFiles
            : [];
        if (openIdeWindowManager) {
            openIdeWindowManager.openWindow({
                baseUrl: host.localServerUrl,
                project: initProj,
                files: initFiles,
                blank: initProj.length === 0 && initFiles.length === 0,
                allowPendingServer: true
            });
        }
    }

    function pickProjectAndOpenWindow() {
        if (typeof appRegistry === "undefined" || !appRegistry) return;
        var res = appRegistry.pickNativePath({
            directory: true,
            title: qsTr("选择要在新窗口打开的项目目录")
        });
        if (res && res.ok === true && !res.cancelled && res.path && openIdeWindowManager) {
            openIdeWindowManager.openWindow({
                baseUrl: host.localServerUrl,
                project: String(res.path),
                allowPendingServer: true
            });
        }
    }

    property Connections registryConn: Connections {
        target: typeof appRegistry !== "undefined" ? appRegistry : null
        function onLocalWebAppReady(evAppId, url) {
            if (String(evAppId || "") !== host.appId) return;
            host.serverStarting = false;
            host.serverError = "";
            host.localServerUrl = String(url || "");
            host.syncServerStateToWindows();
            if (openIdeWindowManager) openIdeWindowManager.setServerBaseUrl(host.localServerUrl);
        }
        function onLocalWebAppFailed(evAppId, message) {
            if (String(evAppId || "") !== host.appId) return;
            host.serverStarting = false;
            host.serverError = String(message || qsTr("本地应用运行引擎启动失败"));
            host.syncServerStateToWindows();
        }
    }

    property Connections windowMgrConn: Connections {
        target: typeof openIdeWindowManager !== "undefined" ? openIdeWindowManager : null
        function onOpenWindowRequested(windowSpec) {
            host.createNativeWindow(windowSpec);
        }
        function onWindowUrlReady(windowId, url) {
            var targetWin = host.windowInstances[String(windowId || "")];
            if (targetWin && url) {
                targetWin.setTargetUrl(String(url));
            }
        }
        function onFocusWindowRequested(windowId) {
            var targetWin = host.windowInstances[String(windowId || "")];
            if (targetWin) targetWin.focusSelf();
        }
        function onCloseWindowRequested(windowId) {
            var targetWin = host.windowInstances[String(windowId || "")];
            if (targetWin) targetWin.close();
        }
        function onWindowTitleUpdated(windowId, title) {
            var targetWin = host.windowInstances[String(windowId || "")];
            if (targetWin && title) {
                targetWin.title = String(title);
                targetWin.syncPlatformIdentity();
            }
        }
        function onWindowActionRequested(windowId, action) {
            var targetWin = host.windowInstances[String(windowId || "")];
            if (targetWin) targetWin.performWindowAction(action);
        }
        function onPickProjectForNewWindowRequested() {
            host.pickProjectAndOpenWindow();
        }
        function onBringAllWindowsToFrontRequested() {
            var ids = Object.keys(host.windowInstances);
            for (var i = 0; i < ids.length; i++) {
                var w = host.windowInstances[ids[i]];
                if (w) w.focusSelf();
            }
            if (typeof windowController !== "undefined" && windowController) {
                windowController.bringAllWindowsToFront();
            }
        }
    }

    Component.onCompleted: {
        Qt.callLater(function() {
            host.openInitialWindow();
        });
    }
}
