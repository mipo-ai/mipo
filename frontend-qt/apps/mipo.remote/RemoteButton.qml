import QtQuick 6.8
import QtQuick.Controls 6.8

Rectangle {
    id: rBtn
    required property var remote
    property string text: ""
    property string variant: "default" // primary | success | danger | ghost | default
    property bool compact: false
    property bool activeState: false
    signal clicked()

    implicitWidth: lbl.implicitWidth + (compact ? 18 : 24)
    implicitHeight: compact ? 28 : 34
    radius: compact ? 7 : 9
    color: {
        if (!rBtn.enabled) return rBtn.remote.cPanelAlt;
        if (variant === "primary") return btnMa.pressed ? rBtn.remote.cAccentHover : (btnMa.containsMouse ? rBtn.remote.cAccentHover : rBtn.remote.cAccent);
        if (variant === "success") return btnMa.pressed ? "#059669" : (btnMa.containsMouse ? "#34d399" : rBtn.remote.cSuccess);
        if (variant === "danger") return btnMa.containsMouse ? rBtn.remote.cDanger : rBtn.remote.cDangerSoft;
        if (variant === "ghost") return btnMa.containsMouse ? rBtn.remote.cHover : (activeState ? rBtn.remote.cAccentSoft : "transparent");
        return btnMa.containsMouse ? rBtn.remote.cHover : (activeState ? rBtn.remote.cAccentSoft : rBtn.remote.cPanelAlt);
    }
    border.width: (variant === "primary" || variant === "success" || (variant === "ghost" && !activeState)) ? 0 : 1
    border.color: {
        if (activeState) return rBtn.remote.cAccent;
        if (variant === "danger") return rBtn.remote.cDanger;
        return btnMa.containsMouse ? rBtn.remote.cBorderStrong : rBtn.remote.cBorder;
    }

    Rectangle {
        anchors.fill: parent
        radius: parent.radius
        z: 0
        visible: rBtn.enabled && rBtn.variant === "primary"
        gradient: Gradient {
            orientation: Gradient.Horizontal
            GradientStop { position: 0.0; color: btnMa.pressed ? Qt.darker(((typeof themeManager !== "undefined" && themeManager.colors.brandGradientStart) || "#161D35"), 1.15) : (btnMa.containsMouse ? Qt.lighter(((typeof themeManager !== "undefined" && themeManager.colors.brandGradientStart) || "#161D35"), 1.14) : ((typeof themeManager !== "undefined" && themeManager.colors.brandGradientStart) || "#161D35")) }
            GradientStop { position: 1.0; color: btnMa.pressed ? Qt.darker(((typeof themeManager !== "undefined" && themeManager.colors.brandGradientEnd) || "#253B73"), 1.15) : (btnMa.containsMouse ? Qt.lighter(((typeof themeManager !== "undefined" && themeManager.colors.brandGradientEnd) || "#253B73"), 1.14) : ((typeof themeManager !== "undefined" && themeManager.colors.brandGradientEnd) || "#253B73")) }
        }
    }

    Behavior on color { ColorAnimation { duration: 100 } }

    Label {
        id: lbl
        anchors.centerIn: parent
        text: rBtn.text
        font.pixelSize: rBtn.compact ? 11 : 12
        font.bold: rBtn.variant === "primary" || rBtn.variant === "success" || rBtn.activeState
        color: {
            if (!rBtn.enabled) return rBtn.remote.cMuted;
            if (rBtn.variant === "primary" || rBtn.variant === "success") return "#ffffff";
            if (rBtn.variant === "danger") return btnMa.containsMouse ? "#ffffff" : rBtn.remote.cDanger;
            if (rBtn.activeState) return rBtn.remote.cAccent;
            return rBtn.remote.cText;
        }
    }

    MouseArea {
        id: btnMa
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: rBtn.enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
        onClicked: if (rBtn.enabled) rBtn.clicked()
    }
}
