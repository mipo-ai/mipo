import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Rectangle {
    id: modeBar
    required property var remote

    function shortProjectDir() {
        var p = String(modeBar.remote.currentProjectDir || "").trim();
        if (!p) return "";
        var segs = p.split(/[\\/]+/).filter(function(s) { return s.length > 0; });
        return segs.length > 0 ? segs[segs.length - 1] : p;
    }

    Layout.fillWidth: true
    Layout.preferredHeight: 42
    color: modeBar.remote.cPanel

    Rectangle {
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        height: 1
        color: modeBar.remote.cBorder
    }

    RowLayout {
        anchors.fill: parent
        anchors.leftMargin: 12
        anchors.rightMargin: 12
        spacing: 8

        // Segmented 4-Mode Switcher
        Rectangle {
            Layout.preferredHeight: 30
            implicitWidth: segRow.implicitWidth + 6
            radius: 8
            color: modeBar.remote.cPanelAlt
            border.width: 1
            border.color: modeBar.remote.cBorder

            RowLayout {
                id: segRow
                anchors.centerIn: parent
                spacing: 2

                RemoteButton {
                    remote: modeBar.remote
                    text: qsTr("🖥 远程桌面")
                    compact: true
                    variant: modeBar.remote.viewMode === "window" ? "primary" : "ghost"
                    activeState: modeBar.remote.viewMode === "window"
                    onClicked: modeBar.remote.switchViewMode("window")
                }
                RemoteButton {
                    remote: modeBar.remote
                    text: qsTr("终端")
                    compact: true
                    variant: modeBar.remote.viewMode === "terminal" ? "primary" : "ghost"
                    activeState: modeBar.remote.viewMode === "terminal"
                    onClicked: modeBar.remote.switchViewMode("terminal")
                }
                RemoteButton {
                    remote: modeBar.remote
                    text: qsTr("对话")
                    compact: true
                    variant: modeBar.remote.viewMode === "agent" ? "primary" : "ghost"
                    activeState: modeBar.remote.viewMode === "agent"
                    onClicked: modeBar.remote.switchViewMode("agent")
                }
                RemoteButton {
                    remote: modeBar.remote
                    text: modeBar.remote.gitTotalChanged > 0
                        ? (qsTr("Diff (") + modeBar.remote.gitTotalChanged + ")")
                        : qsTr("Diff")
                    compact: true
                    variant: modeBar.remote.viewMode === "diff" ? "primary" : "ghost"
                    activeState: modeBar.remote.viewMode === "diff"
                    onClicked: modeBar.remote.switchViewMode("diff")
                }
            }
        }

        // Compact target indicator
        RowLayout {
            Layout.fillWidth: true
            spacing: 6
            Rectangle {
                width: 7
                height: 7
                radius: 4
                color: modeBar.remote.streamConnected ? modeBar.remote.cSuccess : modeBar.remote.cMuted
            }
            Label {
                text: modeBar.remote.selectedDeviceLabel()
                    + (modeBar.shortProjectDir().length > 0 ? (" · " + modeBar.shortProjectDir()) : "")
                color: modeBar.remote.cTextSec
                font.pixelSize: 12
                elide: Text.ElideRight
                Layout.fillWidth: true
            }
        }

        RemoteButton {
            remote: modeBar.remote
            text: qsTr("手机遥控")
            compact: true
            variant: "ghost"
            activeState: modeBar.remote.mobileModalOpen
            onClicked: modeBar.remote.mobileModalOpen = !modeBar.remote.mobileModalOpen
        }

        RemoteButton {
            remote: modeBar.remote
            text: modeBar.remote.screenPanelOpen ? qsTr("收起详情") : qsTr("详情")
            compact: true
            variant: "ghost"
            activeState: modeBar.remote.screenPanelOpen
            onClicked: modeBar.remote.screenPanelOpen = !modeBar.remote.screenPanelOpen
        }
    }
}
