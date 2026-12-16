.pragma library

function _tr(s) { return typeof qsTr === "function" ? qsTr(s) : s; }
function normalizeUrl(raw) {
    var text = String(raw || "").trim();
    if (!text) return "";
    if (/^(about:|data:|blob:|javascript:)/i.test(text)) return text;
    if (/^[a-zA-Z][a-zA-Z0-9+.-]*:\/\//.test(text)) return text;
    if (/^(localhost|127\.0\.0\.1|0\.0\.0\.0|\[::1\])(:\d+)?(\/.*|\?.*|#.*)?$/i.test(text)) return "http://" + text;
    if (/^\d{1,3}(\.\d{1,3}){3}(:\d+)?(\/.*)?$/.test(text)) return "http://" + text;
    if (text.indexOf(" ") < 0 && text.indexOf(".") > 0) return "https://" + text;
    return "https://cn.bing.com/search?q=" + encodeURIComponent(text);
}

function hostOf(urlStr) {
    var s = String(urlStr || "");
    var m = s.match(/^[a-zA-Z][a-zA-Z0-9+.-]*:\/\/([^\/?#]+)/);
    return m ? m[1] : s;
}

function decodeHtmlEntities(str) {
    return String(str || "")
        .replace(/&nbsp;/gi, " ")
        .replace(/&amp;/gi, "&")
        .replace(/&lt;/gi, "<")
        .replace(/&gt;/gi, ">")
        .replace(/&quot;/gi, "\"")
        .replace(/&#39;|&apos;/gi, "'")
        .replace(/&#(\d+);/g, function(_, d) { return String.fromCharCode(Number(d)); })
        .replace(/&#x([0-9a-fA-F]+);/g, function(_, h) { return String.fromCharCode(parseInt(h, 16)); });
}

function escapeHtmlText(str) {
    return String(str || "")
        .replace(/&/g, "&amp;")
        .replace(/</g, "&lt;")
        .replace(/>/g, "&gt;")
        .replace(/"/g, "&quot;");
}

function resolveRelativeUrl(baseUrl, href) {
    var h = String(href || "").trim();
    if (!h || h.indexOf("javascript:") === 0 || h.indexOf("mailto:") === 0 || h.charAt(0) === "#") return "";
    if (/^https?:\/\//i.test(h)) return h;
    var base = String(baseUrl || "").trim();
    var originMatch = base.match(/^([a-zA-Z]+:\/\/[^\/?#]+)/);
    var origin = originMatch ? originMatch[1] : "";
    if (!origin) return h;
    if (h.indexOf("//") === 0) {
        var proto = base.match(/^([a-zA-Z]+:)/);
        return (proto ? proto[1] : "https:") + h;
    }
    if (h.charAt(0) === "/") return origin + h;
    var dir = base.replace(/[?#].*$/, "");
    var slash = dir.lastIndexOf("/");
    if (slash > origin.length) dir = dir.slice(0, slash + 1);
    else dir = origin + "/";
    return dir + h;
}

function parseHtmlForLiteView(rawBody, baseUrl) {
    var raw = String(rawBody || "");
    var trimmed = raw.trim();
    if ((trimmed.charAt(0) === "{" || trimmed.charAt(0) === "[") && trimmed.indexOf("<html") < 0) {
        return {
            title: hostOf(baseUrl) || _tr("JSON 响应"),
            plainText: raw,
            richHtml: "<pre style='white-space:pre-wrap;font-family:monospace;font-size:12px;'>" + escapeHtmlText(raw) + "</pre>",
            links: []
        };
    }

    var titleMatch = raw.match(/<title[^>]*>([\s\S]*?)<\/title>/i);
    var title = titleMatch ? decodeHtmlEntities(titleMatch[1].replace(/\s+/g, " ").trim()) : hostOf(baseUrl);

    var cleaned = raw
        .replace(/<!--[\s\S]*?-->/g, " ")
        .replace(/<(script|style|noscript|svg|head)[^>]*>[\s\S]*?<\/\1>/gi, " ");

    var links = [];
    var seenHref = ({});
    var linkRegex = /<a\b[^>]*href\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))[^>]*>([\s\S]*?)<\/a>/gi;
    var m;
    while ((m = linkRegex.exec(cleaned)) !== null && links.length < 80) {
        var href = resolveRelativeUrl(baseUrl, m[1] || m[2] || m[3] || "");
        if (!href || seenHref[href]) continue;
        var label = decodeHtmlEntities(String(m[4] || "").replace(/<[^>]+>/g, " ").replace(/\s+/g, " ").trim());
        if (!label) label = href;
        seenHref[href] = true;
        links.push({ ref: "lite_" + (links.length + 1), href: href, text: label.slice(0, 120) });
    }

    var withBlocks = cleaned
        .replace(/<br\s*\/?>/gi, "\n")
        .replace(/<\/(p|div|li|tr|h1|h2|h3|h4|h5|h6|section|article|header|footer|blockquote|pre)>/gi, "\n");
    var plainText = decodeHtmlEntities(withBlocks.replace(/<[^>]+>/g, " "))
        .replace(/[ \t]+/g, " ")
        .replace(/\n[ \t]+/g, "\n")
        .replace(/\n{3,}/g, "\n\n")
        .trim();

    var blocks = [];
    if (title) blocks.push("<h2 style='margin-top:0;margin-bottom:8px;'>" + escapeHtmlText(title) + "</h2>");
    var lines = plainText ? plainText.split("\n") : [];
    var maxLines = Math.min(lines.length, 240);
    for (var i = 0; i < maxLines; i++) {
        var ln = lines[i].trim();
        if (!ln) continue;
        blocks.push("<p style='margin:6px 0;line-height:1.55;'>" + escapeHtmlText(ln) + "</p>");
    }
    if (links.length > 0) {
        blocks.push(_tr("<hr/><p style='font-weight:bold;margin-top:10px;'>页面链接（点击可直接跳转）：</p><ul>"));
        for (var k = 0; k < Math.min(links.length, 30); k++) {
            var lk = links[k];
            blocks.push("<li style='margin:4px 0;'><a href='" + escapeHtmlText(lk.href) + "' style='color:#d97706;'>" + escapeHtmlText(lk.text) + "</a></li>");
        }
        blocks.push("</ul>");
    }
    if (blocks.length === 0) {
        blocks.push(_tr("<p style='color:#64748b;'>页面返回内容为空，可切换至「源码」视图或在外部浏览器查看。</p>"));
    }

    return {
        title: title || hostOf(baseUrl),
        plainText: plainText,
        richHtml: blocks.join(""),
        links: links
    };
}
