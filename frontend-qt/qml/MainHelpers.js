.pragma library

function _tr(s) { return typeof qsTr === "function" ? qsTr(s) : s; }
function recordApiTiming(window, requestId, method, outcome) {
    var key = String(requestId);
    var started = window.apiTimingStarts[key];
    if (!started) return;
    var next = Object.assign({}, window.apiTimingStarts);
    delete next[key];
    window.apiTimingStarts = next;
    console.info("MIPO_PERF_API method=" + method + " duration_ms=" + Math.max(0, Date.now() - started.startedAt) + " outcome=" + outcome);
}

function beginPageTiming(window, page) {
    if (!page) return;
    var starts = Object.assign({}, window.pageTimingStarts);
    starts[page] = Date.now();
    window.pageTimingStarts = starts;
    var reported = Object.assign({}, window.pageTimingReported);
    delete reported[page];
    window.pageTimingReported = reported;
}

function notePageContent(window, page) {
    if (page !== window.activePage || window.pageTimingReported[page] || window.pageTimingStarts[page] === undefined) return;
    window.pendingPaintRoute = page;
}

function notePageResponse(window, method) {
    var prefix = "memory.call:";
    if (method.indexOf(prefix) !== 0) return;
    var tool = method.substring(prefix.length);
    var activePage = window.activePage;
    var page = "";
    if (tool === "center.overview" && activePage === "memory.overview") page = activePage;
    else if ((tool === "center.day" || tool === "center.active_days") && activePage === "memory.day") page = activePage;
    else if (tool === "center.skills" && (activePage === "agents.skills" || activePage === "skills.market")) page = activePage;
    else if ((tool === "center.tasks" || tool === "task.list") && (activePage === "memory.tasks" || activePage.indexOf("tasks.") === 0)) page = activePage;
    else if ((tool === "memory.list" || tool === "memory.search") && ["memory.graph", "memory.records", "memory.knowledge", "memory.evidence", "memory.experience", "memory.translate"].indexOf(activePage) >= 0) page = activePage;
    else if (tool === "memory.review" && ["memory.review", "memory.knowledge", "memory.evidence"].indexOf(activePage) >= 0) page = activePage;
    if (page) notePageContent(window, page);
}

function reportFirstPageFrame(window) {
    var page = window.pendingPaintRoute;
    var started = window.pageTimingStarts[page];
    if (!page || page !== window.activePage || window.pageTimingReported[page] || started === undefined) return;
    var reported = Object.assign({}, window.pageTimingReported);
    reported[page] = true;
    window.pageTimingReported = reported;
    console.info("MIPO_PERF_UI page=" + page + " first_frame_ms=" + Math.max(0, Date.now() - started));
}

function launchExternalApp(window, appRegistry, appData) {
    if (!appData || !appData.id) return;
    var unlocked = (typeof window.isSubAppUnlocked === "function")
        ? window.isSubAppUnlocked(appData.id)
        : (window.allowAppMarket || window.superAdmin);
    if (String(appData.id) !== "mipo.memory" && !unlocked) {
        window.notify(_tr("该收费子应用需先激活单应用授权码或永久买断授权，正在前往「设置 → 授权管理」"));
        if (typeof window.openLicenseSettings === "function") window.openLicenseSettings();
        return;
    }
    var result = appRegistry.launchApp(appData.id);
    window.notify(result.ok ? _tr("已在外部窗口启动：") + (appData.name || appData.id) : (result.message || _tr("启动外部应用失败")));
}

function syncActiveEmbeddedAppMetadata(window, appRegistry, appId) {
    if (!appId || !window || !appRegistry || typeof appRegistry.appById !== "function") return;
    var targetId = String(appId);
    var latest = appRegistry.appById(targetId);
    var valid = Boolean(latest && latest.id && latest.enabled !== false);
    if (window.returnEmbeddedApp && String(window.returnEmbeddedApp.id || "") === targetId) {
        window.returnEmbeddedApp = valid ? latest : null;
    }
    if (window.activeEmbeddedApp && String(window.activeEmbeddedApp.id || "") === targetId) {
        if (!valid) {
            if (window.standaloneMode) window.activeEmbeddedApp = null;
            else if (typeof window.closeEmbeddedApp === "function") window.closeEmbeddedApp();
            else window.activeEmbeddedApp = null;
        } else {
            window.activeEmbeddedApp = latest;
        }
    }
}

