import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

ColumnLayout {
    id: tabRoot
    required property var page

    Layout.fillWidth: true
    spacing: 14

    RowLayout {
        Layout.fillWidth: true
        spacing: 8
        Label { text: qsTr("商店应用"); color: themeManager.colors.text; font.pixelSize: 17; font.bold: true }
        MipoBadge {
            visible: tabRoot.page.storeCatalogApps().length > 0
            text: tabRoot.page.filteredCatalogApps().length + " / " + tabRoot.page.storeCatalogApps().length + qsTr(" 个可安装")
            tone: "info"
            compact: true
        }
        Label { text: qsTr("安装后将出现在「已安装应用」中，支持更新、在窗口内打开或设为启动默认"); color: themeManager.colors.muted; font.pixelSize: 12 }
        Item { Layout.fillWidth: true }
    }

    RowLayout {
        visible: tabRoot.page.storeCatalogApps().length > 0
        Layout.fillWidth: true
        spacing: 8
        MipoButton {
            objectName: "installSelectedButton"
            text: tabRoot.page.tr("apps.installSelected", "安装所选") + " (" + tabRoot.page.selectedInstallIds.length + ")"
            enabled: tabRoot.page.selectedInstallIds.length > 0
            variant: "primary"
            onClicked: tabRoot.page.installSelectedApps()
        }
        MipoButton {
            visible: tabRoot.page.selectedInstallIds.length > 0
            text: tabRoot.page.tr("apps.clearSelection", "清空选择")
            onClicked: tabRoot.page.selectedInstallIds = []
        }
        Item { Layout.fillWidth: true }
    }

    Item {
        visible: tabRoot.page.catalogLoading && tabRoot.page.filteredCatalogApps().length === 0
        Layout.fillWidth: true
        Layout.preferredHeight: 240
        MipoLoadingOverlay {
            anchors.fill: parent
            active: tabRoot.page.catalogLoading && tabRoot.page.filteredCatalogApps().length === 0
            compact: true
            orbSize: 118
            title: qsTr("正在连接 MIPO 应用市场…")
            subtitle: qsTr("正在获取官方与社区应用目录")
        }
    }

    MipoCard {
        visible: !tabRoot.page.catalogLoading && tabRoot.page.filteredCatalogApps().length === 0
        Layout.fillWidth: true
        Layout.preferredHeight: Math.max(128, catalogStateCol.implicitHeight + 44)
        ColumnLayout {
            id: catalogStateCol
            width: parent.width - 48
            anchors.centerIn: parent
            spacing: 8
            Label {
                Layout.fillWidth: true
                horizontalAlignment: Text.AlignHCenter
                text: (tabRoot.page.catalogError.length > 0 && tabRoot.page.storeCatalogApps().length === 0)
                    ? qsTr("无法读取远端应用目录")
                    : (tabRoot.page.storeCatalogApps().length === 0 && tabRoot.page.searchQuery.trim().length === 0 && tabRoot.page.activeCategory === "all"
                        ? qsTr("商店应用已全部安装")
                        : (tabRoot.page.activeCategory !== "all" && tabRoot.page.searchQuery.trim().length === 0
                            ? (qsTr("当前分类「") + tabRoot.page.categoryLabelById(tabRoot.page.activeCategory) + qsTr("」下暂无未安装应用"))
                            : qsTr("商店应用目录中没有匹配筛选条件的应用")))
                color: themeManager.colors.text
                font.pixelSize: 15
                font.bold: true
            }
            Label {
                Layout.fillWidth: true
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.WordWrap
                text: (tabRoot.page.catalogError.length > 0 && tabRoot.page.storeCatalogApps().length === 0)
                    ? tabRoot.page.catalogError
                    : (tabRoot.page.storeCatalogApps().length === 0 && tabRoot.page.searchQuery.trim().length === 0 && tabRoot.page.activeCategory === "all"
                        ? qsTr("所有可用应用均已安装，请前往「已安装应用」打开、管理或更新。")
                        : (tabRoot.page.activeCategory !== "all"
                            ? qsTr("可切换其他应用分类，或点击「查看全部类型」浏览完整商店目录。")
                            : qsTr("请尝试其他关键词，或点击清除搜索词查看全部商店应用。")))
                color: themeManager.colors.muted
                font.pixelSize: 12
            }
            RowLayout {
                Layout.alignment: Qt.AlignHCenter
                spacing: 10
                MipoButton {
                    visible: tabRoot.page.catalogError.length > 0
                    iconName: "sync"
                    text: qsTr("重试")
                    onClicked: tabRoot.page.refreshCatalog()
                }
                MipoButton {
                    visible: tabRoot.page.storeCatalogApps().length === 0 && tabRoot.page.catalogError.length === 0
                    variant: "primary"
                    text: qsTr("前往已安装应用")
                    onClicked: {
                        tabRoot.page.activeTab = 0;
                        tabRoot.page.activeCategory = "all";
                    }
                }
                MipoButton {
                    visible: tabRoot.page.activeCategory !== "all"
                    text: qsTr("查看全部类型")
                    onClicked: tabRoot.page.activeCategory = "all"
                }
                MipoButton {
                    visible: tabRoot.page.searchQuery.trim().length > 0
                    text: qsTr("清除搜索词")
                    onClicked: tabRoot.page.searchCleared()
                }
            }
        }
    }

    GridLayout {
        visible: tabRoot.page.filteredCatalogApps().length > 0
        Layout.fillWidth: true
        columns: tabRoot.width >= 860 ? 2 : 1
        columnSpacing: 12
        rowSpacing: 12

        Repeater {
            model: tabRoot.page.filteredCatalogApps()
            delegate: MipoCard {
                id: catalogCard
                required property var modelData
                readonly property string billingMode: tabRoot.page.subAppBillingMode(catalogCard.modelData)
                readonly property bool unlocked: tabRoot.page.isSubAppUnlocked(catalogCard.modelData)
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.preferredWidth: 1
                implicitHeight: catalogCardCol.implicitHeight + 28
                elevated: true
                hovered: catalogMouse.containsMouse

                MouseArea {
                    id: catalogMouse
                    anchors.fill: parent
                    hoverEnabled: true
                }

                ColumnLayout {
                    id: catalogCardCol
                    anchors.fill: parent
                    anchors.margins: 14
                    spacing: 10

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 12

                        MipoLogoTile {
                            size: 40
                            accentColor: tabRoot.page.appLogoColor(catalogCard.modelData)
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 4
                            Flow {
                                Layout.fillWidth: true
                                spacing: 6
                                Label {
                                    text: catalogCard.modelData.name || catalogCard.modelData.id
                                    color: themeManager.colors.text
                                    font.bold: true
                                    font.pixelSize: 14
                                    height: 20
                                    verticalAlignment: Text.AlignVCenter
                                }
                                MipoBadge { text: "v" + catalogCard.modelData.version; tone: "neutral"; compact: true }
                            }
                            Flow {
                                Layout.fillWidth: true
                                spacing: 6
                                MipoBadge {
                                    text: tabRoot.page.categoryLabel(catalogCard.modelData)
                                    tone: "custom"
                                    customColor: tabRoot.page.categoryColor(catalogCard.modelData)
                                    compact: true
                                }
                                MipoBadge {
                                    visible: catalogCard.modelData.official === true
                                    text: qsTr("MIPO 官方自研")
                                    tone: "accent"
                                    compact: true
                                }
                                MipoBadge {
                                    visible: catalogCard.modelData.official !== true
                                    text: qsTr("第三方应用")
                                    tone: "info"
                                    compact: true
                                }
                                MipoBadge {
                                    text: qsTr("免费")
                                    tone: "success"
                                    compact: true
                                }
                            }
                        }

                        MipoCheckBox {
                            visible: catalogCard.modelData.available
                            enabled: !tabRoot.page.installationBusy(catalogCard.modelData.id)
                            checked: tabRoot.page.selectedInstallIds.indexOf(catalogCard.modelData.id) >= 0
                            Accessible.name: (catalogCard.modelData.name || catalogCard.modelData.id)
                            onClicked: tabRoot.page.toggleInstallSelection(catalogCard.modelData.id)
                        }
                    }

                    Label {
                        text: catalogCard.modelData.description || qsTr("可安装的 MIPO 应用包")
                        color: themeManager.colors.muted
                        font.pixelSize: 12
                        wrapMode: Text.WordWrap
                        maximumLineCount: 2
                        elide: Text.ElideRight
                        Layout.fillWidth: true
                    }

                    Item { Layout.fillHeight: true }

                    Rectangle {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 1
                        color: themeManager.colors.borderSubtle
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        Item { Layout.fillWidth: true }
                        MipoButton {
                            visible: catalogCard.modelData.available
                            enabled: !tabRoot.page.installationBusy(catalogCard.modelData.id)
                            implicitHeight: 28
                            cornerRadius: 8
                            variant: "primary"
                            text: tabRoot.page.installationBusy(catalogCard.modelData.id)
                                ? tabRoot.page.tr("apps.inQueue", "已加入队列")
                                : qsTr("安装")
                            onClicked: tabRoot.page.beginMarketplaceInstall(catalogCard.modelData)
                        }
                    }
                }
            }
        }
    }
}
