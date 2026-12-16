import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "EmulatorHelpers.js" as Helpers

Dialog {
    id: createDialog
    property var theme: ({})
    property string platform: "android"
    property var installedImages: []

    signal createSubmitted(var spec)

    property string deviceName: "MIPO_Phone_1"
    property int presetIndex: 1
    property int imageIndex: 0
    property int ramMb: 4096
    property int diskMb: 6144
    property string iosDeviceType: "com.apple.CoreSimulator.SimDeviceType.iPhone-16-Pro"

    readonly property var presets: Helpers.devicePresets()

    component CreateCombo: ComboBox {
        id: ccombo
        implicitHeight: 34
        font.pixelSize: 12
        contentItem: Text {
            leftPadding: 10
            rightPadding: 26
            text: ccombo.displayText
            font: ccombo.font
            color: createDialog.theme.text || "#F3F6FE"
            verticalAlignment: Text.AlignVCenter
            elide: Text.ElideRight
        }
        indicator: Text {
            anchors.right: parent.right
            anchors.rightMargin: 10
            anchors.verticalCenter: parent.verticalCenter
            text: "▾"
            color: createDialog.theme.muted || "#8A99BC"
            font.pixelSize: 12
        }
        background: Rectangle {
            radius: 8
            color: ccombo.hovered ? (createDialog.theme.hover || "#18223C") : (createDialog.theme.cardAlt || "#131C35")
            border.color: ccombo.activeFocus || ccombo.popup.visible
                ? (createDialog.theme.accent || "#169873")
                : (createDialog.theme.border || "#202C4D")
            border.width: 1
        }
        delegate: ItemDelegate {
            id: cdel
            required property var modelData
            required property int index
            width: ccombo.width
            implicitHeight: 32
            highlighted: ccombo.highlightedIndex === index
            contentItem: Text {
                text: ccombo.textRole ? String(modelData[ccombo.textRole] || "") : String(modelData || "")
                color: cdel.highlighted ? "#FFFFFF" : (createDialog.theme.text || "#F3F6FE")
                font.pixelSize: 12
                verticalAlignment: Text.AlignVCenter
                elide: Text.ElideRight
            }
            background: Rectangle {
                radius: 6
                color: cdel.highlighted ? (createDialog.theme.accent || "#169873") : "transparent"
            }
        }
        popup: Popup {
            y: ccombo.height + 4
            width: ccombo.width
            implicitHeight: Math.min(220, contentItem.implicitHeight + 8)
            padding: 4
            contentItem: ListView {
                clip: true
                implicitHeight: contentHeight
                model: ccombo.popup.visible ? ccombo.delegateModel : null
                currentIndex: ccombo.highlightedIndex
                ScrollIndicator.vertical: ScrollIndicator {}
            }
            background: Rectangle {
                radius: 9
                color: createDialog.theme.card || "#0E1529"
                border.color: createDialog.theme.borderStrong || "#314372"
                border.width: 1
            }
        }
    }

    component CreateSlider: Slider {
        id: csl
        implicitHeight: 24
        background: Rectangle {
            x: csl.leftPadding
            y: csl.topPadding + csl.availableHeight / 2 - height / 2
            implicitWidth: 140
            implicitHeight: 5
            width: csl.availableWidth
            height: 5
            radius: 2.5
            color: createDialog.theme.border || "#253358"
            Rectangle {
                width: csl.visualPosition * parent.width
                height: parent.height
                radius: 2.5
                color: createDialog.theme.accent || "#169873"
            }
        }
        handle: Rectangle {
            x: csl.leftPadding + csl.visualPosition * (csl.availableWidth - width)
            y: csl.topPadding + csl.availableHeight / 2 - height / 2
            implicitWidth: 16
            implicitHeight: 16
            radius: 8
            color: csl.pressed ? "#E4FBF3" : "#FFFFFF"
            border.color: createDialog.theme.accent || "#169873"
            border.width: 2
        }
    }

    modal: true
    anchors.centerIn: Overlay.overlay
    width: Math.min(480, parent ? parent.width - 36 : 460)
    padding: 20

    background: Rectangle {
        radius: 15
        color: theme.card || "#0E1529"
        border.color: theme.borderStrong || "#314372"
        border.width: 1
    }

    contentItem: ColumnLayout {
        spacing: 12

        RowLayout {
            Layout.fillWidth: true
            Text {
                Layout.fillWidth: true
                text: createDialog.platform === "android"
                    ? qsTr("新建 Android 模拟器实例")
                    : (createDialog.platform === "harmonyos"
                        ? qsTr("新建鸿蒙模拟器实例")
                        : qsTr("新建 iOS Simulator 设备"))
                color: theme.text || "#F3F6FE"
                font.pixelSize: 15
                font.bold: true
                elide: Text.ElideRight
            }
            Rectangle {
                implicitWidth: 28; implicitHeight: 28; radius: 7
                color: crCloseMa.containsMouse ? (theme.hover || "#1A2544") : "transparent"
                EmulatorIcon { anchors.centerIn: parent; name: "close"; size: 13; color: theme.muted || "#8A99BC" }
                MouseArea {
                    id: crCloseMa
                    anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                    onClicked: createDialog.close()
                }
            }
        }

        // Device Name
        ColumnLayout {
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            spacing: 4
            Text { text: qsTr("实例名称"); color: theme.muted || "#8A99BC"; font.pixelSize: 11 }
            TextField {
                id: nameField
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                implicitHeight: 34
                text: createDialog.deviceName
                color: theme.text || "#F3F6FE"
                font.pixelSize: 12
                leftPadding: 10; rightPadding: 10
                selectByMouse: true
                onTextChanged: createDialog.deviceName = text
                background: Rectangle {
                    radius: 8
                    color: theme.cardAlt || "#131C35"
                    border.color: nameField.activeFocus ? (theme.accent || "#169873") : (theme.border || "#202C4D")
                }
            }
        }

        // Device Preset (Android / HarmonyOS)
        ColumnLayout {
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            visible: createDialog.platform !== "ios"
            spacing: 4
            Text { text: qsTr("屏幕机型与分辨率预设"); color: theme.muted || "#8A99BC"; font.pixelSize: 11 }
            CreateCombo {
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                model: createDialog.presets
                textRole: "label"
                currentIndex: createDialog.presetIndex
                onActivated: function(idx) {
                    createDialog.presetIndex = idx;
                    if (idx >= 0 && idx < createDialog.presets.length) {
                        createDialog.ramMb = createDialog.presets[idx].ramMb;
                    }
                }
            }
        }

        // System Image selector
        ColumnLayout {
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            visible: Helpers.toList(createDialog.installedImages).length > 0
            spacing: 4
            Text { text: qsTr("系统镜像 / Runtime"); color: theme.muted || "#8A99BC"; font.pixelSize: 11 }
            CreateCombo {
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                model: Helpers.toList(createDialog.installedImages)
                currentIndex: createDialog.imageIndex
                onActivated: function(idx) { createDialog.imageIndex = idx; }
            }
        }

        // RAM & Disk sliders (Android)
        RowLayout {
            Layout.fillWidth: true
            visible: createDialog.platform === "android"
            spacing: 14
            ColumnLayout {
                Layout.fillWidth: true
                Layout.preferredWidth: 1
                spacing: 4
                RowLayout {
                    Layout.fillWidth: true
                    Text { text: qsTr("内存"); color: theme.muted || "#8A99BC"; font.pixelSize: 11; Layout.fillWidth: true }
                    Text { text: createDialog.ramMb + " MB"; color: theme.success || "#42C49E"; font.pixelSize: 11; font.bold: true }
                }
                CreateSlider {
                    Layout.fillWidth: true
                    from: 2048; to: 8192; stepSize: 1024
                    value: createDialog.ramMb
                    onMoved: createDialog.ramMb = Math.round(value)
                }
            }
            ColumnLayout {
                Layout.fillWidth: true
                Layout.preferredWidth: 1
                spacing: 4
                RowLayout {
                    Layout.fillWidth: true
                    Text { text: qsTr("存储"); color: theme.muted || "#8A99BC"; font.pixelSize: 11; Layout.fillWidth: true }
                    Text { text: Math.round(createDialog.diskMb / 1024) + " GB"; color: theme.success || "#42C49E"; font.pixelSize: 11; font.bold: true }
                }
                CreateSlider {
                    Layout.fillWidth: true
                    from: 4096; to: 16384; stepSize: 2048
                    value: createDialog.diskMb
                    onMoved: createDialog.diskMb = Math.round(value)
                }
            }
        }

        Rectangle { Layout.fillWidth: true; height: 1; color: theme.border || "#202C4D"; opacity: 0.7 }

        RowLayout {
            Layout.fillWidth: true
            spacing: 8
            Item { Layout.fillWidth: true }
            Rectangle {
                implicitHeight: 34
                implicitWidth: crCancelLbl.implicitWidth + 28
                radius: 8
                color: crCancelMa.containsMouse ? (theme.hover || "#1A2544") : (theme.cardAlt || "#131C35")
                border.color: theme.border || "#202C4D"
                Text { id: crCancelLbl; anchors.centerIn: parent; text: qsTr("取消"); color: theme.text || "#F3F6FE"; font.pixelSize: 12 }
                MouseArea {
                    id: crCancelMa
                    anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                    onClicked: createDialog.close()
                }
            }
            Rectangle {
                implicitHeight: 34
                implicitWidth: crSubmitLbl.implicitWidth + 32
                radius: 8
                color: crSubmitMa.containsMouse ? "#1AAD84" : (theme.accent || "#169873")
                Text { id: crSubmitLbl; anchors.centerIn: parent; text: qsTr("创建设备"); color: "#FFFFFF"; font.pixelSize: 12; font.bold: true }
                MouseArea {
                    id: crSubmitMa
                    anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                    onClicked: {
                        var p = createDialog.presets[createDialog.presetIndex] || createDialog.presets[1];
                        var imgs = Helpers.toList(createDialog.installedImages);
                        var chosenImg = (createDialog.imageIndex >= 0 && createDialog.imageIndex < imgs.length) ? String(imgs[createDialog.imageIndex]) : "";
                        var runtimeId = "";
                        if (createDialog.platform === "ios" && chosenImg.indexOf("|") >= 0) {
                            runtimeId = chosenImg.split("|")[1];
                        }
                        createDialog.createSubmitted({
                            platform: createDialog.platform,
                            name: createDialog.deviceName,
                            preset: p.id,
                            systemImage: createDialog.platform === "android" ? chosenImg : "",
                            deviceType: createDialog.iosDeviceType,
                            runtimeId: runtimeId,
                            width: p.width,
                            height: p.height,
                            dpi: p.dpi,
                            ramMb: createDialog.ramMb,
                            diskMb: createDialog.diskMb
                        });
                        createDialog.close();
                    }
                }
            }
        }
    }
}
