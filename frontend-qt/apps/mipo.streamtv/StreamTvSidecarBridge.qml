import QtQuick 6.8

QtObject {
    id: bridge
    property string appId: "mipo.streamtv"
    property var _pendingCallbacks: ({})

    signal lanPushReceived(var payload)

    function _call(method, params, timeoutMs) {
        if (typeof sidecarManager === "undefined" || !sidecarManager) {
            return { ok: false, code: "SIDECAR_UNAVAILABLE", message: qsTr("影院后台服务未就绪") };
        }
        var reply = sidecarManager.call(appId, method, params || {}, timeoutMs || 25000);
        if (reply && reply.ok && reply.result !== undefined) {
            return reply.result;
        }
        return reply || { ok: false, code: "SIDECAR_ERROR", message: qsTr("影院服务调用失败") };
    }

    function _callAsync(method, params, callback) {
        if (typeof sidecarManager === "undefined" || !sidecarManager || typeof sidecarManager.callAsync !== "function") {
            var syncRes = _call(method, params || {}, 25000);
            if (typeof callback === "function") callback(syncRes);
            return "";
        }
        var reqId = String(sidecarManager.callAsync(appId, method, params || {}) || "");
        if (!reqId) {
            if (typeof callback === "function") callback({ ok: false, message: qsTr("影院服务调用失败") });
            return "";
        }
        if (typeof callback === "function") {
            var next = Object.assign({}, _pendingCallbacks);
            next[reqId] = callback;
            _pendingCallbacks = next;
        }
        return reqId;
    }

    function clearPendingCallbacks() { _pendingCallbacks = ({}); }

    function getStateAsync(cb) { return _callAsync("getState", {}, cb); }
    function addSourceAsync(spec, cb) { return _callAsync("addSource", spec || {}, cb); }
    function removeSource(sourceId) { return _call("removeSource", { sourceId: sourceId }, 10000); }
    function refreshSourceAsync(sourceId, cb) { return _callAsync("refreshSource", { sourceId: sourceId }, cb); }
    function loadTvboxRouteAsync(routeUrl, name, cb) {
        return _callAsync("loadTvboxRoute", { routeUrl: routeUrl || "", name: name || "" }, cb);
    }
    function queryVodSiteAsync(apiUrl, keyword, page, cb) {
        return _callAsync("queryVodSite", { apiUrl: apiUrl || "", keyword: keyword || "", page: Number(page || 1) }, cb);
    }
    function openLocalVideoFileAsync(filePath, cb) {
        return _callAsync("openLocalVideoFile", { filePath: filePath || "" }, cb);
    }
    function playItemAsync(spec, cb) { return _callAsync("playItem", spec || {}, cb); }
    function setPlayerProxyMode(enabled) {
        return _call("setPlayerProxyMode", { enabled: Boolean(enabled) }, 8000);
    }
    function openExternalPlayer(streamUrl) { return _call("openExternalPlayer", { streamUrl: streamUrl }, 8000); }
    function toggleFavorite(itemId) { return _call("toggleFavorite", { itemId: itemId }, 8000); }
    function clearHistory() { return _call("clearHistory", {}, 8000); }
    function loadDanmuFile(filePath) {
        return _call("loadDanmu", { filePath: filePath || "" }, 12000);
    }
    function sendDanmu(text, color, timeSec) {
        return _call("sendDanmu", { text: text, color: color || "#FFFFFF", timeSec: Number(timeSec || 0) }, 8000);
    }
    function saveDanmuSettings(settings) {
        return _call("saveDanmuSettings", { settings: settings || {} }, 8000);
    }
    function startLanPush(port) { return _call("startLanPush", { port: Number(port || 0) }, 8000); }
    function stopLanPush() { return _call("stopLanPush", {}, 8000); }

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
            if (ok && result !== undefined) cb(result);
            else cb({ ok: false, code: String(errCode || "SIDECAR_ERROR"), message: String(errMsg || qsTr("影院服务调用失败")) });
        }
        function onEventReceived(evAppId, evName, payload) {
            if (evAppId === bridge.appId && (evName === "lan.push" || evName === "streamtv.lan_push")) {
                bridge.lanPushReceived(payload || {});
            }
        }
    }
}
