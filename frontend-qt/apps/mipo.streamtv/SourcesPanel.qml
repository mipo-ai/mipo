import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Dialogs 6.8
import QtQuick.Layouts 6.8
import "StreamTvHelpers.js" as Helpers

Rectangle {
    id: panel
    required property var rootWin
    required property var colors

    property string sideTab: "channels" // "channels" | "vod" | "favorites" | "history" | "sources"
    property string searchQuery: ""
    property string selectedGroup: "all"
    property string vodSearchQuery: ""
    property string selectedVodApi: rootWin.vodSites.length > 0 ? String(rootWin.vodSites[0].streamUrl || "") : ""
    property bool addSourceOpen: false
    property bool quickPlayOpen: false
    property string quickPlayUrl: ""
    property string quickPlayTitle: ""
    property string draftSourceName: ""
    property string draftSourceKind: "m3u"
    property string draftSourceUri: ""

    color: colors.sidebar
    border.width: 1
    border.color: colors.border

    readonly property var groupsList: Helpers.collectGroups(rootWin.items)
    readonly property var filteredChannels: {
        var list = Helpers.toList(rootWin.items);
        var q = String(searchQuery || "").trim().toLowerCase();
        var grp = String(selectedGroup || "all");
        var out = [];
        for (var i = 0; i < list.length; i++) {
            var it = list[i];
            if (!it) continue;
            if (String(it.kind || "") === "vod_site") continue;
            if (grp !== "all" && String(it.group || "") !== grp) continue;
            if (q.length > 0) {
                var blob = (String(it.title || "") + " " + String(it.group || "")).toLowerCase();
                if (blob.indexOf(q) < 0) continue;
            }
            out.push(it);
        }
        return out;
    }

    function openLocalVideoPicker() {
        localVideoFileDialog.open();
    }

    FolderDialog {
        id: localMediaFolderDialog
        title: qsTr("选择本地视频文件夹")
        onAccepted: {
            var raw = String(selectedFolder || "").replace(/^file:\/\//, "");
            if (Qt.platform.os === "windows" && /^\/[A-Za-z]:/.test(raw)) raw = raw.substring(1);
            panel.draftSourceUri = decodeURIComponent(raw);
            if (!panel.draftSourceName.trim()) {
                var parts = panel.draftSourceUri.split(/[\\/]/);
                panel.draftSourceName = parts[parts.length - 1] || qsTr("本地片库");
            }
        }
    }

    FileDialog {
        id: localVideoFileDialog
        title: qsTr("打开本地视频文件")
        nameFilters: [qsTr("视频文件 (*.mp4 *.mkv *.webm *.mov *.m4v *.m3u8 *.ts *.avi *.flv)"), qsTr("所有文件 (*)")]
        onAccepted: {
            var raw = String(selectedFile || "").replace(/^file:\/\//, "");
            if (Qt.platform.os === "windows" && /^\/[A-Za-z]:/.test(raw)) raw = raw.substring(1);
            rootWin.openLocalVideoFile(decodeURIComponent(raw));
        }
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 12
        spacing: 10

        // Header brand + Add Source
        RowLayout {
            Layout.fillWidth: true
            spacing: 8
            Text {
                text: qsTr("星幕影院")
                color: colors.text
                font.pixelSize: 16
                font.weight: Font.Bold
                Layout.fillWidth: true
            }
            Button {
                text: qsTr("+ 添加源")
                onClicked: {
                    panel.draftSourceName = "";
                    panel.draftSourceUri = "";
                    panel.addSourceOpen = true;
                }
            }
        }

        // Clean Segmented Tabs
        RowLayout {
            Layout.fillWidth: true
            spacing: 4
            Repeater {
                model: [
                    { id: "channels", label: qsTr("频道") },
                    { id: "vod", label: qsTr("点播") },
                    { id: "favorites", label: qsTr("收藏") },
                    { id: "history", label: qsTr("历史") },
                    { id: "sources", label: qsTr("片源") }
                ]
                delegate: Rectangle {
                    required property var modelData
                    Layout.fillWidth: true
                    height: 30
                    radius: 8
                    color: panel.sideTab === modelData.id ? colors.accentSoft : "transparent"
                    border.width: panel.sideTab === modelData.id ? 1 : 0
                    border.color: colors.accent
                    Text {
                        anchors.centerIn: parent
                        text: modelData.label
                        color: panel.sideTab === modelData.id ? colors.accent : colors.muted
                        font.pixelSize: 12
                        font.weight: panel.sideTab === modelData.id ? Font.DemiBold : Font.Normal
                    }
                    MouseArea {
                        anchors.fill: parent
                        cursorShape: Qt.PointingHandCursor
                        onClicked: panel.sideTab = modelData.id
                    }
                }
            }
        }

        // Quick playback strip (local file or direct URL)
        RowLayout {
            visible: panel.sideTab === "channels"
            Layout.fillWidth: true
            spacing: 6
            Button {
                Layout.fillWidth: true
                text: qsTr("打开本地视频")
                onClicked: localVideoFileDialog.open()
            }
            Button {
                Layout.fillWidth: true
                text: qsTr("播放单条链接")
                onClicked: {
                    panel.quickPlayUrl = "";
                    panel.quickPlayTitle = "";
                    panel.quickPlayOpen = true;
                }
            }
        }

        // Multi-route switcher when active config contains TVBox `urls` routes
        RowLayout {
            visible: panel.sideTab === "channels" && rootWin.tvboxRoutes.length > 0
            Layout.fillWidth: true
            spacing: 6
            ComboBox {
                id: routeCombo
                Layout.fillWidth: true
                model: rootWin.tvboxRoutes
                textRole: "title"
                valueRole: "streamUrl"
            }
            Button {
                text: qsTr("加载线路")
                enabled: Boolean(routeCombo.currentValue)
                onClicked: rootWin.loadTvboxRoute(String(routeCombo.currentValue || ""), String(routeCombo.currentText || ""))
            }
        }

        // Search input (for channels)
        TextField {
            visible: panel.sideTab === "channels"
            Layout.fillWidth: true
            placeholderText: qsTr("搜索频道或影片名称...")
            text: panel.searchQuery
            onTextChanged: panel.searchQuery = text
        }

        // Group filter chips (only when more than 1 group exists)
        Flickable {
            visible: panel.sideTab === "channels" && panel.groupsList.length > 1
            Layout.fillWidth: true
            implicitHeight: 30
            contentWidth: grpRow.implicitWidth
            clip: true
            Row {
                id: grpRow
                spacing: 6
                Repeater {
                    model: panel.groupsList
                    delegate: Rectangle {
                        required property string modelData
                        height: 26
                        width: grpLbl.implicitWidth + 18
                        radius: 13
                        color: panel.selectedGroup === modelData ? colors.accentSoft : colors.cardAlt
                        border.width: 1
                        border.color: panel.selectedGroup === modelData ? colors.accent : colors.border
                        Text {
                            id: grpLbl
                            anchors.centerIn: parent
                            text: modelData === "all" ? qsTr("全部") : modelData
                            color: panel.selectedGroup === modelData ? colors.accent : colors.text
                            font.pixelSize: 11
                        }
                        MouseArea {
                            anchors.fill: parent
                            cursorShape: Qt.PointingHandCursor
                            onClicked: panel.selectedGroup = modelData
                        }
                    }
                }
            }
        }

        // Tab 1: Channels & Movies List
        ListView {
            visible: panel.sideTab === "channels"
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            spacing: 6
            model: panel.filteredChannels
            delegate: Rectangle {
                required property var modelData
                width: ListView.view.width
                height: 56
                radius: 10
                readonly property bool isActive: String(rootWin.currentItemId || "") === String(modelData.id || "")
                color: isActive ? colors.accentSoft : (rowMouse.containsMouse ? colors.hover : colors.card)
                border.width: 1
                border.color: isActive ? colors.accent : colors.border

                RowLayout {
                    anchors.fill: parent
                    anchors.margins: 10
                    spacing: 8
                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 2
                        Text {
                            Layout.fillWidth: true
                            text: String(modelData.title || qsTr("未命名节目"))
                            color: isActive ? colors.accent : colors.text
                            font.pixelSize: 13
                            font.weight: isActive ? Font.DemiBold : Font.Normal
                            elide: Text.ElideRight
                        }
                        Text {
                            Layout.fillWidth: true
                            text: String(modelData.group || qsTr("默认分组"))
                            color: colors.muted
                            font.pixelSize: 11
                            elide: Text.ElideRight
                        }
                    }
                    Text {
                        visible: isActive
                        text: qsTr("播放中")
                        color: colors.accent
                        font.pixelSize: 11
                        font.weight: Font.DemiBold
                    }
                }

                MouseArea {
                    id: rowMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: rootWin.playItem(modelData)
                }
            }

            ColumnLayout {
                anchors.centerIn: parent
                width: parent.width - 32
                visible: panel.filteredChannels.length === 0
                spacing: 8
                Text {
                    Layout.alignment: Qt.AlignHCenter
                    text: rootWin.items.length === 0 ? qsTr("还没有导入任何片源") : qsTr("没有匹配的节目")
                    color: colors.muted
                    font.pixelSize: 13
                }
                Button {
                    Layout.alignment: Qt.AlignHCenter
                    visible: rootWin.items.length === 0
                    text: qsTr("导入播单或本地目录")
                    onClicked: panel.addSourceOpen = true
                }
            }
        }

        // Tab 2: VOD Site Search & Episodes
        ColumnLayout {
            visible: panel.sideTab === "vod"
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 8

            RowLayout {
                Layout.fillWidth: true
                spacing: 6
                visible: rootWin.vodSites.length > 0
                ComboBox {
                    id: vodSiteCombo
                    Layout.fillWidth: true
                    model: rootWin.vodSites
                    textRole: "title"
                    valueRole: "streamUrl"
                    onActivated: panel.selectedVodApi = String(currentValue || "")
                }
                Button {
                    text: rootWin.vodLoading ? qsTr("加载中") : qsTr("浏览")
                    enabled: !rootWin.vodLoading
                    onClicked: {
                        var api = panel.selectedVodApi || String(vodSiteCombo.currentValue || "");
                        rootWin.queryVodSite(api, panel.vodSearchQuery, 1);
                    }
                }
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 6
                visible: rootWin.vodSites.length > 0
                TextField {
                    Layout.fillWidth: true
                    placeholderText: qsTr("搜索片名或关键词...")
                    text: panel.vodSearchQuery
                    onTextChanged: panel.vodSearchQuery = text
                    onAccepted: {
                        var api = panel.selectedVodApi || String(vodSiteCombo.currentValue || "");
                        rootWin.queryVodSite(api, panel.vodSearchQuery, 1);
                    }
                }
                Button {
                    text: qsTr("搜索")
                    enabled: !rootWin.vodLoading
                    onClicked: {
                        var api = panel.selectedVodApi || String(vodSiteCombo.currentValue || "");
                        rootWin.queryVodSite(api, panel.vodSearchQuery, 1);
                    }
                }
            }

            // Selected VOD Episode Drawer inside Sidebar
            ColumnLayout {
                visible: Boolean(rootWin.selectedVodEntry)
                Layout.fillWidth: true
                Layout.fillHeight: true
                spacing: 8

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 6
                    Button {
                        text: qsTr("← 返回")
                        onClicked: rootWin.selectedVodEntry = null
                    }
                    Text {
                        Layout.fillWidth: true
                        text: rootWin.selectedVodEntry ? String(rootWin.selectedVodEntry.title || "") : ""
                        color: colors.text
                        font.pixelSize: 13
                        font.weight: Font.Bold
                        elide: Text.ElideRight
                    }
                }

                Text {
                    visible: Boolean(rootWin.selectedVodEntry && (rootWin.selectedVodEntry.remarks || rootWin.selectedVodEntry.year))
                    Layout.fillWidth: true
                    text: rootWin.selectedVodEntry
                        ? [rootWin.selectedVodEntry.year, rootWin.selectedVodEntry.area, rootWin.selectedVodEntry.category, rootWin.selectedVodEntry.remarks].filter(function(x) { return Boolean(x); }).join(" · ")
                        : ""
                    color: colors.muted
                    font.pixelSize: 11
                    elide: Text.ElideRight
                }

                ListView {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    clip: true
                    spacing: 6
                    model: rootWin.selectedVodEntry ? Helpers.toList(rootWin.selectedVodEntry.episodes) : []
                    delegate: Rectangle {
                        required property var modelData
                        width: ListView.view.width
                        height: 38
                        radius: 8
                        color: epMouse.containsMouse ? colors.hover : colors.card
                        border.width: 1
                        border.color: colors.border
                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: 10
                            anchors.rightMargin: 10
                            Text {
                                Layout.fillWidth: true
                                text: String(modelData.name || qsTr("播放"))
                                color: colors.text
                                font.pixelSize: 12
                                elide: Text.ElideRight
                            }
                            Text {
                                text: String(modelData.group || "")
                                color: colors.muted
                                font.pixelSize: 10
                            }
                        }
                        MouseArea {
                            id: epMouse
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: {
                                var entry = rootWin.selectedVodEntry || ({});
                                var titleText = String(entry.title || "") + " · " + String(modelData.name || "");
                                var itemKey = "vod:" + String(entry.vodId || "") + ":" + String(modelData.name || "");
                                rootWin.playStreamUrl(String(modelData.url || ""), titleText, itemKey, [String(modelData.url || "")]);
                            }
                        }
                    }
                }
            }

            // VOD Results List
            ListView {
                visible: !rootWin.selectedVodEntry && rootWin.vodSites.length > 0
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                spacing: 6
                model: rootWin.vodResults
                delegate: Rectangle {
                    required property var modelData
                    width: ListView.view.width
                    height: 60
                    radius: 10
                    color: vodRowMouse.containsMouse ? colors.hover : colors.card
                    border.width: 1
                    border.color: colors.border
                    ColumnLayout {
                        anchors.fill: parent
                        anchors.margins: 10
                        spacing: 3
                        Text {
                            Layout.fillWidth: true
                            text: String(modelData.title || qsTr("未命名影片"))
                            color: colors.text
                            font.pixelSize: 13
                            font.weight: Font.DemiBold
                            elide: Text.ElideRight
                        }
                        Text {
                            Layout.fillWidth: true
                            text: [modelData.remarks, modelData.category, modelData.year].filter(function(x) { return Boolean(x); }).join(" · ") || qsTr("点击选择分集播放")
                            color: colors.muted
                            font.pixelSize: 11
                            elide: Text.ElideRight
                        }
                    }
                    MouseArea {
                        id: vodRowMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: rootWin.selectedVodEntry = modelData
                    }
                }
                Text {
                    anchors.centerIn: parent
                    visible: rootWin.vodResults.length === 0
                    text: rootWin.vodLoading ? qsTr("正在检索影视站点...") : qsTr("选择点播站后点击「浏览」或输入片名搜索")
                    color: colors.muted
                    font.pixelSize: 12
                    wrapMode: Text.WordWrap
                    width: parent.width - 24
                    horizontalAlignment: Text.AlignHCenter
                }
            }

            ColumnLayout {
                visible: rootWin.vodSites.length === 0
                Layout.fillWidth: true
                Layout.fillHeight: true
                spacing: 8
                Item { Layout.fillHeight: true }
                Text {
                    Layout.alignment: Qt.AlignHCenter
                    text: qsTr("尚未导入支持点播接口的片源")
                    color: colors.muted
                    font.pixelSize: 12
                }
                Button {
                    Layout.alignment: Qt.AlignHCenter
                    text: qsTr("导入 JSON 多线路配置")
                    onClicked: {
                        panel.draftSourceKind = "tvbox";
                        panel.addSourceOpen = true;
                    }
                }
                Item { Layout.fillHeight: true }
            }
        }

        // Tab 3: Favorites
        ListView {
            visible: panel.sideTab === "favorites"
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            spacing: 6
            model: rootWin.favorites
            delegate: Rectangle {
                required property var modelData
                width: ListView.view.width
                height: 54
                radius: 10
                color: favMouse.containsMouse ? colors.hover : colors.card
                border.width: 1
                border.color: colors.border
                RowLayout {
                    anchors.fill: parent
                    anchors.margins: 10
                    spacing: 8
                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 2
                        Text {
                            Layout.fillWidth: true
                            text: String(modelData.title || "")
                            color: colors.text
                            font.pixelSize: 13
                            elide: Text.ElideRight
                        }
                        Text {
                            Layout.fillWidth: true
                            text: String(modelData.group || qsTr("收藏节目"))
                            color: colors.muted
                            font.pixelSize: 11
                            elide: Text.ElideRight
                        }
                    }
                    Button {
                        text: qsTr("移除")
                        onClicked: rootWin.toggleFavorite(String(modelData.id || ""))
                    }
                }
                MouseArea {
                    id: favMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    z: -1
                    cursorShape: Qt.PointingHandCursor
                    onClicked: rootWin.playItem(modelData)
                }
            }
            Text {
                anchors.centerIn: parent
                visible: rootWin.favorites.length === 0
                text: qsTr("点击播放页右上角星标即可收藏节目")
                color: colors.muted
                font.pixelSize: 12
                wrapMode: Text.WordWrap
                width: parent.width - 24
                horizontalAlignment: Text.AlignHCenter
            }
        }

        // Tab 3: Watch History
        ColumnLayout {
            visible: panel.sideTab === "history"
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 8

            RowLayout {
                Layout.fillWidth: true
                Text {
                    Layout.fillWidth: true
                    text: qsTr("最近观看")
                    color: colors.muted
                    font.pixelSize: 12
                }
                Button {
                    visible: rootWin.history.length > 0
                    text: qsTr("清空")
                    onClicked: rootWin.clearHistory()
                }
            }

            ListView {
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                spacing: 6
                model: rootWin.history
                delegate: Rectangle {
                    required property var modelData
                    width: ListView.view.width
                    height: 52
                    radius: 10
                    color: histMouse.containsMouse ? colors.hover : colors.card
                    border.width: 1
                    border.color: colors.border
                    ColumnLayout {
                        anchors.fill: parent
                        anchors.margins: 10
                        spacing: 2
                        Text {
                            Layout.fillWidth: true
                            text: String(modelData.title || qsTr("播放记录"))
                            color: colors.text
                            font.pixelSize: 13
                            elide: Text.ElideRight
                        }
                        Text {
                            Layout.fillWidth: true
                            text: Number(modelData.positionSec || 0) > 0
                                ? (qsTr("上次看到 ") + Helpers.formatDurationSec(modelData.positionSec))
                                : qsTr("点击继续播放")
                            color: colors.muted
                            font.pixelSize: 11
                        }
                    }
                    MouseArea {
                        id: histMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: rootWin.playStreamUrl(String(modelData.streamUrl || ""), String(modelData.title || ""), String(modelData.itemId || ""))
                    }
                }
                Text {
                    anchors.centerIn: parent
                    visible: rootWin.history.length === 0
                    text: qsTr("暂无观看记录")
                    color: colors.muted
                    font.pixelSize: 12
                }
            }
        }

        // Tab 4: User Sources Management
        ListView {
            visible: panel.sideTab === "sources"
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            spacing: 8
            model: rootWin.sources
            delegate: Rectangle {
                required property var modelData
                width: ListView.view.width
                implicitHeight: srcCol.implicitHeight + 18
                radius: 10
                color: colors.card
                border.width: 1
                border.color: colors.border
                ColumnLayout {
                    id: srcCol
                    anchors.fill: parent
                    anchors.margins: 9
                    spacing: 6
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 6
                        Text {
                            Layout.fillWidth: true
                            text: String(modelData.name || qsTr("未命名片源"))
                            color: colors.text
                            font.pixelSize: 13
                            font.weight: Font.DemiBold
                            elide: Text.ElideRight
                        }
                        Rectangle {
                            height: 20
                            width: kindLbl.implicitWidth + 12
                            radius: 6
                            color: colors.accentSoft
                            Text {
                                id: kindLbl
                                anchors.centerIn: parent
                                text: Helpers.sourceKindLabel(modelData.kind)
                                color: colors.accent
                                font.pixelSize: 10
                            }
                        }
                    }
                    Text {
                        Layout.fillWidth: true
                        text: qsTr("已收录 ") + String(modelData.itemCount || 0) + qsTr(" 个项目")
                        color: colors.muted
                        font.pixelSize: 11
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 6
                        Button {
                            text: qsTr("刷新")
                            onClicked: rootWin.refreshSource(String(modelData.id || ""))
                        }
                        Button {
                            text: qsTr("删除")
                            onClicked: rootWin.removeSource(String(modelData.id || ""))
                        }
                    }
                }
            }
            Text {
                anchors.centerIn: parent
                visible: rootWin.sources.length === 0
                text: qsTr("点击上方「+ 添加源」导入你的播单或本地目录")
                color: colors.muted
                font.pixelSize: 12
                wrapMode: Text.WordWrap
                width: parent.width - 24
                horizontalAlignment: Text.AlignHCenter
            }
        }
    }

    // Add Source Dialog Overlay
    Rectangle {
        visible: panel.addSourceOpen
        anchors.fill: parent
        color: Qt.rgba(0, 0, 0, 0.55)
        z: 50

        MouseArea { anchors.fill: parent; onClicked: panel.addSourceOpen = false }

        Rectangle {
            anchors.centerIn: parent
            width: Math.min(parent.width - 20, 320)
            implicitHeight: dlgCol.implicitHeight + 28
            radius: 14
            color: colors.card
            border.width: 1
            border.color: colors.border

            MouseArea { anchors.fill: parent }

            ColumnLayout {
                id: dlgCol
                anchors.fill: parent
                anchors.margins: 14
                spacing: 10

                Text {
                    text: qsTr("添加视频源")
                    color: colors.text
                    font.pixelSize: 15
                    font.weight: Font.Bold
                }

                ComboBox {
                    Layout.fillWidth: true
                    model: [
                        { val: "m3u", label: qsTr("直播/点播单链接 (M3U / M3U8)") },
                        { val: "tvbox", label: qsTr("多线路配置链接 (JSON)") },
                        { val: "local_dir", label: qsTr("本地视频文件夹") }
                    ]
                    textRole: "label"
                    valueRole: "val"
                    currentIndex: panel.draftSourceKind === "tvbox" ? 1 : (panel.draftSourceKind === "local_dir" ? 2 : 0)
                    onActivated: panel.draftSourceKind = currentValue
                }

                TextField {
                    Layout.fillWidth: true
                    placeholderText: qsTr("名称（可选，如：我的片单）")
                    text: panel.draftSourceName
                    onTextChanged: panel.draftSourceName = text
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 6
                    TextField {
                        Layout.fillWidth: true
                        placeholderText: panel.draftSourceKind === "local_dir"
                            ? qsTr("选择本地文件夹路径")
                            : qsTr("粘贴链接 (http:// 或 https://)")
                        text: panel.draftSourceUri
                        onTextChanged: panel.draftSourceUri = text
                    }
                    Button {
                        visible: panel.draftSourceKind === "local_dir"
                        text: qsTr("选择...")
                        onClicked: localMediaFolderDialog.open()
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8
                    Item { Layout.fillWidth: true }
                    Button {
                        text: qsTr("取消")
                        onClicked: panel.addSourceOpen = false
                    }
                    Button {
                        text: qsTr("添加并加载")
                        enabled: panel.draftSourceUri.trim().length > 0
                        onClicked: {
                            rootWin.addSource({
                                name: panel.draftSourceName.trim(),
                                kind: panel.draftSourceKind,
                                uriOrPath: panel.draftSourceUri.trim()
                            });
                            panel.addSourceOpen = false;
                        }
                    }
                }
            }
        }
    }

    // Quick Direct Stream URL Overlay
    Rectangle {
        visible: panel.quickPlayOpen
        anchors.fill: parent
        color: Qt.rgba(0, 0, 0, 0.55)
        z: 52

        MouseArea { anchors.fill: parent; onClicked: panel.quickPlayOpen = false }

        Rectangle {
            anchors.centerIn: parent
            width: Math.min(parent.width - 20, 320)
            implicitHeight: qpCol.implicitHeight + 28
            radius: 14
            color: colors.card
            border.width: 1
            border.color: colors.border

            MouseArea { anchors.fill: parent }

            ColumnLayout {
                id: qpCol
                anchors.fill: parent
                anchors.margins: 14
                spacing: 10

                Text {
                    text: qsTr("立即播放视频流链接")
                    color: colors.text
                    font.pixelSize: 15
                    font.weight: Font.Bold
                }

                TextField {
                    Layout.fillWidth: true
                    placeholderText: qsTr("标题（可选）")
                    text: panel.quickPlayTitle
                    onTextChanged: panel.quickPlayTitle = text
                }

                TextField {
                    Layout.fillWidth: true
                    placeholderText: qsTr("输入 http(s):// .m3u8 或 .mp4 播放链接")
                    text: panel.quickPlayUrl
                    onTextChanged: panel.quickPlayUrl = text
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8
                    Item { Layout.fillWidth: true }
                    Button {
                        text: qsTr("取消")
                        onClicked: panel.quickPlayOpen = false
                    }
                    Button {
                        text: qsTr("立即播放")
                        enabled: panel.quickPlayUrl.trim().length > 0
                        onClicked: {
                            rootWin.playStreamUrl(panel.quickPlayUrl.trim(), panel.quickPlayTitle.trim() || panel.quickPlayUrl.trim(), "", [panel.quickPlayUrl.trim()]);
                            panel.quickPlayOpen = false;
                        }
                    }
                }
            }
        }
    }
}
