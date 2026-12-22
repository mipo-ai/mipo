use super::*;

pub(super) fn extract_spec_mipo_entry(spec: &ResolvedAgentSpec, cfg_file: &Path) -> Option<ExtractedMipoEntry> {
    if let Some(top_key) = spec.json_key.as_deref() {
        extract_json_mipo_entry(cfg_file, &spec.id, top_key)
    } else {
        extract_toml_mipo_entry(cfg_file)
    }
}

fn find_json_mipo_key<'a>(object: &'a serde_json::Map<String, Value>, top_key: &'a str) -> Option<&'a str> {
    [top_key, "mcpServers", "context_servers", "mcp"].into_iter().find(|&candidate| object.get(candidate).and_then(|v| v.get(NAME)).is_some()).map(|v| v as _)
}

fn extract_json_mipo_entry(path: &Path, platform: &str, top_key: &str) -> Option<ExtractedMipoEntry> {
    let text = fs::read_to_string(path).ok()?;
    let val = parse_json_lenient(&text).ok()?;
    let obj = val.as_object()?;
    let matched_key = find_json_mipo_key(obj, top_key)?;
    let entry_val = obj.get(matched_key)?.get(NAME)?;

    let mut out = ExtractedMipoEntry::default();

    let Some(entry_obj) = entry_val.as_object() else {
        return Some(out);
    };

    let target = if platform == "zed"
        && entry_obj.get("url").is_none()
        && entry_obj.get("headers").is_none()
        && let Some(settings) = entry_obj.get("settings").and_then(Value::as_object)
    {
        settings
    } else {
        entry_obj
    };

    out.url = target
        .get("url")
        .or_else(|| target.get("httpUrl"))
        .or_else(|| target.get("serverUrl"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    out.token = target
        .get("headers")
        .and_then(Value::as_object)
        .and_then(|headers| {
            headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("authorization"))
                .and_then(|(_, v)| v.as_str())
        })
        .and_then(extract_bearer_token);

    if out.url.is_none()
        && out.token.is_none()
        && entry_obj.get("command").is_some()
    {
        out.is_stdio = true;
    }

    Some(out)
}

fn extract_toml_mipo_entry(path: &Path) -> Option<ExtractedMipoEntry> {
    let text = fs::read_to_string(path).ok()?;
    let mut found = false;
    let mut url: Option<String> = None;
    let mut token: Option<String> = None;
    let mut is_stdio = false;
    let mut section = String::new();
    let mut in_inline_headers = false;
    let mut brace_depth = 0i32;

    for raw_line in text.lines() {
        let line = strip_toml_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_inline_headers = false;
            brace_depth = 0;
            section = line[1..line.len() - 1].replace(['"', '\''], "");
            if section == "mcp_servers.mipo" || section.starts_with("mcp_servers.mipo.") {
                found = true;
            }
            continue;
        }

        if section == "mcp_servers.mipo" {
            if in_inline_headers {
                if token.is_none() {
                    token = extract_toml_auth_from_chunk(line);
                }
                brace_depth += count_braces(line);
                if brace_depth <= 0 {
                    in_inline_headers = false;
                }
                continue;
            }
            if let Some((key, val)) = split_toml_kv(line) {
                if key == "url" {
                    url = unquote_toml_string(val);
                } else if key == "command" {
                    is_stdio = true;
                } else if key == "http_headers" || key == "headers" {
                    if token.is_none() {
                        token = extract_toml_auth_from_chunk(val);
                    }
                    let delta = count_braces(val);
                    if val.contains('{') && delta > 0 {
                        in_inline_headers = true;
                        brace_depth = delta;
                    }
                }
            }
        } else if section == "mcp_servers.mipo.http_headers"
            || section == "mcp_servers.mipo.headers"
        {
            if let Some((key, val)) = split_toml_kv(line)
                && key.eq_ignore_ascii_case("authorization")
                && let Some(raw_auth) = unquote_toml_string(val)
            {
                token = extract_bearer_token(&raw_auth);
            }
        } else if (line.starts_with("mcp_servers.mipo.")
            || line.starts_with("mcp_servers.\"mipo\"."))
            && let Some((key, val)) = split_toml_kv(line)
        {
            found = true;
            if key.ends_with(".url") {
                url = unquote_toml_string(val);
            } else if key.to_ascii_lowercase().ends_with(".authorization")
                && let Some(raw_auth) = unquote_toml_string(val)
            {
                token = extract_bearer_token(&raw_auth);
            }
        }
    }

    if !found {
        return None;
    }
    let is_stdio = is_stdio && url.is_none() && token.is_none();
    Some(ExtractedMipoEntry {
        url,
        token,
        is_stdio,
    })
}

