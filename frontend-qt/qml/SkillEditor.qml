import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Dialogs 6.8
import QtQuick.Layouts 6.8
import QtQuick.Effects

Rectangle {
    id: editor

    property bool open: false
    property var skill: null
    property string skillId: ""
    property var attachmentFiles: []
    property string errorText: ""
    property bool saveToLocalDir: false
    property string localTargetDir: ""

    signal saveRequested(var payload)
    signal closed()

    visible: open
    anchors.fill: parent
    z: 30
    color: themeManager.colors.overlay

    Shortcut {
        enabled: editor.open && !attachmentDialog.opened
        sequences: [StandardKey.Cancel]
        onActivated: editor.closeEditor()
    }

    function loadValues() {
        nameField.text = skill ? (skill.name || "") : "";
        descriptionField.text = skill ? (skill.description || "") : "";
        var triggersList = [];
        if (skill && skill.triggers && typeof skill.triggers === "object" && typeof skill.triggers.length === "number") {
            for (var i = 0; i < skill.triggers.length; i++) triggersList.push(String(skill.triggers[i]));
        } else if (skill && typeof skill.triggers === "string") {
            triggersList.push(skill.triggers);
        }
        triggersField.text = triggersList.join(", ");
        bodyField.text = skill ? (skill.body || "") : "";
        var filesList = [];
        if (skill && skill.files && typeof skill.files === "object" && typeof skill.files.length === "number") {
            for (var j = 0; j < skill.files.length; j++) filesList.push(skill.files[j]);
        }
        attachmentFiles = filesList;
        statusField.currentIndex = Math.max(0, statusField.model.indexOf(skill ? (skill.status || "candidate") : "candidate"));
        if (typeof appRegistry !== "undefined" && appRegistry && typeof appRegistry.skillsRootPath === "function") {
            localTargetDir = String(appRegistry.skillsRootPath() || "");
        }
        saveToLocalDir = false;
    }

    function closeEditor() {
        open = false;
        closed();
    }

    onSkillChanged: loadValues()
    onOpenChanged: if (open) loadValues()

    MouseArea {
        anchors.fill: parent
        onClicked: {}
    }

    Rectangle {
        width: Math.min(720, parent.width - 48)
        height: Math.min(640, parent.height - 48)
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
                Icon { name: "toolbox"; size: 20; color: themeManager.colors.accent }
                Label {
                    text: editor.skillId.length > 0 ? qsTr("编辑技能") : qsTr("新建技能")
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
                MipoTextField { id: nameField; Layout.fillWidth: true; placeholderText: qsTr("技能名称（lowercase-with-hyphens）") }
                MipoComboBox { id: statusField; Layout.preferredWidth: 150; model: ["candidate", "verified", "deprecated"] }
            }
            MipoTextField { id: descriptionField; Layout.fillWidth: true; placeholderText: qsTr("技能描述") }
            MipoTextField { id: triggersField; Layout.fillWidth: true; placeholderText: qsTr("触发条件，用英文逗号分隔") }

            RowLayout {
                Layout.fillWidth: true
                MipoBadge { text: qsTr("附属文件 ") + editor.attachmentFiles.length + " / 20"; tone: "info"; compact: true }
                Item { Layout.fillWidth: true }
                MipoButton { text: qsTr("管理附属文件"); onClicked: attachmentDialog.begin(editor.attachmentFiles) }
            }

            ScrollView {
                id: skillBodyScroll
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                MipoTextArea {
                    id: bodyField
                    width: skillBodyScroll.width
                    placeholderText: qsTr("技能正文（英文）")
                }
            }

            Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.border }

            Rectangle {
                visible: editor.errorText.length > 0
                Layout.fillWidth: true
                implicitHeight: skillErrLabel.implicitHeight + 16
                radius: 10
                color: themeManager.colors.dangerSurface
                border.color: themeManager.colors.dangerBorder
                Label {
                    id: skillErrLabel
                    anchors.fill: parent
                    anchors.margins: 8
                    text: editor.errorText
                    color: themeManager.colors.dangerText
                    font.pixelSize: 12
                    wrapMode: Text.WordWrap
                }
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                CheckBox {
                    checked: editor.saveToLocalDir
                    text: qsTr("同时保存到本地目录")
                    onToggled: editor.saveToLocalDir = checked
                }
                MipoTextField {
                    Layout.fillWidth: true
                    enabled: editor.saveToLocalDir
                    text: editor.localTargetDir
                    placeholderText: qsTr("选择本地技能保存目录")
                    onTextChanged: editor.localTargetDir = text
                }
                MipoButton {
                    enabled: editor.saveToLocalDir
                    implicitHeight: 32
                    iconName: "folder"
                    text: qsTr("选择目录")
                    onClicked: skillSaveDirDialog.open()
                }
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 10
                Label { text: qsTr("保存后由安全引擎验证技能状态与版本"); color: themeManager.colors.muted; font.pixelSize: 12; Layout.fillWidth: true }
                MipoButton { text: qsTr("取消"); onClicked: editor.closeEditor() }
                MipoButton {
                    variant: "primary"
                    text: qsTr("保存技能")
                    enabled: nameField.text.length > 0 && descriptionField.text.length > 0 && bodyField.text.length > 0
                    onClicked: {
                        var triggersArr = triggersField.text.split(",").map(function(value) { return value.trim(); }).filter(function(value) { return value.length > 0; });
                        if (editor.saveToLocalDir && typeof appRegistry !== "undefined" && appRegistry && typeof appRegistry.installLocalSkill === "function") {
                            appRegistry.installLocalSkill({
                                slug: nameField.text,
                                name: nameField.text,
                                description: descriptionField.text,
                                triggers: triggersArr,
                                body: bodyField.text,
                                status: statusField.currentText,
                                origin: editor.skill && editor.skill.origin ? editor.skill.origin : "agent",
                                source_agent: "mipo",
                                targetDir: editor.localTargetDir.trim()
                            });
                        }
                        editor.saveRequested({
                            id: editor.skillId,
                            name: nameField.text,
                            description: descriptionField.text,
                            triggers: triggersArr,
                            body: bodyField.text,
                            status: statusField.currentText,
                            origin: editor.skill && editor.skill.origin ? editor.skill.origin : "agent",
                            files: editor.attachmentFiles
                        });
                    }
                }
            }
        }
    }

    FolderDialog {
        id: skillSaveDirDialog
        title: qsTr("选择技能保存目录")
        onAccepted: {
            var p = selectedFolder.toString();
            editor.localTargetDir = (typeof appRegistry !== "undefined" && appRegistry && typeof appRegistry.urlToLocalPath === "function")
                ? String(appRegistry.urlToLocalPath(p) || p)
                : p;
        }
    }

    SkillAttachmentsDialog {
        id: attachmentDialog
        onFilesAccepted: function(files) { editor.attachmentFiles = files }
    }
}
