import QtQuick 6.8
import QtTest
import "../../qml"

TestCase {
    id: testCase
    name: "UpdateAvatarToast"
    when: windowShown
    visible: true
    width: 960; height: 420

    property QtObject themeManager: QtObject {
        property bool dark: false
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
            names.forEach(function(name) { result[name] = "#e2e8f0"; });
            result.canvas = "#f8fafc"; result.surface = "#ffffff"; result.surfaceElevated = "#ffffff";
            result.text = "#172033"; result.textSecondary = "#475569"; result.muted = "#64748b";
            result.accent = "#3D5AF1"; result.accentText = "#2B44C4"; result.accentSolid = "#3D5AF1";
            result.accentOnSolid = "#ffffff"; result.success = "#1D8A6B";
            return result;
        }
    }

    property var capturedActions: []
    property int dismissedCount: 0

    UpdateAvatarToast {
        id: toast
        y: 48
        anchorCenterX: 930
        onActionRequested: function(kind, mainReadyToRestart) {
            testCase.capturedActions = testCase.capturedActions.concat([{
                kind: kind,
                mainReadyToRestart: mainReadyToRestart
            }]);
        }
        onDismissed: testCase.dismissedCount += 1
    }

    function init() {
        toast.dismiss();
        toast.dismissIntervalMs = 5000;
        capturedActions = [];
        dismissedCount = 0;
    }

    function test_default_interval_is_five_seconds() {
        compare(toast.dismissIntervalMs, 5000);
        verify(!toast.open);
    }

    function test_main_update_renders_below_avatar_and_auto_dismisses() {
        toast.dismissIntervalMs = 120;
        toast.showPayload({
            signature: "main:2.2.5:avail",
            kind: "main",
            hasMain: true,
            hasSubs: false,
            mainCurrentVersion: "2.2.4",
            mainLatestVersion: "2.2.5",
            mainReadyToRestart: false,
            subApps: [],
            totalCount: 1
        });
        verify(toast.open);
        verify(toast.x + toast.width <= testCase.width - 12);
        var titleLbl = findChild(toast, "avatarUpdateToastTitle");
        verify(titleLbl !== null);
        verify(titleLbl.text.indexOf("MIPO HUB") >= 0);

        tryCompare(toast, "open", false, 800);
        compare(dismissedCount, 1);
    }

    function test_subapp_update_click_emits_action_and_dismisses() {
        toast.dismissIntervalMs = 5000;
        toast.showPayload({
            signature: "subs:mipo.openide@2.1.4",
            kind: "subapps",
            hasMain: false,
            hasSubs: true,
            mainCurrentVersion: "",
            mainLatestVersion: "",
            mainReadyToRestart: false,
            subApps: [{ id: "mipo.openide", name: "openIDE", currentVersion: "2.1.3", latestVersion: "2.1.4" }],
            totalCount: 1
        });
        verify(toast.open);
        var titleLbl = findChild(toast, "avatarUpdateToastTitle");
        verify(titleLbl.text.indexOf("openIDE") >= 0);

        var clickArea = findChild(toast, "avatarUpdateToastClickArea");
        verify(clickArea !== null);
        mouseClick(clickArea, 40, 40);
        verify(!toast.open);
        compare(capturedActions.length, 1);
        compare(capturedActions[0].kind, "subapps");
        compare(capturedActions[0].mainReadyToRestart, false);
    }

    function test_close_button_dismisses_immediately() {
        toast.dismissIntervalMs = 5000;
        toast.showPayload({
            signature: "main:2.2.5:ready|subs:mipo.openide@2.1.4",
            kind: "both",
            hasMain: true,
            hasSubs: true,
            mainCurrentVersion: "2.2.4",
            mainLatestVersion: "2.2.5",
            mainReadyToRestart: true,
            subApps: [{ id: "mipo.openide", name: "openIDE", currentVersion: "2.1.3", latestVersion: "2.1.4" }],
            totalCount: 2
        });
        verify(toast.open);
        var closeBtn = findChild(toast, "avatarUpdateToastCloseButton");
        verify(closeBtn !== null);
        mouseClick(closeBtn);
        verify(!toast.open);
        compare(capturedActions.length, 0);
        compare(dismissedCount, 1);
    }
}
