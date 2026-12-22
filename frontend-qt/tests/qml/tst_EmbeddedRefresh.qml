import QtQuick 6.8
import QtTest
import "../../qml"
import "fixtures"

HostTestCase {
    id: testCase
    name: "EmbeddedRefresh"
    Component.onCompleted: {
        appRegistry.appById = function(id) {
            return {
                id: String(id || ""),
                name: "Localized-" + String(id || ""),
                displayMode: "qml",
                entryUrl: Qt.resolvedUrl("fixtures/GoodApp.qml")
            };
        };
    }

    Component {
        id: workspaceFactory
        Item {
            width: testCase.width; height: testCase.height
            property alias workspace: workspace
            property alias refreshButton: refreshButton
            property var currentApp: ({id: "good", name: "Good", displayMode: "qml", entryUrl: Qt.resolvedUrl("fixtures/GoodApp.qml")})
            RefreshFeedback {
                id: feedback
                busy: workspace.loading
                scopeKey: workspace.app ? String(workspace.app.id) : ""
            }
            RefreshButton {
                id: refreshButton
                width: 34; height: 34
                iconOnly: true
                loading: feedback.active || workspace.loading
                onRefreshRequested: { feedback.begin(); workspace.reloadCurrent(); }
            }
            EmbeddedAppWorkspace {
                id: workspace
                anchors.top: refreshButton.bottom
                anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom
                active: true
                refreshing: feedback.active
                app: parent.currentApp
            }
        }
    }
    SignalSpy { id: reloadSpy; signalName: "loaded" }

    function test_header_refresh_shows_orb_for_success_failure_and_switch() {
        var area = createTemporaryObject(workspaceFactory, testCase);
        var loader = findChild(area.workspace, "qml-app-loader");
        var overlay = findChild(area.workspace, "embedded-loading-overlay");
        tryCompare(loader, "status", Loader.Ready);
        reloadSpy.target = loader;
        reloadSpy.clear();
        mouseClick(area.refreshButton);
        compare(area.refreshButton.loading, true);
        compare(overlay.active, true);
        wait(60);
        compare(overlay.visible, true);
        grabImage(area).save("/tmp/mipo-header-refresh-fixed.png");
        tryCompare(area.refreshButton, "loading", false);
        compare(reloadSpy.count, 1);
        compare(overlay.active, false);

        area.currentApp = {id: "broken", name: "Broken", displayMode: "qml", entryUrl: Qt.resolvedUrl("fixtures/BrokenApp.qml")};
        tryCompare(loader, "status", Loader.Error);
        mouseClick(area.refreshButton);
        compare(overlay.active, true);
        tryCompare(area.refreshButton, "loading", false);
        compare(loader.status, Loader.Error);

        mouseClick(area.refreshButton);
        compare(overlay.active, true);
        area.currentApp = {id: "other", name: "Other", displayMode: "qml", entryUrl: Qt.resolvedUrl("fixtures/OtherApp.qml")};
        tryCompare(loader, "status", Loader.Ready);
        compare(loader.item.objectName, "other-app");
        compare(overlay.active, false);
        reloadSpy.target = null;
    }

    function test_language_changed_preserves_app_binding_and_switches_app() {
        var area = createTemporaryObject(workspaceFactory, testCase);
        var loader = findChild(area.workspace, "qml-app-loader");
        tryCompare(loader, "status", Loader.Ready);
        compare(loader.item.objectName, "good-app");

        // Simulates installing a sub-app with an i18n/ directory causing LocaleManager::languageChanged()
        localeManager.language = "en-US";
        wait(20);

        area.currentApp = {id: "other", name: "Other", displayMode: "qml", entryUrl: Qt.resolvedUrl("fixtures/OtherApp.qml")};
        compare(area.workspace.app.id, "other");
        tryCompare(loader, "status", Loader.Ready);
        compare(loader.item.objectName, "other-app");
        localeManager.language = "zh-CN";
    }

}
