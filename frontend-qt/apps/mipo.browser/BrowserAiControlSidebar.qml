import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Rectangle {
    id: sidebar
    required property var browser

    color: browser.cSurface

    Rectangle {
        anchors.left: parent.left; anchors.top: parent.top; anchors.bottom: parent.bottom
        width: 1; color: sidebar.browser.cBorder
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        RowLayout {
            Layout.fillWidth: true; Layout.leftMargin: 14; Layout.rightMargin: 10; Layout.topMargin: 12; Layout.bottomMargin: 10; spacing: 8
            Label { text: qsTr("浏览器 AI 控制"); color: sidebar.browser.cText; font.pixelSize: 14; font.bold: true; Layout.fillWidth: true }
            Rectangle {
                Layout.preferredHeight: 22; Layout.preferredWidth: panelStateLbl.implicitWidth + 14; radius: 11
                color: sidebar.browser.effectiveAiStopped || sidebar.browser.effectiveAiPaused ? Qt.alpha(sidebar.browser.cDanger, 0.14) : Qt.alpha(sidebar.browser.cSuccess, 0.14)
                border.color: sidebar.browser.effectiveAiStopped || sidebar.browser.effectiveAiPaused ? Qt.alpha(sidebar.browser.cDanger, 0.35) : Qt.alpha(sidebar.browser.cSuccess, 0.35)
                Label {
                    id: panelStateLbl; anchors.centerIn: parent
                    text: sidebar.browser.effectiveAiStopped ? qsTr("已停止") : (sidebar.browser.effectiveAiPaused ? qsTr("已暂停") : qsTr("运行中"))
                    color: sidebar.browser.effectiveAiStopped || sidebar.browser.effectiveAiPaused ? sidebar.browser.cDanger : sidebar.browser.cSuccess
                    font.pixelSize: 11; font.bold: true
                }
            }
            Button {
                id: closeAiPanelBtn; text: "×"; implicitWidth: 26; implicitHeight: 26
                onClicked: sidebar.browser.aiControlPanelOpen = false
                background: Rectangle { radius: 6; color: closeAiPanelBtn.hovered ? sidebar.browser.cSurfaceAlt : "transparent" }
                contentItem: Label { text: "×"; color: sidebar.browser.cMuted; font.pixelSize: 15; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
            }
        }

        Rectangle { Layout.fillWidth: true; height: 1; color: sidebar.browser.cBorder }

        ScrollView {
            id: aiSideScroll
            Layout.fillWidth: true; Layout.fillHeight: true; clip: true; contentWidth: availableWidth

            ColumnLayout {
                width: aiSideScroll.availableWidth
                spacing: 12

                Rectangle {
                    Layout.fillWidth: true; Layout.leftMargin: 12; Layout.rightMargin: 12; Layout.topMargin: 12
                    implicitHeight: ctrlBoxCol.implicitHeight + 20; radius: 10
                    color: sidebar.browser.cSurfaceAlt; border.color: sidebar.browser.cBorder

                    ColumnLayout {
                        id: ctrlBoxCol; anchors.fill: parent; anchors.margins: 10; spacing: 8
                        Label { text: qsTr("实时控制状态"); color: sidebar.browser.cText; font.pixelSize: 12; font.bold: true }
                        Label { text: qsTr("控制 Connected AI Agent 对当前内置浏览器与本机应用的自动化执行。"); color: sidebar.browser.cMuted; font.pixelSize: 11; wrapMode: Text.WordWrap; Layout.fillWidth: true }
                        RowLayout {
                            Layout.fillWidth: true; spacing: 8
                            Button {
                                id: sidePauseBtn; Layout.fillWidth: true; implicitHeight: 30
                                text: sidebar.browser.effectiveAiPaused ? qsTr("继续 AI 控制") : qsTr("暂停 AI")
                                onClicked: sidebar.browser.sendMcpControl(sidebar.browser.effectiveAiPaused ? "resume" : "pause")
                                background: Rectangle { radius: 7; color: sidebar.browser.effectiveAiPaused ? sidebar.browser.cAccent : sidebar.browser.cSurface; border.color: sidebar.browser.effectiveAiPaused ? sidebar.browser.cAccent : sidebar.browser.cBorder }
                                contentItem: Label { text: sidePauseBtn.text; color: sidebar.browser.effectiveAiPaused ? "#ffffff" : sidebar.browser.cText; font.pixelSize: 12; font.bold: true; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                            }
                            Button {
                                id: sideStopBtn; Layout.fillWidth: true; implicitHeight: 30
                                enabled: !sidebar.browser.effectiveAiStopped; text: qsTr("停止 AI")
                                onClicked: sidebar.browser.sendMcpControl("stop")
                                background: Rectangle { radius: 7; color: sideStopBtn.enabled ? Qt.alpha(sidebar.browser.cDanger, 0.12) : sidebar.browser.cSurface; border.color: sideStopBtn.enabled ? Qt.alpha(sidebar.browser.cDanger, 0.45) : sidebar.browser.cBorder }
                                contentItem: Label { text: sideStopBtn.text; color: sideStopBtn.enabled ? sidebar.browser.cDanger : sidebar.browser.cMuted; font.pixelSize: 12; font.bold: true; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                            }
                        }
                    }
                }

                Rectangle {
                    Layout.fillWidth: true; Layout.leftMargin: 12; Layout.rightMargin: 12
                    implicitHeight: permSideCol.implicitHeight + 20; radius: 10
                    color: sidebar.browser.cSurfaceAlt; border.color: sidebar.browser.cBorder

                    ColumnLayout {
                        id: permSideCol; anchors.fill: parent; anchors.margins: 10; spacing: 8
                        Label { text: qsTr("操作权限模式"); color: sidebar.browser.cText; font.pixelSize: 12; font.bold: true }
                        Rectangle {
                            id: sideOpt1; readonly property bool selected: sidebar.browser.mcpPermissionMode !== "allow_all_actions"
                            Layout.fillWidth: true; implicitHeight: sideOpt1Col.implicitHeight + 16; radius: 8
                            color: selected ? sidebar.browser.cAccentBg : sidebar.browser.cSurface; border.color: selected ? sidebar.browser.cAccent : sidebar.browser.cBorder
                            ColumnLayout {
                                id: sideOpt1Col; anchors.fill: parent; anchors.margins: 8; spacing: 3
                                Label { text: qsTr("每次操作前询问我"); color: sideOpt1.selected ? sidebar.browser.cAccent : sidebar.browser.cText; font.pixelSize: 12; font.bold: true }
                                Label { text: qsTr("读取页面无需确认；点击、输入、下载等操作前会弹出确认（30 秒超时自动取消）。"); color: sidebar.browser.cMuted; font.pixelSize: 11; wrapMode: Text.WordWrap; Layout.fillWidth: true }
                            }
                            MouseArea {
                                anchors.fill: parent; cursorShape: Qt.PointingHandCursor
                                onClicked: { sidebar.browser.confirmAllowAllOpen = false; sidebar.browser.sendMcpControl("set_permission_mode", { permissionMode: "approve_actions", mode: "approve_actions" }); }
                            }
                        }
                        Rectangle {
                            id: sideOpt2; readonly property bool selected: sidebar.browser.mcpPermissionMode === "allow_all_actions"
                            Layout.fillWidth: true; implicitHeight: sideOpt2Col.implicitHeight + 16; radius: 8
                            color: selected ? Qt.alpha(sidebar.browser.cDanger, 0.10) : sidebar.browser.cSurface
                            border.color: selected ? Qt.alpha(sidebar.browser.cDanger, 0.65) : sidebar.browser.cBorder
                            ColumnLayout {
                                id: sideOpt2Col; anchors.fill: parent; anchors.margins: 8; spacing: 3
                                Label { text: qsTr("允许 AI 直接执行所有操作"); color: sideOpt2.selected ? sidebar.browser.cDanger : sidebar.browser.cText; font.pixelSize: 12; font.bold: true }
                                Label { text: qsTr("AI 可直接点击、填表、开关标签页与清理站点数据；敏感操作仍需单独确认。"); color: sidebar.browser.cMuted; font.pixelSize: 11; wrapMode: Text.WordWrap; Layout.fillWidth: true }
                            }
                            MouseArea {
                                anchors.fill: parent; cursorShape: Qt.PointingHandCursor
                                onClicked: { if (sidebar.browser.mcpPermissionMode !== "allow_all_actions") sidebar.browser.confirmAllowAllOpen = true; }
                            }
                        }
                        Rectangle {
                            visible: sidebar.browser.confirmAllowAllOpen
                            Layout.fillWidth: true; implicitHeight: sideConfirmCol.implicitHeight + 16; radius: 8
                            color: Qt.alpha(sidebar.browser.cDanger, 0.10); border.color: Qt.alpha(sidebar.browser.cDanger, 0.45)
                            ColumnLayout {
                                id: sideConfirmCol; anchors.fill: parent; anchors.margins: 8; spacing: 6
                                Label { text: qsTr("确认开启自动操作权限？"); color: sidebar.browser.cDanger; font.pixelSize: 12; font.bold: true }
                                Label { text: qsTr("开启后可在「AI 控制」中随时一键暂停或停止。"); color: sidebar.browser.cText; font.pixelSize: 11; wrapMode: Text.WordWrap; Layout.fillWidth: true }
                                RowLayout {
                                    Layout.fillWidth: true; Item { Layout.fillWidth: true }
                                    Button {
                                        text: qsTr("取消"); implicitHeight: 26; leftPadding: 10; rightPadding: 10
                                        onClicked: sidebar.browser.confirmAllowAllOpen = false
                                        background: Rectangle { radius: 6; color: sidebar.browser.cSurface; border.color: sidebar.browser.cBorder }
                                        contentItem: Label { text: qsTr("取消"); color: sidebar.browser.cText; font.pixelSize: 11; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                                    }
                                    Button {
                                        text: qsTr("确认允许"); implicitHeight: 26; leftPadding: 10; rightPadding: 10
                                        onClicked: { sidebar.browser.confirmAllowAllOpen = false; sidebar.browser.sendMcpControl("set_permission_mode", { permissionMode: "allow_all_actions", mode: "allow_all_actions" }); }
                                        background: Rectangle { radius: 6; color: sidebar.browser.cDanger }
                                        contentItem: Label { text: qsTr("确认允许"); color: "#ffffff"; font.pixelSize: 11; font.bold: true; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
                                    }
                                }
                            }
                        }
                    }
                }

                Rectangle {
                    Layout.fillWidth: true; Layout.leftMargin: 12; Layout.rightMargin: 12
                    implicitHeight: sideToolsCol.implicitHeight + 20; radius: 10
                    color: sidebar.browser.cSurfaceAlt; border.color: sidebar.browser.cBorder

                    ColumnLayout {
                        id: sideToolsCol; anchors.fill: parent; anchors.margins: 10; spacing: 8
                        Label { text: qsTr("浏览器提供的 MCP 工具"); color: sidebar.browser.cText; font.pixelSize: 12; font.bold: true }
                        Repeater {
                            model: [
                                { tag: qsTr("读取与调试"), tools: "browser.list_tabs / get_active_tab / read_page / get_page_snapshot / find_elements / capture_screenshot / read_console / read_network / get_response_body" },
                                { tag: qsTr("页面导航与自动化测试"), tools: "browser.open_tab / open_private_window / navigate / reload_tab / go_back / go_forward / activate_tab / close_tab / element_click / element_fill / type / element_select / press_key / scroll / wait_for / execute_script" },
                                { tag: qsTr("应用控制"), tools: qsTr("apps.invoke（调用已安装应用声明的本地自动化操作）") }
                            ]
                            delegate: Rectangle {
                                required property var modelData
                                Layout.fillWidth: true; implicitHeight: sideToolItemCol.implicitHeight + 14; radius: 8
                                color: sidebar.browser.cSurface; border.color: sidebar.browser.cBorder
                                ColumnLayout {
                                    id: sideToolItemCol; anchors.fill: parent; anchors.margins: 7; spacing: 3
                                    Label { text: modelData.tag; color: sidebar.browser.cAccent; font.pixelSize: 11; font.bold: true }
                                    Label { text: modelData.tools; color: sidebar.browser.cText; font.family: "Menlo"; font.pixelSize: 10; wrapMode: Text.WordWrap; Layout.fillWidth: true }
                                }
                            }
                        }
                    }
                }

                Rectangle {
                    Layout.fillWidth: true; Layout.leftMargin: 12; Layout.rightMargin: 12; Layout.bottomMargin: 12
                    implicitHeight: sideResCol.implicitHeight + 20; radius: 10
                    color: sidebar.browser.cSurfaceAlt; border.color: sidebar.browser.cBorder

                    ColumnLayout {
                        id: sideResCol; anchors.fill: parent; anchors.margins: 10; spacing: 8
                        Label { text: qsTr("浏览器提供的 MCP 资源"); color: sidebar.browser.cText; font.pixelSize: 12; font.bold: true }
                        Flow {
                            Layout.fillWidth: true; spacing: 6
                            Repeater {
                                model: ["mipo://windows", "mipo://bookmarks", "mipo://reading-list", "mipo://downloads", "mipo://tabs/{tab_id}", "mipo://tabs/{tab_id}/snapshot"]
                                delegate: Rectangle {
                                    required property string modelData
                                    width: sideResLbl.implicitWidth + 14; height: 24; radius: 6
                                    color: sidebar.browser.cSurface; border.color: sidebar.browser.cBorder
                                    Label { id: sideResLbl; anchors.centerIn: parent; text: parent.modelData; color: sidebar.browser.cAccent; font.family: "Menlo"; font.pixelSize: 10 }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
