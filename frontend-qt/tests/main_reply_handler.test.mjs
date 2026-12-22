import assert from "node:assert/strict";
import fs from "node:fs";
import test from "node:test";
import vm from "node:vm";

const handler = {};
vm.runInNewContext(fs.readFileSync(new URL("../qml/MainReplyHandler.js", import.meta.url), "utf8")
    .replace(/^\.pragma library\s*/, ""), handler);

function windowFixture() {
    return {
        busy: true, updateRestartPending: true, updateExitStarted: false, exits: 0,
        hostResults: {"app.update.status": {state: "ready_to_restart", updatedAt: 1000, verified: true}},
        exitApplication() { this.exits++; },
        notify() {}
    };
}

test("a successful restart acknowledgement without a timestamp exits once", () => {
    const window = windowFixture();
    handler.handleReply(window, {}, 1, "app.update.restart", {restarting: true, scriptPath: "/unused"});
    handler.handleReply(window, {}, 1, "app.update.restart", {restarting: true, scriptPath: "/unused"});
    assert.equal(window.exits, 1);
    assert.equal(window.updateRestartPending, false);
    assert.equal(window.hostResults["app.update.status"].state, "restarting");
});

test("a delayed poll cannot roll back a successful restart", () => {
    const window = windowFixture();
    handler.handleReply(window, {}, 1, "app.update.restart", {restarting: true});
    handler.handleReply(window, {}, 2, "app.update.status", {state: "ready_to_restart", updatedAt: Date.now() + 1000});
    assert.equal(window.hostResults["app.update.status"].state, "restarting");
    assert.equal(window.exits, 1);
});

test("an installer launch failure keeps the app running and permits a retry", () => {
    const window = windowFixture();
    handler.handleUpdateFailure(window, "app.update.restart", "UPDATE_LAUNCH_FAILED", "Cannot start installer");
    assert.equal(window.exits, 0);
    assert.equal(window.updateRestartPending, false);
    assert.equal(window.hostResults["app.update.status"].verified, true);
    assert.equal(window.hostResults["app.update.status"].state, "ready_to_restart");
    assert.equal(window.hostResults["app.update.status"].errorCode, "UPDATE_LAUNCH_FAILED");
});

test("an invalid staged package does not exit or retain restart readiness", () => {
    const window = windowFixture();
    handler.handleUpdateFailure(window, "app.update.restart", "UPDATE_NOT_STAGED", "Package incomplete");
    assert.equal(window.exits, 0);
    assert.equal(window.hostResults["app.update.status"].state, "failed");
    assert.equal(window.hostResults["app.update.status"].verified, false);
});

test("older ordinary update status replies are still ignored", () => {
    const window = windowFixture();
    handler.handleReply(window, {}, 1, "app.update.status", {state: "available", updatedAt: 900});
    assert.equal(window.hostResults["app.update.status"].state, "ready_to_restart");
});

test("background install replies do not clear another operation's busy state", () => {
    for (const method of ["apps.marketplace.install.start", "apps.marketplace.status", "apps.marketplace.cancel"]) {
        const window = windowFixture();
        handler.handleReply(window, {}, 1, method, {});
        assert.equal(window.busy, true, method);
    }
});

test("via sync restore, merge, and import force-refresh memory graph, tasks, and skills", () => {
    for (const method of ["sync.via.restore", "sync.via.merge", "sync.via.import_file"]) {
        const calls = [];
        const refreshCalls = [];
        const skillCalls = [];
        const taskCalls = [];
        const trayCalls = [];
        const window = {
            busy: true,
            syncingCloud: true,
            hostResults: {},
            lastHostMethod: "",
            notify() {},
            refreshMemory(force) { refreshCalls.push(force); },
            loadSkills(force) { skillCalls.push(force); },
            loadTasks(force) { taskCalls.push(force); },
            refreshTodayTraySummary(force) { trayCalls.push(force); },
        };
        const ctx = {
            memoryBridge: { call(m, p) { calls.push([m, p]); } }
        };
        handler.handleReply(window, ctx, 1, method, {applied: 2054, pulled: 2054, pushed: 0, channel: "cloud"});
        assert.deepEqual(refreshCalls, [true], `${method} must force-refresh memory`);
        assert.deepEqual(skillCalls, [true], `${method} must force-refresh skills`);
        assert.deepEqual(taskCalls, [true], `${method} must force-refresh tasks`);
        assert.deepEqual(trayCalls, [true], `${method} must force-refresh tray summary`);
    }
});

