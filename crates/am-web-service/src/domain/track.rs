use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::domain::normalization::{
    is_valid_metadata_url, is_valid_stable_id, is_valid_uuid, normalize_playlist_name, utf16_len,
};

pub(crate) const MAX_TRACKS_PER_OWNER: i64 = 10_000;
pub(crate) const MAX_CUSTOM_SEGMENTS_PER_TRACK: usize = 256;
pub(crate) const MAX_TRACK_ID_UTF16: usize = 255;
const MAX_TRACK_TITLE_UTF16: usize = 500;
const MAX_TRACK_CUSTOM_NAME_UTF16: usize = 80;
const MAX_TRACK_DESCRIPTION_UTF16: usize = 4_000;
const MAX_ARTISTS_PER_TRACK: usize = 64;
const MAX_ARTIST_NAME_UTF16: usize = 200;
const MAX_ARTIST_ID_UTF16: usize = 500;
const MAX_SOURCE_TAGS_PER_TRACK: usize = 100;
const MAX_SOURCE_TAG_UTF16: usize = 100;
const MAX_PLUGIN_ID_UTF16: usize = 200;
const MAX_RESOURCE_ID_UTF16: usize = 500;
const MAX_PART_ID_UTF16: usize = 500;
const MAX_ACCOUNT_NAME_UTF16: usize = 80;
const MAX_USER_ID_UTF16: usize = 200;
const MAX_DISPLAY_NAME_UTF16: usize = 80;
const MAX_SOURCE_CREDITS_PER_CUSTOM: usize = 256;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum TrackMediaKind {
    Video,
    Audio,
    Custom,
}

