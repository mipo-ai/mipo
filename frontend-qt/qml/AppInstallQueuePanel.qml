import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

ColumnLayout {
    id: panel
    required property var page
    property bool showHeader: true
    visible: showHeader ? queueModel.count > 0 : queueModel.count > 0
    Layout.fillWidth: true
    spacing: 8

    // Maintain a stable ListModel updated in-place by appId so polling progress
    // every 500ms never destroys/recreates row delegates or flashes MipoLoadingIndicator.
    ListModel { id: queueModel }

    property var jobByAppId: ({})

    function syncQueueModel() {
        var rawJobs = panel.page ? panel.page.installJobs : null;
        var jobs = [];
        if (rawJobs && typeof rawJobs === "object" && isFinite(Number(rawJobs.length))) {
            var jobCount = Number(rawJobs.length);
            for (var ji = 0; ji < jobCount; ji++) jobs.push(rawJobs[ji]);
        }
        var lookup = {};
        var wantedIds = [];
        for (var i = 0; i < jobs.length; i++) {
            var job = jobs[i];
            if (!job || !job.appId) continue;
            var id = String(job.appId);
            lookup[id] = job;
            wantedIds.push(id);
        }
        panel.jobByAppId = lookup;

        // Remove rows that are no longer in installJobs
        for (var r = queueModel.count - 1; r >= 0; r--) {
            var existingId = queueModel.get(r).appId;
            if (!lookup[existingId]) {
                queueModel.remove(r);
            }
        }

        // Update existing rows in-place or append new rows
        for (var k = 0; k < wantedIds.length; k++) {
            var aid = wantedIds[k];
            var j = lookup[aid];
            var rowObj = {
                appId: aid,
                appName: String((j.app && j.app.name) || aid),
                state: String(j.state || ""),
                stage: String(j.stage || ""),
                stateText: String(panel.page.installationStateText(j) || ""),
                message: String(j.message || ""),
                downloaded: Number(j.downloaded || 0),
                total: Number(j.total || 0),
                cancelRequested: Boolean(j.cancelRequested),
                working: Boolean(panel.page.installationBusy(aid))
            };
            var foundIdx = -1;
            for (var m = 0; m < queueModel.count; m++) {
                if (queueModel.get(m).appId === aid) {
                    foundIdx = m;
                    break;
                }
            }
            if (foundIdx >= 0) {
                var cur = queueModel.get(foundIdx);
                if (cur.appName !== rowObj.appName) queueModel.setProperty(foundIdx, "appName", rowObj.appName);
                if (cur.state !== rowObj.state) queueModel.setProperty(foundIdx, "state", rowObj.state);
                if (cur.stage !== rowObj.stage) queueModel.setProperty(foundIdx, "stage", rowObj.stage);
                if (cur.stateText !== rowObj.stateText) queueModel.setProperty(foundIdx, "stateText", rowObj.stateText);
                if (cur.message !== rowObj.message) queueModel.setProperty(foundIdx, "message", rowObj.message);
                if (cur.downloaded !== rowObj.downloaded) queueModel.setProperty(foundIdx, "downloaded", rowObj.downloaded);
                if (cur.total !== rowObj.total) queueModel.setProperty(foundIdx, "total", rowObj.total);
                if (cur.cancelRequested !== rowObj.cancelRequested) queueModel.setProperty(foundIdx, "cancelRequested", rowObj.cancelRequested);
                if (cur.working !== rowObj.working) queueModel.setProperty(foundIdx, "working", rowObj.working);
            } else {
                queueModel.append(rowObj);
            }
        }
    }

    Connections {
        target: panel.page
        function onInstallJobsChanged() { panel.syncQueueModel(); }
    }
    Component.onCompleted: syncQueueModel()

    Label {
        visible: panel.showHeader
        text: panel.page.tr("apps.queueTitle", "下载安装队列 · 最多 3 个同时进行")
        color: themeManager.colors.text; font.bold: true; font.pixelSize: 13
    }
    Repeater {
        model: queueModel
        delegate: MipoCard {
            id: row
            required property string appId
            required property string appName
            required property string state
            required property string stage
            required property string stateText
            required property string message
            required property real downloaded
            required property real total
            required property bool cancelRequested
            required property bool working
            readonly property bool hasPartialResume: (row.state === "failed" || row.state === "cancelled")
                && row.downloaded > 0
                && (row.total <= 0 || row.downloaded < row.total)
            Layout.fillWidth: true
            Layout.preferredHeight: Math.max(64, content.implicitHeight + 20)
            RowLayout {
                id: content
                anchors.left: parent.left; anchors.right: parent.right; anchors.verticalCenter: parent.verticalCenter
                anchors.margins: 12; spacing: 10
                MipoLoadingIndicator { active: row.working && row.state !== "queued"; orbSize: 28 }
                ColumnLayout {
                    Layout.fillWidth: true; spacing: 3
                    Label {
                        Layout.fillWidth: true; elide: Text.ElideRight
                        text: row.appName + " · " + row.stateText
                        color: themeManager.colors.text; font.pixelSize: 13; font.bold: true
                    }
                    Label {
                        visible: text.length > 0
                        Layout.fillWidth: true
                        wrapMode: Text.WordWrap
                        maximumLineCount: 2
                        elide: Text.ElideRight
                        text: row.message
                        color: row.state === "failed" ? themeManager.colors.danger : themeManager.colors.muted
                        font.pixelSize: 11
                    }
                }
                ProgressBar {
                    visible: (row.working || row.hasPartialResume) && row.total > 0
                    Layout.preferredWidth: 120
                    value: Math.min(1, row.downloaded / Math.max(1, row.total))
                }
                Label {
                    visible: (row.working || row.hasPartialResume) && row.total > 0
                    text: Math.floor(100 * row.downloaded / Math.max(1, row.total)) + "%"
                    color: themeManager.colors.accentText; font.pixelSize: 12
                }
                MipoButton {
                    visible: row.working
                    enabled: !row.cancelRequested
                    text: panel.page.tr("app.cancel", "取消")
                    onClicked: panel.page.cancelMarketplaceInstall(row.appId)
                }
                MipoButton {
                    visible: row.state === "failed" || row.state === "cancelled"
                    text: row.hasPartialResume
                        ? panel.page.tr("apps.resumeInstall", "继续下载")
                        : panel.page.tr("apps.retryInstall", "重试")
                    onClicked: {
                        var job = panel.jobByAppId[row.appId];
                        if (job && job.app) panel.page.beginMarketplaceInstall(job.app);
                    }
                }
            }
        }
    }
}
