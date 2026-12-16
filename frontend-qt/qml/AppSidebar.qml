import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Rectangle {
    id: sidebar

    property string activeApp: "memory"
    property string activeRoute: "memory.overview"
    property bool signedIn: false
    property bool guestMode: false
    signal routeSelected(string route)
    signal bindEmailRequested(string reason)

    width: Math.max(188, Math.min(212, parent ? parent.width * 0.145 : 200))
    color: themeManager.colors.sidebar

    // Clean single right hairline divider
    Rectangle {
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        anchors.right: parent.right
        width: 1
        color: themeManager.colors.border
    }

    function appTitle(app) {
        if (app === "tasks") return localeManager.catalog["nav.tasks"] || qsTr("任务中心");
        if (app === "agents") return localeManager.catalog["nav.agents"] || qsTr("Agent 管理");
        if (app === "admin") return qsTr("后台管理");
        return localeManager.catalog["sidebar.memoryCenter"] || qsTr("记忆中心");
    }

    function appSubtitle(app) {
        if (app === "tasks") return localeManager.catalog["sidebar.tasksSubtitle"] || qsTr("执行与回执");
        if (app === "agents") return localeManager.catalog["sidebar.agentsSubtitle"] || qsTr("连接与权限");
        if (app === "admin") return qsTr("市场、用户与运行统计");
        return qsTr("沉淀与复用");
    }

    function menuFor(app) {
        if (app === "tasks") return [
            {key: "tasks.overview", icon: "chart", label: qsTr("总览")},
            {key: "tasks.running", icon: "sync", label: qsTr("进行中")},
            {key: "tasks.waiting", icon: "warning", label: qsTr("等待处理")},
            {key: "tasks.completed", icon: "checkbox", label: qsTr("已完成")},
            {key: "tasks.history", icon: "history", label: qsTr("任务历史")},
            {key: "tasks.runs", icon: "evidence", label: qsTr("执行记录")},
            {key: "tasks.branches", icon: "target", label: qsTr("分支雷达")},
            {key: "tasks.summary", icon: "chart", label: qsTr("开发汇总")}
        ];
        if (app === "agents") return [
            {key: "agents.overview", icon: "grid", label: qsTr("总览")},
            {key: "agents.mcp", icon: "bolt", label: qsTr("MCP 接入")},
            {key: "agents.connected", icon: "agent", label: qsTr("设备与 Agent")},
            {key: "agents.permissions", icon: "shield", label: qsTr("Agent 权限")},
            {key: "agents.rules", icon: "settings", label: qsTr("运行规则")},
            {key: "agents.models", icon: "cube", label: qsTr("模型与提供商")},
            {key: "agents.logs", icon: "list", label: qsTr("日志与密钥")},
            {key: "agents.transfer", icon: "download", label: qsTr("数据迁移"), labelKey: "sidebar.transfer"}
        ];
        if (app === "admin") return [
            {key: "admin.orders", icon: "evidence", label: qsTr("收款订单")},
            {key: "admin.manual_requests", icon: "bell", label: qsTr("发码申请")},
            {key: "admin.licenses", icon: "key", label: qsTr("授权码记录")},
            {key: "admin.users", icon: "user", label: qsTr("用户管理")},
            {key: "admin.stats", icon: "chart", label: qsTr("运行统计")},
            {key: "admin.storage", icon: "database", label: qsTr("云空间")},
            {key: "admin.feedback", icon: "warning", label: qsTr("问题报告")},
            {key: "admin.security", icon: "shield", label: qsTr("安全审计")},
            {key: "admin.payment_settings", icon: "globe", label: qsTr("付款设置")},
            {key: "admin.policies", icon: "settings", label: qsTr("全局策略")},
            {key: "admin.market", icon: "layers", label: qsTr("应用上架")},
            {key: "admin.subapps", icon: "cube", label: qsTr("子应用定价")},
            {key: "admin.skills", icon: "toolbox", label: qsTr("技能设置")},
            {key: "admin.app_grants", icon: "lock", label: qsTr("权限设置")}
        ];
        return [
            {key: "memory.graph", icon: "chart", label: qsTr("记忆图谱"), labelKey: "sidebar.graph"},
            {key: "memory.day", icon: "history", label: qsTr("今日"), labelKey: "sidebar.today"},
            {key: "memory.records", icon: "reader", label: qsTr("记录"), labelKey: "sidebar.records"},
            {key: "memory.tasks", icon: "bolt", label: qsTr("任务记忆"), labelKey: "sidebar.taskMemory"},
            {key: "memory.experience", icon: "history", label: qsTr("经验"), labelKey: "sidebar.experience"},
            {key: "memory.knowledge", icon: "reader", label: qsTr("知识"), labelKey: "sidebar.knowledge"},
            {key: "memory.evidence", icon: "evidence", label: qsTr("证据"), labelKey: "sidebar.evidence"},
            {key: "memory.review", icon: "warning", label: qsTr("审查"), labelKey: "sidebar.review"},
            {key: "memory.translate", icon: "reader", label: qsTr("待翻译"), labelKey: "sidebar.translate"}
        ];
    }

    function appHomeRoute(app) {
        if (app === "tasks") return "tasks.overview";
        if (app === "agents") return "agents.overview";
        if (app === "admin") return "admin.orders";
        return "memory.overview";
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.topMargin: 14
        anchors.bottomMargin: 14
        spacing: 0

        // Module Home Header (clean borderless cosmic style)
        Rectangle {
            id: homeCard
            readonly property bool isHomeActive: sidebar.activeRoute === sidebar.appHomeRoute(sidebar.activeApp)
            Layout.fillWidth: true
            Layout.leftMargin: 10
            Layout.rightMargin: 11
            Layout.preferredHeight: 52
            radius: 12
            color: homeCard.isHomeActive
                ? themeManager.colors.accentSurface
                : (homeMouse.containsMouse ? themeManager.colors.hover : "transparent")
            border.width: homeCard.isHomeActive ? 1 : 0
            border.color: homeCard.isHomeActive ? themeManager.colors.accentBorder : "transparent"

            Behavior on color {
                enabled: !themeManager.reducedMotion
                ColorAnimation { duration: 140 }
            }

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 10
                anchors.rightMargin: 10
                spacing: 10

                Rectangle {
                    Layout.preferredWidth: 34
                    Layout.preferredHeight: 34
                    radius: 10
                    color: homeCard.isHomeActive ? themeManager.colors.accentSurfaceStrong : themeManager.colors.surfaceRaised
                    border.color: homeCard.isHomeActive ? themeManager.colors.accentBorder : themeManager.colors.border
                    border.width: 1
                    Icon {
                        anchors.centerIn: parent
                        name: sidebar.activeApp === "admin" ? "shield" : (sidebar.activeApp === "agents" ? "agent" : (sidebar.activeApp === "tasks" ? "bolt" : "database"))
                        size: 17
                        color: homeCard.isHomeActive ? themeManager.colors.accent : themeManager.colors.textSecondary
                    }
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 1
                    Label {
                        text: sidebar.appTitle(sidebar.activeApp)
                        color: themeManager.colors.text
                        font.pixelSize: 15
                        font.bold: true
                        elide: Text.ElideRight
                        Layout.fillWidth: true
                    }
                    Label {
                        text: sidebar.appSubtitle(sidebar.activeApp)
                        color: themeManager.colors.muted
                        font.pixelSize: 11
                        Layout.fillWidth: true
                    }
                }

                Icon {
                    visible: sidebar.activeRoute === sidebar.appHomeRoute(sidebar.activeApp)
                    name: "chevron-right"
                    size: 12
                    color: themeManager.colors.accent
                }
            }

            MouseArea {
                id: homeMouse
                anchors.fill: parent
                hoverEnabled: true
                cursorShape: Qt.PointingHandCursor
                onClicked: sidebar.routeSelected(sidebar.appHomeRoute(sidebar.activeApp))
            }
        }

        Rectangle {
            Layout.fillWidth: true
            Layout.leftMargin: 14
            Layout.rightMargin: 14
            Layout.topMargin: 8
            Layout.bottomMargin: 8
            Layout.preferredHeight: 1
            color: themeManager.colors.borderSubtle
        }

        ScrollView {
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            contentWidth: availableWidth
            ScrollBar.vertical.policy: ScrollBar.AsNeeded

            ColumnLayout {
                width: sidebar.width - 1
                spacing: 3

                Repeater {
                    model: sidebar.menuFor(sidebar.activeApp)
                    delegate: Rectangle {
                        id: navItem
                        required property var modelData
                        readonly property bool isCurrent: sidebar.activeRoute === navItem.modelData.key
                        Layout.fillWidth: true
                        Layout.leftMargin: 10
                        Layout.rightMargin: 10
                        Layout.preferredHeight: 38
                        radius: 10
                        color: isCurrent
                            ? Qt.alpha(themeManager.colors.accent, themeManager.dark ? 0.16 : 0.14)
                            : (routeMouse.containsMouse ? themeManager.colors.hover : "transparent")
                        border.width: isCurrent ? 1 : 0
                        border.color: isCurrent ? themeManager.colors.accentBorder : "transparent"

                        Behavior on color {
                            enabled: !themeManager.reducedMotion
                            ColorAnimation { duration: 120 }
                        }

                        // Golden left accent bar on active route
                        Rectangle {
                            visible: navItem.isCurrent
                            anchors.left: parent.left
                            anchors.verticalCenter: parent.verticalCenter
                            anchors.leftMargin: 4
                            width: 3
                            height: 18
                            radius: 2
                            color: themeManager.colors.accent
                        }

                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: 14
                            anchors.rightMargin: 10
                            spacing: 10
                            Icon {
                                name: navItem.modelData.icon
                                size: 15
                                color: navItem.isCurrent
                                    ? themeManager.colors.accent
                                    : (routeMouse.containsMouse ? themeManager.colors.text : themeManager.colors.muted)
                            }
                            Label {
                                text: localeManager.catalog[navItem.modelData.labelKey] || navItem.modelData.label
                                color: navItem.isCurrent
                                    ? themeManager.colors.accentText
                                    : (routeMouse.containsMouse ? themeManager.colors.text : themeManager.colors.textSecondary)
                                font.pixelSize: 13
                                font.weight: navItem.isCurrent ? Font.DemiBold : Font.Normal
                                Layout.fillWidth: true
                                elide: Text.ElideRight
                            }
                            Icon {
                                visible: navItem.isCurrent
                                name: "chevron-right"
                                size: 11
                                color: themeManager.colors.accent
                            }
                        }

                        MouseArea {
                            id: routeMouse
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: sidebar.routeSelected(navItem.modelData.key)
                        }
                    }
                }
            }
        }

        // Bottom Connection Status + 1-Click Theme Switcher
        ColumnLayout {
            Layout.fillWidth: true
            Layout.leftMargin: 14
            Layout.rightMargin: 12
            Layout.topMargin: 8
            spacing: 8

            Rectangle {
                Layout.fillWidth: true
                Layout.preferredHeight: 1
                color: themeManager.colors.borderSubtle
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                Icon {
                    name: "sync"
                    size: 14
                    color: sidebar.signedIn ? themeManager.colors.success : themeManager.colors.faint
                }
                Label {
                    text: sidebar.signedIn ? qsTr("云同步已连接") : qsTr("本地模式")
                    color: sidebar.signedIn ? themeManager.colors.success : themeManager.colors.muted
                    font.pixelSize: 12
                    font.weight: Font.Medium
                    Layout.fillWidth: true
                    elide: Text.ElideRight
                }
                // Quick Dark / Light cosmic theme switch (matching bottom-left sun toggle)
                Rectangle {
                    Layout.preferredWidth: 30
                    Layout.preferredHeight: 30
                    radius: 9
                    color: themeToggleMouse.containsMouse ? themeManager.colors.hover : "transparent"
                    border.width: themeToggleMouse.containsMouse ? 1 : 0
                    border.color: themeManager.colors.border
                    Label {
                        anchors.centerIn: parent
                        text: themeManager.dark ? "☀" : "☾"
                        color: (themeManager.dark || themeToggleMouse.containsMouse) ? themeManager.colors.accent : themeManager.colors.muted
                        font.pixelSize: 15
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
}
