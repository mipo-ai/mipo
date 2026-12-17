import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Item {
    id: headerArea
    required property var page
    required property var graph

    implicitHeight: 38
    height: 38

    readonly property string activeKindKey: (headerArea.page.selectedGraphKinds !== null && headerArea.page.selectedGraphKinds.length > 0)
        ? String(headerArea.page.selectedGraphKinds[0])
        : ""
    readonly property color activeKindColor: activeKindKey.length > 0
        ? themeManager.graphKindColor(activeKindKey)
        : headerArea.page.graphTokenSet.accent

    // Left Cluster: Collapsible Stats/Legend Pill + Active Filter Chip + Global Reset
    RowLayout {
        anchors.left: parent.left
        anchors.verticalCenter: parent.verticalCenter
        spacing: 8

        Rectangle {
            id: legendTogglePill
            Layout.preferredHeight: 34
            Layout.preferredWidth: Math.min(260, legendPillRow.implicitWidth + 22)
            radius: 17
            color: headerArea.page.legendOpen
                ? Qt.alpha(headerArea.page.graphTokenSet.accent, themeManager.dark ? 0.20 : 0.14)
                : (legendPillMouse.containsMouse ? headerArea.page.graphTokenSet.surfaceHover : headerArea.page.glassFill)
            border.width: 1
            border.color: headerArea.page.legendOpen
                ? themeManager.colors.accentBorder
                : (legendPillMouse.containsMouse ? Qt.alpha(headerArea.page.graphTokenSet.accent, 0.45) : headerArea.page.glassBorder)

            RowLayout {
                id: legendPillRow
                anchors.centerIn: parent
                spacing: 7

                Rectangle {
                    Layout.preferredWidth: 7
                    Layout.preferredHeight: 7
                    radius: 4
                    color: headerArea.page.graphTokenSet.accent
                }

                Label {
                    text: headerArea.page.graphSummaryLoading && headerArea.page.graphTotal === 0
                        ? qsTr("正在读取真实统计…")
                        : (headerArea.page.graphMode === "global"
                            ? (headerArea.activeKindKey.length > 0
                                ? (headerArea.page.kindLabel(headerArea.activeKindKey, headerArea.activeKindKey)
                                    + " · " + headerArea.page.kindCount(headerArea.activeKindKey).toLocaleString()
                                    + qsTr(" 条 · ") + headerArea.page.nebulaDisplayNodes().length + qsTr(" 个主题簇"))
                                : (headerArea.page.graphTotal.toLocaleString() + qsTr(" 条记忆 · ") + headerArea.page.clusterCountSummary() + qsTr(" 个主题簇")))
                            : (headerArea.page.clusterTitle() + " · " + headerArea.page.graphClusterTotal.toLocaleString()))
                    color: headerArea.page.graphTokenSet.textPrimary
                    font.pixelSize: 12
                    font.weight: Font.Medium
                    elide: Text.ElideRight
                    Layout.maximumWidth: 204
                }

                Label {
                    text: headerArea.page.legendOpen ? "▴" : "▾"
                    color: headerArea.page.legendOpen ? headerArea.page.graphTokenSet.accent : headerArea.page.graphTokenSet.textSecondary
                    font.pixelSize: 11
                }
            }

            MouseArea {
                id: legendPillMouse
                anchors.fill: parent
                hoverEnabled: true
                cursorShape: Qt.PointingHandCursor
                onClicked: headerArea.page.legendOpen = !headerArea.page.legendOpen
            }

            ToolTip.visible: legendPillMouse.containsMouse
            ToolTip.text: headerArea.page.legendOpen ? qsTr("收起类型筛选与分布") : qsTr("展开类型筛选与分布")
            ToolTip.delay: 260
        }

        // Back to Global Pill (only in cluster/single view)
        Rectangle {
            visible: headerArea.page.graphMode !== "global"
            Layout.preferredHeight: 34
            Layout.preferredWidth: globalBackLabel.implicitWidth + 22
            radius: 17
            color: globalBackMouse.containsMouse ? headerArea.page.graphTokenSet.surfaceHover : headerArea.page.glassFill
            border.width: 1
            border.color: globalBackMouse.containsMouse ? themeManager.colors.accentBorder : headerArea.page.glassBorder

            Label {
                id: globalBackLabel
                anchors.centerIn: parent
                text: qsTr("全局")
                color: headerArea.page.graphTokenSet.accent
                font.pixelSize: 12
                font.weight: Font.DemiBold
            }
            MouseArea {
                id: globalBackMouse
                anchors.fill: parent
                hoverEnabled: true
                cursorShape: Qt.PointingHandCursor
                onClicked: {
                    var keepKinds = headerArea.page.selectedGraphKinds;
                    headerArea.page.globalRequested();
                    headerArea.page.selectedGraphKinds = keepKinds;
                }
            }
        }

        // Dismissible Active Kind Filter Chip
        Rectangle {
            visible: headerArea.activeKindKey.length > 0
            Layout.preferredHeight: 34
            Layout.preferredWidth: activeKindRow.implicitWidth + 18
            radius: 17
            color: Qt.alpha(headerArea.activeKindColor, themeManager.dark ? 0.20 : 0.14)
            border.width: 1
            border.color: Qt.alpha(headerArea.activeKindColor, themeManager.dark ? 0.72 : 0.60)

            RowLayout {
                id: activeKindRow
                anchors.centerIn: parent
                spacing: 6

                Rectangle {
                    Layout.preferredWidth: 7
                    Layout.preferredHeight: 7
                    radius: 4
                    color: headerArea.activeKindColor
                }

                Label {
                    text: headerArea.page.kindLabel(headerArea.activeKindKey, headerArea.activeKindKey)
                    color: headerArea.page.graphTokenSet.textPrimary
                    font.pixelSize: 12
                    font.weight: Font.DemiBold
                }

                Label {
                    text: "×"
                    color: headerArea.page.graphTokenSet.textSecondary
                    font.pixelSize: 13
                    font.bold: true
                }
            }

            MouseArea {
                id: clearKindMouse
                anchors.fill: parent
                hoverEnabled: true
                cursorShape: Qt.PointingHandCursor
                onClicked: headerArea.page.selectGraphKind("all")
            }

            ToolTip.visible: clearKindMouse.containsMouse
            ToolTip.text: qsTr("清除类型筛选")
            ToolTip.delay: 260
        }
    }

    // Center Unified Glass Segmented Switch: 星云探索 | 关系网络
    Rectangle {
        anchors.centerIn: parent
        visible: headerArea.width >= 740
        height: 34
        width: modeRow.implicitWidth + 8
        radius: 17
        color: headerArea.page.glassFill
        border.color: headerArea.page.glassBorder
        border.width: 1

        RowLayout {
            id: modeRow
            anchors.centerIn: parent
            spacing: 4

            Rectangle {
                id: nebulaPill
                readonly property bool activeMode: !headerArea.graph.localMode
                Layout.preferredHeight: 26
                Layout.preferredWidth: nebulaRow.implicitWidth + 22
                radius: 13
                gradient: activeMode ? goldPillGrad : null
                color: activeMode ? "transparent" : (nebulaMouse.containsMouse ? themeManager.colors.hover : "transparent")
                border.width: activeMode ? 1 : 0
                border.color: activeMode ? themeManager.colors.accentBorder : "transparent"

                Gradient {
                    id: goldPillGrad
                    GradientStop { position: 0.0; color: Qt.alpha(headerArea.page.graphTokenSet.accent, themeManager.dark ? 0.34 : 0.22) }
                    GradientStop { position: 1.0; color: Qt.alpha(headerArea.page.graphTokenSet.accent, themeManager.dark ? 0.14 : 0.08) }
                }

                RowLayout {
                    id: nebulaRow
                    anchors.centerIn: parent
                    spacing: 6
                    Icon { name: "graph"; size: 13; color: nebulaPill.activeMode ? headerArea.page.graphTokenSet.accent : headerArea.page.graphTokenSet.textSecondary }
                    Label {
                        text: qsTr("星云探索")
                        color: nebulaPill.activeMode ? themeManager.colors.accentText : headerArea.page.graphTokenSet.textSecondary
                        font.pixelSize: 12
                        font.weight: nebulaPill.activeMode ? Font.DemiBold : Font.Medium
                    }
                }
                MouseArea {
                    id: nebulaMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: headerArea.page.switchToNebulaMode()
                }
            }

            Rectangle {
                id: relPill
                readonly property bool activeMode: headerArea.graph.localMode
                Layout.preferredHeight: 26
                Layout.preferredWidth: relRow.implicitWidth + 22
                radius: 13
                gradient: activeMode ? goldPillGrad2 : null
                color: activeMode ? "transparent" : (relMouse.containsMouse ? themeManager.colors.hover : "transparent")
                border.width: activeMode ? 1 : 0
                border.color: activeMode ? themeManager.colors.accentBorder : "transparent"

                Gradient {
                    id: goldPillGrad2
                    GradientStop { position: 0.0; color: Qt.alpha(headerArea.page.graphTokenSet.accent, themeManager.dark ? 0.34 : 0.22) }
                    GradientStop { position: 1.0; color: Qt.alpha(headerArea.page.graphTokenSet.accent, themeManager.dark ? 0.14 : 0.08) }
                }

                RowLayout {
                    id: relRow
                    anchors.centerIn: parent
                    spacing: 6
                    Icon { name: "layers"; size: 13; color: relPill.activeMode ? headerArea.page.graphTokenSet.accent : headerArea.page.graphTokenSet.textSecondary }
                    Label {
                        text: qsTr("关系网络")
                        color: relPill.activeMode ? themeManager.colors.accentText : headerArea.page.graphTokenSet.textSecondary
                        font.pixelSize: 12
                        font.weight: relPill.activeMode ? Font.DemiBold : Font.Medium
                    }
                }
                MouseArea {
                    id: relMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: headerArea.page.switchToRelationNetworkMode()
                }
            }
        }
    }

    // Right Controls: Project Picker + Details Toggle + Settings Gear
    RowLayout {
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        spacing: 8

        MipoComboBox {
            id: projectPicker
            Layout.preferredWidth: 136
            implicitHeight: 34
            textRole: "label"
            model: headerArea.page.projectPickerModel()
            currentIndex: {
                var activeProj = "";
                if (!headerArea.graph.localMode && headerArea.page.graphSelectionId.indexOf("cluster:project:") === 0) {
                    var selNode = headerArea.page.graphNodeForId(headerArea.page.graphSelectionId);
                    activeProj = selNode ? (selNode.project || "") : "";
                } else if (headerArea.page.graphClusterProject.length > 0) {
                    activeProj = headerArea.page.graphClusterProject;
                }
                if (!activeProj) return 0;
                var list = headerArea.page.projectList();
                for (var i = 0; i < list.length; i++) if (list[i].project === activeProj) return i + 1;
                return 0;
            }
            onActivated: {
                var items = headerArea.page.projectPickerModel();
                var picked = items[currentIndex];
                if (!headerArea.graph.localMode) {
                    if (!picked || !picked.value) {
                        headerArea.page.graphNodeSelected("");
                    } else {
                        var projNodeId = "cluster:project:" + encodeURIComponent(picked.value);
                        headerArea.graph.focusNodeById(projNodeId);
                        headerArea.page.activateGraphNode(projNodeId);
                    }
                    return;
                }
                if (!picked || !picked.value) {
                    var targetKind = (headerArea.page.selectedGraphKinds && headerArea.page.selectedGraphKinds.length > 0)
                        ? headerArea.page.selectedGraphKinds[0]
                        : "all";
                    headerArea.page.clusterRequested(targetKind, 0, "");
                } else {
                    var projTargetKind = (headerArea.page.selectedGraphKinds && headerArea.page.selectedGraphKinds.length > 0)
                        ? headerArea.page.selectedGraphKinds[0]
                        : "project";
                    headerArea.page.clusterRequested(projTargetKind, 0, picked.value);
                }
            }
        }

        Rectangle {
            id: detailsTogglePill
            Layout.preferredHeight: 34
            Layout.preferredWidth: detailsToggleRow.implicitWidth + 20
            radius: 17
            color: headerArea.page.detailsOpen
                ? Qt.alpha(headerArea.page.graphTokenSet.accent, themeManager.dark ? 0.20 : 0.14)
                : (detailsToggleMouse.containsMouse ? headerArea.page.graphTokenSet.surfaceHover : headerArea.page.glassFill)
            border.width: 1
            border.color: headerArea.page.detailsOpen
                ? themeManager.colors.accentBorder
                : (detailsToggleMouse.containsMouse ? Qt.alpha(headerArea.page.graphTokenSet.accent, 0.45) : headerArea.page.glassBorder)

            RowLayout {
                id: detailsToggleRow
                anchors.centerIn: parent
                spacing: 5
                Icon {
                    name: "layers"
                    size: 13
                    color: headerArea.page.detailsOpen ? headerArea.page.graphTokenSet.accent : headerArea.page.graphTokenSet.textSecondary
                }
                Label {
                    text: qsTr("详情")
                    color: headerArea.page.detailsOpen ? headerArea.page.graphTokenSet.textPrimary : headerArea.page.graphTokenSet.textSecondary
                    font.pixelSize: 12
                    font.weight: headerArea.page.detailsOpen ? Font.DemiBold : Font.Medium
                }
            }

            MouseArea {
                id: detailsToggleMouse
                anchors.fill: parent
                hoverEnabled: true
                cursorShape: Qt.PointingHandCursor
                onClicked: headerArea.page.detailsOpen = !headerArea.page.detailsOpen
            }

            ToolTip.visible: detailsToggleMouse.containsMouse
            ToolTip.text: headerArea.page.detailsOpen ? qsTr("收起记忆详情面板") : qsTr("展开记忆详情面板")
            ToolTip.delay: 260
        }

        MipoIconButton {
            implicitWidth: 34
            implicitHeight: 34
            iconName: "settings"
            iconSize: 15
            highlighted: headerArea.page.settingsPopupOpen
            accessibleLabel: qsTr("图谱显示与关系设置")
            onClicked: headerArea.page.settingsPopupOpen = !headerArea.page.settingsPopupOpen
        }
    }
}
