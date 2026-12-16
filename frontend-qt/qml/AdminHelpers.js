.pragma library

function _tr(s) { return typeof qsTr === "function" ? qsTr(s) : s; }
var marketTabDefs = [
    {key: "apps", label: _tr("应用")},
    {key: "rules", label: _tr("MCP 规则")}
];

function visibleMarketTabs(tabs) {
    return marketTabDefs.map(function(tab) { return tab.key; }).filter(function(key) { return tabs.indexOf(key) >= 0; });
}

function marketTabsForSave(serverTabs, draft) {
    // Preserve the old browser's setting while this client edits only its own tabs.
    return ["apps", "extensions", "rules"].filter(function(key) {
        return key === "extensions" ? serverTabs.indexOf(key) >= 0 : draft.indexOf(key) >= 0;
    });
}

var downloadPlatforms = [
    {key: "macos-arm64", label: "macOS (Apple)"},
    {key: "macos-x64", label: "macOS (Intel)"},
    {key: "windows-x64", label: "Windows"},
    {key: "linux-x64", label: "Linux"}
];

var permissionFields = [
    {key: "can_view", label: _tr("查看")},
    {key: "can_install", label: _tr("安装")},
    {key: "can_update", label: _tr("更新")},
    {key: "can_uninstall", label: _tr("卸载")},
    {key: "can_manage_visibility", label: _tr("管理商店可见性")},
    {key: "can_manage_uninstall_protection", label: _tr("管理卸载保护")}
];

var feedbackStatusDefs = [
    {key: "open", label: _tr("待处理")},
    {key: "in_progress", label: _tr("处理中")},
    {key: "resolved", label: _tr("已解决")},
    {key: "closed", label: _tr("已关闭")}
];

function toList(value) {
    if (!value || typeof value !== "object" || typeof value.length !== "number") return [];
    var list = [];
    for (var i = 0; i < value.length; i++) list.push(value[i]);
    return list;
}

