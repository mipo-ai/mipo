//! Git Worktree isolation & structured Diff inspection for MIPO Remote v3.
//!
//! Runs directly inside `mipo-ai-host` with zero extra crate dependencies,
//! enabling parallel isolated AI Agent tasks (inspired by Argus & Orca) and
//! low-bandwidth remote Diff review + safe merge/cleanup from desktop or mobile PWA.

use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const DEFAULT_MAX_DIFF_BYTES: usize = 200 * 1024;
const HARD_MAX_DIFF_BYTES: usize = 512 * 1024;

#[derive(Clone, Debug)]
struct GitOutput {
    ok: bool,
    stdout: String,
    stderr: String,
}

fn run_git(dir: &Path, args: &[&str]) -> GitOutput {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(dir).args(args);
    cmd.env("GIT_TERMINAL_PROMPT", "0");
    cmd.env("LC_ALL", "C");
    super::hide_console_window(&mut cmd);
    match cmd.output() {
        Ok(out) => GitOutput {
            ok: out.status.success(),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        },
        Err(e) => GitOutput {
            ok: false,
            stdout: String::new(),
            stderr: format!("无法执行 git: {e}"),
        },
    }
}

fn resolve_repo_root(dir_str: &str) -> Option<PathBuf> {
    let trimmed = dir_str.trim();
    if trimmed.is_empty() {
        return None;
    }
    let p = Path::new(trimmed);
    if !p.exists() {
        return None;
    }
    let check_dir = if p.is_file() { p.parent()? } else { p };
    let res = run_git(check_dir, &["rev-parse", "--show-toplevel"]);
    if !res.ok {
        return None;
    }
    let root = res.stdout.trim();
    if root.is_empty() {
        None
    } else {
        Some(PathBuf::from(root))
    }
}

