import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Rectangle {
    id: panel

    property var record: null
    property var records: []
    property var tasks: []
    property var skills: []
    property var relationData: ({outgoing: [], backlinks: [], candidates: []})

    signal relationshipSelected(var item)

    radius: 12
    color: themeManager.colors.surface
    border.color: themeManager.colors.border

    function listHas(list, value) {
        if (!list || typeof list !== "object" || typeof list.length !== "number") return false;
        for (var i = 0; i < list.length; i++) {
            if (list[i] === value) return true;
        }
        return false;
    }

    function anchorValues(item) {
        var anchors = item && item.anchors ? item.anchors : {};
        var values = [];
        for (var key in anchors) {
            var value = anchors[key];
            if (value !== null && value !== undefined && typeof value === "object" && typeof value.length === "number") {
                for (var i = 0; i < value.length; i++) if (String(value[i] || "").trim()) values.push(String(value[i]));
            } else if (value !== null && value !== undefined && String(value).trim()) values.push(String(value));
        }
        return values;
    }

    function overlaps(left, right) {
        var values = anchorValues(left);
        var other = anchorValues(right);
        for (var i = 0; i < values.length; i++) if (other.indexOf(values[i]) >= 0) return true;
        return false;
    }

    function pushUnique(list, item) {
        for (var i = 0; i < list.length; i++) {
            if (list[i].targetKind === item.targetKind && list[i].targetId === item.targetId && list[i].relationType === item.relationType) return;
        }
        list.push(item);
    }

    function recordById(id) {
        for (var i = 0; i < panel.records.length; i++) if (panel.records[i].id === id) return panel.records[i];
        return null;
    }

    function buildRelations() {
        var outgoing = [];
        var backlinks = [];
        var candidates = [];
        var current = panel.record;
        if (!current || !current.id) return {outgoing: outgoing, backlinks: backlinks, candidates: candidates};

        if (current.task_id) {
            for (var t = 0; t < panel.tasks.length; t++) {
                var task = panel.tasks[t];
                if (task.task_id !== current.task_id) continue;
                pushUnique(outgoing, {targetKind: "task", targetId: "task:" + task.task_id, title: task.goal || task.task_id,
                    summary: task.project || "", relationType: qsTr("来源任务"), provenance: "task_id",
                    verification: task.state || "unknown", confirmed: true, available: true});
            }
        }
        if (current.canonical_id && current.canonical_id !== current.id) {
            var canonical = recordById(current.canonical_id);
            pushUnique(outgoing, {targetKind: "record", targetId: "record:" + current.canonical_id,
                title: canonical ? (canonical.title || current.canonical_id) : current.canonical_id,
                summary: canonical ? canonical.summary : qsTr("不在当前加载范围"), relationType: qsTr("修正链目标"),
                provenance: "canonical_id", verification: canonical ? (canonical.verification || "candidate") : "unloaded",
                confirmed: true, available: true});
        }
        for (var s = 0; s < panel.skills.length; s++) {
            var skill = panel.skills[s];
            if (listHas(skill.from_experiences, current.id)) {
                pushUnique(backlinks, {targetKind: "skill", targetId: "skill:" + (skill.id || skill.name),
                    title: skill.name, summary: skill.description || "", relationType: qsTr("技能引用"),
                    provenance: "from_experiences", verification: skill.status || "candidate", confirmed: true, available: true});
            }
        }
        for (var r = 0; r < panel.records.length; r++) {
            var other = panel.records[r];
            if (!other || other.id === current.id) continue;
            if (other.canonical_id === current.id) {
                pushUnique(backlinks, {targetKind: "record", targetId: "record:" + other.id, title: other.title || other.id,
                    summary: other.summary || "", relationType: qsTr("被修正记录"), provenance: "canonical_id",
                    verification: other.verification || "candidate", confirmed: true, available: true});
            } else if (current.task_id && other.task_id === current.task_id) {
                pushUnique(backlinks, {targetKind: "record", targetId: "record:" + other.id, title: other.title || other.id,
                    summary: other.summary || "", relationType: qsTr("同来源任务（推导）"), provenance: "task_id",
                    verification: other.verification || "candidate", confirmed: false, available: true});
            }
            if (candidates.length < 8 && current.project && other.project === current.project && overlaps(current, other)) {
                pushUnique(candidates, {targetKind: "record", targetId: "record:" + other.id, title: other.title || other.id,
                    summary: other.summary || "", relationType: qsTr("共享项目 / 锚点（候选）"), provenance: "project + anchors",
                    verification: other.verification || "candidate", confirmed: false, available: true});
            }
        }
        return {outgoing: outgoing, backlinks: backlinks, candidates: candidates};
    }

    function rebuild() { panel.relationData = panel.buildRelations(); }

    function outgoingItems() { return panel.relationData && panel.relationData.outgoing ? panel.relationData.outgoing : []; }
    function backlinkItems() { return panel.relationData && panel.relationData.backlinks ? panel.relationData.backlinks : []; }
    function candidateItems() { return panel.relationData && panel.relationData.candidates ? panel.relationData.candidates : []; }

    onRecordChanged: rebuild()
    onRecordsChanged: rebuild()
    onTasksChanged: rebuild()
    onSkillsChanged: rebuild()
    Component.onCompleted: rebuild()

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: Math.min(12, Math.max(0, Math.min(parent.width, parent.height) / 4))
        spacing: 7

        RowLayout {
            Layout.fillWidth: true
            Label { text: qsTr("关系与来源"); color: themeManager.colors.textSecondary; font.pixelSize: 13; font.bold: true; Layout.fillWidth: true }
            Label { text: panel.record && panel.record.project ? qsTr("项目：") + panel.record.project : qsTr("当前加载范围"); color: themeManager.colors.faint; font.pixelSize: 11; elide: Text.ElideRight }
        }
        RowLayout {
            Layout.fillWidth: true
            spacing: 6
            MipoBadge { text: qsTr("正向关联 ") + panel.outgoingItems().length; tone: "accent"; compact: true }
            MipoBadge { text: qsTr("反向引用 ") + panel.backlinkItems().length; tone: "purple"; compact: true }
            MipoBadge { visible: panel.candidateItems().length > 0; text: qsTr("候选 ") + panel.candidateItems().length; tone: "success"; compact: true }
            Item { Layout.fillWidth: true }
        }
        ScrollView {
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            ColumnLayout {
                width: parent.width
                spacing: 4
                Repeater {
                    model: panel.outgoingItems()
                    delegate: ItemDelegate {
                        Layout.fillWidth: true
                        implicitHeight: 35
                        enabled: modelData.available !== false
                        contentItem: Label {
                            text: "→ " + modelData.relationType + " · " + modelData.title
                            color: parent.enabled ? themeManager.colors.text : themeManager.colors.faint
                            font.pixelSize: 12
                            elide: Text.ElideRight
                            verticalAlignment: Text.AlignVCenter
                            anchors.fill: parent
                            anchors.leftMargin: 12
                            anchors.rightMargin: 12
                        }
                        onClicked: panel.relationshipSelected(modelData)
                        ToolTip.visible: hovered
                        ToolTip.text: modelData.provenance + " · " + modelData.verification
                    }
                }
                Repeater {
                    model: panel.backlinkItems()
                    delegate: ItemDelegate {
                        Layout.fillWidth: true
                        implicitHeight: 35
                        contentItem: Label {
                            text: "← " + modelData.relationType + " · " + modelData.title
                            color: themeManager.colors.text
                            font.pixelSize: 12
                            elide: Text.ElideRight
                            verticalAlignment: Text.AlignVCenter
                            anchors.fill: parent
                            anchors.leftMargin: 12
                            anchors.rightMargin: 12
                        }
                        onClicked: panel.relationshipSelected(modelData)
                        ToolTip.visible: hovered
                        ToolTip.text: modelData.provenance + " · " + modelData.verification
                    }
                }
                Repeater {
                    model: panel.candidateItems()
                    delegate: ItemDelegate {
                        Layout.fillWidth: true
                        implicitHeight: 35
                        contentItem: Label {
                            text: "? " + modelData.relationType + " · " + modelData.title
                            color: themeManager.colors.textSecondary
                            font.pixelSize: 12
                            elide: Text.ElideRight
                            verticalAlignment: Text.AlignVCenter
                            anchors.fill: parent
                            anchors.leftMargin: 12
                            anchors.rightMargin: 12
                        }
                        onClicked: panel.relationshipSelected(modelData)
                        ToolTip.visible: hovered
                        ToolTip.text: qsTr("候选关系，不会写入 Memory MCP")
                    }
                }
                Label {
                    visible: panel.outgoingItems().length === 0 && panel.backlinkItems().length === 0 && panel.candidateItems().length === 0
                    text: panel.record && panel.record.id ? qsTr("暂无可从真实字段确认的关系") : qsTr("选择一条真实记忆查看关系")
                    color: themeManager.colors.faint
                    font.pixelSize: 11
                }
            }
        }
    }
}
