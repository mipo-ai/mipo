import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "BrowserState.js" as BrowserState

ScrollView {
    id: newTabPage
    required property var browser
    property string targetTabId: ""
    readonly property string effectiveTabId: targetTabId.length > 0 ? targetTabId : browser.activeTabId
    readonly property var curEngine: BrowserState.findEngine(browser.searchEngineId)
    property bool addingShortcut: false
    property string newBmTitle: ""
    property string newBmUrl: ""

    clip: true
    contentWidth: availableWidth

    TapHandler {
        acceptedButtons: Qt.RightButton
        onTapped: function(eventPoint) {
            if (newTabPage.browser && typeof newTabPage.browser.openPageContextMenu === "function") {
                newTabPage.browser.openPageContextMenu(newTabPage, eventPoint.position.x, eventPoint.position.y);
            }
        }
    }

    Item {
        width: newTabPage.availableWidth
        height: Math.max(newTabPage.height - 2, ntpCol.implicitHeight + 64)

        ColumnLayout {
            id: ntpCol
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.verticalCenter: parent.verticalCenter
            width: Math.min(parent.width - 64, 720)
            spacing: 18

            Label {
                Layout.alignment: Qt.AlignHCenter
                text: newTabPage.browser.aiSandboxMode ? qsTr("AI 独立操作区 · 专属浏览器") : "MIPO Browser"
                color: newTabPage.browser.cText
                font.pixelSize: newTabPage.browser.aiSandboxMode ? 20 : 28
                font.bold: true
            }

            Label {
                visible: newTabPage.browser.aiSandboxMode
                Layout.alignment: Qt.AlignHCenter
                Layout.maximumWidth: 520
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.WordWrap
                text: qsTr("AI 工具仅在此独立区域内打开、点击、填写和截取网页，绝不干扰左侧您的个人浏览或主工作区。")
                color: newTabPage.browser.cMuted
                font.pixelSize: 13
            }

            // Engine switcher pills
            RowLayout {
                visible: !newTabPage.browser.aiSandboxMode
                Layout.alignment: Qt.AlignHCenter
                spacing: 6
                Repeater {
                    model: {
                        var _lang = typeof localeManager !== "undefined" ? localeManager.language : "";
                        return BrowserState.searchEngines(_lang);
                    }
                    delegate: Button {
                        required property var modelData
                        implicitHeight: 26; leftPadding: 11; rightPadding: 11
                        onClicked: {
                            newTabPage.browser.searchEngineId = modelData.id;
                            newTabPage.browser.saveBrowserState();
                        }
                        background: Rectangle {
                            radius: 13
                            color: newTabPage.browser.searchEngineId === modelData.id ? newTabPage.browser.cAccentBg : newTabPage.browser.cSurface
                            border.color: newTabPage.browser.searchEngineId === modelData.id ? newTabPage.browser.cAccent : newTabPage.browser.cBorder
                        }
                        contentItem: Label {
                            text: modelData.name
                            color: newTabPage.browser.searchEngineId === modelData.id ? newTabPage.browser.cAccent : newTabPage.browser.cText
                            font.pixelSize: 11; font.weight: Font.Medium
                            horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter
                        }
                    }
                }
            }

            // Omnibox Search Bar
            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                Rectangle {
                    Layout.fillWidth: true; implicitHeight: 46; radius: 23
                    color: newTabPage.browser.cSurface
                    border.color: homeUrlInput.activeFocus ? newTabPage.browser.cAccent : newTabPage.browser.cBorder
                    TextField {
                        id: homeUrlInput
                        anchors.fill: parent; anchors.leftMargin: 18; anchors.rightMargin: 18
                        verticalAlignment: TextInput.AlignVCenter
                        color: newTabPage.browser.cText; font.pixelSize: 14; selectByMouse: true
                        placeholderText: qsTr("使用 ") + newTabPage.curEngine.name + qsTr(" 搜索，或直接输入网址…")
                        placeholderTextColor: newTabPage.browser.cMuted
                        background: Item {}
                        onAccepted: {
                            if (text.trim().length > 0) {
                                newTabPage.browser.navigateTab(newTabPage.effectiveTabId, text);
                                text = "";
                            }
                        }
                    }
                }
                Button {
                    id: homeOpenBtn
                    text: qsTr("前往")
                    implicitHeight: 46; implicitWidth: 92
                    enabled: homeUrlInput.text.trim().length > 0
                    onClicked: {
                        newTabPage.browser.navigateTab(newTabPage.effectiveTabId, homeUrlInput.text);
                        homeUrlInput.text = "";
                    }
                    background: Rectangle { radius: 23; color: homeOpenBtn.enabled ? newTabPage.browser.cAccent : newTabPage.browser.cSurfaceAlt }
                    contentItem: Label {
                        text: homeOpenBtn.text; color: homeOpenBtn.enabled ? "#ffffff" : newTabPage.browser.cMuted
                        font.pixelSize: 13; font.bold: true; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter
                    }
                }
            }

            // Speed Dial / Bookmarks Grid
            ColumnLayout {
                visible: !newTabPage.browser.aiSandboxMode
                Layout.fillWidth: true
                spacing: 10

                RowLayout {
                    Layout.fillWidth: true
                    Label { text: qsTr("书签与常用站点"); color: newTabPage.browser.cMuted; font.pixelSize: 12; font.bold: true; Layout.fillWidth: true }
                    Button {
                        implicitHeight: 24; leftPadding: 9; rightPadding: 9
                        onClicked: newTabPage.addingShortcut = !newTabPage.addingShortcut
                        background: Rectangle { radius: 7; color: newTabPage.addingShortcut ? newTabPage.browser.cAccentBg : newTabPage.browser.cSurface; border.color: newTabPage.browser.cBorder }
                        contentItem: Label { text: newTabPage.addingShortcut ? qsTr("收起") : qsTr("+ 添加站点"); color: newTabPage.browser.cAccent; font.pixelSize: 11; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                    }
                }

                Rectangle {
                    visible: newTabPage.addingShortcut
                    Layout.fillWidth: true; implicitHeight: 46; radius: 10
                    color: newTabPage.browser.cSurface; border.color: newTabPage.browser.cAccent
                    RowLayout {
                        anchors.fill: parent; anchors.leftMargin: 10; anchors.rightMargin: 10; spacing: 8
                        TextField {
                            Layout.preferredWidth: 160; implicitHeight: 30; leftPadding: 8; rightPadding: 8
                            placeholderText: qsTr("站点名称"); placeholderTextColor: newTabPage.browser.cMuted
                            color: newTabPage.browser.cText; font.pixelSize: 12; text: newTabPage.newBmTitle
                            onTextChanged: newTabPage.newBmTitle = text
                            background: Rectangle { radius: 7; color: newTabPage.browser.cSurfaceAlt; border.color: newTabPage.browser.cBorder }
                        }
                        TextField {
                            Layout.fillWidth: true; implicitHeight: 30; leftPadding: 8; rightPadding: 8
                            placeholderText: qsTr("网址（如 https://example.com）"); placeholderTextColor: newTabPage.browser.cMuted
                            color: newTabPage.browser.cText; font.pixelSize: 12; text: newTabPage.newBmUrl
                            onTextChanged: newTabPage.newBmUrl = text
                            background: Rectangle { radius: 7; color: newTabPage.browser.cSurfaceAlt; border.color: newTabPage.browser.cBorder }
                        }
                        Button {
                            id: saveBmBtn
                            implicitHeight: 30; leftPadding: 12; rightPadding: 12
                            enabled: newTabPage.newBmUrl.trim().length > 0
                            onClicked: {
                                newTabPage.browser.addBookmarkEntry(newTabPage.newBmTitle, newTabPage.newBmUrl);
                                newTabPage.newBmTitle = ""; newTabPage.newBmUrl = ""; newTabPage.addingShortcut = false;
                            }
                            background: Rectangle { radius: 7; color: saveBmBtn.enabled ? newTabPage.browser.cAccent : newTabPage.browser.cSurfaceAlt }
                            contentItem: Label { text: qsTr("保存"); color: saveBmBtn.enabled ? "#ffffff" : newTabPage.browser.cMuted; font.pixelSize: 11; font.bold: true; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                        }
                    }
                }

                GridLayout {
                    Layout.fillWidth: true
                    columns: ntpCol.width < 520 ? 2 : 4
                    columnSpacing: 10; rowSpacing: 10
                    Repeater {
                        model: newTabPage.browser.bookmarks || []
                        delegate: Rectangle {
                            id: dialCard
                            required property var modelData
                            Layout.fillWidth: true; implicitHeight: 56; radius: 11
                            color: dialMa.containsMouse ? newTabPage.browser.cSurfaceAlt : newTabPage.browser.cSurface
                            border.color: dialMa.containsMouse ? newTabPage.browser.cAccent : newTabPage.browser.cBorder
                            MouseArea {
                                id: dialMa; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                                onClicked: newTabPage.browser.navigateTab(newTabPage.effectiveTabId, dialCard.modelData.url)
                            }
                            RowLayout {
                                anchors.fill: parent; anchors.leftMargin: 12; anchors.rightMargin: 10; spacing: 10
                                Rectangle {
                                    width: 30; height: 30; radius: 8; color: Qt.alpha(newTabPage.browser.cAccent, 0.16)
                                    Label {
                                        anchors.centerIn: parent
                                        text: String(dialCard.modelData.title || dialCard.modelData.url || "W").trim().slice(0, 1).toUpperCase()
                                        color: newTabPage.browser.cAccent; font.pixelSize: 13; font.bold: true
                                    }
                                }
                                ColumnLayout {
                                    Layout.fillWidth: true; spacing: 1
                                    Label { text: String(dialCard.modelData.title || dialCard.modelData.url); color: newTabPage.browser.cText; font.pixelSize: 12; font.bold: true; elide: Text.ElideRight; Layout.fillWidth: true }
                                    Label { text: newTabPage.browser.hostOf(String(dialCard.modelData.url || "")); color: newTabPage.browser.cMuted; font.pixelSize: 10; elide: Text.ElideRight; Layout.fillWidth: true }
                                }
                            }
                        }
                    }
                }
            }

            // Recent History Strip
            RowLayout {
                visible: !newTabPage.browser.aiSandboxMode && (newTabPage.browser.historyItems || []).length > 0
                Layout.fillWidth: true; spacing: 6
                Label { text: qsTr("最近访问："); color: newTabPage.browser.cMuted; font.pixelSize: 11 }
                Repeater {
                    model: (newTabPage.browser.historyItems || []).slice(0, 4)
                    delegate: Button {
                        id: histChipBtn
                        required property var modelData
                        implicitHeight: 26; leftPadding: 10; rightPadding: 10
                        Layout.maximumWidth: 150
                        onClicked: newTabPage.browser.navigateTab(newTabPage.effectiveTabId, modelData.url)
                        background: Rectangle { radius: 7; color: histChipBtn.hovered ? newTabPage.browser.cAccentBg : newTabPage.browser.cSurface; border.color: newTabPage.browser.cBorder }
                        contentItem: Label { text: String(modelData.title || modelData.url); color: newTabPage.browser.cText; font.pixelSize: 11; elide: Text.ElideRight }
                    }
                }
            }
        }
    }
}
