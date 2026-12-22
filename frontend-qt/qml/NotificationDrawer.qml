import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Effects

Item {
    id: drawer

    property bool open: false
    property string notice: ""
    property string errorText: ""
    property var tasks: []
    property var connections: []
    property var devices: []
    property var mainUpdate: ({})
    property var updatableSubApps: []
    property double lastClosedAt: 0
    signal closeRequested()
    signal routeRequested(string route)
    signal checkUpdatesRequested()
    signal mainUpdateInstallRequested()
    signal mainUpdateRestartRequested()
    signal openAppUpdatesRequested(string appId)
    signal openUpdateSettingsRequested()

    onOpenChanged: {
        if (open) drawerPopup.open();
        else if (drawerPopup.visible) drawerPopup.close();
    }

    z: 50
    width: 384
    height: Math.min(parent ? parent.height - 86 : 560, 560)

    function toList(value) {
        if (!value || typeof value !== "object" || typeof value.length !== "number") return [];
        var list = [];
        for (var i = 0; i < value.length; i++) list.push(value[i]);
        return list;
    }
    function blockedCount() { return toList(drawer.tasks).filter(function(item) { return item.state === "blocked" || item.blocked_reason; }).length; }
    function offlineCount() {
        var devList = toList(drawer.devices);
        if (devList.length > 0) return devList.filter(function(item) { return item.online === false; }).length;
        return toList(drawer.connections).filter(function(item) { return item.online === false; }).length;
    }
    function hasMainUpdateCard() {
        var m = drawer.mainUpdate || ({});
        return Boolean(m.available || m.readyToRestart || m.inProgress || m.paused);
    }
    function subAppList() { return toList(drawer.updatableSubApps); }
    function hasAnyNotification() {
        return drawer.errorText.length > 0 || drawer.notice.length > 0
            || drawer.blockedCount() > 0 || drawer.offlineCount() > 0
            || drawer.hasMainUpdateCard() || drawer.subAppList().length > 0;
    }

    Popup {
        id: drawerPopup
        x: 0
        y: 0
        width: drawer.width
        height: drawer.height
        padding: 18
        modal: false
        focus: true
        popupType: Qt.platform.os === "osx" ? Popup.Window : Popup.Item
        closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
        onClosed: {
            drawer.lastClosedAt = Date.now();
            if (drawer.open) drawer.closeRequested();
        }

        background: Rectangle {
            radius: 14
            color: themeManager.colors.surfaceElevated
            border.color: themeManager.colors.borderStrong
            border.width: 1
        }

        contentItem: ColumnLayout {
            spacing: 12

        RowLayout {
            Layout.fillWidth: true
            Icon { name: "bell"; size: 18; color: themeManager.colors.accent }
            Label { text: qsTr("通知中心"); color: themeManager.colors.text; font.pixelSize: 16; font.bold: true; Layout.fillWidth: true }
            MipoButton { text: qsTr("刷新通知"); implicitHeight: 28; leftPadding: 10; rightPadding: 10; onClicked: drawer.checkUpdatesRequested() }
            MipoButton { text: "×"; flat: true; implicitWidth: 30; implicitHeight: 30; leftPadding: 0; rightPadding: 0; onClicked: drawer.closeRequested() }
        }
        Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.border }

        ScrollView {
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            contentWidth: availableWidth

            ColumnLayout {
                width: parent.width
                spacing: 10

                // 1. AI 记忆主应用更新卡片
                Rectangle {
                    visible: drawer.hasMainUpdateCard()
                    Layout.fillWidth: true
                    implicitHeight: mainUpdCol.implicitHeight + 22
                    radius: 12
                    color: themeManager.colors.accentSurface
                    border.color: themeManager.colors.accentBorder
                    ColumnLayout {
                        id: mainUpdCol
                        anchors.fill: parent
                        anchors.margins: 11
                        spacing: 6
                        RowLayout {
                            Layout.fillWidth: true
                            MipoBadge {
                                text: qsTr("主应用更新")
                                tone: (drawer.mainUpdate && drawer.mainUpdate.readyToRestart) ? "success" : "accent"
                                compact: true
                            }
                            Item { Layout.fillWidth: true }
                            Label {
                                visible: Boolean(drawer.mainUpdate && drawer.mainUpdate.latestVersion)
                                text: ((drawer.mainUpdate && drawer.mainUpdate.currentVersion) ? ("v" + drawer.mainUpdate.currentVersion + " → ") : "") + "v" + ((drawer.mainUpdate && drawer.mainUpdate.latestVersion) || "")
                                color: themeManager.colors.accentText
                                font.pixelSize: 11
                                font.bold: true
                            }
                        }
                        Label {
                            Layout.fillWidth: true
                            wrapMode: Text.WordWrap
                            color: themeManager.colors.text
                            font.pixelSize: 13
                            font.bold: true
                            text: (drawer.mainUpdate && drawer.mainUpdate.readyToRestart)
                                ? qsTr("MIPO HUB 新版本已就绪，退出或无操作 10 分钟后自动重启更新")
                                : ((drawer.mainUpdate && drawer.mainUpdate.paused)
                                    ? (qsTr("MIPO HUB 更新下载已暂停（") + Number((drawer.mainUpdate && drawer.mainUpdate.progressPercent) || 0) + qsTr("%），可前往设置继续"))
                                    : ((drawer.mainUpdate && drawer.mainUpdate.inProgress)
                                        ? (qsTr("正在更新 MIPO HUB 主应用（") + Number((drawer.mainUpdate && drawer.mainUpdate.progressPercent) || 0) + "%）")
                                        : qsTr("MIPO HUB（AI 记忆主应用）发现新版本")))
                        }
                        ProgressBar {
                            visible: Boolean(drawer.mainUpdate && (drawer.mainUpdate.inProgress || drawer.mainUpdate.paused) && !drawer.mainUpdate.readyToRestart)
                            Layout.fillWidth: true
                            from: 0; to: 100
                            value: Number((drawer.mainUpdate && drawer.mainUpdate.progressPercent) || 0)
                        }
                        RowLayout {
                            spacing: 8
                            MipoButton {
                                visible: Boolean(drawer.mainUpdate && drawer.mainUpdate.readyToRestart)
                                text: qsTr("立即重启并安装")
                                variant: "primary"
                                implicitHeight: 30
                                onClicked: drawer.mainUpdateRestartRequested()
                            }
                            MipoButton {
                                visible: Boolean(drawer.mainUpdate && drawer.mainUpdate.available && !drawer.mainUpdate.readyToRestart && !drawer.mainUpdate.inProgress)
                                text: qsTr("一键更新")
                                variant: "primary"
                                implicitHeight: 30
                                onClicked: drawer.mainUpdateInstallRequested()
                            }
                            MipoButton {
                                text: qsTr("前往设置")
                                implicitHeight: 30
                                onClicked: { drawer.openUpdateSettingsRequested(); drawer.closeRequested() }
                            }
                        }
                    }
                }

                // 2. 子应用更新卡片
                Rectangle {
                    visible: drawer.subAppList().length > 0
                    Layout.fillWidth: true
                    implicitHeight: subUpdCol.implicitHeight + 22
                    radius: 12
                    color: themeManager.colors.surfaceRaised
                    border.color: themeManager.colors.accentBorder
                    ColumnLayout {
                        id: subUpdCol
                        anchors.fill: parent
                        anchors.margins: 11
                        spacing: 6
                        RowLayout {
                            Layout.fillWidth: true
                            MipoBadge { text: qsTr("应用更新"); tone: "info"; compact: true }
                            Label {
                                text: drawer.subAppList().length + qsTr(" 个子应用有新版本")
                                color: themeManager.colors.text
                                font.pixelSize: 13
                                font.bold: true
                                Layout.fillWidth: true
                            }
                        }
                        Repeater {
                            model: drawer.subAppList().slice(0, 6)
                            delegate: Rectangle {
                                id: subAppRow
                                required property var modelData
                                Layout.fillWidth: true
                                implicitHeight: subAppRowLayout.implicitHeight + 6
                                radius: 6
                                color: subAppRowMouse.containsMouse ? themeManager.colors.hover : "transparent"
                                RowLayout {
                                    id: subAppRowLayout
                                    anchors.fill: parent
                                    anchors.leftMargin: 4
                                    anchors.rightMargin: 4
                                    spacing: 6
                                    Label { text: "• " + String(subAppRow.modelData.name || subAppRow.modelData.id); color: themeManager.colors.text; font.pixelSize: 12; Layout.fillWidth: true; elide: Text.ElideRight }
                                    Label { text: "v" + String(subAppRow.modelData.currentVersion || "") + " → v" + String(subAppRow.modelData.latestVersion || ""); color: themeManager.colors.accentText; font.pixelSize: 11; font.bold: true }
                                }
                                MouseArea {
                                    id: subAppRowMouse
                                    anchors.fill: parent
                                    hoverEnabled: true
                                    cursorShape: Qt.PointingHandCursor
                                    onClicked: drawer.openAppUpdatesRequested(String(subAppRow.modelData.id || ""))
                                }
                            }
                        }
                        Label {
                            visible: drawer.subAppList().length > 6
                            text: qsTr("等共 ") + drawer.subAppList().length + qsTr(" 个应用可更新")
                            color: themeManager.colors.muted
                            font.pixelSize: 11
                        }
                        MipoButton {
                            text: qsTr("前往已安装应用更新")
                            variant: "primary"
                            implicitHeight: 30
                            onClicked: drawer.openAppUpdatesRequested("")
                        }
                    }
                }

                Rectangle {
                    visible: drawer.errorText.length > 0
                    Layout.fillWidth: true
                    implicitHeight: drawerErr.implicitHeight + 16
                    radius: 10
                    color: themeManager.colors.dangerSurface
                    border.color: themeManager.colors.dangerBorder
                    Label { id: drawerErr; anchors.fill: parent; anchors.margins: 8; text: drawer.errorText; color: themeManager.colors.dangerText; font.pixelSize: 12; wrapMode: Text.WordWrap }
                }

                Rectangle {
                    visible: drawer.notice.length > 0
                    Layout.fillWidth: true
                    implicitHeight: drawerNotice.implicitHeight + 16
                    radius: 10
                    color: themeManager.colors.successSurface
                    border.color: themeManager.colors.successBorder
                    Label { id: drawerNotice; anchors.fill: parent; anchors.margins: 8; text: drawer.notice; color: themeManager.colors.success; font.pixelSize: 12; wrapMode: Text.WordWrap }
                }

                Rectangle {
                    visible: drawer.blockedCount() > 0
                    Layout.fillWidth: true
                    implicitHeight: blockedCol.implicitHeight + 24
                    radius: 12
                    color: themeManager.colors.dangerSurface
                    border.color: themeManager.colors.dangerBorder
                    ColumnLayout {
                        id: blockedCol
                        anchors.fill: parent
                        anchors.margins: 12
                        spacing: 6
                        Label { text: drawer.blockedCount() + qsTr(" 个任务等待处理"); color: themeManager.colors.dangerText; font.pixelSize: 14; font.bold: true }
                        MipoButton { text: qsTr("前往任务中心"); implicitHeight: 30; onClicked: { drawer.routeRequested("tasks.waiting"); drawer.closeRequested() } }
                    }
                }

                Rectangle {
                    visible: drawer.offlineCount() > 0
                    Layout.fillWidth: true
                    implicitHeight: offlineCol.implicitHeight + 24
                    radius: 12
                    color: themeManager.colors.accentSurface
                    border.color: themeManager.colors.accentBorder
                    ColumnLayout {
                        id: offlineCol
                        anchors.fill: parent
                        anchors.margins: 12
                        spacing: 6
                        Label { text: drawer.offlineCount() + qsTr(" 台关联设备当前离线"); color: themeManager.colors.accentText; font.pixelSize: 14; font.bold: true }
                        MipoButton { text: qsTr("查看设备状态"); implicitHeight: 30; onClicked: { drawer.routeRequested("agents.overview"); drawer.closeRequested() } }
                    }
                }

                ColumnLayout {
                    visible: !drawer.hasAnyNotification()
                    Layout.fillWidth: true
                    Layout.topMargin: 48
                    spacing: 8
                    Icon { Layout.alignment: Qt.AlignHCenter; name: "bell"; size: 28; color: themeManager.colors.faint; opacity: 0.65 }
                    Label { Layout.alignment: Qt.AlignHCenter; text: qsTr("暂无需要处理的通知"); color: themeManager.colors.muted; font.pixelSize: 13 }
                }
            }
        }

        Label { text: qsTr("通知均来自当前会话的真实接口响应和已加载状态。"); color: themeManager.colors.faint; font.pixelSize: 11; wrapMode: Text.WordWrap; Layout.fillWidth: true }
        }
    }
}
