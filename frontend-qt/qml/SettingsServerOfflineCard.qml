import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "LocaleStrings.js" as Strings

ColumnLayout {
    id: root
    required property var page

    spacing: 16

    property bool showCustomServerSection: true
    property bool showLocalAuthSection: true
    property string selectedMode: "official"
    property string customUrlDraft: ""
    property string passcodeDraft: ""
    property bool deleteConfirmExpanded: false
    property string deleteSecretDraft: ""
    property bool selfHostPackageExpanded: false
    property bool selfHostUrlPending: false

    readonly property bool isOfflineEdition: (typeof mipoOfflineEdition === "boolean" && mipoOfflineEdition === true)
        || serverCfg().isOfflineEdition === true

    readonly property bool selfHostDeploymentEnabled: (typeof mipoCapabilities !== "undefined" && mipoCapabilities && mipoCapabilities.hasSelfHostDeployment === true)
        || root.isOfflineEdition
        || serverCfg().selfHostDeploymentEnabled === true

    readonly property bool showCustomServerCard: root.selfHostDeploymentEnabled
        && (root.isOfflineEdition
            || serverCfg().allowCustomServer === true
            || serverCfg().mode === "custom")

    readonly property bool selfHostPackageUnlocked: root.selfHostDeploymentEnabled
        && (root.isOfflineEdition
            || serverCfg().allowCustomServer === true
            || licStatus().proLicensed === true
            || licStatus().customServerLicensed === true
            || Boolean(page && (page.allowCustomServer || page.proLicensed || page.superAdmin)))

    function licStatus() {
        return (page && page.hostResults && page.hostResults["license.status"]) || ({});
    }

    function tr(key, fallback) {
        return page ? page.tr(key, fallback) : fallback;
    }

    function serverCfg() {
        return (page && page.hostResults && page.hostResults["server.config.get"])
            || (page && page.hostResults && page.hostResults["server.config.set"])
            || ({});
    }

    function serverTestRes() {
        return (page && page.hostResults && page.hostResults["server.config.test"]) || null;
    }

    function offlineGraceBadgeText() {
        if (root.isOfflineEdition) {
            return root.tr("settings.offlineEditionBadge", "离线买断 · 本地 + 自建");
        }
        var cfg = serverCfg();
        if (cfg.offlineGraceExpired === true) {
            return root.tr("settings.graceExpired", "30 天离线已过期 · 需重登");
        }
        var days = Number(cfg.offlineGraceDaysRemaining !== undefined ? cfg.offlineGraceDaysRemaining : 30);
        if (days > 0) {
            return root.tr("settings.graceRemainingPrefix", "离线宽限剩余 ") + days + root.tr("settings.graceRemainingSuffix", " 天");
        }
        return root.tr("settings.gracePolicy30d", "30 天离线宽限");
    }

    function refreshAll() {
        if (!page) return;
        page.hostRequested("server.config.get", {});
        page.hostRequested("sync.status", {});
    }

    function syncDraftsFromHost() {
        var cfg = serverCfg();
        if (cfg && cfg.mode) {
            if (root.isOfflineEdition) {
                selectedMode = String(cfg.mode) === "custom" ? "custom" : "local_only";
            } else {
                selectedMode = String(cfg.mode) === "custom" ? "custom" : "official";
            }
        }
        if (cfg && cfg.customServer !== undefined && customUrlDraft.length === 0) {
            customUrlDraft = String(cfg.customServer || "");
        }
    }

    Component.onCompleted: refreshAll()
    onVisibleChanged: {
        if (visible) refreshAll();
    }

    Timer {
        id: selfHostUrlGuardTimer
        interval: 10000
        repeat: false
        onTriggered: root.selfHostUrlPending = false
    }

    Connections {
        target: root.page
        function onHostResultsChanged() {
            root.syncDraftsFromHost();
            if (!root.selfHostPackageUnlocked && root.selfHostPackageExpanded) {
                root.selfHostPackageExpanded = false;
            }
            if (root.selfHostUrlPending && root.page && root.page.hostResults) {
                var dlRes = root.page.hostResults["server.selfhost.download_url"];
                if (dlRes && dlRes.url) {
                    selfHostUrlGuardTimer.stop();
                    root.selfHostUrlPending = false;
                    var targetUrl = String(dlRes.url);
                    if (targetUrl.indexOf("https://") === 0) {
                        Qt.openUrlExternally(targetUrl);
                        if (typeof root.page.operationCompleted === "function") {
                            root.page.operationCompleted(dlRes.authenticated === true
                                ? root.tr("settings.selfhostOpenedUnlocked", "已跳转到官网私有部署下载页并自动解锁离线包")
                                : root.tr("settings.selfhostOpened", "已跳转到官网私有部署下载页"));
                        }
                    }
                }
            }
        }
    }

    Item {
        id: selfHostCheckoutDialog
        visible: false
        function openForProduct(productCode, titleText) {
            if (selfHostCheckoutLoader.item && typeof selfHostCheckoutLoader.item.openForProduct === "function") {
                selfHostCheckoutLoader.item.openForProduct(productCode, titleText);
            }
        }
        Loader {
            id: selfHostCheckoutLoader
            active: typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasOfficialAccount
            source: active ? "CheckoutDialog.qml" : ""
        }
        Connections {
            target: selfHostCheckoutLoader.item
            ignoreUnknownSignals: true
            function onLicenseActivated(productCode, activationKey) {
                root.refreshAll();
                if (root.page) {
                    root.page.hostRequested("license.status", {});
                    root.page.hostRequested("account.restore", {});
                    if (typeof root.page.operationCompleted === "function") {
                        root.page.operationCompleted(root.tr("settings.selfhostUnlockedToast", "永久授权已激活，现在可以展开下载私有部署服务端离线包"));
                    }
                }
            }
        }
    }

    // 0. Offline Buyout Edition Banner (only in MIPO HUB Offline build)
    MipoCard {
        visible: root.isOfflineEdition
        Layout.fillWidth: true
        implicitHeight: offlineEdCol.implicitHeight + 36
        ColumnLayout {
            id: offlineEdCol
            anchors.fill: parent
            anchors.margins: 18
            spacing: 10
            RowLayout {
                Layout.fillWidth: true
                spacing: 10
                Icon { name: "shield"; size: 18; color: themeManager.colors.accent }
                Label {
                    text: root.tr("settings.offlineEditionTitle", "MIPO HUB 离线买断版")
                    color: themeManager.colors.text
                    font.pixelSize: 16
                    font.bold: true
                    Layout.fillWidth: true
                }
                MipoBadge { text: root.tr("settings.offlineEditionBadge", "离线买断 · 本地 + 自建"); tone: "info"; compact: true }
            }
            Label {
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                color: themeManager.colors.muted
                font.pixelSize: 12
                text: root.tr("settings.offlineEditionDesc", "当前为离线买断版：支持纯本地永久离线使用与自建服务器自由切换，无需后台配置、无 30 天重登限制；不包含应用商店、技能商店、子应用及应用自带技能。")
            }
        }
    }

    // 1. Custom Server Card (unlocked by Perpetual License or admin grant)
    MipoCard {
        visible: root.showCustomServerSection && root.showCustomServerCard
        Layout.fillWidth: true
        implicitHeight: serverCol.implicitHeight + 40

        ColumnLayout {
            id: serverCol
            anchors.fill: parent
            anchors.margins: 20
            spacing: 14

            RowLayout {
                Layout.fillWidth: true
                spacing: 12
                Rectangle {
                    Layout.preferredWidth: 36
                    Layout.preferredHeight: 36
                    radius: 10
                    color: themeManager.colors.accentSurface
                    border.color: themeManager.colors.accentBorder
                    Icon { anchors.centerIn: parent; name: "database"; size: 17; color: themeManager.colors.accent }
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2
                    Label {
                        text: root.tr("settings.customServerTitle", "自建服务器")
                        color: themeManager.colors.text
                        font.pixelSize: 15
                        font.bold: true
                    }
                    Label {
                        text: root.isOfflineEdition
                            ? root.tr("settings.offlineCustomServerDesc", "关闭时纯本地永久离线运行；开启后连接您的自建服务器同步数据（无需后台配置，断网自动回退本地运行）。")
                            : root.tr("settings.customServerDesc", "当前账号已获授权，可按需启用并连接自建服务器。网络异常时自动切换离线运行，恢复后自动同步。")
                        color: themeManager.colors.muted
                        font.pixelSize: 12
                        wrapMode: Text.WordWrap
                        Layout.fillWidth: true
                    }
                }
                MipoBadge {
                    text: root.offlineGraceBadgeText()
                    tone: root.serverCfg().offlineGraceExpired === true ? "danger" : "neutral"
                    compact: true
                }
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 12
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2
                    Label {
                        text: root.tr("settings.enableCustomServer", "启用自建服务器")
                        color: themeManager.colors.text
                        font.pixelSize: 13
                        font.weight: Font.Medium
                    }
                    Label {
                        text: root.isOfflineEdition
                            ? root.tr("settings.offlineEnableCustomServerDesc", "开启后数据同步至下方自建服务器；关闭后切回纯本地离线空间。")
                            : root.tr("settings.enableCustomServerDesc", "开启后数据与同步仅指向下方自建服务器地址；关闭后恢复默认连接。")
                        color: themeManager.colors.muted
                        font.pixelSize: 11
                        wrapMode: Text.WordWrap
                        Layout.fillWidth: true
                    }
                }
                MipoSwitch {
                    checked: root.selectedMode === "custom"
                    enabled: root.isOfflineEdition || root.serverCfg().allowCustomServer === true || root.serverCfg().mode === "custom"
                    onToggled: {
                        if (checked) {
                            root.selectedMode = "custom";
                        } else {
                            var fallbackMode = root.isOfflineEdition ? "local_only" : "official";
                            root.selectedMode = fallbackMode;
                            if (root.serverCfg().mode === "custom") {
                                root.page.hostRequested("server.config.set", {
                                    mode: fallbackMode,
                                    customServer: root.customUrlDraft.trim()
                                });
                            }
                        }
                    }
                }
            }

            // Custom server URL input & test
            ColumnLayout {
                visible: root.selectedMode === "custom"
                Layout.fillWidth: true
                spacing: 8

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8
                    MipoTextField {
                        Layout.fillWidth: true
                        placeholderText: root.tr("settings.customServerPlaceholder", "输入自建服务器地址（HTTPS 或局域网 HTTP，如 http://127.0.0.1:8787）")
                        text: root.customUrlDraft
                        onTextChanged: root.customUrlDraft = text
                    }
                    MipoButton {
                        text: root.tr("settings.testConnection", "测试连接")
                        enabled: root.customUrlDraft.trim().length > 0
                        onClicked: root.page.hostRequested("server.config.test", { url: root.customUrlDraft.trim() })
                    }
                }

                Label {
                    visible: root.serverTestRes() !== null
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    font.pixelSize: 12
                    color: (root.serverTestRes() && (root.serverTestRes().ok === true || root.serverTestRes().reachable === true))
                        ? themeManager.colors.success
                        : themeManager.colors.danger
                    text: (root.serverTestRes() && (root.serverTestRes().ok === true || root.serverTestRes().reachable === true))
                        ? (root.tr("settings.testOk", "连接正常，延迟 ") + Number(root.serverTestRes().latencyMs || 0) + " ms")
                        : (root.tr("settings.testFail", "连接失败：") + String((root.serverTestRes() && root.serverTestRes().error) || ""))
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 10
                    Label {
                        Layout.fillWidth: true
                        wrapMode: Text.WordWrap
                        font.pixelSize: 11
                        color: themeManager.colors.muted
                        text: root.tr("settings.serverSwitchIsolationNote", "切换自建服务器时自动隔离本地加密库与待同步队列，绝不默认上传、迁移或覆盖已有数据。")
                    }
                    MipoButton {
                        variant: "primary"
                        enabled: root.customUrlDraft.trim().length > 0
                        text: root.tr("settings.saveCustomServer", "保存并应用")
                        onClicked: root.page.hostRequested("server.config.set", {
                            mode: "custom",
                            customServer: root.customUrlDraft.trim()
                        })
                    }
                }
            }

            // Entitlements summary strip (markets & major-version update rule)
            Flow {
                visible: !root.isOfflineEdition
                Layout.fillWidth: true
                spacing: 8

                MipoBadge {
                    text: (root.serverCfg().allowAppMarket === true)
                        ? root.tr("settings.appMarketEnabled", "应用市场：已解锁")
                        : root.tr("settings.appMarketAddonNeeded", "应用市场：激活授权后解锁")
                    tone: root.serverCfg().allowAppMarket === true ? "success" : "warning"
                    compact: true
                }
                MipoBadge {
                    text: root.tr("settings.skillMarketFree", "技能市场：永久免费")
                    tone: "success"
                    compact: true
                }
                MipoBadge {
                    text: (root.serverCfg().allowMajorUpgrade === true)
                        ? root.tr("settings.majorUpgradeAllowed", "大版本更新：允许")
                        : (root.serverCfg().entitledMajorVersion
                            ? (root.tr("settings.majorUpgradeCapped", "更新范围：仅限 v") + root.serverCfg().entitledMajorVersion + ".x")
                            : (root.serverCfg().mode === "custom"
                                ? root.tr("settings.majorUpgradeMinorOnly", "更新范围：仅限同大版本小更新")
                                : root.tr("settings.majorUpgradeAuto", "更新范围：自动更新")))
                    tone: root.serverCfg().allowMajorUpgrade === true ? "success" : "neutral"
                    compact: true
                }
            }
        }
    }

    // 1.5 Paid-Gated Zero-Source Private Deployment Server Offline Package Card (OSS/offline edition only)
    MipoCard {
        visible: root.selfHostDeploymentEnabled && root.showCustomServerSection
        Layout.fillWidth: true
        implicitHeight: selfHostPkgCol.implicitHeight + 40
        accentBordered: root.selfHostPackageUnlocked && root.selfHostPackageExpanded

        ColumnLayout {
            id: selfHostPkgCol
            anchors.fill: parent
            anchors.margins: 20
            spacing: 12

            RowLayout {
                Layout.fillWidth: true
                spacing: 12

                Rectangle {
                    Layout.preferredWidth: 36
                    Layout.preferredHeight: 36
                    radius: 10
                    color: root.selfHostPackageUnlocked ? themeManager.colors.successSurface : themeManager.colors.surfaceRaised
                    border.color: root.selfHostPackageUnlocked ? themeManager.colors.successBorder : themeManager.colors.border
                    Icon {
                        anchors.centerIn: parent
                        name: root.selfHostPackageUnlocked ? "download" : "lock"
                        size: 17
                        color: root.selfHostPackageUnlocked ? themeManager.colors.success : themeManager.colors.muted
                    }
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2
                    RowLayout {
                        spacing: 8
                        Label {
                            text: root.tr("settings.selfhostPackageTitle", "私有部署服务端离线包")
                            color: themeManager.colors.text
                            font.pixelSize: 15
                            font.bold: true
                        }
                        MipoBadge {
                            text: root.selfHostPackageUnlocked
                                ? root.tr("settings.selfhostUnlockedBadge", "已解锁 · 无源码单包")
                                : root.tr("settings.selfhostLockedBadge", "支付后解锁展开")
                            tone: root.selfHostPackageUnlocked ? "success" : "warning"
                            compact: true
                        }
                    }
                    Label {
                        text: root.selfHostPackageUnlocked
                            ? root.tr("settings.selfhostUnlockedDesc", "提供无源码单包（Docker 离线包 + 原生二进制绿色包），点击展开前往官网下载全平台安装包并查看完整部署与操作指南。")
                            : root.tr("settings.selfhostLockedDesc", "私有部署服务端离线包仅向已完成单机永久买断授权支付与激活的用户开放展开与下载。")
                        color: themeManager.colors.muted
                        font.pixelSize: 12
                        wrapMode: Text.WordWrap
                        Layout.fillWidth: true
                    }
                }

                MipoButton {
                    objectName: "selfHostPackageActionButton"
                    variant: root.selfHostPackageUnlocked ? (root.selfHostPackageExpanded ? "" : "primary") : "primary"
                    implicitHeight: 32
                    text: root.selfHostPackageUnlocked
                        ? (root.selfHostPackageExpanded
                            ? root.tr("settings.selfhostCollapse", "收起离线包")
                            : root.tr("settings.selfhostExpand", "展开离线包"))
                        : root.tr("settings.selfhostBuyToUnlock", "支付解锁")
                    onClicked: {
                        if (root.selfHostPackageUnlocked) {
                            root.selfHostPackageExpanded = !root.selfHostPackageExpanded;
                        } else {
                            selfHostCheckoutDialog.openForProduct("mipo.pro.perpetual", qsTr("MIPO 全能单机永久买断授权"));
                        }
                    }
                }
            }

            // Expanded panel: STRICTLY rendered only when paid / entitled!
            Rectangle {
                visible: root.selfHostPackageUnlocked && root.selfHostPackageExpanded
                Layout.fillWidth: true
                implicitHeight: selfHostExpandedCol.implicitHeight + 24
                radius: 10
                color: themeManager.colors.surfaceRaised
                border.color: themeManager.colors.border

                ColumnLayout {
                    id: selfHostExpandedCol
                    anchors.fill: parent
                    anchors.margins: 12
                    spacing: 10

                    Label {
                        Layout.fillWidth: true
                        wrapMode: Text.WordWrap
                        font.pixelSize: 12
                        color: themeManager.colors.text
                        text: root.tr("settings.selfhostPkgFeatures", "• 零源码单包交付：不含任何源代码，内置 SQLite WAL，无需额外安装 MySQL / Redis，且已移除带宽限速。\n• 两种形态任选：Docker 离线单包（Linux x86_64 / ARM64，纯内网离线可用）与原生单二进制绿色包（Linux x86_64 / ARM64、macOS Apple Silicon、Windows x64，无需 Docker）。\n• 点击下方按钮将携带安全下载凭证跳转至官方私有部署中心，直接展开全平台下载并查看详细部署与操作步骤。")
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 10

                        MipoButton {
                            objectName: "openSelfHostWebsiteButton"
                            variant: "primary"
                            iconName: "globe"
                            enabled: !root.selfHostUrlPending
                            text: root.selfHostUrlPending
                                ? root.tr("settings.selfhostOpening", "正在生成安全跳转链接…")
                                : root.tr("settings.selfhostOpenWebsite", "前往官网下载离线包 & 查看部署指南")
                            onClicked: {
                                root.selfHostUrlPending = true;
                                selfHostUrlGuardTimer.restart();
                                root.page.hostRequested("server.selfhost.download_url", {});
                            }
                        }

                        Label {
                            Layout.fillWidth: true
                            wrapMode: Text.WordWrap
                            font.pixelSize: 11
                            color: themeManager.colors.muted
                            text: root.tr("settings.selfhostUrlNote", "跳转链接包含 2 小时有效的签名下载凭证，无需重复登录即可直接在官网下载全平台离线包。")
                        }
                    }
                }
            }
        }
    }

    // 2. Local Unlock Password & Safe Account Actions
    MipoCard {
        visible: root.showLocalAuthSection && root.page.signedIn
        Layout.fillWidth: true
        implicitHeight: localAuthCol.implicitHeight + 40

        ColumnLayout {
            id: localAuthCol
            anchors.fill: parent
            anchors.margins: 20
            spacing: 12

            RowLayout {
                Layout.fillWidth: true
                spacing: 10
                Rectangle {
                    Layout.preferredWidth: 36
                    Layout.preferredHeight: 36
                    radius: 10
                    color: themeManager.colors.accentSurface
                    border.color: themeManager.colors.accentBorder
                    Icon { anchors.centerIn: parent; name: "shield"; size: 17; color: themeManager.colors.accent }
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2
                    Label {
                        text: root.tr("settings.localAuthTitle", "解锁密码与账号安全")
                        color: themeManager.colors.text
                        font.pixelSize: 15
                        font.bold: true
                    }
                    Label {
                        text: root.tr("settings.localAuthDesc", "为本机数据设置独立解锁密码，离开电脑时可一键锁住数据。")
                        color: themeManager.colors.muted
                        font.pixelSize: 12
                        wrapMode: Text.WordWrap
                        Layout.fillWidth: true
                    }
                }
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                MipoTextField {
                    Layout.fillWidth: true
                    echoMode: TextInput.Password
                    placeholderText: root.tr("settings.localPasscodePlaceholder", "设置本机解锁密码（至少 6 位）")
                    text: root.passcodeDraft
                    onTextChanged: root.passcodeDraft = text
                }
                MipoButton {
                    text: root.tr("settings.saveLocalPasscode", "保存密码")
                    enabled: root.passcodeDraft.length >= 6
                    onClicked: {
                        root.page.hostRequested("local_auth.set_passcode", { passcode: root.passcodeDraft });
                        root.passcodeDraft = "";
                    }
                }
            }

            Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

            Label {
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                font.pixelSize: 11
                color: themeManager.colors.muted
                text: root.tr("settings.localActionsSummary", "• 退出云端账号：仅停止云同步，本机记录全部保留\n• 锁定本地数据：暂时锁住本机记忆，需输入密码才能查看\n• 清空本机数据：永久删除当前电脑上的数据（不影响云端）")
            }

            Flow {
                Layout.fillWidth: true
                spacing: 8

                MipoButton {
                    visible: !root.isOfflineEdition
                    text: root.tr("settings.signOutOnlineOnly", "退出云端账号（保留本地）")
                    onClicked: root.page.hostRequested("account.sign_out_online", {})
                }
                MipoButton {
                    text: root.tr("settings.lockLocalWorkspace", "锁定本地数据")
                    onClicked: root.page.hostRequested("workspace.lock_local", {})
                }
                MipoButton {
                    variant: "danger"
                    text: root.deleteConfirmExpanded
                        ? root.tr("settings.cancelDeleteLocal", "取消")
                        : root.tr("settings.deleteLocalData", "清空本机数据")
                    onClicked: {
                        root.deleteConfirmExpanded = !root.deleteConfirmExpanded;
                        root.deleteSecretDraft = "";
                    }
                }
            }

            Rectangle {
                visible: root.deleteConfirmExpanded
                Layout.fillWidth: true
                implicitHeight: delCol.implicitHeight + 20
                radius: 10
                color: themeManager.colors.dangerSurface
                border.color: themeManager.colors.dangerBorder

                ColumnLayout {
                    id: delCol
                    anchors.fill: parent
                    anchors.margins: 10
                    spacing: 8
                    Label {
                        Layout.fillWidth: true
                        wrapMode: Text.WordWrap
                        font.pixelSize: 12
                        color: themeManager.colors.dangerText
                        text: root.tr("settings.deleteLocalWarn", "此操作将永久删除当前电脑上保存的本地记录（不会删除云端或其他电脑的数据）。请输入密码确认：")
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        MipoTextField {
                            Layout.fillWidth: true
                            echoMode: TextInput.Password
                            placeholderText: root.tr("settings.deleteLocalSecretPlaceholder", "输入账号密码或本机解锁密码")
                            text: root.deleteSecretDraft
                            onTextChanged: root.deleteSecretDraft = text
                        }
                        MipoButton {
                            variant: "danger"
                            text: root.tr("settings.confirmDeleteLocal", "确认清空")
                            onClicked: {
                                root.page.hostRequested("account.delete_local_data", {
                                    confirm: true,
                                    password: root.deleteSecretDraft
                                });
                                root.deleteConfirmExpanded = false;
                                root.deleteSecretDraft = "";
                            }
                        }
                    }
                }
            }
        }
    }
}
