import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Item {
    id: page

    property bool signedIn: false
    property string route: "agents.overview"
    property string activePage: ""
    property var agents: []
    property var connections: []
    property var devices: []
    property var hostResults: ({})
    property string lastHostMethod: ""
    property string server: ""
    property string deviceId: ""
    property string deviceName: ""
    property string appsMcpDeviceId: ""
    property string appsMcpDeviceName: ""
    property string newToken: ""
    property var tokens: []
    property var usage: ({})
    property string searchQuery: ""
    property int connectionManageTab: 0
    property string mcpPermissionMode: "approve_actions"
    property string mcpTaskMode: "isolated"
    property string mcpAntiSkipMode: "smart"
    property string mcpToolExposureMode: "on_demand"
    property var hookStatus: ({})
    property bool mcpPaused: false
    property bool mcpStopped: false
    property bool confirmAllowAllOpen: false
    property bool onboardingGuideActive: false
    property bool onboardingAgentInstalled: false
    property string onboardingInstallSummary: ""
    property var appCapabilities: appRegistry.listAppAiCapabilitiesForAgent("")
    property string expandedCapabilityAppId: ""
    property string selectedPermissionAgent: "__default__"
    property string selectedAgentAccessDraft: "allow"
    property string selectedAgentProjectsDraft: ""
    property var modelProviders: []
    property var modelPresets: []
    property var activeModel: ({})
    property bool providerEditorOpen: false
    property string editingProviderId: ""
    property string providerNameDraft: ""
    property string providerPresetDraft: "openai"
    property string providerProtocolDraft: "openai"
    property string providerBaseUrlDraft: ""
    property string providerApiKeyDraft: ""
    property bool providerHasSavedKey: false
    property bool providerShowApiKey: false
    property string providerModelsDraft: ""
    property string providerDefaultModelDraft: ""
    property string providerNotice: ""
    property bool providerNoticeError: false
    property string testingProviderId: ""
    property var discoveredModelsByProvider: ({})
    readonly property var tokenTelemetry: {
        var direct = page.hostResults && page.hostResults["memory.agent_token_telemetry"];
        if (direct && direct.ok) return direct;
        var detected = (page.hostResults && (page.hostResults["memory.detect_agents"] || page.hostResults["memory.detectAgents"])) || ({});
        return (detected && detected.tokenTelemetry) || ({});
    }
    property bool tokenTelemetryRefreshing: false
    property bool tokenQuotaOptimizing: false

    signal toolRequested(string tool, var payload)
    signal hostRequested(string method, var payload)
    signal routeRequested(string route)
    signal refreshRequested()
    signal onboardingOpenRequested()
    signal onboardingDismissRequested()
    signal bindEmailRequested(string reason)
    signal operationCompleted(string message)

    function activeTargetAgentName() {
        return page.selectedPermissionAgent === "__default__" ? "" : String(page.selectedPermissionAgent || "");
    }

    function refreshCapabilitiesForSelectedAgent() {
        page.appCapabilities = appRegistry.listAppAiCapabilitiesForAgent(activeTargetAgentName());
    }

    function permissionAgentChoices() {
        var choices = [{
            id: "__default__",
            label: qsTr("全部 Agent（默认策略）"),
            access: "",
            projects: [],
            isDefault: true,
            connected: false
        }];
        var seen = {"__default__": true};
        var liveAgents = toList(page.agents);
        for (var i = 0; i < liveAgents.length; i++) {
            var ag = liveAgents[i];
            var nm = String((ag && ag.name) || "").trim();
            if (!nm) continue;
            var key = nm.toLowerCase();
            if (seen[key]) continue;
            seen[key] = true;
            choices.push({
                id: nm,
                label: nm,
                access: String(ag.access || "read_only"),
                projects: toList(ag.projects),
                isDefault: false,
                connected: true
            });
        }
        return choices;
    }

    function selectedAgentRecord() {
        var list = permissionAgentChoices();
        var target = String(page.selectedPermissionAgent || "__default__").toLowerCase();
        for (var i = 0; i < list.length; i++) {
            if (String(list[i].id || "").toLowerCase() === target) return list[i];
        }
        return list[0];
    }

    function selectedPermissionAgentLabel() {
        var rec = selectedAgentRecord();
        return rec ? String(rec.label || rec.id || qsTr("全部 Agent（默认策略）")) : qsTr("全部 Agent（默认策略）");
    }

    function syncSelectedAgentDraft() {
        var rec = selectedAgentRecord();
        if (!rec || rec.isDefault) {
            selectedAgentAccessDraft = "allow";
            selectedAgentProjectsDraft = "";
            return;
        }
        selectedAgentAccessDraft = String(rec.access || "read_only");
        selectedAgentProjectsDraft = toList(rec.projects).join(", ");
    }

    onSelectedPermissionAgentChanged: {
        syncSelectedAgentDraft();
        refreshCapabilitiesForSelectedAgent();
    }
    onAgentsChanged: {
        if (page.selectedPermissionAgent !== "__default__") {
            var list = permissionAgentChoices();
            var target = String(page.selectedPermissionAgent || "").toLowerCase();
            var stillConnected = false;
            for (var i = 0; i < list.length; i++) {
                if (!list[i].isDefault && String(list[i].id || "").toLowerCase() === target) {
                    stillConnected = true;
                    break;
                }
            }
            if (!stillConnected) {
                page.selectedPermissionAgent = "__default__";
                return;
            }
        }
        syncSelectedAgentDraft();
    }

    function syncActivityState() {
        if (!memoryBridge.ready) return;
        memoryBridge.call("mcp.activity.read", {});
        memoryBridge.call("mcp.hooks.status", {});
        memoryBridge.call("memory.agent_token_telemetry", {});
    }

    function refreshTokenTelemetry() {
        page.tokenTelemetryRefreshing = true;
        page.hostRequested("memory.agent_token_telemetry", {});
    }

    function optimizeAgentsQuota() {
        page.tokenQuotaOptimizing = true;
        page.hostRequested("memory.optimize_agents_quota", {});
    }

    function formatCompactTokens(n) {
        var v = Number(n || 0);
        if (!isFinite(v) || v <= 0) return "0";
        if (v >= 1000000000) return (v / 1000000000).toFixed(2) + "B";
        if (v >= 1000000) return (v / 1000000).toFixed(1) + "M";
        if (v >= 1000) return (v / 1000).toFixed(1) + "K";
        return String(Math.round(v));
    }

    onHostResultsChanged: {
        if (page.tokenTelemetryRefreshing && (page.lastHostMethod === "memory.agent_token_telemetry" || page.lastHostMethod === "memory.detect_agents")) {
            page.tokenTelemetryRefreshing = false;
        }
        if (page.tokenQuotaOptimizing && (page.lastHostMethod === "memory.optimize_agents_quota" || page.lastHostMethod === "memory.optimizeAgentsQuota")) {
            page.tokenQuotaOptimizing = false;
        }
    }

    function refreshHookStatus() {
        if (!memoryBridge.ready) return;
        memoryBridge.call("mcp.hooks.status", {});
    }

    function syncAgentHooks() {
        if (!memoryBridge.ready) return;
        memoryBridge.call("mcp.hooks.sync", {});
    }

    function controlActivity(action, extra) {
        if (!memoryBridge.ready) return;
        var payload = Object.assign({action: action}, extra || ({}));
        memoryBridge.call("mcp.activity.control", payload);
    }

    Component.onCompleted: {
        refreshCapabilitiesForSelectedAgent();
        syncSelectedAgentDraft();
        refreshModelProviders();
        Qt.callLater(syncActivityState);
    }

    Connections {
        target: appRegistry
        function onAppsChanged() { page.refreshCapabilitiesForSelectedAgent(); }
        function onModelProvidersChanged() { page.refreshModelProviders(); }
    }

    function refreshModelProviders() {
        page.modelPresets = toList(appRegistry.modelProviderPresets());
        page.modelProviders = toList(appRegistry.listModelProviders());
        page.activeModel = appRegistry.activeModelSelection() || ({});
    }

    function protocolLabel(protocol) {
        var p = String(protocol || "openai").toLowerCase();
        if (p === "anthropic") return "Anthropic Messages";
        if (p === "gemini") return "Google Gemini";
        if (p === "ollama") return qsTr("Ollama 本机 API");
        return qsTr("OpenAI 兼容");
    }

    function protocolIndex(protocol) {
        var p = String(protocol || "openai").toLowerCase();
        if (p === "anthropic") return 1;
        if (p === "gemini") return 2;
        if (p === "ollama") return 3;
        return 0;
    }

    function filteredModelProviders() {
        var list = toList(page.modelProviders);
        var q = page.searchQuery.trim().toLowerCase();
        if (!q) return list;
        return list.filter(function(item) {
            var models = toList(item.models).join(" ");
            return [item.name, item.protocol, item.baseUrl, item.defaultModel, models].join(" ").toLowerCase().indexOf(q) >= 0;
        });
    }

    function openNewProviderEditor(presetObj) {
        var p = presetObj || (page.modelPresets.length > 0 ? page.modelPresets[0] : ({}));
        page.editingProviderId = "";
        page.providerPresetDraft = String(p.preset || "openai");
        page.providerNameDraft = String(p.name || "OpenAI");
        page.providerProtocolDraft = String(p.protocol || "openai");
        page.providerBaseUrlDraft = String(p.baseUrl || "https://api.openai.com/v1");
        page.providerApiKeyDraft = "";
        page.providerHasSavedKey = false;
        page.providerShowApiKey = false;
        page.providerModelsDraft = toList(p.models).join(", ");
        page.providerDefaultModelDraft = String(p.defaultModel || "");
        page.providerNotice = "";
        page.providerNoticeError = false;
        page.providerEditorOpen = true;
    }

    function openEditProviderEditor(prov) {
        if (!prov) return;
        page.editingProviderId = String(prov.id || "");
        page.providerPresetDraft = String(prov.preset || prov.protocol || "openai");
        page.providerNameDraft = String(prov.name || "");
        page.providerProtocolDraft = String(prov.protocol || "openai");
        page.providerBaseUrlDraft = String(prov.baseUrl || "");
        page.providerApiKeyDraft = "";
        page.providerHasSavedKey = Boolean(prov.hasApiKey);
        page.providerShowApiKey = false;
        page.providerModelsDraft = toList(prov.models).join(", ");
        page.providerDefaultModelDraft = String(prov.defaultModel || "");
        page.providerNotice = "";
        page.providerNoticeError = false;
        page.providerEditorOpen = true;
    }

    function saveProviderDraft() {
        var res = appRegistry.saveModelProvider({
            id: page.editingProviderId,
            preset: page.providerPresetDraft,
            name: page.providerNameDraft,
            protocol: page.providerProtocolDraft,
            baseUrl: page.providerBaseUrlDraft,
            apiKey: page.providerApiKeyDraft,
            models: page.providerModelsDraft,
            defaultModel: page.providerDefaultModelDraft
        });
        if (res && res.ok) {
            var savedName = res.provider && res.provider.name ? res.provider.name : page.providerNameDraft;
            page.providerEditorOpen = false;
            page.providerNoticeError = false;
            page.providerNotice = qsTr("已保存模型提供商「") + savedName + "」。";
            page.operationCompleted(qsTr("已保存模型提供商：") + savedName);
        } else {
            page.providerNoticeError = true;
            page.providerNotice = (res && res.message) ? res.message : qsTr("保存模型提供商失败。");
        }
    }

    function testProviderConnection(prov) {
        if (!prov || !prov.id) return;
        var targetId = String(prov.id);
        var targetName = String(prov.name || targetId);
        page.testingProviderId = targetId;
        page.providerNoticeError = false;
        page.providerNotice = qsTr("正在检测「") + targetName + qsTr("」接口连通性与模型目录…");
        Qt.callLater(function() {
            var res = appRegistry.testModelProvider(targetId);
            page.testingProviderId = "";
            if (res && res.ok) {
                var discovered = toList(res.discoveredModels);
                if (discovered.length > 0) {
                    var copyMap = Object.assign({}, page.discoveredModelsByProvider || ({}));
                    copyMap[targetId] = discovered;
                    page.discoveredModelsByProvider = copyMap;
                }
                page.providerNoticeError = false;
                page.providerNotice = "「" + targetName + "」" + String(res.message || qsTr("连接成功"));
                page.operationCompleted(targetName + qsTr(" 连接正常"));
            } else {
                page.providerNoticeError = true;
                page.providerNotice = "「" + targetName + "」" + String((res && res.message) || qsTr("连接失败"));
            }
        });
    }

    function extraDiscoveredModels(prov) {
        if (!prov || !prov.id) return [];
        var discovered = toList((page.discoveredModelsByProvider || ({}))[prov.id]);
        if (discovered.length === 0) return [];
        var existing = {};
        var cur = toList(prov.models);
        for (var i = 0; i < cur.length; i++) existing[String(cur[i])] = true;
        var extra = [];
        for (var j = 0; j < discovered.length; j++) {
            var m = String(discovered[j]);
            if (m && !existing[m]) extra.push(m);
        }
        return extra;
    }

    function importDiscoveredModels(prov) {
        if (!prov || !prov.id) return;
        var discovered = toList((page.discoveredModelsByProvider || ({}))[prov.id]);
        if (discovered.length === 0) return;
        var merged = toList(prov.models).slice();
        var seen = {};
        for (var i = 0; i < merged.length; i++) seen[String(merged[i])] = true;
        for (var j = 0; j < discovered.length; j++) {
            var m = String(discovered[j]);
            if (m && !seen[m] && merged.length < 32) {
                seen[m] = true;
                merged.push(m);
            }
        }
        var res = appRegistry.saveModelProvider({
            id: prov.id,
            preset: prov.preset,
            name: prov.name,
            protocol: prov.protocol,
            baseUrl: prov.baseUrl,
            models: merged,
            defaultModel: prov.defaultModel || merged[0] || "",
            enabled: prov.enabled !== false
        });
        if (res && res.ok) {
            page.providerNoticeError = false;
            page.providerNotice = qsTr("已为「") + prov.name + qsTr("」导入发现的模型（共 ") + merged.length + qsTr(" 个）。");
            page.operationCompleted(qsTr("已同步模型列表"));
        }
    }

    Connections {
        target: memoryBridge
        function onReadyChanged() { if (memoryBridge.ready) page.syncActivityState(); }
        function onReply(id, method, result) {
            if ((method === "mcp.activity.read" || method === "mcp.activity.control") && result) {
                page.mcpPaused = result.paused === true;
                page.mcpStopped = result.stopped === true;
                if (result.permissionMode) page.mcpPermissionMode = String(result.permissionMode);
                if (result.taskMode) page.mcpTaskMode = String(result.taskMode);
                if (result.antiSkipMode) page.mcpAntiSkipMode = String(result.antiSkipMode);
                if (result.toolExposureMode) page.mcpToolExposureMode = String(result.toolExposureMode);
            } else if (method === "mcp.hooks.status" && result) {
                page.hookStatus = result;
            } else if (method === "mcp.hooks.sync" && result) {
                page.hookStatus = result.status || result;
                page.operationCompleted(qsTr("已同步本机 AI 工具 Hook 与规则"));
            }
        }
    }

    function toList(value) {
        if (!value || typeof value !== "object" || typeof value.length !== "number") return [];
        var list = [];
        for (var i = 0; i < value.length; i++) list.push(value[i]);
        return list;
    }

    function formatTimestamp(value) {
        if (value === undefined || value === null || value === "" || value === 0) return qsTr("暂无");
        var numeric = Number(value);
        var date = isNaN(numeric) ? new Date(value) : new Date(numeric);
        if (isNaN(date.getTime())) return String(value);
        return Qt.formatDateTime(date, "yyyy-MM-dd HH:mm");
    }

    function titleText() {
        if (page.route === "agents.connected") return qsTr("设备与 Agent");
        if (page.route === "agents.models") return qsTr("模型与提供商");
        if (page.route === "agents.mcp") return qsTr("MCP 接入");
        if (page.route === "agents.permissions") return qsTr("Agent 权限");
        if (page.route === "agents.rules") return qsTr("运行规则");
        if (page.route === "agents.logs") return qsTr("日志与密钥");
        return qsTr("Agent 管理");
    }

    function subtitleText() {
        if (page.route === "agents.mcp") return qsTr("通过 AI 自己连接或本机一键写入快速接入任意 AI Agent，固定本地地址永不随账号切换失效");
        if (page.route === "agents.permissions") return qsTr("按 AI 工具分别配置记忆读写范围与本机已安装子应用的操控权限，点击即生效");
        if (page.route === "agents.rules") return qsTr("管理对本机所有 AI 工具全局生效的操控总开关、自动化任务建单规则与高危动作弹窗确认");
        if (page.route === "agents.connected") return qsTr("查看在线设备、各设备关联的 MCP 连接与已接入的 AI 工具");
        if (page.route === "agents.models") return qsTr("集中管理 OpenAI、Anthropic、Google Gemini、Ollama 等模型接口并测试连通性");
        if (page.route === "agents.logs") return qsTr("查看 MCP 连接签发与最近调用记录，并管理设备访问密钥 Token");
        return qsTr("连接、应用操控权限和设备状态实时来自本机与 Agent / MCP 接口");
    }

    function permissionLabel(perm) {
        if (perm === "deny") return qsTr("已禁止 AI");
        if (perm === "read_only") return qsTr("仅只读查询");
        if (perm === "agent_managed") return qsTr("按 Agent 策略");
        return qsTr("允许全部操控");
    }

    function capabilityTone(perm) {
        if (perm === "deny") return "danger";
        if (perm === "read_only") return "warning";
        if (perm === "agent_managed") return "info";
        return "success";
    }

    function installedCapabilities() {
        return toList(page.appCapabilities).filter(function(item) {
            return item && (item.installed === true || item.builtin === true);
        });
    }

    function controllableCapabilities() {
        return installedCapabilities().filter(function(item) {
            return String(item.permissionMode || "") !== "agent_managed";
        });
    }

    function filteredCapabilities() {
        var list = installedCapabilities();
        var q = page.searchQuery.trim().toLowerCase();
        if (!q) return list;
        return list.filter(function(item) {
            var actions = toList(item.actions).map(function(a) {
                return [a.id, a.title, a.description].join(" ");
            }).join(" ");
            return [item.id, item.name, item.description, item.permission, actions].join(" ").toLowerCase().indexOf(q) >= 0;
        });
    }

    function filteredControllableCapabilities() {
        var list = controllableCapabilities();
        var q = page.searchQuery.trim().toLowerCase();
        if (!q) return list;
        return list.filter(function(item) {
            var actions = toList(item.actions).map(function(a) {
                return [a.id, a.title, a.description].join(" ");
            }).join(" ");
            return [item.id, item.name, item.description, item.permission, actions].join(" ").toLowerCase().indexOf(q) >= 0;
        });
    }

    function totalCapabilityActions() {
        var total = 0;
        var list = installedCapabilities();
        for (var i = 0; i < list.length; i++) total += Number(list[i].actionCount || 0);
        return total;
    }

    function authorizedCapabilityAppsCount() {
        var count = 0;
        var list = installedCapabilities();
        for (var i = 0; i < list.length; i++) {
            if (list[i].permission !== "deny") count++;
        }
        return count;
    }

    function agentMemoryRuleSummary() {
        var list = toList(page.agents);
        var allowC = 0, roC = 0, denyC = 0;
        for (var i = 0; i < list.length; i++) {
            var acc = String(list[i].access || "read_only");
            if (acc === "allow") allowC++;
            else if (acc === "deny") denyC++;
            else roC++;
        }
        if (list.length === 0) return qsTr("暂无已连接 Agent，可在上方选择 AI Agent 工具配置读写与项目范围");
        return qsTr("已配置 ") + list.length + qsTr(" 个 Agent（允许读写 ") + allowC + qsTr(" · 只读 ") + roC + qsTr(" · 拒绝 ") + denyC + "）";
    }

    function filteredAgents() {
        var list = toList(page.agents);
        var q = page.searchQuery.trim().toLowerCase();
        if (!q) return list;
        return list.filter(function(item) {
            return [item.name, item.access, toList(item.projects).join(" ")].join(" ").toLowerCase().indexOf(q) >= 0;
        });
    }

    function filteredConnections() {
        var list = toList(page.connections);
        var q = page.searchQuery.trim().toLowerCase();
        if (!q) return list;
        return list.filter(function(item) {
            return [item.name, item.id, item.device_name, toList(item.scopes).join(" ")].join(" ").toLowerCase().indexOf(q) >= 0;
        });
    }

    function filteredTokens() {
        var list = toList(page.tokens);
        var q = page.searchQuery.trim().toLowerCase();
        if (!q) return list;
        return list.filter(function(item) {
            return [item.name, item.device_name, item.id, toList(item.scopes).join(" ")].join(" ").toLowerCase().indexOf(q) >= 0;
        });
    }

    function isLocalDevice(dev) {
        return Boolean(dev && ((page.deviceId && dev.id === page.deviceId) || (page.appsMcpDeviceId && dev.id === page.appsMcpDeviceId)));
    }

    function connectionsForDevice(devId) {
        var target = String(devId || "");
        if (!target) return [];
        return page.filteredConnections().filter(function(item) {
            return item && String(item.device_id || "") === target;
        });
    }

    function filteredDevices() {
        var list = toList(page.devices);
        var q = page.searchQuery.trim().toLowerCase();
        if (!q) return list;
        var conns = toList(page.connections);
        return list.filter(function(item) {
            if (!item) return false;
            if ([item.name, item.id].join(" ").toLowerCase().indexOf(q) >= 0) return true;
            var did = String(item.id || "");
            for (var i = 0; i < conns.length; i++) {
                var c = conns[i];
                if (c && String(c.device_id || "") === did) {
                    if ([c.name, c.id, toList(c.scopes).join(" ")].join(" ").toLowerCase().indexOf(q) >= 0) return true;
                }
            }
            return false;
        });
    }

    function sortedFilteredDevices() {
        var list = filteredDevices().slice();
        list.sort(function(a, b) {
            var aLocal = isLocalDevice(a) ? 1 : 0;
            var bLocal = isLocalDevice(b) ? 1 : 0;
            if (aLocal !== bLocal) return bLocal - aLocal;
            var aOnline = (a && a.online === true) ? 1 : 0;
            var bOnline = (b && b.online === true) ? 1 : 0;
            if (aOnline !== bOnline) return bOnline - aOnline;
            return Number((b && b.last_seen) || 0) - Number((a && a.last_seen) || 0);
        });
        return list;
    }

    function orphanConnections() {
        var devs = sortedFilteredDevices();
        var known = {};
        for (var i = 0; i < devs.length; i++) {
            if (devs[i] && devs[i].id) known[String(devs[i].id)] = true;
        }
        return filteredConnections().filter(function(item) {
            var did = String((item && item.device_id) || "");
            return !did || !known[did];
        });
    }

    function memoryConnections() { return toList(page.connections).filter(function(item) { return toList(item.scopes).indexOf("memory") >= 0; }); }
    function controlConnections() { return toList(page.connections).filter(function(item) { return toList(item.scopes).indexOf("browser") >= 0; }); }
    function appsConnections() { return toList(page.connections).filter(function(item) { return toList(item.scopes).indexOf("apps") >= 0; }); }
    function onlineDevices() { return toList(page.devices).filter(function(item) { return item.online === true; }).length; }
    function scopesText(item) {
        return toList(item && item.scopes).map(function(scope) {
            if (scope === "browser") return "Control MCP";
            if (scope === "memory") return "Memory MCP";
            if (scope === "apps") return "Apps MCP";
            return scope;
        }).join(" · ");
    }
    function accessTone(access) {
        if (access === "allow") return "success";
        if (access === "deny") return "danger";
        return "accent";
    }

    Rectangle { anchors.fill: parent; color: themeManager.colors.canvas }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: Math.min(28, Math.max(0, Math.min(parent.width, parent.height) / 4))
        spacing: 16

        RowLayout {
            Layout.fillWidth: true
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 4
                RowLayout {
                    spacing: 10
                    Label { text: page.titleText(); color: themeManager.colors.text; font.pixelSize: 26; font.bold: true }
                    MipoBadge { text: page.onlineDevices() + " / " + page.devices.length + qsTr(" 设备在线"); tone: page.onlineDevices() > 0 ? "success" : "neutral"; dot: true }
                }
                Label { text: page.subtitleText(); color: themeManager.colors.muted; font.pixelSize: 13 }
            }
            MipoButton {
                visible: page.route === "agents.mcp" && !page.onboardingGuideActive
                iconName: "agent"
                text: qsTr("接入指引")
                onClicked: page.onboardingOpenRequested()
            }
            MipoButton {
                visible: page.route === "agents.permissions"
                iconName: "settings"
                text: qsTr("全局运行规则 →")
                onClicked: page.routeRequested("agents.rules")
            }
            MipoButton {
                visible: page.route === "agents.rules"
                iconName: "shield"
                text: qsTr("按 Agent 配权限 →")
                onClicked: page.routeRequested("agents.permissions")
            }
        }

        StackLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            currentIndex: page.route === "agents.overview" ? 0
                : (page.route === "agents.connected" ? 1
                : (page.route === "agents.models" ? 2
                : (page.route === "agents.mcp" ? 3
                : (page.route === "agents.permissions" ? 4
                : (page.route === "agents.rules" ? 5 : 6)))))

            AgentOverviewTab { page: page }
            AgentConnectedTab { page: page }
            AgentModelsTab { page: page }
            AgentMcpTab { page: page }
            AgentPermissionsTab { page: page }
            AgentRulesTab { page: page }
            AgentLogsTab { page: page }
        }
    }
}
