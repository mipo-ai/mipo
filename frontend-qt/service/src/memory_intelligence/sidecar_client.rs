//! Generic JSON-RPC 2.0 over stdio SidecarMemoryProvider client.
//!
//! Security & privacy guarantees:
//! - Optional pinned SHA-256 integrity verification before spawning.
//! - Spawns external provider with `env_clear()` and a minimal offline-safe env:
//!   NEVER passes database paths, SQLCipher keys, master keys, or account tokens.
//! - Enforces `max_batch_records` and `max_body_chars` truncation plus
//!   `check_no_local_only_secrets` before sending any slice over stdio.
//! - Validates `intel.capabilities` protocol major version (`mipo.memory.intel.v1`)
//!   on connect; kills incompatible or unresponsive children cleanly so Host
//!   immediately falls back to `BasicMemoryProvider`.

use super::MemoryIntelligenceProvider;
use super::protocol::*;
use crate::license::{KeyState, KeyringEntry, canonical_json, license_keyring};
use crate::sync::local_ops::check_no_local_only_secrets;
use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use ring::signature::{ED25519, UnparsedPublicKey};
use serde::{Deserialize, Serialize};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::Duration;

pub const PROVIDER_MANIFEST_DOMAIN_V1: &[u8] = b"mipo-provider-manifest-v1\0";

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PlatformBinaryDigest {
    pub sha256: String,
    pub size_bytes: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderManifestPayload {
    pub schema_version: u32,
    pub provider_id: String,
    pub provider_version: String,
    pub protocol: String,
    pub protocol_major: u32,
    pub tier: String,
    pub issued_at: i64,
    #[serde(default)]
    pub platforms: BTreeMap<String, PlatformBinaryDigest>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignedProviderManifest {
    pub payload: ProviderManifestPayload,
    pub payload_canonical: String,
    pub signature: String,
    pub algorithm: String,
    pub key_id: String,
}

#[derive(Clone, Debug)]
pub struct SidecarConfig {
    pub binary_path: PathBuf,
    pub expected_sha256: Option<String>,
    pub signed_manifest: Option<SignedProviderManifest>,
    pub require_signed_manifest: bool,
    /// Expected tier (`"pro"` or `"third_party"`).
    pub tier: String,
    pub recall_timeout_ms: u64,
    pub analysis_timeout_ms: u64,
    pub max_batch_records: usize,
    pub max_body_chars: usize,
}

impl SidecarConfig {
    pub fn with_binary(binary_path: impl Into<PathBuf>) -> Self {
        Self {
            binary_path: binary_path.into(),
            expected_sha256: None,
            signed_manifest: None,
            require_signed_manifest: false,
            tier: "pro".to_owned(),
            recall_timeout_ms: 400,
            analysis_timeout_ms: 2_500,
            max_batch_records: 250,
            max_body_chars: 2_000,
        }
    }
}

pub fn load_signed_provider_manifest(path: &Path) -> Result<SignedProviderManifest, String> {
    let raw = std::fs::read_to_string(path)
        .map_err(|e| format!("MANIFEST_READ_ERROR: {e}"))?;
    serde_json::from_str::<SignedProviderManifest>(&raw)
        .map_err(|e| format!("MANIFEST_PARSE_ERROR: {e}"))
}

pub fn current_platform_key() -> String {
    let os = match std::env::consts::OS {
        "macos" => "macos",
        "windows" => "windows",
        _ => "linux",
    };
    let arch = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        _ => "x64",
    };
    format!("{os}-{arch}")
}

pub fn compute_file_sha256(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|e| format!("Failed to open provider binary: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).map_err(|e| format!("Failed to read provider binary: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(digest.len() * 2);
    for &b in digest.iter() {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    Ok(out)
}

/// Checks non-symlink regular file + safe permissions (not world-writable on Unix)
/// and optional SHA-256 digest before spawning a provider sidecar.
pub fn verify_binary_integrity(path: &Path, expected_sha256: Option<&str>) -> Result<(), String> {
    let sym_meta = std::fs::symlink_metadata(path)
        .map_err(|_| format!("PROVIDER_MISSING: binary not found at {}", path.display()))?;
    if sym_meta.file_type().is_symlink() {
        return Err(format!(
            "SYMLINK_FORBIDDEN: provider binary '{}' must not be a symlink",
            path.display()
        ));
    }
    if !sym_meta.is_file() {
        return Err(format!(
            "PROVIDER_MISSING: '{}' is not a regular file",
            path.display()
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = sym_meta.permissions().mode();
        if (mode & 0o002) != 0 {
            return Err(format!(
                "INSECURE_PERMISSIONS: provider binary '{}' is world-writable",
                path.display()
            ));
        }
    }
    if let Some(expected) = expected_sha256.map(str::trim).filter(|s| !s.is_empty()) {
        let actual = compute_file_sha256(path)?;
        if !actual.eq_ignore_ascii_case(expected) {
            return Err(format!(
                "INTEGRITY_MISMATCH: provider binary sha256 {actual} does not match expected {expected}"
            ));
        }
    }
    Ok(())
}

/// Cryptographically verify an Ed25519-signed provider manifest against trusted
/// keyring public keys and validate the on-disk binary's exact size & SHA-256.
pub fn verify_signed_provider_manifest_with_keys(
    manifest: &SignedProviderManifest,
    binary_path: &Path,
    platform_key: &str,
    keyring: &[KeyringEntry],
) -> Result<(), String> {
    if !manifest.algorithm.eq_ignore_ascii_case("ed25519") {
        return Err("MANIFEST_UNSUPPORTED_ALG: expected ed25519".to_owned());
    }
    let key_entry = keyring
        .iter()
        .find(|k| k.key_id == manifest.key_id)
        .ok_or_else(|| format!("MANIFEST_UNKNOWN_KEY: {}", manifest.key_id))?;
    if key_entry.state == KeyState::Revoked {
        return Err(format!("MANIFEST_KEY_REVOKED: {}", manifest.key_id));
    }
    let payload_val = serde_json::to_value(&manifest.payload)
        .map_err(|e| format!("MANIFEST_ENCODE_ERROR: {e}"))?;
    if canonical_json(&payload_val) != manifest.payload_canonical {
        return Err("MANIFEST_TAMPERED: canonical payload mismatch".to_owned());
    }
    let pk_bytes = B64
        .decode(key_entry.public_key_b64.trim())
        .map_err(|_| "MANIFEST_INVALID_PUBLIC_KEY".to_owned())?;
    let sig_bytes = B64
        .decode(manifest.signature.trim())
        .map_err(|_| "MANIFEST_INVALID_SIGNATURE_FORMAT".to_owned())?;
    let mut msg = Vec::with_capacity(PROVIDER_MANIFEST_DOMAIN_V1.len() + manifest.payload_canonical.len());
    msg.extend_from_slice(PROVIDER_MANIFEST_DOMAIN_V1);
    msg.extend_from_slice(manifest.payload_canonical.as_bytes());
    UnparsedPublicKey::new(&ED25519, &pk_bytes)
        .verify(&msg, &sig_bytes)
        .map_err(|_| "MANIFEST_SIGNATURE_INVALID".to_owned())?;

    if manifest.payload.protocol.trim() != PROTOCOL_VERSION
        || manifest.payload.protocol_major != PROTOCOL_MAJOR
    {
        return Err(format!(
            "MANIFEST_PROTOCOL_MISMATCH: {}",
            manifest.payload.protocol
        ));
    }
    let digest = manifest
        .payload
        .platforms
        .get(platform_key)
        .ok_or_else(|| format!("MANIFEST_PLATFORM_MISSING: {platform_key}"))?;
    verify_binary_integrity(binary_path, Some(&digest.sha256))?;
    let actual_size = std::fs::metadata(binary_path)
        .map_err(|e| format!("PROVIDER_STAT_ERROR: {e}"))?
        .len();
    if actual_size != digest.size_bytes {
        return Err(format!(
            "MANIFEST_SIZE_MISMATCH: binary size {actual_size} != expected {}",
            digest.size_bytes
        ));
    }
    Ok(())
}

pub fn verify_signed_provider_manifest(
    manifest: &SignedProviderManifest,
    binary_path: &Path,
    platform_key: &str,
) -> Result<(), String> {
    let keyring = license_keyring();
    verify_signed_provider_manifest_with_keys(manifest, binary_path, platform_key, &keyring)
}

type PendingMap = Arc<Mutex<HashMap<u64, mpsc::Sender<Result<Value, String>>>>>;

struct TransportInner {
    writer: Mutex<Box<dyn Write + Send>>,
    pending: PendingMap,
    next_id: AtomicU64,
    child: Mutex<Option<Child>>,
    _reader_thread: Option<thread::JoinHandle<()>>,
}

impl TransportInner {
    fn from_streams<R: BufRead + Send + 'static>(
        writer: Box<dyn Write + Send>,
        mut reader: R,
        child: Option<Child>,
    ) -> Self {
        let pending: PendingMap = Arc::new(Mutex::new(HashMap::new()));
        let pending_bg = Arc::clone(&pending);
        let handle = thread::spawn(move || {
            let mut line = String::new();
            loop {
                line.clear();
                match reader.read_line(&mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        let trimmed = line.trim();
                        if trimmed.is_empty() {
                            continue;
                        }
                        let Ok(frame) = serde_json::from_str::<Value>(trimmed) else {
                            continue;
                        };
                        let Some(id) = frame.get("id").and_then(Value::as_u64) else {
                            continue;
                        };
                        let tx_opt = pending_bg
                            .lock()
                            .ok()
                            .and_then(|mut map| map.remove(&id));
                        let Some(tx) = tx_opt else {
                            continue;
                        };
                        if let Some(err) = frame.get("error") {
                            let msg = err
                                .get("message")
                                .and_then(Value::as_str)
                                .unwrap_or("Sidecar RPC error")
                                .to_owned();
                            let _ = tx.send(Err(msg));
                        } else {
                            let _ = tx.send(Ok(frame.get("result").cloned().unwrap_or(Value::Null)));
                        }
                    }
                }
            }
            if let Ok(mut map) = pending_bg.lock() {
                for (_, tx) in map.drain() {
                    let _ = tx.send(Err("PROVIDER_EOF: sidecar stream closed".to_owned()));
                }
            }
        });

        Self {
            writer: Mutex::new(writer),
            pending,
            next_id: AtomicU64::new(1),
            child: Mutex::new(child),
            _reader_thread: Some(handle),
        }
    }

    fn kill_child(&self) {
        if let Ok(mut guard) = self.child.lock()
            && let Some(mut ch) = guard.take()
        {
            let _ = ch.kill();
            let _ = ch.wait();
        }
    }

    fn is_alive(&self) -> bool {
        let Ok(mut guard) = self.child.lock() else {
            return false;
        };
        match guard.as_mut() {
            Some(ch) => matches!(ch.try_wait(), Ok(None)),
            // None = in-memory stream transport in unit tests
            None => true,
        }
    }

    fn call_raw(&self, method: &str, params: Value, timeout: Duration) -> Result<Value, String> {
        check_no_local_only_secrets(&params)
            .map_err(|e| format!("PRIVACY_BLOCKED: {e}"))?;

        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        {
            let mut map = self
                .pending
                .lock()
                .map_err(|_| "PROVIDER_LOCK_POISONED".to_owned())?;
            map.insert(id, tx);
        }

        let frame = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        });
        let encoded = serde_json::to_string(&frame)
            .map_err(|e| format!("ENCODE_ERROR: {e}"))?;

        {
            let mut w = self
                .writer
                .lock()
                .map_err(|_| "PROVIDER_WRITER_LOCKED".to_owned())?;
            if let Err(err) = writeln!(w, "{encoded}").and_then(|_| w.flush()) {
                if let Ok(mut map) = self.pending.lock() {
                    map.remove(&id);
                }
                self.kill_child();
                return Err(format!("PROVIDER_WRITE_ERROR: {err}"));
            }
        }

        match rx.recv_timeout(timeout) {
            Ok(outcome) => outcome,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if let Ok(mut map) = self.pending.lock() {
                    map.remove(&id);
                }
                self.kill_child();
                Err(format!(
                    "PROVIDER_TIMEOUT: {method} exceeded {}ms",
                    timeout.as_millis()
                ))
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                if let Ok(mut map) = self.pending.lock() {
                    map.remove(&id);
                }
                self.kill_child();
                Err(format!("PROVIDER_DISCONNECTED during {method}"))
            }
        }
    }
}

