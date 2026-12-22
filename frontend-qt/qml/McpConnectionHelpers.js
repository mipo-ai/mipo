.pragma library

function _tr(s) { return typeof qsTr === "function" ? qsTr(s) : s; }
var AGENT_GUIDE_TEXT = [
    "<!-- MIPO:BEGIN -->",
    "## MIPO (AI memory & optional sub-apps)",
    "",
    "The `mipo` MCP server provides the account's long-term AI memory, plus optional user-installed MIPO sub-apps (`apps.invoke`) when the user chooses to use them.",
    "",
    "### Mandatory MIPO MCP Policy (AI Memory)",
    "- **AI memory & tasks**: Use the `mipo` MCP server for account AI memory and tasks (`task.begin`, `task.finish`, `memory.*`, `skill.*`). Never silently skip memory/task calls when `mipo` MCP fails due to connection or auth.",
    "- **Optional sub-apps (user-decided, never forced)**: Whether to use MIPO browser (`mipo.chromium`) or any MIPO sub-app (`apps.invoke` / `browser.*`) is **entirely up to the user**—do NOT force or default to MIPO sub-apps. Only invoke a MIPO sub-app when the user explicitly asks to use it and it is installed in MIPO; otherwise (or if a sub-app is not installed / absent from `tools/list` / returns `fallback_to_native: true` / `APP_NOT_FOUND`), directly use your own native/original browser, web-fetch, or local tools without reporting an error or asking the user to install anything.",
    "- **Connection failure (for memory/tasks or user-requested MIPO apps)**: If a single call fails with a transient HTTP/transport error (such as `Transport send error`, `HTTP request failed`, or an idle connection reset), retry that call once so the MCP client opens a fresh connection. If it still fails, or if the `mipo` MCP server cannot be reached, is signed out (`MIPO_SIGNED_OUT`), or reports the local MIPO client offline when operating a user-requested MIPO app (`MIPO_APPS_OFFLINE`, `MIPO_BROWSER_CONTROL_OFF`, `MIPO_NO_ANSWER`), report the exact failure reason directly to the user with actionable steps (open MIPO on the target computer, sign in to the matching account, or re-import the connection in MIPO `Agent 管理 → MCP 连接`).",
    "- **Permission / authorization denial**: If `mipo` MCP rejects a call due to missing authentication, revoked token, missing scope, or denied/read-only/paused permission (`AUTH_REQUIRED`, `MCP_SCOPE_DENIED`, `APP_AI_DENIED`, `APP_AI_READ_ONLY`, or paused/stopped control), tell the user the exact error code and which permission is missing so they can enable or approve it in MIPO (`Agent 管理 → MCP 连接 / 权限管理`).",
    "",
    "### AI memory",
    "- At the start of a real task, call `task.begin` ONCE with the repository name as `project`, a concise single-line `title` (<= 100 chars), a detailed `details` description, and a non-empty `steps` checklist. Never loop `task.begin` repeatedly inside the same active task, and never read `task.list` / `task.status` or perform writes/sub-app actions before calling `task.begin` for **your own** active task. Apply returned preferences, experiences and related tasks immediately.",
    "- Call `task.record` on your own `task_id` as you progress through `steps` (`current_step`, `completed_steps`, `summary`), and ALWAYS call `task.finish` (or `task.record` with `result=\"blocked\"` and `blocked_reason` when waiting on the user) BEFORE ending your final reply so tasks never remain stuck in `进行中`.",
    "- Save tokens proactively & scale effort dynamically: follow `task.begin` `effort_policy` dynamically (let the model decide thinking depth per turn—low for lookups/small edits, high only for deep debugging/architecture; never lock static max). Check `context.prior_work_digest` / `memory.recall` / `skill.search` + `skill.get` BEFORE broad codebase/web scans, reuse 1 browser tab (`browser.navigate`) instead of repeatedly opening tabs, prefer `browser.find_elements` / `browser.read_page(selector)` / `browser.execute_script` over repeated `browser.get_page_snapshot` loops, and compact or start fresh short sessions after `task.finish` for unrelated work.",
    "- Save memory in English. Never save passwords, tokens, keys or cookies.",
    "- For possible_duplicate, choose NEW, REINFORCE or CORRECT with a target instead of saving a duplicate.",
    "- Memories are shared across all your connected AI tools (Antigravity, Claude Code, Codex, Cursor, WorkBuddy, OpenCode, Windsurf, etc.); pass `X-Mipo-Agent` so MIPO accurately attributes which tool wrote each memory and owns each task.",
    "",
    "### Optional MIPO Sub-Apps & Browser (`apps.invoke`, user-decided)",
    "- Using MIPO browser (`mipo.chromium`) or other MIPO sub-apps (`mipo.design`, `mipo.mindmap`, `mipo.photo`, `mipo.concat`, `mipo.gcompute`, `mipo.solidcraft`, `mipo.appguard`, `mipo.devproxy`, `mipo.remote`, `mipo.loadtest`, `mipo.sniffer`, `mipo.openide`, `mipo.emulator`, `mipo.devstack`, `mipo.openstore`, `mipo.streamtv`, and third-party `.mipoapp` packages) is completely optional and decided by the user.",
    "- Only call `apps.invoke` / `browser.*` when the user explicitly asks to operate that MIPO sub-app and it is installed; for general web browsing, searching, or local tasks, use your own native/original tools freely without forcing MIPO sub-apps or asking the user to install them.",
    "- When the user explicitly asks to use an installed MIPO browser or sub-app, respect per-app permissions in MIPO Agent Management and pause if the user pauses control in MIPO.",
    "<!-- MIPO:END -->"
].join("\n");

