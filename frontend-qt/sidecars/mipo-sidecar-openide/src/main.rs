//! MAPS v4 native sidecar for `mipo.openide`: read-only JetBrains `.idea/` project importer.

use mipo_sidecar_rpc::{RpcContext, RpcErr, SidecarHandler, normalize_local_path, serve_stdio};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

// ---------------------------------------------------------------------------
// Minimal dependency-free XML reader (sufficient for JetBrains .idea/*.xml)
// ---------------------------------------------------------------------------

enum XmlEvent {
    Start {
        name: String,
        attrs: BTreeMap<String, String>,
    },
    End(String),
    Text(String),
}

fn xml_unescape(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

fn parse_xml_events(src: &str) -> Vec<XmlEvent> {
    let mut events = Vec::new();
    let bytes = src.as_bytes();
    let mut i = 0;
    let n = bytes.len();

    while i < n {
        if bytes[i] == b'<' {
            // Comment <!-- ... -->
            if src[i..].starts_with("<!--") {
                if let Some(end) = src[i + 4..].find("-->") {
                    i += 4 + end + 3;
                    continue;
                }
                break;
            }
            // CDATA <![CDATA[ ... ]]>
            if src[i..].starts_with("<![CDATA[") {
                if let Some(end) = src[i + 9..].find("]]>") {
                    events.push(XmlEvent::Text(src[i + 9..i + 9 + end].to_owned()));
                    i += 9 + end + 3;
                    continue;
                }
                break;
            }
            // Processing instruction <?...?> or DOCTYPE <!...>
            if i + 1 < n && (bytes[i + 1] == b'?' || bytes[i + 1] == b'!') {
                if let Some(end) = src[i..].find('>') {
                    i += end + 1;
                    continue;
                }
                break;
            }
            // Find closing '>' outside quotes
            let mut j = i + 1;
            let mut in_quote: Option<u8> = None;
            while j < n {
                let b = bytes[j];
                if let Some(q) = in_quote {
                    if b == q {
                        in_quote = None;
                    }
                } else if b == b'"' || b == b'\'' {
                    in_quote = Some(b);
                } else if b == b'>' {
                    break;
                }
                j += 1;
            }
            if j >= n {
                break;
            }
            let inner = src[i + 1..j].trim();
            i = j + 1;

            if let Some(rest) = inner.strip_prefix('/') {
                events.push(XmlEvent::End(rest.trim().to_owned()));
                continue;
            }
            let (body, self_closing) = if let Some(stripped) = inner.strip_suffix('/') {
                (stripped.trim_end(), true)
            } else {
                (inner, false)
            };

            let name_end = body
                .find(|c: char| c.is_whitespace())
                .unwrap_or(body.len());
            let tag_name = body[..name_end].to_owned();
            let mut attrs = BTreeMap::new();
            let mut rest = body[name_end..].trim_start();
            while !rest.is_empty() {
                let Some(eq) = rest.find('=') else {
                    break;
                };
                let key = rest[..eq].trim().to_owned();
                rest = rest[eq + 1..].trim_start();
                let Some(q) = rest.chars().next().filter(|&c| c == '"' || c == '\'') else {
                    break;
                };
                rest = &rest[1..];
                let Some(end_q) = rest.find(q) else {
                    break;
                };
                let val = xml_unescape(&rest[..end_q]);
                attrs.insert(key, val);
                rest = rest[end_q + 1..].trim_start();
            }
            if !tag_name.is_empty() {
                events.push(XmlEvent::Start {
                    name: tag_name.clone(),
                    attrs,
                });
                if self_closing {
                    events.push(XmlEvent::End(tag_name));
                }
            }
        } else {
            let start = i;
            while i < n && bytes[i] != b'<' {
                i += 1;
            }
            let txt = &src[start..i];
            if !txt.is_empty() {
                events.push(XmlEvent::Text(xml_unescape(txt)));
            }
        }
    }
    events
}

// ---------------------------------------------------------------------------
// Path / fingerprint / formatting helpers
// ---------------------------------------------------------------------------

fn clean_path_str(raw: &str) -> String {
    let mut s = raw.trim().replace('\\', "/");
    while s.contains("//") && !s.starts_with("//") {
        s = s.replace("//", "/");
    }
    while s.len() > 1 && s.ends_with('/') {
        s.pop();
    }
    s
}

fn expand_idea_macros(raw: &str, project_root: &str) -> String {
    let clean_root = clean_path_str(project_root);
    let mut val = raw
        .replace("$PROJECT_DIR$", &clean_root)
        .replace("$MODULE_DIR$", &clean_root);
    if let Some(stripped) = val.strip_prefix("file://") {
        val = stripped.to_owned();
    }
    val.trim().to_owned()
}

fn to_relative_sub_path(raw: &str, project_root: &str) -> String {
    let mut expanded = expand_idea_macros(raw, project_root).replace('\\', "/");
    let clean_root = clean_path_str(project_root);
    if expanded == clean_root {
        return String::new();
    }
    let prefix = format!("{clean_root}/");
    if let Some(rest) = expanded.strip_prefix(&prefix) {
        expanded = rest.to_owned();
    }
    expanded.trim_matches('/').to_owned()
}

fn sanitize_id(prefix: &str, seed: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(seed.as_bytes());
    let hex = format!("{:x}", hasher.finalize());
    format!("{prefix}-{}", &hex[..10])
}

fn collect_idea_entries(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_idea_entries(root, &p, out);
        } else if p.is_file() {
            let fname = p
                .file_name()
                .map(|s| s.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            if !(fname.ends_with(".xml") || fname.ends_with(".iml")) {
                continue;
            }
            let rel = p
                .strip_prefix(root)
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/");
            let meta = fs::metadata(&p).ok();
            let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
            let mtime = meta
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis())
                .unwrap_or(0);
            out.push(format!("{rel}|{size}|{mtime}"));
        }
    }
}

