import QtQuick 6.8
import QtQuick.Controls 6.8

MouseArea {
    id: dragArea
    property bool macOS: Qt.platform.os === "osx"
    property bool manualMove: false
    property bool dragStarted: false
    property point pressGlobal
    property point pointerOffset
    property double lastDoubleClickMs: 0

    acceptedButtons: Qt.LeftButton
    hoverEnabled: true
    cursorShape: pressed && dragStarted ? Qt.ClosedHandCursor : Qt.ArrowCursor

    onDoubleClicked: function(mouse) {
        manualMove = false;
        dragStarted = false;
        lastDoubleClickMs = Date.now();
        if (dragArea.macOS && windowController.fullScreen) return;
        var appWindow = ApplicationWindow.window;
        if (appWindow) windowController.toggleMaximize(appWindow);
        mouse.accepted = true;
    }

    onPressed: function(mouse) {
        const appWindow = ApplicationWindow.window;
        if (!appWindow) return;
        if (dragArea.macOS && windowController.fullScreen) {
            manualMove = false;
            dragStarted = false;
            return;
        }
        dragStarted = false;
        if (dragArea.macOS) {
            const pointer = dragArea.mapToGlobal(Qt.point(mouse.x, mouse.y));
            pressGlobal = pointer;
            pointerOffset = Qt.point(pointer.x - appWindow.x, pointer.y - appWindow.y);
            manualMove = true;
        } else {
            pressGlobal = dragArea.mapToGlobal(Qt.point(mouse.x, mouse.y));
            manualMove = false;
        }
    }

    onPositionChanged: function(mouse) {
        if (!pressed || !ApplicationWindow.window) return;
        if (dragArea.macOS && windowController.fullScreen) return;
        if (Date.now() - lastDoubleClickMs < 260) return;
        const appWindow = ApplicationWindow.window;
        const pointer = dragArea.mapToGlobal(Qt.point(mouse.x, mouse.y));
        if (!dragStarted) {
            const dragThreshold = windowController.maximized ? 10 : 5;
            if (Math.abs(pointer.x - pressGlobal.x) < dragThreshold && Math.abs(pointer.y - pressGlobal.y) < dragThreshold) return;
            dragStarted = true;
            if (!dragArea.macOS) {
                appWindow.startSystemMove();
                return;
            }
            if (windowController.maximized) {
                const ratio = appWindow.width > 0 ? Math.max(0.15, Math.min(0.85, (pointer.x - appWindow.x) / appWindow.width)) : 0.5;
                const restored = windowController.restoreForDrag(appWindow, pointer.x, pointer.y, ratio);
                pointerOffset = Qt.point(pointer.x - restored.x, pointer.y - restored.y);
            }
        }
        if (!manualMove) return;
        appWindow.x = pointer.x - pointerOffset.x;
        appWindow.y = pointer.y - pointerOffset.y;
    }

    onReleased: { manualMove = false; dragStarted = false; }
    onCanceled: { manualMove = false; dragStarted = false; }
}
