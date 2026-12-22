use crate::api::MemoryClient;
use crate::crypto::{self, Envelope};
use crate::error::HostError;
use crate::skill_files;
use crate::store;
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use rusqlite::{Connection, OpenFlags};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use zip::{ZipWriter, write::SimpleFileOptions};

const EXPORT_LABEL: &str = "POST /v1/memory/export";
const IMPORT_PART_BYTES: usize = 256 * 1024;
const BODY_MAX: usize = 60_000;

pub(crate) struct Pending {
    pub upload: String,
    pub source: Option<SourceMeta>,
}

pub(crate) struct SourceMeta {
    pub root: PathBuf,
    pub format: String,
    pub include: Include,
    pub digest: String,
}

#[derive(Clone, Copy)]
pub(crate) struct Include {
    pub memories: bool,
    pub skills: bool,
    pub tasks: bool,
}

#[derive(Debug)]
struct BuiltSource {
    zip: Vec<u8>,
    summary: Value,
}

pub(crate) fn codex_skills_dir() -> Option<String> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let mut candidates = Vec::new();
    if let Some(value) = std::env::var_os("CODEX_HOME") {
        candidates.push(PathBuf::from(value).join("skills"));
    }
    candidates.push(home.join(".codex/skills"));
    candidates
        .into_iter()
        .find(|path| path.join(".memory").is_dir())
        .map(|path| path.to_string_lossy().into_owned())
}

pub(crate) fn export(client: &MemoryClient, params: &Value) -> Result<Value, HostError> {
    let (credentials, key) = client.ready()?;
    let (envelope, nonce) = crypto::seal_request(
        key,
        &credentials.key_id,
        EXPORT_LABEL,
        b"{}",
        crate::api::now_ms(),
    )
    .map_err(|code| HostError::new(code, "Unable to encrypt export request"))?;
    let response: Envelope = client.send_json(
        "POST",
        &credentials.server,
        "/v1/memory/export",
        Some(&credentials.session_token),
        serde_json::to_value(envelope)?,
    )?;
    let package = crypto::open_response(key, &credentials.key_id, EXPORT_LABEL, &nonce, &response)
        .map_err(|code| HostError::new(code, "Unable to decrypt memory export"))?;
    let sha256 = format!("{:x}", Sha256::digest(&package));
    let path = params
        .get("path")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if path.is_empty() {
        return Ok(json!({
            "saved": false,
            "bytes": package.len(),
            "sha256": sha256,
            "package_base64": B64.encode(package)
        }));
    }
    fs::write(path, &package)
        .map_err(|error| HostError::new("FILE_WRITE_FAILED", error.to_string()))?;
    Ok(json!({
        "saved": true,
        "path": path,
        "bytes": package.len(),
        "sha256": sha256
    }))
}

pub(crate) fn import(client: &mut MemoryClient, params: &Value) -> Result<Value, HostError> {
    let mode = params
        .get("mode")
        .and_then(Value::as_str)
        .unwrap_or("preview");
    if mode == "preview" {
        return import_preview(client, params);
    }
    if mode != "apply" {
        return Err(HostError::new(
            "INVALID_INPUT",
            "Import mode is preview or apply",
        ));
    }
    if let Some(pending_id) = params.get("pending_id").and_then(Value::as_str) {
        return import_apply(
            client,
            &json!({
                "pending_id": pending_id,
                "overwrite": params
                    .get("on_conflict")
                    .and_then(Value::as_str)
                    == Some("overwrite")
            }),
        );
    }
    let preview = import_preview(client, params)?;
    import_apply(
        client,
        &json!({
            "pending_id": preview["pending_id"].clone(),
            "overwrite": params
                .get("on_conflict")
                .and_then(Value::as_str)
                == Some("overwrite")
        }),
    )
}

pub(crate) fn import_preview(
    client: &mut MemoryClient,
    params: &Value,
) -> Result<Value, HostError> {
    let path = required_path(params, "path")?;
    let package =
        fs::read(&path).map_err(|error| HostError::new("FILE_READ_FAILED", error.to_string()))?;
    let upload = upload(client, &package)?;
    let report = import_upload(client, &upload, false, false)?;
    let pending_id = client.hold_pending(Pending {
        upload,
        source: None,
    });
    Ok(json!({
        "picked": true,
        "name": path.file_name().and_then(|value| value.to_str()).unwrap_or("memory.mipomem"),
        "report": report,
        "pending_id": pending_id,
        "pendingId": pending_id
    }))
}

