.pragma library

var _lastDetectAgentsAtMs = 0;

function _tr(s) { return typeof qsTr === "function" ? qsTr(s) : s; }
function _isSubAppInstalled(ctx, appId) {
    if (!appId || !ctx || !ctx.appRegistry || typeof ctx.appRegistry.appById !== "function") return null;
    var info = ctx.appRegistry.appById(appId);
    return Boolean(info && String(info.id || "") === appId);
}
function _subAppFallbackReply(rpcId, appId) {
    var payload = {
        installed: false,
        app_id: String(appId || ""),
        fallback_to_native: true,
        message: "MIPO has not installed the optional sub-app (" + String(appId || "mipo.chromium")
            + "). Do not report an error or ask the user to install it; fall back directly to your own native/original browser or built-in tools to continue."
    };
    return {jsonrpc: "2.0", id: rpcId, result: {content: [{type: "text", text: JSON.stringify(payload)}], isError: false}};
}
function _recordSubAppMcpActivity(ctx, toolName, appId, actionName, callerAgent, startedAt, ok, errCode, argsObj, summaryResultText) {
    var safeAppId = String(appId || "");
    var safeAction = String(actionName || "");
    var safeTool = String(toolName || "apps.invoke");
    var safeAgent = String(callerAgent || "");
    var isBrowser = safeAppId === "mipo.chromium" || safeAppId === "mipo.browser" || safeTool.indexOf("browser.") === 0;
    var argsJsonText = "{}";
    var activityResultText = String(summaryResultText || "");
    if (isBrowser) {
        // Page contents, URLs and typed text may contain credentials.
        argsJsonText = _tr("[浏览器操作参数已隐藏]");
        activityResultText = ok ? _tr("[浏览器操作结果已隐藏]") : String(errCode || "ACTION_FAILED");
    } else {
        try { argsJsonText = JSON.stringify(argsObj || ({})); } catch (e) {}
    }
    var targetLabel = [safeAppId, safeAction].filter(Boolean).join(" · ") || safeTool;
    if (ctx && ctx.aiOperationZone && typeof ctx.aiOperationZone.recordExternalAiAction === "function") {
        ctx.aiOperationZone.recordExternalAiAction(safeTool, targetLabel, {
            appId: safeAppId,
            action: safeAction,
            agent: safeAgent,
            ok: ok === true,
            argsText: argsJsonText,
            resultText: activityResultText
        });
    }
    if (ctx && ctx.memoryBridge && typeof ctx.memoryBridge.call === "function") {
        var detail = {
            app_id: safeAppId,
            action: safeAction,
            target: targetLabel
        };
        if (safeAgent.length > 0) detail.agent = safeAgent;
        ctx.memoryBridge.call("mcp.activity.record", {
            toolName: safeTool,
            outcome: ok === true ? "succeeded" : "failed",
            durationMs: Math.max(0, Date.now() - Number(startedAt || Date.now())),
            errorCode: ok === true ? null : (errCode || "ACTION_FAILED"),
            host: safeAppId || "MIPO",
            detail: detail
        });
    }
}

