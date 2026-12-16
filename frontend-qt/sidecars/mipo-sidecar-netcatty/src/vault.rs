use crate::crypto::CredentialCrypto;
use mipo_sidecar_rpc::now_ms;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

const ENC_PREFIX: &str = "enc:v1:";

pub fn new_id(prefix: &str) -> String {
    format!("{prefix}-{}", &Uuid::new_v4().simple().to_string()[..12])
}

fn is_encrypted(val: &str) -> bool {
    val.starts_with(ENC_PREFIX)
}

fn strip_enc(val: &str) -> &str {
    val.strip_prefix(ENC_PREFIX).unwrap_or(val)
}

pub fn encrypt_secret(crypto: &CredentialCrypto, plain: &str) -> String {
    if plain.is_empty() || is_encrypted(plain) {
        return plain.to_owned();
    }
    match crypto.encrypt(plain) {
        Ok(ct) if !ct.is_empty() => format!("{ENC_PREFIX}{ct}"),
        _ => plain.to_owned(),
    }
}

pub fn decrypt_secret(crypto: &CredentialCrypto, stored: &str) -> String {
    if stored.is_empty() {
        return String::new();
    }
    if !is_encrypted(stored) {
        return stored.to_owned();
    }
    crypto.decrypt(strip_enc(stored)).unwrap_or_default()
}

pub struct NetcattyVault {
    pub data_dir: PathBuf,
    pub hosts_raw: Vec<Value>,
    pub keys_raw: Vec<Value>,
    pub snippets: Vec<Value>,
    pub port_forwards_raw: Vec<Value>,
    pub known_hosts: Vec<Value>,
    pub live_pf_states: HashMap<String, Value>,
    pub active_sessions: Vec<Value>,
    pub transfers: Vec<Value>,
    pub available_shells: Vec<Value>,
    pub default_shell: String,
    pub session_buffers: HashMap<String, Vec<u8>>,
    pub pending_host_key_prompts: HashMap<String, Value>,
}

const MAX_SESSION_BUFFER_BYTES: usize = 512 * 1024;

impl NetcattyVault {
    pub fn new(data_dir: PathBuf) -> Self {
        let mut v = Self {
            data_dir,
            hosts_raw: Vec::new(),
            keys_raw: Vec::new(),
            snippets: Vec::new(),
            port_forwards_raw: Vec::new(),
            known_hosts: Vec::new(),
            live_pf_states: HashMap::new(),
            active_sessions: Vec::new(),
            transfers: Vec::new(),
            available_shells: Vec::new(),
            default_shell: String::new(),
            session_buffers: HashMap::new(),
            pending_host_key_prompts: HashMap::new(),
        };
        v.load_from_disk();
        v
    }

    pub fn vault_file_path(&self) -> PathBuf {
        self.data_dir.join("netcatty-vault.json")
    }

    pub fn load_from_disk(&mut self) {
        let path = self.vault_file_path();
        if let Ok(raw) = fs::read_to_string(&path)
            && let Ok(root) = serde_json::from_str::<Value>(&raw)
            && root.is_object()
        {
            self.hosts_raw = root["hosts"].as_array().cloned().unwrap_or_default();
            self.keys_raw = root["keys"].as_array().cloned().unwrap_or_default();
            self.snippets = root["snippets"].as_array().cloned().unwrap_or_default();
            self.port_forwards_raw = root["portForwards"].as_array().cloned().unwrap_or_default();
            self.known_hosts = root["knownHosts"].as_array().cloned().unwrap_or_default();
            return;
        }
        if self.snippets.is_empty() {
            self.snippets = vec![
                json!({
                    "id": "snip-sysinfo",
                    "name": "系统负载与内存",
                    "group": "运维常用",
                    "command": "uname -a && uptime && free -h 2>/dev/null || vm_stat"
                }),
                json!({
                    "id": "snip-disk",
                    "name": "磁盘空间检查",
                    "group": "运维常用",
                    "command": "df -h"
                }),
                json!({
                    "id": "snip-ports",
                    "name": "监听端口列表",
                    "group": "网络排查",
                    "command": "ss -tulpn 2>/dev/null || netstat -tulpn 2>/dev/null || lsof -iTCP -sTCP:LISTEN -P -n"
                }),
                json!({
                    "id": "snip-docker",
                    "name": "Docker 容器状态",
                    "group": "容器管理",
                    "command": "docker ps --format 'table {{.Names}}\\t{{.Status}}\\t{{.Ports}}'"
                }),
            ];
        }
    }

