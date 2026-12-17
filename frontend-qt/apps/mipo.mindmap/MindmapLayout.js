.pragma library

function _tr(s) { return typeof qsTr === "function" ? qsTr(s) : s; }
function themePalette(themeKey) {
    if (themeKey === "ocean") return {rootBg: "#1d4ed8", branch: ["#2563eb", "#0891b2", "#0284c7", "#4f46e5"], nodeBg: "#ffffff", line: "#60a5fa"};
    if (themeKey === "forest") return {rootBg: "#15803d", branch: ["#16a34a", "#0d9488", "#65a30d", "#059669"], nodeBg: "#ffffff", line: "#4ade80"};
    if (themeKey === "violet") return {rootBg: "#6d28d9", branch: ["#7c3aed", "#db2777", "#4f46e5", "#9333ea"], nodeBg: "#ffffff", line: "#a78bfa"};
    return {rootBg: "#b45309", branch: ["#d97706", "#2563eb", "#059669", "#dc2626"], nodeBg: "#ffffff", line: "#f59e0b"};
}

function sampleTreeData() {
    return {
        id: "root",
        text: _tr("MIPO HUB 架构蓝图"),
        tag: _tr("核心"),
        note: _tr("基于永久记忆 + 应用市场 + 技能市场的桌面自动化中枢"),
        collapsed: false,
        children: [
            {
                id: "n1", text: _tr("AI 永久记忆中心"), tag: _tr("进行中"), note: _tr("3D 星云与关系图谱检索"), collapsed: false,
                children: [
                    {id: "n1_1", text: _tr("3D 记忆星云"), tag: "", note: "", collapsed: false, children: []},
                    {id: "n1_2", text: _tr("关系网络图谱"), tag: "", note: "", collapsed: false, children: []},
                    {id: "n1_3", text: _tr("AES-GCM 端到端加密"), tag: _tr("已上线"), note: "", collapsed: false, children: []}
                ]
            },
            {
                id: "n2", text: _tr("自研应用市场"), tag: _tr("v2 规范"), note: _tr("支持第三方开发者提交与本地验证"), collapsed: false,
                children: [
                    {id: "n2_1", text: _tr("设计 (mipo.design)"), tag: "", note: "", collapsed: false, children: []},
                    {id: "n2_2", text: _tr("思维导图 (mipo.mindmap)"), tag: "", note: "", collapsed: false, children: []},
                    {id: "n2_3", text: _tr("图片编辑 (mipo.photo)"), tag: "", note: "", collapsed: false, children: []}
                ]
            },
            {
                id: "n3", text: _tr("开源 Top 10 技能市场"), tag: _tr("新功能"), note: _tr("支持多技能自由组装成复合工作流"), collapsed: false,
                children: [
                    {id: "n3_1", text: _tr("云端技能热度榜单"), tag: "", note: "", collapsed: false, children: []},
                    {id: "n3_2", text: _tr("一键保存 & SKILL.md 导出"), tag: "", note: "", collapsed: false, children: []}
                ]
            },
            {
                id: "n4", text: _tr("多端自动化发布"), tag: "v1.1", note: _tr("推送 main 分支自动多平台打包并支持内部更新"), collapsed: false,
                children: [
                    {id: "n4_1", text: "macOS / Windows / Linux", tag: "", note: "", collapsed: false, children: []},
                    {id: "n4_2", text: _tr("客户端内部热更新"), tag: "", note: "", collapsed: false, children: []}
                ]
            }
        ]
    };
}

function findNode(node, id, parent) {
    if (!node) return null;
    if (node.id === id) return {node: node, parent: parent};
    var kids = node.children || [];
    for (var i = 0; i < kids.length; i++) {
        var hit = findNode(kids[i], id, node);
        if (hit) return hit;
    }
    return null;
}