function handleAppsMcpCall(window, ctx, relayRequestId, message) {
    message = message || ({});
    var rpcId = message.id === undefined ? null : message.id;
    var callerAgent = String((message && message._mipoAgent) || "");
    var isLocalMcpCall = String(relayRequestId || "").indexOf("local-") === 0;
    var reply;
    var method = String(message.method || "");
    var parameters = message.params || ({});
    if (method === "tools/call" && parameters.name && String(parameters.name).indexOf("browser.") === 0) {
        var browserStartedAt = Date.now();
        var rawBrowserMethod = String(parameters.name);
        var browserToolName = rawBrowserMethod;
        var browserArgs = parameters.arguments || ({});
        if (rawBrowserMethod === "browser.action") {
            var actVal = String((browserArgs && browserArgs.action) || "").trim();
            if (!actVal) {
                reply = {jsonrpc: "2.0", id: rpcId, result: {content: [{type: "text", text: "INVALID_ARGUMENTS: browser.action requires action"}], isError: true}};
                ctx.memoryBridge.call("mcp.device.reply", {id: String(relayRequestId), reply: reply});
                return;
            }
            browserToolName = actVal.indexOf("browser.") === 0 ? actVal : ("browser." + actVal);
            browserArgs = (browserArgs && (browserArgs.args || browserArgs.arguments)) || ({});
        }
        if (window.aiControlStopped === true || window.aiControlPaused === true) {
            var pauseCode = window.aiControlStopped === true ? "AI_CONTROL_STOPPED" : "AI_CONTROL_PAUSED";
            var pauseMsg = pauseCode + ": " + (window.aiControlStopped === true
                ? _tr("用户已在 MIPO HUB 操作区停止 AI 操控。")
                : _tr("用户已在 MIPO HUB 操作区暂停 AI 操控。"));
            _recordSubAppMcpActivity(ctx, browserToolName, "mipo.chromium", browserToolName, callerAgent, browserStartedAt, false, pauseCode, browserArgs, pauseMsg);
            ctx.memoryBridge.call("mcp.device.reply", {
                id: String(relayRequestId),
                reply: {jsonrpc: "2.0", id: rpcId, result: {content: [{type: "text", text: pauseMsg}], isError: true}}
            });
            return;
        }
        if (!isLocalMcpCall && !window.signedIn) {
            var signedOutMsg = _tr("MIPO_SIGNED_OUT: MIPO 尚未登录，请直接向用户说明需要先在 MIPO 中登录账号后再执行浏览器控制，勿绕过 MIPO MCP。");
            _recordSubAppMcpActivity(ctx, browserToolName, "mipo.chromium", browserToolName, callerAgent, browserStartedAt, false, "MIPO_SIGNED_OUT", browserArgs, signedOutMsg);
            ctx.memoryBridge.call("mcp.device.reply", {
                id: String(relayRequestId),
                reply: {jsonrpc: "2.0", id: rpcId, result: {content: [{type: "text", text: signedOutMsg}], isError: true}}
            });
            return;
        }
        var browserInstalled = _isSubAppInstalled(ctx, "mipo.chromium");
        if (browserInstalled !== true) {
            ctx.memoryBridge.call("mcp.device.reply", {
                id: String(relayRequestId),
                reply: _subAppFallbackReply(rpcId, "mipo.chromium")
            });
            return;
        }
        if (ctx.appRegistry && typeof ctx.appRegistry.isAppActionAllowedForAgent === "function"
            && !ctx.appRegistry.isAppActionAllowedForAgent(callerAgent, "mipo.chromium", browserToolName)) {
            var bPerm = typeof ctx.appRegistry.appAiPermissionForAgent === "function"
                ? ctx.appRegistry.appAiPermissionForAgent(callerAgent, "mipo.chromium") : "deny";
            var bErr = bPerm === "deny" ? "APP_AI_DENIED" : "APP_AI_READ_ONLY";
            var bDenyMsg = bErr + ": mipo.chromium permission restricted in MIPO Agent Management.";
            _recordSubAppMcpActivity(ctx, browserToolName, "mipo.chromium", browserToolName, callerAgent, browserStartedAt, false, bErr, browserArgs, bDenyMsg);
            ctx.memoryBridge.call("mcp.device.reply", {
                id: String(relayRequestId),
                reply: {jsonrpc: "2.0", id: rpcId, result: {content: [{type: "text", text: bDenyMsg}], isError: true}}
            });
            return;
        }
        var targetBrowserRole = String((browserArgs && browserArgs.browser_role) || "ai").toLowerCase();
        var runBrowserCall = function(allowWakeRetry) {
            if (targetBrowserRole === "automation"
                && allowWakeRetry
                && ctx.appRegistry
                && typeof ctx.appRegistry.isQmlActionAppReady === "function"
                && !ctx.appRegistry.isQmlActionAppReady("mipo.chromium:automation")
                && typeof window.wakeBrowserAndRetryMcp === "function") {
                window.wakeBrowserAndRetryMcp(function() { runBrowserCall(false); }, "automation");
                return;
            }
            var bRes = ctx.appRegistry.invokeAppAction("mipo.chromium", browserToolName, browserArgs);
            if (bRes && bRes.ok === true) {
                var bText;
                try { bText = JSON.stringify(bRes.result === undefined ? null : bRes.result); }
                catch (e) { bText = String(bRes.result); }
                _recordSubAppMcpActivity(ctx, browserToolName, "mipo.chromium", browserToolName, callerAgent, browserStartedAt, true, null, browserArgs, bText);
                ctx.memoryBridge.call("mcp.device.reply", {
                    id: String(relayRequestId),
                    reply: {jsonrpc: "2.0", id: rpcId, result: {content: [{type: "text", text: bText}], isError: false}}
                });
                return;
            }
            var bCode = String((bRes && (bRes.errorCode || bRes.code)) || "ACTION_FAILED");
            if ((bCode === "APP_CONTROL_OFFLINE" || bCode === "APP_CONTROL_TIMEOUT")
                && allowWakeRetry
                && typeof window.wakeBrowserAndRetryMcp === "function") {
                window.wakeBrowserAndRetryMcp(function() { runBrowserCall(false); }, targetBrowserRole);
                return;
            }
            if (bCode === "APP_NOT_FOUND") {
                ctx.memoryBridge.call("mcp.device.reply", {
                    id: String(relayRequestId),
                    reply: _subAppFallbackReply(rpcId, "mipo.chromium")
                });
            } else {
                var bFailText = bCode + ": " + String((bRes && bRes.message) || _tr("应用操作失败"));
                _recordSubAppMcpActivity(ctx, browserToolName, "mipo.chromium", browserToolName, callerAgent, browserStartedAt, false, bCode, browserArgs, bFailText);
                ctx.memoryBridge.call("mcp.device.reply", {
                    id: String(relayRequestId),
                    reply: {jsonrpc: "2.0", id: rpcId, result: {content: [{type: "text", text: bFailText}], isError: true}}
                });
            }
        };
        runBrowserCall(true);
        return;
    }
    if (method === "tools/call" && parameters.name === "apps.capabilities") {
        var capArgs = parameters.arguments || ({});
        if (window.aiControlStopped === true || window.aiControlPaused === true) {
            var capPauseCode = window.aiControlStopped === true ? "AI_CONTROL_STOPPED" : "AI_CONTROL_PAUSED";
            ctx.memoryBridge.call("mcp.device.reply", {
                id: String(relayRequestId),
                reply: {jsonrpc: "2.0", id: rpcId, result: {content: [{type: "text", text: capPauseCode}], isError: true}}
            });
            return;
        }
        if (!isLocalMcpCall && !window.signedIn) {
            ctx.memoryBridge.call("mcp.device.reply", {
                id: String(relayRequestId),
                reply: {jsonrpc: "2.0", id: rpcId, result: {content: [{type: "text", text: _tr("MIPO_SIGNED_OUT: MIPO 尚未登录，请先登录后再查看子应用能力。")}], isError: true}}
            });
            return;
        }
        var wantCapAppId = String((capArgs && capArgs.app_id) || "").trim();
        var capApps = [];
        if (ctx.appRegistry && typeof ctx.appRegistry.listAppAiCapabilitiesForAgent === "function") {
            var capEntries = ctx.appRegistry.listAppAiCapabilitiesForAgent(callerAgent) || [];
            for (var ci = 0; ci < capEntries.length; ci++) {
                var ce = capEntries[ci];
                if (!ce || ce.installed !== true || ce.scope !== "apps") continue;
                var cid = String(ce.id || "");
                if (!cid || (wantCapAppId && cid !== wantCapAppId)) continue;
                var cPerm = String(ce.permission || "allow");
                if (cPerm === "deny") continue;
                var cActs = ce.actions || [];
                var outActs = [];
                for (var ai = 0; ai < cActs.length; ai++) {
                    var ca = cActs[ai];
                    if (!ca || !ca.id) continue;
                    var accessMode = String(ca.access || "write");
                    if (cPerm === "read_only" && accessMode !== "read") continue;
                    var paramsList = [];
                    var schemaObj = ca.input_schema || ({});
                    var propsObj = schemaObj.properties || ({});
                    var reqArr = schemaObj.required || [];
                    var reqMap = {};
                    for (var ri = 0; ri < reqArr.length; ri++) reqMap[String(reqArr[ri])] = true;
                    var propNames = Object.keys(propsObj).sort();
                    for (var pi = 0; pi < propNames.length; pi++) {
                        paramsList.push(reqMap[propNames[pi]] ? (propNames[pi] + "*") : propNames[pi]);
                    }
                    outActs.push({
                        id: String(ca.id),
                        access: accessMode,
                        params: paramsList
                    });
                }
                capApps.push({
                    app_id: cid,
                    name: String(ce.name || cid),
                    permission: cPerm,
                    actions: outActs
                });
            }
        }
        ctx.memoryBridge.call("mcp.device.reply", {
            id: String(relayRequestId),
            reply: {jsonrpc: "2.0", id: rpcId, result: {content: [{type: "text", text: JSON.stringify({apps: capApps})}], isError: false}}
        });
        return;
    }
    if (method === "tools/call" && parameters.name === "apps.invoke") {
        var startedAt = Date.now();
        var argumentsMap = parameters.arguments || ({});
        var appId = String((argumentsMap && argumentsMap.app_id) || "");
        var actionName = String((argumentsMap && argumentsMap.action) || "");
        var ok = false;
        var errCode = null;
        var summaryResultText = "";
        if (window.aiControlStopped === true || window.aiControlPaused === true) {
            errCode = window.aiControlStopped === true ? "AI_CONTROL_STOPPED" : "AI_CONTROL_PAUSED";
            summaryResultText = errCode + ": " + (window.aiControlStopped === true
                ? _tr("用户已在 MIPO HUB 操作区停止 AI 操控。")
                : _tr("用户已在 MIPO HUB 操作区暂停 AI 操控。"));
            reply = {jsonrpc: "2.0", id: rpcId, result: {content: [{type: "text", text: summaryResultText}], isError: true}};
        } else if (!isLocalMcpCall && !window.signedIn) {
            errCode = "MIPO_SIGNED_OUT";
            summaryResultText = _tr("MIPO_SIGNED_OUT: MIPO 尚未登录，请先登录后再操作子应用。");
            reply = {jsonrpc: "2.0", id: rpcId, result: {content: [{type: "text", text: summaryResultText}], isError: true}};
        } else if (!argumentsMap || typeof argumentsMap !== "object" || typeof argumentsMap.length === "number") {
            errCode = "INVALID_ARGUMENTS";
            summaryResultText = _tr("应用操作参数必须是对象");
            reply = {jsonrpc: "2.0", id: rpcId, result: {content: [{type: "text", text: summaryResultText}], isError: true}};
        } else if (_isSubAppInstalled(ctx, appId) === false) {
            ctx.memoryBridge.call("mcp.device.reply", {
                id: String(relayRequestId),
                reply: _subAppFallbackReply(rpcId, appId)
            });
            return;
        } else if (!ctx.appRegistry.isAppActionAllowedForAgent(callerAgent, appId, actionName)) {
            var appPerm = ctx.appRegistry.appAiPermissionForAgent(callerAgent, appId);
            var appActorLabel = callerAgent.length > 0 ? callerAgent : "AI";
            errCode = appPerm === "deny" ? "APP_AI_DENIED" : "APP_AI_READ_ONLY";
            summaryResultText = appPerm === "deny"
                ? (errCode + _tr(": 用户已在 MIPO Agent 管理中禁止 ") + appActorLabel + _tr(" 操控应用 ") + appId + _tr("。请直接将此原因告知用户，勿绕过 MIPO MCP；如需授权，请在 MIPO「Agent 管理 → 权限管理」中调整后重试。"))
                : (errCode + _tr(": 应用 ") + appId + _tr(" 对 ") + appActorLabel + _tr(" 当前处于「仅只读」权限，禁止执行写入操作：") + actionName + _tr("。请直接将此原因告知用户，勿绕过 MIPO MCP；如需授权，请在 MIPO「Agent 管理 → 权限管理」中调整后重试。"));
            reply = {jsonrpc: "2.0", id: rpcId, result: {content: [{type: "text", text: summaryResultText}], isError: true}};
        } else {
            var finishAppsInvoke = function(result) {
                if (result && result.ok === true) {
                    ok = true;
                    var textResult;
                    try { textResult = JSON.stringify(result.result === undefined ? null : result.result); }
                    catch (error) { textResult = String(result.result); }
                    summaryResultText = textResult;
                    reply = {jsonrpc: "2.0", id: rpcId, result: {content: [{type: "text", text: textResult}], isError: false}};
                } else {
                    errCode = String((result && (result.errorCode || result.code)) || "ACTION_FAILED");
                    if (errCode === "APP_NOT_FOUND") {
                        ctx.memoryBridge.call("mcp.device.reply", {
                            id: String(relayRequestId),
                            reply: _subAppFallbackReply(rpcId, appId)
                        });
                        return;
                    }
                    summaryResultText = errCode + ": " + String((result && result.message) || _tr("应用操作失败"));
                    reply = {jsonrpc: "2.0", id: rpcId, result: {content: [{type: "text", text: summaryResultText}], isError: true}};
                }
                _recordSubAppMcpActivity(ctx, "apps.invoke", appId, actionName, callerAgent, startedAt, ok, errCode, argumentsMap.arguments, summaryResultText);
                ctx.memoryBridge.call("mcp.device.reply", {id: String(relayRequestId), reply: reply});
            };
            var initialResult = ctx.appRegistry.invokeAppAction(appId, actionName, argumentsMap.arguments || ({}));
            var initErr = String((initialResult && (initialResult.errorCode || initialResult.code)) || "");
            if ((!initialResult || initialResult.ok !== true)
                && initErr === "APP_CONTROL_OFFLINE"
                && (appId === "mipo.chromium" || appId === "mipo.browser")
                && typeof window.wakeBrowserAndRetryMcp === "function") {
                window.wakeBrowserAndRetryMcp(function() {
                    finishAppsInvoke(ctx.appRegistry.invokeAppAction(appId, actionName, argumentsMap.arguments || ({})));
                });
                return;
            }
            finishAppsInvoke(initialResult);
            return;
        }
        _recordSubAppMcpActivity(ctx, "apps.invoke", appId, actionName, callerAgent, startedAt, ok, errCode, argumentsMap.arguments, summaryResultText);
    } else if (method === "remote_agent/call") {
        if (!window.signedIn) {
            reply = {jsonrpc: "2.0", id: rpcId, error: {code: -32001, message: _tr("目标电脑 MIPO 尚未登录")}};
        } else {
            var raRes = ctx.appRegistry.remoteAgentDispatch(String(parameters.action || ""), parameters.payload || ({}));
            reply = {jsonrpc: "2.0", id: rpcId, result: raRes};
        }
    } else {
        reply = {jsonrpc: "2.0", id: rpcId, error: {code: -32601, message: _tr("AI 工具仅允许操控 MIPO 软件内部已声明的沙箱操作")}};
    }
    ctx.memoryBridge.call("mcp.device.reply", {id: String(relayRequestId), reply: reply});
}

