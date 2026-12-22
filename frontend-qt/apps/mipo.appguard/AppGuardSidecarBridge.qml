import QtQuick 6.8

QtObject {
    id: bridge
    property string appId: "mipo.appguard"

    signal stateChanged()
    signal rulesChanged()
    signal alertsChanged()
    property var _pendingCallbacks: ({})

    function _call(method, params, timeoutMs) {
        if (typeof sidecarManager === "undefined" || !sidecarManager) {
            return { ok: false, errorCode: "SIDECAR_UNAVAILABLE", message: "SidecarManager unavailable" };
        }
        var reply = sidecarManager.call(appId, method, params || {}, timeoutMs || 15000);
        if (reply && reply.ok && reply.result !== undefined) {
            return reply.result;
        }
        return reply || { ok: false, errorCode: "SIDECAR_ERROR", message: "Sidecar call failed" };
    }

    function _callAsync(method, params, callback) {
        if (typeof sidecarManager === "undefined" || !sidecarManager || typeof sidecarManager.callAsync !== "function") {
            var syncRes = _call(method, params || {}, 20000);
            if (typeof callback === "function") callback(syncRes);
            return "";
        }
        var reqId = String(sidecarManager.callAsync(appId, method, params || {}) || "");
        if (!reqId) {
            if (typeof callback === "function") {
                callback({ ok: false, errorCode: "SIDECAR_ERROR", message: "Sidecar async call failed" });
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

    function _toArray(v) {
        if (!v || typeof v !== "object" || typeof v.length !== "number") return [];
        if (Array.isArray(v)) return v;
        var out = [];
        for (var i = 0; i < v.length; i++) out.push(v[i]);
        return out;
    }

    function status() { return _call("status", {}, 8000); }
    function statusAsync(callback) { return _callAsync("status", {}, callback); }
    function platformSecurityPosture() { return _call("platformSecurityPosture", {}, 8000); }
    function platformSecurityPostureAsync(callback) { return _callAsync("platformSecurityPosture", {}, callback); }
    function listRules() {
        var res = _call("listRules", {}, 10000);
        return _toArray(res);
    }
    function listRulesAsync(callback) {
        return _callAsync("listRules", {}, function(res) {
            if (typeof callback === "function") callback(_toArray(res));
        });
    }
    function addRule(rule) { return _call("addRule", { rule: rule || {} }, 10000); }
    function updateRule(ruleId, patch) {
        return _call("updateRule", { ruleId: String(ruleId || ""), patch: patch || {} }, 10000);
    }
    function removeRule(ruleId) { return _call("removeRule", { ruleId: String(ruleId || "") }, 10000); }
    function setRuleEnabled(ruleId, enabled) {
        return _call("setRuleEnabled", { ruleId: String(ruleId || ""), enabled: Boolean(enabled) }, 10000);
    }
    function trustProcessForRule(ruleId, processName) {
        return _call("trustProcessForRule", { ruleId: String(ruleId || ""), processName: String(processName || "") }, 10000);
    }
    function untrustProcessForRule(ruleId, processName) {
        return _call("untrustProcessForRule", { ruleId: String(ruleId || ""), processName: String(processName || "") }, 10000);
    }
    function startMonitoring(intervalMs) {
        return _call("startMonitoring", { intervalMs: Number(intervalMs || 2000) }, 12000);
    }
    function stopMonitoring() { return _call("stopMonitoring", {}, 8000); }
    function scanNow() { return _call("scanNow", {}, 15000); }
    function listAlerts(ruleId, statusFilter) {
        var res = _call("listAlerts", { ruleId: String(ruleId || ""), statusFilter: String(statusFilter || "") }, 10000);
        return _toArray(res);
    }
    function listAlertsAsync(ruleId, statusFilter, callback) {
        return _callAsync("listAlerts", { ruleId: String(ruleId || ""), statusFilter: String(statusFilter || "") }, function(res) {
            if (typeof callback === "function") callback(_toArray(res));
        });
    }
    function dismissAlert(alertId) { return _call("dismissAlert", { alertId: Number(alertId || 0) }, 8000); }
    function clearAlerts() { return _call("clearAlerts", {}, 8000); }
    function terminateProcess(pid, force) {
        return _call("terminateProcess", { pid: Number(pid || 0), force: Boolean(force) }, 10000);
    }
    function inspectPathSecurity(rawPath) {
        return _call("inspectPathSecurity", { path: String(rawPath || "") }, 8000);
    }
    function inspectPathSecurityAsync(rawPath, callback) {
        return _callAsync("inspectPathSecurity", { path: String(rawPath || "") }, callback);
    }
    function hardenPathPermissions(rawPath, readOnlyLock) {
        return _call("hardenPathPermissions", { path: String(rawPath || ""), readOnlyLock: Boolean(readOnlyLock) }, 20000);
    }
    function hardenPathPermissionsAsync(rawPath, readOnlyLock, callback) {
        return _callAsync("hardenPathPermissions", { path: String(rawPath || ""), readOnlyLock: Boolean(readOnlyLock) }, callback);
    }
    function restorePathPermissions(rawPath) {
        return _call("restorePathPermissions", { path: String(rawPath || "") }, 20000);
    }
    function restorePathPermissionsAsync(rawPath, callback) {
        return _callAsync("restorePathPermissions", { path: String(rawPath || "") }, callback);
    }
    function suggestAppDataDirs(appName, bundleOrProcess) {
        var res = _call("suggestAppDataDirs", {
            appName: String(appName || ""),
            bundleOrProcess: String(bundleOrProcess || "")
        }, 10000);
        return _toArray(res);
    }
    function suggestAppDataDirsAsync(appName, bundleOrProcess, callback) {
        return _callAsync("suggestAppDataDirs", {
            appName: String(appName || ""),
            bundleOrProcess: String(bundleOrProcess || "")
        }, function(res) {
            if (typeof callback === "function") callback(_toArray(res));
        });
    }
    function exportAuditReport(filePath) {
        return _call("exportAuditReport", { filePath: String(filePath || "") }, 12000);
    }
    function scanLocalSystemApps() {
        var res = _call("scanLocalSystemApps", {}, 15000);
        return _toArray(res);
    }
    function scanLocalSystemAppsAsync(callback) {
        return _callAsync("scanLocalSystemApps", {}, function(res) {
            if (typeof callback === "function") callback(_toArray(res));
        });
    }
    function clearPendingCallbacks() {
        _pendingCallbacks = ({});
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
                cb({ ok: false, errorCode: String(errCode || "SIDECAR_ERROR"), message: String(errMsg || "Sidecar call failed") });
            }
        }
        function onEventReceived(evAppId, evName, payload) {
            if (evAppId !== bridge.appId) return;
            if (evName === "stateChanged") {
                bridge.stateChanged();
            } else if (evName === "rulesChanged") {
                bridge.rulesChanged();
            } else if (evName === "alertsChanged") {
                bridge.alertsChanged();
            }
        }
    }
}