function reconcileEmbeddedAppState(window, appRegistry) {
    if (!window || !appRegistry || typeof appRegistry.appById !== "function") return;
    if (window.returnEmbeddedApp && window.returnEmbeddedApp.id) {
        var retId = String(window.returnEmbeddedApp.id);
        var retLatest = appRegistry.appById(retId);
        if (!retLatest || !retLatest.id || retLatest.enabled === false) {
            window.returnEmbeddedApp = null;
        } else if (retLatest.name !== window.returnEmbeddedApp.name
            || retLatest.description !== window.returnEmbeddedApp.description
            || retLatest.version !== window.returnEmbeddedApp.version
            || retLatest.standaloneShortcutCreated !== window.returnEmbeddedApp.standaloneShortcutCreated
            || retLatest.entryUrl !== window.returnEmbeddedApp.entryUrl) {
            window.returnEmbeddedApp = retLatest;
        }
    }
    if (window.activeEmbeddedApp && window.activeEmbeddedApp.id) {
        var activeId = String(window.activeEmbeddedApp.id);
        var activeLatest = appRegistry.appById(activeId);
        if (!activeLatest || !activeLatest.id || activeLatest.enabled === false) {
            if (typeof window.closeEmbeddedApp === "function") window.closeEmbeddedApp();
            else window.activeEmbeddedApp = null;
        } else if (activeLatest.name !== window.activeEmbeddedApp.name
            || activeLatest.description !== window.activeEmbeddedApp.description
            || activeLatest.version !== window.activeEmbeddedApp.version
            || activeLatest.standaloneShortcutCreated !== window.activeEmbeddedApp.standaloneShortcutCreated
            || activeLatest.entryUrl !== window.activeEmbeddedApp.entryUrl) {
            window.activeEmbeddedApp = activeLatest;
        }
    }
}

function createStandaloneShortcut(window, appRegistry, appData) {
    if (!appData || !appData.id) return;
    var res = appRegistry.createStandaloneShortcut(appData.id, true);
    syncActiveEmbeddedAppMetadata(window, appRegistry, appData.id);
    var loc = (res && res.desktopPath) ? res.desktopPath : ((res && res.bundlePath) || "");
    window.notify(res && res.ok === true ? (_tr("已为「") + (appData.name || appData.id) + _tr("」创建独立子应用图标") + (loc ? "：" + loc : "")) : ((res && res.message) ? res.message : _tr("创建独立子应用图标失败")));
}

function revealStandaloneShortcut(window, appRegistry, appData) {
    if (!appData || !appData.id) return;
    var res = appRegistry.revealStandaloneShortcut(appData.id);
    if (!res || res.ok !== true) window.notify((res && res.message) ? res.message : _tr("找不到独立子应用图标"));
}

function removeStandaloneShortcut(window, appRegistry, appData) {
    if (!appData || !appData.id) return;
    var res = appRegistry.removeStandaloneShortcut(appData.id);
    syncActiveEmbeddedAppMetadata(window, appRegistry, appData.id);
    window.notify(res && res.ok === true ? (_tr("已移除「") + (appData.name || appData.id) + _tr("」独立子应用图标（应用仍保留在 MIPO 中）")) : ((res && res.message) ? res.message : _tr("移除独立子应用图标失败")));
}

