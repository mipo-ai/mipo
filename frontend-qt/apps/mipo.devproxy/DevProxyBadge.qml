import QtQuick 6.8
import QtQuick.Controls 6.8

Rectangle {
    id: badgeRoot
    required property var ctx
    property string text: ""
    property string tone: "neutral" // "accent" | "success" | "warning" | "danger" | "cyan" | "neutral"
    property bool boldText: true

    radius: 6
    implicitWidth: badgeLbl.implicitWidth + 12
    implicitHeight: 20
    color: {
        if (badgeRoot.tone === "accent") return badgeRoot.ctx.cAccentSoft;
        if (badgeRoot.tone === "success") return badgeRoot.ctx.cSuccessSoft;
        if (badgeRoot.tone === "warning") return badgeRoot.ctx.cWarningSoft;
        if (badgeRoot.tone === "danger") return badgeRoot.ctx.cDangerSoft;
        if (badgeRoot.tone === "cyan") return badgeRoot.ctx.cCyanSoft;
        return badgeRoot.ctx.cCardAlt;
    }
    border.width: 1
    border.color: {
        if (badgeRoot.tone === "accent") return Qt.rgba(0.388, 0.4, 0.945, 0.28);
        if (badgeRoot.tone === "success") return Qt.rgba(0.063, 0.725, 0.506, 0.28);
        if (badgeRoot.tone === "warning") return Qt.rgba(0.961, 0.620, 0.043, 0.28);
        if (badgeRoot.tone === "danger") return Qt.rgba(0.937, 0.267, 0.267, 0.28);
        if (badgeRoot.tone === "cyan") return Qt.rgba(0.024, 0.714, 0.831, 0.28);
        return badgeRoot.ctx.cBorder;
    }

    Label {
        id: badgeLbl
        anchors.centerIn: parent
        text: badgeRoot.text
        font.pixelSize: 10
        font.bold: badgeRoot.boldText
        color: {
            if (badgeRoot.tone === "accent") return badgeRoot.ctx.isDark ? "#a5b4fc" : "#4f46e5";
            if (badgeRoot.tone === "success") return badgeRoot.ctx.cSuccess;
            if (badgeRoot.tone === "warning") return badgeRoot.ctx.cWarning;
            if (badgeRoot.tone === "danger") return badgeRoot.ctx.cDanger;
            if (badgeRoot.tone === "cyan") return badgeRoot.ctx.cCyan;
            return badgeRoot.ctx.cTextSec;
        }
    }
}
