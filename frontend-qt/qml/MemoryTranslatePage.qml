import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "LocaleStrings.js" as Strings

Item {
    id: page
    property bool signedIn: false
    property var records: []
    property int total: 0
    property int currentPage: 0
    property bool loading: false
    property var catalog: localeManager.catalog

    signal recordSelected(var record)
    signal translationRequested(var record)
    signal refreshRequested()
    signal pageRequested(int page)
    function tr(key, fallback) { return Strings.text(page.catalog, key, fallback); }

    Rectangle { anchors.fill: parent; color: themeManager.colors.canvas }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: Math.min(28, Math.max(0, Math.min(parent.width, parent.height) / 4))
        spacing: 16

        RowLayout {
            Layout.fillWidth: true
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 4
                RowLayout {
                    spacing: 10
                    Label { text: page.tr("translate.title", "待翻译记忆"); color: themeManager.colors.text; font.pixelSize: 26; font.bold: true }
                    MipoBadge {
                        text: page.loading ? qsTr("加载中…") : (page.total + qsTr(" 条待处理"))
                        tone: page.total > 0 ? "warning" : "success"
                    }
                }
                Label {
                    text: page.tr("translate.description", "非英文记忆可在此提交英文版本；原始语言记忆会安全保留。")
                    color: themeManager.colors.muted
                    font.pixelSize: 13
                    wrapMode: Text.WordWrap
                    Layout.fillWidth: true
                }
            }
        }

        MipoCard {
            Layout.fillWidth: true
            Layout.fillHeight: true

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: 16
                spacing: 12

                ListView {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    clip: true
                    spacing: 8
                    model: page.records
                    delegate: Rectangle {
                        required property var modelData
                        width: ListView.view.width
                        height: 86
                        radius: 12
                        color: translationMouse.containsMouse ? themeManager.colors.hover : themeManager.colors.surfaceRaised
                        border.color: translationMouse.containsMouse ? themeManager.colors.borderStrong : themeManager.colors.border
                        Behavior on color { enabled: !themeManager.reducedMotion; ColorAnimation { duration: 120 } }

                        MouseArea {
                            id: translationMouse
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: page.recordSelected(modelData)
                        }

                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: 14
                            anchors.rightMargin: 14
                            spacing: 12
                            Rectangle {
                                Layout.preferredWidth: 38; Layout.preferredHeight: 38; radius: 10
                                color: themeManager.colors.warningSurface
                                border.color: themeManager.colors.warningBorder
                                Icon { anchors.centerIn: parent; name: "reader"; size: 17; color: themeManager.colors.warning }
                            }
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 4
                                RowLayout {
                                    spacing: 6
                                    Label { text: modelData.title || qsTr("未命名记忆"); color: themeManager.colors.text; font.pixelSize: 14; font.weight: Font.DemiBold; elide: Text.ElideRight; Layout.fillWidth: true }
                                    MipoBadge { text: modelData.kind || "memory"; tone: "accent"; compact: true }
                                    MipoBadge { text: modelData.project || qsTr("全局"); tone: "neutral"; compact: true }
                                }
                                Label { text: modelData.summary || modelData.body || qsTr("等待补充英文版本"); color: themeManager.colors.muted; font.pixelSize: 12; elide: Text.ElideRight; Layout.fillWidth: true }
                            }
                            MipoButton { text: qsTr("查看详情"); onClicked: page.recordSelected(modelData) }
                            MipoButton { variant: "primary"; text: qsTr("编辑翻译"); onClicked: page.translationRequested(modelData) }
                        }
                    }

                    MipoLoadingOverlay {
                        anchors.fill: parent
                        showDelayMs: page.records.length > 0 ? 260 : 120
                        active: page.loading
                        dimBackground: page.records.length > 0
                        orbSize: 132
                        title: qsTr("正在加载待翻译记忆…")
                        subtitle: qsTr("正在检索需要补充英文版本的记录")
                    }

                    ColumnLayout {
                        anchors.centerIn: parent
                        visible: page.records.length === 0 && !page.loading
                        spacing: 8
                        Icon { Layout.alignment: Qt.AlignHCenter; name: "checkbox"; size: 30; color: themeManager.colors.success; opacity: 0.7 }
                        Label { Layout.alignment: Qt.AlignHCenter; text: qsTr("没有待翻译记忆"); color: themeManager.colors.muted; font.pixelSize: 14 }
                    }
                }

                Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

                RowLayout {
                    Layout.fillWidth: true
                    MipoButton { text: qsTr("上一页"); iconName: "back"; enabled: page.currentPage > 0 && !page.loading; onClicked: page.pageRequested(page.currentPage - 1) }
                    Label { text: qsTr("第 ") + (page.currentPage + 1) + qsTr(" 页 · 每页 20 条"); color: themeManager.colors.muted; font.pixelSize: 12; Layout.fillWidth: true; horizontalAlignment: Text.AlignHCenter }
                    MipoButton { text: qsTr("下一页"); iconName: "forward"; enabled: page.total > (page.currentPage + 1) * 20 && !page.loading; onClicked: page.pageRequested(page.currentPage + 1) }
                }
            }
        }
    }
}
