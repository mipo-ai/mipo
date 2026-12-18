import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Effects

Item {
    id: toast

    property bool open: false
    property var payload: null
    property real anchorCenterX: 0
    property int dismissIntervalMs: 5000

    signal actionRequested(string kind, bool mainReadyToRestart)
    signal dismissed()

    readonly property string payloadKind: (payload && payload.kind) ? String(payload.kind) : ""
    readonly property bool mainReady: Boolean(payload && payload.mainReadyToRestart)
    readonly property var subApps: (payload && payload.subApps && typeof payload.subApps.length === "number")
        ? payload.subApps
        : []

    function showPayload(nextPayload) {
        if (!nextPayload || !nextPayload.signature) return;
        payload = nextPayload;
        progressFill.width = cardRect.width;
        open = true;
        progressAnim.stop();
        if (!themeManager.reducedMotion) {
            progressAnim.duration = Math.max(200, dismissIntervalMs);
            progressAnim.start();
        }
        autoDismissTimer.restart();
    }

    function dismiss() {
        autoDismissTimer.stop();
        progressAnim.stop();
        if (open) {
            open = false;
            toast.dismissed();
        }
    }

    function badgeLabel() {
        if (payloadKind === "main") return qsTr("主应用更新");
        if (payloadKind === "subapps") return qsTr("子应用更新");
        return qsTr("发现新版本");
    }

    function versionPillText() {
        if (payloadKind === "main") {
            var latest = String((payload && payload.mainLatestVersion) || "");
            return latest ? ("v" + latest) : qsTr("新版本");
        }
        if (payloadKind === "subapps") {
            if (subApps.length === 1 && subApps[0].latestVersion) {
                return "v" + String(subApps[0].latestVersion);
            }
            return String(subApps.length) + qsTr(" 项");
        }
        return String((payload && payload.totalCount) || 0) + qsTr(" 项");
    }

    function titleText() {
        if (payloadKind === "main") {
            return mainReady
                ? qsTr("MIPO HUB 新版本已就绪")
                : qsTr("发现 MIPO HUB 主应用新版本");
        }
        if (payloadKind === "subapps") {
            if (subApps.length === 1) {
                return qsTr("子应用「%1」有新版本").arg(String(subApps[0].name || subApps[0].id || ""));
            }
            return qsTr("发现 %1 个子应用有新版本").arg(subApps.length);
        }
        return qsTr("主应用与 %1 个子应用有更新").arg(subApps.length);
    }

    function detailText() {
        if (payloadKind === "main") {
            var cur = String((payload && payload.mainCurrentVersion) || "");
            var lat = String((payload && payload.mainLatestVersion) || "");
            var verSpan = (cur && lat) ? ("v" + cur + " → v" + lat) : (lat ? ("v" + lat) : "");
            var hint = mainReady ? qsTr("点击立即重启，或退出/空闲 10 分钟自动更新") : qsTr("正在后台自动下载，点击查看进度");
            return verSpan ? (verSpan + " · " + hint) : hint;
        }
        if (payloadKind === "subapps") {
            if (subApps.length === 1) {
                var a = subApps[0];
                var span = (a.currentVersion && a.latestVersion)
                    ? ("v" + a.currentVersion + " → v" + a.latestVersion)
                    : (a.latestVersion ? ("v" + a.latestVersion) : "");
                return span ? (span + " · " + qsTr("点击前往应用市场更新")) : qsTr("点击前往应用市场更新");
            }
            var names = [];
            for (var i = 0; i < Math.min(subApps.length, 2); i++) {
                names.push(String(subApps[i].name || subApps[i].id || ""));
            }
            var suffix = subApps.length > 2 ? qsTr(" 等") : "";
            return names.join("、") + suffix + " · " + qsTr("点击前往应用市场更新");
        }
        var mainVer = String((payload && payload.mainLatestVersion) || "");
        var firstSub = subApps.length > 0 ? String(subApps[0].name || subApps[0].id || "") : "";
        var prefix = (mainVer ? ("MIPO HUB v" + mainVer) : "MIPO HUB")
            + (firstSub ? (" · " + firstSub + (subApps.length > 1 ? qsTr(" 等") : "")) : "");
        return prefix + " · " + qsTr("点击查看全部更新");
    }

    width: 316
    height: cardRect.implicitHeight + 8
    visible: true
    z: 58

    onOpenChanged: {
        if (open) {
            if (!toastPopup.visible) toastPopup.open();
        } else {
            if (toastPopup.visible) toastPopup.close();
        }
    }

    x: {
        var pw = parent ? parent.width : 1200;
        var desired = Math.round(anchorCenterX - width + 22);
        return Math.max(12, Math.min(pw - width - 12, desired));
    }

    Timer {
        id: autoDismissTimer
        objectName: "avatarUpdateToastTimer"
        interval: toast.dismissIntervalMs
        repeat: false
        onTriggered: toast.dismiss()
    }

    Popup {
        id: toastPopup
        x: 0
        y: 0
        width: toast.width
        height: toast.height + 12
        padding: 0
        margins: 0
        modal: false
        focus: false
        popupType: Qt.platform.os === "osx" ? Popup.Window : Popup.Item
        closePolicy: Popup.NoAutoClose
        background: Item {}
        contentItem: Item {
            width: toast.width
            height: toast.height + 12

    // Small upward pointer caret aimed directly at the user avatar
    Rectangle {
        id: pointerCaret
        width: 10
        height: 10
        rotation: 45
        radius: 2
        x: Math.max(18, Math.min(toast.width - 28, Math.round(toast.anchorCenterX - toast.x - 5)))
        y: 3
        z: 1
        color: themeManager.colors.surfaceElevated
        border.color: toast.mainReady ? themeManager.colors.successBorder : themeManager.colors.accentBorder
        border.width: 1
    }

    Rectangle {
        id: cardRect
        objectName: "avatarUpdateToastCard"
        anchors.left: parent.left
        anchors.right: parent.right
        y: 8
        implicitHeight: contentCol.implicitHeight + 22
        radius: 13
        color: themeManager.colors.surfaceElevated
        border.color: toast.mainReady ? themeManager.colors.successBorder : themeManager.colors.accentBorder
        border.width: 1
        clip: true

        layer.enabled: true
        layer.effect: MultiEffect {
            shadowEnabled: true
            shadowColor: themeManager.colors.shadow
            shadowBlur: 0.55
            shadowVerticalOffset: 8
        }

        MouseArea {
            id: cardClickArea
            objectName: "avatarUpdateToastClickArea"
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: {
                var kind = toast.payloadKind;
                var ready = toast.mainReady;
                toast.dismiss();
                toast.actionRequested(kind, ready);
            }
        }

        // Mask the bottom half of the rotated caret border cleanly
        Rectangle {
            x: pointerCaret.x - 2
            y: 0
            width: 14
            height: 4
            color: themeManager.colors.surfaceElevated
        }

        ColumnLayout {
            id: contentCol
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.leftMargin: 13
            anchors.rightMargin: 10
            anchors.topMargin: 10
            spacing: 5

            RowLayout {
                Layout.fillWidth: true
                spacing: 6

                Rectangle {
                    Layout.preferredWidth: 22
                    Layout.preferredHeight: 22
                    radius: 7
                    color: toast.mainReady ? themeManager.colors.successSurface : themeManager.colors.accentSurface
                    border.color: toast.mainReady ? themeManager.colors.successBorder : themeManager.colors.accentBorder
                    border.width: 1
                    Icon {
                        anchors.centerIn: parent
                        name: toast.mainReady ? "sync" : "download"
                        size: 12
                        color: toast.mainReady ? themeManager.colors.success : themeManager.colors.accent
                    }
                }

                MipoBadge {
                    text: toast.badgeLabel()
                    tone: toast.mainReady ? "success" : (toast.payloadKind === "subapps" ? "info" : "accent")
                    compact: true
                }

                Label {
                    text: toast.versionPillText()
                    color: toast.mainReady ? themeManager.colors.success : themeManager.colors.accentText
                    font.pixelSize: 11
                    font.bold: true
                }

                Item { Layout.fillWidth: true }

                MipoButton {
                    objectName: "avatarUpdateToastCloseButton"
                    text: "×"
                    flat: true
                    implicitWidth: 24
                    implicitHeight: 24
                    leftPadding: 0
                    rightPadding: 0
                    topPadding: 0
                    bottomPadding: 0
                    cornerRadius: 6
                    onClicked: toast.dismiss()
                }
            }

            Label {
                objectName: "avatarUpdateToastTitle"
                Layout.fillWidth: true
                text: toast.titleText()
                color: themeManager.colors.text
                font.pixelSize: 13
                font.bold: true
                elide: Text.ElideRight
            }

            Label {
                objectName: "avatarUpdateToastDetail"
                Layout.fillWidth: true
                text: toast.detailText()
                color: themeManager.colors.textSecondary
                font.pixelSize: 11
                wrapMode: Text.WordWrap
                maximumLineCount: 2
                elide: Text.ElideRight
            }
        }

        // Subtle 5-second auto-dismiss countdown progress bar
        Rectangle {
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            height: 2
            color: themeManager.colors.borderSubtle

            Rectangle {
                id: progressFill
                anchors.left: parent.left
                anchors.top: parent.top
                anchors.bottom: parent.bottom
                width: parent.width
                color: toast.mainReady ? themeManager.colors.success : themeManager.colors.accent

                NumberAnimation on width {
                    id: progressAnim
                    from: cardRect.width
                    to: 0
                    duration: toast.dismissIntervalMs
                    running: false
                }
            }
        }
    }
        }
    }
}
