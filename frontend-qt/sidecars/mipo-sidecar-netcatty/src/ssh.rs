use super::local_fs::{expand_tilde, home_dir};
use super::state::{AppState, SessionCommand, SessionEntry, SessionKind};
use anyhow::{Context, Result, anyhow};
use russh::keys::{
    Algorithm, HashAlg, PrivateKey, PrivateKeyWithHashAlg, PublicKeyOrCertificate,
    decode_secret_key, load_secret_key, ssh_key::LineEnding,
};
use russh::{Channel, ChannelMsg, client};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::{RwLock, mpsc};

pub type RemoteForwardMap = Arc<RwLock<HashMap<(String, u32), (String, u16)>>>;

pub struct SshClientHandler {
    pub state: Arc<AppState>,
    pub session_id: String,
    pub hostname: String,
    pub port: u16,
    pub verify_host_keys: bool,
    pub unattended: bool,
    pub known_hosts: Vec<Value>,
    pub remote_forwards: RemoteForwardMap,
}

impl client::Handler for SshClientHandler {
    type Error = anyhow::Error;

    async fn check_server_key(
        &mut self,
        server_public_key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        let pk = server_public_key.public_key();
        let fp = pk.fingerprint(HashAlg::Sha256).to_string();
        let key_type = pk.algorithm().as_str().to_string();
        let pub_openssh = pk.to_openssh().unwrap_or_default();

        if !self.verify_host_keys {
            return Ok(true);
        }

        // Check passed known_hosts from vault first.
        let mut matched_host_different_fp: Option<(Option<String>, String)> = None;
        for kh in &self.known_hosts {
            let kh_host = kh.get("hostname").and_then(|v| v.as_str()).unwrap_or("");
            let kh_port = kh.get("port").and_then(|v| v.as_u64()).unwrap_or(22) as u16;
            if kh_host.eq_ignore_ascii_case(&self.hostname) && kh_port == self.port {
                let kh_fp = kh
                    .get("fingerprint")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let kh_pk = kh
                    .get("publicKey")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if kh_fp == fp || (!pub_openssh.is_empty() && kh_pk.trim() == pub_openssh.trim()) {
                    return Ok(true);
                }
                if !kh_fp.is_empty() {
                    matched_host_different_fp = Some((
                        kh.get("id").and_then(|v| v.as_str()).map(|s| s.to_string()),
                        kh_fp.to_string(),
                    ));
                }
            }
        }

        // Also check ~/.ssh/known_hosts.
        if check_local_known_hosts(&self.hostname, self.port, &pub_openssh) {
            return Ok(true);
        }

        if self.unattended {
            return Ok(false);
        }

        let request_id = format!("hk-{}", uuid::Uuid::new_v4());
        let rx = self.state.register_prompt(request_id.clone()).await;
        let (status, known_host_id, known_fp) = match matched_host_different_fp {
            Some((id, prev)) => ("changed", id, Some(prev)),
            None => ("unknown", None, None),
        };
        self.state.emit(json!({
            "type": "hostkey:verify",
            "requestId": request_id,
            "sessionId": self.session_id,
            "hostname": self.hostname,
            "port": self.port,
            "status": status,
            "keyType": key_type,
            "fingerprint": fp,
            "publicKey": pub_openssh,
            "knownHostId": known_host_id,
            "knownFingerprint": known_fp,
        }));

        match tokio::time::timeout(Duration::from_secs(120), rx).await {
            Ok(Ok(reply)) => {
                let accepted = reply
                    .get("accept")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let add = reply
                    .get("addToKnownHosts")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                if accepted && add && !pub_openssh.is_empty() {
                    let _ = append_local_known_host(&self.hostname, self.port, &pub_openssh);
                }
                Ok(accepted)
            }
            _ => Ok(false),
        }
    }

    async fn server_channel_open_forwarded_tcpip(
        &mut self,
        channel: Channel<client::Msg>,
        connected_address: &str,
        connected_port: u32,
        _originator_address: &str,
        _originator_port: u32,
        reply: client::ChannelOpenHandle,
        _session: &mut client::Session,
    ) -> Result<(), Self::Error> {
        let map = self.remote_forwards.read().await;
        let target = map
            .get(&(connected_address.to_string(), connected_port))
            .or_else(|| map.get(&("".to_string(), connected_port)))
            .or_else(|| map.get(&("0.0.0.0".to_string(), connected_port)))
            .or_else(|| map.get(&("127.0.0.1".to_string(), connected_port)))
            .cloned();
        drop(map);

        let Some((local_host, local_port)) = target else {
            reply.accept().await;
            return Ok(());
        };
        reply.accept().await;
        tokio::spawn(async move {
            if let Ok(mut tcp) = TcpStream::connect((local_host.as_str(), local_port)).await {
                let mut ssh_stream = channel.into_stream();
                let _ = tokio::io::copy_bidirectional(&mut ssh_stream, &mut tcp).await;
            }
        });
        Ok(())
    }
}

fn check_local_known_hosts(hostname: &str, port: u16, pub_openssh: &str) -> bool {
    let kh_path = Path::new(&home_dir()).join(".ssh").join("known_hosts");
    let Ok(content) = fs::read_to_string(kh_path) else {
        return false;
    };
    let pub_key_part = pub_openssh
        .split_whitespace()
        .take(2)
        .collect::<Vec<_>>()
        .join(" ");
    if pub_key_part.is_empty() {
        return false;
    }
    let host_token = if port == 22 {
        hostname.to_string()
    } else {
        format!("[{hostname}]:{port}")
    };
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(hosts_col) = parts.next() else { continue };
        let Some(ktype) = parts.next() else { continue };
        let Some(kdata) = parts.next() else { continue };
        let host_matches = hosts_col
            .split(',')
            .any(|h| h.eq_ignore_ascii_case(&host_token) || (port == 22 && h.eq_ignore_ascii_case(hostname)));
        if host_matches && format!("{ktype} {kdata}") == pub_key_part {
            return true;
        }
    }
    false
}

