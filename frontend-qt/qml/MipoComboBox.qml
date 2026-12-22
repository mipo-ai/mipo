import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Effects

ComboBox {
    id: control

    implicitHeight: 38
    leftPadding: 12
    rightPadding: 32
    font.pixelSize: 13

    HoverHandler {
        cursorShape: control.enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
    }

    contentItem: Label {
        leftPadding: 2
        rightPadding: 4
        text: control.displayText
        font: control.font
        color: control.enabled ? themeManager.colors.text : themeManager.colors.faint
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
    }

    indicator: Icon {
        x: control.width - width - 11
        y: (control.height - height) / 2
        name: "chevron-right"
        size: 12
        rotation: control.popup.visible ? 270 : 90
        color: control.popup.visible || control.hovered ? themeManager.colors.accent : themeManager.colors.muted

        Behavior on rotation {
            enabled: !themeManager.reducedMotion
            NumberAnimation { duration: 150; easing.type: Easing.OutCubic }
        }
    }

    background: Rectangle {
        radius: 10
        color: !control.enabled
            ? themeManager.colors.surfaceRaised
            : (control.popup.visible
                ? themeManager.colors.surfaceElevated
                : (control.hovered ? themeManager.colors.hover : themeManager.colors.input))
        border.width: control.visualFocus || control.popup.visible ? 2 : 1
        border.color: control.visualFocus || control.popup.visible
            ? themeManager.colors.accent
            : (control.hovered ? themeManager.colors.borderStrong : themeManager.colors.border)

        Behavior on color {
            enabled: !themeManager.reducedMotion
            ColorAnimation { duration: 120; easing.type: Easing.OutCubic }
        }
        Behavior on border.color {
            enabled: !themeManager.reducedMotion
            ColorAnimation { duration: 120; easing.type: Easing.OutCubic }
        }
    }

    delegate: ItemDelegate {
        id: itemDelegate
        width: control.popup.width - 12
        height: 34
        highlighted: control.highlightedIndex === index

        contentItem: Row {
            spacing: 8
            leftPadding: 6
            rightPadding: 6
            Label {
                anchors.verticalCenter: parent.verticalCenter
                width: itemDelegate.width - 28
                text: control.textRole
                    ? (modelData !== undefined && modelData !== null && typeof modelData === "object" && modelData[control.textRole] !== undefined
                        ? modelData[control.textRole]
                        : (model && model[control.textRole] !== undefined ? model[control.textRole] : String(modelData || "")))
                    : String(modelData !== undefined ? modelData : "")
                color: control.currentIndex === index
                    ? themeManager.colors.accentText
                    : themeManager.colors.text
                font.pixelSize: 13
                font.weight: control.currentIndex === index ? Font.DemiBold : Font.Normal
                elide: Text.ElideRight
            }
            Rectangle {
                visible: control.currentIndex === index
                anchors.verticalCenter: parent.verticalCenter
                width: 6
                height: 6
                radius: 3
                color: themeManager.colors.accent
            }
        }

        background: Rectangle {
            radius: 7
            color: control.currentIndex === index
                ? themeManager.colors.accentSurface
                : (itemDelegate.hovered || itemDelegate.highlighted ? themeManager.colors.hover : "transparent")
        }
    }

    popup: Popup {
        y: control.height + 5
        width: Math.max(control.width, 148)
        implicitHeight: Math.min(contentItem.implicitHeight + 12, 280)
        padding: 6

        contentItem: ListView {
            clip: true
            implicitHeight: contentHeight
            model: control.popup.visible ? control.delegateModel : null
            currentIndex: control.highlightedIndex
            spacing: 2
            ScrollIndicator.vertical: ScrollIndicator {}
        }

        background: Rectangle {
            radius: 12
            color: themeManager.colors.surfaceElevated
            border.color: themeManager.colors.borderStrong
            border.width: 1
            layer.enabled: true
            layer.effect: MultiEffect {
                shadowEnabled: true
                shadowColor: themeManager.colors.shadow
                shadowBlur: 0.45
                shadowVerticalOffset: 8
            }
        }
    }
}
