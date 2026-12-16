import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "NetcattyHelpers.js" as H

Item {
    id: dialogs
    required property var hostRoot
    readonly property var netcattyController: hostRoot ? hostRoot.ctl : null
    anchors.fill: parent
    z: 90

    // 1. Host Add/Edit Modal
    property bool hostModalOpen: false
    property string editHostId: ""
    property string editLabel: ""
    property string editGroup: qsTr("默认分组")
    property string editProto: "ssh"
    property string editHostname: ""
    property string editPort: "22"
    property string editUsername: "root"
    property string editPassword: ""
    property string editKeyId: ""
    property string editIdentityFile: ""
    property string testFeedback: ""
    property bool testFeedbackOk: false

    function openHostModal(hostObj) {
        testFeedback = "";
        if (hostObj && hostObj.id) {
            editHostId = String(hostObj.id);
            editLabel = String(hostObj.label || "");
            editGroup = String(hostObj.group || qsTr("默认分组"));
            editProto = String(hostObj.protocol || "ssh");
            editHostname = String(hostObj.hostname || "");
            editPort = String(hostObj.port || (editProto === "telnet" ? 23 : 22));
            editUsername = String(hostObj.username || "root");
            editPassword = "";
            editKeyId = String(hostObj.keyId || "");
            editIdentityFile = String(hostObj.identityFile || "");
        } else {
            editHostId = "";
            editLabel = "";
            editGroup = qsTr("默认分组");
            editProto = "ssh";
            editHostname = "";
            editPort = "22";
            editUsername = "root";
            editPassword = "";
            editKeyId = "";
            editIdentityFile = "";
        }
        hostModalOpen = true;
    }

    // 2. Host Key Verification Modal
    property var activeHostKeyPrompt: null

    // 3. Passphrase Prompt Modal
    property var activePassphrasePrompt: null
    property string passphraseInput: ""

    // 4. Remote SFTP Text Editor Modal
    property bool editorOpen: false
    property string editorSftpId: ""
    property string editorPath: ""
    property string editorContent: ""

    // 5. Simple Input Prompt Modal (mkdir)
    property bool promptOpen: false
    property string promptKind: ""
    property string promptTitle: ""
    property string promptPlaceholder: ""
    property string promptValue: ""
    property var promptContext: ({})

    function openInputPrompt(kind, title, placeholder, initial, ctx) {
        promptKind = kind;
        promptTitle = title;
        promptPlaceholder = placeholder;
        promptValue = initial || "";
        promptContext = ctx || ({});
        promptOpen = true;
    }

    Connections {
        target: typeof netcattyController !== "undefined" ? netcattyController : null
        function onConnectionTested(tag, ok, msg, ms) {
            if (tag === "hostModal") {
                dialogs.testFeedbackOk = ok;
                dialogs.testFeedback = msg;
            }
        }
        function onHostKeyPrompt(prompt) {
            dialogs.activeHostKeyPrompt = prompt;
        }
        function onPassphrasePrompt(prompt) {
            dialogs.passphraseInput = "";
            dialogs.activePassphrasePrompt = prompt;
        }
        function onSftpFileRead(sftpId, path, content, err) {
            if (err) {
                hostRoot.showToast(qsTr("读取远程文件失败：") + err, true);
                return;
            }
            dialogs.editorSftpId = sftpId;
            dialogs.editorPath = path;
            dialogs.editorContent = content;
            dialogs.editorOpen = true;
        }
    }

    // Host Editor Overlay
    Rectangle {
        visible: dialogs.hostModalOpen
        anchors.fill: parent
        color: "#80000000"
        MouseArea { anchors.fill: parent; onClicked: dialogs.hostModalOpen = false }

        Rectangle {
            anchors.centerIn: parent
            width: Math.min(parent.width - 40, 500)
            height: Math.min(parent.height - 40, hostFormCol.implicitHeight + 36)
            radius: 14
            color: hostRoot.cCard
            border.width: 1
            border.color: hostRoot.cBorder
            MouseArea { anchors.fill: parent }

            ColumnLayout {
                id: hostFormCol
                anchors.fill: parent
                anchors.margins: 18
                spacing: 10

                Text {
                    text: dialogs.editHostId ? qsTr("编辑主机配置") : qsTr("新建 SSH / Telnet 主机")
                    font.pixelSize: 15; font.bold: true; color: hostRoot.cText
                }

                RowLayout {
                    Layout.fillWidth: true; spacing: 8
                    NetcattyInput {
                        Layout.fillWidth: true; placeholderText: qsTr("主机备注名称")
                        text: dialogs.editLabel; onTextChanged: dialogs.editLabel = text
                        cBg: hostRoot.cCardAlt; cBorder: hostRoot.cBorder; cAccent: hostRoot.cAccent; cText: hostRoot.cText; cMuted: hostRoot.cMuted
                    }
                    NetcattyInput {
                        Layout.preferredWidth: 140; placeholderText: qsTr("分组名称")
                        text: dialogs.editGroup; onTextChanged: dialogs.editGroup = text
                        cBg: hostRoot.cCardAlt; cBorder: hostRoot.cBorder; cAccent: hostRoot.cAccent; cText: hostRoot.cText; cMuted: hostRoot.cMuted
                    }
                }

                RowLayout {
                    Layout.fillWidth: true; spacing: 8
                    ComboBox {
                        Layout.preferredWidth: 102; implicitHeight: 34
                        model: ["ssh", "telnet"]
                        currentIndex: dialogs.editProto === "telnet" ? 1 : 0
                        onActivated: {
                            dialogs.editProto = currentText;
                            if (dialogs.editPort === "22" && currentText === "telnet") dialogs.editPort = "23";
                            else if (dialogs.editPort === "23" && currentText === "ssh") dialogs.editPort = "22";
                        }
                    }
                    NetcattyInput {
                        Layout.fillWidth: true; placeholderText: qsTr("主机地址 / IP / 域名")
                        text: dialogs.editHostname; onTextChanged: dialogs.editHostname = text
                        cBg: hostRoot.cCardAlt; cBorder: hostRoot.cBorder; cAccent: hostRoot.cAccent; cText: hostRoot.cText; cMuted: hostRoot.cMuted
                    }
                    NetcattyInput {
                        Layout.preferredWidth: 82; placeholderText: qsTr("端口")
                        text: dialogs.editPort; onTextChanged: dialogs.editPort = text
                        cBg: hostRoot.cCardAlt; cBorder: hostRoot.cBorder; cAccent: hostRoot.cAccent; cText: hostRoot.cText; cMuted: hostRoot.cMuted
                    }
                }

                RowLayout {
                    Layout.fillWidth: true; spacing: 8
                    NetcattyInput {
                        Layout.preferredWidth: 160; placeholderText: qsTr("用户名（默认 root）")
                        text: dialogs.editUsername; onTextChanged: dialogs.editUsername = text
                        cBg: hostRoot.cCardAlt; cBorder: hostRoot.cBorder; cAccent: hostRoot.cAccent; cText: hostRoot.cText; cMuted: hostRoot.cMuted
                    }
                    NetcattyInput {
                        Layout.fillWidth: true
                        placeholderText: dialogs.editHostId ? qsTr("留空则保留原密码，输入则更新密码") : qsTr("登录密码（可选，AES-256-GCM 加密）")
                        echoMode: TextInput.Password
                        text: dialogs.editPassword; onTextChanged: dialogs.editPassword = text
                        cBg: hostRoot.cCardAlt; cBorder: hostRoot.cBorder; cAccent: hostRoot.cAccent; cText: hostRoot.cText; cMuted: hostRoot.cMuted
                    }
                }

                RowLayout {
                    visible: dialogs.editProto === "ssh"
                    Layout.fillWidth: true; spacing: 8
                    Text { text: qsTr("绑定密钥"); font.pixelSize: 12; color: hostRoot.cMuted }
                    ComboBox {
                        id: keySelectBox
                        Layout.fillWidth: true; implicitHeight: 34
                        model: {
                            var arr = [{ id: "", label: qsTr("不使用密钥库（自动尝试密码或 ~/.ssh 默认密钥）") }];
                            var ks = hostRoot.keysList || [];
                            for (var i = 0; i < ks.length; ++i) arr.push(ks[i]);
                            return arr;
                        }
                        textRole: "label"
                        currentIndex: {
                            for (var i = 0; i < model.length; ++i) {
                                if (String(model[i].id) === dialogs.editKeyId) return i;
                            }
                            return 0;
                        }
                        onActivated: dialogs.editKeyId = String(model[currentIndex].id || "")
                    }
                }

                NetcattyInput {
                    visible: dialogs.editProto === "ssh"
                    Layout.fillWidth: true
                    placeholderText: qsTr("本地私钥文件路径（可选，例如 ~/.ssh/id_ed25519）")
                    text: dialogs.editIdentityFile; onTextChanged: dialogs.editIdentityFile = text
                    cBg: hostRoot.cCardAlt; cBorder: hostRoot.cBorder; cAccent: hostRoot.cAccent; cText: hostRoot.cText; cMuted: hostRoot.cMuted
                }

                Text {
                    visible: dialogs.testFeedback.length > 0
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    text: dialogs.testFeedback
                    font.pixelSize: 12
                    color: dialogs.testFeedbackOk ? hostRoot.cSuccess : hostRoot.cDanger
                }

                RowLayout {
                    Layout.fillWidth: true
                    Layout.topMargin: 4
                    spacing: 8

                    NetcattyButton {
                        visible: dialogs.editProto === "ssh"
                        text: qsTr("测试连接")
                        cBg: hostRoot.cCardAlt; cHover: hostRoot.cHover; cBorder: hostRoot.cBorder; cText: hostRoot.cText
                        onClicked: {
                            dialogs.testFeedbackOk = false;
                            dialogs.testFeedback = qsTr("正在测试 SSH 握手...");
                            netcattyController.testHostConnection({
                                id: dialogs.editHostId,
                                hostname: dialogs.editHostname.trim(),
                                port: parseInt(dialogs.editPort, 10) || 22,
                                username: dialogs.editUsername.trim() || "root",
                                password: dialogs.editPassword,
                                keyId: dialogs.editKeyId,
                                identityFile: dialogs.editIdentityFile.trim()
                            }, "hostModal");
                        }
                    }

                    Item { Layout.fillWidth: true }

                    NetcattyButton {
                        text: qsTr("取消")
                        cBg: hostRoot.cCardAlt; cHover: hostRoot.cHover; cBorder: hostRoot.cBorder; cText: hostRoot.cText
                        onClicked: dialogs.hostModalOpen = false
                    }

                    NetcattyButton {
                        text: qsTr("保存主机")
                        variant: "primary"
                        cAccent: hostRoot.cAccent; cAccentHover: hostRoot.cAccentHover
                        onClicked: {
                            if (!dialogs.editHostname.trim()) {
                                dialogs.testFeedbackOk = false;
                                dialogs.testFeedback = qsTr("请输入主机地址");
                                return;
                            }
                            netcattyController.saveHost({
                                id: dialogs.editHostId,
                                label: dialogs.editLabel.trim() || dialogs.editHostname.trim(),
                                group: dialogs.editGroup.trim() || qsTr("默认分组"),
                                protocol: dialogs.editProto,
                                hostname: dialogs.editHostname.trim(),
                                port: parseInt(dialogs.editPort, 10) || (dialogs.editProto === "telnet" ? 23 : 22),
                                username: dialogs.editUsername.trim() || "root",
                                password: dialogs.editPassword,
                                keyId: dialogs.editKeyId,
                                identityFile: dialogs.editIdentityFile.trim()
                            });
                            dialogs.hostModalOpen = false;
                            hostRoot.showToast(qsTr("主机配置已加密保存"), false);
                        }
                    }
                }
            }
        }
    }

    // HostKey Verification Modal
    Rectangle {
        visible: dialogs.activeHostKeyPrompt !== null
        anchors.fill: parent
        color: "#80000000"

        Rectangle {
            anchors.centerIn: parent
            width: Math.min(parent.width - 40, 480)
            height: hkCol.implicitHeight + 36
            radius: 14
            color: hostRoot.cCard
            border.width: 1
            border.color: hostRoot.cWarning

            ColumnLayout {
                id: hkCol
                anchors.fill: parent
                anchors.margins: 18
                spacing: 10

                Text {
                    text: (dialogs.activeHostKeyPrompt && dialogs.activeHostKeyPrompt.status === "changed")
                        ? qsTr("⚠️ 警告：远程主机指纹发生变化")
                        : qsTr("验证 SSH 主机指纹")
                    font.pixelSize: 15; font.bold: true
                    color: (dialogs.activeHostKeyPrompt && dialogs.activeHostKeyPrompt.status === "changed")
                        ? hostRoot.cDanger : hostRoot.cText
                }
                Text {
                    Layout.fillWidth: true; wrapMode: Text.WordWrap; font.pixelSize: 12; color: hostRoot.cTextSec
                    text: dialogs.activeHostKeyPrompt
                        ? (qsTr("主机：") + dialogs.activeHostKeyPrompt.hostname + ":" + dialogs.activeHostKeyPrompt.port
                           + " (" + dialogs.activeHostKeyPrompt.keyType + ")")
                        : ""
                }
                Rectangle {
                    Layout.fillWidth: true; implicitHeight: 42; radius: 8
                    color: hostRoot.cCardAlt; border.width: 1; border.color: hostRoot.cBorder
                    Text {
                        anchors.centerIn: parent
                        text: dialogs.activeHostKeyPrompt ? String(dialogs.activeHostKeyPrompt.fingerprint || "") : ""
                        font.family: hostRoot.monoFont; font.pixelSize: 11; color: hostRoot.cAccent
                    }
                }
                RowLayout {
                    Layout.fillWidth: true; spacing: 8
                    Item { Layout.fillWidth: true }
                    NetcattyButton {
                        text: qsTr("拒绝")
                        variant: "danger"; cDanger: hostRoot.cDanger
                        onClicked: {
                            netcattyController.respondHostKey(String(dialogs.activeHostKeyPrompt.requestId), "reject");
                            dialogs.activeHostKeyPrompt = null;
                        }
                    }
                    NetcattyButton {
                        text: qsTr("仅本次信任")
                        cBg: hostRoot.cCardAlt; cHover: hostRoot.cHover; cBorder: hostRoot.cBorder; cText: hostRoot.cText
                        onClicked: {
                            netcattyController.respondHostKey(String(dialogs.activeHostKeyPrompt.requestId), "accept_once");
                            dialogs.activeHostKeyPrompt = null;
                        }
                    }
                    NetcattyButton {
                        text: qsTr("信任并保存")
                        variant: "primary"; cAccent: hostRoot.cAccent; cAccentHover: hostRoot.cAccentHover
                        onClicked: {
                            netcattyController.respondHostKey(String(dialogs.activeHostKeyPrompt.requestId), "accept");
                            dialogs.activeHostKeyPrompt = null;
                        }
                    }
                }
            }
        }
    }

    // Passphrase Prompt Modal
    Rectangle {
        visible: dialogs.activePassphrasePrompt !== null
        anchors.fill: parent
        color: "#80000000"

        Rectangle {
            anchors.centerIn: parent
            width: 400; height: ppCol.implicitHeight + 36; radius: 14
            color: hostRoot.cCard; border.width: 1; border.color: hostRoot.cBorder

            ColumnLayout {
                id: ppCol
                anchors.fill: parent; anchors.margins: 18; spacing: 10
                Text { text: qsTr("输入 SSH 私钥口令"); font.pixelSize: 15; font.bold: true; color: hostRoot.cText }
                NetcattyInput {
                    Layout.fillWidth: true; echoMode: TextInput.Password; placeholderText: qsTr("私钥密码口令...")
                    text: dialogs.passphraseInput; onTextChanged: dialogs.passphraseInput = text
                    cBg: hostRoot.cCardAlt; cBorder: hostRoot.cBorder; cAccent: hostRoot.cAccent; cText: hostRoot.cText; cMuted: hostRoot.cMuted
                }
                RowLayout {
                    Layout.fillWidth: true; spacing: 8
                    Item { Layout.fillWidth: true }
                    NetcattyButton {
                        text: qsTr("取消")
                        cBg: hostRoot.cCardAlt; cHover: hostRoot.cHover; cBorder: hostRoot.cBorder; cText: hostRoot.cText
                        onClicked: {
                            netcattyController.respondPassphrase(String(dialogs.activePassphrasePrompt.requestId), "", true);
                            dialogs.activePassphrasePrompt = null;
                        }
                    }
                    NetcattyButton {
                        text: qsTr("解锁并继续"); variant: "primary"; cAccent: hostRoot.cAccent; cAccentHover: hostRoot.cAccentHover
                        onClicked: {
                            netcattyController.respondPassphrase(String(dialogs.activePassphrasePrompt.requestId), dialogs.passphraseInput, false);
                            dialogs.activePassphrasePrompt = null;
                        }
                    }
                }
            }
        }
    }

    // Remote SFTP Text Editor Modal
    Rectangle {
        visible: dialogs.editorOpen
        anchors.fill: parent
        color: "#80000000"

        Rectangle {
            anchors.centerIn: parent
            width: Math.min(parent.width - 48, 780)
            height: Math.min(parent.height - 48, 560)
            radius: 14
            color: hostRoot.cCard
            border.width: 1
            border.color: hostRoot.cBorder

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: 14
                spacing: 10

                RowLayout {
                    Layout.fillWidth: true
                    Text {
                        Layout.fillWidth: true
                        text: qsTr("远程文件编辑 · ") + dialogs.editorPath
                        font.family: hostRoot.monoFont; font.pixelSize: 12; font.bold: true; color: hostRoot.cText
                        elide: Text.ElideMiddle
                    }
                    NetcattyButton {
                        text: qsTr("取消"); compact: true
                        cBg: hostRoot.cCardAlt; cHover: hostRoot.cHover; cBorder: hostRoot.cBorder; cText: hostRoot.cText
                        onClicked: dialogs.editorOpen = false
                    }
                    NetcattyButton {
                        text: qsTr("保存到远程"); compact: true; variant: "primary"
                        cAccent: hostRoot.cAccent; cAccentHover: hostRoot.cAccentHover
                        onClicked: {
                            netcattyController.writeSftpText(dialogs.editorSftpId, dialogs.editorPath, dialogs.editorContent);
                            dialogs.editorOpen = false;
                        }
                    }
                }

                Rectangle {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    radius: 8
                    color: hostRoot.cCardAlt
                    border.width: 1
                    border.color: hostRoot.cBorder
                    ScrollView {
                        anchors.fill: parent
                        anchors.margins: 6
                        TextArea {
                            text: dialogs.editorContent
                            onTextChanged: dialogs.editorContent = text
                            font.family: hostRoot.monoFont
                            font.pixelSize: 12
                            color: hostRoot.cText
                            selectByMouse: true
                            background: null
                        }
                    }
                }
            }
        }
    }

    // Simple Input Prompt Modal (Mkdir)
    Rectangle {
        visible: dialogs.promptOpen
        anchors.fill: parent
        color: "#80000000"

        Rectangle {
            anchors.centerIn: parent
            width: 380; height: prCol.implicitHeight + 36; radius: 14
            color: hostRoot.cCard; border.width: 1; border.color: hostRoot.cBorder

            ColumnLayout {
                id: prCol
                anchors.fill: parent; anchors.margins: 18; spacing: 10
                Text { text: dialogs.promptTitle; font.pixelSize: 14; font.bold: true; color: hostRoot.cText }
                NetcattyInput {
                    Layout.fillWidth: true
                    placeholderText: dialogs.promptPlaceholder
                    text: dialogs.promptValue
                    onTextChanged: dialogs.promptValue = text
                    cBg: hostRoot.cCardAlt; cBorder: hostRoot.cBorder; cAccent: hostRoot.cAccent; cText: hostRoot.cText; cMuted: hostRoot.cMuted
                }
                RowLayout {
                    Layout.fillWidth: true; spacing: 8
                    Item { Layout.fillWidth: true }
                    NetcattyButton {
                        text: qsTr("取消")
                        cBg: hostRoot.cCardAlt; cHover: hostRoot.cHover; cBorder: hostRoot.cBorder; cText: hostRoot.cText
                        onClicked: dialogs.promptOpen = false
                    }
                    NetcattyButton {
                        text: qsTr("确定"); variant: "primary"; cAccent: hostRoot.cAccent; cAccentHover: hostRoot.cAccentHover
                        onClicked: {
                            var val = dialogs.promptValue.trim();
                            if (val.length > 0) {
                                if (dialogs.promptKind === "local_mkdir") {
                                    netcattyController.mkdirLocal(H.joinLocalPath(dialogs.promptContext.basePath, val));
                                } else if (dialogs.promptKind === "sftp_mkdir") {
                                    netcattyController.mkdirSftp(dialogs.promptContext.sftpId, H.joinUnixPath(dialogs.promptContext.basePath, val));
                                }
                            }
                            dialogs.promptOpen = false;
                        }
                    }
                }
            }
        }
    }
}
