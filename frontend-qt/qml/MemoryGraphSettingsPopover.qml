import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Effects

Rectangle {
    id: root
    required property var page
    required property var graph

    width: 288
    height: settingsPopCol.implicitHeight + 28
    radius: 14
    color: Qt.alpha(themeManager.colors.surfaceElevated, 0.96)
    border.color: root.page.glassBorder
    border.width: 1
    layer.enabled: true
    layer.effect: MultiEffect {
        shadowEnabled: true
        shadowColor: themeManager.colors.shadow
        shadowBlur: 0.5
        shadowVerticalOffset: 8
    }

    ColumnLayout {
        id: settingsPopCol
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        anchors.leftMargin: 14
        anchors.rightMargin: 14
        spacing: 10

        RowLayout {
            Layout.fillWidth: true
            Label { text: qsTr("图谱显示选项"); color: root.page.graphTokenSet.textPrimary; font.pixelSize: 13; font.bold: true; Layout.fillWidth: true }
            MipoButton { text: "×"; flat: true; implicitWidth: 26; implicitHeight: 26; leftPadding: 0; rightPadding: 0; onClicked: root.page.settingsPopupOpen = false }
        }
        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: root.page.glassSubtle }

        RowLayout {
            Layout.fillWidth: true
            Label { text: qsTr("筛选展示方式"); color: root.page.graphTokenSet.textSecondary; font.pixelSize: 12; Layout.fillWidth: true }
            MipoComboBox {
                Layout.preferredWidth: 118
                implicitHeight: 30
                model: [qsTr("仅显示"), qsTr("高亮")]
                currentIndex: root.page.filterMode === "highlight" ? 1 : 0
                onActivated: root.page.filterMode = currentIndex === 1 ? "highlight" : "only"
            }
        }
        RowLayout {
            Layout.fillWidth: true
            Label { text: qsTr("星体常驻标签"); color: root.page.graphTokenSet.textSecondary; font.pixelSize: 12; Layout.fillWidth: true }
            MipoComboBox {
                Layout.preferredWidth: 118
                implicitHeight: 30
                textRole: "label"
                model: [
                    {label: "Top 5", value: "top5"},
                    {label: qsTr("仅悬停"), value: "hover"},
                    {label: qsTr("全部"), value: "all"}
                ]
                currentIndex: root.page.labelDensity === "hover" ? 1 : (root.page.labelDensity === "all" ? 2 : 0)
                onActivated: root.page.labelDensity = model[currentIndex].value
            }
        }
        RowLayout {
            Layout.fillWidth: true
            Label { text: qsTr("背景轨道装饰"); color: root.page.graphTokenSet.textSecondary; font.pixelSize: 12; Layout.fillWidth: true }
            MipoComboBox {
                Layout.preferredWidth: 118
                implicitHeight: 30
                model: [qsTr("极简降噪"), qsTr("经典星环")]
                currentIndex: root.page.minimalBackdrop ? 0 : 1
                onActivated: root.page.minimalBackdrop = (currentIndex === 0)
            }
        }
        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: root.page.glassSubtle }
        RowLayout {
            Layout.fillWidth: true
            Label { text: qsTr("视觉质量"); color: root.page.graphTokenSet.textSecondary; font.pixelSize: 12; Layout.fillWidth: true }
            MipoComboBox {
                Layout.preferredWidth: 118
                implicitHeight: 30
                model: [qsTr("自动"), qsTr("高"), qsTr("中"), qsTr("低")]
                currentIndex: root.graph.qualityMode
                onActivated: root.graph.qualityMode = currentIndex
            }
        }
        RowLayout {
            Layout.fillWidth: true
            Label { text: qsTr("关系跳数"); color: root.page.graphTokenSet.textSecondary; font.pixelSize: 12; Layout.fillWidth: true }
            MipoComboBox {
                Layout.preferredWidth: 118
                implicitHeight: 30
                model: [qsTr("一跳"), qsTr("两跳"), qsTr("三跳")]
                currentIndex: root.graph.localDepth - 1
                onActivated: root.graph.localDepth = currentIndex + 1
            }
        }
        RowLayout {
            Layout.fillWidth: true
            Label { text: qsTr("关系类型"); color: root.page.graphTokenSet.textSecondary; font.pixelSize: 12; Layout.fillWidth: true }
            MipoComboBox {
                Layout.preferredWidth: 118
                implicitHeight: 30
                textRole: "label"
                model: [{label: qsTr("全部关系"), value: "all"}, {label: qsTr("来源任务"), value: "task"}, {label: qsTr("修正链"), value: "canonical"}, {label: qsTr("经验来源"), value: "skill"}]
                currentIndex: Math.max(0, root.graph.relationFilter === "all" ? 0 : model.findIndex(function(item) { return item.value === root.graph.relationFilter }))
                onActivated: root.graph.relationFilter = model[currentIndex].value
            }
        }
        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: root.page.glassSubtle }
        ColumnLayout {
            Layout.fillWidth: true
            spacing: 6
            RowLayout {
                Layout.fillWidth: true
                Label { text: qsTr("星球自转速度"); color: root.page.graphTokenSet.textSecondary; font.pixelSize: 12; Layout.fillWidth: true }
                Label {
                    text: themeManager.reducedMotion ? qsTr("已停用") : (Number(themeManager.graphRotationSpeed).toFixed(1) + "x")
                    color: themeManager.reducedMotion ? themeManager.colors.faint : root.page.graphTokenSet.accent
                    font.pixelSize: 12
                    font.bold: true
                }
            }
            Slider {
                Layout.fillWidth: true
                from: 0.2
                to: 3.0
                stepSize: 0.1
                enabled: !themeManager.reducedMotion
                value: themeManager.graphRotationSpeed
                palette.highlight: root.page.graphTokenSet.accent
                onMoved: themeManager.graphRotationSpeed = value
            }
            RowLayout {
                Layout.fillWidth: true
                spacing: 6
                Repeater {
                    model: [0.5, 1.0, 1.8, 2.8]
                    delegate: MipoButton {
                        required property real modelData
                        Layout.fillWidth: true
                        implicitHeight: 24
                        leftPadding: 4; rightPadding: 4; topPadding: 2; bottomPadding: 2
                        font.pixelSize: 11
                        cornerRadius: 7
                        enabled: !themeManager.reducedMotion
                        highlighted: Math.abs(themeManager.graphRotationSpeed - modelData) < 0.06
                        text: Number(modelData).toFixed(1) + "x"
                        onClicked: themeManager.graphRotationSpeed = modelData
                    }
                }
            }
        }
    }
}