fn compute_idea_fingerprint(idea_dir: &Path) -> String {
    let mut entries = Vec::new();
    collect_idea_entries(idea_dir, idea_dir, &mut entries);
    entries.sort();
    let mut hasher = Sha256::new();
    for e in entries {
        hasher.update(e.as_bytes());
        hasher.update(b"\n");
    }
    format!("{:x}", hasher.finalize())
}

fn push_unique(list: &mut Vec<String>, val: String) {
    if !val.is_empty() && !list.contains(&val) {
        list.push(val);
    }
}

// ---------------------------------------------------------------------------
// Per-file XML parsers
// ---------------------------------------------------------------------------

fn parse_iml_file(
    path: &Path,
    project_root: &str,
    excluded: &mut Vec<String>,
    sources: &mut Vec<String>,
    tests: &mut Vec<String>,
) {
    let Ok(src) = fs::read_to_string(path) else {
        return;
    };
    for ev in parse_xml_events(&src) {
        if let XmlEvent::Start { name, attrs, .. } = ev {
            if name == "excludeFolder" {
                let rel = to_relative_sub_path(attrs.get("url").map(String::as_str).unwrap_or(""), project_root);
                push_unique(excluded, rel);
            } else if name == "sourceFolder" {
                let rel = to_relative_sub_path(attrs.get("url").map(String::as_str).unwrap_or(""), project_root);
                let is_test = attrs
                    .get("isTestSource")
                    .map(|v| v.eq_ignore_ascii_case("true"))
                    .unwrap_or(false);
                if is_test {
                    push_unique(tests, rel);
                } else {
                    push_unique(sources, rel);
                }
            }
        }
    }
}

fn parse_encodings_xml(
    path: &Path,
    project_root: &str,
    default_encoding: &mut String,
    file_encodings: &mut Map<String, Value>,
) {
    let Ok(src) = fs::read_to_string(path) else {
        return;
    };
    for ev in parse_xml_events(&src) {
        if let XmlEvent::Start { name, attrs, .. } = ev {
            if name == "component" && attrs.get("name").map(String::as_str) == Some("Encoding") {
                if let Some(dc) = attrs
                    .get("defaultCharsetForPropertiesFiles")
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    && default_encoding.is_empty()
                {
                    *default_encoding = dc.to_owned();
                }
            } else if name == "file" {
                let url = attrs.get("url").map(|s| s.trim()).unwrap_or("");
                let cs = attrs.get("charset").map(|s| s.trim()).unwrap_or("");
                if cs.is_empty() {
                    continue;
                }
                if url == "PROJECT" {
                    *default_encoding = cs.to_owned();
                } else {
                    let rel = to_relative_sub_path(url, project_root);
                    if !rel.is_empty() {
                        file_encodings.insert(rel, json!(cs));
                    }
                }
            }
        }
    }
}

fn parse_vcs_xml(path: &Path, project_root: &str, vcs_mappings: &mut Vec<Value>) {
    let Ok(src) = fs::read_to_string(path) else {
        return;
    };
    for ev in parse_xml_events(&src) {
        if let XmlEvent::Start { name, attrs, .. } = ev
            && name == "mapping"
        {
            let dir = expand_idea_macros(
                attrs.get("directory").map(String::as_str).unwrap_or(""),
                project_root,
            );
            let vcs = attrs.get("vcs").map(|s| s.trim()).unwrap_or("");
            if !vcs.is_empty() {
                vcs_mappings.push(json!({
                    "directory": if dir.is_empty() { project_root } else { &dir },
                    "vcs": vcs,
                }));
            }
        }
    }
}

fn parse_php_xml(path: &Path, php_level: &mut String, include_paths: &mut Vec<String>) {
    let Ok(src) = fs::read_to_string(path) else {
        return;
    };
    for ev in parse_xml_events(&src) {
        if let XmlEvent::Start { name, attrs, .. } = ev {
            if name == "component"
                && attrs.get("name").map(String::as_str) == Some("PhpProjectSharedConfiguration")
                && let Some(lvl) = attrs
                    .get("php_language_level")
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
            {
                *php_level = lvl.to_owned();
            } else if name == "path"
                && let Some(v) = attrs
                    .get("value")
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
            {
                push_unique(include_paths, v.to_owned());
            }
        }
    }
}