fn append_local_known_host(hostname: &str, port: u16, pub_openssh: &str) -> Result<()> {
    let ssh_dir = Path::new(&home_dir()).join(".ssh");
    fs::create_dir_all(&ssh_dir)?;
    let kh_path = ssh_dir.join("known_hosts");
    let host_token = if port == 22 {
        hostname.to_string()
    } else {
        format!("[{hostname}]:{port}")
    };
    let line = format!("{host_token} {}\n", pub_openssh.trim());
    use std::io::Write;
    let mut f = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(kh_path)?;
    f.write_all(line.as_bytes())?;
    Ok(())
}

pub fn read_known_hosts() -> Vec<Value> {
    let kh_path = Path::new(&home_dir()).join(".ssh").join("known_hosts");
    let Ok(content) = fs::read_to_string(kh_path) else {
        return vec![];
    };
    let mut out = Vec::new();
    for (idx, line) in content.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('|') {
            continue;
        }
        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        if parts.len() < 3 {
            continue;
        }
        let hosts_col = parts[0];
        let key_type = parts[1];
        let key_data = parts[2];
        let pub_line = format!("{key_type} {key_data}");
        let fp = russh::keys::PublicKey::from_openssh(&pub_line)
            .map(|pk| pk.fingerprint(HashAlg::Sha256).to_string())
            .unwrap_or_else(|_| key_data.chars().take(32).collect());
        for raw_host in hosts_col.split(',') {
            let (host, port) = if let Some(rest) = raw_host.strip_prefix('[') {
                if let Some((h, p)) = rest.split_once("]:") {
                    (h.to_string(), p.parse::<u16>().unwrap_or(22))
                } else {
                    (raw_host.to_string(), 22)
                }
            } else {
                (raw_host.to_string(), 22)
            };
            out.push(json!({
                "id": format!("kh-{idx}-{host}-{port}"),
                "hostname": host,
                "port": port,
                "keyType": key_type,
                "publicKey": pub_line,
                "fingerprint": fp,
            }));
        }
    }
    out
}

pub fn get_default_keys() -> Vec<Value> {
    let ssh_dir = Path::new(&home_dir()).join(".ssh");
    let names = ["id_ed25519", "id_ecdsa", "id_rsa", "id_dsa"];
    let mut out = Vec::new();
    for name in names {
        let p = ssh_dir.join(name);
        if p.is_file() {
            out.push(json!({
                "name": name,
                "path": p.to_string_lossy(),
            }));
        }
    }
    out
}

pub fn generate_key_pair(params: &Value) -> Value {
    let key_type = params
        .get("type")
        .and_then(|v| v.as_str())
        .unwrap_or("ED25519")
        .to_uppercase();
    let comment = params
        .get("comment")
        .and_then(|v| v.as_str())
        .unwrap_or("mipo-terminal");

    let mut rng = rand::rng();
    let res = match key_type.as_str() {
        "ED25519" => PrivateKey::random(&mut rng, Algorithm::Ed25519),
        "ECDSA" => PrivateKey::random(
            &mut rng,
            Algorithm::Ecdsa {
                curve: russh::keys::ssh_key::EcdsaCurve::NistP256,
            },
        ),
        "RSA" => PrivateKey::random(&mut rng, Algorithm::Rsa { hash: None }),
        other => {
            return json!({
                "success": false,
                "error": format!("Unsupported key type: {other}"),
            });
        }
    };
    match res {
        Ok(mut priv_key) => {
            priv_key.set_comment(comment);
            let priv_pem = match priv_key.to_openssh(LineEnding::LF) {
                Ok(s) => s.to_string(),
                Err(e) => return json!({ "success": false, "error": e.to_string() }),
            };
            let pub_str = match priv_key.public_key().to_openssh() {
                Ok(s) => s,
                Err(e) => return json!({ "success": false, "error": e.to_string() }),
            };
            json!({
                "success": true,
                "privateKey": priv_pem,
                "publicKey": pub_str,
                "keyType": key_type,
            })
        }
        Err(e) => json!({
            "success": false,
            "error": e.to_string(),
        }),
    }
}

