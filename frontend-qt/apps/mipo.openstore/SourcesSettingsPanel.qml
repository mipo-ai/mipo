import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

ScrollView {
    id: pane
    required property var rootWin
    required property var colors
    contentWidth: availableWidth
    clip: true

    property string mirrorMode: String(rootWin.mirrorConfig.mode || "direct")
    property string customPrefix: String(rootWin.mirrorConfig.customPrefix || "")
    property string platformOverride: String(rootWin.platformOverride || "")
    property bool includePrereleases: Boolean(rootWin.includePrereleases)

    property string newForgeName: ""
    property string newForgeKind: "forgejo"
    property string newForgeBaseUrl: ""
    property string newForgeToken: ""

    ColumnLayout {
        width: pane.availableWidth
        spacing: 14

        // 1. Download Mirror & Architecture Settings
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: setCol.implicitHeight + 24
            radius: 12
            color: colors.card
            border.width: 1
            border.color: colors.border

            ColumnLayout {
                id: setCol
                anchors.fill: parent
                anchors.margins: 12
                spacing: 10

                Text { text: qsTr("多源下载加速与平台匹配偏好"); color: colors.text; font.pixelSize: 15; font.weight: Font.Bold }
                Text {
                    text: qsTr("当加速镜像临时不可用或超时时，将自动无缝回退官方直连地址并继续校验文件哈希。")
                    color: colors.muted
                    font.pixelSize: 12
                    wrapMode: Text.WordWrap
                    Layout.fillWidth: true
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8
                    Text { text: qsTr("下载镜像模式："); color: colors.text; font.pixelSize: 13 }
                    ComboBox {
                        model: [
                            { val: "direct", label: qsTr("官方直连 / 自动继承系统代理") },
                            { val: "cn", label: qsTr("中国大陆加速镜像（失败自动回退直连）") },
                            { val: "custom", label: qsTr("自定义镜像前缀") }
                        ]
                        textRole: "label"
                        valueRole: "val"
                        currentIndex: pane.mirrorMode === "cn" ? 1 : (pane.mirrorMode === "custom" ? 2 : 0)
                        onActivated: pane.mirrorMode = currentValue
                    }
                }

                TextField {
                    visible: pane.mirrorMode === "custom"
                    Layout.fillWidth: true
                    placeholderText: qsTr("自定义加速前缀 URL")
                    text: pane.customPrefix
                    onTextChanged: pane.customPrefix = text
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8
                    Text { text: qsTr("目标架构覆盖："); color: colors.text; font.pixelSize: 13 }
                    ComboBox {
                        model: ["", "macos-arm64", "macos-x64", "windows-x64", "linux-x64", "linux-arm64", "android"]
                        currentIndex: Math.max(0, model.indexOf(pane.platformOverride))
                        onActivated: pane.platformOverride = currentText
                    }
                    CheckBox {
                        text: qsTr("显示预发布版本（Pre-release）")
                        checked: pane.includePrereleases
                        onToggled: pane.includePrereleases = checked
                    }
                }

                Button {
                    text: qsTr("保存源与镜像设置")
                    onClicked: rootWin.saveSettings({
                        mirror: { mode: pane.mirrorMode, customPrefix: pane.customPrefix.trim(), useSystemProxy: true },
                        platformOverride: pane.platformOverride,
                        includePrereleases: pane.includePrereleases
                    })
                }
            }
        }

        // 2. Multi-Forge Sources & Optional API Tokens (avoids 60 req/hr 403 limit)
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: forgeCol.implicitHeight + 24
            radius: 12
            color: colors.card
            border.width: 1
            border.color: colors.border

            ColumnLayout {
                id: forgeCol
                anchors.fill: parent
                anchors.margins: 12
                spacing: 10

                Text { text: qsTr("代码托管平台与 API 访问令牌"); color: colors.text; font.pixelSize: 15; font.weight: Font.Bold }
                Text {
                    text: qsTr("未配置令牌时可匿名浏览（受平台每小时约 60 次限流影响）。可选填写个人只读 Token，仅加密保存在本机商店状态中用于避免 403 限流。")
                    color: colors.muted
                    font.pixelSize: 12
                    wrapMode: Text.WordWrap
                    Layout.fillWidth: true
                }

                Repeater {
                    model: rootWin.forges
                    delegate: Rectangle {
                        required property var modelData
                        property string draftToken: ""
                        Layout.fillWidth: true
                        implicitHeight: fgRow.implicitHeight + 16
                        radius: 8
                        color: colors.cardAlt
                        border.width: 1
                        border.color: colors.border

                        ColumnLayout {
                            id: fgRow
                            anchors.fill: parent
                            anchors.margins: 8
                            spacing: 6

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 8
                                CheckBox {
                                    checked: Boolean(modelData.enabled !== false)
                                    onToggled: rootWin.updateForgeEnabled(String(modelData.id || ""), checked)
                                }
                                Text {
                                    text: String(modelData.name || modelData.id) + " (" + String(modelData.kind || "") + ")"
                                    color: colors.text
                                    font.pixelSize: 13
                                    font.weight: Font.DemiBold
                                }
                                Text {
                                    visible: Boolean(modelData.hasToken)
                                    text: qsTr("已配置令牌")
                                    color: colors.success
                                    font.pixelSize: 11
                                }
                                Text {
                                    Layout.fillWidth: true
                                    text: String(modelData.baseUrl || "")
                                    color: colors.muted
                                    font.pixelSize: 11
                                    elide: Text.ElideMiddle
                                }
                                Button {
                                    visible: modelData.id !== "github" && modelData.id !== "codeberg" && modelData.id !== "gitee"
                                    text: qsTr("移除")
                                    onClicked: rootWin.removeForge(String(modelData.id || ""))
                                }
                            }

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 8
                                TextField {
                                    Layout.fillWidth: true
                                    echoMode: TextInput.Password
                                    placeholderText: modelData.hasToken
                                        ? qsTr("输入新 Token 替换（留空点击清除可移除现有令牌）")
                                        : qsTr("可选：粘贴只读 API Token 解除限流")
                                    text: draftToken
                                    onTextChanged: draftToken = text
                                }
                                Button {
                                    text: draftToken.trim().length > 0 ? qsTr("保存令牌") : (modelData.hasToken ? qsTr("清除令牌") : qsTr("保存令牌"))
                                    enabled: draftToken.trim().length > 0 || Boolean(modelData.hasToken)
                                    onClicked: {
                                        rootWin.setForgeToken(String(modelData.id || ""), draftToken.trim());
                                        draftToken = "";
                                    }
                                }
                            }
                        }
                    }
                }

                // Add Custom Forgejo / Gitea Instance
                Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: addFgCol.implicitHeight + 16
                    radius: 8
                    color: colors.cardAlt
                    border.width: 1
                    border.color: colors.border

                    ColumnLayout {
                        id: addFgCol
                        anchors.fill: parent
                        anchors.margins: 8
                        spacing: 8

                        Text { text: qsTr("添加自定义自建 Forgejo / Gitea 仓库源"); color: colors.text; font.pixelSize: 13; font.weight: Font.DemiBold }

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 8
                            ComboBox {
                                model: ["forgejo", "gitea", "gitee", "github"]
                                onActivated: pane.newForgeKind = currentText
                            }
                            TextField {
                                Layout.preferredWidth: 160
                                placeholderText: qsTr("显示名称（如 团队 Git）")
                                text: pane.newForgeName
                                onTextChanged: pane.newForgeName = text
                            }
                            TextField {
                                Layout.fillWidth: true
                                placeholderText: qsTr("API 根地址（如 https://git.example.org/api/v1）")
                                text: pane.newForgeBaseUrl
                                onTextChanged: pane.newForgeBaseUrl = text
                            }
                        }

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 8
                            TextField {
                                Layout.fillWidth: true
                                echoMode: TextInput.Password
                                placeholderText: qsTr("可选 API Token")
                                text: pane.newForgeToken
                                onTextChanged: pane.newForgeToken = text
                            }
                            Button {
                                text: qsTr("+ 添加仓库源")
                                enabled: pane.newForgeBaseUrl.trim().length > 0
                                onClicked: {
                                    rootWin.addForge({
                                        name: pane.newForgeName.trim(),
                                        kind: pane.newForgeKind,
                                        baseUrl: pane.newForgeBaseUrl.trim(),
                                        apiToken: pane.newForgeToken.trim(),
                                        enabled: true
                                    });
                                    pane.newForgeName = "";
                                    pane.newForgeBaseUrl = "";
                                    pane.newForgeToken = "";
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
