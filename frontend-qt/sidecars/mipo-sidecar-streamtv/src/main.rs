//! MIPO StreamTV (`mipo.streamtv`) MAPS v4 native Rust sidecar.
//!
//! Cross-platform user-configured media & live-stream theater:
//! - Imports & parses M3U/M3U8 playlists, TXT `#genre#` playlists, TVBox JSON multi-route/VOD configs, and local media folders/files
//! - Serves an authenticated loopback HTML5 + HLS video & 60fps Canvas Danmu overlay player + CORS-free stream proxy
//! - Supports real-time XML/JSON danmu color modes, speed/area/opacity & blocklist filtering
//! - Opt-in LAN Mobile Remote Push page & 7 MIPO MCP `apps.invoke` actions

mod danmu;
mod lan_push;
mod server;
mod sources;
mod state;

use danmu::{DanmuComment, parse_danmu_json, parse_danmu_xml};
use lan_push::LanPushServer;
use mipo_sidecar_rpc::{
    RpcContext, RpcErr, SidecarHandler, app_data_dir, hide_console_window, normalize_local_path,
    now_ms, serve_stdio,
};
use serde_json::{Value, json};
use server::PlayerServer;
use sources::{
    fetch_remote_text, parse_playlist_auto, parse_tvbox_json_with_fetch, query_vod_site,
    scan_local_media_dir, single_local_media_item, validate_subscription_url,
};
use state::{
    DanmuSettings, LanPushEvent, MediaItem, MediaSource, StreamTvState, TvPaths, WatchHistoryEntry,
};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

struct StreamTvCore {
    paths: TvPaths,
    state: Arc<Mutex<StreamTvState>>,
    player: PlayerServer,
    lan: LanPushServer,
}

impl StreamTvCore {
    fn new(root: PathBuf) -> Self {
        let paths = TvPaths::from_root(root);
        let st = paths.load_state();
        let player = PlayerServer::start().expect("failed to bind loopback StreamTV player");
        Self {
            paths,
            state: Arc::new(Mutex::new(st)),
            player,
            lan: LanPushServer::new(),
        }
    }

    fn local_roots(st: &StreamTvState) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = st
            .sources
            .iter()
            .filter(|s| s.kind == "local_dir")
            .map(|s| PathBuf::from(&s.uri_or_path))
            .collect();
        for d in &st.local_allowed_dirs {
            out.push(PathBuf::from(d));
        }
        out
    }
}

fn str_param(params: &Value, key: &str) -> String {
    params
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string()
}

fn sync_source_items(source: &mut MediaSource) -> Result<Vec<MediaItem>, String> {
    let items = match source.kind.as_str() {
        "local_dir" => scan_local_media_dir(&source.id, Path::new(&source.uri_or_path))?,
        "m3u" => {
            let raw = if Path::new(&source.uri_or_path).is_file() {
                std::fs::read_to_string(&source.uri_or_path).map_err(|e| e.to_string())?
            } else {
                let url = validate_subscription_url(&source.uri_or_path)?;
                fetch_remote_text(&url)?
            };
            parse_playlist_auto(&source.id, &raw)
        }
        "tvbox" => {
            let raw = if Path::new(&source.uri_or_path).is_file() {
                std::fs::read_to_string(&source.uri_or_path).map_err(|e| e.to_string())?
            } else {
                let url = validate_subscription_url(&source.uri_or_path)?;
                fetch_remote_text(&url)?
            };
            parse_tvbox_json_with_fetch(&source.id, &raw)?
        }
        _ => return Err(format!("Unsupported source kind: {}", source.kind)),
    };
    source.item_count = items.len();
    source.last_synced_ms = now_ms();
    source.last_error.clear();
    Ok(items)
}

impl SidecarHandler for StreamTvCore {
    fn on_shutdown(&self) {
        self.lan.stop();
    }

