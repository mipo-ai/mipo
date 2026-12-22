//! Local-First Dev Summary & Branch Radar engine (`dev_radar.rs`).
//!
//! Solves two daily multi-requirement engineering pain points directly inside `mipo-ai-host`:
//! 1. **Branch Radar & Anti-Forgetfulness**: Scans all managed local Git repositories,
//!    maps requirement titles/MIPO tasks <-> Git branches <-> Worktrees, compares every
//!    branch against 1-3 target baselines (e.g. `test`, `main`, `dev`) using `rev-list`
//!    and `git cherry` (squash/rebase aware), runs non-destructive `git merge-tree`
//!    conflict previews, and provides safe `--no-ff` / `--squash` merge with auto-abort
//!    and one-click Undo.
//! 2. **Work Summary ("What did I write?")**: Aggregates Git commits & line stats across
//!    ALL branches (never missing unmerged work) together with local MIPO tasks & memories
//!    into ready-to-paste Markdown reports (Daily/Weekly, Merge Checklist, Changelog).
//!
//! 100% local, zero outbound network calls, zero extra crates, and Windows console-popup free.

use crate::error::HostError;
use crate::sync::local_mcp::{list_local_entities, save_universal_entity};
use crate::vault::SharedVault;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const ENTITY_DEV_REPO: &str = "dev_repo";
const ENTITY_DEV_BRANCH_BINDING: &str = "dev_branch_binding";
const STALE_UNMERGED_DAYS: i64 = 3;
const MAX_DIFF_PREVIEW_BYTES: usize = 160 * 1024;
const FIELD_SEP: char = '\x1f';
const GIT_FMT_SEP: &str = "%x1f";
const GIT_REF_FMT_SEP: &str = "%1f";

fn for_each_branch_format_arg() -> String {
    format!(
        "--format=%(refname:short){s}%(objectname:short){s}%(committerdate:unix){s}%(authorname){s}%(authoremail){s}%(subject){s}%(upstream:short){s}%(upstream:track){s}%(HEAD)",
        s = GIT_REF_FMT_SEP
    )
}

fn short_log_format_arg() -> String {
    format!("--format=%h{s}%ct{s}%an{s}%s", s = GIT_FMT_SEP)
}

fn detail_log_format_arg() -> String {
    format!("--format=%H{s}%h{s}%ct{s}%an{s}%ae{s}%s", s = GIT_FMT_SEP)
}

fn summary_log_format_arg() -> String {
    format!("--format=__MIPO_COMMIT__{s}%H{s}%h{s}%ct{s}%an{s}%ae{s}%s", s = GIT_FMT_SEP)
}

#[derive(Clone, Debug)]
struct GitOutput {
    ok: bool,
    status_code: i32,
    stdout: String,
    stderr: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WslRepoPath {
    pub distro: String,
    pub linux_path: String,
}

fn normalize_linux_subpath(raw: &str) -> String {
    let slash = raw.trim().replace('\\', "/");
    let mut parts: Vec<&str> = Vec::new();
    for seg in slash.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            parts.pop();
        } else {
            parts.push(seg);
        }
    }
    if parts.is_empty() {
        "/".to_owned()
    } else {
        format!("/{}", parts.join("/"))
    }
}

pub fn strip_win_verbatim_prefix(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() >= 8 && trimmed[..8].eq_ignore_ascii_case(r"\\?\UNC\") {
        return format!(r"\\{}", &trimmed[8..]);
    }
    if trimmed.len() >= 8 && trimmed[..8].eq_ignore_ascii_case("//?/UNC/") {
        return format!("//{}", &trimmed[8..]);
    }
    if let Some(rest) = trimmed.strip_prefix(r"\\?\") {
        return rest.to_owned();
    }
    if let Some(rest) = trimmed.strip_prefix("//?/") {
        return rest.to_owned();
    }
    trimmed.to_owned()
}

pub fn translate_wsl_mnt_drive_path(raw: &str) -> Option<String> {
    let slash = raw.trim().replace('\\', "/");
    let rest = slash.strip_prefix("/mnt/")?;
    let mut chars = rest.chars();
    let drive = chars.next()?;
    if !drive.is_ascii_alphabetic() {
        return None;
    }
    match chars.next() {
        Some('/') => {
            let sub = &rest[2..];
            Some(format!("{}:/{}", drive.to_ascii_uppercase(), sub.trim_start_matches('/')))
        }
        None => Some(format!("{}:/", drive.to_ascii_uppercase())),
        _ => None,
    }
}

