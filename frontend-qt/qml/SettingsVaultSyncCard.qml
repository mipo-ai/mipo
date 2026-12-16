import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

MipoCard {
    id: vaultCard
    required property var page

    property bool showAdvancedBox: false
    property bool showPassphraseBox: false
    property bool showDevicesBox: false
    property bool showPoliciesBox: false
    property bool showConflictsBox: false
    property bool showBackupBox: false

    implicitHeight: vaultCol.implicitHeight + 40

    function tr(key, fallback) {
        return vaultCard.page ? vaultCard.page.tr(key, fallback) : fallback;
    }
    function diskStatusText() {
        var info = vaultCard.diskInfo();
        var st = String(info.status || "");
        var plat = String(info.platform || "").toLowerCase();
        if (st === "enabled" || info.encrypted === true) {
            return vaultCard.tr("settings.security.diskOn", "系统硬盘加密：已开启");
        }
        if (st === "disabled" || info.encrypted === false) {
            if (plat === "windows") {
                return vaultCard.tr("settings.security.diskOffWin", "系统硬盘加密：未开启（可在 Windows 设置 → 设备加密中开启）");
            }
            if (plat === "macos") {
                return vaultCard.tr("settings.security.diskOffMac", "系统硬盘加密：未开启（可在系统设置 → 隐私与安全性中开启）");
            }
            return vaultCard.tr("settings.security.diskOffOther", "系统硬盘加密：未检测到（建议在系统设置中开启）");
        }
        if (plat === "windows") {
            return vaultCard.tr("settings.security.diskUnknownWin", "系统硬盘加密：暂无法自动读取（不影响本机数据加密，可在 Windows 设置中查看）");
        }
        if (plat === "macos") {
            return vaultCard.tr("settings.security.diskUnknownMac", "系统硬盘加密：暂无法自动读取（不影响本机数据加密，可在系统设置中查看）");
        }
        return vaultCard.tr("settings.security.diskUnknown", "系统硬盘加密：暂无法自动读取（不影响本机数据加密）");
    }
    function syncInfo() {
        return (vaultCard.page && vaultCard.page.hostResults && vaultCard.page.hostResults["sync.status"]) || ({});
    }
    function vaultInfo() {
        var s = syncInfo();
        if (s && s.vault) return s.vault;
        return (vaultCard.page && vaultCard.page.hostResults && vaultCard.page.hostResults["vault.status"]) || ({});
    }
    function diskInfo() {
        var v = vaultInfo();
        if (v && v.diskEncryption) return v.diskEncryption;
        return (vaultCard.page && vaultCard.page.hostResults && vaultCard.page.hostResults["vault.disk_encryption"]) || ({});
    }
    function devicesList() {
        var res = vaultCard.page && vaultCard.page.hostResults && vaultCard.page.hostResults["sync.devices"];
        return (res && res.devices && typeof res.devices.length === "number") ? res.devices : [];
    }
    function policiesList() {
        var res = vaultCard.page && vaultCard.page.hostResults && vaultCard.page.hostResults["sync.policies"];
        if (res && res.policies && typeof res.policies.length === "number" && res.policies.length > 0) {
            return res.policies;
        }
        return [
            {category: "memory", mode: "auto"},
            {category: "relation", mode: "auto"},
            {category: "task", mode: "auto"},
            {category: "skill", mode: "auto"},
            {category: "agent_config", mode: "auto"},
            {category: "app_config", mode: "auto"},
            {category: "privacy_boundary", mode: "auto"},
            {category: "file_meta", mode: "auto"},
            {category: "file_blob", mode: "auto"},
            {category: "device_meta", mode: "auto"}
        ];
    }
    function policyLabel(cat) {
        var map = {
            memory: qsTr("记忆正文"),
            relation: qsTr("记忆关系与图谱"),
            task: qsTr("任务记录"),
            skill: qsTr("个人技能"),
            agent_config: qsTr("Agent 配置"),
            app_config: qsTr("应用偏好"),
            privacy_boundary: qsTr("隐私边界规则"),
            file_meta: qsTr("附件元数据"),
            file_blob: qsTr("附件文件实体"),
            device_meta: qsTr("设备元数据")
        };
        return map[String(cat || "")] || String(cat || "");
    }
    function conflictsList() {
        var res = vaultCard.page && vaultCard.page.hostResults && vaultCard.page.hostResults["sync.conflicts"];
        return (res && res.conflicts && typeof res.conflicts.length === "number") ? res.conflicts : [];
    }
    function lastBackupInfo() {
        return (vaultCard.page && vaultCard.page.hostResults && vaultCard.page.hostResults["vault.backup"]) || ({});
    }
    function isUnlocked() {
        return String(vaultInfo().state || "locked") === "unlocked";
    }
    function formatBytes(bytes) {
        var b = Math.max(0, Number(bytes || 0));
        if (b >= 1024 * 1024) return (b / (1024 * 1024)).toFixed(2) + " MB";
        if (b >= 1024) return (b / 1024).toFixed(1) + " KB";
        return Math.round(b) + " B";
    }
    function refreshAll() {
        if (!vaultCard.page) return;
        vaultCard.page.hostRequested("sync.status", {});
        vaultCard.page.hostRequested("vault.status", {});
    }

    Component.onCompleted: refreshAll()
    onVisibleChanged: {
        if (visible) refreshAll();
    }

    ColumnLayout {
        id: vaultCol
        anchors.fill: parent
        anchors.margins: 20
        spacing: 14

        RowLayout {
            Layout.fillWidth: true
            spacing: 10
            Rectangle {
                Layout.preferredWidth: 36
                Layout.preferredHeight: 36
                radius: 10
                color: themeManager.colors.accentSurface
                border.color: themeManager.colors.accentBorder
                Icon { anchors.centerIn: parent; name: "lock"; size: 17; color: themeManager.colors.accent }
            }
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 3
                RowLayout {
                    spacing: 8
                    Label {
                        text: vaultCard.tr("settings.security.vaultTitle", "本地数据加密与备份")
                        color: themeManager.colors.text
                        font.pixelSize: 15
                        font.bold: true
                    }
                    MipoBadge {
                        text: vaultCard.isUnlocked()
                            ? vaultCard.tr("settings.security.vaultUnlocked", "已加密保护")
                            : vaultCard.tr("settings.security.vaultLocked", "已锁定")
                        tone: vaultCard.isUnlocked() ? "success" : "neutral"
                        compact: true
                    }
                }
                Label {
                    text: vaultCard.tr("settings.security.vaultSubtitle", "你的 AI 记忆与配置均在本机加密保存，他人无法直接读取。")
                    color: themeManager.colors.muted
                    font.pixelSize: 12
                    wrapMode: Text.WordWrap
                    Layout.fillWidth: true
                }
                Label {
                    visible: Boolean(vaultCard.diskInfo().status || vaultCard.diskInfo().detail)
                    text: vaultCard.diskStatusText()
                    color: vaultCard.diskInfo().encrypted === false ? themeManager.colors.warning : themeManager.colors.muted
                    font.pixelSize: 11
                    wrapMode: Text.WordWrap
                    Layout.fillWidth: true
                }
            }
            MipoButton {
                flat: !vaultCard.showAdvancedBox
                highlighted: vaultCard.showAdvancedBox
                text: vaultCard.showAdvancedBox ? vaultCard.tr("settings.security.hideMore", "收起") : vaultCard.tr("settings.security.showMore", "更多保护与备份")
                onClicked: vaultCard.showAdvancedBox = !vaultCard.showAdvancedBox
            }
        }

        ColumnLayout {
            visible: vaultCard.showAdvancedBox
            Layout.fillWidth: true
            spacing: 10

            Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

            Flow {
                Layout.fillWidth: true
                spacing: 8

                MipoButton {
                    text: vaultCard.isUnlocked() ? vaultCard.tr("settings.security.lockVault", "锁定本地数据") : vaultCard.tr("settings.security.unlockVault", "解锁本地数据")
                    variant: vaultCard.isUnlocked() ? "" : "primary"
                    onClicked: vaultCard.page.hostRequested(vaultCard.isUnlocked() ? "vault.lock" : "vault.unlock", {})
                }
                MipoButton {
                    text: vaultCard.tr("settings.security.rotateKey", "更换加密密钥")
                    enabled: vaultCard.isUnlocked()
                    onClicked: vaultCard.page.hostRequested("vault.rotate_key", {})
                }
                MipoButton {
                    text: vaultCard.showPassphraseBox ? vaultCard.tr("settings.security.hideRecovery", "收起恢复密码") : vaultCard.tr("settings.security.recoveryPass", "恢复密码")
                    onClicked: vaultCard.showPassphraseBox = !vaultCard.showPassphraseBox
                }
                MipoButton {
                    text: vaultCard.showDevicesBox ? vaultCard.tr("settings.security.hideDevices", "收起已登录设备") : vaultCard.tr("settings.security.devices", "已登录设备")
                    enabled: vaultCard.page.signedIn
                    onClicked: {
                        vaultCard.showDevicesBox = !vaultCard.showDevicesBox;
                        if (vaultCard.showDevicesBox) vaultCard.page.hostRequested("sync.devices", {});
                    }
                }
                MipoButton {
                    text: vaultCard.showPoliciesBox ? vaultCard.tr("settings.security.hidePolicies", "收起同步范围") : vaultCard.tr("settings.security.policies", "同步范围设置")
                    enabled: vaultCard.isUnlocked()
                    onClicked: {
                        vaultCard.showPoliciesBox = !vaultCard.showPoliciesBox;
                        if (vaultCard.showPoliciesBox) vaultCard.page.hostRequested("sync.policies", {});
                    }
                }
                MipoButton {
                    text: vaultCard.showConflictsBox
                        ? vaultCard.tr("settings.security.hideConflicts", "收起同步冲突")
                        : (vaultCard.conflictsList().length > 0
                            ? (vaultCard.tr("settings.security.conflictsPrefix", "同步冲突 (") + vaultCard.conflictsList().length + ")")
                            : vaultCard.tr("settings.security.conflicts", "同步冲突"))
                    enabled: vaultCard.isUnlocked()
                    onClicked: {
                        vaultCard.showConflictsBox = !vaultCard.showConflictsBox;
                        if (vaultCard.showConflictsBox) vaultCard.page.hostRequested("sync.conflicts", {});
                    }
                }
                MipoButton {
                    text: vaultCard.showBackupBox ? vaultCard.tr("settings.security.hideBackup", "收起备份与恢复") : vaultCard.tr("settings.security.backup", "加密备份与恢复")
                    enabled: vaultCard.isUnlocked()
                    onClicked: vaultCard.showBackupBox = !vaultCard.showBackupBox
                }
            }

            // Recovery passphrase box
            Rectangle {
                visible: vaultCard.showPassphraseBox
                Layout.fillWidth: true
                implicitHeight: passCol.implicitHeight + 20
                radius: 10
                color: themeManager.colors.surfaceMuted
                border.color: themeManager.colors.borderSubtle
                ColumnLayout {
                    id: passCol
                    anchors.fill: parent
                    anchors.margins: 10
                    spacing: 8
                    Label {
                        text: vaultCard.vaultInfo().hasRecoveryPassphrase === true
                            ? vaultCard.tr("settings.security.recoverySet", "已设置恢复密码：当换机或系统钥匙串无法自动解锁时，可用此密码恢复数据。")
                            : vaultCard.tr("settings.security.recoveryUnset", "设置一个恢复密码（至少 8 位），防止换机或系统钥匙串异常时无法打开本地数据。")
                        color: themeManager.colors.textSecondary
                        font.pixelSize: 12
                        wrapMode: Text.WordWrap
                        Layout.fillWidth: true
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        TextField {
                            id: passphraseInput
                            Layout.fillWidth: true
                            echoMode: TextInput.Password
                            placeholderText: vaultCard.tr("settings.security.recoveryPlaceholder", "输入恢复密码（至少 8 位）…")
                        }
                        MipoButton {
                            text: vaultCard.tr("settings.security.saveRecovery", "保存密码")
                            enabled: vaultCard.isUnlocked() && passphraseInput.text.length >= 8
                            onClicked: {
                                vaultCard.page.hostRequested("vault.setup_passphrase", {passphrase: passphraseInput.text});
                                passphraseInput.text = "";
                            }
                        }
                        MipoButton {
                            text: vaultCard.tr("settings.security.unlockWithRecovery", "用密码解锁")
                            variant: "primary"
                            enabled: !vaultCard.isUnlocked() && passphraseInput.text.length > 0
                            onClicked: {
                                vaultCard.page.hostRequested("vault.unlock_passphrase", {passphrase: passphraseInput.text});
                                passphraseInput.text = "";
                            }
                        }
                    }
                }
            }

            // Authorized sync devices box
            Rectangle {
                visible: vaultCard.showDevicesBox
                Layout.fillWidth: true
                implicitHeight: devCol.implicitHeight + 20
                radius: 10
                color: themeManager.colors.surfaceMuted
                border.color: themeManager.colors.borderSubtle
                ColumnLayout {
                    id: devCol
                    anchors.fill: parent
                    anchors.margins: 10
                    spacing: 8
                    RowLayout {
                        Layout.fillWidth: true
                        Label {
                            text: qsTr("已授权同步设备 (") + vaultCard.devicesList().length + ")"
                            color: themeManager.colors.text
                            font.pixelSize: 13
                            font.bold: true
                            Layout.fillWidth: true
                        }
                        MipoButton {
                            text: qsTr("刷新")
                            onClicked: vaultCard.page.hostRequested("sync.devices", {})
                        }
                    }
                    Label {
                        visible: vaultCard.devicesList().length === 0
                        text: vaultCard.tr("settings.security.noDevices", "登录后，使用同一账号同步的电脑会显示在这里，可随时移除旧设备。")
                        color: themeManager.colors.muted
                        font.pixelSize: 12
                        wrapMode: Text.WordWrap
                        Layout.fillWidth: true
                    }
                    Repeater {
                        model: vaultCard.devicesList()
                        delegate: RowLayout {
                            required property var modelData
                            Layout.fillWidth: true
                            spacing: 8
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 1
                                Label {
                                    text: String(modelData.device_name || modelData.device_id || qsTr("未命名设备"))
                                        + " (" + String(modelData.os || "unknown") + " · v" + String(modelData.client_version || "?") + ")"
                                    color: themeManager.colors.text
                                    font.pixelSize: 12
                                    font.weight: Font.Medium
                                }
                                Label {
                                    text: "ID: " + String(modelData.device_id || "") + qsTr(" · 状态: ") + String(modelData.status || "")
                                    color: themeManager.colors.muted
                                    font.pixelSize: 11
                                }
                            }
                            MipoButton {
                                visible: String(modelData.status || "") === "active"
                                text: qsTr("撤销设备")
                                onClicked: vaultCard.page.hostRequested("sync.revoke_device", {id: Number(modelData.id)})
                            }
                        }
                    }
                }
            }

            // Category Sync Policies
            Rectangle {
                visible: vaultCard.showPoliciesBox
                Layout.fillWidth: true
                implicitHeight: policyCol.implicitHeight + 20
                radius: 10
                color: themeManager.colors.surfaceMuted
                border.color: themeManager.colors.borderSubtle
                ColumnLayout {
                    id: policyCol
                    anchors.fill: parent
                    anchors.margins: 10
                    spacing: 8
                    RowLayout {
                        Layout.fillWidth: true
                        Label {
                            text: qsTr("底层分类同步策略（10 类数据独立控制）")
                            color: themeManager.colors.text
                            font.pixelSize: 13
                            font.bold: true
                            Layout.fillWidth: true
                        }
                        MipoButton {
                            text: qsTr("刷新")
                            onClicked: vaultCard.page.hostRequested("sync.policies", {})
                        }
                    }
                    Repeater {
                        model: vaultCard.policiesList()
                        delegate: RowLayout {
                            id: polRow
                            required property var modelData
                            readonly property string catKey: String(modelData.category || "")
                            readonly property string curMode: String(modelData.mode || "auto")
                            Layout.fillWidth: true
                            spacing: 8
                            Label {
                                text: vaultCard.policyLabel(polRow.catKey) + " (" + polRow.catKey + ")"
                                color: themeManager.colors.text
                                font.pixelSize: 12
                                Layout.fillWidth: true
                            }
                            MipoButton {
                                implicitHeight: 26; leftPadding: 8; rightPadding: 8; font.pixelSize: 11
                                highlighted: polRow.curMode === "auto"
                                text: qsTr("自动同步")
                                onClicked: vaultCard.page.hostRequested("sync.set_policy", {category: polRow.catKey, mode: "auto"})
                            }
                            MipoButton {
                                implicitHeight: 26; leftPadding: 8; rightPadding: 8; font.pixelSize: 11
                                highlighted: polRow.curMode === "paused"
                                text: qsTr("暂停")
                                onClicked: vaultCard.page.hostRequested("sync.set_policy", {category: polRow.catKey, mode: "paused"})
                            }
                            MipoButton {
                                implicitHeight: 26; leftPadding: 8; rightPadding: 8; font.pixelSize: 11
                                highlighted: polRow.curMode === "local_only"
                                text: qsTr("仅本地")
                                onClicked: vaultCard.page.hostRequested("sync.set_policy", {category: polRow.catKey, mode: "local_only"})
                            }
                        }
                    }
                }
            }

            // Conflict Review Box
            Rectangle {
                visible: vaultCard.showConflictsBox
                Layout.fillWidth: true
                implicitHeight: conflictCol.implicitHeight + 20
                radius: 10
                color: themeManager.colors.surfaceMuted
                border.color: themeManager.colors.borderSubtle
                ColumnLayout {
                    id: conflictCol
                    anchors.fill: parent
                    anchors.margins: 10
                    spacing: 8
                    RowLayout {
                        Layout.fillWidth: true
                        Label {
                            text: qsTr("同步冲突审核与语义合并 (") + vaultCard.conflictsList().length + ")"
                            color: themeManager.colors.text
                            font.pixelSize: 13
                            font.bold: true
                            Layout.fillWidth: true
                        }
                        MipoButton {
                            text: qsTr("刷新")
                            onClicked: vaultCard.page.hostRequested("sync.conflicts", {})
                        }
                    }
                    Label {
                        visible: vaultCard.conflictsList().length === 0
                        text: qsTr("当前没有待解决的同步冲突。")
                        color: themeManager.colors.muted
                        font.pixelSize: 12
                        wrapMode: Text.WordWrap
                        Layout.fillWidth: true
                    }
                    Repeater {
                        model: vaultCard.conflictsList()
                        delegate: Rectangle {
                            id: confCard
                            required property var modelData
                            Layout.fillWidth: true
                            implicitHeight: confItemCol.implicitHeight + 16
                            radius: 8
                            color: themeManager.colors.surfaceElevated
                            border.color: themeManager.colors.borderSubtle
                            ColumnLayout {
                                id: confItemCol
                                anchors.fill: parent
                                anchors.margins: 8
                                spacing: 6
                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: 6
                                    MipoBadge { text: String(confCard.modelData.entity_type || "memory"); tone: "warning"; compact: true }
                                    Label {
                                        text: qsTr("对象：") + String(confCard.modelData.entity_id || "")
                                            + qsTr(" · 本地基线 r") + Number(confCard.modelData.base_revision || 0)
                                            + qsTr(" vs 云端 r") + Number(confCard.modelData.server_revision || 0)
                                        color: themeManager.colors.text
                                        font.pixelSize: 12
                                        font.bold: true
                                        Layout.fillWidth: true
                                        elide: Text.ElideRight
                                    }
                                }
                                TextArea {
                                    id: mergeDraftArea
                                    Layout.fillWidth: true
                                    implicitHeight: 68
                                    wrapMode: TextEdit.Wrap
                                    placeholderText: qsTr("编辑合并后的记忆正文…")
                                    text: {
                                        var cur = String(confCard.modelData.current_body || "").trim();
                                        var inc = String(confCard.modelData.incoming_body || "").trim();
                                        if (cur && inc && cur !== inc) return cur + "\n\n" + inc;
                                        return cur || inc || "";
                                    }
                                }
                                RowLayout {
                                    Layout.fillWidth: true
                                    Item { Layout.fillWidth: true }
                                    MipoButton {
                                        variant: "primary"
                                        implicitHeight: 28
                                        enabled: vaultCard.page.signedIn && mergeDraftArea.text.trim().length > 0
                                        text: qsTr("提交语义合并")
                                        onClicked: vaultCard.page.hostRequested("sync.resolve_conflict", {
                                            conflict_id: String(confCard.modelData.conflict_id || ""),
                                            entity_id: String(confCard.modelData.entity_id || ""),
                                            server_event_id: String(confCard.modelData.server_event_id || ""),
                                            incoming_event_id: String(confCard.modelData.incoming_event_id || ""),
                                            merged_body: mergeDraftArea.text.trim()
                                        })
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // Encrypted SQLCipher Full Backup (.mbackup)
            Rectangle {
                visible: vaultCard.showBackupBox
                Layout.fillWidth: true
                implicitHeight: backupCol.implicitHeight + 20
                radius: 10
                color: themeManager.colors.surfaceMuted
                border.color: themeManager.colors.borderSubtle
                ColumnLayout {
                    id: backupCol
                    anchors.fill: parent
                    anchors.margins: 10
                    spacing: 8
                    Label {
                        text: vaultCard.tr("settings.security.backupTitle", "加密备份与恢复（打包全部本地数据为 .mbackup 加密文件）")
                        color: themeManager.colors.text
                        font.pixelSize: 13
                        font.bold: true
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        TextField {
                            id: backupPathInput
                            Layout.fillWidth: true
                            placeholderText: qsTr("可选：自定义 .mbackup 备份路径（留空默认保存到系统文档目录）")
                        }
                        MipoButton {
                            variant: "primary"
                            enabled: vaultCard.isUnlocked()
                            text: qsTr("生成加密备份")
                            onClicked: vaultCard.page.hostRequested("vault.backup", {path: backupPathInput.text.trim()})
                        }
                    }
                    Label {
                        visible: Boolean(vaultCard.lastBackupInfo().path)
                        text: qsTr("最近全库备份：") + String(vaultCard.lastBackupInfo().path || "")
                            + "（" + vaultCard.formatBytes(vaultCard.lastBackupInfo().bytes) + " · SHA-256: "
                            + String(vaultCard.lastBackupInfo().sha256 || "").slice(0, 16) + "…）"
                        color: themeManager.colors.success
                        font.pixelSize: 11
                        wrapMode: Text.WordWrap
                        Layout.fillWidth: true
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        TextField {
                            id: restorePathInput
                            Layout.fillWidth: true
                            placeholderText: qsTr("输入要恢复的 .mbackup 加密备份文件绝对路径…")
                        }
                        MipoButton {
                            enabled: vaultCard.isUnlocked() && restorePathInput.text.trim().length > 0
                            text: qsTr("从全库备份恢复")
                            onClicked: vaultCard.page.hostRequested("vault.restore", {path: restorePathInput.text.trim()})
                        }
                    }
                }
            }
        }
    }
}
