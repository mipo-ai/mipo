import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Window 6.8

Row {
    id: winControls
    property int barHeight: 42
    readonly property bool isMaximized: Boolean(ApplicationWindow.window && ApplicationWindow.window.visibility === Window.Maximized)

    width: 132
    spacing: 0

    Rectangle {
        width: 44; height: Math.max(0, winControls.barHeight - 1); radius: 0
        color: minimizeMouse.pressed
            ? themeManager.colors.active
            : (minimizeMouse.containsMouse ? themeManager.colors.hover : "transparent")
        Icon {
            anchors.centerIn: parent
            name: "win-minimize"
            size: 12
            color: themeManager.colors.textSecondary
        }
        MouseArea {
            id: minimizeMouse
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: {
                if (typeof windowController !== "undefined" && windowController && ApplicationWindow.window) {
                    windowController.minimizeWindow(ApplicationWindow.window);
                }
            }
        }
    }

    Rectangle {
        width: 44; height: Math.max(0, winControls.barHeight - 1); radius: 0
        color: maximizeMouse.pressed
            ? themeManager.colors.active
            : (maximizeMouse.containsMouse ? themeManager.colors.hover : "transparent")
        Icon {
            anchors.centerIn: parent
            name: winControls.isMaximized ? "win-restore" : "win-maximize"
            size: 12
            color: themeManager.colors.textSecondary
        }
        MouseArea {
            id: maximizeMouse
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: {
                if (typeof windowController !== "undefined" && windowController && ApplicationWindow.window) {
                    windowController.toggleMaximize(ApplicationWindow.window);
                }
            }
        }
    }

    Rectangle {
        width: 44; height: Math.max(0, winControls.barHeight - 1); radius: 0
        color: closeMouse.pressed
            ? "#b52116"
            : (closeMouse.containsMouse ? (themeManager.dark ? "#c42b1c" : "#e81123") : "transparent")
        Icon {
            anchors.centerIn: parent
            name: "win-close"
            size: 12
            color: closeMouse.containsMouse ? "#ffffff" : themeManager.colors.textSecondary
        }
        MouseArea {
            id: closeMouse
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: if (ApplicationWindow.window) ApplicationWindow.window.close()
        }
    }
}
