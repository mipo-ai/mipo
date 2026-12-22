use crate::gateway::{ColabApiGateway, TestExecMode, find_binary_with_common_paths, find_colab_binary};
use crate::parsers::{
    build_gpu_inspect_python_script, build_llm_python_script, build_media_python_script,
    build_pip_upgrade_python_script, build_unload_models_python_script, classify_colab_error,
    diagnose_colab_error, extract_lost_session_name, extract_marked_json,
    parse_local_sessions_json, parse_remote_ls_output, parse_session_lines, parse_usage_output,
    parse_whoami_output, sanitize_file_stem, sanitize_session_name, strip_ansi,
    strip_colab_update_banner,
};
use crate::timeutil::{
    format_file_ts, format_hms_bracket, format_md_hms, generate_hex_token, now_ms, now_secs,
};
use base64::Engine;
use mipo_sidecar_rpc::{RpcContext, normalize_local_path};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

const MAX_CONSOLE_LOG_CHARS: usize = 120_000;
const SIDECAR_APP_VERSION: &str = "2.1.15";

#[derive(Clone)]
struct PipelineStep {
    step_id: String,
    label: String,
    program: String,
    args: Vec<String>,
    temp_file_to_cleanup: Option<PathBuf>,
    allow_failure: bool,
    suppress_global_args: bool,
    expect_result_marker: bool,
}

struct ActiveChildHandle {
    stdin: Option<ChildStdin>,
    child_pid: u32,
}

struct ControllerState {
    data_dir: PathBuf,
    rpc_ctx: Option<RpcContext>,
    state_loaded: bool,

    running: bool,
    cancel_requested: Arc<AtomicBool>,
    active_task_id: String,
    active_task_kind: String,
    active_task_title: String,
    active_progress: Value,
    active_handle: Option<ActiveChildHandle>,

    proxy_enabled: bool,
    proxy_host: String,
    proxy_port: u16,
    auth_mode: String,
    default_output_dir: String,

    cached_colab_version: String,
    cached_colab_binary: String,
    latest_colab_version: String,
    account_email: String,
    token_expires_in: String,
    signed_in: bool,
    usage_balance: String,
    usage_rate: String,
    active_assignments: i64,

    sessions: Vec<Value>,
    session_specs: Map<String, Value>,
    outputs: Vec<Value>,
    console_log: String,
}

#[derive(Clone)]
pub struct ColabComputeController {
    state: Arc<Mutex<ControllerState>>,
    gateway: ColabApiGateway,
}

impl ColabComputeController {
    pub fn new(data_dir: PathBuf) -> Self {
        let default_output_dir = data_dir
            .join("MIPO-Colab-Outputs")
            .to_string_lossy()
            .to_string();
        let state = Arc::new(Mutex::new(ControllerState {
            data_dir: data_dir.clone(),
            rpc_ctx: None,
            state_loaded: false,
            running: false,
            cancel_requested: Arc::new(AtomicBool::new(false)),
            active_task_id: String::new(),
            active_task_kind: String::new(),
            active_task_title: String::new(),
            active_progress: Value::Null,
            active_handle: None,
            proxy_enabled: false,
            proxy_host: "127.0.0.1".to_owned(),
            proxy_port: 7897,
            auth_mode: "oauth2".to_owned(),
            default_output_dir,
            cached_colab_version: String::new(),
            cached_colab_binary: String::new(),
            latest_colab_version: String::new(),
            account_email: String::new(),
            token_expires_in: String::new(),
            signed_in: false,
            usage_balance: String::new(),
            usage_rate: String::new(),
            active_assignments: 0,
            sessions: Vec::new(),
            session_specs: Map::new(),
            outputs: Vec::new(),
            console_log: String::new(),
        }));

        let env_state = state.clone();
        let env_provider = Arc::new(move || {
            let st = env_state.lock().unwrap();
            (build_global_colab_args(&st.auth_mode), build_process_env(&st))
        });

        let prune_state = state.clone();
        let prune_fn = Arc::new(move |name: &str| {
            prune_dead_session_inner(&prune_state, name);
        });

        let gateway = ColabApiGateway::new(data_dir, None, Some(env_provider), Some(prune_fn));
        Self { state, gateway }
    }

    pub fn gateway(&self) -> &ColabApiGateway {
        &self.gateway
    }

    pub fn set_rpc_ctx(&self, ctx: &RpcContext) {
        self.state.lock().unwrap().rpc_ctx = Some(ctx.clone());
        self.gateway.set_rpc_ctx(ctx.clone());
    }

    pub fn shutdown(&self) {
        let _ = self.cancel_active_task();
        self.gateway.shutdown();
    }

    fn emit(&self, event: &str, payload: Value) {
        let ctx = self.state.lock().unwrap().rpc_ctx.clone();
        if let Some(c) = ctx {
            c.notify(event, payload);
        }
    }

    fn emit_state_changed(&self) {
        let payload = {
            let st = self.state.lock().unwrap();
            json!({
                "running": st.running,
                "activeTaskId": st.active_task_id,
                "activeTaskKind": st.active_task_kind,
                "activeTaskTitle": st.active_task_title,
            })
        };
        self.emit("stateChanged", payload);
    }

    fn emit_sessions_changed(&self) {
        let sessions = self.state.lock().unwrap().sessions.clone();
        self.emit("sessionsChanged", json!({ "sessions": sessions }));
    }

    fn emit_outputs_changed(&self) {
        let outputs = self.state.lock().unwrap().outputs.clone();
        self.emit("outputsChanged", json!({ "outputs": outputs }));
    }

    fn append_log(&self, text: &str) {
        if text.is_empty() {
            return;
        }
        let log_snapshot = {
            let mut st = self.state.lock().unwrap();
            st.console_log.push_str(text);
            let char_count = st.console_log.chars().count();
            if char_count > MAX_CONSOLE_LOG_CHARS {
                let drop_n = char_count - (MAX_CONSOLE_LOG_CHARS - 10_000);
                if let Some((byte_idx, _)) = st.console_log.char_indices().nth(drop_n) {
                    st.console_log = st.console_log[byte_idx..].to_owned();
                }
            }
            st.console_log.clone()
        };
        self.emit("logChanged", json!({ "consoleLog": log_snapshot }));
    }

    fn ensure_state_loaded(&self) {
        let mut st = self.state.lock().unwrap();
        if st.state_loaded {
            return;
        }
        st.state_loaded = true;
        let data_dir = st.data_dir.clone();
        drop(st);

        // Load outputs index
        let idx_path = data_dir.join("mipo-colab-outputs.json");
        let mut loaded_outputs = Vec::new();
        if let Ok(meta) = fs::metadata(&idx_path)
            && meta.len() <= 2 * 1024 * 1024
            && let Ok(raw) = fs::read(&idx_path)
            && let Ok(Value::Array(arr)) = serde_json::from_slice::<Value>(&raw)
        {
            for mut item in arr {
                let Some(obj) = item.as_object_mut() else {
                    continue;
                };
                let local_path = obj
                    .get("localPath")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let preview_path = obj
                    .get("previewPath")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let poster_path = obj
                    .get("posterPath")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let local_exists = !local_path.is_empty() && Path::new(&local_path).exists();
                let preview_exists =
                    (!preview_path.is_empty() && Path::new(&preview_path).exists()) || local_exists;
                obj.insert("exists".into(), json!(local_exists));
                obj.insert("downloaded".into(), json!(local_exists));
                obj.insert("previewReady".into(), json!(preview_exists));
                if !poster_path.is_empty() && !Path::new(&poster_path).exists() {
                    obj.insert("posterPath".into(), json!(""));
                }
                if preview_exists
                    && let Some(id) = obj.get("id").and_then(Value::as_str)
                {
                    self.gateway.register_preview_file(id, Value::Object(obj.clone()));
                }
                loaded_outputs.push(item);
            }
        }

        // Load cached local colab-cli sessions
        let loaded_sessions = load_local_sessions_from_home();

        let mut st = self.state.lock().unwrap();
        st.outputs = loaded_outputs;
        st.sessions = loaded_sessions;
        merge_session_specs_locked(&mut st);
    }

