import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Dialogs 6.8
import QtQuick.Layouts 6.8
import QtQuick.Effects

Dialog {
    id: syncDialog
    property var mainWindow: null

    property string backupStrategy: "merge"
    property string restoreStrategy: "merge"
    property string importStrategy: "merge"
    property bool confirmBackupOverwrite: false
    property bool confirmRestoreOverwrite: false
    property bool confirmImportOverwrite: false
    property bool detectingNow: false
    property bool testingWebdav: false
    property bool showWebdavConfig: false
    property bool showLocalBackup: false
    property bool webdavFormInitialized: false
    property double lastWebdavTestStamp: 0
    property string activeAction: "" // "" | "merge" | "backup" | "restore"
    property string feedbackTone: "" // "" | "success" | "error"
    property string feedbackText: ""
    property double lastSeenEventAt: 0

    readonly property bool busyAction: activeAction.length > 0 || Boolean(mainWindow && mainWindow.syncingCloud)

    modal: true
    focus: true
    dim: true
    popupType: Qt.platform.os === "osx" ? Popup.Window : Popup.Item
    padding: 0
    width: 632
    implicitWidth: 632
    implicitHeight: Math.min(dialogContentCol.implicitHeight + 36, Math.max(480, (mainWindow ? mainWindow.height : 760) - 64))
    height: implicitHeight
    anchors.centerIn: Overlay.overlay
    closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside

    function cfgSnap() {
        return (mainWindow && mainWindow.hostResults && mainWindow.hostResults["sync.via.config.get"]) || ({});
    }
    function viaCfg() {
        var s = cfgSnap();
        return (s && s.config && typeof s.config === "object") ? s.config : ({});
    }
    function viaItems() {
        var c = viaCfg();
        return (c && c.items && typeof c.items === "object")
            ? c.items
            : ({memory: true, tasks: true, skills: true, agents: true});
    }
    function viaWebdav() {
        var c = viaCfg();
        return (c && c.webdav && typeof c.webdav === "object") ? c.webdav : ({});
    }
    function activeChannel() {
        var ch = String(viaCfg().activeChannel || "cloud");
        return ch === "webdav" ? "webdav" : "cloud";
    }
    function detectInfo() {
        var det = (mainWindow && mainWindow.hostResults && mainWindow.hostResults["sync.via.detect"]) || null;
        if (det && (String(det.channel || "") === activeChannel() || det.ok === false)) return det;
        return ({});
    }
    function webdavTestInfo() {
        return (mainWindow && mainWindow.hostResults && mainWindow.hostResults["sync.via.webdav.test"]) || ({});
    }
    function lastExportInfo() {
        return (mainWindow && mainWindow.hostResults && mainWindow.hostResults["sync.via.export_file"]) || ({});
    }
    function lastImportInfo() {
        return (mainWindow && mainWindow.hostResults && mainWindow.hostResults["sync.via.import_file"]) || ({});
    }
    function isVaultUnlocked() {
        var s = (mainWindow && mainWindow.hostResults && mainWindow.hostResults["sync.status"]) || ({});
        var v = (s && s.vault) || (mainWindow && mainWindow.hostResults && mainWindow.hostResults["vault.status"]) || ({});
        return String(v.state || "unlocked") !== "locked";
    }
    function localFilePath(urlObj) {
        if (!urlObj) return "";
        if (typeof appRegistry !== "undefined" && appRegistry && typeof appRegistry.urlToLocalPath === "function") {
            return appRegistry.urlToLocalPath(urlObj.toString());
        }
        if (typeof urlObj.toLocalFile === "function") return urlObj.toLocalFile();
        return decodeURIComponent(urlObj.toString().replace(/^file:\/\//, ""));
    }
    function syncWebdavInputsFromConfig() {
        var wd = viaWebdav();
        webdavUrlInput.text = String(wd.url || "");
        webdavUserInput.text = String(wd.username || "");
        webdavFileInput.text = String(wd.remoteFile || "mipo-sync-bundle-v1.zip");
        webdavPassInput.text = "";
        webdavFormInitialized = true;
    }
    function localCounts() {
        var det = detectInfo();
        if (det && det.localCounts && typeof det.localCounts === "object") return det.localCounts;
        var s = cfgSnap();
        return (s && s.localCounts && typeof s.localCounts === "object")
            ? s.localCounts
            : ({memory: 0, tasks: 0, skills: 0, agents: 0});
    }
    function channelReady() {
        if (activeChannel() === "webdav") {
            return String(viaWebdav().url || "").trim().length > 0;
        }
        return Boolean(mainWindow && mainWindow.signedIn);
    }
    function anyItemChecked() {
        var it = viaItems();
        return it.memory !== false || it.tasks !== false || it.skills !== false || it.agents !== false;
    }
    function accountGuardActive() {
        var det = detectInfo();
        if (det && det.accountSwitchedGuard === true) return true;
        return cfgSnap().accountSwitchedGuard === true;
    }
    function formatBytes(bytes) {
        var b = Math.max(0, Number(bytes || 0));
        if (b >= 1024 * 1024) return (b / (1024 * 1024)).toFixed(2) + " MB";
        if (b >= 1024) return (b / 1024).toFixed(1) + " KB";
        return Math.round(b) + " B";
    }
    function formatTime(ms) {
        var n = Number(ms || 0);
        if (!isFinite(n) || n <= 0) return qsTr("尚未同步");
        var d = new Date(n);
        function pad(v) { return v < 10 ? ("0" + v) : String(v); }
        return d.getFullYear() + "-" + pad(d.getMonth() + 1) + "-" + pad(d.getDate())
            + " " + pad(d.getHours()) + ":" + pad(d.getMinutes());
    }
    function hintLabel() {
        if (!channelReady()) {
            return activeChannel() === "webdav" ? qsTr("未配置 WebDAV") : qsTr("未登录同步账号");
        }
        if (detectingNow) return qsTr("检测中…");
        if (detectInfo().ok === false) return qsTr("检测失败");
        var h = String(detectInfo().directionHint || "");
        if (h === "in_sync") return qsTr("本地与远端已一致 ✓");
        if (h === "remote_only") return qsTr("远端有可恢复备份");
        if (h === "remote_newer") return qsTr("远端有较新变更");
        if (h === "local_only") return qsTr("仅本地有数据");
        if (h === "local_newer") return qsTr("本地有较新变更");
        if (h === "both_changed") return qsTr("本地与远端均有变动");
        if (h === "not_synced_yet") return qsTr("尚未执行过同步");
        return qsTr("点击检测查看差异");
    }
    function hintTone() {
        if (!channelReady() || detectingNow) return "neutral";
        if (detectInfo().ok === false) return "danger";
        var h = String(detectInfo().directionHint || "");
        if (h === "in_sync") return "success";
        if (h === "remote_only" || h === "remote_newer" || h === "not_synced_yet") return "accent";
        if (h === "local_only" || h === "local_newer" || h === "both_changed") return "warning";
        return "neutral";
    }
    function remoteSummaryText() {
        if (!channelReady()) {
            return activeChannel() === "webdav"
                ? qsTr("请在下方填写 WebDAV 地址与凭据并保存，即可独立使用 WebDAV 同步（无需登录官方账号）。")
                : qsTr("请先登录官方账号后再同步云端数据，或切换到 WebDAV 通道。");
        }
        var det = detectInfo();
        if (!det || det.checkedAt === undefined) {
            return qsTr("正在检测远端同步状态…");
        }
        if (det.ok === false) {
            return qsTr("检测失败：") + String(det.error || qsTr("请检查网络连接或通道配置"));
        }
        if (activeChannel() === "webdav") {
            if (det.remoteAvailable === true) {
                var lm = String(det.remoteLastModified || "").trim();
                return qsTr("WebDAV 已有同步包（") + formatBytes(det.remoteSizeBytes)
                    + (lm.length > 0 ? (" · " + lm) : "") + "）";
            }
            return qsTr("WebDAV 目标路径尚无备份文件，可直接执行「备份到云端」或「双向合并」。");
        }
        if (det.remoteHasBundle === true) {
            return qsTr("云端同步包 v") + Number(det.remoteBundleVersion || 1)
                + "（" + formatBytes(det.remoteSizeBytes) + "）"
                + (Number(det.remoteUpdatedAt || 0) > 0 ? (qsTr(" · 更新于 ") + formatTime(det.remoteUpdatedAt)) : "");
        }
        if (Number(det.remoteMemoryCount || 0) > 0) {
            return qsTr("检测到云端历史记忆 ") + Number(det.remoteMemoryCount || 0)
                + qsTr(" 条（执行「双向合并」或「从云端恢复」将自动迁移兼容）");
        }
        return qsTr("当前账号云端尚无同步备份，可执行「备份到云端」上传本地数据。");
    }
    function lastSyncTimeMs() {
        var det = detectInfo();
        if (det && Number(det.lastSyncedAt || 0) > 0) return Number(det.lastSyncedAt);
        var s = cfgSnap();
        var st = activeChannel() === "webdav" ? (s && s.webdavState) : (s && s.cloudState);
        return Number((st && st.lastSyncedAt) || 0);
    }
    function busyActionMessage() {
        if (activeAction === "merge") return qsTr("正在执行双向合并同步，数据较多时可能需要数十秒，请稍候…");
        if (activeAction === "backup") return qsTr("正在打包并上传备份到远端，请稍候…");
        if (activeAction === "restore") return qsTr("正在从远端下载同步包并恢复到本地，请稍候…");
        return qsTr("正在执行同步操作，请稍候…");
    }

    function runDetect(channelOverride) {
        if (!mainWindow) return;
        var ch = channelOverride || activeChannel();
        if (ch === "cloud" && !mainWindow.signedIn) return;
        if (ch === "webdav" && String(viaWebdav().url || "").trim().length === 0) return;
        detectingNow = true;
        mainWindow.call("sync.via.detect", {channel: ch});
    }
    function startAction(actionKind, method, params) {
        if (!mainWindow || busyAction) return;
        confirmBackupOverwrite = false;
        confirmRestoreOverwrite = false;
        feedbackTone = "";
        feedbackText = "";
        activeAction = actionKind;
        mainWindow.syncingCloud = true;
        mainWindow.call(method, params);
    }
    function openDialog() {
        confirmBackupOverwrite = false;
        confirmRestoreOverwrite = false;
        confirmImportOverwrite = false;
        activeAction = "";
        feedbackTone = "";
        feedbackText = "";
        testingWebdav = false;
        webdavFormInitialized = false;
        showWebdavConfig = activeChannel() === "webdav" && !channelReady();
        var curEv = mainWindow && mainWindow.hostResults && mainWindow.hostResults["sync.via.lastEvent"];
        if (curEv && Number(curEv.at || 0) > 0) lastSeenEventAt = Number(curEv.at);
        open();
        if (!mainWindow) return;
        if (mainWindow.hostResults && mainWindow.hostResults["sync.via.config.get"]) {
            syncWebdavInputsFromConfig();
        }
        mainWindow.call("sync.via.config.get", {});
        runDetect(activeChannel());
    }
    function updateConfig(patch) {
        if (!mainWindow) return;
        mainWindow.call("sync.via.config.set", patch);
    }
    function toggleItem(key, checkedVal) {
        var it = viaItems();
        var next = {
            memory: it.memory !== false,
            tasks: it.tasks !== false,
            skills: it.skills !== false,
            agents: it.agents !== false
        };
        next[key] = checkedVal === true;
        updateConfig({items: next});
    }
    function currentItemsPayload() {
        var it = viaItems();
        return {
            memory: it.memory !== false,
            tasks: it.tasks !== false,
            skills: it.skills !== false,
            agents: it.agents !== false
        };
    }

    Connections {
        target: syncDialog.mainWindow
        function onHostResultsChanged() {
            if (!syncDialog.mainWindow) return;
            if (syncDialog.detectingNow
                && syncDialog.mainWindow.lastHostMethod === "sync.via.detect") {
                syncDialog.detectingNow = false;
            }
            var wt = syncDialog.mainWindow.hostResults && syncDialog.mainWindow.hostResults["sync.via.webdav.test"];
            if (wt && Number(wt.testedAt || 0) !== syncDialog.lastWebdavTestStamp) {
                syncDialog.lastWebdavTestStamp = Number(wt.testedAt || 0);
                syncDialog.testingWebdav = false;
            }
            if (!syncDialog.webdavFormInitialized
                && syncDialog.mainWindow.hostResults
                && syncDialog.mainWindow.hostResults["sync.via.config.get"]) {
                syncDialog.syncWebdavInputsFromConfig();
            }
            var ev = syncDialog.mainWindow.hostResults && syncDialog.mainWindow.hostResults["sync.via.lastEvent"];
            if (ev && Number(ev.at || 0) > syncDialog.lastSeenEventAt) {
                syncDialog.lastSeenEventAt = Number(ev.at);
                var m = String(ev.method || "");
                if (m === "sync.via.merge"
                    || m === "sync.via.backup"
                    || m === "sync.via.restore"
                    || m === "sync.via.export_file"
                    || m === "sync.via.import_file"
                    || m === "sync.trigger") {
                    syncDialog.activeAction = "";
                    syncDialog.feedbackTone = ev.ok === true ? "success" : "error";
                    syncDialog.feedbackText = String(ev.message || "");
                } else if (m === "sync.via.detect" && ev.ok === false) {
                    syncDialog.detectingNow = false;
                } else if (m === "sync.via.webdav.test" && ev.ok === false) {
                    syncDialog.testingWebdav = false;
                }
            }
        }
        function onSyncingCloudChanged() {
            if (syncDialog.mainWindow && !syncDialog.mainWindow.syncingCloud && syncDialog.activeAction.length > 0) {
                syncDialog.activeAction = "";
            }
        }
    }

    FileDialog {
        id: exportBundleDialog
        title: qsTr("导出本地数据备份")
        fileMode: FileDialog.SaveFile
        nameFilters: [qsTr("ZIP 压缩备份 (*.zip)"), qsTr("JSON 明文备份 (*.json)")]
        onAccepted: {
            var localPath = syncDialog.localFilePath(selectedFile);
            if (localPath && localPath.length > 0 && syncDialog.mainWindow) {
                var fmt = localPath.toLowerCase().endsWith(".json") ? "json" : "zip";
                syncDialog.mainWindow.call("sync.via.export_file", {
                    path: localPath,
                    format: fmt,
                    items: syncDialog.currentItemsPayload()
                });
            }
        }
    }

    FileDialog {
        id: importBundleDialog
        title: qsTr("选择本地数据备份文件")
        fileMode: FileDialog.OpenFile
        nameFilters: [qsTr("MIPO 备份文件 (*.zip *.json)"), qsTr("所有文件 (*)")]
        onAccepted: {
            var localPath = syncDialog.localFilePath(selectedFile);
            if (localPath && localPath.length > 0 && syncDialog.mainWindow) {
                syncDialog.confirmImportOverwrite = false;
                syncDialog.mainWindow.call("sync.via.import_file", {
                    path: localPath,
                    strategy: syncDialog.importStrategy,
                    items: syncDialog.currentItemsPayload()
                });
            }
        }
    }

    onClosed: {
        confirmBackupOverwrite = false;
        confirmRestoreOverwrite = false;
        confirmImportOverwrite = false;
        detectingNow = false;
        testingWebdav = false;
        if (!(mainWindow && mainWindow.syncingCloud)) {
            activeAction = "";
        }
    }

    background: Rectangle {
        radius: 16
        color: themeManager.colors.surfaceElevated
        border.color: themeManager.colors.borderStrong
        border.width: 1
        layer.enabled: true
        layer.effect: MultiEffect {
            shadowEnabled: true
            shadowColor: themeManager.colors.shadow
            shadowBlur: 0.55
            shadowVerticalOffset: 12
        }
    }

    contentItem: Flickable {
        id: dialogFlick
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        contentWidth: width
        contentHeight: dialogContentCol.implicitHeight + 36
        ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }

        ColumnLayout {
            id: dialogContentCol
            x: 22
            y: 18
            width: Math.max(360, dialogFlick.width - 44)
            spacing: 12

            // Header
            RowLayout {
                Layout.fillWidth: true
                spacing: 12
                Rectangle {
                    Layout.preferredWidth: 38; Layout.preferredHeight: 38; radius: 11
                    color: themeManager.colors.accentSurface
                    border.color: themeManager.colors.accentBorder
                    Icon { anchors.centerIn: parent; name: "sync"; size: 18; color: themeManager.colors.accent }
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2
                    Label {
                        text: qsTr("数据同步与备份")
                        color: themeManager.colors.text
                        font.pixelSize: 16
                        font.bold: true
                    }
                    Label {
                        text: qsTr("本地工作空间为主；手动掌控同步方向，默认自动检测差异但不静默覆盖数据。")
                        color: themeManager.colors.muted
                        font.pixelSize: 11
                        wrapMode: Text.WordWrap
                        Layout.fillWidth: true
                    }
                }
                MipoButton {
                    implicitWidth: 30; implicitHeight: 30
                    leftPadding: 0; rightPadding: 0; topPadding: 0; bottomPadding: 0
                    cornerRadius: 15
                    flat: true
                    text: "×"
                    font.pixelSize: 16
                    onClicked: syncDialog.close()
                }
            }

            // Segmented Channel Selector
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: 42
                radius: 12
                color: themeManager.colors.surfaceMuted
                border.color: themeManager.colors.borderSubtle
                RowLayout {
                    anchors.fill: parent
                    anchors.margins: 4
                    spacing: 6
                    MipoButton {
                        Layout.fillWidth: true
                        implicitHeight: 34
                        cornerRadius: 9
                        iconName: "user"
                        variant: syncDialog.activeChannel() === "cloud" ? "primary" : ""
                        flat: syncDialog.activeChannel() !== "cloud"
                        text: (syncDialog.mainWindow && syncDialog.mainWindow.signedIn)
                            ? (qsTr("官方账号云同步 · ") + String(syncDialog.mainWindow.email || syncDialog.mainWindow.displayName || syncDialog.mainWindow.username || qsTr("已登录")))
                            : qsTr("官方账号云同步（未登录）")
                        onClicked: {
                            syncDialog.confirmBackupOverwrite = false;
                            syncDialog.confirmRestoreOverwrite = false;
                            syncDialog.feedbackTone = "";
                            syncDialog.feedbackText = "";
                            syncDialog.showWebdavConfig = false;
                            syncDialog.updateConfig({activeChannel: "cloud"});
                            syncDialog.runDetect("cloud");
                        }
                    }
                    MipoButton {
                        Layout.preferredWidth: 184
                        implicitHeight: 34
                        cornerRadius: 9
                        iconName: "globe"
                        variant: syncDialog.activeChannel() === "webdav" ? "primary" : ""
                        flat: syncDialog.activeChannel() !== "webdav"
                        text: String(syncDialog.viaWebdav().url || "").trim().length > 0
                            ? qsTr("WebDAV（已配置）")
                            : qsTr("WebDAV（未配置）")
                        onClicked: {
                            syncDialog.confirmBackupOverwrite = false;
                            syncDialog.confirmRestoreOverwrite = false;
                            syncDialog.feedbackTone = "";
                            syncDialog.feedbackText = "";
                            syncDialog.syncWebdavInputsFromConfig();
                            syncDialog.showWebdavConfig = String(syncDialog.viaWebdav().url || "").trim().length === 0;
                            syncDialog.updateConfig({activeChannel: "webdav"});
                            syncDialog.runDetect("webdav");
                        }
                    }
                }
            }

            // Live Progress / Success / Error Feedback Banner (never hidden behind modal)
            Rectangle {
                visible: syncDialog.busyAction || syncDialog.feedbackText.length > 0
                Layout.fillWidth: true
                implicitHeight: feedbackRow.implicitHeight + 16
                radius: 10
                color: syncDialog.busyAction
                    ? themeManager.colors.infoSurface
                    : (syncDialog.feedbackTone === "success"
                        ? themeManager.colors.successSurface
                        : themeManager.colors.dangerSurface)
                border.color: syncDialog.busyAction
                    ? themeManager.colors.infoBorder
                    : (syncDialog.feedbackTone === "success"
                        ? themeManager.colors.successBorder
                        : themeManager.colors.dangerBorder)
                RowLayout {
                    id: feedbackRow
                    anchors.fill: parent
                    anchors.margins: 10
                    spacing: 10
                    MipoLoadingIndicator {
                        visible: syncDialog.busyAction
                        active: syncDialog.busyAction
                        orbSize: 18
                        Layout.preferredWidth: visible ? 18 : 0
                        Layout.preferredHeight: 18
                    }
                    Icon {
                        visible: !syncDialog.busyAction
                        name: syncDialog.feedbackTone === "success" ? "checkbox" : "warning"
                        size: 16
                        color: syncDialog.feedbackTone === "success"
                            ? themeManager.colors.success
                            : themeManager.colors.dangerText
                    }
                    Label {
                        Layout.fillWidth: true
                        wrapMode: Text.WordWrap
                        font.pixelSize: 12
                        font.weight: Font.Medium
                        color: syncDialog.busyAction
                            ? themeManager.colors.info
                            : (syncDialog.feedbackTone === "success"
                                ? themeManager.colors.success
                                : themeManager.colors.dangerText)
                        text: syncDialog.busyAction ? syncDialog.busyActionMessage() : syncDialog.feedbackText
                    }
                    MipoButton {
                        visible: !syncDialog.busyAction && syncDialog.feedbackText.length > 0
                        implicitWidth: 24; implicitHeight: 24
                        leftPadding: 0; rightPadding: 0; topPadding: 0; bottomPadding: 0
                        flat: true
                        text: "×"
                        font.pixelSize: 13
                        onClicked: { syncDialog.feedbackText = ""; syncDialog.feedbackTone = ""; }
                    }
                }
            }

            // Cross-Account Guardrail Warning
            Rectangle {
                visible: syncDialog.accountGuardActive() && syncDialog.activeChannel() === "cloud"
                Layout.fillWidth: true
                implicitHeight: guardCol.implicitHeight + 16
                radius: 10
                color: themeManager.colors.warningSurface
                border.color: themeManager.colors.warningBorder
                ColumnLayout {
                    id: guardCol
                    anchors.fill: parent
                    anchors.margins: 10
                    spacing: 6
                    Label {
                        text: qsTr("检测到已切换同步账号，已暂停自动后台同步以防跨账号串号。请手动选择下方操作，或确认将自动同步绑定到当前账号。")
                        color: themeManager.colors.warning
                        font.pixelSize: 11
                        wrapMode: Text.WordWrap
                        Layout.fillWidth: true
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        Item { Layout.fillWidth: true }
                        MipoButton {
                            implicitHeight: 26
                            font.pixelSize: 11
                            text: qsTr("绑定当前账号")
                            onClicked: syncDialog.updateConfig({rebindCurrentAccount: true})
                        }
                    }
                }
            }

            // Detection Status Panel
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: detectCol.implicitHeight + 22
                radius: 12
                color: themeManager.colors.surfaceRaised
                border.color: themeManager.colors.borderSubtle
                ColumnLayout {
                    id: detectCol
                    anchors.fill: parent
                    anchors.margins: 12
                    spacing: 8
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        MipoBadge {
                            text: syncDialog.hintLabel()
                            tone: syncDialog.hintTone()
                            dot: true
                            compact: true
                        }
                        Item { Layout.fillWidth: true }
                        Label {
                            text: qsTr("上次同步：") + syncDialog.formatTime(syncDialog.lastSyncTimeMs())
                            color: themeManager.colors.faint
                            font.pixelSize: 11
                        }
                        MipoButton {
                            visible: syncDialog.activeChannel() === "webdav" && syncDialog.channelReady()
                            implicitHeight: 28
                            leftPadding: 10; rightPadding: 10
                            font.pixelSize: 11
                            flat: !syncDialog.showWebdavConfig
                            highlighted: syncDialog.showWebdavConfig
                            text: syncDialog.showWebdavConfig ? qsTr("收起") : qsTr("去配置 WebDAV")
                            onClicked: {
                                if (!syncDialog.showWebdavConfig) syncDialog.syncWebdavInputsFromConfig();
                                syncDialog.showWebdavConfig = !syncDialog.showWebdavConfig;
                            }
                        }
                        MipoButton {
                            visible: syncDialog.channelReady()
                            implicitHeight: 28
                            leftPadding: 10; rightPadding: 10
                            font.pixelSize: 11
                            iconName: "sync"
                            iconSize: 13
                            loading: syncDialog.detectingNow
                            enabled: !syncDialog.detectingNow && !syncDialog.busyAction
                            text: qsTr("重新检测")
                            onClicked: syncDialog.runDetect(syncDialog.activeChannel())
                        }
                        MipoButton {
                            visible: !syncDialog.channelReady()
                            implicitHeight: 28
                            leftPadding: 12; rightPadding: 12
                            font.pixelSize: 11
                            variant: "primary"
                            text: syncDialog.activeChannel() === "webdav"
                                ? (syncDialog.showWebdavConfig ? qsTr("收起") : qsTr("去配置 WebDAV"))
                                : qsTr("登录账号")
                            onClicked: {
                                if (syncDialog.activeChannel() === "webdav") {
                                    if (!syncDialog.showWebdavConfig) syncDialog.syncWebdavInputsFromConfig();
                                    syncDialog.showWebdavConfig = !syncDialog.showWebdavConfig;
                                    return;
                                }
                                syncDialog.close();
                                if (!syncDialog.mainWindow) return;
                                syncDialog.mainWindow.openBindEmailPage(qsTr("登录邮箱账号后即可使用官方云同步通道（不会自动修改本地数据）。"));
                            }
                        }
                    }
                    Label {
                        text: qsTr("本机数据：AI 记忆 ") + Number(syncDialog.localCounts().memory || 0)
                            + qsTr(" · 自动化任务 ") + Number(syncDialog.localCounts().tasks || 0)
                            + qsTr(" · 技能 ") + Number(syncDialog.localCounts().skills || 0)
                            + qsTr(" · Agent ") + Number(syncDialog.localCounts().agents || 0)
                        color: themeManager.colors.textSecondary
                        font.pixelSize: 12
                        font.weight: Font.Medium
                        wrapMode: Text.WordWrap
                        Layout.fillWidth: true
                    }
                    Label {
                        text: syncDialog.remoteSummaryText()
                        color: syncDialog.detectInfo().ok === false ? themeManager.colors.dangerText : themeManager.colors.muted
                        font.pixelSize: 11
                        wrapMode: Text.WordWrap
                        Layout.fillWidth: true
                    }
                }
            }

            // Inline WebDAV Configuration Box (self-contained inside SyncActionDialog)
            Rectangle {
                visible: syncDialog.activeChannel() === "webdav" && (syncDialog.showWebdavConfig || !syncDialog.channelReady())
                Layout.fillWidth: true
                implicitHeight: webdavConfigCol.implicitHeight + 22
                radius: 12
                color: themeManager.colors.surfaceMuted
                border.color: themeManager.colors.borderSubtle
                ColumnLayout {
                    id: webdavConfigCol
                    anchors.fill: parent
                    anchors.margins: 12
                    spacing: 8
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        Icon { name: "globe"; size: 15; color: themeManager.colors.accent }
                        Label {
                            text: qsTr("WebDAV 网盘同步配置（支持坚果云 / Nextcloud / 自建 WebDAV）")
                            color: themeManager.colors.text
                            font.pixelSize: 12
                            font.bold: true
                            Layout.fillWidth: true
                            wrapMode: Text.WordWrap
                        }
                        MipoSwitch {
                            checked: syncDialog.viaWebdav().enabled === true
                            text: qsTr("启用")
                            onToggled: syncDialog.updateConfig({webdav: {enabled: checked}})
                        }
                    }
                    Label {
                        text: qsTr("凭据将保存在本机加密存储内，绝不上传给第三方服务器。不登录官方账号也可独立使用 WebDAV 同步。")
                        color: themeManager.colors.muted
                        font.pixelSize: 11
                        wrapMode: Text.WordWrap
                        Layout.fillWidth: true
                    }
                    GridLayout {
                        Layout.fillWidth: true
                        columns: 2
                        columnSpacing: 8
                        rowSpacing: 8
                        TextField {
                            id: webdavUrlInput
                            Layout.fillWidth: true
                            Layout.columnSpan: 2
                            placeholderText: qsTr("WebDAV 目录地址，例如：https://dav.example.com/dav/MIPO/")
                        }
                        TextField {
                            id: webdavUserInput
                            Layout.fillWidth: true
                            placeholderText: qsTr("WebDAV 账号 / 用户名")
                        }
                        TextField {
                            id: webdavPassInput
                            Layout.fillWidth: true
                            echoMode: TextInput.Password
                            placeholderText: syncDialog.viaWebdav().hasPassword === true
                                ? qsTr("应用密码已加密保存（留空则保持不变）")
                                : qsTr("WebDAV 应用密码 / 授权码")
                        }
                        TextField {
                            id: webdavFileInput
                            Layout.fillWidth: true
                            Layout.columnSpan: 2
                            placeholderText: qsTr("远端同步包文件名（默认 mipo-sync-bundle-v1.zip）")
                        }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        MipoButton {
                            variant: "primary"
                            implicitHeight: 30
                            text: qsTr("保存 WebDAV 配置")
                            enabled: webdavUrlInput.text.trim().length > 0
                            onClicked: {
                                var wdPatch = {
                                    enabled: true,
                                    url: webdavUrlInput.text.trim(),
                                    username: webdavUserInput.text.trim(),
                                    remoteFile: webdavFileInput.text.trim() || "mipo-sync-bundle-v1.zip"
                                };
                                if (webdavPassInput.text.length > 0) {
                                    wdPatch.password = webdavPassInput.text;
                                }
                                syncDialog.updateConfig({webdav: wdPatch});
                                webdavPassInput.text = "";
                                syncDialog.showWebdavConfig = false;
                                syncDialog.runDetect("webdav");
                            }
                        }
                        MipoButton {
                            implicitHeight: 30
                            loading: syncDialog.testingWebdav
                            enabled: !syncDialog.testingWebdav && webdavUrlInput.text.trim().length > 0
                            text: qsTr("测试连接")
                            onClicked: {
                                if (!syncDialog.mainWindow) return;
                                syncDialog.testingWebdav = true;
                                var payload = {
                                    url: webdavUrlInput.text.trim(),
                                    username: webdavUserInput.text.trim(),
                                    remoteFile: webdavFileInput.text.trim() || "mipo-sync-bundle-v1.zip"
                                };
                                if (webdavPassInput.text.length > 0) payload.password = webdavPassInput.text;
                                syncDialog.mainWindow.call("sync.via.webdav.test", payload);
                            }
                        }
                        Label {
                            visible: syncDialog.webdavTestInfo().ok === true || syncDialog.webdavTestInfo().ok === false
                            text: syncDialog.webdavTestInfo().ok === true
                                ? (syncDialog.webdavTestInfo().remoteExists === true
                                    ? (qsTr("连接正常 · 远端已有备份（") + syncDialog.formatBytes(syncDialog.webdavTestInfo().remoteSizeBytes) + "）")
                                    : qsTr("连接正常 · 目录可用，尚无备份文件"))
                                : (qsTr("连接失败：") + String(syncDialog.webdavTestInfo().error || qsTr("请检查地址与账号密码")))
                            color: syncDialog.webdavTestInfo().ok === true ? themeManager.colors.success : themeManager.colors.danger
                            font.pixelSize: 11
                            elide: Text.ElideRight
                            Layout.fillWidth: true
                        }
                    }
                }
            }

            // 4 Checkable Sync Modules
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: itemsCol.implicitHeight + 22
                radius: 12
                color: themeManager.colors.surfaceMuted
                border.color: themeManager.colors.borderSubtle
                ColumnLayout {
                    id: itemsCol
                    anchors.fill: parent
                    anchors.margins: 12
                    spacing: 8
                    Label {
                        text: qsTr("勾选本次同步内容（独立控制，未勾选项不受影响）")
                        color: themeManager.colors.text
                        font.pixelSize: 12
                        font.bold: true
                    }
                    GridLayout {
                        Layout.fillWidth: true
                        columns: 2
                        columnSpacing: 18
                        rowSpacing: 6
                        MipoCheckBox {
                            Layout.fillWidth: true
                            checked: syncDialog.viaItems().memory !== false
                            text: qsTr("AI 记忆 (") + Number(syncDialog.localCounts().memory || 0) + ")"
                            onToggled: syncDialog.toggleItem("memory", checked)
                        }
                        MipoCheckBox {
                            Layout.fillWidth: true
                            checked: syncDialog.viaItems().tasks !== false
                            text: qsTr("自动化任务 (") + Number(syncDialog.localCounts().tasks || 0) + ")"
                            onToggled: syncDialog.toggleItem("tasks", checked)
                        }
                        MipoCheckBox {
                            Layout.fillWidth: true
                            checked: syncDialog.viaItems().skills !== false
                            text: qsTr("本地技能 (") + Number(syncDialog.localCounts().skills || 0) + ")"
                            onToggled: syncDialog.toggleItem("skills", checked)
                        }
                        MipoCheckBox {
                            Layout.fillWidth: true
                            checked: syncDialog.viaItems().agents !== false
                            text: qsTr("Agent 权限 (") + Number(syncDialog.localCounts().agents || 0) + ")"
                            onToggled: syncDialog.toggleItem("agents", checked)
                        }
                    }
                }
            }

            // Action 1: Bidirectional Lossless Merge
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: mergeRow.implicitHeight + 24
                radius: 12
                color: themeManager.colors.accentSurface
                border.color: themeManager.colors.accentBorder
                RowLayout {
                    id: mergeRow
                    anchors.fill: parent
                    anchors.margins: 12
                    spacing: 14
                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 3
                        Label {
                            text: qsTr("双向合并同步（推荐）")
                            color: themeManager.colors.text
                            font.pixelSize: 13
                            font.bold: true
                        }
                        Label {
                            text: qsTr("保留两端各自独有记录，同 ID 按较新修改时间合并，无损汇总并写回两端。")
                            color: themeManager.colors.textSecondary
                            font.pixelSize: 11
                            wrapMode: Text.WordWrap
                            Layout.fillWidth: true
                        }
                    }
                    MipoButton {
                        Layout.preferredWidth: 140
                        implicitHeight: 36
                        variant: "primary"
                        iconName: "sync"
                        loading: syncDialog.activeAction === "merge"
                        enabled: syncDialog.channelReady() && syncDialog.anyItemChecked() && !syncDialog.busyAction
                        text: qsTr("立即双向合并")
                        onClicked: {
                            syncDialog.startAction("merge", "sync.via.merge", {
                                channel: syncDialog.activeChannel(),
                                items: syncDialog.currentItemsPayload()
                            });
                        }
                    }
                }
            }

            // Action 2: Backup Local -> Remote
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: backupCol.implicitHeight + 22
                radius: 12
                color: themeManager.colors.surfaceRaised
                border.color: syncDialog.confirmBackupOverwrite ? themeManager.colors.dangerBorder : themeManager.colors.borderSubtle
                ColumnLayout {
                    id: backupCol
                    anchors.fill: parent
                    anchors.margins: 12
                    spacing: 10
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 14
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 3
                            Label {
                                text: qsTr("备份到云端（本地 → 远端）")
                                color: themeManager.colors.text
                                font.pixelSize: 13
                                font.bold: true
                            }
                            Label {
                                text: syncDialog.backupStrategy === "overwrite"
                                    ? qsTr("覆盖远端：用本机已勾选项完全替换远端对应模块。")
                                    : qsTr("合并上传：将本机数据合并进远端备份，不删除远端独有记录。")
                                color: syncDialog.backupStrategy === "overwrite" ? themeManager.colors.warning : themeManager.colors.muted
                                font.pixelSize: 11
                                wrapMode: Text.WordWrap
                                Layout.fillWidth: true
                            }
                        }
                        MipoButton {
                            Layout.preferredWidth: 140
                            implicitHeight: 36
                            variant: syncDialog.confirmBackupOverwrite ? "danger" : ""
                            iconName: "database"
                            loading: syncDialog.activeAction === "backup"
                            enabled: syncDialog.channelReady() && syncDialog.anyItemChecked() && !syncDialog.busyAction
                            text: syncDialog.confirmBackupOverwrite
                                ? qsTr("确认覆盖远端")
                                : qsTr("备份到云端")
                            onClicked: {
                                if (syncDialog.backupStrategy === "overwrite" && !syncDialog.confirmBackupOverwrite) {
                                    syncDialog.confirmBackupOverwrite = true;
                                    return;
                                }
                                syncDialog.startAction("backup", "sync.via.backup", {
                                    channel: syncDialog.activeChannel(),
                                    strategy: syncDialog.backupStrategy,
                                    items: syncDialog.currentItemsPayload()
                                });
                            }
                        }
                    }
                    Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle; opacity: 0.7 }
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        Label {
                            text: qsTr("写入策略")
                            color: themeManager.colors.faint
                            font.pixelSize: 11
                        }
                        MipoButton {
                            implicitHeight: 26
                            cornerRadius: 7
                            leftPadding: 10; rightPadding: 10
                            font.pixelSize: 11
                            highlighted: syncDialog.backupStrategy === "merge"
                            enabled: !syncDialog.busyAction
                            text: qsTr("合并上传")
                            onClicked: { syncDialog.backupStrategy = "merge"; syncDialog.confirmBackupOverwrite = false; }
                        }
                        MipoButton {
                            implicitHeight: 26
                            cornerRadius: 7
                            leftPadding: 10; rightPadding: 10
                            font.pixelSize: 11
                            highlighted: syncDialog.backupStrategy === "overwrite"
                            enabled: !syncDialog.busyAction
                            text: qsTr("覆盖远端")
                            onClicked: { syncDialog.backupStrategy = "overwrite"; syncDialog.confirmBackupOverwrite = false; }
                        }
                        Item { Layout.fillWidth: true }
                    }
                }
            }

            // Action 3: Restore Remote -> Local
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: restoreCol.implicitHeight + 22
                radius: 12
                color: themeManager.colors.surfaceRaised
                border.color: syncDialog.confirmRestoreOverwrite ? themeManager.colors.dangerBorder : themeManager.colors.borderSubtle
                ColumnLayout {
                    id: restoreCol
                    anchors.fill: parent
                    anchors.margins: 12
                    spacing: 10
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 14
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 3
                            Label {
                                text: qsTr("从云端恢复（远端 → 本地）")
                                color: themeManager.colors.text
                                font.pixelSize: 13
                                font.bold: true
                            }
                            Label {
                                text: syncDialog.restoreStrategy === "overwrite"
                                    ? qsTr("覆盖本机：用远端备份完全替换本机已勾选模块（不可撤销，谨慎使用）。")
                                    : qsTr("合并到本机：把远端数据合入本机，保留本机独有记录。")
                                color: syncDialog.restoreStrategy === "overwrite" ? themeManager.colors.warning : themeManager.colors.muted
                                font.pixelSize: 11
                                wrapMode: Text.WordWrap
                                Layout.fillWidth: true
                            }
                        }
                        MipoButton {
                            Layout.preferredWidth: 140
                            implicitHeight: 36
                            variant: syncDialog.confirmRestoreOverwrite ? "danger" : ""
                            iconName: "download"
                            loading: syncDialog.activeAction === "restore"
                            enabled: syncDialog.channelReady() && syncDialog.anyItemChecked() && !syncDialog.busyAction
                            text: syncDialog.confirmRestoreOverwrite
                                ? qsTr("确认覆盖本机")
                                : qsTr("从云端恢复")
                            onClicked: {
                                if (syncDialog.restoreStrategy === "overwrite" && !syncDialog.confirmRestoreOverwrite) {
                                    syncDialog.confirmRestoreOverwrite = true;
                                    return;
                                }
                                syncDialog.startAction("restore", "sync.via.restore", {
                                    channel: syncDialog.activeChannel(),
                                    strategy: syncDialog.restoreStrategy,
                                    items: syncDialog.currentItemsPayload()
                                });
                            }
                        }
                    }
                    Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle; opacity: 0.7 }
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        Label {
                            text: qsTr("恢复策略")
                            color: themeManager.colors.faint
                            font.pixelSize: 11
                        }
                        MipoButton {
                            implicitHeight: 26
                            cornerRadius: 7
                            leftPadding: 10; rightPadding: 10
                            font.pixelSize: 11
                            highlighted: syncDialog.restoreStrategy === "merge"
                            enabled: !syncDialog.busyAction
                            text: qsTr("合并到本机")
                            onClicked: { syncDialog.restoreStrategy = "merge"; syncDialog.confirmRestoreOverwrite = false; }
                        }
                        MipoButton {
                            implicitHeight: 26
                            cornerRadius: 7
                            leftPadding: 10; rightPadding: 10
                            font.pixelSize: 11
                            highlighted: syncDialog.restoreStrategy === "overwrite"
                            enabled: !syncDialog.busyAction
                            text: qsTr("覆盖本机")
                            onClicked: { syncDialog.restoreStrategy = "overwrite"; syncDialog.confirmRestoreOverwrite = false; }
                        }
                        Item { Layout.fillWidth: true }
                    }
                }
            }

            // Collapsible Local Portable File Export / Import (JSON / ZIP)
            Rectangle {
                visible: syncDialog.showLocalBackup
                Layout.fillWidth: true
                implicitHeight: localBackupCol.implicitHeight + 22
                radius: 12
                color: themeManager.colors.surfaceMuted
                border.color: themeManager.colors.borderSubtle
                ColumnLayout {
                    id: localBackupCol
                    anchors.fill: parent
                    anchors.margins: 12
                    spacing: 8
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        Icon { name: "folder"; size: 15; color: themeManager.colors.accent }
                        Label {
                            text: qsTr("本地文件一键导出 / 导入备份（JSON / ZIP）")
                            color: themeManager.colors.text
                            font.pixelSize: 12
                            font.bold: true
                            Layout.fillWidth: true
                        }
                    }
                    Label {
                        text: qsTr("按上方勾选的 4 项数据打包导出为便携 .zip 或 .json 文件，可跨电脑离线迁移或手动归档。")
                        color: themeManager.colors.muted
                        font.pixelSize: 11
                        wrapMode: Text.WordWrap
                        Layout.fillWidth: true
                    }
                    Flow {
                        Layout.fillWidth: true
                        spacing: 8
                        MipoButton {
                            variant: "primary"
                            implicitHeight: 30
                            iconName: "download"
                            enabled: syncDialog.isVaultUnlocked() && syncDialog.anyItemChecked() && !syncDialog.busyAction
                            text: qsTr("导出本地备份文件…")
                            onClicked: exportBundleDialog.open()
                        }
                        MipoButton {
                            implicitHeight: 30
                            highlighted: syncDialog.importStrategy === "merge"
                            enabled: !syncDialog.busyAction
                            text: qsTr("导入模式：合并")
                            onClicked: { syncDialog.importStrategy = "merge"; syncDialog.confirmImportOverwrite = false; }
                        }
                        MipoButton {
                            implicitHeight: 30
                            highlighted: syncDialog.importStrategy === "overwrite"
                            enabled: !syncDialog.busyAction
                            text: qsTr("导入模式：覆盖本机")
                            onClicked: { syncDialog.importStrategy = "overwrite"; syncDialog.confirmImportOverwrite = false; }
                        }
                        MipoButton {
                            implicitHeight: 30
                            variant: syncDialog.confirmImportOverwrite ? "danger" : ""
                            enabled: syncDialog.isVaultUnlocked() && syncDialog.anyItemChecked() && !syncDialog.busyAction
                            text: syncDialog.confirmImportOverwrite ? qsTr("再次点击选择文件并覆盖本机") : qsTr("从本地文件导入…")
                            onClicked: {
                                if (syncDialog.importStrategy === "overwrite" && !syncDialog.confirmImportOverwrite) {
                                    syncDialog.confirmImportOverwrite = true;
                                    return;
                                }
                                syncDialog.confirmImportOverwrite = false;
                                importBundleDialog.open();
                            }
                        }
                    }
                    Label {
                        visible: Boolean(syncDialog.lastExportInfo().path)
                        text: qsTr("最近导出：") + String(syncDialog.lastExportInfo().path || "")
                            + "（" + syncDialog.formatBytes(syncDialog.lastExportInfo().bytes) + "）"
                        color: themeManager.colors.success
                        font.pixelSize: 11
                        wrapMode: Text.WordWrap
                        Layout.fillWidth: true
                    }
                    Label {
                        visible: Boolean(syncDialog.lastImportInfo().path)
                        text: qsTr("最近导入：已应用 ") + Number(syncDialog.lastImportInfo().applied || 0)
                            + qsTr(" 条记录（") + String(syncDialog.lastImportInfo().path || "") + "）"
                        color: themeManager.colors.success
                        font.pixelSize: 11
                        wrapMode: Text.WordWrap
                        Layout.fillWidth: true
                    }
                }
            }

            Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

            // Footer: Auto-Detect + Optional Auto-Sync + Local Backup toggle
            RowLayout {
                Layout.fillWidth: true
                spacing: 16
                MipoSwitch {
                    checked: syncDialog.viaCfg().autoDetect !== false
                    text: qsTr("自动检测")
                    onToggled: syncDialog.updateConfig({autoDetect: checked})
                }
                MipoSwitch {
                    checked: syncDialog.viaCfg().autoSync === true
                    text: qsTr("自动同步")
                    onToggled: syncDialog.updateConfig({autoSync: checked})
                }
                Item { Layout.fillWidth: true }
                MipoButton {
                    flat: !syncDialog.showLocalBackup
                    highlighted: syncDialog.showLocalBackup
                    iconName: "folder"
                    text: syncDialog.showLocalBackup ? qsTr("收起") : qsTr("本地文件备份")
                    onClicked: syncDialog.showLocalBackup = !syncDialog.showLocalBackup
                }
            }
        }
    }
}
