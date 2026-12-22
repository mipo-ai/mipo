import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Dialogs 6.8
import QtQuick.Layouts 6.8
import QtQuick.Effects
import "AgentMeta.js" as AgentMeta

Item {
    id: page

    property bool embedded: false
    property bool signedIn: false
    property bool busy: false
    property string errorText: ""
    property string searchQuery: ""
    property var skills: []
    property int skillsTotal: 0
    property int skillsPage: 0
    property bool skillsLoading: false
    readonly property int skillsPageSize: 50
    property var skillDetail: null
    property bool skillDetailLoading: false
    property var hostResults: ({})
    property string lastHostMethod: ""
    property string fileNotice: ""

    implicitHeight: embedded ? rootLayout.implicitHeight : 0

    signal skillSelected(var skill)
    signal skillPrefetchRequested(var skill)
    signal skillEditorRequested(var skill)
    signal toolRequested(string tool, var payload)
    signal hostRequested(string method, var payload)
    signal refreshRequested()
    signal pageRequested(int page)
    signal searchCleared()
    signal bindEmailRequested(string reason)

    function filteredSkills() {
        var list = (page.skills && typeof page.skills.length === "number") ? page.skills : [];
        var q = String(page.searchQuery || "").trim().toLowerCase();
        if (!q) return list;
        var out = [];
        for (var i = 0; i < list.length; i++) {
            var item = list[i];
            if (!item) continue;
            var blob = [item.name, item.description, item.status, item.source_agent, item.origin].join(" ").toLowerCase();
            if (blob.indexOf(q) >= 0) out.push(item);
        }
        return out;
    }

    function localPath(url) {
        if (!url) return "";
        if (typeof url.toLocalFile === "function") return url.toLocalFile();
        return decodeURIComponent(url.toString().replace(/^file:\/\//, ""));
    }
    function readSkill(path, folder) {
        page.fileNotice = qsTr("正在读取技能文件…");
        page.hostRequested("memory.skill.read", {path: path, folder: folder});
    }
    function exportSkill() {
        if (!page.skillDetail) return;
        exportFolderDialog.open();
    }
    function statusTone(status) {
        if (status === "verified") return "success";
        if (status === "deprecated") return "danger";
        return "info";
    }
    function skillFilesList(skill) {
        var files = skill ? skill.files : null;
        if (!files || typeof files !== "object" || typeof files.length !== "number") return [];
        var list = [];
        for (var i = 0; i < files.length; i++) list.push(files[i]);
        return list;
    }
    function skillFilesSummary(skill) {
        if (!skill || skill.files === undefined || skill.files === null) return "";
        if (typeof skill.files === "number") {
            return skill.files > 0 ? qsTr("附属文件：") + skill.files + qsTr(" 个") : "";
        }
        var list = skillFilesList(skill);
        if (list.length === 0) return "";
        return qsTr("附属文件：") + list.map(function(file) { return file && file.path ? file.path : String(file || ""); }).join("、");
    }

    Dialog {
        id: deleteDialog
        modal: true
        dim: true
        width: 410
        padding: 22
        anchors.centerIn: Overlay.overlay
        background: Rectangle {
            radius: 16
            color: themeManager.colors.surfaceElevated
            border.color: themeManager.colors.borderStrong
            layer.enabled: true
            layer.effect: MultiEffect {
                shadowEnabled: true
                shadowColor: themeManager.colors.shadow
                shadowBlur: 0.55
                shadowVerticalOffset: 10
            }
        }
        contentItem: ColumnLayout {
            spacing: 14
            Label { text: qsTr("删除技能？"); color: themeManager.colors.text; font.pixelSize: 18; font.bold: true }
            Label { text: qsTr("删除后将从记忆中心移除“") + (page.skillDetail ? page.skillDetail.name : "") + qsTr("”。是否继续？"); color: themeManager.colors.textSecondary; font.pixelSize: 13; wrapMode: Text.WordWrap; Layout.fillWidth: true }
            RowLayout {
                Layout.fillWidth: true
                Item { Layout.fillWidth: true }
                MipoButton { text: qsTr("取消"); onClicked: deleteDialog.close() }
                MipoButton { variant: "danger"; text: qsTr("确认删除"); onClicked: { deleteDialog.close(); if (page.skillDetail) page.toolRequested("center.skill_delete", {name: page.skillDetail.name}) } }
            }
        }
    }

    onHostResultsChanged: {
        if (!page.visible) return;
        if (page.lastHostMethod === "memory.skill.read") {
            var response = page.hostResults["memory.skill.read"];
            var importedSkill = response && response.skill
                ? response.skill
                : (response && (response.name || response.body !== undefined) ? response : null);
            if (importedSkill) {
                page.fileNotice = qsTr("已读取技能文件，请检查后保存到 AI 记忆");
                page.skillEditorRequested(Object.assign({}, importedSkill, {origin: "import"}));
            }
        } else if (page.lastHostMethod === "memory.skill.write") {
            var written = page.hostResults["memory.skill.write"] || ({});
            page.fileNotice = written.path ? qsTr("技能已导出到：") + written.path : qsTr("技能导出已完成");
        }
    }

    FileDialog {
        id: skillFileDialog
        title: qsTr("选择 SKILL.md")
        fileMode: FileDialog.OpenFile
        nameFilters: ["SKILL.md (*.md)", "Markdown (*.md)"]
        onAccepted: page.readSkill(page.localPath(selectedFile), false)
    }

    FolderDialog {
        id: skillFolderDialog
        title: qsTr("选择技能目录")
        onAccepted: page.readSkill(page.localPath(selectedFolder), true)
    }

    FolderDialog {
        id: exportFolderDialog
        title: qsTr("选择技能导出目录")
        onAccepted: page.hostRequested("memory.skill.write", {parent: page.localPath(selectedFolder), skill: page.skillDetail})
    }

    Rectangle { visible: !page.embedded; anchors.fill: parent; color: themeManager.colors.canvas }

    ColumnLayout {
        id: rootLayout
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.bottom: page.embedded ? undefined : parent.bottom
        anchors.margins: page.embedded ? 0 : Math.min(28, Math.max(0, Math.min(parent.width, parent.height) / 4))
        spacing: 14

        RowLayout {
            Layout.fillWidth: true
            spacing: 10
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 4
                RowLayout {
                    spacing: 8
                    Label {
                        text: page.embedded ? qsTr("我的技能库") : qsTr("技能")
                        color: themeManager.colors.text
                        font.pixelSize: page.embedded ? 17 : 26
                        font.bold: true
                    }
                    MipoBadge {
                        visible: page.skillsTotal > 0 || page.filteredSkills().length > 0
                        text: page.searchQuery.trim().length > 0
                            ? (page.filteredSkills().length + " / " + Math.max(page.skillsTotal, page.skills ? page.skills.length : 0) + qsTr(" 项"))
                            : (Math.max(page.skillsTotal, page.skills ? page.skills.length : 0) + qsTr(" 项"))
                        tone: "info"
                        compact: page.embedded
                    }
                }
                Label {
                    text: qsTr("技能状态实时同步自云端记忆服务，保存、验证与归档均即时生效。")
                    color: themeManager.colors.muted
                    font.pixelSize: page.embedded ? 12 : 13
                    wrapMode: Text.WordWrap
                    Layout.fillWidth: true
                }
            }
            MipoButton {
                implicitHeight: page.embedded ? 32 : 36
                text: qsTr("导入 SKILL.md")
                enabled: !page.busy
                onClicked: skillFileDialog.open()
            }
            MipoButton {
                implicitHeight: page.embedded ? 32 : 36
                text: qsTr("导入目录")
                enabled: !page.busy
                onClicked: skillFolderDialog.open()
            }
            MipoButton {
                implicitHeight: page.embedded ? 32 : 36
                text: qsTr("导出选中")
                enabled: !page.busy && page.skillDetail !== null && !page.skillDetailLoading
                onClicked: page.exportSkill()
            }
            MipoButton {
                implicitHeight: page.embedded ? 32 : 36
                variant: "primary"
                iconName: "plus"
                text: qsTr("新建技能")
                enabled: !page.busy
                onClicked: page.skillEditorRequested(null)
            }
        }

        Rectangle {
            visible: page.fileNotice.length > 0
            Layout.fillWidth: true
            implicitHeight: noticeLbl.implicitHeight + 16
            radius: 10
            color: themeManager.colors.successSurface
            border.color: themeManager.colors.successBorder
            Label { id: noticeLbl; anchors.fill: parent; anchors.margins: 8; text: page.fileNotice; color: themeManager.colors.success; font.pixelSize: 12; wrapMode: Text.WordWrap }
        }
        Rectangle {
            visible: page.errorText.length > 0
            Layout.fillWidth: true
            implicitHeight: errLbl.implicitHeight + 16
            radius: 10
            color: themeManager.colors.dangerSurface
            border.color: themeManager.colors.dangerBorder
            Label { id: errLbl; anchors.fill: parent; anchors.margins: 8; text: page.errorText; color: themeManager.colors.dangerText; font.pixelSize: 12; wrapMode: Text.WordWrap }
        }

        MipoCard {
            Layout.fillWidth: true
            Layout.fillHeight: !page.embedded
            Layout.preferredHeight: page.embedded ? (cardContentLayout.implicitHeight + 32) : -1
            elevated: page.embedded
            radius: 14

            ColumnLayout {
                id: cardContentLayout
                anchors.fill: parent
                anchors.margins: 16
                spacing: 12

                ScrollView {
                    visible: !page.embedded
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    Layout.minimumHeight: 140
                    clip: true
                    contentWidth: availableWidth
                    Loader {
                        width: parent.width
                        active: !page.embedded
                        sourceComponent: skillListComponent
                    }
                }

                Loader {
                    visible: page.embedded
                    Layout.fillWidth: true
                    Layout.preferredHeight: item ? item.implicitHeight : 220
                    active: page.embedded
                    sourceComponent: skillListComponent
                }

                RowLayout {
                    visible: page.skillsTotal > page.skillsPageSize || page.skillsLoading
                    Layout.fillWidth: true
                    MipoButton { text: qsTr("上一页"); iconName: "back"; enabled: page.skillsPage > 0 && !page.skillsLoading; onClicked: page.pageRequested(page.skillsPage - 1) }
                    Label {
                        Layout.fillWidth: true
                        horizontalAlignment: Text.AlignHCenter
                        color: themeManager.colors.muted
                        font.pixelSize: 12
                        text: qsTr("第 ") + (page.skillsPage + 1) + " / " + Math.max(1, Math.ceil(page.skillsTotal / page.skillsPageSize)) + qsTr(" 页 · 共 ") + page.skillsTotal + qsTr(" 项")
                    }
                    MipoButton { text: qsTr("下一页"); iconName: "forward"; enabled: (page.skillsPage + 1) * page.skillsPageSize < page.skillsTotal && !page.skillsLoading; onClicked: page.pageRequested(page.skillsPage + 1) }
                }
            }
        }
    }

    Component {
        id: skillListComponent
        Item {
            implicitHeight: Math.max(220, skillListCol.implicitHeight)

            Column {
                id: skillListCol
                width: parent.width
                spacing: 8

                Repeater {
                    model: page.filteredSkills()
                    delegate: Item {
                        id: skillDelegate
                        required property var modelData
                        width: skillListCol.width
                        property bool expanded: page.skillDetail && page.skillDetail.name === modelData.name
                        readonly property color iconColor: modelData.status === "verified" ? themeManager.colors.success : themeManager.colors.info
                        height: 78 + (expanded ? 386 : 0)
                        Behavior on height {
                            enabled: !themeManager.reducedMotion
                            NumberAnimation { duration: 180; easing.type: Easing.OutCubic }
                        }
                        Column {
                            anchors.fill: parent
                            spacing: 8
                            Rectangle {
                                id: skillRow
                                width: parent.width
                                height: 78
                                radius: 12
                                color: skillDelegate.expanded
                                    ? themeManager.colors.accentSurface
                                    : (skillMouse.containsMouse ? themeManager.colors.hover : themeManager.colors.surfaceRaised)
                                border.color: skillDelegate.expanded
                                    ? themeManager.colors.accentBorder
                                    : (skillMouse.containsMouse ? themeManager.colors.borderStrong : themeManager.colors.border)
                                Behavior on color { enabled: !themeManager.reducedMotion; ColorAnimation { duration: 130 } }
                                RowLayout {
                                    anchors.fill: parent
                                    anchors.leftMargin: 14
                                    anchors.rightMargin: 14
                                    spacing: 12
                                    Rectangle {
                                        Layout.preferredWidth: 38; Layout.preferredHeight: 38; radius: 10
                                        color: Qt.alpha(skillDelegate.iconColor, themeManager.dark ? 0.16 : 0.12)
                                        Icon { anchors.centerIn: parent; name: "toolbox"; size: 18; color: skillDelegate.iconColor }
                                    }
                                    ColumnLayout {
                                        Layout.fillWidth: true
                                        spacing: 4
                                        RowLayout {
                                            spacing: 8
                                            Label {
                                                text: modelData.name || qsTr("未命名技能")
                                                color: skillDelegate.expanded ? themeManager.colors.accentText : themeManager.colors.text
                                                font.pixelSize: 14
                                                font.weight: Font.DemiBold
                                                elide: Text.ElideRight
                                            }
                                            MipoBadge {
                                                text: modelData.status || "candidate"
                                                tone: page.statusTone(modelData.status)
                                                dot: true
                                                compact: true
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
                                            text: modelData.description || qsTr("暂无技能描述")
                                            color: themeManager.colors.muted
                                            font.pixelSize: 12
                                            elide: Text.ElideRight
                                            Layout.fillWidth: true
                                        }
                                    }
                                    Icon {
                                        name: "chevron-right"
                                        size: 13
                                        rotation: skillDelegate.expanded ? 90 : 0
                                        color: skillDelegate.expanded ? themeManager.colors.accent : themeManager.colors.faint
                                        Behavior on rotation {
                                            enabled: !themeManager.reducedMotion
                                            NumberAnimation { duration: 150; easing.type: Easing.OutCubic }
                                        }
                                    }
                                }
                                MouseArea {
                                    id: skillMouse
                                    anchors.fill: parent
                                    hoverEnabled: true
                                    cursorShape: Qt.PointingHandCursor
                                    onEntered: prefetchTimer.restart()
                                    onExited: prefetchTimer.stop()
                                    onClicked: page.skillSelected(modelData)
                                }
                                Timer {
                                    id: prefetchTimer
                                    interval: 240
                                    repeat: false
                                    onTriggered: page.skillPrefetchRequested(modelData)
                                }
                            }
                            Loader {
                                width: parent.width
                                height: skillDelegate.expanded ? 378 : 0
                                active: page.visible && skillDelegate.expanded
                                sourceComponent: skillDetailComponent
                                Behavior on height {
                                    enabled: !themeManager.reducedMotion
                                    NumberAnimation { duration: 180; easing.type: Easing.OutCubic }
                                }
                            }
                        }
                    }
                }
            }

            MipoLoadingOverlay {
                anchors.fill: parent
                showDelayMs: page.filteredSkills().length > 0 ? 260 : 120
                active: page.skillsLoading
                dimBackground: page.filteredSkills().length > 0
                orbSize: 132
                title: page.filteredSkills().length > 0 ? qsTr("正在加载更多技能…") : qsTr("正在加载技能…")
                subtitle: qsTr("正在同步个人与系统可复用技能")
            }

            ColumnLayout {
                anchors.centerIn: parent
                visible: !page.skillsLoading && page.filteredSkills().length === 0
                spacing: 8
                Icon { Layout.alignment: Qt.AlignHCenter; name: "toolbox"; size: 30; color: themeManager.colors.faint }
                Label {
                    Layout.alignment: Qt.AlignHCenter
                    text: page.searchQuery.trim().length > 0 ? qsTr("没有匹配的技能") : qsTr("暂无技能")
                    color: themeManager.colors.muted
                    font.pixelSize: 14
                }
                MipoButton {
                    visible: page.searchQuery.trim().length > 0
                    Layout.alignment: Qt.AlignHCenter
                    text: qsTr("清除搜索词")
                    onClicked: page.searchCleared()
                }
            }
        }
    }

    Component {
        id: skillDetailComponent
        MipoCard {
            elevated: true
            accentBordered: true
            radius: 14
            ColumnLayout {
                anchors.fill: parent
                anchors.margins: 20
                spacing: 11
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8
                    Label { text: page.skillDetail ? (page.skillDetail.name || qsTr("技能详情")) : qsTr("技能详情"); color: themeManager.colors.accentText; font.pixelSize: 19; font.bold: true; Layout.fillWidth: true }
                    MipoBadge { visible: page.skillDetailLoading; text: qsTr("正在加载…"); tone: "accent"; compact: true }
                    MipoButton { visible: page.skillDetail !== null; enabled: !page.busy && !page.skillDetailLoading; variant: "primary"; text: qsTr("编辑技能"); onClicked: page.skillEditorRequested(page.skillDetail) }
                }
                Label {
                    visible: page.skillDetail !== null
                    text: page.skillDetail ? (page.skillDetail.description || qsTr("暂无描述")) : ""
                    color: themeManager.colors.muted
                    font.pixelSize: 12
                    wrapMode: Text.WordWrap
                    Layout.fillWidth: true
                }
                RowLayout {
                    visible: page.skillDetail !== null && (page.skillFilesSummary(page.skillDetail).length > 0 || Boolean(page.skillDetail.source_agent))
                    Layout.fillWidth: true
                    spacing: 6
                    MipoBadge {
                        visible: page.skillFilesSummary(page.skillDetail).length > 0
                        text: page.skillFilesSummary(page.skillDetail)
                        tone: "neutral"
                        compact: true
                    }
                    MipoBadge {
                        visible: Boolean(page.skillDetail && page.skillDetail.source_agent)
                        text: qsTr("写入: ") + AgentMeta.displayName(page.skillDetail ? page.skillDetail.source_agent : "")
                        tone: "custom"
                        customColor: AgentMeta.badgeColor(page.skillDetail ? page.skillDetail.source_agent : "", themeManager.dark)
                        iconName: "agent"
                        compact: true
                    }
                }
                Rectangle {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    radius: 10
                    color: themeManager.colors.input
                    border.color: themeManager.colors.border
                    ScrollView {
                        anchors.fill: parent
                        anchors.margins: 12
                        clip: true
                        Label {
                            width: parent.width
                            text: page.skillDetailLoading && page.skillDetail && !page.skillDetail.body ? qsTr("正在加载技能正文…") : (page.skillDetail ? (page.skillDetail.body || qsTr("暂无正文")) : qsTr("选择技能查看详情"))
                            color: themeManager.colors.textSecondary
                            font.pixelSize: 14
                            wrapMode: Text.WordWrap
                            lineHeight: 1.45
                        }
                    }
                }
                RowLayout {
                    Layout.fillWidth: true
                    visible: page.skillDetail !== null
                    spacing: 8
                    Label { text: qsTr("状态管理"); color: themeManager.colors.muted; font.pixelSize: 12; Layout.fillWidth: true }
                    MipoButton { text: qsTr("标记为已验证"); enabled: !page.busy && page.skillDetail && page.skillDetail.status !== "verified"; onClicked: page.toolRequested("center.skill_status", {name: page.skillDetail.name, status: "verified"}) }
                    MipoButton { text: qsTr("弃用"); enabled: !page.busy && page.skillDetail && page.skillDetail.status !== "deprecated"; onClicked: page.toolRequested("center.skill_status", {name: page.skillDetail.name, status: "deprecated"}) }
                    MipoButton { variant: "danger"; text: qsTr("删除"); enabled: !page.busy && page.skillDetail !== null; onClicked: deleteDialog.open() }
                }
            }
        }
    }
}
