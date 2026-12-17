import QtQuick 6.8
import QtQuick.Effects

Item {
    id: root
    property string name: "chart"
    property color color: themeManager.colors.textSecondary
    property int size: 20
    width: size
    height: size

    readonly property bool useCachedProvider: typeof mipoIconProviderReady !== "undefined" && mipoIconProviderReady === true
    readonly property string colorHex: String(root.color).replace(/^#/, "")

    Image {
        id: sourceImage
        anchors.fill: parent
        visible: root.name.length > 0
        source: root.name.length === 0
            ? ""
            : (root.useCachedProvider
                ? ("image://mipoicon/" + root.name + "/" + root.colorHex)
                : (root.name === "mark"
                    ? "qrc:/qt/qml/MipoAi/qml/assets/mipo-mark-inverse.svg"
                    : "qrc:/qt/qml/MipoAi/qml/assets/icons/" + root.name + ".svg"))
        sourceSize: Qt.size(Math.max(root.size * 2, 32), Math.max(root.size * 2, 32))
        fillMode: Image.PreserveAspectFit
        smooth: true
        cache: true
        layer.enabled: !root.useCachedProvider && root.name.length > 0
        layer.effect: MultiEffect {
            colorization: 1.0
            colorizationColor: root.color
        }
    }
}
