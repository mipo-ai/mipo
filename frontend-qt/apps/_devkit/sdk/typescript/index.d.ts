export interface MipoClientOptions {
  endpoint?: string;
  appId?: string;
  token?: string;
  timeoutMs?: number;
}

export interface MipoMemoryCreateInput {
  type?: "preference" | "fact" | "decision" | "task" | "case" | "handoff" | "experience";
  kind?: string;
  title?: string;
  content?: string;
  body?: string;
  project?: string;
  importance?: number;
  source?: string;
}

export interface MipoEventFrame {
  topic: string;
  source: string;
  payload: unknown;
  timestamp: number;
}

export class MipoSdkError extends Error {
  code: number;
  errorCode: string;
  data?: Record<string, unknown>;
}

export function discoverSdkEndpoint(): string | null;

export class MipoClient {
  readonly appId: string;
  readonly connected: boolean;

  static connect(options?: MipoClientOptions): Promise<MipoClient>;
  static tryConnectFromEnv(options?: MipoClientOptions): Promise<MipoClient | null>;

  call<T = Record<string, unknown>>(method: string, params?: Record<string, unknown>): Promise<T>;
  onEvent(handler: (event: MipoEventFrame) => void): () => void;
  close(): void;

  readonly auth: {
    status(): Promise<Record<string, unknown>>;
    permissions(): Promise<Record<string, unknown>>;
  };
  readonly memory: {
    create(input: MipoMemoryCreateInput): Promise<Record<string, unknown>>;
    search(input: { query: string; limit?: number; project?: string }): Promise<Record<string, unknown>>;
    recall(input: Record<string, unknown>): Promise<Record<string, unknown>>;
    get(id: string): Promise<Record<string, unknown>>;
    list(input?: Record<string, unknown>): Promise<Record<string, unknown>>;
    update(input: Record<string, unknown>): Promise<Record<string, unknown>>;
    delete(id: string): Promise<Record<string, unknown>>;
  };
  readonly agent: {
    list(): Promise<Record<string, unknown>>;
    invoke(input: { agent: string; prompt: string; context?: Record<string, unknown> }): Promise<Record<string, unknown>>;
  };
  readonly skills: {
    list(): Promise<Record<string, unknown>>;
    search(query: string): Promise<Record<string, unknown>>;
    get(name: string): Promise<Record<string, unknown>>;
  };
  readonly mcp: {
    listTools(): Promise<Record<string, unknown>>;
    callTool(name: string, args?: Record<string, unknown>): Promise<Record<string, unknown>>;
  };
  readonly storage: {
    get(key: string): Promise<Record<string, unknown>>;
    set(key: string, value: unknown): Promise<Record<string, unknown>>;
    delete(key: string): Promise<Record<string, unknown>>;
    list(prefix?: string): Promise<Record<string, unknown>>;
  };
  readonly sync: {
    status(): Promise<Record<string, unknown>>;
    trigger(): Promise<Record<string, unknown>>;
    pushState(state: Record<string, unknown>): Promise<Record<string, unknown>>;
    pullState(): Promise<Record<string, unknown>>;
  };
  readonly files: {
    dataDir(): Promise<Record<string, unknown>>;
    list(path?: string): Promise<Record<string, unknown>>;
    read(path: string, encoding?: "utf8" | "base64"): Promise<Record<string, unknown>>;
    write(path: string, content: string, encoding?: "utf8" | "base64"): Promise<Record<string, unknown>>;
    delete(path: string): Promise<Record<string, unknown>>;
  };
  readonly events: {
    subscribe(topic: string): Promise<Record<string, unknown>>;
    unsubscribe(topic: string): Promise<Record<string, unknown>>;
    publish(topic: string, payload?: unknown): Promise<Record<string, unknown>>;
  };
  readonly notifications: {
    send(input: { title: string; body?: string; level?: "info" | "success" | "warning" | "error" }): Promise<Record<string, unknown>>;
  };
  readonly secrets: {
    get(key: string): Promise<Record<string, unknown>>;
    set(key: string, value: string): Promise<Record<string, unknown>>;
    delete(key: string): Promise<Record<string, unknown>>;
    list(): Promise<Record<string, unknown>>;
  };
}

export function createWebBridgeClient(invoke: (method: string, params?: Record<string, unknown>) => Promise<unknown>): {
  call: (method: string, params?: Record<string, unknown>) => Promise<unknown>;
  auth: MipoClient["auth"];
  memory: MipoClient["memory"];
  agent: MipoClient["agent"];
  skills: MipoClient["skills"];
  mcp: MipoClient["mcp"];
  storage: MipoClient["storage"];
  sync: MipoClient["sync"];
  files: MipoClient["files"];
  events: MipoClient["events"];
  notifications: MipoClient["notifications"];
  secrets: MipoClient["secrets"];
};
