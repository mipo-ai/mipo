.pragma library
.import "GraphData.js" as GraphData

function _tr(s) { return typeof qsTr === "function" ? qsTr(s) : s; }
// The live Memory MCP API returned a 25-record project page much sooner than
// larger pages on this host; keep the first interactive graph batch small.
var PAGE_SIZE = 25;
var NETWORK_PAGE_SIZE = 80;

function summarySources() {
    return [{key: "overview", tool: "center.overview", field: "", args: {}}];
}

function rememberRequest(owner, requestId, entry, requests) {
    if (requestId === undefined || requestId === null || String(requestId).length === 0) return;
    requests[String(requestId)] = entry;
}

function load(owner, force) {
    if (owner.graphLoading && !force) return;
    if (!force && owner.graphSummaryReady) return;

    owner.graphLoadGeneration++;
    owner.graphRequests = ({});
    owner.graphClusterBatch = null;
    owner.graphRefreshMode = force ? owner.graphMode : "";
    owner.graphRefreshKind = force ? owner.graphClusterKind : "";
    owner.graphRefreshPage = force ? owner.graphClusterPage : 0;
    owner.graphRefreshProject = force ? owner.graphClusterProject : "";
    if (force) owner.graphPageCache = ({});
    owner.graphSummaryPending = summarySources().length;
    owner.graphSummaryLoading = true;
    owner.graphLoading = true;
    owner.graphError = "";

    var generation = owner.graphLoadGeneration;
    var requests = ({});
    var sources = summarySources();
    for (var i = 0; i < sources.length; i++) {
        var source = sources[i];
        var requestId = owner.callTool(source.tool, source.args, force === true);
        rememberRequest(owner, requestId, {phase: "summary", generation: generation, source: source}, requests);
    }
    owner.graphRequests = requests;
}

function showGlobal(owner) {
    var refreshSummary = owner.graphSummaryLoading === true;
    if (!refreshSummary && owner.graphClusterBatch) {
        owner.graphLoadGeneration++;
        owner.graphRequests = ({});
        owner.graphClusterBatch = null;
    }
    owner.graphMode = "global";
    owner.graphClusterKind = "";
    owner.graphClusterProject = "";
    owner.graphClusterPage = 0;
    owner.graphClusterTotal = 0;
    owner.graphClusterTasks = [];
    owner.graphClusterSkills = [];
    owner.graphClusterBatch = null;
    owner.graphRecords = [];
    owner.graphNodes = GraphData.summaryNodes(owner.graphTypeCounts, owner.graphSourceTotals);
    owner.graphEdges = [];
    owner.graphLoading = owner.graphSummaryLoading;
    owner.graphSelectionId = "";
    owner.selectedRecord = null;
    owner.selectedHistory = [];
    owner.selectedRecordRequestId = "";
    if (owner.graphSummaryReady) owner.graphError = "";
    if (refreshSummary) load(owner, true);
}

