//! Multi-forge API client supporting GitHub, Codeberg, Forgejo/Gitea, and Gitee releases.
//! Automatically filters out source-only repositories that ship no installable release binaries.

use crate::matcher::{
    ReleaseAssetInfo, is_checksum_manifest, is_installable_binary_asset, parse_sha256_manifest_text,
    rank_assets,
};
use crate::state::{ForgeEndpoint, StorePaths, save_json_atomic};
use mipo_sidecar_rpc::{now_ms, proxy_detect};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::time::Duration;

const RELEASE_CACHE_TTL_MS: i64 = 15 * 60 * 1000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedRepoTarget {
    pub forge: String,
    pub forge_base_url: String,
    pub repo_slug: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CachedReleaseEntry {
    fetched_at_ms: i64,
    releases: Vec<ReleaseInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoSearchItem {
    pub forge: String,
    pub forge_base_url: String,
    pub repo_slug: String,
    pub name: String,
    pub description: String,
    pub stars: u64,
    pub language: String,
    pub html_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseInfo {
    pub tag_name: String,
    pub name: String,
    pub published_at: String,
    pub prerelease: bool,
    pub body: String,
    pub html_url: String,
    pub assets: Vec<ReleaseAssetInfo>,
}

fn build_http_client(use_proxy: bool) -> Result<reqwest::blocking::Client, String> {
    let mut b = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent("MIPO-OpenStore/1.0");
    if use_proxy {
        let st = proxy_detect::detect_local_proxy_status("127.0.0.1", 7897);
        if let Some(proxy_url) = st.get("httpProxy").and_then(Value::as_str)
            && !proxy_url.is_empty()
            && let Ok(p) = reqwest::Proxy::all(proxy_url)
        {
            b = b.proxy(p);
        }
    }
    b.build().map_err(|e| e.to_string())
}

fn apply_forge_auth(
    mut req: reqwest::blocking::RequestBuilder,
    forge_kind: &str,
    api_token: &str,
) -> reqwest::blocking::RequestBuilder {
    let tok = api_token.trim();
    if tok.is_empty() {
        return req;
    }
    match forge_kind {
        "gitee" => req = req.query(&[("access_token", tok)]),
        _ => req = req.header("Authorization", format!("Bearer {tok}")),
    }
    req
}

pub fn search_repositories(
    endpoint: &ForgeEndpoint,
    query: &str,
    use_proxy: bool,
) -> Result<Vec<RepoSearchItem>, String> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    let client = build_http_client(use_proxy)?;
    let base = endpoint.base_url.trim().trim_end_matches('/');

    let url = match endpoint.kind.as_str() {
        "github" => format!(
            "{base}/search/repositories?q={}&sort=stars&order=desc&per_page=20",
            urlencoding(q)
        ),
        "codeberg" | "gitea" | "forgejo" => {
            format!("{base}/repos/search?q={}&limit=20", urlencoding(q))
        }
        "gitee" => format!(
            "{base}/search/repositories?q={}&order=desc&per_page=20",
            urlencoding(q)
        ),
        _ => return Err(format!("Unsupported forge kind: {}", endpoint.kind)),
    };

    let resp = apply_forge_auth(client.get(&url), &endpoint.kind, &endpoint.api_token)
        .send()
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("Forge search HTTP {}", resp.status()));
    }
    let json_val: Value = resp.json().map_err(|e| e.to_string())?;
    Ok(parse_search_response(endpoint, &json_val))
}

pub fn parse_search_response(endpoint: &ForgeEndpoint, body: &Value) -> Vec<RepoSearchItem> {
    let arr = body
        .get("items")
        .and_then(Value::as_array)
        .or_else(|| body.get("data").and_then(Value::as_array))
        .or_else(|| body.as_array());

    let Some(items) = arr else {
        return Vec::new();
    };

    items
        .iter()
        .filter_map(|item| {
            let slug = item
                .get("full_name")
                .or_else(|| item.get("human_name"))
                .and_then(Value::as_str)?
                .trim()
                .to_string();
            let name = item
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or(&slug)
                .to_string();
            let description = item
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let stars = item
                .get("stargazers_count")
                .or_else(|| item.get("stars_count"))
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let language = item
                .get("language")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let html_url = item
                .get("html_url")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            Some(RepoSearchItem {
                forge: endpoint.kind.clone(),
                forge_base_url: endpoint.base_url.clone(),
                repo_slug: slug,
                name,
                description,
                stars,
                language,
                html_url,
            })
        })
        .collect()
}

