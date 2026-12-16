import QtQuick 6.8
import QtQuick.Controls 6.8

Button {
    id: btn
    property string variant: "" // "" | "primary" | "danger" | "ghost"

    readonly property bool darkMode: typeof themeManager !== "undefined" ? themeManager.dark : false
    readonly property var tc: typeof themeManager !== "undefined" && themeManager.colors ? themeManager.colors : ({})
    readonly property bool isPrimary: variant === "primary"
    readonly property bool isDanger: variant === "danger"
    readonly property bool isSelected: (highlighted && !isPrimary) || (checkable && checked)

    implicitWidth: Math.max(44, lbl.implicitWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(28, lbl.implicitHeight + topPadding + bottomPadding)
    leftPadding: 12
    rightPadding: 12
    topPadding: 5
    bottomPadding: 5
    font.pixelSize: 12
    font.weight: (isPrimary || isSelected) ? Font.DemiBold : Font.Medium

    HoverHandler { cursorShape: btn.enabled ? Qt.PointingHandCursor : Qt.ArrowCursor }

    contentItem: Label {
        id: lbl
        text: btn.text
        font: btn.font
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
        color: {
            if (!btn.enabled) return btn.tc.faint || "#64748b";
            if (btn.isPrimary) return btn.tc.accentOnSolid || "#ffffff";
            if (btn.isDanger) return btn.tc.dangerText || "#dc2626";
            if (btn.isSelected) return btn.tc.accentText || btn.tc.accent || "#d97706";
            return btn.tc.text || (btn.darkMode ? "#f1f5f9" : "#0f172a");
        }
    }

    background: Rectangle {
        gradient: btn.enabled && btn.isPrimary ? brandGradient : null
        Gradient {
            id: brandGradient
            orientation: Gradient.Horizontal
            GradientStop { position: 0.0; color: (typeof themeManager !== "undefined" && themeManager.colors.brandGradientStart) || "#161D35" }
            GradientStop { position: 1.0; color: (typeof themeManager !== "undefined" && themeManager.colors.brandGradientEnd) || "#253B73" }
        }
        radius: 8
        color: {
            var accentSolid = btn.tc.accentSolid || btn.tc.accent || "#d97706";
            var accentHover = btn.tc.accentHover || "#b45309";
            var surfaceRaised = btn.tc.surfaceRaised || (btn.darkMode ? "#23272e" : "#ffffff");
            var hoverBg = btn.tc.hover || (btn.darkMode ? "#2c313a" : "#f1f5f9");
            if (!btn.enabled) return btn.flat ? "transparent" : surfaceRaised;
            if (btn.isPrimary) return btn.down ? accentSolid : (btn.hovered ? accentHover : accentSolid);
            if (btn.isDanger) return (btn.down || btn.hovered) ? (btn.tc.dangerSurface || "#fee2e2") : surfaceRaised;
            if (btn.down || btn.isSelected) return btn.tc.accentSurface || (btn.darkMode ? "#3b2810" : "#fef3c7");
            if (btn.hovered) return hoverBg;
            return btn.flat ? "transparent" : surfaceRaised;
        }
        border.width: (btn.flat && !btn.hovered && !btn.down && !btn.isSelected && !btn.isPrimary) ? 0 : 1
        border.color: {
            if (!btn.enabled) return btn.tc.borderSubtle || (btn.darkMode ? "#262b33" : "#e2e8f0");
            if (btn.isPrimary) return btn.tc.accent || "#d97706";
            if (btn.isDanger) return btn.tc.dangerBorder || "#fca5a5";
            if (btn.down || btn.isSelected) return btn.tc.accent || "#d97706";
            return btn.hovered ? (btn.tc.borderStrong || "#94a3b8") : (btn.tc.border || (btn.darkMode ? "#2e333c" : "#cbd5e1"));
        }
        opacity: btn.enabled ? 1.0 : 0.6
    }
}
