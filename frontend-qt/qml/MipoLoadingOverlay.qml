import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Item {
    id: overlayRoot
    visible: active
    property bool active: false
    property string title: ""
    property string subtitle: ""
    property int orbSize: 136
    property bool dimBackground: false
    property bool compact: false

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
