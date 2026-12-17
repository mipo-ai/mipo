//! Streaming archive downloader with SHA-256 verification and Zip-Slip traversal protection.

use crate::catalog::{CatalogVersion, find_catalog_item};
use crate::platform::{command_hidden, host_os_name, set_executable_file_mode, validate_safe_subpath};
use crate::state::MirrorConfig;
use flate2::read::GzDecoder;
use mipo_sidecar_rpc::{RpcContext, proxy_detect};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use tar::Archive;
use zip::ZipArchive;

pub fn install_catalog_package(
    ctx: &RpcContext,
    item_id: &str,
    version: &str,
    target_dir: &Path,
    mirror: &MirrorConfig,
) -> Result<PathBuf, String> {
    let item = find_catalog_item(item_id).ok_or_else(|| format!("Unknown package: {item_id}"))?;
    let ver_spec = if version.trim().is_empty() {
        item.versions
            .first()
            .cloned()
            .ok_or_else(|| format!("No downloadable version for {item_id}"))?
    } else {
        item.versions
            .iter()
            .find(|v| v.version == version.trim())
            .cloned()
            .or_else(|| {
                build_custom_download_spec(item_id, version.trim())
            })
            .ok_or_else(|| format!("Version `{version}` not found for `{item_id}`"))?
    };

    if ver_spec.url.is_empty() || ver_spec.archive_type == "system-pkg" {
        return install_via_host_pkg_manager(ctx, item_id, &ver_spec, target_dir);
    }

    let url = rewrite_mirror_url(&ver_spec.url, mirror);
    let task_id = format!("install-{item_id}-{}", ver_spec.version);
    ctx.notify(
        "task.progress",
        json!({
            "taskId": task_id,
            "itemId": item_id,
            "version": ver_spec.version,
            "percent": 2,
            "message": format!("Downloading {item_id} {}...", ver_spec.version),
        }),
    );

    let tmp_dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let archive_name = if ver_spec.archive_type == "zip" {
        "package.zip"
    } else {
        "package.tar.gz"
    };
    let archive_path = tmp_dir.path().join(archive_name);

    download_with_progress(
        ctx,
        &task_id,
        item_id,
        &ver_spec.version,
        &url,
        &archive_path,
        &ver_spec.sha256,
        mirror.use_system_proxy,
    )?;

    ctx.notify(
        "task.progress",
        json!({
            "taskId": task_id,
            "itemId": item_id,
            "version": ver_spec.version,
            "percent": 82,
            "message": format!("Extracting {item_id} {}...", ver_spec.version),
        }),
    );

    let install_root = target_dir.join(item_id).join(&ver_spec.version);
    if install_root.exists() {
        let _ = fs::remove_dir_all(&install_root);
    }
    fs::create_dir_all(&install_root).map_err(|e| e.to_string())?;

    if ver_spec.archive_type == "zip" {
        extract_zip_safe(&archive_path, &install_root)?;
    } else {
        extract_tar_gz_safe(&archive_path, &install_root)?;
    }

    flatten_single_root_subdir(&install_root)?;

    ctx.notify(
        "task.progress",
        json!({
            "taskId": task_id,
            "itemId": item_id,
            "version": ver_spec.version,
            "percent": 100,
            "message": format!("Installed {item_id} {}", ver_spec.version),
        }),
    );
    Ok(install_root)
}

fn build_custom_download_spec(item_id: &str, ver: &str) -> Option<CatalogVersion> {
    if !ver
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_')
    {
        return None;
    }
    if item_id == "node" {
        let os = host_os_name();
        let arch = crate::platform::host_arch_name();
        let (plat, ext) = match (os, arch) {
            ("macos", "arm64") => ("darwin-arm64", "tar.gz"),
            ("macos", _) => ("darwin-x64", "tar.gz"),
            ("windows", _) => ("win-x64", "zip"),
            (_, "arm64") => ("linux-arm64", "tar.gz"),
            _ => ("linux-x64", "tar.gz"),
        };
        let clean = ver.trim_start_matches('v');
        return Some(CatalogVersion {
            version: clean.to_string(),
            url: format!("https://nodejs.org/dist/v{clean}/node-v{clean}-{plat}.{ext}"),
            sha256: String::new(),
            archive_type: ext.to_string(),
            brew_formula: String::new(),
            scoop_pkg: String::new(),
            apt_pkg: String::new(),
        });
    }
    None
}