fn parse_ssh_configs_xml(path: &Path, ssh_configs: &mut Vec<Value>) {
    let Ok(src) = fs::read_to_string(path) else {
        return;
    };
    for ev in parse_xml_events(&src) {
        if let XmlEvent::Start { name, attrs, .. } = ev
            && name == "sshConfig"
        {
            let host = attrs.get("host").map(|s| s.trim()).unwrap_or("");
            if host.is_empty() {
                continue;
            }
            let id = attrs.get("id").map(|s| s.trim()).unwrap_or("");
            let user = attrs.get("username").map(|s| s.trim()).unwrap_or("");
            let port = attrs
                .get("port")
                .and_then(|s| s.trim().parse::<i64>().ok())
                .filter(|&p| p > 0)
                .unwrap_or(22);
            let auth_raw = attrs
                .get("authType")
                .map(|s| s.trim().to_ascii_uppercase())
                .unwrap_or_default();
            let auth_mode = if auth_raw.contains("OPEN_SSH") {
                "openSsh"
            } else if auth_raw.contains("KEY") {
                "keyPair"
            } else {
                "password"
            };
            let key_path = attrs.get("keyPath").map(|s| s.trim()).unwrap_or("");
            let custom_name = attrs.get("customName").map(|s| s.trim()).unwrap_or("");
            let display_name = if !custom_name.is_empty() {
                custom_name.to_owned()
            } else if user.is_empty() {
                format!("{host}:{port}")
            } else {
                format!("{user}@{host}:{port}")
            };
            let final_id = if id.is_empty() {
                sanitize_id("idea-ssh", &display_name)
            } else {
                id.to_owned()
            };
            ssh_configs.push(json!({
                "id": final_id,
                "name": display_name,
                "host": host,
                "port": port,
                "user": user,
                "auth": auth_mode,
                "keyFile": key_path,
                "authType": auth_mode,
                "privateKeyPath": key_path,
                "importedFrom": "idea",
            }));
        }
    }
}

fn parse_web_servers_and_deployment(
    web_servers_path: &Path,
    deployment_path: &Path,
    project_root: &str,
    deployment_servers: &mut Vec<Value>,
    ssh_configs: &mut Vec<Value>,
    default_server_id: &mut String,
) {
    let mut servers_by_name: BTreeMap<String, Value> = BTreeMap::new();

    if let Ok(src) = fs::read_to_string(web_servers_path) {
        let mut cur: Option<Value> = None;
        for ev in parse_xml_events(&src) {
            match ev {
                XmlEvent::Start { name, attrs, .. } => {
                    if name == "webServer" {
                        let nm = attrs.get("name").map(|s| s.trim()).unwrap_or("");
                        let id = attrs.get("id").map(|s| s.trim()).unwrap_or("");
                        let display = if nm.is_empty() { "IDEA Server" } else { nm };
                        let final_id = if id.is_empty() {
                            sanitize_id("idea-srv", nm)
                        } else {
                            id.to_owned()
                        };
                        cur = Some(json!({
                            "id": final_id,
                            "name": display,
                            "webUrl": attrs.get("url").map(|s| s.trim()).unwrap_or(""),
                            "protocol": "sftp",
                            "sshConfig": "",
                            "rootPath": "",
                            "mappings": [],
                            "excludedPaths": [],
                            "ftp": { "host": "", "port": null, "user": "", "passive": true },
                        }));
                    } else if let Some(ref mut srv) = cur
                        && name == "fileTransfer"
                    {
                        let access = attrs
                            .get("accessType")
                            .map(|s| s.trim().to_ascii_lowercase())
                            .unwrap_or_default();
                        let proto = match access.as_str() {
                            "ftp" => "ftp",
                            "ftps" => "ftps",
                            "local" | "mounted" => "local",
                            _ => "sftp",
                        };
                        let host = attrs.get("host").map(|s| s.trim()).unwrap_or("");
                        let port = attrs
                            .get("port")
                            .and_then(|s| s.trim().parse::<i64>().ok())
                            .unwrap_or(0);
                        let root_folder = attrs.get("rootFolder").map(|s| s.trim()).unwrap_or("");
                        let ssh_id = attrs.get("sshConfigId").map(|s| s.trim()).unwrap_or("");
                        if let Some(obj) = srv.as_object_mut() {
                            obj.insert("protocol".into(), json!(proto));
                            obj.insert("rootPath".into(), json!(root_folder));
                            if !ssh_id.is_empty() {
                                obj.insert("sshConfig".into(), json!(ssh_id));
                            }
                            if let Some(ftp) = obj.get_mut("ftp").and_then(Value::as_object_mut) {
                                if !host.is_empty() {
                                    ftp.insert("host".into(), json!(host));
                                }
                                if port > 0 {
                                    ftp.insert("port".into(), json!(port));
                                }
                            }
                        }
                    } else if let Some(ref mut srv) = cur
                        && name == "login"
                        && let Some(user) = attrs
                            .get("user")
                            .map(|s| s.trim())
                            .filter(|s| !s.is_empty())
                        && let Some(ftp) = srv.get_mut("ftp").and_then(Value::as_object_mut)
                    {
                        ftp.insert("user".into(), json!(user));
                    }
                }
                XmlEvent::End(name) if name == "webServer" => {
                    if let Some(mut srv) = cur.take() {
                        let proto = srv.get("protocol").and_then(Value::as_str).unwrap_or("");
                        let ssh_cfg = srv.get("sshConfig").and_then(Value::as_str).unwrap_or("");
                        let ftp_host = srv
                            .pointer("/ftp/host")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .trim()
                            .to_owned();
                        if proto == "sftp" && ssh_cfg.is_empty() && !ftp_host.is_empty() {
                            let sname = srv
                                .get("name")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_owned();
                            let ssh_id = sanitize_id("idea-ssh", &format!("{sname}{ftp_host}"));
                            let port = srv
                                .pointer("/ftp/port")
                                .and_then(Value::as_i64)
                                .filter(|&p| p > 0)
                                .unwrap_or(22);
                            let user = srv
                                .pointer("/ftp/user")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_owned();
                            if let Some(obj) = srv.as_object_mut() {
                                obj.insert("sshConfig".into(), json!(ssh_id));
                            }
                            ssh_configs.push(json!({
                                "id": ssh_id,
                                "name": sname,
                                "host": ftp_host,
                                "port": port,
                                "user": user,
                                "auth": "password",
                                "keyFile": "",
                                "authType": "password",
                                "privateKeyPath": "",
                                "importedFrom": "idea",
                            }));
                        }
                        let key = srv
                            .get("name")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_owned();
                        servers_by_name.insert(key, srv);
                    }
                }
                _ => {}
            }
        }
    }

    if let Ok(src) = fs::read_to_string(deployment_path) {
        let mut active_server = String::new();
        for ev in parse_xml_events(&src) {
            match ev {
                XmlEvent::Start { name, attrs, .. } => {
                    if name == "component"
                        && attrs.get("name").map(String::as_str) == Some("PublishConfigData")
                    {
                        let def_name = attrs.get("serverName").map(|s| s.trim()).unwrap_or("");
                        if let Some(srv) = servers_by_name.get(def_name)
                            && let Some(id) = srv.get("id").and_then(Value::as_str)
                        {
                            *default_server_id = id.to_owned();
                        }
                    } else if name == "serverData" {
                        active_server = attrs
                            .get("name")
                            .map(|s| s.trim().to_owned())
                            .unwrap_or_default();
                        if !active_server.is_empty() && !servers_by_name.contains_key(&active_server) {
                            servers_by_name.insert(
                                active_server.clone(),
                                json!({
                                    "id": sanitize_id("idea-srv", &active_server),
                                    "name": active_server,
                                    "protocol": "sftp",
                                    "sshConfig": "",
                                    "ftp": { "host": "", "port": null, "user": "", "passive": true },
                                    "rootPath": "",
                                    "webUrl": "",
                                    "mappings": [],
                                    "excludedPaths": [],
                                }),
                            );
                        }
                    } else if !active_server.is_empty() && name == "mapping" {
                        let local = to_relative_sub_path(
                            attrs.get("local").map(String::as_str).unwrap_or(""),
                            project_root,
                        );
                        let deploy = attrs
                            .get("deploy")
                            .map(|s| s.trim())
                            .filter(|s| !s.is_empty())
                            .unwrap_or("/");
                        let web = attrs
                            .get("web")
                            .map(|s| s.trim())
                            .filter(|s| !s.is_empty())
                            .unwrap_or("/");
                        if let Some(srv) = servers_by_name.get_mut(&active_server)
                            && let Some(arr) = srv.get_mut("mappings").and_then(Value::as_array_mut)
                        {
                            arr.push(json!({
                                "local": local,
                                "deployment": deploy,
                                "web": web,
                            }));
                        }
                    } else if !active_server.is_empty() && name == "excludedPath" {
                        let p = to_relative_sub_path(
                            attrs.get("path").map(String::as_str).unwrap_or(""),
                            project_root,
                        );
                        if !p.is_empty()
                            && let Some(srv) = servers_by_name.get_mut(&active_server)
                            && let Some(arr) =
                                srv.get_mut("excludedPaths").and_then(Value::as_array_mut)
                            && !arr.iter().any(|v| v.as_str() == Some(p.as_str()))
                        {
                            arr.push(json!(p));
                        }
                    }
                }
                XmlEvent::End(name) if name == "serverData" => {
                    active_server.clear();
                }
                _ => {}
            }
        }
    }

    for (_, mut srv) in servers_by_name {
        let empty = srv
            .get("mappings")
            .and_then(Value::as_array)
            .map(Vec::is_empty)
            .unwrap_or(true);
        if empty && let Some(obj) = srv.as_object_mut() {
            obj.insert(
                "mappings".into(),
                json!([{ "local": "", "deployment": "/", "web": "/" }]),
            );
        }
        deployment_servers.push(srv);
    }
}

