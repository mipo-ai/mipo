import QtQuick 6.8
import QtQuick.Controls 6.8

ComboBox {
    id: combo
    required property var cadRoot
    implicitHeight: 28
    font.pixelSize: 11

    background: Rectangle {
        radius: 6
        color: combo.cadRoot.cInput
        border.color: combo.activeFocus || combo.pressed ? combo.cadRoot.cAccent : combo.cadRoot.cBorder
        border.width: 1
    }

    contentItem: Label {
        leftPadding: 8; rightPadding: 22
        text: combo.displayText; font: combo.font; color: combo.cadRoot.cText
        verticalAlignment: Text.AlignVCenter; elide: Text.ElideRight
    }

    indicator: Label {
        x: combo.width - width - 8; y: (combo.height - height) * 0.5
        text: "▾"; color: combo.cadRoot.cMuted; font.pixelSize: 11
    }

    delegate: ItemDelegate {
        required property var modelData
        required property int index
        width: combo.width
        highlighted: combo.highlightedIndex === index
        background: Rectangle {
            color: highlighted ? combo.cadRoot.cAccentBg : (hovered ? combo.cadRoot.cPanelAlt : combo.cadRoot.cPanel)
        }
        contentItem: Label {
            text: (typeof modelData === "object" && modelData !== null && combo.textRole)
                ? String(modelData[combo.textRole] !== undefined ? modelData[combo.textRole] : "")
                : String(modelData)
            color: highlighted ? combo.cadRoot.cAccent : combo.cadRoot.cText
            font.pixelSize: 11; elide: Text.ElideRight; verticalAlignment: Text.AlignVCenter
        }
    }

    popup: Popup {
        y: combo.height + 2; width: combo.width
        implicitHeight: contentItem.implicitHeight + 2; padding: 1
        background: Rectangle { radius: 6; color: combo.cadRoot.cPanel; border.color: combo.cadRoot.cBorder; border.width: 1 }
        contentItem: ListView {
            clip: true; implicitHeight: Math.min(220, contentHeight)
            model: combo.popup.visible ? combo.delegateModel : null
            currentIndex: combo.highlightedIndex
        }
    }
}
