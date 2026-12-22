import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Rectangle {
    id: barRoot
    required property var browser

    color: browser.cSurface
    implicitHeight: 34

    property string ctxBookmarkUrl: ""

    function closePopups() {
        if (bmCtxPopup.opened) bmCtxPopup.close();
    }

    function openBookmarkContextMenu(anchorItem, clickX, clickY, bmUrl) {
        ctxBookmarkUrl = String(bmUrl || "");
        bmCtxPopup.openAt(anchorItem, clickX, clickY);
    }

    BrowserFloatingPopup {
        id: bmCtxPopup
        browser: barRoot.browser
        popupWidth: 184
        maxPopupHeight: 260
        contentPadding: 6
        cornerRadius: 10
        focusable: true

        component BmRow: Rectangle {
            id: bRow
            property string label: ""
            signal triggered()
            Layout.fillWidth: true; implicitHeight: 30; radius: 6
            color: bMa.containsMouse ? barRoot.browser.cAccentBg : "transparent"
            Label {
                anchors.fill: parent; anchors.leftMargin: 10; anchors.rightMargin: 10
                verticalAlignment: Text.AlignVCenter
                text: bRow.label
                color: barRoot.browser.cText
                font.pixelSize: 12
            }
            MouseArea {
                id: bMa; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                onClicked: { bmCtxPopup.close(); bRow.triggered(); }
            }
        }

        contentComponent: Component {
            ColumnLayout {
                width: parent ? parent.width : (bmCtxPopup.popupWidth - bmCtxPopup.contentPadding * 2)
                spacing: 2
                BmRow { label: qsTr("在当前标签页打开"); onTriggered: barRoot.browser.navigateTab(barRoot.browser.activeTabId, barRoot.ctxBookmarkUrl) }
                BmRow { label: qsTr("在新标签页打开"); onTriggered: barRoot.browser.createTab(barRoot.ctxBookmarkUrl, { activate: true }) }
                BmRow { label: qsTr("复制网址"); onTriggered: barRoot.browser.copyTextToClipboard(barRoot.ctxBookmarkUrl, qsTr("已复制书签网址")) }
                Rectangle { Layout.fillWidth: true; implicitHeight: 1; Layout.topMargin: 3; Layout.bottomMargin: 3; color: barRoot.browser.cBorder }
                BmRow { label: qsTr("删除此书签"); onTriggered: barRoot.browser.removeBookmark(barRoot.ctxBookmarkUrl) }
            }
        }
    }

    Rectangle { anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom; height: 1; color: barRoot.browser.cBorder }

    RowLayout {
        anchors.fill: parent
        anchors.leftMargin: 10
        anchors.rightMargin: 10
        spacing: 6

        ScrollView {
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            ScrollBar.vertical.policy: ScrollBar.AlwaysOff
            ScrollBar.horizontal.policy: ScrollBar.AsNeeded

            RowLayout {
                height: 34
                spacing: 4

                Repeater {
                    model: barRoot.browser.bookmarks || []
                    delegate: Rectangle {
                        id: bmChip
                        required property var modelData
                        Layout.preferredHeight: 24
                        Layout.preferredWidth: Math.min(168, bmRow.implicitWidth + 14)
                        radius: 6
                        color: bmMa.containsMouse ? barRoot.browser.cSurfaceAlt : "transparent"

                        RowLayout {
                            id: bmRow
                            anchors.fill: parent
                            anchors.leftMargin: 7
                            anchors.rightMargin: 7
                            spacing: 5

                            Rectangle {
                                width: 14; height: 14; radius: 4
                                color: Qt.alpha(barRoot.browser.cAccent, 0.16)
                                Label {
                                    anchors.centerIn: parent
                                    text: String(bmChip.modelData.title || bmChip.modelData.url || "W").trim().slice(0, 1).toUpperCase()
                                    color: barRoot.browser.cAccent
                                    font.pixelSize: 9; font.bold: true
                                }
                            }

                            Label {
                                text: String(bmChip.modelData.title || bmChip.modelData.url || "")
                                color: barRoot.browser.cText
                                font.pixelSize: 11
                                elide: Text.ElideRight
                                Layout.fillWidth: true
                            }
                        }

                        MouseArea {
                            id: bmMa
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            acceptedButtons: Qt.LeftButton | Qt.MiddleButton | Qt.RightButton
                            onClicked: function(mouse) {
                                if (mouse.button === Qt.MiddleButton) {
                                    barRoot.browser.createTab(bmChip.modelData.url, { activate: false });
                                } else if (mouse.button === Qt.RightButton) {
                                    barRoot.openBookmarkContextMenu(bmChip, mouse.x, mouse.y, bmChip.modelData.url);
                                } else {
                                    barRoot.browser.navigateTab(barRoot.browser.activeTabId, bmChip.modelData.url);
                                }
                            }
                        }

                        ToolTip.visible: bmMa.containsMouse
                        ToolTip.text: String(bmChip.modelData.title || "") + "\n" + String(bmChip.modelData.url || "")
                    }
                }
            }
        }

        Button {
            id: addBookmarkBtn
            visible: barRoot.browser.activeTabObj() !== null && String(barRoot.browser.activeTabObj().url || "").length > 0 && !barRoot.browser.isCurrentTabBookmarked()
            implicitHeight: 24; leftPadding: 9; rightPadding: 9
            onClicked: barRoot.browser.toggleBookmarkCurrent()
            background: Rectangle { radius: 6; color: addBookmarkBtn.hovered ? barRoot.browser.cAccentBg : barRoot.browser.cSurfaceAlt; border.color: barRoot.browser.cBorder }
            contentItem: Label { text: qsTr("+ 收藏当前页"); color: barRoot.browser.cAccent; font.pixelSize: 11; font.bold: true; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
        }
    }
}