function compareVersions(left, right) {
    var a = String(left || "0").replace(/^v/i, "").split(".").map(function(n) { return parseInt(n, 10) || 0; });
    var b = String(right || "0").replace(/^v/i, "").split(".").map(function(n) { return parseInt(n, 10) || 0; });
    var len = Math.max(a.length, b.length, 3);
    for (var i = 0; i < len; i++) {
        var av = a[i] || 0;
        var bv = b[i] || 0;
        if (av !== bv) return av > bv ? 1 : -1;
    }
    return 0;
}

function mainAppUpdateSummary(hostResults, fallbackCurrentVersion) {
    var u = (hostResults && hostResults["app.update.status"]) || ({});
    var st = String(u.state || "idle");
    var ready = Boolean(u && st === "ready_to_restart" && u.verified === true
        && Number(u.progressPercent || 0) >= 100 && Number(u.downloadedBytes || 0) > 0
        && u.stagedPath && u.installScriptPath);
    var available = Boolean(u && u.updateAvailable);
    var inProgress = (st === "downloading" || st === "verifying" || st === "restarting");
    return {
        available: available,
        readyToRestart: ready,
        inProgress: inProgress,
        paused: st === "paused",
        state: st,
        currentVersion: String(u.currentVersion || fallbackCurrentVersion || ""),
        latestVersion: String(u.latestVersion || ""),
        progressPercent: Number(u.progressPercent || 0),
        releaseNotes: String(u.releaseNotes || "")
    };
}

function resolveUpdateLaunchMode(winState) {
    var s = winState || ({});
    if (s.visible === false || s.hidden === true) return "tray";
    if (s.minimized === true) return "minimized";
    return "normal";
}

function shouldAutoRestartForIdle(opts) {
    var o = opts || ({});
    if (o.readyToRestart !== true) return false;
    if (o.standaloneMode === true || o.isOfflineEdition === true) return false;
    if (o.updateRestartPending === true || o.updateExitStarted === true) return false;
    if (o.syncingCloud === true) return false;
    if (o.hasOpenEditor === true) return false;
    var thresholdMs = Number(o.thresholdMs || (10 * 60 * 1000));
    var idleMs = Number(o.idleMs || 0);
    if (!(idleMs >= thresholdMs)) return false;
    var lastFailAt = Number(o.lastFailAt || 0);
    var nowMs = Number(o.nowMs || Date.now());
    var retryCooldownMs = Number(o.retryCooldownMs || 60000);
    if (lastFailAt > 0 && (nowMs - lastFailAt) < retryCooldownMs) return false;
    return true;
}

function subAppUpdateNeeded(cat, installed) {
    if (!cat || !installed) return false;
    return compareVersions(cat.version, installed.version) > 0;
}

function collectUpdatableSubApps(hostResults, installedApps, officialCatalogApps) {
    var remoteList = (hostResults && hostResults["apps.marketplace.catalog"] && hostResults["apps.marketplace.catalog"].apps) || [];
    var officialList = officialCatalogApps || [];
    var catalogById = {};
    var i;
    for (i = 0; i < remoteList.length; i++) {
        if (remoteList[i] && remoteList[i].id) catalogById[remoteList[i].id] = remoteList[i];
    }
    for (i = 0; i < officialList.length; i++) {
        if (officialList[i] && officialList[i].id && !catalogById[officialList[i].id]) {
            catalogById[officialList[i].id] = officialList[i];
        }
    }
    var installed = installedApps || [];
    var out = [];
    for (i = 0; i < installed.length; i++) {
        var inst = installed[i];
        if (!inst || !inst.id) continue;
        var cat = catalogById[inst.id];
        if (cat && subAppUpdateNeeded(cat, inst)) {
            out.push({
                id: String(inst.id),
                name: String(inst.name || cat.name || inst.id),
                currentVersion: String(inst.version || ""),
                latestVersion: String(cat.version || ""),
                icon: String(inst.icon || cat.icon || "layers")
            });
        }
    }
    return out;
}