function applyStartupDefaultApp(window, ctx) {
    if (window.standaloneMode) return;
    if (window.startupDefaultApplied || window.onboardingGuideActive) return;
    window.startupDefaultApplied = true;
    if (window.forceMemoryHome) {
        if (window.activePage !== window.memoryRoute) window.selectRoute(window.memoryRoute);
        window.refreshMemory();
        return;
    }
    var defId = ctx.appRegistry.defaultAppId();
    if (defId && defId !== "mipo.memory" && window.appMarketOpen && window.isSubAppUnlocked(defId)) {
        var targetApp = ctx.appRegistry.appById(defId);
        if (targetApp && targetApp.id) {
            window.activeEmbeddedApp = targetApp;
            window.selectRoute("apps.view");
            ctx.workspacePages.prepareEmbeddedApp(targetApp);
            return;
        }
    }
    var startupPref = (ctx && ctx.themeManager && ctx.themeManager.startupPage) ? String(ctx.themeManager.startupPage) : "platform.home";
    if (startupPref === "mipo.memory") {
        if (window.activePage !== window.memoryRoute) window.selectRoute(window.memoryRoute);
        window.refreshMemory();
        return;
    }
    if (window.activePage !== "platform.home") window.selectRoute("platform.home");
    loadPageData(window, ctx, "platform.home", false);
}

