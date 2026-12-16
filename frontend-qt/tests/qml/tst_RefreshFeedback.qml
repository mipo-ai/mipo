import QtQuick 6.8
import QtTest
import "../../qml"

TestCase {
    name: "RefreshFeedback"
    when: windowShown
    Component { id: factory; RefreshFeedback { minimumDuration: 80 } }

    function test_cached_refresh_still_has_visible_feedback() {
        var feedback = createTemporaryObject(factory, this);
        feedback.begin();
        compare(feedback.active, true);
        wait(30);
        compare(feedback.active, true);
        tryCompare(feedback, "active", false);
    }
    function test_request_completion_controls_end() {
        var feedback = createTemporaryObject(factory, this);
        feedback.begin();
        feedback.busy = true;
        wait(120);
        compare(feedback.active, true);
        // Success and failure both clear the owning request's busy state.
        feedback.busy = false;
        tryCompare(feedback, "active", false);
    }
    function test_scope_change_discards_old_completion() {
        var feedback = createTemporaryObject(factory, this, {scopeKey: "apps.view:old"});
        feedback.begin();
        feedback.scopeKey = "apps.view:new";
        compare(feedback.active, false);
        feedback.begin();
        feedback.busy = true;
        wait(120);
        compare(feedback.active, true);
        feedback.busy = false;
        tryCompare(feedback, "active", false);
    }
}
