import QtQuick 6.8
import QtQuick.Controls 6.8

TextField {
    id: field

    property color cBg: "#FFFFFF"
    property color cBorder: "#DDE4F2"
    property color cAccent: "#3D5AF1"
    property color cText: "#0F172A"
    property color cMuted: "#61708F"

    implicitHeight: 34
    leftPadding: 11
    rightPadding: 11
    color: cText
    placeholderTextColor: cMuted
    font.pixelSize: 12
    selectByMouse: true
    verticalAlignment: Text.AlignVCenter

    background: Rectangle {
        radius: 8
        color: field.cBg
        border.width: field.activeFocus ? 2 : 1
        border.color: field.activeFocus ? field.cAccent : field.cBorder
    }
}