fn parse_jdbc_url(raw_url: &str, project_root: &str, cur: &mut Map<String, Value>) {
    let Some(rest) = raw_url.strip_prefix("jdbc:") else {
        return;
    };
    let Some((scheme_raw, after_scheme)) = rest.split_once(':') else {
        return;
    };
    let scheme = scheme_raw.to_ascii_lowercase();
    let engine = if scheme == "postgresql" {
        "postgres"
    } else {
        scheme.as_str()
    };
    cur.insert("engine".into(), json!(engine));

    if let Some(after_slashes) = after_scheme.strip_prefix("//") {
        let authority_and_path = after_slashes
            .split(['?', ';'])
            .next()
            .unwrap_or(after_slashes);
        let (host_port, db_opt) = match authority_and_path.split_once('/') {
            Some((hp, db)) => (hp, Some(db)),
            None => (authority_and_path, None),
        };
        let (host, port_opt) = match host_port.split_once(':') {
            Some((h, p)) => (h, p.parse::<i64>().ok()),
            None => (host_port, None),
        };
        if !host.is_empty() {
            cur.insert("host".into(), json!(host));
        }
        if let Some(port) = port_opt {
            cur.insert("port".into(), json!(port));
        }
        if let Some(db) = db_opt
            && !db.is_empty()
        {
            cur.insert("database".into(), json!(db));
        }
    } else if scheme == "sqlite" && !after_scheme.is_empty() {
        cur.insert(
            "file".into(),
            json!(expand_idea_macros(after_scheme, project_root)),
        );
    }
}