fn rewrite_mirror_url(url: &str, mirror: &MirrorConfig) -> String {
    let custom = mirror.custom_base_url.trim().trim_end_matches('/');
    if !custom.is_empty() && url.starts_with("https://github.com/") {
        return format!("{custom}/{url}");
    }
    if mirror.mode == "cn" && url.starts_with("https://nodejs.org/dist/") {
        return url.replacen("https://nodejs.org/dist/", "https://npmmirror.com/mirrors/node/", 1);
    }
    if mirror.mode == "cn" && url.starts_with("https://go.dev/dl/") {
        return url.replacen("https://go.dev/dl/", "https://golang.google.cn/dl/", 1);
    }
    url.to_string()
}

fn download_with_progress(
    ctx: &RpcContext,
    task_id: &str,
    item_id: &str,
    version: &str,
    url: &str,
    dst: &Path,
    expected_sha256: &str,
    use_system_proxy: bool,
) -> Result<(), String> {
    let is_loopback = url.starts_with("http://127.0.0.1")
        || url.starts_with("http://localhost")
        || url.starts_with("http://[::1]");
    let mut builder = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(300))
        .user_agent("MIPO-DevStack/1.0");
    if is_loopback {
        builder = builder.no_proxy();
    } else if use_system_proxy {
        let proxy_status = proxy_detect::detect_local_proxy_status("127.0.0.1", 7897);
        if let Some(http_url) = proxy_status.get("httpProxy").and_then(|v| v.as_str())
            && !http_url.is_empty()
            && let Ok(proxy) = reqwest::Proxy::all(http_url)
        {
            builder = builder.proxy(proxy);
        }
    }
    let client = builder.build().map_err(|e| e.to_string())?;
    let mut resp = client
        .get(url)
        .send()
        .map_err(|e| format!("Download request failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Download failed with HTTP {}", resp.status()));
    }
    let total = resp.content_length().unwrap_or(0);
    let mut file = File::create(dst).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 32 * 1024];
    let mut downloaded: u64 = 0;
    let mut last_pct: u64 = 2;

    loop {
        let n = resp.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        hasher.update(&buf[..n]);
        downloaded += n as u64;
        if total > 0 {
            let pct = 5 + (downloaded * 75) / total;
            if pct >= last_pct + 5 {
                last_pct = pct;
                ctx.notify(
                    "task.progress",
                    json!({
                        "taskId": task_id,
                        "itemId": item_id,
                        "version": version,
                        "percent": pct,
                        "downloadedBytes": downloaded,
                        "totalBytes": total,
                        "message": format!("Downloading {item_id} {version} ({pct}%)"),
                    }),
                );
            }
        }
    }
    file.flush().map_err(|e| e.to_string())?;

    if !expected_sha256.trim().is_empty() {
        let actual = format!("{:x}", hasher.finalize());
        if !actual.eq_ignore_ascii_case(expected_sha256.trim()) {
            return Err(format!(
                "SHA-256 verification failed: expected {}, got {actual}",
                expected_sha256.trim()
            ));
        }
    }
    Ok(())
}

/// Rejects any relative path containing `..`, root prefixes, or Windows drive prefixes.
pub fn validate_archive_rel_path(rel: &Path) -> Result<PathBuf, String> {
    let mut cleaned = PathBuf::new();
    for comp in rel.components() {
        match comp {
            Component::Normal(part) => cleaned.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!(
                    "Blocked unsafe archive path traversal entry: {}",
                    rel.display()
                ));
            }
        }
    }
    if cleaned.as_os_str().is_empty() {
        return Err("Empty archive entry path".into());
    }
    Ok(cleaned)
}

