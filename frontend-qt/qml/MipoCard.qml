import QtQuick 6.8

Rectangle {
    id: card

    property bool elevated: false
    property bool accentBordered: false
    property bool hovered: false
    property bool active: false
    property bool showTopHighlight: true

    readonly property var st: themeManager.styleTokens || ({})
    readonly property string shadowStyle: String(st.cardShadowStyle || "none")
    readonly property string topRimMode: String(st.cardTopRimMode || (themeManager.stylePreset === "apple" ? "specular" : "none"))
    readonly property bool showReticles: Boolean(st.cardCornerReticles)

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

    // Hard Bauhaus / Swiss offset drop block shadow (rendered behind card)
    Rectangle {
        visible: card.shadowStyle === "hard"
        z: -1
        x: card.hovered ? 4 : 3
        y: card.hovered ? 4 : 3
        width: parent.width
        height: parent.height
        radius: card.radius
        color: card.hovered
            ? (card.st.cardShadowHoverColor || "#D9381E")
            : (card.st.cardShadowColor || "#18181B")
    }

    // Soft ceramic / gallery elevation shadow (rendered behind card)
    Rectangle {
        visible: card.shadowStyle === "soft"
        z: -1
        x: 0
        y: card.hovered ? 6 : 4
        width: parent.width
        height: parent.height
        radius: card.radius
        color: card.hovered
            ? (card.st.cardShadowHoverColor || "#22292524")
            : (card.st.cardShadowColor || "#14292524")
    }

    // Amber inner phosphor wash
    Rectangle {
        visible: card.topRimMode === "amber"
        anchors.fill: parent
        anchors.margins: 1
        radius: Math.max(0, card.radius - 1)
        gradient: Gradient {
            GradientStop { position: 0.0; color: Qt.alpha(themeManager.colors.accent, 0.055) }
            GradientStop { position: 0.35; color: "transparent" }
            GradientStop { position: 1.0; color: "transparent" }
        }
    }

    // Style-specific top rim / specular hairline
    Rectangle {
        visible: card.showTopHighlight && card.topRimMode !== "none" && card.topRimMode !== "ribbon"
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.leftMargin: card.radius
        anchors.rightMargin: card.radius
        anchors.topMargin: 1
        height: 1
        color: {
            if (card.topRimMode === "gold") return Qt.rgba(0.886, 0.722, 0.420, card.hovered || card.active ? 0.65 : 0.40);
            if (card.topRimMode === "metallic") return Qt.alpha(themeManager.colors.accent, card.hovered ? 0.55 : 0.32);
            if (card.topRimMode === "amber") return Qt.alpha(themeManager.colors.accent, 0.38);
            if (card.accentBordered || card.active) return Qt.alpha(themeManager.colors.accent, 0.34);
            return themeManager.dark ? Qt.rgba(1, 1, 1, 0.11) : Qt.rgba(1, 1, 1, 0.55);
        }
    }

    // Hardware / Precision corner reticles (Amber MK-IV & Swiss Dot Industrial)
    Rectangle {
        visible: card.showReticles
        anchors.left: parent.left; anchors.top: parent.top
        anchors.leftMargin: 4; anchors.topMargin: 4
        width: 6; height: 1
        color: Qt.alpha(themeManager.colors.accent, 0.55)
    }
    Rectangle {
        visible: card.showReticles
        anchors.left: parent.left; anchors.top: parent.top
        anchors.leftMargin: 4; anchors.topMargin: 4
        width: 1; height: 6
        color: Qt.alpha(themeManager.colors.accent, 0.55)
    }
    Rectangle {
        visible: card.showReticles
        anchors.right: parent.right; anchors.bottom: parent.bottom
        anchors.rightMargin: 4; anchors.bottomMargin: 4
        width: 6; height: 1
        color: Qt.alpha(themeManager.colors.accent, 0.55)
    }
    Rectangle {
        visible: card.showReticles
        anchors.right: parent.right; anchors.bottom: parent.bottom
        anchors.rightMargin: 4; anchors.bottomMargin: 4
        width: 1; height: 6
        color: Qt.alpha(themeManager.colors.accent, 0.55)
    }

    // Signal LED indicator dot on Industrial Hardware when active
    Rectangle {
        visible: themeManager.stylePreset === "hardware_dot" && (card.active || card.accentBordered)
        anchors.top: parent.top; anchors.right: parent.right
        anchors.topMargin: 6; anchors.rightMargin: 6
        width: 5; height: 5; radius: 2.5
        color: themeManager.colors.accent
    }
}