pub fn parse_repo_input(input: &str, known_forges: &[ForgeEndpoint]) -> Result<ParsedRepoTarget, String> {
    let raw = input.trim().trim_end_matches(".git").trim_end_matches('/');
    if raw.is_empty() {
        return Err("Repository URL or owner/repo is required".into());
    }
    if raw.starts_with("https://") || raw.starts_with("http://") {
        let without_scheme = raw
            .strip_prefix("https://")
            .or_else(|| raw.strip_prefix("http://"))
            .unwrap_or(raw);
        let scheme = if raw.starts_with("http://") { "http" } else { "https" };
        let Some((host, rest)) = without_scheme.split_once('/') else {
            return Err(format!("Missing owner/repo path in URL `{raw}`"));
        };
        let mut segs = rest.split('/').filter(|s| !s.is_empty());
        let (Some(owner), Some(repo)) = (segs.next(), segs.next()) else {
            return Err(format!("Invalid repository path `{rest}`"));
        };
        let slug = validate_repo_slug(&format!("{owner}/{repo}"))?;
        let lower_host = host.to_ascii_lowercase();
        if lower_host == "github.com" {
            return Ok(ParsedRepoTarget {
                forge: "github".into(),
                forge_base_url: "https://api.github.com".into(),
                repo_slug: slug,
            });
        }
        if lower_host == "codeberg.org" {
            return Ok(ParsedRepoTarget {
                forge: "codeberg".into(),
                forge_base_url: "https://codeberg.org/api/v1".into(),
                repo_slug: slug,
            });
        }
        if lower_host == "gitee.com" {
            return Ok(ParsedRepoTarget {
                forge: "gitee".into(),
                forge_base_url: "https://gitee.com/api/v5".into(),
                repo_slug: slug,
            });
        }
        if let Some(matched) = known_forges.iter().find(|f| f.base_url.to_ascii_lowercase().contains(&lower_host)) {
            return Ok(ParsedRepoTarget {
                forge: matched.kind.clone(),
                forge_base_url: matched.base_url.clone(),
                repo_slug: slug,
            });
        }
        return Ok(ParsedRepoTarget {
            forge: "forgejo".into(),
            forge_base_url: format!("{scheme}://{host}/api/v1"),
            repo_slug: slug,
        });
    }
    let slug = validate_repo_slug(raw)?;
    Ok(ParsedRepoTarget {
        forge: "github".into(),
        forge_base_url: "https://api.github.com".into(),
        repo_slug: slug,
    })
}

fn cache_key(
    forge_kind: &str,
    base_url: &str,
    repo_slug: &str,
    target_platform: &str,
    include_prereleases: bool,
) -> String {
    format!(
        "{}|{}|{}|{}|{}",
        forge_kind.to_ascii_lowercase(),
        base_url.trim().trim_end_matches('/'),
        repo_slug.to_ascii_lowercase(),
        target_platform,
        include_prereleases
    )
}