    pub fn persist_to_disk(&self) {
        let _ = fs::create_dir_all(&self.data_dir);
        let root = json!({
            "schemaVersion": 1,
            "hosts": self.hosts_raw,
            "keys": self.keys_raw,
            "snippets": self.snippets,
            "portForwards": self.port_forwards_raw,
            "knownHosts": self.known_hosts,
        });
        if let Ok(text) = serde_json::to_string_pretty(&root) {
            let dest = self.vault_file_path();
            let tmp = dest.with_extension("json.tmp");
            if fs::write(&tmp, text.as_bytes()).is_ok() {
                let _ = fs::rename(&tmp, &dest);
            } else {
                let _ = fs::write(&dest, text.as_bytes());
            }
        }
    }

    pub fn public_hosts(&self) -> Vec<Value> {
        self.hosts_raw
            .iter()
            .map(|v| {
                let mut m = v.as_object().cloned().unwrap_or_default();
                let has_pw = !m
                    .get("password")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .is_empty();
                let has_key = !m
                    .get("keyId")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .is_empty()
                    || !m
                        .get("privateKey")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .is_empty();
                m.remove("password");
                m.remove("privateKey");
                m.remove("passphrase");
                m.insert("hasPassword".to_owned(), Value::Bool(has_pw));
                m.insert("hasKey".to_owned(), Value::Bool(has_key));
                Value::Object(m)
            })
            .collect()
    }

    pub fn public_keys(&self) -> Vec<Value> {
        self.keys_raw
            .iter()
            .map(|v| {
                let mut m = v.as_object().cloned().unwrap_or_default();
                let has_priv = !m
                    .get("privateKey")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .is_empty();
                m.remove("privateKey");
                m.remove("passphrase");
                m.insert("hasPrivateKey".to_owned(), Value::Bool(has_priv));
                Value::Object(m)
            })
            .collect()
    }

    pub fn public_port_forwards(&self) -> Vec<Value> {
        self.port_forwards_raw
            .iter()
            .map(|v| {
                let mut m = v.as_object().cloned().unwrap_or_default();
                let rid = m.get("id").and_then(Value::as_str).unwrap_or("");
                if let Some(live) = self.live_pf_states.get(rid) {
                    m.insert(
                        "status".to_owned(),
                        json!(live["status"].as_str().unwrap_or("stopped")),
                    );
                    m.insert(
                        "error".to_owned(),
                        json!(live["error"].as_str().unwrap_or("")),
                    );
                    m.insert(
                        "tunnelId".to_owned(),
                        json!(live["tunnelId"].as_str().unwrap_or("")),
                    );
                } else {
                    m.insert("status".to_owned(), json!("stopped"));
                    m.insert("error".to_owned(), json!(""));
                    m.insert("tunnelId".to_owned(), json!(""));
                }
                Value::Object(m)
            })
            .collect()
    }

    pub fn vault_snapshot(&self) -> Value {
        json!({
            "hosts": self.public_hosts(),
            "keys": self.public_keys(),
            "snippets": self.snippets,
            "portForwards": self.public_port_forwards(),
        })
    }

    pub fn full_state_snapshot(&self) -> Value {
        json!({
            "engineReady": true,
            "engineError": "",
            "hosts": self.public_hosts(),
            "keys": self.public_keys(),
            "snippets": self.snippets,
            "portForwards": self.public_port_forwards(),
            "activeSessions": self.active_sessions,
            "transfers": self.transfers,
            "availableShells": self.available_shells,
            "defaultShell": self.default_shell,
        })
    }

    pub fn find_host_raw(&self, id: &str) -> Option<Value> {
        self.hosts_raw
            .iter()
            .find(|h| h["id"].as_str() == Some(id))
            .cloned()
    }

