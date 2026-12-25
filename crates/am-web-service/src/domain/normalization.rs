use std::collections::HashSet;

use unicode_normalization::UnicodeNormalization;
use url::Url;
use uuid::Uuid;

pub(crate) const MAX_METADATA_URL_UTF16: usize = 2048;
const MAX_NAMESPACE_SEGMENT_LEN: usize = 128;

pub(crate) fn js_whitespace(character: char) -> bool {
    character == '\u{feff}' || (character != '\u{85}' && character.is_whitespace())
}

pub(crate) fn normalize_playlist_name(input: &str) -> String {
    let normalized: String = input.nfkc().collect();
    normalized
        .split(js_whitespace)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn normalize_playlist_name_key(input: &str) -> String {
    normalize_playlist_name(input).to_lowercase()
}

pub(crate) fn normalize_playlist_description(input: &str) -> String {
    let normalized: String = input.nfkc().collect();
    normalized.trim_matches(js_whitespace).to_owned()
}

pub(crate) fn utf16_len(input: &str) -> usize {
    input.encode_utf16().count()
}

pub(crate) fn truncate_utf16(input: &str, max_units: usize) -> String {
    let mut out = String::new();
    let mut units = 0;
    for ch in input.chars() {
        let len = ch.len_utf16();
        if units + len > max_units {
            break;
        }
        out.push(ch);
        units += len;
    }
    out
}

pub(crate) fn disambiguate_playlist_name(
    base_name: &str,
    existing_keys: &HashSet<String>,
    max_utf16: usize,
) -> Option<(String, String)> {
    let base_key = base_name.to_lowercase();
    if !existing_keys.contains(&base_key) {
        return Some((base_name.to_owned(), base_key));
    }
    for index in 2..=10_000_usize {
        let suffix = format!(" ({index})");
        let suffix_units = utf16_len(&suffix);
        if suffix_units >= max_utf16 {
            return None;
        }
        let prefix = truncate_utf16(base_name, max_utf16 - suffix_units);
        let candidate = normalize_playlist_name(&format!("{prefix}{suffix}"));
        if candidate.is_empty() || utf16_len(&candidate) > max_utf16 {
            continue;
        }
        let key = candidate.to_lowercase();
        if !existing_keys.contains(&key) {
            return Some((candidate, key));
        }
    }
    None
}

/// Validates HTTP(S) or protocol-relative metadata URLs matching `@any-music/core`.
/// Rejects blob/data/file/javascript URLs, whitespace, backslashes, and embedded credentials.
pub(crate) fn is_valid_metadata_url(input: &str) -> bool {
    if input.is_empty()
        || utf16_len(input) > MAX_METADATA_URL_UTF16
        || input
            .chars()
            .any(|ch| ch.is_whitespace() || ch == '\\' || ch.is_control())
    {
        return false;
    }
    let candidate = if input.starts_with("//") {
        format!("https:{input}")
    } else {
        input.to_owned()
    };
    let Ok(url) = Url::parse(&candidate) else {
        return false;
    };
    if url.scheme() != "http" && url.scheme() != "https" {
        return false;
    }
    if !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    !host.is_empty() && !host.contains('@')
}

pub(crate) fn is_valid_uuid(input: &str) -> bool {
    input.len() == 36 && Uuid::parse_str(input).is_ok()
}

pub(crate) fn is_valid_cover_id(input: &str) -> bool {
    let Some(suffix) = input.strip_prefix("playlist-cover:") else {
        return false;
    };
    suffix.len() == 36
        && suffix
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f' | b'-'))
}

pub(crate) fn is_valid_namespace_segment(input: &str) -> bool {
    !input.is_empty()
        && input.len() <= MAX_NAMESPACE_SEGMENT_LEN
        && !input.contains("..")
        && input
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':'))
}

pub(crate) fn is_valid_stable_id(input: &str, max_utf16: usize) -> bool {
    !input.is_empty()
        && input.trim() == input
        && utf16_len(input) <= max_utf16
        && !input.chars().any(char::is_control)
}
