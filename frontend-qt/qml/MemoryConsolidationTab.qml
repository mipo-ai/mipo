import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Item {
    id: tab
    required property var page
    property bool showHistory: false

    function mergeProposals() {
        return page.pendingProposals().filter(function(p) {
            return p.kind === "merge" || p.kind === "archive_low_value" || p.kind === "skill_draft" || p.kind === "skill_update";
        });
    }

    function mergeSnapshots() {
        return page.snapshots().filter(function(s) {
            return s.operation === "merge" || s.operation === "archive_low_value" || s.operation === "skill_draft" || s.operation === "skill_update";
        });
    }

    ScrollView {
        id: mergeScroll
        anchors.fill: parent
        clip: true
        contentWidth: availableWidth

        ColumnLayout {
            width: mergeScroll.availableWidth
            spacing: 14

            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                Label {
                    text: tab.showHistory ? qsTr("整合历史与合并快照") : qsTr("记忆整合与关联聚类建议")
                    color: themeManager.colors.text
                    font.pixelSize: 15
                    font.bold: true
                    Layout.fillWidth: true
                }
                MipoButton {
                    text: tab.showHistory ? qsTr("查看待审核整合") : (qsTr("查看整合历史 (") + tab.mergeSnapshots().length + ")")
                    onClicked: tab.showHistory = !tab.showHistory
                }
                MipoButton {
                    variant: "primary"
                    text: qsTr("扫描重复与聚类")
                    onClicked: page.hostRequested("memory.intel.analyze", { persist: true, maxProposals: 20 })
                }
            }

            ColumnLayout {
                visible: !tab.showHistory && tab.mergeProposals().length === 0
                Layout.fillWidth: true
                Layout.topMargin: 36
                spacing: 8
                Icon { Layout.alignment: Qt.AlignHCenter; name: "layers"; size: 28; color: themeManager.colors.muted; opacity: 0.7 }
                Label {
                    Layout.alignment: Qt.AlignHCenter
                    text: qsTr("暂无待审核的记忆整合建议，可点击右上角「扫描重复与聚类」检测相似和关联记忆")
                    color: themeManager.colors.muted
                    font.pixelSize: 13
                }
            }

            Repeater {
                model: tab.showHistory ? [] : tab.mergeProposals()
                delegate: MipoCard {
                    id: mergePropCard
                    required property var modelData
                    Layout.fillWidth: true
                    implicitHeight: mergePropCol.implicitHeight + 32
                    elevated: true
                    radius: 14

                    ColumnLayout {
                        id: mergePropCol
                        anchors.fill: parent
                        anchors.margins: 16
                        spacing: 10

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 8
                            MipoBadge { text: page.proposalKindLabel(modelData.kind); tone: page.proposalKindTone(modelData.kind); dot: true }
                            MipoBadge {
                                text: qsTr("置信度 ") + Math.round(Number(modelData.confidence || 0) * 100) + "%"
                                tone: "info"
                                compact: true
                            }
                            MipoBadge {
                                visible: Boolean(modelData.relation_class)
                                text: String(modelData.relation_class || "")
                                tone: "purple"
                                compact: true
                            }
                            MipoBadge {
                                text: String(modelData.provider_id || "basic")
                                tone: "neutral"
                                compact: true
                            }
                            Item { Layout.fillWidth: true }
                            Label { text: page.formatTime(modelData.created_at); color: themeManager.colors.faint; font.pixelSize: 11 }
                        }

                        Label {
                            text: qsTr("合并原因：") + String(modelData.reason || "")
                            color: themeManager.colors.text
                            font.pixelSize: 12
                            wrapMode: Text.WordWrap
                            Layout.fillWidth: true
                        }

                        Label {
                            visible: Boolean(modelData.target_records && modelData.target_records.length > 0)
                            text: qsTr("原始与关联记忆（合并后将保留完整来源并标记 consolidated，不删除原记录）：")
                            color: themeManager.colors.muted
                            font.pixelSize: 12
                        }

                        Repeater {
                            model: modelData.target_records || []
                            delegate: Rectangle {
                                required property var modelData
                                Layout.fillWidth: true
                                implicitHeight: mSrcCol.implicitHeight + 16
                                radius: 10
                                color: themeManager.colors.surface
                                border.color: themeManager.colors.border
                                ColumnLayout {
                                    id: mSrcCol
                                    anchors.fill: parent
                                    anchors.margins: 8
                                    spacing: 4
                                    RowLayout {
                                        Layout.fillWidth: true
                                        spacing: 6
                                        MipoBadge {
                                            visible: Boolean(modelData.source_agent)
                                            text: qsTr("来源：") + String(modelData.source_agent || "")
                                            tone: "info"
                                            compact: true
                                        }
                                        Label {
                                            text: String(modelData.title || qsTr("未命名"))
                                            color: themeManager.colors.text
                                            font.pixelSize: 13
                                            font.bold: true
                                            elide: Text.ElideRight
                                            Layout.fillWidth: true
                                        }
                                        MipoButton {
                                            flat: true
                                            implicitHeight: 24
                                            text: qsTr("查看详情")
                                            onClicked: page.recordSelected(modelData)
                                        }
                                    }
                                    Label {
                                        text: String(modelData.summary || modelData.body || "")
                                        color: themeManager.colors.muted
                                        font.pixelSize: 12
                                        wrapMode: Text.WordWrap
                                        maximumLineCount: 2
                                        elide: Text.ElideRight
                                        Layout.fillWidth: true
                                    }
                                }
                            }
                        }

                        Rectangle {
                            visible: Boolean(modelData.proposed_record || modelData.proposed_skill)
                            Layout.fillWidth: true
                            implicitHeight: mPreviewCol.implicitHeight + 20
                            radius: 10
                            color: Qt.alpha(themeManager.colors.accent, themeManager.dark ? 0.10 : 0.06)
                            border.color: themeManager.colors.accentBorder
                            ColumnLayout {
                                id: mPreviewCol
                                anchors.fill: parent
                                anchors.margins: 10
                                spacing: 4
                                MipoBadge {
                                    text: modelData.proposed_skill ? qsTr("提炼技能草案") : qsTr("合并后的结果预览")
                                    tone: "accent"
                                    compact: true
                                }
                                Label {
                                    text: modelData.proposed_record
                                        ? String(modelData.proposed_record.title || qsTr("合并记忆"))
                                        : String((modelData.proposed_skill && modelData.proposed_skill.name) || qsTr("技能草案"))
                                    color: themeManager.colors.text
                                    font.pixelSize: 13
                                    font.bold: true
                                    wrapMode: Text.WordWrap
                                    Layout.fillWidth: true
                                }
                                Label {
                                    text: modelData.proposed_record
                                        ? String(modelData.proposed_record.body || modelData.proposed_record.summary || "")
                                        : String((modelData.proposed_skill && (modelData.proposed_skill.description || modelData.proposed_skill.body)) || "")
                                    color: themeManager.colors.textSecondary
                                    font.pixelSize: 12
                                    wrapMode: Text.WordWrap
                                    maximumLineCount: 4
                                    elide: Text.ElideRight
                                    Layout.fillWidth: true
                                }
                            }
                        }

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 8
                            Label {
                                text: qsTr("合并前自动保存修订快照，支持随时撤销")
                                color: themeManager.colors.faint
                                font.pixelSize: 11
                            }
                            Item { Layout.fillWidth: true }
                            MipoButton {
                                variant: "primary"
                                text: qsTr("确认合并")
                                onClicked: page.hostRequested("memory.intel.proposal.apply", { proposalId: modelData.proposal_id, approved: true })
                            }
                            MipoButton {
                                flat: true
                                text: qsTr("拒绝建议")
                                onClicked: page.hostRequested("memory.intel.proposal.dismiss", { proposalId: modelData.proposal_id })
                            }
                        }
                    }
                }
            }

            Repeater {
                model: tab.showHistory ? tab.mergeSnapshots() : []
                delegate: MipoCard {
                    required property var modelData
                    Layout.fillWidth: true
                    implicitHeight: mSnapCol.implicitHeight + 24
                    elevated: true
                    radius: 12
                    ColumnLayout {
                        id: mSnapCol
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
                                text: qsTr("撤销合并")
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
