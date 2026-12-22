import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Item {
    id: page

    property bool signedIn: false
    property var reviews: []
    property var pendingTranslation: []
    property var hostResults: ({})
    property string lastHostMethod: ""
    property bool showHistoryOnly: false
    property int currentTabIndex: 0
    property string pendingForceRevertSnapshotId: ""

    signal resolveRequested(var reviewId, string resolution)
    signal recordSelected(var record)
    signal refreshRequested()
    signal routeRequested(string route)
    signal hostRequested(string method, var payload)

    function reviewLabel(value) {
        if (value === "duplicate") return qsTr("可能重复");
        if (value === "conflict") return qsTr("内容冲突");
        if (value === "offline" || value === "offline_conflict") return qsTr("离线冲突");
        if (value === "unhelpful") return qsTr("反馈需改进");
        return value || qsTr("待审查");
    }

    function reviewTone(value) {
        if (value === "duplicate") return "purple";
        if (value === "unhelpful") return "warning";
        if (value === "conflict" || value === "offline" || value === "offline_conflict") return "danger";
        return "accent";
    }

    function reviewScoreText(item) {
        if (!item || item.score === undefined || item.score === null) return "";
        if (item.kind === "unhelpful") return qsTr("负面反馈 ") + Math.round(Number(item.score)) + qsTr(" 次");
        return qsTr("相似度 ") + Math.round(Number(item.score) * 100) + "%";
    }

    function offlineItems() {
        var result = page.hostResults && page.hostResults["memory.offline_rejected"];
        return result && result.rejected ? result.rejected : [];
    }

    function intelCapabilities() {
        return (page.hostResults && page.hostResults["memory.intel.capabilities"]) || null;
    }

    function intelLastError() {
        return (page.hostResults && page.hostResults["memory.intel.lastError"]) || null;
    }

    function proposals() {
        var result = page.hostResults && page.hostResults["memory.intel.proposals"];
        return result && result.proposals ? result.proposals : [];
    }

    function pendingProposals() {
        return page.proposals().filter(function(item) {
            return !item.status || item.status === "pending_review";
        });
    }

    function snapshots() {
        var result = page.hostResults && page.hostResults["memory.intel.snapshots"];
        return result && result.snapshots ? result.snapshots : [];
    }

    function proposalKindLabel(kind) {
        if (kind === "merge") return qsTr("合并建议");
        if (kind === "temporal_supersede") return qsTr("时序演进");
        if (kind === "contradiction") return qsTr("冲突审查");
        if (kind === "skill_draft" || kind === "skill_update") return qsTr("技能提炼");
        if (kind === "archive_low_value") return qsTr("归档建议");
        return kind || qsTr("智能建议");
    }

    function proposalKindTone(kind) {
        if (kind === "merge") return "purple";
        if (kind === "temporal_supersede") return "info";
        if (kind === "contradiction") return "danger";
        if (kind === "skill_draft" || kind === "skill_update") return "success";
        if (kind === "archive_low_value") return "warning";
        return "accent";
    }

    function formatTime(value) {
        if (!value) return qsTr("未知时间");
        var numeric = Number(value);
        var date = isNaN(numeric) ? new Date(value) : new Date(numeric);
        if (isNaN(date.getTime())) return String(value);
        return Qt.formatDateTime(date, "yyyy-MM-dd HH:mm");
    }

    function isConcurrentError(errObj) {
        if (!errObj) return false;
        var msg = String(errObj.message || "") + " " + String(errObj.code || "");
        return msg.indexOf("CONCURRENT_MODIFICATION") !== -1;
    }

    function snapshotOperationLabel(op) {
        if (op === "merge") return qsTr("合并变更快照");
        if (op === "temporal_supersede") return qsTr("时序覆盖快照");
        if (op === "contradiction") return qsTr("冲突治理快照");
        if (op === "skill_draft" || op === "skill_update") return qsTr("技能提炼快照");
        if (op === "archive_low_value") return qsTr("归档清理快照");
        if (op === "keep_both") return qsTr("并存版本快照");
        return op || qsTr("修订快照");
    }

    Rectangle { anchors.fill: parent; color: themeManager.colors.canvas }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: Math.min(28, Math.max(0, Math.min(parent.width, parent.height) / 4))
        spacing: 16

        RowLayout {
            Layout.fillWidth: true
            spacing: 10
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 4
                RowLayout {
                    spacing: 10
                    Label { text: qsTr("审查中心"); color: themeManager.colors.text; font.pixelSize: 26; font.bold: true }
                    MipoBadge {
                        visible: page.intelCapabilities() !== null
                        text: {
                            var caps = page.intelCapabilities();
                            if (!caps) return "";
                            return caps.activeProvider && caps.activeProvider.tier === "pro"
                                ? qsTr("记忆智能：Pro")
                                : qsTr("记忆智能：Basic 开源引擎");
                        }
                        tone: page.intelCapabilities() && page.intelCapabilities().activeProvider && page.intelCapabilities().activeProvider.tier === "pro" ? "success" : "info"
                        compact: true
                    }
                    MipoBadge {
                        visible: Boolean(page.intelCapabilities() && page.intelCapabilities().fallbackActive && page.intelCapabilities().fallbackReason)
                        text: qsTr("已自动回退 Basic")
                        tone: "warning"
                        compact: true
                    }
                }
                Label { text: qsTr("重复、冲突、记忆智能提案与快照撤销均由 Host 统一事务治理"); color: themeManager.colors.muted; font.pixelSize: 13 }
            }
            MipoButton {
                variant: "primary"
                text: qsTr("扫描建议")
                onClicked: page.hostRequested("memory.intel.analyze", { persist: true, maxProposals: 20 })
            }
            MipoButton {
                variant: (page.currentTabIndex === 4 && page.showHistoryOnly) ? "secondary" : "default"
                text: (page.currentTabIndex === 4 && page.showHistoryOnly) ? qsTr("返回全部审查") : (qsTr("操作历史 (") + page.snapshots().length + ")")
                onClicked: {
                    if (page.currentTabIndex !== 4) {
                        page.currentTabIndex = 4;
                        page.showHistoryOnly = true;
                    } else {
                        page.showHistoryOnly = !page.showHistoryOnly;
                    }
                }
            }
            MipoButton { text: qsTr("待翻译 (") + page.pendingTranslation.length + ")"; onClicked: page.routeRequested("memory.translate") }
            MipoButton { text: qsTr("读取离线拒绝"); onClicked: page.hostRequested("memory.offline_rejected", {}) }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: 12
            Repeater {
                model: [
                    {label: qsTr("智能提案"), value: page.pendingProposals().length, icon: "sparkles", color: themeManager.colors.purple},
                    {label: qsTr("待处理审查"), value: page.reviews.length, icon: "warning", color: themeManager.colors.accent},
                    {label: qsTr("修订快照"), value: page.snapshots().length, icon: "history", color: themeManager.colors.success},
                    {label: qsTr("冲突 / 拒绝"), value: page.reviews.filter(function(item) { return item.kind !== "duplicate"; }).length, icon: "shield", color: themeManager.colors.danger}
                ]
                delegate: MipoCard {
                    required property var modelData
                    Layout.fillWidth: true
                    Layout.preferredHeight: 86
                    elevated: true
                    radius: 14
                    RowLayout {
                        anchors.fill: parent
                        anchors.margins: 16
                        spacing: 12
                        Rectangle {
                            Layout.preferredWidth: 38; Layout.preferredHeight: 38; radius: 10
                            color: Qt.alpha(modelData.color, themeManager.dark ? 0.16 : 0.12)
                            Icon { anchors.centerIn: parent; name: modelData.icon; size: 18; color: modelData.color }
                        }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2
                            Label { text: modelData.label; color: themeManager.colors.muted; font.pixelSize: 12 }
                            Label { text: modelData.value; color: modelData.color; font.pixelSize: 24; font.bold: true }
                        }
                    }
                }
            }
        }

        Rectangle {
            visible: page.intelLastError() !== null
            Layout.fillWidth: true
            implicitHeight: errCol.implicitHeight + 20
            radius: 12
            color: themeManager.colors.warningSurface
            border.color: themeManager.colors.warningBorder
            ColumnLayout {
                id: errCol
                anchors.fill: parent
                anchors.margins: 10
                spacing: 4
                Label {
                    text: {
                        var err = page.intelLastError();
                        if (!err) return "";
                        return page.isConcurrentError(err)
                            ? qsTr("检测到并发修改：部分目标记忆在应用后已被其他 Agent 更新，普通撤销已拦截保护。若确认覆盖较新版本，可在对应快照点击「强制撤销」。")
                            : (qsTr("记忆智能操作提示：") + String(err.message || err.code || ""));
                    }
                    color: themeManager.colors.warning
                    font.pixelSize: 12
                    wrapMode: Text.WordWrap
                    Layout.fillWidth: true
                }
            }
        }

        Flow {
            Layout.fillWidth: true
            spacing: 8
            Repeater {
                model: [
                    { index: 0, label: qsTr("工作台"), count: 0 },
                    { index: 1, label: qsTr("记忆整合"), count: page.pendingProposals().filter(function(p) { return p.kind === "merge" || p.kind === "archive_low_value" || p.kind === "skill_draft" || p.kind === "skill_update"; }).length },
                    { index: 2, label: qsTr("冲突治理"), count: page.pendingProposals().filter(function(p) { return p.kind === "contradiction" || p.kind === "temporal_supersede"; }).length },
                    { index: 3, label: qsTr("自适应召回"), count: 0 },
                    { index: 4, label: qsTr("基础审查与离线"), count: page.reviews.length + page.offlineItems().length },
                    { index: 5, label: qsTr("引擎与授权"), count: 0 }
                ]
                delegate: MipoButton {
                    required property var modelData
                    implicitHeight: 34
                    variant: page.currentTabIndex === modelData.index ? "primary" : "default"
                    text: modelData.count > 0 ? (modelData.label + " (" + modelData.count + ")") : modelData.label
                    onClicked: page.currentTabIndex = modelData.index
                }
            }
        }

        MipoCard {
            Layout.fillWidth: true
            Layout.fillHeight: true
            StackLayout {
                id: reviewTabs
                anchors.fill: parent
                anchors.margins: 18
                currentIndex: page.currentTabIndex

                MemoryIntelWorkbenchTab {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    page: page
                    onSwitchTabRequested: function(tabIndex) { page.currentTabIndex = tabIndex; }
                }

                MemoryConsolidationTab {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    page: page
                }

                MemoryConflictTab {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    page: page
                }

                MemoryRecallTab {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    page: page
                }

                ScrollView {
                    id: reviewScroll
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    clip: true
                    contentWidth: availableWidth
                    ColumnLayout {
                    width: reviewScroll.availableWidth
                    spacing: 14

                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.topMargin: 48
                        visible: !page.showHistoryOnly && page.reviews.length === 0 && page.pendingProposals().length === 0 && page.snapshots().length === 0
                        spacing: 8
                        Icon { Layout.alignment: Qt.AlignHCenter; name: "checkbox"; size: 32; color: themeManager.colors.success; opacity: 0.7 }
                        Label { Layout.alignment: Qt.AlignHCenter; text: qsTr("当前没有待处理审查，可点击右上角「扫描建议」检查记忆合并与冲突"); color: themeManager.colors.muted; font.pixelSize: 14 }
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.topMargin: 48
                        visible: page.showHistoryOnly && page.snapshots().length === 0
                        spacing: 8
                        Icon { Layout.alignment: Qt.AlignHCenter; name: "history"; size: 32; color: themeManager.colors.muted; opacity: 0.7 }
                        Label { Layout.alignment: Qt.AlignHCenter; text: qsTr("暂无可回滚的操作历史快照"); color: themeManager.colors.muted; font.pixelSize: 14 }
                    }

                    Label {
                        visible: !page.showHistoryOnly && page.pendingProposals().length > 0
                        text: qsTr("记忆智能建议（待人工确认 · Host 统一写入）")
                        color: themeManager.colors.text
                        font.pixelSize: 15
                        font.bold: true
                    }

                    Repeater {
                        model: page.showHistoryOnly ? [] : page.pendingProposals()
                        delegate: MipoCard {
                            id: proposalDelegate
                            required property var modelData
                            Layout.fillWidth: true
                            implicitHeight: propCol.implicitHeight + 32
                            elevated: true
                            radius: 14
                            ColumnLayout {
                                id: propCol
                                anchors.fill: parent
                                anchors.margins: 16
                                spacing: 12
                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: 8
                                    MipoBadge { text: page.proposalKindLabel(modelData.kind); tone: page.proposalKindTone(modelData.kind); dot: true }
                                    MipoBadge {
                                        text: qsTr("置信度 ") + Math.round(Number(modelData.confidence || 0) * 100) + "%"
                                        tone: "info"
                                        compact: true
                                    }
                                    MipoBadge {
                                        text: qsTr("引擎：") + String(modelData.provider_id || "basic")
                                        tone: "neutral"
                                        compact: true
                                    }
                                    Item { Layout.fillWidth: true }
                                    Label {
                                        text: page.formatTime(modelData.created_at)
                                        color: themeManager.colors.faint
                                        font.pixelSize: 11
                                    }
                                }

                                Rectangle {
                                    Layout.fillWidth: true
                                    implicitHeight: reasonCol.implicitHeight + 18
                                    radius: 10
                                    color: themeManager.colors.input
                                    border.color: themeManager.colors.borderSubtle
                                    ColumnLayout {
                                        id: reasonCol
                                        anchors.fill: parent
                                        anchors.margins: 9
                                        spacing: 4
                                        Label {
                                            text: qsTr("分析依据与冲突原因：") + String(modelData.reason || qsTr("检测到高度相关或存在演进关系的记忆"))
                                            color: themeManager.colors.text
                                            font.pixelSize: 12
                                            wrapMode: Text.WordWrap
                                            Layout.fillWidth: true
                                        }
                                        Label {
                                            visible: Boolean(modelData.evidence && modelData.evidence.length > 0)
                                            text: {
                                                var ev = modelData.evidence;
                                                if (!ev || !ev.length) return "";
                                                var parts = [];
                                                for (var i = 0; i < ev.length; i++) {
                                                    var item = ev[i];
                                                    if (item && typeof item === "object") {
                                                        var prefix = item.source_agent ? ("[" + String(item.source_agent) + "] ") : "";
                                                        var ts = item.timestamp ? (page.formatTime(item.timestamp) + " ") : "";
                                                        parts.push(prefix + ts + String(item.excerpt || item.memory_id || ""));
                                                    } else {
                                                        parts.push(String(item));
                                                    }
                                                }
                                                return qsTr("证据详情：") + parts.join(" · ");
                                            }
                                            color: themeManager.colors.muted
                                            font.pixelSize: 11
                                            wrapMode: Text.WordWrap
                                            Layout.fillWidth: true
                                        }
                                    }
                                }

                                Label {
                                    visible: Boolean(modelData.target_records && modelData.target_records.length > 0)
                                    text: qsTr("涉及原始记忆（保留完整来源与时间变化）：")
                                    color: themeManager.colors.muted
                                    font.pixelSize: 12
                                }

                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 8
                                    Repeater {
                                        model: modelData.target_records || []
                                        delegate: Rectangle {
                                            required property var modelData
                                            property var parentProposal: proposalDelegate.modelData
                                            Layout.fillWidth: true
                                            implicitHeight: srcRecCol.implicitHeight + 20
                                            radius: 10
                                            color: themeManager.colors.surface
                                            border.color: parentProposal && parentProposal.active_memory_id === modelData.id ? themeManager.colors.accentBorder : themeManager.colors.border
                                            ColumnLayout {
                                                id: srcRecCol
                                                anchors.fill: parent
                                                anchors.margins: 10
                                                spacing: 4
                                                RowLayout {
                                                    Layout.fillWidth: true
                                                    spacing: 6
                                                    MipoBadge {
                                                        text: (parentProposal && parentProposal.active_memory_id === modelData.id)
                                                            ? qsTr("建议保留事实")
                                                            : ((parentProposal && parentProposal.kind === "temporal_supersede") ? qsTr("历史旧版本") : qsTr("原始记忆"))
                                                        tone: (parentProposal && parentProposal.active_memory_id === modelData.id) ? "success" : "neutral"
                                                        compact: true
                                                    }
                                                    MipoBadge {
                                                        visible: Boolean(modelData.source_agent)
                                                        text: qsTr("来源：") + String(modelData.source_agent || "")
                                                        tone: "info"
                                                        compact: true
                                                    }
                                                    MipoBadge {
                                                        visible: Boolean(modelData.project)
                                                        text: String(modelData.project || "")
                                                        tone: "neutral"
                                                        compact: true
                                                    }
                                                    Label {
                                                        text: page.formatTime(modelData.updated_at || modelData.created_at)
                                                        color: themeManager.colors.faint
                                                        font.pixelSize: 11
                                                    }
                                                    Item { Layout.fillWidth: true }
                                                    MipoButton {
                                                        flat: true
                                                        implicitHeight: 26
                                                        text: qsTr("查看详情")
                                                        onClicked: page.recordSelected(modelData)
                                                    }
                                                }
                                                Label {
                                                    text: String(modelData.title || qsTr("未命名"))
                                                    color: themeManager.colors.text
                                                    font.pixelSize: 13
                                                    font.weight: Font.DemiBold
                                                    wrapMode: Text.WordWrap
                                                    Layout.fillWidth: true
                                                }
                                                Label {
                                                    visible: Boolean(modelData.summary || modelData.body)
                                                    text: String(modelData.summary || modelData.body || "")
                                                    color: themeManager.colors.muted
                                                    font.pixelSize: 12
                                                    wrapMode: Text.WordWrap
                                                    maximumLineCount: 3
                                                    elide: Text.ElideRight
                                                    Layout.fillWidth: true
                                                }
                                            }
                                        }
                                    }
                                }

                                Rectangle {
                                    visible: Boolean(modelData.proposed_record || modelData.proposed_skill)
                                    Layout.fillWidth: true
                                    implicitHeight: mergedCol.implicitHeight + 22
                                    radius: 11
                                    color: Qt.alpha(themeManager.colors.accent, themeManager.dark ? 0.10 : 0.06)
                                    border.color: themeManager.colors.accentBorder
                                    ColumnLayout {
                                        id: mergedCol
                                        anchors.fill: parent
                                        anchors.margins: 11
                                        spacing: 6
                                        RowLayout {
                                            Layout.fillWidth: true
                                            spacing: 6
                                            MipoBadge {
                                                text: modelData.proposed_skill ? qsTr("建议目标技能") : qsTr("建议合并目标记忆")
                                                tone: "accent"
                                                compact: true
                                            }
                                            MipoBadge {
                                                visible: Boolean(modelData.proposed_record && modelData.proposed_record.kind)
                                                text: String((modelData.proposed_record && modelData.proposed_record.kind) || "")
                                                tone: "neutral"
                                                compact: true
                                            }
                                        }
                                        Label {
                                            text: {
                                                if (modelData.proposed_record) return String(modelData.proposed_record.title || qsTr("合并后的记忆"));
                                                if (modelData.proposed_skill) return String(modelData.proposed_skill.name || qsTr("提炼后的技能"));
                                                return "";
                                            }
                                            color: themeManager.colors.text
                                            font.pixelSize: 14
                                            font.weight: Font.DemiBold
                                            wrapMode: Text.WordWrap
                                            Layout.fillWidth: true
                                        }
                                        Label {
                                            visible: Boolean((modelData.proposed_record && (modelData.proposed_record.summary || modelData.proposed_record.body)) || (modelData.proposed_skill && (modelData.proposed_skill.description || modelData.proposed_skill.body)))
                                            text: {
                                                if (modelData.proposed_record) return String(modelData.proposed_record.summary || modelData.proposed_record.body || "");
                                                if (modelData.proposed_skill) return String(modelData.proposed_skill.description || modelData.proposed_skill.body || "");
                                                return "";
                                            }
                                            color: themeManager.colors.textSecondary
                                            font.pixelSize: 12
                                            wrapMode: Text.WordWrap
                                            maximumLineCount: 4
                                            elide: Text.ElideRight
                                            Layout.fillWidth: true
                                        }
                                    }
                                }

                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: 8
                                    Label {
                                        visible: modelData.reversible === true
                                        text: qsTr("应用前自动保存修订快照，支持随时撤销恢复")
                                        color: themeManager.colors.faint
                                        font.pixelSize: 11
                                    }
                                    Item { Layout.fillWidth: true }
                                    MipoButton {
                                        variant: "primary"
                                        text: qsTr("确认应用")
                                        onClicked: page.hostRequested("memory.intel.proposal.apply", { proposalId: modelData.proposal_id, approved: true })
                                    }
                                    MipoButton {
                                        flat: true
                                        text: qsTr("拒绝提案")
                                        onClicked: page.hostRequested("memory.intel.proposal.dismiss", { proposalId: modelData.proposal_id })
                                    }
                                }
                            }
                        }
                    }

                    Label {
                        visible: page.snapshots().length > 0
                        text: qsTr("操作历史与修订快照（可安全撤销）")
                        color: themeManager.colors.text
                        font.pixelSize: 15
                        font.bold: true
                    }

                    Repeater {
                        model: page.snapshots()
                        delegate: MipoCard {
                            id: snapshotDelegate
                            required property var modelData
                            Layout.fillWidth: true
                            implicitHeight: snapCol.implicitHeight + 28
                            elevated: true
                            radius: 14
                            ColumnLayout {
                                id: snapCol
                                anchors.fill: parent
                                anchors.margins: 14
                                spacing: 8
                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: 8
                                    MipoBadge {
                                        text: page.snapshotOperationLabel(modelData.operation)
                                        tone: modelData.reverted_at ? "neutral" : "success"
                                        dot: true
                                    }
                                    MipoBadge {
                                        text: modelData.reverted_at ? qsTr("已撤销恢复") : qsTr("已应用生效")
                                        tone: modelData.reverted_at ? "warning" : "info"
                                        compact: true
                                    }
                                    Label {
                                        text: page.formatTime(modelData.created_at)
                                        color: themeManager.colors.faint
                                        font.pixelSize: 11
                                    }
                                    Item { Layout.fillWidth: true }
                                    MipoButton {
                                        visible: !modelData.reverted_at
                                        text: qsTr("撤销恢复")
                                        onClicked: page.hostRequested("memory.intel.snapshot.revert", { snapshotId: modelData.snapshot_id })
                                    }
                                    MipoButton {
                                        visible: !modelData.reverted_at && page.isConcurrentError(page.intelLastError())
                                        variant: "danger"
                                        text: qsTr("强制撤销")
                                        onClicked: page.pendingForceRevertSnapshotId = String(modelData.snapshot_id || "")
                                    }
                                }
                                Label {
                                    text: {
                                        var beforeCount = modelData.records_before ? modelData.records_before.length : 0;
                                        var createdCount = modelData.created_memory_ids ? modelData.created_memory_ids.length : 0;
                                        var info = qsTr("快照 ID：") + String(modelData.snapshot_id || "")
                                            + " · " + qsTr("保留原始记录 ") + beforeCount + qsTr(" 条")
                                            + " · " + qsTr("新建汇总 ") + createdCount + qsTr(" 条");
                                        if (modelData.reverted_at) {
                                            info += " · " + qsTr("已于 ") + page.formatTime(modelData.reverted_at) + qsTr(" 撤销");
                                        }
                                        return info;
                                    }
                                    color: themeManager.colors.muted
                                    font.pixelSize: 12
                                    wrapMode: Text.WordWrap
                                    Layout.fillWidth: true
                                }
                            }
                        }
                    }

                    Label {
                        visible: !page.showHistoryOnly && page.reviews.length > 0
                        text: qsTr("系统检测审查")
                        color: themeManager.colors.text
                        font.pixelSize: 15
                        font.bold: true
                    }

                    Repeater {
                        model: page.showHistoryOnly ? [] : page.reviews
                        delegate: MipoCard {
                            id: reviewDelegate
                            required property var modelData
                            Layout.fillWidth: true
                            implicitHeight: revCol.implicitHeight + 32
                            elevated: true
                            radius: 14
                            ColumnLayout {
                                id: revCol
                                anchors.fill: parent
                                anchors.margins: 16
                                spacing: 12
                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: 8
                                    MipoBadge { text: page.reviewLabel(modelData.kind); tone: page.reviewTone(modelData.kind); dot: true }
                                    MipoBadge {
                                        visible: modelData.score !== undefined
                                        text: page.reviewScoreText(modelData)
                                        tone: modelData.kind === "unhelpful" ? "warning" : "info"
                                        compact: true
                                    }
                                    Item { Layout.fillWidth: true }
                                }
                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: 12
                                    Rectangle {
                                        Layout.fillWidth: true
                                        implicitHeight: firstCol.implicitHeight + 24
                                        radius: 11
                                        color: themeManager.colors.surface
                                        border.color: themeManager.colors.border
                                        ColumnLayout {
                                            id: firstCol
                                            anchors.fill: parent
                                            anchors.margins: 12
                                            spacing: 6
                                            RowLayout {
                                                Layout.fillWidth: true
                                                MipoBadge { text: qsTr("原记录"); tone: "neutral"; compact: true }
                                                Item { Layout.fillWidth: true }
                                                MipoButton { flat: true; implicitHeight: 28; text: qsTr("打开"); enabled: modelData.first !== null && modelData.first !== undefined; onClicked: page.recordSelected(modelData.first) }
                                            }
                                            Label { text: modelData.first ? (modelData.first.title || qsTr("未命名")) : qsTr("无原记录"); color: themeManager.colors.text; font.pixelSize: 14; font.weight: Font.DemiBold; elide: Text.ElideRight; Layout.fillWidth: true }
                                            Label { text: modelData.first ? (modelData.first.summary || modelData.first.body || "") : ""; color: themeManager.colors.muted; font.pixelSize: 12; elide: Text.ElideRight; Layout.fillWidth: true }
                                        }
                                    }
                                    Rectangle {
                                        Layout.fillWidth: true
                                        implicitHeight: secondCol.implicitHeight + 24
                                        radius: 11
                                        color: themeManager.colors.surface
                                        border.color: themeManager.colors.accentBorder
                                        ColumnLayout {
                                            id: secondCol
                                            anchors.fill: parent
                                            anchors.margins: 12
                                            spacing: 6
                                            RowLayout {
                                                Layout.fillWidth: true
                                                MipoBadge { text: qsTr("候选记录"); tone: "accent"; compact: true }
                                                Item { Layout.fillWidth: true }
                                                MipoButton { flat: true; implicitHeight: 28; text: qsTr("打开"); enabled: modelData.second !== null && modelData.second !== undefined; onClicked: page.recordSelected(modelData.second) }
                                            }
                                            Label { text: modelData.second ? (modelData.second.title || qsTr("未命名")) : qsTr("无候选记录"); color: themeManager.colors.text; font.pixelSize: 14; font.weight: Font.DemiBold; elide: Text.ElideRight; Layout.fillWidth: true }
                                            Label { text: modelData.second ? (modelData.second.summary || modelData.second.body || "") : (modelData.detail || ""); color: themeManager.colors.muted; font.pixelSize: 12; elide: Text.ElideRight; Layout.fillWidth: true }
                                        }
                                    }
                                }
                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: 8
                                    Item { Layout.fillWidth: true }
                                    MipoButton { visible: modelData.second !== null && modelData.second !== undefined; variant: "primary"; text: qsTr("合并"); onClicked: page.resolveRequested(modelData.id, "merge") }
                                    MipoButton { visible: modelData.second !== null && modelData.second !== undefined; text: qsTr("替代"); onClicked: page.resolveRequested(modelData.id, "supersede") }
                                    MipoButton { flat: true; text: qsTr("忽略"); onClicked: page.resolveRequested(modelData.id, "ignore") }
                                }
                            }
                        }
                    }

                    Rectangle {
                        visible: !page.showHistoryOnly && page.offlineItems().length > 0
                        Layout.fillWidth: true
                        implicitHeight: offlineCol.implicitHeight + 28
                        radius: 12
                        color: themeManager.colors.warningSurface
                        border.color: themeManager.colors.warningBorder
                        ColumnLayout {
                            id: offlineCol
                            anchors.fill: parent
                            anchors.margins: 14
                            spacing: 7
                            Label { text: qsTr("离线拒绝记录"); color: themeManager.colors.warning; font.pixelSize: 14; font.bold: true }
                            Repeater {
                                model: page.offlineItems().slice(0, 5)
                                delegate: Label {
                                    text: (modelData.tool || "memory") + " · " + (modelData.code || "OFFLINE") + " · " + (modelData.message || qsTr("请求被拒绝"))
                                    color: themeManager.colors.textSecondary
                                    font.pixelSize: 12
                                    elide: Text.ElideRight
                                    Layout.fillWidth: true
                                }
                            }
                        }
                    }
                }
                }

                MemoryEngineLicenseTab {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    page: page
                }
            }
        }
    }

    Rectangle {
        visible: page.pendingForceRevertSnapshotId !== ""
        anchors.fill: parent
        z: 40
        color: themeManager.colors.overlay

        MouseArea { anchors.fill: parent }

        MipoCard {
            anchors.centerIn: parent
            width: Math.min(480, Math.max(300, parent.width - 48))
            implicitHeight: confirmForceCol.implicitHeight + 40
            elevated: true
            radius: 16
            ColumnLayout {
                id: confirmForceCol
                anchors.fill: parent
                anchors.margins: 20
                spacing: 12
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8
                    Icon { name: "warning"; size: 20; color: themeManager.colors.danger }
                    Label {
                        text: qsTr("确认强制撤销快照？")
                        color: themeManager.colors.text
                        font.pixelSize: 16
                        font.bold: true
                        Layout.fillWidth: true
                    }
                }
                Label {
                    text: qsTr("警告：以下快照应用后，部分目标记忆已被其他 Agent 并发修改。若继续强制撤销，将会覆盖并发写入的较新内容并恢复为应用前状态，是否确认继续？")
                    color: themeManager.colors.textSecondary
                    font.pixelSize: 13
                    wrapMode: Text.WordWrap
                    Layout.fillWidth: true
                }
                Label {
                    text: qsTr("快照 ID：") + page.pendingForceRevertSnapshotId
                    color: themeManager.colors.muted
                    font.pixelSize: 12
                    wrapMode: Text.WordWrap
                    Layout.fillWidth: true
                }
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8
                    Item { Layout.fillWidth: true }
                    MipoButton {
                        flat: true
                        text: qsTr("取消")
                        onClicked: page.pendingForceRevertSnapshotId = ""
                    }
                    MipoButton {
                        variant: "danger"
                        text: qsTr("确认覆盖并强制撤销")
                        onClicked: {
                            var sid = page.pendingForceRevertSnapshotId;
                            page.pendingForceRevertSnapshotId = "";
                            if (sid) {
                                page.hostRequested("memory.intel.snapshot.revert", {
                                    snapshotId: sid,
                                    force: true,
                                    confirmedForce: true
                                });
                            }
                        }
                    }
                }
            }
        }
    }
}
