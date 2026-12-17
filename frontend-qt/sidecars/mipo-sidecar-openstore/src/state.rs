//! Isolated atomic state persistence for `mipo.openstore` (`app_data_dir("mipo.openstore")`).

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgeEndpoint {
    pub id: String,
    pub name: String,
    /// "github" | "codeberg" | "gitea" | "forgejo" | "gitee"
    pub kind: String,
    pub base_url: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub api_token: String,
}

impl ForgeEndpoint {
    pub fn sanitized_view(&self) -> serde_json::Value {
        serde_json::json!({
            "id": self.id,
            "name": self.name,
            "kind": self.kind,
            "baseUrl": self.base_url,
            "enabled": self.enabled,
            "hasToken": !self.api_token.trim().is_empty(),
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackedApp {
    pub id: String,
    pub forge: String,
    pub forge_base_url: String,
    pub repo_slug: String,
    pub name: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub installed_version: String,
    #[serde(default)]
    pub latest_version: String,
    #[serde(default)]
    pub has_update: bool,
    #[serde(default)]
    pub installed_asset_name: String,
    #[serde(default)]
    pub installed_sha256: String,
    #[serde(default)]
    pub install_path: String,
    #[serde(default)]
    pub last_checked_ms: i64,
    #[serde(default)]
    pub integrity_warning: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadRecord {
    pub repo_slug: String,
    pub version: String,
    pub asset_name: String,
    pub sha256: String,
    pub path: String,
    pub timestamp_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MirrorConfig {
    /// "direct" | "cn" | "custom"
    #[serde(default = "default_mirror_mode")]
    pub mode: String,
    #[serde(default)]
    pub custom_prefix: String,
    #[serde(default = "default_true")]
    pub use_system_proxy: bool,
}

impl Default for MirrorConfig {
    fn default() -> Self {
        Self {
            mode: default_mirror_mode(),
            custom_prefix: String::new(),
            use_system_proxy: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenStoreState {
    #[serde(default = "default_forges")]
    pub forges: Vec<ForgeEndpoint>,
    #[serde(default)]
    pub tracked_apps: Vec<TrackedApp>,
    #[serde(default)]
    pub download_history: Vec<DownloadRecord>,
    #[serde(default)]
    pub mirror: MirrorConfig,
    #[serde(default)]
    pub platform_override: String,
    #[serde(default)]
    pub include_prereleases: bool,
    #[serde(default = "default_true")]
    pub require_sha256_when_available: bool,
}

impl Default for OpenStoreState {
    fn default() -> Self {
        Self {
            forges: default_forges(),
            tracked_apps: Vec::new(),
            download_history: Vec::new(),
            mirror: MirrorConfig::default(),
            platform_override: String::new(),
            include_prereleases: false,
            require_sha256_when_available: true,
        }
    }
}

fn default_true() -> bool {
    true
}
fn default_mirror_mode() -> String {
    "direct".into()
}

pub fn default_forges() -> Vec<ForgeEndpoint> {
    vec![
        ForgeEndpoint {
            id: "github".into(),
            name: "GitHub Releases".into(),
            kind: "github".into(),
            base_url: "https://api.github.com".into(),
            enabled: true,
            api_token: String::new(),
        },
        ForgeEndpoint {
            id: "codeberg".into(),
            name: "Codeberg".into(),
            kind: "codeberg".into(),
            base_url: "https://codeberg.org/api/v1".into(),
            enabled: true,
            api_token: String::new(),
        },
        ForgeEndpoint {
            id: "gitee".into(),
            name: "Gitee".into(),
            kind: "gitee".into(),
            base_url: "https://gitee.com/api/v5".into(),
            enabled: true,
            api_token: String::new(),
        },
    ]
}

#[derive(Debug, Clone)]
pub struct StorePaths {
    pub root: PathBuf,
    pub downloads_dir: PathBuf,
    pub apps_dir: PathBuf,
    pub state_file: PathBuf,
    pub cache_file: PathBuf,
}

impl StorePaths {
    pub fn from_root(root: PathBuf) -> Self {
        let p = Self {
            downloads_dir: root.join("downloads"),
            apps_dir: root.join("installed"),
            state_file: root.join("store-state.json"),
            cache_file: root.join("releases-cache.json"),
            root,
        };
        for d in [&p.root, &p.downloads_dir, &p.apps_dir] {
            let _ = fs::create_dir_all(d);
        }
        p
    }

    pub fn load_state(&self) -> OpenStoreState {
        let Ok(raw) = fs::read_to_string(&self.state_file) else {
            return OpenStoreState::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    pub fn save_state(&self, st: &OpenStoreState) -> Result<(), String> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_state_roundtrips_cleanly() {
        let tmp = tempfile::tempdir().unwrap();
        let sp = StorePaths::from_root(tmp.path().to_path_buf());
        let mut st = OpenStoreState::default();
        st.include_prereleases = true;
        sp.save_state(&st).unwrap();
        let loaded = sp.load_state();
        assert!(loaded.include_prereleases);
        assert_eq!(loaded.forges.len(), 3);
    }
}
