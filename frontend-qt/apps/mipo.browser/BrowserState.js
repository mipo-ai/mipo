.pragma library

function _tr(s) { return typeof qsTr === "function" ? qsTr(s) : s; }
function searchEngines() {
    return [
        { id: "bing", name: "Bing", shortName: "Bing", template: "https://cn.bing.com/search?q={q}" },
        { id: "google", name: "Google", shortName: "Google", template: "https://www.google.com/search?q={q}" },
        { id: "baidu", name: _tr("百度"), shortName: _tr("百度"), template: "https://www.baidu.com/s?wd={q}" },
        { id: "ddg", name: "DuckDuckGo", shortName: "DDG", template: "https://duckduckgo.com/?q={q}" },
        { id: "github", name: "GitHub", shortName: "GitHub", template: "https://github.com/search?q={q}" }
    ];
}
var SEARCH_ENGINES = searchEngines();

function findEngine(engineId) {
    var list = searchEngines();
    var key = String(engineId || "bing").toLowerCase();
    for (var i = 0; i < list.length; i++) {
        if (list[i].id === key) return list[i];
    }
    return list[0];
}

function nextEngineId(currentId) {
    var list = searchEngines();
    var key = String(currentId || "bing").toLowerCase();
    for (var i = 0; i < list.length; i++) {
        if (list[i].id === key) return list[(i + 1) % list.length].id;
    }
    return list[0].id;
}

