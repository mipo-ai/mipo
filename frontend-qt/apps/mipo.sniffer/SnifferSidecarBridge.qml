import QtQuick 6.8

QtObject {
    id: bridge
    property string appId: "mipo.sniffer"

    signal stateChanged()
    signal flowsChanged()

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

    function _toArray(v) {
        if (!v || typeof v !== "object" || typeof v.length !== "number") return [];
        if (Array.isArray(v)) return v;
        var out = [];
        for (var i = 0; i < v.length; i++) out.push(v[i]);
        return out;
    }

    function start(config) { return _call("start", { config: config || {} }, 10000); }
    function stop() { return _call("stop", {}, 10000); }
    function status() { return _call("status", {}, 8000); }
    function listFlows(filter, method, statusGroup) {
        var res = _call("listFlows", {
            filter: String(filter || ""),
            method: String(method || ""),
            statusGroup: String(statusGroup || "")
        }, 10000);
        return _toArray(res);
    }
    function flowDetail(id) { return _call("flowDetail", { id: Number(id || 0) }, 8000); }
    function clearFlows() { return _call("clearFlows", {}, 8000); }
    function replayFlow(id) { return _call("replayFlow", { id: Number(id || 0) }, 20000); }
    function exportHar(filePath) { return _call("exportHar", { filePath: String(filePath || "") }, 12000); }

    readonly property Connections _sidecarConn: Connections {
        target: (typeof sidecarManager !== "undefined" && sidecarManager) ? sidecarManager : null
        ignoreUnknownSignals: true
        function onEventReceived(evAppId, evName, payload) {
            if (evAppId !== bridge.appId) return;
            if (evName === "stateChanged") {
                bridge.stateChanged();
            } else if (evName === "flowsChanged") {
                bridge.flowsChanged();
            }
        }
    }
}
