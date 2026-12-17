use super::*;

pub(super) fn hex_digest(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

fn detect_current_app_target() -> Option<PathBuf> {
    if let Some(exe) = crate::desktop_hub::global_desktop_exe()
        && !exe.trim().is_empty()
    {
        let path = PathBuf::from(exe.trim());
        if cfg!(target_os = "macos") {
            for ancestor in path.ancestors() {
                if ancestor
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("app"))
                {
                    return Some(ancestor.to_path_buf());
                }
            }
        }
        return Some(path);
    }
    if let Ok(exe) = std::env::var("MIPO_DESKTOP_EXE")
        && !exe.trim().is_empty()
    {
        let path = PathBuf::from(exe.trim());
        if cfg!(target_os = "macos") {
            for ancestor in path.ancestors() {
                if ancestor
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("app"))
                {
                    return Some(ancestor.to_path_buf());
                }
            }
        }
        return Some(path);
    }
    if let Ok(current_exe) = std::env::current_exe() {
        if cfg!(target_os = "macos") {
            for ancestor in current_exe.ancestors() {
                if ancestor
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("app"))
                {
                    return Some(ancestor.to_path_buf());
                }
            }
        }
        return Some(current_exe);
    }
    None
}

pub(super) fn stage_platform_installer(update_dir: &Path, artifact_path: &Path) -> Result<PathBuf, HostError> {
    let desktop_pid = crate::desktop_hub::global_desktop_pid()
        .map(|p| p.to_string())
        .or_else(|| {
            std::env::var("MIPO_DESKTOP_PID")
                .ok()
                .filter(|val| !val.trim().is_empty())
        })
        .unwrap_or_else(|| "0".to_owned());

    if cfg!(target_os = "macos") {
        stage_macos_installer(update_dir, artifact_path, &desktop_pid)
    } else if cfg!(target_os = "windows") {
        stage_windows_installer(update_dir, artifact_path, &desktop_pid)
    } else {
        stage_linux_installer(update_dir, artifact_path, &desktop_pid)
    }
}

pub(super) fn find_macos_app_bundle(dir: &Path) -> Option<PathBuf> {
    const KNOWN_BUNDLES: &[&str] = &[
        "MIPO HUB.app",
        "MIPO AI.app",
        "mipo-ai.app",
        "mipo-memory-desktop.app",
    ];
    for name in KNOWN_BUNDLES {
        let candidate = dir.join(name);
        if candidate.exists() {
            return Some(candidate);
        }
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return None;
    };
    let mut fallbacks: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("app"))
                && path.is_dir()
        })
        .collect();
    fallbacks.sort();
    fallbacks.into_iter().next()
}