    pub fn find_key_raw(&self, id: &str) -> Option<Value> {
        self.keys_raw
            .iter()
            .find(|k| k["id"].as_str() == Some(id))
            .cloned()
    }

    pub fn find_pf_raw(&self, id: &str) -> Option<Value> {
        self.port_forwards_raw
            .iter()
            .find(|r| r["id"].as_str() == Some(id))
            .cloned()
    }

    pub fn append_session_output(&mut self, sid: &str, bytes: &[u8]) {
        let buf = self.session_buffers.entry(sid.to_owned()).or_default();
        buf.extend_from_slice(bytes);
        if buf.len() > MAX_SESSION_BUFFER_BYTES {
            let drain = buf.len() - (MAX_SESSION_BUFFER_BYTES * 3 / 4);
            buf.drain(0..drain);
        }
    }

    pub fn save_host(&mut self, crypto: &CredentialCrypto, host: &Value) -> Value {
        let mut next = host.as_object().cloned().unwrap_or_default();
        let id = next
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| new_id("host"));
        next.insert("id".to_owned(), json!(id));

        let proto = next
            .get("protocol")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("ssh")
            .to_ascii_lowercase();
        next.insert("protocol".to_owned(), json!(proto));

        if next.get("port").and_then(Value::as_i64).unwrap_or(0) <= 0 {
            next.insert(
                "port".to_owned(),
                json!(if proto == "telnet" { 23 } else { 22 }),
            );
        }
        if next
            .get("label")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("")
            .is_empty()
        {
            let hn = next
                .get("hostname")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_owned();
            next.insert("label".to_owned(), json!(hn));
        }
        if next
            .get("group")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("")
            .is_empty()
        {
            next.insert("group".to_owned(), json!("默认分组"));
        }
        next.insert("updatedAt".to_owned(), json!(now_ms()));

        let existing = self.find_host_raw(&id);
        let clear_pw = next
            .get("clearPassword")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if next
            .get("password")
            .and_then(Value::as_str)
            .unwrap_or("")
            .is_empty()
            && !clear_pw
            && let Some(ex) = existing.as_ref()
            && let Some(pw) = ex["password"].as_str()
        {
            next.insert("password".to_owned(), json!(pw));
        }
        if next
            .get("privateKey")
            .and_then(Value::as_str)
            .unwrap_or("")
            .is_empty()
            && let Some(ex) = existing.as_ref()
            && let Some(pk) = ex["privateKey"].as_str()
        {
            next.insert("privateKey".to_owned(), json!(pk));
        }
        if next
            .get("passphrase")
            .and_then(Value::as_str)
            .unwrap_or("")
            .is_empty()
            && let Some(ex) = existing.as_ref()
            && let Some(pp) = ex["passphrase"].as_str()
        {
            next.insert("passphrase".to_owned(), json!(pp));
        }
        next.remove("clearPassword");
        next.remove("hasPassword");
        next.remove("hasKey");

        for secret_field in ["password", "privateKey", "passphrase"] {
            if let Some(raw) = next.get(secret_field).and_then(Value::as_str)
                && !raw.is_empty()
                && !is_encrypted(raw)
            {
                let enc = encrypt_secret(crypto, raw);
                next.insert(secret_field.to_owned(), json!(enc));
            }
        }

