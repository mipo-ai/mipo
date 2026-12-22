import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import Mipo.Terminal 1.0

Item {
    id: termTab
    required property var hostRoot
    readonly property var netcattyController: hostRoot ? hostRoot.ctl : null

    property bool showSnippetsDrawer: false
    property string terminalTheme: "auto"
    property int terminalFontSize: 13
    property var currentStats: ({})

    readonly property var activeSessionObj: {
        var list = hostRoot.sessionsList || [];
        for (var i = 0; i < list.length; ++i) {
            if (list[i] && String(list[i].sessionId) === hostRoot.activeSessionId) return list[i];
        }
        return null;
    }

    function attachCurrentSession() {
        if (typeof netcattyController === "undefined") return;
        if (hostRoot.activeSessionId && hostRoot.activeSessionId.length > 0) {
            netcattyController.attachTerminal(hostRoot.activeSessionId, terminalCanvas);
            terminalCanvas.forceActiveFocus();
        }
    }

    Connections {
        target: hostRoot
        function onActiveSessionIdChanged() {
            termTab.currentStats = ({});
            termTab.attachCurrentSession();
        }
    }

    Connections {
        target: typeof netcattyController !== "undefined" ? netcattyController : null
        function onServerStatsReceived(sid, stats) {
            if (sid === hostRoot.activeSessionId) {
                termTab.currentStats = stats || ({});
            }
        }
    }

    Timer {
        interval: 6000
        repeat: true
        running: termTab.visible
            && termTab.activeSessionObj !== null
            && String(termTab.activeSessionObj.protocol || "") === "ssh"
            && String(termTab.activeSessionObj.status || "") === "connected"
        onTriggered: {
            if (typeof netcattyController !== "undefined" && hostRoot.activeSessionId) {
                netcattyController.fetchServerStats(hostRoot.activeSessionId);
            }
        }
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        // Session Tab Strip
        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 40
            color: hostRoot.cSidebar

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 10
                anchors.rightMargin: 10
                spacing: 6

                Flickable {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    contentWidth: tabRow.implicitWidth
                    contentHeight: height
                    clip: true

                    Row {
                        id: tabRow
                        anchors.verticalCenter: parent.verticalCenter
                        spacing: 6

                        Repeater {
                            model: hostRoot.sessionsList
                            delegate: Rectangle {
                                required property var modelData
                                readonly property string sid: String(modelData.sessionId || "")
                                readonly property bool isActive: sid === hostRoot.activeSessionId
                                readonly property string status: String(modelData.status || "connected")

                                height: 30
                                width: Math.min(220, tabInner.implicitWidth + 20)
                                radius: 8
                                color: isActive ? hostRoot.cCard : "transparent"
                                border.width: isActive ? 1 : 0
                                border.color: hostRoot.cBorder

                                MouseArea {
                                    anchors.fill: parent
                                    cursorShape: Qt.PointingHandCursor
                                    onClicked: hostRoot.activeSessionId = sid
                                }

                                RowLayout {
                                    id: tabInner
                                    anchors.fill: parent
                                    anchors.leftMargin: 9
                                    anchors.rightMargin: 6
                                    spacing: 6

                                    Rectangle {
                                        width: 7; height: 7; radius: 4
                                        color: status === "connected" ? hostRoot.cSuccess
                                            : (status === "connecting" ? hostRoot.cWarning : hostRoot.cDanger)
                                    }

                                    Text {
                                        Layout.fillWidth: true
                                        text: String(modelData.label || sid)
                                        font.pixelSize: 12
                                        font.weight: isActive ? Font.DemiBold : Font.Normal
                                        color: isActive ? hostRoot.cText : hostRoot.cMuted
                                        elide: Text.ElideRight
                                    }

                                    Rectangle {
                                        width: 18; height: 18; radius: 5
                                        color: closeMa.containsMouse ? hostRoot.cDangerSoft : "transparent"
                                        Text {
                                            anchors.centerIn: parent
                                            text: "×"
                                            font.pixelSize: 13
                                            color: closeMa.containsMouse ? hostRoot.cDanger : hostRoot.cMuted
                                        }
                                        MouseArea {
                                            id: closeMa
                                            anchors.fill: parent
                                            hoverEnabled: true
                                            cursorShape: Qt.PointingHandCursor
                                            onClicked: function(m) {
                                                m.accepted = true;
                                                hostRoot.closeSessionRequested(sid);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                NetcattyButton {
                    text: qsTr("+ 本机终端")
                    compact: true
                    cBg: hostRoot.cCard
                    cHover: hostRoot.cHover
                    cBorder: hostRoot.cBorder
                    cText: hostRoot.cText
                    onClicked: hostRoot.openLocalTerminalRequested()
                }
            }

            Rectangle {
                anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom
                height: 1; color: hostRoot.cBorder
            }
        }

        // Terminal Action Toolbar
        Rectangle {
            visible: hostRoot.activeSessionId.length > 0
            Layout.fillWidth: true
            Layout.preferredHeight: 38
            color: hostRoot.cCard

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 12
                anchors.rightMargin: 12
                spacing: 6

                Text {
                    text: termTab.activeSessionObj
                        ? ((termTab.activeSessionObj.protocol === "local" ? qsTr("本机 PTY")
                            : (String(termTab.activeSessionObj.protocol || "ssh").toUpperCase() + " · "
                               + (termTab.activeSessionObj.username ? (termTab.activeSessionObj.username + "@") : "")
                               + String(termTab.activeSessionObj.hostname || "")))
                           + "  [" + terminalCanvas.cols + "×" + terminalCanvas.rows + "]")
                        : ""
                    font.family: hostRoot.monoFont
                    font.pixelSize: 11
                    color: hostRoot.cMuted
                }

                // Live SSH CPU / Memory stats pill when available
                Rectangle {
                    visible: termTab.currentStats && (termTab.currentStats.cpuPercent !== undefined || termTab.currentStats.memPercent !== undefined)
                    height: 22
                    width: statsText.implicitWidth + 14
                    radius: 11
                    color: hostRoot.cSuccessSoft
                    Text {
                        id: statsText
                        anchors.centerIn: parent
                        font.family: hostRoot.monoFont
                        font.pixelSize: 10
                        color: hostRoot.cSuccess
                        text: {
                            var s = termTab.currentStats || {};
                            var parts = [];
                            if (s.cpuPercent !== undefined) parts.push("CPU " + Math.round(Number(s.cpuPercent)) + "%");
                            if (s.memPercent !== undefined) parts.push("MEM " + Math.round(Number(s.memPercent)) + "%");
                            if (s.diskPercent !== undefined) parts.push("DISK " + Math.round(Number(s.diskPercent)) + "%");
                            return parts.join(" · ");
                        }
                    }
                }

                Item { Layout.fillWidth: true }

                NetcattyButton {
                    visible: termTab.activeSessionObj !== null && String(termTab.activeSessionObj.protocol || "") === "ssh"
                    text: qsTr("打开 SFTP")
                    compact: true
                    cBg: hostRoot.cCardAlt
                    cHover: hostRoot.cHover
                    cBorder: hostRoot.cBorder
                    cText: hostRoot.cAccent
                    onClicked: hostRoot.openSftpSessionRequested(hostRoot.activeSessionId)
                }

                NetcattyButton {
                    text: qsTr("复制")
                    compact: true
                    enabled: terminalCanvas.hasSelection
                    cBg: hostRoot.cCardAlt
                    cHover: hostRoot.cHover
                    cBorder: hostRoot.cBorder
                    cText: hostRoot.cText
                    onClicked: terminalCanvas.copySelection()
                }
                NetcattyButton {
                    text: qsTr("粘贴")
                    compact: true
                    cBg: hostRoot.cCardAlt
                    cHover: hostRoot.cHover
                    cBorder: hostRoot.cBorder
                    cText: hostRoot.cText
                    onClicked: terminalCanvas.pasteClipboard()
                }
                NetcattyButton {
                    text: "Ctrl+C"
                    compact: true
                    cBg: hostRoot.cCardAlt
                    cHover: hostRoot.cHover
                    cBorder: hostRoot.cBorder
                    cText: hostRoot.cText
                    onClicked: terminalCanvas.sendSpecialKey("ctrl+c")
                }
                NetcattyButton {
                    text: qsTr("清屏")
                    compact: true
                    cBg: hostRoot.cCardAlt
                    cHover: hostRoot.cHover
                    cBorder: hostRoot.cBorder
                    cText: hostRoot.cText
                    onClicked: terminalCanvas.clear()
                }
                NetcattyButton {
                    text: "A-"
                    compact: true
                    cBg: hostRoot.cCardAlt
                    cHover: hostRoot.cHover
                    cBorder: hostRoot.cBorder
                    cText: hostRoot.cText
                    onClicked: termTab.terminalFontSize = Math.max(10, termTab.terminalFontSize - 1)
                }
                NetcattyButton {
                    text: "A+"
                    compact: true
                    cBg: hostRoot.cCardAlt
                    cHover: hostRoot.cHover
                    cBorder: hostRoot.cBorder
                    cText: hostRoot.cText
                    onClicked: termTab.terminalFontSize = Math.min(24, termTab.terminalFontSize + 1)
                }

                ComboBox {
                    id: themeCombo
                    Layout.preferredWidth: 112
                    implicitHeight: 28
                    model: [
                        { id: "auto", label: qsTr("跟随外观") },
                        { id: "obsidian", label: "Obsidian" },
                        { id: "light", label: qsTr("浅色陶瓷") },
                        { id: "catppuccin", label: "Catppuccin" },
                        { id: "dracula", label: "Dracula" },
                        { id: "tokyonight", label: "Tokyo Night" },
                        { id: "solarized", label: "Solarized" }
                    ]
                    textRole: "label"
                    onActivated: termTab.terminalTheme = model[currentIndex].id
                }

                NetcattyButton {
                    text: termTab.showSnippetsDrawer ? qsTr("收起片段") : qsTr("命令片段")
                    compact: true
                    variant: termTab.showSnippetsDrawer ? "primary" : "default"
                    cBg: hostRoot.cCardAlt
                    cHover: hostRoot.cHover
                    cBorder: hostRoot.cBorder
                    cText: hostRoot.cText
                    cAccent: hostRoot.cAccent
                    cAccentHover: hostRoot.cAccentHover
                    onClicked: termTab.showSnippetsDrawer = !termTab.showSnippetsDrawer
                }
            }

            Rectangle {
                anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom
                height: 1; color: hostRoot.cBorder
            }
        }

        // Main Terminal Canvas + Optional Snippets Drawer
        RowLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 0

            Item {
                Layout.fillWidth: true
                Layout.fillHeight: true

                TerminalCanvas {
                    id: terminalCanvas
                    anchors.fill: parent
                    visible: hostRoot.activeSessionId.length > 0
                    fontFamily: hostRoot.monoFont
                    fontSize: termTab.terminalFontSize
                    themeName: termTab.terminalTheme
                    darkMode: hostRoot.isDark
                    onInputBase64: function(b64) {
                        if (netcattyController && hostRoot.activeSessionId) {
                            netcattyController.sendSessionBase64(hostRoot.activeSessionId, b64);
                        }
                    }
                    onGridSizeChanged: function(c, r) {
                        if (typeof netcattyController !== "undefined" && hostRoot.activeSessionId) {
                            netcattyController.resizeSession(hostRoot.activeSessionId, c, r);
                        }
                    }
                }

                // Empty terminal workspace placeholder
                Rectangle {
                    visible: hostRoot.activeSessionId.length === 0
                    anchors.fill: parent
                    color: hostRoot.cBg

                    ColumnLayout {
                        anchors.centerIn: parent
                        spacing: 12

                        Text {
                            Layout.alignment: Qt.AlignHCenter
                            text: qsTr("当前没有打开的终端会话")
                            font.pixelSize: 16
                            font.bold: true
                            color: hostRoot.cText
                        }
                        Text {
                            Layout.alignment: Qt.AlignHCenter
                            text: qsTr("从主机资产双击连接 SSH/Telnet 服务器，或直接新建一个原生本机终端。")
                            font.pixelSize: 12
                            color: hostRoot.cMuted
                        }
                        RowLayout {
                            Layout.alignment: Qt.AlignHCenter
                            spacing: 10
                            NetcattyButton {
                                text: qsTr("+ 新建本机终端")
                                variant: "primary"
                                cAccent: hostRoot.cAccent
                                cAccentHover: hostRoot.cAccentHover
                                onClicked: hostRoot.openLocalTerminalRequested()
                            }
                            NetcattyButton {
                                text: qsTr("返回主机资产")
                                cBg: hostRoot.cCard
                                cHover: hostRoot.cHover
                                cBorder: hostRoot.cBorder
                                cText: hostRoot.cText
                                onClicked: hostRoot.activeNav = 0
                            }
                        }
                    }
                }
            }

            // Right Snippets Drawer
            Rectangle {
                visible: termTab.showSnippetsDrawer && hostRoot.activeSessionId.length > 0
                Layout.preferredWidth: 270
                Layout.fillHeight: true
                color: hostRoot.cSidebar

                Rectangle {
                    anchors.left: parent.left; anchors.top: parent.top; anchors.bottom: parent.bottom
                    width: 1; color: hostRoot.cBorder
                }

                ColumnLayout {
                    anchors.fill: parent
                    anchors.margins: 10
                    spacing: 8

                    RowLayout {
                        Layout.fillWidth: true
                        Text {
                            Layout.fillWidth: true
                            text: qsTr("快捷命令片段")
                            font.pixelSize: 13
                            font.bold: true
                            color: hostRoot.cText
                        }
                        NetcattyButton {
                            text: qsTr("管理")
                            compact: true
                            cBg: hostRoot.cCard
                            cHover: hostRoot.cHover
                            cBorder: hostRoot.cBorder
                            cText: hostRoot.cText
                            onClicked: hostRoot.activeNav = 4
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
                            height: snipCol.implicitHeight + 16
                            radius: 9
                            color: snipMa.containsMouse ? hostRoot.cCardAlt : hostRoot.cCard
                            border.width: 1
                            border.color: snipMa.containsMouse ? hostRoot.cAccent : hostRoot.cBorder

                            MouseArea {
                                id: snipMa
                                anchors.fill: parent
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                onClicked: {
                                    if (typeof netcattyController !== "undefined" && hostRoot.activeSessionId) {
                                        netcattyController.sendSessionText(hostRoot.activeSessionId, String(modelData.command || "") + "\r");
                                        terminalCanvas.forceActiveFocus();
                                    }
                                }
                            }

                            ColumnLayout {
                                id: snipCol
                                anchors.fill: parent
                                anchors.margins: 8
                                spacing: 4
                                Text {
                                    Layout.fillWidth: true
                                    text: String(modelData.name || qsTr("未命名片段"))
                                    font.pixelSize: 12
                                    font.bold: true
                                    color: hostRoot.cText
                                    elide: Text.ElideRight
                                }
                                Text {
                                    Layout.fillWidth: true
                                    text: String(modelData.command || "")
                                    font.family: hostRoot.monoFont
                                    font.pixelSize: 11
                                    color: hostRoot.cMuted
                                    elide: Text.ElideRight
                                    maximumLineCount: 2
                                    wrapMode: Text.WrapAnywhere
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
