import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Rectangle {
    id: subBar

    property string activeApp: "memory"
    property string activeRoute: "memory.graph"
    property bool signedIn: false
    property bool guestMode: false
    property bool syncing: false
    property bool syncDiffDetected: false
    property bool floatingMode: false

    signal routeSelected(string route)
    signal bindEmailRequested(string reason)
    signal syncRequested()

    height: floatingMode ? 50 : 40
    color: floatingMode ? themeManager.colors.canvas : themeManager.colors.surface

    readonly property var currentTabs: subBar.resolvedTabsFor(subBar.activeApp)
    readonly property string normalizedActiveRoute: subBar.activeRoute === "admin.apps" ? "admin.market" : subBar.activeRoute

    onActiveAppChanged: tabScroller.contentX = 0

    function tabsFor(app) {
        if (app === "tasks") return [
            {key: "tasks.overview", icon: "grid", label: qsTr("总览"), group: "live"},
            {key: "tasks.running", icon: "sync", label: qsTr("进行中"), group: "live"},
            {key: "tasks.waiting", icon: "warning", label: qsTr("等待处理"), group: "live"},
            {key: "tasks.completed", icon: "checkbox", label: qsTr("已完成"), group: "live"},
            {key: "tasks.branches", icon: "target", label: qsTr("分支雷达"), group: "dev"},
            {key: "tasks.summary", icon: "chart", label: qsTr("开发汇总"), group: "dev"},
            {key: "tasks.history", icon: "history", label: qsTr("任务历史"), group: "archive"},
            {key: "tasks.runs", icon: "list", label: qsTr("执行记录"), group: "archive"}
        ];
        if (app === "agents") return [
            {key: "agents.overview", icon: "grid", label: qsTr("总览"), group: "connect"},
            {key: "agents.mcp", icon: "bolt", label: qsTr("MCP 接入"), group: "connect"},
            {key: "agents.connected", icon: "agent", label: qsTr("设备与 Agent"), group: "connect"},
            {key: "agents.permissions", icon: "shield", label: qsTr("Agent 权限"), group: "security"},
            {key: "agents.rules", icon: "settings", label: qsTr("运行规则"), group: "security"},
            {key: "agents.models", icon: "cube", label: qsTr("模型与提供商"), group: "ops"},
            {key: "agents.logs", icon: "list", label: qsTr("日志与密钥"), group: "ops"},
            {key: "agents.transfer", icon: "download", label: qsTr("数据迁移"), labelKey: "sidebar.transfer", group: "ops"}
        ];
        if (app === "admin") return [
            {key: "admin.orders", icon: "evidence", label: qsTr("收款订单"), group: "data_commerce"},
            {key: "admin.manual_requests", icon: "bell", label: qsTr("发码申请"), group: "data_commerce"},
            {key: "admin.licenses", icon: "key", label: qsTr("授权码记录"), group: "data_commerce"},
            {key: "admin.users", icon: "user", label: qsTr("用户管理"), group: "data_ops"},
            {key: "admin.stats", icon: "chart", label: qsTr("运行统计"), group: "data_ops"},
            {key: "admin.storage", icon: "database", label: qsTr("云空间"), group: "data_ops"},
            {key: "admin.feedback", icon: "warning", label: qsTr("问题报告"), group: "data_ops"},
            {key: "admin.security", icon: "shield", label: qsTr("安全审计"), group: "data_ops"},
            {key: "admin.payment_settings", icon: "globe", label: qsTr("付款设置"), group: "settings"},
            {key: "admin.policies", icon: "settings", label: qsTr("全局策略"), group: "settings"},
            {key: "admin.market", icon: "layers", label: qsTr("应用上架"), group: "settings"},
            {key: "admin.skills", icon: "toolbox", label: qsTr("技能设置"), group: "settings"},
            {key: "admin.app_grants", icon: "lock", label: qsTr("权限设置"), group: "settings"}
        ];
        return [
            {key: "memory.graph", icon: "graph", label: qsTr("记忆图谱"), labelKey: "sidebar.graph", group: "explore"},
            {key: "memory.overview", icon: "grid", label: qsTr("总览"), labelKey: "sidebar.overview", group: "explore"},
            {key: "memory.day", icon: "calendar", label: qsTr("今日"), labelKey: "sidebar.today", group: "explore"},
            {key: "memory.records", icon: "list", label: qsTr("记录"), labelKey: "sidebar.records", group: "content"},
            {key: "memory.tasks", icon: "bolt", label: qsTr("任务记忆"), labelKey: "sidebar.taskMemory", group: "content"},
            {key: "memory.experience", icon: "bulb", label: qsTr("经验"), labelKey: "sidebar.experience", group: "content"},
            {key: "memory.knowledge", icon: "reader", label: qsTr("知识"), labelKey: "sidebar.knowledge", group: "content"},
            {key: "memory.evidence", icon: "evidence", label: qsTr("证据"), labelKey: "sidebar.evidence", group: "content"},
            {key: "memory.review", icon: "warning", label: qsTr("审查"), labelKey: "sidebar.review", group: "governance"},
            {key: "memory.translate", icon: "translate", label: qsTr("待翻译"), labelKey: "sidebar.translate", group: "governance"}
        ];
    }

    function isRouteActive(key) {
        return subBar.normalizedActiveRoute === key;
    }

    function resolvedTabsFor(app) {
        var raw = subBar.tabsFor(app);
        var out = [];
        for (var i = 0; i < raw.length; i++) {
            var it = raw[i];
            var resolved = (it.labelKey && localeManager.catalog[it.labelKey])
                ? localeManager.catalog[it.labelKey]
                : it.label;
            out.push({
                key: it.key,
                icon: it.icon,
                label: resolved,
                group: it.group
            });
        }
        return out;
    }

    Rectangle {
        id: barSurface
        anchors.top: parent.top
        anchors.left: parent.left
        anchors.right: parent.right
        height: 40
        anchors.topMargin: subBar.floatingMode ? 10 : 0
        anchors.leftMargin: subBar.floatingMode ? 10 : 0
        anchors.rightMargin: subBar.floatingMode ? 14 : 0
        radius: subBar.floatingMode ? Math.min(12, themeManager.cardRadius) : 0
        color: themeManager.colors.surface
        border.width: subBar.floatingMode ? themeManager.cardBorderWidth : 0
        border.color: themeManager.colors.border

        Rectangle {
            visible: subBar.floatingMode && themeManager.dark
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.leftMargin: barSurface.radius
            anchors.rightMargin: barSurface.radius
            anchors.topMargin: 1
            height: 1
            color: Qt.rgba(1, 1, 1, 0.08)
        }

        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 14
            anchors.rightMargin: 12
            spacing: 10

        Flickable {
            id: tabScroller
            Layout.fillWidth: true
            Layout.fillHeight: true
            contentWidth: tabStrip.implicitWidth
            contentHeight: height
            clip: true
            flickableDirection: Flickable.HorizontalFlick
            boundsBehavior: Flickable.StopAtBounds

            WheelHandler {
                acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
                onWheel: function(event) {
                    var maxX = Math.max(0, tabScroller.contentWidth - tabScroller.width);
                    if (maxX <= 0) return;
                    var delta = Math.abs(event.angleDelta.x) > 0 ? event.angleDelta.x : event.angleDelta.y;
                    tabScroller.contentX = Math.max(0, Math.min(maxX, tabScroller.contentX - delta * 0.5));
                    event.accepted = true;
                }
            }

            MipoIconTabStrip {
                id: tabStrip
                anchors.verticalCenter: parent.verticalCenter
                items: subBar.currentTabs
                activeKey: subBar.normalizedActiveRoute
                onItemSelected: function(key) { subBar.routeSelected(String(key)); }
            }
        }

        Rectangle {
            Layout.preferredWidth: 1
            Layout.preferredHeight: 18
            color: themeManager.colors.borderSubtle
        }

        RowLayout {
            spacing: 6

            Rectangle {
                id: subBarCloudSyncButton
                objectName: "subBarCloudSyncButton"
                Layout.preferredHeight: 28
                Layout.preferredWidth: cloudSyncPillRow.implicitWidth + 16
                radius: 8
                color: cloudSyncMouse.containsMouse
                    ? themeManager.colors.hover
                    : (subBar.syncDiffDetected ? themeManager.colors.accentSurface : themeManager.colors.surfaceRaised)
                border.width: 1
                border.color: subBar.syncDiffDetected
                    ? themeManager.colors.accentBorder
                    : (cloudSyncMouse.containsMouse ? themeManager.colors.borderStrong : themeManager.colors.borderSubtle)

                RowLayout {
                    id: cloudSyncPillRow
                    anchors.centerIn: parent
                    spacing: 5

                    Icon {
                        name: "sync"
                        size: 12
                        color: subBar.syncDiffDetected
                            ? themeManager.colors.accent
                            : (subBar.signedIn ? themeManager.colors.success : themeManager.colors.muted)
                    }

                    Label {
                        text: subBar.syncing
                            ? qsTr("同步中…")
                            : (subBar.signedIn ? qsTr("云同步已连接") : qsTr("云同步"))
                        color: subBar.syncDiffDetected
                            ? themeManager.colors.accent
                            : (subBar.signedIn ? themeManager.colors.success : themeManager.colors.textSecondary)
                        font.pixelSize: 11
                        font.weight: Font.Medium
                    }

                    Rectangle {
                        visible: subBar.syncDiffDetected && !subBar.syncing
                        Layout.preferredWidth: 6
                        Layout.preferredHeight: 6
                        radius: 3
                        color: themeManager.colors.accent
                    }
                }

                MouseArea {
                    id: cloudSyncMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: subBar.syncRequested()
                }

                ToolTip.visible: cloudSyncMouse.containsMouse
                ToolTip.text: subBar.syncDiffDetected
                    ? qsTr("检测到本地与远端有差异，点击打开同步面板（双向合并 / 备份 / 恢复）")
                    : qsTr("打开数据同步面板（支持官方云同步、WebDAV、自动/手动差异检测）")
                ToolTip.delay: 300
            }

            Rectangle {
                Layout.preferredWidth: 28
                Layout.preferredHeight: 28
                radius: 8
                color: themeToggleMouse.containsMouse ? themeManager.colors.hover : "transparent"
                border.width: themeToggleMouse.containsMouse ? 1 : 0
                border.color: themeManager.colors.border

                Label {
                    anchors.centerIn: parent
                    text: themeManager.dark ? "☀" : "☾"
                    color: (themeManager.dark || themeToggleMouse.containsMouse) ? themeManager.colors.accent : themeManager.colors.muted
                    font.pixelSize: 14
                }

                MouseArea {
                    id: themeToggleMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: themeManager.mode = themeManager.dark ? "light" : "dark"
                }

                ToolTip.visible: themeToggleMouse.containsMouse
                ToolTip.text: themeManager.dark ? qsTr("切换到浅色模式") : qsTr("切换到深色星云模式")
                ToolTip.delay: 300
            }
        }
        }
    }

    Rectangle {
        visible: !subBar.floatingMode
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        height: 1
        color: themeManager.colors.border
    }
}
