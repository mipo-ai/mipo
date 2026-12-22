.pragma library

function _tr(s) { return typeof qsTr === "function" ? qsTr(s) : s; }
function recordKind(record) {
    var kind = String(record && record.kind ? record.kind : "").trim().toLowerCase();
    if (kind === "task" || kind === "case") return "task";
    if (kind === "workflow" || kind === "handoff") return "workflow";
    if (["experience", "skill", "evidence", "knowledge"].indexOf(kind) >= 0) return kind;
    if (["fact", "decision", "preference"].indexOf(kind) >= 0) return "knowledge";
    return "unknown";
}

function stableHash(value) {
    var text = String(value || "");
    var hash = 2166136261;
    for (var i = 0; i < text.length; i++) hash = Math.imul(hash ^ text.charCodeAt(i), 16777619) >>> 0;
    return hash >>> 0;
}

function spherePoint(id, kind) {
    var seed = stableHash(kind + ":" + id);
    var latitudeUnit = stableHash(seed + ":latitude") / 4294967296;
    var longitudeUnit = stableHash(seed + ":longitude") / 4294967296;
    var latitude = 1 - 2 * latitudeUnit;
    var longitude = longitudeUnit * Math.PI * 2;
    var radius = 0.72 + (((seed >>> 13) % 1000) / 1000) * 0.28;
    var ring = Math.sqrt(Math.max(0, 1 - latitude * latitude));
    return {x: Math.cos(longitude) * ring * radius, y: latitude * radius, z: Math.sin(longitude) * ring * radius};
}

function build(records, tasks, skills) {
    var nodes = [];
    var edges = [];
    var pendingEdges = [];
    var seen = {};
    var edgeSeen = {};
    function addEdge(from, to, type) {
        pendingEdges.push({from: from, to: to, type: type || "related"});
    }
    function drawEdge(from, to, type) {
        var relation = type || "related";
        var key = from + "|" + to + "|" + relation;
        if (seen[from] && seen[to] && from !== to && !edgeSeen[key]) {
            edgeSeen[key] = true;
            edges.push({from: from, to: to, type: relation});
        }
    }
    function searchText(item) {
        return [item.title, item.name, item.goal, item.summary, item.description, item.body, item.project, item.task_id, item.source_agent]
            .filter(function(value) { return value !== undefined && value !== null; })
            .join(" ");
    }
function addNode(id, label, kind, position, radius, primary, searchable, project, sourceAgent) {
        if (seen[id]) return;
        seen[id] = true;
        nodes.push({id: id, label: label || id, kind: kind, x: position.x, y: position.y, z: position.z,
                    radius: radius, primary: primary === true, searchText: searchable || label || id,
                    project: project || "", sourceAgent: sourceAgent || ""});
    }
    for (var t = 0; t < tasks.length; t++) {
        var task = tasks[t];
        addNode("task:" + task.task_id, task.goal || task.task_id, "task", spherePoint(task.task_id, "task"),
                4, task.priority === "high", searchText(task), task.project, task.source_agent);
    }
    for (var i = 0; i < records.length; i++) {
        var record = records[i];
        var id = "record:" + record.id;
        var kind = recordKind(record);
        addNode(id, record.title, kind, spherePoint(id, "record"), record.verification === "verified" ? 5 : 3,
                record.primary === true || record.verification === "verified", searchText(record), record.project, record.source_agent);
        // Keep only real nodes returned by Memory MCP. A task_id is a relation
        // hint, not proof that the referenced task exists or is loaded.
        if (record.task_id) addEdge(id, "task:" + record.task_id, "task");
        if (record.canonical_id && record.canonical_id !== record.id) addEdge(id, "record:" + record.canonical_id, "canonical");
    }
    for (var s = 0; s < skills.length; s++) {
        var skill = skills[s];
        var skillId = skill.id || skill.name;
        addNode("skill:" + skillId, skill.name, "skill", spherePoint(skillId, "skill"), 4,
                skill.status === "verified", searchText(skill), skill.project, skill.source_agent);
        var sourceIds = skill.from_experiences || [];
        for (var e = 0; e < sourceIds.length; e++) addEdge("record:" + sourceIds[e], "skill:" + skillId, "skill");
    }
    for (var edge = 0; edge < pendingEdges.length; edge++) {
        var candidate = pendingEdges[edge];
        drawEdge(candidate.from, candidate.to, candidate.type);
    }
    return {nodes: nodes, edges: edges};
}

