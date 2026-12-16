import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Dialogs 6.8
import QtQuick.Layouts 6.8

Item {
    id: page
    property bool signedIn: false
    property bool busy: false
    property string errorText: ""
    property var hostResults: ({})
    property string packagePath: ""
    property string exportPath: ""
    property string sourcePath: ""
    property string sourceFormat: "codex"
    property string previewKind: ""
    property bool includeMemories: true
    property bool includeSkills: true
    property bool includeTasks: true
    property bool overwriteExisting: false
    property string pendingId: ""
    property var report: null
    property var sourceSummary: null
    property string lastHostMethod: ""

    signal hostRequested(string method, var payload)
    signal bindEmailRequested(string reason)

    function result(method) { return page.hostResults && page.hostResults[method] ? page.hostResults[method] : null; }
    function localPath(url) {
        if (!url) return "";
        if (typeof url.toLocalFile === "function") return url.toLocalFile();
        return decodeURIComponent(url.toString().replace(/^file:\/\//, ""));
    }
    function previewImport(path) {
        if (page.pendingId.length > 0) page.hostRequested("memory.import.cancel", {pendingId: page.pendingId});
        page.packagePath = path;
        page.previewKind = "package";
        page.pendingId = "";
        page.report = null;
        page.sourceSummary = null;
        page.hostRequested("memory.import.preview", {path: path});
    }
    function previewSource(path) {
        if (page.pendingId.length > 0) page.hostRequested("memory.import.cancel", {pendingId: page.pendingId});
        page.sourcePath = path;
        page.previewKind = "source";
        page.pendingId = "";
        page.report = null;
        page.sourceSummary = null;
        page.hostRequested("memory.source.preview", {
            path: path,
            format: page.sourceFormat,
            include: {memories: page.includeMemories, skills: page.includeSkills, tasks: page.includeTasks}
        });
    }
    function preview(method) {
        var value = page.result(method);
        if (!value) return;
        if (value.pendingId || value.pending_id) page.pendingId = value.pendingId || value.pending_id;
        if (value.report) page.report = value.report;
        page.sourceSummary = value.summary || null;
    }
    function cancelPreview() {
        if (page.pendingId.length > 0) page.hostRequested("memory.import.cancel", {pendingId: page.pendingId});
        page.pendingId = "";
        page.report = null;
        page.sourceSummary = null;
    }
    function retryPreview() {
        if (page.previewKind === "source" && page.sourcePath.length > 0) page.previewSource(page.sourcePath);
        else if (page.packagePath.length > 0) page.previewImport(page.packagePath);
    }
    function setSourceFormat(index) {
        page.sourceFormat = ["codex", "skills", "markdown"][index] || "codex";
        page.includeMemories = page.sourceFormat !== "skills";
        page.includeSkills = page.sourceFormat !== "markdown";
        page.includeTasks = page.sourceFormat === "codex";
    }

    onHostResultsChanged: {
        if (page.lastHostMethod === "memory.import.preview") page.preview("memory.import.preview");
        if (page.lastHostMethod === "memory.import") page.preview("memory.import");
        if (page.lastHostMethod === "memory.source.preview") page.preview("memory.source.preview");
        if (page.lastHostMethod === "memory.import.apply") {
            page.pendingId = "";
            page.report = page.result("memory.import.apply") ? page.result("memory.import.apply").report : page.report;
            page.sourceSummary = page.result("memory.import.apply") && page.result("memory.import.apply").source_unchanged !== undefined
                ? {sourceUnchanged: page.result("memory.import.apply").source_unchanged} : page.sourceSummary;
        }
        if (page.lastHostMethod === "memory.import.cancel") {
            page.pendingId = "";
            page.report = null;
            page.sourceSummary = null;
        }
    }
    onErrorTextChanged: {
        if (page.errorText.length > 0 && page.lastHostMethod === "memory.import.apply") page.pendingId = "";
    }

    readonly property string codexSkillsPath: page.hostResults && page.hostResults["memory.info"]
        ? (page.hostResults["memory.info"].codexSkills || "") : ""

    FileDialog {
        id: exportDialog
        title: qsTr("导出 MIPO 记忆包")
        fileMode: FileDialog.SaveFile
        nameFilters: ["MIPO memory (*.mipomem)", "ZIP archive (*.zip)"]
        onAccepted: {
            page.exportPath = page.localPath(selectedFile);
            page.hostRequested("memory.export", {path: page.exportPath});
        }
    }

    FileDialog {
        id: importDialog
        title: qsTr("选择 MIPO 记忆包")
        fileMode: FileDialog.OpenFile
        nameFilters: ["MIPO memory (*.mipomem *.zip)", "All files (*)"]
        onAccepted: page.previewImport(page.localPath(selectedFile))
    }

    FolderDialog {
        id: sourceDialog
        title: qsTr("选择记忆来源目录")
        onAccepted: page.previewSource(page.localPath(selectedFolder))
    }

    Rectangle { anchors.fill: parent; color: themeManager.colors.canvas }

    ScrollView {
        id: transferScroll
        anchors.fill: parent
        anchors.margins: Math.min(28, Math.max(0, Math.min(parent.width, parent.height) / 4))
        clip: true
        contentWidth: availableWidth

        GridLayout {
            id: transferGrid
            width: Math.min(transferScroll.availableWidth, 1200)
            x: Math.max(0, (transferScroll.availableWidth - width) / 2)
            columns: width > 860 ? 2 : 1
            columnSpacing: 16
            rowSpacing: 16

            RowLayout {
                Layout.fillWidth: true
                Layout.columnSpan: transferGrid.columns
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 4
                    Label { text: qsTr("迁移与备份"); color: themeManager.colors.text; font.pixelSize: 26; font.bold: true }
                    Label { text: qsTr("沿用 Memory Center 加密包格式、源文件只读扫描预览与确认应用流程"); color: themeManager.colors.muted; font.pixelSize: 13 }
                }
                MipoBadge { text: page.signedIn ? qsTr("云同步已连接") : qsTr("本地模式"); tone: page.signedIn ? "success" : "neutral"; dot: true }
            }

            Rectangle {
                visible: page.errorText.length > 0
                Layout.fillWidth: true
                Layout.columnSpan: transferGrid.columns
                implicitHeight: errRow.implicitHeight + 18
                radius: 11
                color: themeManager.colors.dangerSurface
                border.color: themeManager.colors.dangerBorder
                RowLayout {
                    id: errRow
                    anchors.fill: parent
                    anchors.margins: 9
                    Label { text: page.errorText; color: themeManager.colors.dangerText; font.pixelSize: 12; wrapMode: Text.WordWrap; Layout.fillWidth: true }
                    MipoButton { text: qsTr("重新预览"); enabled: !page.busy && page.previewKind.length > 0; onClicked: page.retryPreview() }
                }
            }

            MipoCard {
                Layout.fillWidth: true
                Layout.fillHeight: true
                implicitHeight: exportCol.implicitHeight + 40
                ColumnLayout {
                    id: exportCol
                    anchors.fill: parent
                    anchors.margins: 20
                    spacing: 12
                    RowLayout {
                        spacing: 10
                        Rectangle {
                            Layout.preferredWidth: 34; Layout.preferredHeight: 34; radius: 10
                            color: themeManager.colors.accentSurface
                            border.color: themeManager.colors.accentBorder
                            Icon { anchors.centerIn: parent; name: "layers"; size: 17; color: themeManager.colors.accent }
                        }
                        Label { text: qsTr("导出加密记忆包"); color: themeManager.colors.text; font.pixelSize: 16; font.bold: true; Layout.fillWidth: true }
                        MipoBadge { text: ".mipomem"; tone: "accent"; compact: true }
                    }
                    Label { text: qsTr("导出数据经本地安全引擎加密校验后写入所选路径。"); color: themeManager.colors.muted; font.pixelSize: 12; wrapMode: Text.WordWrap; Layout.fillWidth: true }
                    Rectangle {
                        Layout.fillWidth: true
                        implicitHeight: 38
                        radius: 9
                        color: themeManager.colors.input
                        border.color: themeManager.colors.border
                        Label { anchors.fill: parent; anchors.leftMargin: 12; anchors.rightMargin: 12; verticalAlignment: Text.AlignVCenter; text: page.exportPath.length > 0 ? page.exportPath : qsTr("尚未选择保存位置"); color: page.exportPath.length > 0 ? themeManager.colors.textSecondary : themeManager.colors.faint; font.pixelSize: 12; elide: Text.ElideMiddle }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        Item { Layout.fillWidth: true }
                        MipoButton {
                            variant: "primary"
                            text: qsTr("选择保存位置并导出")
                            enabled: !page.busy
                            onClicked: exportDialog.open()
                        }
                    }
                    Label { visible: page.result("memory.export") !== null; text: page.result("memory.export") && page.result("memory.export").path ? qsTr("已导出：") + page.result("memory.export").path : qsTr("导出已完成"); color: themeManager.colors.success; font.pixelSize: 12; wrapMode: Text.WordWrap; Layout.fillWidth: true }
                }
            }

            MipoCard {
                Layout.fillWidth: true
                Layout.fillHeight: true
                implicitHeight: importCol.implicitHeight + 40
                ColumnLayout {
                    id: importCol
                    anchors.fill: parent
                    anchors.margins: 20
                    spacing: 12
                    RowLayout {
                        spacing: 10
                        Rectangle {
                            Layout.preferredWidth: 34; Layout.preferredHeight: 34; radius: 10
                            color: themeManager.colors.infoSurface
                            border.color: themeManager.colors.infoBorder
                            Icon { anchors.centerIn: parent; name: "database"; size: 17; color: themeManager.colors.info }
                        }
                        Label { text: qsTr("导入 .mipomem 记忆包"); color: themeManager.colors.text; font.pixelSize: 16; font.bold: true; Layout.fillWidth: true }
                        MipoBadge { text: qsTr("先预览后应用"); tone: "info"; compact: true }
                    }
                    Label { text: qsTr("先上传 256 KB 分片生成预览报告，确认无误后再提交应用。"); color: themeManager.colors.muted; font.pixelSize: 12; wrapMode: Text.WordWrap; Layout.fillWidth: true }
                    Rectangle {
                        Layout.fillWidth: true
                        implicitHeight: 38
                        radius: 9
                        color: themeManager.colors.input
                        border.color: themeManager.colors.border
                        Label { anchors.fill: parent; anchors.leftMargin: 12; anchors.rightMargin: 12; verticalAlignment: Text.AlignVCenter; text: page.packagePath.length > 0 ? page.packagePath : qsTr("尚未选择记忆包"); color: page.packagePath.length > 0 ? themeManager.colors.textSecondary : themeManager.colors.faint; font.pixelSize: 12; elide: Text.ElideMiddle }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        Item { Layout.fillWidth: true }
                        MipoButton {
                            text: qsTr("选择并预览")
                            enabled: !page.busy
                            onClicked: importDialog.open()
                        }
                        MipoButton { variant: "primary"; text: qsTr("确认应用"); enabled: page.pendingId.length > 0 && !page.busy; onClicked: page.hostRequested("memory.import.apply", {pendingId: page.pendingId, overwrite: page.overwriteExisting}) }
                        MipoButton { flat: true; text: qsTr("取消"); visible: page.pendingId.length > 0; enabled: !page.busy; onClicked: page.cancelPreview() }
                    }
                }
            }

            MipoCard {
                Layout.fillWidth: true
                Layout.columnSpan: transferGrid.columns
                implicitHeight: sourceCol.implicitHeight + 40
                ColumnLayout {
                    id: sourceCol
                    anchors.fill: parent
                    anchors.margins: 20
                    spacing: 12
                    RowLayout {
                        spacing: 10
                        Rectangle {
                            Layout.preferredWidth: 34; Layout.preferredHeight: 34; radius: 10
                            color: themeManager.colors.purpleSurface
                            border.color: themeManager.colors.purpleBorder
                            Icon { anchors.centerIn: parent; name: "folder"; size: 17; color: themeManager.colors.purple }
                        }
                        Label { text: qsTr("从本地源目录导入"); color: themeManager.colors.text; font.pixelSize: 16; font.bold: true; Layout.fillWidth: true }
                        MipoBadge { text: "Codex / Skills / Markdown"; tone: "purple"; compact: true }
                    }
                    Label { text: qsTr("只读扫描源文件，绝不修改原目录；预览后的源文件摘要会参与完整性校验。"); color: themeManager.colors.muted; font.pixelSize: 12; wrapMode: Text.WordWrap; Layout.fillWidth: true }
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 10
                        Rectangle {
                            Layout.fillWidth: true
                            implicitHeight: 38
                            radius: 9
                            color: themeManager.colors.input
                            border.color: themeManager.colors.border
                            Label { anchors.fill: parent; anchors.leftMargin: 12; anchors.rightMargin: 12; verticalAlignment: Text.AlignVCenter; text: page.sourcePath.length > 0 ? page.sourcePath : qsTr("尚未选择源目录"); color: page.sourcePath.length > 0 ? themeManager.colors.textSecondary : themeManager.colors.faint; font.pixelSize: 12; elide: Text.ElideMiddle }
                        }
                        MipoComboBox {
                            Layout.preferredWidth: 162
                            enabled: !page.busy
                            model: [qsTr("Codex 记忆"), qsTr("Skills 技能"), qsTr("Markdown 文档")]
                            currentIndex: ["codex", "skills", "markdown"].indexOf(page.sourceFormat)
                            onActivated: page.setSourceFormat(currentIndex)
                        }
                        MipoButton {
                            visible: page.sourceFormat === "codex" && page.codexSkillsPath.length > 0
                            text: qsTr("一键扫描 Codex")
                            enabled: !page.busy
                            onClicked: page.previewSource(page.codexSkillsPath)
                        }
                        MipoButton {
                            text: qsTr("选择目录并预览")
                            enabled: !page.busy
                            onClicked: sourceDialog.open()
                        }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 16
                        MipoCheckBox {
                            visible: page.sourceFormat !== "skills"
                            enabled: !page.busy
                            text: qsTr("包含记忆")
                            checked: page.includeMemories
                            onToggled: page.includeMemories = checked
                        }
                        MipoCheckBox {
                            visible: page.sourceFormat !== "markdown"
                            enabled: !page.busy
                            text: qsTr("包含技能")
                            checked: page.includeSkills
                            onToggled: page.includeSkills = checked
                        }
                        MipoCheckBox {
                            visible: page.sourceFormat === "codex"
                            enabled: !page.busy
                            text: qsTr("包含任务")
                            checked: page.includeTasks
                            onToggled: page.includeTasks = checked
                        }
                        Item { Layout.fillWidth: true }
                        MipoButton { visible: page.pendingId.length > 0; variant: "primary"; text: qsTr("确认应用源目录"); enabled: !page.busy; onClicked: page.hostRequested("memory.import.apply", {pendingId: page.pendingId, overwrite: page.overwriteExisting}) }
                        MipoButton { visible: page.pendingId.length > 0; flat: true; text: qsTr("取消预览"); enabled: !page.busy; onClicked: page.cancelPreview() }
                    }
                }
            }

            MipoCard {
                visible: page.report !== null
                Layout.fillWidth: true
                Layout.columnSpan: transferGrid.columns
                implicitHeight: reportCol.implicitHeight + 36
                color: themeManager.colors.successSurface
                border.color: themeManager.colors.successBorder
                ColumnLayout {
                    id: reportCol
                    anchors.fill: parent
                    anchors.margins: 18
                    spacing: 10
                    Label { text: qsTr("预览报告"); color: themeManager.colors.success; font.pixelSize: 16; font.bold: true }
                    Flow {
                        Layout.fillWidth: true
                        spacing: 8
                        MipoBadge { text: qsTr("新增 ") + (page.report ? (page.report.created || 0) : 0); tone: "success" }
                        MipoBadge { text: qsTr("待翻译 ") + (page.report ? (page.report.needs_english || 0) : 0); tone: "warning" }
                        MipoBadge { text: qsTr("重复 ") + (page.report ? (page.report.duplicates || 0) : 0); tone: "neutral" }
                        MipoBadge { text: qsTr("可能重复 ") + (page.report ? (page.report.possible_duplicates || 0) : 0); tone: "purple" }
                        MipoBadge { text: qsTr("跳过 ") + (page.report ? (page.report.skipped_existing || 0) : 0); tone: "neutral" }
                        MipoBadge { text: qsTr("覆盖 ") + (page.report ? (page.report.overwritten || 0) : 0); tone: "info" }
                        MipoBadge { text: qsTr("技能 ") + (page.report ? (page.report.skills || 0) : 0); tone: "info" }
                        MipoBadge { text: qsTr("任务 ") + (page.report ? (page.report.tasks || 0) : 0); tone: "accent" }
                        MipoBadge { text: qsTr("拒绝 ") + (page.report ? (page.report.rejected || 0) : 0); tone: "danger" }
                    }
                    MipoCheckBox { visible: page.pendingId.length > 0; enabled: !page.busy; text: qsTr("覆盖重复记忆（默认跳过）"); checked: page.overwriteExisting; onToggled: page.overwriteExisting = checked }
                    Label {
                        visible: page.sourceSummary !== null
                        text: page.sourceSummary ? (page.sourceSummary.sourceUnchanged === true ? qsTr("源文件复核通过：内容未变化") : (page.sourceSummary.sourceUnchanged === false ? qsTr("提示：预览后源目录内容发生变化") : (page.sourceSummary.root ? page.sourceSummary.root + " · " : "") + qsTr("扫描 ") + (page.sourceSummary.fragments || 0) + qsTr(" 条记忆 · ") + (page.sourceSummary.experiences || 0) + qsTr(" 条经验 · ") + (page.sourceSummary.skills || 0) + qsTr(" 个技能 · ") + (page.sourceSummary.tasks || 0) + qsTr(" 个任务"))) : ""
                        color: page.sourceSummary && page.sourceSummary.sourceUnchanged === false ? themeManager.colors.warning : themeManager.colors.textSecondary
                        font.pixelSize: 12
                        wrapMode: Text.WordWrap
                        Layout.fillWidth: true
                    }
                    ListView {
                        visible: page.report && page.report.rejections && page.report.rejections.length > 0
                        Layout.fillWidth: true
                        Layout.preferredHeight: 100
                        clip: true
                        model: page.report && page.report.rejections ? page.report.rejections.slice(0, 20) : []
                        delegate: Label { width: ListView.view.width; text: (modelData.file || "") + ":" + (modelData.line || "") + " " + (modelData.id || "") + " — " + (modelData.code || "REJECTED") + ": " + (modelData.message || ""); color: themeManager.colors.dangerText; wrapMode: Text.WordWrap; font.pixelSize: 11 }
                    }
                }
            }

            RowLayout {
                visible: page.busy
                Layout.columnSpan: transferGrid.columns
                spacing: 8
                MipoLoadingIndicator { orbSize: 24; Layout.preferredWidth: 24; Layout.preferredHeight: 24 }
                Label { text: qsTr("正在处理加密记忆包…"); color: themeManager.colors.accentText; font.pixelSize: 13 }
            }
        }
    }
}
