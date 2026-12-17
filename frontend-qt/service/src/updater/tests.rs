use super::*;
use super::platform::{hex_digest, restart_and_apply, stage_windows_installer};

static DESKTOP_TARGET_LOCK: Mutex<()> = Mutex::new(());

#[cfg(target_os = "macos")]
#[test]
fn stages_and_applies_signed_macos_update_in_an_isolated_bundle() {
    let _lock = DESKTOP_TARGET_LOCK.lock().unwrap();
    struct RestoreTarget(Option<std::ffi::OsString>);
    impl Drop for RestoreTarget {
        fn drop(&mut self) {
            unsafe {
                if let Some(value) = &self.0 { std::env::set_var("MIPO_DESKTOP_EXE", value); }
                else { std::env::remove_var("MIPO_DESKTOP_EXE"); }
            }
        }
    }
    fn run(command: &mut Command) {
        let output = command.output().unwrap();
        assert!(output.status.success(), "{command:?}: {}", String::from_utf8_lossy(&output.stderr));
    }
    let root = std::env::temp_dir().join(format!("mipo-update-fixture-{}-{}", std::process::id(), now_millis()));
    let installed = root.join("Installed/MIPO HUB.app");
    let next = root.join("New/MIPO HUB.app");
    for (bundle, version) in [(&installed, "1"), (&next, "2")] {
        fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
        fs::create_dir_all(bundle.join("Contents/Resources")).unwrap();
        fs::copy("/usr/bin/true", bundle.join("Contents/MacOS/updater-test")).unwrap();
        fs::write(bundle.join("Contents/Info.plist"), format!(
            "<?xml version=\"1.0\"?><plist version=\"1.0\"><dict>\
             <key>CFBundleExecutable</key><string>updater-test</string>\
             <key>CFBundleIdentifier</key><string>org.mipo.updater-fixture</string>\
             <key>CFBundlePackageType</key><string>APPL</string>\
             <key>CFBundleName</key><string>MIPO Updater Fixture</string>\
             <key>CFBundleVersion</key><string>{version}</string>\
             <key>LSUIElement</key><true/></dict></plist>"
        )).unwrap();
        fs::write(bundle.join("Contents/Resources/version.txt"), version).unwrap();
    }
    run(Command::new("/usr/bin/codesign").args(["--force", "--sign", "-"]).arg(&next));
    let artifact = root.join("update.zip");
    run(Command::new("/usr/bin/ditto").args(["-c", "-k", "--keepParent"]).arg(&next).arg(&artifact));
    let work = root.join("work");
    fs::create_dir_all(&work).unwrap();
    let _restore = RestoreTarget(std::env::var_os("MIPO_DESKTOP_EXE"));
    unsafe { std::env::set_var("MIPO_DESKTOP_EXE", installed.join("Contents/MacOS/updater-test")); }
    let script = super::platform::stage_macos_installer(&work, &artifact, "0").unwrap();
    run(Command::new("/bin/sh").arg(script));
    assert_eq!(fs::read_to_string(installed.join("Contents/Resources/version.txt")).unwrap(), "2");
    run(Command::new("/usr/bin/codesign").args(["--verify", "--deep", "--strict"]).arg(&installed));
    assert!(!work.exists());
    fs::remove_dir_all(root).unwrap();
}


    #[test]
    fn normalizes_and_compares_versions() {
        assert_eq!(normalize_version("v1.1.0"), "1.1.0");
        assert_eq!(normalize_version("qt-v1.0.1"), "1.0.1");
        assert_eq!(compare_versions("1.1.0", "1.0.1"), 1);
        assert_eq!(compare_versions("1.0.1", "1.0.1"), 0);
        assert_eq!(compare_versions("1.0.0", "1.0.1"), -1);
    }

    #[test]
    fn parses_sha256sums_and_digests() {
        let sums = "\
4b227777d4dd1fc61c6f884f48641d02b4d121d3fd328cb08b5531fcacdabf8a  MIPO-1.1.0-macos-arm64.dmg\n\
e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855 *MIPO-1.1.0-windows-x64-Setup.exe\n";
        assert_eq!(
            parse_sha256sums_for_asset(sums, "MIPO-1.1.0-macos-arm64.dmg").as_deref(),
            Some("4b227777d4dd1fc61c6f884f48641d02b4d121d3fd328cb08b5531fcacdabf8a")
        );
        assert_eq!(
            parse_sha256sums_for_asset(sums, "MIPO-1.1.0-windows-x64-Setup.exe").as_deref(),
            Some("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")
        );
        assert_eq!(
            parse_sha256_from_digest(Some(
                "sha256:4B227777D4DD1FC61C6F884F48641D02B4D121D3FD328CB08B5531FCACDABF8A"
            ))
            .as_deref(),
            Some("4b227777d4dd1fc61c6f884f48641d02b4d121d3fd328cb08b5531fcacdabf8a")
        );
    }

    #[test]
    fn selects_correct_platform_asset() {
        let assets = vec![
            json!({
                "name": "MIPO-1.1.0-macos-arm64.dmg",
                "browser_download_url": "https://github.com/mipo-ai/mipo/releases/download/v1.1.0/MIPO-1.1.0-macos-arm64.dmg",
                "size": 100,
                "digest": "sha256:4b227777d4dd1fc61c6f884f48641d02b4d121d3fd328cb08b5531fcacdabf8a"
            }),
            json!({
                "name": "MIPO-1.1.0-macos-x64.dmg",
                "browser_download_url": "https://github.com/mipo-ai/mipo/releases/download/v1.1.0/MIPO-1.1.0-macos-x64.dmg",
                "size": 101
            }),
            json!({
                "name": "MIPO-1.1.0-windows-x64-Setup.exe",
                "browser_download_url": "https://github.com/mipo-ai/mipo/releases/download/v1.1.0/MIPO-1.1.0-windows-x64-Setup.exe",
                "size": 102
            }),
            json!({
                "name": "MIPO-1.1.0-linux-x64.zip",
                "browser_download_url": "https://github.com/mipo-ai/mipo/releases/download/v1.1.0/MIPO-1.1.0-linux-x64.zip",
                "size": 103
            }),
        ];

        let mac_arm = select_platform_asset(&assets, "macos", "arm64").unwrap();
        assert_eq!(mac_arm.name, "MIPO-1.1.0-macos-arm64.dmg");
        assert_eq!(
            mac_arm.sha256.as_deref(),
            Some("4b227777d4dd1fc61c6f884f48641d02b4d121d3fd328cb08b5531fcacdabf8a")
        );

        let mac_x64 = select_platform_asset(&assets, "macos", "x64").unwrap();
        assert_eq!(mac_x64.name, "MIPO-1.1.0-macos-x64.dmg");

        let win_x64 = select_platform_asset(&assets, "windows", "x64").unwrap();
        assert_eq!(win_x64.name, "MIPO-1.1.0-windows-x64-Setup.exe");

        let linux_x64 = select_platform_asset(&assets, "linux", "x64").unwrap();
        assert_eq!(linux_x64.name, "MIPO-1.1.0-linux-x64.zip");
    }

    #[test]
    fn validates_download_completeness_and_rejects_partial_or_corrupt_artifacts() {
        let dir = std::env::temp_dir().join(format!("mipo-updater-test-{}", now_millis()));
        fs::create_dir_all(&dir).unwrap();

        let good_payload = b"MZ\x90\x00hello-setup-binary";
        let good_path = dir.join("MIPO-1.5.6-windows-x64-Setup.exe");
        fs::write(&good_path, good_payload).unwrap();
        let good_sha = hex_digest(&Sha256::digest(good_payload));
        let len = good_payload.len() as u64;

        assert!(validate_downloaded_artifact(
            &good_path,
            "MIPO-1.5.6-windows-x64-Setup.exe",
            len,
            Some(len),
            len,
            &good_sha,
            Some(&good_sha),
        )
        .is_ok());

        // Truncated download vs Content-Length
        let err = validate_downloaded_artifact(
            &good_path,
            "MIPO-1.5.6-windows-x64-Setup.exe",
            len - 4,
            Some(len),
            len,
            &good_sha,
            Some(&good_sha),
        )
        .unwrap_err();
        assert_eq!(err.code, "UPDATE_INCOMPLETE_DOWNLOAD");

        // Truncated download vs manifest expected_size
        let err = validate_downloaded_artifact(
            &good_path,
            "MIPO-1.5.6-windows-x64-Setup.exe",
            len,
            Some(len),
            len + 100,
            &good_sha,
            Some(&good_sha),
        )
        .unwrap_err();
        assert_eq!(err.code, "UPDATE_INCOMPLETE_DOWNLOAD");

        // Zero-byte download rejected
        let err = validate_downloaded_artifact(
            &good_path,
            "MIPO-1.5.6-windows-x64-Setup.exe",
            0,
            None,
            0,
            &good_sha,
            None,
        )
        .unwrap_err();
        assert_eq!(err.code, "UPDATE_INCOMPLETE_DOWNLOAD");

        // Non-PE HTML/garbage .exe rejected
        let bad_exe_path = dir.join("broken-Setup.exe");
        let bad_payload = b"<html>502 Bad Gateway</html>";
        fs::write(&bad_exe_path, bad_payload).unwrap();
        let bad_sha = hex_digest(&Sha256::digest(bad_payload));
        let err = validate_downloaded_artifact(
            &bad_exe_path,
            "broken-Setup.exe",
            bad_payload.len() as u64,
            Some(bad_payload.len() as u64),
            bad_payload.len() as u64,
            &bad_sha,
            Some(&bad_sha),
        )
        .unwrap_err();
        assert_eq!(err.code, "UPDATE_INVALID_EXECUTABLE");

        // Hash mismatch rejected
        let err = validate_downloaded_artifact(
            &good_path,
            "MIPO-1.5.6-windows-x64-Setup.exe",
            len,
            Some(len),
            len,
            &good_sha,
            Some("0000000000000000000000000000000000000000000000000000000000000000"),
        )
        .unwrap_err();
        assert_eq!(err.code, "UPDATE_HASH_MISMATCH");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn restart_and_apply_rejects_when_download_unverified_or_incomplete() {
        let mut guard = state_lock().lock().unwrap();
        let saved = guard.clone();
        guard.state = "downloading".to_owned();
        guard.verified = false;
        guard.progress_percent = 45;
        drop(guard);

        let err = restart_and_apply().unwrap_err();
        assert_eq!(err.code, "UPDATE_NOT_STAGED");

        let mut guard = state_lock().lock().unwrap();
        *guard = saved;
    }

    #[test]
    fn stages_windows_script_with_backslashes_ping_wait_and_nsis_dir() {
        let _lock = DESKTOP_TARGET_LOCK.lock().unwrap();
        let dir = std::env::temp_dir().join(format!("mipo-win-stage-test-{}", now_millis()));
        fs::create_dir_all(&dir).unwrap();
        let installer = dir.join("MIPO-1.5.8-windows-x64-Setup.exe");
        fs::write(&installer, b"MZ").unwrap();

        let script_path = stage_windows_installer(&dir, &installer, "12345").unwrap();
        let body = fs::read_to_string(&script_path).unwrap();
        assert!(!body.contains("timeout "), "must use ping instead of timeout under null stdin");
        assert!(body.contains("ping -n 2 127.0.0.1"));
        assert!(body.contains("mipo-ai-host.exe"));
        assert!(body.contains(" /S /D="));
        assert!(!body.contains("/D=\""));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn detects_microsoft_store_windowsapps_install_paths() {
        assert!(is_store_managed_path(Path::new(
            r"C:\Program Files\WindowsApps\MIPO.AI_1.5.9.0_x64__8wekyb3d8bbwe\mipo-ai-host.exe"
        )));
        assert!(is_store_managed_path(Path::new(
            "/Program Files/WindowsApps/MIPO/mipo-ai-host.exe"
        )));
        assert!(!is_store_managed_path(Path::new(
            r"C:\Users\dev\AppData\Local\Programs\MIPO AI Platform\mipo-ai-host.exe"
        )));
    }

    #[test]
    fn resumes_paused_download_using_http_range_and_verifies_full_sha256() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::sync::Arc;
        use std::sync::atomic::AtomicBool;

        let payload: Vec<u8> = (0..(180 * 1024)).map(|i| ((i * 19 + 3) % 251) as u8).collect();
        let expected_sha = hex_digest(&Sha256::digest(&payload));
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let payload_srv = payload.clone();

        let server = std::thread::spawn(move || {
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut req_buf = [0u8; 4096];
                let n = stream.read(&mut req_buf).unwrap();
                let req_str = String::from_utf8_lossy(&req_buf[..n]);
                let start_offset: usize = req_str
                    .lines()
                    .find_map(|line| {
                        let (k, v) = line.split_once(':')?;
                        k.eq_ignore_ascii_case("range")
                            .then(|| v.trim().strip_prefix("bytes=")?.split('-').next()?.parse::<usize>().ok())
                            .flatten()
                    })
                    .unwrap_or(0);
                let slice = &payload_srv[start_offset..];
                let header = if start_offset > 0 {
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start_offset}-{}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        payload_srv.len() - 1,
                        payload_srv.len(),
                        slice.len()
                    )
                } else {
                    format!(
                        "HTTP/1.1 200 OK\r\nAccept-Ranges: bytes\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        slice.len()
                    )
                };
                let _ = stream.write_all(header.as_bytes());
                for chunk in slice.chunks(32 * 1024) {
                    if stream.write_all(chunk).is_err() {
                        break;
                    }
                    let _ = stream.flush();
                }
            }
        });

        let dir = std::env::temp_dir().join(format!("mipo-updater-range-test-{}", now_millis()));
        fs::create_dir_all(&dir).unwrap();
        let part = dir.join("MIPO-1.7.0-macos-arm64.dmg.part");
        let client = Client::builder().no_proxy().build().unwrap();
        let url = format!("http://{addr}/MIPO-1.7.0-macos-arm64.dmg");

        // First leg: pause after receiving at least 64 KiB.
        let pause_flag = Arc::new(AtomicBool::new(false));
        let pf = pause_flag.clone();
        let (partial_bytes, _, was_paused) = download_resumable_to_path(
            &client,
            &url,
            &part,
            payload.len() as u64,
            || pf.load(Ordering::SeqCst),
            |dl, _| {
                if dl >= 64 * 1024 {
                    pause_flag.store(true, Ordering::SeqCst);
                }
            },
        )
        .unwrap();
        assert!(was_paused);
        assert!(partial_bytes >= 64 * 1024 && partial_bytes < payload.len() as u64);

        // Second leg: resume from exact partial offset using HTTP Range and verify full SHA-256!
        let (final_bytes, total_opt, was_paused_2) = download_resumable_to_path(
            &client,
            &url,
            &part,
            payload.len() as u64,
            || false,
            |_, _| {},
        )
        .unwrap();
        assert!(!was_paused_2);
        assert_eq!(final_bytes, payload.len() as u64);
        assert_eq!(total_opt, Some(payload.len() as u64));
        assert_eq!(sha256_file_hex(&part).unwrap(), expected_sha);

        server.join().unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn silent_background_check_failure_preserves_discovered_update_and_avoids_error_flash() {
        let mut avail = default_status();
        avail.state = "available".to_owned();
        avail.update_available = true;
        avail.latest_version = Some("9.9.9".to_owned());
        avail.message = "发现新版本 v9.9.9".to_owned();

        // Transient network error during silent check MUST NOT wipe out a discovered update.
        let mut state = avail.clone();
        state.state = "checking".to_owned();
        apply_check_failure(
            &mut state,
            avail.clone(),
            true,
            "HTTP_403".to_owned(),
            "rate limit".to_owned(),
        );
        assert_eq!(state.state, "available");
        assert!(state.update_available);
        assert_eq!(state.latest_version.as_deref(), Some("9.9.9"));
        assert!(state.error_code.is_none());

        // Silent failure from idle MUST stay idle (no scary red error on startup/background poll).
        let idle = default_status();
        let mut idle_state = idle.clone();
        apply_check_failure(
            &mut idle_state,
            idle,
            true,
            "UPDATE_CHECK_NETWORK".to_owned(),
            "offline".to_owned(),
        );
        assert_eq!(idle_state.state, "idle");
        assert!(idle_state.error_code.is_none());

        // Explicit manual check from idle still surfaces the failure clearly.
        let mut manual_state = default_status();
        let manual_prev = manual_state.clone();
        apply_check_failure(
            &mut manual_state,
            manual_prev,
            false,
            "HTTP_503".to_owned(),
            "更新服务返回 HTTP 503".to_owned(),
        );
        assert_eq!(manual_state.state, "failed");
        assert_eq!(manual_state.error_code.as_deref(), Some("HTTP_503"));
    }

    #[test]
    fn fetch_release_json_from_parses_mirror_payload_and_reports_http_errors() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            for idx in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf);
                if idx == 0 {
                    let body = r#"{"tag_name":"v4.0.7","name":"MIPO AI 4.0.7","created_at":"2026-12-08T09:00:00Z","assets":[{"name":"MIPO-4.0.7-macos-arm64.dmg","browser_download_url":"https://example.test/MIPO-4.0.7-macos-arm64.dmg"}]}"#;
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = stream.write_all(resp.as_bytes());
                } else {
                    let body = r#"{"message":"API rate limit exceeded"}"#;
                    let resp = format!(
                        "HTTP/1.1 403 Forbidden\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = stream.write_all(resp.as_bytes());
                }
            }
        });

        let client = build_updater_http_client(Some(10), None, false).unwrap();
        let url = format!("http://{addr}/releases/latest");
        let ok_json = fetch_release_json_from(&client, &url, None).unwrap();
        assert_eq!(ok_json["tag_name"], "v4.0.7");
        assert_eq!(ok_json["created_at"], "2026-12-08T09:00:00Z");

        let err = fetch_release_json_from(&client, &url, None).unwrap_err();
        assert_eq!(err.0, "HTTP_403");
        handle.join().unwrap();
    }

    #[test]
    fn normalizes_update_launch_modes_cleanly() {
        assert_eq!(normalize_launch_mode("minimized"), "minimized");
        assert_eq!(normalize_launch_mode(" MINIMIZED "), "minimized");
        assert_eq!(normalize_launch_mode("tray"), "tray");
        assert_eq!(normalize_launch_mode("hidden"), "tray");
        assert_eq!(normalize_launch_mode("normal"), "normal");
        assert_eq!(normalize_launch_mode(""), "normal");
        assert_eq!(normalize_launch_mode("unexpected"), "normal");
    }

    #[test]
    fn staged_windows_and_linux_scripts_preserve_minimized_and_tray_launch_modes() {
        let _lock = DESKTOP_TARGET_LOCK.lock().unwrap();
        let dir = std::env::temp_dir().join(format!("mipo-launch-mode-test-{}", now_millis()));
        fs::create_dir_all(&dir).unwrap();

        let win_installer = dir.join("MIPO-4.1.2-windows-x64-Setup.exe");
        fs::write(&win_installer, b"MZ").unwrap();
        let win_script = stage_windows_installer(&dir, &win_installer, "4321").unwrap();
        let win_body = fs::read_to_string(&win_script).unwrap();
        assert!(win_body.contains("MIPO_UPDATE_LAUNCH_MODE"));
        assert!(win_body.contains("--start-in-tray"));
        assert!(win_body.contains("--start-minimized"));
        assert!(win_body.contains("start \"\" /MIN "));

        let linux_artifact = dir.join("MIPO-4.1.2-linux-x64.zip");
        fs::write(&linux_artifact, b"PK").unwrap();
        let linux_script = super::platform::stage_linux_installer(&dir, &linux_artifact, "4321").unwrap();
        let linux_body = fs::read_to_string(&linux_script).unwrap();
        assert!(linux_body.contains("MIPO_UPDATE_LAUNCH_MODE"));
        assert!(linux_body.contains("--start-in-tray"));
        assert!(linux_body.contains("--start-minimized"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn auto_download_prepares_job_and_respects_silent_failure_cooldown() {
        clear_auto_download_failure();
        assert!(should_auto_download_for_check(true, "9.9.9"));

        let mut st = default_status();
        st.latest_version = Some("9.9.9".to_owned());
        st.update_available = true;
        st.state = "available".to_owned();
        st.asset_name = Some("MIPO-9.9.9-macos-arm64.dmg".to_owned());
        st.asset_url = Some("https://example.test/MIPO-9.9.9-macos-arm64.dmg".to_owned());
        st.asset_size = 1024;
        let job = prepare_download_job(&mut st, true).unwrap();
        assert_eq!(st.state, "downloading");
        assert_eq!(job.latest_version, "9.9.9");
        assert!(st.message.contains("后台自动下载"));

        // Recording a failure throttles silent retries for that exact version,
        // while manual checks (silent = false) or newer versions retry immediately.
        record_auto_download_failure("9.9.9");
        assert!(!should_auto_download_for_check(true, "9.9.9"));
        assert!(should_auto_download_for_check(false, "9.9.9"));
        assert!(should_auto_download_for_check(true, "9.9.10"));
        clear_auto_download_failure();
    }

    #[test]
    fn find_macos_app_bundle_resolves_known_and_renamed_bundles() {
        let dir = std::env::temp_dir().join(format!("mipo-macos-bundle-find-{}", now_millis()));
        fs::create_dir_all(&dir).unwrap();

        let custom = dir.join("Future Brand.app");
        fs::create_dir_all(custom.join("Contents")).unwrap();
        assert_eq!(super::platform::find_macos_app_bundle(&dir), Some(custom.clone()));

        let legacy = dir.join("MIPO AI.app");
        fs::create_dir_all(legacy.join("Contents")).unwrap();
        assert_eq!(super::platform::find_macos_app_bundle(&dir), Some(legacy));

        let hub = dir.join("MIPO HUB.app");
        fs::create_dir_all(hub.join("Contents")).unwrap();
        assert_eq!(super::platform::find_macos_app_bundle(&dir), Some(hub));

        let _ = fs::remove_dir_all(&dir);
    }