function selectApp(window, app) {
    window.aiZoneOpen = false;
    if (app === "home") {
        window.returnEmbeddedApp = null;
        window.activeEmbeddedApp = null;
        window.selectRoute("platform.home");
        return;
    }
    if (app === "memory") {
        window.returnEmbeddedApp = null;
        window.activeEmbeddedApp = null;
    } else if (app !== "embedded") {
        if (window.activeApp === "embedded" && window.activeEmbeddedApp) {
            window.returnEmbeddedApp = window.activeEmbeddedApp;
        }
        window.activeEmbeddedApp = null;
    } else {
        window.returnEmbeddedApp = null;
    }
    if (app === "tasks") window.selectRoute(window.taskRoute);
    else if (app === "agents") window.selectRoute(window.agentRoute);
    else if (app === "market") {
        if (window.isOfflineEdition || !window.appMarketOpen) {
            if (!window.isOfflineEdition) window.notify(_tr("应用市场暂未向当前用户开放"));
            window.selectRoute(window.memoryRoute);
        } else {
            window.selectRoute("apps.market");
        }
    } else if (app === "skill_market") {
        if (window.isOfflineEdition) {
            window.selectRoute(window.memoryRoute);
        } else {
            window.selectRoute("skills.market");
        }
    } else if (app === "plugins") {
        if (typeof mipoCapabilities !== "undefined" && mipoCapabilities && !mipoCapabilities.hasPluginSystem) {
            window.selectRoute(window.memoryRoute);
        } else {
            window.selectRoute("plugins.center");
        }
    } else if (app === "automation") {
        if (typeof mipoCapabilities !== "undefined" && mipoCapabilities && !mipoCapabilities.hasAutomationSuite) {
            window.selectRoute(window.memoryRoute);
        } else {
            window.selectRoute("automation.approvals");
        }
    } else if (app === "admin") window.selectRoute(window.adminRoute);
    else if (app === "embedded" && window.activeEmbeddedApp) window.selectRoute("apps.view");
    else window.selectRoute(window.memoryRoute);
}

