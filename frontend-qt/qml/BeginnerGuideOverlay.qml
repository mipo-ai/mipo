import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import QtQuick.Effects

Item {
    id: guide

    property bool open: false
    property int stepIndex: 0
    property var targetRectProvider: null
    property bool allowAppMarket: true
    property var spotlightRect: ({ valid: false, x: 0, y: 0, width: 0, height: 0 })

    signal completed()
    signal skipped()
    signal actionRequested(string action)

    readonly property var steps: [
        {
            id: "welcome",
            targetKey: "",
            icon: "star",
            title: qsTr("欢迎使用 MIPO HUB"),
            description: qsTr("MIPO HUB 是你的本地加密 AI 记忆中枢与工具工作台。所有记忆、经验与技能默认加密保存在本机，无需登录即可直接开始使用。"),
            chips: [qsTr("本地加密优先"), qsTr("多 AI 共享记忆"), qsTr("无感自动更新")],
            actionKey: "",
            actionLabel: ""
        },
        {
            id: "launcher",
            targetKey: "launcher",
            icon: "layers",
            title: qsTr("模块导航与子应用入口"),
            description: qsTr("点击标题栏图标可快速切换 AI 记忆、自动化任务、Agent 管理、应用市场与技能市场；点击左上角「切换应用」可一键打开已安装的原生子应用。"),
            chips: [qsTr("AI 记忆图谱"), qsTr("自动化任务"), qsTr("原生子应用")],
            actionKey: "",
            actionLabel: ""
        },
        {
            id: "mcp",
            targetKey: "launcher",
            icon: "agent",
            title: qsTr("一键接入你的 AI 编程工具"),
            description: qsTr("进入「Agent 管理 → MCP 服务」可自动检测并一键配置 Cursor、Claude Code、Codex、Antigravity 等工具，让不同 AI 共用同一套项目记忆。"),
            chips: [qsTr("本地 MCP 免登录"), qsTr("自动检测本机工具")],
            actionKey: "open_mcp",
            actionLabel: qsTr("立即去接入 Agent")
        },
        {
            id: "search_ai",
            targetKey: "search_ai",
            icon: "search",
            title: qsTr("全局搜索与独立 AI 操作区"),
            description: qsTr("顶部搜索框可快速检索任意记忆、任务与经验；点击「AI 操作区」可实时查看 AI 执行进度，并随时暂停、继续或接管操作。"),
            chips: [qsTr("全文语义检索"), qsTr("AI 操作可视可控")],
            actionKey: "",
            actionLabel: ""
        },
        {
            id: "account",
            targetKey: "account",
            icon: "user",
            title: qsTr("云同步、安全与个性化设置"),
            description: qsTr("点击右上角头像可开启可选云同步、管理本地加密与授权，或进入「设置」调整主题、语言、AI 记忆保存目录与关闭行为。"),
            chips: [qsTr("多端可选云同步"), qsTr("本地密码锁")],
            actionKey: "open_sync",
            actionLabel: qsTr("查看云同步")
        },
        {
            id: "updates",
            targetKey: "bell",
            icon: "bell",
            title: qsTr("通知中心与静默自动更新"),
            description: qsTr("检测到新版本后会自动在后台下载，只要退出软件或无操作 10 分钟即自动重启更新；最小化状态下更新完成后也会保持最小化。"),
            chips: [qsTr("后台自动下载"), qsTr("空闲 / 退出自动更新"), qsTr("保持最小化")],
            actionKey: "",
            actionLabel: ""
        }
    ]

    readonly property var currentStep: {
        var idx = Math.max(0, Math.min(steps.length - 1, stepIndex));
        return steps[idx];
    }
    readonly property bool isFirstStep: stepIndex <= 0
    readonly property bool isLastStep: stepIndex >= (steps.length - 1)
    readonly property bool hasSpotlight: Boolean(spotlightRect && spotlightRect.valid === true && spotlightRect.width > 0 && spotlightRect.height > 0)
    readonly property real spotX: hasSpotlight ? Math.max(4, Number(spotlightRect.x) - 6) : 0
    readonly property real spotY: hasSpotlight ? Math.max(2, Number(spotlightRect.y) - 4) : 0
    readonly property real spotW: hasSpotlight ? Math.min(guide.width - spotX - 4, Number(spotlightRect.width) + 12) : 0
    readonly property real spotH: hasSpotlight ? Math.min(guide.height - spotY - 2, Number(spotlightRect.height) + 8) : 0

    function openGuide(startIndex) {
        stepIndex = Math.max(0, Math.min(steps.length - 1, Number(startIndex || 0)));
        open = true;
        refreshSpotlight();
        forceActiveFocus();
    }

    function nextStep() {
        if (isLastStep) {
            finishGuide();
            return;
        }
        stepIndex = stepIndex + 1;
        refreshSpotlight();
    }

    function prevStep() {
        if (stepIndex > 0) {
            stepIndex = stepIndex - 1;
            refreshSpotlight();
        }
    }

    function finishGuide() {
        if (!open) return;
        open = false;
        completed();
    }

    function skipGuide() {
        if (!open) return;
        open = false;
        skipped();
    }

    function refreshSpotlight() {
        var step = currentStep;
        if (!open || !step || !step.targetKey || typeof targetRectProvider !== "function") {
            spotlightRect = ({ valid: false, x: 0, y: 0, width: 0, height: 0 });
            return;
        }
        var r = targetRectProvider(String(step.targetKey), guide);
        if (r && r.valid === true && Number(r.width) > 0 && Number(r.height) > 0) {
            spotlightRect = r;
        } else {
            spotlightRect = ({ valid: false, x: 0, y: 0, width: 0, height: 0 });
        }
    }

    anchors.fill: parent
    z: 95
    visible: open || opacity > 0.01
    opacity: open ? 1.0 : 0.0
    focus: open

    onWidthChanged: if (open) refreshSpotlight()
    onHeightChanged: if (open) refreshSpotlight()
    onStepIndexChanged: if (open) refreshSpotlight()

    Behavior on opacity {
        enabled: !themeManager.reducedMotion
        NumberAnimation { duration: 180; easing.type: Easing.OutCubic }
    }

    Keys.onEscapePressed: guide.skipGuide()
    Keys.onRightPressed: guide.nextStep()
    Keys.onLeftPressed: guide.prevStep()
    Keys.onReturnPressed: guide.nextStep()
    Keys.onEnterPressed: guide.nextStep()

    // Full dimming backdrop when no spotlight target is active
    Rectangle {
        visible: !guide.hasSpotlight
        anchors.fill: parent
        color: Qt.rgba(0.03, 0.05, 0.10, themeManager.dark ? 0.66 : 0.44)
        MouseArea { anchors.fill: parent }
    }

    // 4-pane spotlight cutout when targeting a live top-bar control
    Item {
        visible: guide.hasSpotlight
        anchors.fill: parent
        readonly property color shadeColor: Qt.rgba(0.03, 0.05, 0.10, themeManager.dark ? 0.66 : 0.44)

        Rectangle {
            x: 0; y: 0
            width: parent.width; height: Math.max(0, guide.spotY)
            color: parent.shadeColor
            MouseArea { anchors.fill: parent }
        }
        Rectangle {
            x: 0; y: guide.spotY + guide.spotH
            width: parent.width; height: Math.max(0, parent.height - (guide.spotY + guide.spotH))
            color: parent.shadeColor
            MouseArea { anchors.fill: parent }
        }
        Rectangle {
            x: 0; y: guide.spotY
            width: Math.max(0, guide.spotX); height: guide.spotH
            color: parent.shadeColor
            MouseArea { anchors.fill: parent }
        }
        Rectangle {
            x: guide.spotX + guide.spotW; y: guide.spotY
            width: Math.max(0, parent.width - (guide.spotX + guide.spotW)); height: guide.spotH
            color: parent.shadeColor
            MouseArea { anchors.fill: parent }
        }

        // Glowing highlight ring around the spotlighted control
        Rectangle {
            objectName: "beginnerGuideSpotlightRing"
            x: guide.spotX
            y: guide.spotY
            width: guide.spotW
            height: guide.spotH
            radius: 10
            color: "transparent"
            border.width: 2
            border.color: themeManager.colors.accent
            Behavior on x { enabled: !themeManager.reducedMotion; NumberAnimation { duration: 180; easing.type: Easing.OutCubic } }
            Behavior on y { enabled: !themeManager.reducedMotion; NumberAnimation { duration: 180; easing.type: Easing.OutCubic } }
            Behavior on width { enabled: !themeManager.reducedMotion; NumberAnimation { duration: 180; easing.type: Easing.OutCubic } }
            Behavior on height { enabled: !themeManager.reducedMotion; NumberAnimation { duration: 180; easing.type: Easing.OutCubic } }
        }
    }

    // Floating guide card (anchored under spotlight or centered for welcome)
    Rectangle {
        id: guideCard
        objectName: "beginnerGuideCard"
        width: Math.min(448, Math.max(320, guide.width - 36))
        implicitHeight: cardCol.implicitHeight + 36
        height: implicitHeight
        radius: 18
        color: themeManager.colors.surfaceElevated
        border.width: 1
        border.color: themeManager.colors.accentBorder

        x: guide.hasSpotlight
            ? Math.max(18, Math.min(guide.width - width - 18, Math.round(guide.spotX + guide.spotW * 0.5 - width * 0.5)))
            : Math.round((guide.width - width) * 0.5)
        y: guide.hasSpotlight
            ? Math.min(guide.height - height - 20, Math.round(guide.spotY + guide.spotH + 16))
            : Math.round((guide.height - height) * 0.5)

        Behavior on x { enabled: !themeManager.reducedMotion; NumberAnimation { duration: 180; easing.type: Easing.OutCubic } }
        Behavior on y { enabled: !themeManager.reducedMotion; NumberAnimation { duration: 180; easing.type: Easing.OutCubic } }

        layer.enabled: true
        layer.effect: MultiEffect {
            shadowEnabled: true
            shadowColor: themeManager.colors.shadow
            shadowBlur: 0.65
            shadowVerticalOffset: 12
        }

        // Upward pointer caret aimed at the spotlighted target
        Rectangle {
            visible: guide.hasSpotlight
            width: 12
            height: 12
            rotation: 45
            radius: 2
            x: Math.max(22, Math.min(guideCard.width - 34, Math.round((guide.spotX + guide.spotW * 0.5) - guideCard.x - 6)))
            y: -6
            color: themeManager.colors.surfaceElevated
            border.width: 1
            border.color: themeManager.colors.accentBorder
        }
        Rectangle {
            visible: guide.hasSpotlight
            x: Math.max(18, Math.min(guideCard.width - 38, Math.round((guide.spotX + guide.spotW * 0.5) - guideCard.x - 9)))
            y: 0
            width: 18
            height: 8
            color: themeManager.colors.surfaceElevated
        }

        ColumnLayout {
            id: cardCol
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.margins: 18
            spacing: 14

            RowLayout {
                Layout.fillWidth: true
                spacing: 10

                Rectangle {
                    Layout.preferredWidth: 38
                    Layout.preferredHeight: 38
                    radius: 11
                    color: themeManager.colors.accentSurface
                    border.width: 1
                    border.color: themeManager.colors.accentBorder
                    Icon {
                        anchors.centerIn: parent
                        name: String(guide.currentStep.icon || "star")
                        size: 18
                        color: themeManager.colors.accent
                    }
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2
                    RowLayout {
                        spacing: 6
                        MipoBadge {
                            text: qsTr("新手指引")
                            tone: "accent"
                            compact: true
                        }
                        Label {
                            text: qsTr("第 %1 / %2 步").arg(guide.stepIndex + 1).arg(guide.steps.length)
                            color: themeManager.colors.muted
                            font.pixelSize: 11
                            font.weight: Font.Medium
                        }
                    }
                    Label {
                        objectName: "beginnerGuideStepTitle"
                        Layout.fillWidth: true
                        text: String(guide.currentStep.title || "")
                        color: themeManager.colors.text
                        font.pixelSize: 16
                        font.bold: true
                        wrapMode: Text.WordWrap
                    }
                }

                MipoButton {
                    objectName: "beginnerGuideCloseButton"
                    text: "×"
                    flat: true
                    implicitWidth: 28
                    implicitHeight: 28
                    leftPadding: 0
                    rightPadding: 0
                    topPadding: 0
                    bottomPadding: 0
                    cornerRadius: 7
                    onClicked: guide.skipGuide()
                }
            }

            Label {
                Layout.fillWidth: true
                text: String(guide.currentStep.description || "")
                color: themeManager.colors.textSecondary
                font.pixelSize: 13
                lineHeight: 1.5
                wrapMode: Text.WordWrap
            }

            Flow {
                visible: Boolean(guide.currentStep.chips && guide.currentStep.chips.length > 0)
                Layout.fillWidth: true
                spacing: 6
                Repeater {
                    model: guide.currentStep.chips || []
                    delegate: MipoBadge {
                        required property string modelData
                        text: modelData
                        tone: "neutral"
                        compact: true
                    }
                }
            }

            MipoButton {
                visible: Boolean(guide.currentStep.actionKey && guide.currentStep.actionLabel)
                Layout.fillWidth: true
                implicitHeight: 34
                iconName: String(guide.currentStep.icon || "star")
                text: String(guide.currentStep.actionLabel || "")
                onClicked: {
                    var act = String(guide.currentStep.actionKey || "");
                    guide.finishGuide();
                    if (act.length > 0) guide.actionRequested(act);
                }
            }

            Rectangle {
                Layout.fillWidth: true
                height: 1
                color: themeManager.colors.borderSubtle
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 8

                // Clickable step indicator dots
                Row {
                    spacing: 6
                    Repeater {
                        model: guide.steps.length
                        delegate: Rectangle {
                            required property int index
                            width: index === guide.stepIndex ? 18 : 7
                            height: 7
                            radius: 4
                            color: index === guide.stepIndex
                                ? themeManager.colors.accent
                                : (index < guide.stepIndex ? themeManager.colors.accentBorder : themeManager.colors.borderStrong)
                            Behavior on width { enabled: !themeManager.reducedMotion; NumberAnimation { duration: 160; easing.type: Easing.OutCubic } }
                            MouseArea {
                                anchors.fill: parent
                                anchors.margins: -4
                                cursorShape: Qt.PointingHandCursor
                                onClicked: {
                                    guide.stepIndex = index;
                                    guide.refreshSpotlight();
                                }
                            }
                        }
                    }
                }

                Item { Layout.fillWidth: true }

                MipoButton {
                    objectName: "beginnerGuideSkipButton"
                    visible: !guide.isLastStep
                    flat: true
                    implicitHeight: 32
                    text: qsTr("跳过")
                    onClicked: guide.skipGuide()
                }

                MipoButton {
                    objectName: "beginnerGuidePrevButton"
                    visible: !guide.isFirstStep
                    implicitHeight: 32
                    text: qsTr("上一步")
                    onClicked: guide.prevStep()
                }

                MipoButton {
                    objectName: "beginnerGuideNextButton"
                    variant: "primary"
                    implicitHeight: 32
                    text: guide.isLastStep ? qsTr("开始使用") : qsTr("下一步")
                    onClicked: guide.nextStep()
                }
            }
        }
    }
}
