import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "BrowserState.js" as BrowserState

Rectangle {
    id: histPanel
    required property var browser

    property string filterQuery: ""
    color: browser.cSurface

    Rectangle { anchors.top: parent.top; anchors.bottom: parent.bottom; anchors.left: parent.left; width: 1; color: histPanel.browser.cBorder }

    ColumnLayout {
        anchors.fill: parent; anchors.margins: 12; spacing: 10

        RowLayout {
            Layout.fillWidth: true; spacing: 8
            Label { text: qsTr("浏览历史 (") + histPanel.browser.historyItems.length + ")"; color: histPanel.browser.cText; font.pixelSize: 14; font.bold: true; Layout.fillWidth: true }
            Button {
                id: clearHistBtn
                implicitHeight: 24; leftPadding: 8; rightPadding: 8
                enabled: histPanel.browser.historyItems.length > 0
                onClicked: histPanel.browser.clearHistory()
                background: Rectangle { radius: 6; color: clearHistBtn.hovered ? Qt.alpha(histPanel.browser.cDanger, 0.12) : histPanel.browser.cSurfaceAlt; border.color: histPanel.browser.cBorder }
                contentItem: Label { text: qsTr("清空"); color: clearHistBtn.enabled ? histPanel.browser.cDanger : histPanel.browser.cMuted; font.pixelSize: 11; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
            }
            Button {
                id: closeHistBtn
                implicitWidth: 24; implicitHeight: 24
                onClicked: histPanel.browser.historyPanelOpen = false
                background: Rectangle { radius: 6; color: closeHistBtn.hovered ? histPanel.browser.cSurfaceAlt : "transparent" }
                contentItem: Label { text: "×"; color: histPanel.browser.cMuted; font.pixelSize: 14; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
            }
        }

        Rectangle {
            Layout.fillWidth: true; implicitHeight: 32; radius: 8
            color: histPanel.browser.cSurfaceAlt; border.color: histFilterField.activeFocus ? histPanel.browser.cAccent : histPanel.browser.cBorder
            TextField {
                id: histFilterField; anchors.fill: parent; anchors.leftMargin: 10; anchors.rightMargin: 10
                verticalAlignment: TextInput.AlignVCenter; color: histPanel.browser.cText; font.pixelSize: 12
                placeholderText: qsTr("搜索历史标题或网址…"); placeholderTextColor: histPanel.browser.cMuted
                text: histPanel.filterQuery; selectByMouse: true; background: Item {}
                onTextChanged: histPanel.filterQuery = text
            }
        }

        ListView {
            Layout.fillWidth: true; Layout.fillHeight: true; clip: true; spacing: 4
            model: BrowserState.filterHistory(histPanel.browser.historyItems, histPanel.filterQuery)
            delegate: Rectangle {
                id: hRow
                required property var modelData
                width: ListView.view.width; height: 48; radius: 8
                color: hMa.containsMouse ? histPanel.browser.cSurfaceAlt : "transparent"
                MouseArea {
                    id: hMa; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                    onClicked: histPanel.browser.navigateTab(histPanel.browser.activeTabId, hRow.modelData.url)
                }
                ColumnLayout {
                    anchors.fill: parent; anchors.leftMargin: 10; anchors.rightMargin: 10; anchors.topMargin: 6; anchors.bottomMargin: 6; spacing: 2
                    RowLayout {
                        Layout.fillWidth: true; spacing: 6
                        Label { text: hRow.modelData.title || hRow.modelData.url; color: histPanel.browser.cText; font.pixelSize: 12; font.bold: true; elide: Text.ElideRight; Layout.fillWidth: true }
                        Label { text: BrowserState.formatVisitedTime(hRow.modelData.visitedAt); color: histPanel.browser.cMuted; font.pixelSize: 10 }
                    }
                    Label { text: hRow.modelData.url; color: histPanel.browser.cMuted; font.pixelSize: 11; elide: Text.ElideMiddle; Layout.fillWidth: true }
                }
            }

            Label {
                anchors.centerIn: parent
                visible: parent.count === 0
                text: histPanel.filterQuery.length > 0 ? qsTr("没有匹配的历史记录") : qsTr("暂无浏览历史（隐私标签页不记录）")
                color: histPanel.browser.cMuted; font.pixelSize: 12
            }
        }
    }
}
