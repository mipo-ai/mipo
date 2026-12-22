//! Lightweight pure-Rust local UDP DNS responder (RFC 1035) for `*.test` / local dev domains,
//! with optional forwarding to upstream resolvers for external domain queries.

use crate::state::DnsConfig;
use serde::{Deserialize, Serialize};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DnsStatus {
    pub running: bool,
    pub bound_addr: String,
    pub target_ip: String,
    pub suffixes: Vec<String>,
    pub upstream: String,
    pub queries_handled: u64,
    pub last_error: String,
}

pub struct LocalDnsServer {
    running: Arc<AtomicBool>,
    queries_handled: Arc<std::sync::atomic::AtomicU64>,
    bound_addr: Arc<Mutex<String>>,
    last_error: Arc<Mutex<String>>,
    handle: Mutex<Option<JoinHandle<()>>>,
}

impl LocalDnsServer {
    pub fn new() -> Self {
        Self {
            running: Arc::new(AtomicBool::new(false)),
            queries_handled: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            bound_addr: Arc::new(Mutex::new(String::new())),
            last_error: Arc::new(Mutex::new(String::new())),
            handle: Mutex::new(None),
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Relaxed)
    }

    pub fn status(&self, cfg: &DnsConfig) -> DnsStatus {
        DnsStatus {
            running: self.is_running(),
            bound_addr: self
                .bound_addr
                .lock()
                .map(|g| g.clone())
                .unwrap_or_else(|_| format!("{}:{}", cfg.listen_addr, cfg.port)),
            target_ip: cfg.target_ip.clone(),
            suffixes: cfg.wildcard_suffixes.clone(),
            upstream: cfg.upstream.clone(),
            queries_handled: self.queries_handled.load(Ordering::Relaxed),
            last_error: self.last_error.lock().map(|g| g.clone()).unwrap_or_default(),
        }
    }