function networkSpherePoint(id, kind, project) {
    var base = spherePoint(id, kind);
    var seed = stableHash("net:" + kind + ":" + String(project || "") + ":" + id);
    var radialUnit = (seed % 1000) / 1000;
    // Distribute nodes throughout the 3D sphere interior and shell (0.36 .. 0.98)
    var targetRadius = 0.36 + Math.pow(radialUnit, 0.72) * 0.62;
    var len = Math.sqrt(base.x * base.x + base.y * base.y + base.z * base.z) || 1;
    var nx = base.x / len;
    var ny = base.y / len;
    var nz = base.z / len;
    if (project) {
        var projSeed = stableHash("proj-center:" + project);
        var pLat = 1 - 2 * ((projSeed % 10000) / 10000);
        var pLon = (((projSeed >>> 10) % 10000) / 10000) * Math.PI * 2;
        var pRing = Math.sqrt(Math.max(0, 1 - pLat * pLat));
        var px = Math.cos(pLon) * pRing;
        var py = pLat;
        var pz = Math.sin(pLon) * pRing;
        // Blend 32% toward project direction so related memories form natural 3D neighborhoods
        nx = nx * 0.68 + px * 0.32;
        ny = ny * 0.68 + py * 0.32;
        nz = nz * 0.68 + pz * 0.32;
        var nLen = Math.sqrt(nx * nx + ny * ny + nz * nz) || 1;
        nx /= nLen;
        ny /= nLen;
        nz /= nLen;
    }
    return {x: nx * targetRadius, y: ny * targetRadius, z: nz * targetRadius};
}

function extractAnchorTokens(record) {
    var tokens = [];
    if (!record || !record.anchors || typeof record.anchors !== "object") return tokens;
    var groups = ["files", "symbols", "concepts", "errors"];
    for (var g = 0; g < groups.length; g++) {
        var list = record.anchors[groups[g]];
        if (!list || typeof list !== "object" || typeof list.length !== "number") continue;
        for (var i = 0; i < list.length; i++) {
            var val = String(list[i] || "").trim().toLowerCase();
            if (val.length >= 2) tokens.push(groups[g] + ":" + val);
        }
    }
    return tokens;
}