fn load_release_cache(paths: &StorePaths) -> BTreeMap<String, CachedReleaseEntry> {
    let Ok(raw) = fs::read_to_string(&paths.cache_file) else {
        return BTreeMap::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn fetch_releases_cached(
    paths: Option<&StorePaths>,
    forge_kind: &str,
    base_url: &str,
    repo_slug: &str,
    target_platform: &str,
    include_prereleases: bool,
    use_proxy: bool,
    api_token: &str,
    force_refresh: bool,
) -> Result<(Vec<ReleaseInfo>, bool), String> {
    let clean_slug = validate_repo_slug(repo_slug)?;
    let key = cache_key(forge_kind, base_url, &clean_slug, target_platform, include_prereleases);
    let now = now_ms();

    if !force_refresh
        && let Some(p) = paths
    {
        let cache = load_release_cache(p);
        if let Some(entry) = cache.get(&key)
            && now - entry.fetched_at_ms <= RELEASE_CACHE_TTL_MS
        {
            return Ok((entry.releases.clone(), true));
        }
    }

    let releases = fetch_releases_live(
        forge_kind,
        base_url,
        &clean_slug,
        target_platform,
        include_prereleases,
        use_proxy,
        api_token,
    )?;

    if let Some(p) = paths {
        let mut cache = load_release_cache(p);
        cache.retain(|_, v| now - v.fetched_at_ms <= RELEASE_CACHE_TTL_MS * 4);
        cache.insert(
            key,
            CachedReleaseEntry {
                fetched_at_ms: now,
                releases: releases.clone(),
            },
        );
        let _ = save_json_atomic(&p.cache_file, &cache);
    }

    Ok((releases, false))
}

pub fn fetch_releases_live(
    forge_kind: &str,
    base_url: &str,
    repo_slug: &str,
    target_platform: &str,
    include_prereleases: bool,
    use_proxy: bool,
    api_token: &str,
) -> Result<Vec<ReleaseInfo>, String> {
    let clean_slug = validate_repo_slug(repo_slug)?;
    let base = base_url.trim().trim_end_matches('/');
    let url = match forge_kind {
        "github" | "codeberg" | "gitea" | "forgejo" | "gitee" => {
            format!("{base}/repos/{clean_slug}/releases?per_page=15")
        }
        _ => return Err(format!("Unsupported forge kind: {forge_kind}")),
    };

    let client = build_http_client(use_proxy)?;
    let resp = apply_forge_auth(client.get(&url), forge_kind, api_token)
        .send()
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("Releases fetch HTTP {}", resp.status()));
    }
    let body: Value = resp.json().map_err(|e| e.to_string())?;
    let mut parsed = parse_releases_json(&body, target_platform, include_prereleases);

    // Best-effort fetch SHA256SUMS manifest on latest release if present
    if let Some(first_arr) = body.as_array()
        && let Some(first_rel) = first_arr.first()
        && let Some(raw_assets) = first_rel.get("assets").and_then(Value::as_array)
        && let Some(sum_asset) = raw_assets.iter().find(|a| {
            a.get("name")
                .and_then(Value::as_str)
                .is_some_and(is_checksum_manifest)
        })
        && let Some(sum_url) = sum_asset
            .get("browser_download_url")
            .and_then(Value::as_str)
        && let Ok(sum_resp) = client.get(sum_url).send()
        && sum_resp.status().is_success()
        && let Ok(sum_txt) = sum_resp.text()
    {
        let map = parse_sha256_manifest_text(&sum_txt);
        if let Some(latest) = parsed.first_mut() {
            for asset in &mut latest.assets {
                if let Some(sha) = map.get(&asset.name) {
                    asset.expected_sha256 = sha.clone();
                }
            }
        }
    }

    Ok(parsed)
}

