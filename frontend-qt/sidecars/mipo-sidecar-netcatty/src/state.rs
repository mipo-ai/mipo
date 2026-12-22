use super::crypto::CredentialCrypto;
use super::ssh::SshClientHandler;
use russh::client::Handle;
use russh_sftp::client::SftpSession;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::{Mutex, RwLock, broadcast, mpsc, oneshot};

pub enum SessionCommand {
    Write(Vec<u8>),
    Resize { cols: u16, rows: u16 },
    Interrupt,
    Close,
}

pub enum SessionKind {
    Local {
        cwd: Option<String>,
    },
    Ssh {
        handle: Arc<Handle<SshClientHandler>>,
        remote_ssh_version: Option<String>,
        _hostname: String,
    },
    Telnet,
}

pub struct SessionEntry {
    pub cmd_tx: mpsc::UnboundedSender<SessionCommand>,
    pub kind: SessionKind,
}

pub struct SftpEntry {
    pub sftp: Arc<SftpSession>,
    pub _handle: Option<Arc<Handle<SshClientHandler>>>,
}

pub struct PortForwardEntry {
    pub tunnel_id: String,
    pub rule_id: Option<String>,
    pub kind: String,
    pub local_port: u16,
    pub status: String,
    pub error: Option<String>,
    pub revision: u64,
    pub updated_at: i64,
    pub stop_tx: Option<oneshot::Sender<()>>,
}

pub struct AppState {
    pub token: String,
    pub web_dir: PathBuf,
    pub _data_dir: PathBuf,
    pub temp_dir: PathBuf,
    pub crypto: CredentialCrypto,
    pub ws_tx: broadcast::Sender<Value>,
    pub sessions: RwLock<HashMap<String, SessionEntry>>,
    pub sftp_sessions: RwLock<HashMap<String, Arc<SftpEntry>>>,
    pub port_forwards: RwLock<HashMap<String, PortForwardEntry>>,
    pub pf_epoch: String,
    pub pf_revision: AtomicU64,
    pub pending_prompts: Mutex<HashMap<String, oneshot::Sender<Value>>>,
    pub cancelled_transfers: RwLock<HashSet<String>>,
    pub staged_uploads: RwLock<HashMap<String, PathBuf>>,
}

impl AppState {
    pub fn new(token: String, web_dir: PathBuf, data_dir: PathBuf) -> anyhow::Result<Self> {
        let temp_dir = data_dir.join("temp");
        std::fs::create_dir_all(&temp_dir)?;
        let crypto = CredentialCrypto::load_or_create(&data_dir)?;
        let (ws_tx, _) = broadcast::channel(4096);
        Ok(Self {
            token,
            web_dir,
            _data_dir: data_dir,
            temp_dir,
            crypto,
            ws_tx,
            sessions: RwLock::new(HashMap::new()),
            sftp_sessions: RwLock::new(HashMap::new()),
            port_forwards: RwLock::new(HashMap::new()),
            pf_epoch: uuid::Uuid::new_v4().to_string(),
            pf_revision: AtomicU64::new(1),
            pending_prompts: Mutex::new(HashMap::new()),
            cancelled_transfers: RwLock::new(HashSet::new()),
            staged_uploads: RwLock::new(HashMap::new()),
        })
    }

    pub fn emit(&self, event: Value) {
        let _ = self.ws_tx.send(event);
    }

    pub fn next_pf_revision(&self) -> u64 {
        self.pf_revision.fetch_add(1, Ordering::SeqCst)
    }

    pub async fn register_prompt(&self, request_id: String) -> oneshot::Receiver<Value> {
        let (tx, rx) = oneshot::channel();
        self.pending_prompts.lock().await.insert(request_id, tx);
        rx
    }

    pub async fn resolve_prompt(&self, request_id: &str, value: Value) -> bool {
        if let Some(tx) = self.pending_prompts.lock().await.remove(request_id) {
            let _ = tx.send(value);
            return true;
        }
        false
    }

    pub fn emit_session_data(&self, session_id: &str, data: &str) {
        self.emit(json!({
            "type": "session:data",
            "sessionId": session_id,
            "data": data,
        }));
    }

    pub fn emit_session_exit(
        &self,
        session_id: &str,
        exit_code: Option<i32>,
        reason: &str,
        error: Option<String>,
    ) {
        self.emit(json!({
            "type": "session:exit",
            "sessionId": session_id,
            "exitCode": exit_code,
            "reason": reason,
            "error": error,
        }));
    }
}

pub fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
