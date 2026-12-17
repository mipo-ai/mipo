import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

/// Sleek 48px vertical vector control rail along the right edge of the viewport.
Rectangle {
    id: rail
    property var theme: ({})
    property bool hasRunningDevice: false
    property bool keymapEditing: false
    property bool keymapHintsVisible: true
    property bool recording: false
    property bool syncEnabled: false
    property bool landscape: false
    property bool drawerOpen: false
    property bool compactMode: false

    signal toggleKeymap()
    signal volumeUp()
    signal volumeDown()
    signal toggleFullscreen()
    signal toggleRecording()
    signal toggleSync()
    signal installPackage()
    signal openSharedFolder()
    signal screenshot()
    signal openGps()
    signal shake()
    signal rotate()
    signal openNativeWindow()
    signal rebootDevice()
    signal navBack()
    signal navHome()
    signal navRecents()
    signal toggleDrawer()

    width: 44
    color: theme.sidebar || "#090E1C"

    // Subtle left hairline separator (cleaner than 4-sided box border)
    Rectangle {
        anchors.left: parent.left
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        width: 1
        color: rail.theme.border || "#202C4D"
    }

    component RailDivider: Rectangle {
        Layout.alignment: Qt.AlignHCenter
        Layout.topMargin: 3
        Layout.bottomMargin: 3
        width: 22
        height: 1
        color: rail.theme.border || "#202C4D"
        opacity: 0.75
    }

    component RailBtn: Item {
        id: rbtn
        property string iconName: "device"
        property string tip: ""
        property bool active: false
        property bool danger: false
        property bool enabledAction: true
        signal clicked()

        Layout.alignment: Qt.AlignHCenter
        width: 34
        height: 32

        Rectangle {
            anchors.fill: parent
            radius: 8
            color: rbtn.danger
                ? (rail.theme.dangerSoft || "#331420")
                : (rbtn.active
                    ? (rail.theme.accentSoft || "#102E29")
                    : (rMa.containsMouse && rbtn.enabledAction ? (rail.theme.hover || "#1A2544") : "transparent"))
            border.color: rbtn.danger
                ? (rail.theme.danger || "#E86A7D")
                : (rbtn.active
                    ? (rail.theme.accent || "#169873")
                    : (rMa.containsMouse && rbtn.enabledAction ? (rail.theme.borderStrong || "#314372") : "transparent"))
            border.width: (rbtn.active || rbtn.danger || (rMa.containsMouse && rbtn.enabledAction)) ? 1 : 0
            Behavior on color { ColorAnimation { duration: 120 } }
        }

        // Left active indicator pill
        Rectangle {
            visible: rbtn.active || rbtn.danger
            anchors.left: parent.left
            anchors.leftMargin: -4
            anchors.verticalCenter: parent.verticalCenter
            width: 3
            height: 14
            radius: 1.5
            color: rbtn.danger ? (rail.theme.danger || "#E86A7D") : (rail.theme.accent || "#169873")
        }

        EmulatorIcon {
            anchors.centerIn: parent
            name: rbtn.iconName
            size: 16
            opacity: rbtn.enabledAction ? 0.94 : 0.45
            color: rbtn.danger
                ? (rail.theme.danger || "#FF758F")
                : (rbtn.active
                    ? (rail.theme.success || "#42C49E")
                    : (rMa.containsMouse && rbtn.enabledAction
                        ? (rail.theme.text || "#F3F6FE")
                        : (rail.theme.muted || "#9AA8C7")))
        }

        MouseArea {
            id: rMa
            anchors.fill: parent
            hoverEnabled: true
            enabled: rbtn.enabledAction
            cursorShape: rbtn.enabledAction ? Qt.PointingHandCursor : Qt.ArrowCursor
            onClicked: rbtn.clicked()
        }

        ToolTip.visible: rMa.containsMouse && rbtn.tip.length > 0
        ToolTip.delay: 220
        ToolTip.text: rbtn.tip
    }

    Flickable {
        anchors.fill: parent
        anchors.topMargin: 8
        anchors.bottomMargin: 8
        contentWidth: width
        contentHeight: railCol.implicitHeight
        clip: true
        boundsBehavior: Flickable.StopAtBounds

        ColumnLayout {
            id: railCol
            width: parent.width
            spacing: 3

            RailBtn {
                iconName: "keyboard"
                tip: qsTr("键鼠映射 (WASD / 技能键 / F12 隐藏提示)")
                active: rail.keymapEditing
                enabledAction: rail.hasRunningDevice
                onClicked: rail.toggleKeymap()
            }
            RailBtn {
                iconName: "vol_up"
                tip: qsTr("增大音量")
                enabledAction: rail.hasRunningDevice
                onClicked: rail.volumeUp()
            }
            RailBtn {
                iconName: "vol_down"
                tip: qsTr("减小音量")
                enabledAction: rail.hasRunningDevice
                onClicked: rail.volumeDown()
            }
            RailBtn {
                iconName: "fullscreen"
                tip: qsTr("全屏 / 沉浸画布 (F11)")
                active: rail.compactMode
                onClicked: rail.toggleFullscreen()
            }

            RailDivider {}

            RailBtn {
                iconName: rail.recording ? "stop_rec" : "record"
                tip: rail.recording ? qsTr("停止操作录制 (Ctrl+8)") : qsTr("操作录制与循环脚本 (Ctrl+8)")
                danger: rail.recording
                enabledAction: rail.hasRunningDevice
                onClicked: rail.toggleRecording()
            }
            RailBtn {
                iconName: "sync"
                tip: qsTr("多开同步器：主控操作同步到多个实例 (Ctrl+9)")
                active: rail.syncEnabled
                onClicked: rail.toggleSync()
            }
            RailBtn {
                iconName: "package"
                tip: qsTr("安装应用包 (.apk / .xapk / .hap / .app)")
                enabledAction: rail.hasRunningDevice
                onClicked: rail.installPackage()
            }
            RailBtn {
                iconName: "folder"
                tip: qsTr("打开电脑共享目录 (Ctrl+5)")
                onClicked: rail.openSharedFolder()
            }
            RailBtn {
                iconName: "camera"
                tip: qsTr("一键截屏并保存 (Ctrl+0)")
                enabledAction: rail.hasRunningDevice
                onClicked: rail.screenshot()
            }

            RailDivider {}

            RailBtn {
                iconName: "pin"
                tip: qsTr("虚拟定位 GPS")
                enabledAction: rail.hasRunningDevice
                onClicked: rail.openGps()
            }
            RailBtn {
                iconName: "shake"
                tip: qsTr("摇一摇传感器")
                enabledAction: rail.hasRunningDevice
                onClicked: rail.shake()
            }
            RailBtn {
                iconName: "rotate"
                tip: qsTr("横竖屏切换")
                active: rail.landscape
                enabledAction: rail.hasRunningDevice
                onClicked: rail.rotate()
            }
            RailBtn {
                iconName: "external"
                tip: qsTr("弹出独立原生硬件加速窗口")
                enabledAction: rail.hasRunningDevice
                onClicked: rail.openNativeWindow()
            }
            RailBtn {
                iconName: "reboot"
                tip: qsTr("重启当前设备")
                enabledAction: rail.hasRunningDevice
                onClicked: rail.rebootDevice()
            }

            RailDivider {}

            RailBtn {
                iconName: "back"
                tip: qsTr("返回键 (鼠标右键 / Esc)")
                enabledAction: rail.hasRunningDevice
                onClicked: rail.navBack()
            }
            RailBtn {
                iconName: "home"
                tip: qsTr("主页键 (鼠标中键)")
                enabledAction: rail.hasRunningDevice
                onClicked: rail.navHome()
            }
            RailBtn {
                iconName: "recents"
                tip: qsTr("多任务切换")
                enabledAction: rail.hasRunningDevice
                onClicked: rail.navRecents()
            }

            RailDivider {}

            RailBtn {
                iconName: "tools"
                tip: qsTr("展开 / 收起高级工具抽屉")
                active: rail.drawerOpen
                onClicked: rail.toggleDrawer()
            }
        }
    }
}