fn parse_data_sources_xml(path: &Path, project_root: &str, data_sources: &mut Vec<Value>) {
    let Ok(src) = fs::read_to_string(path) else {
        return;
    };
    let mut cur: Option<Map<String, Value>> = None;
    let mut active_tag: Option<String> = None;
    let mut text_buf = String::new();

    for ev in parse_xml_events(&src) {
        match ev {
            XmlEvent::Start { name, attrs, .. } => {
                if name == "data-source" {
                    let mut m = Map::new();
                    let nm = attrs.get("name").map(|s| s.trim()).unwrap_or("");
                    let uuid = attrs.get("uuid").map(|s| s.trim()).unwrap_or("");
                    m.insert(
                        "id".into(),
                        json!(if uuid.is_empty() {
                            sanitize_id("idea-db", nm)
                        } else {
                            uuid.to_owned()
                        }),
                    );
                    m.insert(
                        "name".into(),
                        json!(if nm.is_empty() { "IDEA Data Source" } else { nm }),
                    );
                    cur = Some(m);
                } else if cur.is_some()
                    && matches!(
                        name.as_str(),
                        "jdbc-driver" | "jdbc-url" | "user-name" | "remarks"
                    )
                {
                    active_tag = Some(name);
                    text_buf.clear();
                }
            }
            XmlEvent::Text(t) => {
                if active_tag.is_some() {
                    text_buf.push_str(&t);
                }
            }
            XmlEvent::End(name) => {
                if active_tag.as_deref() == Some(name.as_str()) {
                    let val = text_buf.trim().to_owned();
                    if let Some(ref mut m) = cur {
                        match name.as_str() {
                            "jdbc-driver" => {
                                m.insert("driver".into(), json!(val));
                            }
                            "jdbc-url" => {
                                let raw_url = expand_idea_macros(&val, project_root);
                                m.insert("jdbcUrl".into(), json!(raw_url));
                                parse_jdbc_url(&raw_url, project_root, m);
                            }
                            "user-name" => {
                                m.insert("user".into(), json!(val));
                            }
                            "remarks" => {
                                m.insert("comment".into(), json!(val));
                            }
                            _ => {}
                        }
                    }
                    active_tag = None;
                    text_buf.clear();
                } else if name == "data-source"
                    && let Some(m) = cur.take()
                    && m.get("jdbcUrl")
                        .and_then(Value::as_str)
                        .map(|s| !s.is_empty())
                        .unwrap_or(false)
                {
                    data_sources.push(Value::Object(m));
                }
            }
        }
    }
}

fn parse_run_configurations_xml(path: &Path, project_root: &str, run_configs: &mut Vec<Value>) {
    let Ok(src) = fs::read_to_string(path) else {
        return;
    };
    let mut cur: Option<Map<String, Value>> = None;
    let mut envs = Map::new();

    for ev in parse_xml_events(&src) {
        match ev {
            XmlEvent::Start { name, attrs, .. } => {
                if name == "configuration" {
                    if attrs.get("default").map(String::as_str) == Some("true") {
                        continue;
                    }
                    let nm = attrs.get("name").map(|s| s.trim()).unwrap_or("");
                    let ty = attrs.get("type").map(|s| s.trim()).unwrap_or("");
                    if nm.is_empty() || ty.is_empty() {
                        continue;
                    }
                    let mut m = Map::new();
                    m.insert("name".into(), json!(nm));
                    m.insert("ideaType".into(), json!(ty));
                    m.insert("cwd".into(), json!(project_root));
                    if let Some(p) = attrs.get("path").map(|s| s.trim()).filter(|s| !s.is_empty()) {
                        m.insert("script".into(), json!(expand_idea_macros(p, project_root)));
                    }
                    if let Some(dr) = attrs
                        .get("document_root")
                        .map(|s| s.trim())
                        .filter(|s| !s.is_empty())
                    {
                        m.insert(
                            "documentRoot".into(),
                            json!(expand_idea_macros(dr, project_root)),
                        );
                    }
                    if let Some(port) = attrs
                        .get("port")
                        .and_then(|s| s.trim().parse::<i64>().ok())
                    {
                        m.insert("port".into(), json!(port));
                    }
                    envs.clear();
                    cur = Some(m);
                } else if let Some(ref mut m) = cur
                    && name == "option"
                {
                    let opt_name = attrs.get("name").map(|s| s.trim()).unwrap_or("");
                    let opt_val = expand_idea_macros(
                        attrs.get("value").map(String::as_str).unwrap_or(""),
                        project_root,
                    );
                    if !opt_name.is_empty() && !opt_val.is_empty() {
                        match opt_name {
                            "WORKING_DIRECTORY" | "SCRIPT_WORKING_DIRECTORY" => {
                                m.insert("cwd".into(), json!(opt_val));
                            }
                            "SCRIPT_NAME" | "SCRIPT_PATH" | "MAIN_CLASS_NAME" => {
                                m.insert("target".into(), json!(opt_val));
                            }
                            "PARAMETERS" | "PROGRAM_PARAMETERS" | "SCRIPT_OPTIONS" => {
                                m.insert("args".into(), json!(opt_val));
                            }
                            "SCRIPT_TEXT" => {
                                m.insert("command".into(), json!(opt_val));
                            }
                            _ => {}
                        }
                    }
                } else if cur.is_some() && name == "env" {
                    let ek = attrs.get("name").map(|s| s.trim()).unwrap_or("");
                    let ev_val = attrs.get("value").map(String::as_str).unwrap_or("");
                    if !ek.is_empty() {
                        envs.insert(ek.to_owned(), json!(ev_val));
                    }
                }
            }
            XmlEvent::End(name) if name == "configuration" => {
                if let Some(mut m) = cur.take() {
                    if !envs.is_empty() {
                        m.insert("env".into(), Value::Object(envs.clone()));
                    }
                    let nm = m.get("name").and_then(Value::as_str).unwrap_or("");
                    let dup = run_configs
                        .iter()
                        .any(|r| r.get("name").and_then(Value::as_str) == Some(nm));
                    if !dup {
                        run_configs.push(Value::Object(m));
                    }
                }
            }
            _ => {}
        }
    }
}