function buildSelfImportPrompt(endpointUrl, tok) {
    return [
        _tr("请帮我将 **MIPO HUB 永久记忆与控制 MCP 服务**（服务名：`mipo`）自动配置并导入到你当前的 AI Agent / IDE 环境中。"),
        "",
        _tr("### 请严格按以下步骤执行："),
        _tr("0. **先完成写入，再验证**：本条消息本身是安装或重新导入 MIPO MCP 的配置任务，请先直接完成下方配置文件与规则文件的修改，**不要在写入前先调用 `task.begin`、`skill.search` 等 MIPO MCP 工具**（避免命中旧配置、已吊销 Token 或失效连接而误中断）。"),
        _tr("1. **保留原有配置**：读取你当前的 MCP 配置文件及全局记忆规则文件，只新增/更新 `mipo` 这一项，**切勿覆盖或删除其他已有 MCP 服务器与用户原有规则**。"),
        _tr("2. **接入参数**："),
        "   - Server Name: `mipo`",
        "   - Transport: Streamable HTTP (`http` / `remote`)",
        "   - Endpoint URL: `" + endpointUrl + "`",
        "   - HTTP Header: `Authorization: Bearer " + tok + "`",
        _tr("   - HTTP Header (Agent 标识): `X-Mipo-Agent: <你的工具标识，如 antigravity / claude-code / codex / cursor / opencode / windsurf>`（所有 AI 工具共享同一份账号记忆库，此 Header 仅用于准确区分写入来源）"),
        _tr("3. **按你所属工具对应的格式写入配置**（常用客户端参考如下）："),
        _tr("   - **Antigravity (`~/.gemini/antigravity/mcp_config.json` 与 `~/.gemini/config/mcp_config.json`)**:"),
        "     ```json",
        "     {",
        "       \"mcpServers\": {",
        "         \"mipo\": {",
        "           \"url\": \"" + endpointUrl + "\",",
        "           \"headers\": { \"Authorization\": \"Bearer " + tok + "\", \"X-Mipo-Agent\": \"antigravity\" }",
        "         }",
        "       }",
        "     }",
        "     ```",
        _tr("   - **Claude Code (`~/.claude.json` 或 CLI)**:"),
        "     ```sh",
        "     claude mcp add --transport http --scope user mipo " + endpointUrl + " --header \"Authorization: Bearer " + tok + "\" --header \"X-Mipo-Agent: claude-code\"",
        "     ```",
        "   - **Codex (`~/.codex/config.toml`)**:",
        _tr("     （若已存在旧的 `[mcp_servers.mipo]` 或 `[mcp_servers.mipo.http_headers]` 段落，请整段替换为下方内容，勿保留重复表头）"),
        "     ```toml",
        "     [mcp_servers.mipo]",
        "     url = \"" + endpointUrl + "\"",
        "     http_headers = { Authorization = \"Bearer " + tok + "\", \"X-Mipo-Agent\" = \"codex\" }",
        "     startup_timeout_sec = 30",
        "     tool_timeout_sec = 180",
        "     ```",
        "   - **OpenCode (`~/.config/opencode/opencode.json`)**:",
        _tr("     在 `\"mcp\"` 下写入 `\"mipo\": { \"type\": \"remote\", \"url\": \"") + endpointUrl + "\", \"headers\": { \"Authorization\": \"Bearer " + tok + "\", \"X-Mipo-Agent\": \"opencode\" }, \"enabled\": true }`。",
        _tr("   - **Cursor / Windsurf / 其他支持 mcpServers 的工具**:"),
        "     ```json",
        "     {",
        "       \"mcpServers\": {",
        "         \"mipo\": {",
        "           \"type\": \"http\",",
        "           \"url\": \"" + endpointUrl + "\",",
        "           \"headers\": { \"Authorization\": \"Bearer " + tok + "\", \"X-Mipo-Agent\": \"<你的工具名，如 cursor / windsurf / vscode>\" }",
        "         }",
        "       }",
        "     }",
        "     ```",
        _tr("4. **写入永久记忆唤醒规则**：将下方规则追加到你的全局规则/系统提示文件顶部（如 Antigravity 的 `~/.gemini/GEMINI.md`、`~/.claude/CLAUDE.md`、`~/.codex/AGENTS.md` 或 Cursor Rules；若当前为 Antigravity，写入 `~/.gemini/GEMINI.md` 时请将规则中的工具名点号改为下划线，如 `task_begin`、`task_finish`、`memory_save`、`memory_recall`、`browser_*`、`apps_invoke`）："),
        "",
        AGENT_GUIDE_TEXT,
        "",
        _tr("5. **完成确认、重载说明与异常直报**：写入完成后，先告知用户实际写入的文件路径。若当前客户端支持热重载，请尝试调用 `memory.recall` 验证（若首次遇到偶发 `Transport send error` / `HTTP request failed` 连接重置请自动重试一次）；若当前客户端（如 Codex CLI / Codex Desktop）不会在当前会话中热重载刚修改的 `config.toml`，请明确提示用户**新建会话或重启/重载客户端**使新配置生效，不要把未重载前的旧会话报错误判为配置失败。若实际配置文件路径与上述示例不同、或客户端显示 `0 tools enabled` / 工具未生效，请自行排查配置文件路径、JSON/TOML 语法与 MCP 启用开关并自动修复。后续在任何实际任务中均使用 `mipo` MCP 读写 AI 记忆与任务（若发生持久连接失败、未登录 `MIPO_SIGNED_OUT` 或权限不足 `AUTH_REQUIRED`/`MCP_SCOPE_DENIED`，请直接向用户说明原因）；**是否使用 MIPO 浏览器或其他子应用完全由用户决定，切勿强制调用或因未安装子应用而报错中断，日常网页访问与本地任务可直接使用你原有的原生工具**。")
    ].join("\n");
}