async fn connect_tcp_with_proxy(
    hostname: &str,
    port: u16,
    proxy: Option<&Value>,
    timeout: Duration,
) -> Result<TcpStream> {
    if let Some(p) = proxy
        && let Some(ptype) = p.get("type").and_then(|v| v.as_str())
    {
        let phost = p.get("host").and_then(|v| v.as_str()).unwrap_or("");
        let pport = p.get("port").and_then(|v| v.as_u64()).unwrap_or(0) as u16;
        if !phost.is_empty() && pport > 0 {
            if ptype.eq_ignore_ascii_case("http") {
                let mut s = tokio::time::timeout(timeout, TcpStream::connect((phost, pport)))
                    .await
                    .context("HTTP proxy connect timeout")?
                    .context("HTTP proxy connect")?;
                let mut req = format!("CONNECT {hostname}:{port} HTTP/1.1\r\nHost: {hostname}:{port}\r\n");
                if let (Some(u), Some(pw)) = (
                    p.get("username").and_then(|v| v.as_str()).filter(|x| !x.is_empty()),
                    p.get("password").and_then(|v| v.as_str()),
                ) {
                    use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
                    let creds = B64.encode(format!("{u}:{pw}"));
                    req.push_str(&format!("Proxy-Authorization: Basic {creds}\r\n"));
                }
                req.push_str("\r\n");
                s.write_all(req.as_bytes()).await?;
                let mut hdr = Vec::new();
                let mut byte = [0u8; 1];
                while hdr.len() < 8192 {
                    let n = s.read(&mut byte).await?;
                    if n == 0 {
                        break;
                    }
                    hdr.push(byte[0]);
                    if hdr.ends_with(b"\r\n\r\n") {
                        break;
                    }
                }
                let status_line = String::from_utf8_lossy(&hdr);
                if !status_line.contains(" 200 ") {
                    return Err(anyhow!("HTTP proxy rejected CONNECT: {}", status_line.lines().next().unwrap_or("")));
                }
                return Ok(s);
            } else if ptype.eq_ignore_ascii_case("socks5") {
                let mut s = tokio::time::timeout(timeout, TcpStream::connect((phost, pport)))
                    .await
                    .context("SOCKS5 proxy connect timeout")?
                    .context("SOCKS5 proxy connect")?;
                let user = p.get("username").and_then(|v| v.as_str()).filter(|x| !x.is_empty());
                let pass = p.get("password").and_then(|v| v.as_str()).unwrap_or("");
                if user.is_some() {
                    s.write_all(&[5, 2, 0, 2]).await?;
                } else {
                    s.write_all(&[5, 1, 0]).await?;
                }
                let mut resp = [0u8; 2];
                s.read_exact(&mut resp).await?;
                if resp[0] != 5 {
                    return Err(anyhow!("invalid SOCKS5 greeting"));
                }
                if resp[1] == 2 {
                    let u = user.unwrap_or("").as_bytes();
                    let pw = pass.as_bytes();
                    let mut auth = Vec::with_capacity(3 + u.len() + pw.len());
                    auth.push(1);
                    auth.push(u.len() as u8);
                    auth.extend_from_slice(u);
                    auth.push(pw.len() as u8);
                    auth.extend_from_slice(pw);
                    s.write_all(&auth).await?;
                    s.read_exact(&mut resp).await?;
                    if resp[1] != 0 {
                        return Err(anyhow!("SOCKS5 auth failed"));
                    }
                } else if resp[1] != 0 {
                    return Err(anyhow!("SOCKS5 no acceptable auth method"));
                }
                let host_b = hostname.as_bytes();
                let mut req = Vec::with_capacity(7 + host_b.len());
                req.extend_from_slice(&[5, 1, 0, 3, host_b.len() as u8]);
                req.extend_from_slice(host_b);
                req.push((port >> 8) as u8);
                req.push((port & 0xff) as u8);
                s.write_all(&req).await?;
                let mut rep = [0u8; 4];
                s.read_exact(&mut rep).await?;
                if rep[1] != 0 {
                    return Err(anyhow!("SOCKS5 connect error code {}", rep[1]));
                }
                match rep[3] {
                    1 => {
                        let mut skip = [0u8; 6];
                        s.read_exact(&mut skip).await?;
                    }
                    3 => {
                        let mut l = [0u8; 1];
                        s.read_exact(&mut l).await?;
                        let mut skip = vec![0u8; l[0] as usize + 2];
                        s.read_exact(&mut skip).await?;
                    }
                    4 => {
                        let mut skip = [0u8; 18];
                        s.read_exact(&mut skip).await?;
                    }
                    _ => {}
                }
                return Ok(s);
            }
        }
    }

    tokio::time::timeout(timeout, TcpStream::connect((hostname, port)))
        .await
        .with_context(|| format!("TCP connect timeout to {hostname}:{port}"))?
        .with_context(|| format!("TCP connect failed to {hostname}:{port}"))
}

