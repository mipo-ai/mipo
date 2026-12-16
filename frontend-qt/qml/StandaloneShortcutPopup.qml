import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Popup {
    id: popup
    property var targetApp: null
    property bool showOpenStandalone: true

    signal openStandaloneRequested(var appData)
    signal revealRequested(var appData)
    signal createRequested(var appData)
    signal removeRequested(var appData)

    implicitWidth: 228
    width: 228
    contentWidth: 208
    padding: 10
    modal: false
    focus: true
    popupType: Qt.platform.os === "osx" ? Popup.Window : Popup.Item
    closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside

    background: Rectangle {
        radius: 12
        color: themeManager.colors.surfaceElevated
        border.color: themeManager.colors.borderStrong
        border.width: 1
    }

    contentItem: ColumnLayout {
        implicitWidth: 208
        width: 208
        spacing: 6

        MipoButton {
            visible: popup.showOpenStandalone
            Layout.fillWidth: true
            flat: true
            implicitHeight: 32
            iconName: "fullscreen"
            text: qsTr("作为独立子应用打开")
            onClicked: {
                var target = popup.targetApp;
                popup.close();
                if (target) popup.openStandaloneRequested(target);
            }
        }

        MipoButton {
            Layout.fillWidth: true
            flat: true
            implicitHeight: 32
            iconName: "folder"
            text: qsTr("显示独立子应用图标位置")
            onClicked: {
                var target = popup.targetApp;
                popup.close();
                if (target) popup.revealRequested(target);
            }
        }

        MipoButton {
            Layout.fillWidth: true
            flat: true
            implicitHeight: 32
            iconName: "sync"
            text: qsTr("重新生成独立子应用图标")
            onClicked: {
                var target = popup.targetApp;
                popup.close();
                if (target) popup.createRequested(target);
            }
        }

        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 1
            color: themeManager.colors.border
        }

        MipoButton {
            Layout.fillWidth: true
            variant: "danger"
            implicitHeight: 32
            text: qsTr("移除独立图标（保留应用）")
            onClicked: {
                var target = popup.targetApp;
                popup.close();
                if (target) popup.removeRequested(target);
            }
        }
    }
}