impl Drop for TransportInner {
    fn drop(&mut self) {
        if let Ok(mut w) = self.writer.lock() {
            let shutdown = json!({
                "jsonrpc": "2.0",
                "id": self.next_id.fetch_add(1, Ordering::Relaxed),
                "method": "sidecar.shutdown",
                "params": {},
            });
            let _ = writeln!(w, "{shutdown}");
            let _ = w.flush();
        }
        self.kill_child();
    }
}

pub struct SidecarMemoryProvider {
    config: SidecarConfig,
    caps: ProviderCapabilities,
    transport: TransportInner,
}

impl SidecarMemoryProvider {
    pub fn is_alive(&self) -> bool {
        self.transport.is_alive()
    }

    /// Verifies optional binary SHA-256 integrity, spawns the provider with a
    /// cleared minimal offline environment, and completes `intel.capabilities`
    /// version negotiation.
    pub fn spawn(config: SidecarConfig) -> Result<Self, String> {
        verify_binary_integrity(&config.binary_path, config.expected_sha256.as_deref())?;
        if let Some(ref manifest) = config.signed_manifest {
            verify_signed_provider_manifest(manifest, &config.binary_path, &current_platform_key())?;
        } else if config.require_signed_manifest {
            return Err("MANIFEST_REQUIRED: signed provider manifest is missing".to_owned());
        }

        let mut cmd = Command::new(&config.binary_path);
        cmd.env_clear();
        for key in ["PATH", "LANG", "LC_ALL", "SYSTEMROOT", "WINDIR"] {
            if let Ok(val) = std::env::var(key) {
                cmd.env(key, val);
            }
        }
        cmd.env("MIPO_INTEL_OFFLINE", "1");
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("PROVIDER_SPAWN_FAILED: {e}"))?;
        let stdin: ChildStdin = child
            .stdin
            .take()
            .ok_or_else(|| "PROVIDER_NO_STDIN".to_owned())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "PROVIDER_NO_STDOUT".to_owned())?;

        Self::from_transport(config, Box::new(stdin), BufReader::new(stdout), Some(child))
    }

    /// Builds a `SidecarMemoryProvider` over arbitrary byte streams (used directly
    /// for in-memory protocol handshake, timeout, and crash unit tests).
    pub(crate) fn from_transport<R: BufRead + Send + 'static>(
        config: SidecarConfig,
        writer: Box<dyn Write + Send>,
        reader: R,
        child: Option<Child>,
    ) -> Result<Self, String> {
        let transport = TransportInner::from_streams(writer, reader, child);
        let handshake_ms = config.analysis_timeout_ms.max(500);
        let caps_val = transport.call_raw(
            METHOD_CAPABILITIES,
            json!({ "expected_protocol": PROTOCOL_VERSION, "expected_major": PROTOCOL_MAJOR }),
            Duration::from_millis(handshake_ms),
        )?;
        let caps: ProviderCapabilities = serde_json::from_value(caps_val)
            .map_err(|e| format!("PROTOCOL_INVALID_CAPABILITIES: {e}"))?;
        if !is_compatible_protocol(&caps) {
            return Err(format!(
                "PROTOCOL_VERSION_MISMATCH: expected {PROTOCOL_VERSION} (major {PROTOCOL_MAJOR}), got {} (major {})",
                caps.protocol, caps.protocol_major
            ));
        }
        Ok(Self {
            config,
            caps,
            transport,
        })
    }

    fn bound_slice(&self, slice: &MemorySlice) -> MemorySlice {
        let mut bounded = slice.clone();
        if self.config.max_body_chars > 0 {
            bounded.body = slice.body.chars().take(self.config.max_body_chars).collect();
        }
        bounded
    }

    fn bound_slices(&self, list: &[MemorySlice]) -> Vec<MemorySlice> {
        let limit = if self.config.max_batch_records == 0 {
            list.len()
        } else {
            self.config.max_batch_records
        };
        list.iter()
            .take(limit)
            .map(|m| self.bound_slice(m))
            .collect()
    }

    fn call_typed<Req: Serialize, Res: DeserializeOwned>(
        &self,
        method: &str,
        req: &Req,
        timeout_ms: u64,
    ) -> Result<Res, String> {
        let params = serde_json::to_value(req).map_err(|e| format!("ENCODE_ERROR: {e}"))?;
        let raw = self
            .transport
            .call_raw(method, params, Duration::from_millis(timeout_ms.max(20)))?;
        serde_json::from_value(raw).map_err(|e| format!("DECODE_ERROR ({method}): {e}"))
    }
}

