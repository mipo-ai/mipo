import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

MipoCard {
    id: feedbackCard
    required property var page
    property bool hasCloudSync: true

    property string kindDraft: "problem"
    property string messageDraft: ""
    property string contactDraft: ""
    property bool includeDiagnostics: true
    property bool includeLogs: true
    property bool submitting: false
    property bool loadingMine: false
    property bool collectingLogs: false
    property bool pendingSendWithLogs: false
    property bool showLogPreview: false
    property string logPreviewText: ""
    property var logFiles: []
    property int logByteSize: 0
    property bool logTruncated: false
    property string statusText: ""
    property bool statusIsError: false
    property var replyDrafts: ({})
    property int replySubmittingId: 0

    implicitHeight: feedbackCol.implicitHeight + 40

    TextEdit {
        id: logClipHelper
        visible: false
    }

    function copyText(text) {
        if (!text || String(text).length === 0) return false;
        logClipHelper.text = String(text);
        logClipHelper.selectAll();
        logClipHelper.copy();
        logClipHelper.text = "";
        return true;
    }

    function handleHostFailure(method, message) {
        var m = String(method || "");
        if (m === "feedback.collect_logs") {
            collectingLogs = false;
            pendingSendWithLogs = false;
        } else if (m === "feedback.submit") {
            submitting = false;
        } else if (m === "feedback.mine") {
            loadingMine = false;
        } else if (m === "feedback.reply") {
            replySubmittingId = 0;
        }
        statusIsError = true;
        statusText = message && String(message).length > 0 ? String(message) : qsTr("操作失败，请稍后重试。");
    }

    function collectLogs(andSend) {
        collectingLogs = true;
        pendingSendWithLogs = andSend === true;
        statusIsError = false;
        statusText = andSend === true ? qsTr("正在收集并脱敏运行日志以发送…") : qsTr("正在收集并脱敏运行日志…");
        feedbackCard.page.hostRequested("feedback.collect_logs", {});
    }

    function sendManualLogsNow() {
        if (!hasCloudSync) return;
        kindDraft = "problem";
        includeDiagnostics = true;
        includeLogs = true;
        collectLogs(true);
    }

    function submitWithPreparedLogs(collectedLog) {
        var msg = messageDraft.trim();
        if (msg.length === 0) {
            msg = qsTr("[手动发送问题日志] 客户端运行诊断日志上报");
        }
        submitting = true;
        statusIsError = false;
        statusText = qsTr("正在发送问题日志…");
        feedbackCard.page.hostRequested("feedback.submit", {
            kind: "problem",
            message: msg,
            contact: contactDraft.trim(),
            include_diagnostics: true,
            include_logs: true,
            log_text: String(collectedLog || logPreviewText || ""),
            locale: localeManager ? String(localeManager.language || "zh-CN") : "zh-CN"
        });
    }

    function reportsList() {
        var res = feedbackCard.page && feedbackCard.page.hostResults && feedbackCard.page.hostResults["feedback.mine"];
        return (res && res.reports && typeof res.reports.length === "number") ? res.reports : [];
    }

    function statusLabel(st) {
        var s = String(st || "open");
        if (s === "in_progress") return qsTr("处理中");
        if (s === "resolved") return qsTr("已解决");
        if (s === "closed") return qsTr("已关闭");
        return qsTr("待处理");
    }

    function statusTone(st) {
        var s = String(st || "open");
        if (s === "in_progress") return "info";
        if (s === "resolved") return "success";
        if (s === "closed") return "neutral";
        return "warning";
    }

    function formatTime(ts) {
        var n = Number(ts || 0);
        if (!n) return "";
        var d = new Date(n > 1e12 ? n : n * 1000);
        var pad = function(v) { return v < 10 ? ("0" + v) : String(v); };
        return d.getFullYear() + "-" + pad(d.getMonth() + 1) + "-" + pad(d.getDate())
            + " " + pad(d.getHours()) + ":" + pad(d.getMinutes());
    }

    function refreshReports() {
        if (!hasCloudSync) return;
        loadingMine = true;
        feedbackCard.page.hostRequested("feedback.mine", {});
    }

    function submitFeedback() {
        if (!hasCloudSync) return;
        var msg = messageDraft.trim();
        if (msg.length === 0) {
            statusIsError = true;
            statusText = qsTr("请填写具体的问题描述或功能建议。");
            return;
        }
        submitting = true;
        statusIsError = false;
        statusText = qsTr("正在提交反馈…");
        feedbackCard.page.hostRequested("feedback.submit", {
            kind: kindDraft,
            message: msg,
            contact: contactDraft.trim(),
            include_diagnostics: includeDiagnostics,
            include_logs: includeDiagnostics && includeLogs,
            log_text: (includeDiagnostics && includeLogs && logPreviewText.length > 0) ? logPreviewText : "",
            locale: localeManager ? String(localeManager.language || "zh-CN") : "zh-CN"
        });
    }

    function sendReply(reportId, text) {
        var msg = String(text || "").trim();
        if (!reportId || msg.length === 0) return;
        replySubmittingId = reportId;
        statusIsError = false;
        statusText = qsTr("正在发送补充回复…");
        feedbackCard.page.hostRequested("feedback.reply", {
            id: reportId,
            message: msg
        });
    }

    function setReplyDraft(reportId, text) {
        var next = Object.assign({}, replyDrafts);
        next[String(reportId)] = String(text || "");
        replyDrafts = next;
    }

    function getReplyDraft(reportId) {
        return String(replyDrafts[String(reportId)] || "");
    }

    Connections {
        target: feedbackCard.page
        function onHostResultsChanged() {
            var results = feedbackCard.page ? feedbackCard.page.hostResults : null;
            if (!results) return;
            if (results["feedback.collect_logs"]) {
                var lr = results["feedback.collect_logs"];
                if (feedbackCard.collectingLogs) {
                    feedbackCard.collectingLogs = false;
                    if (lr.ok === true) {
                        feedbackCard.logPreviewText = String(lr.log || "");
                        feedbackCard.logFiles = lr.files || [];
                        feedbackCard.logByteSize = Number(lr.byteSize || 0);
                        feedbackCard.logTruncated = Boolean(lr.truncated);
                        if (feedbackCard.pendingSendWithLogs) {
                            feedbackCard.pendingSendWithLogs = false;
                            feedbackCard.submitWithPreparedLogs(feedbackCard.logPreviewText);
                        } else {
                            feedbackCard.showLogPreview = true;
                            feedbackCard.statusIsError = false;
                            feedbackCard.statusText = qsTr("已收集脱敏日志（")
                                + feedbackCard.logFiles.length + qsTr(" 个文件，")
                                + Math.max(1, Math.round(feedbackCard.logByteSize / 1024)) + " KB"
                                + qsTr("），可预览确认或直接发送。");
                        }
                    } else {
                        feedbackCard.pendingSendWithLogs = false;
                    }
                }
            }
            if (results["feedback.mine"]) {
                feedbackCard.loadingMine = false;
            }
            if (feedbackCard.submitting && results["feedback.submit"] && results["feedback.submit"].ok === true) {
                feedbackCard.submitting = false;
                feedbackCard.messageDraft = "";
                feedbackCard.statusIsError = false;
                var newId = Number(results["feedback.submit"].id || 0);
                feedbackCard.statusText = newId > 0
                    ? (qsTr("反馈已提交（编号 #") + newId + qsTr("），感谢你的支持！"))
                    : qsTr("反馈已提交，感谢你的支持！");
                feedbackCard.refreshReports();
            }
            if (feedbackCard.replySubmittingId > 0 && results["feedback.reply"] && results["feedback.reply"].ok === true) {
                var rid = feedbackCard.replySubmittingId;
                feedbackCard.replySubmittingId = 0;
                feedbackCard.setReplyDraft(rid, "");
                feedbackCard.statusIsError = false;
                feedbackCard.statusText = qsTr("补充回复已发送。");
                feedbackCard.refreshReports();
            }
        }
    }

    Component.onCompleted: refreshReports()
    onVisibleChanged: if (visible) refreshReports()

    ColumnLayout {
        id: feedbackCol
        anchors.fill: parent
        anchors.margins: 20
        spacing: 12

        RowLayout {
            Layout.fillWidth: true
            spacing: 12
            Rectangle {
                Layout.preferredWidth: 34; Layout.preferredHeight: 34; radius: 10
                color: themeManager.colors.accentSurface
                border.color: themeManager.colors.accentBorder
                Icon { anchors.centerIn: parent; name: "warning"; size: 17; color: themeManager.colors.accent }
            }
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2
                RowLayout {
                    spacing: 8
                    Label { text: qsTr("问题反馈与建议"); color: themeManager.colors.text; font.pixelSize: 15; font.bold: true }
                    MipoBadge {
                        visible: feedbackCard.reportsList().length > 0
                        text: feedbackCard.reportsList().length + qsTr(" 条记录")
                        tone: "accent"
                        compact: true
                    }
                }
                Label {
                    text: qsTr("遇到软件异常、闪退或有功能建议时可在此直接提交，处理进度与管理员回复会实时同步到下方。")
                    color: themeManager.colors.muted
                    font.pixelSize: 12
                    wrapMode: Text.WordWrap
                    Layout.fillWidth: true
                }
            }
            MipoButton {
                visible: feedbackCard.hasCloudSync
                implicitHeight: 30
                text: feedbackCard.loadingMine ? qsTr("刷新中…") : qsTr("刷新记录")
                enabled: !feedbackCard.loadingMine
                onClicked: feedbackCard.refreshReports()
            }
        }

        Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

        // Kind selector
        RowLayout {
            Layout.fillWidth: true
            spacing: 8
            Label { text: qsTr("反馈类型"); color: themeManager.colors.textSecondary; font.pixelSize: 13 }
            MipoButton {
                implicitHeight: 30
                highlighted: feedbackCard.kindDraft === "problem"
                variant: feedbackCard.kindDraft === "problem" ? "primary" : ""
                text: qsTr("问题报告")
                onClicked: feedbackCard.kindDraft = "problem"
            }
            MipoButton {
                implicitHeight: 30
                highlighted: feedbackCard.kindDraft === "suggestion"
                variant: feedbackCard.kindDraft === "suggestion" ? "primary" : ""
                text: qsTr("功能建议")
                onClicked: feedbackCard.kindDraft = "suggestion"
            }
            Item { Layout.fillWidth: true }
        }

        // Message editor
        ScrollView {
            Layout.fillWidth: true
            Layout.preferredHeight: 112
            clip: true
            TextArea {
                id: feedbackMessageInput
                text: feedbackCard.messageDraft
                onTextChanged: if (text !== feedbackCard.messageDraft) feedbackCard.messageDraft = text
                wrapMode: TextEdit.Wrap
                selectByMouse: true
                placeholderText: feedbackCard.kindDraft === "problem"
                    ? qsTr("请描述你遇到的问题、复现步骤以及期望行为…")
                    : qsTr("请描述你希望新增或优化的功能场景…")
                color: themeManager.colors.text
                placeholderTextColor: themeManager.colors.faint
                font.pixelSize: 13
                padding: 10
                background: Rectangle {
                    radius: 10
                    color: themeManager.colors.surfaceRaised
                    border.color: feedbackMessageInput.activeFocus ? themeManager.colors.accent : themeManager.colors.border
                }
            }
        }

        // Contact + diagnostics + submit row
        RowLayout {
            visible: feedbackCard.hasCloudSync
            Layout.fillWidth: true
            spacing: 10
            MipoTextField {
                Layout.fillWidth: true
                text: feedbackCard.contactDraft
                onTextEdited: feedbackCard.contactDraft = text
                maximumLength: 200
                placeholderText: qsTr("选填：联系方式（邮箱 / 微信等，便于进一步沟通）")
            }
            MipoButton {
                variant: "primary"
                implicitHeight: 36
                enabled: !feedbackCard.submitting && !feedbackCard.collectingLogs && feedbackCard.messageDraft.trim().length > 0
                text: feedbackCard.submitting ? qsTr("提交中…") : qsTr("提交反馈")
                onClicked: feedbackCard.submitFeedback()
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 6
            MipoCheckBox {
                visible: feedbackCard.hasCloudSync
                text: qsTr("附带基础版本与系统环境信息（仅包含软件版本号与系统类型，不含个人隐私）")
                checked: feedbackCard.includeDiagnostics
                onToggled: feedbackCard.includeDiagnostics = checked
            }
            MipoCheckBox {
                visible: feedbackCard.hasCloudSync
                enabled: feedbackCard.includeDiagnostics
                text: qsTr("同时附带脱敏后的本地运行日志（自动移除 Token、密码、本地路径等敏感信息）")
                checked: feedbackCard.includeLogs
                onToggled: feedbackCard.includeLogs = checked
            }
        }

        // Manual Problem Log Sending & Preview Bar
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: logToolsCol.implicitHeight + 20
            radius: 11
            color: themeManager.colors.surfaceRaised
            border.color: themeManager.colors.border

            ColumnLayout {
                id: logToolsCol
                anchors.fill: parent
                anchors.margins: 10
                spacing: 8

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8
                    Icon { name: "reader"; size: 15; color: themeManager.colors.accent }
                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 1
                        Label {
                            text: qsTr("手动发送问题日志")
                            color: themeManager.colors.text
                            font.pixelSize: 13
                            font.weight: Font.Medium
                        }
                        Label {
                            text: feedbackCard.hasCloudSync
                                ? qsTr("遇到卡顿、加载异常或子应用故障时，可一键收集并手动发送脱敏后的诊断日志。")
                                : qsTr("当前为开源离线模式：可随时收集、预览并复制脱敏后的运行日志用于本地排查。")
                            color: themeManager.colors.muted
                            font.pixelSize: 11
                            wrapMode: Text.WordWrap
                            Layout.fillWidth: true
                        }
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8
                    MipoButton {
                        implicitHeight: 32
                        iconName: "search"
                        enabled: !feedbackCard.collectingLogs && !feedbackCard.submitting
                        text: (feedbackCard.collectingLogs && !feedbackCard.pendingSendWithLogs)
                            ? qsTr("收集中…")
                            : qsTr("收集并预览日志")
                        onClicked: feedbackCard.collectLogs(false)
                    }
                    MipoButton {
                        visible: feedbackCard.logPreviewText.length > 0
                        implicitHeight: 32
                        text: feedbackCard.showLogPreview ? qsTr("收起日志预览") : qsTr("展开日志预览")
                        onClicked: feedbackCard.showLogPreview = !feedbackCard.showLogPreview
                    }
                    MipoButton {
                        visible: feedbackCard.logPreviewText.length > 0
                        implicitHeight: 32
                        text: qsTr("复制脱敏日志")
                        onClicked: {
                            if (feedbackCard.copyText(feedbackCard.logPreviewText)) {
                                feedbackCard.statusIsError = false;
                                feedbackCard.statusText = qsTr("已复制脱敏问题日志到剪贴板。");
                            }
                        }
                    }
                    Item { Layout.fillWidth: true }
                    MipoButton {
                        visible: feedbackCard.hasCloudSync
                        variant: "secondary"
                        implicitHeight: 32
                        iconName: "forward"
                        enabled: !feedbackCard.collectingLogs && !feedbackCard.submitting
                        text: (feedbackCard.submitting || (feedbackCard.collectingLogs && feedbackCard.pendingSendWithLogs))
                            ? qsTr("发送问题日志中…")
                            : qsTr("发送问题日志")
                        onClicked: feedbackCard.sendManualLogsNow()
                    }
                }

                ColumnLayout {
                    visible: feedbackCard.showLogPreview && feedbackCard.logPreviewText.length > 0
                    Layout.fillWidth: true
                    spacing: 6
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 6
                        MipoBadge {
                            text: (feedbackCard.logFiles ? feedbackCard.logFiles.length : 0) + qsTr(" 个日志文件")
                            tone: "info"
                            compact: true
                        }
                        MipoBadge {
                            text: Math.max(1, Math.round(feedbackCard.logByteSize / 1024)) + " KB"
                            tone: "neutral"
                            compact: true
                        }
                        MipoBadge {
                            visible: feedbackCard.logTruncated
                            text: qsTr("已自动截取尾部最新日志")
                            tone: "warning"
                            compact: true
                        }
                        Item { Layout.fillWidth: true }
                    }
                    MipoTextArea {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 150
                        readOnly: true
                        text: feedbackCard.logPreviewText
                        font.family: "Menlo"
                        font.pixelSize: 11
                        color: themeManager.colors.textSecondary
                    }
                }
            }
        }

        Label {
            visible: feedbackCard.statusText.length > 0
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: feedbackCard.statusText
            color: feedbackCard.statusIsError ? themeManager.colors.dangerText : themeManager.colors.success
            font.pixelSize: 12
        }

        // History list
        ColumnLayout {
            visible: feedbackCard.reportsList().length > 0
            Layout.fillWidth: true
            spacing: 8

            Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

            Label {
                text: qsTr("我的反馈记录")
                color: themeManager.colors.text
                font.pixelSize: 14
                font.bold: true
            }

            Repeater {
                model: feedbackCard.reportsList()
                delegate: Rectangle {
                    id: reportBox
                    required property var modelData
                    readonly property int reportId: Number(modelData.id || 0)
                    readonly property var replies: (modelData.replies && typeof modelData.replies.length === "number") ? modelData.replies : []
                    Layout.fillWidth: true
                    implicitHeight: reportCol.implicitHeight + 24
                    radius: 11
                    color: themeManager.colors.surfaceRaised
                    border.color: themeManager.colors.border

                    ColumnLayout {
                        id: reportCol
                        anchors.fill: parent
                        anchors.margins: 12
                        spacing: 8

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 6
                            MipoBadge {
                                text: reportBox.modelData.kind === "suggestion" ? qsTr("建议") : qsTr("问题")
                                tone: reportBox.modelData.kind === "suggestion" ? "info" : "danger"
                                compact: true
                            }
                            Label {
                                text: "#" + reportBox.reportId
                                color: themeManager.colors.muted
                                font.pixelSize: 12
                                font.bold: true
                            }
                            MipoBadge {
                                text: feedbackCard.statusLabel(reportBox.modelData.status)
                                tone: feedbackCard.statusTone(reportBox.modelData.status)
                                compact: true
                            }
                            Item { Layout.fillWidth: true }
                            Label {
                                text: feedbackCard.formatTime(reportBox.modelData.created_at || reportBox.modelData.createdAt)
                                color: themeManager.colors.faint
                                font.pixelSize: 11
                            }
                        }

                        Label {
                            Layout.fillWidth: true
                            wrapMode: Text.WordWrap
                            color: themeManager.colors.text
                            font.pixelSize: 13
                            text: String(reportBox.modelData.message || "")
                        }

                        // Conversation replies
                        ColumnLayout {
                            visible: reportBox.replies.length > 0
                            Layout.fillWidth: true
                            spacing: 6

                            Repeater {
                                model: reportBox.replies
                                delegate: Rectangle {
                                    id: replyItem
                                    required property var modelData
                                    readonly property bool isAdmin: String(modelData.author || "") === "admin"
                                    Layout.fillWidth: true
                                    implicitHeight: replyInner.implicitHeight + 14
                                    radius: 8
                                    color: isAdmin ? themeManager.colors.accentSurface : themeManager.colors.surface
                                    border.color: isAdmin ? themeManager.colors.accentBorder : themeManager.colors.borderSubtle

                                    ColumnLayout {
                                        id: replyInner
                                        anchors.fill: parent
                                        anchors.margins: 8
                                        spacing: 3
                                        RowLayout {
                                            Layout.fillWidth: true
                                            Label {
                                                text: replyItem.isAdmin ? qsTr("官方回复") : qsTr("我的补充")
                                                color: replyItem.isAdmin ? themeManager.colors.accentText : themeManager.colors.textSecondary
                                                font.pixelSize: 11
                                                font.bold: true
                                            }
                                            Item { Layout.fillWidth: true }
                                            Label {
                                                text: feedbackCard.formatTime(replyItem.modelData.created_at || replyItem.modelData.createdAt)
                                                color: themeManager.colors.faint
                                                font.pixelSize: 10
                                            }
                                        }
                                        Label {
                                            Layout.fillWidth: true
                                            wrapMode: Text.WordWrap
                                            color: themeManager.colors.text
                                            font.pixelSize: 12
                                            text: String(replyItem.modelData.message || "")
                                        }
                                    }
                                }
                            }
                        }

                        // Follow-up reply bar
                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 8
                            MipoTextField {
                                id: replyField
                                Layout.fillWidth: true
                                implicitHeight: 32
                                text: feedbackCard.getReplyDraft(reportBox.reportId)
                                onTextEdited: feedbackCard.setReplyDraft(reportBox.reportId, text)
                                placeholderText: qsTr("补充说明或继续跟进此问题…")
                                onAccepted: feedbackCard.sendReply(reportBox.reportId, text)
                            }
                            MipoButton {
                                implicitHeight: 32
                                enabled: feedbackCard.replySubmittingId !== reportBox.reportId && replyField.text.trim().length > 0
                                text: feedbackCard.replySubmittingId === reportBox.reportId ? qsTr("发送中…") : qsTr("补充回复")
                                onClicked: feedbackCard.sendReply(reportBox.reportId, replyField.text)
                            }
                        }
                    }
                }
            }
        }
    }
}
