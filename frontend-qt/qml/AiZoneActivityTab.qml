import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Item {
    id: tabRoot
    required property var zone

    Layout.fillWidth: true
    Layout.fillHeight: true

    ColumnLayout {
        width: Math.min(1040, Math.max(0, parent.width - 40))
        height: Math.max(0, parent.height - 32)
        anchors.centerIn: parent
        spacing: 12

        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 44
            radius: 10
            color: themeManager.colors.surfaceRaised
            border.color: themeManager.colors.border

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 14
                anchors.rightMargin: 12
                spacing: 8

                Label {
                    text: qsTr("AI 操控策略与执行流水")
                    color: themeManager.colors.text
                    font.pixelSize: 13
                    font.bold: true
                    Layout.fillWidth: true
                }

                MipoButton {
                    implicitHeight: 26
                    leftPadding: 10
                    rightPadding: 10
                    font.pixelSize: 11
                    highlighted: tabRoot.zone.permissionMode !== "allow_all_actions"
                    text: qsTr("关键操作询问")
                    onClicked: tabRoot.zone.sendControl("set_permission_mode", { permissionMode: "approve_actions", mode: "approve_actions" })
                }

                MipoButton {
                    implicitHeight: 26
                    leftPadding: 10
                    rightPadding: 10
                    font.pixelSize: 11
                    highlighted: tabRoot.zone.permissionMode === "allow_all_actions"
                    text: qsTr("沙箱内直接执行")
                    onClicked: tabRoot.zone.sendControl("set_permission_mode", { permissionMode: "allow_all_actions", mode: "allow_all_actions" })
                }

                MipoButton {
                    implicitHeight: 26
                    leftPadding: 9
                    rightPadding: 9
                    font.pixelSize: 11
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
                border.color: modelData.outcome === "failed" ? themeManager.colors.dangerBorder : themeManager.colors.borderSubtle

                ColumnLayout {
                    id: entryCol
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.leftMargin: 14
                    anchors.rightMargin: 14
                    spacing: 3

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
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
                text: qsTr("暂无 AI 操作记录")
                horizontalAlignment: Text.AlignHCenter
                color: themeManager.colors.muted
                font.pixelSize: 12
            }
        }
    }
}
