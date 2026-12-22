import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Dialogs 6.8
import QtQuick.Layouts 6.8
import "McpConnectionHelpers.js" as McpHelpers

MipoCard {
    id: root

    property bool signedIn: false
    property string server: ""
    property string deviceId: ""
    property string deviceName: ""
    property string appsDeviceId: ""
    property string appsDeviceName: ""
    property string newToken: ""
    property bool allowBrowserScope: true
    property bool isActiveView: false
    property var hostResults: ({})
    property string lastHostMethod: ""

    // 0: AI 自己连接 | 1: 本机一键写入
    property int importModeTab: 0
    property bool showPromptPreview: false
    property bool onboardingMode: false

    property var detectedAgents: []
    property bool detectingAgents: false
    property bool agentsDetectedOnce: false
    property int detectedCount: 0
    property int autoInstallableCount: 0
    property int needsAccountSyncCount: 0
    property int quotaIssueCount: 0
    property int quotaFixableCount: 0
    property bool syncingAccountAgents: false
    property bool optimizingAgentQuota: false
    property var selectedBatchIds: []
    property string lastPromptedToken: ""
    property bool pendingPopupAfterDetect: false
    property string batchInstallStatus: ""
    property bool batchInstalling: false
    property string pendingTokenAction: ""

    Timer {
        id: syncAccountTimer
        interval: 15000
        repeat: false
        onTriggered: root.syncingAccountAgents = false
    }

    Timer {
        id: pendingTokenTimer
        interval: 12000
        repeat: false
        onTriggered: root.pendingTokenAction = ""
    }

    function localMcpInfo() {
        if (root.hostResults && root.hostResults["mcp.local.info"] && root.hostResults["mcp.local.info"].url) {
            return root.hostResults["mcp.local.info"];
        }
        if (root.hostResults && root.hostResults["memory.info"] && root.hostResults["memory.info"].localMcp) {
            return root.hostResults["memory.info"].localMcp;
        }
        return ({});
    }
    readonly property string localMcpUrl: String(localMcpInfo().url || "http://127.0.0.1:27645/mcp")
    readonly property string localMcpToken: String(localMcpInfo().token || "")
    readonly property bool localMcpPortConflict: localMcpInfo().portConflict === true
    readonly property bool localMcpReady: localMcpUrl.length > 0 && localMcpToken.length > 0 && !localMcpPortConflict
    // Permanently fixed local loopback endpoint: never switches on sign-in, sign-out, or account change.
    readonly property string mcpUrl: root.localMcpUrl
    readonly property string maskedMcpUrl: root.localMcpUrl
    readonly property string effectiveToken: root.localMcpToken
    readonly property string displayToken: root.localMcpToken.length > 0
        ? (root.localMcpToken.slice(0, 12) + "••••" + root.localMcpToken.slice(-4))
        : qsTr("<正在初始化本机固定 MCP 密钥…>")
    readonly property string agentGuideText: McpHelpers.AGENT_GUIDE_TEXT
    readonly property string agentSelfImportPrompt: buildSelfImportPrompt(resolvedEndpointUrl(), root.effectiveToken)
    readonly property string previewSelfImportPrompt: buildSelfImportPrompt(root.maskedMcpUrl, root.displayToken)

    signal toolRequested(string tool, var payload)
    signal hostRequested(string method, var payload)
    signal bindEmailRequested(string reason)
    signal operationCompleted(string message)

    function resolvedEndpointUrl() {
        return root.mcpUrl.length > 0 ? root.mcpUrl : root.maskedMcpUrl;
    }

    function buildSelfImportPrompt(endpointUrl, tokenOverride) {
        var tok = (tokenOverride !== undefined && String(tokenOverride).length > 0)
            ? String(tokenOverride)
            : root.displayToken;
        return McpHelpers.buildSelfImportPrompt(endpointUrl, tok);
    }

    function toList(value) {
        return McpHelpers.toList(value);
    }

    function detectLocalAgents(force) {
        if (root.detectingAgents && force !== true) return;
        root.detectingAgents = true;
        root.hostRequested("memory.detect_agents", {});
    }

    function detectedToolsList() {
        return McpHelpers.detectedToolsList(root.detectedAgents);
    }

    function allAutoInstallableTools() {
        return McpHelpers.allAutoInstallableTools(root.detectedAgents);
    }

    function syncDefaultSelection() {
        root.selectedBatchIds = McpHelpers.computeDefaultSelection(root.detectedAgents);
    }

    function syncConfiguredAgentsNow() {
        if (!root.localMcpReady) {
            root.hostRequested("mcp.local.info", {});
            root.operationCompleted(root.localMcpPortConflict
                ? qsTr("本机端口 27645 被其他程序占用，请释放后重启 MIPO。")
                : qsTr("本地 MCP 服务正在初始化，请稍候重试"));
            return;
        }
        if (root.syncingAccountAgents) return;
        root.syncingAccountAgents = true;
        syncAccountTimer.restart();
        root.hostRequested("memory.sync_configured_agents", {});
    }

    function optimizeAgentQuotaNow() {
        if (root.optimizingAgentQuota) return;
        root.optimizingAgentQuota = true;
        root.hostRequested("memory.optimize_agents_quota", {});
    }

    function quotaWarningLines() {
        return McpHelpers.collectQuotaWarningLines(root.detectedAgents);
    }

    function isBatchSelected(agentId) {
        return toList(root.selectedBatchIds).indexOf(agentId) >= 0;
    }

    function toggleBatchSelection(agentId) {
        var next = toList(root.selectedBatchIds);
        var idx = next.indexOf(agentId);
        if (idx >= 0) next.splice(idx, 1);
        else next.push(agentId);
        root.selectedBatchIds = next;
    }

    function openDetectedAgentsDialog() {
        if (!root.agentsDetectedOnce) root.detectLocalAgents(true);
        root.syncDefaultSelection();
        detectedAgentsDialog.open();
    }

    function targetDeviceId() {
        return root.deviceId.length > 0 ? root.deviceId : root.appsDeviceId;
    }

    function targetDeviceName() {
        return root.deviceName.length > 0 ? root.deviceName : root.appsDeviceName;
    }

    function createCurrentToken(afterAction) {
        if (!root.signedIn) {
            root.bindEmailRequested(qsTr("云端 MCP 令牌与远程权限配置需先登录邮箱开启云同步（本机 Agent 可直接使用本地回环 MCP，无需登录）。"));
            return false;
        }
        if (root.targetDeviceId().length === 0) {
            root.operationCompleted(qsTr("当前设备尚未就绪，请稍候重试"));
            return false;
        }
        if (afterAction && String(afterAction).length > 0) {
            root.pendingTokenAction = String(afterAction);
            pendingTokenTimer.restart();
        } else {
            root.pendingTokenAction = "";
            pendingTokenTimer.stop();
        }
        var scopes = ["memory"];
        if (root.allowBrowserScope) scopes.push("browser");
        if (appRegistry.hasAutomatableApps) scopes.push("apps");
        root.toolRequested("center.create_mcp_token", {
            name: qsTr("本机 AI Agent"),
            device_id: root.targetDeviceId(),
            device_name: root.targetDeviceName(),
            scopes: scopes
        });
        return true;
    }

    function installSelectedAgents() {
        var picked = toList(root.selectedBatchIds);
        if (picked.length === 0) {
            root.operationCompleted(qsTr("请先勾选至少一个支持一键写入的本机 Agent 工具"));
            return;
        }
        if (!root.localMcpReady) {
            root.hostRequested("mcp.local.info", {});
            root.operationCompleted(root.localMcpPortConflict
                ? qsTr("本机端口 27645 被其他程序占用，请释放后重启 MIPO。")
                : qsTr("本地 MCP 服务正在初始化，请稍候重试"));
            return;
        }
        root.batchInstalling = true;
        root.batchInstallStatus = "";
        root.hostRequested("memory.install_agents_batch", {
            platforms: picked,
            localOnly: true
        });
    }

    TextEdit {
        id: hiddenClipboardArea
        visible: false
    }

    function copyRawText(rawText, feedbackMsg) {
        hiddenClipboardArea.text = String(rawText || "");
        hiddenClipboardArea.selectAll();
        hiddenClipboardArea.copy();
        hiddenClipboardArea.text = "";
        if (feedbackMsg) root.operationCompleted(feedbackMsg);
        return true;
    }

    function copySelfImportPrompt() {
        if (!root.localMcpReady) {
            root.hostRequested("mcp.local.info", {});
            root.operationCompleted(root.localMcpPortConflict
                ? qsTr("本机端口 27645 被其他程序占用，请释放后重启 MIPO。")
                : qsTr("本地 MCP 服务正在初始化，请稍候重试"));
            return false;
        }
        return copyRawText(
            root.buildSelfImportPrompt(root.localMcpUrl, root.localMcpToken),
            qsTr("已复制固定本地 MCP 自导入文案（") + root.localMcpUrl + qsTr("），直接发给 Agent 即可！")
        );
    }

    function requestExportDoc() {
        if (!root.localMcpReady) {
            root.hostRequested("mcp.local.info", {});
            root.operationCompleted(root.localMcpPortConflict
                ? qsTr("本机端口 27645 被其他程序占用，请释放后重启 MIPO。")
                : qsTr("本地 MCP 服务正在初始化，请稍候重试"));
            return;
        }
        exportDocDialog.open();
    }

    onSignedInChanged: {
        batchInstallStatus = "";
        syncingAccountAgents = false;
        syncAccountTimer.stop();
        if (!signedIn) {
            lastPromptedToken = "";
            pendingTokenAction = "";
            pendingTokenTimer.stop();
        }
    }

    onIsActiveViewChanged: {
        if (isActiveView) {
            if (!root.localMcpReady) root.hostRequested("mcp.local.info", {});
            if (!agentsDetectedOnce) detectLocalAgents(false);
        }
    }

    onNewTokenChanged: {
        if (newToken.length > 0 && newToken !== lastPromptedToken) {
            lastPromptedToken = newToken;
            pendingTokenTimer.stop();
            var action = root.pendingTokenAction;
            root.pendingTokenAction = "";
            if (action === "copy_prompt") {
                if (root.copyRawText(
                        root.buildSelfImportPrompt(root.resolvedEndpointUrl(), root.newToken),
                        qsTr("已自动生成连接密钥并复制完整文案（已内含真实 Token 与接入地址），直接发给 Agent 即可！"))) {
                    copySelfImportBtn.copied = true;
                    selfCopyReset.restart();
                }
                if (detectedAgentsDialog.visible) detectedAgentsDialog.close();
                return;
            }
            if (action === "export_md") {
                exportDocDialog.open();
                return;
            }
            if (action === "batch_install") {
                root.installSelectedAgents();
                return;
            }
            if (isActiveView && signedIn) {
                syncDefaultSelection();
                if (!agentsDetectedOnce) {
                    pendingPopupAfterDetect = true;
                    detectLocalAgents(true);
                } else if (detectedToolsList().length > 0) {
                    detectedAgentsDialog.open();
                }
            }
        }
    }

    onHostResultsChanged: {
        if (lastHostMethod === "memory.detect_agents" || lastHostMethod === "memory.detectAgents") {
            var res = hostResults[lastHostMethod] || {};
            detectingAgents = false;
            agentsDetectedOnce = true;
            detectedAgents = toList(res.agents);
            detectedCount = Number(res.detectedCount || 0);
            autoInstallableCount = Number(res.autoInstallableCount || 0);
            needsAccountSyncCount = Number(res.needsAccountSyncCount || 0);
            quotaIssueCount = Number(res.quotaIssueCount || 0);
            quotaFixableCount = Number(res.quotaFixableCount || 0);
            syncDefaultSelection();
            if (pendingPopupAfterDetect) {
                pendingPopupAfterDetect = false;
                if (isActiveView && signedIn && newToken.length > 0 && detectedCount > 0 && !detectedAgentsDialog.visible) {
                    detectedAgentsDialog.open();
                }
            }
        } else if (lastHostMethod === "memory.install_agents_batch" || lastHostMethod === "memory.installAgentsBatch") {
            batchInstalling = false;
            var formattedBatch = McpHelpers.formatBatchInstallStatus(hostResults[lastHostMethod] || {});
            batchInstallStatus = formattedBatch.text;
            if (formattedBatch.okCount > 0) detectedAgentsDialog.close();
        } else if (lastHostMethod === "memory.sync_configured_agents" || lastHostMethod === "memory.syncConfiguredAgents") {
            syncAccountTimer.stop();
            syncingAccountAgents = false;
            var syncMsg = McpHelpers.formatAccountSyncStatus(hostResults[lastHostMethod] || {});
            if (syncMsg.length > 0) batchInstallStatus = syncMsg;
            detectLocalAgents(true);
        } else if (lastHostMethod === "memory.optimize_agents_quota" || lastHostMethod === "memory.optimizeAgentsQuota") {
            optimizingAgentQuota = false;
            var optMsg = McpHelpers.formatQuotaOptimizeStatus(hostResults[lastHostMethod] || {});
            if (optMsg.length > 0) batchInstallStatus = optMsg;
            detectLocalAgents(true);
        }
    }

    Component.onCompleted: {
        if (isActiveView) {
            if (!root.localMcpReady) root.hostRequested("mcp.local.info", {});
            if (!agentsDetectedOnce) detectLocalAgents(false);
        }
    }

    FileDialog {
        id: exportDocDialog
        title: qsTr("导出 MCP 自导入指引文档 (.md)")
        fileMode: FileDialog.SaveFile
        defaultSuffix: "md"
        nameFilters: [qsTr("Markdown 文档 (*.md)"), qsTr("所有文件 (*)")]
        onAccepted: {
            var res = appRegistry.writeTextFile(
                selectedFile.toString(),
                root.buildSelfImportPrompt(root.resolvedEndpointUrl(), root.effectiveToken)
            );
            root.operationCompleted(res.ok ? (qsTr("已导出导入文档：") + res.path) : (res.message || qsTr("导出失败")));
        }
    }

    McpDetectedAgentsDialog {
        id: detectedAgentsDialog
        actionsRoot: root
    }

    elevated: true
    implicitHeight: formCol.implicitHeight + 36
    Behavior on implicitHeight { enabled: !themeManager.reducedMotion; NumberAnimation { duration: 160; easing.type: Easing.OutCubic } }

    ColumnLayout {
        id: formCol
        anchors.fill: parent
        anchors.margins: 18
        spacing: 14

        // Header
        RowLayout {
            Layout.fillWidth: true
            spacing: 10
            Rectangle {
                Layout.preferredWidth: 34; Layout.preferredHeight: 34; radius: 10
                color: themeManager.colors.accentSurface
                border.color: themeManager.colors.accentBorder
                Icon { anchors.centerIn: parent; name: "agent"; size: 17; color: themeManager.colors.accent }
            }
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2
                RowLayout {
                    spacing: 8
                    Label {
                        text: qsTr("接入新的 AI Agent")
                        color: themeManager.colors.text
                        font.pixelSize: 16
                        font.bold: true
                    }
                    MipoBadge {
                        visible: root.localMcpReady
                        text: qsTr("固定本地地址已就绪")
                        tone: "success"
                        dot: true
                        compact: true
                    }
                    MipoBadge {
                        visible: root.localMcpPortConflict
                        text: qsTr("端口 27645 被占用")
                        tone: "danger"
                        dot: true
                        compact: true
                    }
                    MipoBadge {
                        visible: root.agentsDetectedOnce
                        text: qsTr("已发现 ") + root.detectedCount + qsTr(" 个本机工具")
                        tone: root.detectedCount > 0 ? "success" : "neutral"
                        dot: root.detectedCount > 0
                        compact: true
                    }
                }
                Label {
                    text: qsTr("所有本机 AI Agent 统一接入固定本地 MCP 地址，登录、退出或切换云同步账号均不会变更配置。")
                    color: themeManager.colors.muted
                    font.pixelSize: 12
                    elide: Text.ElideRight
                    Layout.fillWidth: true
                }
            }
            MipoButton {
                implicitHeight: 32
                iconName: "sync"
                loading: root.detectingAgents
                text: qsTr("扫描本机工具")
                onClicked: root.detectLocalAgents(true)
            }
        }

        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: themeManager.colors.borderSubtle }

        // Always-visible Fixed Local Loopback MCP Info Strip
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: localMcpStripRow.implicitHeight + 18
            radius: 11
            color: root.localMcpPortConflict ? themeManager.colors.dangerSurface : themeManager.colors.successSurface
            border.color: root.localMcpPortConflict ? themeManager.colors.dangerBorder : themeManager.colors.successBorder
            RowLayout {
                id: localMcpStripRow
                anchors.fill: parent
                anchors.margins: 9
                spacing: 10
                Icon {
                    name: root.localMcpPortConflict ? "warning" : "database"
                    size: 16
                    color: root.localMcpPortConflict ? themeManager.colors.danger : themeManager.colors.success
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2
                    Label {
                        text: root.localMcpPortConflict
                            ? qsTr("固定本地 MCP 端口 27645 被其他程序占用，请释放该端口后重启 MIPO。")
                            : (qsTr("固定本地 MCP 地址：") + root.localMcpUrl)
                        color: root.localMcpPortConflict ? themeManager.colors.dangerText : themeManager.colors.text
                        font.pixelSize: 12
                        font.bold: true
                        elide: Text.ElideMiddle
                        Layout.fillWidth: true
                    }
                    Label {
                        text: qsTr("固定为本机地址，随时安全读写本机加密记忆与已安装子应用，开启云同步后自动多设备同步。")
                        color: themeManager.colors.muted
                        font.pixelSize: 11
                        wrapMode: Text.WordWrap
                        Layout.fillWidth: true
                    }
                }
                MipoButton {
                    visible: !root.localMcpPortConflict
                    flat: true
                    implicitHeight: 28
                    text: qsTr("复制地址")
                    onClicked: root.copyRawText(root.localMcpUrl, qsTr("已复制固定本地 MCP 地址"))
                }
            }
        }

        // Quick toggle: Stop local MCP on MIPO exit (Default ON; turn OFF to use without starting MIPO)
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: mcpExitPolicyRow.implicitHeight + 16
            radius: 11
            color: themeManager.colors.surfaceRaised
            border.color: themeManager.colors.border
            RowLayout {
                id: mcpExitPolicyRow
                anchors.fill: parent
                anchors.margins: 8
                anchors.leftMargin: 12
                anchors.rightMargin: 12
                spacing: 10
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2
                    Label {
                        text: qsTr("退出 MIPO 时同时停止本地 MCP 服务")
                        color: themeManager.colors.text
                        font.pixelSize: 12
                        font.weight: Font.Medium
                        Layout.fillWidth: true
                    }
                    Label {
                        text: qsTr("默认开启：退出 MIPO 后本地 MCP (127.0.0.1:27645) 将同步停止；关闭后将转为后台常驻并开启开机静默启动，不启动 MIPO 主界面也能随时使用")
                        color: themeManager.colors.muted
                        font.pixelSize: 11
                        wrapMode: Text.WordWrap
                        Layout.fillWidth: true
                    }
                }
                MipoSwitch {
                    checked: typeof windowController !== "undefined" && windowController ? windowController.keepDaemonOnExit !== true : true
                    onToggled: {
                        if (typeof windowController !== "undefined" && windowController && windowController.setKeepDaemonOnExit) {
                            var keepAlive = !checked;
                            windowController.setKeepDaemonOnExit(keepAlive);
                            if (typeof memoryBridge !== "undefined" && memoryBridge && memoryBridge.ready) {
                                memoryBridge.call("daemon.settings.set", { keepDaemonOnExit: keepAlive });
                            }
                            if (windowController.setDaemonAutoStartEnabled) {
                                windowController.setDaemonAutoStartEnabled(keepAlive);
                            }
                            root.operationCompleted(keepAlive
                                ? qsTr("已关闭：退出 MIPO 后本地 MCP 将继续在后台运行并开机静默启动（不启动 MIPO 也能使用）")
                                : qsTr("已开启：退出 MIPO 时将同时停止本地 MCP 服务"));
                        }
                    }
                }
            }
        }

        // Optional migration banner when existing local agent configs still point to an older cloud URL or old token
        Rectangle {
            visible: root.needsAccountSyncCount > 0 && root.localMcpReady
            Layout.fillWidth: true
            implicitHeight: syncWarnRow.implicitHeight + 20
            radius: 12
            color: themeManager.colors.warningSurface
            border.color: themeManager.colors.warningBorder

            RowLayout {
                id: syncWarnRow
                anchors.fill: parent
                anchors.margins: 12
                spacing: 10
                Icon { name: "warning"; size: 17; color: themeManager.colors.warning }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2
                    Label {
                        text: qsTr("检测到 ") + root.needsAccountSyncCount + qsTr(" 个本机 Agent 配置尚未指向固定本地 MCP 地址")
                        color: themeManager.colors.warning
                        font.pixelSize: 13
                        font.bold: true
                        wrapMode: Text.WordWrap
                        Layout.fillWidth: true
                    }
                    Label {
                        text: qsTr("点击右侧按钮可将已配置的本机 Agent 一键切换为固定本地地址（") + root.localMcpUrl + qsTr("），保留其他 MCP 服务与自定义规则；此操作仅在您点击时执行。")
                        color: themeManager.colors.textSecondary
                        font.pixelSize: 12
                        wrapMode: Text.WordWrap
                        Layout.fillWidth: true
                    }
                }
                MipoButton {
                    variant: "primary"
                    implicitHeight: 32
                    iconName: "sync"
                    loading: root.syncingAccountAgents
                    text: root.syncingAccountAgents ? qsTr("正在切换…") : qsTr("切换为固定本地地址")
                    onClicked: root.syncConfiguredAgentsNow()
                }
            }
        }

        // Universal Cross-Tool Dynamic Reasoning & Quota Health Banner
        Rectangle {
            visible: root.quotaIssueCount > 0
            Layout.fillWidth: true
            implicitHeight: quotaWarnCol.implicitHeight + 22
            radius: 12
            color: root.quotaFixableCount > 0 ? themeManager.colors.warningSurface : themeManager.colors.surfaceRaised
            border.color: root.quotaFixableCount > 0 ? themeManager.colors.warningBorder : themeManager.colors.border

            ColumnLayout {
                id: quotaWarnCol
                anchors.fill: parent
                anchors.margins: 12
                spacing: 8

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 10
                    Icon {
                        name: "bolt"
                        size: 17
                        color: root.quotaFixableCount > 0 ? themeManager.colors.warning : themeManager.colors.accent
                    }
                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 2
                        Label {
                            text: qsTr("检测到 ") + root.quotaIssueCount + qsTr(" 项跨工具配额与推理优化建议")
                            color: root.quotaFixableCount > 0 ? themeManager.colors.warning : themeManager.colors.text
                            font.pixelSize: 13
                            font.bold: true
                            wrapMode: Text.WordWrap
                            Layout.fillWidth: true
                        }
                        Label {
                            text: qsTr("已为所有接入的 AI 工具启用动态推理路由；点击右侧可移除写死的静态高推理/高倍率锁定与冗余旧版 MCP，让模型按任务复杂度自动选择推理深度。")
                            color: themeManager.colors.textSecondary
                            font.pixelSize: 12
                            wrapMode: Text.WordWrap
                            Layout.fillWidth: true
                        }
                    }
                    MipoButton {
                        visible: root.quotaFixableCount > 0
                        variant: "primary"
                        implicitHeight: 32
                        iconName: "bolt"
                        loading: root.optimizingAgentQuota
                        text: root.optimizingAgentQuota ? qsTr("正在优化…") : qsTr("一键优化动态推理")
                        onClicked: root.optimizeAgentQuotaNow()
                    }
                }

                Label {
                    visible: root.quotaWarningLines().length > 0
                    Layout.fillWidth: true
                    text: root.quotaWarningLines().join("\n")
                    color: themeManager.colors.muted
                    font.pixelSize: 11
                    lineHeight: 1.4
                    wrapMode: Text.WordWrap
                }
            }
        }

        Rectangle {
            visible: root.batchInstallStatus.length > 0
            Layout.fillWidth: true
            implicitHeight: batchResRow.implicitHeight + 16
            radius: 10
            color: themeManager.colors.successSurface
            border.color: themeManager.colors.successBorder
            RowLayout {
                id: batchResRow
                anchors.fill: parent
                anchors.margins: 8
                spacing: 8
                Label {
                    text: root.batchInstallStatus
                    color: themeManager.colors.success
                    font.pixelSize: 12
                    wrapMode: Text.WordWrap
                    Layout.fillWidth: true
                }
                MipoButton {
                    flat: true
                    implicitWidth: 26
                    implicitHeight: 26
                    text: "×"
                    onClicked: root.batchInstallStatus = ""
                }
            }
        }

        // Unified 2-Mode Import Switcher (AI Self-Import | Local One-Click Write)
        ColumnLayout {
            Layout.fillWidth: true
            spacing: 10

            RowLayout {
                Layout.fillWidth: true
                spacing: 10
                Label {
                    text: qsTr("选择接入方式")
                    color: themeManager.colors.text
                    font.pixelSize: 14
                    font.bold: true
                }
                Rectangle {
                    radius: 10
                    color: themeManager.colors.surfaceRaised
                    border.color: themeManager.colors.border
                    implicitHeight: segRow.implicitHeight + 6
                    implicitWidth: segRow.implicitWidth + 6
                    RowLayout {
                        id: segRow
                        anchors.centerIn: parent
                        spacing: 4
                        Repeater {
                            model: [
                                { idx: 0, label: qsTr("AI 自己连接（推荐）"), badge: "" },
                                { idx: 1, label: qsTr("本机一键写入"), badge: root.autoInstallableCount > 0 ? String(root.autoInstallableCount) : "" }
                            ]
                            delegate: Rectangle {
                                id: segBtn
                                required property var modelData
                                readonly property bool selected: root.importModeTab === modelData.idx
                                implicitHeight: 28
                                implicitWidth: segLblRow.implicitWidth + 18
                                radius: 7
                                color: selected ? themeManager.colors.accentSurface : (segMouse.containsMouse ? themeManager.colors.hover : "transparent")
                                border.width: selected ? 1 : 0
                                border.color: selected ? themeManager.colors.accentBorder : "transparent"

                                RowLayout {
                                    id: segLblRow
                                    anchors.centerIn: parent
                                    spacing: 6
                                    Label {
                                        text: segBtn.modelData.label
                                        color: segBtn.selected ? themeManager.colors.accentText : themeManager.colors.textSecondary
                                        font.pixelSize: 12
                                        font.weight: segBtn.selected ? Font.DemiBold : Font.Normal
                                    }
                                    MipoBadge {
                                        visible: segBtn.modelData.badge.length > 0
                                        text: segBtn.modelData.badge
                                        tone: segBtn.selected ? "accent" : "neutral"
                                        compact: true
                                    }
                                }

                                MouseArea {
                                    id: segMouse
                                    anchors.fill: parent
                                    hoverEnabled: true
                                    cursorShape: Qt.PointingHandCursor
                                    onClicked: root.importModeTab = segBtn.modelData.idx
                                }
                            }
                        }
                    }
                }
                Item { Layout.fillWidth: true }
            }

            // Mode 0: Universal Copy Prompt for Agent Self-Import
            Rectangle {
                visible: root.importModeTab === 0
                Layout.fillWidth: true
                implicitHeight: mode0Col.implicitHeight + 24
                radius: 12
                color: themeManager.colors.surfaceRaised
                border.color: themeManager.colors.border

                ColumnLayout {
                    id: mode0Col
                    anchors.fill: parent
                    anchors.margins: 14
                    spacing: 10

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 10
                        Label {
                            text: qsTr("支持 Antigravity、Claude Code、Codex、Cursor、OpenCode、Windsurf 等任意工具；复制发给 Agent 后将自动完成配置，遇到异常也可由 Agent 自行排查。")
                            color: themeManager.colors.muted
                            font.pixelSize: 12
                            wrapMode: Text.WordWrap
                            Layout.fillWidth: true
                        }
                        MipoButton {
                            flat: true
                            implicitHeight: 32
                            text: root.showPromptPreview ? qsTr("收起文案预览") : qsTr("预览文案")
                            onClicked: root.showPromptPreview = !root.showPromptPreview
                        }
                        MipoButton {
                            implicitHeight: 32
                            iconName: "folder"
                            loading: root.pendingTokenAction === "export_md"
                            text: root.pendingTokenAction === "export_md" ? qsTr("正在生成…") : qsTr("导出 .md")
                            onClicked: root.requestExportDoc()
                        }
                        MipoButton {
                            id: copySelfImportBtn
                            property bool copied: false
                            variant: "primary"
                            implicitHeight: 32
                            loading: root.pendingTokenAction === "copy_prompt"
                            text: copied
                                ? qsTr("已复制（含真实 Token）")
                                : (root.pendingTokenAction === "copy_prompt" ? qsTr("正在生成 Token…") : qsTr("一键复制发给 Agent"))
                            onClicked: {
                                if (root.copySelfImportPrompt()) {
                                    copied = true;
                                    selfCopyReset.restart();
                                }
                            }
                            Timer { id: selfCopyReset; interval: 2200; repeat: false; onTriggered: copySelfImportBtn.copied = false }
                        }
                    }

                    MipoTextArea {
                        id: selfImportPromptArea
                        visible: root.showPromptPreview
                        Layout.fillWidth: true
                        Layout.preferredHeight: 170
                        readOnly: true
                        text: root.previewSelfImportPrompt
                        font.family: "Menlo"
                        font.pixelSize: 11
                        color: themeManager.colors.textSecondary
                        wrapMode: TextEdit.Wrap
                        background: Rectangle {
                            radius: 8
                            color: themeManager.colors.surface
                            border.color: themeManager.colors.border
                        }
                    }
                }
            }

            // Mode 1: Detected Local Agents Batch Write
            Rectangle {
                visible: root.importModeTab === 1
                Layout.fillWidth: true
                implicitHeight: batchBoxCol.implicitHeight + 24
                radius: 12
                color: themeManager.colors.surfaceRaised
                border.color: themeManager.colors.border

                ColumnLayout {
                    id: batchBoxCol
                    anchors.fill: parent
                    anchors.margins: 14
                    spacing: 10

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        Label {
                            text: qsTr("自动检测到本机可写入配置的工具")
                            color: themeManager.colors.text
                            font.pixelSize: 13
                            font.bold: true
                        }
                        MipoBadge {
                            text: root.autoInstallableCount + qsTr(" 个已安装可写入")
                            tone: root.autoInstallableCount > 0 ? "success" : "neutral"
                            compact: true
                        }
                        Item { Layout.fillWidth: true }
                        MipoButton {
                            implicitHeight: 30
                            text: qsTr("重新扫描")
                            loading: root.detectingAgents
                            onClicked: root.detectLocalAgents(true)
                        }
                        MipoButton {
                            variant: "primary"
                            implicitHeight: 30
                            loading: root.batchInstalling
                            enabled: root.localMcpReady && root.selectedBatchIds.length > 0
                            text: qsTr("一键写入所选 (") + root.selectedBatchIds.length + ")"
                            onClicked: root.installSelectedAgents()
                        }
                    }

                    Flow {
                        Layout.fillWidth: true
                        spacing: 8
                        Repeater {
                            model: root.allAutoInstallableTools()
                            delegate: Rectangle {
                                id: localChip
                                required property var modelData
                                readonly property bool picked: root.isBatchSelected(modelData.id)
                                width: localChipRow.implicitWidth + 20
                                height: 34
                                radius: 9
                                color: picked ? themeManager.colors.accentSurface : themeManager.colors.surface
                                border.color: picked ? themeManager.colors.accent : themeManager.colors.border

                                RowLayout {
                                    id: localChipRow
                                    anchors.centerIn: parent
                                    spacing: 6
                                    MipoCheckBox {
                                        checked: localChip.picked
                                        onClicked: root.toggleBatchSelection(localChip.modelData.id)
                                    }
                                    Label {
                                        text: localChip.modelData.name
                                        color: localChip.picked ? themeManager.colors.accentText : themeManager.colors.text
                                        font.pixelSize: 12
                                        font.bold: localChip.modelData.detected === true
                                    }
                                    MipoBadge {
                                        visible: localChip.modelData.alreadyConfigured === true
                                        text: localChip.modelData.needsAccountSync === true ? qsTr("旧版/非本地地址") : qsTr("已配置")
                                        tone: localChip.modelData.needsAccountSync === true ? "warning" : "success"
                                        compact: true
                                    }
                                    MipoBadge {
                                        visible: localChip.modelData.detected === true && localChip.modelData.alreadyConfigured !== true
                                        text: qsTr("已安装")
                                        tone: "accent"
                                        compact: true
                                    }
                                    MipoBadge {
                                        visible: Number(localChip.modelData.quotaFixableCount || 0) > 0
                                        text: qsTr("动态推理可优化")
                                        tone: "warning"
                                        compact: true
                                    }
                                }

                                MouseArea {
                                    anchors.fill: parent
                                    cursorShape: Qt.PointingHandCursor
                                    onClicked: root.toggleBatchSelection(localChip.modelData.id)
                                }
                            }
                        }
                    }
                }
            }
        }

        // Compact Security Footer Note
        RowLayout {
            Layout.fillWidth: true
            spacing: 6
            Icon { name: "shield"; size: 13; color: themeManager.colors.muted }
            Label {
                text: qsTr("仅监听本机回环地址（127.0.0.1:27645）并校验专属本地密钥，外部网络无法访问；点击复制、导出或一键写入时自动填入完整配置。")
                color: themeManager.colors.muted
                font.pixelSize: 11
                wrapMode: Text.WordWrap
                Layout.fillWidth: true
            }
        }
    }
}
