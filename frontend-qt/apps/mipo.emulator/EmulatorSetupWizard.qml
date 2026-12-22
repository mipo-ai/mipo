import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "EmulatorHelpers.js" as Helpers

/// Environment & Standalone SDK / Image Setup Wizard for Android, HarmonyOS, and iOS.
Dialog {
    id: wizard
    property var theme: ({})
    property string activePlatform: "android"
    property var environments: ({})
    property var appConfig: ({})
    property var detectedProxy: ({})
    property bool installing: false
    property int installPercent: 0
    property string installMessage: ""
    property var installLogs: []

    signal saveConfigRequested(var cfg)
    signal installAndroidSdkRequested(int apiLevel, string variant)
    signal reprobeRequested()

    property string wizardPlatform: "android"
    property string sdkRootField: ""
    property string avdHomeField: ""
    property string proxyField: ""
    property string mirrorField: "official"
    property int apiLevelField: 34
    property string hdcPathField: ""
    property string devecoEmuField: ""
    property bool rightClickBackField: true
    property bool naturalScrollField: false
    property int targetFpsField: 24

    readonly property var curEnv: (environments && environments[wizardPlatform]) ? environments[wizardPlatform] : ({})

    onAboutToShow: {
        wizardPlatform = activePlatform || "android";
        var ac = (appConfig && appConfig.android) ? appConfig.android : ({});
        var hc = (appConfig && appConfig.harmony) ? appConfig.harmony : ({});
        sdkRootField = String(ac.sdkRoot || (environments && environments.android && environments.android.sdkRoot) || "");
        avdHomeField = String(ac.avdHome || "");
        proxyField = String(ac.proxyUrl || (detectedProxy && detectedProxy.online ? detectedProxy.httpProxy : "") || "");
        mirrorField = String(ac.mirror || "official");
        apiLevelField = Number(ac.defaultApi || 34);
        hdcPathField = String(hc.hdcPath || (environments && environments.harmonyos && environments.harmonyos.toolPath) || "");
        devecoEmuField = String(hc.emulatorCliPath || (environments && environments.harmonyos && environments.harmonyos.enginePath) || "");
        rightClickBackField = appConfig && appConfig.rightClickBack !== undefined ? !!appConfig.rightClickBack : true;
        naturalScrollField = !!(appConfig && appConfig.naturalScroll);
        targetFpsField = Number((appConfig && appConfig.targetFps) || 24);
    }

    // Reusable sleek custom ComboBox matching MIPO dark/light palette
    component StyledCombo: ComboBox {
        id: combo
        implicitHeight: 34
        font.pixelSize: 12
        contentItem: Text {
            leftPadding: 10
            rightPadding: 26
            text: combo.displayText
            font: combo.font
            color: wizard.theme.text || "#F3F6FE"
            verticalAlignment: Text.AlignVCenter
            elide: Text.ElideRight
        }
        indicator: Text {
            anchors.right: parent.right
            anchors.rightMargin: 10
            anchors.verticalCenter: parent.verticalCenter
            text: "▾"
            color: wizard.theme.muted || "#8A99BC"
            font.pixelSize: 12
        }
        background: Rectangle {
            radius: 8
            color: combo.hovered ? (wizard.theme.hover || "#18223C") : (wizard.theme.cardAlt || "#131C35")
            border.color: combo.activeFocus || combo.popup.visible
                ? (wizard.theme.accent || "#169873")
                : (wizard.theme.border || "#202C4D")
            border.width: 1
        }
        delegate: ItemDelegate {
            id: comboDel
            required property var modelData
            required property int index
            width: combo.width
            implicitHeight: 32
            highlighted: combo.highlightedIndex === index
            contentItem: Text {
                text: combo.textRole ? String(modelData[combo.textRole] || "") : String(modelData || "")
                color: comboDel.highlighted ? "#FFFFFF" : (wizard.theme.text || "#F3F6FE")
                font.pixelSize: 12
                verticalAlignment: Text.AlignVCenter
                elide: Text.ElideRight
            }
            background: Rectangle {
                radius: 6
                color: comboDel.highlighted ? (wizard.theme.accent || "#169873") : "transparent"
            }
        }
        popup: Popup {
            y: combo.height + 4
            width: combo.width
            implicitHeight: Math.min(220, contentItem.implicitHeight + 8)
            padding: 4
            contentItem: ListView {
                clip: true
                implicitHeight: contentHeight
                model: combo.popup.visible ? combo.delegateModel : null
                currentIndex: combo.highlightedIndex
                ScrollIndicator.vertical: ScrollIndicator {}
            }
            background: Rectangle {
                radius: 9
                color: wizard.theme.card || "#0E1529"
                border.color: wizard.theme.borderStrong || "#314372"
                border.width: 1
            }
        }
    }

    // Reusable sleek toggle row
    component ToggleOption: Item {
        id: opt
        property string label: ""
        property bool checked: false
        signal toggled(bool nextValue)
        implicitHeight: 28
        implicitWidth: toggleRow.implicitWidth

        RowLayout {
            id: toggleRow
            anchors.verticalCenter: parent.verticalCenter
            spacing: 8
            Rectangle {
                width: 34; height: 19; radius: 9.5
                color: opt.checked ? (wizard.theme.accent || "#169873") : (wizard.theme.border || "#253358")
                Behavior on color { ColorAnimation { duration: 140 } }
                Rectangle {
                    width: 15; height: 15; radius: 7.5
                    y: 2
                    x: opt.checked ? 17 : 2
                    color: "#FFFFFF"
                    Behavior on x { NumberAnimation { duration: 140; easing.type: Easing.OutCubic } }
                }
            }
            Text {
                text: opt.label
                color: wizard.theme.text || "#F3F6FE"
                font.pixelSize: 12
            }
        }
        MouseArea {
            anchors.fill: parent
            cursorShape: Qt.PointingHandCursor
            onClicked: opt.toggled(!opt.checked)
        }
    }

    // Reusable sleek emerald Slider
    component StyledSlider: Slider {
        id: sl
        implicitHeight: 24
        background: Rectangle {
            x: sl.leftPadding
            y: sl.topPadding + sl.availableHeight / 2 - height / 2
            implicitWidth: 160
            implicitHeight: 5
            width: sl.availableWidth
            height: 5
            radius: 2.5
            color: wizard.theme.border || "#253358"
            Rectangle {
                width: sl.visualPosition * parent.width
                height: parent.height
                radius: 2.5
                color: wizard.theme.accent || "#169873"
            }
        }
        handle: Rectangle {
            x: sl.leftPadding + sl.visualPosition * (sl.availableWidth - width)
            y: sl.topPadding + sl.availableHeight / 2 - height / 2
            implicitWidth: 16
            implicitHeight: 16
            radius: 8
            color: sl.pressed ? "#E4FBF3" : "#FFFFFF"
            border.color: wizard.theme.accent || "#169873"
            border.width: 2
        }
    }

    modal: true
    anchors.centerIn: Overlay.overlay
    width: Math.min(600, parent ? parent.width - 36 : 580)
    height: Math.min(parent ? parent.height - 36 : 620, Math.max(410, wizardRootCol.implicitHeight + 40))
    padding: 20

    background: Rectangle {
        radius: 15
        color: theme.card || "#0E1529"
        border.color: theme.borderStrong || "#314372"
        border.width: 1
    }

    contentItem: ColumnLayout {
        id: wizardRootCol
        spacing: 12

        // Dialog Header
        RowLayout {
            Layout.fillWidth: true
            spacing: 8
            Text {
                Layout.fillWidth: true
                text: qsTr("三端环境检测与独立镜像安装向导")
                color: theme.text || "#F3F6FE"
                font.pixelSize: 15
                font.bold: true
                elide: Text.ElideRight
            }
            Rectangle {
                implicitHeight: 28
                implicitWidth: reprobeRow.implicitWidth + 16
                radius: 7
                color: reprobeMa.containsMouse ? (theme.hover || "#1A2544") : (theme.cardAlt || "#131C35")
                border.color: theme.border || "#202C4D"
                RowLayout {
                    id: reprobeRow
                    anchors.centerIn: parent
                    spacing: 5
                    EmulatorIcon { name: "refresh"; size: 12; color: theme.muted || "#9AA8C7" }
                    Text { text: qsTr("重新检测"); color: theme.text || "#F3F6FE"; font.pixelSize: 11 }
                }
                MouseArea {
                    id: reprobeMa
                    anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                    onClicked: wizard.reprobeRequested()
                }
            }
            Rectangle {
                implicitWidth: 28; implicitHeight: 28; radius: 7
                color: wizCloseMa.containsMouse ? (theme.hover || "#1A2544") : "transparent"
                EmulatorIcon { anchors.centerIn: parent; name: "close"; size: 13; color: theme.muted || "#8A99BC" }
                MouseArea {
                    id: wizCloseMa
                    anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                    onClicked: wizard.close()
                }
            }
        }

        // 3-Platform Selector inside Wizard
        Rectangle {
            Layout.fillWidth: true
            height: 32
            radius: 9
            color: theme.cardAlt || "#111A30"
            border.color: theme.border || "#202C4D"
            RowLayout {
                anchors.fill: parent
                anchors.margins: 3
                spacing: 3
                Repeater {
                    model: [
                        { id: "android", label: qsTr("Android 引擎") },
                        { id: "harmonyos", label: qsTr("鸿蒙 / hdc") },
                        { id: "ios", label: qsTr("iOS Simulator") }
                    ]
                    delegate: Rectangle {
                        required property var modelData
                        readonly property bool sel: wizard.wizardPlatform === modelData.id
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        radius: 6
                        color: sel ? (theme.accent || "#169873") : (wtMa.containsMouse ? (theme.hover || "#1A2544") : "transparent")
                        Text {
                            anchors.centerIn: parent
                            text: modelData.label
                            color: sel ? "#FFFFFF" : (theme.muted || "#9AA8C7")
                            font.pixelSize: 11
                            font.bold: sel
                        }
                        MouseArea {
                            id: wtMa
                            anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                            onClicked: wizard.wizardPlatform = modelData.id
                        }
                    }
                }
            }
        }

        // Status Summary Card
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: statusCol.implicitHeight + 18
            radius: 10
            color: curEnv.ready ? (theme.accentSoft || "#0D2621") : (theme.warningSoft || "#1D1812")
            border.color: curEnv.ready ? (theme.accent || "#169873") : (theme.warning || "#D9A441")
            border.width: 1

            ColumnLayout {
                id: statusCol
                anchors.fill: parent
                anchors.margins: 10
                spacing: 6

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8
                    Rectangle {
                        width: 8; height: 8; radius: 4
                        color: curEnv.ready ? (theme.success || "#42C49E") : (theme.warning || "#F5C469")
                    }
                    Text {
                        text: curEnv.ready ? qsTr("环境已就绪") : qsTr("缺少组件或需配置")
                        color: curEnv.ready ? (theme.success || "#42C49E") : (theme.warning || "#F5C469")
                        font.pixelSize: 12
                        font.bold: true
                    }
                    Item { Layout.fillWidth: true }
                    Text {
                        visible: String(curEnv.virtualization || "").length > 0 || String(curEnv.recommendedAbi || "").length > 0
                        text: [String(curEnv.virtualization || ""), curEnv.recommendedAbi ? ("ABI: " + String(curEnv.recommendedAbi)) : ""].filter(Boolean).join(" · ")
                        color: theme.muted || "#8A99BC"
                        font.pixelSize: 11
                        elide: Text.ElideRight
                    }
                }

                Repeater {
                    model: Helpers.toList(curEnv.hints)
                    delegate: Text {
                        required property var modelData
                        Layout.fillWidth: true
                        wrapMode: Text.WordWrap
                        text: "• " + String(modelData || "")
                        color: theme.text || "#F3F6FE"
                        font.pixelSize: 11
                    }
                }
            }
        }

        // Scrollable Body strictly constrained to availableWidth (zero horizontal clipping!)
        ScrollView {
            id: wizardScroll
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.minimumHeight: 200
            clip: true
            contentWidth: availableWidth
            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
            ScrollBar.vertical.policy: ScrollBar.AsNeeded

            ColumnLayout {
                width: wizardScroll.availableWidth
                spacing: 12

                // Android Standalone Setup Section
                ColumnLayout {
                    Layout.fillWidth: true
                    visible: wizard.wizardPlatform === "android"
                    spacing: 10

                    Text {
                        Layout.fillWidth: true
                        text: qsTr("Android 独立引擎与系统镜像（内置一键部署）")
                        color: theme.text || "#F3F6FE"
                        font.pixelSize: 12
                        font.bold: true
                        wrapMode: Text.WordWrap
                    }

                    // Full-width SDK directory row (so long paths never clip)
                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        spacing: 4
                        Text {
                            Layout.fillWidth: true
                            text: qsTr("SDK 安装目录（支持自动复用已有 Android SDK）")
                            color: theme.muted || "#8A99BC"
                            font.pixelSize: 11
                            elide: Text.ElideRight
                        }
                        TextField {
                            id: sdkRootInput
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            implicitHeight: 34
                            text: wizard.sdkRootField
                            color: theme.text || "#F3F6FE"
                            font.pixelSize: 12
                            leftPadding: 10; rightPadding: 10
                            selectByMouse: true
                            onTextChanged: wizard.sdkRootField = text
                            background: Rectangle {
                                radius: 8
                                color: theme.cardAlt || "#131C35"
                                border.color: sdkRootInput.activeFocus ? (theme.accent || "#169873") : (theme.border || "#202C4D")
                            }
                        }
                    }

                    // Mirror source + Android API version cleanly 50/50
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 10

                        ColumnLayout {
                            Layout.fillWidth: true
                            Layout.preferredWidth: 1
                            Layout.minimumWidth: 0
                            spacing: 4
                            Text { text: qsTr("下载镜像源"); color: theme.muted || "#8A99BC"; font.pixelSize: 11 }
                            StyledCombo {
                                Layout.fillWidth: true
                                Layout.minimumWidth: 0
                                model: [
                                    { id: "official", label: qsTr("官方默认源") },
                                    { id: "tencent", label: qsTr("国内加速镜像 1") },
                                    { id: "bfsu", label: qsTr("国内加速镜像 2") }
                                ]
                                textRole: "label"
                                currentIndex: wizard.mirrorField === "tencent" ? 1 : (wizard.mirrorField === "bfsu" ? 2 : 0)
                                onActivated: function(idx) {
                                    wizard.mirrorField = idx === 1 ? "tencent" : (idx === 2 ? "bfsu" : "official");
                                }
                            }
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            Layout.preferredWidth: 1
                            Layout.minimumWidth: 0
                            spacing: 4
                            Text { text: qsTr("Android 系统版本"); color: theme.muted || "#8A99BC"; font.pixelSize: 11 }
                            StyledCombo {
                                Layout.fillWidth: true
                                Layout.minimumWidth: 0
                                model: ["Android 14 (API 34)", "Android 15 (API 35)", "Android 13 (API 33)"]
                                currentIndex: wizard.apiLevelField === 35 ? 1 : (wizard.apiLevelField === 33 ? 2 : 0)
                                onActivated: function(idx) {
                                    wizard.apiLevelField = idx === 1 ? 35 : (idx === 2 ? 33 : 34);
                                }
                            }
                        }
                    }

                    // Full-width proxy row
                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        spacing: 4
                        Text {
                            Layout.fillWidth: true
                            text: qsTr("下载代理地址（留空直连，已自动探测本机代理）")
                            color: theme.muted || "#8A99BC"
                            font.pixelSize: 11
                            elide: Text.ElideRight
                        }
                        TextField {
                            id: proxyInput
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            implicitHeight: 34
                            text: wizard.proxyField
                            placeholderText: qsTr("例如 http://127.0.0.1:7890")
                            color: theme.text || "#F3F6FE"
                            font.pixelSize: 12
                            leftPadding: 10; rightPadding: 10
                            selectByMouse: true
                            onTextChanged: wizard.proxyField = text
                            background: Rectangle {
                                radius: 8
                                color: theme.cardAlt || "#131C35"
                                border.color: proxyInput.activeFocus ? (theme.accent || "#169873") : (theme.border || "#202C4D")
                            }
                        }
                    }

                    // Primary 1-Click Install CTA
                    Rectangle {
                        Layout.fillWidth: true
                        implicitHeight: 38
                        radius: 9
                        color: wizard.installing
                            ? (theme.cardAlt || "#131C35")
                            : (installSdkMa.containsMouse ? "#1AAD84" : (theme.accent || "#169873"))
                        border.color: wizard.installing ? (theme.border || "#202C4D") : "transparent"

                        RowLayout {
                            anchors.centerIn: parent
                            spacing: 7
                            EmulatorIcon {
                                name: "download"
                                size: 14
                                color: wizard.installing ? (theme.muted || "#8A99BC") : "#FFFFFF"
                            }
                            Text {
                                text: wizard.installing
                                    ? qsTr("正在下载并部署 Android 引擎与镜像...")
                                    : qsTr("一键安装官方 Android Emulator 引擎 + 系统镜像")
                                color: wizard.installing ? (theme.muted || "#8A99BC") : "#FFFFFF"
                                font.pixelSize: 12
                                font.bold: true
                            }
                        }
                        MouseArea {
                            id: installSdkMa
                            anchors.fill: parent
                            hoverEnabled: true
                            enabled: !wizard.installing
                            cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
                            onClicked: {
                                wizard.saveConfigRequested({
                                    android: {
                                        sdkRoot: wizard.sdkRootField,
                                        avdHome: wizard.avdHomeField,
                                        proxyUrl: wizard.proxyField,
                                        mirror: wizard.mirrorField,
                                        defaultApi: wizard.apiLevelField
                                    },
                                    rightClickBack: wizard.rightClickBackField,
                                    naturalScroll: wizard.naturalScrollField,
                                    targetFps: wizard.targetFpsField
                                });
                                wizard.installAndroidSdkRequested(wizard.apiLevelField, "google_apis");
                            }
                        }
                    }

                    // Live Progress & Log
                    ColumnLayout {
                        Layout.fillWidth: true
                        visible: wizard.installing || wizard.installPercent > 0 || Helpers.toList(wizard.installLogs).length > 0
                        spacing: 6
                        Rectangle {
                            Layout.fillWidth: true
                            height: 6
                            radius: 3
                            color: theme.border || "#202C4D"
                            Rectangle {
                                width: parent.width * Math.max(0, Math.min(100, wizard.installPercent)) / 100
                                height: parent.height
                                radius: 3
                                color: theme.accent || "#169873"
                                Behavior on width { NumberAnimation { duration: 180 } }
                            }
                        }
                        Text {
                            Layout.fillWidth: true
                            text: wizard.installMessage + " (" + wizard.installPercent + "%)"
                            color: theme.success || "#42C49E"
                            font.pixelSize: 11
                            elide: Text.ElideRight
                        }
                        Rectangle {
                            Layout.fillWidth: true
                            implicitHeight: 92
                            radius: 8
                            color: "#060912"
                            border.color: theme.border || "#202C4D"
                            Flickable {
                                anchors.fill: parent
                                anchors.margins: 7
                                contentWidth: width
                                contentHeight: logTxt.implicitHeight
                                clip: true
                                Text {
                                    id: logTxt
                                    width: parent.width
                                    wrapMode: Text.WrapAnywhere
                                    font.pixelSize: 10
                                    color: "#98A9C8"
                                    text: Helpers.toList(wizard.installLogs).slice(-30).join("\n")
                                }
                            }
                        }
                    }
                }

                // HarmonyOS Config Section
                ColumnLayout {
                    Layout.fillWidth: true
                    visible: wizard.wizardPlatform === "harmonyos"
                    spacing: 10
                    Text { text: qsTr("鸿蒙 / OpenHarmony 工具路径配置"); color: theme.text || "#F3F6FE"; font.pixelSize: 12; font.bold: true }
                    ColumnLayout {
                        Layout.fillWidth: true; Layout.minimumWidth: 0; spacing: 4
                        Text { Layout.fillWidth: true; text: qsTr("hdc 可执行文件路径（留空则自动扫描本机鸿蒙工具链）"); color: theme.muted || "#8A99BC"; font.pixelSize: 11; wrapMode: Text.WordWrap }
                        TextField {
                            id: hdcInput
                            Layout.fillWidth: true; Layout.minimumWidth: 0; implicitHeight: 34
                            text: wizard.hdcPathField; color: theme.text || "#F3F6FE"; font.pixelSize: 12
                            leftPadding: 10; rightPadding: 10; selectByMouse: true
                            onTextChanged: wizard.hdcPathField = text
                            background: Rectangle { radius: 8; color: theme.cardAlt || "#131C35"; border.color: hdcInput.activeFocus ? (theme.accent || "#169873") : (theme.border || "#202C4D") }
                        }
                    }
                    ColumnLayout {
                        Layout.fillWidth: true; Layout.minimumWidth: 0; spacing: 4
                        Text { Layout.fillWidth: true; text: qsTr("鸿蒙模拟器引擎 CLI 路径"); color: theme.muted || "#8A99BC"; font.pixelSize: 11 }
                        TextField {
                            id: devecoInput
                            Layout.fillWidth: true; Layout.minimumWidth: 0; implicitHeight: 34
                            text: wizard.devecoEmuField; color: theme.text || "#F3F6FE"; font.pixelSize: 12
                            leftPadding: 10; rightPadding: 10; selectByMouse: true
                            onTextChanged: wizard.devecoEmuField = text
                            background: Rectangle { radius: 8; color: theme.cardAlt || "#131C35"; border.color: devecoInput.activeFocus ? (theme.accent || "#169873") : (theme.border || "#202C4D") }
                        }
                    }
                }

                // iOS Simulator Info Section
                Rectangle {
                    Layout.fillWidth: true
                    visible: wizard.wizardPlatform === "ios"
                    implicitHeight: iosInfoCol.implicitHeight + 20
                    radius: 10
                    color: theme.cardAlt || "#131C35"
                    border.color: theme.border || "#202C4D"
                    ColumnLayout {
                        id: iosInfoCol
                        anchors.fill: parent
                        anchors.margins: 10
                        spacing: 6
                        Text {
                            text: qsTr("iOS Simulator 运行环境说明")
                            color: theme.text || "#F3F6FE"
                            font.pixelSize: 12
                            font.bold: true
                        }
                        Text {
                            Layout.fillWidth: true
                            wrapMode: Text.WordWrap
                            lineHeight: 1.4
                            color: theme.muted || "#8A99BC"
                            font.pixelSize: 11
                            text: qsTr("macOS 主机就绪 iOS 模拟器运行环境后即可直接启动并内嵌显示；Windows / Linux 主机可在左侧 iOS 标签页选择同账号在线 Mac 远程操控。")
                        }
                    }
                }

                // Desktop Mouse & Frame Preferences Card
                Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: prefCol.implicitHeight + 22
                    radius: 10
                    color: theme.cardAlt || "#121B31"
                    border.color: theme.border || "#202C4D"

                    ColumnLayout {
                        id: prefCol
                        anchors.fill: parent
                        anchors.margins: 11
                        spacing: 10

                        Text {
                            text: qsTr("键鼠操控与画质偏好")
                            color: theme.text || "#F3F6FE"
                            font.pixelSize: 12
                            font.bold: true
                        }

                        Flow {
                            Layout.fillWidth: true
                            spacing: 18
                            ToggleOption {
                                label: qsTr("鼠标右键触发返回键 (Esc)")
                                checked: wizard.rightClickBackField
                                onToggled: function(v) { wizard.rightClickBackField = v; }
                            }
                            ToggleOption {
                                label: qsTr("反向自然滚轮滑动")
                                checked: wizard.naturalScrollField
                                onToggled: function(v) { wizard.naturalScrollField = v; }
                            }
                        }

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 10
                            Text {
                                text: qsTr("内嵌画布目标帧率")
                                color: theme.muted || "#8A99BC"
                                font.pixelSize: 11
                            }
                            StyledSlider {
                                Layout.fillWidth: true
                                from: 10; to: 30; stepSize: 2
                                value: wizard.targetFpsField
                                onMoved: wizard.targetFpsField = Math.round(value)
                            }
                            Rectangle {
                                radius: 5
                                color: theme.card || "#0E1529"
                                border.color: theme.border || "#202C4D"
                                implicitWidth: fpsValLbl.implicitWidth + 12
                                implicitHeight: 22
                                Text {
                                    id: fpsValLbl
                                    anchors.centerIn: parent
                                    text: wizard.targetFpsField + " FPS"
                                    color: theme.success || "#42C49E"
                                    font.pixelSize: 11
                                    font.bold: true
                                }
                            }
                        }
                    }
                }
            }
        }

        // Dialog Footer
        Rectangle { Layout.fillWidth: true; height: 1; color: theme.border || "#202C4D"; opacity: 0.7 }

        RowLayout {
            Layout.fillWidth: true
            spacing: 8
            Item { Layout.fillWidth: true }
            Rectangle {
                implicitHeight: 34
                implicitWidth: closeLbl.implicitWidth + 28
                radius: 8
                color: cancelWizMa.containsMouse ? (theme.hover || "#1A2544") : (theme.cardAlt || "#131C35")
                border.color: theme.border || "#202C4D"
                Text { id: closeLbl; anchors.centerIn: parent; text: qsTr("关闭"); color: theme.text || "#F3F6FE"; font.pixelSize: 12 }
                MouseArea {
                    id: cancelWizMa
                    anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                    onClicked: wizard.close()
                }
            }
            Rectangle {
                implicitHeight: 34
                implicitWidth: saveLbl.implicitWidth + 32
                radius: 8
                color: saveWizMa.containsMouse ? "#1AAD84" : (theme.accent || "#169873")
                Text { id: saveLbl; anchors.centerIn: parent; text: qsTr("保存设置"); color: "#FFFFFF"; font.pixelSize: 12; font.bold: true }
                MouseArea {
                    id: saveWizMa
                    anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                    onClicked: {
                        wizard.saveConfigRequested({
                            android: {
                                sdkRoot: wizard.sdkRootField,
                                avdHome: wizard.avdHomeField,
                                proxyUrl: wizard.proxyField,
                                mirror: wizard.mirrorField,
                                defaultApi: wizard.apiLevelField
                            },
                            harmony: {
                                hdcPath: wizard.hdcPathField,
                                emulatorCliPath: wizard.devecoEmuField
                            },
                            rightClickBack: wizard.rightClickBackField,
                            naturalScroll: wizard.naturalScrollField,
                            targetFps: wizard.targetFpsField
                        });
                        wizard.close();
                    }
                }
            }
        }
    }
}