async fn authenticate_handle(
    state: &Arc<AppState>,
    handle: &mut client::Handle<SshClientHandler>,
    session_id: &str,
    hostname: &str,
    opts: &Value,
) -> Result<()> {
    let username = opts
        .get("username")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("root")
        .to_string();
    let passphrase = opts
        .get("passphrase")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    let cert_pem = opts
        .get("certificate")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty());

    // 1. Explicit privateKey PEM
    if let Some(priv_pem) = opts
        .get("privateKey")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
    {
        let key_pair = match decode_secret_key(priv_pem, passphrase.as_deref()) {
            Ok(k) => Some(k),
            Err(_) if passphrase.is_none() => {
                // Ask UI for passphrase if key is encrypted.
                let req_id = format!("pp-{}", uuid::Uuid::new_v4());
                let rx = state.register_prompt(req_id.clone()).await;
                state.emit(json!({
                    "type": "passphrase:request",
                    "requestId": req_id,
                    "sessionId": session_id,
                    "keyPath": "",
                    "keyName": opts.get("keyLabel").and_then(|v| v.as_str()).unwrap_or("SSH Key"),
                    "hostname": hostname,
                }));
                if let Ok(Ok(reply)) = tokio::time::timeout(Duration::from_secs(120), rx).await {
                    let cancelled = reply.get("cancelled").and_then(|v| v.as_bool()).unwrap_or(false);
                    if !cancelled {
                        let pp = reply.get("passphrase").and_then(|v| v.as_str());
                        decode_secret_key(priv_pem, pp).ok()
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            Err(e) => return Err(anyhow!("Failed to decode private key: {e}")),
        };

        if let Some(key_pair) = key_pair {
            let ok = try_key_auth(handle, &username, key_pair, cert_pem).await?;
            if ok {
                return Ok(());
            }
        }
    }

    // 2. Identity files from SSH config or ~/.ssh/id_*
    let mut id_paths: Vec<String> = opts
        .get("identityFilePaths")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();

    let auth_method = opts.get("authMethod").and_then(|v| v.as_str()).unwrap_or("");
    let has_password = opts
        .get("password")
        .and_then(|v| v.as_str())
        .is_some_and(|s| !s.is_empty());

    if id_paths.is_empty() && (auth_method == "key" || auth_method == "certificate" || !has_password) {
        let ssh_dir = Path::new(&home_dir()).join(".ssh");
        for name in ["id_ed25519", "id_ecdsa", "id_rsa"] {
            let p = ssh_dir.join(name);
            if p.is_file() {
                id_paths.push(p.to_string_lossy().to_string());
            }
        }
    }

    for p in id_paths {
        let expanded = expand_tilde(&p);
        if !expanded.is_file() {
            continue;
        }
        if let Ok(key_pair) = load_secret_key(&expanded, passphrase.as_deref())
            && try_key_auth(handle, &username, key_pair, cert_pem).await?
        {
            return Ok(());
        }
    }

    // 3. Password auth
    if let Some(pw) = opts.get("password").and_then(|v| v.as_str())
        && !pw.is_empty()
    {
        let res = handle.authenticate_password(&username, pw).await?;
        if res.success() {
            return Ok(());
        }
    }

    // 4. Keyboard-interactive auth
    let mut kbi = handle
        .authenticate_keyboard_interactive_start(&username, None)
        .await;
    let saved_pw = opts.get("password").and_then(|v| v.as_str()).map(|s| s.to_string());
    let mut used_saved_pw = false;

    while let Ok(resp) = kbi {
        match resp {
            client::KeyboardInteractiveAuthResponse::Success => return Ok(()),
            client::KeyboardInteractiveAuthResponse::Failure { .. } => break,
            client::KeyboardInteractiveAuthResponse::InfoRequest {
                name,
                instructions,
                prompts,
            } => {
                if prompts.is_empty() {
                    kbi = handle.authenticate_keyboard_interactive_respond(vec![]).await;
                    continue;
                }
                if prompts.len() == 1
                    && !prompts[0].echo
                    && !used_saved_pw
                    && let Some(ref pw) = saved_pw
                {
                    used_saved_pw = true;
                    kbi = handle
                        .authenticate_keyboard_interactive_respond(vec![pw.clone()])
                        .await;
                    continue;
                }
                let req_id = format!("kbi-{}", uuid::Uuid::new_v4());
                let rx = state.register_prompt(req_id.clone()).await;
                let prompts_json: Vec<Value> = prompts
                    .iter()
                    .map(|p| json!({ "prompt": p.prompt, "echo": p.echo }))
                    .collect();
                state.emit(json!({
                    "type": "kbi:prompt",
                    "requestId": req_id,
                    "sessionId": session_id,
                    "hostname": hostname,
                    "name": name,
                    "instructions": instructions,
                    "prompts": prompts_json,
                }));
                let reply = tokio::time::timeout(Duration::from_secs(120), rx)
                    .await
                    .map_err(|_| anyhow!("Keyboard-interactive prompt timed out"))?
                    .map_err(|_| anyhow!("Keyboard-interactive cancelled"))?;
                if reply.get("cancelled").and_then(|v| v.as_bool()).unwrap_or(false) {
                    return Err(anyhow!("Authentication cancelled by user"));
                }
                let answers: Vec<String> = reply
                    .get("responses")
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        a.iter()
                            .map(|x| x.as_str().unwrap_or("").to_string())
                            .collect()
                    })
                    .unwrap_or_default();
                kbi = handle.authenticate_keyboard_interactive_respond(answers).await;
            }
        }
    }

    Err(anyhow!(
        "SSH authentication failed for {username}@{hostname}"
    ))
}

async fn try_key_auth(
    handle: &mut client::Handle<SshClientHandler>,
    username: &str,
    key_pair: PrivateKey,
    cert_pem: Option<&str>,
) -> Result<bool> {
    if let Some(cert_str) = cert_pem
        && let Ok(cert) = russh::keys::Certificate::from_openssh(cert_str)
    {
        let res = handle
            .authenticate_openssh_cert(username, Arc::new(key_pair), cert)
            .await?;
        return Ok(res.success());
    }
    let rsa_hash = handle.best_supported_rsa_hash().await.ok().flatten().flatten();
    let res = handle
        .authenticate_publickey(
            username,
            PrivateKeyWithHashAlg::new(Arc::new(key_pair), rsa_hash),
        )
        .await?;
    Ok(res.success())
}

