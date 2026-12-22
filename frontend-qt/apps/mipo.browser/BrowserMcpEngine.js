.pragma library

var _activeContainerByRole = {};

function _tr(s) { return typeof qsTr === "function" ? qsTr(s) : s; }
function wrapUserExecuteScript(rawScript) {
    var src = String(rawScript || "").trim();
    var body = src.replace(/;+\s*$/, "");
    var stmtStartRe = /^(?:var|let|const|if|for|while|do|switch|try|return|throw|class|function\s+[A-Za-z_$])\b/;
    // Find top-level semicolons (depth === 0 outside quotes/comments) so IIFEs & nested blocks stay intact
    var depth = 0, quote = "", esc = false, lastSemi = -1;
    for (var i = 0; i < body.length; i++) {
        var ch = body.charAt(i);
        var nx = i + 1 < body.length ? body.charAt(i + 1) : "";
        if (quote) {
            if (esc) { esc = false; continue; }
            if (ch === "\\") { esc = true; continue; }
            if (ch === quote) quote = "";
            continue;
        }
        if (ch === "/" && nx === "/") {
            while (i < body.length && body.charAt(i) !== "\n") i++;
            continue;
        }
        if (ch === "/" && nx === "*") {
            i += 2;
            while (i + 1 < body.length && !(body.charAt(i) === "*" && body.charAt(i + 1) === "/")) i++;
            i++;
            continue;
        }
        if (ch === "'" || ch === '"' || ch === "`") { quote = ch; continue; }
        if (ch === "(" || ch === "{" || ch === "[") depth++;
        else if (ch === ")" || ch === "}" || ch === "]") depth = Math.max(0, depth - 1);
        else if (ch === ";" && depth === 0) lastSemi = i;
    }
    if (lastSemi < 0 && !stmtStartRe.test(body)) {
        return "var __r=(\n" + body + "\n);return __r===undefined?null:__r;";
    }
    if (lastSemi >= 0 && !/(?:^|[^\w$])return\b/.test(body)) {
        var head = body.slice(0, lastSemi + 1);
        var tail = body.slice(lastSemi + 1).trim();
        if (tail.length > 0 && !stmtStartRe.test(tail)) {
            return "var __r=(function(){\n" + head + "\nreturn (\n" + tail + "\n);\n})();return __r===undefined?null:__r;";
        }
    }
    return "var __r=(function(){\n" + src + "\n})();return __r===undefined?null:__r;";
}