    fn save_outputs_index(&self) {
        let (path, outputs) = {
            let st = self.state.lock().unwrap();
            let lim = st.outputs.len().min(40);
            (
                st.data_dir.join("mipo-colab-outputs.json"),
                st.outputs[..lim].to_vec(),
            )
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(bytes) = serde_json::to_vec_pretty(&outputs) {
            let tmp = path.with_extension("json.tmp");
            if fs::write(&tmp, &bytes).is_ok() {
                let _ = fs::rename(&tmp, &path);
            }
        }
    }

    fn preview_cache_dir(&self) -> PathBuf {
        let dir = self.state.lock().unwrap().data_dir.join("colab_previews");
        let _ = fs::create_dir_all(&dir);
        dir
    }

    pub fn get_state(&self) -> Value {
        self.ensure_state_loaded();
        let st = self.state.lock().unwrap();
        json!({
            "sidecarVersion": SIDECAR_APP_VERSION,
            "running": st.running,
            "activeTaskId": st.active_task_id,
            "activeTaskKind": st.active_task_kind,
            "activeTaskTitle": st.active_task_title,
            "taskProgress": st.active_progress,
            "consoleLog": st.console_log,
            "sessions": st.sessions,
            "outputs": st.outputs,
        })
    }

    pub fn environment(&self) -> Value {
        self.ensure_state_loaded();
        let colab_path = find_colab_binary()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();
        let uv_path = find_binary_with_common_paths("uv")
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();
        let py_path = find_binary_with_common_paths("python3")
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();
        let gcloud_path = find_binary_with_common_paths("gcloud")
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();

        let colab_ver = if colab_path.is_empty() {
            String::new()
        } else {
            self.read_colab_version(&colab_path)
        };

        let st = self.state.lock().unwrap();
        let platform_supported = !cfg!(windows);
        let update_avail = !st.latest_colab_version.is_empty()
            && !colab_ver.is_empty()
            && st.latest_colab_version != colab_ver;

        json!({
            "sidecarVersion": SIDECAR_APP_VERSION,
            "colabInstalled": !colab_path.is_empty(),
            "colabPath": colab_path,
            "colabVersion": colab_ver,
            "latestColabVersion": st.latest_colab_version,
            "colabUpdateAvailable": update_avail,
            "uvInstalled": !uv_path.is_empty(),
            "uvPath": uv_path,
            "pythonInstalled": !py_path.is_empty(),
            "pythonPath": py_path,
            "gcloudInstalled": !gcloud_path.is_empty(),
            "gcloudPath": gcloud_path,
            "platformSupported": platform_supported,
            "running": st.running,
            "activeTaskId": st.active_task_id,
            "activeTaskKind": st.active_task_kind,
            "activeTaskTitle": st.active_task_title,
            "authMode": st.auth_mode,
            "accountEmail": st.account_email,
            "tokenExpiresIn": st.token_expires_in,
            "signedIn": st.signed_in,
            "usageBalance": st.usage_balance,
            "usageRate": st.usage_rate,
            "activeAssignments": st.active_assignments,
            "proxyEnabled": st.proxy_enabled,
            "proxyHost": st.proxy_host,
            "proxyPort": st.proxy_port,
            "defaultOutputDir": st.default_output_dir,
            "sessionSpecs": st.session_specs,
        })
    }

    pub fn colab_process_env(&self) -> Value {
        let st = self.state.lock().unwrap();
        let env = build_process_env(&st);
        json!(env)
    }

    fn read_colab_version(&self, colab_path: &str) -> String {
        let env_map = {
            let st = self.state.lock().unwrap();
            if st.cached_colab_binary == colab_path && !st.cached_colab_version.is_empty() {
                return st.cached_colab_version.clone();
            }
            build_process_env(&st)
        };
        let mut cmd = Command::new(colab_path);
        cmd.arg("version").envs(&env_map);
        mipo_sidecar_rpc::hide_console_window(&mut cmd);
        let Ok(out) = cmd.output() else {
            return String::new();
        };
        let raw = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let (clean, detected_latest) = strip_colab_update_banner(&raw);
        let ver = clean
            .lines()
            .find_map(|l| {
                l.trim()
                    .strip_prefix("Version:")
                    .and_then(|v| v.split_whitespace().next())
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| clean.chars().take(32).collect());
        let mut st = self.state.lock().unwrap();
        if let Some(lat) = detected_latest {
            st.latest_colab_version = lat;
        }
        st.cached_colab_binary = colab_path.to_owned();
        st.cached_colab_version = ver.clone();
        ver
    }

    pub fn set_proxy_config(&self, enabled: bool, host: &str, port: i64) -> Value {
        {
            let mut st = self.state.lock().unwrap();
            st.proxy_enabled = enabled;
            let h = host.trim();
            st.proxy_host = if h.is_empty() {
                "127.0.0.1".to_owned()
            } else {
                h.to_owned()
            };
            if (1..=65535).contains(&port) {
                st.proxy_port = port as u16;
            }
        }
        self.emit_state_changed();
        json!({ "ok": true })
    }

    pub fn set_auth_mode(&self, mode: &str) -> Value {
        let auth = if mode.trim().eq_ignore_ascii_case("adc") {
            "adc"
        } else {
            "oauth2"
        };
        self.state.lock().unwrap().auth_mode = auth.to_owned();
        self.emit_state_changed();
        json!({ "ok": true, "authMode": auth })
    }

    pub fn set_default_output_dir(&self, dir_path: &str) -> Value {
        let local = normalize_local_path(dir_path);
        if local.is_empty() {
            return json!({ "ok": false, "error": "目录路径不能为空" });
        }
        let _ = fs::create_dir_all(&local);
        self.state.lock().unwrap().default_output_dir = local.clone();
        self.emit_state_changed();
        json!({ "ok": true, "defaultOutputDir": local })
    }

    pub fn clear_console_log(&self) -> Value {
        self.state.lock().unwrap().console_log.clear();
        self.emit("logChanged", json!({ "consoleLog": "" }));
        json!({ "ok": true })
    }

    pub fn cancel_active_task(&self) -> Value {
        let (running, pid_opt, cancel_flag, kind) = {
            let st = self.state.lock().unwrap();
            (
                st.running,
                st.active_handle.as_ref().map(|h| h.child_pid),
                st.cancel_requested.clone(),
                st.active_task_kind.clone(),
            )
        };
        if !running {
            return json!({ "ok": true, "message": "当前无运行中任务" });
        }
        cancel_flag.store(true, Ordering::SeqCst);
        self.append_log(&format!("{}[MIPO] 正在取消当前任务...\n", format_hms_bracket()));
        if matches!(kind.as_str(), "llm_chat" | "media" | "python_code" | "local_file" | "bootstrap" | "gpu_inspect") {
            self.append_log(&format!(
                "{}[MIPO] 提示：已停止本地等待；若云端算力内核仍显示 BUSY（后台脚本尚未退出），请点击「↻ 释放 BUSY 内核」或「重启内核」立即释放。\n",
                format_hms_bracket()
            ));
        }
        if let Some(pid) = pid_opt {
            terminate_pid(pid);
        }
        json!({ "ok": true })
    }

    pub fn send_terminal_input(&self, input: &str, append_newline: bool) -> Value {
        let mut payload = input.as_bytes().to_vec();
        if append_newline {
            payload.push(b'\n');
        }
        let written = {
            let mut st = self.state.lock().unwrap();
            let Some(ref mut handle) = st.active_handle else {
                return json!({ "ok": false, "error": "当前没有运行中的交互进程" });
            };
            let Some(ref mut stdin) = handle.stdin else {
                return json!({ "ok": false, "error": "当前没有运行中的交互进程" });
            };
            match stdin.write_all(&payload).and_then(|_| stdin.flush()) {
                Ok(()) => payload.len(),
                Err(e) => {
                    return json!({ "ok": false, "error": format!("写入进程标准输入失败：{e}") });
                }
            }
        };
        let trimmed = input.trim();
        let chars: Vec<char> = trimmed.chars().collect();
        let echoed = if chars.len() > 24 && !trimmed.contains(' ') {
            let head: String = chars[..8].iter().collect();
            let tail: String = chars[chars.len() - 4..].iter().collect();
            format!("{head}••••{tail}")
        } else {
            input.to_owned()
        };
        self.append_log(&format!("> {echoed}\n"));
        json!({ "ok": true, "bytes": written })
    }

    pub fn run_terminal_command(&self, command: &str) -> Value {
        let trimmed = command.trim();
        if trimmed.is_empty() {
            return json!({ "ok": false, "error": "请输入要执行的终端命令" });
        }
        if self.state.lock().unwrap().running {
            return self.send_terminal_input(command, true);
        }
        self.append_log(&format!("{}$ {trimmed}\n", format_hms_bracket()));

        #[cfg(windows)]
        let (prog, args) = ("cmd.exe".to_owned(), vec!["/C".to_owned(), trimmed.to_owned()]);
        #[cfg(not(windows))]
        let (prog, args) = ("/bin/sh".to_owned(), vec!["-lc".to_owned(), trimmed.to_owned()]);

        let title = format!("终端命令：{}", trimmed.chars().take(48).collect::<String>());
        self.start_pipeline(
            "terminal",
            &title,
            vec![PipelineStep {
                step_id: "terminal".to_owned(),
                label: trimmed.to_owned(),
                program: prog,
                args,
                temp_file_to_cleanup: None,
                allow_failure: true,
                suppress_global_args: true,
                expect_result_marker: false,
            }],
            json!({}),
        )
    }

    pub fn open_external_url(&self, url: &str) -> Value {
        let trimmed = url.trim();
        if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
            return json!({ "ok": false, "error": "无效的链接地址" });
        }
        let ok = open_os_target(trimmed);
        json!({ "ok": ok, "url": trimmed })
    }

    pub fn reveal_local_path(&self, local_path: &str) -> Value {
        let path_str = normalize_local_path(local_path);
        let p = Path::new(&path_str);
        if path_str.is_empty() || !p.exists() {
            return json!({ "ok": false, "error": "本地文件或目录不存在" });
        }
        #[cfg(target_os = "macos")]
        {
            let mut cmd = Command::new("open");
            if p.is_dir() {
                cmd.arg(p);
            } else {
                cmd.arg("-R").arg(p);
            }
            let _ = cmd.spawn();
        }
        #[cfg(windows)]
        {
            let native = path_str.replace('/', "\\");
            let mut cmd = Command::new("explorer.exe");
            if p.is_dir() {
                cmd.arg(&native);
            } else {
                cmd.arg(format!("/select,{native}"));
            }
            let _ = cmd.spawn();
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            let dir = if p.is_dir() {
                p
            } else {
                p.parent().unwrap_or(p)
            };
            let _ = Command::new("xdg-open").arg(dir).spawn();
        }
        json!({ "ok": true })
    }

    pub fn install_cli(&self) -> Value {
        if cfg!(windows) {
            return json!({
                "ok": false,
                "error": "云端算力直连 CLI 目前仅支持 macOS / Linux，Windows 可使用下方 Notebook 模板导出与网页入口。",
            });
        }
        if let Some(uv) = find_binary_with_common_paths("uv") {
            return self.start_pipeline(
                "install_cli",
                "安装云端算力 CLI",
                vec![PipelineStep {
                    step_id: "install".into(),
                    label: "通过 uv 安装/升级云端算力 CLI".into(),
                    program: uv.to_string_lossy().to_string(),
                    args: vec![
                        "tool".into(),
                        "install".into(),
                        "--upgrade".into(),
                        "google-colab-cli".into(),
                    ],
                    temp_file_to_cleanup: None,
                    allow_failure: false,
                    suppress_global_args: true,
                    expect_result_marker: false,
                }],
                json!({}),
            );
        }
        if let Some(py) = find_binary_with_common_paths("python3") {
            return self.start_pipeline(
                "install_cli",
                "安装云端算力 CLI",
                vec![PipelineStep {
                    step_id: "install".into(),
                    label: "通过 pip3 安装/升级云端算力 CLI".into(),
                    program: py.to_string_lossy().to_string(),
                    args: vec![
                        "-m".into(),
                        "pip".into(),
                        "install".into(),
                        "--user".into(),
                        "--upgrade".into(),
                        "google-colab-cli".into(),
                    ],
                    temp_file_to_cleanup: None,
                    allow_failure: false,
                    suppress_global_args: true,
                    expect_result_marker: false,
                }],
                json!({}),
            );
        }
        json!({
            "ok": false,
            "error": "未检测到 uv 或 python3，请先安装 uv (https://docs.astral.sh/uv/)",
        })
    }

    pub fn check_account_and_usage(&self) -> Value {
        let Some(colab) = find_colab_binary() else {
            return json!({ "ok": false, "error": "尚未安装云端算力 CLI，请先点击「一键安装算力 CLI」" });
        };
        let c = colab.to_string_lossy().to_string();
        self.start_pipeline(
            "account_sync",
            "登录并同步云端算力状态",
            vec![
                step("whoami", "验证云端账号 OAuth 凭据（首次会打开浏览器授权）", &c, &["whoami"], false),
                step("usage", "查询云端算力配额与消耗速率", &c, &["usage"], true),
                step("sessions", "同步云端活跃会话列表", &c, &["sessions"], true),
                step("status", "检查本地会话状态", &c, &["status"], true),
            ],
            json!({}),
        )
    }

    pub fn logout_account(&self) -> Value {
        let Some(colab) = find_colab_binary() else {
            return json!({ "ok": false, "error": "尚未安装 google-colab-cli" });
        };
        let c = colab.to_string_lossy().to_string();
        let mut steps = vec![step(
            "cli_logout",
            "执行 colab logout（如版本支持）",
            &c,
            &["logout"],
            true,
        )];
        if let Some(venv_py) = resolve_colab_venv_python(&colab) {
            let py_clear = "import os\n\
                for p in (os.path.expanduser('~/.config/colab-cli/token.json'),):\n\
                    if os.path.exists(p):\n\
                        os.remove(p)\n\
                try:\n\
                    import keyring\n\
                    keyring.delete_password('google-colab-cli', 'oauth_token')\n\
                    print('[MIPO] 已清除系统钥匙串中的 Colab OAuth 令牌')\n\
                except Exception as e:\n\
                    print(f'[MIPO] 钥匙串清理状态: {e}')\n";
            if let Some(tmp) = write_temp_python_script("logout", py_clear) {
                steps.push(PipelineStep {
                    step_id: "keyring_clear".into(),
                    label: "清理本地 OAuth 缓存凭据".into(),
                    program: venv_py,
                    args: vec![tmp.to_string_lossy().to_string()],
                    temp_file_to_cleanup: Some(tmp),
                    allow_failure: true,
                    suppress_global_args: true,
                    expect_result_marker: false,
                });
            }
        }
        self.start_pipeline("logout", "退出云端算力账号", steps, json!({}))
    }

    pub fn refresh_sessions(&self) -> Value {
        let Some(colab) = find_colab_binary() else {
            return json!({ "ok": false, "error": "尚未安装 google-colab-cli" });
        };
        let c = colab.to_string_lossy().to_string();
        self.start_pipeline(
            "refresh_sessions",
            "刷新云端算力会话与状态",
            vec![
                step("sessions", "查询云端算力会话列表", &c, &["sessions"], false),
                step("status", "读取会话 IDLE/BUSY 状态", &c, &["status"], true),
                step("usage", "查询账户算力单元余额", &c, &["usage"], true),
                step("whoami", "同步云端账号信息", &c, &["whoami"], true),
            ],
            json!({}),
        )
    }

    pub fn create_session(
        &self,
        session_name: &str,
        accel_kind: &str,
        accel_name: &str,
        high_mem: bool,
    ) -> Value {
        let Some(colab) = find_colab_binary() else {
            return json!({ "ok": false, "error": "尚未安装 google-colab-cli" });
        };
        let c = colab.to_string_lossy().to_string();
        let safe = sanitize_session_name(session_name);
        let kind = accel_kind.trim().to_ascii_lowercase();
        let accel = accel_name.trim().to_ascii_uppercase();

        let mut args = vec!["new".into(), "-s".into(), safe.clone()];
        let mut hw_label = "CPU".to_owned();
        if kind == "gpu" && !accel.is_empty() {
            args.push("--gpu".into());
            args.push(accel.clone());
            hw_label = format!("GPU {accel}");
        } else if kind == "tpu" && !accel.is_empty() {
            args.push("--tpu".into());
            args.push(accel.clone());
            hw_label = format!("TPU {accel}");
        }
        if high_mem {
            let native_hm = matches!(accel.as_str(), "H100" | "L4" | "V5E1" | "V6E1");
            if !native_hm {
                args.push("--high-mem".into());
                hw_label.push_str(" (高内存)");
            } else {
                self.append_log(&format!(
                    "{}[MIPO] {accel} 运行时原生即为高内存规格，已自动省略 --high-mem 以避免 400 参数冲突\n",
                    format_hms_bracket()
                ));
            }
        }

        let mut steps = vec![
            PipelineStep {
                step_id: "create".into(),
                label: format!("申请云端 {hw_label} 运行时 [{safe}]"),
                program: c.clone(),
                args,
                temp_file_to_cleanup: None,
                allow_failure: false,
                suppress_global_args: false,
                expect_result_marker: false,
            },
            step("sessions", "刷新云端会话列表", &c, &["sessions"], true),
            step("status", "获取会话状态", &c, &["status"], true),
            step("usage", "更新算力消耗速率", &c, &["usage"], true),
        ];

        if let Some(tmp) = write_temp_python_script("gpu_check", &build_gpu_inspect_python_script()) {
            steps.push(PipelineStep {
                step_id: "gpu_inspect".into(),
                label: format!("读取云端硬件规格（CPU / 显存 / 内存 / 磁盘）[{safe}]"),
                program: c,
                args: vec![
                    "exec".into(),
                    "-s".into(),
                    safe.clone(),
                    "-f".into(),
                    tmp.to_string_lossy().to_string(),
                    "--timeout".into(),
                    "20".into(),
                ],
                temp_file_to_cleanup: Some(tmp),
                allow_failure: true,
                suppress_global_args: false,
                expect_result_marker: true,
            });
        }

        self.start_pipeline(
            "create_session",
            &format!("创建云端 {hw_label} 会话 [{safe}]"),
            steps,
            json!({ "sessionName": safe }),
        )
    }

    pub fn stop_session(&self, session_name: &str) -> Value {
        let Some(colab) = find_colab_binary() else {
            return json!({ "ok": false, "error": "尚未安装 google-colab-cli" });
        };
        let c = colab.to_string_lossy().to_string();
        let safe = sanitize_session_name(session_name);
        self.start_pipeline(
            "stop_session",
            &format!("释放云端会话 [{safe}]"),
            vec![
                step("stop", &format!("停止并释放云端 VM [{safe}]"), &c, &["stop", "-s", &safe], false),
                step("sessions", "刷新剩余会话", &c, &["sessions"], true),
                step("usage", "更新算力消耗速率", &c, &["usage"], true),
            ],
            json!({ "sessionName": safe }),
        )
    }

    pub fn restart_kernel(&self, session_name: &str) -> Value {
        let Some(colab) = find_colab_binary() else {
            return json!({ "ok": false, "error": "尚未安装 google-colab-cli" });
        };
        let c = colab.to_string_lossy().to_string();
        let safe = sanitize_session_name(session_name);
        self.start_pipeline(
            "restart_kernel",
            &format!("重启内核 [{safe}]"),
            vec![step(
                "restart",
                &format!("重启会话 [{safe}] 的 Jupyter 内核"),
                &c,
                &["restart-kernel", "-s", &safe],
                false,
            )],
            json!({ "sessionName": safe }),
        )
    }

    pub fn open_session_url(&self, session_name: &str) -> Value {
        let Some(colab) = find_colab_binary() else {
            return json!({ "ok": false, "error": "尚未安装 google-colab-cli" });
        };
        let c = colab.to_string_lossy().to_string();
        let safe = sanitize_session_name(session_name);
        self.start_pipeline(
            "open_url",
            &format!("打开云端网页视图 [{safe}]"),
            vec![step(
                "url",
                &format!("在浏览器中挂载当前会话 [{safe}]"),
                &c,
                &["url", "-s", &safe, "--open"],
                false,
            )],
            json!({ "sessionName": safe }),
        )
    }

    pub fn inspect_gpu(&self, session_name: &str) -> Value {
        let Some(colab) = find_colab_binary() else {
            return json!({ "ok": false, "error": "尚未安装 google-colab-cli" });
        };
        let c = colab.to_string_lossy().to_string();
        let safe = sanitize_session_name(session_name);
        let Some(tmp) = write_temp_python_script("gpu_check", &build_gpu_inspect_python_script()) else {
            return json!({ "ok": false, "error": "创建临时检测脚本失败" });
        };
        self.start_pipeline(
            "gpu_inspect",
            &format!("检测云端硬件规格 [{safe}]"),
            vec![PipelineStep {
                step_id: "gpu_inspect".into(),
                label: format!("在会话 [{safe}] 上执行硬件规格检测（CPU / 显存 / 内存 / 磁盘）"),
                program: c,
                args: vec![
                    "exec".into(),
                    "-s".into(),
                    safe.clone(),
                    "-f".into(),
                    tmp.to_string_lossy().to_string(),
                    "--timeout".into(),
                    "20".into(),
                ],
                temp_file_to_cleanup: Some(tmp),
                allow_failure: false,
                suppress_global_args: false,
                expect_result_marker: true,
            }],
            json!({ "sessionName": safe }),
        )
    }

    pub fn run_colab_llm_chat(&self, request: &Value) -> Value {
        let Some(colab) = find_colab_binary() else {
            return json!({ "ok": false, "error": "尚未安装 google-colab-cli" });
        };
        let c = colab.to_string_lossy().to_string();
        let safe = sanitize_session_name(request.get("sessionName").and_then(Value::as_str).unwrap_or(""));
        let model_id = request
            .get("modelId")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Qwen/Qwen2.5-3B-Instruct");
        let hf_tok = request
            .get("hfToken")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        let preload_only = request
            .get("preloadOnly")
            .and_then(Value::as_bool)
            .unwrap_or(false);

        let Some(tmp) = write_temp_python_script("llm_run", &build_llm_python_script(request)) else {
            return json!({ "ok": false, "error": "写入临时推理脚本失败" });
        };
        let mut args = vec![
            "exec".into(),
            "-s".into(),
            safe.clone(),
            "-f".into(),
            tmp.to_string_lossy().to_string(),
            "--timeout".into(),
            "0".into(),
        ];
        if !hf_tok.is_empty() {
            args.push("--env".into());
            args.push(format!("HF_TOKEN={hf_tok}"));
        }
        let label = if preload_only {
            format!("预加载开源大模型 {model_id} 到云端 GPU")
        } else {
            format!("在云端 GPU [{safe}] 上运行 {model_id}")
        };
        let title = if preload_only {
            format!("预加载模型 {model_id}")
        } else {
            format!("云端 GPU 大模型推理 ({model_id})")
        };
        self.start_pipeline(
            "llm_chat",
            &title,
            vec![PipelineStep {
                step_id: "llm_exec".into(),
                label,
                program: c,
                args,
                temp_file_to_cleanup: Some(tmp),
                allow_failure: false,
                suppress_global_args: false,
                expect_result_marker: true,
            }],
            json!({ "sessionName": safe, "modelId": model_id }),
        )
    }

    pub fn unload_colab_models(&self, session_name: &str) -> Value {
        let Some(colab) = find_colab_binary() else {
            return json!({ "ok": false, "error": "尚未安装 google-colab-cli" });
        };
        let c = colab.to_string_lossy().to_string();
        let safe = sanitize_session_name(session_name);
        let Some(tmp) = write_temp_python_script("unload", &build_unload_models_python_script()) else {
            return json!({ "ok": false, "error": "写入显存清理脚本失败" });
        };
        self.start_pipeline(
            "unload_models",
            &format!("释放云端 GPU 显存 [{safe}]"),
            vec![PipelineStep {
                step_id: "unload".into(),
                label: format!("释放会话 [{safe}] 中缓存的大模型与视频管线显存"),
                program: c,
                args: vec![
                    "exec".into(),
                    "-s".into(),
                    safe.clone(),
                    "-f".into(),
                    tmp.to_string_lossy().to_string(),
                    "--timeout".into(),
                    "20".into(),
                ],
                temp_file_to_cleanup: Some(tmp),
                allow_failure: false,
                suppress_global_args: false,
                expect_result_marker: true,
            }],
            json!({ "sessionName": safe }),
        )
    }

    pub fn run_colab_media_job(&self, request: &Value) -> Value {
        let Some(colab) = find_colab_binary() else {
            return json!({ "ok": false, "error": "尚未安装 google-colab-cli" });
        };
        let c = colab.to_string_lossy().to_string();
        let safe = sanitize_session_name(request.get("sessionName").and_then(Value::as_str).unwrap_or(""));
        let preset_id = request
            .get("presetId")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("wan21-1.3b");
        let prompt = request
            .get("prompt")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        let hf_tok = request
            .get("hfToken")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        let ref_local = normalize_local_path(
            request
                .get("refImageLocalPath")
                .and_then(Value::as_str)
                .unwrap_or(""),
        );

        if preset_id != "svd-xt" && prompt.is_empty() {
            return json!({ "ok": false, "error": "请先输入画面提示词 (Prompt)" });
        }
        if preset_id == "svd-xt" && (ref_local.is_empty() || !Path::new(&ref_local).exists()) {
            return json!({ "ok": false, "error": "SVD 图生视频模式需要先选择本地首帧参考图片" });
        }

        let mut out_dir = normalize_local_path(
            request.get("outputDir").and_then(Value::as_str).unwrap_or(""),
        );
        if out_dir.is_empty() {
            out_dir = self.state.lock().unwrap().default_output_dir.clone();
        }
        let _ = fs::create_dir_all(&out_dir);

        let ts = format_file_ts();
        let ext = if preset_id == "sdxl-turbo" { "png" } else { "mp4" };
        let file_base = format!("mipo_{}_{ts}.{ext}", sanitize_file_stem(preset_id));
        let remote_output_path = format!("/content/mipo_outputs/{file_base}");
        let local_output_path = Path::new(&out_dir)
            .join(&file_base)
            .to_string_lossy()
            .to_string();

        let mut steps = Vec::new();
        let mut remote_ref_path = String::new();
        if !ref_local.is_empty() && Path::new(&ref_local).exists() {
            let fname = Path::new(&ref_local)
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "ref.png".to_owned());
            remote_ref_path = format!("/content/mipo_inputs/ref_{ts}_{fname}");
            if let Some(mkdir_tmp) = write_temp_python_script(
                "mkdir",
                "import os; os.makedirs('/content/mipo_inputs', exist_ok=True); os.makedirs('/content/mipo_outputs', exist_ok=True)\n",
            ) {
                steps.push(PipelineStep {
                    step_id: "mkdir_inputs".into(),
                    label: "准备云端工作目录 /content/mipo_inputs".into(),
                    program: c.clone(),
                    args: vec![
                        "exec".into(),
                        "-s".into(),
                        safe.clone(),
                        "-f".into(),
                        mkdir_tmp.to_string_lossy().to_string(),
                        "--timeout".into(),
                        "60".into(),
                    ],
                    temp_file_to_cleanup: Some(mkdir_tmp),
                    allow_failure: false,
                    suppress_global_args: false,
                    expect_result_marker: false,
                });
            }
            steps.push(PipelineStep {
                step_id: "upload_ref".into(),
                label: format!("上传首帧参考图到云端：{remote_ref_path}"),
                program: c.clone(),
                args: vec![
                    "upload".into(),
                    "-s".into(),
                    safe.clone(),
                    ref_local,
                    remote_ref_path.clone(),
                ],
                temp_file_to_cleanup: None,
                allow_failure: false,
                suppress_global_args: false,
                expect_result_marker: false,
            });
        }

        let Some(media_tmp) = write_temp_python_script(
            "media_gen",
            &build_media_python_script(request, &remote_ref_path, &remote_output_path),
        ) else {
            return json!({ "ok": false, "error": "写入云端视频/图像生成脚本失败" });
        };
        let mut exec_args = vec![
            "exec".into(),
            "-s".into(),
            safe.clone(),
            "-f".into(),
            media_tmp.to_string_lossy().to_string(),
            "--timeout".into(),
            "0".into(),
        ];
        if !hf_tok.is_empty() {
            exec_args.push("--env".into());
            exec_args.push(format!("HF_TOKEN={hf_tok}"));
        }
        steps.push(PipelineStep {
            step_id: "media_exec".into(),
            label: format!("在云端 GPU [{safe}] 上执行 {preset_id} 生成任务"),
            program: c,
            args: exec_args,
            temp_file_to_cleanup: Some(media_tmp),
            allow_failure: false,
            suppress_global_args: false,
            expect_result_marker: true,
        });

        self.start_pipeline(
            "media",
            &format!("云端 GPU 生成 ({preset_id})"),
            steps,
            json!({
                "sessionName": safe,
                "presetId": preset_id,
                "prompt": prompt,
                "localOutputPath": local_output_path,
                "remoteOutputPath": remote_output_path,
            }),
        )
    }

