import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "EmulatorHelpers.js" as Helpers

/// Double-buffered zero-flicker emulator display with desktop-grade mouse & keyboard ergonomics:
/// - Left tap / continuous 60Hz drag / long press (with ripple feedback)
/// - Mouse wheel scroll & Shift+Wheel horizontal scroll
/// - Ctrl/Cmd+Wheel & Alt+Drag dual-finger pinch zoom with 2 visual virtual-finger dots
/// - Right-click Back (configurable), Middle-click Home, Mouse side buttons
/// - Drag-and-drop .apk/.xapk/.hap/.app installation & file transfer
/// - Quick Chinese/Unicode text injection bar
Item {
    id: viewport
    property var theme: ({})
    property var bridge: null
    property string activePlatform: "android"
    property var activeDevice: null
    property bool isRunning: false
    property bool envReady: false
    property bool remoteMacMode: false
    property string remoteMacDeviceId: ""
    property bool landscape: false
    property bool rightClickBack: true
    property bool naturalScroll: false
    property int targetFps: 24
    property var keymapProfile: ({ items: [] })
    property bool keymapEditing: false
    property bool keymapHintsVisible: true

    signal startDeviceRequested(bool nativeWindow)
    signal openSetupRequested()
    signal openCreateRequested()
    signal openConnectAdbRequested()
    signal fileDropped(string localPath, bool isPackage)
    signal keymapSaved(var profile)
    signal keymapEditClosed()
    signal keyTriggered(string key)
    signal textInjected(string text)
    signal statusToast(string msg, bool isErr)

    property int frameSeq: 0
    property int activeBuf: 0
    property int currentFps: 0
    property int _fpsFrames: 0
    property bool _frameInFlight: false
    property bool _dragActive: false
    property bool _pinchDragActive: false
    property real _downNx: 0.5
    property real _downNy: 0.5
    property real _lastNx: 0.5
    property real _lastNy: 0.5
    property double _downTimeMs: 0
    property double _lastMoveSentMs: 0
    property bool _pinchDotsVisible: false
    property real _pinchCx: 0.5
    property real _pinchCy: 0.5
    property real _pinchRadius: 0.12
    property string _remoteDataUrl: ""

    readonly property bool supportsMultiTouch: !!(activeDevice && activeDevice.supportsMultiTouch)
    readonly property real deviceAspect: {
        var w = Number((activeDevice && activeDevice.width) || 1080);
        var h = Number((activeDevice && activeDevice.height) || 2400);
        if (w <= 0 || h <= 0) return 9.0 / 19.5;
        return landscape ? (Math.max(w, h) / Math.min(w, h)) : (Math.min(w, h) / Math.max(w, h));
    }

    function sendPointer(batch) {
        if (!isRunning || !activeDevice) return;
        if (remoteMacMode && activePlatform === "ios") {
            if (!bridge || !remoteMacDeviceId) return;
            var p0 = (batch.pointers && batch.pointers.length > 0) ? batch.pointers[0] : { nx: 0.5, ny: 0.5 };
            if (batch.action === "swipe") {
                bridge.callRemoteIos(remoteMacDeviceId, "swipe", {
                    udid: String(activeDevice.id),
                    nx: p0.nx, ny: p0.ny,
                    endNx: batch.endNx, endNy: batch.endNy,
                    logicalWidth: activeDevice.width || 393,
                    logicalHeight: activeDevice.height || 852
                }, null);
            } else if (batch.action === "tap" || batch.action === "long_press") {
                bridge.callRemoteIos(remoteMacDeviceId, "tap", {
                    udid: String(activeDevice.id),
                    nx: p0.nx, ny: p0.ny,
                    logicalWidth: activeDevice.width || 393,
                    logicalHeight: activeDevice.height || 852
                }, null);
            }
            return;
        }
        if (bridge) {
            bridge.postPointer(activePlatform, String(activeDevice.id || ""), batch, null);
        }
    }

    function sendWheel(nx, ny, dx, dy, isPinch) {
        if (!isRunning || !activeDevice) return;
        if (isPinch) {
            _pinchCx = nx;
            _pinchCy = ny;
            _pinchRadius = Math.max(0.06, Math.min(0.28, _pinchRadius + (dy > 0 ? 0.035 : -0.035)));
            _pinchDotsVisible = true;
            pinchHideTimer.restart();
        }
        if (remoteMacMode && activePlatform === "ios") {
            if (!bridge || !remoteMacDeviceId) return;
            var sign = naturalScroll ? 1.0 : -1.0;
            var dny = Math.max(-0.28, Math.min(0.28, (dy / 480.0) * sign));
            bridge.callRemoteIos(remoteMacDeviceId, "swipe", {
                udid: String(activeDevice.id),
                nx: nx, ny: Helpers.clamp01(ny - dny * 0.45),
                endNx: nx, endNy: Helpers.clamp01(ny + dny * 0.55),
                logicalWidth: activeDevice.width || 393,
                logicalHeight: activeDevice.height || 852
            }, null);
            return;
        }
        if (bridge) {
            bridge.postWheel(activePlatform, String(activeDevice.id || ""), {
                nx: nx, ny: ny, deltaX: dx, deltaY: dy, pinch: !!isPinch, natural: !!naturalScroll
            }, null);
        }
    }

    function requestNextFrame() {
        if (!isRunning || !activeDevice || _frameInFlight) return;
        if (remoteMacMode && activePlatform === "ios") {
            if (!bridge || !remoteMacDeviceId) return;
            _frameInFlight = true;
            bridge.callRemoteIos(remoteMacDeviceId, "screenshot", { udid: String(activeDevice.id) }, function(res) {
                viewport._frameInFlight = false;
                if (res && res.ok && res.dataUrl) {
                    viewport._remoteDataUrl = String(res.dataUrl);
                    viewport._fpsFrames += 1;
                }
            });
            return;
        }
        if (!bridge) return;
        var nextUrl = bridge.buildFrameUrl(activePlatform, String(activeDevice.id || ""), ++frameSeq);
        if (!nextUrl) return;
        _frameInFlight = true;
        if (activeBuf === 0) {
            bufB.source = nextUrl;
        } else {
            bufA.source = nextUrl;
        }
    }

    function spawnRipple(px, py) {
        rippleDot.x = px - rippleDot.width / 2;
        rippleDot.y = py - rippleDot.height / 2;
        rippleAnim.restart();
    }

    function forwardKeyPress(event) {
        if (keymapOverlay.handleRuntimeKeyPress(event.key, event.isAutoRepeat)) {
            event.accepted = true;
            return true;
        }
        return false;
    }

    function forwardKeyRelease(event) {
        if (keymapOverlay.handleRuntimeKeyRelease(event.key, event.isAutoRepeat)) {
            event.accepted = true;
            return true;
        }
        return false;
    }

    Timer {
        id: framePump
        running: viewport.isRunning && viewport.activeDevice !== null && viewport.visible
        repeat: true
        interval: viewport.remoteMacMode ? 320 : Math.max(33, Math.round(1000 / Math.max(5, Math.min(45, viewport.targetFps))))
        onTriggered: viewport.requestNextFrame()
    }

    Timer {
        id: fpsCounter
        running: viewport.isRunning
        repeat: true
        interval: 1000
        onTriggered: {
            viewport.currentFps = viewport._fpsFrames;
            viewport._fpsFrames = 0;
        }
    }

    Timer {
        id: pinchHideTimer
        interval: 420
        onTriggered: viewport._pinchDotsVisible = false
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 8

        // Top HUD Bar (Device title, platform badge, FPS, quick Chinese/Unicode text input, keycap cheat-sheet)
        Rectangle {
            Layout.fillWidth: true
            height: 38
            radius: 10
            color: theme.card || "#0E1529"
            border.color: theme.border || "#202C4D"

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 12
                anchors.rightMargin: 12
                spacing: 8

                Rectangle {
                    width: 8; height: 8; radius: 4
                    color: viewport.isRunning
                        ? (theme.success || "#42C49E")
                        : (viewport.activeDevice ? (theme.warning || "#F5C469") : (theme.muted || "#61708F"))
                }

                Text {
                    text: viewport.activeDevice ? String(viewport.activeDevice.name || viewport.activeDevice.id) : qsTr("未选择设备")
                    color: theme.text || "#F3F6FE"
                    font.pixelSize: 12
                    font.bold: true
                    elide: Text.ElideRight
                    Layout.maximumWidth: 180
                }

                Rectangle {
                    radius: 5
                    color: theme.cardAlt || "#131C35"
                    border.color: theme.border || "#202C4D"
                    implicitWidth: platTagLbl.implicitWidth + 12
                    implicitHeight: 20
                    Text {
                        id: platTagLbl
                        anchors.centerIn: parent
                        text: viewport.activePlatform === "android"
                            ? "Android"
                            : (viewport.activePlatform === "harmonyos" ? qsTr("鸿蒙") : "iOS")
                        color: theme.muted || "#9AA8C7"
                        font.pixelSize: 10
                        font.bold: true
                    }
                }

                Rectangle {
                    visible: viewport.isRunning
                    radius: 5
                    color: "#12382D"
                    implicitWidth: fpsLbl.implicitWidth + 10
                    implicitHeight: 20
                    Text {
                        id: fpsLbl
                        anchors.centerIn: parent
                        text: String(viewport.currentFps) + " FPS"
                        color: "#4BE3B4"
                        font.pixelSize: 10
                        font.bold: true
                    }
                }

                // Quick Chinese / Unicode text paste input
                TextField {
                    id: quickTextInput
                    Layout.fillWidth: true
                    Layout.minimumWidth: 120
                    implicitHeight: 28
                    visible: viewport.isRunning
                    placeholderText: qsTr("快捷输入中文 / 文本，回车直接粘贴至模拟器...")
                    font.pixelSize: 11
                    color: theme.text || "#F3F6FE"
                    leftPadding: 9; rightPadding: 9
                    onAccepted: {
                        if (text.length > 0) {
                            viewport.textInjected(text);
                            text = "";
                        }
                    }
                    background: Rectangle {
                        radius: 7
                        color: theme.cardAlt || "#131C35"
                        border.color: quickTextInput.activeFocus ? (theme.accent || "#169873") : (theme.border || "#202C4D")
                    }
                }

                Rectangle {
                    visible: viewport.isRunning
                    implicitHeight: 28
                    implicitWidth: sendInputRow.implicitWidth + 16
                    radius: 7
                    color: sendInputMa.containsMouse ? "#1AAD84" : (theme.accent || "#169873")
                    RowLayout {
                        id: sendInputRow
                        anchors.centerIn: parent
                        spacing: 4
                        EmulatorIcon { name: "send"; size: 11; color: "#FFFFFF" }
                        Text { text: qsTr("输入"); color: "#FFFFFF"; font.pixelSize: 11; font.bold: true }
                    }
                    MouseArea {
                        id: sendInputMa
                        anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                        onClicked: {
                            if (quickTextInput.text.length > 0) {
                                viewport.textInjected(quickTextInput.text);
                                quickTextInput.text = "";
                            }
                        }
                    }
                }

                Item { Layout.fillWidth: !viewport.isRunning }

                // Crisp Keycap Cheat-Sheet Pills
                RowLayout {
                    visible: viewport.width > 540
                    spacing: 6
                    Repeater {
                        model: [
                            { key: qsTr("滚轮"), desc: qsTr("滑动") },
                            { key: qsTr("Ctrl+滚轮"), desc: qsTr("缩放") },
                            { key: qsTr("右键"), desc: qsTr("返回") }
                        ]
                        delegate: RowLayout {
                            required property var modelData
                            spacing: 4
                            Rectangle {
                                radius: 4
                                color: theme.cardAlt || "#131C35"
                                border.color: theme.border || "#202C4D"
                                implicitWidth: keycapLbl.implicitWidth + 10
                                implicitHeight: 20
                                Text {
                                    id: keycapLbl
                                    anchors.centerIn: parent
                                    text: modelData.key
                                    color: theme.text || "#E2E8F8"
                                    font.pixelSize: 10
                                }
                            }
                            Text {
                                text: modelData.desc
                                color: theme.muted || "#8A99BC"
                                font.pixelSize: 10
                            }
                        }
                    }
                }
            }
        }

        // Main Center Stage
        Item {
            id: stage
            Layout.fillWidth: true
            Layout.fillHeight: true

            // Phone Bezel Container (fits cleanly inside stage preserving exact aspect ratio)
            readonly property real maxW: Math.max(180, stage.width - 24)
            readonly property real maxH: Math.max(240, stage.height - 20)
            readonly property real screenW: (maxW / maxH > viewport.deviceAspect) ? (maxH * viewport.deviceAspect) : maxW
            readonly property real screenH: (maxW / maxH > viewport.deviceAspect) ? maxH : (maxW / viewport.deviceAspect)

            Rectangle {
                id: bezel
                visible: viewport.isRunning
                anchors.centerIn: parent
                width: stage.screenW + 14
                height: stage.screenH + 14
                radius: 22
                color: "#0A0F1E"
                border.color: dropArea.containsDrag ? "#4BE3B4" : (theme.borderStrong || "#314372")
                border.width: dropArea.containsDrag ? 2.5 : 1.5

                // Inner Display Canvas
                Rectangle {
                    id: screenCanvas
                    anchors.fill: parent
                    anchors.margins: 7
                    radius: 16
                    color: "#05070F"
                    clip: true

                    // Double-buffered Image A
                    Image {
                        id: bufA
                        anchors.fill: parent
                        fillMode: Image.PreserveAspectFit
                        cache: false
                        asynchronous: true
                        smooth: true
                        visible: !viewport.remoteMacMode && viewport.activeBuf === 0
                        onStatusChanged: {
                            if (status === Image.Ready) {
                                viewport.activeBuf = 0;
                                viewport._fpsFrames += 1;
                                viewport._frameInFlight = false;
                            } else if (status === Image.Error) {
                                viewport._frameInFlight = false;
                            }
                        }
                    }

                    // Double-buffered Image B
                    Image {
                        id: bufB
                        anchors.fill: parent
                        fillMode: Image.PreserveAspectFit
                        cache: false
                        asynchronous: true
                        smooth: true
                        visible: !viewport.remoteMacMode && viewport.activeBuf === 1
                        onStatusChanged: {
                            if (status === Image.Ready) {
                                viewport.activeBuf = 1;
                                viewport._fpsFrames += 1;
                                viewport._frameInFlight = false;
                            } else if (status === Image.Error) {
                                viewport._frameInFlight = false;
                            }
                        }
                    }

                    // Remote Mac iOS JPEG Image
                    Image {
                        anchors.fill: parent
                        fillMode: Image.PreserveAspectFit
                        cache: false
                        smooth: true
                        visible: viewport.remoteMacMode
                        source: viewport._remoteDataUrl
                    }

                    // Booting / Waiting first frame overlay
                    ColumnLayout {
                        anchors.centerIn: parent
                        visible: viewport.isRunning && bufA.status !== Image.Ready && bufB.status !== Image.Ready && viewport._remoteDataUrl.length === 0
                        spacing: 8
                        BusyIndicator { Layout.alignment: Qt.AlignHCenter; running: parent.visible; width: 32; height: 32 }
                        Text {
                            Layout.alignment: Qt.AlignHCenter
                            text: qsTr("正在连接设备画面流...")
                            color: theme.muted || "#8A99BC"
                            font.pixelSize: 12
                        }
                    }

                    // Click Ripple Visual Feedback
                    Rectangle {
                        id: rippleDot
                        width: 28; height: 28; radius: 14
                        color: "transparent"
                        border.color: "#4BE3B4"
                        border.width: 2
                        opacity: 0
                        scale: 0.4
                        z: 15
                        ParallelAnimation {
                            id: rippleAnim
                            NumberAnimation { target: rippleDot; property: "opacity"; from: 0.9; to: 0.0; duration: 280 }
                            NumberAnimation { target: rippleDot; property: "scale"; from: 0.4; to: 1.5; duration: 280; easing.type: Easing.OutCubic }
                        }
                    }

                    // Dual-Finger Pinch Visual Virtual Dots
                    Repeater {
                        model: viewport._pinchDotsVisible ? [-1, 1] : []
                        delegate: Rectangle {
                            required property int modelData
                            width: 18; height: 18; radius: 9
                            z: 18
                            color: "#554BE3B4"
                            border.color: "#4BE3B4"
                            border.width: 2
                            x: Helpers.clamp01(viewport._pinchCx + modelData * viewport._pinchRadius * 0.7) * screenCanvas.width - 9
                            y: Helpers.clamp01(viewport._pinchCy + modelData * viewport._pinchRadius * 0.7) * screenCanvas.height - 9
                        }
                    }

                    // Desktop Mouse & Touch Area
                    MouseArea {
                        id: touchArea
                        anchors.fill: parent
                        enabled: viewport.isRunning && !viewport.keymapEditing
                        acceptedButtons: Qt.LeftButton | Qt.RightButton | Qt.MiddleButton | Qt.BackButton | Qt.ForwardButton
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor

                        onPressed: function(mouse) {
                            var nx = Helpers.clamp01(mouse.x / Math.max(1, width));
                            var ny = Helpers.clamp01(mouse.y / Math.max(1, height));
                            viewport.spawnRipple(mouse.x, mouse.y);

                            if (mouse.button === Qt.RightButton) {
                                if (viewport.rightClickBack) viewport.keyTriggered("back");
                                return;
                            }
                            if (mouse.button === Qt.MiddleButton) {
                                viewport.keyTriggered("home");
                                return;
                            }
                            if (mouse.button === Qt.BackButton) {
                                viewport.keyTriggered("back");
                                return;
                            }
                            if (mouse.button === Qt.ForwardButton) {
                                viewport.keyTriggered("recents");
                                return;
                            }

                            viewport._downNx = nx;
                            viewport._downNy = ny;
                            viewport._lastNx = nx;
                            viewport._lastNy = ny;
                            viewport._downTimeMs = Date.now();
                            viewport._lastMoveSentMs = viewport._downTimeMs;

                            // Alt + Left Drag => Dual-Finger Pinch Zoom
                            if (mouse.modifiers & Qt.AltModifier) {
                                viewport._pinchDragActive = true;
                                viewport._pinchCx = 0.5;
                                viewport._pinchCy = 0.5;
                                viewport._pinchRadius = Math.max(0.06, Math.hypot(nx - 0.5, ny - 0.5));
                                viewport._pinchDotsVisible = true;
                                viewport.sendPointer({
                                    action: "down",
                                    pointers: [
                                        { id: 0, nx: nx, ny: ny, pressure: 1 },
                                        { id: 1, nx: Helpers.clamp01(1.0 - nx), ny: Helpers.clamp01(1.0 - ny), pressure: 1 }
                                    ]
                                });
                                return;
                            }

                            viewport._dragActive = true;
                            if (viewport.supportsMultiTouch) {
                                viewport.sendPointer({
                                    action: "down",
                                    pointers: [{ id: 0, nx: nx, ny: ny, pressure: 1 }]
                                });
                            }
                        }

                        onPositionChanged: function(mouse) {
                            if (!viewport._dragActive && !viewport._pinchDragActive) return;
                            var nx = Helpers.clamp01(mouse.x / Math.max(1, width));
                            var ny = Helpers.clamp01(mouse.y / Math.max(1, height));
                            viewport._lastNx = nx;
                            viewport._lastNy = ny;

                            var now = Date.now();
                            if (now - viewport._lastMoveSentMs < 16) return;
                            viewport._lastMoveSentMs = now;

                            if (viewport._pinchDragActive) {
                                viewport._pinchRadius = Math.max(0.05, Math.min(0.38, Math.hypot(nx - 0.5, ny - 0.5)));
                                viewport.sendPointer({
                                    action: "move",
                                    pointers: [
                                        { id: 0, nx: nx, ny: ny, pressure: 1 },
                                        { id: 1, nx: Helpers.clamp01(1.0 - nx), ny: Helpers.clamp01(1.0 - ny), pressure: 1 }
                                    ]
                                });
                            } else if (viewport.supportsMultiTouch) {
                                viewport.sendPointer({
                                    action: "move",
                                    pointers: [{ id: 0, nx: nx, ny: ny, pressure: 1 }]
                                });
                            }
                        }

                        onReleased: function(mouse) {
                            var nx = Helpers.clamp01(mouse.x / Math.max(1, width));
                            var ny = Helpers.clamp01(mouse.y / Math.max(1, height));

                            if (viewport._pinchDragActive) {
                                viewport._pinchDragActive = false;
                                viewport._pinchDotsVisible = false;
                                viewport.sendPointer({
                                    action: "up",
                                    pointers: [
                                        { id: 0, nx: nx, ny: ny, pressure: 0 },
                                        { id: 1, nx: Helpers.clamp01(1.0 - nx), ny: Helpers.clamp01(1.0 - ny), pressure: 0 }
                                    ]
                                });
                                return;
                            }
                            if (!viewport._dragActive) return;
                            viewport._dragActive = false;

                            if (viewport.supportsMultiTouch) {
                                viewport.sendPointer({
                                    action: "up",
                                    pointers: [{ id: 0, nx: nx, ny: ny, pressure: 0 }]
                                });
                                return;
                            }

                            // Discrete driver path (USB ADB / HarmonyOS hdc / iOS idb)
                            var dist = Math.hypot(nx - viewport._downNx, ny - viewport._downNy);
                            var dur = Math.max(40, Math.min(1800, Date.now() - viewport._downTimeMs));
                            if (dist >= 0.025) {
                                viewport.sendPointer({
                                    action: "swipe",
                                    pointers: [{ id: 0, nx: viewport._downNx, ny: viewport._downNy, pressure: 1 }],
                                    endNx: nx,
                                    endNy: ny,
                                    durationMs: dur
                                });
                            } else if (dur >= 480) {
                                viewport.sendPointer({
                                    action: "long_press",
                                    pointers: [{ id: 0, nx: nx, ny: ny, pressure: 1 }],
                                    durationMs: dur
                                });
                            } else {
                                viewport.sendPointer({
                                    action: "tap",
                                    pointers: [{ id: 0, nx: nx, ny: ny, pressure: 1 }]
                                });
                            }
                        }

                        onWheel: function(wheel) {
                            var nx = Helpers.clamp01(wheel.x / Math.max(1, width));
                            var ny = Helpers.clamp01(wheel.y / Math.max(1, height));
                            var isPinch = !!(wheel.modifiers & (Qt.ControlModifier | Qt.MetaModifier));
                            var isHoriz = !!(wheel.modifiers & Qt.ShiftModifier);
                            var dx = isHoriz ? wheel.angleDelta.y : wheel.angleDelta.x;
                            var dy = isHoriz ? 0 : wheel.angleDelta.y;
                            viewport.sendWheel(nx, ny, dx, dy, isPinch);
                        }
                    }

                    // Visual Keymap Overlay
                    EmulatorKeymapOverlay {
                        id: keymapOverlay
                        anchors.fill: parent
                        z: 20
                        theme: viewport.theme
                        keymapProfile: viewport.keymapProfile
                        editMode: viewport.keymapEditing
                        hintsVisible: viewport.keymapHintsVisible
                        onSaveRequested: function(prof) { viewport.keymapSaved(prof); }
                        onCloseEditRequested: viewport.keymapEditClosed()
                        onTriggerTouch: function(action, pointers) {
                            viewport.sendPointer({ action: action, pointers: pointers });
                        }
                        onTriggerTap: function(nx, ny) {
                            viewport.sendPointer({
                                action: "tap",
                                pointers: [{ id: 0, nx: nx, ny: ny, pressure: 1 }]
                            });
                        }
                    }

                    // Drag-and-Drop Overlay for APK/XAPK/HAP/APP & Files
                    DropArea {
                        id: dropArea
                        anchors.fill: parent
                        onDropped: function(drop) {
                            if (!drop.hasUrls) return;
                            var urls = Helpers.toList(drop.urls);
                            for (var i = 0; i < urls.length; i++) {
                                var p = Helpers.cleanFileUrl(String(urls[i]));
                                if (p) viewport.fileDropped(p, Helpers.isInstallablePackagePath(p));
                            }
                        }
                        Rectangle {
                            anchors.fill: parent
                            visible: dropArea.containsDrag
                            color: "#CC091815"
                            radius: 16
                            z: 30
                            ColumnLayout {
                                anchors.centerIn: parent
                                spacing: 10
                                Rectangle {
                                    Layout.alignment: Qt.AlignHCenter
                                    width: 56; height: 56; radius: 14
                                    color: "#224BE3B4"
                                    border.color: "#4BE3B4"
                                    EmulatorIcon {
                                        anchors.centerIn: parent
                                        name: "package"
                                        size: 28
                                        color: "#4BE3B4"
                                    }
                                }
                                Text {
                                    Layout.alignment: Qt.AlignHCenter
                                    text: qsTr("松开鼠标即可安装应用包或传文件到设备")
                                    color: "#4BE3B4"
                                    font.pixelSize: 13
                                    font.bold: true
                                }
                            }
                        }
                    }
                }
            }

            // Subtle ambient studio backdrop behind the Welcome Hero card
            Rectangle {
                visible: !viewport.isRunning
                anchors.centerIn: parent
                width: Math.min(700, stage.width - 20)
                height: Math.min(460, stage.height - 20)
                radius: height / 2
                opacity: 0.22
                gradient: Gradient {
                    orientation: Gradient.Horizontal
                    GradientStop { position: 0.0; color: "transparent" }
                    GradientStop { position: 0.5; color: theme.accentSoft || "#102E29" }
                    GradientStop { position: 1.0; color: "transparent" }
                }
            }

            // Stopped / Empty Studio Welcome Stage
            Rectangle {
                visible: !viewport.isRunning
                anchors.centerIn: parent
                width: Math.min(620, Math.max(340, stage.width - 40))
                implicitHeight: heroCol.implicitHeight + 44
                radius: 16
                color: theme.card || "#0E1529"
                border.color: theme.borderStrong || "#2D3E6B"
                border.width: 1
                clip: true

                // Subtle top emerald accent hairline
                Rectangle {
                    anchors.top: parent.top
                    anchors.left: parent.left
                    anchors.right: parent.right
                    height: 2
                    gradient: Gradient {
                        orientation: Gradient.Horizontal
                        GradientStop { position: 0.0; color: "transparent" }
                        GradientStop { position: 0.3; color: "#169873" }
                        GradientStop { position: 0.7; color: "#36C9A0" }
                        GradientStop { position: 1.0; color: "transparent" }
                    }
                }

                ColumnLayout {
                    id: heroCol
                    anchors.fill: parent
                    anchors.margins: 22
                    spacing: 16

                    // Header row: stylized vector device emblem + title + subtitle
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 14

                        Rectangle {
                            width: 50; height: 50; radius: 13
                            gradient: Gradient {
                                GradientStop { position: 0.0; color: "#107358" }
                                GradientStop { position: 1.0; color: "#1BB488" }
                            }
                            EmulatorIcon {
                                anchors.centerIn: parent
                                name: "device"
                                size: 26
                                color: "#FFFFFF"
                            }
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 4
                            RowLayout {
                                spacing: 8
                                Text {
                                    text: viewport.activeDevice
                                        ? String(viewport.activeDevice.name || viewport.activeDevice.id)
                                        : (viewport.activePlatform === "android"
                                            ? qsTr("Android 模拟器工作台")
                                            : (viewport.activePlatform === "harmonyos"
                                                ? qsTr("鸿蒙设备工作台")
                                                : qsTr("iOS 模拟器工作台")))
                                    color: theme.text || "#F3F6FE"
                                    font.pixelSize: 17
                                    font.bold: true
                                    elide: Text.ElideRight
                                    Layout.fillWidth: true
                                }
                                Rectangle {
                                    visible: !viewport.activeDevice
                                    radius: 6
                                    color: viewport.envReady ? (theme.accentSoft || "#102E29") : (theme.warningSoft || "#241D14")
                                    border.color: viewport.envReady ? (theme.accent || "#169873") : (theme.warning || "#D9A441")
                                    implicitWidth: envBadgeRow.implicitWidth + 12
                                    implicitHeight: 22
                                    RowLayout {
                                        id: envBadgeRow
                                        anchors.centerIn: parent
                                        spacing: 4
                                        Rectangle {
                                            width: 6; height: 6; radius: 3
                                            color: viewport.envReady ? (theme.success || "#42C49E") : (theme.warning || "#F5C469")
                                        }
                                        Text {
                                            text: viewport.envReady ? qsTr("引擎就绪") : qsTr("引擎待部署")
                                            color: viewport.envReady ? (theme.success || "#6EE0BC") : (theme.warning || "#F5C469")
                                            font.pixelSize: 10
                                            font.bold: true
                                        }
                                    }
                                }
                            }
                            Text {
                                Layout.fillWidth: true
                                wrapMode: Text.WordWrap
                                color: theme.muted || "#8A99BC"
                                font.pixelSize: 12
                                text: viewport.activeDevice
                                    ? (String(viewport.activeDevice.osVersion || "") + " · "
                                        + String(viewport.activeDevice.width || 1080) + "×" + String(viewport.activeDevice.height || 2400)
                                        + qsTr(" · 已停止，可随时启动内嵌画布或独立原生窗口"))
                                    : (viewport.activePlatform === "android"
                                        ? qsTr("内置独立引擎一键部署，支持桌面级键鼠操控与 MCP AI 自动化")
                                        : (viewport.activePlatform === "harmonyos"
                                            ? qsTr("支持本地鸿蒙模拟器与 hdc 真机接入，统一键鼠控制与 HAP 拖放安装")
                                            : qsTr("支持本机 macOS 模拟器或同账号在线 Mac 远程操控 iOS 设备")))
                            }
                        }
                    }

                    // 3-Step Visual Onboarding Strip (only when no device selected)
                    RowLayout {
                        Layout.fillWidth: true
                        visible: viewport.activeDevice === null
                        spacing: 10

                        // Step 1: Engine
                        Rectangle {
                            Layout.fillWidth: true
                            Layout.preferredWidth: 1
                            implicitHeight: step1Col.implicitHeight + 18
                            radius: 10
                            color: step1Ma.containsMouse ? (theme.hover || "#1A2544") : (theme.cardAlt || "#121B31")
                            border.color: viewport.envReady ? (theme.accent || "#169873") : (theme.warning || "#D9A441")
                            border.width: 1
                            ColumnLayout {
                                id: step1Col
                                anchors.fill: parent
                                anchors.margins: 10
                                spacing: 5
                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: 6
                                    Rectangle {
                                        width: 20; height: 20; radius: 10
                                        color: viewport.envReady ? (theme.accent || "#169873") : (theme.warningSoft || "#2E2312")
                                        border.color: viewport.envReady ? "transparent" : (theme.warning || "#F5C469")
                                        EmulatorIcon {
                                            visible: viewport.envReady
                                            anchors.centerIn: parent; name: "check"; size: 11; color: "#FFFFFF"
                                        }
                                        Text {
                                            visible: !viewport.envReady
                                            anchors.centerIn: parent; text: "1"; color: theme.warning || "#F5C469"; font.pixelSize: 10; font.bold: true
                                        }
                                    }
                                    Text {
                                        text: qsTr("部署引擎")
                                        color: theme.text || "#F3F6FE"
                                        font.pixelSize: 12
                                        font.bold: true
                                    }
                                }
                                Text {
                                    Layout.fillWidth: true
                                    wrapMode: Text.WordWrap
                                    color: theme.muted || "#8A99BC"
                                    font.pixelSize: 11
                                    text: viewport.envReady ? qsTr("运行组件与加速已就绪") : qsTr("一键安装独立引擎与镜像")
                                }
                            }
                            MouseArea {
                                id: step1Ma
                                anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                                onClicked: viewport.openSetupRequested()
                            }
                        }

                        // Step 2: Create Instance
                        Rectangle {
                            Layout.fillWidth: true
                            Layout.preferredWidth: 1
                            implicitHeight: step2Col.implicitHeight + 18
                            radius: 10
                            color: step2Ma.containsMouse ? (theme.hover || "#1A2544") : (theme.cardAlt || "#121B31")
                            border.color: theme.border || "#202C4D"
                            border.width: 1
                            ColumnLayout {
                                id: step2Col
                                anchors.fill: parent
                                anchors.margins: 10
                                spacing: 5
                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: 6
                                    Rectangle {
                                        width: 20; height: 20; radius: 10
                                        color: theme.card || "#0E1529"
                                        border.color: theme.borderStrong || "#314372"
                                        Text { anchors.centerIn: parent; text: "2"; color: theme.text || "#F3F6FE"; font.pixelSize: 10; font.bold: true }
                                    }
                                    Text {
                                        text: qsTr("创建实例")
                                        color: theme.text || "#F3F6FE"
                                        font.pixelSize: 12
                                        font.bold: true
                                    }
                                }
                                Text {
                                    Layout.fillWidth: true
                                    wrapMode: Text.WordWrap
                                    color: theme.muted || "#8A99BC"
                                    font.pixelSize: 11
                                    text: qsTr("自定义机型、分辨率与内存")
                                }
                            }
                            MouseArea {
                                id: step2Ma
                                anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                                onClicked: viewport.openCreateRequested()
                            }
                        }

                        // Step 3: Controls & Automation
                        Rectangle {
                            Layout.fillWidth: true
                            Layout.preferredWidth: 1
                            implicitHeight: step3Col.implicitHeight + 18
                            radius: 10
                            color: theme.cardAlt || "#121B31"
                            border.color: theme.border || "#202C4D"
                            border.width: 1
                            ColumnLayout {
                                id: step3Col
                                anchors.fill: parent
                                anchors.margins: 10
                                spacing: 5
                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: 6
                                    Rectangle {
                                        width: 20; height: 20; radius: 10
                                        color: theme.card || "#0E1529"
                                        border.color: theme.borderStrong || "#314372"
                                        Text { anchors.centerIn: parent; text: "3"; color: theme.text || "#F3F6FE"; font.pixelSize: 10; font.bold: true }
                                    }
                                    Text {
                                        text: qsTr("键鼠操控")
                                        color: theme.text || "#F3F6FE"
                                        font.pixelSize: 12
                                        font.bold: true
                                    }
                                }
                                Text {
                                    Layout.fillWidth: true
                                    wrapMode: Text.WordWrap
                                    color: theme.muted || "#8A99BC"
                                    font.pixelSize: 11
                                    text: qsTr("拖放装包、键鼠映射与多开同步")
                                }
                            }
                        }
                    }

                    // Feature capability pills
                    Flow {
                        Layout.fillWidth: true
                        spacing: 6
                        Repeater {
                            model: [
                                qsTr("滚轮滑动 & 双指缩放"),
                                qsTr("WASD 键鼠映射"),
                                qsTr("拖放安装 APK / HAP"),
                                qsTr("操作录制 & 多开同步")
                            ]
                            delegate: Rectangle {
                                required property string modelData
                                radius: 6
                                color: theme.cardAlt || "#121B31"
                                border.color: theme.border || "#202C4D"
                                implicitWidth: capLbl.implicitWidth + 14
                                implicitHeight: 24
                                Text {
                                    id: capLbl
                                    anchors.centerIn: parent
                                    text: modelData
                                    color: theme.muted || "#9AA8C7"
                                    font.pixelSize: 10
                                }
                            }
                        }
                    }

                    Rectangle { Layout.fillWidth: true; height: 1; color: theme.border || "#202C4D"; opacity: 0.7 }

                    // Clean Single Primary CTA + Secondary Actions Row
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 10

                        // Stopped device selected: Start embedded / native
                        Rectangle {
                            visible: viewport.activeDevice !== null
                            implicitHeight: 38
                            implicitWidth: startEmbRow.implicitWidth + 28
                            radius: 9
                            color: startEmbMa.containsMouse ? "#1AAD84" : (theme.accent || "#169873")
                            RowLayout {
                                id: startEmbRow
                                anchors.centerIn: parent
                                spacing: 6
                                EmulatorIcon { name: "play"; size: 13; color: "#FFFFFF" }
                                Text { text: qsTr("启动内嵌画布"); color: "#FFFFFF"; font.pixelSize: 12; font.bold: true }
                            }
                            MouseArea {
                                id: startEmbMa
                                anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                                onClicked: viewport.startDeviceRequested(false)
                            }
                        }

                        Rectangle {
                            visible: viewport.activeDevice !== null
                            implicitHeight: 38
                            implicitWidth: startNatRow.implicitWidth + 26
                            radius: 9
                            color: startNatMa.containsMouse ? (theme.hover || "#1A2544") : (theme.cardAlt || "#131C35")
                            border.color: theme.borderStrong || "#314372"
                            RowLayout {
                                id: startNatRow
                                anchors.centerIn: parent
                                spacing: 6
                                EmulatorIcon { name: "external"; size: 13; color: theme.text || "#F3F6FE" }
                                Text { text: qsTr("独立原生窗口"); color: theme.text || "#F3F6FE"; font.pixelSize: 12 }
                            }
                            MouseArea {
                                id: startNatMa
                                anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                                onClicked: viewport.startDeviceRequested(true)
                            }
                        }

                        // No device selected: smart single primary CTA (Setup when !envReady, Create when envReady)
                        Rectangle {
                            visible: viewport.activeDevice === null
                            implicitHeight: 38
                            implicitWidth: heroPrimaryRow.implicitWidth + 28
                            radius: 9
                            color: heroPrimaryMa.containsMouse ? "#1AAD84" : (theme.accent || "#169873")
                            RowLayout {
                                id: heroPrimaryRow
                                anchors.centerIn: parent
                                spacing: 6
                                EmulatorIcon {
                                    name: viewport.envReady ? "plus" : "download"
                                    size: 14
                                    color: "#FFFFFF"
                                }
                                Text {
                                    text: viewport.envReady ? qsTr("新建模拟器实例") : qsTr("一键部署运行环境")
                                    color: "#FFFFFF"
                                    font.pixelSize: 12
                                    font.bold: true
                                }
                            }
                            MouseArea {
                                id: heroPrimaryMa
                                anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                                onClicked: {
                                    if (viewport.envReady) viewport.openCreateRequested();
                                    else viewport.openSetupRequested();
                                }
                            }
                        }

                        Rectangle {
                            visible: viewport.activeDevice === null
                            implicitHeight: 38
                            implicitWidth: heroSecRow.implicitWidth + 24
                            radius: 9
                            color: heroSecMa.containsMouse ? (theme.hover || "#1A2544") : (theme.cardAlt || "#131C35")
                            border.color: theme.borderStrong || "#314372"
                            RowLayout {
                                id: heroSecRow
                                anchors.centerIn: parent
                                spacing: 6
                                EmulatorIcon {
                                    name: viewport.envReady ? "tools" : "plus"
                                    size: 13
                                    color: theme.text || "#F3F6FE"
                                }
                                Text {
                                    text: viewport.envReady ? qsTr("管理环境与镜像") : qsTr("新建模拟器")
                                    color: theme.text || "#F3F6FE"
                                    font.pixelSize: 12
                                }
                            }
                            MouseArea {
                                id: heroSecMa
                                anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                                onClicked: {
                                    if (viewport.envReady) viewport.openSetupRequested();
                                    else viewport.openCreateRequested();
                                }
                            }
                        }

                        Item { Layout.fillWidth: true }

                        Rectangle {
                            visible: viewport.activeDevice === null && viewport.activePlatform === "android"
                            implicitHeight: 38
                            implicitWidth: heroAdbRow.implicitWidth + 20
                            radius: 9
                            color: heroAdbMa.containsMouse ? (theme.hover || "#1A2544") : "transparent"
                            border.color: heroAdbMa.containsMouse ? (theme.borderStrong || "#314372") : "transparent"
                            RowLayout {
                                id: heroAdbRow
                                anchors.centerIn: parent
                                spacing: 5
                                EmulatorIcon { name: "plug"; size: 13; color: theme.muted || "#9AA8C7" }
                                Text { text: qsTr("连接远程 ADB"); color: theme.muted || "#9AA8C7"; font.pixelSize: 12 }
                            }
                            MouseArea {
                                id: heroAdbMa
                                anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                                onClicked: viewport.openConnectAdbRequested()
                            }
                        }
                    }
                }
            }
        }
    }
}
