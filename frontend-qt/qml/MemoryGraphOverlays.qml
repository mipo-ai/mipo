import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "GraphData.js" as GraphData
import "AgentMeta.js" as AgentMeta

Item {
    id: root
    required property var page
    required property real headerBottomY

    // Search Results Overlay
    Rectangle {
        visible: root.page.active && root.page.searchQuery.trim().length >= 2 && (root.page.graphSearchLoading || root.page.graphSearchDone)
        z: 25
        anchors.horizontalCenter: parent.horizontalCenter
        y: root.headerBottomY + 12
        width: Math.min(380, root.page.width - 380)
        height: Math.min(290, 54 + root.page.graphSearchResults.length * 48)
        radius: 14
        color: Qt.alpha(themeManager.colors.surfaceElevated, 0.96)
        border.color: root.page.glassBorder
        clip: true
        ColumnLayout {
            anchors.fill: parent
            anchors.margins: 10
            spacing: 5
            RowLayout {
                Layout.fillWidth: true
                Label { text: root.page.graphSearchLoading ? qsTr("正在搜索真实记忆…") : (qsTr("搜索结果 · ") + root.page.graphSearchResults.length); color: root.page.graphTokenSet.textSecondary; font.pixelSize: 11; Layout.fillWidth: true }
                MipoButton { text: "×"; flat: true; implicitWidth: 28; implicitHeight: 28; padding: 0; onClicked: root.page.searchRequested("") }
            }
            ListView {
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                model: root.page.graphSearchResults
                delegate: ItemDelegate {
                    required property var modelData
                    width: ListView.view.width
                    height: 46
                    contentItem: Column {
                        spacing: 2
                        Label { width: parent.width; text: modelData.title || modelData.id || qsTr("未命名记忆"); color: root.page.graphTokenSet.textPrimary; font.pixelSize: 12; font.bold: true; elide: Text.ElideRight }
                        Label { width: parent.width; text: root.page.kindLabel(GraphData.recordKind(modelData), GraphData.recordKind(modelData)) + " · " + (modelData.project || qsTr("全局")) + (modelData.source_agent ? (" · " + AgentMeta.displayName(modelData.source_agent)) : "") + " · " + (modelData.verification || qsTr("未验证")); color: root.page.graphTokenSet.textSecondary; font.pixelSize: 10; elide: Text.ElideRight }
                    }
                    onClicked: root.page.focusRecordRequested(modelData)
                }
                Label { anchors.centerIn: parent; visible: root.page.graphSearchDone && root.page.graphSearchResults.length === 0; text: qsTr("未找到匹配记录"); color: root.page.graphTokenSet.textSecondary; font.pixelSize: 11 }
            }
        }
    }

    // Center Empty / Error Banner
    Rectangle {
        visible: root.page.graphError.length > 0
            || (!root.page.graphLoading && !root.page.graphSummaryLoading && root.page.filteredNodes().length === 0)
        z: 15
        anchors.centerIn: parent
        width: 380
        height: 112
        radius: 16
        color: root.page.glassFill
        border.color: root.page.glassBorder
        ColumnLayout {
            anchors.fill: parent
            anchors.margins: 16
            spacing: 6
            Label {
                Layout.fillWidth: true
                text: root.page.graphError.length > 0
                    ? root.page.tr("graph.failed", "图谱加载失败")
                    : (root.page.selectedGraphKinds !== null && root.page.selectedKindCount() === 0
                        ? (qsTr("当前类型「") + root.page.selectedKindSummary() + qsTr("」没有真实记忆"))
                        : root.page.tr("graph.empty", "暂无可展示的真实记忆"))
                color: root.page.graphError.length > 0 ? themeManager.colors.danger : root.page.graphTokenSet.textPrimary
                font.pixelSize: 15
                font.bold: true
                horizontalAlignment: Text.AlignHCenter
            }
            Label {
                visible: root.page.graphError.length > 0
                Layout.fillWidth: true
                text: root.page.graphError
                color: root.page.graphTokenSet.textSecondary
                font.pixelSize: 11
                elide: Text.ElideRight
                horizontalAlignment: Text.AlignHCenter
            }
            Label {
                visible: root.page.graphError.length > 0
                Layout.fillWidth: true
                text: qsTr("可点击顶栏刷新按钮重试")
                color: root.page.graphTokenSet.textSecondary
                font.pixelSize: 11
                horizontalAlignment: Text.AlignHCenter
            }
        }
    }

    // Centered Graph Nebula Loading Overlay
    MipoLoadingOverlay {
        anchors.fill: parent
        z: 20
        showDelayMs: root.page.graphNodes.length > 0 ? 220 : 100
        active: root.page.graphLoading && (!root.page.graphSummaryLoading || root.page.graphNodes.length === 0)
        orbSize: 152
        title: root.page.graphNodes.length === 0 ? qsTr("正在构建记忆星云…") : qsTr("正在加载目标视野…")
        subtitle: root.page.graphNodes.length === 0 ? qsTr("正在读取本地记忆与 3D 关系拓扑") : qsTr("请稍候，正在切换记忆星云视野")
    }

    // Background Stats Refresh Toast
    Rectangle {
        visible: root.page.graphLoading && root.page.graphSummaryLoading && root.page.graphNodes.length > 0
        z: 16
        y: root.headerBottomY + 12
        anchors.horizontalCenter: parent.horizontalCenter
        width: 248
        height: 30
        radius: 15
        color: root.page.glassFill
        border.color: root.page.glassBorder
        Label { anchors.centerIn: parent; text: qsTr("正在更新统计 · 保留当前画布"); color: root.page.graphTokenSet.textSecondary; font.pixelSize: 11 }
    }

    // Hover Tooltip
    Rectangle {
        visible: root.page.hoveredNodeId.length > 0 && root.page.nodePreview(root.page.hoveredNodeId) !== null
        z: 22
        x: Math.min(Math.max(root.page.previewX + 18, 12), root.page.width - width - 12)
        y: Math.min(Math.max(root.page.previewY + 18, root.headerBottomY + 12), root.page.height - height - 64)
        width: 256
        height: 112
        radius: 12
        color: Qt.alpha(root.page.graphTokenSet.tooltipBackground, 0.96)
        border.color: root.page.nodePreview(root.page.hoveredNodeId) ? themeManager.graphKindColor(root.page.nodePreview(root.page.hoveredNodeId).kind) : root.page.glassBorder
        ColumnLayout {
            anchors.fill: parent
            anchors.margins: 12
            spacing: 3
            Label {
                text: root.page.nodePreview(root.page.hoveredNodeId) ? root.page.nodePreview(root.page.hoveredNodeId).title : ""
                color: root.page.nodePreview(root.page.hoveredNodeId) ? themeManager.graphKindColor(root.page.nodePreview(root.page.hoveredNodeId).kind) : root.page.graphTokenSet.textPrimary
                font.pixelSize: 13; font.bold: true; elide: Text.ElideRight; Layout.fillWidth: true
            }
            Label {
                text: root.page.nodePreview(root.page.hoveredNodeId)
                    ? (root.page.kindLabel(root.page.nodePreview(root.page.hoveredNodeId).kind, root.page.nodePreview(root.page.hoveredNodeId).kind) + " · " + root.page.nodePreview(root.page.hoveredNodeId).project + (root.page.nodePreview(root.page.hoveredNodeId).sourceAgent ? (" · " + AgentMeta.displayName(root.page.nodePreview(root.page.hoveredNodeId).sourceAgent)) : ""))
                    : ""
                color: root.page.graphTokenSet.textSecondary; font.pixelSize: 11; Layout.fillWidth: true; elide: Text.ElideRight
            }
            Label {
                text: root.page.nodePreview(root.page.hoveredNodeId) ? root.page.nodePreview(root.page.hoveredNodeId).summary : ""
                color: root.page.graphTokenSet.textSecondary; font.pixelSize: 11; Layout.fillWidth: true; elide: Text.ElideRight
            }
        }
    }
}
