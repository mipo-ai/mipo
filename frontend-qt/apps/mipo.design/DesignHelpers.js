.pragma library

function _tr(s) { return typeof qsTr === "function" ? qsTr(s) : s; }
function defaultLayerCfg(kind, nextId) {
    var defaults = {
        rect: {name: _tr("矩形 ") + nextId, w: 180, h: 120, radius: 8, fill: "#e2e8f0", stroke: "#64748b", strokeWidth: 1.5, text: "", fontSize: 15, textColor: "#0f172a"},
        card: {name: _tr("圆角卡片 ") + nextId, w: 240, h: 160, radius: 16, fill: "#ffffff", stroke: "#cbd5e1", strokeWidth: 1.5, text: _tr("卡片标题\n描述内容"), fontSize: 15, textColor: "#1e293b"},
        ellipse: {name: _tr("椭圆 ") + nextId, w: 136, h: 136, radius: 68, fill: "#fef3c7", stroke: "#d97706", strokeWidth: 2, text: "", fontSize: 15, textColor: "#0f172a"},
        button: {name: _tr("按钮 ") + nextId, w: 156, h: 44, radius: 10, fill: "#d97706", stroke: "#b45309", strokeWidth: 1, text: _tr("确认操作"), fontSize: 14, textColor: "#ffffff"},
        text: {name: _tr("文本 ") + nextId, w: 220, h: 44, radius: 0, fill: "transparent", stroke: "transparent", strokeWidth: 0, text: _tr("双击右侧修改文本"), fontSize: 20, textColor: "#0f172a"},
        line: {name: _tr("分隔线 ") + nextId, w: 240, h: 16, radius: 0, fill: "transparent", stroke: "#94a3b8", strokeWidth: 2, text: "", fontSize: 14, textColor: "#0f172a"}
    };
    return defaults[kind] || defaults.rect;
}

function sampleTemplateLayers() {
    return [
        {id: "l1", type: "rect", name: _tr("顶部装饰背景"), x: 0, y: 0, w: 960, h: 180, radius: 0, fill: "#fffbeb", stroke: "#fde68a", strokeWidth: 1, opacity: 1.0, text: "", fontSize: 16, textColor: "#0f172a", visible: true, locked: false},
        {id: "l2", type: "ellipse", name: _tr("光晕点缀"), x: 740, y: -40, w: 220, h: 220, radius: 110, fill: "#fef3c7", stroke: "#f59e0b", strokeWidth: 0, opacity: 0.8, text: "", fontSize: 16, textColor: "#0f172a", visible: true, locked: false},
        {id: "l3", type: "text", name: _tr("主标题"), x: 56, y: 48, w: 520, h: 48, radius: 0, fill: "transparent", stroke: "transparent", strokeWidth: 0, opacity: 1.0, text: _tr("MIPO HUB · 产品设计方案"), fontSize: 28, textColor: "#0f172a", visible: true, locked: false},
        {id: "l4", type: "text", name: _tr("副标题说明"), x: 56, y: 102, w: 620, h: 32, radius: 0, fill: "transparent", stroke: "transparent", strokeWidth: 0, opacity: 1.0, text: _tr("点击任意组件编辑样式，或使用左侧工具绘制原型与界面草图"), fontSize: 15, textColor: "#64748b", visible: true, locked: false},
        {id: "l5", type: "card", name: _tr("特性卡片 A"), x: 56, y: 216, w: 268, h: 220, radius: 18, fill: "#f8fafc", stroke: "#cbd5e1", strokeWidth: 1.5, opacity: 1.0, text: _tr("统一记忆图谱\n跨端检索与协同"), fontSize: 16, textColor: "#1e293b", visible: true, locked: false},
        {id: "l6", type: "card", name: _tr("特性卡片 B"), x: 346, y: 216, w: 268, h: 220, radius: 18, fill: "#fff7ed", stroke: "#fdba74", strokeWidth: 1.5, opacity: 1.0, text: _tr("自研应用市场\n按规范扩展生态"), fontSize: 16, textColor: "#9a3412", visible: true, locked: false},
        {id: "l7", type: "card", name: _tr("特性卡片 C"), x: 636, y: 216, w: 268, h: 220, radius: 18, fill: "#f0fdf4", stroke: "#86efac", strokeWidth: 1.5, opacity: 1.0, text: _tr("开源技能组装\n一键写入 AI 记忆"), fontSize: 16, textColor: "#166534", visible: true, locked: false},
        {id: "l8", type: "button", name: _tr("主行动按钮"), x: 56, y: 478, w: 184, h: 48, radius: 12, fill: "#d97706", stroke: "#b45309", strokeWidth: 1, opacity: 1.0, text: _tr("立即开始创作"), fontSize: 15, textColor: "#ffffff", visible: true, locked: false}
    ];
}

