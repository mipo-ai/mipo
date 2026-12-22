//! User-configured subscription, TVBox VOD/multi-route, TXT `#genre#`, and local folder parsers.

use crate::state::MediaItem;
use mipo_sidecar_rpc::proxy_detect;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VodEpisode {
    pub name: String,
    pub url: String,
    pub group: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VodEntry {
    pub vod_id: String,
    pub title: String,
    pub cover_url: String,
    pub remarks: String,
    pub year: String,
    pub area: String,
    pub category: String,
    pub summary: String,
    pub episodes: Vec<VodEpisode>,
}

fn stable_item_id(source_id: &str, key: &str) -> String {
    let mut h = Sha256::new();
    h.update(source_id.as_bytes());
    h.update(b":");
    h.update(key.as_bytes());
    format!("{:x}", h.finalize())[..16].to_string()
}

pub fn validate_subscription_url(raw: &str) -> Result<String, String> {
    let t = raw.trim();
    if t.starts_with("https://") || t.starts_with("http://") {
        Ok(t.to_string())
    } else {
        Err("Subscription URL must start with http:// or https://".into())
    }
}

pub fn fetch_remote_text(url: &str) -> Result<String, String> {
    let is_loopback = url.starts_with("http://127.0.0.1")
        || url.starts_with("http://localhost")
        || url.starts_with("http://[::1]");
    let mut b = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 MIPO-StreamTV/1.0");
    if is_loopback {
        b = b.no_proxy();
    } else {
        let st = proxy_detect::detect_local_proxy_status("127.0.0.1", 7897);
        if let Some(proxy_url) = st.get("httpProxy").and_then(Value::as_str)
            && !proxy_url.is_empty()
            && let Ok(p) = reqwest::Proxy::all(proxy_url)
        {
            b = b.proxy(p);
        }
    }
    let client = b.build().map_err(|e| e.to_string())?;
    let resp = client.get(url).send().map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }
    resp.text().map_err(|e| e.to_string())
}

fn push_or_merge_channel(
    items: &mut Vec<MediaItem>,
    index_by_key: &mut HashMap<(String, String), usize>,
    source_id: &str,
    title: String,
    group: String,
    stream_url: String,
    logo_url: String,
) {
    let key = (group.clone(), title.clone());
    if let Some(&idx) = index_by_key.get(&key) {
        if !items[idx].alt_urls.contains(&stream_url) {
            items[idx].alt_urls.push(stream_url);
        }
        return;
    }
    let item = MediaItem {
        id: stable_item_id(source_id, &format!("{group}:{title}:{stream_url}")),
        source_id: source_id.to_string(),
        title,
        group,
        kind: "live".into(),
        stream_url: stream_url.clone(),
        logo_url,
        route_key: String::new(),
        alt_urls: vec![stream_url],
    };
    index_by_key.insert(key, items.len());
    items.push(item);
}

pub fn parse_playlist_auto(source_id: &str, raw: &str) -> Vec<MediaItem> {
    let trimmed = raw.trim_start_matches('\u{feff}').trim_start();
    if trimmed.contains("#EXTINF") || trimmed.starts_with("#EXTM3U") {
        parse_m3u_playlist(source_id, raw)
    } else {
        let txt_items = parse_txt_playlist(source_id, raw);
        if !txt_items.is_empty() {
            txt_items
        } else {
            parse_m3u_playlist(source_id, raw)
        }
    }
}

pub fn parse_m3u_playlist(source_id: &str, raw: &str) -> Vec<MediaItem> {
    let mut items = Vec::new();
    let mut index_by_key = HashMap::new();
    let mut pending_title = String::new();
    let mut pending_group = String::from("Default");
    let mut pending_logo = String::new();

    for line in raw.lines() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        if t.starts_with("#EXTINF:") {
            pending_group = extract_attr(t, "group-title").unwrap_or_else(|| "Default".into());
            pending_logo = extract_attr(t, "tvg-logo").unwrap_or_default();
            pending_title = t
                .rsplit(',')
                .next()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .or_else(|| extract_attr(t, "tvg-name"))
                .unwrap_or_else(|| "Channel".into());
        } else if t.starts_with('#') {
            continue;
        } else if t.starts_with("http://") || t.starts_with("https://") {
            let title = if pending_title.is_empty() {
                t.rsplit('/').next().unwrap_or(t).to_string()
            } else {
                std::mem::take(&mut pending_title)
            };
            push_or_merge_channel(
                &mut items,
                &mut index_by_key,
                source_id,
                title,
                pending_group.clone(),
                t.to_string(),
                std::mem::take(&mut pending_logo),
            );
        }
    }
    items
}

