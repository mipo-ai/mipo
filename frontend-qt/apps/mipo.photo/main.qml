import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Dialogs 6.8
import "PhotoProcessor.js" as PhotoProcessor

Rectangle {
    id: root
    property var appManifest: ({})
    signal notifyRequested(string message)

    readonly property bool isDark: typeof themeManager !== "undefined" ? themeManager.dark : false
    readonly property var tc: typeof themeManager !== "undefined" && themeManager.colors ? themeManager.colors : ({})
    readonly property color cCanvas: tc.canvas || (isDark ? "#070B16" : "#F3F6FC")
    readonly property color cPanel: tc.surface || (isDark ? "#0E1529" : "#FFFFFF")
    readonly property color cPanelAlt: tc.surfaceRaised || (isDark ? "#131C35" : "#F7F9FE")
    readonly property color cBorder: tc.border || (isDark ? "#202C4D" : "#DDE4F2")
    readonly property color cText: tc.text || (isDark ? "#F3F6FE" : "#0F172A")
    readonly property color cMuted: tc.muted || (isDark ? "#8A99BC" : "#61708F")
    readonly property color cAccent: tc.accent || (isDark ? "#6382FF" : "#3D5AF1")
    readonly property color cAccentBg: tc.accentSurface || (isDark ? "#141D3D" : "#EDF1FF")
    readonly property color cDanger: tc.danger || (isDark ? "#E86A7D" : "#C83E52")

    color: cCanvas

    property string toolMode: "view" // view | crop | brush | eyedropper
    property string loadedImageUrl: ""
    property bool hasExternalImage: false
    property int sourceW: 900
    property int sourceH: 600
    property real cropX: 0.0
    property real cropY: 0.0
    property real cropW: 1.0
    property real cropH: 1.0
    property int rotSteps: 0
    property bool flipH: false
    property bool flipV: false

    property int adjBrightness: 0
    property int adjContrast: 0
    property int adjSaturation: 0
    property int adjWarmth: 0
    property string filterPreset: "none"

    property bool removeBgEnabled: false
    property int removeBgR: 255
    property int removeBgG: 255
    property int removeBgB: 255
    property int removeBgTolerance: 36

    property color brushColor: "#ef4444"
    property int brushSize: 4
    property var strokes: []
    property bool watermarkEnabled: false
    property string watermarkText: "MIPO Studio"
    property color watermarkColor: "#ffffff"
    property int watermarkSize: 28
    property real watermarkX: 0.06
    property real watermarkY: 0.88

    property bool cropDragging: false
    property real cropSelX: 0.1
    property real cropSelY: 0.1
    property real cropSelW: 0.8
    property real cropSelH: 0.8

    property var undoStack: []
    property var redoStack: []
    property bool comparingOriginal: false
    property string statusNote: qsTr("就绪 · 可打开本地图片或使用示例图像体验调色、去背景、裁剪与标注")

    readonly property int displayW: {
        var cw = Math.max(80, Math.round(sourceW * cropW));
        var ch = Math.max(80, Math.round(sourceH * cropH));
        var raw = (rotSteps % 2 === 1) ? ch : cw;
        return Math.min(960, Math.max(240, raw));
    }
    readonly property int displayH: {
        var cw = Math.max(80, Math.round(sourceW * cropW));
        var ch = Math.max(80, Math.round(sourceH * cropH));
        var rawW = (rotSteps % 2 === 1) ? ch : cw;
        var rawH = (rotSteps % 2 === 1) ? cw : ch;
        var scale = Math.min(1.0, 960.0 / Math.max(1, rawW));
        return Math.max(180, Math.round(rawH * scale));
    }

    function repaintCanvas() { photoCanvas.requestPaint(); }

    function snapshotState() {
        return {
            cropX: cropX, cropY: cropY, cropW: cropW, cropH: cropH,
            rotSteps: rotSteps, flipH: flipH, flipV: flipV,
            adjBrightness: adjBrightness, adjContrast: adjContrast,
            adjSaturation: adjSaturation, adjWarmth: adjWarmth,
            filterPreset: filterPreset,
            removeBgEnabled: removeBgEnabled,
            removeBgR: removeBgR, removeBgG: removeBgG, removeBgB: removeBgB,
            removeBgTolerance: removeBgTolerance,
            strokes: JSON.parse(JSON.stringify(strokes)),
            watermarkEnabled: watermarkEnabled,
            watermarkText: watermarkText,
            watermarkColor: String(watermarkColor),
            watermarkSize: watermarkSize,
            watermarkX: watermarkX,
            watermarkY: watermarkY
        };
    }

    function restoreSnapshot(s) {
        cropX = s.cropX; cropY = s.cropY; cropW = s.cropW; cropH = s.cropH;
        rotSteps = s.rotSteps; flipH = s.flipH; flipV = s.flipV;
        adjBrightness = s.adjBrightness; adjContrast = s.adjContrast;
        adjSaturation = s.adjSaturation; adjWarmth = s.adjWarmth;
        filterPreset = s.filterPreset;
        removeBgEnabled = s.removeBgEnabled;
        removeBgR = s.removeBgR; removeBgG = s.removeBgG; removeBgB = s.removeBgB;
        removeBgTolerance = s.removeBgTolerance;
        strokes = JSON.parse(JSON.stringify(s.strokes || []));
        watermarkEnabled = s.watermarkEnabled; watermarkText = s.watermarkText;
        watermarkColor = s.watermarkColor; watermarkSize = s.watermarkSize;
        watermarkX = s.watermarkX; watermarkY = s.watermarkY;
        photoCanvas.requestPaint();
    }

    function pushHistory() {
        var nextUndo = undoStack.slice(-24);
        nextUndo.push(snapshotState());
        undoStack = nextUndo;
        redoStack = [];
    }

    function undo() {
        if (undoStack.length === 0) return;
        redoStack = redoStack.concat([snapshotState()]);
        var prev = undoStack[undoStack.length - 1];
        undoStack = undoStack.slice(0, undoStack.length - 1);
        restoreSnapshot(prev);
    }

    function redo() {
        if (redoStack.length === 0) return;
        undoStack = undoStack.concat([snapshotState()]);
        var nxt = redoStack[redoStack.length - 1];
        redoStack = redoStack.slice(0, redoStack.length - 1);
        restoreSnapshot(nxt);
    }

    function resetAllEdits() {
        pushHistory();
        cropX = 0; cropY = 0; cropW = 1; cropH = 1;
        rotSteps = 0; flipH = false; flipV = false;
        adjBrightness = 0; adjContrast = 0; adjSaturation = 0; adjWarmth = 0;
        filterPreset = "none";
        removeBgEnabled = false;
        strokes = [];
        watermarkEnabled = false;
        toolMode = "view";
        photoCanvas.requestPaint();
        statusNote = qsTr("已还原所有编辑参数");
    }

    function applyCrop() {
        if (cropSelW < 0.05 || cropSelH < 0.05) return;
        pushHistory();
        var nx = cropX + cropSelX * cropW;
        var ny = cropY + cropSelY * cropH;
        var nw = cropW * cropSelW;
        var nh = cropH * cropSelH;
        cropX = Math.max(0, Math.min(0.95, nx));
        cropY = Math.max(0, Math.min(0.95, ny));
        cropW = Math.max(0.05, Math.min(1.0 - cropX, nw));
        cropH = Math.max(0.05, Math.min(1.0 - cropY, nh));
        cropSelX = 0.1; cropSelY = 0.1; cropSelW = 0.8; cropSelH = 0.8;
        toolMode = "view";
        photoCanvas.requestPaint();
        statusNote = qsTr("已应用区域裁剪");
    }

    FileDialog {
        id: openPhotoDialog
        title: qsTr("打开本地图片")
        nameFilters: [qsTr("图片文件 (*.png *.jpg *.jpeg *.webp *.bmp)"), qsTr("所有文件 (*)")]
        onAccepted: {
            var url = selectedFile.toString();
            root.loadedImageUrl = url; root.hasExternalImage = true;
            root.undoStack = []; root.redoStack = [];
            root.cropX = 0; root.cropY = 0; root.cropW = 1; root.cropH = 1;
            root.rotSteps = 0; root.flipH = false; root.flipV = false; root.strokes = [];
            photoCanvas.unloadImage(url);
            photoCanvas.loadImage(url);
            root.statusNote = qsTr("正在加载图片…");
        }
    }

    FileDialog {
        id: exportImageDialog
        title: qsTr("导出编辑后的图片 (PNG / JPG)")
        fileMode: FileDialog.SaveFile
        defaultSuffix: "png"
        nameFilters: [qsTr("PNG 透明支持 (*.png)"), qsTr("JPEG 图片 (*.jpg *.jpeg)")]
        onAccepted: {
            if (typeof appRegistry === "undefined") return;
            var localPath = appRegistry.urlToLocalPath(selectedFile.toString());
            if (!localPath) return;
            var ok = photoCanvas.save(localPath);
            root.statusNote = ok ? (qsTr("已导出图片：") + localPath) : qsTr("图片导出失败");
            root.notifyRequested(root.statusNote);
        }
    }

    Image {
        id: probeImage
        visible: false
        source: root.hasExternalImage ? root.loadedImageUrl : ""
        onStatusChanged: {
            if (status === Image.Ready && implicitWidth > 0 && implicitHeight > 0) {
                root.sourceW = implicitWidth; root.sourceH = implicitHeight;
                photoCanvas.requestPaint();
                root.statusNote = qsTr("已打开图片（") + implicitWidth + " × " + implicitHeight + "）";
            }
        }
    }

    Component.onCompleted: {
        if (typeof appRegistry !== "undefined" && appRegistry && typeof appRegistry.registerQmlActionApp === "function") {
            appRegistry.registerQmlActionApp("mipo.photo");
        }
    }
    Component.onDestruction: {
        if (typeof appRegistry !== "undefined" && appRegistry && typeof appRegistry.unregisterQmlActionApp === "function") {
            appRegistry.unregisterQmlActionApp("mipo.photo");
        }
    }

    Connections {
        target: typeof appRegistry !== "undefined" ? appRegistry : null
        function onQmlAppActionRequested(requestId, appId, action, argumentsMap) {
            if (appId !== "mipo.photo") return;
            var args = argumentsMap || ({});
            try {
                if (action === "photo.get_image_info") {
                    appRegistry.replyQmlAppAction(requestId, true, {
                        ok: true,
                        sourceW: root.sourceW, sourceH: root.sourceH,
                        displayW: root.displayW, displayH: root.displayH,
                        loadedImageUrl: root.loadedImageUrl,
                        hasExternalImage: root.hasExternalImage,
                        cropX: root.cropX, cropY: root.cropY, cropW: root.cropW, cropH: root.cropH,
                        rotSteps: root.rotSteps, flipH: root.flipH, flipV: root.flipV,
                        adjBrightness: root.adjBrightness, adjContrast: root.adjContrast,
                        adjSaturation: root.adjSaturation, adjWarmth: root.adjWarmth,
                        filterPreset: root.filterPreset,
                        removeBgEnabled: root.removeBgEnabled,
                        watermarkEnabled: root.watermarkEnabled,
                        watermarkText: root.watermarkText
                    }, "");
                } else if (action === "photo.open_image") {
                    var p = String(args.path || args.file || args.url || "").trim();
                    if (!p) { appRegistry.replyQmlAppAction(requestId, false, ({}), "Missing image path"); return; }
                    var url = p.indexOf("file://") === 0 ? p : ("file://" + (p.charAt(0) === "/" ? "" : "/") + p);
                    root.loadedImageUrl = url; root.hasExternalImage = true;
                    root.undoStack = []; root.redoStack = [];
                    root.cropX = 0; root.cropY = 0; root.cropW = 1; root.cropH = 1;
                    root.rotSteps = 0; root.flipH = false; root.flipV = false; root.strokes = [];
                    photoCanvas.unloadImage(url);
                    photoCanvas.loadImage(url);
                    appRegistry.replyQmlAppAction(requestId, true, { ok: true, url: url }, "");
                } else if (action === "photo.crop_transform") {
                    root.pushHistory();
                    if (args.cropX !== undefined) root.cropX = Math.max(0, Math.min(0.95, Number(args.cropX)));
                    if (args.cropY !== undefined) root.cropY = Math.max(0, Math.min(0.95, Number(args.cropY)));
                    if (args.cropW !== undefined) root.cropW = Math.max(0.05, Math.min(1.0 - root.cropX, Number(args.cropW)));
                    if (args.cropH !== undefined) root.cropH = Math.max(0.05, Math.min(1.0 - root.cropY, Number(args.cropH)));
                    if (args.rotSteps !== undefined) root.rotSteps = ((Number(args.rotSteps) % 4) + 4) % 4;
                    else if (args.rotate !== undefined) root.rotSteps = (root.rotSteps + Math.round(Number(args.rotate) / 90) + 4) % 4;
                    if (args.flipH !== undefined) root.flipH = Boolean(args.flipH);
                    if (args.flipV !== undefined) root.flipV = Boolean(args.flipV);
                    root.repaintCanvas();
                    appRegistry.replyQmlAppAction(requestId, true, {
                        ok: true, cropX: root.cropX, cropY: root.cropY, cropW: root.cropW, cropH: root.cropH,
                        rotSteps: root.rotSteps, flipH: root.flipH, flipV: root.flipV
                    }, "");
                } else if (action === "photo.adjust_tone_filter") {
                    root.pushHistory();
                    if (args.brightness !== undefined) root.adjBrightness = Math.max(-100, Math.min(100, Number(args.brightness)));
                    if (args.contrast !== undefined) root.adjContrast = Math.max(-100, Math.min(100, Number(args.contrast)));
                    if (args.saturation !== undefined) root.adjSaturation = Math.max(-100, Math.min(100, Number(args.saturation)));
                    if (args.warmth !== undefined) root.adjWarmth = Math.max(-100, Math.min(100, Number(args.warmth)));
                    if (args.filter !== undefined || args.filterPreset !== undefined) root.filterPreset = String(args.filter !== undefined ? args.filter : args.filterPreset);
                    if (args.removeBg !== undefined) root.removeBgEnabled = Boolean(args.removeBg);
                    if (args.tolerance !== undefined) root.removeBgTolerance = Math.max(0, Math.min(200, Number(args.tolerance)));
                    root.repaintCanvas();
                    appRegistry.replyQmlAppAction(requestId, true, {
                        ok: true, adjBrightness: root.adjBrightness, adjContrast: root.adjContrast,
                        adjSaturation: root.adjSaturation, adjWarmth: root.adjWarmth,
                        filterPreset: root.filterPreset, removeBgEnabled: root.removeBgEnabled
                    }, "");
                } else if (action === "photo.add_overlay_export") {
                    root.pushHistory();
                    if (args.watermarkText !== undefined) { root.watermarkText = String(args.watermarkText); root.watermarkEnabled = root.watermarkText.length > 0; }
                    if (args.watermarkEnabled !== undefined) root.watermarkEnabled = Boolean(args.watermarkEnabled);
                    if (args.watermarkColor !== undefined) root.watermarkColor = String(args.watermarkColor);
                    if (args.watermarkSize !== undefined) root.watermarkSize = Math.max(10, Math.min(120, Number(args.watermarkSize)));
                    root.repaintCanvas();
                    var outPath = String(args.path || "").trim();
                    if (outPath) {
                        var saved = photoCanvas.save(outPath);
                        appRegistry.replyQmlAppAction(requestId, saved, { ok: saved, path: outPath }, saved ? "" : "Image save failed");
                    } else {
                        appRegistry.replyQmlAppAction(requestId, true, { ok: true, watermarkEnabled: root.watermarkEnabled, watermarkText: root.watermarkText }, "");
                    }
                } else {
                    appRegistry.replyQmlAppAction(requestId, false, ({}), "Unknown photo action: " + action);
                }
            } catch (err) {
                appRegistry.replyQmlAppAction(requestId, false, ({}), String(err && err.message ? err.message : err));
            }
        }
    }

    Shortcut { sequence: "Ctrl+Z"; onActivated: root.undo() }
    Shortcut { sequence: "Ctrl+Shift+Z"; onActivated: root.redo() }
    Shortcut { sequence: "Ctrl+Y"; onActivated: root.redo() }
    Shortcut { sequence: "Ctrl+O"; onActivated: openPhotoDialog.open() }
    Shortcut { sequence: "Ctrl+S"; onActivated: exportImageDialog.open() }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        // Top Toolbar
        Rectangle {
            Layout.fillWidth: true; Layout.preferredHeight: 50; color: root.cPanel
            Rectangle { anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom; height: 1; color: root.cBorder }

            Flickable {
                anchors.fill: parent; anchors.leftMargin: 12; anchors.rightMargin: 12
                contentWidth: Math.max(width, photoToolbarRow.implicitWidth); contentHeight: height
                clip: true; boundsBehavior: Flickable.StopAtBounds; flickableDirection: Flickable.HorizontalFlick

                RowLayout {
                    id: photoToolbarRow
                    width: Math.max(parent.width, implicitWidth); height: parent.height; spacing: 6

                    PhotoButton { text: qsTr("打开图片"); variant: "primary"; onClicked: openPhotoDialog.open() }
                    PhotoButton {
                        text: qsTr("示例图")
                        onClicked: {
                            root.hasExternalImage = false; root.loadedImageUrl = "";
                            root.sourceW = 840; root.sourceH = 560;
                            root.resetAllEdits();
                            root.statusNote = qsTr("已切换为内置高清示例画面");
                        }
                    }

                    Rectangle { Layout.preferredWidth: 1; Layout.preferredHeight: 22; color: root.cBorder }

                    PhotoButton { text: root.toolMode === "crop" ? qsTr("裁剪中") : qsTr("裁剪"); checkable: true; checked: root.toolMode === "crop"; onClicked: root.toolMode = (root.toolMode === "crop" ? "view" : "crop") }
                    PhotoButton { visible: root.toolMode === "crop"; text: qsTr("应用裁剪"); variant: "primary"; onClicked: root.applyCrop() }
                    PhotoButton { text: qsTr("左转90°"); onClicked: { root.pushHistory(); root.rotSteps = (root.rotSteps + 3) % 4; photoCanvas.requestPaint(); } }
                    PhotoButton { text: qsTr("右转90°"); onClicked: { root.pushHistory(); root.rotSteps = (root.rotSteps + 1) % 4; photoCanvas.requestPaint(); } }
                    PhotoButton { text: qsTr("水平翻转"); onClicked: { root.pushHistory(); root.flipH = !root.flipH; photoCanvas.requestPaint(); } }
                    PhotoButton { text: qsTr("垂直翻转"); onClicked: { root.pushHistory(); root.flipV = !root.flipV; photoCanvas.requestPaint(); } }
                    PhotoButton { text: qsTr("画笔"); checkable: true; checked: root.toolMode === "brush"; onClicked: root.toolMode = (root.toolMode === "brush" ? "view" : "brush") }
                    PhotoButton { text: qsTr("对比原图"); checkable: true; checked: root.comparingOriginal; onToggled: { root.comparingOriginal = checked; photoCanvas.requestPaint(); } }

                    Rectangle { Layout.preferredWidth: 1; Layout.preferredHeight: 22; color: root.cBorder }

                    PhotoButton { text: qsTr("撤销"); enabled: root.undoStack.length > 0; onClicked: root.undo() }
                    PhotoButton { text: qsTr("重做"); enabled: root.redoStack.length > 0; onClicked: root.redo() }
                    PhotoButton { text: qsTr("重置"); onClicked: root.resetAllEdits() }

                    Item { Layout.fillWidth: true }

                    PhotoButton { text: qsTr("导出 PNG / JPG"); variant: "primary"; onClicked: exportImageDialog.open() }
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 0

            // Center Preview Viewport
            Rectangle {
                Layout.fillWidth: true; Layout.fillHeight: true; color: root.cCanvas; clip: true

                Item {
                    id: stageWrapper
                    anchors.fill: parent; anchors.bottomMargin: 32

                    Item {
                        id: photoStage
                        readonly property real fitScale: Math.min((parent.width - 48) / Math.max(1, root.displayW), (parent.height - 48) / Math.max(1, root.displayH), 1.0)
                        width: Math.max(160, Math.round(root.displayW * fitScale))
                        height: Math.max(120, Math.round(root.displayH * fitScale))
                        anchors.centerIn: parent

                        Canvas {
                            anchors.fill: parent
                            onWidthChanged: requestPaint()
                            onHeightChanged: requestPaint()
                            onPaint: {
                                var ctx = getContext("2d");
                                ctx.reset();
                                var sq = 12;
                                for (var y = 0; y < height; y += sq) {
                                    for (var x = 0; x < width; x += sq) {
                                        ctx.fillStyle = (((Math.floor(x / sq) + Math.floor(y / sq)) % 2) === 0) ? "#e2e8f0" : "#cbd5e1";
                                        ctx.fillRect(x, y, sq, sq);
                                    }
                                }
                            }
                        }

                        Canvas {
                            id: photoCanvas
                            width: root.displayW; height: root.displayH
                            scale: Math.min(photoStage.width / Math.max(1, width), photoStage.height / Math.max(1, height))
                            anchors.centerIn: parent

                            onImageLoaded: { root.statusNote = qsTr("图片已加载"); requestPaint(); }

                            onPaint: {
                                var ctx = getContext("2d");
                                ctx.clearRect(0, 0, width, height);

                                ctx.save();
                                ctx.translate(width / 2, height / 2);
                                ctx.rotate(root.rotSteps * Math.PI / 2);
                                ctx.scale(root.flipH ? -1 : 1, root.flipV ? -1 : 1);

                                var drawW = (root.rotSteps % 2 === 1) ? height : width;
                                var drawH = (root.rotSteps % 2 === 1) ? width : height;

                                if (root.hasExternalImage && isImageLoaded(root.loadedImageUrl)) {
                                    var sx = Math.round(root.cropX * root.sourceW);
                                    var sy = Math.round(root.cropY * root.sourceH);
                                    var sw = Math.max(1, Math.round(root.cropW * root.sourceW));
                                    var sh = Math.max(1, Math.round(root.cropH * root.sourceH));
                                    ctx.drawImage(root.loadedImageUrl, sx, sy, sw, sh, -drawW / 2, -drawH / 2, drawW, drawH);
                                } else {
                                    ctx.save();
                                    ctx.translate(-drawW / 2, -drawH / 2);
                                    PhotoProcessor.drawDemoSubject(ctx, drawW, drawH);
                                    ctx.restore();
                                }
                                ctx.restore();

                                var needPixels = !root.comparingOriginal && (root.adjBrightness !== 0 || root.adjContrast !== 0 ||
                                                 root.adjSaturation !== 0 || root.adjWarmth !== 0 ||
                                                 root.filterPreset !== "none" || root.removeBgEnabled);
                                if (needPixels && width > 0 && height > 0) {
                                    PhotoProcessor.applyPixelEffects(ctx, width, height, {
                                        adjBrightness: root.adjBrightness, adjContrast: root.adjContrast,
                                        adjSaturation: root.adjSaturation, adjWarmth: root.adjWarmth,
                                        filterPreset: root.filterPreset, removeBgEnabled: root.removeBgEnabled,
                                        removeBgR: root.removeBgR, removeBgG: root.removeBgG, removeBgB: root.removeBgB,
                                        removeBgTolerance: root.removeBgTolerance
                                    });
                                }

                                PhotoProcessor.paintOverlays(
                                    ctx, width, height, root.strokes,
                                    root.watermarkEnabled, root.watermarkText,
                                    root.watermarkColor, root.watermarkSize,
                                    root.watermarkX, root.watermarkY
                                );
                            }
                        }

                        MouseArea {
                            anchors.fill: parent
                            cursorShape: root.toolMode === "view" ? Qt.ArrowCursor : Qt.CrossCursor
                            property real dragStartX: 0; property real dragStartY: 0

                            onPressed: function(mouse) {
                                var nx = Math.max(0, Math.min(1, mouse.x / Math.max(1, width)));
                                var ny = Math.max(0, Math.min(1, mouse.y / Math.max(1, height)));
                                if (root.toolMode === "eyedropper") {
                                    var ctx = photoCanvas.getContext("2d");
                                    var px = Math.min(photoCanvas.width - 1, Math.max(0, Math.round(nx * photoCanvas.width)));
                                    var py = Math.min(photoCanvas.height - 1, Math.max(0, Math.round(ny * photoCanvas.height)));
                                    var pixel = ctx.getImageData(px, py, 1, 1).data;
                                    root.pushHistory();
                                    root.removeBgR = pixel[0]; root.removeBgG = pixel[1]; root.removeBgB = pixel[2];
                                    root.removeBgEnabled = true; root.toolMode = "view";
                                    photoCanvas.requestPaint();
                                    root.statusNote = qsTr("已吸取并去除背景色 RGB(") + pixel[0] + ", " + pixel[1] + ", " + pixel[2] + ")";
                                } else if (root.toolMode === "crop") {
                                    dragStartX = nx; dragStartY = ny;
                                    root.cropSelX = nx; root.cropSelY = ny;
                                    root.cropSelW = 0.02; root.cropSelH = 0.02;
                                    root.cropDragging = true;
                                } else if (root.toolMode === "brush") {
                                    root.pushHistory();
                                    var copy = root.strokes.slice();
                                    copy.push({color: String(root.brushColor), size: root.brushSize, points: [{x: nx, y: ny}]});
                                    root.strokes = copy;
                                }
                            }

                            onPositionChanged: function(mouse) {
                                var nx = Math.max(0, Math.min(1, mouse.x / Math.max(1, width)));
                                var ny = Math.max(0, Math.min(1, mouse.y / Math.max(1, height)));
                                if (root.toolMode === "crop" && root.cropDragging) {
                                    root.cropSelX = Math.min(dragStartX, nx); root.cropSelY = Math.min(dragStartY, ny);
                                    root.cropSelW = Math.max(0.05, Math.abs(nx - dragStartX));
                                    root.cropSelH = Math.max(0.05, Math.abs(ny - dragStartY));
                                } else if (root.toolMode === "brush" && root.strokes.length > 0 && pressed) {
                                    var copy = root.strokes.slice();
                                    copy[copy.length - 1].points.push({x: nx, y: ny});
                                    root.strokes = copy;
                                    photoCanvas.requestPaint();
                                }
                            }

                            onReleased: { root.cropDragging = false; }
                        }

                        Rectangle {
                            visible: root.toolMode === "crop"
                            x: root.cropSelX * parent.width; y: root.cropSelY * parent.height
                            width: root.cropSelW * parent.width; height: root.cropSelH * parent.height
                            color: Qt.rgba(0.15, 0.39, 0.92, 0.14)
                            border.color: "#2563eb"; border.width: 2
                        }
                    }
                }

                Rectangle {
                    anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom
                    height: 32; color: root.cPanel
                    Rectangle { anchors.left: parent.left; anchors.right: parent.right; anchors.top: parent.top; height: 1; color: root.cBorder }
                    RowLayout {
                        anchors.fill: parent; anchors.leftMargin: 12; anchors.rightMargin: 12
                        Label { text: root.statusNote; color: root.cMuted; font.pixelSize: 11; Layout.fillWidth: true; elide: Text.ElideRight }
                        Label { text: root.displayW + " × " + root.displayH + " px"; color: root.cText; font.pixelSize: 11 }
                    }
                }
            }

            PhotoAdjustPanel {
                Layout.preferredWidth: 296
                Layout.fillHeight: true
                studio: root
            }
        }
    }
}
