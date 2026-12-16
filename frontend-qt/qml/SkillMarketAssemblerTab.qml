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

        Label { text: qsTr("技能组装台"); color: themeManager.colors.text; font.pixelSize: 17; font.bold: true }
        MipoBadge { text: root.page.selectedIds.length + qsTr(" 项已选"); tone: root.page.selectedIds.length > 0 ? "accent" : "neutral"; compact: true }
        Label {
            Layout.fillWidth: true
            elide: Text.ElideRight
            color: themeManager.colors.muted
            font.pixelSize: 12
            text: qsTr("按顺序排布各分类精选技能，自由组合成复合 SKILL.md 工作流，保存至个人技能库或导出文件")
        }
        MipoButton { implicitHeight: 32; iconName: "back"; text: qsTr("继续挑选技能"); onClicked: root.page.activeTab = 1 }
    }

    // Card 1: Ordered Selected Skills
    MipoCard {
        Layout.fillWidth: true
        Layout.preferredHeight: selectedCardCol.implicitHeight + 32
        radius: 14
        elevated: true

        ColumnLayout {
            id: selectedCardCol
            anchors.left: parent.left; anchors.right: parent.right; anchors.verticalCenter: parent.verticalCenter
            anchors.leftMargin: 18; anchors.rightMargin: 18
            spacing: 10

            RowLayout {
                Layout.fillWidth: true
                Icon { name: "toolbox"; size: 17; color: themeManager.colors.accent }
                Label { text: qsTr("已选技能顺序"); color: themeManager.colors.text; font.pixelSize: 15; font.bold: true; Layout.fillWidth: true }
                MipoButton { visible: root.page.selectedIds.length > 0; implicitHeight: 28; flat: true; text: qsTr("清空列表"); onClicked: root.page.clearSelection() }
            }

            ColumnLayout {
                visible: root.page.selectedIds.length === 0
                Layout.fillWidth: true; Layout.topMargin: 8; Layout.bottomMargin: 8
                spacing: 8
                Label { Layout.alignment: Qt.AlignHCenter; color: themeManager.colors.faint; font.pixelSize: 13; text: qsTr("尚未选择任何技能，请在「精选技能」列表点击「加入组装」加入") }
                MipoButton { Layout.alignment: Qt.AlignHCenter; variant: "primary"; implicitHeight: 32; text: qsTr("去精选技能挑选"); onClicked: root.page.activeTab = 1 }
            }

            Repeater {
                model: root.page.selectedSkillObjects()
                delegate: Rectangle {
                    required property var modelData
                    required property int index
                    Layout.fillWidth: true
                    Layout.preferredHeight: 42
                    radius: 10
                    color: themeManager.colors.surface
                    border.color: themeManager.colors.border

                    RowLayout {
                        anchors.fill: parent; anchors.leftMargin: 12; anchors.rightMargin: 10; spacing: 8
                        Label { text: (index + 1) + "."; color: themeManager.colors.accentText; font.bold: true; font.pixelSize: 13 }
                        Label { text: modelData.name; color: themeManager.colors.text; font.pixelSize: 13; font.bold: true }
                        Label { Layout.fillWidth: true; elide: Text.ElideRight; color: themeManager.colors.muted; font.pixelSize: 12; text: modelData.summary || "" }
                        MipoButton { text: "↑"; implicitWidth: 28; implicitHeight: 26; leftPadding: 0; rightPadding: 0; enabled: index > 0; onClicked: root.page.moveSelection(index, -1) }
                        MipoButton { text: "↓"; implicitWidth: 28; implicitHeight: 26; leftPadding: 0; rightPadding: 0; enabled: index < root.page.selectedIds.length - 1; onClicked: root.page.moveSelection(index, 1) }
                        MipoButton { text: "×"; implicitWidth: 28; implicitHeight: 26; leftPadding: 0; rightPadding: 0; onClicked: root.page.toggleSelection(modelData.id) }
                    }
                }
            }
        }
    }

    // Card 2: Composite Skill Config & Export
    MipoCard {
        Layout.fillWidth: true
        Layout.preferredHeight: configCardCol.implicitHeight + 32
        radius: 14
        elevated: true

        ColumnLayout {
            id: configCardCol
            anchors.left: parent.left; anchors.right: parent.right; anchors.verticalCenter: parent.verticalCenter
            anchors.leftMargin: 18; anchors.rightMargin: 18
            spacing: 12

            Label { text: qsTr("复合技能配置与导出"); color: themeManager.colors.text; font.pixelSize: 15; font.bold: true }

            Label { text: qsTr("组合技能名称 (Slug)"); color: themeManager.colors.muted; font.pixelSize: 12 }
            MipoTextField {
                Layout.fillWidth: true
                text: root.page.assembleNameDraft
                onTextChanged: root.page.assembleNameDraft = text
                placeholderText: qsTr("例如：fullstack-engineering-pack")
            }

            Label { text: qsTr("技能简介（可选，自动生成来源摘要）"); color: themeManager.colors.muted; font.pixelSize: 12 }
            MipoTextField {
                Layout.fillWidth: true
                text: root.page.assembleDescDraft
                onTextChanged: root.page.assembleDescDraft = text
                placeholderText: qsTr("例如：结合严格工程规范、系统调试与 UI 品味")
            }

            Label { text: qsTr("补充自定义指令（可选）"); color: themeManager.colors.muted; font.pixelSize: 12 }
            MipoTextArea {
                Layout.fillWidth: true
                Layout.preferredHeight: 120
                text: root.page.assembleCustomDraft
                onTextChanged: root.page.assembleCustomDraft = text
                placeholderText: qsTr("例如：始终先查现有辅助函数、统一使用简体中文回复、改完必须跑单测和 lint…")
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 10
                MipoButton { implicitHeight: 34; text: qsTr("预览 SKILL.md"); enabled: root.page.selectedIds.length > 0; onClicked: root.page.runAssemble("preview") }
                MipoButton {
                    implicitHeight: 34
                    text: qsTr("导出文件")
                    enabled: root.page.selectedIds.length > 0
                    onClicked: root.page.openExportFolderPicker()
                }
                Item { Layout.fillWidth: true }
                MipoButton { implicitHeight: 34; variant: "primary"; text: qsTr("一键组装并保存到我的技能库"); enabled: root.page.selectedIds.length > 0; onClicked: root.page.runAssemble("save") }
            }
        }
    }
}
