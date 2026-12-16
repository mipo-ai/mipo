# MIPO App Runtime, Package & Permission Specification (MAPS v3)

## Independent Execution Models

Every application runs in an **independent OS process**, separate from `mipo-memory-desktop`:

1. **`native`**: Standalone OS executable resolved from `platforms.<os>-<arch>.entry` (falling back to `platforms.any.entry` or `entry`). Launched directly via `AppRuntime` with standard MAPS v3 environment variables.
2. **`web`**: HTML/Vue/React package or remote HTTPS URL launched inside an independent `mipo-app-runtime` process with an isolated WebView and restricted `window.mipo` bridge.
3. **`background`**: Headless CLI, local service, or AI/data tool launched in a managed background process (`QProcess`) with log capture and optional `mipo-app-control-v1` stdio automation.
4. **`qml`**: External QML application package stored on disk under `applications/<app_id>/<version>/`, executed inside an independent `mipo-app-runtime` process — NEVER compiled into `mipo-memory-desktop`.

## Standard Environment Variables Injected on Launch

| Variable | Meaning |
| --- | --- |
| `MIPO_APP_ID` | Canonical `app_id` |
| `MIPO_APP_VERSION` | Active installed semantic version |
| `MIPO_APP_DIR` | Canonical path to `applications/<app_id>/<version>/` |
| `MIPO_APP_DATA_DIR` | Canonical path to `app-data/<account_id>/<app_id>/` |
| `MIPO_ACCOUNT_ID` | Active account identifier (`local` when signed out) |
| `MIPO_SDK_ENDPOINT` | Unix Domain Socket path or Windows Named Pipe path |
| `MIPO_SDK_TOKEN` | Per-app capability token (only when app has registered grants) |
| `MIPO_STANDALONE` | `"1"` when launched directly without MIPO Desktop |

## `.mipoapp` Package Layout

```text
<app_id>-<version>[-<os>-<arch>].mipoapp (standard deterministic ZIP)
├── manifest.json          # Canonical MAPS v3 manifest
├── mipo-app.json          # Optional backward-compatible v2 mirror
├── checksums.json         # SHA-256 checksums for every packaged file
├── assets/                # Icons / screenshots
├── bin/                   # Native executables (if type == native/background)
├── resources/             # App assets / QML / Web files
└── README.md
```

## Standalone & Decoupling Guarantees

- Adding a new application NEVER requires editing or recompiling `mipo-memory-desktop`.
- Apps with `"runtime": { "standalone": true, "requires_mipo": false }` operate core local features even when MIPO Desktop and `mipo-memory-host` are not running.
- When MIPO is running, apps connect optionally via the MIPO Platform SDK to access authorized AI memory, Agent, Skills, MCP, Storage, Sync, Notifications, and Secrets.
