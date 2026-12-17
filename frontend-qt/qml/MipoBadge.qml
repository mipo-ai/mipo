import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Rectangle {
    id: badge

    property string text: ""
    property string tone: "neutral" // neutral | accent | success | warning | danger | info | purple | custom
    property color customColor: themeManager.colors.accent
    property bool dot: false
    property string iconName: ""
    property int fontSize: 11
    property bool compact: false

    readonly property color resolvedCustomFg: {
        var c = badge.customColor;
        if (themeManager.dark && c.hslLightness < 0.60) {
            return Qt.hsla(c.hslHue, Math.min(0.95, Math.max(0.55, c.hslSaturation)), 0.68, c.a);
        }
        if (!themeManager.dark && c.hslLightness > 0.52) {
            return Qt.hsla(c.hslHue, Math.min(0.90, c.hslSaturation), 0.40, c.a);
        }
        return c;
    }

    readonly property color resolvedFg: {
        if (tone === "accent") return themeManager.colors.accentText;
        if (tone === "success") return themeManager.colors.success;
        if (tone === "warning") return themeManager.colors.warning;
        if (tone === "danger") return themeManager.colors.dangerText;
        if (tone === "info") return themeManager.colors.info;
        if (tone === "purple") return themeManager.colors.purple;
        if (tone === "custom") return badge.resolvedCustomFg;
        return themeManager.colors.textSecondary;
    }

    readonly property color resolvedBg: {
        if (tone === "accent") return themeManager.colors.accentSurface;
        if (tone === "success") return themeManager.colors.successSurface;
        if (tone === "warning") return themeManager.colors.warningSurface;
        if (tone === "danger") return themeManager.colors.dangerSurface;
        if (tone === "info") return themeManager.colors.infoSurface;
        if (tone === "purple") return themeManager.colors.purpleSurface;
        if (tone === "custom") return Qt.alpha(badge.resolvedFg, themeManager.dark ? 0.16 : 0.10);
        return themeManager.colors.badgeNeutral;
    }

    readonly property color resolvedBorder: {
        if (tone === "accent") return themeManager.colors.accentBorder;
        if (tone === "success") return themeManager.colors.successBorder;
        if (tone === "warning") return themeManager.colors.warningBorder;
        if (tone === "danger") return themeManager.colors.dangerBorder;
        if (tone === "info") return themeManager.colors.infoBorder;
        if (tone === "purple") return themeManager.colors.purpleBorder;
        if (tone === "custom") return Qt.alpha(badge.resolvedFg, themeManager.dark ? 0.38 : 0.30);
        return themeManager.colors.badgeNeutralBorder;
    }

    implicitWidth: contentRow.implicitWidth + (compact ? 14 : 18)
    implicitHeight: compact ? 22 : 25
    radius: height / 2
    color: resolvedBg
    border.color: resolvedBorder
    border.width: 1
    clip: true

    RowLayout {
        id: contentRow
        anchors.centerIn: parent
        width: Math.min(implicitWidth, Math.max(0, badge.width - (badge.compact ? 10 : 14)))
        spacing: 5

        Rectangle {
            visible: badge.dot
            Layout.preferredWidth: 6
            Layout.preferredHeight: 6
            radius: 3
            color: badge.resolvedFg
        }

        Icon {
            visible: badge.iconName.length > 0
            name: badge.iconName
            size: badge.compact ? 11 : 12
            color: badge.resolvedFg
        }

        Label {
            Layout.fillWidth: true
            text: badge.text
            color: badge.resolvedFg
            font.pixelSize: badge.fontSize
            font.weight: Font.Medium
            elide: Text.ElideRight
        }
    }
}
