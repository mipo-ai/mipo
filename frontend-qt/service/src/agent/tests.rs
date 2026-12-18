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
        assert!(refreshed.contains("# Keep Custom Rule"));
        assert!(!root.join(".claude/CLAUDE.md").exists());
        let _ = fs::remove_dir_all(&root);
    }