    pub fn run_python_code(&self, session_name: &str, code: &str, hf_token: &str) -> Value {
        let Some(colab) = find_colab_binary() else {
            return json!({ "ok": false, "error": "尚未安装 google-colab-cli" });
        };
        if code.trim().is_empty() {
            return json!({ "ok": false, "error": "请输入要执行的 Python 代码" });
        }
        let safe = sanitize_session_name(session_name);
        let Some(tmp) = write_temp_python_script("custom", code) else {
            return json!({ "ok": false, "error": "写入临时脚本失败" });
        };
        let mut args = vec![
            "exec".into(),
            "-s".into(),
            safe.clone(),
            "-f".into(),
            tmp.to_string_lossy().to_string(),
            "--timeout".into(),
            "0".into(),
        ];
        if !hf_token.trim().is_empty() {
            args.push("--env".into());
            args.push(format!("HF_TOKEN={}", hf_token.trim()));
        }
        self.start_pipeline(
            "python_code",
            &format!("执行云端 Python 脚本 [{safe}]"),
            vec![PipelineStep {
                step_id: "custom_exec".into(),
                label: format!("在云端会话 [{safe}] 执行自定义 Python 脚本"),
                program: colab.to_string_lossy().to_string(),
                args,
                temp_file_to_cleanup: Some(tmp),
                allow_failure: false,
                suppress_global_args: false,
                expect_result_marker: false,
            }],
            json!({ "sessionName": safe }),
        )
    }

