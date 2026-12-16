import QtQuick 6.8
import QtTest

TestCase {
    when: windowShown
    visible: true
    width: 1280; height: 850
    property QtObject localeManager: QtObject {
        property string language: "zh-CN"
        property var catalog: ({})
        function t(s) { return String(s || ""); }
        function translateMessage(code, raw) { return String(raw || code || ""); }
        function translateText(raw) { return String(raw || ""); }
    }
    property QtObject appRegistry: QtObject {
        signal appsChanged()
        function defaultAppId() { return "mipo.memory"; }
        function appBrandColors(id, category) { return {primary: "#b98208", darkPrimary: "#b98208"}; }
    }
    property QtObject themeManager: QtObject {
        property bool dark: false
        property bool reducedMotion: true
        readonly property var colors: {
            var result = {};
            var names = ["canvas", "chrome", "surface", "surfaceMuted", "surfaceRaised", "surfaceElevated", "surfaceAlt", "input", "border", "borderSubtle", "borderStrong", "accent", "accentBorder", "accentSurface", "accentSurfaceStrong", "accentHover", "accentSolid", "accentText", "accentOnSolid", "text", "textSecondary", "muted", "faint", "shadow", "hover", "danger", "dangerText", "dangerSurface", "dangerBorder", "success", "successBorder", "successSurface", "warning", "warningSurface", "warningBorder", "info", "infoSurface", "infoBorder", "purple", "purpleSurface", "purpleBorder", "badgeNeutral", "badgeNeutralBorder"];
            names.forEach(function(name) { result[name] = "#e2e8f0"; });
            result.canvas = "#f8fafc"; result.surface = "#ffffff";
            result.text = "#172033"; result.muted = "#64748b";
            result.accent = "#b98208";
            result.brandGradientStart = dark ? "#11182E" : "#4A409C";
            result.brandGradientEnd = dark ? "#253B7A" : "#245DBB";
            return result;
        }
    }
    // Keep the remote app's startup device query local to this test.
    property QtObject memoryBridge: QtObject {
        property bool ready: true
        signal reply(string requestId, string method, var result)
        signal failure(string requestId, string method, string code, string message)
        function call(method, params) { return "test-request"; }
    }
}