pub(super) fn split_toml_kv(line: &str) -> Option<(String, &str)> {
    let (left, right) = line.split_once('=')?;
    let key = left.trim().replace(['"', '\''], "");
    Some((key, right.trim()))
}

pub(super) fn unquote_toml_string(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.len() >= 2
        && ((trimmed.starts_with('"') && trimmed.ends_with('"'))
            || (trimmed.starts_with('\'') && trimmed.ends_with('\'')))
    {
        Some(trimmed[1..trimmed.len() - 1].to_owned())
    } else {
        None
    }
}

fn extract_toml_auth_from_chunk(chunk: &str) -> Option<String> {
    let lower = chunk.to_ascii_lowercase();
    let idx = lower.find("authorization")?;
    let rest = &chunk[idx + "authorization".len()..];
    let after_eq = rest.trim_start().trim_start_matches(['"', '\'']).trim_start().split_once('=')?.1.trim_start();
    let quote = after_eq.chars().next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let inner = &after_eq[1..];
    let end = inner.find(quote)?;
    extract_bearer_token(&inner[..end])
}

pub(super) fn strip_toml_comment(line: &str) -> &str {
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if in_double {
            if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
            continue;
        }
        if in_single {
            if ch == '\'' {
                in_single = false;
            }
            continue;
        }
        match ch {
            '"' => in_double = true,
            '\'' => in_single = true,
            '#' => return &line[..idx],
            _ => {}
        }
    }
    line
}

fn count_braces(text: &str) -> i32 {
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;
    let mut delta = 0i32;
    for ch in text.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        if in_double {
            if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
            continue;
        }
        if in_single {
            if ch == '\'' {
                in_single = false;
            }
            continue;
        }
        match ch {
            '"' => in_double = true,
            '\'' => in_single = true,
            '{' => delta += 1,
            '}' => delta -= 1,
            _ => {}
        }
    }
    delta
}

fn extract_bearer_token(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.len() <= 7 {
        return None;
    }
    if trimmed[..7].eq_ignore_ascii_case("bearer ") {
        let tok = trimmed[7..].trim();
        if !tok.is_empty() {
            return Some(tok.to_owned());
        }
    }
    None
}

pub(super) fn parse_json_lenient(text: &str) -> Result<Value, HostError> {
    if text.trim().is_empty() {
        return Ok(json!({}));
    }
    if let Ok(value) = serde_json::from_str::<Value>(text) {
        return Ok(value);
    }
    let stripped = strip_jsonc_comments_and_trailing_commas(text);
    serde_json::from_str::<Value>(&stripped)
        .map_err(|_| HostError::new("AGENT_CONFIG_INVALID", "Agent JSON is invalid"))
}

