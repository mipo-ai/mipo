import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";

export class MipoSdkError extends Error {
  constructor(code, errorCode, message, data = undefined) {
    super(`${errorCode} (${code}): ${message}`);
    this.name = "MipoSdkError";
    this.code = code;
    this.errorCode = errorCode;
    this.data = data;
  }
}

export function discoverSdkEndpoint() {
  const envEndpoint = (process.env.MIPO_SDK_ENDPOINT || "").trim();
  if (envEndpoint) return envEndpoint;

  let dataRoot = (process.env.MIPO_DATA_ROOT || "").trim();
  if (!dataRoot) {
    const home = os.homedir();
    if (process.platform === "darwin") {
      dataRoot = path.join(home, "Library", "Application Support", "MIPO", "MIPO AI Automation Platform");
    } else if (process.platform === "win32") {
      dataRoot = path.join(process.env.LOCALAPPDATA || path.join(home, "AppData", "Local"), "MIPO", "MIPO AI Automation Platform");
    } else {
      dataRoot = path.join(process.env.XDG_DATA_HOME || path.join(home, ".local", "share"), "MIPO", "MIPO AI Automation Platform");
    }
  }
  const discoveryPath = path.join(dataRoot, "platform", "sdk-endpoint.json");
  try {
    const doc = JSON.parse(fs.readFileSync(discoveryPath, "utf8"));
    return typeof doc.endpoint === "string" && doc.endpoint.trim() ? doc.endpoint.trim() : null;
  } catch {
    return null;
  }
}

function bindNamespaces(caller) {
  return {
    auth: {
      status: () => caller("mipo.auth.status", {}),
      permissions: () => caller("mipo.auth.permissions", {}),
    },
    memory: {
      create: (input) => caller("mipo.memory.create", input || {}),
      search: (input) => caller("mipo.memory.search", input || {}),
      recall: (input) => caller("mipo.memory.recall", input || {}),
      get: (id) => caller("mipo.memory.get", { id }),
      list: (input) => caller("mipo.memory.list", input || {}),
      update: (input) => caller("mipo.memory.update", input || {}),
      delete: (id) => caller("mipo.memory.delete", { id }),
    },
    agent: {
      list: () => caller("mipo.agent.list", {}),
      invoke: (input) => caller("mipo.agent.invoke", input || {}),
    },
    skills: {
      list: () => caller("mipo.skills.list", {}),
      search: (query) => caller("mipo.skills.search", { query }),
      get: (name) => caller("mipo.skills.get", { name }),
    },
    mcp: {
      listTools: () => caller("mipo.mcp.list_tools", {}),
      callTool: (name, args = {}) => caller("mipo.mcp.call_tool", { name, arguments: args }),
    },
    storage: {
      get: (key) => caller("mipo.storage.get", { key }),
      set: (key, value) => caller("mipo.storage.set", { key, value }),
      delete: (key) => caller("mipo.storage.delete", { key }),
      list: (prefix = "") => caller("mipo.storage.list", { prefix }),
    },
    sync: {
      status: () => caller("mipo.sync.status", {}),
      trigger: () => caller("mipo.sync.trigger", {}),
      pushState: (state) => caller("mipo.sync.push_state", { state }),
      pullState: () => caller("mipo.sync.pull_state", {}),
    },
    files: {
      dataDir: () => caller("mipo.files.data_dir", {}),
      list: (p = "") => caller("mipo.files.list", { path: p }),
      read: (p, encoding = "utf8") => caller("mipo.files.read", { path: p, encoding }),
      write: (p, content, encoding = "utf8") => caller("mipo.files.write", { path: p, content, encoding }),
      delete: (p) => caller("mipo.files.delete", { path: p }),
    },
    events: {
      subscribe: (topic) => caller("mipo.events.subscribe", { topic }),
      unsubscribe: (topic) => caller("mipo.events.unsubscribe", { topic }),
      publish: (topic, payload = {}) => caller("mipo.events.publish", { topic, payload }),
    },
    notifications: {
      send: (input) => caller("mipo.notifications.send", input || {}),
    },
    secrets: {
      get: (key) => caller("mipo.secrets.get", { key }),
      set: (key, value) => caller("mipo.secrets.set", { key, value }),
      delete: (key) => caller("mipo.secrets.delete", { key }),
      list: () => caller("mipo.secrets.list", {}),
    },
  };
}