    pub fn run_bootstrap_script(
        &self,
        session_name: &str,
        code: &str,
        hf_token: &str,
        restart_kernel: bool,
    ) -> Value {
        let Some(colab) = find_colab_binary() else {
            return json!({ "ok": false, "error": "尚未安装 google-colab-cli" });
        };
        if code.trim().is_empty() {
            return json!({ "ok": false, "error": "初始化脚本内容为空" });
        }
        let safe = sanitize_session_name(session_name);
        let c = colab.to_string_lossy().to_string();
        let Some(tmp) = write_temp_python_script("bootstrap", code) else {
            return json!({ "ok": false, "error": "写入初始化脚本失败" });
        };
        let mut args = vec![
            "exec".into(),
            "-s".into(),
            safe.clone(),
            "-f".into(),
            tmp.to_string_lossy().to_string(),
            "--timeout".into(),
            "0".into(),
        ];
        if !hf_token.trim().is_empty() {
            args.push("--env".into());
            args.push(format!("HF_TOKEN={}", hf_token.trim()));
        }
        let mut steps = vec![PipelineStep {
            step_id: "bootstrap_exec".into(),
            label: format!("在新会话 [{safe}] 执行自动初始化脚本"),
            program: c.clone(),
            args,
            temp_file_to_cleanup: Some(tmp),
            allow_failure: false,
            suppress_global_args: false,
            expect_result_marker: false,
        }];
        if restart_kernel {
            steps.push(PipelineStep {
                step_id: "restart_kernel".into(),
                label: format!("重启会话 [{safe}] 内核使初始化环境立即生效"),
                program: c,
                args: vec!["restart-kernel".into(), "-s".into(), safe.clone()],
                temp_file_to_cleanup: None,
                allow_failure: false,
                suppress_global_args: false,
                expect_result_marker: false,
            });
        }
        let title = if restart_kernel {
            format!("新会话自动初始化并重启内核 [{safe}]")
        } else {
            format!("新会话自动初始化 [{safe}]")
        };
        self.start_pipeline(
            "bootstrap",
            &title,
            steps,
            json!({
                "sessionName": safe,
                "restartedKernel": restart_kernel,
            }),
        )
    }

