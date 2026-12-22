import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

ColumnLayout {
    id: tabRoot
    required property var zone
    property var automationTabRef: null

    function requestSwitch(appId) {
        var targetId = String(appId || "__overview__");
        Qt.callLater(function() {
            if (tabRoot && tabRoot.zone) tabRoot.zone.switchToWorkspaceApp(targetId);
        });
    }

    function syncBrowserNativeViews(browserItem, shouldShow) {
        if (!browserItem) return;
        var map = browserItem.webViewByTabId;
        if (!map || typeof map !== "object") return;
        var activeId = String(browserItem.activeTabId || "");
        var splitOn = browserItem.splitViewEnabled === true;
        var secondId = String(browserItem.secondaryTabId || "");
        var keys = Object.keys(map);
        for (var i = 0; i < keys.length; i++) {
            var tid = keys[i];
            var v = map[tid];
            if (!v) continue;
            var wantVisible = shouldShow && (tid === activeId || (splitOn && tid === secondId));
            try {
                if (!wantVisible) {
                    v.visible = false;
                } else {
                    if (v.visible === true) v.visible = false;
                    v.visible = true;
                }
            } catch (e) {}
        }
        if (!shouldShow && (!tabRoot.zone.open || !tabRoot.zone.showingBrowserStage)) {
            if (typeof browserHelper !== "undefined" && browserHelper && typeof browserHelper.setWindowWebViewsSuppressed === "function") {
                browserHelper.setWindowWebViewsSuppressed(null, true);
            }
        }
    }

    function syncAllBrowserVisibility() {
        persistentBrowserLoader.syncBrowserState();
        automationBrowserLoader.syncAutomationBrowserState();
    }

    Layout.fillWidth: true
    Layout.fillHeight: true
    spacing: 0

    // Header A: AI 操作画布 Header (Tab 0 — AI's dedicated full-width browser & sub-apps canvas)
    Rectangle {
        visible: tabRoot.zone.activeTab === 0
        Layout.fillWidth: true
        Layout.preferredHeight: 36
        color: themeManager.colors.surfaceRaised

        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 14
            anchors.rightMargin: 12
            spacing: 8

            Icon {
                name: tabRoot.zone.currentWorkspaceIsBrowser ? "globe" : "layers"
                size: 14
                color: themeManager.colors.accent
            }

            Label {
                text: tabRoot.zone.currentWorkspaceApp
                    ? (qsTr("AI 操作画布 · ") + String(tabRoot.zone.currentWorkspaceApp.name || tabRoot.zone.currentWorkspaceApp.id))
                    : qsTr("AI 操作画布")
                color: themeManager.colors.text
                font.pixelSize: 12
                font.weight: Font.DemiBold
                elide: Text.ElideRight
            }

            MipoBadge {
                visible: tabRoot.zone.working
                text: qsTr("AI 正在操作")
                tone: "accent"
                dot: true
                compact: true
            }

            Item { Layout.fillWidth: true }

            MipoButton {
                id: switchCanvasBtn
                visible: tabRoot.zone.installedApps.length > 1
                implicitHeight: 26
                leftPadding: 10
                rightPadding: 10
                font.pixelSize: 11
                flat: true
                iconName: "layers"
                iconSize: 13
                text: qsTr("切换画面 ▾")
                onClicked: appSwitchMenu.open()

                Menu {
                    id: appSwitchMenu
                    y: switchCanvasBtn.height + 4
                    Repeater {
                        model: tabRoot.zone.installedApps
                        delegate: MenuItem {
                            required property var modelData
                            readonly property string appId: String(modelData.id || "")
                            text: (tabRoot.zone.activeWorkspaceAppId === appId ? "✓ " : "   ") + String(modelData.name || appId)
                            onTriggered: tabRoot.requestSwitch(appId)
                        }
                    }
                }
            }

            MipoButton {
                visible: tabRoot.zone.currentWorkspaceApp !== null
                implicitHeight: 26
                leftPadding: 9
                rightPadding: 9
                font.pixelSize: 11
                flat: true
                iconName: "window"
                iconSize: 13
                text: qsTr("独立窗口打开")
                onClicked: if (tabRoot.zone.currentWorkspaceApp) tabRoot.zone.openAppInMainRequested(tabRoot.zone.currentWorkspaceApp)
            }
        }

        Rectangle {
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            height: 1
            color: themeManager.colors.border
        }
    }

    // Header B: 自动化专用浏览器 Header (Tab 1 -> 自动化浏览器 — full width, dedicated to Automation!)
    Rectangle {
        visible: tabRoot.zone.showingAutomationBrowser
        Layout.fillWidth: true
        Layout.preferredHeight: 38
        color: themeManager.colors.surfaceRaised

        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 12
            anchors.rightMargin: 12
            spacing: 8

            MipoButton {
                implicitHeight: 26
                leftPadding: 9
                rightPadding: 10
                font.pixelSize: 11
                iconName: "back"
                iconSize: 12
                text: qsTr("返回步骤控制台")
                onClicked: tabRoot.zone.openAutomationConsole()
            }

            Rectangle { width: 1; height: 16; color: themeManager.colors.border }

            Icon { name: "sparkles"; size: 14; color: themeManager.colors.accent }
            Label {
                text: qsTr("自动化专用浏览器")
                color: themeManager.colors.text
                font.pixelSize: 12
                font.weight: Font.DemiBold
            }

            // Quick platform shortcuts right in the Automation Browser bar
            RowLayout {
                visible: tabRoot.automationTabRef !== null
                spacing: 4
                Repeater {
                    model: tabRoot.automationTabRef ? tabRoot.automationTabRef.platformDefs : []
                    delegate: MipoButton {
                        required property var modelData
                        implicitHeight: 24
                        leftPadding: 8
                        rightPadding: 8
                        font.pixelSize: 11
                        flat: true
                        text: modelData.label
                        onClicked: if (tabRoot.automationTabRef) tabRoot.automationTabRef.openCreatorInAutomationBrowser(modelData.id, modelData.label)
                    }
                }
            }

            Item { Layout.fillWidth: true }

            // Live Pending Publish Approval CTA right in the Automation Browser bar (so post-draft approvals are unmissable!)
            RowLayout {
                visible: !tabRoot.zone.automationTakeoverActive && tabRoot.zone.automationPendingCount > 0
                spacing: 8
                MipoBadge {
                    text: qsTr("草稿已就绪 · 待确认发布 (") + tabRoot.zone.automationPendingCount + ")"
                    tone: "success"
                    dot: true
                    compact: true
                }
                MipoButton {
                    implicitHeight: 26
                    leftPadding: 10
                    rightPadding: 10
                    font.pixelSize: 11
                    variant: "primary"
                    iconName: "checkbox"
                    iconSize: 12
                    text: qsTr("去后台确认是否发布")
                    onClicked: tabRoot.zone.openAdminApprovalsRequested()
                }
            }

            // Inline Takeover Resume CTA if automation paused for login/verification
            RowLayout {
                visible: tabRoot.zone.automationTakeoverActive
                spacing: 8
                MipoBadge {
                    text: qsTr("等待登录 / 验证 · 完成后将自动继续上传")
                    tone: "warning"
                    dot: true
                    compact: true
                }
                MipoButton {
                    implicitHeight: 26
                    leftPadding: 10
                    rightPadding: 10
                    font.pixelSize: 11
                    variant: "primary"
                    text: qsTr("我已登录，立即继续")
                    onClicked: if (tabRoot.automationTabRef) tabRoot.automationTabRef.resumeTakeover()
                }
            }
        }

        Rectangle {
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            height: 1
            color: themeManager.colors.border
        }
    }

    // Multi-layer live workspace stage (100% full width)
    Item {
        Layout.fillWidth: true
        Layout.fillHeight: true
        clip: true

        // Layer A: Clean Empty/Fallback Prompt
        Item {
            anchors.fill: parent
            visible: tabRoot.zone.activeTab === 0 && tabRoot.zone.activeWorkspaceAppId === "__overview__"

            MipoCard {
                width: Math.min(parent.width - 48, 460)
                height: emptyStageCol.implicitHeight + 40
                anchors.centerIn: parent

                ColumnLayout {
                    id: emptyStageCol
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.leftMargin: 22
                    anchors.rightMargin: 22
                    spacing: 12

                    RowLayout {
                        spacing: 10
                        Icon { name: "globe"; size: 20; color: themeManager.colors.accent }
                        Label {
                            text: qsTr("AI 实时操作画面")
                            color: themeManager.colors.text
                            font.pixelSize: 15
                            font.bold: true
                            Layout.fillWidth: true
                        }
                    }

                    Label {
                        Layout.fillWidth: true
                        wrapMode: Text.WordWrap
                        color: themeManager.colors.muted
                        font.pixelSize: 12
                        text: tabRoot.zone.browserWorkspaceApp
                            ? qsTr("点击下方按钮加载内置浏览器画面，或通过右上角「切换画面」查看其他 AI 应用。")
                            : qsTr("请先在「应用市场」安装「浏览器」子应用。")
                    }

                    MipoButton {
                        visible: tabRoot.zone.browserWorkspaceApp !== null
                        variant: "primary"
                        implicitHeight: 34
                        iconName: "globe"
                        text: qsTr("加载内置浏览器画面")
                        onClicked: tabRoot.requestSwitch(String(tabRoot.zone.browserWorkspaceApp.id || "mipo.chromium"))
                    }
                }
            }
        }

        // Layer B1: Persistent AI Canvas Browser (Instance #1 — isolated tabs & WKWebsiteDataStore "mipo_ai_canvas")
        AppViewLoader {
            id: persistentBrowserLoader
            objectName: "aiZonePersistentBrowserLoader"
            anchors.fill: parent
            active: (tabRoot.zone.open || tabRoot.zone.aiSandboxWarm || tabRoot.zone.aiBrowserKeepAlive)
                && (tabRoot.zone.aiBrowserKeepAlive || tabRoot.zone.currentWorkspaceIsBrowser)
                && tabRoot.zone.browserLiveQmlEntry.length > 0
            visible: active && status === Loader.Ready
                && tabRoot.zone.open
                && tabRoot.zone.activeTab === 0
                && tabRoot.zone.currentWorkspaceIsBrowser
            sourceUrl: active ? tabRoot.zone.browserLiveQmlEntry : ""
            appId: active && tabRoot.zone.browserWorkspaceApp ? String(tabRoot.zone.browserWorkspaceApp.id || "") : ""

            function syncBrowserState() {
                var it = persistentBrowserLoader.item;
                if (!it) return;
                var shouldShow = tabRoot.zone.open
                    && tabRoot.zone.activeTab === 0
                    && tabRoot.zone.currentWorkspaceIsBrowser
                    && !tabRoot.zone.overlayOpen;
                if (it.hasOwnProperty("workspaceActive")) {
                    it.workspaceActive = shouldShow;
                }
                if (it.hasOwnProperty("overlayOpen")) it.overlayOpen = tabRoot.zone.overlayOpen;
                if (it.hasOwnProperty("aiPaused")) it.aiPaused = tabRoot.zone.aiPaused;
                if (it.hasOwnProperty("aiStopped")) it.aiStopped = tabRoot.zone.aiStopped;
                tabRoot.syncBrowserNativeViews(it, shouldShow);
            }

            onLoaded: {
                if (!item) return;
                if (item.hasOwnProperty("browserInstanceRole")) item.browserInstanceRole = "ai";
                if (item.hasOwnProperty("storagePartitionId")) item.storagePartitionId = "mipo_ai_canvas";
                if (item.hasOwnProperty("appManifest")) item.appManifest = tabRoot.zone.browserWorkspaceApp || ({});
                if (item.hasOwnProperty("aiSandboxMode")) item.aiSandboxMode = true;
                syncBrowserState();
            }

            Connections {
                target: persistentBrowserLoader.item
                ignoreUnknownSignals: true
                function onWebViewByTabIdChanged() { persistentBrowserLoader.syncBrowserState(); }
                function onActiveTabIdChanged() { persistentBrowserLoader.syncBrowserState(); }
                function onTabActivated() { persistentBrowserLoader.syncBrowserState(); }
                function onSecondaryTabIdChanged() { persistentBrowserLoader.syncBrowserState(); }
                function onSplitViewEnabledChanged() { persistentBrowserLoader.syncBrowserState(); }
            }

            Connections {
                target: tabRoot.zone
                function onOpenChanged() { persistentBrowserLoader.syncBrowserState(); }
                function onActiveTabChanged() { persistentBrowserLoader.syncBrowserState(); }
                function onAutomationBrowserOpenChanged() { persistentBrowserLoader.syncBrowserState(); }
                function onActiveWorkspaceAppIdChanged() { persistentBrowserLoader.syncBrowserState(); }
                function onOverlayOpenChanged() { persistentBrowserLoader.syncBrowserState(); }
                function onAiPausedChanged() { persistentBrowserLoader.syncBrowserState(); }
                function onAiStoppedChanged() { persistentBrowserLoader.syncBrowserState(); }
            }
        }

        // Layer B1b: Persistent Automation Browser (Instance #2 — 100% isolated tabs, cookies & WKWebsiteDataStore "mipo_automation_studio")
        AppViewLoader {
            id: automationBrowserLoader
            objectName: "aiZoneAutomationBrowserLoader"
            anchors.fill: parent
            active: (tabRoot.zone.open || tabRoot.zone.aiSandboxWarm || tabRoot.zone.aiBrowserKeepAlive)
                && tabRoot.zone.browserLiveQmlEntry.length > 0
            visible: active && status === Loader.Ready
                && tabRoot.zone.open
                && tabRoot.zone.showingAutomationBrowser
            sourceUrl: active ? tabRoot.zone.browserLiveQmlEntry : ""
            appId: active && tabRoot.zone.browserWorkspaceApp ? String(tabRoot.zone.browserWorkspaceApp.id || "") : ""

            function syncAutomationBrowserState() {
                var it = automationBrowserLoader.item;
                if (!it) return;
                var shouldShow = tabRoot.zone.open
                    && tabRoot.zone.showingAutomationBrowser
                    && !tabRoot.zone.overlayOpen;
                if (it.hasOwnProperty("workspaceActive")) {
                    it.workspaceActive = shouldShow;
                }
                if (it.hasOwnProperty("overlayOpen")) it.overlayOpen = tabRoot.zone.overlayOpen;
                if (it.hasOwnProperty("aiPaused")) it.aiPaused = tabRoot.zone.aiPaused;
                if (it.hasOwnProperty("aiStopped")) it.aiStopped = tabRoot.zone.aiStopped;
                tabRoot.syncBrowserNativeViews(it, shouldShow);
            }

            onLoaded: {
                if (!item) return;
                if (item.hasOwnProperty("browserInstanceRole")) item.browserInstanceRole = "automation";
                if (item.hasOwnProperty("storagePartitionId")) item.storagePartitionId = "mipo_automation_studio";
                if (item.hasOwnProperty("appManifest")) item.appManifest = tabRoot.zone.browserWorkspaceApp || ({});
                if (item.hasOwnProperty("aiSandboxMode")) item.aiSandboxMode = true;
                syncAutomationBrowserState();
            }

            Connections {
                target: automationBrowserLoader.item
                ignoreUnknownSignals: true
                function onWebViewByTabIdChanged() { automationBrowserLoader.syncAutomationBrowserState(); }
                function onActiveTabIdChanged() { automationBrowserLoader.syncAutomationBrowserState(); }
                function onTabActivated() { automationBrowserLoader.syncAutomationBrowserState(); }
                function onSecondaryTabIdChanged() { automationBrowserLoader.syncAutomationBrowserState(); }
                function onSplitViewEnabledChanged() { automationBrowserLoader.syncAutomationBrowserState(); }
            }

            Connections {
                target: tabRoot.zone
                function onOpenChanged() { automationBrowserLoader.syncAutomationBrowserState(); }
                function onActiveTabChanged() { automationBrowserLoader.syncAutomationBrowserState(); }
                function onAutomationBrowserOpenChanged() { automationBrowserLoader.syncAutomationBrowserState(); }
                function onOverlayOpenChanged() { automationBrowserLoader.syncAutomationBrowserState(); }
                function onAiPausedChanged() { automationBrowserLoader.syncAutomationBrowserState(); }
                function onAiStoppedChanged() { automationBrowserLoader.syncAutomationBrowserState(); }
            }
        }

        MipoLoadingOverlay {
            anchors.fill: parent
            z: 20
            dimBackground: true
            active: tabRoot.zone.showingAutomationBrowser
                && automationBrowserLoader.active
                && automationBrowserLoader.status === Loader.Loading
            title: qsTr("正在初始化自动化专用浏览器…")
            subtitle: qsTr("已为自动化模块分配独立标签页与数据空间")
        }

        // Layer B2: Live Non-Browser App Workspace (Tab 0 only)
        Item {
            anchors.fill: parent
            visible: tabRoot.zone.activeTab === 0
                && tabRoot.zone.activeWorkspaceAppId !== "__overview__"

            AppViewLoader {
                id: liveAppWorkspaceLoader
                objectName: "aiZoneLiveAppLoader"
                anchors.fill: parent
                active: (tabRoot.zone.open || tabRoot.zone.aiSandboxWarm) && tabRoot.zone.activeTab === 0 && !tabRoot.zone.currentWorkspaceIsBrowser && tabRoot.zone.currentLiveQmlEntry.length > 0
                visible: active && status === Loader.Ready
                sourceUrl: active ? tabRoot.zone.currentLiveQmlEntry : ""
                appId: active ? tabRoot.zone.activeWorkspaceAppId : ""

                function syncLiveAppState() {
                    var it = liveAppWorkspaceLoader.item;
                    if (!it) return;
                    if (it.hasOwnProperty("workspaceActive")) {
                        it.workspaceActive = tabRoot.zone.open && tabRoot.zone.activeTab === 0 && !tabRoot.zone.overlayOpen;
                    }
                    if (it.hasOwnProperty("overlayOpen")) it.overlayOpen = tabRoot.zone.overlayOpen;
                    if (it.hasOwnProperty("aiPaused")) it.aiPaused = tabRoot.zone.aiPaused;
                    if (it.hasOwnProperty("aiStopped")) it.aiStopped = tabRoot.zone.aiStopped;
                }

                onLoaded: {
                    if (!item) return;
                    if (item.hasOwnProperty("appManifest")) item.appManifest = tabRoot.zone.currentWorkspaceApp || ({});
                    if (item.hasOwnProperty("aiSandboxMode")) item.aiSandboxMode = true;
                    syncLiveAppState();
                }

                Connections {
                    target: tabRoot.zone
                    function onOpenChanged() { liveAppWorkspaceLoader.syncLiveAppState(); }
                    function onActiveTabChanged() { liveAppWorkspaceLoader.syncLiveAppState(); }
                    function onOverlayOpenChanged() { liveAppWorkspaceLoader.syncLiveAppState(); }
                    function onAiPausedChanged() { liveAppWorkspaceLoader.syncLiveAppState(); }
                    function onAiStoppedChanged() { liveAppWorkspaceLoader.syncLiveAppState(); }
                }
            }

            MipoLoadingOverlay {
                anchors.fill: parent
                z: 20
                dimBackground: true
                active: tabRoot.zone.currentWorkspaceIsBrowser
                    ? (persistentBrowserLoader.active && persistentBrowserLoader.status === Loader.Loading)
                    : (liveAppWorkspaceLoader.active && liveAppWorkspaceLoader.status === Loader.Loading)
                title: qsTr("正在加载 ") + (tabRoot.zone.currentWorkspaceApp ? String(tabRoot.zone.currentWorkspaceApp.name || tabRoot.zone.currentWorkspaceApp.id || qsTr("应用")) : qsTr("应用")) + "…"
                subtitle: qsTr("正在初始化实时画面，请稍候…")
            }

            Item {
                anchors.fill: parent
                visible: tabRoot.zone.currentWorkspaceIsBrowser
                    ? (persistentBrowserLoader.active && persistentBrowserLoader.status === Loader.Error)
                    : (liveAppWorkspaceLoader.active && liveAppWorkspaceLoader.status === Loader.Error)
                MipoCard {
                    width: Math.min(parent.width - 48, 480)
                    height: loadErrCol.implicitHeight + 36
                    anchors.centerIn: parent
                    ColumnLayout {
                        id: loadErrCol
                        anchors.left: parent.left; anchors.right: parent.right; anchors.verticalCenter: parent.verticalCenter
                        anchors.leftMargin: 20; anchors.rightMargin: 20
                        spacing: 10
                        Label {
                            Layout.fillWidth: true
                            text: qsTr("无法加载应用画面")
                            color: themeManager.colors.text; font.pixelSize: 15; font.bold: true
                        }
                        Label {
                            Layout.fillWidth: true; wrapMode: Text.WrapAnywhere; maximumLineCount: 4; elide: Text.ElideRight
                            text: (tabRoot.zone.currentWorkspaceIsBrowser ? persistentBrowserLoader.errorText : liveAppWorkspaceLoader.errorText)
                                || qsTr("应用组件创建失败，请重试。")
                            color: themeManager.colors.danger; font.pixelSize: 11
                        }
                        MipoButton {
                            variant: "primary"
                            text: qsTr("重新加载")
                            onClicked: tabRoot.zone.currentWorkspaceIsBrowser
                                ? persistentBrowserLoader.scheduleReload()
                                : liveAppWorkspaceLoader.scheduleReload()
                        }
                    }
                }
            }

            // Fallback view when selected app is not an embedded QML workspace
            Item {
                anchors.fill: parent
                visible: !tabRoot.zone.currentWorkspaceIsBrowser && tabRoot.zone.currentLiveQmlEntry.length === 0

                MipoCard {
                    width: Math.min(parent.width - 48, 520)
                    height: nonQmlCol.implicitHeight + 40
                    anchors.centerIn: parent

                    ColumnLayout {
                        id: nonQmlCol
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.leftMargin: 20
                        anchors.rightMargin: 20
                        spacing: 12

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 10
                            Icon { name: "cube"; size: 20; color: themeManager.colors.accent }
                            Label {
                                Layout.fillWidth: true
                                text: tabRoot.zone.currentWorkspaceApp ? String(tabRoot.zone.currentWorkspaceApp.name || tabRoot.zone.currentWorkspaceApp.id) : qsTr("应用画面")
                                color: themeManager.colors.text
                                font.pixelSize: 15
                                font.bold: true
                            }
                            MipoBadge {
                                text: tabRoot.zone.appCategoryLabel(tabRoot.zone.currentWorkspaceApp)
                                tone: "info"
                                compact: true
                            }
                        }

                        Label {
                            Layout.fillWidth: true
                            wrapMode: Text.WordWrap
                            color: themeManager.colors.textSecondary
                            font.pixelSize: 12
                            text: (tabRoot.zone.currentWorkspaceApp && tabRoot.zone.currentWorkspaceApp.description)
                                ? String(tabRoot.zone.currentWorkspaceApp.description)
                                : qsTr("该应用通过后台沙箱执行自动化动作，执行流水会同步记录在「操作记录」中。")
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 6
                            readonly property var appEntries: tabRoot.zone.entriesForApp(tabRoot.zone.activeWorkspaceAppId).slice(0, 4)
                            visible: appEntries.length > 0

                            Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }
                            Label {
                                text: qsTr("近期操作")
                                color: themeManager.colors.text
                                font.pixelSize: 12
                                font.bold: true
                            }
                            Repeater {
                                model: parent.appEntries
                                delegate: Rectangle {
                                    required property var modelData
                                    Layout.fillWidth: true
                                    implicitHeight: 34
                                    radius: 8
                                    color: themeManager.colors.surfaceRaised
                                    border.color: modelData.outcome === "failed" ? themeManager.colors.dangerBorder : themeManager.colors.borderSubtle
                                    RowLayout {
                                        anchors.fill: parent
                                        anchors.leftMargin: 10
                                        anchors.rightMargin: 10
                                        spacing: 8
                                        Label {
                                            Layout.fillWidth: true
                                            elide: Text.ElideRight
                                            text: tabRoot.zone.entryTitle(modelData)
                                            color: themeManager.colors.text
                                            font.pixelSize: 11
                                        }
                                        Label {
                                            text: [
                                                tabRoot.zone.formatTime(modelData.at || modelData.timestamp),
                                                (modelData.detail && modelData.detail.agent) ? String(modelData.detail.agent) : ""
                                            ].filter(Boolean).join(" · ")
                                            color: themeManager.colors.muted
                                            font.pixelSize: 10
                                        }
                                        MipoBadge {
                                            text: modelData.outcome === "failed" ? qsTr("失败") : qsTr("成功")
                                            tone: modelData.outcome === "failed" ? "danger" : "success"
                                            compact: true
                                        }
                                    }
                                }
                            }
                        }

                        RowLayout {
                            spacing: 8
                            MipoButton {
                                variant: "primary"
                                visible: tabRoot.zone.currentWorkspaceApp !== null
                                text: qsTr("在主窗口打开")
                                onClicked: if (tabRoot.zone.currentWorkspaceApp) tabRoot.zone.openAppInMainRequested(tabRoot.zone.currentWorkspaceApp)
                            }
                            MipoButton {
                                visible: tabRoot.zone.browserWorkspaceApp !== null
                                text: qsTr("切回内置浏览器")
                                onClicked: tabRoot.requestSwitch(String(tabRoot.zone.browserWorkspaceApp.id || "mipo.chromium"))
                            }
                        }
                    }
                }
            }
        }
    }
}