function layerAtPoint(layers, px, py) {
    for (var i = layers.length - 1; i >= 0; i--) {
        var l = layers[i];
        if (!l.visible) continue;
        var hitH = l.type === "line" ? Math.max(16, l.h) : l.h;
        if (px >= l.x && px <= l.x + l.w && py >= l.y && py <= l.y + hitH) return l;
    }
    return null;
}

function buildSvgMarkup(artboardW, artboardH, artboardBg, layers) {
    function esc(str) {
        return String(str || "")
            .replace(/&/g, "&amp;")
            .replace(/</g, "&lt;")
            .replace(/>/g, "&gt;")
            .replace(/"/g, "&quot;");
    }
    var lines = [
        '<?xml version="1.0" encoding="UTF-8"?>',
        '<svg xmlns="http://www.w3.org/2000/svg" width="' + artboardW + '" height="' + artboardH + '" viewBox="0 0 ' + artboardW + ' ' + artboardH + '">',
        '  <rect width="100%" height="100%" fill="' + esc(artboardBg) + '"/>'
    ];
    for (var i = 0; i < layers.length; i++) {
        var l = layers[i];
        if (!l.visible) continue;
        var op = l.opacity !== undefined ? l.opacity : 1;
        if (l.type === "ellipse") {
            lines.push('  <ellipse cx="' + (l.x + l.w / 2) + '" cy="' + (l.y + l.h / 2) + '" rx="' + (l.w / 2) + '" ry="' + (l.h / 2) + '" fill="' + esc(l.fill) + '" stroke="' + esc(l.stroke) + '" stroke-width="' + l.strokeWidth + '" opacity="' + op + '"/>');
        } else if (l.type === "line") {
            var midY = l.y + l.h / 2;
            lines.push('  <line x1="' + l.x + '" y1="' + midY + '" x2="' + (l.x + l.w) + '" y2="' + midY + '" stroke="' + esc(l.stroke) + '" stroke-width="' + Math.max(1, l.strokeWidth) + '" opacity="' + op + '"/>');
        } else {
            if (l.fill !== "transparent" || l.strokeWidth > 0) {
                lines.push('  <rect x="' + l.x + '" y="' + l.y + '" width="' + l.w + '" height="' + l.h + '" rx="' + (l.radius || 0) + '" fill="' + esc(l.fill === "transparent" ? "none" : l.fill) + '" stroke="' + esc(l.stroke === "transparent" ? "none" : l.stroke) + '" stroke-width="' + l.strokeWidth + '" opacity="' + op + '"/>');
            }
            if (l.text && l.text.length > 0) {
                var tx = l.type === "button" ? (l.x + l.w / 2) : (l.type === "card" ? l.x + 18 : l.x + 2);
                var anchor = l.type === "button" ? "middle" : "start";
                var ty = l.type === "button" ? (l.y + l.h / 2 + l.fontSize * 0.35) : (l.y + l.fontSize + (l.type === "card" ? 16 : 6));
                lines.push('  <text x="' + tx + '" y="' + ty + '" text-anchor="' + anchor + '" font-family="sans-serif" font-size="' + l.fontSize + '" fill="' + esc(l.textColor || "#0f172a") + '" opacity="' + op + '">' + esc(l.text.split("\n")[0]) + '</text>');
            }
        }
    }
    lines.push('</svg>');
    return lines.join("\n");
}

function paintArtboard(ctx, width, height, artboardBg, layers) {
    ctx.reset();
    ctx.fillStyle = String(artboardBg);
    ctx.fillRect(0, 0, width, height);

    for (var i = 0; i < layers.length; i++) {
        var l = layers[i];
        if (!l.visible) continue;
        ctx.save();
        ctx.globalAlpha = l.opacity !== undefined ? l.opacity : 1.0;

        if (l.type === "ellipse") {
            ctx.beginPath();
            ctx.ellipse(l.x, l.y, l.w, l.h);
            if (l.fill && l.fill !== "transparent") { ctx.fillStyle = l.fill; ctx.fill(); }
            if (l.strokeWidth > 0 && l.stroke && l.stroke !== "transparent") { ctx.lineWidth = l.strokeWidth; ctx.strokeStyle = l.stroke; ctx.stroke(); }
        } else if (l.type === "line") {
            ctx.beginPath();
            ctx.moveTo(l.x, l.y + l.h / 2);
            ctx.lineTo(l.x + l.w, l.y + l.h / 2);
            ctx.lineWidth = Math.max(1, l.strokeWidth || 2);
            ctx.strokeStyle = l.stroke && l.stroke !== "transparent" ? l.stroke : "#64748b";
            ctx.stroke();
        } else {
            var r = Math.min(l.radius || 0, l.w / 2, l.h / 2);
            ctx.beginPath();
            ctx.moveTo(l.x + r, l.y);
            ctx.lineTo(l.x + l.w - r, l.y);
            ctx.quadraticCurveTo(l.x + l.w, l.y, l.x + l.w, l.y + r);
            ctx.lineTo(l.x + l.w, l.y + l.h - r);
            ctx.quadraticCurveTo(l.x + l.w, l.y + l.h, l.x + l.w - r, l.y + l.h);
            ctx.lineTo(l.x + r, l.y + l.h);
            ctx.quadraticCurveTo(l.x, l.y + l.h, l.x, l.y + l.h - r);
            ctx.lineTo(l.x, l.y + r);
            ctx.quadraticCurveTo(l.x, l.y, l.x + r, l.y);
            ctx.closePath();

            if (l.fill && l.fill !== "transparent") { ctx.fillStyle = l.fill; ctx.fill(); }
            if (l.strokeWidth > 0 && l.stroke && l.stroke !== "transparent") { ctx.lineWidth = l.strokeWidth; ctx.strokeStyle = l.stroke; ctx.stroke(); }
        }

        if (l.text && l.text.length > 0) {
            var fontPx = Math.max(10, Number(l.fontSize || 14));
            ctx.fillStyle = l.textColor || "#0f172a";
            ctx.font = (l.type === "button" || l.type === "text" ? "600 " : "") + fontPx + "px sans-serif";
            var lines = String(l.text).split("\n");
            if (l.type === "button") {
                ctx.textAlign = "center";
                ctx.textBaseline = "middle";
                ctx.fillText(lines[0], l.x + l.w / 2, l.y + l.h / 2);
            } else {
                ctx.textAlign = "left";
                ctx.textBaseline = "top";
                var padX = l.type === "card" ? 18 : 4;
                var padY = l.type === "card" ? 18 : 6;
                for (var row = 0; row < lines.length; row++) {
                    ctx.fillText(lines[row], l.x + padX, l.y + padY + row * (fontPx * 1.45));
                }
            }
        }
        ctx.restore();
    }
}
