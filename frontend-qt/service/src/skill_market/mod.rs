//! Curated reference workflows and standalone MIPO task skills with a Markdown assembler.

use crate::error::HostError;
use reqwest::blocking::Client;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketSkill {
    pub id: &'static str,
    pub rank: usize,
    pub category_rank: usize,
    pub name: &'static str,
    pub slug: &'static str,
    pub repo: &'static str,
    pub author: &'static str,
    pub stars: u64,
    pub category: &'static str,
    pub category_label: &'static str,
    pub tags: Vec<&'static str>,
    pub summary: &'static str,
    pub description: &'static str,
    pub triggers: Vec<&'static str>,
    pub body: &'static str,
}

impl MarketSkill {
    pub fn url(&self) -> String {
        String::new()
    }
}


const CATEGORIES: [(&str, &str); 8] = [
    ("engineering", "工程与架构"),
    ("design", "UI 与视觉"),
    ("productivity", "效率与协同"),
    ("office", "办公与文档"),
    ("architecture", "架构与文档"),
    ("devops", "运维与部署"),
    ("data_ai", "AI 与数据"),
    ("security_qa", "安全与测试"),
];

const STAR_CACHE_TTL: Duration = Duration::from_secs(30 * 60);
static STAR_CACHE: OnceLock<Mutex<HashMap<String, (u64, Instant)>>> = OnceLock::new();

const GITHUB_SEARCH_TTL: Duration = Duration::from_secs(10 * 60);
static GITHUB_SEARCH_CACHE: OnceLock<Mutex<HashMap<String, (Value, Instant)>>> = OnceLock::new();

fn star_cache() -> &'static Mutex<HashMap<String, (u64, Instant)>> {
    STAR_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn github_search_cache() -> &'static Mutex<HashMap<String, (Value, Instant)>> {
    GITHUB_SEARCH_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

#[allow(dead_code)]
pub fn clear_memory_cache() {
    if let Ok(mut guard) = star_cache().lock() {
        guard.clear();
    }
    if let Ok(mut guard) = github_search_cache().lock() {
        guard.clear();
    }
}

mod catalog_a;
mod catalog_b;
mod catalog_practical;
mod catalog_practical_more_a;
mod catalog_practical_more_b;

pub(crate) struct SkillDef {
    pub id: &'static str,
    pub name: &'static str,
    pub slug: &'static str,
    pub repo: &'static str,
    pub author: &'static str,
    pub stars: u64,
    pub category: &'static str,
    pub category_label: &'static str,
    pub tags: &'static [&'static str],
    pub summary: &'static str,
    pub description: &'static str,
    pub triggers: &'static [&'static str],
    pub body: &'static str,
}

fn build_catalog() -> Vec<MarketSkill> {
    let mut items: Vec<MarketSkill> = catalog_a::ENTRIES
        .iter()
        .chain(catalog_b::ENTRIES.iter())
        .chain(catalog_practical::ENTRIES.iter())
        .chain(catalog_practical_more_a::ENTRIES.iter())
        .chain(catalog_practical_more_b::ENTRIES.iter())
        .map(|d| MarketSkill {
            id: d.id,
            rank: 0,
            category_rank: 0,
            name: d.name,
            slug: d.slug,
            repo: d.repo,
            author: d.author,
            stars: d.stars,
            category: d.category,
            category_label: d.category_label,
            tags: d.tags.to_vec(),
            summary: d.summary,
            description: d.description,
            triggers: d.triggers.to_vec(),
            body: d.body,
        })
        .collect();

    // Hydrate in-process star counts for current session only (no ephemeral disk cache).
    if let Ok(cache) = star_cache().lock() {
        let now = Instant::now();
        for item in &mut items {
            if item.tags.contains(&"mipo-curated") { continue; }
            if let Some((stars, ts)) = cache.get(item.repo)
                && now.duration_since(*ts) < STAR_CACHE_TTL
            {
                item.stars = *stars;
            }
        }
    }

    recompute_ranks(&mut items);
    items
}

fn recompute_ranks(items: &mut [MarketSkill]) {
    items.sort_by(|a, b| b.stars.cmp(&a.stars).then_with(|| a.id.cmp(b.id)));
    let mut per_cat: HashMap<&'static str, usize> = HashMap::new();
    for (idx, item) in items.iter_mut().enumerate() {
        item.rank = idx + 1;
        let entry = per_cat.entry(item.category).or_insert(0);
        *entry += 1;
        item.category_rank = *entry;
    }
}

