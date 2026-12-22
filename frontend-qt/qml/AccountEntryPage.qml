import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Effects
import "LocaleStrings.js" as Strings

Rectangle {
    id: page

    property string mode: (typeof mipoOfflineEdition === "boolean" && mipoOfflineEdition === true) ? "createLocal" : "signIn"
    property string returnSignInMode: "signIn"
    property bool busy: false
    property bool canDismiss: true
    property string errorText: ""
    property string noticeText: ""
    property int resendCooldown: 0
    property var catalog: localeManager.catalog
    property bool deviceReady: false
    property bool isOfflineEdition: typeof mipoOfflineEdition === "boolean" && mipoOfflineEdition === true
    property string serverMode: isOfflineEdition ? "local_only" : "official"
    property string customServerUrl: ""
    property string offlineCustomUrlDraft: ""
    property bool offlineServerPanelOpen: false
    property bool offlineGraceExpired: false
    property int offlineGraceDaysRemaining: 30
    property alias usernameValue: usernameField.text
    property alias passwordValue: passwordField.text
    property alias emailValue: emailField.text
    property alias verificationCodeValue: verificationCodeField.text
    property alias confirmValue: confirmField.text

    signal guestRequested()
    signal backRequested()
    signal clearErrorRequested()
    signal offlineServerModeRequested(string mode, string url)
    signal signInRequested(string email, string password)
    signal createLocalRequested(string displayName, string email, string password)
    signal unlockLocalRequested(string email, string password)
    signal verificationCodeRequested(string email)
    signal registerRequested(string email, string password, string username, string verificationCode)
    signal passwordResetCodeRequested(string email)
    signal passwordResetConfirmRequested(string email, string verificationCode, string password)

    onCustomServerUrlChanged: {
        if (customServerUrl && customServerUrl.length > 0) {
            offlineCustomUrlDraft = customServerUrl;
        }
    }
    onServerModeChanged: {
        if (!isOfflineEdition) return;
        if (serverMode === "custom") {
            if (mode === "createLocal" || mode === "unlockLocal") {
                mode = "signIn";
                clearSecrets();
                clearErrorRequested();
                noticeText = "";
            }
            offlineServerPanelOpen = false;
        } else if (serverMode === "local_only") {
            if (mode === "signIn" || mode === "register" || mode === "forgotPassword") {
                mode = "createLocal";
                clearSecrets();
                clearErrorRequested();
                noticeText = "";
            }
            offlineServerPanelOpen = false;
        }
    }

    function tr(key, fallback) { return Strings.text(page.catalog, key, fallback); }
    function clearSecrets() { passwordValue = ""; verificationCodeValue = ""; confirmValue = ""; }
    function isBindingMode() { return mode === "bindEmail" || mode === "bindRegister"; }
    function chooseGuest() { clearSecrets(); clearErrorRequested(); noticeText = ""; guestRequested(); }
    function submitSignIn() {
        if (busy || (isBindingMode() && !deviceReady) || !signInReady) return;
        signInRequested(emailValue.trim(), passwordValue);
    }
    function submitCreateLocal() {
        if (busy || !localCreateReady) return;
        createLocalRequested(usernameValue.trim(), emailValue.trim(), passwordValue);
    }
    function submitUnlockLocal() {
        if (busy || passwordValue.length === 0) return;
        unlockLocalRequested(emailValue.trim(), passwordValue);
    }
    function submitRegistration() {
        if (busy || !registrationReady) return;
        registerRequested(emailValue.trim(), passwordValue, usernameValue.trim(), verificationCodeValue.trim());
    }
    function submitPasswordReset() {
        if (busy || !resetReady) return;
        passwordResetConfirmRequested(emailValue.trim(), verificationCodeValue.trim(), passwordValue);
    }
    function openForgotPassword() {
        if (busy) return;
        returnSignInMode = (mode === "bindEmail") ? "bindEmail" : "signIn";
        clearSecrets();
        clearErrorRequested();
        noticeText = "";
        resendCooldown = 0;
        mode = "forgotPassword";
    }
    function requestVerificationCode() {
        if (busy || !emailLooksValid || resendCooldown > 0 || (mode !== "register" && mode !== "bindRegister")) return;
        clearErrorRequested();
        noticeText = "";
        resendCooldown = 60;
        verificationCodeRequested(emailValue.trim());
    }
    function requestPasswordResetCode() {
        if (busy || !emailLooksValid || resendCooldown > 0 || mode !== "forgotPassword") return;
        clearErrorRequested();
        noticeText = "";
        resendCooldown = 60;
        passwordResetCodeRequested(emailValue.trim());
    }
    onErrorTextChanged: {
        if (errorText.length > 0 && resendCooldown > 55) resendCooldown = 0;
    }
    Timer {
        id: resendTimer
        interval: 1000
        repeat: true
        running: page.resendCooldown > 0
        onTriggered: page.resendCooldown = Math.max(0, page.resendCooldown - 1)
    }
    function chooseBindingMode(register) {
        if (busy || !isBindingMode()) return;
        mode = register ? "bindRegister" : "bindEmail";
        clearSecrets();
        clearErrorRequested();
        noticeText = "";
    }
    function chooseRegisterMode() {
        if (busy) return;
        mode = isBindingMode() ? "bindRegister" : "register";
        clearSecrets();
        clearErrorRequested();
        noticeText = "";
    }

    readonly property bool emailLooksValid: {
        var value = emailValue.trim();
        var at = value.indexOf("@");
        return at > 0 && value.indexOf(".", at + 2) > at + 1 && value.indexOf(" ") < 0;
    }
    readonly property bool registrationReady: usernameValue.trim().length > 0
        && emailLooksValid
        && verificationCodeValue.trim().length === 6
        && passwordValue.length >= 8
        && confirmValue === passwordValue
    readonly property bool resetReady: emailLooksValid
        && verificationCodeValue.trim().length === 6
        && passwordValue.length >= 8
        && confirmValue === passwordValue
    readonly property bool signInReady: emailLooksValid && passwordValue.length > 0
    readonly property bool localCreateReady: usernameValue.trim().length > 0
        && passwordValue.length >= 6
        && confirmValue === passwordValue

    color: themeManager.colors.canvas
    clip: true

    // Soft Ambient Radial Glows
    Rectangle {
        width: Math.min(parent.width * 0.68, 820)
        height: width
        radius: width / 2
        x: parent.width * 0.46
        y: -height * 0.46
        gradient: Gradient {
            GradientStop { position: 0.0; color: Qt.alpha(themeManager.colors.accent, themeManager.dark ? 0.16 : 0.14) }
            GradientStop { position: 0.65; color: Qt.alpha(themeManager.colors.accent, themeManager.dark ? 0.04 : 0.03) }
            GradientStop { position: 1.0; color: "transparent" }
        }
    }
    Rectangle {
        width: Math.min(parent.width * 0.50, 620)
        height: width
        radius: width / 2
        x: -width * 0.34
        y: parent.height * 0.42
        gradient: Gradient {
            GradientStop { position: 0.0; color: Qt.alpha(themeManager.colors.info, themeManager.dark ? 0.11 : 0.08) }
            GradientStop { position: 1.0; color: "transparent" }
        }
    }

    RowLayout {
        anchors.fill: parent
        anchors.leftMargin: Math.max(36, Math.min(96, parent.width * 0.085))
        anchors.rightMargin: Math.max(36, Math.min(96, parent.width * 0.085))
        anchors.topMargin: 32
        anchors.bottomMargin: 32
        spacing: Math.max(40, Math.min(92, parent.width * 0.08))

        // Hero Left Column
        ColumnLayout {
            Layout.fillWidth: true
            Layout.maximumWidth: 560
            Layout.alignment: Qt.AlignVCenter
            spacing: 20

            RowLayout {
                spacing: 14
                MipoLogoTile { officialLogo: true; size: 56 }
                ColumnLayout {
                    spacing: 2
                    Label { text: "MIPO HUB"; color: themeManager.colors.text; font.pixelSize: 22; font.bold: true }
                    Label { text: page.tr("entry.platform", "自动化与记忆工作空间"); color: themeManager.colors.muted; font.pixelSize: 12 }
                }
            }

            Label {
                Layout.topMargin: 10
                text: page.tr("entry.syncHeadline", "登录邮箱，开启多设备加密云同步")
                color: themeManager.colors.text
                font.pixelSize: Math.min(40, Math.max(28, page.width * 0.028))
                font.bold: true
                lineHeight: 1.18
                wrapMode: Text.WordWrap
                Layout.fillWidth: true
            }

            Label {
                text: page.tr("entry.syncDescription", "邮箱账号仅用于多设备云端同步与远程协作，不登录也可永久免费使用本地加密 AI 记忆与技能市场。")
                color: themeManager.colors.textSecondary
                font.pixelSize: 15
                lineHeight: 1.5
                wrapMode: Text.WordWrap
                Layout.fillWidth: true
            }

            // Feature Highlights
            ColumnLayout {
                Layout.fillWidth: true
                Layout.topMargin: 8
                spacing: 10

                Repeater {
                    model: [
                        {icon: "chart", title: qsTr("3D 记忆星云"), desc: qsTr("可视化沉淀知识、经验与任务关系脉络"), color: themeManager.colors.accent},
                        {icon: "bolt", title: qsTr("自动化任务与回执"), desc: qsTr("实时追踪任务推进阶段与完整验证记录"), color: themeManager.colors.info},
                        {icon: "agent", title: qsTr("多端 Agent & MCP"), desc: qsTr("统一管理连接权限、Token 与加密同步"), color: themeManager.colors.purple}
                    ]
                    delegate: RowLayout {
                        required property var modelData
                        Layout.fillWidth: true
                        spacing: 12
                        Rectangle {
                            Layout.preferredWidth: 34
                            Layout.preferredHeight: 34
                            radius: 10
                            color: Qt.alpha(modelData.color, themeManager.dark ? 0.14 : 0.10)
                            border.color: Qt.alpha(modelData.color, themeManager.dark ? 0.30 : 0.25)
                            Icon { anchors.centerIn: parent; name: modelData.icon; size: 16; color: modelData.color }
                        }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 1
                            Label { text: modelData.title; color: themeManager.colors.text; font.pixelSize: 14; font.weight: Font.DemiBold }
                            Label { text: modelData.desc; color: themeManager.colors.muted; font.pixelSize: 12; wrapMode: Text.WordWrap; Layout.fillWidth: true }
                        }
                    }
                }
            }
        }

        // Auth Card Right Column
        Rectangle {
            Layout.preferredWidth: Math.min(448, Math.max(360, page.width * 0.34))
            Layout.maximumWidth: 448
            Layout.alignment: Qt.AlignVCenter
            Layout.preferredHeight: Math.min(640, Math.max(360, authColumn.implicitHeight + 52))
            Layout.maximumHeight: Math.max(360, page.height - 48)
            radius: 22
            color: themeManager.colors.surface
            border.color: themeManager.colors.borderStrong
            border.width: 1
            layer.enabled: true
            layer.effect: MultiEffect {
                shadowEnabled: true
                shadowColor: themeManager.colors.shadow
                shadowBlur: 0.65
                shadowVerticalOffset: 14
            }

            Rectangle {
                x: 28
                y: 0
                width: 64
                height: 3
                radius: 1.5
                color: themeManager.colors.accent
            }

            ColumnLayout {
                id: authColumn
                anchors.fill: parent
                anchors.margins: 26
                spacing: 12

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8
                    Label {
                        Layout.fillWidth: true
                        text: page.mode === "welcome"
                            ? page.tr("entry.welcome", "欢迎使用 MIPO")
                            : page.mode === "createLocal"
                                ? page.tr("entry.createLocalTitle", "创建本地离线记忆空间")
                            : page.mode === "unlockLocal"
                                ? page.tr("entry.unlockLocalTitle", "解锁本地工作空间")
                            : page.mode === "forgotPassword"
                                ? page.tr("entry.forgotTitle", "重置密码")
                            : page.isBindingMode()
                                ? page.tr("entry.bindTitle", "绑定邮箱")
                            : page.mode === "register"
                                ? page.tr("entry.createAccount", "注册邮箱")
                                : page.tr("entry.signIn", "邮箱登录")
                        color: themeManager.colors.text
                        font.pixelSize: 22
                        font.bold: true
                    }
                    MipoComboBox {
                        id: languageSelector
                        Layout.preferredWidth: 132
                        implicitHeight: 34
                        textRole: "name"
                        valueRole: "code"
                        model: localeManager.supportedLanguages()
                        Accessible.name: page.tr("entry.language", "界面语言")
                        currentIndex: {
                            if (localeManager.followsSystemLanguage) return 0;
                            var options = localeManager.supportedLanguages();
                            for (var i = 0; i < options.length; i++)
                                if (options[i].code === localeManager.language) return i;
                            return 0;
                        }
                        onActivated: localeManager.language = currentValue
                    }
                    MipoButton {
                        visible: page.canDismiss || page.mode === "register" || page.mode === "forgotPassword" || page.mode === "createLocal" || page.isBindingMode()
                        flat: true
                        implicitHeight: 34
                        text: (page.mode === "register" || page.mode === "forgotPassword")
                            ? page.tr("entry.back", "返回")
                            : page.tr("entry.backToLocal", "返回本地使用")
                        onClicked: {
                            page.clearErrorRequested();
                            page.noticeText = "";
                            page.clearSecrets();
                            if (page.mode === "forgotPassword") page.mode = page.returnSignInMode;
                            else if (page.mode === "register") page.mode = "signIn";
                            else page.backRequested();
                        }
                    }
                }

                Label {
                    Layout.fillWidth: true
                    visible: page.mode === "forgotPassword"
                    text: qsTr("输入注册邮箱发送 6 位验证码，验证后可设置新密码。")
                    color: themeManager.colors.muted
                    wrapMode: Text.WordWrap
                    font.pixelSize: 12
                }

                Label {
                    Layout.fillWidth: true
                    visible: page.isBindingMode()
                    text: page.tr("entry.bindHint", "使用已有邮箱密码登录，或注册新邮箱并绑定此设备。")
                    color: themeManager.colors.muted
                    wrapMode: Text.WordWrap
                    font.pixelSize: 12
                }

                ButtonGroup { id: bindingModeGroup; exclusive: true }

                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 42
                    visible: page.isBindingMode()
                    radius: 12
                    color: themeManager.colors.surfaceRaised
                    border.color: themeManager.colors.border
                    RowLayout {
                        anchors.fill: parent
                        anchors.margins: 3
                        spacing: 4
                        MipoButton {
                            Layout.fillWidth: true
                            Layout.fillHeight: true
                            cornerRadius: 9
                            flat: page.mode !== "bindEmail"
                            ButtonGroup.group: bindingModeGroup
                            checkable: true
                            checked: page.mode === "bindEmail"
                            text: page.tr("entry.bindExisting", "已有邮箱")
                            enabled: !page.busy
                            onClicked: page.chooseBindingMode(false)
                        }
                        MipoButton {
                            Layout.fillWidth: true
                            Layout.fillHeight: true
                            cornerRadius: 9
                            flat: page.mode !== "bindRegister"
                            ButtonGroup.group: bindingModeGroup
                            checkable: true
                            checked: page.mode === "bindRegister"
                            text: page.tr("entry.registerBind", "注册并绑定")
                            enabled: !page.busy
                            onClicked: page.chooseBindingMode(true)
                        }
                    }
                }

                Label {
                    Layout.fillWidth: true
                    visible: page.mode === "createLocal"
                    text: page.tr("entry.createLocalHint", "离线买断版支持纯本地加密记忆空间与自建服务器，无需后台配置即可永久离线使用。")
                    color: themeManager.colors.muted
                    wrapMode: Text.WordWrap
                    font.pixelSize: 12
                }

                Label {
                    Layout.fillWidth: true
                    visible: page.mode === "unlockLocal"
                    text: page.tr("entry.unlockLocalHint", "本地加密库已锁定，请输入本地密码或独立解锁口令以恢复工作空间。")
                    color: themeManager.colors.muted
                    wrapMode: Text.WordWrap
                    font.pixelSize: 12
                }

                MipoTextField {
                    id: usernameField
                    Layout.fillWidth: true
                    implicitHeight: 42
                    iconName: "user"
                    visible: page.mode === "register" || page.mode === "bindRegister" || page.mode === "createLocal"
                    placeholderText: page.mode === "createLocal" ? page.tr("entry.localDisplayName", "本地工作空间名称 / 昵称") : page.tr("entry.username", "用户名")
                    enabled: !page.busy
                    maximumLength: 32
                }
                RowLayout {
                    Layout.fillWidth: true
                    visible: page.mode === "signIn" || page.mode === "register" || page.mode === "forgotPassword" || page.mode === "createLocal" || page.mode === "unlockLocal" || page.isBindingMode()
                    spacing: 8
                    MipoTextField {
                        id: emailField
                        Layout.fillWidth: true
                        implicitHeight: 42
                        placeholderText: page.mode === "createLocal" ? page.tr("entry.localIdOptional", "本地标识 / 邮箱（可选）") : page.tr("entry.email", "邮箱地址")
                        enabled: !page.busy
                        onAccepted: {
                            if (page.mode === "signIn" || page.mode === "bindEmail") page.submitSignIn();
                            else if (page.mode === "unlockLocal") page.submitUnlockLocal();
                        }
                        maximumLength: 254
                        inputMethodHints: Qt.ImhEmailCharactersOnly
                    }
                    MipoButton {
                        implicitHeight: 42
                        visible: page.mode === "register" || page.mode === "bindRegister" || page.mode === "forgotPassword"
                        text: page.resendCooldown > 0
                            ? (page.resendCooldown + qsTr("s 后重发"))
                            : page.tr("entry.sendVerificationCode", "发送验证码")
                        enabled: !page.busy && page.emailLooksValid && page.resendCooldown === 0
                        onClicked: page.mode === "forgotPassword" ? page.requestPasswordResetCode() : page.requestVerificationCode()
                    }
                }
                MipoTextField {
                    id: verificationCodeField
                    Layout.fillWidth: true
                    implicitHeight: 42
                    visible: page.mode === "register" || page.mode === "bindRegister" || page.mode === "forgotPassword"
                    placeholderText: page.tr("entry.verificationCode", "6 位邮箱验证码")
                    enabled: !page.busy
                    maximumLength: 6
                    inputMethodHints: Qt.ImhDigitsOnly
                    validator: RegularExpressionValidator { regularExpression: /^[0-9]{6}$/ }
                    onAccepted: page.mode === "forgotPassword" ? page.submitPasswordReset() : page.submitRegistration()
                }
                MipoTextField {
                    id: passwordField
                    Layout.fillWidth: true
                    implicitHeight: 42
                    visible: page.mode === "signIn" || page.mode === "bindEmail" || page.mode === "register" || page.mode === "bindRegister" || page.mode === "forgotPassword" || page.mode === "createLocal" || page.mode === "unlockLocal"
                    placeholderText: page.mode === "forgotPassword"
                        ? qsTr("新密码（至少 8 位）")
                        : (page.mode === "createLocal"
                            ? page.tr("entry.localPasswordPlaceholder", "设置本机解锁密码（至少 6 位）")
                            : (page.mode === "unlockLocal"
                                ? page.tr("entry.unlockPasswordPlaceholder", "输入本地密码或独立解锁口令")
                                : page.tr("entry.password", "密码")))
                    enabled: !page.busy
                    echoMode: TextInput.Password
                    onAccepted: {
                        if (page.mode === "signIn" || page.mode === "bindEmail") page.submitSignIn();
                        else if (page.mode === "unlockLocal") page.submitUnlockLocal();
                    }
                }
                RowLayout {
                    Layout.fillWidth: true
                    visible: page.mode === "signIn" || page.mode === "bindEmail"
                    Item { Layout.fillWidth: true }
                    MipoButton {
                        flat: true
                        implicitHeight: 28
                        enabled: !page.busy
                        text: qsTr("忘记密码？")
                        onClicked: page.openForgotPassword()
                    }
                }
                MipoTextField {
                    id: confirmField
                    Layout.fillWidth: true
                    implicitHeight: 42
                    visible: page.mode === "register" || page.mode === "bindRegister" || page.mode === "forgotPassword" || page.mode === "createLocal"
                    placeholderText: page.mode === "forgotPassword" ? qsTr("确认新密码") : page.tr("entry.confirmPassword", "确认密码")
                    enabled: !page.busy
                    echoMode: TextInput.Password
                    onAccepted: {
                        if (page.mode === "forgotPassword") page.submitPasswordReset();
                        else if (page.mode === "createLocal") page.submitCreateLocal();
                        else page.submitRegistration();
                    }
                }

                Label {
                    Layout.fillWidth: true
                    visible: (page.mode === "register" || page.mode === "bindRegister" || page.mode === "forgotPassword") && page.passwordValue.length > 0 && page.passwordValue.length < 8
                    text: page.tr("entry.passwordLength", "密码至少需要 8 个字符。")
                    color: themeManager.colors.warning
                    font.pixelSize: 12
                    wrapMode: Text.WordWrap
                }
                Label {
                    Layout.fillWidth: true
                    visible: (page.mode === "register" || page.mode === "bindRegister" || page.mode === "forgotPassword") && page.confirmValue.length > 0 && page.confirmValue !== page.passwordValue
                    text: page.tr("entry.passwordMismatch", "两次输入的密码不一致。")
                    color: themeManager.colors.warning
                    font.pixelSize: 12
                    wrapMode: Text.WordWrap
                }

                Rectangle {
                    Layout.fillWidth: true
                    visible: page.errorText.length > 0
                    implicitHeight: errorLabel.implicitHeight + 16
                    radius: 10
                    color: themeManager.colors.dangerSurface
                    border.color: themeManager.colors.dangerBorder
                    Label {
                        id: errorLabel
                        anchors.fill: parent
                        anchors.margins: 8
                        text: page.errorText
                        color: themeManager.colors.dangerText
                        font.pixelSize: 12
                        wrapMode: Text.WordWrap
                    }
                }

                Rectangle {
                    Layout.fillWidth: true
                    visible: page.noticeText.length > 0
                    implicitHeight: noticeLabel.implicitHeight + 16
                    radius: 10
                    color: themeManager.colors.successSurface
                    border.color: themeManager.colors.successBorder
                    Label {
                        id: noticeLabel
                        anchors.fill: parent
                        anchors.margins: 8
                        text: page.noticeText
                        color: themeManager.colors.success
                        font.pixelSize: 12
                        wrapMode: Text.WordWrap
                    }
                }

                MipoButton {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 44
                    Layout.topMargin: 4
                    visible: page.mode === "welcome"
                    variant: "primary"
                    text: page.tr("entry.signIn", "邮箱登录")
                    onClicked: { page.mode = "signIn"; page.clearErrorRequested(); page.noticeText = "" }
                }
                RowLayout {
                    Layout.fillWidth: true
                    visible: page.mode === "welcome"
                    spacing: 10
                    MipoButton {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 42
                        text: page.tr("entry.register", "注册邮箱")
                        enabled: !page.busy
                        onClicked: { page.mode = "register"; page.clearErrorRequested(); page.noticeText = "" }
                    }
                    MipoButton {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 42
                        visible: false
                        flat: true
                        text: page.tr("entry.continueGuest", "以访客继续")
                        enabled: false
                        onClicked: page.chooseGuest()
                    }
                }
                MipoButton {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 44
                    Layout.topMargin: 2
                    visible: page.mode === "signIn" || page.mode === "bindEmail"
                    variant: "primary"
                    loading: page.busy
                    enabled: !page.busy && (!page.isBindingMode() || page.deviceReady) && page.signInReady
                    text: page.busy ? page.tr("entry.working", "正在连接…") : (page.mode === "bindEmail" ? page.tr("entry.bindSubmit", "登录并绑定此设备") : page.tr("entry.submitSignIn", "登录并进入平台"))
                    onClicked: page.submitSignIn()
                }
                MipoButton {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 44
                    Layout.topMargin: 2
                    visible: page.mode === "register" || page.mode === "bindRegister"
                    variant: "primary"
                    loading: page.busy
                    enabled: !page.busy && (!page.isBindingMode() || page.deviceReady) && page.registrationReady
                    text: page.busy ? page.tr("entry.working", "正在注册邮箱…") : (page.mode === "bindRegister" ? page.tr("entry.bindRegisterSubmit", "注册邮箱并绑定设备") : page.tr("entry.submitRegister", "注册并继续"))
                    onClicked: page.submitRegistration()
                }
                MipoButton {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 44
                    Layout.topMargin: 2
                    visible: page.mode === "forgotPassword"
                    variant: "primary"
                    loading: page.busy
                    enabled: !page.busy && page.resetReady
                    text: page.busy ? qsTr("正在重置密码…") : qsTr("确认重置密码")
                    onClicked: page.submitPasswordReset()
                }
                Rectangle {
                    Layout.fillWidth: true
                    visible: page.offlineGraceExpired && !page.isOfflineEdition
                    implicitHeight: graceWarnLabel.implicitHeight + 18
                    radius: 10
                    color: themeManager.colors.warningSurface
                    border.color: themeManager.colors.warningBorder
                    Label {
                        id: graceWarnLabel
                        anchors.fill: parent
                        anchors.margins: 9
                        text: page.tr("entry.offlineGraceExpiredNotice", "当前账号已超过 30 天未联网验证，请重新登录服务器继续使用（本地数据已安全保留）。")
                        color: themeManager.colors.warning
                        font.pixelSize: 12
                        wrapMode: Text.WordWrap
                    }
                }

                MipoButton {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 44
                    Layout.topMargin: 2
                    visible: page.mode === "createLocal" && page.isOfflineEdition
                    variant: "primary"
                    loading: page.busy
                    enabled: !page.busy && page.localCreateReady
                    text: page.busy ? page.tr("entry.working", "正在创建…") : page.tr("entry.submitCreateLocal", "创建本地记忆空间并进入")
                    onClicked: page.submitCreateLocal()
                }
                MipoButton {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 44
                    Layout.topMargin: 2
                    visible: page.mode === "unlockLocal"
                    variant: "primary"
                    loading: page.busy
                    enabled: !page.busy && page.passwordValue.length > 0
                    text: page.busy ? page.tr("entry.working", "正在解锁…") : page.tr("entry.submitUnlockLocal", "解锁本地工作空间")
                    onClicked: page.submitUnlockLocal()
                }
                MipoButton {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 40
                    visible: page.isOfflineEdition && page.mode === "unlockLocal"
                    flat: true
                    enabled: !page.busy
                    text: page.tr("entry.switchCreateLocal", "新建纯本地离线记忆空间")
                    onClicked: {
                        page.mode = "createLocal";
                        page.clearSecrets();
                        page.clearErrorRequested();
                        page.noticeText = "";
                    }
                }
                MipoButton {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 40
                    visible: page.isOfflineEdition && page.mode === "createLocal"
                    flat: true
                    enabled: !page.busy
                    text: page.tr("entry.switchUnlockLocal", "已有本地空间？使用本地口令解锁")
                    onClicked: {
                        page.mode = "unlockLocal";
                        page.clearSecrets();
                        page.clearErrorRequested();
                        page.noticeText = "";
                    }
                }
                RowLayout {
                    Layout.fillWidth: true
                    visible: page.mode === "signIn"
                    spacing: 8
                    MipoButton {
                        Layout.fillWidth: true
                        flat: true
                        enabled: !page.busy
                        text: page.tr("entry.register", "没有账号？注册邮箱")
                        onClicked: page.chooseRegisterMode()
                    }
                    MipoButton {
                        Layout.fillWidth: true
                        visible: false
                        flat: true
                        enabled: false
                        text: page.tr("entry.continueGuest", "以访客继续")
                        onClicked: page.chooseGuest()
                    }
                }
                MipoButton {
                    Layout.fillWidth: true
                    visible: page.mode === "register"
                    enabled: !page.busy
                    flat: true
                    text: page.tr("entry.signIn", "已有账号？邮箱登录")
                    onClicked: {
                        page.mode = "signIn";
                        page.clearSecrets();
                        page.clearErrorRequested();
                        page.noticeText = "";
                    }
                }

                Label {
                    Layout.fillWidth: true
                    visible: false
                    text: page.tr("entry.cloudNote", "访客模式仅支持浏览页面，绑定邮箱后即可解锁全部操作并同步云端记忆。")
                    color: themeManager.colors.faint
                    font.pixelSize: 12
                    wrapMode: Text.WordWrap
                }
                Label {
                    Layout.fillWidth: true
                    visible: false
                    text: page.tr("entry.guestPreparing", "正在为此设备准备访客身份…")
                    color: themeManager.colors.muted
                    font.pixelSize: 12
                    wrapMode: Text.WordWrap
                }

                // Offline / Open-Source Edition ONLY: switch between Pure Local Offline and Self-Hosted Custom Server
                Rectangle {
                    visible: page.isOfflineEdition || (typeof mipoCapabilities !== "undefined" && mipoCapabilities && mipoCapabilities.hasSelfHostDeployment === true)
                    Layout.fillWidth: true
                    implicitHeight: offlineModeCol.implicitHeight + 20
                    radius: 11
                    color: themeManager.colors.surfaceRaised
                    border.color: page.serverMode === "custom" ? themeManager.colors.accentBorder : themeManager.colors.border

                    ColumnLayout {
                        id: offlineModeCol
                        anchors.fill: parent
                        anchors.margins: 10
                        spacing: 8

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 8
                            Label {
                                Layout.fillWidth: true
                                text: page.serverMode === "custom"
                                    ? (qsTr("当前连接自建服务器：") + (page.customServerUrl || qsTr("未配置")))
                                    : qsTr("当前为纯本地离线模式（可随时切换自建服务器）")
                                color: themeManager.colors.textSecondary
                                font.pixelSize: 11
                                elide: Text.ElideRight
                            }
                            MipoButton {
                                flat: true
                                implicitHeight: 26
                                enabled: !page.busy
                                text: page.offlineServerPanelOpen
                                    ? qsTr("收起")
                                    : (page.serverMode === "custom" ? qsTr("修改服务器") : qsTr("连接自建服务器"))
                                onClicked: {
                                    page.offlineServerPanelOpen = !page.offlineServerPanelOpen;
                                    if (page.offlineServerPanelOpen && page.offlineCustomUrlDraft.length === 0 && page.customServerUrl.length > 0) {
                                        page.offlineCustomUrlDraft = page.customServerUrl;
                                    }
                                }
                            }
                            MipoButton {
                                visible: page.serverMode === "custom"
                                flat: true
                                implicitHeight: 26
                                enabled: !page.busy
                                text: qsTr("切回纯本地")
                                onClicked: page.offlineServerModeRequested("local_only", "")
                            }
                        }

                        RowLayout {
                            visible: page.offlineServerPanelOpen
                            Layout.fillWidth: true
                            spacing: 6
                            MipoTextField {
                                Layout.fillWidth: true
                                implicitHeight: 34
                                enabled: !page.busy
                                placeholderText: "https://your-mipo-server.example.com"
                                text: page.offlineCustomUrlDraft
                                onTextChanged: page.offlineCustomUrlDraft = text
                                onAccepted: {
                                    if (page.offlineCustomUrlDraft.trim().length > 0) {
                                        page.offlineServerModeRequested("custom", page.offlineCustomUrlDraft.trim());
                                    }
                                }
                            }
                            MipoButton {
                                variant: "primary"
                                implicitHeight: 34
                                enabled: !page.busy && page.offlineCustomUrlDraft.trim().length > 0
                                text: qsTr("应用")
                                onClicked: page.offlineServerModeRequested("custom", page.offlineCustomUrlDraft.trim())
                            }
                        }
                    }
                }

                Rectangle {
                    Layout.fillWidth: true
                    Layout.topMargin: 4
                    height: 1
                    color: themeManager.colors.borderSubtle
                }

                Flow {
                    Layout.fillWidth: true
                    spacing: 4
                    Label {
                        text: qsTr("继续使用即表示已阅读并同意")
                        color: themeManager.colors.faint
                        font.pixelSize: 11
                    }
                    Label {
                        text: qsTr("《用户服务协议》")
                        color: themeManager.colors.accent
                        font.pixelSize: 11
                        font.underline: termsHover.containsMouse
                        MouseArea {
                            id: termsHover
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: entryLegalDialog.openDoc("terms")
                        }
                    }
                    Label {
                        text: qsTr("与")
                        color: themeManager.colors.faint
                        font.pixelSize: 11
                    }
                    Label {
                        text: qsTr("《隐私政策》")
                        color: themeManager.colors.accent
                        font.pixelSize: 11
                        font.underline: privacyHover.containsMouse
                        MouseArea {
                            id: privacyHover
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: entryLegalDialog.openDoc("privacy")
                        }
                    }
                }
            }
        }
    }

    MipoLegalDialog {
        id: entryLegalDialog
    }
}
