import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Item {
    id: tab
    required property var page

    function caps() {
        return page.intelCapabilities() || ({});
    }
    function activeProv() {
        return caps().activeProvider || ({});
    }
    function isProActive() {
        return activeProv().tier === "pro";
    }

    ScrollView {
        id: engScroll
        anchors.fill: parent
        clip: true
        contentWidth: availableWidth

        ColumnLayout {
            width: engScroll.availableWidth
            spacing: 14

            MipoCard {
                Layout.fillWidth: true
                implicitHeight: engHdr.implicitHeight + 28
                elevated: true
                radius: 14
                ColumnLayout {
                    id: engHdr
                    anchors.fill: parent
                    anchors.margins: 14
                    spacing: 8
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        Label {
                            text: qsTr("Memory Intelligence 引擎与授权状态")
                            color: themeManager.colors.text
                            font.pixelSize: 15
                            font.bold: true
                            Layout.fillWidth: true
                        }
                        MipoBadge {
                            text: caps().protocolCompatible === true
                                ? qsTr("协议兼容：mipo.memory.intel.v1")
                                : qsTr("协议版本未握手")
                            tone: caps().protocolCompatible === true ? "success" : "warning"
                            compact: true
                        }
                        MipoButton {
                            implicitHeight: 30
                            text: qsTr("刷新引擎状态")
                            onClicked: page.hostRequested("memory.intel.capabilities", {})
                        }
                        MipoButton {
                            variant: "primary"
                            implicitHeight: 30
                            text: qsTr("前往授权管理")
                            onClicked: page.routeRequested("settings.license")
                        }
                    }
                    Label {
                        text: qsTr("基础记忆免费长期使用；启用高级记忆智能后，可自动整理重复记忆、识别冲突并优化召回，异常时自动平稳回退基础模式。")
                        color: themeManager.colors.muted
                        font.pixelSize: 12
                        wrapMode: Text.WordWrap
                        Layout.fillWidth: true
                    }
                }
            }

            Rectangle {
                visible: Boolean(caps().fallbackActive && caps().fallbackReason)
                Layout.fillWidth: true
                implicitHeight: fbCol.implicitHeight + 20
                radius: 12
                color: themeManager.colors.warningSurface
                border.color: themeManager.colors.warningBorder
                ColumnLayout {
                    id: fbCol
                    anchors.fill: parent
                    anchors.margins: 10
                    spacing: 4
                    Label {
                        text: qsTr("自动回退说明：当前使用开源 Basic 引擎运行，原因：") + String(caps().fallbackReason || "")
                        color: themeManager.colors.warning
                        font.pixelSize: 12
                        wrapMode: Text.WordWrap
                        Layout.fillWidth: true
                    }
                }
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 12

                MipoCard {
                    Layout.fillWidth: true
                    implicitHeight: bCardCol.implicitHeight + 28
                    elevated: true
                    radius: 14
                    ColumnLayout {
                        id: bCardCol
                        anchors.fill: parent
                        anchors.margins: 14
                        spacing: 8
                        RowLayout {
                            Layout.fillWidth: true
                            MipoBadge { text: qsTr("开源基础引擎（Basic Engine）"); tone: "info"; dot: true }
                            Item { Layout.fillWidth: true }
                            MipoBadge {
                                text: !tab.isProActive() ? qsTr("当前激活") : qsTr("随时可用兜底")
                                tone: !tab.isProActive() ? "success" : "neutral"
                                compact: true
                            }
                        }
                        Label {
                            text: qsTr("提供 SQLite FTS5 BM25 检索、无限本地存储、MCP 与 14 款官方子应用，无需登录或联网即可永久免费使用。")
                            color: themeManager.colors.textSecondary
                            font.pixelSize: 12
                            wrapMode: Text.WordWrap
                            Layout.fillWidth: true
                        }
                        Label {
                            text: qsTr("Provider ID：mipo.basic · 协议：mipo.memory.intel.v1")
                            color: themeManager.colors.muted
                            font.pixelSize: 11
                            Layout.fillWidth: true
                        }
                    }
                }

                MipoCard {
                    Layout.fillWidth: true
                    implicitHeight: pCardCol.implicitHeight + 28
                    elevated: true
                    radius: 14
                    ColumnLayout {
                        id: pCardCol
                        anchors.fill: parent
                        anchors.margins: 14
                        spacing: 8
                        RowLayout {
                            Layout.fillWidth: true
                            MipoBadge { text: qsTr("商业记忆智能（Pro Engine）"); tone: "purple"; dot: true }
                            Item { Layout.fillWidth: true }
                            MipoBadge {
                                text: tab.isProActive() ? qsTr("已激活") : (caps().proEntitled ? qsTr("已授权待加载") : qsTr("未启用商业授权"))
                                tone: tab.isProActive() ? "success" : "warning"
                                compact: true
                            }
                        }
                        Label {
                            text: qsTr("包含跨语言语义合并聚类、多维时序与来源可信度冲突治理、BM25F + 图谱扩展 + Token 预算自适应召回。")
                            color: themeManager.colors.textSecondary
                            font.pixelSize: 12
                            wrapMode: Text.WordWrap
                            Layout.fillWidth: true
                        }
                        Label {
                            text: qsTr("二进制组件：") + (caps().proBinaryAvailable ? (String(caps().proBinaryName || "mipo-memory-pro") + qsTr("（就绪）")) : qsTr("未检测到侧边进程"))
                                + " · " + (caps().manifestVerified ? qsTr("签名清单已验证") : qsTr("开发/未启用清单签名模式"))
                            color: themeManager.colors.muted
                            font.pixelSize: 11
                            wrapMode: Text.WordWrap
                            Layout.fillWidth: true
                        }
                        Label {
                            text: qsTr("授权兼容：已签发的 mipo.pro.perpetual 永久授权与核心贡献者授权自动解锁，无订阅制、支持纯离线校验，卸载 Pro 后全部开放格式记忆仍可正常读写导出。")
                            color: themeManager.colors.faint
                            font.pixelSize: 11
                            wrapMode: Text.WordWrap
                            Layout.fillWidth: true
                        }
                    }
                }
            }
        }
    }
}
