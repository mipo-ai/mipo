import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

ColumnLayout {
    id: dlgRoot
    required property var remote

    Layout.fillWidth: true
    visible: dlgRoot.remote.remoteDialogs.length > 0
    spacing: 8

    Repeater {
        model: dlgRoot.remote.remoteDialogs
        delegate: Rectangle {
            id: dlgCard
            required property var modelData
            Layout.fillWidth: true
            implicitHeight: dlgCol.implicitHeight + 20
            radius: 11
            color: dlgRoot.remote.cWarningSoft
            border.color: dlgRoot.remote.cWarning
            border.width: 1.5

            ColumnLayout {
                id: dlgCol
                anchors.fill: parent
                anchors.margins: 10
                spacing: 8

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 6
                    RemoteBadge {
                        remote: dlgRoot.remote
                        text: qsTr("🔔 远程弹框")
                        tone: "warning"
                    }
                    RemoteBadge {
                        remote: dlgRoot.remote
                        text: dlgCard.modelData.kind === "sheet"
                            ? qsTr("工作表弹窗")
                            : (dlgCard.modelData.kind === "approval" ? qsTr("审批 / 操作提示") : qsTr("交互弹框"))
                        tone: "cyan"
                    }
                    Label {
                        text: dlgCard.modelData.title || qsTr("远程电脑弹出确认框")
                        color: dlgRoot.remote.cText
                        font.pixelSize: 12
                        font.bold: true
                        elide: Text.ElideRight
                        Layout.fillWidth: true
                    }
                    RemoteButton {
                        remote: dlgRoot.remote
                        text: qsTr("📷 抓帧查看")
                        compact: true
                        onClicked: {
                            dlgRoot.remote.screenPanelOpen = true;
                            dlgRoot.remote.screenTab = 1;
                            dlgRoot.remote.captureRemoteSnapshot();
                        }
                    }
                    RemoteButton {
                        remote: dlgRoot.remote
                        text: qsTr("↻ 刷新")
                        compact: true
                        onClicked: dlgRoot.remote.readRemoteOutput(false)
                    }
                }

                Label {
                    visible: String(dlgCard.modelData.body || "").length > 0
                    Layout.fillWidth: true
                    text: String(dlgCard.modelData.body || "")
                    color: dlgRoot.remote.cTextSec
                    font.family: dlgRoot.remote.monoFont
                    font.pixelSize: 11
                    wrapMode: Text.WordWrap
                    maximumLineCount: 8
                    elide: Text.ElideRight
                }

                Flow {
                    Layout.fillWidth: true
                    spacing: 6
                    visible: (dlgCard.modelData.buttons || []).length > 0
                    Repeater {
                        model: dlgCard.modelData.buttons || []
                        delegate: RemoteButton {
                            required property var modelData
                            remote: dlgRoot.remote
                            text: String(modelData.label || qsTr("确认"))
                            compact: true
                            variant: modelData.tone === "primary"
                                ? "primary"
                                : (modelData.tone === "danger" ? "danger" : "neutral")
                            onClicked: dlgRoot.remote.clickRemoteDialogButton(dlgCard.modelData, String(modelData.label || ""))
                        }
                    }
                }
            }
        }
    }
}
