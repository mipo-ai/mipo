import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

ScrollView {
    id: appsScroll
    required property var ctx

    visible: appsScroll.ctx.activeNavIndex === 0
    Layout.fillWidth: true
    Layout.fillHeight: true
    clip: true
    contentWidth: availableWidth
    ScrollBar.horizontal.policy: ScrollBar.AlwaysOff

    Item {
        width: appsScroll.availableWidth
        implicitHeight: appsCol.implicitHeight + 36

        ColumnLayout {
            id: appsCol
            width: Math.min(parent.width - 36, 980)
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.top: parent.top
            anchors.topMargin: 16
            spacing: 12

            // Row 1: Compact Local Proxy & Presets Bar
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: quickBarGrid.implicitHeight + 20
                radius: 12
                color: appsScroll.ctx.cCard
                border.color: appsScroll.ctx.cBorder
                border.width: 1

                GridLayout {
                    id: quickBarGrid
                    anchors.fill: parent
                    anchors.leftMargin: 14
                    anchors.rightMargin: 14
                    anchors.topMargin: 10
                    anchors.bottomMargin: 10
                    columns: appsCol.width < 760 ? 1 : 2
                    columnSpacing: 12
                    rowSpacing: 8

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        Rectangle {
                            width: 8; height: 8; radius: 4
                            color: appsScroll.ctx.localProxyDetected ? appsScroll.ctx.cSuccess : appsScroll.ctx.cWarning
                        }
                        Label { text: qsTr("调试代理"); color: appsScroll.ctx.cText; font.pixelSize: 12; font.bold: true }
                        DevProxyInput {
                            id: quickHostInput
                            ctx: appsScroll.ctx
                            Layout.preferredWidth: 112
                            implicitHeight: 28
                            clearable: false
                            enabled: !appsScroll.ctx.proxyLocked
                            text: appsScroll.ctx.proxyHost
                            onEditingFinished: appsScroll.ctx.applyProxyHostPort(text, quickPortInput.text, false)
                            onAccepted: appsScroll.ctx.applyProxyHostPort(text, quickPortInput.text, true)
                        }
                        Label { text: ":"; color: appsScroll.ctx.cMuted; font.bold: true }
                        DevProxyInput {
                            id: quickPortInput
                            ctx: appsScroll.ctx
                            Layout.preferredWidth: 66
                            implicitHeight: 28
                            clearable: false
                            enabled: !appsScroll.ctx.proxyLocked
                            text: String(appsScroll.ctx.proxyPort)
                            onEditingFinished: appsScroll.ctx.applyProxyHostPort(quickHostInput.text, text, false)
                            onAccepted: appsScroll.ctx.applyProxyHostPort(quickHostInput.text, text, true)
                        }
                        Connections {
                            target: appsScroll.ctx
                            function onProxyHostChanged() {
                                if (quickHostInput.text !== appsScroll.ctx.proxyHost) quickHostInput.text = appsScroll.ctx.proxyHost;
                            }
                            function onProxyPortChanged() {
                                var nextPort = String(appsScroll.ctx.proxyPort);
                                if (quickPortInput.text !== nextPort) quickPortInput.text = nextPort;
                            }
                        }
                        DevProxyButton {
                            ctx: appsScroll.ctx
                            text: appsScroll.ctx.proxyScanning ? qsTr("检测中…") : qsTr("探测")
                            compact: true
                            enabled: !appsScroll.ctx.proxyScanning
                            onClicked: appsScroll.ctx.autoDetectAndFillProxy()
                        }
                        DevProxyButton {
                            ctx: appsScroll.ctx
                            text: qsTr("检测连通")
                            compact: true
                            enabled: !appsScroll.ctx.proxyScanning
                            onClicked: appsScroll.ctx.testLocalProxyStatus(false)
                        }
                    }

                    RowLayout {
                        Layout.alignment: appsCol.width < 760 ? Qt.AlignLeft : Qt.AlignRight
                        spacing: 6
                        Label { text: qsTr("快捷选择:"); color: appsScroll.ctx.cMuted; font.pixelSize: 11 }
                        Repeater {
                            model: [
                                { preset: "ide", label: "IDE" },
                                { preset: "dev_all", label: qsTr("开发全套") },
                                { preset: "browser", label: qsTr("浏览器") }
                            ]
                            delegate: DevProxyButton {
                                required property var modelData
                                ctx: appsScroll.ctx
                                compact: true
                                activeState: appsScroll.ctx.activePreset === modelData.preset
                                text: modelData.label
                                onClicked: appsScroll.ctx.selectAppsByPreset(modelData.preset)
                            }
                        }
                        DevProxyButton { ctx: appsScroll.ctx; text: qsTr("导出脚本"); compact: true; onClicked: appsScroll.ctx.exportBatchProxyScript() }
                    }
                }
            }

            // Row 1.5: Detected Local Proxy Ports Strip
            Flow {
                visible: appsScroll.ctx.detectedOpenPorts.length > 0
                Layout.fillWidth: true
                spacing: 6
                Label { text: qsTr("检测到运行中代理："); color: appsScroll.ctx.cTextSec; font.pixelSize: 11; height: 26; verticalAlignment: Text.AlignVCenter }
                Repeater {
                    model: appsScroll.ctx.detectedOpenPorts
                    delegate: DevProxyButton {
                        id: appPortPill
                        required property var modelData
                        ctx: appsScroll.ctx; compact: true
                        activeState: Number(appPortPill.modelData.port) === Number(appsScroll.ctx.proxyPort)
                        text: (appPortPill.modelData.isSystemProxy ? "★ " : "") + (appPortPill.modelData.label || (qsTr("代理 :") + appPortPill.modelData.port)) + " · " + appPortPill.modelData.latencyMs + "ms"
                        onClicked: appsScroll.ctx.applyDetectedPort(Number(appPortPill.modelData.port), appPortPill.modelData.host)
                    }
                }
            }

            // Row 2: Search + Actions
            RowLayout {
                Layout.fillWidth: true
                spacing: 8

                DevProxyInput {
                    ctx: appsScroll.ctx
                    Layout.fillWidth: true
                    Layout.minimumWidth: 150
                    Layout.maximumWidth: 280
                    implicitHeight: 32
                    placeholderText: qsTr("搜索应用名称或进程…")
                    text: appsScroll.ctx.appSearchQuery
                    onTextChanged: appsScroll.ctx.appSearchQuery = text
                }

                Item { Layout.fillWidth: true }

                DevProxyButton { ctx: appsScroll.ctx; text: qsTr("全选"); compact: true; onClicked: appsScroll.ctx.selectAppsByPreset("all") }
                DevProxyButton { ctx: appsScroll.ctx; text: qsTr("清空"); compact: true; onClicked: appsScroll.ctx.selectAppsByPreset("none") }
                DevProxyButton {
                    ctx: appsScroll.ctx
                    text: appsScroll.ctx.showCustomAppBar ? qsTr("收起") : qsTr("+ 添加")
                    compact: true
                    activeState: appsScroll.ctx.showCustomAppBar
                    onClicked: appsScroll.ctx.showCustomAppBar = !appsScroll.ctx.showCustomAppBar
                }
                DevProxyButton {
                    ctx: appsScroll.ctx
                    text: "↻"
                    compact: true
                    onClicked: {
                        appsScroll.ctx.refreshLocalSystemApps();
                        appsScroll.ctx.showToast(qsTr("已刷新本机应用列表"));
                    }
                }
            }

            Flow {
                Layout.fillWidth: true
                spacing: 6
                Repeater {
                    model: [
                        { id: "all", label: qsTr("全部") },
                        { id: "ide", label: qsTr("代码 IDE") },
                        { id: "api_dev", label: qsTr("终端与接口") },
                        { id: "browser", label: qsTr("浏览器") },
                        { id: "desktop_app", label: qsTr("桌面客户端") },
                        { id: "general", label: qsTr("其他") }
                    ]
                    delegate: DevProxyButton {
                        id: catBtn
                        required property var modelData
                        readonly property int cnt: appsScroll.ctx.categoryAppCount(catBtn.modelData.id)
                        ctx: appsScroll.ctx
                        visible: catBtn.modelData.id === "all" || catBtn.cnt > 0
                        compact: true
                        activeState: appsScroll.ctx.appCategoryFilter === catBtn.modelData.id
                        text: catBtn.modelData.label + " (" + catBtn.cnt + ")"
                        onClicked: appsScroll.ctx.appCategoryFilter = catBtn.modelData.id
                    }
                }
            }

            // Collapsible Custom App Bar
            Rectangle {
                visible: appsScroll.ctx.showCustomAppBar
                Layout.fillWidth: true
                Layout.preferredHeight: 46
                radius: 10
                color: appsScroll.ctx.cCard
                border.color: appsScroll.ctx.cAccent
                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 12
                    anchors.rightMargin: 12
                    spacing: 8
                    DevProxyInput {
                        ctx: appsScroll.ctx
                        Layout.preferredWidth: 150
                        placeholderText: qsTr("应用名称")
                        text: appsScroll.ctx.customAppNameInput
                        onTextChanged: appsScroll.ctx.customAppNameInput = text
                    }
                    DevProxyInput {
                        ctx: appsScroll.ctx
                        Layout.fillWidth: true
                        placeholderText: qsTr("可执行文件或 .app 路径")
                        text: appsScroll.ctx.customAppPathInput
                        onTextChanged: appsScroll.ctx.customAppPathInput = text
                    }
                    DevProxyButton { ctx: appsScroll.ctx; text: qsTr("加入"); variant: "primary"; compact: true; onClicked: appsScroll.ctx.addCustomLocalApp() }
                }
            }

            // Application List
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 6

                Rectangle {
                    visible: appsScroll.ctx.filteredLocalApps().length === 0
                    Layout.fillWidth: true
                    Layout.preferredHeight: 84
                    radius: 12
                    color: appsScroll.ctx.cCard
                    border.color: appsScroll.ctx.cBorder
                    RowLayout {
                        anchors.centerIn: parent
                        spacing: 12
                        Label {
                            text: appsScroll.ctx.appsScanning
                                ? qsTr("正在扫描本机已安装应用…")
                                : qsTr("没有匹配的应用")
                            color: appsScroll.ctx.cTextSec
                            font.pixelSize: 13
                        }
                        DevProxyButton {
                            visible: !appsScroll.ctx.appsScanning && (appsScroll.ctx.appSearchQuery.length > 0 || appsScroll.ctx.appCategoryFilter !== "all")
                            ctx: appsScroll.ctx
                            text: qsTr("重置筛选")
                            compact: true
                            onClicked: { appsScroll.ctx.appSearchQuery = ""; appsScroll.ctx.appCategoryFilter = "all"; }
                        }
                        DevProxyButton {
                            visible: !appsScroll.ctx.appsScanning
                            ctx: appsScroll.ctx
                            text: qsTr("重新扫描")
                            compact: true
                            onClicked: appsScroll.ctx.refreshLocalSystemApps()
                        }
                    }
                }

                Repeater {
                    model: appsScroll.ctx.filteredLocalApps()
                    delegate: Rectangle {
                        id: appItemCard
                        required property var modelData
                        Layout.fillWidth: true
                        Layout.preferredHeight: 54
                        radius: 11
                        color: appItemCard.modelData.selected ? appsScroll.ctx.cCardSelected : (cardHover.hovered ? appsScroll.ctx.cHover : appsScroll.ctx.cCard)
                        border.width: 1
                        border.color: appItemCard.modelData.selected
                            ? Qt.rgba(appsScroll.ctx.cAccent.r, appsScroll.ctx.cAccent.g, appsScroll.ctx.cAccent.b, appsScroll.ctx.isDark ? 0.55 : 0.36)
                            : (cardHover.hovered ? appsScroll.ctx.cBorderStrong : appsScroll.ctx.cBorder)
                        HoverHandler { id: cardHover }

                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: 12
                            anchors.rightMargin: 12
                            spacing: 10

                            DevProxyCheck {
                                ctx: appsScroll.ctx
                                checked: appItemCard.modelData.selected
                                onToggled: function(val) { appsScroll.ctx.updateLocalAppField(appItemCard.modelData.id, "selected", val); }
                            }

                            Rectangle {
                                id: monogramTile
                                readonly property color tileCol: appsScroll.ctx.appTileColor(appItemCard.modelData)
                                Layout.preferredWidth: 32; Layout.preferredHeight: 32; radius: 8
                                color: Qt.rgba(monogramTile.tileCol.r, monogramTile.tileCol.g, monogramTile.tileCol.b, appsScroll.ctx.isDark ? 0.22 : 0.12)
                                border.width: 1
                                border.color: Qt.rgba(monogramTile.tileCol.r, monogramTile.tileCol.g, monogramTile.tileCol.b, 0.38)
                                Label { anchors.centerIn: parent; text: appsScroll.ctx.appMonogram(appItemCard.modelData); color: monogramTile.tileCol; font.pixelSize: 12; font.bold: true }
                            }

                            ColumnLayout {
                                Layout.fillWidth: true
                                Layout.minimumWidth: 0
                                spacing: 1
                                RowLayout {
                                    spacing: 6
                                    Label {
                                        text: appItemCard.modelData.name
                                        color: appsScroll.ctx.cText; font.pixelSize: 13; font.bold: true
                                        elide: Text.ElideRight; Layout.maximumWidth: 260
                                    }
                                    Rectangle {
                                        visible: Boolean(appItemCard.modelData.running)
                                        width: 6; height: 6; radius: 3
                                        color: appsScroll.ctx.cSuccess
                                    }
                                    Label {
                                        visible: Boolean(appItemCard.modelData.running)
                                        text: qsTr("运行中")
                                        color: appsScroll.ctx.cSuccess; font.pixelSize: 11
                                    }
                                    DevProxyBadge {
                                        ctx: appsScroll.ctx
                                        visible: Boolean(appItemCard.modelData.isCustom)
                                        text: qsTr("自定义"); tone: "cyan"
                                    }
                                }
                                Label {
                                    text: appItemCard.modelData.categoryLabel || appItemCard.modelData.processName || ""
                                    color: appsScroll.ctx.cMuted; font.pixelSize: 11; elide: Text.ElideRight
                                    Layout.fillWidth: true
                                }
                            }

                            DevProxyCyclePill {
                                ctx: appsScroll.ctx
                                options: [qsTr("开发增强"), qsTr("标准代理"), qsTr("直连")]
                                values: ["dev_enhanced", "proxy", "direct"]
                                currentValue: appItemCard.modelData.mode || "dev_enhanced"
                                tone: appItemCard.modelData.mode === "direct" ? "neutral" : "accent"
                                onSelected: function(val) { appsScroll.ctx.updateLocalAppField(appItemCard.modelData.id, "mode", val); }
                            }

                            DevProxyButton {
                                ctx: appsScroll.ctx
                                visible: Boolean(appItemCard.modelData.isCustom)
                                text: qsTr("移除"); variant: "danger"; compact: true
                                onClicked: appsScroll.ctx.removeCustomLocalApp(appItemCard.modelData.id)
                            }

                            DevProxyButton {
                                ctx: appsScroll.ctx
                                text: appItemCard.modelData.mode === "direct" ? qsTr("直连") : (appItemCard.modelData.running && appsScroll.ctx.restartRunningOnInject ? qsTr("重启注入") : qsTr("启动"))
                                variant: appItemCard.modelData.selected ? "primary" : "default"
                                compact: true
                                onClicked: appsScroll.ctx.launchSingleAppWithProxy(appItemCard.modelData)
                            }
                        }
                    }
                }
            }
        }
    }
}
