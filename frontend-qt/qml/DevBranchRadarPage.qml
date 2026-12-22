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
    property var scanData: ({})
    property var discoveredRepos: []
    property var detailByKey: ({})
    property string selectedRepoPath: ""
    property string filterCategory: "all"
    property string searchQuery: ""
    property string expandedKey: ""
    property bool scanning: false
    property bool detailLoading: false
    property var lastMergeUndo: null
    property var _lastHandledMutation: null

    // Editing requirement binding dialog state
    property var editingItem: null
    property var mergeCandidate: null
    property string mergeSelectedTarget: ""
    property string mergeStrategy: "no-ff"
    property bool mergeDeleteAfter: false

    // Target branches config dialog state
    property var targetConfigRepo: null
    property var targetConfigDraft: []

    property var wslDistros: []
    property string selectedWslDistro: ""
    property bool reposExpanded: false
    readonly property bool isWindowsPlatform: Qt.platform.os === "windows"

    signal hostRequested(string method, var params)
    signal notifyRequested(string message)
    signal openSummaryRequested(string repoPath)

    TextEdit {
        id: clipHelper
        visible: false
    }

    function copyText(text, okMsg) {
        if (!text || String(text).length === 0) return;
        clipHelper.text = String(text);
        clipHelper.selectAll();
        clipHelper.copy();
        clipHelper.text = "";
        if (okMsg) page.notifyRequested(okMsg);
    }

    function localPathFromUrl(urlValue) {
        var raw = String(urlValue || "").trim();
        var slash = raw.replace(/\\/g, "/");
        if (slash.toLowerCase().indexOf("file:") === 0) {
            var afterFile = slash.substring(5);
            try {
                afterFile = decodeURIComponent(afterFile);
            } catch (e) {}
            if (afterFile.indexOf("///") === 0) {
                var rest = afterFile.substring(2);
                var trimmedRest = rest.replace(/^\/+/, "");
                var lowTrimmed = trimmedRest.toLowerCase();
                if (lowTrimmed.indexOf("wsl.localhost/") === 0
                    || lowTrimmed.indexOf("wsl$/") === 0
                    || lowTrimmed.indexOf("wsl/") === 0) {
                    return Qt.platform.os === "windows"
                        ? ("\\\\" + trimmedRest.replace(/\//g, "\\"))
                        : ("//" + trimmedRest);
                }
                if (rest.length >= 3 && rest.charAt(0) === "/" && rest.charAt(2) === ":") {
                    return rest.substring(1);
                }
                return rest;
            }
            if (afterFile.indexOf("//") === 0) {
                var uncRest = afterFile.substring(2).replace(/^\/+/, "");
                return Qt.platform.os === "windows"
                    ? ("\\\\" + uncRest.replace(/\//g, "\\"))
                    : ("//" + uncRest);
            }
            return afterFile;
        }
        return raw;
    }

    function refreshWslDistros() {
        if (typeof appRegistry === "undefined" || !appRegistry || typeof appRegistry.listWindowsWslDistros !== "function") {
            page.wslDistros = [];
            return;
        }
        var raw = appRegistry.listWindowsWslDistros();
        var out = [];
        if (raw && typeof raw.length === "number") {
            for (var i = 0; i < raw.length; i++) {
                if (raw[i] && raw[i].name) out.push(raw[i]);
            }
        }
        page.wslDistros = out;
        if (out.length > 0 && !page.selectedWslDistro) {
            page.selectedWslDistro = String(out[0].name || "");
        }
    }

    function pickLocalOrWslRepoDir(wslDistroName) {
        if (typeof appRegistry !== "undefined" && appRegistry && typeof appRegistry.pickNativePath === "function") {
            var distro = String(wslDistroName || "").trim();
            var res = appRegistry.pickNativePath({
                directory: true,
                wslDistro: distro,
                title: distro.length > 0
                    ? (qsTr("选择 WSL (") + distro + qsTr(") Git 仓库目录"))
                    : qsTr("选择本地或 WSL Git 仓库目录")
            });
            if (res && res.ok === true && !res.cancelled && res.path) {
                page.hostRequested("dev.repos.add", { path: String(res.path), wslDistro: distro });
            }
            return;
        }
        addRepoDialog.open();
    }

    Component.onCompleted: page.refreshWslDistros()

    function refreshAll() {
        page.scanning = true;
        page.hostRequested("dev.repos.list", {});
        var scanParams = {includeConflictCheck: true};
        if (page.selectedRepoPath.length > 0) scanParams.repoPath = page.selectedRepoPath;
        page.hostRequested("dev.branches.scan", scanParams);
    }

    function selectRepo(pathStr) {
        page.selectedRepoPath = String(pathStr || "");
        page.expandedKey = "";
        page.refreshAll();
    }

    function currentRepoRecord() {
        if (!page.selectedRepoPath) return null;
        for (var i = 0; i < page.repos.length; i++) {
            if (String(page.repos[i].path || "") === page.selectedRepoPath) return page.repos[i];
        }
        return null;
    }

    function formatRelativeTime(ms) {
        var ts = Number(ms || 0);
        if (ts <= 0) return "";
        var diff = Math.max(0, Math.floor((Date.now() - ts) / 1000));
        if (diff < 60) return qsTr("刚刚");
        if (diff < 3600) return Math.floor(diff / 60) + qsTr(" 分钟前");
        if (diff < 86400) return Math.floor(diff / 3600) + qsTr(" 小时前");
        return Math.floor(diff / 86400) + qsTr(" 天前");
    }

    function allScannedBranches() {
        var repoList = (page.scanData && page.scanData.repos) ? page.scanData.repos : [];
        var out = [];
        for (var i = 0; i < repoList.length; i++) {
            var r = repoList[i] || ({});
            var bs = r.branches || [];
            for (var j = 0; j < bs.length; j++) {
                out.push(bs[j]);
            }
        }
        return out;
    }

    function filteredBranches() {
        var all = page.allScannedBranches();
        var q = String(page.searchQuery || "").trim().toLowerCase();
        var out = [];
        for (var i = 0; i < all.length; i++) {
            var b = all[i] || ({});
            var cat = String(b.category || "");
            if (page.filterCategory === "unmerged" && cat !== "unmerged") continue;
            if (page.filterCategory === "dirty" && Number(b.dirtyCount || 0) <= 0) continue;
            if (page.filterCategory === "merged" && cat !== "merged") continue;
            if (page.filterCategory === "ignored" && cat !== "ignored") continue;
            if (page.filterCategory === "all" && cat === "ignored") continue;
            if (q.length > 0) {
                var hay = (String(b.requirementTitle || "") + " " + String(b.branch || "") + " "
                    + String(b.repoName || "") + " " + String(b.author || "") + " "
                    + String(b.lastSubject || "") + " " + String(b.note || "")).toLowerCase();
                if (hay.indexOf(q) < 0) continue;
            }
            out.push(b);
        }
        return out;
    }

    function repoScanErrorText(repoPath) {
        var list = (page.scanData && page.scanData.scanErrors) ? page.scanData.scanErrors : [];
        var target = String(repoPath || "");
        for (var i = 0; i < list.length; i++) {
            var err = list[i];
            if (err && String(err.repoPath || "") === target) return String(err.error || "");
        }
        return "";
    }

    function repoUnmergedCount(repoPath) {
        var list = page.allScannedBranches();
        var target = String(repoPath || "");
        var count = 0;
        for (var i = 0; i < list.length; i++) {
            var b = list[i];
            if (b && String(b.repoPath || "") === target && String(b.category || "") === "unmerged") count++;
        }
        return count;
    }

    function repoTooltipText(repo) {
        if (!repo) return "";
        var lines = [String(repo.name || "")];
        if (repo.wslDistro) lines.push("WSL · " + String(repo.wslDistro));
        var loc = String(repo.linuxPath || repo.path || "");
        if (loc.length > 0) lines.push(loc);
        if (repo.currentBranch) lines.push(String(repo.currentBranch));
        var err = page.repoScanErrorText(repo.path);
        if (err.length > 0) lines.push(err);
        return lines.join("\n");
    }

    function branchKey(item) {
        return String(item.repoPath || "") + "::" + String(item.branch || "");
    }

    function toggleExpand(item) {
        var key = page.branchKey(item);
        if (page.expandedKey === key) {
            page.expandedKey = "";
            return;
        }
        page.expandedKey = key;
        page.detailLoading = true;
        var tgt = String(item.primaryTarget || "");
        if (item.unmergedTargets && item.unmergedTargets.length > 0) {
            tgt = String(item.unmergedTargets[0]);
        }
        page.hostRequested("dev.branches.detail", {
            repoPath: item.repoPath,
            branch: item.branch,
            targetBranch: tgt
        });
    }

    function copyUnmergedChecklist() {
        var all = page.allScannedBranches();
        var lines = ["# " + qsTr("待合并需求分支清单"), ""];
        var count = 0;
        for (var i = 0; i < all.length; i++) {
            var b = all[i] || ({});
            if (String(b.category || "") !== "unmerged") continue;
            count++;
            var um = (b.unmergedTargets && b.unmergedTargets.length > 0) ? b.unmergedTargets.join(", ") : String(b.primaryTarget || "");
            var conflictTag = b.anyConflict ? (" [" + qsTr("预计有冲突") + "]") : "";
            var staleTag = b.staleWarning ? (" [" + qsTr("悬置 ") + Number(b.staleDays || 0) + qsTr(" 天") + "]") : "";
            lines.push("- [ ] **" + String(b.requirementTitle || b.branch) + "** | "
                + qsTr("仓库") + ": `" + String(b.repoName || "") + "` | "
                + qsTr("分支") + ": `" + String(b.branch || "") + "` | "
                + qsTr("待合入") + ": `" + um + "` | +"
                + Number(b.additions || 0) + "/-" + Number(b.deletions || 0)
                + conflictTag + staleTag);
        }
        if (count === 0) {
            page.notifyRequested(qsTr("当前没有未合并的需求分支"));
            return;
        }
        page.copyText(lines.join("\n"), qsTr("已复制 ") + count + qsTr(" 条待合并需求清单（Markdown）"));
    }

    function openEditBinding(item) {
        page.editingItem = item;
        bindTitleField.text = String(item.requirementTitle || "");
        bindNoteArea.text = String(item.note || "");
        bindIgnoreCheck.checked = item.ignored === true;
        bindDialog.open();
    }

    function openMergeDialog(item, defaultTarget) {
        page.mergeCandidate = item;
        var tgt = defaultTarget ? String(defaultTarget) : "";
        if (!tgt && item.unmergedTargets && item.unmergedTargets.length > 0) {
            tgt = String(item.unmergedTargets[0]);
        }
        if (!tgt) tgt = String(item.primaryTarget || "main");
        page.mergeSelectedTarget = tgt;
        page.mergeStrategy = "no-ff";
        page.mergeDeleteAfter = false;
        mergeConfirmDialog.open();
    }

    function openTargetConfig(repoRec) {
        if (!repoRec) return;
        page.targetConfigRepo = repoRec;
        var copy = [];
        var existing = repoRec.targetBranches || [];
        for (var i = 0; i < existing.length; i++) copy.push(String(existing[i]));
        page.targetConfigDraft = copy;
        targetConfigDialog.open();
    }

    function handleHostFailure(method, message) {
        if (String(method || "").indexOf("dev.") !== 0) return;
        page.scanning = false;
        page.detailLoading = false;
        if (message && String(message).length > 0) page.notifyRequested(String(message));
    }

    function toggleTargetBranchDraft(branchName) {
        var bn = String(branchName || "");
        var next = page.targetConfigDraft.slice();
        var idx = next.indexOf(bn);
        if (idx >= 0) {
            if (next.length > 1) next.splice(idx, 1);
        } else {
            if (next.length >= 3) next.shift();
            next.push(bn);
        }
        page.targetConfigDraft = next;
    }

    function categoryTone(cat) {
        if (cat === "unmerged") return "warning";
        if (cat === "dirty") return "accent";
        if (cat === "merged") return "success";
        if (cat === "target") return "purple";
        return "neutral";
    }

    function categoryLabel(cat) {
        if (cat === "unmerged") return qsTr("待合并");
        if (cat === "dirty") return qsTr("有未提交改动");
        if (cat === "merged") return qsTr("已合入");
        if (cat === "target") return qsTr("目标基线");
        return qsTr("已忽略");
    }

    onVisibleChanged: {
        if (visible) page.refreshAll();
    }

    onHostResultsChanged: {
        var rList = page.hostResults["dev.repos.list"];
        if (rList && rList.repos) page.repos = rList.repos;

        var rAdd = page.hostResults["dev.repos.add"];
        if (page.lastHostMethod === "dev.repos.add" && rAdd && rAdd.ok && rAdd !== page._lastHandledMutation) {
            page._lastHandledMutation = rAdd;
            if (rAdd.repos) page.repos = rAdd.repos;
            if (rAdd.repo && rAdd.repo.path) page.selectedRepoPath = String(rAdd.repo.path);
            if (Number(rAdd.addedCount || 1) > 1) {
                page.notifyRequested(qsTr("已批量纳管 ") + Number(rAdd.addedCount) + qsTr(" 个 Git 仓库"));
            } else {
                page.notifyRequested(qsTr("已纳管仓库：") + String((rAdd.repo && rAdd.repo.name) || ""));
            }
            page.refreshAll();
            if (discoverDialog.opened) page.hostRequested("dev.repos.discover", {});
        }
        var rRem = page.hostResults["dev.repos.remove"];
        if (page.lastHostMethod === "dev.repos.remove" && rRem && rRem.ok && rRem !== page._lastHandledMutation) {
            page._lastHandledMutation = rRem;
            if (rRem.repos) page.repos = rRem.repos;
            if (page.selectedRepoPath && !page.currentRepoRecord()) page.selectedRepoPath = "";
            page.notifyRequested(qsTr("已移除仓库"));
            page.refreshAll();
        }
        var rDisc = page.hostResults["dev.repos.discover"];
        if (rDisc && rDisc.discovered) page.discoveredRepos = rDisc.discovered;

        var rBind = page.hostResults["dev.branches.bind"];
        if (page.lastHostMethod === "dev.branches.bind" && rBind && rBind.ok && rBind !== page._lastHandledMutation) {
            page._lastHandledMutation = rBind;
            page.notifyRequested(qsTr("已保存需求分支绑定"));
            page.refreshAll();
        }

        var rScan = page.hostResults["dev.branches.scan"];
        if (rScan && rScan.ok) {
            page.scanData = rScan;
            page.scanning = false;
        }
        var rDet = page.hostResults["dev.branches.detail"];
        if (page.lastHostMethod === "dev.branches.detail" && rDet && rDet.ok) {
            var dk = String(rDet.repoPath || "") + "::" + String(rDet.branch || "");
            var nextMap = Object.assign({}, page.detailByKey);
            nextMap[dk] = rDet;
            page.detailByKey = nextMap;
            page.detailLoading = false;
        }
        var rMerge = page.hostResults["dev.branches.merge"];
        if (page.lastHostMethod === "dev.branches.merge" && rMerge && rMerge.ok && rMerge !== page._lastHandledMutation) {
            page._lastHandledMutation = rMerge;
            page.lastMergeUndo = rMerge.alreadyUpToDate ? null : rMerge;
            page.notifyRequested(rMerge.alreadyUpToDate
                ? qsTr("目标分支已是最新，无需合并")
                : (qsTr("已安全合并 ") + String(rMerge.sourceBranch || "") + " → " + String(rMerge.targetBranch || "")));
            page.refreshAll();
        }
        var rUndo = page.hostResults["dev.branches.undo_merge"];
        if (page.lastHostMethod === "dev.branches.undo_merge" && rUndo && rUndo.ok && rUndo !== page._lastHandledMutation) {
            page._lastHandledMutation = rUndo;
            page.lastMergeUndo = null;
            page.notifyRequested(qsTr("已撤销上次合并"));
            page.refreshAll();
        }
        var rDel = page.hostResults["dev.branches.delete"];
        if (page.lastHostMethod === "dev.branches.delete" && rDel && rDel.ok && rDel !== page._lastHandledMutation) {
            page._lastHandledMutation = rDel;
            page.notifyRequested(qsTr("已清理分支：") + String(rDel.deletedBranch || ""));
            page.refreshAll();
        }
    }

    FolderDialog {
        id: addRepoDialog
        title: qsTr("选择本地 Git 仓库目录")
        onAccepted: {
            var p = page.localPathFromUrl(selectedFolder);
            if (p) {
                page.hostRequested("dev.repos.add", {path: p});
            }
        }
    }

    // Edit Requirement Binding Dialog
    Dialog {
        id: bindDialog
        modal: true
        anchors.centerIn: parent
        width: Math.min(480, page.width - 40)
        title: qsTr("绑定需求名称与分支备注")
        padding: 20
        background: Rectangle {
            radius: 16
            color: themeManager.colors.surfaceElevated
            border.color: themeManager.colors.borderStrong
        }
        contentItem: ColumnLayout {
            spacing: 12
            Label {
                text: page.editingItem ? (qsTr("分支：") + String(page.editingItem.branch || "")) : ""
                color: themeManager.colors.accentText
                font.pixelSize: 12
                font.family: "monospace"
            }
            Label { text: qsTr("需求标题（将同时写入本地加密库与 Git 分支描述）"); color: themeManager.colors.textSecondary; font.pixelSize: 12 }
            MipoTextField {
                id: bindTitleField
                Layout.fillWidth: true
                placeholderText: qsTr("例如：后台支付渠道配置与验证码重发")
            }
            Label { text: qsTr("需求备注 / 合并注意事项（可选）"); color: themeManager.colors.textSecondary; font.pixelSize: 12 }
            MipoTextArea {
                id: bindNoteArea
                Layout.fillWidth: true
                Layout.preferredHeight: 84
                placeholderText: qsTr("例如：需要先合入 test 验证，再合入 main 发版")
            }
            MipoCheckBox {
                id: bindIgnoreCheck
                text: qsTr("忽略该分支（实验/废弃分支，不再出现在待合并预警中）")
            }
            RowLayout {
                Layout.fillWidth: true
                Item { Layout.fillWidth: true }
                MipoButton { text: qsTr("取消"); onClicked: bindDialog.close() }
                MipoButton {
                    variant: "primary"
                    text: qsTr("保存绑定")
                    onClicked: {
                        if (!page.editingItem) return;
                        page.hostRequested("dev.branches.bind", {
                            repoPath: page.editingItem.repoPath,
                            branch: page.editingItem.branch,
                            title: bindTitleField.text.trim(),
                            note: bindNoteArea.text.trim(),
                            ignored: bindIgnoreCheck.checked
                        });
                        bindDialog.close();
                    }
                }
            }
        }
    }

    // Safe Merge Confirmation Dialog
    Dialog {
        id: mergeConfirmDialog
        modal: true
        anchors.centerIn: parent
        width: Math.min(500, page.width - 40)
        title: qsTr("安全合并需求分支")
        padding: 20
        background: Rectangle {
            radius: 16
            color: themeManager.colors.surfaceElevated
            border.color: themeManager.colors.borderStrong
        }
        contentItem: ColumnLayout {
            spacing: 12
            Label {
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                color: themeManager.colors.text
                font.pixelSize: 13
                font.bold: true
                text: page.mergeCandidate
                    ? (qsTr("将需求「") + String(page.mergeCandidate.requirementTitle || page.mergeCandidate.branch)
                        + qsTr("」（") + String(page.mergeCandidate.branch || "") + qsTr("）合入目标分支："))
                    : ""
            }
            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                Label { text: qsTr("目标分支："); color: themeManager.colors.textSecondary; font.pixelSize: 12 }
                Repeater {
                    model: {
                        if (!page.mergeCandidate) return [];
                        var ts = page.mergeCandidate.targetStatuses || [];
                        var names = [];
                        for (var i = 0; i < ts.length; i++) names.push(String(ts[i].target || ""));
                        return names;
                    }
                    delegate: MipoButton {
                        required property string modelData
                        text: modelData
                        variant: page.mergeSelectedTarget === modelData ? "primary" : "secondary"
                        implicitHeight: 30
                        onClicked: page.mergeSelectedTarget = modelData
                    }
                }
            }
            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                Label { text: qsTr("合并策略："); color: themeManager.colors.textSecondary; font.pixelSize: 12 }
                MipoButton {
                    text: qsTr("保留节点 (--no-ff，推荐)")
                    variant: page.mergeStrategy === "no-ff" ? "primary" : "secondary"
                    implicitHeight: 30
                    onClicked: page.mergeStrategy = "no-ff"
                }
                MipoButton {
                    text: qsTr("压缩合并 (--squash)")
                    variant: page.mergeStrategy === "squash" ? "primary" : "secondary"
                    implicitHeight: 30
                    onClicked: page.mergeStrategy = "squash"
                }
            }
            MipoCheckBox {
                checked: page.mergeDeleteAfter
                onToggled: page.mergeDeleteAfter = checked
                text: qsTr("合并成功后自动清理源分支（不影响已关联 Worktree）")
            }
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: safeNoteLbl.implicitHeight + 16
                radius: 10
                color: themeManager.colors.infoSurface
                border.color: themeManager.colors.infoBorder
                Label {
                    id: safeNoteLbl
                    anchors.fill: parent
                    anchors.margins: 8
                    wrapMode: Text.WordWrap
                    color: themeManager.colors.textSecondary
                    font.pixelSize: 11
                    text: qsTr("安全护栏：合并前自动检查目标工作区是否干净；若出现合并冲突将立即自动回滚（git merge --abort），绝不弄脏主仓库；合并完成后可随时一键撤销。")
                }
            }
            RowLayout {
                Layout.fillWidth: true
                MipoButton {
                    text: qsTr("仅复制命令")
                    onClicked: {
                        if (!page.mergeCandidate) return;
                        var flag = page.mergeStrategy === "squash" ? "--squash" : "--no-ff";
                        var cmd = "git checkout " + page.mergeSelectedTarget + " && git merge " + flag + " " + String(page.mergeCandidate.branch || "");
                        page.copyText(cmd, qsTr("已复制合并命令"));
                        mergeConfirmDialog.close();
                    }
                }
                Item { Layout.fillWidth: true }
                MipoButton { text: qsTr("取消"); onClicked: mergeConfirmDialog.close() }
                MipoButton {
                    variant: "primary"
                    text: qsTr("执行安全合并")
                    onClicked: {
                        if (!page.mergeCandidate) return;
                        page.hostRequested("dev.branches.merge", {
                            repoPath: page.mergeCandidate.repoPath,
                            branch: page.mergeCandidate.branch,
                            targetBranch: page.mergeSelectedTarget,
                            strategy: page.mergeStrategy,
                            deleteAfter: page.mergeDeleteAfter
                        });
                        mergeConfirmDialog.close();
                    }
                }
            }
        }
    }

    // Target Baselines Config Dialog
    Dialog {
        id: targetConfigDialog
        modal: true
        anchors.centerIn: parent
        width: Math.min(460, page.width - 40)
        title: qsTr("配置目标合并基线（最多 3 个）")
        padding: 20
        background: Rectangle {
            radius: 16
            color: themeManager.colors.surfaceElevated
            border.color: themeManager.colors.borderStrong
        }
        contentItem: ColumnLayout {
            spacing: 12
            Label {
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                color: themeManager.colors.textSecondary
                font.pixelSize: 12
                text: qsTr("选择你要追踪是否已合入的目标基线分支（例如同时监控 test 与 main，避免合了测试环境却忘合主分支）：")
            }
            Flow {
                Layout.fillWidth: true
                spacing: 8
                Repeater {
                    model: (page.targetConfigRepo && page.targetConfigRepo.allBranches) ? page.targetConfigRepo.allBranches : []
                    delegate: MipoButton {
                        required property string modelData
                        text: modelData
                        implicitHeight: 30
                        variant: page.targetConfigDraft.indexOf(modelData) >= 0 ? "primary" : "secondary"
                        onClicked: page.toggleTargetBranchDraft(modelData)
                    }
                }
            }
            RowLayout {
                Layout.fillWidth: true
                Item { Layout.fillWidth: true }
                MipoButton { text: qsTr("取消"); onClicked: targetConfigDialog.close() }
                MipoButton {
                    variant: "primary"
                    text: qsTr("保存基线")
                    onClicked: {
                        if (!page.targetConfigRepo) return;
                        page.hostRequested("dev.repos.add", {
                            path: page.targetConfigRepo.path,
                            name: page.targetConfigRepo.name,
                            targetBranches: page.targetConfigDraft
                        });
                        targetConfigDialog.close();
                    }
                }
            }
        }
    }

    // Auto-Discover Local Git Repos Dialog
    Dialog {
        id: discoverDialog
        modal: true
        anchors.centerIn: parent
        width: Math.min(560, page.width - 40)
        height: Math.min(460, page.height - 80)
        title: qsTr("自动发现本机 Git 仓库")
        padding: 20
        background: Rectangle {
            radius: 16
            color: themeManager.colors.surfaceElevated
            border.color: themeManager.colors.borderStrong
        }
        contentItem: ColumnLayout {
            spacing: 12
            Label {
                Layout.fillWidth: true
                color: themeManager.colors.muted
                font.pixelSize: 12
                text: qsTr("已自动扫描常用开发目录与历史任务路径，点击即可加入分支雷达纳管：")
            }
            ListView {
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                spacing: 8
                model: page.discoveredRepos
                delegate: Rectangle {
                    required property var modelData
                    width: ListView.view.width
                    height: 58
                    radius: 10
                    color: themeManager.colors.surfaceRaised
                    border.color: themeManager.colors.border
                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: 12
                        anchors.rightMargin: 12
                        spacing: 10
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 6
                                Label { text: String(modelData.name || ""); color: themeManager.colors.text; font.pixelSize: 13; font.bold: true; elide: Text.ElideRight }
                                MipoBadge {
                                    visible: Boolean(modelData.isWsl || modelData.wslDistro)
                                    text: "WSL · " + String(modelData.wslDistro || "Linux")
                                    tone: "info"
                                    compact: true
                                }
                            }
                            Label { text: String(modelData.path || ""); color: themeManager.colors.muted; font.pixelSize: 11; elide: Text.ElideMiddle; Layout.fillWidth: true }
                        }
                        MipoBadge { text: String(modelData.currentBranch || ""); tone: "neutral" }
                        MipoButton {
                            implicitHeight: 30
                            variant: modelData.alreadyManaged ? "secondary" : "primary"
                            enabled: !modelData.alreadyManaged
                            text: modelData.alreadyManaged ? qsTr("已纳管") : qsTr("加入雷达")
                            onClicked: {
                                page.hostRequested("dev.repos.add", {
                                    path: modelData.path,
                                    targetBranches: modelData.targetBranches || []
                                });
                            }
                        }
                    }
                }
                Label {
                    anchors.centerIn: parent
                    visible: page.discoveredRepos.length === 0
                    color: themeManager.colors.muted
                    font.pixelSize: 12
                    text: qsTr("未发现新的本地 Git 仓库，可直接点击「添加仓库」手动选择目录")
                }
            }
            RowLayout {
                Layout.fillWidth: true
                Item { Layout.fillWidth: true }
                MipoButton { text: qsTr("关闭"); onClicked: discoverDialog.close() }
            }
        }
    }

    // Add Windows WSL Git Repository Dialog
    Dialog {
        id: wslRepoDialog
        modal: true
        anchors.centerIn: parent
        width: Math.min(540, page.width - 40)
        title: qsTr("添加 Windows WSL Git 仓库")
        padding: 20
        background: Rectangle {
            radius: 16
            color: themeManager.colors.surfaceElevated
            border.color: themeManager.colors.borderStrong
        }
        contentItem: ColumnLayout {
            spacing: 12
            Label {
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                color: themeManager.colors.muted
                font.pixelSize: 12
                text: qsTr("直接选择已安装的 WSL 发行版目录（例如 Ubuntu 中的项目），或粘贴 \\\\wsl.localhost\\Distro\\... / Linux 路径，分支雷达将直接在 WSL 内运行 Git 扫描。")
            }
            Flow {
                visible: page.wslDistros.length > 0
                Layout.fillWidth: true
                spacing: 8
                Repeater {
                    model: page.wslDistros
                    delegate: MipoButton {
                        required property var modelData
                        implicitHeight: 30
                        iconName: "folder"
                        variant: page.selectedWslDistro === String(modelData.name || "") ? "primary" : "secondary"
                        text: qsTr("浏览 ") + String(modelData.name || "")
                        onClicked: {
                            var d = String(modelData.name || "");
                            page.selectedWslDistro = d;
                            wslRepoDialog.close();
                            page.pickLocalOrWslRepoDir(d);
                        }
                    }
                }
            }
            Label {
                visible: page.wslDistros.length === 0
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                color: themeManager.colors.warning
                font.pixelSize: 12
                text: qsTr("暂未检测到运行中的 WSL 发行版，也可直接在下方输入 \\\\wsl.localhost\\Ubuntu\\... 路径添加。")
            }
            MipoTextField {
                id: manualWslPathField
                Layout.fillWidth: true
                placeholderText: qsTr("例如：\\\\wsl.localhost\\Ubuntu\\home\\dev\\project 或 /home/dev/project")
            }
            RowLayout {
                Layout.fillWidth: true
                Item { Layout.fillWidth: true }
                MipoButton { text: qsTr("取消"); onClicked: wslRepoDialog.close() }
                MipoButton {
                    variant: "primary"
                    text: qsTr("加入雷达")
                    onClicked: {
                        var p = manualWslPathField.text.trim();
                        if (!p) return;
                        page.hostRequested("dev.repos.add", {
                            path: p,
                            wslDistro: page.selectedWslDistro
                        });
                        manualWslPathField.text = "";
                        wslRepoDialog.close();
                    }
                }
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
                    Label { text: qsTr("需求分支雷达"); color: themeManager.colors.text; font.pixelSize: 24; font.bold: true }
                    MipoBadge {
                        text: page.scanning
                            ? qsTr("正在扫描 Git 分支…")
                            : (qsTr("待合并 ") + Number(((page.scanData && page.scanData.totals) || ({})).unmerged || 0) + qsTr(" 个"))
                        tone: Number(((page.scanData && page.scanData.totals) || ({})).unmerged || 0) > 0 ? "warning" : "success"
                    }
                }
                Label {
                    text: qsTr("自动追踪全仓未合并分支与多环境基线状态（如 test / main），支持需求命名绑定、无感冲突预检与一键安全合并")
                    color: themeManager.colors.muted
                    font.pixelSize: 12
                    elide: Text.ElideRight
                    Layout.fillWidth: true
                }
            }
            MipoButton {
                iconName: "search"
                text: qsTr("自动发现仓库")
                onClicked: {
                    page.hostRequested("dev.repos.discover", {});
                    discoverDialog.open();
                }
            }
            MipoButton {
                iconName: "plus"
                variant: "primary"
                text: qsTr("添加 Git 仓库")
                onClicked: page.pickLocalOrWslRepoDir("")
            }
            MipoButton {
                objectName: "addWslRepoButton"
                visible: page.isWindowsPlatform || page.wslDistros.length > 0
                iconName: "folder"
                text: qsTr("添加 WSL 仓库")
                onClicked: {
                    page.refreshWslDistros();
                    wslRepoDialog.open();
                }
            }
            MipoButton {
                iconName: "sync"
                text: qsTr("刷新扫描")
                onClicked: page.refreshAll()
            }
        }

        // Undo Banner (after safe merge)
        Rectangle {
            visible: page.lastMergeUndo !== null
            Layout.fillWidth: true
            implicitHeight: 46
            radius: 12
            color: themeManager.colors.successSurface
            border.color: themeManager.colors.successBorder
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 14
                anchors.rightMargin: 14
                spacing: 10
                Icon { name: "checkbox"; size: 16; color: themeManager.colors.success }
                Label {
                    Layout.fillWidth: true
                    color: themeManager.colors.text
                    font.pixelSize: 12
                    elide: Text.ElideRight
                    text: page.lastMergeUndo
                        ? (qsTr("已安全合并 ") + String(page.lastMergeUndo.sourceBranch || "") + " → "
                            + String(page.lastMergeUndo.targetBranch || "")
                            + (page.lastMergeUndo.deletedBranch ? qsTr("（并已清理源分支）") : ""))
                        : ""
                }
                MipoButton {
                    implicitHeight: 30
                    text: qsTr("撤销本次合并 (Undo)")
                    onClicked: {
                        if (!page.lastMergeUndo) return;
                        page.hostRequested("dev.branches.undo_merge", page.lastMergeUndo);
                    }
                }
                MipoButton {
                    flat: true
                    text: "×"
                    implicitWidth: 28
                    implicitHeight: 28
                    onClicked: page.lastMergeUndo = null
                }
            }
        }

        // Scan Error Banner (surfaces WSL / Git failures instead of silent 0 branches)
        Rectangle {
            readonly property var scanErrs: (page.scanData && page.scanData.scanErrors) ? page.scanData.scanErrors : []
            visible: scanErrs.length > 0
            Layout.fillWidth: true
            implicitHeight: scanErrLbl.implicitHeight + 18
            radius: 12
            color: themeManager.colors.dangerSurface
            border.color: themeManager.colors.dangerBorder
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 14
                anchors.rightMargin: 14
                spacing: 10
                Icon { name: "warning"; size: 16; color: themeManager.colors.dangerText }
                Label {
                    id: scanErrLbl
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    color: themeManager.colors.dangerText
                    font.pixelSize: 12
                    text: {
                        var list = (page.scanData && page.scanData.scanErrors) ? page.scanData.scanErrors : [];
                        if (list.length === 0) return "";
                        var first = list[0] || ({});
                        return qsTr("仓库扫描失败：") + String(first.repoName || first.repoPath || "")
                            + (first.error ? (" — " + String(first.error)) : "");
                    }
                }
            }
        }

        // Repo Selector + KPI Strip
        MipoCard {
            Layout.fillWidth: true
            implicitHeight: repoBarCol.implicitHeight + 24

            ColumnLayout {
                id: repoBarCol
                anchors.fill: parent
                anchors.margins: 12
                spacing: 10

                // Header + Selected Repo Summary + Actions
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8

                    Label { text: qsTr("已纳管仓库："); color: themeManager.colors.muted; font.pixelSize: 12 }

                    MipoBadge {
                        text: String(page.repos.length)
                        tone: "neutral"
                        compact: true
                    }

                    Rectangle {
                        readonly property var activeRec: page.currentRepoRecord()
                        visible: activeRec !== null
                        Layout.fillWidth: true
                        Layout.maximumWidth: 420
                        implicitHeight: 26
                        radius: 6
                        color: themeManager.colors.surfaceRaised
                        border.color: themeManager.colors.borderSubtle
                        Label {
                            anchors.fill: parent
                            anchors.leftMargin: 8
                            anchors.rightMargin: 8
                            verticalAlignment: Text.AlignVCenter
                            elide: Text.ElideMiddle
                            color: themeManager.colors.textSecondary
                            font.pixelSize: 11
                            text: {
                                var rec = parent.activeRec;
                                if (!rec) return "";
                                return (rec.wslDistro ? ("WSL · " + String(rec.wslDistro) + " · ") : "")
                                    + String(rec.linuxPath || rec.path || "");
                            }
                        }
                        HoverHandler { id: activeRepoSummaryHover }
                        ToolTip.visible: activeRepoSummaryHover.hovered && parent.activeRec !== null
                        ToolTip.text: page.repoTooltipText(parent.activeRec)
                        ToolTip.delay: 300
                    }

                    Item {
                        visible: page.currentRepoRecord() === null
                        Layout.fillWidth: true
                    }

                    MipoButton {
                        visible: page.currentRepoRecord() !== null
                        implicitHeight: 30
                        iconName: "target"
                        text: qsTr("目标基线")
                        onClicked: page.openTargetConfig(page.currentRepoRecord())
                    }
                    MipoButton {
                        visible: page.currentRepoRecord() !== null
                        implicitHeight: 30
                        iconName: "trash"
                        text: qsTr("移除仓库")
                        onClicked: {
                            var rec = page.currentRepoRecord();
                            if (rec) page.hostRequested("dev.repos.remove", {id: rec.id});
                        }
                    }
                    MipoButton {
                        implicitHeight: 30
                        iconName: "reader"
                        text: qsTr("复制待合并清单")
                        onClicked: page.copyUnmergedChecklist()
                    }
                    MipoButton {
                        implicitHeight: 30
                        iconName: "chart"
                        text: qsTr("查看开发汇总")
                        onClicked: page.openSummaryRequested(page.selectedRepoPath)
                    }
                }

                // Multi-line Wrapping Repo Chips (zero half-cut scrolling clip)
                Flow {
                    id: repoChipsFlow
                    objectName: "devRadarRepoChipsFlow"
                    Layout.fillWidth: true
                    spacing: 6

                    MipoButton {
                        implicitHeight: 28
                        leftPadding: 10
                        rightPadding: 10
                        text: qsTr("全部仓库 (") + page.repos.length + ")"
                        variant: page.selectedRepoPath === "" ? "primary" : "secondary"
                        onClicked: page.selectRepo("")
                    }
                    Repeater {
                        model: (page.reposExpanded || page.repos.length <= 10)
                            ? page.repos
                            : page.repos.slice(0, 10)
                        delegate: MipoButton {
                            id: repoChipBtn
                            required property var modelData
                            readonly property string repoPathStr: String(modelData.path || "")
                            readonly property bool isSelected: page.selectedRepoPath === repoPathStr
                            readonly property string scanErr: page.repoScanErrorText(repoPathStr)
                            readonly property int unmergedNum: page.repoUnmergedCount(repoPathStr)
                            implicitHeight: 28
                            leftPadding: 10
                            rightPadding: 10
                            variant: isSelected ? "primary" : "secondary"
                            Accessible.name: String(modelData.name || "")
                            onClicked: page.selectRepo(repoPathStr)
                            contentItem: RowLayout {
                                spacing: 5
                                Rectangle {
                                    visible: repoChipBtn.scanErr.length > 0 || repoChipBtn.unmergedNum > 0
                                    Layout.preferredWidth: 6
                                    Layout.preferredHeight: 6
                                    radius: 3
                                    color: repoChipBtn.scanErr.length > 0
                                        ? (repoChipBtn.isSelected ? "#FFFFFF" : themeManager.colors.danger)
                                        : (repoChipBtn.isSelected ? "#FFFFFF" : themeManager.colors.warning)
                                }
                                Label {
                                    text: String(modelData.name || "")
                                    color: repoChipBtn.isSelected ? "#FFFFFF" : themeManager.colors.text
                                    font.pixelSize: 12
                                    font.weight: repoChipBtn.isSelected ? Font.DemiBold : Font.Medium
                                    elide: Text.ElideRight
                                    Layout.maximumWidth: 170
                                }
                                Rectangle {
                                    visible: Boolean(modelData.isWsl || modelData.wslDistro)
                                    implicitWidth: wslTagLbl.implicitWidth + 8
                                    implicitHeight: 16
                                    radius: 4
                                    color: repoChipBtn.isSelected
                                        ? Qt.rgba(1, 1, 1, 0.22)
                                        : themeManager.colors.accentSurface
                                    border.color: repoChipBtn.isSelected
                                        ? Qt.rgba(1, 1, 1, 0.35)
                                        : themeManager.colors.accentBorder
                                    border.width: 1
                                    Label {
                                        id: wslTagLbl
                                        anchors.centerIn: parent
                                        text: "WSL"
                                        font.pixelSize: 9
                                        font.bold: true
                                        color: repoChipBtn.isSelected ? "#FFFFFF" : themeManager.colors.accentText
                                    }
                                }
                                Label {
                                    visible: repoChipBtn.unmergedNum > 0
                                    text: String(repoChipBtn.unmergedNum)
                                    font.pixelSize: 10
                                    font.bold: true
                                    color: repoChipBtn.isSelected ? "#FFFFFF" : themeManager.colors.warning
                                }
                            }
                            ToolTip.visible: hovered
                            ToolTip.text: page.repoTooltipText(modelData)
                            ToolTip.delay: 300
                        }
                    }
                    MipoButton {
                        visible: page.repos.length > 10
                        implicitHeight: 28
                        leftPadding: 10
                        rightPadding: 10
                        variant: "secondary"
                        text: page.reposExpanded
                            ? qsTr("收起")
                            : (qsTr("查看全部 (") + page.repos.length + ")")
                        onClicked: page.reposExpanded = !page.reposExpanded
                    }
                }

                Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

                // Filter & Search Row
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8

                    Repeater {
                        model: [
                            {key: "all", label: qsTr("全部活跃"), count: Number(((page.scanData && page.scanData.totals) || ({})).branches || 0)},
                            {key: "unmerged", label: qsTr("待合并"), count: Number(((page.scanData && page.scanData.totals) || ({})).unmerged || 0)},
                            {key: "dirty", label: qsTr("未提交改动"), count: Number(((page.scanData && page.scanData.totals) || ({})).dirty || 0)},
                            {key: "merged", label: qsTr("已合入"), count: Number(((page.scanData && page.scanData.totals) || ({})).merged || 0)},
                            {key: "ignored", label: qsTr("已忽略"), count: -1}
                        ]
                        delegate: MipoButton {
                            required property var modelData
                            implicitHeight: 28
                            variant: page.filterCategory === modelData.key ? "primary" : "secondary"
                            text: modelData.count >= 0 ? (modelData.label + " · " + modelData.count) : modelData.label
                            onClicked: page.filterCategory = modelData.key
                        }
                    }

                    MipoBadge {
                        visible: Number(((page.scanData && page.scanData.totals) || ({})).stale || 0) > 0
                        tone: "danger"
                        text: qsTr("遗忘预警 ") + Number(((page.scanData && page.scanData.totals) || ({})).stale || 0) + qsTr(" 个（超3天未合）")
                    }

                    Item { Layout.fillWidth: true }

                    MipoTextField {
                        Layout.preferredWidth: 236
                        iconName: "search"
                        clearable: true
                        placeholderText: qsTr("搜索需求名、分支名或提交…")
                        text: page.searchQuery
                        onTextEdited: page.searchQuery = text
                        onCleared: page.searchQuery = ""
                    }
                }
            }
        }

        // Branch Radar List Card
        MipoCard {
            Layout.fillWidth: true
            Layout.fillHeight: true

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: 14
                spacing: 10

                // Empty State when no repos registered
                Item {
                    visible: page.repos.length === 0
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    ColumnLayout {
                        anchors.centerIn: parent
                        width: Math.min(480, parent.width - 32)
                        spacing: 12
                        Icon { Layout.alignment: Qt.AlignHCenter; name: "target"; size: 36; color: themeManager.colors.accent }
                        Label {
                            Layout.fillWidth: true
                            horizontalAlignment: Text.AlignHCenter
                            color: themeManager.colors.text
                            font.pixelSize: 16
                            font.bold: true
                            text: qsTr("尚未纳管本地 Git 仓库")
                        }
                        Label {
                            Layout.fillWidth: true
                            horizontalAlignment: Text.AlignHCenter
                            wrapMode: Text.WordWrap
                            color: themeManager.colors.muted
                            font.pixelSize: 12
                            text: qsTr("添加你的本地代码仓库后，MIPO 将自动扫描全部未合并需求分支、标注多基线（如 test / main）合并状态、提前预检冲突并自动汇总每天写了什么。")
                        }
                        RowLayout {
                            Layout.alignment: Qt.AlignHCenter
                            spacing: 10
                            MipoButton {
                                variant: "primary"
                                iconName: "search"
                                text: qsTr("一键自动发现本机仓库")
                                onClicked: {
                                    page.hostRequested("dev.repos.discover", {});
                                    discoverDialog.open();
                                }
                            }
                            MipoButton {
                                objectName: "emptyManualPickRepoButton"
                                iconName: "folder"
                                text: qsTr("手动选择仓库目录")
                                onClicked: page.pickLocalOrWslRepoDir("")
                            }
                            MipoButton {
                                visible: page.isWindowsPlatform || page.wslDistros.length > 0
                                iconName: "folder"
                                text: qsTr("添加 WSL 仓库")
                                onClicked: {
                                    page.refreshWslDistros();
                                    wslRepoDialog.open();
                                }
                            }
                        }
                    }
                }

                ListView {
                    id: branchListView
                    visible: page.repos.length > 0
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    clip: true
                    spacing: 10
                    model: page.filteredBranches()
                    delegate: Rectangle {
                        id: branchCard
                        required property var modelData
                        readonly property string itemKey: page.branchKey(modelData)
                        readonly property bool expanded: page.expandedKey === itemKey
                        readonly property var detail: page.detailByKey[itemKey] || null
                        width: ListView.view.width
                        implicitHeight: cardCol.implicitHeight + 24
                        radius: 12
                        color: expanded ? themeManager.colors.surfaceElevated : themeManager.colors.surfaceRaised
                        border.color: modelData.staleWarning
                            ? themeManager.colors.dangerBorder
                            : (modelData.category === "unmerged"
                                ? themeManager.colors.warningBorder
                                : (expanded ? themeManager.colors.accentBorder : themeManager.colors.border))

                        ColumnLayout {
                            id: cardCol
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.top: parent.top
                            anchors.margins: 12
                            spacing: 8

                            // Top Row: Requirement Title + Branch + Multi-Target Pills
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 8

                                MipoBadge {
                                    text: page.categoryLabel(String(modelData.category || ""))
                                    tone: page.categoryTone(String(modelData.category || ""))
                                }

                                MipoBadge {
                                    visible: modelData.staleWarning === true
                                    tone: "danger"
                                    text: qsTr("悬置 ") + Number(modelData.staleDays || 0) + qsTr(" 天")
                                }

                                Label {
                                    Layout.fillWidth: true
                                    text: String(modelData.requirementTitle || modelData.branch || "")
                                    color: themeManager.colors.text
                                    font.pixelSize: 14
                                    font.bold: true
                                    elide: Text.ElideRight
                                }

                                // Multi-target merge status pills (e.g. test vs main)
                                Repeater {
                                    model: modelData.targetStatuses || []
                                    delegate: MipoBadge {
                                        required property var modelData
                                        visible: modelData.isSelf !== true
                                        tone: modelData.merged === true
                                            ? "success"
                                            : (modelData.conflictStatus === "conflict" ? "danger" : "warning")
                                        text: modelData.merged === true
                                            ? ("✓ " + String(modelData.target || ""))
                                            : (qsTr("待合 ") + String(modelData.target || "") + " (+" + Number(modelData.unmergedCommits || 0) + ")"
                                                + (modelData.conflictStatus === "conflict" ? (" · " + qsTr("冲突")) : ""))
                                    }
                                }
                            }

                            // Second Row: Branch name + Metadata + Stats
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 8

                                Rectangle {
                                    height: 24
                                    width: branchCodeLbl.implicitWidth + 14
                                    radius: 6
                                    color: themeManager.colors.input
                                    border.color: themeManager.colors.border
                                    Label {
                                        id: branchCodeLbl
                                        anchors.centerIn: parent
                                        text: String(modelData.branch || "")
                                        color: themeManager.colors.accentText
                                        font.pixelSize: 11
                                        font.family: "monospace"
                                    }
                                    MouseArea {
                                        anchors.fill: parent
                                        cursorShape: Qt.PointingHandCursor
                                        onClicked: page.copyText(String(modelData.branch || ""), qsTr("已复制分支名：") + String(modelData.branch || ""))
                                    }
                                }

                                MipoBadge { text: String(modelData.repoName || ""); tone: "neutral" }
                                MipoBadge { visible: modelData.isCurrent === true; text: qsTr("当前检出"); tone: "accent" }
                                MipoBadge { visible: Number(modelData.dirtyCount || 0) > 0; text: qsTr("未提交 ") + Number(modelData.dirtyCount || 0); tone: "warning" }
                                MipoBadge { visible: String(modelData.taskId || "").length > 0; text: qsTr("已关联任务"); tone: "purple" }

                                Label {
                                    visible: Number(modelData.filesChanged || 0) > 0
                                    text: Number(modelData.filesChanged || 0) + qsTr(" 文件 · +")
                                        + Number(modelData.additions || 0) + " / -" + Number(modelData.deletions || 0)
                                    color: themeManager.colors.textSecondary
                                    font.pixelSize: 11
                                }

                                Item { Layout.fillWidth: true }

                                Label {
                                    text: String(modelData.author || "") + " · " + page.formatRelativeTime(modelData.lastCommitAtMs)
                                    color: themeManager.colors.muted
                                    font.pixelSize: 11
                                }
                            }

                            // Optional Note / Latest Commit Subtitle
                            Label {
                                visible: String(modelData.note || modelData.lastSubject || "").length > 0
                                Layout.fillWidth: true
                                color: themeManager.colors.muted
                                font.pixelSize: 11
                                elide: Text.ElideRight
                                text: String(modelData.note || "").length > 0
                                    ? (qsTr("备注：") + String(modelData.note))
                                    : (qsTr("最新提交：") + String(modelData.head || "") + " " + String(modelData.lastSubject || ""))
                            }

                            // Action Row
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 8

                                MipoButton {
                                    implicitHeight: 28
                                    text: qsTr("编辑需求名")
                                    onClicked: page.openEditBinding(modelData)
                                }
                                MipoButton {
                                    implicitHeight: 28
                                    text: qsTr("复制分支名")
                                    onClicked: page.copyText(String(modelData.branch || ""), qsTr("已复制分支名：") + String(modelData.branch || ""))
                                }
                                MipoButton {
                                    implicitHeight: 28
                                    text: branchCard.expanded ? qsTr("收起改动详情") : qsTr("查看写了什么 / Diff")
                                    onClicked: page.toggleExpand(modelData)
                                }

                                Item { Layout.fillWidth: true }

                                MipoButton {
                                    visible: modelData.category === "unmerged"
                                    implicitHeight: 28
                                    variant: "primary"
                                    text: qsTr("安全合并…")
                                    onClicked: page.openMergeDialog(modelData, "")
                                }
                                MipoButton {
                                    visible: modelData.category === "merged" && modelData.isCurrent !== true && modelData.isTarget !== true
                                    implicitHeight: 28
                                    text: qsTr("清理已合分支")
                                    onClicked: page.hostRequested("dev.branches.delete", {
                                        repoPath: modelData.repoPath,
                                        branch: modelData.branch,
                                        force: false
                                    })
                                }
                                MipoButton {
                                    visible: modelData.isTarget !== true
                                    implicitHeight: 28
                                    flat: true
                                    text: modelData.ignored === true ? qsTr("取消忽略") : qsTr("忽略")
                                    onClicked: page.hostRequested("dev.branches.bind", {
                                        repoPath: modelData.repoPath,
                                        branch: modelData.branch,
                                        ignored: modelData.ignored !== true
                                    })
                                }
                            }

                            // Expanded Detail & Diff Preview
                            Rectangle {
                                visible: branchCard.expanded
                                Layout.fillWidth: true
                                implicitHeight: detailCol.implicitHeight + 20
                                radius: 10
                                color: themeManager.colors.input
                                border.color: themeManager.colors.borderSubtle

                                ColumnLayout {
                                    id: detailCol
                                    anchors.left: parent.left
                                    anchors.right: parent.right
                                    anchors.top: parent.top
                                    anchors.margins: 10
                                    spacing: 8

                                    RowLayout {
                                        Layout.fillWidth: true
                                        Label {
                                            text: branchCard.detail
                                                ? (qsTr("相对基线 ") + String(branchCard.detail.targetBranch || "") + qsTr(" 的提交与改动"))
                                                : qsTr("正在读取分支提交与 Diff…")
                                            color: themeManager.colors.text
                                            font.pixelSize: 12
                                            font.bold: true
                                            Layout.fillWidth: true
                                        }
                                        MipoButton {
                                            visible: branchCard.detail !== null
                                            implicitHeight: 26
                                            text: qsTr("复制合并命令")
                                            onClicked: page.copyText(String(branchCard.detail.mergeCommand || ""), qsTr("已复制 Git 合并命令"))
                                        }
                                    }

                                    // Conflict files warning if any
                                    Rectangle {
                                        visible: branchCard.detail !== null && branchCard.detail.conflictStatus === "conflict"
                                        Layout.fillWidth: true
                                        implicitHeight: conflictLbl.implicitHeight + 12
                                        radius: 8
                                        color: themeManager.colors.dangerSurface
                                        border.color: themeManager.colors.dangerBorder
                                        Label {
                                            id: conflictLbl
                                            anchors.fill: parent
                                            anchors.margins: 6
                                            wrapMode: Text.WordWrap
                                            color: themeManager.colors.dangerText
                                            font.pixelSize: 11
                                            text: qsTr("冲突预检提醒：直接合并可能产生冲突 -> ")
                                                + ((branchCard.detail && branchCard.detail.conflictFiles) ? branchCard.detail.conflictFiles.join(", ") : "")
                                        }
                                    }

                                    // Commits list
                                    Repeater {
                                        model: (branchCard.detail && branchCard.detail.commits) ? branchCard.detail.commits.slice(0, 8) : []
                                        delegate: RowLayout {
                                            required property var modelData
                                            Layout.fillWidth: true
                                            spacing: 8
                                            Label { text: String(modelData.shortHash || ""); color: themeManager.colors.accentText; font.pixelSize: 11; font.family: "monospace" }
                                            Label { Layout.fillWidth: true; text: String(modelData.subject || ""); color: themeManager.colors.textSecondary; font.pixelSize: 11; elide: Text.ElideRight }
                                            Label { text: String(modelData.author || ""); color: themeManager.colors.muted; font.pixelSize: 10 }
                                        }
                                    }

                                    // Diff preview box
                                    ScrollView {
                                        visible: branchCard.detail !== null && String(branchCard.detail.diff || "").length > 0
                                        Layout.fillWidth: true
                                        Layout.preferredHeight: 180
                                        clip: true
                                        TextArea {
                                            readOnly: true
                                            wrapMode: TextEdit.NoWrap
                                            font.family: "monospace"
                                            font.pixelSize: 11
                                            color: themeManager.colors.textSecondary
                                            background: Rectangle { color: themeManager.colors.canvas; radius: 6 }
                                            text: branchCard.detail ? String(branchCard.detail.diff || "") : ""
                                        }
                                    }
                                }
                            }
                        }
                    }

                    Label {
                        anchors.centerIn: parent
                        visible: page.repos.length > 0 && page.filteredBranches().length === 0 && !page.scanning
                        color: themeManager.colors.muted
                        font.pixelSize: 13
                        text: qsTr("当前筛选条件下没有匹配的分支")
                    }
                }
            }
        }
    }
}
