import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Dialogs 6.8
import QtQuick.Layouts 6.8

ColumnLayout {
    id: root
    required property var page

    spacing: 16

    property string licenseKeyDraft: ""
    property string confirmDeactivateId: ""
    property string localStatusMessage: ""

    function tr(key, fallback) {
        return root.page ? root.page.tr(key, fallback) : fallback;
    }
    function licStatus() {
        return (page && page.hostResults && page.hostResults["license.status"]) || ({});
    }
    function intelCaps() {
        return (page && page.hostResults && page.hostResults["memory.intel.capabilities"]) || ({});
    }
    function trialDaysRemaining() {
        var st = licStatus();
        if (st.trialDaysRemaining !== undefined) return Math.max(0, Number(st.trialDaysRemaining || 0));
        if (st.trial && st.trial.trialDaysRemaining !== undefined) return Math.max(0, Number(st.trial.trialDaysRemaining || 0));
        return 90;
    }
    function trialStateValue() {
        var st = licStatus();
        if (st.trialState) return String(st.trialState);
        if (st.trial && st.trial.state) return String(st.trial.state);
        return root.isProActive() ? "licensed" : "active";
    }
    function isTrialExpired() {
        var gateOn = (typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasTrialGate !== false);
        if (!gateOn || root.isProActive()) return false;
        return licStatus().trialExpired === true || trialStateValue() === "expired";
    }
    function trialBadgeText() {
        if (root.isProActive()) return qsTr("商业授权已激活");
        var gateOn = (typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasTrialGate !== false);
        if (!gateOn) return qsTr("开源核心 · 永久免费");
        if (root.isTrialExpired()) return qsTr("免费体验已到期");
        return qsTr("3 个月体验期 · 剩余 ") + root.trialDaysRemaining() + qsTr(" 天");
    }
    function trialBadgeTone() {
        if (root.isProActive()) return "success";
        var gateOn = (typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasTrialGate !== false);
        if (!gateOn) return "info";
        if (root.isTrialExpired()) return "danger";
        if (trialStateValue() === "expiring_soon" || root.trialDaysRemaining() <= 15) return "warning";
        return "accent";
    }
    function verificationModeValue() {
        var st = licStatus();
        if (st.verificationMode) return String(st.verificationMode);
        if (root.isProActive()) return "offline_ed25519";
        return "free_core";
    }
    function verificationModeLabel() {
        var m = verificationModeValue();
        if (m === "online_attested") return qsTr("在线签发 / 服务器校验");
        if (m === "offline_ed25519") return qsTr("离线安全校验");
        return qsTr("本地核心免费使用");
    }
    function offlineLimitationsText() {
        var st = licStatus();
        if (st.offlineLimitations && String(st.offlineLimitations).length > 0) {
            return String(st.offlineLimitations);
        }
        return qsTr("离线授权码可在断网环境下直接本地验证；如需多设备云同步与远程协同，联网后自动生效。");
    }
    function grantCatalog() {
        var cat = page && page.hostResults && page.hostResults["billing.catalog"];
        return (cat && typeof cat === "object") ? cat : ({});
    }
    function licenseGrantCfg() {
        var g = grantCatalog().licenseGrantConfig;
        return (g && typeof g === "object") ? g : ({});
    }
    function sponsorChannelsList() {
        var list = licenseGrantCfg().sponsorChannels;
        if (!list || typeof list.length !== "number") return [];
        var out = [];
        for (var i = 0; i < list.length; i++) {
            if (list[i] && list[i].enabled !== false) out.push(list[i]);
        }
        return out;
    }
    function contributionRulesList() {
        var list = licenseGrantCfg().contributionRules;
        if (!list || typeof list.length !== "number") return [];
        var out = [];
        for (var i = 0; i < list.length; i++) {
            if (list[i] && list[i].enabled !== false) out.push(list[i]);
        }
        return out;
    }
    function contactChannelsList() {
        var list = licenseGrantCfg().contactChannels;
        if (!list || typeof list.length !== "number") return [];
        var out = [];
        for (var i = 0; i < list.length; i++) {
            if (list[i]) out.push(list[i]);
        }
        return out;
    }
    function formatRequestTemplate() {
        var tpl = licStatus().requestTemplate;
        if (tpl && typeof tpl === "object") {
            return JSON.stringify(tpl, null, 2);
        }
        var resTpl = page && page.hostResults && page.hostResults["license.request_template"];
        if (resTpl && typeof resTpl === "object") {
            return JSON.stringify(resTpl, null, 2);
        }
        return JSON.stringify({
            deviceId: effectiveDeviceId(),
            requestType: "sponsor | pr | article | video | manual",
            referenceUrl: "",
            productCode: "mipo.pro.perpetual",
            appVersion: "4.4.2"
        }, null, 2);
    }
    function serverCfg() {
        return (page && page.hostResults && page.hostResults["server.config.get"]) || ({});
    }
    function activatedKeysList() {
        var list = licStatus().activatedKeys;
        if (!list || typeof list.length !== "number") return [];
        var out = [];
        for (var i = 0; i < list.length; i++) out.push(list[i]);
        return out;
    }
    function unlockedSubAppsList() {
        var list = licStatus().unlockedSubApps;
        if (!list || typeof list.length !== "number") return [];
        var out = [];
        for (var i = 0; i < list.length; i++) out.push(String(list[i]));
        return out;
    }
    function productDisplayLabel(productCode) {
        var pc = String(productCode || "");
        if (pc === "mipo.pro.perpetual") return qsTr("全能单机永久买断授权");
        if (pc.indexOf("mipo.subapp.") === 0) return qsTr("子应用专属授权 · ") + pc.substring("mipo.subapp.".length);
        return pc.length > 0 ? pc : qsTr("永久签名授权");
    }
    function effectiveDeviceId() {
        return String(licStatus().deviceId || (page && page.deviceId) || "");
    }
    function isAppMarketUnlocked() {
        return Boolean(
            licStatus().proLicensed === true
            || licStatus().appMarketLicensed === true
            || (page && (page.proLicensed || page.superAdmin))
        );
    }
    function isCustomServerUnlocked() {
        return Boolean(
            licStatus().proLicensed === true
            || licStatus().customServerLicensed === true
            || serverCfg().allowCustomServer === true
            || (page && (page.allowCustomServer || page.proLicensed || page.superAdmin))
        );
    }
    function isProActive() {
        return isAppMarketUnlocked() || isCustomServerUnlocked();
    }
    function hasAnyActivatedLicense() {
        return isProActive() || activatedKeysList().length > 0 || unlockedSubAppsList().length > 0;
    }
    function keyPreviewText() {
        return String(licStatus().keyPreview || "");
    }
    function boundCount() {
        var list = licStatus().boundDeviceIds;
        if (list && typeof list.length === "number") return list.length;
        return isProActive() ? 1 : 0;
    }
    function maxDevicesCount() {
        return Math.max(1, Number(licStatus().maxDevices || 1));
    }
    function refreshLicense() {
        if (!page) return;
        page.hostRequested("license.status", {});
        page.hostRequested("license.request_template", {});
        page.hostRequested("server.config.get", {});
        page.hostRequested("memory.intel.capabilities", {});
        if (typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasOfficialAccount) {
            page.hostRequested("billing.catalog", {});
        }
    }
    function isOnlinePurchaseAvailable() {
        return false;
    }
    function copyTextToClipboard(text, feedback) {
        if (!text) return;
        clipHelper.text = String(text);
        clipHelper.selectAll();
        clipHelper.copy();
        clipHelper.text = "";
        if (feedback && page && typeof page.operationCompleted === "function") {
            page.operationCompleted(feedback);
        }
    }

    TextEdit {
        id: clipHelper
        visible: false
    }

    Item {
        id: proCheckoutDialog
        visible: false
        property bool openedOnce: false
        property string pendingProductCode: ""
        property string pendingTitleText: ""
        function openForProduct(productCode, titleText) {
            pendingProductCode = String(productCode || "");
            pendingTitleText = String(titleText || "");
            openedOnce = true;
            if (proCheckoutLoader.item && typeof proCheckoutLoader.item.openForProduct === "function") {
                proCheckoutLoader.item.openForProduct(pendingProductCode, pendingTitleText);
            }
        }
        Loader {
            id: proCheckoutLoader
            active: proCheckoutDialog.openedOnce && (typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasOfficialAccount)
            source: active ? "CheckoutDialog.qml" : ""
            onLoaded: {
                if (item && proCheckoutDialog.pendingProductCode.length > 0 && typeof item.openForProduct === "function") {
                    item.openForProduct(proCheckoutDialog.pendingProductCode, proCheckoutDialog.pendingTitleText);
                }
            }
        }
        Connections {
            target: proCheckoutLoader.item
            ignoreUnknownSignals: true
            function onLicenseActivated(productCode, activationKey) {
                root.refreshLicense();
                if (root.page) {
                    root.page.hostRequested("account.restore", {});
                    if (typeof root.page.operationCompleted === "function") {
                        root.page.operationCompleted(qsTr("永久授权已激活并生效"));
                    }
                }
            }
            function onManualKeyRequested() {
                keyField.forceActiveFocus();
            }
        }
    }

    FileDialog {
        id: offlineLicensePicker
        title: qsTr("导入离线授权证书 (.mipolic / .json)")
        nameFilters: [qsTr("MIPO 授权证书 (*.mipolic *.json)"), qsTr("所有文件 (*)")]
        onAccepted: {
            var res = appRegistry.readTextFile(selectedFile.toString());
            if (!res || res.ok !== true || !res.content) {
                root.localStatusMessage = (res && res.message) ? String(res.message) : qsTr("无法读取所选授权证书文件");
                return;
            }
            root.localStatusMessage = "";
            root.page.hostRequested("license.import", { licenseJson: String(res.content) });
        }
    }

    Component.onCompleted: refreshLicense()
    onVisibleChanged: {
        if (visible) {
            confirmDeactivateId = "";
            refreshLicense();
        }
    }

    // 1. Perpetual Single-Device Authorization Card (zero login required)
    MipoCard {
        Layout.fillWidth: true
        implicitHeight: licCol.implicitHeight + 40
        elevated: root.isProActive()
        accentBordered: root.isProActive()

        ColumnLayout {
            id: licCol
            anchors.fill: parent
            anchors.margins: 20
            spacing: 14

            RowLayout {
                Layout.fillWidth: true
                spacing: 12
                Rectangle {
                    Layout.preferredWidth: 38
                    Layout.preferredHeight: 38
                    radius: 10
                    color: root.isProActive() ? themeManager.colors.successSurface : themeManager.colors.accentSurface
                    border.color: root.isProActive() ? themeManager.colors.successBorder : themeManager.colors.accentBorder
                    Icon {
                        anchors.centerIn: parent
                        name: "shield"
                        size: 18
                        color: root.isProActive() ? themeManager.colors.success : themeManager.colors.accent
                    }
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2
                    RowLayout {
                        spacing: 8
                        Label {
                            text: qsTr("授权与权益")
                            color: themeManager.colors.text
                            font.pixelSize: 16
                            font.bold: true
                        }
                        MipoBadge {
                            text: root.trialBadgeText()
                            tone: root.trialBadgeTone()
                            dot: true
                            compact: true
                        }
                        MipoBadge {
                            text: root.verificationModeLabel()
                            tone: root.verificationModeValue() === "online_attested" ? "info" : "neutral"
                            compact: true
                        }
                        MipoBadge {
                            visible: root.isProActive()
                            text: qsTr("单机绑定 ") + root.boundCount() + " / " + root.maxDevicesCount()
                            tone: "info"
                            compact: true
                        }
                    }
                    Label {
                        text: (typeof mipoCapabilities !== "undefined" && mipoCapabilities && mipoCapabilities.hasSelfHostDeployment === true)
                            ? qsTr("本地记忆、AI 接入与开源核心均可离线免费使用；支持本机离线与自建服务器部署。")
                            : qsTr("官方版提供 3 个月（90 天）完整免费体验；激活统一授权后永久畅享全部官方子应用、插件中心、自动化审批与云同步。")
                        color: themeManager.colors.muted
                        font.pixelSize: 12
                        wrapMode: Text.WordWrap
                        Layout.fillWidth: true
                    }
                }
                MipoButton {
                    objectName: "buyPerpetualLicenseButton"
                    variant: root.isProActive() ? "" : "primary"
                    implicitHeight: 34
                    iconName: "bolt"
                    text: (typeof mipoCapabilities !== "undefined" && mipoCapabilities && !mipoCapabilities.hasOfficialAccount)
                        ? qsTr("导入离线授权")
                        : qsTr("赞助 / 贡献申请授权")
                    onClicked: {
                        if (typeof mipoCapabilities !== "undefined" && mipoCapabilities && !mipoCapabilities.hasOfficialAccount) {
                            keyField.forceActiveFocus();
                        } else {
                            proCheckoutDialog.openForProduct("mipo.pro.perpetual", qsTr("赞助 / 贡献申请商业授权"));
                        }
                    }
                }
            }

            // Unlocked Capabilities Grid
            GridLayout {
                Layout.fillWidth: true
                columns: root.width >= 640 ? 3 : 1
                columnSpacing: 10
                rowSpacing: 10

                Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: cap1Col.implicitHeight + 18
                    radius: 10
                    color: themeManager.colors.successSurface
                    border.color: themeManager.colors.successBorder
                    ColumnLayout {
                        id: cap1Col
                        anchors.fill: parent
                        anchors.margins: 9
                        spacing: 4
                        RowLayout {
                            spacing: 6
                            Icon { name: "database"; size: 14; color: themeManager.colors.success }
                            Label { text: qsTr("本地核心能力 & 插件运行时"); color: themeManager.colors.text; font.pixelSize: 12; font.bold: true; Layout.fillWidth: true; elide: Text.ElideRight }
                        }
                        Label {
                            text: qsTr("永久免费开放 · 记忆 / 星云 / MCP / 分支雷达 / .mipoapp 无数量或时间限制")
                            color: themeManager.colors.success
                            font.pixelSize: 11
                            wrapMode: Text.WordWrap
                            Layout.fillWidth: true
                        }
                    }
                }

                Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: cap2Col.implicitHeight + 18
                    radius: 10
                    color: root.isAppMarketUnlocked() ? themeManager.colors.successSurface : themeManager.colors.surfaceRaised
                    border.color: root.isAppMarketUnlocked() ? themeManager.colors.successBorder : themeManager.colors.border
                    ColumnLayout {
                        id: cap2Col
                        anchors.fill: parent
                        anchors.margins: 9
                        spacing: 4
                        RowLayout {
                            spacing: 6
                            Icon { name: "layers"; size: 14; color: root.isAppMarketUnlocked() ? themeManager.colors.success : themeManager.colors.muted }
                            Label { text: qsTr("官方应用商店与官方子应用"); color: themeManager.colors.text; font.pixelSize: 12; font.bold: true; Layout.fillWidth: true; elide: Text.ElideRight }
                        }
                        Label {
                            text: root.isAppMarketUnlocked() ? qsTr("已授权 · 已开通全套官方云端服务与分发权益") : qsTr("全部 17 款官方子应用免费安装使用 · 统一通行证解锁云端协同")
                            color: root.isAppMarketUnlocked() ? themeManager.colors.success : themeManager.colors.muted
                            font.pixelSize: 11
                            wrapMode: Text.WordWrap
                            Layout.fillWidth: true
                        }
                    }
                }

                Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: cap3Col.implicitHeight + 18
                    radius: 10
                    color: root.isCustomServerUnlocked() ? themeManager.colors.successSurface : themeManager.colors.surfaceRaised
                    border.color: root.isCustomServerUnlocked() ? themeManager.colors.successBorder : themeManager.colors.border
                    ColumnLayout {
                        id: cap3Col
                        anchors.fill: parent
                        anchors.margins: 9
                        spacing: 4
                        RowLayout {
                            spacing: 6
                            Icon { name: "globe"; size: 14; color: root.isCustomServerUnlocked() ? themeManager.colors.success : themeManager.colors.muted }
                            Label {
                                text: (typeof mipoCapabilities !== "undefined" && mipoCapabilities && mipoCapabilities.hasSelfHostDeployment === true)
                                    ? qsTr("离线与自建服务器部署")
                                    : qsTr("多设备云同步与扩展商业授权")
                                color: themeManager.colors.text; font.pixelSize: 12; font.bold: true; Layout.fillWidth: true; elide: Text.ElideRight
                            }
                        }
                        Label {
                            text: root.isCustomServerUnlocked() ? qsTr("已授权 · 统一商业授权已解锁官方云同步与扩展权益") : qsTr("单一统一永久授权（赞助或社区贡献获取，无子应用单独收费）")
                            color: root.isCustomServerUnlocked() ? themeManager.colors.success : themeManager.colors.muted
                            font.pixelSize: 11
                            wrapMode: Text.WordWrap
                            Layout.fillWidth: true
                        }
                    }
                }
            }

            Rectangle {
                Layout.fillWidth: true
                implicitHeight: honestCol.implicitHeight + 16
                radius: 8
                color: themeManager.colors.surfaceRaised
                border.color: themeManager.colors.borderSubtle
                ColumnLayout {
                    id: honestCol
                    anchors.fill: parent
                    anchors.margins: 8
                    spacing: 4
                    Label {
                        text: root.offlineLimitationsText()
                        color: themeManager.colors.muted
                        font.pixelSize: 11
                        wrapMode: Text.WordWrap
                        Layout.fillWidth: true
                    }
                }
            }

            Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: themeManager.colors.borderSubtle }

            // Device Fingerprint Strip
            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                Label {
                    text: qsTr("当前设备 ID：")
                    color: themeManager.colors.muted
                    font.pixelSize: 12
                }
                Label {
                    text: root.effectiveDeviceId().length > 0 ? root.effectiveDeviceId() : qsTr("正在生成本机设备标识…")
                    color: themeManager.colors.text
                    font.pixelSize: 12
                    font.family: "monospace"
                    elide: Text.ElideMiddle
                    Layout.fillWidth: true
                }
                MipoButton {
                    implicitHeight: 28
                    enabled: root.effectiveDeviceId().length > 0
                    text: qsTr("复制设备 ID")
                    onClicked: root.copyTextToClipboard(root.effectiveDeviceId(), qsTr("已复制当前设备 ID"))
                }
                MipoButton {
                    objectName: "copyLicenseRequestTemplateButton"
                    implicitHeight: 28
                    enabled: root.effectiveDeviceId().length > 0
                    text: qsTr("复制授权申请模板")
                    onClicked: {
                        root.page.hostRequested("license.request_template", {});
                        root.copyTextToClipboard(root.formatRequestTemplate(), qsTr("已复制授权申请信息模板"));
                    }
                }
            }

            // Configurable Grant Channels (Official Full Build with catalog loaded)
            Rectangle {
                visible: root.sponsorChannelsList().length > 0 || root.contributionRulesList().length > 0 || root.contactChannelsList().length > 0
                Layout.fillWidth: true
                implicitHeight: grantInfoCol.implicitHeight + 18
                radius: 10
                color: themeManager.colors.surfaceRaised
                border.color: themeManager.colors.borderSubtle
                ColumnLayout {
                    id: grantInfoCol
                    anchors.fill: parent
                    anchors.margins: 10
                    spacing: 8

                    Label {
                        text: qsTr("MIPO 商业授权与社区贡献通道")
                        color: themeManager.colors.text
                        font.pixelSize: 13
                        font.weight: Font.DemiBold
                    }

                    Label {
                        visible: String(root.licenseGrantCfg().applicationNote || "").length > 0
                        text: String(root.licenseGrantCfg().applicationNote || "")
                        color: themeManager.colors.muted
                        font.pixelSize: 11
                        wrapMode: Text.WordWrap
                        Layout.fillWidth: true
                    }

                    Repeater {
                        model: root.sponsorChannelsList()
                        delegate: RowLayout {
                            required property var modelData
                            Layout.fillWidth: true
                            spacing: 8
                            MipoBadge { text: String(modelData.region || "GLOBAL").toUpperCase(); tone: "info"; compact: true }
                            Label {
                                text: String(modelData.label || "") + (modelData.description ? (" · " + String(modelData.description)) : "")
                                color: themeManager.colors.text
                                font.pixelSize: 11
                                wrapMode: Text.WordWrap
                                Layout.fillWidth: true
                            }
                            Label {
                                visible: String(modelData.url || modelData.handle || "").length > 0
                                text: String(modelData.url || modelData.handle || "")
                                color: themeManager.colors.accent
                                font.pixelSize: 11
                                font.family: "monospace"
                            }
                        }
                    }

                    Repeater {
                        model: root.contributionRulesList()
                        delegate: RowLayout {
                            required property var modelData
                            Layout.fillWidth: true
                            spacing: 8
                            MipoBadge { text: String(modelData.kind || "pr").toUpperCase(); tone: "success"; compact: true }
                            Label {
                                text: String(modelData.title || "") + (modelData.description ? (" — " + String(modelData.description)) : "")
                                color: themeManager.colors.text
                                font.pixelSize: 11
                                wrapMode: Text.WordWrap
                                Layout.fillWidth: true
                            }
                        }
                    }
                }
            }

            // Active Keys Summary & Per-Key Self-Service Transfer (supports main buyout + individual sub-app keys)
            Rectangle {
                visible: root.hasAnyActivatedLicense()
                Layout.fillWidth: true
                implicitHeight: activeKeyCol.implicitHeight + 20
                radius: 10
                color: themeManager.colors.surfaceRaised
                border.color: themeManager.colors.border

                ColumnLayout {
                    id: activeKeyCol
                    anchors.fill: parent
                    anchors.margins: 10
                    spacing: 8

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2
                            Label {
                                text: root.activatedKeysList().length > 0
                                    ? (qsTr("本机已激活 ") + root.activatedKeysList().length + qsTr(" 个授权码"))
                                    : (root.page && root.page.superAdmin
                                        ? qsTr("当前通过超级管理员权限已解锁全部能力")
                                        : qsTr("当前已通过签名授权证书解锁永久权限"))
                                color: themeManager.colors.text
                                font.pixelSize: 13
                                font.weight: Font.DemiBold
                            }
                            Label {
                                text: String(root.licStatus().offlineRevocationNote || qsTr("永久买断与单子应用授权激活后均支持离线验证，无需保持登录；如需换机可随时逐条自助释放本机绑定。"))
                                color: themeManager.colors.muted
                                font.pixelSize: 11
                                wrapMode: Text.WordWrap
                                Layout.fillWidth: true
                            }
                        }
                        MipoButton {
                            visible: root.licStatus().canSelfDeactivate === true
                            implicitHeight: 30
                            iconName: "sync"
                            text: qsTr("刷新状态")
                            onClicked: root.page.hostRequested("license.refresh", {})
                        }
                    }

                    Repeater {
                        model: root.activatedKeysList()
                        delegate: Rectangle {
                            id: actKeyRow
                            required property var modelData
                            readonly property string kId: String(actKeyRow.modelData.licenseId || "")
                            readonly property bool confirming: root.confirmDeactivateId === kId
                            Layout.fillWidth: true
                            implicitHeight: actKeyInner.implicitHeight + 16
                            radius: 8
                            color: themeManager.colors.surface
                            border.color: actKeyRow.confirming ? themeManager.colors.dangerBorder : themeManager.colors.borderSubtle

                            ColumnLayout {
                                id: actKeyInner
                                anchors.fill: parent
                                anchors.margins: 8
                                spacing: 6
                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: 8
                                    Label {
                                        text: root.productDisplayLabel(actKeyRow.modelData.productCode)
                                        color: themeManager.colors.text
                                        font.pixelSize: 12
                                        font.bold: true
                                    }
                                    MipoBadge {
                                        text: String(actKeyRow.modelData.keyPreview || "")
                                        tone: "neutral"
                                        compact: true
                                    }
                                    Item { Layout.fillWidth: true }
                                    MipoButton {
                                        implicitHeight: 26
                                        variant: "danger"
                                        text: actKeyRow.confirming ? qsTr("取消释放") : qsTr("释放换机")
                                        onClicked: root.confirmDeactivateId = actKeyRow.confirming ? "" : actKeyRow.kId
                                    }
                                }
                                RowLayout {
                                    visible: actKeyRow.confirming
                                    Layout.fillWidth: true
                                    spacing: 8
                                    Label {
                                        Layout.fillWidth: true
                                        wrapMode: Text.WordWrap
                                        color: themeManager.colors.dangerText
                                        font.pixelSize: 11
                                        text: qsTr("确认释放此授权码在本机的设备名额？释放后可立即在新电脑重新激活，本地加密记忆不会被删除。")
                                    }
                                    MipoButton {
                                        variant: "danger"
                                        implicitHeight: 26
                                        text: qsTr("确认释放")
                                        onClicked: {
                                            var targetId = actKeyRow.kId;
                                            root.confirmDeactivateId = "";
                                            root.page.hostRequested("license.deactivate", { licenseId: targetId });
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // Activation Key Input Row
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 8

                Label {
                    text: root.hasAnyActivatedLicense() ? qsTr("激活新的统一永久买断授权码") : qsTr("输入统一 MIPO 永久授权码（无需登录账号）")
                    color: themeManager.colors.text
                    font.pixelSize: 13
                    font.weight: Font.Medium
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8
                    MipoTextField {
                        id: keyField
                        objectName: "licenseKeyInputField"
                        Layout.fillWidth: true
                        implicitHeight: 38
                        placeholderText: "MIPO-XXXX-XXXX-XXXX-XXXX"
                        text: root.licenseKeyDraft
                        onTextChanged: root.licenseKeyDraft = text
                        onAccepted: {
                            if (root.licenseKeyDraft.trim().length >= 8) {
                                root.page.hostRequested("license.activate", { licenseKey: root.licenseKeyDraft.trim() });
                            }
                        }
                    }
                    MipoButton {
                        objectName: "licenseActivateButton"
                        variant: "primary"
                        implicitHeight: 38
                        iconName: "shield"
                        enabled: root.licenseKeyDraft.trim().length >= 8
                        text: qsTr("激活永久授权")
                        onClicked: {
                            root.localStatusMessage = "";
                            root.page.hostRequested("license.activate", { licenseKey: root.licenseKeyDraft.trim() });
                        }
                    }
                    MipoButton {
                        implicitHeight: 38
                        iconName: "folder"
                        text: qsTr("导入离线证书")
                        onClicked: offlineLicensePicker.open()
                    }
                }

                Label {
                    visible: root.localStatusMessage.length > 0
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    color: themeManager.colors.danger
                    font.pixelSize: 12
                    text: root.localStatusMessage
                }

                Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: intelSummaryCol.implicitHeight + 20
                    radius: 10
                    color: themeManager.colors.surface
                    border.color: themeManager.colors.borderSubtle
                    ColumnLayout {
                        id: intelSummaryCol
                        anchors.fill: parent
                        anchors.margins: 10
                        spacing: 6
                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 8
                            Label {
                                text: qsTr("Memory Intelligence 引擎状态")
                                color: themeManager.colors.text
                                font.pixelSize: 12
                                font.bold: true
                                Layout.fillWidth: true
                            }
                            MipoBadge {
                                text: (root.intelCaps().activeProvider && root.intelCaps().activeProvider.tier === "pro")
                                    ? qsTr("Pro 商业引擎运行中")
                                    : qsTr("Basic 开源引擎")
                                tone: (root.intelCaps().activeProvider && root.intelCaps().activeProvider.tier === "pro") ? "success" : "info"
                                compact: true
                            }
                        }
                        Label {
                            Layout.fillWidth: true
                            wrapMode: Text.WordWrap
                            color: themeManager.colors.muted
                            font.pixelSize: 11
                            text: qsTr("协议版本：") + String((root.intelCaps().activeProvider && root.intelCaps().activeProvider.protocolVersion) || "1.0")
                                + " · " + (root.intelCaps().proEntitled ? qsTr("商业权益已解锁") : qsTr("基础开源授权"))
                                + " · " + (root.intelCaps().proBinaryAvailable ? qsTr("侧边进程已就绪") : qsTr("仅基础内置引擎"))
                                + (root.intelCaps().manifestVerified ? (" · " + qsTr("签名已验证")) : "")
                        }
                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 8
                            Item { Layout.fillWidth: true }
                            MipoButton {
                                implicitHeight: 30
                                text: qsTr("打开记忆智能工作台")
                                onClicked: if (root.page) root.page.routeRequested("memory.review")
                            }
                        }
                    }
                }
            }
        }
    }
}