function measureTextW(txt, isRoot, depth) {
    var s = String(txt || "");
    var chars = 0;
    for (var i = 0; i < s.length; i++) chars += s.charCodeAt(i) > 255 ? 14.5 : 8.5;
    return Math.max(isRoot ? 150 : 96, Math.min(280, Math.round(chars + (depth === 1 ? 36 : 28))));
}

function subtreeLeavesH(node) {
    if (!node.children || node.children.length === 0 || node.collapsed) return 54;
    var sum = 0;
    for (var i = 0; i < node.children.length; i++) sum += subtreeLeavesH(node.children[i]);
    return Math.max(54, sum);
}

function subtreeLeavesW(node) {
    if (!node.children || node.children.length === 0 || node.collapsed) return measureTextW(node.text, false, 2) + 28;
    var sum = 0;
    for (var i = 0; i < node.children.length; i++) sum += subtreeLeavesW(node.children[i]);
    return Math.max(measureTextW(node.text, false, 1) + 28, sum);
}

function rebuildLayout(treeData, layoutMode, themeKey) {
    if (!treeData || !treeData.id) return null;
    var nodes = [];
    var edges = [];
    var pal = themePalette(themeKey);
    var rootW = measureTextW(treeData.text, true, 0);
    var rootH = 48;
    var canvasW = 1600;
    var canvasH = 1000;

    if (layoutMode === "org") {
        var totalW = Math.max(900, subtreeLeavesW(treeData) + 200);
        var cx = Math.round(totalW / 2);
        var cy = 90;
        nodes.push({id: treeData.id, text: treeData.text, note: treeData.note || "", tag: treeData.tag || "", collapsed: Boolean(treeData.collapsed), childCount: (treeData.children || []).length, depth: 0, color: pal.rootBg, x: cx - rootW / 2, y: cy, w: rootW, h: rootH});

        function layoutOrg(parentNode, px, py, pw, ph, depth, branchColor) {
            if (parentNode.collapsed || !parentNode.children || parentNode.children.length === 0) return;
            var kids = parentNode.children;
            var widths = [];
            var sumW = 0;
            for (var i = 0; i < kids.length; i++) {
                var w = subtreeLeavesW(kids[i]);
                widths.push(w);
                sumW += w;
            }
            var cursorX = px + pw / 2 - sumW / 2;
            var childY = py + ph + 72;
            for (var j = 0; j < kids.length; j++) {
                var kid = kids[j];
                var kw = measureTextW(kid.text, false, depth);
                var kh = 36;
                var kx = cursorX + widths[j] / 2 - kw / 2;
                var col = kid.color || (depth === 1 ? pal.branch[j % pal.branch.length] : branchColor);
                nodes.push({id: kid.id, text: kid.text, note: kid.note || "", tag: kid.tag || "", collapsed: Boolean(kid.collapsed), childCount: (kid.children || []).length, depth: depth, color: col, x: kx, y: childY, w: kw, h: kh});
                edges.push({fromX: px + pw / 2, fromY: py + ph, toX: kx + kw / 2, toY: childY, color: col, vertical: true});
                layoutOrg(kid, kx, childY, kw, kh, depth + 1, col);
                cursorX += widths[j];
            }
        }
        layoutOrg(treeData, cx - rootW / 2, cy, rootW, rootH, 1, pal.rootBg);
        canvasW = Math.max(1400, totalW);
        canvasH = 980;
    } else if (layoutMode === "timeline") {
        var kidsT = treeData.collapsed ? [] : (treeData.children || []);
        var startX = 110;
        var axisY = 460;
        nodes.push({id: treeData.id, text: treeData.text, note: treeData.note || "", tag: treeData.tag || "", collapsed: Boolean(treeData.collapsed), childCount: (treeData.children || []).length, depth: 0, color: pal.rootBg, x: startX, y: axisY - rootH / 2, w: rootW, h: rootH});
        var curX = startX + rootW + 76;
        for (var t = 0; t < kidsT.length; t++) {
            var item = kidsT[t];
            var iw = measureTextW(item.text, false, 1);
            var ih = 38;
            var up = (t % 2 === 0);
            var iy = up ? (axisY - 120) : (axisY + 84);
            var tcol = item.color || pal.branch[t % pal.branch.length];
            nodes.push({id: item.id, text: item.text, note: item.note || "", tag: item.tag || "", collapsed: Boolean(item.collapsed), childCount: (item.children || []).length, depth: 1, color: tcol, x: curX, y: iy, w: iw, h: ih});
            edges.push({fromX: startX + rootW, fromY: axisY, toX: curX + iw / 2, toY: up ? (iy + ih) : iy, color: tcol, timeline: true, axisY: axisY});
            var sub = item.collapsed ? [] : (item.children || []);
            for (var s = 0; s < sub.length; s++) {
                var sn = sub[s];
                var sw = measureTextW(sn.text, false, 2);
                var sh = 32;
                var sy = up ? (iy - 48 * (s + 1)) : (iy + ih + 18 + 44 * s);
                nodes.push({id: sn.id, text: sn.text, note: sn.note || "", tag: sn.tag || "", collapsed: Boolean(sn.collapsed), childCount: (sn.children || []).length, depth: 2, color: sn.color || tcol, x: curX + 12, y: sy, w: sw, h: sh});
                edges.push({fromX: curX + iw / 2, fromY: up ? iy : (iy + ih), toX: curX + 12 + sw / 2, toY: up ? (sy + sh) : sy, color: tcol, vertical: true});
            }
            curX += Math.max(iw + 60, 220);
        }
        canvasW = Math.max(1500, curX + 120);
        canvasH = 960;
    } else {
        var leftKids = [];
        var rightKids = [];
        var rootKids = treeData.collapsed ? [] : (treeData.children || []);
        if (layoutMode === "logic") {
            rightKids = rootKids;
        } else {
            for (var i = 0; i < rootKids.length; i++) {
                if (i % 2 === 0) rightKids.push(rootKids[i]);
                else leftKids.push(rootKids[i]);
            }
        }
        var leftH = 0;
        for (var li = 0; li < leftKids.length; li++) leftH += subtreeLeavesH(leftKids[li]);
        var rightH = 0;
        for (var ri = 0; ri < rightKids.length; ri++) rightH += subtreeLeavesH(rightKids[ri]);
        var totalH = Math.max(760, Math.max(leftH, rightH) + 180);
        var rx = layoutMode === "logic" ? 160 : 720;
        var ry = Math.round(totalH / 2 - rootH / 2);
        nodes.push({id: treeData.id, text: treeData.text, note: treeData.note || "", tag: treeData.tag || "", collapsed: Boolean(treeData.collapsed), childCount: (treeData.children || []).length, depth: 0, color: pal.rootBg, x: rx, y: ry, w: rootW, h: rootH});

        function layoutBranch(branchKids, dir, startFromX, startFromY, totalSpan, depth, inheritColor) {
            var curY = startFromY - totalSpan / 2;
            for (var k = 0; k < branchKids.length; k++) {
                var child = branchKids[k];
                var span = subtreeLeavesH(child);
                var cw = measureTextW(child.text, false, depth);
                var ch = depth === 1 ? 38 : 32;
                var midY = curY + span / 2;
                var nx = dir > 0 ? (startFromX + 66) : (startFromX - 66 - cw);
                var ny = midY - ch / 2;
                var ccol = child.color || (depth === 1 ? pal.branch[(k + (dir < 0 ? 2 : 0)) % pal.branch.length] : inheritColor);
                nodes.push({id: child.id, text: child.text, note: child.note || "", tag: child.tag || "", collapsed: Boolean(child.collapsed), childCount: (child.children || []).length, depth: depth, color: ccol, x: nx, y: ny, w: cw, h: ch});
                edges.push({fromX: startFromX, fromY: startFromY, toX: dir > 0 ? nx : (nx + cw), toY: midY, color: ccol});
                if (!child.collapsed && child.children && child.children.length > 0) {
                    var subSpan = 0;
                    for (var si = 0; si < child.children.length; si++) subSpan += subtreeLeavesH(child.children[si]);
                    layoutBranch(child.children, dir, dir > 0 ? (nx + cw) : nx, midY, subSpan, depth + 1, ccol);
                }
                curY += span;
            }
        }
        if (rightKids.length > 0) layoutBranch(rightKids, 1, rx + rootW, ry + rootH / 2, rightH, 1, pal.rootBg);
        if (leftKids.length > 0) layoutBranch(leftKids, -1, rx, ry + rootH / 2, leftH, 1, pal.rootBg);
        canvasW = layoutMode === "logic" ? 1500 : 1680;
        canvasH = totalH;
    }

    return { nodes: nodes, edges: edges, canvasW: canvasW, canvasH: canvasH };
}

