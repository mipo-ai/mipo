import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Rectangle {
    id: dlgOverlay
    required property var rootWin
    required property var colors

    visible: rootWin.lanDialogOpen
    anchors.fill: parent
    color: Qt.rgba(0, 0, 0, 0.58)
    z: 60

    MouseArea { anchors.fill: parent; onClicked: rootWin.lanDialogOpen = false }

    TextEdit { id: clipHelper; visible: false }

    Rectangle {
        anchors.centerIn: parent
        width: Math.min(parent.width - 32, 460)
        implicitHeight: boxCol.implicitHeight + 32
        radius: 14
        color: colors.card
        border.width: 1
        border.color: colors.border

        MouseArea { anchors.fill: parent }

        ColumnLayout {
            id: boxCol
            anchors.fill: parent
            anchors.margins: 16
            spacing: 12

            RowLayout {
                Layout.fillWidth: true
                Text {
                    text: qsTr("局域网手机推屏")
                    color: colors.text
                    font.pixelSize: 16
                    font.weight: Font.Bold
                    Layout.fillWidth: true
                }
                Button { text: "×"; onClicked: rootWin.lanDialogOpen = false }
            }

            Text {
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                color: colors.muted
                font.pixelSize: 12
                text: qsTr("开启后，在同一 Wi-Fi 下的手机浏览器访问下方地址，即可把想看的视频链接或文字弹幕直接发送到电脑播放。默认处于关闭状态，仅在你手动开启后提供服务。")
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                Rectangle {
                    Layout.fillWidth: true
                    height: 36
                    radius: 8
                    color: colors.cardAlt
                    border.width: 1
                    border.color: colors.border
                    Text {
                        anchors.fill: parent
                        anchors.leftMargin: 10
                        anchors.rightMargin: 10
                        verticalAlignment: Text.AlignVCenter
                        text: rootWin.lanRunning && rootWin.lanUrl ? rootWin.lanUrl : qsTr("未开启（关闭状态）")
                        color: rootWin.lanRunning ? colors.success : colors.muted
                        font.pixelSize: 12
                        elide: Text.ElideRight
                    }
                }
                Button {
                    visible: rootWin.lanRunning && String(rootWin.lanUrl || "").length > 0
                    text: qsTr("复制链接")
                    onClicked: {
                        clipHelper.text = rootWin.lanUrl;
                        clipHelper.selectAll();
                        clipHelper.copy();
                        clipHelper.text = "";
                        rootWin.showToast(qsTr("已复制手机推屏地址"), false);
                    }
                }
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                Button {
                    text: rootWin.lanRunning ? qsTr("停止手机推屏服务") : qsTr("立即开启手机推屏")
                    onClicked: {
                        if (rootWin.lanRunning) rootWin.stopLanPush();
                        else rootWin.startLanPush();
                    }
                }
                Item { Layout.fillWidth: true }
                Button {
                    text: qsTr("完成")
                    onClicked: rootWin.lanDialogOpen = false
                }
            }
        }
    }
}
