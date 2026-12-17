import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Effects

Button {
    id: control

    readonly property var st: themeManager.styleTokens || ({})
    readonly property string btnStyle: String(st.buttonStyle || "default")
    readonly property int resolvedRadius: {
        if (btnStyle === "brutalist") return Math.min(cornerRadius, 3);
        if (btnStyle === "pill") return Math.max(cornerRadius, Math.round(height / 2));
        return cornerRadius;
    }

    property bool loading: false
    property string variant: "" // "" (auto) | "primary" | "secondary" | "ghost" | "danger"
    property string iconName: ""
    property int iconSize: 15
    property int cornerRadius: themeManager.buttonRadius || 9
    property color accentColor: themeManager.colors.accent
    property color accentSurfaceColor: themeManager.colors.accentSurface
    property int contentSpacing: 7

    readonly property bool isPrimary: variant === "primary"
    readonly property bool isDanger: variant === "danger"
    readonly property bool isSelected: (highlighted && !isPrimary) || (checkable && checked)

    implicitWidth: Math.max(64, contentItem.implicitWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(36, contentItem.implicitHeight + topPadding + bottomPadding)
    leftPadding: 14
    rightPadding: 14
    topPadding: 7
    bottomPadding: 7
    font.pixelSize: 13
    font.weight: (isPrimary || isSelected) ? Font.DemiBold : Font.Medium
    font.family: (st.cardMonoMeta && isPrimary) ? "Menlo" : Qt.application.font.family

    HoverHandler {
        cursorShape: control.enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
    }

    readonly property color resolvedTextColor: {
        if (!control.enabled) return themeManager.colors.faint;
        if (control.isPrimary) return themeManager.colors.accentOnSolid;
        if (control.isDanger) return themeManager.colors.dangerText;
        if (control.isSelected) return themeManager.colors.accentText;
        return themeManager.colors.text;
    }

    palette.buttonText: resolvedTextColor

    contentItem: RowLayout {
        spacing: control.contentSpacing

        MipoLoadingIndicator {
            active: control.loading
            orbSize: 22
            Layout.preferredWidth: visible ? 22 : 0
            Layout.preferredHeight: 22
        }

        Icon {
            visible: !control.loading && control.iconName.length > 0
            name: control.iconName
            size: control.iconSize
            color: control.resolvedTextColor
            Layout.preferredWidth: visible ? control.iconSize : 0
            Layout.preferredHeight: visible ? control.iconSize : 0
            opacity: control.enabled ? 1 : 0.5
        }

        Item {
            visible: !control.loading && control.iconName.length === 0 && String(control.icon.source).length > 0
            Layout.preferredWidth: visible ? (control.icon.width > 0 ? control.icon.width : 15) : 0
            Layout.preferredHeight: visible ? (control.icon.height > 0 ? control.icon.height : 15) : 0
            Image {
                anchors.fill: parent
                source: control.icon.source
                sourceSize.width: parent.width
                sourceSize.height: parent.height
                fillMode: Image.PreserveAspectFit
                smooth: true
                opacity: control.enabled ? 1 : 0.5
                layer.enabled: parent.visible && String(control.icon.source).length > 0
                layer.effect: MultiEffect {
                    colorization: 1.0
                    colorizationColor: control.resolvedTextColor
                }
            }
        }

        Label {
            visible: control.text.length > 0
            text: control.text
            color: control.resolvedTextColor
            font: control.font
            elide: Text.ElideRight
            verticalAlignment: Text.AlignVCenter
            horizontalAlignment: (control.iconName.length > 0 || String(control.icon.source).length > 0 || control.loading) ? Text.AlignLeft : Text.AlignHCenter
            Layout.fillWidth: true
        }
    }

    background: Rectangle {
        radius: control.resolvedRadius
        Rectangle {
            visible: control.btnStyle === "brutalist" && !control.flat && control.enabled
            z: -1
            x: 2; y: 2
            width: parent.width; height: parent.height
            radius: parent.radius
            color: control.isPrimary ? themeManager.colors.accent : (control.st.cardShadowColor || "#18181B")
        }
        gradient: control.enabled && control.isPrimary ? primaryGradient : null
        Gradient {
            id: primaryGradient
            orientation: Gradient.Horizontal
            GradientStop {
                position: 0.0
                color: control.down ? Qt.darker(themeManager.colors.brandGradientStart || "#161D35", 1.15)
                    : (control.hovered ? Qt.lighter(themeManager.colors.brandGradientStart || "#161D35", 1.12) : (themeManager.colors.brandGradientStart || "#161D35"))
            }
            GradientStop {
                position: 1.0
                color: control.down ? Qt.darker(themeManager.colors.brandGradientEnd || "#253B73", 1.15)
                    : (control.hovered ? Qt.lighter(themeManager.colors.brandGradientEnd || "#253B73", 1.1) : (themeManager.colors.brandGradientEnd || "#253B73"))
            }
        }
        Rectangle {
            visible: control.enabled && (control.isPrimary || control.btnStyle === "luxury")
            anchors.left: parent.left; anchors.right: parent.right; anchors.top: parent.top
            anchors.leftMargin: control.resolvedRadius; anchors.rightMargin: control.resolvedRadius; anchors.topMargin: 1
            height: 1
            opacity: control.down ? 0.35 : (control.isPrimary ? 0.75 : 0.45)
            gradient: Gradient {
                orientation: Gradient.Horizontal
                GradientStop { position: 0.0; color: "#85F5C469" }
                GradientStop { position: 0.5; color: "#70D8D5FF" }
                GradientStop { position: 1.0; color: "#507BA9FF" }
            }
        }
        color: {
            if (!control.enabled) return control.flat ? "transparent" : themeManager.colors.surfaceRaised;
            if (control.isPrimary) {
                if (control.down) return themeManager.colors.accent;
                return control.hovered ? themeManager.colors.accentHover : themeManager.colors.accentSolid;
            }
            if (control.isDanger) {
                return control.down || control.hovered ? themeManager.colors.dangerSurface : themeManager.colors.surfaceRaised;
            }
            if (control.down || control.isSelected) return control.accentSurfaceColor;
            if (control.hovered || control.visualFocus) return themeManager.colors.hover;
            return control.flat ? "transparent" : themeManager.colors.surfaceRaised;
        }
        border.width: {
            if (control.btnStyle === "brutalist" && !control.flat) return 1.5;
            if (control.btnStyle === "pill" && !control.isSelected && !control.isDanger && !control.hovered) return 0;
            if (control.isPrimary) return 1;
            if (control.flat && !control.hovered && !control.visualFocus && !control.down && !control.isSelected) return 0;
            return 1;
        }
        border.color: {
            if (!control.enabled) return themeManager.colors.borderSubtle;
            if (control.isPrimary) return control.hovered ? themeManager.colors.accentHover : themeManager.colors.accent;
            if (control.isDanger) return control.hovered ? themeManager.colors.danger : themeManager.colors.dangerBorder;
            if (control.visualFocus || control.down || control.isSelected) return control.accentColor;
            return control.hovered ? themeManager.colors.borderStrong : themeManager.colors.border;
        }
        opacity: control.enabled ? 1.0 : 0.62
        scale: control.down ? 0.98 : 1.0

        Behavior on color {
            enabled: !themeManager.reducedMotion
            ColorAnimation { duration: 130; easing.type: Easing.OutCubic }
        }
        Behavior on border.color {
            enabled: !themeManager.reducedMotion
            ColorAnimation { duration: 130; easing.type: Easing.OutCubic }
        }
        Behavior on scale {
            enabled: !themeManager.reducedMotion
            NumberAnimation { duration: 95; easing.type: Easing.OutCubic }
        }
    }
}
