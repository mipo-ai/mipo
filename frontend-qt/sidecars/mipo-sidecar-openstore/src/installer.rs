//! Streaming release asset downloader with mirror rewriting, SHA-256 verification,
//! Zip-Slip extraction guard, and safe OS-native installer launch.

use crate::state::{MirrorConfig, StorePaths};
use flate2::read::GzDecoder;
use mipo_sidecar_rpc::{RpcContext, hide_console_window, proxy_detect};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;
use tar::Archive;
use zip::ZipArchive;

#[derive(Debug, Clone)]
pub struct DownloadInstallResult {
    pub file_path: String,
    pub install_path: String,
    pub sha256: String,
    pub verified_against_expected: bool,
    pub launched: bool,
    pub note: String,
}

pub fn rewrite_download_url(raw_url: &str, mirror: &MirrorConfig) -> String {
    let url = raw_url.trim();
    let custom = mirror.custom_prefix.trim().trim_end_matches('/');
    if mirror.mode == "custom" && !custom.is_empty() && url.starts_with("https://github.com/") {
        return format!("{custom}/{url}");
    }
    if mirror.mode == "cn" && url.starts_with("https://github.com/") {
        return format!("https://ghfast.top/{url}");
    }
    url.to_string()
}

pub fn download_and_install_asset(
    ctx: &RpcContext,
    paths: &StorePaths,
    repo_slug: &str,
    version: &str,
    asset_name: &str,
    download_url: &str,
    expected_sha256: &str,
    mirror: &MirrorConfig,
    auto_launch: bool,
) -> Result<DownloadInstallResult, String> {
    if !(download_url.starts_with("https://") || download_url.starts_with("http://")) {
        return Err("Only http:// or https:// download URLs are permitted".into());
    }
    let clean_name = Path::new(asset_name)
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty() && !n.contains(".."))
        .ok_or_else(|| "Invalid asset filename".to_string())?;

    let safe_slug = repo_slug.replace('/', "_");
    let safe_ver = version
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' })
        .collect::<String>();
    let target_dir = paths.downloads_dir.join(&safe_slug).join(&safe_ver);
    fs::create_dir_all(&target_dir).map_err(|e| e.to_string())?;
    let target_file = target_dir.join(clean_name);

    let eff_url = rewrite_download_url(download_url, mirror);
    let task_id = format!("openstore-{safe_slug}");
    ctx.notify(
        "task.progress",
        json!({ "taskId": task_id, "percent": 3, "message": format!("Downloading {clean_name}...") }),
    );

    let tmp_dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let tmp_file = tmp_dir.path().join(clean_name);
    let actual_sha = match download_stream_sha256(
        ctx,
        &task_id,
        clean_name,
        &eff_url,
        &tmp_file,
        mirror.use_system_proxy,
    ) {
        Ok(sha) => sha,
        Err(mirror_err) if eff_url != download_url.trim() => {
            ctx.notify(
                "task.progress",
                json!({
                    "taskId": task_id,
                    "percent": 4,
                    "message": format!("Mirror failed ({mirror_err}); falling back to direct source...")
                }),
            );
            download_stream_sha256(
                ctx,
                &task_id,
                clean_name,
                download_url.trim(),
                &tmp_file,
                mirror.use_system_proxy,
            )?
        }
        Err(err) => return Err(err),
    };

    let exp = expected_sha256.trim().to_ascii_lowercase();
    let verified = !exp.is_empty();
    if verified && actual_sha != exp {
        return Err(format!(
            "SHA-256 verification failed for {clean_name}: expected {exp}, got {actual_sha}"
        ));
    }

    fs::copy(&tmp_file, &target_file).map_err(|e| e.to_string())?;
    let lower = clean_name.to_ascii_lowercase();
    let mut install_path = target_file.to_string_lossy().into_owned();
    let mut launched = false;
    let mut note = String::from("Downloaded & checksum computed");

    // Extract portable archives safely or mark executable / hand off native installer
    if lower.ends_with(".zip") {
        let extract_dir = paths.apps_dir.join(&safe_slug).join(&safe_ver);
        if extract_dir.exists() {
            let _ = fs::remove_dir_all(&extract_dir);
        }
        fs::create_dir_all(&extract_dir).map_err(|e| e.to_string())?;
        extract_zip_safe(&target_file, &extract_dir)?;
        let launch_target = find_launchable_artifact(&extract_dir, 3).unwrap_or_else(|| extract_dir.clone());
        install_path = launch_target.to_string_lossy().into_owned();
        note = format!("Extracted portable ZIP package safely ({})", launch_target.file_name().and_then(|n| n.to_str()).unwrap_or("folder"));
        if auto_launch {
            let _ = launch_path(&launch_target);
            launched = true;
        }
    } else if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
        let extract_dir = paths.apps_dir.join(&safe_slug).join(&safe_ver);
        if extract_dir.exists() {
            let _ = fs::remove_dir_all(&extract_dir);
        }
        fs::create_dir_all(&extract_dir).map_err(|e| e.to_string())?;
        extract_tar_gz_safe(&target_file, &extract_dir)?;
        let launch_target = find_launchable_artifact(&extract_dir, 3).unwrap_or_else(|| extract_dir.clone());
        install_path = launch_target.to_string_lossy().into_owned();
        note = format!("Extracted portable tar.gz package safely ({})", launch_target.file_name().and_then(|n| n.to_str()).unwrap_or("folder"));
        if auto_launch {
            let _ = launch_path(&launch_target);
            launched = true;
        }
    } else if lower.ends_with(".appimage") {
        set_exec(&target_file);
        note = String::from("AppImage downloaded and marked executable");
        if auto_launch {
            let _ = launch_path(&target_file);
            launched = true;
        }
    } else if lower.ends_with(".apk") {
        note = String::from("APK downloaded — open MIPO Device Studio (mipo.emulator) to install onto Android");
    } else if auto_launch {
        if launch_path(&target_file).is_ok() {
            launched = true;
            note = String::from("Installer opened");
        }
    }

    ctx.notify(
        "task.progress",
        json!({ "taskId": task_id, "percent": 100, "message": format!("Completed {clean_name}") }),
    );

    Ok(DownloadInstallResult {
        file_path: target_file.to_string_lossy().into_owned(),
        install_path,
        sha256: actual_sha,
        verified_against_expected: verified,
        launched,
        note,
    })
}