    pub fn start(&self, cfg: DnsConfig, explicit_domains: Vec<String>) -> Result<DnsStatus, String> {
        self.stop();

        let bind_str = format!("{}:{}", cfg.listen_addr.trim(), cfg.port);
        let socket = UdpSocket::bind(&bind_str).map_err(|e| {
            let msg = format!("Failed to bind local DNS on {bind_str}: {e}");
            if let Ok(mut g) = self.last_error.lock() {
                *g = msg.clone();
            }
            msg
        })?;
        let actual_addr = socket
            .local_addr()
            .map(|a| a.to_string())
            .unwrap_or(bind_str);
        let _ = socket.set_read_timeout(Some(Duration::from_millis(250)));

        self.running.store(true, Ordering::SeqCst);
        if let Ok(mut g) = self.bound_addr.lock() {
            *g = actual_addr;
        }
        if let Ok(mut g) = self.last_error.lock() {
            g.clear();
        }

        let running_flag = Arc::clone(&self.running);
        let counter = Arc::clone(&self.queries_handled);
        let cfg_clone = cfg.clone();

        let jh = thread::spawn(move || {
            let mut buf = [0u8; 1500];
            while running_flag.load(Ordering::Relaxed) {
                match socket.recv_from(&mut buf) {
                    Ok((len, peer)) => {
                        if let Some(reply) = handle_dns_packet(&buf[..len], &cfg_clone, &explicit_domains) {
                            let _ = socket.send_to(&reply, peer);
                            counter.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    Err(err)
                        if matches!(
                            err.kind(),
                            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                        ) =>
                    {
                        continue;
                    }
                    Err(_) => break,
                }
            }
        });

        if let Ok(mut guard) = self.handle.lock() {
            *guard = Some(jh);
        }
        Ok(self.status(&cfg))
    }

    pub fn stop(&self) {
        self.running.store(false, Ordering::SeqCst);
        if let Ok(mut guard) = self.handle.lock()
            && let Some(jh) = guard.take()
        {
            let _ = jh.join();
        }
    }
}

impl Drop for LocalDnsServer {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn parse_question_name_and_qtype(pkt: &[u8]) -> Option<(String, u16, usize)> {
    if pkt.len() < 12 {
        return None;
    }
    let qdcount = u16::from_be_bytes([pkt[4], pkt[5]]);
    if qdcount == 0 {
        return None;
    }
    let mut pos = 12usize;
    let mut labels = Vec::new();
    while pos < pkt.len() {
        let len = pkt[pos] as usize;
        pos += 1;
        if len == 0 {
            break;
        }
        if len > 63 || pos + len > pkt.len() {
            return None;
        }
        let label = std::str::from_utf8(&pkt[pos..pos + len]).ok()?;
        labels.push(label.to_ascii_lowercase());
        pos += len;
    }
    if pos + 4 > pkt.len() {
        return None;
    }
    let qtype = u16::from_be_bytes([pkt[pos], pkt[pos + 1]]);
    let qend = pos + 4;
    Some((labels.join("."), qtype, qend))
}

pub fn matches_local_dns(qname: &str, cfg: &DnsConfig, explicit_domains: &[String]) -> bool {
    let q = qname.trim().trim_end_matches('.').to_ascii_lowercase();
    if q.is_empty() {
        return false;
    }
    if explicit_domains
        .iter()
        .any(|d| d.trim().eq_ignore_ascii_case(&q))
    {
        return true;
    }
    cfg.wildcard_suffixes.iter().any(|suffix| {
        let s = suffix.trim().trim_start_matches('.').to_ascii_lowercase();
        !s.is_empty() && (q == s || q.ends_with(&format!(".{s}")))
    })
}

pub fn build_local_dns_reply(pkt: &[u8], qend: usize, qtype: u16, target_ip: Ipv4Addr) -> Vec<u8> {
    let mut out = Vec::with_capacity(pkt.len() + 32);
    // Header: copy ID, set QR=1, AA=1, copy RD, RA=1
    out.extend_from_slice(&pkt[..2]);
    let rd = pkt[2] & 0x01;
    out.push(0x84 | rd); // QR=1, AA=1, RD
    out.push(0x80); // RA=1, RCODE=0
    out.extend_from_slice(&[0x00, 0x01]); // QDCOUNT=1
    let has_answer = qtype == 1 || qtype == 28;
    out.extend_from_slice(if has_answer { &[0x00, 0x01] } else { &[0x00, 0x00] }); // ANCOUNT
    out.extend_from_slice(&[0x00, 0x00, 0x00, 0x00]); // NSCOUNT, ARCOUNT
    // Echo Question section
    out.extend_from_slice(&pkt[12..qend]);

    if qtype == 1 {
        // Answer: pointer to offset 12 (0xC00C), TYPE A, CLASS IN, TTL 30s, RDLENGTH 4
        out.extend_from_slice(&[0xC0, 0x0C]);
        out.extend_from_slice(&[0x00, 0x01, 0x00, 0x01]);
        out.extend_from_slice(&30u32.to_be_bytes());
        out.extend_from_slice(&4u16.to_be_bytes());
        out.extend_from_slice(&target_ip.octets());
    } else if qtype == 28 {
        out.extend_from_slice(&[0xC0, 0x0C]);
        out.extend_from_slice(&[0x00, 0x1C, 0x00, 0x01]);
        out.extend_from_slice(&30u32.to_be_bytes());
        out.extend_from_slice(&16u16.to_be_bytes());
        out.extend_from_slice(&Ipv6Addr::LOCALHOST.octets());
    }
    out
}

pub fn handle_dns_packet(
    pkt: &[u8],
    cfg: &DnsConfig,
    explicit_domains: &[String],
) -> Option<Vec<u8>> {
    let (qname, qtype, qend) = parse_question_name_and_qtype(pkt)?;
    if matches_local_dns(&qname, cfg, explicit_domains) {
        let ip = cfg
            .target_ip
            .trim()
            .parse::<Ipv4Addr>()
            .unwrap_or(Ipv4Addr::LOCALHOST);
        return Some(build_local_dns_reply(pkt, qend, qtype, ip));
    }
    forward_upstream_dns(pkt, &cfg.upstream)
}

fn forward_upstream_dns(pkt: &[u8], upstream: &str) -> Option<Vec<u8>> {
    let upstream_addr: SocketAddr = upstream.trim().parse().ok()?;
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    let _ = sock.set_read_timeout(Some(Duration::from_millis(1200)));
    sock.send_to(pkt, upstream_addr).ok()?;
    let mut buf = [0u8; 1500];
    let (len, _) = sock.recv_from(&mut buf).ok()?;
    Some(buf[..len].to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode_dns_query(domain: &str, id: u16) -> Vec<u8> {
        let mut pkt = vec![
            (id >> 8) as u8,
            (id & 0xff) as u8,
            0x01,
            0x00,
            0x00,
            0x01,
            0x00,
            0x00,
            0x00,
            0x00,
            0x00,
            0x00,
        ];
        for label in domain.split('.') {
            pkt.push(label.len() as u8);
            pkt.extend_from_slice(label.as_bytes());
        }
        pkt.push(0);
        pkt.extend_from_slice(&[0x00, 0x01, 0x00, 0x01]);
        pkt
    }

    #[test]
    fn loopback_udp_dns_resolves_local_test_domain() {
        let srv = LocalDnsServer::new();
        let cfg = DnsConfig {
            enabled: true,
            listen_addr: "127.0.0.1".into(),
            port: 0, // ephemeral OS-assigned port
            wildcard_suffixes: vec!["test".into()],
            target_ip: "127.0.0.1".into(),
            upstream: "127.0.0.1:9".into(),
        };
        let status = srv.start(cfg, vec!["custom.local".into()]).unwrap();
        assert!(status.running);

        let client = UdpSocket::bind("127.0.0.1:0").unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let req = encode_dns_query("api.demo.test", 0x1234);
        client.send_to(&req, &status.bound_addr).unwrap();

        let mut resp = [0u8; 512];
        let (len, _) = client.recv_from(&mut resp).unwrap();
        assert!(len >= req.len() + 16);
        assert_eq!(resp[0], 0x12);
        assert_eq!(resp[1], 0x34);
        assert_eq!(resp[7], 1); // ANCOUNT=1
        assert_eq!(&resp[len - 4..len], &[127, 0, 0, 1]);

        srv.stop();
        assert!(!srv.is_running());
    }
}