fn strip_jsonc_comments_and_trailing_commas(input: &str) -> String {
    let mut no_comments = String::with_capacity(input.len());
    let mut chars = input.char_indices().peekable();
    let mut in_string = false;
    let mut escaped = false;
    while let Some((_, ch)) = chars.next() {
        if in_string {
            no_comments.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        if ch == '"' {
            in_string = true;
            no_comments.push(ch);
            continue;
        }
        if ch == '/'
            && let Some(&(_, next_ch)) = chars.peek()
        {
            if next_ch == '/' {
                chars.next();
                for (_, c) in chars.by_ref() {
                    if c == '\n' {
                        no_comments.push('\n');
                        break;
                    }
                }
                continue;
            }
            if next_ch == '*' {
                chars.next();
                let mut prev = '\0';
                for (_, c) in chars.by_ref() {
                    if prev == '*' && c == '/' {
                        break;
                    }
                    prev = c;
                }
                continue;
            }
        }
        no_comments.push(ch);
    }

    let mut clean = String::with_capacity(no_comments.len());
    let iter = no_comments.char_indices().peekable();
    in_string = false;
    escaped = false;
    for (idx, ch) in iter {
        if in_string {
            clean.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        if ch == '"' {
            in_string = true;
            clean.push(ch);
            continue;
        }
        if ch == ',' {
            let rest = &no_comments[idx + 1..];
            if rest.trim_start().starts_with(['}', ']']) {
                continue;
            }
        }
        clean.push(ch);
    }
    clean
}

pub(super) fn valid_token(token: &str) -> bool {
    token
        .strip_prefix("mipo_local_")
        .or_else(|| token.strip_prefix("mipo_pat_"))
        .is_some_and(|value| {
            (16..=128).contains(&value.len())
                && value
                    .chars()
                    .all(|char| char.is_ascii_alphanumeric() || char == '_' || char == '-')
        })
}

pub(super) fn mcp_url(server: &str) -> Result<String, HostError> {
    let mut url = reqwest::Url::parse(server)
        .map_err(|_| HostError::new("SERVER_URL_INVALID", "Invalid account server URL"))?;
    url.set_path("/mcp");
    url.set_query(None);
    url.set_fragment(None);
    Ok(url.to_string())
}

pub(super) fn normalize_server(server: &str) -> String {
    if let Ok(url) = reqwest::Url::parse(server.trim())
        && let Some(host) = url.host_str()
    {
        return match url.port() {
            Some(port) => format!("{}://{}:{}", url.scheme().to_ascii_lowercase(), host.to_ascii_lowercase(), port),
            None => format!("{}://{}", url.scheme().to_ascii_lowercase(), host.to_ascii_lowercase()),
        };
    }
    server.trim().trim_end_matches('/').to_ascii_lowercase()
}

pub(super) fn url_matches_server(raw_url: &str, server: &str) -> bool {
    let Ok(expected_str) = mcp_url(server) else {
        return false;
    };
    let Ok(expected) = reqwest::Url::parse(&expected_str) else {
        return false;
    };
    let Ok(actual) = reqwest::Url::parse(raw_url.trim()) else {
        return false;
    };
    actual.scheme().eq_ignore_ascii_case(expected.scheme())
        && actual
            .host_str()
            .zip(expected.host_str())
            .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b))
        && actual.port_or_known_default() == expected.port_or_known_default()
        && actual.path().trim_end_matches('/') == expected.path().trim_end_matches('/')
}

