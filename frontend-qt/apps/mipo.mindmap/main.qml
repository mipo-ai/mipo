import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Dialogs 6.8
import "MindmapLayout.js" as MindmapLayout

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

    property string layoutMode: "mindmap" // mindmap | logic | org | timeline
    property string themeKey: "amber"     // amber | ocean | forest | violet
    property real zoom: 1.0
    property int nextNodeNum: 50
    property string selectedNodeId: "root"
    property var treeData: ({})
    property var layoutNodes: []
    property var layoutEdges: []
    property int canvasW: 1600
    property int canvasH: 1000
    property var undoStack: []
    property var redoStack: []
    property bool inlineEditing: false
    property string statusNote: qsTr("提示：Tab 添加子节点，Enter 添加同级节点，双击节点原地编辑文字")

    function cloneObj(o) { return JSON.parse(JSON.stringify(o)); }

    function pushHistory() {
        var nextUndo = undoStack.slice(-29);
        nextUndo.push(cloneObj(treeData));
        undoStack = nextUndo;
        redoStack = [];
    }

    function undo() {
        if (undoStack.length === 0) return;
        redoStack = redoStack.concat([cloneObj(treeData)]);
        treeData = undoStack[undoStack.length - 1];
        undoStack = undoStack.slice(0, undoStack.length - 1);
        rebuildLayout();
    }

    function redo() {
        if (redoStack.length === 0) return;
        undoStack = undoStack.concat([cloneObj(treeData)]);
        treeData = redoStack[redoStack.length - 1];
        redoStack = redoStack.slice(0, redoStack.length - 1);
        rebuildLayout();
    }

    function selectedEntry() { return MindmapLayout.findNode(treeData, selectedNodeId, null); }

    function rebuildLayout() {
        var res = MindmapLayout.rebuildLayout(treeData, layoutMode, themeKey);
        if (!res) return;
        canvasW = res.canvasW;
        canvasH = res.canvasH;
        layoutNodes = res.nodes;
        layoutEdges = res.edges;
        mindCanvas.requestPaint();
    }

    function loadSampleTree() {
        treeData = MindmapLayout.sampleTreeData();
        selectedNodeId = "root";
        undoStack = [];
        redoStack = [];
        rebuildLayout();
    }

    function addChildNode() {
        var hit = selectedEntry();
        if (!hit) return;
        pushHistory();
        nextNodeNum += 1;
        var nid = "node_" + nextNodeNum;
        if (!hit.node.children) hit.node.children = [];
        hit.node.collapsed = false;
        hit.node.children.push({id: nid, text: qsTr("新分支 ") + nextNodeNum, tag: "", note: "", collapsed: false, children: []});
        selectedNodeId = nid;
        rebuildLayout();
    }

    function addSiblingNode() {
        var hit = selectedEntry();
        if (!hit || !hit.parent) { addChildNode(); return; }
        pushHistory();
        nextNodeNum += 1;
        var nid = "node_" + nextNodeNum;
        var kids = hit.parent.children || [];
        var idx = kids.indexOf(hit.node);
        kids.splice(idx + 1, 0, {id: nid, text: qsTr("同级主题 ") + nextNodeNum, tag: "", note: "", collapsed: false, children: []});
        selectedNodeId = nid;
        rebuildLayout();
    }

    function removeSelectedNode() {
        var hit = selectedEntry();
        if (!hit || !hit.parent) return;
        pushHistory();
        var kids = hit.parent.children || [];
        var idx = kids.indexOf(hit.node);
        if (idx >= 0) kids.splice(idx, 1);
        selectedNodeId = hit.parent.id;
        rebuildLayout();
    }

    function toggleCollapseSelected() {
        var hit = selectedEntry();
        if (!hit || !hit.node.children || hit.node.children.length === 0) return;
        pushHistory();
        hit.node.collapsed = !hit.node.collapsed;
        rebuildLayout();
    }

    function updateSelectedNodeField(field, val, recordUndo) {
        var hit = selectedEntry();
        if (!hit) return;
        if (recordUndo !== false) pushHistory();
        hit.node[field] = val;
        rebuildLayout();
    }

    function moveSelectedSibling(delta) {
        var hit = selectedEntry();
        if (!hit || !hit.parent || !hit.parent.children) return;
        var idx = hit.parent.children.indexOf(hit.node);
        var target = idx + delta;
        if (idx < 0 || target < 0 || target >= hit.parent.children.length) return;
        pushHistory();
        var tmp = hit.parent.children[idx];
        hit.parent.children[idx] = hit.parent.children[target];
        hit.parent.children[target] = tmp;
        rebuildLayout();
    }

    function toMarkdown() { return MindmapLayout.toMarkdown(treeData); }

    Component.onCompleted: {
        loadSampleTree();
        if (typeof appRegistry !== "undefined" && appRegistry && typeof appRegistry.registerQmlActionApp === "function") {
            appRegistry.registerQmlActionApp("mipo.mindmap");
        }
    }
    Component.onDestruction: {
        if (typeof appRegistry !== "undefined" && appRegistry && typeof appRegistry.unregisterQmlActionApp === "function") {
            appRegistry.unregisterQmlActionApp("mipo.mindmap");
        }
    }

    Connections {
        target: typeof appRegistry !== "undefined" ? appRegistry : null
        function onQmlAppActionRequested(requestId, appId, action, argumentsMap) {
            if (appId !== "mipo.mindmap") return;
            var args = argumentsMap || ({});
            try {
                if (action === "mindmap.get_outline") {
                    appRegistry.replyQmlAppAction(requestId, true, {
                        ok: true,
                        layoutMode: root.layoutMode,
                        themeKey: root.themeKey,
                        selectedNodeId: root.selectedNodeId,
                        tree: root.cloneObj(root.treeData),
                        markdown: root.toMarkdown()
                    }, "");
                } else if (action === "mindmap.add_node") {
                    var targetParent = String(args.parentId || root.selectedNodeId || "root");
                    var hit = MindmapLayout.findNode(root.treeData, targetParent, null);
                    if (!hit) { appRegistry.replyQmlAppAction(requestId, false, ({}), "Parent node not found: " + targetParent); return; }
                    root.pushHistory();
                    root.nextNodeNum += 1;
                    var nid = "node_" + root.nextNodeNum;
                    var nodeObj = {
                        id: nid,
                        text: String(args.text || args.title || ("Node " + root.nextNodeNum)),
                        tag: String(args.tag || ""),
                        note: String(args.note || ""),
                        collapsed: false,
                        children: []
                    };
                    if (String(args.position || "child") === "sibling" && hit.parent && hit.parent.children) {
                        var sidx = hit.parent.children.indexOf(hit.node);
                        hit.parent.children.splice(sidx + 1, 0, nodeObj);
                    } else {
                        if (!hit.node.children) hit.node.children = [];
                        hit.node.collapsed = false;
                        hit.node.children.push(nodeObj);
                    }
                    root.selectedNodeId = nid;
                    root.rebuildLayout();
                    appRegistry.replyQmlAppAction(requestId, true, { ok: true, node: nodeObj, markdown: root.toMarkdown() }, "");
                } else if (action === "mindmap.update_node") {
                    var nidUpd = String(args.nodeId || args.id || root.selectedNodeId || "root");
                    var hitUpd = MindmapLayout.findNode(root.treeData, nidUpd, null);
                    if (!hitUpd) { appRegistry.replyQmlAppAction(requestId, false, ({}), "Node not found: " + nidUpd); return; }
                    root.pushHistory();
                    if (args.text !== undefined || args.title !== undefined) hitUpd.node.text = String(args.text !== undefined ? args.text : args.title);
                    if (args.note !== undefined) hitUpd.node.note = String(args.note);
                    if (args.tag !== undefined) hitUpd.node.tag = String(args.tag);
                    if (args.collapsed !== undefined) hitUpd.node.collapsed = Boolean(args.collapsed);
                    root.rebuildLayout();
                    appRegistry.replyQmlAppAction(requestId, true, { ok: true, node: root.cloneObj(hitUpd.node), markdown: root.toMarkdown() }, "");
                } else if (action === "mindmap.set_layout_theme") {
                    var lm = String(args.layoutMode || args.layout || "").toLowerCase();
                    var tk = String(args.themeKey || args.theme || "").toLowerCase();
                    if (lm === "mindmap" || lm === "logic" || lm === "org" || lm === "timeline") root.layoutMode = lm;
                    if (tk === "amber" || tk === "ocean" || tk === "forest" || tk === "violet") root.themeKey = tk;
                    root.rebuildLayout();
                    appRegistry.replyQmlAppAction(requestId, true, { ok: true, layoutMode: root.layoutMode, themeKey: root.themeKey }, "");
                } else if (action === "mindmap.import_export_markdown") {
                    var mdIn = args.markdown !== undefined ? String(args.markdown) : "";
                    if (mdIn.trim().length > 0) {
                        root.pushHistory();
                        root.treeData = MindmapLayout.parseMarkdownToTree(mdIn);
                        root.selectedNodeId = "root";
                        root.rebuildLayout();
                    }
                    var outPath = String(args.path || "").trim();
                    var fmt = String(args.format || "markdown").toLowerCase();
                    if (outPath && fmt === "png") {
                        var okPng = mindCanvas.save(outPath);
                        appRegistry.replyQmlAppAction(requestId, okPng, { ok: okPng, format: "png", path: outPath }, okPng ? "" : "PNG save failed");
                    } else if (outPath) {
                        var wr = appRegistry.writeTextFile(outPath, root.toMarkdown());
                        appRegistry.replyQmlAppAction(requestId, wr.ok === true, { ok: wr.ok === true, format: "markdown", path: wr.path || outPath, markdown: root.toMarkdown() }, wr.ok ? "" : String(wr.message || "Write failed"));
                    } else {
                        appRegistry.replyQmlAppAction(requestId, true, { ok: true, format: "markdown", markdown: root.toMarkdown() }, "");
                    }
                } else {
                    appRegistry.replyQmlAppAction(requestId, false, ({}), "Unknown mindmap action: " + action);
                }
            } catch (err) {
                appRegistry.replyQmlAppAction(requestId, false, ({}), String(err && err.message ? err.message : err));
            }
        }
    }

    Shortcut { sequence: "Ctrl+Z"; onActivated: root.undo() }
    Shortcut { sequence: "Ctrl+Shift+Z"; onActivated: root.redo() }
    Shortcut { sequence: "Ctrl+Y"; onActivated: root.redo() }
    Shortcut { sequence: "Ctrl+S"; onActivated: saveMapDialog.open() }

    FileDialog {
        id: importMdDialog
        title: qsTr("导入 Markdown 大纲")
        nameFilters: [qsTr("Markdown 文件 (*.md *.markdown *.txt)"), qsTr("所有文件 (*)")]
        onAccepted: {
            if (typeof appRegistry === "undefined") return;
            var res = appRegistry.readTextFile(selectedFile.toString());
            if (!res.ok) { root.notifyRequested(res.message || qsTr("读取失败")); return; }
            root.pushHistory();
            root.treeData = MindmapLayout.parseMarkdownToTree(res.content);
            root.selectedNodeId = "root";
            root.rebuildLayout();
            root.notifyRequested(qsTr("已从 Markdown 导入导图：") + res.path);
        }
    }

    FileDialog {
        id: openMapDialog
        title: qsTr("打开思维导图 (.json)")
        nameFilters: [qsTr("MIPO 思维导图 (*.json)"), qsTr("所有文件 (*)")]
        onAccepted: {
            if (typeof appRegistry === "undefined") return;
            var res = appRegistry.readTextFile(selectedFile.toString());
            if (!res.ok) { root.notifyRequested(res.message || qsTr("读取失败")); return; }
            try {
                var parsed = JSON.parse(res.content);
                if (!parsed || !parsed.root) throw new Error(qsTr("导图文件无效"));
                root.pushHistory();
                if (parsed.layoutMode) root.layoutMode = parsed.layoutMode;
                if (parsed.themeKey) root.themeKey = parsed.themeKey;
                root.treeData = parsed.root;
                root.selectedNodeId = parsed.root.id || "root";
                root.rebuildLayout();
                root.notifyRequested(qsTr("已加载思维导图"));
            } catch (e) {
                root.notifyRequested(qsTr("文件解析失败：") + e.message);
            }
        }
    }

    FileDialog {
        id: saveMapDialog
        title: qsTr("保存思维导图 (.json)")
        fileMode: FileDialog.SaveFile
        defaultSuffix: "json"
        nameFilters: [qsTr("MIPO 思维导图 (*.json)")]
        onAccepted: {
            if (typeof appRegistry === "undefined") return;
            var payload = JSON.stringify({format: "mipo.mindmap.v1", layoutMode: root.layoutMode, themeKey: root.themeKey, root: root.treeData}, null, 2);
            var res = appRegistry.writeTextFile(selectedFile.toString(), payload);
            root.notifyRequested(res.ok ? (qsTr("已保存：") + res.path) : (res.message || qsTr("保存失败")));
        }
    }

    FileDialog {
        id: exportMdDialog
        title: qsTr("导出 Markdown 大纲")
        fileMode: FileDialog.SaveFile
        defaultSuffix: "md"
        nameFilters: [qsTr("Markdown 文件 (*.md)")]
        onAccepted: {
            if (typeof appRegistry === "undefined") return;
            var res = appRegistry.writeTextFile(selectedFile.toString(), root.toMarkdown());
            root.notifyRequested(res.ok ? (qsTr("已导出大纲：") + res.path) : (res.message || qsTr("导出失败")));
        }
    }

    FileDialog {
        id: exportPngDialog
        title: qsTr("导出思维导图 PNG")
        fileMode: FileDialog.SaveFile
        defaultSuffix: "png"
        nameFilters: [qsTr("PNG 图片 (*.png)")]
        onAccepted: {
            if (typeof appRegistry === "undefined") return;
            var localPath = appRegistry.urlToLocalPath(selectedFile.toString());
            if (!localPath) return;
            var ok = mindCanvas.save(localPath);
            root.notifyRequested(ok ? (qsTr("已导出 PNG：") + localPath) : qsTr("PNG 导出失败"));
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
                clip: true; contentWidth: mindToolbarRow.implicitWidth; contentHeight: height
                flickableDirection: Flickable.HorizontalFlick; boundsBehavior: Flickable.StopAtBounds

                RowLayout {
                    id: mindToolbarRow
                    width: Math.max(parent.width, implicitWidth); height: parent.height; spacing: 6

                    MindButton { text: qsTr("+ 子主题 (Tab)"); implicitHeight: 32; variant: "primary"; onClicked: root.addChildNode() }
                    MindButton { text: qsTr("+ 同级 (Enter)"); implicitHeight: 32; onClicked: root.addSiblingNode() }
                    MindButton { text: qsTr("删除"); variant: "danger"; implicitHeight: 32; enabled: root.selectedNodeId !== "root"; onClicked: root.removeSelectedNode() }
                    MindButton { text: qsTr("折叠/展开"); implicitHeight: 32; onClicked: root.toggleCollapseSelected() }

                    Rectangle { Layout.preferredWidth: 1; Layout.preferredHeight: 22; color: root.cBorder }

                    MindCombo {
                        implicitWidth: 136; implicitHeight: 32
                        model: [qsTr("思维导图（发散）"), qsTr("逻辑结构图"), qsTr("组织架构图"), qsTr("时间轴视图")]
                        currentIndex: Math.max(0, ["mindmap", "logic", "org", "timeline"].indexOf(root.layoutMode))
                        onActivated: function(idx) {
                            var modes = ["mindmap", "logic", "org", "timeline"];
                            root.layoutMode = modes[idx] || "mindmap";
                            root.rebuildLayout();
                        }
                    }

                    MindCombo {
                        implicitWidth: 110; implicitHeight: 32
                        model: [qsTr("暖金商务"), qsTr("海洋蓝"), qsTr("森林绿"), qsTr("暗夜紫")]
                        currentIndex: Math.max(0, ["amber", "ocean", "forest", "violet"].indexOf(root.themeKey))
                        onActivated: function(idx) {
                            var keys = ["amber", "ocean", "forest", "violet"];
                            root.themeKey = keys[idx] || "amber";
                            root.rebuildLayout();
                        }
                    }

                    MindButton { text: qsTr("撤销"); enabled: root.undoStack.length > 0; implicitHeight: 32; onClicked: root.undo() }
                    MindButton { text: qsTr("重做"); enabled: root.redoStack.length > 0; implicitHeight: 32; onClicked: root.redo() }
                    MindButton { text: "↑"; enabled: root.selectedNodeId !== "root"; implicitHeight: 32; leftPadding: 8; rightPadding: 8; onClicked: root.moveSelectedSibling(-1) }
                    MindButton { text: "↓"; enabled: root.selectedNodeId !== "root"; implicitHeight: 32; leftPadding: 8; rightPadding: 8; onClicked: root.moveSelectedSibling(1) }

                    Item { Layout.fillWidth: true }

                    MindButton { text: qsTr("示例"); implicitHeight: 32; onClicked: root.loadSampleTree() }
                    MindButton { text: qsTr("打开"); implicitHeight: 32; onClicked: openMapDialog.open() }
                    MindButton { text: qsTr("保存"); implicitHeight: 32; onClicked: saveMapDialog.open() }
                    MindButton { text: qsTr("导入 MD"); implicitHeight: 32; onClicked: importMdDialog.open() }
                    MindButton { text: qsTr("导出 MD"); implicitHeight: 32; onClicked: exportMdDialog.open() }
                    MindButton { text: qsTr("导出 PNG"); variant: "primary"; implicitHeight: 32; onClicked: exportPngDialog.open() }
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 0

            // Left/Main Canvas
            Rectangle {
                Layout.fillWidth: true; Layout.fillHeight: true; color: root.cCanvas; clip: true

                ScrollView {
                    id: mapScroll
                    anchors.fill: parent
                    clip: true

                    Item {
                        width: Math.max(mapScroll.availableWidth, root.canvasW * root.zoom)
                        height: Math.max(mapScroll.availableHeight, root.canvasH * root.zoom)

                        Canvas {
                            id: mindCanvas
                            width: root.canvasW; height: root.canvasH; scale: root.zoom; anchors.centerIn: parent

                            onPaint: MindmapLayout.paintCanvas(
                                getContext("2d"), width, height, root.cCanvas, root.isDark,
                                root.layoutNodes, root.layoutEdges, root.selectedNodeId
                            )

                            MouseArea {
                                anchors.fill: parent
                                focus: true
                                Keys.onPressed: function(event) {
                                    if (inlineEditField.activeFocus) return;
                                    if (event.key === Qt.Key_Tab) { root.addChildNode(); event.accepted = true; }
                                    else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) { root.addSiblingNode(); event.accepted = true; }
                                    else if (event.key === Qt.Key_Delete || event.key === Qt.Key_Backspace) { root.removeSelectedNode(); event.accepted = true; }
                                }

                                onPressed: function(mouse) {
                                    forceActiveFocus();
                                    root.inlineEditing = false;
                                    for (var i = root.layoutNodes.length - 1; i >= 0; i--) {
                                        var nd = root.layoutNodes[i];
                                        if (mouse.x >= nd.x && mouse.x <= nd.x + nd.w && mouse.y >= nd.y && mouse.y <= nd.y + nd.h) {
                                            root.selectedNodeId = nd.id;
                                            mindCanvas.requestPaint();
                                            return;
                                        }
                                    }
                                }

                                onDoubleClicked: function(mouse) {
                                    for (var i = root.layoutNodes.length - 1; i >= 0; i--) {
                                        var nd = root.layoutNodes[i];
                                        if (mouse.x >= nd.x && mouse.x <= nd.x + nd.w && mouse.y >= nd.y && mouse.y <= nd.y + nd.h) {
                                            root.selectedNodeId = nd.id;
                                            inlineEditField.x = nd.x - 4;
                                            inlineEditField.y = nd.y - 2;
                                            inlineEditField.width = Math.max(nd.w + 24, 180);
                                            inlineEditField.height = nd.h + 4;
                                            inlineEditField.text = nd.text;
                                            root.inlineEditing = true;
                                            inlineEditField.forceActiveFocus();
                                            inlineEditField.selectAll();
                                            return;
                                        }
                                    }
                                }
                            }

                            TextField {
                                id: inlineEditField
                                visible: root.inlineEditing; z: 5
                                onAccepted: { root.updateSelectedNodeField("text", text); root.inlineEditing = false; }
                                onActiveFocusChanged: {
                                    if (!activeFocus && root.inlineEditing) {
                                        root.updateSelectedNodeField("text", text);
                                        root.inlineEditing = false;
                                    }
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
                        Label { text: root.statusNote; color: root.cMuted; font.pixelSize: 11; Layout.fillWidth: true; elide: Text.ElideRight }
                        MindButton { text: "−"; implicitWidth: 28; implicitHeight: 24; leftPadding: 0; rightPadding: 0; onClicked: root.zoom = Math.max(0.45, Number((root.zoom - 0.1).toFixed(2))) }
                        Label { text: Math.round(root.zoom * 100) + "%"; color: root.cText; font.pixelSize: 11; Layout.preferredWidth: 42; horizontalAlignment: Text.AlignHCenter }
                        MindButton { text: "+"; implicitWidth: 28; implicitHeight: 24; leftPadding: 0; rightPadding: 0; onClicked: root.zoom = Math.min(1.8, Number((root.zoom + 0.1).toFixed(2))) }
                        MindButton { text: "100%"; implicitHeight: 24; leftPadding: 8; rightPadding: 8; onClicked: root.zoom = 1.0 }
                    }
                }
            }

            MindmapInspectorPanel {
                Layout.preferredWidth: 284
                Layout.fillHeight: true
                studio: root
            }
        }
    }
}