    fn handle(&self, ctx: &RpcContext, method: &str, params: Value) -> Result<Value, RpcErr> {
        match method {
            "getState" | "streamtv.status" => {
                let st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                Ok(json!({
                    "ok": true,
                    "playerUrl": self.player.player_url(),
                    "playerToken": self.player.token,
                    "sources": st.sources,
                    "items": st.items,
                    "favorites": st.favorites,
                    "history": st.history,
                    "danmuSettings": st.danmu_settings,
                    "lanStatus": self.lan.status(),
                    "lanPushes": st.lan_pushes,
                    "preferredExternalPlayer": st.preferred_external_player,
                    "currentItemId": st.current_item_id,
                    "useStreamProxy": st.use_stream_proxy,
                }))
            }

            "listSources" | "streamtv.list_sources" => {
                let st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                Ok(json!({ "ok": true, "sources": st.sources }))
            }

            "addSource" | "streamtv.add_source" => {
                let name = str_param(&params, "name");
                let kind = {
                    let k = str_param(&params, "kind");
                    if k.is_empty() { "m3u".into() } else { k }
                };
                let uri_or_path = normalize_local_path(&str_param(&params, "uriOrPath"));
                if uri_or_path.is_empty() {
                    return Err(RpcErr::new("INVALID_SOURCE", "uriOrPath is required"));
                }
                let mut src = MediaSource {
                    id: format!("src-{}", uuid::Uuid::new_v4()),
                    name: if name.is_empty() { uri_or_path.clone() } else { name },
                    kind,
                    uri_or_path,
                    enabled: true,
                    item_count: 0,
                    last_synced_ms: 0,
                    last_error: String::new(),
                };
                let new_items = sync_source_items(&mut src)
                    .map_err(|e| RpcErr::new("SOURCE_SYNC_FAILED", e))?;

                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                st.sources.push(src.clone());
                st.items.extend(new_items.clone());
                self.paths
                    .save_state(&st)
                    .map_err(|e| RpcErr::new("SAVE_FAILED", e))?;
                Ok(json!({ "ok": true, "source": src, "addedItems": new_items.len() }))
            }

            "removeSource" => {
                let id = str_param(&params, "sourceId");
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                st.sources.retain(|s| s.id != id);
                st.items.retain(|i| i.source_id != id);
                self.paths
                    .save_state(&st)
                    .map_err(|e| RpcErr::new("SAVE_FAILED", e))?;
                Ok(json!({ "ok": true, "sourceId": id }))
            }

            "refreshSource" => {
                let id = str_param(&params, "sourceId");
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                let mut target = st
                    .sources
                    .iter()
                    .find(|s| s.id == id)
                    .cloned()
                    .ok_or_else(|| RpcErr::new("NOT_FOUND", "Source not found"))?;
                let new_items = sync_source_items(&mut target)
                    .map_err(|e| RpcErr::new("SOURCE_SYNC_FAILED", e))?;
                if let Some(pos) = st.sources.iter().position(|s| s.id == id) {
                    st.sources[pos] = target.clone();
                }
                st.items.retain(|i| i.source_id != id);
                st.items.extend(new_items.clone());
                self.paths
                    .save_state(&st)
                    .map_err(|e| RpcErr::new("SAVE_FAILED", e))?;
                Ok(json!({ "ok": true, "source": target, "itemCount": new_items.len() }))
            }

            "loadTvboxRoute" => {
                let route_url = validate_subscription_url(&str_param(&params, "routeUrl"))
                    .map_err(|e| RpcErr::new("INVALID_URL", e))?;
                let route_name = str_param(&params, "name");
                let raw = fetch_remote_text(&route_url)
                    .map_err(|e| RpcErr::new("FETCH_FAILED", e))?;
                let src_id = format!("route-{}", uuid::Uuid::new_v4());
                let items = parse_tvbox_json_with_fetch(&src_id, &raw)
                    .map_err(|e| RpcErr::new("PARSE_FAILED", e))?;
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                let src = MediaSource {
                    id: src_id,
                    name: if route_name.is_empty() { route_url } else { route_name },
                    kind: "tvbox".into(),
                    uri_or_path: "".into(),
                    enabled: true,
                    item_count: items.len(),
                    last_synced_ms: now_ms(),
                    last_error: String::new(),
                };
                st.sources.push(src);
                st.items.extend(items.clone());
                let _ = self.paths.save_state(&st);
                Ok(json!({ "ok": true, "addedItems": items.len() }))
            }

            "queryVodSite" => {
                let api_url = str_param(&params, "apiUrl");
                let keyword = str_param(&params, "keyword");
                let page = params.get("page").and_then(Value::as_u64).unwrap_or(1) as u32;
                let results = query_vod_site(&api_url, &keyword, page)
                    .map_err(|e| RpcErr::new("VOD_QUERY_FAILED", e))?;
                Ok(json!({ "ok": true, "entries": results }))
            }

            "openLocalVideoFile" => {
                let file_path = normalize_local_path(&str_param(&params, "filePath"));
                if file_path.is_empty() {
                    return Err(RpcErr::new("MISSING_PATH", "filePath is required"));
                }
                let (item, parent_dir) = single_local_media_item(Path::new(&file_path))
                    .map_err(|e| RpcErr::new("INVALID_VIDEO_FILE", e))?;
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                let parent_str = parent_dir.to_string_lossy().into_owned();
                if !st.local_allowed_dirs.contains(&parent_str) {
                    st.local_allowed_dirs.push(parent_str);
                }
                st.current_item_id = item.id.clone();
                let resume_sec = st
                    .history
                    .iter()
                    .find(|h| h.item_id == item.id)
                    .map(|h| h.position_sec)
                    .unwrap_or(0.0);
                st.history.retain(|h| h.item_id != item.id);
                st.history.insert(
                    0,
                    WatchHistoryEntry {
                        item_id: item.id.clone(),
                        title: item.title.clone(),
                        stream_url: item.stream_url.clone(),
                        position_sec: resume_sec,
                        duration_sec: 0.0,
                        updated_at_ms: now_ms(),
                    },
                );
                self.player.update_now_playing(
                    &item.id,
                    &item.title,
                    &item.stream_url,
                    resume_sec,
                    st.use_stream_proxy,
                    Self::local_roots(&st),
                    &st,
                );
                let _ = self.paths.save_state(&st);
                Ok(json!({
                    "ok": true,
                    "item": item,
                    "itemId": item.id,
                    "title": item.title,
                    "streamUrl": item.stream_url,
                    "playerUrl": self.player.player_url(),
                }))
            }

            "listChannels" | "searchChannels" | "streamtv.list_channels" => {
                let query = str_param(&params, "query").to_ascii_lowercase();
                let source_id = str_param(&params, "sourceId");
                let group = str_param(&params, "group");
                let st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                let filtered: Vec<_> = st
                    .items
                    .iter()
                    .filter(|item| {
                        if !source_id.is_empty() && item.source_id != source_id {
                            return false;
                        }
                        if !group.is_empty() && group != "all" && item.group != group {
                            return false;
                        }
                        if !query.is_empty()
                            && !(item.title.to_ascii_lowercase().contains(&query)
                                || item.group.to_ascii_lowercase().contains(&query))
                        {
                            return false;
                        }
                        true
                    })
                    .cloned()
                    .collect();
                Ok(json!({ "ok": true, "items": filtered }))
            }

            "playItem" | "streamtv.play_item" => {
                let item_id = str_param(&params, "itemId");
                let direct_url = str_param(&params, "streamUrl");
                let title_param = str_param(&params, "title");

                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                let (eff_id, eff_title, eff_url, alt_urls) = if !item_id.is_empty()
                    && direct_url.is_empty()
                    && let Some(found) = st.items.iter().find(|i| i.id == item_id).cloned()
                {
                    (found.id, found.title, found.stream_url, found.alt_urls)
                } else if !direct_url.is_empty() {
                    let alts = st
                        .items
                        .iter()
                        .find(|i| i.id == item_id)
                        .map(|i| i.alt_urls.clone())
                        .unwrap_or_else(|| vec![direct_url.clone()]);
                    let id_out = if item_id.is_empty() {
                        format!("direct-{}", now_ms())
                    } else {
                        item_id
                    };
                    (
                        id_out,
                        if title_param.is_empty() { direct_url.clone() } else { title_param },
                        direct_url,
                        alts,
                    )
                } else {
                    return Err(RpcErr::new("ITEM_NOT_FOUND", "itemId or streamUrl required"));
                };

                let resume_sec = st
                    .history
                    .iter()
                    .find(|h| h.item_id == eff_id)
                    .map(|h| h.position_sec)
                    .unwrap_or(0.0);

                st.current_item_id = eff_id.clone();
                st.history.retain(|h| h.item_id != eff_id);
                st.history.insert(
                    0,
                    WatchHistoryEntry {
                        item_id: eff_id.clone(),
                        title: eff_title.clone(),
                        stream_url: eff_url.clone(),
                        position_sec: resume_sec,
                        duration_sec: 0.0,
                        updated_at_ms: now_ms(),
                    },
                );
                if st.history.len() > 100 {
                    st.history.truncate(100);
                }
                self.player.update_now_playing(
                    &eff_id,
                    &eff_title,
                    &eff_url,
                    resume_sec,
                    st.use_stream_proxy,
                    Self::local_roots(&st),
                    &st,
                );
                let _ = self.paths.save_state(&st);

                Ok(json!({
                    "ok": true,
                    "itemId": eff_id,
                    "title": eff_title,
                    "streamUrl": eff_url,
                    "altUrls": alt_urls,
                    "playerUrl": self.player.player_url(),
                }))
            }

            "setPlayerProxyMode" => {
                let enabled = params.get("enabled").and_then(Value::as_bool).unwrap_or(false);
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                st.use_stream_proxy = enabled;
                self.player.update_danmu_settings(&st);
                let _ = self.paths.save_state(&st);
                Ok(json!({
                    "ok": true,
                    "useStreamProxy": st.use_stream_proxy,
                    "playerUrl": self.player.player_url(),
                }))
            }

            "openExternalPlayer" => {
                let raw_url = str_param(&params, "streamUrl");
                if raw_url.is_empty() {
                    return Err(RpcErr::new("MISSING_URL", "streamUrl is required"));
                }
                launch_external_player(&raw_url)
                    .map_err(|e| RpcErr::new("PLAYER_LAUNCH_FAILED", e))?;
                Ok(json!({ "ok": true }))
            }

            "recordProgress" => {
                let item_id = str_param(&params, "itemId");
                let pos = params.get("positionSec").and_then(Value::as_f64).unwrap_or(0.0);
                let dur = params.get("durationSec").and_then(Value::as_f64).unwrap_or(0.0);
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                if let Some(h) = st.history.iter_mut().find(|h| h.item_id == item_id) {
                    h.position_sec = pos;
                    h.duration_sec = dur;
                    h.updated_at_ms = now_ms();
                    let _ = self.paths.save_state(&st);
                }
                Ok(json!({ "ok": true }))
            }

            "toggleFavorite" => {
                let item_id = str_param(&params, "itemId");
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                let removed = if let Some(pos) = st.favorites.iter().position(|f| f.id == item_id) {
                    st.favorites.remove(pos);
                    true
                } else {
                    if let Some(item) = st.items.iter().find(|i| i.id == item_id).cloned() {
                        st.favorites.insert(0, item);
                    }
                    false
                };
                self.paths
                    .save_state(&st)
                    .map_err(|e| RpcErr::new("SAVE_FAILED", e))?;
                Ok(json!({ "ok": true, "favorited": !removed, "favorites": st.favorites }))
            }

            "streamtv.history_favorites" => {
                let st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                Ok(json!({ "ok": true, "favorites": st.favorites, "history": st.history }))
            }

            "clearHistory" => {
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                st.history.clear();
                self.paths
                    .save_state(&st)
                    .map_err(|e| RpcErr::new("SAVE_FAILED", e))?;
                Ok(json!({ "ok": true }))
            }

            "loadDanmu" => {
                let file_path = str_param(&params, "filePath");
                let raw = if !file_path.is_empty() {
                    std::fs::read_to_string(normalize_local_path(&file_path))
                        .map_err(|e| RpcErr::new("READ_FAILED", e.to_string()))?
                } else {
                    str_param(&params, "content")
                };
                let comments = if raw.trim_start().starts_with('<') {
                    parse_danmu_xml(&raw)
                } else {
                    parse_danmu_json(&raw)
                };
                let st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                let cnt = comments.len();
                self.player.replace_danmu(comments, &st);
                Ok(json!({ "ok": true, "count": cnt }))
            }

            "sendDanmu" => {
                let text = str_param(&params, "text");
                if text.is_empty() {
                    return Err(RpcErr::new("EMPTY_TEXT", "Danmu text required"));
                }
                let time_sec = params.get("timeSec").and_then(Value::as_f64).unwrap_or(0.0);
                let color = {
                    let c = str_param(&params, "color");
                    if c.is_empty() { "#FFFFFF".into() } else { c }
                };
                self.player.push_live_danmu(DanmuComment {
                    time_sec,
                    mode: 1,
                    color,
                    text: text.clone(),
                });
                Ok(json!({ "ok": true, "text": text }))
            }

            "saveDanmuSettings" | "streamtv.danmu_settings" => {
                let mut st = self
                    .state
                    .lock()
                    .map_err(|_| RpcErr::new("LOCK_ERROR", "State lock poisoned"))?;
                if let Some(cfg_val) = params.get("settings").or_else(|| {
                    if params.get("enabled").is_some() || params.get("colorMode").is_some() {
                        Some(&params)
                    } else {
                        None
                    }
                }) && let Ok(parsed) = serde_json::from_value::<DanmuSettings>(cfg_val.clone())
                {
                    st.danmu_settings = parsed;
                    self.paths
                        .save_state(&st)
                        .map_err(|e| RpcErr::new("SAVE_FAILED", e))?;
                    self.player.update_danmu_settings(&st);
                }
                Ok(json!({ "ok": true, "danmuSettings": st.danmu_settings }))
            }

            "startLanPush" => {
                let port = params.get("port").and_then(Value::as_u64).unwrap_or(0) as u16;
                let st_arc = Arc::clone(&self.state);
                let status = self
                    .lan
                    .start(ctx.clone(), port, move |kind, value, ts| {
                        if let Ok(mut g) = st_arc.lock() {
                            g.lan_pushes.insert(0, LanPushEvent { kind, value, timestamp_ms: ts });
                            if g.lan_pushes.len() > 30 {
                                g.lan_pushes.truncate(30);
                            }
                        }
                    })
                    .map_err(|e| RpcErr::new("LAN_START_FAILED", e))?;
                Ok(json!({ "ok": true, "lanStatus": status }))
            }

            "stopLanPush" => {
                self.lan.stop();
                Ok(json!({ "ok": true, "lanStatus": self.lan.status() }))
            }

            "app.invoke" => {
                let action = params.get("action").and_then(Value::as_str).unwrap_or("").trim();
                let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
                if action.is_empty() || action == "app.invoke" {
                    return Err(RpcErr::new("ACTION_NOT_FOUND", "Missing StreamTV action"));
                }
                self.handle(ctx, action, args)
            }

            _ => Err(RpcErr::new(
                "METHOD_NOT_FOUND",
                format!("Unsupported StreamTV RPC method: {method}"),
            )),
        }
    }
}

