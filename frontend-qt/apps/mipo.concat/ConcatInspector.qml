import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "ConcatHelpers.js" as Helpers

Rectangle {
    id: inspRoot
    required property var themeColors
    property var selectedClip: null
    property int selectedIndex: -1
    property int activeTab: 0 // 0=Clip Inspector, 1=Export Settings
    property var exportConfig: ({ presetId: "1080p", codec: "h264", quality: "high" })
    property var exportStatus: ({ exporting: false, progress: 0, error: "" })

    signal updateClipField(int index, string field, var value)
    signal updateExportField(string field, var value)
    signal requestExport()
    signal cancelExport()

    color: themeColors.card
    border.width: 1
    border.color: themeColors.border
    radius: 12

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 12
        spacing: 10

        RowLayout {
            spacing: 6
            ConcatButton { themeColors: inspRoot.themeColors; compact: true; text: qsTr("片段属性"); activeState: inspRoot.activeTab === 0; onClicked: inspRoot.activeTab = 0 }
            ConcatButton { themeColors: inspRoot.themeColors; compact: true; text: qsTr("渲染导出"); activeState: inspRoot.activeTab === 1; onClicked: inspRoot.activeTab = 1 }
        }

        ScrollView {
            visible: inspRoot.activeTab === 0
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true

            ColumnLayout {
                width: Math.max(240, inspRoot.width - 28)
                spacing: 10

                Label {
                    visible: !inspRoot.selectedClip
                    text: qsTr("在下方时间轴点选任意视频或图片片段即可调节裁剪、倍速、调色、转场、音轨及标题叠加")
                    color: inspRoot.themeColors.muted; font.pixelSize: 12; wrapMode: Text.Wrap; Layout.fillWidth: true
                }

                ColumnLayout {
                    visible: Boolean(inspRoot.selectedClip)
                    Layout.fillWidth: true
                    spacing: 9

                    Label { text: inspRoot.selectedClip ? String(inspRoot.selectedClip.name || "") : ""; color: inspRoot.themeColors.text; font.pixelSize: 13; font.bold: true; elide: Text.ElideRight; Layout.fillWidth: true }

                    RowLayout {
                        Layout.fillWidth: true; spacing: 8
                        Label { text: qsTr("入点(s)"); color: inspRoot.themeColors.muted; font.pixelSize: 11 }
                        TextField {
                            Layout.fillWidth: true; implicitHeight: 28
                            text: inspRoot.selectedClip ? Number(inspRoot.selectedClip.trimIn || 0).toFixed(2) : "0"
                            color: inspRoot.themeColors.text
                            background: Rectangle { color: inspRoot.themeColors.cardAlt; border.width: 1; border.color: inspRoot.themeColors.border; radius: 6 }
                            onEditingFinished: inspRoot.updateClipField(inspRoot.selectedIndex, "trimIn", Math.max(0, parseFloat(text) || 0))
                        }
                        Label { text: qsTr("出点(s)"); color: inspRoot.themeColors.muted; font.pixelSize: 11 }
                        TextField {
                            Layout.fillWidth: true; implicitHeight: 28
                            text: inspRoot.selectedClip ? Number(inspRoot.selectedClip.trimOut || 3).toFixed(2) : "3"
                            color: inspRoot.themeColors.text
                            background: Rectangle { color: inspRoot.themeColors.cardAlt; border.width: 1; border.color: inspRoot.themeColors.border; radius: 6 }
                            onEditingFinished: inspRoot.updateClipField(inspRoot.selectedIndex, "trimOut", Math.max(0.2, parseFloat(text) || 3))
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        Label { text: qsTr("倍速 (") + (inspRoot.selectedClip ? Number(inspRoot.selectedClip.speed || 1).toFixed(2) : "1.00") + "x)"; color: inspRoot.themeColors.muted; font.pixelSize: 11; Layout.fillWidth: true }
                        CheckBox {
                            id: revChk; text: qsTr("倒放")
                            checked: Boolean(inspRoot.selectedClip && inspRoot.selectedClip.reverse)
                            onToggled: inspRoot.updateClipField(inspRoot.selectedIndex, "reverse", checked)
                            contentItem: Label { leftPadding: revChk.indicator.width + 6; text: revChk.text; color: inspRoot.themeColors.text; font.pixelSize: 12; verticalAlignment: Text.AlignVCenter }
                        }
                    }
                    Slider {
                        Layout.fillWidth: true; from: 0.25; to: 4.0; stepSize: 0.25
                        value: inspRoot.selectedClip ? Number(inspRoot.selectedClip.speed || 1.0) : 1.0
                        onMoved: inspRoot.updateClipField(inspRoot.selectedIndex, "speed", value)
                    }

                    Label { text: qsTr("画面滤镜"); color: inspRoot.themeColors.muted; font.pixelSize: 11; font.bold: true }
                    Flow {
                        Layout.fillWidth: true; spacing: 6
                        Repeater {
                            model: {
                                var _lang = typeof localeManager !== "undefined" ? localeManager.language : "";
                                return Helpers.filterPresets(_lang);
                            }
                            delegate: ConcatButton {
                                required property var modelData
                                themeColors: inspRoot.themeColors; compact: true
                                text: modelData.label
                                activeState: Boolean(inspRoot.selectedClip && (inspRoot.selectedClip.filter || "none") === modelData.id)
                                onClicked: inspRoot.updateClipField(inspRoot.selectedIndex, "filter", modelData.id)
                            }
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true; spacing: 6
                        ConcatButton { themeColors: inspRoot.themeColors; compact: true; text: qsTr("旋转90°"); onClicked: inspRoot.updateClipField(inspRoot.selectedIndex, "rotation", ((Number(inspRoot.selectedClip.rotation || 0) + 90) % 360)) }
                        ConcatButton { themeColors: inspRoot.themeColors; compact: true; text: qsTr("水平翻转"); activeState: Boolean(inspRoot.selectedClip && inspRoot.selectedClip.flipH); onClicked: inspRoot.updateClipField(inspRoot.selectedIndex, "flipH", !Boolean(inspRoot.selectedClip.flipH)) }
                        ConcatButton { themeColors: inspRoot.themeColors; compact: true; text: qsTr("垂直翻转"); activeState: Boolean(inspRoot.selectedClip && inspRoot.selectedClip.flipV); onClicked: inspRoot.updateClipField(inspRoot.selectedIndex, "flipV", !Boolean(inspRoot.selectedClip.flipV)) }
                    }

                    RowLayout {
                        Layout.fillWidth: true; spacing: 8
                        Label { text: qsTr("淡入(s)"); color: inspRoot.themeColors.muted; font.pixelSize: 11 }
                        TextField {
                            Layout.fillWidth: true; implicitHeight: 28
                            text: inspRoot.selectedClip ? Number(inspRoot.selectedClip.fadeIn || 0).toFixed(1) : "0.0"
                            color: inspRoot.themeColors.text
                            background: Rectangle { color: inspRoot.themeColors.cardAlt; border.width: 1; border.color: inspRoot.themeColors.border; radius: 6 }
                            onEditingFinished: inspRoot.updateClipField(inspRoot.selectedIndex, "fadeIn", Math.max(0, Math.min(3, parseFloat(text) || 0)))
                        }
                        Label { text: qsTr("淡出(s)"); color: inspRoot.themeColors.muted; font.pixelSize: 11 }
                        TextField {
                            Layout.fillWidth: true; implicitHeight: 28
                            text: inspRoot.selectedClip ? Number(inspRoot.selectedClip.fadeOut || 0).toFixed(1) : "0.0"
                            color: inspRoot.themeColors.text
                            background: Rectangle { color: inspRoot.themeColors.cardAlt; border.width: 1; border.color: inspRoot.themeColors.border; radius: 6 }
                            onEditingFinished: inspRoot.updateClipField(inspRoot.selectedIndex, "fadeOut", Math.max(0, Math.min(3, parseFloat(text) || 0)))
                        }
                    }

                    Label { text: qsTr("标题 / 字幕文字叠加"); color: inspRoot.themeColors.muted; font.pixelSize: 11; font.bold: true }
                    TextField {
                        Layout.fillWidth: true; implicitHeight: 30
                        placeholderText: qsTr("输入在该片段底部显示的字幕/标题…")
                        text: inspRoot.selectedClip ? String(inspRoot.selectedClip.titleText || "") : ""
                        color: inspRoot.themeColors.text
                        background: Rectangle { color: inspRoot.themeColors.cardAlt; border.width: 1; border.color: inspRoot.themeColors.border; radius: 6 }
                        onTextEdited: inspRoot.updateClipField(inspRoot.selectedIndex, "titleText", text)
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        CheckBox {
                            id: muteChk; text: qsTr("静音原声")
                            checked: Boolean(inspRoot.selectedClip && inspRoot.selectedClip.muteAudio)
                            onToggled: inspRoot.updateClipField(inspRoot.selectedIndex, "muteAudio", checked)
                            contentItem: Label { leftPadding: muteChk.indicator.width + 6; text: muteChk.text; color: inspRoot.themeColors.text; font.pixelSize: 12; verticalAlignment: Text.AlignVCenter }
                        }
                        CheckBox {
                            id: cleanChk; text: qsTr("一键人声降噪")
                            checked: Boolean(inspRoot.selectedClip && inspRoot.selectedClip.voiceClean)
                            onToggled: inspRoot.updateClipField(inspRoot.selectedIndex, "voiceClean", checked)
                            contentItem: Label { leftPadding: cleanChk.indicator.width + 6; text: cleanChk.text; color: inspRoot.themeColors.text; font.pixelSize: 12; verticalAlignment: Text.AlignVCenter }
                        }
                    }
                }
            }
        }

        ColumnLayout {
            visible: inspRoot.activeTab === 1
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 10

            Label { text: qsTr("分辨率与画幅预设"); color: inspRoot.themeColors.muted; font.pixelSize: 11; font.bold: true }
            Repeater {
                model: {
                    var _lang = typeof localeManager !== "undefined" ? localeManager.language : "";
                    return Helpers.exportPresets(_lang);
                }
                delegate: ConcatButton {
                    required property var modelData
                    themeColors: inspRoot.themeColors
                    Layout.fillWidth: true
                    text: modelData.label
                    activeState: inspRoot.exportConfig.presetId === modelData.id
                    onClicked: inspRoot.updateExportField("presetId", modelData.id)
                }
            }

            Label { text: qsTr("视频编码格式"); color: inspRoot.themeColors.muted; font.pixelSize: 11; font.bold: true }
            RowLayout {
                spacing: 6
                ConcatButton { themeColors: inspRoot.themeColors; compact: true; text: "H.264 (MP4)"; activeState: inspRoot.exportConfig.codec === "h264"; onClicked: inspRoot.updateExportField("codec", "h264") }
                ConcatButton { themeColors: inspRoot.themeColors; compact: true; text: "HEVC (H.265)"; activeState: inspRoot.exportConfig.codec === "hevc"; onClicked: inspRoot.updateExportField("codec", "hevc") }
                ConcatButton { themeColors: inspRoot.themeColors; compact: true; text: "VP9 (WebM)"; activeState: inspRoot.exportConfig.codec === "vp9"; onClicked: inspRoot.updateExportField("codec", "vp9") }
            }

            Label { text: qsTr("画质档位"); color: inspRoot.themeColors.muted; font.pixelSize: 11; font.bold: true }
            RowLayout {
                spacing: 6
                ConcatButton { themeColors: inspRoot.themeColors; compact: true; text: qsTr("高质量"); activeState: inspRoot.exportConfig.quality === "high"; onClicked: inspRoot.updateExportField("quality", "high") }
                ConcatButton { themeColors: inspRoot.themeColors; compact: true; text: qsTr("标准"); activeState: inspRoot.exportConfig.quality === "medium"; onClicked: inspRoot.updateExportField("quality", "medium") }
                ConcatButton { themeColors: inspRoot.themeColors; compact: true; text: qsTr("快速"); activeState: inspRoot.exportConfig.quality === "fast"; onClicked: inspRoot.updateExportField("quality", "fast") }
            }

            ProgressBar {
                visible: inspRoot.exportStatus.exporting || Number(inspRoot.exportStatus.progress || 0) > 0
                Layout.fillWidth: true
                from: 0; to: 100
                value: Number(inspRoot.exportStatus.progress || 0)
            }
            Label {
                visible: inspRoot.exportStatus.exporting
                text: qsTr("FFmpeg 正在渲染：") + Number(inspRoot.exportStatus.progress || 0).toFixed(1) + "%"
                color: inspRoot.themeColors.accentHover; font.pixelSize: 12
            }

            RowLayout {
                Layout.fillWidth: true; spacing: 8
                ConcatButton {
                    themeColors: inspRoot.themeColors
                    variant: "primary"
                    Layout.fillWidth: true
                    text: inspRoot.exportStatus.exporting ? qsTr("渲染中…") : qsTr("选择路径并导出成片")
                    enabled: !inspRoot.exportStatus.exporting
                    onClicked: inspRoot.requestExport()
                }
                ConcatButton {
                    visible: inspRoot.exportStatus.exporting
                    themeColors: inspRoot.themeColors
                    variant: "danger"
                    text: qsTr("取消")
                    onClicked: inspRoot.cancelExport()
                }
            }
            Item { Layout.fillHeight: true }
        }
    }
}