pub async fn connect_ssh_handle(
    state: Arc<AppState>,
    session_id: &str,
    opts: &Value,
    remote_forwards: RemoteForwardMap,
) -> Result<(Arc<client::Handle<SshClientHandler>>, Option<String>)> {
    let hostname = opts
        .get("hostname")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .context("missing hostname")?
        .to_string();
    let port = opts.get("port").and_then(|v| v.as_u64()).unwrap_or(22) as u16;
    let tcp_timeout = Duration::from_millis(
        opts.get("sshTcpConnectTimeoutMs")
            .and_then(|v| v.as_u64())
            .unwrap_or(15_000)
            .clamp(3_000, 120_000),
    );
    let keepalive_secs = opts.get("keepaliveInterval").and_then(|v| v.as_u64()).unwrap_or(30);
    let keepalive_max = opts.get("keepaliveCountMax").and_then(|v| v.as_u64()).unwrap_or(3) as usize;

    let mut config = client::Config::default();
    if keepalive_secs > 0 {
        config.keepalive_interval = Some(Duration::from_secs(keepalive_secs));
        config.keepalive_max = keepalive_max.max(1);
    }
    let config = Arc::new(config);

    let verify_host_keys = opts
        .get("verifyHostKeys")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let unattended = opts
        .get("hostKeyUnattended")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let known_hosts = opts
        .get("knownHosts")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let make_handler = |h: &str, p: u16, rf: RemoteForwardMap| SshClientHandler {
        state: state.clone(),
        session_id: session_id.to_string(),
        hostname: h.to_string(),
        port: p,
        verify_host_keys,
        unattended,
        known_hosts: known_hosts.clone(),
        remote_forwards: rf,
    };

    // Handle optional jumpHosts chain
    let jump_hosts = opts
        .get("jumpHosts")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let mut handle = if !jump_hosts.is_empty() {
        let mut prev_handle: Option<client::Handle<SshClientHandler>> = None;
        for hop in &jump_hosts {
            let hop_host = hop
                .get("hostname")
                .and_then(|v| v.as_str())
                .context("jumpHost missing hostname")?;
            let hop_port = hop.get("port").and_then(|v| v.as_u64()).unwrap_or(22) as u16;
            let hop_handler = make_handler(hop_host, hop_port, Arc::new(RwLock::new(HashMap::new())));
            let mut hop_h = if let Some(ref prev) = prev_handle {
                let ch = prev
                    .channel_open_direct_tcpip(hop_host, hop_port as u32, "127.0.0.1", 0)
                    .await
                    .with_context(|| format!("jump hop direct_tcpip to {hop_host}:{hop_port}"))?;
                client::connect_stream(config.clone(), ch.into_stream(), hop_handler).await?
            } else {
                let tcp = connect_tcp_with_proxy(hop_host, hop_port, hop.get("proxy"), tcp_timeout).await?;
                client::connect_stream(config.clone(), tcp, hop_handler).await?
            };
            authenticate_handle(&state, &mut hop_h, session_id, hop_host, hop).await?;
            prev_handle = Some(hop_h);
        }
        let bastion = prev_handle.expect("jump_hosts non-empty");
        let ch = bastion
            .channel_open_direct_tcpip(&hostname, port as u32, "127.0.0.1", 0)
            .await
            .with_context(|| format!("direct_tcpip to {hostname}:{port}"))?;
        let target_handler = make_handler(&hostname, port, remote_forwards);
        let mut target_h =
            client::connect_stream(config.clone(), ch.into_stream(), target_handler).await?;
        authenticate_handle(&state, &mut target_h, session_id, &hostname, opts).await?;
        // Keep bastion alive in background until target closes.
        let _bastion_guard = bastion;
        target_h
    } else {
        let tcp = connect_tcp_with_proxy(&hostname, port, opts.get("proxy"), tcp_timeout).await?;
        let handler = make_handler(&hostname, port, remote_forwards);
        let mut h = client::connect_stream(config, tcp, handler).await?;
        authenticate_handle(&state, &mut h, session_id, &hostname, opts).await?;
        h
    };

    let remote_banner = None;
    let _ = &mut handle;
    Ok((Arc::new(handle), remote_banner))
}

pub async fn start_ssh_session(state: Arc<AppState>, opts: &Value) -> Result<String> {
    let session_id = opts
        .get("sessionId")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("ssh-{}", uuid::Uuid::new_v4()));
    let hostname = opts
        .get("hostname")
        .and_then(|v| v.as_str())
        .unwrap_or("remote")
        .to_string();
    let cols = opts.get("cols").and_then(|v| v.as_u64()).unwrap_or(100).clamp(20, 500) as u32;
    let rows = opts.get("rows").and_then(|v| v.as_u64()).unwrap_or(30).clamp(5, 200) as u32;

    // Optional session reuse via sourceSessionId
    let existing_handle = if let Some(src_id) = opts.get("sourceSessionId").and_then(|v| v.as_str()) {
        let map = state.sessions.read().await;
        map.get(src_id).and_then(|e| match &e.kind {
            SessionKind::Ssh { handle, .. } => Some(handle.clone()),
            _ => None,
        })
    } else {
        None
    };

    let (handle, banner) = if let Some(h) = existing_handle {
        (h, None)
    } else {
        connect_ssh_handle(
            state.clone(),
            &session_id,
            opts,
            Arc::new(RwLock::new(HashMap::new())),
        )
        .await?
    };

    let mut channel = handle
        .channel_open_session()
        .await
        .context("SSH channel_open_session failed")?;

    if let Some(env_obj) = opts.get("env").and_then(|v| v.as_object()) {
        for (k, v) in env_obj {
            if let Some(val) = v.as_str() {
                let _ = channel.set_env(false, k, val).await;
            }
        }
    }

    channel
        .request_pty(false, "xterm-256color", cols, rows, 0, 0, &[])
        .await
        .context("SSH request_pty failed")?;
    channel
        .request_shell(true)
        .await
        .context("SSH request_shell failed")?;

    if let Some(startup) = opts
        .get("startupCommand")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
    {
        let mut cmd_bytes = startup.as_bytes().to_vec();
        if !cmd_bytes.ends_with(b"\n") {
            cmd_bytes.push(b'\n');
        }
        let _ = channel.data(&cmd_bytes[..]).await;
    }

    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel::<SessionCommand>();
    state.sessions.write().await.insert(
        session_id.clone(),
        SessionEntry {
            cmd_tx,
            kind: SessionKind::Ssh {
                handle: handle.clone(),
                remote_ssh_version: banner,
                _hostname: hostname,
            },
        },
    );

    let sid = session_id.clone();
    let st = state.clone();
    tokio::spawn(async move {
        let mut exit_code: Option<i32> = None;
        loop {
            tokio::select! {
                msg = channel.wait() => {
                    match msg {
                        Some(ChannelMsg::Data { ref data }) => {
                            let text = String::from_utf8_lossy(data);
                            st.emit_session_data(&sid, &text);
                        }
                        Some(ChannelMsg::ExtendedData { ref data, .. }) => {
                            let text = String::from_utf8_lossy(data);
                            st.emit_session_data(&sid, &text);
                        }
                        Some(ChannelMsg::ExitStatus { exit_status }) => {
                            exit_code = Some(exit_status as i32);
                        }
                        Some(ChannelMsg::Eof) | Some(ChannelMsg::Close) | None => {
                            st.emit_session_exit(&sid, exit_code, "exited", None);
                            break;
                        }
                        _ => {}
                    }
                }
                cmd = cmd_rx.recv() => {
                    match cmd {
                        Some(SessionCommand::Write(bytes)) => {
                            let _ = channel.data(&bytes[..]).await;
                        }
                        Some(SessionCommand::Resize { cols, rows }) => {
                            let _ = channel.window_change(cols as u32, rows as u32, 0, 0).await;
                        }
                        Some(SessionCommand::Interrupt) => {
                            let _ = channel.data(&[0x03][..]).await;
                        }
                        Some(SessionCommand::Close) | None => {
                            let _ = channel.eof().await;
                            let _ = channel.close().await;
                            break;
                        }
                    }
                }
            }
        }
        st.sessions.write().await.remove(&sid);
    });

    Ok(session_id)
}