fn percent_decode_utf8(raw: &str) -> String {
    if !raw.contains('%') {
        return raw.to_owned();
    }
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let h1 = (bytes[i + 1] as char).to_digit(16);
            let h2 = (bytes[i + 2] as char).to_digit(16);
            if let (Some(d1), Some(d2)) = (h1, h2) {
                out.push(((d1 << 4) | d2) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn parse_wsl_repo_path(raw: &str) -> Option<WslRepoPath> {
    let stripped = strip_win_verbatim_prefix(raw);
    let mut slash = stripped.trim().replace('\\', "/");
    if slash.is_empty() {
        return None;
    }
    if slash.len() >= 5 && slash[..5].eq_ignore_ascii_case("file:") {
        let decoded = percent_decode_utf8(&slash[5..]);
        let after_slashes = decoded.trim_start_matches('/');
        let after_low = after_slashes.to_ascii_lowercase();
        if after_low.starts_with("wsl.localhost/")
            || after_low.starts_with("wsl$/")
            || after_low.starts_with("wsl/")
        {
            slash = format!("//{after_slashes}");
        }
    } else if slash.contains('%') {
        slash = percent_decode_utf8(&slash);
    }
    let low = slash.to_ascii_lowercase();
    let rest = if low.starts_with("//wsl.localhost/") {
        Some(&slash["//wsl.localhost/".len()..])
    } else if low.starts_with("wsl.localhost/") {
        Some(&slash["wsl.localhost/".len()..])
    } else if low.starts_with("//wsl$/") {
        Some(&slash["//wsl$/".len()..])
    } else if low.starts_with("wsl$/") {
        Some(&slash["wsl$/".len()..])
    } else if low.starts_with("//wsl/") {
        Some(&slash["//wsl/".len()..])
    } else if low.starts_with("wsl/") {
        Some(&slash["wsl/".len()..])
    } else if low.starts_with("wsl://") {
        Some(&slash["wsl://".len()..])
    } else if let Some(colon) = slash.find(":/") {
        let prefix = &slash[..colon];
        if prefix.len() >= 2
            && !prefix.contains('/')
            && !prefix.eq_ignore_ascii_case("http")
            && !prefix.eq_ignore_ascii_case("https")
            && !prefix.eq_ignore_ascii_case("file")
        {
            let tail = &slash[colon + 1..];
            let linux_path = normalize_linux_subpath(tail);
            return Some(WslRepoPath {
                distro: prefix.to_owned(),
                linux_path,
            });
        }
        None
    } else {
        None
    }?;

    let (distro_raw, path_raw) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    let distro = distro_raw.trim();
    if distro.is_empty() {
        return None;
    }
    let linux_path = normalize_linux_subpath(path_raw);
    Some(WslRepoPath {
        distro: distro.to_owned(),
        linux_path,
    })
}

pub fn format_wsl_unc_path(distro: &str, linux_path: &str) -> String {
    let clean_distro = distro.trim();
    let norm_linux = normalize_linux_subpath(linux_path);
    let win_suffix = if norm_linux == "/" {
        String::new()
    } else {
        norm_linux.replace('/', "\\")
    };
    let modern = format!(r"\\wsl.localhost\{clean_distro}{win_suffix}");
    #[cfg(windows)]
    {
        let modern_root = format!(r"\\wsl.localhost\{clean_distro}");
        let legacy_root = format!(r"\\wsl$\{clean_distro}");
        if !Path::new(&modern_root).exists() && Path::new(&legacy_root).exists() {
            return format!(r"\\wsl$\{clean_distro}{win_suffix}");
        }
    }
    modern
}

#[allow(dead_code)]
pub fn build_wsl_git_exec_args(wsl: &WslRepoPath, args: &[&str]) -> Vec<String> {
    let mut out = Vec::with_capacity(12 + args.len());
    out.extend([
        "-d".to_owned(),
        wsl.distro.clone(),
        "--exec".to_owned(),
        "env".to_owned(),
        "GIT_TERMINAL_PROMPT=0".to_owned(),
        "LC_ALL=C".to_owned(),
        "git".to_owned(),
        "-c".to_owned(),
        "safe.directory=*".to_owned(),
        "-c".to_owned(),
        "core.quotepath=false".to_owned(),
        "-C".to_owned(),
        wsl.linux_path.clone(),
    ]);
    for a in args {
        out.push((*a).to_owned());
    }
    out
}

#[allow(dead_code)]
fn decode_utf16le_bytes(chunk: &[u8]) -> String {
    let start = if chunk.len() >= 2 && chunk[0] == 0xFF && chunk[1] == 0xFE {
        2
    } else {
        0
    };
    let units: Vec<u16> = chunk[start..]
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    let decoded = String::from_utf16_lossy(&units);
    decoded
        .strip_prefix('\u{FEFF}')
        .unwrap_or(&decoded)
        .replace('\0', "")
}

#[allow(dead_code)]
fn looks_like_utf16le_segment(chunk: &[u8]) -> bool {
    if chunk.len() < 2 {
        return false;
    }
    let has_odd_nul = chunk.chunks_exact(2).any(|c| c[1] == 0x00 && c[0] != 0x00);
    has_odd_nul || (chunk.len() >= 2 && chunk[0] == 0xFF && chunk[1] == 0xFE)
}

#[allow(dead_code)]
pub fn decode_wsl_mixed_output(raw: &[u8]) -> String {
    if raw.is_empty() {
        return String::new();
    }
    let bytes = if raw.len() >= 2 && raw[0] == 0xFF && raw[1] == 0xFE {
        &raw[2..]
    } else if raw.len() >= 3 && raw[0] == 0xEF && raw[1] == 0xBB && raw[2] == 0xBF {
        &raw[3..]
    } else {
        raw
    };
    if !bytes.contains(&0) {
        return String::from_utf8_lossy(bytes)
            .trim_start_matches('\u{FEFF}')
            .to_owned();
    }
    let mut out = String::new();
    let mut pos = 0usize;
    while pos < bytes.len() {
        let rest = &bytes[pos..];
        let mut split_at: Option<usize> = None;
        let mut i = 0usize;
        while i + 1 < rest.len() {
            if rest[i] == b'\n' && rest[i + 1] == 0x00 {
                let candidate = &rest[..i + 2];
                if looks_like_utf16le_segment(candidate) {
                    split_at = Some(i + 2);
                }
                break;
            }
            i += 2;
        }
        if let Some(end) = split_at {
            out.push_str(&decode_utf16le_bytes(&rest[..end]));
            pos += end;
        } else {
            if rest.contains(&0) {
                out.push_str(&decode_utf16le_bytes(rest));
            } else {
                out.push_str(&String::from_utf8_lossy(rest));
            }
            break;
        }
    }
    out.strip_prefix('\u{FEFF}')
        .unwrap_or(&out)
        .replace('\0', "")
}

#[allow(dead_code)]
pub fn clean_wsl_stderr(raw: &[u8]) -> String {
    let decoded = decode_wsl_mixed_output(raw);
    let mut kept = Vec::new();
    for line in decoded.lines() {
        let trimmed = line.trim();
        let low = trimmed.to_ascii_lowercase();
        let is_wsl_proxy_advisory = low.starts_with("wsl:")
            && low.contains("localhost")
            && (low.contains("proxy")
                || trimmed.contains("代理")
                || low.contains("nat")
                || low.contains("mirror")
                || trimmed.contains("镜像"));
        if is_wsl_proxy_advisory {
            continue;
        }
        if !trimmed.is_empty() {
            kept.push(trimmed.to_owned());
        }
    }
    kept.join("\n")
}

pub fn parse_wsl_list_output(raw: &[u8]) -> Vec<String> {
    if raw.is_empty() {
        return Vec::new();
    }
    let decoded = decode_wsl_mixed_output(raw);
    let clean = decoded.strip_prefix('\u{FEFF}').unwrap_or(&decoded);
    let mut distros = Vec::new();
    for line in clean.split(['\r', '\n']) {
        let name = line.trim();
        let low = name.to_ascii_lowercase();
        if name.is_empty() || low == "docker-desktop" || low == "docker-desktop-data" {
            continue;
        }
        if !distros.iter().any(|d: &String| d == name) {
            distros.push(name.to_owned());
        }
    }
    distros
}

#[cfg(windows)]
fn list_installed_wsl_distros() -> Vec<String> {
    let mut cmd = Command::new("wsl.exe");
    cmd.args(["-l", "-q"]);
    crate::platform_util::hide_console_window(&mut cmd);
    let Ok(out) = cmd.output() else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    parse_wsl_list_output(&out.stdout)
}

#[cfg(windows)]
fn resolve_linux_path_in_wsl_distros(linux_path: &str, preferred_distro: Option<&str>) -> Option<WslRepoPath> {
    let norm = normalize_linux_subpath(linux_path);
    let mut candidates = Vec::new();
    if let Some(pref) = preferred_distro.map(str::trim).filter(|s| !s.is_empty()) {
        candidates.push(pref.to_owned());
    }
    for d in list_installed_wsl_distros() {
        if !candidates.iter().any(|x| x.eq_ignore_ascii_case(&d)) {
            candidates.push(d);
        }
    }
    for distro in candidates {
        let mut cmd = Command::new("wsl.exe");
        cmd.args(["-d", &distro, "--exec", "test", "-d", &norm]);
        crate::platform_util::hide_console_window(&mut cmd);
        if let Ok(out) = cmd.output()
            && out.status.success()
        {
            return Some(WslRepoPath {
                distro,
                linux_path: norm,
            });
        }
    }
    None
}

fn extract_repo_name(repo_path_str: &str) -> String {
    if let Some(wsl) = parse_wsl_repo_path(repo_path_str) {
        if let Some(last) = wsl.linux_path.rsplit('/').find(|s| !s.is_empty()) {
            return last.to_owned();
        }
        return wsl.distro;
    }
    let clean = strip_win_verbatim_prefix(repo_path_str);
    clean
        .replace('\\', "/")
        .trim_end_matches('/')
        .rsplit('/')
        .find(|s| !s.is_empty())
        .unwrap_or("repo")
        .to_owned()
}

fn run_git(dir: &Path, args: &[&str]) -> GitOutput {
    let _dir_str = dir.to_string_lossy();
    #[cfg(windows)]
    if let Some(wsl) = parse_wsl_repo_path(&_dir_str) {
        let mut cmd = Command::new("wsl.exe");
        let wsl_args = build_wsl_git_exec_args(&wsl, args);
        cmd.args(&wsl_args);
        crate::platform_util::hide_console_window(&mut cmd);
        if let Ok(out) = cmd.output() {
            let code = out.status.code().unwrap_or(-1);
            let stdout = decode_wsl_mixed_output(&out.stdout);
            let stderr = clean_wsl_stderr(&out.stderr);
            let stderr_low = stderr.to_ascii_lowercase();
            let wsl_or_git_missing = code == 127
                || stderr_low.contains("there is no distribution")
                || stderr_low.contains("wsl/service")
                || stderr_low.contains("is not recognized")
                || stderr_low.contains("command not found")
                || stderr_low.contains("git: not found");
            if out.status.success() || !wsl_or_git_missing {
                return GitOutput {
                    ok: out.status.success(),
                    status_code: code,
                    stdout,
                    stderr,
                };
            }
        }
    }

    let mut cmd = Command::new("git");
    cmd.arg("-c").arg("safe.directory=*");
    cmd.arg("-C").arg(dir).arg("-c").arg("core.quotepath=false").args(args);
    cmd.env("GIT_TERMINAL_PROMPT", "0");
    cmd.env("LC_ALL", "C");
    crate::platform_util::hide_console_window(&mut cmd);
    match cmd.output() {
        Ok(out) => GitOutput {
            ok: out.status.success(),
            status_code: out.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        },
        Err(e) => GitOutput {
            ok: false,
            status_code: -1,
            stdout: String::new(),
            stderr: format!("无法执行 git: {e}"),
        },
    }
}

fn ensure_vault_ready(vault: &SharedVault) {
    if !crate::sync::local_mcp::is_local_memory_ready(vault) {
        let _ = vault.unlock();
    }
}

fn normalize_repo_path_key(raw: &str) -> String {
    if let Some(wsl) = parse_wsl_repo_path(raw) {
        return format!(
            "//wsl.localhost/{}{}",
            wsl.distro.to_ascii_lowercase(),
            wsl.linux_path.to_ascii_lowercase()
        );
    }
    let clean = strip_win_verbatim_prefix(raw);
    #[cfg(windows)]
    let effective = translate_wsl_mnt_drive_path(&clean).unwrap_or(clean);
    #[cfg(not(windows))]
    let effective = clean;

    let p = Path::new(effective.trim());
    let resolved = fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let resolved_clean = strip_win_verbatim_prefix(&resolved.to_string_lossy());
    if let Some(wsl) = parse_wsl_repo_path(&resolved_clean) {
        return format!(
            "//wsl.localhost/{}{}",
            wsl.distro.to_ascii_lowercase(),
            wsl.linux_path.to_ascii_lowercase()
        );
    }
    let mut s = resolved_clean.replace('\\', "/");
    while s.len() > 1 && s.ends_with('/') {
        s.pop();
    }
    #[cfg(any(windows, target_os = "macos"))]
    {
        s = s.to_ascii_lowercase();
    }
    s
}

fn stable_hash_id(prefix: &str, key: &str) -> String {
    let mut h = Sha256::new();
    h.update(key.as_bytes());
    let digest = h.finalize();
    let mut hex = String::with_capacity(16);
    for b in digest.iter().take(8) {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    format!("{prefix}_{hex}")
}

pub fn repo_id_for_path(repo_root: &str) -> String {
    stable_hash_id("repo", &normalize_repo_path_key(repo_root))
}

fn binding_id_for(repo_root: &str, branch: &str) -> String {
    let key = format!("{}::{}", normalize_repo_path_key(repo_root), branch.trim());
    stable_hash_id("bind", &key)
}

pub fn resolve_git_repo_root(dir_str: &str) -> Option<PathBuf> {
    let trimmed = dir_str.trim();
    if trimmed.is_empty() {
        return None;
    }

    let explicit_wsl = parse_wsl_repo_path(trimmed);
    #[cfg(windows)]
    let wsl_info = explicit_wsl.or_else(|| {
        if trimmed.starts_with('/')
            && !trimmed.starts_with("//")
            && translate_wsl_mnt_drive_path(trimmed).is_none()
        {
            resolve_linux_path_in_wsl_distros(trimmed, None)
        } else {
            None
        }
    });
    #[cfg(not(windows))]
    let wsl_info = explicit_wsl;

    if let Some(wsl) = wsl_info {
        let effective_linux = if wsl.linux_path == "/.git" {
            "/"
        } else {
            wsl.linux_path.strip_suffix("/.git").unwrap_or(&wsl.linux_path)
        };
        let unc = format_wsl_unc_path(&wsl.distro, effective_linux);
        let res = run_git(Path::new(&unc), &["rev-parse", "--show-toplevel"]);
        if !res.ok {
            return None;
        }
        let top = res.stdout.trim();
        if top.is_empty() {
            return None;
        }
        if let Some(top_wsl) = parse_wsl_repo_path(top) {
            return Some(PathBuf::from(format_wsl_unc_path(
                &top_wsl.distro,
                &top_wsl.linux_path,
            )));
        }
        if top.starts_with('/') && !top.starts_with("//") {
            return Some(PathBuf::from(format_wsl_unc_path(&wsl.distro, top)));
        }
        return Some(PathBuf::from(strip_win_verbatim_prefix(top)));
    }

    let clean_raw = strip_win_verbatim_prefix(trimmed);
    #[cfg(windows)]
    let effective = translate_wsl_mnt_drive_path(&clean_raw).unwrap_or(clean_raw);
    #[cfg(not(windows))]
    let effective = clean_raw;

    let p = Path::new(effective.trim());
    if !p.exists() {
        return None;
    }
    let mut check_dir = if p.is_file() { p.parent()? } else { p };
    if check_dir
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case(".git"))
        && let Some(parent) = check_dir.parent()
    {
        check_dir = parent;
    }
    let res = run_git(check_dir, &["rev-parse", "--show-toplevel"]);
    if !res.ok {
        return None;
    }
    let root = res.stdout.trim();
    if root.is_empty() {
        return None;
    }
    let root_path = PathBuf::from(strip_win_verbatim_prefix(root));
    let canon = fs::canonicalize(&root_path).unwrap_or(root_path);
    Some(PathBuf::from(strip_win_verbatim_prefix(&canon.to_string_lossy())))
}

fn current_branch_name(dir: &Path) -> String {
    let sym = run_git(dir, &["symbolic-ref", "--short", "HEAD"]);
    if sym.ok && !sym.stdout.trim().is_empty() {
        return sym.stdout.trim().to_owned();
    }
    let rev = run_git(dir, &["rev-parse", "--short", "HEAD"]);
    if rev.ok && !rev.stdout.trim().is_empty() {
        return format!("detached@{}", rev.stdout.trim());
    }
    "HEAD".to_owned()
}

fn list_local_branch_names(repo_root: &Path) -> Vec<String> {
    let res = run_git(repo_root, &["for-each-ref", "refs/heads", "--format=%(refname:short)"]);
    if !res.ok {
        return Vec::new();
    }
    res.stdout
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

fn detect_default_targets(repo_root: &Path, existing_branches: &[String]) -> Vec<String> {
    let set: HashSet<&str> = existing_branches.iter().map(String::as_str).collect();
    let mut picked = Vec::new();
    for candidate in ["main", "master", "test", "dev", "develop", "release"] {
        if set.contains(candidate) {
            picked.push(candidate.to_owned());
            if picked.len() >= 2 {
                break;
            }
        }
    }
    if picked.is_empty() {
        let cur = current_branch_name(repo_root);
        if !cur.starts_with("detached@") && !cur.is_empty() {
            picked.push(cur);
        } else if let Some(first) = existing_branches.first() {
            picked.push(first.clone());
        }
    }
    picked
}

fn sanitize_target_branches(raw: Option<&Value>, repo_root: &Path, existing: &[String]) -> Vec<String> {
    let existing_set: HashSet<&str> = existing.iter().map(String::as_str).collect();
    let mut out = Vec::new();
    if let Some(arr) = raw.and_then(Value::as_array) {
        for item in arr {
            if let Some(s) = item.as_str().map(str::trim).filter(|s| !s.is_empty())
                && (existing_set.is_empty() || existing_set.contains(s))
                && !out.iter().any(|x| x == s)
            {
                out.push(s.to_owned());
                if out.len() >= 3 {
                    break;
                }
            }
        }
    }
    if out.is_empty() {
        detect_default_targets(repo_root, existing)
    } else {
        out
    }
}

fn parse_worktrees_by_branch(repo_root: &Path) -> HashMap<String, (String, bool, usize)> {
    let repo_wsl = parse_wsl_repo_path(&repo_root.to_string_lossy());
    let res = run_git(repo_root, &["worktree", "list", "--porcelain"]);
    let mut map = HashMap::new();
    if !res.ok {
        return map;
    }
    let mut blocks: Vec<Vec<&str>> = Vec::new();
    let mut cur: Vec<&str> = Vec::new();
    for line in res.stdout.lines() {
        if line.trim().is_empty() {
            if !cur.is_empty() {
                blocks.push(cur);
                cur = Vec::new();
            }
        } else {
            cur.push(line);
        }
    }
    if !cur.is_empty() {
        blocks.push(cur);
    }

    for (idx, blk) in blocks.iter().enumerate() {
        let mut wt_path = String::new();
        let mut branch = String::new();
        let mut bare = false;
        for line in blk {
            if let Some(p) = line.strip_prefix("worktree ") {
                wt_path = p.trim().to_owned();
            } else if let Some(b) = line.strip_prefix("branch ") {
                let raw_b = b.trim();
                branch = raw_b.strip_prefix("refs/heads/").unwrap_or(raw_b).to_owned();
            } else if *line == "bare" {
                bare = true;
            }
        }
        if wt_path.is_empty() || branch.is_empty() {
            continue;
        }
        if let Some(ref wsl) = repo_wsl {
            if let Some(parsed_wt) = parse_wsl_repo_path(&wt_path) {
                wt_path = format_wsl_unc_path(&parsed_wt.distro, &parsed_wt.linux_path);
            } else if wt_path.starts_with('/') && !wt_path.starts_with("//") {
                wt_path = format_wsl_unc_path(&wsl.distro, &wt_path);
            }
        }
        let dirty_count = if !bare && (repo_wsl.is_some() || Path::new(&wt_path).is_dir()) {
            let st = run_git(Path::new(&wt_path), &["status", "--porcelain=v1"]);
            if st.ok {
                st.stdout.lines().filter(|l| !l.trim().is_empty()).count()
            } else {
                0
            }
        } else {
            0
        };
        map.insert(branch, (wt_path, idx == 0, dirty_count));
    }
    map
}

fn load_git_branch_descriptions(repo_root: &Path) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let res = run_git(repo_root, &["config", "--get-regexp", "^branch\\..*\\.description$"]);
    if !res.ok {
        return map;
    }
    for line in res.stdout.lines() {
        if let Some((key, val)) = line.split_once(' ')
            && let Some(rest) = key.strip_prefix("branch.")
            && let Some(branch) = rest.strip_suffix(".description")
        {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                map.insert(branch.to_owned(), trimmed.to_owned());
            }
        }
    }
    map
}

fn parse_numstat_totals(raw: &str) -> (usize, u64, u64, Vec<Value>) {
    let mut files = Vec::new();
    let mut total_add = 0u64;
    let mut total_del = 0u64;
    for line in raw.lines() {
        let mut parts = line.splitn(3, '\t');
        let (Some(a), Some(d), Some(path)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let path_trim = path.trim();
        if path_trim.is_empty() {
            continue;
        }
        let add = a.trim().parse::<u64>().unwrap_or(0);
        let del = d.trim().parse::<u64>().unwrap_or(0);
        total_add = total_add.saturating_add(add);
        total_del = total_del.saturating_add(del);
        files.push(json!({
            "path": path_trim,
            "additions": add,
            "deletions": del,
        }));
    }
    (files.len(), total_add, total_del, files)
}

fn preview_merge_conflict(repo_root: &Path, target: &str, branch: &str) -> (String, Vec<String>) {
    let res = run_git(repo_root, &["merge-tree", "--write-tree", target, branch]);
    if res.ok {
        return ("clean".to_owned(), Vec::new());
    }
    let stderr_low = res.stderr.to_ascii_lowercase();
    if stderr_low.contains("unknown option")
        || stderr_low.contains("usage: git merge-tree")
        || stderr_low.contains("unrecognized")
    {
        return ("unsupported".to_owned(), Vec::new());
    }
    if res.status_code == 1 {
        let mut files = Vec::new();
        let mut seen = HashSet::new();
        for line in res.stdout.lines() {
            if let Some(idx) = line.find("Merge conflict in ") {
                let f = line[idx + "Merge conflict in ".len()..].trim();
                if !f.is_empty() && seen.insert(f.to_owned()) {
                    files.push(f.to_owned());
                }
            } else if let Some(idx) = line.find("CONFLICT (")
                && let Some(colon) = line[idx..].find("): ")
            {
                let msg = line[idx + colon + 3..].trim();
                if !msg.is_empty() && seen.insert(msg.to_owned()) {
                    files.push(msg.to_owned());
                }
            }
        }
        return ("conflict".to_owned(), files);
    }
    ("unknown".to_owned(), Vec::new())
}

fn load_saved_repos(vault: &SharedVault) -> Vec<Value> {
    ensure_vault_ready(vault);
    let mut items = list_local_entities(vault, "local", ENTITY_DEV_REPO).unwrap_or_default();
    items.sort_by(|a, b| {
        let ta = a["updatedAt"].as_i64().unwrap_or(0);
        let tb = b["updatedAt"].as_i64().unwrap_or(0);
        tb.cmp(&ta)
    });
    items
}

fn load_saved_bindings(vault: &SharedVault, repo_key_filter: Option<&str>) -> HashMap<String, Value> {
    ensure_vault_ready(vault);
    let items = list_local_entities(vault, "local", ENTITY_DEV_BRANCH_BINDING).unwrap_or_default();
    let mut out = HashMap::new();
    for item in items {
        let rpath = item["repoPath"].as_str().unwrap_or("");
        let branch = item["branch"].as_str().unwrap_or("").trim();
        if rpath.is_empty() || branch.is_empty() {
            continue;
        }
        let rkey = normalize_repo_path_key(rpath);
        if let Some(filter) = repo_key_filter
            && rkey != filter
        {
            continue;
        }
        let key = if repo_key_filter.is_some() {
            branch.to_owned()
        } else {
            format!("{rkey}::{branch}")
        };
        out.insert(key, item);
    }
    out
}

fn load_local_tasks_map(vault: &SharedVault) -> Vec<Value> {
    ensure_vault_ready(vault);
    list_local_entities(vault, "local", "task").unwrap_or_default()
}

pub fn list_repos(vault: &SharedVault) -> Result<Value, HostError> {
    let saved = load_saved_repos(vault);
    let mut enriched = Vec::with_capacity(saved.len());
    for repo in saved {
        let path_str = repo["path"].as_str().unwrap_or("");
        let wsl_info = parse_wsl_repo_path(path_str);
        let root_opt = resolve_git_repo_root(path_str);
        let exists = Path::new(path_str).is_dir() || (wsl_info.is_some() && root_opt.is_some());
        let (valid_git, cur_branch, all_branches) = if let Some(root) = root_opt {
            let branches = list_local_branch_names(&root);
            (true, current_branch_name(&root), branches)
        } else {
            (false, String::new(), Vec::new())
        };
        let target_branches = if valid_git {
            sanitize_target_branches(
                repo.get("targetBranches"),
                Path::new(path_str),
                &all_branches,
            )
        } else {
            repo.get("targetBranches")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(ToOwned::to_owned)
                        .collect()
                })
                .unwrap_or_default()
        };
        let (is_wsl, wsl_distro, linux_path) = match wsl_info {
            Some(ref w) => (true, w.distro.as_str(), w.linux_path.as_str()),
            None => (false, "", ""),
        };
        enriched.push(json!({
            "id": repo["id"],
            "name": repo["name"],
            "path": path_str,
            "isWsl": is_wsl,
            "wslDistro": wsl_distro,
            "linuxPath": linux_path,
            "exists": exists,
            "validGit": valid_git,
            "currentBranch": cur_branch,
            "targetBranches": target_branches,
            "allBranches": all_branches,
            "addedAt": repo["addedAt"],
            "updatedAt": repo["updatedAt"],
        }));
    }
    Ok(json!({
        "ok": true,
        "repos": enriched,
    }))
}

fn discover_immediate_child_repo_roots(dir_str: &str) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let mut seen_keys = HashSet::new();
    let skip_name = |name: &str| {
        name.is_empty()
            || name.starts_with('.')
            || matches!(name, "node_modules" | "target" | "dist" | "build" | "vendor")
    };

    #[cfg(windows)]
    if let Some(wsl) = parse_wsl_repo_path(dir_str) {
        let mut cmd = Command::new("wsl.exe");
        cmd.args([
            "-d",
            &wsl.distro,
            "--exec",
            "sh",
            "-c",
            r#"for sub in "$1"/*; do [ -e "$sub/.git" ] && printf "%s\n" "$sub"; done 2>/dev/null | head -n 60"#,
            "sh",
            &wsl.linux_path,
        ]);
        crate::platform_util::hide_console_window(&mut cmd);
        if let Ok(out) = cmd.output()
            && out.status.success()
        {
            for line in decode_wsl_mixed_output(&out.stdout).lines() {
                let child = line.trim();
                if child.is_empty() || !child.starts_with('/') {
                    continue;
                }
                let unc = format_wsl_unc_path(&wsl.distro, child);
                if let Some(root) = resolve_git_repo_root(&unc) {
                    let key = normalize_repo_path_key(&root.to_string_lossy());
                    if seen_keys.insert(key) {
                        roots.push(root);
                    }
                }
            }
        }
        if !roots.is_empty() {
            return roots;
        }
    }

    let local_dir = if let Some(wsl) = parse_wsl_repo_path(dir_str) {
        PathBuf::from(format_wsl_unc_path(&wsl.distro, &wsl.linux_path))
    } else {
        let clean = strip_win_verbatim_prefix(dir_str);
        #[cfg(windows)]
        let effective = translate_wsl_mnt_drive_path(&clean).unwrap_or(clean);
        #[cfg(not(windows))]
        let effective = clean;
        PathBuf::from(effective.trim())
    };
    if let Ok(entries) = fs::read_dir(&local_dir) {
        let mut children: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_dir()
                    && p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| !skip_name(n))
            })
            .collect();
        children.sort();
        for sub in children.into_iter().take(60) {
            if sub.join(".git").exists()
                && let Some(root) = resolve_git_repo_root(&sub.to_string_lossy())
            {
                let key = normalize_repo_path_key(&root.to_string_lossy());
                if seen_keys.insert(key) {
                    roots.push(root);
                }
            }
        }
    }
    roots
}

