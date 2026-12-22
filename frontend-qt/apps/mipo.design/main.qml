import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Dialogs 6.8
import "DesignHelpers.js" as DesignHelpers

Rectangle {
    id: root
    property var appManifest: ({})
    signal notifyRequested(string message)

    readonly property bool isDark: typeof themeManager !== "undefined" ? themeManager.dark : false
    readonly property color cCanvas: (typeof themeManager !== "undefined" && themeManager.colors) ? themeManager.colors.canvas : (isDark ? "#070B16" : "#F3F6FC")
    readonly property color cPanel: (typeof themeManager !== "undefined" && themeManager.colors) ? themeManager.colors.surface : (isDark ? "#0E1529" : "#FFFFFF")
    readonly property color cPanelAlt: (typeof themeManager !== "undefined" && themeManager.colors) ? themeManager.colors.surfaceRaised : (isDark ? "#131C35" : "#F7F9FE")
    readonly property color cBorder: (typeof themeManager !== "undefined" && themeManager.colors) ? themeManager.colors.border : (isDark ? "#202C4D" : "#DDE4F2")
    readonly property color cText: (typeof themeManager !== "undefined" && themeManager.colors) ? themeManager.colors.text : (isDark ? "#F3F6FE" : "#0F172A")
    readonly property color cMuted: (typeof themeManager !== "undefined" && themeManager.colors) ? themeManager.colors.muted : (isDark ? "#8A99BC" : "#61708F")
    readonly property color cAccent: (typeof themeManager !== "undefined" && themeManager.colors) ? themeManager.colors.accent : (isDark ? "#6382FF" : "#3D5AF1")
    readonly property color cAccentBg: (typeof themeManager !== "undefined" && themeManager.colors) ? themeManager.colors.accentSurface : (isDark ? "#141D3D" : "#EDF1FF")

    color: cCanvas

    component StudioButton: DesignButton {}
    component StudioCombo: DesignCombo {}

    property string activeTool: "select"
    property int artboardW: 960
    property int artboardH: 600
    property color artboardBg: "#ffffff"
    property real canvasZoom: 0.9
    property bool showGrid: true
    property bool snapGrid: true
    property int nextId: 100
    property string selectedId: ""
    property var layers: []
    property var undoStack: []
    property var redoStack: []
    property bool suppressHistory: false
    property string statusNote: qsTr("就绪 · 拖拽画布元素可移动或缩放，支持 JSON 工程与 PNG/SVG 导出")

    function cloneLayers(src) { return JSON.parse(JSON.stringify(src || [])); }

    function pushHistory() {
        if (suppressHistory) return;
        var nextUndo = undoStack.slice(-29);
        nextUndo.push({ artboardW: artboardW, artboardH: artboardH, artboardBg: String(artboardBg), layers: cloneLayers(layers) });
        undoStack = nextUndo;
        redoStack = [];
    }

    function undo() {
        if (undoStack.length === 0) return;
        var prev = undoStack[undoStack.length - 1];
        undoStack = undoStack.slice(0, undoStack.length - 1);
        redoStack = redoStack.concat([{ artboardW: artboardW, artboardH: artboardH, artboardBg: String(artboardBg), layers: cloneLayers(layers) }]);
        suppressHistory = true;
        artboardW = prev.artboardW; artboardH = prev.artboardH; artboardBg = prev.artboardBg;
        layers = cloneLayers(prev.layers);
        suppressHistory = false;
        syncSelection();
        artboardCanvas.requestPaint();
    }

    function redo() {
        if (redoStack.length === 0) return;
        var nxt = redoStack[redoStack.length - 1];
        redoStack = redoStack.slice(0, redoStack.length - 1);
        undoStack = undoStack.concat([{ artboardW: artboardW, artboardH: artboardH, artboardBg: String(artboardBg), layers: cloneLayers(layers) }]);
        suppressHistory = true;
        artboardW = nxt.artboardW; artboardH = nxt.artboardH; artboardBg = nxt.artboardBg;
        layers = cloneLayers(nxt.layers);
        suppressHistory = false;
        syncSelection();
        artboardCanvas.requestPaint();
    }

    function syncSelection() {
        if (!selectedId) return;
        for (var i = 0; i < layers.length; i++) if (layers[i].id === selectedId) return;
        selectedId = layers.length > 0 ? layers[layers.length - 1].id : "";
    }

    function selectedIndex() {
        for (var i = 0; i < layers.length; i++) if (layers[i].id === selectedId) return i;
        return -1;
    }

    function selectedLayer() {
        var idx = selectedIndex();
        return idx >= 0 ? layers[idx] : null;
    }

    function updateSelected(patch, recordUndo) {
        var idx = selectedIndex();
        if (idx < 0) return;
        if (recordUndo !== false) pushHistory();
        var copy = cloneLayers(layers);
        var item = copy[idx];
        var keys = Object.keys(patch);
        for (var k = 0; k < keys.length; k++) item[keys[k]] = patch[keys[k]];
        layers = copy;
        artboardCanvas.requestPaint();
    }

    function setArtboardBackground(col) {
        pushHistory();
        artboardBg = col;
        artboardCanvas.requestPaint();
    }

    function loadTemplate() {
        pushHistory();
        artboardW = 960; artboardH = 600; artboardBg = "#ffffff"; nextId = 20;
        layers = DesignHelpers.sampleTemplateLayers();
        selectedId = "l8";
        artboardCanvas.requestPaint();
        statusNote = qsTr("已加载示例产品原型画板");
    }

    function addLayer(kind, atX, atY) {
        pushHistory();
        nextId += 1;
        var id = "layer_" + nextId;
        var x = atX !== undefined ? atX : Math.round(artboardW / 2 - 90 + (nextId % 5) * 16);
        var y = atY !== undefined ? atY : Math.round(artboardH / 2 - 50 + (nextId % 5) * 14);
        if (snapGrid) { x = Math.round(x / 8) * 8; y = Math.round(y / 8) * 8; }
        var cfg = DesignHelpers.defaultLayerCfg(kind, nextId);
        var item = {
            id: id, type: kind, name: cfg.name,
            x: Math.max(0, Math.min(artboardW - 40, x)), y: Math.max(0, Math.min(artboardH - 20, y)),
            w: cfg.w, h: cfg.h, radius: cfg.radius,
            fill: cfg.fill, stroke: cfg.stroke, strokeWidth: cfg.strokeWidth,
            opacity: 1.0, text: cfg.text, fontSize: cfg.fontSize, textColor: cfg.textColor,
            visible: true, locked: false
        };
        layers = layers.concat([item]);
        selectedId = id;
        activeTool = "select";
        artboardCanvas.requestPaint();
        statusNote = qsTr("已添加图层：") + cfg.name;
    }

    function duplicateSelected() {
        var cur = selectedLayer();
        if (!cur) return;
        pushHistory();
        nextId += 1;
        var clone = JSON.parse(JSON.stringify(cur));
        clone.id = "layer_" + nextId;
        clone.name = cur.name + qsTr(" 副本");
        clone.x = cur.x + 24; clone.y = cur.y + 24;
        layers = layers.concat([clone]);
        selectedId = clone.id;
        artboardCanvas.requestPaint();
    }

    function deleteSelected() {
        var idx = selectedIndex();
        if (idx < 0) return;
        pushHistory();
        var copy = cloneLayers(layers);
        copy.splice(idx, 1);
        layers = copy;
        syncSelection();
        artboardCanvas.requestPaint();
    }

    function moveLayerOrder(delta) {
        var idx = selectedIndex();
        var target = idx + delta;
        if (idx < 0 || target < 0 || target >= layers.length) return;
        pushHistory();
        var copy = cloneLayers(layers);
        var moved = copy.splice(idx, 1)[0];
        copy.splice(target, 0, moved);
        layers = copy;
        artboardCanvas.requestPaint();
    }

    function alignSelected(mode) {
        var cur = selectedLayer();
        if (!cur || cur.locked) return;
        if (mode === "left") updateSelected({ x: 0 });
        else if (mode === "centerH") updateSelected({ x: Math.round((artboardW - cur.w) / 2) });
        else if (mode === "right") updateSelected({ x: Math.max(0, artboardW - cur.w) });
        else if (mode === "top") updateSelected({ y: 0 });
        else if (mode === "centerV") updateSelected({ y: Math.round((artboardH - cur.h) / 2) });
        else if (mode === "bottom") updateSelected({ y: Math.max(0, artboardH - cur.h) });
    }

    function nudgeSelected(dx, dy) {
        var cur = selectedLayer();
        if (!cur || cur.locked) return;
        updateSelected({ x: cur.x + dx, y: cur.y + dy });
    }

    function layerAtPoint(px, py) { return DesignHelpers.layerAtPoint(layers, px, py); }
    function buildSvgMarkup() { return DesignHelpers.buildSvgMarkup(artboardW, artboardH, artboardBg, layers); }

    Component.onCompleted: {
        loadTemplate();
        if (typeof appRegistry !== "undefined" && appRegistry && typeof appRegistry.registerQmlActionApp === "function") {
            appRegistry.registerQmlActionApp("mipo.design");
        }
    }
    Component.onDestruction: {
        if (typeof appRegistry !== "undefined" && appRegistry && typeof appRegistry.unregisterQmlActionApp === "function") {
            appRegistry.unregisterQmlActionApp("mipo.design");
        }
    }

    Connections {
        target: typeof appRegistry !== "undefined" ? appRegistry : null
        function onQmlAppActionRequested(requestId, appId, action, argumentsMap) {
            if (appId !== "mipo.design") return;
            var args = argumentsMap || ({});
            try {
                if (action === "design.get_canvas_state") {
                    appRegistry.replyQmlAppAction(requestId, true, {
                        ok: true,
                        artboardW: root.artboardW,
                        artboardH: root.artboardH,
                        artboardBg: String(root.artboardBg),
                        showGrid: root.showGrid,
                        snapGrid: root.snapGrid,
                        selectedId: root.selectedId,
                        layerCount: root.layers.length,
                        layers: root.cloneLayers(root.layers)
                    }, "");
                } else if (action === "design.create_artboard") {
                    root.pushHistory();
                    var preset = String(args.preset || "").toLowerCase();
                    if (preset === "mobile") { root.artboardW = 390; root.artboardH = 844; }
                    else if (preset === "tablet") { root.artboardW = 834; root.artboardH = 1194; }
                    else if (preset === "desktop") { root.artboardW = 1440; root.artboardH = 900; }
                    else if (preset === "slide") { root.artboardW = 1280; root.artboardH = 720; }
                    if (args.width !== undefined) root.artboardW = Math.max(120, Math.min(4096, Number(args.width)));
                    if (args.height !== undefined) root.artboardH = Math.max(120, Math.min(4096, Number(args.height)));
                    if (args.background || args.artboardBg) root.artboardBg = String(args.background || args.artboardBg);
                    if (args.clear === true) { root.layers = []; root.selectedId = ""; }
                    artboardCanvas.requestPaint();
                    appRegistry.replyQmlAppAction(requestId, true, {
                        ok: true, artboardW: root.artboardW, artboardH: root.artboardH, artboardBg: String(root.artboardBg), layerCount: root.layers.length
                    }, "");
                } else if (action === "design.add_layer") {
                    var kind = String(args.type || args.kind || "rect");
                    root.addLayer(kind, args.x !== undefined ? Number(args.x) : undefined, args.y !== undefined ? Number(args.y) : undefined);
                    var patch = {};
                    ["name", "w", "h", "radius", "fill", "stroke", "strokeWidth", "opacity", "text", "fontSize", "textColor"].forEach(function(k) {
                        if (args[k] !== undefined) patch[k] = args[k];
                    });
                    if (args.width !== undefined && patch.w === undefined) patch.w = Number(args.width);
                    if (args.height !== undefined && patch.h === undefined) patch.h = Number(args.height);
                    if (Object.keys(patch).length > 0) root.updateSelected(patch, false);
                    appRegistry.replyQmlAppAction(requestId, true, { ok: true, layer: root.selectedLayer(), layerCount: root.layers.length }, "");
                } else if (action === "design.update_layer") {
                    if (args.id || args.layerId) root.selectedId = String(args.id || args.layerId);
                    var cur = root.selectedLayer();
                    if (!cur) { appRegistry.replyQmlAppAction(requestId, false, ({}), "Layer not found"); return; }
                    var upd = {};
                    ["name", "x", "y", "w", "h", "radius", "fill", "stroke", "strokeWidth", "opacity", "text", "fontSize", "textColor", "visible", "locked"].forEach(function(k) {
                        if (args[k] !== undefined) upd[k] = args[k];
                    });
                    if (args.width !== undefined && upd.w === undefined) upd.w = Number(args.width);
                    if (args.height !== undefined && upd.h === undefined) upd.h = Number(args.height);
                    root.updateSelected(upd, true);
                    appRegistry.replyQmlAppAction(requestId, true, { ok: true, layer: root.selectedLayer() }, "");
                } else if (action === "design.export_asset") {
                    var fmt = String(args.format || "svg").toLowerCase();
                    var outPath = String(args.path || "").trim();
                    if (fmt === "json") {
                        var jsonPayload = JSON.stringify({ format: "mipo.design.v1", artboardW: root.artboardW, artboardH: root.artboardH, artboardBg: String(root.artboardBg), layers: root.layers }, null, 2);
                        if (outPath) {
                            var wr = appRegistry.writeTextFile(outPath, jsonPayload);
                            appRegistry.replyQmlAppAction(requestId, wr.ok === true, { ok: wr.ok === true, format: "json", path: wr.path || outPath }, wr.ok ? "" : String(wr.message || "Export failed"));
                        } else {
                            appRegistry.replyQmlAppAction(requestId, true, { ok: true, format: "json", content: jsonPayload }, "");
                        }
                    } else if (fmt === "png") {
                        if (!outPath) { appRegistry.replyQmlAppAction(requestId, false, ({}), "PNG export requires path"); return; }
                        var savedPng = artboardCanvas.save(outPath);
                        appRegistry.replyQmlAppAction(requestId, savedPng, { ok: savedPng, format: "png", path: outPath }, savedPng ? "" : "PNG save failed");
                    } else {
                        var svg = root.buildSvgMarkup();
                        if (outPath) {
                            var sw = appRegistry.writeTextFile(outPath, svg);
                            appRegistry.replyQmlAppAction(requestId, sw.ok === true, { ok: sw.ok === true, format: "svg", path: sw.path || outPath }, sw.ok ? "" : String(sw.message || "Export failed"));
                        } else {
                            appRegistry.replyQmlAppAction(requestId, true, { ok: true, format: "svg", content: svg }, "");
                        }
                    }
                } else {
                    appRegistry.replyQmlAppAction(requestId, false, ({}), "Unknown design action: " + action);
                }
            } catch (err) {
                appRegistry.replyQmlAppAction(requestId, false, ({}), String(err && err.message ? err.message : err));
            }
        }
    }

    Shortcut { sequence: "Ctrl+Z"; onActivated: root.undo() }
    Shortcut { sequence: "Ctrl+Shift+Z"; onActivated: root.redo() }
    Shortcut { sequence: "Ctrl+Y"; onActivated: root.redo() }
    Shortcut { sequence: "Ctrl+D"; onActivated: root.duplicateSelected() }
    Shortcut { sequence: "Ctrl+S"; onActivated: saveJsonDialog.open() }
    Shortcut { sequence: "Delete"; enabled: root.selectedId.length > 0; onActivated: root.deleteSelected() }

    FileDialog {
        id: openJsonDialog
        title: qsTr("打开 MIPO 设计工程 (.json)")
        nameFilters: [qsTr("MIPO 设计工程 (*.json)"), qsTr("所有文件 (*)")]
        onAccepted: {
            if (typeof appRegistry === "undefined") return;
            var res = appRegistry.readTextFile(selectedFile.toString());
            if (!res.ok) { root.statusNote = res.message || qsTr("打开失败"); root.notifyRequested(root.statusNote); return; }
            try {
                var parsed = JSON.parse(res.content);
                if (!parsed || !parsed.layers) throw new Error(qsTr("工程格式无效"));
                root.pushHistory();
                root.artboardW = Number(parsed.artboardW || 960);
                root.artboardH = Number(parsed.artboardH || 600);
                root.artboardBg = parsed.artboardBg || "#ffffff";
                root.layers = parsed.layers;
                root.selectedId = parsed.layers.length > 0 ? parsed.layers[0].id : "";
                artboardCanvas.requestPaint();
                root.statusNote = qsTr("已打开工程：") + res.path;
                root.notifyRequested(qsTr("已加载设计工程"));
            } catch (e) {
                root.statusNote = qsTr("工程文件解析失败：") + e.message;
                root.notifyRequested(root.statusNote);
            }
        }
    }

    FileDialog {
        id: saveJsonDialog
        title: qsTr("保存 MIPO 设计工程")
        fileMode: FileDialog.SaveFile
        defaultSuffix: "json"
        nameFilters: [qsTr("MIPO 设计工程 (*.json)")]
        onAccepted: {
            if (typeof appRegistry === "undefined") return;
            var payload = JSON.stringify({
                format: "mipo.design.v1", artboardW: root.artboardW, artboardH: root.artboardH,
                artboardBg: String(root.artboardBg), layers: root.layers
            }, null, 2);
            var res = appRegistry.writeTextFile(selectedFile.toString(), payload);
            root.statusNote = res.ok ? qsTr("已保存工程：") + res.path : (res.message || qsTr("保存失败"));
            root.notifyRequested(root.statusNote);
        }
    }

    FileDialog {
        id: exportSvgDialog
        title: qsTr("导出矢量 SVG")
        fileMode: FileDialog.SaveFile
        defaultSuffix: "svg"
        nameFilters: [qsTr("SVG 矢量图 (*.svg)")]
        onAccepted: {
            if (typeof appRegistry === "undefined") return;
            var res = appRegistry.writeTextFile(selectedFile.toString(), root.buildSvgMarkup());
            root.statusNote = res.ok ? qsTr("已导出 SVG：") + res.path : (res.message || qsTr("导出失败"));
            root.notifyRequested(root.statusNote);
        }
    }

    FileDialog {
        id: exportPngDialog
        title: qsTr("导出画板 PNG 图片")
        fileMode: FileDialog.SaveFile
        defaultSuffix: "png"
        nameFilters: [qsTr("PNG 图片 (*.png)")]
        onAccepted: {
            if (typeof appRegistry === "undefined") return;
            var localPath = appRegistry.urlToLocalPath(selectedFile.toString());
            if (!localPath) return;
            var saved = artboardCanvas.save(localPath);
            root.statusNote = saved ? (qsTr("已导出 PNG：") + localPath) : qsTr("PNG 导出失败");
            root.notifyRequested(root.statusNote);
        }
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        // Top Toolbar
        Rectangle {
            Layout.fillWidth: true; Layout.preferredHeight: 50; color: root.cPanel
            Rectangle { anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom; height: 1; color: root.cBorder }

            Flickable {
                anchors.fill: parent; anchors.leftMargin: 12; anchors.rightMargin: 12
                clip: true; contentWidth: designToolbarRow.implicitWidth; contentHeight: height
                flickableDirection: Flickable.HorizontalFlick; boundsBehavior: Flickable.StopAtBounds

                RowLayout {
                    id: designToolbarRow
                    width: Math.max(parent.width, implicitWidth); height: parent.height; spacing: 6

                    Repeater {
                        model: [
                            {id: "select", label: qsTr("选择")}, {id: "rect", label: qsTr("矩形")},
                            {id: "card", label: qsTr("卡片")}, {id: "ellipse", label: qsTr("椭圆")},
                            {id: "button", label: qsTr("按钮")}, {id: "text", label: qsTr("文本")}, {id: "line", label: qsTr("线条")}
                        ]
                        delegate: StudioButton {
                            required property var modelData
                            text: modelData.label; implicitHeight: 32
                            highlighted: root.activeTool === modelData.id
                            onClicked: {
                                root.activeTool = modelData.id;
                                if (modelData.id !== "select") root.addLayer(modelData.id);
                            }
                        }
                    }

                    Rectangle { Layout.preferredWidth: 1; Layout.preferredHeight: 22; color: root.cBorder }

                    StudioCombo {
                        id: artboardPresetCombo
                        implicitWidth: 148; implicitHeight: 32
                        model: [qsTr("桌面画板 960×600"), qsTr("宽屏画板 1280×720"), qsTr("卡片画板 800×600"), qsTr("移动端 390×844")]
                        currentIndex: (root.artboardW === 1280 && root.artboardH === 720) ? 1 : ((root.artboardW === 800) ? 2 : ((root.artboardW === 390) ? 3 : 0))
                        onActivated: function(idx) {
                            root.pushHistory();
                            if (idx === 0) { root.artboardW = 960; root.artboardH = 600; }
                            else if (idx === 1) { root.artboardW = 1280; root.artboardH = 720; }
                            else if (idx === 2) { root.artboardW = 800; root.artboardH = 600; }
                            else { root.artboardW = 390; root.artboardH = 844; }
                            artboardCanvas.requestPaint();
                        }
                    }

                    StudioButton { text: qsTr("网格"); checkable: true; checked: root.showGrid; implicitHeight: 32; onToggled: { root.showGrid = checked; } }
                    StudioButton { text: qsTr("吸附"); checkable: true; checked: root.snapGrid; implicitHeight: 32; onToggled: { root.snapGrid = checked; } }
                    StudioButton { text: qsTr("撤销"); enabled: root.undoStack.length > 0; implicitHeight: 32; onClicked: root.undo() }
                    StudioButton { text: qsTr("重做"); enabled: root.redoStack.length > 0; implicitHeight: 32; onClicked: root.redo() }

                    Item { Layout.fillWidth: true }

                    StudioButton { text: qsTr("示例"); implicitHeight: 32; onClicked: root.loadTemplate() }
                    StudioButton { text: qsTr("打开"); implicitHeight: 32; onClicked: openJsonDialog.open() }
                    StudioButton { text: qsTr("保存"); implicitHeight: 32; onClicked: saveJsonDialog.open() }
                    StudioButton { text: qsTr("导出 SVG"); implicitHeight: 32; onClicked: exportSvgDialog.open() }
                    StudioButton { text: qsTr("导出 PNG"); variant: "primary"; implicitHeight: 32; onClicked: exportPngDialog.open() }
                }
            }
        }

        // Main 3-Pane Studio
        RowLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 0

            DesignLayersPanel {
                Layout.preferredWidth: 220
                Layout.fillHeight: true
                studio: root
            }

            // Center: Artboard Viewport
            Rectangle {
                Layout.fillWidth: true
                Layout.fillHeight: true
                color: root.cCanvas
                clip: true

                ScrollView {
                    id: canvasScroll
                    anchors.fill: parent
                    clip: true

                    Item {
                        width: Math.max(canvasScroll.availableWidth, root.artboardW * root.canvasZoom + 120)
                        height: Math.max(canvasScroll.availableHeight, root.artboardH * root.canvasZoom + 120)

                        Rectangle {
                            id: artboardFrame
                            width: root.artboardW; height: root.artboardH; anchors.centerIn: parent
                            scale: root.canvasZoom; color: root.artboardBg
                            border.color: root.cBorder; border.width: 1

                            Canvas {
                                id: artboardCanvas
                                anchors.fill: parent
                                onPaint: DesignHelpers.paintArtboard(getContext("2d"), width, height, root.artboardBg, root.layers)
                            }

                            Canvas {
                                id: gridCanvas
                                anchors.fill: parent
                                visible: root.showGrid
                                onVisibleChanged: if (visible) requestPaint()
                                Connections {
                                    target: root
                                    function onArtboardWChanged() { gridCanvas.requestPaint() }
                                    function onArtboardHChanged() { gridCanvas.requestPaint() }
                                }
                                onPaint: {
                                    var ctx = getContext("2d");
                                    ctx.reset();
                                    ctx.strokeStyle = "rgba(148, 163, 184, 0.18)";
                                    ctx.lineWidth = 1;
                                    for (var gx = 24; gx < width; gx += 24) {
                                        ctx.beginPath(); ctx.moveTo(gx, 0); ctx.lineTo(gx, height); ctx.stroke();
                                    }
                                    for (var gy = 24; gy < height; gy += 24) {
                                        ctx.beginPath(); ctx.moveTo(0, gy); ctx.lineTo(width, gy); ctx.stroke();
                                    }
                                }
                            }

                            MouseArea {
                                id: canvasMouse
                                anchors.fill: parent
                                property bool dragging: false
                                property bool resizing: false
                                property real startX: 0; property real startY: 0
                                property real origX: 0; property real origY: 0
                                property real origW: 0; property real origH: 0

                                onPressed: function(mouse) {
                                    var cur = root.selectedLayer();
                                    if (cur && !cur.locked &&
                                        mouse.x >= cur.x + cur.w - 14 && mouse.x <= cur.x + cur.w + 8 &&
                                        mouse.y >= cur.y + cur.h - 14 && mouse.y <= cur.y + cur.h + 8) {
                                        root.pushHistory();
                                        resizing = true; dragging = false;
                                        startX = mouse.x; startY = mouse.y; origW = cur.w; origH = cur.h;
                                        return;
                                    }
                                    var hit = root.layerAtPoint(mouse.x, mouse.y);
                                    if (hit) {
                                        root.selectedId = hit.id;
                                        if (!hit.locked) {
                                            root.pushHistory();
                                            dragging = true; resizing = false;
                                            startX = mouse.x; startY = mouse.y; origX = hit.x; origY = hit.y;
                                        }
                                    } else {
                                        root.selectedId = ""; dragging = false; resizing = false;
                                    }
                                }

                                onPositionChanged: function(mouse) {
                                    if (dragging) {
                                        var nx = origX + (mouse.x - startX);
                                        var ny = origY + (mouse.y - startY);
                                        if (root.snapGrid) { nx = Math.round(nx / 8) * 8; ny = Math.round(ny / 8) * 8; }
                                        root.updateSelected({x: Math.round(nx), y: Math.round(ny)}, false);
                                    } else if (resizing) {
                                        var nw = Math.max(20, origW + (mouse.x - startX));
                                        var nh = Math.max(12, origH + (mouse.y - startY));
                                        if (root.snapGrid) {
                                            nw = Math.max(16, Math.round(nw / 8) * 8);
                                            nh = Math.max(12, Math.round(nh / 8) * 8);
                                        }
                                        root.updateSelected({w: Math.round(nw), h: Math.round(nh)}, false);
                                    }
                                }

                                onReleased: { dragging = false; resizing = false; }
                            }

                            Rectangle {
                                id: selectionBox
                                readonly property var cur: root.selectedLayer()
                                visible: cur !== null && cur.visible
                                x: cur ? cur.x : 0; y: cur ? cur.y : 0
                                width: cur ? cur.w : 0; height: cur ? Math.max(16, cur.h) : 0
                                color: "transparent"; border.color: "#2563eb"; border.width: 1.5

                                Rectangle {
                                    width: 10; height: 10; radius: 2
                                    color: "#ffffff"; border.color: "#2563eb"; border.width: 2
                                    anchors.right: parent.right; anchors.bottom: parent.bottom
                                    anchors.rightMargin: -5; anchors.bottomMargin: -5
                                }
                            }
                        }
                    }
                }

                Rectangle {
                    anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom
                    height: 32; color: root.cPanel
                    Rectangle { anchors.left: parent.left; anchors.right: parent.right; anchors.top: parent.top; height: 1; color: root.cBorder }
                    RowLayout {
                        anchors.fill: parent; anchors.leftMargin: 12; anchors.rightMargin: 12
                        Label { text: root.statusNote; color: root.cMuted; font.pixelSize: 11; elide: Text.ElideRight; Layout.fillWidth: true }
                        StudioButton { text: "−"; implicitWidth: 28; implicitHeight: 24; leftPadding: 0; rightPadding: 0; onClicked: root.canvasZoom = Math.max(0.35, Number((root.canvasZoom - 0.1).toFixed(2))) }
                        Label { text: Math.round(root.canvasZoom * 100) + "%"; color: root.cText; font.pixelSize: 11; horizontalAlignment: Text.AlignHCenter; Layout.preferredWidth: 44 }
                        StudioButton { text: "+"; implicitWidth: 28; implicitHeight: 24; leftPadding: 0; rightPadding: 0; onClicked: root.canvasZoom = Math.min(2.0, Number((root.canvasZoom + 0.1).toFixed(2))) }
                        StudioButton { text: "100%"; implicitHeight: 24; leftPadding: 8; rightPadding: 8; onClicked: root.canvasZoom = 1.0 }
                    }
                }
            }

            DesignInspectorPanel {
                Layout.preferredWidth: 272
                Layout.fillHeight: true
                studio: root
            }
        }
    }
}
