import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

MipoButton {
    id: button

    property string label: ""
    property bool active: false
    signal triggered()

    text: label
    highlighted: active
    flat: !active
    cornerRadius: 10
    implicitWidth: Math.max(82, navRow.implicitWidth + 22)
    implicitHeight: 36
    leftPadding: 11
    rightPadding: 11
    topPadding: 6
    bottomPadding: 6
    contentSpacing: 6
    Accessible.name: label

    contentItem: RowLayout {
        id: navRow
        spacing: button.contentSpacing
        Icon {
            name: button.iconName
            size: 15
            color: button.active ? button.accentColor : (button.hovered ? themeManager.colors.text : themeManager.colors.muted)
        }
        Label {
            text: button.label
            color: button.active ? themeManager.colors.accentText : (button.hovered ? themeManager.colors.text : themeManager.colors.textSecondary)
            font.pixelSize: 13
            font.weight: button.active ? Font.DemiBold : Font.Medium
            elide: Text.ElideRight
            Layout.fillWidth: true
        }
    }

    background: Rectangle {
        radius: 10
        gradient: button.active ? activeGrad : null
        color: button.active
            ? themeManager.colors.accentSurface
            : (button.hovered ? themeManager.colors.hover : "transparent")
        border.width: button.active ? 1 : 0
        border.color: button.active ? themeManager.colors.accentBorder : "transparent"

        Gradient {
            id: activeGrad
            orientation: Gradient.Horizontal
            GradientStop { position: 0.0; color: Qt.alpha(themeManager.colors.accent, themeManager.dark ? 0.20 : 0.12) }
            GradientStop { position: 1.0; color: Qt.alpha(themeManager.colors.purple, themeManager.dark ? 0.10 : 0.06) }
        }

        Behavior on color {
            enabled: !themeManager.reducedMotion
            ColorAnimation { duration: 140; easing.type: Easing.OutCubic }
        }

        Rectangle {
            visible: button.active
            anchors.bottom: parent.bottom
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.bottomMargin: 1
            width: Math.min(34, parent.width * 0.45)
            height: 2
            radius: 1
            gradient: Gradient {
                orientation: Gradient.Horizontal
                GradientStop { position: 0.0; color: themeManager.colors.brandGlow || "#B87A14" }
                GradientStop { position: 1.0; color: themeManager.colors.accent }
            }
        }
    }

    onClicked: triggered()
}