    pub fn run_local_script_file(&self, session_name: &str, file_path: &str, hf_token: &str) -> Value {
        let Some(colab) = find_colab_binary() else {
            return json!({ "ok": false, "error": "尚未安装 google-colab-cli" });
        };
        let local = normalize_local_path(file_path);
        if local.is_empty() || !Path::new(&local).exists() {
            return json!({ "ok": false, "error": format!("本地脚本文件不存在：{local}") });
        }
        let safe = sanitize_session_name(session_name);
        let fname = Path::new(&local)
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| local.clone());
        let mut args = vec![
            "exec".into(),
            "-s".into(),
            safe.clone(),
            "-f".into(),
            local,
            "--timeout".into(),
            "0".into(),
        ];
        if !hf_token.trim().is_empty() {
            args.push("--env".into());
            args.push(format!("HF_TOKEN={}", hf_token.trim()));
        }
        self.start_pipeline(
            "local_file",
            &format!("云端运行 {fname}"),
            vec![PipelineStep {
                step_id: "file_exec".into(),
                label: format!("将本地文件 {fname} 发送到云端 [{safe}] 执行"),
                program: colab.to_string_lossy().to_string(),
                args,
                temp_file_to_cleanup: None,
                allow_failure: false,
                suppress_global_args: false,
                expect_result_marker: false,
            }],
            json!({ "sessionName": safe }),
        )
    }

    pub fn install_remote_packages(
        &self,
        session_name: &str,
        packages: &[String],
        upgrade: bool,
        restart_kernel: bool,
    ) -> Value {
        let Some(colab) = find_colab_binary() else {
            return json!({ "ok": false, "error": "尚未安装 google-colab-cli" });
        };
        let clean: Vec<String> = packages
            .iter()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        if clean.is_empty() {
            return json!({ "ok": false, "error": "请填写至少一个 Python 包名" });
        }
        let safe = sanitize_session_name(session_name);
        let c = colab.to_string_lossy().to_string();
        let needs_pip_exec = upgrade
            || clean.iter().any(|p| {
                p.contains("git+")
                    || p.contains("://")
                    || p.contains("==")
                    || p.contains(">=")
                    || p.contains("<=")
                    || p.contains('[')
            });

        let mut steps = Vec::new();
        if needs_pip_exec {
            let script = build_pip_upgrade_python_script(&clean, upgrade);
            let Some(tmp) = write_temp_python_script("pip_pkgs", &script) else {
                return json!({ "ok": false, "error": "写入依赖安装脚本失败" });
            };
            steps.push(PipelineStep {
                step_id: "install_pkgs".into(),
                label: format!(
                    "在云端 VM [{safe}] {}依赖：{}",
                    if upgrade { "升级" } else { "安装" },
                    clean.join(" ")
                ),
                program: c.clone(),
                args: vec![
                    "exec".into(),
                    "-s".into(),
                    safe.clone(),
                    "-f".into(),
                    tmp.to_string_lossy().to_string(),
                    "--timeout".into(),
                    "0".into(),
                ],
                temp_file_to_cleanup: Some(tmp),
                allow_failure: false,
                suppress_global_args: false,
                expect_result_marker: false,
            });
        } else {
            let mut args = vec!["install".into(), "-s".into(), safe.clone()];
            args.extend(clean.clone());
            steps.push(PipelineStep {
                step_id: "install_pkgs".into(),
                label: format!("在云端 VM [{safe}] 安装依赖：{}", clean.join(" ")),
                program: c.clone(),
                args,
                temp_file_to_cleanup: None,
                allow_failure: false,
                suppress_global_args: false,
                expect_result_marker: false,
            });
        }

        if restart_kernel {
            steps.push(PipelineStep {
                step_id: "restart_kernel".into(),
                label: format!("重启会话 [{safe}] 的 Jupyter 内核使新版本立即生效"),
                program: c,
                args: vec!["restart-kernel".into(), "-s".into(), safe.clone()],
                temp_file_to_cleanup: None,
                allow_failure: false,
                suppress_global_args: false,
                expect_result_marker: false,
            });
        }

        let title = if restart_kernel {
            format!(
                "{}云端依赖并重启内核 [{safe}]",
                if upgrade { "升级" } else { "安装" }
            )
        } else if upgrade {
            format!("升级云端依赖 [{safe}]")
        } else {
            format!("云端安装依赖 [{safe}]")
        };

        self.start_pipeline(
            "install_pkgs",
            &title,
            steps,
            json!({
                "sessionName": safe,
                "packages": clean,
                "upgraded": upgrade,
                "restartedKernel": restart_kernel,
            }),
        )
    }

    pub fn upgrade_transformers(
        &self,
        session_name: &str,
        from_git: bool,
        restart_kernel: bool,
    ) -> Value {
        let pkg = if from_git {
            "git+https://github.com/huggingface/transformers.git".to_owned()
        } else {
            "transformers".to_owned()
        };
        self.install_remote_packages(session_name, &[pkg], true, restart_kernel)
    }

    pub fn list_remote_files(&self, session_name: &str, remote_path: &str) -> Value {
        let Some(colab) = find_colab_binary() else {
            return json!({ "ok": false, "error": "尚未安装 google-colab-cli" });
        };
        let safe = sanitize_session_name(session_name);
        let p = remote_path.trim();
        let path = if p.is_empty() { "content" } else { p };
        self.start_pipeline(
            "remote_ls",
            &format!("浏览云端文件 ({path})"),
            vec![step(
                "remote_ls",
                &format!("列出云端目录 {path}"),
                &colab.to_string_lossy(),
                &["ls", "-s", &safe, path],
                false,
            )],
            json!({ "remotePath": path, "sessionName": safe }),
        )
    }

    pub fn upload_local_file(&self, session_name: &str, local_path: &str, remote_path: &str) -> Value {
        let Some(colab) = find_colab_binary() else {
            return json!({ "ok": false, "error": "尚未安装 google-colab-cli" });
        };
        let local = normalize_local_path(local_path);
        if local.is_empty() || !Path::new(&local).exists() {
            return json!({ "ok": false, "error": "本地文件不存在" });
        }
        let safe = sanitize_session_name(session_name);
        let fname = Path::new(&local)
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "file".to_owned());
        let remote = if remote_path.trim().is_empty() {
            format!("/content/{fname}")
        } else {
            remote_path.trim().to_owned()
        };
        self.start_pipeline(
            "upload",
            "上传文件到云端",
            vec![step(
                "upload",
                &format!("上传 {fname} → {remote}"),
                &colab.to_string_lossy(),
                &["upload", "-s", &safe, &local, &remote],
                false,
            )],
            json!({ "sessionName": safe }),
        )
    }

    pub fn download_remote_file(&self, session_name: &str, remote_path: &str, local_path: &str) -> Value {
        let Some(colab) = find_colab_binary() else {
            return json!({ "ok": false, "error": "尚未安装 google-colab-cli" });
        };
        let remote = remote_path.trim();
        let local = normalize_local_path(local_path);
        if remote.is_empty() || local.is_empty() {
            return json!({ "ok": false, "error": "请指定云端路径与本地保存路径" });
        }
        if let Some(parent) = Path::new(&local).parent() {
            let _ = fs::create_dir_all(parent);
        }
        let safe = sanitize_session_name(session_name);
        self.start_pipeline(
            "download",
            "从云端下载文件",
            vec![step(
                "download",
                &format!("下载 {remote} → {local}"),
                &colab.to_string_lossy(),
                &["download", "-s", &safe, remote, &local],
                false,
            )],
            json!({ "localPath": local, "sessionName": safe }),
        )
    }

    pub fn delete_remote_file(&self, session_name: &str, remote_path: &str) -> Value {
        let Some(colab) = find_colab_binary() else {
            return json!({ "ok": false, "error": "尚未安装 google-colab-cli" });
        };
        let remote = remote_path.trim();
        if remote.is_empty() {
            return json!({ "ok": false, "error": "请指定要删除的云端路径" });
        }
        let safe = sanitize_session_name(session_name);
        self.start_pipeline(
            "delete_file",
            "删除云端文件",
            vec![step(
                "rm",
                &format!("删除云端文件 {remote}"),
                &colab.to_string_lossy(),
                &["rm", "-s", &safe, remote],
                false,
            )],
            json!({ "sessionName": safe }),
        )
    }

    pub fn remove_output_record(&self, output_id: &str) -> Value {
        self.ensure_state_loaded();
        let removed = {
            let mut st = self.state.lock().unwrap();
            let before = st.outputs.len();
            st.outputs
                .retain(|o| o.get("id").and_then(Value::as_str) != Some(output_id));
            st.outputs.len() != before
        };
        if removed {
            self.save_outputs_index();
            self.emit_outputs_changed();
            json!({ "ok": true })
        } else {
            json!({ "ok": false })
        }
    }

    pub fn preview_media_output(&self, output_id: &str) -> Value {
        self.ensure_state_loaded();
        let rec_opt = {
            let st = self.state.lock().unwrap();
            st.outputs
                .iter()
                .find(|o| o.get("id").and_then(Value::as_str) == Some(output_id))
                .cloned()
        };
        let Some(mut rec) = rec_opt else {
            return json!({ "ok": false, "error": "未找到该云端生成记录" });
        };
        let preview_p = rec.get("previewPath").and_then(Value::as_str).unwrap_or("");
        let local_p = rec.get("localPath").and_then(Value::as_str).unwrap_or("");
        let existing = if !preview_p.is_empty() && Path::new(preview_p).exists() {
            preview_p.to_owned()
        } else if !local_p.is_empty() && Path::new(local_p).exists() {
            local_p.to_owned()
        } else {
            String::new()
        };

        if !existing.is_empty() {
            if !self.gateway.ensure_preview_server() {
                return json!({ "ok": false, "error": "启动本地预览流媒体服务失败" });
            }
            if let Some(obj) = rec.as_object_mut() {
                obj.insert("previewPath".into(), json!(existing));
                obj.insert("previewReady".into(), json!(true));
            }
            {
                let mut st = self.state.lock().unwrap();
                if let Some(slot) = st
                    .outputs
                    .iter_mut()
                    .find(|o| o.get("id").and_then(Value::as_str) == Some(output_id))
                {
                    *slot = rec.clone();
                }
            }
            self.gateway.register_preview_file(output_id, rec.clone());
            let payload = json!({
                "ok": true,
                "ready": true,
                "outputId": output_id,
                "previewPath": existing,
                "previewUrl": self.gateway.preview_page_url(output_id),
                "mediaUrl": self.gateway.preview_media_url(output_id),
                "record": rec,
            });
            self.emit("mediaPreviewReady", payload.clone());
            return payload;
        }

        let Some(colab) = find_colab_binary() else {
            return json!({ "ok": false, "error": "尚未安装 google-colab-cli" });
        };
        let remote_path = rec
            .get("remotePath")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("")
            .to_owned();
        let sess_name = sanitize_session_name(
            rec.get("sessionName").and_then(Value::as_str).unwrap_or(""),
        );
        if remote_path.is_empty() || sess_name.is_empty() {
            return json!({ "ok": false, "error": "缺少云端文件路径或会话信息，无法拉取预览" });
        }
        let ext = if rec.get("kind").and_then(Value::as_str) == Some("image") {
            "png"
        } else {
            "mp4"
        };
        let cache_target = self
            .preview_cache_dir()
            .join(format!("{output_id}.{ext}"))
            .to_string_lossy()
            .to_string();
        let fname = Path::new(&remote_path)
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| remote_path.clone());
        self.start_pipeline(
            "media_preview",
            &format!("加载应用内预览 ({fname})"),
            vec![step(
                "media_preview_fetch",
                &format!("拉取预览缓存（不写入下载目录）：{fname}"),
                &colab.to_string_lossy(),
                &["download", "-s", &sess_name, &remote_path, &cache_target],
                false,
            )],
            json!({
                "outputId": output_id,
                "previewPath": cache_target,
                "sessionName": sess_name,
            }),
        )
    }

    pub fn download_media_output(&self, output_id: &str, target_path: &str) -> Value {
        self.ensure_state_loaded();
        let (rec_opt, default_dir) = {
            let st = self.state.lock().unwrap();
            let rec = st
                .outputs
                .iter()
                .find(|o| o.get("id").and_then(Value::as_str) == Some(output_id))
                .cloned();
            (rec, st.default_output_dir.clone())
        };
        let Some(mut rec) = rec_opt else {
            return json!({ "ok": false, "error": "未找到该生成记录" });
        };
        let remote_path = rec
            .get("remotePath")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("")
            .to_owned();
        let ext = if rec.get("kind").and_then(Value::as_str) == Some("image") {
            "png"
        } else {
            "mp4"
        };
        let default_fname = if remote_path.is_empty() {
            format!("{output_id}.{ext}")
        } else {
            Path::new(&remote_path)
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| format!("{output_id}.{ext}"))
        };

        let mut dest = normalize_local_path(target_path);
        if dest.is_empty() {
            let _ = fs::create_dir_all(&default_dir);
            dest = Path::new(&default_dir)
                .join(&default_fname)
                .to_string_lossy()
                .to_string();
        } else if Path::new(&dest).is_dir() {
            dest = Path::new(&dest)
                .join(&default_fname)
                .to_string_lossy()
                .to_string();
        }
        if let Some(parent) = Path::new(&dest).parent() {
            let _ = fs::create_dir_all(parent);
        }

        let preview_p = rec.get("previewPath").and_then(Value::as_str).unwrap_or("");
        let local_p = rec.get("localPath").and_then(Value::as_str).unwrap_or("");
        let cached_src = if !preview_p.is_empty() && Path::new(preview_p).exists() {
            preview_p.to_owned()
        } else if !local_p.is_empty() && Path::new(local_p).exists() {
            local_p.to_owned()
        } else {
            String::new()
        };

        if !cached_src.is_empty() {
            let same = fs::canonicalize(&cached_src).ok() == fs::canonicalize(&dest).ok();
            if !same && fs::copy(&cached_src, &dest).is_err() {
                return json!({ "ok": false, "error": format!("保存到目标路径失败：{dest}") });
            }
            let sz = fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
            if let Some(obj) = rec.as_object_mut() {
                obj.insert("localPath".into(), json!(dest));
                obj.insert("downloaded".into(), json!(true));
                obj.insert("exists".into(), json!(true));
                obj.insert("previewReady".into(), json!(true));
                obj.insert("fileSizeBytes".into(), json!(sz));
            }
            {
                let mut st = self.state.lock().unwrap();
                if let Some(slot) = st
                    .outputs
                    .iter_mut()
                    .find(|o| o.get("id").and_then(Value::as_str) == Some(output_id))
                {
                    *slot = rec.clone();
                }
            }
            self.save_outputs_index();
            self.emit_outputs_changed();
            self.gateway.register_preview_file(output_id, rec.clone());
            let payload = json!({
                "ok": true,
                "outputId": output_id,
                "localPath": dest,
                "record": rec,
            });
            self.emit("mediaDownloadFinished", payload.clone());
            return payload;
        }

        let Some(colab) = find_colab_binary() else {
            return json!({ "ok": false, "error": "尚未安装 google-colab-cli" });
        };
        let sess_name = sanitize_session_name(
            rec.get("sessionName").and_then(Value::as_str).unwrap_or(""),
        );
        if remote_path.is_empty() || sess_name.is_empty() {
            return json!({ "ok": false, "error": "缺少云端文件路径或会话信息，无法下载" });
        }
        self.start_pipeline(
            "media_download",
            &format!("下载 {default_fname}"),
            vec![step(
                "media_download_explicit",
                &format!("下载云端产物到：{dest}"),
                &colab.to_string_lossy(),
                &["download", "-s", &sess_name, &remote_path, &dest],
                false,
            )],
            json!({
                "outputId": output_id,
                "localPath": dest,
                "sessionName": sess_name,
            }),
        )
    }

    fn start_pipeline(
        &self,
        kind: &str,
        title: &str,
        steps: Vec<PipelineStep>,
        context: Value,
    ) -> Value {
        if steps.is_empty() {
            return json!({ "ok": false, "error": "无可执行的命令步骤" });
        }
        let (task_id, cancel_flag) = {
            let mut st = self.state.lock().unwrap();
            if st.running {
                return json!({
                    "ok": false,
                    "error": format!("已有云端算力任务正在运行中（{}），请等待完成或先终止", st.active_task_title),
                });
            }
            let tid = format!("colab_{}", now_ms());
            let cf = Arc::new(AtomicBool::new(false));
            st.running = true;
            st.cancel_requested = cf.clone();
            st.active_task_id = tid.clone();
            st.active_task_kind = kind.to_owned();
            st.active_task_title = title.to_owned();
            st.active_progress = Value::Null;
            (tid, cf)
        };

        self.append_log(&format!("\n{}▶ {title}\n", format_hms_bracket()));
        self.emit_state_changed();

        let ctrl = self.clone();
        let kind_owned = kind.to_owned();
        let title_owned = title.to_owned();
        let tid_owned = task_id.clone();
        thread::spawn(move || {
            ctrl.run_pipeline_thread(tid_owned, kind_owned, title_owned, steps, context, cancel_flag);
        });

        json!({ "ok": true, "taskId": task_id })
    }

    fn run_pipeline_thread(
        &self,
        task_id: String,
        kind: String,
        title: String,
        steps: Vec<PipelineStep>,
        mut ctx: Value,
        cancel_flag: Arc<AtomicBool>,
    ) {
        let start_inst = Instant::now();
        let mut combined_stdout = String::new();
        let mut combined_stderr = String::new();
        let mut step_outputs: HashMap<String, Value> = HashMap::new();
        let temp_files: Vec<PathBuf> = steps
            .iter()
            .filter_map(|s| s.temp_file_to_cleanup.clone())
            .collect();

        let mut overall_ok = true;
        let mut error_message = String::new();

        for st_step in &steps {
            if cancel_flag.load(Ordering::SeqCst) {
                overall_ok = false;
                error_message = "任务已被用户取消".to_owned();
                break;
            }
            if !st_step.label.is_empty() {
                self.append_log(&format!("{}• {}\n", format_hms_bracket(), st_step.label));
            }
            let (global_args, env_map) = {
                let st = self.state.lock().unwrap();
                (build_global_colab_args(&st.auth_mode), build_process_env(&st))
            };
            let is_colab = Path::new(&st_step.program)
                .file_stem()
                .map(|s| s.to_string_lossy().eq_ignore_ascii_case("colab"))
                .unwrap_or(false);
            let mut final_args = Vec::new();
            if !st_step.suppress_global_args && is_colab {
                final_args.extend(global_args);
            }
            final_args.extend(st_step.args.clone());

            let mut cmd = Command::new(&st_step.program);
            cmd.args(&final_args)
                .envs(&env_map)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            mipo_sidecar_rpc::hide_console_window(&mut cmd);

            let mut child = match cmd.spawn() {
                Ok(c) => c,
                Err(e) => {
                    let msg = format!("进程启动失败：{e}");
                    self.append_log(&format!("{}{msg}\n", format_hms_bracket()));
                    if !st_step.allow_failure {
                        overall_ok = false;
                        error_message = msg;
                        break;
                    }
                    continue;
                }
            };

            let child_pid = child.id();
            let stdin = child.stdin.take();
            let stdout = child.stdout.take();
            let stderr = child.stderr.take();
            {
                let mut st = self.state.lock().unwrap();
                st.active_handle = Some(ActiveChildHandle { stdin, child_pid });
            }

            let step_out = Arc::new(Mutex::new(String::new()));
            let step_err = Arc::new(Mutex::new(String::new()));

            let ctrl_o = self.clone();
            let tid_o = task_id.clone();
            let so_c = step_out.clone();
            let out_handle = stdout.map(|out| {
                thread::spawn(move || {
                    stream_child_pipe(out, &so_c, &ctrl_o, &tid_o, false);
                })
            });

            let ctrl_e = self.clone();
            let tid_e = task_id.clone();
            let se_c = step_err.clone();
            let err_handle = stderr.map(|err| {
                thread::spawn(move || {
                    stream_child_pipe(err, &se_c, &ctrl_e, &tid_e, true);
                })
            });

            let wall_limit_secs: Option<u64> = match (kind.as_str(), st_step.step_id.as_str()) {
                ("gpu_inspect", "gpu_inspect") => Some(28),
                ("create_session", "gpu_inspect") => Some(28),
                ("unload_models", "unload") => Some(45),
                _ => None,
            };
            let mut timed_out = false;
            let status_res = if let Some(limit_secs) = wall_limit_secs {
                let step_start = Instant::now();
                let limit_dur = std::time::Duration::from_secs(limit_secs);
                loop {
                    match child.try_wait() {
                        Ok(Some(st)) => break Ok(st),
                        Ok(None) => {
                            if step_start.elapsed() >= limit_dur {
                                timed_out = true;
                                self.append_log(&format!(
                                    "{}[MIPO] 等待超时（{limit_secs}s），正在中止等待...\n",
                                    format_hms_bracket()
                                ));
                                terminate_pid(child_pid);
                                break child.wait();
                            }
                            thread::sleep(std::time::Duration::from_millis(120));
                        }
                        Err(e) => break Err(e),
                    }
                }
            } else {
                child.wait()
            };
            if let Some(h) = out_handle {
                let _ = h.join();
            }
            if let Some(h) = err_handle {
                let _ = h.join();
            }
            self.state.lock().unwrap().active_handle = None;

            let cur_out = step_out.lock().unwrap().clone();
            let cur_err = step_err.lock().unwrap().clone();
            combined_stdout.push_str(&cur_out);
            combined_stderr.push_str(&cur_err);

            let exit_code = status_res.as_ref().ok().and_then(|s| s.code()).unwrap_or(-1);
            let mut step_ok = !timed_out && status_res.map(|s| s.success()).unwrap_or(false);

            step_outputs.insert(
                st_step.step_id.clone(),
                json!({
                    "stdout": cur_out,
                    "stderr": cur_err,
                    "exitCode": exit_code,
                    "ok": step_ok,
                    "timedOut": timed_out,
                }),
            );

            if cancel_flag.load(Ordering::SeqCst) {
                overall_ok = false;
                error_message = "任务已被用户取消".to_owned();
                break;
            }

            if timed_out && !st_step.allow_failure {
                overall_ok = false;
                error_message = if kind == "gpu_inspect" {
                    "硬件规格探测超时：云端算力内核可能正处于 BUSY 状态（有上次未结束的任务仍在后台运行），请点击顶部「↻ 释放 BUSY 内核」或「重启内核」后再试。".to_owned()
                } else {
                    "云端操作等待超时：云端内核可能正忙，建议点击「重启内核」后重试。".to_owned()
                };
                break;
            }

            if step_ok && st_step.expect_result_marker {
                let parsed = extract_marked_json(&cur_out);
                if parsed
                    .as_ref()
                    .and_then(|v| v.get("ok"))
                    .and_then(Value::as_bool)
                    != Some(true)
                {
                    step_ok = false;
                }
            }

            if !step_ok && !st_step.allow_failure {
                let combined_step = format!("{cur_err}\n{cur_out}");
                let mut err = diagnose_colab_error(&combined_step);
                if err.is_empty() {
                    err = cur_err.trim().to_owned();
                }
                if err.is_empty() {
                    err = cur_out.trim().to_owned();
                }
                let chars: Vec<char> = err.chars().collect();
                if chars.len() > 600 {
                    err = chars[chars.len() - 600..].iter().collect();
                }
                if err.is_empty() {
                    err = format!("命令退出码 {exit_code}");
                }
                overall_ok = false;
                error_message = err;
                break;
            }

            if kind == "media"
                && st_step.step_id == "media_exec"
                && step_ok
                && let Some(parsed) = extract_marked_json(&cur_out)
                && let Some(ctx_obj) = ctx.as_object_mut()
            {
                ctx_obj.insert("mediaParsed".into(), parsed);
            }
        }

        for tf in temp_files {
            let _ = fs::remove_file(tf);
        }

        self.finalize_pipeline(
            task_id,
            kind,
            title,
            ctx,
            start_inst.elapsed().as_millis() as i64,
            overall_ok,
            error_message,
            combined_stdout,
            combined_stderr,
            step_outputs,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn finalize_pipeline(
        &self,
        task_id: String,
        kind: String,
        title: String,
        ctx: Value,
        elapsed_ms: i64,
        ok: bool,
        error_message: String,
        combined_stdout: String,
        combined_stderr: String,
        step_outputs: HashMap<String, Value>,
    ) {
        {
            let mut st = self.state.lock().unwrap();
            st.running = false;
            st.active_task_id.clear();
            st.active_task_kind.clear();
            st.active_task_title.clear();
            st.active_progress = Value::Null;
            st.active_handle = None;
            if kind == "install_cli" && ok {
                st.cached_colab_binary.clear();
                st.cached_colab_version.clear();
                st.latest_colab_version.clear();
            }
            let combined_all = format!("{combined_stderr}\n{combined_stdout}");
            let (_, detected_ver) = strip_colab_update_banner(&combined_all);
            if let Some(v) = detected_ver {
                st.latest_colab_version = v;
            }
        }

        let mut result = json!({
            "ok": ok,
            "taskId": task_id,
            "kind": kind,
            "title": title,
            "elapsedMs": elapsed_ms,
            "stdout": combined_stdout,
            "stderr": combined_stderr,
        });
        if !ok
            && let Some(obj) = result.as_object_mut()
        {
            obj.insert("error".into(), json!(error_message));
        }

        let mut classified_err_kind = String::new();
        let mut classified_missing_pkgs = json!([]);
        if !ok {
            let combined_all = format!("{combined_stderr}\n{combined_stdout}");
            let classified = classify_colab_error(&combined_all);
            classified_err_kind = classified
                .get("errorKind")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            classified_missing_pkgs = classified
                .get("missingPkgs")
                .cloned()
                .unwrap_or_else(|| json!([]));
            if let Some(obj) = result.as_object_mut() {
                obj.insert("errorKind".into(), json!(classified_err_kind));
                obj.insert("missingPkgs".into(), classified_missing_pkgs.clone());
            }
            let mut dead_name = extract_lost_session_name(&combined_all);
            let lower = combined_all.to_ascii_lowercase();
            if dead_name.is_empty()
                && (lower.contains("appears to be lost")
                    || (lower.contains("session") && lower.contains("not found")))
            {
                dead_name = ctx
                    .get("sessionName")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or("")
                    .to_owned();
            }
            if !dead_name.is_empty() {
                prune_dead_session_inner(&self.state, &dead_name);
                let sess_snap = self.state.lock().unwrap().sessions.clone();
                if let Some(obj) = result.as_object_mut() {
                    obj.insert("sessionPruned".into(), json!(dead_name));
                    obj.insert("sessions".into(), json!(sess_snap));
                    if classified_err_kind.is_empty() {
                        classified_err_kind = "session_lost".to_owned();
                        obj.insert("errorKind".into(), json!(classified_err_kind));
                    }
                }
            }
        }
        if let Some(sess) = ctx.get("sessionName").and_then(Value::as_str)
            && !sess.is_empty()
            && let Some(obj) = result.as_object_mut()
        {
            obj.insert("sessionName".into(), json!(sess));
        }

        // whoami
        if let Some(st_out) = step_outputs.get("whoami")
            && st_out.get("ok").and_then(Value::as_bool) == Some(true)
        {
            let info = parse_whoami_output(st_out.get("stdout").and_then(Value::as_str).unwrap_or(""));
            {
                let mut st = self.state.lock().unwrap();
                if let Some(email) = info
                    .get("email")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                {
                    st.account_email = email.to_owned();
                    st.signed_in = true;
                }
                if let Some(exp) = info
                    .get("expiresIn")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                {
                    st.token_expires_in = exp.to_owned();
                }
            }
            if let Some(obj) = result.as_object_mut() {
                obj.insert("account".into(), info);
            }
        }

        // usage
        if let Some(st_out) = step_outputs.get("usage")
            && st_out.get("ok").and_then(Value::as_bool) == Some(true)
        {
            let u = parse_usage_output(st_out.get("stdout").and_then(Value::as_str).unwrap_or(""));
            {
                let mut st = self.state.lock().unwrap();
                if let Some(b) = u.get("balance").and_then(Value::as_str) {
                    st.usage_balance = b.to_owned();
                    if !b.trim().is_empty() {
                        st.signed_in = true;
                    }
                }
                if let Some(r) = u.get("rate").and_then(Value::as_str) {
                    st.usage_rate = r.to_owned();
                }
                if let Some(a) = u.get("activeAssignments").and_then(Value::as_i64) {
                    st.active_assignments = a;
                }
            }
            if let Some(obj) = result.as_object_mut() {
                obj.insert("usage".into(), u);
            }
        }

        // sessions / status
        if step_outputs.contains_key("sessions") || step_outputs.contains_key("status") {
            let mut from_sessions = parse_session_lines(
                step_outputs
                    .get("sessions")
                    .and_then(|v| v.get("stdout"))
                    .and_then(Value::as_str)
                    .unwrap_or(""),
            );
            let from_status = parse_session_lines(
                step_outputs
                    .get("status")
                    .and_then(|v| v.get("stdout"))
                    .and_then(Value::as_str)
                    .unwrap_or(""),
            );
            let mut status_by_name: HashMap<String, Value> = HashMap::new();
            for m in &from_status {
                if let Some(n) = m.get("name").and_then(Value::as_str) {
                    status_by_name.insert(n.to_owned(), m.clone());
                }
            }
            if from_sessions.is_empty() && !from_status.is_empty() {
                from_sessions = from_status;
            } else {
                for item in &mut from_sessions {
                    if let Some(obj) = item.as_object_mut()
                        && let Some(n) = obj.get("name").and_then(Value::as_str)
                        && let Some(sm) = status_by_name.get(n)
                        && let Some(sv) = sm.get("status")
                    {
                        obj.insert("status".into(), sv.clone());
                        if let Some(sd) = sm.get("statusDetail") {
                            obj.insert("statusDetail".into(), sd.clone());
                        }
                    }
                }
            }

            let sess_ok = step_outputs
                .get("sessions")
                .and_then(|v| v.get("ok"))
                .and_then(Value::as_bool)
                == Some(true);
            let sess_snap = {
                let mut st = self.state.lock().unwrap();
                st.sessions = from_sessions;
                if sess_ok {
                    let alive: HashSet<String> = st
                        .sessions
                        .iter()
                        .filter_map(|v| v.get("name").and_then(Value::as_str).map(str::to_owned))
                        .collect();
                    st.session_specs.retain(|k, _| alive.contains(k));
                }
                merge_session_specs_locked(&mut st);
                st.sessions.clone()
            };
            if let Some(obj) = result.as_object_mut() {
                obj.insert("sessions".into(), json!(sess_snap));
            }
            self.emit_sessions_changed();
        }

        if kind == "logout" {
            {
                let mut st = self.state.lock().unwrap();
                st.account_email.clear();
                st.token_expires_in.clear();
                st.signed_in = false;
                st.usage_balance.clear();
                st.usage_rate.clear();
                st.active_assignments = 0;
                st.sessions.clear();
                st.session_specs.clear();
            }
            self.emit_sessions_changed();
        }

        let exec_finished_on_session = matches!(
            kind.as_str(),
            "llm_chat" | "media" | "python_code" | "local_file" | "bootstrap" | "gpu_inspect" | "unload_models"
        );
        let restart_succeeded = step_outputs
            .get("restart")
            .and_then(|v| v.get("ok"))
            .and_then(Value::as_bool)
            == Some(true);
        if (restart_succeeded || exec_finished_on_session)
            && let Some(sess) = ctx.get("sessionName").and_then(Value::as_str)
            && !sess.is_empty()
        {
            if restart_succeeded {
                clear_local_session_running_flag(sess);
            }
            let (changed, sess_snap) = {
                let mut st = self.state.lock().unwrap();
                let mut ch = false;
                for item in &mut st.sessions {
                    if let Some(obj) = item.as_object_mut()
                        && obj.get("name").and_then(Value::as_str) == Some(sess)
                    {
                        let cur_st = obj
                            .get("status")
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        if restart_succeeded || cur_st.eq_ignore_ascii_case("BUSY") {
                            obj.insert("status".into(), json!("IDLE"));
                            obj.insert("statusDetail".into(), json!(""));
                            ch = true;
                        }
                    }
                }
                (ch, st.sessions.clone())
            };
            if changed {
                if let Some(obj) = result.as_object_mut() {
                    obj.insert("sessions".into(), json!(sess_snap));
                }
                self.emit_sessions_changed();
            }
        }

        if (kind == "gpu_inspect" || step_outputs.contains_key("gpu_inspect")) && ok {
            let inspect_out = step_outputs
                .get("gpu_inspect")
                .and_then(|v| v.get("stdout"))
                .and_then(Value::as_str)
                .unwrap_or(&combined_stdout);
            let mut gpu_info = extract_marked_json(inspect_out)
                .or_else(|| extract_marked_json(&combined_stdout));
            if let Some(ref mut gi) = gpu_info {
                let sess_name = ctx
                    .get("sessionName")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or("");
                if !sess_name.is_empty() {
                    if let Some(obj) = gi.as_object_mut() {
                        obj.insert("sessionName".into(), json!(sess_name));
                    }
                    let sess_snap = {
                        let mut st = self.state.lock().unwrap();
                        st.session_specs.insert(sess_name.to_owned(), gi.clone());
                        merge_session_specs_locked(&mut st);
                        st.sessions.clone()
                    };
                    if let Some(obj) = result.as_object_mut() {
                        obj.insert("sessions".into(), json!(sess_snap));
                    }
                    self.emit_sessions_changed();
                }
                if let Some(obj) = result.as_object_mut() {
                    obj.insert("gpuInfo".into(), gi.clone());
                }
            }
        }

        if (kind == "install_pkgs" || kind == "bootstrap")
            && let Some(obj) = result.as_object_mut()
        {
            if let Some(v) = ctx.get("upgraded") {
                obj.insert("upgraded".into(), v.clone());
            }
            if let Some(v) = ctx.get("restartedKernel") {
                obj.insert("restartedKernel".into(), v.clone());
            }
            if let Some(v) = ctx.get("packages") {
                obj.insert("packages".into(), v.clone());
            }
        }

        if kind == "llm_chat" {
            let parsed = extract_marked_json(&combined_stdout);
            let payload = if ok
                && let Some(mut p) = parsed
                && p.get("ok").and_then(Value::as_bool) == Some(true)
            {
                if let Some(obj) = p.as_object_mut() {
                    obj.insert("elapsedMs".into(), json!(elapsed_ms));
                }
                p
            } else {
                json!({
                    "ok": false,
                    "error": if error_message.is_empty() { "大模型推理未返回有效结果" } else { &error_message },
                    "errorKind": classified_err_kind,
                    "missingPkgs": classified_missing_pkgs,
                    "modelId": ctx.get("modelId").and_then(Value::as_str).unwrap_or(""),
                    "elapsedMs": elapsed_ms,
                })
            };
            if let Some(obj) = result.as_object_mut() {
                obj.insert("llm".into(), payload.clone());
            }
            self.emit("llmReplyReady", payload);
        }

        if kind == "media" {
            let parsed = ctx.get("mediaParsed").cloned().unwrap_or_else(|| json!({}));
            let remote_path = parsed
                .get("remotePath")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("")
                .to_owned();
            let gen_ok = ok
                && parsed.get("ok").and_then(Value::as_bool) == Some(true)
                && !remote_path.is_empty();
            let out_id = format!("out_{}", now_ms());
            let media_kind = parsed
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or("video");

            let mut poster_path = String::new();
            if gen_ok
                && let Some(b64) = parsed
                    .get("posterBase64")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                && let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(b64)
                && !bytes.is_empty()
            {
                let cand = self.preview_cache_dir().join(format!("{out_id}_poster.jpg"));
                if fs::write(&cand, bytes).is_ok() {
                    poster_path = cand.to_string_lossy().to_string();
                }
            }

            let mut media_res = json!({
                "id": out_id,
                "ok": gen_ok,
                "kind": media_kind,
                "sessionName": ctx.get("sessionName").and_then(Value::as_str).unwrap_or(""),
                "modelId": parsed.get("modelId").and_then(Value::as_str).or_else(|| ctx.get("presetId").and_then(Value::as_str)).unwrap_or(""),
                "prompt": ctx.get("prompt").and_then(Value::as_str).unwrap_or(""),
                "gpuName": parsed.get("gpuName").and_then(Value::as_str).unwrap_or(""),
                "seed": parsed.get("seed").and_then(Value::as_i64).unwrap_or(0),
                "width": parsed.get("width").and_then(Value::as_i64).unwrap_or(0),
                "height": parsed.get("height").and_then(Value::as_i64).unwrap_or(0),
                "fps": parsed.get("fps").and_then(Value::as_i64).unwrap_or(0),
                "numFrames": parsed.get("numFrames").and_then(Value::as_i64).unwrap_or(0),
                "elapsedSec": parsed.get("elapsedSec").and_then(Value::as_f64).unwrap_or(elapsed_ms as f64 / 1000.0),
                "remotePath": remote_path,
                "posterPath": poster_path,
                "previewPath": "",
                "previewReady": false,
                "localPath": "",
                "downloaded": false,
                "exists": false,
                "fileSizeBytes": parsed.get("fileSizeBytes").and_then(Value::as_i64).unwrap_or(0),
                "createdAt": format_md_hms(now_secs()),
            });
            if !gen_ok {
                if let Some(obj) = media_res.as_object_mut() {
                    obj.insert(
                        "error".into(),
                        json!(if error_message.is_empty() { "云端生成未返回有效输出" } else { &error_message }),
                    );
                    obj.insert("errorKind".into(), json!(classified_err_kind));
                }
            } else {
                {
                    let mut st = self.state.lock().unwrap();
                    st.outputs.insert(0, media_res.clone());
                    if st.outputs.len() > 40 {
                        st.outputs.truncate(40);
                    }
                }
                self.save_outputs_index();
                self.emit_outputs_changed();
            }
            if let Some(obj) = result.as_object_mut() {
                obj.insert("media".into(), media_res.clone());
            }
            self.emit("mediaJobFinished", media_res);
        }

        if kind == "media_preview" {
            let out_id = ctx
                .get("outputId")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let preview_path = ctx
                .get("previewPath")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let cached_ok = ok && !preview_path.is_empty() && Path::new(&preview_path).exists();
            let mut payload = json!({
                "ok": cached_ok,
                "outputId": out_id,
                "previewPath": preview_path,
                "error": if cached_ok { "" } else if error_message.is_empty() { "拉取预览缓存失败" } else { &error_message },
            });
            if cached_ok {
                let sz = fs::metadata(&preview_path).map(|m| m.len()).unwrap_or(0);
                let updated_rec = {
                    let mut st = self.state.lock().unwrap();
                    if let Some(slot) = st
                        .outputs
                        .iter_mut()
                        .find(|o| o.get("id").and_then(Value::as_str) == Some(&out_id))
                    {
                        if let Some(obj) = slot.as_object_mut() {
                            obj.insert("previewPath".into(), json!(preview_path));
                            obj.insert("previewReady".into(), json!(true));
                            obj.insert("cloudUnavailable".into(), json!(false));
                            obj.insert("fileSizeBytes".into(), json!(sz));
                        }
                        Some(slot.clone())
                    } else {
                        None
                    }
                };
                if let Some(rec) = updated_rec {
                    self.save_outputs_index();
                    self.emit_outputs_changed();
                    if self.gateway.ensure_preview_server() {
                        self.gateway.register_preview_file(&out_id, rec.clone());
                        if let Some(obj) = payload.as_object_mut() {
                            obj.insert("previewUrl".into(), json!(self.gateway.preview_page_url(&out_id)));
                            obj.insert("mediaUrl".into(), json!(self.gateway.preview_media_url(&out_id)));
                        }
                    }
                    if let Some(obj) = payload.as_object_mut() {
                        obj.insert("record".into(), rec);
                    }
                }
            } else {
                let low = format!("{combined_stderr}\n{error_message}").to_ascii_lowercase();
                if low.contains("404")
                    || low.contains("not found")
                    || low.contains("已释放")
                    || low.contains("已销毁")
                {
                    let mut changed = false;
                    {
                        let mut st = self.state.lock().unwrap();
                        if let Some(slot) = st
                            .outputs
                            .iter_mut()
                            .find(|o| o.get("id").and_then(Value::as_str) == Some(&out_id))
                            && let Some(obj) = slot.as_object_mut()
                        {
                            obj.insert("cloudUnavailable".into(), json!(true));
                            changed = true;
                        }
                    }
                    if changed {
                        self.save_outputs_index();
                        self.emit_outputs_changed();
                    }
                }
            }
            if let Some(obj) = result.as_object_mut() {
                obj.insert("preview".into(), payload.clone());
            }
            self.emit("mediaPreviewReady", payload);
        }

        if kind == "media_download" {
            let out_id = ctx
                .get("outputId")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let local_path = ctx
                .get("localPath")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let dl_ok = ok && !local_path.is_empty() && Path::new(&local_path).exists();
            let mut payload = json!({
                "ok": dl_ok,
                "outputId": out_id,
                "localPath": local_path,
                "error": if dl_ok { "" } else if error_message.is_empty() { "下载文件到本地失败" } else { &error_message },
            });
            if dl_ok {
                let sz = fs::metadata(&local_path).map(|m| m.len()).unwrap_or(0);
                let updated_rec = {
                    let mut st = self.state.lock().unwrap();
                    if let Some(slot) = st
                        .outputs
                        .iter_mut()
                        .find(|o| o.get("id").and_then(Value::as_str) == Some(&out_id))
                    {
                        if let Some(obj) = slot.as_object_mut() {
                            obj.insert("localPath".into(), json!(local_path));
                            obj.insert("downloaded".into(), json!(true));
                            obj.insert("exists".into(), json!(true));
                            obj.insert("previewReady".into(), json!(true));
                            obj.insert("fileSizeBytes".into(), json!(sz));
                        }
                        Some(slot.clone())
                    } else {
                        None
                    }
                };
                if let Some(rec) = updated_rec {
                    self.save_outputs_index();
                    self.emit_outputs_changed();
                    self.gateway.register_preview_file(&out_id, rec.clone());
                    if let Some(obj) = payload.as_object_mut() {
                        obj.insert("record".into(), rec);
                    }
                }
            }
            if let Some(obj) = result.as_object_mut() {
                obj.insert("download".into(), payload.clone());
            }
            self.emit("mediaDownloadFinished", payload);
        }

        if kind == "remote_ls" {
            let base = ctx
                .get("remotePath")
                .and_then(Value::as_str)
                .unwrap_or("content");
            let files = if ok {
                parse_remote_ls_output(&combined_stdout, base)
            } else {
                Vec::new()
            };
            let ls_res = json!({
                "ok": ok,
                "path": base,
                "entries": files,
                "error": if ok { "" } else { &error_message },
            });
            if let Some(obj) = result.as_object_mut() {
                obj.insert("remoteFiles".into(), ls_res.clone());
            }
            self.emit("remoteFilesListed", ls_res);
        }

        let summary = if ok {
            format!("{}✓ 完成（{elapsed_ms} ms）\n", format_hms_bracket())
        } else {
            format!("{}✕ 失败：{error_message}\n", format_hms_bracket())
        };
        self.append_log(&summary);
        self.emit_state_changed();
        self.emit("taskFinished", json!({ "taskId": task_id, "result": result }));
    }

    pub fn set_test_exec_mode(&self, mode: &str) -> Value {
        let m = if mode == "mock_echo" {
            TestExecMode::MockEcho
        } else {
            TestExecMode::RealColab
        };
        self.gateway.set_test_exec_mode(m);
        json!({ "ok": true })
    }
}

fn step(id: &str, label: &str, program: &str, args: &[&str], allow_failure: bool) -> PipelineStep {
    PipelineStep {
        step_id: id.to_owned(),
        label: label.to_owned(),
        program: program.to_owned(),
        args: args.iter().map(|s| (*s).to_owned()).collect(),
        temp_file_to_cleanup: None,
        allow_failure,
        suppress_global_args: false,
        expect_result_marker: false,
    }
}

fn stream_child_pipe<R: Read>(
    mut pipe: R,
    acc: &Arc<Mutex<String>>,
    ctrl: &ColabComputeController,
    task_id: &str,
    is_error: bool,
) {
    const PROG_PREFIX: &str = "__MIPO_PROGRESS__:";
    let mut buf = [0u8; 4096];
    let mut pending_line = String::new();

    let flush_line = |line: &str| {
        if let Some(pos) = line.find(PROG_PREFIX) {
            let json_part = line[pos + PROG_PREFIX.len()..].trim();
            if let Ok(mut parsed) = serde_json::from_str::<Value>(json_part) {
                if let Some(obj) = parsed.as_object_mut() {
                    obj.insert("taskId".into(), json!(task_id));
                }
                {
                    let mut st = ctrl.state.lock().unwrap();
                    st.active_progress = parsed.clone();
                }
                ctrl.emit("taskProgress", parsed);
                let before = &line[..pos];
                if !before.trim().is_empty() {
                    let s = format!("{before}\n");
                    acc.lock().unwrap().push_str(&s);
                    ctrl.append_log(&s);
                    ctrl.emit(
                        "taskOutput",
                        json!({
                            "taskId": task_id,
                            "chunk": s,
                            "isError": is_error,
                        }),
                    );
                }
                return;
            }
        }
        acc.lock().unwrap().push_str(line);
        ctrl.append_log(line);
        ctrl.emit(
            "taskOutput",
            json!({
                "taskId": task_id,
                "chunk": line,
                "isError": is_error,
            }),
        );
    };

    loop {
        match pipe.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                let chunk = strip_ansi(&String::from_utf8_lossy(&buf[..n]));
                if chunk.is_empty() {
                    continue;
                }
                pending_line.push_str(&chunk);
                while let Some(nl) = pending_line.find('\n') {
                    let line: String = pending_line.drain(..=nl).collect();
                    flush_line(&line);
                }
                // Flush partial interactive prompts (without trailing newline) unless they could be a progress marker
                if !pending_line.is_empty()
                    && !pending_line.starts_with("__MIPO_")
                    && !PROG_PREFIX.starts_with(pending_line.as_str())
                {
                    let tail = std::mem::take(&mut pending_line);
                    flush_line(&tail);
                }
            }
        }
    }
    if !pending_line.is_empty() {
        let tail = std::mem::take(&mut pending_line);
        flush_line(&tail);
    }
}

