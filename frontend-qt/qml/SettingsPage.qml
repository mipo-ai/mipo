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
    property string lastHostMethod: ""
    property var connections: []
    property var devices: []
    property bool updateInstallPending: false
    property bool updateRestartPending: false
    property string notice: ""
    property string activeSection: "appearance"
    property var visitedSections: ({ "appearance": true })
    property double lastStatusRefreshMs: 0
    property var catalog: localeManager.catalog

    function markSectionVisited(sec) {
        var key = String(sec || "").trim();
        if (!key || (visitedSections && visitedSections[key] === true)) return;
        var next = ({});
        var cur = visitedSections || ({});
        for (var k in cur) next[k] = cur[k];
        next[key] = true;
        visitedSections = next;
    }

    onActiveSectionChanged: markSectionVisited(activeSection)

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
        var fb = (typeof feedbackCardLoader !== "undefined" && feedbackCardLoader) ? feedbackCardLoader.item : null;
        if (m.indexOf("feedback.") === 0 && fb && typeof fb.handleHostFailure === "function") {
            fb.handleHostFailure(m, message);
        }
    }
    function syncCardLoader(loader, file, extra) {
        if (!loader || !loader.active || loader.status !== Loader.Null) return;
        var props = ({ page: page });
        if (extra) {
            for (var k in extra) props[k] = extra[k];
        }
        loader.setSource(file, props);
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
                icon: "star",
                title: page.tr("settings.nav.appearance", "外观与主题"),
                subtitle: qsTr("深浅模式、10 套视觉皮肤、动效与语言"),
                badgeDot: false
            },
            {
                id: "layout",
                icon: "grid",
                title: qsTr("平台首页布局"),
                subtitle: qsTr("7 种工作台形态、启动默认页与首页提醒"),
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
            id: "plugins",
            icon: "layers",
            title: qsTr("插件中心"),
            subtitle: qsTr("万物皆可插件 · 场景方案与现场造插件"),
            badgeDot: false
        });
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
        var initial = page.resolveSectionId(page.requestedSection);
        if (initial.length > 0) {
            page.activeSection = initial;
        }
        page.markSectionVisited(page.activeSection);
    }
    onVisibleChanged: {
        if (visible) {
            var initial = page.resolveSectionId(page.requestedSection);
            if (initial.length > 0) {
                page.activeSection = initial;
            }
            page.markSectionVisited(page.activeSection);
            var nowMs = Date.now();
            if ((nowMs - page.lastStatusRefreshMs) > 15000 || !(page.hostResults && page.hostResults["app.update.status"])) {
                page.lastStatusRefreshMs = nowMs;
                page.hostRequested("app.update.status", {});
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

                ColumnLayout {
                    anchors.fill: parent
                    anchors.margins: 10
                    spacing: 8

                    Flickable {
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        contentWidth: width
                        contentHeight: navListCol.implicitHeight
                        clip: true
                        flickableDirection: Flickable.VerticalFlick
                        boundsBehavior: Flickable.StopAtBounds

                        ColumnLayout {
                            id: navListCol
                            width: parent.width
                            spacing: 5

                            Repeater {
                                model: page.sectionList()
                                delegate: Rectangle {
                                    id: navItem
                                    required property var modelData
                                    readonly property bool selected: page.activeSection === modelData.id
                                    Layout.fillWidth: true
                                    implicitHeight: 52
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
                                        height: 22
                                        radius: 1.5
                                        color: themeManager.colors.accentSolid
                                    }

                                    RowLayout {
                                        anchors.fill: parent
                                        anchors.leftMargin: 12
                                        anchors.rightMargin: 12
                                        spacing: 11

                                        Rectangle {
                                            Layout.preferredWidth: 30
                                            Layout.preferredHeight: 30
                                            radius: 8
                                            color: navItem.selected
                                                ? themeManager.colors.accentSolid
                                                : (navMouse.containsMouse ? themeManager.colors.surfaceElevated : themeManager.colors.surfaceMuted)
                                            border.width: navItem.selected ? 0 : 1
                                            border.color: themeManager.colors.borderSubtle
                                            Icon {
                                                anchors.centerIn: parent
                                                name: navItem.modelData.icon
                                                size: 15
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
                        }
                    }

                    Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

                    RowLayout {
                        Layout.fillWidth: true
                        Layout.leftMargin: 8
                        Layout.rightMargin: 8
                        Layout.topMargin: 2
                        spacing: 8
                        Label {
                            text: "MIPO HUB"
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

                            // Visual Style Presets (5 themes)
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 10
                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: 10
                                    ColumnLayout {
                                        Layout.fillWidth: true
                                        spacing: 2
                                        Label { text: qsTr("视觉风格皮肤（10 套实时切换）"); color: themeManager.colors.text; font.pixelSize: 14; font.weight: Font.Medium }
                                        Label { text: qsTr("同时作用于工作台色彩、圆角、边框质感与 3D 记忆星云配色；均支持深浅双色"); color: themeManager.colors.muted; font.pixelSize: 12; wrapMode: Text.WordWrap; Layout.fillWidth: true }
                                    }
                                    MipoButton {
                                        implicitHeight: 28
                                        text: qsTr("恢复默认外观")
                                        onClicked: {
                                            themeManager.mode = "dark";
                                            themeManager.stylePreset = "apple";
                                            page.operationCompleted(qsTr("已恢复默认深色与液态玻璃外观"));
                                        }
                                    }
                                    MipoButton {
                                        variant: "primary"
                                        implicitHeight: 28
                                        text: qsTr("去首页看效果")
                                        onClicked: page.routeRequested("platform.home")
                                    }
                                }

                                GridLayout {
                                    Layout.fillWidth: true
                                    columns: page.compactLayout ? 1 : 2
                                    columnSpacing: 10
                                    rowSpacing: 10

                                    Repeater {
                                        model: {
                                            var baseSkins = [
                                                {id: "apple", name: qsTr("液态玻璃·悬浮视界（默认）"), desc: qsTr("悬浮圆角玻璃侧栏、柔光星云背景与通透高光卡片"), s1: "#080d1b", s2: "#121a30", s3: "#4a8cff", s4: "#30d158"},
                                                {id: "apple_studio", name: qsTr("苹果极简静奢（Studio）"), desc: qsTr("原生石墨灰（暗）/ 银白（亮）与系统蓝，极简克制零噪点"), s1: "#141416", s2: "#1e1e22", s3: "#0a84ff", s4: "#f5f5f7"},
                                                {id: "obsidian_pro", name: qsTr("黑金精密仪（极客高定）"), desc: qsTr("纯黑碳底、锐利微边框与冷白/靛紫极客金属质感"), s1: "#09090b", s2: "#111115", s3: "#818cf8", s4: "#eab308"},
                                                {id: "hardware_dot", name: qsTr("瑞士工业硬件风"), desc: qsTr("哑光黑灰与纯白高对比硬件仪表质感，配信号红强调"), s1: "#0c0c0d", s2: "#141416", s3: "#ff3b30", s4: "#f4f4f5"},
                                                {id: "gallery_dark", name: qsTr("曜石画廊风"), desc: qsTr("深曜石暖灰基底搭配高亮暖橙与天蓝画廊陈列感"), s1: "#131419", s2: "#1e2028", s3: "#ff8a3d", s4: "#38bdf8"},
                                                {id: "classic", name: qsTr("经典清爽蓝青"), desc: qsTr("克制通透的蓝青标准工作台"), s1: "#111622", s2: "#1b2334", s3: "#4f6ef7", s4: "#42c49e"},
                                                {id: "swiss", name: qsTr("瑞士包豪斯纸墨风"), desc: qsTr("米纸底、利落框线与朱红强调"), s1: "#f4f1ea", s2: "#fbf9f4", s3: "#d9381e", s4: "#1d4ed8"},
                                                {id: "pastel", name: qsTr("莫兰迪柔彩陶瓷"), desc: qsTr("奶油雾感与鼠尾草柔色"), s1: "#f6f4ef", s2: "#efeae2", s3: "#5f856b", s4: "#c9826b"},
                                                {id: "amber", name: qsTr("琥珀精密仪"), desc: qsTr("碳素哑光底配暖琥珀指针"), s1: "#0f1012", s2: "#1b1e22", s3: "#f59e0b", s4: "#fb923c"},
                                                {id: "jade", name: qsTr("墨玉香槟金"), desc: qsTr("松石墨绿配低饱和香槟金"), s1: "#0c1714", s2: "#152621", s3: "#d8ba7a", s4: "#5eead4"}
                                            ];
                                            var pt = (typeof themeManager !== "undefined" && themeManager && themeManager.pluginThemes) ? themeManager.pluginThemes : [];
                                            for (var i = 0; i < pt.length; i++) {
                                                var item = pt[i];
                                                if (!item || !item.id) continue;
                                                var dk = item.dark || ({});
                                                var rawNm = String(item.name || item.id);
                                                var hasThemeLabel = /(\u4e3b\u9898|theme)/i.test(rawNm);
                                                baseSkins.push({
                                                    id: String(item.id),
                                                    name: hasThemeLabel ? rawNm : (rawNm + qsTr(" · 插件主题")),
                                                    desc: String(item.description || qsTr("由已启用扩展插件动态注入的外观主题")),
                                                    s1: String(dk.canvas || "#080d1b"),
                                                    s2: String(dk.surface || "#121a30"),
                                                    s3: String(dk.accent || "#4a8cff"),
                                                    s4: String(dk.brandGradientEnd || dk.accent || "#30d158")
                                                });
                                            }
                                            return baseSkins;
                                        }
                                        delegate: Rectangle {
                                            id: styleTile
                                            required property var modelData
                                            readonly property bool selected: themeManager.stylePreset === modelData.id
                                            readonly property string sid: String(modelData.id || "")
                                            Layout.fillWidth: true
                                            implicitHeight: styleTileCol.implicitHeight + 22
                                            radius: sid === "swiss" ? 3 : (sid === "pastel" ? 18 : themeManager.cardRadius)
                                            color: selected
                                                ? themeManager.colors.accentSurface
                                                : (styleTileMouse.containsMouse ? themeManager.colors.hover : themeManager.colors.surfaceRaised)
                                            border.width: selected ? Math.max(2, themeManager.cardBorderWidth) : (sid === "swiss" ? 1.5 : 1)
                                            border.color: selected ? themeManager.colors.accent : (sid === "swiss" ? styleTile.modelData.s4 : themeManager.colors.border)

                                            ColumnLayout {
                                                id: styleTileCol
                                                anchors.fill: parent
                                                anchors.margins: 11
                                                spacing: 7

                                                // Live Miniature Visual Style Preview (shows geometry, sidebar float vs dock, shadows, rims & texture)
                                                Rectangle {
                                                    Layout.fillWidth: true
                                                    Layout.preferredHeight: 42
                                                    radius: styleTile.sid === "swiss" ? 2 : (styleTile.sid === "pastel" ? 12 : 7)
                                                    color: styleTile.modelData.s1
                                                    border.width: styleTile.sid === "swiss" ? 1.5 : 1
                                                    border.color: styleTile.sid === "swiss" ? "#18181b" : Qt.alpha(styleTile.modelData.s3, 0.35)
                                                    clip: true

                                                    // Mini Sidebar (floating pill vs full-height docked)
                                                    Rectangle {
                                                        readonly property bool floatBar: styleTile.sid === "apple" || styleTile.sid === "pastel" || styleTile.sid === "jade" || styleTile.sid === "gallery_dark"
                                                        x: floatBar ? 4 : 0
                                                        y: floatBar ? 4 : 0
                                                        width: 22
                                                        height: floatBar ? parent.height - 8 : parent.height
                                                        radius: floatBar ? 5 : 0
                                                        color: styleTile.modelData.s2
                                                        border.width: floatBar ? 1 : 0
                                                        border.color: Qt.alpha(styleTile.modelData.s3, 0.30)

                                                        Rectangle {
                                                            x: 4; y: 6; width: 14; height: 4
                                                            radius: styleTile.sid === "pastel" ? 2 : (styleTile.sid === "swiss" ? 0 : 2)
                                                            color: styleTile.modelData.s3
                                                        }
                                                    }

                                                    // Mini Hero Card + Grid Cards
                                                    Rectangle {
                                                        x: 32; y: 6
                                                        width: parent.width - 42; height: 14
                                                        radius: styleTile.sid === "swiss" ? 1 : (styleTile.sid === "pastel" ? 7 : 4)
                                                        color: styleTile.modelData.s2
                                                        border.width: 1
                                                        border.color: styleTile.sid === "swiss" ? "#18181b" : Qt.alpha(styleTile.modelData.s3, 0.40)
                                                        Rectangle {
                                                            visible: styleTile.sid === "swiss"
                                                            z: -1; x: 2; y: 2; width: parent.width; height: parent.height; color: "#18181b"
                                                        }
                                                        Rectangle {
                                                            visible: styleTile.sid === "gallery_dark" || styleTile.sid === "jade"
                                                            anchors.left: parent.left; anchors.right: parent.right; anchors.top: parent.top
                                                            height: 2; color: styleTile.modelData.s3
                                                        }
                                                    }
                                                    Row {
                                                        x: 32; y: 24; spacing: 5
                                                        Repeater {
                                                            model: 3
                                                            delegate: Rectangle {
                                                                width: 28; height: 12
                                                                radius: styleTile.sid === "swiss" ? 1 : (styleTile.sid === "pastel" ? 6 : 3)
                                                                color: styleTile.modelData.s2
                                                                border.width: 1
                                                                border.color: styleTile.sid === "swiss" ? "#18181b" : Qt.alpha(styleTile.modelData.s4, 0.30)
                                                                Rectangle {
                                                                    visible: styleTile.sid === "hardware_dot" && index === 0
                                                                    x: parent.width - 5; y: 3; width: 3; height: 3; radius: 1.5; color: styleTile.modelData.s3
                                                                }
                                                            }
                                                        }
                                                    }
                                                }

                                                RowLayout {
                                                    Layout.fillWidth: true
                                                    spacing: 6
                                                    Label {
                                                        Layout.fillWidth: true
                                                        text: styleTile.modelData.name
                                                        color: styleTile.selected ? themeManager.colors.accentText : themeManager.colors.text
                                                        font.pixelSize: 13
                                                        font.weight: Font.DemiBold
                                                        elide: Text.ElideRight
                                                    }
                                                    MipoBadge {
                                                        visible: styleTile.selected
                                                        text: qsTr("使用中")
                                                        tone: "accent"
                                                        compact: true
                                                    }
                                                }

                                                Label {
                                                    Layout.fillWidth: true
                                                    text: styleTile.modelData.desc
                                                    color: themeManager.colors.muted
                                                    font.pixelSize: 12
                                                    elide: Text.ElideRight
                                                }
                                            }

                                            MouseArea {
                                                id: styleTileMouse
                                                anchors.fill: parent
                                                hoverEnabled: true
                                                cursorShape: Qt.PointingHandCursor
                                                onClicked: themeManager.applyStylePreset(styleTile.modelData.id)
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // SECTION 1B: Motion, Graph Speed & Language (inside Appearance)
                    MipoCard {
                        visible: page.activeSection === "appearance"
                        Layout.fillWidth: true
                        implicitHeight: prefCol.implicitHeight + 40
                        ColumnLayout {
                            id: prefCol
                            anchors.fill: parent
                            anchors.margins: 20
                            spacing: 16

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

                    // SECTION 2A: Platform Home Layouts (Dedicated Category)
                    MipoCard {
                        visible: page.activeSection === "layout"
                        Layout.fillWidth: true
                        implicitHeight: layoutSectionCol.implicitHeight + 40
                        ColumnLayout {
                            id: layoutSectionCol
                            anchors.fill: parent
                            anchors.margins: 20
                            spacing: 14

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 10
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2
                                    Label { text: qsTr("平台首页布局（7 种工作台形态）"); color: themeManager.colors.text; font.pixelSize: 14; font.weight: Font.Medium }
                                    Label { text: qsTr("默认使用左侧可收起悬浮侧栏；可按习惯自由切换极窄图标栏、顶栏、灵动岛 Dock、画廊、命令中枢或控制台列表"); color: themeManager.colors.muted; font.pixelSize: 12; wrapMode: Text.WordWrap; Layout.fillWidth: true }
                                }
                                MipoButton {
                                    implicitHeight: 28
                                    text: qsTr("恢复默认布局")
                                    onClicked: {
                                        themeManager.homeLayout = "sidebar";
                                        themeManager.sidebarCollapsed = false;
                                        page.operationCompleted(qsTr("已恢复为可收起左栏默认布局"));
                                    }
                                }
                                MipoButton {
                                    variant: "primary"
                                    implicitHeight: 28
                                    text: qsTr("去首页看效果")
                                    onClicked: page.routeRequested("platform.home")
                                }
                            }

                            GridLayout {
                                Layout.fillWidth: true
                                columns: page.compactLayout ? 1 : 2
                                columnSpacing: 10
                                rowSpacing: 10

                                Repeater {
                                    model: [
                                        {id: "sidebar", name: qsTr("可收起左栏（默认）"), desc: qsTr("左侧展示应用分类并支持随时一键收起，右侧陈列子应用")},
                                        {id: "minimal_rail", name: qsTr("极窄双栏工作台"), desc: qsTr("左 64px 图标条省空间，右侧高效直达子应用与分支提醒")},
                                        {id: "top_daily", name: qsTr("顶栏极简工作台（无侧栏）"), desc: qsTr("隐藏左侧导航，用顶部标签与全宽视野展开工作台")},
                                        {id: "dock_island", name: qsTr("灵动岛 + 悬浮 Dock（无侧栏）"), desc: qsTr("隐藏左侧导航，顶部悬浮状态灵动岛，底部玻璃 Dock 一键切换子应用")},
                                        {id: "gallery_tiles", name: qsTr("精品画廊瓷砖风"), desc: qsTr("突出横幅与三列精品应用画廊大卡，视觉清爽直达启动")},
                                        {id: "command_hub", name: qsTr("命令中枢居中风（无侧栏）"), desc: qsTr("隐藏左侧导航，居中大搜索框实时过滤应用并按 Enter 立即启动")},
                                        {id: "console_list", name: qsTr("服务开关控制台"), desc: qsTr("以紧凑单行列表呈现本地 MCP 与全部子应用，右侧直接启停开关")}
                                    ]
                                    delegate: Rectangle {
                                        id: layoutTile
                                        required property var modelData
                                        readonly property bool selected: themeManager.homeLayout === modelData.id
                                        readonly property string lid: String(modelData.id || "")
                                        Layout.fillWidth: true
                                        implicitHeight: layoutTileCol.implicitHeight + 22
                                        radius: themeManager.cardRadius
                                        color: selected
                                            ? themeManager.colors.accentSurface
                                            : (layoutTileMouse.containsMouse ? themeManager.colors.hover : themeManager.colors.surfaceRaised)
                                        border.width: selected ? Math.max(1.5, themeManager.cardBorderWidth) : 1
                                        border.color: selected ? themeManager.colors.accent : themeManager.colors.border

                                        ColumnLayout {
                                            id: layoutTileCol
                                            anchors.fill: parent
                                            anchors.margins: 11
                                            spacing: 6

                                            Rectangle {
                                                Layout.fillWidth: true
                                                Layout.preferredHeight: 46
                                                radius: 6
                                                color: themeManager.colors.canvas
                                                border.width: 1
                                                border.color: themeManager.colors.borderSubtle

                                                RowLayout {
                                                    anchors.fill: parent
                                                    anchors.margins: 5
                                                    spacing: 5
                                                    Rectangle {
                                                        visible: layoutTile.lid === "sidebar" || layoutTile.lid === "minimal_rail" || layoutTile.lid === "gallery_tiles" || layoutTile.lid === "console_list"
                                                        Layout.preferredWidth: layoutTile.lid === "minimal_rail" ? 10 : 28
                                                        Layout.fillHeight: true
                                                        radius: 3
                                                        color: themeManager.colors.accentBorder
                                                    }
                                                    // Standard / top_daily / minimal_rail body
                                                    Rectangle {
                                                        visible: layoutTile.lid === "sidebar" || layoutTile.lid === "top_daily" || layoutTile.lid === "minimal_rail"
                                                        Layout.fillWidth: true
                                                        Layout.fillHeight: true
                                                        radius: 3
                                                        color: themeManager.colors.surfaceElevated
                                                    }
                                                    Rectangle {
                                                        visible: layoutTile.lid === "minimal_rail"
                                                        Layout.preferredWidth: 42
                                                        Layout.fillHeight: true
                                                        radius: 3
                                                        color: themeManager.colors.accentSurfaceStrong
                                                    }
                                                    // dock_island preview
                                                    ColumnLayout {
                                                        visible: layoutTile.lid === "dock_island"
                                                        Layout.fillWidth: true
                                                        Layout.fillHeight: true
                                                        spacing: 4
                                                        Rectangle {
                                                            Layout.alignment: Qt.AlignHCenter
                                                            Layout.preferredWidth: 74
                                                            Layout.preferredHeight: 9
                                                            radius: 4
                                                            color: themeManager.colors.accentBorder
                                                        }
                                                        Rectangle {
                                                            Layout.fillWidth: true
                                                            Layout.fillHeight: true
                                                            radius: 3
                                                            color: themeManager.colors.surfaceElevated
                                                        }
                                                        Rectangle {
                                                            Layout.alignment: Qt.AlignHCenter
                                                            Layout.preferredWidth: 96
                                                            Layout.preferredHeight: 10
                                                            radius: 5
                                                            color: themeManager.colors.accentSurfaceStrong
                                                        }
                                                    }
                                                    // gallery_tiles preview (3 columns)
                                                    RowLayout {
                                                        visible: layoutTile.lid === "gallery_tiles"
                                                        Layout.fillWidth: true
                                                        Layout.fillHeight: true
                                                        spacing: 4
                                                        Rectangle { Layout.fillWidth: true; Layout.fillHeight: true; radius: 3; color: themeManager.colors.surfaceElevated }
                                                        Rectangle { Layout.fillWidth: true; Layout.fillHeight: true; radius: 3; color: themeManager.colors.accentSurfaceStrong }
                                                        Rectangle { Layout.fillWidth: true; Layout.fillHeight: true; radius: 3; color: themeManager.colors.surfaceElevated }
                                                    }
                                                    // command_hub preview (centered search bar + 2 grid blocks)
                                                    ColumnLayout {
                                                        visible: layoutTile.lid === "command_hub"
                                                        Layout.fillWidth: true
                                                        Layout.fillHeight: true
                                                        spacing: 4
                                                        Rectangle {
                                                            Layout.alignment: Qt.AlignHCenter
                                                            Layout.preferredWidth: 96
                                                            Layout.preferredHeight: 11
                                                            radius: 5
                                                            color: themeManager.colors.accentBorder
                                                        }
                                                        RowLayout {
                                                            Layout.fillWidth: true
                                                            Layout.fillHeight: true
                                                            spacing: 4
                                                            Rectangle { Layout.fillWidth: true; Layout.fillHeight: true; radius: 3; color: themeManager.colors.surfaceElevated }
                                                            Rectangle { Layout.fillWidth: true; Layout.fillHeight: true; radius: 3; color: themeManager.colors.surfaceElevated }
                                                        }
                                                    }
                                                    // console_list preview (3 horizontal bars)
                                                    ColumnLayout {
                                                        visible: layoutTile.lid === "console_list"
                                                        Layout.fillWidth: true
                                                        Layout.fillHeight: true
                                                        spacing: 3
                                                        Rectangle { Layout.fillWidth: true; Layout.fillHeight: true; radius: 2; color: themeManager.colors.accentSurfaceStrong }
                                                        Rectangle { Layout.fillWidth: true; Layout.fillHeight: true; radius: 2; color: themeManager.colors.surfaceElevated }
                                                        Rectangle { Layout.fillWidth: true; Layout.fillHeight: true; radius: 2; color: themeManager.colors.surfaceElevated }
                                                    }
                                                }
                                            }

                                            RowLayout {
                                                Layout.fillWidth: true
                                                spacing: 6
                                                Label {
                                                    Layout.fillWidth: true
                                                    text: layoutTile.modelData.name
                                                    color: layoutTile.selected ? themeManager.colors.accentText : themeManager.colors.text
                                                    font.pixelSize: 13
                                                    font.weight: Font.DemiBold
                                                    elide: Text.ElideRight
                                                }
                                                MipoBadge {
                                                    visible: layoutTile.selected
                                                    text: qsTr("已选")
                                                    tone: "accent"
                                                    compact: true
                                                }
                                            }

                                            Label {
                                                Layout.fillWidth: true
                                                wrapMode: Text.WordWrap
                                                text: layoutTile.modelData.desc
                                                color: themeManager.colors.muted
                                                font.pixelSize: 12
                                            }
                                        }

                                        MouseArea {
                                            id: layoutTileMouse
                                            anchors.fill: parent
                                            hoverEnabled: true
                                            cursorShape: Qt.PointingHandCursor
                                            onClicked: themeManager.homeLayout = layoutTile.modelData.id
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // SECTION 2B: Startup Page & Home Alerts (inside Layout)
                    MipoCard {
                        visible: page.activeSection === "layout"
                        Layout.fillWidth: true
                        implicitHeight: homeStartupCol.implicitHeight + 40
                        ColumnLayout {
                            id: homeStartupCol
                            anchors.fill: parent
                            anchors.margins: 20
                            spacing: 16

                            RowLayout {
                                Layout.fillWidth: true
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2
                                    Label { text: qsTr("启动默认进入页面"); color: themeManager.colors.text; font.pixelSize: 14; font.weight: Font.Medium }
                                    Label { text: qsTr("打开 MIPO 主应用后默认显示平台工作台，或直接进入自带的 AI 记忆星云"); color: themeManager.colors.muted; font.pixelSize: 12; wrapMode: Text.WordWrap; Layout.fillWidth: true }
                                }
                                MipoComboBox {
                                    Layout.preferredWidth: 196
                                    model: [qsTr("平台首页（默认）"), qsTr("直接进入 AI 记忆")]
                                    currentIndex: themeManager.startupPage === "mipo.memory" ? 1 : 0
                                    onActivated: themeManager.startupPage = currentIndex === 1 ? "mipo.memory" : "platform.home"
                                }
                            }

                            Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

                            RowLayout {
                                Layout.fillWidth: true
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2
                                    Label { text: qsTr("首页显示「Git 分支雷达提醒」"); color: themeManager.colors.text; font.pixelSize: 13; font.weight: Font.Medium }
                                    Label { text: qsTr("提醒本机待合入、未提交或领先远程的代码分支"); color: themeManager.colors.muted; font.pixelSize: 12 }
                                }
                                MipoSwitch {
                                    checked: themeManager.showHomeBranchPulse
                                    onToggled: themeManager.showHomeBranchPulse = checked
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
                                    Label { text: page.tr("settings.autoStartHint", "登录系统时自动启动 MIPO HUB（支持 macOS / Windows / Linux）"); color: themeManager.colors.muted; font.pixelSize: 12; wrapMode: Text.WordWrap; Layout.fillWidth: true }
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
                        active: Boolean(page.visitedSections && page.visitedSections["security"]) && (typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasCloudSync)
                        Layout.fillWidth: true
                        onActiveChanged: page.syncCardLoader(vaultSyncCardLoader, "SettingsVaultSyncCard.qml", null)
                        Component.onCompleted: page.syncCardLoader(vaultSyncCardLoader, "SettingsVaultSyncCard.qml", null)
                    }

                    Loader {
                        id: securityOfflineLoader
                        visible: page.activeSection === "security" && active
                        active: Boolean(page.visitedSections && page.visitedSections["security"])
                        Layout.fillWidth: true
                        readonly property var initProps: ({
                            showCustomServerSection: typeof mipoOfflineEdition === "boolean" && mipoOfflineEdition === true,
                            showLocalAuthSection: true
                        })
                        onActiveChanged: page.syncCardLoader(securityOfflineLoader, "SettingsServerOfflineCard.qml", initProps)
                        Component.onCompleted: page.syncCardLoader(securityOfflineLoader, "SettingsServerOfflineCard.qml", initProps)
                    }

                    // SECTION 3: Local Startup & Launcher Preferences
                    Loader {
                        id: localAppsLoader
                        visible: page.activeSection === "apps" && active
                        active: Boolean(page.visitedSections && page.visitedSections["apps"])
                        Layout.fillWidth: true
                        onActiveChanged: page.syncCardLoader(localAppsLoader, "SettingsLocalAppsCard.qml", null)
                        Component.onCompleted: page.syncCardLoader(localAppsLoader, "SettingsLocalAppsCard.qml", null)
                    }

                    // SECTION 4: Perpetual License & Custom Server
                    Loader {
                        id: licenseCardLoader
                        visible: page.activeSection === "license" && active
                        active: Boolean(page.visitedSections && page.visitedSections["license"])
                        Layout.fillWidth: true
                        onActiveChanged: page.syncCardLoader(licenseCardLoader, "SettingsLicenseCard.qml", null)
                        Component.onCompleted: page.syncCardLoader(licenseCardLoader, "SettingsLicenseCard.qml", null)
                    }

                    Loader {
                        id: licenseServerLoader
                        visible: page.activeSection === "license" && active
                        active: Boolean(page.visitedSections && page.visitedSections["license"])
                        Layout.fillWidth: true
                        readonly property var initProps: ({
                            showCustomServerSection: true,
                            showLocalAuthSection: false
                        })
                        onActiveChanged: page.syncCardLoader(licenseServerLoader, "SettingsServerOfflineCard.qml", initProps)
                        Component.onCompleted: page.syncCardLoader(licenseServerLoader, "SettingsServerOfflineCard.qml", initProps)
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
                    Loader {
                        id: feedbackCardLoader
                        visible: page.activeSection === "feedback" && active
                        active: Boolean(page.visitedSections && page.visitedSections["feedback"])
                        Layout.fillWidth: true
                        readonly property var initProps: ({ hasCloudSync: page.hasCloudSync })
                        onActiveChanged: page.syncCardLoader(feedbackCardLoader, "SettingsFeedbackCard.qml", initProps)
                        Component.onCompleted: page.syncCardLoader(feedbackCardLoader, "SettingsFeedbackCard.qml", initProps)
                    }

                    // SECTION 7: Universal Plugin Harness Center
                    Loader {
                        id: pluginCenterLoader
                        visible: page.activeSection === "plugins" && active
                        active: Boolean(page.visitedSections && page.visitedSections["plugins"])
                        Layout.fillWidth: true
                        onActiveChanged: page.syncCardLoader(pluginCenterLoader, "PluginCenterPage.qml", null)
                        Component.onCompleted: page.syncCardLoader(pluginCenterLoader, "PluginCenterPage.qml", null)
                    }

                    // SECTION 8: About Us, Privacy Policy, Terms & Software Compliance
                    Loader {
                        id: aboutCardLoader
                        visible: page.activeSection === "about" && active
                        active: Boolean(page.visitedSections && page.visitedSections["about"])
                        Layout.fillWidth: true
                        onActiveChanged: page.syncCardLoader(aboutCardLoader, "SettingsAboutCard.qml", null)
                        Component.onCompleted: page.syncCardLoader(aboutCardLoader, "SettingsAboutCard.qml", null)
                    }

                    Item { Layout.preferredHeight: 16 }
                }
            }
        }
    }
}
