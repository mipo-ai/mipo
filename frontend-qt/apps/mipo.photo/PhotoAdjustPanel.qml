import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Rectangle {
    id: panel
    required property var studio

    color: panel.studio.cPanel

    Rectangle {
        anchors.top: parent.top; anchors.bottom: parent.bottom; anchors.left: parent.left
        width: 1; color: panel.studio.cBorder
    }

    ScrollView {
        anchors.fill: parent
        anchors.margins: 12
        contentWidth: availableWidth
        clip: true

        ColumnLayout {
            width: parent.width
            spacing: 12

            Label { text: qsTr("光影调色"); color: panel.studio.cText; font.bold: true; font.pixelSize: 14 }

            ColumnLayout {
                Layout.fillWidth: true; spacing: 2
                RowLayout { Label { text: qsTr("亮度"); color: panel.studio.cMuted; font.pixelSize: 11; Layout.fillWidth: true } Label { text: String(panel.studio.adjBrightness); color: panel.studio.cText; font.pixelSize: 11 } }
                Slider { Layout.fillWidth: true; from: -80; to: 80; stepSize: 2; value: panel.studio.adjBrightness; onPressedChanged: if (pressed) panel.studio.pushHistory(); onMoved: { panel.studio.adjBrightness = Math.round(value); panel.studio.repaintCanvas(); } }
            }

            ColumnLayout {
                Layout.fillWidth: true; spacing: 2
                RowLayout { Label { text: qsTr("对比度"); color: panel.studio.cMuted; font.pixelSize: 11; Layout.fillWidth: true } Label { text: String(panel.studio.adjContrast); color: panel.studio.cText; font.pixelSize: 11 } }
                Slider { Layout.fillWidth: true; from: -80; to: 80; stepSize: 2; value: panel.studio.adjContrast; onPressedChanged: if (pressed) panel.studio.pushHistory(); onMoved: { panel.studio.adjContrast = Math.round(value); panel.studio.repaintCanvas(); } }
            }

            ColumnLayout {
                Layout.fillWidth: true; spacing: 2
                RowLayout { Label { text: qsTr("饱和度"); color: panel.studio.cMuted; font.pixelSize: 11; Layout.fillWidth: true } Label { text: String(panel.studio.adjSaturation); color: panel.studio.cText; font.pixelSize: 11 } }
                Slider { Layout.fillWidth: true; from: -100; to: 100; stepSize: 5; value: panel.studio.adjSaturation; onPressedChanged: if (pressed) panel.studio.pushHistory(); onMoved: { panel.studio.adjSaturation = Math.round(value); panel.studio.repaintCanvas(); } }
            }

            ColumnLayout {
                Layout.fillWidth: true; spacing: 2
                RowLayout { Label { text: qsTr("暖色调"); color: panel.studio.cMuted; font.pixelSize: 11; Layout.fillWidth: true } Label { text: String(panel.studio.adjWarmth); color: panel.studio.cText; font.pixelSize: 11 } }
                Slider { Layout.fillWidth: true; from: -50; to: 50; stepSize: 2; value: panel.studio.adjWarmth; onPressedChanged: if (pressed) panel.studio.pushHistory(); onMoved: { panel.studio.adjWarmth = Math.round(value); panel.studio.repaintCanvas(); } }
            }

            Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: panel.studio.cBorder }

            Label { text: qsTr("创意滤镜"); color: panel.studio.cText; font.bold: true; font.pixelSize: 14 }
            GridLayout {
                Layout.fillWidth: true; columns: 3; columnSpacing: 6; rowSpacing: 6
                Repeater {
                    model: [
                        {id: "none", label: qsTr("原图")}, {id: "vivid", label: qsTr("鲜明")},
                        {id: "grayscale", label: qsTr("黑白")}, {id: "sepia", label: qsTr("复古")},
                        {id: "cool", label: qsTr("冷调")}, {id: "invert", label: qsTr("反色")}
                    ]
                    delegate: PhotoButton {
                        required property var modelData
                        Layout.fillWidth: true; implicitHeight: 30
                        text: modelData.label; highlighted: panel.studio.filterPreset === modelData.id
                        onClicked: {
                            panel.studio.pushHistory();
                            panel.studio.filterPreset = modelData.id;
                            panel.studio.repaintCanvas();
                        }
                    }
                }
            }

            Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: panel.studio.cBorder }

            Label { text: qsTr("一键去背景"); color: panel.studio.cText; font.bold: true; font.pixelSize: 14 }
            RowLayout {
                Layout.fillWidth: true; spacing: 6
                PhotoButton {
                    Layout.fillWidth: true
                    text: panel.studio.removeBgEnabled ? qsTr("已开启去背景") : qsTr("去除白色背景")
                    highlighted: panel.studio.removeBgEnabled
                    onClicked: {
                        panel.studio.pushHistory();
                        if (!panel.studio.removeBgEnabled) {
                            panel.studio.removeBgR = 255; panel.studio.removeBgG = 255; panel.studio.removeBgB = 255;
                        }
                        panel.studio.removeBgEnabled = !panel.studio.removeBgEnabled;
                        panel.studio.repaintCanvas();
                    }
                }
                PhotoButton {
                    text: panel.studio.toolMode === "eyedropper" ? qsTr("点击画面") : qsTr("吸管选色")
                    highlighted: panel.studio.toolMode === "eyedropper"
                    onClicked: panel.studio.toolMode = (panel.studio.toolMode === "eyedropper" ? "view" : "eyedropper")
                }
            }
            RowLayout {
                Layout.fillWidth: true
                Label { text: qsTr("容差"); color: panel.studio.cMuted; font.pixelSize: 11 }
                Slider { Layout.fillWidth: true; from: 10; to: 120; stepSize: 2; value: panel.studio.removeBgTolerance; onMoved: { panel.studio.removeBgTolerance = Math.round(value); if (panel.studio.removeBgEnabled) panel.studio.repaintCanvas(); } }
                Label { text: String(panel.studio.removeBgTolerance); color: panel.studio.cText; font.pixelSize: 11; Layout.preferredWidth: 26 }
            }

            Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: panel.studio.cBorder }

            Label { text: qsTr("文字水印与画笔"); color: panel.studio.cText; font.bold: true; font.pixelSize: 14 }
            CheckBox {
                text: qsTr("启用文字水印")
                checked: panel.studio.watermarkEnabled
                onToggled: {
                    panel.studio.pushHistory();
                    panel.studio.watermarkEnabled = checked;
                    panel.studio.repaintCanvas();
                }
            }
            TextField {
                id: watermarkInput
                Layout.fillWidth: true; implicitHeight: 34; leftPadding: 10; rightPadding: 10
                font.pixelSize: 12; color: panel.studio.cText; placeholderTextColor: panel.studio.cMuted
                enabled: panel.studio.watermarkEnabled
                text: panel.studio.watermarkText
                placeholderText: qsTr("输入文字水印内容…")
                background: Rectangle {
                    radius: 8; color: panel.studio.cPanelAlt; border.width: 1
                    border.color: watermarkInput.activeFocus ? panel.studio.cAccent : panel.studio.cBorder
                }
                onTextChanged: {
                    panel.studio.watermarkText = text;
                    if (panel.studio.watermarkEnabled) panel.studio.repaintCanvas();
                }
            }
            RowLayout {
                Layout.fillWidth: true
                Label { text: qsTr("画笔颜色"); color: panel.studio.cMuted; font.pixelSize: 11 }
                Repeater {
                    model: ["#ef4444", "#f59e0b", "#10b981", "#3b82f6", "#ffffff", "#0f172a"]
                    delegate: Rectangle {
                        required property string modelData
                        width: 20; height: 20; radius: 10; color: modelData
                        border.color: String(panel.studio.brushColor) === modelData ? panel.studio.cAccent : panel.studio.cBorder
                        border.width: String(panel.studio.brushColor) === modelData ? 2 : 1
                        MouseArea { anchors.fill: parent; onClicked: { panel.studio.brushColor = modelData; panel.studio.watermarkColor = modelData; if (panel.studio.watermarkEnabled) panel.studio.repaintCanvas(); } }
                    }
                }
            }
            RowLayout {
                Layout.fillWidth: true
                Label { text: qsTr("画笔粗细"); color: panel.studio.cMuted; font.pixelSize: 11; Layout.preferredWidth: 48 }
                Slider { Layout.fillWidth: true; from: 1; to: 20; stepSize: 1; value: panel.studio.brushSize; onMoved: panel.studio.brushSize = Math.round(value) }
                Label { text: panel.studio.brushSize + "px"; color: panel.studio.cText; font.pixelSize: 11; Layout.preferredWidth: 32 }
            }
            RowLayout {
                visible: panel.studio.watermarkEnabled
                Layout.fillWidth: true
                Label { text: qsTr("水印字号"); color: panel.studio.cMuted; font.pixelSize: 11; Layout.preferredWidth: 48 }
                Slider { Layout.fillWidth: true; from: 14; to: 64; stepSize: 2; value: panel.studio.watermarkSize; onMoved: { panel.studio.watermarkSize = Math.round(value); panel.studio.repaintCanvas(); } }
                Label { text: String(panel.studio.watermarkSize); color: panel.studio.cText; font.pixelSize: 11; Layout.preferredWidth: 32 }
            }
            RowLayout {
                visible: panel.studio.watermarkEnabled
                Layout.fillWidth: true; spacing: 4
                Label { text: qsTr("位置"); color: panel.studio.cMuted; font.pixelSize: 11 }
                Repeater {
                    model: [{ l: qsTr("左上"), x: 0.06, y: 0.12 }, { l: qsTr("居中"), x: 0.36, y: 0.52 }, { l: qsTr("左下"), x: 0.06, y: 0.88 }, { l: qsTr("右下"), x: 0.68, y: 0.88 }]
                    delegate: PhotoButton {
                        required property var modelData
                        Layout.fillWidth: true; implicitHeight: 26; leftPadding: 4; rightPadding: 4
                        text: modelData.l
                        onClicked: { panel.studio.watermarkX = modelData.x; panel.studio.watermarkY = modelData.y; panel.studio.repaintCanvas(); }
                    }
                }
            }
            PhotoButton {
                visible: panel.studio.strokes.length > 0
                Layout.fillWidth: true; variant: "danger"
                text: qsTr("清空画笔标注 (") + panel.studio.strokes.length + ")"
                onClicked: {
                    panel.studio.pushHistory();
                    panel.studio.strokes = [];
                    panel.studio.repaintCanvas();
                }
            }
        }
    }
}
