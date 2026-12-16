import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "NetcattyHelpers.js" as H

Item {
    id: sftpTab
    required property var hostRoot
    readonly property var netcattyController: hostRoot ? hostRoot.ctl : null

    property string localPath: ""
    property var localEntries: []
    property string localFilter: ""
    property bool showHidden: false
    property var selectedLocalEntry: null

    property string activeSftpId: ""
    property string activeSftpLabel: ""
    property string remotePath: "/"
    property var remoteEntries: []
    property string remoteFilter: ""
    property var selectedRemoteEntry: null
    property bool connectingSftp: false
    property string sftpError: ""

    readonly property var sortedLocal: H.sortFileEntries(localEntries, showHidden, localFilter)
    readonly property var sortedRemote: H.sortFileEntries(remoteEntries, showHidden, remoteFilter)

    function ensureLocalLoaded() {
        if (typeof netcattyController === "undefined") return;
        if (!localPath) netcattyController.fetchLocalHomeDir();
        else netcattyController.listLocalDir(localPath);
    }

    onVisibleChanged: {
        if (visible) ensureLocalLoaded();
    }

    Connections {
        target: typeof netcattyController !== "undefined" ? netcattyController : null
        function onLocalHomeDirResolved(home) {
            if (!sftpTab.localPath) sftpTab.localPath = home;
        }
        function onLocalDirListed(path, entries, err) {
            sftpTab.localPath = path;
            sftpTab.localEntries = entries || [];
            sftpTab.selectedLocalEntry = null;
            if (err) hostRoot.showToast(qsTr("本地目录读取失败：") + err, true);
        }
        function onSftpOpened(sftpId, homeDir, label, err) {
            sftpTab.connectingSftp = false;
            if (err || !sftpId) {
                sftpTab.sftpError = err || qsTr("SFTP 连接失败");
                hostRoot.showToast(qsTr("SFTP 连接失败：") + sftpTab.sftpError, true);
                return;
            }
            sftpTab.sftpError = "";
            sftpTab.activeSftpId = sftpId;
            sftpTab.activeSftpLabel = label || sftpId;
            sftpTab.remotePath = homeDir || "/";
            hostRoot.showToast(qsTr("已连接 SFTP：") + sftpTab.activeSftpLabel, false);
        }
        function onSftpDirListed(sftpId, path, entries, err) {
            if (sftpId !== sftpTab.activeSftpId) return;
            sftpTab.remotePath = path;
            sftpTab.remoteEntries = entries || [];
            sftpTab.selectedRemoteEntry = null;
            if (err) hostRoot.showToast(qsTr("远程目录读取失败：") + err, true);
        }
        function onSftpActionFinished(action, ok, msg) {
            if (msg) hostRoot.showToast(msg, !ok);
        }
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 12
        spacing: 10

        // Top SFTP Host Connection Bar
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 48
            radius: 10
            color: hostRoot.cCard
            border.width: 1
            border.color: hostRoot.cBorder

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 12
                anchors.rightMargin: 12
                spacing: 8

                Text {
                    text: qsTr("双栏 SFTP 文件传输")
                    font.pixelSize: 13
                    font.bold: true
                    color: hostRoot.cText
                }

                Rectangle {
                    visible: sftpTab.activeSftpId.length > 0
                    height: 22; width: connBadge.implicitWidth + 14; radius: 11
                    color: hostRoot.cSuccessSoft
                    Text {
                        id: connBadge
                        anchors.centerIn: parent
                        text: "● " + sftpTab.activeSftpLabel
                        font.pixelSize: 11
                        color: hostRoot.cSuccess
                    }
                }

                Item { Layout.fillWidth: true }

                ComboBox {
                    id: sftpHostPicker
                    Layout.preferredWidth: 230
                    implicitHeight: 30
                    model: {
                        var arr = [];
                        var hs = hostRoot.hostsList || [];
                        for (var i = 0; i < hs.length; ++i) {
                            if (String(hs[i].protocol || "ssh") === "ssh") arr.push(hs[i]);
                        }
                        return arr;
                    }
                    textRole: "label"
                    displayText: count > 0 ? currentText : qsTr("请先添加 SSH 主机")
                }

                NetcattyButton {
                    text: sftpTab.connectingSftp ? qsTr("连接中...") : qsTr("连接 SFTP")
                    compact: true
                    variant: "primary"
                    enabled: !sftpTab.connectingSftp && sftpHostPicker.count > 0
                    cAccent: hostRoot.cAccent
                    cAccentHover: hostRoot.cAccentHover
                    onClicked: {
                        var item = sftpHostPicker.model[sftpHostPicker.currentIndex];
                        if (item && item.id) {
                            sftpTab.connectingSftp = true;
                            netcattyController.openSftpForHost(String(item.id));
                        }
                    }
                }

                NetcattyButton {
                    text: sftpTab.showHidden ? qsTr("隐藏点文件") : qsTr("显示隐藏文件")
                    compact: true
                    cBg: hostRoot.cCardAlt
                    cHover: hostRoot.cHover
                    cBorder: hostRoot.cBorder
                    cText: hostRoot.cText
                    onClicked: sftpTab.showHidden = !sftpTab.showHidden
                }
            }
        }

        // Dual Panes: Left = Local, Right = Remote SFTP
        RowLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 10

            // LEFT PANE: LOCAL FILESYSTEM
            Rectangle {
                Layout.fillWidth: true
                Layout.fillHeight: true
                radius: 11
                color: hostRoot.cCard
                border.width: 1
                border.color: hostRoot.cBorder

                ColumnLayout {
                    anchors.fill: parent
                    anchors.margins: 10
                    spacing: 8

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 6
                        Text { text: qsTr("本机文件"); font.pixelSize: 12; font.bold: true; color: hostRoot.cText }
                        NetcattyInput {
                            Layout.fillWidth: true
                            implicitHeight: 28
                            text: sftpTab.localPath
                            cBg: hostRoot.cCardAlt; cBorder: hostRoot.cBorder; cAccent: hostRoot.cAccent; cText: hostRoot.cText; cMuted: hostRoot.cMuted
                            onAccepted: netcattyController.listLocalDir(text)
                        }
                        NetcattyButton {
                            text: qsTr("上级"); compact: true
                            cBg: hostRoot.cCardAlt; cHover: hostRoot.cHover; cBorder: hostRoot.cBorder; cText: hostRoot.cText
                            onClicked: netcattyController.listLocalDir(H.parentLocalPath(sftpTab.localPath))
                        }
                        NetcattyButton {
                            text: qsTr("刷新"); compact: true
                            cBg: hostRoot.cCardAlt; cHover: hostRoot.cHover; cBorder: hostRoot.cBorder; cText: hostRoot.cText
                            onClicked: netcattyController.listLocalDir(sftpTab.localPath)
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 6
                        NetcattyInput {
                            Layout.fillWidth: true
                            implicitHeight: 28
                            placeholderText: qsTr("筛选本机文件...")
                            text: sftpTab.localFilter
                            cBg: hostRoot.cCardAlt; cBorder: hostRoot.cBorder; cAccent: hostRoot.cAccent; cText: hostRoot.cText; cMuted: hostRoot.cMuted
                            onTextChanged: sftpTab.localFilter = text
                        }
                        NetcattyButton {
                            text: qsTr("新建目录"); compact: true
                            cBg: hostRoot.cCardAlt; cHover: hostRoot.cHover; cBorder: hostRoot.cBorder; cText: hostRoot.cText
                            onClicked: hostRoot.openPromptRequested("local_mkdir", qsTr("新建本机目录"), qsTr("目录名称"), "", { basePath: sftpTab.localPath })
                        }
                        NetcattyButton {
                            text: qsTr("上传 →"); compact: true; variant: "primary"
                            enabled: sftpTab.activeSftpId.length > 0 && sftpTab.selectedLocalEntry !== null && !H.isEntryDirectory(sftpTab.selectedLocalEntry)
                            cAccent: hostRoot.cAccent; cAccentHover: hostRoot.cAccentHover
                            onClicked: {
                                var name = String(sftpTab.selectedLocalEntry.name || "");
                                var src = H.joinLocalPath(sftpTab.localPath, name);
                                var dst = H.joinUnixPath(sftpTab.remotePath, name);
                                netcattyController.transferUpload(sftpTab.activeSftpId, src, dst);
                            }
                        }
                    }

                    ListView {
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        clip: true
                        model: sftpTab.sortedLocal
                        ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }

                        delegate: Rectangle {
                            required property var modelData
                            readonly property bool isDir: H.isEntryDirectory(modelData)
                            readonly property bool isSel: sftpTab.selectedLocalEntry !== null && sftpTab.selectedLocalEntry.name === modelData.name
                            width: ListView.view.width
                            height: 32
                            radius: 6
                            color: isSel ? hostRoot.cCardSelected : (locMa.containsMouse ? hostRoot.cHover : "transparent")

                            MouseArea {
                                id: locMa
                                anchors.fill: parent
                                hoverEnabled: true
                                onClicked: sftpTab.selectedLocalEntry = modelData
                                onDoubleClicked: {
                                    if (isDir) {
                                        netcattyController.listLocalDir(H.joinLocalPath(sftpTab.localPath, modelData.name));
                                    } else if (sftpTab.activeSftpId.length > 0) {
                                        netcattyController.transferUpload(
                                            sftpTab.activeSftpId,
                                            H.joinLocalPath(sftpTab.localPath, modelData.name),
                                            H.joinUnixPath(sftpTab.remotePath, modelData.name)
                                        );
                                    }
                                }
                            }

                            RowLayout {
                                anchors.fill: parent; anchors.leftMargin: 8; anchors.rightMargin: 8; spacing: 8
                                Text {
                                    text: isDir ? "📁" : "📄"
                                    font.pixelSize: 12
                                }
                                Text {
                                    Layout.fillWidth: true
                                    text: String(modelData.name || "")
                                    font.pixelSize: 12
                                    font.weight: isDir ? Font.DemiBold : Font.Normal
                                    color: hostRoot.cText
                                    elide: Text.ElideRight
                                }
                                Text {
                                    text: isDir ? qsTr("目录") : H.formatBytes(modelData.size)
                                    font.family: hostRoot.monoFont
                                    font.pixelSize: 11
                                    color: hostRoot.cMuted
                                }
                            }
                        }
                    }
                }
            }

            // RIGHT PANE: REMOTE SFTP
            Rectangle {
                Layout.fillWidth: true
                Layout.fillHeight: true
                radius: 11
                color: hostRoot.cCard
                border.width: 1
                border.color: hostRoot.cBorder

                ColumnLayout {
                    anchors.fill: parent
                    anchors.margins: 10
                    spacing: 8

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 6
                        Text { text: qsTr("远程 SFTP"); font.pixelSize: 12; font.bold: true; color: hostRoot.cText }
                        NetcattyInput {
                            Layout.fillWidth: true
                            implicitHeight: 28
                            enabled: sftpTab.activeSftpId.length > 0
                            text: sftpTab.remotePath
                            cBg: hostRoot.cCardAlt; cBorder: hostRoot.cBorder; cAccent: hostRoot.cAccent; cText: hostRoot.cText; cMuted: hostRoot.cMuted
                            onAccepted: if (sftpTab.activeSftpId) netcattyController.listSftp(sftpTab.activeSftpId, text)
                        }
                        NetcattyButton {
                            text: qsTr("上级"); compact: true
                            enabled: sftpTab.activeSftpId.length > 0
                            cBg: hostRoot.cCardAlt; cHover: hostRoot.cHover; cBorder: hostRoot.cBorder; cText: hostRoot.cText
                            onClicked: netcattyController.listSftp(sftpTab.activeSftpId, H.parentUnixPath(sftpTab.remotePath))
                        }
                        NetcattyButton {
                            text: qsTr("刷新"); compact: true
                            enabled: sftpTab.activeSftpId.length > 0
                            cBg: hostRoot.cCardAlt; cHover: hostRoot.cHover; cBorder: hostRoot.cBorder; cText: hostRoot.cText
                            onClicked: netcattyController.listSftp(sftpTab.activeSftpId, sftpTab.remotePath)
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 6
                        NetcattyInput {
                            Layout.fillWidth: true
                            implicitHeight: 28
                            placeholderText: qsTr("筛选远程文件...")
                            text: sftpTab.remoteFilter
                            cBg: hostRoot.cCardAlt; cBorder: hostRoot.cBorder; cAccent: hostRoot.cAccent; cText: hostRoot.cText; cMuted: hostRoot.cMuted
                            onTextChanged: sftpTab.remoteFilter = text
                        }
                        NetcattyButton {
                            text: qsTr("← 下载"); compact: true; variant: "primary"
                            enabled: sftpTab.activeSftpId.length > 0 && sftpTab.selectedRemoteEntry !== null && !H.isEntryDirectory(sftpTab.selectedRemoteEntry)
                            cAccent: hostRoot.cAccent; cAccentHover: hostRoot.cAccentHover
                            onClicked: {
                                var name = String(sftpTab.selectedRemoteEntry.name || "");
                                netcattyController.transferDownload(
                                    sftpTab.activeSftpId,
                                    H.joinUnixPath(sftpTab.remotePath, name),
                                    H.joinLocalPath(sftpTab.localPath, name)
                                );
                            }
                        }
                        NetcattyButton {
                            text: qsTr("编辑"); compact: true
                            enabled: sftpTab.activeSftpId.length > 0 && sftpTab.selectedRemoteEntry !== null && !H.isEntryDirectory(sftpTab.selectedRemoteEntry)
                            cBg: hostRoot.cCardAlt; cHover: hostRoot.cHover; cBorder: hostRoot.cBorder; cText: hostRoot.cText
                            onClicked: {
                                var full = H.joinUnixPath(sftpTab.remotePath, sftpTab.selectedRemoteEntry.name);
                                netcattyController.readSftpText(sftpTab.activeSftpId, full);
                            }
                        }
                        NetcattyButton {
                            text: qsTr("新建目录"); compact: true
                            enabled: sftpTab.activeSftpId.length > 0
                            cBg: hostRoot.cCardAlt; cHover: hostRoot.cHover; cBorder: hostRoot.cBorder; cText: hostRoot.cText
                            onClicked: hostRoot.openPromptRequested("sftp_mkdir", qsTr("新建远程目录"), qsTr("目录名称"), "", { sftpId: sftpTab.activeSftpId, basePath: sftpTab.remotePath })
                        }
                        NetcattyButton {
                            text: qsTr("删"); compact: true; variant: "ghost"
                            enabled: sftpTab.activeSftpId.length > 0 && sftpTab.selectedRemoteEntry !== null
                            cHover: hostRoot.cDangerSoft; cText: hostRoot.cDanger
                            onClicked: {
                                var full = H.joinUnixPath(sftpTab.remotePath, sftpTab.selectedRemoteEntry.name);
                                netcattyController.deleteSftp(sftpTab.activeSftpId, full);
                            }
                        }
                    }

                    Item {
                        Layout.fillWidth: true
                        Layout.fillHeight: true

                        ListView {
                            anchors.fill: parent
                            visible: sftpTab.activeSftpId.length > 0
                            clip: true
                            model: sftpTab.sortedRemote
                            ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }

                            delegate: Rectangle {
                                required property var modelData
                                readonly property bool isDir: H.isEntryDirectory(modelData)
                                readonly property bool isSel: sftpTab.selectedRemoteEntry !== null && sftpTab.selectedRemoteEntry.name === modelData.name
                                width: ListView.view.width
                                height: 32
                                radius: 6
                                color: isSel ? hostRoot.cCardSelected : (remMa.containsMouse ? hostRoot.cHover : "transparent")

                                MouseArea {
                                    id: remMa
                                    anchors.fill: parent
                                    hoverEnabled: true
                                    onClicked: sftpTab.selectedRemoteEntry = modelData
                                    onDoubleClicked: {
                                        var full = H.joinUnixPath(sftpTab.remotePath, modelData.name);
                                        if (isDir) netcattyController.listSftp(sftpTab.activeSftpId, full);
                                        else netcattyController.readSftpText(sftpTab.activeSftpId, full);
                                    }
                                }

                                RowLayout {
                                    anchors.fill: parent; anchors.leftMargin: 8; anchors.rightMargin: 8; spacing: 8
                                    Text { text: isDir ? "📁" : "📄"; font.pixelSize: 12 }
                                    Text {
                                        Layout.fillWidth: true
                                        text: String(modelData.name || "")
                                        font.pixelSize: 12
                                        font.weight: isDir ? Font.DemiBold : Font.Normal
                                        color: hostRoot.cText
                                        elide: Text.ElideRight
                                    }
                                    Text {
                                        text: String(modelData.permissions || "")
                                        font.family: hostRoot.monoFont
                                        font.pixelSize: 10
                                        color: hostRoot.cMuted
                                    }
                                    Text {
                                        text: isDir ? qsTr("目录") : H.formatBytes(modelData.size)
                                        font.family: hostRoot.monoFont
                                        font.pixelSize: 11
                                        color: hostRoot.cMuted
                                    }
                                }
                            }
                        }

                        ColumnLayout {
                            visible: sftpTab.activeSftpId.length === 0
                            anchors.centerIn: parent
                            spacing: 8
                            Text {
                                Layout.alignment: Qt.AlignHCenter
                                text: sftpTab.connectingSftp ? qsTr("正在建立 SFTP 通道...") : qsTr("尚未连接远程 SFTP 主机")
                                font.pixelSize: 14
                                font.bold: true
                                color: hostRoot.cText
                            }
                            Text {
                                Layout.alignment: Qt.AlignHCenter
                                text: qsTr("请在右上角选择 SSH 主机并点击「连接 SFTP」，或从已连接的终端工具栏直接打开。")
                                font.pixelSize: 12
                                color: hostRoot.cMuted
                            }
                        }
                    }
                }
            }
        }

        // Bottom Live Transfer Queue Strip
        Rectangle {
            visible: hostRoot.transfersList.length > 0
            Layout.fillWidth: true
            implicitHeight: Math.min(110, 32 + hostRoot.transfersList.length * 26)
            radius: 10
            color: hostRoot.cCard
            border.width: 1
            border.color: hostRoot.cBorder

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: 8
                spacing: 4

                Text {
                    text: qsTr("传输队列 (") + hostRoot.transfersList.length + ")"
                    font.pixelSize: 11
                    font.bold: true
                    color: hostRoot.cTextSec
                }

                ListView {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    clip: true
                    model: hostRoot.transfersList
                    delegate: RowLayout {
                        required property var modelData
                        width: ListView.view.width
                        height: 24
                        spacing: 8
                        Text {
                            text: modelData.direction === "upload" ? qsTr("↑ 上传") : qsTr("↓ 下载")
                            font.pixelSize: 11
                            font.bold: true
                            color: modelData.direction === "upload" ? hostRoot.cAccent : hostRoot.cSuccess
                        }
                        Text {
                            Layout.fillWidth: true
                            text: String(modelData.fileName || "")
                            font.pixelSize: 11
                            color: hostRoot.cText
                            elide: Text.ElideMiddle
                        }
                        Text {
                            font.family: hostRoot.monoFont
                            font.pixelSize: 11
                            color: modelData.type === "error" ? hostRoot.cDanger : hostRoot.cMuted
                            text: modelData.type === "complete"
                                ? qsTr("已完成 · ") + H.formatBytes(modelData.totalBytes)
                                : (modelData.type === "error"
                                    ? String(modelData.error || qsTr("失败"))
                                    : (H.formatBytes(modelData.transferred) + " / " + H.formatBytes(modelData.totalBytes)))
                        }
                    }
                }
            }
        }
    }
}