impl MemoryIntelligenceProvider for SidecarMemoryProvider {
    fn capabilities(&self) -> ProviderCapabilities {
        self.caps.clone()
    }

    fn capture_analyze(&self, req: &CaptureAnalyzeRequest) -> Result<CaptureAnalyzeResponse, String> {
        let mut bounded = req.clone();
        if self.config.max_body_chars > 0 {
            bounded.body = req.body.chars().take(self.config.max_body_chars).collect();
        }
        self.call_typed(METHOD_CAPTURE_ANALYZE, &bounded, self.config.analysis_timeout_ms)
    }

    fn deduplicate(&self, req: &DeduplicateRequest) -> Result<DeduplicateResponse, String> {
        let bounded = DeduplicateRequest {
            candidate: self.bound_slice(&req.candidate),
            existing: self.bound_slices(&req.existing),
        };
        self.call_typed(METHOD_DEDUPLICATE, &bounded, self.config.analysis_timeout_ms)
    }

    fn propose_merge(&self, req: &ProposeMergeRequest) -> Result<ProposeMergeResponse, String> {
        let bounded = ProposeMergeRequest {
            project: req.project.clone(),
            memories: self.bound_slices(&req.memories),
            max_proposals: req.max_proposals,
        };
        self.call_typed(METHOD_PROPOSE_MERGE, &bounded, self.config.analysis_timeout_ms)
    }

