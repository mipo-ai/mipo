import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Effects

Dialog {
    id: closeDialog
    required property var mainWindow
    property bool trayAvailable: false

    function openWithDefaultChoice() {
        rememberCloseChoice.checked = true;
        open();
    }

    modal: true
    focus: true
    dim: true
    padding: 24
    width: 440
    anchors.centerIn: Overlay.overlay
    closePolicy: Popup.CloseOnEscape

    background: Rectangle {
        radius: 18
        color: themeManager.colors.surfaceElevated
        border.color: themeManager.colors.borderStrong
        border.width: 1
        layer.enabled: true
        layer.effect: MultiEffect {
            shadowEnabled: true
            shadowColor: themeManager.colors.shadow
            shadowBlur: 0.6
            shadowVerticalOffset: 12
        }
    }

    contentItem: ColumnLayout {
        id: closeDialogBody
        readonly property bool isStandalone: Boolean(closeDialog.mainWindow && closeDialog.mainWindow.standaloneMode)
        readonly property bool standaloneTrayReady: Boolean(closeDialog.mainWindow && closeDialog.mainWindow.standaloneHasCustomIcon)
            && (closeDialog.trayAvailable || closeDialog.mainWindow.isWindowsPlatform || closeDialog.mainWindow.isMacPlatform)
        readonly property bool canMinimize: isStandalone
            || closeDialog.trayAvailable || closeDialog.mainWindow.isWindowsPlatform || closeDialog.mainWindow.isMacPlatform
        spacing: 14
        RowLayout {
            Layout.fillWidth: true
            spacing: 12
            MipoLogoTile {
                officialLogo: !closeDialogBody.isStandalone
                accentColor: (closeDialog.mainWindow && closeDialog.mainWindow.activeEmbeddedApp && closeDialog.mainWindow.activeEmbeddedApp.brandColor)
                    ? String(themeManager.dark ? (closeDialog.mainWindow.activeEmbeddedApp.brandColorDark || closeDialog.mainWindow.activeEmbeddedApp.brandColor) : closeDialog.mainWindow.activeEmbeddedApp.brandColor)
                    : themeManager.colors.accent
                size: 42
            }
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2
                Label {
                    Layout.fillWidth: true
                    text: closeDialogBody.isStandalone
                        ? (qsTr("关闭 ") + String(closeDialog.mainWindow.standaloneDisplayName || "MIPO AI") + qsTr("？"))
                        : (localeManager.catalog["app.closeTitle"] || qsTr("关闭 MIPO AI？"))
                    color: themeManager.colors.text
                    font.pixelSize: 18
                    font.bold: true
                }
                Label {
                    Layout.fillWidth: true
                    text: {
                        if (closeDialogBody.isStandalone) {
                            return closeDialogBody.standaloneTrayReady
                                ? qsTr("已设置独立图标：最小化后将直接缩小到系统托盘并展示独立图标，或完全退出当前子应用。")
                                : qsTr("选择最小化窗口继续运行，或完全退出当前子应用。设置独立图标后，最小化将直接缩小到系统托盘并展示独立图标。");
                        }
                        return localeManager.catalog["app.closeMessage"] || qsTr("选择最小化到系统托盘继续在后台运行，或完全退出应用。");
                    }
                    color: themeManager.colors.muted
                    font.pixelSize: 12
                    wrapMode: Text.WordWrap
                }
            }
        }
        MipoCheckBox {
            id: rememberCloseChoice
            checked: true
            text: localeManager.catalog["app.rememberCloseChoice"] || qsTr("记住我的选择，下次不再提示")
        }
        Label {
            Layout.fillWidth: true
            text: closeDialogBody.isStandalone
                ? qsTr("之后可随时在顶部关闭行为设置或主应用「设置 → 外部子应用关闭行为」中重新调整。")
                : qsTr("之后可随时在「设置 → 关闭按钮行为」中重新调整。")
            color: themeManager.colors.faint
            font.pixelSize: 11
            wrapMode: Text.WordWrap
        }
        Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.border }
        RowLayout {
            Layout.fillWidth: true
            spacing: 10
            MipoButton {
                visible: closeDialogBody.canMinimize
                Layout.fillWidth: true
                variant: "primary"
                text: {
                    if (closeDialogBody.isStandalone) {
                        return closeDialogBody.standaloneTrayReady
                            ? (localeManager.catalog["app.minimizeToTray"] || qsTr("最小化到托盘"))
                            : qsTr("最小化窗口");
                    }
                    return localeManager.catalog["app.minimizeToTray"] || qsTr("最小化到托盘");
                }
                onClicked: {
                    if (closeDialogBody.isStandalone) {
                        if (rememberCloseChoice.checked) {
                            windowController.setExternalAppCloseAction("minimize");
                        }
                        closeDialog.mainWindow.minimizeExternalSubApp(true);
                        return;
                    }
                    if (rememberCloseChoice.checked) {
                        windowController.setCloseAction("tray");
                    }
                    closeDialog.mainWindow.minimizeToTray(true);
                }
            }
            MipoButton {
                Layout.fillWidth: true
                variant: closeDialogBody.canMinimize ? "danger" : "primary"
                text: closeDialogBody.isStandalone
                    ? (qsTr("退出 ") + String(closeDialog.mainWindow.standaloneDisplayName || "MIPO AI"))
                    : (localeManager.catalog["app.quit"] || qsTr("退出 MIPO"))
                onClicked: {
                    if (closeDialogBody.isStandalone) {
                        if (rememberCloseChoice.checked) {
                            windowController.setExternalAppCloseAction("quit");
                        }
                        closeDialog.mainWindow.exitApplication();
                        return;
                    }
                    if (rememberCloseChoice.checked) {
                        windowController.setCloseAction("quit");
                    }
                    closeDialog.mainWindow.exitApplication();
                }
            }
            MipoButton {
                Layout.preferredWidth: 86
                flat: true
                text: localeManager.catalog["app.cancel"] || qsTr("取消")
                onClicked: closeDialog.close()
            }
        }
    }
}
