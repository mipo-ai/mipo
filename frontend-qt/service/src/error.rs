use serde::Serialize;

#[derive(Debug, Serialize, thiserror::Error)]
#[error("{code}: {message}")]
pub struct HostError {
    pub code: String,
    pub message: String,
}

/// Scrubs internal backend URLs, raw IPv4 endpoints, and third-party hosting
/// domains/identifiers from user-visible error messages so client UI never
/// leaks infrastructure details.
pub fn sanitize_user_error(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;

    // 1. Strip any http:// or https:// URL tokens (including reqwest "for url (...)").
    while let Some(pos) = find_http_scheme(rest) {
        out.push_str(&rest[..pos]);
        let after = &rest[pos..];
        let end = after
            .find(|c: char| {
                c.is_whitespace() || matches!(c, ')' | ']' | '}' | '"' | '\'' | '<' | '>' | ',' | ';')
            })
            .unwrap_or(after.len());
        out.push_str("服务接口");
        rest = &after[end..];
    }
    out.push_str(rest);

    #[cfg(feature = "commercial-sync")]
    let extra_markers = crate::commercial_endpoints::extra_sanitized_domain_markers();
    #[cfg(not(feature = "commercial-sync"))]
    let extra_markers: &[&str] = &[];

    // 2. Redact bare infrastructure hostnames/tokens and raw IPv4 literals.
    let mut tokens: Vec<String> = Vec::new();
    for segment in out.split_whitespace() {
        let lower = segment.to_ascii_lowercase();
        if extra_markers.iter().any(|m| lower.contains(m))
            || lower.contains("mipo-ai/")
            || lower.contains("github.com")
            || lower.contains("githubusercontent")
        {
            tokens.push("服务端".to_owned());
        } else if looks_like_ipv4_endpoint(segment) {
            tokens.push("服务端".to_owned());
        } else {
            tokens.push(replace_case_insensitive(segment, "github", "云端服务"));
        }
    }
    tokens.join(" ")
}

fn find_http_scheme(s: &str) -> Option<usize> {
    let lower = s.to_ascii_lowercase();
    match (lower.find("https://"), lower.find("http://")) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

fn looks_like_ipv4_endpoint(token: &str) -> bool {
    let trimmed = token.trim_matches(|c: char| {
        matches!(c, '(' | ')' | '[' | ']' | '"' | '\'' | ',' | ';' | ':' | '.')
    });
    let host = trimmed.split(':').next().unwrap_or(trimmed);
    let mut parts = host.split('.');
    let mut count = 0usize;
    for part in &mut parts {
        if part.is_empty() || part.len() > 3 || !part.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        if part.parse::<u8>().is_err() {
            return false;
        }
        count += 1;
    }
    count == 4
}

fn replace_case_insensitive(input: &str, needle_lower: &str, replacement: &str) -> String {
    if needle_lower.is_empty() {
        return input.to_owned();
    }
    let lower = input.to_ascii_lowercase();
    if !lower.contains(needle_lower) {
        return input.to_owned();
    }
    let mut out = String::with_capacity(input.len());
    let mut idx = 0usize;
    while idx < input.len() {
        if lower[idx..].starts_with(needle_lower) {
            out.push_str(replacement);
            idx += needle_lower.len();
        } else if let Some(ch) = input[idx..].chars().next() {
            out.push(ch);
            idx += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

impl HostError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        let raw = message.into();
        Self {
            code: code.into(),
            message: sanitize_user_error(&raw),
        }
    }
}

impl From<reqwest::Error> for HostError {
    fn from(error: reqwest::Error) -> Self {
        let clean = if error.is_timeout() {
            "请求超时，请检查网络后重试".to_owned()
        } else if error.is_connect() {
            "无法连接到服务，请检查网络后重试".to_owned()
        } else {
            sanitize_user_error(&error.to_string())
        };
        Self::new("NETWORK_ERROR", clean)
    }
}

impl From<serde_json::Error> for HostError {
    fn from(error: serde_json::Error) -> Self {
        Self::new("JSON_ERROR", error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_user_error_redacts_urls_domains_ips_and_github() {
        let raw = "error sending request for url (https://api.example.invalid/v1/me) and https://cdn.example.invalid/v1/me: connect 198.51.100.60:8790 via GitHub mipo-ai/mipo";
        let clean = sanitize_user_error(raw);
        assert!(!clean.contains("example.invalid"), "leaked domain: {clean}");
        assert!(!clean.contains("cdn."), "leaked cn domain: {clean}");
        assert!(!clean.contains("198.51"), "leaked ip: {clean}");
        assert!(!clean.contains("mipo-ai"), "leaked repo: {clean}");
        assert!(!clean.to_ascii_lowercase().contains("github"), "leaked github: {clean}");
        assert!(!clean.contains("https://"), "leaked url: {clean}");
    }
}
