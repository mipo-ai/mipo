import QtQuick 6.8
import QtQuick.Controls 6.8

Rectangle {
    id: dBtn
    required property var ctx
    property string text: ""
    property string variant: "default" // "primary" | "success" | "danger" | "ghost" | "default"
    property bool compact: false
    property bool activeState: false
    signal clicked()

    implicitWidth: btnLabel.implicitWidth + (compact ? 20 : 26)
    implicitHeight: compact ? 28 : 34
    radius: compact ? 7 : 9
    color: {
        if (!dBtn.enabled) return dBtn.ctx.cCardAlt;
        if (dBtn.variant === "primary") return btnMouse.pressed ? "#4338ca" : (btnMouse.containsMouse ? dBtn.ctx.cAccentHover : dBtn.ctx.cAccent);
        if (dBtn.variant === "success") return btnMouse.pressed ? "#059669" : (btnMouse.containsMouse ? "#34d399" : dBtn.ctx.cSuccess);
        if (dBtn.variant === "danger") return btnMouse.containsMouse ? dBtn.ctx.cDanger : dBtn.ctx.cDangerSoft;
        if (dBtn.variant === "ghost") return btnMouse.containsMouse ? dBtn.ctx.cHover : (dBtn.activeState ? dBtn.ctx.cAccentSoft : "transparent");
        return btnMouse.containsMouse ? dBtn.ctx.cHover : (dBtn.activeState ? dBtn.ctx.cAccentSoft : dBtn.ctx.cCardAlt);
    }
    border.width: (dBtn.variant === "primary" || dBtn.variant === "success" || dBtn.variant === "ghost") && !dBtn.activeState ? 0 : 1
    border.color: {
        if (dBtn.activeState) return dBtn.ctx.cAccent;
        if (dBtn.variant === "danger") return dBtn.ctx.cDanger;
        return btnMouse.containsMouse ? dBtn.ctx.cBorderStrong : dBtn.ctx.cBorder;
    }

    Rectangle {
        anchors.fill: parent
        radius: parent.radius
        z: 0
        visible: dBtn.enabled && dBtn.variant === "primary"
        gradient: Gradient {
            orientation: Gradient.Horizontal
            GradientStop { position: 0.0; color: btnMouse.pressed ? Qt.darker(((typeof themeManager !== "undefined" && themeManager.colors.brandGradientStart) || "#161D35"), 1.15) : (btnMouse.containsMouse ? Qt.lighter(((typeof themeManager !== "undefined" && themeManager.colors.brandGradientStart) || "#161D35"), 1.14) : ((typeof themeManager !== "undefined" && themeManager.colors.brandGradientStart) || "#161D35")) }
            GradientStop { position: 1.0; color: btnMouse.pressed ? Qt.darker(((typeof themeManager !== "undefined" && themeManager.colors.brandGradientEnd) || "#253B73"), 1.15) : (btnMouse.containsMouse ? Qt.lighter(((typeof themeManager !== "undefined" && themeManager.colors.brandGradientEnd) || "#253B73"), 1.14) : ((typeof themeManager !== "undefined" && themeManager.colors.brandGradientEnd) || "#253B73")) }
        }
    }

    Behavior on color { ColorAnimation { duration: 110 } }

    Label {
        id: btnLabel
        anchors.centerIn: parent
        text: dBtn.text
        font.pixelSize: dBtn.compact ? 11 : 12
        font.bold: dBtn.variant === "primary" || dBtn.variant === "success" || dBtn.activeState
        color: {
            if (!dBtn.enabled) return dBtn.ctx.cMuted;
            if (dBtn.variant === "primary" || dBtn.variant === "success") return "#ffffff";
            if (dBtn.variant === "danger") return btnMouse.containsMouse ? "#ffffff" : dBtn.ctx.cDanger;
            if (dBtn.activeState) return dBtn.ctx.isDark ? "#a5b4fc" : dBtn.ctx.cAccent;
            return dBtn.ctx.cText;
        }
    }

    MouseArea {
        id: btnMouse
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: dBtn.enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
        onClicked: if (dBtn.enabled) dBtn.clicked()
    }
}
