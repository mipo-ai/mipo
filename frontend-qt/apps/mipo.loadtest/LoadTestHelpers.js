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
    if (v <= 0) return "0 ms";
    if (v < 10) return v.toFixed(2) + " ms";
    if (v < 1000) return v.toFixed(1) + " ms";
    return (v / 1000).toFixed(2) + " s";
}

function formatDurationMs(ms) {
    var totalSec = Math.max(0, Math.floor(Number(ms || 0) / 1000));
    var min = Math.floor(totalSec / 60);
    var sec = totalSec % 60;
    return (min > 0 ? (min + "m ") : "") + sec + "s";
}

function statusEntries(statusMap) {
    if (!statusMap || typeof statusMap !== "object") return [];
    var keys = Object.keys(statusMap).sort();
    var out = [];
    for (var i = 0; i < keys.length; i++) {
        var k = keys[i];
        out.push({code: k, count: Number(statusMap[k] || 0)});
    }
    return out;
}

function presetScenarios() {
    return [
        {
            name: _tr("健康检查 (轻量 10 并发)"),
            method: "GET",
            concurrency: 10,
            durationSec: 10,
            totalRequests: 0,
            headers: "Accept: application/json",
            body: ""
        },
        {
            name: _tr("高并发接口压测 (30 并发 / 20s)"),
            method: "GET",
            concurrency: 30,
            durationSec: 20,
            totalRequests: 0,
            headers: "Accept: application/json",
            body: ""
        },
        {
            name: _tr("POST JSON 写入测试 (500 次)"),
            method: "POST",
            concurrency: 16,
            durationSec: 15,
            totalRequests: 500,
            headers: "Content-Type: application/json\nAccept: application/json",
            body: "{\n  \"ping\": \"mipo-loadtest\",\n  \"ts\": 1\n}"
        }
    ];
}
var PRESET_SCENARIOS = presetScenarios();
