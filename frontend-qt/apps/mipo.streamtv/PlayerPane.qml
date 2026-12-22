import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Dialogs 6.8
import QtQuick.Layouts 6.8
import "StreamTvHelpers.js" as Helpers

Rectangle {
    id: pane
    required property var rootWin
    required property var colors

    property bool sidebarCollapsed: false
    property bool danmuPopoverOpen: false
    property string danmuDraft: ""
    property string selectedColor: "#FFFFFF"
    property var webViewItem: null
    property bool webViewSupported: false

    color: "#06080F"

    function syncWebViewUrl() {
        if (!webViewItem) return;
        var u = String(rootWin.playerUrl || "");
        if (u.length > 0) {
            webViewItem.url = u;
        }
    }

    function ensurePlayerWebView() {
        if (webViewItem) return;
        if (typeof nativeWebViewAvailable !== "undefined" && nativeWebViewAvailable) {
            try {
                var ncomp = Qt.createQmlObject(
                    'import QtQuick 6.8; import MipoNativeWebView 1.0; Component { NativeWebView { anchors.fill: parent } }',
                    stageArea,
                    "StreamTvNativeWebView"
                );
                if (ncomp) {
                    webViewItem = ncomp.createObject(stageArea);
                    webViewSupported = Boolean(webViewItem);
                    syncWebViewUrl();
                    return;
                }
            } catch (err) {
                console.warn("StreamTV NativeWebView unavailable:", err);
            }
        }
        try {
            var qcomp = Qt.createQmlObject(
                'import QtQuick 6.8; import QtWebView; Component { WebView { anchors.fill: parent } }',
                stageArea,
                "StreamTvQtWebView"
            );
            if (qcomp) {
                webViewItem = qcomp.createObject(stageArea);
                webViewSupported = Boolean(webViewItem);
                syncWebViewUrl();
                return;
            }
        } catch (err2) {
            console.warn("StreamTV QtWebView unavailable:", err2);
        }
        webViewSupported = false;
    }

    onVisibleChanged: {
        if (webViewItem) webViewItem.visible = pane.visible && String(rootWin.activeStreamUrl || "").length > 0;
    }

    Connections {
        target: rootWin
        function onPlayerUrlChanged() { pane.syncWebViewUrl(); }
        function onActiveStreamUrlChanged() {
            if (String(rootWin.activeStreamUrl || "").length > 0) {
                pane.ensurePlayerWebView();
                if (pane.webViewItem) {
                    pane.webViewItem.visible = pane.visible;
                    pane.syncWebViewUrl();
                }
            } else if (pane.webViewItem) {
                pane.webViewItem.visible = false;
            }
        }
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        // Clean Top Bar
        Rectangle {
            Layout.fillWidth: true
            height: 48
            color: colors.card
            border.width: 1
            border.color: colors.border

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 12
                anchors.rightMargin: 12
                spacing: 8

                Button {
                    text: pane.sidebarCollapsed ? qsTr("展开片库") : qsTr("收起片库")
                    onClicked: pane.sidebarCollapsed = !pane.sidebarCollapsed
                }

                Text {
                    Layout.fillWidth: true
                    text: String(rootWin.activeTitle || qsTr("准备就绪 · 选择节目即可开始观看"))
                    color: colors.text
                    font.pixelSize: 14
                    font.weight: Font.DemiBold
                    elide: Text.ElideRight
                }

                Button {
                    visible: String(rootWin.currentItemId || "").length > 0
                    text: Helpers.isFavorited(rootWin.favorites, rootWin.currentItemId) ? qsTr("★ 已收藏") : qsTr("☆ 收藏")
                    onClicked: rootWin.toggleFavorite(rootWin.currentItemId)
                }

                Button {
                    visible: String(rootWin.activeStreamUrl || "").indexOf("http") === 0
                    text: rootWin.useStreamProxy ? qsTr("代理防跨域: 开") : qsTr("直连播放")
                    onClicked: rootWin.setProxyMode(!rootWin.useStreamProxy)
                }

                Button {
                    visible: String(rootWin.activeStreamUrl || "").length > 0
                    text: qsTr("系统播放器打开")
                    onClicked: rootWin.openExternalPlayer(rootWin.activeStreamUrl)
                }

                Button {
                    text: rootWin.lanRunning ? qsTr("📱 推屏已开启") : qsTr("📱 手机推屏")
                    onClicked: rootWin.lanDialogOpen = true
                }
            }
        }

        // Clean Multi-Line Alt-URL Route Switcher Strip (only shown when > 1 route)
        Rectangle {
            visible: rootWin.activeAltUrls && rootWin.activeAltUrls.length > 1
            Layout.fillWidth: true
            height: 36
            color: colors.cardAlt
            border.width: 1
            border.color: colors.border

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 12
                anchors.rightMargin: 12
                spacing: 8
                Text {
                    text: qsTr("切换线路：")
                    color: colors.muted
                    font.pixelSize: 11
                }
                Flickable {
                    Layout.fillWidth: true
                    implicitHeight: 26
                    contentWidth: altRow.implicitWidth
                    clip: true
                    Row {
                        id: altRow
                        spacing: 6
                        Repeater {
                            model: rootWin.activeAltUrls
                            delegate: Rectangle {
                                required property string modelData
                                required property int index
                                readonly property bool selected: String(rootWin.activeStreamUrl || "") === modelData
                                height: 24
                                width: altLbl.implicitWidth + 16
                                radius: 12
                                color: selected ? colors.accentSoft : colors.card
                                border.width: 1
                                border.color: selected ? colors.accent : colors.border
                                Text {
                                    id: altLbl
                                    anchors.centerIn: parent
                                    text: qsTr("线路 ") + String(index + 1)
                                    color: selected ? colors.accent : colors.text
                                    font.pixelSize: 11
                                }
                                MouseArea {
                                    anchors.fill: parent
                                    cursorShape: Qt.PointingHandCursor
                                    onClicked: rootWin.playStreamUrl(modelData, rootWin.activeTitle, rootWin.currentItemId, rootWin.activeAltUrls)
                                }
                            }
                        }
                    }
                }
            }
        }

        // Main Theater Stage
        Item {
            id: stageArea
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true

            // Empty Welcome State when no stream is selected
            ColumnLayout {
                anchors.centerIn: parent
                width: Math.min(parent.width - 48, 460)
                visible: String(rootWin.activeStreamUrl || "").length === 0
                spacing: 14

                Rectangle {
                    Layout.alignment: Qt.AlignHCenter
                    width: 64
                    height: 64
                    radius: 20
                    color: colors.accentSoft
                    border.width: 1
                    border.color: colors.accent
                    Text {
                        anchors.centerIn: parent
                        text: "▶"
                        color: colors.accent
                        font.pixelSize: 26
                    }
                }

                Text {
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    text: qsTr("私享星幕影院，一切从简")
                    color: "#F8FAFC"
                    font.pixelSize: 20
                    font.weight: Font.Bold
                }

                Text {
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.WordWrap
                    text: qsTr("从左侧添加你自己的直播源、影单配置或本地视频文件夹，点选即可流畅播放。")
                    color: "#94A3B8"
                    font.pixelSize: 13
                }

                RowLayout {
                    Layout.alignment: Qt.AlignHCenter
                    spacing: 10
                    Button {
                        text: qsTr("+ 添加视频源")
                        onClicked: rootWin.openAddSourcePrompt("m3u")
                    }
                    Button {
                        text: qsTr("打开本地视频文件夹")
                        onClicked: rootWin.openAddSourcePrompt("local_dir")
                    }
                    Button {
                        text: qsTr("打开单个视频文件")
                        onClicked: rootWin.openLocalVideoPrompt()
                    }
                }
            }

            // Fallback Card if WebView component isn't available on this machine
            ColumnLayout {
                anchors.centerIn: parent
                width: Math.min(parent.width - 48, 440)
                visible: String(rootWin.activeStreamUrl || "").length > 0 && !pane.webViewSupported
                spacing: 12
                Text {
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    text: String(rootWin.activeTitle || "")
                    color: "#F8FAFC"
                    font.pixelSize: 18
                    font.weight: Font.Bold
                }
                Text {
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.WordWrap
                    text: qsTr("当前环境未启用内嵌播放视图，你可以直接使用系统播放器一键观看。")
                    color: "#94A3B8"
                    font.pixelSize: 13
                }
                Button {
                    Layout.alignment: Qt.AlignHCenter
                    text: qsTr("立即用系统播放器打开")
                    onClicked: rootWin.openExternalPlayer(rootWin.activeStreamUrl)
                }
            }
        }

        // Clean Bottom Danmu Control Strip
        Rectangle {
            Layout.fillWidth: true
            height: 52
            color: colors.card
            border.width: 1
            border.color: colors.border

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 12
                anchors.rightMargin: 12
                spacing: 8

                CheckBox {
                    text: qsTr("弹幕")
                    checked: Boolean(rootWin.danmuSettings.enabled !== false)
                    onToggled: rootWin.updateDanmuSetting({ enabled: checked })
                }

                TextField {
                    Layout.fillWidth: true
                    placeholderText: qsTr("发一条实时弹幕...")
                    text: pane.danmuDraft
                    onTextChanged: pane.danmuDraft = text
                    onAccepted: {
                        if (pane.danmuDraft.trim().length > 0) {
                            rootWin.sendDanmu(pane.danmuDraft.trim(), pane.selectedColor);
                            pane.danmuDraft = "";
                        }
                    }
                }

                Button {
                    text: qsTr("发送")
                    enabled: pane.danmuDraft.trim().length > 0
                    onClicked: {
                        rootWin.sendDanmu(pane.danmuDraft.trim(), pane.selectedColor);
                        pane.danmuDraft = "";
                    }
                }

                Button {
                    text: qsTr("弹幕调节")
                    onClicked: pane.danmuPopoverOpen = !pane.danmuPopoverOpen
                }
            }
        }
    }

    // Popover for calm, non-cluttered Danmu settings
    Rectangle {
        visible: pane.danmuPopoverOpen
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        anchors.rightMargin: 16
        anchors.bottomMargin: 60
        width: 300
        implicitHeight: popCol.implicitHeight + 24
        radius: 12
        color: colors.card
        border.width: 1
        border.color: colors.border
        z: 40

        ColumnLayout {
            id: popCol
            anchors.fill: parent
            anchors.margins: 12
            spacing: 10

            RowLayout {
                Layout.fillWidth: true
                Text { text: qsTr("弹幕样式与调节"); color: colors.text; font.pixelSize: 14; font.weight: Font.Bold; Layout.fillWidth: true }
                Button { text: "×"; onClicked: pane.danmuPopoverOpen = false }
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                Text { text: qsTr("色彩风格："); color: colors.text; font.pixelSize: 12 }
                ComboBox {
                    Layout.fillWidth: true
                    model: [
                        { val: "original", label: qsTr("原色") },
                        { val: "rainbow", label: qsTr("炫彩渐变") },
                        { val: "white", label: qsTr("纯净白") }
                    ]
                    textRole: "label"
                    valueRole: "val"
                    currentIndex: rootWin.danmuSettings.colorMode === "rainbow" ? 1 : (rootWin.danmuSettings.colorMode === "white" ? 2 : 0)
                    onActivated: rootWin.updateDanmuSetting({ colorMode: currentValue })
                }
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                Text { text: qsTr("显示区域："); color: colors.text; font.pixelSize: 12 }
                ComboBox {
                    Layout.fillWidth: true
                    model: [
                        { val: 0.25, label: qsTr("顶部 1/4") },
                        { val: 0.50, label: qsTr("半屏 1/2") },
                        { val: 0.75, label: qsTr("大屏 3/4") },
                        { val: 1.0, label: qsTr("全屏弹幕") }
                    ]
                    textRole: "label"
                    valueRole: "val"
                    currentIndex: {
                        var a = Number(rootWin.danmuSettings.displayArea || 0.75);
                        if (a <= 0.3) return 0;
                        if (a <= 0.55) return 1;
                        if (a <= 0.85) return 2;
                        return 3;
                    }
                    onActivated: rootWin.updateDanmuSetting({ displayArea: currentValue })
                }
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                Text { text: qsTr("字号大小："); color: colors.text; font.pixelSize: 12 }
                Slider {
                    Layout.fillWidth: true
                    from: 14
                    to: 36
                    stepSize: 2
                    value: Number(rootWin.danmuSettings.fontSize || 22)
                    onMoved: rootWin.updateDanmuSetting({ fontSize: Math.round(value) })
                }
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                Text { text: qsTr("透明度："); color: colors.text; font.pixelSize: 12 }
                Slider {
                    Layout.fillWidth: true
                    from: 0.2
                    to: 1.0
                    stepSize: 0.1
                    value: Number(rootWin.danmuSettings.opacity || 0.88)
                    onMoved: rootWin.updateDanmuSetting({ opacity: Number(value.toFixed(1)) })
                }
            }

            Button {
                Layout.fillWidth: true
                text: qsTr("导入本地弹幕文件 (.xml / .json)")
                onClicked: danmuFileDialog.open()
            }
        }
    }

    FileDialog {
        id: danmuFileDialog
        title: qsTr("选择弹幕文件 (.xml / .json)")
        nameFilters: [qsTr("弹幕文件 (*.xml *.json)"), qsTr("所有文件 (*)")]
        onAccepted: {
            var raw = String(selectedFile || "").replace(/^file:\/\//, "");
            if (Qt.platform.os === "windows" && /^\/[A-Za-z]:/.test(raw)) raw = raw.substring(1);
            rootWin.loadDanmuFile(decodeURIComponent(raw));
        }
    }
}