function notificationSummary(window, installedApps, officialCatalogApps) {
    var hostResults = (window && window.hostResults) || ({});
    var mainUpdate = mainAppUpdateSummary(hostResults, (hostResults["memory.info"] && hostResults["memory.info"].version) || "");
    var subAppUpdates = collectUpdatableSubApps(hostResults, installedApps, officialCatalogApps);
    var updateCount = ((mainUpdate.available || mainUpdate.readyToRestart) ? 1 : 0) + subAppUpdates.length;
    var hasAlerts = updateCount > 0 || mainUpdate.inProgress;
    if (!hasAlerts && window && window.errorText && String(window.errorText).length > 0) hasAlerts = true;
    if (!hasAlerts && window && window.tasks && typeof window.tasks.length === "number") {
        for (var i = 0; i < window.tasks.length; i++) {
            if (window.tasks[i] && (window.tasks[i].state === "blocked" || window.tasks[i].blocked_reason)) { hasAlerts = true; break; }
        }
    }
    if (!hasAlerts && window && window.devices && typeof window.devices.length === "number") {
        for (var j = 0; j < window.devices.length; j++) {
            if (window.devices[j] && window.devices[j].online === false) { hasAlerts = true; break; }
        }
    }
    return {
        mainUpdate: mainUpdate,
        subAppUpdates: subAppUpdates,
        updateCount: updateCount,
        hasAlerts: hasAlerts
    };
}

function buildUpdateToastPayload(summary) {
    var state = summary || ({});
    var main = state.mainUpdate || ({});
    var subs = state.subAppUpdates || [];
    var hasMain = Boolean(main.available || main.readyToRestart);
    var subList = [];
    for (var i = 0; i < subs.length; i++) {
        if (subs[i] && subs[i].id) {
            subList.push({
                id: String(subs[i].id),
                name: String(subs[i].name || subs[i].id),
                currentVersion: String(subs[i].currentVersion || ""),
                latestVersion: String(subs[i].latestVersion || "")
            });
        }
    }
    subList.sort(function(a, b) {
        return a.id < b.id ? -1 : (a.id > b.id ? 1 : 0);
    });
    var hasSubs = subList.length > 0;
    if (!hasMain && !hasSubs) {
        return {
            signature: "",
            kind: "",
            hasMain: false,
            hasSubs: false,
            mainCurrentVersion: "",
            mainLatestVersion: "",
            mainReadyToRestart: false,
            subApps: [],
            totalCount: 0
        };
    }
    var parts = [];
    if (hasMain) {
        parts.push("main:" + String(main.latestVersion || "") + ":" + (main.readyToRestart ? "ready" : "avail"));
    }
    if (hasSubs) {
        parts.push("subs:" + subList.map(function(it) { return it.id + "@" + it.latestVersion; }).join(","));
    }
    return {
        signature: parts.join("|"),
        kind: (hasMain && hasSubs) ? "both" : (hasMain ? "main" : "subapps"),
        hasMain: hasMain,
        hasSubs: hasSubs,
        mainCurrentVersion: String(main.currentVersion || ""),
        mainLatestVersion: String(main.latestVersion || ""),
        mainReadyToRestart: Boolean(main.readyToRestart),
        subApps: subList,
        totalCount: (hasMain ? 1 : 0) + subList.length
    };
}

function truncateTrayLabel(text, maxLen) {
    var cleaned = String(text || "").replace(/\s+/g, " ").trim();
    var limit = Number(maxLen || 28);
    if (cleaned.length <= limit) return cleaned;
    return cleaned.slice(0, Math.max(1, limit - 1)) + "…";
}

function formatTrayCount(n) {
    var num = Math.max(0, Math.floor(Number(n || 0)));
    return num.toString().replace(/\B(?=(\d{3})+(?!\d))/g, ",");
}

