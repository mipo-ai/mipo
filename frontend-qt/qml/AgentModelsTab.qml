import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Item {
    id: root
    required property var page
    property bool embedded: false

    implicitHeight: embedded ? (modelsContentCol.implicitHeight + 8) : 400

    ScrollView {
        id: modelsScroll
        anchors.fill: parent
        clip: !root.embedded
        contentWidth: availableWidth
        ScrollBar.vertical.policy: root.embedded ? ScrollBar.AlwaysOff : ScrollBar.AsNeeded

        ColumnLayout {
            id: modelsContentCol
            width: modelsScroll.availableWidth
            spacing: 14

            // Active Model & Action Bar Card
            MipoCard {
                Layout.fillWidth: true
                implicitHeight: modelsSummaryCol.implicitHeight + 32
                elevated: true
                ColumnLayout {
                    id: modelsSummaryCol
                    anchors.fill: parent
                    anchors.margins: 16
                    spacing: 10

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 12
                        Rectangle {
                            Layout.preferredWidth: 40; Layout.preferredHeight: 40; radius: 11
                            color: themeManager.colors.accentSurface
                            border.color: themeManager.colors.accentBorder
                            Icon { anchors.centerIn: parent; name: "layers"; size: 19; color: themeManager.colors.accent }
                        }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2
                            RowLayout {
                                spacing: 8
                                Label {
                                    text: root.page.activeModel && root.page.activeModel.configured
                                        ? (qsTr("当前默认模型：") + String(root.page.activeModel.providerName || "") + " / " + String(root.page.activeModel.model || ""))
                                        : qsTr("尚未配置默认模型提供商")
                                    color: themeManager.colors.text
                                    font.pixelSize: 15
                                    font.bold: true
                                    elide: Text.ElideRight
                                }
                                MipoBadge {
                                    text: root.page.activeModel && root.page.activeModel.configured ? qsTr("已激活") : qsTr("待配置")
                                    tone: root.page.activeModel && root.page.activeModel.configured ? "success" : "neutral"
                                    compact: true
                                }
                            }
                            Label {
                                text: root.page.activeModel && root.page.activeModel.configured
                                    ? (root.page.protocolLabel(root.page.activeModel.protocol) + " · " + String(root.page.activeModel.baseUrl || "") + qsTr(" · 已配置 ") + root.page.modelProviders.length + qsTr(" 个提供商"))
                                    : qsTr("集中管理 OpenAI、Anthropic、Google Gemini、DeepSeek、Ollama 及自定义兼容接口，并实时测试接口连通性与拉取模型目录")
                                color: themeManager.colors.muted
                                font.pixelSize: 12
                                wrapMode: Text.WordWrap
                                Layout.fillWidth: true
                            }
                        }
                        MipoButton {
                            variant: "primary"
                            iconName: "plus"
                            text: root.page.providerEditorOpen && root.page.editingProviderId.length === 0 ? qsTr("收起表单") : qsTr("新增提供商")
                            onClicked: {
                                if (root.page.providerEditorOpen && root.page.editingProviderId.length === 0) {
                                    root.page.providerEditorOpen = false;
                                } else {
                                    root.page.openNewProviderEditor(null);
                                }
                            }
                        }
                    }

                    Rectangle {
                        visible: root.page.providerNotice.length > 0
                        Layout.fillWidth: true
                        implicitHeight: noticeLabel.implicitHeight + 14
                        radius: 9
                        color: root.page.providerNoticeError ? themeManager.colors.dangerSurface : themeManager.colors.accentSurface
                        border.color: root.page.providerNoticeError ? themeManager.colors.dangerBorder : themeManager.colors.accentBorder
                        Label {
                            id: noticeLabel
                            anchors.fill: parent
                            anchors.margins: 8
                            text: root.page.providerNotice
                            color: root.page.providerNoticeError ? themeManager.colors.dangerText : themeManager.colors.accentText
                            font.pixelSize: 12
                            wrapMode: Text.WordWrap
                        }
                    }
                }
            }

            // Collapsible Add / Edit Provider Card
            MipoCard {
                visible: root.page.providerEditorOpen
                Layout.fillWidth: true
                implicitHeight: editorCol.implicitHeight + 36
                elevated: true
                accentBordered: true

                ColumnLayout {
                    id: editorCol
                    anchors.fill: parent
                    anchors.margins: 18
                    spacing: 12

                    RowLayout {
                        Layout.fillWidth: true
                        Label {
                            text: root.page.editingProviderId.length > 0 ? qsTr("编辑模型提供商") : qsTr("添加模型提供商")
                            color: themeManager.colors.accentText
                            font.pixelSize: 15
                            font.bold: true
                            Layout.fillWidth: true
                        }
                        MipoButton { flat: true; implicitHeight: 28; text: qsTr("取消"); onClicked: root.page.providerEditorOpen = false }
                    }

                    // Quick Presets when adding
                    ColumnLayout {
                        visible: root.page.editingProviderId.length === 0
                        Layout.fillWidth: true
                        spacing: 6
                        Label { text: qsTr("选择常用模板快速填充"); color: themeManager.colors.muted; font.pixelSize: 12 }
                        Flow {
                            Layout.fillWidth: true
                            spacing: 8
                            Repeater {
                                model: root.page.modelPresets
                                delegate: MipoButton {
                                    required property var modelData
                                    implicitHeight: 28
                                    leftPadding: 10; rightPadding: 10; topPadding: 3; bottomPadding: 3
                                    font.pixelSize: 12
                                    highlighted: root.page.providerPresetDraft === String(modelData.preset || "")
                                    text: String(modelData.name || "")
                                    onClicked: root.page.openNewProviderEditor(modelData)
                                }
                            }
                        }
                    }

                    GridLayout {
                        Layout.fillWidth: true
                        columns: modelsScroll.availableWidth >= 680 ? 2 : 1
                        columnSpacing: 14
                        rowSpacing: 10

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 4
                            Label { text: qsTr("提供商名称"); color: themeManager.colors.textSecondary; font.pixelSize: 12; font.weight: Font.Medium }
                            MipoTextField {
                                Layout.fillWidth: true
                                placeholderText: qsTr("例如 OpenAI / DeepSeek / Ollama")
                                text: root.page.providerNameDraft
                                onTextEdited: root.page.providerNameDraft = text
                            }
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 4
                            Label { text: qsTr("接口协议"); color: themeManager.colors.textSecondary; font.pixelSize: 12; font.weight: Font.Medium }
                            MipoComboBox {
                                Layout.fillWidth: true
                                textRole: "label"
                                model: [
                                    {label: qsTr("OpenAI 兼容 (/v1/models)"), value: "openai"},
                                    {label: "Anthropic Messages (/v1/models)", value: "anthropic"},
                                    {label: "Google Gemini (/v1beta/models)", value: "gemini"},
                                    {label: qsTr("Ollama 本机 API (/api/tags)"), value: "ollama"}
                                ]
                                currentIndex: root.page.protocolIndex(root.page.providerProtocolDraft)
                                onActivated: root.page.providerProtocolDraft = model[currentIndex].value
                            }
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 4
                            Label { text: qsTr("接口 Base URL"); color: themeManager.colors.textSecondary; font.pixelSize: 12; font.weight: Font.Medium }
                            MipoTextField {
                                Layout.fillWidth: true
                                placeholderText: "https://api.openai.com/v1"
                                text: root.page.providerBaseUrlDraft
                                onTextEdited: root.page.providerBaseUrlDraft = text
                            }
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 4
                            Label {
                                text: root.page.providerProtocolDraft === "ollama" ? qsTr("API Key（本机 Ollama 可留空）") : "API Key"
                                color: themeManager.colors.textSecondary
                                font.pixelSize: 12
                                font.weight: Font.Medium
                            }
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 8
                                MipoTextField {
                                    Layout.fillWidth: true
                                    echoMode: root.page.providerShowApiKey ? TextInput.Normal : TextInput.Password
                                    placeholderText: root.page.providerHasSavedKey ? qsTr("已保存密钥（留空保持不变）") : qsTr("输入 sk-... 或留空")
                                    text: root.page.providerApiKeyDraft
                                    onTextEdited: root.page.providerApiKeyDraft = text
                                }
                                MipoButton {
                                    implicitHeight: 36
                                    leftPadding: 10; rightPadding: 10
                                    text: root.page.providerShowApiKey ? qsTr("隐藏") : qsTr("显示")
                                    onClicked: root.page.providerShowApiKey = !root.page.providerShowApiKey
                                }
                            }
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 4
                            Label { text: qsTr("可用模型列表（逗号分隔，测试连接时也会自动发现）"); color: themeManager.colors.textSecondary; font.pixelSize: 12; font.weight: Font.Medium }
                            MipoTextField {
                                Layout.fillWidth: true
                                placeholderText: qsTr("例如 gpt-4.1, gpt-4.1-mini, o4-mini")
                                text: root.page.providerModelsDraft
                                onTextEdited: root.page.providerModelsDraft = text
                            }
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 4
                            Label { text: qsTr("默认首选模型"); color: themeManager.colors.textSecondary; font.pixelSize: 12; font.weight: Font.Medium }
                            MipoTextField {
                                Layout.fillWidth: true
                                placeholderText: qsTr("留空则使用模型列表第一项")
                                text: root.page.providerDefaultModelDraft
                                onTextEdited: root.page.providerDefaultModelDraft = text
                            }
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        Label {
                            Layout.fillWidth: true
                            text: qsTr("密钥仅保存在本机安全配置文件（权限仅当前用户可读），不会上传到其他设备。")
                            color: themeManager.colors.faint
                            font.pixelSize: 11
                            wrapMode: Text.WordWrap
                        }
                        MipoButton { text: qsTr("取消"); onClicked: root.page.providerEditorOpen = false }
                        MipoButton {
                            variant: "primary"
                            text: root.page.editingProviderId.length > 0 ? qsTr("保存修改") : qsTr("保存并添加")
                            onClicked: root.page.saveProviderDraft()
                        }
                    }
                }
            }

            // Empty State Onboarding Presets
            MipoCard {
                visible: root.page.modelProviders.length === 0 && !root.page.providerEditorOpen
                Layout.fillWidth: true
                implicitHeight: emptyProvCol.implicitHeight + 48
                ColumnLayout {
                    id: emptyProvCol
                    anchors.fill: parent
                    anchors.margins: 24
                    spacing: 14

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 12
                        Rectangle {
                            Layout.preferredWidth: 44; Layout.preferredHeight: 44; radius: 12
                            color: themeManager.colors.accentSurface
                            border.color: themeManager.colors.accentBorder
                            Icon { anchors.centerIn: parent; name: "layers"; size: 20; color: themeManager.colors.accent }
                        }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 3
                            Label { text: qsTr("选择一个模型提供商模板开始接入"); color: themeManager.colors.text; font.pixelSize: 16; font.bold: true }
                            Label { text: qsTr("支持配置多个云端或本机模型提供商，点击卡片即可快速填入地址并测试接口连通性。"); color: themeManager.colors.muted; font.pixelSize: 12; wrapMode: Text.WordWrap; Layout.fillWidth: true }
                        }
                    }

                    Flow {
                        Layout.fillWidth: true
                        spacing: 10
                        Repeater {
                            model: root.page.modelPresets
                            delegate: Rectangle {
                                id: presetTile
                                required property var modelData
                                width: Math.min(260, Math.max(210, (modelsScroll.availableWidth - 78) / 3))
                                height: presetTileCol.implicitHeight + 24
                                radius: 12
                                color: presetMouse.containsMouse ? themeManager.colors.hover : themeManager.colors.surfaceRaised
                                border.color: presetMouse.containsMouse ? themeManager.colors.accentBorder : themeManager.colors.border
                                border.width: 1

                                ColumnLayout {
                                    id: presetTileCol
                                    anchors.fill: parent
                                    anchors.margins: 12
                                    spacing: 4
                                    RowLayout {
                                        Layout.fillWidth: true
                                        Label { text: String(presetTile.modelData.name || ""); color: themeManager.colors.text; font.pixelSize: 13; font.bold: true; Layout.fillWidth: true }
                                        MipoBadge { text: presetTile.modelData.requiresApiKey ? "Key" : qsTr("本机"); tone: presetTile.modelData.requiresApiKey ? "neutral" : "info"; compact: true }
                                    }
                                    Label {
                                        text: String(presetTile.modelData.hint || "")
                                        color: themeManager.colors.muted
                                        font.pixelSize: 11
                                        wrapMode: Text.WordWrap
                                        Layout.fillWidth: true
                                    }
                                    Label {
                                        text: String(presetTile.modelData.baseUrl || "")
                                        color: themeManager.colors.faint
                                        font.pixelSize: 11
                                        elide: Text.ElideRight
                                        Layout.fillWidth: true
                                    }
                                }
                                MouseArea {
                                    id: presetMouse
                                    anchors.fill: parent
                                    hoverEnabled: true
                                    cursorShape: Qt.PointingHandCursor
                                    onClicked: root.page.openNewProviderEditor(presetTile.modelData)
                                }
                            }
                        }
                    }
                }
            }

            // Provider List
            Repeater {
                model: root.page.filteredModelProviders()
                delegate: MipoCard {
                    id: provCard
                    required property var modelData
                    Layout.fillWidth: true
                    implicitHeight: provCol.implicitHeight + 32
                    accentBordered: Boolean(modelData.isActive)

                    readonly property bool isTesting: root.page.testingProviderId === String(modelData.id || "")
                    readonly property var extraModels: root.page.extraDiscoveredModels(modelData)

                    ColumnLayout {
                        id: provCol
                        anchors.fill: parent
                        anchors.margins: 16
                        spacing: 10

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 10

                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 3
                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: 8
                                    Label {
                                        text: String(provCard.modelData.name || "")
                                        color: themeManager.colors.text
                                        font.pixelSize: 15
                                        font.bold: true
                                    }
                                    MipoBadge {
                                        text: root.page.protocolLabel(provCard.modelData.protocol)
                                        tone: "neutral"
                                        compact: true
                                    }
                                    MipoBadge {
                                        text: provCard.modelData.isActive ? qsTr("默认使用中") : (provCard.modelData.enabled ? qsTr("已启用") : qsTr("已停用"))
                                        tone: provCard.modelData.isActive ? "accent" : (provCard.modelData.enabled ? "success" : "neutral")
                                        compact: true
                                    }
                                    MipoBadge {
                                        visible: Boolean(provCard.modelData.lastTestedAt)
                                        text: provCard.modelData.lastTestOk
                                            ? (qsTr("连通 · ") + Number(provCard.modelData.lastLatencyMs || 0) + "ms")
                                            : qsTr("探测异常")
                                        tone: provCard.modelData.lastTestOk ? "info" : "danger"
                                        compact: true
                                    }
                                }
                                Label {
                                    text: String(provCard.modelData.baseUrl || "")
                                        + " · "
                                        + (provCard.modelData.hasApiKey
                                            ? (qsTr("密钥 ") + String(provCard.modelData.apiKeyMasked || "••••"))
                                            : (provCard.modelData.protocol === "ollama" ? qsTr("无需 API Key") : qsTr("未填写 API Key")))
                                    color: themeManager.colors.muted
                                    font.pixelSize: 12
                                    elide: Text.ElideRight
                                    Layout.fillWidth: true
                                }
                                Label {
                                    visible: Boolean(provCard.modelData.lastTestMessage)
                                    text: String(provCard.modelData.lastTestMessage || "")
                                    color: provCard.modelData.lastTestOk ? themeManager.colors.textSecondary : themeManager.colors.dangerText
                                    font.pixelSize: 11
                                    wrapMode: Text.WordWrap
                                    Layout.fillWidth: true
                                }
                            }

                            MipoSwitch {
                                checked: provCard.modelData.enabled !== false
                                onToggled: appRegistry.setModelProviderEnabled(provCard.modelData.id, checked)
                            }
                        }

                        // Models Pill Flow
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 6
                            Label {
                                text: qsTr("可用模型（点击模型设为当前默认模型）")
                                color: themeManager.colors.faint
                                font.pixelSize: 11
                            }
                            Flow {
                                Layout.fillWidth: true
                                spacing: 8
                                Repeater {
                                    model: root.page.toList(provCard.modelData.models)
                                    delegate: MipoButton {
                                        required property string modelData
                                        readonly property bool isCurrentDefault: provCard.modelData.isActive
                                            && root.page.activeModel
                                            && String(root.page.activeModel.model || "") === modelData
                                        implicitHeight: 28
                                        leftPadding: 10; rightPadding: 10; topPadding: 3; bottomPadding: 3
                                        font.pixelSize: 12
                                        cornerRadius: 8
                                        enabled: provCard.modelData.enabled !== false
                                        highlighted: isCurrentDefault
                                        text: (isCurrentDefault ? "✓ " : "") + modelData
                                        onClicked: {
                                            var res = appRegistry.setActiveModelSelection(provCard.modelData.id, modelData);
                                            if (res && res.ok) {
                                                root.page.providerNoticeError = false;
                                                root.page.providerNotice = qsTr("已切换默认模型为：") + provCard.modelData.name + " / " + modelData;
                                                root.page.operationCompleted(qsTr("默认模型已切换为 ") + modelData);
                                            } else if (res && res.message) {
                                                root.page.providerNoticeError = true;
                                                root.page.providerNotice = res.message;
                                            }
                                        }
                                    }
                                }
                                Label {
                                    visible: root.page.toList(provCard.modelData.models).length === 0
                                    text: qsTr("暂未填写模型，可点击「测试连接」自动拉取或「编辑」手动添加")
                                    color: themeManager.colors.faint
                                    font.pixelSize: 12
                                }
                            }
                        }

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 8

                            MipoButton {
                                loading: provCard.isTesting
                                enabled: !provCard.isTesting
                                implicitHeight: 30
                                text: provCard.isTesting ? qsTr("测试中…") : qsTr("测试连接并拉取模型")
                                onClicked: root.page.testProviderConnection(provCard.modelData)
                            }
                            MipoButton {
                                visible: provCard.extraModels.length > 0
                                implicitHeight: 30
                                text: qsTr("导入发现的 ") + provCard.extraModels.length + qsTr(" 个新模型")
                                onClicked: root.page.importDiscoveredModels(provCard.modelData)
                            }
                            Item { Layout.fillWidth: true }
                            MipoButton {
                                implicitHeight: 30
                                text: qsTr("编辑")
                                onClicked: root.page.openEditProviderEditor(provCard.modelData)
                            }
                            MipoButton {
                                variant: "danger"
                                implicitHeight: 30
                                text: qsTr("删除")
                                onClicked: {
                                    var delName = String(provCard.modelData.name || "");
                                    var res = appRegistry.deleteModelProvider(provCard.modelData.id);
                                    if (res && res.ok) {
                                        root.page.providerNoticeError = false;
                                        root.page.providerNotice = qsTr("已删除模型提供商「") + delName + "」。";
                                        root.page.operationCompleted(qsTr("已删除 ") + delName);
                                    }
                                }
                            }
                        }
                    }
                }
            }

            Label {
                visible: root.page.modelProviders.length > 0 && root.page.filteredModelProviders().length === 0
                Layout.fillWidth: true
                Layout.preferredHeight: 68
                horizontalAlignment: Text.AlignHCenter
                verticalAlignment: Text.AlignVCenter
                text: qsTr("没有匹配的模型提供商")
                color: themeManager.colors.faint
                font.pixelSize: 12
            }
        }
    }
}