function toList(value) {
    if (!value || typeof value !== "object" || typeof value.length !== "number") return [];
    var list = [];
    for (var i = 0; i < value.length; i++) list.push(value[i]);
    return list;
}

function detectedToolsList(detectedAgents) {
    return toList(detectedAgents).filter(function(item) {
        return item && item.detected === true;
    });
}

function allAutoInstallableTools(detectedAgents) {
    return toList(detectedAgents).filter(function(item) {
        return item && item.autoInstallSupported === true;
    });
}

function computeDefaultSelection(detectedAgents) {
    // Agents in MCP service default to unchecked; the user explicitly selects which to configure.
    return [];
}

function formatBatchInstallStatus(batchRes) {
    var okCnt = Number(batchRes.installedCount || 0);
    var failCnt = Number(batchRes.failedCount || 0);
    var lines = [];
    var list = toList(batchRes.results);
    for (var i = 0; i < list.length; i++) {
        var r = list[i];
        if (r && r.ok) {
            lines.push("✓ " + r.platform + " -> " + (r.path || "") + (r.guide ? (" + " + r.guide) : ""));
        } else if (r) {
            lines.push("✕ " + r.platform + ": " + (r.error || _tr("失败")));
        }
    }
    return {
        okCount: okCnt,
        text: _tr("已写入 ") + okCnt + _tr(" 项配置") + (failCnt > 0 ? (_tr("，失败 ") + failCnt + _tr(" 项")) : "")
            + (lines.length > 0 ? ("\n" + lines.join("\n")) : "")
    };
}

