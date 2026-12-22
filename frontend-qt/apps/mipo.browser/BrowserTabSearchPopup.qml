import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

BrowserFloatingPopup {
    id: tabSearchPopup
    required property var browser

    popupWidth: Math.min(540, browser ? Math.max(300, Math.floor(browser.width - 40)) : 520)
    popupHeight: Math.min(430, browser ? Math.max(260, Math.floor(browser.height - 60)) : 420)
    maxPopupHeight: 520
    contentPadding: 14
    cornerRadius: 12
    focusable: true
    modalMode: true

    property string query: ""

    function openSearch() {
        query = "";
        popupWidth = Math.min(540, browser ? Math.max(300, Math.floor(browser.width - 40)) : 520);
        popupHeight = Math.min(430, browser ? Math.max(260, Math.floor(browser.height - 60)) : 420);
        openCentered(browser, 44);
    }

    onPopupOpened: {
        query = "";
        Qt.callLater(function() {
            if (tabSearchPopup.contentItemInstance && typeof tabSearchPopup.contentItemInstance.focusSearch === "function") {
                tabSearchPopup.contentItemInstance.focusSearch();
            }
        });
    }
    onPopupClosed: {
        if (browser && browser.tabSearchOpen) browser.tabSearchOpen = false;
    }

    function filteredOpenTabs() {
        var q = query.trim().toLowerCase();
        return tabSearchPopup.browser.tabListForSearch().filter(function(t) {
            return !q || String(t.title || "").toLowerCase().indexOf(q) >= 0 || String(t.url || "").toLowerCase().indexOf(q) >= 0;
        });
    }

    function filteredClosedTabs() {
        var q = query.trim().toLowerCase();
        var list = tabSearchPopup.browser.closedTabs || [];
        return list.filter(function(t) {
            return !q || String(t.title || "").toLowerCase().indexOf(q) >= 0 || String(t.url || "").toLowerCase().indexOf(q) >= 0;
        });
    }

    contentComponent: Component {
        ColumnLayout {
            spacing: 10
            function focusSearch() { searchInput.forceActiveFocus(); }

            RowLayout {
                Layout.fillWidth: true; spacing: 8
                Label { text: qsTr("标签页搜索 (⌘⇧A)"); color: tabSearchPopup.browser.cText; font.pixelSize: 14; font.bold: true; Layout.fillWidth: true }
                Button {
                    visible: (tabSearchPopup.browser.closedTabs || []).length > 0
                    implicitHeight: 26; leftPadding: 10; rightPadding: 10
                    onClicked: { tabSearchPopup.browser.reopenClosedTab(); tabSearchPopup.close(); }
                    background: Rectangle { radius: 6; color: tabSearchPopup.browser.cAccentBg; border.color: tabSearchPopup.browser.cAccent; border.width: 1 }
                    contentItem: Label { text: qsTr("恢复最近关闭"); color: tabSearchPopup.browser.cAccent; font.pixelSize: 11; font.bold: true; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                }
            }

            Rectangle {
                Layout.fillWidth: true; implicitHeight: 34; radius: 8
                color: tabSearchPopup.browser.cSurfaceAlt
                border.color: searchInput.activeFocus ? tabSearchPopup.browser.cAccent : tabSearchPopup.browser.cBorder
                border.width: 1
                TextField {
                    id: searchInput; anchors.fill: parent; anchors.leftMargin: 10; anchors.rightMargin: 10
                    verticalAlignment: TextInput.AlignVCenter; color: tabSearchPopup.browser.cText; font.pixelSize: 13
                    placeholderText: qsTr("按标题或 URL 过滤已打开 / 最近关闭的标签页…"); placeholderTextColor: tabSearchPopup.browser.cMuted
                    text: tabSearchPopup.query; selectByMouse: true; background: Item {}
                    onTextChanged: tabSearchPopup.query = text
                    onAccepted: {
                        var openList = tabSearchPopup.filteredOpenTabs();
                        if (openList.length > 0) {
                            tabSearchPopup.browser.activateTab(openList[0].tabId);
                            tabSearchPopup.close();
                        }
                    }
                    Keys.onEscapePressed: tabSearchPopup.close()
                }
            }

            ScrollView {
                Layout.fillWidth: true; Layout.fillHeight: true; clip: true
                ColumnLayout {
                    width: parent.width; spacing: 4

                    Label { text: qsTr("已打开的标签页 (") + tabSearchPopup.filteredOpenTabs().length + ")"; color: tabSearchPopup.browser.cMuted; font.pixelSize: 11; font.bold: true }
                    Repeater {
                        model: tabSearchPopup.filteredOpenTabs()
                        delegate: Rectangle {
                            id: openRow
                            required property var modelData
                            Layout.fillWidth: true; implicitHeight: 40; radius: 8
                            color: openRow.modelData.tabId === tabSearchPopup.browser.activeTabId ? tabSearchPopup.browser.cAccentBg : (om.containsMouse ? tabSearchPopup.browser.cSurfaceAlt : "transparent")
                            RowLayout {
                                anchors.fill: parent; anchors.leftMargin: 10; anchors.rightMargin: 10; spacing: 8
                                Label { visible: openRow.modelData.pinned === true; text: qsTr("固定"); color: tabSearchPopup.browser.cAccent; font.pixelSize: 10; font.bold: true }
                                Label { text: openRow.modelData.title || qsTr("新标签页"); color: tabSearchPopup.browser.cText; font.pixelSize: 12; font.bold: true; elide: Text.ElideRight; Layout.maximumWidth: 220 }
                                Label { text: openRow.modelData.url || qsTr("空白页"); color: tabSearchPopup.browser.cMuted; font.pixelSize: 11; elide: Text.ElideMiddle; Layout.fillWidth: true }
                            }
                            MouseArea {
                                id: om; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                                onClicked: { tabSearchPopup.browser.activateTab(openRow.modelData.tabId); tabSearchPopup.close(); }
                            }
                        }
                    }

                    Label {
                        visible: tabSearchPopup.filteredClosedTabs().length > 0
                        text: qsTr("最近关闭的标签页"); color: tabSearchPopup.browser.cMuted; font.pixelSize: 11; font.bold: true; topPadding: 8
                    }
                    Repeater {
                        model: tabSearchPopup.filteredClosedTabs()
                        delegate: Rectangle {
                            id: closedRow
                            required property int index
                            required property var modelData
                            Layout.fillWidth: true; implicitHeight: 38; radius: 8
                            color: cm.containsMouse ? tabSearchPopup.browser.cSurfaceAlt : "transparent"
                            RowLayout {
                                anchors.fill: parent; anchors.leftMargin: 10; anchors.rightMargin: 10; spacing: 8
                                Label { text: "↺"; color: tabSearchPopup.browser.cAccent; font.pixelSize: 13 }
                                Label { text: closedRow.modelData.title || closedRow.modelData.url; color: tabSearchPopup.browser.cText; font.pixelSize: 12; elide: Text.ElideRight; Layout.maximumWidth: 220 }
                                Label { text: closedRow.modelData.url; color: tabSearchPopup.browser.cMuted; font.pixelSize: 11; elide: Text.ElideMiddle; Layout.fillWidth: true }
                            }
                            MouseArea {
                                id: cm; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                                onClicked: {
                                    tabSearchPopup.browser.createTab(closedRow.modelData.url, { activate: true });
                                    tabSearchPopup.close();
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
