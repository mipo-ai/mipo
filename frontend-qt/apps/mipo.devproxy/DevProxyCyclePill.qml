import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Rectangle {
    id: dPill
    required property var ctx
    property var options: []
    property var values: []
    property string currentValue: ""
    property string tone: "accent"
    signal selected(string value)

    readonly property int currentIdx: {
        var idx = dPill.values.indexOf(dPill.currentValue);
        return idx >= 0 ? idx : 0;
    }
    readonly property string displayLabel: dPill.options.length > dPill.currentIdx ? dPill.options[dPill.currentIdx] : dPill.currentValue

    implicitWidth: pillRow.implicitWidth + 16
    implicitHeight: 26
    radius: 7
    color: pillMouse.containsMouse ? dPill.ctx.cHover : (dPill.tone === "accent" ? dPill.ctx.cAccentSoft : dPill.ctx.cCardAlt)
    border.width: 1
    border.color: pillMouse.containsMouse ? dPill.ctx.cAccent : dPill.ctx.cBorder

    RowLayout {
        id: pillRow
        anchors.centerIn: parent
        spacing: 5
        Label {
            text: dPill.displayLabel
            color: dPill.tone === "accent" ? (dPill.ctx.isDark ? "#c7d2fe" : dPill.ctx.cAccent) : dPill.ctx.cText
            font.pixelSize: 11
            font.bold: true
        }
        Label {
            text: "▾"
            color: dPill.ctx.cMuted
            font.pixelSize: 10
        }
    }

    MouseArea {
        id: pillMouse
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        onClicked: {
            if (dPill.values.length === 0) return;
            var nextIdx = (dPill.currentIdx + 1) % dPill.values.length;
            dPill.selected(dPill.values[nextIdx]);
        }
    }
}
