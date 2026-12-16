.pragma library
.import "MemoryFiltering.js" as MemoryFiltering

var PAGE_SIZE = 20;
var SCAN_SIZE = 200;
var SCAN_LIMIT = 5000;

function category(owner) {
    if (owner.activePage === "memory.knowledge") return "knowledge";
    if (owner.activePage === "memory.evidence") return "evidence";
    if (owner.activePage === "memory.experience") return "experience";
    return "records";
}

function argumentsFor(owner, filters, page) {
    var args = {limit: PAGE_SIZE, offset: page * PAGE_SIZE};
    var view = category(owner);
    var requestedKind = filters.kind || "";
    if (!requestedKind && view === "records") requestedKind = owner.recordsKindFilter || "";
    if (!requestedKind && view === "knowledge") requestedKind = owner.knowledgeKind || "";
    if (!requestedKind && view === "experience") requestedKind = "experience";
    if ((view === "knowledge" || view === "evidence") && !requestedKind) args.kind = MemoryFiltering.KNOWLEDGE_KINDS;
    else if (requestedKind) args.kind = requestedKind;
    if (owner.knowledgeProject) args.project = owner.knowledgeProject;
    var sourceAgent = filters.sourceAgent || owner.selectedSourceAgent || "";
    if (sourceAgent) args.source_agent = sourceAgent;
    if (owner.showTrash) args.deleted = true;
    if (filters.verification === "superseded") {
        args.include_superseded = true;
        args.verification = "superseded";
    } else if (filters.verification === "active" || filters.verification === "needs_english") {
        args.status = filters.verification;
    } else if (filters.verification) {
        args.verification = filters.verification;
    }
    if (filters.taskId) args.task_id = filters.taskId;
    if (filters.anchor) args.anchor = filters.anchor;
    if (filters.createdAfter) args.created_after = filters.createdAfter;
    if (filters.updatedBefore) args.updated_before = filters.updatedBefore;
    if (filters.hasEvidence) args.has_anchors = true;
    else if (view === "knowledge") args.has_anchors = false;
    else if (view === "evidence") args.has_anchors = true;
    if (filters.hasRelations) args.has_relations = true;
    return args;
}

function requestPage(owner, state) {
    var args = Object.assign({}, state.args, {limit: SCAN_SIZE, offset: state.offset});
    if (state.query) args.query = state.query;
    var requestId = owner.callTool(state.query ? "memory.search" : "memory.list", args);
    var requests = Object.assign({}, owner.recordScanRequests);
    requests[requestId] = state.generation;
    owner.recordScanRequests = requests;
    var next = Object.assign({}, state, {requestId: requestId});
    owner.recordScanState = next;
}

function load(owner, page, bypassCache) {
    if (page !== undefined) owner.recordsPage = page;
    var filters = owner.advancedFilters || ({});
    var view = category(owner);
    var skipCache = bypassCache === true;
    owner.filterScanGeneration += 1;
    owner.recordScanRequests = ({});
    owner.recordScanState = null;
    owner.recordsPartial = false;
    owner.recordsLoading = true;
    owner.selectedRecord = null;
    owner.selectedHistory = [];
    owner.graphSelectionId = "";
    owner.exactIdRequestId = "";
    owner.selectedRecordRequestId = "";

    if (filters.exactId) {
        owner.records = [];
        owner.recordsTotal = 0;
        owner.recordsRequestId = "";
        owner.exactIdRequestId = owner.callTool("memory.get", {id: filters.exactId}, skipCache);
        owner.selectedRecordRequestId = owner.exactIdRequestId;
        return;
    }

    var args = argumentsFor(owner, filters, owner.recordsPage);
    var query = (owner.searchQuery || "").trim();
    if (MemoryFiltering.needsClientScan(filters, view)) {
        var scanArgs = Object.assign({}, args);
        delete scanArgs.limit;
        delete scanArgs.offset;
        var state = {
            generation: owner.filterScanGeneration,
            args: scanArgs,
            query: query,
            category: view,
            filters: filters,
            page: owner.recordsPage,
            offset: 0,
            total: 0,
            scanned: []
        };
        owner.recordsRequestId = "";
        owner.records = [];
        owner.recordsTotal = 0;
        requestPage(owner, state);
        return;
    }

    if (query) args.query = query;
    var requestId = owner.callTool(query ? "memory.search" : "memory.list", args, skipCache);
    owner.recordsRequestId = requestId;
}

function exactIdMatches(owner, record) {
    var view = category(owner);
    if (!MemoryFiltering.exactIdMatches(owner, record, owner.advancedFilters, view)) return false;
    var selectedKind = view === "records" ? owner.recordsKindFilter : (view === "knowledge" ? owner.knowledgeKind : "");
    return !selectedKind || record.kind === selectedKind;
}

function consume(owner, requestId, result) {
    var requests = owner.recordScanRequests || ({});
    if (requests[requestId] === undefined) return false;
    var generation = requests[requestId];
    var nextRequests = Object.assign({}, requests);
    delete nextRequests[requestId];
    owner.recordScanRequests = nextRequests;

    var state = owner.recordScanState;
    if (!state || generation !== owner.filterScanGeneration || state.generation !== generation) return true;
    var incoming = result.records || result.results || [];
    var scanned = state.scanned.concat(incoming);
    var nextOffset = state.offset + incoming.length;
    var total = Number(result.total === undefined ? scanned.length : result.total);
    if (incoming.length > 0 && nextOffset < total && nextOffset < SCAN_LIMIT) {
        requestPage(owner, Object.assign({}, state, {offset: nextOffset, total: total, scanned: scanned}));
        return true;
    }

    var filtered = MemoryFiltering.filter(scanned, state.filters, state.category, owner.skills);
    owner.records = filtered.slice(state.page * PAGE_SIZE, (state.page + 1) * PAGE_SIZE);
    owner.recordsTotal = filtered.length;
    owner.recordsPartial = nextOffset < total;
    owner.recordsLoading = false;
    owner.recordScanState = null;
    return true;
}

function failed(owner, requestId) {
    var requests = Object.assign({}, owner.recordScanRequests || ({}));
    if (requests[requestId] === undefined) return false;
    delete requests[requestId];
    owner.recordScanRequests = requests;
    owner.recordScanState = null;
    owner.recordsLoading = false;
    return true;
}

function exactIdFailed(owner, requestId) {
    if (owner.exactIdRequestId !== requestId) return false;
    owner.exactIdRequestId = "";
    if (owner.selectedRecordRequestId === requestId) owner.selectedRecordRequestId = "";
    owner.records = [];
    owner.recordsTotal = 0;
    owner.recordsLoading = false;
    return true;
}
