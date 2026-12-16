import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Effects
import "LocaleStrings.js" as Strings

Popup {
    id: launcher

    property bool adminMode: false
    property bool signedIn: false
    property bool allowAppMarket: true
    property bool appMarketLicensed: false
    property bool proIncludesPaidSubapps: false
    property var catalogBillingById: ({})
    property var unlockedSubApps: []
    property bool allowSkillMarket: true
    readonly property bool isOfflineEdition: typeof mipoOfflineEdition === "boolean" && mipoOfflineEdition === true
    property string accountRole: ""
    property bool hasReturnApp: false
    property string defaultAppId: ""
    property string activeApp: "memory"
    property string activeEmbeddedAppId: ""
    property double lastClosedAt: 0
    property var apps: []
    property var catalog: localeManager.catalog
    readonly property int rowHeight: 56
    readonly property int rowSpacing: 4

    signal appOpenRequested(var appData)
    signal appExternalLaunchRequested(var appData)
    signal appToggleDefaultRequested(var appData)
    signal appShortcutRequested(var appData)
    signal appStopRequested(var appData)
    signal appUninstallRequested(var appData)
    signal platformHomeRequested()
    signal marketRequested()

    implicitWidth: 444
    width: 444
    contentWidth: 416
    height: Math.min(620, contentCol.implicitHeight + 28)
    padding: 14
    modal: false
    focus: true
    popupType: Qt.platform.os === "osx" ? Popup.Window : Popup.Item
    closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
    onOpened: {
        launcher.width = 444;
        launcher.refreshApps();
    }
    onClosed: lastClosedAt = Date.now()
    onAdminModeChanged: refreshApps()

    function toList(value) {
        if (!value || typeof value !== "object" || typeof value.length !== "number") return [];
        var out = [];
        for (var i = 0; i < value.length; i++) out.push(value[i]);
        return out;
    }

    function subAppBillingMode(appData) {
        if (!appData) return "free";
        var raw = "";
        if (appData.billingMode !== undefined || appData.billing_mode !== undefined) {
            raw = String(appData.billingMode || appData.billing_mode || "free");
        } else if (appData.id) {
            var id = String(appData.id).trim().toLowerCase();
            var entry = launcher.catalogBillingById && launcher.catalogBillingById[id];
            if (entry) {
                raw = typeof entry === "string"
                    ? entry
                    : String(entry.billingMode || entry.billing_mode || "free");
            }
        }
        raw = raw.trim().toLowerCase();
        return (raw === "one_time" || raw === "buyout") ? raw : "free";
    }

    function subAppRequiresLicense(appData) {
        if (!appData) return false;
        var id = String(appData.id || "").trim().toLowerCase();
        if (!id || id === "mipo.memory") return false;
        if (launcher.adminMode) return false;
        if (subAppBillingMode(appData) === "free") return false;
        if (!launcher.signedIn) return true;
        if (launcher.appMarketLicensed && launcher.proIncludesPaidSubapps) return false;
        var unlocked = toList(launcher.unlockedSubApps);
        for (var i = 0; i < unlocked.length; i++) {
            if (String(unlocked[i] || "").trim().toLowerCase() === id) return false;
        }
        return true;
    }

    function refreshApps() {
        apps = toList(appRegistry.listLauncherApps());
        defaultAppId = appRegistry.defaultAppId();
    }

    function tr(key, fallback) { return Strings.text(launcher.catalog, key, fallback); }

    function defaultApp() {
        for (var i = 0; i < apps.length; i++) if (apps[i].id === defaultAppId) return apps[i];
        return null;
    }

    function modeLabel(app) {
        if (!app) return "";
        if (app.displayMode === "qml") return qsTr("MIPO 原生应用");
        if (app.displayMode === "webview") return qsTr("应用内视图");
        return qsTr("应用工作区");
    }
    function appLogoColor(app) {
        if (!app) return themeManager.colors.accent;
        var direct = themeManager.dark ? app.brandColorDark : app.brandColor;
        if (direct && String(direct).length > 0) return String(direct);
        var palette = appRegistry.appBrandColors(String(app.id || ""), String(app.category || ""));
        var fetched = themeManager.dark ? palette.darkPrimary : palette.primary;
        return fetched && String(fetched).length > 0 ? String(fetched) : themeManager.colors.accent;
    }

    Connections {
        target: appRegistry
        function onAppsChanged() { launcher.refreshApps() }
    }

    background: Rectangle {
        radius: 14
        color: themeManager.colors.surfaceElevated
        border.color: themeManager.colors.borderStrong
        border.width: 1
    }

    contentItem: ColumnLayout {
        id: contentCol
        implicitWidth: 416
        width: 416
        spacing: 10

        RowLayout {
            Layout.fillWidth: true
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2
                Label {
                    text: qsTr("切换应用")
                    color: themeManager.colors.text
                    font.pixelSize: 15
                    font.bold: true
                }
                Label {
                    text: qsTr("已安装应用与快速启动入口")
                    color: themeManager.colors.muted
                    font.pixelSize: 11
                }
            }
            MipoBadge {
                visible: !launcher.isOfflineEdition
                text: launcher.apps.length + qsTr(" 个应用")
                tone: "neutral"
                compact: true
            }
        }

        MipoButton {
            visible: !launcher.isOfflineEdition && launcher.defaultAppId !== "mipo.memory" && launcher.defaultApp() !== null && launcher.defaultApp().id !== launcher.activeEmbeddedAppId
            Layout.fillWidth: true
            variant: "primary"
            iconName: "bolt"
            text: launcher.defaultApp() ? qsTr("启动默认 · ") + launcher.defaultApp().name : ""
            onClicked: launcher.appOpenRequested(launcher.defaultApp())
        }

        Rectangle { visible: !launcher.isOfflineEdition; Layout.fillWidth: true; Layout.preferredHeight: 1; color: themeManager.colors.border }

        RowLayout {
            visible: !launcher.isOfflineEdition
            Layout.fillWidth: true
            Label {
                text: qsTr("已安装应用")
                color: themeManager.colors.muted
                font.pixelSize: 11
                font.weight: Font.Medium
                Layout.fillWidth: true
            }
            Label {
                text: launcher.activeEmbeddedAppId.length > 0
                    ? qsTr("应用内已有打开，切换其他应用将自动关闭当前实例")
                    : qsTr("悬停图标查看操作，点击卡片内嵌打开")
                color: themeManager.colors.faint
                font.pixelSize: 10
            }
        }

        ListView {
            id: appList
            Layout.fillWidth: true
            Layout.preferredHeight: (!launcher.isOfflineEdition && launcher.apps.length > 0)
                ? Math.min(310, launcher.apps.length * launcher.rowHeight + Math.max(0, launcher.apps.length - 1) * launcher.rowSpacing)
                : 0
            visible: !launcher.isOfflineEdition && launcher.apps.length > 0
            clip: true
            interactive: contentHeight > height
            boundsBehavior: Flickable.StopAtBounds
            flickableDirection: Flickable.VerticalFlick
            model: launcher.apps
            spacing: launcher.rowSpacing
            ScrollBar.vertical: ScrollBar {
                policy: appList.contentHeight > appList.height ? ScrollBar.AsNeeded : ScrollBar.AlwaysOff
            }
            delegate: Rectangle {
                id: appRow
                required property var modelData
                readonly property bool isActive: appRow.modelData.id === launcher.activeEmbeddedAppId
                readonly property bool isDefault: appRow.modelData.id === launcher.defaultAppId
                readonly property bool hasShortcut: Boolean(appRow.modelData.standaloneShortcutCreated)
                readonly property bool isRunning: appRow.modelData.id !== "mipo.memory"
                    && (appRow.isActive || appRow.modelData.running === true || appRow.modelData.localWebServerRunning === true)
                readonly property bool canStopInternal: appRow.isRunning
                readonly property bool canUninstall: appRow.modelData.builtIn !== true
                width: appList.width
                height: launcher.rowHeight
                radius: 11
                color: isActive
                    ? themeManager.colors.accentSurface
                    : (rowMouse.containsMouse ? themeManager.colors.hover : "transparent")
                border.width: isActive ? 1 : 0
                border.color: isActive ? themeManager.colors.accentBorder : "transparent"

                Behavior on color {
                    enabled: !themeManager.reducedMotion
                    ColorAnimation { duration: 120 }
                }

                MouseArea {
                    id: rowMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: launcher.appOpenRequested(Object.assign({}, appRow.modelData))
                }

                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 10
                    anchors.rightMargin: 8
                    spacing: 8

                    MipoLogoTile {
                        size: 36
                        accentColor: launcher.appLogoColor(appRow.modelData)
                        officialLogo: appRow.modelData.id === "mipo.memory"
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.minimumWidth: 80
                        spacing: 2
                        RowLayout {
                            spacing: 5
                            Label {
                                text: appRow.modelData.name
                                color: appRow.isActive ? themeManager.colors.accentText : themeManager.colors.text
                                font.pixelSize: 13
                                font.weight: Font.DemiBold
                                elide: Text.ElideRight
                                Layout.fillWidth: true
                            }
                            MipoBadge {
                                visible: appRow.isRunning
                                text: qsTr("运行中")
                                tone: "accent"
                                compact: true
                            }
                            MipoBadge {
                                visible: launcher.subAppRequiresLicense(appRow.modelData)
                                text: qsTr("需授权")
                                tone: "warning"
                                compact: true
                            }
                        }
                        Label {
                            text: launcher.modeLabel(appRow.modelData) + (appRow.modelData.version ? " · v" + appRow.modelData.version : "")
                            color: themeManager.colors.muted
                            font.pixelSize: 11
                            elide: Text.ElideRight
                            Layout.fillWidth: true
                        }
                    }

                    RowLayout {
                        z: 2
                        Layout.fillWidth: false
                        Layout.alignment: Qt.AlignVCenter
                        spacing: 2

                        MipoIconButton {
                            implicitWidth: 26
                            implicitHeight: 26
                            cornerRadius: 7
                            iconName: "star"
                            iconSize: 13
                            highlighted: appRow.isDefault
                            accessibleLabel: appRow.isDefault ? qsTr("取消默认") : qsTr("设为默认")
                            ToolTip.delay: 150
                            onClicked: launcher.appToggleDefaultRequested(Object.assign({}, appRow.modelData))
                        }

                        MipoIconButton {
                            visible: appRow.modelData.id !== "mipo.memory"
                            implicitWidth: 26
                            implicitHeight: 26
                            cornerRadius: 7
                            iconName: appRow.hasShortcut ? "checkbox" : "plus"
                            iconSize: 13
                            highlighted: appRow.hasShortcut
                            accessibleLabel: appRow.hasShortcut ? qsTr("管理独立图标") : qsTr("独立图标")
                            ToolTip.delay: 150
                            onClicked: launcher.appShortcutRequested(Object.assign({}, appRow.modelData))
                        }

                        MipoIconButton {
                            visible: appRow.modelData.id !== "mipo.memory"
                            implicitWidth: 26
                            implicitHeight: 26
                            cornerRadius: 7
                            iconName: "fullscreen"
                            iconSize: 13
                            accessibleLabel: qsTr("外部展示")
                            ToolTip.delay: 150
                            onClicked: launcher.appExternalLaunchRequested(Object.assign({}, appRow.modelData))
                        }

                        MipoIconButton {
                            readonly property bool willReplaceEmbedded: appRow.modelData.id !== "mipo.memory"
                                && launcher.activeEmbeddedAppId.length > 0
                                && !appRow.isActive
                            implicitWidth: 26
                            implicitHeight: 26
                            cornerRadius: 7
                            iconName: "window"
                            iconSize: 13
                            highlighted: appRow.isActive
                            accessibleLabel: willReplaceEmbedded
                                ? qsTr("应用内打开（将关闭当前应用内子应用）")
                                : qsTr("应用内打开")
                            ToolTip.delay: 150
                            onClicked: launcher.appOpenRequested(Object.assign({}, appRow.modelData))
                        }

                        MipoIconButton {
                            visible: appRow.canStopInternal
                            implicitWidth: 26
                            implicitHeight: 26
                            cornerRadius: 7
                            iconName: "stop"
                            iconSize: 13
                            highlighted: hovered
                            accentColor: themeManager.colors.warning
                            accessibleLabel: qsTr("停止应用内")
                            ToolTip.delay: 150
                            onClicked: launcher.appStopRequested(Object.assign({}, appRow.modelData))
                        }

                        MipoIconButton {
                            visible: appRow.canUninstall
                            implicitWidth: 26
                            implicitHeight: 26
                            cornerRadius: 7
                            iconName: "trash"
                            iconSize: 13
                            highlighted: hovered
                            accentColor: themeManager.colors.danger
                            accessibleLabel: qsTr("卸载")
                            ToolTip.delay: 150
                            onClicked: launcher.appUninstallRequested(Object.assign({}, appRow.modelData))
                        }
                    }
                }
            }
        }

        ColumnLayout {
            visible: !launcher.isOfflineEdition && launcher.apps.length === 0
            Layout.fillWidth: true
            spacing: 8

            Label {
                Layout.fillWidth: true
                Layout.preferredHeight: 42
                text: qsTr("当前没有显示在左上角的应用，可在「设置 → 应用管理」中调整")
                color: themeManager.colors.faint
                font.pixelSize: 12
                wrapMode: Text.WordWrap
                horizontalAlignment: Text.AlignHCenter
                verticalAlignment: Text.AlignVCenter
            }

            MipoButton {
                visible: launcher.allowAppMarket
                Layout.alignment: Qt.AlignHCenter
                implicitHeight: 30
                leftPadding: 14
                rightPadding: 14
                cornerRadius: 8
                font.pixelSize: 12
                iconName: "layers"
                text: qsTr("前往应用市场")
                onClicked: launcher.marketRequested()
            }
        }
    }
}
