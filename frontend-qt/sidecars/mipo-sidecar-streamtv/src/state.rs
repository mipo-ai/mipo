//! Isolated atomic state persistence for `mipo.streamtv` (`app_data_dir("mipo.streamtv")`).

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaSource {
    pub id: String,
    pub name: String,
    /// "m3u" | "tvbox" | "local_dir"
    pub kind: String,
    pub uri_or_path: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub item_count: usize,
    #[serde(default)]
    pub last_synced_ms: i64,
    #[serde(default)]
    pub last_error: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaItem {
    pub id: String,
    pub source_id: String,
    pub title: String,
    #[serde(default)]
    pub group: String,
    /// "live" | "vod_site" | "local_file"
    pub kind: String,
    pub stream_url: String,
    #[serde(default)]
    pub logo_url: String,
    #[serde(default)]
    pub route_key: String,
    #[serde(default)]
    pub alt_urls: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchHistoryEntry {
    pub item_id: String,
    pub title: String,
    pub stream_url: String,
    #[serde(default)]
    pub position_sec: f64,
    #[serde(default)]
    pub duration_sec: f64,
    #[serde(default)]
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DanmuSettings {
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// "original" | "rainbow" | "white"
    #[serde(default = "default_color_mode")]
    pub color_mode: String,
    #[serde(default = "default_font_size")]
    pub font_size: u32,
    #[serde(default = "default_opacity")]
    pub opacity: f64,
    #[serde(default = "default_speed")]
    pub speed_sec: f64,
    #[serde(default = "default_area")]
    pub display_area: f64,
    #[serde(default)]
    pub blocklist: Vec<String>,
}

impl Default for DanmuSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            color_mode: default_color_mode(),
            font_size: default_font_size(),
            opacity: default_opacity(),
            speed_sec: default_speed(),
            display_area: default_area(),
            blocklist: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LanPushEvent {
    pub kind: String, // "source" | "search" | "play"
    pub value: String,
    pub timestamp_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamTvState {
    #[serde(default)]
    pub sources: Vec<MediaSource>,
    #[serde(default)]
    pub items: Vec<MediaItem>,
    #[serde(default)]
    pub favorites: Vec<MediaItem>,
    #[serde(default)]
    pub history: Vec<WatchHistoryEntry>,
    #[serde(default)]
    pub danmu_settings: DanmuSettings,
    #[serde(default)]
    pub lan_pushes: Vec<LanPushEvent>,
    #[serde(default = "default_player_mode")]
    pub preferred_external_player: String,
    #[serde(default)]
    pub current_item_id: String,
    #[serde(default)]
    pub local_allowed_dirs: Vec<String>,
    #[serde(default)]
    pub use_stream_proxy: bool,
}

impl Default for StreamTvState {
    fn default() -> Self {
        Self {
            sources: Vec::new(),
            items: Vec::new(),
            favorites: Vec::new(),
            history: Vec::new(),
            danmu_settings: DanmuSettings::default(),
            lan_pushes: Vec::new(),
            preferred_external_player: default_player_mode(),
            current_item_id: String::new(),
            local_allowed_dirs: Vec::new(),
            use_stream_proxy: false,
        }
    }
}

fn default_true() -> bool {
    true
}
fn default_color_mode() -> String {
    "original".into()
}
fn default_font_size() -> u32 {
    22
}
fn default_opacity() -> f64 {
    0.88
}
fn default_speed() -> f64 {
    8.5
}
fn default_area() -> f64 {
    0.75
}
fn default_player_mode() -> String {
    "auto".into()
}

#[derive(Debug, Clone)]
pub struct TvPaths {
    pub root: PathBuf,
    pub danmu_dir: PathBuf,
    pub state_file: PathBuf,
}

impl TvPaths {
    pub fn from_root(root: PathBuf) -> Self {
        let p = Self {
            danmu_dir: root.join("danmu"),
            state_file: root.join("streamtv-state.json"),
            root,
        };
        let _ = fs::create_dir_all(&p.root);
        let _ = fs::create_dir_all(&p.danmu_dir);
        p
    }

    pub fn load_state(&self) -> StreamTvState {
        let Ok(raw) = fs::read_to_string(&self.state_file) else {
            return StreamTvState::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    pub fn save_state(&self, st: &StreamTvState) -> Result<(), String> {
        save_json_atomic(&self.state_file, st)
    }
}

pub fn save_json_atomic<T: Serialize>(target: &Path, val: &T) -> Result<(), String> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = target.with_extension(format!("json.tmp.{}", uuid::Uuid::new_v4()));
    let txt = serde_json::to_string_pretty(val).map_err(|e| e.to_string())?;
    fs::write(&tmp, txt).map_err(|e| e.to_string())?;
    fs::rename(&tmp, target).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        e.to_string()
    })
}
