.pragma library

function _tr(s) { return typeof qsTr === "function" ? qsTr(s) : s; }
function formatBytes(bytes) {
    var b = Number(bytes || 0);
    if (b < 1024) return b + " B";
    if (b < 1024 * 1024) return (b / 1024).toFixed(1) + " KB";
    return (b / (1024 * 1024)).toFixed(2) + " MB";
}

function formatMs(ms) {
    var v = Number(ms || 0);
    if (v <= 0) return "-";
    if (v < 10) return v.toFixed(1) + "ms";
    if (v < 1000) return Math.round(v) + "ms";
    return (v / 1000).toFixed(2) + "s";
}

function formatClock(timestampMs) {
    if (!timestampMs) return "";
    var d = new Date(Number(timestampMs));
    function pad(n) { return n < 10 ? "0" + n : String(n); }
    return pad(d.getHours()) + ":" + pad(d.getMinutes()) + ":" + pad(d.getSeconds());
}

function statusColor(status, palette) {
    var s = Number(status || 0);
    if (s >= 200 && s < 300) return palette.success;
    if (s >= 300 && s < 400) return palette.info;
    if (s >= 400 && s < 500) return palette.warning;
    if (s >= 500 || s === 0) return palette.danger;
    return palette.muted;
}

function tryPrettyBody(body) {
    var text = String(body || "");
    if (!text) return _tr("(空正文)");
    var trimmed = text.trim();
    if (trimmed.indexOf("{") === 0 || trimmed.indexOf("[") === 0) {
        try {
            return JSON.stringify(JSON.parse(trimmed), null, 2);
        } catch (e) {}
    }
    return text;
}

function buildCurl(flow) {
    if (!flow || !flow.url) return "";
    if (flow.protocol === "HTTPS-TUNNEL") {
        return "curl -x http://127.0.0.1:8888 " + JSON.stringify(String(flow.url));
    }
    var parts = ["curl -i -X " + String(flow.method || "GET")];
    var hdrs = String(flow.requestHeaders || "").split("\n");
    for (var i = 0; i < hdrs.length; i++) {
        var line = hdrs[i].trim();
        if (!line) continue;
        var low = line.toLowerCase();
        if (low.indexOf("content-length:") === 0 || low.indexOf("host:") === 0) continue;
        parts.push("-H " + JSON.stringify(line));
    }
    if (flow.requestBody) {
        parts.push("--data-raw " + JSON.stringify(String(flow.requestBody)));
    }
    parts.push(JSON.stringify(String(flow.url)));
    return parts.join(" \\\n  ");
}
