import QtQuick 6.8

Rectangle {
    id: card

    property bool elevated: false
    property bool accentBordered: false
    property bool hovered: false
    property bool active: false
    property bool showTopHighlight: true

    radius: themeManager.cardRadius
    color: active
        ? themeManager.colors.accentSurface
        : (hovered
            ? themeManager.colors.hover
            : (elevated ? themeManager.colors.surfaceRaised : themeManager.colors.surface))
    border.width: themeManager.cardBorderWidth
    border.color: active || accentBordered
        ? themeManager.colors.accentBorder
        : (hovered ? themeManager.colors.borderStrong : themeManager.colors.border)

    Behavior on color {
        enabled: !themeManager.reducedMotion
        ColorAnimation { duration: 150; easing.type: Easing.OutCubic }
    }
    Behavior on border.color {
        enabled: !themeManager.reducedMotion
        ColorAnimation { duration: 150; easing.type: Easing.OutCubic }
    }

    Rectangle {
        visible: card.showTopHighlight && themeManager.dark
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.leftMargin: card.radius
        anchors.rightMargin: card.radius
        anchors.topMargin: 1
        height: 1
        color: card.accentBordered || card.active
            ? Qt.alpha(themeManager.colors.accent, 0.34)
            : Qt.rgba(1, 1, 1, themeManager.stylePreset === "apple" ? 0.09 : 0.05)
    }
}
