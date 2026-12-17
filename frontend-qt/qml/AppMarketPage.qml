import QtQuick 6.8
import QtQuick.Controls 6.8
import QtQuick.Layouts 6.8
import "LocaleStrings.js" as Strings
import "AppInstallQueue.js" as InstallQueue

Item {
    id: page
    property bool adminMode: false
    property bool signedIn: false
    property bool appMarketLicensed: false
    property bool proIncludesPaidSubapps: true
    property var unlockedSubApps: []
    property string username: ""
    property string activeEmbeddedAppId: ""
    property string defaultAppId: ""
    property int activeTab: 1 // 1: 商店应用（默认未安装）, 0: 已安装应用
    property string activeCategory: "all"
    readonly property var appCategories: [
        {id: "all", label: qsTr("全部类型"), color: "", darkColor: ""},
        {id: "design", label: qsTr("设计与原型"), color: "#DB2777", darkColor: "#F472B6"},
        {id: "productivity", label: qsTr("效率与办公"), color: "#2563EB", darkColor: "#60A5FA"},
        {id: "media", label: qsTr("图像与媒体"), color: "#7C3AED", darkColor: "#A78BFA"},
        {id: "developer", label: qsTr("开发与工具"), color: "#059669", darkColor: "#34D399"},
        {id: "browser", label: qsTr("浏览与测试"), color: "#0891B2", darkColor: "#22D3EE"},
        {id: "ai", label: qsTr("AI 与智能"), color: "#D97706", darkColor: "#FBBF24"},
        {id: "other", label: qsTr("其他应用"), color: "#64748B", darkColor: "#94A3B8"}
    ]
    property var apps: []
    property var officialCatalogApps: []
    property var catalogApps: []
    property var devValidation: null
    property var devSubmitResult: null
    property bool devSubmitBusy: false
    property bool catalogLoading: false
    property bool catalogLoaded: false
    property bool catalogOffline: false
    property bool catalogCached: false
    property bool catalogStale: false
    property double lastCatalogFetchMs: 0
    property string catalogError: ""
    property string searchQuery: ""
    property int appStateRevision: 0
    property string notice: ""
    property string uninstallId: ""
    property string uninstallMessage: ""
    property bool uninstallAuthorizationPending: false
    property var installJobs: []
    property var installRequests: ({})
    property var queueDispatch: null
    property bool queuePumping: false
    property var selectedInstallIds: []
    property var hostResults: ({})
    property string lastHostMethod: ""
    property string errorText: ""
    readonly property bool floatingMode: themeManager.usesLeftRail
    property var catalog: localeManager.catalog

    signal routeRequested(string route)
    signal operationCompleted(string message)
    signal hostRequested(string method, var payload)
    signal appOpenRequested(var appData)
    signal appStopRequested(var appData)
    signal appExternalLaunchRequested(var appData)
    signal standaloneAppLaunchRequested(var appData)
    signal standaloneShortcutCreateRequested(var appData)
    signal standaloneShortcutRevealRequested(var appData)
    signal standaloneShortcutRemoveRequested(var appData)
    signal searchCleared()
    signal bindEmailRequested(string reason)
    signal licenseSettingsRequested()

    function subAppBillingSource(app) {
        if (!app) return null;
        if (app.billingMode !== undefined || app.billing_mode !== undefined) return app;
        if (app.id) {
            var raw = rawCatalogEntryFor(app.id);
            if (raw) return raw;
        }
        return app;
    }
    function subAppBillingMode(app) {
        return "free";
    }
    function subAppPriceCents(app) {
        return 0;
    }
    function subAppCurrency(app) {
        return "CNY";
    }
    function subAppPriceShort(app) {
        return qsTr("免费");
    }
    function subAppBillingBadgeText(app) {
        return qsTr("免费");
    }
    function isSubAppUnlocked(app) {
        return true;
    }
    function requireAppMarketLicense(reason) {
        if (page.appMarketLicensed || page.adminMode) return true;
        page.notice = reason || qsTr("该功能需先激活单机永久授权，正在前往「设置 → 授权管理」");
        page.operationCompleted(page.notice);
        page.licenseSettingsRequested();
        return false;
    }
    function requireSubAppAccess(app, actionLabel) {
        return true;
    }

    function tr(key, fallback) { return Strings.text(page.catalog, key, fallback); }
    function localizeMessage(code, raw) {
        return Strings.localizeMessage(typeof localeManager !== "undefined" ? localeManager : null, code, raw);
    }
    function toList(value) {
        if (!value || typeof value !== "object" || typeof value.length !== "number") return [];
        var items = [];
        for (var i = 0; i < value.length; i++) items.push(value[i]);
        return items;
    }
    function memoryPlatformAppItem() {
        return {
            id: "mipo.memory",
            name: qsTr("AI 记忆"),
            version: "",
            description: qsTr("MIPO 核心记忆中心：3D 记忆星云、关系网络、任务沉淀、技能库与 Agent MCP 管理"),
            icon: "database",
            brandColor: "#D97706",
            brandColorDark: "#FBBF24",
            category: "ai",
            displayMode: "platform",
            builtIn: true,
            hasExternalApp: false
        };
    }
    function normalizeCategory(app) {
        if (!app) return "other";
        var raw = String(app.category || "").trim().toLowerCase();
        if (raw === "design" || raw === "ui" || raw === "canvas" || raw === "whiteboard" || raw === "cad" || raw === "3d" || raw === "modeling") return "design";
        if (raw === "productivity" || raw === "office" || raw === "mindmap" || raw === "notes" || raw === "docs" || raw === "workflow") return "productivity";
        if (raw === "media" || raw === "photo" || raw === "image" || raw === "video" || raw === "audio" || raw === "creative") return "media";
        if (raw === "developer" || raw === "engineering" || raw === "dev" || raw === "tools" || raw === "data" || raw === "commerce" || raw === "code") return "developer";
        if (raw === "browser" || raw === "web" || raw === "testing" || raw === "qa") return "browser";
        if (raw === "ai" || raw === "memory" || raw === "agent" || raw === "automation") return "ai";
        var id = String(app.id || "").trim().toLowerCase();
        if (id === "mipo.memory" || id === "mipo.gcompute") return "ai";
        if (id === "mipo.browser" || id === "com.mipo.browser") return "browser";
        if (id === "mipo.design" || id === "mipo.solidcraft") return "design";
        if (id === "mipo.openide" || id === "mipo.netcatty" || id === "mipo.appguard" || id === "mipo.devproxy" || id === "mipo.remote" || id === "mipo.loadtest" || id === "mipo.sniffer" || id === "mipo.devstack" || id === "mipo.openstore") return "developer";
        if (id === "mipo.mindmap") return "productivity";
        if (id === "mipo.photo" || id === "mipo.concat" || id === "mipo.streamtv") return "media";
        return "other";
    }
    function categoryMetaById(catId) {
        var list = page.appCategories;
        for (var i = 0; i < list.length; i++) {
            if (list[i].id === catId) return list[i];
        }
        return list[list.length - 1];
    }
    function categoryLabelById(catId) { return categoryMetaById(catId).label; }
    function categoryLabel(app) { return categoryMetaById(normalizeCategory(app)).label; }
    function categoryColor(app) {
        var meta = categoryMetaById(normalizeCategory(app));
        return themeManager.dark ? (meta.darkColor || "#94A3B8") : (meta.color || "#64748B");
    }
    function appLogoColor(app) {
        if (!app) return themeManager.colors.accent;
        var direct = themeManager.dark ? app.brandColorDark : app.brandColor;
        if (direct && String(direct).length > 0) return String(direct);
        var palette = appRegistry.appBrandColors(String(app.id || ""), String(app.category || ""));
        var fetched = themeManager.dark ? palette.darkPrimary : palette.primary;
        return fetched && String(fetched).length > 0 ? String(fetched) : themeManager.colors.accent;
    }
    function currentPlatformName() {
        var os = String(Qt.platform.os || "").toLowerCase();
        if (os === "osx" || os === "darwin" || os === "macos") return "macos";
        if (os === "windows") return "windows";
        return "linux";
    }
    function supportsCurrentPlatform(app) {
        if (!app) return false;
        if (app.platformSupported === false) return false;
        var raw = app.platforms;
        var list = [];
        if (Array.isArray(raw)) {
            list = raw;
        } else if (raw && typeof raw === "object" && typeof raw.length === "number") {
            list = toList(raw);
        } else if (raw && typeof raw === "object") {
            list = Object.keys(raw);
        }
        if (list.length === 0) return true;
        var curOs = currentPlatformName();
        for (var i = 0; i < list.length; i++) {
            var tok = String(list[i] || "").trim().toLowerCase();
            if (tok === "osx" || tok === "darwin" || tok === "mac") tok = "macos";
            if (tok === "win" || tok === "win32" || tok === "win64") tok = "windows";
            if (tok === "any" || tok === "all" || tok === "*" || tok === curOs || tok.indexOf(curOs + "-") === 0) return true;
        }
        return false;
    }
    function installedAppsAll() {
        var _rev = page.appStateRevision;
        return toList(page.apps).filter(function(app) {
            return app && app.id && app.enabled !== false && appRegistry.isAppEnabled(String(app.id)) && supportsCurrentPlatform(app);
        });
    }
    function catalogAppsAll() {
        var _rev = page.appStateRevision;
        var merged = [];
        var seen = {};
        var officialById = {};
        var officialList = toList(page.officialCatalogApps);
        for (var k = 0; k < officialList.length; k++) {
            if (officialList[k] && officialList[k].id) officialById[officialList[k].id] = officialList[k];
        }
        var retired = {"mipo.browser": true, "com.mipo.browser": true, "mipo.openidea": true, "mipo.verge": true, "whiteboard": true, "design": true, "mindmap": true, "photo": true};
        var combined = toList(page.catalogApps);
        for (var i = 0; i < combined.length; i++) {
            var app = combined[i];
            if (!app || !app.id || retired[app.id] || seen[app.id]) continue;
            if (app.available !== true || !supportsCurrentPlatform(app)) continue;
            var visScope = String(app.visibilityScope || (app.storeVisible === false ? "hidden" : "all"));
            if (visScope === "hidden" || app.storeVisible === false) {
                seen[app.id] = true;
                continue;
            }
            if (!page.adminMode && visScope === "specific") {
                var allowedUsers = toList(app.visibleUsers);
                var curUser = String(page.username || "").trim().toLowerCase();
                var userAllowed = false;
                for (var u = 0; u < allowedUsers.length; u++) {
                    if (String(allowedUsers[u] || "").trim().toLowerCase() === curUser && curUser.length > 0) {
                        userAllowed = true;
                        break;
                    }
                }
                if (!userAllowed) {
                    seen[app.id] = true;
                    continue;
                }
            }
            seen[app.id] = true;
            var resolvedApp = app;
            var bundled = officialById[app.id];
            if (bundled && bundled.available === true && compareSemVerJs(bundled.version, app.version) >= 0) {
                resolvedApp = Object.assign({}, app, {
                    source: "official-bundled",
                    version: bundled.version,
                    sha256: bundled.sha256,
                    size: bundled.size,
                    official: true
                });
            }
            merged.push(resolvedApp);
        }
        return merged;
    }
    function activeTabAllApps() { return page.activeTab === 0 ? installedAppsAll() : storeCatalogApps(); }
    function storeCatalogApps() {
        return catalogAppsAll().filter(function(app) { return !findInstalled(app.id); });
    }
    function catalogEntryFor(appId) {
        var list = catalogAppsAll();
        for (var i = 0; i < list.length; i++) if (list[i] && list[i].id === appId) return list[i];
        return null;
    }
    function rawCatalogEntryFor(appId) {
        var list = toList(page.catalogApps);
        for (var i = 0; i < list.length; i++) if (list[i] && list[i].id === appId) return list[i];
        return null;
    }
    function rollbackPolicyFor(appId) {
        var entry = rawCatalogEntryFor(appId);
        if (!entry) {
            return { rollbackEnabled: false, rollbackMinVersion: "", rollbackAllowedVersions: [] };
        }
        var enabled = entry.rollbackEnabled !== undefined
            ? (entry.rollbackEnabled === true)
            : (entry.rollback_enabled !== undefined ? (entry.rollback_enabled === true) : false);
        var minVer = String(entry.rollbackMinVersion || entry.rollback_min_version || "").trim();
        var allowed = toList(entry.rollbackAllowedVersions || entry.rollback_allowed_versions);
        return {
            rollbackEnabled: enabled,
            rollbackMinVersion: minVer,
            rollbackAllowedVersions: allowed
        };
    }
    function compareSemVerJs(a, b) {
        var parse = function(v) {
            var s = String(v || "").trim().replace(/^[vV]/, "");
            var p = s.split(".");
            if (p.length !== 3) return null;
            var n0 = parseInt(p[0], 10), n1 = parseInt(p[1], 10), n2 = parseInt(p[2], 10);
            if (isNaN(n0) || isNaN(n1) || isNaN(n2)) return null;
            return [n0, n1, n2];
        };
        var pa = parse(a), pb = parse(b);
        if (!pa || !pb) return String(a || "").localeCompare(String(b || ""));
        for (var i = 0; i < 3; i++) {
            if (pa[i] !== pb[i]) return pa[i] < pb[i] ? -1 : 1;
        }
        return 0;
    }
    function rollbackCandidatesFor(appData) {
        var _rev = page.appStateRevision;
        if (!appData || !appData.id) return [];
        var appId = String(appData.id);
        var policy = rollbackPolicyFor(appId);
        if (typeof appRegistry !== "undefined" && appRegistry && typeof appRegistry.listRollbackCandidates === "function") {
            return toList(appRegistry.listRollbackCandidates(appId, policy));
        }
        // Fallback when running under minimal unit test mocks
        var activeVer = String(appData.activeVersion || appData.version || "");
        var prevVer = String(appData.previousVersion || "");
        var vers = toList(appData.installedVersions);
        if (activeVer && vers.indexOf(activeVer) < 0) vers.push(activeVer);
        if (prevVer && vers.indexOf(prevVer) < 0) vers.push(prevVer);
        var out = [];
        for (var i = 0; i < vers.length; i++) {
            var v = String(vers[i] || "").trim();
            if (!v) continue;
            var isAct = v === activeVer;
            var allowed = !isAct;
            var reason = "";
            if (!isAct) {
                if (!policy.rollbackEnabled) {
                    allowed = false;
                    reason = qsTr("管理员已禁止此应用回滚版本");
                } else if (policy.rollbackMinVersion && compareSemVerJs(v, policy.rollbackMinVersion) < 0) {
                    allowed = false;
                    reason = qsTr("低于管理员允许的最低回滚版本 v") + policy.rollbackMinVersion;
                } else if (policy.rollbackAllowedVersions.length > 0 && policy.rollbackAllowedVersions.indexOf(v) < 0) {
                    allowed = false;
                    reason = qsTr("管理员仅允许回滚到指定版本：") + policy.rollbackAllowedVersions.join(", ");
                }
            }
            out.push({
                version: v,
                active: isAct,
                previous: v === prevVer,
                allowed: allowed,
                blockedReason: reason
            });
        }
        return out;
    }
    function allowedRollbackTargetsFor(appData) {
        var list = rollbackCandidatesFor(appData);
        var out = [];
        for (var i = 0; i < list.length; i++) {
            if (list[i] && !list[i].active && list[i].allowed === true) out.push(list[i]);
        }
        return out;
    }
    function rollbackAppToVersion(appData, targetVersion) {
        if (!appData || !appData.id || !targetVersion) return null;
        var policy = rollbackPolicyFor(appData.id);
        var rb = null;
        if (typeof appRegistry.rollbackAppVersionWithPolicy === "function") {
            rb = appRegistry.rollbackAppVersionWithPolicy(appData.id, String(targetVersion), policy);
        } else if (typeof appRegistry.rollbackAppVersion === "function") {
            rb = appRegistry.rollbackAppVersion(appData.id, String(targetVersion));
        }
        if (rb && rb.ok === true) {
            page.refreshApps();
            page.notice = qsTr("已回滚「") + String(appData.name || appData.id) + qsTr("」至 v") + String(rb.activeVersion || targetVersion);
            page.operationCompleted(page.notice);
        } else {
            page.notice = (rb && rb.message) ? String(rb.message) : qsTr("版本回滚失败");
            page.operationCompleted(page.notice);
        }
        return rb;
    }
    function officialCatalogEntry(appId) {
        var list = toList(page.officialCatalogApps);
        for (var i = 0; i < list.length; i++) if (list[i] && list[i].id === appId) return list[i];
        return null;
    }
    function updatableInstalledApps() {
        return installedAppsAll().filter(function(app) {
            var cat = catalogEntryFor(app.id);
            return cat !== null && updateAvailable(cat, app);
        });
    }
    function updateAllInstalledApps() {
        var list = updatableInstalledApps();
        for (var i = 0; i < list.length; i++) {
            var cat = catalogEntryFor(list[i].id);
            if (cat && !installationBusy(cat.id)) beginMarketplaceInstall(cat);
        }
    }
    function canFallbackToBundled(job) {
        // Store downloads always come directly from the online catalog/release;
        // locally installed apps already read directly from local disk.
        return false;
    }
    function categoryCount(catId) {
        var list = activeTabAllApps();
        if (catId === "all") return list.length;
        var count = 0;
        for (var i = 0; i < list.length; i++) {
            if (normalizeCategory(list[i]) === catId) count++;
        }
        return count;
    }
    function visibleCategories() {
        var list = page.appCategories;
        var out = [];
        for (var i = 0; i < list.length; i++) {
            var cat = list[i];
            if ((cat.id === "other" || cat.id === "ai") && categoryCount(cat.id) === 0 && page.activeCategory !== cat.id) continue;
            out.push(cat);
        }
        return out;
    }
    function matchesAppFilters(app, query) {
        if (!app) return false;
        if (page.activeCategory !== "all" && normalizeCategory(app) !== page.activeCategory) return false;
        if (!query) return true;
        var blob = [
            app.name, app.id, app.description, app.author || "",
            app.category || "", categoryLabel(app)
        ].join(" ").toLowerCase();
        return blob.indexOf(query) >= 0;
    }
    function filteredApps() {
        var query = page.searchQuery.trim().toLowerCase();
        return installedAppsAll().filter(function(app) { return matchesAppFilters(app, query); });
    }
    function filteredCatalogApps() {
        var query = page.searchQuery.trim().toLowerCase();
        return storeCatalogApps().filter(function(app) { return matchesAppFilters(app, query); });
    }
    function refreshApps() {
        apps = toList(appRegistry.listInstalledApps());
        officialCatalogApps = toList(appRegistry.listOfficialCatalogApps());
        defaultAppId = appRegistry.defaultAppId();
        selectedInstallIds = selectedInstallIds.filter(function(id) { return !findInstalled(id); });
        appStateRevision += 1;
    }
    function refreshPage() {
        refreshApps();
        if (!catalogLoaded || catalogOffline || (Date.now() - lastCatalogFetchMs) > 30000) {
            refreshCatalog();
        }
    }
    function refreshCatalog() {
        lastCatalogFetchMs = Date.now();
        catalogLoading = true;
        catalogError = "";
        hostRequested("apps.marketplace.catalog", {});
    }
    function findInstalled(appId) {
        for (var i = 0; i < apps.length; i++) if (apps[i].id === appId) return apps[i];
        return null;
    }
    function compareVersions(a, b) {
        var av = String(a || "0.0.0").trim().replace(/^v/i, "").split(".");
        var bv = String(b || "0.0.0").trim().replace(/^v/i, "").split(".");
        var len = Math.max(av.length, bv.length, 3);
        for (var i = 0; i < len; i++) {
            var left = parseInt(av[i], 10) || 0;
            var right = parseInt(bv[i], 10) || 0;
            if (left !== right) return left > right ? 1 : -1;
        }
        return 0;
    }
    function isOfficialBundledApp(appId) {
        var list = toList(page.officialCatalogApps);
        for (var i = 0; i < list.length; i++) {
            if (list[i] && list[i].id === appId) return true;
        }
        return false;
    }
    function installationBusy(appId) { return InstallQueue.busy(InstallQueue.entry(page, appId)); }
    function installationStateText(job) {
        var state = job.cancelRequested ? "cancelling" : job.state;
        if (state === "running" && job.stage === "verifying") {
            return tr("apps.install.verifying", qsTr("正在校验完整性…"));
        }
        var labels = {queued: qsTr("排队等待"), starting: qsTr("正在准备"), running: qsTr("下载与安装中"), cancelling: qsTr("正在取消"), complete: qsTr("安装完成"), failed: qsTr("安装失败"), cancelled: qsTr("已取消")};
        return tr("apps.install." + state, labels[state] || state);
    }
    function toggleInstallSelection(appId) {
        var next = selectedInstallIds.slice();
        var at = next.indexOf(appId);
        if (at < 0) next.push(appId); else next.splice(at, 1);
        selectedInstallIds = next;
    }
    function customInstallDirSupported() {
        return Boolean(appRegistry && typeof appRegistry.supportsCustomInstallDir === "function" && appRegistry.supportsCustomInstallDir());
    }
    function resolvedInstallRoot(appId) {
        if (appRegistry && typeof appRegistry.resolveInstallRootForApp === "function") return String(appRegistry.resolveInstallRootForApp(appId) || "");
        if (appRegistry && typeof appRegistry.appsRootPath === "function") return String(appRegistry.appsRootPath() || "");
        return "";
    }
    function installSelectedApps() {
        var selected = selectedInstallIds.slice();
        var catalog = storeCatalogApps();
        var defaultRoot = (appRegistry && typeof appRegistry.appsRootPath === "function") ? String(appRegistry.appsRootPath() || "") : "";
        selected.forEach(function(id) {
            var app = catalog.find(function(item) { return item.id === id; });
            if (app) {
                if (page.customInstallDirSupported()) page.confirmMarketplaceInstall(app, defaultRoot);
                else page.beginMarketplaceInstall(app);
            }
        });
        selectedInstallIds = [];
    }
    function sendInstallRequest(job, kind) {
        var methods = {start: "apps.marketplace.install.start", status: "apps.marketplace.status", cancel: "apps.marketplace.cancel"};
        var targetRoot = (job.installRoot && String(job.installRoot).trim().length > 0)
            ? String(job.installRoot).trim()
            : page.resolvedInstallRoot(job.appId);
        if (kind === "start" && page.customInstallDirSupported() && targetRoot.length > 0 && typeof appRegistry.setAppInstallRoot === "function") {
            appRegistry.setAppInstallRoot(job.appId, targetRoot);
        }
        var payload = kind === "start" ? {app_id: job.appId, action: job.action} : {job_id: job.jobId};
        if (kind === "start" && targetRoot.length > 0) payload.install_root = targetRoot;
        queueDispatch = {appId: job.appId, attempt: job.attempt, kind: kind};
        memoryBridge.call(methods[kind], payload);
        queueDispatch = null;
    }
    function startBundledInstall(job) {
        Qt.callLater(function() {
            var current = InstallQueue.entry(page, job.appId);
            if (!current || current.attempt !== job.attempt || !InstallQueue.busy(current)) return;
            if (current.cancelRequested) {
                InstallQueue.finish(page, job.appId, job.attempt, "cancelled", "");
                return;
            }
            var targetRoot = (job.installRoot && String(job.installRoot).trim().length > 0)
                ? String(job.installRoot).trim()
                : "";
            var result = targetRoot.length > 0
                ? appRegistry.installOfficialApp(job.appId, targetRoot)
                : appRegistry.installOfficialApp(job.appId);
            InstallQueue.finish(page, job.appId, job.attempt, result.ok ? "complete" : "failed", result.message || "");
        });
    }
    function installationFinished(job) {
        if (appRegistry && typeof appRegistry.reconcileOfficialApps === "function") {
            appRegistry.reconcileOfficialApps();
        }
        refreshApps();
        notice = (job.app.name || job.appId) + " · " + (job.message || installationStateText(job));
        operationCompleted(notice);
    }
    function updateAvailable(app, installed) {
        if (!installed) return true;
        return compareVersions(app.version, installed.version) > 0;
    }
    function beginMarketplaceInstall(app) {
        if (!requireSubAppAccess(app, qsTr("下载与更新"))) {
            return;
        }
        var installed = findInstalled(app.id);
        if (installed && !updateAvailable(app, installed)) {
            notice = qsTr("此应用已是最新版本");
            return;
        }
        if (!installed && page.customInstallDirSupported()) {
            marketDialogs.openInstallDirDialog(app);
            return;
        }
        var defaultRoot = (appRegistry && typeof appRegistry.appsRootPath === "function") ? String(appRegistry.appsRootPath() || "") : "";
        notice = "";
        InstallQueue.enqueue(page, app, installed ? "update" : "install", installed ? page.resolvedInstallRoot(app.id) : defaultRoot);
    }
    function confirmMarketplaceInstall(app, installRoot) {
        if (!app || !app.id) return;
        notice = "";
        InstallQueue.enqueue(page, app, "install", installRoot);
    }
    function cancelMarketplaceInstall(appId) { InstallQueue.cancel(page, appId); }
    function handleMarketplaceResults() {
        if (lastHostMethod === "apps.marketplace.catalog") {
            var catalogResult = hostResults[lastHostMethod] || {};
            catalogApps = toList(catalogResult.apps);
            catalogOffline = catalogResult.offline === true;
            catalogCached = catalogResult.cached === true;
            catalogStale = catalogResult.stale === true;
            catalogLoaded = true;
            catalogLoading = false;
            catalogError = "";
        } else if (lastHostMethod === "apps.marketplace.submit") {
            devSubmitBusy = false;
            devSubmitResult = hostResults[lastHostMethod] || {};
            if (devSubmitResult && devSubmitResult.message) {
                notice = devSubmitResult.message;
                operationCompleted(notice);
            }
        }
    }
    function handleHostFailure(method, message) {
        var msg = String(message || "");
        if (method === "apps.marketplace.catalog") {
            catalogLoading = false;
            catalogLoaded = true;
            catalogApps = [];
            catalogError = msg.length > 0 ? msg : qsTr("无法连接官方应用目录，请检查网络或服务状态后重试。");
        } else if (method === "apps.marketplace.submit") {
            devSubmitBusy = false;
            devSubmitResult = {ok: false, message: msg || qsTr("第三方应用校验或打包失败")};
            notice = devSubmitResult.message;
        } else if (method === "apps.action.authorize" && uninstallId) {
            notice = msg || qsTr("账号未获准卸载此应用。");
            operationCompleted(notice);
            uninstallAuthorizationPending = false;
            uninstallId = "";
        }
    }
    function installSelected(folderUrl) {
        var result = appRegistry.installPackage(folderUrl);
        var name = result.app ? result.app.name : "";
        notice = result.ok ? qsTr("已安装到本机：") + name : (result.message || qsTr("安装失败"));
        operationCompleted(notice);
        refreshApps();
    }
    function openInApp(app) {
        if (app && app.id === "mipo.memory") {
            page.routeRequested("memory.graph");
            return;
        }
        if (!requireSubAppAccess(app, qsTr("打开与使用"))) {
            return;
        }
        if (!app) return;
        page.appOpenRequested(app);
    }
    function toggleDefaultApp(app) {
        if (!app || !app.id) return;
        if (app.id !== "mipo.memory" && !requireSubAppAccess(app, qsTr("设为启动默认"))) {
            return;
        }
        if (page.defaultAppId === app.id) {
            if (app.id === "mipo.memory") {
                notice = qsTr("「AI 记忆」已是启动默认应用");
                operationCompleted(notice);
                return;
            }
            var resetRes = appRegistry.setDefaultAppId("mipo.memory");
            refreshApps();
            notice = resetRes.ok ? qsTr("已恢复启动默认应用：AI 记忆（下次打开软件将默认进入）") : (resetRes.message || qsTr("设置默认应用失败"));
            operationCompleted(notice);
            return;
        }
        var result = appRegistry.setDefaultAppId(app.id);
        refreshApps();
        notice = result.ok
            ? (qsTr("已设为启动默认应用：") + app.name + qsTr("（下次打开软件将默认进入）"))
            : (result.message || qsTr("设置默认应用失败"));
        operationCompleted(notice);
    }
    function uninstallConfirmed() {
        var installed = findInstalled(uninstallId);
        var selfManaged = installed && (installed.packageSource === "official-bundled" || installed.packageSource === "third-party-local" || installed.official === true);
        if (page.adminMode || selfManaged || !page.signedIn) {
            finishUninstall(appRegistry.uninstallApp(uninstallId));
            return;
        }
        uninstallAuthorizationPending = true;
        hostRequested("apps.action.authorize", {app_id: uninstallId, action: "uninstall"});
    }
    function validateDeveloperDirectory(folderUrl) {
        devSubmitResult = null;
        devValidation = appRegistry.validatePackage(folderUrl);
    }
    function installDeveloperPackage() {
        if (!requireAppMarketLicense(qsTr("本地测试安装第三方应用需先激活单机永久授权"))) {
            return;
        }
        if (!devValidation || !devValidation.valid) return;
        var res = appRegistry.installThirdPartyPackage(devValidation.path);
        notice = res.ok ? (qsTr("已安装第三方应用用于本地测试：") + (res.app ? res.app.name : "")) : (res.message || qsTr("安装失败"));
        operationCompleted(notice);
        refreshApps();
    }
    function submitDeveloperPackage() {
        if (!page.signedIn) {
            page.bindEmailRequested(qsTr("打包并上传应用到应用市场需先登录邮箱账号。"));
            return;
        }
        if (!devValidation || !devValidation.valid) return;
        devSubmitBusy = true;
        devSubmitResult = null;
        hostRequested("apps.marketplace.submit", {directory: devValidation.path});
    }
    function finishUninstall(result) {
        notice = result.ok ? qsTr("应用已从本机卸载") : (result.message || qsTr("卸载失败"));
        operationCompleted(notice);
        uninstallAuthorizationPending = false;
        uninstallId = "";
        refreshApps();
    }

    Component.onCompleted: refreshApps()
    onVisibleChanged: {
        if (visible && !catalogLoaded && !catalogLoading) {
            refreshCatalog();
        }
    }
    onAdminModeChanged: refreshApps()
    onSignedInChanged: {
        InstallQueue.pump(page);
        refreshApps();
        if (visible) refreshCatalog();
    }
    Connections { target: appRegistry; function onAppsChanged() { page.refreshApps() } }
    onHostResultsChanged: {
        handleMarketplaceResults();
        if (lastHostMethod !== "apps.action.authorize" || !uninstallId) return;
        var authorization = hostResults[lastHostMethod];
        if (authorization && authorization.allowed === true) {
            page.finishUninstall(appRegistry.uninstallApp(uninstallId, true));
        } else {
            notice = errorText || qsTr("账号未获准卸载此应用。");
            operationCompleted(notice);
            uninstallAuthorizationPending = false;
            uninstallId = "";
        }
    }

    readonly property int activeInstallJobCount: {
        var count = 0;
        for (var i = 0; i < installJobs.length; i++) {
            if (InstallQueue.active(installJobs[i])) count++;
        }
        return count;
    }
    readonly property int failedInstallJobCount: {
        var count = 0;
        for (var i = 0; i < installJobs.length; i++) {
            var st = String((installJobs[i] && installJobs[i].state) || "");
            if (st === "failed" || st === "cancelled") count++;
        }
        return count;
    }
    readonly property int finishedInstallJobCount: Math.max(0, installJobs.length - activeInstallJobCount)
    function clearFinishedInstallJobs() {
        var remaining = [];
        for (var i = 0; i < installJobs.length; i++) {
            if (InstallQueue.active(installJobs[i])) remaining.push(installJobs[i]);
        }
        installJobs = remaining;
    }

    Connections {
        target: memoryBridge
        function onRequestStarted(requestId, method, params) { InstallQueue.registerRequest(page, requestId); }
        function onReply(requestId, method, result) { InstallQueue.reply(page, requestId, result); }
        function onFailure(requestId, method, code, message) { InstallQueue.failure(page, requestId, code, message); }
    }

    AppMarketDialogs {
        id: marketDialogs
        page: page
    }

    Timer {
        interval: 500
        repeat: true
        running: page.installJobs.some(InstallQueue.active)
        onTriggered: InstallQueue.poll(page)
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
                    spacing: 8

                    MipoIconTabStrip {
                        id: marketTabStrip
                        activeKey: page.activeTab
                        items: [
                            {
                                key: 1,
                                icon: "layers",
                                label: qsTr("商店应用"),
                                badge: page.storeCatalogApps().length
                            },
                            {
                                key: 0,
                                icon: "window",
                                label: qsTr("已安装应用"),
                                badge: page.updatableInstalledApps().length > 0
                                    ? (page.installedAppsAll().length + " · " + page.updatableInstalledApps().length + qsTr(" 可更新"))
                                    : page.installedAppsAll().length,
                                badgeDot: page.updatableInstalledApps().length > 0
                            }
                        ]
                        onItemSelected: function(key) {
                            page.activeTab = Number(key);
                            page.activeCategory = "all";
                        }
                    }

                    Item { Layout.fillWidth: true }

                    MipoBadge { visible: page.catalogLoading; text: qsTr("正在同步商店…"); tone: "accent"; compact: true }
                    MipoBadge {
                        visible: !page.catalogLoading && page.activeTab === 1 && (page.catalogOffline || page.catalogStale)
                        text: page.catalogCached
                            ? (page.catalogStale ? qsTr("离线旧缓存 · 仅支持浏览") : qsTr("离线缓存目录 · 仅支持浏览"))
                            : qsTr("离线空状态 · 联网后自动加载目录")
                        tone: page.catalogStale ? "warning" : "info"
                        compact: true
                    }
                    MipoBadge { visible: page.notice.length > 0; text: page.notice; tone: "accent"; compact: true }
                    MipoButton {
                        visible: page.adminMode
                        implicitHeight: 28
                        leftPadding: 9
                        rightPadding: 9
                        cornerRadius: 8
                        iconName: "toolbox"
                        text: qsTr("开发规范与上传应用")
                        onClicked: marketDialogs.openDevSpec()
                    }
                    MipoButton {
                        visible: page.adminMode
                        implicitHeight: 28
                        leftPadding: 9
                        rightPadding: 9
                        cornerRadius: 8
                        variant: "primary"
                        iconName: "plus"
                        text: qsTr("导入本机应用目录")
                        onClicked: marketDialogs.openPackagePicker()
                    }
                    MipoButton {
                        objectName: "marketPluginCenterButton"
                        implicitHeight: 28
                        leftPadding: 9
                        rightPadding: 9
                        cornerRadius: 8
                        iconName: "layers"
                        text: qsTr("插件中心")
                        onClicked: page.routeRequested("settings:plugins")
                    }
                    MipoIconButton {
                        id: downloadQueueButton
                        objectName: "marketDownloadQueueButton"
                        implicitWidth: 30
                        implicitHeight: 28
                        flat: false
                        iconName: "download"
                        iconSize: 15
                        highlighted: installQueuePopup.visible || page.activeInstallJobCount > 0
                        badgeCount: page.activeInstallJobCount > 0 ? page.activeInstallJobCount : page.installJobs.length
                        badgeColor: page.activeInstallJobCount > 0
                            ? themeManager.colors.accent
                            : (page.failedInstallJobCount > 0 ? themeManager.colors.danger : themeManager.colors.muted)
                        accessibleLabel: page.activeInstallJobCount > 0
                            ? (qsTr("下载队列（进行中 ") + page.activeInstallJobCount + qsTr(" 项）"))
                            : (page.installJobs.length > 0
                                ? (qsTr("下载队列（共 ") + page.installJobs.length + qsTr(" 条记录）"))
                                : qsTr("下载队列"))
                        onClicked: {
                            if (installQueuePopup.visible) {
                                installQueuePopup.close();
                            } else {
                                var pos = downloadQueueButton.mapToItem(page, 0, downloadQueueButton.height + 6);
                                installQueuePopup.x = Math.max(16, Math.min(page.width - installQueuePopup.width - 16, pos.x - installQueuePopup.width + downloadQueueButton.width));
                                installQueuePopup.y = Math.max(16, Math.min(page.height - 160, pos.y));
                                installQueuePopup.open();
                            }
                        }
                    }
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
            id: marketScroll
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            contentWidth: availableWidth

            Item {
                width: marketScroll.availableWidth
                implicitHeight: marketCol.implicitHeight + 44

                ColumnLayout {
                    id: marketCol
                    width: Math.min(parent.width - 28, 1240)
                    anchors.horizontalCenter: parent.horizontalCenter
                    anchors.top: parent.top
                    anchors.topMargin: 12
                    spacing: 14

                // Perpetual License Banner (all sub-apps free; single perpetual license unlocks cloud sync)
                MipoCard {
                    visible: !page.appMarketLicensed && !page.adminMode
                    Layout.fillWidth: true
                    implicitHeight: licBannerRow.implicitHeight + 24
                    accentBordered: true
                    RowLayout {
                        id: licBannerRow
                        anchors.fill: parent
                        anchors.margins: 12
                        spacing: 12
                        Rectangle {
                            Layout.preferredWidth: 34
                            Layout.preferredHeight: 34
                            radius: 9
                            color: themeManager.colors.accentSurface
                            border.color: themeManager.colors.accentBorder
                            Icon { anchors.centerIn: parent; name: "shield"; size: 17; color: themeManager.colors.accent }
                        }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2
                            Label {
                                text: qsTr("全部官方子应用免费开放 · 支持单机永久授权解锁云同步")
                                color: themeManager.colors.text
                                font.pixelSize: 13
                                font.bold: true
                                wrapMode: Text.WordWrap
                                Layout.fillWidth: true
                            }
                            Label {
                                text: qsTr("所有开源与官方子应用均可直接免费下载使用；激活一次单机永久授权可支持项目持续维护并解锁完整自建同步能力。")
                                color: themeManager.colors.muted
                                font.pixelSize: 11
                                wrapMode: Text.WordWrap
                                Layout.fillWidth: true
                            }
                        }
                        MipoButton {
                            variant: "primary"
                            implicitHeight: 32
                            cornerRadius: 8
                            iconName: "shield"
                            text: qsTr("前往激活授权")
                            onClicked: page.licenseSettingsRequested()
                        }
                    }
                }

                // Category Filter Row
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 10
                    Flow {
                        Layout.fillWidth: true
                        spacing: 8
                        Repeater {
                            model: page.visibleCategories()
                            delegate: MipoButton {
                                id: catBtn
                                required property var modelData
                                readonly property int catCount: page.categoryCount(catBtn.modelData.id)
                                text: catBtn.catCount > 0 ? (catBtn.modelData.label + " (" + catBtn.catCount + ")") : catBtn.modelData.label
                                highlighted: page.activeCategory === catBtn.modelData.id
                                implicitHeight: 30
                                cornerRadius: 15
                                onClicked: page.activeCategory = catBtn.modelData.id
                            }
                        }
                    }
                    Label {
                        text: qsTr("当前显示 ") + (page.activeTab === 0 ? page.filteredApps().length : page.filteredCatalogApps().length) + " / " + page.activeTabAllApps().length + qsTr(" 个")
                        color: themeManager.colors.muted
                        font.pixelSize: 12
                    }
                }

                AppMarketInstalledTab {
                    visible: page.activeTab === 0
                    page: page
                    dialogs: marketDialogs
                }

                AppMarketCatalogTab {
                    visible: page.activeTab === 1
                    page: page
                }

                Item { Layout.preferredHeight: 12 }
            }
        }
    }
    }

    Popup {
        id: installQueuePopup
        objectName: "marketDownloadQueuePopup"
        width: Math.min(540, Math.max(360, page.width - 48))
        padding: 14
        modal: false
        focus: true
        popupType: Qt.platform.os === "osx" ? Popup.Window : Popup.Item
        closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside

        background: Rectangle {
            radius: 14
            color: themeManager.colors.surfaceElevated
            border.color: themeManager.colors.borderStrong
            border.width: 1
        }

        contentItem: ColumnLayout {
            spacing: 10

            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                Icon {
                    name: "download"
                    size: 16
                    color: page.activeInstallJobCount > 0 ? themeManager.colors.accent : themeManager.colors.textSecondary
                }
                Label {
                    text: page.tr("apps.queueTitle", "下载安装队列 · 最多 3 个同时进行")
                    color: themeManager.colors.text
                    font.pixelSize: 13
                    font.bold: true
                    Layout.fillWidth: true
                    elide: Text.ElideRight
                }
                MipoBadge {
                    visible: page.activeInstallJobCount > 0
                    text: qsTr("进行中 ") + page.activeInstallJobCount
                    tone: "accent"
                    dot: true
                    compact: true
                }
                MipoButton {
                    objectName: "clearFinishedQueueButton"
                    visible: page.finishedInstallJobCount > 0
                    flat: true
                    implicitHeight: 26
                    leftPadding: 8
                    rightPadding: 8
                    text: qsTr("清空记录")
                    onClicked: page.clearFinishedInstallJobs()
                }
            }

            Rectangle {
                Layout.fillWidth: true
                Layout.preferredHeight: 1
                color: themeManager.colors.border
            }

            Flickable {
                visible: page.installJobs.length > 0
                Layout.fillWidth: true
                Layout.preferredHeight: Math.min(360, Math.max(84, popupQueuePanel.implicitHeight + 4))
                contentHeight: popupQueuePanel.implicitHeight
                clip: true
                boundsBehavior: Flickable.StopAtBounds

                AppInstallQueuePanel {
                    id: popupQueuePanel
                    width: parent.width
                    page: page
                    showHeader: false
                }
            }

            ColumnLayout {
                visible: page.installJobs.length === 0
                Layout.fillWidth: true
                Layout.topMargin: 16
                Layout.bottomMargin: 16
                spacing: 6
                Icon {
                    Layout.alignment: Qt.AlignHCenter
                    name: "download"
                    size: 26
                    color: themeManager.colors.muted
                }
                Label {
                    Layout.alignment: Qt.AlignHCenter
                    text: qsTr("当前暂无下载任务")
                    color: themeManager.colors.text
                    font.pixelSize: 13
                    font.bold: true
                }
                Label {
                    Layout.alignment: Qt.AlignHCenter
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.WordWrap
                    text: qsTr("在商店点击安装或更新后，下载进度将显示在这里。")
                    color: themeManager.colors.muted
                    font.pixelSize: 11
                }
            }
        }
    }

    Connections {
        target: typeof windowController !== "undefined" ? windowController : null
        function onNativeClickOutsidePopups() {
            if (installQueuePopup.visible) installQueuePopup.close();
        }
    }
}
