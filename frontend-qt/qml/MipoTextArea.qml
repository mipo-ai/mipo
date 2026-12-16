import QtQuick 6.8
import QtQuick.Controls 6.8

TextArea {
    id: area

    property int cornerRadius: 10

    padding: 12
    color: enabled ? themeManager.colors.text : themeManager.colors.faint
    placeholderTextColor: themeManager.colors.faint
    selectionColor: themeManager.colors.accentSurfaceStrong
    selectedTextColor: themeManager.colors.accentText
    font.pixelSize: 13
    wrapMode: TextArea.Wrap
    selectByMouse: true

    background: Rectangle {
        radius: area.cornerRadius
        color: !area.enabled
            ? themeManager.colors.surfaceRaised
            : (area.activeFocus ? themeManager.colors.inputFocus : themeManager.colors.input)
        border.width: area.activeFocus ? 2 : 1
        border.color: area.activeFocus
            ? themeManager.colors.accent
            : (area.hovered ? themeManager.colors.borderStrong : themeManager.colors.border)

        Behavior on border.color {
            enabled: !themeManager.reducedMotion
            ColorAnimation { duration: 130; easing.type: Easing.OutCubic }
        }
    }
}
