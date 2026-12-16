import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Effects

Dialog {
    id: dialog

    property var filesDraft: []
    property int selectedIndex: -1
    property bool loadingFile: false

    signal filesAccepted(var files)

    modal: true
    dim: true
    padding: 22
    width: 650
    height: 560
    anchors.centerIn: Overlay.overlay

    function begin(files) {
        var next = [];
        if (files && typeof files === "object" && typeof files.length === "number") {
            for (var i = 0; i < files.length; i++) {
                var file = files[i] || ({});
                next.push({path: file.path || "", content: file.content || ""});
            }
        }
        dialog.filesDraft = next;
        dialog.selectedIndex = -1;
        dialog.editCurrent(-1);
        dialog.open();
    }

    function editCurrent(index) {
        dialog.selectedIndex = index;
        dialog.loadingFile = true;
        if (index >= 0 && index < dialog.filesDraft.length) {
            pathField.text = dialog.filesDraft[index].path || "";
            contentField.text = dialog.filesDraft[index].content || "";
        } else {
            pathField.text = "";
            contentField.text = "";
        }
        dialog.loadingFile = false;
    }

    function updateCurrent() {
        if (dialog.loadingFile || dialog.selectedIndex < 0) return;
        var next = dialog.filesDraft.slice(0);
        var selected = Object.assign({}, next[dialog.selectedIndex]);
        selected.path = pathField.text;
        selected.content = contentField.text;
        next[dialog.selectedIndex] = selected;
        dialog.filesDraft = next;
    }

    function saveCurrent() {
        var path = pathField.text.trim();
        if (!path) return;
        if (dialog.selectedIndex < 0) {
            if (dialog.filesDraft.length >= 20) return;
            dialog.filesDraft = dialog.filesDraft.concat([{path: path, content: contentField.text}]);
            dialog.editCurrent(dialog.filesDraft.length - 1);
        } else {
            dialog.updateCurrent();
        }
    }

    function removeCurrent() {
        if (dialog.selectedIndex < 0) return;
        var next = dialog.filesDraft.slice(0);
        next.splice(dialog.selectedIndex, 1);
        dialog.filesDraft = next;
        dialog.editCurrent(-1);
    }

    onAccepted: dialog.filesAccepted(dialog.filesDraft)

    background: Rectangle {
        radius: 18
        color: themeManager.colors.surfaceElevated
        border.color: themeManager.colors.borderStrong
        border.width: 1
        layer.enabled: true
        layer.effect: MultiEffect {
            shadowEnabled: true
            shadowColor: themeManager.colors.shadow
            shadowBlur: 0.6
            shadowVerticalOffset: 12
        }
    }

    contentItem: ColumnLayout {
        spacing: 12

        RowLayout {
            Layout.fillWidth: true
            Label { text: qsTr("技能附属文件"); color: themeManager.colors.text; font.pixelSize: 18; font.bold: true; Layout.fillWidth: true }
            MipoBadge { text: dialog.filesDraft.length + " / 20"; tone: "info"; compact: true }
            MipoButton { text: qsTr("新增"); enabled: dialog.filesDraft.length < 20; onClicked: dialog.editCurrent(-1) }
            MipoButton { variant: "danger"; text: qsTr("移除"); enabled: dialog.selectedIndex >= 0; onClicked: dialog.removeCurrent() }
        }

        ListView {
            Layout.fillWidth: true
            Layout.preferredHeight: 108
            clip: true
            spacing: 4
            model: dialog.filesDraft
            delegate: MipoButton {
                width: ListView.view.width
                text: modelData.path || qsTr("未命名文件")
                highlighted: dialog.selectedIndex === index
                onClicked: dialog.editCurrent(index)
            }
        }

        MipoTextField {
            id: pathField
            Layout.fillWidth: true
            placeholderText: qsTr("相对路径，例如 references/guide.md")
            onTextEdited: dialog.updateCurrent()
        }
        MipoTextArea {
            id: contentField
            Layout.fillWidth: true
            Layout.fillHeight: true
            placeholderText: qsTr("文本文件内容（单个文件不超过 64 KB）")
            onTextChanged: dialog.updateCurrent()
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: 8
            Label {
                text: qsTr("本地安全引擎保存时会校验路径与文件大小")
                color: themeManager.colors.faint
                font.pixelSize: 12
                Layout.fillWidth: true
            }
            MipoButton { text: dialog.selectedIndex < 0 ? qsTr("添加到列表") : qsTr("更新文件"); enabled: pathField.text.trim().length > 0; onClicked: dialog.saveCurrent() }
            MipoButton { text: qsTr("取消"); onClicked: dialog.reject() }
            MipoButton {
                variant: "primary"
                text: qsTr("完成")
                onClicked: {
                    if (dialog.selectedIndex < 0 && pathField.text.trim().length > 0) dialog.saveCurrent();
                    dialog.accept();
                }
            }
        }
    }
}