    fn detect_conflict(&self, req: &DetectConflictRequest) -> Result<DetectConflictResponse, String> {
        let bounded = DetectConflictRequest {
            project: req.project.clone(),
            memories: self.bound_slices(&req.memories),
            max_proposals: req.max_proposals,
        };
        self.call_typed(METHOD_DETECT_CONFLICT, &bounded, self.config.analysis_timeout_ms)
    }

    fn rank_recall(&self, req: &RankRecallRequest) -> Result<RankRecallResponse, String> {
        let bounded = RankRecallRequest {
            query: req.query.clone(),
            project: req.project.clone(),
            task_kind: req.task_kind.clone(),
            agent: req.agent.clone(),
            anchors: req.anchors.clone(),
            top_k: req.top_k,
            token_budget: req.token_budget,
            candidates: self.bound_slices(&req.candidates),
        };
        self.call_typed(METHOD_RANK_RECALL, &bounded, self.config.recall_timeout_ms)
    }

    fn evaluate_memory(&self, req: &EvaluateMemoryRequest) -> Result<EvaluateMemoryResponse, String> {
        let bounded = EvaluateMemoryRequest {
            memories: self.bound_slices(&req.memories),
            now_ms: req.now_ms,
        };
        self.call_typed(METHOD_EVALUATE_MEMORY, &bounded, self.config.analysis_timeout_ms)
    }

    fn extract_experience(
        &self,
        req: &ExtractExperienceRequest,
    ) -> Result<ExtractExperienceResponse, String> {
        self.call_typed(METHOD_EXTRACT_EXPERIENCE, req, self.config.analysis_timeout_ms)
    }

    fn evaluate_outcome(&self, req: &EvaluateOutcomeRequest) -> Result<EvaluateOutcomeResponse, String> {
        self.call_typed(METHOD_EVALUATE_OUTCOME, req, self.config.analysis_timeout_ms)
    }

    fn suggest_skill(&self, req: &SuggestSkillRequest) -> Result<SuggestSkillResponse, String> {
        self.call_typed(METHOD_SUGGEST_SKILL, req, self.config.recall_timeout_ms)
    }

    fn evolve_skill(&self, req: &EvolveSkillRequest) -> Result<EvolveSkillResponse, String> {
        let bounded = EvolveSkillRequest {
            project: req.project.clone(),
            experiences: self.bound_slices(&req.experiences),
            existing_skills: req.existing_skills.clone(),
        };
        self.call_typed(METHOD_EVOLVE_SKILL, &bounded, self.config.analysis_timeout_ms)
    }
}
