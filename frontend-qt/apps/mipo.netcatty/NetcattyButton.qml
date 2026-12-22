import QtQuick 6.8
import QtQuick.Controls 6.8

Button {
    id: btn

    property string variant: "default" // "default" | "primary" | "success" | "danger" | "ghost"
    property bool compact: false
    property color cBg: "#FFFFFF"
    property color cHover: "#E8EEFA"
    property color cBorder: "#DDE4F2"
    property color cText: "#0F172A"
    property color cAccent: "#3D5AF1"
    property color cAccentHover: "#2F4AE0"
    property color cSuccess: "#1D8A6B"
    property color cDanger: "#C83E52"

    implicitHeight: compact ? 28 : 34
    leftPadding: compact ? 10 : 14
    rightPadding: compact ? 10 : 14
    topPadding: 0
    bottomPadding: 0
    hoverEnabled: true
    opacity: enabled ? 1.0 : 0.45

    contentItem: Text {
        text: btn.text
        font.pixelSize: btn.compact ? 12 : 12
        font.weight: btn.variant === "primary" ? Font.DemiBold : Font.Medium
        color: (btn.variant === "primary" || btn.variant === "success" || btn.variant === "danger")
            ? "#FFFFFF"
            : btn.cText
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
    }

    background: Rectangle {
        radius: btn.compact ? 7 : 8
        color: {
            if (btn.variant === "primary") return btn.hovered ? btn.cAccentHover : btn.cAccent;
            if (btn.variant === "success") return btn.hovered ? Qt.lighter(btn.cSuccess, 1.1) : btn.cSuccess;
            if (btn.variant === "danger") return btn.hovered ? Qt.lighter(btn.cDanger, 1.1) : btn.cDanger;
            if (btn.variant === "ghost") return btn.hovered ? btn.cHover : "transparent";
            return btn.hovered ? btn.cHover : btn.cBg;
        }
        border.width: (btn.variant === "default") ? 1 : 0
        border.color: btn.cBorder
    }
}