fn launch_external_player(url_or_path: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        for app_cand in ["/Applications/IINA.app", "/Applications/VLC.app", "/Applications/mpv.app"] {
            if Path::new(app_cand).is_dir() {
                let mut cmd = Command::new("open");
                hide_console_window(&mut cmd);
                cmd.args(["-a", app_cand, url_or_path])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .map_err(|e| e.to_string())?;
                return Ok(());
            }
        }
        let mut cmd = Command::new("open");
        hide_console_window(&mut cmd);
        cmd.arg(url_or_path)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(target_os = "windows")]
    {
        let mut cmd = Command::new("explorer");
        hide_console_window(&mut cmd);
        cmd.arg(url_or_path)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        for prog in ["mpv", "vlc", "xdg-open"] {
            if let Some(bin) = mipo_sidecar_rpc::find_binary(prog, &[]) {
                let mut cmd = Command::new(bin);
                hide_console_window(&mut cmd);
                cmd.arg(url_or_path)
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .map_err(|e| e.to_string())?;
                return Ok(());
            }
        }
        Err("No compatible external media player found".into())
    }
}

fn main() {
    let data_dir = app_data_dir("mipo.streamtv");
    let core = StreamTvCore::new(data_dir);
    serve_stdio(core);
}

#[cfg(test)]
mod tests {
    use super::*;
    use mipo_sidecar_rpc::serve_streams;
    use std::io::{BufReader, Cursor};
    use std::sync::Mutex as StdMutex;

