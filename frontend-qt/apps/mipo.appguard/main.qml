import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Dialogs

Rectangle {
    id: root
    property string embeddedAppId: "mipo.appguard"
    property string embeddedAppName: qsTr("应用守护")
    property bool closeableSurface: false
    signal closeRequested()

    readonly property bool isDark: (typeof themeManager !== "undefined" && themeManager) ? themeManager.dark : false
    readonly property var tc: (typeof themeManager !== "undefined" && themeManager.colors) ? themeManager.colors : ({})
    readonly property var themeColors: ({
        bg: tc.canvas || (isDark ? "#070B16" : "#F3F6FC"),
        card: tc.surface || (isDark ? "#0E1529" : "#FFFFFF"),
        cardAlt: tc.surfaceRaised || (isDark ? "#131C35" : "#F7F9FE"),
        surfaceMuted: tc.surfaceMuted || (isDark ? "#111930" : "#EEF2FA"),
        hover: tc.hover || (isDark ? "#1A2544" : "#E8EEFA"),
        border: tc.border || (isDark ? "#202C4D" : "#DDE4F2"),
        borderSubtle: tc.borderSubtle || (isDark ? "#192340" : "#EAEFF8"),
        borderStrong: tc.borderStrong || (isDark ? "#314372" : "#C2CEE6"),
        text: tc.text || (isDark ? "#F3F6FE" : "#0F172A"),
        textSecondary: tc.textSecondary || (isDark ? "#CBD5E1" : "#334155"),
        muted: tc.muted || (isDark ? "#8A99BC" : "#61708F"),
        accent: isDark ? "#14B8A6" : "#0E7C6B",
        accentHover: isDark ? "#2DD4BF" : "#0B6658",
        accentBright: isDark ? "#2DD4BF" : "#0E7C6B",
        accentSoft: isDark ? "#0C2926" : "#E6F7F4",
        accentBorder: isDark ? "#1B5E54" : "#99E0D4",
        brand: tc.accent || (isDark ? "#6382FF" : "#3D5AF1"),
        brandSoft: tc.accentSurface || (isDark ? "#141D3D" : "#EDF1FF"),
        success: tc.success || (isDark ? "#42C49E" : "#1D8A6B"),
        info: tc.info || (isDark ? "#68A8FF" : "#2B6BE0"),
        infoSoft: isDark ? "#132240" : "#EAF2FF",
        warning: tc.warning || (isDark ? "#F5C469" : "#B87A14"),
        warningSoft: isDark ? "#2A2111" : "#FEF6E6",
        danger: tc.danger || (isDark ? "#E86A7D" : "#C83E52"),
        dangerSoft: tc.dangerSurface || (isDark ? "#281520" : "#FCECEF")
    })

    AppGuardSidecarBridge { id: appGuardSidecar }
    readonly property var ctl: appGuardSidecar

    // Region mode: "cn" (国内常用: 微信/QQ 默认) | "global" (海外常用: WeChat/X 等默认)
    property string regionMode: detectDefaultRegion()
    property bool userPickedRegion: false

    property int activeTab: 0 // 0: 应用保护 (default), 1: 安全告警, 2: 防护说明
    property string alertStatusFilter: "all"
    property var statusInfo: ({
        monitoring: false,
        intervalMs: 2000,
        ruleCount: 0,
        enabledRuleCount: 0,
        alertCount: 0,
        activeAlertCount: 0,
        totalScans: 0,
        lastScanIso: "",
        platform: ""
    })
    property var rules: []
    property var alerts: []
    property var postureItems: []
    property var systemApps: []
    property string appSearchQuery: ""

    // Auto-discovered paths per preset id: { wechat: ["/path/..."], qq: [...] }
    property var detectedPathsByPreset: ({})
    property bool probingPresets: false

    // Pending preset or system app when FolderDialog opens for custom location
    property var pendingPickPreset: null

    // Collapsible secondary drawers
    property bool showOtherAppsDrawer: false
    property bool showManualDrawer: false

    // Manual drawer draft fields (advanced fallback only)
    property string draftName: ""
    property string draftPath: ""
    property string draftTrusted: ""
    property string noticeText: ""
    property string errorText: ""
    property var busyPaths: ({})

    color: themeColors.bg

    function detectDefaultRegion() {
        var lang = (typeof localeManager !== "undefined" && localeManager && localeManager.language)
            ? String(localeManager.language).toLowerCase()
            : "zh-cn";
        return lang.indexOf("zh") === 0 ? "cn" : "global";
    }

    function currentOsKey() {
        var os = String(Qt.platform.os || "").toLowerCase();
        if (os === "osx" || os === "macos" || os === "darwin") return "macos";
        if (os === "windows") return "windows";
        return "linux";
    }

    function regionPresets() {
        if (regionMode === "cn") {
            return [
                {
                    id: "wechat",
                    name: qsTr("微信"),
                    subtitle: qsTr("聊天记录与本地媒体文件"),
                    shortTag: qsTr("微"),
                    accent: "#07C160",
                    recommended: true,
                    detectName: "WeChat",
                    detectBundle: "com.tencent.xinWeChat",
                    matchNames: ["\u5fae\u4fe1", "wechat", "weixin", "\u5fae\u4fe1\u6570\u636e"],
                    trustedProcesses: ["WeChat", "Weixin", "WeChatAppEx", "WeChat.exe", "Weixin.exe", "WeChatAppEx.exe", "WeChatPlayer.exe"],
                    pathsByOs: {
                        macos: [
                            "~/Library/Containers/com.tencent.xinWeChat/Data/Library/Application Support/com.tencent.xinWeChat",
                            "~/Library/Containers/com.tencent.xinWeChat/Data/Documents/xwechat_files",
                            "~/Library/Group Containers/5A4RE8SF68.com.tencent.xinWeChat"
                        ],
                        windows: [
                            "~/Documents/WeChat Files",
                            "~/Documents/xwechat_files",
                            "~/AppData/Roaming/Tencent/WeChat",
                            "~/AppData/Roaming/Tencent/xwechat",
                            "D:/WeChat Files",
                            "D:/xwechat_files",
                            "D:/Documents/WeChat Files"
                        ],
                        linux: [
                            "~/.xwechat",
                            "~/Documents/xwechat_files"
                        ]
                    }
                },
                {
                    id: "qq",
                    name: "QQ",
                    subtitle: qsTr("聊天数据库与缓存目录"),
                    shortTag: "QQ",
                    accent: "#12B7F5",
                    recommended: true,
                    detectName: "QQ",
                    detectBundle: "com.tencent.qq",
                    matchNames: ["qq", "qq\u6570\u636e", "qqnt"],
                    trustedProcesses: ["QQ", "QQ.exe", "QQNT", "QQHelper", "QQExternal.exe", "TXPlatform.exe"],
                    pathsByOs: {
                        macos: [
                            "~/Library/Containers/com.tencent.qq/Data/Library/Application Support/QQ",
                            "~/Library/Application Support/QQ"
                        ],
                        windows: [
                            "~/Documents/Tencent Files",
                            "~/AppData/Roaming/Tencent/QQ",
                            "~/AppData/Roaming/Tencent/QQNT",
                            "D:/Tencent Files",
                            "D:/Documents/Tencent Files"
                        ],
                        linux: [
                            "~/.config/QQ"
                        ]
                    }
                },
                {
                    id: "wecom",
                    name: qsTr("企业微信"),
                    subtitle: qsTr("工作消息与企业文件目录"),
                    shortTag: qsTr("企"),
                    accent: "#2B7BF6",
                    recommended: false,
                    detectName: "WXWork",
                    detectBundle: "com.tencent.WeWorkMac",
                    matchNames: ["\u4f01\u4e1a\u5fae\u4fe1", "wecom", "wxwork"],
                    trustedProcesses: ["WXWork", "WXWork.exe", "WeCom", "WXWorkWeb.exe"],
                    pathsByOs: {
                        macos: [
                            "~/Library/Containers/com.tencent.WeWorkMac/Data/Library/Application Support/WXWork",
                            "~/Library/Containers/com.tencent.WeWorkMac/Data/Documents/Profiles"
                        ],
                        windows: [
                            "~/Documents/WXWork",
                            "~/AppData/Roaming/Tencent/WXWork",
                            "D:/WXWork"
                        ],
                        linux: [
                            "~/.config/WXWork"
                        ]
                    }
                },
                {
                    id: "dingtalk",
                    name: qsTr("钉钉"),
                    subtitle: qsTr("办公聊天与本地缓存"),
                    shortTag: qsTr("钉"),
                    accent: "#0089FF",
                    recommended: false,
                    detectName: "DingTalk",
                    detectBundle: "com.alibaba.DingTalkMac",
                    matchNames: ["\u9489\u9489", "dingtalk"],
                    trustedProcesses: ["DingTalk", "DingTalk.exe", "DingTalkLite"],
                    pathsByOs: {
                        macos: [
                            "~/Library/Application Support/DingTalkMac",
                            "~/Library/Containers/com.alibaba.DingTalkMac/Data/Library/Application Support/DingTalkMac"
                        ],
                        windows: [
                            "~/AppData/Roaming/DingTalk",
                            "~/AppData/Local/DingTalk",
                            "~/Documents/DingTalk"
                        ],
                        linux: [
                            "~/.config/DingTalk"
                        ]
                    }
                },
                {
                    id: "feishu",
                    name: qsTr("飞书"),
                    subtitle: qsTr("会话记录与文档缓存"),
                    shortTag: qsTr("飞"),
                    accent: "#00C4A7",
                    recommended: false,
                    detectName: "Feishu",
                    detectBundle: "LarkShell",
                    matchNames: ["\u98de\u4e66", "feishu", "lark"],
                    trustedProcesses: ["Feishu", "Feishu.exe", "Lark", "Lark.exe", "Lark Helper"],
                    pathsByOs: {
                        macos: [
                            "~/Library/Application Support/LarkShell",
                            "~/Library/Application Support/Feishu"
                        ],
                        windows: [
                            "~/AppData/Roaming/LarkShell",
                            "~/AppData/Local/Feishu"
                        ],
                        linux: [
                            "~/.config/LarkShell",
                            "~/.config/Feishu"
                        ]
                    }
                },
                {
                    id: "tim",
                    name: "TIM",
                    subtitle: qsTr("轻聊办公版数据目录"),
                    shortTag: "TIM",
                    accent: "#3B82F6",
                    recommended: false,
                    detectName: "TIM",
                    detectBundle: "com.tencent.tim",
                    matchNames: ["tim"],
                    trustedProcesses: ["TIM", "TIM.exe", "QQExternal.exe"],
                    pathsByOs: {
                        macos: [
                            "~/Library/Containers/com.tencent.tim/Data/Library/Application Support/TIM"
                        ],
                        windows: [
                            "~/AppData/Roaming/Tencent/TIM",
                            "~/Documents/Tencent Files"
                        ],
                        linux: []
                    }
                }
            ];
        }

        return [
            {
                id: "wechat",
                name: "WeChat",
                subtitle: qsTr("聊天记录与本地媒体文件"),
                shortTag: "WC",
                accent: "#07C160",
                recommended: true,
                detectName: "WeChat",
                detectBundle: "com.tencent.xinWeChat",
                matchNames: ["\u5fae\u4fe1", "wechat", "weixin", "\u5fae\u4fe1\u6570\u636e"],
                trustedProcesses: ["WeChat", "Weixin", "WeChatAppEx", "WeChat.exe", "Weixin.exe", "WeChatAppEx.exe"],
                pathsByOs: {
                    macos: [
                        "~/Library/Containers/com.tencent.xinWeChat/Data/Library/Application Support/com.tencent.xinWeChat",
                        "~/Library/Containers/com.tencent.xinWeChat/Data/Documents/xwechat_files",
                        "~/Library/Group Containers/5A4RE8SF68.com.tencent.xinWeChat"
                    ],
                    windows: [
                        "~/Documents/WeChat Files",
                        "~/Documents/xwechat_files",
                        "~/AppData/Roaming/Tencent/WeChat",
                        "~/AppData/Roaming/Tencent/xwechat"
                    ],
                    linux: [
                        "~/.xwechat",
                        "~/Documents/xwechat_files"
                    ]
                }
            },
            {
                id: "x",
                name: "X (Twitter)",
                subtitle: qsTr("客户端本地会话与缓存数据"),
                shortTag: "X",
                accent: "#334155",
                recommended: true,
                detectName: "X",
                detectBundle: "Twitter",
                matchNames: ["x", "x (twitter)", "twitter"],
                trustedProcesses: ["X", "Twitter", "X.exe", "Twitter.exe"],
                pathsByOs: {
                    macos: [
                        "~/Library/Containers/maccatalyst.com.atebits.Tweetie2/Data",
                        "~/Library/Containers/com.twitter.twitter-mac/Data",
                        "~/Library/Application Support/X",
                        "~/Library/Application Support/Twitter"
                    ],
                    windows: [
                        "~/AppData/Local/Packages/9E2F88E3.Twitter_wgeqdk4372fde/LocalState",
                        "~/AppData/Roaming/X",
                        "~/AppData/Local/X",
                        "~/AppData/Roaming/Twitter"
                    ],
                    linux: [
                        "~/.config/X",
                        "~/.config/Twitter"
                    ]
                }
            },
            {
                id: "whatsapp",
                name: "WhatsApp",
                subtitle: qsTr("消息数据库与附件缓存"),
                shortTag: "WA",
                accent: "#25D366",
                recommended: false,
                detectName: "WhatsApp",
                detectBundle: "net.whatsapp.WhatsApp",
                matchNames: ["whatsapp"],
                trustedProcesses: ["WhatsApp", "WhatsApp.exe", "WhatsApp Helper"],
                pathsByOs: {
                    macos: [
                        "~/Library/Group Containers/group.net.whatsapp.WhatsApp.shared",
                        "~/Library/Containers/net.whatsapp.WhatsApp/Data",
                        "~/Library/Application Support/WhatsApp"
                    ],
                    windows: [
                        "~/AppData/Local/Packages/5319275A.WhatsAppDesktop_cv1g1gvanyjgm/LocalState",
                        "~/AppData/Roaming/WhatsApp"
                    ],
                    linux: [
                        "~/.config/WhatsApp"
                    ]
                }
            },
            {
                id: "telegram",
                name: "Telegram",
                subtitle: qsTr("本地会话密钥 (tdata) 与缓存"),
                shortTag: "TG",
                accent: "#2AABEE",
                recommended: false,
                detectName: "Telegram",
                detectBundle: "ru.keepcoder.Telegram",
                matchNames: ["telegram", "telegram desktop"],
                trustedProcesses: ["Telegram", "Telegram.exe", "Telegram Lite", "Telegram Desktop"],
                pathsByOs: {
                    macos: [
                        "~/Library/Group Containers/6N38VWS5BX.ru.keepcoder.Telegram",
                        "~/Library/Application Support/Telegram Desktop",
                        "~/Library/Containers/ru.keepcoder.Telegram/Data"
                    ],
                    windows: [
                        "~/AppData/Roaming/Telegram Desktop/tdata",
                        "~/AppData/Roaming/Telegram Desktop"
                    ],
                    linux: [
                        "~/.local/share/TelegramDesktop/tdata"
                    ]
                }
            },
            {
                id: "discord",
                name: "Discord",
                subtitle: qsTr("登录凭据缓存与本地配置"),
                shortTag: "DC",
                accent: "#5865F2",
                recommended: false,
                detectName: "Discord",
                detectBundle: "discord",
                matchNames: ["discord"],
                trustedProcesses: ["Discord", "Discord.exe", "Discord Helper", "DiscordPTB", "DiscordCanary"],
                pathsByOs: {
                    macos: [
                        "~/Library/Application Support/discord"
                    ],
                    windows: [
                        "~/AppData/Roaming/discord"
                    ],
                    linux: [
                        "~/.config/discord"
                    ]
                }
            },
            {
                id: "slack",
                name: "Slack",
                subtitle: qsTr("工作区会话与本地缓存"),
                shortTag: "SL",
                accent: "#E01E5A",
                recommended: false,
                detectName: "Slack",
                detectBundle: "com.tinyspeck.slackmacgap",
                matchNames: ["slack"],
                trustedProcesses: ["Slack", "Slack.exe", "Slack Helper"],
                pathsByOs: {
                    macos: [
                        "~/Library/Application Support/Slack",
                        "~/Library/Containers/com.tinyspeck.slackmacgap/Data/Library/Application Support/Slack"
                    ],
                    windows: [
                        "~/AppData/Roaming/Slack"
                    ],
                    linux: [
                        "~/.config/Slack"
                    ]
                }
            },
            {
                id: "signal",
                name: "Signal",
                subtitle: qsTr("加密消息库与本地配置"),
                shortTag: "SG",
                accent: "#3A76F0",
                recommended: false,
                detectName: "Signal",
                detectBundle: "Signal",
                matchNames: ["signal"],
                trustedProcesses: ["Signal", "Signal.exe", "Signal Helper"],
                pathsByOs: {
                    macos: [
                        "~/Library/Application Support/Signal"
                    ],
                    windows: [
                        "~/AppData/Roaming/Signal"
                    ],
                    linux: [
                        "~/.config/Signal"
                    ]
                }
            }
        ];
    }

    // Custom MIPO-styled button
    component GuardBtn: Rectangle {
        id: btn
        property string text: ""
        property string variant: "secondary" // "primary" | "secondary" | "danger" | "ghost" | "chip"
        property bool active: false
        property bool enabled: true
        property int heightPx: 32
        property int fontPx: 12
        property int radiusPx: 8
        signal clicked()

        implicitHeight: heightPx
        implicitWidth: Math.max(btnLabel.implicitWidth + 22, 60)
        radius: radiusPx
        opacity: enabled ? 1.0 : 0.45

        readonly property bool hovered: btnMouse.containsMouse && enabled
        readonly property bool pressed: btnMouse.pressed && enabled

        color: {
            if (variant === "primary") {
                return pressed ? root.themeColors.accent : (hovered ? root.themeColors.accentHover : root.themeColors.accent);
            }
            if (variant === "danger") {
                return hovered ? root.themeColors.danger : root.themeColors.dangerSoft;
            }
            if (variant === "ghost") {
                return hovered ? root.themeColors.hover : "transparent";
            }
            if (variant === "chip") {
                if (active) return root.themeColors.accentSoft;
                return hovered ? root.themeColors.hover : root.themeColors.card;
            }
            return hovered ? root.themeColors.hover : root.themeColors.cardAlt;
        }
        border.width: variant === "primary" || variant === "ghost" ? 0 : 1
        border.color: {
            if (variant === "danger") return root.themeColors.danger;
            if (variant === "chip" && active) return root.themeColors.accentBorder;
            return hovered ? root.themeColors.borderStrong : root.themeColors.border;
        }

        Behavior on color { ColorAnimation { duration: 120 } }

        Label {
            id: btnLabel
            anchors.centerIn: parent
            text: btn.text
            font.pixelSize: btn.fontPx
            font.weight: (btn.variant === "primary" || btn.active) ? Font.DemiBold : Font.Medium
            color: {
                if (btn.variant === "primary") return "#FFFFFF";
                if (btn.variant === "danger") return btn.hovered ? "#FFFFFF" : root.themeColors.danger;
                if (btn.variant === "chip" && btn.active) return root.themeColors.accentBright;
                if (btn.variant === "ghost") return root.themeColors.muted;
                return root.themeColors.text;
            }
        }

        MouseArea {
            id: btnMouse
            anchors.fill: parent
            hoverEnabled: true
            enabled: btn.enabled
            cursorShape: btn.enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
            onClicked: btn.clicked()
        }
    }

    component GuardInput: TextField {
        id: inp
        implicitHeight: 34
        leftPadding: 10
        rightPadding: 10
        font.pixelSize: 12
        color: root.themeColors.text
        placeholderTextColor: root.themeColors.muted
        selectionColor: root.themeColors.accentSoft
        selectedTextColor: root.themeColors.text
        background: Rectangle {
            radius: 8
            color: root.themeColors.cardAlt
            border.width: inp.activeFocus ? 1 : 1
            border.color: inp.activeFocus ? root.themeColors.accentBright : root.themeColors.border
        }
    }

    component GuardSwitch: Rectangle {
        id: sw
        property bool checked: false
        property string labelText: ""
        signal toggled(bool checked)

        implicitHeight: 26
        implicitWidth: swRow.implicitWidth
        color: "transparent"

        RowLayout {
            id: swRow
            anchors.verticalCenter: parent.verticalCenter
            spacing: 6
            Rectangle {
                width: 36
                height: 20
                radius: 10
                color: sw.checked ? root.themeColors.accent : root.themeColors.borderStrong
                Behavior on color { ColorAnimation { duration: 140 } }
                Rectangle {
                    width: 14
                    height: 14
                    radius: 7
                    y: 3
                    x: sw.checked ? 19 : 3
                    color: "#FFFFFF"
                    Behavior on x { NumberAnimation { duration: 140; easing.type: Easing.OutCubic } }
                }
            }
            Label {
                visible: sw.labelText.length > 0
                text: sw.labelText
                font.pixelSize: 11
                font.weight: Font.Medium
                color: sw.checked ? root.themeColors.accentBright : root.themeColors.muted
            }
        }

        MouseArea {
            anchors.fill: parent
            cursorShape: Qt.PointingHandCursor
            onClicked: sw.toggled(!sw.checked)
        }
    }

    function toList(val) {
        if (!val || typeof val !== "object" || typeof val.length !== "number") return [];
        var out = [];
        for (var i = 0; i < val.length; i++) out.push(val[i]);
        return out;
    }

    property int _refreshGen: 0
    property int _probeGen: 0
    property int _appsScanGen: 0

    function refreshStatusOnly() {
        if (!ctl || root._unloading) return;
        var gen = root._refreshGen;
        if (typeof ctl.statusAsync === "function") {
            ctl.statusAsync(function(res) {
                if (root._unloading || gen !== root._refreshGen) return;
                if (res && !res.errorCode) root.statusInfo = res;
            });
            return;
        }
        statusInfo = ctl.status();
    }

    function refreshRulesOnly() {
        if (!ctl || root._unloading) return;
        var gen = root._refreshGen;
        if (typeof ctl.statusAsync === "function" && typeof ctl.listRulesAsync === "function") {
            ctl.statusAsync(function(res) {
                if (root._unloading || gen !== root._refreshGen) return;
                if (res && !res.errorCode) root.statusInfo = res;
            });
            ctl.listRulesAsync(function(list) {
                if (root._unloading || gen !== root._refreshGen) return;
                root.rules = toList(list);
            });
            return;
        }
        statusInfo = ctl.status();
        rules = toList(ctl.listRules());
    }

    function refreshAlertsOnly() {
        if (!ctl || root._unloading) return;
        var gen = root._refreshGen;
        var filterCopy = alertStatusFilter;
        if (typeof ctl.statusAsync === "function" && typeof ctl.listAlertsAsync === "function") {
            ctl.statusAsync(function(res) {
                if (root._unloading || gen !== root._refreshGen) return;
                if (res && !res.errorCode) root.statusInfo = res;
            });
            ctl.listAlertsAsync("all", filterCopy, function(list) {
                if (root._unloading || gen !== root._refreshGen) return;
                root.alerts = toList(list);
            });
            return;
        }
        statusInfo = ctl.status();
        alerts = toList(ctl.listAlerts("all", filterCopy));
    }

    function refreshAll() {
        if (!ctl || root._unloading) return;
        var gen = ++root._refreshGen;
        var filterCopy = alertStatusFilter;
        if (typeof ctl.statusAsync === "function" && typeof ctl.listRulesAsync === "function"
            && typeof ctl.listAlertsAsync === "function" && typeof ctl.platformSecurityPostureAsync === "function") {
            ctl.statusAsync(function(res) {
                if (root._unloading || gen !== root._refreshGen) return;
                if (res && !res.errorCode) root.statusInfo = res;
            });
            ctl.listRulesAsync(function(list) {
                if (root._unloading || gen !== root._refreshGen) return;
                root.rules = toList(list);
            });
            ctl.listAlertsAsync("all", filterCopy, function(list) {
                if (root._unloading || gen !== root._refreshGen) return;
                root.alerts = toList(list);
            });
            ctl.platformSecurityPostureAsync(function(posture) {
                if (root._unloading || gen !== root._refreshGen) return;
                root.postureItems = (posture && posture.items) ? toList(posture.items) : [];
            });
            return;
        }
        statusInfo = ctl.status();
        rules = toList(ctl.listRules());
        alerts = toList(ctl.listAlerts("all", filterCopy));
        var posture = ctl.platformSecurityPosture();
        postureItems = (posture && posture.items) ? toList(posture.items) : [];
    }

    function setPathBusy(pathStr, opName) {
        var next = Object.assign({}, busyPaths);
        if (opName) next[pathStr] = opName;
        else delete next[pathStr];
        busyPaths = next;
    }

    function pathBusyOp(pathStr) {
        return (busyPaths && busyPaths[pathStr]) ? String(busyPaths[pathStr]) : "";
    }

    function runPathPermissionOp(rawPath, opKind) {
        if (!ctl) return;
        var targetPath = String(rawPath || "");
        if (!targetPath || pathBusyOp(targetPath).length > 0) return;
        setPathBusy(targetPath, opKind);
        var done = function(res) {
            setPathBusy(targetPath, "");
            if (res && res.ok) {
                if (opKind === "harden") setNotice(qsTr("已收紧为仅当前用户可访问：") + targetPath);
                else if (opKind === "readonly") setNotice(qsTr("已开启只读锁：") + targetPath);
                else setNotice(qsTr("已恢复默认权限：") + targetPath);
            } else {
                var fallback = opKind === "harden"
                    ? qsTr("收紧权限失败")
                    : (opKind === "readonly" ? qsTr("开启只读锁失败") : qsTr("恢复权限失败"));
                setError((res && res.message) || fallback);
            }
            refreshRulesOnly();
        };
        if (opKind === "restore") {
            if (typeof ctl.restorePathPermissionsAsync === "function") {
                ctl.restorePathPermissionsAsync(targetPath, done);
            } else {
                done(ctl.restorePathPermissions(targetPath));
            }
        } else {
            var ro = (opKind === "readonly");
            if (typeof ctl.hardenPathPermissionsAsync === "function") {
                ctl.hardenPathPermissionsAsync(targetPath, ro, done);
            } else {
                done(ctl.hardenPathPermissions(targetPath, ro));
            }
        }
    }

    function filterCleanSystemApps(raw) {
        var arr = toList(raw);
        var out = [];
        for (var i = 0; i < arr.length; i++) {
            var it = arr[i];
            if (!it) continue;
            var nm = String(it.name || "").trim();
            if (!nm || nm.indexOf("\uFFFD") >= 0) continue;
            out.push(it);
        }
        return out;
    }

    function refreshSystemApps() {
        if (!ctl || root._unloading) return;
        var gen = ++root._appsScanGen;
        if (typeof ctl.scanLocalSystemAppsAsync === "function") {
            ctl.scanLocalSystemAppsAsync(function(list) {
                if (root._unloading || gen !== root._appsScanGen) return;
                root.systemApps = filterCleanSystemApps(list);
            });
            return;
        }
        if (typeof ctl.scanLocalSystemApps === "function") {
            systemApps = filterCleanSystemApps(ctl.scanLocalSystemApps());
        } else {
            systemApps = [];
        }
    }

    function probeRegionPresets() {
        if (!ctl || root._unloading) return;
        var gen = ++root._probeGen;
        probingPresets = true;
        var osKey = currentOsKey();
        var presets = regionPresets();
        if (typeof ctl.inspectPathSecurityAsync !== "function" || typeof ctl.suggestAppDataDirsAsync !== "function") {
            var nextMapSync = Object.assign({}, detectedPathsByPreset);
            for (var si = 0; si < presets.length; si++) {
                if (root._unloading || gen !== root._probeGen) return;
                var sp0 = presets[si];
                var found0 = [];
                var seen0 = {};
                var cands0 = (sp0.pathsByOs && sp0.pathsByOs[osKey]) ? sp0.pathsByOs[osKey] : [];
                for (var sj = 0; sj < cands0.length; sj++) {
                    var sec0 = ctl.inspectPathSecurity(cands0[sj]);
                    if (sec0 && sec0.exists === true && sec0.path) {
                        var canon0 = String(sec0.path);
                        if (!seen0[canon0]) { seen0[canon0] = true; found0.push(canon0); }
                    }
                }
                if (found0.length === 0 && sp0.detectName) {
                    var suggested0 = toList(ctl.suggestAppDataDirs(sp0.detectName, sp0.detectBundle || sp0.detectName));
                    for (var sk = 0; sk < suggested0.length; sk++) {
                        var sug0 = suggested0[sk];
                        if (sug0 && sug0.exists === true && sug0.path) {
                            var sc0 = String(sug0.path);
                            if (!seen0[sc0]) { seen0[sc0] = true; found0.push(sc0); }
                        }
                    }
                }
                nextMapSync[sp0.id] = found0;
            }
            detectedPathsByPreset = nextMapSync;
            probingPresets = false;
            return;
        }

        if (presets.length === 0) {
            probingPresets = false;
            return;
        }
        var nextMap = Object.assign({}, detectedPathsByPreset);
        var remainingPresets = presets.length;
        function finalizePreset(presetId, foundList) {
            if (root._unloading || gen !== root._probeGen) return;
            nextMap[presetId] = foundList;
            remainingPresets -= 1;
            if (remainingPresets <= 0) {
                root.detectedPathsByPreset = Object.assign({}, nextMap);
                root.probingPresets = false;
            }
        }
        function probeSinglePreset(p) {
            var cands = (p.pathsByOs && p.pathsByOs[osKey]) ? p.pathsByOs[osKey] : [];
            var found = [];
            var seen = {};
            var idx = 0;
            function stepCand() {
                if (root._unloading || gen !== root._probeGen) return;
                if (idx < cands.length) {
                    var candPath = cands[idx++];
                    ctl.inspectPathSecurityAsync(candPath, function(sec) {
                        if (root._unloading || gen !== root._probeGen) return;
                        if (sec && sec.exists === true && sec.path) {
                            var canon = String(sec.path);
                            if (!seen[canon]) { seen[canon] = true; found.push(canon); }
                        }
                        stepCand();
                    });
                    return;
                }
                if (found.length === 0 && p.detectName) {
                    ctl.suggestAppDataDirsAsync(p.detectName, p.detectBundle || p.detectName, function(suggested) {
                        if (root._unloading || gen !== root._probeGen) return;
                        var arr = toList(suggested);
                        for (var k = 0; k < arr.length; k++) {
                            var sp = arr[k];
                            if (sp && sp.exists === true && sp.path) {
                                var sc = String(sp.path);
                                if (!seen[sc]) { seen[sc] = true; found.push(sc); }
                            }
                        }
                        finalizePreset(p.id, found);
                    });
                    return;
                }
                finalizePreset(p.id, found);
            }
            stepCand();
        }
        for (var i = 0; i < presets.length; i++) {
            probeSinglePreset(presets[i]);
        }
    }

    function presetDetectedPaths(presetId) {
        var list = detectedPathsByPreset[presetId];
        return list && list.length ? list : [];
    }

    function findRuleForPreset(preset) {
        if (!preset) return null;
        var detected = presetDetectedPaths(preset.id);
        for (var i = 0; i < rules.length; i++) {
            var r = rules[i];
            if (!r) continue;
            var rName = String(r.name || "").trim().toLowerCase();
            if (preset.name && rName === String(preset.name).trim().toLowerCase()) return r;
            if (preset.matchNames) {
                for (var m = 0; m < preset.matchNames.length; m++) {
                    if (rName === String(preset.matchNames[m]).toLowerCase()) return r;
                }
            }
            if (detected.length > 0 && r.paths) {
                var rPaths = toList(r.paths);
                for (var rp = 0; rp < rPaths.length; rp++) {
                    for (var dp = 0; dp < detected.length; dp++) {
                        if (String(rPaths[rp]) === String(detected[dp])) return r;
                    }
                }
            }
        }
        return null;
    }

    function ensureMonitoringActive() {
        if (!ctl) return;
        if (!statusInfo || !statusInfo.monitoring) {
            ctl.startMonitoring(2000);
        }
    }

    function protectPreset(preset, explicitPath) {
        if (!ctl || !preset) return;
        var existing = findRuleForPreset(preset);
        if (existing) {
            if (!existing.enabled) {
                ctl.setRuleEnabled(existing.id, true);
                ensureMonitoringActive();
                setNotice(qsTr("已重新开启守护：") + preset.name);
                refreshAll();
            }
            return;
        }
        var paths = explicitPath ? [explicitPath] : presetDetectedPaths(preset.id);
        if (paths.length === 0) {
            pendingPickPreset = preset;
            protectFolderDialog.title = qsTr("选择「") + preset.name + qsTr("」的数据目录");
            protectFolderDialog.open();
            return;
        }
        var res = ctl.addRule({
            name: preset.name,
            paths: paths,
            trustedProcesses: preset.trustedProcesses || [],
            enabled: true
        });
        if (res && res.ok) {
            ensureMonitoringActive();
            setNotice(qsTr("已开启守护：") + preset.name);
            refreshAll();
        } else {
            setError((res && res.message) || qsTr("开启守护失败"));
        }
    }

    function protectRecommendedApps() {
        if (!ctl) return;
        var presets = regionPresets();
        var targets = [];
        for (var i = 0; i < presets.length; i++) {
            if (presets[i].recommended) targets.push(presets[i]);
        }
        var protectedNames = [];
        var missingNames = [];
        for (var j = 0; j < targets.length; j++) {
            var p = targets[j];
            var existing = findRuleForPreset(p);
            if (existing) {
                if (!existing.enabled) ctl.setRuleEnabled(existing.id, true);
                protectedNames.push(p.name);
                continue;
            }
            var paths = presetDetectedPaths(p.id);
            if (paths.length > 0) {
                var res = ctl.addRule({
                    name: p.name,
                    paths: paths,
                    trustedProcesses: p.trustedProcesses || [],
                    enabled: true
                });
                if (res && res.ok) protectedNames.push(p.name);
            } else {
                missingNames.push(p.name);
            }
        }
        // In global mode, if neither WeChat nor X was locally installed, also protect other detected social apps
        if (protectedNames.length === 0 && regionMode === "global") {
            for (var k = 0; k < presets.length; k++) {
                var gp = presets[k];
                if (gp.recommended) continue;
                var gPaths = presetDetectedPaths(gp.id);
                if (gPaths.length > 0 && !findRuleForPreset(gp)) {
                    var gRes = ctl.addRule({
                        name: gp.name,
                        paths: gPaths,
                        trustedProcesses: gp.trustedProcesses || [],
                        enabled: true
                    });
                    if (gRes && gRes.ok) protectedNames.push(gp.name);
                }
            }
        }
        if (protectedNames.length > 0) {
            ensureMonitoringActive();
            var msg = qsTr("已一键开启守护：") + protectedNames.join("、");
            if (missingNames.length > 0) {
                msg += qsTr("（未在默认路径找到：") + missingNames.join("、") + qsTr("，可点击卡片手动选目录）");
            }
            setNotice(msg);
            refreshAll();
        } else {
            setError(qsTr("未在默认位置检测到对应软件的数据目录，请点击下方卡片手动选择文件夹"));
        }
    }

    function allRecommendedProtected() {
        var presets = regionPresets();
        var recCount = 0;
        var doneCount = 0;
        for (var i = 0; i < presets.length; i++) {
            if (!presets[i].recommended) continue;
            recCount += 1;
            var r = findRuleForPreset(presets[i]);
            if (r && r.enabled) doneCount += 1;
        }
        return recCount > 0 && doneCount === recCount;
    }

    function quickProtectInstalledApp(appObj) {
        if (!ctl || !appObj) return;
        var appName = String(appObj.name || appObj.processName || "").trim();
        var proc = String(appObj.processName || appName).trim();
        if (!appName) return;
        var dirs = toList(ctl.suggestAppDataDirs(appName, proc));
        var validPaths = [];
        for (var i = 0; i < dirs.length; i++) {
            if (dirs[i] && dirs[i].exists === true && dirs[i].path) {
                validPaths.push(String(dirs[i].path));
            }
        }
        if (validPaths.length > 0) {
            var res = ctl.addRule({
                name: appName,
                paths: validPaths,
                trustedProcesses: proc ? [proc] : [],
                enabled: true
            });
            if (res && res.ok) {
                ensureMonitoringActive();
                setNotice(qsTr("已自动识别路径并开启守护：") + appName);
                refreshAll();
                return;
            }
        }
        pendingPickPreset = {
            id: "custom-" + appName,
            name: appName,
            trustedProcesses: proc ? [proc] : []
        };
        protectFolderDialog.title = qsTr("选择「") + appName + qsTr("」的数据目录");
        protectFolderDialog.open();
    }

    function shortPathLabel(rawPath) {
        var s = String(rawPath || "").trim();
        if (!s) return "";
        var segs = s.split(/[\\/]+/).filter(function(x) { return x.length > 0; });
        if (segs.length <= 2) return s;
        return "…/" + segs[segs.length - 2] + "/" + segs[segs.length - 1];
    }

    function filteredSystemApps() {
        var q = appSearchQuery.trim().toLowerCase();
        var out = [];
        for (var i = 0; i < systemApps.length; i++) {
            var a = systemApps[i];
            if (!a) continue;
            if (!q || String(a.name || "").toLowerCase().indexOf(q) >= 0 || String(a.processName || "").toLowerCase().indexOf(q) >= 0) {
                out.push(a);
                if (out.length >= 20) break;
            }
        }
        return out;
    }

    function setNotice(msg) {
        errorText = "";
        noticeText = String(msg || "");
    }

    function setError(msg) {
        noticeText = "";
        errorText = String(msg || "");
    }

    function submitManualRule() {
        if (!ctl) return;
        var trustedList = [];
        var parts = draftTrusted.split(/[,，;\n]+/);
        for (var i = 0; i < parts.length; i++) {
            var tok = parts[i].trim();
            if (tok.length > 0) trustedList.push(tok);
        }
        var res = ctl.addRule({
            name: draftName.trim(),
            path: draftPath.trim(),
            trustedProcesses: trustedList,
            enabled: true
        });
        if (res && res.ok) {
            ensureMonitoringActive();
            setNotice(qsTr("已添加受保护目标：") + draftName.trim());
            draftName = "";
            draftPath = "";
            draftTrusted = "";
            refreshAll();
        } else {
            setError((res && res.message) || qsTr("添加保护规则失败"));
        }
    }

    function formatShortTime(iso) {
        var s = String(iso || "");
        if (s.length >= 19) return s.slice(11, 19);
        return s || qsTr("尚未扫描");
    }

    function alertStatusText(st) {
        if (st === "active") return qsTr("待处理");
        if (st === "terminated") return qsTr("已终止");
        if (st === "trusted") return qsTr("已信任");
        if (st === "dismissed") return qsTr("已忽略");
        return String(st || "");
    }

    function accessKindText(k) {
        if (k === "debugger_suspect") return qsTr("可疑调试/内存转储工具");
        return qsTr("外部进程读取文件句柄");
    }

    Connections {
        target: root.ctl
        function onStateChanged() { root.refreshStatusOnly(); }
        function onRulesChanged() { root.refreshRulesOnly(); }
        function onAlertsChanged() { root.refreshAlertsOnly(); }
    }

    FolderDialog {
        id: protectFolderDialog
        title: qsTr("选择要保护的软件数据目录")
        onAccepted: {
            var local = (typeof appRegistry !== "undefined" && appRegistry && appRegistry.urlToLocalPath)
                ? appRegistry.urlToLocalPath(selectedFolder.toString())
                : selectedFolder.toString().replace(/^file:\/\//, "");
            if (root.pendingPickPreset) {
                var target = root.pendingPickPreset;
                root.pendingPickPreset = null;
                root.protectPreset(target, local);
                return;
            }
            root.draftPath = local;
            if (!root.draftName.trim()) {
                var segs = local.split(/[\\/]+/).filter(function(x) { return x.length > 0; });
                if (segs.length > 0) root.draftName = segs[segs.length - 1];
            }
        }
        onRejected: {
            root.pendingPickPreset = null;
        }
    }

    FileDialog {
        id: protectFileDialog
        title: qsTr("选择要保护的敏感配置文件")
        onAccepted: {
            var local = (typeof appRegistry !== "undefined" && appRegistry && appRegistry.urlToLocalPath)
                ? appRegistry.urlToLocalPath(selectedFile.toString())
                : selectedFile.toString().replace(/^file:\/\//, "");
            root.draftPath = local;
            if (!root.draftName.trim()) {
                var segs = local.split(/[\\/]+/).filter(function(x) { return x.length > 0; });
                if (segs.length > 0) root.draftName = segs[segs.length - 1];
            }
        }
    }

    FileDialog {
        id: exportReportDialog
        title: qsTr("导出应用守护安全审计报告 (JSON)")
        fileMode: FileDialog.SaveFile
        defaultSuffix: "json"
        nameFilters: [qsTr("JSON 审计报告 (*.json)")]
        onAccepted: {
            if (!root.ctl) return;
            var res = root.ctl.exportAuditReport(selectedFile.toString());
            if (res && res.ok) root.setNotice(qsTr("审计报告已导出：") + String(res.path || ""));
            else root.setError((res && res.message) || qsTr("导出审计报告失败"));
        }
    }

    property bool _unloading: false
    function cleanupBeforeUnload() {
        root._unloading = true;
        root._refreshGen++;
        root._probeGen++;
        root._appsScanGen++;
        if (ctl && typeof ctl.clearPendingCallbacks === "function") {
            ctl.clearPendingCallbacks();
        }
    }
    Component.onCompleted: {
        Qt.callLater(function() {
            if (root._unloading) return;
            refreshAll();
            probeRegionPresets();
            refreshSystemApps();
        });
    }
    Component.onDestruction: cleanupBeforeUnload()

    Connections {
        target: typeof localeManager !== "undefined" ? localeManager : null
        ignoreUnknownSignals: true
        function onLanguageChanged() {
            if (!root.userPickedRegion) {
                root.regionMode = root.detectDefaultRegion();
            }
            root.refreshAll();
            root.probeRegionPresets();
        }
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 18
        spacing: 12

        // Compact Top Header Bar (status + region switcher + primary controls)
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 62
            radius: 14
            color: root.themeColors.card
            border.width: 1
            border.color: root.statusInfo.monitoring ? root.themeColors.accentBorder : root.themeColors.border

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 14
                anchors.rightMargin: 14
                spacing: 12

                Rectangle {
                    Layout.preferredWidth: 38
                    Layout.preferredHeight: 38
                    radius: 10
                    color: root.statusInfo.monitoring ? root.themeColors.accent : root.themeColors.accentSoft
                    border.width: 1
                    border.color: root.themeColors.accentBorder
                    Canvas {
                        anchors.centerIn: parent
                        width: 20
                        height: 20
                        renderTarget: Canvas.Image
                        renderStrategy: Canvas.Immediate
                        property color strokeColor: root.statusInfo.monitoring ? "#FFFFFF" : root.themeColors.accentBright
                        onStrokeColorChanged: requestPaint()
                        onPaint: {
                            var ctx = getContext("2d");
                            ctx.clearRect(0, 0, width, height);
                            ctx.strokeStyle = strokeColor;
                            ctx.lineWidth = 2;
                            ctx.lineJoin = "round";
                            ctx.lineCap = "round";
                            ctx.beginPath();
                            ctx.moveTo(10, 2);
                            ctx.lineTo(16.5, 4.5);
                            ctx.lineTo(16.5, 10);
                            ctx.quadraticCurveTo(16.5, 15, 10, 18);
                            ctx.quadraticCurveTo(3.5, 15, 3.5, 10);
                            ctx.lineTo(3.5, 4.5);
                            ctx.closePath();
                            ctx.stroke();
                            ctx.beginPath();
                            ctx.moveTo(7.2, 10.2);
                            ctx.lineTo(9.2, 12.2);
                            ctx.lineTo(13, 8);
                            ctx.stroke();
                        }
                    }
                }

                ColumnLayout {
                    spacing: 2
                    Layout.fillWidth: true
                    RowLayout {
                        spacing: 8
                        Label {
                            text: qsTr("应用守护")
                            color: root.themeColors.text
                            font.pixelSize: 15
                            font.bold: true
                        }
                        Rectangle {
                            radius: 999
                            color: root.statusInfo.monitoring ? root.themeColors.accentSoft : root.themeColors.surfaceMuted
                            border.width: 1
                            border.color: root.statusInfo.monitoring ? root.themeColors.accentBorder : root.themeColors.border
                            implicitHeight: 22
                            implicitWidth: guardStatusRow.implicitWidth + 14
                            RowLayout {
                                id: guardStatusRow
                                anchors.centerIn: parent
                                spacing: 5
                                Rectangle {
                                    width: 6
                                    height: 6
                                    radius: 3
                                    color: root.statusInfo.monitoring ? root.themeColors.accentBright : root.themeColors.muted
                                }
                                Label {
                                    text: root.statusInfo.monitoring
                                        ? (qsTr("守护中 · ") + Number(root.statusInfo.enabledRuleCount || 0) + qsTr(" 个应用"))
                                        : qsTr("待开启")
                                    color: root.statusInfo.monitoring ? root.themeColors.accentBright : root.themeColors.muted
                                    font.pixelSize: 11
                                    font.bold: true
                                }
                            }
                        }
                        Rectangle {
                            visible: Number(root.statusInfo.activeAlertCount || 0) > 0
                            radius: 999
                            color: root.themeColors.dangerSoft
                            border.width: 1
                            border.color: root.themeColors.danger
                            implicitHeight: 22
                            implicitWidth: alertPillLbl.implicitWidth + 14
                            Label {
                                id: alertPillLbl
                                anchors.centerIn: parent
                                text: Number(root.statusInfo.activeAlertCount || 0) + qsTr(" 条待处理告警")
                                color: root.themeColors.danger
                                font.pixelSize: 11
                                font.bold: true
                            }
                            MouseArea {
                                anchors.fill: parent
                                cursorShape: Qt.PointingHandCursor
                                onClicked: root.activeTab = 1
                            }
                        }
                    }
                    Label {
                        text: qsTr("选择需要保护的聊天与社交软件，自动识别数据目录并拦截未授权访问")
                        color: root.themeColors.muted
                        font.pixelSize: 11
                        elide: Text.ElideRight
                        Layout.fillWidth: true
                    }
                }

                // Region Switcher: Domestic (国内) vs Global (海外)
                Rectangle {
                    radius: 9
                    color: root.themeColors.surfaceMuted
                    border.width: 1
                    border.color: root.themeColors.border
                    implicitHeight: 32
                    implicitWidth: regionRow.implicitWidth + 6

                    RowLayout {
                        id: regionRow
                        anchors.centerIn: parent
                        spacing: 3
                        Repeater {
                            model: [
                                { id: "cn", label: qsTr("国内") },
                                { id: "global", label: qsTr("海外") }
                            ]
                            delegate: Rectangle {
                                required property var modelData
                                readonly property bool picked: root.regionMode === modelData.id
                                radius: 7
                                implicitHeight: 26
                                implicitWidth: regLbl.implicitWidth + 18
                                color: picked ? root.themeColors.card : (regMa.containsMouse ? root.themeColors.hover : "transparent")
                                border.width: picked ? 1 : 0
                                border.color: root.themeColors.accentBorder

                                Label {
                                    id: regLbl
                                    anchors.centerIn: parent
                                    text: modelData.label
                                    font.pixelSize: 12
                                    font.weight: picked ? Font.DemiBold : Font.Medium
                                    color: picked ? root.themeColors.accentBright : root.themeColors.muted
                                }

                                MouseArea {
                                    id: regMa
                                    anchors.fill: parent
                                    hoverEnabled: true
                                    cursorShape: Qt.PointingHandCursor
                                    onClicked: {
                                        root.userPickedRegion = true;
                                        if (root.regionMode !== modelData.id) {
                                            root.regionMode = modelData.id;
                                            root.probeRegionPresets();
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                GuardBtn {
                    variant: root.statusInfo.monitoring ? "secondary" : "primary"
                    heightPx: 32
                    text: root.statusInfo.monitoring ? qsTr("暂停守护") : qsTr("开启守护")
                    onClicked: {
                        if (!root.ctl) return;
                        if (root.statusInfo.monitoring) {
                            root.ctl.stopMonitoring();
                            root.setNotice(qsTr("已暂停后台实时监测"));
                        } else {
                            if (root.rules.length === 0) {
                                root.protectRecommendedApps();
                                return;
                            }
                            root.ctl.startMonitoring(2000);
                            root.setNotice(qsTr("实时守护已开启（每 2 秒自动巡检受保护目录）"));
                        }
                        root.refreshAll();
                    }
                }

                GuardBtn {
                    variant: "secondary"
                    heightPx: 32
                    text: qsTr("立即扫描")
                    onClicked: {
                        if (!root.ctl) return;
                        var res = root.ctl.scanNow();
                        var n = Number((res && res.newAlerts) || 0);
                        root.setNotice(n > 0 ? (qsTr("本次扫描发现 ") + n + qsTr(" 条新的未授权访问告警！")) : qsTr("扫描完成，暂未发现未授权访问"));
                        root.refreshAll();
                    }
                }
            }
        }

        // Notice / Error banner
        Rectangle {
            visible: root.noticeText.length > 0 || root.errorText.length > 0
            Layout.fillWidth: true
            implicitHeight: bannerRow.implicitHeight + 14
            radius: 10
            color: root.errorText.length > 0 ? root.themeColors.dangerSoft : root.themeColors.accentSoft
            border.width: 1
            border.color: root.errorText.length > 0 ? root.themeColors.danger : root.themeColors.accentBorder
            RowLayout {
                id: bannerRow
                anchors.fill: parent
                anchors.leftMargin: 12
                anchors.rightMargin: 8
                spacing: 8
                Rectangle {
                    width: 7
                    height: 7
                    radius: 4
                    color: root.errorText.length > 0 ? root.themeColors.danger : root.themeColors.accentBright
                }
                Label {
                    Layout.fillWidth: true
                    wrapMode: Text.Wrap
                    text: root.errorText.length > 0 ? root.errorText : root.noticeText
                    color: root.errorText.length > 0 ? root.themeColors.danger : root.themeColors.accentBright
                    font.pixelSize: 12
                    font.weight: Font.Medium
                }
                GuardBtn {
                    variant: "ghost"
                    heightPx: 24
                    implicitWidth: 26
                    text: "✕"
                    onClicked: { root.noticeText = ""; root.errorText = ""; }
                }
            }
        }

        // Segmented Workspace Tab Bar
        RowLayout {
            Layout.fillWidth: true
            spacing: 10

            Rectangle {
                radius: 10
                color: root.themeColors.surfaceMuted
                border.width: 1
                border.color: root.themeColors.border
                implicitHeight: 36
                implicitWidth: segRow.implicitWidth + 8

                RowLayout {
                    id: segRow
                    anchors.centerIn: parent
                    spacing: 4

                    Repeater {
                        model: [
                            {idx: 0, label: qsTr("应用保护"), count: root.rules.length, showCount: root.rules.length > 0},
                            {idx: 1, label: qsTr("安全告警"), count: Number(root.statusInfo.activeAlertCount || 0), showCount: true},
                            {idx: 2, label: qsTr("防护说明"), count: 0, showCount: false}
                        ]
                        delegate: Rectangle {
                            id: segTab
                            required property var modelData
                            readonly property bool selected: root.activeTab === modelData.idx
                            radius: 7
                            implicitHeight: 28
                            implicitWidth: segTabRow.implicitWidth + 20
                            color: selected ? root.themeColors.card : (segMouse.containsMouse ? root.themeColors.hover : "transparent")
                            border.width: selected ? 1 : 0
                            border.color: root.themeColors.border

                            RowLayout {
                                id: segTabRow
                                anchors.centerIn: parent
                                spacing: 6
                                Label {
                                    text: segTab.modelData.label
                                    font.pixelSize: 12
                                    font.weight: segTab.selected ? Font.DemiBold : Font.Medium
                                    color: segTab.selected ? root.themeColors.text : root.themeColors.muted
                                }
                                Rectangle {
                                    visible: segTab.modelData.showCount
                                    radius: 999
                                    implicitHeight: 17
                                    implicitWidth: Math.max(17, cntLbl.implicitWidth + 9)
                                    color: (segTab.modelData.idx === 1 && segTab.modelData.count > 0)
                                        ? root.themeColors.dangerSoft
                                        : (segTab.selected ? root.themeColors.accentSoft : root.themeColors.borderSubtle)
                                    Label {
                                        id: cntLbl
                                        anchors.centerIn: parent
                                        text: String(segTab.modelData.count)
                                        font.pixelSize: 10
                                        font.bold: true
                                        color: (segTab.modelData.idx === 1 && segTab.modelData.count > 0)
                                            ? root.themeColors.danger
                                            : (segTab.selected ? root.themeColors.accentBright : root.themeColors.muted)
                                    }
                                }
                            }

                            MouseArea {
                                id: segMouse
                                anchors.fill: parent
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                onClicked: root.activeTab = segTab.modelData.idx
                            }
                        }
                    }
                }
            }

            Item { Layout.fillWidth: true }

            GuardBtn {
                visible: root.activeTab === 0
                variant: "ghost"
                heightPx: 30
                text: qsTr("↻ 重新扫描路径")
                onClicked: {
                    root.probeRegionPresets();
                    root.refreshSystemApps();
                    root.setNotice(qsTr("已重新检测本机常用软件数据目录"));
                }
            }

            GuardBtn {
                visible: root.activeTab === 1
                variant: "secondary"
                heightPx: 30
                text: qsTr("导出报告")
                onClicked: exportReportDialog.open()
            }
        }

        // TAB 0: One-Click Regional App Protection (DEFAULT)
        ScrollView {
            visible: root.activeTab === 0
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            contentWidth: availableWidth
            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff

            ColumnLayout {
                width: parent.width
                spacing: 14

                // Recommended One-Click Banner
                Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: recBannerRow.implicitHeight + 22
                    radius: 13
                    color: root.themeColors.accentSoft
                    border.width: 1
                    border.color: root.themeColors.accentBorder

                    RowLayout {
                        id: recBannerRow
                        anchors.fill: parent
                        anchors.margins: 12
                        spacing: 12

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 3
                            Label {
                                text: root.regionMode === "cn"
                                    ? qsTr("国内重点守护：微信 · QQ")
                                    : qsTr("海外重点守护：WeChat · X 等社交软件")
                                color: root.themeColors.text
                                font.pixelSize: 14
                                font.bold: true
                            }
                            Label {
                                Layout.fillWidth: true
                                wrapMode: Text.WordWrap
                                text: root.regionMode === "cn"
                                    ? qsTr("无需手动填写路径和进程名，自动定位本机微信与 QQ 数据目录，一键开启防窃取监测。")
                                    : qsTr("自动定位 WeChat、X、WhatsApp、Telegram 等常用社交软件数据目录，一键开启防窃取监测。")
                                color: root.themeColors.textSecondary
                                font.pixelSize: 12
                            }
                        }

                        GuardBtn {
                            variant: (root.rules.length >= 0 && root.allRecommendedProtected()) ? "secondary" : "primary"
                            heightPx: 36
                            fontPx: 13
                            text: (root.rules.length >= 0 && root.allRecommendedProtected())
                                ? qsTr("✓ 默认应用已守护")
                                : (root.regionMode === "cn" ? qsTr("一键守护微信 / QQ") : qsTr("一键守护默认应用"))
                            onClicked: root.protectRecommendedApps()
                        }
                    }
                }

                // 2-Column Preset App Cards
                GridLayout {
                    Layout.fillWidth: true
                    columns: 2
                    columnSpacing: 10
                    rowSpacing: 10

                    Repeater {
                        model: root.regionPresets()
                        delegate: Rectangle {
                            id: presetCard
                            required property var modelData
                            readonly property var foundPaths: (root.detectedPathsByPreset && root.detectedPathsByPreset[modelData.id]) ? root.detectedPathsByPreset[modelData.id] : []
                            readonly property var matchedRule: root.rules.length >= 0 ? root.findRuleForPreset(modelData) : null
                            readonly property bool isProtected: matchedRule !== null && matchedRule.enabled === true
                            readonly property bool hasDetected: foundPaths.length > 0

                            Layout.fillWidth: true
                            implicitHeight: 74
                            radius: 12
                            color: isProtected ? root.themeColors.accentSoft : root.themeColors.card
                            border.width: 1
                            border.color: isProtected ? root.themeColors.accentBorder : root.themeColors.border

                            RowLayout {
                                anchors.fill: parent
                                anchors.leftMargin: 12
                                anchors.rightMargin: 12
                                spacing: 11

                                Rectangle {
                                    Layout.preferredWidth: 38
                                    Layout.preferredHeight: 38
                                    radius: 10
                                    color: presetCard.modelData.accent
                                    border.width: presetCard.modelData.id === "x" ? 1 : 0
                                    border.color: root.themeColors.borderStrong
                                    Label {
                                        anchors.centerIn: parent
                                        text: presetCard.modelData.shortTag
                                        color: "#FFFFFF"
                                        font.pixelSize: 13
                                        font.bold: true
                                    }
                                }

                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 3
                                    RowLayout {
                                        spacing: 6
                                        Label {
                                            text: presetCard.modelData.name
                                            color: root.themeColors.text
                                            font.pixelSize: 13
                                            font.bold: true
                                        }
                                        Rectangle {
                                            visible: Boolean(presetCard.modelData.recommended)
                                            radius: 5
                                            implicitHeight: 18
                                            implicitWidth: recLbl.implicitWidth + 10
                                            color: root.themeColors.brandSoft
                                            Label {
                                                id: recLbl
                                                anchors.centerIn: parent
                                                text: qsTr("默认推荐")
                                                color: root.themeColors.brand
                                                font.pixelSize: 10
                                                font.bold: true
                                            }
                                        }
                                    }
                                    Label {
                                        Layout.fillWidth: true
                                        elide: Text.ElideMiddle
                                        font.pixelSize: 11
                                        color: presetCard.isProtected
                                            ? root.themeColors.accentBright
                                            : (presetCard.hasDetected ? root.themeColors.textSecondary : root.themeColors.muted)
                                        text: {
                                            if (presetCard.isProtected) {
                                                var rPaths = root.toList(presetCard.matchedRule.paths);
                                                return qsTr("✓ 守护中 · ") + (rPaths.length > 0 ? root.shortPathLabel(rPaths[0]) : "");
                                            }
                                            if (presetCard.hasDetected) {
                                                return qsTr("已自动找到路径 · ") + root.shortPathLabel(presetCard.foundPaths[0]);
                                            }
                                            return qsTr("未在默认位置找到，可手动选目录");
                                        }
                                    }
                                }

                                GuardSwitch {
                                    visible: presetCard.matchedRule !== null
                                    checked: presetCard.isProtected
                                    onToggled: function(val) {
                                        if (!root.ctl || !presetCard.matchedRule) return;
                                        root.ctl.setRuleEnabled(presetCard.matchedRule.id, val);
                                        if (val) root.ensureMonitoringActive();
                                        root.refreshAll();
                                    }
                                }

                                GuardBtn {
                                    visible: presetCard.matchedRule === null
                                    variant: presetCard.hasDetected ? "primary" : "secondary"
                                    heightPx: 30
                                    fontPx: 12
                                    text: presetCard.hasDetected ? qsTr("一键守护") : qsTr("选目录")
                                    onClicked: root.protectPreset(presetCard.modelData, "")
                                }
                            }
                        }
                    }
                }

                // Active Protected Rules (Permission Hardening & Management)
                ColumnLayout {
                    visible: root.rules.length > 0
                    Layout.fillWidth: true
                    spacing: 8

                    Label {
                        text: qsTr("已守护列表与目录权限 (") + root.rules.length + ")"
                        color: root.themeColors.muted
                        font.pixelSize: 12
                        font.bold: true
                    }

                    Repeater {
                        model: root.rules
                        delegate: Rectangle {
                            id: ruleCard
                            required property var modelData
                            Layout.fillWidth: true
                            implicitHeight: ruleCol.implicitHeight + 24
                            radius: 13
                            color: root.themeColors.card
                            border.width: 1
                            border.color: ruleCard.modelData.enabled ? root.themeColors.accentBorder : root.themeColors.border

                            ColumnLayout {
                                id: ruleCol
                                anchors.fill: parent
                                anchors.margins: 12
                                spacing: 10

                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: 8
                                    Label {
                                        text: String(ruleCard.modelData.name || "")
                                        color: root.themeColors.text
                                        font.pixelSize: 14
                                        font.bold: true
                                    }
                                    Rectangle {
                                        visible: Number(ruleCard.modelData.alertCount || 0) > 0
                                        radius: 999
                                        implicitHeight: 20
                                        implicitWidth: alCntLbl.implicitWidth + 12
                                        color: root.themeColors.dangerSoft
                                        Label {
                                            id: alCntLbl
                                            anchors.centerIn: parent
                                            text: qsTr("告警 ") + Number(ruleCard.modelData.alertCount || 0)
                                            color: root.themeColors.danger
                                            font.pixelSize: 10
                                            font.bold: true
                                        }
                                    }
                                    Item { Layout.fillWidth: true }
                                    GuardSwitch {
                                        checked: ruleCard.modelData.enabled === true
                                        labelText: checked ? qsTr("守护中") : qsTr("已停用")
                                        onToggled: function(val) {
                                            if (root.ctl) root.ctl.setRuleEnabled(ruleCard.modelData.id, val);
                                            if (val) root.ensureMonitoringActive();
                                            root.refreshAll();
                                        }
                                    }
                                    GuardBtn {
                                        variant: "danger"
                                        heightPx: 26
                                        fontPx: 11
                                        text: qsTr("移除")
                                        onClicked: {
                                            if (root.ctl) root.ctl.removeRule(ruleCard.modelData.id);
                                            root.setNotice(qsTr("已移除守护：") + ruleCard.modelData.name);
                                            root.refreshAll();
                                        }
                                    }
                                }

                                Repeater {
                                    model: root.toList(ruleCard.modelData.pathDetails)
                                    delegate: Rectangle {
                                        id: pathRow
                                        required property var modelData
                                        readonly property bool isSafe: String(modelData.risk || "") === "safe"
                                        Layout.fillWidth: true
                                        implicitHeight: pathInner.implicitHeight + 14
                                        radius: 9
                                        color: root.themeColors.cardAlt
                                        border.width: 1
                                        border.color: isSafe ? root.themeColors.borderSubtle : root.themeColors.warning

                                        RowLayout {
                                            id: pathInner
                                            anchors.fill: parent
                                            anchors.margins: 8
                                            spacing: 8

                                            ColumnLayout {
                                                Layout.fillWidth: true
                                                spacing: 2
                                                Label {
                                                    Layout.fillWidth: true
                                                    elide: Text.ElideMiddle
                                                    text: String(pathRow.modelData.path || "")
                                                    color: root.themeColors.text
                                                    font.pixelSize: 12
                                                }
                                                Label {
                                                    Layout.fillWidth: true
                                                    elide: Text.ElideRight
                                                    text: String(pathRow.modelData.modeText || "") + " · " + String(pathRow.modelData.summary || "")
                                                    color: pathRow.isSafe ? root.themeColors.accentBright : root.themeColors.warning
                                                    font.pixelSize: 11
                                                }
                                            }

                                            GuardBtn {
                                                variant: "secondary"
                                                heightPx: 26
                                                fontPx: 11
                                                readonly property string targetPath: String(pathRow.modelData.path || "")
                                                readonly property string busyOp: root.pathBusyOp(targetPath)
                                                enabled: busyOp.length === 0
                                                text: busyOp === "harden" ? qsTr("处理中…") : qsTr("收紧权限")
                                                onClicked: root.runPathPermissionOp(targetPath, "harden")
                                            }
                                            GuardBtn {
                                                variant: "secondary"
                                                heightPx: 26
                                                fontPx: 11
                                                readonly property string targetPath: String(pathRow.modelData.path || "")
                                                readonly property string busyOp: root.pathBusyOp(targetPath)
                                                enabled: busyOp.length === 0
                                                text: busyOp === "readonly" ? qsTr("处理中…") : qsTr("只读锁")
                                                onClicked: root.runPathPermissionOp(targetPath, "readonly")
                                            }
                                            GuardBtn {
                                                variant: "ghost"
                                                heightPx: 26
                                                fontPx: 11
                                                readonly property string targetPath: String(pathRow.modelData.path || "")
                                                readonly property string busyOp: root.pathBusyOp(targetPath)
                                                enabled: busyOp.length === 0
                                                text: busyOp === "restore" ? qsTr("处理中…") : qsTr("恢复")
                                                onClicked: root.runPathPermissionOp(targetPath, "restore")
                                            }
                                        }
                                    }
                                }

                                // Compact Trusted Processes Row
                                RowLayout {
                                    visible: root.toList(ruleCard.modelData.trustedProcesses).length > 0
                                    Layout.fillWidth: true
                                    spacing: 6
                                    Label {
                                        text: qsTr("自动放行进程：")
                                        color: root.themeColors.muted
                                        font.pixelSize: 11
                                    }
                                    Flow {
                                        Layout.fillWidth: true
                                        spacing: 5
                                        Repeater {
                                            model: root.toList(ruleCard.modelData.trustedProcesses)
                                            delegate: GuardBtn {
                                                required property var modelData
                                                variant: "chip"
                                                heightPx: 22
                                                fontPx: 10
                                                radiusPx: 999
                                                text: String(modelData) + " ×"
                                                onClicked: {
                                                    if (root.ctl) root.ctl.untrustProcessForRule(ruleCard.modelData.id, String(modelData));
                                                    root.refreshAll();
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                // Collapsible Drawer 1: Pick any other installed local app (zero-form!)
                Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: otherAppsCol.implicitHeight + 20
                    radius: 12
                    color: root.themeColors.card
                    border.width: 1
                    border.color: root.themeColors.border

                    ColumnLayout {
                        id: otherAppsCol
                        anchors.fill: parent
                        anchors.margins: 10
                        spacing: 10

                        Item {
                            Layout.fillWidth: true
                            implicitHeight: 24
                            Label {
                                anchors.verticalCenter: parent.verticalCenter
                                anchors.left: parent.left
                                anchors.right: parent.right
                                text: (root.showOtherAppsDrawer ? "▾ " : "▸ ") + qsTr("保护本机其他已安装软件（点击自动查找路径）")
                                color: root.themeColors.textSecondary
                                font.pixelSize: 12
                                font.weight: Font.Medium
                                elide: Text.ElideRight
                            }
                            MouseArea {
                                anchors.fill: parent
                                cursorShape: Qt.PointingHandCursor
                                onClicked: root.showOtherAppsDrawer = !root.showOtherAppsDrawer
                            }
                        }

                        ColumnLayout {
                            visible: root.showOtherAppsDrawer
                            Layout.fillWidth: true
                            spacing: 8

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 8
                                GuardInput {
                                    Layout.fillWidth: true
                                    placeholderText: qsTr("搜索本机已安装软件，点击即自动查找数据目录并守护…")
                                    text: root.appSearchQuery
                                    onTextChanged: root.appSearchQuery = text
                                }
                                GuardBtn {
                                    variant: "secondary"
                                    heightPx: 34
                                    text: qsTr("刷新")
                                    onClicked: root.refreshSystemApps()
                                }
                            }

                            Flow {
                                visible: root.filteredSystemApps().length > 0
                                Layout.fillWidth: true
                                spacing: 6
                                Repeater {
                                    model: root.filteredSystemApps()
                                    delegate: GuardBtn {
                                        required property var modelData
                                        variant: "chip"
                                        heightPx: 28
                                        fontPx: 12
                                        radiusPx: 999
                                        text: String(modelData.name || modelData.processName || "")
                                        onClicked: root.quickProtectInstalledApp(modelData)
                                    }
                                }
                            }

                            Label {
                                visible: root.filteredSystemApps().length === 0
                                text: qsTr("未匹配到其他本机软件，也可在下方手动指定文件夹。")
                                color: root.themeColors.muted
                                font.pixelSize: 11
                            }
                        }
                    }
                }

                // Collapsible Drawer 2: Advanced Manual Custom Path
                Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: manualCol.implicitHeight + 20
                    radius: 12
                    color: root.themeColors.card
                    border.width: 1
                    border.color: root.themeColors.border

                    ColumnLayout {
                        id: manualCol
                        anchors.fill: parent
                        anchors.margins: 10
                        spacing: 10

                        Item {
                            Layout.fillWidth: true
                            implicitHeight: 24
                            Label {
                                anchors.verticalCenter: parent.verticalCenter
                                anchors.left: parent.left
                                anchors.right: parent.right
                                text: (root.showManualDrawer ? "▾ " : "▸ ") + qsTr("高级：手动指定自定义目录或文件（如 SSH 密钥、财务目录）")
                                color: root.themeColors.muted
                                font.pixelSize: 12
                                elide: Text.ElideRight
                            }
                            MouseArea {
                                anchors.fill: parent
                                cursorShape: Qt.PointingHandCursor
                                onClicked: root.showManualDrawer = !root.showManualDrawer
                            }
                        }

                        ColumnLayout {
                            visible: root.showManualDrawer
                            Layout.fillWidth: true
                            spacing: 8

                            GridLayout {
                                Layout.fillWidth: true
                                columns: 2
                                columnSpacing: 12
                                rowSpacing: 8

                                Label { text: qsTr("名称"); color: root.themeColors.textSecondary; font.pixelSize: 12 }
                                GuardInput {
                                    Layout.fillWidth: true
                                    placeholderText: qsTr("例如：SSH 密钥 / 财务数据")
                                    text: root.draftName
                                    onTextChanged: root.draftName = text
                                }

                                Label { text: qsTr("路径"); color: root.themeColors.textSecondary; font.pixelSize: 12 }
                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: 6
                                    GuardInput {
                                        Layout.fillWidth: true
                                        placeholderText: qsTr("选择或输入需要保护的目录或文件")
                                        text: root.draftPath
                                        onTextChanged: root.draftPath = text
                                    }
                                    GuardBtn { variant: "secondary"; heightPx: 34; text: qsTr("选文件夹"); onClicked: { root.pendingPickPreset = null; protectFolderDialog.open(); } }
                                    GuardBtn { variant: "secondary"; heightPx: 34; text: qsTr("选文件"); onClicked: protectFileDialog.open() }
                                }

                                Label { text: qsTr("放行进程"); color: root.themeColors.textSecondary; font.pixelSize: 12 }
                                GuardInput {
                                    Layout.fillWidth: true
                                    placeholderText: qsTr("选填，逗号分隔（留空则告警所有读取进程）")
                                    text: root.draftTrusted
                                    onTextChanged: root.draftTrusted = text
                                }
                            }

                            RowLayout {
                                Layout.fillWidth: true
                                Item { Layout.fillWidth: true }
                                GuardBtn {
                                    variant: "primary"
                                    heightPx: 32
                                    text: qsTr("添加守护")
                                    enabled: root.draftName.trim().length > 0 && root.draftPath.trim().length > 0
                                    onClicked: root.submitManualRule()
                                }
                            }
                        }
                    }
                }

                Item { Layout.preferredHeight: 6 }
            }
        }

        // TAB 1: Live Alerts & Active Response
        ColumnLayout {
            visible: root.activeTab === 1
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 10

            RowLayout {
                Layout.fillWidth: true
                spacing: 6
                Repeater {
                    model: [
                        {id: "all", label: qsTr("全部")},
                        {id: "active", label: qsTr("待处理")},
                        {id: "terminated", label: qsTr("已终止")},
                        {id: "trusted", label: qsTr("已信任")}
                    ]
                    delegate: GuardBtn {
                        required property var modelData
                        variant: "chip"
                        heightPx: 28
                        fontPx: 12
                        radiusPx: 999
                        text: modelData.label
                        active: root.alertStatusFilter === modelData.id
                        onClicked: {
                            root.alertStatusFilter = modelData.id;
                            root.refreshAll();
                        }
                    }
                }
                Item { Layout.fillWidth: true }
                GuardBtn {
                    visible: root.alerts.length > 0
                    variant: "danger"
                    heightPx: 28
                    fontPx: 12
                    text: qsTr("清空记录")
                    onClicked: {
                        if (root.ctl) root.ctl.clearAlerts();
                        root.setNotice(qsTr("已清空历史告警记录"));
                    }
                }
            }

            Rectangle {
                visible: root.alerts.length === 0
                Layout.fillWidth: true
                Layout.fillHeight: true
                radius: 14
                color: root.themeColors.card
                border.width: 1
                border.color: root.themeColors.border

                ColumnLayout {
                    anchors.centerIn: parent
                    spacing: 10
                    width: Math.min(parent.width - 48, 440)

                    Label {
                        Layout.alignment: Qt.AlignHCenter
                        text: qsTr("当前没有未授权访问告警")
                        color: root.themeColors.text
                        font.pixelSize: 15
                        font.bold: true
                    }
                    Label {
                        Layout.fillWidth: true
                        horizontalAlignment: Text.AlignHCenter
                        wrapMode: Text.Wrap
                        text: qsTr("开启应用守护后，一旦有非白名单程序读取微信、QQ 等受保护目录，将立即在此告警并支持一键终止。")
                        color: root.themeColors.muted
                        font.pixelSize: 12
                    }
                    GuardBtn {
                        Layout.alignment: Qt.AlignHCenter
                        visible: root.rules.length === 0
                        variant: "primary"
                        heightPx: 34
                        text: qsTr("返回选择要保护的应用")
                        onClicked: root.activeTab = 0
                    }
                }
            }

            ScrollView {
                visible: root.alerts.length > 0
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                contentWidth: availableWidth

                ColumnLayout {
                    width: parent.width
                    spacing: 10

                    Repeater {
                        model: root.alerts
                        delegate: Rectangle {
                            id: alertCard
                            required property var modelData
                            readonly property bool isActive: String(modelData.status || "") === "active"
                            Layout.fillWidth: true
                            implicitHeight: alertCol.implicitHeight + 24
                            radius: 12
                            color: isActive ? root.themeColors.dangerSoft : root.themeColors.card
                            border.width: 1
                            border.color: isActive ? root.themeColors.danger : root.themeColors.border

                            ColumnLayout {
                                id: alertCol
                                anchors.fill: parent
                                anchors.margins: 12
                                spacing: 7

                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: 8
                                    Label {
                                        text: String(alertCard.modelData.processName || qsTr("未知进程")) + " (PID " + Number(alertCard.modelData.pid || 0) + ")"
                                        color: root.themeColors.text
                                        font.pixelSize: 13
                                        font.bold: true
                                    }
                                    Rectangle {
                                        radius: 999
                                        color: alertCard.isActive ? root.themeColors.danger : root.themeColors.surfaceMuted
                                        implicitHeight: 20
                                        implicitWidth: stLbl.implicitWidth + 12
                                        Label {
                                            id: stLbl
                                            anchors.centerIn: parent
                                            text: root.alertStatusText(alertCard.modelData.status)
                                            color: alertCard.isActive ? "#FFFFFF" : root.themeColors.muted
                                            font.pixelSize: 10
                                            font.bold: true
                                        }
                                    }
                                    Rectangle {
                                        radius: 6
                                        color: root.themeColors.warningSoft
                                        implicitHeight: 20
                                        implicitWidth: kindLbl.implicitWidth + 10
                                        Label {
                                            id: kindLbl
                                            anchors.centerIn: parent
                                            text: root.accessKindText(alertCard.modelData.accessKind)
                                            color: root.themeColors.warning
                                            font.pixelSize: 10
                                            font.weight: Font.Medium
                                        }
                                    }
                                    Item { Layout.fillWidth: true }
                                    Label {
                                        text: root.formatShortTime(alertCard.modelData.timestampIso)
                                        color: root.themeColors.muted
                                        font.pixelSize: 11
                                    }
                                }

                                Label {
                                    Layout.fillWidth: true
                                    elide: Text.ElideMiddle
                                    text: qsTr("受保护目标：") + String(alertCard.modelData.ruleName || "") + qsTr(" · 路径：") + String(alertCard.modelData.accessedPath || "")
                                    color: root.themeColors.textSecondary
                                    font.pixelSize: 12
                                }

                                Label {
                                    visible: String(alertCard.modelData.commandLine || alertCard.modelData.executablePath || "").length > 0
                                    Layout.fillWidth: true
                                    elide: Text.ElideMiddle
                                    text: qsTr("进程命令：") + String(alertCard.modelData.commandLine || alertCard.modelData.executablePath || "")
                                    color: root.themeColors.muted
                                    font.pixelSize: 11
                                }

                                RowLayout {
                                    visible: alertCard.isActive
                                    Layout.fillWidth: true
                                    spacing: 8

                                    GuardBtn {
                                        variant: "danger"
                                        heightPx: 28
                                        fontPx: 12
                                        enabled: alertCard.modelData.canTerminate === true
                                        text: alertCard.modelData.canTerminate === true ? qsTr("终止可疑进程") : qsTr("系统进程（不可终止）")
                                        onClicked: {
                                            if (!root.ctl) return;
                                            var res = root.ctl.terminateProcess(alertCard.modelData.pid, false);
                                            if (res && res.ok) root.setNotice(qsTr("已终止进程 ") + alertCard.modelData.processName + " (PID " + alertCard.modelData.pid + ")");
                                            else root.setError((res && res.message) || qsTr("终止进程失败"));
                                            root.refreshAll();
                                        }
                                    }
                                    GuardBtn {
                                        variant: "secondary"
                                        heightPx: 28
                                        fontPx: 12
                                        text: qsTr("信任并放行")
                                        onClicked: {
                                            if (!root.ctl) return;
                                            var res = root.ctl.trustProcessForRule(alertCard.modelData.ruleId, alertCard.modelData.processName);
                                            if (res && res.ok) root.setNotice(qsTr("已放行进程 ") + alertCard.modelData.processName);
                                            else root.setError((res && res.message) || qsTr("加入白名单失败"));
                                            root.refreshAll();
                                        }
                                    }
                                    GuardBtn {
                                        variant: "ghost"
                                        heightPx: 28
                                        fontPx: 12
                                        text: qsTr("忽略")
                                        onClicked: {
                                            if (root.ctl) root.ctl.dismissAlert(alertCard.modelData.id);
                                            root.refreshAll();
                                        }
                                    }
                                    Item { Layout.fillWidth: true }
                                }
                            }
                        }
                    }
                }
            }
        }

        // TAB 2: Platform Capabilities & Security Boundaries
        ScrollView {
            visible: root.activeTab === 2
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            contentWidth: availableWidth

            ColumnLayout {
                width: parent.width
                spacing: 10

                Repeater {
                    model: root.postureItems
                    delegate: Rectangle {
                        required property var modelData
                        readonly property bool ready: String(modelData.status || "") === "ready"
                        Layout.fillWidth: true
                        implicitHeight: posCol.implicitHeight + 24
                        radius: 12
                        color: root.themeColors.card
                        border.width: 1
                        border.color: root.themeColors.border

                        ColumnLayout {
                            id: posCol
                            anchors.fill: parent
                            anchors.margins: 14
                            spacing: 6
                            RowLayout {
                                spacing: 8
                                Label {
                                    text: String(modelData.title || "")
                                    color: root.themeColors.text
                                    font.pixelSize: 14
                                    font.bold: true
                                }
                                Rectangle {
                                    radius: 999
                                    implicitHeight: 20
                                    implicitWidth: posBadgeLbl.implicitWidth + 12
                                    color: ready ? root.themeColors.accentSoft : root.themeColors.infoSoft
                                    Label {
                                        id: posBadgeLbl
                                        anchors.centerIn: parent
                                        text: ready ? qsTr("已就绪") : qsTr("系统说明")
                                        color: ready ? root.themeColors.accentBright : root.themeColors.info
                                        font.pixelSize: 10
                                        font.bold: true
                                    }
                                }
                                Item { Layout.fillWidth: true }
                            }
                            Label {
                                Layout.fillWidth: true
                                wrapMode: Text.Wrap
                                text: String(modelData.detail || "")
                                color: root.themeColors.muted
                                font.pixelSize: 12
                                lineHeight: 1.4
                            }
                        }
                    }
                }
            }
        }
    }
}
