import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Dialogs
import "DevStackHelpers.js" as Helpers

ColumnLayout {
    id: pane
    required property var rootWin
    required property var colors
    spacing: 12

    property bool showCreate: false
    property string draftDomain: ""
    property string draftType: "php"
    property string draftServer: "nginx"
    property string draftPhpVersion: "8.3"
    property string draftRoot: ""
    property string draftRewrite: "laravel"
    property string draftProxy: "http://127.0.0.1:3000"
    property int draftPort: 8080
    property int draftSslPort: 8443
    property bool draftSsl: true
    property bool draftHosts: true

    FolderDialog {
        id: siteFolderPicker
        onAccepted: {
            var p = String(selectedFolder || "");
            if (p.indexOf("file://") === 0) p = p.slice(7);
            pane.draftRoot = p;
        }
    }

    RowLayout {
        Layout.fillWidth: true
        ColumnLayout {
            Layout.fillWidth: true
            spacing: 2
            Text { text: qsTr("本地站点与反向代理"); color: colors.text; font.pixelSize: 16; font.weight: Font.Bold }
            Text { text: qsTr("支持静态站、PHP-FPM（Laravel/ThinkPHP/WordPress/Symfony 伪静态）及反代，自动生成配置并签发本地 HTTPS 证书"); color: colors.muted; font.pixelSize: 12 }
        }
        Button {
            text: qsTr("同步 Hosts")
            onClicked: rootWin.applyHosts()
        }
        Button {
            text: qsTr("重载 Nginx")
            onClicked: rootWin.reloadService("nginx")
        }
        Button {
            text: pane.showCreate ? qsTr("取消") : qsTr("+ 新建站点")
            onClicked: pane.showCreate = !pane.showCreate
        }
    }

    Rectangle {
        visible: pane.showCreate
        Layout.fillWidth: true
        implicitHeight: formCol.implicitHeight + 24
        radius: 12
        color: colors.card
        border.width: 1
        border.color: colors.accent

        ColumnLayout {
            id: formCol
            anchors.fill: parent
            anchors.margins: 12
            spacing: 10

            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                TextField {
                    Layout.fillWidth: true
                    placeholderText: qsTr("本地域名（例如 myapp.test）")
                    text: pane.draftDomain
                    onTextChanged: pane.draftDomain = text
                }
                ComboBox {
                    model: ["php", "proxy", "static"]
                    onActivated: pane.draftType = currentText
                }
                ComboBox {
                    model: ["nginx", "caddy", "apache"]
                    onActivated: pane.draftServer = currentText
                }
                ComboBox {
                    visible: pane.draftType === "php"
                    model: ["laravel", "thinkphp", "wordpress", "symfony", "default"]
                    onActivated: pane.draftRewrite = currentText
                }
                ComboBox {
                    visible: pane.draftType === "php"
                    model: ["8.4", "8.3", "8.2", "8.1", "7.4"]
                    currentIndex: 1
                    onActivated: pane.draftPhpVersion = currentText
                }
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                TextField {
                    visible: pane.draftType !== "proxy"
                    Layout.fillWidth: true
                    placeholderText: qsTr("站点根目录（例如 /Users/demo/project/public）")
                    text: pane.draftRoot
                    onTextChanged: pane.draftRoot = text
                }
                Button {
                    visible: pane.draftType !== "proxy"
                    text: qsTr("选择目录")
                    onClicked: siteFolderPicker.open()
                }
                TextField {
                    visible: pane.draftType === "proxy"
                    Layout.fillWidth: true
                    placeholderText: qsTr("反向代理上游地址（如 http://127.0.0.1:3000）")
                    text: pane.draftProxy
                    onTextChanged: pane.draftProxy = text
                }
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 12
                CheckBox { text: qsTr("自动签发本地 HTTPS 证书"); checked: pane.draftSsl; onToggled: pane.draftSsl = checked }
                CheckBox { text: qsTr("标记同步到 Hosts"); checked: pane.draftHosts; onToggled: pane.draftHosts = checked }
                Item { Layout.fillWidth: true }
                Button {
                    text: qsTr("保存站点并生成配置")
                    onClicked: {
                        rootWin.saveSite({
                            id: "",
                            domain: pane.draftDomain.trim(),
                            aliases: [],
                            siteType: pane.draftType,
                            webServer: pane.draftServer,
                            rootPath: pane.draftRoot.trim(),
                            phpVersion: pane.draftPhpVersion,
                            rewritePreset: pane.draftRewrite,
                            proxyTarget: pane.draftProxy.trim(),
                            port: pane.draftPort,
                            sslPort: pane.draftSslPort,
                            enableSsl: pane.draftSsl,
                            syncHosts: pane.draftHosts,
                            enabled: true,
                            stackId: ""
                        });
                        pane.showCreate = false;
                        pane.draftDomain = "";
                    }
                }
            }
        }
    }

    ScrollView {
        id: sitesScroll
        Layout.fillWidth: true
        Layout.fillHeight: true
        contentWidth: availableWidth
        clip: true

        ColumnLayout {
            width: sitesScroll.availableWidth
            spacing: 10

            Rectangle {
                visible: rootWin.sites.length === 0
                Layout.fillWidth: true
                height: 110
                radius: 12
                color: colors.card
                border.width: 1
                border.color: colors.border
                Text {
                    anchors.centerIn: parent
                    text: qsTr("暂无本地站点，点击「+ 新建站点」即可自动生成虚拟主机并签发 HTTPS 证书。")
                    color: colors.muted
                    font.pixelSize: 13
                }
            }

            Repeater {
                model: rootWin.sites
                delegate: Rectangle {
                    required property var modelData
                    readonly property string urlStr: Helpers.buildSiteUrl(modelData)
                    Layout.fillWidth: true
                    implicitHeight: siteRow.implicitHeight + 24
                    radius: 12
                    color: colors.card
                    border.width: 1
                    border.color: colors.border

                    RowLayout {
                        id: siteRow
                        anchors.fill: parent
                        anchors.margins: 12
                        spacing: 12

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 4
                            RowLayout {
                                spacing: 8
                                Text { text: String(modelData.domain || ""); color: colors.text; font.pixelSize: 15; font.weight: Font.DemiBold }
                                Rectangle {
                                    height: 20
                                    width: srvBadge.implicitWidth + 12
                                    radius: 5
                                    color: colors.accentSoft
                                    Text { id: srvBadge; anchors.centerIn: parent; text: String(modelData.webServer || "nginx").toUpperCase(); color: colors.accent; font.pixelSize: 11 }
                                }
                                Rectangle {
                                    visible: Boolean(modelData.enableSsl)
                                    height: 20
                                    width: sslBadge.implicitWidth + 12
                                    radius: 5
                                    color: colors.successSoft
                                    Text { id: sslBadge; anchors.centerIn: parent; text: qsTr("HTTPS 已签发"); color: colors.success; font.pixelSize: 11 }
                                }
                            }
                            Text {
                                text: modelData.siteType === "proxy"
                                    ? (qsTr("反向代理 -> ") + String(modelData.proxyTarget || ""))
                                    : (String(modelData.rootPath || "") + " · " + String(modelData.siteType || ""))
                                color: colors.muted
                                font.pixelSize: 12
                                elide: Text.ElideMiddle
                                Layout.fillWidth: true
                            }
                        }

                        Button {
                            text: qsTr("浏览器打开")
                            onClicked: rootWin.openSiteUrl(urlStr)
                        }
                        Button {
                            text: qsTr("抓包调试")
                            onClicked: rootWin.openMipoSubApp("mipo.sniffer")
                        }
                        Button {
                            text: qsTr("配置 / 日志")
                            onClicked: rootWin.drawerOpen = true
                        }
                        Button {
                            text: qsTr("删除")
                            onClicked: rootWin.deleteSite(modelData.id)
                        }
                    }
                }
            }
        }
    }
}
