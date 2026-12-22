use super::ssh::connect_ssh_handle;
use super::state::{AppState, PortForwardEntry, now_millis};
use anyhow::{Context, Result, anyhow};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{RwLock, oneshot};

fn emit_pf_update(state: &AppState, entry: &PortForwardEntry) {
    state.emit(json!({
        "type": "portforward:status",
        "tunnelId": entry.tunnel_id,
        "status": entry.status,
        "error": entry.error,
    }));
    state.emit(json!({
        "type": "portforward:runtime",
        "event": {
            "epoch": state.pf_epoch,
            "revision": entry.revision,
            "kind": "upsert",
            "record": {
                "ruleId": entry.rule_id,
                "tunnelId": entry.tunnel_id,
                "phase": entry.status,
                "error": entry.error,
                "revision": entry.revision,
                "updatedAt": entry.updated_at,
            }
        }
    }));
}

async fn handle_socks5_conn(
    mut stream: TcpStream,
    handle: Arc<russh::client::Handle<super::ssh::SshClientHandler>>,
) -> Result<()> {
    let mut head = [0u8; 2];
    stream.read_exact(&mut head).await?;
    if head[0] != 5 {
        return Err(anyhow!("not SOCKS5"));
    }
    let mut methods = vec![0u8; head[1] as usize];
    stream.read_exact(&mut methods).await?;
    stream.write_all(&[5, 0]).await?;

    let mut req = [0u8; 4];
    stream.read_exact(&mut req).await?;
    if req[0] != 5 || req[1] != 1 {
        stream.write_all(&[5, 7, 0, 1, 0, 0, 0, 0, 0, 0]).await?;
        return Err(anyhow!("unsupported SOCKS5 command"));
    }
    let dst_host = match req[3] {
        1 => {
            let mut b = [0u8; 4];
            stream.read_exact(&mut b).await?;
            Ipv4Addr::from(b).to_string()
        }
        3 => {
            let mut l = [0u8; 1];
            stream.read_exact(&mut l).await?;
            let mut b = vec![0u8; l[0] as usize];
            stream.read_exact(&mut b).await?;
            String::from_utf8_lossy(&b).to_string()
        }
        4 => {
            let mut b = [0u8; 16];
            stream.read_exact(&mut b).await?;
            Ipv6Addr::from(b).to_string()
        }
        _ => return Err(anyhow!("unsupported SOCKS5 atyp")),
    };
    let mut port_b = [0u8; 2];
    stream.read_exact(&mut port_b).await?;
    let dst_port = u16::from_be_bytes(port_b);

    let channel = match handle
        .channel_open_direct_tcpip(&dst_host, dst_port as u32, "127.0.0.1", 0)
        .await
    {
        Ok(c) => c,
        Err(e) => {
            let _ = stream.write_all(&[5, 5, 0, 1, 0, 0, 0, 0, 0, 0]).await;
            return Err(e.into());
        }
    };
    stream.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).await?;
    let mut ssh_stream = channel.into_stream();
    let _ = tokio::io::copy_bidirectional(&mut stream, &mut ssh_stream).await;
    Ok(())
}

