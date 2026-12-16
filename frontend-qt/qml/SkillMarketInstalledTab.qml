import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

ColumnLayout {
    id: root
    required property var page

    spacing: 14

    RowLayout {
        Layout.fillWidth: true
        spacing: 8

        Label {
            text: qsTr("已安装技能")
            color: themeManager.colors.text
            font.pixelSize: 17
            font.bold: true
        }

        MipoBadge {
            text: root.page.filteredInstalledSkills().length + " / " + root.page.effectiveInstalledSkills().length + qsTr(" 项")
            tone: "success"
            compact: true
        }

        Label {
            Layout.fillWidth: true
            elide: Text.ElideRight
            color: themeManager.colors.muted
            font.pixelSize: 12
            text: qsTr("直接读取本机已安装技能（MIPO 本地技能目录与本机已安装 Agent 技能），无需等待线上即可预览与管理。")
        }
    }

    MipoCard {
        visible: root.page.filteredInstalledSkills().length === 0
        Layout.fillWidth: true
        Layout.preferredHeight: 148
        elevated: true
        radius: 14

        ColumnLayout {
            anchors.centerIn: parent
            spacing: 10
            Label {
                Layout.alignment: Qt.AlignHCenter
                text: root.page.searchQuery.trim().length > 0 ? qsTr("没有匹配的本地已安装技能") : qsTr("本机暂未安装任何技能")
                color: themeManager.colors.text
                font.bold: true
            }
            RowLayout {
                Layout.alignment: Qt.AlignHCenter
                spacing: 8
                MipoButton {
                    visible: root.page.searchQuery.trim().length > 0
                    text: qsTr("清除搜索词")
                    onClicked: root.page.searchCleared()
                }
                MipoButton {
                    variant: "primary"
                    text: qsTr("浏览精选技能")
                    onClicked: root.page.activeTab = 1
                }
                MipoButton {
                    text: qsTr("查看应用自带技能")
                    onClicked: root.page.activeTab = 2
                }
            }
        }
    }

    ColumnLayout {
        visible: root.page.filteredInstalledSkills().length > 0
        Layout.fillWidth: true
        spacing: 10

        Repeater {
            model: root.page.filteredInstalledSkills()
            delegate: MipoCard {
                id: instSkillCard
                required property var modelData
                readonly property string skillStatus: String(modelData.status || "candidate")
                Layout.fillWidth: true
                Layout.preferredHeight: Math.max(80, instRow.implicitHeight + 28)
                elevated: true
                hovered: instMouse.containsMouse
                radius: 14

                MouseArea {
                    id: instMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: root.page.openSkillPreview(instSkillCard.modelData)
                }

                RowLayout {
                    id: instRow
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.leftMargin: 16
                    anchors.rightMargin: 16
                    spacing: 14

                    Rectangle {
                        Layout.preferredWidth: 44
                        Layout.preferredHeight: 44
                        radius: 12
                        color: themeManager.colors.accentSurface
                        border.width: 1
                        border.color: themeManager.colors.accentBorder
                        Icon { anchors.centerIn: parent; name: "toolbox"; size: 19; color: themeManager.colors.accent }
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 4

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 8
                            Label {
                                text: String(instSkillCard.modelData.name || "")
                                color: themeManager.colors.text
                                font.pixelSize: 15
                                font.bold: true
                            }
                            MipoBadge {
                                text: instSkillCard.skillStatus
                                tone: instSkillCard.skillStatus === "verified" ? "success" : (instSkillCard.skillStatus === "deprecated" ? "danger" : "info")
                                dot: true
                                compact: true
                            }
                            MipoBadge {
                                text: root.page.skillOriginLabel(instSkillCard.modelData.origin)
                                tone: "neutral"
                                compact: true
                            }
                            MipoBadge {
                                visible: Boolean(instSkillCard.modelData.source_agent)
                                text: String(instSkillCard.modelData.source_agent || "")
                                tone: "accent"
                                compact: true
                            }
                            Item { Layout.fillWidth: true }
                        }

                        Label {
                            Layout.fillWidth: true
                            wrapMode: Text.WordWrap
                            color: themeManager.colors.muted
                            font.pixelSize: 12
                            text: String(instSkillCard.modelData.description || qsTr("暂无描述"))
                        }

                        Label {
                            visible: Boolean(instSkillCard.modelData.localPath)
                            Layout.fillWidth: true
                            elide: Text.ElideMiddle
                            color: themeManager.colors.faint
                            font.pixelSize: 11
                            text: qsTr("保存位置：") + String(instSkillCard.modelData.localPath || "")
                        }
                    }

                    RowLayout {
                        spacing: 8
                        MipoButton {
                            visible: Boolean(instSkillCard.modelData.localPath)
                            implicitHeight: 32
                            iconName: "folder"
                            text: qsTr("打开目录")
                            onClicked: root.page.openSkillsRootDirectory(String(instSkillCard.modelData.localPath || ""))
                        }
                        MipoButton {
                            implicitHeight: 32
                            text: qsTr("预览本地技能")
                            onClicked: root.page.openSkillPreview(instSkillCard.modelData)
                        }
                        MipoButton {
                            visible: instSkillCard.modelData.removable !== false
                            implicitHeight: 32
                            variant: "danger"
                            text: qsTr("卸载")
                            onClicked: root.page.uninstallInstalledSkill(instSkillCard.modelData)
                        }
                    }
                }
            }
        }
    }
}