function clusterSources(owner, kind, page, project) {
    if (kind === "all" || kind === "network") {
        var netStart = page * NETWORK_PAGE_SIZE;
        var netArgs = {limit: NETWORK_PAGE_SIZE, offset: netStart};
        if (project) netArgs.project = project;
        var netSources = [{target: "records", tool: "memory.list", field: "records", args: netArgs}];
        if (page === 0) {
            if (Number((owner.graphSourceTotals || ({})).tasks || 0) > 0) {
                netSources.push({target: "tasks", tool: "center.tasks", field: "tasks", args: {limit: 25, offset: 0}});
            }
            if (Number((owner.graphSourceTotals || ({})).serviceSkills || 0) > 0) {
                netSources.push({target: "skills", tool: "center.skills", field: "skills", args: {brief: true, limit: 25, offset: 0}});
            }
        }
        return netSources;
    }
    var pageStart = page * PAGE_SIZE;
    if (kind === "project") return project && Number(((owner.graphSourceTotals || ({})).projectCounts || ({}))[project] || 0) > pageStart
        ? [{target: "records", tool: "memory.list", field: "records", args: {project: project, limit: PAGE_SIZE, offset: pageStart}}] : [];
    if (kind === "task-service") {
        var serviceTaskLimit = Math.min(PAGE_SIZE, Math.max(0, Number(owner.graphSourceTotals.tasks || 0) - pageStart));
        return serviceTaskLimit > 0 ? [{target: "tasks", tool: "center.tasks", field: "tasks", args: {limit: serviceTaskLimit, offset: pageStart}}] : [];
    }
    if (kind === "skill-service") {
        var serviceSkillLimit = Math.min(PAGE_SIZE, Math.max(0, Number(owner.graphSourceTotals.serviceSkills || 0) - pageStart));
        return serviceSkillLimit > 0 ? [{target: "skills", tool: "center.skills", field: "skills", args: {brief: true, limit: serviceSkillLimit, offset: pageStart}}] : [];
    }
    if (kind === "task") {
        var recordTotal = Number(owner.graphSourceTotals.taskRecords || 0);
        var tasksTotal = Number(owner.graphSourceTotals.tasks || 0);
        var taskSources = [];
        appendKindPage(taskSources, owner.graphSourceTotals, ["task", "case"], pageStart, PAGE_SIZE, "records");
        var taskOffset = Math.max(0, pageStart - recordTotal);
        var recordLimit = pageStart < recordTotal ? Math.min(PAGE_SIZE, recordTotal - pageStart) : 0;
        var taskLimit = Math.min(PAGE_SIZE - recordLimit, Math.max(0, tasksTotal - taskOffset));
        if (taskLimit > 0) taskSources.push({target: "tasks", tool: "center.tasks", field: "tasks", args: {limit: taskLimit, offset: taskOffset}});
        return taskSources;
    }
    if (kind === "skill") {
        var memorySkillsTotal = Number(owner.graphSourceTotals.kindCounts.skill || 0);
        var serviceSkillsTotal = Number(owner.graphSourceTotals.serviceSkills || 0);
        var skillSources = [];
        appendKindPage(skillSources, owner.graphSourceTotals, ["skill"], pageStart, PAGE_SIZE, "records");
        var serviceSkillOffset = Math.max(0, pageStart - memorySkillsTotal);
        var recordSkillLimit = pageStart < memorySkillsTotal ? Math.min(PAGE_SIZE, memorySkillsTotal - pageStart) : 0;
        var serviceSkillLimit = Math.min(PAGE_SIZE - recordSkillLimit, Math.max(0, serviceSkillsTotal - serviceSkillOffset));
        if (serviceSkillLimit > 0) skillSources.push({target: "skills", tool: "center.skills", field: "skills",
                                                       args: {brief: true, limit: serviceSkillLimit, offset: serviceSkillOffset}});
        return skillSources;
    }
    if (kind === "experience") {
        var expArgs = {kind: "experience", limit: PAGE_SIZE, offset: pageStart};
        if (project) expArgs.project = project;
        return [{target: "records", tool: "memory.list", field: "records", args: expArgs}];
    }
    if (kind === "evidence") {
        if (project) {
            return [{target: "records", tool: "memory.list", field: "records", args: {kind: "evidence", project: project, limit: PAGE_SIZE, offset: pageStart}}];
        }
        return pageStart < Number(owner.graphTypeCounts.evidence || 0)
            ? [{target: "records", tool: "memory.list", field: "records", args: {kind: "evidence", limit: Math.min(PAGE_SIZE, Number(owner.graphTypeCounts.evidence) - pageStart), offset: pageStart}}] : [];
    }
    if (kind === "knowledge") {
        var knowledgeSources = [];
        appendKindPage(knowledgeSources, owner.graphSourceTotals, ["fact", "decision", "preference", "knowledge"], pageStart, PAGE_SIZE, "records", project);
        return knowledgeSources;
    }
    if (kind === "workflow") {
        var workflowSources = [];
        appendKindPage(workflowSources, owner.graphSourceTotals, ["handoff", "workflow"], pageStart, PAGE_SIZE, "records", project);
        return workflowSources;
    }
    return [];
}

