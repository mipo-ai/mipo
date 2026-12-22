import QtQuick 6.8
import QtTest

TestCase {
    id: testCase
    name: "OpenStoreApp"
    when: windowShown
    width: 1120
    height: 760

    property var sidecarCalls: []
    property QtObject sidecarManager: QtObject {
        signal reply(string reqId, string appId, string method, bool ok, var result, string errCode, string errMsg)
        signal eventReceived(string appId, string eventName, var payload)

        function call(appId, method, params, timeoutMs) {
            testCase.sidecarCalls.push({ appId: appId, method: method, params: params || ({}) });
            if (method === "getState") {
                return {
                    ok: true,
                    result: {
                        ok: true,
                        platform: "macos-arm64",
                        curated: [
                            { id: "obsidian-git", name: "Logseq", repoSlug: "logseq/logseq", forge: "github", category: "productivity", summary: "Knowledge base" }
                        ],
                        forges: [{ id: "github", name: "GitHub", kind: "github", baseUrl: "https://api.github.com", enabled: true, hasToken: false }],
                        tracked: [],
                        settings: { mirror: { mode: "direct", customPrefix: "", useSystemProxy: true }, platformOverride: "", includePrereleases: false }
                    }
                };
            }
            if (method === "parseRepoInput") {
                return { ok: true, forge: "codeberg", forgeBaseUrl: "https://codeberg.org/api/v1", repoSlug: "org/tool" };
            }
            if (method === "fetchReleases") {
                return {
                    ok: true,
                    result: {
                        ok: true,
                        releases: [
                            { tagName: "v0.10.9", name: "Release 0.10.9", recommendedAsset: { name: "Logseq-darwin-arm64.dmg", downloadUrl: "https://example.org/Logseq.dmg", sha256: "abc" }, assets: [] }
                        ]
                    }
                };
            }
            return { ok: true, result: { ok: true } };
        }
        function callAsync(appId, method, params) {
            var reqId = "req-" + (testCase.sidecarCalls.length + 1);
            var res = call(appId, method, params || ({}), 20000);
            var selfObj = this;
            Qt.callLater(function() {
                selfObj.reply(reqId, appId, method, Boolean(res && res.ok), res ? res.result : ({}), "", "");
            });
            return reqId;
        }
    }

    property var factory: null

    function initTestCase() {
        factory = Qt.createComponent(Qt.resolvedUrl("../../apps/mipo.openstore/main.qml"));
        compare(factory.status, Component.Ready, factory.errorString());
    }

    function init() { sidecarCalls = []; }

    function test_loads_discover_and_inspect_repo() {
        var view = createTemporaryObject(factory, testCase, { width: 1120, height: 760 });
        verify(view !== null);
        wait(40);
        compare(view.detectedPlatform, "macos-arm64");
        compare(view.discoverApps.length, 1);
        view.inspectRepo("https://codeberg.org/org/tool", "", "", "Tool", false);
        wait(40);
        compare(view.selectedRepoForge, "codeberg");
        compare(view.detailOpen, true);
        compare(view.selectedReleases.length, 1);
        view.activeTab = "installed";
        compare(view.activeTab, "installed");
    }
}
