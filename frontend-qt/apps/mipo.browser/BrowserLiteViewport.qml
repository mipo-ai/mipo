import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

ColumnLayout {
    id: liteViewportCol
    required property var browser
    property string targetTabId: ""
    readonly property string effectiveTabId: targetTabId.length > 0 ? targetTabId : browser.activeTabId
    readonly property var litePage: browser.litePageFor(effectiveTabId)
    readonly property int zoomPct: browser.tabZoomFor(effectiveTabId)

    spacing: 0

    TapHandler {
        acceptedButtons: Qt.RightButton
        onTapped: function(eventPoint) {
            if (liteViewportCol.browser && typeof liteViewportCol.browser.openPageContextMenu === "function") {
                liteViewportCol.browser.openPageContextMenu(liteViewportCol, eventPoint.position.x, eventPoint.position.y);
            }
        }
    }

    Rectangle {
        Layout.fillWidth: true
        Layout.preferredHeight: 38
        color: liteViewportCol.browser.cSurfaceAlt
        Rectangle { anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom; height: 1; color: liteViewportCol.browser.cBorder }

        RowLayout {
            anchors.fill: parent; anchors.leftMargin: 12; anchors.rightMargin: 12; spacing: 8

            Rectangle {
                radius: 6; color: liteViewportCol.browser.cSurface; border.color: liteViewportCol.browser.cBorder
                implicitHeight: 24; implicitWidth: liteStatusLbl.implicitWidth + 14
                Label {
                    id: liteStatusLbl; anchors.centerIn: parent
                    text: liteViewportCol.litePage
                        ? ("HTTP " + (liteViewportCol.litePage.statusCode || "...") + " · " + (liteViewportCol.litePage.durationMs || 0) + "ms")
                        : qsTr("正在加载…")
                    color: (liteViewportCol.litePage && liteViewportCol.litePage.error) ? liteViewportCol.browser.cDanger : liteViewportCol.browser.cSuccess
                    font.pixelSize: 11; font.bold: true
                }
            }

            Label {
                text: liteViewportCol.litePage ? (liteViewportCol.litePage.title || liteViewportCol.litePage.url) : ""
                color: liteViewportCol.browser.cText; font.pixelSize: 12; font.bold: true; elide: Text.ElideRight; Layout.fillWidth: true
            }

            Repeater {
                model: [
                    { id: "reader", label: qsTr("阅读视图") },
                    { id: "links", label: qsTr("链接 (") + (liteViewportCol.litePage && liteViewportCol.litePage.links ? liteViewportCol.litePage.links.length : 0) + ")" },
                    { id: "source", label: qsTr("HTML 源码") }
                ]
                delegate: Button {
                    required property var modelData
                    implicitHeight: 24; leftPadding: 9; rightPadding: 9
                    onClicked: liteViewportCol.browser.liteViewMode = modelData.id
                    background: Rectangle {
                        radius: 6
                        color: liteViewportCol.browser.liteViewMode === modelData.id ? liteViewportCol.browser.cAccentBg : liteViewportCol.browser.cSurface
                        border.color: liteViewportCol.browser.liteViewMode === modelData.id ? liteViewportCol.browser.cAccent : liteViewportCol.browser.cBorder
                    }
                    contentItem: Label {
                        text: modelData.label
                        color: liteViewportCol.browser.liteViewMode === modelData.id ? liteViewportCol.browser.cAccent : liteViewportCol.browser.cText
                        font.pixelSize: 11; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter
                    }
                }
            }

            Button {
                implicitHeight: 24; leftPadding: 10; rightPadding: 10
                onClicked: {
                    if (liteViewportCol.litePage && liteViewportCol.litePage.url) Qt.openUrlExternally(liteViewportCol.litePage.url);
                }
                background: Rectangle { radius: 6; color: liteViewportCol.browser.cSurface; border.color: liteViewportCol.browser.cBorder }
                contentItem: Label { text: qsTr("外部浏览器打开"); color: liteViewportCol.browser.cText; font.pixelSize: 11; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
            }
        }
    }

    ScrollView {
        visible: liteViewportCol.browser.liteViewMode === "reader"
        Layout.fillWidth: true; Layout.fillHeight: true; clip: true; contentWidth: availableWidth

        TextEdit {
            width: parent.width; padding: 20; readOnly: true; selectByMouse: true
            wrapMode: TextEdit.Wrap; textFormat: TextEdit.RichText
            color: liteViewportCol.browser.cText; font.pixelSize: Math.max(9, Math.round(13 * liteViewportCol.zoomPct / 100))
            text: liteViewportCol.litePage ? (liteViewportCol.litePage.richHtml || "") : ""
            onLinkActivated: function(link) { liteViewportCol.browser.navigateTab(liteViewportCol.effectiveTabId, link); }
        }
    }

    ListView {
        visible: liteViewportCol.browser.liteViewMode === "links"
        Layout.fillWidth: true; Layout.fillHeight: true; clip: true; spacing: 4
        model: liteViewportCol.litePage ? (liteViewportCol.litePage.links || []) : []
        delegate: Rectangle {
            required property var modelData
            width: ListView.view.width; height: 44
            color: lkMa.containsMouse ? liteViewportCol.browser.cSurfaceAlt : "transparent"
            MouseArea { id: lkMa; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: liteViewportCol.browser.navigateTab(liteViewportCol.effectiveTabId, modelData.href) }
            RowLayout {
                anchors.fill: parent; anchors.leftMargin: 16; anchors.rightMargin: 16; spacing: 10
                Label { text: modelData.text; color: liteViewportCol.browser.cText; font.pixelSize: 12; font.bold: true; elide: Text.ElideRight; Layout.maximumWidth: 320 }
                Label { text: modelData.href; color: liteViewportCol.browser.cAccent; font.pixelSize: 11; elide: Text.ElideMiddle; Layout.fillWidth: true }
            }
        }
    }

    ScrollView {
        visible: liteViewportCol.browser.liteViewMode === "source"
        Layout.fillWidth: true; Layout.fillHeight: true; clip: true

        TextEdit {
            width: parent.width; padding: 16; readOnly: true; selectByMouse: true; wrapMode: TextEdit.WrapAnywhere
            color: liteViewportCol.browser.cText
            font.family: Qt.platform.os === "osx" ? "Menlo" : (Qt.platform.os === "windows" ? "Consolas" : "monospace")
            font.pixelSize: Math.max(8, Math.round(11 * liteViewportCol.zoomPct / 100))
            text: liteViewportCol.litePage ? (liteViewportCol.litePage.html || "") : ""
        }
    }
}
