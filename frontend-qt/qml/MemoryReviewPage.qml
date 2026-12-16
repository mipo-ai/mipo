import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Item {
    id: page

    property bool signedIn: false
    property var reviews: []
    property var pendingTranslation: []
    property var hostResults: ({})
    property string lastHostMethod: ""

    signal resolveRequested(var reviewId, string resolution)
    signal recordSelected(var record)
    signal refreshRequested()
    signal routeRequested(string route)
    signal hostRequested(string method, var payload)

    function reviewLabel(value) {
        if (value === "duplicate") return qsTr("可能重复");
        if (value === "conflict") return qsTr("内容冲突");
        if (value === "offline" || value === "offline_conflict") return qsTr("离线冲突");
        if (value === "unhelpful") return qsTr("反馈需改进");
        return value || qsTr("待审查");
    }

    function reviewTone(value) {
        if (value === "duplicate") return "purple";
        if (value === "unhelpful") return "warning";
        if (value === "conflict" || value === "offline" || value === "offline_conflict") return "danger";
        return "accent";
    }

    function reviewScoreText(item) {
        if (!item || item.score === undefined || item.score === null) return "";
        if (item.kind === "unhelpful") return qsTr("负面反馈 ") + Math.round(Number(item.score)) + qsTr(" 次");
        return qsTr("相似度 ") + Math.round(Number(item.score) * 100) + "%";
    }

    function offlineItems() {
        var result = page.hostResults && page.hostResults["memory.offline_rejected"];
        return result && result.rejected ? result.rejected : [];
    }

    Rectangle { anchors.fill: parent; color: themeManager.colors.canvas }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: Math.min(28, Math.max(0, Math.min(parent.width, parent.height) / 4))
        spacing: 16

        RowLayout {
            Layout.fillWidth: true
            spacing: 10
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 4
                Label { text: qsTr("审查中心"); color: themeManager.colors.text; font.pixelSize: 26; font.bold: true }
                Label { text: qsTr("重复、冲突和离线拒绝都保留真实处理结果"); color: themeManager.colors.muted; font.pixelSize: 13 }
            }
            MipoButton { text: qsTr("待翻译 (") + page.pendingTranslation.length + ")"; onClicked: page.routeRequested("memory.translate") }
            MipoButton { text: qsTr("读取离线拒绝"); onClicked: page.hostRequested("memory.offline_rejected", {}) }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: 12
            Repeater {
                model: [
                    {label: qsTr("待处理审查"), value: page.reviews.length, icon: "warning", color: themeManager.colors.accent},
                    {label: qsTr("可能重复"), value: page.reviews.filter(function(item) { return item.kind === "duplicate"; }).length, icon: "layers", color: themeManager.colors.purple},
                    {label: qsTr("冲突 / 拒绝"), value: page.reviews.filter(function(item) { return item.kind !== "duplicate"; }).length, icon: "shield", color: themeManager.colors.danger}
                ]
                delegate: MipoCard {
                    required property var modelData
                    Layout.fillWidth: true
                    Layout.preferredHeight: 86
                    elevated: true
                    radius: 14
                    RowLayout {
                        anchors.fill: parent
                        anchors.margins: 16
                        spacing: 12
                        Rectangle {
                            Layout.preferredWidth: 38; Layout.preferredHeight: 38; radius: 10
                            color: Qt.alpha(modelData.color, themeManager.dark ? 0.16 : 0.12)
                            Icon { anchors.centerIn: parent; name: modelData.icon; size: 18; color: modelData.color }
                        }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2
                            Label { text: modelData.label; color: themeManager.colors.muted; font.pixelSize: 12 }
                            Label { text: modelData.value; color: modelData.color; font.pixelSize: 24; font.bold: true }
                        }
                    }
                }
            }
        }

        MipoCard {
            Layout.fillWidth: true
            Layout.fillHeight: true
            ScrollView {
                id: reviewScroll
                anchors.fill: parent
                anchors.margins: 18
                clip: true
                contentWidth: availableWidth
                ColumnLayout {
                    width: reviewScroll.availableWidth
                    spacing: 14

                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.topMargin: 48
                        visible: page.reviews.length === 0
                        spacing: 8
                        Icon { Layout.alignment: Qt.AlignHCenter; name: "checkbox"; size: 32; color: themeManager.colors.success; opacity: 0.7 }
                        Label { Layout.alignment: Qt.AlignHCenter; text: qsTr("当前没有待处理审查"); color: themeManager.colors.muted; font.pixelSize: 14 }
                    }

                    Repeater {
                        model: page.reviews
                        delegate: MipoCard {
                            required property var modelData
                            Layout.fillWidth: true
                            implicitHeight: revCol.implicitHeight + 32
                            elevated: true
                            radius: 14
                            ColumnLayout {
                                id: revCol
                                anchors.fill: parent
                                anchors.margins: 16
                                spacing: 12
                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: 8
                                    MipoBadge { text: page.reviewLabel(modelData.kind); tone: page.reviewTone(modelData.kind); dot: true }
                                    MipoBadge {
                                        visible: modelData.score !== undefined
                                        text: page.reviewScoreText(modelData)
                                        tone: modelData.kind === "unhelpful" ? "warning" : "info"
                                        compact: true
                                    }
                                    Item { Layout.fillWidth: true }
                                }
                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: 12
                                    Rectangle {
                                        Layout.fillWidth: true
                                        implicitHeight: firstCol.implicitHeight + 24
                                        radius: 11
                                        color: themeManager.colors.surface
                                        border.color: themeManager.colors.border
                                        ColumnLayout {
                                            id: firstCol
                                            anchors.fill: parent
                                            anchors.margins: 12
                                            spacing: 6
                                            RowLayout {
                                                Layout.fillWidth: true
                                                MipoBadge { text: qsTr("原记录"); tone: "neutral"; compact: true }
                                                Item { Layout.fillWidth: true }
                                                MipoButton { flat: true; implicitHeight: 28; text: qsTr("打开"); enabled: modelData.first !== null && modelData.first !== undefined; onClicked: page.recordSelected(modelData.first) }
                                            }
                                            Label { text: modelData.first ? (modelData.first.title || qsTr("未命名")) : qsTr("无原记录"); color: themeManager.colors.text; font.pixelSize: 14; font.weight: Font.DemiBold; elide: Text.ElideRight; Layout.fillWidth: true }
                                            Label { text: modelData.first ? (modelData.first.summary || modelData.first.body || "") : ""; color: themeManager.colors.muted; font.pixelSize: 12; elide: Text.ElideRight; Layout.fillWidth: true }
                                        }
                                    }
                                    Rectangle {
                                        Layout.fillWidth: true
                                        implicitHeight: secondCol.implicitHeight + 24
                                        radius: 11
                                        color: themeManager.colors.surface
                                        border.color: themeManager.colors.accentBorder
                                        ColumnLayout {
                                            id: secondCol
                                            anchors.fill: parent
                                            anchors.margins: 12
                                            spacing: 6
                                            RowLayout {
                                                Layout.fillWidth: true
                                                MipoBadge { text: qsTr("候选记录"); tone: "accent"; compact: true }
                                                Item { Layout.fillWidth: true }
                                                MipoButton { flat: true; implicitHeight: 28; text: qsTr("打开"); enabled: modelData.second !== null && modelData.second !== undefined; onClicked: page.recordSelected(modelData.second) }
                                            }
                                            Label { text: modelData.second ? (modelData.second.title || qsTr("未命名")) : qsTr("无候选记录"); color: themeManager.colors.text; font.pixelSize: 14; font.weight: Font.DemiBold; elide: Text.ElideRight; Layout.fillWidth: true }
                                            Label { text: modelData.second ? (modelData.second.summary || modelData.second.body || "") : (modelData.detail || ""); color: themeManager.colors.muted; font.pixelSize: 12; elide: Text.ElideRight; Layout.fillWidth: true }
                                        }
                                    }
                                }
                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: 8
                                    Item { Layout.fillWidth: true }
                                    MipoButton { visible: modelData.second !== null && modelData.second !== undefined; variant: "primary"; text: qsTr("合并"); onClicked: page.resolveRequested(modelData.id, "merge") }
                                    MipoButton { visible: modelData.second !== null && modelData.second !== undefined; text: qsTr("替代"); onClicked: page.resolveRequested(modelData.id, "supersede") }
                                    MipoButton { flat: true; text: qsTr("忽略"); onClicked: page.resolveRequested(modelData.id, "ignore") }
                                }
                            }
                        }
                    }

                    Rectangle {
                        visible: page.offlineItems().length > 0
                        Layout.fillWidth: true
                        implicitHeight: offlineCol.implicitHeight + 28
                        radius: 12
                        color: themeManager.colors.warningSurface
                        border.color: themeManager.colors.warningBorder
                        ColumnLayout {
                            id: offlineCol
                            anchors.fill: parent
                            anchors.margins: 14
                            spacing: 7
                            Label { text: qsTr("离线拒绝记录"); color: themeManager.colors.warning; font.pixelSize: 14; font.bold: true }
                            Repeater {
                                model: page.offlineItems().slice(0, 5)
                                delegate: Label {
                                    text: (modelData.tool || "memory") + " · " + (modelData.code || "OFFLINE") + " · " + (modelData.message || qsTr("请求被拒绝"))
                                    color: themeManager.colors.textSecondary
                                    font.pixelSize: 12
                                    elide: Text.ElideRight
                                    Layout.fillWidth: true
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
