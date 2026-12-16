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

    GridLayout {
        visible: root.page.filteredInstalledSkills().length > 0
        Layout.fillWidth: true
        columns: root.width >= 860 ? 2 : 1
        columnSpacing: 12
        rowSpacing: 12

        Repeater {
            model: root.page.filteredInstalledSkills()
            delegate: MipoCard {
                id: instSkillCard
                required property var modelData
                readonly property string skillStatus: String(modelData.status || "candidate")
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.preferredWidth: 1
                implicitHeight: instCardCol.implicitHeight + 28
                elevated: true
                hovered: instMouse.containsMouse

                MouseArea {
                    id: instMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: root.page.openSkillPreview(instSkillCard.modelData)
                }

                ColumnLayout {
                    id: instCardCol
                    anchors.fill: parent
                    anchors.margins: 14
                    spacing: 10

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 12

                        Rectangle {
                            Layout.preferredWidth: 38
                            Layout.preferredHeight: 38
                            radius: 10
                            color: themeManager.colors.accentSurface
                            border.width: 1
                            border.color: themeManager.colors.accentBorder
                            Icon { anchors.centerIn: parent; name: "toolbox"; size: 17; color: themeManager.colors.accent }
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 4
                            Flow {
                                Layout.fillWidth: true
                                spacing: 6
                                Label {
                                    text: String(instSkillCard.modelData.name || "")
                                    color: themeManager.colors.text
                                    font.pixelSize: 14
                                    font.bold: true
                                    height: 20
                                    verticalAlignment: Text.AlignVCenter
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
                            }
                        }
                    }

                    Label {
                        Layout.fillWidth: true
                        wrapMode: Text.WordWrap
                        maximumLineCount: 2
                        elide: Text.ElideRight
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

                    Item { Layout.fillHeight: true }

                    Rectangle {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 1
                        color: themeManager.colors.borderSubtle
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        MipoButton {
                            visible: Boolean(instSkillCard.modelData.localPath)
                            flat: true
                            implicitHeight: 28
                            cornerRadius: 8
                            iconName: "folder"
                            text: qsTr("打开目录")
                            onClicked: root.page.openSkillsRootDirectory(String(instSkillCard.modelData.localPath || ""))
                        }
                        Item { Layout.fillWidth: true }
                        MipoButton {
                            implicitHeight: 28
                            cornerRadius: 8
                            text: qsTr("预览本地技能")
                            onClicked: root.page.openSkillPreview(instSkillCard.modelData)
                        }
                        MipoButton {
                            visible: instSkillCard.modelData.removable !== false
                            implicitHeight: 28
                            cornerRadius: 8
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