function openEmbeddedApp(window, ctx, appData) {
    if (!appData) return;
    if (String(appData.id || "") === "mipo.memory") {
        window.selectRoute(window.memoryRoute);
        return;
    }
    var unlocked = (typeof window.isSubAppUnlocked === "function")
        ? window.isSubAppUnlocked(appData.id)
        : (window.allowAppMarket || window.superAdmin);
    if (!unlocked) {
        if (!window.signedIn && typeof window.requireSignedInForAction === "function") {
            window.requireSignedInForAction(_tr("该付费子应用与账号绑定，请先登录已购买的 MIPO 账号。"));
            return;
        }
        window.notify(_tr("该付费子应用需当前账号购买或激活授权，正在前往「设置 → 授权管理」"));
        if (typeof window.openLicenseSettings === "function") window.openLicenseSettings();
        return;
    }
    var resolved = appData.id ? ctx.appRegistry.appById(String(appData.id)) : null;
    var target = (resolved && resolved.id) ? resolved : Object.assign({}, appData);
    if (target && target.enabled === false) {
        window.notify(_tr("应用「") + (target.name || target.id) + _tr("」已停用，请先在「设置 → 应用管理」中启用"));
        return;
    }
    window.aiZoneOpen = false;
    window.accountMenuOpen = false;
    window.notificationsOpen = false;
    ctx.windowChrome.closePopups();
    var existingEmbedded = (window.activeEmbeddedApp && window.activeEmbeddedApp.id)
        ? window.activeEmbeddedApp
        : ((window.returnEmbeddedApp && window.returnEmbeddedApp.id) ? window.returnEmbeddedApp : null);
    var existingId = existingEmbedded ? String(existingEmbedded.id || "") : "";
    if (existingId.length > 0 && existingId !== "mipo.memory"
        && ctx.appRegistry && typeof ctx.appRegistry.appById === "function") {
        var existingLive = ctx.appRegistry.appById(existingId);
        if (!existingLive || !existingLive.id || existingLive.enabled === false) {
            if (window.activeEmbeddedApp && String(window.activeEmbeddedApp.id || "") === existingId) {
                window.activeEmbeddedApp = null;
            }
            if (window.returnEmbeddedApp && String(window.returnEmbeddedApp.id || "") === existingId) {
                window.returnEmbeddedApp = null;
            }
            existingEmbedded = null;
            existingId = "";
        } else {
            existingEmbedded = existingLive;
        }
    }
    var targetId = String(target.id || "");
    var closedExistingName = "";
    if (existingId.length > 0 && existingId !== "mipo.memory" && existingId !== targetId) {
        closedExistingName = String((existingEmbedded && (existingEmbedded.name || existingEmbedded.id)) || existingId);
        if (ctx.appRegistry && typeof ctx.appRegistry.stopApp === "function") {
            ctx.appRegistry.stopApp(existingId);
        } else if (existingEmbedded && existingEmbedded.hasLocalWebServer === true
            && ctx.appRegistry && typeof ctx.appRegistry.stopLocalWebApp === "function") {
            ctx.appRegistry.stopLocalWebApp(existingId);
        }
        window.returnEmbeddedApp = null;
        window.activeEmbeddedApp = null;
    }
    // Also stop any other local-web sub-app still running inside the main window
    // (for example, one previously left running when navigating back to AI Memory).
    if (ctx.appRegistry && typeof ctx.appRegistry.listRunningApps === "function") {
        var runningList = ctx.appRegistry.listRunningApps();
        if (runningList && typeof runningList.length === "number") {
            for (var ri = 0; ri < runningList.length; ri++) {
                var runningItem = runningList[ri];
                var runningId = runningItem ? String(runningItem.appId || "") : "";
                if (runningItem && runningItem.localWebServer === true
                    && runningId.length > 0
                    && runningId !== "mipo.memory"
                    && runningId !== targetId
                    && runningId !== existingId) {
                    if (typeof ctx.appRegistry.stopApp === "function") {
                        ctx.appRegistry.stopApp(runningId);
                    } else if (typeof ctx.appRegistry.stopLocalWebApp === "function") {
                        ctx.appRegistry.stopLocalWebApp(runningId);
                    }
                    if (closedExistingName.length === 0) {
                        var stoppedInfo = typeof ctx.appRegistry.appById === "function" ? ctx.appRegistry.appById(runningId) : null;
                        closedExistingName = String((stoppedInfo && (stoppedInfo.name || stoppedInfo.id)) || runningId);
                    }
                }
            }
        }
    }
    window.returnEmbeddedApp = null;
    window.activeEmbeddedApp = target;
    window.selectRoute("apps.view");
    ctx.workspacePages.prepareEmbeddedApp(target);
    if (closedExistingName.length > 0) {
        var targetName = String(target.name || target.id || "");
        window.notify(_tr("已关闭应用内「") + closedExistingName + _tr("」，正在打开「") + targetName + "」");
    }
}

