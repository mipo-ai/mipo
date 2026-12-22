//! Cross-platform OS primitives, safe subprocess execution, process metrics, and canonical path guards.

use mipo_sidecar_rpc::hide_console_window;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

pub fn host_os_name() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else {
        "linux"
    }
}

pub fn host_arch_name() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x64"
    }
}

#[allow(dead_code)]
pub fn host_platform_triple() -> String {
    format!("{}-{}", host_os_name(), host_arch_name())
}

pub fn command_hidden(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut cmd = Command::new(program);
    hide_console_window(&mut cmd);
    cmd
}

pub fn is_pid_alive(pid: u32) -> bool {
    if pid <= 1 {
        return false;
    }
    #[cfg(unix)]
    {
        command_hidden("/bin/kill")
            .args(["-0", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }
    #[cfg(windows)]
    {
        let out = command_hidden("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
            .output();
        let Ok(out) = out else {
            return false;
        };
        let text = String::from_utf8_lossy(&out.stdout);
        text.contains(&format!("\"{pid}\""))
    }
}

pub fn graceful_stop_pid(pid: u32) -> Result<(), String> {
    if pid <= 1 || pid == std::process::id() {
        return Err("Refusing to stop protected or invalid PID".into());
    }
    #[cfg(unix)]
    {
        let _ = command_hidden("/bin/kill")
            .args(["-TERM", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        for _ in 0..20 {
            if !is_pid_alive(pid) {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(100));
        }
        let _ = command_hidden("/bin/kill")
            .args(["-KILL", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        thread::sleep(Duration::from_millis(100));
        if is_pid_alive(pid) {
            return Err(format!("Process {pid} did not terminate after SIGKILL"));
        }
        Ok(())
    }
    #[cfg(windows)]
    {
        let _ = command_hidden("taskkill")
            .args(["/PID", &pid.to_string(), "/T"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        for _ in 0..15 {
            if !is_pid_alive(pid) {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(100));
        }
        let status = command_hidden("taskkill")
            .args(["/F", "/T", "/PID", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| e.to_string())?;
        if status.success() || !is_pid_alive(pid) {
            Ok(())
        } else {
            Err(format!("Failed to stop PID {pid}"))
        }
    }
}

pub fn force_kill_pid(pid: u32) -> Result<(), String> {
    if pid <= 1 || pid == std::process::id() {
        return Err("Refusing to terminate protected PID".into());
    }
    #[cfg(unix)]
    {
        let _ = command_hidden("/bin/kill")
            .args(["-TERM", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        thread::sleep(Duration::from_millis(150));
        if is_pid_alive(pid) {
            let _ = command_hidden("/bin/kill")
                .args(["-KILL", &pid.to_string()])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            thread::sleep(Duration::from_millis(100));
        }
        Ok(())
    }
    #[cfg(windows)]
    {
        let _ = command_hidden("taskkill")
            .args(["/F", "/PID", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        Ok(())
    }
}

#[derive(Debug, Clone, Default)]
pub struct ProcMetrics {
    pub rss_mb: f64,
    pub cpu_percent: f64,
}

pub fn read_process_metrics(pid: u32) -> ProcMetrics {
    if !is_pid_alive(pid) {
        return ProcMetrics::default();
    }
    #[cfg(unix)]
    {
        let Ok(out) = command_hidden("ps")
            .args(["-o", "rss=,pcpu=", "-p", &pid.to_string()])
            .output()
        else {
            return ProcMetrics::default();
        };
        let text = String::from_utf8_lossy(&out.stdout);
        let mut parts = text.split_whitespace();
        let rss_kb: f64 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
        let cpu: f64 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
        ProcMetrics {
            rss_mb: (rss_kb / 1024.0 * 10.0).round() / 10.0,
            cpu_percent: (cpu * 10.0).round() / 10.0,
        }
    }
    #[cfg(windows)]
    {
        ProcMetrics::default()
    }
}

pub fn reveal_path(target: &Path) -> Result<(), String> {
    if !target.exists() {
        return Err(format!("Path does not exist: {}", target.display()));
    }
    #[cfg(target_os = "macos")]
    {
        command_hidden("open")
            .arg(target)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(target_os = "windows")]
    {
        command_hidden("explorer")
            .arg(target)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        command_hidden("xdg-open")
            .arg(target)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

/// Strictly confines `candidate` inside `root` (SEC-005).
/// Works whether or not `candidate` already exists on disk.
pub fn validate_safe_subpath(root: &Path, candidate: &Path) -> Result<PathBuf, String> {
    let canon_root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    if let Ok(canon_cand) = fs::canonicalize(candidate) {
        if canon_cand.starts_with(&canon_root) {
            return Ok(canon_cand);
        }
        return Err(format!(
            "Path `{}` escapes authorized directory `{}`",
            canon_cand.display(),
            canon_root.display()
        ));
    }

    // Lexical fallback for new target files inside existing parents
    let rel = if candidate.is_absolute() {
        candidate
            .strip_prefix(&canon_root)
            .or_else(|_| candidate.strip_prefix(root))
            .map_err(|_| "Path outside authorized root".to_string())?
    } else {
        candidate
    };
    let mut built = canon_root.clone();
    for comp in rel.components() {
        match comp {
            Component::Normal(seg) => built.push(seg),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err("Disallowed path traversal component".into());
            }
        }
    }
    if !built.starts_with(&canon_root) {
        return Err("Normalized path escaped root".into());
    }
    Ok(built)
}

pub fn set_private_file_mode(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}

pub fn set_executable_file_mode(path: &Path) {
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

/// Copies a prepared staged file into an OS-protected destination (`/etc/hosts`)
/// using only native OS elevation dialogs when standard file permissions reject write.
pub fn apply_privileged_file_copy(src_staged: &Path, dst_allowlisted: &Path) -> Result<(), String> {
    if !src_staged.is_file() {
        return Err("Staged source file does not exist".into());
    }
    let dst_str = dst_allowlisted.to_string_lossy();
    let allowed = dst_str == "/etc/hosts"
        || dst_str.eq_ignore_ascii_case(r"C:\Windows\System32\drivers\etc\hosts");
    if !allowed {
        return Err(format!("Destination not on elevation allowlist: {dst_str}"));
    }

    // First try unprivileged atomic/direct copy (works if user owns / has write permission or in tests)
    if fs::copy(src_staged, dst_allowlisted).is_ok() {
        return Ok(());
    }

    let src_canon = fs::canonicalize(src_staged).map_err(|e| e.to_string())?;
    let src_str = src_canon.to_string_lossy();

    #[cfg(target_os = "macos")]
    {
        let script = [
            "on run argv",
            "  set srcFile to item 1 of argv",
            "  set dstFile to item 2 of argv",
            "  do shell script \"/bin/cp -f \" & quoted form of srcFile & \" \" & quoted form of dstFile with administrator privileges",
            "end run",
        ]
        .join("\n");
        let out = command_hidden("/usr/bin/osascript")
            .args(["-e", &script, src_str.as_ref(), dst_str.as_ref()])
            .output()
            .map_err(|e| e.to_string())?;
        if out.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }
    #[cfg(target_os = "linux")]
    {
        let out = command_hidden("pkexec")
            .args(["/bin/cp", "-f", src_str.as_ref(), dst_str.as_ref()])
            .output()
            .map_err(|e| format!("Privilege helper (pkexec) unavailable: {e}"))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }
    #[cfg(target_os = "windows")]
    {
        let ps_arg = format!(
            "Start-Process -FilePath 'cmd.exe' -ArgumentList '/c','copy','/Y',\"{}\",\"{}\" -Verb RunAs -Wait",
            src_str.replace('"', ""),
            dst_str.replace('"', "")
        );
        let out = command_hidden("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &ps_arg])
            .output()
            .map_err(|e| e.to_string())?;
        if out.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }
}

/// Requests OS-native elevation to install the Local Root CA certificate into the OS trust store.
pub fn trust_root_ca_os(ca_cert_path: &Path) -> Result<String, String> {
    if !ca_cert_path.is_file() {
        return Err("Local Root CA certificate does not exist".into());
    }
    let canon = fs::canonicalize(ca_cert_path).map_err(|e| e.to_string())?;
    let path_str = canon.to_string_lossy();

    #[cfg(target_os = "macos")]
    {
        let script = [
            "on run argv",
            "  set certPath to item 1 of argv",
            "  do shell script \"/usr/bin/security add-trusted-cert -d -r trustRoot -k /Library/Keychains/System.keychain \" & quoted form of certPath with administrator privileges",
            "end run",
        ]
        .join("\n");
        let out = command_hidden("/usr/bin/osascript")
            .args(["-e", &script, path_str.as_ref()])
            .output()
            .map_err(|e| e.to_string())?;
        if out.status.success() {
            Ok("Trusted in macOS System Keychain".into())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }
    #[cfg(target_os = "windows")]
    {
        let ps_arg = format!(
            "Start-Process -FilePath 'certutil.exe' -ArgumentList '-addstore','Root',\"{}\" -Verb RunAs -Wait",
            path_str.replace('"', "")
        );
        let out = command_hidden("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &ps_arg])
            .output()
            .map_err(|e| e.to_string())?;
        if out.status.success() {
            Ok("Trusted in Windows Root Certificate Store".into())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }
    #[cfg(target_os = "linux")]
    {
        let dst = "/usr/local/share/ca-certificates/mipo-devstack-root-ca.crt";
        let out = command_hidden("pkexec")
            .args(["/bin/cp", "-f", path_str.as_ref(), dst])
            .output()
            .map_err(|e| format!("Privilege helper unavailable: {e}"))?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
        let upd = command_hidden("pkexec")
            .args(["update-ca-certificates"])
            .output()
            .map_err(|e| e.to_string())?;
        if upd.status.success() {
            Ok("Trusted in Linux CA store".into())
        } else {
            Err(String::from_utf8_lossy(&upd.stderr).trim().to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subpath_guard_blocks_parent_traversal() {
        let tmp = tempfile::tempdir().unwrap();
        let ok = validate_safe_subpath(tmp.path(), &tmp.path().join("logs/nginx.log")).unwrap();
        assert!(ok.starts_with(fs::canonicalize(tmp.path()).unwrap()));

        let err = validate_safe_subpath(tmp.path(), Path::new("../../etc/passwd"));
        assert!(err.is_err());

        let outside = validate_safe_subpath(tmp.path(), Path::new("/etc/hosts"));
        assert!(outside.is_err());
    }

    #[test]
    fn privileged_copy_rejects_non_allowlisted_destination() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("staged.txt");
        fs::write(&src, "hello").unwrap();
        let dst = tmp.path().join("arbitrary.txt");
        let res = apply_privileged_file_copy(&src, &dst);
        assert!(res.is_err());
    }
}
