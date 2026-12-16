import QtQuick 6.8

Item {
    id: root
    property int size: 28
    property color accentColor: "#3B82F6"
    property bool officialLogo: false
    property real cornerRadius: Math.max(6, Math.round(size * 0.27))

    width: size
    height: size
    implicitWidth: size
    implicitHeight: size

    Image {
        anchors.fill: parent
        visible: root.officialLogo
        source: "qrc:/qt/qml/MipoAi/assets/mipo-logo.png"
        fillMode: Image.PreserveAspectFit
        smooth: true
        mipmap: true
    }

    Rectangle {
        anchors.fill: parent
        visible: !root.officialLogo
        radius: root.cornerRadius
        clip: true
        gradient: Gradient {
            GradientStop { position: 0.0; color: "#0b1122" }
            GradientStop { position: 0.55; color: "#111b36" }
            GradientStop { position: 1.0; color: "#0a1428" }
        }
        border.width: Math.max(1, Math.round(root.size * 0.04))
        border.color: Qt.lighter(root.accentColor, 1.35)

        Rectangle {
            width: parent.width * 0.85
            height: width
            radius: width / 2
            x: -width * 0.35
            y: -width * 0.35
            opacity: 0.36
            color: "#FBBF24"
        }

        Rectangle {
            width: parent.width * 0.9
            height: width
            radius: width / 2
            x: parent.width * 0.32
            y: parent.height * 0.32
            opacity: 0.42
            color: root.accentColor
        }

        Rectangle {
            visible: root.size >= 24
            width: parent.width * 0.92
            height: parent.height * 0.34
            radius: height / 2
            anchors.centerIn: parent
            rotation: -18
            color: "transparent"
            border.width: Math.max(1, root.size * 0.032)
            border.color: Qt.rgba(0.65, 0.78, 1.0, 0.48)

            Rectangle {
                width: Math.max(3, Math.round(root.size * 0.11))
                height: width
                radius: width / 2
                color: "#FDE68A"
                x: parent.width * 0.14
                y: parent.height - height * 0.5
            }
        }

        Icon {
            anchors.centerIn: parent
            name: "mark"
            size: Math.max(12, Math.round(root.size * 0.62))
            color: "#ffffff"
        }
    }
}
