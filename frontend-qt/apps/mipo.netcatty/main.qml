import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Rectangle {
    id: root
    property var appManifest: ({})
    signal notifyRequested(string message)

    readonly property bool isDark: typeof themeManager !== "undefined" ? themeManager.dark : true
    readonly property var tc: (typeof themeManager !== "undefined" && themeManager.colors) ? themeManager.colors : ({})
    readonly property color cBg: tc.canvas || (isDark ? "#070B16" : "#F3F6FC")
    readonly property color cSidebar: tc.sidebar || (isDark ? "#090E1C" : "#F6F8FD")
    readonly property color cCard: tc.surface || (isDark ? "#0E1529" : "#FFFFFF")
    readonly property color cCardAlt: tc.surfaceRaised || (isDark ? "#131C35" : "#F7F9FE")
    readonly property color cCardSelected: tc.accentSurfaceStrong || (isDark ? "#1C2A57" : "#DDE5FF")
    readonly property color cHover: tc.hover || (isDark ? "#1A2544" : "#E8EEFA")
    readonly property color cBorder: tc.border || (isDark ? "#202C4D" : "#DDE4F2")
    readonly property color cText: tc.text || (isDark ? "#F3F6FE" : "#0F172A")
    readonly property color cTextSec: tc.textSecondary || (isDark ? "#CBD5EC" : "#36425C")
    readonly property color cMuted: tc.muted || (isDark ? "#8A99BC" : "#61708F")
    readonly property color cAccent: tc.accent || (isDark ? "#6382FF" : "#3D5AF1")
    readonly property color cAccentHover: tc.accentHover || (isDark ? "#7B97FF" : "#2F4AE0")
    readonly property color cAccentSoft: tc.accentSurface || (isDark ? "#141D3D" : "#EDF1FF")
    readonly property color cSuccess: tc.success || (isDark ? "#42C49E" : "#1D8A6B")
    readonly property color cSuccessSoft: tc.successSurface || (isDark ? "#0F2426" : "#E8F7F2")
    readonly property color cWarning: tc.warning || (isDark ? "#F5C469" : "#B87A14")
    readonly property color cWarningSoft: tc.warningSurface || (isDark ? "#241D14" : "#FDF5E4")
    readonly property color cDanger: tc.danger || (isDark ? "#E86A7D" : "#C83E52")
    readonly property color cDangerSoft: tc.dangerSurface || (isDark ? "#281520" : "#FCECEF")
    readonly property string monoFont: Qt.platform.os === "osx" ? "Menlo" : (Qt.platform.os === "windows" ? "Consolas" : "DejaVu Sans Mono")

    color: cBg
    clip: true

    // 0: 主机资产, 1: 终端工作台, 2: 双栏 SFTP, 3: 端口转发, 4: 密钥与片段
    property int activeNav: 0
    property string activeSessionId: ""
    property string toastText: ""
    property bool toastError: false

    NetcattySidecarBridge { id: netcattyController }
    readonly property var ctl: netcattyController

    readonly property bool engineReady: netcattyController.engineReady
    readonly property string engineError: netcattyController.engineError
    readonly property var hostsList: netcattyController.hosts
    readonly property var keysList: netcattyController.keys
    readonly property var snippetsList: netcattyController.snippets
    readonly property var portForwardsList: netcattyController.portForwards
    readonly property var sessionsList: netcattyController.activeSessions
    readonly property var transfersList: netcattyController.transfers

    function showToast(msg, isErr) {
        toastText = String(msg || "");
        toastError = Boolean(isErr);
        toastTimer.restart();
        if (toastText) notifyRequested(toastText);
    }

    function connectHostRequested(hostId) {
        if (typeof netcattyController === "undefined") return;
        netcattyController.connectHost(hostId, 110, 32);
        activeNav = 1;
    }

    function quickConnectRequested(spec, pw, proto) {
        if (typeof netcattyController === "undefined") return;
        netcattyController.quickConnect(spec, pw, proto, 110, 32);
        activeNav = 1;
    }

    function openLocalTerminalRequested() {
        if (typeof netcattyController === "undefined") return;
        netcattyController.openLocalTerminal("", "", 110, 32);
        activeNav = 1;
    }

    function closeSessionRequested(sid) {
        if (typeof netcattyController === "undefined") return;
        netcattyController.closeSession(sid);
        if (activeSessionId === sid) {
            var remaining = netcattyController.activeSessions || [];
            activeSessionId = remaining.length > 0 ? String(remaining[remaining.length - 1].sessionId || "") : "";
        }
    }

    function openSftpHostRequested(hostId) {
        if (typeof netcattyController === "undefined") return;
        activeNav = 2;
        sftpTab.connectingSftp = true;
        netcattyController.openSftpForHost(hostId);
    }

    function openSftpSessionRequested(sessionId) {
        if (typeof netcattyController === "undefined") return;
        activeNav = 2;
        sftpTab.connectingSftp = true;
        netcattyController.openSftpForSession(sessionId);
    }

    function openHostEditorRequested(hostObj) {
        dialogs.openHostModal(hostObj);
    }

    function deleteHostRequested(hostId) {
        if (typeof netcattyController === "undefined") return;
        if (netcattyController.deleteHost(hostId)) showToast(qsTr("已删除主机配置"), false);
    }

    function importSshConfigRequested() {
        if (typeof netcattyController === "undefined") return;
        netcattyController.importSshConfig();
    }

    function openPromptRequested(kind, title, placeholder, initial, ctx) {
        dialogs.openInputPrompt(kind, title, placeholder, initial, ctx);
    }

    Component.onCompleted: {
        if (typeof netcattyController !== "undefined") {
            netcattyController.ensureStarted();
        }
    }

    Connections {
        target: typeof netcattyController !== "undefined" ? netcattyController : null
        function onSessionOpened(sid, info) {
            root.activeSessionId = sid;
            root.activeNav = 1;
        }
        function onToastMessage(msg, isErr) {
            root.showToast(msg, isErr);
        }
    }

    Timer {
        id: toastTimer
        interval: 4000
        onTriggered: root.toastText = ""
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        // Top MIPO Sub-App Navigation Bar (identical visual language to DevProxy / GCompute / Sniffer)
        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 50
            color: root.cCard

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 16
                anchors.rightMargin: 16
                spacing: 10

                // App Identity
                Rectangle {
                    width: 28; height: 28; radius: 8
                    color: root.cAccent
                    Text {
                        anchors.centerIn: parent
                        text: ">_"
                        font.family: root.monoFont
                        font.pixelSize: 11
                        font.bold: true
                        color: "#FFFFFF"
                    }
                }

                Text {
                    text: qsTr("MIPO 终端")
                    font.pixelSize: 14
                    font.bold: true
                    color: root.cText
                }

                // Segmented Navigation Tabs
                Rectangle {
                    height: 34
                    width: navRow.implicitWidth + 8
                    radius: 9
                    color: root.cCardAlt
                    border.width: 1
                    border.color: root.cBorder

                    Row {
                        id: navRow
                        anchors.centerIn: parent
                        spacing: 4

                        Repeater {
                            model: [
                                { idx: 0, label: qsTr("主机资产"), badge: root.hostsList.length },
                                { idx: 1, label: qsTr("终端工作台"), badge: root.sessionsList.length },
                                { idx: 2, label: qsTr("双栏 SFTP"), badge: 0 },
                                { idx: 3, label: qsTr("端口转发"), badge: root.portForwardsList.length },
                                { idx: 4, label: qsTr("密钥与片段"), badge: 0 }
                            ]
                            delegate: Rectangle {
                                required property var modelData
                                readonly property bool selected: root.activeNav === modelData.idx
                                height: 26
                                width: navLabel.implicitWidth + (modelData.badge > 0 ? 34 : 20)
                                radius: 7
                                color: selected ? root.cAccent : (navMa.containsMouse ? root.cHover : "transparent")

                                Row {
                                    anchors.centerIn: parent
                                    spacing: 5
                                    Text {
                                        id: navLabel
                                        text: modelData.label
                                        font.pixelSize: 12
                                        font.weight: selected ? Font.DemiBold : Font.Medium
                                        color: selected ? "#FFFFFF" : root.cTextSec
                                    }
                                    Rectangle {
                                        visible: modelData.badge > 0
                                        height: 16; width: Math.max(16, badgeTxt.implicitWidth + 8); radius: 8
                                        anchors.verticalCenter: parent.verticalCenter
                                        color: selected ? "#33FFFFFF" : root.cAccentSoft
                                        Text {
                                            id: badgeTxt
                                            anchors.centerIn: parent
                                            text: String(modelData.badge)
                                            font.pixelSize: 10; font.bold: true
                                            color: selected ? "#FFFFFF" : root.cAccent
                                        }
                                    }
                                }
                                MouseArea {
                                    id: navMa
                                    anchors.fill: parent
                                    hoverEnabled: true
                                    cursorShape: Qt.PointingHandCursor
                                    onClicked: root.activeNav = modelData.idx
                                }
                            }
                        }
                    }
                }

                Item { Layout.fillWidth: true }

                // Engine Status Pill
                Rectangle {
                    height: 24
                    width: engRow.implicitWidth + 16
                    radius: 12
                    color: root.engineReady ? root.cSuccessSoft : (root.engineError ? root.cDangerSoft : root.cWarningSoft)
                    Row {
                        id: engRow
                        anchors.centerIn: parent
                        spacing: 6
                        Rectangle {
                            width: 7; height: 7; radius: 4; anchors.verticalCenter: parent.verticalCenter
                            color: root.engineReady ? root.cSuccess : (root.engineError ? root.cDanger : root.cWarning)
                        }
                        Text {
                            text: root.engineReady ? qsTr("原生引擎就绪") : (root.engineError ? qsTr("引擎异常") : qsTr("正在启动引擎..."))
                            font.pixelSize: 11
                            color: root.engineReady ? root.cSuccess : (root.engineError ? root.cDanger : root.cWarning)
                        }
                    }
                }

                NetcattyButton {
                    text: qsTr("+ 本机终端")
                    compact: true
                    variant: "primary"
                    cAccent: root.cAccent
                    cAccentHover: root.cAccentHover
                    onClicked: root.openLocalTerminalRequested()
                }
            }

            Rectangle {
                anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom
                height: 1; color: root.cBorder
            }
        }

        // Toast Banner
        Rectangle {
            visible: root.toastText.length > 0
            Layout.fillWidth: true
            Layout.preferredHeight: 32
            color: root.toastError ? root.cDangerSoft : root.cAccentSoft

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 16
                anchors.rightMargin: 12
                Text {
                    Layout.fillWidth: true
                    text: root.toastText
                    font.pixelSize: 12
                    color: root.toastError ? root.cDanger : root.cAccent
                    elide: Text.ElideRight
                }
                NetcattyButton {
                    text: qsTr("关闭"); compact: true; variant: "ghost"
                    cHover: root.cHover; cText: root.cMuted
                    onClicked: root.toastText = ""
                }
            }
        }

        // Content Stack
        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true

            NetcattyHostsTab {
                id: hostsTab
                anchors.fill: parent
                visible: root.activeNav === 0
                hostRoot: root
            }

            NetcattyTerminalTab {
                id: terminalTab
                anchors.fill: parent
                visible: root.activeNav === 1
                hostRoot: root
            }

            NetcattySftpTab {
                id: sftpTab
                anchors.fill: parent
                visible: root.activeNav === 2
                hostRoot: root
            }

            NetcattyForwardTab {
                id: forwardTab
                anchors.fill: parent
                visible: root.activeNav === 3
                hostRoot: root
            }

            NetcattyKeysTab {
                id: keysTab
                anchors.fill: parent
                visible: root.activeNav === 4
                hostRoot: root
            }
        }
    }

    // Modal Overlays
    NetcattyDialogs {
        id: dialogs
        hostRoot: root
    }
}