test("vault.location.set refreshes location, sync status, and memory", () => {
    const calls = [];
    const refreshCalls = [];
    const window = {
        busy: true,
        hostResults: {},
        lastHostMethod: "",
        notify() {},
        refreshMemory(force) { refreshCalls.push(force); },
    };
    const ctx = { memoryBridge: { call(m) { calls.push(m); } } };
    handler.handleReply(window, ctx, 1, "vault.location.set", {currentDir: "D:/MipoVault"});
    assert.ok(calls.includes("vault.location.get"));
    assert.ok(calls.includes("sync.status"));
    assert.deepEqual(refreshCalls, [true]);
});

test("AI memory save directory setting lives inside SettingsLocalAppsCard (Apps & Startup) and not SettingsVaultSyncCard", () => {
    const appsCard = fs.readFileSync(new URL("../qml/SettingsLocalAppsCard.qml", import.meta.url), "utf8");
    assert.match(appsCard, /AI 记忆保存目录/);
    assert.match(appsCard, /vault\.location\.get/);
    assert.match(appsCard, /vault\.location\.set/);
    const syncCardUrl = new URL("../qml/SettingsVaultSyncCard.qml", import.meta.url);
    if (fs.existsSync(syncCardUrl)) {
        const syncCard = fs.readFileSync(syncCardUrl, "utf8");
        assert.doesNotMatch(syncCard, /AI 记忆保存目录/);
        assert.doesNotMatch(syncCard, /vault\.location\.set/);
    }
});

test("app.update.check available triggers automatic background download and exit-pending failure still exits cleanly", () => {
    const calls = [];
    const window = {
        busy: true,
        standaloneMode: false,
        isOfflineEdition: false,
        updateRestartPending: false,
        updateExitStarted: false,
        exitPendingAfterUpdate: false,
        lastIdleAutoRestartFailAt: 0,
        finishedExits: 0,
        hostResults: {},
        lastHostMethod: "",
        notify() {},
        finishExitApplication() { this.finishedExits++; }
    };
    const ctx = { memoryBridge: { call(m, p) { calls.push([m, p]); } } };

    handler.handleReply(window, ctx, 1, "app.update.check", {
        state: "available",
        updateAvailable: true,
        latestVersion: "4.1.3",
        updatedAt: Date.now()
    });
    assert.ok(calls.some(([m]) => m === "app.update.install"), "available update must trigger immediate auto-download");

    // If user clicked Quit while update was staged and restart RPC fails, app must still quit cleanly
    window.exitPendingAfterUpdate = true;
    window.updateRestartPending = true;
    handler.handleUpdateFailure(window, "app.update.restart", "UPDATE_LAUNCH_FAILED", "spawn failed");
    assert.equal(window.finishedExits, 1);
    assert.equal(window.exitPendingAfterUpdate, false);
    assert.ok(window.lastIdleAutoRestartFailAt > 0);
});

test("dev.* Branch Radar and Work Summary replies populate hostResults and lastHostMethod", () => {
    const window = windowFixture();
    const scanPayload = { ok: true, repos: [], totals: { branches: 2, unmerged: 1 } };
    const summaryPayload = { ok: true, totals: { commits: 3 }, templates: { daily_weekly: "# Summary" } };
    handler.handleReply(window, {}, 10, "dev.branches.scan", scanPayload);
    assert.equal(window.lastHostMethod, "dev.branches.scan");
    assert.deepEqual(window.hostResults["dev.branches.scan"], scanPayload);
    handler.handleReply(window, {}, 11, "dev.summary.generate", summaryPayload);
    assert.equal(window.lastHostMethod, "dev.summary.generate");
    assert.deepEqual(window.hostResults["dev.summary.generate"], summaryPayload);
});

