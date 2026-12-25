use unicode_normalization::UnicodeNormalization;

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
