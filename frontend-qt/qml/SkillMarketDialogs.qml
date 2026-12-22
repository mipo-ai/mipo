import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Dialogs 6.8
import QtQuick.Layouts 6.8
import QtQuick.Effects

Item {
    id: root
    required property var page

    property var pendingInstallSkill: null
    property string pendingInstallDir: ""
    property bool saveInstallDirAsDefault: false

    function openPreview() { skillPreviewDialog.open(); }
    function openAssembledPreview() { assembledPreviewDialog.open(); }
    function openExportPicker() { exportSkillFolderPicker.open(); }
    function openDefaultSkillsDirPicker() { defaultSkillsRootPicker.open(); }
    function openInstallDirDialog(skillItem) {
        pendingInstallSkill = skillItem;
        pendingInstallDir = root.page.currentSkillsRoot || root.page.defaultSkillsRoot || "";
        saveInstallDirAsDefault = false;
        installDirConfirmDialog.open();
    }

    FolderDialog {
        id: exportSkillFolderPicker
        title: qsTr("选择保存组装 SKILL.md 的目标目录")
        onAccepted: {
            var dir = appRegistry.urlToLocalPath(selectedFolder.toString());
            if (dir) root.page.runAssemble("export", dir);
        }
    }

    FolderDialog {
        id: defaultSkillsRootPicker
        title: qsTr("选择技能默认保存目录")
        onAccepted: {
            var dir = appRegistry.urlToLocalPath(selectedFolder.toString());
            if (dir) root.page.changeDefaultSkillsRoot(dir);
        }
    }

    FolderDialog {
        id: singleSkillInstallPicker
        title: qsTr("选择此技能的保存目录")
        onAccepted: {
            var dir = appRegistry.urlToLocalPath(selectedFolder.toString());
            if (dir) root.pendingInstallDir = dir;
        }
    }

    Dialog {
        id: installDirConfirmDialog
        width: Math.min(540, (Overlay.overlay ? Overlay.overlay.width : 640) - 48)
        modal: true
        dim: true
        padding: 20
        anchors.centerIn: Overlay.overlay
        background: Rectangle {
            radius: 16
            color: themeManager.colors.surfaceElevated
            border.color: themeManager.colors.borderStrong
            border.width: 1
        }
        contentItem: ColumnLayout {
            spacing: 12
            Label {
                text: qsTr("选择技能保存目录")
                color: themeManager.colors.text
                font.pixelSize: 16
                font.bold: true
            }
            Label {
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                color: themeManager.colors.muted
                font.pixelSize: 12
                text: root.pendingInstallSkill
                    ? (qsTr("即将安装技能「") + String(root.pendingInstallSkill.name || root.pendingInstallSkill.slug || "") + qsTr("」，可选择本机任意目录（如项目目录或 Agent 技能目录）保存其 SKILL.md。"))
                    : qsTr("选择技能的本地保存目录。")
            }
            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                TextField {
                    id: skillTargetDirField
                    Layout.fillWidth: true
                    text: root.pendingInstallDir
                    placeholderText: qsTr("技能保存目录路径")
                    selectByMouse: true
                    color: themeManager.colors.text
                    font.pixelSize: 12
                    onTextChanged: root.pendingInstallDir = text
                    background: Rectangle {
                        radius: 8
                        color: themeManager.colors.input
                        border.color: skillTargetDirField.activeFocus ? themeManager.colors.accent : themeManager.colors.border
                        border.width: 1
                    }
                }
                MipoButton {
                    implicitHeight: 34
                    iconName: "folder"
                    text: qsTr("浏览…")
                    onClicked: singleSkillInstallPicker.open()
                }
            }
            CheckBox {
                checked: root.saveInstallDirAsDefault
                text: qsTr("将该目录设为以后安装技能的默认保存目录")
                onToggled: root.saveInstallDirAsDefault = checked
            }
            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                MipoButton {
                    visible: root.page.defaultSkillsRoot.length > 0 && root.pendingInstallDir !== root.page.defaultSkillsRoot
                    text: qsTr("使用默认目录")
                    onClicked: root.pendingInstallDir = root.page.defaultSkillsRoot
                }
                Item { Layout.fillWidth: true }
                MipoButton {
                    text: qsTr("取消")
                    onClicked: installDirConfirmDialog.close()
                }
                MipoButton {
                    variant: "primary"
                    text: qsTr("确认安装")
                    onClicked: {
                        var item = root.pendingInstallSkill;
                        var dir = root.pendingInstallDir.trim();
                        var setDef = root.saveInstallDirAsDefault;
                        installDirConfirmDialog.close();
                        if (item) root.page.confirmInstallSingleSkill(item, dir, setDef);
                    }
                }
            }
        }
    }

    Dialog {
        id: skillPreviewDialog
        width: Math.min(720, (Overlay.overlay ? Overlay.overlay.width : 820) - 48)
        height: Math.min(600, (Overlay.overlay ? Overlay.overlay.height : 700) - 64)
        modal: true
        dim: true
        padding: 20
        anchors.centerIn: Overlay.overlay
        background: Rectangle {
            radius: 16
            color: themeManager.colors.surfaceElevated
            border.color: themeManager.colors.borderStrong
            layer.enabled: true
            layer.effect: MultiEffect {
                shadowEnabled: true
                shadowColor: themeManager.colors.shadow
                shadowBlur: 0.55
                shadowVerticalOffset: 10
            }
        }
        contentItem: ColumnLayout {
            spacing: 12
            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                Label {
                    text: root.page.previewSkill ? (root.page.previewSkill.name + qsTr(" · SKILL.md 详情")) : qsTr("技能详情")
                    color: themeManager.colors.text
                    font.pixelSize: 17
                    font.bold: true
                    Layout.fillWidth: true
                }
                MipoBadge {
                    visible: root.page.previewSkill !== null
                    text: root.page.previewSkill
                        ? (root.page.previewSkill.isBuiltinApp === true
                            ? (qsTr("应用自带 · ") + String(root.page.previewSkill.appName || ""))
                            : ("★ " + String(root.page.previewSkill.starsFormatted || "")))
                        : ""
                    tone: root.page.previewSkill && root.page.previewSkill.isBuiltinApp === true ? "info" : "accent"
                }
                MipoButton { text: qsTr("关闭"); onClicked: skillPreviewDialog.close() }
            }
            Label {
                visible: root.page.previewSkill !== null
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                color: themeManager.colors.muted
                font.pixelSize: 12
                text: root.page.previewSkill ? (qsTr("技能来源：") + (root.page.previewSkill.isBuiltinApp === true ? root.page.previewSkill.repo : (root.page.previewSkill.author || "MIPO Official")) + qsTr("\n摘要：") + root.page.previewSkill.summary) : ""
            }
            ScrollView {
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                TextArea {
                    readOnly: true
                    selectByMouse: true
                    wrapMode: TextEdit.Wrap
                    font.family: "monospace"
                    font.pixelSize: 12
                    color: themeManager.colors.textSecondary
                    text: root.page.previewSkill ? String(root.page.previewSkill.skillMd || "") : ""
                    background: Rectangle {
                        radius: 10
                        color: themeManager.colors.surfaceRaised
                        border.color: themeManager.colors.border
                    }
                }
            }
            RowLayout {
                Layout.fillWidth: true
                Item { Layout.fillWidth: true }
                MipoButton {
                    visible: !(root.page.previewSkill && root.page.previewSkill.isBuiltinApp === true)
                    text: root.page.previewSkill && root.page.isSelected(root.page.previewSkill.id) ? qsTr("已加入组装台") : qsTr("加入组装台")
                    onClicked: if (root.page.previewSkill) root.page.toggleSelection(root.page.previewSkill.id)
                }
                MipoButton {
                    variant: "primary"
                    text: qsTr("安装到我的技能库")
                    onClicked: {
                        if (root.page.previewSkill) root.page.installSingleSkill(root.page.previewSkill);
                        skillPreviewDialog.close();
                    }
                }
            }
        }
    }

    Dialog {
        id: assembledPreviewDialog
        width: Math.min(720, (Overlay.overlay ? Overlay.overlay.width : 820) - 48)
        height: Math.min(600, (Overlay.overlay ? Overlay.overlay.height : 700) - 64)
        modal: true
        dim: true
        padding: 20
        anchors.centerIn: Overlay.overlay
        background: Rectangle {
            radius: 16
            color: themeManager.colors.surfaceElevated
            border.color: themeManager.colors.borderStrong
            layer.enabled: true
            layer.effect: MultiEffect {
                shadowEnabled: true
                shadowColor: themeManager.colors.shadow
                shadowBlur: 0.55
                shadowVerticalOffset: 10
            }
        }
        contentItem: ColumnLayout {
            spacing: 12
            RowLayout {
                Layout.fillWidth: true
                Label {
                    text: root.page.assembledResult ? (qsTr("复合技能预览 · ") + root.page.assembledResult.name) : qsTr("复合技能预览")
                    color: themeManager.colors.text
                    font.pixelSize: 17
                    font.bold: true
                    Layout.fillWidth: true
                }
                MipoBadge {
                    text: root.page.assembledResult ? (qsTr("已合并 ") + root.page.assembledResult.selectedCount + qsTr(" 项技能")) : ""
                    tone: "success"
                }
                MipoButton { text: qsTr("关闭"); onClicked: assembledPreviewDialog.close() }
            }
            ScrollView {
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                TextArea {
                    readOnly: true
                    selectByMouse: true
                    wrapMode: TextEdit.Wrap
                    font.family: "monospace"
                    font.pixelSize: 12
                    color: themeManager.colors.textSecondary
                    text: root.page.assembledResult ? String(root.page.assembledResult.skillMd || "") : ""
                    background: Rectangle {
                        radius: 10
                        color: themeManager.colors.surfaceRaised
                        border.color: themeManager.colors.border
                    }
                }
            }
            RowLayout {
                Layout.fillWidth: true
                Item { Layout.fillWidth: true }
                MipoButton {
                    text: qsTr("导出 SKILL.md")
                    onClicked: {
                        assembledPreviewDialog.close();
                        exportSkillFolderPicker.open();
                    }
                }
                MipoButton {
                    variant: "primary"
                    text: qsTr("保存到我的技能库")
                    onClicked: {
                        assembledPreviewDialog.close();
                        root.page.runAssemble("save");
                    }
                }
            }
        }
    }
}