    #[derive(Clone, Default)]
    struct Sink(Arc<StdMutex<Vec<u8>>>);

    impl std::io::Write for Sink {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn streamtv_jsonrpc_and_mcp_actions_end_to_end() {
        let tmp = tempfile::tempdir().unwrap();
        let media_dir = tmp.path().join("videos");
        std::fs::create_dir_all(&media_dir).unwrap();
        std::fs::write(media_dir.join("trailer.mp4"), b"dummy-video").unwrap();
        let single_file = tmp.path().join("movie.mkv");
        std::fs::write(&single_file, b"mkv-video").unwrap();

        let core = StreamTvCore::new(tmp.path().join("tv"));
        let reqs = [
            json!({"jsonrpc":"2.0","id":1,"method":"streamtv.status","params":{}}),
            json!({"jsonrpc":"2.0","id":2,"method":"streamtv.add_source","params":{"name":"My Videos","kind":"local_dir","uriOrPath": media_dir}}),
            json!({"jsonrpc":"2.0","id":3,"method":"streamtv.list_sources","params":{}}),
            json!({"jsonrpc":"2.0","id":4,"method":"streamtv.list_channels","params":{"query":"trailer"}}),
            json!({"jsonrpc":"2.0","id":5,"method":"streamtv.play_item","params":{"streamUrl":"https://example.org/demo.mp4","title":"Demo"}}),
            json!({"jsonrpc":"2.0","id":6,"method":"streamtv.danmu_settings","params":{"colorMode":"rainbow","fontSize":24}}),
            json!({"jsonrpc":"2.0","id":7,"method":"openLocalVideoFile","params":{"filePath": single_file}}),
            json!({"jsonrpc":"2.0","id":8,"method":"streamtv.history_favorites","params":{}}),
            json!({"jsonrpc":"2.0","id":9,"method":"sidecar.ping","params":{}}),
        ];
        let mut raw = String::new();
        for r in reqs {
            raw.push_str(&serde_json::to_string(&r).unwrap());
            raw.push('\n');
        }
        let sink = Sink::default();
        let ctx = RpcContext::new(Box::new(sink.clone()));
        serve_streams(BufReader::new(Cursor::new(raw.into_bytes())), &ctx, &core);
        let out = String::from_utf8(sink.0.lock().unwrap().clone()).unwrap();
        let replies: Vec<Value> = out.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
        let get = |id: u64| replies.iter().find(|r| r["id"] == json!(id)).cloned().unwrap();

        assert_eq!(get(1)["result"]["ok"], json!(true));
        assert_eq!(get(2)["result"]["addedItems"], json!(1));
        assert_eq!(get(3)["result"]["sources"].as_array().unwrap().len(), 1);
        assert_eq!(get(4)["result"]["items"].as_array().unwrap().len(), 1);
        assert!(get(5)["result"]["playerUrl"].as_str().unwrap().contains("/player?token="));
        assert_eq!(get(6)["result"]["danmuSettings"]["colorMode"], json!("rainbow"));
        assert_eq!(get(7)["result"]["title"], json!("movie"));
        assert_eq!(get(8)["result"]["history"].as_array().unwrap().len(), 2);
        assert_eq!(get(9)["result"]["pong"], json!(true));
    }
}
