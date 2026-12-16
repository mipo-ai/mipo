import QtQuick 6.8
import QtQuick.Controls 6.8

TextField {
    id: field

    property string iconName: ""
    property bool clearable: false
    property int cornerRadius: 10
    signal cleared()

    implicitHeight: 38
    leftPadding: iconName.length > 0 ? 36 : 13
    rightPadding: clearable && text.length > 0 ? 32 : 13
    topPadding: 8
    bottomPadding: 8
    color: enabled ? themeManager.colors.text : themeManager.colors.faint
    placeholderTextColor: themeManager.colors.faint
    selectionColor: themeManager.colors.accentSurfaceStrong
    selectedTextColor: themeManager.colors.accentText
    font.pixelSize: 13
    selectByMouse: true
    verticalAlignment: TextInput.AlignVCenter

    background: Rectangle {
        radius: field.cornerRadius
        color: !field.enabled
            ? themeManager.colors.surfaceRaised
            : (field.activeFocus ? themeManager.colors.inputFocus : themeManager.colors.input)
        border.width: field.activeFocus ? 2 : 1
        border.color: field.activeFocus
            ? themeManager.colors.accent
            : (field.hovered ? themeManager.colors.borderStrong : themeManager.colors.border)

        Behavior on border.color {
            enabled: !themeManager.reducedMotion
            ColorAnimation { duration: 130; easing.type: Easing.OutCubic }
        }
        Behavior on color {
            enabled: !themeManager.reducedMotion
            ColorAnimation { duration: 130; easing.type: Easing.OutCubic }
        }
    }

    Icon {
        visible: field.iconName.length > 0
        anchors.left: parent.left
        anchors.leftMargin: 12
        anchors.verticalCenter: parent.verticalCenter
        name: field.iconName
        size: 16
        color: field.activeFocus ? themeManager.colors.accent : themeManager.colors.muted
    }

    Rectangle {
        visible: field.clearable && field.text.length > 0 && field.enabled
        anchors.right: parent.right
        anchors.rightMargin: 8
        anchors.verticalCenter: parent.verticalCenter
        width: 20
        height: 20
        radius: 10
        color: clearMouse.containsMouse ? themeManager.colors.hover : "transparent"

        Label {
            anchors.centerIn: parent
            text: "×"
            color: clearMouse.containsMouse ? themeManager.colors.text : themeManager.colors.muted
            font.pixelSize: 14
        }

        MouseArea {
            id: clearMouse
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: {
                field.text = "";
                field.cleared();
                field.accepted();
            }
        }
    }
}
