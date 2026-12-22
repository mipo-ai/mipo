import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

Rectangle {
    id: diffStage
    required property var remote

    property string wtNameDraft: ""

    color: remote.cBg

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        RemoteModeBar { remote: diffStage.remote }

        // Top Git Action Bar
        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 46
            color: diffStage.remote.cPanelAlt
            Rectangle { anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom; height: 1; color: diffStage.remote.cBorder }

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 12
                anchors.rightMargin: 12
                spacing: 8

                RemoteBadge {
                    remote: diffStage.remote
                    visible: diffStage.remote.gitIsRepo && diffStage.remote.gitBranch.length > 0
                    text: "🌿 " + diffStage.remote.gitBranch
                    tone: "accent"
                }

                RemoteBadge {
                    remote: diffStage.remote
                    visible: diffStage.remote.gitIsRepo
                    text: "+" + diffStage.remote.gitTotalAdditions + " / -" + diffStage.remote.gitTotalDeletions
                    tone: diffStage.remote.gitTotalChanged > 0 ? "success" : "neutral"
                }

                Item { Layout.fillWidth: true }

                TextField {
                    id: wtNameInput
                    Layout.preferredWidth: 165
                    Layout.preferredHeight: 28
                    visible: diffStage.remote.gitIsRepo
                    text: diffStage.wtNameDraft
                    placeholderText: qsTr("新 Worktree 任务名…")
                    placeholderTextColor: diffStage.remote.cMuted
                    color: diffStage.remote.cText
                    font.pixelSize: 11
                    background: Rectangle { radius: 6; color: diffStage.remote.cPanel; border.color: wtNameInput.activeFocus ? diffStage.remote.cAccent : diffStage.remote.cBorder }
                    onTextChanged: diffStage.wtNameDraft = text
                    onAccepted: {
                        diffStage.remote.createRemoteWorktree(diffStage.wtNameDraft);
                        diffStage.wtNameDraft = "";
                    }
                }

                RemoteButton {
                    remote: diffStage.remote
                    visible: diffStage.remote.gitIsRepo
                    text: qsTr("+ 隔离 Worktree")
                    compact: true
                    onClicked: {
                        diffStage.remote.createRemoteWorktree(diffStage.wtNameDraft);
                        diffStage.wtNameDraft = "";
                    }
                }

                RemoteButton {
                    remote: diffStage.remote
                    text: diffStage.remote.gitLoading ? qsTr("加载中…") : qsTr("↻ 刷新 Diff")
                    variant: "primary"
                    compact: true
                    enabled: !diffStage.remote.gitLoading
                    onClicked: diffStage.remote.refreshGitStatus(false)
                }
            }
        }

        // Status / Error Banner
        Rectangle {
            visible: diffStage.remote.statusBanner.length > 0
            Layout.fillWidth: true
            implicitHeight: diffBannerRow.implicitHeight + 14
            color: diffStage.remote.statusError ? diffStage.remote.cDangerSoft : diffStage.remote.cAccentSoft
            Rectangle { anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom; height: 1; color: diffStage.remote.cBorder }

            RowLayout {
                id: diffBannerRow
                anchors.fill: parent
                anchors.margins: 8
                spacing: 8
                Label {
                    text: diffStage.remote.statusBanner
                    color: diffStage.remote.statusError ? diffStage.remote.cDanger : diffStage.remote.cText
                    font.pixelSize: 12
                    wrapMode: Text.WordWrap
                    Layout.fillWidth: true
                }
                RemoteButton {
                    remote: diffStage.remote
                    text: "✕"
                    compact: true
                    onClicked: diffStage.remote.statusBanner = ""
                }
            }
        }

        // Not a Git Repo / Legacy Host State
        Item {
            visible: !diffStage.remote.gitIsRepo
            Layout.fillWidth: true
            Layout.fillHeight: true

            ColumnLayout {
                anchors.centerIn: parent
                width: Math.min(parent.width - 48, 440)
                spacing: 10
                Label {
                    Layout.alignment: Qt.AlignHCenter
                    text: diffStage.remote.gitUnsupported
                        ? qsTr("目标电脑版本暂不支持 Diff / Worktree")
                        : qsTr("Git Worktree 隔离与 Diff 审查")
                    color: diffStage.remote.cText
                    font.pixelSize: 15
                    font.bold: true
                }
                Label {
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.WordWrap
                    color: diffStage.remote.cMuted
                    font.pixelSize: 12
                    text: diffStage.remote.gitUnsupported
                        ? qsTr("请将目标电脑上的 MIPO HUB 更新至最新版本，即可远程查看代码 Diff 并管理隔离 Worktree。")
                        : qsTr("在左侧选择一个 Git 仓库作为项目目录，即可创建隔离 Worktree、审查远程代码 Diff 并一键合并。")
                }
                RemoteButton {
                    Layout.alignment: Qt.AlignHCenter
                    remote: diffStage.remote
                    text: qsTr("↻ 重新检测")
                    variant: "primary"
                    onClicked: diffStage.remote.refreshGitStatus(false)
                }
            }
        }

        // Main Git Worktree + Diff Workspace
        ColumnLayout {
            visible: diffStage.remote.gitIsRepo
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.margins: 10
            spacing: 10

            // Worktree List Card
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: Math.min(176, wtCol.implicitHeight + 18)
                radius: 10
                color: diffStage.remote.cPanel
                border.width: 1
                border.color: diffStage.remote.cBorder
                clip: true

                ScrollView {
                    anchors.fill: parent
                    anchors.margins: 9
                    clip: true
                    contentWidth: availableWidth

                    ColumnLayout {
                        id: wtCol
                        width: parent.width
                        spacing: 6

                        Label {
                            text: qsTr("并行 Worktree 工作区（点击切换当前任务目录）")
                            color: diffStage.remote.cMuted
                            font.pixelSize: 11
                            font.bold: true
                        }

                        Repeater {
                            model: diffStage.remote.gitWorktrees
                            delegate: Rectangle {
                                id: wtRow
                                required property var modelData
                                readonly property bool isCur: String(modelData.path || "") === String(diffStage.remote.gitRepoRoot || diffStage.remote.currentProjectDir)
                                Layout.fillWidth: true
                                implicitHeight: 40
                                radius: 8
                                color: isCur ? diffStage.remote.cAccentSoft : diffStage.remote.cCard
                                border.width: 1
                                border.color: isCur ? diffStage.remote.cAccent : diffStage.remote.cBorder

                                RowLayout {
                                    anchors.fill: parent
                                    anchors.leftMargin: 10
                                    anchors.rightMargin: 8
                                    spacing: 8

                                    ColumnLayout {
                                        Layout.fillWidth: true
                                        spacing: 1
                                        RowLayout {
                                            spacing: 6
                                            Label {
                                                text: (wtRow.modelData.isMain ? "🏠 " : "🌿 ") + String(wtRow.modelData.branch || wtRow.modelData.label || "")
                                                color: diffStage.remote.cText
                                                font.pixelSize: 12
                                                font.bold: true
                                            }
                                            RemoteBadge {
                                                remote: diffStage.remote
                                                visible: Number(wtRow.modelData.dirtyCount || 0) > 0
                                                text: String(wtRow.modelData.dirtyCount) + qsTr(" 项改动")
                                                tone: "warning"
                                            }
                                            RemoteBadge {
                                                remote: diffStage.remote
                                                visible: wtRow.isCur
                                                text: qsTr("当前目录")
                                                tone: "accent"
                                            }
                                        }
                                        Label {
                                            text: String(wtRow.modelData.path || "")
                                            color: diffStage.remote.cMuted
                                            font.family: diffStage.remote.monoFont
                                            font.pixelSize: 10
                                            elide: Text.ElideMiddle
                                            Layout.fillWidth: true
                                        }
                                    }

                                    RemoteButton {
                                        remote: diffStage.remote
                                        visible: !wtRow.isCur
                                        text: qsTr("切换")
                                        compact: true
                                        onClicked: {
                                            diffStage.remote.setProjectDir(String(wtRow.modelData.path || ""));
                                            diffStage.remote.refreshGitStatus(false);
                                        }
                                    }
                                    RemoteButton {
                                        remote: diffStage.remote
                                        visible: !wtRow.modelData.isMain
                                        text: qsTr("合并回主分支")
                                        variant: "success"
                                        compact: true
                                        onClicked: diffStage.remote.mergeRemoteWorktree(wtRow.modelData, false)
                                    }
                                    RemoteButton {
                                        remote: diffStage.remote
                                        visible: !wtRow.modelData.isMain
                                        text: qsTr("移除")
                                        variant: "danger"
                                        compact: true
                                        onClicked: diffStage.remote.removeRemoteWorktree(wtRow.modelData, false)
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // Changed Files Filter Strip
            Rectangle {
                Layout.fillWidth: true
                Layout.preferredHeight: 38
                radius: 8
                color: diffStage.remote.cPanelAlt
                border.width: 1
                border.color: diffStage.remote.cBorder

                ScrollView {
                    anchors.fill: parent
                    anchors.leftMargin: 8
                    anchors.rightMargin: 8
                    clip: true
                    ScrollBar.vertical.policy: ScrollBar.AlwaysOff

                    Row {
                        anchors.verticalCenter: parent.verticalCenter
                        spacing: 6

                        RemoteButton {
                            remote: diffStage.remote
                            text: qsTr("全部文件 (") + diffStage.remote.gitTotalChanged + ")"
                            compact: true
                            activeState: diffStage.remote.selectedDiffFile.length === 0
                            onClicked: diffStage.remote.refreshGitDiff("")
                        }

                        Repeater {
                            model: diffStage.remote.gitFiles
                            delegate: RemoteButton {
                                required property var modelData
                                remote: diffStage.remote
                                text: String(modelData.path || "") + " (+" + (modelData.additions || 0) + "/-" + (modelData.deletions || 0) + ")"
                                compact: true
                                activeState: diffStage.remote.selectedDiffFile === String(modelData.path || "")
                                onClicked: diffStage.remote.refreshGitDiff(String(modelData.path || ""))
                            }
                        }
                    }
                }
            }

            // Unified Syntax-Colored Diff Viewer
            Rectangle {
                Layout.fillWidth: true
                Layout.fillHeight: true
                radius: 10
                color: diffStage.remote.isDark ? "#050812" : "#0f172a"
                border.width: 1
                border.color: diffStage.remote.cBorder
                clip: true

                ListView {
                    id: diffList
                    anchors.fill: parent
                    anchors.margins: 8
                    visible: diffStage.remote.gitDiffLines.length > 0
                    clip: true
                    model: diffStage.remote.gitDiffLines
                    ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }

                    delegate: Rectangle {
                        id: dl
                        required property var modelData
                        readonly property string lineStr: String(modelData || "")
                        readonly property bool isMeta: lineStr.indexOf("diff --git") === 0 || lineStr.indexOf("+++") === 0 || lineStr.indexOf("---") === 0
                        readonly property bool isHunk: lineStr.indexOf("@@") === 0
                        readonly property bool isAdd: !isMeta && lineStr.indexOf("+") === 0
                        readonly property bool isDel: !isMeta && lineStr.indexOf("-") === 0
                        width: diffList.width
                        implicitHeight: Math.max(19, dlTxt.implicitHeight + 2)
                        color: isAdd
                            ? Qt.rgba(0.259, 0.769, 0.620, 0.16)
                            : (isDel ? Qt.rgba(0.910, 0.416, 0.490, 0.16)
                                : (isHunk ? Qt.rgba(0.408, 0.659, 1.0, 0.12) : "transparent"))

                        TextEdit {
                            id: dlTxt
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.leftMargin: 6
                            anchors.rightMargin: 6
                            anchors.verticalCenter: parent.verticalCenter
                            readOnly: true
                            selectByMouse: true
                            wrapMode: TextEdit.WrapAnywhere
                            text: dl.lineStr
                            font.family: diffStage.remote.monoFont
                            font.pixelSize: 12
                            font.bold: dl.isMeta
                            color: dl.isAdd
                                ? "#8af0cf"
                                : (dl.isDel ? "#ff9eab"
                                    : (dl.isHunk ? "#68a8ff"
                                        : (dl.isMeta ? "#f5c469" : "#cbd5e1")))
                        }
                    }
                }

                Label {
                    anchors.centerIn: parent
                    visible: diffStage.remote.gitDiffLines.length === 0
                    text: qsTr("当前工作区干净，暂无未提交的代码变更")
                    color: "#94a3b8"
                    font.pixelSize: 12
                }
            }
        }
    }
}