fn save_single_repo_root(
    vault: &SharedVault,
    root: &Path,
    params: &Value,
    allow_custom_name: bool,
) -> Result<Value, HostError> {
    let root_str = root.to_string_lossy().into_owned();
    let wsl_meta = parse_wsl_repo_path(&root_str);
    let id = repo_id_for_path(&root_str);
    let existing_branches = list_local_branch_names(root);
    let targets = sanitize_target_branches(
        params.get("targetBranches").or_else(|| params.get("target_branches")),
        root,
        &existing_branches,
    );
    let name = if allow_custom_name {
        params
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| extract_repo_name(&root_str))
    } else {
        extract_repo_name(&root_str)
    };
    let now = crate::platform_util::now_ms();
    ensure_vault_ready(vault);
    let prev = load_saved_repos(vault)
        .into_iter()
        .find(|r| r["id"].as_str() == Some(id.as_str()));
    let added_at = prev
        .as_ref()
        .and_then(|r| r["addedAt"].as_i64())
        .unwrap_or(now);

    let (is_wsl, wsl_distro, linux_path) = match wsl_meta {
        Some(ref w) => (true, w.distro.as_str(), w.linux_path.as_str()),
        None => (false, "", ""),
    };
    let record = json!({
        "id": id,
        "name": name,
        "path": root_str,
        "isWsl": is_wsl,
        "wslDistro": wsl_distro,
        "linuxPath": linux_path,
        "targetBranches": targets,
        "addedAt": added_at,
        "updatedAt": now,
    });
    save_universal_entity(vault, "local", ENTITY_DEV_REPO, &id, false, &record)
        .map_err(|e| HostError::new(e.code, e.message))?;
    Ok(record)
}

