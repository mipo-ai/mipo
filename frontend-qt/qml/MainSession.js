.pragma library

function clearAccountOnlyData(window, ctx) {
    window.appsMcpDeviceId = "";
    window.appsMcpDeviceName = "";
    window.accountId = "";
    window.username = "";
    window.email = "";
    window.avatar = "person";
    window.displayName = "";
    window.accountRole = "";
    window.superAdmin = false;
    window.unlockedSubApps = [];
    window.proIncludesPaidSubapps = false;
    window.deviceBound = false;
    window.newToken = "";
    window.tokens = [];
    window.storeSkills = [];
    window.pendingRegistrationPassword = "";
    if (ctx.appRegistry && typeof ctx.appRegistry.setAccountContext === "function") {
        ctx.appRegistry.setAccountContext("", "", false);
    } else if (ctx.appRegistry && typeof ctx.appRegistry.setAccessContext === "function") {
        ctx.appRegistry.setAccessContext("", false);
    }
}

function clearSessionData(window, ctx) {
    window.initialSessionLoaded = false;
    window.startupDefaultApplied = false;
    window.appsMcpDeviceId = "";
    window.appsMcpDeviceName = "";
    window.accountId = "";
    window.username = "";
    window.email = "";
    window.avatar = "person";
    window.displayName = "";
    window.accountRole = "";
    window.superAdmin = false;
    window.unlockedSubApps = [];
    window.proIncludesPaidSubapps = false;
    window.deviceBound = false;
    if (ctx.appRegistry && typeof ctx.appRegistry.setAccountContext === "function") {
        ctx.appRegistry.setAccountContext("", "", false);
    } else if (ctx.appRegistry && typeof ctx.appRegistry.setAccessContext === "function") {
        ctx.appRegistry.setAccessContext("", false);
    }
    window.overview = ({});
    window.usage = ({});
    window.records = [];
    window.graphRecords = [];
    window.recordsTotal = 0;
    window.recordsPage = 0;
    window.recordsPartial = false;
    window.recordsLoading = false;
    window.projects = [];
    window.agents = [];
    window.connections = [];
    window.devices = [];
    window.reviews = [];
    window.pendingTranslation = [];
    window.pendingTranslationTotal = 0;
    window.pendingTranslationLoading = false;
    window.translationPage = 0;
    window.pendingTranslationPageCache = ({});
    window.pendingTranslationLoadedKey = "";
    window.pendingTranslationRequestId = null;
    window.dayData = ({});
    window.todayTrayData = ({});
    window.todayTrayRequestId = "";
    window.todayTrayLoadedAt = 0;
    window.activeDays = ({});
    window.hostResults = ({});
    window.lastHostMethod = "";
    window.newToken = "";
    window.tokens = [];
    window.searchQuery = "";
    window.marketSearchQuery = "";
    window.skillMarketSearchQuery = "";
    window.selectedSourceAgent = "";
    window.advancedFilters = ({exactId: "", anchor: "", taskId: "", kind: "", verification: "", createdAfter: "", updatedBefore: "", hasEvidence: false, hasRelations: false});
    window.memoryDuplicateCandidates = [];
    window.tasks = [];
    window.tasksTotal = 0;
    window.tasksLoading = false;
    window.tasksPage = 0;
    window.taskSearchQuery = "";
    window.taskPageCache = ({});
    window.tasksLoadedKey = "";
    window.tasksRequestKey = "";
    window.skills = [];
    window.storeSkills = [];
    window.skillsTotal = 0;
    window.skillsPage = 0;
    window.skillsLoaded = false;
    window.skillsLoading = false;
    window.skillDetail = null;
    window.selectedSkillName = "";
    window.skillDetailLoading = false;
    window.skillDetailsCache = ({});
    window.skillDetailRequests = ({});
    window.selectedRecord = null;
    window.selectedHistory = [];
    ctx.historyDialog.open = false;
    ctx.historyDialog.loading = false;
    window.graphSelectionId = "";
    window.selectedTask = null;
    window.silentTaskStatusId = "";
    window.pendingRegistrationPassword = "";
    window.onboardingGuideActive = false;
    window.onboardingAgentInstalled = false;
    window.onboardingInstallSummary = "";
    window.returnEmbeddedApp = null;
    window.activeEmbeddedApp = null;
    ctx.GraphLoad.reset(window);
    ctx.PagedRequests.cancel(window);
    window.graphTrendDays = ({});
    window.graphTrendLoaded = false;
    window.graphTrendRequestId = "";
    window.syncChromeSearchText();
}

function rebuildGraph(window, ctx) {
    if (window.graphMode === "global") {
        window.graphNodes = ctx.GraphData.summaryNodes(window.graphTypeCounts, window.graphSourceTotals);
        window.graphEdges = [];
        return;
    }
    var graph = ctx.GraphData.buildRelationNetwork(window.graphRecords, window.graphClusterTasks, window.graphClusterSkills);
    window.graphNodes = graph.nodes;
    window.graphEdges = graph.edges;
    if (window.graphMode === "cluster" && window.graphNodes.length > 0) {
        var currentValid = false;
        if (window.graphSelectionId && window.graphSelectionId.indexOf("cluster:") !== 0) {
            for (var c = 0; c < window.graphNodes.length; c++) {
                if (window.graphNodes[c].id === window.graphSelectionId) {
                    currentValid = true;
                    break;
                }
            }
        }
        if (!currentValid) {
            var degree = {};
            for (var i = 0; i < window.graphEdges.length; i++) {
                degree[window.graphEdges[i].from] = (degree[window.graphEdges[i].from] || 0) + 1;
                degree[window.graphEdges[i].to] = (degree[window.graphEdges[i].to] || 0) + 1;
            }
            var bestNode = window.graphNodes[0];
            var bestScore = -1;
            for (var j = 0; j < window.graphNodes.length; j++) {
                var n = window.graphNodes[j];
                var score = (degree[n.id] || 0) * 10 + (n.id.indexOf("record:") === 0 ? 6 : 0) + (n.primary ? 3 : 0);
                if (score > bestScore) {
                    bestScore = score;
                    bestNode = n;
                }
            }
            if (bestNode && bestNode.id) {
                window.selectGraphNode(bestNode.id);
            }
        }
    }
}

