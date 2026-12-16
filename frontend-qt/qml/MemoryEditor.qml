import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Effects
import "LocaleStrings.js" as Strings

Rectangle {
    id: editor

    property bool open: false
    property bool translationMode: false
    property string recordId: ""
    property int recordVersion: 0
    property var recordData: null
    property string errorText: ""
    property var duplicateCandidates: []
    property var catalog: localeManager.catalog

    signal saveRequested(var payload)
    signal closed()
    function tr(key, fallback) { return Strings.text(editor.catalog, key, fallback); }

    visible: open
    anchors.fill: parent
    z: 30
    color: themeManager.colors.overlay

    Shortcut {
        enabled: editor.open
        sequences: [StandardKey.Cancel]
        onActivated: editor.closeEditor()
    }

    function toList(value) {
        if (!value || typeof value !== "object" || typeof value.length !== "number") return [];
        var list = [];
        for (var i = 0; i < value.length; i++) list.push(value[i]);
        return list;
    }

    function splitCsv(text) {
        return String(text || "").split(",").map(function(v) { return v.trim(); }).filter(function(v) { return v.length > 0; });
    }

    function buildPayload(extra) {
        var existingAnchors = editor.recordData && editor.recordData.anchors ? editor.recordData.anchors : ({});
        var anchorsObj = {
            files: splitCsv(filesField.text),
            errors: toList(existingAnchors.errors),
            symbols: toList(existingAnchors.symbols),
            concepts: splitCsv(conceptsField.text)
        };
        var payload = {
            id: editor.recordId,
            base_version: editor.recordVersion,
            kind: kindField.currentText,
            project: projectField.text,
            title: titleField.text,
            summary: summaryField.text,
            body: bodyField.text,
            anchors: anchorsObj,
            confidence: confidenceField.currentText,
            importance: importanceField.value
        };
        if (extra) {
            for (var key in extra) payload[key] = extra[key];
        }
        return payload;
    }

    function loadValues() {
        var record = recordData;
        if (record) {
            kindField.currentIndex = Math.max(0, kindField.model.indexOf(record.kind || "fact"));
            projectField.text = record.project || "";
            titleField.text = record.title || "";
            summaryField.text = record.summary || "";
            bodyField.text = record.body || "";
            var anchors = record.anchors || ({});
            conceptsField.text = toList(anchors.concepts).join(", ");
            filesField.text = toList(anchors.files).join(", ");
            confidenceField.currentIndex = Math.max(0, confidenceField.model.indexOf(record.confidence || "medium"));
            importanceField.value = record.importance || 1;
        } else {
            kindField.currentIndex = 1;
            projectField.text = "";
            titleField.text = "";
            summaryField.text = "";
            bodyField.text = "";
            conceptsField.text = "";
            filesField.text = "";
            confidenceField.currentIndex = 1;
            importanceField.value = 1;
        }
    }

    function closeEditor() {
        open = false;
        closed();
    }

    onRecordDataChanged: loadValues()
    onOpenChanged: if (open) loadValues()

    MouseArea {
        anchors.fill: parent
        onClicked: {}
    }

    Rectangle {
        width: Math.min(740, parent.width - 48)
        height: Math.min(670, parent.height - 48)
        anchors.centerIn: parent
        radius: 18
        color: themeManager.colors.surfaceElevated
        border.color: themeManager.colors.borderStrong
        border.width: 1

        layer.enabled: true
        layer.effect: MultiEffect {
            shadowEnabled: true
            shadowColor: themeManager.colors.shadow
            shadowBlur: 0.65
            shadowVerticalOffset: 14
        }

        ColumnLayout {
            anchors.fill: parent
            anchors.margins: 24
            spacing: 12

            RowLayout {
                Layout.fillWidth: true
                spacing: 10
                Icon { name: "reader"; size: 20; color: themeManager.colors.accent }
                Label {
                    text: editor.translationMode ? editor.tr("translate.submitEnglish", "提交英文翻译") : (editor.recordId.length > 0 ? qsTr("编辑记忆") : qsTr("新建记忆"))
                    color: themeManager.colors.text
                    font.pixelSize: 20
                    font.bold: true
                    Layout.fillWidth: true
                }
                MipoButton { text: "×"; flat: true; implicitWidth: 32; implicitHeight: 32; leftPadding: 0; rightPadding: 0; onClicked: editor.closeEditor() }
            }

            Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.border }

            RowLayout {
                Layout.fillWidth: true
                spacing: 10
                MipoComboBox {
                    id: kindField
                    Layout.fillWidth: true
                    model: ["preference", "fact", "decision", "experience", "task", "case", "handoff"]
                    enabled: !editor.translationMode
                }
                MipoTextField { id: projectField; Layout.fillWidth: true; placeholderText: qsTr("项目标识（可选）") }
                MipoComboBox { id: confidenceField; Layout.preferredWidth: 120; model: ["low", "medium", "high"] }
                SpinBox {
                    id: importanceField
                    from: 0; to: 5; value: 1; editable: true
                    implicitHeight: 38
                    contentItem: TextInput {
                        text: importanceField.textFromValue(importanceField.value, importanceField.locale)
                        font.pixelSize: 13
                        color: themeManager.colors.text
                        horizontalAlignment: Qt.AlignHCenter
                        verticalAlignment: Qt.AlignVCenter
                        readOnly: !importanceField.editable
                        validator: importanceField.validator
                    }
                    background: Rectangle {
                        radius: 10
                        color: themeManager.colors.input
                        border.color: importanceField.activeFocus ? themeManager.colors.accent : themeManager.colors.border
                    }
                }
            }

            MipoTextField { id: titleField; Layout.fillWidth: true; placeholderText: qsTr("标题") }
            RowLayout {
                visible: !editor.translationMode
                Layout.fillWidth: true
                spacing: 10
                MipoTextField { id: conceptsField; Layout.fillWidth: true; placeholderText: qsTr("概念锚点（concepts，英文逗号分隔，可选）") }
                MipoTextField { id: filesField; Layout.fillWidth: true; placeholderText: qsTr("关联文件（files，英文逗号分隔，可选）") }
            }
            MipoTextArea {
                id: summaryField
                Layout.fillWidth: true
                Layout.preferredHeight: 74
                placeholderText: qsTr("摘要（可选）")
            }
            ScrollView {
                id: bodyScroll
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                MipoTextArea {
                    id: bodyField
                    width: bodyScroll.width
                    placeholderText: qsTr("正文（英文记忆协议要求内容使用英文）")
                }
            }

            Rectangle {
                visible: editor.toList(editor.duplicateCandidates).length > 0
                Layout.fillWidth: true
                implicitHeight: dupCol.implicitHeight + 20
                radius: 10
                color: themeManager.colors.warningSurface
                border.color: themeManager.colors.warningBorder
                ColumnLayout {
                    id: dupCol
                    anchors.fill: parent
                    anchors.margins: 10
                    spacing: 8
                    RowLayout {
                        Layout.fillWidth: true
                        Label {
                            text: qsTr("检测到高度相似的已有记忆，请选择处理方式：")
                            color: themeManager.colors.warning
                            font.pixelSize: 12
                            font.bold: true
                            Layout.fillWidth: true
                        }
                        MipoButton {
                            implicitHeight: 28
                            text: qsTr("仍作为新记忆保存")
                            onClicked: editor.saveRequested(editor.buildPayload({outcome: "NEW"}))
                        }
                    }
                    Repeater {
                        model: editor.toList(editor.duplicateCandidates).slice(0, 3)
                        delegate: RowLayout {
                            required property var modelData
                            Layout.fillWidth: true
                            spacing: 8
                            Label {
                                Layout.fillWidth: true
                                text: (modelData.title || modelData.id || qsTr("候选记录")) + (modelData.similarity !== undefined ? qsTr("（相似度 ") + Math.round(Number(modelData.similarity) * 100) + "%）" : "")
                                color: themeManager.colors.text
                                font.pixelSize: 12
                                elide: Text.ElideRight
                            }
                            MipoButton {
                                implicitHeight: 28
                                text: qsTr("强化已有")
                                onClicked: editor.saveRequested(editor.buildPayload({outcome: "REINFORCE", target: String(modelData.id || "")}))
                            }
                            MipoButton {
                                implicitHeight: 28
                                text: qsTr("更正替代")
                                onClicked: editor.saveRequested(editor.buildPayload({outcome: "CORRECT", target: String(modelData.id || "")}))
                            }
                        }
                    }
                }
            }

            Rectangle {
                visible: editor.errorText.length > 0
                Layout.fillWidth: true
                implicitHeight: memErrLabel.implicitHeight + 16
                radius: 10
                color: themeManager.colors.dangerSurface
                border.color: themeManager.colors.dangerBorder
                Label {
                    id: memErrLabel
                    anchors.fill: parent
                    anchors.margins: 8
                    text: editor.errorText
                    color: themeManager.colors.dangerText
                    font.pixelSize: 12
                    wrapMode: Text.WordWrap
                }
            }

            Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.border }

            RowLayout {
                Layout.fillWidth: true
                spacing: 10
                Label {
                    text: editor.translationMode ? qsTr("翻译提交后将自动恢复为 active 状态") : qsTr("保存会经过服务端去重与乐观锁版本校验")
                    color: themeManager.colors.muted
                    font.pixelSize: 12
                    Layout.fillWidth: true
                }
                MipoButton { text: qsTr("取消"); onClicked: editor.closeEditor() }
                MipoButton {
                    variant: "primary"
                    text: editor.translationMode ? qsTr("提交翻译") : qsTr("保存记忆")
                    enabled: titleField.text.length > 0 && bodyField.text.length > 0
                    onClicked: editor.saveRequested(editor.buildPayload(null))
                }
            }
        }
    }
}
