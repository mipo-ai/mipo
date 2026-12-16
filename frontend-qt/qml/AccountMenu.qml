import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Effects

Item {
    id: menu
    property bool open: false
    property bool signedIn: false
    property bool guestMode: false
    property bool superAdmin: false
    property bool isOfflineEdition: false
    property bool proLicensed: false
    property string email: ""
    property string displayName: ""
    property string avatar: "person"
    property string connectionState: "none"
    property bool needsOnlineReauth: false
    property string accountRole: ""
    property string deviceName: ""
    property double storageUsedBytes: 0
    property double storageQuotaBytes: 500 * 1024 * 1024
    property bool storageUpgradeEnabled: false
    property string currentVersion: Qt.application.version || "2.0.0"
    property bool updateAvailable: false
    property string latestVersion: ""
    property string updateState: "idle"
    property int updateProgressPercent: 0
    property bool updateReadyToRestart: false
    property bool editingProfile: false
    property string profileNameDraft: ""
    property string avatarDraft: "person"
    property double lastClosedAt: 0
    signal closeRequested()
    signal settingsRequested()
    signal guideRequested()
    signal licenseRequested()
    signal syncSettingsRequested()
    signal syncNowRequested()
    signal storageUpgradeRequested()
    signal updateCheckRequested()
    signal updateInstallRequested()
    signal updateRestartRequested()
    signal profileSaveRequested(string username, string avatar)
    signal signInRequested()
    signal signOutRequested()
    signal reconnectRequested()

    function avatarEmoji(value) {
        switch (value) {
        case "sparkle": return "✨";
        case "brain": return "🧠";
        case "robot": return "🤖";
        case "star": return "⭐";
        case "leaf": return "🌿";
        case "rocket": return "🚀";
        case "moon": return "🌙";
        default: return "🙂";
        }
    }
    function cancelProfileEdit() {
        editingProfile = false;
        profileNameDraft = displayName;
        avatarDraft = avatar || "person";
    }
    onOpenChanged: {
        if (open) {
            cancelProfileEdit();
            accountPopup.open();
        } else if (accountPopup.visible) {
            accountPopup.close();
        }
    }

    z: 50
    width: 352
    readonly property int contentInnerWidth: width - 36
    height: contentCol.implicitHeight + 36

    function isAvatarUrl(value) {
        var v = String(value || "");
        return v.indexOf("http://") === 0 || v.indexOf("https://") === 0 || v.indexOf("data:image/") === 0 || v.indexOf("file://") === 0;
    }
    function connectionStateColor() {
        if (menu.connectionState === "online") return themeManager.colors.success;
        if (menu.connectionState === "connecting") return themeManager.colors.warning;
        if (menu.connectionState === "offline") return themeManager.colors.danger;
        return themeManager.colors.accentBorder;
    }
    function connectionStateLabel() {
        if (menu.connectionState === "online") return qsTr("已连接");
        if (menu.connectionState === "connecting") return qsTr("连接中…");
        if (menu.connectionState === "offline") return menu.needsOnlineReauth ? qsTr("会话已过期") : qsTr("离线 · 重连");
        return "";
    }
    function connectionStateTone() {
        if (menu.connectionState === "online") return "success";
        if (menu.connectionState === "connecting") return "warning";
        if (menu.connectionState === "offline") return "danger";
        return "neutral";
    }
    function formatStorageMb(bytes) {
        var b = Math.max(0, Number(bytes || 0));
        if (b >= 1024 * 1024 * 1024) return (b / (1024 * 1024 * 1024)).toFixed(2) + " GB";
        var mb = b / (1024 * 1024);
        if (mb >= 100 || Math.abs(mb - Math.round(mb)) < 0.05) return Math.round(mb) + " MB";
        if (mb >= 0.1) return mb.toFixed(1) + " MB";
        if (b > 0) return "< 0.1 MB";
        return "0 MB";
    }
    function storageQuotaSafe() {
        return Math.max(1, Number(menu.storageQuotaBytes || (500 * 1024 * 1024)));
    }
    function storageRatio() {
        return Math.min(1.0, Math.max(0.0, Number(menu.storageUsedBytes || 0) / storageQuotaSafe()));
    }
    function storageRemainingBytes() {
        return Math.max(0, storageQuotaSafe() - Number(menu.storageUsedBytes || 0));
    }
    function isStorageFull() {
        return Number(menu.storageUsedBytes || 0) >= storageQuotaSafe();
    }
    function roleLabel() {
        if (superAdmin) return qsTr("超级管理员");
        if (accountRole === "admin") return qsTr("管理员");
        if (accountRole === "user") return qsTr("普通用户");
        return accountRole || qsTr("普通用户");
    }

    Popup {
        id: accountPopup
        x: 0
        y: 0
        width: menu.width
        implicitWidth: menu.width
        contentWidth: menu.contentInnerWidth
        height: menu.height
        implicitHeight: menu.height
        padding: 18
        modal: false
        focus: true
        popupType: Qt.platform.os === "osx" ? Popup.Window : Popup.Item
        closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
        onClosed: {
            menu.lastClosedAt = Date.now();
            if (menu.open) menu.closeRequested();
        }

        background: Rectangle {
            implicitWidth: menu.width
            implicitHeight: menu.height
            radius: 14
            color: themeManager.colors.surfaceElevated
            border.color: themeManager.colors.borderStrong
            border.width: 1
        }

        contentItem: Item {
            width: menu.contentInnerWidth
            implicitWidth: menu.contentInnerWidth
            implicitHeight: contentCol.implicitHeight
            clip: true

            ColumnLayout {
                id: contentCol
                width: menu.contentInnerWidth
                spacing: 12

        RowLayout {
            Layout.fillWidth: true
            spacing: 12
            Item {
                Layout.preferredWidth: 48; Layout.preferredHeight: 48
                Rectangle {
                    id: menuAvatarRing
                    anchors.centerIn: parent
                    width: 48; height: 48; radius: 24
                    color: "transparent"
                    border.width: menu.connectionState !== "none" ? 2 : 1
                    border.color: menu.connectionStateColor()
                    opacity: 1.0
                    Behavior on border.color {
                        enabled: !themeManager.reducedMotion
                        ColorAnimation { duration: 180; easing.type: Easing.OutCubic }
                    }
                    SequentialAnimation {
                        running: menu.connectionState === "connecting" && !themeManager.reducedMotion
                        loops: Animation.Infinite
                        onRunningChanged: if (!running) menuAvatarRing.opacity = 1.0
                        NumberAnimation { target: menuAvatarRing; property: "opacity"; to: 0.42; duration: 700; easing.type: Easing.InOutSine }
                        NumberAnimation { target: menuAvatarRing; property: "opacity"; to: 1.0; duration: 700; easing.type: Easing.InOutSine }
                    }
                }
                Rectangle {
                    anchors.centerIn: parent
                    width: 40; height: 40; radius: 20
                    color: themeManager.colors.accentSurface
                    border.width: menu.connectionState === "none" ? 1 : 0
                    border.color: themeManager.colors.accentBorder
                    Image {
                        anchors.fill: parent; anchors.margins: 2
                        visible: menu.isAvatarUrl(menu.avatar)
                        source: menu.isAvatarUrl(menu.avatar) ? menu.avatar : ""
                        fillMode: Image.PreserveAspectCrop; asynchronous: true; mipmap: true
                    }
                    Text {
                        anchors.centerIn: parent
                        visible: !menu.isAvatarUrl(menu.avatar)
                        text: menu.avatarEmoji(menu.avatar); font.pixelSize: 20
                    }
                }
            }
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 5
                Label { text: menu.displayName || menu.email || qsTr("本地工作空间"); color: themeManager.colors.text; font.pixelSize: 15; font.bold: true; elide: Text.ElideRight; Layout.fillWidth: true }
                Flow {
                    Layout.fillWidth: true
                    spacing: 6
                    MipoBadge {
                        text: menu.signedIn ? menu.roleLabel() : qsTr("本地模式")
                        tone: menu.signedIn ? "accent" : "neutral"
                        compact: true
                    }
                    MipoBadge {
                        visible: menu.proLicensed
                        text: qsTr("永久授权")
                        tone: "success"
                        compact: true
                    }
                    MipoBadge {
                        id: connectionStatusBadge
                        visible: menu.connectionStateLabel().length > 0
                        text: menu.connectionStateLabel()
                        tone: menu.connectionStateTone()
                        dot: true
                        compact: true
                        MouseArea {
                            id: connectionBadgeMouse
                            anchors.fill: parent
                            enabled: menu.connectionState === "offline"
                            hoverEnabled: enabled
                            cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
                            onClicked: {
                                if (menu.needsOnlineReauth) {
                                    menu.closeRequested();
                                    menu.signInRequested();
                                } else {
                                    menu.reconnectRequested();
                                }
                            }
                        }
                        ToolTip.visible: connectionBadgeMouse.containsMouse && menu.connectionState === "offline"
                        ToolTip.text: menu.needsOnlineReauth
                            ? qsTr("点击重新在线认证以恢复云同步")
                            : qsTr("点击立即重新连接服务器")
                        ToolTip.delay: 250
                    }
                }
            }
            MipoButton { Layout.alignment: Qt.AlignTop; text: "×"; flat: true; implicitWidth: 28; implicitHeight: 28; leftPadding: 0; rightPadding: 0; onClicked: menu.closeRequested() }
        }

        Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.border }

        ColumnLayout {
            visible: menu.editingProfile
            Layout.fillWidth: true
            spacing: 8
            Label { text: qsTr("用户名"); color: themeManager.colors.muted; font.pixelSize: 12 }
            MipoTextField {
                Layout.fillWidth: true
                text: menu.profileNameDraft
                maximumLength: 40
                placeholderText: qsTr("输入用户名")
                onTextEdited: menu.profileNameDraft = text
            }
            Label { text: qsTr("选择头像"); color: themeManager.colors.muted; font.pixelSize: 12 }
            Flow {
                Layout.fillWidth: true
                spacing: 6
                Repeater {
                    model: ["person", "sparkle", "brain", "robot", "star", "leaf", "rocket", "moon"]
                    delegate: MipoButton {
                        implicitWidth: 38
                        implicitHeight: 38
                        leftPadding: 0
                        rightPadding: 0
                        text: menu.avatarEmoji(modelData)
                        highlighted: menu.avatarDraft === modelData
                        onClicked: menu.avatarDraft = modelData
                    }
                }
            }
            RowLayout {
                Layout.fillWidth: true
                Layout.topMargin: 4
                spacing: 8
                MipoButton {
                    Layout.fillWidth: true
                    Layout.preferredWidth: 1
                    variant: "primary"
                    text: qsTr("保存资料")
                    enabled: menu.profileNameDraft.trim().length > 0
                    onClicked: menu.profileSaveRequested(menu.profileNameDraft.trim(), menu.avatarDraft)
                }
                MipoButton {
                    Layout.fillWidth: true
                    Layout.preferredWidth: 1
                    text: qsTr("取消")
                    onClicked: menu.cancelProfileEdit()
                }
            }
        }

        ColumnLayout {
            visible: !menu.editingProfile
            Layout.fillWidth: true
            spacing: 10
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: infoMetaCol.implicitHeight + 20
                radius: 10
                color: themeManager.colors.surfaceMuted
                border.color: themeManager.colors.borderSubtle
                border.width: 1
                ColumnLayout {
                    id: infoMetaCol
                    anchors.fill: parent
                    anchors.margins: 10
                    spacing: 8
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        Label { text: qsTr("邮箱"); color: themeManager.colors.muted; font.pixelSize: 12; Layout.preferredWidth: 48 }
                        Label {
                            text: menu.email || qsTr("未开启云同步（纯本地运行）")
                            color: menu.email ? themeManager.colors.text : themeManager.colors.muted
                            font.pixelSize: 12
                            elide: Text.ElideRight
                            Layout.fillWidth: true
                        }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        Label { text: qsTr("用户名"); color: themeManager.colors.muted; font.pixelSize: 12; Layout.preferredWidth: 48 }
                        Label { text: menu.displayName || qsTr("未设置"); color: themeManager.colors.textSecondary; font.pixelSize: 12; elide: Text.ElideRight; Layout.fillWidth: true }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        Label { text: qsTr("设备"); color: themeManager.colors.muted; font.pixelSize: 12; Layout.preferredWidth: 48 }
                        Label { text: menu.deviceName || qsTr("当前设备"); color: themeManager.colors.textSecondary; font.pixelSize: 12; elide: Text.ElideRight; Layout.fillWidth: true }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        Label { text: qsTr("版本"); color: themeManager.colors.muted; font.pixelSize: 12; Layout.preferredWidth: 48 }
                        Label { text: "v" + (menu.currentVersion || Qt.application.version || "2.0.0"); color: themeManager.colors.textSecondary; font.pixelSize: 12; Layout.fillWidth: true }
                        MipoBadge {
                            text: menu.updateReadyToRestart
                                ? qsTr("已下载，待重启")
                                : (menu.updateState === "paused"
                                    ? (qsTr("已暂停 ") + menu.updateProgressPercent + "%")
                                    : (menu.updateState === "downloading"
                                        ? (qsTr("下载中 ") + menu.updateProgressPercent + "%")
                                        : (menu.updateState === "verifying"
                                            ? qsTr("校验中…")
                                            : (menu.updateAvailable ? (qsTr("可更新 v") + menu.latestVersion) : qsTr("当前版本")))))
                            tone: menu.updateReadyToRestart ? "success" : (menu.updateState === "paused" ? "warning" : (menu.updateAvailable ? "accent" : "neutral"))
                            compact: true
                        }
                    }
                }
            }

            // Cloud Storage Usage & Optional Upgrade Section (Standard Edition)
            Rectangle {
                id: storageQuotaCard
                visible: menu.signedIn && !menu.isOfflineEdition
                Layout.fillWidth: true
                implicitHeight: storageQuotaCol.implicitHeight + 18
                radius: 10
                color: menu.isStorageFull() ? themeManager.colors.dangerSurface : themeManager.colors.surfaceMuted
                border.color: menu.isStorageFull() ? themeManager.colors.dangerBorder : themeManager.colors.borderSubtle
                border.width: 1

                ColumnLayout {
                    id: storageQuotaCol
                    anchors.fill: parent
                    anchors.margins: 9
                    spacing: 6

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 6
                        Label {
                            text: qsTr("云存储空间")
                            color: themeManager.colors.text
                            font.pixelSize: 12
                            font.weight: Font.DemiBold
                            Layout.fillWidth: true
                        }
                        Label {
                            text: menu.storageUpgradeEnabled
                                ? (menu.isStorageFull()
                                    ? qsTr("已满 · 剩余 0 MB")
                                    : (qsTr("剩余 ") + menu.formatStorageMb(menu.storageRemainingBytes())))
                                : (menu.formatStorageMb(menu.storageUsedBytes) + " / " + menu.formatStorageMb(menu.storageQuotaSafe()))
                            color: menu.isStorageFull()
                                ? themeManager.colors.danger
                                : (menu.storageRatio() >= 0.85 ? themeManager.colors.warning : themeManager.colors.muted)
                            font.pixelSize: 11
                            font.weight: menu.isStorageFull() ? Font.DemiBold : Font.Normal
                        }
                    }

                    Rectangle {
                        Layout.fillWidth: true
                        height: 6
                        radius: 3
                        color: themeManager.colors.surface
                        Rectangle {
                            width: menu.storageUsedBytes > 0
                                ? Math.min(parent.width, Math.max(6, parent.width * menu.storageRatio()))
                                : 0
                            height: parent.height
                            radius: 3
                            color: menu.isStorageFull()
                                ? themeManager.colors.danger
                                : (menu.storageRatio() >= 0.85 ? themeManager.colors.warning : themeManager.colors.accent)
                            Behavior on width { enabled: !themeManager.reducedMotion; NumberAnimation { duration: 220; easing.type: Easing.OutCubic } }
                        }
                    }

                    Label {
                        visible: menu.storageUpgradeEnabled && !menu.isStorageFull()
                        Layout.fillWidth: true
                        text: qsTr("已用 ") + menu.formatStorageMb(menu.storageUsedBytes) + " / " + menu.formatStorageMb(menu.storageQuotaSafe())
                        color: themeManager.colors.faint
                        font.pixelSize: 10
                    }

                    Label {
                        visible: menu.isStorageFull()
                        Layout.fillWidth: true
                        Layout.preferredWidth: menu.contentInnerWidth - 18
                        Layout.maximumWidth: menu.contentInnerWidth - 18
                        wrapMode: Text.WordWrap
                        text: menu.storageUpgradeEnabled
                            ? qsTr("存储空间已满，升级扩容后可继续保存更多云端数据。")
                            : qsTr("存储空间已满，请清理部分云端数据后再试。")
                        color: themeManager.colors.dangerText
                        font.pixelSize: 11
                    }

                    MipoButton {
                        visible: menu.storageUpgradeEnabled && menu.isStorageFull()
                        Layout.fillWidth: true
                        implicitHeight: 30
                        variant: "primary"
                        text: qsTr("升级存储空间")
                        onClicked: {
                            menu.closeRequested();
                            menu.storageUpgradeRequested();
                        }
                    }
                }
            }
            MipoButton {
                visible: menu.updateAvailable || menu.updateReadyToRestart
                Layout.fillWidth: true
                variant: "primary"
                iconName: "sync"
                text: menu.updateReadyToRestart
                    ? (qsTr("重启并完成 v") + menu.latestVersion + qsTr(" 更新"))
                    : (menu.updateState === "downloading"
                        ? (qsTr("下载更新中 ") + menu.updateProgressPercent + qsTr("%（点击查看）"))
                        : (menu.updateState === "verifying"
                            ? qsTr("正在校验更新包（点击查看）")
                            : (qsTr("立即更新至 v") + menu.latestVersion)))
                onClicked: {
                    menu.closeRequested();
                    if (menu.updateReadyToRestart) {
                        menu.updateRestartRequested();
                    } else if (menu.updateState === "available") {
                        menu.settingsRequested();
                        menu.updateInstallRequested();
                    } else if (menu.updateState === "idle" || menu.updateState === "failed") {
                        menu.settingsRequested();
                        menu.updateCheckRequested();
                    } else {
                        menu.settingsRequested();
                    }
                }
            }
            Label {
                text: menu.signedIn
                    ? qsTr("记忆、技能与自动化任务均本地加密保存；邮箱账号仅用于付费子应用授权与可选云同步，退出不会影响本地数据。")
                    : qsTr("当前为本地模式，记忆、技能与自动化任务均可离线使用；仅付费子应用授权或云同步需要登录邮箱。")
                color: themeManager.colors.faint
                font.pixelSize: 11
                lineHeight: 1.4
                wrapMode: Text.WordWrap
                Layout.fillWidth: true
                Layout.preferredWidth: menu.contentInnerWidth
                Layout.maximumWidth: menu.contentInnerWidth
            }
            GridLayout {
                Layout.fillWidth: true
                columns: 2
                columnSpacing: 8
                rowSpacing: 8
                MipoButton {
                    iconName: "shield"
                    text: menu.proLicensed ? qsTr("授权管理") : qsTr("激活授权")
                    Layout.fillWidth: true
                    Layout.preferredWidth: 1
                    onClicked: { menu.licenseRequested(); menu.closeRequested(); }
                }
                MipoButton {
                    iconName: "sync"
                    text: qsTr("云同步")
                    Layout.fillWidth: true
                    Layout.preferredWidth: 1
                    onClicked: { menu.syncNowRequested(); menu.closeRequested(); }
                }
                MipoButton {
                    visible: menu.signedIn
                    iconName: "user"
                    text: qsTr("编辑资料")
                    Layout.fillWidth: true
                    Layout.preferredWidth: 1
                    onClicked: {
                        menu.profileNameDraft = menu.displayName;
                        menu.avatarDraft = menu.avatar || "person";
                        menu.editingProfile = true;
                    }
                }
                MipoButton {
                    iconName: "settings"
                    text: qsTr("设置")
                    Layout.fillWidth: true
                    Layout.preferredWidth: 1
                    onClicked: { menu.settingsRequested(); menu.closeRequested(); }
                }
                MipoButton {
                    iconName: "star"
                    text: qsTr("新手指引")
                    Layout.fillWidth: true
                    Layout.preferredWidth: 1
                    Layout.columnSpan: menu.signedIn ? 2 : 1
                    onClicked: { menu.guideRequested(); menu.closeRequested(); }
                }
            }
            Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }
            MipoButton {
                variant: menu.signedIn ? "danger" : "primary"
                text: menu.signedIn ? qsTr("退出云同步") : qsTr("登录开启云同步")
                Layout.fillWidth: true
                onClicked: {
                    if (menu.signedIn) menu.signOutRequested();
                    else menu.signInRequested();
                    menu.closeRequested();
                }
            }
        }
        }
        }
    }
}
