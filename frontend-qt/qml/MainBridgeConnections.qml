import QtQuick 6.8
import "GraphLoad.js" as GraphLoad
import "MemoryState.js" as MemoryState

Item {
    id: bridgeHost
    required property var mainWindow
    required property var workspacePagesRef
    required property var historyDialogRef

    visible: false

    Connections {
        target: bridgeHost.mainWindow
        function onFrameSwapped() { bridgeHost.mainWindow.reportFirstPageFrame(); }
    }

    Connections {
        target: memoryBridge
        function onRequestStarted(requestId, method, params) {
            var w = bridgeHost.mainWindow;
            if (method === "account.restore") w.restoreInFlight = true;
            else if (method === "site.policy") w.sitePolicyInFlight = true;
            w.trackConnectionRequest(requestId, method);
            w.beginPageRequest(requestId, method, params);
        }
        function onReadyChanged() {
            if (memoryBridge.ready) {
                var w = bridgeHost.mainWindow;
                if (typeof windowController !== "undefined" && windowController) {
                    memoryBridge.call("daemon.settings.set", {
                        keepDaemonOnExit: windowController.keepDaemonOnExit === true,
                        autoWakeUiForMcp: windowController.autoWakeUiForMcp === true
                    });
                }
                w.refresh();
                if (!w.standaloneMode) {
                    w.syncAppsMcpTools();
                    w.call("mcp.local.info", {});
                    w.call("plugins.list", {});
                }
            }
        }
        function onAppsMcpConnectedChanged() {
            var w = bridgeHost.mainWindow;
            if (!w.standaloneMode && memoryBridge.appsMcpConnected && w.signedIn) {
                if (w.serverConnectionState === "offline" && typeof w.reconnectOnlineIfOffline === "function") {
                    w.reconnectOnlineIfOffline(false);
                }
                w.syncAppsMcpTools();
                w.callTool("center.mcp_connections");
            }
        }
        function onDeviceCall(relayRequestId, message) {
            bridgeHost.mainWindow.handleAppsMcpCall(relayRequestId, message);
        }
        function onSyncCompleted(payload) {
            var w = bridgeHost.mainWindow;
            if (!w || w.standaloneMode) return;
            memoryBridge.call("sync.status", {});
            var pulled = Number((payload && payload.pulled) || 0);
            var skillsSynced = Number((payload && payload.skillsSynced) || 0);
            var tasksMigrated = Number((payload && payload.tasksMigrated) || 0);
            var reconciled = payload && payload.reconciled === true;
            if (pulled > 0 || reconciled || skillsSynced > 0 || tasksMigrated > 0) {
                w.refreshMemory();
                if (skillsSynced > 0 && typeof w.loadSkills === "function") {
                    w.loadSkills(true);
                }
                if (tasksMigrated > 0 && typeof w.loadTasks === "function") {
                    w.loadTasks(true);
                }
            }
        }
        function onLocalMcpMutated(payload) {
            var w = bridgeHost.mainWindow;
            if (!w || w.standaloneMode) return;
            var tool = String((payload && payload.tool) || "");
            if (tool.indexOf("task.") === 0) {
                if (typeof w.loadTasks === "function"
                    && (w.activePage === "memory.tasks" || (w.activePage && w.activePage.indexOf("tasks.") === 0))) {
                    w.loadTasks(true, w.tasksPage, true);
                }
                if (w.activePage === "memory.overview" && typeof w.loadOverview === "function") {
                    w.loadOverview(true);
                }
            } else if (tool.indexOf("memory.") === 0) {
                w.refreshMemory();
            } else if (tool.indexOf("skill.") === 0 && typeof w.loadSkills === "function") {
                w.loadSkills(true);
            }
        }
        function onSyncDetected(payload) {
            var w = bridgeHost.mainWindow;
            if (!w || w.standaloneMode) return;
            var det = (payload && payload.detection && typeof payload.detection === "object") ? payload.detection : payload;
            if (!det || typeof det !== "object") return;
            if (String(det.channel || "") === "cloud" && w.signedIn && w.serverConnectionState === "offline"
                && typeof w.reconnectOnlineIfOffline === "function") {
                w.reconnectOnlineIfOffline(false);
            }
            var nextResults = Object.assign({}, w.hostResults);
            nextResults["sync.via.detect"] = det;
            w.hostResults = nextResults;
            w.syncDiffDetected = det.hasDiff === true;
            var noticeKey = String(det.channel || "") + "|" + String(det.directionHint || "") + "|" + String(det.remoteMemoryCount || 0) + "|" + String(det.remoteSizeBytes || 0);
            if (det.accountSwitchedGuard === true && w.lastSyncDetectNoticeKey !== ("guard:" + noticeKey)) {
                w.lastSyncDetectNoticeKey = "guard:" + noticeKey;
                w.notify(qsTr("检测到已切换同步账号，已暂停自动同步以防串号，请点击「同步」手动选择操作"));
            } else if (det.hasDiff === true && w.lastSyncDetectNoticeKey !== noticeKey) {
                w.lastSyncDetectNoticeKey = noticeKey;
                if (det.directionHint === "remote_only" || det.directionHint === "remote_newer" || det.directionHint === "not_synced_yet") {
                    w.notify(qsTr("检测到云端有可同步数据，可点击右上角「同步」选择双向合并、备份或恢复"));
                }
            }
        }
        function onReply(requestId, method, result) {
            var w = bridgeHost.mainWindow;
            if (method === "account.restore") w.restoreInFlight = false;
            else if (method === "site.policy") w.sitePolicyInFlight = false;
            w.finishConnectionRequest(requestId);
            w.recordApiTiming(requestId, method, "ok");
            w.completePageRequest(requestId);
            w.handleReply(requestId, method, result);
            w.notePageResponse(method);
        }
        function onFailure(requestId, method, code, message) {
            var w = bridgeHost.mainWindow;
            if (method === "account.restore") w.restoreInFlight = false;
            else if (method === "site.policy") w.sitePolicyInFlight = false;
            w.finishConnectionRequest(requestId);
            if (method === "account.restore" || method === "account.status") w.initialRestorePending = false;
            if (method === "sync.trigger" || method.indexOf("sync.via.") === 0) w.syncingCloud = false;
            w.recordApiTiming(requestId, method, code || "error");
            w.completePageRequest(requestId);
            if (method === "mcp.activity.read" || method.indexOf("remote.agent.") === 0) return;
            if (method === "apps.marketplace.install.start" || method === "apps.marketplace.status" || method === "apps.marketplace.cancel") return;
            GraphLoad.failed(w, requestId);
            if (requestId === w.pendingTranslationRequestId) w.pendingTranslationRequestId = null;
            if (w.graphSearchRequests[String(requestId)] !== undefined) {
                var remainingSearches = Object.assign({}, w.graphSearchRequests);
                delete remainingSearches[String(requestId)];
                w.graphSearchRequests = remainingSearches;
                w.graphSearchLoading = false;
                w.graphSearchDone = true;
            }
            if (method === "memory.call:skill.get") {
                var pendingSkillRequests = Object.assign({}, w.skillDetailRequests);
                for (var pendingName in pendingSkillRequests) {
                    if (pendingSkillRequests[pendingName] === requestId) {
                        delete pendingSkillRequests[pendingName];
                        if (w.selectedSkillName === pendingName) w.skillDetailLoading = false;
                        break;
                    }
                }
                w.skillDetailRequests = pendingSkillRequests;
            }
            if (method === "memory.call:center.history") bridgeHost.historyDialogRef.loading = false;
            var localizedMsg = (typeof localeManager !== "undefined" && localeManager && typeof localeManager.translateMessage === "function")
                ? localeManager.translateMessage(String(code || ""), String(message || ""))
                : String(message || "");
            MemoryState.handleFailure(w, requestId, method, code, localizedMsg, typeof localeManager !== "undefined" ? localeManager : null);
            bridgeHost.workspacePagesRef.notifyHostFailure(method, w.errorText);
            if (method === "memory.sync_configured_agents" || method === "memory.syncConfiguredAgents") {
                var failedSyncHost = Object.assign({}, w.hostResults);
                failedSyncHost[method] = {ok: false, attempted: true, error: w.errorText || localizedMsg};
                w.lastHostMethod = method;
                w.hostResults = failedSyncHost;
            } else if (method === "memory.optimize_agents_quota" || method === "memory.optimizeAgentsQuota") {
                var failedOptHost = Object.assign({}, w.hostResults);
                failedOptHost[method] = {ok: false, error: w.errorText || localizedMsg};
                w.lastHostMethod = method;
                w.hostResults = failedOptHost;
            } else if (method.indexOf("sync.via.") === 0 || method === "sync.trigger") {
                var failedViaHost = Object.assign({}, w.hostResults);
                var viaErrText = w.errorText || localizedMsg || String(code || "");
                if (method === "sync.via.detect" || method === "sync.via.webdav.test") {
                    failedViaHost[method] = {ok: false, error: viaErrText, checkedAt: Date.now(), testedAt: Date.now()};
                }
                failedViaHost["sync.via.lastEvent"] = {
                    ok: false,
                    method: method,
                    code: String(code || ""),
                    message: viaErrText,
                    at: Date.now()
                };
                w.lastHostMethod = method;
                w.hostResults = failedViaHost;
            } else if (method.indexOf("memory.intel.") === 0) {
                var failedIntelHost = Object.assign({}, w.hostResults);
                failedIntelHost["memory.intel.lastError"] = {
                    ok: false,
                    method: method,
                    code: String(code || ""),
                    message: w.errorText || localizedMsg || String(code || ""),
                    at: Date.now()
                };
                w.lastHostMethod = method;
                w.hostResults = failedIntelHost;
            } else if (method.indexOf("app.update.") === 0) {
                w.handleUpdateFailure(method, code, localizedMsg);
            }
            if (String(code || "") === "TRIAL_EXPIRED_LICENSE_REQUIRED") {
                var gateEnabled = (typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasTrialGate !== false);
                w.trialExpired = gateEnabled;
                w.requiresLicense = gateEnabled && !w.softwareLicensed && !w.superAdmin;
                if (localizedMsg && String(localizedMsg).length > 0) {
                    w.trialMessage = String(localizedMsg);
                }
            }
        }
        function onHostError(message) {
            bridgeHost.mainWindow.initialRestorePending = false;
            bridgeHost.mainWindow.restoreInFlight = false;
            bridgeHost.mainWindow.sitePolicyInFlight = false;
            bridgeHost.mainWindow.connectingRequestIds = ({});
            bridgeHost.mainWindow.updateRestartPending = false;
            bridgeHost.mainWindow.pageLoadRequests = ({});
            bridgeHost.mainWindow.errorText = MemoryState.friendlyError(
                "HOST_UNAVAILABLE",
                message,
                typeof localeManager !== "undefined" ? localeManager : null
            );
        }
    }

    Connections {
        target: appRegistry
        function onAppsChanged() {
            var w = bridgeHost.mainWindow;
            if (!w.standaloneMode) w.syncAppsMcpTools();
            if (typeof w.reconcileEmbeddedAppState === "function") {
                w.reconcileEmbeddedAppState();
            } else if (w.activeEmbeddedApp && w.activeEmbeddedApp.id) {
                w.syncActiveEmbeddedAppMetadata(w.activeEmbeddedApp.id);
            }
        }
    }
}
