import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "RemoteHelpers.js" as RemoteHelpers

Rectangle {
    id: stageRoot
    required property var remote

    property real lastClickNormX: -1
    property real lastClickNormY: -1
    property bool showClickRipple: false
    property int pendingWheelDx: 0
    property int pendingWheelDy: 0
    property real pendingWheelX: 0.5
    property real pendingWheelY: 0.5
    property bool toolbarExpanded: true
    property bool fitToWindow: true
    property bool inputDockOpen: false
    property real pressCanvasX: 0
    property real pressCanvasY: 0
    property string activeMouseButton: "left"
    property bool sentMouseDown: false
    property double lastMouseMoveMs: 0

    color: remote.cBg

    Timer {
        id: rippleTimer
        interval: 650
        repeat: false
        onTriggered: stageRoot.showClickRipple = false
    }

    Timer {
        id: postCopyPullTimer
        interval: 220
        repeat: false
        onTriggered: stageRoot.remote.pullRemoteClipboard(true)
    }

    Timer {
        id: wheelCoalesceTimer
        interval: 150
        repeat: false
        onTriggered: {
            var dx = stageRoot.pendingWheelDx;
            var dy = stageRoot.pendingWheelDy;
            stageRoot.pendingWheelDx = 0;
            stageRoot.pendingWheelDy = 0;
            if (dx !== 0 || dy !== 0) {
                stageRoot.remote.sendWindowScroll(stageRoot.pendingWheelX, stageRoot.pendingWheelY, dx, dy);
                stageRoot.remote.triggerPostActionBurst();
            }
        }
    }

    function sendDirectDesktopText() {
        var txt = desktopInputField.text;
        if (!txt || !txt.trim()) return;
        stageRoot.remote.sendDesktopText(txt, stageRoot.remote.autoSubmitOnSend);
        desktopInputField.text = "";
    }

    function forwardQtKeyEvent(ev) {
        if (!stageRoot.remote.remoteDesktopConnected || !stageImg.visible) return false;
        var mods = ev.modifiers;
        var hasCtrlOrCmd = (mods & Qt.ControlModifier) || (mods & Qt.MetaModifier);
        var hasAlt = (mods & Qt.AltModifier) !== 0;

        if (hasCtrlOrCmd) {
            if (ev.key === Qt.Key_C) {
                stageRoot.remote.sendWindowKey("copy");
                if (stageRoot.remote.autoClipboardSync) postCopyPullTimer.restart();
                return true;
            }
            if (ev.key === Qt.Key_V) {
                if (stageRoot.remote.autoClipboardSync) {
                    stageRoot.remote.pushLocalClipboard(true, function(_ok) {
                        stageRoot.remote.sendWindowKey("paste");
                    });
                } else {
                    stageRoot.remote.sendWindowKey("paste");
                }
                return true;
            }
            if (ev.key === Qt.Key_X) {
                stageRoot.remote.sendWindowKey("cut");
                if (stageRoot.remote.autoClipboardSync) postCopyPullTimer.restart();
                return true;
            }
            if (ev.key === Qt.Key_A) { stageRoot.remote.sendWindowKey("select_all"); return true; }
            if (ev.key === Qt.Key_Z) { stageRoot.remote.sendWindowKey((mods & Qt.ShiftModifier) ? "redo" : "undo"); return true; }
            if (ev.key === Qt.Key_S) { stageRoot.remote.sendWindowKey("save"); return true; }
            if (ev.key === Qt.Key_W) { stageRoot.remote.sendWindowKey("close_window"); return true; }
            if (ev.key === Qt.Key_Tab) { stageRoot.remote.sendWindowKey("switch_app"); return true; }
            if (ev.key === Qt.Key_Space) { stageRoot.remote.sendWindowKey("spotlight"); return true; }
        }
        if (hasAlt && ev.key === Qt.Key_Tab) {
            stageRoot.remote.sendWindowKey("alt+tab");
            return true;
        }
        switch (ev.key) {
        case Qt.Key_Return:
        case Qt.Key_Enter:
            stageRoot.remote.sendWindowKey("enter");
            return true;
        case Qt.Key_Escape:
            stageRoot.remote.sendWindowKey("escape");
            return true;
        case Qt.Key_Tab:
            stageRoot.remote.sendWindowKey("tab");
            return true;
        case Qt.Key_Backspace:
            stageRoot.remote.sendWindowKey("backspace");
            return true;
        case Qt.Key_Delete:
            stageRoot.remote.sendWindowKey("delete");
            return true;
        case Qt.Key_Space:
            stageRoot.remote.sendWindowKey("space");
            return true;
        case Qt.Key_Up:
            stageRoot.remote.sendWindowKey("up");
            return true;
        case Qt.Key_Down:
            stageRoot.remote.sendWindowKey("down");
            return true;
        case Qt.Key_Left:
            stageRoot.remote.sendWindowKey("left");
            return true;
        case Qt.Key_Right:
            stageRoot.remote.sendWindowKey("right");
            return true;
        case Qt.Key_Home:
            stageRoot.remote.sendWindowKey("home");
            return true;
        case Qt.Key_End:
            stageRoot.remote.sendWindowKey("end");
            return true;
        case Qt.Key_PageUp:
            stageRoot.remote.sendWindowKey("pageup");
            return true;
        case Qt.Key_PageDown:
            stageRoot.remote.sendWindowKey("pagedown");
            return true;
        }
        if (!hasCtrlOrCmd && !hasAlt && ev.text && ev.text.length === 1 && ev.text.charCodeAt(0) >= 32) {
            stageRoot.remote.sendDesktopText(ev.text, false);
            return true;
        }
        return false;
    }

    // Edge-to-Edge ToDesk Full-Desktop Stage
    FocusScope {
        id: canvasFocus
        anchors.fill: parent
        focus: true
        clip: true

        Keys.onPressed: function(ev) {
            if (desktopInputField.activeFocus) return;
            if (stageRoot.forwardQtKeyEvent(ev)) {
                ev.accepted = true;
            }
        }

        // Background Canvas (dark control-room style while streaming, theme bg on hub)
        Rectangle {
            anchors.fill: parent
            color: (stageRoot.remote.remoteDesktopConnected || stageImg.visible)
                ? "#070b12"
                : stageRoot.remote.cBg
        }

        // =========================================================================
        // State A: ToDesk-Style Device Connection Hub (before starting control)
        // =========================================================================
        Item {
            anchors.fill: parent
            visible: !stageRoot.remote.remoteDesktopConnected && !stageImg.visible

            ColumnLayout {
                anchors.centerIn: parent
                width: Math.min(parent.width - 48, 560)
                spacing: 16

                Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: hubCardCol.implicitHeight + 36
                    radius: 14
                    color: stageRoot.remote.cPanel
                    border.width: 1
                    border.color: stageRoot.remote.cBorderStrong

                    ColumnLayout {
                        id: hubCardCol
                        anchors.fill: parent
                        anchors.margins: 18
                        spacing: 14

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 12

                            Rectangle {
                                width: 44; height: 44; radius: 11
                                color: stageRoot.remote.cAccentSoft
                                border.width: 1
                                border.color: stageRoot.remote.cAccentBorder
                                Label {
                                    anchors.centerIn: parent
                                    text: "🖥"
                                    font.pixelSize: 20
                                }
                            }

                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 3
                                RowLayout {
                                    spacing: 8
                                    Label {
                                        text: stageRoot.remote.selectedDeviceLabel()
                                        color: stageRoot.remote.cText
                                        font.pixelSize: 17
                                        font.bold: true
                                        elide: Text.ElideRight
                                    }
                                    RemoteBadge {
                                        remote: stageRoot.remote
                                        visible: stageRoot.remote.remoteHostOs.length > 0
                                        text: stageRoot.remote.remoteHostOs
                                        tone: "cyan"
                                    }
                                    RemoteBadge {
                                        remote: stageRoot.remote
                                        text: (stageRoot.remote.targetOnline || stageRoot.remote.isSelectedDeviceLocal()) ? qsTr("在线就绪") : qsTr("离线")
                                        tone: (stageRoot.remote.targetOnline || stageRoot.remote.isSelectedDeviceLocal()) ? "success" : "warning"
                                    }
                                }
                                Label {
                                    Layout.fillWidth: true
                                    wrapMode: Text.WordWrap
                                    color: stageRoot.remote.cMuted
                                    font.pixelSize: 12
                                    text: qsTr("支持「实时画面（正常远程）」、「定时刷新（省流量）」与「手动刷新」三种模式；支持鼠标拖拽、多屏切换与剪贴板协同。")
                                }
                            }
                        }

                        Rectangle { Layout.fillWidth: true; height: 1; color: stageRoot.remote.cBorder }

                        // 3-Mode Screen Selector (Realtime / Interval / Manual)
                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 8

                            Label {
                                text: qsTr("画面模式")
                                color: stageRoot.remote.cTextSec
                                font.pixelSize: 12
                                font.bold: true
                            }

                            Flow {
                                Layout.fillWidth: true
                                spacing: 6
                                RemoteButton {
                                    remote: stageRoot.remote
                                    text: qsTr("⚡ 实时画面（正常远程）")
                                    compact: true
                                    activeState: stageRoot.remote.screenRefreshMode === "realtime"
                                    onClicked: stageRoot.remote.setScreenRefreshMode("realtime")
                                }
                                RemoteButton {
                                    remote: stageRoot.remote
                                    text: qsTr("⏱ 定时刷新（省流量）")
                                    compact: true
                                    activeState: stageRoot.remote.screenRefreshMode === "interval"
                                    onClicked: stageRoot.remote.setScreenRefreshMode("interval")
                                }
                                RemoteButton {
                                    remote: stageRoot.remote
                                    text: qsTr("✋ 手动刷新")
                                    compact: true
                                    activeState: stageRoot.remote.screenRefreshMode === "manual"
                                    onClicked: stageRoot.remote.setScreenRefreshMode("manual")
                                }
                            }
                        }

                        // Contextual FPS / Interval Presets + Quality Selector
                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 8

                            Label {
                                visible: stageRoot.remote.screenRefreshMode !== "manual"
                                text: stageRoot.remote.screenRefreshMode === "realtime" ? qsTr("目标帧率") : qsTr("刷新周期")
                                color: stageRoot.remote.cTextSec
                                font.pixelSize: 12
                                font.bold: true
                            }

                            Flow {
                                visible: stageRoot.remote.screenRefreshMode === "realtime"
                                Layout.fillWidth: true
                                spacing: 6
                                Repeater {
                                    model: [8, 12, 20]
                                    delegate: RemoteButton {
                                        required property int modelData
                                        remote: stageRoot.remote
                                        text: modelData + " FPS"
                                        compact: true
                                        activeState: stageRoot.remote.streamTargetFps === modelData
                                        onClicked: stageRoot.remote.streamTargetFps = modelData
                                    }
                                }
                            }

                            Flow {
                                visible: stageRoot.remote.screenRefreshMode === "interval"
                                Layout.fillWidth: true
                                spacing: 6
                                Repeater {
                                    model: [1000, 2000, 3000, 5000, 10000]
                                    delegate: RemoteButton {
                                        required property int modelData
                                        remote: stageRoot.remote
                                        text: Math.round(modelData / 1000) + "s"
                                        compact: true
                                        activeState: stageRoot.remote.followRefreshEnabled && stageRoot.remote.fixedRefreshIntervalMs === modelData
                                        onClicked: {
                                            stageRoot.remote.followRefreshEnabled = true;
                                            stageRoot.remote.fixedRefreshIntervalMs = modelData;
                                        }
                                    }
                                }
                            }

                            Item { visible: stageRoot.remote.screenRefreshMode === "manual"; Layout.fillWidth: true }

                            RemoteButton {
                                remote: stageRoot.remote
                                text: stageRoot.remote.snapshotQualityLabel()
                                compact: true
                                onClicked: stageRoot.remote.cycleSnapshotQuality()
                            }
                        }

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 10

                            RemoteButton {
                                remote: stageRoot.remote
                                Layout.fillWidth: true
                                text: stageRoot.remote.snapshotLoading ? qsTr("正在连接远程桌面…") : qsTr("🖥 开始远程控制")
                                variant: "primary"
                                enabled: !stageRoot.remote.snapshotLoading && (stageRoot.remote.targetOnline || stageRoot.remote.isSelectedDeviceLocal())
                                onClicked: stageRoot.remote.connectRemoteDesktop(stageRoot.remote.selectedDeviceId)
                            }

                            RemoteButton {
                                remote: stageRoot.remote
                                text: qsTr("💻 远程终端")
                                onClicked: stageRoot.remote.switchViewMode("terminal")
                            }

                            RemoteButton {
                                remote: stageRoot.remote
                                text: qsTr("📱 手机控屏")
                                onClicked: stageRoot.remote.mobileModalOpen = true
                            }
                        }
                    }
                }
            }
        }

        // =========================================================================
        // State B: Active Edge-to-Edge ToDesk Full-Desktop Canvas
        // =========================================================================
        Flickable {
            id: canvasFlick
            anchors.fill: parent
            visible: stageRoot.remote.remoteDesktopConnected || stageImg.visible
            clip: true
            interactive: !stageRoot.fitToWindow && stageImg.visible
            boundsBehavior: Flickable.StopAtBounds
            contentWidth: stageRoot.fitToWindow
                ? canvasFocus.width
                : Math.max(canvasFocus.width, stageImg.sourceSize.width > 0 ? stageImg.sourceSize.width : canvasFocus.width)
            contentHeight: stageRoot.fitToWindow
                ? canvasFocus.height
                : Math.max(canvasFocus.height, stageImg.sourceSize.height > 0 ? stageImg.sourceSize.height : canvasFocus.height)

            Item {
                id: canvasSurface
                width: canvasFlick.contentWidth
                height: canvasFlick.contentHeight

                Image {
                    id: stageImg
                    anchors.centerIn: parent
                    width: stageRoot.fitToWindow ? canvasSurface.width : (sourceSize.width > 0 ? sourceSize.width : canvasSurface.width)
                    height: stageRoot.fitToWindow ? canvasSurface.height : (sourceSize.height > 0 ? sourceSize.height : canvasSurface.height)
                    visible: stageRoot.remote.lastSnapshotDataUrl.length > 0
                    source: stageRoot.remote.lastSnapshotDataUrl
                    fillMode: Image.PreserveAspectFit
                    smooth: true
                    cache: false
                }

                // Loading overlay while fetching the first frame after connecting
                ColumnLayout {
                    anchors.centerIn: parent
                    visible: stageRoot.remote.remoteDesktopConnected && !stageImg.visible
                    spacing: 10
                    Label {
                        Layout.alignment: Qt.AlignHCenter
                        text: stageRoot.remote.snapshotLoading ? qsTr("正在抓取远程电脑全屏桌面…") : qsTr("等待首次桌面画面")
                        color: "#f8fafc"
                        font.pixelSize: 15
                        font.bold: true
                    }
                    Label {
                        Layout.alignment: Qt.AlignHCenter
                        text: qsTr("如果连接远程 macOS 主机，请确认目标电脑已允许「屏幕录制」与「辅助功能」权限。")
                        color: "#94a3b8"
                        font.pixelSize: 12
                    }
                    RemoteButton {
                        Layout.alignment: Qt.AlignHCenter
                        remote: stageRoot.remote
                        text: stageRoot.remote.snapshotLoading ? qsTr("抓取中…") : qsTr("立即重抓画面")
                        variant: "primary"
                        enabled: !stageRoot.remote.snapshotLoading
                        onClicked: stageRoot.remote.captureRemoteSnapshot(true)
                    }
                }

                // Click Ripple Indicator
                Rectangle {
                    visible: stageImg.visible && stageRoot.showClickRipple && stageImg.paintedWidth > 0
                    width: 26; height: 26; radius: 13
                    color: "transparent"
                    border.width: 2; border.color: "#f59e0b"
                    x: visible ? (stageImg.x + (stageImg.width - stageImg.paintedWidth) / 2 + stageRoot.lastClickNormX * stageImg.paintedWidth - width / 2) : 0
                    y: visible ? (stageImg.y + (stageImg.height - stageImg.paintedHeight) / 2 + stageRoot.lastClickNormY * stageImg.paintedHeight - height / 2) : 0
                }

                MouseArea {
                    anchors.fill: stageImg
                    visible: stageImg.visible
                    acceptedButtons: Qt.LeftButton | Qt.RightButton | Qt.MiddleButton
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onPressed: function(mouse) {
                        canvasFocus.forceActiveFocus();
                        var mapped = RemoteHelpers.mapCanvasToNorm(
                            mouse.x, mouse.y, stageImg.width, stageImg.height,
                            stageImg.paintedWidth, stageImg.paintedHeight);
                        if (!mapped.inside) return;
                        stageRoot.pressCanvasX = mouse.x;
                        stageRoot.pressCanvasY = mouse.y;
                        stageRoot.activeMouseButton = (mouse.button === Qt.RightButton)
                            ? "right"
                            : (mouse.button === Qt.MiddleButton ? "middle" : "left");
                        stageRoot.lastMouseMoveMs = Date.now();
                        if (stageRoot.remote.screenRefreshMode === "realtime" || stageRoot.remote.streamConnected) {
                            stageRoot.sentMouseDown = true;
                            stageRoot.remote.sendMouseOp("mouse_down", mapped.x, mapped.y, stageRoot.activeMouseButton, false);
                        } else {
                            stageRoot.sentMouseDown = false;
                        }
                    }
                    onPositionChanged: function(mouse) {
                        var mapped = RemoteHelpers.mapCanvasToNorm(
                            mouse.x, mouse.y, stageImg.width, stageImg.height,
                            stageImg.paintedWidth, stageImg.paintedHeight);
                        if (!mapped.inside) return;
                        var now = Date.now();
                        if (pressed) {
                            var dist = Math.abs(mouse.x - stageRoot.pressCanvasX) + Math.abs(mouse.y - stageRoot.pressCanvasY);
                            if (!stageRoot.sentMouseDown && dist > 5) {
                                stageRoot.sentMouseDown = true;
                                var startMapped = RemoteHelpers.mapCanvasToNorm(
                                    stageRoot.pressCanvasX, stageRoot.pressCanvasY, stageImg.width, stageImg.height,
                                    stageImg.paintedWidth, stageImg.paintedHeight);
                                if (startMapped.inside) {
                                    stageRoot.remote.sendMouseOp("mouse_down", startMapped.x, startMapped.y, stageRoot.activeMouseButton, false);
                                }
                            }
                            if (stageRoot.sentMouseDown && (now - stageRoot.lastMouseMoveMs >= 40)) {
                                stageRoot.lastMouseMoveMs = now;
                                stageRoot.remote.sendMouseOp("mouse_move", mapped.x, mapped.y, stageRoot.activeMouseButton, true);
                            }
                        } else if (stageRoot.remote.screenRefreshMode === "realtime" && canvasFocus.activeFocus && (now - stageRoot.lastMouseMoveMs >= 80)) {
                            stageRoot.lastMouseMoveMs = now;
                            stageRoot.remote.sendMouseOp("mouse_move", mapped.x, mapped.y, "left", false);
                        }
                    }
                    onReleased: function(mouse) {
                        var mapped = RemoteHelpers.mapCanvasToNorm(
                            mouse.x, mouse.y, stageImg.width, stageImg.height,
                            stageImg.paintedWidth, stageImg.paintedHeight);
                        if (!mapped.inside) {
                            stageRoot.sentMouseDown = false;
                            return;
                        }
                        stageRoot.lastClickNormX = mapped.x;
                        stageRoot.lastClickNormY = mapped.y;
                        stageRoot.showClickRipple = true;
                        rippleTimer.restart();
                        if (stageRoot.sentMouseDown) {
                            stageRoot.remote.sendMouseOp("mouse_up", mapped.x, mapped.y, stageRoot.activeMouseButton, false);
                        } else {
                            stageRoot.remote.sendWindowClick(mapped.x, mapped.y, stageRoot.activeMouseButton);
                        }
                        stageRoot.sentMouseDown = false;
                    }
                    onDoubleClicked: function(mouse) {
                        if (mouse.button !== Qt.LeftButton) return;
                        canvasFocus.forceActiveFocus();
                        var mapped = RemoteHelpers.mapCanvasToNorm(
                            mouse.x, mouse.y, stageImg.width, stageImg.height,
                            stageImg.paintedWidth, stageImg.paintedHeight);
                        if (mapped.inside) stageRoot.remote.sendWindowClick(mapped.x, mapped.y, "double");
                    }
                }

                WheelHandler {
                    enabled: stageImg.visible
                    target: stageImg
                    onWheel: function(ev) {
                        var mapped = RemoteHelpers.mapCanvasToNorm(
                            point.position.x, point.position.y, stageImg.width, stageImg.height,
                            stageImg.paintedWidth, stageImg.paintedHeight);
                        if (!mapped.inside) return;
                        stageRoot.pendingWheelX = mapped.x;
                        stageRoot.pendingWheelY = mapped.y;
                        stageRoot.pendingWheelDx += Math.round(ev.angleDelta.x);
                        stageRoot.pendingWheelDy += Math.round(ev.angleDelta.y);
                        wheelCoalesceTimer.restart();
                    }
                }
            }
        }

        // =========================================================================
        // ToDesk-Style Collapsible Top-Center Floating Pill Toolbar
        // =========================================================================
        Column {
            id: floatingToolbarWrap
            anchors.horizontalCenter: parent.horizontalCenter
            y: stageRoot.toolbarExpanded ? 10 : -(toolbarCard.height - 2)
            z: 30
            spacing: 0
            visible: stageRoot.remote.remoteDesktopConnected || stageImg.visible

            Behavior on y {
                NumberAnimation { duration: 160; easing.type: Easing.OutCubic }
            }

            Rectangle {
                id: toolbarCard
                width: Math.min(canvasFocus.width - 24, toolbarRow.implicitWidth + 24)
                height: 40
                radius: 12
                color: Qt.rgba(0.067, 0.090, 0.145, 0.92)
                border.width: 1
                border.color: Qt.rgba(0.28, 0.36, 0.52, 0.78)

                RowLayout {
                    id: toolbarRow
                    anchors.fill: parent
                    anchors.leftMargin: 10
                    anchors.rightMargin: 10
                    spacing: 6

                    RemoteButton {
                        remote: stageRoot.remote
                        text: stageRoot.remote.sidebarCollapsed ? "☰" : "◧"
                        compact: true
                        variant: "ghost"
                        onClicked: stageRoot.remote.sidebarCollapsed = !stageRoot.remote.sidebarCollapsed
                    }

                    Rectangle {
                        width: 8; height: 8; radius: 4
                        color: stageRoot.remote.screenStreaming ? "#22c55e" : (stageRoot.remote.screenRefreshMode === "interval" ? "#38bdf8" : "#94a3b8")
                    }

                    Label {
                        text: stageRoot.remote.selectedDeviceLabel()
                            + (stageRoot.remote.remoteHostOs.length > 0 ? (" · " + stageRoot.remote.remoteHostOs) : "")
                        color: "#f1f5f9"
                        font.pixelSize: 12
                        font.weight: Font.Medium
                        elide: Text.ElideMiddle
                        Layout.maximumWidth: 150
                    }

                    Rectangle { width: 1; height: 18; color: Qt.rgba(0.35, 0.43, 0.58, 0.45) }

                    RemoteButton {
                        remote: stageRoot.remote
                        text: qsTr("⚡ 实时")
                        variant: stageRoot.remote.screenRefreshMode === "realtime" ? "success" : "default"
                        compact: true
                        activeState: stageRoot.remote.screenRefreshMode === "realtime"
                        onClicked: stageRoot.remote.setScreenRefreshMode("realtime")
                    }

                    RemoteButton {
                        remote: stageRoot.remote
                        text: qsTr("⏱ 定时")
                        variant: stageRoot.remote.screenRefreshMode === "interval" ? "primary" : "default"
                        compact: true
                        activeState: stageRoot.remote.screenRefreshMode === "interval"
                        onClicked: stageRoot.remote.setScreenRefreshMode("interval")
                    }

                    RemoteButton {
                        remote: stageRoot.remote
                        text: qsTr("✋ 手动")
                        compact: true
                        activeState: stageRoot.remote.screenRefreshMode === "manual"
                        onClicked: stageRoot.remote.setScreenRefreshMode("manual")
                    }

                    RemoteButton {
                        visible: stageRoot.remote.screenRefreshMode === "realtime" || stageRoot.remote.screenRefreshMode === "interval"
                        remote: stageRoot.remote
                        text: stageRoot.remote.screenRefreshMode === "realtime"
                            ? (stageRoot.remote.streamTargetFps + "fps")
                            : stageRoot.remote.fixedRefreshIntervalLabel()
                        compact: true
                        onClicked: {
                            if (stageRoot.remote.screenRefreshMode === "realtime") {
                                stageRoot.remote.cycleStreamFps();
                            } else {
                                stageRoot.remote.cycleFixedRefreshInterval();
                            }
                        }
                    }

                    RemoteButton {
                        remote: stageRoot.remote
                        text: stageRoot.remote.snapshotLoading ? qsTr("抓取中…") : qsTr("📷 刷新")
                        variant: "primary"
                        compact: true
                        enabled: !stageRoot.remote.snapshotLoading
                        onClicked: stageRoot.remote.captureRemoteSnapshot(true)
                    }

                    RemoteButton {
                        visible: stageRoot.remote.displaysList && stageRoot.remote.displaysList.length > 1
                        remote: stageRoot.remote
                        text: "🖥 " + stageRoot.remote.currentDisplayLabel()
                        compact: true
                        onClicked: stageRoot.remote.cycleDisplay()
                    }

                    RemoteButton {
                        remote: stageRoot.remote
                        text: stageRoot.fitToWindow ? qsTr("适应窗口") : "1:1"
                        compact: true
                        activeState: !stageRoot.fitToWindow
                        onClicked: stageRoot.fitToWindow = !stageRoot.fitToWindow
                    }

                    RemoteButton {
                        remote: stageRoot.remote
                        text: stageRoot.remote.snapshotQualityLabel()
                        compact: true
                        onClicked: stageRoot.remote.cycleSnapshotQuality()
                    }

                    RemoteButton {
                        remote: stageRoot.remote
                        text: qsTr("⌨ 键鼠")
                        compact: true
                        activeState: stageRoot.inputDockOpen
                        onClicked: stageRoot.inputDockOpen = !stageRoot.inputDockOpen
                    }

                    RemoteButton {
                        remote: stageRoot.remote
                        text: qsTr("💻 终端")
                        compact: true
                        onClicked: stageRoot.remote.switchViewMode("terminal")
                    }

                    RemoteButton {
                        remote: stageRoot.remote
                        text: qsTr("断开")
                        variant: "danger"
                        compact: true
                        onClicked: stageRoot.remote.disconnectRemoteDesktop()
                    }
                }
            }

            // Centered ToDesk Pull-Tab Handle
            Rectangle {
                anchors.horizontalCenter: parent.horizontalCenter
                width: 72
                height: 16
                radius: 8
                color: Qt.rgba(0.067, 0.090, 0.145, 0.88)
                border.width: 1
                border.color: Qt.rgba(0.28, 0.36, 0.52, 0.68)

                Label {
                    anchors.centerIn: parent
                    text: stageRoot.toolbarExpanded
                        ? "▲"
                        : ("▼ " + (stageRoot.remote.screenRefreshMode === "realtime"
                            ? (stageRoot.remote.streamTargetFps + "fps")
                            : stageRoot.remote.fixedRefreshIntervalLabel()))
                    color: "#cbd5e1"
                    font.pixelSize: 9
                    font.bold: true
                }

                MouseArea {
                    anchors.fill: parent
                    cursorShape: Qt.PointingHandCursor
                    onClicked: stageRoot.toolbarExpanded = !stageRoot.toolbarExpanded
                }
            }
        }

        // Floating Status & Dialog Banners (Top-Left, visible only when active)
        ColumnLayout {
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.topMargin: (stageRoot.remote.remoteDesktopConnected || stageImg.visible)
                ? (stageRoot.toolbarExpanded ? 70 : 28)
                : 12
            anchors.leftMargin: 12
            anchors.rightMargin: 12
            z: 25
            spacing: 6

            Rectangle {
                visible: stageRoot.remote.statusBanner.length > 0
                Layout.fillWidth: true
                implicitHeight: bannerRow.implicitHeight + 12
                radius: 8
                color: stageRoot.remote.statusError ? Qt.rgba(0.35, 0.08, 0.12, 0.92) : Qt.rgba(0.08, 0.14, 0.24, 0.92)
                border.width: 1
                border.color: stageRoot.remote.statusError ? stageRoot.remote.cDanger : Qt.rgba(0.28, 0.36, 0.52, 0.8)

                RowLayout {
                    id: bannerRow
                    anchors.fill: parent
                    anchors.margins: 6
                    spacing: 8
                    Label {
                        text: stageRoot.remote.statusBanner
                        color: "#f8fafc"
                        font.pixelSize: 12
                        wrapMode: Text.WordWrap
                        Layout.fillWidth: true
                    }
                    RemoteButton {
                        remote: stageRoot.remote
                        visible: stageRoot.remote.statusPermissionPane.length > 0
                        text: qsTr("打开授权设置")
                        variant: "primary"
                        compact: true
                        onClicked: stageRoot.remote.openTargetPermissionSettings()
                    }
                    RemoteButton {
                        remote: stageRoot.remote
                        text: "✕"
                        compact: true
                        onClicked: {
                            stageRoot.remote.statusBanner = "";
                            stageRoot.remote.statusPermissionPane = "";
                            stageRoot.remote.statusError = false;
                        }
                    }
                }
            }

            RemoteDialogBanner { remote: stageRoot.remote }
        }

        // Bottom-Left Floating Telemetry Pill
        Rectangle {
            visible: stageRoot.remote.remoteDesktopConnected || stageImg.visible
            anchors.left: parent.left
            anchors.bottom: stageRoot.inputDockOpen ? floatingInputDock.top : parent.bottom
            anchors.margins: 10
            z: 20
            height: 28
            width: Math.min(canvasFocus.width - 170, telemetryRow.implicitWidth + 18)
            radius: 8
            color: Qt.rgba(0.067, 0.090, 0.145, 0.82)
            border.width: 1
            border.color: Qt.rgba(0.28, 0.36, 0.52, 0.55)

            RowLayout {
                id: telemetryRow
                anchors.fill: parent
                anchors.leftMargin: 9
                anchors.rightMargin: 9
                spacing: 6

                RemoteBadge {
                    remote: stageRoot.remote
                    text: stageRoot.remote.screenRefreshMode === "realtime"
                        ? qsTr("⚡ 实时流")
                        : (stageRoot.remote.screenRefreshMode === "interval"
                            ? (qsTr("⏱ 定时 ") + stageRoot.remote.fixedRefreshIntervalLabel())
                            : qsTr("✋ 手动模式"))
                    tone: stageRoot.remote.screenRefreshMode === "realtime" ? "success" : "cyan"
                }
                RemoteBadge {
                    remote: stageRoot.remote
                    visible: stageRoot.remote.lastFrameUnchanged
                    text: qsTr("画面未变化 (0 KB)")
                    tone: "cyan"
                }
                Label {
                    text: stageRoot.remote.lastSnapshotMeta.length > 0
                        ? stageRoot.remote.lastSnapshotMeta
                        : (stageRoot.remote.screenRefreshMode === "realtime"
                            ? qsTr("实时流就绪")
                            : (stageRoot.remote.screenRefreshMode === "interval" ? qsTr("固定刷新待命中") : qsTr("按「刷新」抓取最新画面")))
                    color: "#cbd5e1"
                    font.family: stageRoot.remote.monoFont
                    font.pixelSize: 10
                    elide: Text.ElideRight
                    Layout.fillWidth: true
                }
            }
        }

        // Bottom-Right Quick Trigger for ToDesk Shortcut & Text Bar
        RemoteButton {
            visible: (stageRoot.remote.remoteDesktopConnected || stageImg.visible) && !stageRoot.inputDockOpen
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            anchors.margins: 10
            z: 22
            remote: stageRoot.remote
            text: qsTr("⌨ 快捷键与输入")
            compact: true
            onClicked: stageRoot.inputDockOpen = true
        }

        // Collapsible Bottom ToDesk Keyboard Shortcut & Direct Text Input Dock
        Rectangle {
            id: floatingInputDock
            visible: (stageRoot.remote.remoteDesktopConnected || stageImg.visible) && stageRoot.inputDockOpen
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            anchors.margins: 10
            z: 30
            implicitHeight: dockCol.implicitHeight + 16
            radius: 12
            color: Qt.rgba(0.067, 0.090, 0.145, 0.94)
            border.color: Qt.rgba(0.28, 0.36, 0.52, 0.85)
            border.width: 1

            ColumnLayout {
                id: dockCol
                anchors.fill: parent
                anchors.margins: 8
                spacing: 8

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 6

                    Flow {
                        Layout.fillWidth: true
                        spacing: 6
                        RemoteButton { remote: stageRoot.remote; text: "Win/Cmd"; compact: true; onClicked: stageRoot.remote.sendWindowKey("win") }
                        RemoteButton { remote: stageRoot.remote; text: "Alt+Tab"; compact: true; onClicked: stageRoot.remote.sendWindowKey("alt+tab") }
                        RemoteButton { remote: stageRoot.remote; text: qsTr("复制"); compact: true; onClicked: stageRoot.remote.sendWindowKey("copy") }
                        RemoteButton { remote: stageRoot.remote; text: qsTr("粘贴"); compact: true; onClicked: stageRoot.remote.sendWindowKey("paste") }
                        RemoteButton { remote: stageRoot.remote; text: qsTr("全选"); compact: true; onClicked: stageRoot.remote.sendWindowKey("select_all") }
                        RemoteButton { remote: stageRoot.remote; text: qsTr("撤销"); compact: true; onClicked: stageRoot.remote.sendWindowKey("undo") }
                        RemoteButton { remote: stageRoot.remote; text: "Enter"; compact: true; variant: "primary"; onClicked: stageRoot.remote.sendWindowKey("enter") }
                        RemoteButton { remote: stageRoot.remote; text: "Esc"; compact: true; onClicked: stageRoot.remote.sendWindowKey("escape") }
                        RemoteButton { remote: stageRoot.remote; text: "Tab"; compact: true; onClicked: stageRoot.remote.sendWindowKey("tab") }
                        RemoteButton { remote: stageRoot.remote; text: "Backspace"; compact: true; onClicked: stageRoot.remote.sendWindowKey("backspace") }
                        RemoteButton { remote: stageRoot.remote; text: qsTr("显示桌面"); compact: true; onClicked: stageRoot.remote.sendWindowKey("show_desktop") }
                        RemoteButton { remote: stageRoot.remote; text: qsTr("任务管理器"); compact: true; onClicked: stageRoot.remote.sendWindowKey("task_manager") }
                        RemoteButton { remote: stageRoot.remote; text: qsTr("📤 发送剪贴板"); compact: true; onClicked: stageRoot.remote.pushLocalClipboard(false) }
                        RemoteButton { remote: stageRoot.remote; text: qsTr("📥 读取剪贴板"); compact: true; onClicked: stageRoot.remote.pullRemoteClipboard(false) }
                        RemoteButton { remote: stageRoot.remote; text: qsTr("锁屏"); compact: true; variant: "danger"; onClicked: stageRoot.remote.sendWindowKey("lock_screen") }
                        CheckBox {
                            checked: stageRoot.remote.autoClipboardSync
                            text: qsTr("自动同步剪贴板")
                            font.pixelSize: 11
                            palette.text: "#cbd5e1"
                            onToggled: stageRoot.remote.autoClipboardSync = checked
                        }
                    }

                    RemoteButton {
                        remote: stageRoot.remote
                        text: "✕"
                        compact: true
                        onClicked: {
                            stageRoot.inputDockOpen = false;
                            canvasFocus.forceActiveFocus();
                        }
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8

                    TextField {
                        id: desktopInputField
                        Layout.fillWidth: true
                        Layout.preferredHeight: 36
                        placeholderText: qsTr("输入文字并发送到远程电脑当前光标位置（Enter 发送，适合中文与长文本）")
                        placeholderTextColor: "#94a3b8"
                        color: "#f8fafc"
                        font.pixelSize: 13
                        selectByMouse: true
                        background: Rectangle {
                            radius: 8
                            color: "#0f172a"
                            border.color: desktopInputField.activeFocus ? stageRoot.remote.cAccent : Qt.rgba(0.28, 0.36, 0.52, 0.8)
                        }
                        Keys.onReturnPressed: stageRoot.sendDirectDesktopText()
                        Keys.onEnterPressed: stageRoot.sendDirectDesktopText()
                    }

                    CheckBox {
                        checked: stageRoot.remote.autoSubmitOnSend
                        text: qsTr("自动回车")
                        font.pixelSize: 11
                        palette.text: "#cbd5e1"
                        onToggled: stageRoot.remote.autoSubmitOnSend = checked
                    }

                    RemoteButton {
                        remote: stageRoot.remote
                        text: stageRoot.remote.sending ? qsTr("发送中…") : qsTr("发送文本")
                        variant: "primary"
                        enabled: !stageRoot.remote.sending && desktopInputField.text.trim().length > 0
                        onClicked: stageRoot.sendDirectDesktopText()
                    }
                }
            }
        }
    }
}
