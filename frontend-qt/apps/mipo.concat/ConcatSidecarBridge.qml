import QtQuick 6.8

QtObject {
    id: bridge
    property string appId: "mipo.concat"

    signal exportProgressChanged()
    signal exportFinished(var result)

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

    function environment() { return _call("environment", {}, 8000); }
    function probeMedia(filePath) { return _call("probeMedia", { filePath: String(filePath || "") }, 15000); }
    function extractFrame(filePath, timeSec, maxWidth) {
        return _call("extractFrame", {
            filePath: String(filePath || ""),
            timeSec: Number(timeSec || 0),
            maxWidth: Number(maxWidth || 720)
        }, 12000);
    }
    function startExport(projectSpec) { return _call("startExport", { projectSpec: projectSpec || {} }, 15000); }
    function cancelExport() { return _call("cancelExport", {}, 8000); }
    function exportStatus() { return _call("exportStatus", {}, 8000); }
    function saveProject(filePath, project) {
        return _call("saveProject", { filePath: String(filePath || ""), project: project || {} }, 10000);
    }
    function loadProject(filePath) { return _call("loadProject", { filePath: String(filePath || "") }, 10000); }

    readonly property Connections _sidecarEvents: Connections {
        target: (typeof sidecarManager !== "undefined" && sidecarManager) ? sidecarManager : null
        ignoreUnknownSignals: true
        function onEventReceived(evAppId, evName, payload) {
            if (evAppId !== bridge.appId) return;
            if (evName === "exportProgressChanged") {
                bridge.exportProgressChanged();
            } else if (evName === "exportFinished") {
                bridge.exportFinished(payload || {});
            }
        }
    }
}
