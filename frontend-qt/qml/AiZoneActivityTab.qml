import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Item {
    id: tabRoot
    required property var zone

    Layout.fillWidth: true
    Layout.fillHeight: true

    ColumnLayout {
        width: Math.max(0, parent.width - 36)
        height: Math.max(0, parent.height - 28)
        anchors.centerIn: parent
        spacing: 10

        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 44
            radius: 10
            color: themeManager.colors.surfaceRaised
            border.color: themeManager.colors.border

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 12
                anchors.rightMargin: 10
                spacing: 6

                Label {
                    text: qsTr("软件内 AI 操控权限")
                    color: themeManager.colors.text
                    font.pixelSize: 12
                    font.bold: true
                    Layout.fillWidth: true
                }

                MipoButton {
                    implicitHeight: 26
                    leftPadding: 9
                    rightPadding: 9
                    highlighted: tabRoot.zone.permissionMode !== "allow_all_actions"
                    text: qsTr("关键操作询问")
                    onClicked: tabRoot.zone.sendControl("set_permission_mode", { permissionMode: "approve_actions", mode: "approve_actions" })
                }

                MipoButton {
                    implicitHeight: 26
                    leftPadding: 9
                    rightPadding: 9
                    highlighted: tabRoot.zone.permissionMode === "allow_all_actions"
                    text: qsTr("沙箱内直接执行")
                    onClicked: tabRoot.zone.sendControl("set_permission_mode", { permissionMode: "allow_all_actions", mode: "allow_all_actions" })
                }

                MipoButton {
                    implicitHeight: 26
                    leftPadding: 9
                    rightPadding: 9
                    flat: true
                    enabled: tabRoot.zone.entries.length > 0
                    text: qsTr("清空")
                    onClicked: tabRoot.zone.sendControl("clear")
                }
            }
        }

        ListView {
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            spacing: 6
            model: tabRoot.zone.entries

            delegate: Rectangle {
                required property var modelData
                width: ListView.view.width
                height: entryCol.implicitHeight + 16
                radius: 10
                color: themeManager.colors.surfaceRaised
                border.color: modelData.outcome === "failed" ? themeManager.colors.dangerBorder : themeManager.colors.border

                ColumnLayout {
                    id: entryCol
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.leftMargin: 12
                    anchors.rightMargin: 12
                    spacing: 3

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 6
                        Label {
                            text: tabRoot.zone.entryTitle(modelData)
                            color: themeManager.colors.text
                            font.pixelSize: 12
                            font.weight: Font.DemiBold
                            elide: Text.ElideRight
                            Layout.fillWidth: true
                        }
                        MipoBadge {
                            text: modelData.outcome === "failed" ? qsTr("失败") : qsTr("已执行")
                            tone: modelData.outcome === "failed" ? "danger" : "success"
                            compact: true
                        }
                    }

                    Label {
                        Layout.fillWidth: true
                        elide: Text.ElideRight
                        color: themeManager.colors.muted
                        font.pixelSize: 11
                        text: [
                            tabRoot.zone.formatTime(modelData.at || modelData.timestamp),
                            (modelData.detail && modelData.detail.agent) ? String(modelData.detail.agent) : "",
                            modelData.tabTitle || modelData.host || "",
                            (modelData.outcome === "failed" && modelData.errorCode) ? String(modelData.errorCode) : "",
                            modelData.durationMs !== undefined ? (modelData.durationMs + " ms") : ""
                        ].filter(Boolean).join(" · ")
                    }
                }
            }

            Label {
                anchors.centerIn: parent
                visible: tabRoot.zone.entries.length === 0
                text: qsTr("暂无 AI 操作记录\nAI 对本软件的所有操作均会实时显示在此")
                horizontalAlignment: Text.AlignHCenter
                color: themeManager.colors.muted
                font.pixelSize: 12
            }
        }
    }
}
