import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Rectangle {
    id: panel
    required property var cadRoot
    required property var cadViewport

    color: cadRoot.cPanel
    Rectangle { anchors.top: parent.top; anchors.bottom: parent.bottom; anchors.left: parent.left; width: 1; color: panel.cadRoot.cBorder }

    ScrollView {
        anchors.fill: parent; anchors.margins: 10; clip: true; contentWidth: availableWidth

        ColumnLayout {
            width: parent.width; spacing: 10
            readonly property var feat: panel.cadRoot.selectedFeature()
            readonly property string fType: feat ? String(feat.type || "") : ""

            Rectangle {
                visible: panel.cadViewport.sectionEnabled
                Layout.fillWidth: true; implicitHeight: secCol.implicitHeight + 16; radius: 8
                color: panel.cadRoot.cAccentBg; border.color: panel.cadRoot.cAccentBorder
                ColumnLayout {
                    id: secCol
                    anchors.fill: parent; anchors.margins: 8; spacing: 6
                    RowLayout {
                        Layout.fillWidth: true
                        Label { text: qsTr("实时剖切平面"); color: panel.cadRoot.cAccent; font.pixelSize: 12; font.bold: true; Layout.fillWidth: true }
                        Repeater {
                            model: ["Z", "X", "Y"]
                            delegate: SolidCraftChipBtn {
                                required property string modelData
                                cadRoot: panel.cadRoot; implicitHeight: 22; leftPadding: 8; rightPadding: 8; text: modelData
                                selected: panel.cadViewport.sectionAxis === modelData
                                onClicked: panel.cadViewport.sectionAxis = modelData
                            }
                        }
                    }
                    Slider {
                        Layout.fillWidth: true
                        from: Number((panel.cadViewport.sectionBounds && panel.cadViewport.sectionBounds.min !== undefined) ? panel.cadViewport.sectionBounds.min : -40)
                        to: Number((panel.cadViewport.sectionBounds && panel.cadViewport.sectionBounds.max !== undefined) ? panel.cadViewport.sectionBounds.max : 60)
                        value: panel.cadViewport.sectionOffset
                        onMoved: panel.cadViewport.sectionOffset = value
                    }
                    Label { text: panel.cadViewport.sectionAxis + " = " + Number(panel.cadViewport.sectionOffset).toFixed(1) + " mm"; color: panel.cadRoot.cText; font.pixelSize: 11 }
                }
            }

            Rectangle {
                visible: panel.cadViewport.measureMode
                Layout.fillWidth: true; implicitHeight: meaCol.implicitHeight + 16; radius: 8
                color: panel.cadRoot.cPanelAlt; border.color: panel.cadRoot.cAccentBorder
                ColumnLayout {
                    id: meaCol
                    anchors.fill: parent; anchors.margins: 8; spacing: 4
                    readonly property var mr: panel.cadViewport.measureResult || ({})
                    RowLayout {
                        Layout.fillWidth: true
                        Label { text: qsTr("3D 点对点测量"); color: panel.cadRoot.cAccent; font.pixelSize: 12; font.bold: true; Layout.fillWidth: true }
                        SolidCraftChipBtn { cadRoot: panel.cadRoot; implicitHeight: 22; leftPadding: 8; rightPadding: 8; text: qsTr("清空"); onClicked: panel.cadViewport.clearMeasure() }
                    }
                    Label { text: meaCol.mr.hasPointA ? ("A: (" + Number(meaCol.mr.ax).toFixed(2) + ", " + Number(meaCol.mr.ay).toFixed(2) + ", " + Number(meaCol.mr.az).toFixed(2) + ")") : qsTr("请在模型上点击第一个测点 A"); color: panel.cadRoot.cText; font.pixelSize: 11 }
                    Label { text: meaCol.mr.hasPointB ? ("B: (" + Number(meaCol.mr.bx).toFixed(2) + ", " + Number(meaCol.mr.by).toFixed(2) + ", " + Number(meaCol.mr.bz).toFixed(2) + ")") : qsTr("请点击第二个测点 B"); color: panel.cadRoot.cText; font.pixelSize: 11 }
                    Label {
                        visible: Boolean(meaCol.mr.hasPointA && meaCol.mr.hasPointB)
                        text: qsTr("总距离 D = ") + Number(meaCol.mr.distance || 0).toFixed(2) + " mm  (ΔX " + Number(meaCol.mr.dx || 0).toFixed(1) + ", ΔY " + Number(meaCol.mr.dy || 0).toFixed(1) + ", ΔZ " + Number(meaCol.mr.dz || 0).toFixed(1) + ")"
                        color: "#10b981"; font.pixelSize: 11; font.bold: true; wrapMode: Text.WordWrap; Layout.fillWidth: true
                    }
                }
            }

            Label { text: qsTr("特征属性检查器"); color: panel.cadRoot.cText; font.pixelSize: 13; font.bold: true }
            Label {
                visible: parent.feat === null
                text: qsTr("当前没有选中特征。请在上方工具栏添加草图、基础几何体或从模板开始。")
                color: panel.cadRoot.cMuted; font.pixelSize: 11; wrapMode: Text.WordWrap; Layout.fillWidth: true
            }

            ColumnLayout {
                id: featPanel
                visible: parent.feat !== null
                Layout.fillWidth: true; spacing: 8
                readonly property var f: parent.feat
                readonly property string fType: parent.fType

                RowLayout {
                    Layout.fillWidth: true; spacing: 6
                    Rectangle {
                        implicitWidth: typeLbl.implicitWidth + 12; height: 22; radius: 6
                        color: panel.cadRoot.featureBadgeColor(featPanel.fType)
                        Label { id: typeLbl; anchors.centerIn: parent; text: panel.cadRoot.featureTypeLabel(featPanel.fType); color: "#ffffff"; font.pixelSize: 10; font.bold: true }
                    }
                    TextField {
                        id: featNameEdit
                        Layout.fillWidth: true; implicitHeight: 28; color: panel.cadRoot.cText; font.pixelSize: 12; selectByMouse: true
                        text: featPanel.f ? String(featPanel.f.name || "") : ""
                        background: Rectangle { radius: 6; color: panel.cadRoot.cInput; border.color: featNameEdit.activeFocus ? panel.cadRoot.cAccent : panel.cadRoot.cBorder }
                        onEditingFinished: if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { name: text })
                        onAccepted: if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { name: text })
                    }
                    SolidCraftChipBtn {
                        cadRoot: panel.cadRoot
                        text: featPanel.f && featPanel.f.suppressed ? qsTr("已抑制") : qsTr("启用中")
                        selected: Boolean(featPanel.f && featPanel.f.suppressed)
                        onClicked: if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { suppressed: !Boolean(featPanel.f.suppressed) })
                    }
                }

                ColumnLayout {
                    visible: ["extrude", "revolve", "box", "cylinder", "sphere", "cone", "torus"].indexOf(featPanel.fType) >= 0
                    Layout.fillWidth: true; spacing: 6
                    RowLayout {
                        Layout.fillWidth: true
                        Label { text: qsTr("布尔方式"); color: panel.cadRoot.cMuted; font.pixelSize: 11; Layout.preferredWidth: 74 }
                        Repeater {
                            model: [{ id: "new", label: qsTr("新建") }, { id: "join", label: qsTr("合并") }, { id: "cut", label: qsTr("切除") }, { id: "intersect", label: qsTr("相交") }]
                            delegate: SolidCraftChipBtn {
                                required property var modelData
                                cadRoot: panel.cadRoot; implicitHeight: 24; leftPadding: 7; rightPadding: 7; text: modelData.label
                                selected: (featPanel.f ? (featPanel.f.operation || "new") : "new") === modelData.id
                                onClicked: if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { operation: modelData.id })
                            }
                        }
                    }
                    RowLayout {
                        visible: featPanel.f && (featPanel.f.operation || "new") !== "new"
                        Layout.fillWidth: true; spacing: 6
                        Label { text: qsTr("目标实体"); color: panel.cadRoot.cMuted; font.pixelSize: 11; Layout.preferredWidth: 74 }
                        SolidCraftCombo {
                            cadRoot: panel.cadRoot; Layout.fillWidth: true; model: panel.cadRoot.bodySelectOptions(); textRole: "label"
                            currentIndex: {
                                var curId = featPanel.f ? String(featPanel.f.targetBodyId || "") : "";
                                var opts = panel.cadRoot.bodySelectOptions();
                                for (var i = 0; i < opts.length; i++) if (opts[i].id === curId) return i;
                                return 0;
                            }
                            onActivated: function(idx) {
                                var opts = panel.cadRoot.bodySelectOptions();
                                if (opts[idx] && featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { targetBodyId: opts[idx].id });
                            }
                        }
                    }
                    RowLayout {
                        visible: featPanel.f && (featPanel.f.operation || "new") === "new"
                        Layout.fillWidth: true; spacing: 6
                        Label { text: qsTr("材质密度"); color: panel.cadRoot.cMuted; font.pixelSize: 11; Layout.preferredWidth: 74 }
                        SolidCraftCombo {
                            cadRoot: panel.cadRoot; Layout.fillWidth: true; model: panel.cadRoot.materialLibrary(); textRole: "nameZh"
                            currentIndex: {
                                var curM = featPanel.f ? String(featPanel.f.material || "aluminum") : "aluminum";
                                var lib = panel.cadRoot.materialLibrary();
                                for (var i = 0; i < lib.length; i++) if (lib[i].id === curM) return i;
                                return 0;
                            }
                            onActivated: function(idx) {
                                var item = panel.cadRoot.materialLibrary()[idx];
                                if (item && featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { material: item.id, color: item.defaultHex });
                            }
                        }
                    }
                    Flow {
                        visible: featPanel.f && (featPanel.f.operation || "new") === "new"
                        Layout.fillWidth: true; spacing: 6
                        Repeater {
                            model: ["#b8c4d0", "#8e9aa8", "#9aa0a8", "#d4a84f", "#c87450", "#3b82f6", "#f59e0b", "#10b981", "#ef4444"]
                            delegate: Rectangle {
                                required property string modelData
                                width: 20; height: 20; radius: 5; color: modelData
                                border.color: (featPanel.f && featPanel.f.color === modelData) ? panel.cadRoot.cAccent : panel.cadRoot.cBorder
                                border.width: (featPanel.f && featPanel.f.color === modelData) ? 2 : 1
                                MouseArea { anchors.fill: parent; onClicked: if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { color: modelData }) }
                            }
                        }
                    }
                }

                RowLayout {
                    visible: ["hole", "shell", "chamfer", "fillet", "linear_pattern", "circular_pattern", "mirror", "boolean", "transform"].indexOf(featPanel.fType) >= 0
                    Layout.fillWidth: true; spacing: 6
                    Label { text: qsTr("目标实体"); color: panel.cadRoot.cMuted; font.pixelSize: 11; Layout.preferredWidth: 74 }
                    SolidCraftCombo {
                        cadRoot: panel.cadRoot; Layout.fillWidth: true; model: panel.cadRoot.bodySelectOptions(); textRole: "label"
                        currentIndex: {
                            var curId = featPanel.f ? String(featPanel.f.targetBodyId || "") : "";
                            var opts = panel.cadRoot.bodySelectOptions();
                            for (var i = 0; i < opts.length; i++) if (opts[i].id === curId) return i;
                            return 0;
                        }
                        onActivated: function(idx) {
                            var opts = panel.cadRoot.bodySelectOptions();
                            if (opts[idx] && featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { targetBodyId: opts[idx].id });
                        }
                    }
                }

                // Sketch Inspector
                ColumnLayout {
                    visible: featPanel.fType === "sketch"
                    Layout.fillWidth: true; spacing: 8
                    SolidCraftChipBtn {
                        cadRoot: panel.cadRoot; Layout.fillWidth: true; accent: true
                        text: panel.cadViewport.sketchMode && panel.cadViewport.activeSketchId === (featPanel.f ? featPanel.f.id : "") ? qsTr("✓ 正在编辑当前 2D 草图（点击退出）") : qsTr("进入 2D 草图编辑模式")
                        onClicked: {
                            if (!featPanel.f) return;
                            if (panel.cadViewport.sketchMode && panel.cadViewport.activeSketchId === featPanel.f.id) panel.cadViewport.sketchMode = false;
                            else { panel.cadViewport.activeSketchId = featPanel.f.id; panel.cadViewport.sketchMode = true; }
                        }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        Label { text: qsTr("草图平面"); color: panel.cadRoot.cMuted; font.pixelSize: 11; Layout.preferredWidth: 74 }
                        Repeater {
                            model: ["XY", "XZ", "YZ"]
                            delegate: SolidCraftChipBtn {
                                required property string modelData
                                cadRoot: panel.cadRoot; implicitHeight: 24; text: modelData
                                selected: (featPanel.f ? (featPanel.f.plane || "XY") : "XY") === modelData
                                onClicked: if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { plane: modelData })
                            }
                        }
                    }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("平面偏移"); fieldValue: featPanel.f ? (featPanel.f.planeOffset !== undefined ? featPanel.f.planeOffset : 0) : 0; onCommitted: function(val) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { planeOffset: val }); } }
                    RowLayout {
                        Layout.fillWidth: true; spacing: 4
                        Label { text: qsTr("草图元素"); color: panel.cadRoot.cMuted; font.pixelSize: 11; font.bold: true; Layout.fillWidth: true }
                        SolidCraftChipBtn { cadRoot: panel.cadRoot; implicitHeight: 22; leftPadding: 6; rightPadding: 6; text: qsTr("+ 矩形"); onClicked: if (featPanel.f) panel.cadRoot.addSketchEntity(featPanel.f.id, { kind: "rect", role: "outer", cx: 0, cy: 0, w: 40, h: 28, cornerRadius: 0 }) }
                        SolidCraftChipBtn { cadRoot: panel.cadRoot; implicitHeight: 22; leftPadding: 6; rightPadding: 6; text: qsTr("+ 圆"); onClicked: if (featPanel.f) panel.cadRoot.addSketchEntity(featPanel.f.id, { kind: "circle", role: "outer", cx: 0, cy: 0, radius: 18, segments: 24 }) }
                        SolidCraftChipBtn { cadRoot: panel.cadRoot; implicitHeight: 22; leftPadding: 6; rightPadding: 6; text: qsTr("+ 内孔"); onClicked: if (featPanel.f) panel.cadRoot.addSketchEntity(featPanel.f.id, { kind: "circle", role: "inner", cx: 0, cy: 0, radius: 8, segments: 24 }) }
                    }
                    Repeater {
                        model: featPanel.f && featPanel.f.entities ? featPanel.f.entities : []
                        delegate: Rectangle {
                            required property var modelData
                            required property int index
                            Layout.fillWidth: true; implicitHeight: entCol.implicitHeight + 12; radius: 7
                            color: panel.cadRoot.cPanelAlt; border.color: panel.cadRoot.cBorder
                            ColumnLayout {
                                id: entCol
                                anchors.fill: parent; anchors.margins: 6; spacing: 5
                                RowLayout {
                                    Layout.fillWidth: true
                                    Label { text: "#" + (index + 1) + " " + String(modelData.kind || "shape").toUpperCase(); color: panel.cadRoot.cText; font.pixelSize: 11; font.bold: true; Layout.fillWidth: true }
                                    SolidCraftChipBtn {
                                        cadRoot: panel.cadRoot; implicitHeight: 20; leftPadding: 6; rightPadding: 6
                                        text: modelData.role === "inner" ? qsTr("内孔 Cut") : qsTr("实体 Outer"); selected: modelData.role === "inner"
                                        onClicked: if (featPanel.f) panel.cadRoot.updateSketchEntity(featPanel.f.id, modelData.id, { role: modelData.role === "inner" ? "outer" : "inner" })
                                    }
                                    SolidCraftChipBtn { cadRoot: panel.cadRoot; implicitHeight: 20; leftPadding: 6; rightPadding: 6; text: "×"; onClicked: if (featPanel.f) panel.cadRoot.removeSketchEntity(featPanel.f.id, index) }
                                }
                                SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; visible: modelData.kind === "rect"; label: qsTr("宽度 W"); fieldValue: modelData.w !== undefined ? modelData.w : 40; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateSketchEntity(featPanel.f.id, modelData.id, { w: v }); } }
                                SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; visible: modelData.kind === "rect"; label: qsTr("高度 H"); fieldValue: modelData.h !== undefined ? modelData.h : 30; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateSketchEntity(featPanel.f.id, modelData.id, { h: v }); } }
                                SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; visible: modelData.kind === "circle" || modelData.kind === "polygon"; label: qsTr("半径 R"); fieldValue: modelData.radius !== undefined ? modelData.radius : 20; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateSketchEntity(featPanel.f.id, modelData.id, { radius: v }); } }
                                RowLayout {
                                    visible: modelData.kind === "rect"; Layout.fillWidth: true
                                    SolidCraftChipBtn { cadRoot: panel.cadRoot; implicitHeight: 22; leftPadding: 6; rightPadding: 6; text: qsTr("约束:居中"); selected: Boolean(modelData.centered); onClicked: if (featPanel.f) panel.cadRoot.updateSketchEntity(featPanel.f.id, modelData.id, { centered: !Boolean(modelData.centered) }) }
                                    SolidCraftChipBtn { cadRoot: panel.cadRoot; implicitHeight: 22; leftPadding: 6; rightPadding: 6; text: qsTr("约束:等边"); selected: Boolean(modelData.equal); onClicked: if (featPanel.f) panel.cadRoot.updateSketchEntity(featPanel.f.id, modelData.id, { equal: !Boolean(modelData.equal) }) }
                                }
                            }
                        }
                    }
                }

                // Extrude Inspector
                ColumnLayout {
                    visible: featPanel.fType === "extrude"; Layout.fillWidth: true; spacing: 6
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("拉伸距离"); fieldValue: featPanel.f ? (featPanel.f.distance !== undefined ? featPanel.f.distance : 20) : 20; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { distance: v }); } }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("起始偏移"); fieldValue: featPanel.f ? (featPanel.f.startOffset !== undefined ? featPanel.f.startOffset : 0) : 0; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { startOffset: v }); } }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("拔模锥角"); unitText: "°"; fieldValue: featPanel.f ? (featPanel.f.taperDeg !== undefined ? featPanel.f.taperDeg : 0) : 0; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { taperDeg: v }); } }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("薄壁壁厚"); fieldValue: featPanel.f ? (featPanel.f.thinWall !== undefined ? featPanel.f.thinWall : 0) : 0; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { thinWall: v }); } }
                    CheckBox {
                        id: symCheck; text: qsTr("双向对称拉伸（Symmetric）"); checked: Boolean(featPanel.f && featPanel.f.symmetric)
                        contentItem: Label { text: symCheck.text; color: panel.cadRoot.cText; font.pixelSize: 11; leftPadding: symCheck.indicator.width + symCheck.spacing; verticalAlignment: Text.AlignVCenter }
                        onToggled: if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { symmetric: checked })
                    }
                }

                // Revolve Inspector
                ColumnLayout {
                    visible: featPanel.fType === "revolve"; Layout.fillWidth: true; spacing: 6
                    RowLayout {
                        Layout.fillWidth: true; Label { text: qsTr("旋转轴"); color: panel.cadRoot.cMuted; font.pixelSize: 11; Layout.preferredWidth: 74 }
                        Repeater { model: ["Z", "X", "Y"]; delegate: SolidCraftChipBtn { required property string modelData; cadRoot: panel.cadRoot; implicitHeight: 24; text: modelData; selected: (featPanel.f ? (featPanel.f.axis || "Z") : "Z") === modelData; onClicked: if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { axis: modelData }) } }
                    }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("旋转角度"); unitText: "°"; fieldValue: featPanel.f ? (featPanel.f.angleDeg !== undefined ? featPanel.f.angleDeg : 360) : 360; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { angleDeg: v }); } }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("轴心偏移"); fieldValue: featPanel.f ? (featPanel.f.axisOffset !== undefined ? featPanel.f.axisOffset : 0) : 0; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { axisOffset: v }); } }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("细分段数"); unitText: qsTr("段"); fieldValue: featPanel.f ? (featPanel.f.segments !== undefined ? featPanel.f.segments : 28) : 28; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { segments: v }); } }
                }

                // Primitives Inspector
                ColumnLayout {
                    visible: featPanel.fType === "box"; Layout.fillWidth: true; spacing: 6
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("长度 W"); fieldValue: featPanel.f ? featPanel.f.w : 40; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { w: v }); } }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("宽度 D"); fieldValue: featPanel.f ? featPanel.f.d : 30; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { d: v }); } }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("高度 H"); fieldValue: featPanel.f ? featPanel.f.h : 20; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { h: v }); } }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("中心 X"); fieldValue: featPanel.f ? (featPanel.f.cx || 0) : 0; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { cx: v }); } }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("中心 Y"); fieldValue: featPanel.f ? (featPanel.f.cy || 0) : 0; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { cy: v }); } }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("中心 Z"); fieldValue: featPanel.f ? (featPanel.f.cz || 0) : 0; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { cz: v }); } }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("预倒角"); fieldValue: featPanel.f ? (featPanel.f.chamfer || 0) : 0; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { chamfer: v }); } }
                }
                ColumnLayout {
                    visible: featPanel.fType === "cylinder"; Layout.fillWidth: true; spacing: 6
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("外半径 R"); fieldValue: featPanel.f ? (featPanel.f.radius || 16) : 16; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { radius: v }); } }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("内孔半径"); fieldValue: featPanel.f ? (featPanel.f.innerRadius || 0) : 0; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { innerRadius: v }); } }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("高度 H"); fieldValue: featPanel.f ? (featPanel.f.height || 30) : 30; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { height: v }); } }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("中心 X"); fieldValue: featPanel.f ? (featPanel.f.cx || 0) : 0; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { cx: v }); } }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("中心 Y"); fieldValue: featPanel.f ? (featPanel.f.cy || 0) : 0; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { cy: v }); } }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("中心 Z"); fieldValue: featPanel.f ? (featPanel.f.cz || 15) : 15; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { cz: v }); } }
                }
                ColumnLayout {
                    visible: featPanel.fType === "sphere"; Layout.fillWidth: true; spacing: 6
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("球半径 R"); fieldValue: featPanel.f ? (featPanel.f.radius || 18) : 18; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { radius: v }); } }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("中心 Z"); fieldValue: featPanel.f ? (featPanel.f.cz || 18) : 18; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { cz: v }); } }
                }
                ColumnLayout {
                    visible: featPanel.fType === "cone"; Layout.fillWidth: true; spacing: 6
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("底圆半径"); fieldValue: featPanel.f ? (featPanel.f.bottomR || 20) : 20; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { bottomR: v }); } }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("顶圆半径"); fieldValue: featPanel.f ? (featPanel.f.topR !== undefined ? featPanel.f.topR : 4) : 4; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { topR: v }); } }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("高度 H"); fieldValue: featPanel.f ? (featPanel.f.height || 30) : 30; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { height: v }); } }
                }
                ColumnLayout {
                    visible: featPanel.fType === "torus"; Layout.fillWidth: true; spacing: 6
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("主环半径"); fieldValue: featPanel.f ? (featPanel.f.majorR || 24) : 24; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { majorR: v }); } }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("管截面半径"); fieldValue: featPanel.f ? (featPanel.f.minorR || 7) : 7; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { minorR: v }); } }
                }

                // Hole Inspector
                ColumnLayout {
                    visible: featPanel.fType === "hole"; Layout.fillWidth: true; spacing: 6
                    RowLayout {
                        Layout.fillWidth: true; Label { text: qsTr("孔类型"); color: panel.cadRoot.cMuted; font.pixelSize: 11; Layout.preferredWidth: 74 }
                        Repeater { model: [{ id: "through", label: qsTr("通孔") }, { id: "blind", label: qsTr("盲孔") }, { id: "counterbore", label: qsTr("沉头孔") }]; delegate: SolidCraftChipBtn { required property var modelData; cadRoot: panel.cadRoot; implicitHeight: 24; leftPadding: 6; rightPadding: 6; text: modelData.label; selected: (featPanel.f ? (featPanel.f.holeType || "through") : "through") === modelData.id; onClicked: if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { holeType: modelData.id }) } }
                    }
                    RowLayout {
                        Layout.fillWidth: true; Label { text: qsTr("所在面"); color: panel.cadRoot.cMuted; font.pixelSize: 11; Layout.preferredWidth: 74 }
                        Repeater { model: [{ id: "top", label: qsTr("顶") }, { id: "bottom", label: qsTr("底") }, { id: "front", label: qsTr("前") }, { id: "back", label: qsTr("后") }, { id: "left", label: qsTr("左") }, { id: "right", label: qsTr("右") }]; delegate: SolidCraftChipBtn { required property var modelData; cadRoot: panel.cadRoot; implicitHeight: 24; leftPadding: 5; rightPadding: 5; text: modelData.label; selected: (featPanel.f ? (featPanel.f.face || "top") : "top") === modelData.id; onClicked: if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { face: modelData.id }) } }
                    }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("孔径 Ø"); fieldValue: featPanel.f ? (featPanel.f.diameter || 8) : 8; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { diameter: v }); } }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; visible: featPanel.f && featPanel.f.holeType !== "through"; label: qsTr("孔深"); fieldValue: featPanel.f ? (featPanel.f.depth || 10) : 10; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { depth: v }); } }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; visible: featPanel.f && featPanel.f.holeType === "counterbore"; label: qsTr("沉头直径"); fieldValue: featPanel.f ? (featPanel.f.cbDiameter || 14) : 14; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { cbDiameter: v }); } }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; visible: featPanel.f && featPanel.f.holeType === "counterbore"; label: qsTr("沉头深度"); fieldValue: featPanel.f ? (featPanel.f.cbDepth || 3) : 3; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { cbDepth: v }); } }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("定位 X"); fieldValue: featPanel.f ? (featPanel.f.x || 0) : 0; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { x: v }); } }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("定位 Y"); fieldValue: featPanel.f ? (featPanel.f.y || 0) : 0; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { y: v }); } }
                    RowLayout {
                        Layout.fillWidth: true; Label { text: qsTr("孔阵列"); color: panel.cadRoot.cMuted; font.pixelSize: 11; Layout.preferredWidth: 74 }
                        Repeater { model: [{ id: "none", label: qsTr("单孔") }, { id: "circular", label: qsTr("圆周") }, { id: "linear", label: qsTr("线性") }]; delegate: SolidCraftChipBtn { required property var modelData; cadRoot: panel.cadRoot; implicitHeight: 24; leftPadding: 6; rightPadding: 6; text: modelData.label; selected: (featPanel.f ? (featPanel.f.patternMode || "none") : "none") === modelData.id; onClicked: if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { patternMode: modelData.id }) } }
                    }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; visible: featPanel.f && (featPanel.f.patternMode === "circular" || featPanel.f.patternMode === "linear"); label: qsTr("孔数量"); unitText: qsTr("个"); fieldValue: featPanel.f ? (featPanel.f.patternCount || 6) : 6; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { patternCount: v }); } }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; visible: featPanel.f && featPanel.f.patternMode === "circular"; label: qsTr("分布半径"); fieldValue: featPanel.f ? (featPanel.f.patternRadius || 30) : 30; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { patternRadius: v }); } }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; visible: featPanel.f && featPanel.f.patternMode === "linear"; label: qsTr("X 步距"); fieldValue: featPanel.f ? (featPanel.f.patternStepX || 20) : 20; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { patternStepX: v }); } }
                }

                // Shell / Chamfer / Fillet / Pattern / Mirror / Boolean / Transform
                ColumnLayout {
                    visible: featPanel.fType === "shell"; Layout.fillWidth: true; spacing: 6
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("壳体壁厚"); fieldValue: featPanel.f ? (featPanel.f.wallThickness || 2.5) : 2.5; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { wallThickness: v }); } }
                    RowLayout {
                        Layout.fillWidth: true; Label { text: qsTr("敞口面"); color: panel.cadRoot.cMuted; font.pixelSize: 11; Layout.preferredWidth: 74 }
                        Repeater { model: [{ id: "top", label: qsTr("顶面开口") }, { id: "bottom", label: qsTr("底面开口") }, { id: "none", label: qsTr("全封闭空腔") }]; delegate: SolidCraftChipBtn { required property var modelData; cadRoot: panel.cadRoot; implicitHeight: 24; leftPadding: 6; rightPadding: 6; text: modelData.label; selected: (featPanel.f ? (featPanel.f.openFace || "top") : "top") === modelData.id; onClicked: if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { openFace: modelData.id }) } }
                    }
                }
                ColumnLayout {
                    visible: featPanel.fType === "chamfer" || featPanel.fType === "fillet"; Layout.fillWidth: true; spacing: 6
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: featPanel.fType === "fillet" ? qsTr("圆角半径") : qsTr("倒角距离"); fieldValue: featPanel.f ? (featPanel.fType === "fillet" ? (featPanel.f.radius || 2.0) : (featPanel.f.distance || 1.5)) : 1.5; onCommitted: function(v) { if (!featPanel.f) return; panel.cadRoot.updateFeatureField(featPanel.f.id, featPanel.fType === "fillet" ? { radius: v } : { distance: v }); } }
                    RowLayout {
                        Layout.fillWidth: true; Label { text: qsTr("作用范围"); color: panel.cadRoot.cMuted; font.pixelSize: 11; Layout.preferredWidth: 74 }
                        Repeater { model: [{ id: "top", label: qsTr("顶边") }, { id: "bottom", label: qsTr("底边") }, { id: "all_outer", label: qsTr("全部外边") }]; delegate: SolidCraftChipBtn { required property var modelData; cadRoot: panel.cadRoot; implicitHeight: 24; leftPadding: 6; rightPadding: 6; text: modelData.label; selected: (featPanel.f ? (featPanel.f.scope || "top") : "top") === modelData.id; onClicked: if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { scope: modelData.id }) } }
                    }
                }
                ColumnLayout {
                    visible: featPanel.fType === "linear_pattern"; Layout.fillWidth: true; spacing: 6
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("X 数量"); unitText: qsTr("个"); fieldValue: featPanel.f ? (featPanel.f.countX || 2) : 2; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { countX: v }); } }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("X 间距"); fieldValue: featPanel.f ? (featPanel.f.spacingX || 45) : 45; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { spacingX: v }); } }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("Y 数量"); unitText: qsTr("个"); fieldValue: featPanel.f ? (featPanel.f.countY || 1) : 1; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { countY: v }); } }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("Y 间距"); fieldValue: featPanel.f ? (featPanel.f.spacingY || 45) : 45; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { spacingY: v }); } }
                }
                ColumnLayout {
                    visible: featPanel.fType === "circular_pattern"; Layout.fillWidth: true; spacing: 6
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("实例数量"); unitText: qsTr("个"); fieldValue: featPanel.f ? (featPanel.f.count || 4) : 4; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { count: v }); } }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("分布角度"); unitText: "°"; fieldValue: featPanel.f ? (featPanel.f.angleDeg || 360) : 360; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { angleDeg: v }); } }
                }
                ColumnLayout {
                    visible: featPanel.fType === "mirror"; Layout.fillWidth: true; spacing: 6
                    RowLayout {
                        Layout.fillWidth: true; Label { text: qsTr("镜像平面"); color: panel.cadRoot.cMuted; font.pixelSize: 11; Layout.preferredWidth: 74 }
                        Repeater { model: ["YZ", "XZ", "XY"]; delegate: SolidCraftChipBtn { required property string modelData; cadRoot: panel.cadRoot; implicitHeight: 24; text: modelData; selected: (featPanel.f ? (featPanel.f.plane || "YZ") : "YZ") === modelData; onClicked: if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { plane: modelData }) } }
                    }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("平面偏移"); fieldValue: featPanel.f ? (featPanel.f.planeOffset || 0) : 0; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { planeOffset: v }); } }
                }
                ColumnLayout {
                    visible: featPanel.fType === "boolean"; Layout.fillWidth: true; spacing: 6
                    RowLayout {
                        Layout.fillWidth: true; Label { text: qsTr("布尔类型"); color: panel.cadRoot.cMuted; font.pixelSize: 11; Layout.preferredWidth: 74 }
                        Repeater { model: [{ id: "union", label: qsTr("并集") }, { id: "cut", label: qsTr("差集切除") }, { id: "intersect", label: qsTr("交集") }]; delegate: SolidCraftChipBtn { required property var modelData; cadRoot: panel.cadRoot; implicitHeight: 24; text: modelData.label; selected: (featPanel.f ? (featPanel.f.op || "cut") : "cut") === modelData.id; onClicked: if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { op: modelData.id }) } }
                    }
                }
                ColumnLayout {
                    visible: featPanel.fType === "transform"; Layout.fillWidth: true; spacing: 6
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("平移 X"); fieldValue: featPanel.f ? (featPanel.f.tx || 0) : 0; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { tx: v }); } }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("平移 Y"); fieldValue: featPanel.f ? (featPanel.f.ty || 0) : 0; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { ty: v }); } }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("平移 Z"); fieldValue: featPanel.f ? (featPanel.f.tz || 0) : 0; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { tz: v }); } }
                    SolidCraftPropField { cadRoot: panel.cadRoot; cadViewport: panel.cadViewport; label: qsTr("旋转 Z"); unitText: "°"; fieldValue: featPanel.f ? (featPanel.f.rz || 0) : 0; onCommitted: function(v) { if (featPanel.f) panel.cadRoot.updateFeatureField(featPanel.f.id, { rz: v }); } }
                }
            }
        }
    }
}
