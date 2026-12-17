import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

ColumnLayout {
    id: tabRoot
    required property var page
    required property var dialogs

    Layout.fillWidth: true
    spacing: 14

    RowLayout {
        Layout.fillWidth: true
        spacing: 8
        Label { text: qsTr("已安装应用"); color: themeManager.colors.text; font.pixelSize: 17; font.bold: true }
        MipoBadge { text: tabRoot.page.filteredApps().length + " / " + tabRoot.page.installedAppsAll().length + qsTr(" 个"); tone: "neutral"; compact: true }
        MipoBadge {
            visible: tabRoot.page.updatableInstalledApps().length > 0
            text: tabRoot.page.updatableInstalledApps().length + qsTr(" 个可更新")
            tone: "warning"
            dot: true
            compact: true
        }
        Label { text: qsTr("设为启动默认后，每次打开软件将直接进入该应用"); color: themeManager.colors.muted; font.pixelSize: 12 }
        Item { Layout.fillWidth: true }
        MipoButton {
            objectName: "updateAllInstalledButton"
            visible: tabRoot.page.updatableInstalledApps().length > 0
            variant: "primary"
            iconName: "sync"
            implicitHeight: 32
            text: qsTr("全部更新 (") + tabRoot.page.updatableInstalledApps().length + ")"
            onClicked: tabRoot.page.updateAllInstalledApps()
        }
    }

    GridLayout {
        visible: tabRoot.page.filteredApps().length > 0
        Layout.fillWidth: true
        columns: tabRoot.width >= 960 ? 2 : 1
        columnSpacing: 12
        rowSpacing: 12

        Repeater {
            model: tabRoot.page.filteredApps()
            delegate: MipoCard {
                id: appCard
                objectName: "installedAppCard_" + appCard.modelData.id
                required property var modelData
                readonly property bool isLocalWebRunning: appCard.modelData.id === "mipo.memory" ? false : (appCard.modelData.localWebServerRunning === true)
                readonly property bool isExternalRunning: appCard.modelData.id === "mipo.memory" ? false : (appCard.modelData.running === true && !isLocalWebRunning)
                readonly property bool isEmbeddedRunning: appCard.modelData.id === "mipo.memory" ? false : (appCard.modelData.id === tabRoot.page.activeEmbeddedAppId || isLocalWebRunning)
                readonly property bool anotherEmbeddedActive: appCard.modelData.id !== "mipo.memory"
                    && tabRoot.page.activeEmbeddedAppId.length > 0
                    && tabRoot.page.activeEmbeddedAppId !== appCard.modelData.id
                readonly property bool isRunning: isExternalRunning || isEmbeddedRunning
                readonly property bool canStopInternal: appCard.modelData.id !== "mipo.memory" && appCard.isRunning
                readonly property var rollbackPolicy: tabRoot.page.rollbackPolicyFor(appCard.modelData.id)
                readonly property var rollbackCandidates: tabRoot.page.rollbackCandidatesFor(appCard.modelData)
                readonly property var allowedRollbackTargets: tabRoot.page.allowedRollbackTargetsFor(appCard.modelData)
                readonly property bool hasRetainedHistory: rollbackCandidates.length > 1
                readonly property bool canRollback: rollbackPolicy.rollbackEnabled === true && hasRetainedHistory
                readonly property bool isDefault: appCard.modelData.id === tabRoot.page.defaultAppId
                readonly property var catalogEntry: tabRoot.page.catalogEntryFor(appCard.modelData.id)
                readonly property bool hasUpdate: catalogEntry !== null && tabRoot.page.updateAvailable(catalogEntry, appCard.modelData)
                readonly property bool isUpdating: tabRoot.page.installationBusy(appCard.modelData.id)
                readonly property string billingMode: tabRoot.page.subAppBillingMode(appCard.modelData)
                readonly property bool appUnlocked: tabRoot.page.isSubAppUnlocked(appCard.modelData)
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.preferredWidth: 1
                implicitHeight: cardBody.implicitHeight + 28
                elevated: true
                active: isRunning
                hovered: appCardMouse.containsMouse

                MouseArea {
                    id: appCardMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: tabRoot.page.openInApp(appCard.modelData)
                }

                ColumnLayout {
                    id: cardBody
                    anchors.fill: parent
                    anchors.margins: 14
                    spacing: 10

                    RowLayout {
                        id: appRow
                        Layout.fillWidth: true
                        spacing: 12

                        MipoLogoTile {
                            size: 42
                            Layout.alignment: Qt.AlignTop
                            accentColor: tabRoot.page.appLogoColor(appCard.modelData)
                            officialLogo: appCard.modelData.id === "mipo.memory"
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 4
                            Flow {
                                Layout.fillWidth: true
                                spacing: 6
                                Label {
                                    text: appCard.modelData.name
                                    color: themeManager.colors.text
                                    font.pixelSize: 14
                                    font.bold: true
                                    height: 20
                                    verticalAlignment: Text.AlignVCenter
                                }
                                MipoBadge {
                                    text: appCard.modelData.id === "mipo.memory"
                                        ? qsTr("核心内置")
                                        : (appCard.modelData.builtIn ? qsTr("预装内置") : "v" + appCard.modelData.version)
                                    tone: appCard.modelData.builtIn ? "accent" : "neutral"
                                    compact: true
                                }
                                MipoBadge {
                                    visible: appCard.isDefault
                                    text: qsTr("启动默认")
                                    tone: "success"
                                    dot: true
                                    compact: true
                                }
                                MipoBadge {
                                    visible: appCard.isRunning
                                    text: appCard.isLocalWebRunning
                                        ? qsTr("应用内运行中")
                                        : (appCard.isExternalRunning
                                            ? (qsTr("独立运行中") + (appCard.modelData.runningPid ? (" · PID " + appCard.modelData.runningPid) : ""))
                                            : qsTr("运行中"))
                                    tone: "success"
                                    dot: true
                                    compact: true
                                }
                                MipoBadge {
                                    visible: Boolean(appCard.modelData.standaloneShortcutCreated)
                                    text: qsTr("独立图标")
                                    tone: "info"
                                    compact: true
                                }
                                MipoBadge {
                                    visible: appCard.hasUpdate
                                    text: qsTr("可更新至 v") + (appCard.catalogEntry ? appCard.catalogEntry.version : "")
                                    tone: "warning"
                                    dot: true
                                    compact: true
                                }
                            }
                            Flow {
                                Layout.fillWidth: true
                                spacing: 6
                                MipoBadge {
                                    text: tabRoot.page.categoryLabel(appCard.modelData)
                                    tone: "custom"
                                    customColor: tabRoot.page.categoryColor(appCard.modelData)
                                    compact: true
                                }
                                MipoBadge {
                                    text: appCard.modelData.id === "mipo.memory"
                                        ? "MIPO HUB"
                                        : (appCard.modelData.id === "mipo.browser"
                                            ? qsTr("内置浏览器")
                                            : ((appCard.modelData.official === true && appCard.modelData.thirdParty !== true)
                                                ? qsTr("MIPO 自研应用")
                                                : (appCard.modelData.displayMode === "qml"
                                                    ? qsTr("第三方原生应用")
                                                    : (appCard.modelData.displayMode === "webview" ? qsTr("应用内视图") : qsTr("应用工作区")))))
                                    tone: (appCard.modelData.id === "mipo.memory" || appCard.modelData.id === "mipo.browser" || (appCard.modelData.official === true && appCard.modelData.thirdParty !== true)) ? "accent" : "info"
                                    compact: true
                                }
                            }
                        }

                        // Primary CTA
                        RowLayout {
                            Layout.alignment: Qt.AlignTop
                            spacing: 6

                            MipoButton {
                                objectName: "updateAppButton_" + appCard.modelData.id
                                visible: appCard.hasUpdate || appCard.isUpdating
                                enabled: !appCard.isUpdating
                                variant: "primary"
                                iconName: "sync"
                                implicitHeight: 30
                                cornerRadius: 8
                                leftPadding: 10
                                rightPadding: 10
                                text: appCard.isUpdating ? qsTr("更新中…") : qsTr("更新")
                                onClicked: {
                                    if (appCard.catalogEntry) tabRoot.page.beginMarketplaceInstall(appCard.catalogEntry);
                                }
                            }
                            MipoButton {
                                visible: appCard.canStopInternal
                                implicitHeight: 30
                                cornerRadius: 8
                                leftPadding: 10
                                rightPadding: 10
                                variant: "danger"
                                iconName: "stop"
                                text: appCard.isLocalWebRunning ? qsTr("停止应用内") : qsTr("停止")
                                onClicked: tabRoot.page.appStopRequested(Object.assign({}, appCard.modelData))
                                ToolTip.visible: hovered
                                ToolTip.text: qsTr("仅停止 MIPO 主应用内部打开的应用实例，外部独立打开的应用窗口不会受到影响")
                                ToolTip.delay: 250
                            }
                            MipoButton {
                                visible: appCard.modelData.id === "mipo.memory"
                                implicitHeight: 30
                                cornerRadius: 8
                                leftPadding: 10
                                rightPadding: 10
                                text: appCard.isDefault ? qsTr("当前默认") : qsTr("设为默认")
                                highlighted: appCard.isDefault
                                enabled: !appCard.isDefault
                                onClicked: tabRoot.page.toggleDefaultApp(appCard.modelData)
                            }
                            MipoButton {
                                implicitHeight: 30
                                cornerRadius: 8
                                leftPadding: 12
                                rightPadding: 12
                                variant: "primary"
                                text: appCard.modelData.id === "mipo.memory"
                                    ? qsTr("进入 AI 记忆")
                                    : qsTr("应用内打开")
                                onClicked: tabRoot.page.openInApp(appCard.modelData)
                                ToolTip.visible: hovered
                                ToolTip.text: appCard.modelData.id === "mipo.memory"
                                    ? qsTr("进入 AI 记忆")
                                    : (appCard.anotherEmbeddedActive
                                        ? qsTr("关闭当前应用内已打开的子应用，并在应用内打开此应用")
                                        : qsTr("直接在当前 MIPO 主应用内部打开此应用"))
                                ToolTip.delay: 350
                            }
                        }
                    }

                    Label {
                        text: appCard.modelData.description || appCard.modelData.id
                        color: themeManager.colors.muted
                        font.pixelSize: 12
                        wrapMode: Text.WordWrap
                        maximumLineCount: 2
                        elide: Text.ElideRight
                        Layout.fillWidth: true
                    }

                    Label {
                        visible: Boolean(appRegistry && typeof appRegistry.supportsCustomInstallDir === "function" && appRegistry.supportsCustomInstallDir() && appCard.modelData.installedPath)
                        text: qsTr("安装目录：") + String(appCard.modelData.installedPath || "")
                        color: themeManager.colors.faint
                        font.pixelSize: 11
                        elide: Text.ElideMiddle
                        Layout.fillWidth: true
                    }

                    Item { Layout.fillHeight: true }

                    Rectangle {
                        visible: appCard.modelData.id !== "mipo.memory"
                        Layout.fillWidth: true
                        Layout.preferredHeight: 1
                        color: themeManager.colors.borderSubtle
                    }

                    // Secondary & management actions in a clean responsive footer row
                    RowLayout {
                        visible: appCard.modelData.id !== "mipo.memory"
                        Layout.fillWidth: true
                        spacing: 6

                        Flow {
                            Layout.fillWidth: true
                            spacing: 6

                            MipoButton {
                                flat: true
                                implicitHeight: 28
                                cornerRadius: 8
                                leftPadding: 8
                                rightPadding: 8
                                iconName: "fullscreen"
                                text: qsTr("外部展示")
                                onClicked: tabRoot.page.standaloneAppLaunchRequested(appCard.modelData)
                                ToolTip.visible: hovered
                                ToolTip.text: qsTr("在带独立图标的外部窗口中打开此应用，主窗口保持平台工作台")
                                ToolTip.delay: 350
                            }
                            MipoButton {
                                flat: !appCard.isDefault
                                implicitHeight: 28
                                cornerRadius: 8
                                leftPadding: 8
                                rightPadding: 8
                                text: appCard.isDefault ? qsTr("取消默认") : qsTr("设为默认")
                                highlighted: appCard.isDefault
                                onClicked: tabRoot.page.toggleDefaultApp(appCard.modelData)
                            }
                            MipoButton {
                                id: cardShortcutButton
                                readonly property bool hasShortcut: Boolean(appCard.modelData.standaloneShortcutCreated)
                                flat: !hasShortcut
                                implicitHeight: 28
                                cornerRadius: 8
                                leftPadding: 8
                                rightPadding: 8
                                iconName: hasShortcut ? "checkbox" : "plus"
                                highlighted: hasShortcut
                                text: hasShortcut ? qsTr("独立子应用 ✓") : qsTr("独立图标")
                                onClicked: {
                                    if (!hasShortcut) {
                                        tabRoot.page.standaloneShortcutCreateRequested(appCard.modelData);
                                        return;
                                    }
                                    tabRoot.dialogs.openShortcutMenu(cardShortcutButton, appCard.modelData);
                                }
                                ToolTip.visible: hovered
                                ToolTip.text: cardShortcutButton.hasShortcut
                                    ? qsTr("已生成独立子应用图标（桌面与应用程序目录），点击查看位置或管理")
                                    : qsTr("生成独立桌面/应用图标，使其作为单独的子应用运行")
                                ToolTip.delay: 350
                            }
                            MipoButton {
                                objectName: "rollbackAppButton_" + appCard.modelData.id
                                visible: appCard.canRollback
                                enabled: appCard.allowedRollbackTargets.length > 0
                                flat: true
                                iconName: "history"
                                implicitHeight: 28
                                cornerRadius: 8
                                leftPadding: 8
                                rightPadding: 8
                                text: appCard.allowedRollbackTargets.length === 1
                                    ? (qsTr("回滚 v") + String(appCard.allowedRollbackTargets[0].version || ""))
                                    : qsTr("版本回滚")
                                onClicked: tabRoot.dialogs.openRollbackDialog(appCard.modelData)
                                ToolTip.visible: hovered
                                ToolTip.text: appCard.allowedRollbackTargets.length > 0
                                    ? qsTr("选择历史版本并安全回滚，不覆盖应用独立数据目录")
                                    : qsTr("本机已保留的历史版本均受后台回滚版本策略限制")
                                ToolTip.delay: 350
                            }
                        }

                        MipoButton {
                            visible: appCard.modelData.builtIn !== true
                            enabled: !tabRoot.page.uninstallAuthorizationPending
                            Layout.alignment: Qt.AlignTop
                            implicitHeight: 28
                            cornerRadius: 8
                            leftPadding: 8
                            rightPadding: 8
                            variant: "danger"
                            text: tabRoot.page.tr("market.uninstall", "卸载")
                            onClicked: {
                                tabRoot.page.uninstallId = appCard.modelData.id;
                                tabRoot.page.uninstallMessage = qsTr("将从本机移除“") + appCard.modelData.name + qsTr("”及其安装文件。");
                                tabRoot.dialogs.openUninstallDialog();
                            }
                        }
                    }
                }
            }
        }
    }

    MipoCard {
        visible: tabRoot.page.filteredApps().length === 0
        Layout.fillWidth: true
        Layout.preferredHeight: Math.max(152, emptyAppsCol.implicitHeight + 44)
        ColumnLayout {
            id: emptyAppsCol
            width: parent.width - 48
            anchors.centerIn: parent
            spacing: 10
            Icon { Layout.alignment: Qt.AlignHCenter; name: "window"; size: 30; color: themeManager.colors.faint }
            Label {
                Layout.fillWidth: true
                horizontalAlignment: Text.AlignHCenter
                text: tabRoot.page.activeCategory !== "all"
                    ? (qsTr("当前分类「") + tabRoot.page.categoryLabelById(tabRoot.page.activeCategory) + qsTr("」下暂无已安装应用"))
                    : (tabRoot.page.apps.length === 0 ? qsTr("当前没有已安装的本机应用") : qsTr("没有匹配搜索词的可用应用"))
                color: themeManager.colors.text
                font.pixelSize: 16
                font.bold: true
            }
            Label {
                Layout.fillWidth: true
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.WordWrap
                text: tabRoot.page.activeCategory !== "all"
                    ? qsTr("可切换其他应用分类或重置筛选查看全部已安装应用。")
                    : (tabRoot.page.apps.length === 0
                        ? (tabRoot.page.adminMode ? qsTr("可从本机目录导入应用，或从下方官方目录安装适配当前设备的版本。") : qsTr("从下方官方目录安装适配当前设备的原生应用。"))
                        : qsTr("当前搜索词“") + tabRoot.page.searchQuery.trim() + qsTr("”未匹配到已安装应用。"))
                color: themeManager.colors.muted
                font.pixelSize: 12
            }
            RowLayout {
                Layout.alignment: Qt.AlignHCenter
                spacing: 10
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
                MipoButton {
                    visible: tabRoot.page.adminMode && tabRoot.page.apps.length === 0
                    text: qsTr("导入本机应用目录")
                    variant: "primary"
                    onClicked: tabRoot.dialogs.openPackagePicker()
                }
            }
        }
    }
}
