import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

MipoCard {
    id: panel

    property bool open: false
    property var initialFilters: ({})
    property var kindOptions: [qsTr("全部类型"), "preference", "fact", "decision", "experience", "task", "case", "handoff"]

    signal submitted(var filters)
    signal resetRequested()
    signal closeRequested()

    visible: open
    elevated: true
    accentBordered: true
    radius: 14
    implicitHeight: 356

    function submit() {
        submitted({
            exactId: exactIdField.text.trim(),
            anchor: anchorField.text.trim(),
            taskId: taskIdField.text.trim(),
            kind: kindBox.currentText === qsTr("全部类型") ? "" : kindBox.currentText,
            verification: verificationBox.currentText === qsTr("全部状态") ? "" : verificationBox.currentText,
            createdAfter: createdAfterField.text.trim(),
            updatedBefore: updatedBeforeField.text.trim(),
            hasEvidence: evidenceBox.checked,
            hasRelations: relationBox.checked
        });
    }

    function loadValues() {
        var filters = panel.initialFilters || ({});
        exactIdField.text = filters.exactId || "";
        taskIdField.text = filters.taskId || "";
        anchorField.text = filters.anchor || "";
        kindBox.currentIndex = filters.kind ? Math.max(0, kindBox.model.indexOf(filters.kind)) : 0;
        verificationBox.currentIndex = filters.verification ? Math.max(0, verificationBox.model.indexOf(filters.verification)) : 0;
        createdAfterField.text = filters.createdAfter || "";
        updatedBeforeField.text = filters.updatedBefore || "";
        evidenceBox.checked = filters.hasEvidence === true;
        relationBox.checked = filters.hasRelations === true;
    }

    function reset() {
        exactIdField.text = "";
        anchorField.text = "";
        taskIdField.text = "";
        kindBox.currentIndex = 0;
        verificationBox.currentIndex = 0;
        createdAfterField.text = "";
        updatedBeforeField.text = "";
        evidenceBox.checked = false;
        relationBox.checked = false;
        resetRequested();
    }

    onOpenChanged: if (open) loadValues()

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 18
        spacing: 10

        RowLayout {
            Layout.fillWidth: true
            Icon { name: "search"; size: 17; color: themeManager.colors.accent }
            Label { text: qsTr("高级组合筛选"); color: themeManager.colors.accentText; font.pixelSize: 16; font.bold: true; Layout.fillWidth: true }
            MipoButton { text: "×"; flat: true; implicitWidth: 30; implicitHeight: 30; leftPadding: 0; rightPadding: 0; onClicked: panel.closeRequested() }
        }
        RowLayout {
            Layout.fillWidth: true
            spacing: 10
            MipoTextField { id: exactIdField; Layout.fillWidth: true; placeholderText: qsTr("精确记忆 ID") }
            MipoTextField { id: taskIdField; Layout.fillWidth: true; placeholderText: qsTr("来源任务 ID") }
        }
        RowLayout {
            Layout.fillWidth: true
            spacing: 10
            MipoTextField { id: anchorField; Layout.fillWidth: true; placeholderText: qsTr("标签 / 锚点") }
            MipoComboBox { id: kindBox; Layout.preferredWidth: 164; model: panel.kindOptions }
        }
        RowLayout {
            Layout.fillWidth: true
            spacing: 10
            MipoComboBox { id: verificationBox; Layout.preferredWidth: 164; model: [qsTr("全部状态"), "verified", "candidate", "superseded", "invalid", "active", "needs_english"] }
            MipoTextField { id: createdAfterField; Layout.fillWidth: true; placeholderText: qsTr("创建时间 ≥ YYYY-MM-DD") }
            MipoTextField { id: updatedBeforeField; Layout.fillWidth: true; placeholderText: qsTr("更新时间 ≤ YYYY-MM-DD") }
        }
        RowLayout {
            Layout.fillWidth: true
            spacing: 16
            MipoCheckBox { id: evidenceBox; text: qsTr("存在证据 / anchors") }
            MipoCheckBox { id: relationBox; text: qsTr("存在关联字段") }
            Item { Layout.fillWidth: true }
        }
        Label {
            Layout.fillWidth: true
            text: qsTr("所有已授权 AI Agent 共享同一套全局记忆库；全部组合条件（含来源 Agent、证据/锚点、关联与时间范围）均已下推服务端 SQL 索引实时查询。")
            color: themeManager.colors.faint
            font.pixelSize: 12
            wrapMode: Text.WordWrap
        }
        RowLayout {
            Layout.fillWidth: true
            spacing: 8
            Item { Layout.fillWidth: true }
            MipoButton { text: qsTr("清空条件"); onClicked: panel.reset() }
            MipoButton { variant: "primary"; text: qsTr("应用筛选"); onClicked: panel.submit() }
        }
    }
}