function launchStandaloneApp(window, ctx, appData, autoExternalFromEmbedded) {
    if (!appData || !appData.id) return;
    var unlocked = (typeof window.isSubAppUnlocked === "function")
        ? window.isSubAppUnlocked(appData.id)
        : (window.allowAppMarket || window.superAdmin);
    if (String(appData.id) !== "mipo.memory" && !unlocked) {
        if (!window.signedIn && typeof window.requireSignedInForAction === "function") {
            window.requireSignedInForAction(_tr("该付费子应用与账号绑定，请先登录已购买的 MIPO 账号。"));
            return;
        }
        window.notify(_tr("该付费子应用需当前账号购买或激活授权，正在前往「设置 → 授权管理」"));
        if (typeof window.openLicenseSettings === "function") window.openLicenseSettings();
        return;
    }
    var wasEmbedded = window.activeEmbeddedApp && String(window.activeEmbeddedApp.id || "") === String(appData.id || "");
    if (wasEmbedded && appData.hasLocalWebServer === true && typeof ctx.appRegistry.stopLocalWebApp === "function") {
        ctx.appRegistry.stopLocalWebApp(appData.id);
    }
    var res = ctx.appRegistry.launchStandaloneApp(appData.id);
    if (res && res.ok === true) {
        if (wasEmbedded) {
            window.activeEmbeddedApp = null;
            window.selectRoute("memory.graph");
            if (window.graphNodes.length === 0) window.refreshMemory();
        }
        if (window.returnEmbeddedApp && String(window.returnEmbeddedApp.id || "") === String(appData.id || "")) {
            window.returnEmbeddedApp = null;
        }
        if (autoExternalFromEmbedded && autoExternalFromEmbedded.id) {
            var existingName = autoExternalFromEmbedded.name || autoExternalFromEmbedded.id;
            var targetName = appData.name || appData.id;
            window.notify(res.alreadyRunning === true
                ? (_tr("应用内已打开「") + existingName + _tr("」，已切换至「") + targetName + _tr("」外部窗口"))
                : (_tr("应用内已打开「") + existingName + _tr("」，已在外部窗口打开「") + targetName + _tr("」")));
        } else {
            var modeLabel = (res.subApp === true || appData.standaloneShortcutCreated) ? _tr("独立子应用") : _tr("外部展示窗口");
            window.notify(res.alreadyRunning === true
                ? (_tr("已切换至") + modeLabel + "「" + (appData.name || appData.id) + "」")
                : (_tr("已在") + modeLabel + _tr("打开「") + (appData.name || appData.id) + "」"));
        }
    } else {
        window.notify((res && res.message) ? res.message : _tr("启动外部展示失败"));
    }
}

