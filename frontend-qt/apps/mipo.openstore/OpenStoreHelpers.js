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
    if (b <= 0) return "";
    if (b < 1024) return b + " B";
    if (b < 1024 * 1024) return (b / 1024).toFixed(1) + " KB";
    if (b < 1024 * 1024 * 1024) return (b / (1024 * 1024)).toFixed(1) + " MB";
    return (b / (1024 * 1024 * 1024)).toFixed(2) + " GB";
}

function shortSha(sha) {
    var s = String(sha || "").trim();
    if (s.length <= 16) return s;
    return s.slice(0, 10) + "..." + s.slice(-6);
}

function monogram(name) {
    var n = String(name || "").trim();
    if (!n) return "OS";
    var parts = n.split(/[\s/_-]+/).filter(Boolean);
    if (parts.length >= 2) return (parts[0][0] + parts[1][0]).toUpperCase();
    return n.slice(0, 2).toUpperCase();
}
