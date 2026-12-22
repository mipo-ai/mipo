import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Item {
    id: rail

    property string activeApp: "home"
    property string activePage: "platform.home"
    property string activeEmbeddedAppId: ""
    property bool signedIn: false
    property bool allowAppMarket: false
    property bool allowSkillMarket: true
    property string accountRole: ""
    property int appListRevision: 0
    property int connectedAgentsCount: 0
    property int totalAgentsCount: 5
    property int alertsBadgeCount: 0
    property var installedSubApps: []

    readonly property bool isOfflineEdition: typeof mipoOfflineEdition === "boolean" && mipoOfflineEdition === true
    readonly property bool minimalMode: themeManager.homeLayout === "minimal_rail"
    readonly property bool collapsed: minimalMode || themeManager.sidebarCollapsed

    signal appSelected(string app)
    signal routeSelected(string route)
    signal embeddedAppRequested(var appData)
    signal appearanceSettingsRequested()

    width: collapsed ? 76 : 226

    Behavior on width {
        enabled: !themeManager.reducedMotion
        NumberAnimation { duration: 180; easing.type: Easing.OutCubic }
    }

    function refreshSubApps() {
        var _rev = rail.appListRevision;
        if (typeof appRegistry === "undefined" || !appRegistry || typeof appRegistry.listInstalledApps !== "function") {
            installedSubApps = [];
            return;
        }
        var raw = appRegistry.listInstalledApps() || [];
        var out = [];
        for (var i = 0; i < raw.length; i++) {
            var item = raw[i];
            if (!item || !item.id) continue;
            var id = String(item.id);
            if (id === "mipo.memory" || item.enabled === false) continue;
            out.push(item);
        }
        installedSubApps = out;
    }

    function workspaceItems() {
        var mcpBadge = rail.totalAgentsCount > 0
            ? (String(rail.connectedAgentsCount) + "/" + String(rail.totalAgentsCount))
            : "";
        var taskBadge = rail.alertsBadgeCount > 0 ? String(rail.alertsBadgeCount) : "";
        var list = [
            {key: "home", route: "", icon: "grid", label: qsTr("平台首页"), badge: ""},
            {key: "agents", route: "", icon: "agent", label: qsTr("Agent 与 MCP"), badge: mcpBadge},
            {key: "tasks", route: "tasks.branches", icon: "bolt", label: qsTr("任务与分支雷达"), badge: taskBadge}
        ];
        if (!rail.isOfflineEdition) {
            if (rail.allowSkillMarket || (typeof mipoCapabilities !== "undefined" && mipoCapabilities && mipoCapabilities.isOpenSourceCore)) {
                list.push({key: "skill_market", route: "", icon: "toolbox", label: qsTr("技能市场"), badge: ""});
            }
            if (typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasPluginSystem !== false) {
                list.push({key: "plugins", route: "plugins.center", icon: "cube", label: qsTr("插件中心"), badge: ""});
            }
            if ((typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasOfficialMarket) && rail.allowAppMarket) {
                list.push({key: "market", route: "", icon: "layers", label: qsTr("应用市场"), badge: ""});
            }
            if (typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasAutomationSuite !== false) {
                list.push({key: "automation", route: "automation.approvals", icon: "sparkles", label: qsTr("自动化审批"), badge: ""});
            }
            if ((typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasAdminConsole) && rail.signedIn && rail.accountRole === "admin") {
                list.push({key: "admin", route: "", icon: "shield", label: qsTr("后台管理"), badge: ""});
            }
        }
        return list;
    }

    function subAppGrad(app) {
        var id = String((app && app.id) || "").toLowerCase();
        if (id.indexOf("browser") >= 0 || id.indexOf("chromium") >= 0) return {start: "#38BDF8", end: "#2563EB"};
        if (id.indexOf("openide") >= 0) return {start: "#818CF8", end: "#4F46E5"};
        if (id.indexOf("devproxy") >= 0) return {start: "#34D399", end: "#059669"};
        if (id.indexOf("remote") >= 0) return {start: "#A855F7", end: "#6366F1"};
        if (id.indexOf("mindmap") >= 0) return {start: "#FB7185", end: "#E11D48"};
        if (id.indexOf("design") >= 0) return {start: "#F472B6", end: "#DB2777"};
        if (id.indexOf("netcatty") >= 0) return {start: "#22D3EE", end: "#0284C7"};
        if (id.indexOf("devstack") >= 0) return {start: "#2DD4BF", end: "#0D9488"};
        if (id.indexOf("openstore") >= 0) return {start: "#818CF8", end: "#4F46E5"};
        if (id.indexOf("streamtv") >= 0) return {start: "#FB7185", end: "#E11D48"};
        var direct = themeManager.dark ? (app && app.brandColorDark) : (app && app.brandColor);
        var base = (direct && String(direct).length > 0) ? String(direct) : themeManager.colors.accent;
        return {start: base, end: Qt.darker(base, 1.25)};
    }

    function subAppIconName(app) {
        var id = String((app && app.id) || "").toLowerCase();
        if (id.indexOf("browser") >= 0 || id.indexOf("chromium") >= 0) return "globe";
        if (id.indexOf("openide") >= 0) return "layers";
        if (id.indexOf("devproxy") >= 0 || id.indexOf("sniffer") >= 0) return "sync";
        if (id.indexOf("remote") >= 0) return "window";
        if (id.indexOf("mindmap") >= 0) return "graph";
        if (id.indexOf("design") >= 0 || id.indexOf("photo") >= 0 || id.indexOf("solidcraft") >= 0) return "cube";
        if (id.indexOf("loadtest") >= 0 || id.indexOf("emulator") >= 0) return "bolt";
        if (id.indexOf("appguard") >= 0) return "shield";
        if (id.indexOf("devstack") >= 0) return "layers";
        if (id.indexOf("openstore") >= 0) return "toolbox";
        if (id.indexOf("streamtv") >= 0) return "window";
        return "toolbox";
    }

    function isSubAppRunning(app) {
        if (!app || !app.id) return false;
        var id = String(app.id);
        if (rail.activeApp === "embedded" && rail.activeEmbeddedAppId === id) return true;
        if (typeof appRegistry !== "undefined" && appRegistry && typeof appRegistry.isAppRunning === "function") {
            return Boolean(appRegistry.isAppRunning(id));
        }
        return false;
    }

    Component.onCompleted: refreshSubApps()
    onAppListRevisionChanged: refreshSubApps()

    Connections {
        target: typeof appRegistry !== "undefined" ? appRegistry : null
        ignoreUnknownSignals: true
        function onAppsChanged() { rail.refreshSubApps(); }
        function onRunningAppsChanged() { rail.refreshSubApps(); }
    }

    readonly property var st: themeManager.styleTokens || ({})
    readonly property bool floatingSidebar: st.floatingSidebar !== undefined ? Boolean(st.floatingSidebar) : true
    readonly property int railItemRadius: st.buttonStyle === "pill" ? 18 : (st.buttonStyle === "brutalist" ? 3 : themeManager.buttonRadius)

    Rectangle {
        anchors.fill: parent
        color: themeManager.colors.canvas
    }

    // Floating Rounded Glass Rail OR Flush Docked Rail (switches dynamically by styleTokens.floatingSidebar)
    Rectangle {
        id: floatingGlassPanel
        anchors.fill: parent
        anchors.leftMargin: rail.floatingSidebar ? 10 : 0
        anchors.topMargin: rail.floatingSidebar ? 10 : 0
        anchors.bottomMargin: rail.floatingSidebar ? 10 : 0
        anchors.rightMargin: rail.floatingSidebar ? 4 : 0
        radius: rail.floatingSidebar ? themeManager.cardRadius : 0
        color: themeManager.colors.sidebar
        border.width: rail.floatingSidebar ? themeManager.cardBorderWidth : 0
        border.color: themeManager.colors.border

        // Right structural divider when docked flush
        Rectangle {
            visible: !rail.floatingSidebar
            anchors.top: parent.top
            anchors.bottom: parent.bottom
            anchors.right: parent.right
            width: themeManager.stylePreset === "swiss" ? 2 : 1
            color: themeManager.colors.border
        }

        // Top Specular / Jade Gold Highlight Hairline
        Rectangle {
            visible: rail.floatingSidebar && (themeManager.dark || st.cardTopRimMode === "gold")
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.leftMargin: floatingGlassPanel.radius
            anchors.rightMargin: floatingGlassPanel.radius
            anchors.topMargin: 1
            height: 1
            color: st.cardTopRimMode === "gold" ? Qt.rgba(0.886, 0.722, 0.420, 0.45) : Qt.rgba(1, 1, 1, 0.10)
        }

        ColumnLayout {
            anchors.fill: parent
            anchors.margins: 10
            spacing: 8

            Label {
                visible: !rail.collapsed
                Layout.fillWidth: true
                Layout.leftMargin: 8
                Layout.topMargin: 4
                text: qsTr("工作台")
                color: themeManager.colors.faint
                font.pixelSize: 11
                font.weight: Font.DemiBold
            }

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 4

                Repeater {
                    model: rail.workspaceItems()
                    delegate: Rectangle {
                        id: wsItem
                        required property var modelData
                        readonly property bool selected: rail.activeApp === modelData.key

                        Layout.fillWidth: true
                        implicitHeight: 36
                        radius: rail.railItemRadius
                        color: selected
                            ? themeManager.colors.accentSurface
                            : (wsMouse.containsMouse ? themeManager.colors.hover : "transparent")
                        border.width: selected ? (themeManager.stylePreset === "swiss" ? 1.5 : 1) : 0
                        border.color: themeManager.stylePreset === "swiss" ? themeManager.colors.border : Qt.alpha(themeManager.colors.accent, 0.45)

                        Rectangle {
                            visible: wsItem.selected && !rail.collapsed
                            anchors.left: parent.left
                            anchors.verticalCenter: parent.verticalCenter
                            anchors.leftMargin: 2
                            width: themeManager.stylePreset === "swiss" ? 4 : 3
                            height: 18
                            radius: themeManager.stylePreset === "swiss" ? 0 : 1.5
                            color: themeManager.colors.accent
                        }

                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: rail.collapsed ? 0 : 10
                            anchors.rightMargin: rail.collapsed ? 0 : 10
                            spacing: 9

                            Item {
                                Layout.fillWidth: rail.collapsed
                                Layout.preferredWidth: rail.collapsed ? 0 : 16
                                Layout.preferredHeight: 16
                                Icon {
                                    anchors.centerIn: parent
                                    name: wsItem.modelData.icon
                                    size: 15
                                    color: wsItem.selected ? themeManager.colors.accent : themeManager.colors.muted
                                }
                            }

                            Label {
                                visible: !rail.collapsed
                                Layout.fillWidth: true
                                text: wsItem.modelData.label
                                color: wsItem.selected ? themeManager.colors.text : themeManager.colors.textSecondary
                                font.pixelSize: 13
                                font.weight: wsItem.selected ? Font.DemiBold : Font.Medium
                                elide: Text.ElideRight
                            }

                            Label {
                                visible: !rail.collapsed && String(wsItem.modelData.badge || "").length > 0
                                text: String(wsItem.modelData.badge || "")
                                color: wsItem.selected ? themeManager.colors.accentText : themeManager.colors.faint
                                font.pixelSize: 11
                                font.weight: Font.Medium
                            }
                        }

                        MouseArea {
                            id: wsMouse
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: {
                                if (wsItem.modelData.key === "tasks" && rail.activeApp !== "tasks") {
                                    rail.appSelected("tasks");
                                } else {
                                    rail.appSelected(wsItem.modelData.key);
                                }
                            }
                        }

                        ToolTip.visible: rail.collapsed && wsMouse.containsMouse
                        ToolTip.text: wsItem.modelData.label
                        ToolTip.delay: 250
                    }
                }
            }

            Rectangle {
                Layout.fillWidth: true
                Layout.topMargin: 4
                Layout.bottomMargin: 2
                height: 1
                color: themeManager.colors.borderSubtle
            }

            RowLayout {
                visible: !rail.collapsed
                Layout.fillWidth: true
                Layout.leftMargin: 8
                Layout.rightMargin: 4

                Label {
                    Layout.fillWidth: true
                    text: qsTr("我的子应用")
                    color: themeManager.colors.faint
                    font.pixelSize: 11
                    font.weight: Font.DemiBold
                }

                MipoIconButton {
                    visible: !rail.isOfflineEdition && rail.allowAppMarket
                    implicitWidth: 22
                    implicitHeight: 22
                    cornerRadius: 6
                    iconName: "plus"
                    iconSize: 12
                    accessibleLabel: qsTr("安装更多子应用")
                    ToolTip.visible: hovered
                    ToolTip.text: qsTr("打开应用市场安装更多子应用")
                    ToolTip.delay: 300
                    onClicked: rail.appSelected("market")
                }
            }

            // Built-in AI Memory + Installed Sub-Apps
            Flickable {
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                contentHeight: subListCol.implicitHeight
                boundsBehavior: Flickable.StopAtBounds

                ColumnLayout {
                    id: subListCol
                    width: parent.width
                    spacing: 4

                    // Built-in Core Sub-App: AI 记忆
                    Rectangle {
                        id: memRow
                        readonly property bool selected: rail.activeApp === "memory"

                        Layout.fillWidth: true
                        implicitHeight: 38
                        radius: rail.railItemRadius
                        color: selected
                            ? themeManager.colors.accentSurface
                            : (memRowMouse.containsMouse ? themeManager.colors.hover : "transparent")
                        border.width: selected ? (themeManager.stylePreset === "swiss" ? 1.5 : 1) : 0
                        border.color: themeManager.stylePreset === "swiss" ? themeManager.colors.border : Qt.alpha(themeManager.colors.accent, 0.45)

                        Rectangle {
                            visible: memRow.selected && !rail.collapsed
                            anchors.left: parent.left
                            anchors.verticalCenter: parent.verticalCenter
                            anchors.leftMargin: 2
                            width: themeManager.stylePreset === "swiss" ? 4 : 3
                            height: 18
                            radius: themeManager.stylePreset === "swiss" ? 0 : 1.5
                            color: themeManager.colors.accent
                        }

                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: rail.collapsed ? 0 : 8
                            anchors.rightMargin: rail.collapsed ? 0 : 8
                            spacing: 9

                            Item {
                                Layout.fillWidth: rail.collapsed
                                Layout.preferredWidth: rail.collapsed ? 0 : 22
                                Layout.preferredHeight: 22
                                Rectangle {
                                    anchors.centerIn: parent
                                    width: 22
                                    height: 22
                                    radius: 6
                                    border.width: 1
                                    border.color: Qt.rgba(1, 1, 1, 0.18)
                                    gradient: Gradient {
                                        GradientStop { position: 0.0; color: "#FF8A2B" }
                                        GradientStop { position: 1.0; color: "#FF3B6B" }
                                    }
                                    Icon {
                                        anchors.centerIn: parent
                                        name: "mark"
                                        size: 12
                                        color: "#FFFFFF"
                                    }
                                }
                            }

                            Label {
                                visible: !rail.collapsed
                                Layout.fillWidth: true
                                text: qsTr("AI 记忆")
                                color: memRow.selected ? themeManager.colors.text : themeManager.colors.textSecondary
                                font.pixelSize: 13
                                font.weight: Font.DemiBold
                                elide: Text.ElideRight
                            }

                            MipoBadge {
                                visible: !rail.collapsed
                                text: qsTr("自带")
                                tone: "warning"
                                compact: true
                            }
                        }

                        MouseArea {
                            id: memRowMouse
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: rail.appSelected("memory")
                        }

                        ToolTip.visible: rail.collapsed && memRowMouse.containsMouse
                        ToolTip.text: qsTr("AI 记忆（自带子应用）")
                        ToolTip.delay: 250
                    }

                    // Installed Sub-Apps
                    Repeater {
                        model: rail.installedSubApps
                        delegate: Rectangle {
                            id: subRow
                            required property var modelData
                            readonly property string subId: String((modelData && modelData.id) || "")
                            readonly property string subName: String((modelData && (modelData.name || modelData.id)) || "")
                            readonly property bool selected: rail.activeApp === "embedded" && rail.activeEmbeddedAppId === subId
                            readonly property bool running: rail.isSubAppRunning(modelData)
                            readonly property var gColors: rail.subAppGrad(modelData)

                            Layout.fillWidth: true
                            implicitHeight: 36
                            radius: themeManager.buttonRadius
                            color: selected
                                ? themeManager.colors.accentSurface
                                : (subRowMouse.containsMouse ? themeManager.colors.hover : "transparent")
                            border.width: selected ? 1 : 0
                            border.color: Qt.alpha(themeManager.colors.accent, 0.45)

                            Rectangle {
                                visible: subRow.selected && !rail.collapsed
                                anchors.left: parent.left
                                anchors.verticalCenter: parent.verticalCenter
                                anchors.leftMargin: 2
                                width: 3
                                height: 18
                                radius: 1.5
                                color: themeManager.colors.accent
                            }

                            RowLayout {
                                anchors.fill: parent
                                anchors.leftMargin: rail.collapsed ? 0 : 8
                                anchors.rightMargin: rail.collapsed ? 0 : 8
                                spacing: 9

                                Item {
                                    Layout.fillWidth: rail.collapsed
                                    Layout.preferredWidth: rail.collapsed ? 0 : 22
                                    Layout.preferredHeight: 22
                                    Rectangle {
                                        anchors.centerIn: parent
                                        width: 22
                                        height: 22
                                        radius: 6
                                        border.width: 1
                                        border.color: Qt.rgba(1, 1, 1, 0.18)
                                        gradient: Gradient {
                                            GradientStop { position: 0.0; color: subRow.gColors.start }
                                            GradientStop { position: 1.0; color: subRow.gColors.end }
                                        }
                                        Icon {
                                            anchors.centerIn: parent
                                            name: rail.subAppIconName(subRow.modelData)
                                            size: 12
                                            color: "#FFFFFF"
                                        }
                                    }
                                }

                                Label {
                                    visible: !rail.collapsed
                                    Layout.fillWidth: true
                                    text: subRow.subName
                                    color: subRow.selected ? themeManager.colors.text : themeManager.colors.textSecondary
                                    font.pixelSize: 13
                                    font.weight: subRow.selected ? Font.DemiBold : Font.Normal
                                    elide: Text.ElideRight
                                }

                                Rectangle {
                                    visible: !rail.collapsed && subRow.running
                                    width: 6
                                    height: 6
                                    radius: 3
                                    color: themeManager.colors.success
                                }
                            }

                            MouseArea {
                                id: subRowMouse
                                anchors.fill: parent
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                onClicked: rail.embeddedAppRequested(subRow.modelData)
                            }

                            ToolTip.visible: rail.collapsed && subRowMouse.containsMouse
                            ToolTip.text: subRow.subName
                            ToolTip.delay: 250
                        }
                    }
                }
            }

            Rectangle {
                Layout.fillWidth: true
                height: 1
                color: themeManager.colors.borderSubtle
            }

            // Bottom Footer: System Settings + Collapse Toggle
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 4

                Rectangle {
                    id: settingsBtn
                    readonly property bool selected: rail.activePage === "settings"
                    Layout.fillWidth: true
                    implicitHeight: 34
                    radius: rail.railItemRadius
                    color: selected
                        ? themeManager.colors.accentSurfaceStrong
                        : (settingsBtnMouse.containsMouse ? themeManager.colors.hover : "transparent")
                    border.width: selected ? 1 : 0
                    border.color: themeManager.colors.accentBorder

                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: rail.collapsed ? 0 : 10
                        anchors.rightMargin: rail.collapsed ? 0 : 10
                        spacing: 9

                        Item {
                            Layout.fillWidth: rail.collapsed
                            Layout.preferredWidth: rail.collapsed ? 0 : 16
                            Layout.preferredHeight: 16
                            Icon {
                                anchors.centerIn: parent
                                name: "settings"
                                size: 15
                                color: settingsBtn.selected ? themeManager.colors.accent : themeManager.colors.muted
                            }
                        }

                        Label {
                            visible: !rail.collapsed
                            Layout.fillWidth: true
                            text: qsTr("系统设置")
                            color: settingsBtn.selected ? themeManager.colors.text : themeManager.colors.textSecondary
                            font.pixelSize: 13
                            font.weight: settingsBtn.selected ? Font.DemiBold : Font.Medium
                            elide: Text.ElideRight
                        }
                    }

                    MouseArea {
                        id: settingsBtnMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: rail.appearanceSettingsRequested()
                    }

                    ToolTip.visible: rail.collapsed && settingsBtnMouse.containsMouse
                    ToolTip.text: qsTr("系统设置（外观风格与平台布局）")
                    ToolTip.delay: 250
                }

                Rectangle {
                    visible: !rail.minimalMode
                    Layout.fillWidth: true
                    implicitHeight: 30
                    radius: rail.railItemRadius
                    color: collapseMouse.containsMouse ? themeManager.colors.hover : "transparent"

                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: rail.collapsed ? 0 : 10
                        anchors.rightMargin: rail.collapsed ? 0 : 10
                        spacing: 9

                        Item {
                            Layout.fillWidth: rail.collapsed
                            Layout.preferredWidth: rail.collapsed ? 0 : 16
                            Layout.preferredHeight: 16
                            Icon {
                                anchors.centerIn: parent
                                name: "chevron-right"
                                size: 13
                                rotation: rail.collapsed ? 0 : 180
                                color: themeManager.colors.muted
                            }
                        }

                        Label {
                            visible: !rail.collapsed
                            Layout.fillWidth: true
                            text: rail.collapsed ? qsTr("展开侧栏") : qsTr("收起侧栏")
                            color: themeManager.colors.muted
                            font.pixelSize: 12
                            elide: Text.ElideRight
                        }
                    }

                    MouseArea {
                        id: collapseMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: themeManager.sidebarCollapsed = !themeManager.sidebarCollapsed
                    }

                    ToolTip.visible: rail.collapsed && collapseMouse.containsMouse
                    ToolTip.text: qsTr("展开左侧导航栏")
                    ToolTip.delay: 250
                }
            }
        }
    }
}
