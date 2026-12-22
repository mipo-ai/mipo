.pragma library

function _tr(s) { return typeof qsTr === "function" ? qsTr(s) : s; }
function formatBytes(bytes) {
    var n = Number(bytes || 0);
    if (!isFinite(n) || n <= 0) return "0 B";
    var units = ["B", "KB", "MB", "GB", "TB"];
    var idx = 0;
    while (n >= 1024 && idx < units.length - 1) {
        n /= 1024;
        idx += 1;
    }
    return (idx === 0 ? Math.round(n) : n.toFixed(n >= 100 ? 0 : 1)) + " " + units[idx];
}

function formatUnixTime(val) {
    var ms = Number(val || 0);
    if (!isFinite(ms) || ms <= 0) return "-";
    if (ms < 100000000000) ms *= 1000;
    var d = new Date(ms);
    var pad = function(x) { return x < 10 ? ("0" + x) : String(x); };
    return d.getFullYear() + "-" + pad(d.getMonth() + 1) + "-" + pad(d.getDate())
        + " " + pad(d.getHours()) + ":" + pad(d.getMinutes());
}

function joinUnixPath(base, name) {
    var b = String(base || "/");
    var n = String(name || "").replace(/^\/+/, "");
    if (!n) return b;
    if (b === "/") return "/" + n;
    return b.replace(/\/+$/, "") + "/" + n;
}

function parentUnixPath(p) {
    var s = String(p || "/").replace(/\/+$/, "");
    if (!s || s === "/") return "/";
    var idx = s.lastIndexOf("/");
    return idx <= 0 ? "/" : s.slice(0, idx);
}

function joinLocalPath(base, name) {
    var b = String(base || "");
    var n = String(name || "").replace(/^[/\\]+/, "");
    if (!b) return n;
    var sep = (b.indexOf("\\") >= 0 && b.indexOf("/") < 0) ? "\\" : "/";
    if (b.endsWith("/") || b.endsWith("\\")) return b + n;
    return b + sep + n;
}

function parentLocalPath(p) {
    var s = String(p || "");
    if (!s) return "";
    if (/^[A-Za-z]:[/\\]?$/.test(s)) return s;
    var clean = s.replace(/[/\\]+$/, "");
    if (!clean) return "/";
    var idx = Math.max(clean.lastIndexOf("/"), clean.lastIndexOf("\\"));
    if (idx < 0) return clean;
    if (idx === 0) return "/";
    var up = clean.slice(0, idx);
    if (/^[A-Za-z]:$/.test(up)) return up + "\\";
    return up;
}

function collectGroups(hosts) {
    var seen = {};
    var out = [_tr("全部")];
    var list = hosts || [];
    for (var i = 0; i < list.length; ++i) {
        var g = String((list[i] && list[i].group) || _tr("默认分组")).trim();
        if (g && !seen[g]) {
            seen[g] = true;
            out.push(g);
        }
    }
    return out;
}

function filterHosts(hosts, groupFilter, query) {
    var list = hosts || [];
    var q = String(query || "").trim().toLowerCase();
    var g = String(groupFilter || _tr("全部"));
    var out = [];
    for (var i = 0; i < list.length; ++i) {
        var h = list[i];
        if (!h) continue;
        var hg = String(h.group || _tr("默认分组")).trim();
        if (g !== _tr("全部") && hg !== g) continue;
        if (q.length > 0) {
            var hay = (String(h.label || "") + " " + String(h.hostname || "") + " "
                + String(h.username || "") + " " + hg + " " + String(h.protocol || "")).toLowerCase();
            if (hay.indexOf(q) < 0) continue;
        }
        out.push(h);
    }
    return out;
}

function sortFileEntries(entries, showHidden, query) {
    var list = entries || [];
    var q = String(query || "").trim().toLowerCase();
    var filtered = [];
    for (var i = 0; i < list.length; ++i) {
        var it = list[i];
        if (!it || !it.name) continue;
        var name = String(it.name);
        if (name === "." || name === "..") continue;
        if (!showHidden && name.startsWith(".")) continue;
        if (q.length > 0 && name.toLowerCase().indexOf(q) < 0) continue;
        filtered.push(it);
    }
    filtered.sort(function(a, b) {
        var aDir = (a.type === "directory" || a.isDirectory === true);
        var bDir = (b.type === "directory" || b.isDirectory === true);
        if (aDir !== bDir) return aDir ? -1 : 1;
        return String(a.name || "").toLowerCase().localeCompare(String(b.name || "").toLowerCase());
    });
    return filtered;
}

function isEntryDirectory(entry) {
    if (!entry) return false;
    return entry.type === "directory" || entry.isDirectory === true;
}

function protocolBadgeLabel(proto) {
    var p = String(proto || "ssh").toLowerCase();
    if (p === "local") return "PTY";
    if (p === "telnet") return "TELNET";
    return "SSH";
}

function forwardTypeLabel(t) {
    var k = String(t || "local").toLowerCase();
    if (k === "remote") return _tr("远程转发 (-R)");
    if (k === "dynamic") return "SOCKS5 (-D)";
    return _tr("本地转发 (-L)");
}

function hostSummaryById(hosts, hostId) {
    var list = hosts || [];
    for (var i = 0; i < list.length; ++i) {
        if (list[i] && String(list[i].id) === String(hostId)) {
            return String(list[i].label || list[i].hostname || hostId);
        }
    }
    return String(hostId || _tr("未绑定"));
}
