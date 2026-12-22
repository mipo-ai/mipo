import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Window 6.8

// Cross-platform popup host that stays reliably above native WebView child windows
// (WebView2 on Windows, WebKitGTK on Linux, WKWebView on macOS).
//
// On Windows/Linux, Qt Quick Controls' Popup.Window (QQuickPopupWindow) drops clicks
// or clips width inside frameless windows, while Popup.Item is clipped behind native
// WS_CHILD WebView2/WebKitGTK HWNDs. Using a dedicated top-level owned Window
// (Qt.Tool | Qt.FramelessWindowHint) solves both: true OS top-level Z-order above
// WebView with full standard QQuickWindow input handling and opaque theme surface.
Item {
    id: floatingRoot
    width: 0
    height: 0

    property var browser: null
    property int popupWidth: 248
    property int popupHeight: 0          // 0 = auto from loaded content implicitHeight
    property int maxPopupHeight: 620
    property int contentPadding: 8
    property int cornerRadius: 11
    property bool focusable: true        // false for omnibox dropdown (does not steal input focus)
    property bool modalMode: false
    property bool useFloatingWindow: Qt.platform.os !== "osx"
    property Component contentComponent: null

    property bool opened: false
    property double lastClosedAt: 0
    property double _openedAt: 0
    property var _anchorItem: null
    property real _localX: 0
    property real _localY: 0
    property bool _centeredMode: false

    readonly property var contentItemInstance: useFloatingWindow
        ? (winLoader.item ? winLoader.item.loadedContent : null)
        : (popupLoader.item ? popupLoader.item.loadedContent : null)

    signal aboutToOpen()
    signal popupOpened()
    signal popupClosed()

    function _hostWindowFor() {
        return floatingRoot.Window.window || null;
    }

    function _computedHeight(hostWin) {
        var maxH = floatingRoot.maxPopupHeight;
        if (hostWin && hostWin.screen && hostWin.screen.desktopAvailableHeight > 120) {
            maxH = Math.min(maxH, Math.floor(hostWin.screen.desktopAvailableHeight - 32));
        }
        var desired = floatingRoot.popupHeight > 0
            ? floatingRoot.popupHeight
            : (contentItemInstance ? (Math.ceil(contentItemInstance.implicitHeight) + floatingRoot.contentPadding * 2 + 2) : 160);
        return Math.max(44, Math.min(maxH, desired));
    }

    function _positionWindow(win, anchor, localX, localY, centered) {
        var hostWin = _hostWindowFor();
        if (hostWin) {
            win.transientParent = hostWin;
        }
        var w = Math.max(120, floatingRoot.popupWidth);
        var h = _computedHeight(hostWin);
        win.width = w;
        win.height = h;

        var gx = 0;
        var gy = 0;
        if (anchor && typeof anchor.mapToGlobal === "function") {
            var pt = anchor.mapToGlobal(localX, localY);
            gx = pt.x;
            gy = pt.y;
        } else if (hostWin) {
            gx = hostWin.x + localX;
            gy = hostWin.y + localY;
        }

        if (hostWin && hostWin.screen) {
            var scr = hostWin.screen;
            var minX = scr.virtualX + 6;
            var maxX = scr.virtualX + scr.desktopAvailableWidth - w - 6;
            var minY = scr.virtualY + 6;
            var maxY = scr.virtualY + scr.desktopAvailableHeight - h - 6;
            if (maxX >= minX) gx = Math.max(minX, Math.min(gx, maxX));
            if (gy > maxY && !centered && anchor && typeof anchor.mapToGlobal === "function") {
                var abovePt = anchor.mapToGlobal(localX, -h - 4);
                if (abovePt.y >= minY) {
                    gy = abovePt.y;
                } else if (maxY >= minY) {
                    gy = Math.max(minY, Math.min(gy, maxY));
                }
            } else if (maxY >= minY) {
                gy = Math.max(minY, Math.min(gy, maxY));
            }
        }

        win.x = Math.round(gx);
        win.y = Math.round(gy);
    }

    function openAt(anchor, localX, localY) {
        _anchorItem = anchor || floatingRoot.browser || floatingRoot.parent;
        _localX = Number(localX || 0);
        _localY = Number(localY || 0);
        _centeredMode = false;
        aboutToOpen();

        if (useFloatingWindow) {
            var win = winLoader.item;
            if (!win) return;
            _positionWindow(win, _anchorItem, _localX, _localY, false);
            _openedAt = Date.now();
            opened = true;
            win.visible = true;
            win.raise();
            if (focusable) win.requestActivate();
            popupOpened();
            // Re-sync height once QML finishes any layout pass for dynamic models.
            Qt.callLater(function() {
                if (floatingRoot.opened && winLoader.item && winLoader.item.visible) {
                    _positionWindow(winLoader.item, _anchorItem, _localX, _localY, false);
                }
            });
            return;
        }

        var pop = popupLoader.item;
        if (!pop) return;
        pop.parent = _anchorItem;
        pop.x = _localX;
        pop.y = _localY;
        _openedAt = Date.now();
        pop.open();
    }

    function openCentered(hostItem, topOffset) {
        var target = hostItem || floatingRoot.browser || floatingRoot.parent;
        var tw = target ? target.width : 800;
        var w = Math.min(floatingRoot.popupWidth, Math.max(240, tw - 40));
        floatingRoot.popupWidth = w;
        var lx = Math.max(0, Math.round((tw - w) / 2));
        var ly = Number(topOffset !== undefined ? topOffset : 44);
        _anchorItem = target;
        _localX = lx;
        _localY = ly;
        _centeredMode = true;
        aboutToOpen();

        if (useFloatingWindow) {
            var win = winLoader.item;
            if (!win) return;
            _positionWindow(win, target, lx, ly, true);
            _openedAt = Date.now();
            opened = true;
            win.visible = true;
            win.raise();
            if (focusable) win.requestActivate();
            popupOpened();
            return;
        }

        var pop = popupLoader.item;
        if (!pop) return;
        pop.parent = target;
        pop.x = lx;
        pop.y = ly;
        _openedAt = Date.now();
        pop.open();
    }

    function updatePosition() {
        if (!opened || !useFloatingWindow || !winLoader.item || !winLoader.item.visible) return;
        _positionWindow(winLoader.item, _anchorItem, _localX, _localY, _centeredMode);
    }

    function close() {
        if (useFloatingWindow) {
            var wasOpen = opened || (winLoader.item && winLoader.item.visible);
            if (winLoader.item && winLoader.item.visible) {
                winLoader.item.visible = false;
            }
            if (wasOpen) {
                opened = false;
                lastClosedAt = Date.now();
                popupClosed();
            }
            return;
        }

        if (popupLoader.item && popupLoader.item.opened) {
            popupLoader.item.close();
        } else if (opened) {
            opened = false;
            lastClosedAt = Date.now();
            popupClosed();
        }
    }

    onVisibleChanged: {
        if (!visible && opened) close();
    }
    Component.onDestruction: {
        if (winLoader.item && winLoader.item.visible) {
            winLoader.item.visible = false;
        }
    }

    Connections {
        target: floatingRoot.browser
        ignoreUnknownSignals: true
        function onVisibleChanged() {
            if (floatingRoot.opened && floatingRoot.browser && !floatingRoot.browser.visible) {
                floatingRoot.close();
            }
        }
        function onWorkspaceActiveChanged() {
            if (floatingRoot.opened && floatingRoot.browser && !floatingRoot.browser.workspaceActive) {
                floatingRoot.close();
            }
        }
    }

    Connections {
        target: floatingRoot.Window.window
        ignoreUnknownSignals: true
        function onVisibleChanged() {
            if (floatingRoot.opened && floatingRoot.Window.window && !floatingRoot.Window.window.visible) {
                floatingRoot.close();
            }
        }
        function onXChanged() {
            if (floatingRoot.opened && floatingRoot.useFloatingWindow) {
                if (floatingRoot.focusable) floatingRoot.close();
                else floatingRoot.updatePosition();
            }
        }
        function onYChanged() {
            if (floatingRoot.opened && floatingRoot.useFloatingWindow) {
                if (floatingRoot.focusable) floatingRoot.close();
                else floatingRoot.updatePosition();
            }
        }
        function onWidthChanged() {
            if (floatingRoot.opened && floatingRoot.useFloatingWindow) floatingRoot.close();
        }
        function onHeightChanged() {
            if (floatingRoot.opened && floatingRoot.useFloatingWindow) floatingRoot.close();
        }
        function onActiveChanged() {
            if (floatingRoot.opened && floatingRoot.useFloatingWindow && !floatingRoot.focusable && floatingRoot.Window.window && !floatingRoot.Window.window.active) {
                floatingRoot.close();
            }
        }
    }

    // Windows / Linux: dedicated top-level owned Window (guaranteed above WebView2 / WebKitGTK)
    Loader {
        id: winLoader
        active: floatingRoot.useFloatingWindow
        sourceComponent: Component {
            Window {
                id: win
                visible: false
                width: Math.max(120, floatingRoot.popupWidth)
                height: Math.max(44, floatingRoot.popupHeight > 0 ? floatingRoot.popupHeight : 160)
                flags: floatingRoot.focusable
                    ? (Qt.Tool | Qt.FramelessWindowHint)
                    : (Qt.Tool | Qt.FramelessWindowHint | Qt.WindowDoesNotAcceptFocus)
                color: floatingRoot.browser ? floatingRoot.browser.cSurface : "#ffffff"

                readonly property alias loadedContent: winContentLoader.item

                onActiveChanged: {
                    if (floatingRoot.focusable && !active && visible && (Date.now() - floatingRoot._openedAt) > 140) {
                        floatingRoot.close();
                    }
                }
                onClosing: function(ev) {
                    ev.accepted = true;
                    if (floatingRoot.opened) floatingRoot.close();
                }

                Rectangle {
                    anchors.fill: parent
                    color: floatingRoot.browser ? floatingRoot.browser.cSurface : "#ffffff"
                    border.color: floatingRoot.browser ? floatingRoot.browser.cBorder : "#cbd5e1"
                    border.width: 1

                    Flickable {
                        id: winFlick
                        anchors.fill: parent
                        anchors.margins: floatingRoot.contentPadding + 1
                        clip: true
                        boundsBehavior: Flickable.StopAtBounds
                        contentWidth: width
                        contentHeight: winContentLoader.item ? winContentLoader.item.implicitHeight : height
                        interactive: floatingRoot.popupHeight <= 0 && contentHeight > height + 1

                        Loader {
                            id: winContentLoader
                            width: winFlick.width
                            height: floatingRoot.popupHeight > 0 ? winFlick.height : implicitHeight
                            sourceComponent: floatingRoot.contentComponent
                        }
                    }

                    Shortcut {
                        enabled: win.visible && floatingRoot.focusable
                        sequence: StandardKey.Cancel
                        onActivated: floatingRoot.close()
                    }
                }
            }
        }
    }

    // macOS: native Qt Popup.Window (rounded shadow + AppKit WKWebView dismissal hook)
    Loader {
        id: popupLoader
        active: !floatingRoot.useFloatingWindow
        sourceComponent: Component {
            Popup {
                id: nativePopup
                width: Math.max(120, floatingRoot.popupWidth)
                height: floatingRoot.popupHeight > 0
                    ? floatingRoot.popupHeight
                    : Math.min(floatingRoot.maxPopupHeight, implicitHeight)
                padding: floatingRoot.contentPadding
                modal: floatingRoot.modalMode
                focus: floatingRoot.focusable
                popupType: Popup.Window
                closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside

                readonly property alias loadedContent: popupContentLoader.item

                onOpened: {
                    floatingRoot.opened = true;
                    floatingRoot.popupOpened();
                }
                onClosed: {
                    floatingRoot.opened = false;
                    floatingRoot.lastClosedAt = Date.now();
                    floatingRoot.popupClosed();
                }

                background: Rectangle {
                    radius: floatingRoot.cornerRadius
                    color: floatingRoot.browser ? floatingRoot.browser.cSurface : "#ffffff"
                    border.color: floatingRoot.browser ? floatingRoot.browser.cBorder : "#cbd5e1"
                    border.width: 1
                }

                contentItem: Item {
                    width: nativePopup.availableWidth
                    height: floatingRoot.popupHeight > 0 ? nativePopup.availableHeight : implicitHeight
                    implicitWidth: popupContentLoader.item ? popupContentLoader.item.implicitWidth : floatingRoot.popupWidth
                    implicitHeight: popupContentLoader.item ? popupContentLoader.item.implicitHeight : 120

                    Loader {
                        id: popupContentLoader
                        anchors.left: parent.left
                        anchors.right: parent.right
                        height: floatingRoot.popupHeight > 0 ? parent.height : implicitHeight
                        sourceComponent: floatingRoot.contentComponent
                    }
                }
            }
        }
    }
}
