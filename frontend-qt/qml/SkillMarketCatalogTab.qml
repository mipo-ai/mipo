import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8

ColumnLayout {
    id: root
    required property var page

    spacing: 14

    RowLayout {
        Layout.fillWidth: true
        spacing: 8
        MipoButton {
            objectName: "practicalSkillsFilter"
            implicitHeight: 30
            cornerRadius: 15
            text: root.page.tr("skills.practical", "实用任务") + " (" + root.page.practicalCount() + ")"
            highlighted: root.page.practicalOnly
            onClicked: root.page.practicalOnly = true
        }
        MipoButton {
            objectName: "allSkillsFilter"
            implicitHeight: 30
            cornerRadius: 15
            text: root.page.tr("skills.allCatalog", "全部目录") + " (" + root.page.catalogSkills.length + ")"
            highlighted: !root.page.practicalOnly
            onClicked: root.page.practicalOnly = false
        }
        Item { Layout.fillWidth: true }
    }

    // Category Filter Row
    RowLayout {
        Layout.fillWidth: true
        spacing: 10

        Flow {
            Layout.fillWidth: true
            spacing: 8

            Repeater {
                model: root.page.skillCategories
                delegate: MipoButton {
                    id: catBtn
                    required property var modelData
                    readonly property int catCount: root.page.categoryCount(catBtn.modelData.id)
                    text: catBtn.catCount > 0 ? (catBtn.modelData.label + " (" + catBtn.catCount + ")") : catBtn.modelData.label
                    highlighted: root.page.activeCategory === catBtn.modelData.id
                    implicitHeight: 30
                    cornerRadius: 15
                    onClicked: root.page.activeCategory = catBtn.modelData.id
                }
            }
        }

        Label {
            text: qsTr("当前显示 ") + root.page.filteredSkills().length + " / " + root.page.catalogSkills.length + qsTr(" 项")
            color: themeManager.colors.muted
            font.pixelSize: 12
        }
    }

    // Compact Assembler Quick-Bar
    MipoCard {
        visible: root.page.selectedIds.length > 0
        Layout.fillWidth: true
        Layout.preferredHeight: Math.max(46, quickBarRow.implicitHeight + 16)
        elevated: true
        accentBordered: true

        RowLayout {
            id: quickBarRow
            anchors.fill: parent
            anchors.leftMargin: 14
            anchors.rightMargin: 12
            spacing: 10

            Icon { name: "layers"; size: 16; color: themeManager.colors.accent }
            MipoBadge { text: qsTr("已选 ") + root.page.selectedIds.length + qsTr(" 项技能待组装"); tone: "accent"; compact: true }
            Label {
                Layout.fillWidth: true
                elide: Text.ElideRight
                color: themeManager.colors.textSecondary
                font.pixelSize: 12
                text: root.page.selectedSummaryText()
            }
            MipoButton { implicitHeight: 30; flat: true; text: qsTr("清空"); onClicked: root.page.clearSelection() }
            MipoButton { implicitHeight: 30; variant: "primary"; text: qsTr("前往技能组装台"); onClicked: root.page.activeTab = 3 }
        }
    }

    // Cloud Extended Skill Search Panel
    MipoCard {
        Layout.fillWidth: true
        implicitHeight: ghSearchCol.implicitHeight + 28
        elevated: true
        accentBordered: root.page.githubSkills.length > 0

        ColumnLayout {
            id: ghSearchCol
            anchors.fill: parent
            anchors.margins: 14
            spacing: 10

            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                Icon { name: "search"; size: 16; color: themeManager.colors.accent }
                Label {
                    text: qsTr("云端扩展技能实时搜索")
                    color: themeManager.colors.text
                    font.pixelSize: 14
                    font.bold: true
                }
                MipoBadge {
                    visible: root.page.githubSkills.length > 0
                    text: qsTr("找到 ") + root.page.githubSkills.length + qsTr(" 项") + (root.page.githubCached ? qsTr("（缓存）") : "")
                    tone: "accent"
                    compact: true
                }
                Item { Layout.fillWidth: true }
                MipoButton {
                    visible: root.page.githubSkills.length > 0 || root.page.githubError.length > 0
                    implicitHeight: 26
                    flat: true
                    text: qsTr("清空结果")
                    onClicked: root.page.clearGithubSearch()
                }
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                MipoTextField {
                    id: ghQueryField
                    Layout.fillWidth: true
                    implicitHeight: 34
                    iconName: "search"
                    clearable: true
                    text: root.page.githubQueryDraft
                    placeholderText: qsTr("输入关键词搜索云端技能（如 claude-code、mcp、playwright、rust）…")
                    onTextEdited: root.page.githubQueryDraft = text
                    onCleared: root.page.githubQueryDraft = ""
                    onAccepted: root.page.searchGithubSkills(text)
                }
                MipoButton {
                    implicitHeight: 34
                    variant: "primary"
                    enabled: !root.page.githubSearching && ghQueryField.text.trim().length > 0
                    text: root.page.githubSearching ? qsTr("搜索中…") : qsTr("搜索技能")
                    onClicked: root.page.searchGithubSkills(ghQueryField.text)
                }
            }

            Flow {
                Layout.fillWidth: true
                spacing: 6
                Repeater {
                    model: ["claude-code", "mcp server", "playwright", "rust", "cursor rules", "python"]
                    delegate: MipoButton {
                        required property string modelData
                        implicitHeight: 24
                        leftPadding: 8; rightPadding: 8; topPadding: 2; bottomPadding: 2
                        font.pixelSize: 11
                        cornerRadius: 7
                        text: modelData
                        onClicked: {
                            ghQueryField.text = modelData;
                            root.page.searchGithubSkills(modelData);
                        }
                    }
                }
            }

            Label {
                visible: root.page.githubError.length > 0
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                text: root.page.githubError
                color: themeManager.colors.danger
                font.pixelSize: 12
            }

            Label {
                visible: !root.page.githubSearching && root.page.githubLastQuery.length > 0
                    && root.page.githubError.length === 0 && root.page.githubSkills.length === 0
                Layout.fillWidth: true
                text: qsTr("暂未找到与「") + root.page.githubLastQuery + qsTr("」匹配的云端技能，请尝试更通用的英文关键词。")
                color: themeManager.colors.muted
                font.pixelSize: 12
            }

            ColumnLayout {
                visible: root.page.githubSkills.length > 0
                Layout.fillWidth: true
                spacing: 8

                Repeater {
                    model: root.page.githubSkills
                    delegate: Rectangle {
                        id: ghRowCard
                        required property var modelData
                        readonly property bool savedInLibrary: root.page.isSkillInstalled(modelData.slug)
                        Layout.fillWidth: true
                        implicitHeight: ghItemRow.implicitHeight + 20
                        radius: 10
                        color: themeManager.colors.surfaceMuted
                        border.color: themeManager.colors.borderSubtle

                        RowLayout {
                            id: ghItemRow
                            anchors.left: parent.left; anchors.right: parent.right; anchors.verticalCenter: parent.verticalCenter
                            anchors.leftMargin: 12; anchors.rightMargin: 12
                            spacing: 10

                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 4
                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: 6
                                    Label { text: String(ghRowCard.modelData.repo || ghRowCard.modelData.name || ""); color: themeManager.colors.text; font.pixelSize: 13; font.bold: true }
                                    MipoBadge { text: "★ " + String(ghRowCard.modelData.starsFormatted || "0"); tone: "accent"; compact: true }
                                    MipoBadge { visible: ghRowCard.savedInLibrary; text: qsTr("已在技能库"); tone: "success"; dot: true; compact: true }
                                    Item { Layout.fillWidth: true }
                                }
                                Label {
                                    Layout.fillWidth: true
                                    wrapMode: Text.WordWrap
                                    color: themeManager.colors.muted
                                    font.pixelSize: 12
                                    text: String(ghRowCard.modelData.summary || ghRowCard.modelData.description || "")
                                }
                                Flow {
                                    Layout.fillWidth: true
                                    spacing: 4
                                    Repeater {
                                        model: root.page.toList(ghRowCard.modelData.tags).slice(0, 6)
                                        delegate: MipoBadge { required property var modelData; text: String(modelData); tone: "neutral"; compact: true }
                                    }
                                }
                            }

                            RowLayout {
                                spacing: 6
                                MipoButton { implicitHeight: 28; text: qsTr("预览"); onClicked: root.page.openSkillPreview(ghRowCard.modelData) }
                                MipoButton {
                                    implicitHeight: 28
                                    variant: "primary"
                                    text: ghRowCard.savedInLibrary ? qsTr("更新安装") : qsTr("一键安装")
                                    onClicked: root.page.installSingleSkill(ghRowCard.modelData)
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // Section Title Row
    RowLayout {
        Layout.fillWidth: true
        spacing: 8
        Label { text: root.page.tr("skills.catalogTitle", "精选技能"); color: themeManager.colors.text; font.pixelSize: 17; font.bold: true }
        MipoBadge { text: root.page.filteredSkills().length + " / " + root.page.catalogSkills.length + qsTr(" 项"); tone: "neutral"; compact: true }
        Label {
            Layout.fillWidth: true
            elide: Text.ElideRight
            color: themeManager.colors.muted
            font.pixelSize: 12
            text: root.page.tr("skills.sourceNote", "流程由 MIPO 整理校验，星标代表社区热度。")
        }
    }

    Item {
        visible: root.page.loading && root.page.catalogSkills.length === 0
        Layout.fillWidth: true
        Layout.preferredHeight: 240

        MipoLoadingOverlay {
            anchors.fill: parent
            active: root.page.loading && root.page.catalogSkills.length === 0
            compact: true
            orbSize: 118
            title: root.page.tr("skills.loading", "正在加载精选技能…")
            subtitle: root.page.tr("skills.loadingDetail", "正在整理实用任务与参考流程")
        }
    }

    MipoCard {
        visible: !root.page.loading && (root.page.loadError.length > 0 || root.page.filteredSkills().length === 0)
        Layout.fillWidth: true
        Layout.preferredHeight: 120
        elevated: true

        ColumnLayout {
            anchors.centerIn: parent
            spacing: 8
            Label {
                Layout.alignment: Qt.AlignHCenter
                text: root.page.loadError.length > 0 ? root.page.loadError : qsTr("当前筛选条件下暂无匹配的技能")
                color: themeManager.colors.text
                font.bold: true
            }
            MipoButton {
                visible: root.page.searchQuery.trim().length > 0
                Layout.alignment: Qt.AlignHCenter
                text: qsTr("清除搜索词")
                onClicked: root.page.searchCleared()
            }
        }
    }

    // Elevated Skill Bento Grid
    GridLayout {
        visible: root.page.filteredSkills().length > 0
        Layout.fillWidth: true
        columns: root.width >= 860 ? 2 : 1
        columnSpacing: 12
        rowSpacing: 12

        Repeater {
            model: root.page.filteredSkills()
            delegate: MipoCard {
                id: skillCard
                required property var modelData
                readonly property bool mipoCurated: root.page.isMipoCurated(modelData)
                readonly property bool picked: root.page.isSelected(modelData.id)
                readonly property bool savedInLibrary: root.page.isSkillInstalled(modelData.slug)
                readonly property color catTint: root.page.categoryColor(modelData.category)
                readonly property int displayRank: root.page.activeCategory === "all"
                    ? Number(modelData.rank || 0)
                    : Number(modelData.categoryRank || modelData.rank || 0)
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.preferredWidth: 1
                implicitHeight: skillCardCol.implicitHeight + 28
                elevated: true
                hovered: skillCardMouse.containsMouse
                accentBordered: picked

                MouseArea {
                    id: skillCardMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: root.page.openSkillPreview(skillCard.modelData)
                }

                ColumnLayout {
                    id: skillCardCol
                    anchors.fill: parent
                    anchors.margins: 14
                    spacing: 10

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 12

                        Rectangle {
                            Layout.preferredWidth: 38; Layout.preferredHeight: 38; radius: 10
                            color: Qt.alpha(skillCard.catTint, themeManager.dark ? 0.22 : 0.12)
                            border.width: 1
                            border.color: Qt.alpha(skillCard.catTint, themeManager.dark ? 0.52 : 0.34)
                            Label { anchors.centerIn: parent; text: skillCard.mipoCurated ? "M" : "#" + skillCard.displayRank; color: skillCard.catTint; font.pixelSize: 13; font.bold: true }
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 4
                            Flow {
                                Layout.fillWidth: true
                                spacing: 6
                                Label { text: modelData.name; color: themeManager.colors.text; font.pixelSize: 14; font.bold: true; height: 20; verticalAlignment: Text.AlignVCenter }
                                MipoBadge { visible: !skillCard.mipoCurated; text: "★ " + modelData.starsFormatted; tone: "accent"; compact: true }
                                MipoBadge { text: root.page.categoryMetaById(modelData.category).label; tone: "custom"; customColor: skillCard.catTint; compact: true }
                                MipoBadge { visible: skillCard.savedInLibrary; text: qsTr("已在技能库"); tone: "success"; dot: true; compact: true }
                                MipoBadge { visible: skillCard.picked; text: qsTr("已选组装"); tone: "accent"; dot: true; compact: true }
                            }
                        }
                    }

                    Label {
                        Layout.fillWidth: true
                        wrapMode: Text.WordWrap
                        maximumLineCount: 2
                        elide: Text.ElideRight
                        color: themeManager.colors.muted
                        font.pixelSize: 12
                        text: modelData.summary || modelData.description
                    }

                    Flow {
                        Layout.fillWidth: true
                        spacing: 5
                        Repeater {
                            model: root.page.toList(skillCard.modelData.tags).filter(function(tag) { return tag !== "mipo-curated" && tag !== "practical"; }).slice(0, 4)
                            delegate: MipoBadge { required property var modelData; text: String(modelData); tone: "neutral"; compact: true }
                        }
                    }

                    Item { Layout.fillHeight: true }

                    Rectangle {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 1
                        color: themeManager.colors.borderSubtle
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        Label {
                            Layout.fillWidth: true
                            text: skillCard.mipoCurated ? root.page.tr("skills.mipoCurated", "MIPO 整理") : (modelData.author || "")
                            color: themeManager.colors.faint
                            font.pixelSize: 11
                            elide: Text.ElideRight
                        }
                        MipoButton { flat: true; implicitHeight: 28; cornerRadius: 8; text: qsTr("预览"); onClicked: root.page.openSkillPreview(skillCard.modelData) }
                        MipoButton {
                            implicitHeight: 28
                            cornerRadius: 8
                            iconName: skillCard.picked ? "checkbox" : "plus"
                            highlighted: skillCard.picked
                            text: skillCard.picked ? qsTr("已选组装 ✓") : qsTr("加入组装")
                            onClicked: root.page.toggleSelection(skillCard.modelData.id)
                        }
                        MipoButton {
                            implicitHeight: 28
                            cornerRadius: 8
                            variant: "primary"
                            text: skillCard.savedInLibrary ? qsTr("更新安装") : qsTr("一键安装")
                            onClicked: root.page.installSingleSkill(skillCard.modelData)
                        }
                    }
                }
            }
        }
    }
}
