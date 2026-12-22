.pragma library

function _tr(s) { return typeof qsTr === "function" ? qsTr(s) : s; }
var AGENT_SPECS = {
    "claude-code": { label: "Claude Code", light: "#D97706", dark: "#FBBF24" },
    "codex":       { label: "Codex",       light: "#059669", dark: "#34D399" },
    "cursor":      { label: "Cursor",      light: "#2563EB", dark: "#60A5FA" },
    "antigravity": { label: "Antigravity", light: "#7C3AED", dark: "#A78BFA" },
    "opencode":    { label: "OpenCode",    light: "#0891B2", dark: "#22D3EE" },
    "windsurf":    { label: "Windsurf",    light: "#0D9488", dark: "#2DD4BF" },
    "vscode":      { label: "VS Code",     light: "#0284C7", dark: "#38BDF8" },
    "trae":        { label: "Trae",        light: "#DB2777", dark: "#F472B6" },
    "zed":         { label: "Zed",         light: "#EA580C", dark: "#FB923C" },
    "workbuddy":   { label: "WorkBuddy",   light: "#D97706", dark: "#F59E0B" },
    "deepseek":    { label: "DeepSeek",    light: "#2563EB", dark: "#60A5FA" },
    "mipo":        { label: "MIPO HUB",     light: "#3D5AF1", dark: "#6382FF" }
};

function isSequence(value) {
    return value !== null && value !== undefined && typeof value === "object" && typeof value.length === "number";
}

function canonicalId(raw) {
    var trimmed = String(raw || "").trim();
    if (!trimmed) return "";
    var normalized = trimmed.toLowerCase().replace(/[_\s]+/g, "-");
    if (normalized === "claude" || normalized === "claude-code" || normalized === "claude-cli" || normalized === "claude-desktop" || normalized.indexOf("claude-code") === 0) {
        return "claude-code";
    }
    if (normalized === "codex" || normalized === "openai-codex" || normalized === "codex-cli" || normalized.indexOf("codex") === 0) {
        return "codex";
    }
    if (normalized === "cursor" || normalized === "cursor-vscode" || normalized === "cursor-ide" || normalized.indexOf("cursor") === 0) {
        return "cursor";
    }
    if (normalized === "antigravity" || normalized === "google-antigravity" || normalized === "agy" || normalized.indexOf("antigravity") === 0) {
        return "antigravity";
    }
    if (normalized === "opencode" || normalized === "open-code" || normalized.indexOf("opencode") === 0) {
        return "opencode";
    }
    if (normalized === "windsurf" || normalized === "codeium-windsurf" || normalized.indexOf("windsurf") === 0) {
        return "windsurf";
    }
    if (normalized === "vscode" || normalized === "vs-code" || normalized === "copilot" || normalized === "github-copilot" || normalized === "visual-studio-code") {
        return "vscode";
    }
    if (normalized === "trae" || normalized === "trae-ide" || normalized.indexOf("trae") === 0) {
        return "trae";
    }
    if (normalized === "zed" || normalized === "zed-editor") {
        return "zed";
    }
    if (normalized === "workbuddy" || normalized === "work-buddy" || normalized === "workbuddy-ai" || normalized.indexOf("workbuddy") === 0) {
        return "workbuddy";
    }
    if (normalized === "deepseek" || normalized === "deepseek-cli" || normalized === "deepseek-desktop" || normalized.indexOf("deepseek") === 0) {
        return "deepseek";
    }
    if (normalized === "mipo" || normalized === "mipo-ai" || normalized === "mipo-browser" || normalized === "mipo-account-center") {
        return "mipo";
    }
    return trimmed;
}

function displayName(raw) {
    var id = canonicalId(raw);
    if (!id) return _tr("未标注 Agent");
    if (AGENT_SPECS[id]) return AGENT_SPECS[id].label;
    return id;
}

function badgeColor(raw, isDark) {
    var id = canonicalId(raw);
    if (id && AGENT_SPECS[id]) return isDark === true ? AGENT_SPECS[id].dark : AGENT_SPECS[id].light;
    return isDark === true ? "#94A3B8" : "#475569";
}

function agentOptions(overview, agents, records) {
    var options = [{ label: _tr("全部 AI Agent"), value: "" }];
    var seen = {};
    function pushAgent(rawId, count) {
        var id = canonicalId(rawId);
        if (!id || seen[id]) return;
        seen[id] = true;
        var label = displayName(id);
        if (typeof count === "number" && count > 0) label += " (" + count + ")";
        options.push({ label: label, value: id });
    }
    var stats = overview && overview.source_agents;
    if (isSequence(stats)) {
        for (var i = 0; i < stats.length; i++) {
            var entry = stats[i];
            if (entry) {
                var agentCount = Number(entry.records !== undefined ? entry.records : (entry.total !== undefined ? entry.total : (entry.count || 0)));
                pushAgent(entry.agent || entry.id || entry.name, agentCount);
            }
        }
    }
    if (isSequence(agents)) {
        for (var j = 0; j < agents.length; j++) {
            var agent = agents[j];
            if (agent) pushAgent(agent.agent || agent.id || agent.name || agent.label, 0);
        }
    }
    if (isSequence(records)) {
        for (var k = 0; k < records.length; k++) {
            var rec = records[k];
            if (rec && rec.source_agent) pushAgent(rec.source_agent, 0);
        }
    }
    var knownKeys = ["claude-code", "codex", "cursor", "antigravity", "workbuddy", "opencode", "windsurf"];
    for (var m = 0; m < knownKeys.length; m++) {
        pushAgent(knownKeys[m], 0);
    }
    return options;
}
