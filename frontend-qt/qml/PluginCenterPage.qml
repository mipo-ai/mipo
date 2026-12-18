import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Item {
    id: root
    property var hostResults: ({})
    property string lastHostMethod: ""
    property string searchQuery: ""
    property string activeTab: "plugins" // "plugins" | "profiles" | "bus"
    property string filterMode: "all"    // "all" | "active" | "waiting" | "custom"
    property string testInvokeOutput: ""
    property string profileJsonDraft: ""
    property bool showProfileImportBox: false

    signal hostRequested(string method, var payload)

    readonly property var pluginState: (root.hostResults && root.hostResults["plugins.list"]) || ({})
    readonly property var summary: (pluginState && pluginState.summary) || ({})
    readonly property var allPlugins: (pluginState && pluginState.plugins) || []
    readonly property var allProfiles: (pluginState && pluginState.profiles) || []
    readonly property var activeTools: (pluginState && pluginState.activeTools) || []
    readonly property var activeHooks: (pluginState && pluginState.activeHooks) || []
    readonly property var hookTraces: (root.hostResults && root.hostResults["plugins.hooks.traces"] && root.hostResults["plugins.hooks.traces"].traces)
        || (pluginState && pluginState.hookTraces)
        || []
    readonly property string exportedProfileText: {
        var exp = (root.hostResults && root.hostResults["plugins.profile.export"]) || null;
        return exp ? JSON.stringify(exp, null, 2) : "";
    }

    readonly property var filteredPlugins: {
        var out = [];
        var list = root.allPlugins || [];
        var q = String(root.searchQuery || "").trim().toLowerCase();
        for (var i = 0; i < list.length; i++) {
            var p = list[i];
            if (!p) continue;
            if (root.filterMode === "active" && p.status !== "active") continue;
            if (root.filterMode === "waiting" && p.status !== "waiting") continue;
            if (root.filterMode === "custom" && p.source !== "creator" && p.source !== "user" && p.source !== "builtin") continue;
            if (q.length > 0) {
                var hay = (String(p.id || "") + " " + String(p.name || "") + " " + String(p.description || "") + " " + String(p.kind || "")).toLowerCase();
                if (hay.indexOf(q) < 0) continue;
            }
            out.push(p);
        }
        return out;
    }

    function sendHost(method, payload) {
        root.hostRequested(method, payload || ({}));
    }

    Component.onCompleted: {
        if (!pluginState || !pluginState.plugins) {
            sendHost("plugins.list", {});
        }
    }

    onHostResultsChanged: {
        var inv = root.hostResults && root.hostResults["plugins.tool.invoke"];
        if (inv && root.lastHostMethod === "plugins.tool.invoke") {
            root.testInvokeOutput = JSON.stringify(inv, null, 2);
        }
        var exp = root.hostResults && root.hostResults["plugins.profile.export"];
        if (exp && root.showProfileImportBox && typeof profileJsonEditor !== "undefined" && profileJsonEditor) {
            var jsonStr = JSON.stringify(exp, null, 2);
            root.profileJsonDraft = jsonStr;
            if (profileJsonEditor.text !== jsonStr) {
                profileJsonEditor.text = jsonStr;
            }
        }
    }

    Rectangle {
        anchors.fill: parent
        color: themeManager.colors.canvas
    }

    ScrollView {
        id: pluginScroll
        anchors.fill: parent
        contentWidth: pluginScroll.availableWidth
        clip: true

        Item {
            width: pluginScroll.availableWidth
            implicitHeight: rootCol.implicitHeight + 44

            ColumnLayout {
                id: rootCol
                anchors.top: parent.top
                anchors.topMargin: 20
                anchors.horizontalCenter: parent.horizontalCenter
                width: Math.max(360, Math.min(1160, parent.width - 48))
                spacing: 14

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 3
                    Label {
                        text: qsTr("插件中心")
                        color: themeManager.colors.text
                        font.pixelSize: 24
                        font.bold: true
                    }
                    Label {
                        text: qsTr("统一编排本机子应用、扩展插件、动态 MCP 工具、生命周期 Hook 与场景配置方案")
                        color: themeManager.colors.muted
                        font.pixelSize: 12
                        wrapMode: Text.WordWrap
                        Layout.fillWidth: true
                    }
                }

    // Top Harness Overview Card
    MipoCard {
        Layout.fillWidth: true
        elevated: true
        implicitHeight: overviewCol.implicitHeight + 28

        ColumnLayout {
            id: overviewCol
            anchors.fill: parent
            anchors.margins: 14
            spacing: 10

            RowLayout {
                Layout.fillWidth: true
                spacing: 10

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 3
                    RowLayout {
                        spacing: 8
                        Label {
                            text: qsTr("万物皆可插件 · 可逆插件微内核")
                            color: themeManager.colors.text
                            font.pixelSize: 15
                            font.bold: true
                        }
                        MipoBadge {
                            text: qsTr("作用域 #") + String(root.pluginState.generation || 1)
                            tone: "info"
                            compact: true
                        }
                        MipoBadge {
                            text: String(root.pluginState.activeProfile || "standard")
                            tone: "accent"
                            compact: true
                        }
                    }
                    Label {
                        text: qsTr("统一编排子应用、首页卡片、动态 MCP 工具、Hook 钩子、视觉皮肤与 Agent 适配器；停用即按逆序零残留回收")
                        color: themeManager.colors.muted
                        font.pixelSize: 12
                        wrapMode: Text.WordWrap
                        Layout.fillWidth: true
                    }
                }

                MipoButton {
                    objectName: "pluginReloadButton"
                    iconName: "sync"
                    text: qsTr("重载插件")
                    onClicked: root.sendHost("plugins.reload", {})
                }

                MipoButton {
                    objectName: "openPluginCreatorButton"
                    variant: "primary"
                    iconName: "sparkles"
                    text: qsTr("现场造插件")
                    onClicked: {
                        creatorModal.resetDefaults();
                        creatorModal.open();
                    }
                }
            }

            // Live Metrics Strip
            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                Repeater {
                    model: [
                        { label: qsTr("已激活插件"), value: String(root.summary.active || 0) + " / " + String(root.summary.total || 0), tone: "accent" },
                        { label: qsTr("动态 MCP 工具"), value: String(root.summary.tools || 0), tone: "info" },
                        { label: qsTr("挂载 Hook"), value: String(root.summary.hooks || 0), tone: "purple" },
                        { label: qsTr("首页 / 顶栏插槽"), value: String((root.summary.widgets || 0) + (root.summary.slots || 0)), tone: "success" },
                        { label: qsTr("逆向回收作用域"), value: String(root.summary.disposedScopes || 0), tone: "neutral" }
                    ]
                    delegate: Rectangle {
                        required property var modelData
                        Layout.fillWidth: true
                        implicitHeight: 46
                        radius: 9
                        color: themeManager.colors.surfaceMuted
                        border.width: 1
                        border.color: themeManager.colors.borderSubtle
                        ColumnLayout {
                            anchors.fill: parent
                            anchors.margins: 8
                            spacing: 1
                            Label {
                                text: modelData.label
                                color: themeManager.colors.muted
                                font.pixelSize: 11
                                elide: Text.ElideRight
                                Layout.fillWidth: true
                            }
                            Label {
                                text: modelData.value
                                color: themeManager.colors.text
                                font.pixelSize: 14
                                font.bold: true
                            }
                        }
                    }
                }
            }
        }
    }

    // Sub-navigation Tabs
    RowLayout {
        Layout.fillWidth: true
        spacing: 8
        Repeater {
            model: [
                { id: "plugins", label: qsTr("插件管理"), obj: "pluginTab_plugins" },
                { id: "profiles", label: qsTr("场景 Profile"), obj: "pluginTab_profiles" },
                { id: "bus", label: qsTr("动态总线与 Hook"), obj: "pluginTab_bus" }
            ]
            delegate: MipoButton {
                required property var modelData
                objectName: modelData.obj
                implicitHeight: 30
                leftPadding: 14
                rightPadding: 14
                topPadding: 0
                bottomPadding: 0
                cornerRadius: 8
                highlighted: root.activeTab === modelData.id
                text: modelData.label
                onClicked: {
                    root.activeTab = modelData.id;
                    if (modelData.id === "bus") {
                        root.sendHost("plugins.hooks.traces", {});
                    }
                }
            }
        }
        Item { Layout.fillWidth: true }
    }

    // TAB 1: Plugins List & Spatial Requires Graph
    ColumnLayout {
        visible: root.activeTab === "plugins"
        Layout.fillWidth: true
        spacing: 10

        RowLayout {
            Layout.fillWidth: true
            spacing: 6
            Repeater {
                model: [
                    { id: "all", label: qsTr("全部") },
                    { id: "active", label: qsTr("已激活") },
                    { id: "waiting", label: qsTr("等待依赖") },
                    { id: "custom", label: qsTr("扩展包与自造") }
                ]
                delegate: MipoButton {
                    required property var modelData
                    implicitHeight: 26
                    leftPadding: 12
                    rightPadding: 12
                    topPadding: 0
                    bottomPadding: 0
                    cornerRadius: 13
                    font.pixelSize: 12
                    highlighted: root.filterMode === modelData.id
                    text: modelData.label
                    onClicked: root.filterMode = modelData.id
                }
            }
            Item { Layout.fillWidth: true }
        }

        Repeater {
            model: root.filteredPlugins
            delegate: MipoCard {
                id: pCard
                required property var modelData
                readonly property bool isActive: modelData.status === "active"
                readonly property bool isWaiting: modelData.status === "waiting"
                Layout.fillWidth: true
                implicitHeight: pRow.implicitHeight + 24

                RowLayout {
                    id: pRow
                    anchors.fill: parent
                    anchors.margins: 12
                    spacing: 12

                    Rectangle {
                        Layout.preferredWidth: 38
                        Layout.preferredHeight: 38
                        radius: 10
                        color: pCard.isActive ? themeManager.colors.accentSurface : themeManager.colors.surfaceMuted
                        border.width: 1
                        border.color: pCard.isActive ? themeManager.colors.accentBorder : themeManager.colors.border
                        Icon {
                            anchors.centerIn: parent
                            name: pCard.modelData.kind === "theme" ? "star"
                                : (pCard.modelData.kind === "agent_adapter" ? "agent"
                                : (pCard.modelData.kind === "subapp" ? "grid" : "layers"))
                            size: 18
                            color: pCard.isActive ? themeManager.colors.accentText : themeManager.colors.muted
                        }
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 4

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 6
                            Label {
                                text: String(pCard.modelData.name || pCard.modelData.id)
                                color: themeManager.colors.text
                                font.pixelSize: 13
                                font.bold: true
                                elide: Text.ElideRight
                            }
                            MipoBadge {
                                text: "v" + String(pCard.modelData.version || "1.0.0")
                                tone: "neutral"
                                compact: true
                            }
                            MipoBadge {
                                text: pCard.isActive ? qsTr("已激活") : (pCard.isWaiting ? qsTr("等待依赖") : qsTr("已停用"))
                                tone: pCard.isActive ? "success" : (pCard.isWaiting ? "warning" : "neutral")
                                compact: true
                            }
                            Repeater {
                                model: pCard.modelData.capability_badges || []
                                delegate: MipoBadge {
                                    required property var modelData
                                    text: String(modelData)
                                    tone: "accent"
                                    compact: true
                                }
                            }
                            Item { Layout.fillWidth: true }
                        }

                        Label {
                            visible: String(pCard.modelData.description || "").length > 0
                            text: String(pCard.modelData.description || "")
                            color: themeManager.colors.muted
                            font.pixelSize: 12
                            wrapMode: Text.WordWrap
                            Layout.fillWidth: true
                        }

                        Label {
                            visible: (pCard.modelData.requires || []).length > 0
                            text: qsTr("依赖能力：") + (pCard.modelData.requires || []).join(", ")
                                + ((pCard.modelData.missing_requires || []).length > 0
                                    ? ("  ·  " + qsTr("缺失：") + (pCard.modelData.missing_requires || []).join(", "))
                                    : "")
                            color: (pCard.modelData.missing_requires || []).length > 0
                                ? themeManager.colors.warning
                                : themeManager.colors.faint
                            font.pixelSize: 11
                            elide: Text.ElideRight
                            Layout.fillWidth: true
                        }
                    }

                    RowLayout {
                        spacing: 8
                        MipoButton {
                            visible: pCard.modelData.removable === true
                            iconName: "trash"
                            text: qsTr("卸载")
                            onClicked: root.sendHost("plugins.uninstall", { pluginId: String(pCard.modelData.id) })
                        }
                        MipoSwitch {
                            visible: pCard.modelData.toggleable === true
                            checked: pCard.modelData.enabled === true
                            onToggled: root.sendHost("plugins.toggle", {
                                pluginId: String(pCard.modelData.id),
                                enabled: checked
                            })
                        }
                        MipoBadge {
                            visible: pCard.modelData.toggleable !== true
                            text: qsTr("应用商店托管")
                            tone: "neutral"
                            compact: true
                        }
                    }
                }
            }
        }
    }

    // TAB 2: Workspace Profiles & JSON Import/Export
    ColumnLayout {
        visible: root.activeTab === "profiles"
        Layout.fillWidth: true
        spacing: 12

        GridLayout {
            Layout.fillWidth: true
            columns: width >= 720 ? 3 : 1
            columnSpacing: 10
            rowSpacing: 10

            Repeater {
                model: root.allProfiles
                delegate: MipoCard {
                    id: profCard
                    required property var modelData
                    readonly property bool isCur: modelData.active === true
                    Layout.fillWidth: true
                    active: profCard.isCur
                    implicitHeight: profCol.implicitHeight + 24

                    ColumnLayout {
                        id: profCol
                        anchors.fill: parent
                        anchors.margins: 12
                        spacing: 8

                        RowLayout {
                            Layout.fillWidth: true
                            Label {
                                text: String(profCard.modelData.name || profCard.modelData.id)
                                color: profCard.isCur ? themeManager.colors.accentText : themeManager.colors.text
                                font.pixelSize: 14
                                font.bold: true
                                Layout.fillWidth: true
                                elide: Text.ElideRight
                            }
                            MipoBadge {
                                visible: profCard.isCur
                                text: qsTr("当前生效")
                                tone: "accent"
                                compact: true
                            }
                        }

                        Label {
                            text: String(profCard.modelData.description || "")
                            color: themeManager.colors.muted
                            font.pixelSize: 12
                            wrapMode: Text.WordWrap
                            Layout.fillWidth: true
                        }

                        MipoButton {
                            Layout.fillWidth: true
                            variant: profCard.isCur ? "" : "primary"
                            enabled: !profCard.isCur
                            text: profCard.isCur ? qsTr("使用中") : qsTr("一键切换至此模式")
                            onClicked: root.sendHost("plugins.profile.apply", { profileId: String(profCard.modelData.id) })
                        }
                    }
                }
            }
        }

        MipoCard {
            Layout.fillWidth: true
            implicitHeight: profIoCol.implicitHeight + 24

            ColumnLayout {
                id: profIoCol
                anchors.fill: parent
                anchors.margins: 12
                spacing: 8

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8
                    Label {
                        text: qsTr("工作台配置方案导入与导出 (mipo.profile.v1)")
                        color: themeManager.colors.text
                        font.pixelSize: 13
                        font.bold: true
                        Layout.fillWidth: true
                    }
                    MipoButton {
                        text: qsTr("导出当前方案")
                        onClicked: {
                            root.showProfileImportBox = true;
                            root.profileJsonDraft = "";
                            root.sendHost("plugins.profile.export", {});
                        }
                    }
                    MipoButton {
                        variant: "primary"
                        text: root.showProfileImportBox ? qsTr("收起编辑框") : qsTr("导入 / 粘贴 JSON")
                        onClicked: root.showProfileImportBox = !root.showProfileImportBox
                    }
                }

                ColumnLayout {
                    visible: root.showProfileImportBox
                    Layout.fillWidth: true
                    spacing: 8
                    TextArea {
                        id: profileJsonEditor
                        Layout.fillWidth: true
                        Layout.preferredHeight: 120
                        onTextChanged: root.profileJsonDraft = text
                        color: themeManager.colors.text
                        font.family: "Menlo"
                        font.pixelSize: 11
                        background: Rectangle {
                            radius: 8
                            color: themeManager.colors.input
                            border.width: 1
                            border.color: themeManager.colors.border
                        }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        Item { Layout.fillWidth: true }
                        MipoButton {
                            variant: "primary"
                            text: qsTr("应用方案配置")
                            enabled: root.profileJsonDraft.trim().length > 0
                            onClicked: root.sendHost("plugins.profile.import", { profileJson: root.profileJsonDraft })
                        }
                    }
                }
            }
        }
    }

    // TAB 3: Live Dynamic MCP Tools & Fail-Open Hook Traces
    ColumnLayout {
        visible: root.activeTab === "bus"
        Layout.fillWidth: true
        spacing: 12

        MipoCard {
            Layout.fillWidth: true
            implicitHeight: toolsCol.implicitHeight + 24

            ColumnLayout {
                id: toolsCol
                anchors.fill: parent
                anchors.margins: 12
                spacing: 8

                Label {
                    text: qsTr("已挂载的动态 MCP 工具（热注册，卸载即回收）")
                    color: themeManager.colors.text
                    font.pixelSize: 13
                    font.bold: true
                }

                Label {
                    visible: root.activeTools.length === 0
                    text: qsTr("当前暂无扩展动态工具。可切换到「极客全能插件工坊」Profile 或使用 Creator Mode 现场生成一个工具插件。")
                    color: themeManager.colors.muted
                    font.pixelSize: 12
                    wrapMode: Text.WordWrap
                    Layout.fillWidth: true
                }

                Repeater {
                    model: root.activeTools
                    delegate: Rectangle {
                        id: tRow
                        required property var modelData
                        Layout.fillWidth: true
                        implicitHeight: 44
                        radius: 8
                        color: themeManager.colors.surfaceMuted
                        border.width: 1
                        border.color: themeManager.colors.borderSubtle
                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: 10
                            anchors.rightMargin: 10
                            spacing: 8
                            Label {
                                text: String(tRow.modelData.name || "")
                                color: themeManager.colors.accentText
                                font.family: "Menlo"
                                font.pixelSize: 12
                                font.bold: true
                            }
                            Label {
                                text: String(tRow.modelData.description || "")
                                color: themeManager.colors.muted
                                font.pixelSize: 12
                                elide: Text.ElideRight
                                Layout.fillWidth: true
                            }
                            MipoBadge {
                                text: String(tRow.modelData.handler || "kv_store")
                                tone: "neutral"
                                compact: true
                            }
                            MipoButton {
                                implicitHeight: 26
                                leftPadding: 10
                                rightPadding: 10
                                topPadding: 0
                                bottomPadding: 0
                                text: qsTr("测试调用")
                                onClicked: root.sendHost("plugins.tool.invoke", {
                                    tool: String(tRow.modelData.name || ""),
                                    arguments: { action: "list" }
                                })
                            }
                        }
                    }
                }

                Label {
                    visible: root.testInvokeOutput.length > 0
                    text: root.testInvokeOutput
                    color: themeManager.colors.success
                    font.family: "Menlo"
                    font.pixelSize: 11
                    wrapMode: Text.WrapAnywhere
                    Layout.fillWidth: true
                }
            }
        }

        MipoCard {
            Layout.fillWidth: true
            implicitHeight: tracesCol.implicitHeight + 24

            ColumnLayout {
                id: tracesCol
                anchors.fill: parent
                anchors.margins: 12
                spacing: 8

                RowLayout {
                    Layout.fillWidth: true
                    Label {
                        text: qsTr("Fail-Open 生命周期 Hook 轨迹（≤300ms 隔离保护）")
                        color: themeManager.colors.text
                        font.pixelSize: 13
                        font.bold: true
                        Layout.fillWidth: true
                    }
                    MipoButton {
                        implicitHeight: 26
                        leftPadding: 10
                        rightPadding: 10
                        topPadding: 0
                        bottomPadding: 0
                        text: qsTr("刷新轨迹")
                        onClicked: root.sendHost("plugins.hooks.traces", {})
                    }
                }

                Label {
                    visible: root.hookTraces.length === 0
                    text: qsTr("暂无 Hook 执行轨迹。开启含 Hook 的插件后，执行记忆保存、召回或任务结束即可在此查看实时审计记录。")
                    color: themeManager.colors.muted
                    font.pixelSize: 12
                    wrapMode: Text.WordWrap
                    Layout.fillWidth: true
                }

                Repeater {
                    model: root.hookTraces.slice(0, 10)
                    delegate: Rectangle {
                        id: hRow
                        required property var modelData
                        Layout.fillWidth: true
                        implicitHeight: 34
                        radius: 7
                        color: themeManager.colors.surfaceMuted
                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: 10
                            anchors.rightMargin: 10
                            spacing: 8
                            MipoBadge {
                                text: String(hRow.modelData.event || "")
                                tone: "purple"
                                compact: true
                            }
                            Label {
                                text: String(hRow.modelData.plugin_id || "") + " · " + String(hRow.modelData.detail || "")
                                color: themeManager.colors.textSecondary
                                font.pixelSize: 12
                                elide: Text.ElideRight
                                Layout.fillWidth: true
                            }
                            Label {
                                text: String(hRow.modelData.duration_ms || 0) + "ms"
                                color: themeManager.colors.muted
                                font.pixelSize: 11
                            }
                            MipoBadge {
                                text: String(hRow.modelData.outcome || "ok")
                                tone: hRow.modelData.outcome === "ok" ? "success" : "warning"
                                compact: true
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

    PluginCreatorDialog {
        id: creatorModal
        hostRequestedCallback: root.sendHost
    }
}
