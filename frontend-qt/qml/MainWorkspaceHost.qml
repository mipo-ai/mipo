import QtQuick 6.8

WorkspacePages {
    id: host
    required property var mainWindow
    required property var historyDialogRef

    activePage: mainWindow.activePage
    activeEmbeddedApp: mainWindow.activeEmbeddedApp
    returnEmbeddedApp: mainWindow.returnEmbeddedApp
    appListRevision: mainWindow.appListRevision
    pluginRegistryState: mainWindow.pluginRegistryState
    overlayOpen: mainWindow.anyOverlayOpen || mainWindow.aiZoneOpen
    aiControlPaused: mainWindow.aiControlPaused
    aiControlStopped: mainWindow.aiControlStopped
    standaloneMode: mainWindow.standaloneMode
    missingStandaloneAppId: mainWindow.standaloneAppId
    signedIn: mainWindow.signedIn
    allowAppMarket: mainWindow.appMarketOpen
    allowCustomServer: mainWindow.allowCustomServer || mainWindow.superAdmin
    proLicensed: mainWindow.proLicensed || mainWindow.superAdmin
    proIncludesPaidSubapps: mainWindow.proIncludesPaidSubapps
    unlockedSubApps: mainWindow.unlockedSubApps
    syncingCloud: mainWindow.syncingCloud
    settingsInitialSection: mainWindow.settingsInitialSection
    email: mainWindow.email
    username: mainWindow.username
    displayName: mainWindow.displayName
    accountRole: mainWindow.accountRole
    superAdmin: mainWindow.superAdmin
    overview: mainWindow.overview
    usage: mainWindow.usage
    records: mainWindow.records
    graphRecords: mainWindow.graphRecords
    recordsTotal: mainWindow.recordsTotal
    recordsPage: mainWindow.recordsPage
    recordsPartial: mainWindow.recordsPartial
    recordsLoading: mainWindow.recordsLoading
    advancedFilters: mainWindow.advancedFilters
    translationPage: mainWindow.translationPage
    pendingTranslationTotal: mainWindow.pendingTranslationTotal
    pendingTranslationLoading: mainWindow.pendingTranslationLoading
    tasks: mainWindow.tasks
    tasksTotal: mainWindow.tasksTotal
    tasksLoading: mainWindow.tasksLoading
    untrackedRepoAlerts: mainWindow.untrackedRepoAlerts
    tasksPage: mainWindow.tasksPage
    taskSearchQuery: mainWindow.taskSearchQuery
    skills: mainWindow.skills
    storeSkills: mainWindow.storeSkills
    skillsTotal: mainWindow.skillsTotal
    skillsPage: mainWindow.skillsPage
    skillsLoading: mainWindow.skillsLoading
    graphNodes: mainWindow.graphNodes
    graphEdges: mainWindow.graphEdges
    graphLoading: mainWindow.graphLoading
    graphTotal: mainWindow.graphTotal
    graphMemoryTotal: mainWindow.graphMemoryTotal
    graphMode: mainWindow.graphMode
    graphTypeCounts: mainWindow.graphTypeCounts
    graphSourceTotals: mainWindow.graphSourceTotals
    graphTrendDays: mainWindow.graphTrendDays
    graphSummaryLoading: mainWindow.graphSummaryLoading
    graphClusterKind: mainWindow.graphClusterKind
    graphClusterProject: mainWindow.graphClusterProject
    graphClusterPage: mainWindow.graphClusterPage
    graphClusterPageSize: mainWindow.graphClusterPageSize
    graphClusterTotal: mainWindow.graphClusterTotal
    graphClusterTasks: mainWindow.graphClusterTasks
    graphClusterSkills: mainWindow.graphClusterSkills
    graphSearchResults: mainWindow.graphSearchResults
    graphSearchLoading: mainWindow.graphSearchLoading
    graphSearchDone: mainWindow.graphSearchDone
    graphError: mainWindow.graphError
    graphSelectionId: mainWindow.graphSelectionId
    selectedRecord: mainWindow.selectedRecord
    selectedHistory: mainWindow.selectedHistory
    projects: mainWindow.projects
    agents: mainWindow.agents
    connections: mainWindow.connections
    devices: mainWindow.devices
    reviews: mainWindow.reviews
    pendingTranslation: mainWindow.pendingTranslation
    dayData: mainWindow.dayData
    activeDays: mainWindow.activeDays
    hostResults: mainWindow.hostResults
    busy: mainWindow.busy
    updateRestartPending: mainWindow.updateRestartPending
    errorText: mainWindow.errorText
    lastHostMethod: mainWindow.lastHostMethod
    skillDetail: mainWindow.skillDetail
    skillDetailLoading: mainWindow.skillDetailLoading
    selectedTask: mainWindow.selectedTask
    searchQuery: mainWindow.searchQuery
    marketSearchQuery: mainWindow.marketSearchQuery
    skillMarketSearchQuery: mainWindow.skillMarketSearchQuery
    pluginSearchQuery: mainWindow.pluginSearchQuery
    knowledgeKind: mainWindow.knowledgeKind
    recordsKindFilter: mainWindow.recordsKindFilter
    knowledgeProject: mainWindow.knowledgeProject
    selectedSourceAgent: mainWindow.selectedSourceAgent
    showTrash: mainWindow.showTrash
    newToken: mainWindow.newToken
    tokens: mainWindow.tokens
    deviceId: mainWindow.deviceId
    deviceName: mainWindow.deviceName
    appsMcpDeviceId: mainWindow.appsMcpDeviceId
    appsMcpDeviceName: mainWindow.appsMcpDeviceName
    deviceBound: mainWindow.deviceBound
    server: mainWindow.server
    onboardingGuideActive: mainWindow.onboardingGuideActive
    onboardingAgentInstalled: mainWindow.onboardingAgentInstalled
    onboardingInstallSummary: mainWindow.onboardingInstallSummary

    onOnboardingOpenRequested: mainWindow.onboardingGuideActive = true
    onOnboardingDismissRequested: mainWindow.onboardingGuideActive = false
    onAppearanceSettingsRequested: { mainWindow.aiZoneOpen = false; mainWindow.settingsInitialSection = "appearance"; mainWindow.selectRoute("settings"); }
    onBindEmailRequested: function(reason) { mainWindow.requireSignedInForAction(reason); }
    onLicenseSettingsRequested: mainWindow.openLicenseSettings()
    onSyncNowRequested: mainWindow.syncCloudNow()
    onBeginnerGuideRequested: mainWindow.openBeginnerGuide()
    onSignInRequested: mainWindow.openIdentityPage("signIn")
    onGraphNodeSelected: function(nodeId) { mainWindow.selectGraphNode(nodeId); }
    onGraphClusterRequested: function(kind, page, project) {
        mainWindow.loadGraphCluster(kind, page, project);
    }
    onGraphGlobalRequested: mainWindow.showGlobalGraph()
    onGraphSearchRequested: function(query) {
        mainWindow.searchGraph(query);
        if (!query) {
            mainWindow.searchQuery = "";
            mainWindow.syncChromeSearchText();
        }
    }
    onFocusGraphRequested: function(recordData) { mainWindow.focusMemoryInGraph(recordData); }
    onGraphRefreshRequested: {
        mainWindow.loadGraphRecords(true);
    }
    onRecordSelected: function(recordData) { mainWindow.openDataItem(recordData); }
    onTaskSelected: function(taskData) { mainWindow.selectTask(taskData); }
    onTranslationRequested: function(recordData) { mainWindow.openMemoryEditor(recordData); }
    onMemoryEditorRequested: function(recordData) { mainWindow.openMemoryEditor(recordData); }
    onTaskEditorRequested: function(taskData, mode) { mainWindow.openTaskEditorFor(taskData, mode); }
    onSkillSelected: function(skillData) { mainWindow.selectSkill(skillData); }
    onSkillPrefetchRequested: function(skillData) { mainWindow.prefetchSkillDetail(skillData); }
    onSkillEditorRequested: function(skillData) { mainWindow.openSkillEditor(skillData); }
    onRouteRequested: function(route) {
        if (route === "ai.zone.automation_browser") {
            mainWindow.openAiZoneAutomationBrowser();
            return;
        }
        if (route === "ai.zone") {
            mainWindow.aiZoneOpen = true;
            return;
        }
        mainWindow.selectRoute(route);
    }
    onSearchRequested: function(query) {
        mainWindow.clearRecordSelection();
        mainWindow.searchQuery = query;
        mainWindow.recordsPage = 0;
        mainWindow.loadRecords();
    }
    onRecordsPageRequested: function(page) {
        mainWindow.clearRecordSelection();
        mainWindow.recordsPage = page;
        mainWindow.loadRecords(page);
    }
    onTranslationPageRequested: function(page) {
        mainWindow.loadTranslation(page);
    }
    onLoadRecordsRequested: mainWindow.loadRecords(mainWindow.recordsPage, true)
    onLoadOverviewRequested: mainWindow.loadOverview(true)
    onLoadTasksRequested: mainWindow.loadTasks(true)
    onSilentLoadTasksRequested: mainWindow.loadTasks(true, mainWindow.tasksPage, true)
    onTaskPageRequested: function(page) {
        mainWindow.loadTasks(true, page);
    }
    onTaskSearchRequested: function(query) {
        mainWindow.selectedTask = null;
        mainWindow.taskSearchQuery = query;
        mainWindow.loadTasks(true, 0);
    }
    onLoadSkillsRequested: mainWindow.loadSkills(true, mainWindow.skillsPage)
    onSkillsPageRequested: function(page) {
        mainWindow.loadSkills(true, page);
    }
    onLoadAgentsRequested: mainWindow.loadAgents()
    onLoadReviewsRequested: mainWindow.loadReviews()
    onLoadTranslationRequested: mainWindow.loadTranslation(mainWindow.translationPage, true)
    onLoadDayRequested: host.refreshDay()
    onRecordSelectionCleared: mainWindow.clearRecordSelection()
    onSignOutRequested: mainWindow.signOut()
    onFiltersChanged: function(kindValue, projectValue, trashValue) {
        mainWindow.clearRecordSelection();
        if (mainWindow.activePage === "memory.records") mainWindow.recordsKindFilter = kindValue;
        else if (mainWindow.activePage === "memory.knowledge") mainWindow.knowledgeKind = kindValue;
        mainWindow.knowledgeProject = projectValue;
        mainWindow.showTrash = trashValue;
        mainWindow.recordsPage = 0;
        mainWindow.loadRecords();
    }
    onAgentFilterChanged: function(agent) {
        mainWindow.clearRecordSelection();
        mainWindow.selectedSourceAgent = agent || "";
        mainWindow.recordsPage = 0;
        mainWindow.loadRecords(0);
    }
    onAgentFilterRequested: function(agent) {
        mainWindow.clearRecordSelection();
        mainWindow.selectedSourceAgent = agent || "";
        mainWindow.recordsPage = 0;
        if (mainWindow.activePage === "memory.records") mainWindow.loadRecords(0);
        else mainWindow.selectRoute("memory.records");
    }
    onAdvancedFiltersSubmitted: function(filters) {
        mainWindow.clearRecordSelection();
        mainWindow.advancedFilters = filters;
        mainWindow.recordsPage = 0;
    }
    onToolRequested: function(toolName, payload) {
        var cloudOnlyTool = toolName === "center.create_mcp_token"
            || toolName === "center.revoke_mcp_connection";
        if (cloudOnlyTool && !mainWindow.requireSignedInForAction(qsTr("云端 MCP 令牌与远程权限配置需先登录邮箱开启云同步（本机 Agent 可直接使用本地回环 MCP，无需登录）。"))) return;
        mainWindow.callTool(toolName, payload);
    }
    onHostRequested: function(methodName, payload) {
        var cloudOnlyMethod = methodName.indexOf("admin.") === 0
            || methodName === "feedback.submit"
            || methodName === "feedback.reply"
            || methodName === "sync.enable"
            || methodName === "sync.trigger"
            || methodName === "sync.parity"
            || methodName === "sync.snapshot_restore"
            || methodName === "sync.devices"
            || methodName === "sync.revoke_device"
            || methodName === "sync.conflicts"
            || methodName === "sync.resolve_conflict"
            || methodName === "sync.policies"
            || methodName === "sync.set_policy"
            || methodName.indexOf("remote.agent.") === 0
            || methodName === "memory.tokens"
            || methodName === "memory.revoke_token"
            || methodName === "memory.revokeToken"
            || methodName === "memory.sync_configured_agents"
            || methodName === "memory.syncConfiguredAgents";
        if (cloudOnlyMethod && !mainWindow.requireSignedInForAction(qsTr("此云同步/在线操作需先登录邮箱账号（本地记忆、技能市场与离线授权无需登录）。"))) return;
        if (methodName === "sync.via.merge" || methodName === "sync.via.backup" || methodName === "sync.via.restore") {
            mainWindow.syncingCloud = true;
        }
        if (methodName !== "apps.marketplace.catalog"
            && methodName !== "apps.marketplace.status"
            && methodName !== "app.update.status"
            && methodName !== "app.update.pause"
            && methodName !== "app.update.resume"
            && methodName !== "vault.status"
            && methodName !== "vault.location.get"
            && methodName !== "sync.status"
            && methodName !== "sync.via.config.get"
            && methodName !== "sync.via.config.set"
            && methodName !== "sync.via.detect"
            && methodName !== "sync.via.webdav.test"
            && methodName !== "server.config.get"
            && methodName !== "license.status"
            && methodName !== "mcp.local.info"
            && methodName !== "feedback.mine"
            && methodName !== "skills.market.github_search"
            && methodName !== "plugins.list"
            && methodName !== "plugins.profile.list"
            && methodName !== "plugins.hooks.traces"
            && methodName !== "plugins.tool.invoke"
            && methodName !== "memory.detect_agents"
            && methodName !== "memory.detectAgents"
            && methodName !== "memory.optimize_agents_quota"
            && methodName !== "memory.optimizeAgentsQuota") {
            mainWindow.busy = true;
            mainWindow.errorText = "";
        }
        mainWindow.call(methodName, payload);
    }
    onRestoreRequested: function(recordId) { mainWindow.restoreRecord(recordId); }
    onFeedbackRequested: function(useful) { mainWindow.feedbackRecord(useful); }
    onHistoryRequested: function(entity, recordId) {
        host.historyDialogRef.recordTitle = mainWindow.selectedRecord ? (mainWindow.selectedRecord.title || mainWindow.selectedRecord.name || String(recordId || "")) : String(recordId || "");
        host.historyDialogRef.loading = true;
        host.historyDialogRef.open = true;
        mainWindow.callTool("center.history", {entity: entity, id: recordId});
    }
    onReviewResolved: function(reviewId, resolution) { mainWindow.resolveReview(reviewId, resolution); }
    onEmbeddedAppOpenRequested: function(appData) { mainWindow.openEmbeddedApp(appData); }
    onEmbeddedAppCloseRequested: mainWindow.closeEmbeddedApp()
    onEmbeddedAppStopRequested: function(appData) { mainWindow.stopSubAppFromLauncher(appData); }
    onExternalAppLaunchRequested: function(appData) { mainWindow.launchExternalApp(appData); }
    onStandaloneAppLaunchRequested: function(appData) { mainWindow.launchStandaloneApp(appData); }
    onStandaloneShortcutCreateRequested: function(appData) { mainWindow.createStandaloneShortcut(appData); }
    onStandaloneShortcutRevealRequested: function(appData) { mainWindow.revealStandaloneShortcut(appData); }
    onStandaloneShortcutRemoveRequested: function(appData) { mainWindow.removeStandaloneShortcut(appData); }
    onOpenAiZoneRequested: { mainWindow.aiZoneOpen = true; }
    onPluginToolInvokeRequested: function(toolName, args, cb) { mainWindow.invokePluginTool(toolName, args, cb); }
    onMainPlatformLaunchRequested: mainWindow.launchMainPlatform()
    onMarketSearchCleared: { mainWindow.marketSearchQuery = ""; mainWindow.syncChromeSearchText(); }
    onSkillMarketSearchCleared: { mainWindow.skillMarketSearchQuery = ""; mainWindow.syncChromeSearchText(); }
    onOperationCompleted: function(message) { mainWindow.notify(message); }
}
