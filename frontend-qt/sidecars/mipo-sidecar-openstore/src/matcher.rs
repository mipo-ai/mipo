//! Smart OS/architecture installer matcher and companion SHA-256 checksum parser.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseAssetInfo {
    pub name: String,
    pub download_url: String,
    pub size_bytes: u64,
    #[serde(default)]
    pub expected_sha256: String,
    #[serde(default)]
    pub detected_platform: String,
    #[serde(default)]
    pub match_score: i32,
    #[serde(default)]
    pub is_recommended: bool,
}

pub fn current_platform_key() -> &'static str {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => "macos-arm64",
        ("macos", _) => "macos-x64",
        ("windows", _) => "windows-x64",
        ("linux", "aarch64") => "linux-arm64",
        _ => "linux-x64",
    }
}

pub fn is_ignored_metadata_or_source(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    lower.is_empty()
        || lower.ends_with(".sig")
        || lower.ends_with(".asc")
        || lower.ends_with(".sha256")
        || lower.ends_with(".sha256sum")
        || lower.ends_with(".sha512")
        || lower.ends_with(".md5")
        || lower.ends_with(".sbom")
        || lower.ends_with(".json")
        || lower.ends_with(".blockmap")
        || lower.ends_with(".yml")
        || lower.ends_with(".yaml")
        || lower == "sha256sums"
        || lower == "sha256sums.txt"
        || lower == "checksums.txt"
        || lower.contains("source-code")
}

pub fn is_checksum_manifest(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    lower.ends_with(".sha256")
        || lower.ends_with(".sha256sum")
        || lower == "sha256sums"
        || lower == "sha256sums.txt"
        || lower == "checksums.txt"
}

pub fn is_installable_binary_asset(name: &str) -> bool {
    if is_ignored_metadata_or_source(name) {
        return false;
    }
    let lower = name.trim().to_ascii_lowercase();
    [
        ".dmg", ".pkg", ".exe", ".msi", ".msix", ".appimage", ".deb", ".rpm", ".apk", ".zip",
        ".tar.gz", ".tgz", ".tar.xz",
    ]
    .iter()
    .any(|ext| lower.ends_with(ext))
}

pub fn infer_asset_platform(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".apk") {
        return "android".into();
    }
    if lower.ends_with(".dmg") || lower.ends_with(".pkg") || lower.contains("darwin") || lower.contains("macos") || lower.contains("osx") {
        if lower.contains("arm64") || lower.contains("aarch64") || lower.contains("apple-silicon") {
            return "macos-arm64".into();
        }
        if lower.contains("x86_64") || lower.contains("x64") || lower.contains("intel") {
            return "macos-x64".into();
        }
        if lower.contains("universal") {
            return "macos-arm64".into();
        }
        return "macos".into();
    }
    if lower.ends_with(".exe") || lower.ends_with(".msi") || lower.ends_with(".msix") || lower.contains("win64") || lower.contains("windows") || lower.contains("-win-") {
        return "windows-x64".into();
    }
    if lower.ends_with(".appimage") || lower.ends_with(".deb") || lower.ends_with(".rpm") || lower.contains("linux") {
        if lower.contains("arm64") || lower.contains("aarch64") {
            return "linux-arm64".into();
        }
        return "linux-x64".into();
    }
    "generic".into()
}

