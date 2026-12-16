import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

ColumnLayout {
    id: root
    required property var page

    spacing: 14

    RowLayout {
        Layout.fillWidth: true
        spacing: 10

        Flow {
            Layout.fillWidth: true
            spacing: 8
            Repeater {
                model: root.page.builtinAppFilterOptions()
                delegate: MipoButton {
                    required property var modelData
                    text: Number(modelData.count || 0) > 0
                        ? (String(modelData.label || "") + " (" + Number(modelData.count || 0) + ")")
                        : String(modelData.label || "")
                    highlighted: root.page.activeBuiltinAppFilter === String(modelData.id || "")
                    implicitHeight: 30
                    cornerRadius: 15
                    onClicked: root.page.activeBuiltinAppFilter = String(modelData.id || "all")
                }
            }
        }

        Label {
            text: qsTr("当前显示 ") + root.page.filteredBuiltinAppSkills().length + " / " + root.page.combinedBuiltinAndSystemSkills().length + qsTr(" 项")
            color: themeManager.colors.muted
            font.pixelSize: 12
        }
    }

    RowLayout {
        Layout.fillWidth: true
        spacing: 8
        Label { text: qsTr("子应用技能"); color: themeManager.colors.text; font.pixelSize: 17; font.bold: true }
        MipoBadge { text: root.page.filteredBuiltinAppSkills().length + " / " + root.page.combinedBuiltinAndSystemSkills().length + qsTr(" 项"); tone: "info"; compact: true }
        Label {
            Layout.fillWidth: true
            elide: Text.ElideRight
            color: themeManager.colors.muted
            font.pixelSize: 12
            text: qsTr("仅展示子应用自带的专属 SKILL（免费开放，无系统类技能），可直接预览或一键安装到本地技能库")
        }
    }

    MipoCard {
        visible: root.page.filteredBuiltinAppSkills().length === 0
        Layout.fillWidth: true
        Layout.preferredHeight: 120
        elevated: true

        ColumnLayout {
            anchors.centerIn: parent
            spacing: 8
            Label { Layout.alignment: Qt.AlignHCenter; text: qsTr("当前筛选条件下暂无匹配的应用自带技能"); color: themeManager.colors.text; font.bold: true }
            MipoButton {
                visible: root.page.searchQuery.trim().length > 0
                Layout.alignment: Qt.AlignHCenter
                text: qsTr("清除搜索词")
                onClicked: root.page.searchCleared()
            }
        }
    }

    GridLayout {
        visible: root.page.filteredBuiltinAppSkills().length > 0
        Layout.fillWidth: true
        columns: root.width >= 860 ? 2 : 1
        columnSpacing: 12
        rowSpacing: 12

        Repeater {
            model: root.page.filteredBuiltinAppSkills()
            delegate: MipoCard {
                id: builtinCard
                required property var modelData
                readonly property bool savedInLibrary: root.page.isSkillInstalled(modelData.slug)
                readonly property color appTint: (themeManager.dark
                    ? String(modelData.brandColorDark || "")
                    : String(modelData.brandColor || "")) || themeManager.colors.info
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.preferredWidth: 1
                implicitHeight: builtinCardCol.implicitHeight + 28
                elevated: true
                hovered: builtinCardMouse.containsMouse

                MouseArea {
                    id: builtinCardMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: root.page.openSkillPreview(builtinCard.modelData)
                }

                ColumnLayout {
                    id: builtinCardCol
                    anchors.fill: parent
                    anchors.margins: 14
                    spacing: 10

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 12

                        Rectangle {
                            Layout.preferredWidth: 38; Layout.preferredHeight: 38; radius: 10
                            color: Qt.alpha(builtinCard.appTint, themeManager.dark ? 0.22 : 0.12)
                            border.width: 1
                            border.color: Qt.alpha(builtinCard.appTint, themeManager.dark ? 0.52 : 0.34)
                            Icon { anchors.centerIn: parent; name: String(modelData.appIcon || "window"); size: 18; color: builtinCard.appTint }
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 4
                            Flow {
                                Layout.fillWidth: true
                                spacing: 6
                                Label { text: String(modelData.name || ""); color: themeManager.colors.text; font.pixelSize: 14; font.bold: true; height: 20; verticalAlignment: Text.AlignVCenter }
                                MipoBadge { text: qsTr("应用自带"); tone: "info"; compact: true }
                                MipoBadge { text: String(modelData.appName || ""); tone: "custom"; customColor: builtinCard.appTint; compact: true }
                                MipoBadge {
                                    text: modelData.appInstalled ? (modelData.appEnabled !== false ? qsTr("应用已就绪") : qsTr("应用已停用")) : qsTr("未安装应用")
                                    tone: modelData.appInstalled && modelData.appEnabled !== false ? "success" : "neutral"
                                    compact: true
                                }
                                MipoBadge { visible: builtinCard.savedInLibrary; text: qsTr("已在技能库"); tone: "success"; dot: true; compact: true }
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
                        text: String(modelData.summary || modelData.description || "")
                    }

                    Flow {
                        visible: root.page.toList(builtinCard.modelData.tags).length > 0
                        Layout.fillWidth: true
                        spacing: 5
                        Repeater {
                            model: root.page.toList(builtinCard.modelData.tags).slice(0, 4)
                            delegate: MipoBadge { required property var modelData; text: String(modelData); tone: "neutral"; compact: true }
                        }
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
                        Label {
                            Layout.fillWidth: true
                            text: String(modelData.slug || "")
                            color: themeManager.colors.faint
                            font.pixelSize: 11
                            elide: Text.ElideRight
                        }
                        MipoButton { flat: true; implicitHeight: 28; cornerRadius: 8; text: qsTr("预览"); onClicked: root.page.openSkillPreview(builtinCard.modelData) }
                        MipoButton {
                            implicitHeight: 28
                            cornerRadius: 8
                            variant: "primary"
                            text: builtinCard.savedInLibrary ? qsTr("更新安装") : qsTr("一键安装")
                            onClicked: root.page.installSingleSkill(builtinCard.modelData)
                        }
                    }
                }
            }
        }
    }
}
