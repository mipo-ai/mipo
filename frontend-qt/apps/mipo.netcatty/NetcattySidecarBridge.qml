import QtQuick 6.8

QtObject {
    id: bridge
    property string appId: "mipo.netcatty"

    property bool engineReady: false
    property string engineError: ""
    property var hosts: []
    property var keys: []
    property var snippets: []
    property var portForwards: []
    property var activeSessions: []
    property var transfers: []
    property var availableShells: []
    property string defaultShell: ""

    property var _attachedCanvases: ({})

    signal engineStateChanged()
    signal vaultChanged()
    signal sessionsChanged()
    signal shellsChanged()
    signal sessionOpened(string sessionId, var info)
    signal sessionClosed(string sessionId, string reason, string error)
    signal connectionTested(string requestTag, bool ok, string message, int latencyMs)
    signal commandExecuted(string sessionId, bool ok, string stdoutText, string stderrText)
    signal serverStatsReceived(string sessionId, var stats)
    signal keyGenerated(var key)
    signal sshConfigImported(int importedCount, string message)
    signal hostKeyPrompt(var prompt)
    signal passphrasePrompt(var prompt)
    signal keyboardInteractivePrompt(var prompt)
    signal sftpOpened(string sftpId, string homeDir, string label, string error)
    signal sftpDirListed(string sftpId, string path, var entries, string error)
    signal sftpFileRead(string sftpId, string path, string content, string error)
    signal sftpActionFinished(string action, bool ok, string message)
    signal localHomeDirResolved(string homeDir)
    signal localDirListed(string path, var entries, string error)
    signal toastMessage(string text, bool isError)

    function _call(method, params, timeoutMs) {
        if (typeof sidecarManager === "undefined" || !sidecarManager) {
            return { ok: false, error: "SidecarManager unavailable" };
        }
        var reply = sidecarManager.call(appId, method, params || {}, timeoutMs || 15000);
        if (reply && reply.ok && reply.result !== undefined) {
            return reply.result;
        }
        return reply || { ok: false, error: "Sidecar call failed" };
    }

    function _callAsync(method, params) {
        if (typeof sidecarManager === "undefined" || !sidecarManager) return;
        sidecarManager.callAsync(appId, method, params || {});
    }

    function _toArray(v) {
        if (!v || typeof v !== "object" || typeof v.length !== "number") return [];
        if (Array.isArray(v)) return v;
        var out = [];
        for (var i = 0; i < v.length; i++) out.push(v[i]);
        return out;
    }

    function ensureStarted() {
        var st = _call("getState", {}, 10000);
        if (st && st.engineReady) {
            engineReady = true;
            engineError = String(st.engineError || "");
            hosts = _toArray(st.hosts);
            keys = _toArray(st.keys);
            snippets = _toArray(st.snippets);
            portForwards = _toArray(st.portForwards);
            activeSessions = _toArray(st.activeSessions);
            transfers = _toArray(st.transfers);
            availableShells = _toArray(st.availableShells);
            defaultShell = String(st.defaultShell || "");
            bridge.engineStateChanged();
            bridge.vaultChanged();
            bridge.sessionsChanged();
            bridge.shellsChanged();
        } else {
            engineReady = false;
            engineError = String((st && (st.error || st.message)) || "Terminal engine failed to start");
            bridge.engineStateChanged();
        }
    }

    function reloadVault() { _callAsync("reloadVault", {}); }
    function saveHost(host) { return _call("saveHost", { host: host || {} }, 10000); }
    function deleteHost(hostId) { var r = _call("deleteHost", { hostId: String(hostId || "") }, 8000); return Boolean(r && r.ok); }
    function importSshConfig() { _callAsync("importSshConfig", {}); }
    function saveKey(key) { return _call("saveKey", { key: key || {} }, 10000); }
    function deleteKey(keyId) { var r = _call("deleteKey", { keyId: String(keyId || "") }, 8000); return Boolean(r && r.ok); }
    function generateKeyPair(label, keyType, comment) {
        _callAsync("generateKeyPair", { label: String(label || ""), keyType: String(keyType || "ed25519"), comment: String(comment || "mipo-terminal") });
    }
    function saveSnippet(snippet) { return _call("saveSnippet", { snippet: snippet || {} }, 8000); }
    function deleteSnippet(snippetId) { var r = _call("deleteSnippet", { snippetId: String(snippetId || "") }, 8000); return Boolean(r && r.ok); }
    function savePortForward(rule) { return _call("savePortForward", { rule: rule || {} }, 8000); }
    function deletePortForward(ruleId) { var r = _call("deletePortForward", { ruleId: String(ruleId || "") }, 8000); return Boolean(r && r.ok); }

    function connectHost(hostId, cols, rows) {
        _callAsync("connectHost", { hostId: String(hostId || ""), cols: Number(cols || 100), rows: Number(rows || 30) });
    }
    function quickConnect(spec, password, protocol, cols, rows) {
        _callAsync("quickConnect", {
            spec: String(spec || ""), password: String(password || ""),
            protocol: String(protocol || "ssh"), cols: Number(cols || 100), rows: Number(rows || 30)
        });
    }
    function openLocalTerminal(shell, cwd, cols, rows) {
        _callAsync("openLocalTerminal", {
            shell: String(shell || ""), cwd: String(cwd || ""),
            cols: Number(cols || 100), rows: Number(rows || 30)
        });
    }
    function closeSession(sessionId) {
        var sid = String(sessionId || "");
        if (!sid) return;
        var next = Object.assign({}, _attachedCanvases);
        delete next[sid];
        _attachedCanvases = next;
        _call("closeSession", { sessionId: sid }, 8000);
    }
    function sendSessionBase64(sessionId, b64) {
        if (!sessionId || !b64) return;
        _callAsync("sendSessionInput", { sessionId: String(sessionId), dataBase64: String(b64) });
    }
    function sendSessionText(sessionId, text) {
        if (!sessionId || !text) return;
        _callAsync("sendSessionInput", { sessionId: String(sessionId), text: String(text) });
    }
    function resizeSession(sessionId, cols, rows) {
        if (!sessionId || cols < 10 || rows < 4) return;
        _callAsync("resizeSession", { sessionId: String(sessionId), cols: Number(cols), rows: Number(rows) });
    }
    function interruptSession(sessionId) {
        if (!sessionId) return;
        _callAsync("interruptSession", { sessionId: String(sessionId) });
    }
    function attachTerminal(sessionId, canvasObj) {
        var next = {};
        for (var k in _attachedCanvases) {
            if (_attachedCanvases[k] && _attachedCanvases[k] !== canvasObj) {
                next[k] = _attachedCanvases[k];
            }
        }
        var sid = String(sessionId || "");
        if (canvasObj && sid) {
            next[sid] = canvasObj;
            canvasObj.sessionId = sid;
            var buf = _call("getSessionBuffer", { sessionId: sid }, 8000);
            if (buf && typeof canvasObj.resetAndReplayBase64 === "function") {
                canvasObj.resetAndReplayBase64(String(buf.dataBase64 || ""));
            }
            resizeSession(sid, canvasObj.cols, canvasObj.rows);
        }
        _attachedCanvases = next;
    }
    function testHostConnection(host, requestTag) {
        _callAsync("testHostConnection", { host: host || {}, requestTag: String(requestTag || "") });
    }
    function execHostCommand(sessionId, command) {
        _callAsync("execHostCommand", { sessionId: String(sessionId || ""), command: String(command || "") });
    }
    function fetchServerStats(sessionId) {
        if (!sessionId) return;
        _callAsync("fetchServerStats", { sessionId: String(sessionId) });
    }

    function respondHostKey(requestId, action) {
        _callAsync("respondHostKey", { requestId: String(requestId || ""), action: String(action || "reject") });
    }
    function respondPassphrase(requestId, passphrase, cancelled) {
        _callAsync("respondPassphrase", { requestId: String(requestId || ""), passphrase: String(passphrase || ""), cancelled: Boolean(cancelled) });
    }
    function respondKeyboardInteractive(requestId, responses, cancelled) {
        _callAsync("respondKeyboardInteractive", { requestId: String(requestId || ""), responses: responses || [], cancelled: Boolean(cancelled) });
    }

    function openSftpForSession(sessionId) { _callAsync("openSftpForSession", { sessionId: String(sessionId || "") }); }
    function openSftpForHost(hostId) { _callAsync("openSftpForHost", { hostId: String(hostId || "") }); }
    function closeSftp(sftpId) { _callAsync("closeSftp", { sftpId: String(sftpId || "") }); }
    function listSftp(sftpId, path) { _callAsync("listSftp", { sftpId: String(sftpId || ""), path: String(path || "/") }); }
    function readSftpText(sftpId, path) { _callAsync("readSftpText", { sftpId: String(sftpId || ""), path: String(path || "") }); }
    function writeSftpText(sftpId, path, content) {
        _callAsync("writeSftpText", { sftpId: String(sftpId || ""), path: String(path || ""), content: String(content || "") });
    }
    function mkdirSftp(sftpId, path) { _callAsync("mkdirSftp", { sftpId: String(sftpId || ""), path: String(path || "") }); }
    function renameSftp(sftpId, oldPath, newPath) {
        _callAsync("renameSftp", { sftpId: String(sftpId || ""), oldPath: String(oldPath || ""), newPath: String(newPath || "") });
    }
    function deleteSftp(sftpId, path) { _callAsync("deleteSftp", { sftpId: String(sftpId || ""), path: String(path || "") }); }
    function chmodSftp(sftpId, path, mode) {
        _callAsync("chmodSftp", { sftpId: String(sftpId || ""), path: String(path || ""), mode: String(mode || "") });
    }
    function transferUpload(sftpId, localPath, remotePath) {
        _callAsync("transferUpload", { sftpId: String(sftpId || ""), localPath: String(localPath || ""), remotePath: String(remotePath || "") });
    }
    function transferDownload(sftpId, remotePath, localPath) {
        _callAsync("transferDownload", { sftpId: String(sftpId || ""), remotePath: String(remotePath || ""), localPath: String(localPath || "") });
    }
    function cancelTransfer(transferId) { _callAsync("cancelTransfer", { transferId: String(transferId || "") }); }

    function fetchLocalHomeDir() { _callAsync("fetchLocalHomeDir", {}); }
    function listLocalDir(path) { _callAsync("listLocalDir", { path: String(path || "") }); }
    function mkdirLocal(path) { _callAsync("mkdirLocal", { path: String(path || "") }); }
    function renameLocal(oldPath, newPath) { _callAsync("renameLocal", { oldPath: String(oldPath || ""), newPath: String(newPath || "") }); }
    function deleteLocal(path) { _callAsync("deleteLocal", { path: String(path || "") }); }

    function startPortForward(ruleId) { _callAsync("startPortForward", { ruleId: String(ruleId || "") }); }
    function stopPortForward(ruleId) { _callAsync("stopPortForward", { ruleId: String(ruleId || "") }); }
    function refreshPortForwards() { _callAsync("refreshPortForwards", {}); }

    readonly property Connections _sidecarConn: Connections {
        target: (typeof sidecarManager !== "undefined" && sidecarManager) ? sidecarManager : null
        ignoreUnknownSignals: true
        function onEventReceived(evAppId, evName, payload) {
            if (evAppId !== bridge.appId) return;
            var p = payload || {};
            if (evName === "sessionData") {
                var sid = String(p.sessionId || "");
                var data = String(p.data || "");
                var canvas = bridge._attachedCanvases[sid];
                if (canvas && data && typeof canvas.feedText === "function") {
                    canvas.feedText(data);
                }
            } else if (evName === "vaultChanged") {
                if (p.hosts !== undefined) bridge.hosts = bridge._toArray(p.hosts);
                if (p.keys !== undefined) bridge.keys = bridge._toArray(p.keys);
                if (p.snippets !== undefined) bridge.snippets = bridge._toArray(p.snippets);
                if (p.portForwards !== undefined) bridge.portForwards = bridge._toArray(p.portForwards);
                bridge.vaultChanged();
            } else if (evName === "sessionsChanged") {
                if (p.activeSessions !== undefined) bridge.activeSessions = bridge._toArray(p.activeSessions);
                bridge.sessionsChanged();
            } else if (evName === "transfersChanged") {
                if (p.transfers !== undefined) bridge.transfers = bridge._toArray(p.transfers);
            } else if (evName === "sessionOpened") {
                bridge.sessionOpened(String(p.sessionId || ""), p.info || {});
            } else if (evName === "sessionClosed") {
                bridge.sessionClosed(String(p.sessionId || ""), String(p.reason || ""), String(p.error || ""));
            } else if (evName === "connectionTested") {
                bridge.connectionTested(String(p.requestTag || ""), Boolean(p.ok), String(p.message || ""), Number(p.latencyMs || 0));
            } else if (evName === "commandExecuted") {
                bridge.commandExecuted(String(p.sessionId || ""), Boolean(p.ok), String(p.stdoutText || ""), String(p.stderrText || ""));
            } else if (evName === "serverStatsReceived") {
                bridge.serverStatsReceived(String(p.sessionId || ""), p.stats || {});
            } else if (evName === "keyGenerated") {
                bridge.keyGenerated(p);
            } else if (evName === "sshConfigImported") {
                bridge.sshConfigImported(Number(p.importedCount || 0), String(p.message || ""));
            } else if (evName === "hostKeyPrompt") {
                bridge.hostKeyPrompt(p);
            } else if (evName === "passphrasePrompt") {
                bridge.passphrasePrompt(p);
            } else if (evName === "keyboardInteractivePrompt") {
                bridge.keyboardInteractivePrompt(p);
            } else if (evName === "sftpOpened") {
                bridge.sftpOpened(String(p.sftpId || ""), String(p.homeDir || ""), String(p.label || ""), String(p.error || ""));
            } else if (evName === "sftpDirListed") {
                bridge.sftpDirListed(String(p.sftpId || ""), String(p.path || ""), bridge._toArray(p.entries), String(p.error || ""));
            } else if (evName === "sftpFileRead") {
                bridge.sftpFileRead(String(p.sftpId || ""), String(p.path || ""), String(p.content || ""), String(p.error || ""));
            } else if (evName === "sftpActionFinished") {
                bridge.sftpActionFinished(String(p.action || ""), Boolean(p.ok), String(p.message || ""));
            } else if (evName === "localHomeDirResolved") {
                bridge.localHomeDirResolved(String(p.homeDir || ""));
            } else if (evName === "localDirListed") {
                bridge.localDirListed(String(p.path || ""), bridge._toArray(p.entries), String(p.error || ""));
            } else if (evName === "toastMessage") {
                bridge.toastMessage(String(p.text || ""), Boolean(p.isError));
            }
        }
    }
}
