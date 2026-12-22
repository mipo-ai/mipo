import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

MipoButton {
    id: root

    property bool iconOnly: false
    signal refreshRequested()

    flat: iconOnly
    cornerRadius: iconOnly ? 9 : 10
    implicitWidth: root.iconOnly ? 34 : Math.max(92, contentItem.implicitWidth + leftPadding + rightPadding)
    implicitHeight: root.iconOnly ? 34 : 36
    leftPadding: root.iconOnly ? 0 : 13
    rightPadding: root.iconOnly ? 0 : 13
    Accessible.name: root.text || qsTr("刷新")
    ToolTip.visible: root.hovered && root.iconOnly
    ToolTip.text: root.text || qsTr("刷新")
    ToolTip.delay: 350

    onClicked: if (!root.loading) root.refreshRequested()

    contentItem: RowLayout {
        spacing: root.iconOnly ? 0 : 7

        MipoLoadingIndicator {
            active: root.loading
            orbSize: 24
            Layout.alignment: Qt.AlignVCenter
        }
        Icon {
            visible: !root.loading
            id: refreshIcon
            Layout.alignment: root.iconOnly ? Qt.AlignCenter : Qt.AlignVCenter
            Layout.preferredWidth: size
            Layout.preferredHeight: size
            name: "sync"
            size: root.iconOnly ? 17 : 15
            color: root.hovered || root.down || root.loading ? themeManager.colors.accent : themeManager.colors.textSecondary
        }
        Label {
            visible: !root.iconOnly
            Layout.alignment: Qt.AlignVCenter
            text: root.text || qsTr("刷新")
            color: root.enabled ? themeManager.colors.text : themeManager.colors.faint
            font: root.font
        }
    }

}