export class MipoClient {
  constructor(socket, appId, timeoutMs = 15000) {
    this._socket = socket;
    this._timeoutMs = timeoutMs;
    this._nextId = 1;
    this._pending = new Map();
    this._eventListeners = new Set();
    this._buffer = "";
    this.appId = appId;
    this.connected = true;

    Object.assign(this, bindNamespaces((method, params) => this.call(method, params)));

    socket.setEncoding("utf8");
    socket.on("data", (chunk) => {
      this._buffer += chunk;
      let idx;
      while ((idx = this._buffer.indexOf("\n")) !== -1) {
        const line = this._buffer.slice(0, idx).trim();
        this._buffer = this._buffer.slice(idx + 1);
        if (!line) continue;
        let frame;
        try {
          frame = JSON.parse(line);
        } catch {
          continue;
        }
        if (frame.method === "mipo.event" && frame.id === undefined) {
          for (const listener of this._eventListeners) {
            try {
              listener(frame.params);
            } catch {}
          }
          continue;
        }
        const entry = this._pending.get(frame.id);
        if (!entry) continue;
        this._pending.delete(frame.id);
        clearTimeout(entry.timer);
        if (frame.error) {
          entry.reject(
            new MipoSdkError(
              frame.error.code ?? -32603,
              frame.error.data?.errorCode ?? "RPC_ERROR",
              frame.error.message ?? "Unknown SDK error",
              frame.error.data
            )
          );
        } else {
          entry.resolve(frame.result);
        }
      }
    });

    const failPending = (reason) => {
      this.connected = false;
      for (const [, entry] of this._pending) {
        clearTimeout(entry.timer);
        entry.reject(new MipoSdkError(-32099, "TRANSPORT_ERROR", reason));
      }
      this._pending.clear();
    };
    socket.on("close", () => failPending("MIPO SDK IPC connection closed"));
    socket.on("error", (err) => failPending(`MIPO SDK IPC error: ${err.message}`));
  }

  static async connect(options = {}) {
    const endpoint = (options.endpoint || discoverSdkEndpoint() || "").trim();
    const appId = (options.appId || process.env.MIPO_APP_ID || "").trim();
    const token = (options.token || process.env.MIPO_SDK_TOKEN || "").trim();
    if (!endpoint) throw new MipoSdkError(-32099, "TRANSPORT_ERROR", "MIPO SDK endpoint not found");
    if (!appId || !token) throw new MipoSdkError(-32001, "AUTH_REQUIRED", "appId and token are required");

    const socket = await new Promise((resolve, reject) => {
      const s = net.createConnection({ path: endpoint });
      const onError = (err) => reject(new MipoSdkError(-32099, "TRANSPORT_ERROR", err.message));
      s.once("error", onError);
      s.once("connect", () => {
        s.off("error", onError);
        resolve(s);
      });
    });

    const client = new MipoClient(socket, appId, options.timeoutMs || 15000);
    await client.call("mipo.auth.handshake", { app_id: appId, token });
    return client;
  }

  static async tryConnectFromEnv(options = {}) {
    try {
      return await MipoClient.connect(options);
    } catch (err) {
      if (err instanceof MipoSdkError && (err.errorCode === "TRANSPORT_ERROR" || err.errorCode === "AUTH_REQUIRED")) {
        return null;
      }
      throw err;
    }
  }

  call(method, params = {}) {
    if (!this.connected) {
      return Promise.reject(new MipoSdkError(-32099, "TRANSPORT_ERROR", "Client is disconnected"));
    }
    const id = this._nextId++;
    const payload = JSON.stringify({ jsonrpc: "2.0", id, method, params }) + "\n";
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this._pending.delete(id);
        reject(new MipoSdkError(-32098, "TIMEOUT", `SDK request timed out: ${method}`));
      }, this._timeoutMs);
      this._pending.set(id, { resolve, reject, timer });
      this._socket.write(payload, (err) => {
        if (err) {
          this._pending.delete(id);
          clearTimeout(timer);
          reject(new MipoSdkError(-32099, "TRANSPORT_ERROR", err.message));
        }
      });
    });
  }

  onEvent(handler) {
    this._eventListeners.add(handler);
    return () => this._eventListeners.delete(handler);
  }

  close() {
    this.connected = false;
    this._socket.end();
    this._socket.destroy();
  }
}

export function createWebBridgeClient(invoke) {
  return {
    call: invoke,
    ...bindNamespaces(invoke),
  };
}