fn parse_workspace_open_files(path: &Path, project_root: &str, open_files: &mut Vec<String>) {
    let Ok(src) = fs::read_to_string(path) else {
        return;
    };
    let mut in_editor_mgr = false;
    for ev in parse_xml_events(&src) {
        match ev {
            XmlEvent::Start { name, attrs, .. } => {
                if name == "component"
                    && attrs.get("name").map(String::as_str) == Some("FileEditorManager")
                {
                    in_editor_mgr = true;
                } else if in_editor_mgr && name == "entry" {
                    let file_attr = attrs.get("file").map(|s| s.trim()).unwrap_or("");
                    if !file_attr.is_empty() {
                        let expanded = clean_path_str(&expand_idea_macros(file_attr, project_root));
                        if Path::new(&expanded).exists() {
                            push_unique(open_files, expanded);
                        }
                    }
                }
            }
            XmlEvent::End(name) if name == "component" && in_editor_mgr => {
                in_editor_mgr = false;
            }
            _ => {}
        }
    }
}

fn parse_code_style_xml(path: &Path, indent_size: &mut i64, use_tabs: &mut bool) {
    let Ok(src) = fs::read_to_string(path) else {
        return;
    };
    for ev in parse_xml_events(&src) {
        if let XmlEvent::Start { name, attrs, .. } = ev
            && name == "option"
        {
            let nm = attrs.get("name").map(String::as_str).unwrap_or("");
            let val = attrs.get("value").map(String::as_str).unwrap_or("");
            if nm == "INDENT_SIZE"
                && *indent_size == 0
                && let Ok(v) = val.parse::<i64>()
                && v > 0
            {
                *indent_size = v;
            } else if nm == "USE_TAB_CHARACTER" {
                *use_tabs = val.eq_ignore_ascii_case("true");
            }
        }
    }
}

fn toml_escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

fn write_data_sources_toml_if_missing(openide_dir: &Path, data_sources: &[Value]) {
    if data_sources.is_empty() {
        return;
    }
    let target = openide_dir.join("data-sources.toml");
    if target.exists() {
        return;
    }
    let mut content =
        String::from("# Imported automatically from .idea/dataSources.xml by MIPO openIDE\n\n");
    for ds in data_sources {
        content.push_str("[[sources]]\n");
        let str_field = |k: &str| ds.get(k).and_then(Value::as_str).unwrap_or("");
        content.push_str(&format!("id = \"{}\"\n", toml_escape(str_field("id"))));
        content.push_str(&format!("name = \"{}\"\n", toml_escape(str_field("name"))));
        for (json_k, toml_k) in [
            ("engine", "engine"),
            ("host", "host"),
            ("database", "database"),
            ("user", "user"),
            ("jdbcUrl", "jdbc_url"),
        ] {
            let v = str_field(json_k);
            if !v.is_empty() {
                content.push_str(&format!("{toml_k} = \"{}\"\n", toml_escape(v)));
            }
        }
        if let Some(p) = ds.get("port").and_then(Value::as_i64)
            && p > 0
        {
            content.push_str(&format!("port = {p}\n"));
        }
        content.push('\n');
    }
    let _ = fs::write(target, content.as_bytes());
}

