import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Effects
import "AgentMeta.js" as AgentMeta

Item {
    id: root
    required property var page
    required property var graph
    required property real headerHeight

    readonly property var preview: root.page.activePreview()
    readonly property color accentTint: preview ? themeManager.graphKindColor(preview.kind) : root.page.graphTokenSet.accent
    readonly property bool drawerVisible: detailPanel.visible
    readonly property real drawerWidth: detailPanel.width

    // Expanded Glass Drawer (toggled via top-right 详情 pill or clicking any star)
    Rectangle {
        id: detailPanel
        visible: root.page.detailsOpen && root.preview !== null && root.page.width >= 760
        anchors.top: parent.top
        anchors.right: parent.right
        width: Math.min(304, Math.max(264, root.page.width * 0.22))
        height: Math.min(root.page.height - root.headerHeight - 78, 620)
        radius: 18
        color: root.page.glassFill
        border.color: root.page.glassBorder
        border.width: 1
        layer.enabled: true
        layer.effect: MultiEffect {
            shadowEnabled: true
            shadowColor: themeManager.colors.shadow
            shadowBlur: 0.55
            shadowVerticalOffset: 10
        }

        Rectangle {
            visible: themeManager.dark
            anchors.left: parent.left; anchors.right: parent.right; anchors.top: parent.top
            anchors.leftMargin: 18; anchors.rightMargin: 18; anchors.topMargin: 1
            height: 1; color: Qt.rgba(1, 1, 1, 0.09)
        }

        ColumnLayout {
            anchors.fill: parent
            anchors.margins: 18
            spacing: 12

            // Panel Header
            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                Icon { name: "layers"; size: 17; color: themeManager.colors.info }
                Label {
                    text: root.preview && root.preview.aggregate ? qsTr("记忆簇详情") : qsTr("记忆详情")
                    color: root.page.graphTokenSet.textPrimary
                    font.pixelSize: 15
                    font.bold: true
                    Layout.fillWidth: true
                }
                MipoButton {
                    text: "×"
                    flat: true
                    implicitWidth: 28; implicitHeight: 28; leftPadding: 0; rightPadding: 0
                    onClicked: {
                        root.page.detailsOpen = false;
                        if (root.page.graphSelectionId.length > 0) root.page.graphNodeSelected("");
                    }
                }
            }

            Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: root.page.glassSubtle }

            // Hero Cluster / Record Header
            RowLayout {
                Layout.fillWidth: true
                spacing: 12
                Rectangle {
                    Layout.preferredWidth: 44
                    Layout.preferredHeight: 44
                    radius: 13
                    color: Qt.alpha(root.accentTint, themeManager.dark ? 0.18 : 0.12)
                    border.color: Qt.alpha(root.accentTint, themeManager.dark ? 0.55 : 0.35)
                    border.width: 1
                    Icon {
                        anchors.centerIn: parent
                        name: root.preview ? root.page.kindIcon(root.preview.kind) : "layers"
                        size: 20
                        color: root.accentTint
                    }
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 3
                    Label {
                        text: root.preview ? root.preview.title : ""
                        color: root.page.graphTokenSet.textPrimary
                        font.pixelSize: 16
                        font.bold: true
                        elide: Text.ElideRight
                        Layout.fillWidth: true
                    }
                    Label {
                        text: root.preview && root.preview.aggregate
                              ? (Number(root.preview.aggregateCount || 0).toLocaleString() + qsTr(" 条记忆") + (root.page.topProjectsForPreview(root.preview).length > 0 ? (" · " + root.page.topProjectsForPreview(root.preview).length + qsTr(" 个活跃项目")) : ""))
                              : (root.preview ? ((root.preview.project || qsTr("全局")) + " · " + (root.preview.verification || "candidate")) : "")
                        color: root.page.graphTokenSet.textSecondary
                        font.pixelSize: 11
                        elide: Text.ElideRight
                        Layout.fillWidth: true
                    }
                }
            }

            Label {
                visible: root.preview && root.preview.aggregate
                Layout.fillWidth: true
                text: root.preview ? root.preview.summary : ""
                color: root.page.graphTokenSet.textSecondary
                font.pixelSize: 12
                lineHeight: 1.42
                wrapMode: Text.WordWrap
                maximumLineCount: 3
                elide: Text.ElideRight
            }

            // Aggregate Mode: 类型构成 + 相关项目 Top 5
            ColumnLayout {
                visible: root.preview !== null && root.preview.aggregate === true
                Layout.fillWidth: true
                Layout.fillHeight: true
                spacing: 12

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 8
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 6
                        Rectangle { Layout.preferredWidth: 3; Layout.preferredHeight: 12; radius: 2; color: root.page.graphTokenSet.accent }
                        Label { text: qsTr("类型构成"); color: root.page.graphTokenSet.textPrimary; font.pixelSize: 12; font.weight: Font.DemiBold; Layout.fillWidth: true }
                    }
                    Rectangle {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 8
                        radius: 4
                        color: themeManager.dark ? Qt.rgba(1, 1, 1, 0.08) : themeManager.colors.surfaceElevated
                        clip: true
                        Row {
                            anchors.fill: parent
                            Repeater {
                                model: root.preview && root.preview.composition ? root.preview.composition : []
                                delegate: Rectangle {
                                    required property var modelData
                                    width: Math.max(4, parent.width * Number(modelData.ratio || 0))
                                    height: parent.height
                                    color: modelData.color
                                }
                            }
                        }
                    }
                    Flow {
                        Layout.fillWidth: true
                        spacing: 10
                        Repeater {
                            model: root.preview && root.preview.composition ? root.preview.composition : []
                            delegate: Row {
                                required property var modelData
                                spacing: 5
                                Rectangle { width: 7; height: 7; radius: 4; anchors.verticalCenter: parent.verticalCenter; color: modelData.color }
                                Label { text: modelData.label + " " + Number(modelData.count || 0).toLocaleString() + " (" + modelData.percentText + ")"; color: root.page.graphTokenSet.textSecondary; font.pixelSize: 11 }
                            }
                        }
                    }
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    spacing: 7
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 6
                        Rectangle { Layout.preferredWidth: 3; Layout.preferredHeight: 12; radius: 2; color: root.page.graphTokenSet.accent }
                        Label { text: qsTr("相关项目 Top 5"); color: root.page.graphTokenSet.textPrimary; font.pixelSize: 12; font.weight: Font.DemiBold; Layout.fillWidth: true }
                    }

                    ListView {
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        clip: true
                        spacing: 6
                        model: root.page.topProjectsForPreview(root.preview)
                        delegate: Rectangle {
                            id: topicRow
                            required property var modelData
                            width: ListView.view.width
                            height: 36
                            radius: 9
                            color: topicMouse.containsMouse
                                ? themeManager.colors.hover
                                : (themeManager.dark ? Qt.rgba(1, 1, 1, 0.04) : themeManager.colors.surfaceRaised)
                            border.width: 1
                            border.color: topicMouse.containsMouse ? themeManager.colors.accentBorder : root.page.glassSubtle

                            RowLayout {
                                anchors.fill: parent; anchors.leftMargin: 10; anchors.rightMargin: 10; spacing: 8
                                Icon { name: "layers"; size: 13; color: root.accentTint }
                                Label { text: topicRow.modelData.name; color: root.page.graphTokenSet.textPrimary; font.pixelSize: 12; elide: Text.ElideRight; Layout.fillWidth: true }
                                Label { text: Number(topicRow.modelData.count || 0).toLocaleString(); color: root.page.graphTokenSet.textSecondary; font.pixelSize: 11; font.weight: Font.DemiBold }
                            }
                            MouseArea {
                                id: topicMouse
                                anchors.fill: parent
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                onClicked: {
                                    if (!root.graph.localMode) {
                                        var projId = "cluster:project:" + encodeURIComponent(topicRow.modelData.project);
                                        root.graph.focusNodeById(projId);
                                        root.page.activateGraphNode(projId);
                                    } else {
                                        var k = (root.page.selectedGraphKinds && root.page.selectedGraphKinds.length > 0)
                                            ? root.page.selectedGraphKinds[0]
                                            : "project";
                                        root.page.clusterRequested(k, 0, topicRow.modelData.project);
                                    }
                                }
                            }
                        }
                        Label {
                            anchors.centerIn: parent
                            visible: root.page.topProjectsForPreview(root.preview).length === 0
                            text: qsTr("暂无项目归类统计")
                            color: root.page.graphTokenSet.textSecondary
                            font.pixelSize: 11
                        }
                    }
                }

                Rectangle {
                    visible: root.preview !== null && root.preview.expandable === true
                    Layout.fillWidth: true
                    Layout.preferredHeight: 40
                    radius: 11
                    gradient: Gradient {
                        GradientStop { position: 0.0; color: Qt.alpha(root.page.graphTokenSet.accent, themeManager.dark ? (ctaMouse.containsMouse ? 0.36 : 0.24) : 0.18) }
                        GradientStop { position: 1.0; color: Qt.alpha(root.page.graphTokenSet.accent, themeManager.dark ? (ctaMouse.containsMouse ? 0.18 : 0.10) : 0.08) }
                    }
                    border.width: 1
                    border.color: ctaMouse.containsMouse ? root.page.graphTokenSet.accent : themeManager.colors.accentBorder

                    RowLayout {
                        anchors.centerIn: parent
                        spacing: 6
                        Label { text: "→"; color: root.page.graphTokenSet.accent; font.pixelSize: 14; font.bold: true }
                        Label { text: qsTr("查看该簇的全部记忆"); color: themeManager.dark ? "#ffe8ae" : themeManager.colors.accentText; font.pixelSize: 13; font.weight: Font.DemiBold }
                    }

                    MouseArea {
                        id: ctaMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: {
                            var preview = root.preview;
                            if (preview && preview.aggregate) {
                                if (preview.projectAggregate) {
                                    var k2 = (root.page.selectedGraphKinds && root.page.selectedGraphKinds.length > 0)
                                        ? root.page.selectedGraphKinds[0]
                                        : "project";
                                    root.page.clusterRequested(k2, 0, preview.project);
                                } else {
                                    root.page.clusterRequested(preview.expandKind, 0, "");
                                }
                            }
                        }
                    }
                }
            }

            // Record / Task / Skill Detail Mode
            ColumnLayout {
                visible: root.preview !== null && root.preview.aggregate !== true
                Layout.fillWidth: true
                Layout.fillHeight: true
                spacing: 9

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 6
                    Icon { name: "checkbox"; size: 13; color: root.page.graphTokenSet.textSecondary }
                    Label { text: root.preview && root.preview.taskId ? qsTr("来源任务") : qsTr("所属项目"); color: root.page.graphTokenSet.textSecondary; font.pixelSize: 12 }
                    Label { Layout.fillWidth: true; horizontalAlignment: Text.AlignRight; text: root.preview ? (root.preview.taskId || root.preview.project || qsTr("全局")) : qsTr("全局"); color: root.page.graphTokenSet.textPrimary; font.pixelSize: 12; elide: Text.ElideRight }
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 6
                    Icon { name: "shield"; size: 13; color: root.page.graphTokenSet.textSecondary }
                    Label { text: qsTr("验证状态"); color: root.page.graphTokenSet.textSecondary; font.pixelSize: 12 }
                    Label {
                        Layout.fillWidth: true
                        horizontalAlignment: Text.AlignRight
                        text: root.preview ? (root.preview.verification || "candidate") : ""
                        color: root.preview && root.preview.verification === "verified" ? "#34D399" : root.page.graphTokenSet.textPrimary
                        font.pixelSize: 12
                        font.weight: Font.DemiBold
                    }
                }

                RowLayout {
                    visible: Boolean(root.preview && root.preview.sourceAgent)
                    Layout.fillWidth: true
                    spacing: 6
                    Icon { name: "agent"; size: 13; color: root.page.graphTokenSet.textSecondary }
                    Label { text: qsTr("写入 Agent"); color: root.page.graphTokenSet.textSecondary; font.pixelSize: 12 }
                    Label {
                        Layout.fillWidth: true
                        horizontalAlignment: Text.AlignRight
                        text: root.preview && root.preview.sourceAgent ? AgentMeta.displayName(root.preview.sourceAgent) : ""
                        color: root.preview && root.preview.sourceAgent ? AgentMeta.badgeColor(root.preview.sourceAgent, themeManager.dark) : root.page.graphTokenSet.textPrimary
                        font.pixelSize: 12
                        font.weight: Font.DemiBold
                        elide: Text.ElideRight
                    }
                }

                Flow {
                    Layout.fillWidth: true
                    spacing: 6
                    Repeater {
                        model: root.page.tags(root.preview)
                        delegate: Rectangle {
                            required property var modelData
                            width: tagLabel.implicitWidth + 18
                            height: 24
                            radius: 12
                            color: modelData.kind ? Qt.alpha(themeManager.graphKindColor(modelData.kind), 0.16) : (themeManager.dark ? Qt.rgba(1, 1, 1, 0.06) : themeManager.colors.surfaceRaised)
                            border.color: modelData.kind ? themeManager.graphKindColor(modelData.kind) : root.page.glassBorder
                            Label {
                                id: tagLabel
                                anchors.centerIn: parent
                                text: modelData.label
                                color: modelData.kind ? themeManager.graphKindColor(modelData.kind) : root.page.graphTokenSet.textSecondary
                                font.pixelSize: 11
                            }
                        }
                    }
                }

                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 136
                    radius: 11
                    color: themeManager.dark ? Qt.rgba(1, 1, 1, 0.03) : themeManager.colors.surfaceRaised
                    border.color: root.page.glassSubtle
                    ColumnLayout {
                        anchors.fill: parent
                        anchors.margins: 10
                        spacing: 6
                        Label { text: qsTr("真实关联 · ") + root.page.relationItems(root.page.graphSelectionId).length; color: root.page.graphTokenSet.textSecondary; font.pixelSize: 11; font.bold: true }
                        ListView {
                            Layout.fillWidth: true
                            Layout.fillHeight: true
                            clip: true
                            spacing: 3
                            model: root.page.relationItems(root.page.graphSelectionId)
                            delegate: ItemDelegate {
                                required property var modelData
                                width: ListView.view.width
                                height: 30
                                enabled: modelData.targetId.length > 0
                                contentItem: RowLayout {
                                    spacing: 6
                                    Label { text: modelData.direction; color: root.page.graphTokenSet.textSecondary; font.pixelSize: 12 }
                                    Rectangle { Layout.preferredWidth: 7; Layout.preferredHeight: 7; radius: 4; color: themeManager.graphKindColor(modelData.kind) }
                                    Label { text: modelData.relationType + " · " + modelData.title; color: root.page.graphTokenSet.textPrimary; font.pixelSize: 11; elide: Text.ElideRight; Layout.fillWidth: true }
                                }
                                onClicked: root.page.revealGraphNode(modelData.targetId)
                            }
                            Label {
                                anchors.centerIn: parent
                                visible: root.page.relationItems(root.page.graphSelectionId).length === 0
                                text: qsTr("暂无可从真实字段确认的关系")
                                color: root.page.graphTokenSet.textSecondary
                                font.pixelSize: 11
                            }
                        }
                    }
                }

                Label { text: qsTr("内容摘要"); color: root.page.graphTokenSet.textPrimary; font.pixelSize: 12; font.weight: Font.DemiBold }
                ScrollView {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    clip: true
                    Label {
                        width: Math.max(0, detailPanel.width - 36)
                        text: root.preview ? root.preview.summary : ""
                        color: root.page.graphTokenSet.textSecondary
                        font.pixelSize: 12
                        lineHeight: 1.4
                        wrapMode: Text.WordWrap
                    }
                }

                Label {
                    visible: root.page.selectedHistory.length > 0
                    text: qsTr("历史版本：") + root.page.selectedHistory.length
                    color: themeManager.colors.muted
                    font.pixelSize: 11
                }

                GridLayout {
                    Layout.fillWidth: true
                    columns: 2
                    columnSpacing: 8
                    rowSpacing: 8
                    MipoButton { Layout.fillWidth: true; implicitHeight: 34; text: qsTr("编辑"); enabled: root.page.selectedRecord !== null && Boolean(root.page.selectedRecord.id); onClicked: root.page.memoryEditorRequested(root.page.selectedRecord) }
                    MipoButton { Layout.fillWidth: true; implicitHeight: 34; text: qsTr("有帮助"); enabled: root.page.selectedRecord !== null && Boolean(root.page.selectedRecord.id); onClicked: root.page.feedbackRequested(true) }
                    MipoButton { Layout.fillWidth: true; implicitHeight: 34; text: qsTr("需改进"); enabled: root.page.selectedRecord !== null && Boolean(root.page.selectedRecord.id); onClicked: root.page.feedbackRequested(false) }
                    MipoButton { Layout.fillWidth: true; implicitHeight: 34; text: qsTr("历史"); enabled: root.page.selectedRecord !== null && Boolean(root.page.selectedRecord.id); onClicked: root.page.historyRequested("record", root.page.selectedRecord.id) }
                }
            }
        }
    }
}
