import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';
const actions = {};
vm.runInNewContext(readFileSync(new URL('../qml/MainActions.js', import.meta.url), 'utf8').replace(/^\.pragma library\s*/, ''), actions);

function call({ signedIn = true, allowed = true, result = { ok: true, result: { text: 'private page' } } } = {}) {
  const calls = [], records = [], invoked = [];
  const ctx = {
    memoryBridge: { call: (...args) => calls.push(args) },
    aiOperationZone: { recordExternalAiAction: (...args) => records.push(args) },
    appRegistry: {
      isAppActionAllowedForAgent: () => allowed,
      appAiPermissionForAgent: () => 'deny',
      invokeAppAction: (...args) => { invoked.push(args); return result; },
    },
  };
  actions.handleAppsMcpCall({ signedIn }, ctx, 'relay', { id: 1, _mipoAgent: 'agent', method: 'tools/call', params: { name: 'apps.invoke', arguments: { app_id: 'mipo.chromium', action: 'browser.type', arguments: { text: 'private input' } } } });
  return { reply: calls.find(entry => entry[0] === 'mcp.device.reply')[1].reply, records, invoked };
}

test('host dispatches allowed browser action while redacting activity details', () => {
  const { reply, records, invoked } = call();
  assert.equal(reply.result.isError, false);
  assert.match(reply.result.content[0].text, /private page/);
  assert.equal(invoked.length, 1);
  assert.doesNotMatch(JSON.stringify(records), /private input|private page/);
});
test('host rejects signed-out and denied browser actions before dispatch', () => {
  for (const [options, code] of [[{signedIn: false}, 'MIPO_SIGNED_OUT'], [{allowed: false}, 'APP_AI_DENIED']]) {
    const { reply, invoked } = call(options);
    assert.equal(invoked.length, 0);
    assert.match(reply.result.content[0].text, new RegExp(code));
  }
});
test('host preserves the app error code', () => {
  const { reply } = call({ result: { ok: false, errorCode: 'APP_CONTROL_OFFLINE', message: 'offline' } });
  assert.match(reply.result.content[0].text, /^APP_CONTROL_OFFLINE:/);
});
test('local fixed MCP calls (local-*) work without account login while enforcing per-app permissions', () => {
  const calls = [], invoked = [];
  const ctx = {
    memoryBridge: { call: (...args) => calls.push(args) },
    aiOperationZone: { recordExternalAiAction: () => {} },
    appRegistry: {
      isAppActionAllowedForAgent: () => true,
      appAiPermissionForAgent: () => 'allow',
      invokeAppAction: (...args) => { invoked.push(args); return { ok: true, result: { ok: true } }; },
    },
  };
  actions.handleAppsMcpCall({ signedIn: false }, ctx, 'local-7', {
    id: 2,
    _mipoAgent: 'antigravity',
    method: 'tools/call',
    params: { name: 'apps.invoke', arguments: { app_id: 'mipo.design', action: 'canvas.list', arguments: {} } },
  });
  const reply = calls.find(entry => entry[0] === 'mcp.device.reply')[1].reply;
  assert.equal(reply.result.isError, false);
  assert.equal(invoked.length, 1);
});

test('BrowserHook snapshot is compact, deduplicates unchanged DOM, and supports selector readPage', () => {
  const hookLib = {};
  vm.runInNewContext(readFileSync(new URL('../apps/mipo.browser/BrowserHook.js', import.meta.url), 'utf8').replace(/^\.pragma library\s*/, ''), hookLib);
  const longText = 'Alpha   Beta   \n\n\n   ' + 'x'.repeat(2500);
  const fakeEl = {
    tagName: 'BUTTON',
    type: 'button',
    innerText: 'Submit Form',
    getBoundingClientRect: () => ({ left: 10, top: 20, width: 100, height: 30 }),
    getAttribute: (k) => (k === 'data-mipo-ref' ? 'e1' : ''),
    setAttribute: () => {},
  };
  const scopedEl = { innerText: 'Scoped   section\n\n\nonly' };
  const sandbox = {
    window: { addEventListener: () => {} },
    document: {
      title: 'Test Page',
      readyState: 'complete',
      body: { innerText: longText },
      querySelectorAll: (sel) => (sel.includes('button') ? [fakeEl] : []),
      querySelector: (sel) => (sel === '#main' ? scopedEl : null),
    },
    location: { href: 'https://example.test/page' },
    innerWidth: 1280,
    innerHeight: 800,
    scrollX: 0,
    scrollY: 0,
    getComputedStyle: () => ({ display: 'block', visibility: 'visible', opacity: '1' }),
    XMLHttpRequest: null,
  };
  vm.runInNewContext(hookLib.hookBootstrapScript(), sandbox);
  assert.equal(sandbox.window.__mipo.__v, 3);

  const first = sandbox.window.__mipo.snapshot({});
  assert.equal(first.elements.length, 1);
  assert.equal('rect' in first.elements[0], false);
  assert.ok(first.text.length <= 1500);

  const second = sandbox.window.__mipo.snapshot({});
  assert.equal(second.unchanged, true);

  const forced = sandbox.window.__mipo.snapshot({ force: true, include_rect: true });
  assert.equal(forced.unchanged, undefined);
  assert.deepEqual({ ...forced.elements[0].rect }, { x: 10, y: 20, w: 100, h: 30 });

  const scoped = sandbox.window.__mipo.readPage('#main', 4000);
  assert.equal(scoped.text, 'Scoped section\n\nonly');
});

test('BrowserMcpEngine open_tab reuses existing AI sandbox tab with identical normalized URL', () => {
  const engine = {};
  vm.runInNewContext(readFileSync(new URL('../apps/mipo.browser/BrowserMcpEngine.js', import.meta.url), 'utf8').replace(/^\.pragma library\s*/, ''), engine);
  const completed = [];
  let createdCount = 0;
  const rows = [{ tabId: 'tab_ai_1', windowId: 'win_ai', url: 'https://example.test/dash', title: 'Dash', isBlank: false, isPrivate: false, aiGroup: true }];
  const fakeBrowser = {
    aiStopped: false,
    aiPaused: false,
    aiSandboxMode: true,
    pendingMcpOps: {},
    nextPrivateWinSeq: 1,
    describeMcpAction: () => 'open',
    createOneShot: () => ({ triggered: { connect: () => {} }, start: () => {} }),
    normalizeUrl: (u) => String(u || '').trim().replace(/\/+$/, ''),
    hostOf: () => 'example.test',
    tabSnapshotObj: (i) => ({ tab_id: rows[i].tabId, url: rows[i].url, title: rows[i].title }),
    activateTab: () => {},
    createTab: () => { createdCount++; return 'tab_new'; },
    completeMcpText: (_req, _rpc, _tool, _started, _host, _meta, payload) => completed.push(payload),
    failMcpCall: (_req, _rpc, _tool, _started, _host, _meta, code, msg) => { throw new Error(code + ': ' + msg); },
  };
  engine.executeTool({ browser: fakeBrowser, tabsModel: { count: rows.length, get: (i) => rows[i] } }, 'r1', 1, 'browser.open_tab', { url: 'https://example.test/dash/' });
  assert.equal(createdCount, 0);
  assert.equal(completed.length, 1);
  assert.equal(completed[0].reused, true);
  assert.equal(completed[0].tab_id, 'tab_ai_1');
});
