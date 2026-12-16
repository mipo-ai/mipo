import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

ColumnLayout {
    id: panel

    property var manualContact: ({})
    property string productCode: "mipo.pro.perpetual"
    property string productName: ""
    property int priceCnyCents: 0
    property string deviceId: ""
    property string buyerEmail: ""
    property var manualRequests: []
    property bool submitting: false
    property bool refreshing: false
    property bool activatingKey: false
    property bool showHeader: true
    property string statusNotice: ""
    property string statusError: ""
    property string contactDraft: ""
    property string messageDraft: ""

    signal submitRequestRequested(string contact, string message)
    signal refreshRequestsRequested()
    signal activateIssuedKeyRequested(string activationKey)
    signal notifyRequested(string message)

    readonly property string channelText: String((manualContact && manualContact.contactChannel) || "").trim()
    readonly property string contactText: String((manualContact && manualContact.contactValue) || "").trim()
    readonly property string instructionsText: String((manualContact && manualContact.instructions) || "").trim()
    readonly property string wechatQrUrl: String((manualContact && manualContact.cnWechatQrDataUrl) || "").trim()
    readonly property string alipayQrUrl: String((manualContact && manualContact.cnAlipayQrDataUrl) || "").trim()
    readonly property bool hasQrCodes: wechatQrUrl.length > 0 || alipayQrUrl.length > 0
    readonly property bool hasContactInfo: contactText.length > 0 || instructionsText.length > 0
    readonly property bool allowInAppRequest: !manualContact || manualContact.allowInAppRequest !== false

    readonly property var latestRequest: {
        var list = manualRequests;
        if (list && typeof list.length === "number" && list.length > 0) return list[0];
        return null;
    }

    TextEdit {
        id: panelClipBox
        visible: false
    }

    function copyText(text, okNotice) {
        if (!text) return;
        panelClipBox.text = String(text);
        panelClipBox.selectAll();
        panelClipBox.copy();
        panelClipBox.text = "";
        if (okNotice) panel.notifyRequested(okNotice);
    }

    function formatCny(cents) {
        var val = Number(cents || 0);
        if (isNaN(val) || val <= 0) return "";
        var num = val / 100.0;
        return "¥" + ((val % 100 === 0) ? String(Math.round(num)) : num.toFixed(2));
    }

    function buildApplyText() {
        var parts = [];
        parts.push(qsTr("申请商品：") + (panel.productName.length > 0 ? panel.productName : panel.productCode));
        if (panel.priceCnyCents > 0) parts.push(qsTr("参考金额：") + panel.formatCny(panel.priceCnyCents));
        if (panel.deviceId.length > 0) parts.push(qsTr("设备 ID：") + panel.deviceId);
        if (panel.buyerEmail.length > 0) parts.push(qsTr("账号邮箱：") + panel.buyerEmail);
        return parts.join("\n");
    }

    function requestStatusLabel(st) {
        if (st === "issued") return qsTr("已签发验证码");
        if (st === "closed") return qsTr("已关闭");
        return qsTr("待管理员发码");
    }

    function requestStatusTone(st) {
        if (st === "issued") return "success";
        if (st === "closed") return "neutral";
        return "info";
    }

    spacing: 10

    // Header banner
    RowLayout {
        visible: panel.showHeader
        Layout.fillWidth: true
        spacing: 8
        MipoBadge {
            text: panel.hasQrCodes ? qsTr("扫码付款 · 人工发码") : qsTr("人工发码模式")
            tone: "info"
            dot: true
            compact: true
        }
        MipoBadge {
            visible: panel.priceCnyCents > 0
            text: qsTr("参考价格 ") + panel.formatCny(panel.priceCnyCents)
            tone: "accent"
            compact: true
        }
        Item { Layout.fillWidth: true }
    }

    Label {
        Layout.fillWidth: true
        wrapMode: Text.WordWrap
        color: themeManager.colors.muted
        font.pixelSize: 12
        text: panel.hasQrCodes
            ? qsTr("当前未开通国内在线自动支付。请使用微信或支付宝扫码后，向管理员发送申请消息，管理员核实后将为您发送授权验证码。")
            : qsTr("当前未开通在线支付。请先联系管理员发消息申请授权验证码，收到后在下方输入即可永久解锁。")
    }

    // Domestic WeChat / Alipay QR Code Display
    Rectangle {
        visible: panel.hasQrCodes
        Layout.fillWidth: true
        implicitHeight: qrCol.implicitHeight + 20
        radius: 10
        color: themeManager.colors.surfaceRaised
        border.color: themeManager.colors.border

        ColumnLayout {
            id: qrCol
            anchors.fill: parent
            anchors.margins: 10
            spacing: 8

            Label {
                text: qsTr("国内收款二维码（扫码支付后提交下方申请留言）")
                color: themeManager.colors.text
                font.pixelSize: 12
                font.weight: Font.DemiBold
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 12

                // WeChat Pay QR card
                Rectangle {
                    visible: panel.wechatQrUrl.length > 0
                    Layout.fillWidth: true
                    implicitHeight: wxBoxCol.implicitHeight + 16
                    radius: 8
                    color: themeManager.colors.surface
                    border.color: themeManager.colors.successBorder

                    ColumnLayout {
                        id: wxBoxCol
                        anchors.fill: parent
                        anchors.margins: 8
                        spacing: 6

                        Label {
                            Layout.alignment: Qt.AlignHCenter
                            text: qsTr("微信扫码付款")
                            color: themeManager.colors.success
                            font.pixelSize: 12
                            font.bold: true
                        }
                        Rectangle {
                            Layout.alignment: Qt.AlignHCenter
                            Layout.preferredWidth: 168
                            Layout.preferredHeight: 168
                            radius: 8
                            color: "#FFFFFF"
                            border.color: themeManager.colors.borderSubtle
                            Image {
                                anchors.fill: parent
                                anchors.margins: 6
                                source: panel.wechatQrUrl
                                fillMode: Image.PreserveAspectFit
                                smooth: true
                            }
                        }
                    }
                }

                // Alipay QR card
                Rectangle {
                    visible: panel.alipayQrUrl.length > 0
                    Layout.fillWidth: true
                    implicitHeight: aliBoxCol.implicitHeight + 16
                    radius: 8
                    color: themeManager.colors.surface
                    border.color: themeManager.colors.accentBorder

                    ColumnLayout {
                        id: aliBoxCol
                        anchors.fill: parent
                        anchors.margins: 8
                        spacing: 6

                        Label {
                            Layout.alignment: Qt.AlignHCenter
                            text: qsTr("支付宝扫码付款")
                            color: themeManager.colors.accent
                            font.pixelSize: 12
                            font.bold: true
                        }
                        Rectangle {
                            Layout.alignment: Qt.AlignHCenter
                            Layout.preferredWidth: 168
                            Layout.preferredHeight: 168
                            radius: 8
                            color: "#FFFFFF"
                            border.color: themeManager.colors.borderSubtle
                            Image {
                                anchors.fill: parent
                                anchors.margins: 6
                                source: panel.alipayQrUrl
                                fillMode: Image.PreserveAspectFit
                                smooth: true
                            }
                        }
                    }
                }
            }
        }
    }

    // Contact Info & Copy Apply Info Card
    Rectangle {
        Layout.fillWidth: true
        implicitHeight: contactCol.implicitHeight + 18
        radius: 10
        color: themeManager.colors.surfaceRaised
        border.color: themeManager.colors.borderSubtle

        ColumnLayout {
            id: contactCol
            anchors.fill: parent
            anchors.margins: 9
            spacing: 6

            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                visible: panel.contactText.length > 0
                Label {
                    text: (panel.channelText.length > 0 ? panel.channelText : qsTr("联系方式")) + "："
                    color: themeManager.colors.muted
                    font.pixelSize: 12
                }
                Label {
                    text: panel.contactText
                    color: themeManager.colors.text
                    font.pixelSize: 13
                    font.bold: true
                    elide: Text.ElideMiddle
                    Layout.fillWidth: true
                }
                MipoButton {
                    flat: true
                    implicitHeight: 26
                    text: qsTr("复制联系方式")
                    onClicked: panel.copyText(panel.contactText, qsTr("已复制管理员联系方式"))
                }
            }

            Label {
                visible: panel.instructionsText.length > 0
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                color: themeManager.colors.textSecondary
                font.pixelSize: 12
                text: panel.instructionsText
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                Label {
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    color: themeManager.colors.muted
                    font.pixelSize: 11
                    text: qsTr("若通过微信 / QQ / 邮件私聊管理员，请一并附上您的设备 ID。")
                }
                MipoButton {
                    implicitHeight: 28
                    enabled: panel.deviceId.length > 0
                    text: qsTr("复制申请信息（含设备 ID）")
                    onClicked: panel.copyText(panel.buildApplyText(), qsTr("已复制含设备 ID 的申请信息"))
                }
            }
        }
    }

    // In-App Message Request Form
    Rectangle {
        visible: panel.allowInAppRequest
        Layout.fillWidth: true
        implicitHeight: formCol.implicitHeight + 18
        radius: 10
        color: themeManager.colors.surfaceRaised
        border.color: themeManager.colors.border

        ColumnLayout {
            id: formCol
            anchors.fill: parent
            anchors.margins: 9
            spacing: 8

            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                Label {
                    text: qsTr("给管理员发消息申请验证码")
                    color: themeManager.colors.text
                    font.pixelSize: 13
                    font.weight: Font.DemiBold
                    Layout.fillWidth: true
                }
                MipoButton {
                    flat: true
                    implicitHeight: 26
                    iconName: "sync"
                    enabled: !panel.refreshing
                    text: panel.refreshing ? qsTr("刷新中…") : qsTr("刷新发码进度")
                    onClicked: panel.refreshRequestsRequested()
                }
            }

            MipoTextField {
                Layout.fillWidth: true
                implicitHeight: 34
                placeholderText: qsTr("您的联系方式（如微信号 / QQ / 邮箱，方便核对并发送验证码）")
                text: panel.contactDraft
                onTextEdited: panel.contactDraft = text
            }

            MipoTextField {
                Layout.fillWidth: true
                implicitHeight: 34
                placeholderText: qsTr("留言备注（例如：已微信/支付宝扫码支付，申请永久授权验证码）")
                text: panel.messageDraft
                onTextEdited: panel.messageDraft = text
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                Label {
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    color: panel.statusError.length > 0
                        ? themeManager.colors.danger
                        : (panel.statusNotice.length > 0 ? themeManager.colors.success : themeManager.colors.muted)
                    font.pixelSize: 11
                    text: panel.statusError.length > 0
                        ? panel.statusError
                        : (panel.statusNotice.length > 0 ? panel.statusNotice : qsTr("提交后将直达管理后台，管理员确认后会在此处显示验证码。"))
                }
                MipoButton {
                    variant: "primary"
                    implicitHeight: 32
                    loading: panel.submitting
                    enabled: panel.contactDraft.trim().length > 0 && !panel.submitting
                    text: panel.submitting ? qsTr("发送中…") : qsTr("发送申请消息")
                    onClicked: {
                        var msg = panel.messageDraft.trim();
                        if (msg.length === 0) msg = qsTr("申请手动签发永久授权验证码");
                        panel.submitRequestRequested(panel.contactDraft.trim(), msg);
                    }
                }
            }
        }
    }

    // Latest Manual Request Status & Issued Key Banner
    Rectangle {
        visible: panel.latestRequest !== null
        Layout.fillWidth: true
        implicitHeight: latestCol.implicitHeight + 18
        radius: 10
        color: (panel.latestRequest && panel.latestRequest.status === "issued")
            ? themeManager.colors.successSurface
            : themeManager.colors.accentSurface
        border.color: (panel.latestRequest && panel.latestRequest.status === "issued")
            ? themeManager.colors.successBorder
            : themeManager.colors.accentBorder

        ColumnLayout {
            id: latestCol
            anchors.fill: parent
            anchors.margins: 9
            spacing: 6

            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                Label {
                    text: qsTr("最近申请 ") + String((panel.latestRequest && panel.latestRequest.requestNo) || "")
                    color: themeManager.colors.text
                    font.pixelSize: 12
                    font.bold: true
                    font.family: "monospace"
                }
                MipoBadge {
                    text: panel.requestStatusLabel(String((panel.latestRequest && panel.latestRequest.status) || ""))
                    tone: panel.requestStatusTone(String((panel.latestRequest && panel.latestRequest.status) || ""))
                    compact: true
                }
                Item { Layout.fillWidth: true }
            }

            Label {
                visible: Boolean(panel.latestRequest && panel.latestRequest.adminReply)
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                color: themeManager.colors.textSecondary
                font.pixelSize: 12
                text: qsTr("管理员回复：") + String((panel.latestRequest && panel.latestRequest.adminReply) || "")
            }

            RowLayout {
                visible: Boolean(panel.latestRequest && panel.latestRequest.activationKey)
                Layout.fillWidth: true
                spacing: 8
                Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: 34
                    radius: 8
                    color: themeManager.colors.surface
                    border.color: themeManager.colors.border
                    Label {
                        anchors.centerIn: parent
                        text: String((panel.latestRequest && panel.latestRequest.activationKey) || "")
                        color: themeManager.colors.text
                        font.pixelSize: 13
                        font.bold: true
                        font.family: "monospace"
                    }
                }
                MipoButton {
                    implicitHeight: 34
                    text: qsTr("复制")
                    onClicked: panel.copyText(
                        String((panel.latestRequest && panel.latestRequest.activationKey) || ""),
                        qsTr("已复制授权验证码")
                    )
                }
                MipoButton {
                    variant: "primary"
                    implicitHeight: 34
                    enabled: !panel.activatingKey
                    loading: panel.activatingKey
                    text: qsTr("一键填入并激活")
                    onClicked: {
                        var k = String((panel.latestRequest && panel.latestRequest.activationKey) || "").trim();
                        if (k.length > 0) panel.activateIssuedKeyRequested(k);
                    }
                }
            }
        }
    }
}
