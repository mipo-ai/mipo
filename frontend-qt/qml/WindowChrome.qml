import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Window 6.8
import QtQuick.Effects
import "LocaleStrings.js" as Strings

Rectangle {
    id: chrome

    property string activeApp: "memory"
    property string activePage: "memory.graph"
    property var activeEmbeddedApp: null
    property var returnEmbeddedApp: null
    property bool signedIn: false
    property bool guestMode: false
    property bool accountMenuOpen: false
    property bool deviceBound: false
    property string connectionState: "none"
    property string avatar: "person"
    property string displayName: ""
    property string username: ""
    property string email: ""
    property bool hasAlerts: false
    property int updateBadgeCount: 0
    property string mainUpdateLatestVersion: ""
    property bool mainUpdateReady: false
    property bool mainUpdateInProgress: false
    property int mainUpdateProgress: 0
    readonly property bool bellHasUpdatePill: updateBadgeCount > 0 || mainUpdateInProgress
    property bool pageLoading: false
    property bool adminMode: false
    property bool allowAppMarket: true
    property bool appMarketLicensed: false
    property bool proIncludesPaidSubapps: true
    property var catalogBillingById: ({})
    property var unlockedSubApps: []
    property bool allowSkillMarket: true
    property string accountRole: ""
    property bool entryGate: false
    property bool standaloneMode: false
    property bool aiZoneOpen: false
    property bool aiZoneActive: false
    property bool aiZonePaused: false
    property bool aiZoneStopped: false
    property bool aiZoneWorking: false
    property bool aiZoneFullScreen: false
    property bool hasInstalledSubApps: false
    property var pluginRegistryState: ({})
    readonly property var activeTopbarPills: {
        var raw = (pluginRegistryState && pluginRegistryState.activeSlots) || [];
        var out = [];
        for (var i = 0; i < raw.length; i++) {
            var s = raw[i];
            if (s && String(s.slot || "") === "topbar.status_pill") {
                out.push(s);
                if (out.length >= 1) break;
            }
        }
        return out;
    }
    signal pluginSlotTriggered(var slot)
    property bool macOS: Qt.platform.os === "osx"
    readonly property bool isOfflineEdition: typeof mipoOfflineEdition === "boolean" && mipoOfflineEdition === true
    property string searchPlaceholder: qsTr("搜索记忆...")
    property alias searchText: searchField.text
    property var catalog: localeManager.catalog
    readonly property bool focusedAppMode: !entryGate && standaloneMode
    readonly property bool aiZoneHeaderMode: !entryGate && aiZoneOpen
    readonly property bool embeddedInAppMode: !entryGate && !standaloneMode && activeApp === "embedded" && activeEmbeddedApp !== null
    readonly property bool isEmbeddedOpenIde: embeddedInAppMode && (
        Boolean(activeEmbeddedApp.multiWindow === true || (activeEmbeddedApp.runtimeConfig && activeEmbeddedApp.runtimeConfig.multiWindow === true))
        || String(activeEmbeddedApp.id || "") === "mipo.openide"
    )
    readonly property bool focusedSectionMode: false
    readonly property bool platformNavVisible: !entryGate && !focusedAppMode
    readonly property var platformSections: {
        var list = [
            {key: "home", icon: "grid", label: qsTr("平台首页"), objectName: "topBarModule_home"},
            {key: "memory", icon: "database", label: chrome.tr("nav.memory", "AI 记忆"), objectName: "topBarModule_memory"},
            {key: "tasks", icon: "bolt", label: chrome.tr("nav.tasks", "自动化任务"), objectName: "topBarModule_tasks"},
            {key: "agents", icon: "agent", label: chrome.tr("nav.agents", "Agent 管理"), objectName: "topBarModule_agents"}
        ];
        if (!chrome.isOfflineEdition) {
            if (chrome.allowSkillMarket || (typeof mipoCapabilities !== "undefined" && mipoCapabilities && mipoCapabilities.isOpenSourceCore)) {
                list.push({key: "skill_market", icon: "toolbox", label: chrome.tr("nav.skillMarket", "技能市场"), objectName: "topBarModule_skill_market"});
            }
            if (typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasPluginSystem !== false) {
                list.push({key: "plugins", icon: "cube", label: qsTr("插件中心"), objectName: "topBarModule_plugins"});
            }
            if ((typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasOfficialMarket) && chrome.allowAppMarket) {
                list.push({key: "market", icon: "layers", label: chrome.tr("nav.market", "应用市场"), objectName: "topBarModule_market"});
            }
            if (typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasAutomationSuite !== false) {
                list.push({key: "automation", icon: "sparkles", label: qsTr("自动化审批"), objectName: "topBarModule_automation"});
            }
            if ((typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasAdminConsole) && chrome.signedIn && chrome.accountRole === "admin") {
                list.push({key: "admin", icon: "shield", label: qsTr("后台管理"), objectName: "topBarModule_admin"});
            }
        }
        return list;
    }
    readonly property bool popupOpen: appLauncher.visible || focusedShortcutPopup.visible || standaloneCloseActionPopup.visible || openIdeWindowsPopup.visible
    readonly property real avatarCenterX: {
        if (rightUtilityRow.visible && accountButton.width > 0) {
            return chromeLayout.x + rightUtilityRow.x + accountButton.x + accountButton.width * 0.5;
        }
        return chrome.width - (chrome.macOS ? 26 : (windowsControls.width + 22));
    }
    readonly property real bellCenterX: {
        if (rightUtilityRow.visible && notificationButton.width > 0) {
            return chromeLayout.x + rightUtilityRow.x + notificationButton.x + notificationButton.width * 0.5;
        }
        return Math.max(40, avatarCenterX - 34);
    }

    function focusedSectionMeta() {
        switch (activeApp) {
        case "home":
            return {title: qsTr("平台首页"), icon: "grid", badge: qsTr("工作台与子应用"), refreshLabel: qsTr("刷新平台首页")};
        case "memory":
            return {title: chrome.tr("nav.memory", "AI 记忆"), icon: "database", badge: qsTr("3D 星云图谱与长期记忆"), refreshLabel: qsTr("刷新 AI 记忆")};
        case "tasks":
            return {title: chrome.tr("nav.tasks", "自动化任务"), icon: "bolt", badge: qsTr("定时任务与执行引擎"), refreshLabel: qsTr("刷新自动化任务")};
        case "agents":
            return {title: chrome.tr("nav.agents", "Agent 管理"), icon: "agent", badge: qsTr("MCP 服务与客户端授权"), refreshLabel: qsTr("刷新 Agent 管理")};
        case "market":
            return {title: chrome.tr("nav.market", "应用市场"), icon: "layers", badge: qsTr("官方商店与本机应用"), refreshLabel: qsTr("刷新应用市场")};
        case "skill_market":
            return {title: chrome.tr("nav.skillMarket", "技能市场"), icon: "toolbox", badge: qsTr("技能包与一键装配"), refreshLabel: qsTr("刷新技能市场")};
        case "plugins":
            return {title: qsTr("插件中心"), icon: "cube", badge: qsTr("万物皆可插件 · 场景方案与现场造插件"), refreshLabel: qsTr("刷新插件中心")};
        case "automation":
            return {title: qsTr("自动化审批"), icon: "sparkles", badge: qsTr("多账号视频自动化、AI 接管与模型提供商"), refreshLabel: qsTr("刷新自动化审批")};
        case "settings":
            return {title: qsTr("外观与设置"), icon: "settings", badge: qsTr("风格皮肤与平台布局"), refreshLabel: qsTr("刷新设置")};
        case "admin":
            return {title: qsTr("后台管理"), icon: "shield", badge: qsTr("用户 · 设备 · 发布统计"), refreshLabel: qsTr("刷新后台管理")};
        case "embedded":
            return {
                title: (chrome.activeEmbeddedApp && chrome.activeEmbeddedApp.name)
                    ? String(chrome.activeEmbeddedApp.name)
                    : qsTr("子应用工作区"),
                icon: "window",
                badge: qsTr("运行中"),
                refreshLabel: qsTr("刷新当前子应用")
            };
        default:
            return {title: "MIPO HUB", icon: "mark", badge: "", refreshLabel: chrome.tr("nav.refreshCurrentPage", "刷新当前页面")};
        }
    }

    function avatarEmoji(value) {
        switch (value) {
        case "sparkle": return "✨";
        case "brain": return "🧠";
        case "robot": return "🤖";
        case "star": return "⭐";
        case "leaf": return "🌿";
        case "rocket": return "🚀";
        case "moon": return "🌙";
        default: return "🙂";
        }
    }

    function isAvatarUrl(value) {
        var v = String(value || "");
        return v.indexOf("http://") === 0 || v.indexOf("https://") === 0 || v.indexOf("data:image/") === 0 || v.indexOf("file://") === 0;
    }

    function connectionStateColor() {
        if (chrome.connectionState === "online") return themeManager.colors.success;
        if (chrome.connectionState === "connecting") return themeManager.colors.warning;
        if (chrome.connectionState === "offline") return themeManager.colors.danger;
        return chrome.accountMenuOpen ? themeManager.colors.accent : themeManager.colors.border;
    }

    function connectionStateLabel() {
        if (chrome.connectionState === "online") return qsTr("已连接");
        if (chrome.connectionState === "connecting") return qsTr("连接中…");
        if (chrome.connectionState === "offline") return qsTr("离线");
        return "";
    }

    function accountTooltipText() {
        var label = String(chrome.displayName || chrome.username || chrome.email || "").trim();
        var connLabel = chrome.connectionStateLabel();
        var connSuffix = connLabel.length > 0 ? (" · " + connLabel) : "";
        if (chrome.signedIn && label.length > 0) return label + connSuffix + " · " + chrome.tr("nav.account", "账号与云同步");
        return qsTr("本地模式 · 点击开启云同步或管理授权");
    }

    signal appSelected(string app)
    signal embeddedAppRequested(var app)
    signal embeddedAppCloseRequested()
    signal embeddedAppReloadRequested()
    signal externalAppLaunchRequested(var app)
    signal standaloneAppLaunchRequested(var app)
    signal standaloneShortcutCreateRequested(var app)
    signal standaloneShortcutRevealRequested(var app)
    signal standaloneShortcutRemoveRequested(var app)
    signal appToggleDefaultRequested(var app)
    signal appStopRequested(var app)
    signal appUninstallRequested(var app)
    signal mainPlatformLaunchRequested()
    signal backFromSectionRequested()
    signal platformHomeRequested()
    signal searchSubmitted(string value)
    signal searchEdited(string value)
    signal openIdeNewWindowRequested()
    signal openIdePickProjectWindowRequested()
    signal openIdeIdeaImportRequested()
    signal operationCompleted(string message)
    signal notificationRequested()
    signal aiZoneToggleRequested()
    signal aiZonePauseToggleRequested()
    signal aiZoneStopRequested()
    signal aiZoneFullscreenToggleRequested()
    signal aiZoneCloseRequested()
    signal appearanceSettingsRequested()
    signal accountRequested()
    signal refreshRequested()
    signal popupOpening()
    signal bindEmailRequested(string reason)

    function refreshInstalledSubAppCount() {
        if (typeof appRegistry === "undefined" || !appRegistry || typeof appRegistry.listInstalledApps !== "function") {
            hasInstalledSubApps = false;
            return;
        }
        var raw = appRegistry.listInstalledApps();
        var count = 0;
        if (raw && typeof raw === "object" && typeof raw.length === "number") {
            for (var i = 0; i < raw.length; i++) {
                var a = raw[i];
                if (a && a.id && String(a.id) !== "mipo.memory" && a.enabled !== false) {
                    count += 1;
                }
            }
        }
        hasInstalledSubApps = count > 0;
        if (!hasInstalledSubApps && appLauncher.visible) {
            appLauncher.close();
        }
    }

    function tr(key, fallback) { return Strings.text(chrome.catalog, key, fallback); }
    function closePopups() {
        appLauncher.close();
        focusedShortcutPopup.close();
        standaloneCloseActionPopup.close();
        openIdeWindowsPopup.close();
    }

    Component.onCompleted: refreshInstalledSubAppCount()

    Connections {
        target: typeof appRegistry !== "undefined" ? appRegistry : null
        ignoreUnknownSignals: true
        function onAppsChanged() { chrome.refreshInstalledSubAppCount(); }
    }
    function guideTargetRect(targetKey, coordItem) {
        if (!coordItem) return ({ valid: false, x: 0, y: 0, width: 0, height: 0 });
        var key = String(targetKey || "");
        var mapSingle = function(item) {
            if (!item || !item.visible || item.width <= 0 || item.height <= 0) {
                return ({ valid: false, x: 0, y: 0, width: 0, height: 0 });
            }
            var pt = item.mapToItem(coordItem, 0, 0);
            return ({ valid: true, x: pt.x, y: pt.y, width: item.width, height: item.height });
        };
        if (key === "launcher") {
            var rBtn = mapSingle(appLauncherButton);
            var rNav = mapSingle(platformNavBar);
            if (rBtn.valid && rNav.valid) {
                var lLeft = Math.min(rBtn.x, rNav.x);
                var lTop = Math.min(rBtn.y, rNav.y);
                var lRight = Math.max(rBtn.x + rBtn.width, rNav.x + rNav.width);
                var lBottom = Math.max(rBtn.y + rBtn.height, rNav.y + rNav.height);
                return ({ valid: true, x: lLeft, y: lTop, width: lRight - lLeft, height: lBottom - lTop });
            }
            return rNav.valid ? rNav : rBtn;
        }
        if (key === "bell") return mapSingle(notificationButton);
        if (key === "account") return mapSingle(accountButton);
        if (key === "search_ai") {
            var rSearch = mapSingle(searchField);
            var rAi = mapSingle(mcpActivityButton);
            if (rSearch.valid && rAi.valid) {
                var left = Math.min(rSearch.x, rAi.x);
                var top = Math.min(rSearch.y, rAi.y);
                var right = Math.max(rSearch.x + rSearch.width, rAi.x + rAi.width);
                var bottom = Math.max(rSearch.y + rSearch.height, rAi.y + rAi.height);
                return ({ valid: true, x: left, y: top, width: right - left, height: bottom - top });
            }
            return rAi.valid ? rAi : rSearch;
        }
        return ({ valid: false, x: 0, y: 0, width: 0, height: 0 });
    }
    function appModeBadgeText(app) {
        if (chrome.standaloneMode) {
            return (app && app.standaloneShortcutCreated) ? qsTr("独立子应用") : qsTr("外部展示");
        }
        return qsTr("应用内展示");
    }
    function appLogoColor(app) {
        if (!app) return themeManager.colors.accent;
        var direct = themeManager.dark ? app.brandColorDark : app.brandColor;
        if (direct && String(direct).length > 0) return String(direct);
        var palette = appRegistry.appBrandColors(String(app.id || ""), String(app.category || ""));
        var fetched = themeManager.dark ? palette.darkPrimary : palette.primary;
        return fetched && String(fetched).length > 0 ? String(fetched) : themeManager.colors.accent;
    }

    height: macOS ? 42 : 42
    color: themeManager.colors.chrome
    radius: 0

    Rectangle {
        visible: themeManager.dark
        anchors.left: parent.left; anchors.right: parent.right; anchors.top: parent.top
        height: 1; color: Qt.rgba(1, 1, 1, 0.05)
    }

    Rectangle {
        anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom
        height: 1
        color: themeManager.stylePreset === "apple" ? themeManager.colors.borderSubtle : themeManager.colors.border
        opacity: themeManager.stylePreset === "apple" ? 0.55 : 1.0
    }

    WindowDragArea {
        id: windowDragMouseArea
        anchors.fill: parent
        z: 0
        macOS: chrome.macOS
    }

    WindowCaptionButtons {
        id: windowsControls
        visible: !chrome.macOS
        z: 10
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        anchors.right: parent.right
        barHeight: chrome.height
    }

    RowLayout {
        id: chromeLayout
        z: 1
        clip: true
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        anchors.left: parent.left
        anchors.right: chrome.macOS ? parent.right : windowsControls.left
        anchors.leftMargin: chrome.macOS ? 14 : 16
        anchors.rightMargin: chrome.macOS ? 12 : 8
        spacing: 8

        WindowTrafficLights {
            id: macTrafficLights
            visible: chrome.macOS
            Layout.preferredWidth: chrome.macOS ? 62 : 0
            Layout.preferredHeight: 28
        }

        // Clean Brand Identity Button (shown when floating left sidebar is active on platform pages)
        MipoButton {
            visible: !chrome.aiZoneHeaderMode && !chrome.focusedAppMode && !chrome.embeddedInAppMode && !chrome.entryGate && themeManager.usesLeftRail
            Layout.preferredHeight: 30
            leftPadding: 6; rightPadding: 8; topPadding: 0; bottomPadding: 0
            flat: true
            cornerRadius: 8
            text: "MIPO HUB"
            Accessible.name: text
            onClicked: chrome.platformHomeRequested()
            contentItem: RowLayout {
                spacing: 7
                MipoLogoTile { size: 22; officialLogo: true }
                Label {
                    text: "MIPO HUB"
                    color: themeManager.colors.text
                    font.pixelSize: 13
                    font.bold: true
                }
            }
            ToolTip.visible: hovered
            ToolTip.text: qsTr("返回平台首页")
            ToolTip.delay: 350
        }

        // Brand / App Switcher Trigger (Platform Mode when top_daily / entryGate)
        // Shows ONLY the official logo when no sub-apps are installed; expands to
        // Logo + localized Switch App button once at least one sub-app is installed.
        MipoButton {
            id: appLauncherButton
            objectName: "topBarAppSwitcherButton"
            readonly property bool canSwitchApps: !chrome.entryGate && !chrome.isOfflineEdition && chrome.hasInstalledSubApps
            readonly property bool showLabel: appLauncherButton.canSwitchApps || chrome.entryGate
            visible: !chrome.aiZoneHeaderMode && !chrome.focusedAppMode && !chrome.embeddedInAppMode && (!themeManager.usesLeftRail || chrome.entryGate)
            enabled: true
            hoverEnabled: appLauncherButton.canSwitchApps
            Layout.preferredHeight: 30
            Layout.maximumWidth: appLauncherButton.showLabel ? 188 : 34
            leftPadding: appLauncherButton.showLabel ? 7 : 5
            rightPadding: appLauncherButton.showLabel ? 8 : 5
            topPadding: 0; bottomPadding: 0
            flat: !appLauncher.visible
            highlighted: appLauncher.visible
            cornerRadius: 8
            text: appLauncherButton.canSwitchApps ? qsTr("切换应用") : "MIPO HUB"
            Accessible.name: text
            onClicked: {
                if (!appLauncherButton.canSwitchApps) return;
                if (appLauncher.visible) {
                    appLauncher.close();
                } else if (Date.now() - appLauncher.lastClosedAt > 300) {
                    chrome.popupOpening();
                    appLauncher.open();
                }
            }
            contentItem: RowLayout {
                spacing: appLauncherButton.showLabel ? 7 : 0
                MipoLogoTile { size: 22; officialLogo: true }
                Label {
                    visible: appLauncherButton.showLabel
                    text: appLauncherButton.text
                    color: themeManager.colors.text
                    font.pixelSize: 13
                    font.bold: true
                    elide: Text.ElideRight
                    Layout.maximumWidth: 136
                }
                Icon {
                    visible: appLauncherButton.canSwitchApps
                    name: "chevron-right"; size: 10
                    rotation: appLauncher.visible ? 270 : 90
                    color: appLauncher.visible ? themeManager.colors.accent : themeManager.colors.muted
                    Behavior on rotation { enabled: !themeManager.reducedMotion; NumberAnimation { duration: 140; easing.type: Easing.OutCubic } }
                }
            }
            ToolTip.visible: hovered && appLauncherButton.canSwitchApps
            ToolTip.text: qsTr("切换已安装应用或前往应用市场")
            ToolTip.delay: 350
        }

        // Active In-App Sub-App Switcher in Top-Left Brand Slot
        RowLayout {
            id: embeddedTopLeftBrand
            visible: chrome.embeddedInAppMode && !chrome.aiZoneHeaderMode
            spacing: 6
            Layout.alignment: Qt.AlignVCenter

            MipoButton {
                id: embeddedAppSwitcherButton
                objectName: "topBarEmbeddedAppButton"
                Layout.preferredHeight: 30
                leftPadding: 7; rightPadding: 8; topPadding: 0; bottomPadding: 0
                flat: !appLauncher.visible
                highlighted: appLauncher.visible
                cornerRadius: 8
                text: (chrome.activeEmbeddedApp && chrome.activeEmbeddedApp.name)
                    ? String(chrome.activeEmbeddedApp.name)
                    : qsTr("应用")
                Accessible.name: text
                onClicked: {
                    if (appLauncher.visible) {
                        appLauncher.close();
                    } else if (Date.now() - appLauncher.lastClosedAt > 300) {
                        chrome.popupOpening();
                        appLauncher.open();
                    }
                }
                contentItem: RowLayout {
                    spacing: 7
                    MipoLogoTile {
                        size: 22
                        officialLogo: true
                        accentColor: chrome.appLogoColor(chrome.activeEmbeddedApp)
                    }
                    Label {
                        text: embeddedAppSwitcherButton.text
                        color: themeManager.colors.text
                        font.pixelSize: 13
                        font.bold: true
                        elide: Text.ElideRight
                        Layout.maximumWidth: 156
                    }
                    Icon {
                        name: "chevron-right"; size: 10
                        rotation: appLauncher.visible ? 270 : 90
                        color: appLauncher.visible ? themeManager.colors.accent : themeManager.colors.muted
                        Behavior on rotation { enabled: !themeManager.reducedMotion; NumberAnimation { duration: 140; easing.type: Easing.OutCubic } }
                    }
                }
                ToolTip.visible: hovered
                ToolTip.text: qsTr("切换已安装应用或前往应用市场")
                ToolTip.delay: 350
            }

            MipoBadge {
                visible: chrome.width >= 1060 && chrome.activeEmbeddedApp !== null && Boolean(chrome.activeEmbeddedApp.version)
                text: "v" + ((chrome.activeEmbeddedApp && chrome.activeEmbeddedApp.version) || "")
                tone: "neutral"
                compact: true
            }

            MipoBadge {
                visible: chrome.width >= 960
                text: qsTr("运行中")
                tone: "success"
                dot: true
                compact: true
            }
        }

        // Active AI Operation Zone Identity in Top-Left Brand Slot (matches embedded sub-app header style)
        RowLayout {
            id: aiZoneTopLeftBrand
            objectName: "topBarAiZoneBrand"
            visible: chrome.aiZoneHeaderMode
            spacing: 7
            Layout.alignment: Qt.AlignVCenter

            Rectangle {
                Layout.preferredWidth: 22; Layout.preferredHeight: 22; radius: 6
                color: chrome.aiZonePaused || chrome.aiZoneStopped
                    ? Qt.alpha(themeManager.colors.warning, 0.16)
                    : themeManager.colors.accentSurface
                border.color: chrome.aiZonePaused || chrome.aiZoneStopped
                    ? themeManager.colors.warning
                    : themeManager.colors.accentBorder
                border.width: 1
                Icon {
                    anchors.centerIn: parent
                    name: "agent"
                    size: 13
                    color: chrome.aiZonePaused || chrome.aiZoneStopped ? themeManager.colors.warning : themeManager.colors.accent
                }
                HoverHandler { id: aiZoneIconHover }
                ToolTip.visible: aiZoneIconHover.hovered
                ToolTip.text: qsTr("展示并隔离 AI 对记忆、原生应用与浏览器的实时操作 · 不干扰主工作区，您可随时接管协同")
                ToolTip.delay: 350
            }

            Label {
                objectName: "topBarAiZoneTitle"
                text: qsTr("AI 独立工作区")
                color: themeManager.colors.text
                font.pixelSize: 13
                font.bold: true
            }

            MipoBadge {
                objectName: "topBarAiZoneStatusBadge"
                visible: chrome.width >= 780
                text: chrome.aiZoneStopped
                    ? qsTr("已停止")
                    : (chrome.aiZonePaused ? qsTr("已暂停") : (chrome.aiZoneWorking ? qsTr("AI 操作中…") : qsTr("多应用沙箱就绪")))
                tone: chrome.aiZoneStopped || chrome.aiZonePaused ? "warning" : (chrome.aiZoneWorking ? "accent" : "success")
                dot: true
                compact: true
            }
        }

        Rectangle {
            visible: chrome.platformNavVisible && !chrome.aiZoneHeaderMode && !chrome.embeddedInAppMode
            Layout.preferredWidth: 1
            Layout.preferredHeight: 16
            Layout.alignment: Qt.AlignVCenter
            color: themeManager.colors.border
            opacity: 0.85
        }

        // Sidebar Collapse/Expand Toggle (shown when collapsible sidebar layout is active)
        MipoIconButton {
            id: sidebarToggleButton
            visible: chrome.platformNavVisible && !chrome.aiZoneHeaderMode && !chrome.embeddedInAppMode && themeManager.usesLeftRail && themeManager.homeLayout !== "minimal_rail"
            implicitWidth: 28
            implicitHeight: 28
            cornerRadius: 7
            iconName: "list"
            iconSize: 14
            highlighted: !themeManager.sidebarCollapsed
            accessibleLabel: qsTr("收起或展开左侧导航栏")
            ToolTip.visible: hovered
            ToolTip.text: themeManager.sidebarCollapsed ? qsTr("展开左侧导航栏") : qsTr("收起左侧导航栏")
            ToolTip.delay: 300
            onClicked: themeManager.sidebarCollapsed = !themeManager.sidebarCollapsed
        }

        // Platform Module Icon Navigation Strip (only shown when left rail is hidden)
        Item {
            id: platformNavBar
            objectName: "topBarModuleNav"
            visible: chrome.platformNavVisible && !chrome.aiZoneHeaderMode && !chrome.embeddedInAppMode && !themeManager.usesLeftRail
            Layout.preferredHeight: 28
            Layout.preferredWidth: platformNavStrip.implicitWidth
            Layout.alignment: Qt.AlignVCenter

            MipoIconTabStrip {
                id: platformNavStrip
                anchors.verticalCenter: parent.verticalCenter
                items: chrome.platformSections
                activeKey: chrome.activeApp
                onItemSelected: function(key) {
                    chrome.closePopups();
                    chrome.appSelected(String(key));
                }
            }
        }

        // Compact Active Section Breadcrumb (shown when left navigation rail is visible on platform pages)
        RowLayout {
            visible: chrome.platformNavVisible && !chrome.aiZoneHeaderMode && themeManager.usesLeftRail && !chrome.embeddedInAppMode
            spacing: 7
            Layout.alignment: Qt.AlignVCenter
            Icon {
                name: chrome.focusedSectionMeta().icon
                size: 14
                color: themeManager.colors.accent
            }
            Label {
                text: chrome.focusedSectionMeta().title
                color: themeManager.colors.text
                font.pixelSize: 13
                font.weight: Font.DemiBold
            }
            MipoBadge {
                visible: chrome.width >= 960 && chrome.focusedSectionMeta().badge.length > 0
                text: chrome.focusedSectionMeta().badge
                tone: "neutral"
                compact: true
            }
        }

        // Focused App Identity Header
        RowLayout {
            id: focusedAppIdentity
            visible: chrome.focusedAppMode && !chrome.aiZoneHeaderMode
            spacing: 7

            RowLayout {
                visible: chrome.standaloneMode
                spacing: 7
                Layout.leftMargin: 4; Layout.rightMargin: 4
                MipoLogoTile {
                    size: 22
                    officialLogo: true
                    accentColor: chrome.appLogoColor(chrome.activeEmbeddedApp)
                }
                Label {
                    text: (chrome.activeEmbeddedApp && chrome.activeEmbeddedApp.name) ? String(chrome.activeEmbeddedApp.name) : qsTr("独立应用")
                    color: themeManager.colors.text; font.pixelSize: 14; font.bold: true
                }
            }

            MipoButton {
                id: focusedAppSwitcherButton
                visible: !chrome.standaloneMode
                Layout.preferredHeight: 30; leftPadding: 7; rightPadding: 8; topPadding: 0; bottomPadding: 0
                flat: !appLauncher.visible; highlighted: appLauncher.visible; cornerRadius: 8
                text: (chrome.activeEmbeddedApp && chrome.activeEmbeddedApp.name) ? chrome.activeEmbeddedApp.name : qsTr("独立应用")
                onClicked: {
                    if (appLauncher.visible) appLauncher.close();
                    else if (Date.now() - appLauncher.lastClosedAt > 300) {
                        chrome.popupOpening();
                        appLauncher.open();
                    }
                }
                contentItem: RowLayout {
                    spacing: 7
                    MipoLogoTile {
                        size: 22
                        officialLogo: true
                        accentColor: chrome.appLogoColor(chrome.activeEmbeddedApp)
                    }
                    Label {
                        text: (chrome.activeEmbeddedApp && chrome.activeEmbeddedApp.name) ? String(chrome.activeEmbeddedApp.name) : qsTr("独立应用")
                        color: themeManager.colors.text; font.pixelSize: 14; font.bold: true
                    }
                    Icon {
                        name: "chevron-right"; size: 10
                        rotation: appLauncher.visible ? 270 : 90
                        color: appLauncher.visible ? themeManager.colors.accent : themeManager.colors.muted
                        Behavior on rotation { enabled: !themeManager.reducedMotion; NumberAnimation { duration: 140; easing.type: Easing.OutCubic } }
                    }
                }
                ToolTip.visible: hovered; ToolTip.text: qsTr("切换已安装应用或前往应用市场"); ToolTip.delay: 350
            }

            MipoBadge {
                visible: chrome.activeEmbeddedApp !== null && Boolean(chrome.activeEmbeddedApp.version)
                text: "v" + ((chrome.activeEmbeddedApp && chrome.activeEmbeddedApp.version) || "")
                tone: "neutral"; compact: true
            }

            MipoBadge {
                text: chrome.appModeBadgeText(chrome.activeEmbeddedApp)
                tone: chrome.standaloneMode ? "info" : "success"; dot: true; compact: true
            }
        }

        // Draggable Titlebar Spacer
        Item {
            id: windowDragArea
            Layout.fillWidth: true; Layout.fillHeight: true; Layout.minimumWidth: 10
        }

        // Global Search Bar
        MipoTextField {
            id: searchField
            visible: !chrome.entryGate && !chrome.aiZoneHeaderMode && !chrome.focusedAppMode && chrome.activeApp !== "admin" && chrome.activeApp !== "embedded" && chrome.width >= 840
            Layout.preferredWidth: Math.max(110, Math.min(240, (chrome.width - (chrome.macOS ? 820 : 920)) * 0.55))
            Layout.minimumWidth: 100; Layout.maximumWidth: 240; implicitHeight: 28; cornerRadius: 14
            iconName: "search"; clearable: true; placeholderText: chrome.searchPlaceholder; font.pixelSize: 12
            onTextChanged: chrome.searchEdited(text)
            onAccepted: chrome.searchSubmitted(text)
        }

        // Focused App Action Controls
        RowLayout {
            id: focusedAppActions
            visible: chrome.focusedAppMode && !chrome.aiZoneHeaderMode
            spacing: 6

            MipoIconButton {
                visible: chrome.activeEmbeddedApp !== null
                implicitWidth: 28; implicitHeight: 28; cornerRadius: 7
                iconName: "sync"; iconSize: 14; accessibleLabel: qsTr("重新加载应用")
                onClicked: chrome.embeddedAppReloadRequested()
            }

            MipoButton {
                implicitHeight: 28; leftPadding: 9; rightPadding: 9; topPadding: 0; bottomPadding: 0; cornerRadius: 8; font.pixelSize: 12; iconName: "agent"
                highlighted: chrome.aiZoneOpen; variant: chrome.aiZoneOpen ? "primary" : ""
                text: chrome.aiZoneOpen ? qsTr("收起 AI 操作区") : qsTr("AI 操作区")
                onClicked: chrome.aiZoneToggleRequested()
                ToolTip.visible: hovered
                ToolTip.text: qsTr("全屏展开/收起独立 AI 操作区（AI 仅在该区域内操控本软件，不干扰您的主工作区）")
                ToolTip.delay: 300
            }

            MipoButton {
                id: focusedShortcutButton
                visible: chrome.activeEmbeddedApp !== null && chrome.activeEmbeddedApp.supportsStandalone !== false
                readonly property bool hasShortcut: Boolean(chrome.activeEmbeddedApp && chrome.activeEmbeddedApp.standaloneShortcutCreated)
                implicitHeight: 28; leftPadding: 9; rightPadding: 9; topPadding: 0; bottomPadding: 0; cornerRadius: 8; font.pixelSize: 12
                iconName: hasShortcut ? "checkbox" : "plus"; highlighted: hasShortcut
                text: hasShortcut ? qsTr("独立子应用 ✓") : qsTr("+ 独立图标")
                onClicked: {
                    if (!chrome.activeEmbeddedApp) return;
                    if (!hasShortcut) {
                        chrome.standaloneShortcutCreateRequested(chrome.activeEmbeddedApp);
                        return;
                    }
                    if (focusedShortcutPopup.visible) {
                        focusedShortcutPopup.close();
                    } else {
                        chrome.popupOpening();
                        focusedShortcutPopup.x = Math.max(12, Math.min(chrome.width - focusedShortcutPopup.width - 16, focusedShortcutButton.mapToItem(chrome, 0, focusedShortcutButton.height).x));
                        focusedShortcutPopup.open();
                    }
                }
                ToolTip.visible: hovered
                ToolTip.text: focusedShortcutButton.hasShortcut
                    ? qsTr("已生成独立子应用图标（桌面与应用程序目录），点击管理或显示位置")
                    : qsTr("生成独立应用图标，使其作为单独的子应用运行")
                ToolTip.delay: 350
            }

            MipoButton {
                visible: !chrome.standaloneMode && chrome.activeEmbeddedApp !== null
                implicitHeight: 28; leftPadding: 9; rightPadding: 9; topPadding: 0; bottomPadding: 0; cornerRadius: 8; font.pixelSize: 12; iconName: "fullscreen"; text: qsTr("外部展示")
                onClicked: if (chrome.activeEmbeddedApp) chrome.standaloneAppLaunchRequested(chrome.activeEmbeddedApp)
                ToolTip.visible: hovered; ToolTip.text: qsTr("主动在外部窗口展示此应用，主窗口返回平台首页"); ToolTip.delay: 350
            }

            MipoButton {
                visible: !chrome.standaloneMode
                implicitHeight: 28; leftPadding: 10; rightPadding: 10; topPadding: 0; bottomPadding: 0; cornerRadius: 8; font.pixelSize: 12; variant: "primary"; iconName: "back"; text: qsTr("返回平台首页")
                onClicked: chrome.platformHomeRequested()
            }

            MipoIconButton {
                id: standaloneCloseActionButton
                objectName: "standaloneCloseActionButton"
                visible: chrome.standaloneMode
                implicitWidth: 28; implicitHeight: 28; cornerRadius: 7
                iconName: "settings"; iconSize: 14
                highlighted: standaloneCloseActionPopup.visible
                accessibleLabel: qsTr("外部窗口关闭行为设置")
                ToolTip.delay: 250
                onClicked: {
                    if (standaloneCloseActionPopup.visible) {
                        standaloneCloseActionPopup.close();
                    } else {
                        chrome.popupOpening();
                        if (typeof windowController !== "undefined" && windowController && typeof windowController.refreshExternalAppCloseAction === "function") {
                            windowController.refreshExternalAppCloseAction();
                        }
                        standaloneCloseActionPopup.x = Math.max(12, Math.min(chrome.width - standaloneCloseActionPopup.width - 16, standaloneCloseActionButton.mapToItem(chrome, 0, standaloneCloseActionButton.height).x));
                        standaloneCloseActionPopup.open();
                    }
                }
            }

            MipoButton {
                visible: chrome.standaloneMode
                implicitHeight: 28; leftPadding: 10; rightPadding: 10; topPadding: 0; bottomPadding: 0; cornerRadius: 8; font.pixelSize: 12; variant: "primary"; iconName: "database"; text: qsTr("打开 MIPO 主应用")
                onClicked: chrome.mainPlatformLaunchRequested()
            }
        }

        // In-App Embedded Sub-App Action Controls (merged cleanly into Top Title Bar)
        RowLayout {
            id: embeddedInAppActions
            visible: chrome.embeddedInAppMode && !chrome.aiZoneHeaderMode
            spacing: 5
            Layout.alignment: Qt.AlignVCenter

            MipoButton {
                id: openIdeNewWindowButton
                objectName: "openIdeNewWindowButton"
                visible: chrome.isEmbeddedOpenIde && typeof openIdeWindowManager !== "undefined" && openIdeWindowManager !== null
                implicitHeight: 28; leftPadding: text.length > 0 ? 9 : 7; rightPadding: text.length > 0 ? 9 : 7
                topPadding: 0; bottomPadding: 0; cornerRadius: 8; font.pixelSize: 12; iconName: "window"
                text: chrome.width >= 1220 ? qsTr("新窗口") : ""
                Accessible.name: qsTr("新窗口")
                onClicked: chrome.openIdeNewWindowRequested()
                ToolTip.visible: hovered
                ToolTip.text: qsTr("打开一个新的独立 OpenIDE 窗口（统一归属 OpenIDE 应用图标）")
                ToolTip.delay: 350
            }

            MipoButton {
                id: openIdeWindowSwitcherButton
                objectName: "openIdeWindowSwitcherButton"
                visible: chrome.isEmbeddedOpenIde && typeof openIdeWindowManager !== "undefined" && openIdeWindowManager !== null
                readonly property int totalWindowCount: (typeof openIdeWindowManager !== "undefined" && openIdeWindowManager)
                    ? openIdeWindowManager.windows.length : 0
                implicitHeight: 28; leftPadding: 9; rightPadding: 9; topPadding: 0; bottomPadding: 0
                cornerRadius: 8; font.pixelSize: 12; iconName: "layers"
                highlighted: (typeof openIdeWindowManager !== "undefined" && openIdeWindowManager)
                    ? openIdeWindowManager.independentWindowCount > 0 : false
                text: (chrome.width >= 1180 ? qsTr("窗口") : "") + (totalWindowCount > 0 ? (" (" + totalWindowCount + ")") : "")
                Accessible.name: qsTr("窗口")
                onClicked: {
                    if (openIdeWindowsPopup.visible) {
                        openIdeWindowsPopup.close();
                    } else {
                        chrome.popupOpening();
                        var pos = openIdeWindowSwitcherButton.mapToItem(chrome, 0, openIdeWindowSwitcherButton.height + 6);
                        openIdeWindowsPopup.x = Math.max(12, Math.min(chrome.width - openIdeWindowsPopup.width - 12, pos.x - openIdeWindowsPopup.width + openIdeWindowSwitcherButton.width));
                        openIdeWindowsPopup.y = Math.max(chrome.height + 4, pos.y);
                        openIdeWindowsPopup.open();
                    }
                }
                ToolTip.visible: hovered
                ToolTip.text: qsTr("查看、切换或关闭所有 OpenIDE 窗口，或在新窗口打开项目")
                ToolTip.delay: 350
            }

            MipoButton {
                id: openIdeIdeaImportButton
                objectName: "openIdeIdeaImportButton"
                visible: chrome.isEmbeddedOpenIde
                implicitHeight: 28; leftPadding: text.length > 0 ? 9 : 7; rightPadding: text.length > 0 ? 9 : 7
                topPadding: 0; bottomPadding: 0; cornerRadius: 8; font.pixelSize: 12; iconName: "bolt"
                text: chrome.width >= 1260 ? qsTr("解析 .idea") : ""
                Accessible.name: qsTr("解析 .idea")
                onClicked: chrome.openIdeIdeaImportRequested()
                ToolTip.visible: hovered
                ToolTip.text: qsTr("扫描项目目录中的 .idea 配置（部署、SSH、数据源、运行配置、排除目录等）并无损导入至 OpenIDE")
                ToolTip.delay: 350
            }

            MipoButton {
                id: embeddedShortcutButton
                visible: chrome.activeEmbeddedApp !== null && chrome.activeEmbeddedApp.supportsStandalone !== false
                readonly property bool hasShortcut: Boolean(chrome.activeEmbeddedApp && chrome.activeEmbeddedApp.standaloneShortcutCreated)
                readonly property string fullLabel: hasShortcut ? qsTr("独立子应用 ✓") : qsTr("独立图标")
                implicitHeight: 28
                leftPadding: text.length > 0 ? 9 : 7
                rightPadding: text.length > 0 ? 9 : 7
                topPadding: 0; bottomPadding: 0; cornerRadius: 8; font.pixelSize: 12
                flat: !hasShortcut
                iconName: hasShortcut ? "checkbox" : "plus"
                highlighted: hasShortcut
                text: chrome.width >= 1140 ? fullLabel : ""
                Accessible.name: fullLabel
                onClicked: {
                    if (!chrome.activeEmbeddedApp) return;
                    if (!hasShortcut) {
                        chrome.standaloneShortcutCreateRequested(chrome.activeEmbeddedApp);
                        return;
                    }
                    if (focusedShortcutPopup.visible) {
                        focusedShortcutPopup.close();
                    } else {
                        chrome.popupOpening();
                        focusedShortcutPopup.targetApp = chrome.activeEmbeddedApp;
                        focusedShortcutPopup.showOpenStandalone = !chrome.standaloneMode;
                        focusedShortcutPopup.x = Math.max(12, Math.min(chrome.width - focusedShortcutPopup.width - 16, embeddedShortcutButton.mapToItem(chrome, 0, embeddedShortcutButton.height).x));
                        focusedShortcutPopup.open();
                    }
                }
                ToolTip.visible: hovered
                ToolTip.text: embeddedShortcutButton.hasShortcut
                    ? qsTr("已生成独立子应用图标（桌面与应用程序目录），点击管理或启动独立子应用")
                    : qsTr("生成独立桌面/应用图标，使其成为单独的子应用")
                ToolTip.delay: 350
            }

            MipoButton {
                flat: true
                implicitHeight: 28
                leftPadding: text.length > 0 ? 9 : 7
                rightPadding: text.length > 0 ? 9 : 7
                topPadding: 0; bottomPadding: 0; cornerRadius: 8; font.pixelSize: 12
                iconName: "fullscreen"
                text: chrome.width >= 1080 ? qsTr("外部展示") : ""
                Accessible.name: qsTr("外部展示")
                onClicked: if (chrome.activeEmbeddedApp) chrome.standaloneAppLaunchRequested(chrome.activeEmbeddedApp)
                ToolTip.visible: hovered
                ToolTip.text: qsTr("主动在外部窗口展示此应用，当前主窗口返回平台首页")
                ToolTip.delay: 350
            }

            MipoButton {
                objectName: "inAppStopButton"
                implicitHeight: 28
                leftPadding: text.length > 0 ? 9 : 7
                rightPadding: text.length > 0 ? 9 : 7
                topPadding: 0; bottomPadding: 0; cornerRadius: 8; font.pixelSize: 12
                iconName: "stop"; variant: "danger"
                text: chrome.width >= 960 ? qsTr("停止") : ""
                Accessible.name: qsTr("停止")
                onClicked: if (chrome.activeEmbeddedApp) chrome.appStopRequested(chrome.activeEmbeddedApp)
                ToolTip.visible: hovered
                ToolTip.text: qsTr("停止此应用在 MIPO 内部运行的实例并返回平台首页（不影响外部独立窗口）")
                ToolTip.delay: 350
            }

            MipoButton {
                objectName: "inAppBackHomeButton"
                implicitHeight: 28; leftPadding: 10; rightPadding: 10; topPadding: 0; bottomPadding: 0
                cornerRadius: 8; font.pixelSize: 12; variant: "primary"; iconName: "back"
                text: qsTr("返回首页")
                onClicked: chrome.embeddedAppCloseRequested()
                ToolTip.visible: hovered
                ToolTip.text: qsTr("返回平台首页")
                ToolTip.delay: 350
            }
        }

        // AI Operation Zone Action Controls (merged cleanly into Top Title Bar, mirroring embedded sub-apps)
        RowLayout {
            id: aiZoneHeaderActions
            objectName: "aiZoneHeaderActions"
            visible: chrome.aiZoneHeaderMode
            spacing: 5
            Layout.alignment: Qt.AlignVCenter

            MipoButton {
                objectName: "aiZonePauseButton"
                implicitHeight: 28; leftPadding: 9; rightPadding: 9; topPadding: 0; bottomPadding: 0
                cornerRadius: 8; font.pixelSize: 12
                variant: chrome.aiZonePaused ? "primary" : ""
                text: chrome.aiZonePaused ? qsTr("继续 AI") : qsTr("暂停 AI")
                Accessible.name: text
                onClicked: chrome.aiZonePauseToggleRequested()
                ToolTip.visible: hovered
                ToolTip.text: text
                ToolTip.delay: 350
            }

            MipoButton {
                objectName: "aiZoneStopButton"
                implicitHeight: 28
                leftPadding: text.length > 0 ? 9 : 7
                rightPadding: text.length > 0 ? 9 : 7
                topPadding: 0; bottomPadding: 0; cornerRadius: 8; font.pixelSize: 12
                iconName: "stop"; variant: "danger"
                enabled: !chrome.aiZoneStopped
                text: chrome.width >= 900 ? qsTr("停止") : ""
                Accessible.name: qsTr("停止")
                onClicked: chrome.aiZoneStopRequested()
                ToolTip.visible: hovered
                ToolTip.text: qsTr("停止")
                ToolTip.delay: 350
            }

            MipoButton {
                objectName: "aiZoneFullscreenButton"
                implicitHeight: 28
                leftPadding: text.length > 0 ? 9 : 7
                rightPadding: text.length > 0 ? 9 : 7
                topPadding: 0; bottomPadding: 0; cornerRadius: 8; font.pixelSize: 12
                flat: !chrome.aiZoneFullScreen
                iconName: "fullscreen"
                highlighted: chrome.aiZoneFullScreen
                text: chrome.width >= 980 ? (chrome.aiZoneFullScreen ? qsTr("退出全屏") : qsTr("全屏")) : ""
                Accessible.name: chrome.aiZoneFullScreen ? qsTr("退出全屏") : qsTr("全屏")
                onClicked: chrome.aiZoneFullscreenToggleRequested()
                ToolTip.visible: hovered
                ToolTip.text: chrome.aiZoneFullScreen ? qsTr("退出全屏") : qsTr("全屏")
                ToolTip.delay: 350
            }

            MipoButton {
                objectName: "aiZoneBackButton"
                implicitHeight: 28; leftPadding: 10; rightPadding: 10; topPadding: 0; bottomPadding: 0
                cornerRadius: 8; font.pixelSize: 12; variant: "primary"; iconName: "back"
                text: qsTr("返回工作区")
                Accessible.name: text
                onClicked: chrome.aiZoneCloseRequested()
                ToolTip.visible: hovered
                ToolTip.text: qsTr("返回工作区")
                ToolTip.delay: 350
            }
        }

        Rectangle {
            visible: chrome.embeddedInAppMode || (chrome.aiZoneHeaderMode && !chrome.focusedAppMode)
            Layout.preferredWidth: 1
            Layout.preferredHeight: 16
            Layout.alignment: Qt.AlignVCenter
            color: themeManager.colors.border
            opacity: 0.75
        }

        // Unified Utility Action Buttons
        RowLayout {
            visible: chrome.platformNavVisible
            spacing: 4

            MipoButton {
                id: topPluginSlotPill
                objectName: "topBarPluginSlotPill"
                visible: !chrome.aiZoneHeaderMode && !chrome.embeddedInAppMode && chrome.activeTopbarPills.length > 0
                implicitWidth: Math.min(148, Math.max(58, contentItem.implicitWidth + leftPadding + rightPadding))
                implicitHeight: 28
                leftPadding: 9
                rightPadding: 9
                topPadding: 0; bottomPadding: 0
                cornerRadius: themeManager.buttonRadius
                font.pixelSize: 11
                iconName: "layers"; iconSize: 12
                variant: "accent"
                text: chrome.activeTopbarPills.length > 0
                    ? String(chrome.activeTopbarPills[0].badge || chrome.activeTopbarPills[0].title || qsTr("插件"))
                    : ""
                ToolTip.visible: hovered && chrome.activeTopbarPills.length > 0
                ToolTip.text: chrome.activeTopbarPills.length > 0
                    ? String(chrome.activeTopbarPills[0].title || qsTr("插件扩展状态"))
                    : ""
                ToolTip.delay: 300
                onClicked: {
                    if (chrome.activeTopbarPills.length > 0) {
                        chrome.pluginSlotTriggered(chrome.activeTopbarPills[0]);
                    }
                }
            }

            MipoButton {
                id: topAppearanceButton
                visible: !chrome.aiZoneHeaderMode && !chrome.embeddedInAppMode
                implicitWidth: text.length > 0 ? Math.max(64, contentItem.implicitWidth + leftPadding + rightPadding) : 30
                implicitHeight: 28
                leftPadding: chrome.width >= 1080 ? 9 : 7
                rightPadding: chrome.width >= 1080 ? 9 : 7
                topPadding: 0; bottomPadding: 0
                cornerRadius: themeManager.buttonRadius
                font.pixelSize: 12
                iconName: "star"; iconSize: 13
                flat: chrome.activePage !== "settings"
                highlighted: chrome.activePage === "settings"
                text: chrome.width >= 1080 ? qsTr("外观") : ""
                Accessible.name: qsTr("外观与平台首页设置")
                ToolTip.visible: hovered
                ToolTip.text: qsTr("外观风格与平台首页设置")
                ToolTip.delay: 300
                onClicked: chrome.appearanceSettingsRequested()
            }

            MipoButton {
                id: mcpActivityButton
                visible: !chrome.aiZoneHeaderMode
                implicitWidth: text.length > 0 ? Math.max(64, contentItem.implicitWidth + leftPadding + rightPadding) : 30
                implicitHeight: 28
                leftPadding: text.length > 0 ? 9 : 7
                rightPadding: text.length > 0 ? 9 : 7
                topPadding: 0; bottomPadding: 0; cornerRadius: 8; font.pixelSize: 12; iconName: "agent"
                highlighted: chrome.aiZoneOpen || chrome.aiZoneActive
                variant: chrome.aiZoneOpen ? "primary" : ""
                text: (!chrome.embeddedInAppMode || chrome.width >= 1340)
                    ? (chrome.aiZoneOpen ? qsTr("收起 AI 操作区") : qsTr("AI 操作区"))
                    : ""
                Accessible.name: qsTr("AI 操作区")
                onClicked: chrome.aiZoneToggleRequested()
                ToolTip.visible: hovered
                ToolTip.text: qsTr("全屏展开/收起独立 AI 操作区（AI 仅在该区域内操控本软件，不干扰您的主工作区）")
                ToolTip.delay: 300
            }

            RefreshButton {
                id: currentPageRefreshButton
                objectName: "topBarRefreshButton"
                iconOnly: true
                implicitWidth: 28; implicitHeight: 28; cornerRadius: 7
                text: chrome.tr("nav.refreshCurrentPage", "刷新当前页面")
                loading: chrome.pageLoading
                enabled: !loading
                onRefreshRequested: chrome.refreshRequested()
            }
        }

        // Persistent Notification & Account Controls
        RowLayout {
            id: rightUtilityRow
            visible: !chrome.entryGate && !chrome.focusedAppMode
            spacing: 4

            MipoButton {
                id: notificationButton
                objectName: "topBarBellButton"
                readonly property bool showUpdatePill: chrome.bellHasUpdatePill
                readonly property string pillLabel: {
                    if (chrome.mainUpdateReady) {
                        return chrome.mainUpdateLatestVersion.length > 0
                            ? ("v" + chrome.mainUpdateLatestVersion)
                            : qsTr("新版本");
                    }
                    if (chrome.mainUpdateInProgress) {
                        return chrome.mainUpdateProgress > 0
                            ? (qsTr("下载中 ") + chrome.mainUpdateProgress + "%")
                            : qsTr("更新");
                    }
                    if (chrome.mainUpdateLatestVersion.length > 0 && chrome.updateBadgeCount <= 1) {
                        return "v" + chrome.mainUpdateLatestVersion;
                    }
                    return qsTr("更新") + (chrome.updateBadgeCount > 0 ? (" " + chrome.updateBadgeCount) : "");
                }
                implicitWidth: showUpdatePill ? Math.max(70, bellContentRow.implicitWidth + 16) : 28
                implicitHeight: 28
                leftPadding: showUpdatePill ? 8 : 0
                rightPadding: showUpdatePill ? 8 : 0
                topPadding: 0
                bottomPadding: 0
                cornerRadius: showUpdatePill ? 14 : 7
                flat: !showUpdatePill
                highlighted: showUpdatePill
                accentColor: chrome.mainUpdateReady ? themeManager.colors.success : themeManager.colors.accent
                accentSurfaceColor: chrome.mainUpdateReady ? themeManager.colors.successSurface : themeManager.colors.accentSurface
                Accessible.name: chrome.updateBadgeCount > 0
                    ? (qsTr("通知 · 有 ") + chrome.updateBadgeCount + qsTr(" 项更新可用"))
                    : chrome.tr("notifications.title", "通知")
                ToolTip.visible: hovered
                ToolTip.text: chrome.updateBadgeCount > 0
                    ? (qsTr("通知 · 有 ") + chrome.updateBadgeCount + qsTr(" 项更新可用"))
                    : chrome.tr("notifications.title", "通知")
                ToolTip.delay: 300
                onClicked: chrome.notificationRequested()

                contentItem: Item {
                    RowLayout {
                        id: bellContentRow
                        anchors.centerIn: parent
                        spacing: 5
                        Icon {
                            name: "bell"
                            size: notificationButton.showUpdatePill ? 14 : 16
                            color: notificationButton.showUpdatePill
                                ? (chrome.mainUpdateReady ? themeManager.colors.success : themeManager.colors.accentText)
                                : (notificationButton.hovered ? themeManager.colors.text : themeManager.colors.textSecondary)
                        }
                        Label {
                            visible: notificationButton.showUpdatePill
                            text: notificationButton.pillLabel
                            color: chrome.mainUpdateReady ? themeManager.colors.success : themeManager.colors.accentText
                            font.pixelSize: 11
                            font.bold: true
                        }
                        Rectangle {
                            visible: notificationButton.showUpdatePill && chrome.updateBadgeCount > 0 && !chrome.mainUpdateInProgress
                            width: 15
                            height: 15
                            radius: 7.5
                            color: chrome.mainUpdateReady ? themeManager.colors.success : themeManager.colors.danger
                            Label {
                                anchors.centerIn: parent
                                text: chrome.updateBadgeCount > 9 ? "9+" : String(chrome.updateBadgeCount)
                                color: "#ffffff"
                                font.pixelSize: 9
                                font.bold: true
                            }
                        }
                    }
                    Rectangle {
                        visible: !notificationButton.showUpdatePill && chrome.signedIn && chrome.hasAlerts
                        width: 7
                        height: 7
                        radius: 3.5
                        anchors.right: parent.right
                        anchors.top: parent.top
                        anchors.rightMargin: 4
                        anchors.topMargin: 4
                        color: themeManager.colors.accent
                        border.width: 1.5
                        border.color: themeManager.colors.chrome
                    }
                }
            }

            Item {
                id: accountButton
                Layout.preferredWidth: 32; Layout.preferredHeight: 32
                Accessible.role: Accessible.Button; Accessible.name: chrome.accountTooltipText()

                readonly property bool hasAvatar: chrome.signedIn || chrome.guestMode || (chrome.avatar.length > 0 && chrome.avatar !== "person")

                Rectangle {
                    id: avatarStatusRing
                    anchors.centerIn: parent
                    width: 30; height: 30; radius: 15
                    color: "transparent"
                    border.width: chrome.connectionState !== "none" ? 2 : (chrome.accountMenuOpen ? 1.5 : 1)
                    border.color: chrome.connectionStateColor()
                    opacity: 1.0

                    Behavior on border.color {
                        enabled: !themeManager.reducedMotion
                        ColorAnimation { duration: 180; easing.type: Easing.OutCubic }
                    }

                    SequentialAnimation {
                        running: chrome.connectionState === "connecting" && !themeManager.reducedMotion
                        loops: Animation.Infinite
                        onRunningChanged: if (!running) avatarStatusRing.opacity = 1.0
                        NumberAnimation { target: avatarStatusRing; property: "opacity"; to: 0.42; duration: 700; easing.type: Easing.InOutSine }
                        NumberAnimation { target: avatarStatusRing; property: "opacity"; to: 1.0; duration: 700; easing.type: Easing.InOutSine }
                    }
                }

                Rectangle {
                    id: avatarCircle
                    anchors.centerIn: parent; width: 24; height: 24; radius: 12
                    color: accountButton.hasAvatar
                        ? (accountMouse.pressed ? Qt.darker(themeManager.colors.accentSurface, 1.12) : themeManager.colors.accentSurface)
                        : (accountMouse.containsMouse || chrome.accountMenuOpen ? themeManager.colors.hover : themeManager.colors.surfaceRaised)
                    border.width: chrome.connectionState === "none" ? 1 : 0
                    border.color: chrome.accountMenuOpen
                        ? themeManager.colors.accent
                        : (accountButton.hasAvatar || accountMouse.containsMouse ? themeManager.colors.accentBorder : themeManager.colors.border)

                    Behavior on color { enabled: !themeManager.reducedMotion; ColorAnimation { duration: 130; easing.type: Easing.OutCubic } }

                    Image {
                        anchors.fill: parent; anchors.margins: 1
                        visible: chrome.isAvatarUrl(chrome.avatar)
                        source: chrome.isAvatarUrl(chrome.avatar) ? chrome.avatar : ""
                        fillMode: Image.PreserveAspectCrop; asynchronous: true; mipmap: true
                    }

                    Text {
                        anchors.centerIn: parent
                        visible: accountButton.hasAvatar && !chrome.isAvatarUrl(chrome.avatar)
                        text: chrome.avatarEmoji(chrome.avatar); font.pixelSize: 13
                    }

                    Icon {
                        anchors.centerIn: parent
                        visible: !accountButton.hasAvatar && !chrome.isAvatarUrl(chrome.avatar)
                        name: "user"; size: 13
                        color: chrome.accountMenuOpen ? themeManager.colors.accent : themeManager.colors.textSecondary
                    }
                }

                MouseArea {
                    id: accountMouse
                    anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                    onClicked: chrome.accountRequested()
                }

                ToolTip.visible: accountMouse.containsMouse; ToolTip.text: chrome.accountTooltipText(); ToolTip.delay: 350
            }
        }
    }

    AppLauncherPopup {
        id: appLauncher
        x: chrome.macOS ? 76 : 12; y: chrome.height + 6
        adminMode: chrome.adminMode; signedIn: chrome.signedIn; accountRole: chrome.accountRole
        allowAppMarket: chrome.allowAppMarket; appMarketLicensed: chrome.appMarketLicensed; allowSkillMarket: chrome.allowSkillMarket
        proIncludesPaidSubapps: chrome.proIncludesPaidSubapps
        catalogBillingById: chrome.catalogBillingById
        unlockedSubApps: chrome.unlockedSubApps
        hasReturnApp: chrome.returnEmbeddedApp !== null
        activeApp: chrome.activeApp
        activeEmbeddedAppId: chrome.activeEmbeddedApp
            ? String(chrome.activeEmbeddedApp.id || "")
            : (chrome.returnEmbeddedApp ? String(chrome.returnEmbeddedApp.id || "") : "")
        onMarketRequested: { appLauncher.close(); chrome.appSelected("market") }
        onPlatformHomeRequested: { appLauncher.close(); chrome.platformHomeRequested() }
        onAppOpenRequested: function(appData) {
            var payload = Object.assign({}, appData);
            appLauncher.close();
            chrome.embeddedAppRequested(payload);
        }
        onAppExternalLaunchRequested: function(appData) {
            var payload = Object.assign({}, appData);
            appLauncher.close();
            chrome.standaloneAppLaunchRequested(payload);
        }
        onAppToggleDefaultRequested: function(appData) {
            var payload = Object.assign({}, appData);
            chrome.appToggleDefaultRequested(payload);
            Qt.callLater(function() { if (appLauncher.visible) appLauncher.refreshApps(); });
        }
        onAppShortcutRequested: function(appData) {
            var payload = Object.assign({}, appData);
            if (!payload.standaloneShortcutCreated) {
                chrome.standaloneShortcutCreateRequested(payload);
                Qt.callLater(function() { if (appLauncher.visible) appLauncher.refreshApps(); });
                return;
            }
            appLauncher.close();
            focusedShortcutPopup.targetApp = payload;
            focusedShortcutPopup.showOpenStandalone = !chrome.standaloneMode;
            focusedShortcutPopup.x = chrome.macOS ? 76 : 12;
            focusedShortcutPopup.y = chrome.height + 6;
            focusedShortcutPopup.open();
        }
        onAppStopRequested: function(appData) {
            var payload = Object.assign({}, appData);
            chrome.appStopRequested(payload);
            Qt.callLater(function() { if (appLauncher.visible) appLauncher.refreshApps(); });
        }
        onAppUninstallRequested: function(appData) {
            var payload = Object.assign({}, appData);
            appLauncher.close();
            chrome.appUninstallRequested(payload);
        }
    }

    StandaloneShortcutPopup {
        id: focusedShortcutPopup
        x: Math.max(12, chrome.width - width - 16)
        y: chrome.height + 6
        width: 224
        targetApp: chrome.activeEmbeddedApp
        showOpenStandalone: !chrome.standaloneMode
        onOpenStandaloneRequested: function(appData) { chrome.standaloneAppLaunchRequested(appData); }
        onRevealRequested: function(appData) { chrome.standaloneShortcutRevealRequested(appData); }
        onCreateRequested: function(appData) { chrome.standaloneShortcutCreateRequested(appData); }
        onRemoveRequested: function(appData) { chrome.standaloneShortcutRemoveRequested(appData); }
    }

    Popup {
        id: standaloneCloseActionPopup
        x: Math.max(12, chrome.width - width - 16)
        y: chrome.height + 6
        width: 316
        padding: 14
        modal: false
        focus: true
        popupType: Qt.platform.os === "osx" ? Popup.Window : Popup.Item
        closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside

        readonly property string currentCloseMode: (typeof windowController !== "undefined" && windowController)
            ? String(windowController.externalAppCloseAction || "ask")
            : "ask"

        background: Rectangle {
            radius: 14
            color: themeManager.colors.surfaceElevated
            border.color: themeManager.colors.borderStrong
            border.width: 1
            layer.enabled: true
            layer.effect: MultiEffect {
                shadowEnabled: true
                shadowColor: themeManager.colors.shadow
                shadowBlur: 0.45
                shadowVerticalOffset: 8
            }
        }

        contentItem: ColumnLayout {
            spacing: 10

            RowLayout {
                Layout.fillWidth: true
                spacing: 10
                Rectangle {
                    Layout.preferredWidth: 28
                    Layout.preferredHeight: 28
                    radius: 8
                    color: themeManager.colors.accentSurface
                    border.color: themeManager.colors.accentBorder
                    Icon {
                        anchors.centerIn: parent
                        name: "settings"
                        size: 14
                        color: themeManager.colors.accent
                    }
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2
                    Label {
                        Layout.fillWidth: true
                        text: qsTr("关闭按钮行为")
                        color: themeManager.colors.text
                        font.pixelSize: 13
                        font.bold: true
                    }
                    Label {
                        Layout.fillWidth: true
                        text: qsTr("设置点击当前子应用关闭按钮时的默认操作")
                        color: themeManager.colors.muted
                        font.pixelSize: 11
                        wrapMode: Text.WordWrap
                    }
                }
            }

            Rectangle {
                Layout.fillWidth: true
                height: 1
                color: themeManager.colors.borderSubtle
            }

            Repeater {
                model: [
                    {
                        key: "ask",
                        icon: "warning",
                        label: qsTr("每次询问"),
                        desc: qsTr("关闭时弹窗确认，避免误关闭工作窗口")
                    },
                    {
                        key: "minimize",
                        icon: "win-minimize",
                        label: qsTr("最小化到系统托盘"),
                        desc: qsTr("隐藏窗口并缩至托盘后台运行，点击托盘可恢复")
                    },
                    {
                        key: "quit",
                        icon: "win-close",
                        label: qsTr("直接退出子应用"),
                        desc: qsTr("立即关闭窗口并结束当前子应用进程")
                    }
                ]
                delegate: Rectangle {
                    id: closeModeOpt
                    required property var modelData
                    readonly property bool selected: standaloneCloseActionPopup.currentCloseMode === closeModeOpt.modelData.key
                    Layout.fillWidth: true
                    implicitHeight: closeModeRow.implicitHeight + 16
                    radius: 10
                    color: closeModeOpt.selected
                        ? themeManager.colors.accentSurface
                        : (closeOptHover.containsMouse ? themeManager.colors.hover : themeManager.colors.surfaceRaised)
                    border.width: 1
                    border.color: closeModeOpt.selected
                        ? themeManager.colors.accent
                        : (closeOptHover.containsMouse ? themeManager.colors.borderStrong : themeManager.colors.borderSubtle)

                    RowLayout {
                        id: closeModeRow
                        anchors.fill: parent
                        anchors.margins: 8
                        spacing: 10

                        Rectangle {
                            Layout.preferredWidth: 28
                            Layout.preferredHeight: 28
                            radius: 8
                            color: closeModeOpt.selected ? themeManager.colors.accent : themeManager.colors.surface
                            border.color: closeModeOpt.selected ? themeManager.colors.accent : themeManager.colors.borderSubtle
                            Icon {
                                anchors.centerIn: parent
                                name: closeModeOpt.modelData.icon
                                size: 14
                                color: closeModeOpt.selected ? themeManager.colors.accentOnSolid : themeManager.colors.textSecondary
                            }
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2
                            Label {
                                Layout.fillWidth: true
                                text: closeModeOpt.modelData.label
                                color: closeModeOpt.selected ? themeManager.colors.accentText : themeManager.colors.text
                                font.pixelSize: 12
                                font.weight: closeModeOpt.selected ? Font.Bold : Font.Medium
                            }
                            Label {
                                Layout.fillWidth: true
                                text: closeModeOpt.modelData.desc
                                color: themeManager.colors.muted
                                font.pixelSize: 11
                                wrapMode: Text.WordWrap
                            }
                        }

                        Icon {
                            visible: closeModeOpt.selected
                            name: "checkbox"
                            size: 16
                            color: themeManager.colors.accent
                        }
                    }

                    MouseArea {
                        id: closeOptHover
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: {
                            if (typeof windowController !== "undefined" && windowController && typeof windowController.setExternalAppCloseAction === "function") {
                                windowController.setExternalAppCloseAction(closeModeOpt.modelData.key);
                            }
                            standaloneCloseActionPopup.close();
                            chrome.operationCompleted(qsTr("已更新外部子应用关闭行为：") + closeModeOpt.modelData.label);
                        }
                    }
                }
            }
        }
    }

    Popup {
        id: openIdeWindowsPopup
        x: Math.max(12, chrome.width - width - 16)
        y: chrome.height + 6
        width: 340
        padding: 12
        modal: false
        focus: true
        popupType: Qt.platform.os === "osx" ? Popup.Window : Popup.Item
        closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
        background: Rectangle {
            radius: 12
            color: themeManager.colors.surfaceElevated
            border.color: themeManager.colors.borderStrong
            border.width: 1
            layer.enabled: true
            layer.effect: MultiEffect {
                shadowEnabled: true
                shadowColor: themeManager.colors.shadow
                shadowBlur: 0.45
                shadowVerticalOffset: 8
            }
        }
        contentItem: ColumnLayout {
            spacing: 8
            RowLayout {
                Layout.fillWidth: true
                spacing: 6
                Label {
                    text: qsTr("OpenIDE 窗口管理")
                    color: themeManager.colors.text
                    font.pixelSize: 13
                    font.bold: true
                    Layout.fillWidth: true
                }
                MipoBadge {
                    text: ((typeof openIdeWindowManager !== "undefined" && openIdeWindowManager) ? openIdeWindowManager.windows.length : 0) + qsTr(" 个窗口")
                    tone: "neutral"
                    compact: true
                }
            }
            RowLayout {
                Layout.fillWidth: true
                spacing: 6
                MipoButton {
                    Layout.fillWidth: true
                    implicitHeight: 30
                    variant: "primary"
                    iconName: "folder"
                    text: qsTr("在新窗口打开项目…")
                    onClicked: {
                        openIdeWindowsPopup.close();
                        chrome.openIdePickProjectWindowRequested();
                    }
                }
                MipoButton {
                    implicitHeight: 30
                    leftPadding: 10
                    rightPadding: 10
                    iconName: "plus"
                    text: qsTr("空窗口")
                    onClicked: {
                        openIdeWindowsPopup.close();
                        chrome.openIdeNewWindowRequested();
                    }
                }
            }
            Rectangle {
                Layout.fillWidth: true
                Layout.preferredHeight: 1
                color: themeManager.colors.border
            }
            Flickable {
                Layout.fillWidth: true
                Layout.preferredHeight: Math.min(260, Math.max(44, winListCol.implicitHeight))
                contentHeight: winListCol.implicitHeight
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                ColumnLayout {
                    id: winListCol
                    width: parent.width
                    spacing: 4
                    Repeater {
                        model: (typeof openIdeWindowManager !== "undefined" && openIdeWindowManager) ? openIdeWindowManager.windows : []
                        delegate: Rectangle {
                            Layout.fillWidth: true
                            implicitHeight: 46
                            radius: 8
                            color: ideWinRowHover.containsMouse ? themeManager.colors.surfaceHover : themeManager.colors.surface
                            border.color: modelData.active ? themeManager.colors.accent : themeManager.colors.border
                            border.width: 1

                            MouseArea {
                                id: ideWinRowHover
                                anchors.fill: parent
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                onClicked: {
                                    openIdeWindowsPopup.close();
                                    if (typeof openIdeWindowManager !== "undefined" && openIdeWindowManager) {
                                        openIdeWindowManager.focusWindow({ windowId: String(modelData.windowId || "") });
                                    }
                                }
                            }

                            RowLayout {
                                anchors.fill: parent
                                anchors.leftMargin: 10
                                anchors.rightMargin: 8
                                spacing: 8
                                Rectangle {
                                    width: 8
                                    height: 8
                                    radius: 4
                                    color: modelData.minimized
                                        ? themeManager.colors.warning
                                        : (modelData.active ? themeManager.colors.success : themeManager.colors.accent)
                                }
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 1
                                    RowLayout {
                                        Layout.fillWidth: true
                                        spacing: 6
                                        Label {
                                            text: String(modelData.projectName || modelData.title || "MIPO openIDE")
                                            color: themeManager.colors.text
                                            font.pixelSize: 12
                                            font.bold: true
                                            elide: Text.ElideRight
                                            Layout.fillWidth: true
                                        }
                                        MipoBadge {
                                            text: modelData.isEmbedded ? qsTr("主窗口") : qsTr("独立窗口")
                                            tone: modelData.isEmbedded ? "neutral" : "info"
                                            compact: true
                                        }
                                    }
                                    Label {
                                        text: modelData.project ? String(modelData.project) : qsTr("欢迎页 / 未打开项目")
                                        color: themeManager.colors.muted
                                        font.pixelSize: 10
                                        elide: Text.ElideMiddle
                                        Layout.fillWidth: true
                                    }
                                }
                                MipoIconButton {
                                    visible: !modelData.isEmbedded
                                    iconName: "minus"
                                    iconSize: 12
                                    implicitWidth: 24
                                    implicitHeight: 24
                                    accessibleLabel: qsTr("关闭此窗口")
                                    onClicked: {
                                        if (typeof openIdeWindowManager !== "undefined" && openIdeWindowManager) {
                                            openIdeWindowManager.requestWindowAction(String(modelData.windowId || ""), "close");
                                        }
                                    }
                                }
                            }
                        }
                    }
                    Label {
                        visible: (typeof openIdeWindowManager === "undefined" || !openIdeWindowManager || openIdeWindowManager.windows.length === 0)
                        text: qsTr("当前暂无已注册的 OpenIDE 窗口")
                        color: themeManager.colors.muted
                        font.pixelSize: 12
                        Layout.alignment: Qt.AlignHCenter
                        Layout.topMargin: 8
                        Layout.bottomMargin: 8
                    }
                }
            }
        }
    }
}
