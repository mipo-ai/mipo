# MIPO Platform SDK IPC Protocol (v1 / MAPS v3)

All independent applications (native binaries, Web apps via restricted bridge, background CLI/daemons, and `mipo-app-runtime` apps) communicate with `MIPO Security Host` (`mipo-memory-host`) strictly through **JSON-RPC 2.0 over newline-delimited JSON (NDJSON)** on local IPC.

## Transport

| OS | Transport | Discovery |
| --- | --- | --- |
| macOS | Unix Domain Socket (`0600` owner-only) | `<MIPO_PLATFORM_DIR>/sdk-endpoint.json` (`MIPO_SDK_ENDPOINT`) |
| Linux | Unix Domain Socket (`0600` owner-only) | `<MIPO_PLATFORM_DIR>/sdk-endpoint.json` (`MIPO_SDK_ENDPOINT`) |
| Windows | Named Pipe (`\\.\pipe\mipo-platform-sdk-<hash>`) | `<MIPO_PLATFORM_DIR>/sdk-endpoint.json` (`MIPO_SDK_ENDPOINT`) |
| Web Apps | Restricted `window.mipo` bridge backed by `mipo-app-runtime` | Injected by runtime |

## Authentication & Default-Deny Permissions

1. Every connection must start with `mipo.auth.handshake` passing `{ "app_id": "...", "token": "<per-app token>" }`, OR include `"auth": { "app_id": "...", "token": "..." }` on each request.
2. Per-app tokens and granted permissions live in `<MIPO_PLATFORM_DIR>/app-grants.json` (owner-only `0600`).
3. **Default-Deny**: Every permission defaults to denied unless explicitly granted by the user or platform grant record.
4. **Hard Boundaries**: No SDK method ever returns vault master keys, SQLCipher database paths/keys, raw cloud session tokens, or another app's private storage/secrets.

## Namespaces & Required Permissions

| Method Prefix | Methods | Required Permission |
| --- | --- | --- |
| `mipo.auth` | `handshake`, `status`, `permissions` | None (valid app token) |
| `mipo.memory` | `create`, `search`, `recall`, `get`, `list`, `update`, `delete` | `memory.read` / `memory.write` / `memory.delete` |
| `mipo.agent` | `list`, `invoke` | `agent.invoke` |
| `mipo.skills` | `list`, `search`, `get` | `skills.read` |
| `mipo.mcp` | `list_tools`, `call_tool` | `mcp.invoke` |
| `mipo.storage` | `get`, `set`, `delete`, `list` | `storage.local` |
| `mipo.sync` | `status`, `trigger`, `push_state`, `pull_state` | `sync.app_data` |
| `mipo.files` | `data_dir`, `list`, `read`, `write`, `delete` | `files.user_selected` or `files.app_data` |
| `mipo.events` | `subscribe`, `unsubscribe`, `publish` | `events.subscribe` / `events.publish` |
| `mipo.notifications` | `send` | `notifications.send` |
| `mipo.secrets` | `get`, `set`, `delete`, `list` | `secrets.app` |

## Frame Format

Request:
```json
{"jsonrpc":"2.0","id":1,"method":"mipo.memory.create","params":{"kind":"preference","title":"Video Export","body":"User prefers 1080p MP4 export"}}
```

Success Response:
```json
{"jsonrpc":"2.0","id":1,"result":{"id":"...","source":"local"}}
```

Error Response:
```json
{"jsonrpc":"2.0","id":1,"error":{"code":-32003,"message":"Permission denied: memory.write","data":{"errorCode":"PERMISSION_DENIED","permission":"memory.write"}}}
```

Event Push (subscribed clients):
```json
{"jsonrpc":"2.0","method":"mipo.event","params":{"topic":"memory.changed","source":"mipo.concat","payload":{}}}
```
