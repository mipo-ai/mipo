import QtQuick 6.8

QtObject {
    id: bridge
    property string appId: "mipo.openstore"
    property var _pendingCallbacks: ({})

    signal taskProgress(var payload)

    function _call(method, params, timeoutMs) {
        if (typeof sidecarManager === "undefined" || !sidecarManager) {
            return { ok: false, code: "SIDECAR_UNAVAILABLE", message: qsTr("开源商店后台服务未就绪") };
        }
        var reply = sidecarManager.call(appId, method, params || {}, timeoutMs || 25000);
        if (reply && reply.ok && reply.result !== undefined) {
            return reply.result;
        }
        return reply || { ok: false, code: "SIDECAR_ERROR", message: qsTr("后台服务调用失败") };
    }

    function _callAsync(method, params, callback) {
        if (typeof sidecarManager === "undefined" || !sidecarManager || typeof sidecarManager.callAsync !== "function") {
            var syncRes = _call(method, params || {}, 25000);
            if (typeof callback === "function") callback(syncRes);
            return "";
        }
        var reqId = String(sidecarManager.callAsync(appId, method, params || {}) || "");
        if (!reqId) {
            if (typeof callback === "function") callback({ ok: false, message: qsTr("后台服务调用失败") });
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
    function searchAppsAsync(query, category, platform, live, forge, cb) {
        return _callAsync("searchApps", { query: query || "", category: category || "all", platform: platform || "", live: !!live, forge: forge || "all" }, cb);
    }
    function parseRepoInput(input) {
        return _call("parseRepoInput", { input: input || "" }, 8000);
    }
    function fetchReleasesAsync(repoSlug, forge, forgeBaseUrl, platform, forceRefresh, cb) {
        return _callAsync("fetchReleases", {
            repoSlug: repoSlug,
            forge: forge || "",
            forgeBaseUrl: forgeBaseUrl || "",
            platform: platform || "",
            forceRefresh: Boolean(forceRefresh)
        }, cb);
    }
    function installAssetAsync(spec, cb) { return _callAsync("installAsset", spec || {}, cb); }
    function trackRepo(spec) { return _call("trackRepo", spec || {}, 10000); }
    function untrackRepo(id) { return _call("untrackRepo", { id: id }, 10000); }
    function checkUpdatesAsync(forceRefresh, cb) {
        return _callAsync("checkUpdates", { forceRefresh: forceRefresh !== false }, cb);
    }
    function updateAllInstalledAsync(cb) {
        return _callAsync("updateAllInstalled", {}, cb);
    }
    function importTrackedApps(jsonText) { return _call("importTrackedApps", { json: jsonText }, 10000); }
    function exportTrackedApps(destPath) { return _call("exportTrackedApps", { destPath: destPath || "" }, 10000); }
    function addForge(spec) { return _call("addForge", spec || {}, 10000); }
    function updateForge(spec) { return _call("updateForge", spec || {}, 10000); }
    function removeForge(id) { return _call("removeForge", { id: id || "" }, 10000); }
    function setForgeToken(id, apiToken) { return _call("setForgeToken", { id: id || "", apiToken: apiToken || "" }, 10000); }
    function saveSettings(cfg) { return _call("saveSettings", cfg || {}, 10000); }
    function openDownloadsDir() { return _call("openDownloadsDir", {}, 8000); }
    function launchInstalled(path) { return _call("launchInstalledApp", { path: path }, 8000); }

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
            else cb({ ok: false, code: String(errCode || "SIDECAR_ERROR"), message: String(errMsg || qsTr("后台服务调用失败")) });
        }
        function onEventReceived(evAppId, evName, payload) {
            if (evAppId === bridge.appId && evName === "task.progress") {
                bridge.taskProgress(payload || {});
            }
        }
    }
}
