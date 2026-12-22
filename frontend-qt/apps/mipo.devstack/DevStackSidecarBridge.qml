import QtQuick 6.8

QtObject {
    id: bridge
    property string appId: "mipo.devstack"
    property var _pendingCallbacks: ({})

    signal taskProgress(var payload)
    signal taskLog(string line)
    signal serviceStatusChanged(var payload)

    function _call(method, params, timeoutMs) {
        if (typeof sidecarManager === "undefined" || !sidecarManager) {
            return { ok: false, code: "SIDECAR_UNAVAILABLE", message: qsTr("开发环境后台服务未就绪") };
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
            if (typeof callback === "function") {
                callback({ ok: false, code: "SIDECAR_ERROR", message: qsTr("后台服务调用失败") });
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

    // ---- State & Catalog ----
    function getStateAsync(cb) { return _callAsync("getState", {}, cb); }
    function getState() { return _call("getState", {}, 20000); }
    function installPackageAsync(itemId, version, kind, cb) {
        return _callAsync("installPackage", { itemId: itemId, version: version || "", kind: kind || "runtime" }, cb);
    }

    // ---- Services ----
    function startServiceAsync(serviceId, version, cb) { return _callAsync("startService", { serviceId: serviceId, version: version || "" }, cb); }
    function stopServiceAsync(serviceId, cb) { return _callAsync("stopService", { serviceId: serviceId }, cb); }
    function restartServiceAsync(serviceId, version, cb) { return _callAsync("restartService", { serviceId: serviceId, version: version || "" }, cb); }
    function reloadService(serviceId) { return _call("reloadService", { serviceId: serviceId }, 15000); }
    function saveServiceConfig(cfg) { return _call("saveServiceConfig", cfg || {}, 10000); }
    function updateServicePort(serviceId, port, sslPort) {
        return _call("updateServicePort", { serviceId: serviceId, port: Number(port || 0), sslPort: sslPort ? Number(sslPort) : 0 }, 15000);
    }
    function addCustomPath(path) { return _call("addCustomPath", { path: path || "" }, 8000); }
    function removeCustomPath(path) { return _call("removeCustomPath", { path: path || "" }, 8000); }

    // ---- Ollama Local LLM Helpers & Sync to MIPO `agents.models` ----
    function listOllamaModels(port) { return _call("listOllamaModels", { port: port || 11434 }, 8000); }
    function pullOllamaModelAsync(model, cb) { return _callAsync("pullOllamaModel", { model: model }, cb); }
    function removeOllamaModel(model) { return _call("removeOllamaModel", { model: model }, 15000); }

    function syncOllamaToMipoModels(modelNames, port) {
        if (typeof appRegistry === "undefined" || !appRegistry || typeof appRegistry.saveModelProvider !== "function") {
            return { ok: false, message: qsTr("主平台模型注册表不可用") };
        }
        var p = Number(port || 11434);
        var list = Array.isArray(modelNames) ? modelNames : [];
        return appRegistry.saveModelProvider({
            name: qsTr("Ollama（本机）"),
            preset: "ollama",
            protocol: "ollama",
            baseUrl: "http://127.0.0.1:" + p,
            apiKey: "",
            models: list,
            defaultModel: list.length > 0 ? String(list[0]) : "qwen2.5:14b",
            enabled: true
        });
    }

    // ---- Runtimes & Shims ----
    function listRuntimes(projectDir) { return _call("listRuntimes", { projectDir: projectDir || "" }, 15000); }
    function setGlobalRuntime(langId, version) { return _call("setGlobalRuntime", { langId: langId, version: version || "" }, 15000); }
    function setProjectRuntime(projectDir, langId, version, stackId) {
        return _call("setProjectRuntime", { projectDir: projectDir, langId: langId, version: version || "", stackId: stackId || "" }, 12000);
    }
    function generateShims() { return _call("generateShims", {}, 15000); }
    function listPhpExtensions(phpBin) { return _call("listPhpExtensions", { phpBin: phpBin }, 15000); }
    function togglePhpExtension(iniPath, extension, enable) {
        return _call("togglePhpExtension", { iniPath: iniPath, extension: extension, enable: !!enable }, 10000);
    }

    // ---- Sites, SSL, Hosts, DNS, Ports ----
    function saveSite(site) { return _call("saveSite", { site: site }, 15000); }
    function deleteSite(siteId) { return _call("deleteSite", { siteId: siteId }, 10000); }
    function ensureRootCa(commonName) { return _call("ensureRootCa", { commonName: commonName || "" }, 10000); }
    function issueSiteCert(domain) { return _call("issueSiteCert", { domain: domain }, 10000); }
    function trustRootCaAsync(cb) { return _callAsync("trustRootCa", {}, cb); }
    function saveHostsGroups(groups) { return _call("saveHostsGroups", { groups: groups || [] }, 10000); }
    function previewHostsDiff() { return _call("previewHostsDiff", {}, 10000); }
    function applyHostsAsync(cb) { return _callAsync("applyHosts", {}, cb); }
    function saveDnsConfig(cfg) { return _call("saveDnsConfig", { config: cfg }, 10000); }
    function startDns() { return _call("startDns", {}, 10000); }
    function stopDns() { return _call("stopDns", {}, 10000); }
    function checkPorts(showAll) { return _call("checkPorts", { showAll: !!showAll }, 12000); }
    function killPortProcess(pid, processName) { return _call("killPortProcess", { pid: pid, processName: processName || "" }, 12000); }

    // ---- Stacks ----
    function saveStack(stack) { return _call("saveStack", { stack: stack }, 12000); }
    function deleteStack(stackId) { return _call("deleteStack", { stackId: stackId }, 10000); }
    function startStackAsync(stackId, cb) { return _callAsync("startStack", { stackId: stackId }, cb); }
    function stopStackAsync(stackId, cb) { return _callAsync("stopStack", { stackId: stackId }, cb); }

    // ---- Config & Logs ----
    function readConfigFile(path) { return _call("readConfigFile", { path: path }, 10000); }
    function writeConfigFile(path, content) { return _call("writeConfigFile", { path: path, content: content }, 10000); }
    function resetConfigFile(path) { return _call("resetConfigFile", { path: path }, 10000); }
    function tailLogFile(path, maxLines, filter) { return _call("tailLogFile", { path: path, maxLines: maxLines || 200, filter: filter || "" }, 10000); }
    function clearLogFile(path) { return _call("clearLogFile", { path: path }, 10000); }

    // ---- Settings & Cross-App Deep Links (No Duplicate Features!) ----
    function setVisibleModules(modules) { return _call("setVisibleModules", { modules: modules || [] }, 8000); }
    function saveSettings(cfg) { return _call("saveSettings", cfg || {}, 8000); }
    function revealDataDir(sub) { return _call("revealDataDir", { sub: sub || "" }, 8000); }

    function launchCrossApp(targetAppId) {
        if (typeof appRegistry !== "undefined" && appRegistry && typeof appRegistry.launchApp === "function") {
            return appRegistry.launchApp(targetAppId);
        }
        return { ok: false, message: qsTr("无法打开关联官方子应用") };
    }

    function openExternalUrl(url) {
        if (url) Qt.openUrlExternally(url);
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
                cb({ ok: false, code: String(errCode || "SIDECAR_ERROR"), message: String(errMsg || qsTr("后台服务调用失败")) });
            }
        }
        function onEventReceived(evAppId, evName, payload) {
            if (evAppId !== bridge.appId) return;
            if (evName === "task.progress") {
                bridge.taskProgress(payload || {});
            } else if (evName === "task.log") {
                var line = (payload && payload.line) ? String(payload.line) : "";
                if (line) bridge.taskLog(line);
            } else if (evName === "service.status") {
                bridge.serviceStatusChanged(payload || {});
            }
        }
    }
}