pub fn extract_tar_gz_safe(archive_path: &Path, dest: &Path) -> Result<(), String> {
    let f = File::open(archive_path).map_err(|e| e.to_string())?;
    let dec = GzDecoder::new(f);
    let mut archive = Archive::new(dec);
    for entry_res in archive.entries().map_err(|e| e.to_string())? {
        let mut entry = entry_res.map_err(|e| e.to_string())?;
        let rel = entry.path().map_err(|e| e.to_string())?.into_owned();
        let safe_rel = validate_archive_rel_path(&rel)?;
        let out_path = validate_safe_subpath(dest, &dest.join(&safe_rel))?;
        let etype = entry.header().entry_type();
        if etype.is_dir() {
            fs::create_dir_all(&out_path).map_err(|e| e.to_string())?;
        } else if etype.is_file() {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            entry.unpack(&out_path).map_err(|e| e.to_string())?;
            if let Ok(mode) = entry.header().mode()
                && (mode & 0o111) != 0
            {
                set_executable_file_mode(&out_path);
            }
        }
    }
    Ok(())
}

pub fn extract_zip_safe(archive_path: &Path, dest: &Path) -> Result<(), String> {
    let f = File::open(archive_path).map_err(|e| e.to_string())?;
    let mut archive = ZipArchive::new(f).map_err(|e| e.to_string())?;
    for idx in 0..archive.len() {
        let mut entry = archive.by_index(idx).map_err(|e| e.to_string())?;
        let Some(raw_path) = entry.enclosed_name() else {
            return Err(format!("Blocked unsafe Zip-Slip entry: {}", entry.name()));
        };
        let safe_rel = validate_archive_rel_path(&raw_path)?;
        let out_path = validate_safe_subpath(dest, &dest.join(&safe_rel))?;
        if entry.is_dir() {
            fs::create_dir_all(&out_path).map_err(|e| e.to_string())?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let mut out = File::create(&out_path).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
            if let Some(mode) = entry.unix_mode()
                && (mode & 0o111) != 0
            {
                set_executable_file_mode(&out_path);
            }
        }
    }
    Ok(())
}

fn flatten_single_root_subdir(dest: &Path) -> Result<(), String> {
    let entries: Vec<PathBuf> = fs::read_dir(dest)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok().map(|x| x.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| !n.starts_with('.'))
        })
        .collect();
    if entries.len() == 1 && entries[0].is_dir() {
        let nested = &entries[0];
        let tmp_parent = dest.with_file_name(format!("tmp-flatten-{}", uuid::Uuid::new_v4()));
        fs::rename(nested, &tmp_parent).map_err(|e| e.to_string())?;
        for child in fs::read_dir(&tmp_parent).map_err(|e| e.to_string())? {
            let child = child.map_err(|e| e.to_string())?;
            let target = dest.join(child.file_name());
            fs::rename(child.path(), target).map_err(|e| e.to_string())?;
        }
        let _ = fs::remove_dir_all(&tmp_parent);
    }
    Ok(())
}

fn find_pkg_manager_exe(candidates: &[&str]) -> Option<PathBuf> {
    for c in candidates {
        let p = Path::new(c);
        if p.is_absolute() && p.is_file() {
            return Some(p.to_path_buf());
        }
    }
    if let Some(path_os) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_os) {
            for c in candidates {
                let p = Path::new(c);
                if p.is_absolute() {
                    continue;
                }
                let cand = dir.join(c);
                if cand.is_file() {
                    return Some(cand);
                }
            }
        }
    }
    None
}