pub(super) fn sha256_hex(text: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(text.as_bytes());
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

pub(super) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub(super) fn load_ledger_in(data_home: &Path) -> AgentSyncLedger {
    let path = data_home.join(LEDGER_REL_PATH);
    let Ok(text) = fs::read_to_string(path) else {
        return AgentSyncLedger::default();
    };
    serde_json::from_str(&text).unwrap_or_default()
}

pub(super) fn save_ledger_in(data_home: &Path, ledger: &AgentSyncLedger) {
    let path = data_home.join(LEDGER_REL_PATH);
    let Ok(body) = serde_json::to_string_pretty(ledger) else {
        return;
    };
    let _ = write_config_atomic(&path, "", &(body + "\n"));
}

pub(super) fn home() -> PathBuf {
    env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn guide_path_in(home: &Path, platform: &str) -> Option<PathBuf> {
    find_spec(platform)
        .and_then(|spec| spec.guide_rel)
        .map(|rel| home.join(rel))
}

fn agent_guide_for_platform(platform: &str) -> &'static str {
    if platform == "antigravity" {
        AGENT_GUIDE_ANTIGRAVITY
    } else {
        AGENT_GUIDE
    }
}

fn strip_legacy_unmarked_mipo_section(text: &str) -> String {
    let legacy_heading = "## MIPO (browser and AI memory)";
    let Some(start) = text.find(legacy_heading) else {
        return text.to_owned();
    };
    let rest = &text[start + legacy_heading.len()..];
    let mut end_rel = rest.len();
    let mut offset = 0usize;
    for line in rest.split_inclusive('\n') {
        let trimmed = line.trim();
        let is_top_heading = trimmed.starts_with("# ")
            || (trimmed.starts_with("## ")
                && !trimmed.starts_with("## MIPO"));
        if is_top_heading {
            end_rel = offset;
            break;
        }
        offset += line.len();
    }
    let before = text[..start].trim_end();
    let after = rest[end_rel..].trim_start_matches(['\r', '\n']);
    match (before.is_empty(), after.is_empty()) {
        (true, true) => String::new(),
        (true, false) => after.to_owned(),
        (false, true) => format!("{before}\n"),
        (false, false) => format!("{before}\n\n{after}"),
    }
}

pub(super) fn with_agent_guide_for_platform(text: &str, platform: &str) -> String {
    let guide = agent_guide_for_platform(platform);
    let block = format!("{AGENT_GUIDE_BEGIN}\n{guide}\n{AGENT_GUIDE_END}");
    let mut kept = text.to_owned();
    if let (Some(begin), Some(end)) = (text.find(AGENT_GUIDE_BEGIN), text.find(AGENT_GUIDE_END))
        && end > begin
    {
        let after_end = end + AGENT_GUIDE_END.len();
        let mut remainder = format!("{}{}", &text[..begin], &text[after_end..]);
        if begin == 0 {
            if let Some(stripped) = remainder.strip_prefix("\r\n\r\n") {
                remainder = stripped.to_owned();
            } else if let Some(stripped) = remainder.strip_prefix("\n\n") {
                remainder = stripped.to_owned();
            }
        }
        kept = remainder;
    }
    kept = strip_legacy_unmarked_mipo_section(&kept);
    kept = kept.trim_start_matches(['\r', '\n']).to_owned();
    if platform == "cursor" {
        let trimmed = kept.trim();
        let body = if trimmed.is_empty() {
            format!("---\ndescription: MIPO HUB memory and task lifecycle rules\nalwaysApply: true\n---\n\n{block}\n")
        } else if kept.starts_with("---\n") {
            format!("{kept}\n\n{block}\n")
        } else {
            format!("---\ndescription: MIPO HUB memory and task lifecycle rules\nalwaysApply: true\n---\n\n{block}\n\n{kept}")
        };
        return body;
    }
    if kept.is_empty() {
        format!("{block}\n")
    } else {
        format!("{block}\n\n{kept}")
    }
}

#[cfg(test)]
pub(super) fn with_agent_guide(text: &str) -> String {
    with_agent_guide_for_platform(text, "default")
}

fn sync_guide_file(file: &Path, platform: &str) -> Value {
    let Some(parent) = file.parent() else {
        return Value::Null;
    };
    if fs::create_dir_all(parent).is_err() {
        return Value::Null;
    }
    let before = fs::read_to_string(file).unwrap_or_default();
    if !before.is_empty() {
        let backup_path = PathBuf::from(format!("{}.bak", file.display()));
        let _ = fs::copy(file, &backup_path);
    }
    let after = with_agent_guide_for_platform(&before, platform);
    if fs::write(file, after).is_ok() {
        json!(file.display().to_string())
    } else {
        Value::Null
    }
}

pub(super) fn install_guide_in(home_dir: &Path, platform: &str) -> Value {
    let Some(file) = guide_path_in(home_dir, platform) else {
        return Value::Null;
    };
    let primary = sync_guide_file(&file, platform);
    if platform == "workbuddy" {
        let wb_dir = home_dir.join(".workbuddy");
        if wb_dir.is_dir() {
            let root_mem = wb_dir.join("MEMORY.md");
            if root_mem.exists() {
                let _ = sync_guide_file(&root_mem, platform);
            }
            if let Ok(entries) = fs::read_dir(&wb_dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir()
                        && path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .is_some_and(|n| n.starts_with("user-"))
                    {
                        let user_mem = path.join("MEMORY.md");
                        if user_mem.exists() || path.join("SOUL.md").exists() {
                            let _ = sync_guide_file(&user_mem, platform);
                        }
                    }
                }
            }
        }
    }
    primary
}

fn canonical_agent_header(platform: &str) -> &'static str {
    match platform {
        "claude-code" => "claude-code",
        "codex" => "codex",
        "opencode" => "opencode",
        "cursor" => "cursor",
        "workbuddy" => "workbuddy",
        "antigravity" => "antigravity",
        "vscode" => "vscode",
        "trae" => "trae",
        "zed" => "zed",
        _ => "windsurf",
    }
}

