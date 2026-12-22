.pragma library

function foreground(method, params, window) {
    if (method.indexOf("mcp.") === 0 || method.indexOf("remote.agent.") === 0 || method.indexOf("daemon.") === 0 || method.indexOf("dev.") === 0) return false;
    if (method === "app.update.check" || method === "app.update.status"
        || method === "apps.marketplace.status" || method === "apps.marketplace.install.start"
        || method === "apps.marketplace.cancel" || method === "apps.billing.snapshot"
        || method === "admin.releases"
        || method === "site.policy"
        || method === "sync.status" || method === "sync.devices"
        || method === "sync.conflicts" || method === "sync.policies"
        || method === "sync.trigger" || method === "sync.parity" || method === "sync.snapshot_restore"
        || method.indexOf("sync.via.") === 0
        || method === "vault.status" || method === "vault.disk_encryption" || method === "vault.location.get"
        || method === "license.status" || method === "license.refresh"
        || method === "server.config.get" || method === "memory.info"
        || method === "account.restore" || method === "account.status") return false;
    if (method === "admin.app.policy.set"
        || method === "admin.plugins.list"
        || method === "admin.plugin.policy.set"
        || method === "plugins.policies.sync"
        || method === "admin.user.app-grants.list"
        || method === "admin.user.app-grants.set"
        || method === "admin.user.role.set") return false;
    if (method === "admin.console" && params && (
        params.operation === "admin.statsInstalls"
        || params.operation === "admin.statsSignIns"
        || params.operation === "admin.statsDownloads"
        || params.operation === "admin.statsVisits"
        || params.operation === "admin.setRole"
        || params.operation === "admin.disableUser"
        || params.operation === "admin.updateUser"
        || params.operation === "admin.signOutSession"
        || params.operation === "admin.setMarketTabs"
        || params.operation === "admin.setCustomServerPolicy"
        || params.operation === "admin.setUserCustomServer"
        || params.operation === "admin.setUserServerPolicy"
        || params.operation === "admin.setUserMarketAddons"
        || params.operation === "admin.setUserMajorUpgrade"
        || params.operation === "admin.setQuota"
        || params.operation === "admin.feedbackStatus"
        || params.operation === "admin.feedbackReply"
        || params.operation === "admin.issueLicense"
        || params.operation === "admin.unbindLicense"
        || params.operation === "admin.revokeLicense"
        || params.operation === "admin.upsertLicenseProduct"
        || params.operation === "admin.billingFulfillOrder"
        || params.operation === "admin.billingRefundOrder"
    )) return false;
    if (method === "apps.marketplace.catalog" && window && window.activePage !== "apps.market") return false;
    // Background tray summary (`center.day`) and Platform Home background stats should never flash a loading overlay.
    if (window && window.activePage === "platform.home" && method === "memory.call") return false;
    if (method === "memory.call" && params && params.tool === "center.day"
        && window && window.activePage !== "memory.day") return false;
    // These requests have their own dialog/detail indicator.
    if (method === "memory.call" && params
        && (params.tool === "center.history" || params.tool === "skill.get")) return false;
    return true;
}

function reset(window) {
    window.pageLoadGeneration++;
    window.pageLoadRequests = ({});
}

function begin(window, requestId, method, params) {
    if (!foreground(method, params, window) || window.activePage === "apps.view") return;
    var next = Object.assign({}, window.pageLoadRequests);
    next[String(requestId)] = {route: window.activePage, generation: window.pageLoadGeneration};
    window.pageLoadRequests = next;
}

function complete(window, requestId) {
    if (!window.pageLoadRequests[String(requestId)]) return;
    var next = Object.assign({}, window.pageLoadRequests);
    delete next[String(requestId)];
    window.pageLoadRequests = next;
}

function loading(window) {
    var requests = window.pageLoadRequests;
    return Object.keys(requests).some(function(id) {
        return requests[id].route === window.activePage && requests[id].generation === window.pageLoadGeneration;
    });
}
