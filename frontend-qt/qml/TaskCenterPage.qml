import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "AgentMeta.js" as AgentMeta

Item {
    id: page

    property bool signedIn: false
    property string route: "tasks.overview"
    property var tasks: []
    property int tasksTotal: 0
    property bool tasksLoading: false
    property var untrackedRepoAlerts: []
    property bool bypassBannerDismissed: false
    property var selectedTask: null
    property string searchQuery: ""
    property string pendingSearch: ""
    property int currentPage: 0
    readonly property int pageSize: 20
    property var displayedTasks: []
    property real savedContentY: 0
    property string lastTasksSignature: ""
    property bool resetScrollOnNextSync: false
    property bool restoringScroll: false

    signal taskSelected(var task)
    signal taskEditorRequested(var task, string mode)
    signal toolRequested(string tool, var payload)
    signal refreshRequested()
    signal silentRefreshRequested()
    signal pageRequested(int page)
    signal searchRequested(string query)
    signal bindEmailRequested(string reason)

    Component.onCompleted: page.syncDisplayedTasks(true)
    onTasksChanged: page.syncDisplayedTasks(false)
    onRouteChanged: {
        page.resetScrollOnNextSync = true;
        page.savedContentY = 0;
    }
    onCurrentPageChanged: {
        page.resetScrollOnNextSync = true;
        page.savedContentY = 0;
    }
    onSearchQueryChanged: {
        if (localSearchField.text !== page.searchQuery) localSearchField.text = page.searchQuery;
        page.resetScrollOnNextSync = true;
        page.savedContentY = 0;
    }

    function copyList(raw) {
        if (!raw || typeof raw !== "object") return [];
        var len = Number(raw.length);
        if (!isFinite(len) || len <= 0) return [];
        var out = [];
        for (var i = 0; i < len; i++) out.push(raw[i]);
        return out;
    }

    function taskListSignature(arr) {
        if (!arr || arr.length === undefined) return "";
        var parts = [];
        for (var i = 0; i < arr.length; i++) {
            var item = arr[i];
            if (!item) continue;
            parts.push([
                String(item.task_id || ""),
                String(item.state || ""),
                String(item.status || ""),
                item.auto_paused === true ? "1" : "0",
                String(item.progress_percent || 0),
                String(item.updated_at || 0),
                String(item.finished_at || 0),
                String(item.created_at || 0),
                String(item.blocked_reason || ""),
                String(item.current_step || ""),
                (item.watch && item.watch.active === true) ? ("w1:" + String(item.watch.check_count || 0) + ":" + String(item.watch.last_summary || "")) : "w0"
            ].join("|"));
        }
        return parts.join(";;");
    }

    function taskLatestTimestamp(t) {
        if (!t) return 0;
        function normMs(raw) {
            var n = Number(raw || 0);
            if (!isFinite(n) || n <= 0) return 0;
            return n < 10000000000 ? (n * 1000) : n;
        }
        return Math.max(normMs(t.finished_at), normMs(t.updated_at), normMs(t.created_at));
    }

    function taskIsCompleted(t) {
        if (!t) return false;
        return String(t.state || "") === "sedimented" || String(t.status || "") === "completed";
    }

    function syncDisplayedTasks(forceReset) {
        var nextList = page.copyList(page.tasks);
        nextList.sort(function(a, b) {
            var ca = page.taskIsCompleted(a) ? 1 : 0;
            var cb = page.taskIsCompleted(b) ? 1 : 0;
            if (ca !== cb) return ca - cb;
            var ta = page.taskLatestTimestamp(a);
            var tb = page.taskLatestTimestamp(b);
            if (tb !== ta) return tb - ta;
            var cra = Number((a && a.created_at) || 0);
            var crb = Number((b && b.created_at) || 0);
            if (crb !== cra) return crb - cra;
            return String((b && b.task_id) || "").localeCompare(String((a && a.task_id) || ""));
        });
        var sig = page.taskListSignature(nextList);
        var shouldReset = forceReset === true || page.resetScrollOnNextSync;
        if (!shouldReset && sig === page.lastTasksSignature && page.displayedTasks.length === nextList.length) {
            return;
        }
        var hasList = typeof taskList !== "undefined" && taskList;
        var targetY = shouldReset
            ? 0
            : (page.restoringScroll ? page.savedContentY : (hasList ? Math.max(0, taskList.contentY) : 0));
        page.resetScrollOnNextSync = false;
        page.lastTasksSignature = sig;
        page.savedContentY = targetY;
        page.restoringScroll = true;
        page.displayedTasks = nextList;
        if (hasList) {
            taskList.forceLayout();
            var maxY = Math.max(0, taskList.contentHeight - taskList.height);
            taskList.contentY = shouldReset ? 0 : Math.min(targetY, maxY);
        }
        Qt.callLater(function() {
            if (typeof taskList === "undefined" || !taskList) {
                page.restoringScroll = false;
                return;
            }
            taskList.forceLayout();
            var laterMaxY = Math.max(0, taskList.contentHeight - taskList.height);
            taskList.contentY = shouldReset ? 0 : Math.min(page.savedContentY, laterMaxY);
            page.restoringScroll = false;
        });
    }

    Timer {
        id: searchDebounce
        interval: 250
        repeat: false
        onTriggered: if (page.visible) page.searchRequested(page.pendingSearch)
    }

    Timer {
        id: liveTaskRefreshTimer
        interval: 15000
        repeat: true
        running: page.visible && !page.tasksLoading
        onTriggered: page.silentRefreshRequested()
    }

    function titleText() {
        if (page.route === "memory.tasks") return qsTr("任务记忆");
        if (page.route === "tasks.running") return qsTr("进行中");
        if (page.route === "tasks.waiting") return qsTr("等待处理");
        if (page.route === "tasks.completed") return qsTr("已完成");
        if (page.route === "tasks.history") return qsTr("任务历史");
        if (page.route === "tasks.runs") return qsTr("执行记录");
        return qsTr("任务中心");
    }

    function filteredTasks() { return page.displayedTasks; }
    function pageTasks() { return page.displayedTasks; }

    function pageCount() {
        return Math.max(1, Math.ceil(page.tasksTotal / page.pageSize));
    }

    function stateColor(state) {
        if (state === "sedimented") return themeManager.colors.success;
        if (state === "blocked") return themeManager.colors.danger;
        if (state === "verified_pending") return themeManager.colors.purple;
        return themeManager.colors.accent;
    }

    function stateTone(state) {
        if (state === "sedimented") return "success";
        if (state === "blocked") return "danger";
        if (state === "verified_pending") return "purple";
        return "accent";
    }

    function taskStateLabel(t) {
        if (!t) return "";
        var st = String(t.state || "pending");
        if (st === "sedimented") return qsTr("已完成");
        if (st === "blocked") return t.auto_paused === true ? qsTr("待确认") : qsTr("已阻塞");
        if (st === "verified_pending") return qsTr("待验收");
        return qsTr("进行中");
    }

    function taskStateColor(t) {
        if (t && t.state === "blocked" && t.auto_paused === true) return themeManager.colors.warning;
        return page.stateColor(t ? t.state : "pending");
    }

    function taskStateTone(t) {
        if (t && t.state === "blocked" && t.auto_paused === true) return "warning";
        return page.stateTone(t ? t.state : "pending");
    }

    function blockedReason() { return page.selectedTask ? (page.selectedTask.blocked_reason || "") : ""; }

    function taskTitle(t) {
        if (!t) return "";
        var cand = String(t.title || (t.detail && t.detail.title) || t.goal || t.task_id || "").replace(/\s+/g, " ").trim();
        if (cand.length > 96) return cand.slice(0, 93) + "…";
        return cand;
    }

    function taskDetailsText(t) {
        if (!t) return "";
        var explicit = String(t.details || (t.detail && t.detail.details) || (t.detail && t.detail.description) || "").trim();
        if (explicit.length > 0) return explicit;
        var g = String(t.goal || "").trim();
        var shortTitle = page.taskTitle(t);
        if (g.length > shortTitle.length + 4 || g.indexOf("\n") >= 0) return g;
        return "";
    }

    function taskSteps(t) {
        if (!t) return [];
        var raw = (t.steps && t.steps.length !== undefined && t.steps.length > 0)
            ? t.steps
            : (t.detail && t.detail.steps && t.detail.steps.length !== undefined ? t.detail.steps : []);
        var out = [];
        for (var i = 0; i < raw.length; i++) {
            var item = raw[i];
            if (typeof item === "string") {
                out.push({ index: i + 1, title: item, status: "pending", note: "" });
            } else if (item && typeof item === "object") {
                out.push({
                    index: item.index || (i + 1),
                    title: String(item.title || item.name || item.step || ""),
                    status: String(item.status || "pending"),
                    note: String(item.note || item.summary || "")
                });
            }
        }
        return out;
    }

    function doneStepsCount(t) {
        var list = page.taskSteps(t);
        var done = 0;
        for (var i = 0; i < list.length; i++) {
            if (list[i].status === "done") done++;
        }
        return done;
    }

    function taskRowSubtitle(t) {
        if (!t) return "";
        var cur = page.taskCurrentStep(t);
        if (String(t.state || "") === "sedimented") {
            var r = t.receipt || null;
            var pTitle = (r && r.primary && r.primary.title) ? String(r.primary.title).trim() : "";
            var pSummary = (r && r.primary && (r.primary.summary || r.primary.body))
                ? String(r.primary.summary || r.primary.body).trim() : "";
            var valSum = String(t.validation_summary || (t.detail && t.detail.validation_summary) || (r && r.validation_summary) || "").trim();
            if (pTitle.length > 0 && pTitle !== page.taskTitle(t)) return pTitle;
            if (pSummary.length > 0) return pSummary;
            if (valSum.length > 0) return valSum;
            if (cur.length > 0 && cur !== "Completed" && cur !== qsTr("已完成")) return cur;
            return qsTr("全部步骤已完成");
        }
        if (String(t.state || "") === "blocked") {
            var br = String(t.blocked_reason || "").trim();
            if (br.length > 0) return br;
        }
        return cur.length > 0 ? cur : String(t.task_id || "");
    }

    function taskProgressPercent(t) {
        if (!t) return 0;
        if (t.state === "sedimented") return 100;
        if (typeof t.progress_percent === "number") return Math.max(0, Math.min(100, Math.round(t.progress_percent)));
        if (t.detail && typeof t.detail.progress_percent === "number") return Math.max(0, Math.min(100, Math.round(t.detail.progress_percent)));
        var list = page.taskSteps(t);
        if (list.length > 0) {
            var done = page.doneStepsCount(t);
            var inProg = 0;
            for (var i = 0; i < list.length; i++) {
                if (list[i].status === "in_progress") inProg++;
            }
            if (done === list.length) return 95;
            return Math.min(95, Math.round((done * 100 + (inProg > 0 ? 25 : 0)) / list.length));
        }
        if (t.state === "verified_pending") return 75;
        return 0;
    }

    function taskCurrentStep(t) {
        if (!t) return "";
        var cur = String(t.current_step || (t.detail && t.detail.current_step) || "").trim();
        if (cur.length > 0) return cur;
        var list = page.taskSteps(t);
        for (var i = 0; i < list.length; i++) {
            if (list[i].status === "in_progress" && list[i].title) return list[i].title;
        }
        for (var j = 0; j < list.length; j++) {
            if (list[j].status === "blocked" && list[j].title) return list[j].title;
        }
        return "";
    }

    function taskProgressLogs(t) {
        if (!t) return [];
        var raw = (t.detail && t.detail.progress_logs && t.detail.progress_logs.length)
            ? t.detail.progress_logs
            : (t.records && t.records.length ? t.records : []);
        var out = [];
        for (var i = 0; i < raw.length; i++) {
            var entry = raw[i];
            if (entry && typeof entry === "object") out.push(entry);
        }
        if (out.length === 0 && t.detail && t.detail.notes && t.detail.notes.length) {
            for (var k = 0; k < t.detail.notes.length; k++) {
                out.push({ kind: "note", stage: t.stage || "implementation", summary: String(t.detail.notes[k]), timestamp: t.updated_at || 0 });
            }
        }
        return out;
    }

    function formatTaskTimestamp(ms) {
        if (!ms) return "";
        var d = new Date(Number(ms));
        if (isNaN(d.getTime())) return "";
        function pad2(n) { return n < 10 ? "0" + n : String(n); }
        return d.getFullYear() + "-" + pad2(d.getMonth() + 1) + "-" + pad2(d.getDate())
            + " " + pad2(d.getHours()) + ":" + pad2(d.getMinutes()) + ":" + pad2(d.getSeconds());
    }

    function formatTaskShortTime(ms) {
        if (!ms) return "";
        var d = new Date(Number(ms));
        if (isNaN(d.getTime())) return "";
        function pad2(n) { return n < 10 ? "0" + n : String(n); }
        return d.getFullYear() + "-" + pad2(d.getMonth() + 1) + "-" + pad2(d.getDate())
            + " " + pad2(d.getHours()) + ":" + pad2(d.getMinutes());
    }

    function stepStatusLabel(status) {
        if (status === "done") return qsTr("已完成");
        if (status === "in_progress") return qsTr("进行中");
        if (status === "blocked") return qsTr("已阻塞");
        return qsTr("待执行");
    }

    function stepStatusTone(status) {
        if (status === "done") return "success";
        if (status === "in_progress") return "accent";
        if (status === "blocked") return "danger";
        return "neutral";
    }

    Rectangle { anchors.fill: parent; color: themeManager.colors.canvas }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: Math.min(28, Math.max(0, Math.min(parent.width, parent.height) / 4))
        spacing: 16

        // Header
        RowLayout {
            Layout.fillWidth: true
            spacing: 12
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 4
                RowLayout {
                    spacing: 10
                    Label { text: page.titleText(); color: themeManager.colors.text; font.pixelSize: 26; font.bold: true }
                    MipoBadge {
                        text: page.tasksLoading ? qsTr("加载中…") : (qsTr("匹配 ") + page.tasksTotal + qsTr(" 条"))
                        tone: page.tasksLoading ? "accent" : "neutral"
                    }
                }
                Label {
                    text: qsTr("自动化任务、推进阶段与完成回执均加密保存于本机，不上传云端，离线与跨账号均可直接使用")
                    color: themeManager.colors.muted
                    font.pixelSize: 13
                }
            }
            MipoTextField {
                id: localSearchField
                Layout.preferredWidth: 256
                iconName: "search"
                clearable: true
                placeholderText: qsTr("搜索任务 ID、项目或目标…")
                Component.onCompleted: text = page.searchQuery
                onTextEdited: {
                    page.pendingSearch = text;
                    searchDebounce.restart();
                    if (page.selectedTask) page.taskSelected(null);
                }
                onCleared: {
                    page.pendingSearch = "";
                    searchDebounce.restart();
                }
            }
            MipoButton {
                variant: "primary"
                iconName: "plus"
                text: qsTr("开始任务")
                onClicked: page.taskEditorRequested(null, "begin")
            }
        }

        // Light untracked Git repo commit notice banner
        Rectangle {
            id: untrackedBanner
            visible: !page.bypassBannerDismissed && page.untrackedRepoAlerts && page.untrackedRepoAlerts.length > 0
            Layout.fillWidth: true
            implicitHeight: untrackedBannerRow.implicitHeight + 16
            radius: 10
            color: themeManager.colors.warningSurface
            border.color: themeManager.colors.warningBorder

            function untrackedRepoNamesText() {
                var list = page.untrackedRepoAlerts || [];
                var names = [];
                for (var i = 0; i < list.length; i++) {
                    if (list[i] && list[i].repo_name) names.push(String(list[i].repo_name));
                }
                return names.join(", ");
            }

            RowLayout {
                id: untrackedBannerRow
                anchors.fill: parent
                anchors.margins: 10
                spacing: 10
                Icon { name: "warning"; size: 16; color: themeManager.colors.warning }
                Label {
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    color: themeManager.colors.text
                    font.pixelSize: 12
                    text: qsTr("检测到本地托管仓库存在未入账变更：") + untrackedBanner.untrackedRepoNamesText()
                }
                MipoButton {
                    implicitHeight: 28
                    text: qsTr("补录任务")
                    onClicked: page.taskEditorRequested(null, "begin")
                }
                MipoButton {
                    implicitHeight: 28
                    text: qsTr("忽略")
                    onClicked: page.bypassBannerDismissed = true
                }
            }
        }

        // Main Task List Card
        MipoCard {
            Layout.fillWidth: true
            Layout.fillHeight: true

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: 18
                spacing: 12

                ListView {
                    id: taskList
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    Layout.minimumHeight: 150
                    clip: true
                    spacing: 8
                    boundsBehavior: Flickable.StopAtBounds
                    ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
                    model: page.displayedTasks
                    onContentYChanged: {
                        if (!page.restoringScroll && count > 0) {
                            page.savedContentY = Math.max(0, contentY);
                        }
                    }
                    delegate: Item {
                        id: taskDelegate
                        required property var modelData
                        width: ListView.view.width
                        property bool expanded: page.selectedTask && page.selectedTask.task_id === modelData.task_id
                        readonly property color stColor: page.taskStateColor(modelData)
                        readonly property int rowProgress: page.taskProgressPercent(modelData)
                        readonly property int rowStepTotal: page.taskSteps(modelData).length
                        readonly property int rowStepDone: page.doneStepsCount(modelData)
                        readonly property string rowSubtitle: page.taskRowSubtitle(modelData)
                        readonly property double rowLatestTs: page.taskLatestTimestamp(modelData)
                        height: 92 + (expanded ? 474 : 0)
                        Behavior on height {
                            enabled: !themeManager.reducedMotion
                            NumberAnimation { duration: 180; easing.type: Easing.OutCubic }
                        }
                        Column {
                            anchors.fill: parent
                            spacing: 8
                            Rectangle {
                                id: taskRow
                                width: parent.width
                                height: 92
                                radius: 12
                                color: taskDelegate.expanded
                                    ? themeManager.colors.accentSurface
                                    : (taskMouse.containsMouse ? themeManager.colors.hover : themeManager.colors.surfaceRaised)
                                border.color: taskDelegate.expanded
                                    ? themeManager.colors.accentBorder
                                    : (taskMouse.containsMouse ? themeManager.colors.borderStrong : themeManager.colors.border)
                                Behavior on color { enabled: !themeManager.reducedMotion; ColorAnimation { duration: 130 } }
                                MouseArea {
                                    id: taskMouse
                                    anchors.fill: parent
                                    hoverEnabled: true
                                    cursorShape: Qt.PointingHandCursor
                                    onClicked: page.taskSelected(modelData)
                                }
                                RowLayout {
                                    anchors.fill: parent
                                    anchors.leftMargin: 14
                                    anchors.rightMargin: 14
                                    spacing: 12
                                    Rectangle {
                                        Layout.preferredWidth: 38; Layout.preferredHeight: 38; radius: 10
                                        color: Qt.alpha(taskDelegate.stColor, themeManager.dark ? 0.16 : 0.12)
                                        Icon { anchors.centerIn: parent; name: "bolt"; size: 18; color: taskDelegate.stColor }
                                    }
                                    ColumnLayout {
                                        Layout.fillWidth: true
                                        spacing: 4
                                        Label {
                                            text: page.taskTitle(modelData)
                                            color: taskDelegate.expanded ? themeManager.colors.accentText : themeManager.colors.text
                                            font.pixelSize: 14
                                            font.weight: Font.DemiBold
                                            elide: Text.ElideRight
                                            Layout.fillWidth: true
                                        }
                                        RowLayout {
                                            spacing: 6
                                            MipoBadge { text: modelData.project || qsTr("全局"); tone: "neutral"; compact: true }
                                            MipoBadge { text: modelData.stage || "implementation"; tone: "info"; compact: true }
                                            MipoBadge {
                                                visible: Boolean(modelData.source_agent)
                                                text: AgentMeta.displayName(modelData.source_agent)
                                                tone: "custom"
                                                customColor: AgentMeta.badgeColor(modelData.source_agent, themeManager.dark)
                                                iconName: "agent"
                                                compact: true
                                            }
                                             MipoBadge {
                                                 visible: taskDelegate.rowStepTotal > 0 || taskDelegate.rowProgress > 0
                                                 text: taskDelegate.rowStepTotal > 0
                                                     ? (taskDelegate.rowProgress + "% · " + taskDelegate.rowStepDone + "/" + taskDelegate.rowStepTotal)
                                                     : (taskDelegate.rowProgress + "%")
                                                 tone: taskDelegate.rowProgress >= 100 ? "success" : "accent"
                                                 compact: true
                                             }
                                             MipoBadge {
                                                 visible: Boolean(modelData.watch && modelData.watch.active === true)
                                                 text: qsTr("巡检中 · ") + ((modelData.watch && modelData.watch.kind === "deadline_checkin") ? qsTr("定时") : (String((modelData.watch && modelData.watch.interval_secs) || 30) + "s"))
                                                 tone: "info"
                                                 compact: true
                                             }
                                            Label {
                                                text: taskDelegate.rowSubtitle
                                                color: themeManager.colors.muted
                                                font.pixelSize: 11
                                                elide: Text.ElideRight
                                                Layout.fillWidth: true
                                            }
                                        }
                                    }
                                    Label {
                                        objectName: "taskRowTimestamp"
                                        visible: taskDelegate.rowLatestTs > 0
                                        text: page.formatTaskShortTime(taskDelegate.rowLatestTs)
                                        color: themeManager.colors.muted
                                        font.pixelSize: 11
                                        HoverHandler { id: rowTsHover }
                                        ToolTip.visible: rowTsHover.hovered && taskDelegate.rowLatestTs > 0
                                        ToolTip.text: page.formatTaskTimestamp(taskDelegate.rowLatestTs)
                                        ToolTip.delay: 300
                                    }
                                    MipoBadge {
                                        text: page.taskStateLabel(modelData)
                                        tone: page.taskStateTone(modelData)
                                        dot: true
                                    }
                                    MipoButton {
                                        visible: modelData.state !== "sedimented"
                                        implicitHeight: 28
                                        leftPadding: 10
                                        rightPadding: 10
                                        text: qsTr("一键完成")
                                        onClicked: page.toolRequested("task.finish", {
                                            task_id: modelData.task_id,
                                            result: "passed",
                                            primary: {
                                                id: String(modelData.task_id || "manual"),
                                                kind: "manual_complete",
                                                title: page.taskTitle(modelData),
                                                summary: "Manually marked completed in Task Center"
                                            }
                                        })
                                    }
                                    Icon {
                                        name: "chevron-right"
                                        size: 13
                                        rotation: taskDelegate.expanded ? 90 : 0
                                        color: taskDelegate.expanded ? themeManager.colors.accent : themeManager.colors.faint
                                        Behavior on rotation {
                                            enabled: !themeManager.reducedMotion
                                            NumberAnimation { duration: 150; easing.type: Easing.OutCubic }
                                        }
                                    }
                                }
                            }
                            Loader {
                                width: parent.width
                                height: taskDelegate.expanded ? 466 : 0
                                active: page.visible && taskDelegate.expanded
                                sourceComponent: taskDetailComponent
                                Behavior on height {
                                    enabled: !themeManager.reducedMotion
                                    NumberAnimation { duration: 180; easing.type: Easing.OutCubic }
                                }
                            }
                        }
                    }

                    MipoLoadingOverlay {
                        anchors.fill: parent
                        showDelayMs: page.tasks.length > 0 ? 260 : 120
                        active: page.tasksLoading
                        dimBackground: page.tasks.length > 0
                        orbSize: 132
                        title: qsTr("正在加载任务…")
                        subtitle: qsTr("正在读取本地任务进度与执行记录")
                    }

                    ColumnLayout {
                        anchors.centerIn: parent
                        visible: !page.tasksLoading && page.tasksTotal === 0
                        spacing: 8
                        Icon { Layout.alignment: Qt.AlignHCenter; name: "bolt"; size: 30; color: themeManager.colors.faint }
                        Label { Layout.alignment: Qt.AlignHCenter; text: qsTr("没有匹配的任务"); color: themeManager.colors.muted; font.pixelSize: 14 }
                    }
                }

                Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

                RowLayout {
                    Layout.fillWidth: true
                    MipoButton { text: qsTr("上一页"); iconName: "back"; enabled: page.currentPage > 0 && !page.tasksLoading; onClicked: page.pageRequested(page.currentPage - 1) }
                    Label {
                        Layout.fillWidth: true
                        horizontalAlignment: Text.AlignHCenter
                        color: themeManager.colors.muted
                        font.pixelSize: 12
                        text: qsTr("第 ") + (page.currentPage + 1) + " / " + page.pageCount() + qsTr(" 页 · 每页 ") + page.pageSize + qsTr(" 条")
                    }
                    MipoButton { text: qsTr("下一页"); iconName: "forward"; enabled: page.currentPage + 1 < page.pageCount() && !page.tasksLoading; onClicked: page.pageRequested(page.currentPage + 1) }
                }
            }
        }
    }

    Component {
        id: taskDetailComponent
        MipoCard {
            id: detailCard
            elevated: true
            accentBordered: true
            radius: 14
            readonly property var stepsList: page.taskSteps(page.selectedTask)
            readonly property var logsList: page.taskProgressLogs(page.selectedTask)
            readonly property int progressPct: page.taskProgressPercent(page.selectedTask)
            readonly property int doneCount: page.doneStepsCount(page.selectedTask)
            readonly property string curStepText: page.taskCurrentStep(page.selectedTask)
            readonly property string detailsBodyText: page.taskDetailsText(page.selectedTask)
            readonly property string changedAreaText: page.selectedTask ? String(page.selectedTask.changed_area || (page.selectedTask.detail && page.selectedTask.detail.changed_area) || "").trim() : ""
            readonly property string validationText: page.selectedTask ? String(page.selectedTask.validation_summary || (page.selectedTask.detail && page.selectedTask.detail.validation_summary) || "").trim() : ""

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: 18
                spacing: 10
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 10
                    Label {
                        text: page.selectedTask ? page.taskTitle(page.selectedTask) : qsTr("任务详情")
                        color: themeManager.colors.accentText
                        font.pixelSize: 16
                        font.bold: true
                        elide: Text.ElideRight
                        Layout.fillWidth: true
                    }
                    MipoBadge {
                        visible: page.selectedTask !== null
                        text: page.selectedTask ? page.taskStateLabel(page.selectedTask) : ""
                        tone: page.selectedTask ? page.taskStateTone(page.selectedTask) : "neutral"
                        dot: true
                    }
                }
                Flow {
                    visible: page.selectedTask !== null
                    Layout.fillWidth: true
                    spacing: 8
                    MipoBadge { text: "ID · " + (page.selectedTask ? page.selectedTask.task_id : ""); tone: "neutral"; compact: true }
                    MipoBadge { text: qsTr("阶段 · ") + (page.selectedTask ? (page.selectedTask.stage || "implementation") : ""); tone: "info"; compact: true }
                    MipoBadge { text: qsTr("项目 · ") + (page.selectedTask ? (page.selectedTask.project || qsTr("全局")) : ""); tone: "accent"; compact: true }
                    MipoBadge {
                        visible: Boolean(page.selectedTask && page.selectedTask.source_agent)
                        text: AgentMeta.displayName(page.selectedTask ? page.selectedTask.source_agent : "")
                        tone: "custom"
                        customColor: AgentMeta.badgeColor(page.selectedTask ? page.selectedTask.source_agent : "", themeManager.dark)
                        iconName: "agent"
                        compact: true
                    }
                }

                // Live progress bar + current step readout
                Rectangle {
                    visible: page.selectedTask !== null
                    Layout.fillWidth: true
                    implicitHeight: progressCol.implicitHeight + 16
                    radius: 10
                    color: themeManager.colors.surfaceRaised
                    border.color: themeManager.colors.border
                    ColumnLayout {
                        id: progressCol
                        anchors.fill: parent
                        anchors.margins: 10
                        spacing: 6
                        RowLayout {
                            Layout.fillWidth: true
                            Label {
                                text: qsTr("当前任务进度")
                                color: themeManager.colors.text
                                font.pixelSize: 12
                                font.weight: Font.DemiBold
                            }
                            Label {
                                visible: detailCard.stepsList.length > 0
                                text: qsTr("已完成 ") + detailCard.doneCount + " / " + detailCard.stepsList.length + qsTr(" 步")
                                color: themeManager.colors.muted
                                font.pixelSize: 12
                            }
                            Item { Layout.fillWidth: true }
                            Label {
                                text: detailCard.progressPct + "%"
                                color: detailCard.progressPct >= 100 ? themeManager.colors.success : themeManager.colors.accentText
                                font.pixelSize: 13
                                font.bold: true
                            }
                        }
                        Rectangle {
                            Layout.fillWidth: true
                            height: 7
                            radius: 4
                            color: themeManager.colors.borderSubtle
                            Rectangle {
                                width: Math.max(detailCard.progressPct > 0 ? 8 : 0, parent.width * detailCard.progressPct / 100)
                                height: parent.height
                                radius: 4
                                color: (page.selectedTask && page.selectedTask.state === "blocked")
                                    ? themeManager.colors.danger
                                    : (detailCard.progressPct >= 100 ? themeManager.colors.success : themeManager.colors.accent)
                            }
                        }
                        Label {
                            Layout.fillWidth: true
                            text: (page.selectedTask && page.selectedTask.state === "sedimented")
                                ? qsTr("全部步骤已完成")
                                : (qsTr("当前推进到：") + (detailCard.curStepText.length > 0
                                    ? detailCard.curStepText
                                    : qsTr("待写入具体步骤进度")))
                            color: themeManager.colors.textSecondary
                            font.pixelSize: 12
                            elide: Text.ElideRight
                        }
                    }
                }

                Rectangle {
                    visible: page.blockedReason().length > 0
                    Layout.fillWidth: true
                    implicitHeight: blockedLabel.implicitHeight + 16
                    radius: 9
                    readonly property bool isAutoPaused: Boolean(page.selectedTask && page.selectedTask.auto_paused === true)
                    color: isAutoPaused ? themeManager.colors.warningSurface : themeManager.colors.dangerSurface
                    border.color: isAutoPaused ? themeManager.colors.warningBorder : themeManager.colors.dangerBorder
                    Label {
                        id: blockedLabel
                        anchors.fill: parent
                        anchors.margins: 8
                        text: (parent.isAutoPaused ? qsTr("待确认提示：") : qsTr("阻塞原因：")) + page.blockedReason()
                        color: parent.isAutoPaused ? themeManager.colors.warning : themeManager.colors.dangerText
                        font.pixelSize: 12
                        wrapMode: Text.WordWrap
                    }
                }

                Rectangle {
                    visible: Boolean(page.selectedTask && page.selectedTask.watch && page.selectedTask.watch.active === true)
                    Layout.fillWidth: true
                    implicitHeight: watcherBoxCol.implicitHeight + 16
                    radius: 9
                    color: themeManager.colors.infoSurface
                    border.color: themeManager.colors.infoBorder

                    ColumnLayout {
                        id: watcherBoxCol
                        anchors.fill: parent
                        anchors.margins: 8
                        spacing: 6
                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 8
                            Icon { name: "sync"; size: 14; color: themeManager.colors.info }
                            Label {
                                Layout.fillWidth: true
                                elide: Text.ElideRight
                                color: themeManager.colors.text
                                font.pixelSize: 12
                                font.weight: Font.DemiBold
                                text: qsTr("后台巡检中：") + String((page.selectedTask && page.selectedTask.watch && page.selectedTask.watch.kind) || "")
                                    + " (" + String((page.selectedTask && page.selectedTask.watch && page.selectedTask.watch.check_count) || 0) + ")"
                            }
                            MipoButton {
                                implicitHeight: 26
                                leftPadding: 8
                                rightPadding: 8
                                text: qsTr("立即检测")
                                onClicked: if (page.selectedTask) page.toolRequested("task.watch_check", { task_id: page.selectedTask.task_id })
                            }
                            MipoButton {
                                implicitHeight: 26
                                leftPadding: 8
                                rightPadding: 8
                                text: qsTr("取消巡检")
                                onClicked: if (page.selectedTask) page.toolRequested("task.watch_cancel", { task_id: page.selectedTask.task_id })
                            }
                        }
                        Label {
                            visible: Boolean(page.selectedTask && page.selectedTask.watch && page.selectedTask.watch.last_summary)
                            Layout.fillWidth: true
                            wrapMode: Text.WordWrap
                            color: themeManager.colors.textSecondary
                            font.pixelSize: 11
                            text: String((page.selectedTask && page.selectedTask.watch && page.selectedTask.watch.last_summary) || "")
                        }
                    }
                }

                Rectangle {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    radius: 10
                    color: themeManager.colors.input
                    border.color: themeManager.colors.border
                    Flickable {
                        id: detailFlick
                        anchors.fill: parent
                        anchors.margins: 12
                        clip: true
                        contentWidth: width
                        contentHeight: detailBodyCol.implicitHeight
                        boundsBehavior: Flickable.StopAtBounds
                        ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }

                        ColumnLayout {
                            id: detailBodyCol
                            width: detailFlick.width
                            spacing: 12

                            // 1. Task Details
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 4
                                Label {
                                    text: qsTr("任务详情")
                                    color: themeManager.colors.text
                                    font.pixelSize: 12
                                    font.weight: Font.DemiBold
                                }
                                Label {
                                    Layout.fillWidth: true
                                    text: detailCard.detailsBodyText.length > 0
                                        ? detailCard.detailsBodyText
                                        : qsTr("暂无补充任务详情。")
                                    color: detailCard.detailsBodyText.length > 0 ? themeManager.colors.textSecondary : themeManager.colors.muted
                                    font.pixelSize: 12
                                    wrapMode: Text.WordWrap
                                    lineHeight: 1.4
                                }
                                Label {
                                    visible: detailCard.changedAreaText.length > 0
                                    Layout.fillWidth: true
                                    text: qsTr("变更范围：") + detailCard.changedAreaText
                                    color: themeManager.colors.muted
                                    font.pixelSize: 11
                                    wrapMode: Text.WordWrap
                                }
                                Label {
                                    visible: detailCard.validationText.length > 0
                                    Layout.fillWidth: true
                                    text: qsTr("验证摘要：") + detailCard.validationText
                                    color: themeManager.colors.muted
                                    font.pixelSize: 11
                                    wrapMode: Text.WordWrap
                                }
                            }

                            // 2. Steps Checklist
                            ColumnLayout {
                                visible: detailCard.stepsList.length > 0
                                Layout.fillWidth: true
                                spacing: 6
                                Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }
                                Label {
                                    text: qsTr("步骤执行清单")
                                    color: themeManager.colors.text
                                    font.pixelSize: 12
                                    font.weight: Font.DemiBold
                                }
                                Repeater {
                                    model: detailCard.stepsList
                                    delegate: RowLayout {
                                        required property var modelData
                                        Layout.fillWidth: true
                                        spacing: 8
                                        MipoBadge {
                                            text: page.stepStatusLabel(modelData.status)
                                            tone: page.stepStatusTone(modelData.status)
                                            compact: true
                                        }
                                        Label {
                                            Layout.fillWidth: true
                                            text: modelData.index + ". " + modelData.title
                                                + (modelData.note ? (" — " + modelData.note) : "")
                                            color: modelData.status === "done"
                                                ? themeManager.colors.muted
                                                : (modelData.status === "in_progress" ? themeManager.colors.text : themeManager.colors.textSecondary)
                                            font.pixelSize: 12
                                            wrapMode: Text.WordWrap
                                        }
                                    }
                                }
                            }

                            // 3. Progress Timeline
                            ColumnLayout {
                                visible: detailCard.logsList.length > 0
                                Layout.fillWidth: true
                                spacing: 6
                                Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }
                                Label {
                                    text: qsTr("进度推进记录")
                                    color: themeManager.colors.text
                                    font.pixelSize: 12
                                    font.weight: Font.DemiBold
                                }
                                Repeater {
                                    model: detailCard.logsList
                                    delegate: Rectangle {
                                        required property var modelData
                                        Layout.fillWidth: true
                                        implicitHeight: logCol.implicitHeight + 12
                                        radius: 8
                                        color: themeManager.colors.surfaceRaised
                                        border.color: themeManager.colors.borderSubtle
                                        ColumnLayout {
                                            id: logCol
                                            anchors.fill: parent
                                            anchors.margins: 8
                                            spacing: 3
                                            RowLayout {
                                                Layout.fillWidth: true
                                                spacing: 6
                                                MipoBadge {
                                                    text: String(modelData.stage || modelData.kind || "progress")
                                                    tone: modelData.result === "blocked" ? "danger" : "info"
                                                    compact: true
                                                }
                                                Label {
                                                    visible: Boolean(modelData.current_step)
                                                    text: String(modelData.current_step || "")
                                                    color: themeManager.colors.accentText
                                                    font.pixelSize: 11
                                                    elide: Text.ElideRight
                                                    Layout.fillWidth: true
                                                }
                                                Item { visible: !Boolean(modelData.current_step); Layout.fillWidth: true }
                                                Label {
                                                    text: page.formatTaskTimestamp(modelData.timestamp)
                                                    color: themeManager.colors.faint
                                                    font.pixelSize: 10
                                                }
                                            }
                                            Label {
                                                visible: Boolean(modelData.summary || modelData.note || modelData.blocked_reason)
                                                Layout.fillWidth: true
                                                text: String(modelData.summary || modelData.note || modelData.blocked_reason || "")
                                                color: themeManager.colors.textSecondary
                                                font.pixelSize: 12
                                                wrapMode: Text.WordWrap
                                            }
                                        }
                                    }
                                }
                            }

                            // 4. Completion Receipt
                            ColumnLayout {
                                visible: Boolean(page.selectedTask && page.selectedTask.receipt)
                                Layout.fillWidth: true
                                spacing: 4
                                Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }
                                Label {
                                    text: qsTr("完成回执")
                                    color: themeManager.colors.success
                                    font.pixelSize: 12
                                    font.weight: Font.DemiBold
                                }
                                Label {
                                    Layout.fillWidth: true
                                    text: {
                                        var r = page.selectedTask ? page.selectedTask.receipt : null;
                                        if (!r) return "";
                                        var lines = [];
                                        if (r.result) lines.push(qsTr("结果：") + String(r.result));
                                        if (r.primary && r.primary.title) lines.push(qsTr("结论标题：") + String(r.primary.title));
                                        if (r.primary && (r.primary.summary || r.primary.body)) lines.push(String(r.primary.summary || r.primary.body));
                                        if (r.validation_summary) lines.push(qsTr("验证：") + String(r.validation_summary));
                                        if (r.changed_area) lines.push(qsTr("改动范围：") + String(r.changed_area));
                                        return lines.length > 0 ? lines.join("\n") : JSON.stringify(r, null, 2);
                                    }
                                    color: themeManager.colors.textSecondary
                                    font.pixelSize: 12
                                    wrapMode: Text.WordWrap
                                    lineHeight: 1.35
                                }
                            }
                        }
                    }
                }
                RowLayout {
                    visible: page.selectedTask !== null
                    Layout.fillWidth: true
                    spacing: 8
                    MipoButton { text: qsTr("记录进度"); enabled: page.selectedTask && page.selectedTask.state !== "sedimented"; onClicked: page.taskEditorRequested(page.selectedTask, "record") }
                    MipoButton { variant: "primary"; text: qsTr("完成并生成回执"); enabled: page.selectedTask && page.selectedTask.state !== "sedimented"; onClicked: page.taskEditorRequested(page.selectedTask, "finish") }
                    Item { Layout.fillWidth: true }
                }
            }
        }
    }
}
