import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Item {
    id: tab
    required property var page
    property string queryDraft: ""
    property string projectDraft: ""
    property string budgetDraft: "1200"
    property bool showFiltered: false

    function inspectResult() {
        return (page && page.hostResults && page.hostResults["memory.intel.recall.inspect"]) || null;
    }
    function rankedItems() {
        var r = inspectResult();
        return (r && Array.isArray(r.ranked)) ? r.ranked : [];
    }
    function filteredItems() {
        var r = inspectResult();
        return (r && Array.isArray(r.filteredOut)) ? r.filteredOut : [];
    }
    function recallHistory() {
        var res = page && page.hostResults && page.hostResults["memory.intel.recall.history"];
        return (res && Array.isArray(res.history)) ? res.history : [];
    }
    function runInspect() {
        var budgetNum = parseInt(tab.budgetDraft, 10);
        if (isNaN(budgetNum) || budgetNum < 0) budgetNum = 0;
        page.hostRequested("memory.intel.recall.inspect", {
            query: tab.queryDraft.trim(),
            project: tab.projectDraft.trim(),
            topK: 8,
            tokenBudget: budgetNum
        });
    }

    ScrollView {
        id: recallScroll
        anchors.fill: parent
        clip: true
        contentWidth: availableWidth

        ColumnLayout {
            width: recallScroll.availableWidth
            spacing: 14

            MipoCard {
                Layout.fillWidth: true
                implicitHeight: searchBarCol.implicitHeight + 28
                elevated: true
                radius: 14
                ColumnLayout {
                    id: searchBarCol
                    anchors.fill: parent
                    anchors.margins: 14
                    spacing: 10

                    Label {
                        text: qsTr("自适应记忆召回检验与反馈")
                        color: themeManager.colors.text
                        font.pixelSize: 15
                        font.bold: true
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        MipoTextField {
                            Layout.fillWidth: true
                            implicitHeight: 36
                            placeholderText: qsTr("输入检索问题或关键词（支持中英文混合 / 非连续词 / 版本号）...")
                            text: tab.queryDraft
                            onTextChanged: tab.queryDraft = text
                            onAccepted: tab.runInspect()
                        }
                        MipoTextField {
                            Layout.preferredWidth: 140
                            implicitHeight: 36
                            placeholderText: qsTr("项目过滤（可选）")
                            text: tab.projectDraft
                            onTextChanged: tab.projectDraft = text
                            onAccepted: tab.runInspect()
                        }
                        MipoTextField {
                            Layout.preferredWidth: 120
                            implicitHeight: 36
                            placeholderText: qsTr("Token 预算")
                            text: tab.budgetDraft
                            onTextChanged: tab.budgetDraft = text
                            onAccepted: tab.runInspect()
                        }
                        MipoButton {
                            variant: "primary"
                            implicitHeight: 36
                            text: qsTr("测试召回排序")
                            onClicked: tab.runInspect()
                        }
                    }

                    RowLayout {
                        visible: tab.inspectResult() !== null
                        Layout.fillWidth: true
                        spacing: 8
                        MipoBadge {
                            text: qsTr("执行引擎：") + String((tab.inspectResult() && tab.inspectResult().meta && tab.inspectResult().meta.provider_id) || "basic")
                            tone: (tab.inspectResult() && tab.inspectResult().meta && tab.inspectResult().meta.tier === "pro") ? "success" : "info"
                            compact: true
                        }
                        MipoBadge {
                            text: qsTr("总 Token 估算：") + Number((tab.inspectResult() && tab.inspectResult().totalTokens) || 0)
                            tone: "neutral"
                            compact: true
                        }
                        MipoBadge {
                            visible: Number((tab.inspectResult() && tab.inspectResult().budgetTruncated) || 0) > 0
                            text: qsTr("预算截断：") + Number((tab.inspectResult() && tab.inspectResult().budgetTruncated) || 0) + qsTr(" 条")
                            tone: "warning"
                            compact: true
                        }
                        Label {
                            text: qsTr("耗时 ") + Math.round(Number((tab.inspectResult() && tab.inspectResult().latencyMs) || 0) * 10) / 10 + " ms"
                            color: themeManager.colors.muted
                            font.pixelSize: 11
                        }
                        Item { Layout.fillWidth: true }
                        MipoButton {
                            flat: true
                            implicitHeight: 26
                            text: tab.showFiltered
                                ? qsTr("收起未命中与已过滤候选")
                                : (qsTr("查看未命中/过滤候选 (") + tab.filteredItems().length + ")")
                            onClicked: tab.showFiltered = !tab.showFiltered
                        }
                    }
                }
            }

            Repeater {
                model: tab.rankedItems()
                delegate: MipoCard {
                    required property var modelData
                    Layout.fillWidth: true
                    implicitHeight: rCol.implicitHeight + 26
                    elevated: true
                    radius: 12
                    ColumnLayout {
                        id: rCol
                        anchors.fill: parent
                        anchors.margins: 13
                        spacing: 6
                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 6
                            MipoBadge {
                                text: qsTr("相关性 ") + (Math.round(Number(modelData.score || 0) * 10) / 10)
                                tone: modelData.confidence_band === "high" ? "success" : (modelData.confidence_band === "medium" ? "info" : "warning")
                                compact: true
                            }
                            MipoBadge {
                                visible: Boolean(modelData.confidence_band)
                                text: String(modelData.confidence_band || "")
                                tone: "neutral"
                                compact: true
                            }
                            MipoBadge {
                                text: "~" + Number(modelData.token_estimate || 0) + " tok"
                                tone: "neutral"
                                compact: true
                            }
                            MipoBadge {
                                visible: Boolean(modelData.source_agent)
                                text: String(modelData.source_agent || "")
                                tone: "info"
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
                            MipoButton {
                                implicitHeight: 26
                                text: qsTr("有帮助 +1")
                                onClicked: page.hostRequested("memory.intel.feedback", { memoryId: modelData.memory_id, helpful: true })
                            }
                            MipoButton {
                                flat: true
                                implicitHeight: 26
                                text: qsTr("不准确 -1")
                                onClicked: page.hostRequested("memory.intel.feedback", { memoryId: modelData.memory_id, helpful: false })
                            }
                        }
                        Label {
                            visible: Boolean(modelData.summary)
                            text: String(modelData.summary || "")
                            color: themeManager.colors.textSecondary
                            font.pixelSize: 12
                            wrapMode: Text.WordWrap
                            Layout.fillWidth: true
                        }
                        Label {
                            text: qsTr("召回依据：") + String(modelData.explanation || "")
                                + " · " + qsTr("历史正/负反馈：")
                                + Number(modelData.successes || 0) + "/" + Number(modelData.failures || 0)
                            color: themeManager.colors.muted
                            font.pixelSize: 11
                            wrapMode: Text.WordWrap
                            Layout.fillWidth: true
                        }
                    }
                }
            }

            Repeater {
                model: tab.showFiltered ? tab.filteredItems().slice(0, 25) : []
                delegate: Rectangle {
                    required property var modelData
                    Layout.fillWidth: true
                    implicitHeight: fRow.implicitHeight + 14
                    radius: 8
                    color: themeManager.colors.surface
                    border.color: themeManager.colors.borderSubtle
                    RowLayout {
                        id: fRow
                        anchors.fill: parent
                        anchors.margins: 7
                        spacing: 8
                        MipoBadge { text: qsTr("未选中/过滤"); tone: "warning"; compact: true }
                        Label {
                            text: String(modelData.title || modelData.memory_id || "") + " — " + String(modelData.reason || "")
                            color: themeManager.colors.muted
                            font.pixelSize: 11
                            elide: Text.ElideRight
                            Layout.fillWidth: true
                        }
                    }
                }
            }

            Label {
                visible: tab.recallHistory().length > 0
                text: qsTr("召回历史分析（最近 ") + tab.recallHistory().length + qsTr(" 次调用）")
                color: themeManager.colors.text
                font.pixelSize: 15
                font.bold: true
            }

            Repeater {
                model: tab.recallHistory().slice(0, 12)
                delegate: MipoCard {
                    required property var modelData
                    Layout.fillWidth: true
                    implicitHeight: hRow.implicitHeight + 18
                    radius: 10
                    RowLayout {
                        id: hRow
                        anchors.fill: parent
                        anchors.margins: 9
                        spacing: 8
                        MipoBadge {
                            text: String(modelData.provider_id || "basic")
                            tone: modelData.tier === "pro" ? "success" : "info"
                            compact: true
                        }
                        Label {
                            text: "\"" + String(modelData.query || "") + "\" · "
                                + qsTr("命中 ") + Number(modelData.result_count || 0)
                                + " · " + Number(modelData.total_tokens || 0) + " tok · "
                                + (Math.round(Number(modelData.latency_ms || 0) * 10) / 10) + " ms"
                            color: themeManager.colors.textSecondary
                            font.pixelSize: 12
                            elide: Text.ElideRight
                            Layout.fillWidth: true
                        }
                        Label {
                            text: page.formatTime(modelData.timestamp)
                            color: themeManager.colors.faint
                            font.pixelSize: 11
                        }
                    }
                }
            }
        }
    }
}
