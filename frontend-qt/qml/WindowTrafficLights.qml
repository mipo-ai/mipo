import QtQuick 6.8
import QtQuick.Controls 6.8

Item {
    id: macTrafficLights

    property bool forceHovered: false
    property bool forceAltHover: false
    property bool altHover: false

    readonly property bool groupHovered: forceHovered
        || trafficGroupHover.hovered
        || closeMacMouse.containsMouse
        || minimizeMacMouse.containsMouse
        || maximizeMacMouse.containsMouse
    readonly property bool windowActive: !ApplicationWindow.window || ApplicationWindow.window.active
    readonly property bool showColor: windowActive || groupHovered
    readonly property bool inFullScreen: typeof windowController !== "undefined" && windowController && windowController.fullScreen === true
    readonly property bool showZoomPlus: (altHover || forceAltHover) && !inFullScreen
    readonly property color inactiveFill: themeManager.dark ? "#4b4e59" : "#d4d4d8"
    readonly property color activeRing: themeManager.dark ? Qt.rgba(0, 0, 0, 0.34) : Qt.rgba(0, 0, 0, 0.14)
    readonly property color inactiveRing: themeManager.dark ? Qt.rgba(1, 1, 1, 0.08) : Qt.rgba(0, 0, 0, 0.12)

    implicitWidth: 62
    implicitHeight: 28

    HoverHandler { id: trafficGroupHover }

    Row {
        anchors.centerIn: parent
        spacing: 8

        // Red: Close
        Rectangle {
            id: closeButton
            objectName: "macTrafficClose"
            width: 14
            height: 14
            radius: 7
            color: macTrafficLights.showColor
                ? (closeMacMouse.pressed ? "#d1473f" : "#ff5f57")
                : macTrafficLights.inactiveFill
            border.width: 0.5
            border.color: macTrafficLights.showColor ? macTrafficLights.activeRing : macTrafficLights.inactiveRing

            Image {
                id: closeGlyph
                objectName: "macTrafficCloseGlyph"
                anchors.fill: parent
                visible: macTrafficLights.groupHovered
                source: Qt.resolvedUrl("assets/window/mac-close.svg")
                sourceSize: Qt.size(56, 56)
                fillMode: Image.PreserveAspectFit
                smooth: true
                mipmap: true
                opacity: closeMacMouse.pressed ? 1.0 : 0.92
            }

            MouseArea {
                id: closeMacMouse
                anchors.fill: parent
                anchors.margins: -3
                hoverEnabled: true
                cursorShape: Qt.PointingHandCursor
                onClicked: if (ApplicationWindow.window) ApplicationWindow.window.close()
            }
        }

        // Yellow: Minimize
        Rectangle {
            id: minimizeButton
            objectName: "macTrafficMinimize"
            width: 14
            height: 14
            radius: 7
            color: macTrafficLights.showColor
                ? (minimizeMacMouse.pressed ? "#d69c1e" : "#febc2e")
                : macTrafficLights.inactiveFill
            border.width: 0.5
            border.color: macTrafficLights.showColor ? macTrafficLights.activeRing : macTrafficLights.inactiveRing

            Image {
                id: minimizeGlyph
                objectName: "macTrafficMinimizeGlyph"
                anchors.fill: parent
                visible: macTrafficLights.groupHovered
                source: Qt.resolvedUrl("assets/window/mac-minimize.svg")
                sourceSize: Qt.size(56, 56)
                fillMode: Image.PreserveAspectFit
                smooth: true
                mipmap: true
                opacity: minimizeMacMouse.pressed ? 1.0 : 0.92
            }

            MouseArea {
                id: minimizeMacMouse
                anchors.fill: parent
                anchors.margins: -3
                hoverEnabled: true
                cursorShape: Qt.PointingHandCursor
                onClicked: {
                    if (typeof windowController !== "undefined" && windowController && ApplicationWindow.window) {
                        windowController.minimizeWindow(ApplicationWindow.window);
                    }
                }
            }
        }

        // Green: Enter / Exit Full Screen (Option-click to Maximize)
        Rectangle {
            id: maximizeButton
            objectName: "macTrafficZoom"
            width: 14
            height: 14
            radius: 7
            color: macTrafficLights.showColor
                ? (maximizeMacMouse.pressed ? "#1fa334" : "#28c840")
                : macTrafficLights.inactiveFill
            border.width: 0.5
            border.color: macTrafficLights.showColor ? macTrafficLights.activeRing : macTrafficLights.inactiveRing

            Image {
                id: zoomGlyph
                objectName: "macTrafficZoomGlyph"
                anchors.fill: parent
                visible: macTrafficLights.groupHovered
                source: Qt.resolvedUrl(
                    macTrafficLights.inFullScreen
                        ? "assets/window/mac-fullscreen-exit.svg"
                        : (macTrafficLights.showZoomPlus
                            ? "assets/window/mac-zoom.svg"
                            : "assets/window/mac-fullscreen.svg")
                )
                sourceSize: Qt.size(56, 56)
                fillMode: Image.PreserveAspectFit
                smooth: true
                mipmap: true
                opacity: maximizeMacMouse.pressed ? 1.0 : 0.92
            }

            MouseArea {
                id: maximizeMacMouse
                anchors.fill: parent
                anchors.margins: -3
                hoverEnabled: true
                cursorShape: Qt.PointingHandCursor
                onPositionChanged: function(mouse) {
                    macTrafficLights.altHover = Boolean(mouse.modifiers & Qt.AltModifier);
                }
                onExited: macTrafficLights.altHover = false
                onClicked: function(mouse) {
                    var appWindow = ApplicationWindow.window;
                    if (!appWindow || typeof windowController === "undefined" || !windowController) return;
                    if (mouse.modifiers & Qt.AltModifier) {
                        windowController.toggleMaximize(appWindow);
                    } else {
                        windowController.toggleFullScreen(appWindow);
                    }
                }
            }

            ToolTip.visible: maximizeMacMouse.containsMouse
            ToolTip.text: macTrafficLights.inFullScreen ? qsTr("退出全屏") : qsTr("进入全屏（按住 Option 点击最大化）")
            ToolTip.delay: 450
        }
    }
}