function toMarkdown(treeData) {
    var lines = [];
    function walk(node, depth) {
        if (!node) return;
        var indent = "";
        for (var sp = 1; sp < depth; sp++) indent += "  ";
        var prefix = depth === 0 ? "# " : (indent + "- ");
        lines.push(prefix + node.text + (node.tag ? (" [" + node.tag + "]") : ""));
        if (node.note && String(node.note).trim().length > 0) {
            lines.push((depth === 0 ? "" : indent + "  ") + "> " + String(node.note).trim());
        }
        var kids = node.children || [];
        for (var i = 0; i < kids.length; i++) walk(kids[i], depth + 1);
    }
    walk(treeData, 0);
    return lines.join("\n");
}

function parseMarkdownToTree(mdText) {
    var rawLines = String(mdText || "").split(/\r?\n/);
    var seq = 1;
    var rootNode = { id: "root", text: _tr("导入思维导图"), tag: "", note: "", collapsed: false, children: [] };
    var stack = [{ indent: -1, node: rootNode }];
    var lastNode = rootNode;
    var sawRoot = false;

    for (var i = 0; i < rawLines.length; i++) {
        var line = rawLines[i];
        var trimmed = line.trim();
        if (!trimmed) continue;
        if (trimmed.indexOf("> ") === 0 && lastNode) {
            lastNode.note = (lastNode.note ? (lastNode.note + "\n") : "") + trimmed.slice(2).trim();
            continue;
        }
        var hMatch = line.match(/^(#{1,6})\s+(.+)$/);
        if (hMatch) {
            var level = hMatch[1].length;
            var txt = hMatch[2].trim();
            var tag = "";
            var tm = txt.match(/^(.*)\[([^\]]+)\]\s*$/);
            if (tm) { txt = tm[1].trim(); tag = tm[2].trim(); }
            if (level === 1 && !sawRoot) {
                rootNode.text = txt || _tr("思维导图"); rootNode.tag = tag; sawRoot = true; lastNode = rootNode;
                stack = [{ indent: 0, node: rootNode }];
                continue;
            }
            var nodeH = { id: "md_" + (seq++), text: txt, tag: tag, note: "", collapsed: false, children: [] };
            while (stack.length > 1 && stack[stack.length - 1].indent >= level) stack.pop();
            stack[stack.length - 1].node.children.push(nodeH);
            stack.push({ indent: level, node: nodeH });
            lastNode = nodeH;
            continue;
        }
        var bMatch = line.match(/^(\s*)[-*+]\s+(.+)$/);
        if (bMatch) {
            var ind = bMatch[1].length + 10;
            var btxt = bMatch[2].trim();
            var btag = "";
            var btm = btxt.match(/^(.*)\[([^\]]+)\]\s*$/);
            if (btm) { btxt = btm[1].trim(); btag = btm[2].trim(); }
            var nodeB = { id: "md_" + (seq++), text: btxt, tag: btag, note: "", collapsed: false, children: [] };
            while (stack.length > 1 && stack[stack.length - 1].indent >= ind) stack.pop();
            stack[stack.length - 1].node.children.push(nodeB);
            stack.push({ indent: ind, node: nodeB });
            lastNode = nodeB;
        }
    }
    return rootNode;
}

