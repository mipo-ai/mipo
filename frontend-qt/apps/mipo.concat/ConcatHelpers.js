.pragma library

function _tr(s) { return typeof qsTr === "function" ? qsTr(s) : s; }
function formatTimecode(sec) {
    var total = Math.max(0, Number(sec || 0));
    var mins = Math.floor(total / 60);
    var secs = Math.floor(total % 60);
    var centis = Math.floor((total - Math.floor(total)) * 100);
    function pad(n) { return n < 10 ? "0" + n : String(n); }
    return pad(mins) + ":" + pad(secs) + "." + pad(centis);
}

function filterPresets() {
    return [
        { id: "none", label: _tr("原片") },
        { id: "cinema", label: _tr("电影质感") },
        { id: "warm", label: _tr("暖阳") },
        { id: "cool", label: _tr("清冷") },
        { id: "vintage", label: _tr("复古") },
        { id: "bw", label: _tr("黑白") },
        { id: "vivid", label: _tr("鲜明") }
    ];
}
var FILTER_PRESETS = filterPresets();

function exportPresets() {
    return [
        { id: "1080p", label: _tr("1080P 横屏 (16:9)"), width: 1920, height: 1080, fps: 30 },
        { id: "shorts", label: _tr("1080P 竖屏 (9:16)"), width: 1080, height: 1920, fps: 30 },
        { id: "4k", label: _tr("4K 超清 (60fps)"), width: 3840, height: 2160, fps: 60 },
        { id: "square", label: _tr("方形 (1:1)"), width: 1080, height: 1080, fps: 30 }
    ];
}
var EXPORT_PRESETS = exportPresets();

function computeTimeline(clips) {
    var cursor = 0;
    var laid = [];
    for (var i = 0; i < clips.length; i++) {
        var c = clips[i];
        var span = Math.max(0.1, (Number(c.trimOut) - Number(c.trimIn)) / Math.max(0.25, Number(c.speed || 1.0)));
        laid.push(Object.assign({}, c, { startAt: cursor, spanSec: span }));
        cursor += span;
    }
    return { clips: laid, totalDuration: cursor };
}

function findClipAtTime(laidClips, timeSec) {
    if (!laidClips || laidClips.length === 0) return null;
    for (var i = 0; i < laidClips.length; i++) {
        var c = laidClips[i];
        if (timeSec >= c.startAt && timeSec <= c.startAt + c.spanSec + 0.001) {
            var localOffset = Math.max(0, timeSec - c.startAt);
            var sourceTime = Number(c.trimIn || 0) + localOffset * Math.max(0.25, Number(c.speed || 1.0));
            return { index: i, clip: c, sourceTime: sourceTime };
        }
    }
    var last = laidClips[laidClips.length - 1];
    return { index: laidClips.length - 1, clip: last, sourceTime: Number(last.trimIn || 0) };
}
