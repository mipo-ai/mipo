import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Dialogs
import "GComputeHelpers.js" as Helpers

SplitView {
    id: videoTab
    required property var ctx

    visible: ctx.activeTab === 1
    Layout.fillWidth: true
    Layout.fillHeight: true
    orientation: Qt.Horizontal

    property string promptText: "A golden cybernetic koi swimming through a lantern-lit Kyoto canal at dusk, volumetric mist, cinematic anamorphic lens, 4k"
    property string negativePrompt: "blurry, low quality, distorted anatomy, watermark"
    property int modelIdx: 0
    property string aspectRatio: "16:9"
    property int durationSec: 8
    property string resolution: "720p"
    property string refImagePath: ""
    property string refImageMime: ""
    property string refImageBase64: ""
    property var savingJob: null

    FileDialog {
        id: refImageDialog
        title: qsTr("选择参考首帧图片（可选）")
        nameFilters: [qsTr("图片文件 (*.png *.jpg *.jpeg *.webp)"), qsTr("所有文件 (*)")]
        onAccepted: {
            if (typeof appRegistry === "undefined" || !appRegistry.readFileAsBase64) return;
            var res = appRegistry.readFileAsBase64(selectedFile.toString(), 10 * 1024 * 1024);
            if (!res || !res.ok) {
                videoTab.ctx.showToast((res && res.message) ? res.message : qsTr("读取参考图失败"), true);
                return;
            }
            videoTab.refImagePath = String(res.path || "");
            videoTab.refImageMime = String(res.mimeType || "image/png");
            videoTab.refImageBase64 = String(res.base64 || "");
        }
    }

    FileDialog {
        id: saveVideoDialog
        fileMode: FileDialog.SaveFile
        defaultSuffix: "mp4"
        title: qsTr("保存云端生成视频到本地")
        nameFilters: [qsTr("MP4 视频 (*.mp4)"), qsTr("所有文件 (*)")]
        onAccepted: {
            if (videoTab.savingJob) {
                videoTab.ctx.saveJobVideoToPath(videoTab.savingJob, selectedFile.toString());
                videoTab.savingJob = null;
            }
        }
    }

    // Left: Veo Video Generation Composer
    ScrollView {
        SplitView.preferredWidth: 420
        SplitView.minimumWidth: 340
        clip: true
        contentWidth: availableWidth

        Rectangle {
            width: parent.width
            implicitHeight: leftCol.implicitHeight + 28
            color: videoTab.ctx.cBg

            ColumnLayout {
                id: leftCol
                anchors.left: parent.left; anchors.right: parent.right; anchors.top: parent.top
                anchors.margins: 14
                spacing: 12

                Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: cfgInner.implicitHeight + 24
                    radius: 12; color: videoTab.ctx.cCard; border.color: videoTab.ctx.cBorder
                    ColumnLayout {
                        id: cfgInner
                        anchors.fill: parent; anchors.margins: 14; spacing: 10

                        Label { text: qsTr("云端视频生成 API 算力"); color: videoTab.ctx.cText; font.pixelSize: 15; font.bold: true }
                        Label { text: qsTr("提交文生视频或图生视频任务到云端 GPU/TPU 算力集群"); color: videoTab.ctx.cMuted; font.pixelSize: 11; wrapMode: Text.Wrap; Layout.fillWidth: true }

                        Label { text: qsTr("视频模型"); color: videoTab.ctx.cTextSec; font.pixelSize: 11; font.bold: true }
                        GComputeComboBox {
                            id: veoModelBox
                            ctx: videoTab.ctx
                            Layout.fillWidth: true; implicitHeight: 34
                            model: Helpers.videoModels(typeof localeManager !== "undefined" ? localeManager.language : "")
                            textRole: "label"
                            currentIndex: videoTab.modelIdx
                            onActivated: function(idx) { videoTab.modelIdx = idx; }
                        }

                        RowLayout {
                            Layout.fillWidth: true; spacing: 8
                            Label { text: qsTr("画幅"); color: videoTab.ctx.cTextSec; font.pixelSize: 11 }
                            GComputeButton { ctx: videoTab.ctx; compact: true; text: qsTr("16:9 横屏"); activeState: videoTab.aspectRatio === "16:9"; onClicked: videoTab.aspectRatio = "16:9" }
                            GComputeButton { ctx: videoTab.ctx; compact: true; text: qsTr("9:16 竖屏"); activeState: videoTab.aspectRatio === "9:16"; onClicked: videoTab.aspectRatio = "9:16" }
                            Item { Layout.fillWidth: true }
                            GComputeButton { ctx: videoTab.ctx; compact: true; text: "720p"; activeState: videoTab.resolution === "720p"; onClicked: videoTab.resolution = "720p" }
                            GComputeButton { ctx: videoTab.ctx; compact: true; text: "1080p"; activeState: videoTab.resolution === "1080p"; onClicked: videoTab.resolution = "1080p" }
                        }

                        RowLayout {
                            Layout.fillWidth: true; spacing: 8
                            Label { text: qsTr("时长"); color: videoTab.ctx.cTextSec; font.pixelSize: 11 }
                            Repeater {
                                model: [5, 6, 8]
                                delegate: GComputeButton {
                                    required property int modelData
                                    ctx: videoTab.ctx; compact: true; text: modelData + qsTr(" 秒")
                                    activeState: videoTab.durationSec === modelData
                                    onClicked: videoTab.durationSec = modelData
                                }
                            }
                            Item { Layout.fillWidth: true }
                        }

                        Label { text: qsTr("画面提示词 (Prompt)"); color: videoTab.ctx.cTextSec; font.pixelSize: 11; font.bold: true }
                        ScrollView {
                            Layout.fillWidth: true; Layout.preferredHeight: 110
                            TextArea {
                                text: videoTab.promptText
                                wrapMode: TextEdit.Wrap; selectByMouse: true
                                color: videoTab.ctx.cText; font.pixelSize: 12; padding: 10
                                placeholderText: qsTr("描述画面主体、运镜方式、光影色调与氛围…")
                                placeholderTextColor: videoTab.ctx.cMuted
                                background: Rectangle { radius: 8; color: videoTab.ctx.cPanelAlt; border.color: activeFocus ? videoTab.ctx.cAccent : videoTab.ctx.cBorder }
                                onTextChanged: videoTab.promptText = text
                            }
                        }

                        Label { text: qsTr("反向提示词（可选）"); color: videoTab.ctx.cTextSec; font.pixelSize: 11 }
                        TextField {
                            Layout.fillWidth: true; implicitHeight: 32; leftPadding: 10; rightPadding: 10
                            color: videoTab.ctx.cText; font.pixelSize: 12; selectByMouse: true
                            text: videoTab.negativePrompt
                            onTextChanged: videoTab.negativePrompt = text
                            background: Rectangle { radius: 8; color: videoTab.ctx.cPanelAlt; border.color: activeFocus ? videoTab.ctx.cAccent : videoTab.ctx.cBorder }
                        }

                        // Optional Reference Image
                        RowLayout {
                            Layout.fillWidth: true; spacing: 8
                            GComputeButton { ctx: videoTab.ctx; compact: true; text: videoTab.refImageBase64 ? qsTr("更换首帧图") : qsTr("+ 首帧图片 (I2V)"); onClicked: refImageDialog.open() }
                            GComputeButton {
                                visible: videoTab.refImageBase64.length > 0
                                ctx: videoTab.ctx; compact: true; variant: "danger"; text: qsTr("清除")
                                onClicked: { videoTab.refImagePath = ""; videoTab.refImageMime = ""; videoTab.refImageBase64 = ""; }
                            }
                            Label {
                                Layout.fillWidth: true; elide: Text.ElideMiddle; font.pixelSize: 11; color: videoTab.ctx.cMuted
                                text: videoTab.refImagePath ? videoTab.refImagePath : qsTr("未选择参考首帧（纯文本生成）")
                            }
                        }

                        GComputeButton {
                            ctx: videoTab.ctx
                            Layout.fillWidth: true; variant: "primary"
                            enabled: !videoTab.ctx.videoSubmitting && videoTab.promptText.trim().length > 0
                            text: videoTab.ctx.videoSubmitting ? qsTr("正在提交云端视频任务…") : qsTr("🎬 提交云端视频生成任务")
                            onClicked: {
                                var chosenModel = Helpers.VIDEO_MODELS[videoTab.modelIdx] || Helpers.VIDEO_MODELS[0];
                                videoTab.ctx.submitVideoJob({
                                    modelId: chosenModel.id,
                                    prompt: videoTab.promptText,
                                    negativePrompt: videoTab.negativePrompt,
                                    aspectRatio: videoTab.aspectRatio,
                                    durationSeconds: videoTab.durationSec,
                                    resolution: videoTab.resolution,
                                    imageBase64: videoTab.refImageBase64,
                                    imageMime: videoTab.refImageMime
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    // Right: Async Video Job Queue & Local Save
    Rectangle {
        SplitView.fillWidth: true
        SplitView.minimumWidth: 380
        color: videoTab.ctx.cBg

        ColumnLayout {
            anchors.fill: parent; anchors.margins: 14; spacing: 10

            RowLayout {
                Layout.fillWidth: true; spacing: 8
                Label { text: qsTr("异步算力任务队列 (") + videoTab.ctx.videoJobs.length + ")"; color: videoTab.ctx.cText; font.pixelSize: 15; font.bold: true; Layout.fillWidth: true }
                GComputeButton { ctx: videoTab.ctx; compact: true; text: qsTr("↻ 刷新进度"); onClicked: videoTab.ctx.pollAllPendingJobs(true) }
                GComputeButton {
                    visible: videoTab.ctx.videoJobs.length > 0
                    ctx: videoTab.ctx; compact: true; variant: "danger"; text: qsTr("清空历史")
                    onClicked: videoTab.ctx.clearFinishedJobs()
                }
            }

            Rectangle {
                visible: videoTab.ctx.videoJobs.length === 0
                Layout.fillWidth: true; Layout.fillHeight: true; radius: 12
                color: videoTab.ctx.cCard; border.color: videoTab.ctx.cBorder
                ColumnLayout {
                    anchors.centerIn: parent; width: Math.min(parent.width - 48, 420); spacing: 10
                    Label { Layout.alignment: Qt.AlignHCenter; text: qsTr("尚无云端视频任务"); color: videoTab.ctx.cText; font.pixelSize: 15; font.bold: true }
                    Label {
                        Layout.fillWidth: true; horizontalAlignment: Text.AlignHCenter; wrapMode: Text.WordWrap
                        color: videoTab.ctx.cMuted; font.pixelSize: 12
                        text: qsTr("在「⚡ 算力配置」填好云端 API Key（或企业云凭据 + 本地代理）后，即可在左侧提交云端视频任务并下载 MP4，还能直接导入 Concat 剪辑。")
                    }
                    GComputeButton {
                        Layout.alignment: Qt.AlignHCenter; ctx: videoTab.ctx; variant: "primary"; text: qsTr("前往配置 API Key 与代理")
                        onClicked: videoTab.ctx.activeTab = 3
                    }
                }
            }

            ListView {
                visible: videoTab.ctx.videoJobs.length > 0
                Layout.fillWidth: true; Layout.fillHeight: true; clip: true; spacing: 8
                model: videoTab.ctx.videoJobs
                delegate: Rectangle {
                    id: jobCard
                    required property var modelData
                    width: ListView.view.width
                    implicitHeight: jobCol.implicitHeight + 22
                    radius: 11; color: videoTab.ctx.cCard
                    border.color: modelData.status === "succeeded" ? videoTab.ctx.cSuccess : (modelData.status === "failed" ? videoTab.ctx.cDanger : videoTab.ctx.cBorder)

                    ColumnLayout {
                        id: jobCol
                        anchors.fill: parent; anchors.margins: 12; spacing: 6

                        RowLayout {
                            Layout.fillWidth: true; spacing: 8
                            Rectangle {
                                radius: 5; implicitHeight: 20; implicitWidth: stLbl.implicitWidth + 12
                                color: modelData.status === "succeeded" ? videoTab.ctx.cSuccessSoft : (modelData.status === "failed" ? videoTab.ctx.cDangerSoft : videoTab.ctx.cAccentSoft)
                                Label {
                                    id: stLbl; anchors.centerIn: parent; font.pixelSize: 10; font.bold: true
                                    text: modelData.status === "succeeded" ? qsTr("已完成") : (modelData.status === "failed" ? qsTr("失败") : qsTr("云端渲染中…"))
                                    color: modelData.status === "succeeded" ? videoTab.ctx.cSuccess : (modelData.status === "failed" ? videoTab.ctx.cDanger : videoTab.ctx.cAccent)
                                }
                            }
                            Label { text: String(modelData.modelId || ""); color: videoTab.ctx.cTextSec; font.pixelSize: 11; font.bold: true }
                            Label { text: (modelData.aspectRatio || "16:9") + " · " + (modelData.durationSeconds || 8) + "s"; color: videoTab.ctx.cMuted; font.pixelSize: 11 }
                            Item { Layout.fillWidth: true }
                            Label { text: String(modelData.createdAt || ""); color: videoTab.ctx.cMuted; font.pixelSize: 10 }
                        }

                        Label {
                            Layout.fillWidth: true; wrapMode: Text.WordWrap; maximumLineCount: 3; elide: Text.ElideRight
                            text: String(modelData.prompt || "")
                            color: videoTab.ctx.cText; font.pixelSize: 12
                        }

                        Label {
                            visible: Boolean(modelData.error)
                            Layout.fillWidth: true; wrapMode: Text.Wrap
                            text: qsTr("错误：") + String(modelData.error || "")
                            color: videoTab.ctx.cDanger; font.pixelSize: 11
                        }

                        Label {
                            visible: Boolean(modelData.localPath)
                            Layout.fillWidth: true; elide: Text.ElideMiddle
                            text: qsTr("已下载：") + String(modelData.localPath || "")
                            color: videoTab.ctx.cSuccess; font.pixelSize: 11
                        }

                        RowLayout {
                            Layout.fillWidth: true; spacing: 6
                            GComputeButton {
                                visible: modelData.status === "running"
                                ctx: videoTab.ctx; compact: true; text: qsTr("检查状态")
                                onClicked: videoTab.ctx.pollSingleJob(modelData.id)
                            }
                            GComputeButton {
                                visible: modelData.status === "succeeded"
                                ctx: videoTab.ctx; compact: true; variant: "primary"
                                text: modelData.localPath ? qsTr("另存为 MP4") : qsTr("⬇ 下载 MP4")
                                onClicked: { videoTab.savingJob = modelData; saveVideoDialog.open(); }
                            }
                            GComputeButton {
                                visible: Boolean(modelData.localPath)
                                ctx: videoTab.ctx; compact: true; variant: "success"; text: qsTr("▶ 播放视频")
                                onClicked: Qt.openUrlExternally("file://" + modelData.localPath)
                            }
                            GComputeButton {
                                visible: Boolean(modelData.localPath) || Boolean(modelData.videoUri)
                                ctx: videoTab.ctx; compact: true; text: qsTr("复制路径")
                                onClicked: videoTab.ctx.copyToClipboard(modelData.localPath || modelData.videoUri, qsTr("已复制视频路径"))
                            }
                            Item { Layout.fillWidth: true }
                        }
                    }
                }
            }
        }
    }
}
