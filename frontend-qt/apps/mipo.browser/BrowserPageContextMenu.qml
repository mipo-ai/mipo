import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

BrowserFloatingPopup {
    id: ctxPopup
    required property var browser

    popupWidth: 232
    maxPopupHeight: 540
    contentPadding: 6
    cornerRadius: 10
    focusable: true
    modalMode: false

    readonly property var activeTab: browser ? browser.activeTabObj() : null
    readonly property bool hasUrl: !!(activeTab && activeTab.url && String(activeTab.url).length > 0)
    readonly property string modKey: Qt.platform.os === "osx" ? "⌘" : "Ctrl+"

    function openForTarget(anchorItem, localX, localY) {
        if (opened) close();
        openAt(anchorItem || browser, Number(localX || 0), Number(localY || 0));
    }

    component CtxRow: Rectangle {
        id: rowItem
        property string label: ""
        property string shortcut: ""
        property bool enabledRow: true
        signal triggered()
        Layout.fillWidth: true
        implicitHeight: 30
        radius: 6
        color: rowItem.enabledRow && rowMa.containsMouse ? ctxPopup.browser.cAccentBg : "transparent"
        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 10
            anchors.rightMargin: 10
            Label {
                text: rowItem.label
                color: rowItem.enabledRow ? ctxPopup.browser.cText : ctxPopup.browser.cMuted
                font.pixelSize: 12
                Layout.fillWidth: true
            }
            Label {
                visible: rowItem.shortcut.length > 0
                text: rowItem.shortcut
                color: ctxPopup.browser.cMuted
                font.pixelSize: 10
            }
        }
        MouseArea {
            id: rowMa
            anchors.fill: parent
            hoverEnabled: true
            enabled: rowItem.enabledRow
            cursorShape: rowItem.enabledRow ? Qt.PointingHandCursor : Qt.ArrowCursor
            onClicked: {
                ctxPopup.close();
                rowItem.triggered();
            }
        }
    }

    contentComponent: Component {
        ColumnLayout {
            width: parent ? parent.width : (ctxPopup.popupWidth - ctxPopup.contentPadding * 2)
            spacing: 2

            CtxRow {
                label: qsTr("返回")
                shortcut: "Alt+←"
                enabledRow: !!(ctxPopup.activeTab && ctxPopup.activeTab.can_go_back)
                onTriggered: ctxPopup.browser.goBackTab(ctxPopup.browser.activeTabId)
            }
            CtxRow {
                label: qsTr("前进")
                shortcut: "Alt+→"
                enabledRow: !!(ctxPopup.activeTab && ctxPopup.activeTab.can_go_forward)
                onTriggered: ctxPopup.browser.goForwardTab(ctxPopup.browser.activeTabId)
            }
            CtxRow {
                label: qsTr("重新加载")
                shortcut: ctxPopup.modKey + "R"
                enabledRow: ctxPopup.hasUrl
                onTriggered: ctxPopup.browser.reloadActiveTab()
            }

            Rectangle { Layout.fillWidth: true; implicitHeight: 1; Layout.topMargin: 3; Layout.bottomMargin: 3; color: ctxPopup.browser.cBorder }

            CtxRow {
                label: qsTr("新建标签页")
                shortcut: ctxPopup.modKey + "T"
                onTriggered: ctxPopup.browser.createTab("", { activate: true })
            }
            CtxRow {
                label: qsTr("恢复关闭的标签页")
                shortcut: ctxPopup.modKey + "⇧T"
                enabledRow: (ctxPopup.browser.closedTabs || []).length > 0
                onTriggered: ctxPopup.browser.reopenClosedTab()
            }
            CtxRow {
                label: ctxPopup.browser.isCurrentTabBookmarked() ? qsTr("取消收藏当前页") : qsTr("收藏当前页")
                shortcut: ctxPopup.modKey + "D"
                enabledRow: ctxPopup.hasUrl
                onTriggered: ctxPopup.browser.toggleBookmarkCurrent()
            }
            CtxRow {
                label: qsTr("复制当前页网址")
                enabledRow: ctxPopup.hasUrl
                onTriggered: {
                    var t = ctxPopup.browser.activeTabObj();
                    if (t && t.url) ctxPopup.browser.copyTextToClipboard(t.url, qsTr("已复制当前网址"));
                }
            }

            Rectangle { Layout.fillWidth: true; implicitHeight: 1; Layout.topMargin: 3; Layout.bottomMargin: 3; color: ctxPopup.browser.cBorder }

            CtxRow {
                label: qsTr("页内查找")
                shortcut: ctxPopup.modKey + "F"
                onTriggered: ctxPopup.browser.toggleFindBar()
            }
            CtxRow {
                label: qsTr("查看网页源码")
                shortcut: ctxPopup.modKey + "U"
                enabledRow: ctxPopup.hasUrl
                onTriggered: ctxPopup.browser.viewActivePageSource()
            }
            CtxRow {
                label: qsTr("保存页面 HTML")
                enabledRow: ctxPopup.hasUrl
                onTriggered: ctxPopup.browser.saveActivePageHtml()
            }
            CtxRow {
                label: qsTr("打印当前页面")
                shortcut: ctxPopup.modKey + "P"
                enabledRow: ctxPopup.hasUrl
                onTriggered: ctxPopup.browser.printActivePage()
            }

            Rectangle { Layout.fillWidth: true; implicitHeight: 1; Layout.topMargin: 3; Layout.bottomMargin: 3; color: ctxPopup.browser.cBorder }

            CtxRow {
                label: qsTr("检查 / 开发者工具")
                shortcut: "F12"
                onTriggered: ctxPopup.browser.openDevTools(true)
            }
            CtxRow {
                label: ctxPopup.browser.debugDrawerOpen ? qsTr("收起控制台 / 网络") : qsTr("打开控制台 / 网络日志")
                onTriggered: ctxPopup.browser.toggleConsoleDrawer()
            }
        }
    }
}
