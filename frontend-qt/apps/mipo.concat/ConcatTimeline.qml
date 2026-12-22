import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "ConcatHelpers.js" as Helpers

Rectangle {
    id: tlRoot
    required property var themeColors
    property var videoClips: []
    property var audioClips: []
    property double totalDuration: 0
    property double playheadSec: 0
    property int selectedClipIndex: -1
    property double pixelsPerSecond: 44

    signal selectClip(int index)
    signal seekRequested(double sec)
    signal splitAtPlayhead()
    signal duplicateSelectedClip()
    signal removeSelectedClip()
    signal moveClip(int index, int delta)
    signal removeAudioClip(int index)

    color: themeColors.card
    border.width: 1
    border.color: themeColors.border
    radius: 12

    readonly property double canvasWidth: Math.max(760, Math.max(12, totalDuration + 4) * pixelsPerSecond)

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 10
        spacing: 8

        RowLayout {
            Layout.fillWidth: true
            spacing: 8
            Label { text: qsTr("多轨时间轴"); color: tlRoot.themeColors.text; font.pixelSize: 13; font.bold: true }
            Label {
                text: Helpers.formatTimecode(tlRoot.playheadSec) + " / " + Helpers.formatTimecode(tlRoot.totalDuration)
                color: tlRoot.themeColors.accentHover
                font.family: "Menlo, Consolas, monospace"
                font.pixelSize: 12
                font.bold: true
            }
            Item { Layout.fillWidth: true }
            ConcatButton { themeColors: tlRoot.themeColors; compact: true; text: qsTr("✂ 分割 (Split)"); enabled: tlRoot.videoClips.length > 0; onClicked: tlRoot.splitAtPlayhead() }
            ConcatButton { themeColors: tlRoot.themeColors; compact: true; text: qsTr("复制"); enabled: tlRoot.selectedClipIndex >= 0; onClicked: tlRoot.duplicateSelectedClip() }
            ConcatButton { themeColors: tlRoot.themeColors; compact: true; text: qsTr("← 左移"); enabled: tlRoot.selectedClipIndex > 0; onClicked: tlRoot.moveClip(tlRoot.selectedClipIndex, -1) }
            ConcatButton { themeColors: tlRoot.themeColors; compact: true; text: qsTr("右移 →"); enabled: tlRoot.selectedClipIndex >= 0 && tlRoot.selectedClipIndex < tlRoot.videoClips.length - 1; onClicked: tlRoot.moveClip(tlRoot.selectedClipIndex, 1) }
            ConcatButton { themeColors: tlRoot.themeColors; compact: true; variant: "danger"; text: qsTr("删除片段"); enabled: tlRoot.selectedClipIndex >= 0; onClicked: tlRoot.removeSelectedClip() }
            Label { text: qsTr("缩放"); color: tlRoot.themeColors.muted; font.pixelSize: 11 }
            Slider {
                Layout.preferredWidth: 90
                from: 20; to: 110; value: tlRoot.pixelsPerSecond
                onMoved: tlRoot.pixelsPerSecond = value
            }
        }

        ScrollView {
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true

            Item {
                id: trackStage
                width: tlRoot.canvasWidth + 96
                height: 196

                // 左侧轨道头
                ColumnLayout {
                    width: 88
                    height: parent.height
                    spacing: 6
                    Item { Layout.fillWidth: true; Layout.preferredHeight: 24 }
                    Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 34; radius: 6; color: tlRoot.themeColors.cardAlt; Label { anchors.centerIn: parent; text: qsTr("T1 标题字幕"); color: tlRoot.themeColors.muted; font.pixelSize: 10; font.bold: true } }
                    Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 68; radius: 6; color: tlRoot.themeColors.cardAlt; Label { anchors.centerIn: parent; text: qsTr("V1 主视频"); color: tlRoot.themeColors.text; font.pixelSize: 11; font.bold: true } }
                    Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 44; radius: 6; color: tlRoot.themeColors.cardAlt; Label { anchors.centerIn: parent; text: qsTr("A1 音轨"); color: tlRoot.themeColors.muted; font.pixelSize: 10; font.bold: true } }
                }

                // 右侧时间轴画布
                Item {
                    id: lanesArea
                    x: 96
                    width: tlRoot.canvasWidth
                    height: parent.height

                    // 时间刻度尺 + 点击定位播放头
                    Rectangle {
                        width: parent.width
                        height: 24
                        color: tlRoot.themeColors.cardAlt
                        radius: 4

                        Repeater {
                            model: Math.ceil(tlRoot.canvasWidth / Math.max(20, tlRoot.pixelsPerSecond))
                            delegate: Item {
                                required property int index
                                x: index * tlRoot.pixelsPerSecond
                                height: 24
                                Rectangle { width: 1; height: index % 5 === 0 ? 12 : 6; anchors.bottom: parent.bottom; color: tlRoot.themeColors.borderStrong }
                                Label { visible: index % 2 === 0; x: 3; y: 2; text: index + "s"; color: tlRoot.themeColors.muted; font.pixelSize: 10 }
                            }
                        }

                        MouseArea {
                            anchors.fill: parent
                            cursorShape: Qt.PointingHandCursor
                            onPressed: function(m) { tlRoot.seekRequested(Math.max(0, Math.min(tlRoot.totalDuration, m.x / tlRoot.pixelsPerSecond))); }
                            onPositionChanged: function(m) { if (pressed) tlRoot.seekRequested(Math.max(0, Math.min(tlRoot.totalDuration, m.x / tlRoot.pixelsPerSecond))); }
                        }
                    }

                    // T1 字幕与标题层
                    Rectangle {
                        y: 30; width: parent.width; height: 34; radius: 6
                        color: tlRoot.themeColors.bg
                        Repeater {
                            model: tlRoot.videoClips
                            delegate: Rectangle {
                                id: titleSeg
                                required property var modelData
                                required property int index
                                visible: Boolean(titleSeg.modelData.titleText && String(titleSeg.modelData.titleText).length > 0)
                                x: Number(titleSeg.modelData.startAt || 0) * tlRoot.pixelsPerSecond
                                y: 3
                                width: Math.max(28, Number(titleSeg.modelData.spanSec || 1) * tlRoot.pixelsPerSecond - 2)
                                height: 28
                                radius: 5
                                color: tlRoot.themeColors.warningSoft
                                border.width: 1
                                border.color: tlRoot.themeColors.warning
                                Label {
                                    anchors.fill: parent; anchors.leftMargin: 6; anchors.rightMargin: 6
                                    verticalAlignment: Text.AlignVCenter; elide: Text.ElideRight
                                    text: "T: " + String(titleSeg.modelData.titleText || "")
                                    color: tlRoot.themeColors.text; font.pixelSize: 11
                                }
                                MouseArea { anchors.fill: parent; onClicked: tlRoot.selectClip(titleSeg.index) }
                            }
                        }
                    }

                    // V1 视频/图片主轨道
                    Rectangle {
                        y: 70; width: parent.width; height: 68; radius: 6
                        color: tlRoot.themeColors.bg
                        Label {
                            visible: tlRoot.videoClips.length === 0
                            anchors.centerIn: parent
                            text: qsTr("从左侧媒体池点击「+ 添加到时间轴」即可开始剪辑")
                            color: tlRoot.themeColors.muted; font.pixelSize: 12
                        }
                        Repeater {
                            model: tlRoot.videoClips
                            delegate: Rectangle {
                                id: vSeg
                                required property var modelData
                                required property int index
                                readonly property bool isSel: tlRoot.selectedClipIndex === vSeg.index
                                x: Number(vSeg.modelData.startAt || 0) * tlRoot.pixelsPerSecond
                                y: 4
                                width: Math.max(42, Number(vSeg.modelData.spanSec || 1) * tlRoot.pixelsPerSecond - 2)
                                height: 60
                                radius: 7
                                color: isSel ? tlRoot.themeColors.accentSoft : tlRoot.themeColors.cardAlt
                                border.width: isSel ? 2 : 1
                                border.color: isSel ? tlRoot.themeColors.accent : tlRoot.themeColors.borderStrong
                                clip: true

                                RowLayout {
                                    anchors.fill: parent; anchors.margins: 5; spacing: 6
                                    Image {
                                        visible: Boolean(vSeg.modelData.thumbnailUrl)
                                        source: String(vSeg.modelData.thumbnailUrl || "")
                                        Layout.preferredWidth: 48; Layout.fillHeight: true
                                        fillMode: Image.PreserveAspectCrop; asynchronous: true
                                    }
                                    ColumnLayout {
                                        Layout.fillWidth: true; spacing: 2
                                        Label {
                                            text: String(vSeg.modelData.name || "Clip")
                                            color: tlRoot.themeColors.text; font.pixelSize: 11; font.bold: true
                                            elide: Text.ElideRight; Layout.fillWidth: true
                                        }
                                        Label {
                                            text: Helpers.formatTimecode(vSeg.modelData.spanSec)
                                                + (Math.abs(Number(vSeg.modelData.speed || 1) - 1) > 0.01 ? (" · " + Number(vSeg.modelData.speed).toFixed(2) + "x") : "")
                                                + (vSeg.modelData.filter && vSeg.modelData.filter !== "none" ? (" · " + vSeg.modelData.filter) : "")
                                            color: tlRoot.themeColors.muted; font.pixelSize: 10
                                            elide: Text.ElideRight; Layout.fillWidth: true
                                        }
                                    }
                                }

                                MouseArea {
                                    anchors.fill: parent
                                    cursorShape: Qt.PointingHandCursor
                                    onClicked: {
                                        tlRoot.selectClip(vSeg.index);
                                        tlRoot.seekRequested(Number(vSeg.modelData.startAt || 0));
                                    }
                                }
                            }
                        }
                    }

                    // A1 独立音频轨
                    Rectangle {
                        y: 144; width: parent.width; height: 44; radius: 6
                        color: tlRoot.themeColors.bg
                        Repeater {
                            model: tlRoot.audioClips
                            delegate: Rectangle {
                                id: aSeg
                                required property var modelData
                                required property int index
                                x: Number(aSeg.modelData.startAt || 0) * tlRoot.pixelsPerSecond
                                y: 4
                                width: Math.max(54, Number(aSeg.modelData.duration || 3) * tlRoot.pixelsPerSecond - 2)
                                height: 36; radius: 6
                                color: tlRoot.themeColors.successSoft
                                border.width: 1; border.color: tlRoot.themeColors.success
                                RowLayout {
                                    anchors.fill: parent; anchors.leftMargin: 8; anchors.rightMargin: 6
                                    Label { text: "♪ " + String(aSeg.modelData.name || qsTr("音频")); color: tlRoot.themeColors.text; font.pixelSize: 11; elide: Text.ElideRight; Layout.fillWidth: true }
                                    ConcatButton { themeColors: tlRoot.themeColors; compact: true; text: "×"; onClicked: tlRoot.removeAudioClip(aSeg.index) }
                                }
                            }
                        }
                    }

                    // 全局红线播放头
                    Rectangle {
                        x: Math.max(0, tlRoot.playheadSec * tlRoot.pixelsPerSecond)
                        y: 0; width: 2; height: parent.height
                        color: "#ef4444"; z: 10
                        Rectangle { x: -5; y: 0; width: 12; height: 12; radius: 3; color: "#ef4444" }
                    }
                }
            }
        }
    }
}