pub async fn exec_on_handle(
    handle: &client::Handle<SshClientHandler>,
    command: &str,
    timeout: Duration,
) -> Result<(String, String, Option<i32>)> {
    let mut channel = tokio::time::timeout(timeout, handle.channel_open_session())
        .await
        .context("exec channel open timeout")?
        .context("exec channel open")?;
    channel.exec(true, command).await.context("SSH exec")?;

    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let mut code: Option<i32> = None;

    let deadline = Instant::now() + timeout;
    loop {
        let rem = deadline.saturating_duration_since(Instant::now());
        if rem.is_zero() {
            let _ = channel.close().await;
            return Err(anyhow!("SSH exec command timed out"));
        }
        match tokio::time::timeout(rem, channel.wait()).await {
            Ok(Some(ChannelMsg::Data { ref data })) => stdout.extend_from_slice(data),
            Ok(Some(ChannelMsg::ExtendedData { ref data, .. })) => stderr.extend_from_slice(data),
            Ok(Some(ChannelMsg::ExitStatus { exit_status })) => code = Some(exit_status as i32),
            Ok(Some(ChannelMsg::Close)) | Ok(None) => break,
            Ok(_) => {}
            Err(_) => {
                let _ = channel.close().await;
                return Err(anyhow!("SSH exec command timed out"));
            }
        }
    }

    Ok((
        String::from_utf8_lossy(&stdout).to_string(),
        String::from_utf8_lossy(&stderr).to_string(),
        code,
    ))
}

pub async fn get_ssh_handle_for_session(
    state: &AppState,
    session_id: &str,
) -> Result<Arc<client::Handle<SshClientHandler>>> {
    let map = state.sessions.read().await;
    match map.get(session_id) {
        Some(SessionEntry {
            kind: SessionKind::Ssh { handle, .. },
            ..
        }) => Ok(handle.clone()),
        _ => Err(anyhow!("SSH session not found: {session_id}")),
    }
}

pub async fn exec_command(state: Arc<AppState>, opts: &Value) -> Result<Value> {
    let command = opts
        .get("command")
        .and_then(|v| v.as_str())
        .context("missing command")?;
    let timeout = Duration::from_millis(
        opts.get("timeout")
            .and_then(|v| v.as_u64())
            .unwrap_or(30_000)
            .clamp(2_000, 300_000),
    );
    let handle = if let Some(sid) = opts.get("sessionId").and_then(|v| v.as_str())
        && let Ok(h) = get_ssh_handle_for_session(&state, sid).await
    {
        h
    } else {
        let (h, _) = connect_ssh_handle(
            state.clone(),
            "exec",
            opts,
            Arc::new(RwLock::new(HashMap::new())),
        )
        .await?;
        h
    };
    let (stdout, stderr, code) = exec_on_handle(&handle, command, timeout).await?;
    Ok(json!({
        "stdout": stdout,
        "stderr": stderr,
        "code": code,
    }))
}

pub async fn test_connection(state: Arc<AppState>, opts: &Value) -> Result<String> {
    let sid = opts
        .get("sessionId")
        .and_then(|v| v.as_str())
        .unwrap_or("test");
    let (handle, _) = connect_ssh_handle(
        state,
        sid,
        opts,
        Arc::new(RwLock::new(HashMap::new())),
    )
    .await?;
    let _ = handle.disconnect(russh::Disconnect::ByApplication, "", "en").await;
    Ok("ok".to_string())
}

