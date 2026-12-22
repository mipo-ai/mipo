import QtQuick 6.8
import QtQuick.Controls 6.8

CheckBox {
    id: control

    font.pixelSize: 13
    spacing: 8
    padding: 4

    HoverHandler {
        cursorShape: control.enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
    }

    indicator: Rectangle {
        implicitWidth: 18
        implicitHeight: 18
        x: control.leftPadding
        y: parent.height / 2 - height / 2
        radius: 5
        color: control.checked
            ? themeManager.colors.accentSolid
            : (control.hovered ? themeManager.colors.hover : themeManager.colors.input)
        border.width: 2
        border.color: control.checked
            ? themeManager.colors.accent
            : (control.hovered || control.visualFocus ? themeManager.colors.borderStrong : themeManager.colors.border)
        opacity: control.enabled ? 1.0 : 0.45

        Behavior on color {
            enabled: !themeManager.reducedMotion
            ColorAnimation { duration: 120 }
        }
        Behavior on border.color {
            enabled: !themeManager.reducedMotion
            ColorAnimation { duration: 120 }
        }

        Label {
            visible: control.checked
            anchors.centerIn: parent
            text: "✓"
            color: themeManager.colors.accentOnSolid
            font.pixelSize: 12
            font.bold: true
        }
    }

    contentItem: Label {
        text: control.text
        font: control.font
        color: control.enabled ? themeManager.colors.textSecondary : themeManager.colors.faint
        verticalAlignment: Text.AlignVCenter
        leftPadding: control.indicator.width + control.spacing
    }
}
