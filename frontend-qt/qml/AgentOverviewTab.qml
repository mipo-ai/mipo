import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Item {
    id: root
    required property var page

    readonly property var telemetry: root.page.tokenTelemetry || ({})
    readonly property var telemetrySummary: (root.telemetry && root.telemetry.summary) || ({})
    readonly property var telemetryTools: root.page.toList(root.telemetry && root.telemetry.tools)
    readonly property var telemetryRecs: root.page.toList(root.telemetry && root.telemetry.recommendations)
    readonly property var codexLimits: (root.telemetry && root.telemetry.codexRateLimits) || ({})
    readonly property int fixableQuotaCount: Number((root.telemetry && root.telemetry.totalFixableCount) || 0)
    readonly property int activeWindowDays: Number((root.telemetry && root.telemetry.activeWindowDays) || 7)

    ScrollView {
        id: overviewScroll
        anchors.fill: parent
        clip: true
        contentWidth: availableWidth
        ScrollBar.horizontal.policy: ScrollBar.AlwaysOff

        ColumnLayout {
            width: overviewScroll.availableWidth
            spacing: 16

        RowLayout {
            Layout.fillWidth: true
            spacing: 12
            Repeater {
                model: [
                    {label: qsTr("已配置 Agent"), value: root.page.agents.length, icon: "agent", color: themeManager.colors.accent},
                    {label: qsTr("关联设备"), value: root.page.devices.length, icon: "database", color: themeManager.colors.info},
                    {label: qsTr("在线设备"), value: root.page.onlineDevices(), icon: "sync", color: themeManager.colors.success},
                    {label: qsTr("MCP 连接"), value: root.page.connections.length, icon: "layers", color: themeManager.colors.purple}
                ]
                delegate: MipoCard {
                    required property var modelData
                    Layout.fillWidth: true
                    Layout.preferredHeight: 112
                    elevated: true
                    radius: 16
                    ColumnLayout {
                        anchors.fill: parent
                        anchors.margins: 16
                        spacing: 10
                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 10
                            Rectangle {
                                Layout.preferredWidth: 32; Layout.preferredHeight: 32; radius: 9
                                color: Qt.alpha(modelData.color, themeManager.dark ? 0.16 : 0.12)
                                Icon { anchors.centerIn: parent; name: modelData.icon; size: 16; color: modelData.color }
                            }
                            Label { text: modelData.label; color: themeManager.colors.muted; font.pixelSize: 13; Layout.fillWidth: true }
                        }
                        Label { text: modelData.value; color: modelData.color; font.pixelSize: 28; font.bold: true }
                    }
                }
            }
        }

        // Multi-Agent Token Consumption & Quota Optimization Monitor
        MipoCard {
            id: tokenTelemetryCard
            Layout.fillWidth: true
            implicitHeight: tokenTelemetryCol.implicitHeight + 36
            elevated: true
            accentBordered: root.fixableQuotaCount > 0 || Number(root.telemetrySummary.megaSessions || 0) > 0

            ColumnLayout {
                id: tokenTelemetryCol
                anchors.fill: parent
                anchors.margins: 18
                spacing: 14

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 10

                    Rectangle {
                        Layout.preferredWidth: 34
                        Layout.preferredHeight: 34
                        radius: 10
                        color: Qt.alpha(themeManager.colors.accent, themeManager.dark ? 0.18 : 0.12)
                        Icon { anchors.centerIn: parent; name: "bolt"; size: 17; color: themeManager.colors.accent }
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 2
                        RowLayout {
                            spacing: 8
                            Label {
                                text: qsTr("多 Agent Token 消耗监控与省额度优化")
                                color: themeManager.colors.text
                                font.pixelSize: 16
                                font.bold: true
                            }
                            MipoBadge {
                                text: root.activeWindowDays === 7 ? qsTr("近 7 天") : qsTr("近 30 天")
                                tone: "info"
                                compact: true
                            }
                            MipoBadge {
                                visible: root.fixableQuotaCount > 0
                                text: String(root.fixableQuotaCount) + qsTr(" 项高耗配置可优化")
                                tone: "warning"
                                dot: true
                                compact: true
                            }
                            MipoBadge {
                                visible: root.telemetry && root.telemetry.ok === true && root.fixableQuotaCount === 0
                                text: qsTr("动态推理已最佳")
                                tone: "success"
                                dot: true
                                compact: true
                            }
                        }
                        Label {
                            text: qsTr("实时监测 Codex、Claude Code、OpenCode、Antigravity、Cursor 等本机工具的 Token 消耗、缓存命中、思考占比与每轮固定开销")
                            color: themeManager.colors.muted
                            font.pixelSize: 12
                            elide: Text.ElideRight
                            Layout.fillWidth: true
                        }
                    }

                    MipoButton {
                        implicitHeight: 30
                        iconName: "sync"
                        enabled: !root.page.tokenTelemetryRefreshing
                        text: root.page.tokenTelemetryRefreshing ? qsTr("刷新中…") : qsTr("刷新监控")
                        onClicked: root.page.refreshTokenTelemetry()
                    }

                    MipoButton {
                        implicitHeight: 30
                        variant: root.fixableQuotaCount > 0 ? "primary" : ""
                        highlighted: root.fixableQuotaCount > 0
                        iconName: "bolt"
                        enabled: !root.page.tokenQuotaOptimizing
                        text: root.page.tokenQuotaOptimizing ? qsTr("优化中…") : qsTr("一键省额度优化")
                        onClicked: root.page.optimizeAgentsQuota()
                    }
                }

                // Telemetry KPI Strip
                GridLayout {
                    Layout.fillWidth: true
                    columns: root.width >= 820 ? 4 : 2
                    columnSpacing: 10
                    rowSpacing: 10

                    Rectangle {
                        Layout.fillWidth: true
                        implicitHeight: 68
                        radius: 12
                        color: themeManager.colors.surface
                        border.color: themeManager.colors.borderSubtle
                        ColumnLayout {
                            anchors.fill: parent
                            anchors.margins: 11
                            spacing: 3
                            Label { text: qsTr("总消耗 Token"); color: themeManager.colors.muted; font.pixelSize: 11 }
                            Label {
                                text: root.page.formatCompactTokens(root.telemetrySummary.totalTokens)
                                color: themeManager.colors.text
                                font.pixelSize: 20
                                font.bold: true
                            }
                            Label {
                                text: String(Number(root.telemetrySummary.sessions || 0)) + qsTr(" 个会话")
                                color: themeManager.colors.faint
                                font.pixelSize: 11
                            }
                        }
                    }

                    Rectangle {
                        Layout.fillWidth: true
                        implicitHeight: 68
                        radius: 12
                        color: themeManager.colors.surface
                        border.color: themeManager.colors.borderSubtle
                        ColumnLayout {
                            anchors.fill: parent
                            anchors.margins: 11
                            spacing: 3
                            Label { text: qsTr("缓存命中率"); color: themeManager.colors.muted; font.pixelSize: 11 }
                            Label {
                                text: Number(root.telemetrySummary.cacheHitPct || 0).toFixed(1) + "%"
                                color: themeManager.colors.success
                                font.pixelSize: 20
                                font.bold: true
                            }
                            Label {
                                text: qsTr("缓存 ") + root.page.formatCompactTokens(root.telemetrySummary.cachedInputTokens)
                                color: themeManager.colors.faint
                                font.pixelSize: 11
                            }
                        }
                    }

                    Rectangle {
                        Layout.fillWidth: true
                        implicitHeight: 68
                        radius: 12
                        color: themeManager.colors.surface
                        border.color: themeManager.colors.borderSubtle
                        ColumnLayout {
                            anchors.fill: parent
                            anchors.margins: 11
                            spacing: 3
                            Label { text: qsTr("深度思考输出占比"); color: themeManager.colors.muted; font.pixelSize: 11 }
                            Label {
                                text: Number(root.telemetrySummary.reasoningRatioPct || 0).toFixed(1) + "%"
                                color: Number(root.telemetrySummary.reasoningRatioPct || 0) >= 35 ? themeManager.colors.warning : themeManager.colors.info
                                font.pixelSize: 20
                                font.bold: true
                            }
                            Label {
                                text: qsTr("输出 ") + root.page.formatCompactTokens(root.telemetrySummary.outputTokens)
                                color: themeManager.colors.faint
                                font.pixelSize: 11
                            }
                        }
                    }

                    Rectangle {
                        Layout.fillWidth: true
                        implicitHeight: 68
                        radius: 12
                        color: themeManager.colors.surface
                        border.color: themeManager.colors.borderSubtle
                        ColumnLayout {
                            anchors.fill: parent
                            anchors.margins: 11
                            spacing: 3
                            Label { text: qsTr("Codex 实时配额窗口"); color: themeManager.colors.muted; font.pixelSize: 11 }
                            Label {
                                text: (root.codexLimits && root.codexLimits.primaryUsedPct !== undefined && root.codexLimits.primaryUsedPct !== null)
                                    ? ("5h " + Number(root.codexLimits.primaryUsedPct).toFixed(0) + "% · 7d " + Number(root.codexLimits.secondaryUsedPct || 0).toFixed(0) + "%")
                                    : qsTr("暂无窗口记录")
                                color: (root.codexLimits && Number(root.codexLimits.primaryUsedPct || 0) >= 75) ? themeManager.colors.warning : themeManager.colors.accent
                                font.pixelSize: 17
                                font.bold: true
                            }
                            Label {
                                text: Number(root.telemetrySummary.megaSessions || 0) > 0
                                    ? (String(root.telemetrySummary.megaSessions) + qsTr(" 个超长会话 (>10M)"))
                                    : qsTr("无超长会话膨胀")
                                color: Number(root.telemetrySummary.megaSessions || 0) > 0 ? themeManager.colors.warning : themeManager.colors.faint
                                font.pixelSize: 11
                            }
                        }
                    }
                }

                // Per-Agent Breakdown Rows
                ColumnLayout {
                    visible: root.telemetryTools.length > 0
                    Layout.fillWidth: true
                    spacing: 6

                    Repeater {
                        model: root.telemetryTools
                        delegate: Rectangle {
                            id: toolRowCard
                            required property var modelData
                            readonly property var u: (modelData && modelData.usage) || null
                            readonly property int fixCnt: Number((modelData && modelData.quotaFixableCount) || 0)
                            Layout.fillWidth: true
                            implicitHeight: Math.max(44, toolRowLayout.implicitHeight + 16)
                            radius: 10
                            color: themeManager.colors.surface
                            border.color: toolRowCard.fixCnt > 0 ? themeManager.colors.warning : themeManager.colors.borderSubtle

                            RowLayout {
                                id: toolRowLayout
                                anchors.fill: parent
                                anchors.leftMargin: 12
                                anchors.rightMargin: 12
                                spacing: 10

                                Icon {
                                    name: "agent"
                                    size: 14
                                    color: toolRowCard.fixCnt > 0 ? themeManager.colors.warning : themeManager.colors.accent
                                }

                                Label {
                                    text: String(toolRowCard.modelData.name || toolRowCard.modelData.id || "")
                                    color: themeManager.colors.text
                                    font.pixelSize: 13
                                    font.bold: true
                                    Layout.preferredWidth: 128
                                    elide: Text.ElideRight
                                }

                                Label {
                                    Layout.fillWidth: true
                                    color: themeManager.colors.textSecondary
                                    font.pixelSize: 12
                                    elide: Text.ElideRight
                                    text: {
                                        var parts = [];
                                        if (toolRowCard.u && Number(toolRowCard.u.totalTokens || 0) > 0) {
                                            parts.push(root.page.formatCompactTokens(toolRowCard.u.totalTokens) + " tokens");
                                            parts.push(qsTr("缓存 ") + Number(toolRowCard.u.cacheHitPct || 0).toFixed(0) + "%");
                                            if (Number(toolRowCard.u.reasoningRatioPct || 0) > 0) {
                                                parts.push(qsTr("思考 ") + Number(toolRowCard.u.reasoningRatioPct).toFixed(0) + "%");
                                            }
                                        }
                                        var mcpCnt = Number(toolRowCard.modelData.activeMcpServers || 0);
                                        var fixedTok = Number(toolRowCard.modelData.fixedTokensPerTurn || 0);
                                        parts.push(String(mcpCnt) + " MCP");
                                        if (fixedTok > 0) {
                                            parts.push(qsTr("每轮固定 ~") + root.page.formatCompactTokens(fixedTok));
                                        }
                                        return parts.join(" · ");
                                    }
                                }

                                MipoBadge {
                                    text: toolRowCard.fixCnt > 0
                                        ? (String(toolRowCard.fixCnt) + qsTr(" 项待优化"))
                                        : (String(toolRowCard.modelData.quotaStatus || "") === "advisory" ? qsTr("可精简") : qsTr("健康"))
                                    tone: toolRowCard.fixCnt > 0
                                        ? "warning"
                                        : (String(toolRowCard.modelData.quotaStatus || "") === "advisory" ? "info" : "success")
                                    compact: true
                                }
                            }
                        }
                    }
                }

                // Actionable Optimization Recommendations
                ColumnLayout {
                    visible: root.telemetryRecs.length > 0
                    Layout.fillWidth: true
                    spacing: 6

                    Repeater {
                        model: root.telemetryRecs.slice(0, 4)
                        delegate: Rectangle {
                            required property var modelData
                            Layout.fillWidth: true
                            implicitHeight: recRow.implicitHeight + 14
                            radius: 9
                            color: Qt.alpha(
                                String(modelData.severity || "") === "high" ? themeManager.colors.warning : themeManager.colors.info,
                                themeManager.dark ? 0.12 : 0.08
                            )
                            border.color: Qt.alpha(
                                String(modelData.severity || "") === "high" ? themeManager.colors.warning : themeManager.colors.info,
                                0.35
                            )

                            RowLayout {
                                id: recRow
                                anchors.fill: parent
                                anchors.leftMargin: 11
                                anchors.rightMargin: 11
                                anchors.topMargin: 7
                                anchors.bottomMargin: 7
                                spacing: 8

                                Icon {
                                    name: String(modelData.severity || "") === "high" ? "warning" : "bulb"
                                    size: 14
                                    color: String(modelData.severity || "") === "high" ? themeManager.colors.warning : themeManager.colors.info
                                }

                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2
                                    Label {
                                        Layout.fillWidth: true
                                        wrapMode: Text.WordWrap
                                        font.pixelSize: 12
                                        font.bold: true
                                        color: themeManager.colors.text
                                        text: String(modelData.title || "")
                                    }
                                    Label {
                                        Layout.fillWidth: true
                                        wrapMode: Text.WordWrap
                                        font.pixelSize: 11
                                        color: themeManager.colors.textSecondary
                                        text: String(modelData.detail || "")
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // Compact Global Execution Rules Summary Strip
        MipoCard {
            Layout.fillWidth: true
            implicitHeight: rulesSummaryRow.implicitHeight + 24

            RowLayout {
                id: rulesSummaryRow
                anchors.fill: parent
                anchors.margins: 12
                spacing: 12

                Icon { name: "settings"; size: 16; color: themeManager.colors.accent }
                Label {
                    text: qsTr("当前全局运行规则")
                    color: themeManager.colors.text
                    font.pixelSize: 13
                    font.bold: true
                }
                MipoBadge {
                    text: qsTr("本机操控：") + (root.page.mcpPaused ? (root.page.mcpStopped ? qsTr("已停止") : qsTr("已暂停")) : qsTr("运行中"))
                    tone: root.page.mcpPaused ? "warning" : "success"
                    dot: true
                    compact: true
                }
                MipoBadge {
                    text: qsTr("任务建单：") + (root.page.mcpTaskMode === "direct" ? qsTr("免建单直接协作") : qsTr("强制独立建单"))
                    tone: root.page.mcpTaskMode === "direct" ? "success" : "accent"
                    compact: true
                }
                MipoBadge {
                    text: qsTr("动作确认：") + (root.page.mcpPermissionMode === "allow_all_actions" ? qsTr("免确认自动执行") : qsTr("每次动作前询问"))
                    tone: root.page.mcpPermissionMode === "allow_all_actions" ? "warning" : "info"
                    compact: true
                }
                MipoBadge {
                    text: qsTr("工具暴露：") + (root.page.mcpToolExposureMode === "memory_only"
                        ? qsTr("严格纯记忆")
                        : (root.page.mcpToolExposureMode === "always" ? qsTr("全量常驻") : qsTr("按需加载（默认仅记忆）")))
                    tone: root.page.mcpToolExposureMode === "always" ? "warning" : "success"
                    compact: true
                }
                Item { Layout.fillWidth: true }
                MipoButton {
                    implicitHeight: 28
                    text: qsTr("修改运行规则 →")
                    onClicked: root.page.routeRequested("agents.rules")
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.preferredHeight: 320
            spacing: 16

            MipoCard {
                Layout.fillWidth: true
                Layout.fillHeight: true
                ColumnLayout {
                    anchors.fill: parent
                    anchors.margins: 20
                    spacing: 14
                    RowLayout {
                        Layout.fillWidth: true
                        Icon { name: "layers"; size: 18; color: themeManager.colors.accent }
                        Label { text: qsTr("连接能力分布"); color: themeManager.colors.text; font.pixelSize: 17; font.bold: true; Layout.fillWidth: true }
                    }
                    Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }
                    RowLayout {
                        Layout.fillWidth: true
                        Label { text: "Memory MCP"; color: themeManager.colors.textSecondary; font.pixelSize: 14; Layout.fillWidth: true }
                        MipoBadge { text: root.page.memoryConnections().length + qsTr(" 个连接"); tone: "info" }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        Label { text: "Control MCP"; color: themeManager.colors.textSecondary; font.pixelSize: 14; Layout.fillWidth: true }
                        MipoBadge { text: root.page.controlConnections().length + qsTr(" 个连接"); tone: "purple" }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        Label { text: "Apps MCP"; color: themeManager.colors.textSecondary; font.pixelSize: 14; Layout.fillWidth: true }
                        MipoBadge { text: root.page.appsConnections().length + qsTr(" 个连接"); tone: "success" }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        Label { text: qsTr("已授权应用能力"); color: themeManager.colors.textSecondary; font.pixelSize: 14; Layout.fillWidth: true }
                        MipoBadge { text: root.page.authorizedCapabilityAppsCount() + " / " + root.page.installedCapabilities().length + qsTr(" 已安装应用 · ") + root.page.totalCapabilityActions() + qsTr(" 项动作"); tone: "accent" }
                    }
                    Label {
                        text: qsTr("仅展示 AI 记忆与已安装的 MIPO 子应用，可在「Agent 权限」按工具配置记忆读写与可操控子应用。")
                        color: themeManager.colors.muted
                        font.pixelSize: 12
                        lineHeight: 1.45
                        wrapMode: Text.WordWrap
                        Layout.fillWidth: true
                    }
                    MipoButton {
                        implicitHeight: 32
                        text: qsTr("查看全部应用权限清单")
                        onClicked: root.page.routeRequested("agents.permissions")
                    }
                    Item { Layout.fillHeight: true }
                }
            }

            MipoCard {
                Layout.fillWidth: true
                Layout.fillHeight: true
                elevated: true
                accentBordered: true
                ColumnLayout {
                    anchors.fill: parent
                    anchors.margins: 20
                    spacing: 12
                    RowLayout {
                        Layout.fillWidth: true
                        Icon { name: "database"; size: 18; color: themeManager.colors.accent }
                        Label { text: qsTr("设备状态"); color: themeManager.colors.accentText; font.pixelSize: 17; font.bold: true; Layout.fillWidth: true }
                        MipoBadge { text: root.page.devices.length + qsTr(" 台"); tone: "accent"; compact: true }
                    }
                    Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }
                    ListView {
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        clip: true
                        model: root.page.filteredDevices()
                        spacing: 8
                        delegate: Rectangle {
                            required property var modelData
                            width: ListView.view.width
                            height: 46
                            radius: 10
                            color: themeManager.colors.surface
                            border.color: themeManager.colors.border
                            RowLayout {
                                anchors.fill: parent
                                anchors.leftMargin: 12
                                anchors.rightMargin: 12
                                spacing: 10
                                Icon { name: "database"; size: 15; color: modelData.online ? themeManager.colors.success : themeManager.colors.faint }
                                Label { text: modelData.name || modelData.id; color: themeManager.colors.text; font.pixelSize: 13; Layout.fillWidth: true; elide: Text.ElideRight }
                                MipoBadge { text: modelData.online ? qsTr("在线") : qsTr("离线"); tone: modelData.online ? "success" : "neutral"; dot: true; compact: true }
                            }
                        }
                        Label {
                            anchors.centerIn: parent
                            visible: root.page.filteredDevices().length === 0
                            text: root.page.searchQuery.trim().length > 0 ? qsTr("没有匹配的设备") : qsTr("暂无设备状态")
                            color: themeManager.colors.faint
                            font.pixelSize: 13
                        }
                    }
                }
            }
        }
        }
    }
}