test("task.begin / task.finish preserve structured task progress and AgentMeta recognizes WorkBuddy", () => {
    const agentMeta = {};
    vm.runInNewContext(fs.readFileSync(new URL("../qml/AgentMeta.js", import.meta.url), "utf8")
        .replace(/^\.pragma library\s*/, ""), agentMeta);
    assert.equal(agentMeta.canonicalId("WorkBuddy"), "workbuddy");
    assert.equal(agentMeta.canonicalId("workbuddy-ai"), "workbuddy");
    assert.equal(agentMeta.displayName("workbuddy"), "WorkBuddy");

    const tasks = [];
    const window = {
        busy: true,
        activePage: "memory.tasks",
        hostResults: {},
        lastHostMethod: "",
        selectedTask: null,
        notify() {},
        invalidateTaskPages() {},
        loadTasks() {},
        loadRecords() {},
        rebuildGraph() {},
        refreshTodayTraySummary() {}
    };
    const ctx = {
        GraphLoad: { consume() { return false; } },
        PagedRequests: { consume() { return false; } },
        taskEditor: { open: true, projectDraft: "demo-workspace", titleDraft: "Short", goalDraft: "Short", detailsDraft: "Details", kindDraft: "feature" },
        MemoryState: {
            putTask(win, task) {
                tasks.push(task);
                win.selectedTask = task;
            }
        }
    };
    const begunTask = {
        task_id: "t-wb-1",
        project: "demo-workspace",
        title: "Implement WorkBuddy task gate",
        details: "Enforce task.begin before task.list and render step progress.",
        steps: [
            { index: 1, title: "Add gate", status: "in_progress", note: "" },
            { index: 2, title: "Update UI", status: "pending", note: "" }
        ],
        current_step: "Add gate",
        progress_percent: 12,
        source_agent: "workbuddy",
        state: "pending"
    };
    handler.handleReply(window, ctx, 20, "memory.call:task.begin", { task_id: "t-wb-1", task: begunTask });
    assert.equal(window.selectedTask.title, "Implement WorkBuddy task gate");
    assert.equal(window.selectedTask.details, begunTask.details);
    assert.equal(window.selectedTask.steps.length, 2);
    assert.equal(window.selectedTask.source_agent, "workbuddy");

    const finishedTask = Object.assign({}, begunTask, {
        state: "sedimented",
        progress_percent: 100,
        current_step: "Completed",
        receipt: { result: "passed" }
    });
    handler.handleReply(window, ctx, 21, "memory.call:task.finish", { result: "finished", receipt: { result: "passed" }, task: finishedTask });
    assert.equal(window.selectedTask.progress_percent, 100);
    assert.equal(window.selectedTask.state, "sedimented");
    assert.equal(tasks.length, 2);
});

test("task.finish row completion preserves selectedTask isolation, removes from running view, and refreshes silently", () => {
    const loadCalls = [];
    const removedIds = [];
    const putTasks = [];
    const window = {
        busy: true,
        activePage: "tasks.running",
        tasksPage: 2,
        hostResults: {},
        lastHostMethod: "",
        selectedTask: { task_id: "t-selected", title: "Expanded Task", state: "pending" },
        notify() {},
        invalidateTaskPages() {},
        loadTasks(force, page, silent) { loadCalls.push({ force, page, silent }); },
        loadRecords() {},
        rebuildGraph() {},
        refreshTodayTraySummary() {}
    };
    const ctx = {
        GraphLoad: { consume() { return false; } },
        PagedRequests: { consume() { return false; } },
        taskEditor: { open: false },
        MemoryState: {
            putTask(win, task) { putTasks.push(task); },
            removeTask(win, taskId) { removedIds.push(taskId); }
        }
    };

    handler.handleReply(window, ctx, 30, "memory.call:task.finish", {
        result: "finished",
        task: { task_id: "t-row-2", state: "sedimented", progress_percent: 100 }
    });
    assert.deepEqual(removedIds, ["t-row-2"]);
    assert.equal(window.selectedTask.task_id, "t-selected");
    assert.deepEqual(loadCalls, [{ force: true, page: 2, silent: true }]);

    window.activePage = "tasks.overview";
    handler.handleReply(window, ctx, 31, "memory.call:task.finish", {
        result: "finished",
        task: { task_id: "t-row-3", state: "sedimented", progress_percent: 100 }
    });
    assert.equal(putTasks.length, 1);
    assert.equal(putTasks[0].title, undefined, "unselected row completion must not copy selectedTask fields");
});

test("PagedRequests.consume normalizes Qt6 QVariantList (V4Sequence) non-Array sequences to JS Arrays", () => {
    const paged = {};
    vm.runInNewContext(
        fs.readFileSync(new URL("../qml/PagedRequests.js", import.meta.url), "utf8")
            .replace(/^\.pragma library\s*/, ""),
        paged
    );
    const seq = {
        0: { task_id: "t-v4seq", title: "Qt6 V4Sequence Task", state: "pending" },
        length: 1
    };
    assert.equal(Array.isArray(seq), false);

    const owner = {
        tasks: [],
        tasksTotal: 0,
        tasksLoading: true,
        tasksLoaded: false,
        pagedRequests: {
            req1: { kind: "tasks", tool: "center.tasks", field: "tasks", page: 0, pageSize: 20, singlePage: true }
        },
        rebuildGraph() {}
    };
    const handled = paged.consume(owner, "req1", { tasks: seq, total: 1 });
    assert.equal(handled, true);
    assert.equal(Array.isArray(owner.tasks), true);
    assert.equal(owner.tasks.length, 1);
    assert.equal(owner.tasks[0].task_id, "t-v4seq");
    assert.equal(owner.tasksTotal, 1);
    assert.equal(owner.tasksLoading, false);
});
