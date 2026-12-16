.pragma library

var PAGE_SIZE = 100;

function _copyList(raw) {
    if (!raw || typeof raw !== "object") return [];
    var len = Number(raw.length);
    if (!isFinite(len) || len <= 0) return [];
    var out = [];
    for (var i = 0; i < len; i++) out.push(raw[i]);
    return out;
}

function setLoading(owner, kind, value) {
    var key = kind + "Loading";
    if (owner[key] !== undefined) owner[key] = value;
}

function discardKind(owner, kind) {
    var current = Object.assign({}, owner.pagedRequests);
    Object.keys(current).forEach(function(id) {
        if (current[id].kind === kind) delete current[id];
    });
    owner.pagedRequests = current;
}

function cancelKind(owner, kind) {
    discardKind(owner, kind);
    setLoading(owner, kind, false);
}

function start(owner, kind, tool, extra, field) {
    discardKind(owner, kind);
    setLoading(owner, kind, true);
    var params = Object.assign({limit: PAGE_SIZE, offset: 0}, extra || {});
    var requestId = owner.callTool(tool, params);
    var requests = Object.assign({}, owner.pagedRequests);
    requests[requestId] = {kind: kind, tool: tool, field: field, extra: extra || ({}), page: 0};
    owner.pagedRequests = requests;
}

function requestPage(owner, kind, tool, extra, field, page, pageSize, bypassCache, silent) {
    discardKind(owner, kind);
    if (silent !== true) setLoading(owner, kind, true);
    var params = Object.assign({}, extra || {}, {limit: pageSize, offset: page * pageSize});
    var requestId = owner.callTool(tool, params, bypassCache === true);
    var requests = Object.assign({}, owner.pagedRequests);
    requests[requestId] = {kind: kind, tool: tool, field: field, page: page, pageSize: pageSize, singlePage: true};
    owner.pagedRequests = requests;
    return requestId;
}

function consume(owner, requestId, result) {
    var entry = owner.pagedRequests[requestId];
    if (entry === undefined) return false;
    var items = _copyList(result[entry.field] !== undefined ? result[entry.field] : result.items);
    if (entry.singlePage) {
        owner[entry.kind] = items;
        owner[entry.kind + "Total"] = Number(result.total === undefined ? items.length : result.total);
        setLoading(owner, entry.kind, false);
        if (owner[entry.kind + "Loaded"] !== undefined) owner[entry.kind + "Loaded"] = true;
        var pageRequests = Object.assign({}, owner.pagedRequests);
        delete pageRequests[requestId];
        owner.pagedRequests = pageRequests;
        return true;
    }
    owner[entry.kind] = (entry.page === 0 ? [] : _copyList(owner[entry.kind])).concat(items);
    var total = Number(result.total === undefined ? owner[entry.kind].length : result.total);
    owner[entry.kind + "Total"] = total;
    var requests = Object.assign({}, owner.pagedRequests);
    delete requests[requestId];
    var requestedNextPage = false;
    if (owner[entry.kind].length < total && items.length > 0) {
        var params = Object.assign({}, entry.extra, {limit: PAGE_SIZE, offset: (entry.page + 1) * PAGE_SIZE});
        var nextId = owner.callTool(entry.tool, params);
        requests[nextId] = {kind: entry.kind, tool: entry.tool, field: entry.field, extra: entry.extra, page: entry.page + 1};
        requestedNextPage = true;
    }
    owner.pagedRequests = requests;
    if (!requestedNextPage) {
        setLoading(owner, entry.kind, false);
        owner.rebuildGraph();
    }
    return true;
}

function failed(owner, requestId) {
    var entry = owner.pagedRequests[requestId];
    if (entry === undefined) return false;
    var requests = Object.assign({}, owner.pagedRequests);
    delete requests[requestId];
    owner.pagedRequests = requests;
    setLoading(owner, entry.kind, false);
    if (entry.kind === "tasks" || entry.kind === "skills") owner.rebuildGraph();
    return true;
}

function cancel(owner) {
    owner.pagedRequests = ({});
}
