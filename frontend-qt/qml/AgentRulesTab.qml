import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Item {
    id: root
    required property var page

    ScrollView {
        id: rulesScroll
        anchors.fill: parent
        clip: true
        contentWidth: availableWidth

        ColumnLayout {
            width: rulesScroll.availableWidth
            spacing: 16

            // Top Global Scope Notice Banner
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: scopeBannerRow.implicitHeight + 22
                radius: 12
                color: themeManager.colors.accentSurface
                border.color: themeManager.colors.accentBorder

                RowLayout {
                    id: scopeBannerRow
                    anchors.fill: parent
                    anchors.margins: 12
                    spacing: 10

                    Icon { name: "globe"; size: 17; color: themeManager.colors.accent }
                    MipoBadge { text: qsTr("全局生效"); tone: "accent"; compact: true }
                    Label {
                        Layout.fillWidth: true
                        wrapMode: Text.WordWrap
                        color: themeManager.colors.text
                        font.pixelSize: 12
                        text: qsTr("以下 5 条规则作用于本机所有已接入的 AI 工具；若需单独限制某个工具的记忆读写或子应用权限，请前往「Agent 权限」。")
                    }
                    MipoButton {
                        implicitHeight: 30
                        iconName: "shield"
                        text: qsTr("前往 Agent 权限")
                        onClicked: root.page.routeRequested("agents.permissions")
                    }
                }
            }

            // Rule 1: Master Kill / Pause Switch for Local AI Control
            MipoCard {
                id: masterControlCard
                objectName: "agentMasterControlCard"
                Layout.fillWidth: true
                implicitHeight: masterControlCol.implicitHeight + 36
                elevated: true
                accentBordered: true

                ColumnLayout {
                    id: masterControlCol
                    anchors.fill: parent
                    anchors.margins: 18
                    spacing: 12

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 12

                        Rectangle {
                            Layout.preferredWidth: 38; Layout.preferredHeight: 38; radius: 10
                            color: root.page.mcpPaused ? Qt.alpha(themeManager.colors.warning, 0.16) : themeManager.colors.accentSurface
                            border.color: root.page.mcpPaused ? themeManager.colors.warning : themeManager.colors.accentBorder
                            Icon {
                                anchors.centerIn: parent
                                name: "shield"
                                size: 18
                                color: root.page.mcpPaused ? themeManager.colors.warning : themeManager.colors.accent
                            }
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 3
                            RowLayout {
                                spacing: 8
                                Label { text: qsTr("规则一：本机 AI 操控总开关"); color: themeManager.colors.accentText; font.pixelSize: 17; font.bold: true }
                                MipoBadge {
                                    text: root.page.mcpPaused ? (root.page.mcpStopped ? qsTr("已停止 AI") : qsTr("已暂停 AI")) : qsTr("运行中")
                                    tone: root.page.mcpPaused ? "warning" : "success"
                                    dot: true
                                    compact: true
                                }
                            }
                            Label {
                                Layout.fillWidth: true
                                wrapMode: Text.WordWrap
                                color: themeManager.colors.muted
                                font.pixelSize: 12
                                text: qsTr("紧急制动开关：暂停或停止后，所有 AI 对本机内置浏览器与子应用的自动化操控将立即挂起。")
                            }
                            Label {
                                Layout.fillWidth: true
                                elide: Text.ElideRight
                                color: themeManager.colors.faint
                                font.pixelSize: 11
                                text: qsTr("Control MCP 连接：") + root.page.controlConnections().length + qsTr(" 个 · Apps MCP 连接：") + root.page.appsConnections().length + qsTr(" 个 · 当前设备：") + (root.page.deviceName || qsTr("未就绪"))
                            }
                        }

                        MipoButton {
                            variant: root.page.mcpPaused ? "primary" : ""
                            text: root.page.mcpPaused ? qsTr("继续 AI 控制") : qsTr("暂停 AI")
                            onClicked: {
                                var nextAction = root.page.mcpPaused ? "resume" : "pause";
                                root.page.controlActivity(nextAction);
                                root.page.operationCompleted(nextAction === "resume" ? qsTr("已恢复本机 AI 操控") : qsTr("已暂停所有 AI 操控"));
                            }
                        }
                        MipoButton {
                            variant: "danger"
                            enabled: !root.page.signedIn || !root.page.mcpStopped
                            text: qsTr("停止 AI")
                            onClicked: {
                                root.page.controlActivity("stop");
                                root.page.operationCompleted(qsTr("已紧急停止本机 AI 操控"));
                            }
                        }
                    }
                }
            }

            // Rule 2: Multi-Agent Task Creation & Collaboration Mode
            MipoCard {
                id: agentTaskModeCard
                objectName: "agentTaskModeCard"
                Layout.fillWidth: true
                implicitHeight: taskModeCol.implicitHeight + 36
                elevated: true
                accentBordered: true

                ColumnLayout {
                    id: taskModeCol
                    anchors.fill: parent
                    anchors.margins: 18
                    spacing: 12

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 10
                        Rectangle {
                            Layout.preferredWidth: 36; Layout.preferredHeight: 36; radius: 10
                            color: root.page.mcpTaskMode === "direct" ? Qt.alpha(themeManager.colors.success, 0.16) : themeManager.colors.accentSurface
                            border.color: root.page.mcpTaskMode === "direct" ? themeManager.colors.success : themeManager.colors.accentBorder
                            Icon {
                                anchors.centerIn: parent
                                name: "bolt"
                                size: 18
                                color: root.page.mcpTaskMode === "direct" ? themeManager.colors.success : themeManager.colors.accent
                            }
                        }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2
                            RowLayout {
                                spacing: 8
                                Label { text: qsTr("规则二：自动化任务建单与协作规则"); color: themeManager.colors.accentText; font.pixelSize: 17; font.bold: true }
                                MipoBadge {
                                    text: root.page.mcpTaskMode === "direct" ? qsTr("免建单直接协作") : qsTr("强制独立建单")
                                    tone: root.page.mcpTaskMode === "direct" ? "success" : "accent"
                                    dot: true
                                    compact: true
                                }
                            }
                            Label {
                                text: qsTr("多个 AI 工具调用 MIPO 时，是否必须先各自创建任务单（task_begin）留痕？")
                                color: themeManager.colors.muted
                                font.pixelSize: 12
                                wrapMode: Text.WordWrap
                                Layout.fillWidth: true
                            }
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 12

                        Rectangle {
                            id: taskIsolatedCard
                            readonly property bool selected: root.page.mcpTaskMode !== "direct"
                            Layout.fillWidth: true
                            implicitHeight: taskIsolatedCol.implicitHeight + 24
                            radius: 12
                            color: selected ? themeManager.colors.accentSurface : themeManager.colors.surfaceRaised
                            border.width: selected ? 1.5 : 1
                            border.color: selected ? themeManager.colors.accent : themeManager.colors.border

                            ColumnLayout {
                                id: taskIsolatedCol
                                anchors.fill: parent
                                anchors.margins: 12
                                spacing: 4
                                RowLayout {
                                    Layout.fillWidth: true
                                    Label {
                                        text: qsTr("强制独立建单（推荐）")
                                        color: taskIsolatedCard.selected ? themeManager.colors.accentText : themeManager.colors.text
                                        font.pixelSize: 14
                                        font.bold: true
                                        Layout.fillWidth: true
                                    }
                                    MipoBadge { visible: taskIsolatedCard.selected; text: qsTr("当前规则"); tone: "accent"; compact: true }
                                }
                                Label {
                                    text: qsTr("每个 AI 工具必须先创建自己的任务单（task_begin）才能写入记忆或操控应用，且只能更新自己创建的任务，杜绝工具不建单静默执行。")
                                    color: themeManager.colors.muted
                                    font.pixelSize: 12
                                    wrapMode: Text.WordWrap
                                    Layout.fillWidth: true
                                }
                            }

                            MouseArea {
                                anchors.fill: parent
                                cursorShape: Qt.PointingHandCursor
                                onClicked: {
                                    root.page.controlActivity("set_task_mode", {taskMode: "isolated", mode: "isolated"});
                                    root.page.operationCompleted(qsTr("已切换为：强制独立建单（推荐）"));
                                }
                            }
                        }

                        Rectangle {
                            id: taskDirectCard
                            readonly property bool selected: root.page.mcpTaskMode === "direct"
                            Layout.fillWidth: true
                            implicitHeight: taskDirectCol.implicitHeight + 24
                            radius: 12
                            color: selected ? Qt.alpha(themeManager.colors.success, 0.14) : themeManager.colors.surfaceRaised
                            border.width: selected ? 1.5 : 1
                            border.color: selected ? themeManager.colors.success : themeManager.colors.border

                            ColumnLayout {
                                id: taskDirectCol
                                anchors.fill: parent
                                anchors.margins: 12
                                spacing: 4
                                RowLayout {
                                    Layout.fillWidth: true
                                    Label {
                                        text: qsTr("免建单直接协作")
                                        color: taskDirectCard.selected ? themeManager.colors.success : themeManager.colors.text
                                        font.pixelSize: 14
                                        font.bold: true
                                        Layout.fillWidth: true
                                    }
                                    MipoBadge { visible: taskDirectCard.selected; text: qsTr("当前规则"); tone: "success"; compact: true }
                                }
                                Label {
                                    text: qsTr("关闭前置建单与跨工具隔离限制：已授权的 AI 工具可直接调用 MIPO 能力，也可跨不同 AI 工具共同查看、更新和完成同一任务。")
                                    color: themeManager.colors.muted
                                    font.pixelSize: 12
                                    wrapMode: Text.WordWrap
                                    Layout.fillWidth: true
                                }
                            }

                            MouseArea {
                                anchors.fill: parent
                                cursorShape: Qt.PointingHandCursor
                                onClicked: {
                                    root.page.controlActivity("set_task_mode", {taskMode: "direct", mode: "direct"});
                                    root.page.operationCompleted(qsTr("已切换为：免建单直接协作"));
                                }
                            }
                        }
                    }
                }
            }

            // Rule 3: Browser & App UI Action Confirmation Mode
            MipoCard {
                id: actionConfirmRuleCard
                objectName: "agentActionConfirmRuleCard"
                Layout.fillWidth: true
                implicitHeight: browserPermCol.implicitHeight + 36
                elevated: true
                accentBordered: true

                ColumnLayout {
                    id: browserPermCol
                    anchors.fill: parent
                    anchors.margins: 18
                    spacing: 12

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 10
                        Rectangle {
                            Layout.preferredWidth: 36; Layout.preferredHeight: 36; radius: 10
                            color: root.page.mcpPermissionMode === "allow_all_actions" ? Qt.alpha(themeManager.colors.warning, 0.16) : themeManager.colors.accentSurface
                            border.color: root.page.mcpPermissionMode === "allow_all_actions" ? themeManager.colors.warning : themeManager.colors.accentBorder
                            Icon {
                                anchors.centerIn: parent
                                name: "settings"
                                size: 18
                                color: root.page.mcpPermissionMode === "allow_all_actions" ? themeManager.colors.warning : themeManager.colors.accent
                            }
                        }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2
                            RowLayout {
                                spacing: 8
                                Label { text: qsTr("规则三：浏览器与子应用动作确认规则"); color: themeManager.colors.accentText; font.pixelSize: 17; font.bold: true }
                                MipoBadge {
                                    text: root.page.mcpPermissionMode === "allow_all_actions" ? qsTr("免确认自动执行") : qsTr("每次动作前询问")
                                    tone: root.page.mcpPermissionMode === "allow_all_actions" ? "warning" : "accent"
                                    dot: true
                                    compact: true
                                }
                            }
                            Label {
                                text: qsTr("AI 在本机浏览器或子应用里执行点击、输入、下载等修改性动作前，是否需要弹窗经过你同意？")
                                color: themeManager.colors.muted
                                font.pixelSize: 12
                                wrapMode: Text.WordWrap
                                Layout.fillWidth: true
                            }
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 12

                        Rectangle {
                            id: opt1Card
                            readonly property bool selected: root.page.mcpPermissionMode !== "allow_all_actions"
                            Layout.fillWidth: true
                            implicitHeight: opt1Col.implicitHeight + 24
                            radius: 12
                            color: selected ? themeManager.colors.accentSurface : themeManager.colors.surfaceRaised
                            border.width: selected ? 1.5 : 1
                            border.color: selected ? themeManager.colors.accent : themeManager.colors.border

                            ColumnLayout {
                                id: opt1Col
                                anchors.fill: parent
                                anchors.margins: 12
                                spacing: 4
                                RowLayout {
                                    Layout.fillWidth: true
                                    Label {
                                        text: qsTr("执行动作前弹窗询问（安全默认）")
                                        color: opt1Card.selected ? themeManager.colors.accentText : themeManager.colors.text
                                        font.pixelSize: 14
                                        font.bold: true
                                        Layout.fillWidth: true
                                    }
                                    MipoBadge { visible: opt1Card.selected; text: qsTr("当前规则"); tone: "accent"; compact: true }
                                }
                                Label {
                                    text: qsTr("只读读取页面无需确认；点击、输入、跳转、下载等动作前会先弹窗询问你（30 秒未确认自动取消）。")
                                    color: themeManager.colors.muted
                                    font.pixelSize: 12
                                    wrapMode: Text.WordWrap
                                    Layout.fillWidth: true
                                }
                            }

                            MouseArea {
                                anchors.fill: parent
                                cursorShape: Qt.PointingHandCursor
                                onClicked: {
                                    root.page.confirmAllowAllOpen = false;
                                    root.page.controlActivity("set_permission_mode", {permissionMode: "approve_actions", mode: "approve_actions"});
                                    root.page.operationCompleted(qsTr("已切换为：执行动作前弹窗询问（安全默认）"));
                                }
                            }
                        }

                        Rectangle {
                            id: opt2Card
                            readonly property bool selected: root.page.mcpPermissionMode === "allow_all_actions"
                            Layout.fillWidth: true
                            implicitHeight: opt2Col.implicitHeight + 24
                            radius: 12
                            color: selected ? Qt.alpha(themeManager.colors.warning, 0.14) : themeManager.colors.surfaceRaised
                            border.width: selected ? 1.5 : 1
                            border.color: selected ? themeManager.colors.warning : themeManager.colors.border

                            ColumnLayout {
                                id: opt2Col
                                anchors.fill: parent
                                anchors.margins: 12
                                spacing: 4
                                RowLayout {
                                    Layout.fillWidth: true
                                    Label {
                                        text: qsTr("免确认自动执行动作")
                                        color: opt2Card.selected ? themeManager.colors.warning : themeManager.colors.text
                                        font.pixelSize: 14
                                        font.bold: true
                                        Layout.fillWidth: true
                                    }
                                    MipoBadge { visible: opt2Card.selected; text: qsTr("当前规则"); tone: "warning"; compact: true }
                                }
                                Label {
                                    text: qsTr("允许 AI 连续自动执行点击、输入、开关标签页与下载，无需每次弹窗点确认；敏感操作仍受保护，且随时可在上方总开关暂停。")
                                    color: themeManager.colors.muted
                                    font.pixelSize: 12
                                    wrapMode: Text.WordWrap
                                    Layout.fillWidth: true
                                }
                            }

                            MouseArea {
                                anchors.fill: parent
                                cursorShape: Qt.PointingHandCursor
                                onClicked: {
                                    if (root.page.mcpPermissionMode !== "allow_all_actions") {
                                        root.page.confirmAllowAllOpen = true;
                                    }
                                }
                            }
                        }
                    }

                    Rectangle {
                        visible: root.page.confirmAllowAllOpen
                        Layout.fillWidth: true
                        implicitHeight: confirmAllowCol.implicitHeight + 24
                        radius: 11
                        color: Qt.alpha(themeManager.colors.warning, 0.12)
                        border.color: Qt.alpha(themeManager.colors.warning, 0.45)

                        ColumnLayout {
                            id: confirmAllowCol
                            anchors.fill: parent
                            anchors.margins: 12
                            spacing: 8
                            Label { text: qsTr("确认开启「免确认自动执行动作」？"); color: themeManager.colors.text; font.pixelSize: 13; font.bold: true }
                            Label {
                                text: qsTr("开启后，已连接的 AI 可以不经确认直接在窗口中打开网页、点击页面按钮、填写表单、下载文件和清除网站数据。你随时可以在顶部「AI 操作区」或规则一总开关中暂停或停止 AI。")
                                color: themeManager.colors.textSecondary
                                font.pixelSize: 12
                                wrapMode: Text.WordWrap
                                Layout.fillWidth: true
                            }
                            RowLayout {
                                Layout.fillWidth: true
                                Item { Layout.fillWidth: true }
                                MipoButton { implicitHeight: 30; text: qsTr("取消"); onClicked: root.page.confirmAllowAllOpen = false }
                                MipoButton {
                                    implicitHeight: 30
                                    variant: "danger"
                                    text: qsTr("确认开启")
                                    onClicked: {
                                        root.page.confirmAllowAllOpen = false;
                                        root.page.controlActivity("set_permission_mode", {permissionMode: "allow_all_actions", mode: "allow_all_actions"});
                                        root.page.operationCompleted(qsTr("已开启：免确认自动执行动作"));
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // Rule 4: Anti-Skip & Disconnect Guardrails (WorkBuddy / Claude Code Hooks + Disconnected Prompt)
            MipoCard {
                id: antiSkipRuleCard
                objectName: "agentAntiSkipRuleCard"
                Layout.fillWidth: true
                implicitHeight: antiSkipCol.implicitHeight + 36
                elevated: true
                accentBordered: true

                function hookAgentSummary() {
                    var list = (root.page.hookStatus && root.page.hookStatus.agents) ? root.page.hookStatus.agents : [];
                    if (!list || list.length === undefined || list.length === 0) {
                        return qsTr("尚未检测到本机 Hook 状态，可点击右侧按钮一键同步规则与 Hook。");
                    }
                    var parts = [];
                    for (var i = 0; i < list.length; i++) {
                        var item = list[i];
                        if (!item) continue;
                        var label = String(item.name || item.id || "");
                        var status = item.detected !== true
                            ? qsTr("未安装工具")
                            : (item.installed === true ? qsTr("Hook 已接入") : qsTr("待同步 Hook"));
                        parts.push(label + ": " + status);
                    }
                    return parts.join(" · ");
                }

                ColumnLayout {
                    id: antiSkipCol
                    anchors.fill: parent
                    anchors.margins: 18
                    spacing: 12

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 10
                        Rectangle {
                            Layout.preferredWidth: 36; Layout.preferredHeight: 36; radius: 10
                            color: root.page.mcpAntiSkipMode === "strict"
                                ? Qt.alpha(themeManager.colors.warning, 0.16)
                                : (root.page.mcpAntiSkipMode === "remind_only" ? themeManager.colors.surfaceRaised : themeManager.colors.accentSurface)
                            border.color: root.page.mcpAntiSkipMode === "strict"
                                ? themeManager.colors.warning
                                : (root.page.mcpAntiSkipMode === "remind_only" ? themeManager.colors.border : themeManager.colors.accentBorder)
                            Icon {
                                anchors.centerIn: parent
                                name: "shield"
                                size: 18
                                color: root.page.mcpAntiSkipMode === "strict" ? themeManager.colors.warning : themeManager.colors.accent
                            }
                        }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2
                            RowLayout {
                                spacing: 8
                                Label { text: qsTr("规则四：AI 防跳过与断连护栏"); color: themeManager.colors.accentText; font.pixelSize: 17; font.bold: true }
                                MipoBadge {
                                    text: root.page.mcpAntiSkipMode === "strict"
                                        ? qsTr("严格强制")
                                        : (root.page.mcpAntiSkipMode === "remind_only" ? qsTr("仅提醒不拦截") : qsTr("智能护栏"))
                                    tone: root.page.mcpAntiSkipMode === "strict"
                                        ? "warning"
                                        : (root.page.mcpAntiSkipMode === "remind_only" ? "neutral" : "accent")
                                    dot: true
                                    compact: true
                                }
                            }
                            Label {
                                text: qsTr("通用防绕过护栏：强制所有已接入的 AI 工具在读取和修改前统一使用 MIPO 的记忆、规则与技能（自动关闭本地自带记忆）；MIPO 断连时暂停并提示恢复。")
                                color: themeManager.colors.muted
                                font.pixelSize: 12
                                wrapMode: Text.WordWrap
                                Layout.fillWidth: true
                            }
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 12

                        Rectangle {
                            id: antiSkipSmartCard
                            readonly property bool selected: root.page.mcpAntiSkipMode !== "strict" && root.page.mcpAntiSkipMode !== "remind_only"
                            Layout.fillWidth: true
                            implicitHeight: antiSkipSmartCol.implicitHeight + 24
                            radius: 12
                            color: selected ? themeManager.colors.accentSurface : themeManager.colors.surfaceRaised
                            border.width: selected ? 1.5 : 1
                            border.color: selected ? themeManager.colors.accent : themeManager.colors.border

                            ColumnLayout {
                                id: antiSkipSmartCol
                                anchors.fill: parent
                                anchors.margins: 12
                                spacing: 4
                                RowLayout {
                                    Layout.fillWidth: true
                                    Label {
                                        text: qsTr("智能护栏（推荐）")
                                        color: antiSkipSmartCard.selected ? themeManager.colors.accentText : themeManager.colors.text
                                        font.pixelSize: 14
                                        font.bold: true
                                        Layout.fillWidth: true
                                    }
                                    MipoBadge { visible: antiSkipSmartCard.selected; text: qsTr("当前规则"); tone: "accent"; compact: true }
                                }
                                Label {
                                    text: qsTr("读取与修改均禁止绕过 MIPO：每次会话首次读文件/搜索前须先读取 MIPO（task_begin 或 memory_recall/skill_search），改文件或跑命令前须建单，结束前单次提醒结单。")
                                    color: themeManager.colors.muted
                                    font.pixelSize: 12
                                    wrapMode: Text.WordWrap
                                    Layout.fillWidth: true
                                }
                            }

                            MouseArea {
                                anchors.fill: parent
                                cursorShape: Qt.PointingHandCursor
                                onClicked: {
                                    root.page.controlActivity("set_anti_skip_mode", {antiSkipMode: "smart", mode: "smart"});
                                    root.page.operationCompleted(qsTr("已切换为：智能护栏（推荐）"));
                                }
                            }
                        }

                        Rectangle {
                            id: antiSkipStrictCard
                            readonly property bool selected: root.page.mcpAntiSkipMode === "strict"
                            Layout.fillWidth: true
                            implicitHeight: antiSkipStrictCol.implicitHeight + 24
                            radius: 12
                            color: selected ? Qt.alpha(themeManager.colors.warning, 0.14) : themeManager.colors.surfaceRaised
                            border.width: selected ? 1.5 : 1
                            border.color: selected ? themeManager.colors.warning : themeManager.colors.border

                            ColumnLayout {
                                id: antiSkipStrictCol
                                anchors.fill: parent
                                anchors.margins: 12
                                spacing: 4
                                RowLayout {
                                    Layout.fillWidth: true
                                    Label {
                                        text: qsTr("严格强制")
                                        color: antiSkipStrictCard.selected ? themeManager.colors.warning : themeManager.colors.text
                                        font.pixelSize: 14
                                        font.bold: true
                                        Layout.fillWidth: true
                                    }
                                    MipoBadge { visible: antiSkipStrictCard.selected; text: qsTr("当前规则"); tone: "warning"; compact: true }
                                }
                                Label {
                                    text: qsTr("在调用任何非 MIPO 工具（含读文件/搜索）前，必须先通过 task_begin 建立自己的任务单。")
                                    color: themeManager.colors.muted
                                    font.pixelSize: 12
                                    wrapMode: Text.WordWrap
                                    Layout.fillWidth: true
                                }
                            }

                            MouseArea {
                                anchors.fill: parent
                                cursorShape: Qt.PointingHandCursor
                                onClicked: {
                                    root.page.controlActivity("set_anti_skip_mode", {antiSkipMode: "strict", mode: "strict"});
                                    root.page.operationCompleted(qsTr("已切换为：严格强制"));
                                }
                            }
                        }

                        Rectangle {
                            id: antiSkipRemindCard
                            readonly property bool selected: root.page.mcpAntiSkipMode === "remind_only"
                            Layout.fillWidth: true
                            implicitHeight: antiSkipRemindCol.implicitHeight + 24
                            radius: 12
                            color: selected ? themeManager.colors.surfaceRaised : themeManager.colors.surfaceRaised
                            border.width: selected ? 1.5 : 1
                            border.color: selected ? themeManager.colors.borderStrong : themeManager.colors.border

                            ColumnLayout {
                                id: antiSkipRemindCol
                                anchors.fill: parent
                                anchors.margins: 12
                                spacing: 4
                                RowLayout {
                                    Layout.fillWidth: true
                                    Label {
                                        text: qsTr("仅提醒不拦截")
                                        color: themeManager.colors.text
                                        font.pixelSize: 14
                                        font.bold: true
                                        Layout.fillWidth: true
                                    }
                                    MipoBadge { visible: antiSkipRemindCard.selected; text: qsTr("当前规则"); tone: "neutral"; compact: true }
                                }
                                Label {
                                    text: qsTr("仅注入每轮任务提醒与结单自检提示，不阻断工具执行；断连时仍给出排查提示。")
                                    color: themeManager.colors.muted
                                    font.pixelSize: 12
                                    wrapMode: Text.WordWrap
                                    Layout.fillWidth: true
                                }
                            }

                            MouseArea {
                                anchors.fill: parent
                                cursorShape: Qt.PointingHandCursor
                                onClicked: {
                                    root.page.controlActivity("set_anti_skip_mode", {antiSkipMode: "remind_only", mode: "remind_only"});
                                    root.page.operationCompleted(qsTr("已切换为：仅提醒不拦截"));
                                }
                            }
                        }
                    }

                    Rectangle {
                        Layout.fillWidth: true
                        implicitHeight: hookStatusRow.implicitHeight + 18
                        radius: 10
                        color: themeManager.colors.surfaceRaised
                        border.color: themeManager.colors.border

                        RowLayout {
                            id: hookStatusRow
                            anchors.fill: parent
                            anchors.margins: 10
                            spacing: 10

                            Icon { name: "sync"; size: 15; color: themeManager.colors.accent }
                            Label {
                                Layout.fillWidth: true
                                wrapMode: Text.WordWrap
                                color: themeManager.colors.textSecondary
                                font.pixelSize: 12
                                text: antiSkipRuleCard.hookAgentSummary()
                            }
                            MipoButton {
                                implicitHeight: 30
                                iconName: "sync"
                                text: qsTr("一键同步 Hook 与规则")
                                onClicked: root.page.syncAgentHooks()
                            }
                        }
                    }
                }
            }

            // Rule 5: On-Demand Sub-App Tool Exposure (Memory-Only by Default)
            MipoCard {
                id: toolExposureRuleCard
                objectName: "agentToolExposureRuleCard"
                Layout.fillWidth: true
                implicitHeight: toolExposureCol.implicitHeight + 36
                elevated: true
                accentBordered: true

                ColumnLayout {
                    id: toolExposureCol
                    anchors.fill: parent
                    anchors.margins: 18
                    spacing: 12

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 10
                        Rectangle {
                            Layout.preferredWidth: 36; Layout.preferredHeight: 36; radius: 10
                            color: root.page.mcpToolExposureMode === "always" ? Qt.alpha(themeManager.colors.warning, 0.16) : Qt.alpha(themeManager.colors.success, 0.16)
                            border.color: root.page.mcpToolExposureMode === "always" ? themeManager.colors.warning : themeManager.colors.success
                            Icon {
                                anchors.centerIn: parent
                                name: "layers"
                                size: 18
                                color: root.page.mcpToolExposureMode === "always" ? themeManager.colors.warning : themeManager.colors.success
                            }
                        }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2
                            RowLayout {
                                spacing: 8
                                Label { text: qsTr("规则五：子应用工具按需加载（默认仅记忆）"); color: themeManager.colors.accentText; font.pixelSize: 17; font.bold: true }
                                MipoBadge {
                                    text: root.page.mcpToolExposureMode === "memory_only"
                                        ? qsTr("严格纯记忆")
                                        : (root.page.mcpToolExposureMode === "always" ? qsTr("全量常驻") : qsTr("按需加载 · 推荐"))
                                    tone: root.page.mcpToolExposureMode === "always" ? "warning" : "success"
                                    compact: true
                                }
                            }
                            Label {
                                Layout.fillWidth: true
                                wrapMode: Text.WordWrap
                                color: themeManager.colors.muted
                                font.pixelSize: 12
                                text: qsTr("不使用子应用时仅向 AI 暴露记忆/任务/技能能力（节省每轮工具定义 Token 且零后台进程常驻），仅在用户明确要求操作子应用时才按需唤醒并在空闲 3 分钟后自动回收。")
                            }
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 12

                        Rectangle {
                            id: expOnDemandCard
                            readonly property bool selected: root.page.mcpToolExposureMode === "on_demand"
                            Layout.fillWidth: true
                            implicitHeight: expOnDemandCol.implicitHeight + 24
                            radius: 12
                            color: selected ? Qt.alpha(themeManager.colors.success, themeManager.dark ? 0.14 : 0.10) : themeManager.colors.surfaceRaised
                            border.width: selected ? 1.5 : 1
                            border.color: selected ? themeManager.colors.success : themeManager.colors.border

                            ColumnLayout {
                                id: expOnDemandCol
                                anchors.fill: parent
                                anchors.margins: 12
                                spacing: 4
                                RowLayout {
                                    Layout.fillWidth: true
                                    Label {
                                        text: qsTr("按需加载（默认仅记忆）")
                                        color: expOnDemandCard.selected ? themeManager.colors.success : themeManager.colors.text
                                        font.pixelSize: 14
                                        font.bold: true
                                        Layout.fillWidth: true
                                    }
                                    MipoBadge { visible: expOnDemandCard.selected; text: qsTr("当前规则"); tone: "success"; compact: true }
                                }
                                Label {
                                    text: qsTr("空闲时只暴露 AI 记忆核心工具，隐藏全部子应用/浏览器/插件工具 Schema；仅当用户明确调用时通过轻量 tools.use 网关按需唤醒，闲置 3 分钟自动关闭。")
                                    color: themeManager.colors.muted
                                    font.pixelSize: 12
                                    wrapMode: Text.WordWrap
                                    Layout.fillWidth: true
                                }
                            }

                            MouseArea {
                                anchors.fill: parent
                                cursorShape: Qt.PointingHandCursor
                                onClicked: {
                                    root.page.controlActivity("set_tool_exposure_mode", {toolExposureMode: "on_demand", mode: "on_demand"});
                                    root.page.operationCompleted(qsTr("已切换为：按需加载（默认仅记忆）"));
                                }
                            }
                        }

                        Rectangle {
                            id: expMemoryOnlyCard
                            readonly property bool selected: root.page.mcpToolExposureMode === "memory_only"
                            Layout.fillWidth: true
                            implicitHeight: expMemoryOnlyCol.implicitHeight + 24
                            radius: 12
                            color: selected ? themeManager.colors.accentSurface : themeManager.colors.surfaceRaised
                            border.width: selected ? 1.5 : 1
                            border.color: selected ? themeManager.colors.accent : themeManager.colors.border

                            ColumnLayout {
                                id: expMemoryOnlyCol
                                anchors.fill: parent
                                anchors.margins: 12
                                spacing: 4
                                RowLayout {
                                    Layout.fillWidth: true
                                    Label {
                                        text: qsTr("严格纯记忆模式")
                                        color: expMemoryOnlyCard.selected ? themeManager.colors.accentText : themeManager.colors.text
                                        font.pixelSize: 14
                                        font.bold: true
                                        Layout.fillWidth: true
                                    }
                                    MipoBadge { visible: expMemoryOnlyCard.selected; text: qsTr("当前规则"); tone: "accent"; compact: true }
                                }
                                Label {
                                    text: qsTr("彻底关闭所有子应用、浏览器与插件 MCP 入口，100% 仅保留 AI 记忆与任务追踪，最低 Token 占用。")
                                    color: themeManager.colors.muted
                                    font.pixelSize: 12
                                    wrapMode: Text.WordWrap
                                    Layout.fillWidth: true
                                }
                            }

                            MouseArea {
                                anchors.fill: parent
                                cursorShape: Qt.PointingHandCursor
                                onClicked: {
                                    root.page.controlActivity("set_tool_exposure_mode", {toolExposureMode: "memory_only", mode: "memory_only"});
                                    root.page.operationCompleted(qsTr("已切换为：严格纯记忆模式"));
                                }
                            }
                        }

                        Rectangle {
                            id: expAlwaysCard
                            readonly property bool selected: root.page.mcpToolExposureMode === "always"
                            Layout.fillWidth: true
                            implicitHeight: expAlwaysCol.implicitHeight + 24
                            radius: 12
                            color: selected ? Qt.alpha(themeManager.colors.warning, themeManager.dark ? 0.14 : 0.10) : themeManager.colors.surfaceRaised
                            border.width: selected ? 1.5 : 1
                            border.color: selected ? themeManager.colors.warning : themeManager.colors.border

                            ColumnLayout {
                                id: expAlwaysCol
                                anchors.fill: parent
                                anchors.margins: 12
                                spacing: 4
                                RowLayout {
                                    Layout.fillWidth: true
                                    Label {
                                        text: qsTr("全量常驻暴露")
                                        color: expAlwaysCard.selected ? themeManager.colors.warning : themeManager.colors.text
                                        font.pixelSize: 14
                                        font.bold: true
                                        Layout.fillWidth: true
                                    }
                                    MipoBadge { visible: expAlwaysCard.selected; text: qsTr("当前规则"); tone: "warning"; compact: true }
                                }
                                Label {
                                    text: qsTr("兼容旧模式：在 tools/list 中常驻暴露 apps.invoke、browser.action 与全部插件工具 Schema。")
                                    color: themeManager.colors.muted
                                    font.pixelSize: 12
                                    wrapMode: Text.WordWrap
                                    Layout.fillWidth: true
                                }
                            }

                            MouseArea {
                                anchors.fill: parent
                                cursorShape: Qt.PointingHandCursor
                                onClicked: {
                                    root.page.controlActivity("set_tool_exposure_mode", {toolExposureMode: "always", mode: "always"});
                                    root.page.operationCompleted(qsTr("已切换为：全量常驻暴露"));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
