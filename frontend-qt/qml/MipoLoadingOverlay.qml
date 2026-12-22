import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Item {
    id: overlayRoot
    readonly property bool showing: active && delayReady
    opacity: showing ? 1.0 : 0.0
    visible: showing || opacity > 0.01
    property bool active: false
    property int showDelayMs: 0
    property bool delayReady: showDelayMs <= 0
    property string title: ""
    property string subtitle: ""
    property int orbSize: 136
    property bool dimBackground: false
    property bool compact: false

    Behavior on opacity {
        enabled: typeof themeManager === "undefined" || !themeManager || !themeManager.reducedMotion
        NumberAnimation { duration: 120; easing.type: Easing.OutCubic }
    }

    onActiveChanged: {
        if (!active) {
            showDelayTimer.stop();
            delayReady = (showDelayMs <= 0);
        } else if (showDelayMs <= 0) {
            delayReady = true;
        } else {
            delayReady = false;
            showDelayTimer.restart();
        }
    }

    Timer {
        id: showDelayTimer
        interval: Math.max(1, overlayRoot.showDelayMs)
        repeat: false
        onTriggered: overlayRoot.delayReady = true
    }

    Rectangle {
        anchors.fill: parent
        visible: overlayRoot.dimBackground
        color: themeManager.dark ? Qt.rgba(0.02, 0.04, 0.09, 0.42) : Qt.rgba(0.95, 0.97, 1.0, 0.52)
    }
    ColumnLayout {
        anchors.centerIn: parent
        width: Math.min(parent.width, 340)
        spacing: overlayRoot.compact ? 8 : 10
        MipoLoadingIndicator {
            Layout.alignment: Qt.AlignHCenter
            active: overlayRoot.showing
            orbSize: overlayRoot.orbSize
        }
        Label {
            visible: overlayRoot.title.length > 0
            Layout.fillWidth: true
            text: overlayRoot.title
            color: themeManager.colors.text
            font.pixelSize: overlayRoot.compact ? 13 : 15
            font.weight: Font.DemiBold
            wrapMode: Text.WordWrap
            horizontalAlignment: Text.AlignHCenter
        }
        Label {
            visible: overlayRoot.subtitle.length > 0
            Layout.fillWidth: true
            text: overlayRoot.subtitle
            color: themeManager.colors.muted
            font.pixelSize: 12
            wrapMode: Text.WordWrap
            horizontalAlignment: Text.AlignHCenter
        }
    }
}
