import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

ColumnLayout {
    id: tabRoot
    required property var zone

    function requestSwitch(appId) {
        var targetId = String(appId || "__overview__");
        Qt.callLater(function() {
            if (tabRoot && tabRoot.zone) tabRoot.zone.switchToWorkspaceApp(targetId);
        });
    }

    Layout.fillWidth: true
    Layout.fillHeight: true
    spacing: 0

    // Workspace target app switcher bar
    Rectangle {
        Layout.fillWidth: true
        Layout.preferredHeight: 44
        color: themeManager.colors.surfaceRaised

        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 12
            anchors.rightMargin: 12
            spacing: 8

            Label {
                text: qsTr("展示画面")
                color: themeManager.colors.muted
                font.pixelSize: 11
                font.weight: Font.DemiBold
            }

            Flickable {
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                contentWidth: switcherRow.implicitWidth
                contentHeight: height
                boundsBehavior: Flickable.StopAtBounds

                Row {
                    id: switcherRow
                    height: parent.height
                    spacing: 6

                    MipoButton {
                        anchors.verticalCenter: parent.verticalCenter
                        implicitHeight: 28
                        leftPadding: 10
                        rightPadding: 10
                        highlighted: tabRoot.zone.activeWorkspaceAppId === "__overview__"
                        variant: tabRoot.zone.activeWorkspaceAppId === "__overview__" ? "primary" : ""
                        iconName: "layers"
                        text: qsTr("工作区总览")
                        onClicked: tabRoot.requestSwitch("__overview__")
                    }

                    Repeater {
                        model: tabRoot.zone.installedApps
                        delegate: MipoButton {
                            required property var modelData
                            readonly property string appId: String(modelData.id || "")
                            anchors.verticalCenter: parent.verticalCenter
                            implicitHeight: 28
                            leftPadding: 10
                            rightPadding: 10
                            highlighted: tabRoot.zone.activeWorkspaceAppId === appId
                            variant: tabRoot.zone.activeWorkspaceAppId === appId ? "primary" : ""
                            text: String(modelData.name || appId)
                            onClicked: tabRoot.requestSwitch(appId)
                        }
                    }
                }
            }

            MipoButton {
                visible: tabRoot.zone.currentWorkspaceApp !== null
                implicitHeight: 28
                leftPadding: 10
                rightPadding: 10
                iconName: "window"
                text: qsTr("在主窗口打开")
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

    // Multi-layer live workspace stage
    Item {
        Layout.fillWidth: true
        Layout.fillHeight: true
        clip: true

        // Layer A: Multi-App AI Workspace Overview
        ScrollView {
            id: overviewScroll
            anchors.fill: parent
            visible: tabRoot.zone.activeWorkspaceAppId === "__overview__"
            clip: true
            contentWidth: availableWidth

            Item {
                width: overviewScroll.availableWidth
                implicitHeight: overviewCol.implicitHeight + 36

                ColumnLayout {
                    id: overviewCol
                    width: Math.max(0, parent.width - 36)
                    anchors.horizontalCenter: parent.horizontalCenter
                    y: 18
                    spacing: 14

                    // Real-time AI Activity Status Card
                    MipoCard {
                        Layout.fillWidth: true
                        accentBordered: tabRoot.zone.working
                        Layout.preferredHeight: statusCardCol.implicitHeight + 28

                        ColumnLayout {
                            id: statusCardCol
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.verticalCenter: parent.verticalCenter
                            anchors.leftMargin: 16
                            anchors.rightMargin: 16
                            spacing: 10

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 8
                                Icon { name: "agent"; size: 17; color: themeManager.colors.accent }
                                Label {
                                    text: qsTr("AI 工作区实时状态")
                                    color: themeManager.colors.text
                                    font.pixelSize: 14
                                    font.bold: true
                                    Layout.fillWidth: true
                                }
                                MipoBadge {
                                    text: tabRoot.zone.aiStopped
                                        ? qsTr("已停止")
                                        : (tabRoot.zone.aiPaused ? qsTr("已暂停") : (tabRoot.zone.working ? qsTr("正在运行 AI 操作") : qsTr("等待 AI 指令")))
                                    tone: tabRoot.zone.aiStopped || tabRoot.zone.aiPaused ? "warning" : (tabRoot.zone.working ? "accent" : "success")
                                    dot: true
                                    compact: true
                                }
                            }

                            Label {
                                Layout.fillWidth: true
                                wrapMode: Text.WordWrap
                                color: themeManager.colors.textSecondary
                                font.pixelSize: 12
                                text: {
                                    if (tabRoot.zone.lastAppInvoke) {
                                        return qsTr("最近一次应用操作：") + String(tabRoot.zone.lastAppInvoke.appId || "") + " · " + String(tabRoot.zone.lastAppInvoke.action || "")
                                            + qsTr("\n状态：") + (tabRoot.zone.lastAppInvoke.ok ? qsTr("执行成功") : qsTr("执行失败"))
                                            + qsTr("  ·  结果：") + String(tabRoot.zone.lastAppInvoke.resultText || "");
                                    }
                                    if (tabRoot.zone.entries.length > 0) {
                                        var latestEntry = tabRoot.zone.entries[0];
                                        var latestAgent = latestEntry && latestEntry.detail && latestEntry.detail.agent ? String(latestEntry.detail.agent) : "";
                                        return qsTr("最近一条 AI 操作：") + tabRoot.zone.entryTitle(latestEntry)
                                            + "（" + ([tabRoot.zone.formatTime(latestEntry.at || latestEntry.timestamp), latestAgent, latestEntry.host || ""].filter(Boolean).join(" · ")) + "）";
                                    }
                                    return qsTr("此工作区用于实时呈现 AI 对记忆库、原生应用（设计 / 思维导图 / openide / 三维建模 / 图片编辑 / 开发代理启动器 / 压测 / 抓包 / Concat 等）与浏览器的操作画面。当 AI 调用任一应用时，工作区会自动切换跟踪，您也可以随时点击下方任意应用亲自预览或协同操作。");
                                }
                            }

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 8
                                MipoButton {
                                    readonly property string targetAppId: tabRoot.zone.latestWorkspaceTargetAppId()
                                    visible: targetAppId.length > 0
                                    variant: "primary"
                                    implicitHeight: 30
                                    leftPadding: 12
                                    rightPadding: 12
                                    text: qsTr("切到对应应用画面")
                                    onClicked: tabRoot.requestSwitch(targetAppId)
                                }
                                MipoButton {
                                    implicitHeight: 30
                                    leftPadding: 12
                                    rightPadding: 12
                                    iconName: "bolt"
                                    text: qsTr("AI 应用与指令调试")
                                    onClicked: tabRoot.zone.activeTab = 1
                                }
                                MipoButton {
                                    implicitHeight: 30
                                    leftPadding: 12
                                    rightPadding: 12
                                    iconName: "history"
                                    text: qsTr("完整操作流水 (") + tabRoot.zone.entries.length + ")"
                                    onClicked: {
                                        tabRoot.zone.activeTab = 2;
                                        tabRoot.zone.refreshActivity();
                                    }
                                }
                                Item { Layout.fillWidth: true }
                            }
                        }
                    }

                    // Interactive Grid of All Installed Workspace Apps
                    MipoCard {
                        Layout.fillWidth: true
                        Layout.preferredHeight: appGridCol.implicitHeight + 28

                        ColumnLayout {
                            id: appGridCol
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.verticalCenter: parent.verticalCenter
                            anchors.leftMargin: 16
                            anchors.rightMargin: 16
                            spacing: 12

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 8
                                Icon { name: "layers"; size: 16; color: themeManager.colors.accent }
                                Label {
                                    text: qsTr("AI 可操控应用工作区（点击进入实时画面）")
                                    color: themeManager.colors.text
                                    font.pixelSize: 13
                                    font.bold: true
                                    Layout.fillWidth: true
                                }
                                MipoBadge {
                                    text: tabRoot.zone.installedApps.length + qsTr(" 个应用")
                                    tone: "neutral"
                                    compact: true
                                }
                            }

                            Flow {
                                id: workspaceAppFlow
                                Layout.fillWidth: true
                                spacing: 10
                                property int cardColumns: width >= 960 ? 3 : (width >= 560 ? 2 : 1)
                                property real cardWidth: cardColumns > 1
                                    ? Math.floor((width - spacing * (cardColumns - 1)) / cardColumns)
                                    : width

                                Repeater {
                                    model: tabRoot.zone.installedApps
                                    delegate: Rectangle {
                                        required property var modelData
                                        readonly property string appId: String(modelData.id || "")
                                        readonly property color brandCol: {
                                            var raw = themeManager.dark ? modelData.brandColorDark : modelData.brandColor;
                                            return raw && String(raw).length > 0 ? String(raw) : themeManager.colors.accent;
                                        }
                                        width: Math.max(200, workspaceAppFlow.cardWidth)
                                        height: 112
                                        radius: 12
                                        color: cardMouse.containsMouse ? themeManager.colors.surfaceElevated : themeManager.colors.surfaceRaised
                                        border.width: 1
                                        border.color: cardMouse.containsMouse ? themeManager.colors.accent : themeManager.colors.border

                                        ColumnLayout {
                                            anchors.fill: parent
                                            anchors.margins: 12
                                            spacing: 6

                                            RowLayout {
                                                Layout.fillWidth: true
                                                spacing: 8
                                                Rectangle {
                                                    Layout.preferredWidth: 28
                                                    Layout.preferredHeight: 28
                                                    radius: 8
                                                    color: Qt.alpha(brandCol, themeManager.dark ? 0.24 : 0.14)
                                                    border.color: Qt.alpha(brandCol, 0.45)
                                                    Label {
                                                        anchors.centerIn: parent
                                                        text: String(modelData.name || appId).slice(0, 1).toUpperCase()
                                                        color: brandCol
                                                        font.pixelSize: 13
                                                        font.bold: true
                                                    }
                                                }
                                                Label {
                                                    Layout.fillWidth: true
                                                    elide: Text.ElideRight
                                                    text: String(modelData.name || appId)
                                                    color: themeManager.colors.text
                                                    font.pixelSize: 13
                                                    font.bold: true
                                                }
                                                MipoBadge {
                                                    text: tabRoot.zone.appCategoryLabel(modelData)
                                                    tone: "neutral"
                                                    compact: true
                                                }
                                            }

                                            Label {
                                                Layout.fillWidth: true
                                                Layout.fillHeight: true
                                                maximumLineCount: 2
                                                elide: Text.ElideRight
                                                wrapMode: Text.WordWrap
                                                color: themeManager.colors.muted
                                                font.pixelSize: 11
                                                text: String(modelData.description || qsTr("点击进入此应用独立 AI 工作区，查看界面或手动测试。"))
                                            }

                                            Label {
                                                text: qsTr("进入工作区 →")
                                                color: themeManager.colors.accent
                                                font.pixelSize: 11
                                                font.weight: Font.DemiBold
                                            }
                                        }

                                        MouseArea {
                                            id: cardMouse
                                            anchors.fill: parent
                                            hoverEnabled: true
                                            cursorShape: Qt.PointingHandCursor
                                            onClicked: tabRoot.requestSwitch(appId)
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // Recent Activity Preview Card
                    MipoCard {
                        Layout.fillWidth: true
                        Layout.preferredHeight: recentCol.implicitHeight + 28

                        ColumnLayout {
                            id: recentCol
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.verticalCenter: parent.verticalCenter
                            anchors.leftMargin: 16
                            anchors.rightMargin: 16
                            spacing: 8

                            RowLayout {
                                Layout.fillWidth: true
                                Label {
                                    text: qsTr("最近 AI 操作动态")
                                    color: themeManager.colors.text
                                    font.pixelSize: 13
                                    font.bold: true
                                    Layout.fillWidth: true
                                }
                                MipoButton {
                                    flat: true
                                    implicitHeight: 26
                                    text: qsTr("查看全部 (") + tabRoot.zone.entries.length + ")"
                                    onClicked: {
                                        tabRoot.zone.activeTab = 2;
                                        tabRoot.zone.refreshActivity();
                                    }
                                }
                            }

                            Label {
                                visible: tabRoot.zone.entries.length === 0
                                Layout.fillWidth: true
                                color: themeManager.colors.muted
                                font.pixelSize: 12
                                text: qsTr("当前暂无 AI 操作流水。外部 Agent 通过 MCP 调用记忆库、应用控制或浏览器后，记录会在此实时更新。")
                            }

                            Repeater {
                                model: tabRoot.zone.entries.slice(0, 5)
                                delegate: Rectangle {
                                    required property var modelData
                                    Layout.fillWidth: true
                                    height: 42
                                    radius: 8
                                    color: themeManager.colors.surfaceRaised
                                    border.color: themeManager.colors.border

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
                                            font.pixelSize: 12
                                        }
                                        Label {
                                            text: [
                                                tabRoot.zone.formatTime(modelData.at || modelData.timestamp),
                                                (modelData.detail && modelData.detail.agent) ? String(modelData.detail.agent) : "",
                                                modelData.host || "",
                                                (modelData.outcome === "failed" && modelData.errorCode) ? String(modelData.errorCode) : ""
                                            ].filter(Boolean).join(" · ")
                                            color: themeManager.colors.muted
                                            font.pixelSize: 11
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
                    }
                }
            }
        }

        // Layer B: Live Non-Browser App Workspace
        Item {
            anchors.fill: parent
            visible: tabRoot.zone.activeTab === 0
                && tabRoot.zone.activeWorkspaceAppId !== "__overview__"

            AppViewLoader {
                id: liveAppWorkspaceLoader
                objectName: "aiZoneLiveAppLoader"
                anchors.fill: parent
                active: (tabRoot.zone.open || tabRoot.zone.aiSandboxWarm) && tabRoot.zone.activeTab === 0 && tabRoot.zone.currentLiveQmlEntry.length > 0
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
                active: liveAppWorkspaceLoader.active && liveAppWorkspaceLoader.status === Loader.Loading
                title: qsTr("正在加载 ") + (tabRoot.zone.currentWorkspaceApp ? String(tabRoot.zone.currentWorkspaceApp.name || tabRoot.zone.currentWorkspaceApp.id || qsTr("应用")) : qsTr("应用")) + "…"
                subtitle: qsTr("正在初始化独立 AI 工作区，请稍候…")
            }

            Item {
                anchors.fill: parent
                visible: liveAppWorkspaceLoader.active && liveAppWorkspaceLoader.status === Loader.Error
                MipoCard {
                    width: Math.min(parent.width - 48, 520)
                    height: loadErrCol.implicitHeight + 36
                    anchors.centerIn: parent
                    ColumnLayout {
                        id: loadErrCol
                        anchors.left: parent.left; anchors.right: parent.right; anchors.verticalCenter: parent.verticalCenter
                        anchors.leftMargin: 20; anchors.rightMargin: 20
                        spacing: 10
                        Label {
                            Layout.fillWidth: true
                            text: qsTr("无法加载应用界面")
                            color: themeManager.colors.text; font.pixelSize: 15; font.bold: true
                        }
                        Label {
                            Layout.fillWidth: true; wrapMode: Text.WrapAnywhere; maximumLineCount: 4; elide: Text.ElideRight
                            text: liveAppWorkspaceLoader.errorText || qsTr("应用组件创建失败，请查看应用日志。")
                            color: themeManager.colors.danger; font.pixelSize: 11
                        }
                        RowLayout {
                            spacing: 8
                            MipoButton {
                                variant: "primary"
                                text: qsTr("重新加载")
                                onClicked: liveAppWorkspaceLoader.scheduleReload()
                            }
                            MipoButton {
                                flat: true
                                text: qsTr("返回总览")
                                onClicked: tabRoot.requestSwitch("__overview__")
                            }
                        }
                    }
                }
            }

            // Fallback view when selected app is not an embedded QML workspace
            Item {
                anchors.fill: parent
                visible: tabRoot.zone.currentLiveQmlEntry.length === 0

                MipoCard {
                    width: Math.min(parent.width - 48, 560)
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
                                text: tabRoot.zone.currentWorkspaceApp ? String(tabRoot.zone.currentWorkspaceApp.name || tabRoot.zone.currentWorkspaceApp.id) : qsTr("应用工作区")
                                color: themeManager.colors.text
                                font.pixelSize: 16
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
                                : qsTr("该应用通过后台沙箱执行 AI 自动化指令，所有调用记录均隔离展示在当前 AI 操作区，不会干扰外部界面。")
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 6
                            readonly property var appEntries: tabRoot.zone.entriesForApp(tabRoot.zone.activeWorkspaceAppId).slice(0, 6)
                            visible: appEntries.length > 0

                            Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }
                            Label {
                                text: qsTr("该应用近期 AI 操作记录")
                                color: themeManager.colors.text
                                font.pixelSize: 12
                                font.bold: true
                            }
                            Repeater {
                                model: parent.appEntries
                                delegate: Rectangle {
                                    required property var modelData
                                    Layout.fillWidth: true
                                    implicitHeight: 36
                                    radius: 8
                                    color: themeManager.colors.surfaceRaised
                                    border.color: modelData.outcome === "failed" ? themeManager.colors.dangerBorder : themeManager.colors.border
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
                                text: qsTr("去指令调试台执行动作")
                                onClicked: {
                                    if (tabRoot.zone.currentWorkspaceApp) tabRoot.zone.selectSandboxApp(String(tabRoot.zone.currentWorkspaceApp.id || ""));
                                    tabRoot.zone.activeTab = 1;
                                }
                            }
                            MipoButton {
                                flat: true
                                text: qsTr("返回总览")
                                onClicked: tabRoot.requestSwitch("__overview__")
                            }
                        }
                    }
                }
            }
        }
    }
}