function selectGraphNode(window, id) {
    if (!id) {
        window.selectedRecord = null;
        window.selectedHistory = [];
        window.selectedRecordRequestId = "";
        window.graphSelectionId = "";
        return;
    }
    window.graphSelectionId = id;
    for (var nodeIndex = 0; nodeIndex < window.graphNodes.length; nodeIndex++) {
        var aggregateNode = window.graphNodes[nodeIndex];
        if (aggregateNode.id !== id || aggregateNode.aggregate !== true) continue;
        window.selectedRecord = null;
        window.selectedHistory = [];
        window.selectedRecordRequestId = "";
        return;
    }
    var raw = id.indexOf(":") >= 0 ? id.substring(id.indexOf(":") + 1) : id;
    var prefix = id.indexOf(":") >= 0 ? id.substring(0, id.indexOf(":")) : "";
    if (prefix === "cluster") {
        window.selectedRecord = null;
        window.selectedHistory = [];
        window.selectedRecordRequestId = "";
        return;
    }
    if (prefix !== "record") {
        window.selectedRecord = null;
        window.selectedHistory = [];
        window.selectedRecordRequestId = "";
    }
    if (prefix === "record") {
        for (var i = 0; i < window.graphRecords.length; i++) if (window.graphRecords[i].id === raw) {
            window.selectedRecord = window.graphRecords[i];
            window.selectedRecordRequestId = window.callTool("memory.get", {id: raw});
        }
    } else if (prefix === "task") {
        for (var t = 0; t < window.graphClusterTasks.length; t++) if (window.graphClusterTasks[t].task_id === raw) {
            window.selectedRecord = {
                title: window.graphClusterTasks[t].goal || raw,
                summary: window.graphClusterTasks[t].project || "",
                body: window.graphClusterTasks[t].state || "",
                kind: "task",
                verification: window.graphClusterTasks[t].state,
                source_agent: window.graphClusterTasks[t].source_agent
            };
        }
    } else if (prefix === "skill") {
        for (var s = 0; s < window.graphClusterSkills.length; s++) if ((window.graphClusterSkills[s].id || window.graphClusterSkills[s].name) === raw) {
            window.selectedRecord = {
                title: window.graphClusterSkills[s].name,
                summary: window.graphClusterSkills[s].description,
                body: "",
                kind: "skill",
                verification: window.graphClusterSkills[s].status,
                source_agent: window.graphClusterSkills[s].source_agent
            };
        }
    }
}

function loadTasks(window, ctx, force, page, silent) {
    if (page !== undefined) window.tasksPage = Math.max(0, Number(page) || 0);
    if (window.activePage === "memory.tasks" || window.activePage.indexOf("tasks.") === 0) window.beginPageTiming(window.activePage);
    var view = "all";
    if (window.activePage === "tasks.running") view = "running";
    else if (window.activePage === "tasks.waiting") view = "waiting";
    else if (window.activePage === "tasks.completed") view = "completed";
    else if (window.activePage === "tasks.history") view = "history";
    else if (window.activePage === "tasks.runs") view = "runs";
    var query = window.taskSearchQuery.trim();
    var key = JSON.stringify({view: view, query: query, page: window.tasksPage});
    var cached = window.taskPageCache[key];
    if (force !== true && cached && Date.now() - cached.loadedAt < 30000) {
        ctx.PagedRequests.cancelKind(window, "tasks");
        window.tasksRequestKey = "";
        window.tasks = cached.tasks;
        window.tasksTotal = cached.total;
        window.tasksLoadedKey = key;
        window.tasksLoading = false;
        ctx.Qt.callLater(function() { window.notePageContent(window.activePage); });
        return;
    }
    if (force !== true && window.tasksLoading && window.tasksRequestKey === key) return;
    if (silent !== true) window.tasksLoading = true;
    window.tasksRequestKey = key;
    ctx.PagedRequests.requestPage(window, "tasks", "center.tasks", {view: view, query: query}, "tasks", window.tasksPage, 20, force === true, silent === true);
}

function loadTranslation(window, ctx, page, force) {
    if (page !== undefined) window.translationPage = page;
    if (window.activePage === "memory.translate") window.beginPageTiming(window.activePage);
    var key = String(window.translationPage);
    var cached = window.pendingTranslationPageCache[key];
    if (force !== true && cached && Date.now() - cached.loadedAt < 30000) {
        ctx.PagedRequests.cancelKind(window, "pendingTranslation");
        window.pendingTranslationRequestId = null;
        window.pendingTranslationRequestKey = "";
        window.pendingTranslation = cached.records;
        window.pendingTranslationTotal = cached.total;
        window.pendingTranslationLoadedKey = key;
        window.pendingTranslationLoading = false;
        ctx.Qt.callLater(function() { window.notePageContent(window.activePage); });
        return;
    }
    if (force !== true && window.pendingTranslationLoading && window.pendingTranslationRequestKey === key) return;
    window.pendingTranslationRequestKey = key;
    window.pendingTranslationRequestId = ctx.PagedRequests.requestPage(
        window, "pendingTranslation", "memory.list", {status: "needs_english"}, "records", window.translationPage, 20);
}