        let val = Value::Object(next.clone());
        if let Some(pos) = self.hosts_raw.iter().position(|h| h["id"].as_str() == Some(&id)) {
            self.hosts_raw[pos] = val.clone();
        } else {
            self.hosts_raw.insert(0, val.clone());
        }
        self.persist_to_disk();
        val
    }

    pub fn delete_host(&mut self, id: &str) -> bool {
        if let Some(pos) = self.hosts_raw.iter().position(|h| h["id"].as_str() == Some(id)) {
            self.hosts_raw.remove(pos);
            self.persist_to_disk();
            true
        } else {
            false
        }
    }

    pub fn save_key(&mut self, crypto: &CredentialCrypto, key: &Value) -> Value {
        let mut next = key.as_object().cloned().unwrap_or_default();
        let id = next
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| new_id("key"));
        next.insert("id".to_owned(), json!(id));
        if next
            .get("label")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("")
            .is_empty()
        {
            next.insert("label".to_owned(), json!("SSH 密钥"));
        }
        next.insert("updatedAt".to_owned(), json!(now_ms()));
        next.remove("hasPrivateKey");

        let existing = self.find_key_raw(&id);
        for field in ["privateKey", "passphrase"] {
            if next
                .get(field)
                .and_then(Value::as_str)
                .unwrap_or("")
                .is_empty()
                && let Some(ex) = existing.as_ref()
                && let Some(v) = ex[field].as_str()
            {
                next.insert(field.to_owned(), json!(v));
            }
            if let Some(raw) = next.get(field).and_then(Value::as_str)
                && !raw.is_empty()
                && !is_encrypted(raw)
            {
                let enc = encrypt_secret(crypto, raw);
                next.insert(field.to_owned(), json!(enc));
            }
        }

        let val = Value::Object(next);
        if let Some(pos) = self.keys_raw.iter().position(|k| k["id"].as_str() == Some(&id)) {
            self.keys_raw[pos] = val.clone();
        } else {
            self.keys_raw.insert(0, val.clone());
        }
        self.persist_to_disk();
        val
    }

    pub fn delete_key(&mut self, id: &str) -> bool {
        if let Some(pos) = self.keys_raw.iter().position(|k| k["id"].as_str() == Some(id)) {
            self.keys_raw.remove(pos);
            self.persist_to_disk();
            true
        } else {
            false
        }
    }

    pub fn save_snippet(&mut self, snippet: &Value) -> Value {
        let mut next = snippet.as_object().cloned().unwrap_or_default();
        let id = next
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| new_id("snip"));
        next.insert("id".to_owned(), json!(id));
        if next
            .get("group")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("")
            .is_empty()
        {
            next.insert("group".to_owned(), json!("默认片段"));
        }
        let val = Value::Object(next);
        if let Some(pos) = self.snippets.iter().position(|s| s["id"].as_str() == Some(&id)) {
            self.snippets[pos] = val.clone();
        } else {
            self.snippets.insert(0, val.clone());
        }
        self.persist_to_disk();
        val
    }

    pub fn delete_snippet(&mut self, id: &str) -> bool {
        if let Some(pos) = self.snippets.iter().position(|s| s["id"].as_str() == Some(id)) {
            self.snippets.remove(pos);
            self.persist_to_disk();
            true
        } else {
            false
        }
    }

    pub fn save_port_forward(&mut self, rule: &Value) -> Value {
        let mut next = rule.as_object().cloned().unwrap_or_default();
        let id = next
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| new_id("pf"));
        next.insert("id".to_owned(), json!(id));
        next.remove("status");
        next.remove("error");
        next.remove("tunnelId");
        if next
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("")
            .is_empty()
        {
            next.insert("type".to_owned(), json!("local"));
        }
        if next
            .get("bindAddress")
            .and_then(Value::as_str)
            .unwrap_or("")
            .is_empty()
        {
            next.insert("bindAddress".to_owned(), json!("127.0.0.1"));
        }
        if next
            .get("remoteHost")
            .and_then(Value::as_str)
            .unwrap_or("")
            .is_empty()
        {
            next.insert("remoteHost".to_owned(), json!("127.0.0.1"));
        }
        let val = Value::Object(next);
        if let Some(pos) = self
            .port_forwards_raw
            .iter()
            .position(|r| r["id"].as_str() == Some(&id))
        {
            self.port_forwards_raw[pos] = val.clone();
        } else {
            self.port_forwards_raw.insert(0, val.clone());
        }
        self.persist_to_disk();
        val
    }

    pub fn delete_port_forward(&mut self, id: &str) -> bool {
        if let Some(pos) = self
            .port_forwards_raw
            .iter()
            .position(|r| r["id"].as_str() == Some(id))
        {
            self.port_forwards_raw.remove(pos);
            self.persist_to_disk();
            true
        } else {
            false
        }
    }

    pub fn record_known_host(&mut self, prompt: &Value) {
        let host = prompt["hostname"].as_str().unwrap_or("");
        let port = prompt["port"].as_i64().unwrap_or(22);
        let fp = prompt["fingerprint"].as_str().unwrap_or("");
        let key_type = prompt["keyType"].as_str().unwrap_or("");
        if host.is_empty() || fp.is_empty() {
            return;
        }
        for kh in &mut self.known_hosts {
            if kh["hostname"].as_str() == Some(host) && kh["port"].as_i64() == Some(port) {
                if let Some(obj) = kh.as_object_mut() {
                    obj.insert("fingerprint".to_owned(), json!(fp));
                    obj.insert("keyType".to_owned(), json!(key_type));
                }
                self.persist_to_disk();
                return;
            }
        }
        self.known_hosts.push(json!({
            "id": new_id("kh"),
            "hostname": host,
            "port": port,
            "fingerprint": fp,
            "keyType": key_type,
        }));
        self.persist_to_disk();
    }

    pub fn resolve_host_ssh_params(&self, crypto: &CredentialCrypto, host: &Value) -> Map<String, Value> {
        let mut pw_stored = host["password"].as_str().unwrap_or("").to_owned();
        let mut key_stored = host["privateKey"].as_str().unwrap_or("").to_owned();
        let mut pp_stored = host["passphrase"].as_str().unwrap_or("").to_owned();
        let mut key_label = String::new();

        if let Some(key_id) = host["keyId"].as_str().map(str::trim).filter(|s| !s.is_empty())
            && let Some(k) = self.find_key_raw(key_id)
        {
            key_stored = k["privateKey"].as_str().unwrap_or("").to_owned();
            pp_stored = k["passphrase"].as_str().unwrap_or("").to_owned();
            key_label = k["label"].as_str().unwrap_or("").to_owned();
        }
        // If host has id and empty secrets in incoming object, merge stored host secrets
        if let Some(hid) = host["id"].as_str().map(str::trim).filter(|s| !s.is_empty())
            && let Some(stored) = self.find_host_raw(hid)
        {
            if pw_stored.is_empty() {
                pw_stored = stored["password"].as_str().unwrap_or("").to_owned();
            }
            if key_stored.is_empty() {
                key_stored = stored["privateKey"].as_str().unwrap_or("").to_owned();
            }
            if pp_stored.is_empty() {
                pp_stored = stored["passphrase"].as_str().unwrap_or("").to_owned();
            }
        }

        let plain_pw = decrypt_secret(crypto, &pw_stored);
        let plain_key = decrypt_secret(crypto, &key_stored);
        let plain_pp = decrypt_secret(crypto, &pp_stored);

        let mut p = Map::new();
        p.insert(
            "hostname".to_owned(),
            json!(host["hostname"].as_str().unwrap_or("").trim()),
        );
        p.insert("port".to_owned(), json!(host["port"].as_i64().unwrap_or(22)));
        let user = host["username"].as_str().unwrap_or("").trim();
        p.insert(
            "username".to_owned(),
            json!(if user.is_empty() { "root" } else { user }),
        );
        if !plain_pw.is_empty() {
            p.insert("password".to_owned(), json!(plain_pw));
        }
        if !plain_key.is_empty() {
            p.insert("privateKey".to_owned(), json!(plain_key));
        }
        if !plain_pp.is_empty() {
            p.insert("passphrase".to_owned(), json!(plain_pp));
        }
        if !key_label.is_empty() {
            p.insert("keyLabel".to_owned(), json!(key_label));
        }
        if let Some(id_file) = host["identityFile"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
            p.insert("privateKeyPath".to_owned(), json!(id_file));
        }
        p.insert("knownHosts".to_owned(), Value::Array(self.known_hosts.clone()));
        p
    }

    pub fn import_ssh_config_text(&mut self, text: &str) -> (usize, String) {
        if text.trim().is_empty() {
            return (0, "未找到 ~/.ssh/config 或配置为空".to_owned());
        }
        #[derive(Default)]
        struct ParsedHost {
            alias: String,
            hostname: String,
            username: String,
            port: i64,
            identity_file: String,
        }
        let mut parsed = Vec::new();
        let mut cur = ParsedHost { port: 22, ..Default::default() };
        let mut in_host = false;
        let flush = |in_h: bool, mut c: ParsedHost, out: &mut Vec<ParsedHost>| {
            if in_h && !c.alias.is_empty() && !c.alias.contains('*') && !c.alias.contains('?') {
                if c.hostname.is_empty() {
                    c.hostname = c.alias.clone();
                }
                out.push(c);
            }
        };

        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let parts: Vec<&str> = line
                .split(|c: char| c.is_whitespace() || c == '=')
                .filter(|s| !s.is_empty())
                .collect();
            if parts.len() < 2 {
                continue;
            }
            let key = parts[0].to_ascii_lowercase();
            let val = parts[1];
            if key == "host" {
                flush(in_host, cur, &mut parsed);
                cur = ParsedHost {
                    alias: val.to_owned(),
                    port: 22,
                    ..Default::default()
                };
                in_host = true;
            } else if in_host {
                match key.as_str() {
                    "hostname" => cur.hostname = val.to_owned(),
                    "user" => cur.username = val.to_owned(),
                    "port" => cur.port = val.parse::<i64>().unwrap_or(22).max(1),
                    "identityfile" => cur.identity_file = val.to_owned(),
                    _ => {}
                }
            }
        }
        flush(in_host, cur, &mut parsed);

        let mut added = 0usize;
        for h in parsed {
            let uname = if h.username.is_empty() { "root" } else { &h.username };
            let dup = self.hosts_raw.iter().any(|em| {
                em["hostname"].as_str() == Some(&h.hostname)
                    && em["port"].as_i64() == Some(h.port)
                    && em["username"].as_str() == Some(uname)
            });
            if dup {
                continue;
            }
            let mut m = Map::new();
            m.insert("id".to_owned(), json!(new_id("host")));
            m.insert("label".to_owned(), json!(h.alias));
            m.insert("hostname".to_owned(), json!(h.hostname));
            m.insert("port".to_owned(), json!(h.port));
            m.insert("username".to_owned(), json!(uname));
            m.insert("protocol".to_owned(), json!("ssh"));
            m.insert("group".to_owned(), json!("SSH Config 导入"));
            if !h.identity_file.is_empty() {
                m.insert("identityFile".to_owned(), json!(h.identity_file));
            }
            m.insert("updatedAt".to_owned(), json!(now_ms()));
            self.hosts_raw.push(Value::Object(m));
            added += 1;
        }
        if added > 0 {
            self.persist_to_disk();
        }
        let msg = if added > 0 {
            format!("成功从 ~/.ssh/config 导入 {added} 台主机")
        } else {
            "~/.ssh/config 中的主机均已存在，无新增项".to_owned()
        };
        (added, msg)
    }

    pub fn update_session_status(&mut self, sid: &str, status: &str, err: &str) {
        for s in &mut self.active_sessions {
            if s["sessionId"].as_str() == Some(sid) {
                if let Some(obj) = s.as_object_mut() {
                    obj.insert("status".to_owned(), json!(status));
                    if !err.is_empty() {
                        obj.insert("error".to_owned(), json!(err));
                    }
                }
                break;
            }
        }
    }
}

pub fn resolve_data_dir() -> PathBuf {
    let dir = mipo_sidecar_rpc::app_data_dir("mipo-netcatty");
    // Seamless legacy vault migration if netcatty-vault.json exists in $MIPO_DATA_ROOT/netcatty
    if !dir.join("netcatty-vault.json").exists()
        && let Ok(root) = std::env::var("MIPO_DATA_ROOT")
        && !root.trim().is_empty()
    {
        let legacy = Path::new(root.trim()).join("netcatty");
        if legacy.join("netcatty-vault.json").exists() {
            let _ = fs::copy(legacy.join("netcatty-vault.json"), dir.join("netcatty-vault.json"));
            if legacy.join(".credential.key").exists() && !dir.join(".credential.key").exists() {
                let _ = fs::copy(legacy.join(".credential.key"), dir.join(".credential.key"));
            }
        }
    }
    dir
}
