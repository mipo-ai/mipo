import QtQuick 6.8

Item {
    id: dSw
    required property var ctx
    property bool checked: false
    signal toggled(bool checked)

    implicitWidth: 40
    implicitHeight: 22

    Rectangle {
        anchors.fill: parent
        radius: 11
        color: dSw.checked ? dSw.ctx.cAccent : (dSw.ctx.isDark ? "#28354e" : "#cbd5e1")
        border.width: 1
        border.color: dSw.checked ? dSw.ctx.cAccentHover : dSw.ctx.cBorder
        Behavior on color { ColorAnimation { duration: 140 } }

        Rectangle {
            width: 16
            height: 16
            radius: 8
            y: 2
            x: dSw.checked ? parent.width - width - 3 : 3
            color: "#ffffff"
            Behavior on x { NumberAnimation { duration: 140; easing.type: Easing.OutCubic } }
        }
    }

    MouseArea {
        anchors.fill: parent
        cursorShape: Qt.PointingHandCursor
        onClicked: {
            dSw.checked = !dSw.checked;
            dSw.toggled(dSw.checked);
        }
    }
}
