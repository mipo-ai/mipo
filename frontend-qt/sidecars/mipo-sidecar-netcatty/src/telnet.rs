use super::state::{AppState, SessionCommand, SessionEntry, SessionKind};
use anyhow::{Context, Result};
use serde_json::Value;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc;

const IAC: u8 = 255;
const DONT: u8 = 254;
const DO: u8 = 253;
const WONT: u8 = 252;
const WILL: u8 = 251;
const SB: u8 = 250;
const SE: u8 = 240;
const OPT_ECHO: u8 = 1;
const OPT_SGA: u8 = 3;
const OPT_NAWS: u8 = 31;

fn filter_telnet_iac(raw: &[u8], cols: u16, rows: u16) -> (Vec<u8>, Vec<u8>) {
    let mut clean = Vec::with_capacity(raw.len());
    let mut reply = Vec::new();
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == IAC && i + 1 < raw.len() {
            let cmd = raw[i + 1];
            if cmd == IAC {
                clean.push(IAC);
                i += 2;
                continue;
            }
            if matches!(cmd, DO | DONT | WILL | WONT) && i + 2 < raw.len() {
                let opt = raw[i + 2];
                match cmd {
                    DO => {
                        if opt == OPT_NAWS {
                            reply.extend_from_slice(&[IAC, WILL, OPT_NAWS]);
                            reply.extend_from_slice(&[
                                IAC,
                                SB,
                                OPT_NAWS,
                                (cols >> 8) as u8,
                                (cols & 0xff) as u8,
                                (rows >> 8) as u8,
                                (rows & 0xff) as u8,
                                IAC,
                                SE,
                            ]);
                        } else if opt == OPT_SGA {
                            reply.extend_from_slice(&[IAC, WILL, opt]);
                        } else {
                            reply.extend_from_slice(&[IAC, WONT, opt]);
                        }
                    }
                    WILL => {
                        if opt == OPT_ECHO || opt == OPT_SGA {
                            reply.extend_from_slice(&[IAC, DO, opt]);
                        } else {
                            reply.extend_from_slice(&[IAC, DONT, opt]);
                        }
                    }
                    _ => {}
                }
                i += 3;
                continue;
            }
            if cmd == SB {
                i += 2;
                while i + 1 < raw.len() && !(raw[i] == IAC && raw[i + 1] == SE) {
                    i += 1;
                }
                i = (i + 2).min(raw.len());
                continue;
            }
            i += 2;
        } else {
            clean.push(raw[i]);
            i += 1;
        }
    }
    (clean, reply)
}

pub async fn start_telnet_session(state: Arc<AppState>, params: &Value) -> Result<String> {
    let hostname = params
        .get("hostname")
        .and_then(|v| v.as_str())
        .context("missing hostname")?
        .to_string();
    let port = params.get("port").and_then(|v| v.as_u64()).unwrap_or(23) as u16;
    let session_id = params
        .get("sessionId")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("telnet-{}", uuid::Uuid::new_v4()));
    let cols = params.get("cols").and_then(|v| v.as_u64()).unwrap_or(100) as u16;
    let rows = params.get("rows").and_then(|v| v.as_u64()).unwrap_or(30) as u16;

    let stream = tokio::time::timeout(
        std::time::Duration::from_secs(15),
        TcpStream::connect((hostname.as_str(), port)),
    )
    .await
    .context("telnet connect timeout")?
    .with_context(|| format!("telnet connect {hostname}:{port}"))?;

    let (mut reader, mut writer) = stream.into_split();
    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel::<SessionCommand>();

    state.sessions.write().await.insert(
        session_id.clone(),
        SessionEntry {
            cmd_tx,
            kind: SessionKind::Telnet,
        },
    );

    let sid = session_id.clone();
    let st = state.clone();
    tokio::spawn(async move {
        let mut buf = [0u8; 4096];
        let mut cur_cols = cols;
        let mut cur_rows = rows;
        loop {
            tokio::select! {
                read_res = reader.read(&mut buf) => {
                    match read_res {
                        Ok(0) => {
                            st.emit_session_exit(&sid, Some(0), "exited", None);
                            break;
                        }
                        Ok(n) => {
                            let (clean, reply) = filter_telnet_iac(&buf[..n], cur_cols, cur_rows);
                            if !reply.is_empty() {
                                let _ = writer.write_all(&reply).await;
                            }
                            if !clean.is_empty() {
                                let text = String::from_utf8_lossy(&clean);
                                st.emit_session_data(&sid, &text);
                            }
                        }
                        Err(e) => {
                            st.emit_session_exit(&sid, None, "error", Some(e.to_string()));
                            break;
                        }
                    }
                }
                cmd = cmd_rx.recv() => {
                    match cmd {
                        Some(SessionCommand::Write(bytes)) => {
                            let _ = writer.write_all(&bytes).await;
                        }
                        Some(SessionCommand::Resize { cols: c, rows: r }) => {
                            cur_cols = c;
                            cur_rows = r;
                            let naws = [
                                IAC, SB, OPT_NAWS,
                                (c >> 8) as u8, (c & 0xff) as u8,
                                (r >> 8) as u8, (r & 0xff) as u8,
                                IAC, SE,
                            ];
                            let _ = writer.write_all(&naws).await;
                        }
                        Some(SessionCommand::Interrupt) => {
                            let _ = writer.write_all(&[0x03]).await;
                        }
                        Some(SessionCommand::Close) | None => {
                            let _ = writer.shutdown().await;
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
