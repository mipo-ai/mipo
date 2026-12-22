import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Rectangle {
    id: drawer
    required property var browser

    color: browser.cSurface

    Rectangle { anchors.left: parent.left; anchors.right: parent.right; anchors.top: parent.top; height: 1; color: drawer.browser.cBorder }

    Timer {
        interval: 1500
        repeat: true
        running: drawer.visible && drawer.browser.webViewSupported
        onTriggered: drawer.browser.refreshActiveDebugLogs()
    }

    ColumnLayout {
        anchors.fill: parent; anchors.margins: 8; spacing: 6

        RowLayout {
            Layout.fillWidth: true; spacing: 8
            Button {
                id: consoleTabBtn
                text: qsTr("控制台") + " (" + drawer.browser.consoleEntries.length + ")"
                implicitHeight: 26; leftPadding: 10; rightPadding: 10
                onClicked: drawer.browser.debugTabIndex = 0
                background: Rectangle { radius: 6; color: drawer.browser.debugTabIndex === 0 ? drawer.browser.cAccentBg : drawer.browser.cSurfaceAlt }
                contentItem: Label { text: consoleTabBtn.text; color: drawer.browser.debugTabIndex === 0 ? drawer.browser.cAccent : drawer.browser.cText; font.pixelSize: 11 }
            }
            Button {
                id: networkTabBtn
                text: qsTr("网络") + " (" + drawer.browser.networkEntries.length + ")"
                implicitHeight: 26; leftPadding: 10; rightPadding: 10
                onClicked: drawer.browser.debugTabIndex = 1
                background: Rectangle { radius: 6; color: drawer.browser.debugTabIndex === 1 ? drawer.browser.cAccentBg : drawer.browser.cSurfaceAlt }
                contentItem: Label { text: networkTabBtn.text; color: drawer.browser.debugTabIndex === 1 ? drawer.browser.cAccent : drawer.browser.cText; font.pixelSize: 11 }
            }
            Item { Layout.fillWidth: true }
            Button {
                id: nativeDevToolsBtn
                visible: drawer.browser.webViewSupported
                text: qsTr("独立开发者工具 (F12)")
                implicitHeight: 24; leftPadding: 10; rightPadding: 10
                onClicked: drawer.browser.openDevTools(false)
                background: Rectangle { radius: 6; color: drawer.browser.cAccentBg; border.color: drawer.browser.cAccent }
                contentItem: Label { text: nativeDevToolsBtn.text; color: drawer.browser.cAccent; font.pixelSize: 11; font.weight: Font.Medium }
            }
            Button {
                id: debugRefreshBtn; text: qsTr("刷新"); implicitHeight: 24; leftPadding: 10; rightPadding: 10
                onClicked: drawer.browser.refreshActiveDebugLogs()
                background: Rectangle { radius: 6; color: drawer.browser.cSurfaceAlt; border.color: drawer.browser.cBorder }
                contentItem: Label { text: debugRefreshBtn.text; color: drawer.browser.cText; font.pixelSize: 11 }
            }
            Button {
                id: debugClearBtn; text: qsTr("清空"); implicitHeight: 24; leftPadding: 10; rightPadding: 10
                onClicked: {
                    drawer.browser.consoleEntries = [];
                    drawer.browser.networkEntries = [];
                    var v = drawer.browser.activeWebView();
                    if (v) drawer.browser.runViewScript(v, "window.__mipo.consoleLogs.length=0;window.__mipo.networkLogs.length=0;return true;", function() { drawer.browser.refreshActiveDebugLogs(); });
                }
                background: Rectangle { radius: 6; color: drawer.browser.cSurfaceAlt; border.color: drawer.browser.cBorder }
                contentItem: Label { text: debugClearBtn.text; color: drawer.browser.cText; font.pixelSize: 11 }
            }
            Button {
                id: debugCloseBtn; text: "✕"; implicitWidth: 24; implicitHeight: 24
                onClicked: drawer.browser.debugDrawerOpen = false
                background: Rectangle { radius: 6; color: debugCloseBtn.hovered ? drawer.browser.cSurfaceAlt : "transparent" }
                contentItem: Label { text: debugCloseBtn.text; color: drawer.browser.cMuted; font.pixelSize: 11; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
            }
        }

        ListView {
            id: debugListView
            Layout.fillWidth: true; Layout.fillHeight: true; clip: true
            model: drawer.browser.debugTabIndex === 0 ? drawer.browser.consoleEntries : drawer.browser.networkEntries
            delegate: Rectangle {
                required property var modelData
                width: debugListView.width; height: 24; color: "transparent"
                RowLayout {
                    anchors.fill: parent; anchors.leftMargin: 6; anchors.rightMargin: 6; spacing: 8
                    Label {
                        visible: drawer.browser.debugTabIndex === 0
                        text: "[" + String(modelData.level || "log") + "] " + String(modelData.text || "")
                        color: modelData.level === "error" ? drawer.browser.cDanger : (modelData.level === "warn" ? drawer.browser.cAccent : drawer.browser.cText)
                        font.family: Qt.platform.os === "osx" ? "Menlo" : (Qt.platform.os === "windows" ? "Consolas" : "monospace")
                        font.pixelSize: 11; elide: Text.ElideRight; Layout.fillWidth: true
                    }
                    Label {
                        visible: drawer.browser.debugTabIndex === 1
                        text: String(modelData.method || "GET") + " " + String(modelData.status || "...") + " · " + String(modelData.url || "") + " (" + String(modelData.duration_ms || 0) + "ms)"
                        color: Number(modelData.status || 0) >= 400 ? drawer.browser.cDanger : drawer.browser.cText
                        font.family: Qt.platform.os === "osx" ? "Menlo" : (Qt.platform.os === "windows" ? "Consolas" : "monospace")
                        font.pixelSize: 11; elide: Text.ElideRight; Layout.fillWidth: true
                    }
                }
            }
        }

        // Interactive JS Console Input (Console tab)
        Rectangle {
            visible: drawer.browser.debugTabIndex === 0
            Layout.fillWidth: true
            Layout.preferredHeight: 30
            radius: 6
            color: drawer.browser.cSurfaceAlt
            border.color: consoleInput.activeFocus ? drawer.browser.cAccent : drawer.browser.cBorder
            RowLayout {
                anchors.fill: parent; anchors.leftMargin: 8; anchors.rightMargin: 8; spacing: 6
                Label { text: ">"; color: drawer.browser.cAccent; font.family: Qt.platform.os === "osx" ? "Menlo" : "Consolas"; font.pixelSize: 12; font.bold: true }
                TextField {
                    id: consoleInput
                    Layout.fillWidth: true
                    verticalAlignment: TextInput.AlignVCenter
                    color: drawer.browser.cText
                    font.family: Qt.platform.os === "osx" ? "Menlo" : (Qt.platform.os === "windows" ? "Consolas" : "monospace")
                    font.pixelSize: 11
                    selectByMouse: true
                    placeholderText: qsTr("输入 JavaScript 表达式并按回车执行（如 document.title）…")
                    placeholderTextColor: drawer.browser.cMuted
                    background: Item {}
                    onAccepted: {
                        var expr = text.trim();
                        if (!expr) return;
                        text = "";
                        drawer.browser.evaluateConsoleExpression(expr);
                    }
                }
            }
        }
    }
}
