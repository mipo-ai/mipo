import QtQuick 6.8
import QtQuick.Controls 6.8

Rectangle {
    id: cBtn
    required property var themeColors
    property string text: ""
    property string variant: "default" // "primary" | "danger" | "ghost" | "default"
    property bool compact: false
    property bool activeState: false
    signal clicked()

    implicitWidth: labelItem.implicitWidth + (compact ? 16 : 22)
    implicitHeight: compact ? 28 : 34
    radius: compact ? 7 : 9
    color: {
        if (!cBtn.enabled) return cBtn.themeColors.cardAlt;
        if (variant === "primary") return mouse.pressed ? "#0353cc" : (mouse.containsMouse ? cBtn.themeColors.accentHover : cBtn.themeColors.accent);
        if (variant === "danger") return mouse.containsMouse ? cBtn.themeColors.danger : cBtn.themeColors.dangerSoft;
        if (variant === "ghost") return mouse.containsMouse ? cBtn.themeColors.hover : (activeState ? cBtn.themeColors.accentSoft : "transparent");
        return mouse.containsMouse ? cBtn.themeColors.hover : (activeState ? cBtn.themeColors.accentSoft : cBtn.themeColors.cardAlt);
    }
    border.width: (variant === "primary" || variant === "ghost") && !activeState ? 0 : 1
    border.color: {
        if (activeState) return cBtn.themeColors.accent;
        if (variant === "danger") return cBtn.themeColors.danger;
        return mouse.containsMouse ? cBtn.themeColors.borderStrong : cBtn.themeColors.border;
    }

    Rectangle {
        anchors.fill: parent
        radius: parent.radius
        z: 0
        visible: cBtn.enabled && cBtn.variant === "primary"
        gradient: Gradient {
            orientation: Gradient.Horizontal
            GradientStop { position: 0.0; color: mouse.pressed ? Qt.darker(((typeof themeManager !== "undefined" && themeManager.colors.brandGradientStart) || "#161D35"), 1.15) : (mouse.containsMouse ? Qt.lighter(((typeof themeManager !== "undefined" && themeManager.colors.brandGradientStart) || "#161D35"), 1.14) : ((typeof themeManager !== "undefined" && themeManager.colors.brandGradientStart) || "#161D35")) }
            GradientStop { position: 1.0; color: mouse.pressed ? Qt.darker(((typeof themeManager !== "undefined" && themeManager.colors.brandGradientEnd) || "#253B73"), 1.15) : (mouse.containsMouse ? Qt.lighter(((typeof themeManager !== "undefined" && themeManager.colors.brandGradientEnd) || "#253B73"), 1.14) : ((typeof themeManager !== "undefined" && themeManager.colors.brandGradientEnd) || "#253B73")) }
        }
    }

    Behavior on color { ColorAnimation { duration: 100 } }

    Label {
        id: labelItem
        anchors.centerIn: parent
        text: cBtn.text
        font.pixelSize: cBtn.compact ? 11 : 12
        font.bold: cBtn.variant === "primary" || cBtn.activeState
        color: {
            if (!cBtn.enabled) return cBtn.themeColors.muted;
            if (cBtn.variant === "primary") return "#ffffff";
            if (cBtn.variant === "danger") return mouse.containsMouse ? "#ffffff" : cBtn.themeColors.danger;
            if (cBtn.activeState) return cBtn.themeColors.accentHover;
            return cBtn.themeColors.text;
        }
    }

    MouseArea {
        id: mouse
        anchors.fill: parent
        enabled: cBtn.enabled
        hoverEnabled: true
        cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
        onClicked: cBtn.clicked()
    }
}
