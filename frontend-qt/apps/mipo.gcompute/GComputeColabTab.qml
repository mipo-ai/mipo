import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "GComputeHelpers.js" as Helpers

Rectangle {
    id: colabTab
    required property var ctx

    visible: ctx.activeTab === 0
    Layout.fillWidth: true
    Layout.fillHeight: true
    color: ctx.cBg

    readonly property int subMode: ctx.colabSubMode // 0=Media, 1=LLM, 2=Share API, 3=Scripts & Files
    property var envInfo: ({})
    property var gatewayInfo: ({})
    property var sessionsList: []
    property var outputsList: []
    property var remoteFiles: []
    property var colabChatMessages: []
    property string activeSessionName: ""
    property string newSessionName: "mipo-gpu"
    property int accelIdx: 0 // default GPU T4
    property bool highMem: false
    property bool consoleExpanded: false
    property string consoleText: ""
    property string lastGpuSummary: ""
    property var sessionSpecsMap: ({})
    property var autoProbedSessions: ({})
    property var pendingRetryTask: null
    property int autoRecoverAttempts: 0
    property var liveProgress: null
    property bool _unloading: false

    readonly property var activeSessionObj: findSession(activeSessionName)
    readonly property bool activeSessionUnverified: activeSessionObj !== null
        && (String(activeSessionObj.status || "").toUpperCase() === "CACHED" || Boolean(activeSessionObj.tokenExpired))
    readonly property bool activeSessionIsBusy: activeSessionObj !== null
        && formatSessionStatus(activeSessionObj.status) === "BUSY"
    readonly property var activeSpecs: {
        var name = activeSessionName;
        if (!name) return null;
        if (sessionSpecsMap && sessionSpecsMap[name]) return sessionSpecsMap[name];
        for (var i = 0; i < sessionsList.length; i++) {
            if (String(sessionsList[i].name || "") === name && sessionsList[i].specs) {
                return sessionsList[i].specs;
            }
        }
        return null;
    }

    readonly property bool isBusy: Boolean(envInfo.running)
    readonly property var selectedAccelItem: Helpers.COLAB_ACCELERATORS[accelIdx] || Helpers.COLAB_ACCELERATORS[0]
    readonly property bool highMemSupported: {
        var it = selectedAccelItem;
        if (!it) return true;
        if (it.kind === "tpu") return false;
        var a = String(it.accel || "").toUpperCase();
        return a !== "H100" && a !== "L4";
    }

    function findSession(name) {
        if (!name) return null;
        for (var i = 0; i < sessionsList.length; i++) {
            if (String(sessionsList[i].name || "") === name) return sessionsList[i];
        }
        return null;
    }

    function formatSpecsSummary(g) {
        if (!g) return "";
        var parts = [];
        if (g.cuda) {
            var gpuTxt = String(g.gpuName || "GPU");
            if (Number(g.gpuCount || 0) > 1) gpuTxt = String(g.gpuCount) + "x " + gpuTxt;
            if (Number(g.vramTotalGb || 0) > 0) gpuTxt += " · " + String(g.vramTotalGb) + " GB VRAM";
            parts.push(gpuTxt);
        } else if (g.tpuName) {
            parts.push(String(g.tpuName));
        } else {
            parts.push(qsTr("CPU 运行时"));
        }
        if (Number(g.cpuCores || 0) > 0) {
            parts.push("CPU " + String(g.cpuCores) + qsTr(" 核"));
        }
        if (Number(g.ramTotalGb || 0) > 0) {
            parts.push(qsTr("内存 ") + String(g.ramTotalGb) + " GB");
        }
        if (Number(g.diskFreeGb || 0) > 0) {
            parts.push(qsTr("磁盘剩余 ") + String(g.diskFreeGb) + " GB");
        }
        return parts.join(" · ");
    }

    function compactHardwareLabel() {
        var s = activeSpecs;
        if (s) {
            var parts = [];
            if (s.cuda) {
                var g = String(s.gpuName || "GPU").replace(/^NVIDIA\s+/i, "").replace(/^Tesla\s+/i, "");
                if (Number(s.gpuCount || 0) > 1) g = String(s.gpuCount) + "x " + g;
                if (Number(s.vramTotalGb || 0) > 0) g += " " + String(s.vramTotalGb) + "GB";
                parts.push(g);
            } else if (s.tpuName) {
                parts.push(String(s.tpuName));
            } else {
                parts.push("CPU");
            }
            if (Number(s.cpuCores || 0) > 0) parts.push(String(s.cpuCores) + qsTr("核"));
            if (Number(s.ramTotalGb || 0) > 0) parts.push(String(s.ramTotalGb) + "GB");
            return parts.join(" · ");
        }
        if (activeSessionObj) {
            var hw = String(activeSessionObj.hardware || "GPU");
            if (Boolean(activeSessionObj.tokenExpired)) return hw + qsTr(" · 令牌已过期");
            if (activeSessionUnverified) return hw + qsTr(" · 待核验");
            if (activeSessionIsBusy) return hw + " · BUSY";
            return hw;
        }
        return "";
    }

    function maybeAutoProbeSpecs() {
        if (!ctx.colab || isBusy || !activeSessionName) return;
        if (activeSpecs) return;
        if (autoProbedSessions[activeSessionName]) return;
        var sess = findSession(activeSessionName);
        if (!sess) return;
        var st = formatSessionStatus(sess.status);
        // Never auto-probe stale/unverified CACHED, tokenExpired, or BUSY sessions (a BUSY Jupyter kernel queues exec behind the running job)
        if (st === "CACHED" || st === "BUSY" || Boolean(sess.tokenExpired)) return;
        var next = Object.assign({}, autoProbedSessions);
        next[activeSessionName] = true;
        autoProbedSessions = next;
        ctx.colab.inspectGpu(activeSessionName);
    }

    function toList(v) {
        if (!v || typeof v !== "object" || typeof v.length !== "number") return [];
        if (Array.isArray(v)) return v;
        var out = [];
        for (var i = 0; i < v.length; i++) out.push(v[i]);
        return out;
    }

    function formatUsageShort(raw) {
        var s = String(raw || "").trim();
        if (!s) return "";
        return s.replace(/\s*compute\s+units?/i, " CU");
    }

    function formatSessionStatus(raw) {
        var s = String(raw || "").trim();
        if (!s) return "ACTIVE";
        var parenIdx = s.indexOf("(");
        if (parenIdx >= 0) s = s.slice(0, parenIdx).trim();
        var tok = s.split(/\s+/)[0] || "ACTIVE";
        return tok.toUpperCase();
    }

    function formatDisplayConsole(raw) {
        var s = String(raw || "");
        if (!s) return "";
        return s.replace(/__MIPO_RESULT_JSON_BEGIN__[\s\S]*?__MIPO_RESULT_JSON_END__\r?\n?/g, "")
            .replace(/^.*__MIPO_PROGRESS__:.*(?:\r?\n|$)/gm, "")
            .replace(/\n{3,}/g, "\n\n")
            .trim();
    }

    function rememberSessionSpec(sessionName, accelKind, accelName, highMemVal) {
        var cleanName = String(sessionName || "").trim();
        ctx.lastSessionName = cleanName.length > 0 ? cleanName : "mipo-gpu";
        ctx.lastAccelKind = String(accelKind || "gpu").toLowerCase();
        ctx.lastAccelName = String(accelName || "");
        ctx.lastHighMem = Boolean(highMemVal);
        ctx.hasSavedSessionSpec = true;
        ctx.saveConfig();
    }

    function syncSavedSpecFromActive() {
        if (ctx.hasSavedSessionSpec || !activeSessionName) return;
        var kind = "gpu";
        var accel = "";
        var s = activeSpecs;
        var hwText = activeSessionObj ? String(activeSessionObj.hardware || "") : "";
        if (s) {
            if (s.cuda) {
                kind = "gpu";
                var gName = String(s.gpuName || "").toUpperCase();
                var gm = gName.match(/(H100|A100|L4|T4|G4)/);
                accel = gm ? gm[1] : "T4";
            } else if (s.tpuName) {
                kind = "tpu";
                var tm = String(s.tpuName).toLowerCase().match(/(v6e-1|v5e-1)/);
                accel = tm ? tm[1] : "v5e-1";
            } else {
                kind = "cpu";
                accel = "";
            }
        } else if (hwText.length > 0) {
            var up = hwText.toUpperCase();
            var hm = up.match(/(H100|A100|L4|T4|G4)/);
            if (hm) {
                kind = "gpu";
                accel = hm[1];
            } else if (up.indexOf("TPU") >= 0) {
                kind = "tpu";
                accel = up.indexOf("V6E") >= 0 ? "v6e-1" : "v5e-1";
            } else if (up.indexOf("CPU") >= 0) {
                kind = "cpu";
                accel = "";
            } else {
                return;
            }
        } else {
            return;
        }
        rememberSessionSpec(activeSessionName, kind, accel, false);
    }

    function lastSpecSummary() {
        if (!ctx.hasSavedSessionSpec) return "";
        var kind = String(ctx.lastAccelKind || "gpu").toLowerCase();
        var accel = String(ctx.lastAccelName || "");
        var hw = kind === "cpu"
            ? "CPU"
            : (kind === "tpu"
                ? ("TPU " + (accel || "v5e-1"))
                : ("GPU " + (accel || "T4")));
        if (ctx.lastHighMem && kind !== "tpu" && accel.toUpperCase() !== "H100" && accel.toUpperCase() !== "L4") {
            hw += qsTr(" · 高内存");
        }
        return hw + " (" + String(ctx.lastSessionName || "mipo-gpu") + ")";
    }

    function hasSavedSpecReady() {
        return Boolean(ctx.hasSavedSessionSpec && envInfo.colabInstalled && envInfo.signedIn);
    }

    function canAutoReprovision() {
        return Boolean(ctx.autoReprovisionOnReclaim && hasSavedSpecReady());
    }

    function beginUserAction() {
        autoRecoverAttempts = 0;
    }

    function triggerAutoReprovision(retryKind, retryPayload, reasonText, forceManual) {
        if (!ctx.colab || isBusy) return false;
        if (forceManual) {
            if (!hasSavedSpecReady()) return false;
            autoRecoverAttempts = 1;
        } else {
            if (!canAutoReprovision() || autoRecoverAttempts >= 1) return false;
            autoRecoverAttempts = autoRecoverAttempts + 1;
        }
        pendingRetryTask = retryKind ? { kind: String(retryKind), payload: retryPayload || null } : null;
        var sName = String(ctx.lastSessionName || "mipo-gpu");
        var aKind = String(ctx.lastAccelKind || "gpu");
        var aName = String(ctx.lastAccelName || "");
        var hMem = Boolean(ctx.lastHighMem) && aKind !== "tpu" && aName.toUpperCase() !== "H100" && aName.toUpperCase() !== "L4";
        var res = ctx.colab.createSession(sName, aKind, aName, hMem);
        if (!res || !res.ok) {
            pendingRetryTask = null;
            ctx.showToast((res && res.error) ? String(res.error) : qsTr("自动重建算力会话失败"), true);
            return false;
        }
        consoleExpanded = true;
        var prefix = reasonText ? (String(reasonText) + qsTr("，")) : "";
        ctx.showToast(prefix + qsTr("正在按上次配置自动重建 ") + lastSpecSummary() + "…", false);
        return true;
    }

    function dispatchPendingRetryTask() {
        var task = pendingRetryTask;
        pendingRetryTask = null;
        if (!task) return false;
        Qt.callLater(function() {
            if (task.kind === "llm") {
                llmPaneView.retryLastAction(true);
            } else if (task.kind === "media" && task.payload) {
                mediaPaneView.submitMediaRequest(task.payload, true);
            } else if (task.kind === "python_code" && task.payload) {
                consolePaneView.runCodeAction(String(task.payload), true);
            }
        });
        return true;
    }

    function openAutoRecoverModal() {
        autoRecoverPopup.open();
    }

    property int _envSnapGen: 0

    function _applyEnvSnapshot(nextEnv) {
        if (colabTab._unloading || !ctx || !ctx.colab) return;
        envInfo = nextEnv || ({});
        var bridgeSessions = toList(ctx.colab.sessions);
        sessionsList = bridgeSessions.length > 0 ? bridgeSessions : toList(envInfo && envInfo.sessions);
        var bridgeOutputs = toList(ctx.colab.outputs);
        outputsList = bridgeOutputs.length > 0 ? bridgeOutputs : toList(envInfo && envInfo.outputs);
        consoleText = ctx.colab.consoleLog || "";
        sessionSpecsMap = (envInfo && envInfo.sessionSpecs) ? envInfo.sessionSpecs : ({});
        var exists = false;
        var firstValid = "";
        for (var i = 0; i < sessionsList.length; i++) {
            var n = String(sessionsList[i].name || "");
            if (n.length > 0 && n !== "?") {
                if (!firstValid) firstValid = n;
                if (n === activeSessionName) exists = true;
            }
        }
        if (!exists) activeSessionName = firstValid;
        if (activeSpecs) {
            lastGpuSummary = formatSpecsSummary(activeSpecs);
        } else if (!activeSessionName) {
            lastGpuSummary = "";
        }
        if (Boolean(envInfo.running) && ctx.colab.taskProgress && typeof ctx.colab.taskProgress === "object") {
            liveProgress = ctx.colab.taskProgress;
        } else if (!Boolean(envInfo.running)) {
            liveProgress = null;
        }
        syncSavedSpecFromActive();
        maybeAutoProbeSpecs();
    }

    function refreshEnvSnapshot() {
        if (colabTab._unloading || !ctx || !ctx.colab) return;
        var gen = ++colabTab._envSnapGen;
        if (typeof ctx.colab.environmentAsync === "function") {
            ctx.colab.environmentAsync(function(nextEnv) {
                if (colabTab._unloading || gen !== colabTab._envSnapGen) return;
                colabTab._applyEnvSnapshot(nextEnv);
            });
            if (typeof ctx.colab.gatewayStatusAsync === "function") {
                ctx.colab.gatewayStatusAsync(function(nextGw) {
                    if (colabTab._unloading || gen !== colabTab._envSnapGen) return;
                    if (nextGw) colabTab.gatewayInfo = nextGw;
                });
            }
            return;
        }
        var nextEnv = ctx.colab.environment();
        if (colabTab._unloading) return;
        if (typeof ctx.colab.gatewayStatus === "function") {
            var nextGw = ctx.colab.gatewayStatus();
            if (colabTab._unloading) return;
            gatewayInfo = nextGw;
        }
        _applyEnvSnapshot(nextEnv);
    }

    function unloadModels() {
        if (!ctx.colab || !activeSessionName) return;
        var res = ctx.colab.unloadColabModels(activeSessionName);
        if (!res || !res.ok) ctx.showToast((res && res.error) ? res.error : qsTr("释放显存失败"), true);
        else consoleExpanded = true;
    }

    property bool pendingLlmRetry: false

    function restartKernelAction(retryLlmAfter) {
        if (!ctx.colab || !activeSessionName) {
            ctx.showToast(qsTr("请先创建或选择一个云端 GPU 会话"), true);
            return;
        }
        pendingLlmRetry = Boolean(retryLlmAfter);
        var res = ctx.colab.restartKernel(activeSessionName);
        if (!res || !res.ok) {
            pendingLlmRetry = false;
            ctx.showToast((res && res.error) ? res.error : qsTr("重启内核失败"), true);
        } else {
            consoleExpanded = true;
        }
    }

    function installPackagesAndRestart(pkgs, upgrade, restartKernel, retryLlmAfter) {
        if (!ctx.colab || !activeSessionName) {
            ctx.showToast(qsTr("请先创建或选择一个云端 GPU 会话"), true);
            return;
        }
        var list = toList(pkgs);
        if (list.length === 0) {
            ctx.showToast(qsTr("请填写至少一个 Python 包名"), true);
            return;
        }
        pendingLlmRetry = Boolean(retryLlmAfter);
        var res = ctx.colab.installRemotePackages(activeSessionName, list, Boolean(upgrade), Boolean(restartKernel));
        if (!res || !res.ok) {
            pendingLlmRetry = false;
            ctx.showToast((res && res.error) ? res.error : qsTr("安装/升级依赖失败"), true);
        } else {
            consoleExpanded = true;
        }
    }

    function upgradeTransformersAndRestart(fromGit, retryLlmAfter) {
        if (!ctx.colab || !activeSessionName) {
            ctx.showToast(qsTr("请先创建或选择一个云端 GPU 会话"), true);
            return;
        }
        pendingLlmRetry = Boolean(retryLlmAfter);
        var res = (typeof ctx.colab.upgradeTransformers === "function")
            ? ctx.colab.upgradeTransformers(activeSessionName, fromGit !== false, true)
            : ctx.colab.installRemotePackages(
                activeSessionName,
                [fromGit !== false ? "git+https://github.com/huggingface/transformers.git" : "transformers"],
                true,
                true
            );
        if (!res || !res.ok) {
            pendingLlmRetry = false;
            ctx.showToast((res && res.error) ? res.error : qsTr("升级 Transformers 失败"), true);
        } else {
            consoleExpanded = true;
        }
    }

    function listRemoteDir(path) {
        if (!ctx.colab || !activeSessionName) {
            ctx.showToast(qsTr("请先创建或选择一个云端算力会话"), true);
            return;
        }
        var res = ctx.colab.listRemoteFiles(activeSessionName, path || "/content");
        if (!res || !res.ok) ctx.showToast((res && res.error) ? res.error : qsTr("读取云端目录失败"), true);
    }

    function openLaunchGpuPopup() {
        if (ctx.hasSavedSessionSpec) {
            newSessionName = String(ctx.lastSessionName || "mipo-gpu");
            var savedKind = String(ctx.lastAccelKind || "gpu").toLowerCase();
            var savedAccel = String(ctx.lastAccelName || "").toUpperCase();
            for (var i = 0; i < Helpers.COLAB_ACCELERATORS.length; i++) {
                var it = Helpers.COLAB_ACCELERATORS[i];
                if (String(it.kind || "").toLowerCase() === savedKind && String(it.accel || "").toUpperCase() === savedAccel) {
                    accelIdx = i;
                    break;
                }
            }
            highMem = highMemSupported && Boolean(ctx.lastHighMem);
        }
        launchGpuPopup.open();
    }

    Connections {
        target: colabTab.ctx.colab
        enabled: colabTab.ctx.colab !== null

        function onStateChanged() { colabTab.refreshEnvSnapshot(); }
        function onSessionsChanged() { colabTab.refreshEnvSnapshot(); }
        function onOutputsChanged() { colabTab.refreshEnvSnapshot(); }
        function onTaskProgressUpdated(prog) {
            colabTab.liveProgress = (prog && typeof prog === "object") ? prog : null;
        }
        function onLogChanged() {
            if (!colabTab.ctx.colab) return;
            colabTab.consoleText = colabTab.ctx.colab.consoleLog || "";
            if (colabTab.consoleExpanded) {
                Qt.callLater(function() {
                    if (logScroll && logScroll.ScrollBar && logScroll.ScrollBar.vertical) {
                        logScroll.ScrollBar.vertical.position = Math.max(0, 1.0 - logScroll.ScrollBar.vertical.size);
                    }
                });
            }
        }
        function onTaskFinished(taskId, result) {
            colabTab.liveProgress = null;
            colabTab.refreshEnvSnapshot();
            if (!result) return;
            var kind = String(result.kind || "");
            if (!result.ok) {
                colabTab.pendingLlmRetry = false;
                var errKind = String(result.errorKind || "");
                var lostSession = (errKind === "session_lost" || String(result.sessionPruned || "").length > 0);
                if (lostSession
                    && (kind === "llm_chat" || kind === "media" || kind === "python_code")
                    && colabTab.autoRecoverAttempts < 1
                    && colabTab.canAutoReprovision()) {
                    var retryKind = "";
                    var retryPayload = null;
                    if (kind === "llm_chat") {
                        retryKind = "llm";
                    } else if (kind === "media" && mediaPaneView.lastMediaRequest) {
                        retryKind = "media";
                        retryPayload = mediaPaneView.lastMediaRequest;
                    } else if (kind === "python_code" && consolePaneView.lastExecutedCode.length > 0) {
                        retryKind = "python_code";
                        retryPayload = consolePaneView.lastExecutedCode;
                    }
                    if (retryKind.length > 0
                        && colabTab.triggerAutoReprovision(retryKind, retryPayload, qsTr("原云端算力实例已被平台回收"), false)) {
                        return;
                    }
                }
                if (kind === "create_session" || kind === "bootstrap") {
                    colabTab.pendingRetryTask = null;
                }
                var rawErr = String(result.error || qsTr("请查看下方日志"));
                if (kind === "create_session" && rawErr.indexOf("Backend rejected accelerator") >= 0) {
                    colabTab.ctx.showToast(qsTr("云端算力平台拒绝了该型号算力（当前账号等级/区域暂未开放或库存不足），建议改选 A100 / L4 / T4 重试"), true);
                } else {
                    colabTab.ctx.showToast((result.title || qsTr("云端算力任务")) + qsTr("失败：") + rawErr, true);
                }
                colabTab.consoleExpanded = true;
                return;
            }
            if (kind === "install_cli") {
                colabTab.ctx.showToast(qsTr("云端算力 CLI 安装成功！现在可点击「登录云端账号」"), false);
            } else if (kind === "account_sync") {
                var email = colabTab.envInfo.accountEmail || "";
                colabTab.ctx.showToast(email ? (qsTr("已连接云端账号：") + email) : qsTr("已同步云端账号与会话状态"), false);
            } else if (kind === "logout") {
                colabTab.ctx.showToast(qsTr("已退出云端账号并清理本地令牌"), false);
            } else if (kind === "create_session") {
                if (result.gpuInfo) {
                    colabTab.lastGpuSummary = colabTab.formatSpecsSummary(result.gpuInfo);
                }
                var bootCode = String(colabTab.ctx.bootstrapScript || "").trim();
                var targetSess = colabTab.activeSessionName || String(result.sessionName || "") || colabTab.ctx.lastSessionName || colabTab.newSessionName;
                if (colabTab.ctx.bootstrapEnabled && bootCode.length > 0 && colabTab.ctx.colab && targetSess) {
                    colabTab.ctx.showToast(qsTr("云端算力已就绪，正在执行新会话初始化脚本…"), false);
                    var bRes = colabTab.ctx.colab.runBootstrapScript(
                        targetSess,
                        bootCode,
                        colabTab.ctx.hfToken,
                        colabTab.ctx.bootstrapRestartKernel
                    );
                    if (!bRes || !bRes.ok) {
                        colabTab.pendingRetryTask = null;
                        colabTab.ctx.showToast((bRes && bRes.error) ? String(bRes.error) : qsTr("执行初始化脚本失败"), true);
                    } else {
                        colabTab.consoleExpanded = true;
                    }
                } else if (colabTab.pendingRetryTask !== null) {
                    colabTab.ctx.showToast(qsTr("云端算力已重建就绪，正在自动恢复执行原任务…"), false);
                    colabTab.dispatchPendingRetryTask();
                } else if (result.gpuInfo) {
                    colabTab.ctx.showToast(qsTr("云端算力已就绪：") + colabTab.lastGpuSummary, false);
                } else {
                    colabTab.ctx.showToast(qsTr("云端算力会话创建成功！可立即生成视频或跑大模型"), false);
                }
            } else if (kind === "bootstrap") {
                if (colabTab.pendingRetryTask !== null) {
                    colabTab.ctx.showToast(qsTr("初始化脚本已完成，正在自动恢复执行原任务…"), false);
                    colabTab.dispatchPendingRetryTask();
                } else if (result.restartedKernel) {
                    colabTab.ctx.showToast(qsTr("新会话初始化脚本已完成并重启内核，环境已就绪"), false);
                } else {
                    colabTab.ctx.showToast(qsTr("新会话初始化脚本执行完成"), false);
                }
            } else if (kind === "stop_session") {
                colabTab.ctx.showToast(qsTr("已停止并释放云端算力实例（已停止计费）"), false);
            } else if (kind === "gpu_inspect") {
                var g = result.gpuInfo || ({});
                colabTab.lastGpuSummary = colabTab.formatSpecsSummary(g);
                if (g.cuda || g.tpuName) {
                    colabTab.ctx.showToast(qsTr("云端算力规格：") + colabTab.lastGpuSummary, false);
                } else {
                    colabTab.ctx.showToast(qsTr("当前为 CPU 运行时：") + colabTab.lastGpuSummary, false);
                }
            } else if (kind === "unload_models") {
                colabTab.ctx.showToast(qsTr("已释放云端 GPU 缓存显存"), false);
            } else if (kind === "upload") {
                colabTab.ctx.showToast(qsTr("文件已上传到云端"), false);
            } else if (kind === "download") {
                colabTab.ctx.showToast(qsTr("已下载到本地：") + String(result.localPath || ""), false);
            } else if (kind === "delete_file") {
                colabTab.ctx.showToast(qsTr("已删除云端文件"), false);
            } else if (kind === "restart_kernel") {
                if (colabTab.pendingLlmRetry) {
                    colabTab.pendingLlmRetry = false;
                    colabTab.ctx.showToast(qsTr("云端内核已重启，正在自动重试加载模型…"), false);
                    Qt.callLater(function() { llmPaneView.retryLastAction(); });
                } else {
                    colabTab.ctx.showToast(qsTr("云端 Python 内核已重启，新安装的依赖现已生效"), false);
                }
            } else if (kind === "install_pkgs") {
                if (colabTab.pendingLlmRetry) {
                    colabTab.pendingLlmRetry = false;
                    colabTab.ctx.showToast(qsTr("云端依赖已升级并重启内核，正在自动重试加载模型…"), false);
                    Qt.callLater(function() { llmPaneView.retryLastAction(); });
                } else if (result.restartedKernel) {
                    colabTab.ctx.showToast(qsTr("云端依赖安装/升级完成并已自动重启内核，可直接使用新版本"), false);
                } else {
                    colabTab.ctx.showToast(qsTr("云端 Python 依赖安装完成（如升级了已加载库，建议点击「重启内核」生效）"), false);
                }
            } else if (kind === "python_code" || kind === "local_file") {
                colabTab.ctx.showToast(qsTr("云端脚本执行完成（") + (Number(result.elapsedMs || 0) / 1000).toFixed(1) + "s）", false);
            }
        }
        function onLlmReplyReady(res) {
            if (!res) return;
            if (!res.ok
                && String(res.errorKind || "") === "session_lost"
                && colabTab.autoRecoverAttempts < 1
                && colabTab.canAutoReprovision()) {
                var recoverMsgs = colabTab.colabChatMessages.slice();
                if (recoverMsgs.length > 0 && recoverMsgs[recoverMsgs.length - 1].role === "user") {
                    recoverMsgs[recoverMsgs.length - 1] = Object.assign({}, recoverMsgs[recoverMsgs.length - 1], { meta: qsTr("重建算力中…") });
                    colabTab.colabChatMessages = recoverMsgs;
                }
                return;
            }
            var msgs = colabTab.colabChatMessages.slice();
            if (msgs.length > 0 && msgs[msgs.length - 1].role === "user") {
                msgs[msgs.length - 1] = Object.assign({}, msgs[msgs.length - 1], { meta: "" });
            }
            if (res.ok) {
                var meta = String(res.gpuName || "Colab") + " · " + String(res.quantMode || "")
                    + (res.tokensOut ? (" · " + res.tokensOut + " tok") : "")
                    + (res.genSec ? (" · " + res.genSec + "s") : "")
                    + (res.vramAllocatedGb ? (" · VRAM " + res.vramAllocatedGb + "/" + res.vramTotalGb + "GB") : "");
                if (res.preloadOnly) {
                    colabTab.ctx.showToast(String(res.reply || qsTr("模型已预加载到云端 GPU")), false);
                } else {
                    msgs.push({ role: "assistant", text: String(res.reply || qsTr("(空回复)")), model: String(res.modelId || "Cloud GPU"), meta: meta });
                }
            } else {
                msgs.push({
                    role: "assistant",
                    isError: true,
                    errorKind: String(res.errorKind || ""),
                    missingPkgs: colabTab.toList(res.missingPkgs),
                    text: qsTr("[云端 GPU 推理失败] ") + String(res.error || qsTr("请查看下方运行日志")),
                    model: String(res.modelId || "Cloud GPU"),
                    meta: qsTr("错误")
                });
            }
            colabTab.colabChatMessages = msgs;
        }
        function onMediaJobFinished(res) {
            colabTab.refreshEnvSnapshot();
            if (!res) return;
            if (!res.ok
                && String(res.errorKind || "") === "session_lost"
                && colabTab.autoRecoverAttempts < 1
                && colabTab.canAutoReprovision()) {
                return;
            }
            if (res.ok) {
                colabTab.ctx.showToast((res.kind === "image" ? qsTr("图像") : qsTr("视频")) + qsTr("已在云端生成完成，可点击「应用内预览」查看效果，满意后再下载"), false);
            } else {
                colabTab.ctx.showToast(qsTr("云端生成失败：") + String(res.error || qsTr("请查看日志")), true);
            }
        }
        function onMediaPreviewReady(res) {
            colabTab.refreshEnvSnapshot();
            if (!res) return;
            if (res.ok && res.previewUrl) {
                mediaPaneView.openPreviewModal(res.record || null, String(res.previewUrl));
            } else if (!res.ok) {
                colabTab.ctx.showToast(qsTr("加载预览失败：") + String(res.error || qsTr("请查看日志")), true);
            }
        }
        function onMediaDownloadFinished(res) {
            colabTab.refreshEnvSnapshot();
            if (!res) return;
            if (res.ok) {
                colabTab.ctx.showToast(qsTr("已下载保存到：") + String(res.localPath || ""), false);
            } else {
                colabTab.ctx.showToast(qsTr("下载失败：") + String(res.error || qsTr("请查看日志")), true);
            }
        }
        function onGatewayChanged() {
            if (colabTab.ctx.colab && typeof colabTab.ctx.colab.gatewayStatus === "function") {
                colabTab.gatewayInfo = colabTab.ctx.colab.gatewayStatus();
            }
        }
        function onRemoteFilesListed(res) {
            if (res && res.ok) {
                colabTab.remoteFiles = res.entries || [];
            }
        }
    }

    Component.onCompleted: Qt.callLater(function() { if (!colabTab._unloading) colabTab.refreshEnvSnapshot(); })
    Component.onDestruction: colabTab._unloading = true

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        // Row 2: Single Compact Compute Status Bar (44px)
        Rectangle {
            id: computeBar
            Layout.fillWidth: true
            Layout.preferredHeight: 44
            color: colabTab.ctx.cCard
            Rectangle { anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom; height: 1; color: colabTab.ctx.cBorder }

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 14
                anchors.rightMargin: 14
                spacing: 8

                // Left: Account / CLI Pill
                GComputeButton {
                    visible: !Boolean(colabTab.envInfo.colabInstalled)
                    ctx: colabTab.ctx; compact: true; variant: "primary"
                    enabled: !colabTab.isBusy && colabTab.ctx.colab !== null
                    text: qsTr("⬇ 安装算力 CLI")
                    onClicked: {
                        if (!colabTab.ctx.colab) return;
                        var res = colabTab.ctx.colab.installCli();
                        if (!res || !res.ok) colabTab.ctx.showToast((res && res.error) ? res.error : qsTr("安装失败"), true);
                        else colabTab.consoleExpanded = true;
                    }
                }

                GComputeButton {
                    visible: Boolean(colabTab.envInfo.colabInstalled) && !Boolean(colabTab.envInfo.signedIn)
                    ctx: colabTab.ctx; compact: true; variant: "primary"
                    enabled: !colabTab.isBusy
                    text: qsTr("🔑 登录云端账号")
                    onClicked: {
                        if (!colabTab.ctx.colab) return;
                        var res = colabTab.ctx.colab.checkAccountAndUsage();
                        if (!res || !res.ok) colabTab.ctx.showToast((res && res.error) ? res.error : qsTr("登录失败"), true);
                        else colabTab.consoleExpanded = true;
                    }
                }

                Rectangle {
                    id: accountPill
                    visible: Boolean(colabTab.envInfo.colabInstalled) && Boolean(colabTab.envInfo.signedIn)
                    radius: 7
                    Layout.preferredHeight: 28
                    Layout.preferredWidth: Math.min(340, accRow.implicitWidth + 18)
                    color: accMouse.containsMouse ? colabTab.ctx.cHover : colabTab.ctx.cAccentSoft
                    border.width: 1
                    border.color: colabTab.ctx.cAccent

                    RowLayout {
                        id: accRow
                        anchors.fill: parent
                        anchors.leftMargin: 9
                        anchors.rightMargin: 9
                        spacing: 6
                        Label {
                            Layout.fillWidth: true
                            elide: Text.ElideRight
                            font.pixelSize: 11
                            font.bold: true
                            color: colabTab.ctx.cAccent
                            text: String(colabTab.envInfo.accountEmail || qsTr("云端账号"))
                                + (colabTab.envInfo.usageBalance ? (" · " + colabTab.formatUsageShort(colabTab.envInfo.usageBalance)) : "")
                        }
                        Rectangle {
                            visible: Boolean(colabTab.envInfo.colabUpdateAvailable)
                            Layout.preferredWidth: 7
                            Layout.preferredHeight: 7
                            radius: 4
                            color: "#F59E0B"
                        }
                        Label {
                            text: "▾"
                            font.pixelSize: 10
                            color: colabTab.ctx.cAccent
                        }
                    }
                    MouseArea {
                        id: accMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: accountPopup.open()
                    }
                }

                // Middle: Active Session & Compact Hardware Specs Pill
                Rectangle {
                    id: hwPill
                    visible: colabTab.activeSessionName.length > 0
                    radius: 7
                    Layout.preferredHeight: 28
                    Layout.maximumWidth: 460
                    Layout.preferredWidth: Math.min(460, hwRow.implicitWidth + 18)
                    color: hwMouse.containsMouse
                        ? colabTab.ctx.cHover
                        : ((colabTab.activeSessionUnverified || colabTab.activeSessionIsBusy) ? colabTab.ctx.cPanelAlt : colabTab.ctx.cSuccessSoft)
                    border.width: 1
                    border.color: (colabTab.activeSessionUnverified || colabTab.activeSessionIsBusy) ? "#D97706" : colabTab.ctx.cSuccess

                    RowLayout {
                        id: hwRow
                        anchors.fill: parent
                        anchors.leftMargin: 9
                        anchors.rightMargin: 9
                        spacing: 6
                        Rectangle {
                            Layout.preferredWidth: 7
                            Layout.preferredHeight: 7
                            radius: 4
                            color: (colabTab.activeSessionUnverified || colabTab.activeSessionIsBusy) ? "#F59E0B" : colabTab.ctx.cSuccess
                        }
                        Label {
                            Layout.fillWidth: true
                            elide: Text.ElideRight
                            font.pixelSize: 11
                            font.bold: true
                            color: (colabTab.activeSessionUnverified || colabTab.activeSessionIsBusy) ? colabTab.ctx.cText : colabTab.ctx.cSuccess
                            text: colabTab.activeSessionName
                                + (colabTab.compactHardwareLabel() ? (" · " + colabTab.compactHardwareLabel()) : "")
                        }
                        Label {
                            visible: colabTab.sessionsList.length > 1
                            text: "(" + colabTab.sessionsList.length + ")"
                            font.pixelSize: 10
                            color: colabTab.ctx.cMuted
                        }
                        Label {
                            text: "▾"
                            font.pixelSize: 10
                            color: (colabTab.activeSessionUnverified || colabTab.activeSessionIsBusy) ? colabTab.ctx.cMuted : colabTab.ctx.cSuccess
                        }
                    }
                    MouseArea {
                        id: hwMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: hwSpecsPopup.open()
                    }
                }

                GComputeButton {
                    visible: colabTab.activeSessionIsBusy && !colabTab.isBusy && colabTab.activeSessionName.length > 0
                    ctx: colabTab.ctx; compact: true; variant: "danger"
                    text: qsTr("↻ 释放 BUSY 内核")
                    onClicked: colabTab.restartKernelAction(false)
                    ToolTip.visible: hovered
                    ToolTip.delay: 350
                    ToolTip.text: qsTr("云端算力内核仍有未结束的脚本在运行，点击重启内核以立即解除阻塞")
                }

                Label {
                    visible: colabTab.activeSessionName.length === 0
                    text: colabTab.isBusy
                        ? (qsTr("⏳ ") + String(colabTab.envInfo.activeTaskTitle || qsTr("正在执行任务…")))
                        : (colabTab.canAutoReprovision()
                            ? (qsTr("○ 未启动会话 · 已记住 ") + colabTab.lastSpecSummary() + qsTr("（操作时自动重建）"))
                            : qsTr("○ 未启动云端 GPU 会话"))
                    color: colabTab.isBusy ? colabTab.ctx.cAccent : colabTab.ctx.cMuted
                    font.pixelSize: 11
                    elide: Text.ElideRight
                }

                Item { Layout.fillWidth: true }

                // Right: Single Primary CTA
                GComputeButton {
                    visible: colabTab.activeSessionName.length === 0 && Boolean(colabTab.envInfo.colabInstalled)
                    ctx: colabTab.ctx; compact: true; variant: "ghost"
                    activeState: colabTab.ctx.bootstrapEnabled && String(colabTab.ctx.bootstrapScript || "").trim().length > 0
                    text: qsTr("🔄 自动恢复")
                    onClicked: colabTab.openAutoRecoverModal()
                    ToolTip.visible: hovered
                    ToolTip.delay: 400
                    ToolTip.text: qsTr("配置算力被回收后自动重建与新会话初始化脚本")
                }

                GComputeButton {
                    id: launchGpuBtn
                    visible: colabTab.activeSessionName.length === 0
                    ctx: colabTab.ctx; compact: true; variant: "primary"
                    enabled: !colabTab.isBusy && Boolean(colabTab.envInfo.colabInstalled)
                    text: qsTr("⚡ 启动 GPU")
                    onClicked: colabTab.openLaunchGpuPopup()
                }

                GComputeButton {
                    visible: colabTab.activeSessionName.length === 0
                    ctx: colabTab.ctx; compact: true; variant: "ghost"
                    enabled: !colabTab.isBusy && Boolean(colabTab.envInfo.colabInstalled)
                    text: "↻"
                    onClicked: {
                        if (!colabTab.ctx.colab) return;
                        var res = colabTab.ctx.colab.refreshSessions();
                        if (!res || !res.ok) colabTab.ctx.showToast((res && res.error) ? res.error : qsTr("刷新失败"), true);
                    }
                    ToolTip.visible: hovered
                    ToolTip.delay: 400
                    ToolTip.text: qsTr("刷新云端会话列表")
                }

                GComputeButton {
                    id: sessionManageBtn
                    visible: colabTab.activeSessionName.length > 0
                    ctx: colabTab.ctx; compact: true
                    enabled: !colabTab.isBusy
                    text: qsTr("⋯ 会话管理 ▾")
                    onClicked: sessionMenuPopup.open()
                }
            }

            // Account & CLI Details Popup
            Popup {
                id: accountPopup
                parent: accountPill
                y: accountPill.height + 6
                x: 0
                width: 304
                padding: 12
                clip: true
                closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutsideParent
                background: Rectangle {
                    radius: 10
                    color: colabTab.ctx.cCard
                    border.width: 1
                    border.color: colabTab.ctx.cBorderStrong
                }
                contentItem: ColumnLayout {
                    width: accountPopup.availableWidth
                    spacing: 8
                    Label {
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        elide: Text.ElideRight
                        font.pixelSize: 12
                        font.bold: true
                        color: colabTab.ctx.cText
                        text: String(colabTab.envInfo.accountEmail || qsTr("云端账号"))
                    }
                    Label {
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        elide: Text.ElideRight
                        font.pixelSize: 11
                        color: colabTab.ctx.cMuted
                        text: qsTr("算力 CLI v") + String(colabTab.envInfo.colabVersion || "ready")
                            + (colabTab.envInfo.usageBalance ? (" · " + String(colabTab.envInfo.usageBalance)) : "")
                    }
                    Rectangle {
                        visible: Boolean(colabTab.envInfo.colabUpdateAvailable)
                        Layout.fillWidth: true
                        Layout.preferredHeight: cliUpdRow.implicitHeight + 12
                        radius: 8
                        color: colabTab.ctx.cAccentSoft
                        border.width: 1
                        border.color: colabTab.ctx.cAccent
                        RowLayout {
                            id: cliUpdRow
                            anchors.fill: parent
                            anchors.margins: 6
                            spacing: 6
                            Label {
                                Layout.fillWidth: true
                                font.pixelSize: 11
                                font.bold: true
                                color: colabTab.ctx.cAccent
                                text: qsTr("发现 CLI 新版 v") + String(colabTab.envInfo.latestColabVersion || "")
                            }
                            GComputeButton {
                                ctx: colabTab.ctx; compact: true; variant: "primary"
                                enabled: !colabTab.isBusy
                                text: qsTr("升级")
                                onClicked: {
                                    accountPopup.close();
                                    if (!colabTab.ctx.colab) return;
                                    var r = colabTab.ctx.colab.installCli();
                                    if (!r || !r.ok) colabTab.ctx.showToast((r && r.error) ? r.error : qsTr("升级失败"), true);
                                    else colabTab.consoleExpanded = true;
                                }
                            }
                        }
                    }
                    Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: colabTab.ctx.cBorder }
                    GComputeButton {
                        ctx: colabTab.ctx; compact: true; variant: "ghost"
                        Layout.fillWidth: true
                        enabled: !colabTab.isBusy
                        text: qsTr("↻ 同步账号与算力额度")
                        onClicked: {
                            accountPopup.close();
                            if (!colabTab.ctx.colab) return;
                            var res = colabTab.ctx.colab.checkAccountAndUsage();
                            if (!res || !res.ok) colabTab.ctx.showToast((res && res.error) ? res.error : qsTr("同步失败"), true);
                            else colabTab.consoleExpanded = true;
                        }
                    }
                    GComputeButton {
                        ctx: colabTab.ctx; compact: true; variant: "ghost"
                        Layout.fillWidth: true
                        enabled: !colabTab.isBusy
                        text: qsTr("🔑 切换认证方式（当前：") + String(colabTab.envInfo.authMode || "oauth2").toUpperCase() + "）"
                        onClicked: {
                            if (!colabTab.ctx.colab) return;
                            var next = (colabTab.envInfo.authMode === "adc") ? "oauth2" : "adc";
                            colabTab.ctx.colab.setAuthMode(next);
                            colabTab.ctx.showToast(qsTr("已切换算力 CLI 认证方式为：") + next.toUpperCase(), false);
                        }
                    }
                    GComputeButton {
                        ctx: colabTab.ctx; compact: true; variant: "danger"
                        Layout.fillWidth: true
                        enabled: !colabTab.isBusy
                        text: qsTr("退出云端账号")
                        onClicked: {
                            accountPopup.close();
                            if (colabTab.ctx.colab) colabTab.ctx.colab.logoutAccount();
                        }
                    }
                }
            }

            // Hardware Specs & Session Switcher Popup
            Popup {
                id: hwSpecsPopup
                parent: hwPill
                y: hwPill.height + 6
                x: 0
                width: 368
                padding: 12
                clip: true
                closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutsideParent
                background: Rectangle {
                    radius: 10
                    color: colabTab.ctx.cCard
                    border.width: 1
                    border.color: colabTab.ctx.cBorderStrong
                }
                contentItem: ColumnLayout {
                    width: hwSpecsPopup.availableWidth
                    spacing: 8
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        Label {
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            elide: Text.ElideRight
                            font.pixelSize: 12
                            font.bold: true
                            color: colabTab.ctx.cText
                            text: qsTr("云端算力详情 [") + colabTab.activeSessionName + "]"
                        }
                        Rectangle {
                            visible: colabTab.activeSessionObj !== null
                            readonly property string cleanSt: colabTab.formatSessionStatus(colabTab.activeSessionObj ? colabTab.activeSessionObj.status : "")
                            readonly property bool isBusySt: cleanSt === "BUSY"
                            radius: 5
                            Layout.preferredHeight: 20
                            Layout.preferredWidth: Math.min(92, hwStatusLbl.implicitWidth + 12)
                            color: colabTab.activeSessionUnverified
                                ? colabTab.ctx.cPanelAlt
                                : (isBusySt ? colabTab.ctx.cAccentSoft : colabTab.ctx.cSuccessSoft)
                            border.width: 1
                            border.color: colabTab.activeSessionUnverified
                                ? "#D97706"
                                : (isBusySt ? colabTab.ctx.cAccent : colabTab.ctx.cSuccess)
                            Label {
                                id: hwStatusLbl
                                anchors.centerIn: parent
                                width: Math.min(implicitWidth, parent.width - 8)
                                elide: Text.ElideRight
                                horizontalAlignment: Text.AlignHCenter
                                font.pixelSize: 10
                                font.bold: true
                                color: colabTab.activeSessionUnverified
                                    ? "#D97706"
                                    : (parent.isBusySt ? colabTab.ctx.cAccent : colabTab.ctx.cSuccess)
                                text: parent.cleanSt
                            }
                        }
                    }

                    Label {
                        visible: colabTab.activeSessionUnverified
                        Layout.fillWidth: true
                        wrapMode: Text.WordWrap
                        font.pixelSize: 11
                        color: "#D97706"
                        text: (colabTab.activeSessionObj && colabTab.activeSessionObj.tokenExpired)
                            ? qsTr("该本地缓存会话的令牌已过期，可能已被云端平台回收，请点击下方「同步云端会话」核验。")
                            : qsTr("该会话来自本地缓存，尚未向云端核验存活状态。")
                    }

                    ColumnLayout {
                        visible: colabTab.activeSpecs !== null
                        Layout.fillWidth: true
                        spacing: 5
                        Label {
                            Layout.fillWidth: true
                            wrapMode: Text.WordWrap
                            font.pixelSize: 11
                            color: colabTab.ctx.cText
                            text: {
                                var s = colabTab.activeSpecs;
                                if (!s) return "";
                                if (s.cuda) {
                                    var cnt = Number(s.gpuCount || 1) > 1 ? (String(s.gpuCount) + "x ") : "";
                                    var vram = Number(s.vramTotalGb || 0) > 0
                                        ? (" · " + String(s.vramTotalGb) + " GB VRAM"
                                            + (Number(s.vramFreeGb || 0) > 0 ? (qsTr("（可用 ") + String(s.vramFreeGb) + " GB）") : ""))
                                        : "";
                                    return "GPU: " + cnt + String(s.gpuName || "CUDA") + vram;
                                }
                                if (s.tpuName) return "TPU: " + String(s.tpuName);
                                return qsTr("加速卡：无独立 GPU (CPU 运行时)");
                            }
                        }
                        Label {
                            visible: colabTab.activeSpecs !== null && (Number(colabTab.activeSpecs.cpuCores || 0) > 0 || String(colabTab.activeSpecs.cpuModel || "").length > 0)
                            Layout.fillWidth: true
                            wrapMode: Text.WordWrap
                            font.pixelSize: 11
                            color: colabTab.ctx.cTextSec
                            text: {
                                var s = colabTab.activeSpecs;
                                if (!s) return "";
                                var model = String(s.cpuModel || "").replace(/\(R\)/g, "").replace(/\(TM\)/g, "").replace(/CPU\s*/g, "").trim();
                                var cores = Number(s.cpuCores || 0);
                                if (model && cores > 0) return "CPU: " + model + " · " + String(cores) + qsTr(" 核");
                                if (cores > 0) return "CPU: " + String(cores) + qsTr(" 核");
                                return "CPU: " + model;
                            }
                        }
                        Label {
                            visible: colabTab.activeSpecs !== null && Number(colabTab.activeSpecs.ramTotalGb || 0) > 0
                            Layout.fillWidth: true
                            font.pixelSize: 11
                            color: colabTab.ctx.cTextSec
                            text: {
                                var s = colabTab.activeSpecs;
                                if (!s) return "";
                                var avail = Number(s.ramAvailableGb || 0);
                                return qsTr("内存：") + String(s.ramTotalGb) + " GB"
                                    + (avail > 0 ? (qsTr("（可用 ") + String(avail) + " GB）") : "");
                            }
                        }
                        Label {
                            visible: colabTab.activeSpecs !== null && Number(colabTab.activeSpecs.diskFreeGb || 0) > 0
                            Layout.fillWidth: true
                            font.pixelSize: 11
                            color: colabTab.ctx.cTextSec
                            text: {
                                var s = colabTab.activeSpecs;
                                if (!s) return "";
                                var tot = Number(s.diskTotalGb || 0);
                                return qsTr("磁盘可用：") + String(s.diskFreeGb)
                                    + (tot > 0 ? (" / " + String(tot) + " GB") : " GB");
                            }
                        }
                    }

                    Label {
                        visible: colabTab.activeSessionIsBusy
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        wrapMode: Text.WordWrap
                        font.pixelSize: 11
                        color: "#D97706"
                        text: qsTr("云端内核当前为 BUSY 状态（可能有上次未结束的下载或脚本仍在后台运行，新操作会排队卡住）。可点击下方「↻ 释放 BUSY 内核」重启内核立即恢复。")
                    }

                    GComputeButton {
                        visible: colabTab.activeSessionIsBusy
                        ctx: colabTab.ctx; compact: true; variant: "danger"
                        Layout.fillWidth: true; Layout.minimumWidth: 0
                        enabled: !colabTab.isBusy && colabTab.activeSessionName.length > 0
                        text: qsTr("↻ 释放 BUSY 内核")
                        onClicked: {
                            hwSpecsPopup.close();
                            colabTab.restartKernelAction(false);
                        }
                    }

                    Label {
                        visible: colabTab.activeSpecs === null && !colabTab.activeSessionUnverified && !colabTab.activeSessionIsBusy
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        wrapMode: Text.WordWrap
                        font.pixelSize: 11
                        color: colabTab.ctx.cMuted
                        text: qsTr("尚未读取详细硬件规格，点击下方按钮立即探测。")
                    }

                    ColumnLayout {
                        visible: colabTab.sessionsList.length > 1
                        Layout.fillWidth: true
                        spacing: 4
                        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: colabTab.ctx.cBorder }
                        Label { text: qsTr("切换活跃会话"); color: colabTab.ctx.cMuted; font.pixelSize: 10; font.bold: true }
                        Repeater {
                            model: colabTab.sessionsList
                            delegate: GComputeButton {
                                required property var modelData
                                ctx: colabTab.ctx; compact: true
                                Layout.fillWidth: true
                                Layout.minimumWidth: 0
                                activeState: String(modelData.name || "") === colabTab.activeSessionName
                                text: "[" + String(modelData.name || "?") + "] " + String(modelData.hardware || "GPU") + " · " + colabTab.formatSessionStatus(modelData.status)
                                onClicked: {
                                    var n = String(modelData.name || "");
                                    if (n && n !== "?") {
                                        colabTab.activeSessionName = n;
                                        colabTab.maybeAutoProbeSpecs();
                                        hwSpecsPopup.close();
                                    } else {
                                        colabTab.ctx.showToast(qsTr("该会话由外部创建（名称未知），建议新建或用网页端管理"), false);
                                    }
                                }
                            }
                        }
                    }

                    Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: colabTab.ctx.cBorder }
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 6
                        GComputeButton {
                            ctx: colabTab.ctx; compact: true; Layout.fillWidth: true; Layout.minimumWidth: 0
                            enabled: !colabTab.isBusy && colabTab.activeSessionName.length > 0
                            text: qsTr("🔍 刷新硬件规格")
                            onClicked: {
                                hwSpecsPopup.close();
                                if (!colabTab.ctx.colab || !colabTab.activeSessionName) return;
                                var r = colabTab.ctx.colab.inspectGpu(colabTab.activeSessionName);
                                if (!r || !r.ok) colabTab.ctx.showToast((r && r.error) ? r.error : qsTr("读取硬件规格失败"), true);
                                else colabTab.consoleExpanded = true;
                            }
                        }
                        GComputeButton {
                            ctx: colabTab.ctx; compact: true; Layout.fillWidth: true; Layout.minimumWidth: 0
                            enabled: !colabTab.isBusy
                            text: qsTr("↻ 同步云端会话")
                            onClicked: {
                                hwSpecsPopup.close();
                                if (!colabTab.ctx.colab) return;
                                var r = colabTab.ctx.colab.refreshSessions();
                                if (!r || !r.ok) colabTab.ctx.showToast((r && r.error) ? r.error : qsTr("刷新失败"), true);
                            }
                        }
                    }
                }
            }

            // Session Management Menu Popup
            Popup {
                id: sessionMenuPopup
                parent: sessionManageBtn
                y: sessionManageBtn.height + 6
                x: Math.min(0, sessionManageBtn.width - width)
                width: 248
                padding: 8
                clip: true
                closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutsideParent
                background: Rectangle {
                    radius: 10
                    color: colabTab.ctx.cCard
                    border.width: 1
                    border.color: colabTab.ctx.cBorderStrong
                }
                contentItem: ColumnLayout {
                    width: sessionMenuPopup.availableWidth
                    spacing: 4
                    GComputeButton {
                        ctx: colabTab.ctx; compact: true; variant: "ghost"; Layout.fillWidth: true
                        text: qsTr("⚡ 新建 GPU 会话…")
                        onClicked: { sessionMenuPopup.close(); colabTab.openLaunchGpuPopup(); }
                    }
                    GComputeButton {
                        ctx: colabTab.ctx; compact: true; variant: "ghost"; Layout.fillWidth: true
                        text: qsTr("🔄 自动恢复与初始化配置…")
                        onClicked: { sessionMenuPopup.close(); colabTab.openAutoRecoverModal(); }
                    }
                    GComputeButton {
                        ctx: colabTab.ctx; compact: true; variant: "ghost"; Layout.fillWidth: true
                        text: qsTr("↻ 刷新云端会话")
                        onClicked: {
                            sessionMenuPopup.close();
                            if (!colabTab.ctx.colab) return;
                            var r = colabTab.ctx.colab.refreshSessions();
                            if (!r || !r.ok) colabTab.ctx.showToast((r && r.error) ? r.error : qsTr("刷新失败"), true);
                        }
                    }
                    GComputeButton {
                        ctx: colabTab.ctx; compact: true; variant: "ghost"; Layout.fillWidth: true
                        text: qsTr("🔍 刷新硬件规格")
                        onClicked: {
                            sessionMenuPopup.close();
                            if (!colabTab.ctx.colab) return;
                            var r = colabTab.ctx.colab.inspectGpu(colabTab.activeSessionName);
                            if (!r || !r.ok) colabTab.ctx.showToast((r && r.error) ? r.error : qsTr("体检失败"), true);
                            else colabTab.consoleExpanded = true;
                        }
                    }
                    Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: colabTab.ctx.cBorder; Layout.topMargin: 2; Layout.bottomMargin: 2 }
                    GComputeButton {
                        ctx: colabTab.ctx; compact: true; variant: "ghost"; Layout.fillWidth: true
                        text: qsTr("🧹 卸载模型显存")
                        onClicked: { sessionMenuPopup.close(); colabTab.unloadModels(); }
                    }
                    GComputeButton {
                        ctx: colabTab.ctx; compact: true; variant: "ghost"; Layout.fillWidth: true
                        text: qsTr("↻ 重启内核（使新依赖生效）")
                        onClicked: {
                            sessionMenuPopup.close();
                            colabTab.restartKernelAction(false);
                        }
                    }
                    GComputeButton {
                        ctx: colabTab.ctx; compact: true; variant: "ghost"; Layout.fillWidth: true
                        text: qsTr("🚀 升级 Transformers + 重启")
                        onClicked: {
                            sessionMenuPopup.close();
                            colabTab.upgradeTransformersAndRestart(true, false);
                        }
                    }
                    GComputeButton {
                        ctx: colabTab.ctx; compact: true; variant: "ghost"; Layout.fillWidth: true
                        text: qsTr("🌐 在云端网页打开")
                        onClicked: {
                            sessionMenuPopup.close();
                            if (colabTab.ctx.colab) colabTab.ctx.colab.openSessionUrl(colabTab.activeSessionName);
                        }
                    }
                    Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: colabTab.ctx.cBorder; Layout.topMargin: 2; Layout.bottomMargin: 2 }
                    GComputeButton {
                        ctx: colabTab.ctx; compact: true; variant: "danger"; Layout.fillWidth: true
                        text: qsTr("⏹ 停止并释放 VM")
                        onClicked: {
                            sessionMenuPopup.close();
                            if (!colabTab.ctx.colab) return;
                            var res = colabTab.ctx.colab.stopSession(colabTab.activeSessionName);
                            if (!res || !res.ok) colabTab.ctx.showToast((res && res.error) ? res.error : qsTr("停止失败"), true);
                            else colabTab.consoleExpanded = true;
                        }
                    }
                }
            }

            // Launch GPU Session Modal Popup
            Popup {
                id: launchGpuPopup
                modal: true
                dim: true
                anchors.centerIn: Overlay.overlay
                width: 420
                padding: 20
                closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
                Overlay.modal: Rectangle {
                    color: colabTab.ctx.isDark ? "#99050914" : "#440F172A"
                }
                background: Rectangle {
                    radius: 14
                    color: colabTab.ctx.isDark ? "#0F172C" : "#FFFFFF"
                    border.width: 1
                    border.color: colabTab.ctx.cBorderStrong
                }
                contentItem: ColumnLayout {
                    spacing: 12
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        Label {
                            text: qsTr("⚡ 启动云端 GPU/TPU 算力")
                            color: colabTab.ctx.cText
                            font.pixelSize: 15
                            font.bold: true
                            Layout.fillWidth: true
                        }
                        GComputeButton {
                            ctx: colabTab.ctx
                            compact: true
                            variant: "ghost"
                            implicitWidth: 28
                            implicitHeight: 28
                            leftPadding: 0
                            rightPadding: 0
                            text: "✕"
                            onClicked: launchGpuPopup.close()
                        }
                    }

                    Rectangle {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 1
                        color: colabTab.ctx.cBorder
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 6
                        Label { text: qsTr("加速卡型号"); color: colabTab.ctx.cTextSec; font.pixelSize: 12; font.bold: true }
                        GComputeComboBox {
                            id: accelBox
                            ctx: colabTab.ctx
                            Layout.fillWidth: true
                            implicitHeight: 36
                            model: Helpers.colabAccelerators(typeof localeManager !== "undefined" ? localeManager.language : "")
                            textRole: "label"
                            currentIndex: colabTab.accelIdx
                            onActivated: function(idx) {
                                colabTab.accelIdx = idx;
                                if (!colabTab.highMemSupported) colabTab.highMem = false;
                            }
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 10
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 6
                            Label { text: qsTr("会话名称"); color: colabTab.ctx.cTextSec; font.pixelSize: 12; font.bold: true }
                            TextField {
                                Layout.fillWidth: true
                                implicitHeight: 36
                                leftPadding: 11; rightPadding: 11
                                placeholderText: qsTr("会话名")
                                placeholderTextColor: colabTab.ctx.cMuted; color: colabTab.ctx.cText; font.pixelSize: 12
                                text: colabTab.newSessionName
                                onTextChanged: colabTab.newSessionName = text
                                background: Rectangle {
                                    radius: 9
                                    color: colabTab.ctx.cPanelAlt
                                    border.width: activeFocus ? 1.5 : 1
                                    border.color: activeFocus ? colabTab.ctx.cAccent : colabTab.ctx.cBorderStrong
                                }
                            }
                        }
                        ColumnLayout {
                            spacing: 6
                            Label { text: qsTr("内存模式"); color: colabTab.ctx.cTextSec; font.pixelSize: 12; font.bold: true }
                            GComputeButton {
                                ctx: colabTab.ctx
                                implicitHeight: 36
                                enabled: colabTab.highMemSupported
                                activeState: colabTab.highMemSupported && colabTab.highMem
                                text: !colabTab.highMemSupported
                                    ? qsTr("高内存: 不适用")
                                    : (colabTab.highMem ? qsTr("高内存: 开") : qsTr("标准内存"))
                                onClicked: colabTab.highMem = !colabTab.highMem
                            }
                        }
                    }

                    Rectangle {
                        visible: !colabTab.highMemSupported
                        Layout.fillWidth: true
                        implicitHeight: highMemHintLabel.implicitHeight + 14
                        radius: 8
                        color: colabTab.ctx.cPanelAlt
                        border.width: 1
                        border.color: colabTab.ctx.cBorder
                        Label {
                            id: highMemHintLabel
                            anchors.fill: parent
                            anchors.margins: 7
                            anchors.leftMargin: 10
                            anchors.rightMargin: 10
                            wrapMode: Text.WordWrap
                            font.pixelSize: 11
                            color: colabTab.ctx.cMuted
                            text: qsTr("提示：L4 / H100 / TPU 默认已配备大内存或不支持额外 --highmem 参数，已自动跳过高内存选项以防 400 错误。")
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 6
                        GComputeButton {
                            ctx: colabTab.ctx; compact: true; Layout.fillWidth: true
                            activeState: colabTab.ctx.autoReprovisionOnReclaim
                            text: colabTab.ctx.autoReprovisionOnReclaim
                                ? qsTr("✓ 回收后自动按此配置重建")
                                : qsTr("回收后自动按此配置重建")
                            onClicked: {
                                colabTab.ctx.autoReprovisionOnReclaim = !colabTab.ctx.autoReprovisionOnReclaim;
                                colabTab.ctx.saveConfig();
                            }
                        }
                        GComputeButton {
                            ctx: colabTab.ctx; compact: true
                            activeState: colabTab.ctx.bootstrapEnabled && String(colabTab.ctx.bootstrapScript || "").trim().length > 0
                            text: (colabTab.ctx.bootstrapEnabled && String(colabTab.ctx.bootstrapScript || "").trim().length > 0)
                                ? qsTr("✓ 初始化脚本")
                                : qsTr("⚙ 初始化脚本")
                            onClicked: {
                                launchGpuPopup.close();
                                colabTab.openAutoRecoverModal();
                            }
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        Layout.topMargin: 4
                        spacing: 8
                        Item { Layout.fillWidth: true }
                        GComputeButton { ctx: colabTab.ctx; implicitHeight: 34; text: qsTr("取消"); onClicked: launchGpuPopup.close() }
                        GComputeButton {
                            ctx: colabTab.ctx; implicitHeight: 34; variant: "primary"
                            enabled: !colabTab.isBusy && Boolean(colabTab.envInfo.colabInstalled)
                            text: qsTr("⚡ 立即启动")
                            onClicked: {
                                if (!colabTab.ctx.colab) return;
                                var item = Helpers.COLAB_ACCELERATORS[colabTab.accelIdx] || Helpers.COLAB_ACCELERATORS[0];
                                var useHighMem = colabTab.highMemSupported && colabTab.highMem;
                                colabTab.rememberSessionSpec(colabTab.newSessionName, item.kind, item.accel, useHighMem);
                                launchGpuPopup.close();
                                var res = colabTab.ctx.colab.createSession(colabTab.newSessionName, item.kind, item.accel, useHighMem);
                                if (!res || !res.ok) colabTab.ctx.showToast((res && res.error) ? res.error : qsTr("申请会话失败"), true);
                                else colabTab.consoleExpanded = true;
                            }
                        }
                    }
                }
            }

            // Auto-Reprovision & New-Session Bootstrap Modal
            Popup {
                id: autoRecoverPopup
                modal: true
                dim: true
                anchors.centerIn: Overlay.overlay
                width: Math.min(540, (Overlay.overlay ? Overlay.overlay.width : 640) - 36)
                padding: 20
                closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
                Overlay.modal: Rectangle {
                    color: colabTab.ctx.isDark ? "#99050914" : "#440F172A"
                }
                background: Rectangle {
                    radius: 14
                    color: colabTab.ctx.isDark ? "#0F172C" : "#FFFFFF"
                    border.width: 1
                    border.color: colabTab.ctx.cBorderStrong
                }
                contentItem: ColumnLayout {
                    spacing: 10
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        Label {
                            text: qsTr("🔄 算力回收自动恢复与初始化配置")
                            color: colabTab.ctx.cText
                            font.pixelSize: 15
                            font.bold: true
                            Layout.fillWidth: true
                        }
                        GComputeButton {
                            ctx: colabTab.ctx; compact: true; variant: "ghost"
                            implicitWidth: 28; implicitHeight: 28
                            leftPadding: 0; rightPadding: 0
                            text: "✕"
                            onClicked: autoRecoverPopup.close()
                        }
                    }

                    Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: colabTab.ctx.cBorder }

                    Rectangle {
                        Layout.fillWidth: true
                        implicitHeight: savedSpecCol.implicitHeight + 16
                        radius: 10
                        color: colabTab.ctx.cPanelAlt
                        border.width: 1
                        border.color: colabTab.ctx.cBorder
                        ColumnLayout {
                            id: savedSpecCol
                            anchors.fill: parent; anchors.margins: 8; spacing: 6
                            RowLayout {
                                Layout.fillWidth: true; spacing: 6
                                Label {
                                    text: qsTr("已记住的算力配置：")
                                    color: colabTab.ctx.cTextSec; font.pixelSize: 11; font.bold: true
                                }
                                Label {
                                    Layout.fillWidth: true; elide: Text.ElideRight
                                    font.pixelSize: 11; font.bold: true
                                    color: colabTab.ctx.hasSavedSessionSpec ? colabTab.ctx.cAccent : colabTab.ctx.cMuted
                                    text: colabTab.ctx.hasSavedSessionSpec
                                        ? colabTab.lastSpecSummary()
                                        : qsTr("尚未启动过云端会话（首次启动 GPU 后自动记住）")
                                }
                            }
                            GComputeButton {
                                ctx: colabTab.ctx; compact: true; Layout.fillWidth: true
                                activeState: colabTab.ctx.autoReprovisionOnReclaim
                                text: colabTab.ctx.autoReprovisionOnReclaim
                                    ? qsTr("✓ 算力被回收后自动按上次配置重建并重试原任务")
                                    : qsTr("算力被回收后自动按上次配置重建并重试原任务")
                                onClicked: {
                                    colabTab.ctx.autoReprovisionOnReclaim = !colabTab.ctx.autoReprovisionOnReclaim;
                                    colabTab.ctx.saveConfig();
                                }
                            }
                        }
                    }

                    Label {
                        text: qsTr("新会话自动初始化脚本（Bootstrap Python）")
                        color: colabTab.ctx.cText; font.pixelSize: 12; font.bold: true
                    }

                    RowLayout {
                        Layout.fillWidth: true; spacing: 6
                        GComputeButton {
                            ctx: colabTab.ctx; compact: true; Layout.fillWidth: true
                            activeState: colabTab.ctx.bootstrapEnabled
                            text: colabTab.ctx.bootstrapEnabled
                                ? qsTr("✓ 新建/重建会话后自动执行")
                                : qsTr("新建/重建会话后自动执行")
                            onClicked: {
                                colabTab.ctx.bootstrapEnabled = !colabTab.ctx.bootstrapEnabled;
                                colabTab.ctx.saveConfig();
                            }
                        }
                        GComputeButton {
                            ctx: colabTab.ctx; compact: true; Layout.fillWidth: true
                            activeState: colabTab.ctx.bootstrapRestartKernel
                            text: colabTab.ctx.bootstrapRestartKernel
                                ? qsTr("✓ 执行完自动重启内核")
                                : qsTr("执行完自动重启内核")
                            onClicked: {
                                colabTab.ctx.bootstrapRestartKernel = !colabTab.ctx.bootstrapRestartKernel;
                                colabTab.ctx.saveConfig();
                            }
                        }
                    }

                    Flow {
                        Layout.fillWidth: true
                        spacing: 6
                        GComputeButton {
                            ctx: colabTab.ctx; compact: true
                            text: qsTr("🚀 填入：源码升级 Transformers")
                            onClicked: {
                                colabTab.ctx.bootstrapScript = "import subprocess, sys\nsubprocess.check_call([sys.executable, '-m', 'pip', 'install', '-q', '-U', 'git+https://github.com/huggingface/transformers.git', 'accelerate', 'bitsandbytes'])\nprint('Transformers bootstrap ready!')\n";
                                colabTab.ctx.bootstrapEnabled = true;
                                colabTab.ctx.bootstrapRestartKernel = true;
                                colabTab.ctx.saveConfig();
                            }
                        }
                        GComputeButton {
                            ctx: colabTab.ctx; compact: true
                            text: qsTr("📦 填入：升级 Diffusers 全家桶")
                            onClicked: {
                                colabTab.ctx.bootstrapScript = "import subprocess, sys\nsubprocess.check_call([sys.executable, '-m', 'pip', 'install', '-q', '-U', 'diffusers', 'transformers', 'accelerate', 'sentencepiece', 'imageio[ffmpeg]'])\nprint('Diffusers bootstrap ready!')\n";
                                colabTab.ctx.bootstrapEnabled = true;
                                colabTab.ctx.bootstrapRestartKernel = true;
                                colabTab.ctx.saveConfig();
                            }
                        }
                        GComputeButton {
                            ctx: colabTab.ctx; compact: true; variant: "ghost"
                            visible: String(colabTab.ctx.bootstrapScript || "").trim().length > 0
                            text: qsTr("清空")
                            onClicked: {
                                colabTab.ctx.bootstrapScript = "";
                                colabTab.ctx.saveConfig();
                            }
                        }
                    }

                    ScrollView {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 126
                        TextArea {
                            id: bootstrapScriptEdit
                            text: colabTab.ctx.bootstrapScript
                            wrapMode: TextEdit.Wrap; selectByMouse: true
                            font.family: "Menlo, Consolas, monospace"; font.pixelSize: 11
                            color: colabTab.ctx.cText; padding: 9
                            placeholderText: qsTr("输入新建云端实例后自动运行的 Python 代码（如升级最新 transformers、安装私有包等）…")
                            placeholderTextColor: colabTab.ctx.cMuted
                            background: Rectangle {
                                radius: 9; color: colabTab.ctx.cPanelAlt
                                border.width: activeFocus ? 1.5 : 1
                                border.color: activeFocus ? colabTab.ctx.cAccent : colabTab.ctx.cBorderStrong
                            }
                            onTextChanged: {
                                if (colabTab.ctx.bootstrapScript !== text) {
                                    colabTab.ctx.bootstrapScript = text;
                                }
                            }
                        }
                    }

                    Label {
                        Layout.fillWidth: true; wrapMode: Text.WordWrap; font.pixelSize: 10; color: colabTab.ctx.cMuted
                        text: qsTr("说明：云端算力平台闲置回收实例属平台规则无法阻止；开启自动重建后，会话失效时再次发送或生成会自动按上次配置申请新 GPU、执行初始化脚本并继续原任务（单次操作最多自动重试 1 次）。")
                    }

                    RowLayout {
                        Layout.fillWidth: true; Layout.topMargin: 2; spacing: 8
                        Item { Layout.fillWidth: true }
                        GComputeButton {
                            ctx: colabTab.ctx; implicitHeight: 34; variant: "primary"
                            text: qsTr("保存并关闭")
                            onClicked: {
                                colabTab.ctx.saveConfig();
                                autoRecoverPopup.close();
                                colabTab.ctx.showToast(qsTr("已保存自动恢复与初始化配置"), false);
                            }
                        }
                    }
                }
            }
        }

        // Main Workspace Area (order matches Row 1: 0=Media, 1=LLM, 2=API, 3=Console)
        GComputeColabMediaPane {
            id: mediaPaneView
            ctx: colabTab.ctx
            colabTab: colabTab
            visible: colabTab.subMode === 0
        }
        GComputeColabLlmPane {
            id: llmPaneView
            ctx: colabTab.ctx
            colabTab: colabTab
            visible: colabTab.subMode === 1
        }
        GComputeColabApiPane {
            ctx: colabTab.ctx
            colabTab: colabTab
            visible: colabTab.subMode === 2
        }
        GComputeColabConsolePane {
            id: consolePaneView
            ctx: colabTab.ctx
            colabTab: colabTab
            visible: colabTab.subMode === 3
        }

        // Bottom Collapsible Interactive Terminal & Live Streaming Console Drawer
        Rectangle {
            id: consoleDrawer
            readonly property bool showProgressStrip: colabTab.isBusy && colabTab.liveProgress !== null
            Layout.fillWidth: true
            Layout.preferredHeight: (colabTab.consoleExpanded ? 252 : 34) + (showProgressStrip ? 32 : 0)
            color: colabTab.ctx.cPanel
            Rectangle { anchors.left: parent.left; anchors.right: parent.right; anchors.top: parent.top; height: 1; color: colabTab.ctx.cBorder }

            readonly property string detectedOAuthUrl: {
                var txt = String(colabTab.consoleText || "");
                var m = txt.match(/https:\/\/accounts\.google\.com\/o\/oauth2\/auth\?[^\s]+/);
                return m ? m[0] : "";
            }
            readonly property bool awaitingPromptInput: {
                var txt = String(colabTab.consoleText || "").toLowerCase();
                return colabTab.isBusy && (
                    txt.indexOf("enter the authorization code") >= 0
                    || txt.indexOf("enter verification code") >= 0
                    || txt.indexOf("paste the code") >= 0
                    || txt.indexOf("code:") >= 0
                    || txt.indexOf("[y/n]") >= 0
                );
            }

            function submitTerminalInput() {
                if (!colabTab.ctx.colab) return;
                var raw = terminalInputField.text;
                if (colabTab.isBusy) {
                    var res = colabTab.ctx.colab.sendTerminalInput(raw, true);
                    if (res && res.ok) {
                        terminalInputField.text = "";
                    } else if (res && res.error) {
                        colabTab.ctx.showToast(String(res.error), true);
                    }
                } else {
                    var cmd = String(raw || "").trim();
                    if (!cmd) return;
                    var runRes = colabTab.ctx.colab.runTerminalCommand(cmd);
                    if (runRes && runRes.ok) {
                        terminalInputField.text = "";
                    } else if (runRes && runRes.error) {
                        colabTab.ctx.showToast(String(runRes.error), true);
                    }
                }
            }

            ColumnLayout {
                anchors.fill: parent; spacing: 0

                RowLayout {
                    Layout.fillWidth: true; Layout.preferredHeight: 34
                    Layout.leftMargin: 12; Layout.rightMargin: 12; spacing: 8

                    Label {
                        text: colabTab.isBusy
                            ? (consoleDrawer.awaitingPromptInput
                                ? qsTr("⌨️ 等待终端输入（请粘贴授权码并按回车发送）")
                                : (qsTr("⏳ 正在执行：") + String(colabTab.envInfo.activeTaskTitle || qsTr("云端算力任务"))))
                            : (qsTr("📟 云端算力终端") + (colabTab.activeSessionName ? (qsTr(" · 当前会话 [") + colabTab.activeSessionName + "]") : ""))
                        color: consoleDrawer.awaitingPromptInput
                            ? "#F59E0B"
                            : (colabTab.isBusy ? colabTab.ctx.cAccent : colabTab.ctx.cTextSec)
                        font.pixelSize: 11; font.bold: true; elide: Text.ElideRight; Layout.fillWidth: true
                    }

                    GComputeButton {
                        visible: consoleDrawer.detectedOAuthUrl.length > 0
                        ctx: colabTab.ctx; compact: true; variant: "primary"; text: qsTr("🔗 打开授权页面")
                        onClicked: {
                            if (colabTab.ctx.colab && colabTab.ctx.colab.openExternalUrl) {
                                colabTab.ctx.colab.openExternalUrl(consoleDrawer.detectedOAuthUrl);
                            } else {
                                Qt.openUrlExternally(consoleDrawer.detectedOAuthUrl);
                            }
                            terminalInputField.forceActiveFocus();
                        }
                    }
                    GComputeButton {
                        visible: colabTab.isBusy
                        ctx: colabTab.ctx; compact: true; variant: "danger"; text: qsTr("⏹ 终止任务")
                        onClicked: {
                            if (colabTab.ctx.colab) colabTab.ctx.colab.cancelActiveTask();
                        }
                    }
                    GComputeButton {
                        visible: colabTab.consoleExpanded && colabTab.consoleText.length > 0
                        ctx: colabTab.ctx; compact: true; variant: "ghost"; text: qsTr("复制日志")
                        onClicked: colabTab.ctx.copyToClipboard(colabTab.consoleText, qsTr("已复制云端算力运行日志"))
                    }
                    GComputeButton {
                        visible: colabTab.consoleExpanded && colabTab.consoleText.length > 0
                        ctx: colabTab.ctx; compact: true; variant: "ghost"; text: qsTr("清空")
                        onClicked: {
                            if (colabTab.ctx.colab) colabTab.ctx.colab.clearConsoleLog();
                        }
                    }
                    GComputeButton {
                        ctx: colabTab.ctx; compact: true; variant: "ghost"
                        text: colabTab.consoleExpanded ? qsTr("收起终端 ▾") : qsTr("展开终端 ▴")
                        onClicked: colabTab.consoleExpanded = !colabTab.consoleExpanded
                    }
                }

                // Live Model Download / Weight Loading / Generation Progress Bar Strip
                Rectangle {
                    id: progressStrip
                    visible: consoleDrawer.showProgressStrip
                    Layout.fillWidth: true
                    Layout.preferredHeight: 32
                    color: colabTab.ctx.cPanelAlt
                    Rectangle { anchors.left: parent.left; anchors.right: parent.right; anchors.top: parent.top; height: 1; color: colabTab.ctx.cBorder }

                    readonly property real pctValue: (colabTab.liveProgress && colabTab.liveProgress.percent !== undefined)
                        ? Number(colabTab.liveProgress.percent)
                        : -1
                    readonly property bool determinate: pctValue >= 0
                    readonly property string phaseKey: colabTab.liveProgress ? String(colabTab.liveProgress.phase || "") : ""

                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: 12; anchors.rightMargin: 12
                        spacing: 10

                        Rectangle {
                            radius: 5
                            Layout.preferredHeight: 20
                            Layout.preferredWidth: phaseBadgeLbl.implicitWidth + 12
                            color: progressStrip.phaseKey === "download"
                                ? colabTab.ctx.cAccentSoft
                                : (progressStrip.phaseKey === "generate" ? colabTab.ctx.cSuccessSoft : colabTab.ctx.cHover)
                            Label {
                                id: phaseBadgeLbl
                                anchors.centerIn: parent
                                font.pixelSize: 10; font.bold: true
                                color: progressStrip.phaseKey === "download"
                                    ? colabTab.ctx.cAccent
                                    : (progressStrip.phaseKey === "generate" ? colabTab.ctx.cSuccess : colabTab.ctx.cTextSec)
                                text: progressStrip.phaseKey === "download"
                                    ? qsTr("⬇ 下载权重")
                                    : (progressStrip.phaseKey === "generate" ? qsTr("✨ 推理生成") : qsTr("⚙ 加载权重"))
                            }
                        }

                        Label {
                            text: (colabTab.liveProgress && colabTab.liveProgress.label)
                                ? String(colabTab.liveProgress.label)
                                : qsTr("处理中")
                            color: colabTab.ctx.cText
                            font.pixelSize: 11; font.bold: true
                            elide: Text.ElideRight
                            Layout.maximumWidth: 180
                        }

                        Rectangle {
                            id: progressTrack
                            Layout.fillWidth: true
                            Layout.minimumWidth: 110
                            Layout.maximumWidth: 300
                            Layout.preferredHeight: 7
                            radius: 4
                            clip: true
                            color: colabTab.ctx.cBorder

                            Rectangle {
                                visible: progressStrip.determinate
                                anchors.left: parent.left; anchors.top: parent.top; anchors.bottom: parent.bottom
                                width: Math.max(6, Math.min(parent.width, parent.width * Math.max(0, Math.min(100, progressStrip.pctValue)) / 100.0))
                                radius: 4
                                color: progressStrip.phaseKey === "generate" ? colabTab.ctx.cSuccess : colabTab.ctx.cAccent
                                Behavior on width { NumberAnimation { duration: 240; easing.type: Easing.OutCubic } }
                            }

                            Rectangle {
                                id: indetBar
                                visible: !progressStrip.determinate
                                anchors.top: parent.top; anchors.bottom: parent.bottom
                                width: Math.max(36, parent.width * 0.28)
                                radius: 4
                                color: colabTab.ctx.cAccent
                                x: -width
                                SequentialAnimation on x {
                                    running: progressStrip.visible && !progressStrip.determinate
                                    loops: Animation.Infinite
                                    NumberAnimation { from: -indetBar.width; to: progressTrack.width; duration: 1350; easing.type: Easing.InOutQuad }
                                }
                            }
                        }

                        Label {
                            text: (colabTab.liveProgress && colabTab.liveProgress.detail)
                                ? String(colabTab.liveProgress.detail)
                                : (progressStrip.determinate ? (progressStrip.pctValue.toFixed(1) + "%") : qsTr("进行中…"))
                            color: colabTab.ctx.cTextSec
                            font.family: "Menlo, Consolas, monospace"
                            font.pixelSize: 11
                            elide: Text.ElideRight
                            Layout.fillWidth: true
                            horizontalAlignment: Text.AlignRight
                        }
                    }
                }

                ScrollView {
                    id: logScroll
                    visible: colabTab.consoleExpanded
                    Layout.fillWidth: true; Layout.fillHeight: true
                    clip: true
                    topPadding: 2
                    ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
                    TextArea {
                        readOnly: true; selectByMouse: true; wrapMode: TextEdit.Wrap
                        font.family: "Menlo, Consolas, monospace"; font.pixelSize: 11
                        color: colabTab.ctx.cTextSec
                        leftPadding: 12; rightPadding: 12; topPadding: 10; bottomPadding: 10
                        text: colabTab.consoleText.length > 0
                            ? colabTab.formatDisplayConsole(colabTab.consoleText)
                            : qsTr("尚未执行云端算力命令。首次使用步骤：① 点击「🔑 登录云端账号」→ ② 在下方输入授权码按回车发送 → ③ 点击「⚡ 启动 GPU」申请云端算力。")
                        background: Rectangle { color: colabTab.ctx.cBg }
                    }
                }

                // Interactive Stdin / Command Input Bar
                Rectangle {
                    visible: colabTab.consoleExpanded
                    Layout.fillWidth: true
                    Layout.preferredHeight: 38
                    color: colabTab.ctx.cBg
                    Rectangle {
                        anchors.left: parent.left; anchors.right: parent.right; anchors.top: parent.top
                        height: 1
                        color: consoleDrawer.awaitingPromptInput ? "#F59E0B" : colabTab.ctx.cBorder
                    }

                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: 10; anchors.rightMargin: 10
                        spacing: 8

                        Label {
                            text: colabTab.isBusy ? "❯" : "$"
                            color: consoleDrawer.awaitingPromptInput ? "#F59E0B" : colabTab.ctx.cAccent
                            font.family: "Menlo, Consolas, monospace"
                            font.pixelSize: 12; font.bold: true
                        }

                        TextField {
                            id: terminalInputField
                            Layout.fillWidth: true
                            Layout.preferredHeight: 28
                            font.family: "Menlo, Consolas, monospace"
                            font.pixelSize: 12
                            color: colabTab.ctx.cText
                            placeholderTextColor: colabTab.ctx.cMuted
                            placeholderText: colabTab.isBusy
                                ? qsTr("在此输入并按回车发送给当前进程（如粘贴 OAuth 授权码）…")
                                : qsTr("输入云端终端命令按回车执行…")
                            selectByMouse: true
                            background: Rectangle {
                                radius: 6
                                color: colabTab.ctx.cPanel
                                border.width: 1
                                border.color: terminalInputField.activeFocus
                                    ? (consoleDrawer.awaitingPromptInput ? "#F59E0B" : colabTab.ctx.cAccent)
                                    : colabTab.ctx.cBorder
                            }
                            onAccepted: consoleDrawer.submitTerminalInput()
                        }

                        GComputeButton {
                            ctx: colabTab.ctx; compact: true
                            variant: consoleDrawer.awaitingPromptInput ? "primary" : "ghost"
                            text: colabTab.isBusy ? qsTr("发送输入 ↵") : qsTr("执行 ↵")
                            onClicked: consoleDrawer.submitTerminalInput()
                        }
                    }
                }
            }
        }
    }
}
