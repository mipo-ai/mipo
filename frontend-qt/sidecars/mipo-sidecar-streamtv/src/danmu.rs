//! Real-time Danmu (bullet comment) XML/JSON parser, color mapper, and keyword filter engine.

use crate::state::DanmuSettings;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DanmuComment {
    pub time_sec: f64,
    pub mode: u8, // 1: scroll, 4: bottom, 5: top
    pub color: String,
    pub text: String,
}

const RAINBOW_PALETTE: &[&str] = &[
    "#FF6B6B", "#FFD166", "#06D6A0", "#4CC9F0", "#A78BFA", "#F472B6", "#38BDF8",
];

pub fn parse_danmu_xml(raw: &str) -> Vec<DanmuComment> {
    let mut out = Vec::new();
    let mut cursor = raw;
    while let Some(start) = cursor.find("<d ") {
        let rest = &cursor[start..];
        let Some(p_idx) = rest.find("p=\"") else {
            cursor = &rest[3..];
            continue;
        };
        let after_p = &rest[p_idx + 3..];
        let Some(p_end) = after_p.find('"') else {
            break;
        };
        let attrs: Vec<&str> = after_p[..p_end].split(',').collect();
        let Some(gt) = after_p[p_end..].find('>') else {
            break;
        };
        let content_start = p_end + gt + 1;
        let Some(close) = after_p[content_start..].find("</d>") else {
            break;
        };
        let text = decode_xml_entities(after_p[content_start..content_start + close].trim());
        cursor = &after_p[content_start + close + 4..];

        if text.is_empty() {
            continue;
        }
        let time_sec: f64 = attrs.first().and_then(|s| s.parse().ok()).unwrap_or(0.0);
        let mode: u8 = attrs.get(1).and_then(|s| s.parse().ok()).unwrap_or(1);
        let color_int: u32 = attrs.get(3).and_then(|s| s.parse().ok()).unwrap_or(0xFFFFFF);
        out.push(DanmuComment {
            time_sec,
            mode,
            color: format!("#{:06X}", color_int & 0x00FF_FFFF),
            text,
        });
    }
    out.sort_by(|a, b| a.time_sec.total_cmp(&b.time_sec));
    out
}

pub fn parse_danmu_json(raw: &str) -> Vec<DanmuComment> {
    let Ok(val) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    let Some(arr) = val.as_array().or_else(|| val.get("danmaku").and_then(Value::as_array)) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (idx, item) in arr.iter().enumerate() {
        if let Some(text) = item.get("text").and_then(Value::as_str) {
            let clean = text.trim();
            if clean.is_empty() {
                continue;
            }
            out.push(DanmuComment {
                time_sec: item.get("timeSec").or_else(|| item.get("time")).and_then(Value::as_f64).unwrap_or(idx as f64 * 0.5),
                mode: item.get("mode").and_then(Value::as_u64).unwrap_or(1) as u8,
                color: item.get("color").and_then(Value::as_str).unwrap_or("#FFFFFF").to_string(),
                text: clean.to_string(),
            });
        }
    }
    out.sort_by(|a, b| a.time_sec.total_cmp(&b.time_sec));
    out
}

pub fn apply_danmu_settings(comments: Vec<DanmuComment>, settings: &DanmuSettings) -> Vec<DanmuComment> {
    if !settings.enabled {
        return Vec::new();
    }
    comments
        .into_iter()
        .enumerate()
        .filter(|(_, c)| {
            let lower = c.text.to_ascii_lowercase();
            !settings
                .blocklist
                .iter()
                .map(|w| w.trim().to_ascii_lowercase())
                .filter(|w| !w.is_empty())
                .any(|w| lower.contains(&w))
        })
        .map(|(idx, mut c)| {
            match settings.color_mode.as_str() {
                "white" => c.color = "#FFFFFF".to_string(),
                "rainbow" => {
                    c.color = RAINBOW_PALETTE[idx % RAINBOW_PALETTE.len()].to_string();
                }
                _ => {}
            }
            c
        })
        .collect()
}

fn decode_xml_entities(input: &str) -> String {
    input
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_xml_danmu_applies_blocklist_and_color_mode() {
        let xml = r#"<i><d p="12.5,1,25,16711680">Awesome scene!</d><d p="15.0,1,25,65280">spoiler text</d></i>"#;
        let parsed = parse_danmu_xml(xml);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].color, "#FF0000");

        let settings = DanmuSettings {
            enabled: true,
            color_mode: "white".into(),
            blocklist: vec!["spoiler".into()],
            ..DanmuSettings::default()
        };
        let filtered = apply_danmu_settings(parsed, &settings);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].color, "#FFFFFF");
    }
}