fn download_stream_sha256(
    ctx: &RpcContext,
    task_id: &str,
    label: &str,
    url: &str,
    dst: &Path,
    use_proxy: bool,
) -> Result<String, String> {
    let is_loopback = url.starts_with("http://127.0.0.1")
        || url.starts_with("http://localhost")
        || url.starts_with("http://[::1]");
    let mut b = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(300))
        .user_agent("MIPO-OpenStore/1.0");
    if is_loopback {
        b = b.no_proxy();
    } else if use_proxy {
        let st = proxy_detect::detect_local_proxy_status("127.0.0.1", 7897);
        if let Some(proxy_url) = st.get("httpProxy").and_then(|v| v.as_str())
            && !proxy_url.is_empty()
            && let Ok(p) = reqwest::Proxy::all(proxy_url)
        {
            b = b.proxy(p);
        }
    }
    let client = b.build().map_err(|e| e.to_string())?;
    let mut resp = client.get(url).send().map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("Download failed HTTP {}", resp.status()));
    }
    let total = resp.content_length().unwrap_or(0);
    let mut out = File::create(dst).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 32 * 1024];
    let mut got: u64 = 0;
    let mut last_pct: u64 = 3;
    loop {
        let n = resp.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        hasher.update(&buf[..n]);
        got += n as u64;
        if total > 0 {
            let pct = 5 + (got * 85) / total;
            if pct >= last_pct + 5 {
                last_pct = pct;
                ctx.notify(
                    "task.progress",
                    json!({ "taskId": task_id, "percent": pct, "message": format!("Downloading {label} ({pct}%)") }),
                );
            }
        }
    }
    out.flush().map_err(|e| e.to_string())?;
    Ok(format!("{:x}", hasher.finalize()))
}

