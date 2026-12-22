import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Rectangle {
    id: strip
    required property var browser
    required property var tabsModelRef

    color: browser.cSurfaceAlt

    property string ctxTabId: ""
    property string ctxTabUrl: ""
    property bool ctxTabBlank: false
    property bool ctxTabPinned: false

    function closePopups() {
        if (tabCtxPopup.opened) tabCtxPopup.close();
    }

    function openTabContextMenu(anchorItem, clickX, clickY, tabId, tabUrl, isBlank, isPinned) {
        ctxTabId = String(tabId || "");
        ctxTabUrl = String(tabUrl || "");
        ctxTabBlank = Boolean(isBlank);
        ctxTabPinned = Boolean(isPinned);
        tabCtxPopup.openAt(anchorItem, clickX, clickY);
    }

    BrowserFloatingPopup {
        id: tabCtxPopup
        browser: strip.browser
        popupWidth: 204
        maxPopupHeight: 360
        contentPadding: 6
        cornerRadius: 10
        focusable: true

        component CtxRow: Rectangle {
            id: cRow
            property string label: ""
            property bool enabledRow: true
            signal triggered()
            Layout.fillWidth: true; implicitHeight: 30; radius: 6
            color: cRow.enabledRow && cMa.containsMouse ? strip.browser.cAccentBg : "transparent"
            Label {
                anchors.fill: parent; anchors.leftMargin: 10; anchors.rightMargin: 10
                verticalAlignment: Text.AlignVCenter
                text: cRow.label
                color: cRow.enabledRow ? strip.browser.cText : strip.browser.cMuted
                font.pixelSize: 12
            }
            MouseArea {
                id: cMa; anchors.fill: parent; hoverEnabled: true; enabled: cRow.enabledRow
                cursorShape: cRow.enabledRow ? Qt.PointingHandCursor : Qt.ArrowCursor
                onClicked: { tabCtxPopup.close(); cRow.triggered(); }
            }
        }

        contentComponent: Component {
            ColumnLayout {
                width: parent ? parent.width : (tabCtxPopup.popupWidth - tabCtxPopup.contentPadding * 2)
                spacing: 2
                CtxRow { label: qsTr("重新加载标签页"); enabledRow: !strip.ctxTabBlank; onTriggered: { strip.browser.activateTab(strip.ctxTabId); strip.browser.reloadActiveTab(); } }
                CtxRow { label: strip.ctxTabPinned ? qsTr("取消固定标签页") : qsTr("固定标签页"); onTriggered: strip.browser.togglePinTab(strip.ctxTabId) }
                CtxRow { label: qsTr("复制标签页"); onTriggered: strip.browser.duplicateTab(strip.ctxTabId) }
                CtxRow { label: qsTr("复制网址"); enabledRow: strip.ctxTabUrl.length > 0; onTriggered: strip.browser.copyTextToClipboard(strip.ctxTabUrl, qsTr("已复制标签页网址")) }
                CtxRow { label: qsTr("在分屏中对照打开"); onTriggered: strip.browser.openTabInSplit(strip.ctxTabId) }
                Rectangle { Layout.fillWidth: true; implicitHeight: 1; Layout.topMargin: 3; Layout.bottomMargin: 3; color: strip.browser.cBorder }
                CtxRow { label: qsTr("关闭标签页"); enabledRow: !strip.ctxTabPinned; onTriggered: strip.browser.closeTab(strip.ctxTabId) }
                CtxRow { label: qsTr("关闭右侧标签页"); onTriggered: strip.browser.closeTabsToRight(strip.ctxTabId) }
                CtxRow { label: qsTr("关闭其他非固定标签页"); onTriggered: strip.browser.closeOtherTabs(strip.ctxTabId) }
            }
        }
    }

    RowLayout {
        anchors.fill: parent
        anchors.leftMargin: 10
        anchors.rightMargin: 10
        spacing: 6

        Flickable {
            id: tabFlick
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            contentWidth: Math.max(width, tabRow.implicitWidth)
            contentHeight: height
            interactive: tabRow.implicitWidth > width
            boundsBehavior: Flickable.StopAtBounds
            pressDelay: 0

            Row {
                id: tabRow
                height: tabFlick.height
                spacing: 4

                Repeater {
                    model: strip.tabsModelRef
                    delegate: Rectangle {
                        id: tabPill
                        required property string tabId
                        required property string url
                        required property string title
                        required property bool isBlank
                        required property bool loading
                        required property bool aiGroup
                        required property bool isPrivate
                        required property bool pinned
                        readonly property bool isCurrent: tabId === strip.browser.activeTabId
                        readonly property bool isSecondary: strip.browser.splitViewEnabled && tabId === strip.browser.secondaryTabId

                        anchors.verticalCenter: parent ? parent.verticalCenter : undefined
                        width: pinned ? Math.min(126, Math.max(82, pillRow.implicitWidth + 16)) : Math.min(210, Math.max(122, pillRow.implicitWidth + 20))
                        height: 30
                        radius: 8
                        color: isCurrent ? strip.browser.cSurface : (isSecondary ? Qt.alpha(strip.browser.cAccent, 0.12) : (pillMouse.containsMouse ? Qt.alpha(strip.browser.cSurface, 0.65) : "transparent"))
                        border.color: isCurrent ? strip.browser.cBorder : (isSecondary ? strip.browser.cAccent : "transparent")

                        MouseArea {
                            id: pillMouse
                            anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                            preventStealing: true
                            acceptedButtons: Qt.LeftButton | Qt.MiddleButton | Qt.RightButton
                            onClicked: function(mouse) {
                                if (mouse.button === Qt.MiddleButton) {
                                    if (!tabPill.pinned) strip.browser.closeTab(tabPill.tabId);
                                } else if (mouse.button === Qt.RightButton) {
                                    strip.openTabContextMenu(tabPill, mouse.x, mouse.y, tabPill.tabId, tabPill.url, tabPill.isBlank, tabPill.pinned);
                                } else {
                                    strip.browser.activateTab(tabPill.tabId);
                                }
                            }
                        }
                        ToolTip.visible: pillMouse.containsMouse
                        ToolTip.text: (tabPill.title || qsTr("新标签页")) + (tabPill.url ? ("\n" + tabPill.url) : "")

                        RowLayout {
                            id: pillRow
                            anchors.fill: parent; anchors.leftMargin: 8; anchors.rightMargin: 6; spacing: 6

                            Rectangle {
                                width: 14; height: 14; radius: 4
                                color: tabPill.loading ? Qt.alpha(strip.browser.cAccent, 0.22)
                                    : (tabPill.isPrivate ? Qt.alpha("#8b5cf6", 0.22)
                                    : (tabPill.aiGroup ? Qt.alpha("#0284c7", 0.22)
                                    : Qt.alpha(strip.browser.cAccent, 0.16)))
                                Label {
                                    anchors.centerIn: parent
                                    text: tabPill.loading ? "⋯"
                                        : (tabPill.isPrivate ? qsTr("私")
                                        : (tabPill.aiGroup ? "AI"
                                        : (tabPill.isBlank ? "+" : String(tabPill.title || strip.browser.hostOf(tabPill.url) || "W").trim().slice(0, 1).toUpperCase())))
                                    color: tabPill.loading ? strip.browser.cAccent : (tabPill.isPrivate ? "#a78bfa" : (tabPill.aiGroup ? "#38bdf8" : strip.browser.cText))
                                    font.pixelSize: 9; font.bold: true
                                }
                            }

                            Label {
                                text: (tabPill.pinned ? "📌 " : "") + (tabPill.isPrivate ? qsTr("[隐私] ") : (tabPill.aiGroup ? "[AI] " : "")) + (tabPill.title || qsTr("新标签页"))
                                color: tabPill.isCurrent ? strip.browser.cText : strip.browser.cMuted
                                font.pixelSize: 12
                                font.weight: tabPill.isCurrent ? Font.DemiBold : Font.Normal
                                elide: Text.ElideRight
                                Layout.fillWidth: true
                            }

                            Rectangle {
                                visible: !tabPill.pinned
                                z: 2
                                Layout.preferredWidth: 18; Layout.preferredHeight: 18; radius: 5
                                color: closeTabMouse.containsMouse ? Qt.alpha(strip.browser.cDanger, 0.14) : "transparent"
                                Label {
                                    anchors.centerIn: parent; text: "×"
                                    color: closeTabMouse.containsMouse ? strip.browser.cDanger : strip.browser.cMuted
                                    font.pixelSize: 13
                                }
                                MouseArea {
                                    id: closeTabMouse
                                    anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                                    preventStealing: true
                                    onClicked: strip.browser.closeTab(tabPill.tabId)
                                }
                            }
                        }
                    }
                }

                Rectangle {
                    anchors.verticalCenter: parent ? parent.verticalCenter : undefined
                    width: 28; height: 28; radius: 8
                    color: addTabMouse.containsMouse ? Qt.alpha(strip.browser.cText, 0.08) : "transparent"
                    Label { anchors.centerIn: parent; text: "+"; color: strip.browser.cText; font.pixelSize: 16 }
                    MouseArea {
                        id: addTabMouse
                        anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                        preventStealing: true
                        onClicked: strip.browser.createTab("", { activate: true })
                    }
                    ToolTip.visible: addTabMouse.containsMouse; ToolTip.text: qsTr("新建标签页 (⌘T)")
                }

                Rectangle {
                    visible: (strip.browser.closedTabs || []).length > 0
                    anchors.verticalCenter: parent ? parent.verticalCenter : undefined
                    width: 26; height: 26; radius: 7
                    color: reopenMa.containsMouse ? Qt.alpha(strip.browser.cText, 0.08) : "transparent"
                    Label { anchors.centerIn: parent; text: "↺"; color: strip.browser.cAccent; font.pixelSize: 14 }
                    MouseArea { id: reopenMa; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; preventStealing: true; onClicked: strip.browser.reopenClosedTab() }
                    ToolTip.visible: reopenMa.containsMouse; ToolTip.text: qsTr("恢复最近关闭的标签页 (⌘⇧T)")
                }

                Rectangle {
                    anchors.verticalCenter: parent ? parent.verticalCenter : undefined
                    width: 26; height: 26; radius: 7
                    color: tabSearchMa.containsMouse ? Qt.alpha(strip.browser.cText, 0.08) : "transparent"
                    Label { anchors.centerIn: parent; text: "⌄"; color: strip.browser.cMuted; font.pixelSize: 14 }
                    MouseArea { id: tabSearchMa; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; preventStealing: true; onClicked: strip.browser.tabSearchOpen = true }
                    ToolTip.visible: tabSearchMa.containsMouse; ToolTip.text: qsTr("搜索标签页 (⌘⇧A)")
                }

                Item {
                    anchors.verticalCenter: parent ? parent.verticalCenter : undefined
                    width: 24; height: 30
                    MouseArea { anchors.fill: parent; onDoubleClicked: strip.browser.createTab("", { activate: true }) }
                }
            }
        }

        Rectangle {
            id: aiStatusPill
            visible: !strip.browser.aiSandboxMode
            Layout.preferredHeight: 26
            Layout.preferredWidth: aiStatusRow.implicitWidth + 16
            radius: 13
            color: strip.browser.aiControlPanelOpen
                ? strip.browser.cAccentBg
                : (strip.browser.effectiveAiStopped || strip.browser.effectiveAiPaused ? Qt.alpha(strip.browser.cDanger, 0.12) : (strip.browser.aiBusy ? strip.browser.cAccentBg : Qt.alpha(strip.browser.cSuccess, 0.12)))
            border.color: strip.browser.aiControlPanelOpen
                ? strip.browser.cAccent
                : (strip.browser.effectiveAiStopped || strip.browser.effectiveAiPaused ? Qt.alpha(strip.browser.cDanger, 0.3) : (strip.browser.aiBusy ? strip.browser.cAccent : Qt.alpha(strip.browser.cSuccess, 0.3)))
            RowLayout {
                id: aiStatusRow
                anchors.centerIn: parent; spacing: 6
                Rectangle {
                    width: 7; height: 7; radius: 3.5
                    color: strip.browser.effectiveAiStopped || strip.browser.effectiveAiPaused ? strip.browser.cDanger : (strip.browser.aiBusy ? strip.browser.cAccent : strip.browser.cSuccess)
                }
                Label {
                    text: (strip.browser.effectiveAiStopped ? qsTr("AI 已停止") : (strip.browser.effectiveAiPaused ? qsTr("AI 已暂停") : (strip.browser.aiBusy ? qsTr("AI 控制中…") : qsTr("AI 独立操作区"))))
                        + (strip.browser.mcpPermissionMode === "allow_all_actions" ? qsTr(" · 直接执行") : "")
                        + (strip.browser.aiControlPanelOpen ? " ▴" : " ▾")
                    color: strip.browser.aiControlPanelOpen ? strip.browser.cAccent : strip.browser.cText
                    font.pixelSize: 11; font.weight: Font.Medium
                }
            }
            MouseArea {
                anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                onClicked: {
                    strip.browser.requestOpenAiZone();
                    strip.browser.aiControlPanelOpen = !strip.browser.aiControlPanelOpen;
                    if (strip.browser.aiControlPanelOpen) strip.browser.syncMcpControlState();
                }
            }
        }

        Button {
            id: debugToggleBtn
            text: ">_"
            implicitHeight: 26; implicitWidth: 32
            onClicked: {
                strip.browser.debugDrawerOpen = !strip.browser.debugDrawerOpen;
                if (strip.browser.debugDrawerOpen) strip.browser.refreshActiveDebugLogs();
            }
            background: Rectangle {
                radius: 7
                color: strip.browser.debugDrawerOpen ? strip.browser.cAccentBg : strip.browser.cSurface
                border.color: strip.browser.debugDrawerOpen ? strip.browser.cAccent : strip.browser.cBorder
            }
            contentItem: Label {
                text: debugToggleBtn.text
                color: strip.browser.debugDrawerOpen ? strip.browser.cAccent : strip.browser.cText
                font.pixelSize: 11; font.bold: true; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter
            }
            ToolTip.visible: debugToggleBtn.hovered; ToolTip.text: qsTr("开发者工具（控制台与网络请求）")
        }
    }

    Rectangle { anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom; height: 1; color: strip.browser.cBorder }
}