pub fn add_or_update_repo(vault: &SharedVault, params: &Value) -> Result<Value, HostError> {
    let raw_input = params
        .get("path")
        .or_else(|| params.get("repoPath"))
        .or_else(|| params.get("repo_path"))
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let wsl_distro_param = params
        .get("wslDistro")
        .or_else(|| params.get("wsl_distro"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let resolved_input = if let Some(distro) = wsl_distro_param
        && parse_wsl_repo_path(raw_input).is_none()
        && raw_input.starts_with('/')
        && !raw_input.starts_with("//")
    {
        format_wsl_unc_path(distro, raw_input)
    } else {
        raw_input.to_owned()
    };

    if let Some(root) = resolve_git_repo_root(&resolved_input) {
        let record = save_single_repo_root(vault, &root, params, true)?;
        let listed = list_repos(vault)?;
        return Ok(json!({
            "ok": true,
            "addedCount": 1,
            "repo": record,
            "repos": listed["repos"],
        }));
    }

    let child_roots = discover_immediate_child_repo_roots(&resolved_input);
    if !child_roots.is_empty() {
        let allow_custom_name = child_roots.len() == 1;
        let mut records = Vec::with_capacity(child_roots.len());
        for child_root in child_roots {
            records.push(save_single_repo_root(
                vault,
                &child_root,
                params,
                allow_custom_name,
            )?);
        }
        let listed = list_repos(vault)?;
        let first_repo = records[0].clone();
        return Ok(json!({
            "ok": true,
            "addedCount": records.len(),
            "repo": first_repo,
            "addedRepos": records,
            "repos": listed["repos"],
        }));
    }

    Err(HostError::new(
        "NOT_A_GIT_REPO",
        "所选目录及其一级子目录均未找到有效的 Git 仓库（.git）",
    ))
}

pub fn remove_repo(vault: &SharedVault, params: &Value) -> Result<Value, HostError> {
    let raw_id = params
        .get("id")
        .or_else(|| params.get("repoId"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let raw_path = params
        .get("path")
        .or_else(|| params.get("repoPath"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let id = if let Some(v) = raw_id {
        v.to_owned()
    } else if let Some(p) = raw_path {
        repo_id_for_path(p)
    } else {
        return Err(HostError::new("INVALID_INPUT", "缺少要移除的仓库 ID 或路径"));
    };
    ensure_vault_ready(vault);
    save_universal_entity(vault, "local", ENTITY_DEV_REPO, &id, true, &json!({ "id": id }))
        .map_err(|e| HostError::new(e.code, e.message))?;
    let listed = list_repos(vault)?;
    Ok(json!({
        "ok": true,
        "removedId": id,
        "repos": listed["repos"],
    }))
}

pub fn discover_repos(vault: &SharedVault, params: &Value) -> Result<Value, HostError> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(root_str) = params.get("scanDir").and_then(Value::as_str).map(str::trim)
        && !root_str.is_empty()
    {
        candidates.push(PathBuf::from(root_str));
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd);
    }
    if let Some(home) = dirs::home_dir() {
        for sub in ["project", "projects", "Projects", "workspace", "workspaces", "code", "Code", "dev", "src"] {
            let p = home.join(sub);
            if p.is_dir() {
                candidates.push(p);
            }
        }
    }
    // Also inspect any repo_path referenced in saved tasks
    for task in load_local_tasks_map(vault) {
        if let Some(rp) = task.get("repo_path").and_then(Value::as_str)
            && !rp.trim().is_empty()
        {
            candidates.push(PathBuf::from(rp));
        }
    }

    let existing_keys: HashSet<String> = load_saved_repos(vault)
        .into_iter()
        .filter_map(|r| r["path"].as_str().map(normalize_repo_path_key))
        .collect();

    let mut seen_keys = HashSet::new();
    let mut found = Vec::new();

    for cand in candidates {
        if !cand.is_dir() {
            continue;
        }
        // Check cand itself
        if cand.join(".git").exists()
            && let Some(root) = resolve_git_repo_root(&cand.to_string_lossy())
        {
            let root_str = root.to_string_lossy().into_owned();
            let key = normalize_repo_path_key(&root_str);
            if seen_keys.insert(key.clone()) {
                let branches = list_local_branch_names(&root);
                let wsl_meta = parse_wsl_repo_path(&root_str);
                found.push(json!({
                    "name": extract_repo_name(&root_str),
                    "path": root_str,
                    "isWsl": wsl_meta.is_some(),
                    "wslDistro": wsl_meta.as_ref().map(|w| w.distro.as_str()).unwrap_or(""),
                    "currentBranch": current_branch_name(&root),
                    "targetBranches": detect_default_targets(&root, &branches),
                    "alreadyManaged": existing_keys.contains(&key),
                }));
            }
        }
        // Check 1-level child directories
        if let Ok(entries) = fs::read_dir(&cand) {
            for entry in entries.flatten().take(80) {
                let p = entry.path();
                if !p.is_dir() {
                    continue;
                }
                let fname = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if fname.starts_with('.') || fname == "node_modules" || fname == "target" {
                    continue;
                }
                if p.join(".git").exists()
                    && let Some(root) = resolve_git_repo_root(&p.to_string_lossy())
                {
                    let root_str = root.to_string_lossy().into_owned();
                    let key = normalize_repo_path_key(&root_str);
                    if seen_keys.insert(key.clone()) {
                        let branches = list_local_branch_names(&root);
                        let wsl_meta = parse_wsl_repo_path(&root_str);
                        found.push(json!({
                            "name": extract_repo_name(&root_str),
                            "path": root_str,
                            "isWsl": wsl_meta.is_some(),
                            "wslDistro": wsl_meta.as_ref().map(|w| w.distro.as_str()).unwrap_or(""),
                            "currentBranch": current_branch_name(&root),
                            "targetBranches": detect_default_targets(&root, &branches),
                            "alreadyManaged": existing_keys.contains(&key),
                        }));
                    }
                }
                if found.len() >= 30 {
                    break;
                }
            }
        }
        if found.len() >= 30 {
            break;
        }
    }

    #[cfg(windows)]
    if found.len() < 30 {
        let filter_distro = params
            .get("wslDistro")
            .or_else(|| params.get("wsl_distro"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let distros = if let Some(d) = filter_distro {
            vec![d.to_owned()]
        } else {
            list_installed_wsl_distros()
        };
        for distro in distros {
            if found.len() >= 30 {
                break;
            }
            let script = r#"for base in "$HOME" "$HOME/project" "$HOME/projects" "$HOME/Projects" "$HOME/workspace" "$HOME/workspaces" "$HOME/code" "$HOME/Code" "$HOME/dev" "$HOME/src" /home/* /home/*/project /home/*/projects /home/*/Projects /home/*/workspace /home/*/workspaces /home/*/code /home/*/Code /home/*/dev /home/*/src /home/wwwroot /var/www; do [ -d "$base" ] || continue; [ -e "$base/.git" ] && printf "%s\n" "$base"; for sub in "$base"/*; do [ -e "$sub/.git" ] && printf "%s\n" "$sub"; done; done 2>/dev/null | head -n 60"#;
            let mut cmd = Command::new("wsl.exe");
            cmd.args(["-d", &distro, "--exec", "sh", "-c", script]);
            crate::platform_util::hide_console_window(&mut cmd);
            let Ok(out) = cmd.output() else {
                continue;
            };
            if !out.status.success() {
                continue;
            }
            let txt = decode_wsl_mixed_output(&out.stdout);
            for raw_line in txt.lines() {
                let linux_dir = raw_line.trim();
                if linux_dir.is_empty() || !linux_dir.starts_with('/') {
                    continue;
                }
                let unc = format_wsl_unc_path(&distro, linux_dir);
                let Some(root) = resolve_git_repo_root(&unc) else {
                    continue;
                };
                let root_str = root.to_string_lossy().into_owned();
                let key = normalize_repo_path_key(&root_str);
                if seen_keys.insert(key.clone()) {
                    let branches = list_local_branch_names(&root);
                    found.push(json!({
                        "name": extract_repo_name(&root_str),
                        "path": root_str,
                        "isWsl": true,
                        "wslDistro": distro.as_str(),
                        "currentBranch": current_branch_name(&root),
                        "targetBranches": detect_default_targets(&root, &branches),
                        "alreadyManaged": existing_keys.contains(&key),
                    }));
                    if found.len() >= 30 {
                        break;
                    }
                }
            }
        }
    }

    Ok(json!({
        "ok": true,
        "discovered": found,
    }))
}

pub fn bind_branch(vault: &SharedVault, params: &Value) -> Result<Value, HostError> {
    let raw_path = params
        .get("repoPath")
        .or_else(|| params.get("repo_path"))
        .or_else(|| params.get("path"))
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let Some(root) = resolve_git_repo_root(raw_path) else {
        return Err(HostError::new("NOT_A_GIT_REPO", "无效的 Git 仓库路径"));
    };
    let root_str = root.to_string_lossy().into_owned();
    let branch = params
        .get("branch")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| current_branch_name(&root));
    if branch.is_empty() || branch.starts_with("detached@") {
        return Err(HostError::new("INVALID_BRANCH", "请指定有效的本地分支名称"));
    }

    // Ensure repo is managed automatically when a branch is registered (e.g. via MCP)
    let repo_id = repo_id_for_path(&root_str);
    let existing_repos = load_saved_repos(vault);
    let repo_exists = existing_repos
        .iter()
        .any(|r| r["id"].as_str() == Some(repo_id.as_str()));
    if !repo_exists {
        let _ = add_or_update_repo(
            vault,
            &json!({
                "path": root_str,
                "targetBranches": params.get("targetBranches").or_else(|| params.get("merge_targets")),
            }),
        );
    }

    let rkey = normalize_repo_path_key(&root_str);
    let existing_map = load_saved_bindings(vault, Some(&rkey));
    let prev = existing_map.get(&branch);

    let title = params
        .get("title")
        .or_else(|| params.get("requirement"))
        .or_else(|| params.get("goal"))
        .and_then(Value::as_str)
        .map(str::trim)
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| {
            prev.and_then(|p| p["title"].as_str())
                .unwrap_or("")
                .to_owned()
        });
    let note = params
        .get("note")
        .or_else(|| params.get("description"))
        .and_then(Value::as_str)
        .map(str::trim)
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| {
            prev.and_then(|p| p["note"].as_str())
                .unwrap_or("")
                .to_owned()
        });
    let task_id = params
        .get("taskId")
        .or_else(|| params.get("task_id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| {
            prev.and_then(|p| p["taskId"].as_str())
                .unwrap_or("")
                .to_owned()
        });
    let source_agent = params
        .get("sourceAgent")
        .or_else(|| params.get("source_agent"))
        .and_then(Value::as_str)
        .map(str::trim)
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| {
            prev.and_then(|p| p["sourceAgent"].as_str())
                .unwrap_or("mipo")
                .to_owned()
        });
    let ignored = params
        .get("ignored")
        .and_then(Value::as_bool)
        .unwrap_or_else(|| prev.and_then(|p| p["ignored"].as_bool()).unwrap_or(false));

    let tags: Vec<String> = params
        .get("tags")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_else(|| {
            prev.and_then(|p| p["tags"].as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(ToOwned::to_owned)
                        .collect()
                })
                .unwrap_or_default()
        });

    let merge_targets: Vec<String> = params
        .get("mergeTargets")
        .or_else(|| params.get("merge_targets"))
        .or_else(|| params.get("targetBranches"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_else(|| {
            prev.and_then(|p| p["mergeTargets"].as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(ToOwned::to_owned)
                        .collect()
                })
                .unwrap_or_default()
        });

    let now = crate::platform_util::now_ms();
    let created_at = prev
        .and_then(|p| p["createdAt"].as_i64())
        .unwrap_or(now);
    let bid = binding_id_for(&root_str, &branch);
    let record = json!({
        "id": bid,
        "repoId": repo_id,
        "repoPath": root_str,
        "branch": branch,
        "title": title,
        "note": note,
        "taskId": task_id,
        "sourceAgent": source_agent,
        "tags": tags,
        "mergeTargets": merge_targets,
        "ignored": ignored,
        "createdAt": created_at,
        "updatedAt": now,
    });

    ensure_vault_ready(vault);
    save_universal_entity(vault, "local", ENTITY_DEV_BRANCH_BINDING, &bid, false, &record)
        .map_err(|e| HostError::new(e.code, e.message))?;

    // Sync title/note into native `git config branch.<name>.description` (best-effort)
    let git_desc = if !title.is_empty() && !note.is_empty() {
        format!("{title} — {note}")
    } else if !title.is_empty() {
        title.clone()
    } else {
        note.clone()
    };
    if !git_desc.is_empty() {
        let cfg_key = format!("branch.{branch}.description");
        let _ = run_git(&root, &["config", cfg_key.as_str(), git_desc.as_str()]);
    }

    Ok(json!({
        "ok": true,
        "binding": record,
    }))
}

pub fn scan_branches(vault: &SharedVault, params: &Value) -> Result<Value, HostError> {
    let requested_path = params
        .get("repoPath")
        .or_else(|| params.get("repo_path"))
        .or_else(|| params.get("path"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let include_conflict_check = params
        .get("includeConflictCheck")
        .or_else(|| params.get("include_conflict_check"))
        .and_then(Value::as_bool)
        .unwrap_or(true);

    let saved_repos = load_saved_repos(vault);
    let mut pre_errors: Vec<(String, String, String)> = Vec::new();
    let target_repos: Vec<(String, String, Option<Value>)> = if let Some(rp) = requested_path {
        let Some(root) = resolve_git_repo_root(rp) else {
            return Err(HostError::new("NOT_A_GIT_REPO", "指定路径不是有效的 Git 仓库"));
        };
        let rstr = root.to_string_lossy().into_owned();
        let rkey = normalize_repo_path_key(&rstr);
        let saved_targets = params
            .get("targetBranches")
            .or_else(|| params.get("target_branches"))
            .cloned()
            .or_else(|| {
                saved_repos
                    .iter()
                    .find(|r| r["path"].as_str().map(normalize_repo_path_key).as_deref() == Some(rkey.as_str()))
                    .and_then(|r| r.get("targetBranches").cloned())
            });
        let name = root
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| extract_repo_name(&rstr));
        vec![(name, rstr, saved_targets)]
    } else {
        let mut out = Vec::new();
        for r in &saved_repos {
            let Some(p) = r["path"].as_str().map(str::trim).filter(|s| !s.is_empty()) else {
                continue;
            };
            let fallback_name = r["name"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| extract_repo_name(p));
            if let Some(root) = resolve_git_repo_root(p) {
                let root_str = root.to_string_lossy().into_owned();
                let name = r["name"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
                    .unwrap_or_else(|| extract_repo_name(&root_str));
                out.push((name, root_str, r.get("targetBranches").cloned()));
            } else {
                pre_errors.push((
                    fallback_name,
                    p.to_owned(),
                    "无法访问该 Git 仓库目录或 WSL 发行版未就绪".to_owned(),
                ));
            }
        }
        out
    };

    let all_tasks = load_local_tasks_map(vault);
    let now_secs = crate::platform_util::now_ms() / 1000;

    let mut repo_reports = Vec::new();
    let mut scan_errors: Vec<Value> = Vec::new();
    for (repo_name, repo_path, msg) in pre_errors {
        let repo_id = repo_id_for_path(&repo_path);
        scan_errors.push(json!({
            "repoId": repo_id,
            "repoName": repo_name,
            "repoPath": repo_path,
            "error": msg,
        }));
        repo_reports.push(json!({
            "id": repo_id,
            "name": repo_name,
            "path": repo_path,
            "currentBranch": "",
            "targetBranches": [],
            "allBranches": [],
            "scanError": msg,
            "summary": {
                "total": 0,
                "unmerged": 0,
                "stale": 0,
                "dirty": 0,
                "merged": 0,
            },
            "branches": [],
        }));
    }
    let mut total_unmerged = 0usize;
    let mut total_stale = 0usize;
    let mut total_dirty = 0usize;
    let mut total_merged = 0usize;
    let mut total_branches = 0usize;

    for (repo_name, repo_str, saved_targets) in target_repos {
        let repo_root = PathBuf::from(&repo_str);
        let repo_id = repo_id_for_path(&repo_str);
        let rkey = normalize_repo_path_key(&repo_str);
        let bindings = load_saved_bindings(vault, Some(&rkey));
        let git_descs = load_git_branch_descriptions(&repo_root);
        let worktrees = parse_worktrees_by_branch(&repo_root);

        let fmt_arg = for_each_branch_format_arg();
        let refs_res = run_git(&repo_root, &["for-each-ref", "refs/heads", "--sort=-committerdate", &fmt_arg]);
        if !refs_res.ok {
            let err_msg = if refs_res.stderr.trim().is_empty() {
                format!("git for-each-ref failed (exit {})", refs_res.status_code)
            } else {
                refs_res.stderr.trim().to_owned()
            };
            scan_errors.push(json!({
                "repoId": repo_id,
                "repoName": repo_name,
                "repoPath": repo_str,
                "error": err_msg,
            }));
            repo_reports.push(json!({
                "id": repo_id,
                "name": repo_name,
                "path": repo_str,
                "currentBranch": "",
                "targetBranches": [],
                "allBranches": [],
                "scanError": err_msg,
                "summary": {
                    "total": 0,
                    "unmerged": 0,
                    "stale": 0,
                    "dirty": 0,
                    "merged": 0,
                },
                "branches": [],
            }));
            continue;
        }

        struct RawBranch {
            name: String,
            head_short: String,
            commit_unix: i64,
            author: String,
            email: String,
            subject: String,
            upstream: String,
            upstream_track: String,
            is_head: bool,
        }
        let mut raw_branches = Vec::new();
        for line in refs_res.stdout.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let parts: Vec<&str> = line.split(FIELD_SEP).collect();
            if parts.len() < 9 {
                continue;
            }
            raw_branches.push(RawBranch {
                name: parts[0].trim().to_owned(),
                head_short: parts[1].trim().to_owned(),
                commit_unix: parts[2].trim().parse::<i64>().unwrap_or(0),
                author: parts[3].trim().to_owned(),
                email: parts[4].trim().trim_matches(|c| c == '<' || c == '>').to_owned(),
                subject: parts[5].trim().to_owned(),
                upstream: parts[6].trim().to_owned(),
                upstream_track: parts[7].trim().to_owned(),
                is_head: parts[8].trim() == "*",
            });
        }

        let all_branch_names: Vec<String> = raw_branches.iter().map(|b| b.name.clone()).collect();
        let target_branches = sanitize_target_branches(saved_targets.as_ref(), &repo_root, &all_branch_names);
        let target_set: HashSet<&str> = target_branches.iter().map(String::as_str).collect();
        let primary_target = target_branches
            .first()
            .cloned()
            .unwrap_or_else(|| current_branch_name(&repo_root));

        let mut branches_out = Vec::new();
        let mut repo_unmerged = 0usize;
        let mut repo_stale = 0usize;
        let mut repo_dirty = 0usize;
        let mut repo_merged = 0usize;

        for rb in &raw_branches {
            let is_target = target_set.contains(rb.name.as_str());
            let binding = bindings.get(&rb.name);
            let ignored = binding.and_then(|b| b["ignored"].as_bool()).unwrap_or(false);
            let linked_task = all_tasks.iter().find(|t| {
                let tid_match = binding
                    .and_then(|b| b["taskId"].as_str())
                    .filter(|s| !s.is_empty())
                    .is_some_and(|tid| t["task_id"].as_str() == Some(tid) || t["id"].as_str() == Some(tid));
                if tid_match {
                    return true;
                }
                t.get("branch").and_then(Value::as_str) == Some(rb.name.as_str())
                    && t.get("repo_path")
                        .and_then(Value::as_str)
                        .is_none_or(|rp| rp.trim().is_empty() || normalize_repo_path_key(rp) == rkey)
            });

            let (wt_path, wt_is_main, dirty_count) = worktrees
                .get(&rb.name)
                .cloned()
                .unwrap_or_else(|| (String::new(), false, 0));

            let mut target_statuses = Vec::new();
            let mut unmerged_targets = Vec::new();
            let mut any_conflict = false;
            let mut primary_ahead = 0usize;
            let mut primary_behind = 0usize;
            let mut primary_unmerged_commits = 0usize;

            for target in &target_branches {
                if rb.name == *target {
                    target_statuses.push(json!({
                        "target": target,
                        "merged": true,
                        "isSelf": true,
                        "ahead": 0,
                        "behind": 0,
                        "unmergedCommits": 0,
                        "mergedByPatch": false,
                        "conflictStatus": "clean",
                        "conflictFiles": [],
                    }));
                    continue;
                }
                let range = format!("{target}...{}", rb.name);
                let cnt = run_git(&repo_root, &["rev-list", "--left-right", "--count", &range]);
                let (behind, ahead) = if cnt.ok {
                    let mut p = cnt.stdout.split_whitespace();
                    let b = p.next().and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
                    let a = p.next().and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
                    (b, a)
                } else {
                    (0, 0)
                };

                let mut unmerged_commits = ahead;
                let mut merged_by_patch = false;
                if ahead > 0 {
                    let cherry = run_git(&repo_root, &["cherry", target, &rb.name]);
                    if cherry.ok {
                        let plus_cnt = cherry
                            .stdout
                            .lines()
                            .filter(|l| l.starts_with('+'))
                            .count();
                        unmerged_commits = plus_cnt;
                        if plus_cnt == 0 {
                            merged_by_patch = true;
                        }
                    }
                }
                let merged = ahead == 0 || merged_by_patch;
                let (conflict_status, conflict_files) =
                    if !merged && !is_target && !ignored && include_conflict_check {
                        preview_merge_conflict(&repo_root, target, &rb.name)
                    } else {
                        ("clean".to_owned(), Vec::new())
                    };
                if conflict_status == "conflict" {
                    any_conflict = true;
                }
                if !merged {
                    unmerged_targets.push(target.clone());
                }
                if target == &primary_target {
                    primary_ahead = ahead;
                    primary_behind = behind;
                    primary_unmerged_commits = unmerged_commits;
                }
                target_statuses.push(json!({
                    "target": target,
                    "merged": merged,
                    "isSelf": false,
                    "ahead": ahead,
                    "behind": behind,
                    "unmergedCommits": unmerged_commits,
                    "mergedByPatch": merged_by_patch,
                    "conflictStatus": conflict_status,
                    "conflictFiles": conflict_files,
                }));
            }

            let stale_days = if rb.commit_unix > 0 && now_secs > rb.commit_unix {
                (now_secs - rb.commit_unix) / 86_400
            } else {
                0
            };
            let unmerged_target_count = if is_target { 0 } else { unmerged_targets.len() };
            let stale_warning = !is_target && !ignored && unmerged_target_count > 0 && stale_days >= STALE_UNMERGED_DAYS;

            let category = if is_target {
                "target"
            } else if ignored {
                "ignored"
            } else if unmerged_target_count > 0 {
                "unmerged"
            } else if dirty_count > 0 {
                "dirty"
            } else {
                "merged"
            };

            match category {
                "unmerged" => {
                    repo_unmerged += 1;
                    if stale_warning {
                        repo_stale += 1;
                    }
                }
                "dirty" => repo_dirty += 1,
                "merged" => repo_merged += 1,
                _ => {}
            }
            if dirty_count > 0 && category == "unmerged" {
                repo_dirty += 1;
            }

            // Change stats and recent commits for non-target unmerged/dirty branches
            let mut files_changed = 0usize;
            let mut additions = 0u64;
            let mut deletions = 0u64;
            let mut recent_commits: Vec<Value> = Vec::new();
            let mut inferred_title = String::new();

            if !is_target && primary_ahead > 0 && primary_target != rb.name {
                let diff_range = format!("{primary_target}...{}", rb.name);
                let numstat = run_git(&repo_root, &["diff", "--numstat", &diff_range]);
                if numstat.ok {
                    let (fc, add, del, _) = parse_numstat_totals(&numstat.stdout);
                    files_changed = fc;
                    additions = add;
                    deletions = del;
                }
                let log_range = format!("{primary_target}..{}", rb.name);
                let log_fmt_arg = short_log_format_arg();
                let logs = run_git(&repo_root, &["log", "-n", "6", &log_fmt_arg, &log_range]);
                if logs.ok {
                    for line in logs.stdout.lines() {
                        let p: Vec<&str> = line.split(FIELD_SEP).collect();
                        if p.len() >= 4 {
                            let subj = p[3].trim();
                            if inferred_title.is_empty() && !subj.is_empty() {
                                inferred_title = subj.to_owned();
                            }
                            recent_commits.push(json!({
                                "shortHash": p[0].trim(),
                                "timestampMs": p[1].trim().parse::<i64>().unwrap_or(0) * 1000,
                                "author": p[2].trim(),
                                "subject": subj,
                            }));
                        }
                    }
                }
            }

            let binding_title = binding.and_then(|b| b["title"].as_str()).unwrap_or("").trim();
            let binding_note = binding.and_then(|b| b["note"].as_str()).unwrap_or("").trim();
            let git_desc = git_descs.get(&rb.name).map(String::as_str).unwrap_or("").trim();
            let task_goal = linked_task
                .and_then(|t| t["goal"].as_str().or_else(|| t["title"].as_str()))
                .unwrap_or("")
                .trim();

            let display_title = if !binding_title.is_empty() {
                binding_title.to_owned()
            } else if !git_desc.is_empty() {
                git_desc.lines().next().unwrap_or(git_desc).to_owned()
            } else if !task_goal.is_empty() {
                task_goal.to_owned()
            } else if !inferred_title.is_empty() {
                inferred_title
            } else if !rb.subject.is_empty() {
                rb.subject.clone()
            } else {
                rb.name.clone()
            };

            let title_source = if !binding_title.is_empty() {
                "binding"
            } else if !git_desc.is_empty() {
                "git_description"
            } else if !task_goal.is_empty() {
                "mipo_task"
            } else {
                "commit_inferred"
            };

            let sort_rank: u8 = match category {
                "unmerged" => if stale_warning { 0 } else { 1 },
                "dirty" => 2,
                "merged" => 3,
                "target" => 4,
                _ => 5,
            };

            branches_out.push((
                sort_rank,
                rb.commit_unix,
                json!({
                    "repoId": repo_id,
                    "repoName": repo_name,
                    "repoPath": repo_str,
                    "branch": rb.name,
                    "head": rb.head_short,
                    "isCurrent": rb.is_head,
                    "isTarget": is_target,
                    "ignored": ignored,
                    "category": category,
                    "requirementTitle": display_title,
                    "titleSource": title_source,
                    "note": binding_note,
                    "gitDescription": git_desc,
                    "taskId": binding.and_then(|b| b["taskId"].as_str()).filter(|s| !s.is_empty())
                        .or_else(|| linked_task.and_then(|t| t["task_id"].as_str()))
                        .unwrap_or(""),
                    "taskState": linked_task.and_then(|t| t["state"].as_str()).unwrap_or(""),
                    "sourceAgent": binding.and_then(|b| b["sourceAgent"].as_str()).unwrap_or(""),
                    "tags": binding.and_then(|b| b.get("tags")).cloned().unwrap_or_else(|| json!([])),
                    "lastCommitAtMs": rb.commit_unix * 1000,
                    "staleDays": stale_days,
                    "staleWarning": stale_warning,
                    "author": rb.author,
                    "authorEmail": rb.email,
                    "lastSubject": rb.subject,
                    "upstream": rb.upstream,
                    "upstreamTrack": rb.upstream_track,
                    "worktreePath": wt_path,
                    "worktreeIsMain": wt_is_main,
                    "dirtyCount": dirty_count,
                    "primaryTarget": primary_target,
                    "ahead": primary_ahead,
                    "behind": primary_behind,
                    "unmergedCommits": primary_unmerged_commits,
                    "unmergedTargets": unmerged_targets,
                    "unmergedTargetCount": unmerged_target_count,
                    "anyConflict": any_conflict,
                    "targetStatuses": target_statuses,
                    "filesChanged": files_changed,
                    "additions": additions,
                    "deletions": deletions,
                    "recentCommits": recent_commits,
                }),
            ));
        }

        branches_out.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.cmp(&a.1)));
        let final_branches: Vec<Value> = branches_out.into_iter().map(|x| x.2).collect();
        total_branches += final_branches.len();
        total_unmerged += repo_unmerged;
        total_stale += repo_stale;
        total_dirty += repo_dirty;
        total_merged += repo_merged;

        repo_reports.push(json!({
            "id": repo_id,
            "name": repo_name,
            "path": repo_str,
            "currentBranch": current_branch_name(&repo_root),
            "targetBranches": target_branches,
            "allBranches": all_branch_names,
            "summary": {
                "total": final_branches.len(),
                "unmerged": repo_unmerged,
                "stale": repo_stale,
                "dirty": repo_dirty,
                "merged": repo_merged,
            },
            "branches": final_branches,
        }));
    }

    Ok(json!({
        "ok": true,
        "scannedAtMs": crate::platform_util::now_ms(),
        "scanErrors": scan_errors,
        "scanError": scan_errors.first().and_then(|e| e["error"].as_str()).unwrap_or(""),
        "totals": {
            "repos": repo_reports.len(),
            "branches": total_branches,
            "unmerged": total_unmerged,
            "stale": total_stale,
            "dirty": total_dirty,
            "merged": total_merged,
        },
        "repos": repo_reports,
    }))
}

pub fn branch_detail(params: &Value) -> Result<Value, HostError> {
    let raw_path = params
        .get("repoPath")
        .or_else(|| params.get("repo_path"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let Some(root) = resolve_git_repo_root(raw_path) else {
        return Err(HostError::new("NOT_A_GIT_REPO", "无效的 Git 仓库路径"));
    };
    let branch = params
        .get("branch")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| HostError::new("INVALID_BRANCH", "缺少分支名称"))?;
    let all_branches = list_local_branch_names(&root);
    let target = params
        .get("targetBranch")
        .or_else(|| params.get("target_branch"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| {
            detect_default_targets(&root, &all_branches)
                .into_iter()
                .next()
                .unwrap_or_else(|| current_branch_name(&root))
        });

    let log_range = if target == branch {
        branch.to_owned()
    } else {
        format!("{target}..{branch}")
    };
    let log_fmt_arg = detail_log_format_arg();
    let logs = run_git(&root, &["log", "-n", "30", &log_fmt_arg, &log_range]);
    let mut commits = Vec::new();
    if logs.ok {
        for line in logs.stdout.lines() {
            let p: Vec<&str> = line.split(FIELD_SEP).collect();
            if p.len() >= 6 {
                commits.push(json!({
                    "hash": p[0].trim(),
                    "shortHash": p[1].trim(),
                    "timestampMs": p[2].trim().parse::<i64>().unwrap_or(0) * 1000,
                    "author": p[3].trim(),
                    "email": p[4].trim(),
                    "subject": p[5].trim(),
                }));
            }
        }
    }

    let diff_range = format!("{target}...{branch}");
    let numstat = if target == branch {
        run_git(&root, &["show", "--numstat", "--format=", branch])
    } else {
        run_git(&root, &["diff", "--numstat", &diff_range])
    };
    let (files_changed, additions, deletions, files) = if numstat.ok {
        parse_numstat_totals(&numstat.stdout)
    } else {
        (0, 0, 0, Vec::new())
    };

    let diff_res = if target == branch {
        run_git(&root, &["show", "--patch", "--format=", branch])
    } else {
        run_git(&root, &["diff", "--patch", &diff_range])
    };
    let mut diff_text = if diff_res.ok { diff_res.stdout } else { String::new() };
    let mut truncated = false;
    if diff_text.len() > MAX_DIFF_PREVIEW_BYTES {
        let mut end = MAX_DIFF_PREVIEW_BYTES;
        while end > 0 && !diff_text.is_char_boundary(end) {
            end -= 1;
        }
        diff_text.truncate(end);
        diff_text.push_str("\n... (Diff 较长，已截断显示)\n");
        truncated = true;
    }

    let (conflict_status, conflict_files) = if target != branch {
        preview_merge_conflict(&root, &target, branch)
    } else {
        ("clean".to_owned(), Vec::new())
    };

    Ok(json!({
        "ok": true,
        "repoPath": root.to_string_lossy(),
        "branch": branch,
        "targetBranch": target,
        "commits": commits,
        "filesChanged": files_changed,
        "additions": additions,
        "deletions": deletions,
        "files": files,
        "diff": diff_text,
        "truncated": truncated,
        "conflictStatus": conflict_status,
        "conflictFiles": conflict_files,
        "mergeCommand": format!("git checkout {target} && git merge --no-ff {branch}"),
    }))
}

pub fn safe_merge_branch(vault: &SharedVault, params: &Value) -> Result<Value, HostError> {
    let raw_path = params
        .get("repoPath")
        .or_else(|| params.get("repo_path"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let Some(root) = resolve_git_repo_root(raw_path) else {
        return Err(HostError::new("NOT_A_GIT_REPO", "无效的 Git 仓库路径"));
    };
    let source_branch = params
        .get("branch")
        .or_else(|| params.get("sourceBranch"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| HostError::new("INVALID_BRANCH", "缺少待合并的需求分支名"))?;
    let target_branch = params
        .get("targetBranch")
        .or_else(|| params.get("target_branch"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| HostError::new("INVALID_TARGET", "缺少目标合并分支名"))?;
    if source_branch == target_branch {
        return Err(HostError::new("SAME_BRANCH", "源分支与目标分支相同，无需合并"));
    }

    let strategy = params
        .get("strategy")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("no-ff");
    let delete_after = params
        .get("deleteAfter")
        .or_else(|| params.get("delete_after"))
        .and_then(Value::as_bool)
        .unwrap_or(false);

    // Determine which worktree owns target_branch (or use main repo root)
    let worktrees = parse_worktrees_by_branch(&root);
    let merge_dir = worktrees
        .get(target_branch)
        .map(|(p, _, _)| PathBuf::from(p))
        .unwrap_or_else(|| root.clone());

    let dirty = run_git(&merge_dir, &["status", "--porcelain=v1", "-uno"]);
    if dirty.ok && !dirty.stdout.trim().is_empty() {
        return Err(HostError::new(
            "TARGET_DIRTY",
            format!("目标工作区（{}）存在未提交的已跟踪改动，请先提交或暂存后再合并", merge_dir.display()),
        ));
    }

    let cur_before = current_branch_name(&merge_dir);
    if cur_before != target_branch {
        let co = run_git(&merge_dir, &["checkout", target_branch]);
        if !co.ok {
            return Err(HostError::new(
                "CHECKOUT_FAILED",
                format!("无法切换到目标分支 {target_branch}: {}", co.stderr.trim()),
            ));
        }
    }

    let prev_head = run_git(&merge_dir, &["rev-parse", "HEAD"]).stdout.trim().to_owned();
    let custom_msg = params
        .get("commitMessage")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);

    if strategy == "squash" {
        let sq = run_git(&merge_dir, &["merge", "--squash", source_branch]);
        if !sq.ok {
            let conflicts = run_git(&merge_dir, &["diff", "--name-only", "--diff-filter=U"]);
            let _ = run_git(&merge_dir, &["reset", "--merge"]);
            let cfiles: Vec<String> = conflicts
                .stdout
                .lines()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .collect();
            return Err(HostError::new(
                "MERGE_CONFLICT",
                format!(
                    "压缩合并 {source_branch} -> {target_branch} 存在冲突，已自动回滚工作区。冲突文件：{}",
                    if cfiles.is_empty() { sq.stderr.trim().to_owned() } else { cfiles.join(", ") }
                ),
            ));
        }
        let staged = run_git(&merge_dir, &["diff", "--cached", "--name-only"]);
        if staged.ok && staged.stdout.trim().is_empty() {
            return Ok(json!({
                "ok": true,
                "alreadyUpToDate": true,
                "repoPath": root.to_string_lossy(),
                "sourceBranch": source_branch,
                "targetBranch": target_branch,
                "strategy": strategy,
                "prevHead": prev_head,
                "mergeCommit": prev_head,
                "deletedBranch": false,
            }));
        }
        let msg = custom_msg
            .unwrap_or_else(|| format!("Squash merge '{source_branch}' into {target_branch}"));
        let cm = run_git(&merge_dir, &["commit", "-m", &msg]);
        if !cm.ok {
            let _ = run_git(&merge_dir, &["reset", "--hard", &prev_head]);
            return Err(HostError::new(
                "COMMIT_FAILED",
                format!("压缩合并提交失败，已自动回滚：{}", cm.stderr.trim()),
            ));
        }
    } else {
        let msg = custom_msg
            .unwrap_or_else(|| format!("Merge branch '{source_branch}' into {target_branch}"));
        let mg = run_git(&merge_dir, &["merge", "--no-ff", source_branch, "-m", &msg]);
        if !mg.ok {
            let conflicts = run_git(&merge_dir, &["diff", "--name-only", "--diff-filter=U"]);
            let _ = run_git(&merge_dir, &["merge", "--abort"]);
            let cfiles: Vec<String> = conflicts
                .stdout
                .lines()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .collect();
            return Err(HostError::new(
                "MERGE_CONFLICT",
                format!(
                    "合并 {source_branch} -> {target_branch} 存在冲突，已自动回滚工作区。冲突文件：{}",
                    if cfiles.is_empty() { mg.stderr.trim().to_owned() } else { cfiles.join(", ") }
                ),
            ));
        }
    }

    let merge_commit = run_git(&merge_dir, &["rev-parse", "HEAD"]).stdout.trim().to_owned();
    let mut deleted_branch = false;
    if delete_after && !worktrees.contains_key(source_branch) {
        let flag = if strategy == "squash" { "-D" } else { "-d" };
        if run_git(&merge_dir, &["branch", flag, source_branch]).ok {
            deleted_branch = true;
        }
    }

    // Touch binding updatedAt if present
    let _ = vault;

    Ok(json!({
        "ok": true,
        "alreadyUpToDate": prev_head == merge_commit,
        "repoPath": root.to_string_lossy(),
        "mergeDir": merge_dir.to_string_lossy(),
        "sourceBranch": source_branch,
        "targetBranch": target_branch,
        "strategy": strategy,
        "prevHead": prev_head,
        "mergeCommit": merge_commit,
        "deletedBranch": deleted_branch,
    }))
}

pub fn undo_last_merge(params: &Value) -> Result<Value, HostError> {
    let raw_path = params
        .get("mergeDir")
        .or_else(|| params.get("repoPath"))
        .or_else(|| params.get("repo_path"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let Some(root) = resolve_git_repo_root(raw_path) else {
        return Err(HostError::new("NOT_A_GIT_REPO", "无效的 Git 仓库路径"));
    };
    let target_branch = params
        .get("targetBranch")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| HostError::new("INVALID_INPUT", "缺少目标分支"))?;
    let expected_commit = params
        .get("mergeCommit")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| HostError::new("INVALID_INPUT", "缺少待撤销的合并提交"))?;
    let prev_head = params
        .get("prevHead")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| HostError::new("INVALID_INPUT", "缺少回退基线提交"))?;

    let worktrees = parse_worktrees_by_branch(&root);
    let merge_dir = worktrees
        .get(target_branch)
        .map(|(p, _, _)| PathBuf::from(p))
        .unwrap_or(root);

    let cur = current_branch_name(&merge_dir);
    if cur != target_branch {
        return Err(HostError::new(
            "BRANCH_CHANGED",
            format!("当前分支已切至 {cur}（非 {target_branch}），为安全起见已取消自动回滚"),
        ));
    }
    let dirty = run_git(&merge_dir, &["status", "--porcelain=v1", "-uno"]);
    if dirty.ok && !dirty.stdout.trim().is_empty() {
        return Err(HostError::new(
            "TARGET_DIRTY",
            "工作区存在未提交改动，为避免丢失代码已取消自动回滚",
        ));
    }
    let head = run_git(&merge_dir, &["rev-parse", "HEAD"]).stdout.trim().to_owned();
    if head != expected_commit {
        return Err(HostError::new(
            "HEAD_MOVED",
            "目标分支在合并后已有新的提交，为保护后续代码不允许直接 reset 回滚",
        ));
    }
    let reset = run_git(&merge_dir, &["reset", "--hard", prev_head]);
    if !reset.ok {
        return Err(HostError::new(
            "UNDO_FAILED",
            format!("撤销合并失败：{}", reset.stderr.trim()),
        ));
    }
    Ok(json!({
        "ok": true,
        "targetBranch": target_branch,
        "restoredHead": prev_head,
    }))
}

pub fn delete_merged_branch(params: &Value) -> Result<Value, HostError> {
    let raw_path = params
        .get("repoPath")
        .or_else(|| params.get("repo_path"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let Some(root) = resolve_git_repo_root(raw_path) else {
        return Err(HostError::new("NOT_A_GIT_REPO", "无效的 Git 仓库路径"));
    };
    let branch = params
        .get("branch")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| HostError::new("INVALID_BRANCH", "缺少要清理的分支名"))?;
    let force = params.get("force").and_then(Value::as_bool).unwrap_or(false);
    let cur = current_branch_name(&root);
    if cur == branch {
        return Err(HostError::new("CANNOT_DELETE_CURRENT", "不能删除当前正在检出的分支"));
    }
    let flag = if force { "-D" } else { "-d" };
    let res = run_git(&root, &["branch", flag, branch]);
    if !res.ok {
        return Err(HostError::new(
            "DELETE_BRANCH_FAILED",
            format!("清理分支失败（若该分支为 Squash 合并或未合入，请勾选强制删除）：{}", res.stderr.trim()),
        ));
    }
    Ok(json!({
        "ok": true,
        "repoPath": root.to_string_lossy(),
        "deletedBranch": branch,
    }))
}

#[derive(Clone)]
struct SummaryCommit {
    hash: String,
    short_hash: String,
    timestamp_ms: i64,
    author: String,
    subject: String,
    files: Vec<String>,
    additions: u64,
    deletions: u64,
}

fn collect_commits_in_range(
    repo_root: &Path,
    rev_spec: &str,
    _branch_label: &str,
    from_sec: i64,
    to_sec: i64,
    author_email_filter: Option<&str>,
    author_name_filter: Option<&str>,
) -> Vec<SummaryCommit> {
    let fmt_arg = summary_log_format_arg();
    let since_arg = format!("--since=@{from_sec}");
    let until_arg = format!("--until=@{to_sec}");
    let args = vec![
        "log",
        rev_spec,
        &since_arg,
        &until_arg,
        "--no-merges",
        &fmt_arg,
        "--numstat",
    ];
    let res = run_git(repo_root, &args);
    if !res.ok {
        return Vec::new();
    }

    let mut commits = Vec::new();
    let mut current: Option<SummaryCommit> = None;

    for line in res.stdout.lines() {
        if let Some(rest) = line.strip_prefix("__MIPO_COMMIT__") {
            if let Some(prev) = current.take() {
                commits.push(prev);
            }
            let cleaned = rest.strip_prefix(FIELD_SEP).unwrap_or(rest);
            let p: Vec<&str> = cleaned.split(FIELD_SEP).collect();
            if p.len() >= 6 {
                let author = p[3].trim().to_owned();
                let email = p[4].trim().to_owned();
                let matches_author = match (author_email_filter, author_name_filter) {
                    (Some(em), Some(nm)) => {
                        (!em.is_empty() && email.eq_ignore_ascii_case(em))
                            || (!nm.is_empty() && author.eq_ignore_ascii_case(nm))
                    }
                    (Some(em), None) => !em.is_empty() && email.eq_ignore_ascii_case(em),
                    (None, Some(nm)) => !nm.is_empty() && author.eq_ignore_ascii_case(nm),
                    (None, None) => true,
                };
                if matches_author {
                    current = Some(SummaryCommit {
                        hash: p[0].trim().to_owned(),
                        short_hash: p[1].trim().to_owned(),
                        timestamp_ms: p[2].trim().parse::<i64>().unwrap_or(0) * 1000,
                        author,
                        subject: p[5].trim().to_owned(),
                        files: Vec::new(),
                        additions: 0,
                        deletions: 0,
                    });
                }
            }
        } else if let Some(ref mut cur) = current {
            let mut parts = line.splitn(3, '\t');
            if let (Some(a), Some(d), Some(path)) = (parts.next(), parts.next(), parts.next()) {
                let p = path.trim();
                if !p.is_empty() {
                    cur.additions = cur.additions.saturating_add(a.trim().parse::<u64>().unwrap_or(0));
                    cur.deletions = cur.deletions.saturating_add(d.trim().parse::<u64>().unwrap_or(0));
                    cur.files.push(p.to_owned());
                }
            }
        }
    }
    if let Some(last) = current.take() {
        commits.push(last);
    }
    commits
}

pub fn build_work_summary(vault: &SharedVault, params: &Value) -> Result<Value, HostError> {
    let now_ms = crate::platform_util::now_ms();
    let range_preset = params
        .get("range")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("today");

    let (from_ms, to_ms) = if let (Some(f), Some(t)) = (
        params.get("fromMs").or_else(|| params.get("from_ms")).and_then(Value::as_i64),
        params.get("toMs").or_else(|| params.get("to_ms")).and_then(Value::as_i64),
    ) {
        (f, t)
    } else {
        let day_ms: i64 = 86_400_000;
        let offset_ms = params
            .get("tzOffsetMinutes")
            .and_then(Value::as_i64)
            .unwrap_or(480)
            * 60_000;
        let local_now = now_ms + offset_ms;
        let local_day_start = (local_now / day_ms) * day_ms - offset_ms;
        match range_preset {
            "yesterday" => (local_day_start - day_ms, local_day_start - 1),
            "week" | "7d" => (local_day_start - 6 * day_ms, now_ms),
            "30d" => (local_day_start - 29 * day_ms, now_ms),
            _ => (local_day_start, now_ms),
        }
    };

    let from_sec = (from_ms / 1000).max(0);
    let to_sec = (to_ms / 1000).max(from_sec);
    let author_only = params
        .get("authorOnly")
        .or_else(|| params.get("author_only"))
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let filter_repo_path = params
        .get("repoPath")
        .or_else(|| params.get("repo_path"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());

    // Scan branches once (without conflict check to keep summary blazing fast)
    let radar = scan_branches(
        vault,
        &json!({
            "repoPath": filter_repo_path,
            "includeConflictCheck": false,
        }),
    )?;

    let mut repo_summaries = Vec::new();
    let mut grand_commits = 0usize;
    let mut grand_additions = 0u64;
    let mut grand_deletions = 0u64;
    let mut grand_files_changed = 0usize;
    let mut grand_unmerged_branches = 0usize;

    let mut daily_md = String::new();
    let mut checklist_md = String::new();
    let mut changelog_md = String::new();

    daily_md.push_str("# 开发工作汇总\n\n");
    checklist_md.push_str("# 提测 / 发版分支合并清单\n\n");
    changelog_md.push_str("# 代码变更明细\n\n");

    let repos_arr = radar["repos"].as_array().cloned().unwrap_or_default();
    for repo in &repos_arr {
        let repo_name = repo["name"].as_str().unwrap_or("repo");
        let repo_path = repo["path"].as_str().unwrap_or("");
        let repo_root = Path::new(repo_path);
        let targets: Vec<String> = repo["targetBranches"]
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_str).map(ToOwned::to_owned).collect())
            .unwrap_or_default();
        let primary_target = targets.first().cloned().unwrap_or_else(|| "main".to_owned());

        let (email_filter, name_filter) = if author_only {
            let em = run_git(repo_root, &["config", "user.email"]).stdout.trim().to_owned();
            let nm = run_git(repo_root, &["config", "user.name"]).stdout.trim().to_owned();
            (
                if em.is_empty() { None } else { Some(em) },
                if nm.is_empty() { None } else { Some(nm) },
            )
        } else {
            (None, None)
        };

        let branches = repo["branches"].as_array().cloned().unwrap_or_default();
        let mut branch_meta: HashMap<String, Value> = HashMap::new();
        for b in &branches {
            if let Some(bn) = b["branch"].as_str() {
                branch_meta.insert(bn.to_owned(), b.clone());
            }
        }

        let mut seen_hashes = HashSet::new();
        let mut by_branch: BTreeMap<String, Vec<SummaryCommit>> = BTreeMap::new();

        // 1) Attribute commits unique to feature branches first
        for b in &branches {
            let bn = b["branch"].as_str().unwrap_or("");
            let is_target = b["isTarget"].as_bool().unwrap_or(false);
            if bn.is_empty() || is_target || bn == primary_target {
                continue;
            }
            let rev = format!("{primary_target}..{bn}");
            let cs = collect_commits_in_range(
                repo_root,
                &rev,
                bn,
                from_sec,
                to_sec,
                email_filter.as_deref(),
                name_filter.as_deref(),
            );
            for c in cs {
                if seen_hashes.insert(c.hash.clone()) {
                    by_branch.entry(bn.to_owned()).or_default().push(c);
                }
            }
        }

        // 2) Attribute remaining commits on target/other branches
        for b in &branches {
            let bn = b["branch"].as_str().unwrap_or("");
            if bn.is_empty() {
                continue;
            }
            let cs = collect_commits_in_range(
                repo_root,
                bn,
                bn,
                from_sec,
                to_sec,
                email_filter.as_deref(),
                name_filter.as_deref(),
            );
            for c in cs {
                if seen_hashes.insert(c.hash.clone()) {
                    by_branch.entry(bn.to_owned()).or_default().push(c);
                }
            }
        }

        let mut branch_groups = Vec::new();
        let mut repo_commits = 0usize;
        let mut repo_add = 0u64;
        let mut repo_del = 0u64;
        let mut repo_files: BTreeSet<String> = BTreeSet::new();

        // Collect unmerged branches for the merge checklist even if their last commit was earlier
        let mut unmerged_list_for_repo: Vec<Value> = Vec::new();
        for b in &branches {
            if b["category"].as_str() == Some("unmerged") {
                grand_unmerged_branches += 1;
                unmerged_list_for_repo.push(b.clone());
            }
        }

        for (bn, commits) in &by_branch {
            let mut b_add = 0u64;
            let mut b_del = 0u64;
            let mut b_files: BTreeSet<String> = BTreeSet::new();
            let mut commit_vals = Vec::new();
            for c in commits {
                b_add = b_add.saturating_add(c.additions);
                b_del = b_del.saturating_add(c.deletions);
                for f in &c.files {
                    b_files.insert(f.clone());
                    repo_files.insert(f.clone());
                }
                commit_vals.push(json!({
                    "hash": c.hash,
                    "shortHash": c.short_hash,
                    "timestampMs": c.timestamp_ms,
                    "author": c.author,
                    "subject": c.subject,
                    "additions": c.additions,
                    "deletions": c.deletions,
                    "fileCount": c.files.len(),
                }));
            }
            repo_commits += commits.len();
            repo_add = repo_add.saturating_add(b_add);
            repo_del = repo_del.saturating_add(b_del);

            let meta = branch_meta.get(bn);
            let req_title = meta
                .and_then(|m| m["requirementTitle"].as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(bn);
            let category = meta.and_then(|m| m["category"].as_str()).unwrap_or("merged");
            let unmerged_targets: Vec<String> = meta
                .and_then(|m| m["unmergedTargets"].as_array())
                .map(|a| a.iter().filter_map(Value::as_str).map(ToOwned::to_owned).collect())
                .unwrap_or_default();

            branch_groups.push(json!({
                "branch": bn,
                "requirementTitle": req_title,
                "category": category,
                "unmergedTargets": unmerged_targets,
                "commitCount": commits.len(),
                "fileCount": b_files.len(),
                "additions": b_add,
                "deletions": b_del,
                "topFiles": b_files.iter().take(12).cloned().collect::<Vec<_>>(),
                "commits": commit_vals,
            }));
        }

        grand_commits += repo_commits;
        grand_additions = grand_additions.saturating_add(repo_add);
        grand_deletions = grand_deletions.saturating_add(repo_del);
        grand_files_changed += repo_files.len();

        // Render Markdown sections
        if !branch_groups.is_empty() {
            daily_md.push_str(&format!(
                "## {repo_name}（{repo_commits} 次提交，{fc} 个文件，+{repo_add} / -{repo_del}）\n",
                fc = repo_files.len()
            ));
            changelog_md.push_str(&format!("## {repo_name}\n"));
            for g in &branch_groups {
                let bn = g["branch"].as_str().unwrap_or("");
                let title = g["requirementTitle"].as_str().unwrap_or(bn);
                let um: Vec<&str> = g["unmergedTargets"]
                    .as_array()
                    .map(|a| a.iter().filter_map(Value::as_str).collect())
                    .unwrap_or_default();
                let merge_tag = if um.is_empty() {
                    "已合入目标分支".to_owned()
                } else {
                    format!("待合入: {}", um.join(", "))
                };
                daily_md.push_str(&format!(
                    "- **{}** (`{}` · {} · +{} / -{})\n",
                    title,
                    bn,
                    merge_tag,
                    g["additions"].as_u64().unwrap_or(0),
                    g["deletions"].as_u64().unwrap_or(0)
                ));
                changelog_md.push_str(&format!("### {} (`{}`)\n", title, bn));
                if let Some(cs) = g["commits"].as_array() {
                    for c in cs {
                        let subj = c["subject"].as_str().unwrap_or("");
                        let sh = c["shortHash"].as_str().unwrap_or("");
                        daily_md.push_str(&format!("  - {}\n", subj));
                        changelog_md.push_str(&format!(
                            "- `{}` {} (+{}/-{})\n",
                            sh,
                            subj,
                            c["additions"].as_u64().unwrap_or(0),
                            c["deletions"].as_u64().unwrap_or(0)
                        ));
                    }
                }
                changelog_md.push('\n');
            }
            daily_md.push('\n');
        }

        if !unmerged_list_for_repo.is_empty() {
            checklist_md.push_str(&format!("## {repo_name}（待合并 {} 个需求分支）\n", unmerged_list_for_repo.len()));
            for b in &unmerged_list_for_repo {
                let bn = b["branch"].as_str().unwrap_or("");
                let title = b["requirementTitle"].as_str().unwrap_or(bn);
                let um: Vec<&str> = b["unmergedTargets"]
                    .as_array()
                    .map(|a| a.iter().filter_map(Value::as_str).collect())
                    .unwrap_or_default();
                let stale = if b["staleWarning"].as_bool().unwrap_or(false) {
                    format!(" ⚠️已悬置 {} 天", b["staleDays"].as_i64().unwrap_or(0))
                } else {
                    String::new()
                };
                checklist_md.push_str(&format!(
                    "- [ ] **{}** | 分支: `{}` | 待合入: `{}` | {} commits (+{}/-{}){}\n",
                    title,
                    bn,
                    um.join(", "),
                    b["unmergedCommits"].as_u64().unwrap_or(0),
                    b["additions"].as_u64().unwrap_or(0),
                    b["deletions"].as_u64().unwrap_or(0),
                    stale
                ));
            }
            checklist_md.push('\n');
        }

        repo_summaries.push(json!({
            "id": repo["id"],
            "name": repo_name,
            "path": repo_path,
            "targetBranches": targets,
            "commitCount": repo_commits,
            "fileCount": repo_files.len(),
            "additions": repo_add,
            "deletions": repo_del,
            "unmergedBranchCount": unmerged_list_for_repo.len(),
            "branches": branch_groups,
        }));
    }

    // Aggregate MIPO local tasks & memories within [from_ms, to_ms]
    let mut matched_tasks = Vec::new();
    for t in load_local_tasks_map(vault) {
        let updated = t["updated_at"].as_i64().or_else(|| t["created_at"].as_i64()).unwrap_or(0);
        if updated >= from_ms && updated <= to_ms {
            matched_tasks.push(json!({
                "task_id": t["task_id"],
                "project": t["project"],
                "goal": t["goal"],
                "state": t["state"],
                "branch": t.get("branch").and_then(Value::as_str).unwrap_or(""),
                "result": t["result"],
                "updated_at": updated,
            }));
        }
    }
    matched_tasks.sort_by(|a, b| b["updated_at"].as_i64().cmp(&a["updated_at"].as_i64()));

    let mut matched_memories = Vec::new();
    if let Ok(day_val) = crate::sync::local_mcp::execute_local_memory_tool(
        vault,
        "",
        "local",
        "",
        "mipo",
        "center.day",
        &json!({ "from": from_ms, "to": to_ms }),
        true,
    ) && let Some(day) = day_val
        && let Some(mems) = day["memories"].as_array()
    {
        for m in mems.iter().take(30) {
            matched_memories.push(json!({
                "id": m["id"],
                "title": m["title"],
                "kind": m["kind"],
                "project": m["project"],
                "summary": m["summary"],
                "updated_at": m["updated_at"],
            }));
        }
    }

    if !matched_tasks.is_empty() {
        daily_md.push_str(&format!("## 关联 MIPO 任务记录（{} 条）\n", matched_tasks.len()));
        for t in matched_tasks.iter().take(15) {
            let goal = t["goal"].as_str().unwrap_or("");
            let st = t["state"].as_str().unwrap_or("");
            let proj = t["project"].as_str().unwrap_or("");
            let br = t["branch"].as_str().unwrap_or("");
            let br_tag = if br.is_empty() { String::new() } else { format!(" · `{br}`") };
            daily_md.push_str(&format!("- [{}] {}{}: {}\n", st, proj, br_tag, goal));
        }
        daily_md.push('\n');
    }

    if grand_commits == 0 && matched_tasks.is_empty() {
        daily_md.push_str("_当前所选时间范围内暂无代码提交或任务记录。_\n");
    }
    if grand_unmerged_branches == 0 {
        checklist_md.push_str("_当前已纳管仓库中没有未合入目标基线的需求分支。_\n");
    }
    if grand_commits == 0 {
        changelog_md.push_str("_当前所选时间范围内暂无代码变更。_\n");
    }

    Ok(json!({
        "ok": true,
        "range": range_preset,
        "fromMs": from_ms,
        "toMs": to_ms,
        "authorOnly": author_only,
        "totals": {
            "repos": repo_summaries.len(),
            "commits": grand_commits,
            "filesChanged": grand_files_changed,
            "additions": grand_additions,
            "deletions": grand_deletions,
            "unmergedBranches": grand_unmerged_branches,
            "tasks": matched_tasks.len(),
            "memories": matched_memories.len(),
        },
        "repos": repo_summaries,
        "tasks": matched_tasks,
        "memories": matched_memories,
        "templates": {
            "daily_weekly": daily_md,
            "merge_checklist": checklist_md,
            "changelog": changelog_md,
        },
    }))
}

pub fn export_summary_file(params: &Value) -> Result<Value, HostError> {
    let raw_path = params
        .get("path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let content = params
        .get("content")
        .and_then(Value::as_str)
        .ok_or_else(|| HostError::new("INVALID_INPUT", "导出内容不能为空"))?;

    let target_path = if let Some(p) = raw_path {
        let cleaned = p.strip_prefix("file://").unwrap_or(p);
        PathBuf::from(cleaned)
    } else {
        let base = dirs::download_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(std::env::temp_dir);
        let ts = crate::platform_util::now_ms() / 1000;
        base.join(format!("mipo-dev-summary-{ts}.md"))
    };
    if let Some(parent) = target_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| HostError::new("EXPORT_FAILED", format!("创建目录失败: {e}")))?;
    }
    fs::write(&target_path, content.as_bytes())
        .map_err(|e| HostError::new("EXPORT_FAILED", format!("写入文件失败: {e}")))?;
    Ok(json!({
        "ok": true,
        "path": target_path.to_string_lossy(),
        "bytes": content.len(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::Vault;
    use crate::vault::crypto::SymmetricKey;
    use crate::vault::keys::KeySource;
    use std::sync::Arc;
    use tempfile::tempdir;

    fn git_ok(dir: &Path, args: &[&str]) {
        let res = run_git(dir, args);
        assert!(res.ok, "git {:?} failed: stdout={} stderr={}", args, res.stdout, res.stderr);
    }

    fn init_test_repo(dir: &Path) {
        git_ok(dir, &["init", "-b", "main"]);
        git_ok(dir, &["config", "user.name", "MIPO Tester"]);
        git_ok(dir, &["config", "user.email", "tester@mipo.local"]);
        fs::write(dir.join("README.md"), "# Base\nline1\n").unwrap();
        git_ok(dir, &["add", "-A"]);
        git_ok(dir, &["commit", "-m", "chore: initial commit"]);
        git_ok(dir, &["branch", "test"]);
    }

    fn make_vault(dir: &Path) -> SharedVault {
        let v = Arc::new(Vault::new(
            dir.join("vault-local.db"),
            KeySource::Ephemeral {
                key: SymmetricKey::random().unwrap(),
            },
        ));
        v.unlock().unwrap();
        v
    }

    #[test]
    fn multi_target_unmerged_radar_cherry_conflict_merge_undo_and_summary() {
        let tmp = tempdir().unwrap();
        let repo_dir = tmp.path().join("demo-repo");
        fs::create_dir_all(&repo_dir).unwrap();
        init_test_repo(&repo_dir);
        let vault = make_vault(tmp.path());

        // 1) Feature A: unmerged on both test and main
        git_ok(&repo_dir, &["checkout", "-b", "feat/payment-panel", "main"]);
        fs::write(repo_dir.join("payment.txt"), "alipay+wechat\n").unwrap();
        git_ok(&repo_dir, &["add", "-A"]);
        git_ok(&repo_dir, &["commit", "-m", "feat: add payment panel"]);

        // 2) Feature B: merged into `test`, NOT yet merged into `main`!
        git_ok(&repo_dir, &["checkout", "-b", "feat/resend-code", "main"]);
        fs::write(repo_dir.join("resend.txt"), "resend code\n").unwrap();
        git_ok(&repo_dir, &["add", "-A"]);
        git_ok(&repo_dir, &["commit", "-m", "feat: add resend code"]);
        git_ok(&repo_dir, &["checkout", "test"]);
        git_ok(&repo_dir, &["merge", "--no-ff", "feat/resend-code", "-m", "merge resend into test"]);

        // 3) Feature C: conflict against main on README.md
        git_ok(&repo_dir, &["checkout", "-b", "fix/readme-conflict", "main"]);
        fs::write(repo_dir.join("README.md"), "# Branch C Title\nbranch c\n").unwrap();
        git_ok(&repo_dir, &["add", "-A"]);
        git_ok(&repo_dir, &["commit", "-m", "fix: edit readme in branch c"]);

        // Advance main README.md so Feature C conflicts cleanly
        git_ok(&repo_dir, &["checkout", "main"]);
        fs::write(repo_dir.join("README.md"), "# Main New Title\nmain change\n").unwrap();
        git_ok(&repo_dir, &["add", "-A"]);
        git_ok(&repo_dir, &["commit", "-m", "docs: update readme on main"]);

        // 4) Feature D: squash-merged into main -> cherry detection should recognize it as merged into main!
        git_ok(&repo_dir, &["checkout", "-b", "feat/squashed-item", "main"]);
        fs::write(repo_dir.join("squashed.txt"), "done\n").unwrap();
        git_ok(&repo_dir, &["add", "-A"]);
        git_ok(&repo_dir, &["commit", "-m", "feat: squashed work"]);
        git_ok(&repo_dir, &["checkout", "main"]);
        git_ok(&repo_dir, &["merge", "--squash", "feat/squashed-item"]);
        git_ok(&repo_dir, &["commit", "-m", "feat: squashed work (squash)"]);

        // Register repo with dual baselines `main` + `test`
        let added = add_or_update_repo(
            &vault,
            &json!({
                "path": repo_dir.to_string_lossy(),
                "targetBranches": ["main", "test"],
            }),
        )
        .unwrap();
        assert_eq!(added["ok"], json!(true));

        // Bind Chinese requirement title to `feat/payment-panel`
        let bound = bind_branch(
            &vault,
            &json!({
                "repoPath": repo_dir.to_string_lossy(),
                "branch": "feat/payment-panel",
                "title": "后台支付渠道参数配置",
                "note": "含微信与支付宝配置",
            }),
        )
        .unwrap();
        assert_eq!(bound["ok"], json!(true));
        // Verify git native branch description was synced
        let git_desc = run_git(&repo_dir, &["config", "branch.feat/payment-panel.description"]);
        assert!(git_desc.stdout.contains("后台支付渠道参数配置"));

        // Run branch radar scan
        let scan = scan_branches(&vault, &json!({})).unwrap();
        assert_eq!(scan["ok"], json!(true));
        let branches = scan["repos"][0]["branches"].as_array().unwrap();

        let find_b = |name: &str| branches.iter().find(|b| b["branch"].as_str() == Some(name)).unwrap();

        let pay = find_b("feat/payment-panel");
        assert_eq!(pay["requirementTitle"], json!("后台支付渠道参数配置"));
        assert_eq!(pay["category"], json!("unmerged"));
        assert_eq!(pay["unmergedTargetCount"], json!(2)); // unmerged on both main & test

        let resend = find_b("feat/resend-code");
        assert_eq!(resend["category"], json!("unmerged"));
        let resend_unmerged: Vec<&str> = resend["unmergedTargets"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        assert_eq!(resend_unmerged, vec!["main"]); // merged in test, missing in main!

        let conflict_b = find_b("fix/readme-conflict");
        assert_eq!(conflict_b["category"], json!("unmerged"));
        let main_st = conflict_b["targetStatuses"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["target"] == "main")
            .unwrap();
        if main_st["conflictStatus"] != "unsupported" {
            assert_eq!(main_st["conflictStatus"], json!("conflict"));
        }

        let squashed = find_b("feat/squashed-item");
        let sq_main = squashed["targetStatuses"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["target"] == "main")
            .unwrap();
        assert_eq!(sq_main["merged"], json!(true));
        assert_eq!(sq_main["mergedByPatch"], json!(true));

        // Attempt conflicting merge -> must fail with MERGE_CONFLICT and leave main completely clean
        let conflict_err = safe_merge_branch(
            &vault,
            &json!({
                "repoPath": repo_dir.to_string_lossy(),
                "branch": "fix/readme-conflict",
                "targetBranch": "main",
            }),
        )
        .unwrap_err();
        assert_eq!(conflict_err.code, "MERGE_CONFLICT");
        assert!(run_git(&repo_dir, &["status", "--porcelain"]).stdout.trim().is_empty());

        // Safe merge `feat/payment-panel` into `main`, verify file exists, then Undo cleanly!
        let merged = safe_merge_branch(
            &vault,
            &json!({
                "repoPath": repo_dir.to_string_lossy(),
                "branch": "feat/payment-panel",
                "targetBranch": "main",
                "strategy": "no-ff",
            }),
        )
        .unwrap();
        assert_eq!(merged["ok"], json!(true));
        assert!(repo_dir.join("payment.txt").exists());

        let undone = undo_last_merge(&json!({
            "repoPath": repo_dir.to_string_lossy(),
            "targetBranch": "main",
            "mergeCommit": merged["mergeCommit"],
            "prevHead": merged["prevHead"],
        }))
        .unwrap();
        assert_eq!(undone["ok"], json!(true));
        assert!(!repo_dir.join("payment.txt").exists());

        // Build work summary across all branches -> must include commits from unmerged branches!
        let summary = build_work_summary(&vault, &json!({ "range": "today" })).unwrap();
        assert_eq!(summary["ok"], json!(true));
        assert!(summary["totals"]["commits"].as_u64().unwrap() >= 4);
        assert!(summary["templates"]["daily_weekly"]
            .as_str()
            .unwrap()
            .contains("后台支付渠道参数配置"));
        assert!(summary["templates"]["merge_checklist"]
            .as_str()
            .unwrap()
            .contains("feat/payment-panel"));
    }

    #[test]
    fn local_mcp_tools_register_radar_summary_and_task_hooks() {
        let dir = tempdir().unwrap();
        let vault = make_vault(dir.path());

        let repo_dir = dir.path().join("mcp-repo");
        fs::create_dir_all(&repo_dir).unwrap();
        assert!(run_git(&repo_dir, &["init", "-b", "main"]).ok);
        assert!(run_git(&repo_dir, &["config", "user.name", "MCP Tester"]).ok);
        assert!(run_git(&repo_dir, &["config", "user.email", "mcp@example.com"]).ok);
        fs::write(repo_dir.join("README.md"), "# mcp test\n").unwrap();
        assert!(run_git(&repo_dir, &["add", "."]).ok);
        assert!(run_git(&repo_dir, &["commit", "-m", "chore: initial"]).ok);

        assert!(run_git(&repo_dir, &["checkout", "-b", "feat/mcp-hook"]).ok);
        fs::write(repo_dir.join("hook.rs"), "pub fn hook() {}\n").unwrap();
        assert!(run_git(&repo_dir, &["add", "."]).ok);
        assert!(run_git(&repo_dir, &["commit", "-m", "feat: add hook"]).ok);

        // 1. task.begin with repo_path + branch registers branch binding
        let begin_res = crate::sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "codex",
            "task.begin",
            &json!({
                "goal": "实现 MCP 分支自动绑定",
                "project": "demo-workspace",
                "repo_path": repo_dir.to_string_lossy(),
                "branch": "feat/mcp-hook",
                "merge_targets": ["main"]
            }),
            true,
        )
        .unwrap()
        .unwrap();
        let task_id = begin_res["task_id"].as_str().unwrap().to_owned();

        // 2. task.finish updating requirement branch binding on completion
        let fin_res = crate::sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "codex",
            "task.finish",
            &json!({
                "task_id": task_id,
                "result": "passed",
                "primary": { "id": "p1", "kind": "case" },
                "repo_path": repo_dir.to_string_lossy(),
                "branch": "feat/mcp-hook"
            }),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(fin_res["finished"], json!(true));

        // 3. dev.branch_register updates explicit title & note
        let reg_res = crate::sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "codex",
            "dev.branch_register",
            &json!({
                "repo_path": repo_dir.to_string_lossy(),
                "branch": "feat/mcp-hook",
                "title": "MCP 分支雷达自动绑定需求",
                "note": "验证后合入 main"
            }),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(reg_res["ok"], json!(true));

        // 4. dev.unmerged_radar surfaces feat/mcp-hook with registered title
        let radar_res = crate::sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "codex",
            "dev.unmerged_radar",
            &json!({ "repo_path": repo_dir.to_string_lossy() }),
            true,
        )
        .unwrap()
        .unwrap();
        let branches = radar_res["repos"][0]["branches"].as_array().unwrap();
        let hook_b = branches.iter().find(|b| b["branch"] == "feat/mcp-hook").unwrap();
        assert_eq!(hook_b["requirementTitle"], json!("MCP 分支雷达自动绑定需求"));
        assert_eq!(hook_b["category"], json!("unmerged"));

        // 5. dev.work_summary summarizes commits and completed task
        let sum_res = crate::sync::local_mcp::execute_local_memory_tool(
            &vault,
            "",
            "local",
            "dev-1",
            "codex",
            "dev.work_summary",
            &json!({ "repo_path": repo_dir.to_string_lossy(), "range": "today" }),
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(sum_res["ok"], json!(true));
        assert!(sum_res["totals"]["commits"].as_u64().unwrap() >= 2);
        assert!(sum_res["templates"]["merge_checklist"]
            .as_str()
            .unwrap()
            .contains("MCP 分支雷达自动绑定需求"));
    }

    #[test]
    fn parses_and_normalizes_all_windows_wsl_repo_path_variants() {
        let variants = [
            r"\\wsl.localhost\Ubuntu-24.04\home\dev\demoapp",
            r"\\wsl$\ubuntu-24.04\home\dev\demoapp\",
            r"\\wsl\Ubuntu-24.04\home\dev\demoapp",
            r"\\?\UNC\wsl.localhost\Ubuntu-24.04\home\dev\demoapp",
            "file://wsl.localhost/Ubuntu-24.04/home/dev/demoapp",
            "file:////wsl.localhost/Ubuntu-24.04/home/dev/demoapp",
            r"file:\\wsl.localhost\Ubuntu-24.04\home\dev\demoapp",
            "file://wsl%24/Ubuntu-24.04/home/dev/demoapp",
            "wsl.localhost/Ubuntu-24.04/home/dev/demoapp",
            "wsl://Ubuntu-24.04/home/dev/demoapp",
            "Ubuntu-24.04:/home/dev/demoapp",
        ];
        let base_id = repo_id_for_path(variants[0]);
        for v in variants {
            let parsed = parse_wsl_repo_path(v).unwrap_or_else(|| panic!("failed to parse {v}"));
            assert!(parsed.distro.eq_ignore_ascii_case("Ubuntu-24.04"));
            assert_eq!(parsed.linux_path, "/home/dev/demoapp");
            assert_eq!(repo_id_for_path(v), base_id, "repo_id mismatch for {v}");
            assert_eq!(extract_repo_name(v), "demoapp");
        }
        let encoded = parse_wsl_repo_path("file://wsl%24/Ubuntu-24.04/home/dev/My%20Repo/%E4%B8%AD%E6%96%87").unwrap();
        assert_eq!(encoded.distro, "Ubuntu-24.04");
        assert_eq!(encoded.linux_path, "/home/dev/My Repo/中文");

        assert_eq!(
            format_wsl_unc_path("Ubuntu-24.04", "/home/dev/demoapp"),
            r"\\wsl.localhost\Ubuntu-24.04\home\dev\demoapp"
        );
        assert!(parse_wsl_repo_path(r"C:\Users\dev\demoapp").is_none());
        assert_eq!(
            translate_wsl_mnt_drive_path("/mnt/d/work/repo").as_deref(),
            Some("D:/work/repo")
        );
        assert!(translate_wsl_mnt_drive_path("/home/dev/repo").is_none());

        let mut utf16 = vec![0xFFu8, 0xFE];
        for line in "Ubuntu-24.04\r\ndocker-desktop\r\nDebian\r\n".encode_utf16() {
            utf16.extend_from_slice(&line.to_le_bytes());
        }
        assert_eq!(
            parse_wsl_list_output(&utf16),
            vec!["Ubuntu-24.04".to_owned(), "Debian".to_owned()]
        );
    }

    #[test]
    fn add_or_update_repo_accepts_dot_git_dir_and_parent_workspace_folder() {
        let dir = tempdir().unwrap();
        let vault = make_vault(dir.path());
        let workspace = dir.path().join("workspace");
        let repo_alpha = workspace.join("repo-alpha");
        let repo_beta = workspace.join("repo-beta");
        fs::create_dir_all(&repo_alpha).unwrap();
        fs::create_dir_all(&repo_beta).unwrap();

        for repo in [&repo_alpha, &repo_beta] {
            assert!(run_git(repo, &["init", "-b", "main"]).ok);
            assert!(run_git(repo, &["config", "user.name", "Tester"]).ok);
            assert!(run_git(repo, &["config", "user.email", "t@example.com"]).ok);
            fs::write(repo.join("README.md"), "# test\n").unwrap();
            assert!(run_git(repo, &["add", "."]).ok);
            assert!(run_git(repo, &["commit", "-m", "init"]).ok);
        }

        // Selecting `.git` directory directly must resolve cleanly to repo_alpha
        let resolved_alpha = resolve_git_repo_root(&repo_alpha.join(".git").to_string_lossy()).unwrap();
        assert_eq!(
            fs::canonicalize(&resolved_alpha).unwrap(),
            fs::canonicalize(&repo_alpha).unwrap()
        );

        // Selecting parent workspace folder must auto-import both child repos
        let batch_res = add_or_update_repo(
            &vault,
            &json!({ "path": workspace.to_string_lossy() }),
        )
        .unwrap();
        assert_eq!(batch_res["ok"], json!(true));
        assert_eq!(batch_res["addedCount"], json!(2));
        let listed = batch_res["repos"].as_array().unwrap();
        assert_eq!(listed.len(), 2);
        let names: HashSet<&str> = listed.iter().filter_map(|r| r["name"].as_str()).collect();
        assert!(names.contains("repo-alpha"));
        assert!(names.contains("repo-beta"));

        // Verify git format strings never contain raw 0x1F control bytes in argv
        // (wsl.exe on Windows drops raw control bytes, so %1f / %x1f must be used instead).
        let ref_fmt = for_each_branch_format_arg();
        assert!(!ref_fmt.contains(FIELD_SEP) && ref_fmt.contains(GIT_REF_FMT_SEP));
        for arg in [
            short_log_format_arg(),
            detail_log_format_arg(),
            summary_log_format_arg(),
        ] {
            assert!(!arg.contains(FIELD_SEP), "format arg must not contain raw 0x1f byte: {arg}");
            assert!(arg.contains(GIT_FMT_SEP), "format arg must use %x1f placeholder: {arg}");
        }

        // Verify scan_branches actually scans branches (regression guard for 0-branch bug)
        let scanned = scan_branches(&vault, &json!({})).unwrap();
        assert_eq!(scanned["ok"], json!(true));
        assert!(scanned["totals"]["branches"].as_u64().unwrap_or(0) >= 2);
        assert!(scanned["scanErrors"].as_array().unwrap().is_empty());
    }

    #[test]
    fn builds_direct_wsl_git_exec_args_and_decodes_mixed_utf16_stderr() {
        let wsl = WslRepoPath {
            distro: "Ubuntu-22.04".to_owned(),
            linux_path: "/home/wwwroot/adc message".to_owned(),
        };
        let fmt_arg = for_each_branch_format_arg();
        let built = build_wsl_git_exec_args(&wsl, &["for-each-ref", "refs/heads", &fmt_arg]);
        assert_eq!(built[0], "-d");
        assert_eq!(built[1], "Ubuntu-22.04");
        assert_eq!(built[2], "--exec");
        assert_eq!(built[3], "env");
        assert!(built.contains(&fmt_arg));
        assert!(built.contains(&"/home/wwwroot/adc message".to_owned()));

        let mut mixed = Vec::new();
        for ch in "wsl: 检测到 localhost 代理配置，但未镜像到 WSL。NAT 模式下的 WSL 不支持 localhost 代理。\r\n"
            .encode_utf16()
        {
            mixed.extend_from_slice(&ch.to_le_bytes());
        }
        mixed.extend_from_slice(b"fatal: not a git repository\n");
        let decoded = decode_wsl_mixed_output(&mixed);
        assert!(decoded.contains("NAT 模式下的 WSL 不支持 localhost 代理"), "got {decoded}");
        assert!(decoded.contains("fatal: not a git repository"), "got {decoded}");

        let cleaned = clean_wsl_stderr(&mixed);
        assert_eq!(cleaned, "fatal: not a git repository");

        let mut en_only = Vec::new();
        for ch in "wsl: A localhost proxy configuration was detected but not mirrored into WSL. WSL in NAT mode does not support localhost proxies.\r\n"
            .encode_utf16()
        {
            en_only.extend_from_slice(&ch.to_le_bytes());
        }
        assert_eq!(clean_wsl_stderr(&en_only), "");
    }
}