pub(super) fn stage_macos_installer(
    update_dir: &Path,
    artifact_path: &Path,
    desktop_pid: &str,
) -> Result<PathBuf, HostError> {
    let mount_dir = update_dir.join("mnt");
    let staged_app = update_dir.join("MIPO HUB.app");
    fs::create_dir_all(&mount_dir)
        .map_err(|_| HostError::new("UPDATE_STAGE_FAILED", "无法创建 DMG 挂载目录"))?;

    let ext = artifact_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();

    if ext == "dmg" {
        let attach_status = Command::new("hdiutil")
            .args(["attach", "-nobrowse", "-readonly", "-mountpoint"])
            .arg(&mount_dir)
            .arg(artifact_path)
            .status()
            .map_err(|_| HostError::new("UPDATE_DMG_MOUNT_FAILED", "无法调用 hdiutil 挂载更新镜像"))?;
        if !attach_status.success() {
            return Err(HostError::new("UPDATE_DMG_MOUNT_FAILED", "挂载 macOS DMG 更新镜像失败"));
        }

        let Some(source_app) = find_macos_app_bundle(&mount_dir) else {
            let _ = Command::new("hdiutil")
                .args(["detach", "-quiet"])
                .arg(&mount_dir)
                .status();
            return Err(HostError::new("UPDATE_BUNDLE_MISSING", "更新镜像中未找到 MIPO HUB.app"));
        };

        let copy_res = Command::new("/usr/bin/ditto")
            .arg(&source_app)
            .arg(&staged_app)
            .status();
        let _ = Command::new("hdiutil")
            .args(["detach", "-quiet"])
            .arg(&mount_dir)
            .status();

        if !copy_res.is_ok_and(|st| st.success()) {
            return Err(HostError::new("UPDATE_COPY_FAILED", "复制更新应用包失败"));
        }
    } else if ext == "zip" {
        let extract_dir = update_dir.join("extract");
        fs::create_dir_all(&extract_dir)
            .map_err(|_| HostError::new("UPDATE_STAGE_FAILED", "无法创建解压目录"))?;
        let status = Command::new("/usr/bin/ditto")
            .args(["-x", "-k"])
            .arg(artifact_path)
            .arg(&extract_dir)
            .status()
            .map_err(|_| HostError::new("UPDATE_UNZIP_FAILED", "无法解压 macOS 更新包"))?;
        if !status.success() {
            return Err(HostError::new("UPDATE_UNZIP_FAILED", "解压 macOS 更新包失败"));
        }
        let Some(source_app) = find_macos_app_bundle(&extract_dir) else {
            return Err(HostError::new("UPDATE_BUNDLE_MISSING", "更新压缩包中未找到 .app 应用"));
        };
        let copy_res = Command::new("/usr/bin/ditto")
            .arg(&source_app)
            .arg(&staged_app)
            .status();
        if !copy_res.is_ok_and(|st| st.success()) {
            return Err(HostError::new("UPDATE_COPY_FAILED", "复制更新应用包失败"));
        }
    } else {
        return Err(HostError::new("UPDATE_FORMAT_UNSUPPORTED", "不支持的 macOS 更新包格式"));
    }

    let verify_status = Command::new("codesign")
        .args(["--verify", "--deep", "--strict"])
        .arg(&staged_app)
        .status()
        .map_err(|_| HostError::new("UPDATE_CODESIGN_FAILED", "无法执行 codesign 校验"))?;
    if !verify_status.success() {
        return Err(HostError::new("UPDATE_CODESIGN_FAILED", "新版本应用包签名校验未通过"));
    }

    let target_bundle = detect_current_app_target()
        .filter(|path| {
            path.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("app"))
        })
        .unwrap_or_else(|| PathBuf::from("/Applications/MIPO HUB.app"));

    let daemon_pid = if crate::daemon::is_daemon_mode() {
        std::process::id().to_string()
    } else {
        "0".to_owned()
    };
    let daemon_label = {
        #[cfg(feature = "commercial-sync")]
        {
            crate::commercial_endpoints::macos_daemon_label()
        }
        #[cfg(not(feature = "commercial-sync"))]
        {
            "dev.mipo.core.daemon"
        }
    };
    let script_path = update_dir.join("apply-update.sh");
    let script_content = format!(
        "#!/bin/sh\n\
         set -eu\n\
         pid={pid}\n\
         dpid={dpid}\n\
         staged={staged}\n\
         target={target}\n\
         work={work}\n\
         if [ \"$pid\" -gt 0 ] 2>/dev/null; then\n\
           i=0\n\
           while kill -0 \"$pid\" 2>/dev/null && [ $i -lt 30 ]; do\n\
             sleep 1\n\
             i=$((i + 1))\n\
           done\n\
         fi\n\
         if [ -x \"$target/Contents/Resources/mipo-ai-host\" ]; then\n\
           \"$target/Contents/Resources/mipo-ai-host\" --stop-daemon >/dev/null 2>&1 || true\n\
         fi\n\
         if [ -x \"$target/Contents/Resources/mipo-memory-host\" ]; then\n\
           \"$target/Contents/Resources/mipo-memory-host\" --stop-daemon >/dev/null 2>&1 || true\n\
         fi\n\
         launchctl bootout \"gui/$(id -u)/{daemon_label}\" >/dev/null 2>&1 || true\n\
         if [ \"$dpid\" -gt 0 ] 2>/dev/null && kill -0 \"$dpid\" 2>/dev/null; then\n\
           kill -TERM \"$dpid\" >/dev/null 2>&1 || true\n\
           j=0\n\
           while kill -0 \"$dpid\" 2>/dev/null && [ $j -lt 10 ]; do\n\
             sleep 0.5\n\
             j=$((j + 1))\n\
           done\n\
           kill -KILL \"$dpid\" >/dev/null 2>&1 || true\n\
         fi\n\
         tmp_target=\"${{target}}.mipo-new-$$\"\n\
         lsreg=\"/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister\"\n\
         rm -rf \"$tmp_target\"\n\
         /usr/bin/ditto \"$staged\" \"$tmp_target\"\n\
         rm -rf \"$target\"\n\
         mv \"$tmp_target\" \"$target\"\n\
         if [ -x \"$lsreg\" ]; then\n\
           \"$lsreg\" -u \"$staged\" >/dev/null 2>&1 || true\n\
           \"$lsreg\" -f \"$target\" >/dev/null 2>&1 || true\n\
         fi\n\
         launch_mode=\"${{MIPO_UPDATE_LAUNCH_MODE:-normal}}\"\n\
         if [ \"$launch_mode\" = \"tray\" ]; then\n\
           /usr/bin/open -g \"$target\" --args --start-in-tray\n\
         elif [ \"$launch_mode\" = \"minimized\" ]; then\n\
           /usr/bin/open -g \"$target\" --args --start-minimized\n\
         else\n\
           /usr/bin/open \"$target\"\n\
         fi\n\
         rm -rf \"$work\" >/dev/null 2>&1 || true\n",
        pid = shell_quote(desktop_pid),
        dpid = shell_quote(&daemon_pid),
        staged = shell_quote(&staged_app.to_string_lossy()),
        target = shell_quote(&target_bundle.to_string_lossy()),
        work = shell_quote(&update_dir.to_string_lossy()),
        daemon_label = daemon_label,
    );
    fs::write(&script_path, script_content)
        .map_err(|_| HostError::new("UPDATE_SCRIPT_WRITE_FAILED", "无法生成更新安装脚本"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&script_path, fs::Permissions::from_mode(0o700));
    }
    Ok(script_path)
}

