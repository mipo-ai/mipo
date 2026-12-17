# MIPO Memory Intelligence Protocol (`mipo.memory.intel.v1`)

`mipo.memory.intel.v1` is the open, versioned provider interface separating **MIPO Open Core** (`BasicMemoryProvider`, SQLCipher encrypted Vault, Host write governance, and Desktop/MCP surfaces) from external or commercial intelligence engines (such as optional **Pro Engine** sidecars or third-party local providers).

## Core Architecture & Security Invariants

1. **Zero Vault / Master Key Exposure**: External providers communicate over line-delimited JSON-RPC 2.0 `stdio` inside an isolated child process (`env_clear()`, minimal safe environment, `MIPO_INTEL_OFFLINE=1`). SQLCipher database paths, encryption keys, master keys, and cloud auth tokens are never passed to providers.
2. **Minimal Data Slices**: Payloads use bounded `MemorySlice` DTOs (`body` truncated by `max_body_chars`) stripped of credential/secret fields before serialization.
3. **Host-Only Write Governance**: Providers return read-only rankings or structured `GovernanceProposal` records (`requires_approval`, `confidence`, `reason`, `evidence`, `conflict_type`, `relation_class`, `quality_score`). Only the Apache-2.0 Host validates state versions and writes to SQLCipher after recording a pre-mutation `RevisionSnapshot`.
4. **Atomic CAS, Non-Destructive History & Reversibility**:
   - Proposal application (`apply_proposal_with_choice`) validates pre-apply record revisions inside a SQLite transaction with Compare-And-Swap (`CONCURRENT_MODIFICATION` protection).
   - Accepted consolidations mark source records `status = "consolidated"` with complete provenance preserved in the consolidated record.
   - Temporal conflicts support choosing an active fact (`chosenActiveMemoryId`) while marking older versions `status = "historical"`, or preserving coexisting versions via `keep_both`.
   - `RevisionSnapshot` enables one-click revert (`memory.intel.snapshot.revert`), with explicit confirmation (`confirmedForce = true`) required before overwriting concurrent edits by another Agent.
5. **Graceful Automatic Fallback**: Missing binaries, signature/hash verification failures, protocol major mismatches, unlicensed commercial sidecars, timeouts, or process exits automatically fall back to `BasicMemoryProvider` (preserving SQLite FTS5 BM25 retrieval).
6. **Zero Data Lock-In**: All records, proposals, snapshots, and extracted skills use open JSON formats readable and exportable under `BasicMemoryProvider`.

---

## Provider Methods (`intel.*`)

| Method | Purpose | Extended v1 Highlights |
| --- | --- | --- |
| `intel.capabilities` | Protocol & capability handshake | Returns `protocol`, `protocol_major`, `provider_id`, `provider_version`, `tier`, `offline_only`, `supported_methods` |
| `intel.capture_analyze` | Pre-save quality & secret screening | Secret pattern blocking, thin-body warnings, normalized fingerprint, `estimated_quality` |
| `intel.deduplicate` | Pre-write duplicate / update verdict | Returns `verdict` (`NEW` \| `REINFORCE` \| `CORRECT`), `confidence`, `matched_id`, `matches`, `reason` |
| `intel.propose_merge` | Consolidated memory & skill clustering | Returns `GovernanceProposal[]` (`merge`, `archive_low_value`, `skill_draft`, `skill_update`) with `relation_class`, `quality_score` |
| `intel.detect_conflict` | Temporal & contradiction governance | Returns `GovernanceProposal[]` (`temporal_supersede`, `contradiction`) with `conflict_type`, `active_memory_id`, `evidence` |
| `intel.rank_recall` | Context- & budget-aware ranking | Accepts `query`, `project`, `task_kind`, `agent`, `anchors`, `top_k`, `token_budget`, `candidates`; returns `ranked[]` (`confidence_band`, `token_estimate`, `score_breakdown`), `filtered_out[]`, `total_tokens`, `budget_truncated` |
| `intel.evaluate_memory` | Memory health & staleness diagnostics | Returns per-memory `health_score`, diagnostic `flags`, and recommended actions |
| `intel.extract_experience` | Task completion lesson synthesis | Extracts durable lessons, decisions, and environment anchors from completed tasks |
| `intel.evaluate_outcome` | Task outcome evaluation | Classifies task verification state and generates recall feedback adjustments |
| `intel.suggest_skill` | Local skill matching | Matches active task query & anchors against local `SkillSlice[]` |
| `intel.evolve_skill` | Skill refinement proposal | Emits draft skill proposals requiring explicit user approval in Host |

---

## Signed Provider Manifest Schema (`provider-manifest.json`)

For production packaging, external providers placed in the `providers/` directory (macOS: `Contents/Resources/providers/`, Linux/Windows: `providers/`) can include a companion Ed25519-signed `provider-manifest.json` verified by Host before process spawn:

```json
{
  "payload": {
    "schemaVersion": 1,
    "providerId": "example.memory.provider",
    "providerVersion": "4.4.0",
    "protocol": "mipo.memory.intel.v1",
    "protocolMajor": 1,
    "tier": "third_party",
    "issuedAt": 1765900000,
    "platforms": {
      "macos-arm64": { "sha256": "<hex>", "sizeBytes": 535968 },
      "macos-x64": { "sha256": "<hex>", "sizeBytes": 0 },
      "linux-x64": { "sha256": "<hex>", "sizeBytes": 0 },
      "windows-x64": { "sha256": "<hex>", "sizeBytes": 0 }
    }
  },
  "payloadCanonical": "<sorted-key canonical JSON of payload>",
  "signature": "<base64 Ed25519 signature over b'mipo-provider-manifest-v1\\0' + payloadCanonical>",
  "algorithm": "ed25519",
  "keyId": "<trusted-keyring-key-id>"
}
```

Verification enforces:
1. `algorithm == "ed25519"` against a non-revoked public key in the trusted Host keyring.
2. Exact match between `payloadCanonical` and canonically re-serialized `payload`.
3. Valid Ed25519 signature over domain-separated bytes `b"mipo-provider-manifest-v1\0" || payloadCanonical`.
4. Protocol compatibility (`protocol == "mipo.memory.intel.v1"` and `protocolMajor == 1`).
5. Exact binary file `sizeBytes` and `sha256` digest match for the active host platform key (`macos-arm64`, `macos-x64`, `linux-x64`, `windows-x64`).

---

## Implementing & Loading a Custom Local Provider

Third-party developers can build any local engine conforming to `mipo.memory.intel.v1`:

1. Read line-delimited JSON-RPC 2.0 requests from `stdin` and write one JSON response per line to `stdout` (`{"jsonrpc":"2.0","id":<id>,"result":...}`).
2. Implement `intel.capabilities` reporting `"tier": "third_party"` and `"protocol": "mipo.memory.intel.v1"`, `"protocol_major": 1`.
3. Point MIPO Desktop / Host at your binary during development via:
   - `MIPO_MEMORY_INTEL_PROVIDER_BIN=/path/to/your-provider`
   - `MIPO_MEMORY_INTEL_PROVIDER_SHA256=<expected-hex>` (optional integrity check)
   - `MIPO_MEMORY_INTEL_PROVIDER_TIER=third_party`
4. Unknown or unimplemented methods can return JSON-RPC error `-32601` (`Method not found`) or degrade cleanly; Host will handle unsupported operations via `BasicMemoryProvider`.
