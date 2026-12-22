import QtQuick 6.8
import QtQuick.Controls 6.8

Rectangle {
    id: dIn
    required property var ctx
    property alias text: innerInput.text
    property string placeholderText: ""
    property bool clearable: true
    signal accepted()
    signal editingFinished()

    implicitWidth: 180
    implicitHeight: 32
    radius: 8
    color: dIn.ctx.cCardAlt
    border.width: innerInput.activeFocus ? 1.5 : 1
    border.color: innerInput.activeFocus ? dIn.ctx.cAccent : dIn.ctx.cBorder

    TextInput {
        id: innerInput
        anchors.fill: parent
        anchors.leftMargin: 10
        anchors.rightMargin: clearBtn.visible ? 26 : 10
        verticalAlignment: TextInput.AlignVCenter
        color: dIn.ctx.cText
        font.pixelSize: 12
        selectByMouse: true
        clip: true
        onAccepted: dIn.accepted()
        onEditingFinished: dIn.editingFinished()
    }

    Label {
        anchors.left: parent.left
        anchors.leftMargin: 10
        anchors.verticalCenter: parent.verticalCenter
        visible: innerInput.text.length === 0
        text: dIn.placeholderText
        color: dIn.ctx.cMuted
        font.pixelSize: 12
    }

    Rectangle {
        id: clearBtn
        visible: dIn.clearable && innerInput.text.length > 0
        width: 16
        height: 16
        radius: 8
        anchors.right: parent.right
        anchors.rightMargin: 7
        anchors.verticalCenter: parent.verticalCenter
        color: clrMouse.containsMouse ? dIn.ctx.cHover : "transparent"
        Label {
            anchors.centerIn: parent
            text: "×"
            color: dIn.ctx.cMuted
            font.pixelSize: 12
            font.bold: true
        }
        MouseArea {
            id: clrMouse
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: {
                innerInput.text = "";
                dIn.editingFinished();
            }
        }
    }
}
