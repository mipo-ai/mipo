import QtQuick 6.8
import QtQuick.Controls 6.8

Button {
    id: chipBtn
    required property var cadRoot
    property bool selected: false
    property bool accent: false

    implicitHeight: 28
    leftPadding: 10
    rightPadding: 10
    font.pixelSize: 11
    font.bold: selected || accent

    background: Rectangle {
        radius: 7
        color: chipBtn.accent
            ? chipBtn.cadRoot.cAccent
            : (chipBtn.selected ? chipBtn.cadRoot.cAccentBg : (chipBtn.hovered ? chipBtn.cadRoot.cPanelAlt : "transparent"))
        border.color: chipBtn.accent
            ? chipBtn.cadRoot.cAccent
            : (chipBtn.selected ? chipBtn.cadRoot.cAccentBorder : chipBtn.cadRoot.cBorder)
        border.width: 1
    }

    contentItem: Label {
        text: chipBtn.text
        font: chipBtn.font
        color: chipBtn.accent ? "#ffffff" : (chipBtn.selected ? chipBtn.cadRoot.cAccent : chipBtn.cadRoot.cText)
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
    }
}
