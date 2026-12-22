import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "DevProxyHelpers.js" as Helpers

ScrollView {
    id: cfgScroll
    required property var ctx
    property bool showPbLogs: false

    visible: cfgScroll.ctx.activeNavIndex === 1
    Layout.fillWidth: true
    Layout.fillHeight: true
    clip: true
    contentWidth: availableWidth
    ScrollBar.horizontal.policy: ScrollBar.AlwaysOff

    Item {
        width: cfgScroll.availableWidth
        implicitHeight: cfgCol.implicitHeight + 36

        ColumnLayout {
            id: cfgCol
            width: Math.min(parent.width - 36, 860)
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.top: parent.top
            anchors.topMargin: 16
            spacing: 14

            // Card 1: Local Dev Proxy Address & Options
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: proxyCfgInner.implicitHeight + 28
                radius: 13
                color: cfgScroll.ctx.cCard
                border.color: cfgScroll.ctx.cBorder
                border.width: 1

                ColumnLayout {
                    id: proxyCfgInner
                    anchors.fill: parent
                    anchors.margins: 16
                    spacing: 12

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        Label { text: qsTr("本地调试代理配置"); color: cfgScroll.ctx.cText; font.pixelSize: 15; font.bold: true; Layout.fillWidth: true }
                        DevProxyBadge {
                            ctx: cfgScroll.ctx
                            visible: cfgScroll.ctx.proxyLocked
                            text: qsTr("已锁定")
                            tone: "accent"
                        }
                        DevProxyBadge {
                            ctx: cfgScroll.ctx
                            visible: cfgScroll.ctx.currentProtocolVerified && cfgScroll.ctx.currentProxyKind.length > 0
                            text: cfgScroll.ctx.protocolKindBadge(cfgScroll.ctx.currentProxyKind)
                            tone: "accent"
                        }
                        DevProxyBadge {
                            ctx: cfgScroll.ctx
                            text: cfgScroll.ctx.proxyScanning
                                ? qsTr("检测中…")
                                : (cfgScroll.ctx.localProxyDetected
                                    ? (qsTr("已协议验证 · ") + cfgScroll.ctx.detectedLatencyMs + "ms")
                                    : qsTr("未通过协议验证"))
                            tone: cfgScroll.ctx.proxyScanning ? "accent" : (cfgScroll.ctx.localProxyDetected ? "success" : "warning")
                        }
                    }

                    // Mode & Lock bar (Requirement VIII: Auto / Manual / Proxy Lock / Re-detect)
                    Flow {
                        Layout.fillWidth: true
                        spacing: 8
                        DevProxyButton {
                            ctx: cfgScroll.ctx
                            text: qsTr("自动模式")
                            compact: true
                            activeState: cfgScroll.ctx.proxyMode === "auto"
                            variant: cfgScroll.ctx.proxyMode === "auto" ? "primary" : "ghost"
                            onClicked: cfgScroll.ctx.setProxyMode("auto")
                        }
                        DevProxyButton {
                            ctx: cfgScroll.ctx
                            text: qsTr("手动模式")
                            compact: true
                            activeState: cfgScroll.ctx.proxyMode === "manual"
                            variant: cfgScroll.ctx.proxyMode === "manual" ? "primary" : "ghost"
                            onClicked: cfgScroll.ctx.setProxyMode("manual")
                        }
                        DevProxyButton {
                            ctx: cfgScroll.ctx
                            text: cfgScroll.ctx.proxyLocked ? qsTr("🔒 解除锁定") : qsTr("🔓 锁定代理")
                            compact: true
                            activeState: cfgScroll.ctx.proxyLocked
                            variant: cfgScroll.ctx.proxyLocked ? "primary" : "ghost"
                            onClicked: cfgScroll.ctx.setProxyLocked(!cfgScroll.ctx.proxyLocked)
                        }
                        DevProxyButton {
                            ctx: cfgScroll.ctx
                            text: cfgScroll.ctx.proxyScanning ? qsTr("正在检测…") : qsTr("重新检测")
                            compact: true
                            enabled: !cfgScroll.ctx.proxyScanning
                            onClicked: cfgScroll.ctx.autoDetectAndFillProxy()
                        }
                    }

                    Label {
                        Layout.fillWidth: true
                        wrapMode: Text.WordWrap
                        font.pixelSize: 11
                        color: cfgScroll.ctx.proxyLocked ? cfgScroll.ctx.cAccent : cfgScroll.ctx.cMuted
                        text: cfgScroll.ctx.proxyLocked
                            ? qsTr("当前代理已手动锁定，自动检测仅刷新状态，不会覆盖已锁定的代理配置。")
                            : qsTr("仅按目标应用进程注入 HTTP / HTTPS / SOCKS5 代理，绝不修改操作系统全局代理，也不会绕过 MIPO 官方服务器停用策略。")
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        Label { text: qsTr("地址"); color: cfgScroll.ctx.cTextSec; font.pixelSize: 12 }
                        DevProxyInput {
                            id: hostInput; ctx: cfgScroll.ctx; Layout.preferredWidth: 148; clearable: false
                            enabled: !cfgScroll.ctx.proxyLocked
                            text: cfgScroll.ctx.proxyHost
                            onEditingFinished: cfgScroll.ctx.applyProxyHostPort(hostInput.text, portInput.text, false)
                        }
                        Label { text: ":"; color: cfgScroll.ctx.cMuted; font.bold: true }
                        DevProxyInput {
                            id: portInput; ctx: cfgScroll.ctx; Layout.preferredWidth: 84; clearable: false
                            enabled: !cfgScroll.ctx.proxyLocked
                            text: String(cfgScroll.ctx.proxyPort)
                            onEditingFinished: cfgScroll.ctx.applyProxyHostPort(hostInput.text, portInput.text, false)
                        }
                        Connections {
                            target: cfgScroll.ctx
                            function onProxyHostChanged() {
                                if (hostInput.text !== cfgScroll.ctx.proxyHost) hostInput.text = cfgScroll.ctx.proxyHost;
                            }
                            function onProxyPortChanged() {
                                var nextText = String(cfgScroll.ctx.proxyPort);
                                if (portInput.text !== nextText) portInput.text = nextText;
                            }
                            function onCustomHttpProxyChanged() {
                                if (httpProxyInput.text !== cfgScroll.ctx.customHttpProxy) httpProxyInput.text = cfgScroll.ctx.customHttpProxy;
                            }
                            function onCustomSocksProxyChanged() {
                                if (socksProxyInput.text !== cfgScroll.ctx.customSocksProxy) socksProxyInput.text = cfgScroll.ctx.customSocksProxy;
                            }
                            function onNoProxyListChanged() {
                                if (noProxyInput.text !== cfgScroll.ctx.noProxyList) noProxyInput.text = cfgScroll.ctx.noProxyList;
                            }
                        }
                        DevProxyButton { ctx: cfgScroll.ctx; text: qsTr("保存并验证"); variant: "primary"; compact: true; onClicked: cfgScroll.ctx.applyProxyHostPort(hostInput.text, portInput.text, true) }
                        Item { Layout.fillWidth: true }
                    }

                    Flow {
                        Layout.fillWidth: true
                        spacing: 6
                        Label { text: qsTr("常用代理端口："); color: cfgScroll.ctx.cTextSec; font.pixelSize: 11; height: 28; verticalAlignment: Text.AlignVCenter }
                        Repeater {
                            model: [
                                { port: 7897, label: qsTr("7897 · 本地混合代理") },
                                { port: 7890, label: qsTr("7890 · 常用代理端口") },
                                { port: 10809, label: qsTr("10809 · 本地 HTTP 代理") },
                                { port: 10808, label: "10808 · SOCKS5" },
                                { port: 8888, label: qsTr("8888 · MIPO 抓包") },
                                { port: 8080, label: "8080 · HTTP" },
                                { port: 1080, label: "1080 · SOCKS5" }
                            ]
                            delegate: DevProxyButton {
                                id: presetPortBtn
                                required property var modelData
                                ctx: cfgScroll.ctx; compact: true
                                activeState: Number(presetPortBtn.modelData.port) === Number(cfgScroll.ctx.proxyPort)
                                text: presetPortBtn.modelData.label
                                onClicked: cfgScroll.ctx.applyDetectedPort(Number(presetPortBtn.modelData.port))
                            }
                        }
                    }

                    Flow {
                        visible: cfgScroll.ctx.detectedOpenPorts.length > 0
                        Layout.fillWidth: true
                        spacing: 6
                        Label { text: qsTr("检测到可用代理（一键切换）："); color: cfgScroll.ctx.cTextSec; font.pixelSize: 11; height: 28; verticalAlignment: Text.AlignVCenter }
                        Repeater {
                            model: cfgScroll.ctx.detectedOpenPorts
                            delegate: DevProxyButton {
                                id: portPill
                                required property var modelData
                                ctx: cfgScroll.ctx; compact: true
                                activeState: Number(portPill.modelData.port) === Number(cfgScroll.ctx.proxyPort)
                                text: (portPill.modelData.isSystemProxy ? "★ " : "")
                                    + (portPill.modelData.protocolVerified ? "✓ " : "⚠ ")
                                    + (portPill.modelData.label || qsTr("本地代理"))
                                    + " [" + cfgScroll.ctx.protocolKindBadge(portPill.modelData.kind) + "] · "
                                    + (portPill.modelData.host || cfgScroll.ctx.proxyHost) + ":" + portPill.modelData.port
                                    + " (" + portPill.modelData.latencyMs + "ms)"
                                onClicked: cfgScroll.ctx.applyDetectedPort(Number(portPill.modelData.port), portPill.modelData.host, false)
                            }
                        }
                    }

                    Rectangle { Layout.fillWidth: true; height: 1; color: cfgScroll.ctx.cBorder }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 12
                        ColumnLayout {
                            Layout.fillWidth: true; spacing: 2
                            Label { text: qsTr("分别配置 HTTP 与 SOCKS5 地址"); color: cfgScroll.ctx.cText; font.pixelSize: 13; font.bold: true }
                            Label { text: "HTTP=" + cfgScroll.ctx.effectiveHttpProxy() + "  ·  SOCKS5=" + cfgScroll.ctx.effectiveSocksProxy(); color: cfgScroll.ctx.cMuted; font.pixelSize: 11; font.family: cfgScroll.ctx.monoFont; elide: Text.ElideMiddle; Layout.fillWidth: true }
                        }
                        DevProxySwitch {
                            ctx: cfgScroll.ctx
                            checked: cfgScroll.ctx.separateProxyUrls
                            onToggled: function(val) {
                                cfgScroll.ctx.separateProxyUrls = val;
                                if (!val) {
                                    cfgScroll.ctx.customHttpProxy = "http://" + cfgScroll.ctx.proxyHost + ":" + cfgScroll.ctx.proxyPort;
                                    cfgScroll.ctx.customSocksProxy = "socks5://" + cfgScroll.ctx.proxyHost + ":" + cfgScroll.ctx.proxyPort;
                                }
                                cfgScroll.ctx.saveRouterConfig();
                            }
                        }
                    }

                    GridLayout {
                        visible: cfgScroll.ctx.separateProxyUrls
                        Layout.fillWidth: true
                        columns: cfgCol.width < 680 ? 1 : 2
                        columnSpacing: 12; rowSpacing: 8
                        ColumnLayout {
                            Layout.fillWidth: true; spacing: 4
                            Label { text: qsTr("HTTP / HTTPS 地址"); color: cfgScroll.ctx.cTextSec; font.pixelSize: 11 }
                            DevProxyInput {
                                id: httpProxyInput; ctx: cfgScroll.ctx; Layout.fillWidth: true; text: cfgScroll.ctx.customHttpProxy
                                onEditingFinished: { cfgScroll.ctx.customHttpProxy = Helpers.normalizeProxyUrl(text, "http", cfgScroll.ctx.proxyHost, cfgScroll.ctx.proxyPort); cfgScroll.ctx.saveRouterConfig(); }
                            }
                        }
                        ColumnLayout {
                            Layout.fillWidth: true; spacing: 4
                            Label { text: qsTr("SOCKS5 / ALL_PROXY 地址"); color: cfgScroll.ctx.cTextSec; font.pixelSize: 11 }
                            DevProxyInput {
                                id: socksProxyInput; ctx: cfgScroll.ctx; Layout.fillWidth: true; text: cfgScroll.ctx.customSocksProxy
                                onEditingFinished: { cfgScroll.ctx.customSocksProxy = Helpers.normalizeProxyUrl(text, "socks5", cfgScroll.ctx.proxyHost, cfgScroll.ctx.proxyPort); cfgScroll.ctx.saveRouterConfig(); }
                            }
                        }
                    }

                    Rectangle { Layout.fillWidth: true; height: 1; color: cfgScroll.ctx.cBorder }

                    RowLayout {
                        Layout.fillWidth: true; spacing: 8
                        Label { text: qsTr("直连绕过 (NO_PROXY)"); color: cfgScroll.ctx.cTextSec; font.pixelSize: 12; Layout.fillWidth: true }
                        DevProxyButton {
                            ctx: cfgScroll.ctx; text: qsTr("恢复默认"); compact: true
                            onClicked: { cfgScroll.ctx.noProxyList = Helpers.defaultNoProxyList(); cfgScroll.ctx.saveRouterConfig(); cfgScroll.ctx.showToast(qsTr("已恢复默认 NO_PROXY 列表")); }
                        }
                    }
                    DevProxyInput {
                        id: noProxyInput; ctx: cfgScroll.ctx; Layout.fillWidth: true; text: cfgScroll.ctx.noProxyList
                        onEditingFinished: { var cleaned = text.trim(); cfgScroll.ctx.noProxyList = cleaned.length > 0 ? cleaned : Helpers.defaultNoProxyList(); cfgScroll.ctx.saveRouterConfig(); }
                    }
                    Label {
                        Layout.fillWidth: true
                        wrapMode: Text.WordWrap
                        font.pixelSize: 11
                        color: cfgScroll.ctx.cMuted
                        text: qsTr("已自动保护本机 MCP 回环（127.0.0.1 / localhost / ::1）与 Apifox 等直连域名，且 Codex / Claude 等 AI 客户端不强制注入会干扰子进程 MCP 的 SOCKS / Node 全局代理变量。")
                    }

                    RowLayout {
                        Layout.fillWidth: true; spacing: 12
                        Label { text: qsTr("已运行应用自动重启以注入新代理"); color: cfgScroll.ctx.cText; font.pixelSize: 13; Layout.fillWidth: true }
                        DevProxySwitch {
                            ctx: cfgScroll.ctx; checked: cfgScroll.ctx.restartRunningOnInject
                            onToggled: function(val) { cfgScroll.ctx.restartRunningOnInject = val; cfgScroll.ctx.saveRouterConfig(); }
                        }
                    }
                }
            }

            // Card 2: ProxyBridge System-Level Process Proxy Engine (macOS)
            Rectangle {
                visible: cfgScroll.ctx.proxyBridgeSupported()
                Layout.fillWidth: true
                implicitHeight: pbInner.implicitHeight + 28
                radius: 13
                color: cfgScroll.ctx.cCard
                border.color: cfgScroll.ctx.cBorder
                border.width: 1

                ColumnLayout {
                    id: pbInner
                    anchors.fill: parent
                    anchors.margins: 16
                    spacing: 10

                    RowLayout {
                        Layout.fillWidth: true
                        Label { text: qsTr("系统级进程代理（ProxyBridge）"); color: cfgScroll.ctx.cText; font.pixelSize: 15; font.bold: true; Layout.fillWidth: true }
                        DevProxyBadge { ctx: cfgScroll.ctx; text: cfgScroll.ctx.proxyBridgeInstalled() ? qsTr("已安装") : qsTr("未安装"); tone: cfgScroll.ctx.proxyBridgeInstalled() ? "success" : "warning" }
                        DevProxyBadge { ctx: cfgScroll.ctx; text: cfgScroll.ctx.proxyBridgeStateLabel(); tone: cfgScroll.ctx.proxyBridgeStateTone() }
                    }

                    Flow {
                        Layout.fillWidth: true; spacing: 8
                        DevProxyButton { ctx: cfgScroll.ctx; text: qsTr("保存规则"); variant: "primary"; compact: true; onClicked: cfgScroll.ctx.saveProxyBridgeRules(false) }
                        DevProxyButton {
                            ctx: cfgScroll.ctx; text: qsTr("启动"); variant: "success"; compact: true
                            enabled: cfgScroll.ctx.proxyBridgeInstalled()
                            visible: cfgScroll.ctx.proxyBridgeStateCode() !== 1 && cfgScroll.ctx.proxyBridgeStateCode() !== 2 && cfgScroll.ctx.proxyBridgeStateCode() !== 3 && cfgScroll.ctx.proxyBridgeStateCode() !== 5 && !Boolean(cfgScroll.ctx.proxyBridgeStatus.loginStarted)
                            onClicked: cfgScroll.ctx.startProxyBridge(false)
                        }
                        DevProxyButton {
                            ctx: cfgScroll.ctx; text: qsTr("停止"); variant: "danger"; compact: true
                            visible: cfgScroll.ctx.proxyBridgeStateCode() === 1 || cfgScroll.ctx.proxyBridgeStateCode() === 2 || cfgScroll.ctx.proxyBridgeStateCode() === 3 || Boolean(cfgScroll.ctx.proxyBridgeStatus.loginStarted)
                            onClicked: cfgScroll.ctx.stopProxyBridge()
                        }
                        DevProxyButton { ctx: cfgScroll.ctx; text: qsTr("打开原应用"); compact: true; enabled: cfgScroll.ctx.proxyBridgeInstalled(); onClicked: cfgScroll.ctx.openProxyBridgeApp() }
                        DevProxyButton { ctx: cfgScroll.ctx; text: qsTr("刷新状态"); compact: true; onClicked: cfgScroll.ctx.refreshProxyBridgeStatus() }
                        DevProxyButton {
                            ctx: cfgScroll.ctx; visible: cfgScroll.ctx.proxyBridgeLogTail(6).length > 0
                            text: cfgScroll.showPbLogs ? qsTr("收起日志") : qsTr("查看日志"); compact: true
                            onClicked: cfgScroll.showPbLogs = !cfgScroll.showPbLogs
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true; spacing: 12
                        Label { text: qsTr("登录后自动启动系统级进程代理"); color: cfgScroll.ctx.cText; font.pixelSize: 13; Layout.fillWidth: true }
                        DevProxySwitch {
                            ctx: cfgScroll.ctx; enabled: cfgScroll.ctx.proxyBridgeInstalled()
                            checked: Boolean(cfgScroll.ctx.proxyBridgeStatus.autoStart)
                            onToggled: function(val) { cfgScroll.ctx.setProxyBridgeAutoStart(val); }
                        }
                    }

                    Rectangle {
                        visible: cfgScroll.showPbLogs && cfgScroll.ctx.proxyBridgeLogTail(6).length > 0
                        Layout.fillWidth: true
                        implicitHeight: pbLog.implicitHeight + 12
                        radius: 8; color: cfgScroll.ctx.cCardAlt; border.color: cfgScroll.ctx.cBorder
                        Label { id: pbLog; anchors.fill: parent; anchors.margins: 6; font.family: cfgScroll.ctx.monoFont; font.pixelSize: 10; color: cfgScroll.ctx.cTextSec; wrapMode: Text.WrapAnywhere; text: cfgScroll.ctx.proxyBridgeLogTail(6) }
                    }
                }
            }

            // Card 3: Launcher Script & Recent Operation Logs
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: logsInner.implicitHeight + 28
                radius: 13
                color: cfgScroll.ctx.cCard
                border.color: cfgScroll.ctx.cBorder
                border.width: 1

                ColumnLayout {
                    id: logsInner
                    anchors.fill: parent
                    anchors.margins: 16
                    spacing: 8

                    RowLayout {
                        Layout.fillWidth: true
                        Label { text: qsTr("启动脚本与操作日志"); color: cfgScroll.ctx.cText; font.pixelSize: 15; font.bold: true; Layout.fillWidth: true }
                        DevProxyButton { ctx: cfgScroll.ctx; text: qsTr("导出批量启动脚本"); compact: true; onClicked: cfgScroll.ctx.exportBatchProxyScript() }
                        DevProxyButton { ctx: cfgScroll.ctx; visible: cfgScroll.ctx.routerLogs.length > 0; text: qsTr("清空"); compact: true; onClicked: cfgScroll.ctx.routerLogs = [] }
                    }

                    Label {
                        visible: cfgScroll.ctx.routerLogs.length === 0
                        Layout.fillWidth: true; color: cfgScroll.ctx.cMuted; font.pixelSize: 12
                        text: qsTr("暂无操作记录。")
                    }

                    Repeater {
                        model: cfgScroll.ctx.routerLogs.slice(0, 12)
                        delegate: RowLayout {
                            required property var modelData
                            Layout.fillWidth: true; spacing: 8
                            Label { text: modelData.time; color: cfgScroll.ctx.cMuted; font.pixelSize: 11; font.family: cfgScroll.ctx.monoFont }
                            DevProxyBadge { ctx: cfgScroll.ctx; text: modelData.level; tone: modelData.level === "WARN" ? "warning" : "success" }
                            Label { text: modelData.msg; color: cfgScroll.ctx.cTextSec; font.pixelSize: 11; elide: Text.ElideRight; Layout.fillWidth: true }
                        }
                    }
                }
            }
        }
    }
}