fn current_branch(dir: &Path) -> String {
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

fn sanitize_slug(raw: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in raw.trim().chars() {
        let low = ch.to_ascii_lowercase();
        if low.is_ascii_alphanumeric() || low == '_' {
            out.push(low);
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
        if out.len() >= 28 {
            break;
        }
    }
    let trimmed = out.trim_matches('-').to_owned();
    if trimmed.is_empty() {
        format!("task-{}", (crate::api::now_ms() / 1000) % 100_000)
    } else {
        trimmed
    }
}

fn short_suffix() -> String {
    let ms = crate::api::now_ms() as u64;
    format!("{:04x}", (ms ^ (ms >> 16)) & 0xffff)
}

fn parse_numstat(raw: &str, out: &mut HashMap<String, (u64, u64)>) {
    for line in raw.lines() {
        let mut parts = line.splitn(3, '\t');
        let (Some(a), Some(d), Some(path)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let add = a.trim().parse::<u64>().unwrap_or(0);
        let del = d.trim().parse::<u64>().unwrap_or(0);
        let entry = out.entry(path.trim().to_owned()).or_insert((0, 0));
        entry.0 = entry.0.saturating_add(add);
        entry.1 = entry.1.saturating_add(del);
    }
}

fn parse_porcelain_worktrees(repo_root: &Path) -> Vec<Value> {
    let res = run_git(repo_root, &["worktree", "list", "--porcelain"]);
    if !res.ok {
        return Vec::new();
    }
    let mut blocks: Vec<Vec<&str>> = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    for line in res.stdout.lines() {
        if line.trim().is_empty() {
            if !current.is_empty() {
                blocks.push(current);
                current = Vec::new();
            }
        } else {
            current.push(line);
        }
    }
    if !current.is_empty() {
        blocks.push(current);
    }

    let mut out = Vec::new();
    for (idx, blk) in blocks.iter().enumerate() {
        let mut wt_path = String::new();
        let mut head = String::new();
        let mut branch = String::new();
        let mut bare = false;
        let mut locked = false;
        let mut prunable = false;
        for line in blk {
            if let Some(p) = line.strip_prefix("worktree ") {
                wt_path = p.trim().to_owned();
            } else if let Some(h) = line.strip_prefix("HEAD ") {
                head = h.trim().chars().take(8).collect();
            } else if let Some(b) = line.strip_prefix("branch ") {
                let raw_b = b.trim();
                branch = raw_b
                    .strip_prefix("refs/heads/")
                    .unwrap_or(raw_b)
                    .to_owned();
            } else if *line == "bare" {
                bare = true;
            } else if line.starts_with("locked") {
                locked = true;
            } else if line.starts_with("prunable") {
                prunable = true;
            }
        }
        if wt_path.is_empty() {
            continue;
        }
        let is_main = idx == 0;
        let is_mipo_managed = !is_main
            && (branch.starts_with("mipo/")
                || wt_path.contains(".mipo-worktrees"));
        let dirty_count = if !bare && Path::new(&wt_path).is_dir() {
            let st = run_git(Path::new(&wt_path), &["status", "--porcelain=v1"]);
            if st.ok {
                st.stdout.lines().filter(|l| !l.trim().is_empty()).count()
            } else {
                0
            }
        } else {
            0
        };
        let label = Path::new(&wt_path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&wt_path)
            .to_owned();
        out.push(json!({
            "path": wt_path,
            "label": label,
            "head": head,
            "branch": if branch.is_empty() { format!("detached@{head}") } else { branch },
            "isMain": is_main,
            "isMipoManaged": is_mipo_managed,
            "bare": bare,
            "locked": locked,
            "prunable": prunable,
            "dirtyCount": dirty_count,
        }));
    }
    out
}

fn normalize_path_key(p: &str) -> String {
    fs::canonicalize(p)
        .map(|c| c.to_string_lossy().into_owned())
        .unwrap_or_else(|_| p.trim().trim_end_matches(['/', '\\']).to_owned())
}

fn dir_from_payload(payload: &Value) -> &str {
    payload["projectDir"]
        .as_str()
        .or_else(|| payload["cwd"].as_str())
        .or_else(|| payload["path"].as_str())
        .unwrap_or("")
        .trim()
}

pub fn git_status(payload: &Value) -> Value {
    let dir_str = dir_from_payload(payload);
    let Some(root) = resolve_repo_root(dir_str) else {
        return json!({
            "ok": true,
            "isGitRepo": false,
            "projectDir": dir_str,
            "branch": "",
            "files": [],
            "worktrees": [],
            "message": "当前目录不是 Git 仓库",
        });
    };

    let branch = current_branch(&root);
    let st = run_git(&root, &["status", "--porcelain=v1", "-uall"]);
    if !st.ok {
        return json!({
            "ok": false,
            "errorCode": "GIT_STATUS_FAILED",
            "message": format!("读取 Git 状态失败: {}", st.stderr.trim()),
        });
    }

    let mut stats: HashMap<String, (u64, u64)> = HashMap::new();
    let unstaged_ns = run_git(&root, &["diff", "--numstat"]);
    if unstaged_ns.ok {
        parse_numstat(&unstaged_ns.stdout, &mut stats);
    }
    let staged_ns = run_git(&root, &["diff", "--cached", "--numstat"]);
    if staged_ns.ok {
        parse_numstat(&staged_ns.stdout, &mut stats);
    }

    let mut files = Vec::new();
    let mut staged_count = 0usize;
    let mut modified_count = 0usize;
    let mut untracked_count = 0usize;
    let mut total_additions = 0u64;
    let mut total_deletions = 0u64;

    for line in st.stdout.lines() {
        if line.len() < 4 {
            continue;
        }
        let bytes = line.as_bytes();
        let x = bytes[0] as char;
        let y = bytes[1] as char;
        let raw_path = line[3..].trim();
        let clean_path = raw_path
            .split(" -> ")
            .last()
            .unwrap_or(raw_path)
            .trim_matches('"')
            .to_owned();
        let untracked = x == '?' && y == '?';
        let staged = !untracked && x != ' ';
        let unstaged = !untracked && y != ' ';
        if untracked {
            untracked_count += 1;
        } else {
            if staged {
                staged_count += 1;
            }
            if unstaged {
                modified_count += 1;
            }
        }
        let (add, del) = stats.get(&clean_path).copied().unwrap_or((0, 0));
        total_additions = total_additions.saturating_add(add);
        total_deletions = total_deletions.saturating_add(del);
        let status_label = if untracked {
            "untracked"
        } else if x == 'A' || y == 'A' {
            "added"
        } else if x == 'D' || y == 'D' {
            "deleted"
        } else if x == 'R' || y == 'R' {
            "renamed"
        } else {
            "modified"
        };
        files.push(json!({
            "path": clean_path,
            "code": format!("{x}{y}").trim().to_owned(),
            "status": status_label,
            "staged": staged,
            "unstaged": unstaged,
            "untracked": untracked,
            "additions": add,
            "deletions": del,
        }));
    }

    let worktrees = parse_porcelain_worktrees(&root);
    json!({
        "ok": true,
        "isGitRepo": true,
        "repoRoot": root.to_string_lossy(),
        "projectDir": dir_str,
        "branch": branch,
        "stagedCount": staged_count,
        "modifiedCount": modified_count,
        "untrackedCount": untracked_count,
        "totalChanged": files.len(),
        "totalAdditions": total_additions,
        "totalDeletions": total_deletions,
        "files": files,
        "worktrees": worktrees,
    })
}

pub fn git_diff(payload: &Value) -> Value {
    let dir_str = dir_from_payload(payload);
    let Some(root) = resolve_repo_root(dir_str) else {
        return json!({
            "ok": false,
            "errorCode": "NOT_A_GIT_REPO",
            "message": "当前目录不是 Git 仓库",
        });
    };

    let file_filter = payload["file"].as_str().unwrap_or("").trim();
    let staged_only = payload["staged"].as_bool().unwrap_or(false);
    let base_branch = payload["baseBranch"].as_str().unwrap_or("").trim();
    let max_bytes = (payload["maxBytes"].as_u64().unwrap_or(DEFAULT_MAX_DIFF_BYTES as u64) as usize)
        .clamp(4096, HARD_MAX_DIFF_BYTES);

    let mut diff_text = String::new();
    let mut stats: HashMap<String, (u64, u64)> = HashMap::new();

    if !base_branch.is_empty() {
        let range = format!("{base_branch}...HEAD");
        let mut args = vec!["diff", "--no-color", "--unified=3", range.as_str()];
        if !file_filter.is_empty() {
            args.push("--");
            args.push(file_filter);
        }
        let d = run_git(&root, &args);
        if d.ok {
            diff_text.push_str(&d.stdout);
        }
        let ns = run_git(&root, &["diff", "--numstat", range.as_str()]);
        if ns.ok {
            parse_numstat(&ns.stdout, &mut stats);
        }
    } else if staged_only {
        let mut args = vec!["diff", "--cached", "--no-color", "--unified=3"];
        if !file_filter.is_empty() {
            args.push("--");
            args.push(file_filter);
        }
        let d = run_git(&root, &args);
        if d.ok {
            diff_text.push_str(&d.stdout);
        }
        let ns = run_git(&root, &["diff", "--cached", "--numstat"]);
        if ns.ok {
            parse_numstat(&ns.stdout, &mut stats);
        }
    } else {
        // Combine staged + unstaged diff against HEAD when HEAD exists, otherwise separate
        let has_head = run_git(&root, &["rev-parse", "--verify", "HEAD"]).ok;
        if has_head {
            let mut args = vec!["diff", "HEAD", "--no-color", "--unified=3"];
            if !file_filter.is_empty() {
                args.push("--");
                args.push(file_filter);
            }
            let d = run_git(&root, &args);
            if d.ok {
                diff_text.push_str(&d.stdout);
            }
            let ns = run_git(&root, &["diff", "HEAD", "--numstat"]);
            if ns.ok {
                parse_numstat(&ns.stdout, &mut stats);
            }
        } else {
            let mut args = vec!["diff", "--cached", "--no-color", "--unified=3"];
            if !file_filter.is_empty() {
                args.push("--");
                args.push(file_filter);
            }
            let d = run_git(&root, &args);
            if d.ok {
                diff_text.push_str(&d.stdout);
            }
        }
    }

    // If a specific untracked file was requested and diff_text is empty, preview its lines as +added
    if diff_text.trim().is_empty() && !file_filter.is_empty() {
        let full = root.join(file_filter);
        if full.is_file()
            && let Ok(bytes) = fs::read(&full)
            && bytes.len() <= 64 * 1024
            && !bytes.contains(&0)
        {
            let content = String::from_utf8_lossy(&bytes);
            diff_text.push_str(&format!("--- /dev/null\n+++ b/{file_filter}\n@@ -0,0 +1,{} @@\n", content.lines().count()));
            for line in content.lines() {
                diff_text.push('+');
                diff_text.push_str(line);
                diff_text.push('\n');
            }
        }
    }

    let mut truncated = false;
    if diff_text.len() > max_bytes {
        let mut end = max_bytes;
        while end > 0 && !diff_text.is_char_boundary(end) {
            end -= 1;
        }
        diff_text.truncate(end);
        diff_text.push_str("\n... (Diff 内容较长，已按低带宽上限截断，可点击单个文件查看完整 Diff)\n");
        truncated = true;
    }

    let mut total_additions = 0u64;
    let mut total_deletions = 0u64;
    for (a, d) in stats.values() {
        total_additions = total_additions.saturating_add(*a);
        total_deletions = total_deletions.saturating_add(*d);
    }

    json!({
        "ok": true,
        "repoRoot": root.to_string_lossy(),
        "branch": current_branch(&root),
        "file": file_filter,
        "baseBranch": base_branch,
        "staged": staged_only,
        "diff": diff_text,
        "truncated": truncated,
        "totalAdditions": total_additions,
        "totalDeletions": total_deletions,
        "bytes": diff_text.len(),
    })
}

pub fn worktree_list(payload: &Value) -> Value {
    let dir_str = dir_from_payload(payload);
    let Some(root) = resolve_repo_root(dir_str) else {
        return json!({
            "ok": true,
            "isGitRepo": false,
            "worktrees": [],
            "message": "当前目录不是 Git 仓库",
        });
    };
    let worktrees = parse_porcelain_worktrees(&root);
    json!({
        "ok": true,
        "isGitRepo": true,
        "repoRoot": root.to_string_lossy(),
        "branch": current_branch(&root),
        "worktrees": worktrees,
    })
}

pub fn worktree_create(payload: &Value) -> Value {
    let dir_str = dir_from_payload(payload);
    let Some(root) = resolve_repo_root(dir_str) else {
        return json!({
            "ok": false,
            "errorCode": "NOT_A_GIT_REPO",
            "message": "请先选择有效的 Git 仓库目录再创建隔离 Worktree",
        });
    };

    let raw_name = payload["name"].as_str().unwrap_or("");
    let base_branch = payload["baseBranch"].as_str().unwrap_or("").trim();
    let slug = sanitize_slug(raw_name);
    let suffix = short_suffix();
    let branch = format!("mipo/{slug}-{suffix}");

    let repo_name = root
        .file_name()
        .and_then(|n| n.to_str())
        .map(sanitize_slug)
        .unwrap_or_else(|| "repo".to_owned());
    let parent = root.parent().unwrap_or(&root);
    let container = parent.join(".mipo-worktrees");
    if let Err(e) = fs::create_dir_all(&container) {
        return json!({
            "ok": false,
            "errorCode": "WORKTREE_DIR_FAILED",
            "message": format!("创建 Worktree 目录失败: {e}"),
        });
    }
    let wt_path = container.join(format!("{repo_name}-{slug}-{suffix}"));
    let wt_path_str = wt_path.to_string_lossy().into_owned();

    let mut args = vec!["worktree", "add", "-b", branch.as_str(), wt_path_str.as_str()];
    if !base_branch.is_empty() {
        args.push(base_branch);
    }
    let res = run_git(&root, &args);
    if !res.ok {
        return json!({
            "ok": false,
            "errorCode": "WORKTREE_CREATE_FAILED",
            "message": format!("创建隔离 Worktree 失败: {}", res.stderr.trim()),
        });
    }

    let canonical_wt = fs::canonicalize(&wt_path)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or(wt_path_str);
    let worktrees = parse_porcelain_worktrees(&root);
    json!({
        "ok": true,
        "path": canonical_wt,
        "branch": branch,
        "baseBranch": if base_branch.is_empty() { current_branch(&root) } else { base_branch.to_owned() },
        "repoRoot": root.to_string_lossy(),
        "worktrees": worktrees,
    })
}

pub fn worktree_remove(payload: &Value) -> Value {
    let dir_str = dir_from_payload(payload);
    let target_wt = payload["worktreePath"]
        .as_str()
        .or_else(|| payload["targetPath"].as_str())
        .unwrap_or("")
        .trim();
    if target_wt.is_empty() {
        return json!({
            "ok": false,
            "errorCode": "INVALID_WORKTREE",
            "message": "缺少 worktreePath 参数",
        });
    }
    let anchor = if !dir_str.is_empty() { dir_str } else { target_wt };
    let Some(root) = resolve_repo_root(anchor) else {
        return json!({
            "ok": false,
            "errorCode": "NOT_A_GIT_REPO",
            "message": "当前目录不是 Git 仓库",
        });
    };

    let worktrees = parse_porcelain_worktrees(&root);
    let target_key = normalize_path_key(target_wt);
    let Some(matched) = worktrees
        .iter()
        .find(|w| normalize_path_key(w["path"].as_str().unwrap_or("")) == target_key)
    else {
        return json!({
            "ok": false,
            "errorCode": "WORKTREE_NOT_FOUND",
            "message": "未在 Git Worktree 列表中找到目标目录",
        });
    };
    if matched["isMain"].as_bool().unwrap_or(false) {
        return json!({
            "ok": false,
            "errorCode": "CANNOT_REMOVE_MAIN",
            "message": "不能移除主仓库工作区",
        });
    }

    let main_root = worktrees
        .iter()
        .find(|w| w["isMain"].as_bool().unwrap_or(false))
        .and_then(|w| w["path"].as_str())
        .map(PathBuf::from)
        .unwrap_or_else(|| root.clone());
    let wt_actual_path = matched["path"].as_str().unwrap_or(target_wt).to_owned();
    let wt_branch = matched["branch"].as_str().unwrap_or("").to_owned();
    let force = payload["force"].as_bool().unwrap_or(false);
    let delete_branch = payload["deleteBranch"].as_bool().unwrap_or(true);

    let mut args = vec!["worktree", "remove"];
    if force {
        args.push("--force");
    }
    args.push(wt_actual_path.as_str());
    let rm = run_git(&main_root, &args);
    if !rm.ok {
        return json!({
            "ok": false,
            "errorCode": "WORKTREE_REMOVE_FAILED",
            "message": format!("移除 Worktree 失败（如有未提交更改可勾选强制移除）: {}", rm.stderr.trim()),
        });
    }

    let mut removed_branch = String::new();
    if delete_branch && wt_branch.starts_with("mipo/") {
        let flag = if force { "-D" } else { "-d" };
        if run_git(&main_root, &["branch", flag, wt_branch.as_str()]).ok {
            removed_branch = wt_branch;
        }
    }

    let updated = parse_porcelain_worktrees(&main_root);
    json!({
        "ok": true,
        "removedPath": wt_actual_path,
        "removedBranch": removed_branch,
        "mainRoot": main_root.to_string_lossy(),
        "worktrees": updated,
    })
}

pub fn worktree_merge(payload: &Value) -> Value {
    let dir_str = dir_from_payload(payload);
    let target_wt = payload["worktreePath"]
        .as_str()
        .or_else(|| payload["targetPath"].as_str())
        .unwrap_or(dir_str)
        .trim();
    if target_wt.is_empty() {
        return json!({
            "ok": false,
            "errorCode": "INVALID_WORKTREE",
            "message": "缺少要合并的 Worktree 路径",
        });
    }
    let anchor = if !dir_str.is_empty() { dir_str } else { target_wt };
    let Some(root) = resolve_repo_root(anchor) else {
        return json!({
            "ok": false,
            "errorCode": "NOT_A_GIT_REPO",
            "message": "当前目录不是 Git 仓库",
        });
    };

    let worktrees = parse_porcelain_worktrees(&root);
    let target_key = normalize_path_key(target_wt);
    let Some(matched) = worktrees
        .iter()
        .find(|w| normalize_path_key(w["path"].as_str().unwrap_or("")) == target_key)
    else {
        return json!({
            "ok": false,
            "errorCode": "WORKTREE_NOT_FOUND",
            "message": "未找到对应的 Worktree",
        });
    };
    if matched["isMain"].as_bool().unwrap_or(false) {
        return json!({
            "ok": false,
            "errorCode": "ALREADY_MAIN",
            "message": "当前已是主工作区，无需合并",
        });
    }

    let Some(main_wt) = worktrees
        .iter()
        .find(|w| w["isMain"].as_bool().unwrap_or(false))
    else {
        return json!({
            "ok": false,
            "errorCode": "MAIN_WORKTREE_MISSING",
            "message": "未找到主工作区",
        });
    };
    let main_root = PathBuf::from(main_wt["path"].as_str().unwrap_or(""));
    let main_branch = current_branch(&main_root);
    let wt_path = PathBuf::from(matched["path"].as_str().unwrap_or(target_wt));
    let wt_branch = matched["branch"].as_str().unwrap_or("").to_owned();
    if wt_branch.is_empty() || wt_branch.starts_with("detached@") {
        return json!({
            "ok": false,
            "errorCode": "DETACHED_HEAD",
            "message": "该 Worktree 处于 detached HEAD 状态，请先切到分支后再合并",
        });
    }

    // Refuse if main worktree has uncommitted tracked changes
    let main_dirty = run_git(&main_root, &["status", "--porcelain=v1", "-uno"]);
    if main_dirty.ok && !main_dirty.stdout.trim().is_empty() {
        return json!({
            "ok": false,
            "errorCode": "MAIN_DIRTY",
            "message": "主工作区存在未提交改动，请先提交或暂存主工作区改动后再合并",
        });
    }

    // Auto-commit uncommitted worktree changes when requested (default true)
    let auto_commit = payload["autoCommit"].as_bool().unwrap_or(true);
    let commit_msg = payload["commitMessage"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("mipo: apply remote agent worktree changes");
    let wt_dirty = run_git(&wt_path, &["status", "--porcelain=v1"]);
    let mut auto_committed = false;
    if wt_dirty.ok && !wt_dirty.stdout.trim().is_empty() {
        if !auto_commit {
            return json!({
                "ok": false,
                "errorCode": "WORKTREE_DIRTY",
                "message": "该 Worktree 还有未提交的更改，请先提交或启用自动提交",
            });
        }
        let add = run_git(&wt_path, &["add", "-A"]);
        if !add.ok {
            return json!({
                "ok": false,
                "errorCode": "GIT_ADD_FAILED",
                "message": format!("暂存 Worktree 更改失败: {}", add.stderr.trim()),
            });
        }
        let commit = run_git(&wt_path, &["commit", "-m", commit_msg]);
        if !commit.ok {
            return json!({
                "ok": false,
                "errorCode": "GIT_COMMIT_FAILED",
                "message": format!("提交 Worktree 更改失败: {}", commit.stderr.trim()),
            });
        }
        auto_committed = true;
    }

    let merge_msg = format!("Merge worktree branch '{wt_branch}' into {main_branch}");
    let merge = run_git(
        &main_root,
        &["merge", "--no-ff", wt_branch.as_str(), "-m", merge_msg.as_str()],
    );
    if !merge.ok {
        let _ = run_git(&main_root, &["merge", "--abort"]);
        return json!({
            "ok": false,
            "errorCode": "MERGE_CONFLICT",
            "message": format!("合并到 {main_branch} 存在冲突，已自动回滚主工作区: {}", merge.stderr.trim()),
        });
    }

    let remove_after = payload["removeAfterMerge"].as_bool().unwrap_or(false);
    let mut removed = false;
    if remove_after {
        let rm = worktree_remove(&json!({
            "projectDir": main_root.to_string_lossy(),
            "worktreePath": wt_path.to_string_lossy(),
            "force": false,
            "deleteBranch": true,
        }));
        removed = rm["ok"].as_bool().unwrap_or(false);
    }

    let updated = parse_porcelain_worktrees(&main_root);
    json!({
        "ok": true,
        "mergedBranch": wt_branch,
        "targetBranch": main_branch,
        "mainRoot": main_root.to_string_lossy(),
        "autoCommitted": auto_committed,
        "removedAfterMerge": removed,
        "worktrees": updated,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn worktree_lifecycle_status_diff_merge_and_remove() {
        let tmp = TempDir::new().expect("tempdir");
        let repo = tmp.path().join("demo-repo");
        fs::create_dir_all(&repo).unwrap();

        assert!(run_git(&repo, &["init", "-b", "main"]).ok);
        assert!(run_git(&repo, &["config", "user.email", "test@mipo.local"]).ok);
        assert!(run_git(&repo, &["config", "user.name", "MIPO Test"]).ok);
        fs::write(repo.join("hello.txt"), "line1\nline2\n").unwrap();
        assert!(run_git(&repo, &["add", "-A"]).ok);
        assert!(run_git(&repo, &["commit", "-m", "init"]).ok);

        // 1. Create isolated worktree
        let created = worktree_create(&json!({
            "projectDir": repo.to_string_lossy(),
            "name": "feat auth",
        }));
        assert_eq!(created["ok"], true, "create failed: {created}");
        let wt_path = created["path"].as_str().unwrap().to_owned();
        let wt_branch = created["branch"].as_str().unwrap().to_owned();
        assert!(wt_branch.starts_with("mipo/feat-auth-"));

        // 2. Edit inside worktree and verify status + diff
        fs::write(Path::new(&wt_path).join("hello.txt"), "line1\nline2-edited\nline3\n").unwrap();
        let st = git_status(&json!({ "projectDir": wt_path }));
        assert_eq!(st["ok"], true);
        assert_eq!(st["isGitRepo"], true);
        assert_eq!(st["totalChanged"], 1);
        assert!(st["worktrees"].as_array().unwrap().len() >= 2);

        let df = git_diff(&json!({ "projectDir": wt_path }));
        assert_eq!(df["ok"], true);
        assert!(df["diff"].as_str().unwrap().contains("+line2-edited"));

        // 3. Merge worktree cleanly back into main and remove it
        let merged = worktree_merge(&json!({
            "projectDir": repo.to_string_lossy(),
            "worktreePath": wt_path,
            "commitMessage": "test edit",
            "removeAfterMerge": true,
        }));
        assert_eq!(merged["ok"], true, "merge failed: {merged}");
        assert_eq!(merged["autoCommitted"], true);
        assert_eq!(merged["removedAfterMerge"], true);
        assert_eq!(
            fs::read_to_string(repo.join("hello.txt")).unwrap(),
            "line1\nline2-edited\nline3\n"
        );
    }
}
