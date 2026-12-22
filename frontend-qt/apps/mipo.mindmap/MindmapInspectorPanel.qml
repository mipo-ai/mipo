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

    ColumnLayout {
        id: nodeInspectorCol
        anchors.fill: parent
        anchors.margins: 12
        spacing: 10
        readonly property var curEntry: {
            var _n = panel.studio.layoutNodes.length;
            var _id = panel.studio.selectedNodeId;
            return panel.studio.selectedEntry();
        }

        Label { text: qsTr("节点属性与大纲"); color: panel.studio.cText; font.bold: true; font.pixelSize: 14 }

        Label { text: qsTr("节点文本"); color: panel.studio.cMuted; font.pixelSize: 11 }
        TextField {
            id: nodeTextField
            Layout.fillWidth: true; implicitHeight: 34; leftPadding: 10; rightPadding: 10
            font.pixelSize: 12; color: panel.studio.cText; placeholderTextColor: panel.studio.cMuted
            text: nodeInspectorCol.curEntry ? (nodeInspectorCol.curEntry.node.text || "") : ""
            background: Rectangle {
                radius: 8; color: panel.studio.cPanelAlt; border.width: 1
                border.color: nodeTextField.activeFocus ? panel.studio.cAccent : panel.studio.cBorder
            }
            onEditingFinished: panel.studio.updateSelectedNodeField("text", text)
        }

        Label { text: qsTr("状态标签"); color: panel.studio.cMuted; font.pixelSize: 11 }
        RowLayout {
            Layout.fillWidth: true
            spacing: 4
            Repeater {
                model: ["", qsTr("核心"), qsTr("进行中"), qsTr("已完成"), qsTr("优先")]
                delegate: MindButton {
                    required property string modelData
                    text: modelData === "" ? qsTr("无") : modelData
                    implicitHeight: 26; leftPadding: 8; rightPadding: 8
                    highlighted: nodeInspectorCol.curEntry && nodeInspectorCol.curEntry.node.tag === modelData
                    onClicked: panel.studio.updateSelectedNodeField("tag", modelData)
                }
            }
        }

        Label { text: qsTr("分支颜色"); color: panel.studio.cMuted; font.pixelSize: 11 }
        Flow {
            Layout.fillWidth: true
            spacing: 6
            Repeater {
                model: ["", "#d97706", "#2563eb", "#16a34a", "#dc2626", "#7c3aed", "#0891b2"]
                delegate: Rectangle {
                    required property string modelData
                    width: 22; height: 22; radius: 6
                    color: modelData === "" ? "#e2e8f0" : modelData
                    border.color: (nodeInspectorCol.curEntry && (nodeInspectorCol.curEntry.node.color || "") === modelData) ? panel.studio.cAccent : panel.studio.cBorder
                    border.width: 1
                    Label { anchors.centerIn: parent; visible: modelData === ""; text: qsTr("默"); font.pixelSize: 10; color: "#475569" }
                    MouseArea { anchors.fill: parent; onClicked: panel.studio.updateSelectedNodeField("color", modelData) }
                }
            }
        }

        Label { text: qsTr("节点备注"); color: panel.studio.cMuted; font.pixelSize: 11 }
        TextArea {
            id: nodeNoteArea
            Layout.fillWidth: true; Layout.preferredHeight: 82; padding: 8
            font.pixelSize: 12; color: panel.studio.cText; placeholderTextColor: panel.studio.cMuted
            wrapMode: TextEdit.Wrap
            text: nodeInspectorCol.curEntry ? (nodeInspectorCol.curEntry.node.note || "") : ""
            background: Rectangle {
                radius: 8; color: panel.studio.cPanelAlt; border.width: 1
                border.color: nodeNoteArea.activeFocus ? panel.studio.cAccent : panel.studio.cBorder
            }
            onTextChanged: if (activeFocus) panel.studio.updateSelectedNodeField("note", text, false)
        }

        Label { text: qsTr("Markdown 大纲预览"); color: panel.studio.cMuted; font.pixelSize: 11 }
        ScrollView {
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            TextArea {
                readOnly: true; padding: 8; color: panel.studio.cText; wrapMode: TextEdit.Wrap
                text: {
                    var _dep = panel.studio.layoutNodes.length;
                    return panel.studio.toMarkdown();
                }
                font.pixelSize: 11
                background: Rectangle {
                    radius: 8; color: panel.studio.cPanelAlt; border.width: 1; border.color: panel.studio.cBorder
                }
            }
        }
    }
}
