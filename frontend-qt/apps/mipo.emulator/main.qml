import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Dialogs
import "EmulatorHelpers.js" as Helpers

Rectangle {
    id: root
    property var appManifest: ({})
    property string embeddedAppId: "mipo.emulator"
    property string embeddedAppName: qsTr("设备模拟器")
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
        borderStrong: tc.borderStrong || (isDark ? "#314372" : "#C2CEE6"),
        text: tc.text || (isDark ? "#F3F6FE" : "#0F172A"),
        muted: tc.muted || (isDark ? "#8A99BC" : "#61708F"),
        accent: "#169873",
        accentSoft: isDark ? "#102E29" : "#E4F7F0",
        success: tc.success || (isDark ? "#42C49E" : "#1D8A6B"),
        warning: tc.warning || (isDark ? "#F5C469" : "#B87A14"),
        warningSoft: tc.warningSurface || (isDark ? "#241D14" : "#FDF5E4"),
        info: tc.info || (isDark ? "#68A8FF" : "#2B6BE0"),
        infoSoft: tc.infoSurface || (isDark ? "#101E38" : "#EBF3FF"),
        danger: tc.danger || (isDark ? "#E86A7D" : "#C83E52"),
        dangerSoft: tc.dangerSurface || (isDark ? "#281520" : "#FCECEF")
    })

    color: themeColors.bg
    clip: true
    focus: true

    EmulatorSidecarBridge {
        id: sidecar
        onTaskProgress: function(payload) {
            root.installingSdk = Number(payload.percent || 0) < 100;
            root.installPercent = Number(payload.percent || 0);
            root.installMessage = String(payload.message || "");
            if (root.installPercent >= 100) {
                Qt.callLater(root.refreshAllState);
            }
        }
        onTaskLog: function(line) {
            var next = Helpers.toList(root.installLogs).slice();
            next.push(line);
            if (next.length > 120) next = next.slice(-120);
            root.installLogs = next;
        }
    }

    property string activePlatform: "android"
    property var environments: ({})
    property var devicesByPlatform: ({ android: [], harmonyos: [], ios: [] })
    property string selectedDeviceId: ""
    property var appConfig: ({ rightClickBack: true, naturalScroll: false, targetFps: 24 })
    property var detectedProxy: ({})
    property var keymapProfile: ({ items: [] })
    property bool keymapEditing: false
    property bool keymapHintsVisible: true
    property var scripts: []
    property bool recording: false
    property string replayingScriptId: ""
    property bool syncEnabled: false
    property var syncSlaveIds: ({})
    property bool landscape: false
    property bool drawerOpen: false
    property int drawerTab: 0
    property bool compactMode: false
    property var packages: []
    property var snapshots: []
    property var logLines: []
    property var deviceFiles: []
    property string shellOutput: ""
    property bool installingSdk: false
    property int installPercent: 0
    property string installMessage: ""
    property var installLogs: []
    property var remoteMacDevices: []
    property string selectedRemoteMacId: ""
    property string toastText: ""
    property bool toastError: false
    property bool _unloading: false
    property bool stateLoading: false
    property int _stateGen: 0
    property int _keymapGen: 0

    readonly property var currentEnv: (environments && environments[activePlatform]) ? environments[activePlatform] : ({})
    readonly property bool isRemoteMacIos: activePlatform === "ios" && !!(currentEnv && currentEnv.remoteMacRequired)

    readonly property var selectedDeviceObj: {
        var list = Helpers.toList(devicesByPlatform[activePlatform]);
        for (var i = 0; i < list.length; i++) {
            if (String(list[i].id || "") === selectedDeviceId) return list[i];
        }
        return null;
    }
    readonly property bool hasRunningDevice: !!(selectedDeviceObj && (String(selectedDeviceObj.state) === "running" || String(selectedDeviceObj.state) === "booting"))

    function showToast(msg, isErr) {
        toastText = String(msg || "");
        toastError = !!isErr;
        toastTimer.restart();
    }

    function refreshAllState() {
        if (root._unloading) return;
        var gen = ++root._stateGen;
        root.stateLoading = true;
        var applyState = function(st) {
            if (root._unloading || gen !== root._stateGen) return;
            root.stateLoading = false;
            if (!st || !st.ok) {
                showToast((st && st.message) ? st.message : qsTr("未能连接模拟器后台服务"), true);
                return;
            }
            if (st.environments) environments = st.environments;
            if (st.devices) devicesByPlatform = st.devices;
            if (st.config) appConfig = st.config;
            if (st.detectedProxy) detectedProxy = st.detectedProxy;
            if (st.scripts) scripts = Helpers.toList(st.scripts);
            recording = !!st.recording;
            replayingScriptId = String(st.replayingScriptId || "");
            if (st.sync) syncEnabled = !!st.sync.enabled;
            ensureSelectedDevice();
            loadActiveKeymap();
            if (isRemoteMacIos) refreshRemoteMacs();
        };
        if (typeof sidecar.getStateAsync === "function") {
            sidecar.getStateAsync(applyState);
        } else {
            applyState(sidecar.getState());
        }
    }

    function ensureSelectedDevice() {
        var list = Helpers.toList(devicesByPlatform[activePlatform]);
        for (var i = 0; i < list.length; i++) {
            if (String(list[i].id || "") === selectedDeviceId) return;
        }
        selectedDeviceId = list.length > 0 ? String(list[0].id || "") : "";
    }

    function loadActiveKeymap() {
        if (root._unloading) return;
        var gen = ++root._keymapGen;
        var applyKm = function(res) {
            if (root._unloading || gen !== root._keymapGen) return;
            if (res && res.ok && res.keymap) keymapProfile = res.keymap;
        };
        if (typeof sidecar.getKeymapAsync === "function") {
            sidecar.getKeymapAsync(activePlatform, selectedDeviceId || "default", applyKm);
        } else {
            applyKm(sidecar.getKeymap(activePlatform, selectedDeviceId || "default"));
        }
    }

    function refreshRemoteMacs() {
        sidecar.fetchRemoteAccountDevices(function(res) {
            if (!res || !res.ok) return;
            var devs = Helpers.toList(res.devices);
            var macs = [];
            for (var i = 0; i < devs.length; i++) {
                var d = devs[i];
                var os = String(d.os || d.platform || "").toLowerCase();
                if (os.indexOf("mac") >= 0 || os.indexOf("darwin") >= 0) {
                    macs.push({
                        deviceId: String(d.deviceId || d.id || ""),
                        name: String(d.name || d.deviceName || d.deviceId || "Mac")
                    });
                }
            }
            root.remoteMacDevices = macs;
            if (!root.selectedRemoteMacId && macs.length > 0) {
                root.selectedRemoteMacId = macs[0].deviceId;
                root.refreshRemoteIosSimulators();
            }
        });
    }

    function refreshRemoteIosSimulators() {
        if (!selectedRemoteMacId) return;
        sidecar.callRemoteIos(selectedRemoteMacId, "list", {}, function(res) {
            if (res && res.ok && res.devices) {
                var next = Object.assign({}, root.devicesByPlatform);
                next["ios"] = Helpers.toList(res.devices);
                root.devicesByPlatform = next;
                root.ensureSelectedDevice();
            } else if (res && res.message) {
                root.showToast(res.message, true);
            }
        });
    }

    function applySyncState() {
        var targets = [];
        var keys = Object.keys(syncSlaveIds || {});
        for (var i = 0; i < keys.length; i++) {
            if (syncSlaveIds[keys[i]]) {
                targets.push({ platform: activePlatform, deviceId: keys[i] });
            }
        }
        var master = selectedDeviceId ? { platform: activePlatform, deviceId: selectedDeviceId } : null;
        var res = sidecar.setSyncState(syncEnabled, master, targets);
        if (res && res.ok && res.sync) syncEnabled = !!res.sync.enabled;
    }

    function handleStartDevice(devId, nativeWin) {
        if (isRemoteMacIos && selectedRemoteMacId) {
            sidecar.callRemoteIos(selectedRemoteMacId, "boot", { udid: devId }, function(res) {
                if (res && res.ok) {
                    root.showToast(qsTr("远程 Mac iOS 模拟器已启动"), false);
                    root.refreshRemoteIosSimulators();
                } else {
                    root.showToast((res && res.message) || qsTr("启动失败"), true);
                }
            });
            return;
        }
        var res = sidecar.startDevice(activePlatform, devId, { nativeWindow: !!nativeWin });
        if (res && res.ok) {
            showToast(qsTr("模拟器正在启动..."), false);
            refreshAllState();
        } else {
            showToast((res && res.message) || qsTr("启动模拟器失败"), true);
        }
    }

    function handleStopDevice(devId) {
        if (isRemoteMacIos && selectedRemoteMacId) {
            sidecar.callRemoteIos(selectedRemoteMacId, "shutdown", { udid: devId }, function() {
                root.refreshRemoteIosSimulators();
            });
            return;
        }
        var res = sidecar.stopDevice(activePlatform, devId);
        if (res && res.ok) showToast(qsTr("设备已停止"), false);
        else showToast((res && res.message) || qsTr("停止失败"), true);
        refreshAllState();
    }

    function handleSendKey(key) {
        if (!hasRunningDevice || !selectedDeviceId) return;
        if (isRemoteMacIos && selectedRemoteMacId) {
            sidecar.callRemoteIos(selectedRemoteMacId, "key", { udid: selectedDeviceId, key: key }, null);
            return;
        }
        sidecar.postKey(activePlatform, selectedDeviceId, key, null);
    }

    function handleSendText(text) {
        if (!hasRunningDevice || !selectedDeviceId || !text) return;
        if (isRemoteMacIos && selectedRemoteMacId) {
            sidecar.callRemoteIos(selectedRemoteMacId, "text", { udid: selectedDeviceId, text: text }, null);
            showToast(qsTr("已发送到远程 iOS 剪贴板"), false);
            return;
        }
        sidecar.postText(activePlatform, selectedDeviceId, text, null);
        showToast(qsTr("文本已输入设备"), false);
    }

    function handleInstallFile(filePath, isPkg) {
        if (!hasRunningDevice || !selectedDeviceId) {
            showToast(qsTr("请先启动一个模拟器再拖入文件"), true);
            return;
        }
        if (isPkg) {
            showToast(qsTr("正在安装应用包..."), false);
            var r = sidecar.installPackage(activePlatform, selectedDeviceId, filePath);
            if (r && r.ok) {
                showToast(qsTr("应用安装成功！"), false);
                var p = sidecar.listPackages(activePlatform, selectedDeviceId);
                if (p && p.ok) packages = Helpers.toList(p.packages);
            } else {
                showToast((r && r.message) || qsTr("安装应用失败"), true);
            }
        } else {
            var pr = sidecar.pushFile(activePlatform, selectedDeviceId, filePath, "");
            if (pr && pr.ok) showToast(String(pr.message || qsTr("文件已推送到设备")), false);
            else showToast((pr && pr.message) || qsTr("文件传输失败"), true);
        }
    }

    // Periodic device state sync while booting
    Timer {
        interval: 3500
        running: root.visible && root.selectedDeviceObj !== null && String(root.selectedDeviceObj.state) === "booting"
        repeat: true
        onTriggered: root.refreshAllState()
    }

    Timer {
        id: toastTimer
        interval: 3200
        onTriggered: root.toastText = ""
    }

    // Global Keyboard Shortcuts
    Shortcut { sequence: "F11"; onActivated: root.compactMode = !root.compactMode }
    Shortcut { sequence: "F12"; onActivated: root.keymapHintsVisible = !root.keymapHintsVisible }
    Shortcut { sequence: "Ctrl+0"; onActivated: {
        if (!root.hasRunningDevice) return;
        var r = sidecar.takeScreenshot(root.activePlatform, root.selectedDeviceId);
        if (r && r.ok) root.showToast(qsTr("截图已保存: ") + String(r.path || ""), false);
        else root.showToast((r && r.message) || qsTr("截图失败"), true);
    }}
    Shortcut { sequence: "Ctrl+5"; onActivated: sidecar.openSharedFolder("shared") }
    Shortcut { sequence: "Ctrl+8"; onActivated: {
        root.drawerOpen = true; root.drawerTab = 2;
        if (root.recording) {
            var stopR = sidecar.stopRecording();
            if (stopR && stopR.ok) { root.recording = false; root.scripts = Helpers.toList(stopR.scripts); root.showToast(qsTr("操作脚本已保存"), false); }
        } else if (root.hasRunningDevice) {
            sidecar.startRecording(root.activePlatform, "");
            root.recording = true;
            root.showToast(qsTr("正在录制操作..."), false);
        }
    }}
    Shortcut { sequence: "Ctrl+9"; onActivated: {
        root.syncEnabled = !root.syncEnabled;
        root.applySyncState();
        root.showToast(root.syncEnabled ? qsTr("多开同步器已开启") : qsTr("多开同步器已关闭"), false);
    }}

    Keys.onPressed: function(event) {
        if (viewportRef.forwardKeyPress(event)) return;
        if (event.key === Qt.Key_Escape && root.hasRunningDevice) {
            root.handleSendKey("back");
            event.accepted = true;
        }
    }
    Keys.onReleased: function(event) {
        viewportRef.forwardKeyRelease(event);
    }

    FileDialog {
        id: pkgPickerDialog
        title: qsTr("选择要安装的应用包 (.apk / .xapk / .hap / .app)")
        nameFilters: [qsTr("移动应用包 (*.apk *.xapk *.apks *.hap *.app *.ipa)"), qsTr("所有文件 (*)")]
        onAccepted: {
            var p = Helpers.cleanFileUrl(selectedFile.toString());
            if (p) root.handleInstallFile(p, true);
        }
    }

    EmulatorCreateDialog {
        id: createDialog
        theme: root.themeColors
        platform: root.activePlatform
        installedImages: Helpers.toList(root.currentEnv && root.currentEnv.installedImages)
        onCreateSubmitted: function(spec) {
            var r = sidecar.createDevice(spec);
            if (r && r.ok) {
                root.showToast(qsTr("模拟器实例创建成功"), false);
                root.refreshAllState();
                if (r.device && r.device.id) root.selectedDeviceId = String(r.device.id);
            } else {
                root.showToast((r && r.message) || qsTr("创建设备失败"), true);
            }
        }
    }

    EmulatorSetupWizard {
        id: setupWizard
        theme: root.themeColors
        activePlatform: root.activePlatform
        environments: root.environments
        appConfig: root.appConfig
        detectedProxy: root.detectedProxy
        installing: root.installingSdk
        installPercent: root.installPercent
        installMessage: root.installMessage
        installLogs: root.installLogs
        onSaveConfigRequested: function(cfg) {
            var r = sidecar.setConfig(cfg);
            if (r && r.ok) {
                if (r.config) root.appConfig = r.config;
                if (r.environments) root.environments = r.environments;
                root.showToast(qsTr("配置已保存"), false);
            }
        }
        onInstallAndroidSdkRequested: function(api, variant) {
            root.installingSdk = true;
            root.installPercent = 3;
            root.installLogs = [];
            root.installMessage = qsTr("正在启动独立 Android SDK 安装...");
            var r = sidecar.installAndroidSdk(api, variant);
            root.installingSdk = false;
            if (r && r.ok) {
                root.installPercent = 100;
                root.showToast(qsTr("Android 模拟器引擎与镜像部署完成！"), false);
                root.refreshAllState();
            } else {
                root.showToast((r && r.message) || qsTr("SDK 安装失败"), true);
            }
        }
        onReprobeRequested: root.refreshAllState()
    }

    // Main 4-Column Layout: [Sidebar] [Viewport] [Right Rail] [Optional Tools Drawer]
    RowLayout {
        anchors.fill: parent
        spacing: 0

        EmulatorSidebar {
            id: sidebarRef
            visible: !root.compactMode
            Layout.preferredWidth: Math.min(256, Math.max(200, root.width * 0.24))
            Layout.fillHeight: true
            theme: root.themeColors
            activePlatform: root.activePlatform
            devicesByPlatform: root.devicesByPlatform
            selectedDeviceId: root.selectedDeviceId
            envReady: !!(root.currentEnv && root.currentEnv.ready)
            remoteMacRequired: root.isRemoteMacIos
            remoteMacDevices: root.remoteMacDevices
            selectedRemoteMacId: root.selectedRemoteMacId
            syncEnabled: root.syncEnabled
            syncSlaveIds: root.syncSlaveIds

            onPlatformSelected: function(plat) {
                root.activePlatform = plat;
                root.ensureSelectedDevice();
                root.loadActiveKeymap();
                if (root.isRemoteMacIos) root.refreshRemoteMacs();
            }
            onDeviceSelected: function(id) {
                root.selectedDeviceId = id;
                root.loadActiveKeymap();
                if (root.syncEnabled) root.applySyncState();
            }
            onStartRequested: function(id, nativeWin) { root.handleStartDevice(id, nativeWin); }
            onStopRequested: function(id) { root.handleStopDevice(id); }
            onCloneRequested: function(id) {
                var r = sidecar.cloneDevice(root.activePlatform, id, id + "_clone");
                if (r && r.ok) { root.showToast(qsTr("已克隆多开实例"), false); root.refreshAllState(); }
                else root.showToast((r && r.message) || qsTr("克隆失败"), true);
            }
            onDeleteRequested: function(id) {
                var r = sidecar.deleteDevice(root.activePlatform, id);
                if (r && r.ok) { root.showToast(qsTr("设备已删除"), false); root.refreshAllState(); }
                else root.showToast((r && r.message) || qsTr("删除失败"), true);
            }
            onCreateRequested: createDialog.open()
            onConnectAdbRequested: function(ep) {
                var r = sidecar.connectAdb(ep);
                if (r && r.ok) { root.showToast(qsTr("已连接 ADB 设备: ") + ep, false); root.refreshAllState(); }
                else root.showToast((r && r.message) || qsTr("ADB 连接失败"), true);
            }
            onSetupRequested: setupWizard.open()
            onRefreshRequested: {
                root.refreshAllState();
                if (root.isRemoteMacIos) root.refreshRemoteIosSimulators();
            }
            onRemoteMacSelected: function(macId) {
                root.selectedRemoteMacId = macId;
                root.refreshRemoteIosSimulators();
            }
            onRemoteMacRefreshRequested: root.refreshRemoteMacs()
            onSyncSlaveToggled: function(devId, checked) {
                var next = Object.assign({}, root.syncSlaveIds);
                next[devId] = checked;
                root.syncSlaveIds = next;
                root.applySyncState();
            }
        }

        // Center Display Area
        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true

            EmulatorViewport {
                id: viewportRef
                anchors.fill: parent
                anchors.margins: 10
                theme: root.themeColors
                bridge: sidecar
                activePlatform: root.activePlatform
                activeDevice: root.selectedDeviceObj
                isRunning: root.hasRunningDevice
                envReady: !!(root.currentEnv && root.currentEnv.ready)
                remoteMacMode: root.isRemoteMacIos
                remoteMacDeviceId: root.selectedRemoteMacId
                landscape: root.landscape
                rightClickBack: root.appConfig && root.appConfig.rightClickBack !== undefined ? !!root.appConfig.rightClickBack : true
                naturalScroll: !!(root.appConfig && root.appConfig.naturalScroll)
                targetFps: Number((root.appConfig && root.appConfig.targetFps) || 24)
                keymapProfile: root.keymapProfile
                keymapEditing: root.keymapEditing
                keymapHintsVisible: root.keymapHintsVisible

                onStartDeviceRequested: function(nativeWin) {
                    if (root.selectedDeviceId) root.handleStartDevice(root.selectedDeviceId, nativeWin);
                }
                onOpenSetupRequested: setupWizard.open()
                onOpenCreateRequested: createDialog.open()
                onOpenConnectAdbRequested: {
                    root.compactMode = false;
                    sidebarRef.showAdbInput = true;
                }
                onFileDropped: function(path, isPkg) { root.handleInstallFile(path, isPkg); }
                onKeymapSaved: function(prof) {
                    var r = sidecar.saveKeymap(prof);
                    if (r && r.ok && r.keymap) {
                        root.keymapProfile = r.keymap;
                        root.showToast(qsTr("键鼠映射方案已保存"), false);
                    }
                }
                onKeymapEditClosed: root.keymapEditing = false
                onKeyTriggered: function(k) { root.handleSendKey(k); }
                onTextInjected: function(t) { root.handleSendText(t); }
                onStatusToast: function(m, err) { root.showToast(m, err); }
            }

            // Floating Toast Banner
            Rectangle {
                visible: root.toastText.length > 0
                anchors.bottom: parent.bottom
                anchors.horizontalCenter: parent.horizontalCenter
                anchors.bottomMargin: 16
                width: Math.min(parent.width - 32, toastLbl.implicitWidth + 28)
                height: 34
                radius: 9
                z: 40
                color: root.toastError ? "#E8381520" : "#E80F2D25"
                border.color: root.toastError ? (root.themeColors.danger || "#E86A7D") : (root.themeColors.accent || "#169873")
                Text {
                    id: toastLbl
                    anchors.centerIn: parent
                    width: parent.width - 16
                    horizontalAlignment: Text.AlignHCenter
                    elide: Text.ElideRight
                    text: root.toastText
                    color: "#FFFFFF"
                    font.pixelSize: 12
                }
            }
        }

        // Right Vertical Icon Rail
        EmulatorRightRail {
            Layout.fillHeight: true
            theme: root.themeColors
            hasRunningDevice: root.hasRunningDevice
            keymapEditing: root.keymapEditing
            keymapHintsVisible: root.keymapHintsVisible
            recording: root.recording
            syncEnabled: root.syncEnabled
            landscape: root.landscape
            drawerOpen: root.drawerOpen
            compactMode: root.compactMode

            onToggleKeymap: root.keymapEditing = !root.keymapEditing
            onVolumeUp: root.handleSendKey("volume_up")
            onVolumeDown: root.handleSendKey("volume_down")
            onToggleFullscreen: root.compactMode = !root.compactMode
            onToggleRecording: {
                root.drawerOpen = true;
                root.drawerTab = 2;
                if (root.recording) {
                    var sr = sidecar.stopRecording();
                    if (sr && sr.ok) { root.recording = false; root.scripts = Helpers.toList(sr.scripts); root.showToast(qsTr("操作脚本已保存"), false); }
                } else {
                    sidecar.startRecording(root.activePlatform, "");
                    root.recording = true;
                    root.showToast(qsTr("已开始录制操作"), false);
                }
            }
            onToggleSync: {
                root.syncEnabled = !root.syncEnabled;
                root.applySyncState();
                root.showToast(root.syncEnabled ? qsTr("多开同步器已开启") : qsTr("多开同步器已关闭"), false);
            }
            onInstallPackage: pkgPickerDialog.open()
            onOpenSharedFolder: {
                sidecar.openSharedFolder("shared");
                root.showToast(qsTr("已打开电脑共享目录"), false);
            }
            onScreenshot: {
                var r = sidecar.takeScreenshot(root.activePlatform, root.selectedDeviceId);
                if (r && r.ok) root.showToast(qsTr("截图已保存: ") + String(r.path || ""), false);
                else root.showToast((r && r.message) || qsTr("截图失败"), true);
            }
            onOpenGps: { root.drawerOpen = true; root.drawerTab = 1; }
            onShake: {
                var r = sidecar.shake(root.activePlatform, root.selectedDeviceId);
                if (r && r.ok) root.showToast(qsTr("已触发摇一摇传感器"), false);
                else root.showToast((r && r.message) || qsTr("当前设备不支持摇一摇"), true);
            }
            onRotate: {
                root.landscape = !root.landscape;
                sidecar.rotate(root.activePlatform, root.selectedDeviceId, root.landscape);
            }
            onOpenNativeWindow: {
                var r = sidecar.openNativeWindow(root.activePlatform, root.selectedDeviceId);
                if (r && r.ok) { root.showToast(qsTr("已切换为原生硬件加速窗口"), false); root.refreshAllState(); }
                else root.showToast((r && r.message) || qsTr("切换原生窗口失败"), true);
            }
            onRebootDevice: {
                var r = sidecar.rebootDevice(root.activePlatform, root.selectedDeviceId);
                if (r && r.ok) root.showToast(qsTr("正在重启设备..."), false);
                else root.showToast((r && r.message) || qsTr("重启失败"), true);
            }
            onNavBack: root.handleSendKey("back")
            onNavHome: root.handleSendKey("home")
            onNavRecents: root.handleSendKey("recents")
            onToggleDrawer: root.drawerOpen = !root.drawerOpen
        }

        // Collapsible Advanced Tools Drawer
        EmulatorToolsDrawer {
            visible: root.drawerOpen && root.width >= 680
            Layout.fillHeight: true
            theme: root.themeColors
            activePlatform: root.activePlatform
            hasRunningDevice: root.hasRunningDevice
            activeTab: root.drawerTab
            packages: root.packages
            snapshots: root.snapshots
            scripts: root.scripts
            recording: root.recording
            replayingScriptId: root.replayingScriptId
            logLines: root.logLines
            deviceFiles: root.deviceFiles
            shellOutput: root.shellOutput

            onActiveTabChanged: root.drawerTab = activeTab
            onCloseRequested: root.drawerOpen = false
            onRefreshPackagesRequested: {
                var r = sidecar.listPackages(root.activePlatform, root.selectedDeviceId);
                if (r && r.ok) root.packages = Helpers.toList(r.packages);
                else root.showToast((r && r.message) || qsTr("读取应用列表失败"), true);
            }
            onInstallPackageBrowseRequested: pkgPickerDialog.open()
            onLaunchPackageRequested: function(pkg) {
                var r = sidecar.launchPackage(root.activePlatform, root.selectedDeviceId, pkg);
                if (r && r.ok) root.showToast(qsTr("已启动应用: ") + pkg, false);
                else root.showToast((r && r.message) || qsTr("启动应用失败"), true);
            }
            onUninstallPackageRequested: function(pkg) {
                var r = sidecar.uninstallPackage(root.activePlatform, root.selectedDeviceId, pkg);
                if (r && r.ok) {
                    root.showToast(qsTr("已卸载应用: ") + pkg, false);
                    var lp = sidecar.listPackages(root.activePlatform, root.selectedDeviceId);
                    if (lp && lp.ok) root.packages = Helpers.toList(lp.packages);
                } else root.showToast((r && r.message) || qsTr("卸载失败"), true);
            }
            onSetGpsRequested: function(lat, lon) {
                if (root.isRemoteMacIos && root.selectedRemoteMacId) {
                    sidecar.callRemoteIos(root.selectedRemoteMacId, "gps", { udid: root.selectedDeviceId, lat: lat, lon: lon }, null);
                    root.showToast(qsTr("已设置远程 iOS GPS 定位"), false);
                    return;
                }
                var r = sidecar.setGps(root.activePlatform, root.selectedDeviceId, lat, lon);
                if (r && r.ok) root.showToast(qsTr("虚拟定位已更新"), false);
                else root.showToast((r && r.message) || qsTr("设置定位失败"), true);
            }
            onSetBatteryRequested: function(level, chg) {
                var r = sidecar.setBattery(root.selectedDeviceId, level, chg);
                if (r && r.ok) root.showToast(qsTr("电量已更新"), false);
                else root.showToast((r && r.message) || qsTr("设置电量失败"), true);
            }
            onShakeRequested: {
                var r = sidecar.shake(root.activePlatform, root.selectedDeviceId);
                if (r && r.ok) root.showToast(qsTr("已触发摇一摇传感器"), false);
                else root.showToast((r && r.message) || qsTr("摇一摇失败"), true);
            }
            onSaveSnapshotRequested: function(name) {
                var r = sidecar.saveSnapshot(root.selectedDeviceId, name);
                if (r && r.ok) root.showToast(qsTr("快照已保存: ") + name, false);
                else root.showToast((r && r.message) || qsTr("保存快照失败"), true);
            }
            onLoadSnapshotRequested: function(name) {
                var r = sidecar.loadSnapshot(root.selectedDeviceId, name);
                if (r && r.ok) root.showToast(qsTr("快照已恢复: ") + name, false);
                else root.showToast((r && r.message) || qsTr("恢复快照失败"), true);
            }
            onStartRecordingRequested: function(name) {
                sidecar.startRecording(root.activePlatform, name);
                root.recording = true;
                root.showToast(qsTr("开始录制操作脚本"), false);
            }
            onStopRecordingRequested: {
                var r = sidecar.stopRecording();
                root.recording = false;
                if (r && r.ok) {
                    root.scripts = Helpers.toList(r.scripts);
                    root.showToast(qsTr("操作脚本已保存"), false);
                }
            }
            onPlayScriptRequested: function(sid, loops, spd, intMs) {
                var r = sidecar.playScript(root.activePlatform, root.selectedDeviceId, sid, loops, spd, intMs);
                if (r && r.ok) {
                    root.replayingScriptId = sid;
                    root.showToast(qsTr("开始回放操作脚本"), false);
                } else root.showToast((r && r.message) || qsTr("回放失败"), true);
            }
            onStopReplayRequested: {
                sidecar.stopReplay();
                root.replayingScriptId = "";
                root.showToast(qsTr("已停止脚本回放"), false);
            }
            onDeleteScriptRequested: function(sid) {
                var r = sidecar.deleteScript(sid);
                if (r) root.scripts = Helpers.toList(r.scripts);
            }
            onRefreshLogsRequested: function(filter) {
                if (root.isRemoteMacIos && root.selectedRemoteMacId) {
                    sidecar.callRemoteIos(root.selectedRemoteMacId, "logs", { udid: root.selectedDeviceId, filter: filter }, function(r) {
                        if (r && r.ok) root.logLines = Helpers.toList(r.lines);
                    });
                    return;
                }
                var r = sidecar.readLogs(root.activePlatform, root.selectedDeviceId, filter, 200);
                if (r && r.ok) root.logLines = Helpers.toList(r.lines);
                else root.showToast((r && r.message) || qsTr("读取日志失败"), true);
            }
            onRefreshFilesRequested: function(dir) {
                var r = sidecar.listFiles(root.activePlatform, root.selectedDeviceId, dir);
                if (r && r.ok) root.deviceFiles = Helpers.toList(r.files);
                else root.showToast((r && r.message) || qsTr("读取目录失败"), true);
            }
            onOpenSharedFolderRequested: function(kind) { sidecar.openSharedFolder(kind); }
            onPullFileRequested: function(rp) {
                var r = sidecar.pullFile(root.activePlatform, root.selectedDeviceId, rp, "");
                if (r && r.ok) root.showToast(qsTr("文件已拉取到共享目录"), false);
                else root.showToast((r && r.message) || qsTr("拉取文件失败"), true);
            }
            onRunShellRequested: function(cmd) {
                var r = sidecar.shell(root.activePlatform, root.selectedDeviceId, cmd);
                if (r && r.ok) root.shellOutput = String(r.stdout || qsTr("(命令执行完成，无输出)"));
                else root.shellOutput = String((r && r.message) || qsTr("命令执行失败"));
            }
        }
    }

    function cleanupBeforeUnload() {
        root._unloading = true;
        root._stateGen++;
        root._keymapGen++;
        if (typeof sidecar.clearPendingCallbacks === "function") sidecar.clearPendingCallbacks();
    }

    Component.onCompleted: {
        Qt.callLater(function() { if (!root._unloading) root.refreshAllState(); });
    }
    Component.onDestruction: cleanupBeforeUnload()
}