function buildTrayMenuItems(options) {
    var opts = options || ({});
    var tr = typeof opts.tr === "function"
        ? opts.tr
        : function(key, fallback) { return String(fallback || key || ""); };
    var signedIn = opts.signedIn === true;
    var totalMemories = Math.max(0, Number(opts.totalMemories || 0));
    var todayData = opts.todayData || ({});
    var rawApps = (opts.launcherApps && typeof opts.launcherApps.length === "number")
        ? opts.launcherApps
        : [];
    var resolveAccent = typeof opts.resolveAccentColor === "function"
        ? opts.resolveAccentColor
        : function() { return ""; };

    var items = [];
    items.push({
        type: "item",
        title: tr("tray.open", "打开 MIPO"),
        action: "open",
        symbol: "macwindow"
    });
    items.push({type: "separator"});

    var hasLocalToday = Boolean(
        (todayData.records && todayData.records.length > 0)
        || (todayData.tasks && todayData.tasks.length > 0)
        || (todayData.skills && todayData.skills.length > 0)
    );
    if (!signedIn && totalMemories === 0 && !hasLocalToday) {
        items.push({type: "header", title: tr("tray.memorySection", "AI 记忆")});
        items.push({
            type: "item",
            title: tr("tray.localReadyHint", "本地加密记忆已就绪 · 可选登录开启云同步"),
            action: "open",
            symbol: "person.crop.circle"
        });
    } else {
        var todayEntries = [];
        var records = (todayData.records && typeof todayData.records.length === "number") ? todayData.records : [];
        var tasks = (todayData.tasks && typeof todayData.tasks.length === "number") ? todayData.tasks : [];
        var skills = (todayData.skills && typeof todayData.skills.length === "number") ? todayData.skills : [];

        for (var r = 0; r < records.length; r++) {
            var rec = records[r];
            if (!rec) continue;
            var recRaw = String(rec.title || rec.summary || rec.content || "").trim();
            if (!recRaw) continue;
            todayEntries.push({
                kindLabel: tr("tray.kindMemory", "记忆"),
                label: truncateTrayLabel(recRaw, 26),
                tooltip: recRaw,
                symbol: "sparkles",
                payload: {kind: "record", item: rec}
            });
        }
        for (var t = 0; t < tasks.length; t++) {
            var task = tasks[t];
            if (!task) continue;
            var taskRaw = String(task.title || task.goal || task.task_id || "").trim();
            if (!taskRaw) continue;
            todayEntries.push({
                kindLabel: tr("tray.kindTask", "任务"),
                label: truncateTrayLabel(taskRaw, 26),
                tooltip: taskRaw,
                symbol: "bolt.circle",
                payload: {kind: "task", item: task}
            });
        }
        for (var s = 0; s < skills.length; s++) {
            var skill = skills[s];
            if (!skill) continue;
            var skillRaw = String(skill.name || skill.title || "").trim();
            if (!skillRaw) continue;
            todayEntries.push({
                kindLabel: tr("tray.kindSkill", "技能"),
                label: truncateTrayLabel(skillRaw, 26),
                tooltip: skillRaw,
                symbol: "wrench.and.screwdriver",
                payload: {
                    kind: "skill",
                    item: Object.assign({}, skill, {kind: "skill", name: skillRaw})
                }
            });
        }

        var memHeader = tr("tray.todayLearnedHeader", "今天学了什么")
            + " · " + tr("tray.todayCountPrefix", "今日 ") + todayEntries.length;
        if (totalMemories > 0) {
            memHeader += " · " + tr("tray.totalMemoriesPrefix", "总记忆 ") + formatTrayCount(totalMemories);
        }
        items.push({type: "header", title: memHeader});

        if (todayEntries.length === 0) {
            items.push({
                type: "item",
                title: tr("tray.todayEmpty", "今天暂无新增记录（查看每日记忆）"),
                action: "route",
                payload: {route: "memory.day"},
                symbol: "calendar"
            });
        } else {
            var inlineLimit = 4;
            for (var e = 0; e < Math.min(inlineLimit, todayEntries.length); e++) {
                var entry = todayEntries[e];
                items.push({
                    type: "item",
                    title: "[" + entry.kindLabel + "] " + entry.label,
                    tooltip: entry.tooltip,
                    action: "openMemoryItem",
                    payload: entry.payload,
                    symbol: entry.symbol
                });
            }
            if (todayEntries.length > inlineLimit) {
                var overflowChildren = [];
                var maxOverflow = Math.min(todayEntries.length, 18);
                for (var ov = inlineLimit; ov < maxOverflow; ov++) {
                    var extra = todayEntries[ov];
                    overflowChildren.push({
                        type: "item",
                        title: "[" + extra.kindLabel + "] " + extra.label,
                        tooltip: extra.tooltip,
                        action: "openMemoryItem",
                        payload: extra.payload,
                        symbol: extra.symbol
                    });
                }
                items.push({
                    type: "submenu",
                    title: tr("tray.moreToday", "更多今日记录") + " (" + (todayEntries.length - inlineLimit) + ")",
                    symbol: "ellipsis.circle",
                    children: overflowChildren
                });
            }
            items.push({
                type: "item",
                title: tr("tray.viewTodayMemory", "查看全部今日记忆…"),
                action: "route",
                payload: {route: "memory.day"},
                symbol: "calendar"
            });
        }
        items.push({
            type: "item",
            title: tr("tray.openMemoryGraph", "AI 记忆图谱"),
            action: "route",
            payload: {route: "memory.graph"},
            symbol: "circle.hexagongrid"
        });
    }

    var isOfflineEd = opts.isOfflineEdition === true;
    var allowAppMkt = opts.allowAppMarket !== false;
    if (!isOfflineEd) {
        items.push({type: "separator"});

        var subApps = [];
        for (var a = 0; a < rawApps.length; a++) {
            var app = rawApps[a];
            if (!app || !app.id || String(app.id) === "mipo.memory") continue;
            subApps.push(app);
        }

        if (subApps.length > 0 || allowAppMkt) {
            items.push({
                type: "header",
                title: tr("tray.appsSection", "已安装应用") + (subApps.length > 0 ? (" (" + subApps.length + ")") : "")
            });
        }

        if (subApps.length === 0) {
            if (allowAppMkt) {
                items.push({
                    type: "item",
                    title: tr("tray.noInstalledApps", "暂无已安装应用 · 前往应用市场"),
                    action: "selectApp",
                    payload: {app: "market"},
                    symbol: "square.grid.2x2"
                });
            }
        } else {
        var appInlineLimit = 6;
        var toAppMenuItem = function(appObj) {
            var displayName = String(appObj.name || appObj.id);
            return {
                type: "item",
                title: truncateTrayLabel(displayName, 28),
                tooltip: displayName,
                action: "openApp",
                payload: {appId: String(appObj.id)},
                accentColor: String(resolveAccent(appObj) || ""),
                badgeLetter: displayName.slice(0, 1),
                iconPath: String(appObj.iconPath || ""),
                symbol: "app.dashed"
            };
        };
        for (var i = 0; i < Math.min(appInlineLimit, subApps.length); i++) {
            items.push(toAppMenuItem(subApps[i]));
        }
        if (subApps.length > appInlineLimit) {
            var moreAppChildren = [];
            for (var m = appInlineLimit; m < subApps.length; m++) {
                moreAppChildren.push(toAppMenuItem(subApps[m]));
            }
            items.push({
                type: "submenu",
                title: tr("tray.moreApps", "更多已安装应用") + " (" + (subApps.length - appInlineLimit) + ")",
                symbol: "square.grid.2x2",
                children: moreAppChildren
            });
        }
        if (allowAppMkt) {
            items.push({
                type: "item",
                title: tr("tray.openAppMarket", "应用市场"),
                action: "selectApp",
                payload: {app: "market"},
                symbol: "square.grid.2x2"
            });
        }
        }
    }

    items.push({type: "separator"});
    items.push({
        type: "item",
        title: tr("tray.quit", "退出 MIPO"),
        action: "quit",
        symbol: "power"
    });
    return items;
}
