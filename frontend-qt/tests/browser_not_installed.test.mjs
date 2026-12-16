import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';
const actions = {};
vm.runInNewContext(readFileSync(new URL('../qml/MainActions.js', import.meta.url), 'utf8').replace(/^\.pragma library\s*/, ''), actions);
test('uninstalled browser MCP requests return a native-tool fallback instead of MIPO_BROWSER_NOT_INSTALLED', () => {
  const calls = [];
  actions.handleAppsMcpCall(
    { signedIn: true },
    {
      memoryBridge: { call: (...args) => calls.push(args) },
      appRegistry: { appById: () => ({}) }
    },
    'relay-1',
    { id: 4, method: 'tools/call', params: { name: 'browser.element_click' } }
  );
  assert.equal(calls.length, 1);
  assert.equal(calls[0][0], 'mcp.device.reply');
  const reply = calls[0][1].reply;
  assert.equal(reply.result.isError, false);
  const parsed = JSON.parse(reply.result.content[0].text);
  assert.equal(parsed.installed, false);
  assert.equal(parsed.fallback_to_native, true);
  assert.doesNotMatch(reply.result.content[0].text, /MIPO_BROWSER_NOT_INSTALLED/);
});
test('uninstalled apps.invoke requests also return a native-tool fallback without error', () => {
  const calls = [];
  actions.handleAppsMcpCall(
    { signedIn: true },
    {
      memoryBridge: { call: (...args) => calls.push(args) },
      appRegistry: { appById: () => ({}) }
    },
    'relay-3',
    { id: 6, method: 'tools/call', params: { name: 'apps.invoke', arguments: { app_id: 'mipo.chromium', action: 'browser.open_tab', arguments: { url: 'https://example.com' } } } }
  );
  assert.equal(calls.length, 1);
  const reply = calls[0][1].reply;
  assert.equal(reply.result.isError, false);
  const parsed = JSON.parse(reply.result.content[0].text);
  assert.equal(parsed.installed, false);
  assert.equal(parsed.fallback_to_native, true);
});
test('signed-out requests preserve authentication error', () => {
  const calls = [];
  actions.handleAppsMcpCall({ signedIn: false }, { memoryBridge: { call: (...args) => calls.push(args) } }, 'relay-2', { id: 5, method: 'tools/call', params: { name: 'browser.open_tab' } });
  const deviceReply = calls.find((c) => c[0] === 'mcp.device.reply');
  const activityRecord = calls.find((c) => c[0] === 'mcp.activity.record');
  assert.ok(activityRecord && activityRecord[1].errorCode === 'MIPO_SIGNED_OUT');
  assert.match(deviceReply[1].reply.result.content[0].text, /MIPO_SIGNED_OUT/);
});
