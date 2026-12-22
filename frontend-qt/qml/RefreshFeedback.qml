import QtQuick 6.8

Item {
    id: feedback
    property bool busy: false
    property string scopeKey: ""
    property int minimumDuration: 240
    readonly property bool active: requested
    property bool requested: false
    property bool awaitingDispatch: false
    property int generation: 0

    function begin() {
        var currentGeneration = ++generation;
        requested = true;
        awaitingDispatch = true;
        minimumTimer.restart();
        // Let synchronous/cache hits dispatch too, before deciding it is done.
        Qt.callLater(function() {
            if (feedback.generation !== currentGeneration) return;
            feedback.awaitingDispatch = false;
            feedback.settle();
        });
    }
    function settle() {
        if (!awaitingDispatch && !busy && !minimumTimer.running) requested = false;
    }
    function reset() {
        generation++;
        requested = false;
        awaitingDispatch = false;
        minimumTimer.stop();
    }
    onBusyChanged: settle()
    onScopeKeyChanged: reset()
    Timer {
        id: minimumTimer
        interval: feedback.minimumDuration
        onTriggered: feedback.settle()
    }
}
