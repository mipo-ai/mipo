use super::state::AppState;
use anyhow::{Context, Result, anyhow};
use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

pub fn home_dir() -> String {
    dirs::home_dir()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| {
            if cfg!(windows) {
                "C:\\".to_string()
            } else {
                "/".to_string()
            }
        })
}

pub fn expand_tilde(input: &str) -> PathBuf {
    if input == "~" {
        return PathBuf::from(home_dir());
    }
    if let Some(rest) = input.strip_prefix("~/").or_else(|| input.strip_prefix("~\\")) {
        return PathBuf::from(home_dir()).join(rest);
    }
    PathBuf::from(input)
}

#[cfg(unix)]
fn format_permissions(meta: &fs::Metadata) -> String {
    use std::os::unix::fs::PermissionsExt;
    let mode = meta.permissions().mode();
    let mut s = String::with_capacity(9);
    for shift in [6, 3, 0] {
        let bits = (mode >> shift) & 0o7;
        s.push(if bits & 4 != 0 { 'r' } else { '-' });
        s.push(if bits & 2 != 0 { 'w' } else { '-' });
        s.push(if bits & 1 != 0 { 'x' } else { '-' });
    }
    s
}

#[cfg(not(unix))]
fn format_permissions(meta: &fs::Metadata) -> String {
    if meta.permissions().readonly() {
        "r--r--r--".to_string()
    } else {
        "rw-rw-rw-".to_string()
    }
}

fn modified_ms(meta: &fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn file_type_str(ft: &fs::FileType) -> &'static str {
    if ft.is_symlink() {
        "symlink"
    } else if ft.is_dir() {
        "directory"
    } else {
        "file"
    }
}

pub fn list_drives() -> Vec<String> {
    #[cfg(windows)]
    {
        let mut drives = Vec::new();
        for c in b'A'..=b'Z' {
            let root = format!("{}:\\", c as char);
            if Path::new(&root).exists() {
                drives.push(root);
            }
        }
        if drives.is_empty() {
            drives.push("C:\\".to_string());
        }
        drives
    }
    #[cfg(not(windows))]
    {
        vec!["/".to_string()]
    }
}

pub fn get_system_info() -> Value {
    let username = std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_else(|_| "user".to_string());
    let hostname = std::env::var("HOSTNAME")
        .or_else(|_| std::env::var("COMPUTERNAME"))
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| {
            std::process::Command::new("hostname")
                .output()
                .ok()
                .and_then(|o| String::from_utf8(o.stdout).ok())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| "localhost".to_string());
    json!({
        "username": username,
        "hostname": hostname,
    })
}

pub fn list_local_dir(path_str: &str) -> Result<Value> {
    let dir = if path_str.trim().is_empty() {
        PathBuf::from(home_dir())
    } else {
        expand_tilde(path_str)
    };
    let mut entries = Vec::new();
    for entry in fs::read_dir(&dir).with_context(|| format!("read_dir {}", dir.display()))? {
        let Ok(entry) = entry else { continue };
        let name = entry.file_name().to_string_lossy().to_string();
        let full = entry.path();
        let Ok(sym_meta) = fs::symlink_metadata(&full) else {
            continue;
        };
        let ft = sym_meta.file_type();
        let mut kind = file_type_str(&ft);
        let mut link_target: Option<String> = None;
        let mut effective_meta = sym_meta.clone();
        if ft.is_symlink() {
            link_target = fs::read_link(&full)
                .ok()
                .map(|p| p.to_string_lossy().to_string());
            if let Ok(target_meta) = fs::metadata(&full) {
                if target_meta.is_dir() {
                    kind = "symlink";
                }
                effective_meta = target_meta;
            }
        }
        let hidden = name.starts_with('.');
        let mtime = modified_ms(&effective_meta);
        entries.push(json!({
            "name": name,
            "type": kind,
            "size": if effective_meta.is_dir() { 0 } else { effective_meta.len() },
            "lastModified": mtime,
            "permissions": format_permissions(&effective_meta),
            "linkTarget": link_target,
            "hidden": hidden,
        }));
    }
    Ok(Value::Array(entries))
}

pub fn list_local_tree(path_str: &str, max_dirs: usize, max_entries: usize) -> Result<Value> {
    let root = expand_tilde(path_str);
    let mut out = Vec::new();
    let mut stack = vec![(root.clone(), String::new())];
    let mut dir_count = 0usize;
    while let Some((cur, rel_prefix)) = stack.pop() {
        if dir_count >= max_dirs || out.len() >= max_entries {
            break;
        }
        dir_count += 1;
        let Ok(rd) = fs::read_dir(&cur) else { continue };
        for entry in rd.flatten() {
            if out.len() >= max_entries {
                break;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            let full = entry.path();
            let Ok(meta) = fs::symlink_metadata(&full) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            let rel = if rel_prefix.is_empty() {
                name
            } else {
                format!("{rel_prefix}/{name}")
            };
            if meta.is_dir() {
                out.push(json!({
                    "localPath": full.to_string_lossy(),
                    "relativePath": rel,
                    "type": "directory",
                    "size": 0,
                    "lastModified": modified_ms(&meta),
                }));
                stack.push((full, rel));
            } else if meta.is_file() {
                out.push(json!({
                    "localPath": full.to_string_lossy(),
                    "relativePath": rel,
                    "type": "file",
                    "size": meta.len(),
                    "lastModified": modified_ms(&meta),
                }));
            }
        }
    }
    Ok(Value::Array(out))
}

pub fn stat_local(path_str: &str, follow: bool) -> Result<Value> {
    let p = expand_tilde(path_str);
    let meta = if follow {
        fs::metadata(&p)
    } else {
        fs::symlink_metadata(&p)
    }
    .with_context(|| format!("stat {}", p.display()))?;
    let name = p
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path_str.to_string());
    Ok(json!({
        "name": name,
        "type": file_type_str(&meta.file_type()),
        "size": if meta.is_dir() { 0 } else { meta.len() },
        "sizeKnown": true,
        "lastModified": modified_ms(&meta),
        "permissions": format_permissions(&meta),
    }))
}