function appendKindPage(sources, totals, kinds, pageStart, pageSize, target, project) {
    if (project) {
        var projKindTotal = 0;
        var projs = (totals && totals.projects) || [];
        for (var p = 0; p < projs.length; p++) {
            if (projs[p] && projs[p].project === project && projs[p].kindCounts) {
                for (var ki = 0; ki < kinds.length; ki++) {
                    projKindTotal += Number(projs[p].kindCounts[kinds[ki]] || 0);
                }
                break;
            }
        }
        if (projKindTotal > 0 && pageStart >= projKindTotal) return;
        for (var j = 0; j < kinds.length; j++) {
            sources.push({target: target, tool: "memory.list", field: "records",
                          args: {kind: kinds[j], project: project, limit: Math.max(1, Math.floor(pageSize / kinds.length)), offset: pageStart}});
        }
        return;
    }
    var offset = pageStart;
    var remaining = pageSize;
    for (var i = 0; i < kinds.length && remaining > 0; i++) {
        var kind = kinds[i];
        var count = Number((totals.kindCounts || ({}))[kind] || 0);
        if (offset >= count) {
            offset -= count;
            continue;
        }
        var limit = Math.min(remaining, count - offset);
        sources.push({target: target, tool: "memory.list", field: "records",
                      args: {kind: kind, limit: limit, offset: offset}});
        remaining -= limit;
        offset = 0;
    }
}

function sumCounts(values) {
    var total = 0;
    for (var key in (values || ({}))) {
        var count = Number(values[key]);
        if (isFinite(count) && count > 0) total += count;
    }
    return total;
}

function countKinds(kinds, names) {
    var total = 0;
    for (var i = 0; i < (kinds || []).length; i++) {
        var item = kinds[i] || ({});
        if (names.indexOf(String(item.kind || "")) < 0) continue;
        var count = Number(item.active || 0);
        if (isFinite(count) && count > 0) total += count;
    }
    return total;
}

// Qt converts QVariantList values delivered by the Rust host to QML's
// V4Sequence objects, for which Array.isArray() is false even though indexed
// access and length are valid. Normalize those lists at the API boundary.
function sequenceLength(value) {
    if (!value || typeof value !== "object") return -1;
    var length = Number(value.length);
    if (!isFinite(length) || length < 0 || Math.floor(length) !== length) return -1;
    return length;
}

function sequenceCopy(value) {
    var length = sequenceLength(value);
    if (length < 0) return [];
    var copy = [];
    for (var index = 0; index < length; index++) copy.push(value[index]);
    return copy;
}

