import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Window 6.8
import QtQuick.Effects
import Mipo.Ai 1.0
import "LocaleStrings.js" as Strings
import "GraphData.js" as GraphData
import "AgentMeta.js" as AgentMeta

Item {
    id: page

    property bool signedIn: false
    property bool active: false
    property var overview: ({})
    property var graphNodes: []
    property var graphEdges: []
    property bool graphLoading: false
    property int graphTotal: 0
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
    property var graphSearchResults: []
    property bool graphSearchLoading: false
    property bool graphSearchDone: false
    property string graphError: ""
    property string searchQuery: ""
    property string graphSelectionId: ""
    property var selectedRecord: null
    property var selectedHistory: []
    property var records: []
    property var tasks: []
    property var skills: []
    property string hoveredNodeId: ""
    property var selectedGraphKinds: ["experience"]
    property string queuedGraphKind: ""
    property string filterMode: "only"
    property bool settingsPopupOpen: false
    property bool detailsOpen: false
    property bool legendOpen: false
    property string labelDensity: "top5"
    property bool minimalBackdrop: true
    property string hoveredGraphKind: ""
    property var graphTokenSet: themeManager.graphTokens
    property var catalog: localeManager.catalog
    property real previewX: 0
    property real previewY: 0

    readonly property color glassFill: Qt.alpha(page.graphTokenSet.surface, themeManager.dark ? 0.82 : 0.94)
    readonly property color glassBorder: themeManager.dark ? Qt.rgba(0.45, 0.56, 0.82, 0.22) : page.graphTokenSet.border
    readonly property color glassSubtle: themeManager.dark ? Qt.rgba(1, 1, 1, 0.06) : themeManager.colors.borderSubtle

    signal graphNodeSelected(string id)
    signal memoryEditorRequested(var record)
    signal feedbackRequested(bool useful)
    signal historyRequested(string entity, string id)
    signal refreshGraphRequested()
    signal clusterRequested(string kind, int page, string project)
    signal globalRequested()
    signal searchRequested(string query)
    signal focusRecordRequested(var record)

    function tr(key, fallback) { return Strings.text(page.catalog, key, fallback); }
    function kindLabel(kind, fallback) {
        var key = kind === "task" ? "graph.tasks" : (kind === "skill" ? "graph.skills" : "graph." + kind);
        if (kind === "unknown") return page.tr("graph.unknown", "未知类型");
        return page.tr(key, fallback);
    }
    function clusterKindTitle(kind) {
        if (kind === "task") return qsTr("任务执行");
        if (kind === "experience") return qsTr("经验沉淀");
        if (kind === "skill") return qsTr("技能体系");
        if (kind === "evidence") return qsTr("证据档案");
        if (kind === "knowledge") return qsTr("知识库");
        if (kind === "workflow") return qsTr("工作流");
        return page.kindLabel(kind, kind);
    }
    function clusterKindDesc(kind) {
        if (kind === "task") return qsTr("记录任务目标、推进阶段与验证回执，帮助 AI 持续追踪与衔接执行上下文。");
        if (kind === "experience") return qsTr("项目实践、问题解决、调试经验与方法论沉淀，可被 AI 复用以提升任务执行效果。");
        if (kind === "skill") return qsTr("可复用的标准操作流程、工具技能与触发规则，支撑自动化任务稳定落盘。");
        if (kind === "evidence") return qsTr("来自代码、日志与运行的客观证据锚点，用于交叉验证结论可靠性。");
        if (kind === "knowledge") return qsTr("核心事实、技术决策与个人偏好沉淀，为后续对话与开发提供长期一致依据。");
        if (kind === "workflow") return qsTr("跨步骤交接与多阶段协作流记录，保证复杂任务上下文无缝接力。");
        return qsTr("真实 Memory MCP 聚合记忆簇，点击下方按钮可分页浏览全部真实记录。");
    }
    function kindIcon(kind) {
        if (kind === "task") return "checkbox";
        if (kind === "experience") return "history";
        if (kind === "skill") return "toolbox";
        if (kind === "evidence") return "evidence";
        if (kind === "knowledge") return "reader";
        if (kind === "workflow") return "layers";
        return "database";
    }
    function clusterTitle() {
        if (page.graphClusterKind === "all" || page.graphClusterKind === "network") {
            return page.graphClusterProject.length > 0 ? (qsTr("项目关系网络 · ") + page.graphClusterProject) : qsTr("全域记忆关系网络");
        }
        if (page.graphClusterKind === "experience" && page.graphClusterProject.length > 0) {
            return qsTr("经验沉淀 · ") + page.graphClusterProject;
        }
        if (page.graphClusterKind === "project") return page.graphClusterProject;
        if (page.graphClusterKind === "task-service") return qsTr("任务服务");
        if (page.graphClusterKind === "skill-service") return qsTr("技能服务");
        if (page.graphClusterProject.length > 0 && page.graphClusterKind.length > 0) {
            return page.clusterKindTitle(page.graphClusterKind) + " · " + page.graphClusterProject;
        }
        return page.clusterKindTitle(page.graphClusterKind);
    }
    function clusterVisibleKind() {
        if (page.graphClusterKind === "all" || page.graphClusterKind === "network") return "";
        if (page.graphClusterKind === "task-service") return "task";
        if (page.graphClusterKind === "skill-service") return "skill";
        return page.graphClusterKind;
    }
    function kindCount(kind) {
        if (page.graphTypeCounts && page.graphTypeCounts[kind] !== undefined)
            return Number(page.graphTypeCounts[kind] || 0);
        var count = 0;
        for (var i = 0; i < page.graphNodes.length; i++) if (page.graphNodes[i].kind === kind) count++;
        return count;
    }
    function graphKinds() {
        var kinds = [
            {kind: "task", label: qsTr("任务"), color: themeManager.graphKindColor("task"), count: page.kindCount("task"), icon: "checkbox"},
            {kind: "experience", label: qsTr("经验"), color: themeManager.graphKindColor("experience"), count: page.kindCount("experience"), icon: "history"},
            {kind: "skill", label: qsTr("技能"), color: themeManager.graphKindColor("skill"), count: page.kindCount("skill"), icon: "toolbox"},
            {kind: "evidence", label: qsTr("证据"), color: themeManager.graphKindColor("evidence"), count: page.kindCount("evidence"), icon: "evidence"},
            {kind: "knowledge", label: qsTr("知识"), color: themeManager.graphKindColor("knowledge"), count: page.kindCount("knowledge"), icon: "reader"},
            {kind: "workflow", label: qsTr("工作流"), color: themeManager.graphKindColor("workflow"), count: page.kindCount("workflow"), icon: "layers"}
        ];
        if (page.kindCount("unknown") > 0) kinds.push({kind: "unknown", label: qsTr("未知类型"), color: themeManager.graphKindColor("unknown"), count: page.kindCount("unknown"), icon: "warning"});
        return kinds;
    }
    function graphFilterItems() {
        return [{kind: "all", label: qsTr("全部"), color: page.graphTokenSet.accent, count: page.graphTotal, icon: "database"}].concat(page.graphKinds());
    }
    function projectList() {
        var totals = page.graphSourceTotals || ({});
        var raw = totals.projects;
        if (!raw || raw.length === undefined) return [];
        var list = [];
        for (var i = 0; i < raw.length; i++) if (raw[i] && raw[i].project) list.push(raw[i]);
        return list;
    }
    function projectPickerModel() {
        var items = [{label: qsTr("全部项目"), value: ""}];
        var list = page.projectList();
        for (var i = 0; i < list.length; i++) items.push({label: list[i].project + " (" + list[i].total + ")", value: list[i].project});
        return items;
    }
    function clusterCountSummary() {
        var projCount = page.projectList().length;
        if (projCount > 0) return projCount;
        var count = 0;
        for (var i = 0; i < page.graphNodes.length; i++) if (page.graphNodes[i] && page.graphNodes[i].aggregate === true) count++;
        return count || page.populatedKindCount();
    }
    function trendPoints30d() {
        var days = page.graphTrendDays || ({});
        var now = new Date();
        var buckets = [0, 0, 0, 0, 0, 0];
        for (var d = 29; d >= 0; d--) {
            var dt = new Date(now.getFullYear(), now.getMonth(), now.getDate() - d);
            var key = dt.getFullYear() + "-" + ("0" + (dt.getMonth() + 1)).slice(-2) + "-" + ("0" + dt.getDate()).slice(-2);
            var val = Number(days[key] || 0);
            var bucketIdx = Math.min(5, Math.floor((29 - d) / 5));
            buckets[bucketIdx] += (isFinite(val) && val > 0) ? val : 0;
        }
        return buckets;
    }
    function trendTotal30d() {
        var pts = page.trendPoints30d();
        var sum = 0;
        for (var i = 0; i < pts.length; i++) sum += pts[i];
        return sum;
    }
    function trendGrowthPercent() {
        var delta = page.trendTotal30d();
        if (delta <= 0 || page.graphTotal <= 0) return "";
        return "+" + Math.min(999, Math.round((delta / Math.max(1, page.graphTotal)) * 100)) + "%";
    }
    function nebulaDisplayNodes() {
        if (page.graphMode !== "global" || page.selectedGraphKinds === null || page.selectedGraphKinds.length === 0) return page.graphNodes;
        var targetKind = page.selectedGraphKinds[0];
        var result = [];
        var matchedAny = false;
        for (var i = 0; i < page.graphNodes.length; i++) {
            var node = page.graphNodes[i];
            if (!node) continue;
            var countForKind = Number((node.aggregateCountsByKind || ({}))[targetKind] || 0);
            if (countForKind > 0) {
                matchedAny = true;
                var copy = Object.assign({}, node);
                copy.kind = targetKind; copy.aggregateCount = countForKind; copy.radius = 5 + Math.min(4, Math.log(countForKind + 1));
                result.push(copy);
            } else if (page.filterMode === "highlight") {
                result.push(node);
            }
        }
        if (!matchedAny) {
            var totalForKind = page.kindCount(targetKind);
            if (totalForKind > 0) {
                var fallbackCounts = {}; fallbackCounts[targetKind] = totalForKind;
                result.push({
                    id: "cluster:type:" + targetKind, label: page.clusterKindTitle(targetKind), kind: targetKind,
                    x: 0.0, y: 0.08, z: 0.88, radius: 5 + Math.min(4, Math.log(totalForKind + 1)), primary: true,
                    searchText: page.clusterKindTitle(targetKind) + " " + totalForKind, aggregate: true,
                    aggregateCount: totalForKind, aggregateCountsByKind: fallbackCounts, project: "", expandKind: targetKind
                });
            }
        }
        return result;
    }
    function filteredNodes() {
        var sourceNodes = page.nebulaDisplayNodes();
        if (page.graphLoading || page.graphError.length > 0 || page.filterMode === "highlight" || page.selectedGraphKinds === null) return sourceNodes;
        return sourceNodes.filter(function(node) { return page.selectedGraphKinds === null || page.selectedGraphKinds.indexOf(node.kind) >= 0; });
    }
    function filteredEdges() {
        if (page.filterMode === "highlight" || page.selectedGraphKinds === null) return page.graphEdges;
        var visible = {};
        var nodes = page.filteredNodes();
        for (var i = 0; i < nodes.length; i++) visible[nodes[i].id] = true;
        return page.graphEdges.filter(function(edge) { return visible[edge.from] && visible[edge.to]; });
    }
    function switchToNebulaMode() {
        var keepKinds = page.selectedGraphKinds;
        graph.setLocalMode(false);
        page.queuedGraphKind = "";
        if (page.graphMode !== "global" || (page.graphLoading && !page.graphSummaryLoading)) page.globalRequested();
        page.selectedGraphKinds = keepKinds;
    }
    function switchToRelationNetworkMode() {
        graph.setLocalMode(true);
        var targetKind = (page.selectedGraphKinds && page.selectedGraphKinds.length > 0)
            ? page.selectedGraphKinds[0]
            : (page.graphClusterProject.length > 0 ? "project" : "all");
        var targetProject = page.graphClusterProject;
        if (page.graphMode !== "cluster" || page.graphClusterKind !== targetKind || page.graphClusterProject !== targetProject) {
            page.clusterRequested(targetKind, 0, targetProject);
        }
    }
    function selectGraphKind(kind) {
        if (!graph.localMode) {
            page.queuedGraphKind = "";
            page.selectedGraphKinds = (kind === "all") ? null : [kind];
            if (page.graphMode !== "global") {
                var saved = page.selectedGraphKinds;
                page.globalRequested();
                page.selectedGraphKinds = saved;
            } else {
                page.graphNodeSelected("");
            }
            return;
        }
        if (kind === "all") {
            page.queuedGraphKind = "";
            page.selectedGraphKinds = null;
            if (page.graphMode !== "cluster" || page.graphClusterKind !== "all" || page.graphLoading) page.clusterRequested("all", 0, page.graphClusterProject);
            return;
        }
        page.selectedGraphKinds = [kind];
        if (page.graphSummaryLoading) { page.queuedGraphKind = kind; return; }
        if (page.graphMode === "cluster" && kind === page.graphClusterKind && !page.graphLoading) return;
        page.clusterRequested(kind, 0, page.graphClusterProject);
    }
    function hasRealRelations(id) {
        if (!id) return false;
        for (var i = 0; i < page.graphEdges.length; i++) if (page.graphEdges[i].from === id || page.graphEdges[i].to === id) return true;
        return false;
    }
    function activateGraphNode(id) { if (id && id.length > 0) detailsOpen = true; page.graphNodeSelected(id); }
    function queueZoomIntoHoveredCluster() {}
    function selectedKindSummary() {
        if (page.selectedGraphKinds === null) return qsTr("全部类型");
        if (page.selectedGraphKinds.length === 0) return qsTr("未选择类型");
        return page.selectedGraphKinds.map(function(kind) { return page.kindLabel(kind, kind); }).join("、");
    }
    function selectedKindCount() {
        if (page.selectedGraphKinds === null) return page.graphTotal;
        var total = 0;
        for (var i = 0; i < page.selectedGraphKinds.length; i++) total += page.kindCount(page.selectedGraphKinds[i]);
        return total;
    }
    function displayFilterKinds() {
        if (page.graphLoading || page.graphError.length > 0) {
            return (page.graphMode === "cluster" || page.graphMode === "single") ? (page.graphClusterKind.length > 0 ? [page.graphClusterKind] : []) : [];
        }
        return page.selectedGraphKinds === null ? [] : page.selectedGraphKinds;
    }
    function populatedKindCount() {
        var count = 0, kinds = page.graphKinds();
        for (var i = 0; i < kinds.length; i++) if (kinds[i].count > 0) count++;
        return count;
    }
    function clusterPageCount() { return Math.max(1, Math.ceil(page.graphClusterTotal / Math.max(1, page.graphClusterPageSize))); }
    function revealGraphNode(id) {
        var node = page.graphNodeForId(id);
        if (node && page.selectedGraphKinds !== null && page.selectedGraphKinds.indexOf(node.kind) < 0) selectedGraphKinds = [node.kind];
        page.graphNodeSelected(id);
    }
    function graphNodeForId(id) {
        var displayNodes = page.nebulaDisplayNodes();
        for (var d = 0; d < displayNodes.length; d++) if (displayNodes[d].id === id) return displayNodes[d];
        for (var i = 0; i < page.graphNodes.length; i++) if (page.graphNodes[i].id === id) return page.graphNodes[i];
        return null;
    }
    function compositionBreakdown(countsMap, fallbackKind, fallbackCount) {
        var order = ["task", "experience", "skill", "evidence", "knowledge", "workflow", "unknown"];
        var items = [], total = 0;
        for (var i = 0; i < order.length; i++) {
            var k = order[i], v = Number((countsMap || ({}))[k] || 0);
            if (v > 0) { total += v; items.push({kind: k, label: page.kindLabel(k, k), count: v, color: themeManager.graphKindColor(k)}); }
        }
        if (items.length === 0 && fallbackCount > 0) {
            total = fallbackCount;
            items.push({kind: fallbackKind, label: page.kindLabel(fallbackKind, fallbackKind), count: fallbackCount, color: themeManager.graphKindColor(fallbackKind)});
        }
        for (var j = 0; j < items.length; j++) {
            items[j].ratio = total > 0 ? items[j].count / total : 0;
            items[j].percentText = total > 0 ? Math.round(items[j].ratio * 100) + "%" : "0%";
        }
        return items;
    }
    function topProjectsForPreview(preview) {
        var list = page.projectList();
        if (!preview || list.length === 0) return [];
        var result = [];
        if (preview.projectAggregate && preview.project) {
            for (var i = 0; i < list.length && result.length < 5; i++) result.push({name: list[i].project, count: Number(list[i].total || 0), project: list[i].project});
            return result;
        }
        var targetKind = preview.kind || "";
        for (var p = 0; p < list.length; p++) {
            var proj = list[p], kc = proj.kindCounts || ({});
            var c = targetKind && kc[targetKind] !== undefined ? Number(kc[targetKind] || 0) : Number(proj.total || 0);
            if (c > 0) result.push({name: proj.project, count: c, project: proj.project});
        }
        result.sort(function(a, b) { return b.count - a.count; });
        if (result.length === 0) {
            for (var k = 0; k < list.length && result.length < 5; k++) result.push({name: list[k].project, count: Number(list[k].total || 0), project: list[k].project});
        }
        return result.slice(0, 5);
    }
    function defaultClusterPreview() {
        if (page.graphTotal <= 0) return null;
        if (page.graphMode === "cluster") {
            var isProj = page.graphClusterKind === "project";
            var kind = isProj ? "task" : page.clusterVisibleKind();
            var countsMap = {};
            if (isProj) {
                var list = page.projectList();
                for (var p = 0; p < list.length; p++) if (list[p].project === page.graphClusterProject) { countsMap = list[p].kindCounts || ({}); break; }
            } else {
                countsMap[kind] = page.graphClusterTotal;
            }
            return {
                id: "active-cluster", title: page.clusterTitle(), kind: kind,
                summary: isProj ? qsTr("项目「") + page.graphClusterProject + qsTr("」的真实记忆簇，包含该项目下的全部活跃记录。") : page.clusterKindDesc(kind),
                project: page.graphClusterProject, aggregate: true, aggregateCount: page.graphClusterTotal,
                composition: page.compositionBreakdown(countsMap, kind, page.graphClusterTotal),
                projectAggregate: isProj, serviceAggregate: page.graphClusterKind === "task-service" || page.graphClusterKind === "skill-service",
                expandable: false, expandKind: page.graphClusterKind
            };
        }
        var kinds = page.graphKinds(), best = null;
        if (page.selectedGraphKinds !== null && page.selectedGraphKinds.length > 0) {
            for (var c = 0; c < kinds.length; c++) if (kinds[c].kind === page.selectedGraphKinds[0]) { best = kinds[c]; break; }
        }
        if (!best) for (var i = 0; i < kinds.length; i++) if (kinds[i].count > 0 && (!best || kinds[i].count > best.count)) best = kinds[i];
        if (!best) return null;
        var map = {}; map[best.kind] = best.count;
        return {
            id: "cluster:type:" + best.kind, title: page.clusterKindTitle(best.kind), kind: best.kind,
            summary: page.clusterKindDesc(best.kind), project: "", aggregate: true, aggregateCount: best.count,
            composition: page.compositionBreakdown(map, best.kind, best.count),
            projectAggregate: false, serviceAggregate: false, expandable: true, expandKind: best.kind
        };
    }
    function selectedPreview() {
        var id = page.graphSelectionId;
        if (!id) return null;
        var prefix = id.indexOf(":") >= 0 ? id.substring(0, id.indexOf(":")) : "";
        var raw = id.indexOf(":") >= 0 ? id.substring(id.indexOf(":") + 1) : id;
        var node = page.graphNodeForId(id);
        var kind = node ? node.kind : "unknown";
        if (node && node.aggregate === true) {
            var isProject = String(node.id || "").indexOf("cluster:project:") === 0;
            var isService = String(node.id || "").indexOf("cluster:service:") === 0;
            var isUnassigned = String(node.id || "").indexOf("cluster:unassigned:") === 0;
            var desc = isProject ? qsTr("项目「") + (node.project || node.label) + qsTr("」关联的真实记忆聚合簇，点击下方按钮可分页展开全部成员。")
                : (isUnassigned ? qsTr("未分配项目的真实记忆汇总；Memory MCP 当前未提供未分配状态分页接口，仅展示汇总。") : page.clusterKindDesc(kind));
            return {
                id: id, title: (isProject || isService) ? (node.project || node.label) : page.clusterKindTitle(kind), kind: kind,
                summary: desc, project: node.project || "", verification: "", aggregate: true,
                aggregateCount: Number(node.aggregateCount || 0), composition: page.compositionBreakdown(node.aggregateCountsByKind, kind, Number(node.aggregateCount || 0)),
                projectAggregate: isProject, serviceAggregate: isService, expandable: !isUnassigned, expandKind: node.expandKind || kind
            };
        }
        if (prefix === "record") {
            var record = page.selectedRecord && String(page.selectedRecord.id) === raw ? page.selectedRecord : null;
            if (!record) for (var r = 0; r < page.records.length; r++) if (String(page.records[r].id) === raw) { record = page.records[r]; break; }
            if (!record) return node ? {id: id, title: node.label, kind: kind, summary: "", project: node.project || qsTr("全局"), taskId: "", sourceAgent: node.sourceAgent || "", verification: "unknown", aggregate: false} : null;
            return {
                id: id, title: record.title || node.label || qsTr("未命名记忆"), kind: kind === "unknown" ? GraphData.recordKind(record) : kind,
                summary: (record.summary || "") + (record.body ? "\n\n" + record.body : ""), project: record.project || qsTr("全局"),
                taskId: record.task_id || "", sourceAgent: record.source_agent || (node ? (node.sourceAgent || "") : ""),
                verification: record.verification || "candidate", record: record, aggregate: false
            };
        }
        if (prefix === "task") {
            for (var t = 0; t < page.tasks.length; t++) if (String(page.tasks[t].task_id) === raw) {
                var task = page.tasks[t];
                return {id: id, title: task.goal || node.label || raw, kind: "task", summary: task.receipt ? JSON.stringify(task.receipt, null, 2) : (task.stage || ""), project: task.project || qsTr("全局"), sourceAgent: task.source_agent || "", verification: task.state || "unknown", aggregate: false};
            }
        } else if (prefix === "skill") {
            for (var s = 0; s < page.skills.length; s++) if (String(page.skills[s].id || page.skills[s].name) === raw) {
                var skill = page.skills[s];
                return {id: id, title: skill.name || node.label || raw, kind: "skill", summary: skill.description || "", project: skill.project || qsTr("全局"), sourceAgent: skill.source_agent || "", verification: skill.status || "candidate", aggregate: false};
            }
        }
        return node ? {id: id, title: node.label || raw, kind: kind, summary: node.searchText || "", project: qsTr("全局"), sourceAgent: node.sourceAgent || "", verification: "unknown", aggregate: false} : null;
    }
    function activePreview() { return page.selectedPreview() || page.defaultClusterPreview(); }
    function tags(preview) {
        if (!preview) return [];
        var result = [{label: page.kindLabel(preview.kind, preview.kind), kind: preview.kind}];
        if (preview.project) result.push({label: preview.project, kind: ""});
        if (preview.sourceAgent) result.push({label: AgentMeta.displayName(preview.sourceAgent), kind: ""});
        if (preview.verification) result.push({label: preview.verification, kind: ""});
        return result;
    }
    function nodePreview(id) {
        var prefix = id.indexOf(":") >= 0 ? id.substring(0, id.indexOf(":")) : "";
        var raw = id.indexOf(":") >= 0 ? id.substring(id.indexOf(":") + 1) : id;
        var node = page.graphNodeForId(id);
        if (node && node.aggregate === true) {
            var isProj = String(node.id || "").indexOf("cluster:project:") === 0;
            return {
                title: (isProj ? (node.project || node.label) : page.clusterKindTitle(node.kind)) + " · " + Number(node.aggregateCount || 0).toLocaleString(),
                kind: node.kind, summary: qsTr("点击查看簇详情与项目分布"), project: node.project || qsTr("全域"), sourceAgent: "", verification: qsTr("记忆簇")
            };
        }
        if (prefix === "record") {
            for (var i = 0; i < page.records.length; i++) if (page.records[i].id === raw) {
                return {title: page.records[i].title || qsTr("未命名记忆"), kind: node ? node.kind : GraphData.recordKind(page.records[i]), summary: page.records[i].summary || "", project: page.records[i].project || qsTr("全局"), sourceAgent: page.records[i].source_agent || "", verification: page.records[i].verification || "candidate"};
            }
        } else if (prefix === "task") {
            for (var t = 0; t < page.tasks.length; t++) if (page.tasks[t].task_id === raw) return {title: page.tasks[t].goal || raw, kind: "task", summary: page.tasks[t].stage || "", project: page.tasks[t].project || qsTr("全局"), sourceAgent: page.tasks[t].source_agent || "", verification: page.tasks[t].state || "unknown"};
        } else if (prefix === "skill") {
            for (var s = 0; s < page.skills.length; s++) if ((page.skills[s].id || page.skills[s].name) === raw) return {title: page.skills[s].name || raw, kind: "skill", summary: page.skills[s].description || "", project: qsTr("全局"), sourceAgent: page.skills[s].source_agent || "", verification: page.skills[s].status || "candidate"};
        }
        return node ? {title: node.label || raw, kind: node.kind || "unknown", summary: node.searchText || "", project: qsTr("全局"), sourceAgent: node.sourceAgent || "", verification: "unknown"} : null;
    }
    function previewRelationCount(id) {
        var count = 0;
        for (var i = 0; i < page.graphEdges.length; i++) if (page.graphEdges[i].from === id || page.graphEdges[i].to === id) count++;
        return count;
    }
    function relationItems(id) {
        var result = [];
        var typeLabels = {task: qsTr("来源任务"), canonical: qsTr("修正链"), skill: qsTr("经验来源"), anchor: qsTr("共享锚点"), project: qsTr("同项目关联"), related: qsTr("关联记忆")};
        for (var i = 0; i < page.graphEdges.length; i++) {
            var edge = page.graphEdges[i];
            if (edge.from !== id && edge.to !== id) continue;
            var targetId = edge.from === id ? edge.to : edge.from;
            var target = page.graphNodeForId(targetId);
            result.push({
                targetId: targetId, direction: edge.from === id ? "→" : "←",
                title: target ? target.label : targetId, kind: target ? target.kind : "unknown",
                relationType: typeLabels[edge.type] || edge.type || qsTr("关联")
            });
        }
        return result;
    }

    onGraphSummaryLoadingChanged: {
        if (page.graphSummaryLoading || page.queuedGraphKind.length === 0) return;
        var kind = page.queuedGraphKind;
        page.queuedGraphKind = "";
        Qt.callLater(function() {
            if (!page.active || !graph.localMode || page.selectedGraphKinds === null || page.selectedGraphKinds.indexOf(kind) < 0) return;
            page.clusterRequested(kind, 0, "");
        });
    }
    onGraphSelectionIdChanged: {
        if (page.graphSelectionId.length > 0) page.detailsOpen = true;
        if (page.graphMode === "single" && page.graphSelectionId.length > 0) Qt.callLater(function() { graph.focusNodeById(page.graphSelectionId) });
    }
    onGraphModeChanged: {
        if (page.graphMode === "global") {
            if (graph.localMode) graph.setLocalMode(false);
        } else if (page.graphMode === "single" || page.graphMode === "cluster") {
            if (!graph.localMode) graph.setLocalMode(true);
            if (page.graphClusterKind === "project" || page.graphClusterKind === "all" || page.graphClusterKind === "network") {
                page.selectedGraphKinds = null;
            } else if (page.graphClusterKind.length > 0) {
                var visKind = page.clusterVisibleKind();
                page.selectedGraphKinds = visKind.length > 0 ? [visKind] : null;
            }
        }
    }
    onGraphClusterKindChanged: {
        if (page.graphClusterKind === "project" || page.graphClusterKind === "all" || page.graphClusterKind === "network") {
            page.selectedGraphKinds = null;
        } else if ((page.graphMode === "cluster" || page.graphMode === "single") && page.graphClusterKind.length > 0) {
            var visKind2 = page.clusterVisibleKind();
            page.selectedGraphKinds = visKind2.length > 0 ? [visKind2] : null;
        }
    }
    onGraphTypeCountsChanged: statsPanel.repaintDonut()
    onGraphTotalChanged: statsPanel.repaintDonut()
    onGraphTrendDaysChanged: statsPanel.repaintSparkline()
    onGraphTokenSetChanged: statsPanel.repaintCharts()
    onSearchQueryChanged: if (page.active) searchDebounce.restart()
    onActiveChanged: if (page.active && page.searchQuery.trim().length >= 2) searchDebounce.restart()

    Timer { id: searchDebounce; interval: 280; repeat: false; onTriggered: page.searchRequested(page.searchQuery.trim()) }
    Timer {
        id: zoomIntoClusterTimer
        interval: 200; repeat: false
        onTriggered: {
            if (!page.active || page.graphMode !== "global" || page.graphLoading || graph.zoom < 1.65) return;
            var node = page.graphNodeForId(page.hoveredNodeId);
            if (!node || !node.aggregate || !node.expandKind) return;
            graph.focusNodeById(node.id);
            page.graphNodeSelected(node.id);
            page.clusterRequested(node.expandKind, 0, node.project || "");
        }
    }

    Rectangle { anchors.fill: parent; color: page.graphTokenSet.background }

    GraphView {
        id: graph
        anchors.fill: parent
        nodes: page.nebulaDisplayNodes()
        edges: page.graphEdges
        visibleKinds: page.filterMode === "only" ? page.displayFilterKinds() : []
        themeTokens: page.graphTokenSet
        selectedId: page.graphSelectionId
        hoveredKind: page.hoveredGraphKind
        searchQuery: page.searchQuery
        minimalBackdrop: page.minimalBackdrop
        labelDensity: page.labelDensity
        safeTopInset: headerArea.y + headerArea.height + 12
        safeBottomInset: bottomControls.height + 24
        safeLeftInset: statsPanel.visible ? (statsPanel.x + statsPanel.width + 16) : 16
        safeRightInset: detailDrawer.drawerVisible ? (detailDrawer.drawerWidth + 32) : 16
        Behavior on safeLeftInset { enabled: !themeManager.reducedMotion; NumberAnimation { duration: 220; easing.type: Easing.OutCubic } }
        Behavior on safeRightInset { enabled: !themeManager.reducedMotion; NumberAnimation { duration: 220; easing.type: Easing.OutCubic } }
        Component.onCompleted: centerView()
        highlightKinds: page.filterMode === "highlight" ? page.displayFilterKinds() : []
        onNodeSelected: function(nodeId) { page.activateGraphNode(nodeId) }
        onNodeHovered: function(nodeId, x, y) { page.hoveredNodeId = nodeId; page.previewX = x; page.previewY = y }
        onZoomChanged: page.queueZoomIntoHoveredCluster()
    }

    Connections {
        target: localeManager
        function onLanguageChanged() { graph.retranslate(); }
    }

    MemoryGraphHeader {
        id: headerArea
        page: page
        graph: graph
        anchors.left: parent.left; anchors.right: parent.right; anchors.top: parent.top
        anchors.leftMargin: 18; anchors.rightMargin: 18; anchors.topMargin: 12
        z: 16
    }

    MemoryGraphSettingsPopover {
        visible: page.settingsPopupOpen
        page: page
        graph: graph
        anchors.top: headerArea.bottom; anchors.right: parent.right
        anchors.topMargin: 8; anchors.rightMargin: 18
        z: 28
    }

    MemoryGraphStatsPanel {
        id: statsPanel
        page: page
        visible: page.legendOpen && page.width >= 680
        anchors.left: parent.left; anchors.top: headerArea.bottom
        anchors.leftMargin: 18; anchors.topMargin: 10
        z: 14
    }

    MemoryGraphOverlays {
        anchors.fill: parent
        page: page
        headerBottomY: headerArea.y + headerArea.height
    }

    MemoryGraphDetailDrawer {
        id: detailDrawer
        page: page
        graph: graph
        headerHeight: headerArea.height
        anchors.top: headerArea.bottom; anchors.right: parent.right
        anchors.topMargin: 10; anchors.rightMargin: 18
        z: 14
    }

    // Bottom-Center Minimal Floating Viewport Controls Pill
    Rectangle {
        id: bottomControls
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        anchors.bottomMargin: 14
        width: bottomControlsRow.implicitWidth + 14
        height: 34
        radius: 17
        color: page.glassFill
        border.color: page.glassBorder
        border.width: 1
        z: 16

        Row {
            id: bottomControlsRow
            anchors.centerIn: parent
            spacing: 4

            MipoIconButton {
                width: 28; height: 28; implicitWidth: 28; implicitHeight: 28
                iconName: "target"; iconSize: 14
                accessibleLabel: qsTr("居中图谱")
                accentColor: page.graphTokenSet.accent
                accentSurfaceColor: page.graphTokenSet.surfaceHover
                onClicked: graph.centerView()
            }

            Rectangle {
                id: autoRotatePillBtn
                width: 28; height: 28; radius: 14
                anchors.verticalCenter: parent.verticalCenter
                readonly property bool activelySpinning: graph.autoRotate && page.graphSelectionId.length === 0
                color: graph.autoRotate
                    ? Qt.alpha(page.graphTokenSet.accent, themeManager.dark ? 0.22 : 0.16)
                    : (autoRotateMouse.containsMouse ? themeManager.colors.hover : "transparent")
                border.width: 1
                border.color: graph.autoRotate ? page.graphTokenSet.accent : page.glassBorder

                Label {
                    anchors.centerIn: parent
                    anchors.horizontalCenterOffset: autoRotatePillBtn.activelySpinning ? 0 : 1
                    text: autoRotatePillBtn.activelySpinning ? "⏸" : "▶"
                    color: graph.autoRotate ? page.graphTokenSet.accent : page.graphTokenSet.textSecondary
                    font.pixelSize: 11
                    font.bold: true
                }
                MouseArea {
                    id: autoRotateMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: graph.toggleAutoRotate()
                }
                ToolTip.visible: autoRotateMouse.containsMouse
                ToolTip.text: graph.autoRotate && page.graphSelectionId.length > 0
                    ? qsTr("已选中节点并暂停自转，点击关闭自动旋转（取消选中将自动恢复）")
                    : (graph.localMode
                        ? (graph.autoRotate ? qsTr("暂停关系网络自转") : qsTr("开启关系网络自转"))
                        : (graph.autoRotate ? qsTr("暂停星球自转") : qsTr("开启星球自转")))
                ToolTip.delay: 300
            }

            Rectangle { width: 1; height: 14; anchors.verticalCenter: parent.verticalCenter; color: page.glassSubtle }

            MipoIconButton {
                width: 26; height: 26; implicitWidth: 26; implicitHeight: 26
                iconName: "minus"; iconSize: 13
                accessibleLabel: qsTr("缩小图谱")
                accentColor: page.graphTokenSet.accent
                accentSurfaceColor: page.graphTokenSet.surfaceHover
                onClicked: graph.zoomOut()
            }
            Label {
                width: 38
                anchors.verticalCenter: parent.verticalCenter
                text: Math.round(graph.zoom * 100) + "%"
                color: page.graphTokenSet.textPrimary
                font.pixelSize: 11
                font.weight: Font.Medium
                horizontalAlignment: Text.AlignHCenter
            }
            MipoIconButton {
                width: 26; height: 26; implicitWidth: 26; implicitHeight: 26
                iconName: "plus"; iconSize: 13
                accessibleLabel: qsTr("放大图谱")
                accentColor: page.graphTokenSet.accent
                accentSurfaceColor: page.graphTokenSet.surfaceHover
                onClicked: graph.zoomIn()
            }

            Rectangle { width: 1; height: 14; anchors.verticalCenter: parent.verticalCenter; color: page.glassSubtle }

            MipoIconButton {
                width: 28; height: 28; implicitWidth: 28; implicitHeight: 28
                iconName: "fullscreen"; iconSize: 14
                accessibleLabel: qsTr("切换铺满屏幕")
                accentColor: page.graphTokenSet.accent
                accentSurfaceColor: page.graphTokenSet.surfaceHover
                onClicked: {
                    var appWindow = ApplicationWindow.window;
                    if (appWindow) windowController.toggleMaximize(appWindow);
                }
            }
        }
    }
}
