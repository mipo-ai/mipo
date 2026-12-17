import QtQuick 6.8
import QtTest

TestCase {
    id: testCase
    name: "StreamTvApp"
    when: windowShown
    width: 1120
    height: 760

    property var sidecarCalls: []
    property string playedItemId: ""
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
                        playerUrl: "",
                        sources: [{ id: "src-1", name: "Sample", kind: "m3u", itemCount: 1 }],
                        items: [{ id: "ch-1", sourceId: "src-1", title: "Demo Channel", group: "Live", streamUrl: "https://example.org/live.m3u8" }],
                        favorites: [],
                        history: [],
                        currentItemId: testCase.playedItemId,
                        danmuSettings: { enabled: true, colorMode: "rainbow", fontSize: 22, opacity: 0.88, speedSec: 8.5, displayArea: 0.75 },
                        lanStatus: { running: false, url: "" }
                    }
                };
            }
            if (method === "playItem") {
                testCase.playedItemId = "ch-1";
                return { ok: true, result: { ok: true, itemId: "ch-1", title: "Demo Channel", streamUrl: "https://example.org/live.m3u8", altUrls: ["https://example.org/live.m3u8", "https://example.org/backup.m3u8"], playerUrl: "" } };
            }
            if (method === "setPlayerProxyMode") {
                return { ok: true, result: { ok: true, useStreamProxy: Boolean(params.enabled), playerUrl: "" } };
            }
            if (method === "queryVodSite") {
                return { ok: true, result: { ok: true, entries: [{ vodId: "1", title: "Sample Movie", year: "2026", episodes: [{ name: "HD", url: "https://example.org/m.m3u8", group: "HLS" }] }] } };
            }
            if (method === "toggleFavorite") {
                return { ok: true, result: { ok: true, favorited: true, favorites: [{ id: "ch-1", title: "Demo Channel" }] } };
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
        factory = Qt.createComponent(Qt.resolvedUrl("../../apps/mipo.streamtv/main.qml"));
        compare(factory.status, Component.Ready, factory.errorString());
    }

    function init() { sidecarCalls = []; playedItemId = ""; }

    function test_loads_channels_plays_and_favorites() {
        var view = createTemporaryObject(factory, testCase, { width: 1120, height: 760 });
        verify(view !== null);
        wait(40);
        compare(view.items.length, 1);
        view.playItem(view.items[0]);
        wait(40);
        compare(view.currentItemId, "ch-1");
        compare(view.activeTitle, "Demo Channel");
        view.toggleFavorite("ch-1");
        compare(view.favorites.length, 1);
        view.sendDanmu("Nice!", "#FFFFFF");
        view.setProxyMode(true);
        compare(view.useStreamProxy, true);
        view.queryVodSite("https://example.org/api.php/provide/vod/", "Sample", 1);
        wait(40);
        compare(view.vodResults.length, 1);
        var sawDanmu = false;
        for (var i = 0; i < sidecarCalls.length; i++) {
            if (sidecarCalls[i].method === "sendDanmu") sawDanmu = true;
        }
        verify(sawDanmu);
    }
}
