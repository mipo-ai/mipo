# MIPO Memory Intelligence Troubleshooting

## 1. Engine Shows `Basic` Even With a Valid License

Open **Review Center → Engines & License (`引擎与授权`)** or **Settings → License (`授权管理`)** to inspect the exact diagnostic state:

| Status Indicator | Cause & Resolution |
| --- | --- |
| `proEntitled = false` | No active `mipo.pro.perpetual` or contributor license is activated on this device. Activate your license key or import an offline certificate in **Settings → License**. |
| `proBinaryAvailable = false` | The optional external sidecar binary is not present in the application `providers/` directory (`Contents/Resources/providers/` on macOS, `providers/` alongside the executable on Linux/Windows). Reinstall the official desktop package, or verify custom `MIPO_MEMORY_INTEL_PROVIDER_BIN` path. |
| `manifestVerified = false` / `MANIFEST_*` error | The binary does not match `provider-manifest.json` (corrupted download, tampered executable, or unknown/revoked signing key). Re-download the official installer and verify `SHA256SUMS.txt`. |
| `SIDECAR_TIMEOUT` / process exit | Sidecar failed to reply within startup/RPC timeout (400 ms probe / 2500 ms operation) and Host safely fell back to Basic. Check file execute permissions (`chmod +x`) or OS Gatekeeper/antivirus quarantine. |

**Important**: MIPO automatically routes all requests to `BasicMemoryProvider` whenever Pro is unavailable—basic SQLite FTS5 search, MCP tools, and Vault saves continue working without interruption.

---

## 2. `CONCURRENT_MODIFICATION` Error When Reverting a Snapshot

**Symptom**: Clicking **撤销 (Undo)** on a governance snapshot displays:
> 检测到并发修改：部分目标记忆在应用后已被其他 Agent 更新 (`CONCURRENT_MODIFICATION`)

**Why this happens**: Host Governance records `post_apply_revisions` when applying a proposal. If another coding agent modified one of the affected memories *after* that proposal was applied, a normal undo refuses to silently overwrite newer work.

**How to resolve**:
1. Inspect the updated memory in **All Memories** to decide whether the newer edit should be kept.
2. If you intentionally want to roll back to the pre-proposal state anyway, click **强制撤销 (Force Revert)** on the snapshot and confirm inside the modal (`confirmedForce: true`).
3. Alternatively, leave the newer edit intact and run **全量智能扫描** again to re-evaluate the updated state.

---

## 3. Verifying Basic Engine FTS5 Search Performance

If you want to confirm basic retrieval operates cleanly without any external sidecar:
1. Run with `MIPO_MEMORY_INTEL_PROVIDER_BIN=none` (temporarily disables any sidecar for diagnostics).
2. Confirm **Review Center → Engines & License** reports `mipo.basic` (`tier: "basic"`, `protocol: "mipo.memory.intel.v1"`).
3. Test `memory.search` and `memory.recall` via **Adaptive Recall (`自适应召回`)** or MCP; SQLite FTS5 BM25 queries should return active memories immediately.

---

## 4. Provider Development & Verification Errors

When testing a custom third-party provider (`MIPO_MEMORY_INTEL_PROVIDER_BIN`):
- **`SIDECAR_SHA256_MISMATCH`**: Update `MIPO_MEMORY_INTEL_PROVIDER_SHA256` after rebuilding your binary, or unset it during unsigned local development if strict manifest enforcement is disabled.
- **`PROTOCOL_MISMATCH`**: Ensure `intel.capabilities` returns `"protocol": "mipo.memory.intel.v1"` and `"protocol_major": 1`.
- **Stdout pollution**: Providers MUST write only line-delimited JSON-RPC 2.0 responses to `stdout`. Send all diagnostic logs to `stderr`.
