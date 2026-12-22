.pragma library

function legacyDefaultNoProxyList() {
    return "localhost,127.0.0.1,::1,*.local,10.0.0.0/8,172.16.0.0/12,192.168.0.0/16";
}

function defaultNoProxyList() {
    return "localhost,127.0.0.1,127.0.0.0/8,::1,[::1],0.0.0.0,.local,10.0.0.0/8,172.16.0.0/12,192.168.0.0/16,.apifox.com,.apifox.cn";
}

function normalizeHost(raw) {
    var s = String(raw || "").trim();
    if (!s) return "127.0.0.1";
    s = s.replace(/^https?:\/\//i, "").replace(/^socks5h?:\/\//i, "");
    var slashIdx = s.indexOf("/");
    if (slashIdx >= 0) s = s.slice(0, slashIdx);
    return s || "127.0.0.1";
}

function normalizePort(raw, fallback) {
    var n = parseInt(String(raw || ""), 10);
    if (!isNaN(n) && n >= 1 && n <= 65535) return n;
    var fb = parseInt(String(fallback || ""), 10);
    return (!isNaN(fb) && fb >= 1 && fb <= 65535) ? fb : 8888;
}

function normalizeProxyUrl(raw, defaultScheme, host, port) {
    var s = String(raw || "").trim();
    if (!s) {
        return defaultScheme + "://" + normalizeHost(host) + ":" + normalizePort(port, 8888);
    }
    if (/^[a-zA-Z][a-zA-Z0-9+.-]*:\/\//.test(s)) return s;
    return defaultScheme + "://" + s;
}

function buildEffectiveProxyUrls(cfg) {
    var host = normalizeHost(cfg && cfg.proxyHost);
    var port = normalizePort(cfg && cfg.proxyPort, 8888);
    if (cfg && cfg.separateProxyUrls) {
        return {
            httpProxy: normalizeProxyUrl(cfg.customHttpProxy, "http", host, port),
            socksProxy: normalizeProxyUrl(cfg.customSocksProxy, "socks5", host, port)
        };
    }
    return {
        httpProxy: "http://" + host + ":" + port,
        socksProxy: "socks5://" + host + ":" + port
    };
}

function normalizeCategory(raw) {
    var c = String(raw || "").trim().toLowerCase();
    if (c === "ide") return "ide";
    if (c === "api_dev" || c === "devtool") return "api_dev";
    if (c === "browser") return "browser";
    if (c === "desktop_app" || c === "ai" || c === "collab") return "desktop_app";
    return "general";
}

function appTileColor(appItem, accentColor) {
    if (!appItem) return accentColor;
    var n = String(appItem.name || "").toLowerCase();
    var cat = normalizeCategory(appItem.category);
    if (n.indexOf("antigravity") >= 0) return "#6366f1";
    if (n.indexOf("cursor") >= 0) return "#06b6d4";
    if (n.indexOf("code") >= 0 || n.indexOf("windsurf") >= 0) return "#3b82f6";
    if (n.indexOf("claude") >= 0) return "#d97706";
    if (n.indexOf("chatgpt") >= 0 || n.indexOf("openai") >= 0) return "#10b981";
    if (cat === "browser") return "#ec4899";
    if (cat === "api_dev") return "#8b5cf6";
    if (cat === "desktop_app") return "#0ea5e9";
    return "#64748b";
}

function appMonogram(appItem) {
    if (!appItem || !appItem.name) return "A";
    var s = String(appItem.name).trim();
    var l = s.toLowerCase();
    if (l.indexOf("antigravity") >= 0) return "AG";
    if (l.indexOf("cursor") >= 0) return "CU";
    if (l.indexOf("visual studio code") >= 0 || s === "Code") return "VS";
    if (l.indexOf("windsurf") >= 0) return "WS";
    if (l.indexOf("claude") >= 0) return "CL";
    if (l.indexOf("chrome") >= 0) return "GC";
    return s.slice(0, 2).toUpperCase();
}

function categoryAppCount(localApps, catId) {
    if (catId === "all") return localApps.length;
    var c = 0;
    for (var i = 0; i < localApps.length; i++) {
        if (normalizeCategory(localApps[i].category) === catId) c++;
    }
    return c;
}

function filterLocalApps(localApps, categoryFilter, searchQuery) {
    var q = String(searchQuery || "").trim().toLowerCase();
    var out = [];
    for (var i = 0; i < localApps.length; i++) {
        var a = localApps[i];
        if (categoryFilter !== "all" && normalizeCategory(a.category) !== categoryFilter) continue;
        if (q.length > 0) {
            var blob = (String(a.name || "") + " " + String(a.processName || "") + " " + String(a.executablePath || "") + " " + String(a.categoryLabel || "")).toLowerCase();
            if (blob.indexOf(q) < 0) continue;
        }
        out.push(a);
    }
    return out;
}
