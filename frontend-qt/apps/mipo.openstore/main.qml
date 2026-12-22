import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "OpenStoreHelpers.js" as Helpers

Rectangle {
    id: root
    property var appManifest: ({})
    property string embeddedAppId: "mipo.openstore"
    property string embeddedAppName: qsTr("开源软件商店")
    property bool closeableSurface: false
    signal closeRequested()
    signal notifyRequested(string message)

    readonly property bool isDark: (typeof themeManager !== "undefined" && themeManager) ? themeManager.dark : true
    readonly property var tc: (typeof themeManager !== "undefined" && themeManager.colors) ? themeManager.colors : ({})
    readonly property var themeColors: ({
        bg: tc.canvas || (isDark ? "#070B16" : "#F3F6FC"),
        sidebar: tc.sidebar || (isDark ? "#090E1C" : "#F6F8FD"),
        card: tc.surface || (isDark ? "#0E1529" : "#FFFFFF"),
        cardAlt: tc.surfaceRaised || (isDark ? "#131C35" : "#F7F9FE"),
        hover: tc.hover || (isDark ? "#1A2544" : "#E8EEFA"),
        border: tc.border || (isDark ? "#202C4D" : "#DDE4F2"),
        text: tc.text || (isDark ? "#F3F6FE" : "#0F172A"),
        muted: tc.muted || (isDark ? "#8A99BC" : "#61708F"),
        accent: "#6366F1",
        accentSoft: isDark ? "#1D2047" : "#EEF2FF",
        success: tc.success || (isDark ? "#42C49E" : "#1D8A6B"),
        warning: tc.warning || (isDark ? "#F5C469" : "#B87A14"),
        danger: tc.danger || (isDark ? "#E86A7D" : "#C83E52")
    })

    color: themeColors.bg
    clip: true
    focus: true

    OpenStoreSidecarBridge {
        id: sidecar
        onTaskProgress: function(payload) {
            root.downloadPercent = Number(payload.percent || 0);
            root.downloadMessage = String(payload.message || "");
            root.downloading = root.downloadPercent < 100;
        }
    }
    readonly property var bridge: sidecar

    property string activeTab: "discover"
    property string detectedPlatform: ""
    property var discoverApps: []
    property var trackedApps: []
    property var forges: []
    property var mirrorConfig: ({ mode: "direct", customPrefix: "", useSystemProxy: true })
    property string platformOverride: ""
    property bool includePrereleases: false

    property bool searching: false
    property bool updatingAll: false
    property bool detailOpen: false
    property bool loadingReleases: false
    property bool selectedFromCache: false
    property string selectedRepoSlug: ""
    property string selectedRepoForge: "github"
    property string selectedRepoBaseUrl: ""
    property string selectedRepoName: ""
    property var selectedReleases: []

    property bool downloading: false
    property int downloadPercent: 0
    property string downloadMessage: ""
    property string toastText: ""
    property bool toastError: false
    property bool _unloading: false

    function showToast(msg, isErr) {
        toastText = String(msg || "");
        toastError = !!isErr;
        toastTimer.restart();
    }

    function refreshAll() {
        if (_unloading) return;
        sidecar.getStateAsync(function(res) {
            if (!res || !res.ok) return;
            detectedPlatform = String(res.platform || "");
            discoverApps = Helpers.toList(res.curated);
            trackedApps = Helpers.toList(res.tracked);
            forges = Helpers.toList(res.forges);
            if (res.settings) {
                mirrorConfig = res.settings.mirror || ({});
                platformOverride = String(res.settings.platformOverride || "");
                includePrereleases = Boolean(res.settings.includePrereleases);
            }
        });
    }

    function searchApps(query, cat, live, forgeKind) {
        searching = true;
        sidecar.searchAppsAsync(query, cat, "", live, forgeKind || "all", function(res) {
            searching = false;
            if (!res || !res.ok) return;
            var merged = Helpers.toList(res.curated).concat(Helpers.toList(res.remote));
            discoverApps = merged;
        });
    }

    function inspectRepo(slug, forge, baseUrl, name, forceRefresh) {
        var effSlug = String(slug || "").trim();
        var effForge = String(forge || "").trim();
        var effBase = String(baseUrl || "").trim();
        if (effSlug.indexOf("://") >= 0 || !effForge) {
            var parsed = sidecar.parseRepoInput(effSlug);
            if (parsed && parsed.ok) {
                effSlug = String(parsed.repoSlug || effSlug);
                if (!effForge) effForge = String(parsed.forge || "github");
                if (!effBase) effBase = String(parsed.forgeBaseUrl || "");
            }
        }
        selectedRepoSlug = effSlug;
        selectedRepoForge = effForge || "github";
        selectedRepoBaseUrl = effBase;
        selectedRepoName = String(name || effSlug || "");
        selectedReleases = [];
        selectedFromCache = false;
        detailOpen = true;
        loadingReleases = true;
        sidecar.fetchReleasesAsync(selectedRepoSlug, selectedRepoForge, selectedRepoBaseUrl, "", Boolean(forceRefresh), function(res) {
            loadingReleases = false;
            if (res && res.ok) {
                selectedFromCache = Boolean(res.fromCache);
                if (res.forge) selectedRepoForge = String(res.forge);
                if (res.forgeBaseUrl) selectedRepoBaseUrl = String(res.forgeBaseUrl);
                selectedReleases = Helpers.toList(res.releases);
                if (selectedReleases.length === 0) showToast(qsTr("该仓库暂无可用安装包（纯源码发布已自动过滤）"), true);
            } else {
                showToast((res && res.message) || qsTr("获取发行版失败"), true);
            }
        });
    }

    function installAsset(relTag, assetObj) {
        downloading = true;
        downloadPercent = 3;
        downloadMessage = qsTr("准备下载 ") + String(assetObj.name || "");
        sidecar.installAssetAsync({
            repoSlug: selectedRepoSlug,
            forge: selectedRepoForge,
            forgeBaseUrl: selectedRepoBaseUrl,
            name: selectedRepoName,
            version: relTag,
            assetName: assetObj.name,
            downloadUrl: assetObj.downloadUrl,
            expectedSha256: assetObj.expectedSha256 || "",
            autoLaunch: true
        }, function(res) {
            downloading = false;
            showToast(res && res.ok ? String(res.note || qsTr("下载与校验完成")) : ((res && res.message) || qsTr("安装失败")), !(res && res.ok));
            refreshAll();
        });
    }

    function trackRepo(slug, forge, baseUrl, name) {
        var res = sidecar.trackRepo({ repoSlug: slug, forge: forge, forgeBaseUrl: baseUrl, name: name });
        if (res && res.ok) trackedApps = Helpers.toList(res.tracked);
        showToast(res && res.ok ? qsTr("已加入更新追踪") : ((res && res.message) || qsTr("追踪失败")), !(res && res.ok));
    }

    function untrackRepo(id) {
        var res = sidecar.untrackRepo(id);
        if (res && res.ok) trackedApps = Helpers.toList(res.tracked);
    }

    function checkAllUpdates() {
        showToast(qsTr("正在批量检测上游最新版本..."), false);
        sidecar.checkUpdatesAsync(true, function(res) {
            if (res && res.ok) {
                trackedApps = Helpers.toList(res.tracked);
                showToast(qsTr("检测完成，发现 ") + String(res.updatesAvailable || 0) + qsTr(" 个可用更新"), false);
            } else {
                showToast((res && res.message) || qsTr("检测更新失败"), true);
            }
        });
    }

    function updateAllInstalled() {
        if (updatingAll) return;
        updatingAll = true;
        showToast(qsTr("正在批量更新所有待升级应用..."), false);
        sidecar.updateAllInstalledAsync(function(res) {
            updatingAll = false;
            if (res && res.ok) {
                trackedApps = Helpers.toList(res.tracked);
                var n = Helpers.toList(res.updated).length;
                showToast(qsTr("批量更新完成（成功 ") + String(n) + qsTr(" 个）"), false);
            } else {
                showToast((res && res.message) || qsTr("批量更新失败"), true);
            }
        });
    }

    function addForge(spec) {
        var res = sidecar.addForge(spec);
        if (res && res.ok) {
            forges = Helpers.toList(res.forges);
            showToast(qsTr("已添加自定义仓库源"), false);
        } else {
            showToast((res && res.message) || qsTr("添加仓库源失败"), true);
        }
    }

    function updateForgeEnabled(id, enabled) {
        var res = sidecar.updateForge({ id: id, enabled: Boolean(enabled) });
        if (res && res.ok) forges = Helpers.toList(res.forges);
    }

    function removeForge(id) {
        var res = sidecar.removeForge(id);
        if (res && res.ok) {
            forges = Helpers.toList(res.forges);
            showToast(qsTr("已移除自定义仓库源"), false);
        }
    }

    function setForgeToken(id, token) {
        var res = sidecar.setForgeToken(id, token);
        if (res && res.ok) {
            forges = Helpers.toList(res.forges);
            showToast(token ? qsTr("API 访问令牌已保存至本机") : qsTr("已清除 API 访问令牌"), false);
        } else {
            showToast((res && res.message) || qsTr("保存令牌失败"), true);
        }
    }

    function importObtainium(raw) {
        var res = sidecar.importTrackedApps(raw);
        if (res && res.ok) trackedApps = Helpers.toList(res.tracked);
        showToast(res && res.ok ? (qsTr("成功导入 ") + String(res.imported || 0) + qsTr(" 个软件")) : ((res && res.message) || qsTr("导入失败")), !(res && res.ok));
    }

    function saveSettings(cfg) {
        var res = sidecar.saveSettings(cfg);
        showToast(res && res.ok ? qsTr("源与镜像设置已保存") : ((res && res.message) || qsTr("保存失败")), !(res && res.ok));
        refreshAll();
    }

    function openDownloadsDir() { sidecar.openDownloadsDir(); }
    function launchInstalled(p) { sidecar.launchInstalled(p); }

    Timer { id: toastTimer; interval: 3200; onTriggered: root.toastText = "" }

    Component.onCompleted: refreshAll()
    Component.onDestruction: { _unloading = true; sidecar.clearPendingCallbacks(); }

    RowLayout {
        anchors.fill: parent
        spacing: 0

        // Sidebar
        Rectangle {
            Layout.fillHeight: true
            width: 204
            color: root.themeColors.sidebar
            border.width: 1
            border.color: root.themeColors.border

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: 12
                spacing: 8
                Text { text: qsTr("开源软件商店"); color: root.themeColors.text; font.pixelSize: 15; font.weight: Font.Bold }
                Text { text: qsTr("当前架构: ") + (root.detectedPlatform || "-"); color: root.themeColors.muted; font.pixelSize: 11 }
                Rectangle { Layout.fillWidth: true; height: 1; color: root.themeColors.border }

                Repeater {
                    model: [
                        { key: "discover", label: qsTr("发现开源软件") },
                        { key: "installed", label: qsTr("已追踪与更新") },
                        { key: "sources", label: qsTr("源与加速设置") }
                    ]
                    delegate: Rectangle {
                        required property var modelData
                        readonly property bool sel: root.activeTab === modelData.key
                        Layout.fillWidth: true
                        height: 36
                        radius: 8
                        color: sel ? root.themeColors.accentSoft : "transparent"
                        Text { anchors.verticalCenter: parent.verticalCenter; anchors.left: parent.left; anchors.leftMargin: 10; text: modelData.label; color: sel ? root.themeColors.accent : root.themeColors.text; font.pixelSize: 13 }
                        MouseArea { anchors.fill: parent; cursorShape: Qt.PointingHandCursor; onClicked: root.activeTab = modelData.key }
                    }
                }
                Item { Layout.fillHeight: true }
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 0

            Rectangle {
                Layout.fillWidth: true
                height: 52
                color: root.themeColors.card
                border.width: 1
                border.color: root.themeColors.border
                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 16
                    anchors.rightMargin: 16
                    Text { text: qsTr("多源开源软件发行版直装与更新中心"); color: root.themeColors.text; font.pixelSize: 15; font.weight: Font.DemiBold; Layout.fillWidth: true }
                    Button { text: qsTr("刷新"); onClicked: root.refreshAll() }
                    Button { visible: root.closeableSurface; text: qsTr("返回"); onClicked: root.closeRequested() }
                }
            }

            Item {
                Layout.fillWidth: true
                Layout.fillHeight: true

                DiscoverPanel { anchors.fill: parent; anchors.margins: 14; visible: root.activeTab === "discover"; rootWin: root; colors: root.themeColors }
                InstalledPanel { anchors.fill: parent; anchors.margins: 14; visible: root.activeTab === "installed"; rootWin: root; colors: root.themeColors }
                SourcesSettingsPanel { anchors.fill: parent; anchors.margins: 14; visible: root.activeTab === "sources"; rootWin: root; colors: root.themeColors }
            }
        }

        AppDetailDrawer {
            Layout.fillHeight: true
            rootWin: root
            colors: root.themeColors
        }
    }

    Rectangle {
        visible: root.toastText.length > 0
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        anchors.bottomMargin: 20
        width: Math.min(540, tLbl.implicitWidth + 32)
        height: 36
        radius: 18
        color: root.toastError ? root.themeColors.danger : root.themeColors.card
        border.width: 1
        border.color: root.toastError ? root.themeColors.danger : root.themeColors.accent
        z: 100
        Text { id: tLbl; anchors.centerIn: parent; text: root.toastText; color: root.toastError ? "#FFFFFF" : root.themeColors.text; font.pixelSize: 12 }
    }
}
