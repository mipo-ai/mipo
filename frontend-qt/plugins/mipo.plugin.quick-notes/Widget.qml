import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Rectangle {
    id: notesWidget
    property var widgetMeta: ({})
    property var invokeTool: null
    property var noteItems: []
    property string draftText: ""
    property bool loadedOnce: false
    property bool alive: true

    function syncList() {
        if (typeof invokeTool !== "function" || !notesWidget.alive) return;
        invokeTool("plugin.quick_notes.note", ({ action: "list" }), function(res) {
            if (!notesWidget || !notesWidget.alive) return;
            if (res && res.items) {
                notesWidget.noteItems = res.items;
            }
        });
    }

    Component.onCompleted: {
        loadedOnce = true;
        Qt.callLater(syncList);
    }
    Component.onDestruction: alive = false

    implicitHeight: mainCol.implicitHeight + 24
    radius: themeManager.cardRadius
    color: themeManager.colors.surface
    border.width: themeManager.cardBorderWidth
    border.color: themeManager.colors.border

    ColumnLayout {
        id: mainCol
        anchors.fill: parent
        anchors.margins: 12
        spacing: 8

        RowLayout {
            Layout.fillWidth: true
            spacing: 8

            Rectangle {
                width: 8
                height: 8
                radius: 4
                color: themeManager.colors.accent
            }

            Label {
                text: qsTr("随手灵感便签")
                color: themeManager.colors.text
                font.pixelSize: 13
                font.bold: true
                Layout.fillWidth: true
                elide: Text.ElideRight
            }

            Label {
                text: String(notesWidget.noteItems.length) + qsTr(" 条")
                color: themeManager.colors.accentText
                font.pixelSize: 11
                font.weight: Font.DemiBold
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: 6

            TextField {
                id: draftField
                Layout.fillWidth: true
                implicitHeight: 30
                leftPadding: 10
                rightPadding: 10
                font.pixelSize: 12
                color: themeManager.colors.text
                placeholderText: qsTr("输入一条灵感或待办，供 AI 随时通过 MCP 读取…")
                placeholderTextColor: themeManager.colors.muted
                text: notesWidget.draftText
                onTextChanged: notesWidget.draftText = text
                onAccepted: addBtn.clicked()
                background: Rectangle {
                    radius: 7
                    color: themeManager.colors.input
                    border.width: 1
                    border.color: draftField.activeFocus ? themeManager.colors.accent : themeManager.colors.border
                }
            }

            Button {
                id: addBtn
                implicitHeight: 30
                leftPadding: 10
                rightPadding: 10
                enabled: notesWidget.draftText.trim().length > 0
                onClicked: {
                    if (typeof notesWidget.invokeTool !== "function") return;
                    var pendingText = notesWidget.draftText.trim();
                    if (pendingText.length === 0) return;
                    notesWidget.invokeTool("plugin.quick_notes.note", ({ action: "add", value: pendingText }), function(res) {
                        if (!notesWidget || !notesWidget.alive) return;
                        if (res && res.items) {
                            notesWidget.noteItems = res.items;
                            notesWidget.draftText = "";
                        }
                    });
                }
                background: Rectangle {
                    radius: 7
                    color: addBtn.enabled
                        ? (addBtn.hovered ? themeManager.colors.accentHover : themeManager.colors.accent)
                        : themeManager.colors.surfaceMuted
                }
                contentItem: Label {
                    text: qsTr("记录")
                    color: addBtn.enabled ? "#FFFFFF" : themeManager.colors.muted
                    font.pixelSize: 11
                    font.weight: Font.DemiBold
                    horizontalAlignment: Text.AlignHCenter
                    verticalAlignment: Text.AlignVCenter
                }
            }
        }

        ColumnLayout {
            visible: notesWidget.noteItems.length > 0
            Layout.fillWidth: true
            spacing: 4

            Repeater {
                model: notesWidget.noteItems.slice(0, 3)
                delegate: RowLayout {
                    required property var modelData
                    Layout.fillWidth: true
                    spacing: 6
                    Label {
                        text: "• " + String((modelData && modelData.value) || "")
                        color: themeManager.colors.textSecondary
                        font.pixelSize: 11
                        elide: Text.ElideRight
                        Layout.fillWidth: true
                    }
                }
            }
        }
    }
}
