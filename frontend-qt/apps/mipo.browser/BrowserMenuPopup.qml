import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

BrowserFloatingPopup {
    id: menuPopup
    required property var browser

    popupWidth: 248
    maxPopupHeight: 640
    contentPadding: 8
    cornerRadius: 11
    focusable: true
    modalMode: false

    onPopupOpened: browser.menuOpen = true
    onPopupClosed: browser.menuOpen = false

    function toggleForAnchor(anchorItem) {
        if (opened) {
            close();
            return;
        }
        if (Date.now() - lastClosedAt < 260) {
            return;
        }
        if (!anchorItem) {
            openAt(browser, Math.max(8, browser.width - popupWidth - 10), 86);
            return;
        }
        openAt(anchorItem, anchorItem.width - popupWidth, anchorItem.height + 6);
    }

    component MenuRow: Rectangle {
        id: rowItem
        property string label: ""
        property string shortcut: ""
        property bool enabledRow: true
        signal triggered()
        Layout.fillWidth: true; implicitHeight: 32; radius: 7
        color: rowItem.enabledRow && rowMa.containsMouse ? menuPopup.browser.cAccentBg : "transparent"
        RowLayout {
            anchors.fill: parent; anchors.leftMargin: 10; anchors.rightMargin: 10
            Label { text: rowItem.label; color: rowItem.enabledRow ? menuPopup.browser.cText : menuPopup.browser.cMuted; font.pixelSize: 12; Layout.fillWidth: true }
            Label { visible: rowItem.shortcut.length > 0; text: rowItem.shortcut; color: menuPopup.browser.cMuted; font.pixelSize: 10 }
        }
        MouseArea {
            id: rowMa; anchors.fill: parent; hoverEnabled: true
            enabled: rowItem.enabledRow
            cursorShape: rowItem.enabledRow ? Qt.PointingHandCursor : Qt.ArrowCursor
            onClicked: { menuPopup.close(); rowItem.triggered(); }
        }
    }

    contentComponent: Component {
        ColumnLayout {
            width: parent ? parent.width : (menuPopup.popupWidth - menuPopup.contentPadding * 2)
            spacing: 2

            MenuRow { label: qsTr("新建标签页"); shortcut: "⌘T"; onTriggered: menuPopup.browser.createTab("", { activate: true }) }
            MenuRow { label: qsTr("新建隐私标签页"); onTriggered: menuPopup.browser.createTab("", { activate: true, isPrivate: true }) }
            MenuRow {
                label: qsTr("恢复关闭的标签页"); shortcut: "⌘⇧T"
                enabledRow: (menuPopup.browser.closedTabs || []).length > 0
                onTriggered: menuPopup.browser.reopenClosedTab()
            }
            MenuRow { label: qsTr("复制当前标签页"); onTriggered: menuPopup.browser.duplicateTab(menuPopup.browser.activeTabId) }

            Rectangle { Layout.fillWidth: true; implicitHeight: 1; Layout.topMargin: 4; Layout.bottomMargin: 4; color: menuPopup.browser.cBorder }

            MenuRow { label: menuPopup.browser.isCurrentTabBookmarked() ? qsTr("取消收藏当前页") : qsTr("收藏当前页"); shortcut: "⌘D"; onTriggered: menuPopup.browser.toggleBookmarkCurrent() }
            MenuRow { label: menuPopup.browser.showBookmarksBar ? qsTr("隐藏书签栏") : qsTr("显示书签栏"); shortcut: "⌘⇧B"; onTriggered: menuPopup.browser.toggleBookmarksBar() }
            MenuRow { label: menuPopup.browser.restoreTabsOnStartup ? qsTr("✓ 启动时恢复上次标签页") : qsTr("启动时恢复上次标签页"); onTriggered: menuPopup.browser.toggleRestoreTabsOnStartup() }
            MenuRow { label: qsTr("复制当前页网址"); onTriggered: { var t = menuPopup.browser.activeTabObj(); if (t && t.url) menuPopup.browser.copyTextToClipboard(t.url, qsTr("已复制当前网址")); } }

            Rectangle { Layout.fillWidth: true; implicitHeight: 1; Layout.topMargin: 4; Layout.bottomMargin: 4; color: menuPopup.browser.cBorder }

            MenuRow { label: menuPopup.browser.splitViewEnabled ? qsTr("关闭分屏视图") : qsTr("开启双栏分屏视图"); onTriggered: menuPopup.browser.toggleSplitView() }
            MenuRow {
                visible: menuPopup.browser.splitViewEnabled
                label: qsTr("交换左右分屏页面")
                onTriggered: menuPopup.browser.swapSplitPanes()
            }

            Rectangle { Layout.fillWidth: true; implicitHeight: 1; Layout.topMargin: 4; Layout.bottomMargin: 4; color: menuPopup.browser.cBorder }

            // Zoom row
            RowLayout {
                Layout.fillWidth: true; implicitHeight: 34; Layout.leftMargin: 10; Layout.rightMargin: 6; spacing: 6
                Label { text: qsTr("页面缩放"); color: menuPopup.browser.cText; font.pixelSize: 12; Layout.fillWidth: true }
                Button {
                    id: zoomOutBtn
                    implicitWidth: 26; implicitHeight: 24
                    onClicked: menuPopup.browser.applyTabZoom(menuPopup.browser.activeTabId, menuPopup.browser.tabZoomFor(menuPopup.browser.activeTabId) - 10)
                    background: Rectangle { radius: 5; color: zoomOutBtn.hovered ? menuPopup.browser.cSurfaceAlt : "transparent"; border.color: menuPopup.browser.cBorder; border.width: 1 }
                    contentItem: Label { text: "−"; color: menuPopup.browser.cText; font.pixelSize: 13; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                }
                Label { text: menuPopup.browser.tabZoomFor(menuPopup.browser.activeTabId) + "%"; color: menuPopup.browser.cAccent; font.pixelSize: 11; font.bold: true; Layout.preferredWidth: 38; horizontalAlignment: Text.AlignHCenter }
                Button {
                    id: zoomInBtn
                    implicitWidth: 26; implicitHeight: 24
                    onClicked: menuPopup.browser.applyTabZoom(menuPopup.browser.activeTabId, menuPopup.browser.tabZoomFor(menuPopup.browser.activeTabId) + 10)
                    background: Rectangle { radius: 5; color: zoomInBtn.hovered ? menuPopup.browser.cSurfaceAlt : "transparent"; border.color: menuPopup.browser.cBorder; border.width: 1 }
                    contentItem: Label { text: "+"; color: menuPopup.browser.cText; font.pixelSize: 13; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                }
            }

            Rectangle { Layout.fillWidth: true; implicitHeight: 1; Layout.topMargin: 4; Layout.bottomMargin: 4; color: menuPopup.browser.cBorder }

            MenuRow { label: qsTr("页内查找"); shortcut: "⌘F"; onTriggered: menuPopup.browser.toggleFindBar() }
            MenuRow { label: qsTr("搜索全部标签页"); shortcut: "⌘⇧A"; onTriggered: menuPopup.browser.tabSearchOpen = true }
            MenuRow { label: qsTr("浏览历史"); shortcut: "⌘Y"; onTriggered: menuPopup.browser.historyPanelOpen = !menuPopup.browser.historyPanelOpen }
            MenuRow { label: qsTr("查看网页源码"); onTriggered: menuPopup.browser.viewActivePageSource() }
            MenuRow { label: qsTr("保存页面 HTML"); onTriggered: menuPopup.browser.saveActivePageHtml() }
            MenuRow { label: qsTr("打印当前页面"); shortcut: "⌘P"; onTriggered: menuPopup.browser.printActivePage() }
            MenuRow { label: qsTr("在系统默认浏览器打开"); onTriggered: menuPopup.browser.openActiveExternally() }
            MenuRow { label: qsTr("开发者工具 (DevTools)"); shortcut: "F12"; onTriggered: menuPopup.browser.openDevTools(true) }
            MenuRow { label: menuPopup.browser.debugDrawerOpen ? qsTr("收起控制台 / 网络") : qsTr("打开控制台 / 网络日志"); onTriggered: menuPopup.browser.toggleConsoleDrawer() }
        }
    }
}