pub async fn get_server_stats(state: &AppState, session_id: &str) -> Value {
    let Ok(handle) = get_ssh_handle_for_session(state, session_id).await else {
        return json!({ "success": false, "error": "SSH session not found" });
    };
    let start = Instant::now();
    let probe = r#"
echo "===HOST==="; hostname 2>/dev/null
echo "===UNAME==="; uname -sr 2>/dev/null
echo "===OS==="; grep '^PRETTY_NAME=' /etc/os-release 2>/dev/null | cut -d= -f2- | tr -d '"'
echo "===UPTIME==="; awk '{print int($1)}' /proc/uptime 2>/dev/null
echo "===LOAD==="; awk '{print $1, $2, $3}' /proc/loadavg 2>/dev/null
echo "===CORES==="; nproc 2>/dev/null || sysctl -n hw.ncpu 2>/dev/null
echo "===MEM==="; free -m 2>/dev/null | awk 'NR==2{print $2,$3,$4,$6} NR==3{print "SWAP",$2,$3}'
echo "===DF==="; df -Pm 2>/dev/null | awk 'NR>1 && $1 ~ /^\// {print $6,$2,$3,$5,$1}'
echo "===PS==="; ps -eo pid,%mem,comm --sort=-%mem 2>/dev/null | awk 'NR>1 && NR<=11{print $1,$2,$3}'
"#;
    let Ok((stdout, _, _)) = exec_on_handle(&handle, probe, Duration::from_secs(8)).await else {
        return json!({ "success": false, "error": "stats probe failed" });
    };
    let latency = start.elapsed().as_millis() as u64;
    let mut sections: HashMap<String, Vec<String>> = HashMap::new();
    let mut cur = String::new();
    for line in stdout.lines() {
        if let Some(rest) = line.strip_prefix("===").and_then(|s| s.strip_suffix("===")) {
            cur = rest.to_string();
        } else if !cur.is_empty() && !line.trim().is_empty() {
            sections.entry(cur.clone()).or_default().push(line.trim().to_string());
        }
    }
    let first = |k: &str| sections.get(k).and_then(|v| v.first()).cloned();
    let cpu_cores = first("CORES").and_then(|s| s.parse::<u64>().ok());
    let uptime = first("UPTIME").and_then(|s| s.parse::<u64>().ok());
    let load_avg: Vec<f64> = first("LOAD")
        .map(|s| s.split_whitespace().filter_map(|x| x.parse::<f64>().ok()).collect())
        .unwrap_or_default();
    let cpu_pct = load_avg.first().zip(cpu_cores).map(|(l, c)| ((*l / (c.max(1) as f64)) * 100.0).min(100.0));

    let mut mem_total = None;
    let mut mem_used = None;
    let mut mem_free = None;
    let mut mem_cached = None;
    let mut swap_total = None;
    let mut swap_used = None;
    if let Some(lines) = sections.get("MEM") {
        for l in lines {
            let p: Vec<&str> = l.split_whitespace().collect();
            if p.first() == Some(&"SWAP") && p.len() >= 3 {
                swap_total = p[1].parse::<u64>().ok();
                swap_used = p[2].parse::<u64>().ok();
            } else if p.len() >= 4 {
                mem_total = p[0].parse::<u64>().ok();
                mem_used = p[1].parse::<u64>().ok();
                mem_free = p[2].parse::<u64>().ok();
                mem_cached = p[3].parse::<u64>().ok();
            }
        }
    }

    let mut disks = Vec::new();
    let mut root_disk = (None, None, None);
    if let Some(lines) = sections.get("DF") {
        for l in lines {
            let p: Vec<&str> = l.split_whitespace().collect();
            if p.len() >= 4 {
                let mp = p[0];
                let total_gb = p[1].parse::<f64>().unwrap_or(0.0) / 1024.0;
                let used_gb = p[2].parse::<f64>().unwrap_or(0.0) / 1024.0;
                let pct = p[3].trim_end_matches('%').parse::<f64>().unwrap_or(0.0);
                if mp == "/" {
                    root_disk = (Some(pct), Some(used_gb), Some(total_gb));
                }
                disks.push(json!({
                    "mountPoint": mp,
                    "used": (used_gb * 10.0).round() / 10.0,
                    "total": (total_gb * 10.0).round() / 10.0,
                    "percent": pct,
                }));
            }
        }
    }

    let mut top_procs = Vec::new();
    if let Some(lines) = sections.get("PS") {
        for l in lines {
            let p: Vec<&str> = l.split_whitespace().collect();
            if p.len() >= 3 {
                top_procs.push(json!({
                    "pid": p[0],
                    "memPercent": p[1].parse::<f64>().unwrap_or(0.0),
                    "command": p[2..].join(" "),
                }));
            }
        }
    }

    json!({
        "success": true,
        "stats": {
            "cpu": cpu_pct,
            "cpuCores": cpu_cores,
            "cpuPerCore": [],
            "memTotal": mem_total,
            "memUsed": mem_used,
            "memFree": mem_free,
            "memBuffers": 0,
            "memCached": mem_cached,
            "swapTotal": swap_total,
            "swapUsed": swap_used,
            "topProcesses": top_procs,
            "diskPercent": root_disk.0,
            "diskUsed": root_disk.1,
            "diskTotal": root_disk.2,
            "disks": disks,
            "netRxSpeed": 0,
            "netTxSpeed": 0,
            "latencyMs": latency,
            "responseLatencyMs": latency,
            "netInterfaces": [],
            "hostname": first("HOST"),
            "osName": first("OS"),
            "kernelRelease": first("UNAME"),
            "uptimeSeconds": uptime,
            "loadAverage": load_avg,
        }
    })
}

pub async fn probe_system_capabilities(state: &AppState, session_id: &str) -> Value {
    let Ok(handle) = get_ssh_handle_for_session(state, session_id).await else {
        return json!({ "success": false, "error": "SSH session not found" });
    };
    let cmd = "echo \"OS=$(uname -s)\"; for c in ps ss netstat systemctl docker podman tmux; do command -v $c >/dev/null 2>&1 && echo \"HAS_$c=1\"; done";
    let Ok((out, _, _)) = exec_on_handle(&handle, cmd, Duration::from_secs(6)).await else {
        return json!({ "success": false, "error": "probe failed" });
    };
    let has = |k: &str| out.contains(&format!("HAS_{k}=1"));
    let is_linux = out.contains("OS=Linux");
    json!({
        "success": true,
        "capabilities": {
            "os": if is_linux { "linux" } else { "unix" },
            "processes": has("ps"),
            "ports": has("ss") || has("netstat"),
            "services": has("systemctl"),
            "docker": has("docker"),
            "podman": has("podman"),
            "tmux": has("tmux"),
        }
    })
}