pub(super) fn codex_config(before: &str, url: &str, token: &str) -> String {
    let mut kept: Vec<String> = Vec::new();
    let mut extra_mipo_lines: Vec<String> = Vec::new();
    let mut in_mipo = false;
    let mut dropping_section = false;
    let mut skip_inline_headers = false;
    let mut header_brace_depth = 0i32;

    for line in before.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            skip_inline_headers = false;
            header_brace_depth = 0;
            let header = trimmed[1..trimmed.len() - 1]
                .split('#')
                .next()
                .unwrap_or("")
                .replace(['"', '\''], "");
            in_mipo = header == "mcp_servers.mipo";
            dropping_section = in_mipo
                || header == "mcp_servers.mipo.http_headers"
                || header == "mcp_servers.mipo.headers";
            if !dropping_section {
                kept.push(line.to_owned());
            }
            continue;
        }

        if in_mipo {
            if skip_inline_headers {
                header_brace_depth += count_braces(strip_toml_comment(trimmed));
                if header_brace_depth <= 0 {
                    skip_inline_headers = false;
                }
                continue;
            }
            if let Some((key, val)) = split_toml_kv(strip_toml_comment(trimmed)) {
                if key == "url" {
                    continue;
                }
                if key == "http_headers" || key == "headers" {
                    let delta = count_braces(val);
                    if val.contains('{') && delta > 0 {
                        skip_inline_headers = true;
                        header_brace_depth = delta;
                    }
                    continue;
                }
            }
            if !trimmed.is_empty() {
                extra_mipo_lines.push(line.to_owned());
            }
            continue;
        }

        if !dropping_section
            && (trimmed.starts_with("mcp_servers.mipo.")
                || trimmed.starts_with("mcp_servers.\"mipo\"."))
        {
            continue;
        }
        if !dropping_section {
            kept.push(line.to_owned());
        }
    }

    while kept.last().is_some_and(|line| line.trim().is_empty()) {
        kept.pop();
    }
    if !kept.is_empty() {
        kept.push(String::new());
    }
    let has_startup_timeout = extra_mipo_lines.iter().any(|l| {
        split_toml_kv(strip_toml_comment(l.trim()))
            .is_some_and(|(k, _)| k == "startup_timeout_sec")
    });
    let has_tool_timeout = extra_mipo_lines.iter().any(|l| {
        split_toml_kv(strip_toml_comment(l.trim()))
            .is_some_and(|(k, _)| k == "tool_timeout_sec")
    });
    kept.push("[mcp_servers.mipo]".to_owned());
    kept.push(format!("url = {url:?}"));
    kept.push(format!(
        "http_headers = {{ Authorization = {:?}, \"X-Mipo-Agent\" = \"codex\" }}",
        format!("Bearer {token}")
    ));
    if !has_startup_timeout {
        kept.push("startup_timeout_sec = 30".to_owned());
    }
    if !has_tool_timeout {
        kept.push("tool_timeout_sec = 180".to_owned());
    }
    kept.extend(extra_mipo_lines);
    kept.push(String::new());
    kept.join("\n")
}

fn default_json_entry(platform: &str, url: &str, token: &str) -> Value {
    let headers = json!({
        "Authorization": format!("Bearer {token}"),
        "X-Mipo-Agent": canonical_agent_header(platform),
    });
    match platform {
        "claude-code" => json!({"type": "http", "url": url, "headers": headers}),
        "opencode" => json!({"type": "remote", "url": url, "headers": headers, "enabled": true}),
        "windsurf" => json!({"serverUrl": url, "headers": headers}),
        _ => json!({"url": url, "headers": headers}),
    }
}

pub(super) fn json_config(platform: &str, before: &str, url: &str, token: &str) -> Result<String, HostError> {
    let mut settings = parse_json_lenient(before)?;
    let object = settings
        .as_object_mut()
        .ok_or_else(|| HostError::new("AGENT_CONFIG_INVALID", "Agent JSON must be an object"))?;
    let spec_opt = find_spec(platform);
    let key = spec_opt
        .as_ref()
        .and_then(|spec| spec.json_key.as_deref())
        .unwrap_or("mcpServers")
        .to_owned();
    let servers = object
        .entry(key)
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or_else(|| HostError::new("AGENT_CONFIG_INVALID", "Agent MCP settings are invalid"))?;
    servers.remove(NAME);
    servers.insert(NAME.to_owned(), default_json_entry(platform, url, token));
    serde_json::to_string_pretty(&settings)
        .map(|value| format!("{value}\n"))
        .map_err(Into::into)
}

