import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Dialogs
import "LoadTestHelpers.js" as Helpers

Rectangle {
    id: root
    property string embeddedAppId: "mipo.loadtest"
    property string embeddedAppName: qsTr("压测工具")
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
        danger: tc.danger || (isDark ? "#E86A7D" : "#C83E52"),
        dangerSoft: tc.dangerSurface || (isDark ? "#281520" : "#FCECEF")
    })

    LoadTestSidecarBridge { id: loadTestSidecar }
    readonly property var ctl: loadTestSidecar
    property var stats: ({
        running: false, completed: 0, succeeded: 0, failed: 0, successRate: 0,
        bytesReceived: 0, elapsedMs: 0, currentRps: 0, avgRps: 0,
        minMs: 0, avgMs: 0, p50Ms: 0, p95Ms: 0, p99Ms: 0, maxMs: 0,
        statusCounts: ({}), errorSamples: [], timeline: [], lastError: ""
    })
    property string targetUrl: "https://example.com/healthz"
    property string httpMethod: "GET"
    property string concurrencyText: "10"
    property string durationText: "15"
    property string totalRequestsText: "0"
    property string timeoutMsText: "10000"
    property string headersText: "Accept: application/json"
    property string bodyText: ""
    property bool bypassProxy: true
    property int payloadTab: 0
    property string noticeText: ""
    property string errorText: ""

    function refreshStats() {
        if (ctl) stats = ctl.status();
    }

    TextEdit { id: ltClipHelper; visible: false }
    function copySummary() {
        var txt = "MIPO LoadTest · " + httpMethod + " " + targetUrl
            + "\nCompleted=" + (stats.completed || 0) + " (" + Helpers.formatDurationMs(stats.elapsedMs) + ")"
            + " SuccessRate=" + Number(stats.successRate || 0).toFixed(1) + "%"
            + " AvgQPS=" + Number(stats.avgRps || 0).toFixed(1)
            + " P50=" + Helpers.formatMs(stats.p50Ms) + " P95=" + Helpers.formatMs(stats.p95Ms) + " P99=" + Helpers.formatMs(stats.p99Ms);
        ltClipHelper.text = txt; ltClipHelper.selectAll(); ltClipHelper.copy();
        noticeText = qsTr("已复制压测结果摘要到剪贴板");
    }

    function configPath() {
        return (typeof appRegistry !== "undefined" && appRegistry.appsRootPath) ? (appRegistry.appsRootPath() + "/.mipo-loadtest-config.json") : "";
    }
    function saveConfig() {
        var p = configPath();
        if (!p || typeof appRegistry === "undefined" || !appRegistry.writeTextFile) return;
        appRegistry.writeTextFile(p, JSON.stringify({ targetUrl: targetUrl, httpMethod: httpMethod, concurrencyText: concurrencyText, durationText: durationText, totalRequestsText: totalRequestsText, timeoutMsText: timeoutMsText, headersText: headersText, bodyText: bodyText, bypassProxy: bypassProxy }, null, 2));
    }
    function loadConfig() {
        var p = configPath();
        if (!p || typeof appRegistry === "undefined" || !appRegistry.readTextFile) return;
        var res = appRegistry.readTextFile(p);
        if (!res || !res.ok || !res.content) return;
        try {
            var d = JSON.parse(String(res.content));
            if (d.targetUrl) targetUrl = String(d.targetUrl);
            if (d.httpMethod) httpMethod = String(d.httpMethod);
            if (d.concurrencyText) concurrencyText = String(d.concurrencyText);
            if (d.durationText) durationText = String(d.durationText);
            if (d.totalRequestsText !== undefined) totalRequestsText = String(d.totalRequestsText);
            if (d.timeoutMsText) timeoutMsText = String(d.timeoutMsText);
            if (d.headersText !== undefined) headersText = String(d.headersText);
            if (d.bodyText !== undefined) bodyText = String(d.bodyText);
            if (typeof d.bypassProxy === "boolean") bypassProxy = d.bypassProxy;
        } catch (e) {}
    }

    function startBenchmark() {
        if (!ctl) { errorText = qsTr("未检测到压测控制器"); return; }
        saveConfig();
        errorText = "";
        noticeText = "";
        var res = ctl.start({
            url: targetUrl, method: httpMethod, headers: headersText, body: bodyText,
            concurrency: parseInt(concurrencyText, 10) || 10, durationSec: parseInt(durationText, 10) || 15,
            totalRequests: parseInt(totalRequestsText, 10) || 0, timeoutMs: parseInt(timeoutMsText, 10) || 10000,
            bypassSystemProxy: bypassProxy
        });
        if (!res.ok) errorText = res.message || qsTr("启动压测失败");
        else { refreshStats(); noticeText = qsTr("压测任务已启动"); }
    }

    Component.onCompleted: { loadConfig(); refreshStats(); }
    Shortcut { sequence: "Ctrl+Return"; onActivated: { if (!root.stats.running) root.startBenchmark(); else if (root.ctl) { root.ctl.stop(); root.refreshStats(); } } }
    Connections {
        target: root.ctl
        ignoreUnknownSignals: true
        function onProgressChanged() { root.refreshStats(); }
        function onFinished(summary) {
            root.stats = summary;
            root.noticeText = qsTr("压测完成：共执行 ") + (summary.completed || 0) + qsTr(" 次请求，平均 QPS ") + (summary.avgRps || 0);
        }
    }

    color: themeColors.bg

    FileDialog {
        id: exportDialog
        fileMode: FileDialog.SaveFile
        title: qsTr("导出压测报告")
        nameFilters: [qsTr("JSON 报告 (*.json)"), qsTr("CSV 时间序列 (*.csv)")]
        onAccepted: {
            if (!root.ctl) return;
            var res = root.ctl.exportReport(String(selectedFile));
            if (res.ok) root.noticeText = qsTr("已导出压测报告：") + res.path;
            else root.errorText = res.message || qsTr("导出失败");
        }
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 16
        spacing: 12

        // 顶部配置工具栏
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: configCol.implicitHeight + 24
            color: root.themeColors.card
            border.width: 1
            border.color: root.themeColors.border
            radius: 12

            ColumnLayout {
                id: configCol
                anchors.fill: parent
                anchors.margins: 12
                spacing: 10

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8

                    ComboBox {
                        id: methodBox
                        Layout.preferredWidth: 100
                        implicitHeight: 34
                        model: ["GET", "POST", "PUT", "DELETE", "PATCH", "HEAD"]
                        currentIndex: Math.max(0, model.indexOf(root.httpMethod))
                        enabled: !root.stats.running
                        onActivated: root.httpMethod = currentText
                        background: Rectangle { color: root.themeColors.cardAlt; border.width: 1; border.color: root.themeColors.borderStrong; radius: 8 }
                        contentItem: Label { text: methodBox.displayText; color: root.themeColors.text; font.pixelSize: 12; font.bold: true; verticalAlignment: Text.AlignVCenter; leftPadding: 10 }
                    }

                    TextField {
                        Layout.fillWidth: true
                        implicitHeight: 34
                        text: root.targetUrl
                        enabled: !root.stats.running
                        placeholderText: "https://example.com/api/health"
                        color: root.themeColors.text
                        background: Rectangle { color: root.themeColors.cardAlt; border.width: 1; border.color: root.themeColors.border; radius: 8 }
                        onTextChanged: root.targetUrl = text
                        Keys.onReturnPressed: if (!root.stats.running) root.startBenchmark()
                    }

                    LoadTestButton {
                        themeColors: root.themeColors
                        variant: root.stats.running ? "danger" : "primary"
                        text: root.stats.running ? qsTr("停止压测") : qsTr("开始压测")
                        onClicked: {
                            if (root.stats.running) {
                                if (root.ctl) root.ctl.stop();
                                root.refreshStats();
                            } else {
                                root.startBenchmark();
                            }
                        }
                    }

                    LoadTestButton {
                        themeColors: root.themeColors
                        text: qsTr("清空重置")
                        enabled: !root.stats.running
                        onClicked: {
                            if (root.ctl) root.ctl.reset();
                            root.refreshStats();
                            root.noticeText = "";
                            root.errorText = "";
                        }
                    }

                    LoadTestButton {
                        themeColors: root.themeColors
                        text: qsTr("复制摘要")
                        enabled: (root.stats.completed || 0) > 0
                        onClicked: root.copySummary()
                    }
                    LoadTestButton {
                        themeColors: root.themeColors
                        text: qsTr("导出报告")
                        enabled: !root.stats.running && (root.stats.completed || 0) > 0
                        onClicked: exportDialog.open()
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 10

                    Label { text: qsTr("并发数"); color: root.themeColors.muted; font.pixelSize: 12 }
                    TextField {
                        Layout.preferredWidth: 68; implicitHeight: 30; text: root.concurrencyText; enabled: !root.stats.running
                        color: root.themeColors.text
                        background: Rectangle { color: root.themeColors.cardAlt; border.width: 1; border.color: root.themeColors.border; radius: 7 }
                        onTextChanged: root.concurrencyText = text
                    }

                    Label { text: qsTr("时长(秒)"); color: root.themeColors.muted; font.pixelSize: 12 }
                    TextField {
                        Layout.preferredWidth: 68; implicitHeight: 30; text: root.durationText; enabled: !root.stats.running
                        color: root.themeColors.text
                        background: Rectangle { color: root.themeColors.cardAlt; border.width: 1; border.color: root.themeColors.border; radius: 7 }
                        onTextChanged: root.durationText = text
                    }

                    Label { text: qsTr("总请求(0按时长)"); color: root.themeColors.muted; font.pixelSize: 12 }
                    TextField {
                        Layout.preferredWidth: 80; implicitHeight: 30; text: root.totalRequestsText; enabled: !root.stats.running
                        color: root.themeColors.text
                        background: Rectangle { color: root.themeColors.cardAlt; border.width: 1; border.color: root.themeColors.border; radius: 7 }
                        onTextChanged: root.totalRequestsText = text
                    }

                    Label { text: qsTr("超时(ms)"); color: root.themeColors.muted; font.pixelSize: 12 }
                    TextField {
                        Layout.preferredWidth: 78; implicitHeight: 30; text: root.timeoutMsText; enabled: !root.stats.running
                        color: root.themeColors.text
                        background: Rectangle { color: root.themeColors.cardAlt; border.width: 1; border.color: root.themeColors.border; radius: 7 }
                        onTextChanged: root.timeoutMsText = text
                    }

                    CheckBox {
                        id: bypassChk
                        text: qsTr("直连目标(绕过系统代理)")
                        checked: root.bypassProxy
                        enabled: !root.stats.running
                        onToggled: { root.bypassProxy = checked; root.saveConfig(); }
                        contentItem: Label { leftPadding: bypassChk.indicator.width + 6; text: bypassChk.text; color: root.themeColors.text; font.pixelSize: 12; verticalAlignment: Text.AlignVCenter }
                    }

                    Item { Layout.fillWidth: true }

                    Repeater {
                        model: {
                            var _lang = typeof localeManager !== "undefined" ? localeManager.language : "";
                            return Helpers.presetScenarios(_lang);
                        }
                        delegate: LoadTestButton {
                            required property var modelData
                            themeColors: root.themeColors
                            compact: true
                            text: modelData.name
                            enabled: !root.stats.running
                            onClicked: {
                                root.httpMethod = modelData.method;
                                root.concurrencyText = String(modelData.concurrency);
                                root.durationText = String(modelData.durationSec);
                                root.totalRequestsText = String(modelData.totalRequests);
                                root.headersText = modelData.headers;
                                root.bodyText = modelData.body;
                                root.noticeText = qsTr("已套用模板：") + modelData.name;
                            }
                        }
                    }
                }
            }
        }

        // 状态消息条
        Rectangle {
            visible: root.errorText !== "" || root.noticeText !== ""
            Layout.fillWidth: true
            implicitHeight: 34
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

        // 指标卡片网格
        GridLayout {
            Layout.fillWidth: true
            columns: root.width < 880 ? 3 : 6
            columnSpacing: 10
            rowSpacing: 10

            Repeater {
                model: [
                    {title: qsTr("当前 / 平均 QPS"), value: Number(root.stats.currentRps || 0).toFixed(1) + " / " + Number(root.stats.avgRps || 0).toFixed(1), accent: true},
                    {title: qsTr("已完成请求"), value: String(root.stats.completed || 0) + " (" + Helpers.formatDurationMs(root.stats.elapsedMs) + ")", accent: false},
                    {title: qsTr("成功率 (2xx-3xx)"), value: Number(root.stats.successRate || 0).toFixed(1) + "% (" + (root.stats.failed || 0) + qsTr(" 失败)"), accent: false},
                    {title: qsTr("P50 / P95 延迟"), value: Helpers.formatMs(root.stats.p50Ms) + " / " + Helpers.formatMs(root.stats.p95Ms), accent: false},
                    {title: qsTr("P99 / 最大延迟"), value: Helpers.formatMs(root.stats.p99Ms) + " / " + Helpers.formatMs(root.stats.maxMs), accent: false},
                    {title: qsTr("累计接收流量"), value: Helpers.formatBytes(root.stats.bytesReceived), accent: false}
                ]
                delegate: Rectangle {
                    required property var modelData
                    Layout.fillWidth: true
                    implicitHeight: 68
                    radius: 10
                    color: root.themeColors.card
                    border.width: 1
                    border.color: modelData.accent ? root.themeColors.accent : root.themeColors.border
                    ColumnLayout {
                        anchors.fill: parent
                        anchors.margins: 10
                        spacing: 4
                        Label { text: modelData.title; color: root.themeColors.muted; font.pixelSize: 11 }
                        Label { text: modelData.value; color: modelData.accent ? root.themeColors.accent : root.themeColors.text; font.pixelSize: 15; font.bold: true }
                    }
                }
            }
        }

        // 下半部分：图表 + 请求头/Payload 与状态码分布
        SplitView {
            Layout.fillWidth: true
            Layout.fillHeight: true
            orientation: Qt.Horizontal

            LoadTestChart {
                SplitView.fillWidth: true
                SplitView.minimumWidth: 380
                themeColors: root.themeColors
                timeline: root.stats.timeline || []
            }

            Rectangle {
                SplitView.preferredWidth: 360
                SplitView.minimumWidth: 280
                color: root.themeColors.card
                border.width: 1
                border.color: root.themeColors.border
                radius: 12

                ColumnLayout {
                    anchors.fill: parent
                    anchors.margins: 12
                    spacing: 8

                    RowLayout {
                        spacing: 6
                        LoadTestButton { themeColors: root.themeColors; compact: true; text: qsTr("请求头"); activeState: root.payloadTab === 0; onClicked: root.payloadTab = 0 }
                        LoadTestButton { themeColors: root.themeColors; compact: true; text: qsTr("Body 负载"); activeState: root.payloadTab === 1; onClicked: root.payloadTab = 1 }
                        LoadTestButton { themeColors: root.themeColors; compact: true; text: qsTr("状态分布 & 错误"); activeState: root.payloadTab === 2; onClicked: root.payloadTab = 2 }
                    }

                    ScrollView {
                        visible: root.payloadTab === 0
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        TextArea {
                            text: root.headersText
                            enabled: !root.stats.running
                            color: root.themeColors.text
                            font.family: "Menlo, Consolas, monospace"
                            font.pixelSize: 12
                            background: Rectangle { color: root.themeColors.cardAlt; border.width: 1; border.color: root.themeColors.border; radius: 8 }
                            onTextChanged: root.headersText = text
                        }
                    }

                    ScrollView {
                        visible: root.payloadTab === 1
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        TextArea {
                            text: root.bodyText
                            enabled: !root.stats.running
                            color: root.themeColors.text
                            font.family: "Menlo, Consolas, monospace"
                            font.pixelSize: 12
                            background: Rectangle { color: root.themeColors.cardAlt; border.width: 1; border.color: root.themeColors.border; radius: 8 }
                            onTextChanged: root.bodyText = text
                        }
                    }

                    ScrollView {
                        visible: root.payloadTab === 2
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        ColumnLayout {
                            width: parent.width
                            spacing: 6
                            Label { text: qsTr("HTTP 状态码分布"); color: root.themeColors.muted; font.pixelSize: 11; font.bold: true }
                            Repeater {
                                model: Helpers.statusEntries(root.stats.statusCounts)
                                delegate: RowLayout {
                                    required property var modelData
                                    Layout.fillWidth: true
                                    Label { text: "HTTP " + modelData.code; color: root.themeColors.text; font.pixelSize: 12; Layout.fillWidth: true }
                                    Label { text: String(modelData.count) + qsTr(" 次"); color: root.themeColors.accent; font.pixelSize: 12; font.bold: true }
                                }
                            }
                            Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: root.themeColors.border }
                            Label { text: qsTr("错误样本（最多 20 条）"); color: root.themeColors.muted; font.pixelSize: 11; font.bold: true }
                            Repeater {
                                model: root.stats.errorSamples || []
                                delegate: Label {
                                    required property var modelData
                                    Layout.fillWidth: true
                                    wrapMode: Text.Wrap
                                    text: "• " + String(modelData)
                                    color: root.themeColors.danger
                                    font.pixelSize: 11
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
