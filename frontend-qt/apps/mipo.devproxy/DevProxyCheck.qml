import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Item {
    id: dChk
    required property var ctx
    property bool checked: false
    property string label: ""
    signal toggled(bool checked)

    implicitWidth: chkRow.implicitWidth
    implicitHeight: 24

    RowLayout {
        id: chkRow
        anchors.fill: parent
        spacing: 7

        Rectangle {
            Layout.preferredWidth: 18
            Layout.preferredHeight: 18
            radius: 5
            color: dChk.checked ? dChk.ctx.cAccent : dChk.ctx.cCardAlt
            border.width: 1.5
            border.color: dChk.checked ? dChk.ctx.cAccent : (chkMouse.containsMouse ? dChk.ctx.cAccentHover : dChk.ctx.cBorderStrong)
            Behavior on color { ColorAnimation { duration: 110 } }
            Label {
                anchors.centerIn: parent
                visible: dChk.checked
                text: "✓"
                color: "#ffffff"
                font.pixelSize: 11
                font.bold: true
            }
        }

        Label {
            visible: dChk.label.length > 0
            text: dChk.label
            color: dChk.ctx.cText
            font.pixelSize: 12
        }
    }

    MouseArea {
        id: chkMouse
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        onClicked: {
            dChk.checked = !dChk.checked;
            dChk.toggled(dChk.checked);
        }
    }
}
