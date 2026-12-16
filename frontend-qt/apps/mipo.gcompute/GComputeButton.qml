import QtQuick 6.8
import QtQuick.Controls 6.8

Button {
    id: btn
    required property var ctx
    property string variant: "default" // default | primary | success | danger | ghost
    property bool activeState: false
    property bool compact: false

    implicitHeight: compact ? 28 : 34
    leftPadding: compact ? 10 : 14
    rightPadding: compact ? 10 : 14
    topPadding: 0
    bottomPadding: 0

    hoverEnabled: true
    MouseArea { anchors.fill: parent; acceptedButtons: Qt.NoButton; cursorShape: btn.enabled ? Qt.PointingHandCursor : Qt.ArrowCursor }

    background: Rectangle {
        gradient: btn.enabled && btn.variant === "primary" ? brandGradient : null
        Gradient {
            id: brandGradient
            orientation: Gradient.Horizontal
            GradientStop { position: 0.0; color: (typeof themeManager !== "undefined" && themeManager.colors.brandGradientStart) || "#161D35" }
            GradientStop { position: 1.0; color: (typeof themeManager !== "undefined" && themeManager.colors.brandGradientEnd) || "#253B73" }
        }
        radius: btn.compact ? 7 : 9
        color: {
            if (!btn.enabled) return btn.ctx.cPanelAlt;
            if (btn.variant === "primary") return btn.hovered ? btn.ctx.cAccentHover : btn.ctx.cAccent;
            if (btn.variant === "success") return btn.hovered ? Qt.lighter(btn.ctx.cSuccess, 1.08) : btn.ctx.cSuccess;
            if (btn.variant === "danger") return btn.hovered ? btn.ctx.cDanger : btn.ctx.cDangerSoft;
            if (btn.activeState) return btn.ctx.cAccentSoft;
            if (btn.variant === "ghost") return btn.hovered ? btn.ctx.cHover : "transparent";
            return btn.hovered ? btn.ctx.cHover : btn.ctx.cPanelAlt;
        }
        border.width: (btn.variant === "ghost" && !btn.activeState && !btn.hovered) ? 0 : 1
        border.color: {
            if (!btn.enabled) return btn.ctx.cBorder;
            if (btn.variant === "primary") return btn.ctx.cAccent;
            if (btn.variant === "success") return btn.ctx.cSuccess;
            if (btn.variant === "danger") return btn.ctx.cDanger;
            if (btn.activeState) return btn.ctx.cAccent;
            return btn.ctx.cBorderStrong;
        }
    }

    contentItem: Label {
        text: btn.text
        font.pixelSize: btn.compact ? 11 : 12
        font.weight: (btn.variant === "primary" || btn.activeState) ? Font.Bold : Font.Medium
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
        color: {
            if (!btn.enabled) return btn.ctx.cMuted;
            if (btn.variant === "primary" || btn.variant === "success") return "#ffffff";
            if (btn.variant === "danger") return btn.hovered ? "#ffffff" : btn.ctx.cDanger;
            if (btn.activeState) return btn.ctx.cAccent;
            return btn.ctx.cText;
        }
    }
}
