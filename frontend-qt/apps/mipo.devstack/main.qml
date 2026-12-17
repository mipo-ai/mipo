import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "DevStackHelpers.js" as Helpers

Rectangle {
    id: root
    property var appManifest: ({})
    property string embeddedAppId: "mipo.devstack"
    property string embeddedAppName: qsTr("全栈环境工坊")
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
        accent: "#0D9488",
        accentSoft: isDark ? "#0F2928" : "#E6F7F5",
        success: tc.success || (isDark ? "#42C49E" : "#1D8A6B"),
        successSoft: tc.successSurface || (isDark ? "#0F2426" : "#E8F7F2"),
        warning: tc.warning || (isDark ? "#F5C469" : "#B87A14"),
        warningSoft: tc.warningSurface || (isDark ? "#241D14" : "#FDF5E4"),
        info: tc.info || (isDark ? "#68A8FF" : "#2B6BE0"),
        danger: tc.danger || (isDark ? "#E86A7D" : "#C83E52")
    })

    color: themeColors.bg
    clip: true
    focus: true

    DevStackSidecarBridge {
        id: sidecar
        onTaskProgress: function(payload) {
            root.installPercent = Number(payload.percent || 0);
            root.installMessage = String(payload.message || "");
            root.installing = root.installPercent < 100;
            if (root.installPercent >= 100) Qt.callLater(root.refreshAllState);
        }
        onServiceStatusChanged: function() { Qt.callLater(root.refreshAllState); }
    }
    readonly property var bridge: sidecar

    property string activeTab: "overview"
    property var platformInfo: ({})
    property var services: []
    property var runtimes: []
    property var catalog: []
    property var sites: []
    property var stacks: []
    property var sslStatus: ({})
    property var hostsState: ({})
    property var dnsStatus: ({})
    property var dnsConfig: ({})
    property var ports: []
    property var configFiles: []
    property var logFiles: []
    property var ollamaModels: []
    property var visibleModules: []
    property var customPaths: []
    property bool keepRunningOnExit: false

    property bool stateLoading: false
    property bool drawerOpen: false
    property bool installDialogOpen: false
    property bool modulesDialogOpen: false
    property bool installing: false
    property int installPercent: 0
    property string installMessage: ""
    property string toastText: ""
    property bool toastError: false
    property bool _unloading: false

    readonly property int runningCount: Helpers.runningServiceCount(services)

    function showToast(msg, isErr) {
        toastText = String(msg || "");
        toastError = !!isErr;
        toastTimer.restart();
    }

    function applyFullState(st) {
        if (!st || !st.ok) return;
        platformInfo = st.platform || ({});
        services = Helpers.toList(st.services);
        runtimes = Helpers.toList(st.runtimes);
        catalog = Helpers.toList(st.catalog);
        sites = Helpers.toList(st.sites);
        stacks = Helpers.toList(st.stacks);
        sslStatus = st.ssl || ({});
        hostsState = st.hosts || ({});
        dnsStatus = st.dns || ({});
        dnsConfig = st.dnsConfig || ({});
        ports = Helpers.toList(st.ports);
        configFiles = Helpers.toList(st.configs);
        logFiles = Helpers.toList(st.logs);
        if (st.settings) {
            visibleModules = Helpers.toList(st.settings.visibleModules);
            customPaths = Helpers.toList(st.settings.customPaths);
            keepRunningOnExit = Boolean(st.settings.keepRunningOnExit);
        }
    }

    function refreshAllState() {
        if (_unloading) return;
        stateLoading = true;
        sidecar.getStateAsync(function(st) {
            stateLoading = false;
            if (st && st.ok) {
                applyFullState(st);
                refreshOllamaModels();
            }
        });
    }

    function refreshOllamaModels() {
        var res = sidecar.listOllamaModels(11434);
        if (res && res.ok) ollamaModels = Helpers.toList(res.models);
    }

    function pullOllamaModel(model) {
        installing = true;
        installPercent = 5;
        installMessage = qsTr("正在拉取本地模型: ") + model;
        sidecar.pullOllamaModelAsync(model, function(res) {
            installing = false;
            showToast(res && res.ok ? qsTr("模型拉取完成") : ((res && res.message) || qsTr("模型拉取失败")), !(res && res.ok));
            refreshOllamaModels();
        });
    }

    function syncOllamaModelsToMipo() {
        var names = Helpers.toList(ollamaModels).map(function(m) { return String(m.name || ""); }).filter(function(n) { return n.length > 0; });
        var res = sidecar.syncOllamaToMipoModels(names, 11434);
        showToast(res && res.ok ? qsTr("已将 Ollama 与模型列表同步至 MIPO「模型与提供商」") : ((res && res.message) || qsTr("同步失败")), !(res && res.ok));
    }

    function removeOllamaModel(model) {
        var res = sidecar.removeOllamaModel(model);
        showToast(res && res.ok ? (qsTr("已删除模型: ") + model) : ((res && res.message) || qsTr("删除模型失败")), !(res && res.ok));
        refreshOllamaModels();
    }

    function updateServicePort(serviceId, port) {
        var res = sidecar.updateServicePort(serviceId, Number(port || 0), 0);
        showToast(res && res.ok ? (serviceId + qsTr(" 端口已更新为 ") + String(port)) : ((res && res.message) || qsTr("更新端口失败")), !(res && res.ok));
        refreshAllState();
    }

    function addCustomPath(dirPath) {
        var res = sidecar.addCustomPath(dirPath);
        showToast(res && res.ok ? qsTr("已添加自定义目录") : ((res && res.message) || qsTr("添加目录失败")), !(res && res.ok));
        refreshAllState();
    }

    function removeCustomPath(dirPath) {
        var res = sidecar.removeCustomPath(dirPath);
        if (res && res.ok) refreshAllState();
    }

    function startService(id, ver) {
        sidecar.startServiceAsync(id, ver, function(res) {
            showToast(res && res.ok ? (id + qsTr(" 已启动")) : ((res && res.message) || qsTr("启动失败")), !(res && res.ok));
            refreshAllState();
        });
    }
    function stopService(id) {
        sidecar.stopServiceAsync(id, function(res) {
            showToast(res && res.ok ? (id + qsTr(" 已停止")) : ((res && res.message) || qsTr("停止失败")), !(res && res.ok));
            refreshAllState();
        });
    }
    function restartService(id, ver) {
        sidecar.restartServiceAsync(id, ver, function(res) {
            showToast(res && res.ok ? (id + qsTr(" 已重启")) : ((res && res.message) || qsTr("重启失败")), !(res && res.ok));
            refreshAllState();
        });
    }
    function reloadService(id) {
        var res = sidecar.reloadService(id);
        showToast(res && res.ok ? String(res.message || qsTr("重载成功")) : ((res && res.message) || qsTr("重载失败")), !(res && res.ok));
    }

    function saveSite(site) {
        var res = sidecar.saveSite(site);
        showToast(res && res.ok ? qsTr("站点配置与证书已生成") : ((res && res.message) || qsTr("保存站点失败")), !(res && res.ok));
        refreshAllState();
    }
    function deleteSite(siteId) {
        sidecar.deleteSite(siteId);
        refreshAllState();
    }

    function saveStack(stack) {
        var res = sidecar.saveStack(stack);
        showToast(res && res.ok ? qsTr("项目栈已保存") : ((res && res.message) || qsTr("保存失败")), !(res && res.ok));
        refreshAllState();
    }
    function deleteStack(id) { sidecar.deleteStack(id); refreshAllState(); }
    function startStack(id) {
        sidecar.startStackAsync(id, function(res) {
            showToast(res && res.ok ? qsTr("项目栈已按依赖顺序启动") : ((res && res.message) || qsTr("启动失败")), !(res && res.ok));
            refreshAllState();
        });
    }
    function stopStack(id) {
        sidecar.stopStackAsync(id, function(res) {
            showToast(res && res.ok ? qsTr("项目栈已停止") : ((res && res.message) || qsTr("停止失败")), !(res && res.ok));
            refreshAllState();
        });
    }

    function setGlobalRuntime(langId, ver) {
        var res = sidecar.setGlobalRuntime(langId, ver);
        showToast(res && res.ok ? qsTr("全局默认版本已切换") : ((res && res.message) || qsTr("切换失败")), !(res && res.ok));
        refreshAllState();
    }
    function generateShimsAndNotify() {
        var res = sidecar.generateShims();
        showToast(res && res.ok ? qsTr("已生成跨平台 PATH Shims") : ((res && res.message) || qsTr("生成失败")), !(res && res.ok));
        refreshAllState();
    }

    function installCatalogItem(id, ver, kind) {
        installing = true;
        installPercent = 5;
        installMessage = qsTr("准备下载 ") + id + " " + ver;
        sidecar.installPackageAsync(id, ver, kind, function(res) {
            installing = false;
            showToast(res && res.ok ? (id + " " + ver + qsTr(" 安装完成")) : ((res && res.message) || qsTr("安装失败")), !(res && res.ok));
            refreshAllState();
        });
    }

    function ensureRootCa() {
        var res = sidecar.ensureRootCa("");
        showToast(res && res.ok ? qsTr("本地根 CA 已就绪") : ((res && res.message) || qsTr("生成失败")), !(res && res.ok));
        refreshAllState();
    }
    function trustRootCa() {
        sidecar.trustRootCaAsync(function(res) {
            showToast(res && res.ok ? String(res.message || qsTr("已加入系统受信任根证书")) : ((res && res.message) || qsTr("信任导入失败")), !(res && res.ok));
        });
    }
    function addCustomHostsEntry(ip, domain) {
        var groups = Helpers.toList(hostsState.groups).slice();
        if (groups.length === 0) groups.push({ id: "custom", name: "DevStack", enabled: true, entries: [] });
        var entries = Helpers.toList(groups[0].entries).slice();
        entries.push({ ip: ip, domain: domain, enabled: true, comment: "DevStack" });
        groups[0].entries = entries;
        sidecar.saveHostsGroups(groups);
        refreshAllState();
    }
    function applyHosts() {
        sidecar.applyHostsAsync(function(res) {
            showToast(res && res.ok ? qsTr("已更新系统 Hosts 受管区块") : ((res && res.message) || qsTr("Hosts 写入失败")), !(res && res.ok));
            refreshAllState();
        });
    }
    function saveDnsConfig(cfg) {
        var res = sidecar.saveDnsConfig(cfg);
        showToast(res && res.ok ? qsTr("DNS 配置已保存") : ((res && res.message) || qsTr("保存失败")), !(res && res.ok));
        refreshAllState();
    }
    function startDns() {
        var res = sidecar.startDns();
        showToast(res && res.ok ? qsTr("本地 UDP DNS 已启动") : ((res && res.message) || qsTr("DNS 启动失败")), !(res && res.ok));
        refreshAllState();
    }
    function stopDns() { sidecar.stopDns(); refreshAllState(); }
    function refreshPorts(all) {
        var res = sidecar.checkPorts(all);
        if (res && res.ok) ports = Helpers.toList(res.ports);
    }
    function killPortProcess(pid, name) {
        var res = sidecar.killPortProcess(pid, name);
        showToast(res && res.ok ? qsTr("端口进程已释放") : ((res && res.message) || qsTr("释放失败")), !(res && res.ok));
        refreshPorts(false);
    }

    function openConfigFile(p) { drawer.loadConfig(p); }
    function openLogFile(p) { drawer.loadLog(p); }
    function toggleKeepRunningOnExit(val) {
        keepRunningOnExit = val;
        sidecar.saveSettings({ keepRunningOnExit: val });
    }
    function openDataFolder(sub) { sidecar.revealDataDir(sub); }
    function openMipoSubApp(id) { sidecar.launchCrossApp(id); }
    function openSiteUrl(url) { sidecar.openExternalUrl(url); }

    Timer { id: toastTimer; interval: 3200; onTriggered: root.toastText = "" }

    Component.onCompleted: refreshAllState()
    Component.onDestruction: {
        _unloading = true;
        sidecar.clearPendingCallbacks();
    }

    RowLayout {
        anchors.fill: parent
        spacing: 0

        DevStackSidebar {
            Layout.fillHeight: true
            rootWin: root
            colors: root.themeColors
        }

        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 0

            // Top header bar
            Rectangle {
                Layout.fillWidth: true
                height: 54
                color: root.themeColors.card
                border.width: 1
                border.color: root.themeColors.border

                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 16
                    anchors.rightMargin: 16
                    spacing: 12

                    Text {
                        text: qsTr("全栈环境工坊 · 原生本地开发编排")
                        color: root.themeColors.text
                        font.pixelSize: 15
                        font.weight: Font.DemiBold
                        Layout.fillWidth: true
                    }
                    Button {
                        text: root.stateLoading ? qsTr("扫描中...") : qsTr("刷新状态")
                        enabled: !root.stateLoading
                        onClicked: root.refreshAllState()
                    }
                    Button {
                        visible: root.closeableSurface
                        text: qsTr("返回")
                        onClicked: root.closeRequested()
                    }
                }
            }

            // Active view body
            Item {
                Layout.fillWidth: true
                Layout.fillHeight: true

                OverviewPanel {
                    anchors.fill: parent
                    anchors.margins: 14
                    visible: root.activeTab === "overview"
                    rootWin: root
                    colors: root.themeColors
                }
                StacksPanel {
                    anchors.fill: parent
                    anchors.margins: 14
                    visible: root.activeTab === "stacks"
                    rootWin: root
                    colors: root.themeColors
                }
                SitesPanel {
                    anchors.fill: parent
                    anchors.margins: 14
                    visible: root.activeTab === "sites"
                    rootWin: root
                    colors: root.themeColors
                }
                ServicesPanel {
                    anchors.fill: parent
                    anchors.margins: 14
                    visible: root.activeTab === "services"
                    rootWin: root
                    colors: root.themeColors
                }
                RuntimesPanel {
                    anchors.fill: parent
                    anchors.margins: 14
                    visible: root.activeTab === "runtimes"
                    rootWin: root
                    colors: root.themeColors
                }
                ToolsPanel {
                    anchors.fill: parent
                    anchors.margins: 14
                    visible: root.activeTab === "tools"
                    rootWin: root
                    colors: root.themeColors
                }
            }
        }

        ConfigLogDrawer {
            id: drawer
            Layout.fillHeight: true
            rootWin: root
            colors: root.themeColors
        }
    }

    InstallDialog {
        rootWin: root
        colors: root.themeColors
    }

    // Module visibility customization overlay
    Rectangle {
        visible: root.modulesDialogOpen
        anchors.fill: parent
        color: "#88000000"
        z: 92
        Rectangle {
            anchors.centerIn: parent
            width: 440
            implicitHeight: modCol.implicitHeight + 32
            radius: 12
            color: root.themeColors.card
            border.width: 1
            border.color: root.themeColors.border
            ColumnLayout {
                id: modCol
                anchors.fill: parent
                anchors.margins: 16
                spacing: 10
                RowLayout {
                    Layout.fillWidth: true
                    Text { text: qsTr("按需显示服务模块"); color: root.themeColors.text; font.pixelSize: 15; font.weight: Font.Bold; Layout.fillWidth: true }
                    Button { text: qsTr("完成"); onClicked: { root.sidecar.setVisibleModules(root.visibleModules); root.modulesDialogOpen = false; root.refreshAllState(); } }
                }
                Flow {
                    Layout.fillWidth: true
                    spacing: 8
                    Repeater {
                        model: root.services
                        delegate: CheckBox {
                            required property var modelData
                            text: String(modelData.name || modelData.id)
                            checked: root.visibleModules.indexOf(modelData.id) >= 0
                            onToggled: {
                                var next = root.visibleModules.slice();
                                var idx = next.indexOf(modelData.id);
                                if (checked && idx < 0) next.push(modelData.id);
                                if (!checked && idx >= 0) next.splice(idx, 1);
                                root.visibleModules = next;
                            }
                        }
                    }
                }
            }
        }
    }

    // Toast notification
    Rectangle {
        visible: root.toastText.length > 0
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        anchors.bottomMargin: 20
        width: Math.min(540, toastLbl.implicitWidth + 32)
        height: 38
        radius: 19
        color: root.toastError ? root.themeColors.danger : root.themeColors.card
        border.width: 1
        border.color: root.toastError ? root.themeColors.danger : root.themeColors.accent
        z: 100
        Text {
            id: toastLbl
            anchors.centerIn: parent
            text: root.toastText
            color: root.toastError ? "#FFFFFF" : root.themeColors.text
            font.pixelSize: 12
        }
    }
}