pub fn score_asset_for_platform(name: &str, target_platform: &str) -> i32 {
    if !is_installable_binary_asset(name) {
        return -1000;
    }
    let lower = name.to_ascii_lowercase();
    let plat = infer_asset_platform(name);
    let mut score = 0;

    if plat == target_platform {
        score += 100;
    } else if target_platform.starts_with("macos") && (plat == "macos" || lower.contains("universal")) {
        score += 75;
    } else if plat != "generic" && !plat.starts_with(target_platform.split('-').next().unwrap_or("")) {
        return -500;
    }

    match target_platform {
        "macos-arm64" | "macos-x64" => {
            if lower.ends_with(".dmg") { score += 40; }
            else if lower.ends_with(".pkg") { score += 30; }
            else if lower.ends_with(".zip") { score += 15; }
            if target_platform == "macos-arm64" && (lower.contains("arm64") || lower.contains("aarch64")) {
                score += 25;
            }
            if target_platform == "macos-x64" && (lower.contains("x86_64") || lower.contains("x64")) {
                score += 25;
            }
        }
        "windows-x64" => {
            if lower.ends_with(".exe") { score += 40; }
            else if lower.ends_with(".msi") { score += 35; }
            else if lower.ends_with(".zip") { score += 20; }
            if lower.contains("setup") || lower.contains("installer") { score += 10; }
        }
        "linux-x64" | "linux-arm64" => {
            if lower.ends_with(".appimage") { score += 40; }
            else if lower.ends_with(".deb") { score += 30; }
            else if lower.ends_with(".tar.gz") { score += 20; }
        }
        "android" => {
            if lower.ends_with(".apk") { score += 120; }
        }
        _ => {}
    }

    score
}

pub fn rank_assets(mut assets: Vec<ReleaseAssetInfo>, target_platform: &str) -> Vec<ReleaseAssetInfo> {
    for a in &mut assets {
        a.detected_platform = infer_asset_platform(&a.name);
        a.match_score = score_asset_for_platform(&a.name, target_platform);
        a.is_recommended = false;
    }
    assets.sort_by(|a, b| b.match_score.cmp(&a.match_score).then_with(|| a.name.cmp(&b.name)));
    if let Some(best) = assets.iter_mut().find(|a| a.match_score > 0) {
        best.is_recommended = true;
    }
    assets
}

/// Parses standard `SHA256SUMS` / `*.sha256` text mapping filename -> lowercase 64-hex digest.
pub fn parse_sha256_manifest_text(raw: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(first) = parts.next() else {
            continue;
        };
        if first.len() == 64 && first.chars().all(|c| c.is_ascii_hexdigit()) {
            if let Some(file_raw) = parts.next() {
                let fname = file_raw.trim_start_matches('*').rsplit('/').next().unwrap_or(file_raw);
                map.insert(fname.to_string(), first.to_ascii_lowercase());
            }
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranks_best_asset_per_os_and_ignores_checksums() {
        let raw = vec![
            ReleaseAssetInfo { name: "SHA256SUMS.txt".into(), download_url: "x".into(), size_bytes: 100, expected_sha256: String::new(), detected_platform: String::new(), match_score: 0, is_recommended: false },
            ReleaseAssetInfo { name: "App-1.0-win-x64-setup.exe".into(), download_url: "x".into(), size_bytes: 100, expected_sha256: String::new(), detected_platform: String::new(), match_score: 0, is_recommended: false },
            ReleaseAssetInfo { name: "App-1.0-macos-arm64.dmg".into(), download_url: "x".into(), size_bytes: 100, expected_sha256: String::new(), detected_platform: String::new(), match_score: 0, is_recommended: false },
            ReleaseAssetInfo { name: "App-1.0-linux-x86_64.AppImage".into(), download_url: "x".into(), size_bytes: 100, expected_sha256: String::new(), detected_platform: String::new(), match_score: 0, is_recommended: false },
            ReleaseAssetInfo { name: "App-1.0-android.apk".into(), download_url: "x".into(), size_bytes: 100, expected_sha256: String::new(), detected_platform: String::new(), match_score: 0, is_recommended: false },
        ];

        let mac = rank_assets(raw.clone(), "macos-arm64");
        assert!(mac[0].is_recommended && mac[0].name.ends_with(".dmg"));

        let win = rank_assets(raw.clone(), "windows-x64");
        assert!(win[0].is_recommended && win[0].name.ends_with(".exe"));

        let and = rank_assets(raw, "android");
        assert!(and[0].is_recommended && and[0].name.ends_with(".apk"));
    }

    #[test]
    fn parses_sha256sums_correctly() {
        let digest = "a".repeat(64);
        let parsed = parse_sha256_manifest_text(&format!("{digest}  dist/MyApp-mac.dmg\n"));
        assert_eq!(parsed.get("MyApp-mac.dmg").map(String::as_str), Some(digest.as_str()));
    }
}
