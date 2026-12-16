import QtQuick 6.8

QtObject {
    id: bridge
    property string appId: "mipo.loadtest"

    signal progressChanged()
    signal finished(var summary)

    function _call(method, params, timeoutMs) {
        if (typeof sidecarManager === "undefined" || !sidecarManager) {
            return { ok: false, code: "SIDECAR_UNAVAILABLE", message: "SidecarManager unavailable" };
        }
        var reply = sidecarManager.call(appId, method, params || {}, timeoutMs || 15000);
        if (reply && reply.ok && reply.result !== undefined) {
            return reply.result;
        }
        return reply || { ok: false, code: "SIDECAR_ERROR", message: "Sidecar call failed" };
    }

    function start(config) { return _call("start", { config: config || {} }, 15000); }
    function stop() { return _call("stop", {}, 10000); }
    function reset() { return _call("reset", {}, 10000); }
    function status() { return _call("status", {}, 8000); }
    function exportReport(filePath) { return _call("exportReport", { filePath: String(filePath || "") }, 12000); }

    readonly property Connections _sidecarConn: Connections {
        target: (typeof sidecarManager !== "undefined" && sidecarManager) ? sidecarManager : null
        ignoreUnknownSignals: true
        function onEventReceived(evAppId, evName, payload) {
            if (evAppId !== bridge.appId) return;
            if (evName === "progressChanged") {
                bridge.progressChanged();
            } else if (evName === "finished") {
                bridge.finished(payload || {});
            }
        }
    }
}