function buildRelationNetwork(records, tasks, skills) {
    var nodes = [];
    var edges = [];
    var seen = {};
    var edgeSeen = {};
    var taskRecordsByTaskId = {};
    var projectNodeIds = {};
    var projectTaskNodeIds = {};
    var anchorIndex = {};

    function addNode(id, label, kind, position, radius, primary, searchable, project, sourceAgent) {
        if (!id || seen[id]) return;
        seen[id] = true;
        nodes.push({
            id: id,
            label: label || id,
            kind: kind,
            x: position.x,
            y: position.y,
            z: position.z,
            radius: radius,
            primary: primary === true,
            searchText: searchable || label || id,
            project: project || "",
            sourceAgent: sourceAgent || ""
        });
    }

    function drawEdge(from, to, type) {
        if (!from || !to || from === to || !seen[from] || !seen[to]) return;
        var pairKey = from < to ? (from + "|" + to) : (to + "|" + from);
        if (edgeSeen[pairKey]) return;
        edgeSeen[pairKey] = true;
        edges.push({from: from, to: to, type: type || "related"});
    }

    function searchText(item) {
        return [item.title, item.name, item.goal, item.summary, item.description, item.body, item.project, item.task_id, item.source_agent]
            .filter(function(value) { return value !== undefined && value !== null; })
            .join(" ");
    }

    var safeTasks = tasks || [];
    var safeRecords = records || [];
    var safeSkills = skills || [];

    for (var t = 0; t < safeTasks.length; t++) {
        var task = safeTasks[t];
        if (!task || !task.task_id) continue;
        var tid = "task:" + task.task_id;
        addNode(tid, task.goal || task.task_id, "task", networkSpherePoint(task.task_id, "task", task.project),
                4.2, task.state === "sedimented" || task.priority === "high", searchText(task), task.project, task.source_agent);
        if (task.project) {
            if (!projectTaskNodeIds[task.project]) projectTaskNodeIds[task.project] = [];
            projectTaskNodeIds[task.project].push(tid);
        }
    }

    for (var i = 0; i < safeRecords.length; i++) {
        var record = safeRecords[i];
        if (!record || !record.id) continue;
        var id = "record:" + record.id;
        var kind = recordKind(record);
        var isPrimary = record.primary === true || record.verification === "verified" || Number(record.importance || 0) >= 3;
        addNode(id, record.title || record.id, kind, networkSpherePoint(id, kind, record.project),
                isPrimary ? 5.0 : 3.4, isPrimary, searchText(record), record.project, record.source_agent);

        if (record.task_id) {
            var taskKey = String(record.task_id);
            if (!taskRecordsByTaskId[taskKey]) taskRecordsByTaskId[taskKey] = [];
            taskRecordsByTaskId[taskKey].push(id);
        }
        if (record.project) {
            var projKey = String(record.project);
            if (!projectNodeIds[projKey]) projectNodeIds[projKey] = [];
            projectNodeIds[projKey].push(id);
            if (kind === "task") {
                if (!projectTaskNodeIds[projKey]) projectTaskNodeIds[projKey] = [];
                projectTaskNodeIds[projKey].push(id);
            }
        }
        var anchors = extractAnchorTokens(record);
        for (var a = 0; a < anchors.length; a++) {
            var tok = anchors[a];
            if (!anchorIndex[tok]) anchorIndex[tok] = [];
            anchorIndex[tok].push(id);
        }
    }

    for (var s = 0; s < safeSkills.length; s++) {
        var skill = safeSkills[s];
        if (!skill) continue;
        var skillId = skill.id || skill.name;
        if (!skillId) continue;
        var sid = "skill:" + skillId;
        addNode(sid, skill.name || skillId, "skill", networkSpherePoint(skillId, "skill", skill.project),
                4.5, skill.status === "verified", searchText(skill), skill.project, skill.source_agent);
        var sourceIds = skill.from_experiences;
        if (sourceIds && typeof sourceIds === "object" && typeof sourceIds.length === "number") {
            for (var e = 0; e < sourceIds.length; e++) {
                drawEdge("record:" + sourceIds[e], sid, "skill");
            }
        }
    }

    // 1. Canonical & Task links
    for (var r = 0; r < safeRecords.length; r++) {
        var rec = safeRecords[r];
        if (!rec || !rec.id) continue;
        var recId = "record:" + rec.id;
        if (rec.canonical_id && rec.canonical_id !== rec.id) {
            drawEdge(recId, "record:" + rec.canonical_id, "canonical");
        }
        if (rec.task_id) {
            var targetTaskNode = "task:" + rec.task_id;
            if (seen[targetTaskNode]) {
                drawEdge(recId, targetTaskNode, "task");
            }
        }
    }

    // 2. Co-task links (records produced by or associated with the same task_id)
    for (var tKey in taskRecordsByTaskId) {
        var group = taskRecordsByTaskId[tKey];
        var hubId = seen["task:" + tKey] ? ("task:" + tKey) : group[0];
        for (var gIdx = 0; gIdx < group.length; gIdx++) {
            drawEdge(hubId, group[gIdx], "task");
            if (gIdx + 1 < group.length) drawEdge(group[gIdx], group[gIdx + 1], "task");
        }
    }

    // 3. Shared concrete anchor links (files, symbols, concepts, errors)
    for (var aKey in anchorIndex) {
        var aGroup = anchorIndex[aKey];
        if (aGroup.length < 2) continue;
        var anchorHub = aGroup[0];
        var maxAnchorLinks = Math.min(aGroup.length, 6);
        for (var m = 1; m < maxAnchorLinks; m++) {
            drawEdge(anchorHub, aGroup[m], "anchor");
        }
    }

    // 4. Project constellation links (connects memories within the same project into a sparse 3D web)
    var projectNames = Object.keys(projectNodeIds);
    for (var p = 0; p < projectNames.length; p++) {
        var pName = projectNames[p];
        var pNodes = projectNodeIds[pName];
        if (!pNodes || pNodes.length < 2) continue;
        var pTasks = projectTaskNodeIds[pName] || [];
        var primaryHub = pTasks.length > 0 ? pTasks[0] : pNodes[0];
        for (var idx = 0; idx < pNodes.length; idx++) {
            var currentId = pNodes[idx];
            // Connect to project hub or rotating task hubs in the same project
            var targetHub = pTasks.length > 0 ? pTasks[idx % pTasks.length] : primaryHub;
            drawEdge(currentId, targetHub, "project");
            // Connect sequential ring neighbors inside the project constellation
            if (idx + 1 < pNodes.length) {
                drawEdge(currentId, pNodes[idx + 1], "project");
            }
            // Cross-chord link across the project cluster for a richer 3D web
            if (pNodes.length >= 5 && idx + 3 < pNodes.length && idx % 2 === 0) {
                drawEdge(currentId, pNodes[idx + 3], "project");
            }
        }
    }

    // 5. Ensure skills and global records with no project still weave into related nodes if isolated
    if (nodes.length > 1) {
        var degree = {};
        for (var d = 0; d < edges.length; d++) {
            degree[edges[d].from] = (degree[edges[d].from] || 0) + 1;
            degree[edges[d].to] = (degree[edges[d].to] || 0) + 1;
        }
        var fallbackHub = nodes[0].id;
        var bestDeg = -1;
        for (var n = 0; n < nodes.length; n++) {
            var deg = degree[nodes[n].id] || 0;
            if (deg > bestDeg) {
                bestDeg = deg;
                fallbackHub = nodes[n].id;
            }
        }
        for (var k = 0; k < nodes.length; k++) {
            var isoId = nodes[k].id;
            if (!degree[isoId]) {
                var peerIdx = (k * 7 + 3) % nodes.length;
                var peerId = nodes[peerIdx].id !== isoId ? nodes[peerIdx].id : fallbackHub;
                drawEdge(isoId, peerId, "related");
                if (peerId !== fallbackHub && k % 2 === 0) {
                    drawEdge(isoId, fallbackHub, "related");
                }
            }
        }
    }

    return {nodes: nodes, edges: edges};
}

