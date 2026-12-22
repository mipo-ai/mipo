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
      appById: (id) => ({ id }),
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
  assert.equal(sandbox.window.__mipo.__v, 7);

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

test('BrowserMcpEngine execute_script returns values for IIFEs, bare expressions, trailing semicolons, and return statements', () => {
  const engine = {};
  vm.runInNewContext(readFileSync(new URL('../apps/mipo.browser/BrowserMcpEngine.js', import.meta.url), 'utf8').replace(/^\.pragma library\s*/, ''), engine);
  const rows = [{ tabId: 'tab_ai_1', windowId: 'win_ai', url: 'https://example.test/page', title: 'Page', isBlank: false, isPrivate: false, aiGroup: true }];
  function evalUserScript(scriptText) {
    let out = null;
    const fakeBrowser = {
      aiStopped: false,
      aiPaused: false,
      aiSandboxMode: true,
      webViewSupported: true,
      webViewByTabId: { tab_ai_1: { mock: true } },
      pendingMcpOps: {},
      describeMcpAction: () => 'exec',
      createOneShot: () => ({ triggered: { connect: () => {} }, start: () => {} }),
      resolveTargetTabId: () => 'tab_ai_1',
      findTabIndex: () => 0,
      hostOf: () => 'example.test',
      runViewScript: (_view, bodyJs, cb) => {
        try {
          const val = vm.runInNewContext('(function(){' + bodyJs + '})()', { document: { title: 'BiliTest' } });
          cb({ ok: true, value: val });
        } catch (err) {
          cb({ ok: false, error: err.message });
        }
      },
      completeMcpText: (_req, _rpc, _tool, _started, _host, _meta, payload) => { out = payload; },
      failMcpCall: (_req, _rpc, _tool, _started, _host, _meta, code, msg) => { throw new Error(code + ': ' + msg); },
    };
    engine.executeTool({ browser: fakeBrowser, tabsModel: { count: 1, get: () => rows[0] } }, 'r_exec', 1, 'browser.execute_script', { script: scriptText });
    return JSON.parse(JSON.stringify(out));
  }

  assert.deepEqual(evalUserScript('(() => ({ a: 1, t: document.title }))()'), { ok: true, result: { a: 1, t: 'BiliTest' } });
  assert.deepEqual(evalUserScript('JSON.stringify((() => { const x = 2; return { x }; })())'), { ok: true, result: '{"x":2}' });
  assert.deepEqual(evalUserScript('(function(){ return 42; })();'), { ok: true, result: 42 });
  assert.deepEqual(evalUserScript('document.title'), { ok: true, result: 'BiliTest' });
  assert.deepEqual(evalUserScript('var x = 10; return x * 3;'), { ok: true, result: 30 });
  assert.deepEqual(evalUserScript('var y = 7; y + 5;'), { ok: true, result: 12 });
});

test('compact browser.action and apps.capabilities dispatch cleanly with redaction', () => {
  const calls = [], records = [], invoked = [];
  const ctx = {
    memoryBridge: { call: (...args) => calls.push(args) },
    aiOperationZone: { recordExternalAiAction: (...args) => records.push(args) },
    appRegistry: {
      appById: (id) => ({ id }),
      isAppActionAllowedForAgent: () => true,
      appAiPermissionForAgent: () => 'allow',
      invokeAppAction: (...args) => { invoked.push(args); return { ok: true, result: { ok: true, secret: 'token_val' } }; },
      listAppAiCapabilitiesForAgent: () => ([
        {
          id: 'mipo.design',
          name: 'Design',
          scope: 'apps',
          installed: true,
          permission: 'allow',
          actions: [
            { id: 'canvas.list', access: 'read', input_schema: { properties: { limit: { type: 'integer' } }, required: [] } },
            { id: 'canvas.draw', access: 'write', input_schema: { properties: { x: { type: 'number' } }, required: ['x'] } },
          ],
        },
        {
          id: 'mipo.secret',
          name: 'Denied App',
          scope: 'apps',
          installed: true,
          permission: 'deny',
          actions: [{ id: 'x', access: 'read', input_schema: {} }],
        },
      ]),
    },
  };

  actions.handleAppsMcpCall({ signedIn: true }, ctx, 'relay-1', {
    id: 10,
    _mipoAgent: 'codex',
    method: 'tools/call',
    params: { name: 'browser.action', arguments: { action: 'type', args: { text: 'private_secret_input' } } },
  });
  const browserReply = calls.find(e => e[0] === 'mcp.device.reply' && e[1].id === 'relay-1')[1].reply;
  assert.equal(browserReply.result.isError, false);
  assert.equal(invoked.length, 1);
  assert.equal(invoked[0][0], 'mipo.chromium');
  assert.equal(invoked[0][1], 'browser.type');
  assert.equal(invoked[0][2].text, 'private_secret_input');
  assert.doesNotMatch(JSON.stringify(records), /private_secret_input|token_val/);

  actions.handleAppsMcpCall({ signedIn: true }, ctx, 'relay-2', {
    id: 11,
    _mipoAgent: 'codex',
    method: 'tools/call',
    params: { name: 'apps.capabilities', arguments: { app_id: 'mipo.design' } },
  });
  const capReply = calls.find(e => e[0] === 'mcp.device.reply' && e[1].id === 'relay-2')[1].reply;
  assert.equal(capReply.result.isError, false);
  const capParsed = JSON.parse(capReply.result.content[0].text);
  assert.equal(capParsed.apps.length, 1);
  assert.equal(capParsed.apps[0].app_id, 'mipo.design');
  assert.deepEqual(capParsed.apps[0].actions[1].params, ['x*']);
});