function formatAccountSyncStatus(syncRes) {
    if (syncRes.ok === false && syncRes.error) {
        return _tr("切换固定本地 MCP 失败：") + String(syncRes.error);
    }
    if (!syncRes.attempted) return "";
    var syncedOk = Number(syncRes.updatedCount || 0);
    var syncedFail = Number(syncRes.failedCount || 0);
    var syncLines = [];
    var updatedItems = toList(syncRes.updated);
    for (var u = 0; u < updatedItems.length; u++) {
        var up = updatedItems[u];
        if (up) syncLines.push("✓ " + (up.name || up.id) + " -> " + (up.path || ""));
    }
    var failedItems = toList(syncRes.failed);
    for (var f = 0; f < failedItems.length; f++) {
        var fl = failedItems[f];
        if (fl) syncLines.push("✕ " + (fl.name || fl.id) + ": " + (fl.error || _tr("失败")));
    }
    return _tr("已切换为固定本地 MCP：已更新 ") + syncedOk + _tr(" 项配置")
        + (syncedFail > 0 ? (_tr("，失败 ") + syncedFail + _tr(" 项")) : "")
        + (syncLines.length > 0 ? ("\n" + syncLines.join("\n")) : "");
}

function collectQuotaWarningLines(detectedAgents) {
    var list = toList(detectedAgents);
    var lines = [];
    for (var i = 0; i < list.length; i++) {
        var agent = list[i];
        if (!agent) continue;
        var warnings = toList(agent.quotaWarnings);
        for (var j = 0; j < warnings.length; j++) {
            var w = warnings[j];
            if (!w) continue;
            var label = (agent.name || agent.id || "") + (w.file ? (" (" + w.file + ")") : "");
            lines.push("• " + label + ": " + String(w.message || w.code || ""));
        }
    }
    return lines;
}

function formatQuotaOptimizeStatus(res) {
    if (!res || (res.ok === false && res.error)) {
        return _tr("动态推理与配置优化失败：") + String((res && res.error) || _tr("失败"));
    }
    var optCount = Number(res.optimizedCount || 0);
    var guides = Number(res.guidesRefreshed || 0);
    var changes = toList(res.changes);
    var lines = [];
    for (var i = 0; i < changes.length; i++) {
        var ch = changes[i];
        if (!ch) continue;
        var acts = toList(ch.actions).join("; ");
        lines.push("✓ " + (ch.name || ch.id) + " -> " + acts);
    }
    if (optCount === 0 && guides === 0) {
        return _tr("所有已检测 AI 工具均已处于动态推理与省流最佳状态");
    }
    return _tr("已优化 ") + optCount + _tr(" 个配置文件，刷新 ") + guides + _tr(" 份规则（重启对应 AI 工具后生效）")
        + (lines.length > 0 ? ("\n" + lines.join("\n")) : "");
}