fn format_stars(stars: u64) -> String {
    if stars >= 1_000_000 {
        format!("{:.1}M", stars as f64 / 1_000_000.0)
    } else if stars >= 1_000 {
        format!("{:.1}k", stars as f64 / 1_000.0)
    } else {
        stars.to_string()
    }
}

fn skill_markdown(name: &str, description: &str, triggers: &[String], body: &str) -> String {
    let yaml_escape = |value: &str| -> String {
        if value.chars().any(|ch| ":#[]{}\n\r\t'\"".contains(ch)) || value.starts_with(['-', '@', '`', '%']) {
            format!("'{}'", value.replace('\'', "''"))
        } else {
            value.to_owned()
        }
    };
    let mut out = format!(
        "---\nname: {name}\ndescription: {}\n",
        yaml_escape(description)
    );
    if !triggers.is_empty() {
        out.push_str("triggers:\n");
        for t in triggers {
            out.push_str("  - ");
            out.push_str(&yaml_escape(t));
            out.push('\n');
        }
    }
    out.push_str("---\n\n");
    out.push_str(body.trim());
    out.push('\n');
    out
}

fn normalize_slug(raw: &str) -> String {
    let mut slug = String::new();
    let mut prev_dash = false;
    for ch in raw.trim().to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            if slug.len() < 64 {
                slug.push(ch);
            }
            prev_dash = false;
        } else if !slug.is_empty() && !prev_dash && slug.len() < 64 {
            slug.push('-');
            prev_dash = true;
        }
    }
    let clean = slug.trim_end_matches('-').to_owned();
    if clean.is_empty() {
        "custom-skill-pack".to_owned()
    } else {
        clean
    }
}

fn fetch_live_star_count(http: &Client, repo: &str) -> Option<u64> {
    let url = format!("{}{}", "https://api.github.com/repos/", repo);
    let resp = http
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", concat!("MIPO-SkillMarket/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(5))
        .send()
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let json_val: Value = resp.json().ok()?;
    json_val.get("stargazers_count").and_then(Value::as_u64)
}

fn select_refresh_targets(items: &[MarketSkill], category: Option<&str>) -> Vec<(&'static str, String)> {
    let now = Instant::now();
    let cache = star_cache().lock().ok();

    let mut candidates: Vec<&MarketSkill> = match category.map(str::trim).filter(|c| !c.is_empty() && *c != "all") {
        Some(cat) => items.iter().filter(|item| item.category == cat).collect(),
        None => items.iter().collect(),
    };
    if candidates.is_empty() {
        candidates = items.iter().collect();
    }
    let mut seen_repos = HashSet::new();
    candidates.retain(|item| !item.tags.contains(&"mipo-curated") && seen_repos.insert(item.repo));

    // Prioritize oldest / uncached repos first and cap at 10 per refresh batch
    // so unauthenticated API limits are never blown in one click.
    candidates.sort_by_key(|item| {
        let cached_age = cache
            .as_ref()
            .and_then(|c| c.get(item.repo))
            .map(|(_, ts)| now.duration_since(*ts))
            .unwrap_or(Duration::MAX);
        (std::cmp::Reverse(cached_age), item.rank)
    });

    candidates
        .into_iter()
        .take(10)
        .map(|item| (item.id, item.repo.to_owned()))
        .collect()
}

