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
