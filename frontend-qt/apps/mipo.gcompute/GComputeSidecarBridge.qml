import QtQuick 6.8

QtObject {
    id: bridge
    property string appId: "mipo.gcompute"
    readonly property string expectedSidecarVersion: "2.1.15"
    property string runningSidecarVersion: ""
    property int _sidecarSyncAttempts: 0
    property bool _unloading: false
    property var _pendingCallbacks: ({})

    property bool running: false
    property string activeTaskId: ""
    property string activeTaskKind: ""
    property string activeTaskTitle: ""
    property var taskProgress: null
    property string consoleLog: ""
    property var sessions: []
    property var outputs: []

    signal stateChanged()
    signal logChanged()
    signal taskProgressUpdated(var progress)
    signal taskOutput(string taskId, string chunk, bool isError)
    signal taskFinished(string taskId, var result)
    signal llmReplyReady(var result)
    signal mediaJobFinished(var result)
    signal mediaPreviewReady(var result)
    signal mediaDownloadFinished(var result)
    signal remoteFilesListed(var result)
    signal gatewayChanged()

    function _call(method, params, timeoutMs) {
        if (typeof sidecarManager === "undefined" || !sidecarManager) {
            return { ok: false, errorCode: "SIDECAR_UNAVAILABLE", error: "SidecarManager unavailable" };
        }
        var reply = sidecarManager.call(appId, method, params || {}, timeoutMs || 15000);
        if (reply && reply.ok && reply.result !== undefined) {
            return reply.result;
        }
        return reply || { ok: false, errorCode: "SIDECAR_ERROR", error: "Sidecar call failed" };
    }

    function _callAsync(method, params, callback) {
        if (typeof sidecarManager === "undefined" || !sidecarManager || typeof sidecarManager.callAsync !== "function") {
            var syncRes = _call(method, params || {}, 15000);
            if (typeof callback === "function") callback(syncRes);
            return "";
        }
        var reqId = String(sidecarManager.callAsync(appId, method, params || {}) || "");
        if (!reqId) {
            if (typeof callback === "function") {
                callback({ ok: false, errorCode: "SIDECAR_ERROR", error: "Sidecar async call failed" });
            }
            return "";
        }
        if (typeof callback === "function") {
            var next = Object.assign({}, _pendingCallbacks);
            next[reqId] = callback;
            _pendingCallbacks = next;
        }
        return reqId;
    }

    function clearPendingCallbacks() {
        _pendingCallbacks = ({});
    }

    function _toArray(v) {
        if (!v || typeof v !== "object" || typeof v.length !== "number") return [];
        if (Array.isArray(v)) return v;
        var out = [];
        for (var i = 0; i < v.length; i++) out.push(v[i]);
        return out;
    }

    function _maybeSyncSidecar(st) {
        if (!st || st.errorCode) return st;
        var ver = String(st.sidecarVersion || "");
        runningSidecarVersion = ver;
        if (ver === expectedSidecarVersion) return st;
        if (Boolean(st.running)) return st; // Defer restart until active task finishes
        if (_sidecarSyncAttempts >= 2) return st;
        if (typeof sidecarManager === "undefined" || !sidecarManager || typeof sidecarManager.stop !== "function") return st;
        _sidecarSyncAttempts = _sidecarSyncAttempts + 1;
        sidecarManager.stop(appId);
        if (typeof sidecarManager.ensureStarted === "function") {
            sidecarManager.ensureStarted(appId);
        }
        var refreshed = _call("getState", {}, 10000);
        if (refreshed && !refreshed.errorCode) {
            runningSidecarVersion = String(refreshed.sidecarVersion || "");
            return refreshed;
        }
        return st;
    }

    function _applyHydratedState(st) {
        if (bridge._unloading || !st || st.errorCode) return;
        running = Boolean(st.running);
        activeTaskId = String(st.activeTaskId || "");
        activeTaskKind = String(st.activeTaskKind || "");
        activeTaskTitle = String(st.activeTaskTitle || "");
        taskProgress = (st.taskProgress && typeof st.taskProgress === "object") ? st.taskProgress : null;
        consoleLog = String(st.consoleLog || "");
        sessions = _toArray(st.sessions);
        outputs = _toArray(st.outputs);
        bridge.stateChanged();
        bridge.sessionsChanged();
        bridge.outputsChanged();
    }

    function hydrate() {
        if (bridge._unloading) return;
        _callAsync("getState", {}, function(st) {
            if (bridge._unloading || !st || st.errorCode) return;
            var ver = String(st.sidecarVersion || "");
            runningSidecarVersion = ver;
            if (ver && ver !== expectedSidecarVersion && !Boolean(st.running) && _sidecarSyncAttempts < 2
                && typeof sidecarManager !== "undefined" && sidecarManager && typeof sidecarManager.stop === "function") {
                _sidecarSyncAttempts = _sidecarSyncAttempts + 1;
                sidecarManager.stop(appId);
                if (typeof sidecarManager.ensureStarted === "function") sidecarManager.ensureStarted(appId);
                _callAsync("getState", {}, function(refreshed) {
                    if (bridge._unloading) return;
                    if (refreshed && !refreshed.errorCode) {
                        runningSidecarVersion = String(refreshed.sidecarVersion || "");
                        _applyHydratedState(refreshed);
                    } else {
                        _applyHydratedState(st);
                    }
                });
                return;
            }
            _applyHydratedState(st);
        });
    }

    function environment() { return _call("environment", {}, 10000); }
    function environmentAsync(callback) { return _callAsync("environment", {}, callback); }
    function setProxyConfig(enabled, host, port) {
        return _call("setProxyConfig", { enabled: Boolean(enabled), host: String(host || "127.0.0.1"), port: Number(port || 7897) }, 8000);
    }
    function setAuthMode(mode) { return _call("setAuthMode", { mode: String(mode || "oauth2") }, 8000); }
    function setDefaultOutputDir(dirPath) { return _call("setDefaultOutputDir", { dirPath: String(dirPath || "") }, 8000); }
    function clearConsoleLog() {
        consoleLog = "";
        _call("clearConsoleLog", {}, 5000);
        bridge.logChanged();
    }
    function cancelActiveTask() { return _call("cancelActiveTask", {}, 8000); }
    function sendTerminalInput(input, appendNewline) {
        return _call("sendTerminalInput", { input: String(input || ""), appendNewline: appendNewline !== false }, 8000);
    }
    function runTerminalCommand(command) { return _call("runTerminalCommand", { command: String(command || "") }, 10000); }
    function openExternalUrl(url) { return _call("openExternalUrl", { url: String(url || "") }, 8000); }

    function installCli() { return _call("installCli", {}, 10000); }
    function checkAccountAndUsage() { return _call("checkAccountAndUsage", {}, 10000); }
    function logoutAccount() { return _call("logoutAccount", {}, 10000); }

    function refreshSessions() { return _call("refreshSessions", {}, 10000); }
    function createSession(sessionName, accelKind, accelName, highMem) {
        return _call("createSession", {
            sessionName: String(sessionName || ""),
            accelKind: String(accelKind || ""),
            accelName: String(accelName || ""),
            highMem: Boolean(highMem)
        }, 10000);
    }
    function stopSession(sessionName) { return _call("stopSession", { sessionName: String(sessionName || "") }, 10000); }
    function restartKernel(sessionName) { return _call("restartKernel", { sessionName: String(sessionName || "") }, 10000); }
    function openSessionUrl(sessionName) { return _call("openSessionUrl", { sessionName: String(sessionName || "") }, 10000); }
    function inspectGpu(sessionName) { return _call("inspectGpu", { sessionName: String(sessionName || "") }, 10000); }

    function runColabLlmChat(request) { return _call("runColabLlmChat", { request: request || {} }, 10000); }
    function unloadColabModels(sessionName) { return _call("unloadColabModels", { sessionName: String(sessionName || "") }, 10000); }
    function runColabMediaJob(request) { return _call("runColabMediaJob", { request: request || {} }, 10000); }
    function runPythonCode(sessionName, code, hfToken) {
        return _call("runPythonCode", { sessionName: String(sessionName || ""), code: String(code || ""), hfToken: String(hfToken || "") }, 10000);
    }
    function runBootstrapScript(sessionName, code, hfToken, restartKernel) {
        return _call("runBootstrapScript", {
            sessionName: String(sessionName || ""),
            code: String(code || ""),
            hfToken: String(hfToken || ""),
            restartKernel: restartKernel !== false
        }, 10000);
    }
    function runLocalScriptFile(sessionName, filePath, hfToken) {
        return _call("runLocalScriptFile", { sessionName: String(sessionName || ""), filePath: String(filePath || ""), hfToken: String(hfToken || "") }, 10000);
    }
    function installRemotePackages(sessionName, packages, upgrade, restartKernel) {
        return _call("installRemotePackages", {
            sessionName: String(sessionName || ""),
            packages: _toArray(packages),
            upgrade: Boolean(upgrade),
            restartKernel: Boolean(restartKernel)
        }, 10000);
    }
    function upgradeTransformers(sessionName, fromGit, restartKernel) {
        return _call("upgradeTransformers", {
            sessionName: String(sessionName || ""),
            fromGit: fromGit !== false,
            restartKernel: restartKernel !== false
        }, 10000);
    }

    function listRemoteFiles(sessionName, remotePath) {
        return _call("listRemoteFiles", { sessionName: String(sessionName || ""), remotePath: String(remotePath || "content") }, 10000);
    }
    function uploadLocalFile(sessionName, localPath, remotePath) {
        return _call("uploadLocalFile", { sessionName: String(sessionName || ""), localPath: String(localPath || ""), remotePath: String(remotePath || "") }, 10000);
    }
    function downloadRemoteFile(sessionName, remotePath, localPath) {
        return _call("downloadRemoteFile", { sessionName: String(sessionName || ""), remotePath: String(remotePath || ""), localPath: String(localPath || "") }, 10000);
    }
    function deleteRemoteFile(sessionName, remotePath) {
        return _call("deleteRemoteFile", { sessionName: String(sessionName || ""), remotePath: String(remotePath || "") }, 10000);
    }
    function removeOutputRecord(outputId) { return _call("removeOutputRecord", { outputId: String(outputId || "") }, 8000); }
    function revealLocalPath(localPath) { return _call("revealLocalPath", { localPath: String(localPath || "") }, 8000); }

    function previewMediaOutput(outputId) { return _call("previewMediaOutput", { outputId: String(outputId || "") }, 12000); }
    function downloadMediaOutput(outputId, targetPath) {
        return _call("downloadMediaOutput", { outputId: String(outputId || ""), targetPath: String(targetPath || "") }, 12000);
    }

    function gatewayStatus() { return _call("gatewayStatus", {}, 8000); }
    function gatewayStatusAsync(callback) { return _callAsync("gatewayStatus", {}, callback); }
    function startApiGateway(config) { return _call("startApiGateway", { config: config || {} }, 10000); }
    function stopApiGateway() { return _call("stopApiGateway", {}, 10000); }
    function startPublicTunnel() { return _call("startPublicTunnel", {}, 10000); }
    function stopPublicTunnel() { return _call("stopPublicTunnel", {}, 10000); }
    function createApiKey(options) { return _call("createApiKey", { options: options || {} }, 8000); }
    function toggleApiKey(keyId, enabled) { return _call("toggleApiKey", { keyId: String(keyId || ""), enabled: Boolean(enabled) }, 8000); }
    function revokeApiKey(keyId) { return _call("revokeApiKey", { keyId: String(keyId || "") }, 8000); }
    function clearApiLogs() { _call("clearApiLogs", {}, 5000); }

    function detectLocalProxyStatus(customHost, customPort) {
        return _call("detectLocalProxyStatus", {
            customHost: String(customHost || "127.0.0.1"),
            customPort: Number(customPort || 0)
        }, 12000);
    }
    function detectLocalProxyStatusAsync(customHost, customPort, callback) {
        return _callAsync("detectLocalProxyStatus", {
            customHost: String(customHost || "127.0.0.1"),
            customPort: Number(customPort || 0)
        }, callback);
    }

    readonly property Connections _sidecarConn: Connections {
        target: (typeof sidecarManager !== "undefined" && sidecarManager) ? sidecarManager : null
        ignoreUnknownSignals: true
        function onReply(reqId, evAppId, method, ok, result, errCode, errMsg) {
            var key = String(reqId || "");
            if (!key || !bridge._pendingCallbacks || typeof bridge._pendingCallbacks[key] !== "function") return;
            var cb = bridge._pendingCallbacks[key];
            var next = Object.assign({}, bridge._pendingCallbacks);
            delete next[key];
            bridge._pendingCallbacks = next;
            if (ok && result !== undefined) {
                cb(result);
            } else {
                cb({ ok: false, errorCode: String(errCode || "SIDECAR_ERROR"), error: String(errMsg || "Sidecar call failed") });
            }
        }
        function onEventReceived(evAppId, evName, payload) {
            if (evAppId !== bridge.appId) return;
            var p = payload || {};
            if (evName === "stateChanged") {
                if (p.running !== undefined) {
                    bridge.running = Boolean(p.running);
                    if (!bridge.running) {
                        bridge.taskProgress = null;
                        bridge.taskProgressUpdated(null);
                    }
                }
                if (p.activeTaskId !== undefined) bridge.activeTaskId = String(p.activeTaskId || "");
                if (p.activeTaskKind !== undefined) bridge.activeTaskKind = String(p.activeTaskKind || "");
                if (p.activeTaskTitle !== undefined) bridge.activeTaskTitle = String(p.activeTaskTitle || "");
                bridge.stateChanged();
            } else if (evName === "taskProgress") {
                bridge.taskProgress = p;
                bridge.taskProgressUpdated(p);
            } else if (evName === "logChanged") {
                if (p.consoleLog !== undefined) bridge.consoleLog = String(p.consoleLog || "");
                bridge.logChanged();
            } else if (evName === "sessionsChanged") {
                if (p.sessions !== undefined) bridge.sessions = bridge._toArray(p.sessions);
                bridge.sessionsChanged();
            } else if (evName === "outputsChanged") {
                if (p.outputs !== undefined) bridge.outputs = bridge._toArray(p.outputs);
                bridge.outputsChanged();
            } else if (evName === "taskOutput") {
                bridge.taskOutput(String(p.taskId || ""), String(p.chunk || ""), Boolean(p.isError));
            } else if (evName === "taskFinished") {
                bridge.taskProgress = null;
                bridge.taskProgressUpdated(null);
                var finRes = p.result || {};
                if (finRes && finRes.sessions !== undefined) {
                    bridge.sessions = bridge._toArray(finRes.sessions);
                }
                bridge.taskFinished(String(p.taskId || ""), finRes);
                if (bridge.runningSidecarVersion !== bridge.expectedSidecarVersion && bridge._sidecarSyncAttempts < 2) {
                    Qt.callLater(function() { bridge.hydrate(); });
                }
            } else if (evName === "llmReplyReady") {
                bridge.llmReplyReady(p);
            } else if (evName === "mediaJobFinished") {
                bridge.mediaJobFinished(p);
            } else if (evName === "mediaPreviewReady") {
                bridge.mediaPreviewReady(p);
            } else if (evName === "mediaDownloadFinished") {
                bridge.mediaDownloadFinished(p);
            } else if (evName === "remoteFilesListed") {
                bridge.remoteFilesListed(p);
            } else if (evName === "gatewayChanged") {
                bridge.gatewayChanged();
            }
        }
    }

    Component.onCompleted: Qt.callLater(function() { if (!bridge._unloading) bridge.hydrate(); })
    Component.onDestruction: bridge._unloading = true
}