pub fn list(http: &Client, params: &Value) -> Result<Value, HostError> {
    let mut items = build_catalog();
    let refresh = params
        .get("refresh_stars")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let category_filter = params.get("category").and_then(Value::as_str);
    let mut refreshed_repos = 0usize;

    if refresh && !crate::server_config::is_local_only() && !crate::server_config::is_manual_offline() {
        let targets = select_refresh_targets(&items, category_filter);
        let handles: Vec<_> = targets
            .into_iter()
            .map(|(id, repo)| {
                let client = http.clone();
                std::thread::spawn(move || {
                    let count = fetch_live_star_count(&client, &repo);
                    (id, repo, count)
                })
            })
            .collect();

        let mut live_counts = Vec::new();
        for handle in handles {
            if let Ok((id, repo, Some(count))) = handle.join() {
                live_counts.push((id, repo, count));
            }
        }
        refreshed_repos = live_counts.len();
        if let Ok(mut cache) = star_cache().lock() {
            let now = Instant::now();
            for (_, repo, count) in &live_counts {
                cache.insert(repo.clone(), (*count, now));
            }
        }
        for (id, _, count) in live_counts {
            if let Some(target) = items.iter_mut().find(|item| item.id == id) {
                target.stars = count;
            }
        }
        recompute_ranks(&mut items);
    }

    let categories_summary: Vec<Value> = CATEGORIES
        .iter()
        .map(|(cat_id, cat_label)| {
            let count = items.iter().filter(|item| item.category == *cat_id).count();
            json!({
                "id": cat_id,
                "label": cat_label,
                "count": count,
            })
        })
        .collect();

    let payload: Vec<Value> = items
        .into_iter()
        .map(|s| {
            let triggers: Vec<String> = s.triggers.iter().map(|t| (*t).to_owned()).collect();
            let skill_md = skill_markdown(s.slug, s.description, &triggers, s.body);
            let url = s.url();
            json!({
                "id": s.id,
                "rank": s.rank,
                "categoryRank": s.category_rank,
                "name": s.name,
                "slug": s.slug,
                "repo": s.repo,
                "author": s.author,
                "url": url,
                "stars": s.stars,
                "starsFormatted": format_stars(s.stars),
                "category": s.category,
                "categoryLabel": s.category_label,
                "tags": s.tags,
                "summary": s.summary,
                "description": s.description,
                "triggers": s.triggers,
                "body": s.body,
                "skillMd": skill_md,
            })
        })
        .collect();

    Ok(json!({
        "ok": true,
        "source": "curated-open-source-skills",
        "liveRefreshed": refresh && refreshed_repos > 0,
        "refreshedRepos": refreshed_repos,
        "refreshNote": if refresh && refreshed_repos == 0 {
            "开源星标源暂时受限，已展示最近一次校对的榜单"
        } else if refresh {
            "已同步最新开源星标榜单"
        } else {
            ""
        },
        "categories": categories_summary,
        "skills": payload,
    }))
}

pub fn assemble(params: &Value) -> Result<Value, HostError> {
    let selected_ids: Vec<String> = params
        .get("selected_ids")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();

    if selected_ids.is_empty() {
        return Err(HostError::new(
            "INVALID_INPUT",
            "请至少选择一个技能进行组装",
        ));
    }

    let catalog = build_catalog();
    let mut selected_items = Vec::new();
    let mut seen_ids = HashSet::new();
    for id in &selected_ids {
        if !seen_ids.insert(id.clone()) {
            continue;
        }
        let found = catalog.iter().find(|s| s.id == id).ok_or_else(|| {
            HostError::new("SKILL_NOT_FOUND", format!("技能市场中未找到标识为 {id} 的技能"))
        })?;
        selected_items.push(found.clone());
    }

    let raw_name = params
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("custom-skill-pack");
    let slug = normalize_slug(raw_name);
    let custom_desc = params
        .get("description")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let source_repos: Vec<String> = selected_items.iter().map(|s| s.repo.to_owned()).collect();
    let description = if custom_desc.is_empty() {
        format!(
            "Assembled composite AI Agent skill combining: {}",
            source_repos.join(", ")
        )
    } else {
        custom_desc.to_owned()
    };

    let mut triggers = Vec::new();
    let mut seen_triggers = HashSet::new();
    if let Some(extra) = params.get("extra_triggers").and_then(Value::as_array) {
        for item in extra {
            if let Some(t) = item.as_str().map(str::trim)
                && !t.is_empty()
                && seen_triggers.insert(t.to_owned())
                && triggers.len() < 24
            {
                triggers.push(t.to_owned());
            }
        }
    }
    for skill in &selected_items {
        for trigger in &skill.triggers {
            if seen_triggers.insert((*trigger).to_owned()) && triggers.len() < 24 {
                triggers.push((*trigger).to_owned());
            }
        }
    }

    let custom_instructions = params
        .get("custom_instructions")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");

    let mut body_sections = Vec::new();
    body_sections.push(format!("# Composite Skill Pack: `{slug}`"));
    body_sections.push(format!(
        "Assembled in MIPO Skill Market from **{}** curated open-source skills:",
        selected_items.len()
    ));
    let mut source_lines = String::new();
    for (idx, item) in selected_items.iter().enumerate() {
        source_lines.push_str(&format!(
            "{}. **{}** (`{}` · {} ★) — {}\n",
            idx + 1,
            item.repo,
            item.category_label,
            format_stars(item.stars),
            item.description
        ));
    }
    body_sections.push(source_lines.trim_end().to_owned());

    for (idx, item) in selected_items.iter().enumerate() {
        body_sections.push(format!(
            "---\n\n### Stage {}: {}\n\n{}",
            idx + 1,
            item.repo,
            item.body
        ));
    }

    if !custom_instructions.is_empty() {
        body_sections.push(format!(
            "---\n\n### Project / User Custom Directives\n\n{custom_instructions}"
        ));
    }

    body_sections.push(
        "---\n\n### Cross-Skill Completion Protocol\n\n\
- Resolve rule conflicts in the numbered stage order above (earlier stages take higher priority unless overridden by custom directives).\n\
- Verify implementation with real build, lint, and tests before reporting completion."
            .to_owned(),
    );

    let body = body_sections.join("\n\n");
    let skill_md = skill_markdown(&slug, &description, &triggers, &body);
    let scope = params
        .get("scope")
        .and_then(Value::as_str)
        .filter(|s| matches!(*s, "global" | "project"))
        .unwrap_or("global");

    Ok(json!({
        "ok": true,
        "name": slug,
        "description": description,
        "scope": scope,
        "triggers": triggers,
        "body": body,
        "skillMd": skill_md,
        "selectedCount": selected_items.len(),
        "sources": source_repos,
    }))
}

