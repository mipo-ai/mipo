.pragma library

function entry(page, appId) {
    return page.installJobs.find(function(job) { return job.appId === appId; }) || null;
}
function busy(job) { return job && ["queued", "starting", "running"].indexOf(job.state) >= 0; }
function active(job) { return job && (job.state === "starting" || job.state === "running"); }
function update(page, appId, changes) {
    page.installJobs = page.installJobs.map(function(job) {
        return job.appId === appId ? Object.assign({}, job, changes) : job;
    });
}
function enqueue(page, app, action, installRoot) {
    var previous = entry(page, app.id);
    if (busy(previous)) return false;
    var resolvedRoot = installRoot && String(installRoot).trim().length > 0
        ? String(installRoot).trim()
        : "";
    var next = page.installJobs.filter(function(job) { return job.appId !== app.id; });
    next.push({appId: app.id, app: app, action: action, installRoot: resolvedRoot, attempt: previous ? previous.attempt + 1 : 1,
        jobId: "", state: "queued", stage: "", downloaded: 0, total: Number(app.size || 0), message: "", cancelRequested: false});
    page.installJobs = next;
    pump(page);
    return true;
}
function pump(page) {
    if (page.queuePumping) return;
    page.queuePumping = true;
    try {
        while (page.installJobs.filter(active).length < 3) {
            var next = page.installJobs.find(function(job) { return job.state === "queued"; });
            if (!next) break;
            update(page, next.appId, {state: "starting"});
            next = entry(page, next.appId);
            if (next.app.source === "official-bundled") page.startBundledInstall(next);
            else page.sendInstallRequest(next, "start");
        }
    } finally { page.queuePumping = false; }
}
function registerRequest(page, requestId) {
    if (!page.queueDispatch) return;
    var requests = Object.assign({}, page.installRequests);
    requests[String(requestId)] = page.queueDispatch;
    page.installRequests = requests;
}
function takeRequest(page, requestId) {
    var context = page.installRequests[String(requestId)];
    if (!context) return null;
    var requests = Object.assign({}, page.installRequests);
    delete requests[String(requestId)];
    page.installRequests = requests;
    var job = entry(page, context.appId);
    return job && job.attempt === context.attempt ? context : null;
}
function localizeQueueMessage(page, code, message) {
    if (page && typeof page.localizeMessage === "function") {
        return page.localizeMessage(code || "", message || "");
    }
    return String(message || code || "");
}
function finish(page, appId, attempt, state, message) {
    var job = entry(page, appId);
    if (!job || job.attempt !== attempt || !busy(job)) return;
    update(page, appId, {state: state, message: localizeQueueMessage(page, "", message || ""), cancelRequested: false});
    var requests = Object.assign({}, page.installRequests);
    Object.keys(requests).forEach(function(id) {
        if (requests[id].appId === appId && requests[id].attempt === attempt) delete requests[id];
    });
    page.installRequests = requests;
    page.installationFinished(entry(page, appId));
    pump(page);
}
function reply(page, requestId, result) {
    var context = takeRequest(page, requestId);
    if (!context) return;
    var job = entry(page, context.appId);
    if (!busy(job)) return;
    if (context.kind === "start") {
        if (!result.jobId || result.appId !== job.appId) {
            finish(page, job.appId, job.attempt, "failed", page.tr("apps.invalidInstallReply", "安装服务返回了不匹配的任务"));
            return;
        }
        update(page, job.appId, {jobId: String(result.jobId), state: "running"});
        job = entry(page, job.appId);
        if (job.cancelRequested) page.sendInstallRequest(job, "cancel");
    } else if (context.kind === "status" && result.job_id === job.jobId && result.app_id === job.appId) {
        var localizedStatusMsg = localizeQueueMessage(page, result.errorCode || "", result.message || "");
        update(page, job.appId, {stage: result.stage || "", downloaded: Number(result.downloaded || 0),
            total: Number(result.total || 0), message: localizedStatusMsg});
        if (result.state === "failed" && typeof page.canFallbackToBundled === "function" && page.canFallbackToBundled(job)) {
            page.startBundledInstall(job);
            return;
        }
        if (["complete", "failed", "cancelled"].indexOf(result.state) >= 0)
            finish(page, job.appId, job.attempt, result.state, localizedStatusMsg);
    }
}
function failure(page, requestId, code, message) {
    var context = takeRequest(page, requestId);
    if (!context) return;
    var job = entry(page, context.appId);
    if (!busy(job)) return;
    var localizedErr = localizeQueueMessage(page, code, message);
    if (context.kind === "cancel") {
        update(page, job.appId, {cancelRequested: false, message: localizedErr});
    } else if (context.kind === "start" && ((code === "APP_NOT_FOUND" && page.isOfficialBundledApp(job.appId)) ||
        (typeof page.canFallbackToBundled === "function" && page.canFallbackToBundled(job)))) {
        page.startBundledInstall(job);
    } else finish(page, job.appId, job.attempt, "failed", localizedErr);
}
function cancel(page, appId) {
    var job = entry(page, appId);
    if (!busy(job) || job.cancelRequested) return;
    if (job.state === "queued") finish(page, appId, job.attempt, "cancelled", "");
    else {
        update(page, appId, {cancelRequested: true});
        if (job.jobId) page.sendInstallRequest(entry(page, appId), "cancel");
    }
}
function poll(page) {
    page.installJobs.slice().forEach(function(job) {
        var pending = Object.keys(page.installRequests).some(function(id) {
            var request = page.installRequests[id];
            return request.appId === job.appId && request.attempt === job.attempt && request.kind === "status";
        });
        if (active(job) && job.jobId && !pending) page.sendInstallRequest(job, "status");
    });
}
