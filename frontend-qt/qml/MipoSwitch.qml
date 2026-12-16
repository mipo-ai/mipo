import QtQuick 6.8
import QtQuick.Controls 6.8

Switch {
    id: control

    implicitWidth: (control.text.length > 0 && contentItem)
        ? Math.max(44, contentItem.implicitWidth + leftPadding + rightPadding)
        : 44
    implicitHeight: (control.text.length > 0 && contentItem)
        ? Math.max(24, contentItem.implicitHeight + topPadding + bottomPadding)
        : 24
    padding: 0

    HoverHandler {
        cursorShape: control.enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
    }

    indicator: Rectangle {
        implicitWidth: 44
        implicitHeight: 24
        x: control.leftPadding
        y: parent.height / 2 - height / 2
        radius: 12
        color: control.checked
            ? themeManager.colors.accentSolid
            : (control.hovered ? themeManager.colors.hover : themeManager.colors.surfaceElevated)
        border.width: 1
        border.color: control.checked
            ? themeManager.colors.accent
            : themeManager.colors.borderStrong
        opacity: control.enabled ? 1.0 : 0.5

        Behavior on color {
            enabled: !themeManager.reducedMotion
            ColorAnimation { duration: 150; easing.type: Easing.OutCubic }
        }

        Rectangle {
            x: control.checked ? parent.width - width - 3 : 3
            y: (parent.height - height) / 2
            width: 18
            height: 18
            radius: 9
            color: control.checked ? themeManager.colors.accentOnSolid : themeManager.colors.text

            Behavior on x {
                enabled: !themeManager.reducedMotion
                NumberAnimation { duration: 150; easing.type: Easing.OutCubic }
            }
        }
    }

    contentItem: Label {
        visible: control.text.length > 0
        text: control.text
        font.pixelSize: 13
        color: control.enabled ? themeManager.colors.textSecondary : themeManager.colors.faint
        verticalAlignment: Text.AlignVCenter
        leftPadding: control.indicator.width + 10
    }
}
