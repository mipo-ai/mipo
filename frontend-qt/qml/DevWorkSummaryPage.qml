import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Dialogs
import QtQuick.Layouts 6.8

Item {
    id: page

    property var hostResults: ({})
    property string lastHostMethod: ""
    property bool busy: false

    property var repos: []
    property var summaryData: ({})
    property string selectedRange: "today"
    property string customDateKey: ""
    property string selectedRepoPath: ""
    property bool authorOnly: false
    property string activeTemplate: "daily_weekly"
    property bool loading: false

    signal hostRequested(string method, var params)
    signal toolRequested(string tool, var payload)
    signal notifyRequested(string message)
    signal openBranchesRequested(string repoPath)

    TextEdit {
        id: summaryClipHelper
        visible: false
    }

    function copyText(text, okMsg) {
        if (!text || String(text).length === 0) return;
        summaryClipHelper.text = String(text);
        summaryClipHelper.selectAll();
        summaryClipHelper.copy();
        summaryClipHelper.text = "";
        if (okMsg) page.notifyRequested(okMsg);
    }

    function localPathFromUrl(urlValue) {
        var raw = String(urlValue || "").trim();
        if (raw.indexOf("file:///") === 0) {
            var rest = decodeURIComponent(raw.substring(7));
            if (rest.length >= 3 && rest.charAt(0) === "/" && rest.charAt(2) === ":") {
                return rest.substring(1);
            }
            return rest;
        }
        if (raw.indexOf("file://") === 0) {
            var uncRest = decodeURIComponent(raw.substring(7));
            return Qt.platform.os === "windows"
                ? ("\\\\" + uncRest.replace(/\//g, "\\"))
                : ("//" + uncRest);
        }
        return raw;
    }

    function openForDate(dateKeyStr) {
        page.customDateKey = String(dateKeyStr || "");
        page.selectedRange = page.customDateKey.length > 0 ? "custom" : "today";
        page.refreshSummary();
    }

    function openForRepo(repoPathStr) {
        page.selectedRepoPath = String(repoPathStr || "");
        page.refreshSummary();
    }

    function refreshSummary() {
        page.loading = true;
        page.hostRequested("dev.repos.list", {});
        var params = {
            range: page.selectedRange === "custom" ? "today" : page.selectedRange,
            authorOnly: page.authorOnly,
            tzOffsetMinutes: -new Date().getTimezoneOffset()
        };
        if (page.selectedRepoPath.length > 0) params.repoPath = page.selectedRepoPath;
        if (page.selectedRange === "custom" && page.customDateKey.length >= 10) {
            var parts = page.customDateKey.split("-");
            if (parts.length === 3) {
                var dStart = new Date(Number(parts[0]), Number(parts[1]) - 1, Number(parts[2]), 0, 0, 0, 0);
                var dEnd = new Date(Number(parts[0]), Number(parts[1]) - 1, Number(parts[2]), 23, 59, 59, 999);
                params.fromMs = dStart.getTime();
                params.toMs = dEnd.getTime();
            }
        }
        page.hostRequested("dev.summary.generate", params);
    }

    function syncEditorWithTemplate() {
        var tpls = (page.summaryData && page.summaryData.templates) ? page.summaryData.templates : ({});
        var txt = String(tpls[page.activeTemplate] || "");
        if (markdownEditor.text !== txt) markdownEditor.text = txt;
    }

    function rangeDisplayLabel() {
        if (page.selectedRange === "custom" && page.customDateKey.length > 0) return page.customDateKey;
        if (page.selectedRange === "yesterday") return qsTr("昨天");
        if (page.selectedRange === "week") return qsTr("近 7 天");
        if (page.selectedRange === "30d") return qsTr("近 30 天");
        return qsTr("今天");
    }

    function handleHostFailure(method, message) {
        if (String(method || "").indexOf("dev.") !== 0) return;
        page.loading = false;
        if (message && String(message).length > 0) page.notifyRequested(String(message));
    }

    onVisibleChanged: {
        if (visible) page.refreshSummary();
    }

    onActiveTemplateChanged: page.syncEditorWithTemplate()

    onHostResultsChanged: {
        var rList = page.hostResults["dev.repos.list"];
        if (rList && rList.repos) page.repos = rList.repos;

        var rSum = page.hostResults["dev.summary.generate"];
        if (rSum && rSum.ok) {
            page.summaryData = rSum;
            page.loading = false;
            page.syncEditorWithTemplate();
        }
        var rExp = page.hostResults["dev.summary.export"];
        if (page.lastHostMethod === "dev.summary.export" && rExp && rExp.ok && rExp.path) {
            page.notifyRequested(qsTr("已导出汇总文档：") + String(rExp.path));
        }
    }

    FileDialog {
        id: exportMdDialog
        title: qsTr("导出开发汇总 Markdown 文件")
        fileMode: FileDialog.SaveFile
        defaultSuffix: "md"
        nameFilters: ["Markdown (*.md)"]
        onAccepted: {
            var p = page.localPathFromUrl(selectedFile);
            if (p) {
                page.hostRequested("dev.summary.export", {
                    path: p,
                    content: markdownEditor.text
                });
            }
        }
    }

    Rectangle { anchors.fill: parent; color: themeManager.colors.canvas }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: Math.min(24, Math.max(12, Math.min(parent.width, parent.height) / 24))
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
                    Label { text: qsTr("开发工作汇总"); color: themeManager.colors.text; font.pixelSize: 24; font.bold: true }
                    MipoBadge {
                        text: page.loading ? qsTr("正在汇总…") : (page.rangeDisplayLabel() + " · "
                            + Number(((page.summaryData && page.summaryData.totals) || ({})).commits || 0) + qsTr(" 次提交"))
                        tone: "accent"
                    }
                }
                Label {
                    text: qsTr("跨全部分支（含未合并分支）自动汇总写了什么，融合本地 MIPO 任务与记忆，一键生成日报、提测合并清单与变更日志")
                    color: themeManager.colors.muted
                    font.pixelSize: 12
                    elide: Text.ElideRight
                    Layout.fillWidth: true
                }
            }
            MipoButton {
                iconName: "target"
                text: qsTr("前往分支雷达")
                onClicked: page.openBranchesRequested(page.selectedRepoPath)
            }
            MipoButton {
                iconName: "sync"
                variant: "primary"
                text: qsTr("重新汇总")
                onClicked: page.refreshSummary()
            }
        }

        // Controls + KPI Bar
        MipoCard {
            Layout.fillWidth: true
            implicitHeight: controlsCol.implicitHeight + 24

            ColumnLayout {
                id: controlsCol
                anchors.fill: parent
                anchors.margins: 12
                spacing: 10

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8

                    Repeater {
                        model: [
                            {key: "today", label: qsTr("今天")},
                            {key: "yesterday", label: qsTr("昨天")},
                            {key: "week", label: qsTr("近 7 天")},
                            {key: "30d", label: qsTr("近 30 天")}
                        ]
                        delegate: MipoButton {
                            required property var modelData
                            implicitHeight: 30
                            variant: page.selectedRange === modelData.key ? "primary" : "secondary"
                            text: modelData.label
                            onClicked: {
                                page.customDateKey = "";
                                page.selectedRange = modelData.key;
                                page.refreshSummary();
                            }
                        }
                    }

                    MipoBadge {
                        visible: page.selectedRange === "custom" && page.customDateKey.length > 0
                        tone: "purple"
                        text: qsTr("指定日期：") + page.customDateKey
                    }

                    Item { Layout.fillWidth: true }

                    MipoCheckBox {
                        checked: page.authorOnly
                        text: qsTr("仅看我写的")
                        onToggled: {
                            page.authorOnly = checked;
                            page.refreshSummary();
                        }
                    }
                }

                // Multi-line Wrapping Repo Filter Row
                RowLayout {
                    visible: page.repos.length > 0
                    Layout.fillWidth: true
                    spacing: 8

                    Label { text: qsTr("已纳管仓库："); color: themeManager.colors.muted; font.pixelSize: 12 }

                    Flow {
                        id: sumRepoFlow
                        Layout.fillWidth: true
                        spacing: 6

                        MipoButton {
                            implicitHeight: 28
                            leftPadding: 10
                            rightPadding: 10
                            text: qsTr("全部仓库")
                            variant: page.selectedRepoPath === "" ? "primary" : "secondary"
                            onClicked: { page.selectedRepoPath = ""; page.refreshSummary(); }
                        }
                        Repeater {
                            model: page.repos
                            delegate: MipoButton {
                                id: sumRepoBtn
                                required property var modelData
                                readonly property bool isSelected: page.selectedRepoPath === String(modelData.path || "")
                                implicitHeight: 28
                                leftPadding: 10
                                rightPadding: 10
                                variant: isSelected ? "primary" : "secondary"
                                Accessible.name: String(modelData.name || "")
                                onClicked: { page.selectedRepoPath = String(modelData.path || ""); page.refreshSummary(); }
                                contentItem: RowLayout {
                                    spacing: 5
                                    Label {
                                        text: String(modelData.name || "")
                                        color: sumRepoBtn.isSelected ? "#FFFFFF" : themeManager.colors.text
                                        font.pixelSize: 12
                                        elide: Text.ElideRight
                                        Layout.maximumWidth: 170
                                    }
                                    Rectangle {
                                        visible: Boolean(modelData.isWsl || modelData.wslDistro)
                                        implicitWidth: sumWslLbl.implicitWidth + 8
                                        implicitHeight: 16
                                        radius: 4
                                        color: sumRepoBtn.isSelected
                                            ? Qt.rgba(1, 1, 1, 0.22)
                                            : themeManager.colors.accentSurface
                                        border.color: sumRepoBtn.isSelected
                                            ? Qt.rgba(1, 1, 1, 0.35)
                                            : themeManager.colors.accentBorder
                                        border.width: 1
                                        Label {
                                            id: sumWslLbl
                                            anchors.centerIn: parent
                                            text: "WSL"
                                            font.pixelSize: 9
                                            font.bold: true
                                            color: sumRepoBtn.isSelected ? "#FFFFFF" : themeManager.colors.accentText
                                        }
                                    }
                                }
                                ToolTip.visible: hovered
                                ToolTip.text: (modelData.wslDistro ? ("WSL · " + String(modelData.wslDistro) + "\n") : "")
                                    + String(modelData.linuxPath || modelData.path || "")
                                ToolTip.delay: 300
                            }
                        }
                    }
                }

                // Metric Summary Chips
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 10
                    readonly property var totals: (page.summaryData && page.summaryData.totals) ? page.summaryData.totals : ({})

                    MipoBadge { tone: "accent"; text: qsTr("提交 ") + Number(parent.totals.commits || 0) }
                    MipoBadge { tone: "neutral"; text: qsTr("改动文件 ") + Number(parent.totals.filesChanged || 0) }
                    MipoBadge { tone: "success"; text: "+" + Number(parent.totals.additions || 0) + " / -" + Number(parent.totals.deletions || 0) }
                    MipoBadge {
                        tone: Number(parent.totals.unmergedBranches || 0) > 0 ? "warning" : "success"
                        text: qsTr("未合并需求分支 ") + Number(parent.totals.unmergedBranches || 0)
                    }
                    MipoBadge { tone: "purple"; text: qsTr("关联任务 ") + Number(parent.totals.tasks || 0) + qsTr(" · 记忆 ") + Number(parent.totals.memories || 0) }
                    Item { Layout.fillWidth: true }
                }
            }
        }

        // Main Split Workspace: Left Structured Timeline, Right Deliverables Workbench
        RowLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 14

            // Left: Structured Change Timeline
            MipoCard {
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.preferredWidth: 52

                ColumnLayout {
                    anchors.fill: parent
                    anchors.margins: 14
                    spacing: 10

                    Label { text: qsTr("需求与分支代码变更明细"); color: themeManager.colors.text; font.pixelSize: 14; font.bold: true }

                    ScrollView {
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        clip: true
                        contentWidth: availableWidth

                        ColumnLayout {
                            width: parent.width
                            spacing: 12

                            // Empty hint if no repos
                            Rectangle {
                                visible: page.repos.length === 0
                                Layout.fillWidth: true
                                implicitHeight: 110
                                radius: 10
                                color: themeManager.colors.surfaceRaised
                                border.color: themeManager.colors.border
                                ColumnLayout {
                                    anchors.centerIn: parent
                                    spacing: 8
                                    Label { Layout.alignment: Qt.AlignHCenter; text: qsTr("尚未纳管本地 Git 仓库，请先在「分支雷达」添加项目仓库"); color: themeManager.colors.muted; font.pixelSize: 12 }
                                    MipoButton {
                                        Layout.alignment: Qt.AlignHCenter
                                        variant: "primary"
                                        text: qsTr("去添加仓库")
                                        onClicked: page.openBranchesRequested("")
                                    }
                                }
                            }

                            // Per-Repo Branch Groups
                            Repeater {
                                model: (page.summaryData && page.summaryData.repos) ? page.summaryData.repos : []
                                delegate: ColumnLayout {
                                    required property var modelData
                                    Layout.fillWidth: true
                                    spacing: 8
                                    visible: (modelData.branches || []).length > 0

                                    RowLayout {
                                        Layout.fillWidth: true
                                        spacing: 8
                                        Label { text: String(modelData.name || ""); color: themeManager.colors.text; font.pixelSize: 13; font.bold: true }
                                        MipoBadge { text: Number(modelData.commitCount || 0) + qsTr(" 次提交"); tone: "neutral" }
                                        MipoBadge { text: "+" + Number(modelData.additions || 0) + " / -" + Number(modelData.deletions || 0); tone: "success" }
                                        Item { Layout.fillWidth: true }
                                    }

                                    Repeater {
                                        model: modelData.branches || []
                                        delegate: Rectangle {
                                            required property var modelData
                                            Layout.fillWidth: true
                                            implicitHeight: bgCol.implicitHeight + 20
                                            radius: 10
                                            color: themeManager.colors.surfaceRaised
                                            border.color: (modelData.unmergedTargets && modelData.unmergedTargets.length > 0)
                                                ? themeManager.colors.warningBorder
                                                : themeManager.colors.border

                                            ColumnLayout {
                                                id: bgCol
                                                anchors.left: parent.left
                                                anchors.right: parent.right
                                                anchors.top: parent.top
                                                anchors.margins: 10
                                                spacing: 6

                                                RowLayout {
                                                    Layout.fillWidth: true
                                                    spacing: 8
                                                    Label {
                                                        Layout.fillWidth: true
                                                        text: String(modelData.requirementTitle || modelData.branch || "")
                                                        color: themeManager.colors.text
                                                        font.pixelSize: 13
                                                        font.bold: true
                                                        elide: Text.ElideRight
                                                    }
                                                    MipoBadge {
                                                        tone: (modelData.unmergedTargets && modelData.unmergedTargets.length > 0) ? "warning" : "success"
                                                        text: (modelData.unmergedTargets && modelData.unmergedTargets.length > 0)
                                                            ? (qsTr("待合入 ") + modelData.unmergedTargets.join(", "))
                                                            : qsTr("已合入")
                                                    }
                                                }

                                                RowLayout {
                                                    spacing: 8
                                                    Label { text: String(modelData.branch || ""); color: themeManager.colors.accentText; font.pixelSize: 11; font.family: "monospace" }
                                                    Label {
                                                        text: Number(modelData.fileCount || 0) + qsTr(" 文件 · +")
                                                            + Number(modelData.additions || 0) + " / -" + Number(modelData.deletions || 0)
                                                        color: themeManager.colors.muted
                                                        font.pixelSize: 11
                                                    }
                                                }

                                                Repeater {
                                                    model: (modelData.commits || []).slice(0, 8)
                                                    delegate: RowLayout {
                                                        required property var modelData
                                                        Layout.fillWidth: true
                                                        spacing: 6
                                                        Label { text: String(modelData.shortHash || ""); color: themeManager.colors.faint; font.pixelSize: 10; font.family: "monospace" }
                                                        Label { Layout.fillWidth: true; text: String(modelData.subject || ""); color: themeManager.colors.textSecondary; font.pixelSize: 11; elide: Text.ElideRight }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }

                            // Linked MIPO Tasks in period
                            ColumnLayout {
                                visible: ((page.summaryData && page.summaryData.tasks) ? page.summaryData.tasks : []).length > 0
                                Layout.fillWidth: true
                                spacing: 6
                                Label { text: qsTr("同期 MIPO 自动化任务记录"); color: themeManager.colors.text; font.pixelSize: 13; font.bold: true }
                                Repeater {
                                    model: ((page.summaryData && page.summaryData.tasks) ? page.summaryData.tasks : []).slice(0, 10)
                                    delegate: Rectangle {
                                        required property var modelData
                                        Layout.fillWidth: true
                                        implicitHeight: taskSumRow.implicitHeight + 14
                                        radius: 8
                                        color: themeManager.colors.surfaceRaised
                                        border.color: themeManager.colors.border
                                        RowLayout {
                                            id: taskSumRow
                                            anchors.fill: parent
                                            anchors.margins: 7
                                            spacing: 8
                                            MipoBadge { text: String(modelData.state || ""); tone: modelData.state === "sedimented" ? "success" : "accent" }
                                            Label { Layout.fillWidth: true; text: String(modelData.goal || ""); color: themeManager.colors.text; font.pixelSize: 12; elide: Text.ElideRight }
                                            MipoBadge { visible: String(modelData.branch || "").length > 0; text: String(modelData.branch || ""); tone: "neutral" }
                                        }
                                    }
                                }
                            }

                            Label {
                                visible: page.repos.length > 0
                                    && Number(((page.summaryData && page.summaryData.totals) || ({})).commits || 0) === 0
                                    && ((page.summaryData && page.summaryData.tasks) ? page.summaryData.tasks : []).length === 0
                                    && !page.loading
                                Layout.fillWidth: true
                                horizontalAlignment: Text.AlignHCenter
                                color: themeManager.colors.muted
                                font.pixelSize: 12
                                text: qsTr("当前时间范围内暂无代码提交或任务记录，可切换「近 7 天」查看")
                            }
                        }
                    }
                }
            }

            // Right: Deliverables Markdown Preview & Export Workbench
            MipoCard {
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.preferredWidth: 48

                ColumnLayout {
                    anchors.fill: parent
                    anchors.margins: 14
                    spacing: 10

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 6
                        Label { text: qsTr("汇总交付文档"); color: themeManager.colors.text; font.pixelSize: 14; font.bold: true; Layout.fillWidth: true }
                        Repeater {
                            model: [
                                {key: "daily_weekly", label: qsTr("日报/周报")},
                                {key: "merge_checklist", label: qsTr("提测合并清单")},
                                {key: "changelog", label: qsTr("变更明细")}
                            ]
                            delegate: MipoButton {
                                required property var modelData
                                implicitHeight: 28
                                variant: page.activeTemplate === modelData.key ? "primary" : "secondary"
                                text: modelData.label
                                onClicked: page.activeTemplate = modelData.key
                            }
                        }
                    }

                    MipoTextArea {
                        id: markdownEditor
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        font.family: "monospace"
                        font.pixelSize: 12
                        placeholderText: qsTr("汇总生成的 Markdown 内容将显示在这里，支持直接二次编辑后复制或导出…")
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        MipoButton {
                            variant: "primary"
                            text: qsTr("一键复制 Markdown")
                            onClicked: page.copyText(markdownEditor.text, qsTr("已复制汇总 Markdown，可直接粘贴发送"))
                        }
                        MipoButton {
                            iconName: "download"
                            text: qsTr("导出 .md")
                            onClicked: exportMdDialog.open()
                        }
                        MipoButton {
                            iconName: "database"
                            text: qsTr("存入本地记忆")
                            onClicked: {
                                if (!markdownEditor.text || markdownEditor.text.trim().length === 0) return;
                                page.toolRequested("memory.save", {
                                    title: qsTr("开发汇总 · ") + page.rangeDisplayLabel(),
                                    body: markdownEditor.text,
                                    summary: qsTr("由 MIPO 开发工作汇总生成的 ") + page.rangeDisplayLabel() + qsTr(" 变更摘要"),
                                    kind: "handoff",
                                    project: "dev-summary"
                                });
                                page.notifyRequested(qsTr("已将本次开发汇总沉淀到本地加密记忆库"));
                            }
                        }
                        Item { Layout.fillWidth: true }
                    }
                }
            }
        }
    }
}