pub(crate) fn import_apply(client: &mut MemoryClient, params: &Value) -> Result<Value, HostError> {
    let id = params
        .get("pending_id")
        .or_else(|| params.get("pendingId"))
        .and_then(Value::as_str)
        .ok_or_else(|| HostError::new("MEMORY_IMPORT_EXPIRED", "Import preview has expired"))?;
    let pending = client
        .take_pending(id)
        .ok_or_else(|| HostError::new("MEMORY_IMPORT_EXPIRED", "Import preview has expired"))?;
    let overwrite = params
        .get("overwrite")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let report = import_upload(client, &pending.upload, true, overwrite)?;
    let mut result = json!({ "report": report });
    if let Some(source) = pending.source {
        let after =
            build_source(&source.root, &source.format, source.include)?.summary["digest"].clone();
        result["source_unchanged"] = Value::Bool(after == source.digest);
        result["sourceUnchanged"] = result["source_unchanged"].clone();
    }
    Ok(result)
}

pub(crate) fn source_preview(
    client: &mut MemoryClient,
    params: &Value,
) -> Result<Value, HostError> {
    let format = match params
        .get("format")
        .and_then(Value::as_str)
        .unwrap_or("codex")
    {
        "codex" | "skills" | "markdown" => params
            .get("format")
            .and_then(Value::as_str)
            .unwrap_or("codex")
            .to_owned(),
        _ => {
            return Err(HostError::new(
                "INVALID_INPUT",
                "Source format is codex, skills or markdown",
            ));
        }
    };
    let root = if let Some(path) = params
        .get("path")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
    {
        PathBuf::from(path)
    } else if format == "codex" {
        codex_skills_dir()
            .map(PathBuf::from)
            .ok_or_else(|| HostError::new("CODEX_MEMORY_NOT_FOUND", "Codex memory was not found"))?
    } else {
        return Err(HostError::new(
            "INVALID_INPUT",
            "A source folder is required",
        ));
    };
    if !root.is_dir() {
        return Err(HostError::new(
            "FILE_READ_FAILED",
            "Source folder does not exist",
        ));
    }
    if format == "codex" && !root.join(".memory").is_dir() {
        return Err(HostError::new(
            "CODEX_MEMORY_NOT_FOUND",
            "Codex memory was not found",
        ));
    }
    let include_value = params.get("include").unwrap_or(&Value::Null);
    let include = Include {
        memories: include_value
            .get("memories")
            .and_then(Value::as_bool)
            .unwrap_or(true),
        skills: include_value
            .get("skills")
            .and_then(Value::as_bool)
            .unwrap_or(true),
        tasks: include_value
            .get("tasks")
            .and_then(Value::as_bool)
            .unwrap_or(true),
    };
    let built = build_source(&root, &format, include)?;
    let upload = upload(client, &built.zip)?;
    let report = import_upload(client, &upload, false, false)?;
    let digest = built.summary["digest"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let pending_id = client.hold_pending(Pending {
        upload,
        source: Some(SourceMeta {
            root: root.clone(),
            format,
            include,
            digest,
        }),
    });
    Ok(json!({
        "picked": true,
        "summary": built.summary,
        "report": report,
        "pending_id": pending_id,
        "pendingId": pending_id
    }))
}

#[allow(dead_code)]
pub(crate) fn offline_rejected(client: &MemoryClient) -> Result<Value, HostError> {
    let Some(credentials) = client.credentials.as_ref() else {
        return Ok(json!({ "rejected": [] }));
    };
    let file = store::shared_home()
        .join("cache")
        .join(credentials.account.id.to_string())
        .join("cache.db");
    if !file.is_file() {
        return Ok(json!({ "rejected": [] }));
    }
    let connection = Connection::open_with_flags(&file, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|error| HostError::new("CACHE_READ_FAILED", error.to_string()))?;
    let mut statement = connection
        .prepare("SELECT tool, code, message, at FROM rejected ORDER BY seq DESC LIMIT 50")
        .map_err(|error| HostError::new("CACHE_READ_FAILED", error.to_string()))?;
    let rows = statement
        .query_map([], |row| {
            Ok(json!({
                "tool": row.get::<_, String>(0)?,
                "code": row.get::<_, String>(1)?,
                "message": row.get::<_, String>(2)?,
                "at": row.get::<_, i64>(3)?
            }))
        })
        .map_err(|error| HostError::new("CACHE_READ_FAILED", error.to_string()))?;
    let mut rejected = Vec::new();
    for row in rows {
        rejected.push(row.map_err(|error| HostError::new("CACHE_READ_FAILED", error.to_string()))?);
    }
    Ok(json!({"rejected": rejected}))
}

fn upload(client: &MemoryClient, package: &[u8]) -> Result<String, HostError> {
    let (credentials, key) = client.ready()?;
    let upload = format!("upload-{}", store::new_uuid());
    let total = package.len().div_ceil(IMPORT_PART_BYTES).max(1);
    if package.is_empty() {
        let path = format!("/v1/memory/import/parts?upload={upload}&index=0&total=1");
        let _ = sealed_bytes(client, credentials, key, &path, &[])?;
        return Ok(upload);
    }
    for (index, part) in package.chunks(IMPORT_PART_BYTES).enumerate() {
        let path = format!("/v1/memory/import/parts?upload={upload}&index={index}&total={total}");
        let _ = sealed_bytes(client, credentials, key, &path, part)?;
    }
    Ok(upload)
}

fn import_upload(
    client: &MemoryClient,
    upload: &str,
    apply: bool,
    overwrite: bool,
) -> Result<Value, HostError> {
    let (credentials, key) = client.ready()?;
    let mode = if apply { "apply" } else { "preview" };
    let conflict = if overwrite { "overwrite" } else { "skip" };
    let path = format!("/v1/memory/import?mode={mode}&on_conflict={conflict}&upload={upload}");
    let opened = sealed_bytes(client, credentials, key, &path, &[])?;
    serde_json::from_slice(&opened).map_err(Into::into)
}

fn sealed_bytes(
    client: &MemoryClient,
    credentials: &crate::store::Credentials,
    key: &[u8; 32],
    path: &str,
    body: &[u8],
) -> Result<Vec<u8>, HostError> {
    let label = format!("POST {}", path.split('?').next().unwrap_or(path));
    let (envelope, nonce) =
        crypto::seal_request(key, &credentials.key_id, &label, body, crate::api::now_ms())
            .map_err(|code| HostError::new(code, "Unable to encrypt memory request"))?;
    let response: Envelope = client.send_json(
        "POST",
        &credentials.server,
        path,
        Some(&credentials.session_token),
        serde_json::to_value(envelope)?,
    )?;
    crypto::open_response(key, &credentials.key_id, &label, &nonce, &response)
        .map_err(|code| HostError::new(code, "Unable to decrypt memory response"))
}

fn required_path(params: &Value, key: &str) -> Result<PathBuf, HostError> {
    let value = params.get(key).and_then(Value::as_str).unwrap_or("").trim();
    if value.is_empty() {
        return Err(HostError::new(
            "INVALID_INPUT",
            format!("{key} is required"),
        ));
    }
    Ok(PathBuf::from(value))
}

fn build_source(root: &Path, format: &str, include: Include) -> Result<BuiltSource, HostError> {
    let digest = source_digest(root)?;
    let mut files = BTreeMap::<String, Vec<u8>>::new();
    let mut records = Vec::new();
    let mut skills = Vec::new();
    let mut tasks = Vec::new();
    if format == "codex" {
        if include.memories {
            records = codex_records(root)?;
        }
        if include.skills {
            collect_skills(root, &mut skills, &mut files)?;
        }
        if include.tasks {
            collect_tasks(root, &mut tasks)?;
        }
    } else if format == "skills" {
        if include.skills {
            collect_skills_root(root, &mut skills, &mut files)?;
        }
    } else if include.memories {
        records = markdown_records(root)?;
    }
    files.insert("records.jsonl".into(), jsonl(&records)?);
    files.insert("skills.jsonl".into(), jsonl(&skills)?);
    files.insert("tasks.jsonl".into(), jsonl(&tasks)?);
    let hashes = files
        .iter()
        .map(|(path, bytes)| {
            (
                path.clone(),
                Value::String(format!("{:x}", Sha256::digest(bytes))),
            )
        })
        .collect::<Map<_, _>>();
    files.insert(
        "manifest.json".into(),
        serde_json::to_vec_pretty(&json!({
            "format": "mipo-memory",
            "version": 1,
            "generator": format!("MIPO {format} import"),
            "created_at": crate::api::now_ms(),
            "files": hashes
        }))?,
    );
    let summary = json!({
        "root": root.to_string_lossy(),
        "fragments": records.iter().filter(|item| item.get("kind").and_then(Value::as_str) != Some("experience")).count(),
        "experiences": records.iter().filter(|item| item.get("kind").and_then(Value::as_str) == Some("experience")).count(),
        "tasks": tasks.len(),
        "skills": skills.len(),
        "digest": digest,
        "unreadable": []
    });
    Ok(BuiltSource {
        zip: zip_files(files)?,
        summary,
    })
}

fn codex_records(root: &Path) -> Result<Vec<Value>, HostError> {
    let mut result = Vec::new();
    let projects = root.join(".memory/projects");
    if !projects.is_dir() {
        return Ok(result);
    }
    for project in dirs(&projects)? {
        if !project.is_dir() {
            continue;
        }
        let project_name = project
            .file_name()
            .and_then(|v| v.to_str())
            .unwrap_or("")
            .to_lowercase();
        for kind_dir in dirs(&project)? {
            if !kind_dir.is_dir() {
                continue;
            }
            let kind_name = kind_dir.file_name().and_then(|v| v.to_str()).unwrap_or("");
            let kind = match kind_name {
                "tasks" => "task",
                "cases" => "case",
                "handoffs" => "handoff",
                "facts" => "fact",
                "decisions" => "decision",
                "validations" => "fact",
                _ => continue,
            };
            for file in dirs(&kind_dir)? {
                if file.extension().and_then(|v| v.to_str()) != Some("md") {
                    continue;
                }
                let text = fs::read_to_string(&file)
                    .map_err(|error| HostError::new("FILE_READ_FAILED", error.to_string()))?;
                let (front, body) = markdown_parts(&text);
                let id = front
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let id = if id.is_empty() { stable_id(&file) } else { id };
                let base = json!({
                    "id": id,
                    "kind": kind,
                    "project": project_name,
                    "title": front.get("title").and_then(Value::as_str).unwrap_or_else(|| file.file_stem().and_then(|v| v.to_str()).unwrap_or("memory")),
                    "summary": front.get("summary").and_then(Value::as_str).unwrap_or(""),
                    "body": clip(&body),
                    "anchors": {"files": [], "errors": [], "symbols": [], "concepts": []},
                    "task_id": front.get("task_id").cloned().unwrap_or(Value::Null),
                    "verification": "verified",
                    "importance": 1,
                    "confidence": "medium",
                    "source_agent": "codex",
                    "created_at": crate::api::now_ms()
                });
                result.push(base.clone());
                if let Some(experience_body) = section(&body, "Experience") {
                    let mut experience = base;
                    experience["id"] = json!(format!("{}-exp", id));
                    experience["kind"] = json!("experience");
                    experience["canonical_id"] = json!(id);
                    experience["summary"] =
                        json!(experience_body.lines().next().unwrap_or("").trim());
                    experience["body"] = json!(clip(&experience_body));
                    experience["verification"] = json!(
                        front
                            .get("verification")
                            .and_then(Value::as_str)
                            .unwrap_or("candidate")
                    );
                    result.push(experience);
                }
            }
        }
    }
    Ok(result)
}

fn markdown_records(root: &Path) -> Result<Vec<Value>, HostError> {
    let mut result = Vec::new();
    let mut files = Vec::new();
    collect_paths(root, &mut files)?;
    for file in files
        .into_iter()
        .filter(|file| {
            matches!(
                file.extension().and_then(|v| v.to_str()),
                Some("md") | Some("markdown")
            )
        })
        .filter(|file| file.file_name().and_then(|v| v.to_str()) != Some("SKILL.md"))
        .take(2000)
    {
        let text = fs::read_to_string(&file)
            .map_err(|error| HostError::new("FILE_READ_FAILED", error.to_string()))?;
        let (front, body) = markdown_parts(&text);
        if body.trim().is_empty() {
            continue;
        }
        let title = front
            .get("title")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .or_else(|| {
                body.lines()
                    .find(|line| line.trim_start().starts_with('#'))
                    .map(|line| line.trim_start_matches('#').trim().to_owned())
            })
            .unwrap_or_else(|| {
                file.file_stem()
                    .and_then(|v| v.to_str())
                    .unwrap_or("memory")
                    .to_owned()
            });
        result.push(json!({
            "id": front.get("id").and_then(Value::as_str).map(str::to_owned).unwrap_or_else(|| stable_id(&file)),
            "kind": "fact",
            "project": front.get("project").and_then(Value::as_str).unwrap_or(""),
            "title": title.chars().take(200).collect::<String>(),
            "summary": front.get("summary").and_then(Value::as_str).unwrap_or(""),
            "body": clip(&body),
            "anchors": {"files": [], "errors": [], "symbols": [], "concepts": []},
            "task_id": Value::Null,
            "verification": "verified",
            "importance": 1,
            "confidence": "medium",
            "source_agent": "import",
            "created_at": crate::api::now_ms()
        }));
    }
    Ok(result)
}

fn collect_skills(
    root: &Path,
    output: &mut Vec<Value>,
    files: &mut BTreeMap<String, Vec<u8>>,
) -> Result<(), HostError> {
    collect_skills_root(root, output, files)
}

fn collect_skills_root(
    root: &Path,
    output: &mut Vec<Value>,
    files: &mut BTreeMap<String, Vec<u8>>,
) -> Result<(), HostError> {
    let folders = if root.join("SKILL.md").is_file() {
        vec![root.to_path_buf()]
    } else {
        dirs(root)?
            .into_iter()
            .filter(|path| {
                path.is_dir()
                    && !path
                        .file_name()
                        .and_then(|v| v.to_str())
                        .unwrap_or("")
                        .starts_with('.')
            })
            .collect()
    };
    for folder in folders {
        let value = match skill_files::read_skill(&folder, true) {
            Ok(value) => value,
            Err(_) => continue,
        };
        let name = value
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("skill")
            .to_owned();
        let attachment_values = value
            .get("files")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut paths = Vec::new();
        for attachment in attachment_values {
            let relative = attachment.get("path").and_then(Value::as_str).unwrap_or("");
            let content = attachment
                .get("content")
                .and_then(Value::as_str)
                .unwrap_or("");
            paths.push(relative.to_owned());
            files.insert(
                format!("skills/{name}/{relative}"),
                content.as_bytes().to_vec(),
            );
        }
        output.push(json!({
            "name": name,
            "description": value.get("description").cloned().unwrap_or_default(),
            "triggers": value.get("triggers").cloned().unwrap_or_else(|| json!([])),
            "body": value.get("body").cloned().unwrap_or_default(),
            "files": paths,
            "status": "verified",
            "source_agent": "import"
        }));
    }
    Ok(())
}

fn collect_tasks(root: &Path, output: &mut Vec<Value>) -> Result<(), HostError> {
    let state = [
        root.to_path_buf(),
        root.parent().unwrap_or(root).to_path_buf(),
    ]
    .into_iter()
    .find(|path| path.join(".state/finalization").is_dir());
    let Some(state) = state else {
        return Ok(());
    };
    for file in dirs(&state.join(".state/finalization"))?
        .into_iter()
        .filter(|file| file.extension().and_then(|v| v.to_str()) == Some("json"))
    {
        let text = fs::read_to_string(&file)
            .map_err(|error| HostError::new("FILE_READ_FAILED", error.to_string()))?;
        let value: Value = serde_json::from_str(&text)?;
        let task_id = value.get("task_id").and_then(Value::as_str).unwrap_or("");
        if task_id.is_empty() {
            continue;
        }
        output.push(json!({
            "task_id": task_id,
            "project": value.get("project_key").cloned().unwrap_or_default(),
            "goal": value.get("goal").cloned().unwrap_or_default(),
            "anchors": value.get("strong_anchors").cloned().unwrap_or_else(|| json!([])),
            "stage": value.get("learning_stage").cloned().unwrap_or_else(|| json!("implementation")),
            "state": value.get("finalization_state").cloned().unwrap_or_else(|| json!("sedimented")),
            "blocked_reason": value.get("blocked_reason").cloned().unwrap_or(Value::Null),
            "detail": value,
            "source_agent": "codex",
            "created_at": crate::api::now_ms(),
            "updated_at": crate::api::now_ms()
        }));
    }
    Ok(())
}

fn source_digest(root: &Path) -> Result<String, HostError> {
    let mut paths = Vec::new();
    collect_paths(root, &mut paths)?;
    paths.sort();
    let mut hash = Sha256::new();
    for path in paths {
        let relative = path.strip_prefix(root).unwrap_or(&path).to_string_lossy();
        let bytes = fs::read(&path)
            .map_err(|error| HostError::new("FILE_READ_FAILED", error.to_string()))?;
        hash.update(relative.as_bytes());
        hash.update(&bytes);
    }
    Ok(format!("{:x}", hash.finalize()))
}

fn dirs(path: &Path) -> Result<Vec<PathBuf>, HostError> {
    let mut values = fs::read_dir(path)
        .map_err(|error| HostError::new("FILE_READ_FAILED", error.to_string()))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect::<Vec<_>>();
    values.sort();
    Ok(values)
}

fn collect_paths(folder: &Path, output: &mut Vec<PathBuf>) -> Result<(), HostError> {
    for path in dirs(folder)? {
        let name = path.file_name().and_then(|v| v.to_str()).unwrap_or("");
        if matches!(name, ".git" | "node_modules" | ".DS_Store") {
            continue;
        }
        let metadata = fs::symlink_metadata(&path)
            .map_err(|error| HostError::new("FILE_READ_FAILED", error.to_string()))?;
        if metadata.file_type().is_symlink() {
            continue;
        }
        if metadata.is_dir() {
            collect_paths(&path, output)?;
        } else if metadata.is_file() {
            output.push(path);
        }
    }
    Ok(())
}

fn markdown_parts(text: &str) -> (Map<String, Value>, String) {
    let Some(rest) = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"))
    else {
        return (Map::new(), text.to_owned());
    };
    let Some(end) = rest.find("\n---") else {
        return (Map::new(), text.to_owned());
    };
    let mut front = Map::new();
    for line in rest[..end].lines() {
        if let Some((key, value)) = line.split_once(':') {
            front.insert(
                key.trim().to_owned(),
                Value::String(value.trim().trim_matches(['\'', '"']).to_owned()),
            );
        }
    }
    let start = end + "\n---".len();
    let body = rest[start..]
        .strip_prefix('\n')
        .unwrap_or(&rest[start..])
        .trim()
        .to_owned();
    (front, body)
}

fn section(body: &str, title: &str) -> Option<String> {
    let needle = format!("## {title}");
    let start = body
        .lines()
        .position(|line| line.trim().eq_ignore_ascii_case(&needle))?;
    let text = body
        .lines()
        .skip(start + 1)
        .take_while(|line| !line.trim_start().starts_with("## "))
        .collect::<Vec<_>>()
        .join("\n");
    (!text.trim().is_empty()).then_some(text.trim().to_owned())
}

fn clip(value: &str) -> String {
    value.chars().take(BODY_MAX).collect()
}

fn stable_id(path: &Path) -> String {
    let digest = format!("{:x}", Sha256::digest(path.to_string_lossy().as_bytes()));
    format!("md-{}", &digest[..24])
}

fn jsonl(values: &[Value]) -> Result<Vec<u8>, HostError> {
    let mut output = Vec::new();
    for value in values {
        serde_json::to_writer(&mut output, value)?;
        output.push(b'\n');
    }
    Ok(output)
}

fn zip_files(files: BTreeMap<String, Vec<u8>>) -> Result<Vec<u8>, HostError> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, bytes) in files {
        writer.start_file(name, options).map_err(zip_error)?;
        writer
            .write_all(&bytes)
            .map_err(|error| HostError::new("PACKAGE_WRITE_FAILED", error.to_string()))?;
    }
    writer
        .finish()
        .map(|cursor| cursor.into_inner())
        .map_err(zip_error)
}

fn zip_error(error: zip::result::ZipError) -> HostError {
    HostError::new("PACKAGE_WRITE_FAILED", error.to_string())
}