fn windows_backslash_path(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let stripped = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
    stripped.replace('/', "\\")
}

pub(super) fn stage_windows_installer(
    update_dir: &Path,
    artifact_path: &Path,
    desktop_pid: &str,
) -> Result<PathBuf, HostError> {
    let script_path = update_dir.join("apply-update.cmd");
    let target_exe = detect_current_app_target()
        .unwrap_or_else(|| PathBuf::from(r"%LOCALAPPDATA%\Programs\MIPO_AI\mipo-ai.exe"));
    let install_dir_win = target_exe
        .parent()
        .map(windows_backslash_path)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| r"%LOCALAPPDATA%\Programs\MIPO_AI".to_owned());
    let exe_win = format!("{install_dir_win}\\mipo-ai.exe");
    let installer_win = windows_backslash_path(artifact_path);
    let update_dir_win = windows_backslash_path(update_dir);
    let log_win = format!("{update_dir_win}\\update.log");
    let numeric_pid = desktop_pid.trim().parse::<u32>().unwrap_or(0);
    let wait_pid_block = if numeric_pid > 0 {
        format!(
            "set /a wait_count=0\r\n\
             :wait_loop\r\n\
             tasklist /FI \"PID eq {numeric_pid}\" 2>nul | findstr /R \"\\<{numeric_pid}\\>\" >nul\r\n\
             if errorlevel 1 goto pid_gone\r\n\
             set /a wait_count+=1\r\n\
             if %wait_count% GEQ 15 goto pid_force_kill\r\n\
             ping -n 2 127.0.0.1 >nul\r\n\
             goto wait_loop\r\n\
             :pid_force_kill\r\n\
             taskkill /F /PID {numeric_pid} >nul 2>&1\r\n\
             :pid_gone\r\n"
        )
    } else {
        "ping -n 3 127.0.0.1 >nul\r\n".to_owned()
    };
    let host_exe_win = format!("{install_dir_win}\\mipo-ai-host.exe");
    let legacy_host_exe_win = format!("{install_dir_win}\\mipo-memory-host.exe");
    let script = format!(
        "@echo off\r\n\
         setlocal enableextensions\r\n\
         echo [MIPO Updater] Waiting for desktop exit... > \"{log_win}\"\r\n\
         {wait_pid_block}\
         if exist \"{host_exe_win}\" (\r\n\
           echo [MIPO Updater] Requesting graceful daemon shutdown... >> \"{log_win}\"\r\n\
           \"{host_exe_win}\" --stop-daemon >nul 2>&1\r\n\
         )\r\n\
         if exist \"{legacy_host_exe_win}\" (\r\n\
           \"{legacy_host_exe_win}\" --stop-daemon >nul 2>&1\r\n\
         )\r\n\
         set /a host_wait=0\r\n\
         :wait_host_loop\r\n\
         tasklist /FI \"IMAGENAME eq mipo-ai-host.exe\" 2>nul | find /I \"mipo-ai-host.exe\" >nul\r\n\
         if errorlevel 1 goto host_gone\r\n\
         set /a host_wait+=1\r\n\
         if %host_wait% GEQ 5 goto host_force_kill\r\n\
         ping -n 2 127.0.0.1 >nul\r\n\
         goto wait_host_loop\r\n\
         :host_force_kill\r\n\
         taskkill /F /IM mipo-ai-host.exe >nul 2>&1\r\n\
         :host_gone\r\n\
         taskkill /F /IM mipo-memory-host.exe >nul 2>&1\r\n\
         taskkill /F /IM mipo-app-runtime.exe >nul 2>&1\r\n\
         ping -n 2 127.0.0.1 >nul\r\n\
         echo [MIPO Updater] Running silent installer to {install_dir_win} >> \"{log_win}\"\r\n\
         start \"\" /wait \"{installer_win}\" /S /D={install_dir_win}\r\n\
         echo [MIPO Updater] Installer exited with code %ERRORLEVEL% >> \"{log_win}\"\r\n\
         ping -n 2 127.0.0.1 >nul\r\n\
         echo [MIPO Updater] Relaunching {exe_win} (mode=%MIPO_UPDATE_LAUNCH_MODE%) >> \"{log_win}\"\r\n\
         if /I \"%MIPO_UPDATE_LAUNCH_MODE%\"==\"tray\" (\r\n\
           start \"\" \"{exe_win}\" --start-in-tray\r\n\
         ) else if /I \"%MIPO_UPDATE_LAUNCH_MODE%\"==\"minimized\" (\r\n\
           start \"\" /MIN \"{exe_win}\" --start-minimized\r\n\
         ) else (\r\n\
           start \"\" \"{exe_win}\"\r\n\
         )\r\n",
        log_win = log_win,
        wait_pid_block = wait_pid_block,
        host_exe_win = host_exe_win,
        legacy_host_exe_win = legacy_host_exe_win,
        install_dir_win = install_dir_win,
        installer_win = installer_win,
        exe_win = exe_win,
    );
    fs::write(&script_path, script)
        .map_err(|_| HostError::new("UPDATE_SCRIPT_WRITE_FAILED", "无法写入 Windows 更新脚本"))?;
    Ok(script_path)
}

