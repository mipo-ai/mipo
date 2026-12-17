# MIPO Memory Intelligence Upgrade & Rollback Guide

## 1. Upgrading to v4.4.0

1. **Optional Backup Before Upgrading**:
   - Export your local workspace in **Settings → Storage & Export** (writes an open portable backup), or copy your encrypted Vault directory while MIPO is closed.
2. **Install v4.4.0**:
   - **macOS**: Open the new `.dmg` and drag **MIPO HUB** into `/Applications` (replacing the previous bundle).
   - **Linux**: Install the new `.deb` (`sudo dpkg -i MIPO-HUB-4.5.0-linux-x64.deb`) or extract the portable `.zip`.
   - **Windows**: Run `MIPO-HUB-4.5.0-windows-x64-Setup.exe` (automatically closes running background host processes before updating) or extract the portable `.zip`.
3. **Zero-Migration Compatibility**:
   - All existing v4.3.x SQLCipher memories, tasks, anchors, MCP tokens, offline certificates, and `SKILL.md` libraries remain intact.
   - New governance metadata tables (`memory_proposals`, `memory_revision_snapshots`, recall feedback history) are initialized cleanly on first launch without mutating existing memory rows.
   - Existing valid `mipo.pro.perpetual` and eligible contributor licenses unlock **Pro Engine** automatically with no re-purchase or subscription required.

---

## 2. Reversing Individual Memory Governance Changes

Every consolidation (`merge`), conflict resolution (`temporal_supersede`, `contradiction`, `keep_both`), archive, or skill evolution change applied through **Review Center** creates a `RevisionSnapshot` beforehand:

1. Open **Review Center (`审查中心`) → Operation History (`操作历史`)** (or the History toggle inside Consolidation / Conflict tabs).
2. Locate the snapshot corresponding to the operation and click **撤销 (Undo)**.
3. Host Governance restores every affected memory record's exact pre-apply content and status inside a single SQLite transaction, verifying revision CAS to avoid clobbering concurrent agent edits.

---

## 3. Disabling or Uninstalling Pro Engine Safely

- Disabling `pro`, clearing `MIPO_MEMORY_INTEL_PROVIDER_BIN`, or reverting an expired/deactivated license **never** locks or hides local data:
  - Previously consolidated records remain standard `active` memories in SQLCipher.
  - Historical superseded versions remain queryable (`status = "historical"`).
  - Basic Engine (`BasicMemoryProvider` + FTS5 BM25) handles all capture, recall, MCP, and governance operations seamlessly.

---

## 4. Rolling Back Application Versions Safely

If you ever need to downgrade MIPO Desktop after trying v4.4.0:
1. Close MIPO HUB completely (ensure `mipo-ai-host` is stopped).
2. Optionally revert any unwanted recent proposals via **Review Center → Operation History** before downgrading.
3. Reinstall the prior version package (`.dmg`, `.deb`, or `Setup.exe`). Open-format Vault records remain backward-readable by prior v4.3.x releases.
4. For Linux `.deb` package rollbacks, either `sudo apt install ./MIPO-HUB-<prev>-linux-x64.deb --allow-downgrades` or remove/reinstall the package (user Vault data in `$HOME` is untouched by package removal).
