.pragma library

function toList(val) {
    if (!val) return [];
    if (typeof val.length === "number") {
        var out = [];
        for (var i = 0; i < val.length; i++) out.push(val[i]);
        return out;
    }
    return [];
}

function clamp01(v) {
    var n = Number(v);
    if (isNaN(n)) return 0.5;
    if (n < 0) return 0;
    if (n > 1) return 1;
    return n;
}

function formatBytes(n) {
    var b = Number(n || 0);
    if (b < 1024) return b + " B";
    if (b < 1024 * 1024) return (b / 1024).toFixed(1) + " KB";
    return (b / (1024 * 1024)).toFixed(1) + " MB";
}

function formatDurationMs(ms) {
    var s = Math.max(0, Math.round(Number(ms || 0) / 1000));
    var m = Math.floor(s / 60);
    var rem = s % 60;
    return (m > 0 ? m + "m " : "") + rem + "s";
}

function isInstallablePackagePath(pathStr) {
    var p = String(pathStr || "").trim().toLowerCase();
    return p.endsWith(".apk") || p.endsWith(".xapk") || p.endsWith(".apks")
        || p.endsWith(".hap") || p.endsWith(".hsp") || p.endsWith(".app") || p.endsWith(".ipa");
}

function cleanFileUrl(u) {
    var s = String(u || "").trim();
    if (s.indexOf("file:///") === 0) {
        var body = decodeURIComponent(s.slice(7));
        // Windows: /C:/foo -> C:/foo
        if (body.length >= 3 && body.charAt(0) === "/" && body.charAt(2) === ":") {
            return body.slice(1);
        }
        return body;
    }
    if (s.indexOf("file://") === 0) {
        return decodeURIComponent(s.slice(7));
    }
    return s;
}

function devicePresets() {
    return [
        { id: "pixel_9_pro", label: "Flagship Phone (1280x2856)", width: 1280, height: 2856, dpi: 480, ramMb: 4096 },
        { id: "pixel_8", label: "Standard Phone (1080x2400)", width: 1080, height: 2400, dpi: 420, ramMb: 4096 },
        { id: "hd_720", label: "HD 720p (720x1280)", width: 720, height: 1280, dpi: 320, ramMb: 2048 },
        { id: "tablet_11", label: "Tablet 11\" (1600x2560)", width: 1600, height: 2560, dpi: 320, ramMb: 6144 },
        { id: "foldable", label: "Foldable (1840x2208)", width: 1840, height: 2208, dpi: 420, ramMb: 6144 }
    ];
}

function gpsPresets() {
    return [
        { id: "beijing", lat: 39.9042, lon: 116.4074, tag: "BJ" },
        { id: "shanghai", lat: 31.2304, lon: 121.4737, tag: "SH" },
        { id: "shenzhen", lat: 22.5431, lon: 114.0579, tag: "SZ" },
        { id: "tokyo", lat: 35.6762, lon: 139.6503, tag: "TYO" },
        { id: "sanfrancisco", lat: 37.7749, lon: -122.4194, tag: "SF" }
    ];
}

function computeWasdTarget(item, pressedMap) {
    var up = !!pressedMap["W"];
    var down = !!pressedMap["S"];
    var left = !!pressedMap["A"];
    var right = !!pressedMap["D"];
    var dx = (right ? 1 : 0) - (left ? 1 : 0);
    var dy = (down ? 1 : 0) - (up ? 1 : 0);
    var cx = clamp01(item.nx);
    var cy = clamp01(item.ny);
    if (dx === 0 && dy === 0) {
        return { active: false, nx: cx, ny: cy };
    }
    var mag = Math.sqrt(dx * dx + dy * dy);
    var r = Math.max(0.05, Math.min(0.22, Number(item.radius || 0.11)));
    return {
        active: true,
        nx: clamp01(cx + (dx / mag) * r),
        ny: clamp01(cy + (dy / mag) * r)
    };
}

function keyCodeToLabel(qtKey) {
    if (qtKey >= Qt.Key_A && qtKey <= Qt.Key_Z) {
        return String.fromCharCode(65 + (qtKey - Qt.Key_A));
    }
    if (qtKey >= Qt.Key_0 && qtKey <= Qt.Key_9) {
        return String.fromCharCode(48 + (qtKey - Qt.Key_0));
    }
    switch (qtKey) {
    case Qt.Key_Space: return "Space";
    case Qt.Key_Return:
    case Qt.Key_Enter: return "Enter";
    case Qt.Key_Escape: return "Esc";
    case Qt.Key_Tab: return "Tab";
    case Qt.Key_Backspace: return "Backspace";
    case Qt.Key_Up: return "Up";
    case Qt.Key_Down: return "Down";
    case Qt.Key_Left: return "Left";
    case Qt.Key_Right: return "Right";
    case Qt.Key_Shift: return "Shift";
    default: return "";
    }
}
