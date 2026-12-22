import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "EmulatorHelpers.js" as Helpers

/// Visual Keymap Overlay:
/// - In Edit Mode: drag buttons anywhere on screen, add Tap / WASD Stick / Rapid-Fire nodes, adjust radius & save.
/// - In Play Mode: displays subtle translucent key hints (toggle with F12) and translates keyboard presses into real-time multi-touch events.
Item {
    id: overlay
    property var theme: ({})
    property var keymapProfile: ({ id: "", name: "", platform: "android", deviceId: "", items: [] })
    property bool editMode: false
    property bool hintsVisible: true
    property var pressedKeys: ({})

    signal saveRequested(var updatedProfile)
    signal closeEditRequested()
    signal triggerTouch(string action, var pointers)
    signal triggerTap(real nx, real ny)

    property var editableItems: Helpers.toList(keymapProfile && keymapProfile.items)
    property int selectedItemIndex: -1

    onKeymapProfileChanged: {
        editableItems = Helpers.toList(keymapProfile && keymapProfile.items).map(function(it) {
            return Object.assign({}, it);
        });
    }

    function addItem(kind) {
        var next = Helpers.toList(editableItems).slice();
        var idx = next.length + 1;
        var keyName = kind === "wasd" ? "WASD" : (kind === "rapid" ? "U" : String.fromCharCode(65 + ((idx + 5) % 20)));
        next.push({
            id: "km-" + Date.now() + "-" + idx,
            kind: kind,
            label: kind === "wasd" ? "WASD" : (kind === "rapid" ? (keyName + "×8") : keyName),
            key: keyName,
            nx: kind === "wasd" ? 0.24 : 0.72,
            ny: kind === "wasd" ? 0.75 : (0.35 + ((idx % 4) * 0.12)),
            radius: kind === "wasd" ? 0.11 : 0.05,
            rateHz: kind === "rapid" ? 8 : 0,
            steps: []
        });
        editableItems = next;
        selectedItemIndex = next.length - 1;
    }

    function removeItem(idx) {
        var next = Helpers.toList(editableItems).slice();
        if (idx >= 0 && idx < next.length) {
            next.splice(idx, 1);
            editableItems = next;
            selectedItemIndex = -1;
        }
    }

    function commitSave() {
        var prof = Object.assign({}, keymapProfile || {}, { items: editableItems });
        saveRequested(prof);
    }

    function handleRuntimeKeyPress(qtKey, isAutoRepeat) {
        if (editMode || isAutoRepeat) return false;
        var lbl = Helpers.keyCodeToLabel(qtKey);
        if (!lbl) return false;
        var items = Helpers.toList(editableItems);
        var upper = lbl.toUpperCase();

        // Check WASD virtual stick
        if (upper === "W" || upper === "A" || upper === "S" || upper === "D") {
            for (var i = 0; i < items.length; i++) {
                if (items[i].kind === "wasd") {
                    var nextMap = Object.assign({}, pressedKeys);
                    nextMap[upper] = true;
                    pressedKeys = nextMap;
                    var target = Helpers.computeWasdTarget(items[i], pressedKeys);
                    triggerTouch("move", [{ id: 2, nx: target.nx, ny: target.ny, pressure: 1 }]);
                    return true;
                }
            }
        }

        // Check single tap or rapid-fire bindings
        for (var j = 0; j < items.length; j++) {
            var it = items[j];
            if (String(it.key || "").toUpperCase() === upper) {
                var pm = Object.assign({}, pressedKeys);
                pm[upper] = true;
                pressedKeys = pm;
                if (it.kind === "rapid") {
                    rapidTargetNx = Helpers.clamp01(it.nx);
                    rapidTargetNy = Helpers.clamp01(it.ny);
                    rapidKey = upper;
                    rapidTimer.interval = Math.max(40, Math.round(1000 / Math.max(2, Number(it.rateHz || 8))));
                    triggerTap(rapidTargetNx, rapidTargetNy);
                    rapidTimer.restart();
                    return true;
                } else {
                    triggerTouch("down", [{ id: 3 + (j % 5), nx: Helpers.clamp01(it.nx), ny: Helpers.clamp01(it.ny), pressure: 1 }]);
                    return true;
                }
            }
        }
        return false;
    }

    function handleRuntimeKeyRelease(qtKey, isAutoRepeat) {
        if (editMode || isAutoRepeat) return false;
        var lbl = Helpers.keyCodeToLabel(qtKey);
        if (!lbl) return false;
        var upper = lbl.toUpperCase();
        var nextMap = Object.assign({}, pressedKeys);
        delete nextMap[upper];
        pressedKeys = nextMap;

        if (rapidKey === upper) {
            rapidTimer.stop();
            rapidKey = "";
            return true;
        }

        var items = Helpers.toList(editableItems);
        if (upper === "W" || upper === "A" || upper === "S" || upper === "D") {
            for (var i = 0; i < items.length; i++) {
                if (items[i].kind === "wasd") {
                    var target = Helpers.computeWasdTarget(items[i], pressedKeys);
                    triggerTouch(target.active ? "move" : "up", [{ id: 2, nx: target.nx, ny: target.ny, pressure: target.active ? 1 : 0 }]);
                    return true;
                }
            }
        }

        for (var j = 0; j < items.length; j++) {
            var it = items[j];
            if (String(it.key || "").toUpperCase() === upper) {
                triggerTouch("up", [{ id: 3 + (j % 5), nx: Helpers.clamp01(it.nx), ny: Helpers.clamp01(it.ny), pressure: 0 }]);
                return true;
            }
        }
        return false;
    }

    property string rapidKey: ""
    property real rapidTargetNx: 0.5
    property real rapidTargetNy: 0.5
    Timer {
        id: rapidTimer
        repeat: true
        interval: 125
        onTriggered: overlay.triggerTap(overlay.rapidTargetNx, overlay.rapidTargetNy)
    }

    // Dim veil only while actively editing keymap
    Rectangle {
        anchors.fill: parent
        visible: overlay.editMode
        color: "#55060B18"
        radius: 12
    }

    // Visual keymap nodes
    Repeater {
        model: (overlay.editMode || overlay.hintsVisible) ? overlay.editableItems : []

        delegate: Item {
            id: node
            required property var modelData
            required property int index
            readonly property bool isWasd: String(modelData.kind || "") === "wasd"
            readonly property bool isRapid: String(modelData.kind || "") === "rapid"
            readonly property bool isPressed: !!overlay.pressedKeys[String(modelData.key || "").toUpperCase()]
            readonly property real nodeRadiusPx: isWasd
                ? Math.max(36, Math.min(overlay.width, overlay.height) * Number(modelData.radius || 0.11))
                : 20

            x: Helpers.clamp01(modelData.nx) * overlay.width - width / 2
            y: Helpers.clamp01(modelData.ny) * overlay.height - height / 2
            width: nodeRadiusPx * 2
            height: nodeRadiusPx * 2
            z: overlay.selectedItemIndex === index ? 10 : 5

            Rectangle {
                anchors.fill: parent
                radius: width / 2
                color: isPressed
                    ? "#AA169873"
                    : (overlay.editMode
                        ? (isWasd ? "#55169873" : (isRapid ? "#66B87A14" : "#663D5AF1"))
                        : "#3310182C")
                border.color: overlay.selectedItemIndex === index
                    ? "#4BE3B4"
                    : (isWasd ? "#3CD3A4" : (isRapid ? "#F5C469" : "#7B97FF"))
                border.width: overlay.editMode ? 2 : 1.2

                Text {
                    anchors.centerIn: parent
                    text: isWasd ? "W\nA  +  D\nS" : String(modelData.key || "K")
                    color: "#FFFFFF"
                    font.pixelSize: isWasd ? 10 : 12
                    font.bold: true
                    horizontalAlignment: Text.AlignHCenter
                    opacity: overlay.editMode ? 1.0 : 0.85
                }
            }

            // Delete pill when editing
            Rectangle {
                visible: overlay.editMode
                width: 18; height: 18; radius: 9
                anchors.top: parent.top
                anchors.right: parent.right
                color: "#C83E52"
                Text {
                    anchors.centerIn: parent
                    text: "×"
                    color: "#FFFFFF"
                    font.pixelSize: 11
                    font.bold: true
                }
                MouseArea {
                    anchors.fill: parent
                    cursorShape: Qt.PointingHandCursor
                    onClicked: overlay.removeItem(node.index)
                }
            }

            // Drag handle in Edit Mode
            MouseArea {
                anchors.fill: parent
                visible: overlay.editMode
                cursorShape: Qt.OpenHandCursor
                property real startMouseX: 0
                property real startMouseY: 0
                property real startNx: 0.5
                property real startNy: 0.5

                onPressed: function(mouse) {
                    overlay.selectedItemIndex = node.index;
                    startMouseX = mouse.x;
                    startMouseY = mouse.y;
                    startNx = Helpers.clamp01(node.modelData.nx);
                    startNy = Helpers.clamp01(node.modelData.ny);
                }
                onPositionChanged: function(mouse) {
                    if (!pressed || overlay.width <= 1 || overlay.height <= 1) return;
                    var dx = (mouse.x - startMouseX) / overlay.width;
                    var dy = (mouse.y - startMouseY) / overlay.height;
                    var next = Helpers.toList(overlay.editableItems).slice();
                    var updated = Object.assign({}, next[node.index], {
                        nx: Helpers.clamp01(startNx + dx),
                        ny: Helpers.clamp01(startNy + dy)
                    });
                    next[node.index] = updated;
                    overlay.editableItems = next;
                }
            }
        }
    }

    // Floating Edit Toolbar at top of viewport
    Rectangle {
        visible: overlay.editMode
        anchors.top: parent.top
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.topMargin: 8
        width: Math.min(parent.width - 16, editBarRow.implicitWidth + 16)
        height: 36
        radius: 10
        color: "#E80E1529"
        border.color: theme.accent || "#169873"
        z: 20

        RowLayout {
            id: editBarRow
            anchors.centerIn: parent
            spacing: 6

            Button {
                implicitHeight: 26
                onClicked: overlay.addItem("tap")
                background: Rectangle { radius: 6; color: "#1C2847" }
                contentItem: Text { text: qsTr("+ 单击键"); color: "#FFFFFF"; font.pixelSize: 11; leftPadding: 6; rightPadding: 6 }
            }
            Button {
                implicitHeight: 26
                onClicked: overlay.addItem("wasd")
                background: Rectangle { radius: 6; color: "#12382D" }
                contentItem: Text { text: qsTr("+ 摇杆"); color: "#4BE3B4"; font.pixelSize: 11; leftPadding: 6; rightPadding: 6 }
            }
            Button {
                implicitHeight: 26
                onClicked: overlay.addItem("rapid")
                background: Rectangle { radius: 6; color: "#382C12" }
                contentItem: Text { text: qsTr("+ 连击"); color: "#F5C469"; font.pixelSize: 11; leftPadding: 6; rightPadding: 6 }
            }
            Button {
                implicitHeight: 26
                onClicked: { overlay.commitSave(); overlay.closeEditRequested(); }
                background: Rectangle { radius: 6; color: theme.accent || "#169873" }
                contentItem: Text { text: qsTr("保存键位"); color: "#FFFFFF"; font.pixelSize: 11; font.bold: true; leftPadding: 8; rightPadding: 8 }
            }
            Button {
                implicitHeight: 26
                onClicked: overlay.closeEditRequested()
                background: Rectangle { radius: 6; color: "#281520" }
                contentItem: Text { text: qsTr("完成"); color: "#E86A7D"; font.pixelSize: 11; leftPadding: 6; rightPadding: 6 }
            }
        }
    }
}
