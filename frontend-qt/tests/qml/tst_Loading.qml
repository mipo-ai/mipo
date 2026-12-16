import QtQuick 6.8
import QtTest
import "../../qml"

TestCase {
    id: testCase
    name: "Loading"
    when: windowShown
    visible: true
    width: 340; height: 280
    property QtObject themeManager: QtObject {
        property bool dark: false
        property bool reducedMotion: false
        readonly property var colors: ({text: dark ? "#ffffff" : "#172033", muted: dark ? "#aaaaaa" : "#475569"})
    }
    Rectangle { anchors.fill: parent; color: themeManager.dark ? "#0b0f17" : "#ffffff" }
    Component { id: factory; MipoLoadingOverlay { width: 340; height: 280; active: true; orbSize: 136; title: "Loading" } }
    Component { id: indicatorFactory; MipoLoadingIndicator { orbSize: 24 } }

    function test_render_themes_and_reduced_motion() {
        var overlay = createTemporaryObject(factory, testCase);
        wait(80);
        grabImage(testCase).save("/tmp/mipo-loading-light.png");
        themeManager.dark = true;
        wait(60);
        grabImage(testCase).save("/tmp/mipo-loading-dark.png");
        var indicator = createTemporaryObject(indicatorFactory, testCase);
        themeManager.reducedMotion = true;
        var stopped = indicator.phase;
        wait(100);
        compare(indicator.phase, stopped);
        themeManager.reducedMotion = false;
        tryVerify(function() { return indicator.phase !== stopped; });
        indicator.active = false;
        var hidden = indicator.phase;
        wait(100);
        compare(indicator.phase, hidden);
        themeManager.dark = false;
    }
}