fn build_global_colab_args(auth_mode: &str) -> Vec<String> {
    vec![
        "--auth".to_owned(),
        if auth_mode == "adc" {
            "adc".to_owned()
        } else {
            "oauth2".to_owned()
        },
    ]
}

fn build_process_env(st: &ControllerState) -> HashMap<String, String> {
    let mut env: HashMap<String, String> = std::env::vars().collect();
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_default();
    let sep = if cfg!(windows) { ";" } else { ":" };
    let mut extra = Vec::new();
    if !home.is_empty() {
        extra.push(format!("{home}/.local/bin"));
    }
    #[cfg(not(windows))]
    {
        extra.push("/opt/homebrew/bin".to_owned());
        extra.push("/usr/local/bin".to_owned());
        if !home.is_empty() {
            extra.push(format!("{home}/.cargo/bin"));
            extra.push(format!("{home}/google-cloud-sdk/bin"));
        }
    }
    let existing = env.get("PATH").cloned().unwrap_or_default();
    let new_path = if existing.is_empty() {
        extra.join(sep)
    } else {
        format!("{}{sep}{existing}", extra.join(sep))
    };
    env.insert("PATH".into(), new_path);
    env.insert("PYTHONUNBUFFERED".into(), "1".into());
    env.insert("NO_COLOR".into(), "1".into());
    env.insert("TERM".into(), "dumb".into());
    env.insert("COLUMNS".into(), "160".into());
    env.insert("REQUEST_TIMEOUT".into(), "90".into());

    if st.proxy_enabled && st.proxy_port > 0 {
        let host = if st.proxy_host.trim().is_empty() {
            "127.0.0.1"
        } else {
            st.proxy_host.trim()
        };
        let url = format!("http://{host}:{}", st.proxy_port);
        env.insert("HTTP_PROXY".into(), url.clone());
        env.insert("HTTPS_PROXY".into(), url.clone());
        env.insert("http_proxy".into(), url.clone());
        env.insert("https_proxy".into(), url);
        env.insert("NO_PROXY".into(), "127.0.0.1,localhost,::1".into());
        env.insert("no_proxy".into(), "127.0.0.1,localhost,::1".into());
    }
    env
}

