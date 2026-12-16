import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Effects

Rectangle {
    id: root
    required property var page

    width: 242
    height: panelCol.implicitHeight + 28
    radius: 16
    color: root.page.glassFill
    border.color: root.page.glassBorder
    border.width: 1

    function repaintCharts() {}
    function repaintDonut() {}
    function repaintSparkline() {}

    layer.enabled: true
    layer.effect: MultiEffect {
        shadowEnabled: true
        shadowColor: themeManager.colors.shadow
        shadowBlur: 0.48
        shadowVerticalOffset: 8
    }

    Rectangle {
        visible: themeManager.dark
        anchors.left: parent.left; anchors.right: parent.right; anchors.top: parent.top
        anchors.leftMargin: 16; anchors.rightMargin: 16; anchors.topMargin: 1
        height: 1; color: Qt.rgba(1, 1, 1, 0.08)
    }

    ColumnLayout {
        id: panelCol
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        anchors.leftMargin: 15
        anchors.rightMargin: 15
        spacing: 10

        // Header
        RowLayout {
            Layout.fillWidth: true
            spacing: 6
            Label {
                text: root.page.graphMode === "global" ? qsTr("类型分布与筛选") : root.page.clusterTitle()
                color: root.page.graphTokenSet.textPrimary
                font.pixelSize: 13
                font.weight: Font.DemiBold
                elide: Text.ElideRight
                Layout.fillWidth: true
                Layout.minimumWidth: 0
            }
            MipoButton {
                text: "×"
                flat: true
                implicitWidth: 24; implicitHeight: 24; leftPadding: 0; rightPadding: 0
                onClicked: root.page.legendOpen = false
            }
        }

        // Compact Hero Total + Stacked Ratio Bar
        ColumnLayout {
            Layout.fillWidth: true
            spacing: 7

            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                Label {
                    text: (root.page.graphMode === "global" ? root.page.graphTotal : root.page.graphClusterTotal).toLocaleString()
                    color: root.page.graphTokenSet.accent
                    font.pixelSize: 22
                    font.bold: true
                }
                Item { Layout.fillWidth: true }
                Label {
                    text: root.page.populatedKindCount() + qsTr(" 种活跃类型")
                    color: root.page.graphTokenSet.textSecondary
                    font.pixelSize: 11
                }
            }

            Rectangle {
                Layout.fillWidth: true
                Layout.preferredHeight: 7
                radius: 4
                color: themeManager.dark ? Qt.rgba(1, 1, 1, 0.08) : themeManager.colors.surfaceElevated
                clip: true

                Row {
                    anchors.fill: parent
                    spacing: 1
                    Repeater {
                        model: root.page.graphKinds()
                        delegate: Rectangle {
                            required property var modelData
                            readonly property real ratio: root.page.graphTotal > 0 ? (Number(modelData.count || 0) / root.page.graphTotal) : 0
                            visible: Number(modelData.count || 0) > 0
                            width: Math.max(4, parent.width * ratio)
                            height: parent.height
                            color: modelData.color
                        }
                    }
                }
            }

            // Cluster pagination controls (when viewing a cluster page)
            RowLayout {
                visible: root.page.graphMode === "cluster"
                Layout.fillWidth: true
                spacing: 6
                MipoButton {
                    text: "‹"
                    implicitWidth: 28; implicitHeight: 24; leftPadding: 0; rightPadding: 0
                    enabled: root.page.graphClusterPage > 0 && !root.page.graphLoading
                    onClicked: root.page.clusterRequested(root.page.graphClusterKind, root.page.graphClusterPage - 1, root.page.graphClusterProject)
                }
                Label {
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    text: qsTr("第 ") + (root.page.graphClusterPage + 1) + " / " + root.page.clusterPageCount() + qsTr(" 页")
                    color: root.page.graphTokenSet.textSecondary
                    font.pixelSize: 11
                }
                MipoButton {
                    text: "›"
                    implicitWidth: 28; implicitHeight: 24; leftPadding: 0; rightPadding: 0
                    enabled: (root.page.graphClusterPage + 1) * root.page.graphClusterPageSize < root.page.graphClusterTotal && !root.page.graphLoading
                    onClicked: root.page.clusterRequested(root.page.graphClusterKind, root.page.graphClusterPage + 1, root.page.graphClusterProject)
                }
            }
        }

        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: root.page.glassSubtle }

        // Interactive Kind Filter Rows (All + Kinds)
        ColumnLayout {
            Layout.fillWidth: true
            spacing: 3

            Rectangle {
                id: allKindRow
                readonly property bool isChosen: root.page.selectedGraphKinds === null
                Layout.fillWidth: true
                Layout.preferredHeight: 26
                radius: 7
                color: isChosen ? Qt.alpha(root.page.graphTokenSet.accent, themeManager.dark ? 0.16 : 0.12)
                     : (allKindMouse.containsMouse ? themeManager.colors.hover : "transparent")

                RowLayout {
                    anchors.fill: parent; anchors.leftMargin: 7; anchors.rightMargin: 7; spacing: 7
                    Rectangle { Layout.preferredWidth: 7; Layout.preferredHeight: 7; radius: 4; color: root.page.graphTokenSet.accent }
                    Label {
                        text: qsTr("全部")
                        color: allKindRow.isChosen ? root.page.graphTokenSet.textPrimary : root.page.graphTokenSet.textSecondary
                        font.pixelSize: 11
                        font.weight: allKindRow.isChosen ? Font.DemiBold : Font.Normal
                        Layout.fillWidth: true
                    }
                    Label {
                        text: root.page.graphTotal.toLocaleString()
                        color: root.page.graphTokenSet.textPrimary
                        font.pixelSize: 11
                        font.weight: Font.DemiBold
                    }
                    Label {
                        text: "100%"
                        color: root.page.graphTokenSet.textSecondary
                        font.pixelSize: 10
                        Layout.preferredWidth: 36
                        horizontalAlignment: Text.AlignRight
                    }
                }
                MouseArea {
                    id: allKindMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: root.page.selectGraphKind("all")
                }
            }

            Repeater {
                model: root.page.graphKinds()
                delegate: Rectangle {
                    id: legendRow
                    required property var modelData
                    readonly property bool isChosen: root.page.selectedGraphKinds !== null && root.page.selectedGraphKinds.indexOf(legendRow.modelData.kind) >= 0
                    readonly property real pct: root.page.graphTotal > 0 ? (Number(legendRow.modelData.count || 0) * 100.0 / root.page.graphTotal) : 0
                    Layout.fillWidth: true
                    Layout.preferredHeight: 26
                    radius: 7
                    color: isChosen ? Qt.alpha(legendRow.modelData.color, themeManager.dark ? 0.18 : 0.12)
                         : (legendMouse.containsMouse ? themeManager.colors.hover : "transparent")

                    RowLayout {
                        anchors.fill: parent; anchors.leftMargin: 7; anchors.rightMargin: 7; spacing: 7
                        Rectangle { Layout.preferredWidth: 7; Layout.preferredHeight: 7; radius: 4; color: legendRow.modelData.color }
                        Label {
                            text: root.page.kindLabel(legendRow.modelData.kind, legendRow.modelData.label)
                            color: legendRow.isChosen ? root.page.graphTokenSet.textPrimary : root.page.graphTokenSet.textSecondary
                            font.pixelSize: 11
                            font.weight: legendRow.isChosen ? Font.DemiBold : Font.Normal
                            Layout.fillWidth: true
                        }
                        Label {
                            text: Number(legendRow.modelData.count || 0).toLocaleString()
                            color: root.page.graphTokenSet.textPrimary
                            font.pixelSize: 11
                            font.weight: Font.DemiBold
                        }
                        Label {
                            text: legendRow.pct.toFixed(1) + "%"
                            color: root.page.graphTokenSet.textSecondary
                            font.pixelSize: 10
                            Layout.preferredWidth: 36
                            horizontalAlignment: Text.AlignRight
                        }
                    }

                    MouseArea {
                        id: legendMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: root.page.selectGraphKind(legendRow.isChosen ? "all" : legendRow.modelData.kind)
                        onEntered: root.page.hoveredGraphKind = legendRow.modelData.kind
                        onExited: if (root.page.hoveredGraphKind === legendRow.modelData.kind) root.page.hoveredGraphKind = ""
                    }
                }
            }
        }
    }
}