function summaryNodes(counts, sourceTotals) {
    var order = ["task", "experience", "skill", "evidence", "knowledge", "workflow", "unknown"];
    // Stable visual anchors keep global type clusters legible and separated.
    // These are aggregate-view positions only; they are not memory coordinates
    // and do not imply relationships between the represented records.
    var anchors = {
        task:       {x: -0.66, y: 0.42, z: 0.62},
        experience: {x: 0.38, y: 0.70, z: 0.60},
        skill:      {x: 0.78, y: 0.08, z: 0.61},
        evidence:   {x: 0.34, y: -0.62, z: 0.70},
        knowledge:  {x: -0.38, y: -0.66, z: 0.65},
        workflow:   {x: -0.78, y: -0.12, z: 0.60},
        unknown:    {x: 0.02, y: 0.08, z: 0.99}
    };
    var nodes = [];
    function dominantKind(kindCounts) {
        var dominant = "unknown";
        var maximum = 0;
        for (var index = 0; index < order.length; index++) {
            var candidate = order[index];
            var candidateCount = Number((kindCounts || ({}))[candidate] || 0);
            if (candidateCount > maximum) {
                maximum = candidateCount;
                dominant = candidate;
            }
        }
        return dominant;
    }
    function addAggregate(id, label, kindCounts, project, position, expandKind) {
        var count = 0;
        for (var countKind in (kindCounts || ({}))) count += Math.max(0, Number(kindCounts[countKind] || 0));
        if (count <= 0) return;
        var primaryKind = dominantKind(kindCounts);
        var point = position || spherePoint(id, "cluster");
        nodes.push({id: id, label: label, kind: primaryKind, x: point.x, y: point.y, z: point.z,
                    radius: 5 + Math.min(4, Math.log(count + 1)), primary: true,
                    searchText: [label, project || "", count].join(" "), aggregate: true,
                    aggregateCount: count, aggregateCountsByKind: kindCounts, project: project || "",
                    expandKind: expandKind || ""});
    }

    var totals = sourceTotals || ({});
    var projects = totals.projectBreakdownValid === true && Array.isArray(totals.projects) ? totals.projects : [];
    if (projects.length > 0) {
        for (var projectIndex = 0; projectIndex < projects.length; projectIndex++) {
            var project = projects[projectIndex] || ({});
            var projectName = String(project.project || "");
            if (!projectName) continue;
            addAggregate("cluster:project:" + encodeURIComponent(projectName), projectName,
                         project.kindCounts || ({}), projectName,
                         spherePoint("project:" + projectName, "project-cluster"), "project");
        }
        var unassigned = totals.unassignedCounts || ({});
        for (var unassignedIndex = 0; unassignedIndex < order.length; unassignedIndex++) {
            var unassignedKind = order[unassignedIndex];
            var unassignedCount = Number(unassigned[unassignedKind] || 0);
            if (unassignedCount <= 0) continue;
            var unassignedCounts = {};
            unassignedCounts[unassignedKind] = unassignedCount;
            addAggregate("cluster:unassigned:" + unassignedKind,
                         _tr("未分配 · ") + unassignedKind, unassignedCounts, "", anchors[unassignedKind]);
        }
        var serviceTasks = Number(totals.tasks || 0);
        if (serviceTasks > 0)
            addAggregate("cluster:service:tasks", _tr("任务服务"), {task: serviceTasks}, "",
                         spherePoint("service:tasks", "service-cluster"), "task-service");
        var serviceSkills = Number(totals.serviceSkills || 0);
        if (serviceSkills > 0)
            addAggregate("cluster:service:skills", _tr("技能服务"), {skill: serviceSkills}, "",
                         spherePoint("service:skills", "service-cluster"), "skill-service");
        return nodes;
    }

    // Older Memory MCP summaries may not include project aggregates. Keep the
    // global view useful with real type totals until that data is available.
    for (var i = 0; i < order.length; i++) {
        var kind = order[i];
        var count = Number((counts || ({}))[kind] || 0);
        if (count <= 0) continue;
        var id = "cluster:type:" + kind;
        var position = anchors[kind] || spherePoint(id, "cluster");
        var kindCounts = {};
        kindCounts[kind] = count;
        addAggregate(id, kind, kindCounts, "", position, kind);
    }
    return nodes;
}
