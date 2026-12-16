import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Item {
    id: root
    required property var page

    ScrollView {
        id: mcpScroll
        anchors.fill: parent
        clip: true
        contentWidth: availableWidth

        ColumnLayout {
            width: mcpScroll.availableWidth
            spacing: 14

            // New User Onboarding Guided Stepper Card (collapsible)
            MipoCard {
                id: onboardingCard
                visible: root.page.onboardingGuideActive
                Layout.fillWidth: true
                implicitHeight: onboardingCol.implicitHeight + 36
                elevated: true
                accentBordered: true

                readonly property bool step1Done: root.page.onboardingAgentInstalled || root.page.connections.length > 0

                ColumnLayout {
                    id: onboardingCol
                    anchors.fill: parent
                    anchors.margins: 18
                    spacing: 14

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 10
                        Rectangle {
                            Layout.preferredWidth: 36
                            Layout.preferredHeight: 36
                            radius: 10
                            color: themeManager.colors.accentSurface
                            border.color: themeManager.colors.accentBorder
                            Icon { anchors.centerIn: parent; name: "agent"; size: 18; color: themeManager.colors.accent }
                        }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 3
                            RowLayout {
                                spacing: 8
                                Label {
                                    text: qsTr("欢迎加入 MIPO！如何将 AI Agent 连接到 MIPO")
                                    color: themeManager.colors.accentText
                                    font.pixelSize: 17
                                    font.bold: true
                                }
                                MipoBadge { text: qsTr("新用户 2 步接入"); tone: "accent"; compact: true }
                            }
                            Label {
                                text: qsTr("MIPO 通过标准 HTTP MCP 为你的 AI 助手提供长期记忆与授权操控。选择下方任一接入方式即可自动签发密钥并完成配置。")
                                color: themeManager.colors.muted
                                font.pixelSize: 12
                                lineHeight: 1.45
                                wrapMode: Text.WordWrap
                                Layout.fillWidth: true
                            }
                        }
                        MipoButton {
                            flat: true
                            implicitHeight: 30
                            text: qsTr("完成并收起指引")
                            onClicked: root.page.onboardingDismissRequested()
                        }
                    }

                    Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

                    GridLayout {
                        Layout.fillWidth: true
                        columns: root.page.width >= 900 ? 2 : 1
                        columnSpacing: 12
                        rowSpacing: 12

                        Rectangle {
                            Layout.fillWidth: true
                            Layout.fillHeight: true
                            implicitHeight: step1Col.implicitHeight + 26
                            radius: 12
                            color: onboardingCard.step1Done ? themeManager.colors.surface : themeManager.colors.accentSurface
                            border.color: onboardingCard.step1Done ? themeManager.colors.successBorder : themeManager.colors.accentBorder
                            ColumnLayout {
                                id: step1Col
                                anchors.fill: parent
                                anchors.margins: 13
                                spacing: 8
                                RowLayout {
                                    Layout.fillWidth: true
                                    MipoBadge {
                                        text: onboardingCard.step1Done ? qsTr("✓ 第一步 · 已接入") : qsTr("第一步 · 选择接入方式")
                                        tone: onboardingCard.step1Done ? "success" : "accent"
                                        compact: true
                                    }
                                    MipoBadge {
                                        visible: mcpActionsCard.detectedCount > 0
                                        text: qsTr("本机 ") + mcpActionsCard.detectedCount + qsTr(" 个工具")
                                        tone: "info"
                                        compact: true
                                    }
                                    Item { Layout.fillWidth: true }
                                }
                                Label {
                                    text: qsTr("1. 二选一完成接入（自动签发密钥）")
                                    color: themeManager.colors.text
                                    font.pixelSize: 14
                                    font.bold: true
                                }
                                Label {
                                    text: root.page.onboardingInstallSummary.length > 0
                                        ? root.page.onboardingInstallSummary
                                        : qsTr("方式一：一键复制万能文案发给任意 Agent 让它自己连接并排查；方式二：从自动检测窗口勾选本机工具一键写入。")
                                    color: root.page.onboardingInstallSummary.length > 0 ? themeManager.colors.success : themeManager.colors.muted
                                    font.pixelSize: 12
                                    lineHeight: 1.4
                                    wrapMode: Text.WordWrap
                                    Layout.fillWidth: true
                                }
                                Item { Layout.fillHeight: true }
                                MipoButton {
                                    Layout.fillWidth: true
                                    variant: onboardingCard.step1Done ? "" : "primary"
                                    implicitHeight: 32
                                    text: qsTr("方式一：复制文案让 AI 自己连接")
                                    onClicked: mcpActionsCard.copySelfImportPrompt()
                                }
                                MipoButton {
                                    Layout.fillWidth: true
                                    implicitHeight: 30
                                    text: qsTr("方式二：本机工具一键写入")
                                    onClicked: {
                                        mcpActionsCard.importModeTab = 1;
                                        mcpActionsCard.openDetectedAgentsDialog();
                                    }
                                }
                            }
                        }

                        Rectangle {
                            Layout.fillWidth: true
                            Layout.fillHeight: true
                            implicitHeight: step2Col.implicitHeight + 26
                            radius: 12
                            color: themeManager.colors.surfaceRaised
                            border.color: themeManager.colors.border
                            ColumnLayout {
                                id: step2Col
                                anchors.fill: parent
                                anchors.margins: 13
                                spacing: 8
                                RowLayout {
                                    Layout.fillWidth: true
                                    MipoBadge { text: qsTr("第二步 · 验证连接"); tone: "info"; compact: true }
                                    Item { Layout.fillWidth: true }
                                }
                                Label { text: qsTr("2. 验证 MCP 连接生效"); color: themeManager.colors.text; font.pixelSize: 14; font.bold: true }
                                Label {
                                    text: qsTr("重启或重载你的 AI 工具后，发送「帮我查一下 MIPO 记忆，并记住我偏好中文回复」，设备与连接记录将实时出现在「已连接 Agent」与「连接日志」中；也可点击顶部刷新按钮同步。")
                                    color: themeManager.colors.muted
                                    font.pixelSize: 12
                                    lineHeight: 1.4
                                    wrapMode: Text.WordWrap
                                    Layout.fillWidth: true
                                }
                                Item { Layout.fillHeight: true }
                            }
                        }
                    }
                }
            }

            McpConnectionActions {
                id: mcpActionsCard
                Layout.fillWidth: true
                signedIn: root.page.signedIn
                server: root.page.server
                deviceId: root.page.deviceId
                deviceName: root.page.deviceName
                appsDeviceId: root.page.appsMcpDeviceId
                appsDeviceName: root.page.appsMcpDeviceName
                newToken: root.page.newToken
                isActiveView: root.page.route === "agents.mcp" && root.page.activePage === "agents.mcp"
                hostResults: root.page.hostResults
                lastHostMethod: root.page.lastHostMethod
                onboardingMode: root.page.onboardingGuideActive
                onToolRequested: function(tool, payload) { root.page.toolRequested(tool, payload); }
                onHostRequested: function(method, payload) { root.page.hostRequested(method, payload); }
                onBindEmailRequested: function(reason) { root.page.bindEmailRequested(reason); }
                onOperationCompleted: function(message) { root.page.operationCompleted(message); }
            }
        }
    }
}