pub(super) fn update_existing_json_config(
    platform: &str,
    before: &str,
    url: &str,
    token: &str,
) -> Result<Option<String>, HostError> {
    if before.trim().is_empty() {
        return Ok(None);
    }
    let mut settings = parse_json_lenient(before)?;
    let object = settings
        .as_object_mut()
        .ok_or_else(|| HostError::new("AGENT_CONFIG_INVALID", "Agent JSON must be an object"))?;
    let spec_opt = find_spec(platform);
    let default_top_key = spec_opt
        .as_ref()
        .and_then(|spec| spec.json_key.as_deref())
        .unwrap_or("mcpServers");
    let Some(matched_key) = find_json_mipo_key(object, default_top_key).map(str::to_owned) else {
        return Ok(None);
    };
    let Some(servers) = object.get_mut(&matched_key).and_then(Value::as_object_mut) else {
        return Ok(None);
    };
    let Some(existing_entry) = servers.get_mut(NAME) else {
        return Ok(None);
    };

    if let Some(entry_obj) = existing_entry.as_object_mut() {
        let mut use_zed_settings = false;
        if platform == "zed"
            && entry_obj.get("url").is_none()
            && entry_obj.get("headers").is_none()
            && entry_obj.get("settings").and_then(Value::as_object).is_some()
        {
            use_zed_settings = true;
        }
        let target_obj = if use_zed_settings {
            entry_obj
                .get_mut("settings")
                .and_then(Value::as_object_mut)
                .ok_or_else(|| {
                    HostError::new("AGENT_CONFIG_INVALID", "Agent MCP settings are invalid")
                })?
        } else {
            entry_obj
        };

        if target_obj.contains_key("httpUrl") {
            target_obj.insert("httpUrl".to_owned(), json!(url));
        } else if target_obj.contains_key("serverUrl") {
            target_obj.insert("serverUrl".to_owned(), json!(url));
        } else if target_obj.contains_key("url") {
            target_obj.insert("url".to_owned(), json!(url));
        } else {
            let url_key = match platform {
                "windsurf" => "serverUrl",
                _ => "url",
            };
            target_obj.insert(url_key.to_owned(), json!(url));
        }

        let headers_val = target_obj.entry("headers").or_insert_with(|| json!({}));
        if !headers_val.is_object() {
            *headers_val = json!({});
        }
        let headers = headers_val.as_object_mut().ok_or_else(|| {
            HostError::new("AGENT_CONFIG_INVALID", "Agent MCP headers are invalid")
        })?;
        headers.retain(|k, _| {
            !k.eq_ignore_ascii_case("authorization") && !k.eq_ignore_ascii_case("x-mipo-agent")
        });
        headers.insert(
            "Authorization".to_owned(),
            json!(format!("Bearer {token}")),
        );
        headers.insert(
            "X-Mipo-Agent".to_owned(),
            json!(canonical_agent_header(platform)),
        );
    } else {
        *existing_entry = default_json_entry(platform, url, token);
    }

    serde_json::to_string_pretty(&settings)
        .map(|value| Some(format!("{value}\n")))
        .map_err(Into::into)
}

pub(super) fn write_config_atomic(file: &Path, before: &str, after: &str) -> Result<Value, HostError> {
    let parent = file
        .parent()
        .ok_or_else(|| HostError::new("AGENT_CONFIG_INVALID", "Agent config path is invalid"))?;
    fs::create_dir_all(parent)
        .map_err(|error| HostError::new("AGENT_CONFIG_WRITE_FAILED", error.to_string()))?;
    let backup = if before.is_empty() {
        Value::Null
    } else {
        let backup_path = PathBuf::from(format!("{}.bak", file.display()));
        fs::copy(file, &backup_path)
            .map_err(|error| HostError::new("AGENT_CONFIG_WRITE_FAILED", error.to_string()))?;
        restrict_file(&backup_path);
        json!(backup_path.display().to_string())
    };
    let temporary = PathBuf::from(format!("{}.tmp", file.display()));
    fs::write(&temporary, after)
        .map_err(|error| HostError::new("AGENT_CONFIG_WRITE_FAILED", error.to_string()))?;
    restrict_file(&temporary);
    if let Err(first) = fs::rename(&temporary, file) {
        let _ = fs::remove_file(file);
        fs::rename(&temporary, file)
            .map_err(|_| HostError::new("AGENT_CONFIG_WRITE_FAILED", first.to_string()))?;
    }
    restrict_file(file);
    Ok(backup)
}

#[cfg(unix)]
fn restrict_file(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(metadata) = fs::metadata(path) {
        let mut permissions = metadata.permissions();
        permissions.set_mode(0o600);
        let _ = fs::set_permissions(path, permissions);
    }
}

#[cfg(not(unix))]
fn restrict_file(_path: &Path) {}

