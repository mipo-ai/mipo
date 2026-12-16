import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "NetcattyHelpers.js" as H

Item {
    id: pfTab
    required property var hostRoot
    readonly property var netcattyController: hostRoot ? hostRoot.ctl : null

    property string ruleLabel: ""
    property string ruleType: "local"
    property string bindAddress: "127.0.0.1"
    property string localPortText: "8080"
    property string remoteHost: "127.0.0.1"
    property string remotePortText: "80"

    readonly property var sshHosts: {
        var out = [];
        var list = hostRoot.hostsList || [];
        for (var i = 0; i < list.length; ++i) {
            if (String(list[i].protocol || "ssh") === "ssh") out.push(list[i]);
        }
        return out;
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 16
        spacing: 14

        // Create Port Forward Rule Card
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: createCol.implicitHeight + 24
            radius: 12
            color: hostRoot.cCard
            border.width: 1
            border.color: hostRoot.cBorder

            ColumnLayout {
                id: createCol
                anchors.fill: parent
                anchors.margins: 14
                spacing: 10

                Text {
                    text: qsTr("新建 SSH 端口转发隧道")
                    font.pixelSize: 13
                    font.bold: true
                    color: hostRoot.cText
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8

                    NetcattyInput {
                        Layout.preferredWidth: 160
                        placeholderText: qsTr("规则名称（如 远程数据库）")
                        text: pfTab.ruleLabel
                        cBg: hostRoot.cCardAlt; cBorder: hostRoot.cBorder; cAccent: hostRoot.cAccent; cText: hostRoot.cText; cMuted: hostRoot.cMuted
                        onTextChanged: pfTab.ruleLabel = text
                    }

                    ComboBox {
                        id: pfTypeBox
                        Layout.preferredWidth: 140
                        implicitHeight: 34
                        model: [
                            { id: "local", label: qsTr("本地转发 (-L)") },
                            { id: "remote", label: qsTr("远程转发 (-R)") },
                            { id: "dynamic", label: "SOCKS5 (-D)" }
                        ]
                        textRole: "label"
                        onActivated: pfTab.ruleType = model[currentIndex].id
                    }

                    ComboBox {
                        id: pfHostBox
                        Layout.fillWidth: true
                        implicitHeight: 34
                        model: pfTab.sshHosts
                        textRole: "label"
                        displayText: count > 0 ? currentText : qsTr("请先在「主机资产」添加 SSH 主机")
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8

                    NetcattyInput {
                        Layout.preferredWidth: 135
                        placeholderText: qsTr("监听地址 127.0.0.1")
                        text: pfTab.bindAddress
                        cBg: hostRoot.cCardAlt; cBorder: hostRoot.cBorder; cAccent: hostRoot.cAccent; cText: hostRoot.cText; cMuted: hostRoot.cMuted
                        onTextChanged: pfTab.bindAddress = text
                    }
                    NetcattyInput {
                        Layout.preferredWidth: 96
                        placeholderText: qsTr("本地端口")
                        text: pfTab.localPortText
                        cBg: hostRoot.cCardAlt; cBorder: hostRoot.cBorder; cAccent: hostRoot.cAccent; cText: hostRoot.cText; cMuted: hostRoot.cMuted
                        onTextChanged: pfTab.localPortText = text
                    }
                    Text {
                        visible: pfTab.ruleType !== "dynamic"
                        text: "→"
                        font.pixelSize: 14
                        color: hostRoot.cMuted
                    }
                    NetcattyInput {
                        visible: pfTab.ruleType !== "dynamic"
                        Layout.fillWidth: true
                        placeholderText: qsTr("目标主机（默认 127.0.0.1）")
                        text: pfTab.remoteHost
                        cBg: hostRoot.cCardAlt; cBorder: hostRoot.cBorder; cAccent: hostRoot.cAccent; cText: hostRoot.cText; cMuted: hostRoot.cMuted
                        onTextChanged: pfTab.remoteHost = text
                    }
                    NetcattyInput {
                        visible: pfTab.ruleType !== "dynamic"
                        Layout.preferredWidth: 96
                        placeholderText: qsTr("目标端口")
                        text: pfTab.remotePortText
                        cBg: hostRoot.cCardAlt; cBorder: hostRoot.cBorder; cAccent: hostRoot.cAccent; cText: hostRoot.cText; cMuted: hostRoot.cMuted
                        onTextChanged: pfTab.remotePortText = text
                    }
                    NetcattyButton {
                        text: qsTr("+ 添加规则")
                        variant: "primary"
                        enabled: pfHostBox.count > 0
                        cAccent: hostRoot.cAccent; cAccentHover: hostRoot.cAccentHover
                        onClicked: {
                            var h = pfTab.sshHosts[pfHostBox.currentIndex];
                            if (!h || !h.id) return;
                            var lp = parseInt(pfTab.localPortText, 10) || 0;
                            var rp = parseInt(pfTab.remotePortText, 10) || 0;
                            if (lp <= 0 || lp > 65535) {
                                hostRoot.showToast(qsTr("请输入有效的监听端口号 (1-65535)"), true);
                                return;
                            }
                            if (pfTab.ruleType !== "dynamic" && (rp <= 0 || rp > 65535)) {
                                hostRoot.showToast(qsTr("请输入有效的目标端口号 (1-65535)"), true);
                                return;
                            }
                            netcattyController.savePortForward({
                                label: pfTab.ruleLabel.trim() || (H.forwardTypeLabel(pfTab.ruleType) + " :" + lp),
                                type: pfTab.ruleType,
                                hostId: String(h.id),
                                bindAddress: pfTab.bindAddress.trim() || "127.0.0.1",
                                localPort: lp,
                                remoteHost: pfTab.remoteHost.trim() || "127.0.0.1",
                                remotePort: rp
                            });
                            pfTab.ruleLabel = "";
                            hostRoot.showToast(qsTr("已保存端口转发规则"), false);
                        }
                    }
                }
            }
        }

        // Active & Saved Rules List
        ListView {
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            spacing: 8
            model: hostRoot.portForwardsList
            ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }

            delegate: Rectangle {
                required property var modelData
                readonly property string st: String(modelData.status || "stopped")
                readonly property bool isRunning: st === "active" || st === "connecting"

                width: ListView.view.width
                height: 68
                radius: 11
                color: hostRoot.cCard
                border.width: 1
                border.color: isRunning ? hostRoot.cSuccess : hostRoot.cBorder

                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 14
                    anchors.rightMargin: 14
                    spacing: 12

                    Rectangle {
                        width: 10; height: 10; radius: 5
                        color: st === "active" ? hostRoot.cSuccess
                            : (st === "connecting" ? hostRoot.cWarning
                                : (st === "error" ? hostRoot.cDanger : hostRoot.cMuted))
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 4
                        RowLayout {
                            spacing: 8
                            Text {
                                text: String(modelData.label || qsTr("端口转发"))
                                font.pixelSize: 13
                                font.bold: true
                                color: hostRoot.cText
                            }
                            Rectangle {
                                height: 20; width: tpLbl.implicitWidth + 12; radius: 6
                                color: hostRoot.cAccentSoft
                                Text {
                                    id: tpLbl; anchors.centerIn: parent
                                    text: H.forwardTypeLabel(modelData.type)
                                    font.pixelSize: 10; font.bold: true; color: hostRoot.cAccent
                                }
                            }
                            Text {
                                text: qsTr("经由 ") + H.hostSummaryById(hostRoot.hostsList, modelData.hostId)
                                font.pixelSize: 11
                                color: hostRoot.cMuted
                            }
                        }
                        Text {
                            font.family: hostRoot.monoFont
                            font.pixelSize: 12
                            color: st === "error" ? hostRoot.cDanger : hostRoot.cTextSec
                            text: {
                                var base = String(modelData.bindAddress || "127.0.0.1") + ":" + String(modelData.localPort || 0);
                                if (String(modelData.type || "local") === "dynamic") base += qsTr(" (SOCKS5 动态代理)");
                                else base += "  →  " + String(modelData.remoteHost || "127.0.0.1") + ":" + String(modelData.remotePort || 0);
                                if (modelData.error) base += "  ·  " + String(modelData.error);
                                return base;
                            }
                        }
                    }

                    NetcattyButton {
                        text: isRunning ? qsTr("停止") : qsTr("启动")
                        compact: true
                        variant: isRunning ? "danger" : "success"
                        cSuccess: hostRoot.cSuccess
                        cDanger: hostRoot.cDanger
                        onClicked: {
                            if (isRunning) netcattyController.stopPortForward(String(modelData.id));
                            else netcattyController.startPortForward(String(modelData.id));
                        }
                    }

                    NetcattyButton {
                        text: qsTr("删除")
                        compact: true
                        variant: "ghost"
                        cHover: hostRoot.cDangerSoft
                        cText: hostRoot.cDanger
                        onClicked: netcattyController.deletePortForward(String(modelData.id))
                    }
                }
            }
        }
    }
}