impl TrackMediaKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Video => "video",
            Self::Audio => "audio",
            Self::Custom => "custom",
        }
    }

    pub(crate) fn from_db(value: &str) -> Option<Self> {
        match value {
            "video" => Some(Self::Video),
            "audio" => Some(Self::Audio),
            "custom" => Some(Self::Custom),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct TrackArtist {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) id: Option<String>,
    pub(crate) name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct TrackSourceReference {
    pub(crate) plugin_id: String,
    pub(crate) media_kind: TrackMediaKind,
    pub(crate) resource_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) part_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) page_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct TrackStatistics {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) play_count: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) danmaku_count: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) favorite_count: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) comment_count: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) like_count: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct TrackAcquisition {
    pub(crate) account_id: String,
    pub(crate) account_name: String,
    pub(crate) acquired_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Track {
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) artists: Vec<TrackArtist>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) artwork_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) duration_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) source_duration_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) published_at_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) description: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) source_tags: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) statistics: Option<TrackStatistics>,
    pub(crate) source: TrackSourceReference,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) acquisition: Option<TrackAcquisition>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct SegmentRecipe {
    pub(crate) source_track_id: String,
    pub(crate) start_ms: i64,
    pub(crate) end_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct LibraryUserProfile {
    pub(crate) id: String,
    pub(crate) display_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct CustomTrackSourceCredit {
    pub(crate) plugin_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) artist_id: Option<String>,
    pub(crate) artist_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct PublishedCustomTrackAsset {
    pub(crate) track_id: String,
    pub(crate) version: i64,
    pub(crate) recipe: Vec<SegmentRecipe>,
    pub(crate) creator: LibraryUserProfile,
    #[serde(default)]
    pub(crate) source_credits: Vec<CustomTrackSourceCredit>,
    pub(crate) created_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LibraryTrackRecord {
    pub(crate) track: Track,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) custom_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) favorited_at_ms: Option<i64>,
    pub(crate) added_at_ms: i64,
    pub(crate) updated_at_ms: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct CustomTrackInput {
    pub(crate) version: i64,
    pub(crate) recipe: Vec<SegmentRecipe>,
    pub(crate) creator: LibraryUserProfile,
    #[serde(default)]
    pub(crate) source_credits: Vec<CustomTrackSourceCredit>,
    pub(crate) created_at_ms: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct UpsertTrackInput {
    pub(crate) track: Track,
    #[serde(default)]
    pub(crate) custom_name: Option<String>,
    #[serde(default)]
    pub(crate) favorited_at_ms: Option<i64>,
    #[serde(default)]
    pub(crate) added_at_ms: Option<i64>,
    #[serde(default)]
    pub(crate) custom_track: Option<CustomTrackInput>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ValidatedTrackUpsert {
    pub(crate) track: Track,
    pub(crate) custom_name: Option<String>,
    pub(crate) favorited_at_ms: Option<i64>,
    pub(crate) added_at_ms: Option<i64>,
    pub(crate) custom_track: Option<PublishedCustomTrackAsset>,
}

pub(crate) fn validate_track_id(track_id: &str) -> Result<(), &'static str> {
    if is_valid_stable_id(track_id, MAX_TRACK_ID_UTF16) {
        Ok(())
    } else {
        Err("曲目标识无效。")
    }
}

pub(crate) fn validate_track(mut track: Track) -> Result<Track, &'static str> {
    validate_track_id(&track.id)?;
    if track.title.trim().is_empty() || utf16_len(&track.title) > MAX_TRACK_TITLE_UTF16 {
        return Err("曲目标题无效或超出长度上限。");
    }
    if track.artists.is_empty() || track.artists.len() > MAX_ARTISTS_PER_TRACK {
        return Err("曲目歌手列表无效或超出数量上限。");
    }
    for artist in &track.artists {
        if artist.name.trim().is_empty() || utf16_len(&artist.name) > MAX_ARTIST_NAME_UTF16 {
            return Err("曲目歌手名称无效。");
        }
        if let Some(id) = &artist.id
            && (id.trim().is_empty() || utf16_len(id) > MAX_ARTIST_ID_UTF16)
        {
            return Err("曲目歌手标识无效。");
        }
    }
    if let Some(url) = &track.artwork_url
        && !is_valid_metadata_url(url)
    {
        return Err("曲目封面地址无效。");
    }
    if track.duration_ms.is_some_and(|value| value < 0)
        || track.source_duration_ms.is_some_and(|value| value < 0)
    {
        return Err("曲目时长不能为负数。");
    }
    if let Some(description) = &track.description
        && utf16_len(description) > MAX_TRACK_DESCRIPTION_UTF16
    {
        return Err("曲目简介超出长度上限。");
    }
    if track.source_tags.len() > MAX_SOURCE_TAGS_PER_TRACK {
        return Err("曲目来源标签超出数量上限。");
    }
    for tag in &track.source_tags {
        if tag.trim().is_empty() || utf16_len(tag) > MAX_SOURCE_TAG_UTF16 {
            return Err("曲目来源标签无效。");
        }
    }
    if let Some(stats) = &track.statistics {
        for value in [
            stats.play_count,
            stats.danmaku_count,
            stats.favorite_count,
            stats.comment_count,
            stats.like_count,
        ] {
            if value.is_some_and(|v| v < 0) {
                return Err("曲目统计数值不能为负数。");
            }
        }
    }
    if !is_valid_stable_id(&track.source.plugin_id, MAX_PLUGIN_ID_UTF16)
        || !is_valid_stable_id(&track.source.resource_id, MAX_RESOURCE_ID_UTF16)
    {
        return Err("曲目来源标识无效。");
    }
    if let Some(part_id) = &track.source.part_id
        && (part_id.trim().is_empty() || utf16_len(part_id) > MAX_PART_ID_UTF16)
    {
        return Err("曲目分 P 标识无效。");
    }
    if let Some(page_url) = &track.source.page_url
        && !is_valid_metadata_url(page_url)
    {
        return Err("曲目来源页面地址无效。");
    }
    if let Some(acq) = &track.acquisition
        && (!is_valid_uuid(&acq.account_id)
            || acq.account_name.trim().is_empty()
            || utf16_len(&acq.account_name) > MAX_ACCOUNT_NAME_UTF16
            || acq.acquired_at_ms < 0)
    {
        return Err("曲目获取来源信息无效。");
    }
    // Preserve clean optional empty fields.
    if track
        .description
        .as_deref()
        .is_some_and(|value| value.is_empty())
    {
        track.description = None;
    }
    Ok(track)
}

pub(crate) fn validate_custom_track_asset(
    track_id: String,
    input: CustomTrackInput,
) -> Result<PublishedCustomTrackAsset, &'static str> {
    validate_track_id(&track_id)?;
    if input.version < 1 {
        return Err("自定义歌曲版本号无效。");
    }
    if input.created_at_ms < 0 {
        return Err("自定义歌曲创建时间无效。");
    }
    if input.recipe.is_empty() {
        return Err("自定义歌曲至少需要一个片段。");
    }
    if input.recipe.len() > MAX_CUSTOM_SEGMENTS_PER_TRACK {
        return Err("自定义歌曲片段数量超出上限。");
    }
    for segment in &input.recipe {
        validate_track_id(&segment.source_track_id)?;
        if segment.source_track_id == track_id {
            return Err("自定义歌曲存在循环引用。");
        }
        if segment.start_ms < 0 || segment.end_ms <= segment.start_ms {
            return Err("音频片段区间无效。");
        }
    }
    let creator_display = normalize_playlist_name(&input.creator.display_name);
    if !is_valid_stable_id(&input.creator.id, MAX_USER_ID_UTF16)
        || creator_display.is_empty()
        || utf16_len(&creator_display) > MAX_DISPLAY_NAME_UTF16
    {
        return Err("自定义歌曲创作者信息无效。");
    }
    if input.source_credits.len() > MAX_SOURCE_CREDITS_PER_CUSTOM {
        return Err("自定义歌曲来源署名数量超出上限。");
    }
    for credit in &input.source_credits {
        if !is_valid_stable_id(&credit.plugin_id, MAX_PLUGIN_ID_UTF16)
            || credit.artist_name.trim().is_empty()
            || utf16_len(&credit.artist_name) > MAX_ARTIST_NAME_UTF16
        {
            return Err("自定义歌曲来源署名无效。");
        }
        if let Some(artist_id) = &credit.artist_id
            && (artist_id.trim().is_empty() || utf16_len(artist_id) > MAX_ARTIST_ID_UTF16)
        {
            return Err("自定义歌曲来源署名歌手标识无效。");
        }
    }
    Ok(PublishedCustomTrackAsset {
        track_id,
        version: input.version,
        recipe: input.recipe,
        creator: LibraryUserProfile {
            id: input.creator.id,
            display_name: creator_display,
        },
        source_credits: input.source_credits,
        created_at_ms: input.created_at_ms,
    })
}

pub(crate) fn normalize_custom_track_name(
    input: Option<String>,
) -> Result<Option<String>, &'static str> {
    let Some(raw) = input else {
        return Ok(None);
    };
    let normalized = normalize_playlist_name(&raw);
    if utf16_len(&normalized) > MAX_TRACK_CUSTOM_NAME_UTF16 {
        return Err("自定义名称不能超过 80 个字符。");
    }
    Ok((!normalized.is_empty()).then_some(normalized))
}

