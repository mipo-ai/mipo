import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "GraphData.js" as GraphData
import "LocaleStrings.js" as Strings
import "AgentMeta.js" as AgentMeta

Item {
    id: page

    property bool signedIn: false
    property string selectedDate: ""
    property date monthDate: new Date()
    property var dayData: ({})
    property var activeDays: ({})
    property var catalog: localeManager.catalog

    signal toolRequested(string tool, var payload)
    signal recordSelected(var record)
    signal refreshRequested()
    signal openCodeSummaryRequested(string dateKey)

    function dateKey(value) {
        return value.getFullYear() + "-" + ("0" + (value.getMonth() + 1)).slice(-2) + "-" + ("0" + value.getDate()).slice(-2);
    }

    function dateFromKey(key) {
        var parts = key.split("-");
        return new Date(Number(parts[0]), Number(parts[1]) - 1, Number(parts[2]));
    }

    function dayStart(key) {
        return dateFromKey(key).getTime();
    }

    function cells() {
        var first = new Date(monthDate.getFullYear(), monthDate.getMonth(), 1);
        var lead = (first.getDay() + 6) % 7;
        var count = new Date(monthDate.getFullYear(), monthDate.getMonth() + 1, 0).getDate();
        var result = [];
        for (var i = 0; i < lead; i++) result.push("");
        for (var day = 1; day <= count; day++) result.push(dateKey(new Date(monthDate.getFullYear(), monthDate.getMonth(), day)));
        while (result.length % 7 !== 0) result.push("");
        return result;
    }

    function requestDate() {
        if (!page.selectedDate) return;
        var from = dayStart(page.selectedDate);
        var nextDay = dateFromKey(page.selectedDate);
        nextDay.setDate(nextDay.getDate() + 1);
        page.toolRequested("center.day", {from: from, to: nextDay.getTime()});
    }

    function requestMonth() {
        var from = new Date(page.monthDate.getFullYear(), page.monthDate.getMonth(), 1).getTime();
        var to = new Date(page.monthDate.getFullYear(), page.monthDate.getMonth() + 1, 1).getTime();
        page.toolRequested("center.active_days", {from: from, to: to, offset_minutes: -new Date(from).getTimezoneOffset()});
    }

    function moveDay(delta) {
        var prevYear = page.monthDate.getFullYear();
        var prevMonth = page.monthDate.getMonth();
        var date = dateFromKey(page.selectedDate);
        date.setDate(date.getDate() + delta);
        if (date > new Date()) return;
        page.selectedDate = dateKey(date);
        page.monthDate = new Date(date.getFullYear(), date.getMonth(), 1);
        if (date.getFullYear() !== prevYear || date.getMonth() !== prevMonth) {
            page.requestMonth();
        }
    }

    function moveMonth(delta) {
        page.monthDate = new Date(page.monthDate.getFullYear(), page.monthDate.getMonth() + delta, 1);
        page.requestMonth();
    }

    function listFor(key) {
        return page.dayData && page.dayData[key] ? page.dayData[key] : [];
    }

    function activityKind(item, group) {
        if (group === "tasks") return "task";
        if (group === "skills") return "skill";
        return GraphData.recordKind(item);
    }

    function tr(key, fallback) { return Strings.text(page.catalog, key, fallback); }

    onSelectedDateChanged: requestDate()
    onSignedInChanged: if (visible) { requestDate(); requestMonth(); }
    onVisibleChanged: if (visible) { requestDate(); requestMonth(); }
    Component.onCompleted: {
        if (!page.selectedDate) page.selectedDate = dateKey(new Date());
        page.monthDate = dateFromKey(page.selectedDate);
        if (page.visible) {
            page.requestDate();
            page.requestMonth();
        }
    }

    Rectangle { anchors.fill: parent; color: themeManager.colors.canvas }

    RowLayout {
        anchors.fill: parent
        anchors.margins: Math.min(28, Math.max(0, Math.min(parent.width, parent.height) / 4))
        spacing: 18

        // Left Calendar Panel
        MipoCard {
            Layout.preferredWidth: 296
            Layout.fillHeight: true
            radius: 18

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: 20
                spacing: 14

                RowLayout {
                    Layout.fillWidth: true
                    Label { text: qsTr("每日记忆"); color: themeManager.colors.text; font.pixelSize: 20; font.bold: true; Layout.fillWidth: true }
                    MipoButton {
                        text: qsTr("回到今天")
                        implicitHeight: 30
                        onClicked: { page.selectedDate = dateKey(new Date()); page.monthDate = dateFromKey(page.selectedDate); page.requestMonth(); }
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    MipoIconButton { iconName: "back"; iconSize: 14; onClicked: page.moveMonth(-1) }
                    Label {
                        text: Qt.formatDate(page.monthDate, qsTr("yyyy 年 MM 月"))
                        color: themeManager.colors.accentText
                        font.pixelSize: 15
                        font.bold: true
                        horizontalAlignment: Text.AlignHCenter
                        Layout.fillWidth: true
                    }
                    MipoIconButton { iconName: "forward"; iconSize: 14; onClicked: page.moveMonth(1) }
                }

                GridLayout {
                    columns: 7
                    columnSpacing: 4
                    rowSpacing: 6
                    Layout.fillWidth: true

                    Repeater {
                        model: [qsTr("一"), qsTr("二"), qsTr("三"), qsTr("四"), qsTr("五"), qsTr("六"), qsTr("日")]
                        Label {
                            text: modelData
                            color: themeManager.colors.faint
                            font.pixelSize: 11
                            font.weight: Font.DemiBold
                            horizontalAlignment: Text.AlignHCenter
                            Layout.fillWidth: true
                        }
                    }

                    Repeater {
                        model: page.cells()
                        delegate: Rectangle {
                            required property var modelData
                            readonly property bool isSelected: modelData === page.selectedDate
                            readonly property bool isToday: modelData === page.dateKey(new Date())
                            readonly property bool isFuture: modelData !== "" && modelData > page.dateKey(new Date())
                            readonly property bool hasActivity: modelData !== "" && Boolean(page.activeDays[modelData])

                            Layout.fillWidth: true
                            Layout.preferredHeight: 34
                            radius: 9
                            color: isSelected
                                ? themeManager.colors.accentSolid
                                : (dayMouse.containsMouse && !isFuture ? themeManager.colors.hover : "transparent")
                            border.width: isToday && !isSelected ? 1 : 0
                            border.color: themeManager.colors.accentBorder

                            Label {
                                anchors.centerIn: parent
                                anchors.verticalCenterOffset: hasActivity ? -2 : 0
                                text: modelData ? Number(modelData.slice(-2)) : ""
                                color: isSelected
                                    ? themeManager.colors.accentOnSolid
                                    : (isFuture ? themeManager.colors.faint : (isToday ? themeManager.colors.accent : themeManager.colors.textSecondary))
                                font.pixelSize: 12
                                font.weight: (isSelected || isToday) ? Font.Bold : Font.Normal
                            }

                            Rectangle {
                                visible: hasActivity
                                anchors.horizontalCenter: parent.horizontalCenter
                                anchors.bottom: parent.bottom
                                anchors.bottomMargin: 4
                                width: 4
                                height: 4
                                radius: 2
                                color: isSelected ? themeManager.colors.accentOnSolid : themeManager.colors.accent
                            }

                            MouseArea {
                                id: dayMouse
                                anchors.fill: parent
                                hoverEnabled: true
                                enabled: modelData !== "" && !isFuture
                                cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
                                onClicked: { page.selectedDate = modelData; page.monthDate = page.dateFromKey(modelData); }
                            }
                        }
                    }
                }

                Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }

                MipoCard {
                    Layout.fillWidth: true
                    implicitHeight: activeCol.implicitHeight + 24
                    elevated: true
                    radius: 12
                    ColumnLayout {
                        id: activeCol
                        anchors.fill: parent
                        anchors.margins: 12
                        spacing: 4
                        Label { text: qsTr("本月有活动日期"); color: themeManager.colors.muted; font.pixelSize: 12 }
                        Label { text: Object.keys(page.activeDays || {}).length + qsTr(" 天"); color: themeManager.colors.accent; font.pixelSize: 24; font.bold: true }
                        Label { text: qsTr("日期标记来自真实 center.active_days 接口。"); color: themeManager.colors.faint; font.pixelSize: 11; wrapMode: Text.WordWrap; Layout.fillWidth: true }
                    }
                }

                Item { Layout.fillHeight: true }
            }
        }

        // Right Daily Activities Area
        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 16

            RowLayout {
                Layout.fillWidth: true
                spacing: 12
                MipoIconButton { iconName: "back"; iconSize: 16; onClicked: page.moveDay(-1) }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 3
                    RowLayout {
                        spacing: 10
                        Label {
                            text: Qt.formatDate(page.dateFromKey(page.selectedDate || page.dateKey(new Date())), qsTr("yyyy 年 MM 月 dd 日"))
                            color: themeManager.colors.text
                            font.pixelSize: 25
                            font.bold: true
                        }
                        MipoBadge {
                            visible: page.selectedDate === page.dateKey(new Date())
                            text: qsTr("今日")
                            tone: "accent"
                        }
                    }
                    Label {
                        text: page.selectedDate === page.dateKey(new Date()) ? qsTr("今天的真实记忆、任务与技能变更") : qsTr("按日期回溯真实记忆变更记录")
                        color: themeManager.colors.muted
                        font.pixelSize: 13
                    }
                }
                MipoButton {
                    iconName: "chart"
                    text: qsTr("查看当日代码汇总")
                    implicitHeight: 32
                    onClicked: page.openCodeSummaryRequested(page.selectedDate || page.dateKey(new Date()))
                }
                MipoIconButton { iconName: "forward"; iconSize: 16; enabled: page.selectedDate < page.dateKey(new Date()); onClicked: page.moveDay(1) }
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 12
                Repeater {
                    model: [
                        {label: page.tr("graph.tasks", "任务活动"), key: "tasks", icon: "bolt", color: themeManager.graphKindColor("task")},
                        {label: page.tr("graph.records", "记忆变更"), key: "records", icon: "reader", color: themeManager.graphKindColor("knowledge")},
                        {label: page.tr("graph.skills", "技能变更"), key: "skills", icon: "toolbox", color: themeManager.graphKindColor("skill")}
                    ]
                    delegate: MipoCard {
                        required property var modelData
                        Layout.fillWidth: true
                        Layout.preferredHeight: 80
                        elevated: true
                        radius: 14
                        RowLayout {
                            anchors.fill: parent
                            anchors.margins: 16
                            spacing: 12
                            Rectangle {
                                Layout.preferredWidth: 38; Layout.preferredHeight: 38; radius: 10
                                color: Qt.alpha(modelData.color, themeManager.dark ? 0.16 : 0.12)
                                Icon { anchors.centerIn: parent; name: modelData.icon; size: 18; color: modelData.color }
                            }
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 2
                                Label { text: modelData.label; color: themeManager.colors.muted; font.pixelSize: 12 }
                                Label { text: page.listFor(modelData.key).length; color: modelData.color; font.pixelSize: 22; font.bold: true }
                            }
                        }
                    }
                }
            }

            RowLayout {
                Layout.fillWidth: true
                Layout.fillHeight: true
                spacing: 14
                Repeater {
                    model: [
                        {key: "tasks", title: qsTr("任务活动"), icon: "bolt", color: themeManager.graphKindColor("task")},
                        {key: "records", title: qsTr("记忆变更"), icon: "reader", color: themeManager.graphKindColor("knowledge")},
                        {key: "skills", title: qsTr("技能变更"), icon: "toolbox", color: themeManager.graphKindColor("skill")}
                    ]
                    delegate: MipoCard {
                        id: activityPanel
                        required property var modelData
                        property string categoryKey: modelData.key
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        radius: 16
                        ColumnLayout {
                            anchors.fill: parent
                            anchors.margins: 16
                            spacing: 10
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 8
                                Icon { name: activityPanel.modelData.icon; size: 16; color: activityPanel.modelData.color }
                                Label { text: activityPanel.modelData.title; color: themeManager.colors.text; font.pixelSize: 15; font.bold: true; Layout.fillWidth: true }
                                MipoBadge { text: page.listFor(activityPanel.categoryKey).length + ""; tone: "neutral"; compact: true }
                            }
                            Rectangle { Layout.fillWidth: true; height: 1; color: themeManager.colors.borderSubtle }
                            ListView {
                                Layout.fillWidth: true
                                Layout.fillHeight: true
                                clip: true
                                spacing: 7
                                model: page.listFor(activityPanel.categoryKey)
                                delegate: Rectangle {
                                    required property var modelData
                                    width: ListView.view.width
                                    height: 64
                                    radius: 11
                                    color: rowMouse.containsMouse ? themeManager.colors.hover : themeManager.colors.surfaceRaised
                                    border.color: rowMouse.containsMouse ? themeManager.colors.borderStrong : themeManager.colors.border
                                    Behavior on color { enabled: !themeManager.reducedMotion; ColorAnimation { duration: 120 } }
                                    ColumnLayout {
                                        anchors.fill: parent
                                        anchors.margins: 11
                                        spacing: 3
                                        RowLayout {
                                            Layout.fillWidth: true
                                            spacing: 6
                                            Label {
                                                text: modelData.title || modelData.goal || modelData.name || modelData.task_id || qsTr("未命名")
                                                color: themeManager.graphKindColor(page.activityKind(modelData, activityPanel.categoryKey))
                                                font.pixelSize: 13
                                                font.weight: Font.Medium
                                                elide: Text.ElideRight
                                                Layout.fillWidth: true
                                            }
                                            MipoBadge {
                                                visible: Boolean(modelData.source_agent)
                                                text: AgentMeta.displayName(modelData.source_agent)
                                                tone: "custom"
                                                customColor: AgentMeta.badgeColor(modelData.source_agent, themeManager.dark)
                                                iconName: "agent"
                                                compact: true
                                            }
                                        }
                                        Label {
                                            text: (modelData.summary || modelData.project || modelData.state || modelData.status || "")
                                            color: themeManager.colors.muted
                                            font.pixelSize: 11
                                            elide: Text.ElideRight
                                            Layout.fillWidth: true
                                        }
                                    }
                                    MouseArea {
                                        id: rowMouse
                                        anchors.fill: parent
                                        hoverEnabled: true
                                        enabled: Boolean(modelData.id || modelData.task_id || modelData.name || (activityPanel.categoryKey === "skills" && modelData.title))
                                        cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
                                        onClicked: page.recordSelected(
                                            activityPanel.categoryKey === "skills"
                                                ? Object.assign({}, modelData, {kind: "skill", name: modelData.name || modelData.title || ""})
                                                : modelData
                                        )
                                    }
                                }

                                ColumnLayout {
                                    anchors.centerIn: parent
                                    visible: page.listFor(activityPanel.categoryKey).length === 0
                                    spacing: 6
                                    Icon { Layout.alignment: Qt.AlignHCenter; name: activityPanel.modelData.icon; size: 24; color: themeManager.colors.faint; opacity: 0.6 }
                                    Label { Layout.alignment: Qt.AlignHCenter; text: qsTr("当天没有记录"); color: themeManager.colors.faint; font.pixelSize: 12 }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
