use super::*;
use super::parsers::*;


    const TOKEN: &str = "mipo_pat_1234567890123456";
    const TOKEN_B: &str = "mipo_pat_bbbbbbbbbbbbbbbb";

    #[test]
    fn browser_mcp_url_uses_server_root() {
        assert_eq!(
            mcp_url("https://accounts.example.test/").unwrap(),
            "https://accounts.example.test/mcp"
        );
    }

    #[test]
    fn config_writers_replace_only_mipo() {
        let json = json_config(
            "cursor",
            r#"{"mcpServers":{"other":{"url":"x"}}}"#,
            "https://a/mcp",
            TOKEN,
        )
        .unwrap();
        assert!(json.contains("\"other\""));
        assert!(json.contains("\"mipo\""));
        assert!(json.contains("\"X-Mipo-Agent\": \"cursor\""));
        let codex = codex_config("[mcp_servers.other]\nurl = \"x\"\n", "https://a/mcp", TOKEN);
        assert!(codex.contains("mcp_servers.mipo"));
        assert!(codex.contains("\"X-Mipo-Agent\" = \"codex\""));
        assert!(codex.contains("startup_timeout_sec = 30"));
        assert!(codex.contains("tool_timeout_sec = 180"));
        let guided = with_agent_guide("# My Custom Rules\nKeep code clean.\n");
        assert!(guided.contains(AGENT_GUIDE_BEGIN));
        assert!(guided.contains("# My Custom Rules"));
        let replaced = with_agent_guide(&guided);
        assert_eq!(replaced.matches(AGENT_GUIDE_BEGIN).count(), 1);
        assert!(replaced.contains("# My Custom Rules"));
    }

    #[test]
    fn detects_local_agents_and_installs_batch_safely() {
        let root = std::env::temp_dir().join(format!("mipo-agent-detect-{}", std::process::id()));
        let data_home = root.join("data");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join(".codex")).unwrap();
        fs::write(
            root.join(".codex/config.toml"),
            "[mcp_servers.other]\nurl = \"https://other.test\"\n",
        )
        .unwrap();
        fs::create_dir_all(root.join(".cursor")).unwrap();
        fs::write(root.join(".cursor/mcp.json"), "{}").unwrap();
        fs::create_dir_all(root.join(".gemini/antigravity")).unwrap();

        let ctx = AccountSyncContext {
            account_id: 1,
            email: Some("a@example.test".to_owned()),
            username: Some("user_a".to_owned()),
            server: "https://accounts.example.test".to_owned(),
        };

        let detected = detect_agents_with(&root, &data_home, None, &[], &[], Some(&ctx));
        assert!(detected["detectedCount"].as_u64().unwrap() >= 3);
        let agents = detected["agents"].as_array().unwrap();
        assert!(!agents.iter().any(|a| a["id"] == "gemini"));
        assert!(install_with_home("gemini", "https://accounts.example.test", TOKEN, &root).is_err());

        let codex = agents.iter().find(|a| a["id"] == "codex").unwrap();
        assert_eq!(codex["detected"], true);
        assert_eq!(codex["alreadyConfigured"], false);
        assert_eq!(codex["autoInstallSupported"], true);

        let antigravity = agents.iter().find(|a| a["id"] == "antigravity").unwrap();
        assert_eq!(antigravity["detected"], true);
        assert_eq!(antigravity["autoInstallSupported"], true);

        let batch = install_batch_with_home(
            &["codex".to_owned(), "cursor".to_owned(), "antigravity".to_owned()],
            "https://accounts.example.test",
            TOKEN,
            &root,
        )
        .unwrap();
        record_account_token_in(&data_home, &ctx, TOKEN);
        assert_eq!(batch["ok"], true);
        assert_eq!(batch["installedCount"], 3);
        assert!(
            fs::read_to_string(root.join(".codex/config.toml"))
                .unwrap()
                .contains("other")
        );
        let codex_guide = fs::read_to_string(root.join(".codex/AGENTS.md")).unwrap();
        assert!(codex_guide.contains("MIPO"));
        assert!(codex_guide.contains("Mandatory MIPO MCP Policy"));
        assert!(codex_guide.contains("MCP_SCOPE_DENIED"));
        assert!(codex_guide.contains("task.begin"));
        assert!(codex_guide.contains("apps.invoke"));
        assert!(codex_guide.contains("entirely up to the user"));
        for ag_rel in [
            ".gemini/antigravity/mcp_config.json",
            ".gemini/config/mcp_config.json",
        ] {
            let ag_json: Value =
                serde_json::from_str(&fs::read_to_string(root.join(ag_rel)).unwrap()).unwrap();
            assert_eq!(
                ag_json["mcpServers"]["mipo"]["url"],
                "https://accounts.example.test/mcp"
            );
            assert_eq!(
                ag_json["mcpServers"]["mipo"]["headers"]["X-Mipo-Agent"],
                "antigravity"
            );
        }
        let ag_guide = fs::read_to_string(root.join(".gemini/GEMINI.md")).unwrap();
        assert!(ag_guide.contains("Mandatory MIPO MCP Policy"));
        assert!(ag_guide.contains("MCP_SCOPE_DENIED"));
        assert!(ag_guide.contains("task_begin"));
        assert!(ag_guide.contains("memory_save"));
        assert!(ag_guide.contains("browser_*"));
        assert!(ag_guide.contains("apps_invoke"));
        assert!(ag_guide.contains("entirely up to the user"));

        let after = detect_agents_with(&root, &data_home, None, &[], &[], Some(&ctx));
        let codex_after = after["agents"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["id"] == "codex")
            .unwrap();
        assert_eq!(codex_after["alreadyConfigured"], true);
        assert_eq!(codex_after["configuredForCurrentAccount"], true);
        assert_eq!(codex_after["needsAccountSync"], false);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn switching_accounts_updates_only_already_configured_agents_and_preserves_other_servers() {
        let root = std::env::temp_dir().join(format!("mipo-agent-switch-{}", std::process::id()));
        let data_home = root.join("data");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join(".codex")).unwrap();
        fs::create_dir_all(root.join(".config/opencode")).unwrap();
        fs::create_dir_all(root.join(".gemini/antigravity")).unwrap();
        fs::create_dir_all(root.join(".cursor")).unwrap();

        // Account A previously configured Claude Code, Codex (with custom key), OpenCode, and Antigravity.
        // Cursor is installed/detected, with another MCP server, but does NOT have mipo configured.
        fs::write(
            root.join(".claude.json"),
            json!({
                "mcpServers": {
                    "github": { "command": "gh-mcp" },
                    "mipo": { "type": "http", "url": "https://a.example.test/mcp", "headers": { "Authorization": format!("Bearer {TOKEN}"), "Custom-Header": "keep-me" } }
                }
            })
            .to_string(),
        )
        .unwrap();
        fs::write(
            root.join(".codex/config.toml"),
            format!(
                "[mcp_servers.other]\nurl = \"https://other.test\"\n\n[mcp_servers.mipo]\nurl = \"https://a.example.test/mcp\"\nstartup_timeout_sec = 30\nhttp_headers = {{ Authorization = \"Bearer {TOKEN}\" }}\n"
            ),
        )
        .unwrap();
        fs::write(
            root.join(".config/opencode/opencode.json"),
            json!({
                "$schema": "https://opencode.ai/config.json",
                "mcp": {
                    "mipo": {
                        "type": "remote",
                        "url": "https://a.example.test/mcp",
                        "headers": { "Authorization": format!("Bearer {TOKEN}") },
                        "enabled": true
                    }
                }
            })
            .to_string(),
        )
        .unwrap();
        fs::write(
            root.join(".gemini/antigravity/mcp_config.json"),
            json!({
                "mcpServers": {
                    "mipo": { "serverUrl": "https://a.example.test/mcp", "headers": { "Authorization": format!("Bearer {TOKEN}") } }
                }
            })
            .to_string(),
        )
        .unwrap();
        fs::write(
            root.join(".cursor/mcp.json"),
            json!({ "mcpServers": { "linear": { "url": "https://linear.test" } } }).to_string(),
        )
        .unwrap();

        let account_a = AccountSyncContext {
            account_id: 10,
            email: Some("alpha@example.test".to_owned()),
            username: Some("alpha".to_owned()),
            server: "https://a.example.test".to_owned(),
        };
        record_account_token_in(&data_home, &account_a, TOKEN);

        // Under Account A, zero tools need sync.
        assert!(configured_agents_needing_sync_in(&root, &data_home, Some(&account_a)).is_empty());

        // Account B logs in on the same machine.
        let account_b = AccountSyncContext {
            account_id: 20,
            email: Some("beta@example.test".to_owned()),
            username: Some("beta".to_owned()),
            server: "https://b.example.test".to_owned(),
        };
        let needing = configured_agents_needing_sync_in(&root, &data_home, Some(&account_b));
        assert_eq!(needing, vec!["claude-code", "codex", "opencode", "antigravity"]);

        let detected_before =
            detect_agents_with(&root, &data_home, None, &[], &[], Some(&account_b));
        assert_eq!(detected_before["needsAccountSyncCount"], 4);

        // Auto-sync writes Token B into the 4 configured files and leaves Cursor & Windsurf untouched.
        let sync = update_existing_configured_agents_in(
            &root,
            &data_home,
            &account_b,
            TOKEN_B,
            true,
        )
        .unwrap();
        assert_eq!(sync["ok"], true);
        assert_eq!(sync["updatedCount"], 4);
        assert_eq!(sync["failedCount"], 0);
        assert!(!root.join(".codeium/windsurf/mcp_config.json").exists());

        // Cursor must remain completely untouched (still no mipo entry).
        let cursor_json: Value =
            serde_json::from_str(&fs::read_to_string(root.join(".cursor/mcp.json")).unwrap())
                .unwrap();
        assert!(cursor_json["mcpServers"]["mipo"].is_null());
        assert_eq!(cursor_json["mcpServers"]["linear"]["url"], "https://linear.test");

        // Claude Code has Account B's token/url AND preserves github & Custom-Header.
        let claude_json: Value =
            serde_json::from_str(&fs::read_to_string(root.join(".claude.json")).unwrap()).unwrap();
        assert_eq!(claude_json["mcpServers"]["github"]["command"], "gh-mcp");
        assert_eq!(
            claude_json["mcpServers"]["mipo"]["url"],
            "https://b.example.test/mcp"
        );
        assert_eq!(
            claude_json["mcpServers"]["mipo"]["headers"]["Authorization"],
            format!("Bearer {TOKEN_B}")
        );
        assert_eq!(
            claude_json["mcpServers"]["mipo"]["headers"]["Custom-Header"],
            "keep-me"
        );

        // Codex preserves other server + startup_timeout_sec and updates URL + Bearer token.
        let codex_text = fs::read_to_string(root.join(".codex/config.toml")).unwrap();
        assert!(codex_text.contains("[mcp_servers.other]"));
        assert!(codex_text.contains("startup_timeout_sec = 30"));
        assert!(codex_text.contains("https://b.example.test/mcp"));
        assert!(codex_text.contains(TOKEN_B));
        assert!(!codex_text.contains(TOKEN));

        // OpenCode preserves $schema + type/enabled, Antigravity preserves serverUrl schema.
        let opencode_json: Value = serde_json::from_str(
            &fs::read_to_string(root.join(".config/opencode/opencode.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(opencode_json["mcp"]["mipo"]["enabled"], true);
        assert_eq!(
            opencode_json["mcp"]["mipo"]["headers"]["Authorization"],
            format!("Bearer {TOKEN_B}")
        );
        let ag_json: Value = serde_json::from_str(
            &fs::read_to_string(root.join(".gemini/antigravity/mcp_config.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(
            ag_json["mcpServers"]["mipo"]["serverUrl"],
            "https://b.example.test/mcp"
        );
        assert_eq!(
            ag_json["mcpServers"]["mipo"]["headers"]["Authorization"],
            format!("Bearer {TOKEN_B}")
        );
        let synced_codex_guide = fs::read_to_string(root.join(".codex/AGENTS.md")).unwrap();
        assert!(synced_codex_guide.contains("Mandatory MIPO MCP Policy"));
        let synced_ag_guide = fs::read_to_string(root.join(".gemini/GEMINI.md")).unwrap();
        assert!(synced_ag_guide.contains("Mandatory MIPO MCP Policy"));
        assert!(!root.join(".cursor/AGENTS.md").exists());

        // After sync, Account B shows 0 needing sync, whereas switching back to Account A flags all 4.
        let detected_after_b =
            detect_agents_with(&root, &data_home, None, &[], &[], Some(&account_b));
        assert_eq!(detected_after_b["needsAccountSyncCount"], 0);
        let claude_after = detected_after_b["agents"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["id"] == "claude-code")
            .unwrap();
        assert_eq!(claude_after["configuredForCurrentAccount"], true);
        assert_eq!(claude_after["needsAccountSync"], false);

        // Ledger stores only SHA-256 hashes, never plaintext tokens.
        let ledger_text = fs::read_to_string(data_home.join(LEDGER_REL_PATH)).unwrap();
        assert!(!ledger_text.contains(TOKEN));
        assert!(!ledger_text.contains(TOKEN_B));

        assert_eq!(
            configured_agents_needing_sync_in(&root, &data_home, Some(&account_a)).len(),
            4
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn fixed_local_mcp_detect_and_migrate_preserves_other_servers_and_never_drifts() {
        let root = std::env::temp_dir().join(format!("mipo-agent-fixed-local-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join(".codex")).unwrap();
        fs::create_dir_all(root.join(".cursor")).unwrap();
        fs::create_dir_all(root.join(".gemini/antigravity")).unwrap();

        let local_base = "http://127.0.0.1:27645";
        let local_token = "mipo_local_fixed_test_token_0123456789abcdef";

        // Codex already uses fixed local MCP; Claude still points to legacy cloud URL; Cursor has no mipo.
        fs::write(
            root.join(".codex/config.toml"),
            format!(
                "[mcp_servers.mipo]\nurl = \"http://127.0.0.1:27645/mcp\"\nhttp_headers = {{ Authorization = \"Bearer {local_token}\", \"X-Mipo-Agent\" = \"codex\" }}\n"
            ),
        )
        .unwrap();
        fs::write(
            root.join(".claude.json"),
            json!({
                "mcpServers": {
                    "github": { "command": "gh-mcp" },
                    "mipo": { "type": "http", "url": "https://legacy.example.test/mcp", "headers": { "Authorization": format!("Bearer {TOKEN}") } }
                }
            })
            .to_string(),
        )
        .unwrap();
        fs::write(root.join(".cursor/mcp.json"), "{}").unwrap();

        let detected = detect_agents_for_local_mcp_with(&root, None, &[], &[], local_base, local_token);
        assert_eq!(detected["needsAccountSyncCount"], 1);
        let agents = detected["agents"].as_array().unwrap();
        let codex = agents.iter().find(|a| a["id"] == "codex").unwrap();
        assert_eq!(codex["alreadyConfigured"], true);
        assert_eq!(codex["configuredForCurrentAccount"], true);
        assert_eq!(codex["needsAccountSync"], false);
        let claude = agents.iter().find(|a| a["id"] == "claude-code").unwrap();
        assert_eq!(claude["alreadyConfigured"], true);
        assert_eq!(claude["needsAccountSync"], true);

        let migrated = update_existing_agents_to_local_mcp_in(&root, local_base, local_token, true).unwrap();
        assert_eq!(migrated["ok"], true);
        assert_eq!(migrated["updatedCount"], 1);
        assert_eq!(migrated["url"], "http://127.0.0.1:27645/mcp");

        let claude_after: Value =
            serde_json::from_str(&fs::read_to_string(root.join(".claude.json")).unwrap()).unwrap();
        assert_eq!(claude_after["mcpServers"]["github"]["command"], "gh-mcp");
        assert_eq!(claude_after["mcpServers"]["mipo"]["url"], "http://127.0.0.1:27645/mcp");
        assert_eq!(
            claude_after["mcpServers"]["mipo"]["headers"]["Authorization"],
            format!("Bearer {local_token}")
        );
        // Unconfigured Cursor remains untouched.
        assert_eq!(fs::read_to_string(root.join(".cursor/mcp.json")).unwrap(), "{}");

        let detected_after =
            detect_agents_for_local_mcp_with(&root, None, &[], &[], local_base, local_token);
        assert_eq!(detected_after["needsAccountSyncCount"], 0);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn syncs_workbuddy_user_memory_cursor_mdc_and_preserves_existing_hooks() {
        let root = std::env::temp_dir().join(format!("mipo-agent-hooks-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let wb_user_dir = root.join(".workbuddy/user-test-personal");
        fs::create_dir_all(&wb_user_dir).unwrap();
        fs::create_dir_all(root.join(".claude")).unwrap();
        fs::create_dir_all(root.join(".cursor")).unwrap();
        fs::write(root.join(".workbuddy/MEMORY.md"), "# User Mem\n").unwrap();
        fs::write(wb_user_dir.join("MEMORY.md"), "# Profile Mem\n").unwrap();
        fs::write(
            root.join(".workbuddy/settings.json"),
            json!({
                "enabledPlugins": { "custom": true },
                "hooks": {
                    "PreToolUse": [{ "matcher": "Bash", "hooks": [{ "type": "command", "command": "echo user-hook" }] }]
                }
            })
            .to_string(),
        )
        .unwrap();

        let wb_res = install_with_home("workbuddy", "http://127.0.0.1:27645", TOKEN, &root).unwrap();
        let wb_cfg = fs::read_to_string(root.join(".workbuddy/mcp.json")).unwrap();
        assert!(wb_cfg.contains("\"X-Mipo-Agent\": \"workbuddy\""), "WorkBuddy header must be workbuddy, got:\n{wb_cfg}");
        assert!(wb_res["path"].as_str().unwrap().contains(".workbuddy/mcp.json"));

        let fake_exe = root.join("mipo-ai-host");
        fs::write(&fake_exe, "").unwrap();
        let sync_res = sync_agent_hooks_in(&root, Some(&fake_exe));
        assert_eq!(sync_res["ok"], true);

        let wb_user_mem = fs::read_to_string(wb_user_dir.join("MEMORY.md")).unwrap();
        assert!(wb_user_mem.contains("task.watch"));
        assert!(wb_user_mem.contains("# Profile Mem"));
        let cursor_rule = fs::read_to_string(root.join(".cursor/rules/mipo-memory.mdc")).unwrap();
        assert!(cursor_rule.starts_with("---\n") && cursor_rule.contains("alwaysApply: true"));
        assert!(cursor_rule.contains("task.watch"));

        let wb_settings: Value =
            serde_json::from_str(&fs::read_to_string(root.join(".workbuddy/settings.json")).unwrap()).unwrap();
        assert_eq!(wb_settings["enabledPlugins"]["custom"], true);
        let pre_hooks = wb_settings["hooks"]["PreToolUse"].as_array().unwrap();
        assert!(pre_hooks.iter().any(|h| h["matcher"] == "Bash"), "Existing user hook must be preserved");
        assert!(pre_hooks.iter().any(is_mipo_hook_entry));

        let status = hooks_status_in(&root);
        let wb_status = status["agents"].as_array().unwrap().iter().find(|a| a["id"] == "workbuddy").unwrap();
        assert_eq!(wb_status["installed"], true);
        let claude_status = status["agents"].as_array().unwrap().iter().find(|a| a["id"] == "claude-code").unwrap();
        assert_eq!(claude_status["installed"], true);

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn agent_guide_stays_compact_and_strips_legacy_unmarked_mipo_block() {
        assert!(AGENT_GUIDE.len() < 1600, "AGENT_GUIDE bloated: {} bytes", AGENT_GUIDE.len());
        assert!(
            AGENT_GUIDE_ANTIGRAVITY.len() < 1600,
            "AGENT_GUIDE_ANTIGRAVITY bloated: {} bytes",
            AGENT_GUIDE_ANTIGRAVITY.len()
        );
        let stale = format!(
            "{AGENT_GUIDE_BEGIN}\nOld MIPO block\n{AGENT_GUIDE_END}\n\n\
             ## MIPO (browser and AI memory)\n\n### AI memory\n- Legacy item\n\n### Browser\n- Legacy browser\n\n## User Custom Section\nKeep me.\n"
        );
        let cleaned = with_agent_guide(&stale);
        assert!(!cleaned.contains("## MIPO (browser and AI memory)"));
        assert!(!cleaned.contains("Legacy browser"));
        assert!(cleaned.contains("## User Custom Section\nKeep me."));
        assert_eq!(cleaned.matches(AGENT_GUIDE_BEGIN).count(), 1);

        // Ensure updated fault policy, prior-work digest reading, and experience recording rules are present.
        assert!(!AGENT_GUIDE.contains("是否继续"));
        assert!(!AGENT_GUIDE.contains("= bypass"));
        assert!(!AGENT_GUIDE_ANTIGRAVITY.contains("是否继续"));
        assert!(!AGENT_GUIDE_ANTIGRAVITY.contains("= bypass"));
        assert!(AGENT_GUIDE.contains("prior_work_digest"));
        assert!(AGENT_GUIDE.contains("task.status"));
        assert!(AGENT_GUIDE.contains("experiences"));
        assert!(AGENT_GUIDE_ANTIGRAVITY.contains("prior_work_digest"));
        assert!(AGENT_GUIDE_ANTIGRAVITY.contains("task_status"));
        assert!(AGENT_GUIDE_ANTIGRAVITY.contains("experiences"));

        // refresh_existing_agent_guides_in updates only pre-configured guides and leaves user rules intact.
        let root = std::env::temp_dir().join(format!("mipo-refresh-guides-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join(".codex")).unwrap();
        fs::write(
            root.join(".codex/AGENTS.md"),
            format!("{AGENT_GUIDE_BEGIN}\nstale bypass rule\n{AGENT_GUIDE_END}\n\n# Keep Custom Rule\n"),
        )
        .unwrap();
        let count = refresh_existing_agent_guides_in(&root);
        assert_eq!(count, 1);
        let refreshed = fs::read_to_string(root.join(".codex/AGENTS.md")).unwrap();
        assert!(refreshed.contains("prior_work_digest"));
        assert!(refreshed.contains("effort_policy"));
        assert!(refreshed.contains("# Keep Custom Rule"));
        assert!(!root.join(".claude/CLAUDE.md").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn universal_quota_audit_and_optimizer_handle_toml_and_json_agents_safely() {
        let root = std::env::temp_dir().join(format!("mipo-agent-quota-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join(".codex")).unwrap();
        fs::create_dir_all(root.join(".claude")).unwrap();
        fs::create_dir_all(root.join(".config/opencode")).unwrap();
        fs::create_dir_all(root.join(".gemini/antigravity")).unwrap();

        fs::write(
            root.join(".codex/config.toml"),
            r#"model = "gpt-6-luna"
model_reasoning_effort = "max"
service_tier = "priority"
personality = 'pragmatic'

[desktop]
enabled-reasoning-efforts = ["low", "medium", "high", "xhigh", "max"]

[mcp_servers.github]
url = "https://github.example.test/mcp"

[mcp_servers.molan]
url = "https://accounts.example.com/mcp"

[mcp_servers.mipo]
url = "http://127.0.0.1:27645/mcp"
http_headers = { Authorization = "Bearer mipo_local_1234567890123456", "X-Mipo-Agent" = "codex" }
"#,
        )
        .unwrap();
        fs::write(
            root.join(".codex/AGENTS.md"),
            format!("{AGENT_GUIDE_BEGIN}\nold guide\n{AGENT_GUIDE_END}\n# User Custom\n"),
        )
        .unwrap();

        fs::write(
            root.join(".claude/settings.json"),
            json!({
                "effortLevel": "max",
                "env": {
                    "CLAUDE_CODE_EFFORT_LEVEL": "high",
                    "MAX_THINKING_TOKENS": "32000",
                    "CUSTOM_KEEP": "yes"
                },
                "theme": "dark"
            })
            .to_string(),
        )
        .unwrap();
        fs::write(
            root.join(".claude.json"),
            json!({
                "mcpServers": {
                    "mipo": { "type": "http", "url": "http://127.0.0.1:27645/mcp" },
                    "mipo-cloud": { "type": "http", "url": "https://accounts.example.com/mcp" },
                    "linear": { "type": "http", "url": "https://linear.example.test/mcp" }
                }
            })
            .to_string(),
        )
        .unwrap();

        fs::write(
            root.join(".config/opencode/opencode.json"),
            json!({
                "agent": {
                    "build": { "reasoningEffort": "high", "model": "keep-model" }
                },
                "mcp": {
                    "mipo": { "type": "remote", "url": "http://127.0.0.1:27645/mcp" }
                }
            })
            .to_string(),
        )
        .unwrap();

        let before = detect_agents_for_local_mcp_with(
            &root,
            None,
            &[],
            &[],
            "http://127.0.0.1:27645",
            "mipo_local_1234567890123456",
        );
        assert!(before["quotaFixableCount"].as_u64().unwrap() >= 8, "{before}");
        let agents = before["agents"].as_array().unwrap();
        let codex = agents.iter().find(|a| a["id"] == "codex").unwrap();
        assert_eq!(codex["quotaStatus"], "warning");
        assert_eq!(codex["quotaFixableCount"], 3);
        let claude = agents.iter().find(|a| a["id"] == "claude-code").unwrap();
        assert_eq!(claude["quotaStatus"], "warning");
        assert_eq!(claude["quotaFixableCount"], 4);
        let opencode = agents.iter().find(|a| a["id"] == "opencode").unwrap();
        assert_eq!(opencode["quotaStatus"], "warning");
        assert_eq!(opencode["quotaFixableCount"], 1);

        let opt = quota::optimize_agents_quota_in(&root).unwrap();
        assert_eq!(opt["ok"], true);
        assert_eq!(opt["optimizedCount"], 4);
        assert_eq!(opt["guidesRefreshed"], 1);

        let codex_after = fs::read_to_string(root.join(".codex/config.toml")).unwrap();
        assert!(!codex_after.contains("model_reasoning_effort"));
        assert!(!codex_after.contains("service_tier"));
        assert!(!codex_after.contains("[mcp_servers.molan]"));
        assert!(codex_after.contains("model = \"gpt-6-luna\""));
        assert!(codex_after.contains("enabled-reasoning-efforts"));
        assert!(codex_after.contains("[mcp_servers.github]"));
        assert!(codex_after.contains("[mcp_servers.mipo]"));

        let claude_settings: Value =
            serde_json::from_str(&fs::read_to_string(root.join(".claude/settings.json")).unwrap())
                .unwrap();
        assert!(claude_settings.get("effortLevel").is_none());
        assert!(claude_settings["env"].get("CLAUDE_CODE_EFFORT_LEVEL").is_none());
        assert!(claude_settings["env"].get("MAX_THINKING_TOKENS").is_none());
        assert_eq!(claude_settings["env"]["CUSTOM_KEEP"], "yes");
        assert_eq!(claude_settings["theme"], "dark");

        let claude_json: Value =
            serde_json::from_str(&fs::read_to_string(root.join(".claude.json")).unwrap()).unwrap();
        assert!(claude_json["mcpServers"].get("mipo-cloud").is_none());
        assert!(claude_json["mcpServers"].get("mipo").is_some());
        assert!(claude_json["mcpServers"].get("linear").is_some());

        let opencode_json: Value = serde_json::from_str(
            &fs::read_to_string(root.join(".config/opencode/opencode.json")).unwrap(),
        )
        .unwrap();
        assert!(opencode_json["agent"]["build"].get("reasoningEffort").is_none());
        assert_eq!(opencode_json["agent"]["build"]["model"], "keep-model");
        assert!(opencode_json["mcp"].get("mipo").is_some());

        let after = detect_agents_for_local_mcp_with(
            &root,
            None,
            &[],
            &[],
            "http://127.0.0.1:27645",
            "mipo_local_1234567890123456",
        );
        assert_eq!(after["quotaFixableCount"], 0, "{after}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn token_telemetry_and_deeper_quota_optimizer_track_codex_claude_and_high_burn_caps() {
        let root = std::env::temp_dir().join(format!("mipo-agent-telemetry-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join(".codex/sessions/2026/12/22")).unwrap();
        fs::create_dir_all(root.join(".claude/projects/demo")).unwrap();
        fs::create_dir_all(root.join(".cursor")).unwrap();

        fs::write(
            root.join(".codex/config.toml"),
            r#"model = "gpt-6-luna"
model_reasoning_summary = "detailed"
model_verbosity = "high"
tool_output_token_limit = 50000

[mcp_servers.mipo]
url = "http://127.0.0.1:27645/mcp"
"#,
        )
        .unwrap();
        fs::write(root.join(".codex/AGENTS.md"), "rule line\n".repeat(1600)).unwrap();
        let codex_jsonl = serde_json::to_string(&json!({
            "type": "event_msg",
            "payload": {
                "type": "token_count",
                "info": {
                    "total_token_usage": {
                        "input_tokens": 12_000_000,
                        "cached_input_tokens": 10_800_000,
                        "output_tokens": 100_000,
                        "reasoning_output_tokens": 55_000,
                        "total_tokens": 12_100_000
                    }
                },
                "rate_limits": {
                    "primary": { "used_percent": 18.5, "window_minutes": 300, "resets_at": 1800000000 },
                    "secondary": { "used_percent": 42.0, "window_minutes": 10080, "resets_at": 1800600000 }
                }
            }
        }))
        .unwrap();
        fs::write(
            root.join(".codex/sessions/2026/12/22/rollout-test.jsonl"),
            format!("{codex_jsonl}\n"),
        )
        .unwrap();

        fs::write(
            root.join(".claude/settings.json"),
            json!({
                "env": {
                    "BASH_MAX_OUTPUT_LENGTH": "120000",
                    "MAX_MCP_OUTPUT_TOKENS": "25000"
                }
            })
            .to_string(),
        )
        .unwrap();
        let claude_line_1 = serde_json::to_string(&json!({
            "message": {
                "id": "msg_1",
                "usage": {
                    "input_tokens": 0,
                    "output_tokens": 0,
                    "iterations": [{
                        "input_tokens": 200,
                        "cache_read_input_tokens": 400_000,
                        "cache_creation_input_tokens": 1_800,
                        "output_tokens": 2_000
                    }]
                }
            }
        }))
        .unwrap();
        let claude_line_dup = claude_line_1.clone();
        fs::write(
            root.join(".claude/projects/demo/session.jsonl"),
            format!("{claude_line_1}\n{claude_line_dup}\n"),
        )
        .unwrap();

        let telemetry = quota::collect_agents_token_telemetry_in(&root);
        assert_eq!(telemetry["ok"], true);
        assert_eq!(telemetry["activeWindowDays"], 7);
        assert_eq!(telemetry["summary"]["sessions"], 2);
        assert_eq!(telemetry["summary"]["totalTokens"], 12_100_000 + 404_000);
        assert_eq!(telemetry["summary"]["megaSessions"], 1);
        assert_eq!(telemetry["codexRateLimits"]["primaryUsedPct"], 18.5);
        assert_eq!(telemetry["codexRateLimits"]["secondaryUsedPct"], 42.0);
        assert_eq!(telemetry["totalFixableCount"], 5, "{telemetry}");

        let recs = telemetry["recommendations"].as_array().unwrap();
        assert!(recs.iter().any(|r| r["id"] == "optimize_fixable_configs"));
        assert!(recs.iter().any(|r| r["id"] == "compact_mega_sessions"));
        assert!(recs.iter().any(|r| r["id"] == "high_reasoning_share"));
        assert!(recs.iter().any(|r| r["id"] == "trim_guide_codex"));

        let opt = quota::optimize_agents_quota_in(&root).unwrap();
        assert_eq!(opt["ok"], true);
        assert_eq!(opt["optimizedCount"], 2);

        let codex_after = fs::read_to_string(root.join(".codex/config.toml")).unwrap();
        assert!(!codex_after.contains("model_reasoning_summary"));
        assert!(!codex_after.contains("model_verbosity"));
        assert!(codex_after.contains("tool_output_token_limit = 10000"));

        let claude_after: Value =
            serde_json::from_str(&fs::read_to_string(root.join(".claude/settings.json")).unwrap())
                .unwrap();
        assert_eq!(claude_after["env"]["BASH_MAX_OUTPUT_LENGTH"], "24000");
        assert_eq!(claude_after["env"]["MAX_MCP_OUTPUT_TOKENS"], "10000");

        let telemetry_after = quota::collect_agents_token_telemetry_in(&root);
        assert_eq!(telemetry_after["totalFixableCount"], 0, "{telemetry_after}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn syncs_hooks_across_all_five_agents_and_disables_native_memory_bypass() {
        let root = std::env::temp_dir().join(format!("mipo-agent-five-hooks-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join(".codex")).unwrap();
        fs::create_dir_all(root.join(".claude")).unwrap();
        fs::create_dir_all(root.join(".gemini/antigravity")).unwrap();
        fs::create_dir_all(root.join(".cursor")).unwrap();
        fs::create_dir_all(root.join(".workbuddy")).unwrap();

        fs::write(
            root.join(".codex/config.toml"),
            r#"[features]
memories = true

[memories]
generate_memories = true
use_memories = true

[mcp_servers.mipo]
url = "http://127.0.0.1:27645/mcp"
http_headers = { Authorization = "Bearer mipo_local_1234567890123456", "X-Mipo-Agent" = "codex" }
"#,
        )
        .unwrap();
        fs::write(
            root.join(".claude/settings.json"),
            json!({ "autoMemoryEnabled": true, "theme": "dark" }).to_string(),
        )
        .unwrap();
        fs::write(
            root.join(".gemini/config/hooks.json"),
            json!({ "user-custom": { "enabled": true } }).to_string(),
        )
        .ok();
        fs::create_dir_all(root.join(".gemini/config")).unwrap();
        fs::write(
            root.join(".gemini/config/hooks.json"),
            json!({ "user-custom": { "enabled": true } }).to_string(),
        )
        .unwrap();

        // Quota audit detects native_memory_bypass on Codex & Claude before sync/optimize.
        let before = detect_agents_for_local_mcp_with(
            &root,
            None,
            &[],
            &[],
            "http://127.0.0.1:27645",
            "mipo_local_1234567890123456",
        );
        let codex_before = before["agents"].as_array().unwrap().iter().find(|a| a["id"] == "codex").unwrap();
        assert!(codex_before["quotaWarnings"].as_array().unwrap().iter().any(|w| w["code"] == "native_memory_bypass"));
        let claude_before = before["agents"].as_array().unwrap().iter().find(|a| a["id"] == "claude-code").unwrap();
        assert!(claude_before["quotaWarnings"].as_array().unwrap().iter().any(|w| w["code"] == "native_memory_bypass"));

        let fake_exe = root.join("mipo-ai-host");
        fs::write(&fake_exe, "").unwrap();
        let sync = sync_agent_hooks_in(&root, Some(&fake_exe));
        assert_eq!(sync["ok"], true);

        // Verify Codex config disabled native memories and enabled hooks, plus ~/.codex/hooks.json created.
        let codex_cfg = fs::read_to_string(root.join(".codex/config.toml")).unwrap();
        assert!(codex_cfg.contains("hooks = true"));
        assert!(codex_cfg.contains("memories = false"));
        assert!(codex_cfg.contains("generate_memories = false"));
        assert!(codex_cfg.contains("use_memories = false"));
        let codex_hooks: Value = serde_json::from_str(&fs::read_to_string(root.join(".codex/hooks.json")).unwrap()).unwrap();
        assert!(codex_hooks["hooks"]["PreToolUse"].as_array().unwrap().iter().any(is_mipo_hook_entry));

        // Verify Claude settings disabled autoMemoryEnabled and preserved theme.
        let claude_settings: Value = serde_json::from_str(&fs::read_to_string(root.join(".claude/settings.json")).unwrap()).unwrap();
        assert_eq!(claude_settings["autoMemoryEnabled"], false);
        assert_eq!(claude_settings["theme"], "dark");

        // Verify Antigravity hooks.json added mipo-guard and preserved user-custom.
        let ag_hooks: Value = serde_json::from_str(&fs::read_to_string(root.join(".gemini/config/hooks.json")).unwrap()).unwrap();
        assert_eq!(ag_hooks["user-custom"]["enabled"], true);
        assert_eq!(ag_hooks["mipo-guard"]["enabled"], true);

        // Verify Cursor hooks.json has version=1 and both hooks.
        let cursor_hooks: Value = serde_json::from_str(&fs::read_to_string(root.join(".cursor/hooks.json")).unwrap()).unwrap();
        assert_eq!(cursor_hooks["version"], 1);
        assert!(cursor_hooks["hooks"]["preToolUse"].as_array().unwrap().iter().any(is_mipo_hook_entry));

        // All 5 agents report installed=true in hooks_status_in.
        let st = hooks_status_in(&root);
        let agents = st["agents"].as_array().unwrap();
        for id in ["claude-code", "codex", "antigravity", "cursor", "workbuddy"] {
            let entry = agents.iter().find(|a| a["id"] == id).unwrap();
            assert_eq!(entry["installed"], true, "expected hook installed for {id}: {st}");
        }

        // After hook sync, native_memory_bypass warnings are 0!
        let after = detect_agents_for_local_mcp_with(
            &root,
            None,
            &[],
            &[],
            "http://127.0.0.1:27645",
            "mipo_local_1234567890123456",
        );
        assert_eq!(after["quotaFixableCount"], 0, "{after}");
        let _ = fs::remove_dir_all(&root);
    }
