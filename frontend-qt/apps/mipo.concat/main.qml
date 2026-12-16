import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Dialogs
import "ConcatHelpers.js" as Helpers

Rectangle {
    id: root
    property string embeddedAppId: "mipo.concat"
    property string embeddedAppName: "Concat"
    property bool closeableSurface: false
    signal closeRequested()

    readonly property bool isDark: (typeof themeManager !== "undefined" && themeManager) ? themeManager.dark : true
    readonly property var tc: (typeof themeManager !== "undefined" && themeManager.colors) ? themeManager.colors : ({})
    readonly property var themeColors: ({
        bg: tc.canvas || (isDark ? "#070B16" : "#F3F6FC"),
        card: tc.surface || (isDark ? "#0E1529" : "#FFFFFF"),
        cardAlt: tc.surfaceRaised || (isDark ? "#131C35" : "#F7F9FE"),
        hover: tc.hover || (isDark ? "#1A2544" : "#E8EEFA"),
        border: tc.border || (isDark ? "#202C4D" : "#DDE4F2"),
        borderStrong: tc.borderStrong || (isDark ? "#314372" : "#C2CEE6"),
        text: tc.text || (isDark ? "#F3F6FE" : "#0F172A"),
        muted: tc.muted || (isDark ? "#8A99BC" : "#61708F"),
        accent: tc.accent || (isDark ? "#6382FF" : "#3D5AF1"),
        accentHover: tc.accentHover || (isDark ? "#7B97FF" : "#2F4AE0"),
        accentSoft: tc.accentSurface || (isDark ? "#141D3D" : "#EDF1FF"),
        success: tc.success || (isDark ? "#42C49E" : "#1D8A6B"),
        successSoft: tc.successSurface || (isDark ? "#0F2426" : "#E8F7F2"),
        warning: tc.warning || (isDark ? "#F5C469" : "#B87A14"),
        warningSoft: tc.warningSurface || (isDark ? "#241D14" : "#FDF5E4"),
        danger: tc.danger || (isDark ? "#E86A7D" : "#C83E52"),
        dangerSoft: tc.dangerSurface || (isDark ? "#281520" : "#FCECEF")
    })

    ConcatSidecarBridge { id: concatSidecar; appId: root.embeddedAppId }
    readonly property var ctl: concatSidecar
    property var envInfo: ({ ffmpegAvailable: false, ffprobeAvailable: false, version: "" })
    property var mediaPool: []
    property var rawClips: []
    property var laidClips: []
    property var audioClips: []
    property double totalDuration: 0
    property double playheadSec: 0
    property int selectedClipIndex: -1
    property bool playing: false
    property string previewImageUrl: ""
    property string previewTitleText: ""
    property var exportConfig: ({ presetId: "1080p", codec: "h264", quality: "high" })
    property var exportStatus: ({ exporting: false, progress: 0, error: "" })
    property int inspectorTab: 0
    property string noticeText: ""
    property string errorText: ""
    property var undoStack: []
    property var redoStack: []

    function pushUndoSnapshot() {
        var next = undoStack.slice(-24);
        next.push({ rawClips: JSON.parse(JSON.stringify(rawClips)), audioClips: JSON.parse(JSON.stringify(audioClips)), selectedClipIndex: selectedClipIndex });
        undoStack = next;
        redoStack = [];
    }
    function undo() {
        if (undoStack.length === 0) return;
        redoStack = redoStack.concat([{ rawClips: JSON.parse(JSON.stringify(rawClips)), audioClips: JSON.parse(JSON.stringify(audioClips)), selectedClipIndex: selectedClipIndex }]);
        var prev = undoStack[undoStack.length - 1];
        undoStack = undoStack.slice(0, undoStack.length - 1);
        rawClips = prev.rawClips; audioClips = prev.audioClips; selectedClipIndex = prev.selectedClipIndex;
        rebuildTimeline();
    }
    function redo() {
        if (redoStack.length === 0) return;
        undoStack = undoStack.concat([{ rawClips: JSON.parse(JSON.stringify(rawClips)), audioClips: JSON.parse(JSON.stringify(audioClips)), selectedClipIndex: selectedClipIndex }]);
        var nxt = redoStack[redoStack.length - 1];
        redoStack = redoStack.slice(0, redoStack.length - 1);
        rawClips = nxt.rawClips; audioClips = nxt.audioClips; selectedClipIndex = nxt.selectedClipIndex;
        rebuildTimeline();
    }
    function duplicateSelectedClip() {
        if (selectedClipIndex < 0 || selectedClipIndex >= rawClips.length) return;
        pushUndoSnapshot();
        var copy = Object.assign({}, rawClips[selectedClipIndex], { name: String(rawClips[selectedClipIndex].name || "Clip") + qsTr(" 副本") });
        rawClips = rawClips.slice(0, selectedClipIndex + 1).concat([copy], rawClips.slice(selectedClipIndex + 1));
        selectedClipIndex = selectedClipIndex + 1;
        rebuildTimeline();
    }

    function rebuildTimeline() {
        var layout = Helpers.computeTimeline(rawClips);
        laidClips = layout.clips;
        totalDuration = layout.totalDuration;
        if (selectedClipIndex >= rawClips.length) selectedClipIndex = rawClips.length - 1;
        if (playheadSec > totalDuration) playheadSec = totalDuration;
        refreshPreviewFrame();
    }

    function refreshPreviewFrame() {
        var hit = Helpers.findClipAtTime(laidClips, playheadSec);
        if (!hit || !hit.clip) {
            previewImageUrl = "";
            previewTitleText = "";
            return;
        }
        previewTitleText = String(hit.clip.titleText || "");
        if (ctl && hit.clip.path && hit.clip.mediaType !== "audio") {
            var res = ctl.extractFrame(hit.clip.path, hit.sourceTime, 720);
            if (res && res.ok && res.imageUrl) previewImageUrl = String(res.imageUrl);
        } else if (hit.clip.thumbnailUrl) {
            previewImageUrl = String(hit.clip.thumbnailUrl);
        }
    }

    function addMediaFile(urlOrPath) {
        if (!ctl) { errorText = qsTr("未检测到 FFmpeg 视频控制器"); return; }
        var info = ctl.probeMedia(String(urlOrPath));
        if (!info.ok) { errorText = info.message || qsTr("无法解析媒体文件"); return; }
        errorText = "";
        mediaPool = mediaPool.concat([info]);
        appendPoolItemToTimeline(info);
        noticeText = qsTr("已导入素材：") + info.name;
    }

    function appendPoolItemToTimeline(info) {
        pushUndoSnapshot();
        if (info.mediaType === "audio") {
            audioClips = audioClips.concat([{
                path: info.path, name: info.name,
                startAt: playheadSec, trimIn: 0, trimOut: info.durationSec,
                duration: info.durationSec, volume: 0.9
            }]);
            return;
        }
        var clip = {
            path: info.path, name: info.name, mediaType: info.mediaType,
            duration: info.durationSec, hasAudio: Boolean(info.hasAudio),
            thumbnailUrl: String(info.thumbnailUrl || ""),
            trimIn: 0, trimOut: info.durationSec, speed: 1.0, reverse: false,
            volume: 1.0, muteAudio: false, voiceClean: false,
            fadeIn: 0.0, fadeOut: 0.0, rotation: 0, flipH: false, flipV: false,
            filter: "none", brightness: 0.0, contrast: 1.0, saturation: 1.0, titleText: ""
        };
        rawClips = rawClips.concat([clip]);
        selectedClipIndex = rawClips.length - 1;
        rebuildTimeline();
    }

    function splitClipAtPlayhead() {
        var hit = Helpers.findClipAtTime(laidClips, playheadSec);
        if (!hit || !hit.clip) return;
        var idx = hit.index;
        var c = rawClips[idx];
        var splitSrc = hit.sourceTime;
        if (splitSrc <= Number(c.trimIn) + 0.12 || splitSrc >= Number(c.trimOut) - 0.12) {
            errorText = qsTr("播放头太靠近片段边缘，无法分割");
            return;
        }
        pushUndoSnapshot();
        var first = Object.assign({}, c, { trimOut: splitSrc });
        var second = Object.assign({}, c, { trimIn: splitSrc });
        var next = rawClips.slice(0, idx).concat([first, second], rawClips.slice(idx + 1));
        rawClips = next;
        selectedClipIndex = idx + 1;
        errorText = "";
        noticeText = qsTr("已在 ") + Helpers.formatTimecode(playheadSec) + qsTr(" 分割片段");
        rebuildTimeline();
    }

    Timer {
        id: playbackTimer
        interval: 200
        repeat: true
        running: root.playing
        onTriggered: {
            if (root.totalDuration <= 0) { root.playing = false; return; }
            var next = root.playheadSec + 0.2;
            if (next >= root.totalDuration) { root.playheadSec = 0; root.playing = false; }
            else root.playheadSec = next;
            root.refreshPreviewFrame();
        }
    }

    Component.onCompleted: if (ctl) envInfo = ctl.environment()
    Connections {
        target: root.ctl
        ignoreUnknownSignals: true
        function onExportProgressChanged() { if (root.ctl) root.exportStatus = root.ctl.exportStatus(); }
        function onExportFinished(res) {
            if (root.ctl) root.exportStatus = root.ctl.exportStatus();
            if (res && res.ok) root.noticeText = qsTr("导出完成：") + res.outputPath + " (" + Math.round((res.fileSize || 0) / 1024) + " KB)";
            else if (res && !res.cancelled) root.errorText = res.message || qsTr("导出失败");
        }
    }

    color: themeColors.bg

    FileDialog {
        id: importDialog
        title: qsTr("导入视频 / 图片 / 音频素材")
        nameFilters: [qsTr("媒体文件 (*.mp4 *.mov *.mkv *.webm *.avi *.png *.jpg *.jpeg *.mp3 *.wav *.m4a *.aac)")]
        onAccepted: root.addMediaFile(selectedFile)
    }

    FileDialog {
        id: exportDialog
        fileMode: FileDialog.SaveFile
        title: qsTr("导出拼接成片")
        nameFilters: root.exportConfig.codec === "vp9" ? ["WebM (*.webm)"] : ["MP4 (*.mp4)", "MOV (*.mov)"]
        onAccepted: {
            if (!root.ctl) return;
            var preset = Helpers.EXPORT_PRESETS[0];
            for (var i = 0; i < Helpers.EXPORT_PRESETS.length; i++) {
                if (Helpers.EXPORT_PRESETS[i].id === root.exportConfig.presetId) { preset = Helpers.EXPORT_PRESETS[i]; break; }
            }
            var res = root.ctl.startExport({
                outputPath: String(selectedFile),
                width: preset.width, height: preset.height, fps: preset.fps,
                codec: root.exportConfig.codec, quality: root.exportConfig.quality,
                clips: root.rawClips, audioClips: root.audioClips
            });
            if (!res.ok) root.errorText = res.message || qsTr("无法启动导出");
            else root.noticeText = qsTr("正在调用 FFmpeg 后台渲染导出…");
        }
    }

    FileDialog {
        id: loadProjDialog
        title: qsTr("打开 Concat 工程 (.mipoconcat)")
        nameFilters: [qsTr("Concat 工程 (*.mipoconcat *.json)"), qsTr("所有文件 (*)")]
        onAccepted: {
            if (!root.ctl || !root.ctl.loadProject) return;
            var res = root.ctl.loadProject(String(selectedFile));
            if (res && res.ok && res.project) {
                root.pushUndoSnapshot();
                root.rawClips = res.project.clips || [];
                root.audioClips = res.project.audioClips || [];
                root.mediaPool = res.project.mediaPool || [];
                root.selectedClipIndex = root.rawClips.length > 0 ? 0 : -1;
                root.rebuildTimeline();
                root.noticeText = qsTr("已打开工程：") + res.path;
            } else root.errorText = (res && res.message) ? res.message : qsTr("加载工程失败");
        }
    }

    FileDialog {
        id: saveProjDialog
        fileMode: FileDialog.SaveFile
        defaultSuffix: "mipoconcat"
        title: qsTr("保存 Concat 工程")
        nameFilters: [qsTr("Concat 工程 (*.mipoconcat *.json)")]
        onAccepted: {
            if (!root.ctl || !root.ctl.saveProject) return;
            var res = root.ctl.saveProject(String(selectedFile), { clips: root.rawClips, audioClips: root.audioClips, mediaPool: root.mediaPool, exportConfig: root.exportConfig });
            if (res && res.ok) root.noticeText = qsTr("已保存工程：") + res.path;
            else root.errorText = (res && res.message) ? res.message : qsTr("保存工程失败");
        }
    }

    Shortcut { sequence: "Ctrl+Z"; onActivated: root.undo() }
    Shortcut { sequence: "Ctrl+Shift+Z"; onActivated: root.redo() }
    Shortcut { sequence: "Ctrl+B"; onActivated: root.splitClipAtPlayhead() }

    ColumnLayout {
        anchors.fill: parent; anchors.margins: 12; spacing: 10

        // 顶部工作栏
        Rectangle {
            Layout.fillWidth: true; implicitHeight: 48; radius: 12
            color: root.themeColors.card; border.width: 1; border.color: root.themeColors.border
            RowLayout {
                anchors.fill: parent; anchors.leftMargin: 12; anchors.rightMargin: 12; spacing: 8
                Rectangle {
                    radius: 7; color: root.themeColors.accentSoft; border.width: 1; border.color: root.themeColors.accent
                    Layout.preferredHeight: 28; Layout.preferredWidth: brandLbl.implicitWidth + 18
                    Label { id: brandLbl; anchors.centerIn: parent; text: "Concat"; color: root.themeColors.accentHover; font.pixelSize: 12; font.bold: true }
                }
                ConcatButton { themeColors: root.themeColors; variant: "primary"; text: qsTr("+ 导入素材"); onClicked: importDialog.open() }
                ConcatButton { themeColors: root.themeColors; compact: true; text: qsTr("打开工程"); onClicked: loadProjDialog.open() }
                ConcatButton { themeColors: root.themeColors; compact: true; text: qsTr("保存工程"); enabled: root.rawClips.length > 0; onClicked: saveProjDialog.open() }
                ConcatButton { themeColors: root.themeColors; compact: true; text: qsTr("撤销"); enabled: root.undoStack.length > 0; onClicked: root.undo() }
                ConcatButton { themeColors: root.themeColors; compact: true; text: qsTr("重做"); enabled: root.redoStack.length > 0; onClicked: root.redo() }
                ConcatButton { themeColors: root.themeColors; text: qsTr("切换导出面板"); onClicked: root.inspectorTab = 1 }
                Rectangle {
                    radius: 6; color: root.envInfo.ffmpegAvailable ? root.themeColors.successSoft : root.themeColors.dangerSoft
                    Layout.preferredHeight: 26; Layout.preferredWidth: ffLbl.implicitWidth + 14
                    Label {
                        id: ffLbl; anchors.centerIn: parent
                        text: root.envInfo.ffmpegAvailable ? qsTr("FFmpeg 就绪") : (Qt.platform.os === "windows" ? qsTr("未检测到 FFmpeg (winget install Gyan.FFmpeg)") : (Qt.platform.os === "osx" ? qsTr("未检测到 FFmpeg (brew install ffmpeg)") : qsTr("未检测到 FFmpeg (apt install ffmpeg)")))
                        color: root.envInfo.ffmpegAvailable ? root.themeColors.success : root.themeColors.danger; font.pixelSize: 11
                    }
                }
                Item { Layout.fillWidth: true }
                ConcatButton {
                    themeColors: root.themeColors; variant: "primary"
                    text: root.exportStatus.exporting ? (qsTr("导出中 ") + Number(root.exportStatus.progress || 0).toFixed(0) + "%") : qsTr("导出视频")
                    enabled: root.rawClips.length > 0 && !root.exportStatus.exporting
                    onClicked: { root.inspectorTab = 1; exportDialog.open(); }
                }
            }
        }

        Rectangle {
            visible: root.errorText !== "" || root.noticeText !== ""
            Layout.fillWidth: true; implicitHeight: 30; radius: 8
            color: root.errorText !== "" ? root.themeColors.dangerSoft : root.themeColors.accentSoft
            Label {
                anchors.verticalCenter: parent.verticalCenter; anchors.left: parent.left; anchors.leftMargin: 12
                text: root.errorText !== "" ? root.errorText : root.noticeText
                color: root.errorText !== "" ? root.themeColors.danger : root.themeColors.text; font.pixelSize: 12
            }
        }

        // 中间三栏：素材池 | 监视器预览 | 属性/导出检查器
        SplitView {
            Layout.fillWidth: true; Layout.fillHeight: true; orientation: Qt.Horizontal

            Rectangle {
                SplitView.preferredWidth: 260; SplitView.minimumWidth: 210
                color: root.themeColors.card; border.width: 1; border.color: root.themeColors.border; radius: 12
                ColumnLayout {
                    anchors.fill: parent; anchors.margins: 10; spacing: 8
                    RowLayout {
                        Layout.fillWidth: true
                        Label { text: qsTr("媒体素材池 (") + root.mediaPool.length + ")"; color: root.themeColors.text; font.pixelSize: 13; font.bold: true; Layout.fillWidth: true }
                        ConcatButton { themeColors: root.themeColors; compact: true; text: "+"; onClicked: importDialog.open() }
                    }
                    ListView {
                        Layout.fillWidth: true; Layout.fillHeight: true; clip: true; spacing: 6
                        model: root.mediaPool
                        delegate: Rectangle {
                            id: poolRow
                            required property var modelData
                            width: ListView.view.width; height: 58; radius: 8
                            color: root.themeColors.cardAlt; border.width: 1; border.color: root.themeColors.border
                            RowLayout {
                                anchors.fill: parent; anchors.margins: 6; spacing: 8
                                Image {
                                    visible: Boolean(poolRow.modelData.thumbnailUrl)
                                    source: String(poolRow.modelData.thumbnailUrl || "")
                                    Layout.preferredWidth: 56; Layout.fillHeight: true; fillMode: Image.PreserveAspectCrop
                                }
                                ColumnLayout {
                                    Layout.fillWidth: true; spacing: 2
                                    Label { text: String(poolRow.modelData.name || ""); color: root.themeColors.text; font.pixelSize: 11; font.bold: true; elide: Text.ElideRight; Layout.fillWidth: true }
                                    Label { text: String(poolRow.modelData.mediaType || "") + " · " + Helpers.formatTimecode(poolRow.modelData.durationSec); color: root.themeColors.muted; font.pixelSize: 10 }
                                }
                                ConcatButton { themeColors: root.themeColors; compact: true; text: qsTr("+轨"); onClicked: root.appendPoolItemToTimeline(poolRow.modelData) }
                            }
                        }
                    }
                }
            }

            Rectangle {
                SplitView.fillWidth: true; SplitView.minimumWidth: 360
                color: root.themeColors.card; border.width: 1; border.color: root.themeColors.border; radius: 12
                ColumnLayout {
                    anchors.fill: parent; anchors.margins: 10; spacing: 8
                    Rectangle {
                        Layout.fillWidth: true; Layout.fillHeight: true; radius: 8; color: "#000000"; clip: true
                        Image {
                            anchors.fill: parent; anchors.margins: 8
                            source: root.previewImageUrl
                            fillMode: Image.PreserveAspectFit; asynchronous: true; cache: false
                        }
                        Label {
                            visible: root.previewImageUrl === ""
                            anchors.centerIn: parent
                            text: qsTr("导入视频/图片并拖放至时间轴后，在此实时预览画面帧与字幕")
                            color: "#94a3b8"; font.pixelSize: 12
                        }
                        Rectangle {
                            visible: root.previewTitleText !== ""
                            anchors.horizontalCenter: parent.horizontalCenter
                            anchors.bottom: parent.bottom; anchors.bottomMargin: 24
                            color: "#8c000000"; radius: 6
                            width: titlePreviewLbl.implicitWidth + 24; height: titlePreviewLbl.implicitHeight + 12
                            Label { id: titlePreviewLbl; anchors.centerIn: parent; text: root.previewTitleText; color: "#ffffff"; font.pixelSize: 16; font.bold: true }
                        }
                    }
                    RowLayout {
                        Layout.fillWidth: true; spacing: 8
                        ConcatButton { themeColors: root.themeColors; compact: true; text: root.playing ? qsTr("⏸ 暂停") : qsTr("▶ 预览播放"); enabled: root.totalDuration > 0; onClicked: root.playing = !root.playing }
                        ConcatButton { themeColors: root.themeColors; compact: true; text: "◀ -0.5s"; enabled: root.totalDuration > 0; onClicked: { root.playing = false; root.playheadSec = Math.max(0, root.playheadSec - 0.5); root.refreshPreviewFrame(); } }
                        ConcatButton { themeColors: root.themeColors; compact: true; text: "+0.5s ▶"; enabled: root.totalDuration > 0; onClicked: { root.playing = false; root.playheadSec = Math.min(root.totalDuration, root.playheadSec + 0.5); root.refreshPreviewFrame(); } }
                        ConcatButton { themeColors: root.themeColors; compact: true; text: qsTr("回到开头"); enabled: root.totalDuration > 0; onClicked: { root.playing = false; root.playheadSec = 0; root.refreshPreviewFrame(); } }
                        Label { text: Helpers.formatTimecode(root.playheadSec) + " / " + Helpers.formatTimecode(root.totalDuration); color: root.themeColors.text; font.family: "Menlo, Consolas, monospace"; font.pixelSize: 12 }
                        Item { Layout.fillWidth: true }
                    }
                }
            }

            ConcatInspector {
                SplitView.preferredWidth: 310; SplitView.minimumWidth: 260
                themeColors: root.themeColors
                activeTab: root.inspectorTab
                selectedIndex: root.selectedClipIndex
                selectedClip: (root.selectedClipIndex >= 0 && root.selectedClipIndex < root.rawClips.length) ? root.rawClips[root.selectedClipIndex] : null
                exportConfig: root.exportConfig
                exportStatus: root.exportStatus
                onUpdateClipField: function(idx, field, val) {
                    if (idx < 0 || idx >= root.rawClips.length) return;
                    var copy = root.rawClips.slice();
                    var item = Object.assign({}, copy[idx]);
                    item[field] = val;
                    copy[idx] = item;
                    root.rawClips = copy;
                    root.rebuildTimeline();
                }
                onUpdateExportField: function(field, val) {
                    var copy = Object.assign({}, root.exportConfig);
                    copy[field] = val;
                    root.exportConfig = copy;
                }
                onRequestExport: exportDialog.open()
                onCancelExport: if (root.ctl) root.ctl.cancelExport()
            }
        }

        // 底部多轨时间轴
        ConcatTimeline {
            Layout.fillWidth: true; Layout.preferredHeight: 244
            themeColors: root.themeColors
            videoClips: root.laidClips
            audioClips: root.audioClips
            totalDuration: root.totalDuration
            playheadSec: root.playheadSec
            selectedClipIndex: root.selectedClipIndex
            onSelectClip: function(idx) { root.selectedClipIndex = idx; root.inspectorTab = 0; }
            onSeekRequested: function(sec) { root.playheadSec = sec; root.refreshPreviewFrame(); }
            onSplitAtPlayhead: root.splitClipAtPlayhead()
            onDuplicateSelectedClip: root.duplicateSelectedClip()
            onRemoveSelectedClip: {
                if (root.selectedClipIndex < 0) return;
                root.pushUndoSnapshot();
                root.rawClips = root.rawClips.slice(0, root.selectedClipIndex).concat(root.rawClips.slice(root.selectedClipIndex + 1));
                root.rebuildTimeline();
            }
            onMoveClip: function(idx, delta) {
                var target = idx + delta;
                if (target < 0 || target >= root.rawClips.length) return;
                root.pushUndoSnapshot();
                var copy = root.rawClips.slice();
                var tmp = copy[idx]; copy[idx] = copy[target]; copy[target] = tmp;
                root.rawClips = copy;
                root.selectedClipIndex = target;
                root.rebuildTimeline();
            }
            onRemoveAudioClip: function(idx) {
                root.pushUndoSnapshot();
                root.audioClips = root.audioClips.slice(0, idx).concat(root.audioClips.slice(idx + 1));
            }
        }
    }
}
