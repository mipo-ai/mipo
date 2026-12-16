import QtQuick 6.8
import QtQuick.Window 6.8

Item {
    id: root
    required property var mainWindow

    readonly property bool resizeHandlesEnabled: Qt.platform.os !== "osx"
        && !windowController.maximized
        && !windowController.fullScreen
        && mainWindow.visibility !== Window.FullScreen
        && !mainWindow.anyOverlayOpen

    MouseArea {
        visible: root.resizeHandlesEnabled
        anchors.left: parent.left; anchors.right: parent.right; anchors.top: parent.top
        anchors.leftMargin: 10; anchors.rightMargin: 10; height: 5; z: 90
        cursorShape: Qt.SizeVerCursor
        onPressed: root.mainWindow.startSystemResize(Qt.TopEdge)
    }
    MouseArea {
        visible: root.resizeHandlesEnabled
        anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom
        anchors.leftMargin: 10; anchors.rightMargin: 10; height: 5; z: 90
        cursorShape: Qt.SizeVerCursor
        onPressed: root.mainWindow.startSystemResize(Qt.BottomEdge)
    }
    MouseArea {
        visible: root.resizeHandlesEnabled
        anchors.left: parent.left; anchors.top: parent.top; anchors.bottom: parent.bottom
        anchors.topMargin: 10; anchors.bottomMargin: 10; width: 5; z: 90
        cursorShape: Qt.SizeHorCursor
        onPressed: root.mainWindow.startSystemResize(Qt.LeftEdge)
    }
    MouseArea {
        visible: root.resizeHandlesEnabled
        anchors.right: parent.right; anchors.top: parent.top; anchors.bottom: parent.bottom
        anchors.topMargin: 10; anchors.bottomMargin: 10; width: 5; z: 90
        cursorShape: Qt.SizeHorCursor
        onPressed: root.mainWindow.startSystemResize(Qt.RightEdge)
    }
    MouseArea {
        visible: root.resizeHandlesEnabled
        anchors.left: parent.left; anchors.top: parent.top; width: 10; height: 10; z: 91
        cursorShape: Qt.SizeFDiagCursor
        onPressed: root.mainWindow.startSystemResize(Qt.TopEdge | Qt.LeftEdge)
    }
    MouseArea {
        visible: root.resizeHandlesEnabled
        anchors.right: parent.right; anchors.top: parent.top; width: 10; height: 10; z: 91
        cursorShape: Qt.SizeBDiagCursor
        onPressed: root.mainWindow.startSystemResize(Qt.TopEdge | Qt.RightEdge)
    }
    MouseArea {
        visible: root.resizeHandlesEnabled
        anchors.left: parent.left; anchors.bottom: parent.bottom; width: 10; height: 10; z: 91
        cursorShape: Qt.SizeBDiagCursor
        onPressed: root.mainWindow.startSystemResize(Qt.BottomEdge | Qt.LeftEdge)
    }
    MouseArea {
        visible: root.resizeHandlesEnabled
        anchors.right: parent.right; anchors.bottom: parent.bottom; width: 10; height: 10; z: 91
        cursorShape: Qt.SizeFDiagCursor
        onPressed: root.mainWindow.startSystemResize(Qt.BottomEdge | Qt.RightEdge)
    }
}