fn write_temp_python_script(prefix: &str, source: &str) -> Option<PathBuf> {
    let dir = std::env::temp_dir().join("mipo-colab-scripts");
    let _ = fs::create_dir_all(&dir);
    let path = dir.join(format!("{prefix}_{}.py", generate_hex_token(6)));
    fs::write(&path, source.as_bytes()).ok()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
    }
    Some(path)
}

fn resolve_colab_venv_python(colab_path: &Path) -> Option<String> {
    let file = File::open(colab_path).ok()?;
    let mut reader = BufReader::new(file);
    let mut first_line = String::new();
    reader.read_line(&mut first_line).ok()?;
    let trimmed = first_line.trim();
    let shebang = trimmed.strip_prefix("#!")?.trim();
    if shebang.starts_with("/usr/bin/env ") {
        return None;
    }
    let exe = shebang.split_whitespace().next()?;
    let p = Path::new(exe);
    if p.exists() {
        Some(exe.to_owned())
    } else {
        None
    }
}

fn load_local_sessions_from_home() -> Vec<Value> {
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_default();
    if home.is_empty() {
        return Vec::new();
    }
    let path = Path::new(&home).join(".config/colab-cli/sessions.json");
    if let Ok(meta) = fs::metadata(&path)
        && meta.len() <= 1024 * 1024
        && let Ok(raw) = fs::read(&path)
    {
        return parse_local_sessions_json(&raw, 0);
    }
    Vec::new()
}

