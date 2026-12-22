import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Rectangle {
    id: panel
    required property var studio

    color: studio.cPanel

    Rectangle {
        anchors.top: parent.top; anchors.bottom: parent.bottom; anchors.right: parent.right
        width: 1; color: panel.studio.cBorder
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 10
        spacing: 8

        RowLayout {
            Layout.fillWidth: true
            Label { text: qsTr("图层 (") + panel.studio.layers.length + ")"; color: panel.studio.cText; font.bold: true; font.pixelSize: 13; Layout.fillWidth: true }
            DesignButton { text: qsTr("上移"); implicitHeight: 26; leftPadding: 8; rightPadding: 8; enabled: panel.studio.selectedLayer() !== null; onClicked: panel.studio.moveLayerOrder(1) }
            DesignButton { text: qsTr("下移"); implicitHeight: 26; leftPadding: 8; rightPadding: 8; enabled: panel.studio.selectedLayer() !== null; onClicked: panel.studio.moveLayerOrder(-1) }
        }

        ListView {
            id: layerList
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            spacing: 4
            model: panel.studio.layers.slice().reverse()
            delegate: Rectangle {
                required property var modelData
                readonly property bool isSel: modelData.id === panel.studio.selectedId
                width: layerList.width
                height: 36
                radius: 8
                color: isSel ? panel.studio.cAccentBg : (layerMouse.containsMouse ? panel.studio.cPanelAlt : "transparent")
                border.width: 1
                border.color: isSel ? panel.studio.cAccent : "transparent"

                MouseArea {
                    id: layerMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    onClicked: panel.studio.selectedId = modelData.id
                }

                RowLayout {
                    anchors.fill: parent; anchors.leftMargin: 8; anchors.rightMargin: 6; spacing: 6
                    Rectangle {
                        Layout.preferredWidth: 12; Layout.preferredHeight: 12
                        radius: modelData.type === "ellipse" ? 6 : 3
                        color: modelData.fill && modelData.fill !== "transparent" ? modelData.fill : panel.studio.cMuted
                        border.color: panel.studio.cBorder; border.width: 1
                    }
                    Label {
                        Layout.fillWidth: true
                        text: modelData.name
                        color: modelData.visible ? panel.studio.cText : panel.studio.cMuted
                        font.pixelSize: 12; elide: Text.ElideRight
                    }
                    DesignButton {
                        text: modelData.visible ? qsTr("显") : qsTr("隐")
                        implicitWidth: 28; implicitHeight: 24; leftPadding: 0; rightPadding: 0
                        onClicked: {
                            panel.studio.selectedId = modelData.id;
                            panel.studio.updateSelected({visible: !modelData.visible});
                        }
                    }
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: 6
            DesignButton { text: qsTr("复制"); Layout.fillWidth: true; implicitHeight: 30; enabled: panel.studio.selectedLayer() !== null; onClicked: panel.studio.duplicateSelected() }
            DesignButton { text: qsTr("删除"); variant: "danger"; Layout.fillWidth: true; implicitHeight: 30; enabled: panel.studio.selectedLayer() !== null; onClicked: panel.studio.deleteSelected() }
        }
    }
}
