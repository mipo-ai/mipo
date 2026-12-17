import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Effects

Rectangle {
    id: dialog

    property bool open: false
    property bool loading: false
    property string recordTitle: ""
    property var entries: []

    signal closed()
    signal revertSnapshotRequested(string snapshotId)

    visible: open
    anchors.fill: parent
    z: 32
    color: themeManager.colors.overlay

    Shortcut {
        enabled: dialog.open
        sequences: [StandardKey.Cancel]
        onActivated: dialog.closeDialog()
    }

    function closeDialog() {
        open = false;
        closed();
    }

    function normalizedEntries() {
        var raw = dialog.entries;
        if (!raw || typeof raw !== "object" || typeof raw.length !== "number") return [];
        var list = [];
        for (var i = 0; i < raw.length; i++) list.push(raw[i]);
        return list;
    }

    function formatTime(value) {
        if (!value) return qsTr("未知时间");
        var numeric = Number(value);
        var date = isNaN(numeric) ? new Date(value) : new Date(numeric);
        if (isNaN(date.getTime())) return String(value);
        return Qt.formatDateTime(date, "yyyy-MM-dd HH:mm:ss");
    }

    function snapshotOf(entry) {
        return entry && entry.snapshot && typeof entry.snapshot === "object" ? entry.snapshot : ({});
    }

    MouseArea {
        anchors.fill: parent
        onClicked: dialog.closeDialog()
    }

    Rectangle {
        width: Math.min(760, parent.width - 48)
        height: Math.min(620, parent.height - 48)
        anchors.centerIn: parent
        radius: 18
        color: themeManager.colors.surfaceElevated
        border.color: themeManager.colors.borderStrong
        border.width: 1

        layer.enabled: true
        layer.effect: MultiEffect {
            shadowEnabled: true
            shadowColor: themeManager.colors.shadow
            shadowBlur: 0.65
            shadowVerticalOffset: 14
        }

        MouseArea {
            anchors.fill: parent
            onClicked: {}
        }

        ColumnLayout {
            anchors.fill: parent
            anchors.margins: 24
            spacing: 14

            RowLayout {
                Layout.fillWidth: true
                spacing: 10
                Icon { name: "history"; size: 20; color: themeManager.colors.accent }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2
                    RowLayout {
                        spacing: 8
                        Label {
                            text: qsTr("记忆版本历史")
                            color: themeManager.colors.text
                            font.pixelSize: 20
                            font.bold: true
                        }
                        MipoBadge {
                            text: dialog.normalizedEntries().length + qsTr(" 个版本")
                            tone: "info"
                            compact: true
                        }
                    }
                    Label {
                        visible: dialog.recordTitle.length > 0
                        text: dialog.recordTitle
                        color: themeManager.colors.muted
                        font.pixelSize: 12
                        elide: Text.ElideRight
                        Layout.fillWidth: true
                    }
                }
                MipoButton {
                    text: "×"
                    flat: true
                    implicitWidth: 32
                    implicitHeight: 32
                    leftPadding: 0
                    rightPadding: 0
                    onClicked: dialog.closeDialog()
                }
            }

            Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.border }

            Item {
                Layout.fillWidth: true
                Layout.fillHeight: true

                ListView {
                    id: historyList
                    anchors.fill: parent
                    clip: true
                    spacing: 10
                    model: dialog.normalizedEntries()
                    delegate: Rectangle {
                        id: entryCard
                        required property var modelData
                        readonly property var snap: dialog.snapshotOf(modelData)
                        width: ListView.view.width
                        implicitHeight: entryCol.implicitHeight + 24
                        height: implicitHeight
                        radius: 12
                        color: themeManager.colors.surfaceRaised
                        border.color: themeManager.colors.border

                        ColumnLayout {
                            id: entryCol
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.top: parent.top
                            anchors.margins: 12
                            spacing: 6

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 6
                                MipoBadge {
                                    text: "v" + (entryCard.modelData.version !== undefined ? entryCard.modelData.version : "?")
                                    tone: "accent"
                                    compact: true
                                }
                                MipoBadge {
                                    visible: Boolean(entryCard.snap.verification || entryCard.snap.status)
                                    text: String(entryCard.snap.verification || entryCard.snap.status || "")
                                    tone: (entryCard.snap.verification === "verified" || entryCard.snap.status === "verified") ? "success" : "neutral"
                                    compact: true
                                }
                                MipoBadge {
                                    visible: Boolean(entryCard.modelData.agent)
                                    text: qsTr("来源：") + String(entryCard.modelData.agent || "")
                                    tone: "neutral"
                                    compact: true
                                }
                                Item { Layout.fillWidth: true }
                                Label {
                                    text: dialog.formatTime(entryCard.modelData.at)
                                    color: themeManager.colors.faint
                                    font.pixelSize: 11
                                }
                                MipoButton {
                                    visible: Boolean(entryCard.modelData.can_revert && entryCard.modelData.snapshot_id)
                                    flat: true
                                    implicitHeight: 26
                                    text: qsTr("撤销此快照")
                                    onClicked: dialog.revertSnapshotRequested(String(entryCard.modelData.snapshot_id || ""))
                                }
                            }

                            Label {
                                visible: Boolean(entryCard.modelData.note)
                                text: qsTr("变更说明：") + String(entryCard.modelData.note || "")
                                color: themeManager.colors.accentText
                                font.pixelSize: 12
                                wrapMode: Text.WordWrap
                                Layout.fillWidth: true
                            }

                            Label {
                                text: String(entryCard.snap.title || entryCard.snap.name || qsTr("历史快照"))
                                color: themeManager.colors.text
                                font.pixelSize: 14
                                font.weight: Font.DemiBold
                                wrapMode: Text.WordWrap
                                Layout.fillWidth: true
                            }

                            Label {
                                visible: Boolean(entryCard.snap.summary || entryCard.snap.description)
                                text: String(entryCard.snap.summary || entryCard.snap.description || "")
                                color: themeManager.colors.textSecondary
                                font.pixelSize: 12
                                wrapMode: Text.WordWrap
                                Layout.fillWidth: true
                            }

                            Rectangle {
                                visible: Boolean(entryCard.snap.body)
                                Layout.fillWidth: true
                                implicitHeight: Math.min(140, bodyPreview.implicitHeight + 16)
                                radius: 8
                                color: themeManager.colors.input
                                border.color: themeManager.colors.borderSubtle
                                ScrollView {
                                    anchors.fill: parent
                                    anchors.margins: 8
                                    clip: true
                                    Label {
                                        id: bodyPreview
                                        width: parent.width
                                        text: String(entryCard.snap.body || "")
                                        color: themeManager.colors.muted
                                        font.pixelSize: 12
                                        wrapMode: Text.WordWrap
                                        lineHeight: 1.4
                                    }
                                }
                            }
                        }
                    }
                }

                MipoLoadingOverlay {
                    anchors.fill: parent
                    active: dialog.loading
                    compact: true
                    orbSize: 112
                    title: qsTr("正在加载版本历史…")
                    subtitle: qsTr("正在拉取历史快照时间线")
                }

                ColumnLayout {
                    anchors.centerIn: parent
                    visible: !dialog.loading && dialog.normalizedEntries().length === 0
                    spacing: 8
                    Icon { Layout.alignment: Qt.AlignHCenter; name: "history"; size: 30; color: themeManager.colors.faint }
                    Label { Layout.alignment: Qt.AlignHCenter; text: qsTr("暂无历史版本记录"); color: themeManager.colors.muted; font.pixelSize: 14 }
                    Label { Layout.alignment: Qt.AlignHCenter; text: qsTr("首次创建后发生修改、合并或翻译时会自动保留历史快照。"); color: themeManager.colors.faint; font.pixelSize: 12 }
                }
            }

            Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.border }

            RowLayout {
                Layout.fillWidth: true
                Label {
                    text: qsTr("历史快照按时间倒序展示（最多 100 条），由 MIPO 记忆引擎提供。")
                    color: themeManager.colors.faint
                    font.pixelSize: 12
                    Layout.fillWidth: true
                }
                MipoButton { variant: "primary"; text: qsTr("关闭"); onClicked: dialog.closeDialog() }
            }
        }
    }
}
