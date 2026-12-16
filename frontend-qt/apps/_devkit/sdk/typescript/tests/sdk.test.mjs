import assert from "node:assert/strict";
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { MipoClient, MipoSdkError, createWebBridgeClient } from "../index.mjs";

test("TypeScript SDK connects over Unix socket/pipe, calls namespaces, receives events, and fails cleanly offline", async () => {
  const endpoint =
    process.platform === "win32"
      ? `\\\\.\\pipe\\mipo-ts-sdk-test-${process.pid}`
      : path.join(os.tmpdir(), `mipo-ts-sdk-test-${process.pid}.sock`);

  if (process.platform !== "win32" && fs.existsSync(endpoint)) {
    fs.unlinkSync(endpoint);
  }

  // Offline standalone check when MIPO is not running
  const offline = await MipoClient.tryConnectFromEnv({
    endpoint,
    appId: "com.mipo.concat",
    token: "a".repeat(64),
  });
  assert.equal(offline, null);

  const server = net.createServer((socket) => {
    let buf = "";
    socket.setEncoding("utf8");
    socket.on("data", (chunk) => {
      buf += chunk;
      let idx;
      while ((idx = buf.indexOf("\n")) !== -1) {
        const line = buf.slice(0, idx).trim();
        buf = buf.slice(idx + 1);
        if (!line) continue;
        const req = JSON.parse(line);
        if (req.method === "mipo.auth.handshake") {
          socket.write(JSON.stringify({ jsonrpc: "2.0", id: req.id, result: { ok: true, appId: req.params.app_id } }) + "\n");
        } else if (req.method === "mipo.memory.create") {
          socket.write(JSON.stringify({ jsonrpc: "2.0", id: req.id, result: { id: "m-100", source: "local" } }) + "\n");
        } else if (req.method === "mipo.secrets.set") {
          socket.write(JSON.stringify({
            jsonrpc: "2.0",
            id: req.id,
            error: { code: -32003, message: "Permission denied: secrets.app", data: { errorCode: "PERMISSION_DENIED" } },
          }) + "\n");
        } else if (req.method === "mipo.events.publish") {
          socket.write(JSON.stringify({
            jsonrpc: "2.0",
            method: "mipo.event",
            params: { topic: req.params.topic, source: "com.mipo.concat", payload: req.params.payload, timestamp: Date.now() },
          }) + "\n");
          socket.write(JSON.stringify({ jsonrpc: "2.0", id: req.id, result: { ok: true, delivered: 1 } }) + "\n");
        }
      }
    });
  });

  await new Promise((resolve) => server.listen(endpoint, resolve));
  try {
    const client = await MipoClient.connect({
      endpoint,
      appId: "com.mipo.concat",
      token: "a".repeat(64),
    });
    const received = [];
    client.onEvent((ev) => received.push(ev));

    const mem = await client.memory.create({ type: "preference", content: "1080p MP4" });
    assert.equal(mem.id, "m-100");

    await assert.rejects(
      () => client.secrets.set("api", "secret"),
      (err) => err instanceof MipoSdkError && err.errorCode === "PERMISSION_DENIED"
    );

    const pub = await client.events.publish("render.done", { file: "out.mp4" });
    assert.equal(pub.delivered, 1);
    assert.equal(received.length, 1);
    assert.equal(received[0].topic, "render.done");
    assert.equal(received[0].payload.file, "out.mp4");

    client.close();
  } finally {
    await new Promise((resolve) => server.close(resolve));
    if (process.platform !== "win32" && fs.existsSync(endpoint)) {
      fs.unlinkSync(endpoint);
    }
  }
});

test("createWebBridgeClient wraps restricted JS bridge cleanly", async () => {
  const calls = [];
  const bridge = createWebBridgeClient(async (method, params) => {
    calls.push({ method, params });
    return { ok: true };
  });
  await bridge.storage.set("theme", "dark");
  assert.deepEqual(calls, [{ method: "mipo.storage.set", params: { key: "theme", value: "dark" } }]);
});
