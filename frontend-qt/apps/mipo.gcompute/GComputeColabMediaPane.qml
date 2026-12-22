import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Dialogs
import "GComputeHelpers.js" as Helpers

SplitView {
    id: mediaPane
    required property var ctx
    required property var colabTab

    Layout.fillWidth: true
    Layout.fillHeight: true
    orientation: Qt.Horizontal
    handle: Rectangle {
        implicitWidth: 4
        color: SplitHandle.hovered || SplitHandle.pressed ? mediaPane.ctx.cAccent : mediaPane.ctx.cBorder
    }

    property int presetIdx: 0
    property string customModelId: ""
    property bool trustRemoteCode: false
    property bool showAdvanced: false
    property string promptText: "A cinematic aerial shot gliding over a glowing neon cybernetic river in Kyoto at dusk, volumetric mist, smooth camera pan, ultra detailed"
    property string negativePrompt: "blurry, distorted, low quality, flickering, watermark, text"
    property int imgWidth: 832
    property int imgHeight: 480
    property int durationSec: 3
    property int numFrames: 49
    property int fps: 16
    property int steps: 28
    property real guidanceScale: 5.0
    property int seedValue: -1
    property string refImagePath: ""
    property var activePreviewRecord: null
    property string activePreviewUrl: ""
    property string pendingSaveOutputId: ""
    property var dynamicWebViewComp: null
    property bool webViewSupported: false
    property var lastMediaRequest: null

    function buildCurrentMediaRequest() {
        var p = activePreset();
        return {
            sessionName: colabTab.activeSessionName,
            presetId: p.id,
            customModelId: customModelId,
            trustRemoteCode: trustRemoteCode,
            taskType: p.taskType,
            prompt: promptText,
            negativePrompt: negativePrompt,
            width: imgWidth,
            height: imgHeight,
            numFrames: numFrames,
            fps: fps,
            steps: steps,
            guidanceScale: guidanceScale,
            seed: seedValue,
            refImageLocalPath: refImagePath,
            outputDir: colabTab.envInfo.defaultOutputDir || "",
            hfToken: ctx.hfToken
        };
    }

    function submitMediaRequest(reqObj, isAutoRetry) {
        if (!ctx.colab || colabTab.isBusy || !reqObj) return;
        if (!isAutoRetry) {
            colabTab.beginUserAction();
        }
        var req = Object.assign({}, reqObj, { sessionName: colabTab.activeSessionName });
        lastMediaRequest = req;
        if (colabTab.activeSessionName.length === 0) {
            if (!isAutoRetry && colabTab.canAutoReprovision()) {
                colabTab.triggerAutoReprovision("media", req, qsTr("当前无活跃会话"), false);
                return;
            }
            ctx.showToast(qsTr("请先点击顶部「⚡ 启动 GPU」创建或选择一个云端 GPU 会话"), true);
            return;
        }
        var res = ctx.colab.runColabMediaJob(req);
        if (!res || !res.ok) {
            ctx.showToast((res && res.error) ? res.error : qsTr("启动生成任务失败"), true);
        } else {
            colabTab.consoleExpanded = true;
        }
    }

    function ensurePreviewWebViewComponent() {
        if (dynamicWebViewComp !== null) return dynamicWebViewComp;
        try {
            var comp = Qt.createQmlObject('import QtQuick 6.8; import QtWebView; Component { WebView { anchors.fill: parent } }', mediaPane, "ColabPreviewWebView");
            if (comp) {
                dynamicWebViewComp = comp;
                webViewSupported = true;
                return dynamicWebViewComp;
            }
        } catch (e1) {}
        if (typeof nativeWebViewAvailable !== "undefined" && nativeWebViewAvailable) {
            try {
                var ncomp = Qt.createQmlObject('import QtQuick 6.8; import MipoNativeWebView 1.0; Component { NativeWebView { anchors.fill: parent } }', mediaPane, "ColabPreviewNativeWebView");
                if (ncomp) {
                    dynamicWebViewComp = ncomp;
                    webViewSupported = true;
                    return dynamicWebViewComp;
                }
            } catch (e2) {}
        }
        return null;
    }

    function openPreviewModal(record, previewUrl) {
        activePreviewRecord = record || null;
        activePreviewUrl = String(previewUrl || "");
        ensurePreviewWebViewComponent();
        previewDialog.open();
    }

    function isRecordLost(rec) {
        return Boolean(rec && rec.cloudUnavailable && !rec.previewReady && !rec.downloaded);
    }

    function requestPreview(record) {
        if (!mediaPane.ctx.colab || !record || !record.id) return;
        if (isRecordLost(record)) {
            mediaPane.ctx.showToast(qsTr("原云端 VM 已释放，未缓存或下载的产物无法再拉取"), true);
            return;
        }
        var res = mediaPane.ctx.colab.previewMediaOutput(record.id);
        if (!res || !res.ok) {
            mediaPane.ctx.showToast((res && res.error) ? String(res.error) : qsTr("启动预览失败"), true);
        } else if (!res.ready) {
            mediaPane.colabTab.consoleExpanded = true;
            mediaPane.ctx.showToast(qsTr("正在拉取云端预览缓存（不写入下载目录）…"), false);
        }
    }

    function requestDownloadDefault(record) {
        if (!mediaPane.ctx.colab || !record || !record.id) return;
        if (isRecordLost(record)) {
            mediaPane.ctx.showToast(qsTr("原云端 VM 已释放，无法重新从云端下载"), true);
            return;
        }
        var res = mediaPane.ctx.colab.downloadMediaOutput(record.id, "");
        if (!res || !res.ok) {
            mediaPane.ctx.showToast((res && res.error) ? String(res.error) : qsTr("下载失败"), true);
        } else if (!res.localPath) {
            mediaPane.colabTab.consoleExpanded = true;
            mediaPane.ctx.showToast(qsTr("正在从云端下载到默认目录…"), false);
        }
    }

    function requestSaveAs(record) {
        if (!record || !record.id) return;
        if (isRecordLost(record)) {
            mediaPane.ctx.showToast(qsTr("原云端 VM 已释放，无法另存为"), true);
            return;
        }
        pendingSaveOutputId = String(record.id);
        var ext = (record.kind === "image") ? "png" : "mp4";
        if (typeof appRegistry !== "undefined" && appRegistry && typeof appRegistry.pickNativePath === "function") {
            var r = appRegistry.pickNativePath({
                save: true,
                title: record.kind === "image" ? qsTr("另存为图像") : qsTr("另存为视频"),
                defaultPath: (mediaPane.colabTab.envInfo.defaultOutputDir || "") + "/" + record.id + "." + ext,
                filters: record.kind === "image"
                    ? [{ name: qsTr("PNG 图像"), extensions: ["png"] }]
                    : [{ name: qsTr("MP4 视频"), extensions: ["mp4"] }]
            });
            if (r && r.ok && !r.cancelled && r.path && mediaPane.ctx.colab) {
                var dl = mediaPane.ctx.colab.downloadMediaOutput(pendingSaveOutputId, String(r.path));
                if (!dl || !dl.ok) mediaPane.ctx.showToast((dl && dl.error) ? String(dl.error) : qsTr("另存为失败"), true);
            }
            return;
        }
        saveAsDialog.nameFilters = record.kind === "image" ? [qsTr("PNG 图像 (*.png)"), qsTr("所有文件 (*)")] : [qsTr("MP4 视频 (*.mp4)"), qsTr("所有文件 (*)")];
        saveAsDialog.open();
    }

    FileDialog {
        id: saveAsDialog
        title: qsTr("选择保存位置")
        fileMode: FileDialog.SaveFile
        onAccepted: {
            if (mediaPane.ctx.colab && mediaPane.pendingSaveOutputId) {
                var dl = mediaPane.ctx.colab.downloadMediaOutput(mediaPane.pendingSaveOutputId, selectedFile.toString());
                if (!dl || !dl.ok) mediaPane.ctx.showToast((dl && dl.error) ? String(dl.error) : qsTr("另存为失败"), true);
            }
        }
    }

    Dialog {
        id: previewDialog
        modal: true
        anchors.centerIn: Overlay.overlay
        width: Math.min(920, (Overlay.overlay ? Overlay.overlay.width : 980) - 48)
        height: Math.min(640, (Overlay.overlay ? Overlay.overlay.height : 700) - 48)
        padding: 16
        background: Rectangle {
            radius: 14
            color: mediaPane.ctx.cCard
            border.width: 1
            border.color: mediaPane.ctx.cBorderStrong
        }
        onClosed: {
            if (previewWebLoader.item) {
                previewWebLoader.sourceComponent = null;
            }
            mediaPane.activePreviewUrl = "";
        }
        onOpened: {
            if (mediaPane.activePreviewUrl && mediaPane.webViewSupported && mediaPane.dynamicWebViewComp) {
                previewWebLoader.sourceComponent = mediaPane.dynamicWebViewComp;
            }
        }

        contentItem: ColumnLayout {
            spacing: 10
            RowLayout {
                Layout.fillWidth: true; spacing: 8
                Label {
                    text: mediaPane.activePreviewRecord
                        ? ((mediaPane.activePreviewRecord.kind === "image" ? qsTr("🖼 应用内图像预览 · ") : qsTr("🎬 应用内视频预览 · ")) + String(mediaPane.activePreviewRecord.modelId || ""))
                        : qsTr("应用内预览")
                    color: mediaPane.ctx.cText; font.pixelSize: 15; font.bold: true; Layout.fillWidth: true; elide: Text.ElideRight
                }
                Label {
                    visible: mediaPane.activePreviewRecord !== null
                    text: mediaPane.activePreviewRecord
                        ? (mediaPane.activePreviewRecord.downloaded ? qsTr("✓ 已下载到本地") : qsTr("👁 仅预览缓存（未写入下载目录）"))
                        : ""
                    color: (mediaPane.activePreviewRecord && mediaPane.activePreviewRecord.downloaded) ? mediaPane.ctx.cSuccess : mediaPane.ctx.cAccent
                    font.pixelSize: 11; font.bold: true
                }
                GComputeButton { ctx: mediaPane.ctx; compact: true; text: qsTr("关闭"); onClicked: previewDialog.close() }
            }

            Rectangle {
                Layout.fillWidth: true; Layout.fillHeight: true; radius: 10; clip: true
                color: "#090d1a"; border.width: 1; border.color: mediaPane.ctx.cBorder

                Loader {
                    id: previewWebLoader
                    anchors.fill: parent
                    visible: mediaPane.webViewSupported && mediaPane.activePreviewUrl.length > 0
                    onLoaded: {
                        if (item && mediaPane.activePreviewUrl) {
                            item.url = mediaPane.activePreviewUrl;
                        }
                    }
                }

                Image {
                    visible: (!mediaPane.webViewSupported || mediaPane.activePreviewUrl.length === 0)
                        && mediaPane.activePreviewRecord !== null
                        && Boolean(mediaPane.activePreviewRecord.previewPath || mediaPane.activePreviewRecord.localPath || mediaPane.activePreviewRecord.posterPath)
                    anchors.fill: parent; anchors.margins: 12
                    fillMode: Image.PreserveAspectFit
                    source: {
                        var rec = mediaPane.activePreviewRecord;
                        if (!rec) return "";
                        var p = rec.kind === "image" ? (rec.previewPath || rec.localPath || rec.posterPath || "") : (rec.posterPath || "");
                        return p ? ("file://" + p) : "";
                    }
                }
            }

            RowLayout {
                Layout.fillWidth: true; spacing: 8
                Label {
                    Layout.fillWidth: true; elide: Text.ElideRight; font.pixelSize: 11; color: mediaPane.ctx.cMuted
                    text: mediaPane.activePreviewRecord
                        ? (String(mediaPane.activePreviewRecord.gpuName || "") + " · " + Helpers.formatBytes(mediaPane.activePreviewRecord.fileSizeBytes) + " · seed=" + String(mediaPane.activePreviewRecord.seed || ""))
                        : ""
                }
                GComputeButton {
                    ctx: mediaPane.ctx; compact: true
                    visible: mediaPane.activePreviewRecord !== null && Boolean(mediaPane.activePreviewRecord.previewPath || mediaPane.activePreviewRecord.localPath)
                    text: qsTr("外部播放器打开")
                    onClicked: {
                        var rec = mediaPane.activePreviewRecord;
                        var p = rec.localPath || rec.previewPath || "";
                        if (p) Qt.openUrlExternally("file://" + p);
                    }
                }
                GComputeButton {
                    ctx: mediaPane.ctx; compact: true; variant: "primary"
                    enabled: !mediaPane.isRecordLost(mediaPane.activePreviewRecord)
                    text: qsTr("⬇ 下载到默认目录")
                    onClicked: if (mediaPane.activePreviewRecord) mediaPane.requestDownloadDefault(mediaPane.activePreviewRecord)
                }
                GComputeButton {
                    ctx: mediaPane.ctx; compact: true
                    enabled: !mediaPane.isRecordLost(mediaPane.activePreviewRecord)
                    text: qsTr("💾 另存为…")
                    onClicked: if (mediaPane.activePreviewRecord) mediaPane.requestSaveAs(mediaPane.activePreviewRecord)
                }
            }
        }
    }

    function activePreset() {
        var list = Helpers.colabMediaPresets(typeof localeManager !== "undefined" ? localeManager.language : "");
        return list[presetIdx] || list[0];
    }

    function alignFramesForPreset(rawFrames, presetId) {
        var n = Math.max(9, Math.round(rawFrames || 33));
        if (presetId === "wan21-1.3b") {
            n = Math.max(17, Math.min(161, n));
            return Math.max(17, Math.round((n - 1) / 4) * 4 + 1);
        }
        if (presetId === "ltx-video") {
            n = Math.max(9, Math.min(257, n));
            return Math.max(9, Math.round((n - 1) / 8) * 8 + 1);
        }
        if (presetId === "cogvideox-2b") {
            return Math.max(17, Math.min(49, n));
        }
        if (presetId === "svd-xt") {
            return Math.max(14, Math.min(25, n));
        }
        return Math.max(16, Math.min(257, n));
    }

    function applyDurationSec(sec) {
        var clamped = Math.max(1, Math.min(15, Math.round(sec || 3)));
        durationSec = clamped;
        if (activePreset().taskType === "t2i") return;
        numFrames = alignFramesForPreset(clamped * Math.max(6, fps), activePreset().id);
    }

    function applyPresetDefaults(idx) {
        presetIdx = idx;
        var p = activePreset();
        imgWidth = p.width;
        imgHeight = p.height;
        fps = p.fps;
        steps = p.steps;
        guidanceScale = p.guidance;
        if (p.taskType === "t2i") {
            numFrames = 1;
        } else {
            numFrames = p.frames;
            durationSec = Math.max(1, Math.min(15, Math.round(p.frames / Math.max(1, p.fps))));
        }
    }

    FileDialog {
        id: pickRefImgDialog
        title: qsTr("选择首帧参考图片（图生视频 I2V）")
        nameFilters: [qsTr("图片文件 (*.png *.jpg *.jpeg *.webp)"), qsTr("所有文件 (*)")]
        onAccepted: {
            var p = selectedFile.toString();
            mediaPane.refImagePath = (typeof appRegistry !== "undefined" && appRegistry.urlToLocalPath)
                ? appRegistry.urlToLocalPath(p) : p.replace(/^file:\/\//, "");
        }
    }

    FolderDialog {
        id: pickOutDirDialog
        title: qsTr("选择云端视频/图像本地下载目录")
        onAccepted: {
            if (mediaPane.ctx.colab) {
                var res = mediaPane.ctx.colab.setDefaultOutputDir(selectedFolder.toString());
                if (res && res.ok) {
                    mediaPane.colabTab.refreshEnvSnapshot();
                    mediaPane.ctx.showToast(qsTr("已设置本地下载目录：") + res.defaultOutputDir, false);
                }
            }
        }
    }

    // Left: Streamlined Open-Source GPU Video / Image Composer
    ScrollView {
        id: mediaLeftScroll
        SplitView.preferredWidth: 428
        SplitView.minimumWidth: 340
        clip: true
        contentWidth: availableWidth
        ScrollBar.horizontal.policy: ScrollBar.AlwaysOff

        Rectangle {
            width: mediaLeftScroll.availableWidth
            implicitHeight: leftCol.implicitHeight + 24
            color: mediaPane.ctx.cBg

            ColumnLayout {
                id: leftCol
                anchors.left: parent.left; anchors.right: parent.right; anchors.top: parent.top
                anchors.margins: 12
                spacing: 10

                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: cardInner.implicitHeight + 24
                    radius: 12; color: mediaPane.ctx.cCard; border.color: mediaPane.ctx.cBorder

                    ColumnLayout {
                        id: cardInner
                        anchors.fill: parent; anchors.margins: 12; spacing: 9

                        Label {
                            text: qsTr("开源视频 / 图像生成")
                            color: mediaPane.ctx.cText; font.pixelSize: 14; font.bold: true
                        }

                        GComputeComboBox {
                            id: presetCombo
                            ctx: mediaPane.ctx
                            compact: true
                            Layout.fillWidth: true; implicitHeight: 32
                            model: Helpers.colabMediaPresets(typeof localeManager !== "undefined" ? localeManager.language : "")
                            textRole: "label"
                            currentIndex: mediaPane.presetIdx
                            onActivated: function(idx) { mediaPane.applyPresetDefaults(idx); }
                        }

                        Label {
                            text: mediaPane.activePreset().vramHint
                            color: mediaPane.ctx.cAccent; font.pixelSize: 11; wrapMode: Text.WordWrap; Layout.fillWidth: true
                        }

                        ColumnLayout {
                            visible: mediaPane.activePreset().id === "custom"
                            Layout.fillWidth: true; spacing: 6
                            TextField {
                                Layout.fillWidth: true; implicitHeight: 32; leftPadding: 10; rightPadding: 10
                                placeholderText: qsTr("输入开源 Diffusers 模型仓库 ID")
                                placeholderTextColor: mediaPane.ctx.cMuted; color: mediaPane.ctx.cText; font.pixelSize: 12
                                text: mediaPane.customModelId
                                onTextChanged: mediaPane.customModelId = text
                                background: Rectangle { radius: 8; color: mediaPane.ctx.cPanelAlt; border.color: activeFocus ? mediaPane.ctx.cAccent : mediaPane.ctx.cBorder }
                            }
                            RowLayout {
                                Layout.fillWidth: true; spacing: 6
                                GComputeButton {
                                    ctx: mediaPane.ctx; compact: true
                                    activeState: mediaPane.trustRemoteCode
                                    text: mediaPane.trustRemoteCode ? qsTr("✓ 允许 trust_remote_code") : qsTr("允许 trust_remote_code")
                                    onClicked: mediaPane.trustRemoteCode = !mediaPane.trustRemoteCode
                                }
                                Label {
                                    Layout.fillWidth: true; wrapMode: Text.WordWrap; font.pixelSize: 10; color: mediaPane.ctx.cMuted
                                    text: qsTr("仅对可信仓库开启自定义代码")
                                }
                            }
                        }

                        // Prompt
                        Label { text: qsTr("画面提示词 (Prompt)"); color: mediaPane.ctx.cTextSec; font.pixelSize: 11; font.bold: true }
                        ScrollView {
                            Layout.fillWidth: true; Layout.preferredHeight: 92
                            TextArea {
                                text: mediaPane.promptText
                                wrapMode: TextEdit.Wrap; selectByMouse: true
                                color: mediaPane.ctx.cText; font.pixelSize: 12; padding: 8
                                placeholderText: qsTr("描述主体、动作、镜头运动、光影和质感（英文效果最佳）…")
                                placeholderTextColor: mediaPane.ctx.cMuted
                                background: Rectangle { radius: 8; color: mediaPane.ctx.cPanelAlt; border.color: activeFocus ? mediaPane.ctx.cAccent : mediaPane.ctx.cBorder }
                                onTextChanged: mediaPane.promptText = text
                            }
                        }

                        // Resolution presets
                        RowLayout {
                            Layout.fillWidth: true; spacing: 8
                            Label { text: qsTr("分辨率"); color: mediaPane.ctx.cTextSec; font.pixelSize: 11; Layout.preferredWidth: 38 }
                            Flow {
                                Layout.fillWidth: true; spacing: 6
                                GComputeButton { ctx: mediaPane.ctx; compact: true; text: "832×480"; activeState: mediaPane.imgWidth === 832 && mediaPane.imgHeight === 480; onClicked: { mediaPane.imgWidth = 832; mediaPane.imgHeight = 480; } }
                                GComputeButton { ctx: mediaPane.ctx; compact: true; text: "480×832"; activeState: mediaPane.imgWidth === 480 && mediaPane.imgHeight === 832; onClicked: { mediaPane.imgWidth = 480; mediaPane.imgHeight = 832; } }
                                GComputeButton { ctx: mediaPane.ctx; compact: true; text: "512×512"; activeState: mediaPane.imgWidth === 512 && mediaPane.imgHeight === 512; onClicked: { mediaPane.imgWidth = 512; mediaPane.imgHeight = 512; } }
                                GComputeButton { ctx: mediaPane.ctx; compact: true; text: "704×480"; activeState: mediaPane.imgWidth === 704 && mediaPane.imgHeight === 480; onClicked: { mediaPane.imgWidth = 704; mediaPane.imgHeight = 480; } }
                            }
                        }

                        // Video Duration selector (hidden for image-only sdxl-turbo)
                        ColumnLayout {
                            visible: mediaPane.activePreset().taskType !== "t2i"
                            Layout.fillWidth: true
                            spacing: 6

                            RowLayout {
                                Layout.fillWidth: true; spacing: 8
                                Label { text: qsTr("时长"); color: mediaPane.ctx.cTextSec; font.pixelSize: 11; Layout.preferredWidth: 38 }
                                Flow {
                                    Layout.fillWidth: true; spacing: 6
                                    Repeater {
                                        model: [2, 3, 5, 8, 10]
                                        delegate: GComputeButton {
                                            required property int modelData
                                            ctx: mediaPane.ctx; compact: true; text: modelData + qsTr("秒")
                                            activeState: mediaPane.durationSec === modelData
                                            onClicked: mediaPane.applyDurationSec(modelData)
                                        }
                                    }
                                }
                            }

                            RowLayout {
                                Layout.fillWidth: true; spacing: 6
                                Item { Layout.preferredWidth: 38 }
                                GComputeSpinBox {
                                    ctx: mediaPane.ctx
                                    implicitWidth: 88
                                    from: 1; to: 15; value: mediaPane.durationSec
                                    onValueModified: function(v) { mediaPane.applyDurationSec(v); }
                                }
                                Label {
                                    Layout.fillWidth: true
                                    elide: Text.ElideRight
                                    font.pixelSize: 11
                                    color: mediaPane.ctx.cMuted
                                    text: qsTr("秒 · 约 ")
                                        + (mediaPane.numFrames / Math.max(1, mediaPane.fps)).toFixed(1)
                                        + qsTr("秒 / ") + mediaPane.numFrames + qsTr("帧")
                                        + " @ " + mediaPane.fps + " FPS"
                                }
                            }
                        }

                        // Optional/Required Reference Image (I2V)
                        RowLayout {
                            visible: mediaPane.activePreset().supportsRefImage
                            Layout.fillWidth: true; spacing: 6
                            GComputeButton {
                                ctx: mediaPane.ctx; compact: true
                                variant: mediaPane.activePreset().needsRefImage && !mediaPane.refImagePath ? "primary" : "default"
                                text: mediaPane.refImagePath ? qsTr("更换首帧图") : qsTr("+ 选择首帧图 (I2V)")
                                onClicked: pickRefImgDialog.open()
                            }
                            GComputeButton {
                                visible: mediaPane.refImagePath.length > 0
                                ctx: mediaPane.ctx; compact: true; variant: "danger"; text: qsTr("清除")
                                onClicked: mediaPane.refImagePath = ""
                            }
                            Label {
                                Layout.fillWidth: true; elide: Text.ElideMiddle; font.pixelSize: 11; color: mediaPane.ctx.cMuted
                                text: mediaPane.refImagePath || (mediaPane.activePreset().needsRefImage ? qsTr("必选：本地图片将自动上传到云端") : qsTr("可选：传图自动切为图生视频"))
                            }
                        }

                        // Collapsible Advanced Parameters
                        GComputeButton {
                            ctx: mediaPane.ctx; compact: true; variant: "ghost"
                            Layout.fillWidth: true
                            text: (mediaPane.showAdvanced ? "▾ " : "▸ ") + qsTr("高级参数（FPS / 步数 / Seed / 反向提示词 / 下载目录）")
                            onClicked: mediaPane.showAdvanced = !mediaPane.showAdvanced
                        }

                        ColumnLayout {
                            visible: mediaPane.showAdvanced
                            Layout.fillWidth: true
                            spacing: 8

                            RowLayout {
                                Layout.fillWidth: true; spacing: 8
                                Label {
                                    visible: mediaPane.activePreset().taskType !== "t2i"
                                    text: "FPS"; color: mediaPane.ctx.cTextSec; font.pixelSize: 11; Layout.preferredWidth: 38
                                }
                                GComputeSpinBox {
                                    visible: mediaPane.activePreset().taskType !== "t2i"
                                    ctx: mediaPane.ctx
                                    implicitWidth: 96
                                    from: 6; to: 30; value: mediaPane.fps
                                    onValueModified: function(v) {
                                        mediaPane.fps = v;
                                        mediaPane.applyDurationSec(mediaPane.durationSec);
                                    }
                                }
                                Label {
                                    text: qsTr("步数"); color: mediaPane.ctx.cTextSec; font.pixelSize: 11
                                    Layout.leftMargin: mediaPane.activePreset().taskType !== "t2i" ? 6 : 0
                                    Layout.preferredWidth: mediaPane.activePreset().taskType !== "t2i" ? -1 : 38
                                }
                                GComputeSpinBox {
                                    ctx: mediaPane.ctx
                                    implicitWidth: 96
                                    from: 1; to: 80; value: mediaPane.steps
                                    onValueModified: function(v) { mediaPane.steps = v; }
                                }
                                Item { Layout.fillWidth: true }
                            }

                            RowLayout {
                                visible: mediaPane.activePreset().taskType !== "t2i"
                                Layout.fillWidth: true; spacing: 8
                                Label { text: qsTr("帧数"); color: mediaPane.ctx.cTextSec; font.pixelSize: 11; Layout.preferredWidth: 38 }
                                GComputeSpinBox {
                                    ctx: mediaPane.ctx
                                    implicitWidth: 108
                                    from: 9; to: 257; value: mediaPane.numFrames
                                    onValueModified: function(v) {
                                        mediaPane.numFrames = v;
                                        mediaPane.durationSec = Math.max(1, Math.min(15, Math.round(v / Math.max(1, mediaPane.fps))));
                                    }
                                }
                                Label {
                                    Layout.fillWidth: true
                                    elide: Text.ElideRight
                                    font.pixelSize: 10
                                    color: mediaPane.ctx.cMuted
                                    text: qsTr("可直接微调总帧数（时长越长耗时与显存越高）")
                                }
                            }

                            RowLayout {
                                Layout.fillWidth: true; spacing: 8
                                Label { text: qsTr("引导值"); color: mediaPane.ctx.cTextSec; font.pixelSize: 11; Layout.preferredWidth: 38 }
                                Slider {
                                    Layout.fillWidth: true
                                    from: 0.0; to: 12.0; stepSize: 0.5
                                    value: mediaPane.guidanceScale
                                    onMoved: mediaPane.guidanceScale = value
                                }
                                Label { text: mediaPane.guidanceScale.toFixed(1); color: mediaPane.ctx.cTextSec; font.pixelSize: 11; Layout.preferredWidth: 28 }
                            }

                            RowLayout {
                                Layout.fillWidth: true; spacing: 8
                                Label { text: qsTr("Seed(-1随机)"); color: mediaPane.ctx.cTextSec; font.pixelSize: 11 }
                                TextField {
                                    Layout.fillWidth: true; implicitHeight: 28; leftPadding: 8; rightPadding: 8
                                    color: mediaPane.ctx.cText; font.pixelSize: 11
                                    text: String(mediaPane.seedValue)
                                    onEditingFinished: {
                                        var v = parseInt(text, 10);
                                        mediaPane.seedValue = isNaN(v) ? -1 : v;
                                    }
                                    background: Rectangle { radius: 7; color: mediaPane.ctx.cPanelAlt; border.color: activeFocus ? mediaPane.ctx.cAccent : mediaPane.ctx.cBorder }
                                }
                            }

                            Label { text: qsTr("反向提示词（可选）"); color: mediaPane.ctx.cTextSec; font.pixelSize: 11 }
                            TextField {
                                Layout.fillWidth: true; implicitHeight: 30; leftPadding: 8; rightPadding: 8
                                color: mediaPane.ctx.cText; font.pixelSize: 11; selectByMouse: true
                                text: mediaPane.negativePrompt
                                onTextChanged: mediaPane.negativePrompt = text
                                background: Rectangle { radius: 8; color: mediaPane.ctx.cPanelAlt; border.color: activeFocus ? mediaPane.ctx.cAccent : mediaPane.ctx.cBorder }
                            }

                            RowLayout {
                                Layout.fillWidth: true; spacing: 6
                                Label { text: qsTr("下载目录"); color: mediaPane.ctx.cTextSec; font.pixelSize: 11 }
                                Label {
                                    Layout.fillWidth: true; elide: Text.ElideMiddle; font.pixelSize: 11; color: mediaPane.ctx.cMuted
                                    text: mediaPane.colabTab.envInfo.defaultOutputDir || ""
                                }
                                GComputeButton { ctx: mediaPane.ctx; compact: true; text: qsTr("更改"); onClicked: pickOutDirDialog.open() }
                            }
                        }

                        GComputeButton {
                            ctx: mediaPane.ctx
                            Layout.fillWidth: true; variant: "primary"
                            enabled: !mediaPane.colabTab.isBusy && (mediaPane.colabTab.activeSessionName.length > 0 || mediaPane.colabTab.canAutoReprovision())
                            text: mediaPane.colabTab.isBusy
                                ? qsTr("⏳ 云端 GPU 正在执行任务…")
                                : (mediaPane.activePreset().taskType === "t2i"
                                    ? qsTr("🎨 在云端 GPU 生成图像")
                                    : qsTr("🎬 在云端 GPU 生成视频"))
                            onClicked: mediaPane.submitMediaRequest(mediaPane.buildCurrentMediaRequest(), false)
                        }

                        Label {
                            visible: mediaPane.colabTab.activeSessionName.length === 0
                            Layout.fillWidth: true; wrapMode: Text.WordWrap; font.pixelSize: 11
                            color: mediaPane.colabTab.canAutoReprovision() ? mediaPane.ctx.cAccent : mediaPane.ctx.cDanger
                            text: mediaPane.colabTab.canAutoReprovision()
                                ? (qsTr("已开启自动恢复：点击生成将自动按上次配置 ") + mediaPane.colabTab.lastSpecSummary() + qsTr(" 重建会话并执行。"))
                                : qsTr("请先点击顶部「⚡ 启动 GPU」创建一个 T4 / L4 / A100 云端会话，然后再点击生成。")
                        }
                    }
                }
            }
        }
    }

    // Right: Outputs Gallery (Preview & Download Separated)
    Rectangle {
        SplitView.fillWidth: true
        SplitView.minimumWidth: 360
        color: mediaPane.ctx.cBg

        ColumnLayout {
            anchors.fill: parent; anchors.margins: 12; spacing: 8

            RowLayout {
                Layout.fillWidth: true; spacing: 8
                Label {
                    text: qsTr("云端生成产物 (") + mediaPane.colabTab.outputsList.length + ")"
                    color: mediaPane.ctx.cText; font.pixelSize: 14; font.bold: true; Layout.fillWidth: true
                }
                GComputeButton {
                    ctx: mediaPane.ctx; compact: true; text: qsTr("📂 下载目录")
                    enabled: Boolean(mediaPane.colabTab.envInfo.defaultOutputDir)
                    onClicked: {
                        if (mediaPane.ctx.colab) mediaPane.ctx.colab.revealLocalPath(mediaPane.colabTab.envInfo.defaultOutputDir);
                    }
                }
            }

            Rectangle {
                visible: mediaPane.colabTab.outputsList.length === 0
                Layout.fillWidth: true; Layout.fillHeight: true; radius: 12
                color: mediaPane.ctx.cCard; border.color: mediaPane.ctx.cBorder
                ColumnLayout {
                    anchors.centerIn: parent; width: Math.min(parent.width - 48, 440); spacing: 10
                    Label { Layout.alignment: Qt.AlignHCenter; text: qsTr("尚未生成云端视频或图像"); color: mediaPane.ctx.cText; font.pixelSize: 15; font.bold: true }
                    Label {
                        Layout.fillWidth: true; horizontalAlignment: Text.AlignHCenter; wrapMode: Text.WordWrap
                        color: mediaPane.ctx.cMuted; font.pixelSize: 12
                        text: qsTr("无需填写任何 API Key！生成完成后先在应用内预览封面与播放效果，不强制写入下载目录；满意后再点击「下载」保存到本机任意路径。")
                    }
                }
            }

            ListView {
                visible: mediaPane.colabTab.outputsList.length > 0
                Layout.fillWidth: true; Layout.fillHeight: true; clip: true; spacing: 8
                model: mediaPane.colabTab.outputsList
                delegate: Rectangle {
                    id: outCard
                    required property var modelData
                    readonly property bool lostOnVm: mediaPane.isRecordLost(modelData)
                    width: ListView.view.width
                    implicitHeight: outCol.implicitHeight + 20
                    radius: 11; color: mediaPane.ctx.cCard
                    border.color: lostOnVm ? mediaPane.ctx.cDanger : (modelData.ok ? mediaPane.ctx.cBorderStrong : mediaPane.ctx.cDanger)

                    ColumnLayout {
                        id: outCol
                        anchors.fill: parent; anchors.margins: 10; spacing: 6

                        RowLayout {
                            Layout.fillWidth: true; spacing: 6
                            Rectangle {
                                radius: 5; Layout.preferredHeight: 20; Layout.preferredWidth: kindLbl.implicitWidth + 12
                                color: outCard.modelData.kind === "image" ? mediaPane.ctx.cAccentSoft : mediaPane.ctx.cSuccessSoft
                                Label {
                                    id: kindLbl; anchors.centerIn: parent; font.pixelSize: 10; font.bold: true
                                    text: outCard.modelData.kind === "image" ? qsTr("PNG 图像") : qsTr("MP4 视频")
                                    color: outCard.modelData.kind === "image" ? mediaPane.ctx.cAccent : mediaPane.ctx.cSuccess
                                }
                            }
                            Rectangle {
                                radius: 5; Layout.preferredHeight: 20; Layout.preferredWidth: stLbl.implicitWidth + 12
                                color: outCard.modelData.downloaded
                                    ? mediaPane.ctx.cSuccessSoft
                                    : (outCard.modelData.previewReady
                                        ? mediaPane.ctx.cAccentSoft
                                        : (outCard.lostOnVm ? mediaPane.ctx.cDangerSoft : mediaPane.ctx.cPanelAlt))
                                Label {
                                    id: stLbl; anchors.centerIn: parent; font.pixelSize: 10; font.bold: true
                                    text: outCard.modelData.downloaded
                                        ? qsTr("✓ 已下载")
                                        : (outCard.modelData.previewReady
                                            ? qsTr("👁 已缓存预览")
                                            : (outCard.lostOnVm ? qsTr("⚠ 原 VM 已释放") : qsTr("☁️ 仅云端")))
                                    color: outCard.modelData.downloaded
                                        ? mediaPane.ctx.cSuccess
                                        : (outCard.modelData.previewReady
                                            ? mediaPane.ctx.cAccent
                                            : (outCard.lostOnVm ? mediaPane.ctx.cDanger : mediaPane.ctx.cMuted))
                                }
                            }
                            Label { text: String(outCard.modelData.modelId || ""); color: mediaPane.ctx.cTextSec; font.pixelSize: 11; font.bold: true; elide: Text.ElideRight; Layout.fillWidth: true }
                            Label { text: String(outCard.modelData.gpuName || "") + " · " + Number(outCard.modelData.elapsedSec || 0).toFixed(1) + "s"; color: mediaPane.ctx.cMuted; font.pixelSize: 10 }
                            GComputeButton {
                                ctx: mediaPane.ctx; compact: true; variant: "ghost"; text: "✕"
                                onClicked: {
                                    if (mediaPane.ctx.colab) mediaPane.ctx.colab.removeOutputRecord(outCard.modelData.id);
                                }
                            }
                        }

                        // Poster / thumbnail (clickable for in-app preview)
                        Rectangle {
                            visible: Boolean(outCard.modelData.posterPath || (outCard.modelData.kind === "image" && (outCard.modelData.previewPath || outCard.modelData.localPath)))
                            Layout.fillWidth: true; Layout.preferredHeight: 175
                            radius: 8; clip: true; color: "#0c1222"

                            Image {
                                anchors.fill: parent
                                fillMode: Image.PreserveAspectFit
                                asynchronous: true; cache: false
                                opacity: outCard.lostOnVm ? 0.55 : 1.0
                                source: {
                                    var p = outCard.modelData.posterPath || (outCard.modelData.kind === "image" ? (outCard.modelData.previewPath || outCard.modelData.localPath || "") : "");
                                    return p ? ("file://" + p) : "";
                                }
                            }
                            Rectangle {
                                visible: outCard.modelData.kind !== "image" && !outCard.lostOnVm
                                anchors.centerIn: parent; width: 46; height: 46; radius: 23
                                color: "#B80B1020"; border.width: 1; border.color: "#80FFFFFF"
                                Label { anchors.centerIn: parent; text: "▶"; color: "#FFFFFF"; font.pixelSize: 18; font.bold: true }
                            }
                            MouseArea {
                                anchors.fill: parent
                                enabled: !outCard.lostOnVm
                                cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
                                onClicked: mediaPane.requestPreview(outCard.modelData)
                            }
                        }

                        Label {
                            Layout.fillWidth: true; wrapMode: Text.WordWrap; maximumLineCount: 2; elide: Text.ElideRight
                            text: String(outCard.modelData.prompt || "")
                            color: mediaPane.ctx.cText; font.pixelSize: 12
                        }

                        Label {
                            Layout.fillWidth: true; elide: Text.ElideMiddle; font.pixelSize: 11
                            color: outCard.lostOnVm
                                ? mediaPane.ctx.cDanger
                                : (outCard.modelData.downloaded ? mediaPane.ctx.cSuccess : mediaPane.ctx.cMuted)
                            text: outCard.lostOnVm
                                ? qsTr("原云端实例已释放，未提前缓存或下载的产物无法再拉取（可点右上角 ✕ 移除记录）")
                                : (outCard.modelData.downloaded && outCard.modelData.localPath
                                    ? (qsTr("已下载：") + String(outCard.modelData.localPath) + " (" + Helpers.formatBytes(outCard.modelData.fileSizeBytes) + ")")
                                    : (String(outCard.modelData.createdAt || "") + " · " + Helpers.formatBytes(outCard.modelData.fileSizeBytes) + " · seed=" + String(outCard.modelData.seed || "")))
                        }

                        // Clean 2-button footer: Preview + Download menu
                        RowLayout {
                            Layout.fillWidth: true; spacing: 8
                            GComputeButton {
                                ctx: mediaPane.ctx; compact: true; variant: "primary"
                                enabled: !outCard.lostOnVm && (!mediaPane.colabTab.isBusy || Boolean(outCard.modelData.previewReady || outCard.modelData.downloaded))
                                text: outCard.modelData.kind === "image" ? qsTr("👁 预览") : qsTr("▶ 预览")
                                onClicked: mediaPane.requestPreview(outCard.modelData)
                            }
                            GComputeButton {
                                id: dlMenuBtn
                                ctx: mediaPane.ctx; compact: true
                                enabled: !outCard.lostOnVm || Boolean(outCard.modelData.downloaded && outCard.modelData.localPath)
                                text: outCard.modelData.downloaded ? qsTr("⬇ 已下载 ▾") : qsTr("⬇ 下载 ▾")
                                onClicked: dlMenuPopup.open()
                            }
                            Item { Layout.fillWidth: true }
                        }
                    }

                    Popup {
                        id: dlMenuPopup
                        parent: dlMenuBtn
                        y: dlMenuBtn.height + 4
                        x: 0
                        width: 176
                        padding: 6
                        closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutsideParent
                        background: Rectangle {
                            radius: 9
                            color: mediaPane.ctx.cCard
                            border.width: 1
                            border.color: mediaPane.ctx.cBorderStrong
                        }
                        contentItem: ColumnLayout {
                            spacing: 4
                            GComputeButton {
                                ctx: mediaPane.ctx; compact: true; variant: "ghost"; Layout.fillWidth: true
                                enabled: !outCard.lostOnVm && (!mediaPane.colabTab.isBusy || Boolean(outCard.modelData.previewReady))
                                text: outCard.modelData.downloaded ? qsTr("⬇ 重新下载到默认目录") : qsTr("⬇ 下载到默认目录")
                                onClicked: { dlMenuPopup.close(); mediaPane.requestDownloadDefault(outCard.modelData); }
                            }
                            GComputeButton {
                                ctx: mediaPane.ctx; compact: true; variant: "ghost"; Layout.fillWidth: true
                                enabled: !outCard.lostOnVm && (!mediaPane.colabTab.isBusy || Boolean(outCard.modelData.previewReady))
                                text: qsTr("💾 另存为…")
                                onClicked: { dlMenuPopup.close(); mediaPane.requestSaveAs(outCard.modelData); }
                            }
                            GComputeButton {
                                visible: Boolean(outCard.modelData.downloaded && outCard.modelData.localPath)
                                ctx: mediaPane.ctx; compact: true; variant: "ghost"; Layout.fillWidth: true
                                text: qsTr("📂 在文件夹中显示")
                                onClicked: {
                                    dlMenuPopup.close();
                                    if (mediaPane.ctx.colab) mediaPane.ctx.colab.revealLocalPath(outCard.modelData.localPath);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