function isLikelyUrl(raw) {
    var text = String(raw || "").trim();
    if (!text) return false;
    if (/^(about:|data:|blob:|javascript:|file:)/i.test(text)) return true;
    if (/^[a-zA-Z][a-zA-Z0-9+.-]*:\/\//.test(text)) return true;
    if (/^(localhost|127\.0\.0\.1|0\.0\.0\.0|\[::1\])(:\d+)?(\/.*|\?.*|#.*)?$/i.test(text)) return true;
    if (/^\d{1,3}(\.\d{1,3}){3}(:\d+)?(\/.*)?$/.test(text)) return true;
    if (text.indexOf(" ") < 0 && /^[a-zA-Z0-9-]+(\.[a-zA-Z0-9-]+)+(:\d+)?(\/.*|\?.*|#.*)?$/.test(text)) return true;
    return false;
}

function resolveInputToUrl(raw, engineId) {
    var text = String(raw || "").trim();
    if (!text) return "";
    if (/^(about:|data:|blob:|javascript:|file:)/i.test(text)) return text;
    if (/^[a-zA-Z][a-zA-Z0-9+.-]*:\/\//.test(text)) return text;
    if (/^(localhost|127\.0\.0\.1|0\.0\.0\.0|\[::1\])(:\d+)?(\/.*|\?.*|#.*)?$/i.test(text)) return "http://" + text;
    if (/^\d{1,3}(\.\d{1,3}){3}(:\d+)?(\/.*)?$/.test(text)) return "http://" + text;
    if (isLikelyUrl(text)) return "https://" + text;
    var eng = findEngine(engineId);
    return eng.template.replace("{q}", encodeURIComponent(text));
}

function clampZoom(pct) {
    var n = Math.round(Number(pct || 100));
    if (isNaN(n)) return 100;
    return Math.max(50, Math.min(200, n));
}

function securityBadgeForUrl(urlStr) {
    var s = String(urlStr || "").trim().toLowerCase();
    if (!s || s === "about:blank") return { label: _tr("新标签"), tone: "neutral" };
    if (s.indexOf("https://") === 0) return { label: "HTTPS", tone: "secure" };
    if (s.indexOf("http://localhost") === 0 || s.indexOf("http://127.0.0.1") === 0) return { label: _tr("本地"), tone: "local" };
    if (s.indexOf("http://") === 0) return { label: "HTTP", tone: "warn" };
    return { label: _tr("页面"), tone: "neutral" };
}

function appendHistory(historyList, entry) {
    if (!entry || !entry.url || entry.url === "about:blank") return Array.isArray(historyList) ? historyList : [];
    var url = String(entry.url);
    var title = String(entry.title || url);
    var list = Array.isArray(historyList) ? historyList.slice() : [];
    if (list.length > 0 && list[0].url === url) {
        list[0] = { url: url, title: title, visitedAt: entry.visitedAt || Date.now() };
        return list;
    }
    var filtered = [];
    for (var i = 0; i < list.length; i++) {
        if (list[i].url !== url) filtered.push(list[i]);
        if (filtered.length >= 149) break;
    }
    filtered.unshift({ url: url, title: title, visitedAt: entry.visitedAt || Date.now() });
    return filtered;
}

function filterHistory(historyList, query) {
    var list = Array.isArray(historyList) ? historyList : [];
    var q = String(query || "").trim().toLowerCase();
    if (!q) return list;
    return list.filter(function(item) {
        return String(item.url || "").toLowerCase().indexOf(q) >= 0 ||
            String(item.title || "").toLowerCase().indexOf(q) >= 0;
    });
}

function formatVisitedTime(ts) {
    var d = new Date(Number(ts || 0));
    if (isNaN(d.getTime())) return "";
    function pad(n) { return n < 10 ? ("0" + n) : String(n); }
    return pad(d.getHours()) + ":" + pad(d.getMinutes());
}

var DEFAULT_BOOKMARKS = [
    { url: "https://www.google.com/", title: "Google" },
    { url: "https://cn.bing.com/", title: "Bing" },
    { url: "https://github.com/", title: "GitHub" },
    { url: "https://www.baidu.com/", title: _tr("百度") },
    { url: "https://www.bilibili.com/", title: "Bilibili" },
    { url: "http://localhost:3000/", title: "Localhost:3000" }
];

function isBookmarked(bookmarks, url) {
    var target = String(url || "").trim();
    if (!target || !Array.isArray(bookmarks)) return false;
    for (var i = 0; i < bookmarks.length; i++) {
        if (String(bookmarks[i].url || "").trim() === target) return true;
    }
    return false;
}

function toggleBookmark(bookmarks, entry) {
    var url = String((entry && entry.url) || "").trim();
    if (!url || url === "about:blank") return { added: false, list: Array.isArray(bookmarks) ? bookmarks : [] };
    var list = Array.isArray(bookmarks) ? bookmarks.slice() : [];
    for (var i = 0; i < list.length; i++) {
        if (String(list[i].url || "").trim() === url) {
            list.splice(i, 1);
            return { added: false, list: list };
        }
    }
    list.push({ url: url, title: String((entry && entry.title) || url).trim(), addedAt: Date.now() });
    return { added: true, list: list };
}

function removeBookmark(bookmarks, url) {
    var target = String(url || "").trim();
    return (Array.isArray(bookmarks) ? bookmarks : []).filter(function(b) {
        return String(b.url || "").trim() !== target;
    });
}

function serializeTabsForSession(tabsList, activeTabId) {
    var tabs = Array.isArray(tabsList) ? tabsList : [];
    var items = [];
    var activeIdx = 0;
    for (var i = 0; i < tabs.length; i++) {
        var t = tabs[i];
        if (!t || t.isPrivate || t.aiGroup || t.isBlank || !t.url) continue;
        if (t.tabId === activeTabId) activeIdx = items.length;
        items.push({ url: String(t.url), title: String(t.title || ""), pinned: t.pinned === true, zoom: Number(t.zoom || 100) });
    }
    return { activeIndex: activeIdx, tabs: items.slice(0, 20) };
}

function buildOmniboxSuggestions(query, tabsList, historyList, engineId, bookmarksList) {
    var q = String(query || "").trim();
    var qLow = q.toLowerCase();
    var out = [];
    var seenUrl = ({});

    if (q.length > 0) {
        var eng = findEngine(engineId);
        if (isLikelyUrl(q)) {
            var directUrl = resolveInputToUrl(q, engineId);
            out.push({ kind: "url", title: directUrl, subtitle: _tr("直接访问网址"), url: directUrl, tabId: "" });
            seenUrl[directUrl] = true;
        } else {
            out.push({ kind: "search", title: q, subtitle: _tr("使用 ") + eng.name + _tr(" 搜索"), url: resolveInputToUrl(q, engineId), tabId: "" });
        }
    }

    var bms = Array.isArray(bookmarksList) ? bookmarksList : [];
    for (var b = 0; b < bms.length && out.length < 8; b++) {
        var bm = bms[b];
        if (!bm || !bm.url || seenUrl[bm.url]) continue;
        if (!qLow || bm.url.toLowerCase().indexOf(qLow) >= 0 || String(bm.title || "").toLowerCase().indexOf(qLow) >= 0) {
            out.push({ kind: "bookmark", title: bm.title || bm.url, subtitle: bm.url, url: bm.url, tabId: "" });
            seenUrl[bm.url] = true;
        }
    }

    var tabs = Array.isArray(tabsList) ? tabsList : [];
    for (var i = 0; i < tabs.length && out.length < 8; i++) {
        var t = tabs[i];
        if (!t || !t.url || seenUrl[t.url]) continue;
        if (!qLow || t.url.toLowerCase().indexOf(qLow) >= 0 || String(t.title || "").toLowerCase().indexOf(qLow) >= 0) {
            out.push({ kind: "tab", title: t.title || t.url, subtitle: _tr("切换到已打开标签页 · ") + t.url, url: t.url, tabId: t.tabId });
            seenUrl[t.url] = true;
        }
    }

    var hist = Array.isArray(historyList) ? historyList : [];
    for (var j = 0; j < hist.length && out.length < 8; j++) {
        var h = hist[j];
        if (!h || !h.url || seenUrl[h.url]) continue;
        if (!qLow || h.url.toLowerCase().indexOf(qLow) >= 0 || String(h.title || "").toLowerCase().indexOf(qLow) >= 0) {
            out.push({ kind: "history", title: h.title || h.url, subtitle: h.url, url: h.url, tabId: "" });
            seenUrl[h.url] = true;
        }
    }
    return out;
}

function countTextMatches(text, query) {
    var src = String(text || "");
    var q = String(query || "");
    if (!src || !q) return 0;
    var hay = src.toLowerCase();
    var needle = q.toLowerCase();
    var count = 0;
    var from = 0;
    while (from <= hay.length) {
        var idx = hay.indexOf(needle, from);
        if (idx < 0) break;
        count++;
        from = idx + Math.max(1, needle.length);
        if (count >= 999) break;
    }
    return count;
}

function createLitePageRecord(targetUrl, res, prevPage, pushHistory, hostFn, liteParser) {
    var hist = (prevPage && prevPage.history) ? prevPage.history.slice() : [];
    var histIdx = (prevPage && typeof prevPage.historyIdx === "number") ? prevPage.historyIdx : -1;
    if (pushHistory !== false) {
        hist = hist.slice(0, histIdx + 1);
        if (hist.length === 0 || hist[hist.length - 1] !== targetUrl) hist.push(targetUrl);
        histIdx = hist.length - 1;
    }
    var bodyStr = String((res && res.body) || "");
    var statusCode = Number((res && res.statusCode) || 0);
    var durationMs = Number((res && res.durationMs) || 0);
    var errText = (res && res.ok) ? "" : String((res && res.error) || (statusCode > 0 ? ("HTTP " + statusCode) : _tr("页面加载失败")));
    var parsed = bodyStr.length > 0
        ? liteParser.parseHtmlForLiteView(bodyStr, targetUrl)
        : { title: hostFn(targetUrl), plainText: errText || _tr("暂无响应内容"), richHtml: "<p style='color:#dc2626;'>" + liteParser.escapeHtmlText(errText || _tr("无法加载此页面")) + "</p>", links: [] };
    return {
        pageObj: {
            url: targetUrl, title: parsed.title || hostFn(targetUrl), html: bodyStr,
            plainText: parsed.plainText, richHtml: parsed.richHtml, links: parsed.links,
            statusCode: statusCode, durationMs: durationMs, error: errText,
            history: hist, historyIdx: histIdx
        },
        netEntry: { request_id: "net_lite_" + Date.now(), type: "document", method: "GET", url: targetUrl, status: statusCode, ok: Boolean(res && res.ok), duration_ms: durationMs, started_at: Date.now(), error: errText },
        errText: errText
    };
}

