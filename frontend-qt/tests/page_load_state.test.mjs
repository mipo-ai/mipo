import assert from "node:assert/strict";
import fs from "node:fs";
import test from "node:test";
import vm from "node:vm";
const state = {};
vm.runInNewContext(fs.readFileSync(new URL("../qml/PageLoadState.js", import.meta.url), "utf8")
    .replace(/^\.pragma library\s*/, ""), state);
function fixture() { return {activePage: "memory.graph", pageLoadGeneration: 0, pageLoadRequests: {}}; }

test("loading waits for every foreground reply, including a failed request", () => {
    const window = fixture();
    state.begin(window, "one", "memory.call", {tool: "center.overview"});
    state.begin(window, "two", "memory.call", {tool: "memory.list"});
    state.complete(window, "one");
    assert.equal(state.loading(window), true);
    state.complete(window, "two");
    assert.equal(state.loading(window), false);
});
test("background polls and install jobs do not start a page overlay", () => {
    const window = fixture();
    for (const method of [
        "mcp.activity.read",
        "app.update.status",
        "apps.marketplace.status",
        "apps.marketplace.install.start",
        "apps.billing.snapshot",
        "remote.agent.status",
        "daemon.settings.set",
        "sync.trigger",
        "sync.parity",
        "sync.snapshot_restore",
        "dev.repos.list",
        "dev.branches.scan",
        "dev.summary.generate",
    ])
        state.begin(window, method, method, {});
    assert.equal(state.loading(window), false);
});
test("a stale reply from an older route or refresh cannot end the new load", () => {
    const window = fixture();
    state.begin(window, "old", "memory.info", {});
    window.activePage = "apps.market";
    state.reset(window);
    state.begin(window, "new", "apps.marketplace.catalog", {});
    state.complete(window, "old");
    assert.equal(state.loading(window), true);
    state.reset(window);
    state.begin(window, "refresh", "apps.marketplace.catalog", {});
    state.complete(window, "new");
    assert.equal(state.loading(window), true);
    state.complete(window, "refresh");
    assert.equal(state.loading(window), false);
});
