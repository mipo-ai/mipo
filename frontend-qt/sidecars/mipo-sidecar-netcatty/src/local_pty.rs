use super::local_fs::{expand_tilde, home_dir};
use super::state::{AppState, SessionCommand, SessionEntry, SessionKind};
use anyhow::{Context, Result, anyhow};
use portable_pty::{CommandBuilder, PtySize, native_pty_system};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::Arc;
use tokio::sync::mpsc;

pub fn get_default_shell() -> String {
    #[cfg(windows)]
    {
        if which_exists("pwsh.exe") {
            return "pwsh.exe".to_string();
        }
        if which_exists("powershell.exe") {
            return "powershell.exe".to_string();
        }
        std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".to_string())
    }
    #[cfg(not(windows))]
    {
        if let Ok(sh) = std::env::var("SHELL")
            && !sh.trim().is_empty()
            && Path::new(&sh).exists()
        {
            return sh;
        }
        for candidate in ["/bin/zsh", "/bin/bash", "/bin/sh"] {
            if Path::new(candidate).exists() {
                return candidate.to_string();
            }
        }
        "/bin/sh".to_string()
    }
}

#[cfg(windows)]
fn which_exists(bin: &str) -> bool {
    if Path::new(bin).is_absolute() {
        return Path::new(bin).exists();
    }
    if let Ok(paths) = std::env::var("PATH") {
        for dir in std::env::split_paths(&paths) {
            if dir.join(bin).exists() {
                return true;
            }
        }
    }
    false
}

pub fn discover_shells() -> Vec<Value> {
    let default_shell = get_default_shell();
    let mut shells = Vec::new();

    #[cfg(windows)]
    {
        let candidates = [
            ("pwsh", "PowerShell 7", "pwsh.exe", vec!["-NoLogo"], "powershell"),
            ("powershell", "Windows PowerShell", "powershell.exe", vec!["-NoLogo"], "powershell"),
            ("cmd", "Command Prompt", "cmd.exe", vec![], "cmd"),
            ("wsl", "WSL", "wsl.exe", vec![], "linux"),
        ];
        for (id, name, cmd, args, icon) in candidates {
            if which_exists(cmd) {
                shells.push(json!({
                    "id": id,
                    "name": name,
                    "command": cmd,
                    "args": args,
                    "icon": icon,
                    "isDefault": default_shell.eq_ignore_ascii_case(cmd),
                }));
            }
        }
        for git_bash in [
            "C:\\Program Files\\Git\\bin\\bash.exe",
            "C:\\Program Files (x86)\\Git\\bin\\bash.exe",
        ] {
            if Path::new(git_bash).exists() {
                shells.push(json!({
                    "id": "git-bash",
                    "name": "Git Bash",
                    "command": git_bash,
                    "args": ["--login", "-i"],
                    "icon": "bash",
                    "isDefault": false,
                }));
                break;
            }
        }
    }

    #[cfg(not(windows))]
    {
        let candidates = [
            ("zsh", "Zsh", "/bin/zsh", "zsh"),
            ("bash", "Bash", "/bin/bash", "bash"),
            ("fish-hb", "Fish", "/opt/homebrew/bin/fish", "fish"),
            ("fish-usr", "Fish", "/usr/local/bin/fish", "fish"),
            ("fish-bin", "Fish", "/usr/bin/fish", "fish"),
            ("sh", "POSIX Shell", "/bin/sh", "terminal"),
        ];
        let mut seen_names = std::collections::HashSet::new();
        for (id, name, path, icon) in candidates {
            if Path::new(path).exists() && seen_names.insert(name) {
                shells.push(json!({
                    "id": id,
                    "name": name,
                    "command": path,
                    "args": ["-l"],
                    "icon": icon,
                    "isDefault": default_shell == path,
                }));
            }
        }
    }

    if shells.is_empty() {
        shells.push(json!({
            "id": "default",
            "name": default_shell,
            "command": default_shell,
            "args": [],
            "icon": "terminal",
            "isDefault": true,
        }));
    }
    shells
}

