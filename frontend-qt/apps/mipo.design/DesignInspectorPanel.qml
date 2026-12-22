import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Rectangle {
    id: panel
    required property var studio

    color: studio.cPanel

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
            spacing: 10
            readonly property var cur: panel.studio.selectedLayer()

            Label { text: qsTr("属性检查器"); color: panel.studio.cText; font.bold: true; font.pixelSize: 14 }

            Label {
                visible: parent.cur === null
                text: qsTr("画板设置 (") + panel.studio.artboardW + " × " + panel.studio.artboardH + ")"
                color: panel.studio.cMuted; font.pixelSize: 12; wrapMode: Text.WordWrap; Layout.fillWidth: true
            }

            RowLayout {
                visible: parent.cur === null
                Layout.fillWidth: true
                Label { text: qsTr("背景"); color: panel.studio.cMuted; font.pixelSize: 12; Layout.preferredWidth: 48 }
                Repeater {
                    model: ["#ffffff", "#f8fafc", "#fffbeb", "#0f172a", "#1e293b"]
                    delegate: Rectangle {
                        required property string modelData
                        width: 22; height: 22; radius: 6
                        color: modelData
                        border.color: String(panel.studio.artboardBg) === modelData ? panel.studio.cAccent : panel.studio.cBorder
                        border.width: String(panel.studio.artboardBg) === modelData ? 2 : 1
                        MouseArea { anchors.fill: parent; onClicked: panel.studio.setArtboardBackground(modelData) }
                    }
                }
            }

            ColumnLayout {
                id: propForm
                visible: parent.cur !== null
                Layout.fillWidth: true
                spacing: 8
                readonly property var item: parent.cur

                Label { text: qsTr("名称"); color: panel.studio.cMuted; font.pixelSize: 11 }
                TextField {
                    Layout.fillWidth: true; implicitHeight: 32; color: panel.studio.cText; font.pixelSize: 12
                    text: propForm.item ? propForm.item.name : ""
                    onEditingFinished: panel.studio.updateSelected({name: text})
                    background: Rectangle { radius: 8; color: panel.studio.cPanelAlt; border.width: 1; border.color: parent.activeFocus ? panel.studio.cAccent : panel.studio.cBorder }
                }

                GridLayout {
                    Layout.fillWidth: true; columns: 2; columnSpacing: 8; rowSpacing: 6
                    Label { text: "X"; color: panel.studio.cMuted; font.pixelSize: 11 }
                    Label { text: "Y"; color: panel.studio.cMuted; font.pixelSize: 11 }
                    SpinBox { from: -500; to: 3000; editable: true; value: propForm.item ? propForm.item.x : 0; onValueModified: panel.studio.updateSelected({x: value}) }
                    SpinBox { from: -500; to: 3000; editable: true; value: propForm.item ? propForm.item.y : 0; onValueModified: panel.studio.updateSelected({y: value}) }
                    Label { text: qsTr("宽 W"); color: panel.studio.cMuted; font.pixelSize: 11 }
                    Label { text: qsTr("高 H"); color: panel.studio.cMuted; font.pixelSize: 11 }
                    SpinBox { from: 10; to: 3000; editable: true; value: propForm.item ? propForm.item.w : 100; onValueModified: panel.studio.updateSelected({w: value}) }
                    SpinBox { from: 4; to: 3000; editable: true; value: propForm.item ? propForm.item.h : 100; onValueModified: panel.studio.updateSelected({h: value}) }
                }

                RowLayout {
                    Layout.fillWidth: true
                    Label { text: qsTr("圆角"); color: panel.studio.cMuted; font.pixelSize: 11; Layout.preferredWidth: 42 }
                    Slider { Layout.fillWidth: true; from: 0; to: 100; stepSize: 1; value: propForm.item ? (propForm.item.radius || 0) : 0; onMoved: panel.studio.updateSelected({radius: Math.round(value)}, false) }
                    Label { text: propForm.item ? String(propForm.item.radius || 0) : "0"; color: panel.studio.cText; font.pixelSize: 11; Layout.preferredWidth: 26 }
                }

                RowLayout {
                    Layout.fillWidth: true
                    Label { text: qsTr("透明"); color: panel.studio.cMuted; font.pixelSize: 11; Layout.preferredWidth: 42 }
                    Slider { Layout.fillWidth: true; from: 10; to: 100; stepSize: 5; value: propForm.item ? Math.round((propForm.item.opacity || 1) * 100) : 100; onMoved: panel.studio.updateSelected({opacity: value / 100.0}, false) }
                    Label { text: propForm.item ? Math.round((propForm.item.opacity || 1) * 100) + "%" : "100%"; color: panel.studio.cText; font.pixelSize: 11; Layout.preferredWidth: 34 }
                }

                Label { text: qsTr("对齐画板"); color: panel.studio.cMuted; font.pixelSize: 11 }
                RowLayout {
                    Layout.fillWidth: true; spacing: 4
                    Repeater {
                        model: [
                            { m: "left", l: qsTr("左") }, { m: "centerH", l: qsTr("中") }, { m: "right", l: qsTr("右") },
                            { m: "top", l: qsTr("顶") }, { m: "centerV", l: qsTr("垂") }, { m: "bottom", l: qsTr("底") }
                        ]
                        delegate: DesignButton {
                            required property var modelData
                            Layout.fillWidth: true; implicitHeight: 26; leftPadding: 0; rightPadding: 0
                            text: modelData.l; onClicked: panel.studio.alignSelected(modelData.m)
                        }
                    }
                }

                Label { text: qsTr("填充颜色"); color: panel.studio.cMuted; font.pixelSize: 11 }
                Flow {
                    Layout.fillWidth: true; spacing: 6
                    Repeater {
                        model: ["#ffffff", "#f8fafc", "#fef3c7", "#d97706", "#2563eb", "#16a34a", "#dc2626", "#0f172a", "transparent"]
                        delegate: Rectangle {
                            required property string modelData
                            width: 22; height: 22; radius: 6
                            color: modelData === "transparent" ? "#e2e8f0" : modelData
                            border.color: (propForm.item && propForm.item.fill === modelData) ? panel.studio.cAccent : panel.studio.cBorder
                            border.width: (propForm.item && propForm.item.fill === modelData) ? 2 : 1
                            Label { anchors.centerIn: parent; visible: modelData === "transparent"; text: "×"; font.pixelSize: 11; color: "#475569" }
                            MouseArea { anchors.fill: parent; onClicked: panel.studio.updateSelected({fill: modelData}) }
                        }
                    }
                }

                Label { text: qsTr("描边颜色与线宽"); color: panel.studio.cMuted; font.pixelSize: 11 }
                Flow {
                    Layout.fillWidth: true; spacing: 6
                    Repeater {
                        model: ["transparent", "#cbd5e1", "#64748b", "#d97706", "#2563eb", "#16a34a", "#dc2626", "#0f172a"]
                        delegate: Rectangle {
                            required property string modelData
                            width: 22; height: 22; radius: 6
                            color: modelData === "transparent" ? "#e2e8f0" : modelData
                            border.color: (propForm.item && propForm.item.stroke === modelData) ? panel.studio.cAccent : panel.studio.cBorder
                            border.width: (propForm.item && propForm.item.stroke === modelData) ? 2 : 1
                            Label { anchors.centerIn: parent; visible: modelData === "transparent"; text: "×"; font.pixelSize: 11; color: "#475569" }
                            MouseArea { anchors.fill: parent; onClicked: panel.studio.updateSelected({stroke: modelData, strokeWidth: modelData === "transparent" ? 0 : Math.max(1, propForm.item ? propForm.item.strokeWidth : 1)}) }
                        }
                    }
                }

                Label { text: qsTr("文本内容（卡片/按钮/文本有效）"); color: panel.studio.cMuted; font.pixelSize: 11 }
                TextArea {
                    Layout.fillWidth: true; Layout.preferredHeight: 72; wrapMode: TextEdit.Wrap
                    color: panel.studio.cText; font.pixelSize: 12; padding: 8
                    text: propForm.item ? (propForm.item.text || "") : ""
                    onTextChanged: { if (activeFocus) panel.studio.updateSelected({text: text}, false); }
                    background: Rectangle { radius: 8; color: panel.studio.cPanelAlt; border.width: 1; border.color: parent.activeFocus ? panel.studio.cAccent : panel.studio.cBorder }
                }

                RowLayout {
                    Layout.fillWidth: true
                    Label { text: qsTr("字号"); color: panel.studio.cMuted; font.pixelSize: 11; Layout.preferredWidth: 42 }
                    SpinBox { from: 10; to: 72; value: propForm.item ? (propForm.item.fontSize || 15) : 15; onValueModified: panel.studio.updateSelected({fontSize: value}) }
                }
            }
        }
    }
}