/// Parses standard IPTV TXT format (`GroupName,#genre#` followed by `Channel,url1#url2`).
pub fn parse_txt_playlist(source_id: &str, raw: &str) -> Vec<MediaItem> {
    let mut items = Vec::new();
    let mut index_by_key = HashMap::new();
    let mut current_group = String::from("Default");

    for line in raw.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if let Some((left, right)) = t.split_once(',') {
            let r_trim = right.trim();
            if r_trim.eq_ignore_ascii_case("#genre#") {
                let g = left.trim();
                if !g.is_empty() {
                    current_group = g.to_string();
                }
                continue;
            }
            let title = left.trim().to_string();
            if title.is_empty() {
                continue;
            }
            for cand in r_trim.split('#') {
                let u = cand.split('$').next().unwrap_or(cand).trim();
                if u.starts_with("http://") || u.starts_with("https://") {
                    push_or_merge_channel(
                        &mut items,
                        &mut index_by_key,
                        source_id,
                        title.clone(),
                        current_group.clone(),
                        u.to_string(),
                        String::new(),
                    );
                }
            }
        }
    }
    items
}

fn extract_attr(line: &str, attr: &str) -> Option<String> {
    let pat = format!("{attr}=\"");
    let start = line.find(&pat)? + pat.len();
    let end = line[start..].find('"')?;
    Some(line[start..start + end].trim().to_string())
}

pub fn parse_tvbox_json(source_id: &str, raw: &str) -> Result<Vec<MediaItem>, String> {
    parse_tvbox_json_with_options(source_id, raw, false)
}

pub fn parse_tvbox_json_with_fetch(source_id: &str, raw: &str) -> Result<Vec<MediaItem>, String> {
    parse_tvbox_json_with_options(source_id, raw, true)
}

