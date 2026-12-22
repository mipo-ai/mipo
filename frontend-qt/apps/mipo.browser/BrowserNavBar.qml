import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "BrowserState.js" as BrowserState

Rectangle {
    id: navBar
    required property var browser

    readonly property var curTab: browser.activeTabObj()
    readonly property var curView: browser.activeWebView()
    readonly property int curZoom: browser.tabZoomFor(browser.activeTabId)
    readonly property var secBadge: BrowserState.securityBadgeForUrl(curTab ? curTab.url : "")
    readonly property var curEngine: BrowserState.findEngine(browser.searchEngineId)
    property var suggestions: []
    property int selectedSugIdx: -1

    color: browser.cSurface

    function syncFromActive() {
        var tab = browser.activeTabObj();
        if (tab && !addressField.activeFocus) {
            addressField.text = tab.url === "" ? "" : tab.url;
        }
    }

    function focusOmnibox() {
        addressField.forceActiveFocus();
        addressField.selectAll();
    }

    function closePopups() {
        if (omniboxPopup.opened) omniboxPopup.close();
    }

    function refreshSuggestions() {
        suggestions = BrowserState.buildOmniboxSuggestions(
            addressField.text,
            browser.tabListForSearch(),
            browser.historyItems,
            browser.searchEngineId,
            browser.bookmarks
        );
        selectedSugIdx = -1;
    }

    function acceptSuggestion(item) {
        omniboxPopup.close();
        if (!item) return;
        if (item.tabId) navBar.browser.activateTab(item.tabId);
        else navBar.browser.navigateTab(navBar.browser.activeTabId, item.url);
    }

    RowLayout {
        anchors.fill: parent
        anchors.leftMargin: 10
        anchors.rightMargin: 10
        spacing: 6

        Button {
            id: backBtn; enabled: navBar.curTab !== null && navBar.curTab.can_go_back === true
            implicitWidth: 30; implicitHeight: 30; onClicked: navBar.browser.goBackTab(navBar.browser.activeTabId)
            background: Rectangle { radius: 8; color: backBtn.hovered && backBtn.enabled ? navBar.browser.cSurfaceAlt : "transparent" }
            contentItem: Label { text: "←"; color: backBtn.enabled ? navBar.browser.cText : navBar.browser.cMuted; font.pixelSize: 15; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
        }
        Button {
            id: fwdBtn; enabled: navBar.curTab !== null && navBar.curTab.can_go_forward === true
            implicitWidth: 30; implicitHeight: 30; onClicked: navBar.browser.goForwardTab(navBar.browser.activeTabId)
            background: Rectangle { radius: 8; color: fwdBtn.hovered && fwdBtn.enabled ? navBar.browser.cSurfaceAlt : "transparent" }
            contentItem: Label { text: "→"; color: fwdBtn.enabled ? navBar.browser.cText : navBar.browser.cMuted; font.pixelSize: 15; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
        }
        Button {
            id: reloadBtn
            readonly property bool isLoading: navBar.curTab !== null && navBar.curTab.loading === true
            text: isLoading ? "✕" : "↻"
            enabled: navBar.curView !== null || (!navBar.browser.webViewSupported && navBar.curTab !== null && String(navBar.curTab.url || "").length > 0)
            implicitWidth: 30; implicitHeight: 30
            onClicked: {
                if (navBar.browser.webViewSupported) { var v = navBar.browser.activeWebView(); if (!v) return; if (isLoading) v.stop(); else v.reload(); }
                else navBar.browser.reloadActiveTab();
            }
            background: Rectangle { radius: 8; color: reloadBtn.hovered && reloadBtn.enabled ? navBar.browser.cSurfaceAlt : "transparent" }
            contentItem: Label { text: reloadBtn.text; color: reloadBtn.enabled ? navBar.browser.cText : navBar.browser.cMuted; font.pixelSize: 14; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
        }
        Button {
            id: homeBtn; implicitWidth: 30; implicitHeight: 30
            onClicked: navBar.browser.openBlankInActive()
            background: Rectangle { radius: 8; color: homeBtn.hovered ? navBar.browser.cSurfaceAlt : "transparent" }
            contentItem: Label { text: "⌂"; color: navBar.browser.cText; font.pixelSize: 15; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
            ToolTip.visible: homeBtn.hovered; ToolTip.text: qsTr("返回起始页")
        }

        // Unified Omnibox
        Rectangle {
            id: omniboxBox
            Layout.fillWidth: true; implicitHeight: 34; radius: 10
            color: navBar.browser.cSurfaceAlt
            border.color: addressField.activeFocus ? navBar.browser.cAccent : navBar.browser.cBorder

            RowLayout {
                anchors.fill: parent; anchors.leftMargin: 8; anchors.rightMargin: 8; spacing: 6

                Rectangle {
                    radius: 5; implicitHeight: 20; implicitWidth: secLbl.implicitWidth + 10
                    color: navBar.secBadge.tone === "secure" ? Qt.alpha(navBar.browser.cSuccess, 0.14)
                        : (navBar.secBadge.tone === "warn" ? Qt.alpha(navBar.browser.cDanger, 0.14)
                        : (navBar.secBadge.tone === "local" ? Qt.alpha("#0284c7", 0.14) : navBar.browser.cSurface))
                    Label {
                        id: secLbl; anchors.centerIn: parent; text: navBar.secBadge.label; font.pixelSize: 10; font.bold: true
                        color: navBar.secBadge.tone === "secure" ? navBar.browser.cSuccess
                            : (navBar.secBadge.tone === "warn" ? navBar.browser.cDanger
                            : (navBar.secBadge.tone === "local" ? "#0284c7" : navBar.browser.cMuted))
                    }
                }

                Rectangle {
                    radius: 5; implicitHeight: 20; implicitWidth: engLbl.implicitWidth + 10
                    color: engMa.containsMouse ? navBar.browser.cAccentBg : navBar.browser.cSurface
                    border.color: navBar.browser.cBorder
                    Label { id: engLbl; anchors.centerIn: parent; text: navBar.curEngine.shortName; color: navBar.browser.cAccent; font.pixelSize: 10; font.bold: true }
                    MouseArea {
                        id: engMa; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                        onClicked: navBar.browser.cycleSearchEngine()
                    }
                    ToolTip.visible: engMa.containsMouse; ToolTip.text: qsTr("切换搜索引擎（当前: ") + navBar.curEngine.name + "）"
                }

                TextField {
                    id: addressField; Layout.fillWidth: true
                    verticalAlignment: TextInput.AlignVCenter; color: navBar.browser.cText; font.pixelSize: 13
                    placeholderText: qsTr("输入网址或使用 ") + navBar.curEngine.name + qsTr(" 搜索 (⌘L)…")
                    placeholderTextColor: navBar.browser.cMuted; selectByMouse: true; background: Item {}
                    onTextChanged: {
                        if (activeFocus) {
                            navBar.refreshSuggestions();
                            if (navBar.suggestions.length > 0) {
                                if (!omniboxPopup.opened) omniboxPopup.openBelowOmnibox();
                                else omniboxPopup.updatePosition();
                            } else if (omniboxPopup.opened) {
                                omniboxPopup.close();
                            }
                        }
                    }
                    onActiveFocusChanged: {
                        if (activeFocus) {
                            navBar.refreshSuggestions();
                            if (navBar.suggestions.length > 0) omniboxPopup.openBelowOmnibox();
                        } else {
                            Qt.callLater(function() { if (!omniboxPopup.hovered) omniboxPopup.close(); });
                        }
                    }
                    onAccepted: {
                        if (navBar.selectedSugIdx >= 0 && navBar.selectedSugIdx < navBar.suggestions.length) {
                            navBar.acceptSuggestion(navBar.suggestions[navBar.selectedSugIdx]);
                            return;
                        }
                        omniboxPopup.close();
                        if (text.trim().length > 0) navBar.browser.navigateTab(navBar.browser.activeTabId, text);
                    }
                    Keys.onPressed: function(ev) {
                        if (ev.key === Qt.Key_Down && navBar.suggestions.length > 0) {
                            if (!omniboxPopup.opened) omniboxPopup.openBelowOmnibox();
                            navBar.selectedSugIdx = (navBar.selectedSugIdx + 1) % navBar.suggestions.length;
                            ev.accepted = true;
                        } else if (ev.key === Qt.Key_Up && navBar.suggestions.length > 0) {
                            navBar.selectedSugIdx = navBar.selectedSugIdx <= 0 ? (navBar.suggestions.length - 1) : (navBar.selectedSugIdx - 1);
                            ev.accepted = true;
                        } else if (ev.key === Qt.Key_Escape) {
                            omniboxPopup.close();
                            navBar.selectedSugIdx = -1;
                            navBar.syncFromActive();
                        }
                    }
                }

                Label {
                    visible: addressField.text.length > 0 && addressField.activeFocus
                    text: "×"; color: clrM.containsMouse ? navBar.browser.cText : navBar.browser.cMuted; font.pixelSize: 14
                    MouseArea { id: clrM; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: { addressField.text = ""; addressField.forceActiveFocus(); } }
                }

                Rectangle {
                    id: bmStarBtn
                    visible: navBar.curTab !== null && String(navBar.curTab.url || "").length > 0 && !navBar.browser.aiSandboxMode
                    readonly property bool starred: navBar.browser.isCurrentTabBookmarked()
                    Layout.preferredWidth: 24; Layout.preferredHeight: 24; radius: 6
                    color: bmStarMa.containsMouse ? navBar.browser.cSurface : "transparent"
                    Label {
                        anchors.centerIn: parent
                        text: bmStarBtn.starred ? "★" : "☆"
                        color: bmStarBtn.starred ? "#f59e0b" : navBar.browser.cMuted
                        font.pixelSize: 14
                    }
                    MouseArea {
                        id: bmStarMa; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                        onClicked: navBar.browser.toggleBookmarkCurrent()
                    }
                    ToolTip.visible: bmStarMa.containsMouse; ToolTip.text: bmStarBtn.starred ? qsTr("取消收藏 (⌘D)") : qsTr("收藏此页 (⌘D)")
                }
            }

            BrowserFloatingPopup {
                id: omniboxPopup
                browser: navBar.browser
                popupWidth: Math.max(240, Math.round(omniboxBox.width))
                maxPopupHeight: 360
                contentPadding: 6
                cornerRadius: 10
                focusable: false
                modalMode: false
                property bool hovered: false

                function openBelowOmnibox() {
                    popupWidth = Math.max(240, Math.round(omniboxBox.width));
                    openAt(omniboxBox, 0, omniboxBox.height + 4);
                }

                onPopupClosed: hovered = false

                contentComponent: Component {
                    ColumnLayout {
                        width: parent ? parent.width : (omniboxPopup.popupWidth - omniboxPopup.contentPadding * 2)
                        spacing: 2
                        Repeater {
                            model: navBar.suggestions
                            delegate: Rectangle {
                                id: sugRow
                                required property var modelData
                                required property int index
                                Layout.fillWidth: true; implicitHeight: 38; radius: 7
                                color: (sugM.containsMouse || navBar.selectedSugIdx === sugRow.index) ? navBar.browser.cAccentBg : "transparent"
                                RowLayout {
                                    anchors.fill: parent; anchors.leftMargin: 10; anchors.rightMargin: 10; spacing: 8
                                    Rectangle {
                                        radius: 4; implicitHeight: 18; implicitWidth: kindLbl.implicitWidth + 10
                                        color: sugRow.modelData.kind === "tab" ? Qt.alpha(navBar.browser.cSuccess, 0.14)
                                            : (sugRow.modelData.kind === "bookmark" ? Qt.alpha("#f59e0b", 0.16) : navBar.browser.cSurfaceAlt)
                                        Label {
                                            id: kindLbl; anchors.centerIn: parent; font.pixelSize: 9; font.bold: true
                                            text: sugRow.modelData.kind === "tab" ? qsTr("标签")
                                                : (sugRow.modelData.kind === "bookmark" ? qsTr("书签")
                                                : (sugRow.modelData.kind === "history" ? qsTr("历史")
                                                : (sugRow.modelData.kind === "url" ? qsTr("网址") : qsTr("搜索"))))
                                            color: sugRow.modelData.kind === "tab" ? navBar.browser.cSuccess
                                                : (sugRow.modelData.kind === "bookmark" ? "#f59e0b" : navBar.browser.cMuted)
                                        }
                                    }
                                    Label { text: sugRow.modelData.title; color: navBar.browser.cText; font.pixelSize: 12; font.bold: true; elide: Text.ElideRight; Layout.maximumWidth: 260 }
                                    Label { text: sugRow.modelData.subtitle; color: navBar.browser.cMuted; font.pixelSize: 11; elide: Text.ElideMiddle; Layout.fillWidth: true }
                                }
                                MouseArea {
                                    id: sugM; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                                    onEntered: omniboxPopup.hovered = true
                                    onExited: omniboxPopup.hovered = false
                                    onClicked: navBar.acceptSuggestion(sugRow.modelData)
                                }
                            }
                        }
                    }
                }
            }
        }

        // Smart Auto-Fit / Zoom indicator pill
        Button {
            id: zoomFitBtn
            visible: navBar.browser.autoFitViewport || navBar.curZoom !== 100
            implicitHeight: 28; leftPadding: 9; rightPadding: 9
            onClicked: navBar.browser.toggleAutoFitViewport()
            background: Rectangle {
                radius: 7
                color: navBar.browser.autoFitViewport ? navBar.browser.cAccentBg : navBar.browser.cSurface
                border.color: navBar.browser.autoFitViewport ? navBar.browser.cAccent : navBar.browser.cBorder
            }
            contentItem: Label {
                text: navBar.browser.autoFitViewport
                    ? (navBar.curZoom < 100 ? (qsTr("适配 ") + navBar.curZoom + "%") : qsTr("自动适配"))
                    : (navBar.curZoom + "%")
                color: navBar.browser.autoFitViewport ? navBar.browser.cAccent : navBar.browser.cText
                font.pixelSize: 11; font.bold: true
                horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter
            }
            ToolTip.visible: zoomFitBtn.hovered
            ToolTip.text: navBar.browser.autoFitViewport
                ? qsTr("页面已自动适配当前窗口宽度（点击切回 100% 原始比例）")
                : qsTr("点击开启页面自动适配宽度")
        }

        // Mainstream browser toolbar actions
        Button {
            id: bmToggleBtn; visible: !navBar.browser.aiSandboxMode
            implicitHeight: 30; leftPadding: 9; rightPadding: 9
            onClicked: navBar.browser.toggleBookmarksBar()
            background: Rectangle { radius: 8; color: navBar.browser.showBookmarksBar ? navBar.browser.cAccentBg : (bmToggleBtn.hovered ? navBar.browser.cSurfaceAlt : navBar.browser.cSurface); border.color: navBar.browser.showBookmarksBar ? navBar.browser.cAccent : navBar.browser.cBorder }
            contentItem: Label { text: qsTr("书签"); color: navBar.browser.showBookmarksBar ? navBar.browser.cAccent : navBar.browser.cText; font.pixelSize: 11; font.weight: Font.Medium; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
            ToolTip.visible: bmToggleBtn.hovered; ToolTip.text: qsTr("显示/隐藏书签栏 (⌘⇧B)")
        }

        Button {
            id: splitBtn; implicitHeight: 30; leftPadding: 9; rightPadding: 9
            onClicked: navBar.browser.toggleSplitView()
            background: Rectangle { radius: 8; color: navBar.browser.splitViewEnabled ? navBar.browser.cAccentBg : (splitBtn.hovered ? navBar.browser.cSurfaceAlt : navBar.browser.cSurface); border.color: navBar.browser.splitViewEnabled ? navBar.browser.cAccent : navBar.browser.cBorder }
            contentItem: Label { text: qsTr("分屏"); color: navBar.browser.splitViewEnabled ? navBar.browser.cAccent : navBar.browser.cText; font.pixelSize: 11; font.weight: Font.Medium; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
            ToolTip.visible: splitBtn.hovered; ToolTip.text: qsTr("分屏双页对照浏览")
        }

        Button {
            id: findBtn; implicitHeight: 30; leftPadding: 9; rightPadding: 9
            onClicked: navBar.browser.toggleFindBar()
            background: Rectangle { radius: 8; color: navBar.browser.findBarOpen ? navBar.browser.cAccentBg : (findBtn.hovered ? navBar.browser.cSurfaceAlt : navBar.browser.cSurface); border.color: navBar.browser.findBarOpen ? navBar.browser.cAccent : navBar.browser.cBorder }
            contentItem: Label { text: qsTr("查找"); color: navBar.browser.findBarOpen ? navBar.browser.cAccent : navBar.browser.cText; font.pixelSize: 11; font.weight: Font.Medium; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
            ToolTip.visible: findBtn.hovered; ToolTip.text: qsTr("页内查找 (⌘F)")
        }

        Button {
            id: histBtn; implicitHeight: 30; leftPadding: 9; rightPadding: 9
            onClicked: navBar.browser.historyPanelOpen = !navBar.browser.historyPanelOpen
            background: Rectangle { radius: 8; color: navBar.browser.historyPanelOpen ? navBar.browser.cAccentBg : (histBtn.hovered ? navBar.browser.cSurfaceAlt : navBar.browser.cSurface); border.color: navBar.browser.historyPanelOpen ? navBar.browser.cAccent : navBar.browser.cBorder }
            contentItem: Label { text: qsTr("历史"); color: navBar.browser.historyPanelOpen ? navBar.browser.cAccent : navBar.browser.cText; font.pixelSize: 11; font.weight: Font.Medium; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
            ToolTip.visible: histBtn.hovered; ToolTip.text: qsTr("浏览历史 (⌘Y)")
        }

        Button {
            id: menuBtn; implicitWidth: 30; implicitHeight: 30
            onClicked: navBar.browser.toggleMenuPopup(menuBtn)
            background: Rectangle { radius: 8; color: navBar.browser.menuOpen ? navBar.browser.cAccentBg : (menuBtn.hovered ? navBar.browser.cSurfaceAlt : navBar.browser.cSurface); border.color: navBar.browser.menuOpen ? navBar.browser.cAccent : navBar.browser.cBorder }
            contentItem: Label { text: "⋮"; color: navBar.browser.menuOpen ? navBar.browser.cAccent : navBar.browser.cText; font.pixelSize: 16; font.bold: true; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
            ToolTip.visible: menuBtn.hovered; ToolTip.text: qsTr("浏览器工具菜单")
        }
    }

    Rectangle { anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom; height: 1; color: navBar.browser.cBorder }
    Rectangle {
        readonly property int idx: navBar.browser.findTabIndex(navBar.browser.activeTabId)
        readonly property bool showBar: idx >= 0 && navBar.browser.tabsModelRef.get(idx).loading
        readonly property int prog: idx >= 0 ? navBar.browser.tabsModelRef.get(idx).loadProgress : 0
        visible: showBar; anchors.left: parent.left; anchors.bottom: parent.bottom; height: 2
        width: parent.width * Math.max(0.08, prog / 100.0); color: navBar.browser.cAccent
        Behavior on width { NumberAnimation { duration: 120 } }
    }
}