function overviewTotals(overview) {
    if (!overview || sequenceLength(overview.kinds) < 0
            || !overview.tasks || typeof overview.tasks !== "object"
            || !overview.skills || typeof overview.skills !== "object") return null;

    var kindItems = sequenceCopy(overview.kinds);
    var memoryTotal = 0;
    for (var i = 0; i < kindItems.length; i++) {
        var active = Number((kindItems[i] || ({})).active || 0);
        if (!isFinite(active) || active < 0) return null;
        memoryTotal += active;
    }
    var kindCounts = {};
    for (var kindIndex = 0; kindIndex < kindItems.length; kindIndex++) {
        var kindItem = kindItems[kindIndex] || ({});
        kindCounts[String(kindItem.kind || "")] = Number(kindItem.active || 0);
    }
    var taskRecords = countKinds(kindItems, ["task", "case"]);
    var experience = countKinds(kindItems, ["experience"]);
    var evidence = countKinds(kindItems, ["evidence"]);
    var knowledge = countKinds(kindItems, ["fact", "decision", "preference", "knowledge"]);
    var workflow = countKinds(kindItems, ["handoff", "workflow"]);
    var memorySkills = countKinds(kindItems, ["skill"]);
    var tasks = sumCounts(overview.tasks);
    var skills = sumCounts(overview.skills);
    var memoryTypeCounts = {
        task: taskRecords, experience: experience, skill: memorySkills,
        evidence: evidence, knowledge: knowledge, workflow: workflow
    };
    var categorized = taskRecords + experience + memorySkills + evidence + knowledge + workflow;
    memoryTypeCounts.unknown = Math.max(0, memoryTotal - categorized);

    var projects = [];
    var projectCounts = Object.create(null);
    var projectTypeCounts = {task:0, experience:0, skill:0, evidence:0, knowledge:0, workflow:0, unknown:0};
    var projectItems = sequenceCopy(overview.projects);
    var projectTotal = 0;
    var projectBreakdownValid = true;
    for (var projectIndex = 0; projectIndex < projectItems.length; projectIndex++) {
        var projectItem = projectItems[projectIndex] || ({});
        var projectName = String(projectItem.project || "").trim();
        var projectRecordTotal = Number(projectItem.total || 0);
        var projectKinds = projectItem.kinds || ({});
        if (!isFinite(projectRecordTotal) || projectRecordTotal < 0) {
            projectBreakdownValid = false;
            continue;
        }
        // Empty project name represents global (unassigned) memories from overview.projects;
        // skip it here so those records remain in unassignedCounts instead of invalidating all projects.
        if (!projectName) continue;
        if (Object.prototype.hasOwnProperty.call(projectCounts, projectName)) projectBreakdownValid = false;
        var normalizedCounts = {
            task: Number(projectKinds.task || 0) + Number(projectKinds.case || 0),
            experience: Number(projectKinds.experience || 0),
            skill: Number(projectKinds.skill || 0),
            evidence: Number(projectKinds.evidence || 0),
            knowledge: Number(projectKinds.fact || 0) + Number(projectKinds.decision || 0)
                + Number(projectKinds.preference || 0) + Number(projectKinds.knowledge || 0),
            workflow: Number(projectKinds.handoff || 0) + Number(projectKinds.workflow || 0),
            unknown: 0
        };
        var normalizedSum = 0;
        for (var projectKind in normalizedCounts) {
            var normalizedValue = Number(normalizedCounts[projectKind]);
            if (!isFinite(normalizedValue) || normalizedValue < 0) projectBreakdownValid = false;
            normalizedCounts[projectKind] = Math.max(0, normalizedValue || 0);
            normalizedSum += normalizedCounts[projectKind];
        }
        if (normalizedSum > projectRecordTotal) projectBreakdownValid = false;
        normalizedCounts.unknown = Math.max(0, projectRecordTotal - normalizedSum);
        projectTotal += projectRecordTotal;
        projectCounts[projectName] = projectRecordTotal;
        for (var normalizedKind in normalizedCounts)
            projectTypeCounts[normalizedKind] += normalizedCounts[normalizedKind];
        projects.push({project: projectName, total: projectRecordTotal, kindCounts: normalizedCounts});
    }
    if (projectTotal > memoryTotal) projectBreakdownValid = false;
    for (var category in projectTypeCounts) {
        if (projectTypeCounts[category] > Number(memoryTypeCounts[category] || 0)) projectBreakdownValid = false;
    }
    if (!projectBreakdownValid) {
        projects = [];
        projectCounts = Object.create(null);
        projectTypeCounts = {task:0, experience:0, skill:0, evidence:0, knowledge:0, workflow:0, unknown:0};
    }
    var unassignedCounts = {};
    for (var memoryKind in memoryTypeCounts)
        unassignedCounts[memoryKind] = Math.max(0, memoryTypeCounts[memoryKind] - projectTypeCounts[memoryKind]);
    return {
        memoryTotal: memoryTotal,
        kindCounts: kindCounts,
        memoryTypeCounts: memoryTypeCounts,
        projects: projects,
        projectCounts: projectCounts,
        projectTypeCounts: projectTypeCounts,
        projectTotal: projectTotal,
        projectBreakdownValid: projectBreakdownValid,
        unassignedCounts: unassignedCounts,
        taskRecords: taskRecords,
        experience: experience,
        evidence: evidence,
        knowledge: knowledge,
        workflow: workflow,
        tasks: tasks,
        skills: skills + memorySkills,
        serviceSkills: skills,
        unknown: memoryTypeCounts.unknown
    };
}

function cacheKey(kind, page, project) {
    return String(kind) + ":" + String(project || "") + ":" + String(page);
}

function projectKindCount(totals, project, kind) {
    var projs = (totals && totals.projects) || [];
    for (var i = 0; i < projs.length; i++) {
        if (projs[i] && projs[i].project === project && projs[i].kindCounts) {
            return Number(projs[i].kindCounts[kind] || 0);
        }
    }
    return 0;
}

