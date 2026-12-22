import QtQuick 6.8
import QtTest
import "../../qml"

TestCase {
    name: "AppViewLoader"
    when: windowShown
    width: 300; height: 200
    Component { id: factory; AppViewLoader { width: 300; height: 200 } }

    function test_error_retry_and_switch() {
        var view = createTemporaryObject(factory, this, {appId: "broken", sourceUrl: Qt.resolvedUrl("fixtures/BrokenApp.qml")});
        tryCompare(view, "status", Loader.Error);
        verify(view.errorText.indexOf("propertyMissingFromItem") >= 0);
        view.reload();
        tryCompare(view, "status", Loader.Error);
        view.appId = "good";
        view.sourceUrl = Qt.resolvedUrl("fixtures/GoodApp.qml");
        tryCompare(view, "status", Loader.Ready);
        compare(view.item.objectName, "good-app");
        compare(view.errorText, "");
        view.reload();
        tryCompare(view, "status", Loader.Ready);
        view.appId = "other";
        view.sourceUrl = Qt.resolvedUrl("fixtures/OtherApp.qml");
        tryCompare(view, "status", Loader.Ready);
        compare(view.item.objectName, "other-app");
    }

    function test_obsolete_load_and_deactivation() {
        var view = createTemporaryObject(factory, this, {sourceUrl: Qt.resolvedUrl("fixtures/BrokenApp.qml")});
        view.sourceUrl = Qt.resolvedUrl("fixtures/GoodApp.qml");
        tryCompare(view, "status", Loader.Ready);
        compare(view.item.objectName, "good-app");
        compare(view.errorText, "");
        view.active = false;
        compare(view.status, Loader.Null);
        compare(view.item, null);
        view.active = true;
        tryCompare(view, "status", Loader.Ready);
    }

    function test_rapid_switching_shows_loading_and_coalesces_to_last() {
        var view = createTemporaryObject(factory, this, {appId: "a", sourceUrl: Qt.resolvedUrl("fixtures/GoodApp.qml")});
        compare(view.status, Loader.Loading);
        view.appId = "b";
        view.sourceUrl = Qt.resolvedUrl("fixtures/BrokenApp.qml");
        view.appId = "c";
        view.sourceUrl = Qt.resolvedUrl("fixtures/OtherApp.qml");
        compare(view.status, Loader.Loading);
        tryCompare(view, "status", Loader.Ready);
        compare(view.item.objectName, "other-app");
        compare(view.errorText, "");
    }
}
