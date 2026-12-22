import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Window 6.8

Item {
    id: host
    width: 0
    height: 0
    visible: false

    property var targetWindow: null
    property var qtToolTip: null
    property string activeText: ""
    property bool attachedReady: false

    function hideBubble() {
        activeText = "";
        if (tipWin.visible) {
            tipWin.visible = false;
        }
    }

    function reposition() {
        var tt = host.qtToolTip;
        var win = host.targetWindow || host.Window.window;
        if (!tt || !win || !win.visible || !tt.visible) {
            hideBubble();
            return;
        }
        var txt = String(tt.text || "").trim();
        var anchor = tt.parent;
        if (txt.length === 0 || !anchor || !anchor.visible) {
            hideBubble();
            return;
        }
        if (host.activeText !== txt) {
            host.activeText = txt;
            Qt.callLater(host.reposition);
            return;
        }

        var tipW = Math.max(44, Math.ceil(bubble.implicitWidth) + 8);
        var tipH = Math.max(30, Math.ceil(bubble.implicitHeight) + 8);
        var globalOrigin = anchor.mapToGlobal(0, 0);
        var winOrigin = win.contentItem ? anchor.mapToItem(win.contentItem, 0, 0) : ({ x: 0, y: 120 });
        var aw = anchor.width > 0 ? anchor.width : 32;
        var ah = anchor.height > 0 ? anchor.height : 28;

        var scr = win.screen;
        var minX = scr ? (scr.virtualX + 6) : 6;
        var minY = scr ? (scr.virtualY + 6) : 6;
        var maxX = scr ? (scr.virtualX + scr.desktopAvailableWidth - 6) : 1434;
        var maxY = scr ? (scr.virtualY + scr.desktopAvailableHeight - 6) : 894;

        var gx = Math.round(globalOrigin.x + (aw - tipW) / 2);
        var gy;
        if (winOrigin.x < 84 && aw <= 76 && winOrigin.y >= 88) {
            gx = Math.round(globalOrigin.x + aw + 6);
            gy = Math.round(globalOrigin.y + (ah - tipH) / 2);
        } else if (winOrigin.y < 108) {
            gy = Math.round(globalOrigin.y + ah + 4);
        } else {
            gy = Math.round(globalOrigin.y - tipH - 4);
            if (gy < minY) {
                gy = Math.round(globalOrigin.y + ah + 4);
            }
        }
        gx = Math.max(minX, Math.min(gx, maxX - tipW));
        gy = Math.max(minY, Math.min(gy, maxY - tipH));

        tipWin.width = tipW;
        tipWin.height = tipH;
        tipWin.x = gx;
        tipWin.y = gy;
        if (!tipWin.visible) {
            tipWin.visible = true;
        }
    }

    function installHook() {
        if (attachedReady) return;
        var tt = host.ToolTip.toolTip;
        if (!tt) return;
        attachedReady = true;
        host.qtToolTip = tt;
        // Neutralize Qt Quick Controls' in-scene ToolTip popup without warnings so native WebViews never clip or bleed over a white box.
        tt.opacity = 0;
        tt.padding = 0;
        tt.margins = 0;
        tt.width = 0;
        tt.height = 0;
        if (tt.background) tt.background.visible = false;
        if (tt.contentItem) tt.contentItem.visible = false;
    }

    Component.onCompleted: {
        Qt.callLater(installHook);
    }

    Component.onDestruction: {
        hideBubble();
    }

    Connections {
        target: host.qtToolTip
        ignoreUnknownSignals: true
        function onVisibleChanged() {
            host.reposition();
            if (host.qtToolTip && host.qtToolTip.visible) {
                Qt.callLater(host.reposition);
            }
        }
        function onTextChanged() {
            host.reposition();
            if (host.qtToolTip && host.qtToolTip.visible) {
                Qt.callLater(host.reposition);
            }
        }
        function onParentChanged() {
            host.reposition();
            if (host.qtToolTip && host.qtToolTip.visible) {
                Qt.callLater(host.reposition);
            }
        }
    }

    Connections {
        target: host.targetWindow || host.Window.window
        ignoreUnknownSignals: true
        function onVisibleChanged() {
            var win = host.targetWindow || host.Window.window;
            if (!win || !win.visible) host.hideBubble();
        }
    }

    Text {
        id: measureText
        visible: false
        font.pixelSize: 12
        font.weight: Font.Medium
        text: host.activeText
    }

    Window {
        id: tipWin
        objectName: "mipoToolTipFloatingWindow"
        visible: false
        flags: Qt.ToolTip | Qt.FramelessWindowHint | Qt.WindowDoesNotAcceptFocus | Qt.WindowTransparentForInput
        color: "transparent"
        transientParent: host.targetWindow || host.Window.window

        Rectangle {
            id: bubble
            x: 4
            y: 4
            implicitWidth: Math.ceil(tipText.width) + 20
            implicitHeight: Math.ceil(tipText.paintedHeight > 0 ? tipText.paintedHeight : tipText.implicitHeight) + 14
            width: implicitWidth
            height: implicitHeight
            radius: 9
            color: themeManager.colors.surfaceElevated
            border.width: 1
            border.color: themeManager.colors.borderStrong

            Label {
                id: tipText
                x: 10
                y: 7
                width: Math.min(312, Math.max(12, Math.ceil(measureText.implicitWidth) + 2))
                text: host.activeText
                color: themeManager.colors.text
                font.pixelSize: 12
                font.weight: Font.Medium
                wrapMode: Text.Wrap
            }
        }
    }
}
