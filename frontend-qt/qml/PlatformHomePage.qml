import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Item {
    id: homePage

    property bool signedIn: false
    property bool allowAppMarket: false
    property int appListRevision: 0
    property var overview: ({})
    property int graphMemoryTotal: 0
    property var graphRecords: []
    property var records: []
    property var tasks: []
    property var agents: []
    property var connections: []
    property var graphTrendDays: ({})
    property var activeDays: ({})
    property var untrackedRepoAlerts: []
    property var hostResults: ({})
    property var activeEmbeddedApp: null

    signal openMemoryRequested()
    signal embeddedAppOpenRequested(var appData)
    signal routeRequested(string route)
    signal toolRequested(string tool, var payload)
    signal appearanceSettingsRequested()
    signal focusGraphRequested(var record)
    signal operationCompleted(string message)

    readonly property bool isOfflineEdition: typeof mipoOfflineEdition === "boolean" && mipoOfflineEdition === true
    readonly property string homeLayout: themeManager.homeLayout || "sidebar"
    readonly property bool dualSplitLayout: homeLayout === "minimal_rail" && width >= 1020
    readonly property bool topDailyLayout: homeLayout === "top_daily"
    readonly property bool isDockIslandLayout: homeLayout === "dock_island"
    readonly property bool isGalleryTilesLayout: homeLayout === "gallery_tiles"
    readonly property bool isCommandHubLayout: homeLayout === "command_hub"
    readonly property bool isConsoleListLayout: homeLayout === "console_list"
    readonly property bool isStandardBentoLayout: !isDockIslandLayout && !isGalleryTilesLayout && !isCommandHubLayout && !isConsoleListLayout
    property string commandQuery: ""
    readonly property int totalMemoryCount: {
        var gm = Number(homePage.graphMemoryTotal || 0);
        if (gm > 0) return gm;
        var ov = homePage.overview || ({});
        return Number(ov.total || ov.memories || ov.memory_count || 0);
    }
    readonly property int projectCount: {
        var ov = homePage.overview || ({});
        var pc = Number(ov.project_count || ov.projects || 0);
        return pc > 0 ? pc : 0;
    }

    property real nebulaPhase: 0.0
    property var installedSubApps: []
    property var catalogSubApps: []

    function refreshSubApps() {
        var _rev = homePage.appListRevision;
        if (typeof appRegistry === "undefined" || !appRegistry || typeof appRegistry.listInstalledApps !== "function") {
            installedSubApps = [];
            catalogSubApps = [];
            return;
        }
        var raw = appRegistry.listInstalledApps() || [];
        var installedOut = [];
        var installedIds = ({});
        for (var i = 0; i < raw.length; i++) {
            var item = raw[i];
            if (!item || !item.id) continue;
            var id = String(item.id);
            installedIds[id] = true;
            if (id === "mipo.memory" || item.enabled === false) continue;
            installedOut.push(item);
        }
        installedSubApps = installedOut;

        var catOut = [];
        if (typeof appRegistry.listOfficialCatalogApps === "function") {
            var cat = appRegistry.listOfficialCatalogApps() || [];
            for (var j = 0; j < cat.length; j++) {
                var c = cat[j];
                if (!c || !c.id) continue;
                var cid = String(c.id);
                if (cid === "mipo.memory" || installedIds[cid]) continue;
                catOut.push(c);
            }
        }
        catalogSubApps = catOut;
    }

    function aiToolChips() {
        var names = ["Cursor", "Claude Code", "Antigravity", "Codex", "WorkBuddy"];
        var activeSet = ({});
        var srcList = (homePage.agents || []).concat(homePage.connections || []);
        for (var i = 0; i < srcList.length; i++) {
            var a = srcList[i];
            if (!a) continue;
            var lbl = String(a.agent_name || a.name || a.source_agent || a.client || "").toLowerCase();
            if (lbl.indexOf("cursor") >= 0) activeSet["Cursor"] = true;
            if (lbl.indexOf("claude") >= 0) activeSet["Claude Code"] = true;
            if (lbl.indexOf("antigravity") >= 0) activeSet["Antigravity"] = true;
            if (lbl.indexOf("codex") >= 0) activeSet["Codex"] = true;
            if (lbl.indexOf("workbuddy") >= 0) activeSet["WorkBuddy"] = true;
        }
        var det = (homePage.hostResults && (homePage.hostResults["memory.detect_agents"] || homePage.hostResults["memory.detectAgents"])) || ({});
        var detAgents = (det && det.agents) || [];
        for (var k = 0; k < detAgents.length; k++) {
            var da = detAgents[k];
            if (!da || da.configured === false) continue;
            var dl = String(da.name || da.id || "").toLowerCase();
            if (dl.indexOf("cursor") >= 0) activeSet["Cursor"] = true;
            if (dl.indexOf("claude") >= 0) activeSet["Claude Code"] = true;
            if (dl.indexOf("antigravity") >= 0) activeSet["Antigravity"] = true;
            if (dl.indexOf("codex") >= 0) activeSet["Codex"] = true;
            if (dl.indexOf("workbuddy") >= 0) activeSet["WorkBuddy"] = true;
        }
        var out = [];
        for (var n = 0; n < names.length; n++) {
            out.push({label: names[n], connected: Boolean(activeSet[names[n]])});
        }
        return out;
    }

    function connectedAiToolCount() {
        var chips = aiToolChips();
        var count = 0;
        for (var i = 0; i < chips.length; i++) {
            if (chips[i].connected) count++;
        }
        return count;
    }

    function mcpOnlineText() {
        var info = (homePage.hostResults && homePage.hostResults["mcp.local.info"]) || ({});
        var port = Number(info.port || 27645);
        return qsTr("本地 MCP 中枢在线 · ") + String(port);
    }

    function taskPulseCounts() {
        var running = 0;
        var completed = 0;
        var list = homePage.tasks || [];
        for (var i = 0; i < list.length; i++) {
            var t = list[i];
            if (!t) continue;
            var st = String(t.status || "").toLowerCase();
            if (st === "completed" || st === "done" || st === "finished") completed++;
            else running++;
        }
        return {running: running, completed: completed, total: list.length};
    }

    function memoryStatsSubtitle() {
        var cnt = homePage.totalMemoryCount;
        var proj = homePage.projectCount;
        if (cnt > 0 && proj > 0) {
            return String(cnt) + qsTr(" 条记忆 · ") + String(proj) + qsTr(" 项目 · SQLCipher 本地加密");
        }
        if (cnt > 0) {
            return String(cnt) + qsTr(" 条记忆 · SQLCipher 本地加密");
        }
        return qsTr("SQLCipher 全库加密 · 跨 AI 共享记忆已就绪");
    }

    function allSubAppCardsModel() {
        var list = [];
        var defId = (typeof appRegistry !== "undefined" && appRegistry && typeof appRegistry.defaultAppId === "function")
            ? String(appRegistry.defaultAppId() || "")
            : "";

        for (var i = 0; i < homePage.installedSubApps.length; i++) {
            var a = homePage.installedSubApps[i];
            if (!a) continue;
            var cPair = cardGradientForApp(a);
            var aid = String(a.id || "");
            var ver = String(a.version || "").trim();
            var isRun = (homePage.activeEmbeddedApp && String(homePage.activeEmbeddedApp.id || "") === aid)
                || (typeof appRegistry !== "undefined" && appRegistry && typeof appRegistry.isAppRunning === "function" && appRegistry.isAppRunning(aid));
            list.push({
                id: aid,
                name: String(a.name || aid),
                description: String(a.description || qsTr("本地安全运行的可扩展子应用")),
                versionText: ver.length > 0 ? ("v" + ver) : qsTr("已就绪"),
                installed: true,
                running: Boolean(isRun),
                isDefault: defId === aid,
                gradStart: cPair.start,
                gradEnd: cPair.end,
                rawApp: a
            });
        }

        if (!homePage.isOfflineEdition && homePage.allowAppMarket) {
            for (var j = 0; j < homePage.catalogSubApps.length; j++) {
                var catApp = homePage.catalogSubApps[j];
                if (!catApp) continue;
                var catPair = cardGradientForApp(catApp);
                var catVer = String(catApp.version || "").trim();
                list.push({
                    id: String(catApp.id || ""),
                    name: String(catApp.name || catApp.id || ""),
                    description: String(catApp.description || qsTr("官方开源子应用，可从应用市场一键安装")),
                    versionText: catVer.length > 0 ? ("v" + catVer) : qsTr("未安装"),
                    installed: false,
                    running: false,
                    isDefault: false,
                    gradStart: catPair.start,
                    gradEnd: catPair.end,
                    rawApp: catApp
                });
            }
        }
        return list;
    }

    function subAppCardsModel() {
        return allSubAppCardsModel().slice(0, 12);
    }

    function cardGradientForApp(app) {
        var id = String((app && app.id) || "").toLowerCase();
        if (id.indexOf("browser") >= 0 || id.indexOf("chromium") >= 0) return {start: "#38BDF8", end: "#2563EB"};
        if (id.indexOf("openide") >= 0) return {start: "#818CF8", end: "#4F46E5"};
        if (id.indexOf("devproxy") >= 0) return {start: "#34D399", end: "#059669"};
        if (id.indexOf("remote") >= 0) return {start: "#A855F7", end: "#6366F1"};
        if (id.indexOf("mindmap") >= 0) return {start: "#FB7185", end: "#E11D48"};
        if (id.indexOf("netcatty") >= 0) return {start: "#22D3EE", end: "#0284C7"};
        if (id.indexOf("design") >= 0) return {start: "#F472B6", end: "#DB2777"};
        if (id.indexOf("photo") >= 0) return {start: "#FB923C", end: "#EA580C"};
        if (id.indexOf("concat") >= 0) return {start: "#2DD4BF", end: "#0D9488"};
        if (id.indexOf("solidcraft") >= 0) return {start: "#60A5FA", end: "#3B82F6"};
        if (id.indexOf("loadtest") >= 0) return {start: "#FBBF24", end: "#D97706"};
        var direct = themeManager.dark ? (app && app.brandColorDark) : (app && app.brandColor);
        var base = (direct && String(direct).length > 0) ? String(direct) : themeManager.colors.accent;
        return {start: base, end: Qt.darker(base, 1.28)};
    }

    function cardIconName(idStr) {
        var id = String(idStr || "").toLowerCase();
        if (id.indexOf("browser") >= 0 || id.indexOf("chromium") >= 0) return "globe";
        if (id.indexOf("openide") >= 0) return "layers";
        if (id.indexOf("devproxy") >= 0 || id.indexOf("sniffer") >= 0) return "sync";
        if (id.indexOf("remote") >= 0) return "window";
        if (id.indexOf("mindmap") >= 0) return "graph";
        if (id.indexOf("design") >= 0 || id.indexOf("photo") >= 0 || id.indexOf("solidcraft") >= 0) return "cube";
        if (id.indexOf("loadtest") >= 0 || id.indexOf("emulator") >= 0) return "bolt";
        if (id.indexOf("appguard") >= 0) return "shield";
        return "toolbox";
    }

    function filteredCommandApps() {
        var q = String(homePage.commandQuery || "").trim().toLowerCase();
        var memItem = {
            id: "mipo.memory",
            name: qsTr("AI 记忆"),
            description: homePage.memoryStatsSubtitle(),
            versionText: qsTr("自带"),
            installed: true,
            running: true,
            isDefault: false,
            gradStart: "#F97316",
            gradEnd: "#EA580C",
            rawApp: null
        };
        var all = [memItem].concat(allSubAppCardsModel());
        if (q.length === 0) return all.slice(0, 12);
        return all.filter(function(item) {
            var blob = (String(item.name || "") + " " + String(item.id || "") + " " + String(item.description || "")).toLowerCase();
            return blob.indexOf(q) >= 0;
        });
    }

    function openSubAppCardItem(item) {
        if (!item) return;
        if (item.id === "mipo.memory") {
            homePage.openMemoryRequested();
        } else if (item.installed && item.rawApp) {
            homePage.embeddedAppOpenRequested(item.rawApp);
        } else {
            homePage.routeRequested("apps.market");
        }
    }

    Component.onCompleted: refreshSubApps()
    onAppListRevisionChanged: refreshSubApps()

    Connections {
        target: typeof appRegistry !== "undefined" ? appRegistry : null
        ignoreUnknownSignals: true
        function onAppsChanged() { homePage.refreshSubApps(); }
        function onRunningAppsChanged() { homePage.refreshSubApps(); }
    }

    Connections {
        target: themeManager
        function onThemeChanged() { nebulaPreviewCanvas.requestPaint(); }
    }

    Timer {
        id: nebulaOrbitTimer
        interval: 45
        repeat: true
        running: homePage.visible && !themeManager.reducedMotion
        onTriggered: {
            homePage.nebulaPhase = (homePage.nebulaPhase + 0.025) % (Math.PI * 2);
            nebulaPreviewCanvas.requestPaint();
        }
    }

    Rectangle {
        anchors.fill: parent
        color: themeManager.colors.canvas
    }

    // Subtle Liquid Glass Ambient Glow Backdrop
    Rectangle {
        visible: themeManager.dark && themeManager.stylePreset === "apple"
        width: 520
        height: 360
        radius: 180
        x: Math.max(0, homePage.width * 0.25)
        y: -80
        color: Qt.alpha(themeManager.colors.purple, 0.08)
    }

    ScrollView {
        id: homeScroll
        anchors.fill: parent
        clip: true
        contentWidth: availableWidth

        Item {
            width: homeScroll.availableWidth
            implicitHeight: rootCol.implicitHeight + (homePage.isDockIslandLayout ? 108 : 38)

            ColumnLayout {
                id: rootCol
                width: Math.min(parent.width - 26, 1240)
                anchors.horizontalCenter: parent.horizontalCenter
                anchors.top: parent.top
                anchors.topMargin: 10
                spacing: 16

            // TIER 1: Full-Width MCP Hub Hero Glass Card
            MipoCard {
                visible: homePage.isStandardBentoLayout
                Layout.fillWidth: true
                elevated: true
                implicitHeight: mcpHeroCol.implicitHeight + 36

                Rectangle {
                    anchors.fill: parent
                    radius: parent.radius
                    opacity: themeManager.dark ? 0.55 : 0.25
                    gradient: Gradient {
                        orientation: Gradient.Horizontal
                        GradientStop { position: 0.0; color: themeManager.colors.accentSurface }
                        GradientStop { position: 0.6; color: "transparent" }
                        GradientStop { position: 1.0; color: themeManager.colors.purpleSurface }
                    }
                }

                ColumnLayout {
                    id: mcpHeroCol
                    anchors.fill: parent
                    anchors.margins: 18
                    spacing: 12

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 12

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 8

                            // Top Status Pills Row
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 8

                                MipoBadge {
                                    text: homePage.mcpOnlineText()
                                    tone: "success"
                                    dot: true
                                    compact: true
                                }

                                MipoBadge {
                                    text: qsTr("已接入 ") + String(homePage.connectedAiToolCount()) + qsTr("/5 个 AI 工具")
                                    tone: "neutral"
                                    compact: true
                                }
                            }

                            // Hero Title
                            Label {
                                Layout.fillWidth: true
                                text: qsTr("MIPO 平台 · 本地 AI 工具与子应用总控台")
                                color: themeManager.colors.text
                                font.pixelSize: 20
                                font.bold: true
                                elide: Text.ElideRight
                            }
                        }

                        // Right Purple-Blue Gradient Pill CTA
                        MipoButton {
                            implicitHeight: 38
                            leftPadding: 18
                            rightPadding: 18
                            cornerRadius: 12
                            variant: "primary"
                            text: qsTr("一键接入全部 AI 工具")
                            onClicked: homePage.routeRequested("agents.mcp")
                        }
                    }

                    // Bottom AI Tool Chips Row
                    Flow {
                        Layout.fillWidth: true
                        spacing: 8
                        Repeater {
                            model: homePage.aiToolChips()
                            delegate: Rectangle {
                                id: aiChip
                                required property var modelData
                                implicitHeight: 28
                                implicitWidth: chipRow.implicitWidth + 18
                                radius: 14
                                color: modelData.connected
                                    ? themeManager.colors.successSurface
                                    : (chipMouse.containsMouse ? themeManager.colors.hover : themeManager.colors.surfaceMuted)
                                border.width: 1
                                border.color: modelData.connected
                                    ? themeManager.colors.successBorder
                                    : themeManager.colors.border

                                RowLayout {
                                    id: chipRow
                                    anchors.centerIn: parent
                                    spacing: 6
                                    Rectangle {
                                        width: 6
                                        height: 6
                                        radius: 3
                                        color: aiChip.modelData.connected ? themeManager.colors.success : themeManager.colors.faint
                                    }
                                    Label {
                                        text: aiChip.modelData.label
                                        color: aiChip.modelData.connected ? themeManager.colors.success : themeManager.colors.muted
                                        font.pixelSize: 12
                                        font.weight: Font.Medium
                                    }
                                }

                                MouseArea {
                                    id: chipMouse
                                    anchors.fill: parent
                                    hoverEnabled: true
                                    cursorShape: Qt.PointingHandCursor
                                    onClicked: homePage.routeRequested("agents.mcp")
                                }
                            }
                        }
                    }
                }
            }

            // TIER 2: Split Spotlight Row (AI Memory + Mini 3D Nebula vs Git Branch Radar + Tasks Pulse)
            GridLayout {
                visible: homePage.isStandardBentoLayout
                Layout.fillWidth: true
                columns: (!homePage.dualSplitLayout && homePage.width >= 880 && themeManager.showHomeBranchPulse) ? 12 : 1
                columnSpacing: 14
                rowSpacing: 14

                // Left Spotlight Card: AI 记忆 (System Built-In Core Sub-App)
                MipoCard {
                    Layout.columnSpan: (!homePage.dualSplitLayout && homePage.width >= 880 && themeManager.showHomeBranchPulse) ? 8 : 1
                    Layout.fillWidth: true
                    implicitHeight: Math.max(176, memSpotRow.implicitHeight + 36)
                    hovered: memSpotMouse.containsMouse
                    accentBordered: memSpotMouse.containsMouse

                    MouseArea {
                        id: memSpotMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: homePage.openMemoryRequested()
                    }

                    RowLayout {
                        id: memSpotRow
                        anchors.fill: parent
                        anchors.margins: 18
                        spacing: 16

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 10

                            // Header: Warm Icon + Title + Built-In Badge + Stats
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 12

                                Rectangle {
                                    Layout.preferredWidth: 46
                                    Layout.preferredHeight: 46
                                    radius: 13
                                    gradient: Gradient {
                                        GradientStop { position: 0.0; color: "#FF8A2B" }
                                        GradientStop { position: 1.0; color: "#FF3B6B" }
                                    }
                                    Icon {
                                        anchors.centerIn: parent
                                        name: "mark"
                                        size: 22
                                        color: "#FFFFFF"
                                    }
                                }

                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 3

                                    RowLayout {
                                        Layout.fillWidth: true
                                        spacing: 8
                                        Label {
                                            text: qsTr("AI 记忆")
                                            color: themeManager.colors.text
                                            font.pixelSize: 16
                                            font.bold: true
                                        }
                                        MipoBadge {
                                            text: qsTr("系统自带子应用")
                                            tone: "warning"
                                            compact: true
                                        }
                                    }

                                    Label {
                                        Layout.fillWidth: true
                                        text: homePage.memoryStatsSubtitle()
                                        color: themeManager.colors.muted
                                        font.pixelSize: 12
                                        elide: Text.ElideRight
                                    }
                                }
                            }

                            Label {
                                Layout.fillWidth: true
                                wrapMode: Text.WordWrap
                                text: qsTr("3D 记忆星云、跨工具长期记忆与经验沉淀。点开即可进入 3D 记忆星云与全部视图。")
                                color: themeManager.colors.textSecondary
                                font.pixelSize: 12
                            }

                            // Action Buttons: Orange Enter CTA + Default Toggle Pill
                            RowLayout {
                                spacing: 8

                                Rectangle {
                                    implicitHeight: 32
                                    implicitWidth: enterMemRow.implicitWidth + 24
                                    radius: 10
                                    gradient: Gradient {
                                        GradientStop { position: 0.0; color: "#F97316" }
                                        GradientStop { position: 1.0; color: "#EA580C" }
                                    }
                                    opacity: enterMemMouse.containsMouse ? 0.92 : 1.0

                                    RowLayout {
                                        id: enterMemRow
                                        anchors.centerIn: parent
                                        spacing: 6
                                        Label {
                                            text: qsTr("进入 AI 记忆 →")
                                            color: "#FFFFFF"
                                            font.pixelSize: 12
                                            font.bold: true
                                        }
                                    }

                                    MouseArea {
                                        id: enterMemMouse
                                        anchors.fill: parent
                                        hoverEnabled: true
                                        cursorShape: Qt.PointingHandCursor
                                        onClicked: homePage.openMemoryRequested()
                                    }
                                }

                                MipoButton {
                                    implicitHeight: 32
                                    cornerRadius: 10
                                    iconName: "star"
                                    highlighted: themeManager.startupPage === "mipo.memory"
                                    text: themeManager.startupPage === "mipo.memory" ? qsTr("已设默认") : qsTr("设默认")
                                    onClicked: {
                                        var next = themeManager.startupPage === "mipo.memory" ? "platform.home" : "mipo.memory";
                                        themeManager.startupPage = next;
                                        homePage.operationCompleted(next === "mipo.memory"
                                            ? qsTr("下次启动将直接进入 AI 记忆")
                                            : qsTr("已恢复启动默认进入平台首页"));
                                    }
                                }
                            }
                        }

                        // Right Embedded Miniature 3D Orbiting Nebula Canvas Preview
                        Rectangle {
                            visible: homePage.width >= 680
                            Layout.preferredWidth: 198
                            Layout.preferredHeight: 124
                            Layout.alignment: Qt.AlignVCenter
                            radius: 12
                            color: themeManager.graphTokens.background || "#070B16"
                            border.width: 1
                            border.color: nebulaBoxMouse.containsMouse ? themeManager.colors.accentBorder : themeManager.colors.borderSubtle

                            Canvas {
                                id: nebulaPreviewCanvas
                                anchors.fill: parent
                                anchors.margins: 4
                                onPaint: {
                                    var ctx = getContext("2d");
                                    var w = width;
                                    var h = height;
                                    if (w <= 0 || h <= 0) return;
                                    ctx.clearRect(0, 0, w, h);

                                    var cx = w / 2;
                                    var cy = h / 2;
                                    var tokens = themeManager.graphTokens || ({});
                                    var lineCol = tokens.line || "#5A78B8";
                                    var accentCol = tokens.accent || "#4A8CFF";
                                    var coreCol = tokens.core || "#F59E0B";
                                    var purpleCol = tokens.experience || "#A78BFA";
                                    var greenCol = tokens.knowledge || "#34D399";

                                    // 3 tilted orbital rings
                                    ctx.save();
                                    ctx.strokeStyle = lineCol;
                                    ctx.globalAlpha = 0.28;
                                    ctx.lineWidth = 1;
                                    var rings = [
                                        {rx: 74, ry: 22, rot: -0.22},
                                        {rx: 58, ry: 17, rot: 0.34},
                                        {rx: 42, ry: 30, rot: -0.05}
                                    ];
                                    for (var r = 0; r < rings.length; r++) {
                                        ctx.save();
                                        ctx.translate(cx, cy);
                                        ctx.rotate(rings[r].rot);
                                        ctx.beginPath();
                                        ctx.ellipse(-rings[r].rx, -rings[r].ry, rings[r].rx * 2, rings[r].ry * 2);
                                        ctx.stroke();
                                        ctx.restore();
                                    }

                                    // Compute orbiting constellation nodes
                                    var palette = [coreCol, accentCol, purpleCol, greenCol];
                                    var pts = [];
                                    for (var i = 0; i < 16; i++) {
                                        var rg = rings[i % rings.length];
                                        var ang = homePage.nebulaPhase * (i % 2 === 0 ? 1 : -0.7) + (i * Math.PI * 2) / 16;
                                        var lx = Math.cos(ang) * rg.rx;
                                        var ly = Math.sin(ang) * rg.ry;
                                        var rx = lx * Math.cos(rg.rot) - ly * Math.sin(rg.rot) + cx;
                                        var ry = lx * Math.sin(rg.rot) + ly * Math.cos(rg.rot) + cy;
                                        pts.push({x: rx, y: ry, r: 2.2 + (i % 3) * 0.9, c: palette[i % palette.length]});
                                    }

                                    // Connecting faint edges
                                    ctx.globalAlpha = 0.20;
                                    ctx.strokeStyle = lineCol;
                                    for (var j = 0; j < pts.length; j++) {
                                        var nxt = pts[(j + 3) % pts.length];
                                        ctx.beginPath();
                                        ctx.moveTo(pts[j].x, pts[j].y);
                                        ctx.lineTo(nxt.x, nxt.y);
                                        ctx.stroke();
                                    }

                                    // Center core glow
                                    ctx.globalAlpha = 0.25;
                                    ctx.fillStyle = coreCol;
                                    ctx.beginPath();
                                    ctx.arc(cx, cy, 12, 0, Math.PI * 2);
                                    ctx.fill();
                                    ctx.globalAlpha = 0.95;
                                    ctx.beginPath();
                                    ctx.arc(cx, cy, 4, 0, Math.PI * 2);
                                    ctx.fill();

                                    // Orbiting nodes
                                    ctx.globalAlpha = 0.92;
                                    for (var k = 0; k < pts.length; k++) {
                                        ctx.fillStyle = pts[k].c;
                                        ctx.beginPath();
                                        ctx.arc(pts[k].x, pts[k].y, pts[k].r, 0, Math.PI * 2);
                                        ctx.fill();
                                    }
                                    ctx.restore();
                                }
                            }

                            MouseArea {
                                id: nebulaBoxMouse
                                anchors.fill: parent
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                onClicked: homePage.openMemoryRequested()
                            }
                        }
                    }
                }

                // Right Stacked Mini Cards: Git Branch Radar & Automation Tasks Pulse
                ColumnLayout {
                    visible: themeManager.showHomeBranchPulse
                    Layout.columnSpan: (!homePage.dualSplitLayout && homePage.width >= 880) ? 4 : 1
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    spacing: 12

                    // Top Card: Git 分支雷达
                    MipoCard {
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        implicitHeight: 82
                        hovered: branchMiniMouse.containsMouse

                        RowLayout {
                            anchors.fill: parent
                            anchors.margins: 16
                            spacing: 10

                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 4
                                Label {
                                    text: qsTr("Git 分支雷达")
                                    color: themeManager.colors.text
                                    font.pixelSize: 14
                                    font.bold: true
                                }
                                Label {
                                    Layout.fillWidth: true
                                    text: {
                                        var alerts = homePage.untrackedRepoAlerts || [];
                                        if (alerts.length > 0) {
                                            return qsTr("检测到 ") + String(alerts.length) + qsTr(" 个仓库存在未合并或未提交改动");
                                        }
                                        return qsTr("所有本地仓库状态正常，持续守护代码分支");
                                    }
                                    color: themeManager.colors.muted
                                    font.pixelSize: 12
                                    elide: Text.ElideRight
                                }
                            }

                            MipoButton {
                                implicitHeight: 28
                                cornerRadius: 14
                                text: (homePage.untrackedRepoAlerts && homePage.untrackedRepoAlerts.length > 0)
                                    ? (String(homePage.untrackedRepoAlerts.length) + qsTr(" 项提醒"))
                                    : qsTr("查看雷达")
                                accentColor: themeManager.colors.warning
                                accentSurfaceColor: themeManager.colors.warningSurface
                                highlighted: Boolean(homePage.untrackedRepoAlerts && homePage.untrackedRepoAlerts.length > 0)
                                onClicked: homePage.routeRequested("tasks.branches")
                            }
                        }

                        MouseArea {
                            id: branchMiniMouse
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: homePage.routeRequested("tasks.branches")
                        }
                    }

                    // Bottom Card: 自动化任务脉搏
                    MipoCard {
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        implicitHeight: 82
                        hovered: taskMiniMouse.containsMouse

                        RowLayout {
                            anchors.fill: parent
                            anchors.margins: 16
                            spacing: 10

                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 4
                                Label {
                                    text: qsTr("自动化任务脉搏")
                                    color: themeManager.colors.text
                                    font.pixelSize: 14
                                    font.bold: true
                                }
                                Label {
                                    Layout.fillWidth: true
                                    text: {
                                        var p = homePage.taskPulseCounts();
                                        if (p.total === 0) return qsTr("暂无待处理任务，随时由 AI 接续执行");
                                        return String(p.running) + qsTr(" 个进行中 · ") + String(p.completed) + qsTr(" 个已完成");
                                    }
                                    color: themeManager.colors.muted
                                    font.pixelSize: 12
                                    elide: Text.ElideRight
                                }
                            }

                            MipoButton {
                                implicitHeight: 28
                                cornerRadius: 14
                                highlighted: true
                                text: qsTr("查看任务")
                                onClicked: homePage.routeRequested("tasks.overview")
                            }
                        }

                        MouseArea {
                            id: taskMiniMouse
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: homePage.routeRequested("tasks.overview")
                        }
                    }
                }
            }

            // TIER 3: All Sub-Apps Header + 4-Column Liquid Glass App Grid
            ColumnLayout {
                visible: homePage.isStandardBentoLayout
                Layout.fillWidth: true
                spacing: 12

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 10

                    Label {
                        Layout.fillWidth: true
                        text: qsTr("全部子应用（点击即用）")
                        color: themeManager.colors.text
                        font.pixelSize: 15
                        font.bold: true
                        elide: Text.ElideRight
                    }

                    MipoButton {
                        visible: !homePage.isOfflineEdition && homePage.allowAppMarket
                        flat: true
                        implicitHeight: 26
                        font.pixelSize: 12
                        text: qsTr("探索全部开源子应用 →")
                        onClicked: homePage.routeRequested("apps.market")
                    }
                }

                GridLayout {
                    Layout.fillWidth: true
                    columns: homePage.dualSplitLayout
                        ? (homePage.width >= 1160 ? 2 : 1)
                        : (homePage.width >= 1120 ? 4 : (homePage.width >= 820 ? 3 : (homePage.width >= 540 ? 2 : 1)))
                    columnSpacing: 12
                    rowSpacing: 12

                    Repeater {
                        model: homePage.subAppCardsModel()
                        delegate: MipoCard {
                            id: subCard
                            required property var modelData

                            Layout.fillWidth: true
                            implicitHeight: 154
                            hovered: subCardMouse.containsMouse

                            function openOrInstall() {
                                if (subCard.modelData.installed && subCard.modelData.rawApp) {
                                    homePage.embeddedAppOpenRequested(subCard.modelData.rawApp);
                                } else {
                                    homePage.routeRequested("apps.market");
                                }
                            }

                            MouseArea {
                                id: subCardMouse
                                anchors.fill: parent
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                onClicked: subCard.openOrInstall()
                            }

                            ColumnLayout {
                                anchors.fill: parent
                                anchors.margins: 14
                                spacing: 10

                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: 10

                                    Rectangle {
                                        Layout.preferredWidth: 38
                                        Layout.preferredHeight: 38
                                        radius: 11
                                        gradient: Gradient {
                                            GradientStop { position: 0.0; color: subCard.modelData.gradStart }
                                            GradientStop { position: 1.0; color: subCard.modelData.gradEnd }
                                        }
                                        Icon {
                                            anchors.centerIn: parent
                                            name: homePage.cardIconName(subCard.modelData.id)
                                            size: 18
                                            color: "#FFFFFF"
                                        }
                                    }

                                    ColumnLayout {
                                        Layout.fillWidth: true
                                        spacing: 2
                                        Label {
                                            Layout.fillWidth: true
                                            text: subCard.modelData.name
                                            color: themeManager.colors.text
                                            font.pixelSize: 14
                                            font.bold: true
                                            elide: Text.ElideRight
                                        }
                                        RowLayout {
                                            Layout.fillWidth: true
                                            spacing: 5
                                            Rectangle {
                                                visible: Boolean(subCard.modelData.running)
                                                width: 6
                                                height: 6
                                                radius: 3
                                                color: themeManager.colors.success
                                            }
                                            Label {
                                                Layout.fillWidth: true
                                                text: subCard.modelData.running ? qsTr("运行中") : subCard.modelData.versionText
                                                color: subCard.modelData.running ? themeManager.colors.success : themeManager.colors.muted
                                                font.pixelSize: 11
                                                elide: Text.ElideRight
                                            }
                                        }
                                    }

                                    Icon {
                                        name: "star"
                                        size: 13
                                        color: subCard.modelData.isDefault ? themeManager.colors.warning : themeManager.colors.faint
                                    }
                                }

                                Label {
                                    Layout.fillWidth: true
                                    Layout.fillHeight: true
                                    wrapMode: Text.WordWrap
                                    maximumLineCount: 2
                                    elide: Text.ElideRight
                                    text: subCard.modelData.description
                                    color: themeManager.colors.muted
                                    font.pixelSize: 12
                                }

                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: 8

                                    MipoButton {
                                        visible: Boolean(subCard.modelData.installed)
                                        implicitHeight: 26
                                        leftPadding: 10
                                        rightPadding: 10
                                        topPadding: 0
                                        bottomPadding: 0
                                        cornerRadius: 7
                                        font.pixelSize: 12
                                        text: subCard.modelData.running ? qsTr("停止") : qsTr("启动")
                                        onClicked: {
                                            if (subCard.modelData.running && typeof appRegistry !== "undefined" && appRegistry && typeof appRegistry.stopApp === "function") {
                                                appRegistry.stopApp(subCard.modelData.id);
                                                homePage.refreshSubApps();
                                            } else {
                                                subCard.openOrInstall();
                                            }
                                        }
                                    }

                                    Label {
                                        visible: !Boolean(subCard.modelData.installed)
                                        text: qsTr("未安装")
                                        color: themeManager.colors.faint
                                        font.pixelSize: 12
                                    }

                                    Item { Layout.fillWidth: true }

                                    MipoButton {
                                        flat: true
                                        implicitHeight: 26
                                        leftPadding: 6
                                        rightPadding: 6
                                        font.pixelSize: 12
                                        text: subCard.modelData.installed ? qsTr("打开 →") : qsTr("安装 →")
                                        onClicked: subCard.openOrInstall()
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // =========================================================================
            // LAYOUT 4: 灵动岛 + 悬浮 Dock (dock_island)
            // =========================================================================
            ColumnLayout {
                visible: homePage.isDockIslandLayout
                Layout.fillWidth: true
                spacing: 16

                // Top Dynamic Island Pill
                MipoCard {
                    Layout.alignment: Qt.AlignHCenter
                    Layout.fillWidth: true
                    Layout.maximumWidth: 820
                    implicitHeight: islandRow.implicitHeight + 18
                    elevated: true
                    accentBordered: true

                    RowLayout {
                        id: islandRow
                        anchors.fill: parent
                        anchors.leftMargin: 16
                        anchors.rightMargin: 12
                        anchors.topMargin: 9
                        anchors.bottomMargin: 9
                        spacing: 10

                        Rectangle { width: 8; height: 8; radius: 4; color: themeManager.colors.success }
                        Label {
                            text: homePage.mcpOnlineText()
                            color: themeManager.colors.text
                            font.pixelSize: 13
                            font.bold: true
                        }
                        MipoBadge {
                            text: String(homePage.connectedAiToolCount()) + "/5 AI"
                            tone: "accent"
                            compact: true
                        }
                        MipoBadge {
                            visible: homePage.taskPulseCounts().running > 0
                            text: String(homePage.taskPulseCounts().running) + qsTr(" 任务进行中")
                            tone: "warning"
                            compact: true
                        }
                        Item { Layout.fillWidth: true }
                        MipoButton {
                            flat: true
                            implicitHeight: 28
                            cornerRadius: 14
                            text: qsTr("接入 AI 工具")
                            onClicked: homePage.routeRequested("agents.connections")
                        }
                        MipoButton {
                            variant: "primary"
                            implicitHeight: 28
                            cornerRadius: 14
                            text: qsTr("进入 AI 记忆")
                            onClicked: homePage.openMemoryRequested()
                        }
                    }
                }

                // Center Showcase Bento (AI Memory + Status Radar)
                GridLayout {
                    Layout.fillWidth: true
                    columns: homePage.width >= 820 ? 2 : 1
                    columnSpacing: 14
                    rowSpacing: 14

                    MipoCard {
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        implicitHeight: islandMemCol.implicitHeight + 32
                        elevated: true
                        hovered: islandMemMouse.containsMouse

                        MouseArea {
                            id: islandMemMouse
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: homePage.openMemoryRequested()
                        }

                        ColumnLayout {
                            id: islandMemCol
                            anchors.fill: parent
                            anchors.margins: 16
                            spacing: 12
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 12
                                Rectangle {
                                    Layout.preferredWidth: 44; Layout.preferredHeight: 44; radius: 12
                                    gradient: Gradient { GradientStop { position: 0.0; color: "#F97316" } GradientStop { position: 1.0; color: "#EA580C" } }
                                    Icon { anchors.centerIn: parent; name: "database"; size: 22; color: "#FFFFFF" }
                                }
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2
                                    RowLayout {
                                        spacing: 6
                                        Label { text: qsTr("AI 记忆"); color: themeManager.colors.text; font.pixelSize: 16; font.bold: true }
                                        MipoBadge { text: qsTr("系统自带子应用"); tone: "warning"; compact: true }
                                    }
                                    Label { text: homePage.memoryStatsSubtitle(); color: themeManager.colors.muted; font.pixelSize: 12; elide: Text.ElideRight; Layout.fillWidth: true }
                                }
                            }
                            Label {
                                Layout.fillWidth: true
                                wrapMode: Text.WordWrap
                                text: qsTr("所有本地 AI 编程工具共用同一颗加密记忆核心。点击下方 Dock 栏图标即可秒切子应用。")
                                color: themeManager.colors.textSecondary
                                font.pixelSize: 12
                            }
                            RowLayout {
                                MipoButton { variant: "primary"; implicitHeight: 30; cornerRadius: 10; text: qsTr("进入 AI 记忆 →"); onClicked: homePage.openMemoryRequested() }
                                Item { Layout.fillWidth: true }
                            }
                        }
                    }

                    MipoCard {
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        implicitHeight: islandStatusCol.implicitHeight + 32
                        elevated: true

                        ColumnLayout {
                            id: islandStatusCol
                            anchors.fill: parent
                            anchors.margins: 16
                            spacing: 10
                            Label { text: qsTr("分支雷达与任务脉搏"); color: themeManager.colors.text; font.pixelSize: 15; font.bold: true }
                            Label {
                                Layout.fillWidth: true
                                wrapMode: Text.WordWrap
                                text: {
                                    var alerts = homePage.untrackedRepoAlerts || [];
                                    return alerts.length > 0
                                        ? (qsTr("检测到 ") + String(alerts.length) + qsTr(" 个仓库存在未合并或未提交改动"))
                                        : qsTr("所有本地仓库状态正常，持续守护代码分支");
                                }
                                color: themeManager.colors.muted
                                font.pixelSize: 12
                            }
                            Label {
                                Layout.fillWidth: true
                                text: {
                                    var p = homePage.taskPulseCounts();
                                    return p.total === 0 ? qsTr("暂无待处理任务，随时由 AI 接续执行") : (String(p.running) + qsTr(" 个进行中 · ") + String(p.completed) + qsTr(" 个已完成"));
                                }
                                color: themeManager.colors.textSecondary
                                font.pixelSize: 12
                            }
                            Item { Layout.fillHeight: true }
                            RowLayout {
                                spacing: 8
                                MipoButton { implicitHeight: 28; cornerRadius: 8; text: qsTr("查看雷达"); onClicked: homePage.routeRequested("tasks.branches") }
                                MipoButton { implicitHeight: 28; cornerRadius: 8; highlighted: true; text: qsTr("查看任务"); onClicked: homePage.routeRequested("tasks.overview") }
                            }
                        }
                    }
                }

                // Compact Sub-App Launcher Grid above Dock
                Label {
                    text: qsTr("全部子应用（亦可在底部悬浮 Dock 快速切换）")
                    color: themeManager.colors.muted
                    font.pixelSize: 12
                    font.weight: Font.Medium
                }

                GridLayout {
                    Layout.fillWidth: true
                    columns: homePage.width >= 1040 ? 4 : (homePage.width >= 680 ? 2 : 1)
                    columnSpacing: 12
                    rowSpacing: 12
                    Repeater {
                        model: homePage.subAppCardsModel()
                        delegate: MipoCard {
                            id: islandAppTile
                            required property var modelData
                            Layout.fillWidth: true
                            implicitHeight: 74
                            hovered: islandTileMouse.containsMouse
                            MouseArea {
                                id: islandTileMouse
                                anchors.fill: parent
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                onClicked: homePage.openSubAppCardItem(islandAppTile.modelData)
                            }
                            RowLayout {
                                anchors.fill: parent
                                anchors.margins: 12
                                spacing: 10
                                Rectangle {
                                    Layout.preferredWidth: 36; Layout.preferredHeight: 36; radius: 10
                                    gradient: Gradient { GradientStop { position: 0.0; color: islandAppTile.modelData.gradStart } GradientStop { position: 1.0; color: islandAppTile.modelData.gradEnd } }
                                    Icon { anchors.centerIn: parent; name: homePage.cardIconName(islandAppTile.modelData.id); size: 17; color: "#FFFFFF" }
                                }
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2
                                    Label { text: islandAppTile.modelData.name; color: themeManager.colors.text; font.pixelSize: 13; font.bold: true; elide: Text.ElideRight; Layout.fillWidth: true }
                                    Label { text: islandAppTile.modelData.running ? qsTr("运行中") : islandAppTile.modelData.versionText; color: islandAppTile.modelData.running ? themeManager.colors.success : themeManager.colors.muted; font.pixelSize: 11; elide: Text.ElideRight; Layout.fillWidth: true }
                                }
                                MipoButton {
                                    flat: true
                                    implicitHeight: 26
                                    cornerRadius: 8
                                    text: islandAppTile.modelData.installed ? qsTr("打开") : qsTr("安装")
                                    onClicked: homePage.openSubAppCardItem(islandAppTile.modelData)
                                }
                            }
                        }
                    }
                }
            }

            // =========================================================================
            // LAYOUT 5: 精品画廊瓷砖风 (gallery_tiles)
            // =========================================================================
            ColumnLayout {
                visible: homePage.isGalleryTilesLayout
                Layout.fillWidth: true
                spacing: 16

                MipoCard {
                    Layout.fillWidth: true
                    elevated: true
                    implicitHeight: galleryHeroRow.implicitHeight + 32

                    Rectangle {
                        anchors.fill: parent
                        radius: parent.radius
                        opacity: themeManager.dark ? 0.5 : 0.2
                        gradient: Gradient {
                            orientation: Gradient.Horizontal
                            GradientStop { position: 0.0; color: themeManager.colors.accentSurface }
                            GradientStop { position: 1.0; color: themeManager.colors.purpleSurface }
                        }
                    }

                    RowLayout {
                        id: galleryHeroRow
                        anchors.fill: parent
                        anchors.margins: 16
                        spacing: 14

                        Rectangle {
                            Layout.preferredWidth: 48; Layout.preferredHeight: 48; radius: 13
                            gradient: Gradient { GradientStop { position: 0.0; color: "#F97316" } GradientStop { position: 1.0; color: "#EA580C" } }
                            Icon { anchors.centerIn: parent; name: "database"; size: 22; color: "#FFFFFF" }
                        }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 4
                            Label {
                                text: qsTr("AI 记忆 + 全套开源桌面子应用")
                                color: themeManager.colors.text
                                font.pixelSize: 18
                                font.bold: true
                                elide: Text.ElideRight
                                Layout.fillWidth: true
                            }
                            Label {
                                text: homePage.mcpOnlineText() + " · " + homePage.memoryStatsSubtitle()
                                color: themeManager.colors.muted
                                font.pixelSize: 12
                                elide: Text.ElideRight
                                Layout.fillWidth: true
                            }
                        }
                        MipoButton {
                            implicitHeight: 34
                            cornerRadius: 10
                            text: qsTr("一键接入 AI 工具")
                            onClicked: homePage.routeRequested("agents.connections")
                        }
                        MipoButton {
                            variant: "primary"
                            implicitHeight: 34
                            cornerRadius: 10
                            text: qsTr("进入 AI 记忆 →")
                            onClicked: homePage.openMemoryRequested()
                        }
                    }
                }

                GridLayout {
                    Layout.fillWidth: true
                    columns: homePage.width >= 960 ? 3 : (homePage.width >= 600 ? 2 : 1)
                    columnSpacing: 14
                    rowSpacing: 14

                    // Built-in AI Memory Tile
                    MipoCard {
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        Layout.preferredWidth: 1
                        implicitHeight: memGalCol.implicitHeight + 28
                        elevated: true
                        hovered: memGalMouse.containsMouse
                        MouseArea { id: memGalMouse; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: homePage.openMemoryRequested() }
                        ColumnLayout {
                            id: memGalCol
                            anchors.fill: parent
                            anchors.margins: 14
                            spacing: 10
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 12
                                Rectangle {
                                    Layout.preferredWidth: 44; Layout.preferredHeight: 44; radius: 12
                                    gradient: Gradient { GradientStop { position: 0.0; color: "#F97316" } GradientStop { position: 1.0; color: "#EA580C" } }
                                    Icon { anchors.centerIn: parent; name: "database"; size: 21; color: "#FFFFFF" }
                                }
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2
                                    RowLayout {
                                        spacing: 6
                                        Label { text: qsTr("AI 记忆"); color: themeManager.colors.text; font.pixelSize: 15; font.bold: true }
                                        MipoBadge { text: qsTr("自带"); tone: "warning"; compact: true }
                                    }
                                    Label { text: homePage.memoryStatsSubtitle(); color: themeManager.colors.muted; font.pixelSize: 11; elide: Text.ElideRight; Layout.fillWidth: true }
                                }
                            }
                            Label {
                                Layout.fillWidth: true
                                wrapMode: Text.WordWrap
                                maximumLineCount: 2
                                elide: Text.ElideRight
                                text: qsTr("3D 记忆星云、跨工具长期记忆与经验沉淀。")
                                color: themeManager.colors.muted
                                font.pixelSize: 12
                            }
                            Item { Layout.fillHeight: true }
                            RowLayout {
                                Layout.fillWidth: true
                                Label { text: qsTr("系统核心"); color: themeManager.colors.faint; font.pixelSize: 11 }
                                Item { Layout.fillWidth: true }
                                MipoButton { variant: "primary"; implicitHeight: 28; cornerRadius: 8; text: qsTr("打开"); onClicked: homePage.openMemoryRequested() }
                            }
                        }
                    }

                    Repeater {
                        model: homePage.subAppCardsModel().slice(0, 11)
                        delegate: MipoCard {
                            id: galTile
                            required property var modelData
                            Layout.fillWidth: true
                            Layout.fillHeight: true
                            Layout.preferredWidth: 1
                            implicitHeight: galTileCol.implicitHeight + 28
                            elevated: true
                            hovered: galMouse.containsMouse
                            MouseArea { id: galMouse; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: homePage.openSubAppCardItem(galTile.modelData) }
                            ColumnLayout {
                                id: galTileCol
                                anchors.fill: parent
                                anchors.margins: 14
                                spacing: 10
                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: 12
                                    Rectangle {
                                        Layout.preferredWidth: 44; Layout.preferredHeight: 44; radius: 12
                                        gradient: Gradient { GradientStop { position: 0.0; color: galTile.modelData.gradStart } GradientStop { position: 1.0; color: galTile.modelData.gradEnd } }
                                        Icon { anchors.centerIn: parent; name: homePage.cardIconName(galTile.modelData.id); size: 20; color: "#FFFFFF" }
                                    }
                                    ColumnLayout {
                                        Layout.fillWidth: true
                                        spacing: 2
                                        Label { text: galTile.modelData.name; color: themeManager.colors.text; font.pixelSize: 15; font.bold: true; elide: Text.ElideRight; Layout.fillWidth: true }
                                        Label { text: galTile.modelData.running ? qsTr("运行中") : galTile.modelData.versionText; color: galTile.modelData.running ? themeManager.colors.success : themeManager.colors.muted; font.pixelSize: 11; elide: Text.ElideRight; Layout.fillWidth: true }
                                    }
                                }
                                Label {
                                    Layout.fillWidth: true
                                    wrapMode: Text.WordWrap
                                    maximumLineCount: 2
                                    elide: Text.ElideRight
                                    text: galTile.modelData.description
                                    color: themeManager.colors.muted
                                    font.pixelSize: 12
                                }
                                Item { Layout.fillHeight: true }
                                RowLayout {
                                    Layout.fillWidth: true
                                    Label { text: galTile.modelData.installed ? qsTr("已安装") : qsTr("未安装"); color: themeManager.colors.faint; font.pixelSize: 11 }
                                    Item { Layout.fillWidth: true }
                                    MipoButton {
                                        variant: galTile.modelData.installed ? "primary" : ""
                                        implicitHeight: 28
                                        cornerRadius: 8
                                        text: galTile.modelData.installed ? qsTr("打开") : qsTr("安装")
                                        onClicked: homePage.openSubAppCardItem(galTile.modelData)
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // =========================================================================
            // LAYOUT 6: 命令中枢居中风 (command_hub)
            // =========================================================================
            ColumnLayout {
                visible: homePage.isCommandHubLayout
                Layout.fillWidth: true
                spacing: 18

                ColumnLayout {
                    Layout.alignment: Qt.AlignHCenter
                    Layout.fillWidth: true
                    Layout.maximumWidth: 780
                    Layout.topMargin: 16
                    spacing: 12

                    Label {
                        Layout.alignment: Qt.AlignHCenter
                        text: qsTr("MIPO 命令中枢")
                        color: themeManager.colors.text
                        font.pixelSize: 22
                        font.bold: true
                    }
                    Label {
                        Layout.alignment: Qt.AlignHCenter
                        text: homePage.mcpOnlineText() + " · " + homePage.memoryStatsSubtitle()
                        color: themeManager.colors.muted
                        font.pixelSize: 12
                    }

                    MipoTextField {
                        id: commandFilterInput
                        Layout.fillWidth: true
                        implicitHeight: 42
                        cornerRadius: 21
                        iconName: "search"
                        clearable: true
                        text: homePage.commandQuery
                        placeholderText: qsTr("输入子应用名称或关键词快速过滤，按 Enter 立即打开第一项…")
                        onTextChanged: homePage.commandQuery = text
                        onCleared: homePage.commandQuery = ""
                        onAccepted: {
                            var list = homePage.filteredCommandApps();
                            if (list.length > 0) homePage.openSubAppCardItem(list[0]);
                        }
                    }

                    Flow {
                        Layout.alignment: Qt.AlignHCenter
                        spacing: 8
                        MipoButton { variant: "primary"; implicitHeight: 30; cornerRadius: 15; iconName: "database"; text: qsTr("进入 AI 记忆"); onClicked: homePage.openMemoryRequested() }
                        MipoButton { implicitHeight: 30; cornerRadius: 15; iconName: "agent"; text: qsTr("接入 AI 工具"); onClicked: homePage.routeRequested("agents.connections") }
                        MipoButton { implicitHeight: 30; cornerRadius: 15; iconName: "bolt"; text: qsTr("任务与分支雷达"); onClicked: homePage.routeRequested("tasks.branches") }
                        MipoButton { visible: !homePage.isOfflineEdition && homePage.allowAppMarket; implicitHeight: 30; cornerRadius: 15; iconName: "layers"; text: qsTr("应用市场"); onClicked: homePage.routeRequested("apps.market") }
                    }
                }

                GridLayout {
                    Layout.alignment: Qt.AlignHCenter
                    Layout.fillWidth: true
                    Layout.maximumWidth: 880
                    columns: homePage.width >= 720 ? 2 : 1
                    columnSpacing: 12
                    rowSpacing: 12

                    Repeater {
                        model: homePage.filteredCommandApps()
                        delegate: MipoCard {
                            id: cmdCard
                            required property var modelData
                            Layout.fillWidth: true
                            implicitHeight: 74
                            elevated: true
                            hovered: cmdMouse.containsMouse
                            MouseArea { id: cmdMouse; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: homePage.openSubAppCardItem(cmdCard.modelData) }
                            RowLayout {
                                anchors.fill: parent
                                anchors.margins: 12
                                spacing: 12
                                Rectangle {
                                    Layout.preferredWidth: 40; Layout.preferredHeight: 40; radius: 11
                                    gradient: Gradient { GradientStop { position: 0.0; color: cmdCard.modelData.gradStart } GradientStop { position: 1.0; color: cmdCard.modelData.gradEnd } }
                                    Icon { anchors.centerIn: parent; name: cmdCard.modelData.id === "mipo.memory" ? "database" : homePage.cardIconName(cmdCard.modelData.id); size: 19; color: "#FFFFFF" }
                                }
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2
                                    RowLayout {
                                        spacing: 6
                                        Label { text: cmdCard.modelData.name; color: themeManager.colors.text; font.pixelSize: 14; font.bold: true }
                                        MipoBadge { text: cmdCard.modelData.versionText; tone: cmdCard.modelData.id === "mipo.memory" ? "warning" : "neutral"; compact: true }
                                    }
                                    Label { text: cmdCard.modelData.description; color: themeManager.colors.muted; font.pixelSize: 11; elide: Text.ElideRight; Layout.fillWidth: true }
                                }
                                MipoButton {
                                    flat: true
                                    implicitHeight: 28
                                    cornerRadius: 8
                                    text: cmdCard.modelData.installed ? qsTr("打开 →") : qsTr("安装 →")
                                    onClicked: homePage.openSubAppCardItem(cmdCard.modelData)
                                }
                            }
                        }
                    }
                }
            }

            // =========================================================================
            // LAYOUT 7: 服务开关控制台 (console_list)
            // =========================================================================
            ColumnLayout {
                visible: homePage.isConsoleListLayout
                Layout.fillWidth: true
                spacing: 14

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 12

                    MipoCard {
                        Layout.fillWidth: true
                        implicitHeight: 68
                        ColumnLayout {
                            anchors.centerIn: parent
                            spacing: 2
                            Label { text: homePage.mcpOnlineText(); color: themeManager.colors.success; font.pixelSize: 14; font.bold: true }
                            Label { text: String(homePage.connectedAiToolCount()) + qsTr("/5 AI 工具已授权接入"); color: themeManager.colors.muted; font.pixelSize: 11 }
                        }
                    }
                    MipoCard {
                        Layout.fillWidth: true
                        implicitHeight: 68
                        ColumnLayout {
                            anchors.centerIn: parent
                            spacing: 2
                            Label { text: String(homePage.installedSubApps.length) + qsTr(" 个已安装子应用"); color: themeManager.colors.text; font.pixelSize: 14; font.bold: true }
                            Label { text: homePage.memoryStatsSubtitle(); color: themeManager.colors.muted; font.pixelSize: 11; elide: Text.ElideRight }
                        }
                    }
                    MipoButton {
                        variant: "primary"
                        implicitHeight: 40
                        cornerRadius: 10
                        iconName: "agent"
                        text: qsTr("一键接入全部 AI 工具")
                        onClicked: homePage.routeRequested("agents.connections")
                    }
                }

                MipoCard {
                    Layout.fillWidth: true
                    elevated: true
                    implicitHeight: consoleListCol.implicitHeight + 12

                    ColumnLayout {
                        id: consoleListCol
                        anchors.fill: parent
                        anchors.margins: 6
                        spacing: 0

                        // Row: AI Memory Engine
                        RowLayout {
                            Layout.fillWidth: true
                            Layout.margins: 10
                            spacing: 12
                            Rectangle {
                                Layout.preferredWidth: 32; Layout.preferredHeight: 32; radius: 8
                                gradient: Gradient { GradientStop { position: 0.0; color: "#F97316" } GradientStop { position: 1.0; color: "#EA580C" } }
                                Icon { anchors.centerIn: parent; name: "database"; size: 16; color: "#FFFFFF" }
                            }
                            Label { text: qsTr("AI 记忆"); color: themeManager.colors.text; font.pixelSize: 13; font.bold: true; Layout.preferredWidth: 130 }
                            MipoBadge { text: qsTr("自带 · 运行中"); tone: "success"; dot: true; compact: true }
                            Label { text: homePage.memoryStatsSubtitle(); color: themeManager.colors.muted; font.pixelSize: 12; elide: Text.ElideRight; Layout.fillWidth: true }
                            MipoButton { variant: "primary"; implicitHeight: 28; cornerRadius: 8; text: qsTr("进入 AI 记忆"); onClicked: homePage.openMemoryRequested() }
                        }

                        Repeater {
                            model: homePage.subAppCardsModel()
                            delegate: ColumnLayout {
                                id: consoleRowRoot
                                required property var modelData
                                Layout.fillWidth: true
                                spacing: 0
                                Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: themeManager.colors.borderSubtle }
                                RowLayout {
                                    Layout.fillWidth: true
                                    Layout.margins: 10
                                    spacing: 12
                                    Rectangle {
                                        Layout.preferredWidth: 32; Layout.preferredHeight: 32; radius: 8
                                        gradient: Gradient { GradientStop { position: 0.0; color: consoleRowRoot.modelData.gradStart } GradientStop { position: 1.0; color: consoleRowRoot.modelData.gradEnd } }
                                        Icon { anchors.centerIn: parent; name: homePage.cardIconName(consoleRowRoot.modelData.id); size: 16; color: "#FFFFFF" }
                                    }
                                    Label { text: consoleRowRoot.modelData.name; color: themeManager.colors.text; font.pixelSize: 13; font.bold: true; elide: Text.ElideRight; Layout.preferredWidth: 130 }
                                    MipoBadge {
                                        text: consoleRowRoot.modelData.running ? qsTr("运行中") : (consoleRowRoot.modelData.installed ? consoleRowRoot.modelData.versionText : qsTr("未安装"))
                                        tone: consoleRowRoot.modelData.running ? "success" : "neutral"
                                        dot: consoleRowRoot.modelData.running
                                        compact: true
                                    }
                                    Label { text: consoleRowRoot.modelData.description; color: themeManager.colors.muted; font.pixelSize: 12; elide: Text.ElideRight; Layout.fillWidth: true }
                                    MipoButton {
                                        visible: Boolean(consoleRowRoot.modelData.installed)
                                        implicitHeight: 28
                                        cornerRadius: 8
                                        text: consoleRowRoot.modelData.running ? qsTr("停止") : qsTr("启动")
                                        onClicked: {
                                            if (consoleRowRoot.modelData.running && typeof appRegistry !== "undefined" && appRegistry && typeof appRegistry.stopApp === "function") {
                                                appRegistry.stopApp(consoleRowRoot.modelData.id);
                                                homePage.refreshSubApps();
                                            } else {
                                                homePage.openSubAppCardItem(consoleRowRoot.modelData);
                                            }
                                        }
                                    }
                                    MipoButton {
                                        flat: consoleRowRoot.modelData.installed
                                        variant: consoleRowRoot.modelData.installed ? "" : "primary"
                                        implicitHeight: 28
                                        cornerRadius: 8
                                        text: consoleRowRoot.modelData.installed ? qsTr("打开") : qsTr("安装")
                                        onClicked: homePage.openSubAppCardItem(consoleRowRoot.modelData)
                                    }
                                }
                            }
                        }
                    }
                }
            }

            }
        }
    }

    // Pinned Floating Bottom Dock for Layout 4 (dock_island)
    MipoCard {
        visible: homePage.isDockIslandLayout
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        anchors.bottomMargin: 14
        z: 6
        elevated: true
        accentBordered: true
        implicitWidth: dockRow.implicitWidth + 20
        implicitHeight: 58

        RowLayout {
            id: dockRow
            anchors.centerIn: parent
            spacing: 8

            // AI Memory Dock Button
            Rectangle {
                width: 40; height: 40; radius: 11
                gradient: Gradient { GradientStop { position: 0.0; color: "#F97316" } GradientStop { position: 1.0; color: "#EA580C" } }
                scale: memDockMouse.containsMouse ? 1.08 : 1.0
                Icon { anchors.centerIn: parent; name: "database"; size: 19; color: "#FFFFFF" }
                MouseArea {
                    id: memDockMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: homePage.openMemoryRequested()
                }
                ToolTip.visible: memDockMouse.containsMouse
                ToolTip.text: qsTr("AI 记忆")
                ToolTip.delay: 200
            }

            Repeater {
                model: homePage.installedSubApps.slice(0, 10)
                delegate: Item {
                    id: dockTileItem
                    required property var modelData
                    readonly property var gPair: homePage.cardGradientForApp(dockTileItem.modelData)
                    readonly property bool isRun: (homePage.activeEmbeddedApp && String(homePage.activeEmbeddedApp.id || "") === String(dockTileItem.modelData.id || ""))
                        || (typeof appRegistry !== "undefined" && appRegistry && typeof appRegistry.isAppRunning === "function" && appRegistry.isAppRunning(String(dockTileItem.modelData.id || "")))
                    width: 40
                    height: 44

                    Rectangle {
                        anchors.top: parent.top
                        anchors.horizontalCenter: parent.horizontalCenter
                        width: 38; height: 38; radius: 11
                        gradient: Gradient { GradientStop { position: 0.0; color: dockTileItem.gPair.start } GradientStop { position: 1.0; color: dockTileItem.gPair.end } }
                        scale: dockAppMouse.containsMouse ? 1.08 : 1.0
                        Icon { anchors.centerIn: parent; name: homePage.cardIconName(dockTileItem.modelData.id); size: 18; color: "#FFFFFF" }
                        MouseArea {
                            id: dockAppMouse
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: homePage.embeddedAppOpenRequested(dockTileItem.modelData)
                        }
                        ToolTip.visible: dockAppMouse.containsMouse
                        ToolTip.text: String(dockTileItem.modelData.name || dockTileItem.modelData.id || "")
                        ToolTip.delay: 200
                    }

                    Rectangle {
                        visible: dockTileItem.isRun
                        anchors.bottom: parent.bottom
                        anchors.horizontalCenter: parent.horizontalCenter
                        width: 5; height: 5; radius: 2.5
                        color: themeManager.colors.success
                    }
                }
            }

            Rectangle { visible: !homePage.isOfflineEdition && homePage.allowAppMarket; width: 1; height: 26; color: themeManager.colors.border }

            MipoIconButton {
                visible: !homePage.isOfflineEdition && homePage.allowAppMarket
                implicitWidth: 36; implicitHeight: 36; cornerRadius: 10
                iconName: "plus"; iconSize: 16
                accessibleLabel: qsTr("打开应用市场")
                ToolTip.visible: hovered; ToolTip.text: qsTr("前往应用市场"); ToolTip.delay: 200
                onClicked: homePage.routeRequested("apps.market")
            }
        }
    }
}
