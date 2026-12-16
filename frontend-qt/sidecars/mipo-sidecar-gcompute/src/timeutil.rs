use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Howard Hinnant's civil-from-days algorithm (UTC).
pub fn unix_secs_to_parts(secs: i64) -> (i64, u32, u32, u32, u32, u32) {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400) as u32;
    let hour = rem / 3600;
    let minute = (rem % 3600) / 60;
    let second = rem % 60;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    (year, m as u32, d as u32, hour, minute, second)
}

pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = y - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let mp = if m > 2 { m - 3 } else { m + 9 } as u64;
    let doy = (153 * mp + 2) / 5 + (d as u64) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + (doe as i64) - 719_468
}

/// Minimal ISO-8601 parser (`YYYY-MM-DDTHH:MM:SS[Z|±HH:MM]`).
pub fn parse_iso8601_secs(s: &str) -> Option<i64> {
    let s = s.trim();
    if s.len() < 19 {
        return None;
    }
    let bytes = s.as_bytes();
    if bytes[4] != b'-' || bytes[7] != b'-' || (bytes[10] != b'T' && bytes[10] != b' ') {
        return None;
    }
    let y: i64 = s.get(0..4)?.parse().ok()?;
    let mo: u32 = s.get(5..7)?.parse().ok()?;
    let d: u32 = s.get(8..10)?.parse().ok()?;
    let h: i64 = s.get(11..13)?.parse().ok()?;
    let mi: i64 = s.get(14..16)?.parse().ok()?;
    let se: i64 = s.get(17..19)?.parse().ok()?;
    let mut ts = days_from_civil(y, mo, d) * 86_400 + h * 3600 + mi * 60 + se;

    // Optional fractional seconds and timezone offset
    let rest = &s[19..];
    let tz = if let Some(after_dot) = rest.strip_prefix('.') {
        let end = after_dot
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(after_dot.len());
        &after_dot[end..]
    } else {
        rest
    };
    if let Some(sign) = tz.bytes().next()
        && (sign == b'+' || sign == b'-')
        && tz.len() >= 6
    {
        let off_h: i64 = tz.get(1..3)?.parse().ok()?;
        let off_m: i64 = tz.get(4..6)?.parse().ok()?;
        let off = off_h * 3600 + off_m * 60;
        if sign == b'+' {
            ts -= off;
        } else {
            ts += off;
        }
    }
    Some(ts)
}

pub fn format_hms_bracket() -> String {
    let (_, _, _, h, m, s) = unix_secs_to_parts(now_secs());
    format!("[{h:02}:{m:02}:{s:02}] ")
}

pub fn format_hms() -> String {
    let (_, _, _, h, m, s) = unix_secs_to_parts(now_secs());
    format!("{h:02}:{m:02}:{s:02}")
}

pub fn format_ymd() -> String {
    let (y, mo, d, _, _, _) = unix_secs_to_parts(now_secs());
    format!("{y:04}-{mo:02}-{d:02}")
}

pub fn format_md_hms(secs: i64) -> String {
    let (_, mo, d, h, m, s) = unix_secs_to_parts(secs);
    format!("{mo:02}-{d:02} {h:02}:{m:02}:{s:02}")
}

pub fn format_ymd_hm(secs: i64) -> String {
    let (y, mo, d, h, m, _) = unix_secs_to_parts(secs);
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{m:02}")
}

pub fn format_file_ts() -> String {
    let (y, mo, d, h, m, s) = unix_secs_to_parts(now_secs());
    format!("{y:04}{mo:02}{d:02}_{h:02}{m:02}{s:02}")
}

pub fn generate_hex_token(bytes: usize) -> String {
    let mut out = String::with_capacity(bytes * 2);
    while out.len() < bytes * 2 {
        out.push_str(&uuid::Uuid::new_v4().simple().to_string());
    }
    out.truncate(bytes * 2);
    out
}
