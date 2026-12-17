import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "DevStackHelpers.js" as Helpers

ColumnLayout {
    id: pane
    required property var rootWin
    required property var colors
    spacing: 12

    property int subTab: 0 // 0: Ports, 1: Hosts, 2: SSL CA, 3: Local UDP DNS
    property bool showAllPorts: false
    property string newHostDomain: ""
    property string newHostIp: "127.0.0.1"
    property var hostsDiffPreview: []
    property string dnsListenAddr: String(rootWin.dnsConfig.listenAddr || "127.0.0.1")
    property string dnsPortStr: String(rootWin.dnsConfig.port || 5353)
    property string dnsTargetIp: String(rootWin.dnsConfig.targetIp || "127.0.0.1")
    property string dnsSuffixesStr: Helpers.toList(rootWin.dnsConfig.wildcardSuffixes).join(", ")
    property string dnsUpstream: String(rootWin.dnsConfig.upstream || "1.1.1.1:53")

    RowLayout {
        Layout.fillWidth: true
        spacing: 8
        Repeater {
            model: [
                { idx: 0, label: qsTr("端口占用诊断与清理") },
                { idx: 1, label: qsTr("受管 Hosts 编辑器") },
                { idx: 2, label: qsTr("本地根 CA 与 HTTPS 证书") },
                { idx: 3, label: qsTr("本地 UDP DNS 解析") }
            ]
            delegate: Rectangle {
                required property var modelData
                readonly property bool sel: pane.subTab === modelData.idx
                height: 32
                width: stTxt.implicitWidth + 24
                radius: 8
                color: sel ? colors.accent : colors.card
                border.width: 1
                border.color: sel ? colors.accent : colors.border
                Text { id: stTxt; anchors.centerIn: parent; text: modelData.label; color: sel ? "#FFFFFF" : colors.text; font.pixelSize: 12 }
                MouseArea {
                    anchors.fill: parent
                    cursorShape: Qt.PointingHandCursor
                    onClicked: pane.subTab = modelData.idx
                }
            }
        }
        Item { Layout.fillWidth: true }
    }

    // ---- 0: Ports Inspector ----
    ColumnLayout {
        visible: pane.subTab === 0
        Layout.fillWidth: true
        Layout.fillHeight: true
        spacing: 10

        RowLayout {
            Layout.fillWidth: true
            Text { text: qsTr("仅展示开发监听端口或全机监听端口，系统核心进程与 MIPO 自身受防误杀保护"); color: colors.muted; font.pixelSize: 12; Layout.fillWidth: true }
            CheckBox {
                text: qsTr("显示全机全部端口")
                checked: pane.showAllPorts
                onToggled: {
                    pane.showAllPorts = checked;
                    rootWin.refreshPorts(checked);
                }
            }
            Button { text: qsTr("立即扫描"); onClicked: rootWin.refreshPorts(pane.showAllPorts) }
        }

        ScrollView {
            id: portsScroll
            Layout.fillWidth: true
            Layout.fillHeight: true
            contentWidth: availableWidth
            clip: true
            ColumnLayout {
                width: portsScroll.availableWidth
                spacing: 6
                Repeater {
                    model: rootWin.ports
                    delegate: Rectangle {
                        required property var modelData
                        Layout.fillWidth: true
                        height: 44
                        radius: 8
                        color: colors.card
                        border.width: 1
                        border.color: colors.border
                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: 12
                            anchors.rightMargin: 12
                            spacing: 12
                            Text { text: ":" + String(modelData.port || 0); color: colors.accent; font.pixelSize: 13; font.weight: Font.Bold; Layout.preferredWidth: 70 }
                            Text { text: "PID " + String(modelData.pid || 0); color: colors.muted; font.pixelSize: 12; Layout.preferredWidth: 90 }
                            Text { text: String(modelData.processName || qsTr("未知进程")); color: colors.text; font.pixelSize: 13; Layout.preferredWidth: 160; elide: Text.ElideRight }
                            Text { text: String(modelData.listenAddr || ""); color: colors.muted; font.pixelSize: 12; Layout.fillWidth: true; elide: Text.ElideMiddle }
                            Text {
                                visible: String(modelData.protectedReason || "").length > 0
                                text: qsTr("受保护")
                                color: colors.warning
                                font.pixelSize: 11
                            }
                            Button {
                                text: qsTr("释放端口")
                                enabled: String(modelData.protectedReason || "").length === 0
                                onClicked: rootWin.killPortProcess(modelData.pid, modelData.processName)
                            }
                        }
                    }
                }
            }
        }
    }

    // ---- 1: Managed Hosts Editor ----
    ColumnLayout {
        visible: pane.subTab === 1
        Layout.fillWidth: true
        Layout.fillHeight: true
        spacing: 10

        RowLayout {
            Layout.fillWidth: true
            spacing: 8
            Text { text: qsTr("目标文件：") + String(rootWin.hostsState.hostsPath || ""); color: colors.muted; font.pixelSize: 12; Layout.fillWidth: true }
            Button {
                text: qsTr("预览变更 Diff")
                onClicked: {
                    var res = rootWin.bridge.previewHostsDiff();
                    if (res && res.ok) pane.hostsDiffPreview = Helpers.toList(res.diff);
                }
            }
            Button {
                text: qsTr("写入系统 Hosts（按需授权）")
                onClicked: rootWin.applyHosts()
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: 8
            TextField { Layout.preferredWidth: 150; placeholderText: "127.0.0.1"; text: pane.newHostIp; onTextChanged: pane.newHostIp = text }
            TextField { Layout.fillWidth: true; placeholderText: qsTr("添加域名映射（如 api.dev.test）"); text: pane.newHostDomain; onTextChanged: pane.newHostDomain = text }
            Button {
                text: qsTr("+ 添加条目")
                onClicked: {
                    if (!pane.newHostDomain.trim()) return;
                    rootWin.addCustomHostsEntry(pane.newHostIp.trim(), pane.newHostDomain.trim());
                    pane.newHostDomain = "";
                }
            }
        }

        Rectangle {
            visible: pane.hostsDiffPreview.length > 0
            Layout.fillWidth: true
            implicitHeight: Math.min(180, diffTxt.implicitHeight + 20)
            radius: 8
            color: colors.cardAlt
            border.width: 1
            border.color: colors.accent
            Text {
                id: diffTxt
                anchors.fill: parent
                anchors.margins: 10
                text: pane.hostsDiffPreview.join("\n")
                color: colors.text
                font.pixelSize: 12
                wrapMode: Text.WrapAnywhere
            }
        }

        ScrollView {
            id: hostsScroll
            Layout.fillWidth: true
            Layout.fillHeight: true
            contentWidth: availableWidth
            clip: true
            TextArea {
                width: hostsScroll.availableWidth
                readOnly: true
                text: Helpers.toList(rootWin.hostsState.managedLines).join("\n") || qsTr("# 当前 MIPO DevStack 受管区块为空，新建站点或添加条目后点击「写入系统 Hosts」")
                color: colors.text
                background: Rectangle { color: colors.card; radius: 8; border.width: 1; border.color: colors.border }
            }
        }
    }

    // ---- 2: Local Root CA & SSL ----
    ColumnLayout {
        visible: pane.subTab === 2
        Layout.fillWidth: true
        Layout.fillHeight: true
        spacing: 12

        Rectangle {
            Layout.fillWidth: true
            implicitHeight: sslCol.implicitHeight + 24
            radius: 12
            color: colors.card
            border.width: 1
            border.color: colors.border

            ColumnLayout {
                id: sslCol
                anchors.fill: parent
                anchors.margins: 12
                spacing: 8
                Text { text: qsTr("纯本机 X.509 根证书中心（本地生成私钥并按 0600 隔离保管）"); color: colors.text; font.pixelSize: 14; font.weight: Font.DemiBold }
                Text {
                    text: qsTr("根 CA 状态：") + (rootWin.sslStatus.caExists ? qsTr("已生成") : qsTr("未生成")) + " · " + String(rootWin.sslStatus.caCertPath || "")
                    color: colors.muted
                    font.pixelSize: 12
                    elide: Text.ElideMiddle
                    Layout.fillWidth: true
                }
                RowLayout {
                    spacing: 10
                    Button { text: qsTr("生成本地根 CA"); onClicked: rootWin.ensureRootCa() }
                    Button { text: qsTr("导入并信任到系统证书库（按需授权）"); onClicked: rootWin.trustRootCa() }
                    Button { text: qsTr("打开证书目录"); onClicked: rootWin.openDataFolder("certs") }
                }
                Text {
                    text: qsTr("已签发站点证书（") + Helpers.toList(rootWin.sslStatus.issuedDomains).length + qsTr("）：") + Helpers.toList(rootWin.sslStatus.issuedDomains).join(", ")
                    color: colors.muted
                    font.pixelSize: 12
                    wrapMode: Text.WordWrap
                    Layout.fillWidth: true
                }
            }
        }
        Item { Layout.fillHeight: true }
    }

    // ---- 3: Local UDP DNS ----
    ColumnLayout {
        visible: pane.subTab === 3
        Layout.fillWidth: true
        Layout.fillHeight: true
        spacing: 12

        Rectangle {
            Layout.fillWidth: true
            implicitHeight: dnsCol.implicitHeight + 24
            radius: 12
            color: colors.card
            border.width: 1
            border.color: rootWin.dnsStatus.running ? colors.success : colors.border

            ColumnLayout {
                id: dnsCol
                anchors.fill: parent
                anchors.margins: 12
                spacing: 10
                RowLayout {
                    Layout.fillWidth: true
                    Text {
                        text: qsTr("本地轻量 UDP DNS 解析服务")
                        color: colors.text
                        font.pixelSize: 14
                        font.weight: Font.DemiBold
                        Layout.fillWidth: true
                    }
                    Text {
                        text: rootWin.dnsStatus.running
                            ? (qsTr("运行中 · 已处理 ") + String(rootWin.dnsStatus.queriesHandled || 0) + qsTr(" 次请求"))
                            : qsTr("已停止（默认非特权端口 5353）")
                        color: rootWin.dnsStatus.running ? colors.success : colors.muted
                        font.pixelSize: 12
                    }
                }
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8
                    TextField { Layout.preferredWidth: 150; placeholderText: "127.0.0.1"; text: pane.dnsListenAddr; onTextChanged: pane.dnsListenAddr = text }
                    TextField { Layout.preferredWidth: 90; placeholderText: "5353"; text: pane.dnsPortStr; onTextChanged: pane.dnsPortStr = text }
                    TextField { Layout.preferredWidth: 140; placeholderText: "127.0.0.1"; text: pane.dnsTargetIp; onTextChanged: pane.dnsTargetIp = text }
                    TextField { Layout.fillWidth: true; placeholderText: "test, local.test"; text: pane.dnsSuffixesStr; onTextChanged: pane.dnsSuffixesStr = text }
                    TextField { Layout.preferredWidth: 150; placeholderText: "1.1.1.1:53"; text: pane.dnsUpstream; onTextChanged: pane.dnsUpstream = text }
                }
                RowLayout {
                    spacing: 10
                    Button {
                        text: qsTr("保存配置")
                        onClicked: {
                            var suffixes = pane.dnsSuffixesStr.split(",").map(function(s){ return s.trim(); }).filter(function(s){ return s.length > 0; });
                            rootWin.saveDnsConfig({
                                enabled: rootWin.dnsStatus.running,
                                listenAddr: pane.dnsListenAddr.trim(),
                                port: Number(pane.dnsPortStr) || 5353,
                                wildcardSuffixes: suffixes,
                                targetIp: pane.dnsTargetIp.trim() || "127.0.0.1",
                                upstream: pane.dnsUpstream.trim() || "1.1.1.1:53"
                            });
                        }
                    }
                    Button {
                        text: rootWin.dnsStatus.running ? qsTr("停止本地 DNS") : qsTr("启动本地 DNS")
                        onClicked: rootWin.dnsStatus.running ? rootWin.stopDns() : rootWin.startDns()
                    }
                }
            }
        }
        Item { Layout.fillHeight: true }
    }
}
