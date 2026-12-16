import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "EmulatorHelpers.js" as Helpers

/// Collapsible right inspector drawer:
/// Tab 0: 应用管理 (Packages)
/// Tab 1: 设备模拟 (GPS / Battery / Shake / Snapshots)
/// Tab 2: 操作录制 (Script Recorder & Loop Replayer)
/// Tab 3: 实时日志 (Logcat / hilog / iOS Simulator Log)
/// Tab 4: 共享与文件 (Shared folder, remote file browser, quick shell)
Rectangle {
    id: drawer
    property var theme: ({})
    property string activePlatform: "android"
    property bool hasRunningDevice: false
    property int activeTab: 0
    property var packages: []
    property var snapshots: []
    property var scripts: []
    property bool recording: false
    property string replayingScriptId: ""
    property var logLines: []
    property var deviceFiles: []
    property string remoteDir: "/sdcard/Download"
    property string shellOutput: ""

    signal closeRequested()
    signal refreshPackagesRequested()
    signal installPackageBrowseRequested()
    signal launchPackageRequested(string packageId)
    signal uninstallPackageRequested(string packageId)
    signal setGpsRequested(real lat, real lon)
    signal setBatteryRequested(int level, bool charging)
    signal shakeRequested()
    signal saveSnapshotRequested(string name)
    signal loadSnapshotRequested(string name)
    signal refreshSnapshotsRequested()
    signal startRecordingRequested(string name)
    signal stopRecordingRequested()
    signal playScriptRequested(string scriptId, int loops, real speed, int intervalMs)
    signal stopReplayRequested()
    signal deleteScriptRequested(string scriptId)
    signal refreshLogsRequested(string filter)
    signal refreshFilesRequested(string dir)
    signal openSharedFolderRequested(string kind)
    signal pullFileRequested(string remotePath)
    signal runShellRequested(string command)

    property string gpsLatText: "39.9042"
    property string gpsLonText: "116.4074"
    property int batteryLevel: 85
    property bool batteryCharging: true
    property string snapNameText: "snap_1"
    property string scriptNameText: ""
    property int replayLoops: 1
    property real replaySpeed: 1.0
    property int replayIntervalSec: 0
    property string logFilterText: ""
    property string shellCmdText: ""

    width: 318
    color: theme.sidebar || "#090E1C"
    border.color: theme.border || "#202C4D"
    border.width: 1

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 10
        spacing: 8

        // Drawer Header
        RowLayout {
            Layout.fillWidth: true
            Text {
                Layout.fillWidth: true
                text: qsTr("高级工具面板")
                color: theme.text || "#F3F6FE"
                font.pixelSize: 13
                font.bold: true
            }
            Button {
                id: drawerCloseBtn
                implicitWidth: 24; implicitHeight: 24
                onClicked: drawer.closeRequested()
                background: Rectangle { radius: 5; color: drawerCloseBtn.hovered ? (theme.hover || "#1A2544") : "transparent" }
                contentItem: Text { text: "×"; color: theme.muted || "#8A99BC"; font.pixelSize: 15; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
            }
        }

        // 5-Tab Bar
        RowLayout {
            Layout.fillWidth: true
            spacing: 3
            Repeater {
                model: [qsTr("应用"), qsTr("模拟"), qsTr("录制"), qsTr("日志"), qsTr("文件")]
                delegate: Rectangle {
                    required property string modelData
                    required property int index
                    readonly property bool sel: drawer.activeTab === index
                    Layout.fillWidth: true
                    height: 28
                    radius: 6
                    color: sel ? (theme.accent || "#169873") : (theme.cardAlt || "#131C35")
                    Text {
                        anchors.centerIn: parent
                        text: modelData
                        color: sel ? "#FFFFFF" : (theme.muted || "#8A99BC")
                        font.pixelSize: 11
                        font.bold: sel
                    }
                    MouseArea {
                        anchors.fill: parent
                        cursorShape: Qt.PointingHandCursor
                        onClicked: drawer.activeTab = index
                    }
                }
            }
        }

        // TAB 0: Packages
        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: drawer.activeTab === 0
            spacing: 8

            RowLayout {
                Layout.fillWidth: true
                spacing: 6
                Button {
                    Layout.fillWidth: true; implicitHeight: 30
                    enabled: drawer.hasRunningDevice
                    onClicked: drawer.installPackageBrowseRequested()
                    background: Rectangle { radius: 7; color: parent.enabled ? (theme.accent || "#169873") : (theme.cardAlt || "#131C35") }
                    contentItem: Text { text: qsTr("+ 安装应用包"); color: "#FFFFFF"; font.pixelSize: 11; font.bold: true; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                }
                Button {
                    implicitWidth: 64; implicitHeight: 30
                    enabled: drawer.hasRunningDevice
                    onClicked: drawer.refreshPackagesRequested()
                    background: Rectangle { radius: 7; color: theme.cardAlt || "#131C35"; border.color: theme.border || "#202C4D" }
                    contentItem: Text { text: qsTr("刷新"); color: theme.text || "#F3F6FE"; font.pixelSize: 11; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                }
            }

            ListView {
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                spacing: 5
                model: Helpers.toList(drawer.packages)
                delegate: Rectangle {
                    required property var modelData
                    width: ListView.view.width
                    height: 44
                    radius: 8
                    color: theme.card || "#0E1529"
                    border.color: theme.border || "#202C4D"
                    RowLayout {
                        anchors.fill: parent
                        anchors.margins: 6
                        spacing: 6
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 1
                            Text { text: String(modelData.label || ""); color: theme.text || "#F3F6FE"; font.pixelSize: 11; font.bold: true; elide: Text.ElideRight; Layout.fillWidth: true }
                            Text { text: String(modelData.packageId || ""); color: theme.muted || "#8A99BC"; font.pixelSize: 10; elide: Text.ElideRight; Layout.fillWidth: true }
                        }
                        Button {
                            implicitWidth: 42; implicitHeight: 24
                            onClicked: drawer.launchPackageRequested(String(modelData.packageId || ""))
                            background: Rectangle { radius: 5; color: theme.accentSoft || "#102E29" }
                            contentItem: Text { text: qsTr("打开"); color: theme.accent || "#3CD3A4"; font.pixelSize: 10; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                        }
                        Button {
                            implicitWidth: 42; implicitHeight: 24
                            onClicked: drawer.uninstallPackageRequested(String(modelData.packageId || ""))
                            background: Rectangle { radius: 5; color: theme.dangerSoft || "#281520" }
                            contentItem: Text { text: qsTr("卸载"); color: theme.danger || "#E86A7D"; font.pixelSize: 10; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                        }
                    }
                }
                Text {
                    anchors.centerIn: parent
                    visible: Helpers.toList(drawer.packages).length === 0
                    text: qsTr("点击「刷新」加载已安装应用\n也可直接将 APK / HAP 拖入屏幕安装")
                    horizontalAlignment: Text.AlignHCenter
                    color: theme.muted || "#8A99BC"
                    font.pixelSize: 11
                }
            }
        }

        // TAB 1: Device Sensors (GPS, Battery, Shake, Snapshots)
        ScrollView {
            id: sensorsScroll
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: drawer.activeTab === 1
            clip: true
            contentWidth: availableWidth
            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff

            ColumnLayout {
                width: sensorsScroll.availableWidth
                spacing: 10

                // Virtual GPS
                Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: gpsCol.implicitHeight + 16
                    radius: 9
                    color: theme.card || "#0E1529"
                    border.color: theme.border || "#202C4D"
                    ColumnLayout {
                        id: gpsCol
                        anchors.fill: parent; anchors.margins: 8; spacing: 6
                        Text { text: qsTr("虚拟定位 GPS"); color: theme.text || "#F3F6FE"; font.pixelSize: 12; font.bold: true }
                        RowLayout {
                            Layout.fillWidth: true; spacing: 5
                            TextField {
                                Layout.fillWidth: true; implicitHeight: 28
                                text: drawer.gpsLatText; placeholderText: qsTr("纬度")
                                color: theme.text || "#F3F6FE"; font.pixelSize: 11
                                onTextChanged: drawer.gpsLatText = text
                                background: Rectangle { radius: 6; color: theme.cardAlt || "#131C35"; border.color: theme.border || "#202C4D" }
                            }
                            TextField {
                                Layout.fillWidth: true; implicitHeight: 28
                                text: drawer.gpsLonText; placeholderText: qsTr("经度")
                                color: theme.text || "#F3F6FE"; font.pixelSize: 11
                                onTextChanged: drawer.gpsLonText = text
                                background: Rectangle { radius: 6; color: theme.cardAlt || "#131C35"; border.color: theme.border || "#202C4D" }
                            }
                        }
                        RowLayout {
                            Layout.fillWidth: true; spacing: 4
                            Repeater {
                                model: Helpers.gpsPresets()
                                delegate: Button {
                                    required property var modelData
                                    Layout.fillWidth: true; implicitHeight: 24
                                    onClicked: {
                                        drawer.gpsLatText = String(modelData.lat);
                                        drawer.gpsLonText = String(modelData.lon);
                                        drawer.setGpsRequested(modelData.lat, modelData.lon);
                                    }
                                    background: Rectangle { radius: 5; color: theme.cardAlt || "#131C35"; border.color: theme.border || "#202C4D" }
                                    contentItem: Text { text: modelData.tag; color: theme.text || "#F3F6FE"; font.pixelSize: 10; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                                }
                            }
                        }
                        Button {
                            Layout.fillWidth: true; implicitHeight: 28
                            enabled: drawer.hasRunningDevice
                            onClicked: drawer.setGpsRequested(parseFloat(drawer.gpsLatText) || 39.9042, parseFloat(drawer.gpsLonText) || 116.4074)
                            background: Rectangle { radius: 6; color: theme.accent || "#169873" }
                            contentItem: Text { text: qsTr("应用定位坐标"); color: "#FFFFFF"; font.pixelSize: 11; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                        }
                    }
                }

                // Battery & Shake
                Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: batCol.implicitHeight + 16
                    radius: 9
                    color: theme.card || "#0E1529"
                    border.color: theme.border || "#202C4D"
                    ColumnLayout {
                        id: batCol
                        anchors.fill: parent; anchors.margins: 8; spacing: 6
                        RowLayout {
                            Layout.fillWidth: true
                            Text { text: qsTr("电量模拟: ") + drawer.batteryLevel + "%"; color: theme.text || "#F3F6FE"; font.pixelSize: 12; font.bold: true }
                            Item { Layout.fillWidth: true }
                            RowLayout {
                                spacing: 6
                                Rectangle {
                                    width: 30; height: 17; radius: 8.5
                                    color: drawer.batteryCharging ? (theme.accent || "#169873") : (theme.border || "#253358")
                                    Rectangle {
                                        width: 13; height: 13; radius: 6.5; y: 2
                                        x: drawer.batteryCharging ? 15 : 2
                                        color: "#FFFFFF"
                                        Behavior on x { NumberAnimation { duration: 120 } }
                                    }
                                    MouseArea {
                                        anchors.fill: parent; cursorShape: Qt.PointingHandCursor
                                        onClicked: drawer.batteryCharging = !drawer.batteryCharging
                                    }
                                }
                                Text {
                                    text: qsTr("充电中")
                                    color: theme.muted || "#9AA8C7"
                                    font.pixelSize: 11
                                    MouseArea {
                                        anchors.fill: parent; cursorShape: Qt.PointingHandCursor
                                        onClicked: drawer.batteryCharging = !drawer.batteryCharging
                                    }
                                }
                            }
                        }
                        Slider {
                            id: batSlider
                            Layout.fillWidth: true; from: 1; to: 100; stepSize: 1
                            implicitHeight: 22
                            value: drawer.batteryLevel
                            onMoved: drawer.batteryLevel = Math.round(value)
                            background: Rectangle {
                                x: batSlider.leftPadding
                                y: batSlider.topPadding + batSlider.availableHeight / 2 - height / 2
                                width: batSlider.availableWidth
                                height: 4; radius: 2
                                color: theme.border || "#253358"
                                Rectangle {
                                    width: batSlider.visualPosition * parent.width
                                    height: parent.height; radius: 2
                                    color: theme.accent || "#169873"
                                }
                            }
                            handle: Rectangle {
                                x: batSlider.leftPadding + batSlider.visualPosition * (batSlider.availableWidth - width)
                                y: batSlider.topPadding + batSlider.availableHeight / 2 - height / 2
                                implicitWidth: 14; implicitHeight: 14; radius: 7
                                color: "#FFFFFF"; border.color: theme.accent || "#169873"; border.width: 2
                            }
                        }
                        RowLayout {
                            Layout.fillWidth: true; spacing: 6
                            Button {
                                Layout.fillWidth: true; implicitHeight: 28
                                enabled: drawer.hasRunningDevice && drawer.activePlatform === "android"
                                onClicked: drawer.setBatteryRequested(drawer.batteryLevel, drawer.batteryCharging)
                                background: Rectangle { radius: 6; color: theme.cardAlt || "#131C35"; border.color: theme.border || "#202C4D" }
                                contentItem: Text { text: qsTr("设置电量"); color: theme.text || "#F3F6FE"; font.pixelSize: 11; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                            }
                            Button {
                                Layout.fillWidth: true; implicitHeight: 28
                                enabled: drawer.hasRunningDevice
                                onClicked: drawer.shakeRequested()
                                background: Rectangle { radius: 6; color: theme.accentSoft || "#102E29"; border.color: theme.accent || "#169873" }
                                contentItem: RowLayout {
                                    spacing: 4
                                    Item { Layout.fillWidth: true }
                                    EmulatorIcon { name: "shake"; size: 12; color: theme.success || "#42C49E" }
                                    Text { text: qsTr("摇一摇"); color: theme.success || "#42C49E"; font.pixelSize: 11 }
                                    Item { Layout.fillWidth: true }
                                }
                            }
                        }
                    }
                }

                // Android Instant Snapshots
                Rectangle {
                    Layout.fillWidth: true
                    visible: drawer.activePlatform === "android"
                    implicitHeight: snapCol.implicitHeight + 16
                    radius: 9
                    color: theme.card || "#0E1529"
                    border.color: theme.border || "#202C4D"
                    ColumnLayout {
                        id: snapCol
                        anchors.fill: parent; anchors.margins: 8; spacing: 6
                        Text { text: qsTr("秒开快照 (Snapshot)"); color: theme.text || "#F3F6FE"; font.pixelSize: 12; font.bold: true }
                        RowLayout {
                            Layout.fillWidth: true; spacing: 5
                            TextField {
                                Layout.fillWidth: true; implicitHeight: 28
                                text: drawer.snapNameText; color: theme.text || "#F3F6FE"; font.pixelSize: 11
                                onTextChanged: drawer.snapNameText = text
                                background: Rectangle { radius: 6; color: theme.cardAlt || "#131C35"; border.color: theme.border || "#202C4D" }
                            }
                            Button {
                                implicitHeight: 28; enabled: drawer.hasRunningDevice
                                onClicked: drawer.saveSnapshotRequested(drawer.snapNameText)
                                background: Rectangle { radius: 6; color: theme.accent || "#169873" }
                                contentItem: Text { text: qsTr("保存"); color: "#FFFFFF"; font.pixelSize: 11; leftPadding: 8; rightPadding: 8 }
                            }
                            Button {
                                implicitHeight: 28; enabled: drawer.hasRunningDevice
                                onClicked: drawer.loadSnapshotRequested(drawer.snapNameText)
                                background: Rectangle { radius: 6; color: theme.cardAlt || "#131C35"; border.color: theme.border || "#202C4D" }
                                contentItem: Text { text: qsTr("恢复"); color: theme.text || "#F3F6FE"; font.pixelSize: 11; leftPadding: 8; rightPadding: 8 }
                            }
                        }
                    }
                }
            }
        }

        // TAB 2: Operation Recorder & Loop Replayer
        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: drawer.activeTab === 2
            spacing: 8

            RowLayout {
                Layout.fillWidth: true; spacing: 5
                TextField {
                    Layout.fillWidth: true; implicitHeight: 30
                    text: drawer.scriptNameText
                    placeholderText: qsTr("脚本名称（留空自动命名）")
                    color: theme.text || "#F3F6FE"; font.pixelSize: 11
                    onTextChanged: drawer.scriptNameText = text
                    background: Rectangle { radius: 6; color: theme.cardAlt || "#131C35"; border.color: theme.border || "#202C4D" }
                }
                Button {
                    implicitHeight: 30
                    enabled: drawer.hasRunningDevice || drawer.recording
                    onClicked: {
                        if (drawer.recording) drawer.stopRecordingRequested();
                        else drawer.startRecordingRequested(drawer.scriptNameText);
                    }
                    background: Rectangle { radius: 7; color: drawer.recording ? (theme.danger || "#C83E52") : (theme.accent || "#169873") }
                    contentItem: Text {
                        text: drawer.recording ? qsTr("■ 停止录制") : qsTr("● 开始录制")
                        color: "#FFFFFF"; font.pixelSize: 11; font.bold: true; leftPadding: 10; rightPadding: 10
                    }
                }
            }

            // Playback controls (loops / speed)
            RowLayout {
                Layout.fillWidth: true; spacing: 8
                Text { text: qsTr("循环次数:"); color: theme.muted || "#8A99BC"; font.pixelSize: 11 }
                SpinBox {
                    from: 1; to: 999; value: drawer.replayLoops
                    implicitWidth: 82; implicitHeight: 26
                    onValueModified: drawer.replayLoops = value
                }
                Text { text: qsTr("倍速:"); color: theme.muted || "#8A99BC"; font.pixelSize: 11 }
                ComboBox {
                    Layout.fillWidth: true; implicitHeight: 26
                    model: ["0.5x", "1.0x", "1.5x", "2.0x", "4.0x"]
                    currentIndex: 1
                    onActivated: function(idx) {
                        var arr = [0.5, 1.0, 1.5, 2.0, 4.0];
                        drawer.replaySpeed = arr[idx] || 1.0;
                    }
                }
            }

            ListView {
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                spacing: 6
                model: Helpers.toList(drawer.scripts)
                delegate: Rectangle {
                    required property var modelData
                    readonly property bool playing: drawer.replayingScriptId === String(modelData.id || "")
                    width: ListView.view.width
                    height: 52
                    radius: 8
                    color: playing ? (theme.accentSoft || "#102E29") : (theme.card || "#0E1529")
                    border.color: playing ? (theme.accent || "#169873") : (theme.border || "#202C4D")

                    RowLayout {
                        anchors.fill: parent; anchors.margins: 7; spacing: 6
                        ColumnLayout {
                            Layout.fillWidth: true; spacing: 2
                            Text { text: String(modelData.name || ""); color: theme.text || "#F3F6FE"; font.pixelSize: 11; font.bold: true; elide: Text.ElideRight; Layout.fillWidth: true }
                            Text {
                                text: String(Helpers.toList(modelData.actions).length) + qsTr(" 步 · ") + Helpers.formatDurationMs(modelData.durationMs)
                                color: theme.muted || "#8A99BC"; font.pixelSize: 10
                            }
                        }
                        Button {
                            implicitWidth: 46; implicitHeight: 26
                            enabled: drawer.hasRunningDevice || playing
                            onClicked: {
                                if (playing) drawer.stopReplayRequested();
                                else drawer.playScriptRequested(String(modelData.id || ""), drawer.replayLoops, drawer.replaySpeed, drawer.replayIntervalSec * 1000);
                            }
                            background: Rectangle { radius: 6; color: playing ? (theme.danger || "#C83E52") : (theme.accent || "#169873") }
                            contentItem: Text { text: playing ? qsTr("停止") : qsTr("回放"); color: "#FFFFFF"; font.pixelSize: 10; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                        }
                        Button {
                            implicitWidth: 26; implicitHeight: 26
                            onClicked: drawer.deleteScriptRequested(String(modelData.id || ""))
                            background: Rectangle { radius: 6; color: theme.dangerSoft || "#281520" }
                            contentItem: Text { text: "×"; color: theme.danger || "#E86A7D"; font.pixelSize: 12; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                        }
                    }
                }
                Text {
                    anchors.centerIn: parent
                    visible: Helpers.toList(drawer.scripts).length === 0
                    text: qsTr("点击上方「开始录制」记录点击与滑动\n支持倍速与循环回放")
                    horizontalAlignment: Text.AlignHCenter
                    color: theme.muted || "#8A99BC"
                    font.pixelSize: 11
                }
            }
        }

        // TAB 3: Live Logs (Logcat / hilog / iOS)
        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: drawer.activeTab === 3
            spacing: 6

            RowLayout {
                Layout.fillWidth: true; spacing: 5
                TextField {
                    Layout.fillWidth: true; implicitHeight: 28
                    text: drawer.logFilterText
                    placeholderText: qsTr("按关键字过滤日志...")
                    color: theme.text || "#F3F6FE"; font.pixelSize: 11
                    onTextChanged: drawer.logFilterText = text
                    onAccepted: drawer.refreshLogsRequested(drawer.logFilterText)
                    background: Rectangle { radius: 6; color: theme.cardAlt || "#131C35"; border.color: theme.border || "#202C4D" }
                }
                Button {
                    implicitHeight: 28; enabled: drawer.hasRunningDevice
                    onClicked: drawer.refreshLogsRequested(drawer.logFilterText)
                    background: Rectangle { radius: 6; color: theme.accent || "#169873" }
                    contentItem: Text { text: qsTr("拉取"); color: "#FFFFFF"; font.pixelSize: 11; leftPadding: 10; rightPadding: 10 }
                }
            }

            Rectangle {
                Layout.fillWidth: true; Layout.fillHeight: true
                radius: 8; color: "#060912"; border.color: theme.border || "#202C4D"
                Flickable {
                    anchors.fill: parent; anchors.margins: 6
                    contentHeight: logBody.implicitHeight
                    clip: true
                    TextEdit {
                        id: logBody
                        width: parent.width
                        readOnly: true
                        selectByMouse: true
                        wrapMode: TextEdit.WrapAnywhere
                        color: "#A8B8D8"
                        font.pixelSize: 10
                        text: Helpers.toList(drawer.logLines).length > 0
                            ? Helpers.toList(drawer.logLines).join("\n")
                            : qsTr("点击「拉取」查看实时 Logcat / hilog / iOS 日志")
                    }
                }
            }
        }

        // TAB 4: Shared Folder, Device File Browser & Quick Shell
        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: drawer.activeTab === 4
            spacing: 8

            RowLayout {
                Layout.fillWidth: true; spacing: 6
                Button {
                    Layout.fillWidth: true; implicitHeight: 28
                    onClicked: drawer.openSharedFolderRequested("shared")
                    background: Rectangle { radius: 6; color: theme.cardAlt || "#131C35"; border.color: theme.border || "#202C4D" }
                    contentItem: RowLayout {
                        spacing: 5
                        Item { Layout.fillWidth: true }
                        EmulatorIcon { name: "folder"; size: 12; color: theme.muted || "#9AA8C7" }
                        Text { text: qsTr("打开共享目录"); color: theme.text || "#F3F6FE"; font.pixelSize: 11 }
                        Item { Layout.fillWidth: true }
                    }
                }
                Button {
                    Layout.fillWidth: true; implicitHeight: 28
                    onClicked: drawer.openSharedFolderRequested("screenshots")
                    background: Rectangle { radius: 6; color: theme.cardAlt || "#131C35"; border.color: theme.border || "#202C4D" }
                    contentItem: RowLayout {
                        spacing: 5
                        Item { Layout.fillWidth: true }
                        EmulatorIcon { name: "camera"; size: 12; color: theme.muted || "#9AA8C7" }
                        Text { text: qsTr("截图目录"); color: theme.text || "#F3F6FE"; font.pixelSize: 11 }
                        Item { Layout.fillWidth: true }
                    }
                }
            }

            RowLayout {
                Layout.fillWidth: true; spacing: 5
                TextField {
                    Layout.fillWidth: true; implicitHeight: 28
                    text: drawer.remoteDir; color: theme.text || "#F3F6FE"; font.pixelSize: 11
                    onTextChanged: drawer.remoteDir = text
                    onAccepted: drawer.refreshFilesRequested(drawer.remoteDir)
                    background: Rectangle { radius: 6; color: theme.cardAlt || "#131C35"; border.color: theme.border || "#202C4D" }
                }
                Button {
                    implicitHeight: 28; enabled: drawer.hasRunningDevice
                    onClicked: drawer.refreshFilesRequested(drawer.remoteDir)
                    background: Rectangle { radius: 6; color: theme.accent || "#169873" }
                    contentItem: Text { text: qsTr("浏览"); color: "#FFFFFF"; font.pixelSize: 11; leftPadding: 8; rightPadding: 8 }
                }
            }

            ListView {
                Layout.fillWidth: true; Layout.fillHeight: true
                clip: true; spacing: 4
                model: Helpers.toList(drawer.deviceFiles)
                delegate: Rectangle {
                    required property var modelData
                    width: ListView.view.width; height: 34; radius: 6
                    color: theme.card || "#0E1529"; border.color: theme.border || "#202C4D"
                    RowLayout {
                        anchors.fill: parent; anchors.leftMargin: 8; anchors.rightMargin: 6; spacing: 6
                        EmulatorIcon {
                            name: modelData.isDir ? "folder" : "package"
                            size: 13
                            color: modelData.isDir ? (theme.warning || "#F5C469") : (theme.muted || "#9AA8C7")
                        }
                        Text {
                            Layout.fillWidth: true; elide: Text.ElideRight; font.pixelSize: 11
                            color: theme.text || "#F3F6FE"
                            text: String(modelData.name || "")
                        }
                        Button {
                            visible: !modelData.isDir
                            implicitHeight: 22
                            onClicked: drawer.pullFileRequested(String(modelData.path || ""))
                            background: Rectangle { radius: 5; color: theme.accentSoft || "#102E29" }
                            contentItem: Text { text: qsTr("拉取"); color: theme.accent || "#3CD3A4"; font.pixelSize: 10; leftPadding: 6; rightPadding: 6 }
                        }
                    }
                }
            }

            // Quick Shell bar
            RowLayout {
                Layout.fillWidth: true; spacing: 5
                TextField {
                    Layout.fillWidth: true; implicitHeight: 28
                    text: drawer.shellCmdText
                    placeholderText: qsTr("快速执行 Shell 命令...")
                    color: theme.text || "#F3F6FE"; font.pixelSize: 11
                    onTextChanged: drawer.shellCmdText = text
                    onAccepted: {
                        if (drawer.shellCmdText.trim().length > 0) drawer.runShellRequested(drawer.shellCmdText);
                    }
                    background: Rectangle { radius: 6; color: theme.cardAlt || "#131C35"; border.color: theme.border || "#202C4D" }
                }
                Button {
                    implicitHeight: 28; enabled: drawer.hasRunningDevice
                    onClicked: {
                        if (drawer.shellCmdText.trim().length > 0) drawer.runShellRequested(drawer.shellCmdText);
                    }
                    background: Rectangle { radius: 6; color: theme.cardAlt || "#131C35"; border.color: theme.border || "#202C4D" }
                    contentItem: Text { text: qsTr("运行"); color: theme.text || "#F3F6FE"; font.pixelSize: 11; leftPadding: 8; rightPadding: 8 }
                }
            }

            Rectangle {
                Layout.fillWidth: true
                visible: drawer.shellOutput.length > 0
                implicitHeight: 72
                radius: 6; color: "#060912"; border.color: theme.border || "#202C4D"
                Flickable {
                    anchors.fill: parent; anchors.margins: 6
                    contentHeight: shOut.implicitHeight; clip: true
                    Text { id: shOut; width: parent.width; wrapMode: Text.WrapAnywhere; color: "#4BE3B4"; font.pixelSize: 10; text: drawer.shellOutput }
                }
            }
        }
    }
}