function executeTool(ctx, relayRequestId, rpcId, toolName, args) {
    var b = ctx.browser;
    var tabsModel = ctx.tabsModel;
    relayRequestId = String(relayRequestId || "");
    args = args || ({});
    var startedAt = Date.now();
    b.lastAiActionText = b.describeMcpAction(toolName, args);
    b.lastAiActionAt = startedAt;
    var timeoutMs = (toolName === "browser.attach_file" || toolName === "browser.record_clip" || args.human === true) ? 60000 : 25000;
    var watchdog = b.createOneShot("McpWatchdog", timeoutMs);
    watchdog.triggered.connect(function() {
        b.failMcpCall(relayRequestId, rpcId, toolName, startedAt, "", {}, "MIPO_TIMEOUT", _tr("内置浏览器执行超时"));
    });
    var next = Object.assign({}, b.pendingMcpOps);
    next[relayRequestId] = { rpcId: rpcId, toolName: toolName, startedAt: startedAt, watchdog: watchdog };
    b.pendingMcpOps = next;
    watchdog.start();

    if (b.aiStopped) {
        b.failMcpCall(relayRequestId, rpcId, toolName, startedAt, "", {}, "MIPO_BROWSER_CONTROL_STOPPED", _tr("用户已终止本机 AI 浏览器控制。"));
        return;
    }
    if (b.aiPaused) {
        b.failMcpCall(relayRequestId, rpcId, toolName, startedAt, "", {}, "MIPO_BROWSER_CONTROL_PAUSED", _tr("用户已暂停 AI 浏览器控制，请在 MIPO 中恢复后重试。"));
        return;
    }

    if (toolName === "browser.list_tabs") {
        var winFilter = args.window_id ? String(args.window_id) : "";
        var listed = [];
        for (var i = 0; i < tabsModel.count; i++) {
            var obj = b.tabSnapshotObj(i);
            if (!winFilter || obj.window_id === winFilter) listed.push(obj);
        }
        b.completeMcpText(relayRequestId, rpcId, toolName, startedAt, "", {}, { tabs: listed, active_tab_id: b.activeTabId });
        return;
    }
    if (toolName === "browser.get_active_tab") {
        b.completeMcpText(relayRequestId, rpcId, toolName, startedAt, "", {}, { tab: b.activeTabObj() });
        return;
    }
    if (toolName === "browser.activate_tab") {
        var actId = String(args.tab_id || "");
        var actIdx = b.findTabIndex(actId);
        if (actIdx < 0 || (!b.aiSandboxMode && tabsModel.get(actIdx).aiGroup !== true)) {
            b.failMcpCall(relayRequestId, rpcId, toolName, startedAt, "", {}, "TAB_NOT_ALLOWED", _tr("AI 仅允许操作 AI 专属操作区内的标签页，不可切换用户个人标签页：") + actId);
            return;
        }
        if (b.aiSandboxMode) b.activateTab(actId);
        b.completeMcpText(relayRequestId, rpcId, toolName, startedAt, "", {}, { ok: true, tab: b.tabSnapshotObj(actIdx) });
        return;
    }
    if (toolName === "browser.close_tab") {
        var clsId = String(args.tab_id || b.resolveTargetTabId(args));
        var clsIdx = b.findTabIndex(clsId);
        if (clsIdx < 0 || (!b.aiSandboxMode && tabsModel.get(clsIdx).aiGroup !== true)) {
            b.failMcpCall(relayRequestId, rpcId, toolName, startedAt, "", {}, "TAB_NOT_ALLOWED", _tr("AI 仅允许关闭 AI 专属操作区内的标签页：") + clsId);
            return;
        }
        if (!b.closeTab(clsId)) {
            b.failMcpCall(relayRequestId, rpcId, toolName, startedAt, "", {}, "TAB_NOT_FOUND", _tr("找不到要关闭的标签页：") + clsId);
            return;
        }
        b.completeMcpText(relayRequestId, rpcId, toolName, startedAt, "", {}, { ok: true, active_tab_id: b.activeTabId, tab_count: tabsModel.count });
        return;
    }
    if (toolName === "browser.open_tab" || toolName === "browser.open_private_window") {
        var openUrl = args.url ? String(args.url) : "";
        var isPriv = toolName === "browser.open_private_window";
        var normTargetUrl = openUrl ? b.normalizeUrl(openUrl) : "";
        if (!isPriv && normTargetUrl.length > 0 && args.reuse_existing !== false) {
            var desiredPart = typeof b.effectivePartitionForNewTab === "function" ? String(b.effectivePartitionForNewTab() || "") : "";
            var targetHostNorm = b.hostOf(normTargetUrl);
            for (var ti = 0; ti < tabsModel.count; ti++) {
                var row = tabsModel.get(ti);
                if (!row || row.isBlank || row.isPrivate) continue;
                if (!b.aiSandboxMode && row.aiGroup !== true) continue;
                var rowPart = row.partition ? String(row.partition) : "";
                if (desiredPart.length > 0 && rowPart.length > 0 && rowPart !== desiredPart) continue;
                var rowNormUrl = b.normalizeUrl(String(row.url || ""));
                if (rowNormUrl === normTargetUrl) {
                    if (b.aiSandboxMode && args.active !== false) b.activateTab(row.tabId);
                    b.completeMcpText(relayRequestId, rpcId, toolName, startedAt, targetHostNorm, { url: openUrl }, Object.assign({ reused: true }, b.tabSnapshotObj(ti)));
                    return;
                }
            }
        }
        var winId = isPriv
            ? ("win_priv_" + (b.nextPrivateWinSeq++))
            : String(args.window_id || "win_ai");
        var reuseBlankId = (b.aiSandboxMode && tabsModel.count === 1 && tabsModel.get(0).isBlank && openUrl.length > 0)
            ? tabsModel.get(0).tabId
            : "";
        var createdId = "";
        if (reuseBlankId.length > 0) {
            createdId = reuseBlankId;
            b.navigateTab(createdId, openUrl);
        } else {
            createdId = b.createTab(openUrl, {
                windowId: winId,
                activate: b.aiSandboxMode ? (args.active !== false) : false,
                aiGroup: true,
                isPrivate: isPriv
            });
        }
        var h = openUrl ? b.hostOf(normTargetUrl) : "";
        if (!openUrl) {
            b.completeMcpText(relayRequestId, rpcId, toolName, startedAt, h, { url: openUrl }, { tab_id: createdId, window_id: winId, url: "", title: _tr("AI 沙箱标签页"), loading: false });
            return;
        }
        b.waitForTabLoad(createdId, 10000, function(res) {
            b.completeMcpText(relayRequestId, rpcId, toolName, startedAt, h, { url: openUrl }, res.tab || { tab_id: createdId, window_id: winId, url: normTargetUrl });
        });
        return;
    }
    if (toolName === "browser.navigate") {
        var navUrl = String(args.url || "").trim();
        if (!navUrl) { b.failMcpCall(relayRequestId, rpcId, toolName, startedAt, "", {}, "INVALID_ARGUMENTS", _tr("url 不能为空")); return; }
        var navTabId = b.resolveTargetTabId(args);
        if (b.findTabIndex(navTabId) < 0) {
            navTabId = b.createTab(navUrl, { activate: b.aiSandboxMode, aiGroup: true });
        } else {
            if (b.aiSandboxMode) b.activateTab(navTabId);
            b.navigateTab(navTabId, navUrl);
        }
        var navHost = b.hostOf(b.normalizeUrl(navUrl));
        b.waitForTabLoad(navTabId, 10000, function(res) {
            b.completeMcpText(relayRequestId, rpcId, toolName, startedAt, navHost, { url: navUrl }, res.tab || { tab_id: navTabId, url: b.normalizeUrl(navUrl) });
        });
        return;
    }

    var targetId = b.resolveTargetTabId(args);
    var targetIdx = b.findTabIndex(targetId);
    if (targetIdx < 0) {
        b.failMcpCall(relayRequestId, rpcId, toolName, startedAt, "", {}, "TAB_NOT_FOUND", _tr("找不到目标标签页"));
        return;
    }
    var targetUrl = tabsModel.get(targetIdx).url;
    var targetHost = b.hostOf(targetUrl);
    var view = b.webViewByTabId[targetId] || null;

    if (toolName === "browser.reload_tab") {
        if (b.webViewSupported) {
            if (!view) { b.failMcpCall(relayRequestId, rpcId, toolName, startedAt, targetHost, {}, "EMPTY_TAB", _tr("当前标签页尚未打开网页")); return; }
            view.reload();
            b.waitForTabLoad(targetId, 10000, function(res) {
                b.completeMcpText(relayRequestId, rpcId, toolName, startedAt, targetHost, { url: targetUrl }, res.tab || b.tabSnapshotObj(targetIdx));
            });
        } else {
            if (!targetUrl) { b.failMcpCall(relayRequestId, rpcId, toolName, startedAt, targetHost, {}, "EMPTY_TAB", _tr("当前标签页尚未打开网页")); return; }
            b.fetchLiteTab(targetId, targetUrl, false);
            b.completeMcpText(relayRequestId, rpcId, toolName, startedAt, targetHost, { url: targetUrl }, b.tabSnapshotObj(b.findTabIndex(targetId)));
        }
        return;
    }
    if (toolName === "browser.go_back") {
        b.goBackTab(targetId);
        b.completeMcpText(relayRequestId, rpcId, toolName, startedAt, targetHost, {}, { ok: true, can_go_back: b.tabSnapshotObj(b.findTabIndex(targetId)).can_go_back });
        return;
    }
    if (toolName === "browser.go_forward") {
        b.goForwardTab(targetId);
        b.completeMcpText(relayRequestId, rpcId, toolName, startedAt, targetHost, {}, { ok: true, can_go_forward: b.tabSnapshotObj(b.findTabIndex(targetId)).can_go_forward });
        return;
    }
    if (toolName === "browser.capture_screenshot" || toolName === "browser.screenshot") {
        if (targetId !== b.activeTabId) b.activateTab(targetId);
        if (!ctx.browserHelper) { b.failMcpCall(relayRequestId, rpcId, toolName, startedAt, targetHost, {}, "SCREENSHOT_UNAVAILABLE", _tr("截图桥接未就绪")); return; }
        var shotReqId = "shot_" + relayRequestId;
        var nextHandlers = Object.assign({}, b.pendingShotHandlers);
        nextHandlers[shotReqId] = function(ok, b64, err) {
            if (ok && b64) b.completeMcpImage(relayRequestId, rpcId, toolName, startedAt, targetHost, { url: targetUrl }, b64, _tr("已截取内置浏览器画面：") + (targetUrl || _tr("新标签页")));
            else b.failMcpCall(relayRequestId, rpcId, toolName, startedAt, targetHost, {}, "SCREENSHOT_FAILED", err || _tr("截图失败"));
        };
        b.pendingShotHandlers = nextHandlers;
        var shotTimer = b.createOneShot("ShotDelayTimer", 600);
        shotTimer.triggered.connect(function() {
            shotTimer.destroy();
            if (!b.pendingMcpOps[relayRequestId]) return;
            var pt = ctx.webViewport.mapToItem(null, 0, 0);
            ctx.browserHelper.captureViewport(ctx.appWindow, shotReqId, pt.x, pt.y, ctx.webViewport.width, ctx.webViewport.height);
        });
        shotTimer.start();
        return;
    }

    if (toolName === "browser.set_profile_container") {
        var roleKey = String(b.browserInstanceRole || "ai");
        var cid = String(args.container_id || "default");
        var state = {
            container_id: cid,
            platform: String(args.platform || ""),
            proxy_profile: String(args.proxy_profile || ""),
            browser_role: roleKey,
            bound_at: Date.now()
        };
        _activeContainerByRole[roleKey] = state;
        if (roleKey === "automation" && b.hasOwnProperty("activeAccountPartition")) {
            b.activeAccountPartition = "mipo_auto_" + cid;
        }
        b.completeMcpText(relayRequestId, rpcId, toolName, startedAt, targetHost, state, Object.assign({ ok: true }, state));
        return;
    }

    if (!b.webViewSupported) {
        executeLiteTool(b, tabsModel, targetId, targetIdx, targetUrl, targetHost, relayRequestId, rpcId, toolName, args, startedAt);
        return;
    }

    if (!view || tabsModel.get(targetIdx).isBlank) {
        b.failMcpCall(relayRequestId, rpcId, toolName, startedAt, targetHost, {}, "EMPTY_TAB", _tr("当前标签页为空白页，请先使用 browser.open_tab 或 browser.navigate 打开网页"));
        return;
    }

    executeWebViewTool(ctx, b, view, targetId, targetHost, targetUrl, relayRequestId, rpcId, toolName, args, startedAt);
}

