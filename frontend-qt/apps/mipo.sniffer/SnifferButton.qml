import QtQuick 6.8
import QtQuick.Controls 6.8

Rectangle {
    id: snBtn
    required property var themeColors
    property string text: ""
    property string variant: "default" // "primary" | "danger" | "ghost" | "default"
    property bool compact: false
    property bool activeState: false
    signal clicked()

    implicitWidth: labelItem.implicitWidth + (compact ? 18 : 24)
    implicitHeight: compact ? 28 : 34
    radius: compact ? 7 : 9
    color: {
        if (!snBtn.enabled) return snBtn.themeColors.cardAlt;
        if (variant === "primary") return mouse.pressed ? "#0e7490" : (mouse.containsMouse ? snBtn.themeColors.accentHover : snBtn.themeColors.accent);
        if (variant === "danger") return mouse.containsMouse ? snBtn.themeColors.danger : snBtn.themeColors.dangerSoft;
        if (variant === "ghost") return mouse.containsMouse ? snBtn.themeColors.hover : (activeState ? snBtn.themeColors.accentSoft : "transparent");
        return mouse.containsMouse ? snBtn.themeColors.hover : (activeState ? snBtn.themeColors.accentSoft : snBtn.themeColors.cardAlt);
    }
    border.width: (variant === "primary" || variant === "ghost") && !activeState ? 0 : 1
    border.color: {
        if (activeState) return snBtn.themeColors.accent;
        if (variant === "danger") return snBtn.themeColors.danger;
        return mouse.containsMouse ? snBtn.themeColors.borderStrong : snBtn.themeColors.border;
    }

    Rectangle {
        anchors.fill: parent
        radius: parent.radius
        z: 0
        visible: snBtn.enabled && snBtn.variant === "primary"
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
        text: snBtn.text
        font.pixelSize: snBtn.compact ? 11 : 12
        font.bold: snBtn.variant === "primary" || snBtn.activeState
        color: {
            if (!snBtn.enabled) return snBtn.themeColors.muted;
            if (snBtn.variant === "primary") return "#ffffff";
            if (snBtn.variant === "danger") return mouse.containsMouse ? "#ffffff" : snBtn.themeColors.danger;
            if (snBtn.activeState) return snBtn.themeColors.accent;
            return snBtn.themeColors.text;
        }
    }

    MouseArea {
        id: mouse
        anchors.fill: parent
        enabled: snBtn.enabled
        hoverEnabled: true
        cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
        onClicked: snBtn.clicked()
    }
}
