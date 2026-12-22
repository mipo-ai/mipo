import QtQuick 6.8
import QtTest
import "../../qml"

TestCase {
    id: testCase
    name: "BeginnerGuide"
    when: windowShown
    visible: true
    width: 1080; height: 680

    property QtObject themeManager: QtObject {
        property bool dark: true
        property bool reducedMotion: true
        readonly property var colors: {
            var result = {};
            var names = [
                "canvas", "chrome", "surface", "surfaceElevated", "surfaceRaised", "surfaceMuted",
                "border", "borderSubtle", "borderStrong", "accentBorder", "shadow", "accentSurface",
                "accentSurfaceStrong", "accentHover", "hover", "accentSolid", "successBorder",
                "dangerBorder", "dangerSurface", "dangerText", "accentOnSolid", "accentText",
                "text", "textSecondary", "faint", "muted", "accent", "success", "danger", "warning",
                "info", "purple", "successSurface", "warningSurface", "infoSurface", "purpleSurface",
                "badgeNeutral", "warningBorder", "infoBorder", "purpleBorder", "badgeNeutralBorder"
            ];
            names.forEach(function(name) { result[name] = "#1f2937"; });
            result.surfaceElevated = "#161d2f";
            result.text = "#f8fafc";
            result.textSecondary = "#cbd5e1";
            result.muted = "#94a3b8";
            result.accent = "#4f6ef7";
            result.accentSolid = "#4f6ef7";
            result.accentOnSolid = "#ffffff";
            return result;
        }
    }

    property int completedCount: 0
    property int skippedCount: 0
    property var actions: []

    BeginnerGuideOverlay {
        id: guide
        anchors.fill: parent
        targetRectProvider: function(targetKey, coordItem) {
            if (targetKey === "launcher") return { valid: true, x: 80, y: 6, width: 112, height: 30 };
            if (targetKey === "bell") return { valid: true, x: 960, y: 7, width: 32, height: 28 };
            if (targetKey === "account") return { valid: true, x: 1004, y: 7, width: 32, height: 28 };
            if (targetKey === "search_ai") return { valid: true, x: 680, y: 7, width: 240, height: 28 };
            return { valid: false, x: 0, y: 0, width: 0, height: 0 };
        }
        onCompleted: testCase.completedCount += 1
        onSkipped: testCase.skippedCount += 1
        onActionRequested: function(action) {
            testCase.actions = testCase.actions.concat([action]);
        }
    }

    function init() {
        guide.open = false;
        guide.stepIndex = 0;
        completedCount = 0;
        skippedCount = 0;
        actions = [];
    }

    function test_steps_navigation_spotlight_and_completion() {
        guide.openGuide(0);
        verify(guide.open);
        compare(guide.stepIndex, 0);
        verify(!guide.hasSpotlight);

        // Step 1 spotlights the top-left launcher
        guide.nextStep();
        compare(guide.stepIndex, 1);
        verify(guide.hasSpotlight);
        verify(guide.spotW > 100);

        // Step back works
        guide.prevStep();
        compare(guide.stepIndex, 0);

        // Stepping through to the end finishes cleanly
        for (var i = 0; i < guide.steps.length; i++) {
            guide.nextStep();
        }
        verify(!guide.open);
        compare(completedCount, 1);
    }

    function test_skip_closes_and_emits_skipped() {
        guide.openGuide(2);
        verify(guide.open);
        compare(guide.stepIndex, 2);
        guide.skipGuide();
        verify(!guide.open);
        compare(skippedCount, 1);
    }
}
