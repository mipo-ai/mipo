.pragma library

function toList(val) {
    if (!val) return [];
    if (Array.isArray(val)) return val;
    if (typeof val.length === "number") {
        var out = [];
        for (var i = 0; i < val.length; i++) out.push(val[i]);
        return out;
    }
    return [];
}

function formatBytes(bytes) {
    var b = Number(bytes || 0);
    if (b < 1024) return b + " B";
    if (b < 1024 * 1024) return (b / 1024).toFixed(1) + " KB";
    if (b < 1024 * 1024 * 1024) return (b / (1024 * 1024)).toFixed(1) + " MB";
    return (b / (1024 * 1024 * 1024)).toFixed(2) + " GB";
}

function buildSiteUrl(site) {
    if (!site || !site.domain) return "";
    var scheme = site.enableSsl ? "https" : "http";
    var port = site.enableSsl ? Number(site.sslPort || 8443) : Number(site.port || 8080);
    var isDefault = (scheme === "http" && port === 80) || (scheme === "https" && port === 443);
    return scheme + "://" + String(site.domain) + (isDefault ? "" : (":" + port));
}

function filterServicesByCategory(services, catFilter, queryText, showHidden) {
    var list = toList(services);
    var q = String(queryText || "").trim().toLowerCase();
    return list.filter(function(svc) {
        if (!showHidden && svc.visible === false) return false;
        if (catFilter && catFilter !== "all" && svc.category !== catFilter) return false;
        if (q.length > 0) {
            var blob = (String(svc.id || "") + " " + String(svc.name || "")).toLowerCase();
            return blob.indexOf(q) >= 0;
        }
        return true;
    });
}

function runningServiceCount(services) {
    var list = toList(services);
    var count = 0;
    for (var i = 0; i < list.length; i++) {
        if (list[i] && list[i].running) count++;
    }
    return count;
}

function isStackRunning(stack, services) {
    if (!stack) return false;
    var req = toList(stack.services);
    if (req.length === 0) return false;
    var map = {};
    var svcList = toList(services);
    for (var i = 0; i < svcList.length; i++) {
        map[String(svcList[i].id || "")] = Boolean(svcList[i].running);
    }
    for (var j = 0; j < req.length; j++) {
        var sid = String(req[j].serviceId || "");
        if (!map[sid]) return false;
    }
    return true;
}

function serviceBadgeText(id) {
    var s = String(id || "").toUpperCase();
    return s.length > 4 ? s.slice(0, 4) : s;
}