fn merge_session_specs_locked(st: &mut ControllerState) {
    for item in &mut st.sessions {
        if let Some(obj) = item.as_object_mut()
            && let Some(name) = obj.get("name").and_then(Value::as_str)
            && let Some(specs) = st.session_specs.get(name)
        {
            obj.insert("specs".into(), specs.clone());
        }
    }
}

fn prune_dead_session_inner(state: &Arc<Mutex<ControllerState>>, session_name: &str) {
    let clean = session_name.trim();
    let (changed, sessions_snap, ctx_opt) = {
        let mut st = state.lock().unwrap();
        let mut ch = false;
        if !clean.is_empty() {
            let before = st.sessions.len();
            st.sessions
                .retain(|v| v.get("name").and_then(Value::as_str) != Some(clean));
            if st.sessions.len() != before {
                ch = true;
            }
            if st.session_specs.remove(clean).is_some() {
                ch = true;
            }
        }
        let mut reloaded = load_local_sessions_from_home();
        if !clean.is_empty() {
            reloaded.retain(|v| v.get("name").and_then(Value::as_str) != Some(clean));
        }
        if reloaded.len() != st.sessions.len() {
            st.sessions = reloaded;
            merge_session_specs_locked(&mut st);
            ch = true;
        }
        (ch, st.sessions.clone(), st.rpc_ctx.clone())
    };
    if changed
        && let Some(ctx) = ctx_opt
    {
        ctx.notify("sessionsChanged", json!({ "sessions": sessions_snap }));
    }
}

fn clear_local_session_running_flag(session_name: &str) {
    let clean = session_name.trim();
    if clean.is_empty() {
        return;
    }
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_default();
    if home.is_empty() {
        return;
    }
    let path = Path::new(&home).join(".config/colab-cli/sessions.json");
    let Ok(raw) = fs::read(&path) else {
        return;
    };
    let Ok(mut doc) = serde_json::from_slice::<Value>(&raw) else {
        return;
    };
    let Some(entry) = doc.get_mut(clean).and_then(Value::as_object_mut) else {
        return;
    };
    if entry.get("running").is_none() || entry.get("running") == Some(&Value::Null) {
        return;
    }
    entry.insert("running".into(), Value::Null);
    if let Ok(bytes) = serde_json::to_vec_pretty(&doc) {
        let tmp = path.with_extension("json.tmp");
        if fs::write(&tmp, &bytes).is_ok() {
            let _ = fs::rename(&tmp, &path);
        }
    }
}

fn terminate_pid(pid: u32) {
    #[cfg(unix)]
    {
        // Send SIGINT first so google-colab-cli runs its `finally: s.running = None` cleanup
        let _ = Command::new("kill")
            .args(["-INT", &pid.to_string()])
            .status();
        thread::sleep(std::time::Duration::from_millis(300));
        let _ = Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .status();
    }
    #[cfg(windows)]
    {
        let mut cmd = Command::new("taskkill");
        cmd.args(["/PID", &pid.to_string(), "/T", "/F"]);
        mipo_sidecar_rpc::hide_console_window(&mut cmd);
        let _ = cmd.status();
    }
}

fn open_os_target(target: &str) -> bool {
    #[cfg(target_os = "macos")]
    {
        Command::new("open").arg(target).spawn().is_ok()
    }
    #[cfg(windows)]
    {
        let mut cmd = Command::new("cmd.exe");
        cmd.args(["/C", "start", "", target]);
        mipo_sidecar_rpc::hide_console_window(&mut cmd);
        cmd.spawn().is_ok()
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Command::new("xdg-open").arg(target).spawn().is_ok()
    }
}

pub fn default_app_data_dir() -> PathBuf {
    if let Ok(root) = std::env::var("MIPO_DATA_ROOT")
        && !root.trim().is_empty()
    {
        return PathBuf::from(root.trim());
    }
    if let Ok(home) = std::env::var("MIPO_MEMORY_HOME")
        && !home.trim().is_empty()
    {
        return PathBuf::from(home.trim());
    }
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_else(|_| ".".to_owned());
    #[cfg(target_os = "macos")]
    {
        PathBuf::from(home).join("Library/Application Support/MIPO AI")
    }
    #[cfg(windows)]
    {
        if let Ok(app_data) = std::env::var("LOCALAPPDATA")
            && !app_data.trim().is_empty()
        {
            return PathBuf::from(app_data).join("MIPO AI");
        }
        PathBuf::from(home).join("AppData/Local/MIPO AI")
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        PathBuf::from(home).join(".local/share/MIPO AI")
    }
}
