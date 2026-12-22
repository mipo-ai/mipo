import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Effects
import "LocaleStrings.js" as Strings

Popup {
    id: panel
    property bool signedIn: false
    property var entries: []
    property bool available: true
    property bool paused: false
    property bool stopped: false
    property double activeAt: 0
    property string permissionMode: "approve_actions"
    property string errorText: ""
    property string requestId: ""
    property string controlRequestId: ""
    property var catalog: localeManager.catalog

    signal bindEmailRequested(string reason)

    readonly property bool working: activeAt > 0 && (Date.now() - activeAt < 4000)
    readonly property bool hasActiveDot: paused || working

    width: 460
    height: 580
    padding: 0
    modal: false
    focus: true
    popupType: Qt.platform.os === "osx" ? Popup.Window : Popup.Item
    closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside

    function tr(key, fallback) { return Strings.text(panel.catalog, key, fallback); }

    function refresh() {
        if (!memoryBridge.ready) return;
        requestId = memoryBridge.call("mcp.activity.read", {});
        errorText = "";
    }

    function control(action, extra) {
        if (!memoryBridge.ready) return;
        var payload = Object.assign({action: action}, extra || ({}));
        controlRequestId = memoryBridge.call("mcp.activity.control", payload);
    }

    function applyResult(result) {
        if (!result) return;
        panel.available = result.available !== false;
        panel.paused = result.paused === true;
        panel.stopped = result.stopped === true;
        panel.activeAt = Number(result.activeAt || 0);
        if (result.permissionMode) panel.permissionMode = String(result.permissionMode);
        panel.entries = result.entries || [];
        panel.errorText = "";
    }

    function isSensitive(entry) {
        if (!entry) return false;
        var tool = String(entry.toolName || "");
        if (entry.detail && entry.detail.agreement) return true;
        return [
            "browser.execute_script",
            "browser.read_passwords",
            "browser.export_cookies",
            "browser.read_private_tabs",
            "browser.shell",
            "browser.filesystem"
        ].indexOf(tool) >= 0;
    }

    function formatModifiers(modifiers) {
        if (!modifiers || typeof modifiers !== "object" || typeof modifiers.length !== "number") return "";
        var list = [];
        for (var i = 0; i < modifiers.length; i++) {
            var m = String(modifiers[i] || "");
            if (m === "control") list.push("Ctrl");
            else if (m === "shift") list.push("Shift");
            else if (m === "alt") list.push("Alt");
            else if (m === "meta") list.push("⌘");
            else if (m) list.push(m);
        }
        return list.join(" + ");
    }

    function formatTime(value) {
        if (!value) return "";
        var d = new Date(Number(value));
        if (isNaN(d.getTime())) return "";
        return Qt.formatTime(d, "HH:mm:ss");
    }

    function label(entry) {
        if (!entry) return "";
        var tool = String(entry.toolName || "");
        var detail = entry.detail || ({});
        var charsText = Strings.format(tr("activity.chars", "%1 个字符，内容已隐藏"), detail.characters || 0);
        switch (tool) {
        case "browser.list_tabs": return tr("activity.listTabs", "查看打开的标签页");
        case "browser.get_active_tab": return tr("activity.getActiveTab", "查看当前标签页");
        case "browser.read_page": return tr("activity.readPage", "读取页面文字");
        case "browser.snapshot_dom": return tr("activity.snapshotDom", "读取页面结构");
        case "browser.screenshot": return tr("activity.screenshot", "截取页面画面");
        case "browser.find_elements": return tr("activity.findElements", "查找页面元素") + (detail.query ? " · " + detail.query : "");
        case "browser.open_tab": return tr("activity.openTab", "打开新标签页") + (detail.url ? " · " + detail.url : "");
        case "browser.navigate": return tr("activity.navigate", "打开网址") + (detail.url ? " · " + detail.url : "");
        case "browser.reload_tab": return tr("activity.reloadTab", "刷新标签页");
        case "browser.go_back": return tr("activity.goBack", "后退一页");
        case "browser.go_forward": return tr("activity.goForward", "前进一页");
        case "browser.activate_tab": return tr("activity.activateTab", "切换到此标签页");
        case "browser.close_tab": return tr("activity.closeTab", "关闭标签页");
        case "browser.click":
        case "browser.element_click":
            return tr("activity.mouseClick", "鼠标 · 点击") + (detail.target ? " · " + detail.target : "");
        case "browser.scroll":
            var dirLabel = detail.direction === "up" ? qsTr("向上")
                : (detail.direction === "down" ? qsTr("向下")
                : (detail.direction === "left" ? qsTr("向左")
                : (detail.direction === "right" ? qsTr("向右") : (detail.direction || ""))));
            return tr("activity.mouseScroll", "鼠标 · 滚动") + (dirLabel ? " · " + dirLabel : "");
        case "browser.press_key":
            var modText = formatModifiers(detail.modifiers);
            var keyCombo = [modText, detail.key || ""].filter(Boolean).join(" + ");
            return tr("activity.keyboardPress", "键盘 · 按键") + (keyCombo ? " · " + keyCombo : "");
        case "browser.type":
            return tr("activity.keyboardType", "键盘 · 输入") + " · " + charsText;
        case "browser.element_fill":
            return [tr("activity.keyboardFill", "键盘 · 填写"), detail.target || "", charsText].filter(Boolean).join(" · ");
        case "browser.element_select":
            return [tr("activity.keyboard", "键盘操作"), qsTr("选择选项"), detail.target || ""].filter(Boolean).join(" · ");
        case "browser.wait_for": return tr("activity.waitFor", "等待页面出现内容") + (detail.query ? " · " + detail.query : "");
        case "browser.list_bookmarks": return tr("activity.listBookmarks", "读取书签");
        case "browser.create_bookmark": return tr("activity.createBookmark", "添加书签") + (detail.url ? " · " + detail.url : "");
        case "browser.list_history": return tr("activity.listHistory", "读取浏览历史") + (detail.query ? " · " + detail.query : "");
        case "browser.search_tabs": return tr("activity.searchTabs", "搜索已打开标签页") + (detail.query ? " · " + detail.query : "");
        case "browser.list_reading_list": return tr("activity.listReadingList", "读取稍后阅读");
        case "browser.save_reading_item": return tr("activity.saveReadingItem", "保存到稍后阅读") + (detail.url ? " · " + detail.url : "");
        case "browser.list_downloads": return tr("activity.listDownloads", "读取下载列表");
        case "browser.download_url": return tr("activity.downloadUrl", "下载文件") + (detail.url ? " · " + detail.url : "");
        case "browser.clear_site_data": return tr("activity.clearSiteData", "清除网站数据") + (detail.origin ? " · " + detail.origin : "");
        case "browser.execute_script": return tr("activity.executeScript", "在页面运行脚本");
        case "browser.read_passwords": return tr("activity.readPasswords", "读取已保存密码") + (detail.origin ? " · " + detail.origin : "");
        case "browser.export_cookies": return tr("activity.exportCookies", "导出网站登录态（Cookies）") + (detail.origin ? " · " + detail.origin : "");
        case "browser.read_private_tabs": return tr("activity.readPrivateTabs", "读取隐私窗口标签页");
        case "browser.shell": return tr("activity.shell", "在电脑上执行命令") + (detail.command ? " · " + detail.command : "");
        case "browser.filesystem": return tr("activity.filesystem", "读写电脑文件") + (detail.path ? " · " + detail.path : "");
        case "apps.invoke":
            return qsTr("应用控制 · ") + (detail.target || [detail.app_id, detail.action].filter(Boolean).join(" · ") || qsTr("执行应用操作"));
        default:
            return tool;
        }
    }

    function subtitle(entry) {
        if (!entry) return "";
        var parts = [];
        var timeStr = formatTime(entry.timestamp);
        if (timeStr) parts.push(timeStr);
        var pageText = entry.tabTitle || entry.host || "";
        if (pageText) parts.push(pageText);
        if (entry.durationMs !== undefined && entry.durationMs !== null) parts.push(entry.durationMs + " ms");
        if (entry.outcome === "failed") {
            parts.push(tr("activity.failed", "失败") + (entry.errorCode ? " (" + entry.errorCode + ")" : ""));
        }
        return parts.join(" · ");
    }

    onOpened: refresh()
    Component.onCompleted: Qt.callLater(refresh)
    Timer {
        interval: 2000; repeat: true
        running: panel.visible && typeof windowController !== "undefined" && windowController && windowController.autoRefreshEnabled === true
        onTriggered: panel.refresh()
    }

    Connections {
        target: memoryBridge
        function onReadyChanged() {
            if (memoryBridge.ready) panel.refresh();
        }
        function onReply(id, method, result) {
            if (method === "mcp.activity.read" && id === panel.requestId) {
                panel.applyResult(result);
            } else if (method === "mcp.activity.control") {
                panel.applyResult(result);
            } else if (method === "mcp.activity.record" && panel.visible) {
                panel.refresh();
            }
        }
        function onFailure(id, method, code, message) {
            if (id !== panel.requestId && id !== panel.controlRequestId) return;
            if (method !== "mcp.activity.read" && method !== "mcp.activity.control") return;
            panel.errorText = message || code || qsTr("读取 AI 操作记录失败");
        }
    }

    background: Rectangle {
        radius: 16
        color: themeManager.colors.surfaceElevated
        border.color: themeManager.colors.borderStrong
        border.width: 1
        layer.enabled: true
        layer.effect: MultiEffect {
            shadowEnabled: true
            shadowColor: themeManager.colors.shadow
            shadowBlur: 0.55
            shadowVerticalOffset: 10
        }
    }

    contentItem: ColumnLayout {
        spacing: 0

        // Header with Title + Pause/Resume + Stop + Refresh (ported from mcp-activity-button.tsx)
        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: 16
            Layout.rightMargin: 14
            Layout.topMargin: 14
            Layout.bottomMargin: 8
            spacing: 8

            Rectangle {
                Layout.preferredWidth: 28
                Layout.preferredHeight: 28
                radius: 8
                color: panel.paused ? Qt.alpha(themeManager.colors.warning, 0.16) : themeManager.colors.accentSurface
                border.color: panel.paused ? themeManager.colors.warning : themeManager.colors.accentBorder
                Icon {
                    anchors.centerIn: parent
                    name: "agent"
                    size: 16
                    color: panel.paused ? themeManager.colors.warning : themeManager.colors.accent
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 1
                Label {
                    text: panel.tr("activity.title", "AI 操作记录")
                    color: themeManager.colors.text
                    font.pixelSize: 15
                    font.bold: true
                    Layout.fillWidth: true
                    elide: Text.ElideRight
                }
                Label {
                    text: (panel.paused
                        ? (panel.stopped ? qsTr("已停止 AI 控制") : qsTr("已暂停 AI 控制"))
                        : (panel.working ? qsTr("AI 正在操作…") : qsTr("就绪 · 实时同步此设备操作")))
                        + (panel.permissionMode === "allow_all_actions" ? qsTr(" · 允许直接操作") : qsTr(" · 操作前询问"))
                    color: panel.paused ? themeManager.colors.warning : themeManager.colors.muted
                    font.pixelSize: 11
                    elide: Text.ElideRight
                    Layout.fillWidth: true
                }
            }

            MipoButton {
                implicitHeight: 28
                leftPadding: 10
                rightPadding: 10
                variant: panel.paused ? "primary" : ""
                text: panel.paused ? panel.tr("activity.resume", "继续") : panel.tr("activity.pause", "暂停 AI")
                onClicked: panel.control(panel.paused ? "resume" : "pause")
            }

            MipoButton {
                implicitHeight: 28
                leftPadding: 10
                rightPadding: 10
                variant: "danger"
                enabled: !panel.signedIn || !panel.stopped
                text: panel.tr("activity.stop", "停止 AI")
                onClicked: panel.control("stop")
            }
        }

        // Paused / Stopped Banner
        Rectangle {
            visible: panel.paused
            Layout.fillWidth: true
            Layout.leftMargin: 14
            Layout.rightMargin: 14
            Layout.bottomMargin: 8
            implicitHeight: pausedLabel.implicitHeight + 16
            radius: 10
            color: Qt.alpha(themeManager.colors.warning, themeManager.dark ? 0.14 : 0.1)
            border.color: Qt.alpha(themeManager.colors.warning, 0.4)
            Label {
                id: pausedLabel
                anchors.fill: parent
                anchors.margins: 8
                text: panel.stopped
                    ? qsTr("已停止所有 AI 控制，进行中的操作已被取消。点击「继续」后恢复。")
                    : panel.tr("activity.pausedNote", "已暂停所有 AI 控制，点「继续」后恢复。")
                color: themeManager.colors.text
                font.pixelSize: 12
                wrapMode: Text.WordWrap
            }
        }

        Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.border }

        Label {
            visible: panel.errorText.length > 0
            Layout.fillWidth: true
            Layout.margins: 16
            text: panel.errorText
            color: themeManager.colors.dangerText
            font.pixelSize: 12
            wrapMode: Text.WordWrap
        }

        ListView {
            id: activityList
            visible: panel.errorText.length === 0
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.margins: 12
            clip: true
            spacing: 6
            model: panel.entries
            delegate: Rectangle {
                required property var modelData
                width: activityList.width
                height: 64
                radius: 11
                color: themeManager.colors.surface
                border.color: panel.isSensitive(modelData)
                    ? Qt.alpha(themeManager.colors.danger, 0.45)
                    : themeManager.colors.border

                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 12
                    anchors.rightMargin: 12
                    spacing: 10

                    Rectangle {
                        Layout.preferredWidth: 32
                        Layout.preferredHeight: 32
                        radius: 8
                        color: modelData.outcome === "failed"
                            ? Qt.alpha(themeManager.colors.danger, 0.14)
                            : (panel.isSensitive(modelData)
                                ? Qt.alpha(themeManager.colors.warning, 0.16)
                                : themeManager.colors.accentSurface)
                        Icon {
                            anchors.centerIn: parent
                            name: String(modelData.toolName).indexOf("press_key") >= 0
                                || String(modelData.toolName).indexOf("type") >= 0
                                || String(modelData.toolName).indexOf("fill") >= 0
                                ? "reader"
                                : (String(modelData.toolName).indexOf("apps.") === 0 ? "layers" : "target")
                            size: 15
                            color: modelData.outcome === "failed"
                                ? themeManager.colors.dangerText
                                : (panel.isSensitive(modelData) ? themeManager.colors.warning : themeManager.colors.accent)
                        }
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 3
                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 6
                            Label {
                                text: panel.label(modelData)
                                color: themeManager.colors.text
                                font.pixelSize: 12
                                font.weight: Font.Medium
                                Layout.fillWidth: true
                                elide: Text.ElideRight
                            }
                            MipoBadge {
                                visible: panel.isSensitive(modelData)
                                text: panel.tr("activity.sensitive", "敏感")
                                tone: "danger"
                                compact: true
                            }
                        }
                        Label {
                            text: panel.subtitle(modelData)
                            color: modelData.outcome === "failed" ? themeManager.colors.dangerText : themeManager.colors.muted
                            font.pixelSize: 11
                            Layout.fillWidth: true
                            elide: Text.ElideRight
                        }
                    }

                    MipoBadge {
                        text: modelData.outcome === "failed"
                            ? panel.tr("activity.failed", "失败")
                            : panel.tr("activity.success", "成功")
                        tone: modelData.outcome === "failed" ? "danger" : "success"
                        compact: true
                    }
                }
            }

            ColumnLayout {
                visible: panel.entries.length === 0
                anchors.centerIn: parent
                width: parent.width - 40
                spacing: 8
                Rectangle {
                    Layout.alignment: Qt.AlignHCenter
                    width: 42
                    height: 42
                    radius: 12
                    color: themeManager.colors.accentSurface
                    border.color: themeManager.colors.accentBorder
                    Icon { anchors.centerIn: parent; name: "agent"; size: 20; color: themeManager.colors.accent }
                }
                Label {
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    text: panel.tr("activity.empty", "还没有 AI 操作记录")
                    color: themeManager.colors.textSecondary
                    font.pixelSize: 13
                    font.weight: Font.Medium
                }
                Label {
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    text: qsTr("AI 助手通过 MCP 执行浏览器或本机应用操作后，会实时展示在这里。")
                    color: themeManager.colors.faint
                    font.pixelSize: 11
                    wrapMode: Text.WordWrap
                }
            }
        }

        Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.border }

        // Footer with Retention Notice + Clear Button (ported from mcp-activity-button.tsx)
        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: 16
            Layout.rightMargin: 14
            Layout.topMargin: 10
            Layout.bottomMargin: 10
            spacing: 10

            Label {
                Layout.fillWidth: true
                text: panel.tr("activity.retentionNote", "记录只保存在这台电脑上，保留 7 天；隐私窗口里的操作不记录。")
                color: themeManager.colors.muted
                font.pixelSize: 11
                wrapMode: Text.WordWrap
            }

            MipoButton {
                implicitHeight: 28
                leftPadding: 10
                rightPadding: 10
                enabled: !panel.signedIn || panel.entries.length > 0
                text: panel.tr("activity.clear", "清空")
                onClicked: panel.control("clear")
            }
        }
    }
}