fn validate_rel(rel: &Path) -> Result<PathBuf, String> {
    let mut cleaned = PathBuf::new();
    for comp in rel.components() {
        match comp {
            Component::Normal(p) => cleaned.push(p),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!("Blocked archive traversal entry: {}", rel.display()));
            }
        }
    }
    if cleaned.as_os_str().is_empty() {
        return Err("Empty archive entry".into());
    }
    Ok(cleaned)
}

pub fn extract_zip_safe(archive_path: &Path, dest: &Path) -> Result<(), String> {
    let canon_dest = fs::canonicalize(dest).map_err(|e| e.to_string())?;
    let f = File::open(archive_path).map_err(|e| e.to_string())?;
    let mut archive = ZipArchive::new(f).map_err(|e| e.to_string())?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = entry.enclosed_name() else {
            return Err(format!("Blocked unsafe archive entry: {}", entry.name()));
        };
        let safe = validate_rel(&rel)?;
        let out_path = canon_dest.join(&safe);
        if !out_path.starts_with(&canon_dest) {
            return Err("Archive entry escaped target directory".into());
        }
        if entry.is_dir() {
            fs::create_dir_all(&out_path).map_err(|e| e.to_string())?;
        } else {
            if let Some(p) = out_path.parent() {
                fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            let mut out = File::create(&out_path).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
            if let Some(m) = entry.unix_mode()
                && (m & 0o111) != 0
            {
                set_exec(&out_path);
            }
        }
    }
    Ok(())
}

pub fn extract_tar_gz_safe(archive_path: &Path, dest: &Path) -> Result<(), String> {
    let canon_dest = fs::canonicalize(dest).map_err(|e| e.to_string())?;
    let f = File::open(archive_path).map_err(|e| e.to_string())?;
    let dec = GzDecoder::new(f);
    let mut archive = Archive::new(dec);
    for entry_res in archive.entries().map_err(|e| e.to_string())? {
        let mut entry = entry_res.map_err(|e| e.to_string())?;
        let rel = entry.path().map_err(|e| e.to_string())?.into_owned();
        let safe = validate_rel(&rel)?;
        let out_path = canon_dest.join(&safe);
        if !out_path.starts_with(&canon_dest) {
            return Err("Archive entry escaped target directory".into());
        }
        let etype = entry.header().entry_type();
        if etype.is_dir() {
            fs::create_dir_all(&out_path).map_err(|e| e.to_string())?;
        } else if etype.is_file() {
            if let Some(p) = out_path.parent() {
                fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            entry.unpack(&out_path).map_err(|e| e.to_string())?;
            if let Ok(m) = entry.header().mode()
                && (m & 0o111) != 0
            {
                set_exec(&out_path);
            }
        }
    }
    Ok(())
}

fn set_exec(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o755));
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}

pub fn find_launchable_artifact(dir: &Path, max_depth: usize) -> Option<PathBuf> {
    let mut queue: Vec<(PathBuf, usize)> = vec![(dir.to_path_buf(), 0)];
    let mut app_bundle: Option<PathBuf> = None;
    let mut exe_candidate: Option<PathBuf> = None;
    let mut bin_candidate: Option<PathBuf> = None;

    while let Some((cur, depth)) = queue.pop() {
        let Ok(entries) = fs::read_dir(&cur) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            let name = p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            if name.starts_with('.') || name == "__macosx" {
                continue;
            }
            if p.is_dir() {
                if name.ends_with(".app") {
                    if app_bundle.is_none() {
                        app_bundle = Some(p);
                    }
                    continue;
                }
                if depth < max_depth {
                    queue.push((p, depth + 1));
                }
            } else if p.is_file() {
                if name.ends_with(".exe") && !name.contains("unins") {
                    if exe_candidate.is_none() {
                        exe_candidate = Some(p);
                    }
                } else if name.ends_with(".appimage") {
                    set_exec(&p);
                    if bin_candidate.is_none() {
                        bin_candidate = Some(p);
                    }
                } else if bin_candidate.is_none() && !name.contains('.') {
                    bin_candidate = Some(p);
                }
            }
        }
    }

    if cfg!(target_os = "macos") {
        app_bundle.or(bin_candidate).or(exe_candidate)
    } else if cfg!(target_os = "windows") {
        exe_candidate.or(app_bundle).or(bin_candidate)
    } else {
        bin_candidate.or(app_bundle).or(exe_candidate)
    }
}

