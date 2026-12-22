import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "RemoteHelpers.js" as RemoteHelpers

Rectangle {
    id: root
    property var appManifest: ({})
    signal notifyRequested(string message)

    readonly property bool isDark: typeof themeManager !== "undefined" ? themeManager.dark : true
    readonly property string monoFont: Qt.platform.os === "osx" ? "Menlo" : (Qt.platform.os === "windows" ? "Consolas" : "monospace")

    readonly property var tc: (typeof themeManager !== "undefined" && themeManager.colors) ? themeManager.colors : ({})
    readonly property color cBg: tc.canvas || (isDark ? "#070B16" : "#F3F6FC")
    readonly property color cSidebar: tc.sidebar || (isDark ? "#090E1C" : "#F6F8FD")
    readonly property color cPanel: tc.surface || (isDark ? "#0E1529" : "#FFFFFF")
    readonly property color cPanelAlt: tc.surfaceRaised || (isDark ? "#131C35" : "#F7F9FE")
    readonly property color cCard: tc.surfaceElevated || (isDark ? "#182342" : "#EEF2FA")
    readonly property color cHover: tc.hover || (isDark ? "#1A2544" : "#E8EEFA")
    readonly property color cBorder: tc.border || (isDark ? "#202C4D" : "#DDE4F2")
    readonly property color cBorderStrong: tc.borderStrong || (isDark ? "#314372" : "#C2CEE6")
    readonly property color cText: tc.text || (isDark ? "#F3F6FE" : "#0F172A")
    readonly property color cTextSec: tc.textSecondary || (isDark ? "#CBD5EC" : "#36425C")
    readonly property color cMuted: tc.muted || (isDark ? "#8A99BC" : "#61708F")
    readonly property color cAccent: tc.accent || (isDark ? "#6382FF" : "#3D5AF1")
    readonly property color cAccentHover: tc.accentHover || (isDark ? "#7B97FF" : "#2F4AE0")
    readonly property color cAccentSoft: tc.accentSurface || (isDark ? "#141D3D" : "#EDF1FF")
    readonly property color cAccentBorder: tc.accentBorder || (isDark ? "#3B529E" : "#A8B9F8")
    readonly property color cSuccess: tc.success || (isDark ? "#42C49E" : "#1D8A6B")
    readonly property color cSuccessSoft: tc.successSurface || (isDark ? "#0F2426" : "#E8F7F2")
    readonly property color cWarning: tc.warning || (isDark ? "#F5C469" : "#B87A14")
    readonly property color cWarningSoft: tc.warningSurface || (isDark ? "#241D14" : "#FDF5E4")
    readonly property color cDanger: tc.danger || (isDark ? "#E86A7D" : "#C83E52")
    readonly property color cDangerSoft: tc.dangerSurface || (isDark ? "#281520" : "#FCECEF")
    readonly property color cCyan: tc.info || (isDark ? "#68A8FF" : "#2B6BE0")
    readonly property color cCyanSoft: tc.infoSurface || (isDark ? "#101E38" : "#EBF3FF")

    color: cBg
    clip: true

    // Account Devices & Session State
    property var devicesList: []
    property string selfDeviceId: ""
    property string selfDeviceName: ""
    property string selectedDeviceId: ""
    property bool targetOnline: true
    property bool devicesLoading: false
    property string devicesError: ""
    property bool devicesLocalOnly: false
    property bool dispatchingDevicesRequest: false
    property string devicesAccountKey: ""

    // Agents & Custom Tools
    property var customAgents: []
    property var agentsList: RemoteHelpers.defaultAgents()
    property string selectedAgentId: "desktop"
    property bool showAddAgentDrawer: false
    property string customAgentName: ""
    property string customAgentCli: ""

    // Workspace & Composer State
    property var recentProjects: []
    property var remoteEnvironments: []
    property string selectedEnvId: "native"
    property string selectedDistro: ""
    property string currentProjectDir: ""
    property string currentChannel: "gui" // gui | auto | cli
    property string currentUiStyle: "codex" // codex | antigravity
    property string viewMode: "window" // window (ToDesk Desktop default) | terminal | agent | diff | mirror
    property bool remoteDesktopConnected: false
    property bool sidebarCollapsed: false
    property string remoteHostOs: ""
    property string remoteHostName: ""
    property string desktopTextInput: ""

    // Persistent Full-Duplex Stream State (v3 Headless Engine)
    property bool streamConnected: false
    property string streamMode: "" // "" | "local" | "relay"
    property bool screenStreaming: false
    property int streamCmdSeq: 0

    // Interactive PTY Terminal State
    property var ptySessions: []
    property string activePtyId: ""
    property var ptyOutputById: ({})
    property var ptySeqById: ({})

    // Structured Streaming AI Agent State
    property string activeAgentSessionId: ""
    property bool agentRunning: false
    property string agentProtocol: ""
    property var agentEvents: []
    property var pendingPermissions: []
    property int agentLastSeq: 0
    property bool useWorktreeForAgent: false

    // Git Worktree & Diff Review State
    property bool gitIsRepo: false
    property bool gitUnsupported: false
    property string gitBranch: ""
    property string gitRepoRoot: ""
    property var gitFiles: []
    property var gitWorktrees: []
    property int gitTotalChanged: 0
    property int gitTotalAdditions: 0
    property int gitTotalDeletions: 0
    property string selectedDiffFile: ""
    property var gitDiffLines: []
    property bool gitLoading: false

    // Mobile Web / PWA Companion Modal State
    property bool mobileModalOpen: false
    property string remoteWebUrl: ""
    property bool mobileUrlCopied: false
    property string draftText: ""
    property int draftSyncedLength: 0
    property string lastInjectedEcho: ""
    property bool liveMirrorDraft: true
    property bool autoSubmitOnSend: true
    property bool sending: false

    // Remote Dir Browser
    property bool dirBrowserOpen: false
    property string dirBrowserPath: ""
    property bool _unloading: false
    property string dirBrowserParent: ""
    property var dirBrowserRoots: []
    property var dirBrowserEntries: []

    // Screen Info & 3-Mode Remote Desktop State (realtime / interval / manual)
    property bool screenPanelOpen: false
    property bool screenPanelWide: false
    property int screenTab: 0
    property string screenRefreshMode: "realtime" // "realtime" | "interval" | "manual"
    property int streamTargetFps: 12
    property var displaysList: []
    property int selectedDisplayIndex: 0
    property bool autoClipboardSync: true
    property real measuredFps: 0
    property int _fpsFrameCount: 0
    property bool _pendingRealtimeStreamStart: false
    property string remoteWindowTitle: ""
    property string remoteOutputFeed: qsTr("// 等待首次连接或点击「读取远程文本」同步状态")
    property string lastSnapshotDataUrl: ""
    property string lastSnapshotMeta: ""
    property string lastFrameHash: ""
    property bool lastFrameUnchanged: false
    property string lastCaptureScope: "desktop"
    property int snapshotMaxWidth: 1280
    property int snapshotQuality: 60
    property int snapshotIntervalSec: 0
    property bool snapshotLoading: false
    property bool followRefreshEnabled: true
    property int fixedRefreshIntervalMs: 2000
    property bool calibratingAnchor: false
    property var inputAnchorsByKey: ({})
    property var windowsList: []
    property string selectedWindowId: "desktop"
    property string selectedWindowTitle: ""
    property int burstStep: 0

    // Conversations, Dialogs & Bandwidth Telemetry
    property var sessionsByKey: ({}) // key -> { messages: [], projectDir, channel, uiStyle, conversationId, conversationTitle }
    property var deviceProjectDirs: ({}) // deviceId -> last valid projectDir
    property int deviceSwitchGen: 0
    property var currentMessages: []
    property var remoteDialogs: []
    property var conversationsList: []
    property string activeConversationId: ""
    property string activeConversationTitle: ""
    property bool autoPollPaused: false
    property string statusBanner: ""
    property bool statusError: false
    property string statusPermissionPane: ""
    property real totalBytesSent: 0
    property real totalBytesReceived: 0
    property int elapsedSeconds: 1
    property var transferLogs: []
    property var pendingCallbacks: ({})
    property string pendingDevicesReqId: ""

    function activeSessionKey() {
        return (selectedDeviceId || "local") + "::" + selectedAgentId + "::" + (activeConversationId || "default");
    }

    function anchorKey() {
        return (selectedDeviceId || "local") + "::" + selectedAgentId + "::" + (selectedWindowId || "auto");
    }
    function currentInputAnchor() { return inputAnchorsByKey[anchorKey()] || null; }
    function setInputAnchor(x, y) {
        var next = Object.assign({}, inputAnchorsByKey);
        next[anchorKey()] = { x: x, y: y };
        inputAnchorsByKey = next;
        calibratingAnchor = false;
        statusError = false;
        statusBanner = qsTr("已标定该窗口输入框位置（发送长指令时将自动先点选此处）");
    }
    function clearInputAnchor() {
        var next = Object.assign({}, inputAnchorsByKey);
        delete next[anchorKey()];
        inputAnchorsByKey = next;
    }

    function activeAgentObj() {
        for (var i = 0; i < agentsList.length; i++) {
            if (agentsList[i].id === selectedAgentId) return agentsList[i];
        }
        return agentsList[0] || RemoteHelpers.defaultAgents()[0];
    }

    function selectedDeviceLabel() {
        for (var i = 0; i < devicesList.length; i++) {
            if (devicesList[i].deviceId === selectedDeviceId) {
                return devicesList[i].name || devicesList[i].deviceId;
            }
        }
        return selfDeviceName || qsTr("本机直连");
    }

    function isSelfSelectedOffline() {
        for (var i = 0; i < devicesList.length; i++) {
            if (devicesList[i].deviceId === selectedDeviceId) {
                return Boolean(devicesList[i].isSelf) && !devicesList[i].online;
            }
        }
        return selectedDeviceId.length === 0 || selectedDeviceId === "local";
    }

    function isSelectedDeviceLocal() {
        for (var i = 0; i < devicesList.length; i++) {
            if (devicesList[i].deviceId === selectedDeviceId) {
                return Boolean(devicesList[i].isSelf);
            }
        }
        return selectedDeviceId.length === 0 || selectedDeviceId === "local";
    }

    function saveCurrentSessionState() {
        var copy = Object.assign({}, sessionsByKey);
        copy[activeSessionKey()] = { messages: currentMessages, projectDir: currentProjectDir, channel: currentChannel, uiStyle: currentUiStyle };
        sessionsByKey = copy;
    }

    function loadSessionForCurrentKey() {
        var saved = sessionsByKey[activeSessionKey()];
        var ag = activeAgentObj();
        currentMessages = saved ? (saved.messages || []) : [];
        if (saved && saved.projectDir) currentProjectDir = saved.projectDir;
        currentChannel = (saved && saved.channel) || ag.defaultChannel || "gui";
        currentUiStyle = (saved && saved.uiStyle) || ag.defaultStyle || "codex";
    }

    function recordTransfer(actionName, bytesIn, bytesOut, ok) {
        totalBytesSent += Number(bytesOut || 0);
        totalBytesReceived += Number(bytesIn || 0);
        var now = new Date();
        var t = String(now.getHours()).padStart(2, "0") + ":" + String(now.getMinutes()).padStart(2, "0") + ":" + String(now.getSeconds()).padStart(2, "0");
        transferLogs = [{ time: t, action: actionName, detail: (ok ? "" : "ERR · ") + RemoteHelpers.formatBytes(Number(bytesOut || 0) + Number(bytesIn || 0)) }].concat(transferLogs.slice(0, 49));
    }

    function invokeRemote(action, payload, cb) {
        var payloadObj = payload || ({});
        var estimatedOut = 96;
        try { estimatedOut = JSON.stringify(payloadObj).length + 72; } catch (e) {}

        var canBridge = typeof memoryBridge !== "undefined" && memoryBridge && memoryBridge.ready;
        var useLocal = isSelectedDeviceLocal() || isSelfSelectedOffline() || selectedDeviceId.length < 8;
        if (canBridge) {
            var method = useLocal ? "remote.local.dispatch" : "remote.agent.call";
            var rpcParams = useLocal
                ? { action: action, payload: payloadObj }
                : { deviceId: selectedDeviceId, action: action, payload: payloadObj };
            var reqId = memoryBridge.call(method, rpcParams);
            var nextMap = Object.assign({}, pendingCallbacks);
            nextMap[String(reqId)] = { action: action, cb: cb, estimatedOut: estimatedOut, local: useLocal };
            pendingCallbacks = nextMap;
            return;
        }

        if (typeof appRegistry === "undefined" || !appRegistry.remoteAgentDispatch) {
            statusError = true;
            statusBanner = qsTr("本地调测桥不可用，请登录 MIPO 账号或检查客户端版本");
            if (cb) cb({ ok: false, message: statusBanner });
            return;
        }
        var localRes = appRegistry.remoteAgentDispatch(action, payloadObj);
        var estimatedIn = 128;
        try { estimatedIn = JSON.stringify(localRes).length; } catch (e2) {}
        recordTransfer(action + qsTr(" (本地直连)"), estimatedIn, estimatedOut, localRes && localRes.ok !== false);
        if (cb) cb(localRes);
    }

    function connectRemoteStream() {
        var canBridge = typeof memoryBridge !== "undefined" && memoryBridge && memoryBridge.ready;
        if (!canBridge) return;
        var useLocal = isSelectedDeviceLocal() || isSelfSelectedOffline() || selectedDeviceId.length < 8;
        if (!useLocal && !targetOnline) return;
        streamConnected = false;
        screenStreaming = false;
        memoryBridge.call("remote.stream.connect", {
            deviceId: useLocal ? "local" : selectedDeviceId,
            local: useLocal
        });
    }

    function disconnectRemoteStream() {
        if (screenStreaming) stopScreenStream();
        streamConnected = false;
        streamMode = "";
        var canBridge = typeof memoryBridge !== "undefined" && memoryBridge && memoryBridge.ready;
        if (canBridge) memoryBridge.call("remote.stream.disconnect", {});
    }

    function sendStreamCommand(action, payload, cb) {
        var canBridge = typeof memoryBridge !== "undefined" && memoryBridge && memoryBridge.ready;
        if (streamConnected && canBridge && !cb) {
            streamCmdSeq += 1;
            var reqTag = "sc-" + streamCmdSeq;
            memoryBridge.call("remote.stream.send", {
                id: reqTag,
                reqId: reqTag,
                action: action,
                payload: payload || ({})
            });
            return;
        }
        invokeRemote(action, payload, cb);
    }

    function switchViewMode(mode) {
        if (viewMode === mode) return;
        if (screenStreaming) stopScreenStream();
        viewMode = mode;
        statusBanner = "";
        statusError = false;
        statusPermissionPane = "";
        if (mode === "window") {
            if (selectedAgentId !== "desktop") {
                listWindows();
            }
            if (remoteDesktopConnected) {
                captureRemoteSnapshot(true);
            }
        } else if (mode === "terminal") {
            refreshPtySessions();
        } else if (mode === "diff") {
            refreshGitStatus(false);
        }
    }

    // --- Git Worktree Isolation & Diff Review Actions ---
    function clearGitState() {
        gitIsRepo = false;
        gitUnsupported = false;
        gitBranch = "";
        gitRepoRoot = "";
        gitFiles = [];
        gitWorktrees = [];
        gitTotalChanged = 0;
        gitTotalAdditions = 0;
        gitTotalDeletions = 0;
        selectedDiffFile = "";
        gitDiffLines = [];
        gitLoading = false;
    }

    function isUnsupportedRemoteError(res) {
        if (!res) return false;
        var code = String(res.errorCode || "").toUpperCase();
        var msg = String(res.message || "");
        var low = msg.toLowerCase();
        return code === "UNSUPPORTED_ACTION" || code === "METHOD_NOT_FOUND"
            || msg.indexOf("\u4e0d\u652f\u6301\u7684\u8fdc\u7a0b\u64cd\u4f5c") >= 0
            || msg.indexOf("\u7248\u672c\u8f83\u65e7") >= 0
            || low.indexOf("unsupported") >= 0
            || low.indexOf("unknown action") >= 0;
    }

    function refreshGitStatus(silent) {
        if (!currentProjectDir) {
            if (!silent) clearGitState();
            return;
        }
        var gen = deviceSwitchGen;
        if (!silent) gitLoading = true;
        invokeRemote("git_status", { projectDir: currentProjectDir }, function(res) {
            if (gen !== root.deviceSwitchGen) return;
            gitLoading = false;
            if (!res || res.ok === false) {
                if (isUnsupportedRemoteError(res)) {
                    gitUnsupported = true;
                    gitIsRepo = false;
                    return;
                }
                if (!silent) {
                    statusError = true;
                    statusBanner = (res && res.message) ? String(res.message) : qsTr("读取 Git 状态失败");
                }
                return;
            }
            gitUnsupported = false;
            gitIsRepo = res.isGitRepo === true;
            if (!gitIsRepo) {
                gitBranch = "";
                gitRepoRoot = "";
                gitFiles = [];
                gitWorktrees = [];
                gitTotalChanged = 0;
                gitTotalAdditions = 0;
                gitTotalDeletions = 0;
                gitDiffLines = [];
                return;
            }
            gitBranch = String(res.branch || "");
            gitRepoRoot = String(res.repoRoot || currentProjectDir);
            gitFiles = RemoteHelpers._toList(res.files);
            gitWorktrees = RemoteHelpers._toList(res.worktrees);
            gitTotalChanged = Number(res.totalChanged || 0);
            gitTotalAdditions = Number(res.totalAdditions || 0);
            gitTotalDeletions = Number(res.totalDeletions || 0);
            if (viewMode === "diff") refreshGitDiff(selectedDiffFile);
        });
    }

    function refreshGitDiff(file) {
        selectedDiffFile = String(file || "");
        if (!currentProjectDir || !gitIsRepo) {
            gitDiffLines = [];
            return;
        }
        var gen = deviceSwitchGen;
        gitLoading = true;
        invokeRemote("git_diff", {
            projectDir: currentProjectDir,
            file: selectedDiffFile
        }, function(res) {
            if (gen !== root.deviceSwitchGen) return;
            gitLoading = false;
            if (!res || res.ok === false) {
                gitDiffLines = [];
                return;
            }
            var raw = String(res.diff || "");
            gitDiffLines = raw.trim().length > 0 ? raw.split("\n") : [];
        });
    }

    function createRemoteWorktree(name) {
        if (!currentProjectDir) return;
        gitLoading = true;
        invokeRemote("worktree_create", {
            projectDir: currentProjectDir,
            name: String(name || "").trim()
        }, function(res) {
            gitLoading = false;
            if (!res || res.ok === false) {
                statusError = true;
                statusBanner = (res && res.message) ? String(res.message) : qsTr("创建隔离 Worktree 失败");
                return;
            }
            statusError = false;
            statusBanner = qsTr("已创建隔离 Worktree 分支：") + String(res.branch || "");
            if (res.path) setProjectDir(String(res.path));
            refreshGitStatus(false);
        });
    }

    function mergeRemoteWorktree(wtObj, removeAfter) {
        if (!wtObj || !wtObj.path) return;
        gitLoading = true;
        invokeRemote("worktree_merge", {
            projectDir: currentProjectDir,
            worktreePath: String(wtObj.path),
            removeAfterMerge: removeAfter === true
        }, function(res) {
            gitLoading = false;
            if (!res || res.ok === false) {
                statusError = true;
                statusBanner = (res && res.message) ? String(res.message) : qsTr("合并 Worktree 失败");
                return;
            }
            statusError = false;
            statusBanner = qsTr("已合并分支 ") + String(res.mergedBranch || "") + " -> " + String(res.targetBranch || "");
            if (removeAfter && res.mainRoot) setProjectDir(String(res.mainRoot));
            refreshGitStatus(false);
        });
    }

    function removeRemoteWorktree(wtObj, force) {
        if (!wtObj || !wtObj.path) return;
        gitLoading = true;
        invokeRemote("worktree_remove", {
            projectDir: currentProjectDir,
            worktreePath: String(wtObj.path),
            force: force === true
        }, function(res) {
            gitLoading = false;
            if (!res || res.ok === false) {
                if (!force && res && res.errorCode === "WORKTREE_REMOVE_FAILED") {
                    removeRemoteWorktree(wtObj, true);
                    return;
                }
                statusError = true;
                statusBanner = (res && res.message) ? String(res.message) : qsTr("移除 Worktree 失败");
                return;
            }
            statusError = false;
            statusBanner = qsTr("已移除隔离 Worktree");
            if (res.mainRoot && String(currentProjectDir) === String(wtObj.path)) {
                setProjectDir(String(res.mainRoot));
            }
            refreshGitStatus(false);
        });
    }

    function copyMobileUrl() {
        if (!remoteWebUrl) return;
        mobileUrlCopyHelper.text = remoteWebUrl;
        mobileUrlCopyHelper.selectAll();
        mobileUrlCopyHelper.copy();
        mobileUrlCopied = true;
        mobileCopyResetTimer.restart();
    }

    function startScreenStream() {
        if (!streamConnected) {
            _pendingRealtimeStreamStart = true;
            connectRemoteStream();
            realtimeFallbackTimer.restart();
            return;
        }
        _pendingRealtimeStreamStart = false;
        realtimeFallbackTimer.stop();
        var ag = activeAgentObj();
        var desktopMode = selectedAgentId === "desktop" || selectedWindowId === "desktop";
        screenStreaming = true;
        followRefreshEnabled = false;
        sendStreamCommand("screen_stream_start", {
            agentId: desktopMode ? "desktop" : selectedAgentId,
            customAppName: (!desktopMode && ag.isCustom) ? ag.name : "",
            scope: desktopMode ? "desktop" : "window",
            windowId: desktopMode ? "desktop" : selectedWindowId,
            windowTitle: desktopMode ? "" : selectedWindowTitle,
            displayIndex: selectedDisplayIndex,
            maxWidth: snapshotMaxWidth,
            quality: snapshotQuality,
            fps: streamTargetFps
        });
    }

    function toggleScreenStream() {
        if (screenStreaming) {
            setScreenRefreshMode("manual");
        } else {
            setScreenRefreshMode("realtime");
        }
    }

    function stopScreenStream() {
        _pendingRealtimeStreamStart = false;
        realtimeFallbackTimer.stop();
        if (!screenStreaming) return;
        screenStreaming = false;
        sendStreamCommand("screen_stream_stop", {});
    }

    function setScreenRefreshMode(mode) {
        var next = (mode === "realtime" || mode === "interval" || mode === "manual") ? mode : "realtime";
        screenRefreshMode = next;
        if (next === "realtime") {
            followRefreshEnabled = false;
            burstRefreshTimer.stop();
            if (remoteDesktopConnected) {
                startScreenStream();
            }
        } else if (next === "interval") {
            stopScreenStream();
            followRefreshEnabled = true;
            if (fixedRefreshIntervalMs <= 0) fixedRefreshIntervalMs = 2000;
            if (remoteDesktopConnected) {
                captureRemoteSnapshot(true);
            }
        } else {
            stopScreenStream();
            followRefreshEnabled = false;
            burstRefreshTimer.stop();
        }
    }

    function cycleStreamFps() {
        if (streamTargetFps < 12) streamTargetFps = 12;
        else if (streamTargetFps < 20) streamTargetFps = 20;
        else streamTargetFps = 8;
        if (remoteDesktopConnected && screenRefreshMode === "realtime") {
            startScreenStream();
        }
    }

    // --- Interactive PTY Terminal Actions ---
    function refreshPtySessions() {
        invokeRemote("pty_list", {}, function(res) {
            if (!res || res.ok === false) return;
            var list = RemoteHelpers._toList(res.sessions);
            ptySessions = list;
            if (!activePtyId && list.length > 0) {
                selectPtySession(String(list[0].sessionId || ""));
            }
        });
    }

    function openPtySession(command, title) {
        invokeRemote("pty_open", {
            cwd: currentProjectDir,
            command: command || "",
            title: title || "",
            cols: 120,
            rows: 32
        }, function(res) {
            if (!res || res.ok === false) {
                statusError = true;
                statusBanner = (res && res.message) ? String(res.message) : qsTr("启动远程终端失败");
                return;
            }
            statusError = false;
            statusBanner = "";
            var sid = String(res.sessionId || "");
            var entry = {
                sessionId: sid,
                title: String(res.title || title || "shell"),
                cwd: String(res.cwd || currentProjectDir),
                alive: true
            };
            ptySessions = ptySessions.filter(function(s) { return String(s.sessionId) !== sid; }).concat([entry]);
            var mapCopy = Object.assign({}, ptyOutputById);
            if (mapCopy[sid] === undefined) mapCopy[sid] = "";
            ptyOutputById = mapCopy;
            activePtyId = sid;
        });
    }

    function selectPtySession(sid) {
        activePtyId = String(sid || "");
        if (!activePtyId) return;
        if (!ptyOutputById[activePtyId]) {
            invokeRemote("pty_read", { sessionId: activePtyId, sinceSeq: 0 }, function(res) {
                if (!res || res.ok === false) return;
                var mapCopy = Object.assign({}, ptyOutputById);
                mapCopy[activePtyId] = String(res.text || "");
                ptyOutputById = mapCopy;
                var seqCopy = Object.assign({}, ptySeqById);
                seqCopy[activePtyId] = Number(res.nextSeq || 0);
                ptySeqById = seqCopy;
            });
        }
    }

    function pollPtyFallback() {
        if (streamConnected || !activePtyId) return;
        var sid = activePtyId;
        var since = Number(ptySeqById[sid] || 0);
        invokeRemote("pty_read", { sessionId: sid, sinceSeq: since }, function(res) {
            if (!res || res.ok === false || sid !== activePtyId) return;
            var txt = String(res.text || "");
            if (txt.length > 0) {
                var mapCopy = Object.assign({}, ptyOutputById);
                var combined = String(mapCopy[sid] || "") + txt;
                if (combined.length > 120000) combined = combined.slice(combined.length - 120000);
                mapCopy[sid] = combined;
                ptyOutputById = mapCopy;
            }
            var seqCopy = Object.assign({}, ptySeqById);
            seqCopy[sid] = Number(res.nextSeq || since);
            ptySeqById = seqCopy;
        });
    }

    function pollAgentFallback() {
        if (streamConnected || !activeAgentSessionId || !agentRunning) return;
        var sid = activeAgentSessionId;
        invokeRemote("agent_events", { sessionId: sid, sinceSeq: agentLastSeq }, function(res) {
            if (!res || res.ok === false || sid !== activeAgentSessionId) return;
            var list = RemoteHelpers._toList(res.events);
            for (var i = 0; i < list.length; i++) {
                var row = list[i];
                var seq = Number(row.seq || 0);
                if (seq > agentLastSeq) {
                    agentLastSeq = seq;
                    handleRemoteStreamEvent({ payload: { kind: "agent_event", sessionId: sid, event: row.event } });
                }
            }
            if (res.status && res.status !== "running" && res.status !== "waiting_permission") {
                agentRunning = false;
            }
        });
    }

    function writePtyInput(data) {
        if (!activePtyId) return;
        sendStreamCommand("pty_write", { sessionId: activePtyId, data: String(data || "") });
    }

    function closePtySession(sid) {
        var targetSid = String(sid || "");
        if (!targetSid) return;
        invokeRemote("pty_close", { sessionId: targetSid }, function() {});
        ptySessions = ptySessions.filter(function(s) { return String(s.sessionId) !== targetSid; });
        var mapCopy = Object.assign({}, ptyOutputById);
        delete mapCopy[targetSid];
        ptyOutputById = mapCopy;
        if (activePtyId === targetSid) {
            activePtyId = ptySessions.length > 0 ? String(ptySessions[0].sessionId || "") : "";
        }
    }

    function clearActivePtyOutput() {
        if (!activePtyId) return;
        var mapCopy = Object.assign({}, ptyOutputById);
        mapCopy[activePtyId] = "";
        ptyOutputById = mapCopy;
    }

    // --- Structured Streaming AI Agent Actions ---
    function appendAgentTimeline(entry) {
        var list = agentEvents.slice();
        var t = String(entry.type || "");
        if ((t === "assistant_text" || t === "thinking") && list.length > 0 && list[list.length - 1].type === t) {
            var last = Object.assign({}, list[list.length - 1]);
            last.text = String(last.text || "") + String(entry.text || "");
            list[list.length - 1] = last;
        } else {
            list.push(entry);
        }
        if (list.length > 300) list = list.slice(list.length - 300);
        agentEvents = list;
    }

    function sendAgentPrompt(text) {
        var ag = activeAgentObj();
        statusError = false;
        statusBanner = "";
        appendAgentTimeline({
            type: "user",
            text: text,
            meta: (currentProjectDir ? currentProjectDir : "~") + " · " + ag.name
        });
        agentRunning = true;
        var doSend = function(sid) {
            invokeRemote("agent_send", {
                sessionId: sid,
                agentId: selectedAgentId,
                cliCommand: ag.cliCommand || "",
                projectDir: currentProjectDir,
                prompt: text
            }, function(res) {
                if (!res || res.ok === false) {
                    agentRunning = false;
                    var msg = (res && res.message) ? String(res.message) : qsTr("发送远程 Agent 任务失败");
                    statusError = true;
                    statusBanner = msg;
                    appendAgentTimeline({ type: "error", text: msg });
                    return;
                }
                if (res.sessionId) activeAgentSessionId = String(res.sessionId);
                if (res.protocol) agentProtocol = String(res.protocol);
            });
        };
        if (!activeAgentSessionId) {
            invokeRemote("agent_start", {
                agentId: selectedAgentId,
                cliCommand: ag.cliCommand || "",
                projectDir: currentProjectDir,
                useWorktree: useWorktreeForAgent,
                name: text.slice(0, 24)
            }, function(res) {
                if (!res || res.ok === false) {
                    agentRunning = false;
                    var msg = (res && res.message) ? String(res.message) : qsTr("启动远程 Agent 会话失败");
                    statusError = true;
                    statusBanner = msg;
                    appendAgentTimeline({ type: "error", text: msg });
                    return;
                }
                activeAgentSessionId = String(res.sessionId || "");
                agentProtocol = String(res.protocol || "");
                if (res.worktreePath) {
                    setProjectDir(String(res.worktreePath));
                    statusError = false;
                    statusBanner = qsTr("已自动创建隔离 Worktree 分支：") + String(res.worktreeBranch || "");
                    refreshGitStatus(true);
                }
                doSend(activeAgentSessionId);
            });
        } else {
            doSend(activeAgentSessionId);
        }
    }

    function stopAgentSession() {
        if (!activeAgentSessionId) { agentRunning = false; return; }
        invokeRemote("agent_stop", { sessionId: activeAgentSessionId }, function() {
            agentRunning = false;
            pendingPermissions = [];
        });
    }

    function resetAgentSession() {
        if (activeAgentSessionId) {
            invokeRemote("agent_close", { sessionId: activeAgentSessionId }, function() {});
        }
        activeAgentSessionId = "";
        agentProtocol = "";
        agentRunning = false;
        agentEvents = [];
        pendingPermissions = [];
        agentLastSeq = 0;
        statusBanner = "";
        statusError = false;
    }

    function approveAgentPermission(permObj, allow) {
        if (!permObj) return;
        var sid = String(permObj.sessionId || activeAgentSessionId);
        var rid = String(permObj.requestId || "");
        pendingPermissions = pendingPermissions.filter(function(p) { return String(p.requestId) !== rid; });
        invokeRemote("agent_approve", {
            sessionId: sid,
            requestId: rid,
            approve: allow === true
        }, function(res) {
            if (!res || res.ok === false) {
                statusError = true;
                statusBanner = (res && res.message) ? String(res.message) : qsTr("发送权限决策失败");
            }
        });
    }

    function handleRemoteStreamEvent(ev) {
        if (!ev || typeof ev !== "object") return;
        var p = (ev.payload && typeof ev.payload === "object") ? ev.payload : ev;
        var kind = String(p.kind || "");
        if (kind === "connected" || kind === "host_ready") {
            streamConnected = true;
            streamMode = String(ev.mode || p.mode || "relay");
            if (viewMode === "terminal") refreshPtySessions();
            if (remoteDesktopConnected && screenRefreshMode === "realtime" && (_pendingRealtimeStreamStart || !screenStreaming)) {
                startScreenStream();
            }
            return;
        }
        if (kind === "disconnected") {
            streamConnected = false;
            screenStreaming = false;
            return;
        }
        if (kind === "cmd_reply") {
            var cmdRes = p.result;
            var cmdAct = String(p.action || "");
            if (cmdRes && cmdRes.ok === false) {
                if (cmdAct === "window_click" || cmdAct === "mouse_down" || cmdAct === "mouse_up" || cmdAct === "mouse_move" || cmdAct === "window_scroll" || cmdAct === "window_key") {
                    statusError = true;
                    statusBanner = String(cmdRes.message || qsTr("远程操控失败"));
                    statusPermissionPane = cmdRes.permissionPane
                        ? String(cmdRes.permissionPane)
                        : (cmdRes.needsAccessibility ? "accessibility" : "");
                }
            } else if (cmdRes && cmdRes.ok === true && (cmdAct === "window_click" || cmdAct === "mouse_down" || cmdAct === "mouse_up")) {
                if (statusPermissionPane === "accessibility") {
                    statusPermissionPane = "";
                    statusError = false;
                    statusBanner = "";
                }
            }
            return;
        }
        if (kind === "pty_output") {
            var sid = String(p.sessionId || "");
            var chunk = String(p.chunk || "");
            if (!sid || !chunk) return;
            if (p.seq !== undefined) {
                var sCopy = Object.assign({}, ptySeqById);
                sCopy[sid] = Math.max(Number(sCopy[sid] || 0), Number(p.seq || 0));
                ptySeqById = sCopy;
            }
            var mapCopy = Object.assign({}, ptyOutputById);
            var combined = String(mapCopy[sid] || "") + chunk;
            if (combined.length > 120000) combined = combined.slice(combined.length - 120000);
            mapCopy[sid] = combined;
            ptyOutputById = mapCopy;
            recordTransfer("pty_stream", chunk.length, 0, true);
            return;
        }
        if (kind === "pty_exit") {
            var exitSid = String(p.sessionId || "");
            ptySessions = ptySessions.map(function(s) {
                return String(s.sessionId) === exitSid ? Object.assign({}, s, { alive: false }) : s;
            });
            var exitMap = Object.assign({}, ptyOutputById);
            exitMap[exitSid] = String(exitMap[exitSid] || "") + "\n[exit=" + (p.exitCode !== undefined ? p.exitCode : 0) + "]\n";
            ptyOutputById = exitMap;
            return;
        }
        if (kind === "agent_event") {
            var agSid = String(p.sessionId || "");
            if (activeAgentSessionId && agSid && agSid !== activeAgentSessionId) return;
            if (!activeAgentSessionId && agSid) activeAgentSessionId = agSid;
            if (p.seq !== undefined && Number(p.seq || 0) > agentLastSeq) agentLastSeq = Number(p.seq || 0);
            var ae = (p.event && typeof p.event === "object") ? p.event : ({});
            var et = String(ae.type || "");
            if (et === "assistant_text" || et === "thinking" || et === "tool_call" || et === "tool_result" || et === "error") {
                appendAgentTimeline(ae);
                if (et === "error") agentRunning = false;
            } else if (et === "turn_done") {
                agentRunning = false;
                pendingPermissions = [];
                if (ae.text && String(ae.text).trim().length > 0) {
                    var lastEv = agentEvents.length > 0 ? agentEvents[agentEvents.length - 1] : null;
                    if (!lastEv || lastEv.type !== "assistant_text") {
                        appendAgentTimeline({ type: "assistant_text", text: String(ae.text) });
                    }
                }
                refreshGitStatus(true);
            } else if (et === "permission_request") {
                var pr = {
                    sessionId: agSid,
                    requestId: String(ae.requestId || ""),
                    title: String(ae.title || qsTr("远程 Agent 请求执行操作")),
                    detail: String(ae.detail || ""),
                    options: RemoteHelpers._toList(ae.options)
                };
                pendingPermissions = pendingPermissions.filter(function(x) { return String(x.requestId) !== pr.requestId; }).concat([pr]);
            }
            return;
        }
        if (kind === "screen_frame") {
            snapshotLoading = false;
            if (p.frameHash) lastFrameHash = String(p.frameHash);
            if (p.windowId) selectedWindowId = String(p.windowId);
            if (p.windowTitle) selectedWindowTitle = String(p.windowTitle);
            lastCaptureScope = String(p.captureScope || "window");
            lastFrameUnchanged = p.unchanged === true;
            _fpsFrameCount += 1;
            if (statusPermissionPane === "screen") {
                statusPermissionPane = "";
                statusError = false;
                statusBanner = "";
            }
            if (!lastFrameUnchanged && p.dataUrl) {
                lastSnapshotDataUrl = String(p.dataUrl);
                var fpsPart = measuredFps > 0 ? (" · " + measuredFps.toFixed(0) + " FPS") : "";
                lastSnapshotMeta = (p.width || 0) + "×" + (p.height || 0) + " JPEG · " + RemoteHelpers.formatBytes(p.bytes || 0) + fpsPart + qsTr(" · 实时流");
                recordTransfer("screen_stream", Number(p.bytes || 0), 0, true);
            }
            return;
        }
        if (kind === "screen_error") {
            var errObj = (p.error && typeof p.error === "object") ? p.error : p;
            snapshotLoading = false;
            screenStreaming = false;
            statusError = true;
            statusBanner = String(errObj.message || p.message || qsTr("远程画面流中断"));
            statusPermissionPane = String(errObj.permissionPane || p.permissionPane || "");
        }
    }

    function refreshDevices() {
        var canBridge = typeof memoryBridge !== "undefined" && memoryBridge && memoryBridge.ready;
        if (canBridge) {
            devicesLoading = true;
            devicesError = "";
            pendingDevicesReqId = "";
            dispatchingDevicesRequest = true;
            var id = String(memoryBridge.call("remote.agent.devices", {}));
            dispatchingDevicesRequest = false;
            // requestStarted registers the id before call() can fail synchronously.
            if (devicesLoading && !pendingDevicesReqId) pendingDevicesReqId = id;
            return;
        }
        pendingDevicesReqId = "";
        devicesLoading = false;
        devicesError = qsTr("本地核心服务尚未就绪，连接恢复后将自动刷新设备。");
        if (!devicesList.length) populateFallbackLocalDevice();
    }

    function populateFallbackLocalDevice() {
        devicesLocalOnly = true;
        devicesList = [{ deviceId: "local", name: qsTr("本机工作台（本地直连）"), online: false, isSelf: true }];
        selectedDeviceId = "local";
        targetOnline = true;
        // Defer local probe out of Component.onCompleted so fallback sidecar calls
        // never run a nested QEventLoop during QML object creation.
        Qt.callLater(function() {
            if (!root._unloading && root.selectedDeviceId === "local") root.probeSelectedDevice();
        });
    }

    function clearAccountDevices() {
        disconnectRemoteStream();
        pendingDevicesReqId = "";
        devicesLoading = false;
        devicesList = [];
        selectedDeviceId = "";
        selfDeviceId = ""; selfDeviceName = "";
        deviceSwitchGen++;
        pendingCallbacks = ({});
        sessionsByKey = ({});
        deviceProjectDirs = ({});
        currentProjectDir = "";
        ptySessions = [];
        activePtyId = "";
        ptyOutputById = ({});
        activeAgentSessionId = "";
        agentProtocol = "";
        agentRunning = false;
        agentEvents = [];
        pendingPermissions = [];
        clearGitState();
        clearTargetWindowState();
    }

    function clearTargetWindowState() {
        windowsList = [];
        selectedWindowId = "desktop";
        selectedWindowTitle = "";
        lastFrameHash = "";
        lastFrameUnchanged = false;
        lastSnapshotDataUrl = "";
        lastSnapshotMeta = "";
        lastCaptureScope = "desktop";
        remoteDialogs = [];
        conversationsList = [];
        activeConversationId = "";
        activeConversationTitle = "";
        autoPollPaused = false;
    }

    function friendlyRemoteError(rawCode, rawMsg) {
        return RemoteHelpers.friendlyError(rawCode, rawMsg);
    }

    function connectRemoteDesktop(deviceId) {
        if (deviceId && deviceId !== selectedDeviceId) {
            selectDevice(deviceId);
        }
        if (!targetOnline && !isSelectedDeviceLocal()) {
            remoteDesktopConnected = false;
            return;
        }
        selectedAgentId = "desktop";
        selectedWindowId = "desktop";
        selectedWindowTitle = "";
        lastCaptureScope = "desktop";
        viewMode = "window";
        remoteDesktopConnected = true;
        refreshDisplays();
        captureRemoteSnapshot(true);
        if (screenRefreshMode === "realtime") {
            followRefreshEnabled = false;
            startScreenStream();
        } else if (screenRefreshMode === "interval") {
            followRefreshEnabled = true;
            if (fixedRefreshIntervalMs <= 0) fixedRefreshIntervalMs = 2000;
        } else {
            followRefreshEnabled = false;
        }
    }

    function disconnectRemoteDesktop() {
        stopScreenStream();
        remoteDesktopConnected = false;
        followRefreshEnabled = false;
        snapshotLoading = false;
        lastSnapshotDataUrl = "";
        lastFrameHash = "";
        lastFrameUnchanged = false;
        lastSnapshotMeta = "";
        measuredFps = 0;
        _fpsFrameCount = 0;
        burstRefreshTimer.stop();
    }

    function sendDesktopText(text, submitAfter) {
        var content = String(text || "");
        if (!content.trim() || sending) return;
        sending = true;
        invokeRemote("send_input", {
            agentId: "desktop",
            scope: "desktop",
            windowId: "desktop",
            windowTitle: "Desktop",
            channel: "gui",
            autoSubmit: submitAfter === true,
            text: content
        }, function(res) {
            sending = false;
            if (!res || res.ok === false) {
                statusError = true;
                statusBanner = (res && res.message) ? res.message : qsTr("发送远程文本失败");
                statusPermissionPane = (res && res.permissionPane)
                    ? String(res.permissionPane)
                    : (res && res.needsAccessibility ? "accessibility" : "");
                return;
            }
            statusError = false;
            statusPermissionPane = "";
            triggerPostActionBurst();
        });
    }

    function selectDevice(deviceId) {
        saveCurrentSessionState();
        if (selectedDeviceId && currentProjectDir) {
            var dirMap = Object.assign({}, deviceProjectDirs);
            dirMap[selectedDeviceId] = currentProjectDir;
            deviceProjectDirs = dirMap;
        }
        deviceSwitchGen += 1;
        selectedDeviceId = deviceId;
        targetOnline = false;
        for (var i = 0; i < devicesList.length; i++) {
            if (devicesList[i].deviceId === deviceId) {
                targetOnline = Boolean(devicesList[i].online || devicesList[i].isSelf);
                break;
            }
        }
        remoteHostOs = "";
        remoteHostName = "";
        selectedAgentId = "desktop";
        viewMode = "window";
        currentProjectDir = "";
        recentProjects = [];
        remoteEnvironments = [];
        selectedEnvId = "native";
        selectedDistro = "";
        agentsList = RemoteHelpers.mergeProbedAgents([], customAgents);
        remoteWindowTitle = "";
        clearTargetWindowState();
        ptySessions = [];
        activePtyId = "";
        ptyOutputById = ({});
        activeAgentSessionId = "";
        agentProtocol = "";
        agentRunning = false;
        agentEvents = [];
        pendingPermissions = [];
        clearGitState();
        dirBrowserOpen = false; dirBrowserPath = ""; dirBrowserParent = ""; dirBrowserRoots = []; dirBrowserEntries = [];
        statusBanner = ""; statusError = false; statusPermissionPane = "";
        loadSessionForCurrentKey();
        if (!currentProjectDir && deviceProjectDirs[deviceId]) currentProjectDir = String(deviceProjectDirs[deviceId]);
        if (!targetOnline && !isSelectedDeviceLocal()) {
            remoteDesktopConnected = false;
            disconnectRemoteStream();
            statusError = true;
            statusBanner = qsTr("目标设备当前离线，请在该电脑打开并登录 MIPO HUB 后点击「刷新设备」");
            remoteOutputFeed = qsTr("// 目标设备离线，无法建立远程连接");
            return;
        }
        remoteOutputFeed = qsTr("// 正在连接远程设备…");
        connectRemoteStream();
        probeSelectedDevice();
    }

    function selectAgent(agentId) {
        saveCurrentSessionState();
        if (selectedAgentId !== agentId) {
            activeAgentSessionId = "";
            agentProtocol = "";
            agentRunning = false;
            pendingPermissions = [];
        }
        selectedAgentId = agentId;
        clearTargetWindowState();
        loadSessionForCurrentKey();
        if (agentId === "desktop") {
            viewMode = "window";
            selectedWindowId = "desktop";
            lastCaptureScope = "desktop";
        }
        readRemoteOutput(false);
        if (viewMode === "window" && remoteDesktopConnected) captureRemoteSnapshot(true);
    }

    function addCustomAgent() {
        var name = customAgentName.trim();
        if (!name) return;
        var id = "custom-" + name.toLowerCase().replace(/[^a-z0-9_-]/g, "-");
        var entry = {
            id: id, name: name, shortTag: name.slice(0, 3).toUpperCase(), accent: "#8B5CF6",
            defaultStyle: currentUiStyle, defaultChannel: customAgentCli.trim() ? "cli" : "gui",
            description: customAgentCli.trim() ? ("CLI: " + customAgentCli.trim()) : qsTr("自定义桌面应用"),
            cliCommand: customAgentCli.trim(), installed: true, running: false, isCustom: true
        };
        customAgents = [entry].concat(customAgents.filter(function(a) { return a.id !== id; }));
        agentsList = RemoteHelpers.mergeProbedAgents([], customAgents);
        probeSelectedDevice();
        customAgentName = "";
        customAgentCli = "";
        showAddAgentDrawer = false;
        selectAgent(id);
    }

    function probeSelectedDevice() {
        if (root._unloading) return;
        var gen = deviceSwitchGen;
        var devId = selectedDeviceId;
        invokeRemote("probe", {}, function(res) {
            if (root._unloading || gen !== root.deviceSwitchGen || devId !== root.selectedDeviceId) return;
            if (!res || res.ok === false) {
                statusError = true;
                statusBanner = (res && res.message) ? res.message : qsTr("探测远程主机 Agent 工具失败");
                statusPermissionPane = (res && res.permissionPane) ? String(res.permissionPane) : "";
                remoteOutputFeed = qsTr("// 连接远程设备失败：") + statusBanner;
                return;
            }
            statusError = false;
            statusBanner = "";
            statusPermissionPane = "";
            remoteHostOs = String(res.os || "");
            remoteHostName = String(res.hostName || "");
            agentsList = RemoteHelpers.mergeProbedAgents(res.agents || [], customAgents);
            var hasSelected = false;
            for (var ai = 0; ai < agentsList.length; ai++) {
                if (agentsList[ai].id === selectedAgentId) { hasSelected = true; break; }
            }
            if (!hasSelected) {
                selectedAgentId = "desktop";
            }
            remoteEnvironments = RemoteHelpers._toList(res.environments);
            recentProjects = res.recentProjects || [];
            if (!currentProjectDir) {
                currentProjectDir = recentProjects.length > 0 ? String(recentProjects[0].path) : String(res.homeDir || "");
                if (recentProjects.length > 0 && recentProjects[0].envId) {
                    selectedEnvId = String(recentProjects[0].envId);
                    selectedDistro = String(recentProjects[0].distro || "");
                }
            }
            if (currentProjectDir && devId) {
                var dirMap = Object.assign({}, deviceProjectDirs);
                dirMap[devId] = currentProjectDir;
                deviceProjectDirs = dirMap;
                saveCurrentSessionState();
            }
            remoteOutputFeed = qsTr("// 已连接 ") + (res.hostName || selectedDeviceLabel()) + (res.os ? (" (" + res.os + ")") : "") + qsTr("，等待操作");
            if (currentProjectDir) refreshGitStatus(true);
            readRemoteOutput();
            if (viewMode === "window" && remoteDesktopConnected) captureRemoteSnapshot(true);
        });
    }

    function selectEnvironment(envObj) {
        if (!envObj) return;
        selectedEnvId = String(envObj.id || "native");
        selectedDistro = String(envObj.distro || "");
        var h = String(envObj.homePath || "");
        if (h.length > 0) setProjectDir(h);
        if (dirBrowserOpen) browseRemoteDir(h, false, selectedEnvId);
    }

    function setProjectDir(path) {
        currentProjectDir = String(path || "").trim();
        if (selectedDeviceId && currentProjectDir) {
            var dirMap = Object.assign({}, deviceProjectDirs);
            dirMap[selectedDeviceId] = currentProjectDir;
            deviceProjectDirs = dirMap;
        }
        saveCurrentSessionState();
        if (liveMirrorDraft) draftSyncTimer.restart();
    }

    function browseRemoteDir(path, isFallback, envOverride) {
        var requested = path !== undefined ? String(path) : currentProjectDir;
        var effEnv = envOverride !== undefined ? String(envOverride) : selectedEnvId;
        invokeRemote("list_dirs", { path: requested, envId: effEnv }, function(res) {
            if (!res || !res.ok) {
                if (!isFallback && requested.length > 0) {
                    browseRemoteDir("", true, effEnv);
                    return;
                }
                statusError = true;
                statusBanner = (res && res.message) ? res.message : qsTr("读取远程目录失败");
                return;
            }
            dirBrowserPath = String(res.currentPath || "");
            dirBrowserParent = String(res.parentPath || "");
            dirBrowserEntries = RemoteHelpers._toList(res.dirs);
            if (res.roots !== undefined) dirBrowserRoots = RemoteHelpers._toList(res.roots);
            if (res.envId) selectedEnvId = String(res.envId);
            if (res.distro !== undefined) selectedDistro = String(res.distro || "");
        });
    }

    function cycleChannel() {
        var order = ["auto", "gui", "cli"];
        var next = order[(order.indexOf(currentChannel) + 1) % order.length];
        currentChannel = next;
        saveCurrentSessionState();
    }

    function setUiStyle(style) {
        currentUiStyle = style;
        saveCurrentSessionState();
    }

    function onDraftEdited(txt) {
        if (draftText === txt) return;
        draftText = txt;
        if (liveMirrorDraft) draftSyncTimer.restart();
    }

    function syncDraftToRemote() {
        invokeRemote("sync_draft", { agentId: selectedAgentId, projectDir: currentProjectDir, text: draftText }, function(res) {
            if (res && res.ok) draftSyncedLength = Number(res.length || 0);
        });
    }

    function appendMessage(msg) {
        currentMessages = currentMessages.concat([msg]);
        saveCurrentSessionState();
    }

    function sendPrompt() {
        var text = draftText.trim();
        if (!text || sending) return;
        sending = true;
        var ag = activeAgentObj();
        var promptBytes = text.length * 2;
        appendMessage({
            role: "user",
            agentName: ag.name,
            text: text,
            meta: (currentProjectDir ? currentProjectDir : "~") + " · " + RemoteHelpers.channelLabel(currentChannel),
            bytesLabel: RemoteHelpers.formatBytes(promptBytes),
            ok: true
        });
        lastInjectedEcho = text;
        draftText = "";
        draftSyncedLength = 0;

        var anch = currentInputAnchor();
        invokeRemote("send_input", {
            agentId: selectedAgentId,
            customAppName: ag.isCustom ? ag.name : "",
            cliCommand: ag.cliCommand || "",
            projectDir: currentProjectDir,
            conversationId: activeConversationId,
            windowId: selectedWindowId,
            windowTitle: selectedWindowTitle,
            useAnchor: Boolean(anch),
            anchorX: anch ? anch.x : -1,
            anchorY: anch ? anch.y : -1,
            channel: currentChannel,
            autoSubmit: autoSubmitOnSend,
            text: text
        }, function(res) {
            sending = false;
            if (!res || res.ok === false) {
                statusError = true;
                statusBanner = (res && res.message) ? res.message : qsTr("远程写入失败");
                statusPermissionPane = (res && res.permissionPane)
                    ? String(res.permissionPane)
                    : (res && res.needsAutomation ? "automation" : (res && res.needsAccessibility ? "accessibility" : ""));
                appendMessage({
                    role: "assistant", agentName: ag.name, ok: false,
                    text: statusBanner,
                    meta: qsTr("传输失败"), bytesLabel: "0 B"
                });
                return;
            }
            statusError = false;
            statusBanner = "";
            statusPermissionPane = "";
            var body = res.channelUsed === "cli"
                ? (res.output || qsTr("(CLI 已完成执行，无标准输出)"))
                : (qsTr("✓ 已注入到目标电脑「") + (res.targetApp || ag.name) + qsTr("」输入框") + (autoSubmitOnSend ? qsTr("并自动回车提交") : ""));
            appendMessage({
                role: "assistant",
                agentName: ag.name,
                ok: true,
                text: body,
                meta: res.channelUsed === "cli" ? ("CLI exit=" + res.exitCode + " · " + res.durationMs + "ms") : qsTr("GUI 窗口直控"),
                bytesLabel: RemoteHelpers.formatBytes(JSON.stringify(res).length)
            });
            readRemoteOutput();
            triggerPostActionBurst();
        });
    }

    function runQuickAction(op, extra, defaultErrPrefix, onOk) {
        var ag = activeAgentObj();
        var body = Object.assign({
            agentId: selectedAgentId,
            customAppName: ag.isCustom ? ag.name : "",
            op: op
        }, extra || ({}));
        invokeRemote("quick_action", body, function(res) {
            if (!res || res.ok === false) {
                statusError = true;
                statusBanner = (res && res.message) ? res.message : (defaultErrPrefix + op);
                statusPermissionPane = (res && res.permissionPane)
                    ? String(res.permissionPane)
                    : (res && res.needsAutomation ? "automation" : (res && res.needsAccessibility ? "accessibility" : ""));
                return;
            }
            statusError = false;
            statusPermissionPane = "";
            if (onOk) onOk(res, ag);
        });
    }

    function triggerQuickAction(op) {
        runQuickAction(op, {}, qsTr("快捷操作失败: "), function(_res, ag) {
            statusBanner = qsTr("已向远程「") + ag.name + qsTr("」发送快捷控制：") + op;
            readRemoteOutput();
        });
    }

    function openTargetPermissionSettings() {
        var pane = statusPermissionPane || "accessibility";
        invokeRemote("open_permission_settings", { pane: pane, prompt: true }, function(res) {
            if (!res) return;
            statusError = res.ok !== true;
            statusBanner = String(res.message || "");
            if (res.ok === true) statusPermissionPane = "";
        });
    }

    function readRemoteOutput(silent) {
        var gen = deviceSwitchGen;
        var agentSnapshot = selectedAgentId;
        var ag = activeAgentObj();
        invokeRemote("read_output", { agentId: selectedAgentId, customAppName: ag.isCustom ? ag.name : "" }, function(res) {
            if (gen !== root.deviceSwitchGen || agentSnapshot !== root.selectedAgentId) return;
            if (!res || !res.ok) {
                if (silent === true) autoPollPaused = true;
                else remoteOutputFeed = qsTr("// 读取远程状态失败：") + ((res && res.message) ? res.message : qsTr("目标设备无响应"));
                return;
            }
            autoPollPaused = false;
            remoteWindowTitle = String(res.windowTitle || "");
            if (res.windows !== undefined) windowsList = RemoteHelpers._toList(res.windows);
            remoteDialogs = RemoteHelpers._toList(res.dialogs);
            conversationsList = RemoteHelpers._toList(res.conversations);
            if (res.activeConversation && typeof res.activeConversation === "object") {
                if (!activeConversationId && res.activeConversation.id) activeConversationId = String(res.activeConversation.id);
                if (res.activeConversation.title) activeConversationTitle = String(res.activeConversation.title);
            } else if (!activeConversationTitle && remoteWindowTitle) {
                activeConversationTitle = remoteWindowTitle;
            }
            remoteOutputFeed = RemoteHelpers.formatOutputFeed(res, activeConversationTitle);
        });
    }

    function selectConversation(conv) {
        if (!conv) return;
        saveCurrentSessionState();
        var cid = String(conv.id || "");
        var ctitle = String(conv.title || conv.windowTitle || cid || qsTr("对话"));
        var pdir = String(conv.projectDir || "");
        activeConversationId = cid; activeConversationTitle = ctitle;
        if (pdir.length > 0) setProjectDir(pdir);
        loadSessionForCurrentKey();
        activeConversationId = cid; activeConversationTitle = ctitle;
        runQuickAction("select_conversation", { conversationId: cid, title: ctitle, projectDir: pdir, windowTitle: String(conv.windowTitle || "") }, qsTr("切换远程对话失败"), function() {
            statusBanner = qsTr("已切换至对话「") + ctitle + "」";
            autoPollPaused = false;
            readRemoteOutput(false);
        });
    }

    function startNewConversation() {
        saveCurrentSessionState();
        runQuickAction("new_chat", {}, qsTr("新建远程对话失败"), function() {
            activeConversationId = ""; activeConversationTitle = qsTr("新对话");
            currentMessages = []; remoteDialogs = [];
            statusBanner = qsTr("已新建远程对话，可直接输入指令开始对话");
            autoPollPaused = false;
            pollRefreshTimer.restart();
        });
    }

    function clickRemoteDialogButton(dlg, buttonLabel) {
        var lbl = String(buttonLabel || "");
        runQuickAction("click_dialog", { buttonLabel: lbl, dialogTitle: String((dlg && dlg.title) || "") }, qsTr("点击弹框按钮失败："), function() {
            statusBanner = qsTr("已向远程弹框发送点击：「") + lbl + "」";
            pollRefreshTimer.restart();
        });
    }

    function refreshDisplays() {
        invokeRemote("list_displays", {}, function(res) {
            if (res && res.ok && res.displays !== undefined) {
                displaysList = RemoteHelpers._toList(res.displays);
                if (selectedDisplayIndex >= displaysList.length) {
                    selectedDisplayIndex = 0;
                }
            }
        });
    }

    function cycleDisplay() {
        if (!displaysList || displaysList.length <= 1) return;
        selectedDisplayIndex = (selectedDisplayIndex + 1) % displaysList.length;
        lastFrameHash = "";
        if (remoteDesktopConnected && screenRefreshMode === "realtime") {
            startScreenStream();
        } else if (remoteDesktopConnected) {
            captureRemoteSnapshot(true);
        }
    }

    function currentDisplayLabel() {
        if (!displaysList || displaysList.length === 0) return qsTr("主屏");
        var idx = Math.max(0, Math.min(displaysList.length - 1, selectedDisplayIndex));
        return qsTr("屏 ") + (idx + 1) + "/" + displaysList.length;
    }

    function pushLocalClipboard(silent, cb) {
        clipboardHelper.text = "";
        clipboardHelper.paste();
        var txt = String(clipboardHelper.text || "");
        if (!txt) {
            if (!silent) {
                statusError = false;
                statusBanner = qsTr("本机剪贴板暂无文本内容");
            }
            if (cb) cb(false);
            return;
        }
        invokeRemote("clipboard_set", { text: txt }, function(res) {
            if (!silent) {
                if (!res || res.ok === false) {
                    statusError = true;
                    statusBanner = (res && res.message) ? res.message : qsTr("发送剪贴板失败");
                } else {
                    statusError = false;
                    statusBanner = qsTr("已将本机剪贴板文本同步到远程电脑");
                }
            }
            if (cb) cb(Boolean(res && res.ok));
        });
    }

    function pullRemoteClipboard(silent) {
        invokeRemote("clipboard_get", {}, function(res) {
            if (!res || res.ok === false) {
                if (!silent) {
                    statusError = true;
                    statusBanner = (res && res.message) ? res.message : qsTr("读取远程剪贴板失败");
                }
                return;
            }
            var txt = String(res.text || "");
            if (!txt) {
                if (!silent) {
                    statusError = false;
                    statusBanner = qsTr("远程电脑剪贴板暂无文本内容");
                }
                return;
            }
            clipboardHelper.text = txt;
            clipboardHelper.selectAll();
            clipboardHelper.copy();
            if (!silent) {
                statusError = false;
                statusBanner = qsTr("已将远程剪贴板文本复制到本机");
            }
        });
    }

    function triggerPostActionBurst() {
        if (screenRefreshMode !== "interval") return;
        burstStep = 0; burstRefreshTimer.interval = 260; burstRefreshTimer.restart();
    }

    function dispatchWindowOp(op, extra, okMsg) {
        var desktopMode = selectedAgentId === "desktop" || selectedWindowId === "desktop";
        var body = Object.assign({
            agentId: desktopMode ? "desktop" : selectedAgentId,
            windowId: desktopMode ? "desktop" : selectedWindowId,
            windowTitle: desktopMode ? "" : selectedWindowTitle,
            displayIndex: selectedDisplayIndex
        }, extra || ({}));
        if (streamConnected && (op === "window_click" || op === "mouse_move" || op === "mouse_down" || op === "mouse_up" || op === "window_scroll" || op === "window_key")) {
            sendStreamCommand(op, body);
            if (op !== "mouse_move") triggerPostActionBurst();
            return;
        }
        runQuickAction(op, body, qsTr("操作失败："), function(res) {
            if (res.windowId) selectedWindowId = String(res.windowId);
            if (res.windowTitle) selectedWindowTitle = String(res.windowTitle);
            if (okMsg) statusBanner = okMsg;
            if (res.message && op === "open_project_dir") statusBanner = String(res.message);
            if (op !== "mouse_move") triggerPostActionBurst();
        });
    }

    function listWindows() {
        var ag = activeAgentObj();
        invokeRemote("quick_action", { agentId: selectedAgentId, customAppName: ag.isCustom ? ag.name : "", op: "list_windows" }, function(res) {
            if (res && res.ok && res.windows !== undefined) windowsList = RemoteHelpers._toList(res.windows);
        });
    }
    function selectWindow(winObj) {
        if (!winObj) return;
        selectedWindowId = String(winObj.id || "");
        selectedWindowTitle = String(winObj.title || "");
        lastFrameHash = "";
        dispatchWindowOp("focus_window", { windowId: selectedWindowId, windowTitle: selectedWindowTitle }, "");
    }
    function focusWindow() { dispatchWindowOp("focus_window", {}, ""); }
    function sendWindowClick(x, y, button) { dispatchWindowOp("window_click", { x: x, y: y, button: button || "left" }, ""); }
    function sendMouseOp(op, x, y, button, dragging) {
        dispatchWindowOp(op, { x: x, y: y, button: button || "left", dragging: Boolean(dragging) }, "");
    }
    function sendWindowScroll(x, y, dx, dy) { dispatchWindowOp("window_scroll", { x: x, y: y, deltaX: dx, deltaY: dy }, ""); }
    function sendWindowKey(key) { dispatchWindowOp("window_key", { key: key }, ""); }
    function openProjectDirInRemoteApp() {
        dispatchWindowOp("open_project_dir", { projectDir: currentProjectDir, envId: selectedEnvId, distro: selectedDistro }, "");
    }
    function toggleFollowRefresh() {
        if (screenRefreshMode === "interval") {
            setScreenRefreshMode("manual");
        } else {
            setScreenRefreshMode("interval");
        }
    }
    function fixedRefreshIntervalLabel() {
        if (screenRefreshMode === "realtime") return qsTr("实时");
        if (screenRefreshMode === "manual" || !followRefreshEnabled || fixedRefreshIntervalMs <= 0) return qsTr("手动");
        return Math.max(1, Math.round(fixedRefreshIntervalMs / 1000)) + "s";
    }
    function cycleFixedRefreshInterval() {
        if (fixedRefreshIntervalMs <= 1000) fixedRefreshIntervalMs = 2000;
        else if (fixedRefreshIntervalMs <= 2000) fixedRefreshIntervalMs = 3000;
        else if (fixedRefreshIntervalMs <= 3000) fixedRefreshIntervalMs = 5000;
        else if (fixedRefreshIntervalMs <= 5000) fixedRefreshIntervalMs = 10000;
        else fixedRefreshIntervalMs = 1000;
        setScreenRefreshMode("interval");
    }

    function captureRemoteSnapshot(forceRefresh) {
        if (snapshotLoading) return;
        snapshotLoading = true;
        var ag = activeAgentObj();
        var desktopMode = selectedAgentId === "desktop" || selectedWindowId === "desktop";
        invokeRemote("capture_view", {
            agentId: desktopMode ? "desktop" : selectedAgentId,
            customAppName: (!desktopMode && ag.isCustom) ? ag.name : "",
            scope: desktopMode ? "desktop" : "window",
            windowId: desktopMode ? "desktop" : selectedWindowId,
            windowTitle: desktopMode ? "" : selectedWindowTitle,
            displayIndex: selectedDisplayIndex,
            maxWidth: snapshotMaxWidth,
            quality: snapshotQuality,
            lastHash: forceRefresh === true ? "" : lastFrameHash,
            force: forceRefresh === true
        }, function(res) {
            snapshotLoading = false;
            if (!res || !res.ok) {
                statusError = true;
                statusBanner = (res && res.message) ? res.message : qsTr("抓取远程快照失败");
                statusPermissionPane = (res && res.permissionPane) ? String(res.permissionPane) : "";
                return;
            }
            if (statusPermissionPane === "screen") {
                statusPermissionPane = "";
                statusError = false;
                statusBanner = "";
            }
            if (res.frameHash) lastFrameHash = String(res.frameHash);
            if (!desktopMode) {
                if (res.windowId) selectedWindowId = String(res.windowId);
                if (res.windowTitle) selectedWindowTitle = String(res.windowTitle);
            } else {
                selectedWindowId = "desktop";
                selectedWindowTitle = "";
            }
            lastCaptureScope = String(res.captureScope || (desktopMode ? "desktop" : "window"));
            lastFrameUnchanged = res.unchanged === true;
            if (!lastFrameUnchanged && res.dataUrl) {
                lastSnapshotDataUrl = String(res.dataUrl || "");
                lastSnapshotMeta = (res.width || 0) + "×" + (res.height || 0) + " JPEG · " + RemoteHelpers.formatBytes(res.bytes || 0);
            }
        });
    }

    function snapshotQualityLabel() {
        if (snapshotMaxWidth <= 720) return qsTr("画质: 省流 (720p)");
        if (snapshotMaxWidth >= 1800) return qsTr("画质: 原画 (1920p)");
        if (snapshotMaxWidth >= 1500) return qsTr("画质: 高清 (1600p)");
        return qsTr("画质: 均衡 (1280p)");
    }

    function cycleSnapshotQuality() {
        if (snapshotMaxWidth <= 720) { snapshotMaxWidth = 1280; snapshotQuality = 60; }
        else if (snapshotMaxWidth <= 1280) { snapshotMaxWidth = 1600; snapshotQuality = 75; }
        else if (snapshotMaxWidth <= 1600) { snapshotMaxWidth = 1920; snapshotQuality = 82; }
        else { snapshotMaxWidth = 720; snapshotQuality = 45; }
        if (remoteDesktopConnected && screenRefreshMode === "realtime") {
            startScreenStream();
        } else if (remoteDesktopConnected) {
            captureRemoteSnapshot(true);
        }
    }

    function cycleSnapshotInterval() {
        if (snapshotIntervalSec === 0) snapshotIntervalSec = 5;
        else if (snapshotIntervalSec === 5) snapshotIntervalSec = 15;
        else snapshotIntervalSec = 0;
    }

    Connections {
        target: typeof memoryBridge !== "undefined" ? memoryBridge : null
        ignoreUnknownSignals: true
        function onRequestStarted(requestId, method, params) {
            if (method === "remote.agent.devices" && root.dispatchingDevicesRequest)
                root.pendingDevicesReqId = String(requestId);
        }
        function onReadyChanged() {
            if (memoryBridge.ready) root.refreshDevices();
            else {
                root.pendingDevicesReqId = "";
                root.devicesLoading = false;
                root.devicesError = qsTr("本地核心服务已断开，连接恢复后将自动刷新设备。");
            }
        }
        function onRemoteStreamEvent(payload) {
            root.handleRemoteStreamEvent(payload);
        }
        function onReply(requestId, method, result) {
            if (method === "account.sign_out") {
                root.devicesAccountKey = "";
                root.clearAccountDevices();
                root.populateFallbackLocalDevice();
                root.devicesError = qsTr("请登录账号以查看其他设备。");
                return;
            }
            if (method === "account.sign_in" || method === "account.restore" || method === "account.status") {
                var accountKey = result && result.signed_in === true
                    ? String(result.server || "") + "|" + String(result.email || result.username || "") : "";
                if (accountKey !== root.devicesAccountKey) {
                    var passiveInit = method !== "account.sign_in" && root.devicesAccountKey === "" && accountKey.length > 0;
                    root.devicesAccountKey = accountKey;
                    if (passiveInit && !root.devicesLocalOnly && (root.devicesList.length > 0 || root.devicesLoading)) {
                        return;
                    }
                    root.clearAccountDevices();
                    if (accountKey) root.refreshDevices();
                    else { root.populateFallbackLocalDevice(); root.devicesError = qsTr("请登录账号以查看其他设备。"); }
                }
                return;
            }
            if (method === "remote.agent.devices" && String(requestId) === root.pendingDevicesReqId) {
                root.devicesLoading = false;
                root.pendingDevicesReqId = "";
                root.devicesError = "";
                root.devicesLocalOnly = false;
                root.selfDeviceId = String((result && result.selfDeviceId) || "");
                root.selfDeviceName = String((result && result.selfDeviceName) || "");
                if (result && result.remoteWebUrl) root.remoteWebUrl = String(result.remoteWebUrl);
                var normalized = RemoteHelpers.normalizeDevices(result && result.devices, root.selfDeviceId, root.selfDeviceName);
                root.devicesList = normalized;
                if (root.selectedDeviceId && root.selectedDeviceId !== "local") {
                    var matchedOnline = false;
                    for (var j = 0; j < normalized.length; j++) {
                        if (normalized[j].deviceId === root.selectedDeviceId) {
                            matchedOnline = Boolean(normalized[j].online || normalized[j].isSelf);
                            break;
                        }
                    }
                    root.targetOnline = matchedOnline;
                } else if (normalized.length > 0) {
                    root.selectDevice(normalized[0].deviceId);
                }
                return;
            }
            if (method === "remote.agent.call" || method === "remote.local.dispatch") {
                var key = String(requestId);
                var entry = root.pendingCallbacks[key];
                if (!entry) return;
                var nextMap = Object.assign({}, root.pendingCallbacks);
                delete nextMap[key];
                root.pendingCallbacks = nextMap;
                var isLocalCall = method === "remote.local.dispatch" || entry.local === true;
                var innerResult = isLocalCall
                    ? ((result && typeof result === "object") ? result : ({ ok: true }))
                    : ((result && result.result !== undefined && result.result !== null) ? result.result : null);
                var callOk = isLocalCall
                    ? Boolean(innerResult && innerResult.ok !== false)
                    : Boolean(result && result.ok !== false && (!innerResult || innerResult.ok !== false));
                var recvBytes = isLocalCall ? 128 : Number((result && result.bytesReceived) || 128);
                if (isLocalCall) {
                    try { recvBytes = JSON.stringify(innerResult).length; } catch (eLen) {}
                }
                root.recordTransfer(
                    entry.action + (isLocalCall ? qsTr(" (本地直连)") : qsTr(" (云端中继)")),
                    recvBytes,
                    Number((!isLocalCall && result && result.bytesSent) || entry.estimatedOut),
                    callOk
                );
                if (!callOk) {
                    var errMsg = (innerResult && innerResult.message) || (result && result.error) || qsTr("远程调用失败");
                    var errCode = (innerResult && innerResult.code) || (innerResult && innerResult.errorCode) || "";
                    innerResult = Object.assign({}, (innerResult && typeof innerResult === "object") ? innerResult : ({}), {
                        ok: false,
                        message: root.friendlyRemoteError(errCode, errMsg)
                    });
                } else if (!innerResult) {
                    innerResult = { ok: true };
                }
                if (entry.cb) entry.cb(innerResult);
            }
        }
        function onFailure(requestId, method, code, message) {
            if (method === "remote.agent.devices" && String(requestId) === root.pendingDevicesReqId) {
                root.devicesLoading = false;
                root.pendingDevicesReqId = "";
                root.devicesError = code === "AUTH_REQUIRED" || code === "SESSION_EXPIRED"
                    ? qsTr("账号未登录或登录已过期，请登录后刷新设备。")
                    : qsTr("无法获取账号设备：") + root.friendlyRemoteError(code, message);
                if (!root.devicesList.length) root.populateFallbackLocalDevice();
                return;
            }
            if (method === "remote.agent.call" || method === "remote.local.dispatch") {
                var key = String(requestId);
                var entry = root.pendingCallbacks[key];
                if (!entry) return;
                var nextMap = Object.assign({}, root.pendingCallbacks);
                delete nextMap[key];
                root.pendingCallbacks = nextMap;
                root.recordTransfer(entry.action + qsTr(" (中继失败)"), 0, entry.estimatedOut, false);
                if (entry.cb) entry.cb({ ok: false, code: code, message: root.friendlyRemoteError(code, message) });
            }
        }
    }

    Timer { id: draftSyncTimer; interval: 320; repeat: false; onTriggered: root.syncDraftToRemote() }
    Timer { id: pollRefreshTimer; interval: 450; repeat: false; onTriggered: root.readRemoteOutput(false) }
    Timer {
        id: burstRefreshTimer
        repeat: false
        onTriggered: {
            root.captureRemoteSnapshot(false);
            root.burstStep += 1;
            if (root.burstStep === 1) { interval = 950; start(); }
            else if (root.burstStep === 2) { interval = 2200; start(); }
        }
    }
    Timer {
        id: realtimeFallbackTimer
        interval: 4000
        repeat: false
        onTriggered: {
            if (root._pendingRealtimeStreamStart && !root.streamConnected && root.screenRefreshMode === "realtime") {
                root._pendingRealtimeStreamStart = false;
                root.screenRefreshMode = "interval";
                root.followRefreshEnabled = true;
                root.statusError = false;
                root.statusBanner = qsTr("实时流通道建立超时，已自动切换为定时刷新模式");
                if (root.remoteDesktopConnected) root.captureRemoteSnapshot(true);
            }
        }
    }
    Timer {
        id: followTimer
        interval: Math.max(1000, root.fixedRefreshIntervalMs > 0 ? root.fixedRefreshIntervalMs : 2000)
        repeat: true
        running: root.visible && root.viewMode === "window" && root.remoteDesktopConnected && root.screenRefreshMode === "interval" && root.followRefreshEnabled && root.fixedRefreshIntervalMs > 0 && root.targetOnline && !root.snapshotLoading && !root.isSelfSelectedOffline()
        onTriggered: root.captureRemoteSnapshot(false)
    }
    Timer {
        id: bandwidthClock
        interval: 1000
        repeat: true
        running: true
        onTriggered: {
            root.elapsedSeconds += 1;
            if (root.screenStreaming) {
                root.measuredFps = root._fpsFrameCount;
                root._fpsFrameCount = 0;
            } else {
                root.measuredFps = 0;
                root._fpsFrameCount = 0;
            }
        }
    }
    Timer {
        id: remotePollTimer
        interval: 4000
        repeat: true
        running: root.visible && root.targetOnline && !root.sending && !root.devicesLoading && !root.autoPollPaused && !root.isSelfSelectedOffline()
            && typeof windowController !== "undefined" && windowController && windowController.autoRefreshEnabled === true
        onTriggered: root.readRemoteOutput(true)
    }
    Timer {
        interval: Math.max(1000, root.snapshotIntervalSec * 1000)
        repeat: true
        running: root.screenPanelOpen && root.screenTab === 1 && root.snapshotIntervalSec > 0
        onTriggered: root.captureRemoteSnapshot()
    }
    Timer {
        interval: 1200
        repeat: true
        running: root.visible && !root.streamConnected && root.viewMode === "terminal" && root.activePtyId.length > 0
        onTriggered: root.pollPtyFallback()
    }
    Timer {
        interval: 1200
        repeat: true
        running: root.visible && !root.streamConnected && root.agentRunning && root.activeAgentSessionId.length > 0
        onTriggered: root.pollAgentFallback()
    }

    function cleanupBeforeUnload() {
        root._unloading = true;
        root.pendingCallbacks = ({});
        root.pendingDevicesReqId = "";
        draftSyncTimer.stop();
        pollRefreshTimer.stop();
        burstRefreshTimer.stop();
        realtimeFallbackTimer.stop();
        disconnectRemoteStream();
    }

    Component.onCompleted: refreshDevices()
    Component.onDestruction: cleanupBeforeUnload()

    Connections {
        target: typeof localeManager !== "undefined" ? localeManager : null
        ignoreUnknownSignals: true
        function onLanguageChanged() { root.refreshDevices(); }
    }

    Timer { id: mobileCopyResetTimer; interval: 2000; repeat: false; onTriggered: root.mobileUrlCopied = false }
    TextEdit { id: mobileUrlCopyHelper; visible: false }
    TextEdit { id: clipboardHelper; visible: false }

    RowLayout {
        anchors.fill: parent
        spacing: 0

        RemoteSidebar {
            remote: root
            visible: !(root.sidebarCollapsed && root.viewMode === "window")
        }
        RemoteAgentChatStage { visible: root.viewMode === "agent"; remote: root; Layout.fillWidth: true; Layout.fillHeight: true }
        Loader {
            id: diffStageLoader
            property bool loadedOnce: false
            readonly property bool wantVisible: root.viewMode === "diff"
            onWantVisibleChanged: if (wantVisible) loadedOnce = true
            visible: wantVisible
            active: loadedOnce || wantVisible
            asynchronous: true
            Layout.fillWidth: true
            Layout.fillHeight: true
            sourceComponent: Component { RemoteDiffStage { remote: root } }
        }
        Loader {
            id: terminalStageLoader
            property bool loadedOnce: false
            readonly property bool wantVisible: root.viewMode === "terminal"
            onWantVisibleChanged: if (wantVisible) loadedOnce = true
            visible: wantVisible
            active: loadedOnce || wantVisible
            asynchronous: true
            Layout.fillWidth: true
            Layout.fillHeight: true
            sourceComponent: Component { RemoteTerminalStage { remote: root } }
        }
        Loader {
            id: windowStageLoader
            property bool loadedOnce: false
            readonly property bool wantVisible: root.viewMode === "window"
            onWantVisibleChanged: if (wantVisible) loadedOnce = true
            visible: wantVisible
            active: loadedOnce || wantVisible
            asynchronous: true
            Layout.fillWidth: true
            Layout.fillHeight: true
            sourceComponent: Component { RemoteWindowStage { remote: root } }
        }
        Loader {
            id: codexMirrorLoader
            property bool loadedOnce: false
            readonly property bool wantVisible: root.viewMode === "mirror" && root.currentUiStyle !== "antigravity"
            onWantVisibleChanged: if (wantVisible) loadedOnce = true
            visible: wantVisible
            active: loadedOnce || wantVisible
            asynchronous: true
            Layout.fillWidth: true
            Layout.fillHeight: true
            sourceComponent: Component { RemoteCodexMirror { remote: root } }
        }
        Loader {
            id: agyMirrorLoader
            property bool loadedOnce: false
            readonly property bool wantVisible: root.viewMode === "mirror" && root.currentUiStyle === "antigravity"
            onWantVisibleChanged: if (wantVisible) loadedOnce = true
            visible: wantVisible
            active: loadedOnce || wantVisible
            asynchronous: true
            Layout.fillWidth: true
            Layout.fillHeight: true
            sourceComponent: Component { RemoteAntigravityMirror { remote: root } }
        }
        Loader {
            id: screenPanelLoader
            property bool loadedOnce: false
            readonly property bool wantVisible: root.screenPanelOpen
            onWantVisibleChanged: if (wantVisible) loadedOnce = true
            visible: wantVisible
            active: loadedOnce || wantVisible
            asynchronous: true
            Layout.preferredWidth: root.screenPanelWide ? 470 : 350
            Layout.fillHeight: true
            sourceComponent: Component { RemoteScreenPanel { remote: root } }
        }
    }

    // Mobile Web / PWA Companion Overlay Modal
    Rectangle {
        visible: root.mobileModalOpen
        anchors.fill: parent
        z: 50
        color: Qt.rgba(0, 0, 0, 0.55)

        MouseArea {
            anchors.fill: parent
            onClicked: root.mobileModalOpen = false
        }

        Rectangle {
            anchors.centerIn: parent
            width: Math.min(parent.width - 40, 480)
            implicitHeight: mobileCol.implicitHeight + 36
            radius: 14
            color: root.cPanel
            border.width: 1
            border.color: root.cBorderStrong

            MouseArea { anchors.fill: parent }

            ColumnLayout {
                id: mobileCol
                anchors.fill: parent
                anchors.margins: 18
                spacing: 12

                RowLayout {
                    Layout.fillWidth: true
                    Label {
                        text: qsTr("📱 手机端 Web / PWA 远程控制台")
                        color: root.cText
                        font.pixelSize: 15
                        font.bold: true
                        Layout.fillWidth: true
                    }
                    RemoteButton {
                        remote: root
                        text: "✕"
                        compact: true
                        onClicked: root.mobileModalOpen = false
                    }
                }

                Label {
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    color: root.cTextSec
                    font.pixelSize: 12
                    text: qsTr("在手机浏览器打开下方网址并登录同一 MIPO 账号，即可免安装直接查看远程 Agent 流式进度、审批权限、审查 Diff、操作终端或实时画面，并支持「添加到主屏幕」作为独立 App 使用。")
                }

                Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: 40
                    radius: 8
                    color: root.cPanelAlt
                    border.width: 1
                    border.color: root.cBorder

                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: 10
                        anchors.rightMargin: 6
                        spacing: 6
                        Label {
                            text: root.remoteWebUrl.length > 0 ? root.remoteWebUrl : qsTr("请先登录 MIPO 账号以生成远程控制网址")
                            color: root.remoteWebUrl.length > 0 ? root.cCyan : root.cMuted
                            font.family: root.monoFont
                            font.pixelSize: 11
                            elide: Text.ElideMiddle
                            Layout.fillWidth: true
                        }
                        RemoteButton {
                            remote: root
                            visible: root.remoteWebUrl.length > 0
                            text: root.mobileUrlCopied ? qsTr("已复制 ✓") : qsTr("复制链接")
                            variant: "primary"
                            compact: true
                            onClicked: root.copyMobileUrl()
                        }
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8
                    Item { Layout.fillWidth: true }
                    RemoteButton {
                        remote: root
                        visible: root.remoteWebUrl.length > 0
                        text: qsTr("在浏览器中预览")
                        compact: true
                        onClicked: Qt.openUrlExternally(root.remoteWebUrl)
                    }
                    RemoteButton {
                        remote: root
                        text: qsTr("关闭")
                        compact: true
                        onClicked: root.mobileModalOpen = false
                    }
                }
            }
        }
    }
}