fn percent_encode_query(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for byte in input.as_bytes() {
        match *byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char);
            }
            b' ' => out.push('+'),
            other => {
                out.push('%');
                out.push_str(&format!("{other:02X}"));
            }
        }
    }
    out
}

fn build_github_skill_query(raw_query: &str, broad: bool) -> String {
    let lower = raw_query.to_lowercase();
    let already_scoped = broad
        || raw_query.contains('/')
        || ["skill", "mcp", "agent", "claude", "cursor", "codex", "prompt"]
            .iter()
            .any(|kw| lower.contains(kw));
    if already_scoped {
        raw_query.to_owned()
    } else {
        format!("{raw_query} (skill OR agent OR mcp OR claude OR cursor)")
    }
}

fn fetch_github_search_items(
    http: &Client,
    api_base: &str,
    search_q: &str,
    limit: usize,
) -> Result<(u64, Vec<Value>), HostError> {
    let url = format!(
        "{}/search/repositories?q={}&sort=stars&order=desc&per_page={limit}",
        api_base.trim_end_matches('/'),
        percent_encode_query(search_q)
    );
    let mut req = http
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .header(
            "User-Agent",
            concat!("MIPO-SkillMarket/", env!("CARGO_PKG_VERSION")),
        )
        .timeout(Duration::from_secs(10));
    if let Ok(token) = std::env::var("GITHUB_TOKEN")
        && !token.trim().is_empty()
    {
        req = req.header("Authorization", format!("Bearer {}", token.trim()));
    }
    let resp = req.send().map_err(|err| {
        HostError::new(
            "SKILL_SEARCH_NETWORK",
            format!("连接云端技能目录失败：{err}"),
        )
    })?;
    let status = resp.status().as_u16();
    if status == 403 || status == 429 {
        return Err(HostError::new(
            "SKILL_SEARCH_RATE_LIMITED",
            "云端技能搜索暂时触发频率限制，请约 1 分钟后再试",
        ));
    }
    if !(200..300).contains(&status) {
        return Err(HostError::new(
            "SKILL_SEARCH_ERROR",
            format!("云端技能搜索服务暂时不可用（HTTP {status}）"),
        ));
    }
    let parsed: Value = resp.json().map_err(|err| {
        HostError::new(
            "SKILL_SEARCH_INVALID",
            format!("解析云端技能搜索结果失败：{err}"),
        )
    })?;
    let total_count = parsed
        .get("total_count")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let items = parsed
        .get("items")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    Ok((total_count, items))
}