function localPath(url) {
    if (!url) return "";
    if (typeof url.toLocalFile === "function") return url.toLocalFile();
    return decodeURIComponent(url.toString().replace(/^file:\/\//, ""));
}

function formatBytes(bytes) {
    var b = Number(bytes || 0);
    if (!isFinite(b) || b <= 0) return "0 B";
    var mb = 1024 * 1024;
    if (b < 1024) return Math.round(b) + " B";
    if (b < mb) return (b / 1024).toFixed(1) + " KB";
    if (b < 1024 * mb) return (b / mb).toFixed(1) + " MB";
    return (b / 1024 / mb).toFixed(2) + " GB";
}

function formatTime(value) {
    if (value === undefined || value === null || value === "" || value === 0) return _tr("暂无");
    var numeric = Number(value);
    var date = isNaN(numeric) ? new Date(value) : new Date(numeric);
    if (isNaN(date.getTime())) return String(value);
    return Qt.formatDateTime(date, "yyyy-MM-dd HH:mm");
}

function formatDateOnly(value) {
    if (value === undefined || value === null || value === "" || value === 0) return "";
    var numeric = Number(value);
    var date = isNaN(numeric) ? new Date(value) : new Date(numeric);
    if (isNaN(date.getTime())) return String(value);
    return Qt.formatDate(date, "yyyy-MM-dd");
}

function systemName(platform, arch) {
    var p = String(platform || "");
    var mapped = p === "darwin" || p === "macos" ? "macOS"
        : (p === "win32" || p === "windows" ? "Windows"
        : (p === "linux" ? "Linux" : p));
    var a = String(arch || "");
    return mapped + (a.length > 0 ? " " + a : "");
}

function downloadPlatformName(key) {
    for (var i = 0; i < downloadPlatforms.length; i++) {
        if (downloadPlatforms[i].key === key) return downloadPlatforms[i].label;
    }
    return String(key || "");
}

function feedbackStatusLabel(status) {
    for (var i = 0; i < feedbackStatusDefs.length; i++) {
        if (feedbackStatusDefs[i].key === status) return feedbackStatusDefs[i].label;
    }
    return _tr("待处理");
}

function feedbackStatusIndex(status) {
    for (var i = 0; i < feedbackStatusDefs.length; i++) {
        if (feedbackStatusDefs[i].key === status) return i;
    }
    return 0;
}

function isUserSuperAdmin(user) {
    return Boolean(user && (user.superAdmin === true || user.super_admin === true));
}

function permissionGranted(permissions, field) {
    if (!permissions) return false;
    var camelCase = field.replace(/_([a-z])/g, function(match, letter) {
        return letter.toUpperCase();
    });
    return permissions[field] === true || permissions[camelCase] === true;
}

function normalizePermissions(value) {
    return {
        can_view: permissionGranted(value, "can_view"),
        can_install: permissionGranted(value, "can_install"),
        can_update: permissionGranted(value, "can_update"),
        can_uninstall: permissionGranted(value, "can_uninstall"),
        can_manage_visibility: permissionGranted(value, "can_manage_visibility"),
        can_manage_uninstall_protection: permissionGranted(value, "can_manage_uninstall_protection")
    };
}

function appName(managed) {
    var app = managed && managed.app ? managed.app : ({});
    var n = app.name;
    if (n && typeof n === "object") {
        n = n["zh-CN"] || n["zh"] || n["en-US"] || n["en"] || "";
    }
    return String(n || app.display_name || app.id || _tr("未命名应用"));
}

function appDescription(managed) {
    var app = managed && managed.app ? managed.app : ({});
    var d = app.description;
    if (d && typeof d === "object") {
        d = d["zh-CN"] || d["zh"] || d["en-US"] || d["en"] || "";
    }
    return String(d || "");
}

function normalizeScope(item, isSkill) {
    if (!item) return isSkill ? "admin" : "all";
    var raw = String(item.visibilityScope || item.visibility_scope || "").trim();
    if (raw === "all" || raw === "specific" || raw === "hidden" || raw === "admin") return raw;
    if (isSkill) return item.listed === true ? "all" : "admin";
    return item.storeVisible === false ? "hidden" : "all";
}

function normalizedVisibleUsers(item) {
    if (!item) return [];
    return toList(item.visibleUsers || item.visible_users)
        .map(function(u) { return String(u || "").trim().toLowerCase(); })
        .filter(function(u) { return u.length > 0; });
}

function visibilityScopeLabel(scope, usersList, isSkill) {
    if (scope === "specific") return _tr("指定用户展示 (") + toList(usersList).length + _tr(" 人)");
    if (scope === "all") return isSkill ? _tr("全部用户展示") : _tr("市场已启用");
    return isSkill ? _tr("仅管理员可见") : _tr("已关闭（市场隐藏）");
}

function scopeComboIndex(scope) {
    if (scope === "all") return 0;
    if (scope === "specific") return 1;
    return 2;
}

function listContainsUser(list, username) {
    var target = String(username || "").trim().toLowerCase();
    var arr = toList(list);
    for (var i = 0; i < arr.length; i++) {
        if (String(arr[i] || "").trim().toLowerCase() === target) return true;
    }
    return false;
}

function toggleInUserList(list, username) {
    var target = String(username || "").trim().toLowerCase();
    if (!target) return toList(list);
    var next = [];
    var existed = false;
    var arr = toList(list);
    for (var i = 0; i < arr.length; i++) {
        var cur = String(arr[i] || "").trim().toLowerCase();
        if (!cur) continue;
        if (cur === target) existed = true;
        else next.push(cur);
    }
    if (!existed) next.push(target);
    return next;
}

function dailyMaxActive(statsSummary) {
    if (!statsSummary || !statsSummary.daily) return 1;
    var list = toList(statsSummary.daily);
    var top = 1;
    for (var i = 0; i < list.length; i++) {
        var val = Number(list[i].active || 0);
        if (val > top) top = val;
    }
    return top;
}

function breakdownTotal(items) {
    var list = toList(items);
    var sum = 0;
    for (var i = 0; i < list.length; i++) sum += Number(list[i].count || 0);
    return Math.max(1, sum);
}

function releasePlatformTotal(releaseDownloads, platformKey) {
    if (!releaseDownloads || !releaseDownloads.versions) return 0;
    var list = toList(releaseDownloads.versions);
    var sum = 0;
    for (var i = 0; i < list.length; i++) {
        var inst = list[i].installers || ({});
        sum += Number(inst[platformKey] || 0);
    }
    return sum;
}
