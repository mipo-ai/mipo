import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Dialogs
import "GComputeHelpers.js" as Helpers

SplitView {
    id: consolePane
    required property var ctx
    required property var colabTab

    Layout.fillWidth: true
    Layout.fillHeight: true
    orientation: Qt.Horizontal
    handle: Rectangle {
        implicitWidth: 4
        color: SplitHandle.hovered || SplitHandle.pressed ? consolePane.ctx.cAccent : consolePane.ctx.cBorder
    }

    property string scriptText: Helpers.COLAB_SCRIPT_PRESETS[0].code
    property string packagesText: "diffusers transformers accelerate bitsandbytes imageio[ffmpeg]"
    property bool upgradePackages: true
    property bool autoRestartKernel: true
    property string remoteDirPath: "/content"
    property string pendingDownloadRemote: ""
    property string lastExecutedCode: ""

    function runCodeAction(codeStr, isAutoRetry) {
        if (!ctx.colab || colabTab.isBusy) return;
        var code = String(codeStr || "");
        if (code.trim().length === 0) return;
        if (!isAutoRetry) {
            colabTab.beginUserAction();
        }
        lastExecutedCode = code;
        if (colabTab.activeSessionName.length === 0) {
            if (!isAutoRetry && colabTab.canAutoReprovision()) {
                colabTab.triggerAutoReprovision("python_code", code, qsTr("当前无活跃会话"), false);
                return;
            }
            ctx.showToast(qsTr("请先点击顶部「⚡ 启动 GPU」创建或选择一个云端 GPU 会话"), true);
            return;
        }
        var res = ctx.colab.runPythonCode(colabTab.activeSessionName, code, ctx.hfToken);
        if (!res || !res.ok) ctx.showToast((res && res.error) ? res.error : qsTr("执行失败"), true);
        else colabTab.consoleExpanded = true;
    }

    FileDialog {
        id: runLocalScriptDialog
        title: qsTr("选择本地 Python 脚本或 Jupyter Notebook 在云端 GPU 运行")
        nameFilters: ["Python / Notebook (*.py *.ipynb)", qsTr("所有文件 (*)")]
        onAccepted: {
            if (!consolePane.ctx.colab) return;
            var res = consolePane.ctx.colab.runLocalScriptFile(
                consolePane.colabTab.activeSessionName,
                selectedFile.toString(),
                consolePane.ctx.hfToken
            );
            if (!res || !res.ok) consolePane.ctx.showToast((res && res.error) ? res.error : qsTr("运行失败"), true);
            else consolePane.colabTab.consoleExpanded = true;
        }
    }

    FileDialog {
        id: uploadLocalFileDialog
        title: qsTr("上传本地文件到云端目录")
        onAccepted: {
            if (!consolePane.ctx.colab) return;
            var local = (typeof appRegistry !== "undefined" && appRegistry.urlToLocalPath)
                ? appRegistry.urlToLocalPath(selectedFile.toString())
                : selectedFile.toString().replace(/^file:\/\//, "");
            var baseName = local.split("/").pop();
            var dirClean = consolePane.remoteDirPath.replace(/\/+$/, "");
            var target = (dirClean.length > 0 ? dirClean : "/content") + "/" + baseName;
            var res = consolePane.ctx.colab.uploadLocalFile(consolePane.colabTab.activeSessionName, local, target);
            if (!res || !res.ok) consolePane.ctx.showToast((res && res.error) ? res.error : qsTr("上传失败"), true);
            else consolePane.colabTab.consoleExpanded = true;
        }
    }

    FileDialog {
        id: downloadSaveDialog
        fileMode: FileDialog.SaveFile
        title: qsTr("保存云端文件到本地")
        onAccepted: {
            if (!consolePane.ctx.colab || !consolePane.pendingDownloadRemote) return;
            var res = consolePane.ctx.colab.downloadRemoteFile(
                consolePane.colabTab.activeSessionName,
                consolePane.pendingDownloadRemote,
                selectedFile.toString()
            );
            consolePane.pendingDownloadRemote = "";
            if (!res || !res.ok) consolePane.ctx.showToast((res && res.error) ? res.error : qsTr("下载失败"), true);
            else consolePane.colabTab.consoleExpanded = true;
        }
    }

    // Left: Custom Python / Notebook Runner + Package Installer
    Rectangle {
        SplitView.fillWidth: true; SplitView.minimumWidth: 400
        color: consolePane.ctx.cBg

        ColumnLayout {
            anchors.fill: parent; anchors.margins: 12; spacing: 10

            // Script runner card
            Rectangle {
                Layout.fillWidth: true; Layout.fillHeight: true; radius: 12
                color: consolePane.ctx.cCard; border.color: consolePane.ctx.cBorder

                ColumnLayout {
                    anchors.fill: parent; anchors.margins: 12; spacing: 8

                    RowLayout {
                        Layout.fillWidth: true; spacing: 6
                        Label { text: qsTr("云端 Python / Notebook 执行器"); color: consolePane.ctx.cText; font.pixelSize: 14; font.bold: true; Layout.fillWidth: true }
                        GComputeButton {
                            id: templateMenuBtn
                            ctx: consolePane.ctx; compact: true
                            text: qsTr("📄 插入模板 ▾")
                            onClicked: templatePopup.open()
                        }
                        GComputeButton {
                            ctx: consolePane.ctx; compact: true
                            enabled: consolePane.scriptText.trim().length > 0
                            text: qsTr("⚡ 设为初始化脚本")
                            onClicked: {
                                consolePane.ctx.bootstrapScript = consolePane.scriptText;
                                consolePane.ctx.bootstrapEnabled = true;
                                consolePane.ctx.saveConfig();
                                consolePane.ctx.showToast(qsTr("已设为新会话初始化脚本（新建或重建 GPU 会话后将自动执行）"), false);
                            }
                        }
                        GComputeButton {
                            ctx: consolePane.ctx; compact: true; text: qsTr("📂 本地脚本")
                            enabled: !consolePane.colabTab.isBusy && consolePane.colabTab.activeSessionName.length > 0
                            onClicked: runLocalScriptDialog.open()
                        }
                        GComputeButton {
                            ctx: consolePane.ctx; compact: true; variant: "primary"; text: qsTr("▶ 执行")
                            enabled: !consolePane.colabTab.isBusy && consolePane.scriptText.trim().length > 0 && (consolePane.colabTab.activeSessionName.length > 0 || consolePane.colabTab.canAutoReprovision())
                            onClicked: consolePane.runCodeAction(consolePane.scriptText, false)
                        }
                    }

                    ScrollView {
                        Layout.fillWidth: true; Layout.fillHeight: true
                        TextArea {
                            text: consolePane.scriptText
                            wrapMode: TextEdit.NoWrap; selectByMouse: true
                            font.family: "Menlo, Consolas, monospace"; font.pixelSize: 12
                            color: consolePane.ctx.cText; padding: 10
                            background: Rectangle { radius: 8; color: consolePane.ctx.cPanelAlt; border.color: activeFocus ? consolePane.ctx.cAccent : consolePane.ctx.cBorder }
                            onTextChanged: consolePane.scriptText = text
                        }
                    }
                }

                Popup {
                    id: templatePopup
                    parent: templateMenuBtn
                    y: templateMenuBtn.height + 4
                    x: Math.min(0, templateMenuBtn.width - width)
                    width: 296
                    padding: 6
                    closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutsideParent
                    background: Rectangle {
                        radius: 9
                        color: consolePane.ctx.cCard
                        border.width: 1
                        border.color: consolePane.ctx.cBorderStrong
                    }
                    contentItem: ColumnLayout {
                        spacing: 4
                        Repeater {
                            model: Helpers.colabScriptPresets(typeof localeManager !== "undefined" ? localeManager.language : "")
                            delegate: GComputeButton {
                                required property var modelData
                                ctx: consolePane.ctx; compact: true; variant: "ghost"
                                Layout.fillWidth: true
                                text: modelData.label
                                onClicked: {
                                    consolePane.scriptText = modelData.code;
                                    templatePopup.close();
                                }
                            }
                        }
                    }
                }
            }

            // Package Installer & Kernel Maintenance Card
            Rectangle {
                Layout.fillWidth: true; Layout.preferredHeight: pkgCol.implicitHeight + 20; radius: 12
                color: consolePane.ctx.cCard; border.color: consolePane.ctx.cBorder
                ColumnLayout {
                    id: pkgCol
                    anchors.fill: parent; anchors.margins: 10; spacing: 8
                    RowLayout {
                        Layout.fillWidth: true; spacing: 8
                        Label { text: qsTr("云端依赖管理"); color: consolePane.ctx.cTextSec; font.pixelSize: 12; font.bold: true }
                        TextField {
                            Layout.fillWidth: true; implicitHeight: 30; leftPadding: 8; rightPadding: 8
                            color: consolePane.ctx.cText; font.pixelSize: 11; selectByMouse: true
                            text: consolePane.packagesText
                            onTextChanged: consolePane.packagesText = text
                            placeholderText: qsTr("空格分隔包名或 git+https://...（支持强制升级与装完自动重启内核）")
                            placeholderTextColor: consolePane.ctx.cMuted
                            background: Rectangle { radius: 7; color: consolePane.ctx.cPanelAlt; border.color: activeFocus ? consolePane.ctx.cAccent : consolePane.ctx.cBorder }
                        }
                        GComputeButton {
                            ctx: consolePane.ctx; compact: true; variant: "primary"
                            text: consolePane.upgradePackages ? qsTr("⬆ 安装 / 升级") : qsTr("📦 安装")
                            enabled: !consolePane.colabTab.isBusy && consolePane.colabTab.activeSessionName.length > 0 && consolePane.packagesText.trim().length > 0
                            onClicked: {
                                var list = consolePane.packagesText.trim().split(/\s+/);
                                consolePane.colabTab.installPackagesAndRestart(
                                    list,
                                    consolePane.upgradePackages,
                                    consolePane.autoRestartKernel,
                                    false
                                );
                            }
                        }
                    }

                    Flow {
                        Layout.fillWidth: true
                        spacing: 6
                        GComputeButton {
                            ctx: consolePane.ctx; compact: true
                            activeState: consolePane.upgradePackages
                            text: consolePane.upgradePackages ? qsTr("✓ 强制升级 (-U)") : qsTr("强制升级 (-U)")
                            onClicked: consolePane.upgradePackages = !consolePane.upgradePackages
                        }
                        GComputeButton {
                            ctx: consolePane.ctx; compact: true
                            activeState: consolePane.autoRestartKernel
                            text: consolePane.autoRestartKernel ? qsTr("✓ 装完自动重启内核") : qsTr("装完自动重启内核")
                            onClicked: consolePane.autoRestartKernel = !consolePane.autoRestartKernel
                        }
                        GComputeButton {
                            ctx: consolePane.ctx; compact: true
                            enabled: !consolePane.colabTab.isBusy && consolePane.colabTab.activeSessionName.length > 0
                            text: qsTr("🚀 源码升级最新 Transformers + 重启")
                            onClicked: consolePane.colabTab.upgradeTransformersAndRestart(true, false)
                        }
                        GComputeButton {
                            ctx: consolePane.ctx; compact: true
                            enabled: !consolePane.colabTab.isBusy && consolePane.colabTab.activeSessionName.length > 0
                            text: qsTr("↻ 重启内核")
                            onClicked: consolePane.colabTab.restartKernelAction(false)
                        }
                    }

                    Label {
                        Layout.fillWidth: true; wrapMode: Text.WordWrap; font.pixelSize: 10; color: consolePane.ctx.cMuted
                        text: qsTr("提示：升级 transformers / diffusers 等已加载库后，必须重启内核才会释放内存中缓存的旧版本。")
                    }
                }
            }
        }
    }

    // Right: Remote VM File Browser (/content)
    Rectangle {
        SplitView.preferredWidth: 360; SplitView.minimumWidth: 300
        color: consolePane.ctx.cBg

        Rectangle {
            anchors.fill: parent; anchors.margins: 12; radius: 12
            color: consolePane.ctx.cCard; border.color: consolePane.ctx.cBorder

            ColumnLayout {
                anchors.fill: parent; anchors.margins: 12; spacing: 8

                RowLayout {
                    Layout.fillWidth: true; spacing: 6
                    Label { text: qsTr("云端文件浏览器"); color: consolePane.ctx.cText; font.pixelSize: 14; font.bold: true; Layout.fillWidth: true }
                    GComputeButton {
                        ctx: consolePane.ctx; compact: true; text: qsTr("⬆ 上传")
                        enabled: !consolePane.colabTab.isBusy && consolePane.colabTab.activeSessionName.length > 0
                        onClicked: uploadLocalFileDialog.open()
                    }
                    GComputeButton {
                        ctx: consolePane.ctx; compact: true; text: qsTr("↻ 刷新")
                        enabled: !consolePane.colabTab.isBusy && consolePane.colabTab.activeSessionName.length > 0
                        onClicked: consolePane.colabTab.listRemoteDir(consolePane.remoteDirPath)
                    }
                }

                RowLayout {
                    Layout.fillWidth: true; spacing: 6
                    GComputeButton {
                        ctx: consolePane.ctx; compact: true; text: qsTr("↑ 上级")
                        enabled: consolePane.remoteDirPath !== "/content" && consolePane.remoteDirPath !== "/"
                        onClicked: {
                            var parts = consolePane.remoteDirPath.replace(/\/+$/, "").split("/");
                            parts.pop();
                            consolePane.remoteDirPath = parts.length > 1 ? parts.join("/") : "/content";
                            consolePane.colabTab.listRemoteDir(consolePane.remoteDirPath);
                        }
                    }
                    TextField {
                        Layout.fillWidth: true; implicitHeight: 28; leftPadding: 8; rightPadding: 8
                        color: consolePane.ctx.cText; font.pixelSize: 11; selectByMouse: true
                        text: consolePane.remoteDirPath
                        onTextChanged: consolePane.remoteDirPath = text
                        onAccepted: consolePane.colabTab.listRemoteDir(consolePane.remoteDirPath)
                        background: Rectangle { radius: 7; color: consolePane.ctx.cPanelAlt; border.color: activeFocus ? consolePane.ctx.cAccent : consolePane.ctx.cBorder }
                    }
                }

                ListView {
                    Layout.fillWidth: true; Layout.fillHeight: true; clip: true; spacing: 5
                    model: consolePane.colabTab.remoteFiles
                    delegate: Rectangle {
                        required property var modelData
                        width: ListView.view.width; height: 34; radius: 8
                        color: consolePane.ctx.cPanelAlt; border.color: consolePane.ctx.cBorder

                        RowLayout {
                            anchors.fill: parent; anchors.leftMargin: 8; anchors.rightMargin: 8; spacing: 6
                            Label {
                                text: (modelData.isDir ? "📁 " : "📄 ") + String(modelData.name || "")
                                color: modelData.isDir ? consolePane.ctx.cAccent : consolePane.ctx.cText
                                font.pixelSize: 11; font.bold: Boolean(modelData.isDir)
                                elide: Text.ElideRight; Layout.fillWidth: true
                                MouseArea {
                                    anchors.fill: parent; cursorShape: modelData.isDir ? Qt.PointingHandCursor : Qt.ArrowCursor
                                    onClicked: {
                                        if (modelData.isDir) {
                                            consolePane.remoteDirPath = String(modelData.fullPath || "/content");
                                            consolePane.colabTab.listRemoteDir(consolePane.remoteDirPath);
                                        }
                                    }
                                }
                            }
                            GComputeButton {
                                visible: !modelData.isDir
                                ctx: consolePane.ctx; compact: true; text: "⬇"
                                enabled: !consolePane.colabTab.isBusy
                                onClicked: {
                                    consolePane.pendingDownloadRemote = String(modelData.fullPath || "");
                                    downloadSaveDialog.open();
                                }
                            }
                            GComputeButton {
                                visible: !modelData.isDir
                                ctx: consolePane.ctx; compact: true; variant: "ghost"; text: "🗑"
                                enabled: !consolePane.colabTab.isBusy
                                onClicked: {
                                    if (!consolePane.ctx.colab) return;
                                    var res = consolePane.ctx.colab.deleteRemoteFile(consolePane.colabTab.activeSessionName, String(modelData.fullPath || ""));
                                    if (!res || !res.ok) consolePane.ctx.showToast((res && res.error) ? res.error : qsTr("删除失败"), true);
                                }
                            }
                        }
                    }

                    Label {
                        visible: parent.count === 0
                        anchors.centerIn: parent; width: parent.width - 24
                        horizontalAlignment: Text.AlignHCenter; wrapMode: Text.WordWrap
                        text: qsTr("点击右上角「↻ 刷新」查看云端 /content 文件（生成的视频保存在 /content/mipo_outputs）")
                        color: consolePane.ctx.cMuted; font.pixelSize: 11
                    }
                }
            }
        }
    }
}