function executeLiteTool(b, tabsModel, targetId, targetIdx, targetUrl, targetHost, relayRequestId, rpcId, toolName, args, startedAt) {
    if (toolName === "browser.read_console") {
        var lcLimit = Math.min(200, Math.max(1, Number(args.limit || 50)));
        b.completeMcpText(relayRequestId, rpcId, toolName, startedAt, targetHost, {}, { entries: (b.consoleEntries || []).slice(-lcLimit) });
        return;
    }
    if (toolName === "browser.read_network") {
        var lnFilter = String(args.url_filter || "");
        var lnLimit = Math.min(200, Math.max(1, Number(args.limit || 50)));
        var lnList = (b.networkEntries || []).filter(function(r) { return !lnFilter || String(r.url || "").indexOf(lnFilter) >= 0; });
        b.completeMcpText(relayRequestId, rpcId, toolName, startedAt, targetHost, {}, { entries: lnList.slice(-lnLimit) });
        return;
    }
    if (tabsModel.get(targetIdx).isBlank || !b.litePagesByTabId[targetId]) {
        b.failMcpCall(relayRequestId, rpcId, toolName, startedAt, targetHost, {}, "EMPTY_TAB", _tr("当前标签页为空白页，请先使用 browser.open_tab 或 browser.navigate 打开网页"));
        return;
    }
    var litePage = b.litePagesByTabId[targetId];
    if (toolName === "browser.read_page") {
        var lmChars = Number(args.max_chars || 4000);
        var cleanLite = String(litePage.plainText || "").replace(/[ \t]+/g, " ").replace(/\n{3,}/g, "\n\n").trim();
        b.completeMcpText(relayRequestId, rpcId, toolName, startedAt, targetHost, { url: targetUrl }, {
            url: litePage.url, title: litePage.title, status: litePage.statusCode, text: cleanLite.slice(0, lmChars), truncated: cleanLite.length > lmChars
        });
        return;
    }
    if (toolName === "browser.get_page_snapshot" || toolName === "browser.snapshot_dom") {
        var lMaxEls = Number(args.max_elements || 60);
        var lMaxText = args.max_text_chars !== undefined ? Math.max(0, Number(args.max_text_chars)) : 1500;
        var snapEls = (litePage.links || []).slice(0, lMaxEls).map(function(lk) {
            return { ref: lk.ref, tag: "a", role: "link", text: lk.text, href: lk.href };
        });
        var prevTxt = String(litePage.plainText || "").replace(/\s+/g, " ").trim().slice(0, lMaxText);
        var liteSig = String(litePage.url || "") + "|" + String(litePage.title || "") + "|" + prevTxt.length + "|" + snapEls.length;
        b._liteSnapSigByTab = b._liteSnapSigByTab || ({});
        if (args.force !== true && b._liteSnapSigByTab[targetId] === liteSig) {
            b.completeMcpText(relayRequestId, rpcId, toolName, startedAt, targetHost, { url: targetUrl }, {
                url: litePage.url, title: litePage.title, unchanged: true, elements_count: snapEls.length, mode: "http_lite",
                note: "Page unchanged since last snapshot; pass force:true for full DOM"
            });
            return;
        }
        b._liteSnapSigByTab[targetId] = liteSig;
        b.completeMcpText(relayRequestId, rpcId, toolName, startedAt, targetHost, { url: targetUrl }, {
            url: litePage.url, title: litePage.title, mode: "http_lite",
            text_preview: prevTxt, elements: snapEls
        });
        return;
    }
    if (toolName === "browser.find_elements") {
        var lq = String(args.query || args.selector || "").toLowerCase();
        var hits = (litePage.links || []).filter(function(lk) {
            return !lq || lk.text.toLowerCase().indexOf(lq) >= 0 || lk.href.toLowerCase().indexOf(lq) >= 0;
        }).map(function(lk) { return { ref: lk.ref, tag: "a", text: lk.text, href: lk.href }; });
        b.completeMcpText(relayRequestId, rpcId, toolName, startedAt, targetHost, { query: lq }, { elements: hits });
        return;
    }
    if (toolName === "browser.element_click" || toolName === "browser.click") {
        var clickRef = String(args.ref || "");
        var clickSel = String(args.selector || "").toLowerCase();
        var matchedLink = null;
        var lks = litePage.links || [];
        for (var li = 0; li < lks.length; li++) {
            if ((clickRef && lks[li].ref === clickRef) || (clickSel && (lks[li].text.toLowerCase().indexOf(clickSel) >= 0 || lks[li].href.toLowerCase().indexOf(clickSel) >= 0))) {
                matchedLink = lks[li];
                break;
            }
        }
        if (matchedLink) {
            b.fetchLiteTab(targetId, matchedLink.href, true);
            b.completeMcpText(relayRequestId, rpcId, toolName, startedAt, b.hostOf(matchedLink.href), { target: matchedLink.href }, { ok: true, navigated_to: matchedLink.href, tab: b.tabSnapshotObj(b.findTabIndex(targetId)) });
        } else {
            b.failMcpCall(relayRequestId, rpcId, toolName, startedAt, targetHost, { target: clickRef || clickSel }, "LINK_NOT_FOUND", _tr("轻量视图中未找到可跳转链接，请使用 browser.navigate 直接访问目标 URL"));
        }
        return;
    }
    b.failMcpCall(relayRequestId, rpcId, toolName, startedAt, targetHost, {}, "INTERACTION_NOT_SUPPORTED_IN_LITE", _tr("当前跨平台轻量浏览模式支持打开/读取/链接跳转/截图，暂不支持页面脚本表单填写：") + toolName);
}

