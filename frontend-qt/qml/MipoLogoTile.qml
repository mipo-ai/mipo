import QtQuick 6.8

Item {
    id: root
    property int size: 28
    property color accentColor: "#3B82F6"
    property bool officialLogo: true
    property real cornerRadius: Math.max(6, Math.round(size * 0.27))

    width: size
    height: size
    implicitWidth: size
    implicitHeight: size

    Image {
        anchors.fill: parent
        source: "qrc:/qt/qml/MipoAi/assets/mipo-logo.png"
        fillMode: Image.PreserveAspectFit
        smooth: true
        mipmap: true
    }
}
