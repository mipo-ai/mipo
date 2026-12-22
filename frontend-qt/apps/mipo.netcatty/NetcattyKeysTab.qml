import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Item {
    id: ksTab
    required property var hostRoot
    readonly property var netcattyController: hostRoot ? hostRoot.ctl : null

    property string newKeyLabel: ""
    property string newKeyType: "ed25519"
    property string importKeyLabel: ""
    property string importKeyPem: ""
    property string importKeyPassphrase: ""

    property string snipName: ""
    property string snipGroup: qsTr("运维常用")
    property string snipCommand: ""

    RowLayout {
        anchors.fill: parent
        anchors.margins: 16
        spacing: 14

        // LEFT COLUMN: SSH KEY VAULT
        Rectangle {
            Layout.fillWidth: true
            Layout.fillHeight: true
            radius: 12
            color: hostRoot.cCard
            border.width: 1
            border.color: hostRoot.cBorder

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: 14
                spacing: 10

                Text {
                    text: qsTr("SSH 密钥库（AES-256-GCM 加密）")
                    font.pixelSize: 14
                    font.bold: true
                    color: hostRoot.cText
                }

                // Generate Key Row
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8
                    NetcattyInput {
                        Layout.fillWidth: true
                        placeholderText: qsTr("新密钥名称（如 生产服务器 Ed25519）")
                        text: ksTab.newKeyLabel
                        cBg: hostRoot.cCardAlt; cBorder: hostRoot.cBorder; cAccent: hostRoot.cAccent; cText: hostRoot.cText; cMuted: hostRoot.cMuted
                        onTextChanged: ksTab.newKeyLabel = text
                    }
                    ComboBox {
                        Layout.preferredWidth: 104
                        implicitHeight: 34
                        model: ["ed25519", "rsa"]
                        onActivated: ksTab.newKeyType = currentText
                    }
                    NetcattyButton {
                        text: qsTr("生成密钥")
                        variant: "primary"
                        cAccent: hostRoot.cAccent; cAccentHover: hostRoot.cAccentHover
                        onClicked: {
                            netcattyController.generateKeyPair(ksTab.newKeyLabel, ksTab.newKeyType, "mipo-terminal");
                            ksTab.newKeyLabel = "";
                        }
                    }
                }

                // Import PEM box
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 6
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 6
                        NetcattyInput {
                            Layout.fillWidth: true
                            implicitHeight: 30
                            placeholderText: qsTr("导入已有私钥名称")
                            text: ksTab.importKeyLabel
                            cBg: hostRoot.cCardAlt; cBorder: hostRoot.cBorder; cAccent: hostRoot.cAccent; cText: hostRoot.cText; cMuted: hostRoot.cMuted
                            onTextChanged: ksTab.importKeyLabel = text
                        }
                        NetcattyInput {
                            Layout.preferredWidth: 150
                            implicitHeight: 30
                            placeholderText: qsTr("私钥口令（可选）")
                            echoMode: TextInput.Password
                            text: ksTab.importKeyPassphrase
                            cBg: hostRoot.cCardAlt; cBorder: hostRoot.cBorder; cAccent: hostRoot.cAccent; cText: hostRoot.cText; cMuted: hostRoot.cMuted
                            onTextChanged: ksTab.importKeyPassphrase = text
                        }
                        NetcattyButton {
                            text: qsTr("保存私钥")
                            compact: true
                            cBg: hostRoot.cCardAlt; cHover: hostRoot.cHover; cBorder: hostRoot.cBorder; cText: hostRoot.cText
                            onClicked: {
                                if (!ksTab.importKeyPem.trim()) {
                                    hostRoot.showToast(qsTr("请粘贴 OpenSSH / PEM 私钥内容"), true);
                                    return;
                                }
                                netcattyController.saveKey({
                                    label: ksTab.importKeyLabel.trim() || qsTr("导入的 SSH 私钥"),
                                    type: "imported",
                                    privateKey: ksTab.importKeyPem.trim(),
                                    passphrase: ksTab.importKeyPassphrase
                                });
                                ksTab.importKeyLabel = "";
                                ksTab.importKeyPem = "";
                                ksTab.importKeyPassphrase = "";
                                hostRoot.showToast(qsTr("私钥已加密导入密钥库"), false);
                            }
                        }
                    }
                    Rectangle {
                        Layout.fillWidth: true
                        implicitHeight: 68
                        radius: 8
                        color: hostRoot.cCardAlt
                        border.width: 1
                        border.color: hostRoot.cBorder
                        ScrollView {
                            anchors.fill: parent
                            anchors.margins: 4
                            TextArea {
                                placeholderText: qsTr("粘贴 -----BEGIN OPENSSH PRIVATE KEY----- 私钥内容...")
                                text: ksTab.importKeyPem
                                color: hostRoot.cText
                                placeholderTextColor: hostRoot.cMuted
                                font.family: hostRoot.monoFont
                                font.pixelSize: 11
                                wrapMode: TextArea.WrapAnywhere
                                background: null
                                onTextChanged: ksTab.importKeyPem = text
                            }
                        }
                    }
                }

                // Saved Keys List
                ListView {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    clip: true
                    spacing: 6
                    model: hostRoot.keysList

                    delegate: Rectangle {
                        required property var modelData
                        width: ListView.view.width
                        height: 58
                        radius: 9
                        color: hostRoot.cCardAlt
                        border.width: 1
                        border.color: hostRoot.cBorder

                        RowLayout {
                            anchors.fill: parent
                            anchors.margins: 10
                            spacing: 8
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 2
                                Text {
                                    text: String(modelData.label || qsTr("SSH 密钥"))
                                    font.pixelSize: 12; font.bold: true; color: hostRoot.cText
                                }
                                Text {
                                    Layout.fillWidth: true
                                    text: String(modelData.fingerprint || modelData.type || qsTr("私密存储"))
                                    font.family: hostRoot.monoFont; font.pixelSize: 10; color: hostRoot.cMuted
                                    elide: Text.ElideMiddle
                                }
                            }
                            NetcattyButton {
                                visible: Boolean(modelData.publicKey)
                                text: qsTr("复制公钥")
                                compact: true
                                cBg: hostRoot.cCard; cHover: hostRoot.cHover; cBorder: hostRoot.cBorder; cText: hostRoot.cText
                                onClicked: {
                                    copyProxy.text = String(modelData.publicKey || "");
                                    copyProxy.selectAll();
                                    copyProxy.copy();
                                    hostRoot.showToast(qsTr("已复制公钥到剪贴板"), false);
                                }
                            }
                            NetcattyButton {
                                text: qsTr("删除")
                                compact: true; variant: "ghost"
                                cHover: hostRoot.cDangerSoft; cText: hostRoot.cDanger
                                onClicked: netcattyController.deleteKey(String(modelData.id))
                            }
                        }
                    }
                }
            }
        }

        // RIGHT COLUMN: COMMAND SNIPPETS
        Rectangle {
            Layout.fillWidth: true
            Layout.fillHeight: true
            radius: 12
            color: hostRoot.cCard
            border.width: 1
            border.color: hostRoot.cBorder

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: 14
                spacing: 10

                Text {
                    text: qsTr("命令片段库（支持在活跃终端一键执行）")
                    font.pixelSize: 14
                    font.bold: true
                    color: hostRoot.cText
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 6
                    NetcattyInput {
                        Layout.fillWidth: true
                        placeholderText: qsTr("片段标题（如 重启 Nginx）")
                        text: ksTab.snipName
                        cBg: hostRoot.cCardAlt; cBorder: hostRoot.cBorder; cAccent: hostRoot.cAccent; cText: hostRoot.cText; cMuted: hostRoot.cMuted
                        onTextChanged: ksTab.snipName = text
                    }
                    NetcattyInput {
                        Layout.preferredWidth: 110
                        placeholderText: qsTr("分组")
                        text: ksTab.snipGroup
                        cBg: hostRoot.cCardAlt; cBorder: hostRoot.cBorder; cAccent: hostRoot.cAccent; cText: hostRoot.cText; cMuted: hostRoot.cMuted
                        onTextChanged: ksTab.snipGroup = text
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 6
                    NetcattyInput {
                        Layout.fillWidth: true
                        placeholderText: qsTr("Shell 命令内容，例如 sudo systemctl restart nginx")
                        text: ksTab.snipCommand
                        cBg: hostRoot.cCardAlt; cBorder: hostRoot.cBorder; cAccent: hostRoot.cAccent; cText: hostRoot.cText; cMuted: hostRoot.cMuted
                        onTextChanged: ksTab.snipCommand = text
                    }
                    NetcattyButton {
                        text: qsTr("+ 添加片段")
                        variant: "primary"
                        cAccent: hostRoot.cAccent; cAccentHover: hostRoot.cAccentHover
                        onClicked: {
                            if (!ksTab.snipCommand.trim()) return;
                            netcattyController.saveSnippet({
                                name: ksTab.snipName.trim() || ksTab.snipCommand.trim().slice(0, 24),
                                group: ksTab.snipGroup.trim() || qsTr("默认片段"),
                                command: ksTab.snipCommand.trim()
                            });
                            ksTab.snipName = "";
                            ksTab.snipCommand = "";
                            hostRoot.showToast(qsTr("已保存命令片段"), false);
                        }
                    }
                }

                ListView {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    clip: true
                    spacing: 6
                    model: hostRoot.snippetsList

                    delegate: Rectangle {
                        required property var modelData
                        width: ListView.view.width
                        height: 64
                        radius: 9
                        color: hostRoot.cCardAlt
                        border.width: 1
                        border.color: hostRoot.cBorder

                        RowLayout {
                            anchors.fill: parent
                            anchors.margins: 10
                            spacing: 8
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 3
                                RowLayout {
                                    spacing: 6
                                    Text {
                                        text: String(modelData.name || qsTr("片段"))
                                        font.pixelSize: 12; font.bold: true; color: hostRoot.cText
                                    }
                                    Text {
                                        text: String(modelData.group || "")
                                        font.pixelSize: 10; color: hostRoot.cMuted
                                    }
                                }
                                Text {
                                    Layout.fillWidth: true
                                    text: String(modelData.command || "")
                                    font.family: hostRoot.monoFont; font.pixelSize: 11; color: hostRoot.cTextSec
                                    elide: Text.ElideRight
                                }
                            }
                            NetcattyButton {
                                text: qsTr("执行")
                                compact: true; variant: "primary"
                                enabled: hostRoot.activeSessionId.length > 0
                                cAccent: hostRoot.cAccent; cAccentHover: hostRoot.cAccentHover
                                onClicked: {
                                    netcattyController.sendSessionText(hostRoot.activeSessionId, String(modelData.command || "") + "\r");
                                    hostRoot.activeNav = 1;
                                }
                            }
                            NetcattyButton {
                                text: qsTr("删")
                                compact: true; variant: "ghost"
                                cHover: hostRoot.cDangerSoft; cText: hostRoot.cDanger
                                onClicked: netcattyController.deleteSnippet(String(modelData.id))
                            }
                        }
                    }
                }
            }
        }
    }

    // Hidden helper for clipboard copy
    TextEdit {
        id: copyProxy
        visible: false
    }
}