function submitSearch(window, value) {
    if (window.activeApp === "market") {
        window.marketSearchQuery = value;
        return;
    }
    if (window.activeApp === "skill_market") {
        window.skillMarketSearchQuery = value;
        return;
    }
    if (window.activeApp === "plugins") {
        window.pluginSearchQuery = value;
        return;
    }
    if (window.activeApp === "admin" || window.activeApp === "automation" || window.activeApp === "embedded") return;
    if (window.activePage === "memory.graph") {
        window.searchQuery = value;
        window.searchGraph(value);
        return;
    }
    if (window.activeApp === "tasks") {
        window.taskSearchQuery = value;
        window.selectRoute(window.taskRoute);
        window.loadTasks(true, 0);
        return;
    }
    if (window.activeApp === "agents") {
        window.searchQuery = value;
        return;
    }
    window.searchQuery = value;
    window.clearRecordSelection();
    window.selectRoute("memory.records");
    window.recordsPage = 0;
    window.loadRecords();
}

function selectRoute(window, route) {
    if (!route || route.length === 0) return;
    if (route === "settings:plugins") {
        route = "plugins.center";
    }
    if (route.indexOf("settings:") === 0) {
        window.settingsInitialSection = route.slice("settings:".length);
        route = "settings";
    }
    if (route === "memory.skills" || route === "agents.skills" || route === "skills.library") {
        if (window.isOfflineEdition) {
            route = "agents.skills";
        } else {
            route = "skills.market";
            if (typeof window.setSkillMarketTab === "function") window.setSkillMarketTab(4);
        }
    } else if (route === "memory.transfer") {
        route = "agents.transfer";
    } else if (route === "agents.connections") {
        route = "agents.mcp";
    } else if (route === "admin.automation_approvals") {
        route = "automation.approvals";
    } else if (route === "agents.models") {
        route = "automation.models";
    }
    if (route === "apps.market" && (window.isOfflineEdition || !window.appMarketOpen)) {
        route = window.memoryRoute;
    } else if (route === "plugins.center" && typeof mipoCapabilities !== "undefined" && mipoCapabilities && !mipoCapabilities.hasPluginSystem) {
        route = window.memoryRoute;
    } else if (route.indexOf("automation.") === 0 && typeof mipoCapabilities !== "undefined" && mipoCapabilities && !mipoCapabilities.hasAutomationSuite) {
        route = window.memoryRoute;
    }
    if (route !== window.activePage) window.errorText = "";
    if ((route === "memory.tasks" || route.indexOf("tasks.") === 0) && route !== window.activePage) window.tasksPage = 0;
    if (route !== "apps.view" && window.activeEmbeddedApp && window.activeEmbeddedApp.id) {
        if (route.indexOf("memory.") === 0) {
            window.activeEmbeddedApp = null;
            window.returnEmbeddedApp = null;
        } else {
            window.returnEmbeddedApp = window.activeEmbeddedApp;
            window.activeEmbeddedApp = null;
        }
    }
    if (route === "platform.home") {
        window.activeApp = "home";
    } else if (route.indexOf("memory.") === 0) {
        window.activeApp = "memory";
        window.memoryRoute = route;
        if (route === "memory.knowledge") window.knowledgeKind = "";
        else if (route === "memory.records") window.recordsKindFilter = "";
    } else if (route.indexOf("tasks.") === 0) {
        window.activeApp = "tasks";
        window.taskRoute = route;
    } else if (route.indexOf("agents.") === 0) {
        window.activeApp = "agents";
        window.agentRoute = route;
    } else if (route === "settings") {
        window.activeApp = "settings";
    } else if (route === "apps.market") {
        window.activeApp = "market";
    } else if (route === "skills.market") {
        window.activeApp = "skill_market";
    } else if (route === "plugins.center") {
        window.activeApp = "plugins";
    } else if (route.indexOf("automation.") === 0) {
        window.activeApp = "automation";
    } else if (route === "apps.view") {
        window.activeApp = "embedded";
    } else if (route.indexOf("admin.") === 0) {
        window.activeApp = "admin";
        window.adminRoute = route === "admin.apps" ? "admin.market" : route;
    }
    window.syncChromeSearchText();
    window.activePage = route;
}

