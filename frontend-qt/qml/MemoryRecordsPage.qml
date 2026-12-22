import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "MemoryFiltering.js" as MemoryFiltering
import "GraphData.js" as GraphData
import "LocaleStrings.js" as Strings
import "AgentMeta.js" as AgentMeta

Item {
    id: page

    property bool signedIn: false
    property string pageKind: "knowledge"
    property var overview: ({})
    property var agents: []
    property var records: []
    property var projects: []
    property var tasks: []
    property var skills: []
    property var selectedRecord: null
    property var selectedHistory: []
    property var reviews: []
    property var pendingTranslation: []
    property string searchQuery: ""
    property int currentPage: 0
    property string selectedKind: ""
    property string selectedProject: ""
    property string selectedAgent: ""
    property bool showTrash: false
    property int total: 0
    property bool recordsPartial: false
    property bool recordsLoading: false
    property bool advancedOpen: false
    property var advancedFilters: ({exactId: "", anchor: "", taskId: "", kind: "", verification: "", createdAfter: "", updatedBefore: "", hasEvidence: false, hasRelations: false})
    property var catalog: localeManager.catalog

    signal recordSelected(var record)
    signal memoryEditorRequested(var record)
    signal loadRequested()
    signal searchRequested(string query)
    signal filtersChanged(string kind, string project, bool trash)
    signal agentFilterChanged(string agent)
    signal toolRequested(string tool, var payload)
    signal restoreRequested(string id)
    signal feedbackRequested(bool useful)
    signal historyRequested(string entity, string id)
    signal reviewResolved(int id, string resolution)
    signal focusGraphRequested(var record)
    signal pageRequested(int page)
    signal advancedFiltersSubmitted(var filters)
    signal selectionCleared()
    signal bindEmailRequested(string reason)

    function selectedRecordInVisibleList() {
        if (!page.selectedRecord || !page.selectedRecord.id) return false;
        var list = page.visibleRecords();
        for (var i = 0; i < list.length; i++) {
            if (list[i] && list[i].id === page.selectedRecord.id) return true;
        }
        return false;
    }

    onSearchQueryChanged: {
        if (searchField.text !== page.searchQuery) searchField.text = page.searchQuery;
    }

    function titleText() {
        if (page.pageKind === "records") return qsTr("记忆记录");
        if (page.pageKind === "tasks") return qsTr("任务记忆");
        if (page.pageKind === "experience") return qsTr("经验");
        if (page.pageKind === "evidence") return qsTr("证据");
        return qsTr("知识");
    }

    function kindOf(record) {
        return MemoryFiltering.kindOf(record);
    }

    function kindLabel(kind) {
        var keys = {task: "tasks", experience: "experience", skill: "skills", evidence: "evidence", knowledge: "knowledge", workflow: "workflow", unknown: "unknown"};
        return Strings.text(page.catalog, "graph." + (keys[kind] || "unknown"), kind);
    }

    function visibleRecords() {
        return page.records.filter(function(record) {
            if (page.pageKind !== "knowledge" && page.pageKind !== "records" && kindOf(record) !== page.pageKind) return false;
            if (page.selectedKind.length > 0 && record.kind !== page.selectedKind) return false;
            if (page.selectedProject.length > 0 && record.project !== page.selectedProject) return false;
            if (page.selectedAgent.length > 0 && AgentMeta.canonicalId(record.source_agent) !== AgentMeta.canonicalId(page.selectedAgent)) return false;
            if (page.showTrash && !record.deleted_at) return false;
            if (!page.showTrash && record.deleted_at) return false;
            if (!MemoryFiltering.categoryMatches(record, page.pageKind)) return false;
            if (!MemoryFiltering.matches(record, page.advancedFilters, page.skills)) return false;
            return true;
        });
    }

    function agentIndex(options, value) {
        var target = AgentMeta.canonicalId(value);
        if (!target || !options) return 0;
        for (var i = 0; i < options.length; i++) {
            if (options[i] && options[i].value === target) return i;
        }
        return 0;
    }

    function projectNames() {
        var values = [];
        for (var i = 0; i < page.projects.length; i++) values.push(page.projects[i].project || page.projects[i].name || page.projects[i]);
        return values;
    }

    function detailText() {
        if (!page.selectedRecord) return qsTr("选择一条记忆查看正文");
        return (page.selectedRecord.summary || "") + (page.selectedRecord.body ? "\n\n" + page.selectedRecord.body : qsTr("暂无正文"));
    }

    function advancedSummary() {
        var filters = page.advancedFilters || {};
        var values = [];
        if (filters.exactId) values.push("ID");
        if (filters.anchor) values.push(qsTr("锚点"));
        if (filters.taskId) values.push(qsTr("任务"));
        if (filters.kind) values.push(filters.kind);
        if (filters.verification) values.push(filters.verification);
        if (filters.createdAfter) values.push(qsTr("创建≥") + filters.createdAfter);
        if (filters.updatedBefore) values.push(qsTr("更新≤") + filters.updatedBefore);
        if (filters.hasEvidence) values.push(qsTr("有证据"));
        if (filters.hasRelations) values.push(qsTr("有关联"));
        return values.length > 0 ? qsTr("已启用筛选：") + values.join(" · ") : qsTr("组合条件");
    }

    function hasAdvancedFilters() {
        var filters = page.advancedFilters || {};
        return !!(filters.exactId || filters.anchor || filters.taskId || filters.kind || filters.verification ||
                 filters.createdAfter || filters.updatedBefore || filters.hasEvidence || filters.hasRelations);
    }

    function kindOptions() {
        if (page.pageKind === "knowledge") return [qsTr("全部类型"), "preference", "fact", "decision"];
        return [qsTr("全部类型"), "preference", "fact", "decision", "experience", "task", "case", "handoff"];
    }

    function verificationTone(v) {
        if (v === "verified") return "success";
        if (v === "invalid" || v === "superseded") return "danger";
        if (v === "needs_english") return "warning";
        return "neutral";
    }

    function openRelated(item) {
        if (!item) return;
        var id = item.targetId.indexOf(":") >= 0 ? item.targetId.substring(item.targetId.indexOf(":") + 1) : item.targetId;
        if (item.targetKind === "record") {
            for (var i = 0; i < page.records.length; i++) {
                if (page.records[i].id === id) { page.recordSelected(page.records[i]); return; }
            }
            page.recordSelected({id: id});
        } else if (item.targetKind === "task") {
            page.recordSelected({task_id: id});
        } else if (item.targetKind === "skill") {
            page.recordSelected({kind: "skill", name: item.title});
        }
    }

    Rectangle { anchors.fill: parent; color: themeManager.colors.canvas }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: Math.min(28, Math.max(0, Math.min(parent.width, parent.height) / 4))
        spacing: 14

        // Header
        RowLayout {
            Layout.fillWidth: true
            spacing: 10
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 4
                RowLayout {
                    spacing: 10
                    Label { text: page.titleText(); color: themeManager.colors.text; font.pixelSize: 26; font.bold: true }
                    MipoBadge {
                        visible: page.showTrash
                        text: qsTr("回收站")
                        tone: "danger"
                    }
                    MipoBadge {
                        visible: page.total > 0
                        text: page.recordsPartial
                            ? qsTr("已扫描 · ") + page.total + qsTr(" 条")
                            : qsTr("共 ") + page.total + qsTr(" 条")
                        tone: page.recordsPartial ? "warning" : "neutral"
                    }
                }
                Label {
                    text: page.recordsPartial
                        ? qsTr("已扫描部分数据，当前页加载 ") + page.visibleRecords().length + qsTr(" 条匹配")
                        : (page.total > 0 ? qsTr("当前加载 ") + page.visibleRecords().length + qsTr(" 条真实 Memory MCP 记录") : qsTr("真实 Memory MCP 数据"))
                    color: page.recordsPartial ? themeManager.colors.warning : themeManager.colors.muted
                    font.pixelSize: 13
                }
            }
            MipoButton {
                visible: page.pageKind === "knowledge" || page.pageKind === "records" || page.pageKind === "experience"
                variant: "primary"
                iconName: "plus"
                text: qsTr("新建记忆")
                onClicked: page.memoryEditorRequested(null)
            }
            MipoButton {
                text: page.showTrash ? qsTr("返回列表") : qsTr("回收站")
                highlighted: page.showTrash
                onClicked: page.filtersChanged(page.selectedKind, page.selectedProject, !page.showTrash)
            }
        }

        // Filter & Search Toolbar Card
        MipoCard {
            Layout.fillWidth: true
            implicitHeight: toolbarCol.implicitHeight + 24
            radius: 14

            ColumnLayout {
                id: toolbarCol
                anchors.fill: parent
                anchors.margins: 12
                spacing: 10

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 10
                    Timer {
                        id: searchDebounce
                        interval: 260
                        repeat: false
                        onTriggered: page.searchRequested(searchField.text.trim())
                    }
                    MipoTextField {
                        id: searchField
                        Layout.fillWidth: true
                        iconName: "search"
                        clearable: true
                        placeholderText: page.pageKind === "tasks" ? qsTr("搜索任务记忆…") : qsTr("搜索标题、正文或关键词，支持实时联想与回车查询…")
                        Component.onCompleted: text = page.searchQuery
                        onTextEdited: searchDebounce.restart()
                        onCleared: {
                            searchDebounce.stop();
                            page.searchRequested("");
                        }
                        onAccepted: {
                            searchDebounce.stop();
                            page.searchRequested(text.trim());
                        }
                    }
                    MipoComboBox {
                        id: kindFilter
                        visible: page.pageKind === "knowledge" || page.pageKind === "records"
                        Layout.preferredWidth: 168
                        model: page.kindOptions()
                        currentIndex: page.selectedKind.length === 0 ? 0 : Math.max(0, model.indexOf(page.selectedKind))
                        onActivated: page.filtersChanged(currentIndex === 0 ? "" : currentText, page.selectedProject, page.showTrash)
                    }
                    MipoComboBox {
                        id: projectFilter
                        visible: page.pageKind !== "tasks"
                        Layout.preferredWidth: 172
                        model: [qsTr("全部")].concat(page.projectNames())
                        currentIndex: page.selectedProject.length === 0 ? 0 : Math.max(0, model.indexOf(page.selectedProject))
                        onActivated: page.filtersChanged(page.selectedKind, currentText === qsTr("全部") ? "" : currentText, page.showTrash)
                    }
                    MipoComboBox {
                        id: agentFilter
                        visible: page.pageKind !== "tasks"
                        Layout.preferredWidth: 186
                        textRole: "label"
                        valueRole: "value"
                        model: AgentMeta.agentOptions(page.overview, page.agents, page.records)
                        currentIndex: page.agentIndex(model, page.selectedAgent)
                        onActivated: page.agentFilterChanged(currentValue ? String(currentValue) : "")
                    }
                    MipoButton {
                        text: page.advancedOpen ? qsTr("收起高级") : qsTr("高级筛选")
                        highlighted: page.hasAdvancedFilters() || page.advancedOpen
                        onClicked: page.advancedOpen = !page.advancedOpen
                    }
                }

                MipoBadge {
                    visible: page.hasAdvancedFilters()
                    text: page.advancedSummary()
                    tone: "accent"
                }
            }
        }

        AdvancedSearchPanel {
            id: advancedPanel
            visible: page.advancedOpen
            Layout.fillWidth: true
            Layout.preferredHeight: page.advancedOpen ? 356 : 0
            open: page.advancedOpen
            initialFilters: page.advancedFilters
            kindOptions: page.kindOptions()
            onSubmitted: function(filters) {
                page.advancedOpen = false;
                page.advancedFiltersSubmitted(filters);
                page.loadRequested();
            }
            onResetRequested: {
                page.advancedOpen = false;
                page.advancedFiltersSubmitted(({exactId: "", anchor: "", taskId: "", kind: "", verification: "", createdAfter: "", updatedBefore: "", hasEvidence: false, hasRelations: false}));
                page.searchRequested("");
            }
            onCloseRequested: page.advancedOpen = false
        }

        // Main List Container
        MipoCard {
            Layout.fillWidth: true
            Layout.fillHeight: true

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: 16
                spacing: 12

                // Pinned detail card when a record is opened via cross-page deep link (e.g. needs_english / Today / Review / Graph)
                ColumnLayout {
                    visible: page.selectedRecord !== null && !page.selectedRecordInVisibleList()
                    Layout.fillWidth: true
                    spacing: 6
                    RowLayout {
                        Layout.fillWidth: true
                        MipoBadge { text: qsTr("当前查看的跨页记录"); tone: "accent"; compact: true }
                        Label {
                            Layout.fillWidth: true
                            text: qsTr("该记录不在当前分页列表中，已置顶展示完整详情")
                            color: themeManager.colors.muted
                            font.pixelSize: 12
                            elide: Text.ElideRight
                        }
                        MipoButton {
                            text: qsTr("收起详情")
                            implicitHeight: 28
                            onClicked: page.selectionCleared()
                        }
                    }
                    Loader {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 420
                        active: page.visible && page.selectedRecord !== null && !page.selectedRecordInVisibleList()
                        sourceComponent: recordDetailComponent
                    }
                }

                ListView {
                    id: recordsList
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    Layout.minimumHeight: 140
                    clip: true
                    spacing: 8
                    model: page.visibleRecords()
                    delegate: Item {
                        id: delegateItem
                        required property var modelData
                        width: ListView.view.width
                        property bool expanded: page.selectedRecord && page.selectedRecord.id === modelData.id
                        readonly property string itemKind: GraphData.recordKind(modelData)
                        readonly property color kindColor: themeManager.graphKindColor(itemKind)
                        height: 74 + (expanded ? 452 : 0)
                        Behavior on height {
                            enabled: !themeManager.reducedMotion
                            NumberAnimation { duration: 180; easing.type: Easing.OutCubic }
                        }
                        Column {
                            anchors.fill: parent
                            spacing: 8
                            Rectangle {
                                id: recordRow
                                width: parent.width
                                height: 74
                                radius: 12
                                color: delegateItem.expanded
                                    ? themeManager.colors.accentSurface
                                    : (recordMouse.containsMouse ? themeManager.colors.hover : themeManager.colors.surfaceRaised)
                                border.color: delegateItem.expanded
                                    ? themeManager.colors.accentBorder
                                    : (recordMouse.containsMouse ? themeManager.colors.borderStrong : themeManager.colors.border)
                                Behavior on color { enabled: !themeManager.reducedMotion; ColorAnimation { duration: 130 } }
                                RowLayout {
                                    anchors.fill: parent
                                    anchors.leftMargin: 14
                                    anchors.rightMargin: 14
                                    spacing: 12

                                    Rectangle {
                                        Layout.preferredWidth: 36; Layout.preferredHeight: 36; radius: 10
                                        color: Qt.alpha(delegateItem.kindColor, themeManager.dark ? 0.16 : 0.12)
                                        Icon {
                                            anchors.centerIn: parent
                                            name: page.pageKind === "tasks" ? "bolt" : (page.pageKind === "evidence" ? "evidence" : "reader")
                                            size: 17
                                            color: delegateItem.kindColor
                                        }
                                    }

                                    ColumnLayout {
                                        Layout.fillWidth: true
                                        spacing: 4
                                        Label {
                                            text: modelData.title || qsTr("未命名记忆")
                                            color: delegateItem.expanded ? themeManager.colors.accentText : themeManager.colors.text
                                            font.pixelSize: 14
                                            font.weight: Font.DemiBold
                                            elide: Text.ElideRight
                                            Layout.fillWidth: true
                                        }
                                        RowLayout {
                                            spacing: 6
                                            MipoBadge {
                                                text: page.kindLabel(delegateItem.itemKind)
                                                tone: "custom"
                                                customColor: delegateItem.kindColor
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
                                            MipoBadge {
                                                visible: Number(modelData.reinforced || 0) > 0
                                                text: qsTr("强化 ×") + Number(modelData.reinforced || 0)
                                                tone: "success"
                                                compact: true
                                            }
                                            MipoBadge {
                                                visible: Boolean(modelData.verification)
                                                text: modelData.verification || ""
                                                tone: page.verificationTone(modelData.verification)
                                                compact: true
                                            }
                                            MipoBadge {
                                                visible: Boolean(modelData.deleted_at)
                                                text: qsTr("已删除")
                                                tone: "danger"
                                                compact: true
                                            }
                                        }
                                    }

                                    Icon {
                                        name: "chevron-right"
                                        size: 13
                                        rotation: delegateItem.expanded ? 90 : 0
                                        color: delegateItem.expanded ? themeManager.colors.accent : themeManager.colors.faint
                                        Behavior on rotation {
                                            enabled: !themeManager.reducedMotion
                                            NumberAnimation { duration: 150; easing.type: Easing.OutCubic }
                                        }
                                    }
                                }
                                MouseArea {
                                    id: recordMouse
                                    anchors.fill: parent
                                    hoverEnabled: true
                                    cursorShape: Qt.PointingHandCursor
                                    onClicked: page.recordSelected(modelData)
                                }
                            }
                            Loader {
                                width: parent.width
                                height: delegateItem.expanded ? 444 : 0
                                active: page.visible && delegateItem.expanded
                                sourceComponent: recordDetailComponent
                                Behavior on height {
                                    enabled: !themeManager.reducedMotion
                                    NumberAnimation { duration: 180; easing.type: Easing.OutCubic }
                                }
                            }
                        }
                    }

                    MipoLoadingOverlay {
                        anchors.fill: parent
                        showDelayMs: page.visibleRecords().length > 0 ? 260 : 120
                        active: page.recordsLoading
                        dimBackground: page.visibleRecords().length > 0
                        orbSize: 132
                        title: qsTr("正在查找记忆…")
                        subtitle: qsTr("正在检索并整理匹配记忆记录")
                    }

                    ColumnLayout {
                        anchors.centerIn: parent
                        visible: !page.recordsLoading && page.visibleRecords().length === 0
                        spacing: 8
                        Icon { Layout.alignment: Qt.AlignHCenter; name: "reader"; size: 30; color: themeManager.colors.faint }
                        Label { Layout.alignment: Qt.AlignHCenter; text: qsTr("没有匹配的记忆"); color: themeManager.colors.muted; font.pixelSize: 14 }
                    }
                }

                Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

                RowLayout {
                    Layout.fillWidth: true
                    MipoButton { text: qsTr("上一页"); iconName: "back"; enabled: page.currentPage > 0; onClicked: page.pageRequested(page.currentPage - 1) }
                    Label { text: qsTr("第 ") + (page.currentPage + 1) + qsTr(" 页 · 每页 20 条"); color: themeManager.colors.muted; font.pixelSize: 12; Layout.fillWidth: true; horizontalAlignment: Text.AlignHCenter }
                    MipoButton { text: qsTr("下一页"); iconName: "forward"; enabled: page.total > (page.currentPage + 1) * 20; onClicked: page.pageRequested(page.currentPage + 1) }
                }
            }
        }
    }

    Component {
        id: recordDetailComponent
        MipoCard {
            elevated: true
            accentBordered: true
            radius: 14
            ColumnLayout {
                anchors.fill: parent
                anchors.margins: 20
                spacing: 11
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8
                    Label {
                        text: page.selectedRecord ? (page.selectedRecord.title || qsTr("未命名记忆")) : qsTr("选择一条记忆")
                        color: themeManager.colors.accentText
                        font.pixelSize: 18
                        font.bold: true
                        wrapMode: Text.WordWrap
                        Layout.fillWidth: true
                    }
                    MipoButton { visible: page.selectedRecord !== null; iconName: "chart"; text: qsTr("星云定位"); onClicked: page.focusGraphRequested(page.selectedRecord) }
                    MipoButton {
                        visible: page.selectedRecord !== null
                        variant: page.selectedRecord && page.selectedRecord.deleted_at ? "primary" : "danger"
                        text: page.selectedRecord && page.selectedRecord.deleted_at ? qsTr("恢复") : qsTr("删除")
                        onClicked: page.selectedRecord && page.selectedRecord.deleted_at ? page.restoreRequested(page.selectedRecord.id) : page.toolRequested("memory.delete", {id: page.selectedRecord.id})
                    }
                    MipoButton { visible: page.selectedRecord !== null && !page.selectedRecord.deleted_at; variant: "primary"; text: qsTr("编辑"); onClicked: page.memoryEditorRequested(page.selectedRecord) }
                }
                Flow {
                    Layout.fillWidth: true
                    visible: page.selectedRecord !== null
                    spacing: 6
                    MipoBadge { text: page.selectedRecord ? (page.selectedRecord.kind || "fact") : ""; tone: "accent"; compact: true }
                    MipoBadge { text: page.selectedRecord ? (page.selectedRecord.project || qsTr("全局")) : ""; tone: "neutral"; compact: true }
                    MipoBadge {
                        text: qsTr("写入: ") + AgentMeta.displayName(page.selectedRecord ? page.selectedRecord.source_agent : "")
                        tone: "custom"
                        customColor: AgentMeta.badgeColor(page.selectedRecord ? page.selectedRecord.source_agent : "", themeManager.dark)
                        iconName: "agent"
                        compact: true
                    }
                    MipoBadge {
                        visible: Boolean(page.selectedRecord && page.selectedRecord.source_device)
                        text: page.selectedRecord ? String(page.selectedRecord.source_device || "") : ""
                        tone: "neutral"
                        compact: true
                    }
                    MipoBadge {
                        text: page.selectedRecord ? (page.selectedRecord.verification || "candidate") : ""
                        tone: page.verificationTone(page.selectedRecord ? page.selectedRecord.verification : "")
                        compact: true
                    }
                    MipoBadge {
                        visible: Boolean(page.selectedRecord && (Number(page.selectedRecord.reinforced || 0) > 0 || Number(page.selectedRecord.successes || 0) > 0))
                        text: {
                            if (!page.selectedRecord) return "";
                            var reinforced = Number(page.selectedRecord.reinforced || 0);
                            var successes = Number(page.selectedRecord.successes || 0);
                            var parts = [];
                            if (reinforced > 0) parts.push(qsTr("强化 ×") + reinforced);
                            if (successes > 0) parts.push(qsTr("命中 ×") + successes);
                            return parts.join(" · ");
                        }
                        tone: "success"
                        compact: true
                    }
                    MipoBadge {
                        text: qsTr("跨 Agent 共享")
                        tone: "info"
                        compact: true
                    }
                    MipoBadge {
                        visible: page.selectedHistory.length > 0
                        text: qsTr("历史版本 ") + page.selectedHistory.length
                        tone: "info"
                        compact: true
                    }
                }
                MemoryRelationPanel {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 148
                    record: page.selectedRecord
                    records: page.records
                    tasks: page.tasks
                    skills: page.skills
                    onRelationshipSelected: function(item) { page.openRelated(item) }
                }
                Rectangle {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    radius: 10
                    color: themeManager.colors.input
                    border.color: themeManager.colors.border
                    ScrollView {
                        anchors.fill: parent
                        anchors.margins: 12
                        clip: true
                        Label {
                            width: parent.width
                            text: page.detailText()
                            color: themeManager.colors.textSecondary
                            font.pixelSize: 14
                            wrapMode: Text.WordWrap
                            lineHeight: 1.45
                        }
                    }
                }
                RowLayout {
                    Layout.fillWidth: true
                    visible: page.selectedRecord !== null && !page.selectedRecord.deleted_at
                    spacing: 8
                    Label { text: qsTr("快速反馈"); color: themeManager.colors.muted; font.pixelSize: 12; Layout.fillWidth: true }
                    MipoButton { text: qsTr("有帮助"); onClicked: page.feedbackRequested(true) }
                    MipoButton { text: qsTr("需改进"); onClicked: page.feedbackRequested(false) }
                    MipoButton { text: qsTr("查看历史"); onClicked: page.historyRequested("record", page.selectedRecord.id) }
                }
                ColumnLayout {
                    visible: page.reviews.length > 0 || page.pendingTranslation.length > 0
                    Layout.fillWidth: true
                    spacing: 6
                    Label { text: qsTr("待处理：") + page.reviews.length + qsTr(" 个审查 · ") + page.pendingTranslation.length + qsTr(" 个待翻译"); color: themeManager.colors.accent; font.pixelSize: 12 }
                    ListView {
                        visible: page.reviews.length > 0
                        Layout.fillWidth: true
                        Layout.preferredHeight: 72
                        model: page.reviews
                        delegate: RowLayout {
                            width: ListView.view.width
                            Label { text: (modelData.first ? modelData.first.title : "") + " ↔ " + (modelData.second ? modelData.second.title : ""); color: themeManager.colors.textSecondary; elide: Text.ElideRight; Layout.fillWidth: true }
                            MipoButton { text: qsTr("合并"); onClicked: page.reviewResolved(modelData.id, "merge") }
                            MipoButton { text: qsTr("忽略"); onClicked: page.reviewResolved(modelData.id, "ignore") }
                        }
                    }
                    ListView {
                        visible: page.pendingTranslation.length > 0
                        Layout.fillWidth: true
                        Layout.preferredHeight: 46
                        model: page.pendingTranslation
                        delegate: MipoButton { text: qsTr("翻译：") + modelData.title; onClicked: page.memoryEditorRequested(modelData) }
                    }
                }
            }
        }
    }
}
