import QtQuick 6.8
import QtQuick.Layouts 6.8

Item {
    id: workspace

    property string activePage: "memory.graph"
    property bool signedIn: false
    property bool allowAppMarket: false
    property bool allowCustomServer: false
    property bool proLicensed: false
    property bool proIncludesPaidSubapps: true
    property var unlockedSubApps: []
    property bool syncingCloud: false
    property string settingsInitialSection: ""
    property string email: ""
    property bool busy: false
    property bool refreshing: false
    property string errorText: ""
    property string username: ""
    property string displayName: ""
    property string accountRole: ""
    property bool superAdmin: false
    property var overview: ({})
    property var usage: ({})
    property var records: []
    property var graphRecords: []
    property int recordsTotal: 0
    property int recordsPage: 0
    property bool recordsPartial: false
    property bool recordsLoading: false
    property var advancedFilters: ({})
    property int translationPage: 0
    property int pendingTranslationTotal: 0
    property bool pendingTranslationLoading: false
    property var tasks: []
    property bool tasksLoading: false
    property int tasksTotal: 0
    property var untrackedRepoAlerts: []
    property int tasksPage: 0
    property string taskSearchQuery: ""
    property var skills: []
    property var storeSkills: []
    property int skillsTotal: 0
    property int skillsPage: 0
    property bool skillsLoading: false
    property var graphNodes: []
    property var graphEdges: []
    property string graphSelectionId: ""
    property var selectedRecord: null
    property var selectedHistory: []
    property var projects: []
    property var agents: []
    property var connections: []
    property var devices: []
    property var reviews: []
    property var pendingTranslation: []
    property var dayData: ({})
    property var activeDays: ({})
    property var hostResults: ({})
    property string lastHostMethod: ""
    property var pluginRegistryState: ({})
    signal pluginToolInvokeRequested(string toolName, var args, var callback)
    property var skillDetail: null
    property bool skillDetailLoading: false
    property var selectedTask: null
    property string searchQuery: ""
    property string marketSearchQuery: ""
    property string skillMarketSearchQuery: ""
    property string pluginSearchQuery: ""
    property string knowledgeKind: ""
    property string recordsKindFilter: ""
    property string knowledgeProject: ""
    property string selectedSourceAgent: ""
    property bool showTrash: false
    property string newToken: ""
    property string deviceId: ""
    property string deviceName: ""
    property string appsMcpDeviceId: ""
    property string appsMcpDeviceName: ""
    property bool deviceBound: false
    property string server: ""
    property bool onboardingGuideActive: false
    property bool onboardingAgentInstalled: false
    property string onboardingInstallSummary: ""
    property var tokens: []
    property bool graphLoading: false
    property int graphTotal: 0
    property string graphError: ""
    property int graphMemoryTotal: 0
    property string graphMode: "global"
    property var graphTypeCounts: ({})
    property var graphSourceTotals: ({})
    property var graphTrendDays: ({})
    property bool graphSummaryLoading: false
    property string graphClusterKind: ""
    property string graphClusterProject: ""
    property int graphClusterPage: 0
    property int graphClusterPageSize: 25
    property int graphClusterTotal: 0
    property var graphClusterTasks: []
    property var graphClusterSkills: []
    property var graphSearchResults: []
    property bool graphSearchLoading: false
    property bool graphSearchDone: false
    property var activeEmbeddedApp: null
    property var returnEmbeddedApp: null
    property bool updateRestartPending: false
    property bool overlayOpen: false
    property bool aiControlPaused: false
    property bool aiControlStopped: false
    property bool standaloneMode: false
    property string missingStandaloneAppId: ""
    property int appListRevision: 0
    property string previousPage: "platform.home"
    property string selectedAgentForPermissions: "__default__"

    readonly property var taskCenterRoutes: ["tasks.overview", "tasks.running", "tasks.waiting", "tasks.completed", "tasks.history", "tasks.runs"]
    readonly property var agentCenterRoutes: ["agents.overview", "agents.connected", "agents.models", "agents.mcp", "agents.permissions", "agents.rules", "agents.logs"]
    readonly property var routes: [
        "platform.home",
        "memory.overview", "memory.day", "memory.records", "memory.graph", "memory.tasks", "memory.experience", "agents.skills", "memory.review", "memory.translate", "agents.transfer",
        "memory.knowledge", "memory.evidence", "settings",
        "tasks.center", "agents.center",
        "apps.market", "skills.market", "admin.apps", "apps.view",
        "tasks.branches", "tasks.summary", "plugins.center", "automation.approvals"
    ]

    signal routeRequested(string route)
    signal appearanceSettingsRequested()
    signal beginnerGuideRequested()
    signal graphNodeSelected(string id)
    signal recordSelected(var record)
    signal translationRequested(var record)
    signal focusGraphRequested(var record)
    signal taskSelected(var task)
    signal taskEditorRequested(var task, string mode)
    signal memoryEditorRequested(var record)
    signal skillSelected(var skill)
    signal skillPrefetchRequested(var skill)
    signal skillEditorRequested(var skill)
    signal loadRecordsRequested()
    signal loadOverviewRequested()
    signal loadTasksRequested()
    signal silentLoadTasksRequested()
    signal taskPageRequested(int page)
    signal taskSearchRequested(string query)
    signal loadSkillsRequested()
    signal skillsPageRequested(int page)
    signal loadAgentsRequested()
    signal loadReviewsRequested()
    signal loadTranslationRequested()
    signal loadDayRequested()
    signal recordSelectionCleared()
    signal signOutRequested()
    signal searchRequested(string query)
    signal recordsPageRequested(int page)
    signal translationPageRequested(int page)
    signal filtersChanged(string kind, string project, bool trash)
    signal agentFilterChanged(string agent)
    signal agentFilterRequested(string agent)
    signal advancedFiltersSubmitted(var filters)
    signal toolRequested(string tool, var payload)
    signal hostRequested(string method, var payload)
    signal restoreRequested(string id)
    signal feedbackRequested(bool useful)
    signal historyRequested(string entity, string id)
    signal reviewResolved(int id, string resolution)
    signal graphRefreshRequested()
    signal graphClusterRequested(string kind, int page, string project)
    signal graphGlobalRequested()
    signal graphSearchRequested(string query)
    signal embeddedAppOpenRequested(var appData)
    signal embeddedAppCloseRequested()
    signal embeddedAppStopRequested(var appData)
    signal externalAppLaunchRequested(var appData)
    signal standaloneAppLaunchRequested(var appData)
    signal standaloneShortcutCreateRequested(var appData)
    signal standaloneShortcutRevealRequested(var appData)
    signal standaloneShortcutRemoveRequested(var appData)
    signal openAiZoneRequested()
    signal mainPlatformLaunchRequested()
    signal browserMcpReplyReady(string relayRequestId, var replyObj)
    signal browserActivityLogged(string toolName, string outcome, int durationMs, string errorCode, string host, var detail)
    signal marketSearchCleared()
    signal skillMarketSearchCleared()
    signal operationCompleted(string message)
    signal onboardingOpenRequested()
    signal onboardingDismissRequested()
    signal bindEmailRequested(string reason)
    signal licenseSettingsRequested()
    signal syncNowRequested()
    signal signInRequested()

    function prepareEmbeddedApp(appData) {
        embeddedAppWorkspace.prepareForApp(appData);
    }

    function reloadEmbeddedApp() {
        embeddedAppWorkspace.reloadCurrent();
    }

    function refreshMarket(force) {
        appMarketPage.refreshPage(force === true);
    }

    function openAppMarketTab(tabIndex, focusAppId) {
        appMarketPage.openTab(tabIndex, focusAppId);
    }

    function refreshSkillMarket() {
        skillMarketPage.refreshPage(false);
    }

    function setSkillMarketTab(tabIndex) {
        var idx = Number(tabIndex);
        if (isNaN(idx) || idx < 0 || idx > 4) return;
        skillMarketPage.activeTab = idx;
    }

    function skillMarketActiveTab() {
        return skillMarketPage.activeTab;
    }

    function refreshAdmin() {
        adminManagementPage.refresh();
    }

    function refreshDay() {
        memoryDayPage.requestDate();
        memoryDayPage.requestMonth();
    }

    function refreshDevBranches() {
        devBranchRadarPage.refreshAll();
    }

    function refreshDevSummary() {
        devWorkSummaryPage.refreshSummary();
    }

    function openDevBranchesForRepo(repoPath) {
        devBranchRadarPage.selectRepo(repoPath);
        workspace.routeRequested("tasks.branches");
    }

    function openDevSummaryForRepo(repoPath) {
        devWorkSummaryPage.openForRepo(repoPath);
        workspace.routeRequested("tasks.summary");
    }

    function openDevSummaryForDate(dateKey) {
        devWorkSummaryPage.openForDate(dateKey);
        workspace.routeRequested("tasks.summary");
    }

    function notifyHostFailure(method, message) {
        appMarketPage.handleHostFailure(method, message);
        skillMarketPage.handleHostFailure(method, message);
        devBranchRadarPage.handleHostFailure(method, message);
        devWorkSummaryPage.handleHostFailure(method, message);
        settingsPage.handleHostFailure(method, message);
    }

    function refreshCurrentPage() {
        if (activePage === "platform.home") {
            hostRequested("mcp.local.info", {});
            loadOverviewRequested();
            return;
        }
        if (activePage === "apps.view") {
            embeddedAppWorkspace.reloadCurrent();
            return;
        }
        if (activePage.indexOf("admin.") === 0 && !signedIn) return;
        if (activePage === "memory.overview") memoryOverviewPage.refreshRequested();
        else if (activePage === "memory.day") {
            memoryDayPage.requestDate();
            memoryDayPage.requestMonth();
        } else if (activePage === "memory.records") memoryRecordsPage.loadRequested();
        else if (activePage === "memory.graph") memoryGraphPage.refreshGraphRequested();
        else if (activePage === "memory.tasks") memoryTasksPage.refreshRequested();
        else if (activePage === "memory.experience") experiencePage.loadRequested();
        else if (activePage === "agents.skills") memorySkillsPage.refreshRequested();
        else if (activePage === "memory.review") memoryReviewPage.refreshRequested();
        else if (activePage === "memory.translate") memoryTranslatePage.refreshRequested();
        else if (activePage === "memory.knowledge") knowledgePage.loadRequested();
        else if (activePage === "memory.evidence") {
            evidencePage.loadRequested();
            loadReviewsRequested();
        } else if (activePage === "agents.transfer") hostRequested("memory.info", {});
        else if (activePage === "settings") {
            hostRequested("memory.info", {});
            hostRequested("license.status", {});
            hostRequested("server.config.get", {});
            if (signedIn) settingsPage.refreshRequested();
        }
        else if (activePage === "apps.market") {
            if (typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasOfficialMarket) {
                appMarketPage.refreshPage(true);
            }
        }
        else if (activePage === "skills.market") skillMarketPage.refreshPage(true);
        else if (activePage === "plugins.center") {
            if (typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasPluginSystem) {
                hostRequested("plugins.reload", {});
            }
        }
        else if (activePage.indexOf("admin.") === 0) adminManagementPage.refresh(true);
        else if (activePage === "tasks.branches") devBranchRadarPage.refreshAll();
        else if (activePage === "tasks.summary") devWorkSummaryPage.refreshSummary();
        else if (activePage.indexOf("tasks.") === 0) {
            taskCenterPage.refreshRequested();
        } else if (activePage.indexOf("agents.") === 0) {
            hostRequested("mcp.local.info", {});
            if (signedIn) agentCenterDelegate.refreshRequested();
        }
    }

    function hasVisiblePageLoader() {
        if (activePage === "apps.view") return embeddedAppWorkspace.loading;
        if (activePage === "memory.graph") return graphLoading && (!graphSummaryLoading || graphNodes.length === 0);
        if (activePage === "memory.records" || activePage === "memory.experience" || activePage === "memory.knowledge" || activePage === "memory.evidence") return recordsLoading;
        if (activePage === "tasks.branches") return devBranchRadarPage.scanning && devBranchRadarPage.repos.length === 0;
        if (activePage === "tasks.summary") return devWorkSummaryPage.loading && !(devWorkSummaryPage.summaryData && devWorkSummaryPage.summaryData.ok);
        if (activePage === "memory.tasks" || activePage === "tasks.overview" || activePage.indexOf("tasks.") === 0) return tasksLoading;
        if (activePage === "agents.skills") return skillsLoading;
        if (activePage === "memory.translate") return pendingTranslationLoading;
        if (activePage === "apps.market") return appMarketPage.catalogLoading;
        if (activePage === "skills.market") {
            if (skillMarketPage.activeTab === 4) return skillsLoading;
            return skillMarketPage.loading;
        }
        return false;
    }

    StackLayout {
        anchors.fill: parent
        currentIndex: {
            var p = workspace.activePage;
            var pageKey = p;
            if (p.indexOf("admin.") === 0) {
                pageKey = "admin.apps";
            } else if (p.indexOf("automation.") === 0) {
                pageKey = "automation.approvals";
            } else if (workspace.taskCenterRoutes.indexOf(p) >= 0) {
                pageKey = "tasks.center";
            } else if (workspace.agentCenterRoutes.indexOf(p) >= 0) {
                pageKey = "agents.center";
            }
            return Math.max(0, workspace.routes.indexOf(pageKey));
        }

        PlatformHomePage {
            id: platformHomePage
            Layout.fillWidth: true
            Layout.fillHeight: true
            signedIn: workspace.signedIn
            allowAppMarket: workspace.allowAppMarket
            appListRevision: workspace.appListRevision
            overview: workspace.overview
            graphMemoryTotal: workspace.graphMemoryTotal
            graphRecords: workspace.graphRecords
            records: workspace.records
            tasks: workspace.tasks
            agents: workspace.agents
            connections: workspace.connections
            graphTrendDays: workspace.graphTrendDays
            activeDays: workspace.activeDays
            untrackedRepoAlerts: workspace.untrackedRepoAlerts
            hostResults: workspace.hostResults
            activeEmbeddedApp: workspace.activeEmbeddedApp
            pluginRegistryState: workspace.pluginRegistryState
            onPluginToolInvokeRequested: function(toolName, args, cb) { workspace.pluginToolInvokeRequested(toolName, args, cb) }
            onOpenMemoryRequested: workspace.routeRequested("memory.graph")
            onEmbeddedAppOpenRequested: function(appData) { workspace.embeddedAppOpenRequested(appData) }
            onRouteRequested: function(route) { workspace.routeRequested(route) }
            onToolRequested: function(tool, payload) { workspace.toolRequested(tool, payload) }
            onAppearanceSettingsRequested: workspace.appearanceSettingsRequested()
            onFocusGraphRequested: function(record) { workspace.focusGraphRequested(record) }
            onOperationCompleted: function(message) { workspace.operationCompleted(message) }
        }

        MemoryOverviewPage {
            id: memoryOverviewPage
            Layout.fillWidth: true
            Layout.fillHeight: true
            signedIn: workspace.signedIn
            username: workspace.username
            overview: workspace.overview
            usage: workspace.usage
            records: workspace.records
            tasks: workspace.tasks
            connections: workspace.connections
            devices: workspace.devices
            hostResults: workspace.hostResults
            onRouteRequested: function(route) { workspace.routeRequested(route) }
            onRecordSelected: function(record) { workspace.recordSelected(record) }
            onTaskSelected: function(task) { workspace.taskSelected(task) }
            onAgentFilterRequested: function(agent) { workspace.agentFilterRequested(agent) }
            onRefreshRequested: workspace.loadOverviewRequested()
            onBindEmailRequested: function(reason) { workspace.bindEmailRequested(reason) }
        }

        MemoryDayPage {
            id: memoryDayPage
            Layout.fillWidth: true
            Layout.fillHeight: true
            signedIn: workspace.signedIn
            selectedDate: Qt.formatDate(new Date(), "yyyy-MM-dd")
            dayData: workspace.dayData
            activeDays: workspace.activeDays
            onToolRequested: function(tool, payload) { workspace.toolRequested(tool, payload) }
            onRecordSelected: function(record) { workspace.recordSelected(record) }
            onRefreshRequested: workspace.loadDayRequested()
            onOpenCodeSummaryRequested: function(dateKey) { workspace.openDevSummaryForDate(dateKey) }
        }

        MemoryRecordsPage {
            id: memoryRecordsPage
            Layout.fillWidth: true
            Layout.fillHeight: true
            pageKind: "records"
            signedIn: workspace.signedIn
            overview: workspace.overview
            agents: workspace.agents
            records: workspace.records
            projects: workspace.projects
            tasks: workspace.tasks
            skills: workspace.skills
            selectedRecord: workspace.selectedRecord
            selectedHistory: workspace.selectedHistory
            searchQuery: workspace.searchQuery
            selectedKind: workspace.recordsKindFilter
            selectedProject: workspace.knowledgeProject
            selectedAgent: workspace.selectedSourceAgent
            showTrash: workspace.showTrash
            currentPage: workspace.recordsPage
            total: workspace.recordsTotal
            recordsPartial: workspace.recordsPartial
            recordsLoading: workspace.recordsLoading
            advancedFilters: workspace.advancedFilters
            onRecordSelected: function(record) { workspace.recordSelected(record) }
            onMemoryEditorRequested: function(record) { workspace.memoryEditorRequested(record) }
            onLoadRequested: workspace.loadRecordsRequested()
            onSearchRequested: function(query) { workspace.searchRequested(query) }
            onPageRequested: function(page) { workspace.recordsPageRequested(page) }
            onAdvancedFiltersSubmitted: function(filters) { workspace.advancedFiltersSubmitted(filters) }
            onFiltersChanged: function(kind, project, trash) { workspace.filtersChanged(kind, project, trash) }
            onAgentFilterChanged: function(agent) { workspace.agentFilterChanged(agent) }
            onToolRequested: function(tool, payload) { workspace.toolRequested(tool, payload) }
            onRestoreRequested: function(id) { workspace.restoreRequested(id) }
            onFeedbackRequested: function(useful) { workspace.feedbackRequested(useful) }
            onHistoryRequested: function(entity, id) { workspace.historyRequested(entity, id) }
            onReviewResolved: function(id, resolution) { workspace.reviewResolved(id, resolution) }
            onFocusGraphRequested: function(record) { workspace.focusGraphRequested(record) }
            onSelectionCleared: workspace.recordSelectionCleared()
            onBindEmailRequested: function(reason) { workspace.bindEmailRequested(reason) }
        }

        MemoryGraphPage {
            id: memoryGraphPage
            Layout.fillWidth: true
            Layout.fillHeight: true
            active: workspace.activePage === "memory.graph"
            signedIn: workspace.signedIn
            overview: workspace.overview
            graphNodes: workspace.graphNodes
            graphEdges: workspace.graphEdges
            graphLoading: workspace.graphLoading
            graphTotal: workspace.graphTotal
            graphMemoryTotal: workspace.graphMemoryTotal
            graphMode: workspace.graphMode
            graphTypeCounts: workspace.graphTypeCounts
            graphSourceTotals: workspace.graphSourceTotals
            graphTrendDays: workspace.graphTrendDays
            graphSummaryLoading: workspace.graphSummaryLoading
            graphClusterKind: workspace.graphClusterKind
            graphClusterProject: workspace.graphClusterProject
            graphClusterPage: workspace.graphClusterPage
            graphClusterPageSize: workspace.graphClusterPageSize
            graphClusterTotal: workspace.graphClusterTotal
            graphSearchResults: workspace.graphSearchResults
            graphSearchLoading: workspace.graphSearchLoading
            graphSearchDone: workspace.graphSearchDone
            graphError: workspace.graphError
            searchQuery: workspace.searchQuery
            graphSelectionId: workspace.graphSelectionId
            selectedRecord: workspace.selectedRecord
            selectedHistory: workspace.selectedHistory
            records: workspace.graphRecords
            tasks: workspace.graphClusterTasks
            skills: workspace.graphClusterSkills
            onGraphNodeSelected: function(id) { workspace.graphNodeSelected(id) }
            onClusterRequested: function(kind, page, project) { workspace.graphClusterRequested(kind, page, project) }
            onGlobalRequested: workspace.graphGlobalRequested()
            onSearchRequested: function(query) { workspace.graphSearchRequested(query) }
            onFocusRecordRequested: function(record) { workspace.focusGraphRequested(record) }
            onMemoryEditorRequested: function(record) { workspace.memoryEditorRequested(record) }
            onFeedbackRequested: function(useful) { workspace.feedbackRequested(useful) }
            onHistoryRequested: function(entity, id) { workspace.historyRequested(entity, id) }
            onRefreshGraphRequested: workspace.graphRefreshRequested()
        }

        TaskCenterPage {
            id: memoryTasksPage
            Layout.fillWidth: true
            Layout.fillHeight: true
            signedIn: workspace.signedIn
            tasks: workspace.tasks
            tasksTotal: workspace.tasksTotal
            tasksLoading: workspace.tasksLoading
            untrackedRepoAlerts: workspace.untrackedRepoAlerts
            currentPage: workspace.tasksPage
            route: "memory.tasks"
            selectedTask: workspace.selectedTask
            searchQuery: workspace.taskSearchQuery
            onTaskSelected: function(task) { workspace.taskSelected(task) }
            onTaskEditorRequested: function(task, mode) { workspace.taskEditorRequested(task, mode) }
            onToolRequested: function(tool, payload) { workspace.toolRequested(tool, payload) }
            onRefreshRequested: workspace.loadTasksRequested()
            onSilentRefreshRequested: workspace.silentLoadTasksRequested()
            onPageRequested: function(page) { workspace.taskPageRequested(page) }
            onSearchRequested: function(query) { workspace.taskSearchRequested(query) }
            onBindEmailRequested: function(reason) { workspace.bindEmailRequested(reason) }
        }

        MemoryRecordsPage {
            id: experiencePage
            Layout.fillWidth: true
            Layout.fillHeight: true
            pageKind: "experience"
            signedIn: workspace.signedIn
            overview: workspace.overview
            agents: workspace.agents
            records: workspace.records
            projects: workspace.projects
            tasks: workspace.tasks
            skills: workspace.skills
            selectedRecord: workspace.selectedRecord
            selectedHistory: workspace.selectedHistory
            searchQuery: workspace.searchQuery
            selectedKind: ""
            selectedProject: workspace.knowledgeProject
            selectedAgent: workspace.selectedSourceAgent
            showTrash: workspace.showTrash
            currentPage: workspace.recordsPage
            total: workspace.recordsTotal
            recordsPartial: workspace.recordsPartial
            recordsLoading: workspace.recordsLoading
            advancedFilters: workspace.advancedFilters
            onRecordSelected: function(record) { workspace.recordSelected(record) }
            onMemoryEditorRequested: function(record) { workspace.memoryEditorRequested(record) }
            onLoadRequested: workspace.loadRecordsRequested()
            onSearchRequested: function(query) { workspace.searchRequested(query) }
            onPageRequested: function(page) { workspace.recordsPageRequested(page) }
            onAdvancedFiltersSubmitted: function(filters) { workspace.advancedFiltersSubmitted(filters) }
            onFiltersChanged: function(kind, project, trash) { workspace.filtersChanged(kind, project, trash) }
            onAgentFilterChanged: function(agent) { workspace.agentFilterChanged(agent) }
            onToolRequested: function(tool, payload) { workspace.toolRequested(tool, payload) }
            onRestoreRequested: function(id) { workspace.restoreRequested(id) }
            onFeedbackRequested: function(useful) { workspace.feedbackRequested(useful) }
            onHistoryRequested: function(entity, id) { workspace.historyRequested(entity, id) }
            onReviewResolved: function(id, resolution) { workspace.reviewResolved(id, resolution) }
            onFocusGraphRequested: function(record) { workspace.focusGraphRequested(record) }
            onSelectionCleared: workspace.recordSelectionCleared()
            onBindEmailRequested: function(reason) { workspace.bindEmailRequested(reason) }
        }

        MemorySkillsPage {
            id: memorySkillsPage
            Layout.fillWidth: true
            Layout.fillHeight: true
            signedIn: workspace.signedIn
            busy: workspace.busy
            errorText: workspace.errorText
            skills: workspace.skills
            skillsTotal: workspace.skillsTotal
            skillsPage: workspace.skillsPage
            skillsLoading: workspace.skillsLoading
            skillDetail: workspace.skillDetail
            skillDetailLoading: workspace.skillDetailLoading
            hostResults: workspace.hostResults
            lastHostMethod: workspace.lastHostMethod
            onSkillSelected: function(skill) { workspace.skillSelected(skill) }
            onSkillPrefetchRequested: function(skill) { workspace.skillPrefetchRequested(skill) }
            onSkillEditorRequested: function(skill) { workspace.skillEditorRequested(skill) }
            onToolRequested: function(tool, payload) { workspace.toolRequested(tool, payload) }
            onHostRequested: function(method, payload) { workspace.hostRequested(method, payload) }
            onPageRequested: function(page) { workspace.skillsPageRequested(page) }
            onRefreshRequested: workspace.loadSkillsRequested()
            onBindEmailRequested: function(reason) { workspace.bindEmailRequested(reason) }
        }

        MemoryReviewPage {
            id: memoryReviewPage
            Layout.fillWidth: true
            Layout.fillHeight: true
            signedIn: workspace.signedIn
            reviews: workspace.reviews
            pendingTranslation: workspace.pendingTranslation
            hostResults: workspace.hostResults
            lastHostMethod: workspace.lastHostMethod
            onResolveRequested: function(id, resolution) { workspace.reviewResolved(id, resolution) }
            onRecordSelected: function(record) { workspace.recordSelected(record) }
            onRefreshRequested: workspace.loadReviewsRequested()
            onRouteRequested: function(route) { workspace.routeRequested(route) }
            onHostRequested: function(method, payload) { workspace.hostRequested(method, payload) }
        }

        MemoryTranslatePage {
            id: memoryTranslatePage
            Layout.fillWidth: true
            Layout.fillHeight: true
            signedIn: workspace.signedIn
            records: workspace.pendingTranslation
            total: workspace.pendingTranslationTotal
            currentPage: workspace.translationPage
            loading: workspace.pendingTranslationLoading
            onRecordSelected: function(record) { workspace.recordSelected(record) }
            onTranslationRequested: function(record) { workspace.translationRequested(record) }
            onRefreshRequested: workspace.loadTranslationRequested()
            onPageRequested: function(page) { workspace.translationPageRequested(page) }
        }

        MemoryTransferPage {
            Layout.fillWidth: true
            Layout.fillHeight: true
            signedIn: workspace.signedIn
            busy: workspace.busy
            errorText: workspace.errorText
            hostResults: workspace.hostResults
            lastHostMethod: workspace.lastHostMethod
            onHostRequested: function(method, payload) { workspace.hostRequested(method, payload) }
            onBindEmailRequested: function(reason) { workspace.bindEmailRequested(reason) }
        }

        MemoryRecordsPage {
            id: knowledgePage
            Layout.fillWidth: true
            Layout.fillHeight: true
            pageKind: "knowledge"
            signedIn: workspace.signedIn
            overview: workspace.overview
            agents: workspace.agents
            records: workspace.records
            projects: workspace.projects
            tasks: workspace.tasks
            skills: workspace.skills
            selectedRecord: workspace.selectedRecord
            selectedHistory: workspace.selectedHistory
            reviews: workspace.reviews
            pendingTranslation: workspace.pendingTranslation
            searchQuery: workspace.searchQuery
            selectedKind: workspace.knowledgeKind
            selectedProject: workspace.knowledgeProject
            selectedAgent: workspace.selectedSourceAgent
            showTrash: workspace.showTrash
            currentPage: workspace.recordsPage
            total: workspace.recordsTotal
            recordsPartial: workspace.recordsPartial
            recordsLoading: workspace.recordsLoading
            advancedFilters: workspace.advancedFilters
            onRecordSelected: function(record) { workspace.recordSelected(record) }
            onMemoryEditorRequested: function(record) { workspace.memoryEditorRequested(record) }
            onLoadRequested: function() { workspace.loadRecordsRequested(); workspace.loadReviewsRequested() }
            onSearchRequested: function(query) { workspace.searchRequested(query) }
            onPageRequested: function(page) { workspace.recordsPageRequested(page) }
            onAdvancedFiltersSubmitted: function(filters) { workspace.advancedFiltersSubmitted(filters) }
            onFiltersChanged: function(kind, project, trash) { workspace.filtersChanged(kind, project, trash) }
            onAgentFilterChanged: function(agent) { workspace.agentFilterChanged(agent) }
            onToolRequested: function(tool, payload) { workspace.toolRequested(tool, payload) }
            onRestoreRequested: function(id) { workspace.restoreRequested(id) }
            onFeedbackRequested: function(useful) { workspace.feedbackRequested(useful) }
            onHistoryRequested: function(entity, id) { workspace.historyRequested(entity, id) }
            onReviewResolved: function(id, resolution) { workspace.reviewResolved(id, resolution) }
            onFocusGraphRequested: function(record) { workspace.focusGraphRequested(record) }
            onSelectionCleared: workspace.recordSelectionCleared()
            onBindEmailRequested: function(reason) { workspace.bindEmailRequested(reason) }
        }

        MemoryRecordsPage {
            id: evidencePage
            Layout.fillWidth: true
            Layout.fillHeight: true
            pageKind: "evidence"
            signedIn: workspace.signedIn
            overview: workspace.overview
            agents: workspace.agents
            records: workspace.records
            projects: workspace.projects
            tasks: workspace.tasks
            skills: workspace.skills
            selectedRecord: workspace.selectedRecord
            selectedHistory: workspace.selectedHistory
            searchQuery: workspace.searchQuery
            selectedKind: ""
            selectedProject: workspace.knowledgeProject
            selectedAgent: workspace.selectedSourceAgent
            showTrash: workspace.showTrash
            currentPage: workspace.recordsPage
            total: workspace.recordsTotal
            recordsPartial: workspace.recordsPartial
            recordsLoading: workspace.recordsLoading
            advancedFilters: workspace.advancedFilters
            onRecordSelected: function(record) { workspace.recordSelected(record) }
            onMemoryEditorRequested: function(record) { workspace.memoryEditorRequested(record) }
            onLoadRequested: workspace.loadRecordsRequested()
            onSearchRequested: function(query) { workspace.searchRequested(query) }
            onPageRequested: function(page) { workspace.recordsPageRequested(page) }
            onAdvancedFiltersSubmitted: function(filters) { workspace.advancedFiltersSubmitted(filters) }
            onFiltersChanged: function(kind, project, trash) { workspace.filtersChanged(kind, project, trash) }
            onAgentFilterChanged: function(agent) { workspace.agentFilterChanged(agent) }
            onToolRequested: function(tool, payload) { workspace.toolRequested(tool, payload) }
            onRestoreRequested: function(id) { workspace.restoreRequested(id) }
            onFeedbackRequested: function(useful) { workspace.feedbackRequested(useful) }
            onHistoryRequested: function(entity, id) { workspace.historyRequested(entity, id) }
            onReviewResolved: function(id, resolution) { workspace.reviewResolved(id, resolution) }
            onFocusGraphRequested: function(record) { workspace.focusGraphRequested(record) }
            onSelectionCleared: workspace.recordSelectionCleared()
            onBindEmailRequested: function(reason) { workspace.bindEmailRequested(reason) }
        }

        SettingsPage {
            id: settingsPage
            Layout.fillWidth: true
            Layout.fillHeight: true
            signedIn: workspace.signedIn
            proLicensed: workspace.proLicensed
            allowAppMarket: workspace.allowAppMarket
            allowCustomServer: workspace.allowCustomServer
            syncingCloud: workspace.syncingCloud
            requestedSection: workspace.settingsInitialSection
            email: workspace.email
            updateRestartPending: workspace.updateRestartPending
            username: workspace.username
            displayName: workspace.displayName
            accountRole: workspace.accountRole
            superAdmin: workspace.superAdmin
            server: workspace.server
            deviceId: workspace.deviceId
            deviceName: workspace.deviceName
            deviceBound: workspace.deviceBound
            hostResults: workspace.hostResults
            lastHostMethod: workspace.lastHostMethod
            connections: workspace.connections
            devices: workspace.devices
            onRouteRequested: function(route) { workspace.routeRequested(route) }
            onRefreshRequested: workspace.loadAgentsRequested()
            onHostRequested: function(method, payload) { workspace.hostRequested(method, payload) }
            onSignOutRequested: workspace.signOutRequested()
            onSignInRequested: workspace.signInRequested()
            onSyncNowRequested: workspace.syncNowRequested()
            onBeginnerGuideRequested: workspace.beginnerGuideRequested()
            onBindEmailRequested: function(reason) { workspace.bindEmailRequested(reason) }
            onOperationCompleted: function(message) { workspace.operationCompleted(message) }
        }

        TaskCenterPage {
            id: taskCenterPage
            Layout.fillWidth: true
            Layout.fillHeight: true
            route: workspace.taskCenterRoutes.indexOf(workspace.activePage) >= 0
                ? workspace.activePage : "tasks.overview"
            signedIn: workspace.signedIn
            tasks: workspace.tasks
            tasksTotal: workspace.tasksTotal
            tasksLoading: workspace.tasksLoading
            untrackedRepoAlerts: workspace.untrackedRepoAlerts
            currentPage: workspace.tasksPage
            selectedTask: workspace.selectedTask
            searchQuery: workspace.taskSearchQuery
            onTaskSelected: function(task) { workspace.taskSelected(task) }
            onTaskEditorRequested: function(task, mode) { workspace.taskEditorRequested(task, mode) }
            onToolRequested: function(tool, payload) { workspace.toolRequested(tool, payload) }
            onRefreshRequested: workspace.loadTasksRequested()
            onSilentRefreshRequested: workspace.silentLoadTasksRequested()
            onPageRequested: function(page) { workspace.taskPageRequested(page) }
            onSearchRequested: function(query) { workspace.taskSearchRequested(query) }
            onBindEmailRequested: function(reason) { workspace.bindEmailRequested(reason) }
        }

        AgentCenterPage {
            id: agentCenterDelegate
            Layout.fillWidth: true
            Layout.fillHeight: true
            route: workspace.agentCenterRoutes.indexOf(workspace.activePage) >= 0
                ? workspace.activePage : "agents.overview"
            activePage: workspace.activePage
            selectedPermissionAgent: workspace.selectedAgentForPermissions
            onSelectedPermissionAgentChanged: {
                if (workspace.selectedAgentForPermissions !== agentCenterDelegate.selectedPermissionAgent) {
                    workspace.selectedAgentForPermissions = agentCenterDelegate.selectedPermissionAgent;
                }
            }
            Connections {
                target: workspace
                function onSelectedAgentForPermissionsChanged() {
                    if (agentCenterDelegate.selectedPermissionAgent !== workspace.selectedAgentForPermissions) {
                        agentCenterDelegate.selectedPermissionAgent = workspace.selectedAgentForPermissions;
                    }
                }
            }
            signedIn: workspace.signedIn
            agents: workspace.agents
            connections: workspace.connections
            devices: workspace.devices
            usage: workspace.usage
            hostResults: workspace.hostResults
            lastHostMethod: workspace.lastHostMethod
            server: workspace.server
            deviceId: workspace.deviceId
            deviceName: workspace.deviceName
            appsMcpDeviceId: workspace.appsMcpDeviceId
            appsMcpDeviceName: workspace.appsMcpDeviceName
            newToken: workspace.newToken
            tokens: workspace.tokens
            searchQuery: workspace.searchQuery
            onboardingGuideActive: workspace.onboardingGuideActive
            onboardingAgentInstalled: workspace.onboardingAgentInstalled
            onboardingInstallSummary: workspace.onboardingInstallSummary
            onToolRequested: function(tool, payload) { workspace.toolRequested(tool, payload) }
            onHostRequested: function(method, payload) { workspace.hostRequested(method, payload) }
            onRouteRequested: function(route) { workspace.routeRequested(route) }
            onRefreshRequested: workspace.loadAgentsRequested()
            onOnboardingOpenRequested: workspace.onboardingOpenRequested()
            onOnboardingDismissRequested: workspace.onboardingDismissRequested()
            onBindEmailRequested: function(reason) { workspace.bindEmailRequested(reason) }
            onOperationCompleted: function(message) { workspace.operationCompleted(message) }
        }

        Item {
            id: appMarketPage
            Layout.fillWidth: true
            Layout.fillHeight: true
            readonly property var inner: appMarketLoader.item
            readonly property int activeTab: inner ? inner.activeTab : 1
            readonly property bool catalogLoading: inner ? inner.catalogLoading : false
            property int pendingTab: -1
            property string pendingFocusAppId: ""
            function refreshPage(force) { if (inner && typeof inner.refreshPage === "function") inner.refreshPage(force === true); }
            function openTab(tabIndex, focusAppId) {
                var idx = Number(tabIndex);
                var fid = String(focusAppId || "");
                if (inner && typeof inner.openMarketTab === "function") {
                    pendingTab = -1;
                    pendingFocusAppId = "";
                    inner.openMarketTab(idx, fid);
                } else {
                    pendingTab = idx;
                    pendingFocusAppId = fid;
                }
            }
            function handleHostFailure(method, message) { if (inner && typeof inner.handleHostFailure === "function") inner.handleHostFailure(method, message); }
            function filteredCatalogApps() { return (inner && typeof inner.filteredCatalogApps === "function") ? inner.filteredCatalogApps() : []; }
            function syncBindings(onlyHostUpdated) {
                if (!inner) return;
                if (workspace.activePage !== "apps.market" && inner.activeInstallJobCount === 0) return;
                if (onlyHostUpdated === true
                    && workspace.lastHostMethod !== "apps.marketplace.catalog"
                    && workspace.lastHostMethod !== "apps.marketplace.submit"
                    && workspace.lastHostMethod !== "apps.action.authorize"
                    && inner.catalogLoaded) {
                    return;
                }
                inner.adminMode = workspace.signedIn && workspace.superAdmin;
                inner.signedIn = workspace.signedIn;
                inner.appMarketLicensed = workspace.proLicensed || (workspace.signedIn && workspace.superAdmin);
                inner.proIncludesPaidSubapps = workspace.proIncludesPaidSubapps;
                inner.unlockedSubApps = workspace.unlockedSubApps;
                inner.username = workspace.username;
                inner.activeEmbeddedAppId = workspace.activeEmbeddedApp
                    ? String(workspace.activeEmbeddedApp.id || "")
                    : (workspace.returnEmbeddedApp ? String(workspace.returnEmbeddedApp.id || "") : "");
                inner.searchQuery = workspace.marketSearchQuery;
                inner.hostResults = workspace.hostResults;
                inner.lastHostMethod = workspace.lastHostMethod;
                inner.errorText = workspace.errorText;
            }
            Loader {
                id: appMarketLoader
                anchors.fill: parent
                active: typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasOfficialMarket
                source: active ? "AppMarketPage.qml" : ""
                onLoaded: {
                    appMarketPage.syncBindings(false);
                    if (appMarketPage.pendingTab >= 0 && appMarketPage.inner && typeof appMarketPage.inner.openMarketTab === "function") {
                        var tIdx = appMarketPage.pendingTab;
                        var fId = appMarketPage.pendingFocusAppId;
                        appMarketPage.pendingTab = -1;
                        appMarketPage.pendingFocusAppId = "";
                        appMarketPage.inner.openMarketTab(tIdx, fId);
                    }
                }
            }
            Connections {
                target: workspace
                function onActivePageChanged() { if (workspace.activePage === "apps.market") appMarketPage.syncBindings(false); }
                function onSignedInChanged() { appMarketPage.syncBindings(false); }
                function onSuperAdminChanged() { appMarketPage.syncBindings(false); }
                function onProLicensedChanged() { appMarketPage.syncBindings(false); }
                function onProIncludesPaidSubappsChanged() { appMarketPage.syncBindings(false); }
                function onUnlockedSubAppsChanged() { appMarketPage.syncBindings(false); }
                function onUsernameChanged() { appMarketPage.syncBindings(false); }
                function onActiveEmbeddedAppChanged() { appMarketPage.syncBindings(false); }
                function onReturnEmbeddedAppChanged() { appMarketPage.syncBindings(false); }
                function onMarketSearchQueryChanged() { appMarketPage.syncBindings(false); }
                function onHostResultsChanged() { appMarketPage.syncBindings(true); }
                function onLastHostMethodChanged() { appMarketPage.syncBindings(true); }
                function onErrorTextChanged() { appMarketPage.syncBindings(false); }
            }
            Connections {
                target: appMarketLoader.item
                ignoreUnknownSignals: true
                function onRouteRequested(route) { workspace.routeRequested(route); }
                function onHostRequested(method, payload) { workspace.hostRequested(method, payload); }
                function onAppOpenRequested(appData) { workspace.embeddedAppOpenRequested(appData); }
                function onAppStopRequested(appData) { workspace.embeddedAppStopRequested(appData); }
                function onAppExternalLaunchRequested(appData) { workspace.externalAppLaunchRequested(appData); }
                function onStandaloneAppLaunchRequested(appData) { workspace.standaloneAppLaunchRequested(appData); }
                function onStandaloneShortcutCreateRequested(appData) { workspace.standaloneShortcutCreateRequested(appData); }
                function onStandaloneShortcutRevealRequested(appData) { workspace.standaloneShortcutRevealRequested(appData); }
                function onStandaloneShortcutRemoveRequested(appData) { workspace.standaloneShortcutRemoveRequested(appData); }
                function onSearchCleared() { workspace.marketSearchCleared(); }
                function onOperationCompleted(message) { workspace.operationCompleted(message); }
                function onBindEmailRequested(reason) { workspace.bindEmailRequested(reason); }
                function onLicenseSettingsRequested() { workspace.licenseSettingsRequested(); }
            }
        }

        SkillMarketPage {
            id: skillMarketPage
            Layout.fillWidth: true
            Layout.fillHeight: true
            adminMode: workspace.signedIn && workspace.superAdmin
            signedIn: workspace.signedIn
            busy: workspace.busy
            errorText: workspace.errorText
            username: workspace.username
            searchQuery: workspace.skillMarketSearchQuery
            installedSkills: workspace.skills
            skillsTotal: workspace.skillsTotal
            skillsPage: workspace.skillsPage
            skillsLoading: workspace.skillsLoading
            skillDetail: workspace.skillDetail
            skillDetailLoading: workspace.skillDetailLoading
            storeSkills: workspace.storeSkills
            hostResults: workspace.hostResults
            lastHostMethod: workspace.lastHostMethod
            onRouteRequested: function(route) { workspace.routeRequested(route) }
            onHostRequested: function(method, payload) { workspace.hostRequested(method, payload) }
            onToolRequested: function(tool, payload) { workspace.toolRequested(tool, payload) }
            onSearchCleared: workspace.skillMarketSearchCleared()
            onOperationCompleted: function(message) { workspace.operationCompleted(message) }
            onBindEmailRequested: function(reason) { workspace.bindEmailRequested(reason) }
            onSkillSelected: function(skill) { workspace.skillSelected(skill) }
            onSkillPrefetchRequested: function(skill) { workspace.skillPrefetchRequested(skill) }
            onSkillEditorRequested: function(skill) { workspace.skillEditorRequested(skill) }
            onSkillsPageRequested: function(page) { workspace.skillsPageRequested(page) }
            onSkillsRefreshRequested: workspace.loadSkillsRequested()
        }

        Item {
            id: adminManagementPage
            Layout.fillWidth: true
            Layout.fillHeight: true
            property bool everOpened: false
            readonly property var inner: adminManagementLoader.item
            function refresh(force) { if (inner && typeof inner.refresh === "function") inner.refresh(force); }
            function syncBindings() {
                if (!inner) return;
                var isAdminRoute = workspace.activePage.indexOf("admin.") === 0;
                if (!isAdminRoute && !inner.active) return;
                inner.active = isAdminRoute;
                inner.route = workspace.activePage === "admin.apps" ? "admin.market" : workspace.activePage;
                inner.signedIn = workspace.signedIn;
                inner.username = workspace.username;
                inner.accountRole = workspace.accountRole;
                inner.superAdmin = workspace.superAdmin;
                inner.hostResults = workspace.hostResults;
                inner.lastHostMethod = workspace.lastHostMethod;
                inner.errorText = workspace.errorText;
            }
            Loader {
                id: adminManagementLoader
                anchors.fill: parent
                active: adminManagementPage.everOpened && (typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasAdminConsole)
                source: active ? "AdminManagementPage.qml" : ""
                onLoaded: adminManagementPage.syncBindings()
            }
            Connections {
                target: workspace
                function onActivePageChanged() {
                    if (workspace.activePage.indexOf("admin.") === 0) adminManagementPage.everOpened = true;
                    adminManagementPage.syncBindings();
                }
                function onSignedInChanged() { adminManagementPage.syncBindings(); }
                function onUsernameChanged() { adminManagementPage.syncBindings(); }
                function onAccountRoleChanged() { adminManagementPage.syncBindings(); }
                function onSuperAdminChanged() { adminManagementPage.syncBindings(); }
                function onHostResultsChanged() { adminManagementPage.syncBindings(); }
                function onLastHostMethodChanged() { adminManagementPage.syncBindings(); }
                function onErrorTextChanged() { adminManagementPage.syncBindings(); }
            }
            Connections {
                target: adminManagementLoader.item
                ignoreUnknownSignals: true
                function onHostRequested(method, payload) { workspace.hostRequested(method, payload); }
                function onRouteRequested(route) { workspace.routeRequested(route); }
            }
        }

        EmbeddedAppWorkspace {
            id: embeddedAppWorkspace
            Layout.fillWidth: true
            Layout.fillHeight: true
            app: workspace.activeEmbeddedApp
            active: workspace.activePage === "apps.view"
            refreshing: workspace.refreshing
            overlayOpen: workspace.overlayOpen
            aiPaused: workspace.aiControlPaused
            aiStopped: workspace.aiControlStopped
            standaloneMode: workspace.standaloneMode
            missingStandaloneAppId: workspace.missingStandaloneAppId
            onBackRequested: workspace.routeRequested("platform.home")
            onMarketRequested: workspace.routeRequested("apps.market")
            onCloseAppRequested: workspace.embeddedAppCloseRequested()
            onStopAppRequested: function(appData) { workspace.embeddedAppStopRequested(appData) }
            onMainPlatformLaunchRequested: workspace.mainPlatformLaunchRequested()
            onRouteRequested: function(route) { workspace.routeRequested(route) }
            onExternalLaunchRequested: function(appData) { workspace.externalAppLaunchRequested(appData) }
            onStandaloneLaunchRequested: function(appData) { workspace.standaloneAppLaunchRequested(appData) }
            onStandaloneShortcutCreateRequested: function(appData) { workspace.standaloneShortcutCreateRequested(appData) }
            onStandaloneShortcutRevealRequested: function(appData) { workspace.standaloneShortcutRevealRequested(appData) }
            onStandaloneShortcutRemoveRequested: function(appData) { workspace.standaloneShortcutRemoveRequested(appData) }
            onOpenAiZoneRequested: workspace.openAiZoneRequested()
            onOperationCompleted: function(message) { workspace.operationCompleted(message) }
        }

        DevBranchRadarPage {
            id: devBranchRadarPage
            Layout.fillWidth: true
            Layout.fillHeight: true
            hostResults: workspace.hostResults
            lastHostMethod: workspace.lastHostMethod
            busy: workspace.busy
            onHostRequested: function(m, p) { workspace.hostRequested(m, p) }
            onNotifyRequested: function(msg) { workspace.operationCompleted(msg) }
            onOpenSummaryRequested: function(rp) { workspace.openDevSummaryForRepo(rp) }
        }

        DevWorkSummaryPage {
            id: devWorkSummaryPage
            Layout.fillWidth: true
            Layout.fillHeight: true
            hostResults: workspace.hostResults
            lastHostMethod: workspace.lastHostMethod
            busy: workspace.busy
            onHostRequested: function(m, p) { workspace.hostRequested(m, p) }
            onToolRequested: function(t, p) { workspace.toolRequested(t, p) }
            onNotifyRequested: function(msg) { workspace.operationCompleted(msg) }
            onOpenBranchesRequested: function(rp) { workspace.openDevBranchesForRepo(rp) }
        }

        Item {
            id: pluginCenterPage
            Layout.fillWidth: true
            Layout.fillHeight: true
            readonly property var inner: pluginCenterLoader.item
            function syncBindings() {
                if (!inner) return;
                inner.signedIn = workspace.signedIn;
                inner.hostResults = workspace.hostResults;
                inner.lastHostMethod = workspace.lastHostMethod;
                inner.searchQuery = workspace.pluginSearchQuery;
            }
            Loader {
                id: pluginCenterLoader
                anchors.fill: parent
                active: typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasPluginSystem
                source: active ? "PluginCenterPage.qml" : ""
                onLoaded: pluginCenterPage.syncBindings()
            }
            Connections {
                target: workspace
                function onSignedInChanged() { pluginCenterPage.syncBindings(); }
                function onHostResultsChanged() { pluginCenterPage.syncBindings(); }
                function onLastHostMethodChanged() { pluginCenterPage.syncBindings(); }
                function onPluginSearchQueryChanged() { pluginCenterPage.syncBindings(); }
            }
            Connections {
                target: pluginCenterLoader.item
                ignoreUnknownSignals: true
                function onHostRequested(m, p) { workspace.hostRequested(m, p); }
                function onRouteRequested(route) { workspace.routeRequested(route); }
                function onPluginToolInvokeRequested(toolName, args, cb) { workspace.pluginToolInvokeRequested(toolName, args, cb); }
                function onBindEmailRequested(reason) { workspace.bindEmailRequested(reason); }
            }
        }

        Item {
            id: automationCenterPage
            Layout.fillWidth: true
            Layout.fillHeight: true
            readonly property var inner: automationCenterLoader.item
            function syncBindings() {
                if (!inner) return;
                inner.route = workspace.activePage;
                inner.signedIn = workspace.signedIn;
                inner.username = workspace.username;
                inner.email = workspace.email;
                inner.hostResults = workspace.hostResults;
                inner.lastHostMethod = workspace.lastHostMethod;
            }
            Loader {
                id: automationCenterLoader
                anchors.fill: parent
                active: typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasAutomationSuite
                source: active ? "AutomationCenterPage.qml" : ""
                onLoaded: automationCenterPage.syncBindings()
            }
            Connections {
                target: workspace
                function onActivePageChanged() { automationCenterPage.syncBindings(); }
                function onSignedInChanged() { automationCenterPage.syncBindings(); }
                function onUsernameChanged() { automationCenterPage.syncBindings(); }
                function onEmailChanged() { automationCenterPage.syncBindings(); }
                function onHostResultsChanged() { automationCenterPage.syncBindings(); }
                function onLastHostMethodChanged() { automationCenterPage.syncBindings(); }
            }
            Connections {
                target: automationCenterLoader.item
                ignoreUnknownSignals: true
                function onHostRequested(m, p) { workspace.hostRequested(m, p); }
                function onBindEmailRequested(reason) { workspace.bindEmailRequested(reason); }
                function onRouteRequested(route) { workspace.routeRequested(route); }
                function onOperationCompleted(msg) { workspace.operationCompleted(msg); }
            }
        }
    }

    onActivePageChanged: {
        previousPage = activePage;
        workspace.opacity = 1;
    }

    function openNewOpenIdeWindow(projectPath) {
        embeddedAppWorkspace.openNewOpenIdeWindow(projectPath || "");
    }
    function pickProjectForNewOpenIdeWindow() {
        embeddedAppWorkspace.pickProjectForNewOpenIdeWindow();
    }
    function pickAndImportIdeaProject() {
        embeddedAppWorkspace.pickAndImportIdeaProject();
    }
}