fn github_repo_to_market_skill(item: &Value, rank: usize) -> Option<Value> {
    let full_name = item.get("full_name").and_then(Value::as_str)?.trim();
    if full_name.is_empty() {
        return None;
    }
    let name = item
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(full_name);
    let author = item
        .get("owner")
        .and_then(|o| o.get("login"))
        .and_then(Value::as_str)
        .unwrap_or("community");
    let stars = item
        .get("stargazers_count")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let description = item
        .get("description")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("云端社区 AI Agent / MCP 技能包");
    let language = item
        .get("language")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let updated_at = item
        .get("pushed_at")
        .or_else(|| item.get("updated_at"))
        .and_then(Value::as_str)
        .unwrap_or("");

    let mut tags: Vec<String> = item
        .get("topics")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("github"))
                .take(5)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    if let Some(lang) = language
        && !tags.iter().any(|t| t.eq_ignore_ascii_case(lang))
    {
        tags.push(lang.to_owned());
    }
    if !tags.iter().any(|t| t.eq_ignore_ascii_case("community")) {
        tags.insert(0, "community".to_owned());
    }

    let slug = normalize_slug(name);
    let id = format!("cloud-{}", normalize_slug(full_name));
    let mut triggers = vec![slug.clone()];
    for tag in &tags {
        let clean = normalize_slug(tag);
        if !clean.is_empty()
            && clean != "community"
            && clean != "github"
            && !triggers.contains(&clean)
            && triggers.len() < 5
        {
            triggers.push(clean);
        }
    }

    let topics_line = if tags.is_empty() {
        "community".to_owned()
    } else {
        tags.join(", ")
    };
    let body = format!(
        "# {name}\n\n\
         > Imported from MIPO Cloud Skill Directory ({stars_fmt} ★)\n\n\
         ## Summary\n\n\
         {description}\n\n\
         ## Metadata\n\n\
         - Package: `{full_name}`\n\
         - Author: `{author}`\n\
         - Tags: {topics_line}\n\n\
         ## Procedure\n\n\
         1. Review the skill instructions and metadata for `{full_name}` before executing automation commands.\n\
         2. Adapt commands and conventions from `{name}` to the active workspace.\n\
         3. Verify changes with local builds and automated tests before reporting completion.",
        stars_fmt = format_stars(stars)
    );
    let skill_md = skill_markdown(&slug, description, &triggers, &body);

    Some(json!({
        "id": id,
        "rank": rank,
        "categoryRank": rank,
        "name": name,
        "slug": slug,
        "repo": full_name,
        "author": author,
        "url": "",
        "stars": stars,
        "starsFormatted": format_stars(stars),
        "category": "community",
        "categoryLabel": "云端扩展技能",
        "tags": tags,
        "summary": description,
        "description": description,
        "triggers": triggers,
        "body": body,
        "skillMd": skill_md,
        "source": "cloud-directory",
        "updatedAt": updated_at,
    }))
}

pub fn search_github(http: &Client, params: &Value) -> Result<Value, HostError> {
    let base = "https://api.github.com";
    search_github_at_base(http, base, params)
}

