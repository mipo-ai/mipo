import QtQuick 6.8
import QtQuick.Controls 6.8

ComboBox {
    id: control
    required property var ctx
    property bool compact: false

    implicitHeight: compact ? 28 : 34
    leftPadding: 10
    rightPadding: 30
    topPadding: 0
    bottomPadding: 0
    font.pixelSize: compact ? 11 : 12

    hoverEnabled: true
    HoverHandler {
        cursorShape: control.enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
    }

    contentItem: Label {
        leftPadding: 2
        rightPadding: 2
        text: control.displayText
        font: control.font
        color: control.enabled ? control.ctx.cText : control.ctx.cMuted
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
    }

    indicator: Canvas {
        id: chevronCanvas
        x: control.width - width - 10
        y: Math.round((control.height - height) / 2)
        width: 12
        height: 12
        rotation: control.popup.visible ? 180 : 0
        property color strokeColor: !control.enabled
            ? control.ctx.cMuted
            : (control.popup.visible || control.hovered ? control.ctx.cAccent : control.ctx.cMuted)

        onStrokeColorChanged: requestPaint()
        Component.onCompleted: requestPaint()
        onPaint: {
            var c = getContext("2d");
            c.reset();
            c.strokeStyle = strokeColor;
            c.lineWidth = 1.75;
            c.lineCap = "round";
            c.lineJoin = "round";
            c.beginPath();
            c.moveTo(2.5, 4.2);
            c.lineTo(6.0, 7.8);
            c.lineTo(9.5, 4.2);
            c.stroke();
        }
        Behavior on rotation {
            NumberAnimation { duration: 150; easing.type: Easing.OutCubic }
        }
    }

    background: Rectangle {
        radius: control.compact ? 7 : 9
        color: !control.enabled
            ? control.ctx.cPanelAlt
            : (control.popup.visible
                ? (control.ctx.isDark ? "#172342" : "#FFFFFF")
                : (control.hovered ? control.ctx.cHover : control.ctx.cPanelAlt))
        border.width: control.popup.visible || control.visualFocus ? 1.5 : 1
        border.color: !control.enabled
            ? control.ctx.cBorder
            : (control.popup.visible || control.visualFocus
                ? control.ctx.cAccent
                : (control.hovered ? control.ctx.cBorderStrong : control.ctx.cBorderStrong))
    }

    delegate: ItemDelegate {
        id: itemDelegate
        width: Math.max(0, control.popup.width - 12)
        height: control.compact ? 32 : 36
        highlighted: control.highlightedIndex === index
        hoverEnabled: true
        padding: 0

        readonly property bool isSelected: control.currentIndex === index
        readonly property string itemLabel: control.textRole
            ? (modelData !== undefined && modelData !== null && typeof modelData === "object" && modelData[control.textRole] !== undefined
                ? String(modelData[control.textRole])
                : (model && model[control.textRole] !== undefined ? String(model[control.textRole]) : String(modelData || "")))
            : String(modelData !== undefined ? modelData : "")

        HoverHandler {
            cursorShape: Qt.PointingHandCursor
        }

        contentItem: Item {
            anchors.fill: parent
            Label {
                anchors.left: parent.left
                anchors.leftMargin: 10
                anchors.right: checkMark.visible ? checkMark.left : parent.right
                anchors.rightMargin: checkMark.visible ? 8 : 10
                anchors.verticalCenter: parent.verticalCenter
                text: itemDelegate.itemLabel
                color: itemDelegate.isSelected
                    ? (control.ctx.isDark ? "#E8EEFF" : control.ctx.cAccent)
                    : ((itemDelegate.hovered || itemDelegate.highlighted) ? control.ctx.cText : control.ctx.cTextSec)
                font.pixelSize: control.compact ? 11 : 12
                font.weight: itemDelegate.isSelected ? Font.DemiBold : Font.Normal
                elide: Text.ElideRight
            }
            Label {
                id: checkMark
                visible: itemDelegate.isSelected
                anchors.right: parent.right
                anchors.rightMargin: 10
                anchors.verticalCenter: parent.verticalCenter
                text: "✓"
                font.pixelSize: control.compact ? 11 : 12
                font.bold: true
                color: control.ctx.cAccent
            }
        }

        background: Rectangle {
            radius: 7
            color: itemDelegate.isSelected
                ? (control.ctx.isDark ? "#1B2A52" : control.ctx.cAccentSoft)
                : ((itemDelegate.hovered || itemDelegate.highlighted)
                    ? control.ctx.cHover
                    : "transparent")
            border.width: itemDelegate.isSelected ? 1 : 0
            border.color: itemDelegate.isSelected
                ? Qt.rgba(control.ctx.cAccent.r, control.ctx.cAccent.g, control.ctx.cAccent.b, control.ctx.isDark ? 0.55 : 0.35)
                : "transparent"
        }
    }

    popup: Popup {
        y: control.height + 6
        width: Math.max(control.width, 160)
        implicitHeight: Math.min(popupList.contentHeight + 12, 340)
        padding: 6
        closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutsideParent

        contentItem: ListView {
            id: popupList
            clip: true
            implicitHeight: contentHeight
            model: control.popup.visible ? control.delegateModel : null
            currentIndex: control.highlightedIndex
            spacing: 3
            boundsBehavior: Flickable.StopAtBounds
            ScrollIndicator.vertical: ScrollIndicator {
                contentItem: Rectangle {
                    visible: popupList.contentHeight > popupList.height + 2
                    implicitWidth: 4
                    radius: 2
                    color: control.ctx.isDark ? "#334778" : "#CBD5E1"
                }
            }
        }

        background: Rectangle {
            radius: 11
            color: control.ctx.isDark ? "#111A30" : "#FFFFFF"
            border.width: 1
            border.color: control.ctx.cBorderStrong
        }
    }
}