fn inspect_and_import_project(project_dir_raw: &str, force_reimport: bool) -> Value {
    let project_dir = clean_path_str(&normalize_local_path(project_dir_raw));
    let proj_path = PathBuf::from(&project_dir);
    if project_dir.is_empty() || !proj_path.is_dir() {
        return json!({
            "ok": false,
            "detected": false,
            "error": "INVALID_PROJECT_DIR",
        });
    }

    let idea_dir = proj_path.join(".idea");
    if !idea_dir.is_dir() {
        return json!({
            "ok": true,
            "detected": false,
            "imported": false,
        });
    }

    let fingerprint = compute_idea_fingerprint(&idea_dir);
    let openide_dir = proj_path.join(".openide");
    let import_record_path = openide_dir.join("idea-import.json");

    if !force_reimport
        && import_record_path.exists()
        && let Ok(raw) = fs::read(&import_record_path)
        && let Ok(mut cached) = serde_json::from_slice::<Value>(&raw)
        && cached.get("fingerprint").and_then(Value::as_str) == Some(fingerprint.as_str())
    {
        if let Some(obj) = cached.as_object_mut() {
            obj.insert("ok".into(), json!(true));
            obj.insert("detected".into(), json!(true));
            obj.insert("imported".into(), json!(false));
            obj.insert("alreadyImported".into(), json!(true));
        }
        return cached;
    }

    let mut excluded_folders = Vec::new();
    let mut source_folders = Vec::new();
    let mut test_folders = Vec::new();
    let mut default_encoding = String::new();
    let mut file_encodings = Map::new();
    let mut vcs_mappings = Vec::new();
    let mut php_language_level = String::new();
    let mut php_include_paths = Vec::new();
    let mut ssh_configs = Vec::new();
    let mut deployment_servers = Vec::new();
    let mut default_server_id = String::new();
    let mut data_sources = Vec::new();
    let mut run_configs = Vec::new();
    let mut open_files = Vec::new();
    let mut indent_size = 0i64;
    let mut use_tabs = false;

    for scan_dir in [&idea_dir, &proj_path] {
        if let Ok(rd) = fs::read_dir(scan_dir) {
            for ent in rd.flatten() {
                let p = ent.path();
                if p.is_file()
                    && p.extension()
                        .map(|e| e.to_string_lossy().eq_ignore_ascii_case("iml"))
                        .unwrap_or(false)
                {
                    parse_iml_file(
                        &p,
                        &project_dir,
                        &mut excluded_folders,
                        &mut source_folders,
                        &mut test_folders,
                    );
                }
            }
        }
    }

    parse_encodings_xml(
        &idea_dir.join("encodings.xml"),
        &project_dir,
        &mut default_encoding,
        &mut file_encodings,
    );
    parse_vcs_xml(&idea_dir.join("vcs.xml"), &project_dir, &mut vcs_mappings);
    parse_php_xml(
        &idea_dir.join("php.xml"),
        &mut php_language_level,
        &mut php_include_paths,
    );
    parse_ssh_configs_xml(&idea_dir.join("sshConfigs.xml"), &mut ssh_configs);
    parse_web_servers_and_deployment(
        &idea_dir.join("webServers.xml"),
        &idea_dir.join("deployment.xml"),
        &project_dir,
        &mut deployment_servers,
        &mut ssh_configs,
        &mut default_server_id,
    );
    parse_data_sources_xml(
        &idea_dir.join("dataSources.xml"),
        &project_dir,
        &mut data_sources,
    );

    let run_conf_dir = idea_dir.join("runConfigurations");
    if run_conf_dir.is_dir()
        && let Ok(rd) = fs::read_dir(&run_conf_dir)
    {
        for ent in rd.flatten() {
            let p = ent.path();
            if p.is_file()
                && p.extension()
                    .map(|e| e.to_string_lossy().eq_ignore_ascii_case("xml"))
                    .unwrap_or(false)
            {
                parse_run_configurations_xml(&p, &project_dir, &mut run_configs);
            }
        }
    }

    let workspace_xml = idea_dir.join("workspace.xml");
    if workspace_xml.exists() {
        parse_run_configurations_xml(&workspace_xml, &project_dir, &mut run_configs);
        parse_workspace_open_files(&workspace_xml, &project_dir, &mut open_files);
    }

    for cs_path in [
        idea_dir.join("codeStyles/Project.xml"),
        idea_dir.join("codeStyleSettings.xml"),
    ] {
        if cs_path.exists() {
            parse_code_style_xml(&cs_path, &mut indent_size, &mut use_tabs);
        }
    }

    let _ = fs::create_dir_all(&openide_dir);
    write_data_sources_toml_if_missing(&openide_dir, &data_sources);

    let counts = json!({
        "deploymentServers": deployment_servers.len(),
        "sshConfigs": ssh_configs.len(),
        "dataSources": data_sources.len(),
        "runConfigs": run_configs.len(),
        "excludedFolders": excluded_folders.len(),
        "sourceFolders": source_folders.len(),
        "vcsMappings": vcs_mappings.len(),
        "openFiles": open_files.len(),
    });

    let mut parts = Vec::new();
    if !run_configs.is_empty() {
        parts.push(format!("运行配置 {}", run_configs.len()));
    }
    if !deployment_servers.is_empty() {
        parts.push(format!("部署服务器 {}", deployment_servers.len()));
    }
    if !ssh_configs.is_empty() {
        parts.push(format!("SSH 配置 {}", ssh_configs.len()));
    }
    if !data_sources.is_empty() {
        parts.push(format!("数据源 {}", data_sources.len()));
    }
    if !excluded_folders.is_empty() {
        parts.push(format!("排除目录 {}", excluded_folders.len()));
    }
    if !default_encoding.is_empty() {
        parts.push(format!("编码 {default_encoding}"));
    }
    if !php_language_level.is_empty() {
        parts.push(format!("PHP {php_language_level}"));
    }

    let summary = if parts.is_empty() {
        "已扫描 .idea 目录并同步基础项目信息至 .openide".to_owned()
    } else {
        format!("已自动解析 .idea 配置并导入至 OpenIDE（{}）", parts.join(" · "))
    };

    let result = json!({
        "ok": true,
        "detected": true,
        "imported": true,
        "alreadyImported": false,
        "fingerprint": fingerprint,
        "projectDir": project_dir,
        "outputFile": import_record_path.to_string_lossy(),
        "summary": summary,
        "counts": counts,
        "excludedFolders": excluded_folders,
        "sourceFolders": source_folders,
        "testFolders": test_folders,
        "defaultEncoding": default_encoding,
        "fileEncodings": file_encodings,
        "vcsMappings": vcs_mappings,
        "phpLanguageLevel": php_language_level,
        "phpIncludePaths": php_include_paths,
        "sshConfigs": ssh_configs,
        "deploymentServers": deployment_servers,
        "defaultServerId": default_server_id,
        "dataSources": data_sources,
        "runConfigs": run_configs,
        "openFiles": open_files,
        "indentSize": indent_size,
        "useTabs": use_tabs,
    });

    if let Ok(bytes) = serde_json::to_vec_pretty(&result) {
        let _ = fs::write(&import_record_path, bytes);
    }

    result
}

struct OpenIdeHandler;

