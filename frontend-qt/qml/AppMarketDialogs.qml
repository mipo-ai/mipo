import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Dialogs 6.8
import QtQuick.Layouts 6.8
import QtQuick.Effects

Item {
    id: dialogs
    required property var page

    function openPackagePicker() { packagePicker.open(); }
    function openDevSpec() { devSpecDialog.open(); }
    function openUninstallDialog() { uninstallDialog.open(); }
    function openRollbackDialog(appData) {
        if (!appData || !appData.id) return;
        rollbackDialog.targetApp = appData;
        rollbackDialog.policy = dialogs.page.rollbackPolicyFor(appData.id);
        rollbackDialog.candidates = dialogs.page.rollbackCandidatesFor(appData);
        var defaultChoice = "";
        for (var i = 0; i < rollbackDialog.candidates.length; i++) {
            var item = rollbackDialog.candidates[i];
            if (item && !item.active && item.allowed === true) {
                if (item.previous === true) {
                    defaultChoice = String(item.version);
                    break;
                }
                if (!defaultChoice) defaultChoice = String(item.version);
            }
        }
        rollbackDialog.selectedVersion = defaultChoice;
        rollbackDialog.open();
    }
    function openInstallDirDialog(appData) {
        installDirDialog.targetApp = appData;
        installDirDialog.selectedInstallRoot = appRegistry.appsRootPath();
        installDirDialog.open();
    }
    function openShortcutMenu(buttonItem, appData) {
        shortcutMenuPopup.targetApp = appData;
        var pos = buttonItem.mapToItem(dialogs.page, 0, buttonItem.height + 6);
        shortcutMenuPopup.x = Math.max(12, Math.min(dialogs.page.width - shortcutMenuPopup.width - 12, pos.x));
        shortcutMenuPopup.y = Math.max(12, Math.min(dialogs.page.height - 200, pos.y));
        shortcutMenuPopup.open();
    }

    FolderDialog {
        id: packagePicker
        title: qsTr("选择包含 manifest.json 或 mipo-app.json 的本机应用目录")
        onAccepted: dialogs.page.installSelected(packagePicker.selectedFolder.toString())
    }
    FolderDialog {
        id: devFolderPicker
        title: qsTr("选择符合 MAPS v3 规范的第三方应用目录")
        onAccepted: dialogs.page.validateDeveloperDirectory(selectedFolder.toString())
    }
    FolderDialog {
        id: appInstallTargetPicker
        title: qsTr("选择该子应用的安装目录")
        onAccepted: {
            var localPath = appRegistry.urlToLocalPath(selectedFolder.toString());
            if (localPath && localPath.length > 0) {
                installDirDialog.selectedInstallRoot = localPath;
            }
        }
    }
    Dialog {
        id: installDirDialog
        property var targetApp: null
        property string selectedInstallRoot: ""
        width: 480
        modal: true
        dim: true
        padding: 22
        anchors.centerIn: Overlay.overlay
        background: Rectangle {
            radius: 16
            color: themeManager.colors.surfaceElevated
            border.color: themeManager.colors.borderStrong
            layer.enabled: true
            layer.effect: MultiEffect {
                shadowEnabled: true
                shadowColor: themeManager.colors.shadow
                shadowBlur: 0.55
                shadowVerticalOffset: 10
            }
        }
        contentItem: ColumnLayout {
            spacing: 14
            Label {
                text: qsTr("选择安装目录 · ") + (installDirDialog.targetApp ? String(installDirDialog.targetApp.name || installDirDialog.targetApp.id || "") : "")
                color: themeManager.colors.text
                font.pixelSize: 17
                font.bold: true
            }
            Label {
                text: qsTr("子应用将独立安装到所选目录，后续升级与版本回滚均在此目录内完成，不影响账号数据。")
                color: themeManager.colors.muted
                font.pixelSize: 12
                wrapMode: Text.WordWrap
                Layout.fillWidth: true
            }
            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                MipoTextField {
                    Layout.fillWidth: true
                    readOnly: true
                    text: installDirDialog.selectedInstallRoot
                }
                MipoButton {
                    iconName: "folder"
                    text: qsTr("更改目录…")
                    onClicked: appInstallTargetPicker.open()
                }
            }
            RowLayout {
                Layout.fillWidth: true
                Item { Layout.fillWidth: true }
                MipoButton {
                    text: qsTr("取消")
                    onClicked: installDirDialog.close()
                }
                MipoButton {
                    variant: "primary"
                    text: qsTr("开始安装")
                    enabled: installDirDialog.selectedInstallRoot.trim().length > 0 && installDirDialog.targetApp !== null
                    onClicked: {
                        var app = installDirDialog.targetApp;
                        var dir = installDirDialog.selectedInstallRoot.trim();
                        installDirDialog.close();
                        if (app) dialogs.page.confirmMarketplaceInstall(app, dir);
                    }
                }
            }
        }
    }
    Dialog {
        id: devSpecDialog
        width: Math.min(720, (Overlay.overlay ? Overlay.overlay.width : 800) - 48)
        height: Math.min(620, (Overlay.overlay ? Overlay.overlay.height : 700) - 64)
        modal: true
        dim: true
        padding: 20
        anchors.centerIn: Overlay.overlay
        background: Rectangle {
            radius: 16
            color: themeManager.colors.surfaceElevated
            border.color: themeManager.colors.borderStrong
            layer.enabled: true
            layer.effect: MultiEffect {
                shadowEnabled: true
                shadowColor: themeManager.colors.shadow
                shadowBlur: 0.55
                shadowVerticalOffset: 10
            }
        }
        contentItem: ColumnLayout {
            spacing: 12

            RowLayout {
                Layout.fillWidth: true
                spacing: 10
                Icon { name: "toolbox"; size: 18; color: themeManager.colors.accent }
                Label { text: qsTr("MIPO 第三方应用开发规范与上架入口 (MAPS v3)"); color: themeManager.colors.text; font.pixelSize: 17; font.bold: true; Layout.fillWidth: true }
                MipoButton { text: qsTr("关闭"); onClicked: devSpecDialog.close() }
            }

            ScrollView {
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                contentWidth: availableWidth

                ColumnLayout {
                    width: parent.width
                    spacing: 12

                    MipoCard {
                        Layout.fillWidth: true
                        Layout.preferredHeight: specIntroCol.implicitHeight + 24
                        color: themeManager.colors.accentSurface
                        accentBordered: true
                        ColumnLayout {
                            id: specIntroCol
                            anchors.left: parent.left; anchors.right: parent.right; anchors.verticalCenter: parent.verticalCenter
                            anchors.leftMargin: 14; anchors.rightMargin: 14
                            spacing: 6
                            Label { text: qsTr("开放平台应用规范核心要求"); color: themeManager.colors.accentText; font.pixelSize: 14; font.bold: true }
                            Label {
                                Layout.fillWidth: true; wrapMode: Text.WordWrap; font.pixelSize: 12; color: themeManager.colors.textSecondary
                                text: qsTr("• 清单文件：根目录提供 manifest.json（spec_version: \"3.0\"，兼容 mipo-app.json，SemVer 版本号 x.y.z，反向域名 app_id 如 com.dev.tool）。\n• 应用独立运行：支持独立原生应用（native）、独立 Web 应用（web）、后台工具（background）及外部 QML 运行时（qml），独立进程运行，崩溃不影响主平台。\n• 按需接入能力：runtime.standalone = true、requires_mipo = false 时无需打开 MIPO 主程序即可独立运行；如需 AI 记忆、Agent、Skill、加密存储或同步，可通过 MIPO Platform SDK（Rust / TypeScript / C++）按需授权调用。\n• 多版本与数据隔离：程序按 applications/<app_id>/<version>/ 多版本安装并支持回滚，用户数据存放在独立的 app-data/<account>/<app_id>/ 目录，升级不覆盖。\n• 安全约束：严禁符号链接与越界路径；单包不超过 5000 文件 / 100 MB。")
                            }
                        }
                    }

                    Rectangle {
                        Layout.fillWidth: true
                        Layout.preferredHeight: manifestExampleLbl.implicitHeight + 20
                        radius: 10
                        color: themeManager.colors.surfaceRaised
                        border.color: themeManager.colors.border
                        Label {
                            id: manifestExampleLbl
                            anchors.fill: parent; anchors.margins: 10
                            font.family: "monospace"; font.pixelSize: 11; color: themeManager.colors.textSecondary
                            text: qsTr("{\n  \"spec_version\": \"3.0\",\n  \"app_id\": \"com.yourname.my-tool\",\n  \"name\": { \"zh-CN\": \"我的效率工具\", \"en-US\": \"My Tool\" },\n  \"version\": \"1.0.0\",\n  \"publisher\": \"Your Name\",\n  \"category\": \"productivity\",\n  \"type\": \"native\",\n  \"runtime\": { \"standalone\": true, \"requires_mipo\": false },\n  \"permissions\": { \"memory.read\": \"optional\", \"files.user_selected\": \"required\" },\n  \"storage\": { \"isolated\": true, \"sync\": \"optional\" }\n}")
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 10
                        MipoButton {
                            variant: "primary"
                            iconName: "folder"
                            text: qsTr("选择应用目录并校验规范")
                            onClicked: devFolderPicker.open()
                        }
                        Label {
                            Layout.fillWidth: true
                            elide: Text.ElideMiddle
                            font.pixelSize: 12
                            color: themeManager.colors.muted
                            text: dialogs.page.devValidation ? (dialogs.page.devValidation.path || "") : qsTr("尚未选择本地应用包目录")
                        }
                    }

                    MipoCard {
                        visible: dialogs.page.devValidation !== null
                        Layout.fillWidth: true
                        Layout.preferredHeight: valCol.implicitHeight + 24
                        ColumnLayout {
                            id: valCol
                            anchors.left: parent.left; anchors.right: parent.right; anchors.verticalCenter: parent.verticalCenter
                            anchors.leftMargin: 14; anchors.rightMargin: 14
                            spacing: 6
                            RowLayout {
                                spacing: 8
                                MipoBadge {
                                    text: dialogs.page.devValidation && dialogs.page.devValidation.valid ? qsTr("规范校验通过") : qsTr("规范校验未通过")
                                    tone: dialogs.page.devValidation && dialogs.page.devValidation.valid ? "success" : "danger"
                                }
                                MipoBadge {
                                    visible: dialogs.page.devValidation && dialogs.page.devValidation.manifest && dialogs.page.devValidation.manifest.id
                                    text: dialogs.page.devValidation && dialogs.page.devValidation.manifest ? (dialogs.page.devValidation.manifest.id + " v" + dialogs.page.devValidation.manifest.version + " · " + (dialogs.page.devValidation.manifest.runtime || "native")) : ""
                                    tone: "info"
                                }
                                MipoBadge {
                                    visible: dialogs.page.devValidation && dialogs.page.devValidation.manifest
                                    text: dialogs.page.devValidation && dialogs.page.devValidation.manifest ? dialogs.page.categoryLabel(dialogs.page.devValidation.manifest) : ""
                                    tone: "custom"
                                    customColor: dialogs.page.devValidation && dialogs.page.devValidation.manifest ? dialogs.page.categoryColor(dialogs.page.devValidation.manifest) : "#64748B"
                                    compact: true
                                }
                            }
                            Label {
                                visible: dialogs.page.devValidation && dialogs.page.devValidation.sha256
                                Layout.fillWidth: true; elide: Text.ElideMiddle; font.pixelSize: 11; color: themeManager.colors.muted
                                text: dialogs.page.devValidation ? (qsTr("文件数：") + dialogs.page.devValidation.fileCount + qsTr(" · 大小：") + dialogs.page.devValidation.totalBytes + " B · SHA-256：" + dialogs.page.devValidation.sha256) : ""
                            }
                            Repeater {
                                model: dialogs.page.devValidation ? (dialogs.page.devValidation.errors || []) : []
                                delegate: Label { required property var modelData; Layout.fillWidth: true; wrapMode: Text.WordWrap; font.pixelSize: 12; color: themeManager.colors.dangerText; text: qsTr("• 错误：") + modelData }
                            }
                            Repeater {
                                model: dialogs.page.devValidation ? (dialogs.page.devValidation.warnings || []) : []
                                delegate: Label { required property var modelData; Layout.fillWidth: true; wrapMode: Text.WordWrap; font.pixelSize: 12; color: themeManager.colors.accentText; text: qsTr("• 建议：") + modelData }
                            }
                            RowLayout {
                                visible: dialogs.page.devValidation && dialogs.page.devValidation.valid
                                spacing: 10
                                Layout.topMargin: 4
                                MipoButton {
                                    text: qsTr("安装到本机试运行")
                                    onClicked: dialogs.page.installDeveloperPackage()
                                }
                                MipoButton {
                                    variant: "primary"
                                    loading: dialogs.page.devSubmitBusy
                                    text: qsTr("打包并提交到应用市场")
                                    onClicked: dialogs.page.submitDeveloperPackage()
                                }
                            }
                        }
                    }

                    MipoCard {
                        visible: dialogs.page.devSubmitResult !== null
                        Layout.fillWidth: true
                        Layout.preferredHeight: subResCol.implicitHeight + 24
                        color: dialogs.page.devSubmitResult && dialogs.page.devSubmitResult.ok ? themeManager.colors.successSurface : themeManager.colors.dangerSurface
                        ColumnLayout {
                            id: subResCol
                            anchors.left: parent.left; anchors.right: parent.right; anchors.verticalCenter: parent.verticalCenter
                            anchors.leftMargin: 14; anchors.rightMargin: 14
                            spacing: 4
                            Label {
                                Layout.fillWidth: true; wrapMode: Text.WordWrap; font.pixelSize: 13; font.bold: true
                                color: dialogs.page.devSubmitResult && dialogs.page.devSubmitResult.ok ? themeManager.colors.success : themeManager.colors.dangerText
                                text: dialogs.page.devSubmitResult ? (dialogs.page.devSubmitResult.message || "") : ""
                            }
                            Label {
                                visible: dialogs.page.devSubmitResult && dialogs.page.devSubmitResult.packagePath
                                Layout.fillWidth: true; wrapMode: Text.WrapAnywhere; font.pixelSize: 11; color: themeManager.colors.textSecondary
                                text: dialogs.page.devSubmitResult ? (qsTr(".mipoapp 归档：") + (dialogs.page.devSubmitResult.packagePath || "") + "\nSHA-256：" + (dialogs.page.devSubmitResult.sha256 || "")) : ""
                            }
                        }
                    }
                }
            }
        }
    }
    Dialog {
        id: uninstallDialog
        width: 420
        modal: true
        dim: true
        padding: 22
        anchors.centerIn: Overlay.overlay
        background: Rectangle {
            radius: 16
            color: themeManager.colors.surfaceElevated
            border.color: themeManager.colors.borderStrong
            layer.enabled: true
            layer.effect: MultiEffect {
                shadowEnabled: true
                shadowColor: themeManager.colors.shadow
                shadowBlur: 0.55
                shadowVerticalOffset: 10
            }
        }
        contentItem: ColumnLayout {
            spacing: 14
            Label { text: qsTr("卸载本机应用？"); color: themeManager.colors.text; font.pixelSize: 18; font.bold: true }
            Label { text: dialogs.page.uninstallMessage; color: themeManager.colors.textSecondary; font.pixelSize: 13; wrapMode: Text.WordWrap; Layout.fillWidth: true }
            RowLayout {
                Layout.fillWidth: true
                Item { Layout.fillWidth: true }
                MipoButton { text: qsTr("取消"); onClicked: { dialogs.page.uninstallId = ""; uninstallDialog.close() } }
                MipoButton { variant: "danger"; text: qsTr("确认卸载"); onClicked: { uninstallDialog.close(); dialogs.page.uninstallConfirmed() } }
            }
        }
    }
    Dialog {
        id: rollbackDialog
        objectName: "appRollbackDialog"
        property var targetApp: null
        property var policy: ({ rollbackEnabled: false, rollbackMinVersion: "", rollbackAllowedVersions: [] })
        property var candidates: []
        property string selectedVersion: ""
        width: 480
        modal: true
        dim: true
        padding: 22
        anchors.centerIn: Overlay.overlay
        background: Rectangle {
            radius: 16
            color: themeManager.colors.surfaceElevated
            border.color: themeManager.colors.borderStrong
            layer.enabled: true
            layer.effect: MultiEffect {
                shadowEnabled: true
                shadowColor: themeManager.colors.shadow
                shadowBlur: 0.55
                shadowVerticalOffset: 10
            }
        }
        contentItem: ColumnLayout {
            spacing: 12
            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                Icon { name: "history"; size: 18; color: themeManager.colors.accent }
                Label {
                    text: qsTr("选择回滚版本 · ") + (rollbackDialog.targetApp ? String(rollbackDialog.targetApp.name || rollbackDialog.targetApp.id || "") : "")
                    color: themeManager.colors.text
                    font.pixelSize: 17
                    font.bold: true
                    Layout.fillWidth: true
                    elide: Text.ElideRight
                }
            }
            Label {
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                font.pixelSize: 12
                color: themeManager.colors.muted
                text: qsTr("回滚仅切换子应用程序版本，不会删除或覆盖该应用的独立数据目录。")
            }
            Rectangle {
                visible: Boolean(rollbackDialog.policy && (rollbackDialog.policy.rollbackMinVersion || (rollbackDialog.policy.rollbackAllowedVersions && rollbackDialog.policy.rollbackAllowedVersions.length > 0)))
                Layout.fillWidth: true
                implicitHeight: policyBannerLbl.implicitHeight + 16
                radius: 8
                color: themeManager.colors.accentSurface
                border.color: themeManager.colors.accentBorder
                Label {
                    id: policyBannerLbl
                    anchors.fill: parent
                    anchors.margins: 8
                    wrapMode: Text.WordWrap
                    font.pixelSize: 11
                    color: themeManager.colors.accentText
                    text: {
                        var p = rollbackDialog.policy || {};
                        var parts = [];
                        if (p.rollbackMinVersion && String(p.rollbackMinVersion).length > 0) {
                            parts.push(qsTr("最低版本 v") + String(p.rollbackMinVersion));
                        }
                        if (p.rollbackAllowedVersions && p.rollbackAllowedVersions.length > 0) {
                            parts.push(qsTr("限定版本 ") + p.rollbackAllowedVersions.map(function(v) { return "v" + v; }).join(", "));
                        }
                        return qsTr("后台回滚策略限制：") + parts.join(" · ");
                    }
                }
            }
            Flickable {
                Layout.fillWidth: true
                Layout.preferredHeight: Math.min(240, Math.max(88, rollbackListCol.implicitHeight))
                contentHeight: rollbackListCol.implicitHeight
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                ColumnLayout {
                    id: rollbackListCol
                    width: parent.width
                    spacing: 6
                    Repeater {
                        model: rollbackDialog.candidates
                        delegate: Rectangle {
                            id: verRow
                            required property var modelData
                            readonly property string verStr: String(modelData.version || "")
                            readonly property bool isActive: modelData.active === true
                            readonly property bool isAllowed: !isActive && modelData.allowed === true
                            readonly property bool isSelected: isAllowed && rollbackDialog.selectedVersion === verStr
                            objectName: "rollbackVersionOption_" + verStr
                            Layout.fillWidth: true
                            implicitHeight: verRowLayout.implicitHeight + 18
                            radius: 10
                            color: isSelected
                                ? themeManager.colors.accentSurface
                                : (verRowMouse.containsMouse && isAllowed ? themeManager.colors.surfaceRaised : themeManager.colors.surface)
                            border.color: isSelected
                                ? themeManager.colors.accent
                                : (isActive ? themeManager.colors.borderStrong : themeManager.colors.border)
                            border.width: isSelected ? 1.5 : 1
                            opacity: (!isActive && !isAllowed) ? 0.58 : 1.0

                            MouseArea {
                                id: verRowMouse
                                anchors.fill: parent
                                z: 2
                                hoverEnabled: true
                                enabled: verRow.isAllowed
                                cursorShape: verRow.isAllowed ? Qt.PointingHandCursor : Qt.ForbiddenCursor
                                onClicked: rollbackDialog.selectedVersion = verRow.verStr
                            }

                            RowLayout {
                                id: verRowLayout
                                anchors.left: parent.left
                                anchors.right: parent.right
                                anchors.verticalCenter: parent.verticalCenter
                                anchors.leftMargin: 12
                                anchors.rightMargin: 12
                                spacing: 10
                                Rectangle {
                                    width: 16
                                    height: 16
                                    radius: 8
                                    color: "transparent"
                                    border.width: 1.5
                                    border.color: verRow.isSelected
                                        ? themeManager.colors.accent
                                        : (verRow.isAllowed ? themeManager.colors.borderStrong : themeManager.colors.border)
                                    Rectangle {
                                        visible: verRow.isSelected
                                        anchors.centerIn: parent
                                        width: 8
                                        height: 8
                                        radius: 4
                                        color: themeManager.colors.accent
                                    }
                                }
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2
                                    RowLayout {
                                        Layout.fillWidth: true
                                        spacing: 6
                                        Label {
                                            text: "v" + verRow.verStr
                                            color: themeManager.colors.text
                                            font.pixelSize: 13
                                            font.bold: true
                                        }
                                        MipoBadge {
                                            visible: verRow.isActive
                                            text: qsTr("当前版本")
                                            tone: "success"
                                            compact: true
                                        }
                                        MipoBadge {
                                            visible: !verRow.isActive && verRow.modelData.previous === true
                                            text: qsTr("上一版本")
                                            tone: "info"
                                            compact: true
                                        }
                                        MipoBadge {
                                            visible: !verRow.isActive && !verRow.isAllowed
                                            text: qsTr("策略限制")
                                            tone: "danger"
                                            compact: true
                                        }
                                        Item { Layout.fillWidth: true }
                                    }
                                    Label {
                                        visible: !verRow.isActive && !verRow.isAllowed && String(verRow.modelData.blockedReason || "").length > 0
                                        text: String(verRow.modelData.blockedReason || "")
                                        color: themeManager.colors.dangerText
                                        font.pixelSize: 11
                                        wrapMode: Text.WordWrap
                                        Layout.fillWidth: true
                                    }
                                }
                            }
                        }
                    }
                }
            }
            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                Item { Layout.fillWidth: true }
                MipoButton {
                    text: qsTr("取消")
                    onClicked: rollbackDialog.close()
                }
                MipoButton {
                    objectName: "confirmRollbackButton"
                    variant: "primary"
                    enabled: rollbackDialog.selectedVersion.length > 0 && rollbackDialog.targetApp !== null
                    text: rollbackDialog.selectedVersion.length > 0
                        ? (qsTr("确认回滚至 v") + rollbackDialog.selectedVersion)
                        : qsTr("确认回滚")
                    onClicked: {
                        var app = rollbackDialog.targetApp;
                        var ver = rollbackDialog.selectedVersion;
                        rollbackDialog.close();
                        if (app && ver) dialogs.page.rollbackAppToVersion(app, ver);
                    }
                }
            }
        }
    }
    Popup {
        id: shortcutMenuPopup
        property var targetApp: null
        width: 224
        padding: 10
        modal: false
        popupType: Qt.platform.os === "osx" ? Popup.Window : Popup.Item
        closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
        background: Rectangle {
            radius: 12
            color: themeManager.colors.surfaceElevated
            border.color: themeManager.colors.borderStrong
            border.width: 1
        }
        contentItem: ColumnLayout {
            spacing: 6
            MipoButton {
                Layout.fillWidth: true
                flat: true
                implicitHeight: 32
                iconName: "fullscreen"
                text: qsTr("作为独立子应用打开")
                onClicked: {
                    var target = shortcutMenuPopup.targetApp;
                    shortcutMenuPopup.close();
                    if (target) dialogs.page.standaloneAppLaunchRequested(target);
                }
            }
            MipoButton {
                Layout.fillWidth: true
                flat: true
                implicitHeight: 32
                iconName: "folder"
                text: qsTr("显示独立子应用图标位置")
                onClicked: {
                    var target = shortcutMenuPopup.targetApp;
                    shortcutMenuPopup.close();
                    if (target) dialogs.page.standaloneShortcutRevealRequested(target);
                }
            }
            MipoButton {
                Layout.fillWidth: true
                flat: true
                implicitHeight: 32
                iconName: "sync"
                text: qsTr("重新生成独立子应用图标")
                onClicked: {
                    var target = shortcutMenuPopup.targetApp;
                    shortcutMenuPopup.close();
                    if (target) dialogs.page.standaloneShortcutCreateRequested(target);
                }
            }
            Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: themeManager.colors.border }
            MipoButton {
                Layout.fillWidth: true
                variant: "danger"
                implicitHeight: 32
                text: qsTr("移除独立图标（保留应用）")
                onClicked: {
                    var target = shortcutMenuPopup.targetApp;
                    shortcutMenuPopup.close();
                    if (target) dialogs.page.standaloneShortcutRemoveRequested(target);
                }
            }
        }
    }
}