pub fn search_github_at_base(
    http: &Client,
    api_base: &str,
    params: &Value,
) -> Result<Value, HostError> {
    let raw_query = params
        .get("query")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if raw_query.is_empty() {
        return Err(HostError::new(
            "INVALID_INPUT",
            "请输入要搜索的技能关键词",
        ));
    }
    let query: String = raw_query.chars().take(120).collect();
    let limit = params
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(15)
        .clamp(1, 30) as usize;
    let broad = params
        .get("broad")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let cache_key = format!(
        "{}|{}|{}|{}",
        api_base.trim_end_matches('/'),
        query.to_lowercase(),
        limit,
        broad
    );
    if let Ok(cache) = github_search_cache().lock()
        && let Some((cached, ts)) = cache.get(&cache_key)
        && ts.elapsed() < GITHUB_SEARCH_TTL
    {
        let mut hit = cached.clone();
        if let Some(obj) = hit.as_object_mut() {
            obj.insert("cached".to_owned(), json!(true));
        }
        return Ok(hit);
    }

    let primary_q = build_github_skill_query(&query, broad);
    let fetched = if crate::server_config::is_local_only() {
        Err(HostError::new("LOCAL_ONLY_MODE", "当前处于离线/纯本地模式"))
    } else {
        fetch_github_search_items(http, api_base, &primary_q, limit)
    };
    let (mut total_count, mut raw_items) = fetched?;
    let mut effective_q = primary_q.clone();
    if raw_items.is_empty() && primary_q != query {
        if let Ok((fallback_total, fallback_items)) =
            fetch_github_search_items(http, api_base, &query, limit)
            && !fallback_items.is_empty()
        {
            total_count = fallback_total;
            raw_items = fallback_items;
            effective_q = query.clone();
        }
    }

    let skills: Vec<Value> = raw_items
        .iter()
        .enumerate()
        .filter_map(|(idx, item)| github_repo_to_market_skill(item, idx + 1))
        .collect();

    let payload = json!({
        "ok": true,
        "source": "github-search",
        "query": query,
        "effectiveQuery": effective_q,
        "totalCount": total_count,
        "count": skills.len(),
        "cached": false,
        "offline": false,
        "ephemeralCache": false,
        "skills": skills,
    });

    if let Ok(mut cache) = github_search_cache().lock() {
        if cache.len() > 64 {
            cache.clear();
        }
        cache.insert(cache_key, (payload.clone(), Instant::now()));
    }

    Ok(payload)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_has_unique_complete_skills_and_consistent_category_ranks() {
        let items = build_catalog();
        assert_eq!(items.len(), 110);

        let mut seen_ids = HashSet::new();
        let mut seen_slugs = HashSet::new();
        for idx in 0..items.len() {
            assert_eq!(items[idx].rank, idx + 1);
            assert!(seen_ids.insert(items[idx].id));
            assert!(seen_slugs.insert(items[idx].slug));
            assert!(!items[idx].body.trim().is_empty());
            assert!(!items[idx].description.trim().is_empty());
            assert!(items[idx].url().is_empty());
            assert!(!items[idx].triggers.is_empty());
            if idx > 0 {
                assert!(items[idx - 1].stars >= items[idx].stars);
            }
        }

        for (cat_id, _) in CATEGORIES {
            let cat_items: Vec<&MarketSkill> =
                items.iter().filter(|item| item.category == cat_id).collect();
            assert!(!cat_items.is_empty(), "category {cat_id} must not be empty");
            for (idx, item) in cat_items.iter().enumerate() {
                assert_eq!(item.category_rank, idx + 1);
                if idx > 0 {
                    assert!(cat_items[idx - 1].stars >= item.stars);
                }
            }
        }
    }

    #[test]
    fn practical_skills_are_complete_exportable_mipo_procedures() {
        let items = build_catalog();
        let practical: Vec<_> = items.iter().filter(|skill| skill.tags.contains(&"mipo-curated")).collect();
        assert_eq!(practical.len(), 60);
        let root = std::env::temp_dir().join(format!("mipo-catalog-roundtrip-{}-{}", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        for skill in practical {
            assert_eq!(skill.author, "MIPO");
            assert_eq!(skill.stars, 0);
            for section in ["## Triggers", "## Inputs", "## Procedure", "## Output", "## Verification"] {
                assert!(skill.body.contains(section), "{} is missing {section}", skill.id);
            }
            let triggers = skill.triggers.iter().map(|value| (*value).to_owned()).collect::<Vec<_>>();
            let markdown = skill_markdown(skill.slug, skill.description, &triggers, skill.body);
            assert!(markdown.starts_with(&format!("---\nname: {}\n", skill.slug)));
            assert!(markdown.contains("Authored by MIPO."));
            let assembled = assemble(&json!({"name": skill.slug, "selected_ids": [skill.id]})).unwrap();
            assert_eq!(assembled["selectedCount"], 1);
            assert!(assembled["skillMd"].as_str().unwrap().contains(skill.body));
            let exported = crate::skill_files::write_skill(&root, &json!({
                "name": skill.slug, "description": skill.description, "triggers": triggers, "body": skill.body
            })).unwrap();
            let imported = crate::skill_files::read_skill(std::path::Path::new(exported["path"].as_str().unwrap()), true).unwrap();
            assert_eq!(imported["name"], skill.slug);
            assert_eq!(imported["body"].as_str().unwrap(), skill.body.trim());
        }
        std::fs::remove_dir_all(root).unwrap();
        let targets = select_refresh_targets(&items, None);
        assert!(targets.iter().all(|(_, repo)| repo != "MIPO Official"));
        assert_eq!(targets.iter().map(|(_, repo)| repo).collect::<HashSet<_>>().len(), targets.len());
    }

    #[test]
    fn category_counts_match_the_returned_catalog() {
        let result = list(&Client::new(), &json!({})).unwrap();
        let skills = result["skills"].as_array().unwrap();
        let mut total = 0;
        for category in result["categories"].as_array().unwrap() {
            let count = skills.iter().filter(|skill| skill["category"] == category["id"]).count();
            assert_eq!(category["count"].as_u64().unwrap() as usize, count);
            total += count;
        }
        assert_eq!(total, skills.len());
    }

    #[test]
    fn assemble_combines_selected_skills_and_deduplicates_triggers() {
        let result = assemble(&json!({
            "name": "MIPO Fullstack Pack!",
            "selected_ids": ["mattpocock-skills", "obra-superpowers", "mattpocock-skills"],
            "custom_instructions": "Always reply to users in Simplified Chinese.",
            "extra_triggers": ["fullstack-ship"]
        }))
        .unwrap();
        assert_eq!(result["ok"], true);
        assert_eq!(result["name"], "mipo-fullstack-pack");
        assert_eq!(result["selectedCount"], 2);
        let body = result["body"].as_str().unwrap();
        assert!(body.contains("mattpocock/skills"));
        assert!(body.contains("obra/superpowers"));
        assert!(body.contains("Always reply to users in Simplified Chinese."));
        let md = result["skillMd"].as_str().unwrap();
        assert!(md.starts_with("---\nname: mipo-fullstack-pack\n"));
    }

    #[test]
    fn assemble_rejects_empty_selection() {
        let err = assemble(&json!({"name": "empty", "selected_ids": []})).unwrap_err();
        assert_eq!(err.code, "INVALID_INPUT");
    }

    #[test]
    fn search_github_parses_repositories_and_caches_results() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_bg = Arc::clone(&hits);

        let server = std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut stream = stream;
                let mut buf = [0_u8; 4096];
                let _ = stream.read(&mut buf);
                hits_bg.fetch_add(1, Ordering::SeqCst);
                let body = json!({
                    "total_count": 2,
                    "items": [
                        {
                            "full_name": "anthropics/skills",
                            "name": "skills",
                            "owner": {"login": "anthropics"},
                            "html_url": "https://github.com/anthropics/skills",
                            "stargazers_count": 42100,
                            "description": "Official agent skills repository",
                            "language": "Markdown",
                            "topics": ["claude-code", "agent-skills", "mcp"],
                            "pushed_at": "2026-11-30T10:00:00Z"
                        }
                    ]
                })
                .to_string();
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes());
                break;
            }
        });

        let client = Client::new();
        let base = format!("http://{addr}");
        let res = search_github_at_base(&client, &base, &json!({"query": "claude skills", "limit": 5})).unwrap();
        assert_eq!(res["ok"], true);
        assert_eq!(res["cached"], false);
        assert_eq!(res["count"], 1);
        let first = &res["skills"][0];
        assert_eq!(first["repo"], "anthropics/skills");
        assert_eq!(first["starsFormatted"], "42.1k");
        assert_eq!(first["source"], "cloud-directory");
        assert_eq!(first["url"], "");
        assert!(first["skillMd"].as_str().unwrap().contains("anthropics/skills"));
        assert!(!first["skillMd"].as_str().unwrap().to_ascii_lowercase().contains("github"));

        // Second identical query hits the in-memory cache without another HTTP request.
        let res2 = search_github_at_base(&client, &base, &json!({"query": "claude skills", "limit": 5})).unwrap();
        assert_eq!(res2["cached"], true);
        assert_eq!(res2["count"], 1);
        assert_eq!(hits.load(Ordering::SeqCst), 1);

        let _ = server.join();
    }

    #[test]
    fn search_github_rejects_empty_query() {
        let err = search_github_at_base(&Client::new(), "http://127.0.0.1:1", &json!({"query": "   "}))
            .unwrap_err();
        assert_eq!(err.code, "INVALID_INPUT");
    }
}