impl SidecarHandler for OpenIdeHandler {
    fn handle(&self, _ctx: &RpcContext, method: &str, params: Value) -> Result<Value, RpcErr> {
        match method {
            "idea.import" => {
                let project_dir = params
                    .get("projectDir")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let force = params
                    .get("force")
                    .or_else(|| params.get("forceReimport"))
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                Ok(inspect_and_import_project(project_dir, force))
            }
            "app.invoke" => {
                let action = params.get("action").and_then(Value::as_str).unwrap_or("");
                let args = params
                    .get("arguments")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                if action == "openide.import_idea" {
                    let project_dir = args
                        .get("projectDir")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let force = args
                        .get("force")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    Ok(inspect_and_import_project(project_dir, force))
                } else {
                    Err(RpcErr::new(
                        "ACTION_NOT_FOUND",
                        format!("Unknown openide action: {action}"),
                    ))
                }
            }
            _ => Err(RpcErr::new(
                "METHOD_NOT_FOUND",
                format!("Unknown method: {method}"),
            )),
        }
    }
}

fn main() {
    serve_stdio(OpenIdeHandler);
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn imports_jetbrains_idea_configs_non_destructively() {
        let tmp = TempDir::new().unwrap();
        let proj = tmp.path().join("demo");
        let idea = proj.join(".idea");
        let run_dir = idea.join("runConfigurations");
        let cs_dir = idea.join("codeStyles");
        fs::create_dir_all(&run_dir).unwrap();
        fs::create_dir_all(&cs_dir).unwrap();
        fs::create_dir_all(proj.join("src")).unwrap();
        fs::write(proj.join("src/App.php"), "<?php\n").unwrap();

        let iml = r#"<module><component name="NewModuleRootManager"><content url="file://$MODULE_DIR$"><sourceFolder url="file://$MODULE_DIR$/src" isTestSource="false" /><sourceFolder url="file://$MODULE_DIR$/tests" isTestSource="true" /><excludeFolder url="file://$MODULE_DIR$/vendor" /></content></component></module>"#;
        fs::write(idea.join("demo.iml"), iml).unwrap();
        fs::write(idea.join("encodings.xml"), r#"<project><component name="Encoding"><file url="PROJECT" charset="UTF-8" /></component></project>"#).unwrap();
        fs::write(idea.join("php.xml"), r#"<project><component name="PhpProjectSharedConfiguration" php_language_level="8.3" /></project>"#).unwrap();
        fs::write(idea.join("sshConfigs.xml"), r#"<project><component name="SshConfigs"><configs><sshConfig id="ssh-1" host="10.0.0.5" port="2222" username="deploy" authType="KEY_PAIR" keyPath="/keys/id_ed25519" customName="Prod SSH" /></configs></component></project>"#).unwrap();
        fs::write(idea.join("webServers.xml"), r#"<project><component name="WebServers"><option name="servers"><webServer id="srv-prod" name="Prod" url="https://prod.example"><fileTransfer accessType="SFTP" sshConfigId="ssh-1" rootFolder="/var/www" /></webServer></option></component></project>"#).unwrap();
        fs::write(idea.join("deployment.xml"), r#"<project><component name="PublishConfigData" serverName="Prod"><serverData name="Prod"><paths><mapping local="$PROJECT_DIR$" deploy="/" web="/" /></paths></serverData></component></project>"#).unwrap();
        fs::write(idea.join("dataSources.xml"), r#"<project><component name="DataSourceManagerImpl"><data-source uuid="db-1" name="MainDB"><jdbc-driver>com.mysql.cj.jdbc.Driver</jdbc-driver><jdbc-url>jdbc:mysql://127.0.0.1:3306/appdb</jdbc-url><user-name>root</user-name></data-source></component></project>"#).unwrap();
        fs::write(run_dir.join("PHP.xml"), r#"<component name="ProjectRunConfigurationManager"><configuration default="false" name="PHP Server" type="PhpBuiltIn"><option name="SCRIPT_NAME" value="$PROJECT_DIR$/public/index.php" /></configuration></component>"#).unwrap();
        fs::write(idea.join("workspace.xml"), r#"<project><component name="FileEditorManager"><leaf><file><entry file="file://$PROJECT_DIR$/src/App.php" /></file></leaf></component></project>"#).unwrap();
        fs::write(cs_dir.join("Project.xml"), r#"<component name="ProjectCodeStyleConfiguration"><code_scheme name="Project"><indentOptions><option name="INDENT_SIZE" value="4" /><option name="USE_TAB_CHARACTER" value="false" /></indentOptions></code_scheme></component>"#).unwrap();

        let res = inspect_and_import_project(&proj.to_string_lossy(), false);
        assert_eq!(res["ok"], true);
        assert_eq!(res["detected"], true);
        assert_eq!(res["imported"], true);
        assert_eq!(res["defaultEncoding"], "UTF-8");
        assert_eq!(res["phpLanguageLevel"], "8.3");
        assert_eq!(res["indentSize"], 4);
        assert_eq!(res["defaultServerId"], "srv-prod");
        assert_eq!(res["sshConfigs"].as_array().unwrap().len(), 1);
        assert_eq!(res["dataSources"].as_array().unwrap().len(), 1);
        assert_eq!(res["runConfigs"].as_array().unwrap().len(), 1);
        assert!(proj.join(".openide/idea-import.json").exists());
        assert!(proj.join(".openide/data-sources.toml").exists());

        // Idempotent second call
        let second = inspect_and_import_project(&proj.to_string_lossy(), false);
        assert_eq!(second["alreadyImported"], true);
        assert_eq!(second["imported"], false);
        // .idea untouched
        assert_eq!(fs::read_to_string(idea.join("demo.iml")).unwrap(), iml);
    }
}
