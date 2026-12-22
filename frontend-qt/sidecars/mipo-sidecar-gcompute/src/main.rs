mod controller;
mod gateway;
mod parsers;
mod timeutil;

use controller::{ColabComputeController, default_app_data_dir};
use mipo_sidecar_rpc::proxy_detect::detect_local_proxy_status;
use mipo_sidecar_rpc::{RpcContext, RpcErr, SidecarHandler, serve_stdio};
use serde_json::{Value, json};

struct GComputeHandler {
    ctrl: ColabComputeController,
}

impl SidecarHandler for GComputeHandler {
    fn handle(&self, ctx: &RpcContext, method: &str, params: Value) -> Result<Value, RpcErr> {
        self.ctrl.set_rpc_ctx(ctx);

        let str_p = |k: &str| {
            params
                .get(k)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned()
        };
        let bool_p = |k: &str, def: bool| {
            params
                .get(k)
                .and_then(Value::as_bool)
                .unwrap_or(def)
        };
        let i64_p = |k: &str, def: i64| {
            params
                .get(k)
                .and_then(Value::as_i64)
                .unwrap_or(def)
        };

        match method {
            "getState" => Ok(self.ctrl.get_state()),
            "environment" => Ok(self.ctrl.environment()),
            "colabProcessEnvironment" => Ok(self.ctrl.colab_process_env()),
            "setProxyConfig" => Ok(self.ctrl.set_proxy_config(
                bool_p("enabled", false),
                &str_p("host"),
                i64_p("port", 7897),
            )),
            "setAuthMode" => Ok(self.ctrl.set_auth_mode(&str_p("mode"))),
            "setDefaultOutputDir" => Ok(self.ctrl.set_default_output_dir(&str_p("dirPath"))),
            "clearConsoleLog" => Ok(self.ctrl.clear_console_log()),
            "cancelActiveTask" => Ok(self.ctrl.cancel_active_task()),
            "sendTerminalInput" => Ok(self.ctrl.send_terminal_input(
                &str_p("input"),
                bool_p("appendNewline", true),
            )),
            "runTerminalCommand" => Ok(self.ctrl.run_terminal_command(&str_p("command"))),
            "openExternalUrl" => Ok(self.ctrl.open_external_url(&str_p("url"))),
            "installCli" => Ok(self.ctrl.install_cli()),
            "checkAccountAndUsage" => Ok(self.ctrl.check_account_and_usage()),
            "logoutAccount" => Ok(self.ctrl.logout_account()),
            "refreshSessions" => Ok(self.ctrl.refresh_sessions()),
            "createSession" => Ok(self.ctrl.create_session(
                &str_p("sessionName"),
                &str_p("accelKind"),
                &str_p("accelName"),
                bool_p("highMem", false),
            )),
            "stopSession" => Ok(self.ctrl.stop_session(&str_p("sessionName"))),
            "restartKernel" => Ok(self.ctrl.restart_kernel(&str_p("sessionName"))),
            "openSessionUrl" => Ok(self.ctrl.open_session_url(&str_p("sessionName"))),
            "inspectGpu" => Ok(self.ctrl.inspect_gpu(&str_p("sessionName"))),
            "runColabLlmChat" => {
                let req = params.get("request").cloned().unwrap_or(params);
                Ok(self.ctrl.run_colab_llm_chat(&req))
            }
            "unloadColabModels" => Ok(self.ctrl.unload_colab_models(&str_p("sessionName"))),
            "runColabMediaJob" => {
                let req = params.get("request").cloned().unwrap_or(params);
                Ok(self.ctrl.run_colab_media_job(&req))
            }
            "runPythonCode" => Ok(self.ctrl.run_python_code(
                &str_p("sessionName"),
                &str_p("code"),
                &str_p("hfToken"),
            )),
            "runBootstrapScript" => Ok(self.ctrl.run_bootstrap_script(
                &str_p("sessionName"),
                &str_p("code"),
                &str_p("hfToken"),
                bool_p("restartKernel", true),
            )),
            "runLocalScriptFile" => Ok(self.ctrl.run_local_script_file(
                &str_p("sessionName"),
                &str_p("filePath"),
                &str_p("hfToken"),
            )),
            "installRemotePackages" => {
                let pkgs: Vec<String> = params
                    .get("packages")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_str().map(str::to_owned))
                            .collect()
                    })
                    .unwrap_or_default();
                Ok(self.ctrl.install_remote_packages(
                    &str_p("sessionName"),
                    &pkgs,
                    bool_p("upgrade", false),
                    bool_p("restartKernel", false),
                ))
            }
            "upgradeTransformers" => Ok(self.ctrl.upgrade_transformers(
                &str_p("sessionName"),
                bool_p("fromGit", true),
                bool_p("restartKernel", true),
            )),
            "listRemoteFiles" => Ok(self.ctrl.list_remote_files(
                &str_p("sessionName"),
                &str_p("remotePath"),
            )),
            "uploadLocalFile" => Ok(self.ctrl.upload_local_file(
                &str_p("sessionName"),
                &str_p("localPath"),
                &str_p("remotePath"),
            )),
            "downloadRemoteFile" => Ok(self.ctrl.download_remote_file(
                &str_p("sessionName"),
                &str_p("remotePath"),
                &str_p("localPath"),
            )),
            "deleteRemoteFile" => Ok(self.ctrl.delete_remote_file(
                &str_p("sessionName"),
                &str_p("remotePath"),
            )),
            "removeOutputRecord" => Ok(self.ctrl.remove_output_record(&str_p("outputId"))),
            "revealLocalPath" => Ok(self.ctrl.reveal_local_path(&str_p("localPath"))),
            "previewMediaOutput" => Ok(self.ctrl.preview_media_output(&str_p("outputId"))),
            "downloadMediaOutput" => Ok(self.ctrl.download_media_output(
                &str_p("outputId"),
                &str_p("targetPath"),
            )),

            // API Gateway
            "gatewayStatus" => Ok(self.ctrl.gateway().status()),
            "startApiGateway" => {
                let cfg = params.get("config").cloned().unwrap_or(params);
                Ok(self.ctrl.gateway().start_gateway(&cfg))
            }
            "stopApiGateway" => Ok(self.ctrl.gateway().stop_gateway()),
            "startPublicTunnel" => Ok(self.ctrl.gateway().start_public_tunnel()),
            "stopPublicTunnel" => Ok(self.ctrl.gateway().stop_public_tunnel()),
            "createApiKey" => {
                let opts = params.get("options").cloned().unwrap_or(params);
                Ok(self.ctrl.gateway().create_api_key(&opts))
            }
            "toggleApiKey" => Ok(self.ctrl.gateway().toggle_api_key(
                &str_p("keyId"),
                bool_p("enabled", true),
            )),
            "revokeApiKey" => Ok(self.ctrl.gateway().revoke_api_key(&str_p("keyId"))),
            "clearApiLogs" => {
                self.ctrl.gateway().clear_request_logs();
                Ok(json!({ "ok": true }))
            }

            // Local proxy detection (shared mipo-sidecar-rpc helper)
            "detectLocalProxyStatus" => {
                let host = str_p("customHost");
                let port = i64_p("customPort", 0).clamp(0, 65535) as u16;
                Ok(detect_local_proxy_status(
                    if host.is_empty() { "127.0.0.1" } else { &host },
                    port,
                ))
            }

            // Pure helpers / test bridges
            "stripAnsi" => Ok(json!({ "text": parsers::strip_ansi(&str_p("text")) })),
            "stripColabUpdateBanner" => {
                let (text, latest) = parsers::strip_colab_update_banner(&str_p("text"));
                Ok(json!({ "text": text, "latestVersion": latest.unwrap_or_default() }))
            }
            "extractLostSessionName" => {
                Ok(json!({ "sessionName": parsers::extract_lost_session_name(&str_p("text")) }))
            }
            "parseLocalSessionsJson" => {
                let raw = str_p("json");
                let now_s = i64_p("nowSecs", 0);
                Ok(json!({ "sessions": parsers::parse_local_sessions_json(raw.as_bytes(), now_s) }))
            }
            "diagnoseColabError" => {
                Ok(json!({ "diagnosis": parsers::diagnose_colab_error(&str_p("text")) }))
            }
            "parseSessionLines" => {
                Ok(json!({ "sessions": parsers::parse_session_lines(&str_p("output")) }))
            }
            "parseUsageOutput" => Ok(parsers::parse_usage_output(&str_p("output"))),
            "parseWhoamiOutput" => Ok(parsers::parse_whoami_output(&str_p("output"))),
            "parseRemoteLsOutput" => Ok(json!({
                "entries": parsers::parse_remote_ls_output(&str_p("output"), &str_p("basePath"))
            })),
            "extractMarkedJson" => Ok(parsers::extract_marked_json(&str_p("output"))
                .unwrap_or_else(|| json!({}))),
            "buildLlmPythonScript" => {
                let req = params.get("request").cloned().unwrap_or(params);
                Ok(json!({ "script": parsers::build_llm_python_script(&req) }))
            }
            "buildMediaPythonScript" => {
                let req = params.get("request").cloned().unwrap_or_else(|| json!({}));
                Ok(json!({
                    "script": parsers::build_media_python_script(
                        &req,
                        &str_p("remoteRefPath"),
                        &str_p("remoteOutputPath"),
                    )
                }))
            }
            "buildGpuInspectPythonScript" => {
                Ok(json!({ "script": parsers::build_gpu_inspect_python_script() }))
            }
            "buildUnloadModelsPythonScript" => {
                Ok(json!({ "script": parsers::build_unload_models_python_script() }))
            }
            "setTestExecMode" => Ok(self.ctrl.set_test_exec_mode(&str_p("mode"))),
            "lastObservedTrustRemoteCode" => Ok(json!({
                "trustRemoteCode": self.ctrl.gateway().last_observed_trust_remote_code()
            })),
            "previewEnsureAndRegister" => {
                let id = str_p("outputId");
                let meta = params.get("meta").cloned().unwrap_or_else(|| json!({}));
                let ok = self.ctrl.gateway().ensure_preview_server();
                if ok {
                    self.ctrl.gateway().register_preview_file(&id, meta);
                }
                Ok(json!({
                    "ok": ok,
                    "previewUrl": self.ctrl.gateway().preview_page_url(&id),
                    "mediaUrl": self.ctrl.gateway().preview_media_url(&id),
                }))
            }

            // MCP / app.invoke actions
            "app.invoke" => {
                let action = params.get("action").and_then(Value::as_str).unwrap_or("");
                let args = params
                    .get("arguments")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                match action {
                    "gcompute.get_config" => Ok(json!({
                        "environment": self.ctrl.environment(),
                        "gateway": self.ctrl.gateway().status(),
                    })),
                    "gcompute.list_jobs" => Ok(self.ctrl.get_state()),
                    "gcompute.generate_video" => Ok(self.ctrl.run_colab_media_job(&args)),
                    "gcompute.run_model" => Ok(self.ctrl.run_colab_llm_chat(&args)),
                    _ => Err(RpcErr::new(
                        "ACTION_NOT_FOUND",
                        format!("Unknown gcompute action: {action}"),
                    )),
                }
            }

            _ => Err(RpcErr::new(
                "METHOD_NOT_FOUND",
                format!("Unknown method: {method}"),
            )),
        }
    }

    fn on_shutdown(&self) {
        self.ctrl.shutdown();
    }
}

fn main() {
    let handler = GComputeHandler {
        ctrl: ColabComputeController::new(default_app_data_dir()),
    };
    serve_stdio(handler);
}
