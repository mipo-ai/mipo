import QtQuick 6.8
import QtQuick.Controls 6.8

Rectangle {
    id: badgeRoot
    required property var remote
    property string text: ""
    property string tone: "neutral" // accent | success | warning | danger | cyan | neutral

    radius: 6
    implicitWidth: badgeLbl.implicitWidth + 12
    implicitHeight: 20
    color: {
        if (tone === "accent") return badgeRoot.remote.cAccentSoft;
        if (tone === "success") return badgeRoot.remote.cSuccessSoft;
        if (tone === "warning") return badgeRoot.remote.cWarningSoft;
        if (tone === "danger") return badgeRoot.remote.cDangerSoft;
        if (tone === "cyan") return badgeRoot.remote.cCyanSoft;
        return badgeRoot.remote.cPanelAlt;
    }
    border.width: 1
    border.color: {
        if (tone === "accent") return badgeRoot.remote.cAccentBorder;
        if (tone === "success") return Qt.rgba(0.063, 0.725, 0.506, 0.35);
        if (tone === "warning") return Qt.rgba(0.961, 0.620, 0.043, 0.35);
        if (tone === "danger") return Qt.rgba(0.937, 0.267, 0.267, 0.35);
        if (tone === "cyan") return Qt.rgba(0.024, 0.714, 0.831, 0.35);
        return badgeRoot.remote.cBorder;
    }

    Label {
        id: badgeLbl
        anchors.centerIn: parent
        text: badgeRoot.text
        font.pixelSize: 10
        font.bold: true
        color: {
            if (badgeRoot.tone === "accent") return badgeRoot.remote.cAccent;
            if (badgeRoot.tone === "success") return badgeRoot.remote.cSuccess;
            if (badgeRoot.tone === "warning") return badgeRoot.remote.cWarning;
            if (badgeRoot.tone === "danger") return badgeRoot.remote.cDanger;
            if (badgeRoot.tone === "cyan") return badgeRoot.remote.cCyan;
            return badgeRoot.remote.cTextSec;
        }
    }
}