pub fn launch_path(target: &Path) -> Result<(), String> {
    if !target.exists() {
        return Err(format!("Path does not exist: {}", target.display()));
    }
    #[cfg(target_os = "macos")]
    {
        let mut cmd = Command::new("open");
        hide_console_window(&mut cmd);
        cmd.arg(target)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(target_os = "windows")]
    {
        let mut cmd = Command::new("explorer");
        hide_console_window(&mut cmd);
        cmd.arg(target)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        let mut cmd = Command::new("xdg-open");
        hide_console_window(&mut cmd);
        cmd.arg(target)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    #[test]
    fn zip_slip_rejected_and_mirror_rewrite_works() {
        let tmp = tempfile::tempdir().unwrap();
        let zp = tmp.path().join("bad.zip");
        {
            let f = File::create(&zp).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            zw.start_file("../../bad.txt", SimpleFileOptions::default()).unwrap();
            zw.write_all(b"evil").unwrap();
            zw.finish().unwrap();
        }
        let out = tmp.path().join("out");
        fs::create_dir_all(&out).unwrap();
        assert!(extract_zip_safe(&zp, &out).is_err());

        let cn = MirrorConfig { mode: "cn".into(), custom_prefix: String::new(), use_system_proxy: true };
        assert_eq!(
            rewrite_download_url("https://github.com/a/b/releases/download/v1/x.dmg", &cn),
            "https://ghfast.top/https://github.com/a/b/releases/download/v1/x.dmg"
        );
    }

    #[test]
    fn local_http_download_verifies_sha256_and_blocks_mismatch() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let payload = b"hello-openstore-asset";
        let expected_sha = {
            let mut h = Sha256::new();
            h.update(payload);
            format!("{:x}", h.finalize())
        };
        let handle = std::thread::spawn(move || {
            for _ in 0..2 {
                if let Ok((mut stream, _)) = listener.accept() {
                    let mut buf = [0u8; 512];
                    let _ = stream.read(&mut buf);
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        payload.len()
                    );
                    let _ = stream.write_all(hdr.as_bytes());
                    let _ = stream.write_all(payload);
                }
            }
        });

        let tmp = tempfile::tempdir().unwrap();
        let paths = StorePaths::from_root(tmp.path().to_path_buf());
        let ctx = RpcContext::new(Box::new(std::io::sink()));
        let url = format!("http://{addr}/app-mac.dmg");

        let ok = download_and_install_asset(
            &ctx,
            &paths,
            "org/app",
            "v1.0.0",
            "app-mac.dmg",
            &url,
            &expected_sha,
            &MirrorConfig::default(),
            false,
        )
        .unwrap();
        assert_eq!(ok.sha256, expected_sha);
        assert!(ok.verified_against_expected);

        let bad = download_and_install_asset(
            &ctx,
            &paths,
            "org/app",
            "v1.0.0",
            "app-mac.dmg",
            &url,
            &"0".repeat(64),
            &MirrorConfig::default(),
            false,
        );
        assert!(bad.is_err());
        let _ = handle.join();

        let extract_probe = tempfile::tempdir().unwrap();
        let nested_app = extract_probe.path().join("pkg/CoolTool.app");
        fs::create_dir_all(&nested_app).unwrap();
        let exe_f = extract_probe.path().join("pkg/Tool.exe");
        fs::write(&exe_f, b"").unwrap();
        let picked = find_launchable_artifact(extract_probe.path(), 3).unwrap();
        if cfg!(target_os = "macos") {
            assert_eq!(picked, nested_app);
        } else if cfg!(target_os = "windows") {
            assert_eq!(picked, exe_f);
        }
    }
}
