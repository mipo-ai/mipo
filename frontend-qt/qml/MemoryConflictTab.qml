import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Item {
    id: tab
    required property var page
    property bool showHistory: false
    property var selectedActiveByProposal: ({})

    function conflictProposals() {
        return page.pendingProposals().filter(function(p) {
            return p.kind === "contradiction" || p.kind === "temporal_supersede";
        });
    }

    function conflictSnapshots() {
        return page.snapshots().filter(function(s) {
            return s.operation === "contradiction" || s.operation === "temporal_supersede" || s.operation === "keep_both";
        });
    }

    function chosenIdFor(prop) {
        var pid = String((prop && prop.proposal_id) || "");
        if (pid && tab.selectedActiveByProposal[pid]) {
            return String(tab.selectedActiveByProposal[pid]);
        }
        if (prop && prop.active_memory_id) {
            return String(prop.active_memory_id);
        }
        if (prop && prop.target_memory_ids && prop.target_memory_ids.length > 0) {
            return String(prop.target_memory_ids[0]);
        }
        return "";
    }

    function pickActiveFor(proposalId, memoryId) {
        var next = Object.assign({}, tab.selectedActiveByProposal);
        next[String(proposalId)] = String(memoryId);
        tab.selectedActiveByProposal = next;
    }

    ScrollView {
        id: conflictScroll
        anchors.fill: parent
        clip: true
        contentWidth: availableWidth

        ColumnLayout {
            width: conflictScroll.availableWidth
            spacing: 14

            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                Label {
                    text: tab.showHistory ? qsTr("冲突治理历史记录") : qsTr("时序演进与多来源冲突治理")
                    color: themeManager.colors.text
                    font.pixelSize: 15
                    font.bold: true
                    Layout.fillWidth: true
                }
                MipoButton {
                    text: tab.showHistory ? qsTr("返回待处理冲突") : (qsTr("历史处理结果 (") + tab.conflictSnapshots().length + ")")
                    onClicked: tab.showHistory = !tab.showHistory
                }
                MipoButton {
                    variant: "primary"
                    text: qsTr("检测冲突演进")
                    onClicked: page.hostRequested("memory.intel.analyze", { persist: true, maxProposals: 20 })
                }
            }

            ColumnLayout {
                visible: !tab.showHistory && tab.conflictProposals().length === 0
                Layout.fillWidth: true
                Layout.topMargin: 36
                spacing: 8
                Icon { Layout.alignment: Qt.AlignHCenter; name: "shield"; size: 28; color: themeManager.colors.success; opacity: 0.75 }
                Label {
                    Layout.alignment: Qt.AlignHCenter
                    text: qsTr("暂无待处理冲突或版本演进争议；历史事实与用户明确偏好始终受非破坏性保护")
                    color: themeManager.colors.muted
                    font.pixelSize: 13
                }
            }

            Repeater {
                model: tab.showHistory ? [] : tab.conflictProposals()
                delegate: MipoCard {
                    id: cPropCard
                    required property var modelData
                    readonly property string currentChosen: tab.chosenIdFor(cPropCard.modelData)
                    Layout.fillWidth: true
                    implicitHeight: cPropCol.implicitHeight + 32
                    elevated: true
                    radius: 14

                    ColumnLayout {
                        id: cPropCol
                        anchors.fill: parent
                        anchors.margins: 16
                        spacing: 10

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 8
                            MipoBadge { text: page.proposalKindLabel(modelData.kind); tone: page.proposalKindTone(modelData.kind); dot: true }
                            MipoBadge {
                                visible: Boolean(modelData.conflict_type)
                                text: String(modelData.conflict_type || "")
                                tone: "warning"
                                compact: true
                            }
                            MipoBadge {
                                text: qsTr("置信度 ") + Math.round(Number(modelData.confidence || 0) * 100) + "%"
                                tone: "info"
                                compact: true
                            }
                            Item { Layout.fillWidth: true }
                            Label { text: page.formatTime(modelData.created_at); color: themeManager.colors.faint; font.pixelSize: 11 }
                        }

                        Label {
                            text: qsTr("冲突原因与解决依据：") + String(modelData.reason || "")
                            color: themeManager.colors.text
                            font.pixelSize: 12
                            wrapMode: Text.WordWrap
                            Layout.fillWidth: true
                        }

                        Repeater {
                            model: modelData.target_records || []
                            delegate: Rectangle {
                                required property var modelData
                                readonly property var parentProp: cPropCard.modelData
                                readonly property bool isChosen: String(modelData.id || "") === cPropCard.currentChosen
                                Layout.fillWidth: true
                                implicitHeight: cRecCol.implicitHeight + 18
                                radius: 10
                                color: isChosen ? Qt.alpha(themeManager.colors.accent, themeManager.dark ? 0.12 : 0.06) : themeManager.colors.surface
                                border.color: isChosen ? themeManager.colors.accentBorder : themeManager.colors.border

                                ColumnLayout {
                                    id: cRecCol
                                    anchors.fill: parent
                                    anchors.margins: 9
                                    spacing: 5
                                    RowLayout {
                                        Layout.fillWidth: true
                                        spacing: 6
                                        MipoButton {
                                            implicitHeight: 26
                                            variant: isChosen ? "primary" : "default"
                                            text: isChosen ? qsTr("选为当前事实 ✓") : qsTr("选为此版本")
                                            onClicked: tab.pickActiveFor(parentProp.proposal_id, modelData.id)
                                        }
                                        MipoBadge {
                                            visible: parentProp.active_memory_id === modelData.id
                                            text: qsTr("引擎建议保留")
                                            tone: "success"
                                            compact: true
                                        }
                                        MipoBadge {
                                            visible: Boolean(modelData.verification)
                                            text: String(modelData.verification || "")
                                            tone: modelData.verification === "inferred" ? "warning" : "info"
                                            compact: true
                                        }
                                        MipoBadge {
                                            visible: Boolean(modelData.source_agent)
                                            text: qsTr("来源：") + String(modelData.source_agent || "")
                                            tone: "neutral"
                                            compact: true
                                        }
                                        Label {
                                            text: page.formatTime(modelData.updated_at || modelData.created_at)
                                            color: themeManager.colors.faint
                                            font.pixelSize: 11
                                        }
                                        Item { Layout.fillWidth: true }
                                        MipoButton {
                                            flat: true
                                            implicitHeight: 26
                                            text: qsTr("查看详情")
                                            onClicked: page.recordSelected(modelData)
                                        }
                                    }
                                    Label {
                                        text: String(modelData.title || qsTr("未命名"))
                                        color: themeManager.colors.text
                                        font.pixelSize: 13
                                        font.bold: true
                                        wrapMode: Text.WordWrap
                                        Layout.fillWidth: true
                                    }
                                    Label {
                                        text: String(modelData.summary || modelData.body || "")
                                        color: themeManager.colors.muted
                                        font.pixelSize: 12
                                        wrapMode: Text.WordWrap
                                        Layout.fillWidth: true
                                    }
                                }
                            }
                        }

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 8
                            Label {
                                text: qsTr("旧版本将标记为 historical 并完整保留，亦可保留多个版本")
                                color: themeManager.colors.faint
                                font.pixelSize: 11
                            }
                            Item { Layout.fillWidth: true }
                            MipoButton {
                                variant: "primary"
                                text: qsTr("确认最终事实")
                                onClicked: page.hostRequested("memory.intel.proposal.apply", {
                                    proposalId: modelData.proposal_id,
                                    approved: true,
                                    chosenActiveMemoryId: cPropCard.currentChosen
                                })
                            }
                            MipoButton {
                                text: qsTr("保留多个事实版本")
                                onClicked: page.hostRequested("memory.intel.proposal.keep_both", {
                                    proposalId: modelData.proposal_id,
                                    note: "User chose to preserve multiple fact versions concurrently"
                                })
                            }
                            MipoButton {
                                flat: true
                                text: qsTr("忽略建议")
                                onClicked: page.hostRequested("memory.intel.proposal.dismiss", { proposalId: modelData.proposal_id })
                            }
                        }
                    }
                }
            }

            Repeater {
                model: tab.showHistory ? tab.conflictSnapshots() : []
                delegate: MipoCard {
                    required property var modelData
                    Layout.fillWidth: true
                    implicitHeight: cSnapCol.implicitHeight + 24
                    elevated: true
                    radius: 12
                    ColumnLayout {
                        id: cSnapCol
                        anchors.fill: parent
                        anchors.margins: 12
                        spacing: 6
                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 8
                            MipoBadge { text: page.snapshotOperationLabel(modelData.operation); tone: modelData.reverted_at ? "neutral" : "success"; dot: true }
                            MipoBadge { text: modelData.reverted_at ? qsTr("已撤销恢复") : qsTr("已应用生效"); tone: modelData.reverted_at ? "warning" : "info"; compact: true }
                            Label { text: page.formatTime(modelData.created_at); color: themeManager.colors.faint; font.pixelSize: 11 }
                            Item { Layout.fillWidth: true }
                            MipoButton {
                                visible: !modelData.reverted_at
                                text: qsTr("撤销冲突处理")
                                onClicked: page.hostRequested("memory.intel.snapshot.revert", { snapshotId: modelData.snapshot_id })
                            }
                            MipoButton {
                                visible: !modelData.reverted_at && page.isConcurrentError(page.intelLastError())
                                variant: "danger"
                                text: qsTr("强制撤销")
                                onClicked: page.pendingForceRevertSnapshotId = String(modelData.snapshot_id || "")
                            }
                        }
                        Label {
                            text: qsTr("快照 ID：") + String(modelData.snapshot_id || "")
                            color: themeManager.colors.muted
                            font.pixelSize: 12
                            Layout.fillWidth: true
                        }
                    }
                }
            }
        }
    }
}
