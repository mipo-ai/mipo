import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "DevProxyHelpers.js" as Helpers

Rectangle {
    id: root
    property var appManifest: ({})
    signal notifyRequested(string message)

    DevProxySidecarBridge { id: devProxySidecar; appId: "mipo.devproxy" }

    readonly property bool isDark: typeof themeManager !== "undefined" ? themeManager.dark : true
    readonly property var tc: (typeof themeManager !== "undefined" && themeManager.colors) ? themeManager.colors : ({})
    readonly property color cBg: tc.canvas || (isDark ? "#070B16" : "#F3F6FC")
    readonly property color cSidebar: tc.sidebar || (isDark ? "#090E1C" : "#F6F8FD")
    readonly property color cCard: tc.surface || (isDark ? "#0E1529" : "#FFFFFF")
    readonly property color cCardAlt: tc.surfaceRaised || (isDark ? "#131C35" : "#F7F9FE")
    readonly property color cCardSelected: tc.accentSurfaceStrong || (isDark ? "#1C2A57" : "#DDE5FF")
    readonly property color cHover: tc.hover || (isDark ? "#1A2544" : "#E8EEFA")
    readonly property color cBorder: tc.border || (isDark ? "#202C4D" : "#DDE4F2")
    readonly property color cBorderStrong: tc.borderStrong || (isDark ? "#314372" : "#C2CEE6")
    readonly property color cText: tc.text || (isDark ? "#F3F6FE" : "#0F172A")
    readonly property color cTextSec: tc.textSecondary || (isDark ? "#CBD5EC" : "#36425C")
    readonly property color cMuted: tc.muted || (isDark ? "#8A99BC" : "#61708F")
    readonly property color cAccent: tc.accent || (isDark ? "#6382FF" : "#3D5AF1")
    readonly property color cAccentHover: tc.accentHover || (isDark ? "#7B97FF" : "#2F4AE0")
    readonly property color cAccentSoft: tc.accentSurface || (isDark ? "#141D3D" : "#EDF1FF")
    readonly property color cSuccess: tc.success || (isDark ? "#42C49E" : "#1D8A6B")
    readonly property color cSuccessSoft: tc.successSurface || (isDark ? "#0F2426" : "#E8F7F2")
    readonly property color cWarning: tc.warning || (isDark ? "#F5C469" : "#B87A14")
    readonly property color cWarningSoft: tc.warningSurface || (isDark ? "#241D14" : "#FDF5E4")
    readonly property color cDanger: tc.danger || (isDark ? "#E86A7D" : "#C83E52")
    readonly property color cDangerSoft: tc.dangerSurface || (isDark ? "#281520" : "#FCECEF")
    readonly property color cCyan: tc.info || (isDark ? "#68A8FF" : "#2B6BE0")
    readonly property color cCyanSoft: tc.infoSurface || (isDark ? "#101E38" : "#EBF3FF")
    readonly property string monoFont: Qt.platform.os === "osx" ? "Menlo" : (Qt.platform.os === "windows" ? "Consolas" : "monospace")

    color: cBg
    clip: true

    // Navigation (0: 应用列表, 1: 代理与设置)
    property int activeNavIndex: 0

    // User-Configurable Local Dev Proxy Address (default pairs with MIPO Sniffer on 8888)
    property string proxyHost: "127.0.0.1"
    property int proxyPort: 8888
    property string proxyMode: "auto" // "auto" | "manual"
    property bool proxyLocked: false
    property bool proxyScanning: false
    property bool separateProxyUrls: false
    property string customHttpProxy: "http://127.0.0.1:8888"
    property string customSocksProxy: "socks5://127.0.0.1:8888"
    property string noProxyList: Helpers.defaultNoProxyList()
    property bool restartRunningOnInject: true

    // Real Protocol-Verified Proxy Probe Status
    property bool localProxyDetected: false
    property bool currentProtocolVerified: false
    property string currentProxyKind: ""
    property int detectedLatencyMs: 0
    property string detectedProxySource: ""
    property var detectedOpenPorts: []
    property string activeDetectReqId: ""
    property bool activeDetectNotify: false
    property bool activeDetectAutoFill: false

    // Per-App Proxy State & Persisted User Overrides
    property var localApps: []
    property var customApps: []
    property var appOverrides: ({})
    property string appSearchQuery: ""
    property string appCategoryFilter: "all"
    property bool showCustomAppBar: false
    property string customAppNameInput: ""
    property string customAppPathInput: ""
    property string activePreset: ""

    // Real Operation Logs & Feedback
    property var routerLogs: []
    property string statusToast: ""

    // ProxyBridge System-Level Process Proxy Engine
    property var proxyBridgeStatus: ({})

    function appTileColor(appItem) { return Helpers.appTileColor(appItem, cAccent); }
    function appMonogram(appItem) { return Helpers.appMonogram(appItem); }
    function categoryAppCount(catId) { return Helpers.categoryAppCount(localApps, catId); }
    function filteredLocalApps() { return Helpers.filterLocalApps(localApps, appCategoryFilter, appSearchQuery); }

    function effectiveHttpProxy() {
        return Helpers.buildEffectiveProxyUrls({
            proxyHost: root.proxyHost,
            proxyPort: root.proxyPort,
            separateProxyUrls: root.separateProxyUrls,
            customHttpProxy: root.customHttpProxy,
            customSocksProxy: root.customSocksProxy
        }).httpProxy;
    }

    function effectiveSocksProxy() {
        return Helpers.buildEffectiveProxyUrls({
            proxyHost: root.proxyHost,
            proxyPort: root.proxyPort,
            separateProxyUrls: root.separateProxyUrls,
            customHttpProxy: root.customHttpProxy,
            customSocksProxy: root.customSocksProxy
        }).socksProxy;
    }

    function configStoragePath() {
        if (typeof appRegistry === "undefined" || !appRegistry.appsRootPath) return "";
        return appRegistry.appsRootPath() + "/.mipo-devproxy-config.json";
    }

    function loadRouterConfig() {
        var path = configStoragePath();
        if (!path || typeof appRegistry.readTextFile !== "function") return;
        var res = appRegistry.readTextFile(path);
        if (!res || !res.ok || !res.content) return;
        try {
            var parsed = JSON.parse(String(res.content));
            if (!parsed || typeof parsed !== "object") return;
            if (parsed.proxyHost !== undefined) root.proxyHost = Helpers.normalizeHost(parsed.proxyHost);
            if (parsed.proxyPort !== undefined) root.proxyPort = Helpers.normalizePort(parsed.proxyPort, 8888);
            if (parsed.proxyMode === "auto" || parsed.proxyMode === "manual") root.proxyMode = parsed.proxyMode;
            if (parsed.proxyLocked !== undefined) root.proxyLocked = Boolean(parsed.proxyLocked);
            if (parsed.separateProxyUrls !== undefined) root.separateProxyUrls = Boolean(parsed.separateProxyUrls);
            if (parsed.customHttpProxy !== undefined) root.customHttpProxy = String(parsed.customHttpProxy || "");
            if (parsed.customSocksProxy !== undefined) root.customSocksProxy = String(parsed.customSocksProxy || "");
            if (parsed.noProxyList !== undefined && String(parsed.noProxyList).trim().length > 0) {
                var loadedNoProxy = String(parsed.noProxyList).trim();
                if (loadedNoProxy === Helpers.legacyDefaultNoProxyList()) {
                    root.noProxyList = Helpers.defaultNoProxyList();
                } else {
                    root.noProxyList = loadedNoProxy;
                }
            }
            if (parsed.restartRunningOnInject !== undefined) root.restartRunningOnInject = Boolean(parsed.restartRunningOnInject);
            if (Array.isArray(parsed.customApps)) root.customApps = parsed.customApps;
            if (parsed.appOverrides && typeof parsed.appOverrides === "object") root.appOverrides = parsed.appOverrides;
        } catch (e) {}
    }

    function saveRouterConfig() {
        var path = configStoragePath();
        if (!path || typeof appRegistry.writeTextFile !== "function") return;
        appRegistry.writeTextFile(path, JSON.stringify({
            proxyHost: root.proxyHost,
            proxyPort: root.proxyPort,
            proxyMode: root.proxyMode,
            proxyLocked: root.proxyLocked,
            separateProxyUrls: root.separateProxyUrls,
            customHttpProxy: root.customHttpProxy,
            customSocksProxy: root.customSocksProxy,
            noProxyList: root.noProxyList,
            restartRunningOnInject: root.restartRunningOnInject,
            customApps: root.customApps,
            appOverrides: root.appOverrides
        }, null, 2));
    }

    function showToast(msg) {
        statusToast = String(msg || "");
        toastTimer.restart();
        root.notifyRequested(statusToast);
    }

    function appendLog(level, msg) {
        var now = new Date();
        var hh = String(now.getHours()).padStart(2, "0");
        var mm = String(now.getMinutes()).padStart(2, "0");
        var ss = String(now.getSeconds()).padStart(2, "0");
        routerLogs = [{ time: hh + ":" + mm + ":" + ss, level: level, msg: msg }].concat(routerLogs.slice(0, 59));
    }

    function proxyBridgeApi() {
        return devProxySidecar.proxyBridge;
    }

    function refreshProxyBridgeStatus() {
        if (root._unloading) return;
        var api = proxyBridgeApi();
        if (api && typeof api.statusAsync === "function") {
            api.statusAsync();
            return;
        }
        proxyBridgeStatus = (api && typeof api.status === "function") ? (api.status() || ({})) : ({});
    }

    function proxyBridgeSupported() {
        if (!proxyBridgeStatus || proxyBridgeStatus.supported === undefined) return Qt.platform.os === "osx";
        return Boolean(proxyBridgeStatus.supported);
    }

    function proxyBridgeInstalled() {
        return Boolean(proxyBridgeStatus && proxyBridgeStatus.installed);
    }

    function proxyBridgeStateCode() {
        if (!proxyBridgeStatus || proxyBridgeStatus.state === undefined) return 0;
        return Number(proxyBridgeStatus.state);
    }

    function proxyBridgeStateLabel() {
        if (!proxyBridgeStatus || proxyBridgeStatus.installed === undefined) return qsTr("检测中");
        if (!proxyBridgeStatus.installed) return qsTr("未安装");
        if (proxyBridgeStatus.loginStarted) return qsTr("登录自启运行中");
        switch (proxyBridgeStateCode()) {
        case 1: return qsTr("启动中");
        case 2: return qsTr("运行中");
        case 3: return qsTr("等待系统授权");
        case 4: return qsTr("运行异常");
        case 5: return qsTr("外部实例运行中");
        default: return proxyBridgeStatus.profileSaved ? qsTr("已保存 · 未运行") : qsTr("未配置");
        }
    }

    function proxyBridgeStateTone() {
        if (!proxyBridgeStatus || proxyBridgeStatus.installed === undefined) return "accent";
        if (!proxyBridgeStatus.installed) return "warning";
        if (proxyBridgeStatus.loginStarted || proxyBridgeStateCode() === 2) return "success";
        if (proxyBridgeStateCode() === 1 || proxyBridgeStateCode() === 3
                || proxyBridgeStateCode() === 5) return "warning";
        if (proxyBridgeStateCode() === 4) return "danger";
        return "neutral";
    }

    function proxyBridgeLogTail(maxLines) {
        var raw = String((proxyBridgeStatus && proxyBridgeStatus.log) || "").trim();
        if (!raw) return "";
        var lines = raw.split("\n");
        var take = Math.max(1, maxLines || 6);
        return lines.slice(Math.max(0, lines.length - take)).join("\n");
    }

    function proxyBridgeRuleApps() {
        var chosen = selectedLocalApps();
        var out = [];
        var skipped = 0;
        var valid = /^[A-Za-z0-9][A-Za-z0-9_.-]*$/;
        for (var i = 0; i < chosen.length; i++) {
            var item = chosen[i];
            var bundleId = String(item.bundleId || "").trim();
            if (!bundleId || bundleId.indexOf("custom.") === 0 || !valid.test(bundleId)) {
                skipped++;
                continue;
            }
            out.push({ bundleId: bundleId, name: item.name, mode: item.mode || "dev_enhanced", selected: true });
        }
        return { apps: out, skipped: skipped };
    }

    function saveProxyBridgeRules(silent) {
        var api = proxyBridgeApi();
        if (!api) {
            if (!silent) showToast(qsTr("当前环境不支持系统级进程代理引擎"));
            return false;
        }
        var picked = proxyBridgeRuleApps();
        if (picked.apps.length === 0) {
            if (!silent) showToast(qsTr("请先勾选至少一个具有真实 Bundle ID 的应用"));
            return false;
        }
        var res = api.saveProfile({ proxyUrl: effectiveHttpProxy(), apps: picked.apps, noProxy: root.noProxyList });
        appendLog(res.ok ? "INFO" : "WARN", "[ProxyBridge] " + (res.message || ""));
        if (!silent) showToast(res.message || (res.ok ? qsTr("已保存系统级进程代理规则") : qsTr("保存进程代理规则失败")));
        if (res.ok && picked.skipped > 0) {
            appendLog("WARN", qsTr("[ProxyBridge] 已跳过 ") + picked.skipped + qsTr(" 个没有真实 Bundle ID 的自定义应用"));
        }
        refreshProxyBridgeStatus();
        return Boolean(res.ok);
    }

    function startProxyBridge(silent) {
        var api = proxyBridgeApi();
        if (!api) return false;
        var res = api.start();
        appendLog(res.ok ? "INFO" : "WARN", "[ProxyBridge] " + (res.message || ""));
        if (!silent) showToast(res.message || (res.ok ? qsTr("已提交引擎启动请求") : qsTr("启动系统级引擎失败")));
        refreshProxyBridgeStatus();
        return Boolean(res.ok);
    }

    function stopProxyBridge() {
        var api = proxyBridgeApi();
        if (!api) return;
        var res = api.stop();
        appendLog(res.ok ? "INFO" : "WARN", "[ProxyBridge] " + (res.message || ""));
        showToast(res.message || (res.ok ? qsTr("已提交停止请求") : qsTr("停止系统级引擎失败")));
        refreshProxyBridgeStatus();
    }

    function setProxyBridgeAutoStart(enabled) {
        var api = proxyBridgeApi();
        if (!api) return;
        var res = api.setAutoStart(Boolean(enabled));
        appendLog(res.ok ? "INFO" : "WARN", "[ProxyBridge] " + (res.message || ""));
        showToast(res.message || (res.ok ? qsTr("已更新开机自启设置") : qsTr("更新开机自启失败")));
        refreshProxyBridgeStatus();
    }

    function openProxyBridgeApp() {
        var api = proxyBridgeApi();
        if (!api) return;
        var res = api.openApplication();
        if (!res.ok) showToast(res.message || qsTr("无法打开 ProxyBridge"));
        refreshProxyBridgeStatus();
    }

    function startProxyBridgeRouting() {
        refreshProxyBridgeStatus();
        if (!proxyBridgeSupported()) {
            showToast(qsTr("当前平台暂不支持系统级进程代理引擎"));
            return;
        }
        if (!proxyBridgeInstalled()) {
            showToast(qsTr("未检测到 ProxyBridge，请先安装官方应用"));
            activeNavIndex = 1;
            return;
        }
        if (!saveProxyBridgeRules(true)) {
            activeNavIndex = 1;
            return;
        }
        startProxyBridge(false);
    }

    function protocolKindBadge(kind) {
        var k = String(kind || "").toLowerCase();
        if (k === "mixed") return "HTTP + SOCKS5";
        if (k === "socks" || k === "socks5") return "SOCKS5";
        if (k === "http" || k === "https") return "HTTP / HTTPS";
        return qsTr("未验证");
    }

    function setProxyMode(mode) {
        var m = (mode === "manual") ? "manual" : "auto";
        root.proxyMode = m;
        saveRouterConfig();
        if (m === "auto" && !root.proxyLocked) {
            requestAsyncProxyDetect(false, true);
        }
    }

    function setProxyLocked(locked) {
        root.proxyLocked = Boolean(locked);
        saveRouterConfig();
        appendLog("INFO", root.proxyLocked
                  ? qsTr("[Proxy Lock] 已锁定代理配置，自动检测将不会覆盖：") + root.proxyHost + ":" + root.proxyPort
                  : qsTr("[Proxy Lock] 已解除代理锁定"));
        showToast(root.proxyLocked ? qsTr("已锁定当前代理，自动检测不会覆盖") : qsTr("已解除代理锁定"));
    }

    function applyProxyHostPort(hostVal, portVal, notifyUser) {
        root.proxyHost = Helpers.normalizeHost(hostVal);
        root.proxyPort = Helpers.normalizePort(portVal, root.proxyPort);
        if (!root.separateProxyUrls) {
            root.customHttpProxy = "http://" + root.proxyHost + ":" + root.proxyPort;
            root.customSocksProxy = "socks5://" + root.proxyHost + ":" + root.proxyPort;
        }
        saveRouterConfig();
        requestAsyncProxyDetect(Boolean(notifyUser), false);
    }

    function handleProxyDetectResult(st, notifyUser, allowAutoFill) {
        root.proxyScanning = false;
        if (!st || typeof st !== "object") {
            root.localProxyDetected = false;
            root.currentProtocolVerified = false;
            root.currentProxyKind = "";
            root.detectedLatencyMs = 0;
            root.detectedProxySource = root.proxyHost + ":" + root.proxyPort + qsTr(" 未检测到有效代理");
            return;
        }
        var rawOpen = (st.openPorts && typeof st.openPorts === "object" && typeof st.openPorts.length === "number") ? st.openPorts : [];
        var openList = [];
        for (var oi = 0; oi < rawOpen.length; oi++) openList.push(rawOpen[oi]);
        root.detectedOpenPorts = openList;
        var verifiedList = [];
        for (var k = 0; k < openList.length; k++) {
            if (openList[k] && openList[k].protocolVerified) {
                verifiedList.push(openList[k]);
            }
        }
        var configuredVerified = false;
        var configuredLat = 0;
        var configuredLabel = "";
        var configuredKind = "";
        for (var i = 0; i < openList.length; i++) {
            var cand = openList[i];
            if (Number(cand.port) === Number(root.proxyPort)
                    && String(cand.host || "127.0.0.1") === String(root.proxyHost)) {
                configuredVerified = Boolean(cand.protocolVerified);
                configuredLat = Number(cand.latencyMs || 1);
                configuredLabel = String(cand.label || "");
                configuredKind = String(cand.kind || "");
                break;
            }
        }
        var canOverwrite = !root.proxyLocked && (allowAutoFill || root.proxyMode === "auto");
        if (canOverwrite && !configuredVerified && verifiedList.length > 0) {
            var top = verifiedList[0];
            root.proxyHost = Helpers.normalizeHost(top.host || root.proxyHost);
            root.proxyPort = Helpers.normalizePort(top.port, root.proxyPort);
            root.customHttpProxy = String(st.httpProxy || ("http://" + root.proxyHost + ":" + root.proxyPort));
            root.customSocksProxy = String(st.socksProxy || ("socks5://" + root.proxyHost + ":" + root.proxyPort));
            root.separateProxyUrls = (root.customHttpProxy !== ("http://" + root.proxyHost + ":" + root.proxyPort))
                || (root.customSocksProxy !== ("socks5://" + root.proxyHost + ":" + root.proxyPort));
            configuredVerified = true;
            configuredLat = Number(top.latencyMs || 1);
            configuredLabel = String(top.label || "");
            configuredKind = String(top.kind || "");
            saveRouterConfig();
            appendLog("INFO", qsTr("[Auto Detect] 已自动切换至协议已验证代理：") + (configuredLabel || (root.proxyHost + ":" + root.proxyPort)) + " [" + protocolKindBadge(configuredKind) + "]");
        }
        root.localProxyDetected = configuredVerified;
        root.currentProtocolVerified = configuredVerified;
        root.currentProxyKind = configuredVerified ? configuredKind : "";
        root.detectedLatencyMs = configuredVerified ? configuredLat : 0;
        root.detectedProxySource = configuredVerified
            ? ((configuredLabel ? (configuredLabel + " · ") : "") + root.proxyHost + ":" + root.proxyPort + " [" + protocolKindBadge(configuredKind) + "] (" + configuredLat + " ms)")
            : (root.proxyHost + ":" + root.proxyPort + qsTr(" 未通过代理协议验证"));
        if (notifyUser) {
            appendLog(configuredVerified ? "INFO" : "WARN",
                      "[Proxy Check] " + root.detectedProxySource + " · HTTP=" + effectiveHttpProxy() + " · SOCKS5=" + effectiveSocksProxy());
            if (configuredVerified) {
                showToast(qsTr("代理协议验证通过：") + root.detectedProxySource);
            } else if (root.proxyLocked && verifiedList.length > 0) {
                showToast(qsTr("当前锁定代理未就绪（检测到 ") + verifiedList.length + qsTr(" 个可用代理，因已锁定未自动覆盖）"));
            } else {
                showToast(qsTr("未检测到通过协议验证的本地代理，可启动本地代理软件或手动填写地址"));
            }
        }
    }

    function requestAsyncProxyDetect(notifyUser, allowAutoFill) {
        root.proxyScanning = true;
        var reqId = "det-" + Date.now() + "-" + Math.floor(Math.random() * 10000);
        root.activeDetectReqId = reqId;
        root.activeDetectNotify = Boolean(notifyUser);
        root.activeDetectAutoFill = Boolean(allowAutoFill);
        devProxySidecar.detectLocalProxyStatusAsync(root.proxyHost, root.proxyPort, reqId);
    }

    function testLocalProxyStatus(silent) {
        requestAsyncProxyDetect(!silent, root.proxyMode === "auto" && !root.proxyLocked);
    }

    function applyDetectedPort(portVal, hostOverride, forceSwitch) {
        if (root.proxyLocked && !forceSwitch) {
            showToast(qsTr("代理已锁定，请先解锁后再切换地址"));
            return;
        }
        var h = hostOverride ? Helpers.normalizeHost(hostOverride) : root.proxyHost;
        var p = Helpers.normalizePort(portVal, root.proxyPort);
        root.proxyHost = h;
        root.proxyPort = p;
        root.separateProxyUrls = false;
        root.customHttpProxy = "http://" + h + ":" + p;
        root.customSocksProxy = "socks5://" + h + ":" + p;
        saveRouterConfig();
        requestAsyncProxyDetect(false, false);
        appendLog("INFO", qsTr("[Local Proxy] 已一键切换本地代理为 ") + h + ":" + p);
        showToast(qsTr("已将本地代理设为 ") + h + ":" + p);
    }

    function autoDetectAndFillProxy() {
        if (root.proxyLocked) {
            appendLog("INFO", qsTr("[Port Scan] 重新检测本机代理（当前配置已锁定，不会自动覆盖）"));
            requestAsyncProxyDetect(true, false);
        } else {
            requestAsyncProxyDetect(true, true);
        }
    }

    property bool appsScanning: false
    property string activeAppScanReqId: ""
    property bool initialProxyDetectPending: false
    property int appScanRetryCount: 0

    function applyScannedLocalApps(scanned) {
        var merged = [];
        var seenIds = {};
        for (var i = 0; i < customApps.length; i++) {
            var ca = customApps[i];
            if (!ca || !ca.id) continue;
            var caOv = appOverrides[ca.id] || null;
            seenIds[ca.id] = true;
            merged.push({
                id: ca.id,
                name: ca.name,
                processName: ca.processName,
                bundleId: ca.bundleId || ca.id,
                bundlePath: ca.bundlePath || "",
                executablePath: ca.executablePath || ca.bundlePath || "",
                version: ca.version || "Custom",
                category: Helpers.normalizeCategory(ca.category || "ide"),
                categoryLabel: ca.categoryLabel || qsTr("自定义应用"),
                mode: caOv && caOv.mode ? caOv.mode : (ca.mode || "dev_enhanced"),
                optimizationNote: ca.optimizationNote || qsTr("自定义应用：注入进程环境变量与 --proxy-server 参数"),
                devEnhanced: Boolean(ca.devEnhanced !== false),
                injectChromiumFlag: (caOv && caOv.injectChromiumFlag !== undefined) ? Boolean(caOv.injectChromiumFlag) : Boolean(ca.injectChromiumFlag !== false),
                selected: (caOv && caOv.selected !== undefined) ? Boolean(caOv.selected) : Boolean(ca.selected !== false),
                running: false,
                isCustom: true
            });
        }
        var list = (scanned && typeof scanned.length === "number") ? scanned : [];
        for (var j = 0; j < list.length; j++) {
            var item = list[j];
            if (!item || seenIds[item.id]) continue;
            var cleanName = String(item.name || "").trim();
            if (!cleanName || cleanName.indexOf("\uFFFD") >= 0) continue;
            var ov = appOverrides[item.id] || null;
            var normCat = Helpers.normalizeCategory(item.category);
            var defaultSelected = (normCat === "ide" || String(item.name || "").toLowerCase().indexOf("code") >= 0);
            merged.push({
                id: item.id,
                name: item.name,
                processName: item.processName,
                bundleId: item.bundleId,
                bundlePath: item.bundlePath,
                executablePath: item.executablePath,
                version: item.version,
                category: normCat,
                categoryLabel: item.categoryLabel,
                mode: ov && ov.mode ? ov.mode : (item.recommendedMode || "dev_enhanced"),
                optimizationNote: item.optimizationNote,
                devEnhanced: Boolean(item.devEnhanced),
                injectChromiumFlag: (ov && ov.injectChromiumFlag !== undefined) ? Boolean(ov.injectChromiumFlag) : Boolean(item.injectChromiumFlag),
                selected: (ov && ov.selected !== undefined) ? Boolean(ov.selected) : defaultSelected,
                running: Boolean(item.running),
                isCustom: false
            });
        }
        localApps = merged;
    }

    function refreshLocalSystemApps() {
        var reqId = "apps-" + Date.now() + "-" + Math.floor(Math.random() * 100000);
        root.activeAppScanReqId = reqId;
        root.appsScanning = true;
        if (typeof devProxySidecar.scanLocalSystemAppsAsync === "function") {
            devProxySidecar.scanLocalSystemAppsAsync(reqId);
        } else {
            var scanned = devProxySidecar.scanLocalSystemApps();
            root.appsScanning = false;
            applyScannedLocalApps(scanned);
        }
    }

    function selectedLocalApps() {
        var out = [];
        for (var i = 0; i < localApps.length; i++) if (localApps[i].selected) out.push(localApps[i]);
        return out;
    }

    function updateLocalAppField(appId, fieldName, value) {
        if (fieldName === "selected") activePreset = "";
        var nextOverrides = Object.assign({}, appOverrides);
        var entry = Object.assign({}, nextOverrides[appId] || {});
        entry[fieldName] = value;
        nextOverrides[appId] = entry;
        appOverrides = nextOverrides;

        var next = [];
        for (var i = 0; i < localApps.length; i++) {
            var copy = Object.assign({}, localApps[i]);
            if (copy.id === appId) copy[fieldName] = value;
            next.push(copy);
        }
        localApps = next;
        saveRouterConfig();
    }

    function selectAppsByPreset(preset) {
        activePreset = (preset === "ide" || preset === "dev_all" || preset === "browser") ? preset : "";
        var nextOverrides = Object.assign({}, appOverrides);
        var next = [];
        var count = 0;
        for (var i = 0; i < localApps.length; i++) {
            var copy = Object.assign({}, localApps[i]);
            if (preset === "all") {
                if (appCategoryFilter === "all" || copy.category === appCategoryFilter) copy.selected = true;
            } else if (preset === "none") {
                copy.selected = false;
            } else if (preset === "ide") {
                copy.selected = (copy.category === "ide" || copy.devEnhanced);
                if (copy.selected) { copy.mode = "dev_enhanced"; copy.injectChromiumFlag = true; }
            } else if (preset === "dev_all") {
                copy.selected = (copy.category === "ide" || copy.category === "api_dev");
            } else if (preset === "browser") {
                copy.selected = (copy.category === "browser");
            }
            if (copy.selected) count++;
            var entry = Object.assign({}, nextOverrides[copy.id] || {});
            entry.selected = copy.selected;
            entry.mode = copy.mode;
            entry.injectChromiumFlag = copy.injectChromiumFlag;
            nextOverrides[copy.id] = entry;
            next.push(copy);
        }
        appOverrides = nextOverrides;
        localApps = next;
        saveRouterConfig();
        showToast(qsTr("已按方案勾选 ") + count + qsTr(" 个本机应用"));
    }

    function launchSingleAppWithProxy(appItem) {
        var httpUrl = effectiveHttpProxy();
        var socksUrl = effectiveSocksProxy();
        var res = devProxySidecar.launchAppWithProxy({
            name: appItem.name,
            processName: appItem.processName,
            bundleId: appItem.bundleId || "",
            executablePath: appItem.executablePath,
            bundlePath: appItem.bundlePath,
            mode: appItem.mode || "dev_enhanced",
            proxyHost: root.proxyHost,
            proxyPort: root.proxyPort,
            httpProxy: httpUrl,
            socksProxy: socksUrl,
            proxyKind: root.currentProxyKind,
            separateProxyUrls: root.separateProxyUrls,
            noProxy: root.noProxyList,
            injectChromiumFlag: Boolean(appItem.injectChromiumFlag),
            restartIfRunning: root.restartRunningOnInject
        });
        var msg = res.message || (res.ok ? (qsTr("已注入本地代理启动 ") + appItem.name) : qsTr("启动失败"));
        appendLog(res.ok ? "INFO" : "WARN", "[Dev Proxy] " + msg);
        showToast(msg);
        refreshLocalSystemApps();
        if (res.ok) postLaunchRefreshTimer.restart();
    }

    function launchSelectedAppsBatch() {
        var chosen = selectedLocalApps();
        if (chosen.length === 0) { showToast(qsTr("请先在下方列表勾选至少一个本机应用")); return; }
        var res = devProxySidecar.launchAppsBatchWithProxy(chosen, {
            proxyHost: root.proxyHost,
            proxyPort: root.proxyPort,
            httpProxy: effectiveHttpProxy(),
            socksProxy: effectiveSocksProxy(),
            proxyKind: root.currentProxyKind,
            separateProxyUrls: root.separateProxyUrls,
            noProxy: root.noProxyList,
            restartIfRunning: root.restartRunningOnInject
        });
        var summary = res.message || "";
        appendLog(res.ok ? "INFO" : "WARN", "[Batch Launcher] " + summary);
        showToast(summary);
        refreshLocalSystemApps();
        if (res.ok) postLaunchRefreshTimer.restart();
    }

    function exportBatchProxyScript() {
        var chosen = selectedLocalApps();
        if (chosen.length === 0) { showToast(qsTr("请先勾选要生成启动脚本的应用")); return; }
        var res = devProxySidecar.exportProxyLauncherScript({
            apps: chosen,
            proxyHost: root.proxyHost,
            proxyPort: root.proxyPort,
            proxyKind: root.currentProxyKind,
            separateProxyUrls: root.separateProxyUrls,
            noProxy: root.noProxyList
        });
        var msg = res.message || qsTr("导出脚本完成");
        appendLog(res.ok ? "INFO" : "WARN", "[Script Exporter] " + msg);
        showToast(msg);
    }

    function addCustomLocalApp() {
        var name = customAppNameInput.trim();
        var path = customAppPathInput.trim();
        if (path.length === 0) { showToast(qsTr("请输入应用路径或可执行文件名称")); return; }
        var proc = path.split("/").pop().split("\\").pop().replace(/\.app$/i, "");
        if (name.length === 0) name = proc;
        var item = {
            id: "custom." + proc.toLowerCase() + "." + Date.now(),
            name: name,
            processName: proc,
            bundleId: "custom." + proc.toLowerCase(),
            bundlePath: path,
            executablePath: path.endsWith(".app") ? (path + "/Contents/MacOS/" + proc) : path,
            version: "Custom",
            category: "ide",
            categoryLabel: qsTr("自定义应用"),
            mode: "dev_enhanced",
            optimizationNote: qsTr("自定义应用：向进程树注入 HTTP_PROXY / ALL_PROXY 与 --proxy-server 参数"),
            devEnhanced: true,
            injectChromiumFlag: true,
            selected: true
        };
        customApps = [item].concat(customApps);
        saveRouterConfig();
        refreshLocalSystemApps();
        customAppNameInput = "";
        customAppPathInput = "";
        showCustomAppBar = false;
        appendLog("INFO", qsTr("[Custom App] 已添加自定义应用：") + name + " (" + path + ")");
        showToast(qsTr("已添加自定义应用：") + name);
    }

    function removeCustomLocalApp(appId) {
        var nextCustom = [];
        for (var i = 0; i < customApps.length; i++) {
            if (customApps[i].id !== appId) nextCustom.push(customApps[i]);
        }
        customApps = nextCustom;
        var nextOverrides = Object.assign({}, appOverrides);
        delete nextOverrides[appId];
        appOverrides = nextOverrides;
        saveRouterConfig();
        refreshLocalSystemApps();
        showToast(qsTr("已移除自定义应用"));
    }

    Connections {
        target: devProxySidecar
        ignoreUnknownSignals: true
        function onProxyBridgeStateChanged() { root.refreshProxyBridgeStatus(); }
        function onProxyBridgeStatusLoaded(status) {
            if (root._unloading) return;
            root.proxyBridgeStatus = status || ({});
        }
        function onLocalProxyStatusDetected(requestId, status) {
            if (root._unloading) return;
            if (root.activeDetectReqId && requestId !== root.activeDetectReqId) return;
            root.handleProxyDetectResult(status, root.activeDetectNotify, root.activeDetectAutoFill);
        }
        function onLocalSystemAppsScanned(requestId, apps, ok, errMsg) {
            if (root._unloading) return;
            if (root.activeAppScanReqId && requestId !== root.activeAppScanReqId) return;
            root.appsScanning = false;
            if (!ok && root.appScanRetryCount < 1) {
                root.appScanRetryCount += 1;
                appScanRetryTimer.restart();
                return;
            }
            if (ok) {
                root.appScanRetryCount = 0;
                root.applyScannedLocalApps(apps);
            } else {
                if (root.localApps.length === 0) root.applyScannedLocalApps([]);
                if (errMsg) root.appendLog("WARN", "[App Scan] " + errMsg);
            }
            if (root.initialProxyDetectPending) {
                root.initialProxyDetectPending = false;
                root.refreshProxyBridgeStatus();
                root.requestAsyncProxyDetect(false, root.proxyMode === "auto" && !root.proxyLocked);
            }
        }
    }

    Timer {
        id: appScanRetryTimer
        interval: 600
        repeat: false
        onTriggered: root.refreshLocalSystemApps()
    }

    Connections {
        target: (typeof localeManager !== "undefined") ? localeManager : null
        ignoreUnknownSignals: true
        function onLanguageChanged() {
            root.refreshLocalSystemApps();
            root.requestAsyncProxyDetect(false, false);
        }
    }

    property bool _unloading: false
    function cleanupBeforeUnload() {
        root._unloading = true;
        appScanRetryTimer.stop();
        if (typeof devProxySidecar !== "undefined" && devProxySidecar && typeof devProxySidecar.clearPendingCallbacks === "function") {
            devProxySidecar.clearPendingCallbacks();
        }
        if (postLaunchRefreshTimer) postLaunchRefreshTimer.stop();
    }

    Component.onCompleted: {
        loadRouterConfig();
        // Scan local apps FIRST (fast, async) so it never queues behind slow port probing!
        root.initialProxyDetectPending = true;
        root.appScanRetryCount = 0;
        refreshLocalSystemApps();
    }
    Component.onDestruction: cleanupBeforeUnload()

    Timer { id: toastTimer; interval: 4000; repeat: false; onTriggered: root.statusToast = "" }
    Timer { id: postLaunchRefreshTimer; interval: 1400; repeat: false; onTriggered: root.refreshLocalSystemApps() }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        // Top Navigation & Action Bar
        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 52
            color: root.cSidebar
            Rectangle { anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom; height: 1; color: root.cBorder }

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 18
                anchors.rightMargin: 18
                spacing: 12

                RowLayout {
                    spacing: 8
                    Rectangle {
                        Layout.preferredWidth: 28; Layout.preferredHeight: 28; radius: 8
                        gradient: Gradient {
                            GradientStop { position: 0.0; color: "#4f46e5" }
                            GradientStop { position: 1.0; color: "#06b6d4" }
                        }
                        Label { anchors.centerIn: parent; text: "🛡"; font.pixelSize: 14 }
                    }
                    Label { text: qsTr("开发代理启动器"); color: root.cText; font.pixelSize: 15; font.bold: true }
                }

                Rectangle {
                    radius: 9
                    color: root.cCardAlt
                    border.color: root.cBorder
                    border.width: 1
                    Layout.preferredHeight: 34
                    Layout.preferredWidth: segRow.implicitWidth + 8
                    RowLayout {
                        id: segRow
                        anchors.centerIn: parent
                        spacing: 4
                        DevProxyButton {
                            ctx: root
                            text: qsTr("应用列表 (") + root.selectedLocalApps().length + ")"
                            compact: true
                            variant: root.activeNavIndex === 0 ? "primary" : "ghost"
                            onClicked: root.activeNavIndex = 0
                        }
                        DevProxyButton {
                            ctx: root
                            text: qsTr("代理与设置")
                            compact: true
                            variant: root.activeNavIndex === 1 ? "primary" : "ghost"
                            onClicked: root.activeNavIndex = 1
                        }
                    }
                }

                Item { Layout.fillWidth: true }

                DevProxyBadge {
                    ctx: root
                    text: root.separateProxyUrls
                        ? qsTr("独立 HTTP / SOCKS5")
                        : (root.proxyHost + ":" + root.proxyPort + (root.localProxyDetected ? (" · " + root.detectedLatencyMs + "ms") : qsTr(" · 未监听")))
                    tone: root.localProxyDetected ? "success" : "warning"
                    MouseArea {
                        anchors.fill: parent
                        cursorShape: Qt.PointingHandCursor
                        onClicked: root.activeNavIndex = 1
                    }
                }

                DevProxyButton {
                    ctx: root
                    visible: root.proxyBridgeSupported()
                    text: (root.proxyBridgeStateCode() === 2 || root.proxyBridgeStatus.loginStarted) ? qsTr("🛡 停止系统代理") : qsTr("🛡 系统级代理")
                    compact: true
                    variant: (root.proxyBridgeStateCode() === 2 || root.proxyBridgeStatus.loginStarted) ? "danger" : "success"
                    onClicked: {
                        if (root.proxyBridgeStateCode() === 2 || root.proxyBridgeStatus.loginStarted) root.stopProxyBridge();
                        else root.startProxyBridgeRouting();
                    }
                }

                DevProxyButton {
                    ctx: root
                    text: qsTr("🚀 批量启动 (") + root.selectedLocalApps().length + ")"
                    compact: true
                    variant: "primary"
                    onClicked: root.launchSelectedAppsBatch()
                }
            }
        }

        // Top Toast Notification Bar
        Rectangle {
            visible: root.statusToast.length > 0
            Layout.fillWidth: true
            Layout.preferredHeight: 36
            color: root.cSuccessSoft
            border.color: root.cSuccess
            border.width: 1
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 18
                anchors.rightMargin: 18
                spacing: 10
                DevProxyBadge { ctx: root; text: qsTr("提示"); tone: "success" }
                Label {
                    text: root.statusToast
                    color: root.cText
                    font.pixelSize: 12
                    font.bold: true
                    elide: Text.ElideRight
                    Layout.fillWidth: true
                }
                DevProxyButton {
                    ctx: root
                    text: qsTr("关闭")
                    compact: true
                    variant: "ghost"
                    onClicked: root.statusToast = ""
                }
            }
        }

        DevProxyAppsTab { ctx: root }
        DevProxyConfigTab { ctx: root }
    }
}
