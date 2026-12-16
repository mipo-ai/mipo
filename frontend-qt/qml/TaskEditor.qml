import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Effects

Rectangle {
    id: editor

    property bool open: false
    property string mode: "begin"
    property var task: null
    property string errorText: ""
    readonly property string projectDraft: projectField.text
    readonly property string titleDraft: goalField.text
    readonly property string goalDraft: goalField.text
    readonly property string detailsDraft: detailsField.text
    readonly property string kindDraft: kindField.text

    signal beginRequested(var payload)
    signal recordRequested(var payload)
    signal finishRequested(var payload)
    signal closed()

    visible: open
    anchors.fill: parent
    z: 30
    color: themeManager.colors.overlay

    Shortcut {
        enabled: editor.open
        sequences: [StandardKey.Cancel]
        onActivated: editor.closeEditor()
    }

    function anchorsToString(value) {
        if (!value || typeof value !== "object" || typeof value.length !== "number") return "";
        var items = [];
        for (var i = 0; i < value.length; i++) items.push(String(value[i]));
        return items.join(", ");
    }

    function loadValues() {
        if (!task) {
            projectField.text = "";
            goalField.text = "";
            detailsField.text = "";
            stepsField.text = "";
            kindField.text = "";
            anchorsField.text = "";
            currentStepField.text = "";
            completedStepsField.text = "";
            noteField.text = "";
            validationField.text = "";
            changedField.text = "";
            blockedField.text = "";
            stageField.currentIndex = 0;
            classField.currentIndex = 0;
            resultField.currentIndex = 0;
            finishResultField.currentIndex = 0;
            return;
        }
        projectField.text = task.project || "";
        goalField.text = task.title || task.goal || "";
        detailsField.text = task.details || (task.detail && task.detail.details) || "";
        stepsField.text = "";
        kindField.text = task.task_kind || "";
        anchorsField.text = anchorsToString(task.anchors);
        currentStepField.text = task.current_step || (task.detail && task.detail.current_step) || "";
        completedStepsField.text = "";
        stageField.currentIndex = Math.max(0, stageField.model.indexOf(task.stage || "implementation"));
        classField.currentIndex = Math.max(0, classField.model.indexOf(task.task_class || "normal"));
        resultField.currentIndex = task.state === "blocked" ? 1 : 0;
        finishResultField.currentIndex = ["blocked", "handoff"].indexOf(task.state) >= 0 ? finishResultField.model.indexOf(task.state) : 0;
        noteField.text = "";
        validationField.text = "";
        changedField.text = "";
        blockedField.text = task.blocked_reason || "";
    }

    function closeEditor() {
        open = false;
        closed();
    }

    onTaskChanged: loadValues()
    onOpenChanged: if (open) loadValues()

    MouseArea {
        anchors.fill: parent
        onClicked: {}
    }

    Rectangle {
        width: Math.min(720, parent.width - 48)
        height: Math.min(720, parent.height - 40)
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
            spacing: 11

            RowLayout {
                Layout.fillWidth: true
                spacing: 10
                Icon { name: "bolt"; size: 20; color: themeManager.colors.accent }
                Label {
                    text: editor.mode === "begin" ? qsTr("开始正式任务") : (editor.mode === "finish" ? qsTr("完成并生成回执") : qsTr("推进任务进度"))
                    color: themeManager.colors.text
                    font.pixelSize: 20
                    font.bold: true
                    Layout.fillWidth: true
                }
                MipoButton { text: "×"; flat: true; implicitWidth: 32; implicitHeight: 32; leftPadding: 0; rightPadding: 0; onClicked: editor.closeEditor() }
            }

            MipoBadge {
                visible: editor.task !== null
                text: editor.task ? (qsTr("任务 ID：") + editor.task.task_id + " · " + (editor.task.state || "")) : ""
                tone: "accent"
                compact: true
            }

            Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.border }

            RowLayout {
                visible: editor.mode === "begin"
                Layout.fillWidth: true
                spacing: 10
                MipoTextField { id: projectField; Layout.fillWidth: true; placeholderText: qsTr("项目（可选）") }
                MipoTextField { id: kindField; Layout.fillWidth: true; placeholderText: qsTr("任务类型") }
            }
            MipoTextField { visible: editor.mode === "begin"; id: goalField; Layout.fillWidth: true; placeholderText: qsTr("任务标题（简明单行，必填）") }
            MipoTextArea { visible: editor.mode === "begin"; id: detailsField; Layout.fillWidth: true; Layout.preferredHeight: 112; placeholderText: qsTr("任务详情与具体改动内容（必填）") }
            MipoTextArea { visible: editor.mode === "begin"; id: stepsField; Layout.fillWidth: true; Layout.preferredHeight: 96; placeholderText: qsTr("执行步骤清单（每行一步，选填）") }
            MipoTextField { visible: editor.mode === "begin"; id: anchorsField; Layout.fillWidth: true; placeholderText: qsTr("关联锚点，用英文逗号分隔") }
            RowLayout {
                visible: editor.mode === "begin" || editor.mode === "record"
                Layout.fillWidth: true
                spacing: 10
                MipoComboBox { visible: editor.mode === "begin"; id: classField; Layout.fillWidth: true; model: ["normal", "complex", "debugging"] }
                MipoComboBox {
                    visible: editor.mode === "record"
                    id: stageField
                    Layout.fillWidth: true
                    model: ["implementation", "terminal_feedback_recorded", "reflection_completed", "experience_extracted", "update_routed"]
                }
                MipoComboBox { visible: editor.mode === "record"; id: resultField; Layout.fillWidth: true; model: ["passed", "blocked"] }
            }
            RowLayout {
                visible: editor.mode === "record"
                Layout.fillWidth: true
                spacing: 10
                MipoTextField { id: currentStepField; Layout.fillWidth: true; placeholderText: qsTr("当前推进到哪一步") }
                MipoTextField { id: completedStepsField; Layout.preferredWidth: 190; placeholderText: qsTr("已完成步骤序号（如 1,2）") }
            }
            MipoTextArea { visible: editor.mode !== "begin"; id: noteField; Layout.fillWidth: true; Layout.fillHeight: editor.mode !== "begin"; Layout.minimumHeight: 84; placeholderText: editor.mode === "finish" ? qsTr("完成正文 / 总结说明") : qsTr("进度记录 / 结果说明") }
            MipoTextArea { visible: editor.mode !== "begin"; id: validationField; Layout.fillWidth: true; Layout.preferredHeight: 68; placeholderText: qsTr("验证摘要") }
            MipoTextField { visible: editor.mode !== "begin"; id: changedField; Layout.fillWidth: true; placeholderText: qsTr("变更范围") }
            MipoTextField {
                visible: (editor.mode === "record" && resultField.currentText === "blocked") || (editor.mode === "finish" && finishResultField.currentText !== "passed")
                id: blockedField
                Layout.fillWidth: true
                placeholderText: qsTr("阻塞原因（blocked / handoff 时必填）")
            }
            Item { visible: editor.mode === "begin"; Layout.fillHeight: true }

            Rectangle {
                visible: editor.errorText.length > 0
                Layout.fillWidth: true
                implicitHeight: taskErrLabel.implicitHeight + 16
                radius: 10
                color: themeManager.colors.dangerSurface
                border.color: themeManager.colors.dangerBorder
                Label {
                    id: taskErrLabel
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
                Label { visible: editor.mode === "finish"; text: qsTr("完成结果"); color: themeManager.colors.muted; font.pixelSize: 12 }
                MipoComboBox { visible: editor.mode === "finish"; id: finishResultField; Layout.preferredWidth: 146; model: ["passed", "blocked", "handoff"] }
                Item { Layout.fillWidth: true }
                MipoButton { text: qsTr("取消"); onClicked: editor.closeEditor() }
                MipoButton {
                    visible: editor.mode === "begin"
                    variant: "primary"
                    text: qsTr("开始任务")
                    enabled: goalField.text.trim().length > 0 && detailsField.text.trim().length > 0
                    onClicked: editor.beginRequested({
                        project: projectField.text.trim(),
                        title: goalField.text.trim(),
                        goal: goalField.text.trim(),
                        details: detailsField.text.trim(),
                        steps: (function() {
                            var lines = stepsField.text.split(/\r?\n/).map(function(s) { return s.trim(); }).filter(function(s) { return s.length > 0; });
                            return lines.length > 0 ? lines : [goalField.text.trim()];
                        })(),
                        task_kind: kindField.text.trim(),
                        task_class: classField.currentText,
                        anchors: anchorsField.text.split(",").map(function(value) { return value.trim(); }).filter(function(value) { return value.length > 0; })
                    })
                }
                MipoButton {
                    visible: editor.mode === "record"
                    variant: "primary"
                    text: qsTr("记录进度")
                    enabled: editor.task !== null && (resultField.currentText !== "blocked" || blockedField.text.trim().length > 0)
                    onClicked: editor.recordRequested({
                        task_id: editor.task ? editor.task.task_id : "",
                        stage: stageField.currentText,
                        result: resultField.currentText,
                        blocked_reason: blockedField.text,
                        current_step: currentStepField.text.trim(),
                        completed_steps: completedStepsField.text.split(/[,，\s]+/).map(function(s) { return Number(s); }).filter(function(n) { return isFinite(n) && n > 0; }),
                        summary: noteField.text,
                        note: noteField.text,
                        validation_summary: validationField.text,
                        changed_area: changedField.text
                    })
                }
                MipoButton {
                    visible: editor.mode === "finish"
                    variant: "primary"
                    text: qsTr("完成并生成回执")
                    enabled: editor.task !== null && (finishResultField.currentText === "passed" || blockedField.text.trim().length > 0)
                    onClicked: editor.finishRequested({
                        task_id: editor.task ? editor.task.task_id : "",
                        result: finishResultField.currentText,
                        blocked_reason: blockedField.text,
                        primary: {
                            kind: finishResultField.currentText === "passed" ? "task" : "handoff",
                            project: editor.task ? editor.task.project : projectField.text,
                            title: editor.task ? editor.task.goal : goalField.text,
                            summary: validationField.text,
                            body: noteField.text || validationField.text,
                            task_kind: editor.task ? editor.task.task_kind : kindField.text,
                            confidence: "high",
                            importance: 3
                        },
                        experiences: [],
                        skills: [],
                        validation_summary: validationField.text,
                        changed_area: changedField.text
                    })
                }
            }
        }
    }
}