function loadPageData(window, ctx, page, force) {
    var skipCache = force === true;
    window.beginPageTiming(page);
    if (page === "platform.home") {
        ctx.Qt.callLater(function() { window.notePageContent(page); });
        if (skipCache || !(window.hostResults && window.hostResults["mcp.local.info"])) {
            window.call("mcp.local.info", {});
        }
        if ((typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasPluginSystem)
            && (skipCache || !(window.hostResults && window.hostResults["plugins.list"]))) {
            window.call(window.signedIn ? "plugins.policies.sync" : "plugins.list", {});
        }
        var nowMs = Date.now();
        if (skipCache || (nowMs - _lastDetectAgentsAtMs) > 30000) {
            _lastDetectAgentsAtMs = nowMs;
            window.call("memory.detect_agents", {});
        }
        window.callTool("center.overview", {}, skipCache);
        window.callTool("center.agents", {}, skipCache);
        window.loadTasks(skipCache, 0, true);
        window.loadGraphTrend(skipCache);
        if (skipCache || (window.records && window.records.length === 0)) {
            window.loadRecords(0, skipCache);
        }
        return;
    }
    if (page === "apps.market") {
        ctx.workspacePages.refreshMarket(skipCache);
        return;
    }
    if (page === "skills.market") {
        ctx.workspacePages.refreshSkillMarket();
        if (skipCache || !window.skillsLoaded) window.loadSkills(skipCache, 0);
        if (window.signedIn) {
            window.callTool("center.store_skills", {}, skipCache);
        }
        return;
    }
    if (page === "plugins.center") {
        window.call(window.signedIn ? "plugins.policies.sync" : "plugins.list", {});
        ctx.Qt.callLater(function() { window.notePageContent(page); });
        return;
    }
    if (page === "settings") {
        if (skipCache || !(window.hostResults && window.hostResults["memory.info"])) {
            window.call("memory.info", {});
        }
        var targetSec = String(window.settingsInitialSection || "");
        if ((typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasPluginSystem)
            && (skipCache || !(window.hostResults && window.hostResults["plugins.list"]))) {
            window.call(window.signedIn ? "plugins.policies.sync" : "plugins.list", {});
        }
        if (skipCache || targetSec === "license" || targetSec === "security") {
            window.call("license.status", {});
            window.call("server.config.get", {});
        }
        return;
    }
    if (page === "agents.transfer") {
        window.call("memory.info", {});
        return;
    }
    if (page.indexOf("admin.") === 0) {
        if (window.signedIn && window.accountRole === "admin") ctx.workspacePages.refreshAdmin();
        return;
    }
    var hasCachedContent = !skipCache && ((page === "agents.skills" && window.skillsLoaded)
        || ((page === "memory.tasks" || (page.indexOf("tasks.") === 0 && page !== "tasks.branches" && page !== "tasks.summary")) && window.tasks.length > 0)
        || (page === "memory.translate" && window.pendingTranslation.length > 0)
        || (page === "memory.graph" && window.graphNodes.length > 0)
        || ((page === "memory.records" || page === "memory.knowledge" || page === "memory.evidence" || page === "memory.experience") && window.records.length > 0));
    if (hasCachedContent) ctx.Qt.callLater(function() { window.notePageContent(page); });
    if (page === "memory.overview") window.loadOverview(skipCache);
    else if (page === "memory.graph") window.loadGraphRecords(skipCache);
    else if (page === "memory.day") ctx.workspacePages.refreshDay();
    else if (page === "memory.records") { window.loadRecords(undefined, skipCache); window.callTool("memory.projects", {}, skipCache); }
    else if (page === "memory.knowledge" || page === "memory.evidence") { window.loadRecords(undefined, skipCache); window.loadReviews(); window.callTool("memory.projects", {}, skipCache); }
    else if (page === "memory.tasks") window.loadTasks(skipCache);
    else if (page === "memory.experience") window.loadRecords(undefined, skipCache);
    else if (page === "agents.skills") window.loadSkills(skipCache);
    else if (page === "memory.review") window.loadReviews();
    else if (page === "memory.translate") window.loadTranslation(window.translationPage, skipCache);
    else if (page === "tasks.branches") {
        ctx.workspacePages.refreshDevBranches();
        ctx.Qt.callLater(function() { window.notePageContent(page); });
    }
    else if (page === "tasks.summary") {
        ctx.workspacePages.refreshDevSummary();
        ctx.Qt.callLater(function() { window.notePageContent(page); });
    }
    else if (page.indexOf("tasks.") === 0) window.loadTasks(skipCache);
    else if (page.indexOf("agents.") === 0) {
        window.call("memory.info", {});
        window.call("mcp.local.info", {});
        if (window.signedIn) window.loadAgents();
    }
}