fn parse_tvbox_json_with_options(
    source_id: &str,
    raw: &str,
    fetch_sub_lives: bool,
) -> Result<Vec<MediaItem>, String> {
    let val: Value = serde_json::from_str(raw).map_err(|e| format!("Invalid JSON: {e}"))?;
    let mut items = Vec::new();
    let mut index_by_key = HashMap::new();

    // Multi-route store (`urls`)
    if let Some(urls) = val.get("urls").and_then(Value::as_array) {
        for u in urls {
            let name = u.get("name").and_then(Value::as_str).unwrap_or("Route");
            if let Some(url) = u.get("url").and_then(Value::as_str) {
                items.push(MediaItem {
                    id: stable_item_id(source_id, &format!("route:{url}")),
                    source_id: source_id.to_string(),
                    title: name.to_string(),
                    group: "TVBox Routes".into(),
                    kind: "tvbox_route".into(),
                    stream_url: url.to_string(),
                    logo_url: String::new(),
                    route_key: name.to_string(),
                    alt_urls: vec![url.to_string()],
                });
            }
        }
    }

    // Live channels array (`lives`)
    if let Some(lives) = val.get("lives").and_then(Value::as_array) {
        for l in lives {
            if let Some(url) = l.get("url").and_then(Value::as_str) {
                let name = l.get("name").and_then(Value::as_str).unwrap_or("Live Source");
                let mut expanded = false;
                if fetch_sub_lives
                    && (url.starts_with("http://") || url.starts_with("https://"))
                    && let Ok(sub_raw) = fetch_remote_text(url)
                {
                    let sub_items = parse_playlist_auto(source_id, &sub_raw);
                    if !sub_items.is_empty() {
                        items.extend(sub_items);
                        expanded = true;
                    }
                }
                if !expanded {
                    items.push(MediaItem {
                        id: stable_item_id(source_id, url),
                        source_id: source_id.to_string(),
                        title: name.to_string(),
                        group: "Live Playlists".into(),
                        kind: "live".into(),
                        stream_url: url.to_string(),
                        logo_url: String::new(),
                        route_key: String::new(),
                        alt_urls: vec![url.to_string()],
                    });
                }
            }
            if let Some(channels) = l.get("channels").and_then(Value::as_array) {
                for ch in channels {
                    let group = ch.get("group").and_then(Value::as_str).unwrap_or("Live");
                    let name = ch.get("name").and_then(Value::as_str).unwrap_or("Channel");
                    if let Some(urls) = ch.get("urls").and_then(Value::as_array) {
                        for u in urls.iter().filter_map(Value::as_str) {
                            let clean = u.trim();
                            if clean.starts_with("http://") || clean.starts_with("https://") {
                                push_or_merge_channel(
                                    &mut items,
                                    &mut index_by_key,
                                    source_id,
                                    name.to_string(),
                                    group.to_string(),
                                    clean.to_string(),
                                    String::new(),
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    // VOD sites array (`sites`)
    if let Some(sites) = val.get("sites").and_then(Value::as_array) {
        for s in sites {
            let name = s.get("name").and_then(Value::as_str).unwrap_or("Site");
            let key = s.get("key").and_then(Value::as_str).unwrap_or(name);
            let api = s.get("api").and_then(Value::as_str).unwrap_or("").trim();
            let ext_url = s
                .get("ext")
                .and_then(Value::as_str)
                .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
                .unwrap_or("");
            let target = if api.starts_with("http://") || api.starts_with("https://") {
                api.to_string()
            } else if !ext_url.is_empty() {
                ext_url.to_string()
            } else {
                api.to_string()
            };
            items.push(MediaItem {
                id: stable_item_id(source_id, key),
                source_id: source_id.to_string(),
                title: name.to_string(),
                group: "VOD Sites".into(),
                kind: "vod_site".into(),
                stream_url: target.clone(),
                logo_url: String::new(),
                route_key: key.to_string(),
                alt_urls: if target.is_empty() { vec![] } else { vec![target] },
            });
        }
    }

    Ok(items)
}

/// Parses standard MacCMS / AppleCMS VOD API JSON responses into playable episodes.
pub fn parse_maccms_vod_json(raw: &str) -> Result<Vec<VodEntry>, String> {
    let val: Value = serde_json::from_str(raw).map_err(|e| format!("Invalid VOD JSON: {e}"))?;
    let list = val
        .get("list")
        .and_then(Value::as_array)
        .ok_or_else(|| "VOD response missing `list` array".to_string())?;

    let mut out = Vec::with_capacity(list.len());
    for v in list {
        let vod_id = v
            .get("vod_id")
            .and_then(|x| x.as_u64().map(|n| n.to_string()).or_else(|| x.as_str().map(str::to_string)))
            .unwrap_or_default();
        let title = v.get("vod_name").and_then(Value::as_str).unwrap_or("Untitled").trim().to_string();
        let cover_url = v.get("vod_pic").and_then(Value::as_str).unwrap_or("").trim().to_string();
        let remarks = v.get("vod_remarks").and_then(Value::as_str).unwrap_or("").trim().to_string();
        let year = v.get("vod_year").and_then(Value::as_str).unwrap_or("").trim().to_string();
        let area = v.get("vod_area").and_then(Value::as_str).unwrap_or("").trim().to_string();
        let category = v.get("type_name").and_then(Value::as_str).unwrap_or("").trim().to_string();
        let summary = v.get("vod_content").or_else(|| v.get("vod_blurb")).and_then(Value::as_str).unwrap_or("").trim().to_string();
        let play_from = v.get("vod_play_from").and_then(Value::as_str).unwrap_or("Default");
        let play_url = v.get("vod_play_url").and_then(Value::as_str).unwrap_or("");
        let episodes = parse_vod_episodes(play_from, play_url);

        out.push(VodEntry {
            vod_id,
            title,
            cover_url,
            remarks,
            year,
            area,
            category,
            summary,
            episodes,
        });
    }
    Ok(out)
}

pub fn parse_vod_episodes(play_from: &str, play_url: &str) -> Vec<VodEpisode> {
    let groups: Vec<&str> = play_from.split("$$$").collect();
    let url_blocks: Vec<&str> = play_url.split("$$$").collect();
    let mut episodes = Vec::new();
    for (idx, block) in url_blocks.iter().enumerate() {
        let group = groups.get(idx).copied().unwrap_or("Default").trim().to_string();
        for seg in block.split('#') {
            let trimmed = seg.trim();
            if trimmed.is_empty() {
                continue;
            }
            let (name, url) = if let Some((n, u)) = trimmed.split_once('$') {
                (n.trim().to_string(), u.trim().to_string())
            } else {
                ("Play".to_string(), trimmed.to_string())
            };
            if url.starts_with("http://") || url.starts_with("https://") {
                episodes.push(VodEpisode { name, url, group: group.clone() });
            }
        }
    }
    episodes
}

pub fn query_vod_site(api_url: &str, keyword: &str, page: u32) -> Result<Vec<VodEntry>, String> {
    let clean_api = validate_subscription_url(api_url)?;
    let sep = if clean_api.contains('?') { '&' } else { '?' };
    let pg = page.max(1);
    let url = if keyword.trim().is_empty() {
        format!("{clean_api}{sep}ac=detail&pg={pg}")
    } else {
        let encoded = encode_query_component(keyword.trim());
        format!("{clean_api}{sep}ac=detail&pg={pg}&wd={encoded}")
    };
    let raw = fetch_remote_text(&url)?;
    parse_maccms_vod_json(&raw)
}

fn encode_query_component(raw: &str) -> String {
    let mut out = String::new();
    for &b in raw.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn is_supported_video_file(p: &Path) -> bool {
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "mp4" | "mkv" | "webm" | "mov" | "m4v" | "m3u8" | "ts" | "avi" | "flv"
    )
}

pub fn single_local_media_item(file_path: &Path) -> Result<(MediaItem, PathBuf), String> {
    if !file_path.is_file() {
        return Err(format!("Video file does not exist: {}", file_path.display()));
    }
    if !is_supported_video_file(file_path) {
        return Err(format!("Unsupported video extension: {}", file_path.display()));
    }
    let canon = fs::canonicalize(file_path).map_err(|e| e.to_string())?;
    let parent = canon
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| "Invalid file parent".to_string())?;
    let title = canon
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Local Video")
        .to_string();
    let abs = canon.to_string_lossy().into_owned();
    let item = MediaItem {
        id: stable_item_id("single-file", &abs),
        source_id: "single-file".into(),
        title,
        group: "Local Files".into(),
        kind: "local_file".into(),
        stream_url: abs.clone(),
        logo_url: String::new(),
        route_key: String::new(),
        alt_urls: vec![abs],
    };
    Ok((item, parent))
}

pub fn scan_local_media_dir(source_id: &str, dir: &Path) -> Result<Vec<MediaItem>, String> {
    if !dir.is_dir() {
        return Err(format!("Local media folder does not exist: {}", dir.display()));
    }
    let canon_dir = fs::canonicalize(dir).map_err(|e| e.to_string())?;
    let mut items = Vec::new();
    walk_media(&canon_dir, source_id, &mut items, 0);
    items.sort_by(|a, b| a.title.cmp(&b.title));
    Ok(items)
}

fn walk_media(dir: &Path, source_id: &str, out: &mut Vec<MediaItem>, depth: usize) {
    if depth > 4 || out.len() >= 1000 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            walk_media(&p, source_id, out, depth + 1);
        } else if p.is_file() && is_supported_video_file(&p) {
            let title = p
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Media")
                .to_string();
            let abs = p.to_string_lossy().into_owned();
            out.push(MediaItem {
                id: stable_item_id(source_id, &abs),
                source_id: source_id.to_string(),
                title,
                group: dir
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("Local")
                    .to_string(),
                kind: "local_file".into(),
                stream_url: abs.clone(),
                logo_url: String::new(),
                route_key: String::new(),
                alt_urls: vec![abs],
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_m3u_txt_genre_and_tvbox_multi_route_configs() {
        let m3u = "#EXTM3U\n#EXTINF:-1 tvg-logo=\"https://img.example/a.png\" group-title=\"News\",Channel One\nhttps://stream.example/live/ch1.m3u8\n";
        let chs = parse_m3u_playlist("src1", m3u);
        assert_eq!(chs.len(), 1);
        assert_eq!(chs[0].title, "Channel One");
        assert_eq!(chs[0].group, "News");

        let txt = "央视,#genre#\nCCTV-1,https://a.example/1.m3u8#https://b.example/1.m3u8\nCCTV-1,https://c.example/1.m3u8\n";
        let txt_items = parse_playlist_auto("src-txt", txt);
        assert_eq!(txt_items.len(), 1);
        assert_eq!(txt_items[0].group, "央视");
        assert_eq!(txt_items[0].alt_urls.len(), 3);

        let tvbox = r#"{"urls":[{"name":"Main Route","url":"https://cfg.example/a.json"}],"sites":[{"key":"demo","name":"Demo Site","api":"https://vod.example/api"}]}"#;
        let parsed = parse_tvbox_json("src2", tvbox).unwrap();
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].kind, "tvbox_route");
        assert_eq!(parsed[1].title, "Demo Site");
    }

    #[test]
    fn parses_maccms_vod_json_and_episodes() {
        let raw = r#"{"list":[{"vod_id":42,"vod_name":"Space Odyssey","vod_remarks":"HD","vod_year":"2026","vod_play_from":"hls$$$backup","vod_play_url":"第1集$https://cdn.example/1.m3u8#第2集$https://cdn.example/2.m3u8$$$主线$https://cdn2.example/1.mp4"}]}"#;
        let entries = parse_maccms_vod_json(raw).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].episodes.len(), 3);
        assert_eq!(entries[0].episodes[0].name, "第1集");
        assert_eq!(entries[0].episodes[2].group, "backup");
    }

    #[test]
    fn scans_local_media_files_only() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("movie.mp4"), b"123").unwrap();
        fs::write(tmp.path().join("notes.txt"), b"abc").unwrap();
        let found = scan_local_media_dir("loc1", tmp.path()).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].title, "movie");
    }
}
