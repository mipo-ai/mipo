import QtQuick 6.8
import QtQuick.Controls 6.8

Row {
    id: strip

    property var items: []
    property var activeKey: ""
    property int pillHeight: 28
    property int iconSize: 14
    property bool alwaysShowLabels: false

    signal itemSelected(var key, int index)

    spacing: 4

    Repeater {
        model: strip.items
        delegate: Row {
            id: slot
            required property var modelData
            required property int index

            readonly property var prevItem: slot.index > 0 && strip.items ? strip.items[slot.index - 1] : null
            readonly property bool showGroupDivider: Boolean(
                slot.prevItem
                && slot.prevItem.group !== undefined
                && slot.modelData.group !== undefined
                && String(slot.prevItem.group) !== String(slot.modelData.group)
            )
            readonly property bool isCurrent: String(slot.modelData.key) === String(strip.activeKey)
            readonly property string tabLabel: String(slot.modelData.label || "")
            readonly property string badgeText: (slot.modelData.badge !== undefined && slot.modelData.badge !== null && String(slot.modelData.badge).length > 0)
                ? String(slot.modelData.badge)
                : ""
            readonly property string displayText: badgeText.length > 0 ? (tabLabel + " (" + badgeText + ")") : tabLabel
            readonly property string tooltipText: (slot.modelData.tooltip && String(slot.modelData.tooltip).length > 0)
                ? String(slot.modelData.tooltip)
                : displayText
            readonly property bool hasDot: slot.modelData.badgeDot === true

            spacing: 4
            anchors.verticalCenter: parent.verticalCenter

            Item {
                visible: slot.showGroupDivider
                width: 11
                height: strip.pillHeight
                anchors.verticalCenter: parent.verticalCenter

                Rectangle {
                    anchors.centerIn: parent
                    width: 1
                    height: Math.max(12, strip.pillHeight - 13)
                    color: themeManager.colors.borderSubtle
                }
            }

            Rectangle {
                id: pill
                objectName: slot.modelData.objectName ? String(slot.modelData.objectName) : ""
                readonly property real collapsedWidth: Math.max(30, strip.pillHeight + 2)
                readonly property real expandedWidth: Math.max(collapsedWidth, 10 + strip.iconSize + 6 + textMetrics.advanceWidth + 11)
                width: (slot.isCurrent || strip.alwaysShowLabels) ? expandedWidth : collapsedWidth
                height: strip.pillHeight
                radius: 8
                anchors.verticalCenter: parent.verticalCenter
                clip: true
                color: slot.isCurrent
                    ? themeManager.colors.accentSurface
                    : (pillMouse.containsMouse ? themeManager.colors.hover : "transparent")
                border.width: (slot.isCurrent || pillMouse.containsMouse) ? 1 : 0
                border.color: slot.isCurrent
                    ? themeManager.colors.accentBorder
                    : themeManager.colors.borderSubtle

                Accessible.role: Accessible.PageTab
                Accessible.name: slot.displayText
                Accessible.checked: slot.isCurrent

                Behavior on width {
                    enabled: !themeManager.reducedMotion
                    NumberAnimation { duration: 150; easing.type: Easing.OutCubic }
                }
                Behavior on color {
                    enabled: !themeManager.reducedMotion
                    ColorAnimation { duration: 120 }
                }

                TextMetrics {
                    id: textMetrics
                    font.pixelSize: 12
                    font.weight: Font.DemiBold
                    text: slot.displayText
                }

                Row {
                    anchors.centerIn: parent
                    spacing: (slot.isCurrent || strip.alwaysShowLabels) ? 6 : 0

                    Icon {
                        name: String(slot.modelData.icon || "layers")
                        size: strip.iconSize
                        anchors.verticalCenter: parent.verticalCenter
                        color: slot.isCurrent
                            ? themeManager.colors.accent
                            : (pillMouse.containsMouse ? themeManager.colors.text : themeManager.colors.textSecondary)
                    }

                    Label {
                        visible: slot.isCurrent || strip.alwaysShowLabels
                        anchors.verticalCenter: parent.verticalCenter
                        text: slot.displayText
                        color: themeManager.colors.text
                        font.pixelSize: 12
                        font.weight: Font.DemiBold
                    }
                }

                Rectangle {
                    visible: !slot.isCurrent && !strip.alwaysShowLabels && slot.hasDot
                    width: 6
                    height: 6
                    radius: 3
                    anchors.top: parent.top
                    anchors.right: parent.right
                    anchors.topMargin: 4
                    anchors.rightMargin: 4
                    color: themeManager.colors.accent
                }

                MouseArea {
                    id: pillMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: strip.itemSelected(slot.modelData.key, slot.index)
                }

                ToolTip.visible: !slot.isCurrent && pillMouse.containsMouse && !strip.alwaysShowLabels
                ToolTip.text: slot.tooltipText
                ToolTip.delay: 180
            }
        }
    }
}