function commitCluster(owner, kind, page, data, cache, project) {
    var isAllNetwork = (kind === "all" || kind === "network");
    owner.graphMode = "cluster";
    owner.graphClusterKind = kind;
    owner.graphClusterPage = page;
    owner.graphClusterPageSize = isAllNetwork ? NETWORK_PAGE_SIZE : PAGE_SIZE;
    owner.graphClusterProject = project || "";
    owner.graphClusterTotal = isAllNetwork
        ? (project ? Number((owner.graphSourceTotals.projectCounts || ({}))[project] || owner.graphTotal || 0) : Number(owner.graphTotal || 0))
        : (kind === "project"
            ? Number(owner.graphSourceTotals.projectCounts[owner.graphClusterProject] || 0)
            : (kind === "task-service" ? Number(owner.graphSourceTotals.tasks || 0)
               : (kind === "skill-service" ? Number(owner.graphSourceTotals.serviceSkills || 0)
                  : (project ? (projectKindCount(owner.graphSourceTotals, project, kind) || (data.records || []).length)
                     : Number(owner.graphTypeCounts[kind] || 0)))));
    owner.graphRecords = data.records || [];
    owner.graphClusterTasks = data.tasks || [];
    owner.graphClusterSkills = data.skills || [];
    owner.graphClusterBatch = null;
    owner.graphLoading = false;
    owner.graphError = "";
    owner.graphSelectionId = "";
    owner.selectedRecord = null;
    owner.selectedHistory = [];
    owner.selectedRecordRequestId = "";
    if (cache) {
        var pages = Object.assign({}, owner.graphPageCache || ({}));
        pages[cacheKey(kind, page, owner.graphClusterProject)] = {
            records: owner.graphRecords,
            tasks: owner.graphClusterTasks,
            skills: owner.graphClusterSkills
        };
        owner.graphPageCache = pages;
    }
    owner.rebuildGraph();
}

function loadCluster(owner, kind, page, project) {
    var requestedPage = Math.max(0, Number(page || 0));
    var requestedProject = String(project || "");
    owner.graphLoadGeneration++;
    owner.graphRequests = ({});
    owner.graphClusterBatch = null;
    owner.graphLoading = true;
    owner.graphError = "";

    var cache = (owner.graphPageCache || ({}))[cacheKey(kind, requestedPage, requestedProject)];
    if (cache) {
        commitCluster(owner, kind, requestedPage, cache, false, requestedProject);
        return;
    }

    var sources = clusterSources(owner, kind, requestedPage, requestedProject);
    if (sources.length === 0) {
        var emptyCount = kind === "project" ? Number(owner.graphSourceTotals.projectCounts[requestedProject] || 0)
                        : (kind === "task-service" ? Number(owner.graphSourceTotals.tasks || 0)
                           : (kind === "skill-service" ? Number(owner.graphSourceTotals.serviceSkills || 0)
                              : Number(owner.graphTypeCounts[kind] || 0)));
        if (emptyCount === 0) {
            commitCluster(owner, kind, requestedPage, {records: [], tasks: [], skills: []}, true, requestedProject);
            return;
        }
        owner.graphLoading = false;
        owner.graphError = kind === "unknown"
            ? _tr("当前云端暂不支持按未知类型分页扫描记忆")
            : _tr("此类型暂无可用的只读列表接口");
        return;
    }

    var generation = owner.graphLoadGeneration;
    var batch = {generation: generation, page: requestedPage, kind: kind, project: requestedProject, pending: sources.length, records: [], tasks: [], skills: []};
    owner.graphClusterBatch = batch;
    var requests = ({});
    for (var i = 0; i < sources.length; i++) {
        var source = sources[i];
        var requestId = owner.callTool(source.tool, source.args);
        rememberRequest(owner, requestId, {phase: "cluster", generation: generation, page: requestedPage, project: requestedProject, source: source}, requests);
    }
    owner.graphRequests = requests;
}

function requestMore(owner) {
    if (owner.graphMode !== "cluster" || owner.graphLoading) return;
    var nextPage = owner.graphClusterPage + 1;
    if (nextPage * owner.graphClusterPageSize >= owner.graphClusterTotal) return;
    loadCluster(owner, owner.graphClusterKind, nextPage, owner.graphClusterProject);
}

