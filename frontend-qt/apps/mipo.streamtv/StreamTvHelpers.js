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

function sourceKindLabel(kind) {
    var k = String(kind || "").toLowerCase();
    if (k === "local_dir") return "本地";
    if (k === "tvbox") return "多线路";
    return "播单";
}

function collectGroups(items) {
    var seen = {};
    var out = ["all"];
    var list = toList(items);
    for (var i = 0; i < list.length; i++) {
        var g = String((list[i] && list[i].group) || "").trim();
        if (g.length > 0 && !seen[g]) {
            seen[g] = true;
            out.push(g);
        }
    }
    return out;
}

function isFavorited(favorites, itemId) {
    var id = String(itemId || "");
    if (!id) return false;
    var list = toList(favorites);
    for (var i = 0; i < list.length; i++) {
        if (list[i] && String(list[i].id || "") === id) return true;
    }
    return false;
}

function formatDurationSec(sec) {
    var n = Math.max(0, Math.floor(Number(sec || 0)));
    var h = Math.floor(n / 3600);
    var m = Math.floor((n % 3600) / 60);
    var s = n % 60;
    var mm = m < 10 ? ("0" + m) : String(m);
    var ss = s < 10 ? ("0" + s) : String(s);
    return h > 0 ? (h + ":" + mm + ":" + ss) : (mm + ":" + ss);
}