pub fn realpath_local(path_str: &str) -> Result<String> {
    let p = expand_tilde(path_str);
    let canon = fs::canonicalize(&p).with_context(|| format!("realpath {}", p.display()))?;
    Ok(canon.to_string_lossy().to_string())
}

pub fn read_local_file_b64(path_str: &str, max_bytes: Option<usize>) -> Result<String> {
    let p = expand_tilde(path_str);
    let mut data = fs::read(&p).with_context(|| format!("read {}", p.display()))?;
    if let Some(limit) = max_bytes
        && data.len() > limit
    {
        data.truncate(limit);
    }
    Ok(B64.encode(data))
}

pub fn write_local_file_b64(path_str: &str, content_b64: &str) -> Result<()> {
    let p = expand_tilde(path_str);
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent)?;
    }
    let bytes = B64.decode(content_b64).context("decode base64")?;
    fs::write(&p, bytes).with_context(|| format!("write {}", p.display()))?;
    Ok(())
}

pub fn mkdir_local(path_str: &str) -> Result<()> {
    let p = expand_tilde(path_str);
    fs::create_dir_all(&p).with_context(|| format!("mkdir {}", p.display()))
}

pub fn delete_local_file(path_str: &str) -> Result<()> {
    let p = expand_tilde(path_str);
    let meta = fs::symlink_metadata(&p).with_context(|| format!("delete {}", p.display()))?;
    if meta.file_type().is_dir() && !meta.file_type().is_symlink() {
        fs::remove_dir_all(&p)?;
    } else {
        fs::remove_file(&p)?;
    }
    Ok(())
}

pub fn rename_local_file(old_path: &str, new_path: &str) -> Result<()> {
    fs::rename(expand_tilde(old_path), expand_tilde(new_path)).context("rename local file")
}

pub fn validate_path(path_str: &str) -> Value {
    let p = expand_tilde(path_str);
    match fs::metadata(&p) {
        Ok(meta) => {
            #[cfg(unix)]
            let is_exec = {
                use std::os::unix::fs::PermissionsExt;
                meta.is_file() && (meta.permissions().mode() & 0o111 != 0)
            };
            #[cfg(not(unix))]
            let is_exec = meta.is_file();
            json!({
                "exists": true,
                "isFile": meta.is_file(),
                "isDirectory": meta.is_dir(),
                "isExecutable": is_exec,
            })
        }
        Err(_) => json!({
            "exists": false,
            "isFile": false,
            "isDirectory": false,
            "isExecutable": false,
        }),
    }
}

pub fn temp_dir_info(state: &AppState) -> Value {
    let mut file_count = 0u64;
    let mut total_size = 0u64;
    if let Ok(rd) = fs::read_dir(&state.temp_dir) {
        for e in rd.flatten() {
            if let Ok(m) = e.metadata()
                && m.is_file()
            {
                file_count += 1;
                total_size += m.len();
            }
        }
    }
    let path_str = state.temp_dir.to_string_lossy().to_string();
    json!({
        "path": path_str,
        "fileCount": file_count,
        "totalSize": total_size,
        "isCustom": false,
        "defaultPath": path_str,
    })
}

pub fn clear_temp_dir(state: &AppState) -> Value {
    let mut deleted = 0u64;
    let mut failed = 0u64;
    if let Ok(rd) = fs::read_dir(&state.temp_dir) {
        for e in rd.flatten() {
            let p = e.path();
            let res = if p.is_dir() {
                fs::remove_dir_all(&p)
            } else {
                fs::remove_file(&p)
            };
            if res.is_ok() {
                deleted += 1;
            } else {
                failed += 1;
            }
        }
    }
    json!({
        "deletedCount": deleted,
        "failedCount": failed,
    })
}

pub fn open_with_system(target: &str) -> Result<()> {
    let target = target.trim();
    if target.is_empty() {
        return Err(anyhow!("empty path/url"));
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg(target).spawn()?;
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open").arg(target).spawn()?;
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", "", target])
            .spawn()?;
    }
    Ok(())
}

pub fn read_ssh_config_text() -> String {
    let p = Path::new(&home_dir()).join(".ssh").join("config");
    fs::read_to_string(p).unwrap_or_default()
}
