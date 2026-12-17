import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Item {
    id: tab
    required property var page

    signal switchTabRequested(int tabIndex)

    function dash() {
        return (page && page.hostResults && page.hostResults["memory.intel.dashboard"]) || ({});
    }
    function qSum() {
        return dash().qualitySummary || ({});
    }
    function counts() {
        return dash().counts || ({});
    }
    function activeStatus() {
        return dash().status || page.intelCapabilities() || ({});
    }
    function avgHealthPct() {
        var val = qSum().avgHealthScore;
        if (val === undefined || val === null) return "100%";
        return Math.round(Number(val) * 100) + "%";
    }
    function diagnosticsList() {
        var arr = qSum().diagnostics;
        return Array.isArray(arr) ? arr : [];
    }
    function recentSnapshots() {
        var arr = dash().recentSnapshots;
        return Array.isArray(arr) ? arr : page.snapshots().slice(0, 8);
    }

    ScrollView {
        id: wbScroll
        anchors.fill: parent
        clip: true
        contentWidth: availableWidth

        ColumnLayout {
            width: wbScroll.availableWidth
            spacing: 14

            MipoCard {
                Layout.fillWidth: true
                implicitHeight: heroCol.implicitHeight + 32
                elevated: true
                radius: 14

                ColumnLayout {
                    id: heroCol
                    anchors.fill: parent
                    anchors.margins: 16
                    spacing: 10

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 10
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 4
                            Label {
                                text: qsTr("Memory Intelligence 工作台")
                                color: themeManager.colors.text
                                font.pixelSize: 16
                                font.bold: true
                            }
                            Label {
                                text: qsTr("三大记忆智能引擎（记忆整合 · 时序冲突治理 · 自适应召回）与 Vault 事务闭环运行总览")
                                color: themeManager.colors.muted
                                font.pixelSize: 12
                                wrapMode: Text.WordWrap
                                Layout.fillWidth: true
                            }
                        }
                        MipoBadge {
                            text: (activeStatus().activeProvider && activeStatus().activeProvider.tier === "pro")
                                ? qsTr("Pro 引擎运行中")
                                : qsTr("Basic 开源基线引擎")
                            tone: (activeStatus().activeProvider && activeStatus().activeProvider.tier === "pro") ? "success" : "info"
                            dot: true
                        }
                        MipoButton {
                            implicitHeight: 32
                            text: qsTr("刷新工作台")
                            onClicked: page.hostRequested("memory.intel.dashboard", {})
                        }
                        MipoButton {
                            variant: "primary"
                            implicitHeight: 32
                            text: qsTr("全量智能扫描")
                            onClicked: page.hostRequested("memory.intel.analyze", { persist: true, maxProposals: 25 })
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        MipoButton { text: qsTr("前往记忆整合"); onClicked: tab.switchTabRequested(1) }
                        MipoButton { text: qsTr("前往冲突治理"); onClicked: tab.switchTabRequested(2) }
                        MipoButton { text: qsTr("前往自适应召回"); onClicked: tab.switchTabRequested(3) }
                        MipoButton { flat: true; text: qsTr("引擎与授权详情"); onClicked: tab.switchTabRequested(5) }
                        Item { Layout.fillWidth: true }
                    }
                }
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 12
                Repeater {
                    model: [
                        { label: qsTr("平均记忆质量"), value: tab.avgHealthPct(), icon: "sparkles", color: themeManager.colors.success },
                        { label: qsTr("待处理合并"), value: Number(counts().pendingMerges || 0), icon: "layers", color: themeManager.colors.purple },
                        { label: qsTr("待治理冲突"), value: Number(counts().pendingConflicts || 0), icon: "warning", color: themeManager.colors.danger },
                        { label: qsTr("治理快照数"), value: Number(counts().snapshotsCount || page.snapshots().length), icon: "history", color: themeManager.colors.accent },
                        { label: qsTr("近期召回记录"), value: Number(counts().recentRecallsCount || 0), icon: "search", color: themeManager.colors.text }
                    ]
                    delegate: MipoCard {
                        required property var modelData
                        Layout.fillWidth: true
                        Layout.preferredHeight: 82
                        elevated: true
                        radius: 12
                        RowLayout {
                            anchors.fill: parent
                            anchors.margins: 12
                            spacing: 10
                            Rectangle {
                                Layout.preferredWidth: 34; Layout.preferredHeight: 34; radius: 9
                                color: Qt.alpha(modelData.color, themeManager.dark ? 0.16 : 0.12)
                                Icon { anchors.centerIn: parent; name: modelData.icon; size: 16; color: modelData.color }
                            }
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 2
                                Label { text: modelData.label; color: themeManager.colors.muted; font.pixelSize: 11; elide: Text.ElideRight; Layout.fillWidth: true }
                                Label { text: String(modelData.value); color: modelData.color; font.pixelSize: 20; font.bold: true }
                            }
                        }
                    }
                }
            }

            Label {
                text: qsTr("记忆健康度与过期风险诊断")
                color: themeManager.colors.text
                font.pixelSize: 15
                font.bold: true
            }

            Label {
                visible: tab.diagnosticsList().length === 0
                text: qsTr("所有已评估记忆健康度良好，未发现过期或低质量条目。")
                color: themeManager.colors.muted
                font.pixelSize: 12
            }

            Repeater {
                model: tab.diagnosticsList()
                delegate: MipoCard {
                    required property var modelData
                    Layout.fillWidth: true
                    implicitHeight: diagCol.implicitHeight + 22
                    radius: 12
                    ColumnLayout {
                        id: diagCol
                        anchors.fill: parent
                        anchors.margins: 11
                        spacing: 6
                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 8
                            MipoBadge {
                                text: qsTr("健康度 ") + Math.round(Number(modelData.health_score || 0) * 100) + "%"
                                tone: Number(modelData.health_score || 0) < 0.6 ? "danger" : "warning"
                                compact: true
                            }
                            MipoBadge {
                                visible: Boolean(modelData.project)
                                text: String(modelData.project || "")
                                tone: "neutral"
                                compact: true
                            }
                            Label {
                                text: String(modelData.title || modelData.memory_id || qsTr("未命名记忆"))
                                color: themeManager.colors.text
                                font.pixelSize: 13
                                font.bold: true
                                elide: Text.ElideRight
                                Layout.fillWidth: true
                            }
                        }
                        Label {
                            text: String((modelData.flags || []).join(", ")) + (modelData.note ? (" · " + String(modelData.note)) : "")
                            color: themeManager.colors.muted
                            font.pixelSize: 11
                            wrapMode: Text.WordWrap
                            Layout.fillWidth: true
                        }
                    }
                }
            }

            Label {
                visible: tab.recentSnapshots().length > 0
                text: qsTr("近期记忆治理操作历史")
                color: themeManager.colors.text
                font.pixelSize: 15
                font.bold: true
            }

            Repeater {
                model: tab.recentSnapshots()
                delegate: MipoCard {
                    required property var modelData
                    Layout.fillWidth: true
                    implicitHeight: wbSnapRow.implicitHeight + 20
                    radius: 12
                    RowLayout {
                        id: wbSnapRow
                        anchors.fill: parent
                        anchors.margins: 10
                        spacing: 8
                        MipoBadge {
                            text: page.snapshotOperationLabel(modelData.operation)
                            tone: modelData.reverted_at ? "neutral" : "success"
                            compact: true
                        }
                        Label {
                            text: String(modelData.snapshot_id || "") + " · " + page.formatTime(modelData.created_at)
                            color: themeManager.colors.muted
                            font.pixelSize: 12
                            elide: Text.ElideRight
                            Layout.fillWidth: true
                        }
                        MipoButton {
                            visible: !modelData.reverted_at
                            implicitHeight: 28
                            text: qsTr("撤销恢复")
                            onClicked: page.hostRequested("memory.intel.snapshot.revert", { snapshotId: modelData.snapshot_id })
                        }
                    }
                }
            }
        }
    }
}
