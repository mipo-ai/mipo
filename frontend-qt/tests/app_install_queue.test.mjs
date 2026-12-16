import assert from "node:assert/strict";
import fs from "node:fs";
import test from "node:test";
import vm from "node:vm";
const queue = {};
vm.runInNewContext(fs.readFileSync(new URL("../qml/AppInstallQueue.js", import.meta.url), "utf8")
    .replace(/^\.pragma library\s*/, ""), queue);
function fixture() {
    return {
        signedIn: true, queuePumping: false, installJobs: [], installRequests: {}, queueDispatch: null,
        sent: [], finished: [], bundled: [], sequence: 0,
        tr(key, fallback) { return fallback; }, isOfficialBundledApp() { return false; },
        installationFinished(job) { this.finished.push(job); },
        startBundledInstall(job) { this.bundled.push(job); },
        sendInstallRequest(job, kind) {
            const id = String(++this.sequence);
            this.queueDispatch = {appId: job.appId, attempt: job.attempt, kind};
            queue.registerRequest(this, id);
            this.queueDispatch = null;
            this.sent.push({id, appId: job.appId, kind});
            if (this.failSynchronously) queue.failure(this, id, "HOST_UNAVAILABLE", "Offline");
        }
    };
}
function add(page, id) { return queue.enqueue(page, {id, name: id, size: 100}, "install"); }
function ack(page, id) {
    const request = page.sent.findLast(r => r.kind === "start" && r.appId === id);
    queue.reply(page, request.id, {jobId: "job-" + id, appId: id});
}
function status(page, id, state, downloaded = 0) {
    const request = page.sent.findLast(r => r.kind === "status" && r.appId === id);
    queue.reply(page, request.id, {job_id: "job-" + id, app_id: id, state, total: 100, downloaded});
}

test("four apps run three at a time and replies are correlated per app/job", () => {
    const page = fixture();
    for (const id of ["a", "b", "c", "d"]) add(page, id);
    assert.equal(page.sent.length, 3);
    assert.equal(queue.entry(page, "d").state, "queued");
    assert.equal(add(page, "a"), false);
    for (const id of ["c", "a", "b"]) ack(page, id);
    page.visible = false; // Leaving the market does not suspend the queue.
    queue.poll(page);
    queue.poll(page);
    assert.equal(page.sent.filter(r => r.kind === "status").length, 3);
    status(page, "c", "running", 67);
    assert.equal(queue.entry(page, "c").downloaded, 67);
    assert.equal(queue.entry(page, "a").downloaded, 0);
    status(page, "a", "complete", 100);
    assert.equal(queue.entry(page, "d").state, "starting");
    assert.equal(page.sent.findLast(r => r.kind === "start").appId, "d");
});
test("one failed app frees a slot without failing the other apps", () => {
    const page = fixture();
    for (const id of ["a", "b", "c", "d"]) add(page, id);
    queue.failure(page, page.sent.find(r => r.appId === "b").id, "DOWNLOAD_FAILED", "Unavailable");
    assert.equal(queue.entry(page, "b").state, "failed");
    assert.equal(queue.entry(page, "a").state, "starting");
    assert.equal(queue.entry(page, "d").state, "starting");
});
test("queued cancellation is local; cancellation before start acknowledgement targets only that app", () => {
    const page = fixture();
    for (const id of ["a", "b", "c", "d"]) add(page, id);
    queue.cancel(page, "d");
    assert.equal(queue.entry(page, "d").state, "cancelled");
    assert.equal(page.sent.length, 3);
    queue.cancel(page, "a");
    ack(page, "a");
    assert.equal(page.sent.findLast(r => r.kind === "cancel").appId, "a");
    queue.poll(page);
    status(page, "a", "cancelled");
    assert.equal(queue.entry(page, "a").state, "cancelled");
    assert.equal(queue.entry(page, "b").state, "starting");
});
test("late replies from a failed attempt cannot overwrite its retry", () => {
    const page = fixture();
    add(page, "a"); ack(page, "a"); queue.poll(page);
    const previous = page.sent.findLast(r => r.kind === "status").id;
    queue.failure(page, previous, "HOST_UNAVAILABLE", "Offline");
    add(page, "a");
    queue.reply(page, previous, {job_id: "job-a", app_id: "a", state: "complete"});
    assert.equal(queue.entry(page, "a").attempt, 2);
    assert.equal(queue.entry(page, "a").state, "starting");
});
test("synchronous host failures are registered before the failure is delivered", () => {
    const page = fixture(); page.failSynchronously = true;
    for (const id of ["a", "b", "c", "d"]) add(page, id);
    assert.equal(page.installJobs.filter(job => job.state === "failed").length, 4);
    assert.equal(Object.keys(page.installRequests).length, 0);
});
test("bundled fallback triggers when remote download fails for an official bundled app", () => {
    const page = fixture();
    page.isOfficialBundledApp = id => id === "mipo.design";
    page.canFallbackToBundled = job => job.appId === "mipo.design";
    queue.enqueue(page, {id: "mipo.design", name: "设计", version: "1.1.0", size: 100}, "update");
    ack(page, "mipo.design");
    queue.poll(page);
    status(page, "mipo.design", "failed", 0);
    assert.equal(page.bundled.length, 1);
    assert.equal(page.bundled[0].appId, "mipo.design");
});
