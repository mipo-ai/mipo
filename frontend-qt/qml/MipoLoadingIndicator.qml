import QtQuick 6.8

Item {
    id: indicator
    property bool active: true
    property int orbSize: 136
    property real phase: 0.0
    visible: active
    implicitWidth: orbSize
    implicitHeight: orbSize

    readonly property bool darkMode: typeof themeManager !== "undefined" && themeManager && themeManager.dark
    readonly property bool motionReduced: typeof themeManager !== "undefined" && themeManager && themeManager.reducedMotion
    readonly property real minSide: Math.max(12, Math.min(width > 0 ? width : orbSize, height > 0 ? height : orbSize))
    readonly property bool compactMode: minSide < 52
    readonly property real sphereDiameter: minSide * (compactMode ? 0.72 : 0.68)
    readonly property real degFactor: 180.0 / Math.PI

    NumberAnimation on phase {
        from: 0.0
        to: Math.PI * 2
        duration: 4800
        loops: Animation.Infinite
        running: indicator.visible && !indicator.motionReduced
    }

    // Soft radial ambient halo (pure GPU rectangles with concentric falloff, zero Canvas/QPainter)
    Rectangle {
        anchors.centerIn: parent
        width: indicator.minSide * 0.96
        height: width
        radius: width * 0.5
        color: indicator.darkMode ? Qt.rgba(112 / 255, 92 / 255, 230 / 255, 0.14) : Qt.rgba(56 / 255, 189 / 255, 248 / 255, 0.12)
        scale: 0.96 + 0.04 * Math.sin(indicator.phase * 0.5)
    }

    // Outer holographic ring with tick accents (full mode)
    Item {
        id: outerRingItem
        anchors.centerIn: parent
        width: indicator.sphereDiameter * 1.24
        height: width
        rotation: indicator.phase * indicator.degFactor * 0.35

        Rectangle {
            anchors.fill: parent
            radius: width * 0.5
            color: "transparent"
            border.width: Math.max(1, Math.round(indicator.minSide / 120))
            border.color: indicator.darkMode ? Qt.rgba(56 / 255, 189 / 255, 248 / 255, 0.24) : Qt.rgba(14 / 255, 165 / 255, 233 / 255, 0.26)
        }

        Repeater {
            model: indicator.compactMode ? 4 : 8
            delegate: Rectangle {
                required property int index
                readonly property real angleRad: (index * Math.PI * 2) / (indicator.compactMode ? 4 : 8)
                readonly property real ringR: outerRingItem.width * 0.5
                width: Math.max(2, Math.round(indicator.minSide * (indicator.compactMode ? 0.05 : 0.025)))
                height: width
                radius: width * 0.5
                color: (index % 2 === 0)
                    ? (indicator.darkMode ? Qt.rgba(167 / 255, 139 / 255, 250 / 255, 0.65) : Qt.rgba(99 / 255, 102 / 255, 241 / 255, 0.55))
                    : (indicator.darkMode ? Qt.rgba(56 / 255, 189 / 255, 248 / 255, 0.45) : Qt.rgba(14 / 255, 165 / 255, 233 / 255, 0.42))
                x: outerRingItem.width * 0.5 + Math.cos(angleRad) * ringR - width * 0.5
                y: outerRingItem.height * 0.5 + Math.sin(angleRad) * ringR - height * 0.5
            }
        }
    }

    // Inner reference ring
    Rectangle {
        anchors.centerIn: parent
        width: indicator.sphereDiameter * 1.11
        height: width
        radius: width * 0.5
        color: "transparent"
        border.width: Math.max(1, Math.round(indicator.minSide / 136))
        border.color: indicator.darkMode ? Qt.rgba(140 / 255, 122 / 255, 245 / 255, 0.22) : Qt.rgba(99 / 255, 102 / 255, 241 / 255, 0.22)
    }

    // Glass sphere body
    Rectangle {
        anchors.centerIn: parent
        width: indicator.sphereDiameter
        height: width
        radius: width * 0.5
        color: indicator.darkMode ? Qt.rgba(18 / 255, 26 / 255, 58 / 255, 0.38) : Qt.rgba(224 / 255, 242 / 255, 254 / 255, 0.48)
        border.width: Math.max(1, Math.round(indicator.minSide / 110))
        border.color: indicator.darkMode ? Qt.rgba(140 / 255, 122 / 255, 245 / 255, 0.36) : Qt.rgba(14 / 255, 165 / 255, 233 / 255, 0.38)
    }

    // Orbital plane 1 (amber/gold sweep)
    Item {
        anchors.centerIn: parent
        width: indicator.sphereDiameter * 0.96
        height: width * 0.54
        rotation: -28 + indicator.phase * indicator.degFactor

        Rectangle {
            anchors.fill: parent
            radius: height * 0.5
            color: "transparent"
            border.width: Math.max(1, Math.round(indicator.minSide / 96))
            border.color: indicator.darkMode ? Qt.rgba(245 / 255, 196 / 255, 92 / 255, 0.50) : Qt.rgba(217 / 255, 119 / 255, 6 / 255, 0.48)
        }
        Rectangle {
            width: Math.max(4, indicator.sphereDiameter * (indicator.compactMode ? 0.16 : 0.095))
            height: width
            radius: width * 0.5
            color: indicator.darkMode ? "#F5C45C" : "#D97706"
            x: parent.width - width * 0.65
            y: parent.height * 0.5 - height * 0.5
            Rectangle {
                anchors.centerIn: parent
                width: Math.max(2, parent.width * 0.45)
                height: width
                radius: width * 0.5
                color: "#FFFFFF"
            }
        }
    }

    // Orbital plane 2 (cyan counter-sweep)
    Item {
        anchors.centerIn: parent
        width: indicator.sphereDiameter * 0.96
        height: width * 0.52
        rotation: 26 - indicator.phase * indicator.degFactor

        Rectangle {
            anchors.fill: parent
            radius: height * 0.5
            color: "transparent"
            border.width: Math.max(1, Math.round(indicator.minSide / 96))
            border.color: indicator.darkMode ? Qt.rgba(56 / 255, 189 / 255, 248 / 255, 0.46) : Qt.rgba(14 / 255, 165 / 255, 233 / 255, 0.44)
        }
        Rectangle {
            width: Math.max(4, indicator.sphereDiameter * (indicator.compactMode ? 0.15 : 0.09))
            height: width
            radius: width * 0.5
            color: indicator.darkMode ? "#38BDF8" : "#0EA5E9"
            x: -width * 0.35
            y: parent.height * 0.5 - height * 0.5
            Rectangle {
                anchors.centerIn: parent
                width: Math.max(2, parent.width * 0.45)
                height: width
                radius: width * 0.5
                color: "#FFFFFF"
            }
        }
    }

    // Orbital plane 3 (violet accent orbit, full mode)
    Item {
        visible: !indicator.compactMode
        anchors.centerIn: parent
        width: indicator.sphereDiameter * 0.88
        height: width * 0.48
        rotation: 72 + indicator.phase * indicator.degFactor * 1.25

        Rectangle {
            anchors.fill: parent
            radius: height * 0.5
            color: "transparent"
            border.width: Math.max(1, Math.round(indicator.minSide / 108))
            border.color: indicator.darkMode ? Qt.rgba(167 / 255, 139 / 255, 250 / 255, 0.42) : Qt.rgba(99 / 255, 102 / 255, 241 / 255, 0.38)
        }
        Rectangle {
            width: Math.max(4, indicator.sphereDiameter * 0.085)
            height: width
            radius: width * 0.5
            color: indicator.darkMode ? "#A78BFA" : "#6366F1"
            x: parent.width * 0.5 - width * 0.5
            y: -height * 0.4
            Rectangle {
                anchors.centerIn: parent
                width: Math.max(2, parent.width * 0.45)
                height: width
                radius: width * 0.5
                color: "#FFFFFF"
            }
        }
    }

    // Luminous breathing core
    Item {
        anchors.centerIn: parent
        width: Math.max(6, indicator.sphereDiameter * 0.32)
        height: width
        scale: 0.92 + 0.08 * Math.sin(indicator.phase * 0.5)

        Rectangle {
            anchors.fill: parent
            radius: width * 0.5
            color: indicator.darkMode ? Qt.rgba(245 / 255, 196 / 255, 92 / 255, 0.34) : Qt.rgba(14 / 255, 165 / 255, 233 / 255, 0.28)
        }
        Rectangle {
            anchors.centerIn: parent
            width: Math.max(3, parent.width * 0.52)
            height: width
            radius: width * 0.5
            color: indicator.darkMode ? "#FFF5D6" : "#FFFFFF"
        }
    }
}
