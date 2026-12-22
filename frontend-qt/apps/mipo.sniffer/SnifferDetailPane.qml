import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "SnifferHelpers.js" as Helpers

Rectangle {
    id: detailRoot
    required property var themeColors
    property var flow: null
    property int inspectTab: 0 // 0=Response, 1=Request, 2=Overview
    signal replayRequested(int flowId)
    signal copyCurlRequested(var flow)
    signal copyBodyRequested(var flow)

    color: themeColors.card
    border.width: 1
    border.color: themeColors.border
    radius: 12

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 12
        spacing: 8

        RowLayout {
            Layout.fillWidth: true
            spacing: 8
            Label {
                text: detailRoot.flow ? ("#" + detailRoot.flow.id + " · " + (detailRoot.flow.method || "") + " " + (detailRoot.flow.url || "")) : qsTr("请选择左侧一条抓包记录")
                color: detailRoot.themeColors.text
                font.pixelSize: 13
                font.bold: true
                elide: Text.ElideMiddle
                Layout.fillWidth: true
            }
            SnifferButton {
                themeColors: detailRoot.themeColors
                compact: true
                text: qsTr("重放请求")
                enabled: detailRoot.flow !== null && detailRoot.flow.protocol === "HTTP"
                onClicked: if (detailRoot.flow) detailRoot.replayRequested(detailRoot.flow.id)
            }
            SnifferButton {
                themeColors: detailRoot.themeColors
                compact: true
                text: qsTr("复制 cURL")
                enabled: detailRoot.flow !== null
                onClicked: if (detailRoot.flow) detailRoot.copyCurlRequested(detailRoot.flow)
            }
            SnifferButton {
                themeColors: detailRoot.themeColors
                compact: true
                text: qsTr("复制响应体")
                enabled: detailRoot.flow !== null && Boolean(detailRoot.flow.responseBody)
                onClicked: if (detailRoot.flow) detailRoot.copyBodyRequested(detailRoot.flow)
            }
        }

        RowLayout {
            visible: detailRoot.flow !== null
            spacing: 6
            SnifferButton { themeColors: detailRoot.themeColors; compact: true; text: qsTr("响应内容"); activeState: detailRoot.inspectTab === 0; onClicked: detailRoot.inspectTab = 0 }
            SnifferButton { themeColors: detailRoot.themeColors; compact: true; text: qsTr("请求报文"); activeState: detailRoot.inspectTab === 1; onClicked: detailRoot.inspectTab = 1 }
            SnifferButton { themeColors: detailRoot.themeColors; compact: true; text: qsTr("链路摘要"); activeState: detailRoot.inspectTab === 2; onClicked: detailRoot.inspectTab = 2 }
        }

        Rectangle {
            visible: detailRoot.flow === null
            Layout.fillWidth: true
            Layout.fillHeight: true
            color: detailRoot.themeColors.cardAlt
            radius: 8
            Label {
                anchors.centerIn: parent
                text: qsTr("点击任意捕获记录即可查看 Headers、JSON 响应体、耗时并支持一键重放")
                color: detailRoot.themeColors.muted
                font.pixelSize: 12
            }
        }

        ScrollView {
            visible: detailRoot.flow !== null
            Layout.fillWidth: true
            Layout.fillHeight: true
            TextArea {
                readOnly: true
                wrapMode: TextEdit.Wrap
                color: detailRoot.themeColors.text
                font.family: "Menlo, Consolas, monospace"
                font.pixelSize: 12
                background: Rectangle { color: detailRoot.themeColors.cardAlt; border.width: 1; border.color: detailRoot.themeColors.border; radius: 8 }
                text: {
                    if (!detailRoot.flow) return "";
                    if (detailRoot.inspectTab === 0) {
                        return "=== Response Headers ===\n"
                            + (detailRoot.flow.responseHeaders || qsTr("(无)"))
                            + "\n\n=== Response Body ===\n"
                            + Helpers.tryPrettyBody(detailRoot.flow.responseBody);
                    }
                    if (detailRoot.inspectTab === 1) {
                        return "=== Request Headers ===\n"
                            + (detailRoot.flow.requestHeaders || qsTr("(无)"))
                            + "\n\n=== Request Body ===\n"
                            + Helpers.tryPrettyBody(detailRoot.flow.requestBody);
                    }
                    return "URL: " + (detailRoot.flow.url || "") + "\n"
                        + qsTr("协议: ") + (detailRoot.flow.protocol || "") + "\n"
                        + qsTr("主机: ") + (detailRoot.flow.host || "") + ":" + (detailRoot.flow.port || "") + "\n"
                        + qsTr("状态码: ") + (detailRoot.flow.status || 0) + " " + (detailRoot.flow.statusText || "") + "\n"
                        + "Content-Type: " + (detailRoot.flow.contentType || "-") + "\n"
                        + qsTr("耗时: ") + Helpers.formatMs(detailRoot.flow.durationMs) + "\n"
                        + qsTr("上行 / 下行: ") + Helpers.formatBytes(detailRoot.flow.reqBytes) + " / " + Helpers.formatBytes(detailRoot.flow.resBytes) + "\n"
                        + (detailRoot.flow.error ? (qsTr("错误: ") + detailRoot.flow.error + "\n") : "");
                }
            }
        }
    }
}