pub async fn start_port_forward(state: Arc<AppState>, opts: &Value) -> Result<Value> {
    let tunnel_id = opts
        .get("tunnelId")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("pf-{}", uuid::Uuid::new_v4()));
    let rule_id = opts.get("ruleId").and_then(|v| v.as_str()).map(|s| s.to_string());
    let kind = opts
        .get("type")
        .and_then(|v| v.as_str())
        .unwrap_or("local")
        .to_string();
    let local_port = opts.get("localPort").and_then(|v| v.as_u64()).unwrap_or(0) as u16;
    let bind_address = opts
        .get("bindAddress")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("127.0.0.1")
        .to_string();
    let remote_host = opts
        .get("remoteHost")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("127.0.0.1")
        .to_string();
    let remote_port = opts.get("remotePort").and_then(|v| v.as_u64()).unwrap_or(0) as u16;

    // Stop any previous tunnel with the same ID.
    let _ = stop_port_forward(&state, &tunnel_id).await;

    let remote_forwards = Arc::new(RwLock::new(HashMap::new()));
    let (handle, _) = connect_ssh_handle(state.clone(), &tunnel_id, opts, remote_forwards.clone()).await?;
    let (stop_tx, mut stop_rx) = oneshot::channel::<()>();

    let actual_local_port = match kind.as_str() {
        "local" => {
            if remote_port == 0 {
                return Err(anyhow!("local port forward requires remotePort"));
            }
            let listener = TcpListener::bind((bind_address.as_str(), local_port))
                .await
                .with_context(|| format!("bind {bind_address}:{local_port}"))?;
            let bound = listener.local_addr()?.port();
            let st = state.clone();
            let tid = tunnel_id.clone();
            let h = handle.clone();
            let rhost = remote_host.clone();
            tokio::spawn(async move {
                loop {
                    tokio::select! {
                        _ = &mut stop_rx => break,
                        acc = listener.accept() => {
                            match acc {
                                Ok((mut tcp, peer)) => {
                                    let h2 = h.clone();
                                    let rh = rhost.clone();
                                    tokio::spawn(async move {
                                        if let Ok(ch) = h2.channel_open_direct_tcpip(&rh, remote_port as u32, &peer.ip().to_string(), peer.port() as u32).await {
                                            let mut ssh_stream = ch.into_stream();
                                            let _ = tokio::io::copy_bidirectional(&mut tcp, &mut ssh_stream).await;
                                        }
                                    });
                                }
                                Err(_) => break,
                            }
                        }
                    }
                }
                let _ = h.disconnect(russh::Disconnect::ByApplication, "", "en").await;
                st.port_forwards.write().await.remove(&tid);
            });
            bound
        }
        "dynamic" => {
            let listener = TcpListener::bind((bind_address.as_str(), local_port))
                .await
                .with_context(|| format!("bind SOCKS5 {bind_address}:{local_port}"))?;
            let bound = listener.local_addr()?.port();
            let st = state.clone();
            let tid = tunnel_id.clone();
            let h = handle.clone();
            tokio::spawn(async move {
                loop {
                    tokio::select! {
                        _ = &mut stop_rx => break,
                        acc = listener.accept() => {
                            match acc {
                                Ok((tcp, _)) => {
                                    let h2 = h.clone();
                                    tokio::spawn(async move {
                                        let _ = handle_socks5_conn(tcp, h2).await;
                                    });
                                }
                                Err(_) => break,
                            }
                        }
                    }
                }
                let _ = h.disconnect(russh::Disconnect::ByApplication, "", "en").await;
                st.port_forwards.write().await.remove(&tid);
            });
            bound
        }
        "remote" => {
            let rport = if remote_port > 0 { remote_port } else { local_port };
            remote_forwards
                .write()
                .await
                .insert((bind_address.clone(), rport as u32), (remote_host.clone(), local_port));
            remote_forwards
                .write()
                .await
                .insert(("".to_string(), rport as u32), (remote_host.clone(), local_port));
            let bound_remote = handle
                .tcpip_forward(&bind_address, rport as u32)
                .await
                .context("SSH tcpip_forward failed")?;
            if bound_remote > 0 && bound_remote != rport as u32 {
                remote_forwards
                    .write()
                    .await
                    .insert(("".to_string(), bound_remote), (remote_host.clone(), local_port));
            }
            let st = state.clone();
            let tid = tunnel_id.clone();
            let h = handle.clone();
            let baddr = bind_address.clone();
            tokio::spawn(async move {
                let _ = stop_rx.await;
                let _ = h.cancel_tcpip_forward(&baddr, rport as u32).await;
                let _ = h.disconnect(russh::Disconnect::ByApplication, "", "en").await;
                st.port_forwards.write().await.remove(&tid);
            });
            local_port
        }
        other => return Err(anyhow!("unsupported port forward type: {other}")),
    };

    let rev = state.next_pf_revision();
    let entry = PortForwardEntry {
        tunnel_id: tunnel_id.clone(),
        rule_id,
        kind,
        local_port: actual_local_port,
        status: "active".to_string(),
        error: None,
        revision: rev,
        updated_at: now_millis(),
        stop_tx: Some(stop_tx),
    };
    emit_pf_update(&state, &entry);
    state.port_forwards.write().await.insert(tunnel_id.clone(), entry);

    Ok(json!({
        "tunnelId": tunnel_id,
        "success": true,
        "localPort": actual_local_port,
        "status": "active",
    }))
}

pub async fn stop_port_forward(state: &AppState, tunnel_id: &str) -> Value {
    let removed = state.port_forwards.write().await.remove(tunnel_id);
    if let Some(mut entry) = removed {
        if let Some(tx) = entry.stop_tx.take() {
            let _ = tx.send(());
        }
        let rev = state.next_pf_revision();
        state.emit(json!({
            "type": "portforward:status",
            "tunnelId": entry.tunnel_id,
            "status": "inactive",
        }));
        state.emit(json!({
            "type": "portforward:runtime",
            "event": {
                "epoch": state.pf_epoch,
                "revision": rev,
                "kind": "remove",
                "tunnelId": entry.tunnel_id,
                "ruleId": entry.rule_id,
            }
        }));
    }
    json!({ "success": true })
}

pub async fn stop_port_forward_by_rule_id(state: &AppState, rule_id: &str) -> Value {
    let matching: Vec<String> = state
        .port_forwards
        .read()
        .await
        .values()
        .filter(|e| e.rule_id.as_deref() == Some(rule_id))
        .map(|e| e.tunnel_id.clone())
        .collect();
    for tid in matching {
        stop_port_forward(state, &tid).await;
    }
    json!({ "success": true })
}

pub async fn stop_all_port_forwards(state: &AppState) -> Value {
    let ids: Vec<String> = state.port_forwards.read().await.keys().cloned().collect();
    for tid in ids {
        stop_port_forward(state, &tid).await;
    }
    json!({ "success": true })
}

pub async fn get_port_forward_status(state: &AppState, tunnel_id: &str) -> Value {
    let map = state.port_forwards.read().await;
    if let Some(e) = map.get(tunnel_id) {
        json!({
            "tunnelId": e.tunnel_id,
            "status": e.status,
            "type": e.kind,
            "error": e.error,
        })
    } else {
        json!({
            "tunnelId": tunnel_id,
            "status": "inactive",
        })
    }
}

pub async fn list_port_forwards(state: &AppState) -> Value {
    let map = state.port_forwards.read().await;
    let list: Vec<Value> = map
        .values()
        .map(|e| {
            json!({
                "tunnelId": e.tunnel_id,
                "ruleId": e.rule_id,
                "status": e.status,
                "type": e.kind,
                "localPort": e.local_port,
                "error": e.error,
            })
        })
        .collect();
    Value::Array(list)
}

pub async fn get_port_forward_snapshot(state: &AppState) -> Value {
    let map = state.port_forwards.read().await;
    let records: Vec<Value> = map
        .values()
        .map(|e| {
            json!({
                "ruleId": e.rule_id,
                "tunnelId": e.tunnel_id,
                "phase": e.status,
                "error": e.error,
                "revision": e.revision,
                "updatedAt": e.updated_at,
            })
        })
        .collect();
    json!({
        "epoch": state.pf_epoch,
        "revision": state.pf_revision.load(std::sync::atomic::Ordering::SeqCst),
        "records": records,
    })
}