pub(super) fn stage_linux_installer(
    update_dir: &Path,
    artifact_path: &Path,
    desktop_pid: &str,
) -> Result<PathBuf, HostError> {
    let script_path = update_dir.join("apply-update.sh");
    let target_exe = detect_current_app_target()
        .unwrap_or_else(|| PathBuf::from("/opt/mipo-ai-platform/mipo-ai"));
    let target_dir = target_exe
        .parent()
        .unwrap_or_else(|| Path::new("/opt/mipo-ai-platform"));
    let target_exe = target_dir.join("mipo-ai");
    let daemon_pid = if crate::daemon::is_daemon_mode() {
        std::process::id().to_string()
    } else {
        "0".to_owned()
    };
    let script = format!(
        "#!/bin/sh\n\
         set -eu\n\
         pid={pid}\n\
         dpid={dpid}\n\
         artifact={artifact}\n\
         target_dir={target_dir}\n\
         target_exe={target_exe}\n\
         if [ \"$pid\" -gt 0 ] 2>/dev/null; then\n\
           i=0\n\
           while kill -0 \"$pid\" 2>/dev/null && [ $i -lt 30 ]; do\n\
             sleep 1\n\
             i=$((i + 1))\n\
           done\n\
         fi\n\
         if [ -x \"$target_dir/mipo-ai-host\" ]; then\n\
           \"$target_dir/mipo-ai-host\" --stop-daemon >/dev/null 2>&1 || true\n\
         fi\n\
         if [ -x \"$target_dir/mipo-memory-host\" ]; then\n\
           \"$target_dir/mipo-memory-host\" --stop-daemon >/dev/null 2>&1 || true\n\
         fi\n\
         if command -v systemctl >/dev/null 2>&1; then\n\
           systemctl --user stop mipo-daemon.service >/dev/null 2>&1 || true\n\
         fi\n\
         if [ \"$dpid\" -gt 0 ] 2>/dev/null && kill -0 \"$dpid\" 2>/dev/null; then\n\
           kill -TERM \"$dpid\" >/dev/null 2>&1 || true\n\
           j=0\n\
           while kill -0 \"$dpid\" 2>/dev/null && [ $j -lt 10 ]; do\n\
             sleep 0.5\n\
             j=$((j + 1))\n\
           done\n\
           kill -KILL \"$dpid\" >/dev/null 2>&1 || true\n\
         fi\n\
         case \"$artifact\" in\n\
           *.deb)\n\
             if command -v pkexec >/dev/null 2>&1; then\n\
               pkexec dpkg -i \"$artifact\"\n\
             fi\n\
             ;;\n\
           *.zip)\n\
             extract_dir=\"$(dirname \"$artifact\")/extracted\"\n\
             mkdir -p \"$extract_dir\"\n\
             unzip -q -o \"$artifact\" -d \"$extract_dir\"\n\
             sub_dir=\"$(find \"$extract_dir\" -mindepth 1 -maxdepth 1 -type d | head -n 1)\"\n\
             if [ -n \"$sub_dir\" ] && [ -w \"$target_dir\" ]; then\n\
               cp -a --remove-destination \"$sub_dir\"/. \"$target_dir\"/\n\
             fi\n\
             ;;\n\
         esac\n\
         launch_mode=\"${{MIPO_UPDATE_LAUNCH_MODE:-normal}}\"\n\
         if [ \"$launch_mode\" = \"tray\" ]; then\n\
           \"$target_exe\" --start-in-tray >/dev/null 2>&1 &\n\
         elif [ \"$launch_mode\" = \"minimized\" ]; then\n\
           \"$target_exe\" --start-minimized >/dev/null 2>&1 &\n\
         else\n\
           \"$target_exe\" >/dev/null 2>&1 &\n\
         fi\n",
        pid = shell_quote(desktop_pid),
        dpid = shell_quote(&daemon_pid),
        artifact = shell_quote(&artifact_path.to_string_lossy()),
        target_dir = shell_quote(&target_dir.to_string_lossy()),
        target_exe = shell_quote(&target_exe.to_string_lossy()),
    );
    fs::write(&script_path, script)
        .map_err(|_| HostError::new("UPDATE_SCRIPT_WRITE_FAILED", "无法写入 Linux 更新脚本"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&script_path, fs::Permissions::from_mode(0o700));
    }
    Ok(script_path)
}

