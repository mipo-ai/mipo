import QtQuick 6.8
import QtQuick.Controls 6.8

MipoButton {
    id: control

    iconSize: 18
    property string accessibleLabel: ""
    property bool badgeVisible: false
    property int badgeCount: 0
    property color badgeColor: themeManager.colors.accent

    implicitWidth: 34
    implicitHeight: 34
    leftPadding: 0
    rightPadding: 0
    topPadding: 0
    bottomPadding: 0
    padding: 0
    cornerRadius: 9
    flat: true
    Accessible.name: accessibleLabel || text
    Accessible.role: Accessible.Button
    ToolTip.visible: hovered && accessibleLabel.length > 0
    ToolTip.text: accessibleLabel
    ToolTip.delay: 350

    contentItem: Item {
        Icon {
            anchors.centerIn: parent
            name: control.iconName
            size: control.iconSize
            color: !control.enabled
                ? themeManager.colors.faint
                : (control.highlighted || control.checked || control.hovered
                   ? (control.highlighted || control.checked ? control.accentColor : themeManager.colors.text)
                   : themeManager.colors.textSecondary)
        }
        Rectangle {
            visible: control.badgeVisible && control.badgeCount <= 0
            width: 7
            height: 7
            radius: 4
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.rightMargin: 4
            anchors.topMargin: 4
            color: control.badgeColor
            border.width: 2
            border.color: themeManager.colors.chrome
        }
        Rectangle {
            visible: control.badgeCount > 0
            height: 15
            width: Math.max(15, badgeCountLabel.implicitWidth + 6)
            radius: 7.5
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.rightMargin: 1
            anchors.topMargin: 1
            color: control.badgeColor
            border.width: 1.5
            border.color: themeManager.colors.chrome
            Label {
                id: badgeCountLabel
                anchors.centerIn: parent
                text: control.badgeCount > 9 ? "9+" : String(control.badgeCount)
                color: "#ffffff"
                font.pixelSize: 9
                font.bold: true
            }
        }
    }
}
