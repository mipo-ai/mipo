import QtQuick 6.8

QtObject {
    id: bridge
    property string appId: "mipo.emulator"
    property string frameServerUrl: ""
    property string frameToken: ""
    property var pendingRemoteCallbacks: ({})
    property var _pendingCallbacks: ({})

    signal taskProgress(var payload)
    signal taskLog(string line)

    function _call(method, params, timeoutMs) {
        if (typeof sidecarManager === "undefined" || !sidecarManager) {
            return { ok: false, code: "SIDECAR_UNAVAILABLE", message: qsTr("模拟器后台服务未就绪") };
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
        pendingRemoteCallbacks = ({});
    }

    function getState() {
        var res = _call("getState", {}, 20000);
        if (res && res.ok) {
            if (res.frameServerUrl) frameServerUrl = String(res.frameServerUrl);
            if (res.frameToken) frameToken = String(res.frameToken);
        }
        return res;
    }

    function getStateAsync(callback) {
        return _callAsync("getState", {}, function(res) {
            if (res && res.ok) {
                if (res.frameServerUrl) bridge.frameServerUrl = String(res.frameServerUrl);
                if (res.frameToken) bridge.frameToken = String(res.frameToken);
            }
            if (typeof callback === "function") callback(res);
        });
    }

    function probeEnvironment(platform) { return _call("probeEnvironment", { platform: platform }, 15000); }
    function setConfig(cfg) { return _call("setConfig", cfg || {}, 15000); }
    function installAndroidSdk(apiLevel, variant) { return _call("installAndroidSdk", { apiLevel: apiLevel || 34, variant: variant || "google_apis" }, 600000); }

    function listDevices(platform) { return _call("listDevices", { platform: platform || "all" }, 15000); }
    function createDevice(spec) { return _call("createDevice", spec || {}, 30000); }
    function cloneDevice(platform, deviceId, newName) { return _call("cloneDevice", { platform: platform, deviceId: deviceId, newName: newName }, 60000); }
    function deleteDevice(platform, deviceId) { return _call("deleteDevice", { platform: platform, deviceId: deviceId }, 20000); }
    function startDevice(platform, deviceId, opts) {
        var p = Object.assign({ platform: platform, deviceId: deviceId }, opts || {});
        return _call("startDevice", p, 30000);
    }
    function stopDevice(platform, deviceId) { return _call("stopDevice", { platform: platform, deviceId: deviceId }, 15000); }
    function rebootDevice(platform, deviceId) { return _call("rebootDevice", { platform: platform, deviceId: deviceId }, 15000); }
    function openNativeWindow(platform, deviceId) { return _call("openNativeWindow", { platform: platform, deviceId: deviceId }, 25000); }
    function connectAdb(endpoint) { return _call("connectAdb", { endpoint: endpoint }, 15000); }

    function saveSnapshot(deviceId, name) { return _call("saveSnapshot", { deviceId: deviceId, name: name }, 30000); }
    function loadSnapshot(deviceId, name) { return _call("loadSnapshot", { deviceId: deviceId, name: name }, 30000); }
    function listSnapshots(deviceId) { return _call("listSnapshots", { deviceId: deviceId }, 10000); }
    function setBattery(deviceId, level, charging) { return _call("setBattery", { deviceId: deviceId, level: level, charging: charging }, 8000); }

    function listPackages(platform, deviceId) { return _call("listPackages", { platform: platform, deviceId: deviceId }, 20000); }
    function installPackage(platform, deviceId, filePath) { return _call("installPackage", { platform: platform, deviceId: deviceId, path: filePath }, 120000); }
    function launchPackage(platform, deviceId, packageId) { return _call("launchPackage", { platform: platform, deviceId: deviceId, packageId: packageId }, 15000); }
    function uninstallPackage(platform, deviceId, packageId) { return _call("uninstallPackage", { platform: platform, deviceId: deviceId, packageId: packageId }, 20000); }
    function readLogs(platform, deviceId, filter, maxLines) { return _call("readLogs", { platform: platform, deviceId: deviceId, filter: filter || "", maxLines: maxLines || 200 }, 15000); }
    function listFiles(platform, deviceId, remoteDir) { return _call("listFiles", { platform: platform, deviceId: deviceId, remoteDir: remoteDir || "" }, 15000); }
    function pushFile(platform, deviceId, localPath, remoteDir) { return _call("pushFile", { platform: platform, deviceId: deviceId, localPath: localPath, remoteDir: remoteDir || "" }, 60000); }
    function pullFile(platform, deviceId, remotePath, localDir) { return _call("pullFile", { platform: platform, deviceId: deviceId, remotePath: remotePath, localDir: localDir || "" }, 60000); }
    function openSharedFolder(kind) { return _call("openSharedFolder", { kind: kind || "shared" }, 8000); }
    function takeScreenshot(platform, deviceId) { return _call("takeScreenshot", { platform: platform, deviceId: deviceId }, 15000); }
    function setGps(platform, deviceId, lat, lon) { return _call("setGps", { platform: platform, deviceId: deviceId, lat: lat, lon: lon }, 10000); }
    function shake(platform, deviceId) { return _call("shake", { platform: platform, deviceId: deviceId }, 10000); }
    function rotate(platform, deviceId, landscape) { return _call("rotate", { platform: platform, deviceId: deviceId, landscape: !!landscape }, 10000); }
    function dumpUiTree(platform, deviceId) { return _call("dumpUiTree", { platform: platform, deviceId: deviceId }, 20000); }
    function shell(platform, deviceId, command) { return _call("shell", { platform: platform, deviceId: deviceId, command: command }, 20000); }

    // Keymap, Recorder & Multi-Instance Sync
    function getKeymap(platform, deviceId) { return _call("getKeymap", { platform: platform, deviceId: deviceId }, 8000); }
    function getKeymapAsync(platform, deviceId, callback) {
        return _callAsync("getKeymap", { platform: platform, deviceId: deviceId }, callback);
    }
    function saveKeymap(profile) { return _call("saveKeymap", { keymap: profile }, 8000); }
    function startRecording(platform, name) { return _call("startRecording", { platform: platform, name: name || "" }, 8000); }
    function stopRecording() { return _call("stopRecording", {}, 8000); }
    function listScripts() { return _call("listScripts", {}, 8000); }
    function deleteScript(scriptId) { return _call("deleteScript", { scriptId: scriptId }, 8000); }
    function playScript(platform, deviceId, scriptId, loops, speed, intervalMs) {
        return _call("playScript", {
            platform: platform, deviceId: deviceId, scriptId: scriptId,
            loops: loops || 1, speed: speed || 1.0, intervalMs: intervalMs || 0
        }, 10000);
    }
    function stopReplay() { return _call("stopReplay", {}, 8000); }
    function setSyncState(enabled, master, targets) {
        return _call("setSyncState", { enabled: !!enabled, master: master || null, targets: targets || [] }, 8000);
    }

    // ---- Ultra-low-latency 60Hz Loopback HTTP Input Channel ----
    function buildFrameUrl(platform, deviceId, seq) {
        if (!frameServerUrl || !frameToken || !deviceId) return "";
        return frameServerUrl + "/frame?platform=" + encodeURIComponent(platform)
            + "&id=" + encodeURIComponent(deviceId)
            + "&token=" + encodeURIComponent(frameToken)
            + "&s=" + String(seq || 0);
    }

    function _postInput(endpoint, payload, cb) {
        if (!frameServerUrl || !frameToken) {
            if (cb) cb({ ok: false, message: qsTr("本地输入通道尚未初始化") });
            return;
        }
        var xhr = new XMLHttpRequest();
        xhr.open("POST", frameServerUrl + endpoint, true);
        xhr.setRequestHeader("Content-Type", "application/json");
        xhr.setRequestHeader("X-Mipo-Token", frameToken);
        xhr.onreadystatechange = function() {
            if (xhr.readyState === XMLHttpRequest.DONE && cb) {
                try { cb(JSON.parse(xhr.responseText || "{}")); } catch (e) { cb({ ok: xhr.status === 200 }); }
            }
        };
        xhr.send(JSON.stringify(payload || {}));
    }

    function postPointer(platform, deviceId, batch, cb) {
        var body = Object.assign({ platform: platform, deviceId: deviceId }, batch || {});
        _postInput("/input/pointer", body, cb);
    }

    function postWheel(platform, deviceId, wheel, cb) {
        var body = Object.assign({ platform: platform, deviceId: deviceId }, wheel || {});
        _postInput("/input/wheel", body, cb);
    }

    function postKey(platform, deviceId, key, cb) {
        _postInput("/input/key", { platform: platform, deviceId: deviceId, key: key }, cb);
    }

    function postText(platform, deviceId, text, cb) {
        _postInput("/input/text", { platform: platform, deviceId: deviceId, text: text }, cb);
    }

    // ---- MIPO Remote Mac Bridge for Windows / Linux iOS Simulator ----
    function canUseRemoteMacBridge() {
        return typeof memoryBridge !== "undefined" && memoryBridge && memoryBridge.ready;
    }

    function fetchRemoteAccountDevices(cb) {
        if (!canUseRemoteMacBridge()) {
            if (cb) cb({ ok: false, devices: [], message: qsTr("请先登录 MIPO 账号以连接同账号远程 Mac") });
            return;
        }
        var reqId = String(memoryBridge.call("remote.agent.devices", {}));
        var nextMap = Object.assign({}, pendingRemoteCallbacks);
        nextMap[reqId] = cb;
        pendingRemoteCallbacks = nextMap;
    }

    function callRemoteIos(remoteMacDeviceId, op, payload, cb) {
        if (!canUseRemoteMacBridge() || !remoteMacDeviceId) {
            if (cb) cb({ ok: false, message: qsTr("请先选择一台在线的远程 Mac 主机") });
            return;
        }
        var body = Object.assign({ op: op }, payload || {});
        var reqId = String(memoryBridge.call("remote.agent.call", {
            deviceId: remoteMacDeviceId,
            action: "ios_sim_dispatch",
            payload: body
        }));
        var nextMap = Object.assign({}, pendingRemoteCallbacks);
        nextMap[reqId] = cb;
        pendingRemoteCallbacks = nextMap;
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
            }
        }
    }

    readonly property Connections _remoteConn: Connections {
        target: (typeof memoryBridge !== "undefined" && memoryBridge) ? memoryBridge : null
        ignoreUnknownSignals: true
        function onRpcResponse(reqId, result, error) {
            var key = String(reqId || "");
            var cb = bridge.pendingRemoteCallbacks[key];
            if (!cb) return;
            var nextMap = Object.assign({}, bridge.pendingRemoteCallbacks);
            delete nextMap[key];
            bridge.pendingRemoteCallbacks = nextMap;
            if (error) {
                cb({ ok: false, message: String(error.message || error) });
            } else {
                cb(result || { ok: true });
            }
        }
    }
}