#[allow(dead_code)]
pub fn restart_and_apply() -> Result<Value, HostError> {
    restart_and_apply_with_mode("normal")
}

pub fn restart_and_apply_with_mode(launch_mode: &str) -> Result<Value, HostError> {
    let mode = normalize_launch_mode(launch_mode);
    let script_path = {
        let mut guard = state_lock().lock().unwrap();
        let staged_ok = guard
            .staged_path
            .as_ref()
            .map(PathBuf::from)
            .is_some_and(|path| {
                fs::metadata(&path)
                    .map(|meta| meta.len() == guard.downloaded_bytes && meta.len() > 0)
                    .unwrap_or(false)
            });
        let script_opt = guard
            .install_script_path
            .as_ref()
            .map(PathBuf::from)
            .filter(|path| path.exists());
        let size_ok = guard.downloaded_bytes > 0
            && (guard.total_bytes == 0 || guard.downloaded_bytes == guard.total_bytes);

        let Some(script) = script_opt.filter(|_| {
            guard.state == "ready_to_restart"
                && guard.verified
                && guard.progress_percent == 100
                && size_ok
                && staged_ok
        }) else {
            guard.verified = false;
            guard.state = if guard.update_available {
                "available".to_owned()
            } else {
                "idle".to_owned()
            };
            guard.staged_path = None;
            guard.install_script_path = None;
            guard.progress_percent = 0;
            guard.downloaded_bytes = 0;
            guard.message = "更新包尚未完整下载并校验完成，请重新点击下载更新".to_owned();
            guard.updated_at = now_millis();
            return Err(HostError::new(
                "UPDATE_NOT_STAGED",
                "更新包尚未完整下载并校验完成，请重新点击下载更新",
            ));
        };
        script
    };

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        Command::new("cmd.exe")
            .args(["/C", "call"])
            .arg(&script_path)
            .env("MIPO_UPDATE_LAUNCH_MODE", mode)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP)
            .spawn()
            .map_err(|err| HostError::new("UPDATE_LAUNCH_FAILED", format!("无法启动更新安装程序：{err}")))?;
    }
    #[cfg(not(target_os = "windows"))]
    {
        use std::os::unix::process::CommandExt;
        Command::new("/bin/sh")
            .arg(&script_path)
            .env("MIPO_UPDATE_LAUNCH_MODE", mode)
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|err| HostError::new("UPDATE_LAUNCH_FAILED", format!("无法启动更新脚本：{err}")))?;
    }

    let mut guard = state_lock().lock().unwrap();
    guard.state = "restarting".to_owned();
    guard.message = "正在退出并应用新版本…".to_owned();
    guard.updated_at = now_millis();
    Ok(json!({
        "restarting": true,
        "launchMode": mode,
        "scriptPath": script_path.to_string_lossy(),
    }))
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\"'\"'"))
}