pub async fn start_local_session(state: Arc<AppState>, params: &Value) -> Result<String> {
    let session_id = params
        .get("sessionId")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("local-{}", uuid::Uuid::new_v4()));

    let cols = params.get("cols").and_then(|v| v.as_u64()).unwrap_or(100).clamp(20, 500) as u16;
    let rows = params.get("rows").and_then(|v| v.as_u64()).unwrap_or(30).clamp(5, 200) as u16;

    let shell = params
        .get("shell")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(get_default_shell);

    let shell_args: Vec<String> = params
        .get("shellArgs")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_else(|| {
            #[cfg(not(windows))]
            {
                if shell.ends_with("zsh") || shell.ends_with("bash") || shell.ends_with("fish") {
                    vec!["-l".to_string()]
                } else {
                    vec![]
                }
            }
            #[cfg(windows)]
            {
                vec![]
            }
        });

    let cwd_str = params
        .get("cwd")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(|s| expand_tilde(s).to_string_lossy().to_string())
        .filter(|p| Path::new(p).is_dir())
        .unwrap_or_else(home_dir);

    let extra_env: HashMap<String, String> = params
        .get("env")
        .and_then(|v| v.as_object())
        .map(|obj| {
            obj.iter()
                .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                .collect()
        })
        .unwrap_or_default();

    let pty_system = native_pty_system();
    let pair = pty_system
        .openpty(PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|e| anyhow!("openpty failed: {e}"))?;

    let mut cmd = CommandBuilder::new(&shell);
    for arg in &shell_args {
        cmd.arg(arg);
    }
    cmd.cwd(&cwd_str);
    cmd.env("TERM", "xterm-256color");
    cmd.env("COLORTERM", "truecolor");
    cmd.env("TERM_PROGRAM", "MIPO Terminal");
    for (k, v) in extra_env {
        cmd.env(k, v);
    }

    let mut child = pair
        .slave
        .spawn_command(cmd)
        .with_context(|| format!("spawn shell {shell}"))?;
    drop(pair.slave);

    let mut reader = pair
        .master
        .try_clone_reader()
        .map_err(|e| anyhow!("clone pty reader failed: {e}"))?;
    let mut writer = pair
        .master
        .take_writer()
        .map_err(|e| anyhow!("take pty writer failed: {e}"))?;
    let master = pair.master;

    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel::<SessionCommand>();

    state.sessions.write().await.insert(
        session_id.clone(),
        SessionEntry {
            cmd_tx,
            kind: SessionKind::Local {
                cwd: Some(cwd_str),
            },
        },
    );

    // Reader thread -> WS session:data + session:exit
    let read_state = state.clone();
    let read_sid = session_id.clone();
    std::thread::spawn(move || {
        let mut buf = [0u8; 8192];
        loop {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    let text = String::from_utf8_lossy(&buf[..n]);
                    read_state.emit_session_data(&read_sid, &text);
                }
                Err(_) => break,
            }
        }
        let exit_code = child.wait().ok().map(|st| st.exit_code() as i32);
        let rt_state = read_state.clone();
        let rt_sid = read_sid.clone();
        read_state.emit_session_exit(&read_sid, exit_code, "exited", None);
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                rt_state.sessions.write().await.remove(&rt_sid);
            });
        }
    });

    // Command task -> PTY writer & resize
    let write_state = state.clone();
    let write_sid = session_id.clone();
    tokio::spawn(async move {
        let master = master;
        while let Some(cmd) = cmd_rx.recv().await {
            match cmd {
                SessionCommand::Write(bytes) => {
                    let _ = writer.write_all(&bytes);
                    let _ = writer.flush();
                }
                SessionCommand::Resize { cols, rows } => {
                    let _ = master.resize(PtySize {
                        rows: rows.max(2),
                        cols: cols.max(2),
                        pixel_width: 0,
                        pixel_height: 0,
                    });
                }
                SessionCommand::Interrupt => {
                    let _ = writer.write_all(&[0x03]);
                    let _ = writer.flush();
                }
                SessionCommand::Close => {
                    break;
                }
            }
        }
        write_state.sessions.write().await.remove(&write_sid);
    });

    Ok(session_id)
}