function consume(owner, requestId, result, tool) {
    var requests = owner.graphRequests || ({});
    var entry = requests[String(requestId)];
    if (entry === undefined) return false;

    var remaining = Object.assign({}, requests);
    delete remaining[String(requestId)];
    owner.graphRequests = remaining;
    if (entry.generation !== owner.graphLoadGeneration) return true;

    var source = entry.source;
    var items = sequenceCopy(result[source.field] || result.items);
    if (entry.phase === "summary") {
        var totals = overviewTotals(result);
        if (totals === null) {
            owner.graphError = _tr("云端汇总接口未返回有效的类型、任务和技能计数");
            owner.graphSummaryPending = 0;
            owner.graphSummaryLoading = false;
            owner.graphLoading = false;
            return true;
        }
        owner.graphSourceTotals = totals;
        owner.graphMemoryTotal = totals.memoryTotal;
        owner.graphTypeCounts = {
            task: totals.taskRecords + totals.tasks,
            experience: totals.experience,
            evidence: totals.evidence,
            knowledge: totals.knowledge,
            workflow: totals.workflow,
            skill: totals.skills,
            unknown: totals.unknown
        };
        owner.graphTotal = totals.memoryTotal + totals.tasks + totals.skills;
        owner.graphSummaryPending = 0;
        owner.graphSummaryLoading = false;
        owner.graphSummaryReady = true;
        owner.graphError = "";
        owner.graphLoading = false;
        var refreshMode = owner.graphRefreshMode || "";
        var refreshKind = owner.graphRefreshKind || "";
        var refreshPage = Number(owner.graphRefreshPage || 0);
        var refreshProject = owner.graphRefreshProject || "";
        owner.graphRefreshMode = "";
        owner.graphRefreshKind = "";
        owner.graphRefreshPage = 0;
        owner.graphRefreshProject = "";
        if (refreshMode === "cluster" && refreshKind.length > 0) {
            loadCluster(owner, refreshKind, refreshPage, refreshProject);
        } else if (owner.graphMode === "global") {
            owner.graphNodes = GraphData.summaryNodes(owner.graphTypeCounts, owner.graphSourceTotals);
            owner.graphEdges = [];
        }
        return true;
    }

    var batch = owner.graphClusterBatch;
    if (!batch || batch.generation !== entry.generation || batch.page !== entry.page
            || batch.project !== String(entry.project || "")) return true;
    if (source.filterUnknown) items = items.filter(function(record) { return GraphData.recordKind(record) === "unknown"; });
    batch[source.target] = batch[source.target].concat(items);
    batch.pending--;
    if (batch.pending <= 0) {
        commitCluster(owner, batch.kind, batch.page, batch, true, batch.project);
    }
    return true;
}

function failed(owner, requestId) {
    var requests = owner.graphRequests || ({});
    var entry = requests[String(requestId)];
    if (entry === undefined) return false;
    var remaining = Object.assign({}, requests);
    delete remaining[String(requestId)];
    owner.graphRequests = remaining;
    if (entry.generation !== owner.graphLoadGeneration) return true;
    owner.graphError = owner.signedIn !== false ? _tr("云端记忆图谱读取失败，请检查网络连接后重试") : "";
    if (entry.phase === "summary") {
        owner.graphSummaryPending = Math.max(0, owner.graphSummaryPending - 1);
        owner.graphSummaryLoading = false;
        owner.graphSummaryReady = owner.graphSummaryReady === true;
        owner.graphLoading = false;
        return true;
    }
    owner.graphLoading = false;
    owner.graphClusterBatch = null;
    return true;
}

function reset(owner) {
    owner.graphLoadGeneration++;
    owner.graphRequests = ({});
    owner.graphError = "";
    owner.graphLoading = false;
    owner.graphSummaryLoading = false;
    owner.graphSummaryReady = false;
    owner.graphSummaryPending = 0;
    owner.graphClusterBatch = null;
    owner.graphPageCache = ({});
    owner.graphRefreshMode = "";
    owner.graphRefreshKind = "";
    owner.graphRefreshPage = 0;
    owner.graphRefreshProject = "";
    owner.graphTypeCounts = ({});
    owner.graphSourceTotals = ({});
    owner.graphTotal = 0;
    owner.graphMemoryTotal = 0;
    owner.graphClusterTotal = 0;
    owner.graphRecords = [];
    owner.graphClusterTasks = [];
    owner.graphClusterSkills = [];
    owner.graphNodes = [];
    owner.graphEdges = [];
    owner.graphMode = "global";
    owner.graphClusterKind = "";
    owner.graphClusterProject = "";
    owner.graphClusterPage = 0;
}
