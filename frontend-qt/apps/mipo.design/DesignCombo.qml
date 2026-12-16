import QtQuick 6.8
import QtQuick.Controls 6.8

ComboBox {
    id: combo
    readonly property bool darkMode: typeof themeManager !== "undefined" ? themeManager.dark : false
    readonly property var tc: typeof themeManager !== "undefined" && themeManager.colors ? themeManager.colors : ({})
    readonly property color cPanel: tc.surfaceElevated || tc.surface || (darkMode ? "#1c1f24" : "#ffffff")
    readonly property color cPanelAlt: tc.surfaceRaised || (darkMode ? "#23272e" : "#f8fafc")
    readonly property color cBorder: tc.border || (darkMode ? "#2e333c" : "#cbd5e1")
    readonly property color cText: tc.text || (darkMode ? "#f1f5f9" : "#0f172a")
    readonly property color cMuted: tc.muted || (darkMode ? "#94a3b8" : "#64748b")
    readonly property color cAccent: tc.accent || "#d97706"
    readonly property color cAccentBg: tc.accentSurface || (darkMode ? "#3b2810" : "#fef3c7")

    implicitHeight: 32
    leftPadding: 10
    rightPadding: 26
    font.pixelSize: 12

    HoverHandler { cursorShape: combo.enabled ? Qt.PointingHandCursor : Qt.ArrowCursor }

    background: Rectangle {
        radius: 8
        color: combo.popup.visible ? combo.cPanel : combo.cPanelAlt
        border.width: combo.activeFocus || combo.popup.visible ? 2 : 1
        border.color: combo.activeFocus || combo.popup.visible ? combo.cAccent : combo.cBorder
    }

    contentItem: Label {
        leftPadding: 2
        rightPadding: 4
        text: combo.displayText
        font: combo.font
        color: combo.cText
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
    }

    indicator: Label {
        x: combo.width - width - 10
        y: (combo.height - height) * 0.5
        text: "▾"
        color: combo.popup.visible || combo.hovered ? combo.cAccent : combo.cMuted
        font.pixelSize: 11
    }

    delegate: ItemDelegate {
        id: del
        required property var modelData
        required property int index
        width: combo.popup.width - 8
        height: 32
        highlighted: combo.highlightedIndex === index
        contentItem: Label {
            text: String(del.modelData !== undefined ? del.modelData : "")
            color: combo.currentIndex === del.index ? combo.cAccent : combo.cText
            font.pixelSize: 12
            font.weight: combo.currentIndex === del.index ? Font.DemiBold : Font.Normal
            elide: Text.ElideRight
            verticalAlignment: Text.AlignVCenter
        }
        background: Rectangle {
            radius: 6
            color: combo.currentIndex === del.index ? combo.cAccentBg : (del.hovered ? combo.cPanelAlt : "transparent")
        }
    }

    popup: Popup {
        y: combo.height + 4
        width: Math.max(combo.width, 148)
        implicitHeight: Math.min(contentItem.implicitHeight + 8, 240)
        padding: 4
        background: Rectangle {
            radius: 10
            color: combo.cPanel
            border.color: combo.cBorder
            border.width: 1
        }
        contentItem: ListView {
            clip: true
            implicitHeight: contentHeight
            model: combo.popup.visible ? combo.delegateModel : null
            currentIndex: combo.highlightedIndex
            spacing: 2
        }
    }
}
