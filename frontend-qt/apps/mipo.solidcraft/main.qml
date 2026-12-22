import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import Mipo.Cad 1.0

Rectangle {
    id: root
    property var appManifest: ({})
    signal notifyRequested(string message)

    readonly property bool isDark: typeof themeManager !== "undefined" ? themeManager.dark : true
    readonly property var tc: (typeof themeManager !== "undefined" && themeManager.colors) ? themeManager.colors : ({})
    readonly property color cCanvas: tc.canvas || (isDark ? "#070B16" : "#F3F6FC")
    readonly property color cPanel: tc.surface || (isDark ? "#0E1529" : "#FFFFFF")
    readonly property color cPanelAlt: tc.surfaceRaised || (isDark ? "#131C35" : "#F7F9FE")
    readonly property color cInput: tc.input || (isDark ? "#0B1122" : "#FFFFFF")
    readonly property color cBorder: tc.border || (isDark ? "#202C4D" : "#DDE4F2")
    readonly property color cText: tc.text || (isDark ? "#F3F6FE" : "#0F172A")
    readonly property color cMuted: tc.muted || (isDark ? "#8A99BC" : "#61708F")
    readonly property color cAccent: tc.accent || (isDark ? "#6382FF" : "#3D5AF1")
    readonly property color cAccentBg: tc.accentSurface || (isDark ? "#141D3D" : "#EDF1FF")
    readonly property color cAccentBorder: tc.accentBorder || (isDark ? "#3B529E" : "#A8B9F8")
    readonly property color cDanger: tc.danger || (isDark ? "#E86A7D" : "#C83E52")

    color: cCanvas

    property var cadDoc: ({})
    property var undoStack: []
    property var redoStack: []
    property string selectedFeatureId: ""
    property int leftTab: 0
    property int nextSeq: 100
    property string newParamName: ""
    property string newParamValue: "20"
    property string aiCmdText: JSON.stringify([
        { "op": "set_param", "name": "bolt_count", "value": 8 },
        { "op": "set_param", "name": "outer_d", "value": 108 },
        { "op": "get_metrics" }
    ], null, 2)
    property string aiCmdOutput: ""
    property string statusNote: qsTr("就绪 · 左键旋转 · 右键/中键平移 · 滚轮缩放 · 点击 ViewCube 切换标准视角")

    SolidCraftSidecarBridge { id: cadKernel }
    function materialLibrary() { return cadKernel.materialLibrary(); }
    function evaluateExpression(expr) { return cadKernel.evaluateExpression(expr, (cadDoc && cadDoc.parameters) ? cadDoc.parameters : ({})); }
    function exportStl() { return cadKernel.exportStl(cadDoc); }
    function exportObj() { return cadKernel.exportObj(cadDoc); }
    function exportStep() { return cadKernel.exportStep(cadDoc); }
    function importMeshText(fname, content) { return cadKernel.importMeshText(fname, content); }

    function cloneDoc(obj) { return JSON.parse(JSON.stringify(obj || {})); }

    function _applyEvaluatedDoc(docObj, precomputedScene) {
        cadDoc = cloneDoc(docObj);
        viewport.document = cadDoc;
        var scene = precomputedScene || cadKernel.evaluateDocument(cadDoc);
        if (scene && scene.bodies !== undefined) {
            viewport.setEvaluatedScene(scene);
        }
        syncSelectedFeature();
    }

    function pushUndoSnapshot() {
        var next = undoStack.slice(-39);
        next.push(cloneDoc(cadDoc));
        undoStack = next;
        redoStack = [];
    }

    function applyDoc(nextDoc, recordUndo) {
        if (recordUndo !== false && cadDoc && cadDoc.features !== undefined) pushUndoSnapshot();
        _applyEvaluatedDoc(nextDoc, null);
    }

    function undo() {
        if (undoStack.length === 0) return;
        redoStack = redoStack.concat([cloneDoc(cadDoc)]);
        var prev = undoStack[undoStack.length - 1];
        undoStack = undoStack.slice(0, undoStack.length - 1);
        _applyEvaluatedDoc(prev, null);
        statusNote = qsTr("已撤销上一步操作");
    }

    function redo() {
        if (redoStack.length === 0) return;
        undoStack = undoStack.concat([cloneDoc(cadDoc)]);
        var nxt = redoStack[redoStack.length - 1];
        redoStack = redoStack.slice(0, redoStack.length - 1);
        _applyEvaluatedDoc(nxt, null);
        statusNote = qsTr("已重做操作");
    }

    function loadPreset(presetKey, label) {
        if (cadDoc && cadDoc.features !== undefined) pushUndoSnapshot();
        var res = cadKernel.loadPresetDocument(presetKey);
        if (res && res.document) {
            viewport.selectedBodyId = "";
            viewport.selectedFeatureId = "";
            viewport.sketchMode = false;
            viewport.clearMeasure();
            _applyEvaluatedDoc(res.document, res.scene || null);
            viewport.fitToView();
        }
        statusNote = qsTr("已加载参数化模板：") + (label || presetKey);
    }

    function syncSelectedFeature() {
        var list = (cadDoc && cadDoc.features) ? cadDoc.features : [];
        if (list.length === 0) { selectedFeatureId = ""; viewport.selectedFeatureId = ""; return; }
        for (var i = 0; i < list.length; i++) {
            if (list[i].id === selectedFeatureId) { viewport.selectedFeatureId = selectedFeatureId; return; }
        }
        selectedFeatureId = String(list[0].id || "");
        viewport.selectedFeatureId = selectedFeatureId;
    }

    function selectedFeatureIndex() {
        var list = (cadDoc && cadDoc.features) ? cadDoc.features : [];
        for (var i = 0; i < list.length; i++) if (list[i].id === selectedFeatureId) return i;
        return -1;
    }

    function selectedFeature() {
        var idx = selectedFeatureIndex();
        return idx >= 0 ? cadDoc.features[idx] : null;
    }

    function updateFeatureField(featureId, patch, recordUndo) {
        var copy = cloneDoc(cadDoc);
        var list = copy.features || [];
        var changed = false;
        for (var i = 0; i < list.length; i++) {
            if (list[i].id === featureId) {
                var keys = Object.keys(patch);
                for (var k = 0; k < keys.length; k++) list[i][keys[k]] = patch[keys[k]];
                changed = true;
                break;
            }
        }
        if (changed) { copy.features = list; applyDoc(copy, recordUndo !== false); }
    }

    function nextId(prefix) { nextSeq += 1; return (prefix || "f") + "_" + nextSeq; }

    function latestSketchId() {
        var list = (cadDoc && cadDoc.features) ? cadDoc.features : [];
        for (var i = list.length - 1; i >= 0; i--) if (list[i].type === "sketch") return String(list[i].id);
        return "";
    }

    function addFeature(feat) {
        var copy = cloneDoc(cadDoc);
        var list = copy.features || [];
        var f = cloneDoc(feat);
        if (!f.id) f.id = nextId("feat");
        list.push(f);
        copy.features = list;
        copy.rollbackIndex = -1;
        selectedFeatureId = String(f.id);
        applyDoc(copy, true);
        if (f.type === "sketch") {
            viewport.activeSketchId = String(f.id);
            viewport.sketchMode = true;
            viewport.sketchTool = "rect";
        }
        statusNote = qsTr("已添加特征：") + (f.name || f.type);
    }

    function createQuickSketch() {
        var id = nextId("sk");
        addFeature({
            id: id, type: "sketch", name: qsTr("草图 ") + nextSeq, plane: "XY", planeOffset: 0,
            entities: [{ id: nextId("ent"), kind: "rect", role: "outer", cx: 0, cy: 0, w: 46, h: 32, cornerRadius: 4, centered: true }]
        });
    }

    function createQuickExtrude() {
        var skId = "";
        var cur = selectedFeature();
        if (cur && cur.type === "sketch") skId = String(cur.id);
        else skId = latestSketchId();
        if (!skId) { createQuickSketch(); return; }
        addFeature({
            type: "extrude", name: qsTr("拉伸 ") + nextSeq, sketchId: skId,
            operation: (viewport.evaluatedBodies && viewport.evaluatedBodies.length > 0) ? "join" : "new",
            material: "aluminum", distance: 16, startOffset: 0, symmetric: false, taperDeg: 0, thinWall: 0
        });
    }

    function createQuickRevolve() {
        var skId = "";
        var cur = selectedFeature();
        if (cur && cur.type === "sketch") {
            skId = String(cur.id);
        } else {
            var newSkId = nextId("sk");
            var copy = cloneDoc(cadDoc);
            var list = copy.features || [];
            list.push({
                id: newSkId, type: "sketch", name: qsTr("旋转截面草图 ") + nextSeq, plane: "XZ", planeOffset: 0,
                entities: [{ id: nextId("ent"), kind: "polyline", role: "outer", points: [[10, 0], [26, 0], [26, 18], [16, 22], [10, 18]] }]
            });
            copy.features = list;
            applyDoc(copy, true);
            skId = newSkId;
        }
        addFeature({
            type: "revolve", name: qsTr("旋转 ") + nextSeq, sketchId: skId,
            axis: "Z", axisOffset: 0, angleDeg: 360, segments: 24, material: "brass", operation: "new"
        });
    }

    function createQuickPrimitive(kind) {
        var op = "new";
        if (kind === "box") addFeature({ type: "box", name: qsTr("立方体 ") + nextSeq, w: 40, d: 30, h: 20, cx: 0, cy: 0, cz: 10, chamfer: 0, material: "aluminum", operation: op });
        else if (kind === "cylinder") addFeature({ type: "cylinder", name: qsTr("圆柱 ") + nextSeq, radius: 16, height: 28, innerRadius: 0, segments: 24, axis: "Z", cx: 0, cy: 0, cz: 14, material: "steel", operation: op });
        else if (kind === "sphere") addFeature({ type: "sphere", name: qsTr("球体 ") + nextSeq, radius: 16, cx: 0, cy: 0, cz: 16, material: "brass", operation: op });
        else if (kind === "cone") addFeature({ type: "cone", name: qsTr("圆锥 ") + nextSeq, bottomR: 20, topR: 6, height: 28, cx: 0, cy: 0, cz: 14, material: "copper", operation: op });
        else if (kind === "torus") addFeature({ type: "torus", name: qsTr("圆环 ") + nextSeq, majorR: 24, minorR: 6.5, cx: 0, cy: 0, cz: 6.5, material: "pla", operation: op });
    }

    function deleteSelectedFeature() {
        var idx = selectedFeatureIndex();
        if (idx < 0) return;
        var copy = cloneDoc(cadDoc);
        var list = copy.features || [];
        list.splice(idx, 1);
        copy.features = list;
        if (copy.rollbackIndex >= list.length) copy.rollbackIndex = -1;
        applyDoc(copy, true);
        statusNote = qsTr("已删除选中特征");
    }

    function moveSelectedFeature(dir) {
        var idx = selectedFeatureIndex();
        var list = (cadDoc && cadDoc.features) ? cadDoc.features : [];
        var targetIdx = idx + dir;
        if (idx < 0 || targetIdx < 0 || targetIdx >= list.length) return;
        var copy = cloneDoc(cadDoc);
        var item = copy.features[idx];
        copy.features[idx] = copy.features[targetIdx];
        copy.features[targetIdx] = item;
        applyDoc(copy, true);
    }

    function duplicateSelectedFeature() {
        var cur = selectedFeature();
        if (!cur) return;
        var dup = cloneDoc(cur);
        dup.id = nextId("f");
        dup.name = (dup.name || dup.type) + qsTr(" 副本");
        addFeature(dup);
    }

    function setRollback(idx) { var copy = cloneDoc(cadDoc); copy.rollbackIndex = idx; applyDoc(copy, false); }
    function activeRollbackLimit() {
        var list = (cadDoc && cadDoc.features) ? cadDoc.features : [];
        var rb = (cadDoc && cadDoc.rollbackIndex !== undefined) ? Number(cadDoc.rollbackIndex) : -1;
        return (rb < 0 || rb >= list.length) ? (list.length - 1) : rb;
    }

    function setParameter(name, value) {
        var key = String(name || "").trim();
        if (!key) return;
        var num = Number(value);
        if (isNaN(num)) return;
        var copy = cloneDoc(cadDoc);
        if (!copy.parameters) copy.parameters = {};
        copy.parameters[key] = num;
        applyDoc(copy, true);
    }

    function removeParameter(name) {
        var copy = cloneDoc(cadDoc);
        if (!copy.parameters) return;
        delete copy.parameters[name];
        applyDoc(copy, true);
    }

    function toggleBodyVisibility(bodyId) {
        var copy = cloneDoc(cadDoc);
        var hidden = copy.hiddenBodyIds ? copy.hiddenBodyIds.slice() : [];
        var pos = hidden.indexOf(bodyId);
        if (pos >= 0) hidden.splice(pos, 1);
        else hidden.push(bodyId);
        copy.hiddenBodyIds = hidden;
        applyDoc(copy, false);
    }

    function addSketchEntity(sketchId, entityObj) {
        var copy = cloneDoc(cadDoc);
        var list = copy.features || [];
        for (var i = 0; i < list.length; i++) {
            if (list[i].id === sketchId && list[i].type === "sketch") {
                var ents = list[i].entities ? list[i].entities.slice() : [];
                var item = cloneDoc(entityObj);
                if (!item.id) item.id = nextId("ent");
                ents.push(item);
                list[i].entities = ents;
                copy.features = list;
                applyDoc(copy, true);
                return;
            }
        }
    }

    function updateSketchEntity(sketchId, entityId, patch) {
        var copy = cloneDoc(cadDoc);
        var list = copy.features || [];
        for (var i = 0; i < list.length; i++) {
            if (list[i].id === sketchId && list[i].type === "sketch") {
                var ents = list[i].entities || [];
                for (var j = 0; j < ents.length; j++) {
                    if (ents[j].id === entityId) {
                        var keys = Object.keys(patch);
                        for (var k = 0; k < keys.length; k++) ents[j][keys[k]] = patch[keys[k]];
                        copy.features = list;
                        applyDoc(copy, true);
                        return;
                    }
                }
            }
        }
    }

    function removeSketchEntity(sketchId, entityIndex) {
        var copy = cloneDoc(cadDoc);
        var list = copy.features || [];
        for (var i = 0; i < list.length; i++) {
            if (list[i].id === sketchId && list[i].type === "sketch") {
                var ents = list[i].entities ? list[i].entities.slice() : [];
                ents.splice(entityIndex, 1);
                list[i].entities = ents;
                copy.features = list;
                applyDoc(copy, true);
                return;
            }
        }
    }

    function runAiJsonCommand() {
        pushUndoSnapshot();
        var res = cadKernel.executeCommand(cadDoc, aiCmdText);
        if (res.ok && res.document) {
            _applyEvaluatedDoc(res.document, res.scene || null);
        }
        try {
            aiCmdOutput = JSON.stringify({
                ok: res.ok, message: res.message, bodyCount: res.bodyCount,
                featureCount: res.featureCount, metrics: res.metrics
            }, null, 2);
        } catch (e) {
            aiCmdOutput = String(res.message || res.ok);
        }
    }

    function featureTypeLabel(t) {
        var map = {
            sketch: qsTr("草图"), extrude: qsTr("拉伸"), revolve: qsTr("旋转"),
            box: qsTr("立方体"), cylinder: qsTr("圆柱"), sphere: qsTr("球体"), cone: qsTr("圆锥"), torus: qsTr("圆环"),
            hole: qsTr("打孔"), shell: qsTr("抽壳"), chamfer: qsTr("倒角"), fillet: qsTr("圆角"),
            linear_pattern: qsTr("线性阵列"), circular_pattern: qsTr("环形阵列"), mirror: qsTr("镜像"),
            boolean: qsTr("布尔"), transform: qsTr("变换"), mesh_import: qsTr("导入网格")
        };
        return map[t] || t;
    }

    function featureBadgeColor(t) {
        if (t === "sketch") return "#0ea5e9";
        if (t === "hole" || t === "shell" || t === "boolean") return "#f59e0b";
        if (t === "chamfer" || t === "fillet") return "#10b981";
        if (t === "linear_pattern" || t === "circular_pattern" || t === "mirror") return "#8b5cf6";
        return "#3b82f6";
    }

    function bodySelectOptions() {
        var opts = [{ id: "", label: qsTr("自动（最近实体）") }];
        var list = viewport.evaluatedBodies || [];
        for (var i = 0; i < list.length; i++) {
            opts.push({ id: String(list[i].id), label: String(list[i].name) + " (" + String(list[i].id) + ")" });
        }
        return opts;
    }

    function parseScalarOrExpr(raw) {
        var s = String(raw || "").trim();
        if (!s) return 0;
        var n = Number(s);
        return (!isNaN(n) && isFinite(n) && /^[+-]?(\d+\.?\d*|\.\d+)$/.test(s)) ? n : s;
    }

    Component.onCompleted: loadPreset("flange", qsTr("机械法兰盘"))

    Shortcut { sequence: "Ctrl+Z"; onActivated: root.undo() }
    Shortcut { sequence: "Ctrl+Shift+Z"; onActivated: root.redo() }
    Shortcut { sequence: "Ctrl+Y"; onActivated: root.redo() }
    Shortcut { sequence: "Ctrl+S"; onActivated: cadDialogs.saveProject() }
    Shortcut { sequence: "Ctrl+O"; onActivated: cadDialogs.openProject() }
    Shortcut { sequence: "Ctrl+D"; onActivated: root.duplicateSelectedFeature() }
    Shortcut { sequence: "Ctrl+0"; onActivated: viewport.fitToView() }

    SolidCraftDialogs {
        id: cadDialogs
        cadRoot: root
        cadViewport: viewport
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        // Top Command Ribbon
        Rectangle {
            Layout.fillWidth: true; Layout.preferredHeight: 82; color: root.cPanel
            Rectangle { anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom; height: 1; color: root.cBorder }

            ColumnLayout {
                anchors.fill: parent; anchors.margins: 8; spacing: 6

                Flickable {
                    id: topFlick1
                    Layout.fillWidth: true; Layout.preferredHeight: 30; contentWidth: topRow1.implicitWidth; contentHeight: 30
                    clip: true; flickableDirection: Flickable.HorizontalFlick

                    RowLayout {
                        id: topRow1
                        width: Math.max(topFlick1.width, implicitWidth); height: 30; spacing: 6

                        Label { text: qsTr("模板"); color: root.cMuted; font.pixelSize: 11 }
                        Repeater {
                            model: [{ id: "flange", label: qsTr("法兰盘") }, { id: "bracket", label: qsTr("L型支架") }, { id: "enclosure", label: qsTr("电子外壳") }, { id: "pulley", label: qsTr("带轮坯件") }, { id: "empty", label: qsTr("空白") }]
                            delegate: SolidCraftChipBtn { required property var modelData; cadRoot: root; text: modelData.label; onClicked: root.loadPreset(modelData.id, modelData.label) }
                        }
                        Rectangle { width: 1; height: 18; color: root.cBorder }
                        SolidCraftChipBtn { cadRoot: root; text: qsTr("打开"); onClicked: cadDialogs.openProject() }
                        SolidCraftChipBtn { cadRoot: root; text: qsTr("保存"); onClicked: cadDialogs.saveProject() }
                        SolidCraftChipBtn { cadRoot: root; text: qsTr("导入网格"); onClicked: cadDialogs.importMesh() }
                        SolidCraftChipBtn { id: exportTriggerBtn; cadRoot: root; accent: true; text: qsTr("导出 ▾"); onClicked: cadDialogs.openExportMenu(exportTriggerBtn) }
                        Rectangle { width: 1; height: 18; color: root.cBorder }
                        SolidCraftChipBtn { cadRoot: root; text: qsTr("撤销"); enabled: root.undoStack.length > 0; opacity: enabled ? 1.0 : 0.45; onClicked: root.undo() }
                        SolidCraftChipBtn { cadRoot: root; text: qsTr("重做"); enabled: root.redoStack.length > 0; opacity: enabled ? 1.0 : 0.45; onClicked: root.redo() }
                        Item { Layout.fillWidth: true }
                        Repeater {
                            model: [{ id: "shaded_edges", label: qsTr("实体+边线") }, { id: "shaded", label: qsTr("实体") }, { id: "wireframe", label: qsTr("线框") }, { id: "xray", label: qsTr("透视 X 光") }]
                            delegate: SolidCraftChipBtn { required property var modelData; cadRoot: root; text: modelData.label; selected: viewport.renderMode === modelData.id; onClicked: viewport.renderMode = modelData.id }
                        }
                        SolidCraftChipBtn { cadRoot: root; text: viewport.orthographic ? qsTr("正交") : qsTr("透视"); selected: viewport.orthographic; onClicked: viewport.orthographic = !viewport.orthographic }
                        SolidCraftChipBtn { cadRoot: root; text: qsTr("剖切"); selected: viewport.sectionEnabled; onClicked: viewport.sectionEnabled = !viewport.sectionEnabled }
                        SolidCraftChipBtn { cadRoot: root; text: qsTr("测量"); selected: viewport.measureMode; onClicked: viewport.measureMode = !viewport.measureMode }
                        SolidCraftChipBtn { cadRoot: root; text: qsTr("适应"); onClicked: viewport.fitToView() }
                    }
                }

                Flickable {
                    id: topFlick2
                    Layout.fillWidth: true; Layout.preferredHeight: 30; contentWidth: topRow2.implicitWidth; contentHeight: 30
                    clip: true; flickableDirection: Flickable.HorizontalFlick

                    RowLayout {
                        id: topRow2
                        width: Math.max(topFlick2.width, implicitWidth); height: 30; spacing: 6

                        Label { text: qsTr("草图与特征"); color: root.cMuted; font.pixelSize: 11 }
                        SolidCraftChipBtn { cadRoot: root; text: qsTr("+ 草图"); selected: viewport.sketchMode; onClicked: root.createQuickSketch() }
                        SolidCraftChipBtn { cadRoot: root; text: qsTr("拉伸"); onClicked: root.createQuickExtrude() }
                        SolidCraftChipBtn { cadRoot: root; text: qsTr("旋转"); onClicked: root.createQuickRevolve() }

                        Rectangle { width: 1; height: 18; color: root.cBorder }
                        Label { text: qsTr("基本体"); color: root.cMuted; font.pixelSize: 11 }
                        SolidCraftChipBtn { cadRoot: root; text: qsTr("立方体"); onClicked: root.createQuickPrimitive("box") }
                        SolidCraftChipBtn { cadRoot: root; text: qsTr("圆柱"); onClicked: root.createQuickPrimitive("cylinder") }
                        SolidCraftChipBtn { cadRoot: root; text: qsTr("球体"); onClicked: root.createQuickPrimitive("sphere") }
                        SolidCraftChipBtn { cadRoot: root; text: qsTr("圆锥"); onClicked: root.createQuickPrimitive("cone") }
                        SolidCraftChipBtn { cadRoot: root; text: qsTr("圆环"); onClicked: root.createQuickPrimitive("torus") }

                        Rectangle { width: 1; height: 18; color: root.cBorder }
                        Label { text: qsTr("工程修饰"); color: root.cMuted; font.pixelSize: 11 }
                        SolidCraftChipBtn { cadRoot: root; text: qsTr("打孔"); onClicked: root.addFeature({ type: "hole", name: qsTr("通孔 ") + (root.nextSeq + 1), holeType: "through", face: "top", diameter: 8, depth: 10, x: 0, y: 0, patternMode: "none", patternCount: 4, patternRadius: 24 }) }
                        SolidCraftChipBtn { cadRoot: root; text: qsTr("抽壳"); onClicked: root.addFeature({ type: "shell", name: qsTr("抽壳 ") + (root.nextSeq + 1), wallThickness: 2.5, openFace: "top" }) }
                        SolidCraftChipBtn { cadRoot: root; text: qsTr("倒角"); onClicked: root.addFeature({ type: "chamfer", name: qsTr("倒角 ") + (root.nextSeq + 1), distance: 1.5, scope: "top" }) }
                        SolidCraftChipBtn { cadRoot: root; text: qsTr("圆角"); onClicked: root.addFeature({ type: "fillet", name: qsTr("圆角 ") + (root.nextSeq + 1), radius: 2.0, segments: 3, scope: "top" }) }
                        SolidCraftChipBtn { cadRoot: root; text: qsTr("布尔"); onClicked: root.addFeature({ type: "boolean", name: qsTr("布尔运算 ") + (root.nextSeq + 1), op: "cut", keepTool: false }) }
                        SolidCraftChipBtn { cadRoot: root; text: qsTr("线阵列"); onClicked: root.addFeature({ type: "linear_pattern", name: qsTr("线性阵列 ") + (root.nextSeq + 1), countX: 2, countY: 1, countZ: 1, spacingX: 48, spacingY: 40, spacingZ: 30, mergeBodies: true }) }
                        SolidCraftChipBtn { cadRoot: root; text: qsTr("环阵列"); onClicked: root.addFeature({ type: "circular_pattern", name: qsTr("环形阵列 ") + (root.nextSeq + 1), count: 4, angleDeg: 360, axis: "Z", centerX: 0, centerY: 0, mergeBodies: true }) }
                        SolidCraftChipBtn { cadRoot: root; text: qsTr("镜像"); onClicked: root.addFeature({ type: "mirror", name: qsTr("镜像 ") + (root.nextSeq + 1), plane: "YZ", planeOffset: 0, keepOriginal: true, mergeBodies: false }) }
                        Item { Layout.fillWidth: true }
                    }
                }
            }
        }

        // Main 3-Pane CAD Workspace
        RowLayout {
            Layout.fillWidth: true; Layout.fillHeight: true; spacing: 0

            SolidCraftLeftPanel {
                Layout.preferredWidth: 256; Layout.fillHeight: true
                cadRoot: root; cadViewport: viewport
            }

            Item {
                Layout.fillWidth: true; Layout.fillHeight: true; clip: true

                CadViewport {
                    id: viewport
                    anchors.fill: parent; dark: root.isDark
                    onBodyClicked: function(bodyId, featureId) { if (featureId) root.selectedFeatureId = featureId; }
                    onSketchEntityAdded: function(sketchId, entity) { root.addSketchEntity(sketchId, entity); }
                    onSketchEntityUpdated: function(sketchId, entityId, patch) { root.updateSketchEntity(sketchId, entityId, patch); }
                }

                Row {
                    visible: !viewport.sketchMode
                    anchors.top: parent.top; anchors.left: parent.left; anchors.margins: 12; spacing: 4
                    Repeater {
                        model: [{ id: "iso", label: qsTr("等轴") }, { id: "front", label: qsTr("前") }, { id: "top", label: qsTr("顶") }, { id: "right", label: qsTr("右") }]
                        delegate: SolidCraftChipBtn { required property var modelData; cadRoot: root; implicitHeight: 24; leftPadding: 8; rightPadding: 8; text: modelData.label; onClicked: viewport.setCameraPreset(modelData.id) }
                    }
                    SolidCraftChipBtn { cadRoot: root; implicitHeight: 24; leftPadding: 8; rightPadding: 8; text: qsTr("适应"); onClicked: viewport.fitToView() }
                }

                Rectangle {
                    visible: viewport.sketchMode
                    anchors.top: parent.top; anchors.horizontalCenter: parent.horizontalCenter; anchors.topMargin: 12
                    width: sketchBarRow.implicitWidth + 20; height: 38; radius: 10
                    color: root.cPanel; border.color: root.cAccentBorder; border.width: 1

                    RowLayout {
                        id: sketchBarRow
                        anchors.centerIn: parent; spacing: 5
                        Label { text: qsTr("2D 草图:"); color: root.cAccent; font.pixelSize: 11; font.bold: true }
                        Repeater {
                            model: [{ id: "select", label: qsTr("选择") }, { id: "rect", label: qsTr("矩形") }, { id: "circle", label: qsTr("圆形") }, { id: "slot", label: qsTr("槽孔") }, { id: "polygon", label: qsTr("六边形") }, { id: "polyline", label: qsTr("多段线") }]
                            delegate: SolidCraftChipBtn { required property var modelData; cadRoot: root; implicitHeight: 26; leftPadding: 8; rightPadding: 8; text: modelData.label; selected: viewport.sketchTool === modelData.id; onClicked: viewport.sketchTool = modelData.id }
                        }
                        SolidCraftChipBtn { cadRoot: root; implicitHeight: 26; leftPadding: 8; rightPadding: 8; text: viewport.snapToGrid ? qsTr("吸附:开") : qsTr("吸附:关"); selected: viewport.snapToGrid; onClicked: viewport.snapToGrid = !viewport.snapToGrid }
                        SolidCraftChipBtn { cadRoot: root; implicitHeight: 26; leftPadding: 10; rightPadding: 10; accent: true; text: qsTr("✓ 完成草图"); onClicked: viewport.sketchMode = false }
                    }
                }

                Rectangle {
                    visible: viewport.evaluationWarnings && viewport.evaluationWarnings.length > 0
                    anchors.bottom: metricsHud.top; anchors.left: parent.left; anchors.leftMargin: 12; anchors.bottomMargin: 8
                    width: Math.min(parent.width - 24, warnText.implicitWidth + 20); height: 26; radius: 7
                    color: isDark ? "#3b1d12" : "#fef2f2"; border.color: root.cDanger
                    Label { id: warnText; anchors.centerIn: parent; text: viewport.evaluationWarnings && viewport.evaluationWarnings.length > 0 ? viewport.evaluationWarnings[0] : ""; color: root.cDanger; font.pixelSize: 11 }
                }

                Rectangle {
                    id: metricsHud
                    visible: !viewport.sketchMode
                    anchors.bottom: parent.bottom; anchors.right: parent.right; anchors.margins: 12
                    width: metricsRow.implicitWidth + 20; height: 28; radius: 8
                    color: isDark ? Qt.rgba(15 / 255, 23 / 255, 42 / 255, 0.85) : Qt.rgba(255 / 255, 255 / 255, 255 / 255, 0.9)
                    border.color: root.cBorder
                    RowLayout {
                        id: metricsRow
                        anchors.centerIn: parent; spacing: 12
                        readonly property var m: viewport.evaluatedMetrics || ({})
                        readonly property var sz: m.bboxSize || [0, 0, 0]
                        Label { text: qsTr("体积 ") + Number(parent.m.volumeCm3 || 0).toFixed(2) + " cm³"; color: root.cText; font.pixelSize: 11 }
                        Label { text: qsTr("表面积 ") + Number(parent.m.areaCm2 || 0).toFixed(1) + " cm²"; color: root.cMuted; font.pixelSize: 11 }
                        Label { text: qsTr("质量 ") + Number(parent.m.massGrams || 0).toFixed(1) + " g"; color: root.cMuted; font.pixelSize: 11 }
                        Label { text: qsTr("尺寸 ") + Number(parent.sz[0] || 0).toFixed(1) + "×" + Number(parent.sz[1] || 0).toFixed(1) + "×" + Number(parent.sz[2] || 0).toFixed(1) + " mm"; color: root.cMuted; font.pixelSize: 11 }
                        Label { text: Number(parent.m.triangleCount || 0) + qsTr(" 面 · ") + Number(parent.m.rebuildMs || 0).toFixed(1) + " ms"; color: root.cAccent; font.pixelSize: 11 }
                    }
                }
            }

            SolidCraftInspectorPanel {
                Layout.preferredWidth: 286; Layout.fillHeight: true
                cadRoot: root; cadViewport: viewport
            }
        }

        // Bottom Parametric Feature Timeline Bar
        Rectangle {
            Layout.fillWidth: true; Layout.preferredHeight: 74; color: root.cPanel
            Rectangle { anchors.left: parent.left; anchors.right: parent.right; anchors.top: parent.top; height: 1; color: root.cBorder }

            ColumnLayout {
                anchors.fill: parent; anchors.margins: 6; spacing: 4
                RowLayout {
                    Layout.fillWidth: true; spacing: 6
                    Label { text: qsTr("参数化历史时间轴（") + (root.activeRollbackLimit() + 1) + " / " + (root.cadDoc && root.cadDoc.features ? root.cadDoc.features.length : 0) + qsTr(" 步）"); color: root.cMuted; font.pixelSize: 11; font.bold: true }
                    SolidCraftChipBtn { cadRoot: root; implicitHeight: 22; leftPadding: 6; rightPadding: 6; text: qsTr("◀ 回退"); enabled: root.activeRollbackLimit() > 0; onClicked: root.setRollback(Math.max(0, root.activeRollbackLimit() - 1)) }
                    SolidCraftChipBtn { cadRoot: root; implicitHeight: 22; leftPadding: 6; rightPadding: 6; text: qsTr("▶ 前进"); enabled: root.cadDoc && root.cadDoc.features && root.activeRollbackLimit() < root.cadDoc.features.length - 1; onClicked: root.setRollback(root.activeRollbackLimit() + 1) }
                    SolidCraftChipBtn { cadRoot: root; implicitHeight: 22; leftPadding: 6; rightPadding: 6; text: qsTr("回到最新"); enabled: root.cadDoc && root.cadDoc.rollbackIndex !== undefined && root.cadDoc.rollbackIndex !== -1; onClicked: root.setRollback(-1) }
                    Rectangle { width: 1; height: 16; color: root.cBorder }
                    SolidCraftChipBtn { cadRoot: root; implicitHeight: 22; leftPadding: 6; rightPadding: 6; text: qsTr("左移"); onClicked: root.moveSelectedFeature(-1) }
                    SolidCraftChipBtn { cadRoot: root; implicitHeight: 22; leftPadding: 6; rightPadding: 6; text: qsTr("右移"); onClicked: root.moveSelectedFeature(1) }
                    SolidCraftChipBtn { cadRoot: root; implicitHeight: 22; leftPadding: 6; rightPadding: 6; text: qsTr("复制"); onClicked: root.duplicateSelectedFeature() }
                    SolidCraftChipBtn { cadRoot: root; implicitHeight: 22; leftPadding: 6; rightPadding: 6; text: qsTr("删除"); onClicked: root.deleteSelectedFeature() }
                    Item { Layout.fillWidth: true }
                    Label { text: root.statusNote; color: root.cMuted; font.pixelSize: 10; elide: Text.ElideRight; Layout.maximumWidth: 360 }
                }

                Flickable {
                    Layout.fillWidth: true; Layout.fillHeight: true; contentWidth: timelineRow.implicitWidth; clip: true; flickableDirection: Flickable.HorizontalFlick
                    RowLayout {
                        id: timelineRow
                        height: parent.height; spacing: 6
                        Repeater {
                            model: root.cadDoc && root.cadDoc.features ? root.cadDoc.features : []
                            delegate: Rectangle {
                                required property var modelData
                                required property int index
                                readonly property bool isSel: root.selectedFeatureId === modelData.id
                                readonly property bool afterRollback: index > root.activeRollbackLimit()
                                readonly property bool isSuppressed: Boolean(modelData.suppressed)

                                implicitWidth: featChipRow.implicitWidth + 18; height: 32; radius: 7
                                opacity: (afterRollback || isSuppressed) ? 0.44 : 1.0
                                color: isSel ? root.cAccentBg : root.cPanelAlt
                                border.color: isSel ? root.cAccent : root.cBorder; border.width: isSel ? 1.5 : 1

                                RowLayout {
                                    id: featChipRow; anchors.centerIn: parent; spacing: 5
                                    Rectangle { width: 8; height: 8; radius: 4; color: root.featureBadgeColor(String(modelData.type || "")) }
                                    Label { text: (index + 1) + ". " + String(modelData.name || modelData.type); color: root.cText; font.pixelSize: 11; font.strikeout: isSuppressed }
                                    Label { visible: index === root.activeRollbackLimit() && root.cadDoc.rollbackIndex !== -1 && root.cadDoc.rollbackIndex < (root.cadDoc.features.length - 1); text: "❚"; color: root.cAccent; font.bold: true }
                                }
                                MouseArea {
                                    anchors.fill: parent; acceptedButtons: Qt.LeftButton | Qt.RightButton
                                    onClicked: function(mouse) {
                                        if (mouse.button === Qt.RightButton || (mouse.modifiers & Qt.AltModifier)) root.setRollback(index);
                                        else { root.selectedFeatureId = modelData.id; viewport.selectedFeatureId = modelData.id; }
                                    }
                                    onDoubleClicked: {
                                        if (modelData.type === "sketch") { viewport.activeSketchId = modelData.id; viewport.sketchMode = true; }
                                        else root.setRollback(index);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
