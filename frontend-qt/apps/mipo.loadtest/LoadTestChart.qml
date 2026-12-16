import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Rectangle {
    id: chartRoot
    required property var themeColors
    property var timeline: []

    color: themeColors.card
    border.width: 1
    border.color: themeColors.border
    radius: 12

    onTimelineChanged: canvas.requestPaint()
    onThemeColorsChanged: canvas.requestPaint()

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 14
        spacing: 8

        RowLayout {
            Layout.fillWidth: true
            Label {
                text: qsTr("实时 QPS 与 P95 延迟趋势")
                color: chartRoot.themeColors.text
                font.pixelSize: 13
                font.bold: true
                Layout.fillWidth: true
            }
            Row {
                spacing: 12
                Row {
                    spacing: 5
                    Rectangle { width: 10; height: 10; radius: 2; color: chartRoot.themeColors.accent; anchors.verticalCenter: parent.verticalCenter }
                    Label { text: "QPS"; color: chartRoot.themeColors.muted; font.pixelSize: 11 }
                }
                Row {
                    spacing: 5
                    Rectangle { width: 10; height: 3; radius: 1; color: chartRoot.themeColors.info; anchors.verticalCenter: parent.verticalCenter }
                    Label { text: "P95 (ms)"; color: chartRoot.themeColors.muted; font.pixelSize: 11 }
                }
            }
        }

        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true

            Canvas {
                id: canvas
                anchors.fill: parent
                onPaint: {
                    var ctx = getContext("2d");
                    ctx.clearRect(0, 0, width, height);
                    var data = chartRoot.timeline || [];
                    if (!data.length) return;

                    var padL = 36, padR = 36, padT = 10, padB = 20;
                    var w = Math.max(10, width - padL - padR);
                    var h = Math.max(10, height - padT - padB);
                    var maxRps = 1, maxP95 = 1;
                    for (var i = 0; i < data.length; i++) {
                        maxRps = Math.max(maxRps, Number(data[i].rps || 0));
                        maxP95 = Math.max(maxP95, Number(data[i].p95Ms || 0));
                    }

                    ctx.strokeStyle = chartRoot.themeColors.border;
                    ctx.lineWidth = 1;
                    for (var g = 0; g <= 3; g++) {
                        var gy = padT + (h * g) / 3;
                        ctx.beginPath();
                        ctx.moveTo(padL, gy);
                        ctx.lineTo(padL + w, gy);
                        ctx.stroke();
                    }

                    var barSlot = w / Math.max(1, data.length);
                    var barW = Math.max(3, Math.min(20, barSlot * 0.62));
                    ctx.fillStyle = chartRoot.themeColors.accent;
                    for (var j = 0; j < data.length; j++) {
                        var rps = Number(data[j].rps || 0);
                        var bh = (rps / maxRps) * h;
                        var bx = padL + j * barSlot + (barSlot - barW) / 2;
                        ctx.fillRect(bx, padT + h - bh, barW, bh);
                    }

                    ctx.strokeStyle = chartRoot.themeColors.info;
                    ctx.lineWidth = 2;
                    ctx.beginPath();
                    for (var k = 0; k < data.length; k++) {
                        var p95 = Number(data[k].p95Ms || 0);
                        var px = padL + k * barSlot + barSlot / 2;
                        var py = padT + h - (p95 / maxP95) * h;
                        if (k === 0) ctx.moveTo(px, py);
                        else ctx.lineTo(px, py);
                    }
                    ctx.stroke();

                    ctx.fillStyle = chartRoot.themeColors.muted;
                    ctx.font = "10px sans-serif";
                    ctx.fillText(String(Math.round(maxRps)), 2, padT + 8);
                    ctx.fillText("0", 12, padT + h);
                    ctx.fillText(Math.round(maxP95) + "ms", padL + w + 4, padT + 8);
                }
            }

            Label {
                visible: !(chartRoot.timeline && chartRoot.timeline.length > 0)
                anchors.centerIn: parent
                text: qsTr("点击「开始压测」后每秒自动采集吞吐量与延迟分位曲线")
                color: chartRoot.themeColors.muted
                font.pixelSize: 12
            }
        }
    }
}