pub async fn list_system_processes(state: &AppState, session_id: &str) -> Value {
    let Ok(handle) = get_ssh_handle_for_session(state, session_id).await else {
        return json!({ "success": false, "error": "SSH session not found" });
    };
    let cmd = "ps -eo pid,ppid,user,%cpu,%mem,rss,stat,comm,args --no-headers 2>/dev/null || ps -eo pid,ppid,user,%cpu,%mem,rss,stat,comm 2>/dev/null | tail -n +2";
    let Ok((out, _, _)) = exec_on_handle(&handle, cmd, Duration::from_secs(8)).await else {
        return json!({ "success": false, "error": "ps failed" });
    };
    let mut procs = Vec::new();
    for line in out.lines().take(500) {
        let p: Vec<&str> = line.split_whitespace().collect();
        if p.len() < 8 {
            continue;
        }
        let Ok(pid) = p[0].parse::<u32>() else { continue };
        procs.push(json!({
            "pid": pid,
            "ppid": p[1].parse::<u32>().unwrap_or(0),
            "user": p[2],
            "cpu": p[3].parse::<f64>().unwrap_or(0.0),
            "mem": p[4].parse::<f64>().unwrap_or(0.0),
            "rssKb": p[5].parse::<u64>().unwrap_or(0),
            "state": p[6],
            "name": p[7],
            "command": if p.len() > 8 { p[8..].join(" ") } else { p[7].to_string() },
        }));
    }
    json!({ "success": true, "processes": procs })
}

pub async fn list_listening_ports(state: &AppState, session_id: &str) -> Value {
    let Ok(handle) = get_ssh_handle_for_session(state, session_id).await else {
        return json!({ "success": false, "error": "SSH session not found" });
    };
    let cmd = "ss -tulnpH 2>/dev/null || netstat -tulnp 2>/dev/null | tail -n +3";
    let Ok((out, _, _)) = exec_on_handle(&handle, cmd, Duration::from_secs(8)).await else {
        return json!({ "success": false, "error": "ss failed" });
    };
    let mut ports = Vec::new();
    for line in out.lines().take(300) {
        let p: Vec<&str> = line.split_whitespace().collect();
        if p.len() < 5 {
            continue;
        }
        let proto = p[0].to_lowercase();
        let addr_col = if p.len() >= 5 { p[4] } else { p[3] };
        let (addr, port_num) = addr_col
            .rsplit_once(':')
            .map(|(a, pt)| (a.to_string(), pt.parse::<u16>().unwrap_or(0)))
            .unwrap_or((addr_col.to_string(), 0));
        if port_num == 0 {
            continue;
        }
        ports.push(json!({
            "protocol": proto,
            "address": addr,
            "port": port_num,
            "process": p.get(6).copied().unwrap_or(""),
        }));
    }
    json!({ "success": true, "ports": ports })
}

pub async fn list_system_services(state: &AppState, session_id: &str) -> Value {
    let Ok(handle) = get_ssh_handle_for_session(state, session_id).await else {
        return json!({ "success": false, "error": "SSH session not found" });
    };
    let cmd = "systemctl list-units --type=service --all --no-pager --no-legend 2>/dev/null";
    let Ok((out, _, _)) = exec_on_handle(&handle, cmd, Duration::from_secs(8)).await else {
        return json!({ "success": false, "error": "systemctl unavailable" });
    };
    let mut units = Vec::new();
    for line in out.lines().take(400) {
        let p: Vec<&str> = line.split_whitespace().collect();
        if p.len() < 4 {
            continue;
        }
        units.push(json!({
            "name": p[0],
            "loadState": p[1],
            "activeState": p[2],
            "subState": p[3],
            "description": if p.len() > 4 { p[4..].join(" ") } else { String::new() },
            "scope": "system",
        }));
    }
    json!({ "success": true, "units": units })
}

pub async fn list_docker_containers(state: &AppState, session_id: &str, runtime: &str) -> Value {
    let Ok(handle) = get_ssh_handle_for_session(state, session_id).await else {
        return json!({ "success": false, "error": "SSH session not found" });
    };
    let bin = if runtime == "podman" { "podman" } else { "docker" };
    let cmd = format!("{bin} ps -a --format '{{{{json .}}}}' 2>/dev/null");
    let Ok((out, _, _)) = exec_on_handle(&handle, &cmd, Duration::from_secs(8)).await else {
        return json!({ "success": false, "error": format!("{bin} unavailable") });
    };
    let mut containers = Vec::new();
    for line in out.lines() {
        if let Ok(v) = serde_json::from_str::<Value>(line.trim()) {
            containers.push(json!({
                "id": v.get("ID").and_then(|x| x.as_str()).unwrap_or(""),
                "names": v.get("Names").and_then(|x| x.as_str()).unwrap_or(""),
                "image": v.get("Image").and_then(|x| x.as_str()).unwrap_or(""),
                "state": v.get("State").and_then(|x| x.as_str()).unwrap_or(""),
                "status": v.get("Status").and_then(|x| x.as_str()).unwrap_or(""),
                "ports": v.get("Ports").and_then(|x| x.as_str()).unwrap_or(""),
                "created": v.get("CreatedAt").and_then(|x| x.as_str()).unwrap_or(""),
            }));
        }
    }
    json!({ "success": true, "containers": containers })
}

pub async fn list_tmux_sessions(state: &AppState, session_id: &str) -> Value {
    let Ok(handle) = get_ssh_handle_for_session(state, session_id).await else {
        return json!({ "success": false, "error": "SSH session not found" });
    };
    let cmd = "tmux list-sessions -F '#{session_id}|#{session_name}|#{session_windows}|#{session_attached}|#{session_created}' 2>/dev/null";
    let Ok((out, _, _)) = exec_on_handle(&handle, cmd, Duration::from_secs(6)).await else {
        return json!({ "success": false, "error": "tmux unavailable" });
    };
    let mut sessions = Vec::new();
    for line in out.lines() {
        let p: Vec<&str> = line.split('|').collect();
        if p.len() >= 5 {
            sessions.push(json!({
                "id": p[0],
                "name": p[1],
                "windows": p[2].parse::<u32>().unwrap_or(1),
                "attached": p[3].parse::<u32>().unwrap_or(0) > 0,
                "created": p[4].parse::<i64>().unwrap_or(0),
            }));
        }
    }
    json!({ "success": true, "sessions": sessions })
}
