import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Rectangle {
    id: panel
    required property var cadRoot
    required property var cadViewport

    color: cadRoot.cPanel
    Rectangle { anchors.top: parent.top; anchors.bottom: parent.bottom; anchors.right: parent.right; width: 1; color: panel.cadRoot.cBorder }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 10
        spacing: 8

        RowLayout {
            Layout.fillWidth: true; spacing: 4
            SolidCraftChipBtn { cadRoot: panel.cadRoot; Layout.fillWidth: true; text: qsTr("结构树"); selected: panel.cadRoot.leftTab === 0; onClicked: panel.cadRoot.leftTab = 0 }
            SolidCraftChipBtn { cadRoot: panel.cadRoot; Layout.fillWidth: true; text: qsTr("参数 fx"); selected: panel.cadRoot.leftTab === 1; onClicked: panel.cadRoot.leftTab = 1 }
            SolidCraftChipBtn { cadRoot: panel.cadRoot; Layout.fillWidth: true; text: qsTr("AI 指令"); selected: panel.cadRoot.leftTab === 2; onClicked: panel.cadRoot.leftTab = 2 }
        }

        // Tab 0: Structure Browser
        ScrollView {
            visible: panel.cadRoot.leftTab === 0
            Layout.fillWidth: true; Layout.fillHeight: true; clip: true; contentWidth: availableWidth

            ColumnLayout {
                width: parent.width; spacing: 10

                Label { text: qsTr("基准面（Planes）"); color: panel.cadRoot.cMuted; font.pixelSize: 11; font.bold: true }
                Repeater {
                    model: [
                        { label: qsTr("XY 基准面（Z = 0）"), plane: "XY", preset: "top" },
                        { label: qsTr("XZ 正视基准面（Y = 0）"), plane: "XZ", preset: "front" },
                        { label: qsTr("YZ 右视基准面（X = 0）"), plane: "YZ", preset: "right" }
                    ]
                    delegate: Rectangle {
                        required property var modelData
                        Layout.fillWidth: true; height: 28; radius: 6
                        color: panel.cadRoot.cPanelAlt; border.color: panel.cadRoot.cBorder
                        RowLayout {
                            anchors.fill: parent; anchors.margins: 6
                            Label { text: modelData.label; color: panel.cadRoot.cText; font.pixelSize: 11; Layout.fillWidth: true; elide: Text.ElideRight }
                            Label { text: qsTr("正视"); color: panel.cadRoot.cAccent; font.pixelSize: 10 }
                        }
                        MouseArea { anchors.fill: parent; onClicked: panel.cadViewport.setCameraPreset(modelData.preset) }
                    }
                }

                Label { text: qsTr("草图列表（") + (panel.cadViewport.evaluatedSketches ? panel.cadViewport.evaluatedSketches.length : 0) + "）"; color: panel.cadRoot.cMuted; font.pixelSize: 11; font.bold: true }
                Repeater {
                    model: panel.cadViewport.evaluatedSketches || []
                    delegate: Rectangle {
                        required property var modelData
                        Layout.fillWidth: true; height: 34; radius: 7
                        color: panel.cadRoot.selectedFeatureId === modelData.id ? panel.cadRoot.cAccentBg : panel.cadRoot.cPanelAlt
                        border.color: panel.cadRoot.selectedFeatureId === modelData.id ? panel.cadRoot.cAccentBorder : panel.cadRoot.cBorder
                        RowLayout {
                            anchors.fill: parent; anchors.margins: 6; spacing: 6
                            Rectangle { width: 8; height: 8; radius: 4; color: "#0ea5e9" }
                            Label { text: modelData.name + " (" + modelData.plane + ")"; color: panel.cadRoot.cText; font.pixelSize: 11; elide: Text.ElideRight; Layout.fillWidth: true }
                            SolidCraftChipBtn {
                                cadRoot: panel.cadRoot; implicitHeight: 22; leftPadding: 6; rightPadding: 6; text: qsTr("编辑")
                                onClicked: {
                                    panel.cadRoot.selectedFeatureId = modelData.id;
                                    panel.cadViewport.selectedFeatureId = modelData.id;
                                    panel.cadViewport.activeSketchId = modelData.id;
                                    panel.cadViewport.sketchMode = true;
                                }
                            }
                        }
                        MouseArea {
                            anchors.fill: parent; z: -1
                            onClicked: { panel.cadRoot.selectedFeatureId = modelData.id; panel.cadViewport.selectedFeatureId = modelData.id; }
                        }
                    }
                }

                Label { text: qsTr("实体列表（") + (panel.cadViewport.evaluatedBodies ? panel.cadViewport.evaluatedBodies.length : 0) + "）"; color: panel.cadRoot.cMuted; font.pixelSize: 11; font.bold: true }
                Repeater {
                    model: panel.cadViewport.evaluatedBodies || []
                    delegate: Rectangle {
                        required property var modelData
                        Layout.fillWidth: true; height: 44; radius: 8
                        color: panel.cadViewport.selectedBodyId === modelData.id ? panel.cadRoot.cAccentBg : panel.cadRoot.cPanelAlt
                        border.color: panel.cadViewport.selectedBodyId === modelData.id ? panel.cadRoot.cAccentBorder : panel.cadRoot.cBorder
                        RowLayout {
                            anchors.fill: parent; anchors.margins: 7; spacing: 6
                            Rectangle { width: 14; height: 14; radius: 4; color: modelData.color; border.color: panel.cadRoot.cBorder }
                            ColumnLayout {
                                Layout.fillWidth: true; spacing: 1
                                Label { text: modelData.name; color: panel.cadRoot.cText; font.pixelSize: 11; font.bold: true; elide: Text.ElideRight; Layout.fillWidth: true }
                                Label { text: Number(modelData.volumeCm3 || 0).toFixed(2) + " cm³ · " + Number(modelData.massGrams || 0).toFixed(1) + " g"; color: panel.cadRoot.cMuted; font.pixelSize: 10 }
                            }
                            SolidCraftChipBtn {
                                cadRoot: panel.cadRoot; implicitHeight: 22; leftPadding: 6; rightPadding: 6
                                text: modelData.visible ? qsTr("显示") : qsTr("隐藏"); selected: !modelData.visible
                                onClicked: panel.cadRoot.toggleBodyVisibility(modelData.id)
                            }
                        }
                        MouseArea {
                            anchors.fill: parent; z: -1
                            onClicked: {
                                panel.cadViewport.selectedBodyId = modelData.id;
                                if (modelData.featureId) {
                                    panel.cadRoot.selectedFeatureId = modelData.featureId;
                                    panel.cadViewport.selectedFeatureId = modelData.featureId;
                                }
                            }
                        }
                    }
                }
            }
        }

        // Tab 1: Parametric Variables Table (fx)
        ColumnLayout {
            visible: panel.cadRoot.leftTab === 1
            Layout.fillWidth: true; Layout.fillHeight: true; spacing: 8

            Label {
                text: qsTr("在特征属性输入框中可直接引用参数表达式，例如 outer_d / 2")
                color: panel.cadRoot.cMuted; font.pixelSize: 10; wrapMode: Text.WordWrap; Layout.fillWidth: true
            }

            ScrollView {
                Layout.fillWidth: true; Layout.fillHeight: true; clip: true; contentWidth: availableWidth
                ColumnLayout {
                    width: parent.width; spacing: 6
                    Repeater {
                        model: panel.cadRoot.cadDoc && panel.cadRoot.cadDoc.parameters ? Object.keys(panel.cadRoot.cadDoc.parameters).sort() : []
                        delegate: RowLayout {
                            required property string modelData
                            Layout.fillWidth: true; spacing: 4
                            Label { text: modelData; color: panel.cadRoot.cAccent; font.pixelSize: 11; font.bold: true; Layout.preferredWidth: 86; elide: Text.ElideRight }
                            TextField {
                                id: paramEdit
                                Layout.fillWidth: true; implicitHeight: 26; font.pixelSize: 11; color: panel.cadRoot.cText; selectByMouse: true
                                text: String(panel.cadRoot.cadDoc.parameters[modelData])
                                background: Rectangle { radius: 6; color: panel.cadRoot.cInput; border.color: paramEdit.activeFocus ? panel.cadRoot.cAccent : panel.cadRoot.cBorder }
                                onEditingFinished: panel.cadRoot.setParameter(modelData, text)
                                onAccepted: panel.cadRoot.setParameter(modelData, text)
                            }
                            SolidCraftChipBtn { cadRoot: panel.cadRoot; implicitHeight: 26; leftPadding: 6; rightPadding: 6; text: "×"; onClicked: panel.cadRoot.removeParameter(modelData) }
                        }
                    }
                }
            }

            Rectangle { Layout.fillWidth: true; height: 1; color: panel.cadRoot.cBorder }
            Label { text: qsTr("新增参数"); color: panel.cadRoot.cMuted; font.pixelSize: 11; font.bold: true }
            RowLayout {
                Layout.fillWidth: true; spacing: 4
                TextField {
                    id: newParamKeyField
                    Layout.fillWidth: true; implicitHeight: 26; placeholderText: qsTr("参数名"); font.pixelSize: 11; color: panel.cadRoot.cText
                    text: panel.cadRoot.newParamName
                    onTextChanged: panel.cadRoot.newParamName = text
                    background: Rectangle { radius: 6; color: panel.cadRoot.cInput; border.color: newParamKeyField.activeFocus ? panel.cadRoot.cAccent : panel.cadRoot.cBorder }
                }
                TextField {
                    id: newParamValField
                    Layout.preferredWidth: 64; implicitHeight: 26; placeholderText: qsTr("数值"); font.pixelSize: 11; color: panel.cadRoot.cText
                    text: panel.cadRoot.newParamValue
                    onTextChanged: panel.cadRoot.newParamValue = text
                    background: Rectangle { radius: 6; color: panel.cadRoot.cInput; border.color: newParamValField.activeFocus ? panel.cadRoot.cAccent : panel.cadRoot.cBorder }
                }
                SolidCraftChipBtn {
                    cadRoot: panel.cadRoot; accent: true; implicitHeight: 26; text: qsTr("添加")
                    onClicked: {
                        if (/^[A-Za-z_][A-Za-z0-9_]*$/.test(panel.cadRoot.newParamName.trim())) {
                            panel.cadRoot.setParameter(panel.cadRoot.newParamName.trim(), panel.cadRoot.newParamValue);
                            panel.cadRoot.newParamName = "";
                        } else {
                            panel.cadRoot.notifyRequested(qsTr("参数名需以字母或下划线开头"));
                        }
                    }
                }
            }
        }

        // Tab 2: Declarative JSON Command Automation
        ColumnLayout {
            visible: panel.cadRoot.leftTab === 2
            Layout.fillWidth: true; Layout.fillHeight: true; spacing: 6

            RowLayout {
                Layout.fillWidth: true; spacing: 4
                SolidCraftChipBtn { cadRoot: panel.cadRoot; Layout.fillWidth: true; text: qsTr("改参数"); onClicked: panel.cadRoot.aiCmdText = JSON.stringify([{ op: "set_param", name: "bolt_count", value: 8 }, { op: "set_param", name: "outer_d", value: 112 }], null, 2) }
                SolidCraftChipBtn { cadRoot: panel.cadRoot; Layout.fillWidth: true; text: qsTr("加通孔"); onClicked: panel.cadRoot.aiCmdText = JSON.stringify({ op: "add_feature", feature: { type: "hole", name: qsTr("AI定位孔"), holeType: "through", face: "top", diameter: 10, x: 0, y: 0 } }, null, 2) }
                SolidCraftChipBtn { cadRoot: panel.cadRoot; Layout.fillWidth: true; text: qsTr("查指标"); onClicked: panel.cadRoot.aiCmdText = JSON.stringify([{ op: "get_metrics" }, { op: "list_features" }], null, 2) }
            }

            ScrollView {
                Layout.fillWidth: true; Layout.fillHeight: true; clip: true
                TextArea {
                    id: cmdInput
                    text: panel.cadRoot.aiCmdText; font.family: "Menlo"; font.pixelSize: 11; color: panel.cadRoot.cText
                    wrapMode: TextEdit.Wrap; selectByMouse: true
                    onTextChanged: panel.cadRoot.aiCmdText = text
                    background: Rectangle { radius: 8; color: panel.cadRoot.cInput; border.color: cmdInput.activeFocus ? panel.cadRoot.cAccent : panel.cadRoot.cBorder }
                }
            }

            SolidCraftChipBtn {
                cadRoot: panel.cadRoot; Layout.fillWidth: true; accent: true; text: qsTr("执行声明式 JSON 指令")
                onClicked: panel.cadRoot.runAiJsonCommand()
            }

            ScrollView {
                visible: panel.cadRoot.aiCmdOutput.length > 0
                Layout.fillWidth: true; Layout.preferredHeight: 130; clip: true
                TextArea {
                    readOnly: true; text: panel.cadRoot.aiCmdOutput; font.family: "Menlo"; font.pixelSize: 10
                    color: panel.cadRoot.cMuted; wrapMode: TextEdit.Wrap
                    background: Rectangle { radius: 8; color: panel.cadRoot.cPanelAlt; border.color: panel.cadRoot.cBorder }
                }
            }
        }
    }
}
