.pragma library

function _tr(s) { return typeof qsTr === "function" ? qsTr(s) : s; }
function defaultAgents() {
    return [
        {
            id: "desktop",
            name: _tr("全屏桌面"),
            shortTag: "SCR",
            accent: "#64748B",
            defaultStyle: "codex",
            defaultChannel: "gui",
            description: _tr("查看并操控远程整块屏幕或任意窗口"),
            installed: true,
            running: true,
            isCustom: false
        }
    ];
}

function sanitizeAgentDescription(raw) {
    var s = String(raw || "").trim();
    if (!s) return "";
    return s.replace(/^(?:OpenAI|Google|Anthropic)\s+/i, "").trim();
}

function _toList(v) {
    if (!v || typeof v !== "object" || typeof v.length !== "number") return [];
    if (Array.isArray(v)) return v;
    var out = [];
    for (var i = 0; i < v.length; i++) out.push(v[i]);
    return out;
}

function mergeProbedAgents(probedList, customList) {
    var out = [];
    var seen = {};
    var probed = _toList(probedList);
    for (var i = 0; i < probed.length; i++) {
        var p = probed[i];
        if (!p || !p.id) continue;
        if (p.id === "desktop") continue;
        // Dynamically display only tools actually installed or running on the target computer.
        if (!p.installed && !p.running) continue;
        if (seen[p.id]) continue;
        seen[p.id] = true;
        var item = Object.assign({}, p, {
            description: sanitizeAgentDescription(p.description),
            isCustom: false
        });
        out.push(item);
    }
    var custom = _toList(customList);
    for (var k = 0; k < custom.length; k++) {
        var c = custom[k];
        if (c && c.id && !seen[c.id]) {
            seen[c.id] = true;
            out.push(c);
        }
    }
    var defs = defaultAgents();
    for (var j = 0; j < defs.length; j++) {
        if (!seen[defs[j].id]) out.push(defs[j]);
    }
    return out;
}

function formatBytes(bytes) {
    var n = Number(bytes || 0);
    if (n < 1024) return n + " B";
    if (n < 1024 * 1024) return (n / 1024).toFixed(1) + " KB";
    return (n / (1024 * 1024)).toFixed(2) + " MB";
}

function estimateVideoBytes(seconds) {
    return Math.max(1, Number(seconds || 1)) * 2500 * 1024;
}

function bandwidthSavedPercent(usedBytes, elapsedSec) {
    var baseline = estimateVideoBytes(elapsedSec);
    var saved = Math.max(0, 1 - (Number(usedBytes || 0) / baseline)) * 100;
    return saved.toFixed(3) + "%";
}

function channelLabel(ch) {
    if (ch === "cli") return _tr("CLI 直连");
    if (ch === "gui") return _tr("GUI 窗口注入");
    return _tr("智能双通道");
}

function styleLabel(st) {
    return st === "antigravity" ? _tr("紧凑样式") : _tr("对话样式");
}

function streamProtocolLabel(proto) {
    if (proto === "claude_stream") return _tr("流式 JSON 协议");
    if (proto === "codex_stream") return _tr("结构化 JSON 协议");
    if (proto === "acp") return "ACP JSON-RPC";
    if (proto === "cli_stream") return _tr("CLI 文本流");
    return _tr("自动协商协议");
}

function mapCanvasToNorm(mx, my, itemW, itemH, paintedW, paintedH) {
    if (paintedW <= 0 || paintedH <= 0) return { inside: false, x: 0, y: 0 };
    var ox = (itemW - paintedW) / 2.0;
    var oy = (itemH - paintedH) / 2.0;
    if (mx < ox || mx > ox + paintedW || my < oy || my > oy + paintedH) {
        return { inside: false, x: 0, y: 0 };
    }
    return {
        inside: true,
        x: Math.max(0, Math.min(1, (mx - ox) / paintedW)),
        y: Math.max(0, Math.min(1, (my - oy) / paintedH))
    };
}

function formatEnvBadge(envId, distro) {
    var d = String(distro || "");
    if (d.length > 0) return "WSL: " + d;
    var eid = String(envId || "");
    if (eid.indexOf("wsl:") === 0) return "WSL: " + eid.slice(4);
    return _tr("本机");
}

function friendlyError(rawCode, rawMsg) {
    var code = String(rawCode || "");
    var msg = String(rawMsg || "");
    if (msg.indexOf(_tr("AI 工具仅允许操控")) >= 0 || msg.indexOf("不支持的远程操作") >= 0 || code === "UNSUPPORTED_ACTION") {
        return _tr("目标电脑上的 MIPO HUB 版本较旧，暂不支持此远程功能，请先在该电脑更新到最新版 MIPO HUB");
    }
    if (code === "DEVICE_OFFLINE" || msg.indexOf("offline") >= 0 || msg.indexOf("not connected") >= 0) {
        return _tr("目标电脑当前离线或未连接到中继服务，请确认目标电脑已打开并登录同一 MIPO 账号");
    }
    if (code === "DEVICE_TIMEOUT" || msg.indexOf("did not respond") >= 0 || msg.indexOf("timed out") >= 0) {
        return _tr("目标电脑响应超时（可能已休眠或网络断开），请检查目标电脑后重试");
    }
    return msg || _tr("远程连接失败");
}

function normalizeDevices(list, selfId, selfName) {
    var normalized = [];
    var sawSelf = false;
    // QJsonObject reaches QML as QVariantMap/QVariantList; the list is
    // indexable but does not necessarily satisfy Array.isArray().
    var src = list && typeof list === "object" && typeof list.length === "number" ? list : [];
    for (var i = 0; i < src.length; i++) {
        var item = Object.assign({}, src[i]);
        item.isSelf = item.deviceId === selfId;
        if (item.isSelf) sawSelf = true;
        normalized.push(item);
    }
    if (!sawSelf) {
        normalized.push({
            deviceId: selfId || "local",
            name: selfName || _tr("本机工作台（本地直连）"),
            online: false,
            isSelf: true
        });
    }
    return normalized;
}

function formatOutputFeed(res, activeTitle, remoteWindowTitle) {
    var chunks = [];
    if (res.windowTitle) chunks.push(_tr("窗口标题: ") + res.windowTitle);
    if (activeTitle) chunks.push(_tr("当前对话: ") + activeTitle);
    if (res.cliOutput) chunks.push(_tr("--- 最近 CLI 输出 ---\n") + res.cliOutput);
    if (res.recentEvents && res.recentEvents.length > 0) chunks.push(_tr("--- 同步事件流 ---\n") + res.recentEvents.join("\n"));
    return chunks.length > 0 ? chunks.join("\n\n") : _tr("// 已连接远程设备，暂无回传记录");
}
