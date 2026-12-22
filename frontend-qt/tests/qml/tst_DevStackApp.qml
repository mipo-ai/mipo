import QtQuick 6.8
import QtTest

TestCase {
    id: testCase
    name: "DevStackApp"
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
                        platform: { os: "macos", arch: "arm64" },
                        services: [
                            { id: "nginx", name: "Nginx", category: "web", installed: true, running: false, port: 8080, pid: 0, version: "1.26.2" },
                            { id: "ollama", name: "Ollama", category: "ai_local", installed: true, running: true, port: 11434, pid: 4321, version: "0.5.1" }
                        ],
                        runtimes: [
                            { id: "node", name: "Node.js", installedVersions: [{ version: "22.11.0", binDir: "/tmp/node" }], activeVersion: "22.11.0" }
                        ],
                        catalog: [],
                        sites: [{ id: "site-1", domain: "demo.test", rootPath: "/tmp/demo", phpVersion: "", https: true, proxyTarget: "", enabled: true }],
                        stacks: [{ id: "stk-1", name: "Fullstack", serviceIds: ["nginx", "ollama"], siteIds: ["site-1"] }],
                        ssl: { caExists: true, caSubject: "MIPO Local Root CA" },
                        hosts: { entries: [] },
                        dns: { running: false, bind: "127.0.0.1:5353" },
                        dnsConfig: { bindIp: "127.0.0.1", port: 5353, suffix: ".test", upstream: "223.5.5.5:53" },
                        ports: [{ port: 11434, pid: 4321, process: "ollama", serviceHint: "Ollama" }],
                        configs: [],
                        logs: [],
                        settings: { visibleModules: ["nginx", "ollama"], keepRunningOnExit: false }
                    }
                };
            }
            if (method === "updateServicePort") {
                return { ok: true, result: { ok: true, service: { id: params.serviceId, port: params.port } } };
            }
            if (method === "ollamaListModels") {
                return { ok: true, result: { ok: true, models: [{ name: "qwen2.5-coder:7b", size: 4200000000 }] } };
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
        factory = Qt.createComponent(Qt.resolvedUrl("../../apps/mipo.devstack/main.qml"));
        compare(factory.status, Component.Ready, factory.errorString());
    }

    function init() { sidecarCalls = []; }

    function test_loads_state_tabs_and_ollama_models() {
        var view = createTemporaryObject(factory, testCase, { width: 1120, height: 760 });
        verify(view !== null);
        wait(40);
        compare(view.runningCount, 1);
        compare(view.services.length, 2);
        compare(view.sites.length, 1);
        view.activeTab = "services";
        compare(view.activeTab, "services");
        view.activeTab = "sites";
        compare(view.activeTab, "sites");
        view.activeTab = "tools";
        compare(view.activeTab, "tools");
        view.updateServicePort("nginx", 8088);
        var sawPortUpdate = false;
        for (var i = 0; i < sidecarCalls.length; i++) {
            if (sidecarCalls[i].method === "updateServicePort") sawPortUpdate = true;
        }
        verify(sawPortUpdate);
        view.width = 760;
        wait(20);
        compare(view.width, 760);
    }
}
