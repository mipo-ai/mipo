import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "LocaleStrings.js" as Strings

Item {
    id: page

    property bool signedIn: false
    property bool proLicensed: false
    property bool allowAppMarket: false
    property bool allowCustomServer: false
    property bool syncingCloud: false
    property string requestedSection: ""
    property string email: ""
    property string username: ""
    property string displayName: ""
    property string accountRole: ""
    property bool superAdmin: false
    readonly property bool adminMode: signedIn && superAdmin
    property string server: ""
    property string deviceId: ""
    property string deviceName: ""
    property bool deviceBound: false
    property var hostResults: ({})
    property var connections: []
    property var devices: []
    property bool updateInstallPending: false
    property bool updateRestartPending: false
    property string notice: ""
    property string activeSection: "appearance"
    property var catalog: localeManager.catalog

    readonly property bool compactLayout: width < 820
    readonly property bool hasCloudSync: typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasCloudSync

    signal routeRequested(string route)
    signal refreshRequested()
    signal hostRequested(string method, var payload)
    signal signOutRequested()
    signal signInRequested()
    signal syncNowRequested()
    signal beginnerGuideRequested()
    signal bindEmailRequested(string reason)
    signal operationCompleted(string message)

    function handleHostFailure(method, message) {
        var m = String(method || "");
        if (m.indexOf("feedback.") === 0 && typeof settingsFeedbackCard !== "undefined" && settingsFeedbackCard) {
            settingsFeedbackCard.handleHostFailure(m, message);
        }
    }

    onRequestedSectionChanged: {
        var resolved = resolveSectionId(requestedSection);
        if (resolved.length > 0) {
            activeSection = resolved;
        }
    }

    onHostResultsChanged: {
        var st = page.updateState();
        if (st !== "idle" && st !== "available") {
            updateInstallPending = false;
        } else if (hostResults && hostResults["app.update.status"] && hostResults["app.update.status"].errorCode) {
            updateInstallPending = false;
        }
    }

    function info() { return page.hostResults && page.hostResults["memory.info"] ? page.hostResults["memory.info"] : ({}); }
    function updateInfo() {
        if (!page.hostResults) return ({});
        return page.hostResults["app.update.status"]
            || page.hostResults["app.update.install"]
            || page.hostResults["app.update.check"]
            || ({});
    }
    function currentVersionText() {
        var u = page.updateInfo();
        if (u && u.currentVersion) return "v" + String(u.currentVersion);
        if (page.info().version) return "v" + String(page.info().version);
        return Qt.application.version ? ("v" + Qt.application.version) : "v2.2.1";
    }
    function updateState() {
        return String(page.updateInfo().state || "idle");
    }
    function updateAvailable() {
        return Boolean(page.updateInfo().updateAvailable);
    }
    function updateInProgress() {
        var st = page.updateState();
        return page.updateInstallPending || page.updateRestartPending || st === "downloading" || st === "verifying" || st === "restarting";
    }
    function updateReadyToRestart() {
        var info = page.updateInfo();
        if (page.updateState() !== "ready_to_restart") return false;
        if (info.verified !== true) return false;
        if (Number(info.progressPercent || 0) < 100) return false;
        var dl = Number(info.downloadedBytes || 0);
        var total = Number(info.totalBytes || 0);
        if (dl <= 0 || (total > 0 && dl < total)) return false;
        return Boolean(info.stagedPath) && Boolean(info.installScriptPath);
    }
    function updateBadgeText() {
        if (page.updateReadyToRestart()) return page.tr("settings.updateReady", "已下载完成，待重启");
        var st = page.updateState();
        if (st === "checking") return page.tr("settings.updateChecking", "检查中…");
        if (st === "paused") return Strings.format(page.tr("settings.updatePausedPct", "已暂停 %1%"), Number(page.updateInfo().progressPercent || 0));
        if (st === "downloading" || page.updateInstallPending) return Strings.format(page.tr("settings.updateDownloadingPct", "下载中 %1%"), Number(page.updateInfo().progressPercent || 0));
        if (st === "verifying") return page.tr("settings.updateVerifying", "正在校验完整性…");
        if (st === "restarting") return page.tr("settings.updateRestarting", "正在重启更新…");
        if (st === "available") return Strings.format(page.tr("settings.updateFoundVersion", "发现新版本 v%1"), String(page.updateInfo().latestVersion || ""));
        if (st === "major_upgrade_blocked") return page.tr("settings.updateMajorBlocked", "需开启大版本更新权限");
        if (st === "up_to_date") return page.tr("settings.updateUpToDate", "已是最新版本");
        if (st === "failed") return page.tr("settings.updateFailed", "检查或更新失败");
        return page.tr("settings.updateIdle", "内部更新就绪");
    }
    function updateBadgeTone() {
        if (page.updateReadyToRestart()) return "success";
        var st = page.updateState();
        if (st === "available") return "accent";
        if (st === "paused" || st === "major_upgrade_blocked") return "warning";
        if (st === "downloading" || st === "verifying" || st === "restarting" || st === "checking" || page.updateInstallPending) return "info";
        if (st === "up_to_date") return "success";
        if (st === "failed") return "danger";
        return "neutral";
    }
    function storage() { return page.info().securityStorage || ({}); }
    function storageText() {
        if (!page.info().securityStorage) return page.tr("settings.detecting", "检测中");
        if (page.storage().uses_keychain === true) return page.tr("settings.storageKeychain", "系统钥匙串保护");
        return page.storage().available ? page.tr("settings.storageShared", "共享安全存储") : page.tr("settings.storageSession", "仅当前进程保留");
    }
    function tr(key, fallback) { return Strings.text(page.catalog, key, fallback); }
    function localizeMsg(code, raw) {
        if (typeof localeManager !== "undefined" && localeManager && typeof localeManager.translateMessage === "function") {
            return localeManager.translateMessage(String(code || ""), String(raw || ""));
        }
        return String(raw || "");
    }
    function sectionList() {
        var isOfflineEd = typeof mipoOfflineEdition === "boolean" && mipoOfflineEdition === true;
        var list = [
            {
                id: "appearance",
                icon: "settings",
                title: page.tr("settings.nav.appearance", "外观与显示"),
                subtitle: page.tr("settings.nav.appearanceDesc", "主题、动效、图谱速度与语言"),
                badgeDot: false
            },
            {
                id: "general",
                icon: "bolt",
                title: page.tr("settings.nav.general", "通用与行为"),
                subtitle: page.tr("settings.nav.generalDesc", "开机自启、定时刷新与关闭动作"),
                badgeDot: false
            },
            {
                id: "security",
                icon: "lock",
                title: page.tr("settings.nav.security", "安全管理"),
                subtitle: page.tr("settings.nav.securityDesc", "数据加密、解锁密码与安全备份"),
                badgeDot: false
            }
        ];
        if (!isOfflineEd) {
            list.push({
                id: "apps",
                icon: "window",
                title: page.tr("settings.nav.apps", "应用与启动"),
                subtitle: page.tr("settings.nav.appsDesc", "默认打开应用、菜单排序与目录"),
                badgeDot: false
            });
            list.push({
                id: "license",
                icon: "key",
                title: page.tr("settings.nav.license", "授权管理"),
                subtitle: (page.proLicensed || page.allowAppMarket || page.superAdmin)
                    ? page.tr("settings.nav.licenseActiveDesc", "已激活单机永久授权 · 应用市场与自建服务器")
                    : page.tr("settings.nav.licenseTrialDesc", "前 3 个月免费使用 · 到期需激活永久授权"),
                badgeDot: false
            });
            list.push({
                id: "updates",
                icon: "sync",
                title: page.tr("settings.nav.updates", "软件更新"),
                subtitle: page.currentVersionText() + " · " + page.updateBadgeText(),
                badgeDot: page.updateAvailable() || page.updateReadyToRestart()
            });
            list.push({
                id: "feedback",
                icon: "evidence",
                title: page.tr("settings.nav.feedback", "问题反馈与日志"),
                subtitle: page.tr("settings.nav.feedbackDesc", "提交问题建议、手动发送问题日志与查看回复"),
                badgeDot: false
            });
        }
        list.push({
            id: "about",
            icon: "shield",
            title: page.tr("settings.nav.about", "关于我们"),
            subtitle: page.tr("settings.nav.aboutDesc", "版本信息、隐私政策、协议与开源致谢"),
            badgeDot: false
        });
        return list;
    }
    function resolveSectionId(candidate) {
        var req = String(candidate || "").trim();
        if (req.length === 0) return "";
        if (req === "sync" || req === "vault") return "security";
        var list = sectionList();
        for (var i = 0; i < list.length; i++) {
            if (list[i].id === req) return req;
        }
        return list.length > 0 ? list[0].id : "appearance";
    }
    function activeSectionMeta() {
        var list = sectionList();
        for (var i = 0; i < list.length; i++) {
            if (list[i].id === page.activeSection) return list[i];
        }
        return list[0];
    }

    Component.onCompleted: {
        page.hostRequested("app.update.status", {});
        page.hostRequested("license.status", {});
        page.hostRequested("server.config.get", {});
        var initial = page.resolveSectionId(page.requestedSection);
        if (initial.length > 0) {
            page.activeSection = initial;
        }
    }
    onVisibleChanged: {
        if (visible) {
            page.hostRequested("app.update.status", {});
            page.hostRequested("license.status", {});
            page.hostRequested("server.config.get", {});
            var initial = page.resolveSectionId(page.requestedSection);
            if (initial.length > 0) {
                page.activeSection = initial;
            }
        }
    }
    Timer {
        interval: 900
        repeat: true
        running: page.visible && (page.updateInProgress() || page.updateState() === "checking")
        onTriggered: page.hostRequested("app.update.status", {})
    }

    Rectangle { anchors.fill: parent; color: themeManager.colors.canvas }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: Math.min(24, Math.max(12, Math.min(parent.width, parent.height) / 24))
        spacing: 16

        // Top Page Header
        RowLayout {
            Layout.fillWidth: true
            spacing: 12

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 3
                Label {
                    text: page.tr("settings.title", "设置")
                    color: themeManager.colors.text
                    font.pixelSize: 24
                    font.bold: true
                }
                Label {
                    text: page.tr("settings.subtitle", "按分类管理外观显示、系统行为、本机应用、授权安全、软件更新、问题反馈与关于我们")
                    color: themeManager.colors.muted
                    font.pixelSize: 12
                }
            }

            MipoBadge {
                visible: page.notice.length > 0
                text: page.localizeMsg("", page.notice)
                tone: "info"
                compact: true
            }
        }

        // Compact Top Pill Bar (narrow viewports — Scheme 3: active expands text, inactive distinct icons + tooltip)
        Flickable {
            visible: page.compactLayout
            Layout.fillWidth: true
            Layout.preferredHeight: 34
            contentWidth: compactNavStrip.implicitWidth
            clip: true

            MipoIconTabStrip {
                id: compactNavStrip
                anchors.verticalCenter: parent.verticalCenter
                activeKey: page.activeSection
                items: page.sectionList().map(function(sec) {
                    return {
                        key: sec.id,
                        icon: sec.icon,
                        label: sec.title,
                        badgeDot: sec.badgeDot === true
                    };
                })
                onItemSelected: function(key) { page.activeSection = String(key); }
            }
        }

        // Split Body: Left Category Navigation + Right Focused Content
        RowLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 20

            // Left Category Navigation Rail
            MipoCard {
                visible: !page.compactLayout
                Layout.preferredWidth: 248
                Layout.fillHeight: true
                radius: 16

                ColumnLayout {
                    anchors.fill: parent
                    anchors.margins: 10
                    spacing: 6

                    Repeater {
                        model: page.sectionList()
                        delegate: Rectangle {
                            id: navItem
                            required property var modelData
                            readonly property bool selected: page.activeSection === modelData.id
                            Layout.fillWidth: true
                            implicitHeight: 58
                            radius: 12
                            color: selected
                                ? themeManager.colors.accentSurface
                                : (navMouse.containsMouse ? themeManager.colors.hover : "transparent")
                            border.width: selected ? 1 : 0
                            border.color: themeManager.colors.accentBorder

                            // Subtle active accent bar on left edge
                            Rectangle {
                                visible: navItem.selected
                                anchors.left: parent.left
                                anchors.verticalCenter: parent.verticalCenter
                                anchors.leftMargin: 3
                                width: 3
                                height: 24
                                radius: 1.5
                                color: themeManager.colors.accentSolid
                            }

                            RowLayout {
                                anchors.fill: parent
                                anchors.leftMargin: 12
                                anchors.rightMargin: 12
                                spacing: 11

                                Rectangle {
                                    Layout.preferredWidth: 32
                                    Layout.preferredHeight: 32
                                    radius: 9
                                    color: navItem.selected
                                        ? themeManager.colors.accentSolid
                                        : (navMouse.containsMouse ? themeManager.colors.surfaceElevated : themeManager.colors.surfaceMuted)
                                    border.width: navItem.selected ? 0 : 1
                                    border.color: themeManager.colors.borderSubtle
                                    Icon {
                                        anchors.centerIn: parent
                                        name: navItem.modelData.icon
                                        size: 16
                                        color: navItem.selected ? themeManager.colors.accentOnSolid : themeManager.colors.textSecondary
                                    }
                                }

                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2
                                    RowLayout {
                                        Layout.fillWidth: true
                                        spacing: 6
                                        Label {
                                            text: navItem.modelData.title
                                            color: navItem.selected ? themeManager.colors.accentText : themeManager.colors.text
                                            font.pixelSize: 13
                                            font.weight: navItem.selected ? Font.DemiBold : Font.Medium
                                            elide: Text.ElideRight
                                        }
                                        Rectangle {
                                            visible: navItem.modelData.badgeDot === true
                                            width: 7
                                            height: 7
                                            radius: 3.5
                                            color: themeManager.colors.danger
                                        }
                                        Item { Layout.fillWidth: true }
                                    }
                                    Label {
                                        Layout.fillWidth: true
                                        text: navItem.modelData.subtitle
                                        color: navItem.selected ? themeManager.colors.textSecondary : themeManager.colors.muted
                                        font.pixelSize: 11
                                        elide: Text.ElideRight
                                    }
                                }
                            }

                            MouseArea {
                                id: navMouse
                                anchors.fill: parent
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                onClicked: page.activeSection = navItem.modelData.id
                            }
                        }
                    }

                    Item { Layout.fillHeight: true }

                    Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

                    RowLayout {
                        Layout.fillWidth: true
                        Layout.leftMargin: 8
                        Layout.rightMargin: 8
                        Layout.topMargin: 6
                        spacing: 8
                        Label {
                            text: "MIPO AI"
                            color: themeManager.colors.muted
                            font.pixelSize: 11
                            font.bold: true
                        }
                        Item { Layout.fillWidth: true }
                        MipoBadge {
                            text: page.currentVersionText()
                            tone: "neutral"
                            compact: true
                        }
                    }
                }
            }

            // Right Content Scroll Pane
            ScrollView {
                id: settingsScroll
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                contentWidth: availableWidth

                ColumnLayout {
                    id: settingsColumn
                    width: Math.min(settingsScroll.availableWidth, 920)
                    spacing: 16

                    // Active Section Title Banner
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 10
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2
                            Label {
                                text: page.activeSectionMeta().title
                                color: themeManager.colors.text
                                font.pixelSize: 18
                                font.bold: true
                            }
                            Label {
                                text: page.activeSectionMeta().subtitle
                                color: themeManager.colors.muted
                                font.pixelSize: 12
                            }
                        }
                    }

                    // SECTION 1: Appearance & Display
                    MipoCard {
                        visible: page.activeSection === "appearance"
                        Layout.fillWidth: true
                        implicitHeight: appearanceCol.implicitHeight + 40
                        ColumnLayout {
                            id: appearanceCol
                            anchors.fill: parent
                            anchors.margins: 20
                            spacing: 16

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 12
                                Rectangle {
                                    Layout.preferredWidth: 34; Layout.preferredHeight: 34; radius: 10
                                    color: themeManager.colors.accentSurface
                                    border.color: themeManager.colors.accentBorder
                                    Icon { anchors.centerIn: parent; name: "settings"; size: 17; color: themeManager.colors.accent }
                                }
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2
                                    Label { text: page.tr("settings.appearance", "外观与主题"); color: themeManager.colors.text; font.pixelSize: 14; font.bold: true }
                                    Label { text: page.tr("settings.appearanceDesc", "跟随系统外观，或手动选择深色 Obsidian / 浅色陶瓷主题"); color: themeManager.colors.muted; font.pixelSize: 12 }
                                }
                                MipoComboBox {
                                    Layout.preferredWidth: 156
                                    model: [page.tr("settings.followSystem", "跟随系统"), page.tr("settings.light", "浅色"), page.tr("settings.dark", "深色")]
                                    currentIndex: themeManager.mode === "light" ? 1 : (themeManager.mode === "dark" ? 2 : 0)
                                    onActivated: themeManager.mode = ["system", "light", "dark"][currentIndex]
                                }
                            }

                            Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

                            RowLayout {
                                Layout.fillWidth: true
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2
                                    Label { text: page.tr("settings.reduceMotion", "减少动态效果"); color: themeManager.colors.text; font.pixelSize: 14; font.weight: Font.Medium }
                                    Label { text: themeManager.systemReducedMotion ? page.tr("settings.reduceMotionSystem", "系统辅助功能已启用") : page.tr("settings.reduceMotionDesc", "关闭过渡动画与自动旋转效果"); color: themeManager.colors.muted; font.pixelSize: 12 }
                                }
                                MipoSwitch {
                                    checked: themeManager.reducedMotionPreference || themeManager.systemReducedMotion
                                    enabled: !themeManager.systemReducedMotion
                                    onToggled: themeManager.reducedMotionPreference = checked
                                }
                            }

                            Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 14
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2
                                    RowLayout {
                                        spacing: 8
                                        Label { text: page.tr("settings.graphRotationSpeed", "记忆图谱星球自转速度"); color: themeManager.colors.text; font.pixelSize: 14; font.weight: Font.Medium }
                                        MipoBadge {
                                            text: themeManager.reducedMotion ? page.tr("settings.disabled", "已停用") : (Number(themeManager.graphRotationSpeed).toFixed(1) + "x")
                                            tone: themeManager.reducedMotion ? "neutral" : "accent"
                                            compact: true
                                        }
                                    }
                                    Label {
                                        text: themeManager.reducedMotion
                                            ? page.tr("settings.graphRotationDisabled", "已开启减少动态效果，记忆图谱自动旋转已关闭。")
                                            : page.tr("settings.graphRotationDesc", "调节 3D 记忆星球的默认自转速度；点击图谱节点时会自动暂停，取消选中后恢复自转。")
                                        color: themeManager.colors.muted
                                        font.pixelSize: 12
                                        wrapMode: Text.WordWrap
                                        Layout.fillWidth: true
                                    }
                                }
                                ColumnLayout {
                                    Layout.preferredWidth: 270
                                    spacing: 6
                                    Slider {
                                        Layout.fillWidth: true
                                        from: 0.2
                                        to: 3.0
                                        stepSize: 0.1
                                        enabled: !themeManager.reducedMotion
                                        value: themeManager.graphRotationSpeed
                                        palette.highlight: themeManager.colors.accent
                                        onMoved: themeManager.graphRotationSpeed = value
                                    }
                                    RowLayout {
                                        Layout.fillWidth: true
                                        spacing: 6
                                        Repeater {
                                            model: [
                                                {label: "0.5x", val: 0.5},
                                                {label: "1.0x", val: 1.0},
                                                {label: "1.8x", val: 1.8},
                                                {label: "2.8x", val: 2.8}
                                            ]
                                            delegate: MipoButton {
                                                required property var modelData
                                                Layout.fillWidth: true
                                                implicitHeight: 26
                                                leftPadding: 6; rightPadding: 6; topPadding: 2; bottomPadding: 2
                                                font.pixelSize: 11
                                                cornerRadius: 7
                                                enabled: !themeManager.reducedMotion
                                                highlighted: Math.abs(themeManager.graphRotationSpeed - modelData.val) < 0.06
                                                text: modelData.label
                                                onClicked: themeManager.graphRotationSpeed = modelData.val
                                            }
                                        }
                                    }
                                }
                            }

                            Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 12
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2
                                    Label { text: page.tr("settings.language", "界面语言"); color: themeManager.colors.text; font.pixelSize: 14; font.weight: Font.Medium }
                                    Label { text: page.tr("settings.languageHint", "记忆内容默认以英文保存；界面语言不会改写原始记忆。"); color: themeManager.colors.muted; font.pixelSize: 12; wrapMode: Text.WordWrap; Layout.fillWidth: true }
                                }
                                MipoComboBox {
                                    Layout.preferredWidth: 186
                                    textRole: "name"
                                    valueRole: "code"
                                    model: localeManager.supportedLanguages()
                                    currentIndex: {
                                        if (localeManager.followsSystemLanguage) return 0;
                                        var options = localeManager.supportedLanguages();
                                        for (var i = 0; i < options.length; i++) if (options[i].code === localeManager.language) return i;
                                        return 0;
                                    }
                                    onActivated: localeManager.language = currentValue
                                }
                            }
                        }
                    }

                    // SECTION 2: General & System Behavior
                    MipoCard {
                        visible: page.activeSection === "general"
                        Layout.fillWidth: true
                        implicitHeight: generalCol.implicitHeight + 40
                        ColumnLayout {
                            id: generalCol
                            anchors.fill: parent
                            anchors.margins: 20
                            spacing: 16

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 12
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2
                                    Label { text: page.tr("settings.autoStart", "开机自启"); color: themeManager.colors.text; font.pixelSize: 14; font.weight: Font.Medium }
                                    Label { text: page.tr("settings.autoStartHint", "登录系统时自动启动 MIPO AI（支持 macOS / Windows / Linux）"); color: themeManager.colors.muted; font.pixelSize: 12; wrapMode: Text.WordWrap; Layout.fillWidth: true }
                                }
                                MipoSwitch {
                                    checked: typeof windowController !== "undefined" && windowController && windowController.autoStartEnabled === true
                                    onToggled: {
                                        if (typeof windowController !== "undefined" && windowController && windowController.setAutoStartEnabled) {
                                            var res = windowController.setAutoStartEnabled(checked);
                                            page.notice = page.localizeMsg("", (res && res.message) ? String(res.message) : (checked ? qsTr("已开启开机自启") : qsTr("已关闭开机自启")));
                                        }
                                    }
                                }
                            }

                            Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 12
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2
                                    Label { text: page.tr("settings.autoRefresh", "自动定时刷新"); color: themeManager.colors.text; font.pixelSize: 14; font.weight: Font.Medium }
                                    Label { text: page.tr("settings.autoRefreshHint", "默认关闭；开启后将定时轮询同步账号状态、AI 操作记录与远程 Agent 状态（关闭时可随时手动点击刷新）"); color: themeManager.colors.muted; font.pixelSize: 12; wrapMode: Text.WordWrap; Layout.fillWidth: true }
                                }
                                MipoSwitch {
                                    checked: typeof windowController !== "undefined" && windowController && windowController.autoRefreshEnabled === true
                                    onToggled: {
                                        if (typeof windowController !== "undefined" && windowController && windowController.setAutoRefreshEnabled) {
                                            windowController.setAutoRefreshEnabled(checked);
                                            page.notice = page.localizeMsg("", checked ? qsTr("已开启自动定时刷新") : qsTr("已关闭自动定时刷新"));
                                        }
                                    }
                                }
                            }

                            Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 12
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2
                                    Label { text: page.tr("settings.closeAction", "关闭按钮行为"); color: themeManager.colors.text; font.pixelSize: 14; font.weight: Font.Medium }
                                    Label { text: page.tr("settings.closeActionHint", "点击窗口关闭按钮时，直接退出或缩小到系统托盘运行"); color: themeManager.colors.muted; font.pixelSize: 12; wrapMode: Text.WordWrap; Layout.fillWidth: true }
                                }
                                MipoComboBox {
                                    Layout.preferredWidth: 186
                                    model: [
                                        page.tr("settings.closeAsk", "每次询问"),
                                        page.tr("settings.closeTray", "最小化到系统托盘"),
                                        page.tr("settings.closeQuit", "直接退出 MIPO")
                                    ]
                                    currentIndex: windowController.closeAction === "tray" ? 1 : (windowController.closeAction === "quit" ? 2 : 0)
                                    onActivated: windowController.setCloseAction(["ask", "tray", "quit"][currentIndex])
                                }
                            }

                            Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 12
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2
                                    Label { text: qsTr("外部子应用关闭行为"); color: themeManager.colors.text; font.pixelSize: 14; font.weight: Font.Medium }
                                    Label { text: qsTr("外部打开子应用点击关闭按钮时的行为；选择最小化后将直接缩小到系统托盘后台运行"); color: themeManager.colors.muted; font.pixelSize: 12; wrapMode: Text.WordWrap; Layout.fillWidth: true }
                                }
                                MipoComboBox {
                                    Layout.preferredWidth: 210
                                    model: [
                                        page.tr("settings.closeAsk", "每次询问"),
                                        qsTr("最小化到系统托盘"),
                                        qsTr("直接退出子应用")
                                    ]
                                    currentIndex: windowController.externalAppCloseAction === "minimize" ? 1 : (windowController.externalAppCloseAction === "quit" ? 2 : 0)
                                    onActivated: windowController.setExternalAppCloseAction(["ask", "minimize", "quit"][currentIndex])
                                }
                            }

                            Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 12
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2
                                    Label { text: page.tr("settings.webClipboardPermission", "内置应用剪贴板权限"); color: themeManager.colors.text; font.pixelSize: 14; font.weight: Font.Medium }
                                    Label { text: page.tr("settings.webClipboardPermissionHint", "控制 openIDE 等内置网页应用读取剪贴板时的策略；默认允许，不再反复弹窗询问"); color: themeManager.colors.muted; font.pixelSize: 12; wrapMode: Text.WordWrap; Layout.fillWidth: true }
                                }
                                MipoComboBox {
                                    Layout.preferredWidth: 186
                                    model: [
                                        page.tr("settings.clipboardAllow", "默认允许"),
                                        page.tr("settings.clipboardAsk", "每次询问"),
                                        page.tr("settings.clipboardDeny", "禁止读取")
                                    ]
                                    currentIndex: windowController.webClipboardPermission === "ask" ? 1 : (windowController.webClipboardPermission === "deny" ? 2 : 0)
                                    onActivated: {
                                        var next = ["allow", "ask", "deny"][currentIndex];
                                        windowController.setWebClipboardPermission(next);
                                        page.notice = page.localizeMsg(
                                            "",
                                            next === "deny"
                                                ? qsTr("已将内置应用剪贴板权限设为禁止读取")
                                                : (next === "ask"
                                                    ? qsTr("已将内置应用剪贴板权限设为每次询问")
                                                    : qsTr("已将内置应用剪贴板权限设为默认允许"))
                                        );
                                    }
                                }
                            }

                            Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: themeManager.colors.borderSubtle }

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 12
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2
                                    Label { text: qsTr("退出 MIPO 时同时停止本地 MCP 服务"); color: themeManager.colors.text; font.pixelSize: 14; font.weight: Font.Medium }
                                    Label { text: qsTr("默认开启：退出 MIPO 后本地 MCP (127.0.0.1:27645) 将同步停止；关闭后将转为后台常驻并开启开机静默启动，不启动 MIPO 主界面也能随时使用"); color: themeManager.colors.muted; font.pixelSize: 12; wrapMode: Text.WordWrap; Layout.fillWidth: true }
                                }
                                MipoSwitch {
                                    checked: typeof windowController !== "undefined" && windowController ? windowController.keepDaemonOnExit !== true : true
                                    onToggled: {
                                        if (typeof windowController !== "undefined" && windowController && windowController.setKeepDaemonOnExit) {
                                            var keepAlive = !checked;
                                            windowController.setKeepDaemonOnExit(keepAlive);
                                            if (typeof memoryBridge !== "undefined" && memoryBridge && memoryBridge.ready) {
                                                memoryBridge.call("daemon.settings.set", { keepDaemonOnExit: keepAlive });
                                            }
                                            if (windowController.setDaemonAutoStartEnabled) {
                                                windowController.setDaemonAutoStartEnabled(keepAlive);
                                            }
                                            page.notice = keepAlive
                                                ? qsTr("已关闭：退出 MIPO 后本地 MCP 将继续在后台运行并开机静默启动（不启动 MIPO 也能使用）")
                                                : qsTr("已开启：退出 MIPO 时将同时停止本地 MCP 服务");
                                        }
                                    }
                                }
                            }

                            Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: themeManager.colors.borderSubtle }

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 12
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2
                                    Label { text: qsTr("开机静默启动本地 MCP 后台服务"); color: themeManager.colors.text; font.pixelSize: 14; font.weight: Font.Medium }
                                    Label { text: qsTr("电脑开机登录后自动在后台拉起极轻量 MCP 守护进程（不弹主窗口），AI Agent 随时直连本地记忆库"); color: themeManager.colors.muted; font.pixelSize: 12; wrapMode: Text.WordWrap; Layout.fillWidth: true }
                                }
                                MipoSwitch {
                                    checked: typeof windowController !== "undefined" && windowController && windowController.daemonAutoStartEnabled === true
                                    onToggled: {
                                        if (typeof windowController !== "undefined" && windowController && windowController.setDaemonAutoStartEnabled) {
                                            var res = windowController.setDaemonAutoStartEnabled(checked);
                                            page.notice = (res && res.message) ? res.message : (checked ? qsTr("已开启本地 MCP 后台服务开机静默启动") : qsTr("已关闭本地 MCP 后台服务开机静默启动"));
                                        }
                                    }
                                }
                            }

                            Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: themeManager.colors.borderSubtle }

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 12
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2
                                    Label { text: qsTr("收到浏览器/子应用 MCP 调用时静默唤醒主界面"); color: themeManager.colors.text; font.pixelSize: 14; font.weight: Font.Medium }
                                    Label { text: qsTr("默认关闭（主界面未开时秒返明确提示，不打扰工作）；开启后会在后台静默拉起主界面以完成子应用调用"); color: themeManager.colors.muted; font.pixelSize: 12; wrapMode: Text.WordWrap; Layout.fillWidth: true }
                                }
                                MipoSwitch {
                                    checked: typeof windowController !== "undefined" && windowController && windowController.autoWakeUiForMcp === true
                                    onToggled: {
                                        if (typeof windowController !== "undefined" && windowController && windowController.setAutoWakeUiForMcp) {
                                            windowController.setAutoWakeUiForMcp(checked);
                                            if (typeof memoryBridge !== "undefined" && memoryBridge && memoryBridge.ready) {
                                                memoryBridge.call("daemon.settings.set", { autoWakeUiForMcp: checked });
                                            }
                                            page.notice = checked
                                                ? qsTr("已开启按需静默唤醒主界面")
                                                : qsTr("已关闭按需静默唤醒主界面");
                                        }
                                    }
                                }
                            }

                            Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: themeManager.colors.borderSubtle }

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 10
                                Label {
                                    Layout.fillWidth: true
                                    text: (typeof memoryBridge !== "undefined" && memoryBridge && memoryBridge.daemonMode)
                                        ? qsTr("后台守护进程：运行中（固定本地 MCP 127.0.0.1:27645）")
                                        : qsTr("后台守护进程：当前为会话托管模式")
                                    color: themeManager.colors.muted
                                    font.pixelSize: 12
                                    wrapMode: Text.WordWrap
                                }
                                MipoButton {
                                    text: qsTr("重启后台服务")
                                    onClicked: {
                                        if (typeof memoryBridge !== "undefined" && memoryBridge && memoryBridge.restartDaemon) {
                                            memoryBridge.restartDaemon();
                                            page.notice = qsTr("已重启本地 MCP 后台守护进程");
                                        }
                                    }
                                }
                                MipoButton {
                                    text: qsTr("停止后台服务")
                                    onClicked: {
                                        if (typeof memoryBridge !== "undefined" && memoryBridge && memoryBridge.stopDaemon) {
                                            memoryBridge.stopDaemon();
                                            page.notice = qsTr("已停止本地 MCP 后台守护进程");
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // SECTION 2B: Security Management (Local Data Encryption, Unlock Password & Safe Actions)
                    Loader {
                        id: vaultSyncCardLoader
                        visible: page.activeSection === "security" && active
                        active: typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasCloudSync
                        source: active ? "SettingsVaultSyncCard.qml" : ""
                        Layout.fillWidth: true
                        onLoaded: {
                            if (item) item.page = page;
                        }
                    }

                    SettingsServerOfflineCard {
                        visible: page.activeSection === "security"
                        page: page
                        showCustomServerSection: typeof mipoOfflineEdition === "boolean" && mipoOfflineEdition === true
                        showLocalAuthSection: true
                        Layout.fillWidth: true
                    }

                    // SECTION 3: Local Startup & Launcher Preferences
                    SettingsLocalAppsCard {
                        visible: page.activeSection === "apps"
                        page: page
                        Layout.fillWidth: true
                    }

                    // SECTION 4: Perpetual License & Custom Server (FlyEnv-style)
                    SettingsLicenseCard {
                        visible: page.activeSection === "license"
                        page: page
                        Layout.fillWidth: true
                    }

                    SettingsServerOfflineCard {
                        visible: page.activeSection === "license"
                        page: page
                        showCustomServerSection: true
                        showLocalAuthSection: false
                        Layout.fillWidth: true
                    }

                    // SECTION 5: Software Version & In-App Self-Update
                    MipoCard {
                        visible: page.activeSection === "updates"
                        Layout.fillWidth: true
                        implicitHeight: updateCol.implicitHeight + 40
                        elevated: page.updateAvailable() || page.updateReadyToRestart()
                        accentBordered: page.updateAvailable() || page.updateReadyToRestart()
                        ColumnLayout {
                            id: updateCol
                            anchors.fill: parent
                            anchors.margins: 20
                            spacing: 14

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 12
                                Rectangle {
                                    Layout.preferredWidth: 36; Layout.preferredHeight: 36; radius: 10
                                    color: themeManager.colors.accentSurface
                                    border.color: themeManager.colors.accentBorder
                                    Icon { anchors.centerIn: parent; name: "sync"; size: 17; color: themeManager.colors.accent }
                                }
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2
                                    RowLayout {
                                        spacing: 8
                                        Label { text: page.tr("settings.softwareUpdate", "软件版本与内部更新"); color: themeManager.colors.text; font.pixelSize: 15; font.bold: true }
                                        MipoBadge { text: page.currentVersionText(); tone: "accent"; compact: true }
                                    }
                                    Label {
                                        text: page.tr("settings.softwareUpdateDesc", "检测到新版本自动后台下载，退出软件或无操作 10 分钟后自动重启更新（最小化状态更新后保持最小化）")
                                        color: themeManager.colors.muted
                                        font.pixelSize: 12
                                        wrapMode: Text.WordWrap
                                        Layout.fillWidth: true
                                    }
                                }
                                MipoBadge {
                                    text: page.updateBadgeText()
                                    tone: page.updateBadgeTone()
                                    dot: true
                                }
                            }

                            Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 12
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 4
                                    Label {
                                        text: page.localizeMsg(
                                            page.updateInfo().errorCode || "",
                                            String(page.updateInfo().message || page.tr("settings.clickCheckUpdate", "点击右侧「检查更新」获取最新官方版本。"))
                                        )
                                        color: page.updateState() === "failed" ? themeManager.colors.danger : themeManager.colors.textSecondary
                                        font.pixelSize: 13
                                        wrapMode: Text.WordWrap
                                        Layout.fillWidth: true
                                    }
                                    Label {
                                        visible: Boolean(page.updateInfo().assetName)
                                        text: page.tr("settings.packageLabel", "安装包：") + String(page.updateInfo().assetName || "")
                                            + (page.updateReadyToRestart()
                                                ? (" · " + page.tr("settings.shaVerified", "已通过 SHA-256 完整性校验"))
                                                : (page.updateInfo().sha256 ? (" · " + page.tr("settings.shaSupported", "支持 SHA-256 校验")) : ""))
                                        color: themeManager.colors.faint
                                        font.pixelSize: 11
                                        elide: Text.ElideMiddle
                                        Layout.fillWidth: true
                                    }
                                }

                                MipoButton {
                                    text: page.updateState() === "checking" ? page.tr("settings.updateChecking", "正在检查…") : page.tr("settings.checkUpdate", "检查更新")
                                    iconName: "sync"
                                    enabled: page.updateState() !== "checking" && !page.updateInProgress()
                                    onClicked: page.hostRequested("app.update.check", {})
                                }
                                MipoButton {
                                    visible: page.updateState() === "downloading"
                                    text: page.tr("settings.pauseDownload", "暂停下载")
                                    onClicked: page.hostRequested("app.update.pause", {})
                                }
                                MipoButton {
                                    visible: page.updateState() === "paused"
                                    variant: "primary"
                                    text: Strings.format(page.tr("settings.resumeDownloadPct", "继续下载 (%1%)"), Number(page.updateInfo().progressPercent || 0))
                                    onClicked: {
                                        page.updateInstallPending = true;
                                        page.hostRequested("app.update.resume", {});
                                    }
                                }
                                MipoButton {
                                    visible: page.updateAvailable() && !page.updateReadyToRestart() && page.updateState() !== "paused"
                                    variant: "primary"
                                    text: page.updateState() === "restarting"
                                        ? page.tr("update.restarting", "正在重启更新…")
                                        : (page.updateState() === "verifying"
                                            ? page.tr("settings.updateVerifying", "校验完整性中…")
                                            : (page.updateState() === "downloading" || page.updateInstallPending
                                                ? Strings.format(page.tr("settings.updateDownloadingPct", "下载中 %1%"), Number(page.updateInfo().progressPercent || 0))
                                                : Strings.format(page.tr("settings.updateNowVersion", "立即更新至 v%1"), String(page.updateInfo().latestVersion || ""))))
                                    enabled: !page.updateInProgress() && page.updateState() !== "checking"
                                    onClicked: {
                                        page.updateInstallPending = true;
                                        page.hostRequested("app.update.install", {});
                                    }
                                }
                                MipoButton {
                                    visible: page.updateReadyToRestart()
                                    enabled: page.updateReadyToRestart() && !page.updateRestartPending && page.updateState() !== "restarting"
                                    loading: page.updateRestartPending
                                    variant: "primary"
                                    text: page.updateRestartPending ? page.tr("update.restarting", "正在重启更新…") : page.tr("update.restartNow", "立即重启并完成更新")
                                    onClicked: page.hostRequested("app.update.restart", {})
                                }
                            }

                            Rectangle {
                                visible: (page.updateInProgress() || page.updateState() === "paused") && page.updateState() !== "restarting"
                                Layout.fillWidth: true
                                height: 8
                                radius: 4
                                color: themeManager.colors.surfaceMuted
                                Rectangle {
                                    width: Math.max(8, parent.width * (Math.min(100, Math.max(0, Number(page.updateInfo().progressPercent || 0))) / 100.0))
                                    height: parent.height
                                    radius: 4
                                    color: page.updateState() === "paused" ? themeManager.colors.warning : themeManager.colors.accent
                                }
                            }

                            Rectangle {
                                visible: Boolean(page.updateInfo().releaseNotes) && (page.updateAvailable() || page.updateReadyToRestart())
                                Layout.fillWidth: true
                                implicitHeight: notesText.implicitHeight + 20
                                radius: 10
                                color: themeManager.colors.surfaceMuted
                                border.color: themeManager.colors.borderSubtle
                                Label {
                                    id: notesText
                                    anchors.fill: parent
                                    anchors.margins: 10
                                    text: String(page.updateInfo().releaseNotes || "")
                                    color: themeManager.colors.textSecondary
                                    font.pixelSize: 12
                                    wrapMode: Text.WordWrap
                                }
                            }
                        }
                    }

                    // SECTION 6: Issue Feedback & Suggestions Center
                    SettingsFeedbackCard {
                        id: settingsFeedbackCard
                        visible: page.activeSection === "feedback"
                        page: page
                        hasCloudSync: page.hasCloudSync
                        Layout.fillWidth: true
                    }

                    // SECTION 7: About Us, Privacy Policy, Terms & Software Compliance
                    SettingsAboutCard {
                        visible: page.activeSection === "about"
                        page: page
                        Layout.fillWidth: true
                    }

                    Item { Layout.preferredHeight: 16 }
                }
            }
        }
    }
}
