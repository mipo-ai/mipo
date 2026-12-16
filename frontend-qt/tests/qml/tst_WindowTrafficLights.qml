import QtQuick 6.8
import QtTest
import "../../qml"
import "fixtures"

HostTestCase {
    id: testCase
    name: "WindowTrafficLights"

    Component {
        id: macFactory
        Rectangle {
            width: 120
            height: 44
            color: themeManager.colors.chrome
            property alias lights: trafficLights
            WindowTrafficLights {
                id: trafficLights
                anchors.centerIn: parent
            }
        }
    }

    Component {
        id: winFactory
        Rectangle {
            width: 150
            height: 44
            color: themeManager.colors.chrome
            WindowCaptionButtons {
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                barHeight: 42
            }
        }
    }

    function test_mac_traffic_lights_vector_glyphs_and_states() {
        var host = createTemporaryObject(macFactory, testCase);
        verify(host !== null);
        var lights = host.lights;

        var closeGlyph = findChild(lights, "macTrafficCloseGlyph");
        var minimizeGlyph = findChild(lights, "macTrafficMinimizeGlyph");
        var zoomGlyph = findChild(lights, "macTrafficZoomGlyph");
        verify(closeGlyph !== null);
        verify(minimizeGlyph !== null);
        verify(zoomGlyph !== null);

        // Unhovered: crisp circles only, glyphs hidden
        compare(lights.groupHovered, false);
        compare(closeGlyph.visible, false);
        compare(minimizeGlyph.visible, false);
        compare(zoomGlyph.visible, false);

        // Hovered: all 3 crisp vector SVGs visible, green shows fullscreen triangles
        lights.forceHovered = true;
        waitForRendering(host, 300);
        compare(lights.groupHovered, true);
        compare(closeGlyph.visible, true);
        compare(minimizeGlyph.visible, true);
        compare(zoomGlyph.visible, true);
        compare(closeGlyph.status, Image.Ready);
        compare(minimizeGlyph.status, Image.Ready);
        compare(zoomGlyph.status, Image.Ready);
        verify(String(zoomGlyph.source).indexOf("mac-fullscreen.svg") >= 0);
        verify(grabImage(host).width > 0);

        // Option/Alt hover: green button switches to crisp "+" zoom vector SVG
        lights.forceAltHover = true;
        wait(20);
        verify(String(zoomGlyph.source).indexOf("mac-zoom.svg") >= 0);
        compare(zoomGlyph.status, Image.Ready);
        verify(grabImage(host).width > 0);
        lights.forceAltHover = false;

        // Render in light mode too
        themeManager.dark = false;
        wait(20);
        verify(grabImage(host).width > 0);
        themeManager.dark = true;
    }

    function test_windows_caption_buttons_render_cleanly() {
        var host = createTemporaryObject(winFactory, testCase);
        verify(host !== null);
        waitForRendering(host, 300);
        verify(grabImage(host).width > 0);
    }
}
