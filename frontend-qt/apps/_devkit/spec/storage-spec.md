# MIPO App Storage & Multi-Version Directory Specification (MAPS v3)

Application binaries/packages, per-account application data, and MIPO core memory vault data are strictly separated on disk.

## Directory Layout

Under the platform data root (`QStandardPaths::AppLocalDataLocation` or `MIPO_DATA_ROOT`):

```text
<MIPO_DATA_ROOT>/
├── platform/
│   ├── registry.json          # Platform registry & app version index
│   ├── app-grants.json        # Per-app capability tokens & default-deny permissions (0600)
│   ├── sdk-endpoint.json      # Active local IPC socket/pipe discovery metadata
│   └── platform-config/       # App enablement, launcher order, preferences
├── vault/                     # MIPO Security Host exclusive encrypted memory vault (never directly accessible to apps)
├── applications/
│   └── <app_id>/
│       ├── current.json       # Active version pointer, previous version, retained versions
│       ├── <version_a>/       # Immutable installed package files (manifest.json + assets + bin/qml)
│       └── <version_b>/       # Newer version installed alongside previous version
├── app-data/
│   └── <account_id>/          # Account-scoped namespace ("local" when signed out / standalone)
│       └── <app_id>/
│           ├── files/         # App-scoped files accessible via mipo.files
│           └── kv.json        # App-scoped structured storage via mipo.storage
├── downloads/                 # Verified .mipoapp package downloads
├── staging/                   # Atomic install/upgrade staging directories
└── logs/                      # Per-app stdout/stderr runtime logs
```

## Upgrade, Rollback & Uninstall Guarantees

1. **Upgrade (`1.0.0 -> 1.2.0`)**:
   - Stages and validates `1.2.0` under `staging/`, moves atomically to `applications/<app_id>/1.2.0/`, then atomically updates `applications/<app_id>/current.json`.
   - Retains up to 3 recent installed versions on disk; NEVER modifies or deletes `app-data/<account_id>/<app_id>/`.
2. **Rollback (`1.2.0 -> 1.0.0`)**:
   - Verifies `applications/<app_id>/1.0.0/` manifest integrity and atomically updates `current.json`'s `activeVersion` to `1.0.0`.
3. **Uninstall**:
   - Removes `applications/<app_id>/` and OS shortcuts.
   - Preserves `app-data/<account_id>/<app_id>/` unless `removeUserData=true` is explicitly requested.
   - NEVER touches MIPO's core memory vault.
4. **Legacy Migration**:
   - Existing pre-2.0 single-version installations under `apps/<app_id>/` are automatically migrated into `applications/<app_id>/<version>/` + `current.json` without losing settings or shortcuts.