pub fn resolve_system_pkg_command(
    item_id: &str,
    ver: &CatalogVersion,
    os: &str,
) -> Option<(PathBuf, Vec<String>, String)> {
    // 1. Rust toolchain uses rustup directly if available
    if item_id == "rust" {
        let rustup_cands: Vec<String> = if os == "windows" {
            let home_rustup = std::env::var("USERPROFILE")
                .map(|h| format!(r"{h}\.cargo\bin\rustup.exe"))
                .unwrap_or_default();
            vec![home_rustup, "rustup.exe".into()]
        } else {
            let home_rustup = std::env::var("HOME")
                .map(|h| format!("{h}/.cargo/bin/rustup"))
                .unwrap_or_default();
            vec![home_rustup, "/opt/homebrew/bin/rustup".into(), "rustup".into()]
        };
        let refs: Vec<&str> = rustup_cands.iter().filter(|s| !s.is_empty()).map(String::as_str).collect();
        if let Some(exe) = find_pkg_manager_exe(&refs) {
            let tc = if ver.version.trim().is_empty() { "stable" } else { ver.version.trim() };
            return Some((
                exe,
                vec!["toolchain".into(), "install".into(), tc.into()],
                format!("rustup toolchain install {tc}"),
            ));
        }
    }

    match os {
        "macos" => {
            let brew = find_pkg_manager_exe(&[
                "/opt/homebrew/bin/brew",
                "/usr/local/bin/brew",
                "brew",
            ])?;
            let formula = ver.brew_formula.trim();
            if formula.is_empty() {
                return None;
            }
            Some((
                brew,
                vec!["install".into(), formula.into()],
                format!("brew install {formula}"),
            ))
        }
        "windows" => {
            let mut scoop_cands = Vec::new();
            if let Ok(home) = std::env::var("USERPROFILE") {
                scoop_cands.push(format!(r"{home}\scoop\shims\scoop.cmd"));
                scoop_cands.push(format!(r"{home}\scoop\shims\scoop.exe"));
            }
            scoop_cands.push("scoop.cmd".into());
            scoop_cands.push("scoop.exe".into());
            let scoop_refs: Vec<&str> = scoop_cands.iter().map(String::as_str).collect();
            if !ver.scoop_pkg.trim().is_empty()
                && let Some(exe) = find_pkg_manager_exe(&scoop_refs)
            {
                let pkg = ver.scoop_pkg.trim();
                return Some((
                    exe,
                    vec!["install".into(), pkg.into()],
                    format!("scoop install {pkg}"),
                ));
            }
            if !ver.scoop_pkg.trim().is_empty()
                && let Some(exe) = find_pkg_manager_exe(&["winget.exe"])
            {
                let pkg = ver.scoop_pkg.trim();
                return Some((
                    exe,
                    vec![
                        "install".into(),
                        pkg.into(),
                        "--accept-package-agreements".into(),
                        "--accept-source-agreements".into(),
                    ],
                    format!("winget install {pkg}"),
                ));
            }
            None
        }
        _ => {
            if !ver.brew_formula.trim().is_empty()
                && let Some(exe) = find_pkg_manager_exe(&[
                    "/home/linuxbrew/.linuxbrew/bin/brew",
                    "brew",
                ])
            {
                let formula = ver.brew_formula.trim();
                return Some((
                    exe,
                    vec!["install".into(), formula.into()],
                    format!("brew install {formula}"),
                ));
            }
            if !ver.apt_pkg.trim().is_empty()
                && let Some(exe) = find_pkg_manager_exe(&["/usr/bin/apt-get", "apt-get"])
            {
                let pkg = ver.apt_pkg.trim();
                return Some((
                    exe,
                    vec!["install".into(), "-y".into(), pkg.into()],
                    format!("apt-get install -y {pkg}"),
                ));
            }
            None
        }
    }
}

