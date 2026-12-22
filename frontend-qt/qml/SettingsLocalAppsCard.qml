import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Dialogs 6.8
import QtQuick.Layouts 6.8

MipoCard {
    id: cardRoot
    required property var page

    property var applicationApps: []
    property string defaultAppId: ""
    property string localNotice: ""
    property string currentAppsRoot: ""
    property string defaultAppsRoot: ""
    property string currentSkillsRoot: ""
    property string defaultSkillsRoot: ""
    readonly property bool supportsCustomInstallDir: Boolean(appRegistry && typeof appRegistry.supportsCustomInstallDir === "function" && appRegistry.supportsCustomInstallDir())

    implicitHeight: appsCol.implicitHeight + 40

    function refreshApplications() {
        var raw = appRegistry.listInstalledApps();
        var list = [];
        if (raw && typeof raw === "object" && typeof raw.length === "number") {
            for (var i = 0; i < raw.length; i++) list.push(raw[i]);
        }
        applicationApps = list;
        defaultAppId = appRegistry.defaultAppId();
        currentAppsRoot = (typeof appRegistry.appsRootPath === "function") ? appRegistry.appsRootPath() : "";
        defaultAppsRoot = (typeof appRegistry.defaultAppsRootPath === "function") ? appRegistry.defaultAppsRootPath() : currentAppsRoot;
        currentSkillsRoot = (typeof appRegistry.skillsRootPath === "function") ? appRegistry.skillsRootPath() : "";
        defaultSkillsRoot = (typeof appRegistry.defaultSkillsRootPath === "function") ? appRegistry.defaultSkillsRootPath() : currentSkillsRoot;
        if (cardRoot.page && typeof cardRoot.page.hostRequested === "function") {
            cardRoot.page.hostRequested("vault.location.get", {});
        }
    }

    function vaultLocationInfo() {
        return (cardRoot.page && cardRoot.page.hostResults && cardRoot.page.hostResults["vault.location.get"]) || ({});
    }
    function vaultStatusInfo() {
        return (cardRoot.page && cardRoot.page.hostResults && cardRoot.page.hostResults["vault.status"]) || ({});
    }
    function supportsCustomVaultDir() {
        var info = vaultLocationInfo();
        if (info.supported === true) return true;
        return Qt.platform.os === "windows" && info.supported !== false;
    }
    function currentVaultDir() {
        return String(vaultLocationInfo().currentDir || vaultStatusInfo().storePath || "");
    }
    function localFilePath(urlObj) {
        if (!urlObj) return "";
        if (typeof appRegistry !== "undefined" && appRegistry && typeof appRegistry.urlToLocalPath === "function") {
            return appRegistry.urlToLocalPath(urlObj.toString());
        }
        if (typeof urlObj.toLocalFile === "function") return urlObj.toLocalFile();
        return decodeURIComponent(urlObj.toString().replace(/^file:\/\//, ""));
    }

    FolderDialog {
        id: vaultLocationPicker
        title: qsTr("选择 AI 记忆库保存目录")
        onAccepted: {
            var localDir = cardRoot.localFilePath(selectedFolder);
            if (localDir && localDir.length > 0 && cardRoot.page && typeof cardRoot.page.hostRequested === "function") {
                cardRoot.page.hostRequested("vault.location.set", {path: localDir});
            }
        }
    }

    FolderDialog {
        id: customAppsRootPicker
        title: qsTr("选择子应用默认安装目录")
        onAccepted: {
            var res = appRegistry.setCustomAppsRootPath(selectedFolder.toString());
            cardRoot.setLocalNotice(res && res.ok ? (qsTr("子应用默认安装目录已设为：") + String(res.path || "")) : String((res && res.message) || qsTr("设置目录失败")));
            cardRoot.refreshApplications();
        }
    }

    FolderDialog {
        id: customSkillsRootPicker
        title: qsTr("选择技能默认保存目录")
        onAccepted: {
            var res = appRegistry.setSkillsRootPath(selectedFolder.toString());
            cardRoot.setLocalNotice(res && res.ok ? (qsTr("技能默认保存目录已设为：") + String(res.path || "")) : String((res && res.message) || qsTr("设置目录失败")));
            cardRoot.refreshApplications();
        }
    }

    function setLocalNotice(msg) {
        localNotice = String(msg || "");
        if (cardRoot.page && cardRoot.page.notice !== undefined) {
            cardRoot.page.notice = localNotice;
        }
    }

    function defaultOptions() {
        var enabledApps = applicationApps.filter(function(item) { return item && item.enabled !== false; });
        return [{id: "mipo.memory", name: qsTr("AI 记忆（系统默认）")}].concat(enabledApps);
    }

    function enabledAppsCount() {
        var count = 0;
        for (var i = 0; i < applicationApps.length; i++) {
            if (applicationApps[i] && applicationApps[i].enabled !== false) count++;
        }
        return count;
    }

    function launcherVisibleAppsCount() {
        var count = 0;
        for (var i = 0; i < applicationApps.length; i++) {
            if (applicationApps[i] && applicationApps[i].enabled !== false && applicationApps[i].showInLauncher !== false) count++;
        }
        return count;
    }

    function changeDefaultApp(appId) {
        var result = appRegistry.setDefaultAppId(appId);
        var chosenName = qsTr("AI 记忆");
        var opts = defaultOptions();
        for (var i = 0; i < opts.length; i++) {
            if (opts[i].id === appId) {
                chosenName = opts[i].name;
                break;
            }
        }
        setLocalNotice(result.ok ? (qsTr("下次打开软件将默认进入：") + chosenName) : (result.message || qsTr("保存失败")));
        refreshApplications();
    }

    Component.onCompleted: refreshApplications()
    onVisibleChanged: if (visible) refreshApplications()

    Connections {
        target: appRegistry
        function onAppsChanged() { cardRoot.refreshApplications(); }
        function onSkillsChanged() { cardRoot.refreshApplications(); }
    }

    ColumnLayout {
        id: appsCol
        anchors.fill: parent
        anchors.margins: 20
        spacing: 12

        RowLayout {
            Layout.fillWidth: true
            spacing: 12
            Rectangle {
                Layout.preferredWidth: 34; Layout.preferredHeight: 34; radius: 10
                color: themeManager.colors.accentSurface
                border.color: themeManager.colors.accentBorder
                Icon { anchors.centerIn: parent; name: "window"; size: 17; color: themeManager.colors.accent }
            }
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2
                Label { text: qsTr("本机启动与菜单设置"); color: themeManager.colors.text; font.pixelSize: 15; font.bold: true }
                Label {
                    text: qsTr("设置本机启动默认打开应用、左上角列表显示顺序以及是否在本机菜单中启用（仅影响当前电脑，不影响应用市场上下架状态）。")
                    color: themeManager.colors.muted
                    font.pixelSize: 12
                    wrapMode: Text.WordWrap
                    Layout.fillWidth: true
                }
            }
            MipoBadge {
                visible: cardRoot.localNotice.length > 0
                text: cardRoot.localNotice
                tone: "accent"
                compact: true
            }
        }

        Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

        RowLayout {
            Layout.fillWidth: true
            Label { text: qsTr("软件启动默认打开应用"); color: themeManager.colors.textSecondary; font.pixelSize: 13; Layout.fillWidth: true }
            MipoComboBox {
                id: defaultAppPicker
                Layout.preferredWidth: 230
                textRole: "name"
                valueRole: "id"
                model: cardRoot.defaultOptions()
                currentIndex: {
                    var options = cardRoot.defaultOptions();
                    for (var i = 0; i < options.length; i++) if (options[i].id === cardRoot.defaultAppId) return i;
                    return 0;
                }
                onActivated: cardRoot.changeDefaultApp(cardRoot.defaultOptions()[currentIndex].id)
            }
        }

        // Windows-only custom default sub-app installation directory (v2.0.0+)
        Rectangle {
            visible: cardRoot.supportsCustomInstallDir
            Layout.fillWidth: true
            height: 1
            color: themeManager.colors.borderSubtle
        }

        RowLayout {
            visible: cardRoot.supportsCustomInstallDir
            Layout.fillWidth: true
            spacing: 10
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2
                RowLayout {
                    spacing: 6
                    Label { text: qsTr("子应用默认安装目录"); color: themeManager.colors.text; font.pixelSize: 14; font.weight: Font.Medium }
                    MipoBadge {
                        visible: cardRoot.currentAppsRoot.length > 0 && cardRoot.currentAppsRoot !== cardRoot.defaultAppsRoot
                        text: qsTr("已自定义")
                        tone: "accent"
                        compact: true
                    }
                }
                Label {
                    text: cardRoot.currentAppsRoot || cardRoot.defaultAppsRoot || qsTr("默认系统目录")
                    color: themeManager.colors.muted
                    font.pixelSize: 11
                    elide: Text.ElideMiddle
                    Layout.fillWidth: true
                }
            }
            MipoButton {
                implicitHeight: 30
                iconName: "folder"
                text: qsTr("选择目录")
                onClicked: customAppsRootPicker.open()
            }
            MipoButton {
                visible: cardRoot.currentAppsRoot.length > 0 && cardRoot.currentAppsRoot !== cardRoot.defaultAppsRoot
                implicitHeight: 30
                text: qsTr("恢复默认")
                onClicked: {
                    var res = appRegistry.setCustomAppsRootPath("");
                    cardRoot.setLocalNotice(res && res.ok ? qsTr("已恢复子应用默认安装目录") : String((res && res.message) || qsTr("恢复失败")));
                    cardRoot.refreshApplications();
                }
            }
        }

        // Cross-platform custom default Skills save directory
        Rectangle {
            Layout.fillWidth: true
            height: 1
            color: themeManager.colors.borderSubtle
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: 10
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2
                RowLayout {
                    spacing: 6
                    Label { text: qsTr("技能默认保存目录"); color: themeManager.colors.text; font.pixelSize: 14; font.weight: Font.Medium }
                    MipoBadge {
                        visible: cardRoot.currentSkillsRoot.length > 0 && cardRoot.currentSkillsRoot !== cardRoot.defaultSkillsRoot
                        text: qsTr("已自定义")
                        tone: "accent"
                        compact: true
                    }
                }
                Label {
                    text: cardRoot.currentSkillsRoot || cardRoot.defaultSkillsRoot || qsTr("默认技能目录")
                    color: themeManager.colors.muted
                    font.pixelSize: 11
                    elide: Text.ElideMiddle
                    Layout.fillWidth: true
                }
            }
            MipoButton {
                implicitHeight: 30
                iconName: "folder"
                text: qsTr("选择目录")
                onClicked: customSkillsRootPicker.open()
            }
            MipoButton {
                visible: cardRoot.currentSkillsRoot.length > 0 && cardRoot.currentSkillsRoot !== cardRoot.defaultSkillsRoot
                implicitHeight: 30
                text: qsTr("恢复默认")
                onClicked: {
                    var res = appRegistry.setSkillsRootPath("");
                    cardRoot.setLocalNotice(res && res.ok ? qsTr("已恢复技能默认保存目录") : String((res && res.message) || qsTr("恢复失败")));
                    cardRoot.refreshApplications();
                }
            }
            MipoButton {
                implicitHeight: 30
                text: qsTr("打开目录")
                onClicked: if (typeof appRegistry.revealLocalDirectory === "function") appRegistry.revealLocalDirectory(cardRoot.currentSkillsRoot)
            }
        }

        // AI Memory encrypted vault save directory (relocated from Cloud Sync into Apps & Startup)
        Rectangle {
            Layout.fillWidth: true
            height: 1
            color: themeManager.colors.borderSubtle
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: 10
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2
                RowLayout {
                    spacing: 6
                    Label { text: qsTr("AI 记忆保存目录"); color: themeManager.colors.text; font.pixelSize: 14; font.weight: Font.Medium }
                    MipoBadge {
                        visible: cardRoot.vaultLocationInfo().isCustom === true
                        text: qsTr("已自定义")
                        tone: "accent"
                        compact: true
                    }
                }
                Label {
                    text: cardRoot.currentVaultDir() || qsTr("默认系统应用数据目录")
                    color: themeManager.colors.muted
                    font.pixelSize: 11
                    elide: Text.ElideMiddle
                    Layout.fillWidth: true
                }
            }
            MipoButton {
                visible: cardRoot.supportsCustomVaultDir()
                implicitHeight: 30
                iconName: "folder"
                text: qsTr("选择目录")
                onClicked: vaultLocationPicker.open()
            }
            MipoButton {
                visible: cardRoot.supportsCustomVaultDir() && cardRoot.vaultLocationInfo().isCustom === true
                implicitHeight: 30
                text: qsTr("恢复默认")
                onClicked: {
                    if (cardRoot.page && typeof cardRoot.page.hostRequested === "function") {
                        cardRoot.page.hostRequested("vault.location.set", {reset: true});
                    }
                }
            }
            MipoButton {
                visible: cardRoot.currentVaultDir().length > 0
                implicitHeight: 30
                text: qsTr("打开目录")
                onClicked: if (typeof appRegistry.revealLocalDirectory === "function") appRegistry.revealLocalDirectory(cardRoot.currentVaultDir())
            }
        }

        Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

        RowLayout {
            Layout.fillWidth: true
            spacing: 8
            Label {
                text: qsTr("左上角列表显示与本机启用")
                color: themeManager.colors.text
                font.pixelSize: 14
                font.bold: true
                Layout.fillWidth: true
            }
            MipoBadge {
                text: qsTr("本机已启用 ") + cardRoot.enabledAppsCount() + "/" + cardRoot.applicationApps.length
                tone: cardRoot.enabledAppsCount() > 0 ? "success" : "neutral"
                compact: true
            }
            MipoBadge {
                text: qsTr("左上角显示 ") + cardRoot.launcherVisibleAppsCount() + "/" + cardRoot.applicationApps.length
                tone: "info"
                compact: true
            }
            MipoButton {
                implicitHeight: 28
                text: qsTr("恢复默认")
                enabled: cardRoot.applicationApps.length > 0
                onClicked: {
                    appRegistry.resetAppDisplayPreferences();
                    cardRoot.setLocalNotice(qsTr("已恢复本机应用显示与默认排序"));
                }
            }
        }

        ColumnLayout {
            visible: cardRoot.applicationApps.length > 0
            Layout.fillWidth: true
            spacing: 8

            Repeater {
                model: cardRoot.applicationApps
                delegate: Rectangle {
                    id: appPrefCard
                    required property var modelData
                    required property int index
                    readonly property bool appEnabled: modelData.enabled !== false
                    readonly property bool appShown: appEnabled && modelData.showInLauncher !== false
                    Layout.fillWidth: true
                    implicitHeight: appPrefRow.implicitHeight + 20
                    radius: 11
                    color: appPrefCard.appEnabled ? themeManager.colors.surfaceRaised : themeManager.colors.surface
                    border.color: themeManager.colors.border

                    RowLayout {
                        id: appPrefRow
                        anchors.fill: parent
                        anchors.margins: 10
                        anchors.leftMargin: 12
                        anchors.rightMargin: 12
                        spacing: 10

                        MipoBadge {
                            text: "#" + (appPrefCard.index + 1)
                            tone: appPrefCard.appShown ? "accent" : "neutral"
                            compact: true
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 6
                                Label {
                                    text: String(appPrefCard.modelData.name || appPrefCard.modelData.id || "")
                                    color: appPrefCard.appEnabled ? themeManager.colors.text : themeManager.colors.faint
                                    font.pixelSize: 13
                                    font.bold: true
                                    elide: Text.ElideRight
                                }
                                MipoBadge {
                                    visible: String(appPrefCard.modelData.id || "") === cardRoot.defaultAppId
                                    text: qsTr("默认启动")
                                    tone: "accent"
                                    compact: true
                                }
                                MipoBadge {
                                    visible: !appPrefCard.appEnabled
                                    text: qsTr("本机已停用")
                                    tone: "danger"
                                    compact: true
                                }
                                MipoBadge {
                                    visible: appPrefCard.appEnabled && !appPrefCard.appShown
                                    text: qsTr("菜单已隐藏")
                                    tone: "warning"
                                    compact: true
                                }
                            }
                            Label {
                                text: String(appPrefCard.modelData.id || "") + (appPrefCard.modelData.description ? (" · " + String(appPrefCard.modelData.description)) : "")
                                color: themeManager.colors.muted
                                font.pixelSize: 11
                                elide: Text.ElideRight
                                Layout.fillWidth: true
                            }
                        }

                        RowLayout {
                            spacing: 4
                            MipoButton {
                                implicitHeight: 26
                                leftPadding: 8; rightPadding: 8
                                text: qsTr("置顶")
                                enabled: appPrefCard.index > 0
                                onClicked: {
                                    appRegistry.moveLauncherApp(appPrefCard.modelData.id, -9999);
                                    cardRoot.setLocalNotice(qsTr("已置顶：") + appPrefCard.modelData.name);
                                }
                            }
                            MipoButton {
                                implicitHeight: 26
                                leftPadding: 8; rightPadding: 8
                                text: qsTr("上移")
                                enabled: appPrefCard.index > 0
                                onClicked: {
                                    appRegistry.moveLauncherApp(appPrefCard.modelData.id, -1);
                                    cardRoot.setLocalNotice(qsTr("已上移：") + appPrefCard.modelData.name);
                                }
                            }
                            MipoButton {
                                implicitHeight: 26
                                leftPadding: 8; rightPadding: 8
                                text: qsTr("下移")
                                enabled: appPrefCard.index < cardRoot.applicationApps.length - 1
                                onClicked: {
                                    appRegistry.moveLauncherApp(appPrefCard.modelData.id, 1);
                                    cardRoot.setLocalNotice(qsTr("已下移：") + appPrefCard.modelData.name);
                                }
                            }
                        }

                        RowLayout {
                            spacing: 6
                            Label {
                                text: qsTr("左上角显示")
                                color: appPrefCard.appEnabled ? themeManager.colors.textSecondary : themeManager.colors.faint
                                font.pixelSize: 12
                            }
                            MipoSwitch {
                                checked: appPrefCard.appShown
                                enabled: appPrefCard.appEnabled
                                onToggled: {
                                    appRegistry.setAppShownInLauncher(appPrefCard.modelData.id, checked);
                                    cardRoot.setLocalNotice((checked ? qsTr("已在左上角显示：") : qsTr("已从左上角隐藏：")) + appPrefCard.modelData.name);
                                }
                            }
                        }

                        RowLayout {
                            spacing: 6
                            Label {
                                text: qsTr("本机启用")
                                color: themeManager.colors.textSecondary
                                font.pixelSize: 12
                            }
                            MipoSwitch {
                                checked: appPrefCard.appEnabled
                                onToggled: {
                                    appRegistry.setAppEnabled(appPrefCard.modelData.id, checked);
                                    cardRoot.setLocalNotice((checked ? qsTr("已在本机启用应用：") : qsTr("已在本机停用应用：")) + appPrefCard.modelData.name);
                                }
                            }
                        }
                    }
                }
            }
        }

        Label {
            visible: cardRoot.applicationApps.length === 0
            text: qsTr("当前没有已安装的本机应用。可从左上角 MIPO 菜单打开应用市场。")
            color: themeManager.colors.faint
            font.pixelSize: 12
            wrapMode: Text.WordWrap
            Layout.fillWidth: true
        }
    }
}