pub fn parse_releases_json(
    body: &Value,
    target_platform: &str,
    include_prereleases: bool,
) -> Vec<ReleaseInfo> {
    let Some(arr) = body.as_array() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for rel in arr {
        let draft = rel.get("draft").and_then(Value::as_bool).unwrap_or(false);
        let pre = rel.get("prerelease").and_then(Value::as_bool).unwrap_or(false);
        if draft || (pre && !include_prereleases) {
            continue;
        }
        let raw_assets = rel
            .get("assets")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let assets: Vec<ReleaseAssetInfo> = raw_assets
            .iter()
            .filter_map(|a| {
                let name = a.get("name").and_then(Value::as_str)?.trim().to_string();
                if !is_installable_binary_asset(&name) {
                    return None;
                }
                let download_url = a
                    .get("browser_download_url")
                    .or_else(|| a.get("url"))
                    .and_then(Value::as_str)?
                    .trim()
                    .to_string();
                let size_bytes = a.get("size").and_then(Value::as_u64).unwrap_or(0);
                Some(ReleaseAssetInfo {
                    name,
                    download_url,
                    size_bytes,
                    expected_sha256: String::new(),
                    detected_platform: String::new(),
                    match_score: 0,
                    is_recommended: false,
                })
            })
            .collect();

        // Smart discovery: drop source-only releases with zero binary installers
        if assets.is_empty() {
            continue;
        }

        let tag_name = rel
            .get("tag_name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let name = rel
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or(&tag_name)
            .to_string();
        let published_at = rel
            .get("published_at")
            .or_else(|| rel.get("created_at"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let body_md = rel
            .get("body")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let html_url = rel
            .get("html_url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();

        out.push(ReleaseInfo {
            tag_name,
            name,
            published_at,
            prerelease: pre,
            body: body_md,
            html_url,
            assets: rank_assets(assets, target_platform),
        });
    }
    out
}

pub fn validate_repo_slug(raw: &str) -> Result<String, String> {
    let clean = raw
        .trim()
        .trim_start_matches("https://github.com/")
        .trim_start_matches("https://codeberg.org/")
        .trim_start_matches("https://gitee.com/")
        .trim_matches('/')
        .to_string();
    let parts: Vec<&str> = clean.split('/').collect();
    if parts.len() != 2
        || parts[0].is_empty()
        || parts[1].is_empty()
        || !parts
            .iter()
            .all(|p| p.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')))
    {
        return Err(format!("Invalid repository slug `{raw}` (expected owner/repo)"));
    }
    Ok(clean)
}

fn urlencoding(input: &str) -> String {
    let mut out = String::new();
    for b in input.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char)
            }
            b' ' => out.push_str("%20"),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_out_source_only_releases_and_parses_multi_forge_search() {
        let ep = ForgeEndpoint {
            id: "codeberg".into(),
            name: "Codeberg".into(),
            kind: "codeberg".into(),
            base_url: "https://codeberg.org/api/v1".into(),
            enabled: true,
            api_token: String::new(),
        };
        let search_json = serde_json::json!({
            "data": [
                { "full_name": "org/app", "name": "app", "description": "demo", "stars_count": 42, "language": "Rust" }
            ]
        });
        let list = parse_search_response(&ep, &search_json);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].stars, 42);

        let releases_json = serde_json::json!([
            {
                "tag_name": "v1.0.0-src",
                "draft": false,
                "prerelease": false,
                "assets": [
                    { "name": "app.sha256", "browser_download_url": "https://x/a.sha256", "size": 64 }
                ]
            },
            {
                "tag_name": "v1.1.0",
                "draft": false,
                "prerelease": false,
                "assets": [
                    { "name": "app-mac-arm64.dmg", "browser_download_url": "https://x/app.dmg", "size": 1024 }
                ]
            }
        ]);
        let rels = parse_releases_json(&releases_json, "macos-arm64", false);
        assert_eq!(rels.len(), 1);
        assert_eq!(rels[0].tag_name, "v1.1.0");
    }

    #[test]
    fn repo_slug_validator_rejects_traversal() {
        assert_eq!(validate_repo_slug("https://github.com/owner/repo/").unwrap(), "owner/repo");
        assert!(validate_repo_slug("../etc/passwd").is_err());

        let defaults = crate::state::default_forges();
        let cb = parse_repo_input("https://codeberg.org/Freeyourgadget/Gadgetbridge", &defaults).unwrap();
        assert_eq!(cb.forge, "codeberg");
        assert_eq!(cb.repo_slug, "Freeyourgadget/Gadgetbridge");

        let custom = parse_repo_input("https://git.example.org/team/tool", &defaults).unwrap();
        assert_eq!(custom.forge, "forgejo");
        assert_eq!(custom.forge_base_url, "https://git.example.org/api/v1");
        assert_eq!(custom.repo_slug, "team/tool");

        // Fresh 15-min release cache hit test without hitting network
        let tmp = tempfile::tempdir().unwrap();
        let sp = StorePaths::from_root(tmp.path().to_path_buf());
        let mut cache_map = BTreeMap::new();
        cache_map.insert(
            cache_key("github", "https://api.github.com", "org/cached", "macos-arm64", false),
            CachedReleaseEntry {
                fetched_at_ms: now_ms(),
                releases: vec![ReleaseInfo {
                    tag_name: "v9.9.9".into(),
                    name: "v9.9.9".into(),
                    published_at: String::new(),
                    prerelease: false,
                    body: String::new(),
                    html_url: String::new(),
                    assets: Vec::new(),
                }],
            },
        );
        save_json_atomic(&sp.cache_file, &cache_map).unwrap();
        let (cached, hit) = fetch_releases_cached(
            Some(&sp),
            "github",
            "https://api.github.com",
            "org/cached",
            "macos-arm64",
            false,
            false,
            "",
            false,
        )
        .unwrap();
        assert!(hit);
        assert_eq!(cached[0].tag_name, "v9.9.9");
    }
}
