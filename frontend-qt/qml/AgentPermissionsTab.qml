import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Item {
    id: root
    required property var page

    readonly property bool wideLayout: root.width >= 760

    function saveSelectedAgentMemory(newAccess) {
        var acc = String(newAccess || root.page.selectedAgentAccessDraft || "read_only");
        root.page.selectedAgentAccessDraft = acc;
        if (root.page.selectedPermissionAgent === "__default__") return;
        var projList = String(root.page.selectedAgentProjectsDraft || "").split(",")
            .map(function(v) { return v.trim().toLowerCase(); })
            .filter(function(v) { return v.length > 0; });
        root.page.toolRequested("center.set_agent", {
            name: root.page.selectedPermissionAgent,
            access: acc,
            projects: projList
        });
        root.page.operationCompleted(qsTr("已更新记忆权限：") + root.page.selectedPermissionAgentLabel());
    }

    function applyBulkAppPermission(permValue, toastMsg) {
        var targetAgent = root.page.activeTargetAgentName();
        var items = root.page.controllableCapabilities();
        for (var i = 0; i < items.length; i++) {
            if (items[i].permissionMode === "app_toggle") {
                appRegistry.setAppAiPermissionForAgent(targetAgent, items[i].id, permValue);
            }
        }
        root.page.operationCompleted(toastMsg);
    }

    GridLayout {
        anchors.fill: parent
        columns: root.wideLayout ? 2 : 1
        columnSpacing: 16
        rowSpacing: 14

        // Left Pane: Select Target Object (Default Strategy or Specific AI Agent)
        MipoCard {
            id: agentSelectorPane
            objectName: "agentSelectorPane"
            Layout.preferredWidth: root.wideLayout ? 256 : -1
            Layout.minimumWidth: root.wideLayout ? 236 : 0
            Layout.maximumWidth: root.wideLayout ? 276 : 99999
            Layout.preferredHeight: root.wideLayout ? -1 : Math.min(240, selectorPaneCol.implicitHeight + 32)
            Layout.fillWidth: !root.wideLayout
            Layout.fillHeight: root.wideLayout
            elevated: true
            accentBordered: true

            ColumnLayout {
                id: selectorPaneCol
                anchors.fill: parent
                anchors.margins: 16
                spacing: 10

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8
                    Icon { name: "agent"; size: 17; color: themeManager.colors.accent }
                    Label {
                        text: qsTr("选择授权对象")
                        color: themeManager.colors.accentText
                        font.pixelSize: 15
                        font.bold: true
                        Layout.fillWidth: true
                    }
                    MipoBadge {
                        text: root.page.toList(root.page.agents).length + qsTr(" 个工具")
                        tone: "accent"
                        compact: true
                    }
                }

                Label {
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    color: themeManager.colors.muted
                    font.pixelSize: 11
                    text: qsTr("左侧点选默认策略或任一 AI 工具，右侧实时管理其记忆与子应用权限。")
                }

                Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

                ScrollView {
                    id: agentListScroll
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    clip: true
                    contentWidth: availableWidth

                    ColumnLayout {
                        width: agentListScroll.availableWidth
                        spacing: 8

                        // Default Baseline Item
                        Rectangle {
                            id: defaultChoiceCard
                            readonly property bool isChosen: String(root.page.selectedPermissionAgent || "__default__") === "__default__"
                            Layout.fillWidth: true
                            implicitHeight: defaultChoiceCol.implicitHeight + 18
                            radius: 10
                            color: isChosen ? themeManager.colors.accentSurface : (defaultChoiceMouse.containsMouse ? themeManager.colors.hover : themeManager.colors.surfaceRaised)
                            border.width: isChosen ? 1.5 : 1
                            border.color: isChosen ? themeManager.colors.accent : themeManager.colors.border

                            ColumnLayout {
                                id: defaultChoiceCol
                                anchors.fill: parent
                                anchors.margins: 10
                                spacing: 4
                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: 6
                                    Label {
                                        text: qsTr("默认策略（全部 Agent）")
                                        color: defaultChoiceCard.isChosen ? themeManager.colors.accentText : themeManager.colors.text
                                        font.pixelSize: 13
                                        font.bold: true
                                        elide: Text.ElideRight
                                        Layout.fillWidth: true
                                    }
                                    MipoBadge { text: qsTr("基线"); tone: defaultChoiceCard.isChosen ? "accent" : "info"; compact: true }
                                }
                                Label {
                                    text: qsTr("未单独覆盖的 AI 工具自动沿用下方子应用默认权限")
                                    color: themeManager.colors.muted
                                    font.pixelSize: 11
                                    wrapMode: Text.WordWrap
                                    Layout.fillWidth: true
                                }
                            }

                            MouseArea {
                                id: defaultChoiceMouse
                                anchors.fill: parent
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                onClicked: root.page.selectedPermissionAgent = "__default__"
                            }
                        }

                        RowLayout {
                            Layout.fillWidth: true
                            Layout.topMargin: 4
                            spacing: 6
                            Label {
                                text: qsTr("已接入的 AI 工具")
                                color: themeManager.colors.faint
                                font.pixelSize: 11
                                font.bold: true
                                Layout.fillWidth: true
                            }
                            MipoButton {
                                visible: root.page.toList(root.page.agents).length === 0
                                flat: true
                                implicitHeight: 24
                                text: qsTr("去接入")
                                onClicked: root.page.routeRequested("agents.mcp")
                            }
                        }

                        Repeater {
                            model: root.page.permissionAgentChoices().filter(function(item) { return !item.isDefault; })
                            delegate: Rectangle {
                                id: agentChoiceCard
                                required property var modelData
                                readonly property bool isChosen: String(root.page.selectedPermissionAgent || "").toLowerCase() === String(modelData.id || "").toLowerCase()
                                readonly property string accLabel: modelData.access === "allow"
                                    ? qsTr("读写")
                                    : (modelData.access === "deny" ? qsTr("禁止") : qsTr("只读"))

                                Layout.fillWidth: true
                                implicitHeight: agentChoiceRow.implicitHeight + 16
                                radius: 10
                                color: isChosen ? themeManager.colors.accentSurface : (agentChoiceMouse.containsMouse ? themeManager.colors.hover : themeManager.colors.surfaceRaised)
                                border.width: isChosen ? 1.5 : 1
                                border.color: isChosen ? themeManager.colors.accent : themeManager.colors.border

                                RowLayout {
                                    id: agentChoiceRow
                                    anchors.fill: parent
                                    anchors.margins: 9
                                    spacing: 8
                                    Icon {
                                        name: "agent"
                                        size: 14
                                        color: agentChoiceCard.isChosen ? themeManager.colors.accent : themeManager.colors.muted
                                    }
                                    Label {
                                        text: String(agentChoiceCard.modelData.label || "")
                                        color: agentChoiceCard.isChosen ? themeManager.colors.accentText : themeManager.colors.text
                                        font.pixelSize: 13
                                        font.weight: agentChoiceCard.isChosen ? Font.Bold : Font.Medium
                                        elide: Text.ElideRight
                                        Layout.fillWidth: true
                                    }
                                    MipoBadge {
                                        text: agentChoiceCard.accLabel
                                        tone: root.page.accessTone(agentChoiceCard.modelData.access)
                                        compact: true
                                    }
                                }

                                MouseArea {
                                    id: agentChoiceMouse
                                    anchors.fill: parent
                                    hoverEnabled: true
                                    cursorShape: Qt.PointingHandCursor
                                    onClicked: root.page.selectedPermissionAgent = String(agentChoiceCard.modelData.id || "__default__")
                                }
                            }
                        }

                        Label {
                            visible: root.page.toList(root.page.agents).length === 0
                            Layout.fillWidth: true
                            wrapMode: Text.WordWrap
                            color: themeManager.colors.faint
                            font.pixelSize: 11
                            text: qsTr("尚未检测到已调用过记忆的 AI 工具；请先在「MCP 接入」完成连接。")
                        }
                    }
                }
            }
        }

        // Right Pane: Per-Agent Memory Scope + Controllable Sub-Apps Matrix
        ScrollView {
            id: detailScroll
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            contentWidth: availableWidth

            ColumnLayout {
                width: detailScroll.availableWidth
                spacing: 16

                // Section 1: AI Memory & Project Scope
                MipoCard {
                    id: memoryPermCard
                    objectName: "agentMemoryPermissionCard"
                    Layout.fillWidth: true
                    implicitHeight: memPermCol.implicitHeight + 34
                    elevated: true

                    ColumnLayout {
                        id: memPermCol
                        anchors.fill: parent
                        anchors.margins: 18
                        spacing: 12

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 8
                            Label {
                                text: qsTr("① AI 记忆与项目范围")
                                color: themeManager.colors.text
                                font.pixelSize: 16
                                font.bold: true
                            }
                            MipoBadge {
                                text: root.page.selectedPermissionAgentLabel()
                                tone: root.page.selectedPermissionAgent === "__default__" ? "info" : "accent"
                                compact: true
                            }
                            Item { Layout.fillWidth: true }
                            MipoBadge {
                                visible: root.page.selectedPermissionAgent !== "__default__"
                                text: root.page.selectedAgentAccessDraft === "allow"
                                    ? qsTr("允许读写记忆")
                                    : (root.page.selectedAgentAccessDraft === "deny" ? qsTr("禁止访问记忆") : qsTr("仅只读查询"))
                                tone: root.page.accessTone(root.page.selectedAgentAccessDraft)
                                dot: true
                                compact: true
                            }
                        }

                        // Case A: Default Strategy Overview (Never hides abruptly)
                        ColumnLayout {
                            visible: root.page.selectedPermissionAgent === "__default__"
                            Layout.fillWidth: true
                            spacing: 10

                            Label {
                                Layout.fillWidth: true
                                wrapMode: Text.WordWrap
                                color: themeManager.colors.muted
                                font.pixelSize: 12
                                text: root.page.agentMemoryRuleSummary()
                            }

                            Flow {
                                visible: root.page.toList(root.page.agents).length > 0
                                Layout.fillWidth: true
                                spacing: 8
                                Repeater {
                                    model: root.page.permissionAgentChoices().filter(function(item) { return !item.isDefault; })
                                    delegate: MipoButton {
                                        required property var modelData
                                        implicitHeight: 30
                                        text: String(modelData.label || "") + " · " + (modelData.access === "allow" ? qsTr("读写") : (modelData.access === "deny" ? qsTr("禁止") : qsTr("只读")))
                                        onClicked: root.page.selectedPermissionAgent = String(modelData.id || "__default__")
                                    }
                                }
                            }

                            Label {
                                Layout.fillWidth: true
                                wrapMode: Text.WordWrap
                                color: themeManager.colors.faint
                                font.pixelSize: 11
                                text: qsTr("说明：AI 记忆读写等级与项目白名单按单个工具独立控制（点击左侧或上方任一工具即可实时修改）；全局任务建单和动作确认规则位于「运行规则」。")
                            }
                        }

                        // Case B: Specific Selected Agent Controls (Instant-apply segmented access + project scope)
                        ColumnLayout {
                            visible: root.page.selectedPermissionAgent !== "__default__"
                            Layout.fillWidth: true
                            spacing: 10

                            Flow {
                                Layout.fillWidth: true
                                spacing: 8
                                MipoButton {
                                    implicitHeight: 34
                                    variant: root.page.selectedAgentAccessDraft === "allow" ? "primary" : ""
                                    highlighted: root.page.selectedAgentAccessDraft === "allow"
                                    text: qsTr("允许读写记忆")
                                    onClicked: root.saveSelectedAgentMemory("allow")
                                }
                                MipoButton {
                                    implicitHeight: 34
                                    highlighted: root.page.selectedAgentAccessDraft === "read_only"
                                    text: qsTr("仅只读查询")
                                    onClicked: root.saveSelectedAgentMemory("read_only")
                                }
                                MipoButton {
                                    implicitHeight: 34
                                    variant: root.page.selectedAgentAccessDraft === "deny" ? "danger" : ""
                                    highlighted: root.page.selectedAgentAccessDraft === "deny"
                                    text: qsTr("禁止访问记忆")
                                    onClicked: root.saveSelectedAgentMemory("deny")
                                }
                            }

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 8
                                Label {
                                    text: qsTr("限定项目：")
                                    color: themeManager.colors.textSecondary
                                    font.pixelSize: 12
                                }
                                MipoTextField {
                                    Layout.fillWidth: true
                                    implicitHeight: 34
                                    text: root.page.selectedAgentProjectsDraft
                                    onTextEdited: root.page.selectedAgentProjectsDraft = text
                                    onAccepted: root.saveSelectedAgentMemory(root.page.selectedAgentAccessDraft)
                                    placeholderText: qsTr("留空允许全部项目；多个项目名用英文逗号分隔")
                                }
                                MipoButton {
                                    variant: "primary"
                                    implicitHeight: 34
                                    text: qsTr("保存项目范围")
                                    onClicked: root.saveSelectedAgentMemory(root.page.selectedAgentAccessDraft)
                                }
                            }
                        }
                    }
                }

                // Section 2: Controllable Sub-Apps Matrix (excludes duplicate mipo.memory row)
                MipoCard {
                    id: allAppsCapabilitiesCard
                    objectName: "agentSubAppPermissionsCard"
                    Layout.fillWidth: true
                    implicitHeight: allAppsPermCol.implicitHeight + 36
                    elevated: true
                    accentBordered: true

                    ColumnLayout {
                        id: allAppsPermCol
                        anchors.fill: parent
                        anchors.margins: 18
                        spacing: 12

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 10
                            Rectangle {
                                Layout.preferredWidth: 34; Layout.preferredHeight: 34; radius: 9
                                color: themeManager.colors.accentSurface
                                border.color: themeManager.colors.accentBorder
                                Icon { anchors.centerIn: parent; name: "layers"; size: 17; color: themeManager.colors.accent }
                            }
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 2
                                RowLayout {
                                    spacing: 8
                                    Label { text: qsTr("② 本机子应用操控权限"); color: themeManager.colors.accentText; font.pixelSize: 16; font.bold: true }
                                    MipoBadge {
                                        text: root.page.selectedPermissionAgent === "__default__" ? qsTr("默认策略") : root.page.selectedPermissionAgentLabel()
                                        tone: root.page.selectedPermissionAgent === "__default__" ? "info" : "warning"
                                        compact: true
                                    }
                                    MipoBadge {
                                        text: root.page.filteredControllableCapabilities().length + qsTr(" 款应用")
                                        tone: "accent"
                                        compact: true
                                    }
                                }
                                Label {
                                    text: root.page.selectedPermissionAgent === "__default__"
                                        ? qsTr("配置所有 AI 工具对内置浏览器与已安装子应用的默认操控上限。")
                                        : (qsTr("当前单独覆盖对象：") + root.page.selectedPermissionAgentLabel() + qsTr("（未修改项自动跟随默认策略）"))
                                    color: themeManager.colors.muted
                                    font.pixelSize: 12
                                    wrapMode: Text.WordWrap
                                    Layout.fillWidth: true
                                }
                            }
                            MipoButton {
                                implicitHeight: 30
                                text: qsTr("全部允许")
                                onClicked: root.applyBulkAppPermission("allow", qsTr("已将全部子应用设为允许操控：") + root.page.selectedPermissionAgentLabel())
                            }
                            MipoButton {
                                implicitHeight: 30
                                text: qsTr("全部只读")
                                onClicked: root.applyBulkAppPermission("read_only", qsTr("已将全部子应用限制为仅只读：") + root.page.selectedPermissionAgentLabel())
                            }
                            MipoButton {
                                implicitHeight: 30
                                text: qsTr("全部禁止")
                                onClicked: root.applyBulkAppPermission("deny", qsTr("已禁止全部子应用操控：") + root.page.selectedPermissionAgentLabel())
                            }
                            MipoButton {
                                visible: root.page.selectedPermissionAgent !== "__default__"
                                implicitHeight: 30
                                text: qsTr("恢复跟随默认")
                                onClicked: {
                                    appRegistry.clearAgentAppAiPermissions(root.page.activeTargetAgentName());
                                    root.page.operationCompleted(qsTr("已恢复「") + root.page.selectedPermissionAgentLabel() + qsTr("」跟随全部 Agent 默认应用权限"));
                                }
                            }
                        }

                        Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 10

                            Repeater {
                                model: root.page.filteredControllableCapabilities()
                                delegate: Rectangle {
                                    id: capCard
                                    required property var modelData
                                    readonly property string appId: String(modelData.id || "")
                                    readonly property string perm: String(modelData.permission || "allow")
                                    readonly property bool isExpanded: root.page.expandedCapabilityAppId === appId
                                    readonly property var actionList: root.page.toList(modelData.actions)

                                    Layout.fillWidth: true
                                    implicitHeight: capCardCol.implicitHeight + 22
                                    radius: 11
                                    color: themeManager.colors.surfaceRaised
                                    border.color: perm === "deny"
                                        ? themeManager.colors.dangerBorder
                                        : (isExpanded ? themeManager.colors.accentBorder : themeManager.colors.border)

                                    ColumnLayout {
                                        id: capCardCol
                                        anchors.fill: parent
                                        anchors.margins: 11
                                        spacing: 9

                                        RowLayout {
                                            Layout.fillWidth: true
                                            spacing: 10

                                            Rectangle {
                                                Layout.preferredWidth: 32; Layout.preferredHeight: 32; radius: 8
                                                color: themeManager.colors.accentSurface
                                                border.color: themeManager.colors.accentBorder
                                                Icon {
                                                    anchors.centerIn: parent
                                                    name: String(capCard.modelData.icon || "layers")
                                                    size: 15
                                                    color: themeManager.colors.accent
                                                }
                                            }

                                            ColumnLayout {
                                                Layout.fillWidth: true
                                                spacing: 2
                                                RowLayout {
                                                    Layout.fillWidth: true
                                                    spacing: 6
                                                    Label { text: String(capCard.modelData.name || capCard.appId); color: themeManager.colors.text; font.pixelSize: 14; font.bold: true }
                                                    MipoBadge {
                                                        visible: root.page.selectedPermissionAgent !== "__default__" && !capCard.modelData.inherited
                                                        text: qsTr("专属设置")
                                                        tone: "warning"
                                                        compact: true
                                                    }
                                                }
                                                Label {
                                                    Layout.fillWidth: true
                                                    text: String(capCard.modelData.description || "")
                                                    color: themeManager.colors.muted
                                                    font.pixelSize: 12
                                                    elide: Text.ElideRight
                                                }
                                            }

                                            RowLayout {
                                                spacing: 4
                                                MipoButton {
                                                    implicitHeight: 28; leftPadding: 9; rightPadding: 9
                                                    variant: capCard.perm === "allow" ? "primary" : ""
                                                    highlighted: capCard.perm === "allow"
                                                    text: qsTr("允许操控")
                                                    onClicked: {
                                                        appRegistry.setAppAiPermissionForAgent(root.page.activeTargetAgentName(), capCard.appId, "allow");
                                                        root.page.operationCompleted(qsTr("已允许「") + root.page.selectedPermissionAgentLabel() + qsTr("」操控「") + String(capCard.modelData.name || capCard.appId) + "」");
                                                    }
                                                }
                                                MipoButton {
                                                    implicitHeight: 28; leftPadding: 9; rightPadding: 9
                                                    highlighted: capCard.perm === "read_only"
                                                    text: qsTr("仅只读")
                                                    onClicked: {
                                                        appRegistry.setAppAiPermissionForAgent(root.page.activeTargetAgentName(), capCard.appId, "read_only");
                                                        root.page.operationCompleted(qsTr("已将「") + String(capCard.modelData.name || capCard.appId) + qsTr("」对「") + root.page.selectedPermissionAgentLabel() + qsTr("」设为仅只读"));
                                                    }
                                                }
                                                MipoButton {
                                                    implicitHeight: 28; leftPadding: 9; rightPadding: 9
                                                    variant: capCard.perm === "deny" ? "danger" : ""
                                                    highlighted: capCard.perm === "deny"
                                                    text: qsTr("禁止操控")
                                                    onClicked: {
                                                        appRegistry.setAppAiPermissionForAgent(root.page.activeTargetAgentName(), capCard.appId, "deny");
                                                        root.page.operationCompleted(qsTr("已禁止「") + root.page.selectedPermissionAgentLabel() + qsTr("」操控「") + String(capCard.modelData.name || capCard.appId) + "」");
                                                    }
                                                }
                                            }

                                            MipoButton {
                                                flat: true
                                                implicitHeight: 28
                                                iconName: "chevron-right"
                                                text: capCard.isExpanded ? qsTr("收起指令") : (qsTr("指令 (") + capCard.actionList.length + ")")
                                                onClicked: root.page.expandedCapabilityAppId = capCard.isExpanded ? "" : capCard.appId
                                            }
                                        }

                                        ColumnLayout {
                                            visible: capCard.isExpanded
                                            Layout.fillWidth: true
                                            spacing: 6

                                            Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

                                            Label {
                                                visible: capCard.actionList.length === 0
                                                text: qsTr("该应用暂未声明可操控指令清单。")
                                                color: themeManager.colors.faint
                                                font.pixelSize: 12
                                            }

                                            Repeater {
                                                model: capCard.actionList
                                                delegate: Rectangle {
                                                    required property var modelData
                                                    readonly property bool isReadOnlyAction: String(modelData.access || "write") === "read"
                                                    readonly property bool allowedNow: capCard.perm === "allow" || (capCard.perm === "read_only" && isReadOnlyAction)
                                                    Layout.fillWidth: true
                                                    implicitHeight: actionRow.implicitHeight + 12
                                                    radius: 8
                                                    color: themeManager.colors.surface
                                                    border.color: themeManager.colors.borderSubtle
                                                    opacity: allowedNow ? 1.0 : 0.55

                                                    RowLayout {
                                                        id: actionRow
                                                        anchors.fill: parent
                                                        anchors.margins: 6
                                                        anchors.leftMargin: 10; anchors.rightMargin: 10
                                                        spacing: 8
                                                        MipoBadge {
                                                            text: isReadOnlyAction ? qsTr("只读") : qsTr("可写")
                                                            tone: isReadOnlyAction ? "info" : "warning"
                                                            compact: true
                                                        }
                                                        Label {
                                                            text: String(modelData.id || "")
                                                            color: themeManager.colors.accentText
                                                            font.pixelSize: 12
                                                            font.family: "Menlo"
                                                        }
                                                        Label {
                                                            text: String(modelData.title || "")
                                                            color: themeManager.colors.text
                                                            font.pixelSize: 12
                                                            font.weight: Font.Medium
                                                        }
                                                        Label {
                                                            Layout.fillWidth: true
                                                            text: String(modelData.description || "")
                                                            color: themeManager.colors.muted
                                                            font.pixelSize: 11
                                                            elide: Text.ElideRight
                                                        }
                                                        MipoBadge {
                                                            text: allowedNow ? qsTr("当前可调用") : qsTr("当前已拦截")
                                                            tone: allowedNow ? "success" : "danger"
                                                            compact: true
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }

                            Label {
                                visible: root.page.filteredControllableCapabilities().length === 0
                                Layout.fillWidth: true
                                Layout.preferredHeight: 68
                                horizontalAlignment: Text.AlignHCenter
                                verticalAlignment: Text.AlignVCenter
                                text: qsTr("暂无已安装的可操控子应用，可在应用市场安装内置浏览器或开发工具。")
                                color: themeManager.colors.faint
                            }
                        }
                    }
                }
            }
        }
    }
}