fn install_via_host_pkg_manager(
    ctx: &RpcContext,
    item_id: &str,
    ver: &CatalogVersion,
    target_dir: &Path,
) -> Result<PathBuf, String> {
    let os = host_os_name();
    let Some((exe, args, label)) = resolve_system_pkg_command(item_id, ver, os) else {
        return Err(format!(
            "`{item_id}` uses OS package installation (`brew install {}` / `scoop install {}` / `apt install {}`), but no supported package manager was found on this machine. Install one or add a custom binary directory.",
            ver.brew_formula, ver.scoop_pkg, ver.apt_pkg
        ));
    };

    let task_id = format!("install-{item_id}-{}", ver.version);
    ctx.notify(
        "task.progress",
        json!({
            "taskId": task_id,
            "itemId": item_id,
            "version": ver.version,
            "percent": 10,
            "message": format!("Running `{label}`..."),
        }),
    );

    let mut child = command_hidden(&exe)
        .args(&args)
        .env("HOMEBREW_NO_AUTO_UPDATE", "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to launch `{label}`: {e}"))?;

    if let Some(stdout) = child.stdout.take() {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if !line.trim().is_empty() {
                ctx.notify("task.log", json!({ "line": line }));
            }
        }
    }
    let mut err_tail = Vec::new();
    if let Some(stderr) = child.stderr.take() {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            if !line.trim().is_empty() {
                ctx.notify("task.log", json!({ "line": line }));
                if err_tail.len() > 20 {
                    err_tail.remove(0);
                }
                err_tail.push(line);
            }
        }
    }

    let status = child.wait().map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!(
            "`{label}` failed ({status}). {}",
            err_tail.join(" | ")
        ));
    }

    let marker_root = target_dir.join(item_id).join(&ver.version);
    let _ = fs::create_dir_all(&marker_root);
    ctx.notify(
        "task.progress",
        json!({
            "taskId": task_id,
            "itemId": item_id,
            "version": ver.version,
            "percent": 100,
            "message": format!("Installed {item_id} {} via host package manager", ver.version),
        }),
    );
    Ok(marker_root)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    #[test]
    fn zip_slip_entries_are_blocked() {
        let tmp = tempfile::tempdir().unwrap();
        let zip_path = tmp.path().join("evil.zip");
        {
            let file = File::create(&zip_path).unwrap();
            let mut zw = zip::ZipWriter::new(file);
            zw.start_file("../escape.txt", SimpleFileOptions::default())
                .unwrap();
            zw.write_all(b"pwn").unwrap();
            zw.finish().unwrap();
        }
        let out_dir = tmp.path().join("out");
        fs::create_dir_all(&out_dir).unwrap();
        let res = extract_zip_safe(&zip_path, &out_dir);
        assert!(res.is_err());
        assert!(!tmp.path().join("escape.txt").exists());
    }

    #[test]
    fn valid_zip_extracts_and_flattens_single_root() {
        let tmp = tempfile::tempdir().unwrap();
        let zip_path = tmp.path().join("ok.zip");
        {
            let file = File::create(&zip_path).unwrap();
            let mut zw = zip::ZipWriter::new(file);
            zw.start_file("pkg-1.0/bin/tool", SimpleFileOptions::default())
                .unwrap();
            zw.write_all(b"binary").unwrap();
            zw.finish().unwrap();
        }
        let out_dir = tmp.path().join("out");
        fs::create_dir_all(&out_dir).unwrap();
        extract_zip_safe(&zip_path, &out_dir).unwrap();
        flatten_single_root_subdir(&out_dir).unwrap();
        assert!(out_dir.join("bin/tool").is_file());
    }

    #[test]
    fn mirror_url_rewrite_respects_cn_and_custom() {
        let cn = MirrorConfig {
            mode: "cn".into(),
            custom_base_url: String::new(),
            use_system_proxy: true,
        };
        assert_eq!(
            rewrite_mirror_url("https://nodejs.org/dist/v22.14.0/a.tar.gz", &cn),
            "https://npmmirror.com/mirrors/node/v22.14.0/a.tar.gz"
        );
        let custom = MirrorConfig {
            mode: "custom".into(),
            custom_base_url: "https://gh.example.com".into(),
            use_system_proxy: true,
        };
        assert_eq!(
            rewrite_mirror_url("https://github.com/caddyserver/caddy/v1.tar.gz", &custom),
            "https://gh.example.com/https://github.com/caddyserver/caddy/v1.tar.gz"
        );
    }
}
