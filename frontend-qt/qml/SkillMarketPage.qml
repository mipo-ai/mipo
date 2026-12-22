import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "LocaleStrings.js" as Strings

Item {
    id: page

    property bool adminMode: false
    property bool signedIn: false
    property bool busy: false
    property string errorText: ""
    property string username: ""
    readonly property bool floatingMode: themeManager.usesLeftRail
    property var catalog: localeManager.catalog
    function tr(key, fallback) { return Strings.text(page.catalog, key, fallback); }
    property string searchQuery: ""
    property var installedSkills: []
    property int skillsTotal: 0
    property int skillsPage: 0
    property bool skillsLoading: false
    property var skillDetail: null
    property bool skillDetailLoading: false
    property var localInstalledSkills: []
    property var storeSkills: []
    property var hostResults: ({})
    property string lastHostMethod: ""
    property var catalogSkills: []
    property var builtinAppSkills: []
    property var marketplaceApps: []
    property bool marketplaceCatalogLoaded: false
    property int appVisibilityRevision: 0
    property bool loading: false
    property bool loaded: false
    property bool catalogOffline: false
    property bool catalogCached: false
    property bool catalogStale: false
    property bool refreshingStars: false
    property string refreshNote: ""
    property string loadError: ""
    property string activeCategory: "all"
    property string activeBuiltinAppFilter: "all"
    property int activeTab: 0 // 0: 已安装技能, 1: 精选技能, 2: 应用自带, 3: 技能组装台, 4: 我的技能库
    property var catalogCategories: []
    property bool practicalOnly: true
    readonly property var skillCategories: {
        var palette = {
            engineering: ["#059669", "#34D399"], design: ["#DB2777", "#F472B6"],
            productivity: ["#2563EB", "#60A5FA"], office: ["#D97706", "#FBBF24"],
            architecture: ["#7C3AED", "#A78BFA"], devops: ["#0284C7", "#38BDF8"],
            data_ai: ["#9333EA", "#C084FC"], security_qa: ["#DC2626", "#F87171"]
        };
        var result = [{id: "all", label: page.tr("skills.category.all", "全部分类"), color: "", darkColor: ""}];
        page.toList(catalogCategories).forEach(function(category) {
            var colors = palette[category.id] || ["#64748B", "#94A3B8"];
            result.push({id: category.id, label: page.tr("skills.category." + category.id, category.label || category.id), color: colors[0], darkColor: colors[1]});
        });
        return result;
    }
    property var selectedIds: []
    property var previewSkill: null
    property var assembledResult: null
    property string pendingAssembleAction: "" // "" | "preview" | "save" | "export"
    property string pendingExportParent: ""
    property string assembleNameDraft: "custom-skill-pack"
    property string assembleDescDraft: ""
    property string assembleCustomDraft: ""
    property string notice: ""
    property var githubSkills: []
    property string githubQueryDraft: ""
    property string githubLastQuery: ""
    property bool githubSearching: false
    property string githubError: ""
    property bool githubCached: false
    property int githubTotalCount: 0

    signal routeRequested(string route)
    signal hostRequested(string method, var payload)
    signal toolRequested(string tool, var payload)
    signal searchCleared()
    signal operationCompleted(string message)
    signal bindEmailRequested(string reason)
    signal skillSelected(var skill)
    signal skillPrefetchRequested(var skill)
    signal skillEditorRequested(var skill)
    signal skillsPageRequested(int page)
    signal skillsRefreshRequested()

    function toList(value) {
        if (!value || typeof value !== "object" || typeof value.length !== "number") return [];
        var out = [];
        for (var i = 0; i < value.length; i++) out.push(value[i]);
        return out;
    }

    function categoryMetaById(catId) {
        var key = String(catId || "").trim().toLowerCase();
        for (var i = 0; i < skillCategories.length; i++) {
            if (skillCategories[i].id === key) return skillCategories[i];
        }
        return {id: key, label: catId || qsTr("其他分类"), color: "#64748B", darkColor: "#94A3B8"};
    }

    function categoryColor(catId) {
        var meta = categoryMetaById(catId);
        var picked = themeManager.dark ? meta.darkColor : meta.color;
        return picked && picked.length > 0 ? picked : themeManager.colors.accent;
    }

    function clearSelection() { selectedIds = []; }
    function selectedSummaryText() { return selectedSkillObjects().map(function(s) { return s.name; }).join(" · "); }

    function openSkillPreview(skillObj) {
        previewSkill = skillObj;
        skillDialogs.openPreview();
    }
    function openExportFolderPicker() {
        skillDialogs.openExportPicker();
    }

    function loadCatalog(refreshStars) {
        loading = true;
        refreshingStars = refreshStars === true;
        loadError = "";
        hostRequested("skills.market.list", {refresh_stars: refreshStars === true, category: activeCategory});
    }

    function searchGithubSkills(rawQuery) {
        var q = String(rawQuery !== undefined ? rawQuery : githubQueryDraft).trim();
        if (q.length === 0) {
            githubError = qsTr("请输入要搜索的技能关键词");
            return;
        }
        githubQueryDraft = q;
        githubLastQuery = q;
        githubSearching = true;
        githubError = "";
        hostRequested("skills.market.github_search", {query: q, limit: 15});
    }

    function clearGithubSearch() {
        githubSkills = [];
        githubQueryDraft = "";
        githubLastQuery = "";
        githubError = "";
        githubSearching = false;
        githubCached = false;
        githubTotalCount = 0;
    }

    function isMipoCurated(skill) { return toList(skill.tags).indexOf("mipo-curated") >= 0; }
    function practicalCount() { return toList(catalogSkills).filter(isMipoCurated).length; }
    function categoryCount(catId) {
        var list = toList(catalogSkills).filter(function(skill) { return !page.practicalOnly || page.isMipoCurated(skill); });
        if (catId === "all") return list.length;
        var count = 0;
        for (var i = 0; i < list.length; i++) if (list[i] && String(list[i].category || "") === catId) count++;
        return count;
    }

    function handleHostFailure(method, message) {
        if (method === "skills.market.list") {
            loading = false;
            refreshingStars = false;
            loaded = true;
            if (catalogSkills.length === 0) loadError = String(message || qsTr("加载技能市场失败"));
            else notice = String(message || qsTr("刷新星标失败"));
        } else if (method === "skills.market.assemble") {
            pendingAssembleAction = "";
            pendingExportParent = "";
            notice = String(message || qsTr("技能组装失败"));
            operationCompleted(notice);
        } else if (method === "skills.market.github_search") {
            githubSearching = false;
            githubError = String(message || qsTr("搜索云端技能失败"));
            notice = githubError;
        }
    }

    function consumeHostResult() {
        var mktRes = hostResults && hostResults["apps.marketplace.catalog"];
        if (mktRes && typeof mktRes === "object") {
            marketplaceApps = toList(mktRes.apps);
            marketplaceCatalogLoaded = true;
            if (activeBuiltinAppFilter !== "all" && !hasBuiltinFilterOption(activeBuiltinAppFilter)) {
                activeBuiltinAppFilter = "all";
            }
        }
        if (lastHostMethod === "skills.market.list") {
            var res = hostResults[lastHostMethod] || {};
            catalogCategories = toList(res.categories);
            catalogSkills = toList(res.skills);
            catalogOffline = res.offline === true;
            catalogCached = res.cached === true;
            catalogStale = res.stale === true;
            loaded = true;
            loading = false;
            refreshingStars = false;
            loadError = "";
            refreshNote = String(res.refreshNote || "");
            if (refreshNote.length > 0) {
                notice = refreshNote;
                operationCompleted(refreshNote);
            }
        } else if (lastHostMethod === "skills.market.github_search") {
            var gh = hostResults[lastHostMethod] || {};
            githubSearching = false;
            githubError = "";
            githubSkills = toList(gh.skills);
            githubCached = gh.cached === true;
            githubTotalCount = Number(gh.totalCount || githubSkills.length);
            notice = qsTr("找到 ") + githubSkills.length + qsTr(" 个相关云端技能");
        } else if (lastHostMethod === "skills.market.assemble") {
            var assembled = hostResults[lastHostMethod] || {};
            if (!assembled || assembled.ok !== true) return;
            assembledResult = assembled;
            var act = pendingAssembleAction;
            var exportParent = pendingExportParent;
            pendingAssembleAction = "";
            pendingExportParent = "";
            if (act === "save") {
                if (appRegistry && typeof appRegistry.installLocalSkill === "function") {
                    appRegistry.installLocalSkill({
                        slug: assembled.name,
                        name: assembled.name,
                        description: assembled.description,
                        triggers: toList(assembled.triggers),
                        body: assembled.body,
                        status: "verified",
                        origin: "local",
                        source_agent: "mipo"
                    });
                    refreshLocalInstalledSkills();
                }
                toolRequested("center.skill_save", {
                    name: assembled.name,
                    description: assembled.description,
                    triggers: toList(assembled.triggers),
                    body: assembled.body,
                    scope: "global",
                    status: "verified"
                });
                notice = qsTr("已组装并安装到本地技能库：") + assembled.name;
                operationCompleted(notice);
            } else if (act === "export" && exportParent.length > 0) {
                hostRequested("memory.skill.write", {
                    parent: exportParent,
                    skill: {
                        name: assembled.name,
                        description: assembled.description,
                        triggers: toList(assembled.triggers),
                        body: assembled.body
                    }
                });
                notice = qsTr("正在导出组装后的 SKILL.md…");
            } else {
                skillDialogs.openAssembledPreview();
            }
        }
    }

    property string currentSkillsRoot: ""
    property string defaultSkillsRoot: ""
    property double lastLocalScanMs: 0
    property double lastBuiltinScanMs: 0

    function refreshLocalInstalledSkills(force) {
        var nowMs = Date.now();
        if (force !== true && localInstalledSkills.length > 0 && (nowMs - lastLocalScanMs) < 10000) return;
        lastLocalScanMs = nowMs;
        if (appRegistry && typeof appRegistry.skillsRootPath === "function") {
            currentSkillsRoot = String(appRegistry.skillsRootPath() || "");
        }
        if (appRegistry && typeof appRegistry.defaultSkillsRootPath === "function") {
            defaultSkillsRoot = String(appRegistry.defaultSkillsRootPath() || currentSkillsRoot);
        }
        if (appRegistry && typeof appRegistry.listInstalledLocalSkills === "function") {
            localInstalledSkills = toList(appRegistry.listInstalledLocalSkills());
        } else {
            localInstalledSkills = [];
        }
    }

    function changeDefaultSkillsRoot(dirPath) {
        if (!appRegistry || typeof appRegistry.setSkillsRootPath !== "function") return;
        var res = appRegistry.setSkillsRootPath(String(dirPath || ""));
        refreshLocalInstalledSkills(true);
        notice = (res && res.ok)
            ? (res.isCustom ? (qsTr("技能默认保存目录已设为：") + String(res.path || "")) : qsTr("已恢复技能默认保存目录"))
            : String((res && res.message) || qsTr("设置技能保存目录失败"));
        operationCompleted(notice);
    }

    function openSkillsRootDirectory(dirPath) {
        if (!appRegistry || typeof appRegistry.revealLocalDirectory !== "function") return;
        var res = appRegistry.revealLocalDirectory(String(dirPath || currentSkillsRoot || defaultSkillsRoot || ""));
        if (res && res.ok === false && res.message) {
            notice = String(res.message);
            operationCompleted(notice);
        }
    }

    function effectiveInstalledSkills() {
        // Installed skills always read directly from local disk when supported.
        if (appRegistry && typeof appRegistry.listInstalledLocalSkills === "function") {
            return toList(page.localInstalledSkills);
        }
        return toList(page.installedSkills);
    }

    function isSkillInstalled(slug) {
        var list = effectiveInstalledSkills();
        var target = String(slug || "").toLowerCase();
        for (var i = 0; i < list.length; i++) {
            var item = list[i];
            if (item && (String(item.slug || "").toLowerCase() === target || String(item.name || "").toLowerCase() === target)) return true;
        }
        return false;
    }

    function uninstallInstalledSkill(skillObj) {
        if (!skillObj) return;
        var slug = String(skillObj.slug || skillObj.name || "");
        if (!slug) return;
        if (appRegistry && typeof appRegistry.uninstallLocalSkill === "function") {
            var res = appRegistry.uninstallLocalSkill(slug, String(skillObj.localPath || ""));
            refreshLocalInstalledSkills();
            if (res && res.ok === false && res.message) {
                notice = String(res.message);
                operationCompleted(notice);
                return;
            }
        }
        page.toolRequested("center.skill_delete", {name: slug});
        notice = qsTr("已从本地卸载技能「") + String(skillObj.name || slug) + "」";
        operationCompleted(notice);
    }

    function filteredSkills() {
        var q = String(page.searchQuery || "").trim().toLowerCase();
        return toList(catalogSkills).filter(function(item) {
            if (!item) return false;
            if (page.practicalOnly && !page.isMipoCurated(item)) return false;
            if (activeCategory !== "all" && String(item.category || "") !== activeCategory) return false;
            if (!q) return true;
            var blob = [
                item.name, item.repo, item.author, item.summary, item.description,
                toList(item.tags).join(" "), toList(item.triggers).join(" ")
            ].join(" ").toLowerCase();
            return blob.indexOf(q) >= 0;
        });
    }

    function isSelected(skillId) { return toList(selectedIds).indexOf(skillId) >= 0; }

    function toggleSelection(skillId) {
        var next = toList(selectedIds);
        var idx = next.indexOf(skillId);
        if (idx >= 0) next.splice(idx, 1);
        else next.push(skillId);
        selectedIds = next;
    }

    function moveSelection(idx, delta) {
        var next = toList(selectedIds);
        var target = idx + delta;
        if (idx < 0 || target < 0 || target >= next.length) return;
        var item = next.splice(idx, 1)[0];
        next.splice(target, 0, item);
        selectedIds = next;
    }

    function findCatalogById(skillId) {
        var list = toList(catalogSkills);
        for (var i = 0; i < list.length; i++) if (list[i] && list[i].id === skillId) return list[i];
        return null;
    }

    function selectedSkillObjects() {
        var out = [], ids = toList(selectedIds);
        for (var i = 0; i < ids.length; i++) {
            var obj = findCatalogById(ids[i]);
            if (obj) out.push(obj);
        }
        return out;
    }

    function installSingleSkill(item) {
        if (!item) return;
        refreshLocalInstalledSkills();
        skillDialogs.openInstallDirDialog(item);
    }

    function confirmInstallSingleSkill(item, targetDir, saveAsDefault) {
        if (!item) return;
        var chosenDir = String(targetDir || "").trim();
        if (saveAsDefault === true && chosenDir.length > 0 && appRegistry && typeof appRegistry.setSkillsRootPath === "function") {
            appRegistry.setSkillsRootPath(chosenDir);
        }
        var savedPath = "";
        if (appRegistry && typeof appRegistry.installLocalSkill === "function") {
            var localRes = appRegistry.installLocalSkill({
                slug: item.slug || item.id || item.name,
                name: item.slug || item.name || item.id,
                description: item.description || item.summary || "",
                triggers: toList(item.triggers),
                body: item.body || "",
                status: "verified",
                origin: item.isCloudStoreSkill === true ? "store" : (item.isBuiltinApp === true ? "local" : "store"),
                source_agent: "mipo",
                targetDir: chosenDir
            });
            if (localRes && localRes.ok === false) {
                notice = String(localRes.message || qsTr("安装本地技能失败"));
                operationCompleted(notice);
                return;
            }
            if (localRes && localRes.path) savedPath = String(localRes.path);
            refreshLocalInstalledSkills();
        }
        if (item.isCloudStoreSkill === true && item.storeId) {
            page.toolRequested("center.store_install", {id: String(item.storeId)});
            notice = qsTr("已安装系统技能「") + String(item.slug || item.name) + "」" + (savedPath ? (" → " + savedPath) : qsTr("到本地技能库"));
            operationCompleted(notice);
            return;
        }
        page.toolRequested("center.skill_save", {
            name: item.slug || item.id,
            description: item.description || item.summary,
            triggers: toList(item.triggers),
            body: item.body || "",
            scope: "global",
            status: "verified"
        });
        notice = savedPath
            ? (qsTr("已保存技能「") + String(item.slug || item.name) + qsTr("」至 ") + savedPath)
            : tr("skills.installRequested", "已安装技能到本地：%1").replace("%1", item.slug || item.name);
        operationCompleted(notice);
    }

    function runAssemble(action, exportDir) {
        var ids = toList(selectedIds);
        if (ids.length === 0) {
            notice = qsTr("请先从左侧选择至少 1 个开源技能");
            operationCompleted(notice);
            return;
        }
        pendingAssembleAction = action;
        pendingExportParent = exportDir || "";
        hostRequested("skills.market.assemble", {
            name: assembleNameDraft.trim() || "custom-skill-pack",
            description: assembleDescDraft.trim(),
            selected_ids: ids,
            custom_instructions: assembleCustomDraft.trim(),
            scope: "global"
        });
    }

    function refreshPage(refreshStars) {
        refreshLocalInstalledSkills();
        refreshBuiltinAppSkills();
        loadCatalog(refreshStars === true);
        if (typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasOfficialMarket) {
            hostRequested("apps.marketplace.catalog", {});
        }
    }

    function filteredInstalledSkills() {
        var q = String(page.searchQuery || "").trim().toLowerCase();
        return effectiveInstalledSkills().filter(function(item) {
            if (!item) return false;
            if (!q) return true;
            var blob = [
                item.name, item.slug, item.description, item.source_agent, item.status, item.origin,
                toList(item.triggers).join(" ")
            ].join(" ").toLowerCase();
            return blob.indexOf(q) >= 0;
        });
    }

    function skillOriginLabel(origin) {
        var o = String(origin || "").trim().toLowerCase();
        if (o === "store") return qsTr("线上商店");
        if (o === "local") return qsTr("本地已安装");
        if (o === "agent-local") return qsTr("本机 Agent 技能");
        if (o === "import") return qsTr("本地导入");
        return qsTr("自建/Agent");
    }

    function isBuiltinAppSkillVisible(skill) {
        var _rev = page.appVisibilityRevision;
        if (!skill) return false;
        var appId = String(skill.appId || "").trim();
        if (appId.length === 0 || appId === "mipo.memory" || appId === "__system_store__") return true;

        // Respect local app enabled toggle (模块后台管理)
        if (appRegistry && typeof appRegistry.isAppEnabled === "function") {
            if (!appRegistry.isAppEnabled(appId)) return false;
            if ((appId === "mipo.browser" || appId === "com.mipo.browser") && !appRegistry.isAppEnabled("mipo.chromium")) {
                return false;
            }
        }

        // Locally installed apps read their builtin skills directly from local disk
        // without blocking on or filtering against remote marketplace catalog.
        if (skill.appInstalled === true) return true;
        // Uninstalled local official apps are omitted from the local installed-app skills list.
        if (skill.appInstalled === false) return false;

        // Fallback for catalog-driven entries where appInstalled is unspecified:
        var effectiveId = (appId === "mipo.browser" || appId === "com.mipo.browser") ? "mipo.chromium" : appId;
        var mktList = toList(page.marketplaceApps);
        var catApp = null;
        for (var i = 0; i < mktList.length; i++) {
            if (mktList[i] && String(mktList[i].id || "") === effectiveId) {
                catApp = mktList[i];
                break;
            }
        }

        if (catApp) {
            if (catApp.available !== true) return false;
            var visScope = String(catApp.visibilityScope || (catApp.storeVisible === false ? "hidden" : "all"));
            if (visScope === "hidden" || catApp.storeVisible === false) return false;
            if (!page.adminMode && visScope === "specific") {
                var allowedUsers = toList(catApp.visibleUsers);
                var curUser = String(page.username || "").trim().toLowerCase();
                var userAllowed = false;
                for (var u = 0; u < allowedUsers.length; u++) {
                    if (String(allowedUsers[u] || "").trim().toLowerCase() === curUser && curUser.length > 0) {
                        userAllowed = true;
                        break;
                    }
                }
                if (!userAllowed) return false;
            }
            return true;
        }

        // When marketplace catalog has loaded, official sub-apps absent from the catalog are hidden just like App Market.
        if (page.marketplaceCatalogLoaded && skill.official === true) return false;
        // Before catalog loads (or offline), hide retired mipo.browser skills unless a browser app is installed locally.
        if (appId === "mipo.browser" || appId === "com.mipo.browser") {
            return Boolean(skill.appInstalled === true && appRegistry && typeof appRegistry.appById === "function"
                && (appRegistry.appById("mipo.chromium").id || appRegistry.appById("mipo.browser").id));
        }
        return true;
    }

    function hasBuiltinFilterOption(appId) {
        var opts = builtinAppFilterOptions();
        for (var i = 0; i < opts.length; i++) {
            if (String(opts[i].id || "") === String(appId || "")) return true;
        }
        return false;
    }

    function combinedBuiltinAndSystemSkills() {
        // v3.0.0: System-level builtin skills are retired; retain ONLY sub-app skills.
        return toList(builtinAppSkills).filter(function(skill) {
            if (!skill) return false;
            var appId = String(skill.appId || "").trim();
            if (appId.length === 0 || appId === "mipo.memory" || appId === "__system_store__") return false;
            return isBuiltinAppSkillVisible(skill);
        });
    }

    function refreshBuiltinAppSkills(force) {
        var nowMs = Date.now();
        if (force !== true && builtinAppSkills.length > 0 && (nowMs - lastBuiltinScanMs) < 10000) return;
        lastBuiltinScanMs = nowMs;
        builtinAppSkills = (appRegistry && typeof appRegistry.listBuiltinAppSkills === "function")
            ? toList(appRegistry.listBuiltinAppSkills())
            : [];
        appVisibilityRevision++;
        if (activeBuiltinAppFilter !== "all" && !hasBuiltinFilterOption(activeBuiltinAppFilter)) {
            activeBuiltinAppFilter = "all";
        }
    }

    function builtinAppFilterOptions() {
        var list = combinedBuiltinAndSystemSkills();
        var opts = [{id: "all", label: qsTr("全部应用"), count: list.length}];
        var idxByApp = ({});
        for (var i = 0; i < list.length; i++) {
            var item = list[i];
            if (!item || !item.appId) continue;
            var appId = String(item.appId);
            if (idxByApp[appId] === undefined) {
                idxByApp[appId] = opts.length;
                opts.push({id: appId, label: String(item.appName || appId), count: 1});
            } else {
                opts[idxByApp[appId]].count++;
            }
        }
        return opts;
    }

    function filteredBuiltinAppSkills() {
        var q = String(page.searchQuery || "").trim().toLowerCase();
        return combinedBuiltinAndSystemSkills().filter(function(item) {
            if (!item) return false;
            if (activeBuiltinAppFilter !== "all" && String(item.appId || "") !== activeBuiltinAppFilter) return false;
            if (!q) return true;
            var blob = [
                item.name, item.slug, item.appName, item.appId, item.summary, item.description,
                toList(item.tags).join(" "), toList(item.triggers).join(" ")
            ].join(" ").toLowerCase();
            return blob.indexOf(q) >= 0;
        });
    }

    onVisibleChanged: {
        if (visible) {
            if ((typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasOfficialSkillCatalog)
                && !loaded && !loading) {
                loadCatalog(false);
            }
            if ((typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasOfficialMarket)
                && !marketplaceCatalogLoaded) {
                hostRequested("apps.marketplace.catalog", {});
            }
        }
    }
    Component.onCompleted: {
        refreshLocalInstalledSkills(true);
        refreshBuiltinAppSkills(true);
        consumeHostResult();
    }
    onHostResultsChanged: if (visible || loading) consumeHostResult()
    Connections {
        target: appRegistry
        function onAppsChanged() { page.lastBuiltinScanMs = 0; page.refreshBuiltinAppSkills(true); }
        function onSkillsChanged() { page.lastLocalScanMs = 0; page.refreshLocalInstalledSkills(true); }
        ignoreUnknownSignals: true
    }

    SkillMarketDialogs {
        id: skillDialogs
        page: page
    }

    Rectangle { anchors.fill: parent; color: themeManager.colors.canvas }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        // Unified Sub-Navigation Bar (Floating Glass Pill when left rail is active)
        Item {
            Layout.fillWidth: true
            Layout.preferredHeight: page.floatingMode ? 50 : 40

            Rectangle {
                anchors.fill: parent
                anchors.topMargin: page.floatingMode ? 10 : 0
                anchors.leftMargin: page.floatingMode ? 10 : 0
                anchors.rightMargin: page.floatingMode ? 14 : 0
                radius: page.floatingMode ? Math.max(10, themeManager.cardRadius - 2) : 0
                color: themeManager.colors.surface
                border.width: page.floatingMode ? 1 : 0
                border.color: themeManager.colors.border

                Rectangle {
                    visible: page.floatingMode && themeManager.dark
                    anchors.top: parent.top
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.leftMargin: parent.radius
                    anchors.rightMargin: parent.radius
                    height: 1
                    color: Qt.rgba(1, 1, 1, themeManager.stylePreset === "apple" ? 0.11 : 0.06)
                }

                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: page.floatingMode ? 12 : 16
                    anchors.rightMargin: 14
                    spacing: 10

                    Flickable {
                        id: skillTabScroller
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        contentWidth: skillTabStrip.implicitWidth
                        contentHeight: height
                        clip: true
                        flickableDirection: Flickable.HorizontalFlick
                        boundsBehavior: Flickable.StopAtBounds

                        MipoIconTabStrip {
                            id: skillTabStrip
                            anchors.verticalCenter: parent.verticalCenter
                            activeKey: page.activeTab
                            items: {
                                var totalLib = Math.max(Number(page.skillsTotal || 0), page.toList(page.installedSkills).length);
                                var tabList = [
                                    {
                                        key: 0, icon: "checkbox", group: "browse",
                                        objectName: "installedSkillsTabButton",
                                        label: qsTr("已安装技能"),
                                        badge: page.effectiveInstalledSkills().length
                                    }
                                ];
                                if (typeof mipoCapabilities === "undefined" || !mipoCapabilities || mipoCapabilities.hasOfficialSkillCatalog) {
                                    tabList.push({
                                        key: 1, icon: "toolbox", group: "browse",
                                        objectName: "catalogSkillsTabButton",
                                        label: qsTr("精选技能"),
                                        badge: page.catalogSkills.length
                                    });
                                }
                                tabList.push({
                                    key: 2, icon: "window", group: "browse",
                                    objectName: "builtinSkillsTabButton",
                                    label: qsTr("子应用技能"),
                                    badge: page.combinedBuiltinAndSystemSkills().length
                                });
                                tabList.push({
                                    key: 3, icon: "layers", group: "manage",
                                    objectName: "assemblerSkillsTabButton",
                                    label: qsTr("技能组装台"),
                                    badge: page.selectedIds.length > 0 ? (page.selectedIds.length + qsTr(" 已选")) : "",
                                    badgeDot: page.selectedIds.length > 0
                                });
                                tabList.push({
                                    key: 4, icon: "database", group: "manage",
                                    objectName: "mySkillsLibraryTabButton",
                                    label: qsTr("我的技能库"),
                                    badge: totalLib > 0 ? totalLib : ""
                                });
                                return tabList;
                            }
                            onItemSelected: function(key) {
                                var tabIdx = Number(key);
                                if (tabIdx === 4) page.activeTab = 4;
                                else page.activeTab = tabIdx;
                            }
                        }
                    }

                    MipoBadge { visible: page.loading; text: qsTr("正在同步技能热度…"); tone: "accent"; compact: true }
                    MipoBadge {
                        visible: !page.loading && (page.catalogOffline || page.catalogStale)
                        text: page.catalogStale
                            ? qsTr("离线旧缓存 · 仅支持本地浏览与组装")
                            : qsTr("离线模式 · 仅浏览本地缓存与已安装技能")
                        tone: page.catalogStale ? "warning" : "info"
                        compact: true
                    }
                    MipoBadge { visible: page.notice.length > 0; text: page.notice; tone: "accent"; compact: true }
                }

                Rectangle {
                    visible: !page.floatingMode
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.bottom: parent.bottom
                    height: 1
                    color: themeManager.colors.border
                }
            }
        }

        ScrollView {
            id: skillScroll
            Layout.fillWidth: true
            Layout.fillHeight: true
            anchors.margins: 0
            clip: true
            contentWidth: availableWidth

            Item {
                width: skillScroll.availableWidth
                implicitHeight: skillCol.implicitHeight + 44

                ColumnLayout {
                    id: skillCol
                    width: Math.min(parent.width - 28, 1240)
                    anchors.horizontalCenter: parent.horizontalCenter
                    anchors.top: parent.top
                    anchors.topMargin: 12
                    spacing: 14

                MipoCard {
                    visible: page.activeTab !== 4
                    Layout.fillWidth: true
                    implicitHeight: 40
                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: 14
                        anchors.rightMargin: 10
                        spacing: 8
                        Icon { name: "folder"; size: 15; color: themeManager.colors.accent }
                        Label {
                            text: qsTr("技能默认保存目录：")
                            color: themeManager.colors.textSecondary
                            font.pixelSize: 12
                            font.weight: Font.Medium
                        }
                        Label {
                            Layout.fillWidth: true
                            text: page.currentSkillsRoot || page.defaultSkillsRoot || qsTr("默认本地技能目录")
                            color: themeManager.colors.muted
                            font.pixelSize: 12
                            elide: Text.ElideMiddle
                        }
                        MipoBadge {
                            visible: page.currentSkillsRoot.length > 0 && page.currentSkillsRoot !== page.defaultSkillsRoot
                            text: qsTr("已自定义")
                            tone: "accent"
                            compact: true
                        }
                        MipoButton {
                            flat: true
                            implicitHeight: 26; leftPadding: 8; rightPadding: 8; cornerRadius: 8; iconName: "folder"; text: qsTr("选择目录")
                            onClicked: skillDialogs.openDefaultSkillsDirPicker()
                        }
                        MipoButton {
                            visible: page.currentSkillsRoot.length > 0 && page.currentSkillsRoot !== page.defaultSkillsRoot
                            flat: true
                            implicitHeight: 26; leftPadding: 8; rightPadding: 8; cornerRadius: 8; text: qsTr("恢复默认")
                            onClicked: page.changeDefaultSkillsRoot("")
                        }
                        MipoButton {
                            flat: true
                            implicitHeight: 26; leftPadding: 8; rightPadding: 8; cornerRadius: 8; text: qsTr("打开目录")
                            onClicked: page.openSkillsRootDirectory(page.currentSkillsRoot)
                        }
                    }
                }

                SkillMarketInstalledTab { visible: page.activeTab === 0; Layout.fillWidth: true; page: page }
                SkillMarketCatalogTab { visible: page.activeTab === 1; Layout.fillWidth: true; page: page }
                SkillMarketBuiltinTab { visible: page.activeTab === 2; Layout.fillWidth: true; page: page }
                SkillMarketAssemblerTab { visible: page.activeTab === 3; Layout.fillWidth: true; page: page }
                MemorySkillsPage {
                    id: mySkillsLibraryTab
                    objectName: "mySkillsLibraryTab"
                    visible: page.activeTab === 4
                    embedded: true
                    Layout.fillWidth: true
                    signedIn: page.signedIn
                    busy: page.busy
                    errorText: page.errorText
                    searchQuery: page.searchQuery
                    skills: page.installedSkills
                    skillsTotal: page.skillsTotal
                    skillsPage: page.skillsPage
                    skillsLoading: page.skillsLoading
                    skillDetail: page.skillDetail
                    skillDetailLoading: page.skillDetailLoading
                    hostResults: page.hostResults
                    lastHostMethod: page.lastHostMethod
                    onSkillSelected: function(skill) { page.skillSelected(skill) }
                    onSkillPrefetchRequested: function(skill) { page.skillPrefetchRequested(skill) }
                    onSkillEditorRequested: function(skill) { page.skillEditorRequested(skill) }
                    onToolRequested: function(tool, payload) { page.toolRequested(tool, payload) }
                    onHostRequested: function(method, payload) { page.hostRequested(method, payload) }
                    onPageRequested: function(targetPage) { page.skillsPageRequested(targetPage) }
                    onRefreshRequested: page.skillsRefreshRequested()
                    onSearchCleared: page.searchCleared()
                    onBindEmailRequested: function(reason) { page.bindEmailRequested(reason) }
                }
            }
        }
    }
    }
}