function paintCanvas(ctx, width, height, cCanvas, isDark, layoutNodes, layoutEdges, selectedNodeId) {
    ctx.reset();
    ctx.fillStyle = String(cCanvas);
    ctx.fillRect(0, 0, width, height);

    for (var e = 0; e < layoutEdges.length; e++) {
        var edge = layoutEdges[e];
        ctx.beginPath();
        ctx.strokeStyle = edge.color || "#d97706";
        ctx.lineWidth = 2.2;
        if (edge.timeline) {
            ctx.moveTo(edge.fromX, edge.axisY);
            ctx.lineTo(edge.toX, edge.axisY);
            ctx.moveTo(edge.toX, edge.axisY);
            ctx.lineTo(edge.toX, edge.toY);
        } else if (edge.vertical) {
            var midY = (edge.fromY + edge.toY) / 2;
            ctx.moveTo(edge.fromX, edge.fromY);
            ctx.bezierCurveTo(edge.fromX, midY, edge.toX, midY, edge.toX, edge.toY);
        } else {
            var midX = (edge.fromX + edge.toX) / 2;
            ctx.moveTo(edge.fromX, edge.fromY);
            ctx.bezierCurveTo(midX, edge.fromY, midX, edge.toY, edge.toX, edge.toY);
        }
        ctx.stroke();
    }

    for (var n = 0; n < layoutNodes.length; n++) {
        var node = layoutNodes[n];
        var isRootNode = node.depth === 0;
        var isSelected = node.id === selectedNodeId;
        var r = isRootNode ? 14 : 10;

        ctx.beginPath();
        ctx.moveTo(node.x + r, node.y);
        ctx.lineTo(node.x + node.w - r, node.y);
        ctx.quadraticCurveTo(node.x + node.w, node.y, node.x + node.w, node.y + r);
        ctx.lineTo(node.x + node.w, node.y + node.h - r);
        ctx.quadraticCurveTo(node.x + node.w, node.y + node.h, node.x + node.w - r, node.y + node.h);
        ctx.lineTo(node.x + r, node.y + node.h);
        ctx.quadraticCurveTo(node.x, node.y + node.h, node.x, node.y + node.h - r);
        ctx.lineTo(node.x, node.y + r);
        ctx.quadraticCurveTo(node.x, node.y, node.x + r, node.y);
        ctx.closePath();

        if (isRootNode || node.depth === 1) {
            ctx.fillStyle = node.color || "#d97706";
            ctx.fill();
        } else {
            ctx.fillStyle = isDark ? "#1f2937" : "#ffffff";
            ctx.fill();
            ctx.lineWidth = isSelected ? 2.5 : 1.5;
            ctx.strokeStyle = isSelected ? "#2563eb" : (node.color || "#94a3b8");
            ctx.stroke();
        }

        if (isSelected) {
            ctx.lineWidth = 3;
            ctx.strokeStyle = "#2563eb";
            ctx.stroke();
        }

        ctx.fillStyle = (isRootNode || node.depth === 1) ? "#ffffff" : (isDark ? "#f1f5f9" : "#0f172a");
        ctx.font = (isRootNode ? "700 15px " : (node.depth === 1 ? "600 13px " : "13px ")) + "sans-serif";
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.fillText(node.text, node.x + node.w / 2, node.y + node.h / 2);

        if (node.collapsed && node.childCount > 0) {
            ctx.beginPath();
            ctx.arc(node.x + node.w + 10, node.y + node.h / 2, 10, 0, Math.PI * 2);
            ctx.fillStyle = node.color || "#d97706";
            ctx.fill();
            ctx.fillStyle = "#ffffff";
            ctx.font = "bold 11px sans-serif";
            ctx.fillText(String(node.childCount), node.x + node.w + 10, node.y + node.h / 2);
        }
    }
}
