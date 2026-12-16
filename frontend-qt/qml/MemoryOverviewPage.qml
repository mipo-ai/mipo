import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "GraphData.js" as GraphData
import "LocaleStrings.js" as Strings
import "AgentMeta.js" as AgentMeta

Item {
    id: page

    property bool signedIn: false
    property var overview: ({})
    property var usage: ({})
    property var records: []
    property var tasks: []
    property var connections: []
    property var devices: []
    property var hostResults: ({})
    property string username: ""
    property var catalog: localeManager.catalog

    signal routeRequested(string route)
    signal recordSelected(var record)
    signal taskSelected(var task)
    signal agentFilterRequested(string agent)
    signal refreshRequested()
    signal bindEmailRequested(string reason)

    function sourceAgentsList() {
        var raw = page.overview && page.overview.source_agents;
        if (raw === null || raw === undefined || typeof raw !== "object" || typeof raw.length !== "number") return [];
        var list = [];
        for (var i = 0; i < raw.length && list.length < 6; i++) {
            if (raw[i]) list.push(raw[i]);
        }
        return list;
    }

    function mapTotal(value) {
        var total = 0;
        for (var key in (value || ({}))) total += Number(value[key] || 0);
        return total;
    }

    function tr(key, fallback) { return Strings.text(page.catalog, key, fallback); }

    function kindLabel(kind) {
        var key = kind === "task" ? "tasks" : (kind === "skill" ? "skills" : kind);
        return page.tr("graph." + key, kind === "unknown" ? qsTr("未知类型") : kind);
    }

    function kindTotal(kind) {
        var list = overview.kinds || [];
        for (var i = 0; i < list.length; i++) if (list[i].kind === kind) return list[i].active || 0;
        return 0;
    }

    function memoryTotal() {
        if (overview.kinds && overview.kinds.length) {
            var total = 0;
            for (var i = 0; i < overview.kinds.length; i++) total += Number(overview.kinds[i].active || 0);
            return total;
        }
        return records.length;
    }

    function onlineDeviceCount() {
        return devices.filter(function(item) { return item.online === true; }).length;
    }

    function memoryConnectionCount() {
        var list = connections;
        if (!list || typeof list !== "object" || typeof list.length !== "number") return 0;
        var cnt = 0;
        for (var i = 0; i < list.length; i++) {
            var item = list[i];
            var scopes = item && item.scopes;
            if (scopes && typeof scopes.length === "number") {
                for (var j = 0; j < scopes.length; j++) {
                    if (scopes[j] === "memory") {
                        cnt += 1;
                        break;
                    }
                }
            }
        }
        return cnt;
    }

    function statusText() {
        if (!signedIn) return qsTr("本地加密记忆库已就绪（可选登录开启云同步）");
        if (devices.length === 0) return qsTr("账号已连接，等待设备状态");
        return onlineDeviceCount() + qsTr(" 台设备在线");
    }

    Rectangle {
        anchors.fill: parent
        color: themeManager.colors.canvas
    }

    readonly property real pageMargin: Math.min(28, Math.max(12, Math.min(page.width, page.height) / 4))

    ScrollView {
        id: overviewScroll
        anchors.fill: parent
        clip: true
        contentWidth: availableWidth
        contentHeight: overviewCol.implicitHeight + page.pageMargin * 2

        ColumnLayout {
            id: overviewCol
            x: page.pageMargin
            y: page.pageMargin
            width: Math.max(0, overviewScroll.availableWidth - page.pageMargin * 2)
            spacing: 18

        // Header Row
        RowLayout {
            Layout.fillWidth: true
            spacing: 12
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 4
                RowLayout {
                    spacing: 10
                    Label { text: qsTr("记忆中心"); color: themeManager.colors.text; font.pixelSize: 26; font.bold: true }
                    MipoBadge {
                        text: page.statusText()
                        tone: page.signedIn ? "success" : "neutral"
                        dot: true
                    }
                }
                Label {
                    text: qsTr("汇总全域真实记忆、任务沉淀、经验复用与技能资产")
                    color: themeManager.colors.muted
                    font.pixelSize: 13
                }
            }
            MipoBadge {
                visible: page.username.length > 0
                text: page.username
                iconName: "user"
                tone: "accent"
            }
        }

        // KPI Stat Cards
        RowLayout {
            Layout.fillWidth: true
            spacing: 12
            Repeater {
                model: [
                    {label: qsTr("全域记忆"), sub: qsTr("已同步实体"), value: page.memoryTotal(), icon: "database", color: themeManager.colors.accent, route: "memory.graph"},
                    {label: page.tr("graph.tasks", "任务"), sub: qsTr("任务与回执"), value: page.mapTotal(page.overview.tasks), icon: "bolt", color: themeManager.graphKindColor("task"), route: "memory.tasks"},
                    {label: page.tr("graph.experience", "经验"), sub: qsTr("可复用沉淀"), value: page.kindTotal("experience"), icon: "history", color: themeManager.graphKindColor("experience"), route: "memory.experience"},
                    {label: page.tr("graph.skills", "技能"), sub: qsTr("结构化技能"), value: page.mapTotal(page.overview.skills), icon: "toolbox", color: themeManager.graphKindColor("skill"), route: "skills.library"},
                    {label: qsTr("待审查"), sub: qsTr("重复与冲突"), value: page.overview.open_reviews || 0, icon: "warning", color: themeManager.colors.danger, route: "memory.review"}
                ]
                delegate: MipoCard {
                    required property var modelData
                    Layout.fillWidth: true
                    Layout.preferredHeight: 112
                    elevated: true
                    hovered: cardMouse.containsMouse
                    radius: 16

                    ColumnLayout {
                        anchors.fill: parent
                        anchors.margins: 16
                        spacing: 10

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 10
                            Rectangle {
                                Layout.preferredWidth: 32
                                Layout.preferredHeight: 32
                                radius: 10
                                color: Qt.alpha(modelData.color, themeManager.dark ? 0.16 : 0.12)
                                border.color: Qt.alpha(modelData.color, themeManager.dark ? 0.34 : 0.28)
                                border.width: 1
                                Icon { anchors.centerIn: parent; name: modelData.icon; size: 16; color: modelData.color }
                            }
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 1
                                Label { text: modelData.label; color: themeManager.colors.textSecondary; font.pixelSize: 13; font.weight: Font.Medium; Layout.fillWidth: true }
                                Label { text: modelData.sub; color: themeManager.colors.faint; font.pixelSize: 11; Layout.fillWidth: true }
                            }
                            Icon {
                                name: "chevron-right"
                                size: 12
                                color: cardMouse.containsMouse ? modelData.color : themeManager.colors.faint
                                opacity: cardMouse.containsMouse ? 1.0 : 0.55
                            }
                        }

                        Label {
                            text: Number(modelData.value).toLocaleString()
                            color: modelData.color
                            font.pixelSize: 28
                            font.bold: true
                        }
                    }

                    // Bottom accent bar on hover
                    Rectangle {
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.bottom: parent.bottom
                        anchors.leftMargin: 16
                        anchors.rightMargin: 16
                        anchors.bottomMargin: 2
                        height: 2
                        radius: 1
                        color: modelData.color
                        opacity: cardMouse.containsMouse ? 0.85 : 0.0
                        Behavior on opacity {
                            enabled: !themeManager.reducedMotion
                            NumberAnimation { duration: 150 }
                        }
                    }

                    MouseArea {
                        id: cardMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: page.routeRequested(modelData.route)
                    }
                }
            }
        }

        // Main Split Content
        RowLayout {
            Layout.fillWidth: true
            implicitHeight: Math.max(540, rightCol.implicitHeight)
            Layout.minimumHeight: Math.max(540, rightCol.implicitHeight)
            Layout.preferredHeight: Math.max(540, rightCol.implicitHeight)
            spacing: 16

            // Left: Recent Memories Card
            MipoCard {
                Layout.fillWidth: true
                Layout.minimumWidth: 380
                Layout.fillHeight: true

                ColumnLayout {
                    anchors.fill: parent
                    anchors.margins: 20
                    spacing: 14

                    RowLayout {
                        Layout.fillWidth: true
                        Icon { name: "reader"; size: 18; color: themeManager.colors.accent }
                        Label { text: qsTr("最近记忆"); color: themeManager.colors.text; font.pixelSize: 17; font.bold: true; Layout.fillWidth: true }
                        MipoButton { text: qsTr("查看全部"); flat: true; implicitHeight: 32; onClicked: page.routeRequested("memory.records") }
                    }

                    Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

                    ListView {
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        clip: true
                        spacing: 8
                        model: page.records.slice(0, 10)
                        delegate: Rectangle {
                            id: memItem
                            required property var modelData
                            readonly property string itemKind: GraphData.recordKind(modelData)
                            readonly property color kindColor: themeManager.graphKindColor(itemKind)
                            width: ListView.view.width
                            height: 62
                            radius: 12
                            color: rowMouse.containsMouse ? themeManager.colors.hover : themeManager.colors.surfaceRaised
                            border.color: rowMouse.containsMouse ? themeManager.colors.borderStrong : themeManager.colors.border
                            border.width: 1

                            Behavior on color {
                                enabled: !themeManager.reducedMotion
                                ColorAnimation { duration: 120 }
                            }

                            RowLayout {
                                anchors.fill: parent
                                anchors.leftMargin: 13
                                anchors.rightMargin: 13
                                spacing: 12

                                Rectangle {
                                    Layout.preferredWidth: 34
                                    Layout.preferredHeight: 34
                                    radius: 9
                                    color: Qt.alpha(memItem.kindColor, themeManager.dark ? 0.14 : 0.10)
                                    Icon { anchors.centerIn: parent; name: "reader"; size: 16; color: memItem.kindColor }
                                }

                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 4
                                    Label {
                                        text: modelData.title || qsTr("未命名记忆")
                                        color: themeManager.colors.text
                                        font.pixelSize: 14
                                        font.weight: Font.Medium
                                        elide: Text.ElideRight
                                        Layout.fillWidth: true
                                    }
                                    RowLayout {
                                        spacing: 6
                                        MipoBadge {
                                            text: page.kindLabel(memItem.itemKind)
                                            tone: "custom"
                                            customColor: memItem.kindColor
                                            compact: true
                                        }
                                        MipoBadge {
                                            text: modelData.project || qsTr("全局")
                                            tone: "neutral"
                                            compact: true
                                        }
                                        MipoBadge {
                                            text: AgentMeta.displayName(modelData.source_agent)
                                            tone: "custom"
                                            customColor: AgentMeta.badgeColor(modelData.source_agent, themeManager.dark)
                                            iconName: "agent"
                                            compact: true
                                        }
                                    }
                                }

                                Icon {
                                    name: "chevron-right"
                                    size: 13
                                    color: rowMouse.containsMouse ? themeManager.colors.accent : themeManager.colors.faint
                                }
                            }

                            MouseArea {
                                id: rowMouse
                                anchors.fill: parent
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                onClicked: page.recordSelected(modelData)
                            }
                        }

                        ColumnLayout {
                            anchors.centerIn: parent
                            visible: page.records.length === 0
                            spacing: 8
                            Icon { Layout.alignment: Qt.AlignHCenter; name: "database"; size: 28; color: themeManager.colors.faint }
                            Label { Layout.alignment: Qt.AlignHCenter; text: qsTr("暂无已加载记忆"); color: themeManager.colors.muted; font.pixelSize: 13 }
                        }
                    }
                }
            }

            // Right Column: Data Capabilities + Quick Actions
            ColumnLayout {
                id: rightCol
                Layout.fillWidth: false
                Layout.preferredWidth: 360
                Layout.minimumWidth: 320
                Layout.maximumWidth: 380
                Layout.fillHeight: true
                spacing: 16

                MipoCard {
                    Layout.fillWidth: true
                    implicitHeight: capCol.implicitHeight + 40
                    elevated: true
                    accentBordered: true

                    ColumnLayout {
                        id: capCol
                        anchors.fill: parent
                        anchors.margins: 20
                        spacing: 12

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 10
                            Rectangle {
                                Layout.preferredWidth: 32; Layout.preferredHeight: 32; radius: 9
                                color: themeManager.colors.accentSurface
                                border.color: themeManager.colors.accentBorder
                                Icon { anchors.centerIn: parent; name: "layers"; size: 16; color: themeManager.colors.accent }
                            }
                            Label { text: qsTr("数据能力"); color: themeManager.colors.accentText; font.pixelSize: 16; font.bold: true; Layout.fillWidth: true }
                            MipoBadge { text: "Memory MCP"; tone: "accent"; compact: true }
                        }

                        Label {
                            text: qsTr("真实记忆、任务和技能由 Memory MCP 返回，图谱装饰粒子不会进入统计或写入。")
                            color: themeManager.colors.muted
                            font.pixelSize: 12
                            lineHeight: 1.4
                            wrapMode: Text.WordWrap
                            Layout.fillWidth: true
                        }

                        Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

                        RowLayout {
                            Layout.fillWidth: true
                            Label { text: qsTr("绑定设备"); color: themeManager.colors.muted; font.pixelSize: 12; Layout.fillWidth: true }
                            MipoBadge { text: page.devices.length + qsTr(" 台"); tone: "info"; compact: true }
                        }
                        RowLayout {
                            Layout.fillWidth: true
                            Label { text: qsTr("MCP 连接"); color: themeManager.colors.muted; font.pixelSize: 12; Layout.fillWidth: true }
                            MipoBadge { text: page.connections.length + qsTr(" 个"); tone: "purple"; compact: true }
                        }
                        RowLayout {
                            Layout.fillWidth: true
                            Label { text: qsTr("凭据存储"); color: themeManager.colors.muted; font.pixelSize: 12; Layout.fillWidth: true }
                            MipoBadge {
                                text: page.hostResults["memory.info"] && page.hostResults["memory.info"].securityStorage
                                    ? (page.hostResults["memory.info"].securityStorage.available ? qsTr("共享安全存储") : qsTr("进程内"))
                                    : qsTr("检测中")
                                tone: page.hostResults["memory.info"] && page.hostResults["memory.info"].securityStorage && page.hostResults["memory.info"].securityStorage.available ? "success" : "neutral"
                                dot: true
                                compact: true
                            }
                        }

                        Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

                        MipoButton {
                            Layout.fillWidth: true
                            implicitHeight: 30
                            iconName: "agent"
                            text: qsTr("去连接 AI Agent")
                            onClicked: page.routeRequested("agents.mcp")
                        }
                    }
                }

                MipoCard {
                    Layout.fillWidth: true
                    implicitHeight: agentDistCol.implicitHeight + 30

                    ColumnLayout {
                        id: agentDistCol
                        anchors.fill: parent
                        anchors.margins: 15
                        spacing: 10

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 8
                            Label { text: qsTr("AI Agent 写入分布"); color: themeManager.colors.text; font.pixelSize: 15; font.bold: true; Layout.fillWidth: true }
                            MipoBadge { text: qsTr("跨 Agent 共享"); tone: "info"; compact: true }
                        }

                        Flow {
                            Layout.fillWidth: true
                            visible: page.sourceAgentsList().length > 0
                            spacing: 6

                            Repeater {
                                model: page.sourceAgentsList()
                                delegate: Rectangle {
                                    required property var modelData
                                    implicitWidth: chipRow.implicitWidth + 16
                                    implicitHeight: 28
                                    radius: 8
                                    color: agentDistMouse.containsMouse ? themeManager.colors.hover : themeManager.colors.surfaceRaised
                                    border.color: agentDistMouse.containsMouse ? AgentMeta.badgeColor(modelData.agent, themeManager.dark) : themeManager.colors.borderSubtle
                                    border.width: 1

                                    Row {
                                        id: chipRow
                                        anchors.centerIn: parent
                                        spacing: 6
                                        Rectangle {
                                            width: 7
                                            height: 7
                                            radius: 3.5
                                            anchors.verticalCenter: parent.verticalCenter
                                            color: AgentMeta.badgeColor(modelData.agent, themeManager.dark)
                                        }
                                        Label {
                                            text: AgentMeta.displayName(modelData.agent) + " · " + Number(modelData.total !== undefined ? modelData.total : (modelData.records !== undefined ? modelData.records : (modelData.count || 0)))
                                            color: themeManager.colors.text
                                            font.pixelSize: 11
                                            font.weight: Font.Medium
                                            anchors.verticalCenter: parent.verticalCenter
                                        }
                                    }

                                    MouseArea {
                                        id: agentDistMouse
                                        anchors.fill: parent
                                        hoverEnabled: true
                                        cursorShape: Qt.PointingHandCursor
                                        onClicked: page.agentFilterRequested(AgentMeta.canonicalId(modelData.agent))
                                    }
                                }
                            }
                        }

                        Label {
                            visible: page.sourceAgentsList().length === 0
                            Layout.fillWidth: true
                            text: qsTr("暂无 Agent 来源统计，任意工具写入后自动汇聚展示")
                            color: themeManager.colors.muted
                            font.pixelSize: 12
                            wrapMode: Text.WordWrap
                        }
                    }
                }

                MipoCard {
                    Layout.fillWidth: true
                    implicitHeight: exploreCol.implicitHeight + 40
                    Layout.minimumHeight: exploreCol.implicitHeight + 40
                    Layout.preferredHeight: exploreCol.implicitHeight + 40

                    ColumnLayout {
                        id: exploreCol
                        anchors.fill: parent
                        anchors.margins: 20
                        spacing: 12

                        Label { text: qsTr("继续探索"); color: themeManager.colors.text; font.pixelSize: 16; font.bold: true }

                        Repeater {
                            model: [
                                {icon: "chart", title: qsTr("打开记忆星云"), desc: qsTr("在三维图谱中探索实体与关系"), route: "memory.graph", color: themeManager.colors.accent},
                                {icon: "warning", title: qsTr("处理待审查记忆"), desc: qsTr("合并重复记录并解决冲突"), route: "memory.review", color: themeManager.colors.danger},
                                {icon: "agent", title: qsTr("管理 Agent 连接"), desc: qsTr("配置 MCP 令牌与项目访问范围"), route: "agents.overview", color: themeManager.colors.purple},
                                {icon: "layers", title: qsTr("迁移与加密备份"), desc: qsTr("导入 Codex/Skills 或导出记忆包"), route: "agents.transfer", color: themeManager.colors.info}
                            ]
                            delegate: Rectangle {
                                required property var modelData
                                Layout.fillWidth: true
                                Layout.preferredHeight: 60
                                radius: 12
                                color: actionMouse.containsMouse ? themeManager.colors.hover : themeManager.colors.surfaceRaised
                                border.color: actionMouse.containsMouse ? themeManager.colors.borderStrong : themeManager.colors.border
                                border.width: 1

                                Behavior on color {
                                    enabled: !themeManager.reducedMotion
                                    ColorAnimation { duration: 120 }
                                }

                                RowLayout {
                                    anchors.fill: parent
                                    anchors.leftMargin: 12
                                    anchors.rightMargin: 12
                                    spacing: 11

                                    Rectangle {
                                        Layout.preferredWidth: 34; Layout.preferredHeight: 34; radius: 9
                                        color: Qt.alpha(modelData.color, themeManager.dark ? 0.15 : 0.10)
                                        Icon { anchors.centerIn: parent; name: modelData.icon; size: 16; color: modelData.color }
                                    }

                                    ColumnLayout {
                                        Layout.fillWidth: true
                                        spacing: 2
                                        Label { text: modelData.title; color: themeManager.colors.text; font.pixelSize: 13; font.weight: Font.DemiBold; elide: Text.ElideRight; Layout.fillWidth: true }
                                        Label { text: modelData.desc; color: themeManager.colors.muted; font.pixelSize: 11; elide: Text.ElideRight; Layout.fillWidth: true }
                                    }

                                    Icon {
                                        name: "chevron-right"
                                        size: 13
                                        color: actionMouse.containsMouse ? modelData.color : themeManager.colors.faint
                                    }
                                }

                                MouseArea {
                                    id: actionMouse
                                    anchors.fill: parent
                                    hoverEnabled: true
                                    cursorShape: Qt.PointingHandCursor
                                    onClicked: page.routeRequested(modelData.route)
                                }
                            }
                        }
                    }
                }
            }
        }

        // AI 记忆提供的 MCP 工具能力参考
        MipoCard {
            Layout.fillWidth: true
            implicitHeight: memoryMcpCol.implicitHeight + 36
            Layout.minimumHeight: memoryMcpCol.implicitHeight + 36
            Layout.preferredHeight: memoryMcpCol.implicitHeight + 36

            ColumnLayout {
                id: memoryMcpCol
                anchors.fill: parent
                anchors.margins: 18
                spacing: 12

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 10
                    Rectangle {
                        Layout.preferredWidth: 34
                        Layout.preferredHeight: 34
                        radius: 10
                        color: themeManager.colors.accentSurface
                        border.color: themeManager.colors.accentBorder
                        Icon { anchors.centerIn: parent; name: "database"; size: 17; color: themeManager.colors.accent }
                    }
                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 2
                        Label { text: qsTr("AI 记忆提供的 MCP 工具"); color: themeManager.colors.text; font.pixelSize: 16; font.bold: true }
                        Label {
                            text: qsTr("已授权的 AI 助手可自动调用以下标准 Memory MCP 工具读写长期记忆、技能与任务回执")
                            color: themeManager.colors.muted
                            font.pixelSize: 12
                            wrapMode: Text.WordWrap
                            Layout.fillWidth: true
                        }
                    }
                    MipoBadge { text: page.memoryConnectionCount() + qsTr(" 个记忆连接"); tone: "info"; compact: true }
                    MipoButton {
                        implicitHeight: 32
                        iconName: "agent"
                        text: qsTr("配置 MCP 连接")
                        onClicked: page.routeRequested("agents.mcp")
                    }
                }

                Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

                GridLayout {
                    Layout.fillWidth: true
                    columns: page.width >= 1040 ? 3 : 1
                    columnSpacing: 10
                    rowSpacing: 10

                    Repeater {
                        model: [
                            {
                                category: qsTr("记忆"),
                                tone: "info",
                                desc: qsTr("长期记忆检索、召回、保存、版本更新、纠错、审查与多语言翻译"),
                                tools: "memory.save / search / recall / get / list / update / correct / delete / feedback / review / projects / pending_translation / submit_translation"
                            },
                            {
                                category: qsTr("技能"),
                                tone: "accent",
                                desc: qsTr("可复用操作流程与调试经验的检索、读取、沉淀与升级"),
                                tools: "skill.search / get / save / promote"
                            },
                            {
                                category: qsTr("任务"),
                                tone: "success",
                                desc: qsTr("多阶段任务开启、关键节点进度记录、状态查询与验证回执归档"),
                                tools: "task.begin / record / status / list / finish"
                            }
                        ]
                        delegate: Rectangle {
                            required property var modelData
                            Layout.fillWidth: true
                            Layout.fillHeight: true
                            implicitHeight: toolGroupCol.implicitHeight + 22
                            radius: 11
                            color: themeManager.colors.surfaceRaised
                            border.color: themeManager.colors.border
                            ColumnLayout {
                                id: toolGroupCol
                                anchors.fill: parent
                                anchors.margins: 11
                                spacing: 6
                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: 8
                                    MipoBadge { text: modelData.category; tone: modelData.tone; compact: true }
                                    Label { text: modelData.desc; color: themeManager.colors.muted; font.pixelSize: 11; Layout.fillWidth: true; elide: Text.ElideRight }
                                }
                                Label {
                                    text: modelData.tools
                                    color: themeManager.colors.text
                                    font.family: "Menlo"
                                    font.pixelSize: 11
                                    wrapMode: Text.WordWrap
                                    Layout.fillWidth: true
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
