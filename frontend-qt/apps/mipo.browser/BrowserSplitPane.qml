import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Item {
    id: splitRoot
    required property var browser
    required property var tabsModelRef

    readonly property int halfWidth: Math.floor(width / 2)

    Rectangle {
        x: splitRoot.halfWidth - 1; y: 0; width: 2; height: parent.height
        color: splitRoot.browser.cBorder
    }

    Item {
        id: secondaryPaneHost
        x: splitRoot.halfWidth + 1; y: 0
        width: splitRoot.width - splitRoot.halfWidth - 1
        height: parent.height
        readonly property int idx: splitRoot.browser.findTabIndex(splitRoot.browser.secondaryTabId)
        readonly property var secTab: splitRoot.browser.tabSnapshotObj(idx)

        Rectangle {
            id: splitHeader
            anchors.left: parent.left; anchors.right: parent.right; anchors.top: parent.top; height: 28
            color: splitRoot.browser.cSurfaceAlt
            Rectangle { anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom; height: 1; color: splitRoot.browser.cBorder }
            RowLayout {
                anchors.fill: parent; anchors.leftMargin: 8; anchors.rightMargin: 8; spacing: 6
                Label { text: qsTr("分屏对照:"); color: splitRoot.browser.cAccent; font.pixelSize: 10; font.bold: true }
                Label { text: secondaryPaneHost.secTab ? (secondaryPaneHost.secTab.title || qsTr("新标签页")) : ""; color: splitRoot.browser.cText; font.pixelSize: 11; elide: Text.ElideRight; Layout.fillWidth: true }
                Button {
                    id: swapSplitBtn
                    implicitHeight: 20; leftPadding: 6; rightPadding: 6
                    onClicked: splitRoot.browser.swapSplitPanes()
                    background: Rectangle { radius: 4; color: swapSplitBtn.hovered ? splitRoot.browser.cSurface : "transparent"; border.color: splitRoot.browser.cBorder }
                    contentItem: Label { text: "⇄"; color: splitRoot.browser.cText; font.pixelSize: 11; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                    ToolTip.visible: swapSplitBtn.hovered; ToolTip.text: qsTr("交换左右分屏")
                }
                Button {
                    id: closeSplitBtn
                    implicitHeight: 20; leftPadding: 6; rightPadding: 6
                    onClicked: { splitRoot.browser.splitViewEnabled = false; splitRoot.browser.secondaryTabId = ""; }
                    background: Rectangle { radius: 4; color: closeSplitBtn.hovered ? splitRoot.browser.cSurface : "transparent"; border.color: splitRoot.browser.cBorder }
                    contentItem: Label { text: "×"; color: splitRoot.browser.cMuted; font.pixelSize: 12; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                    ToolTip.visible: closeSplitBtn.hovered; ToolTip.text: qsTr("关闭分屏")
                }
            }
        }

        BrowserNewTabView {
            anchors.left: parent.left; anchors.right: parent.right; anchors.top: splitHeader.bottom; anchors.bottom: parent.bottom
            visible: (secondaryPaneHost.idx < 0 || splitRoot.tabsModelRef.get(secondaryPaneHost.idx).isBlank)
            browser: splitRoot.browser
            targetTabId: splitRoot.browser.secondaryTabId
        }

        BrowserLiteViewport {
            anchors.left: parent.left; anchors.right: parent.right; anchors.top: splitHeader.bottom; anchors.bottom: parent.bottom
            visible: !splitRoot.browser.webViewSupported && secondaryPaneHost.idx >= 0 && !splitRoot.tabsModelRef.get(secondaryPaneHost.idx).isBlank
            browser: splitRoot.browser
            targetTabId: splitRoot.browser.secondaryTabId
        }
    }
}
