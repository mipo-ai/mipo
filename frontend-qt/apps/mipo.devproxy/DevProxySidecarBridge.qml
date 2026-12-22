import QtQuick 6.8

QtObject {
    id: bridge
    property string appId: "mipo.devproxy"
    property string expectedBuildTag: "2.2.4"
    property bool _sidecarVerified: false
    property var _pendingDetect: ({})
    property var _pendingAppScan: ({})
    property var _pendingBridgeStatus: ({})

    signal proxyBridgeStateChanged()
    signal proxyBridgeStatusLoaded(var status)
    signal localProxyStatusDetected(string requestId, var status)
    signal localSystemAppsScanned(string requestId, var apps, bool ok, string errMsg)

    function ensureFreshSidecar() {
        if (typeof sidecarManager === "undefined" || !sidecarManager) return;
        if (_sidecarVerified && typeof sidecarManager.isRunning === "function" && sidecarManager.isRunning(appId)) {
            return;
        }
        if (typeof sidecarManager.isRunning === "function" && sidecarManager.isRunning(appId)) {
            var probe = sidecarManager.call(appId, "getRuntimeInfo", {}, 2500);
            var tag = (probe && probe.ok && probe.result && probe.result.buildTag) ? String(probe.result.buildTag) : "";
            if (tag === expectedBuildTag) {
                _sidecarVerified = true;
                return;
            }
            if (typeof sidecarManager.stop === "function") {
                sidecarManager.stop(appId);
            }
        }
        var post = sidecarManager.call(appId, "getRuntimeInfo", {}, 3500);
        if (post && post.ok && post.result && String(post.result.buildTag || "") === expectedBuildTag) {
            _sidecarVerified = true;
        }
    }

    function clearPendingCallbacks() {
        _pendingDetect = ({});
        _pendingAppScan = ({});
        _pendingBridgeStatus = ({});
    }

    function _call(method, params, timeoutMs) {
        if (typeof sidecarManager === "undefined" || !sidecarManager) {
            return { ok: false, errorCode: "SIDECAR_UNAVAILABLE", message: "SidecarManager unavailable" };
        }
        if (method !== "getRuntimeInfo") {
            ensureFreshSidecar();
        }
        var reply = sidecarManager.call(appId, method, params || {}, timeoutMs || 15000);
        if (reply && reply.ok && reply.result !== undefined) {
            return reply.result;
        }
        return reply || { ok: false, errorCode: "SIDECAR_ERROR", message: "Sidecar call failed" };
    }

    function detectLocalProxyStatus(customHost, customPort) {
        return _call("detectLocalProxyStatus", {
            customHost: String(customHost || "127.0.0.1"),
            customPort: Number(customPort || 0)
        }, 12000);
    }

    function detectLocalProxyStatusAsync(customHost, customPort, requestId) {
        if (typeof sidecarManager === "undefined" || !sidecarManager) {
            bridge.localProxyStatusDetected(requestId, { ok: false, online: false, openPorts: [] });
            return;
        }
        ensureFreshSidecar();
        var scReqId = sidecarManager.callAsync(appId, "detectLocalProxyStatus", {
            customHost: String(customHost || "127.0.0.1"),
            customPort: Number(customPort || 0)
        });
        var next = Object.assign({}, _pendingDetect);
        next[scReqId] = String(requestId || scReqId);
        _pendingDetect = next;
    }

    function _toArray(v) {
        if (!v || typeof v !== "object" || typeof v.length !== "number") return [];
        if (Array.isArray(v)) return v;
        var out = [];
        for (var i = 0; i < v.length; i++) out.push(v[i]);
        return out;
    }

    function scanLocalSystemApps() {
        var res = _call("scanLocalSystemApps", {}, 15000);
        return _toArray(res);
    }

    function scanLocalSystemAppsAsync(requestId) {
        if (typeof sidecarManager === "undefined" || !sidecarManager) {
            bridge.localSystemAppsScanned(String(requestId || ""), [], false, "SidecarManager unavailable");
            return;
        }
        ensureFreshSidecar();
        var scReqId = sidecarManager.callAsync(appId, "scanLocalSystemApps", {});
        var next = Object.assign({}, _pendingAppScan);
        next[scReqId] = String(requestId || scReqId);
        _pendingAppScan = next;
    }

    function launchAppWithProxy(options) { return _call("launchAppWithProxy", { options: options || {} }, 15000); }
    function launchAppsBatchWithProxy(appsList, proxyConfig) {
        return _call("launchAppsBatchWithProxy", { appsList: appsList || [], proxyConfig: proxyConfig || {} }, 25000);
    }
    function exportProxyLauncherScript(options) {
        return _call("exportProxyLauncherScript", { options: options || {} }, 10000);
    }

    readonly property QtObject proxyBridge: QtObject {
        function status() { return bridge._call("proxyBridge.status", {}, 8000); }
        function statusAsync() {
            if (typeof sidecarManager === "undefined" || !sidecarManager || typeof sidecarManager.callAsync !== "function") {
                bridge.proxyBridgeStatusLoaded(status() || ({}));
                return;
            }
            var scReqId = sidecarManager.callAsync(bridge.appId, "proxyBridge.status", {});
            if (!scReqId) {
                bridge.proxyBridgeStatusLoaded({});
                return;
            }
            var next = Object.assign({}, bridge._pendingBridgeStatus);
            next[scReqId] = true;
            bridge._pendingBridgeStatus = next;
        }
        function saveProfile(options) { return bridge._call("proxyBridge.saveProfile", { options: options || {} }, 10000); }
        function start() { return bridge._call("proxyBridge.start", {}, 10000); }
        function stop() { return bridge._call("proxyBridge.stop", {}, 10000); }
        function setAutoStart(enabled) { return bridge._call("proxyBridge.setAutoStart", { enabled: Boolean(enabled) }, 10000); }
        function openApplication() { return bridge._call("proxyBridge.openApplication", {}, 10000); }
    }

    readonly property Connections _sidecarConn: Connections {
        target: (typeof sidecarManager !== "undefined" && sidecarManager) ? sidecarManager : null
        ignoreUnknownSignals: true
        function onReply(reqId, evAppId, method, ok, result, errCode, errMsg) {
            if (evAppId !== bridge.appId) return;
            if (bridge._pendingDetect && bridge._pendingDetect[reqId]) {
                var clientReqId = bridge._pendingDetect[reqId];
                var next = Object.assign({}, bridge._pendingDetect);
                delete next[reqId];
                bridge._pendingDetect = next;
                bridge.localProxyStatusDetected(clientReqId, ok ? (result || {}) : { ok: false, online: false, openPorts: [], message: errMsg || "" });
            } else if (bridge._pendingAppScan && bridge._pendingAppScan[reqId]) {
                var scanReqId = bridge._pendingAppScan[reqId];
                var nextScan = Object.assign({}, bridge._pendingAppScan);
                delete nextScan[reqId];
                bridge._pendingAppScan = nextScan;
                bridge.localSystemAppsScanned(scanReqId, ok ? bridge._toArray(result) : [], Boolean(ok), String(errMsg || ""));
            } else if (bridge._pendingBridgeStatus && bridge._pendingBridgeStatus[reqId]) {
                var nextBr = Object.assign({}, bridge._pendingBridgeStatus);
                delete nextBr[reqId];
                bridge._pendingBridgeStatus = nextBr;
                bridge.proxyBridgeStatusLoaded(ok ? (result || ({})) : ({}));
            }
        }
        function onEventReceived(evAppId, evName, payload) {
            if (evAppId !== bridge.appId) return;
            if (evName === "proxyBridgeStateChanged") {
                bridge.proxyBridgeStateChanged();
            }
        }
    }
}
