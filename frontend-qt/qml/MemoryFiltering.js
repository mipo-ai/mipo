.pragma library
.import "AgentMeta.js" as AgentMeta

var KNOWLEDGE_KINDS = ["preference", "fact", "decision"];

function isSequence(value) {
    return value !== null && value !== undefined && typeof value === "object" && typeof value.length === "number";
}

function toArray(value) {
    if (!isSequence(value)) return [];
    var items = [];
    for (var i = 0; i < value.length; i++) items.push(value[i]);
    return items;
}

function anchorValues(record) {
    var anchors = record && record.anchors ? record.anchors : {};
    var values = [];
    Object.keys(anchors).forEach(function(key) {
        var value = anchors[key];
        if (isSequence(value)) {
            toArray(value).forEach(function(item) { if (String(item || "").trim()) values.push(String(item)); });
        } else if (value !== null && value !== undefined && String(value).trim()) {
            values.push(String(value));
        }
    });
    var tags = record && record.tags;
    if (isSequence(tags)) toArray(tags).forEach(function(tag) {
        if (String(tag || "").trim()) values.push(String(tag));
    });
    else if (typeof tags === "string" && tags.trim()) values.push(tags);
    return values;
}

function hasEvidence(record) { return anchorValues(record).length > 0; }

function kindOf(record) {
    if (["task", "case", "handoff"].indexOf(record.kind) >= 0) return "tasks";
    if (record.kind === "experience") return "experience";
    if (record.kind === "evidence" || hasEvidence(record)) return "evidence";
    return "knowledge";
}

function hasRelations(record, skills) {
    if (record.task_id || record.canonical_id) return true;
    var items = toArray(skills);
    for (var i = 0; i < items.length; i++) {
        if (toArray(items[i].from_experiences).indexOf(record.id) >= 0) return true;
    }
    return false;
}

function dateValue(value) {
    if (!value) return 0;
    var numeric = Number(value);
    return isNaN(numeric) ? Date.parse(value) : numeric;
}

function matches(record, filters, skills) {
    var f = filters || {};
    if (f.sourceAgent && AgentMeta.canonicalId(record.source_agent) !== AgentMeta.canonicalId(f.sourceAgent)) return false;
    if (f.anchor) {
        var text = anchorValues(record).join(" ").toLowerCase();
        if (text.indexOf(f.anchor.toLowerCase()) < 0) return false;
    }
    if (f.taskId && record.task_id !== f.taskId) return false;
    if (f.kind && record.kind !== f.kind) return false;
    if (f.verification && record.verification !== f.verification && record.status !== f.verification) return false;
    if (f.createdAfter && dateValue(record.created_at) < dateValue(f.createdAfter)) return false;
    if (f.updatedBefore && dateValue(record.updated_at) > dateValue(f.updatedBefore + "T23:59:59.999")) return false;
    if (f.hasEvidence && !hasEvidence(record)) return false;
    if (f.hasRelations && !hasRelations(record, skills)) return false;
    return true;
}

function exactIdMatches(owner, record, filters, category) {
    if (!record || !categoryMatches(record, category)) return false;
    if (!matches(record, filters, owner.skills)) return false;
    if (owner.selectedSourceAgent && AgentMeta.canonicalId(record.source_agent) !== AgentMeta.canonicalId(owner.selectedSourceAgent)) return false;
    if (owner.knowledgeProject && record.project !== owner.knowledgeProject) return false;
    if (owner.showTrash && !record.deleted_at) return false;
    if (!owner.showTrash && record.deleted_at) return false;
    var query = (owner.searchQuery || "").trim().toLowerCase();
    if (query) {
        var searchable = [record.id, record.title, record.summary, record.body, record.project,
                          record.task_id, record.kind, record.source_agent].join(" ").toLowerCase();
        if (searchable.indexOf(query) < 0) return false;
    }
    return true;
}

function needsClientScan(filters, category) {
    return false;
}

function categoryMatches(record, category) {
    if (category === "records") return true;
    return kindOf(record) === category;
}

function filter(records, filters, category, skills) {
    return (records || []).filter(function(record) {
        return categoryMatches(record, category) && matches(record, filters, skills);
    });
}