function executeWebViewTool(ctx, b, view, targetId, targetHost, targetUrl, relayRequestId, rpcId, toolName, args, startedAt) {
    function runOrFail(js, detailObj, errCode) {
        b.runViewScript(view, js, function(res) {
            if (!res.ok) b.failMcpCall(relayRequestId, rpcId, toolName, startedAt, targetHost, detailObj, errCode || "JS_ERROR", res.error);
            else b.completeMcpText(relayRequestId, rpcId, toolName, startedAt, targetHost, detailObj, res.value);
        });
    }
    function runAction(js, detailObj, errCode) {
        b.runViewScript(view, js, function(res) {
            if (!res.ok || (res.value && res.value.ok === false))
                b.failMcpCall(relayRequestId, rpcId, toolName, startedAt, targetHost, detailObj, errCode, (res.value && res.value.error) || res.error);
            else b.completeMcpText(relayRequestId, rpcId, toolName, startedAt, targetHost, detailObj, res.value);
        });
    }

    if (toolName === "browser.get_page_snapshot" || toolName === "browser.snapshot_dom") {
        var snapOpts = {
            max_elements: args.max_elements !== undefined ? Math.round(Number(args.max_elements)) : 60,
            max_text_chars: args.max_text_chars !== undefined ? Math.round(Number(args.max_text_chars)) : 1500,
            include_rect: args.include_rect === true,
            force: args.force === true
        };
        runOrFail("return window.__mipo.snapshot(" + JSON.stringify(snapOpts) + ");", { url: targetUrl }, "JS_ERROR");
        return;
    }
    if (toolName === "browser.read_page") {
        var rpSel = args.selector ? String(args.selector) : "";
        var rpChars = args.max_chars !== undefined ? Math.round(Number(args.max_chars)) : 4000;
        runOrFail("return window.__mipo.readPage(" + JSON.stringify(rpSel) + "," + rpChars + ");", { url: targetUrl }, "JS_ERROR");
        return;
    }
    if (toolName === "browser.find_elements") {
        runOrFail("return window.__mipo.findElements(" + JSON.stringify(String(args.query || "")) + "," + JSON.stringify(String(args.selector || "")) + ");", { query: String(args.query || args.selector || "") }, "JS_ERROR");
        return;
    }
    if (toolName === "browser.element_click" || toolName === "browser.click") {
        var cX = args.x !== undefined ? Number(args.x) : null;
        var cY = args.y !== undefined ? Number(args.y) : null;
        if (args.human === true) {
            var prepJs = "return window.__mipo.prepareHumanPoint(" + JSON.stringify(String(args.ref || "")) + "," + JSON.stringify(String(args.selector || "")) + "," + JSON.stringify(cX) + "," + JSON.stringify(cY) + ");";
            b.runViewScript(view, prepJs, function(prepRes) {
                if (!prepRes.ok || !prepRes.value || prepRes.value.ok === false) {
                    b.failMcpCall(relayRequestId, rpcId, toolName, startedAt, targetHost, { target: String(args.ref || args.selector || "") }, "CLICK_FAILED", (prepRes.value && prepRes.value.error) || prepRes.error);
                    return;
                }
                var pt = prepRes.value;
                var waitMs = Math.max(120, Math.min(600, Number(pt.delayMs || 220)));
                var dwell = b.createOneShot("HumanClickDwell", waitMs);
                dwell.triggered.connect(function() {
                    dwell.destroy();
                    if (!b.pendingMcpOps[relayRequestId]) return;
                    if (ctx.browserHelper && typeof ctx.browserHelper.dispatchNativeHumanInput === "function") {
                        var nat = ctx.browserHelper.dispatchNativeHumanInput(ctx.appWindow, "click", Number(pt.x), Number(pt.y), { clickCount: Number(args.click_count || 1) });
                        if (nat && nat.ok === true && nat.nativeTrusted === true) {
                            b.completeMcpText(relayRequestId, rpcId, toolName, startedAt, targetHost, { target: String(args.ref || args.selector || "") }, { ok: true, human: true, nativeTrusted: true, x: pt.x, y: pt.y, tag: pt.tag });
                            return;
                        }
                    }
                    runAction("return window.__mipo.click(" + JSON.stringify(String(args.ref || "")) + "," + JSON.stringify(String(args.selector || "")) + "," + JSON.stringify(pt.x) + "," + JSON.stringify(pt.y) + ");", { target: String(args.ref || args.selector || "") }, "CLICK_FAILED");
                });
                dwell.start();
            });
            return;
        }
        runAction("return window.__mipo.click(" + JSON.stringify(String(args.ref || "")) + "," + JSON.stringify(String(args.selector || "")) + "," + JSON.stringify(cX) + "," + JSON.stringify(cY) + ");", { target: String(args.ref || args.selector || "") }, "CLICK_FAILED");
        return;
    }
    if (toolName === "browser.element_fill") {
        if (args.human === true) {
            var fillText = String(args.value || "");
            var fillRef = String(args.ref || "");
            var fillSel = String(args.selector || "");
            var chunks = [];
            for (var fi = 0; fi < fillText.length; fi += 3) chunks.push(fillText.slice(fi, fi + 3));
            if (chunks.length === 0) chunks.push("");
            var fPos = 0;
            function stepFill() {
                if (!b.pendingMcpOps[relayRequestId]) return;
                var piece = chunks[fPos];
                var js = "return window.__mipo.humanTypeChunk(" + JSON.stringify(piece) + "," + JSON.stringify(fillRef) + "," + JSON.stringify(fillSel) + "," + JSON.stringify(fPos === 0) + ",false);";
                b.runViewScript(view, js, function(res) {
                    if (!res.ok || (res.value && res.value.ok === false)) {
                        b.failMcpCall(relayRequestId, rpcId, toolName, startedAt, targetHost, { target: fillRef || fillSel }, "FILL_FAILED", (res.value && res.value.error) || res.error);
                        return;
                    }
                    fPos += 1;
                    if (fPos >= chunks.length) {
                        b.completeMcpText(relayRequestId, rpcId, toolName, startedAt, targetHost, { target: fillRef || fillSel, characters: fillText.length }, { ok: true, human: true, characters: fillText.length });
                    } else {
                        var jitter = 55 + Math.floor(Math.random() * 85);
                        var tmr = b.createOneShot("HumanFillStep", jitter);
                        tmr.triggered.connect(function() { tmr.destroy(); stepFill(); });
                        tmr.start();
                    }
                });
            }
            stepFill();
            return;
        }
        runAction("return window.__mipo.fill(" + JSON.stringify(String(args.ref || "")) + "," + JSON.stringify(String(args.selector || "")) + "," + JSON.stringify(String(args.value || "")) + ");", { target: String(args.ref || args.selector || ""), characters: String(args.value || "").length }, "FILL_FAILED");
        return;
    }
    if (toolName === "browser.type") {
        if (args.human === true) {
            var tText = String(args.text || "");
            var tRef = String(args.ref || "");
            var tSel = String(args.selector || "");
            var tSub = args.submit === true;
            var tChunks = [];
            for (var ti = 0; ti < tText.length; ti += 2) tChunks.push(tText.slice(ti, ti + 2));
            if (tChunks.length === 0) tChunks.push("");
            var tPos = 0;
            function stepType() {
                if (!b.pendingMcpOps[relayRequestId]) return;
                var isLast = tPos === tChunks.length - 1;
                var js = "return window.__mipo.humanTypeChunk(" + JSON.stringify(tChunks[tPos]) + "," + JSON.stringify(tRef) + "," + JSON.stringify(tSel) + "," + JSON.stringify(args.clear_first === true && tPos === 0) + "," + JSON.stringify(isLast && tSub) + ");";
                b.runViewScript(view, js, function(res) {
                    if (!res.ok || (res.value && res.value.ok === false)) {
                        b.failMcpCall(relayRequestId, rpcId, toolName, startedAt, targetHost, { target: tRef || tSel }, "TYPE_FAILED", (res.value && res.value.error) || res.error);
                        return;
                    }
                    tPos += 1;
                    if (tPos >= tChunks.length) {
                        b.completeMcpText(relayRequestId, rpcId, toolName, startedAt, targetHost, { target: tRef || tSel, characters: tText.length }, { ok: true, human: true, typed: tText.length, submitted: tSub });
                    } else {
                        var jitter = 50 + Math.floor(Math.random() * 90);
                        var tmr = b.createOneShot("HumanTypeStep", jitter);
                        tmr.triggered.connect(function() { tmr.destroy(); stepType(); });
                        tmr.start();
                    }
                });
            }
            stepType();
            return;
        }
        runAction("return window.__mipo.typeText(" + JSON.stringify(String(args.text || "")) + "," + JSON.stringify(String(args.ref || "")) + "," + JSON.stringify(String(args.selector || "")) + "," + JSON.stringify(args.submit === true) + ");", { target: String(args.ref || args.selector || ""), characters: String(args.text || "").length }, "TYPE_FAILED");
        return;
    }
    if (toolName === "browser.element_select") {
        var slVal = args.value !== undefined ? JSON.stringify(String(args.value)) : "undefined";
        var slLbl = args.label !== undefined ? JSON.stringify(String(args.label)) : "undefined";
        runAction("return window.__mipo.selectOption(" + JSON.stringify(String(args.ref || "")) + "," + JSON.stringify(String(args.selector || "")) + "," + slVal + "," + slLbl + ");", { target: String(args.ref || args.selector || "") }, "SELECT_FAILED");
        return;
    }
    if (toolName === "browser.press_key") {
        runAction("return window.__mipo.pressKey(" + JSON.stringify(String(args.key || "Enter")) + "," + JSON.stringify(String(args.ref || "")) + "," + JSON.stringify(String(args.selector || "")) + "," + JSON.stringify(args.modifiers || []) + ");", { key: String(args.key || "") }, "KEY_FAILED");
        return;
    }
    if (toolName === "browser.scroll") {
        var scAmt = args.amount !== undefined ? Number(args.amount) : 500;
        var scX = args.x !== undefined ? Number(args.x) : null;
        var scY = args.y !== undefined ? Number(args.y) : null;
        if (args.human === true) {
            runOrFail("return window.__mipo.humanScroll(" + JSON.stringify(String(args.direction || "down")) + "," + JSON.stringify(scAmt) + "," + JSON.stringify(String(args.ref || "")) + "," + JSON.stringify(String(args.selector || "")) + ");", { direction: String(args.direction || "down"), human: true }, "SCROLL_FAILED");
            return;
        }
        runOrFail("return window.__mipo.scroll(" + JSON.stringify(String(args.direction || "down")) + "," + JSON.stringify(scAmt) + "," + JSON.stringify(scX) + "," + JSON.stringify(scY) + "," + JSON.stringify(String(args.ref || "")) + "," + JSON.stringify(String(args.selector || "")) + ");", { direction: String(args.direction || "down") }, "SCROLL_FAILED");
        return;
    }
    if (toolName === "browser.detect_gate") {
        runOrFail("return window.__mipo.detectGate();", { url: targetUrl }, "GATE_CHECK_FAILED");
        return;
    }
    if (toolName === "browser.extract_structured") {
        runOrFail("return window.__mipo.extractStructured(" + JSON.stringify(args.selectors || ({})) + ");", { url: targetUrl }, "EXTRACT_FAILED");
        return;
    }
    if (toolName === "browser.record_clip") {
        if (!ctx.browserHelper) { b.failMcpCall(relayRequestId, rpcId, toolName, startedAt, targetHost, {}, "SCREENSHOT_UNAVAILABLE", _tr("截图桥接未就绪")); return; }
        if (targetId !== b.activeTabId) b.activateTab(targetId);
        var steps = Math.max(2, Math.min(12, Math.round(Number(args.steps || 5))));
        var scrollPx = Math.max(80, Math.min(1200, Math.round(Number(args.scroll_px || 320))));
        var intervalMs = Math.max(220, Math.min(1500, Math.round(Number(args.interval_ms || 420))));
        var frames = [];
        var curStep = 0;
        function captureStep() {
            if (!b.pendingMcpOps[relayRequestId]) return;
            var shotReqId = "clip_" + relayRequestId + "_" + curStep;
            var nextHandlers = Object.assign({}, b.pendingShotHandlers);
            nextHandlers[shotReqId] = function(ok, b64, err) {
                if (ok && b64) frames.push({ step: curStep, pngBase64: b64 });
                curStep += 1;
                if (curStep >= steps) {
                    b.completeMcpText(relayRequestId, rpcId, toolName, startedAt, targetHost, { steps: steps }, { ok: frames.length > 0, frameCount: frames.length, frames: frames });
                    return;
                }
                b.runViewScript(view, "return window.__mipo.humanScroll('down'," + scrollPx + ",'','');", function() {
                    var tmr = b.createOneShot("ClipStepTimer", intervalMs);
                    tmr.triggered.connect(function() { tmr.destroy(); captureStep(); });
                    tmr.start();
                });
            };
            b.pendingShotHandlers = nextHandlers;
            var pt = ctx.webViewport.mapToItem(null, 0, 0);
            ctx.browserHelper.captureViewport(ctx.appWindow, shotReqId, pt.x, pt.y, ctx.webViewport.width, ctx.webViewport.height);
        }
        captureStep();
        return;
    }
    if (toolName === "browser.attach_file") {
        if (!ctx.browserHelper || typeof ctx.browserHelper.readApprovedMediaChunk !== "function") {
            b.failMcpCall(relayRequestId, rpcId, toolName, startedAt, targetHost, {}, "ATTACH_UNAVAILABLE", _tr("白名单媒体桥接未就绪"));
            return;
        }
        var filePath = String(args.file_path || "").trim();
        if (!filePath) { b.failMcpCall(relayRequestId, rpcId, toolName, startedAt, targetHost, {}, "INVALID_ARGUMENTS", _tr("file_path 不能为空")); return; }
        var first = ctx.browserHelper.readApprovedMediaChunk(filePath, 0, 512 * 1024);
        if (!first || first.ok !== true) {
            b.failMcpCall(relayRequestId, rpcId, toolName, startedAt, targetHost, { file_path: filePath }, "FILE_NOT_ALLOWED", String((first && first.error) || _tr("不允许读取该文件路径")));
            return;
        }
        var uid = "u_" + relayRequestId;
        var aRef = String(args.ref || "");
        var aSel = String(args.selector || "input[type=\"file\"]");
        var aAppend = args.append === true;
        b.runViewScript(view, "return window.__mipo.attachFileBegin(" + JSON.stringify(uid) + "," + JSON.stringify(String(first.fileName || "media.bin")) + "," + JSON.stringify(String(first.mimeType || "application/octet-stream")) + ");", function(beginRes) {
            if (!beginRes.ok) {
                b.failMcpCall(relayRequestId, rpcId, toolName, startedAt, targetHost, {}, "ATTACH_FAILED", beginRes.error);
                return;
            }
            var curChunk = first;
            function sendNextChunk() {
                if (!b.pendingMcpOps[relayRequestId]) return;
                b.runViewScript(view, "return window.__mipo.attachFileAppend(" + JSON.stringify(uid) + "," + JSON.stringify(String(curChunk.base64 || "")) + ");", function(apRes) {
                    if (!apRes.ok || (apRes.value && apRes.value.ok === false)) {
                        b.failMcpCall(relayRequestId, rpcId, toolName, startedAt, targetHost, {}, "ATTACH_FAILED", (apRes.value && apRes.value.error) || apRes.error);
                        return;
                    }
                    if (curChunk.eof === true) {
                        b.runViewScript(view, "return window.__mipo.attachFileCommit(" + JSON.stringify(uid) + "," + JSON.stringify(aRef) + "," + JSON.stringify(aSel) + "," + JSON.stringify(aAppend) + ");", function(cmRes) {
                            if (!cmRes.ok || (cmRes.value && cmRes.value.ok === false)) {
                                b.failMcpCall(relayRequestId, rpcId, toolName, startedAt, targetHost, {}, "ATTACH_FAILED", (cmRes.value && cmRes.value.error) || cmRes.error);
                            } else {
                                b.completeMcpText(relayRequestId, rpcId, toolName, startedAt, targetHost, { file_path: filePath }, cmRes.value);
                            }
                        });
                        return;
                    }
                    curChunk = ctx.browserHelper.readApprovedMediaChunk(filePath, Number(curChunk.nextOffset || 0), 512 * 1024);
                    if (!curChunk || curChunk.ok !== true) {
                        b.failMcpCall(relayRequestId, rpcId, toolName, startedAt, targetHost, {}, "ATTACH_FAILED", String((curChunk && curChunk.error) || _tr("分块读取失败")));
                        return;
                    }
                    sendNextChunk();
                });
            }
            sendNextChunk();
        });
        return;
    }
    if (toolName === "browser.wait_for") {
        var wfSel = String(args.selector || "");
        var wfTxt = String(args.text || "");
        var wfTimeout = Math.min(20000, Math.max(200, Number(args.timeout_ms || 8000)));
        var wfDeadline = Date.now() + wfTimeout;
        function pollWait() {
            if (!b.pendingMcpOps[relayRequestId]) return;
            var checkJs = "var s=" + JSON.stringify(wfSel) + ",t=" + JSON.stringify(wfTxt) + ";var selOk=!s||Boolean(document.querySelector(s));var txtOk=!t||String((document.body&&document.body.innerText)||'').indexOf(t)>=0;return {matched:selOk&&txtOk,url:location.href,title:document.title};";
            b.runViewScript(view, checkJs, function(res) {
                if (res.ok && res.value && res.value.matched) b.completeMcpText(relayRequestId, rpcId, toolName, startedAt, targetHost, { query: wfSel || wfTxt }, res.value);
                else if (Date.now() >= wfDeadline) b.failMcpCall(relayRequestId, rpcId, toolName, startedAt, targetHost, { query: wfSel || wfTxt }, "WAIT_TIMEOUT", _tr("等待页面元素/文本超时"));
                else {
                    var t = b.createOneShot("WaitForPoll", 250);
                    t.triggered.connect(function() { t.destroy(); pollWait(); });
                    t.start();
                }
            });
        }
        pollWait();
        return;
    }
    if (toolName === "browser.execute_script") {
        var userScript = String(args.script || "");
        if (!userScript.trim()) { b.failMcpCall(relayRequestId, rpcId, toolName, startedAt, targetHost, {}, "INVALID_ARGUMENTS", _tr("script 不能为空")); return; }
        b.runViewScript(view, wrapUserExecuteScript(userScript), function(res) {
            if (!res.ok) b.failMcpCall(relayRequestId, rpcId, toolName, startedAt, targetHost, {}, "JS_ERROR", res.error);
            else b.completeMcpText(relayRequestId, rpcId, toolName, startedAt, targetHost, {}, { ok: true, result: res.value });
        });
        return;
    }
    if (toolName === "browser.read_console") {
        var cLimit = Math.min(200, Math.max(1, Number(args.limit || 50)));
        runOrFail("var list=window.__mipo.consoleLogs;var lvl=" + JSON.stringify(String(args.level || "")) + ";if(lvl)list=list.filter(function(i){return i.level===lvl;});return {entries:list.slice(-" + Math.round(cLimit) + ")};", {}, "JS_ERROR");
        return;
    }
    if (toolName === "browser.read_network") {
        var nLimit = Math.min(200, Math.max(1, Number(args.limit || 50)));
        runOrFail("var f=" + JSON.stringify(String(args.url_filter || "")) + ";var list=window.__mipo.networkLogs;if(f)list=list.filter(function(r){return r.url.indexOf(f)>=0;});return {entries:list.slice(-" + Math.round(nLimit) + ").map(function(r){return {request_id:r.request_id,method:r.method,url:r.url,status:r.status,ok:r.ok,duration_ms:r.duration_ms,started_at:r.started_at,error:r.error};})};", {}, "JS_ERROR");
        return;
    }
    if (toolName === "browser.get_response_body") {
        var reqId = String(args.request_id || "");
        if (!reqId) { b.failMcpCall(relayRequestId, rpcId, toolName, startedAt, targetHost, {}, "INVALID_ARGUMENTS", _tr("request_id 不能为空")); return; }
        runAction("var id=" + JSON.stringify(reqId) + ";var found=window.__mipo.networkLogs.find(function(r){return r.request_id===id;});if(!found)return {ok:false,error:'Request not found'};return {ok:true,request_id:found.request_id,url:found.url,status:found.status,body:found.response_text||''};", {}, "NOT_FOUND");
        return;
    }

    b.failMcpCall(relayRequestId, rpcId, toolName, startedAt, targetHost, {}, "TOOL_NOT_SUPPORTED", _tr("暂不支持的浏览器控制工具：") + toolName);
}
