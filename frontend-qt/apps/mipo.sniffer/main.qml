import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Dialogs
import "SnifferHelpers.js" as Helpers

Rectangle {
    id: root
    property string embeddedAppId: "mipo.sniffer"
    property string embeddedAppName: qsTr("抓包工具")
    property bool closeableSurface: false
    signal closeRequested()

    readonly property bool isDark: (typeof themeManager !== "undefined" && themeManager) ? themeManager.dark : true
    readonly property var tc: (typeof themeManager !== "undefined" && themeManager.colors) ? themeManager.colors : ({})
    readonly property var themeColors: ({
        bg: tc.canvas || (isDark ? "#070B16" : "#F3F6FC"),
        card: tc.surface || (isDark ? "#0E1529" : "#FFFFFF"),
        cardAlt: tc.surfaceRaised || (isDark ? "#131C35" : "#F7F9FE"),
        hover: tc.hover || (isDark ? "#1A2544" : "#E8EEFA"),
        border: tc.border || (isDark ? "#202C4D" : "#DDE4F2"),
        borderStrong: tc.borderStrong || (isDark ? "#314372" : "#C2CEE6"),
        text: tc.text || (isDark ? "#F3F6FE" : "#0F172A"),
        muted: tc.muted || (isDark ? "#8A99BC" : "#61708F"),
        accent: tc.accent || (isDark ? "#6382FF" : "#3D5AF1"),
        accentHover: tc.accentHover || (isDark ? "#7B97FF" : "#2F4AE0"),
        accentSoft: tc.accentSurface || (isDark ? "#141D3D" : "#EDF1FF"),
        success: tc.success || (isDark ? "#42C49E" : "#1D8A6B"),
        info: tc.info || (isDark ? "#68A8FF" : "#2B6BE0"),
        warning: tc.warning || (isDark ? "#F5C469" : "#B87A14"),
        danger: tc.danger || (isDark ? "#E86A7D" : "#C83E52"),
        dangerSoft: tc.dangerSurface || (isDark ? "#281520" : "#FCECEF")
    })

    SnifferSidecarBridge { id: snifferSidecar }
    readonly property var ctl: snifferSidecar
    property var statusInfo: ({ running: false, port: 8888, proxyUrl: "http://127.0.0.1:8888", flowCount: 0, lastError: "" })
    property string portText: "8888"
    property string searchText: ""
    property string methodFilter: "ALL"
    property string statusFilter: "all"
    property var flows: []
    property int selectedFlowId: 0
    property var selectedFlowDetail: null
    property string noticeText: ""
    property string errorText: ""

    TextEdit { id: clipboardHelper; visible: false }
    function copyText(text) {
        clipboardHelper.text = String(text || "");
        clipboardHelper.selectAll();
        clipboardHelper.copy();
    }

    function snifferConfigPath() {
        return (typeof appRegistry !== "undefined" && appRegistry.appsRootPath) ? (appRegistry.appsRootPath() + "/.mipo-sniffer-config.json") : "";
    }
    function saveSnifferConfig() {
        var p = snifferConfigPath();
        if (p && typeof appRegistry !== "undefined" && appRegistry.writeTextFile) {
            appRegistry.writeTextFile(p, JSON.stringify({ portText: portText }, null, 2));
        }
    }
    function loadSnifferConfig() {
        var p = snifferConfigPath();
        if (!p || typeof appRegistry === "undefined" || !appRegistry.readTextFile) return;
        var res = appRegistry.readTextFile(p);
        if (res && res.ok && res.content) {
            try { var d = JSON.parse(String(res.content)); if (d.portText) portText = String(d.portText); } catch (e) {}
        }
    }

    function refreshAll() {
        if (!ctl) return;
        statusInfo = ctl.status();
        flows = ctl.listFlows(searchText, methodFilter, statusFilter);
        if (selectedFlowId > 0) {
            selectedFlowDetail = ctl.flowDetail(selectedFlowId);
        }
    }

    function toggleCapture() {
        if (!ctl) {
            errorText = qsTr("未检测到抓包控制器");
            return;
        }
        errorText = "";
        noticeText = "";
        if (statusInfo.running) {
            ctl.stop();
            refreshAll();
            noticeText = qsTr("已停止抓包代理监听");
        } else {
            var p = parseInt(portText, 10);
            var res = ctl.start({port: isNaN(p) ? 8888 : p});
            if (!res.ok) errorText = res.message || qsTr("启动抓包监听失败");
            else {
                portText = String(res.port || 8888);
                saveSnifferConfig();
                noticeText = qsTr("抓包监听已启动：") + (res.proxyUrl || "");
            }
            refreshAll();
        }
    }

    Component.onCompleted: { loadSnifferConfig(); refreshAll(); }
    Connections {
        target: root.ctl
        ignoreUnknownSignals: true
        function onStateChanged() { root.refreshAll(); }
        function onFlowsChanged() { root.refreshAll(); }
    }

    color: themeColors.bg

    FileDialog {
        id: harDialog
        fileMode: FileDialog.SaveFile
        title: qsTr("导出 HAR 1.2 抓包文件")
        nameFilters: ["HAR Archive (*.har)", "JSON (*.json)"]
        onAccepted: {
            if (!root.ctl) return;
            var res = root.ctl.exportHar(String(selectedFile));
            if (res.ok) root.noticeText = qsTr("已导出 ") + (res.count || 0) + qsTr(" 条记录到：") + res.path;
            else root.errorText = res.message || qsTr("导出 HAR 失败");
        }
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 16
        spacing: 12

        // 顶部监听与筛选栏
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: topCol.implicitHeight + 24
            color: root.themeColors.card
            border.width: 1
            border.color: root.themeColors.border
            radius: 12

            ColumnLayout {
                id: topCol
                anchors.fill: parent
                anchors.margins: 12
                spacing: 10

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8

                    Rectangle {
                        width: 10; height: 10; radius: 5
                        color: root.statusInfo.running ? root.themeColors.success : root.themeColors.muted
                    }
                    Label {
                        text: root.statusInfo.running ? (qsTr("监听中 · ") + root.statusInfo.proxyUrl) : qsTr("抓包代理未启动")
                        color: root.themeColors.text
                        font.pixelSize: 13
                        font.bold: true
                    }

                    Label { text: qsTr("端口"); color: root.themeColors.muted; font.pixelSize: 12 }
                    TextField {
                        Layout.preferredWidth: 74
                        implicitHeight: 32
                        text: root.portText
                        enabled: !root.statusInfo.running
                        color: root.themeColors.text
                        background: Rectangle { color: root.themeColors.cardAlt; border.width: 1; border.color: root.themeColors.border; radius: 7 }
                        onTextChanged: root.portText = text
                    }

                    SnifferButton {
                        themeColors: root.themeColors
                        variant: root.statusInfo.running ? "danger" : "primary"
                        text: root.statusInfo.running ? qsTr("停止抓包") : qsTr("开启抓包")
                        onClicked: root.toggleCapture()
                    }

                    SnifferButton {
                        themeColors: root.themeColors
                        text: qsTr("复制代理环境变量")
                        onClicked: {
                            var proxy = root.statusInfo.proxyUrl || ("http://127.0.0.1:" + root.portText);
                            var cmd = Qt.platform.os === "windows"
                                ? ('$env:HTTP_PROXY="' + proxy + '"; $env:HTTPS_PROXY="' + proxy + '"')
                                : ("export HTTP_PROXY=" + proxy + " HTTPS_PROXY=" + proxy + " http_proxy=" + proxy + " https_proxy=" + proxy);
                            root.copyText(cmd);
                            root.noticeText = qsTr("已复制终端代理变量：") + proxy + qsTr("（可直接配合「开发代理启动器」使用）");
                        }
                    }

                    Item { Layout.fillWidth: true }

                    SnifferButton {
                        themeColors: root.themeColors
                        text: qsTr("清空")
                        enabled: root.flows.length > 0
                        onClicked: {
                            if (root.ctl) root.ctl.clearFlows();
                            root.selectedFlowId = 0;
                            root.selectedFlowDetail = null;
                            root.refreshAll();
                        }
                    }

                    SnifferButton {
                        themeColors: root.themeColors
                        text: qsTr("导出 HAR")
                        enabled: root.flows.length > 0
                        onClicked: harDialog.open()
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8

                    TextField {
                        Layout.fillWidth: true
                        implicitHeight: 32
                        placeholderText: qsTr("按域名、路径、URL 或 Content-Type 搜索…")
                        text: root.searchText
                        color: root.themeColors.text
                        background: Rectangle { color: root.themeColors.cardAlt; border.width: 1; border.color: root.themeColors.border; radius: 8 }
                        onTextChanged: { root.searchText = text; root.refreshAll(); }
                    }

                    ComboBox {
                        id: methodBox
                        Layout.preferredWidth: 112; implicitHeight: 32
                        model: ["ALL", "GET", "POST", "PUT", "DELETE", "CONNECT"]
                        onActivated: { root.methodFilter = currentText; root.refreshAll(); }
                        background: Rectangle { color: root.themeColors.cardAlt; border.width: 1; border.color: root.themeColors.borderStrong; radius: 8 }
                        contentItem: Label { text: methodBox.displayText; color: root.themeColors.text; font.pixelSize: 12; verticalAlignment: Text.AlignVCenter; leftPadding: 10 }
                    }

                    ComboBox {
                        id: statusBox
                        Layout.preferredWidth: 100; implicitHeight: 32
                        model: ["all", "2xx", "3xx", "4xx", "5xx"]
                        onActivated: { root.statusFilter = currentText; root.refreshAll(); }
                        background: Rectangle { color: root.themeColors.cardAlt; border.width: 1; border.color: root.themeColors.borderStrong; radius: 8 }
                        contentItem: Label { text: statusBox.displayText; color: root.themeColors.text; font.pixelSize: 12; verticalAlignment: Text.AlignVCenter; leftPadding: 10 }
                    }

                    SnifferButton {
                        visible: root.searchText.length > 0 || root.methodFilter !== "ALL" || root.statusFilter !== "all"
                        themeColors: root.themeColors; compact: true; text: qsTr("重置筛选")
                        onClicked: { root.searchText = ""; root.methodFilter = "ALL"; root.statusFilter = "all"; methodBox.currentIndex = 0; statusBox.currentIndex = 0; root.refreshAll(); }
                    }

                    Label {
                        text: qsTr("共 ") + root.flows.length + qsTr(" 条")
                        color: root.themeColors.muted
                        font.pixelSize: 12
                    }
                }
            }
        }

        Rectangle {
            visible: root.errorText !== "" || root.noticeText !== ""
            Layout.fillWidth: true
            implicitHeight: 32
            radius: 8
            color: root.errorText !== "" ? root.themeColors.dangerSoft : root.themeColors.accentSoft
            Label {
                anchors.verticalCenter: parent.verticalCenter
                anchors.left: parent.left
                anchors.leftMargin: 12
                text: root.errorText !== "" ? root.errorText : root.noticeText
                color: root.errorText !== "" ? root.themeColors.danger : root.themeColors.text
                font.pixelSize: 12
            }
        }

        // 左右分栏：流列表 + 报文检视器
        SplitView {
            Layout.fillWidth: true
            Layout.fillHeight: true
            orientation: Qt.Horizontal

            Rectangle {
                SplitView.preferredWidth: 520
                SplitView.minimumWidth: 360
                color: root.themeColors.card
                border.width: 1
                border.color: root.themeColors.border
                radius: 12

                ColumnLayout {
                    anchors.fill: parent
                    anchors.margins: 10
                    spacing: 6

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        Label { text: qsTr("状态"); color: root.themeColors.muted; font.pixelSize: 11; font.bold: true; Layout.preferredWidth: 44 }
                        Label { text: qsTr("方法"); color: root.themeColors.muted; font.pixelSize: 11; font.bold: true; Layout.preferredWidth: 68 }
                        Label { text: qsTr("主机与路径"); color: root.themeColors.muted; font.pixelSize: 11; font.bold: true; Layout.fillWidth: true }
                        Label { text: qsTr("耗时"); color: root.themeColors.muted; font.pixelSize: 11; font.bold: true; Layout.preferredWidth: 58 }
                        Label { text: qsTr("大小"); color: root.themeColors.muted; font.pixelSize: 11; font.bold: true; Layout.preferredWidth: 64 }
                    }
                    Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: root.themeColors.border }

                    ListView {
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        clip: true
                        spacing: 4
                        model: root.flows
                        delegate: Rectangle {
                            id: flowRow
                            required property var modelData
                            width: ListView.view.width
                            height: 36
                            radius: 7
                            readonly property bool selected: root.selectedFlowId === flowRow.modelData.id
                            color: selected ? root.themeColors.accentSoft : (rowMouse.containsMouse ? root.themeColors.hover : "transparent")
                            border.width: selected ? 1 : 0
                            border.color: root.themeColors.accent

                            RowLayout {
                                anchors.fill: parent
                                anchors.leftMargin: 6
                                anchors.rightMargin: 6
                                spacing: 8

                                Label {
                                    text: flowRow.modelData.status > 0 ? String(flowRow.modelData.status) : "..."
                                    color: Helpers.statusColor(flowRow.modelData.status, root.themeColors)
                                    font.pixelSize: 11
                                    font.bold: true
                                    Layout.preferredWidth: 44
                                }
                                Label {
                                    text: flowRow.modelData.method || ""
                                    color: flowRow.modelData.protocol === "HTTPS-TUNNEL" ? root.themeColors.warning : root.themeColors.accent
                                    font.pixelSize: 11
                                    font.bold: true
                                    Layout.preferredWidth: 68
                                    elide: Text.ElideRight
                                }
                                Label {
                                    text: (flowRow.modelData.host || "") + (flowRow.modelData.path || "")
                                    color: root.themeColors.text
                                    font.pixelSize: 12
                                    elide: Text.ElideRight
                                    Layout.fillWidth: true
                                }
                                Label {
                                    text: Helpers.formatMs(flowRow.modelData.durationMs)
                                    color: root.themeColors.muted
                                    font.pixelSize: 11
                                    Layout.preferredWidth: 58
                                }
                                Label {
                                    text: Helpers.formatBytes(flowRow.modelData.resBytes)
                                    color: root.themeColors.muted
                                    font.pixelSize: 11
                                    Layout.preferredWidth: 64
                                }
                            }

                            MouseArea {
                                id: rowMouse
                                anchors.fill: parent
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                onClicked: {
                                    root.selectedFlowId = flowRow.modelData.id;
                                    if (root.ctl) root.selectedFlowDetail = root.ctl.flowDetail(flowRow.modelData.id);
                                }
                            }
                        }
                    }
                }
            }

            SnifferDetailPane {
                SplitView.fillWidth: true
                SplitView.minimumWidth: 340
                themeColors: root.themeColors
                flow: root.selectedFlowDetail
                onReplayRequested: function(flowId) {
                    if (!root.ctl) return;
                    var res = root.ctl.replayFlow(flowId);
                    if (res.ok) {
                        root.selectedFlowId = res.flowId;
                        root.noticeText = qsTr("重放成功：HTTP ") + res.status + " · " + Helpers.formatMs(res.durationMs);
                    } else {
                        root.errorText = res.error || res.message || qsTr("重放失败");
                    }
                    root.refreshAll();
                }
                onCopyCurlRequested: function(flowObj) {
                    root.copyText(Helpers.buildCurl(flowObj));
                    root.noticeText = qsTr("已复制 cURL 命令到剪贴板");
                }
                onCopyBodyRequested: function(flowObj) {
                    root.copyText(Helpers.tryPrettyBody(flowObj.responseBody || ""));
                    root.noticeText = qsTr("已复制响应正文到剪贴板");
                }
            }
        }
    }
}
