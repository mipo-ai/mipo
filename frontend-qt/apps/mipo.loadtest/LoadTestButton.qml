import QtQuick 6.8
import QtQuick.Controls 6.8

Rectangle {
    id: ltBtn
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
        if (!ltBtn.enabled) return ltBtn.themeColors.cardAlt;
        if (variant === "primary") return mouse.pressed ? "#c2410c" : (mouse.containsMouse ? ltBtn.themeColors.accentHover : ltBtn.themeColors.accent);
        if (variant === "danger") return mouse.containsMouse ? ltBtn.themeColors.danger : ltBtn.themeColors.dangerSoft;
        if (variant === "ghost") return mouse.containsMouse ? ltBtn.themeColors.hover : (activeState ? ltBtn.themeColors.accentSoft : "transparent");
        return mouse.containsMouse ? ltBtn.themeColors.hover : (activeState ? ltBtn.themeColors.accentSoft : ltBtn.themeColors.cardAlt);
    }
    border.width: (variant === "primary" || variant === "ghost") && !activeState ? 0 : 1
    border.color: {
        if (activeState) return ltBtn.themeColors.accent;
        if (variant === "danger") return ltBtn.themeColors.danger;
        return mouse.containsMouse ? ltBtn.themeColors.borderStrong : ltBtn.themeColors.border;
    }

    Rectangle {
        anchors.fill: parent
        radius: parent.radius
        z: 0
        visible: ltBtn.enabled && ltBtn.variant === "primary"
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
        text: ltBtn.text
        font.pixelSize: ltBtn.compact ? 11 : 12
        font.bold: ltBtn.variant === "primary" || ltBtn.activeState
        color: {
            if (!ltBtn.enabled) return ltBtn.themeColors.muted;
            if (ltBtn.variant === "primary") return "#ffffff";
            if (ltBtn.variant === "danger") return mouse.containsMouse ? "#ffffff" : ltBtn.themeColors.danger;
            if (ltBtn.activeState) return ltBtn.themeColors.accent;
            return ltBtn.themeColors.text;
        }
    }

    MouseArea {
        id: mouse
        anchors.fill: parent
        enabled: ltBtn.enabled
        hoverEnabled: true
        cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
        onClicked: ltBtn.clicked()
    }
}
