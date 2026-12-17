import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Rectangle {
    id: findBar
    required property var browser

    height: 38
    color: browser.cSurfaceAlt

    function focusInput() {
        findField.forceActiveFocus();
        findField.selectAll();
    }

    Rectangle { anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom; height: 1; color: findBar.browser.cBorder }

    RowLayout {
        anchors.fill: parent; anchors.leftMargin: 12; anchors.rightMargin: 12; spacing: 8

        Label { text: qsTr("页内查找:"); color: findBar.browser.cText; font.pixelSize: 12; font.bold: true }

        Rectangle {
            Layout.preferredWidth: 240; implicitHeight: 26; radius: 7
            color: findBar.browser.cSurface; border.color: findField.activeFocus ? findBar.browser.cAccent : findBar.browser.cBorder
            TextField {
                id: findField; anchors.fill: parent; anchors.leftMargin: 10; anchors.rightMargin: 10
                verticalAlignment: TextInput.AlignVCenter; color: findBar.browser.cText; font.pixelSize: 12
                placeholderText: qsTr("输入关键词 (⌘F)…"); placeholderTextColor: findBar.browser.cMuted
                text: findBar.browser.findQuery; selectByMouse: true; background: Item {}
                onTextChanged: { findBar.browser.findQuery = text; findBar.browser.findInActiveTab(true); }
                onAccepted: findBar.browser.findInActiveTab(true)
            }
        }

        Label {
            visible: findBar.browser.findQuery.length > 0
            text: findBar.browser.findStatusText
            color: findBar.browser.cMuted; font.pixelSize: 11
        }

        Button {
            id: findPrevBtn
            implicitWidth: 26; implicitHeight: 24; enabled: findBar.browser.findQuery.length > 0
            onClicked: findBar.browser.findInActiveTab(false)
            background: Rectangle { radius: 6; color: findPrevBtn.hovered && findPrevBtn.enabled ? findBar.browser.cSurface : "transparent"; border.color: findBar.browser.cBorder }
            contentItem: Label { text: "↑"; color: findPrevBtn.enabled ? findBar.browser.cText : findBar.browser.cMuted; font.pixelSize: 12; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
        }
        Button {
            id: findNextBtn
            implicitWidth: 26; implicitHeight: 24; enabled: findBar.browser.findQuery.length > 0
            onClicked: findBar.browser.findInActiveTab(true)
            background: Rectangle { radius: 6; color: findNextBtn.hovered && findNextBtn.enabled ? findBar.browser.cSurface : "transparent"; border.color: findBar.browser.cBorder }
            contentItem: Label { text: "↓"; color: findNextBtn.enabled ? findBar.browser.cText : findBar.browser.cMuted; font.pixelSize: 12; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
        }
        Button {
            id: findCloseBtn
            implicitHeight: 24; leftPadding: 10; rightPadding: 10
            onClicked: findBar.browser.closeFindBar()
            background: Rectangle { radius: 6; color: findCloseBtn.hovered ? findBar.browser.cSurface : "transparent"; border.color: findBar.browser.cBorder }
            contentItem: Label { text: qsTr("关闭"); color: findBar.browser.cText; font.pixelSize: 11; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
        }

        Item { Layout.fillWidth: true }
    }
}