impl ValidatedTrackUpsert {
    pub(crate) fn try_from_input(
        path_track_id: &str,
        input: UpsertTrackInput,
    ) -> Result<Self, &'static str> {
        validate_track_id(path_track_id)?;
        if input.track.id != path_track_id {
            return Err("路径中的曲目标识与正文不一致。");
        }
        Self::try_from_record(input)
    }

    pub(crate) fn try_from_record(input: UpsertTrackInput) -> Result<Self, &'static str> {
        let track = validate_track(input.track)?;
        let custom_name = normalize_custom_track_name(input.custom_name)?;
        if input.favorited_at_ms.is_some_and(|value| value < 0) {
            return Err("收藏时间不能为负数。");
        }
        if input.added_at_ms.is_some_and(|value| value < 0) {
            return Err("添加时间不能为负数。");
        }
        let custom_track = match (track.source.media_kind, input.custom_track) {
            (TrackMediaKind::Custom, Some(custom_input)) => {
                Some(validate_custom_track_asset(track.id.clone(), custom_input)?)
            }
            (TrackMediaKind::Custom, None) => {
                return Err("自定义歌曲必须提供配方定义。");
            }
            (_, Some(_)) => {
                return Err("仅自定义歌曲允许携带配方定义。");
            }
            (_, None) => None,
        };
        Ok(Self {
            track,
            custom_name,
            favorited_at_ms: input.favorited_at_ms,
            added_at_ms: input.added_at_ms,
            custom_track,
        })
    }
}

/// Checks that every segment source exists in `all_track_ids` and that no custom track graph has cycles.
pub(crate) fn validate_custom_track_graph(
    all_track_ids: &HashSet<String>,
    recipes: &HashMap<String, Vec<SegmentRecipe>>,
) -> Result<(), CustomGraphError> {
    for (custom_id, segments) in recipes {
        if !all_track_ids.contains(custom_id) {
            return Err(CustomGraphError::MissingSource);
        }
        for segment in segments {
            if !all_track_ids.contains(&segment.source_track_id) {
                return Err(CustomGraphError::MissingSource);
            }
        }
    }

    // 3-color DFS cycle detection (0 = unvisited, 1 = visiting, 2 = visited).
    let mut state: HashMap<&str, u8> = HashMap::with_capacity(recipes.len());
    for node in recipes.keys() {
        if state.get(node.as_str()).copied().unwrap_or(0) == 0
            && has_cycle(node.as_str(), recipes, &mut state)
        {
            return Err(CustomGraphError::CircularReference);
        }
    }
    Ok(())
}

fn has_cycle<'a>(
    node: &'a str,
    recipes: &'a HashMap<String, Vec<SegmentRecipe>>,
    state: &mut HashMap<&'a str, u8>,
) -> bool {
    state.insert(node, 1);
    if let Some(segments) = recipes.get(node) {
        for segment in segments {
            let next = segment.source_track_id.as_str();
            match state.get(next).copied().unwrap_or(0) {
                1 => return true,
                0 if recipes.contains_key(next) => {
                    if has_cycle(next, recipes, state) {
                        return true;
                    }
                }
                _ => {}
            }
        }
    }
    state.insert(node, 2);
    false
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CustomGraphError {
    MissingSource,
    CircularReference,
}
