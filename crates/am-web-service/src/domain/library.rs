use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::domain::{
    normalization::{
        is_valid_cover_id, is_valid_namespace_segment, is_valid_stable_id,
        normalize_playlist_description, normalize_playlist_name, utf16_len,
    },
    playlist::{
        MAX_PLAYLIST_DESCRIPTION_UTF16, MAX_PLAYLIST_NAME_UTF16, MAX_PLAYLISTS_PER_OWNER,
        MAX_TRACKS_PER_PLAYLIST, PlaylistDetail, validate_playlist_id,
    },
    track::{
        CustomTrackInput, LibraryTrackRecord, LibraryUserProfile, MAX_TRACKS_PER_OWNER,
        PublishedCustomTrackAsset, UpsertTrackInput, ValidatedTrackUpsert,
        validate_custom_track_asset, validate_track_id,
    },
};

pub(crate) const LOCAL_MUSIC_LIBRARY_SCHEMA_VERSION: i64 = 6;
pub(crate) const DEFAULT_DISPLAY_NAME: &str = "本地用户";
pub(crate) const MIN_HISTORY_LIMIT: i64 = 1;
pub(crate) const MAX_HISTORY_LIMIT: i64 = 500;
pub(crate) const MAX_NAMESPACE_KEYS_PER_OWNER: i64 = 200;
const MAX_DISPLAY_NAME_UTF16: usize = 80;
const MAX_HISTORY_ENTRY_ID_UTF16: usize = 128;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct LibrarySettings {
    pub(crate) history_limit: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PlaybackHistoryEntry {
    pub(crate) id: String,
    pub(crate) track_id: String,
    pub(crate) started_at_ms: i64,
    pub(crate) updated_at_ms: i64,
    pub(crate) position_ms: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) duration_ms: Option<i64>,
    pub(crate) completed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) completed_at_ms: Option<i64>,
    pub(crate) play_count: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) custom_track_version: Option<i64>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LibrarySnapshot {
    pub(crate) schema_version: i64,
    pub(crate) revision: i64,
    pub(crate) profile: LibraryUserProfile,
    pub(crate) settings: LibrarySettings,
    pub(crate) tracks: Vec<LibraryTrackRecord>,
    pub(crate) playlists: Vec<PlaylistDetail>,
    pub(crate) history: Vec<PlaybackHistoryEntry>,
    pub(crate) custom_tracks: Vec<PublishedCustomTrackAsset>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct UpsertHistoryInput {
    #[serde(default)]
    pub(crate) id: Option<String>,
    pub(crate) started_at_ms: i64,
    pub(crate) updated_at_ms: i64,
    pub(crate) position_ms: i64,
    #[serde(default)]
    pub(crate) duration_ms: Option<i64>,
    pub(crate) completed: bool,
    #[serde(default)]
    pub(crate) completed_at_ms: Option<i64>,
    #[serde(default)]
    pub(crate) play_count: Option<i64>,
    #[serde(default)]
    pub(crate) custom_track_version: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ValidatedHistoryUpsert {
    pub(crate) id: Option<String>,
    pub(crate) track_id: String,
    pub(crate) started_at_ms: i64,
    pub(crate) updated_at_ms: i64,
    pub(crate) position_ms: i64,
    pub(crate) duration_ms: Option<i64>,
    pub(crate) completed: bool,
    pub(crate) completed_at_ms: Option<i64>,
    pub(crate) play_count: i64,
    pub(crate) custom_track_version: Option<i64>,
}

impl ValidatedHistoryUpsert {
    pub(crate) fn try_from_input(
        track_id: &str,
        input: UpsertHistoryInput,
    ) -> Result<Self, &'static str> {
        validate_track_id(track_id)?;
        if let Some(id) = &input.id
            && !is_valid_stable_id(id, MAX_HISTORY_ENTRY_ID_UTF16)
        {
            return Err("播放历史标识无效。");
        }
        if input.started_at_ms < 0
            || input.updated_at_ms < 0
            || input.position_ms < 0
            || input.duration_ms.is_some_and(|v| v < 0)
            || input.completed_at_ms.is_some_and(|v| v < 0)
        {
            return Err("播放历史时间或进度不能为负数。");
        }
        let play_count = input.play_count.unwrap_or(1);
        if play_count < 1 {
            return Err("播放次数必须为正整数。");
        }
        if input.custom_track_version.is_some_and(|v| v < 1) {
            return Err("自定义歌曲版本号无效。");
        }
        Ok(Self {
            id: input.id,
            track_id: track_id.to_owned(),
            started_at_ms: input.started_at_ms,
            updated_at_ms: input.updated_at_ms,
            position_ms: input.position_ms,
            duration_ms: input.duration_ms,
            completed: input.completed,
            completed_at_ms: input.completed_at_ms,
            play_count,
            custom_track_version: input.custom_track_version,
        })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct UpdateSettingsInput {
    #[serde(default)]
    pub(crate) history_limit: Option<i64>,
    #[serde(default)]
    pub(crate) display_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ValidatedSettingsPatch {
    pub(crate) history_limit: Option<i64>,
    pub(crate) display_name: Option<String>,
}

impl ValidatedSettingsPatch {
    pub(crate) fn try_from_input(input: UpdateSettingsInput) -> Result<Self, &'static str> {
        if let Some(limit) = input.history_limit
            && !(MIN_HISTORY_LIMIT..=MAX_HISTORY_LIMIT).contains(&limit)
        {
            return Err("历史记录数量必须是 1 到 500 之间的整数。");
        }
        let display_name = match input.display_name {
            Some(raw) => {
                let normalized = normalize_playlist_name(&raw);
                if normalized.is_empty() {
                    return Err("用户名称不能为空。");
                }
                if utf16_len(&normalized) > MAX_DISPLAY_NAME_UTF16 {
                    return Err("用户名称不能超过 80 个字符。");
                }
                Some(normalized)
            }
            None => None,
        };
        if input.history_limit.is_none() && display_name.is_none() {
            return Err("请至少提供一项需要更新的设置。");
        }
        Ok(Self {
            history_limit: input.history_limit,
            display_name,
        })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ImportPlaylistInput {
    #[serde(default)]
    pub(crate) id: Option<String>,
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) description: Option<String>,
    #[serde(default)]
    pub(crate) cover_id: Option<String>,
    #[serde(default)]
    pub(crate) track_ids: Vec<String>,
    #[serde(default)]
    pub(crate) created_at_ms: Option<i64>,
    #[serde(default)]
    pub(crate) updated_at_ms: Option<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ImportHistoryInput {
    #[serde(default)]
    pub(crate) id: Option<String>,
    pub(crate) track_id: String,
    pub(crate) started_at_ms: i64,
    pub(crate) updated_at_ms: i64,
    pub(crate) position_ms: i64,
    #[serde(default)]
    pub(crate) duration_ms: Option<i64>,
    pub(crate) completed: bool,
    #[serde(default)]
    pub(crate) completed_at_ms: Option<i64>,
    #[serde(default)]
    pub(crate) play_count: Option<i64>,
    #[serde(default)]
    pub(crate) custom_track_version: Option<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ImportCustomTrackInput {
    pub(crate) track_id: String,
    pub(crate) version: i64,
    pub(crate) recipe: Vec<crate::domain::track::SegmentRecipe>,
    pub(crate) creator: LibraryUserProfile,
    #[serde(default)]
    pub(crate) source_credits: Vec<crate::domain::track::CustomTrackSourceCredit>,
    pub(crate) created_at_ms: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct LibraryImportInput {
    #[serde(default)]
    pub(crate) display_name: Option<String>,
    #[serde(default)]
    pub(crate) settings: Option<LibrarySettings>,
    #[serde(default)]
    pub(crate) tracks: Vec<UpsertTrackInput>,
    #[serde(default)]
    pub(crate) custom_tracks: Vec<ImportCustomTrackInput>,
    #[serde(default)]
    pub(crate) playlists: Vec<ImportPlaylistInput>,
    #[serde(default)]
    pub(crate) history: Vec<ImportHistoryInput>,
}

#[derive(Debug, Clone)]
pub(crate) struct ValidatedImportPlaylist {
    pub(crate) id: Option<String>,
    pub(crate) name: String,
    pub(crate) description: Option<String>,
    pub(crate) cover_id: Option<String>,
    pub(crate) track_ids: Vec<String>,
    pub(crate) created_at_ms: Option<i64>,
    pub(crate) updated_at_ms: Option<i64>,
}

#[derive(Debug, Clone)]
pub(crate) struct ValidatedLibraryImport {
    pub(crate) display_name: Option<String>,
    pub(crate) history_limit: Option<i64>,
    pub(crate) tracks: Vec<ValidatedTrackUpsert>,
    pub(crate) custom_tracks: Vec<PublishedCustomTrackAsset>,
    pub(crate) playlists: Vec<ValidatedImportPlaylist>,
    pub(crate) history: Vec<ValidatedHistoryUpsert>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LibraryImportCounts {
    pub(crate) tracks: usize,
    pub(crate) custom_tracks: usize,
    pub(crate) playlists: usize,
    pub(crate) history: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ImportValidationError {
    Invalid(&'static str),
    Limit,
}

impl ValidatedLibraryImport {
    pub(crate) fn try_from_input(input: LibraryImportInput) -> Result<Self, ImportValidationError> {
        let display_name = match input.display_name {
            Some(raw) => {
                let normalized = normalize_playlist_name(&raw);
                if normalized.is_empty() || utf16_len(&normalized) > MAX_DISPLAY_NAME_UTF16 {
                    return Err(ImportValidationError::Invalid(
                        "用户名称无效或超出长度上限。",
                    ));
                }
                Some(normalized)
            }
            None => None,
        };

        let history_limit = match input.settings {
            Some(settings) => {
                if !(MIN_HISTORY_LIMIT..=MAX_HISTORY_LIMIT).contains(&settings.history_limit) {
                    return Err(ImportValidationError::Invalid(
                        "历史记录数量必须是 1 到 500 之间的整数。",
                    ));
                }
                Some(settings.history_limit)
            }
            None => None,
        };

        if input.tracks.len() > MAX_TRACKS_PER_OWNER as usize {
            return Err(ImportValidationError::Limit);
        }
        if input.playlists.len() > MAX_PLAYLISTS_PER_OWNER as usize {
            return Err(ImportValidationError::Limit);
        }
        if input.history.len() > MAX_HISTORY_LIMIT as usize {
            return Err(ImportValidationError::Limit);
        }

        let mut custom_tracks = Vec::with_capacity(input.custom_tracks.len());
        let mut custom_ids = HashSet::with_capacity(input.custom_tracks.len());
        for raw_custom in input.custom_tracks {
            let asset = validate_custom_track_asset(
                raw_custom.track_id,
                CustomTrackInput {
                    version: raw_custom.version,
                    recipe: raw_custom.recipe,
                    creator: raw_custom.creator,
                    source_credits: raw_custom.source_credits,
                    created_at_ms: raw_custom.created_at_ms,
                },
            )
            .map_err(ImportValidationError::Invalid)?;
            if !custom_ids.insert(asset.track_id.clone()) {
                return Err(ImportValidationError::Invalid(
                    "导入数据包含重复的自定义歌曲定义。",
                ));
            }
            custom_tracks.push(asset);
        }

        let mut tracks = Vec::with_capacity(input.tracks.len());
        let mut track_ids = HashSet::with_capacity(input.tracks.len());
        for mut raw_track in input.tracks {
            // Allow custom track definitions to be passed either inline on `tracks[].customTrack`
            // or in top-level `customTracks[]` (matching LocalMusicLibrarySnapshot).
            let is_custom =
                raw_track.track.source.media_kind == crate::domain::track::TrackMediaKind::Custom;
            let inline_custom = raw_track.custom_track.take();
            if is_custom {
                if let Some(custom_input) = inline_custom {
                    let asset =
                        validate_custom_track_asset(raw_track.track.id.clone(), custom_input)
                            .map_err(ImportValidationError::Invalid)?;
                    if !custom_ids.insert(asset.track_id.clone()) {
                        return Err(ImportValidationError::Invalid(
                            "导入数据包含重复的自定义歌曲定义。",
                        ));
                    }
                    custom_tracks.push(asset);
                } else if !custom_ids.contains(&raw_track.track.id) {
                    return Err(ImportValidationError::Invalid(
                        "自定义歌曲必须提供配方定义。",
                    ));
                }
            } else if inline_custom.is_some() {
                return Err(ImportValidationError::Invalid(
                    "仅自定义歌曲允许携带配方定义。",
                ));
            }

            let validated_track = crate::domain::track::validate_track(raw_track.track)
                .map_err(ImportValidationError::Invalid)?;
            let custom_name =
                crate::domain::track::normalize_custom_track_name(raw_track.custom_name)
                    .map_err(ImportValidationError::Invalid)?;
            if raw_track.favorited_at_ms.is_some_and(|v| v < 0)
                || raw_track.added_at_ms.is_some_and(|v| v < 0)
            {
                return Err(ImportValidationError::Invalid("曲目时间戳不能为负数。"));
            }
            if !track_ids.insert(validated_track.id.clone()) {
                return Err(ImportValidationError::Invalid(
                    "导入数据包含重复的曲目标识。",
                ));
            }
            tracks.push(ValidatedTrackUpsert {
                track: validated_track,
                custom_name,
                favorited_at_ms: raw_track.favorited_at_ms,
                added_at_ms: raw_track.added_at_ms,
                custom_track: None,
            });
        }

        let mut playlists = Vec::with_capacity(input.playlists.len());
        for raw_playlist in input.playlists {
            if let Some(id) = &raw_playlist.id {
                validate_playlist_id(id)
                    .map_err(|error| ImportValidationError::Invalid(error.message()))?;
            }
            let name = normalize_playlist_name(&raw_playlist.name);
            if name.is_empty() {
                return Err(ImportValidationError::Invalid("歌单名称不能为空。"));
            }
            if utf16_len(&name) > MAX_PLAYLIST_NAME_UTF16 {
                return Err(ImportValidationError::Invalid(
                    "歌单名称不能超过 80 个字符。",
                ));
            }
            let description = match raw_playlist.description {
                Some(raw) => {
                    let normalized = normalize_playlist_description(&raw);
                    if utf16_len(&normalized) > MAX_PLAYLIST_DESCRIPTION_UTF16 {
                        return Err(ImportValidationError::Invalid("歌单简介不能超过 500 字。"));
                    }
                    (!normalized.is_empty()).then_some(normalized)
                }
                None => None,
            };
            let cover_id = match raw_playlist.cover_id {
                Some(raw) if !raw.trim().is_empty() => {
                    let trimmed = raw.trim();
                    if !is_valid_cover_id(trimmed) {
                        return Err(ImportValidationError::Invalid("歌单封面标识无效。"));
                    }
                    Some(trimmed.to_owned())
                }
                _ => None,
            };
            if raw_playlist.track_ids.len() > MAX_TRACKS_PER_PLAYLIST {
                return Err(ImportValidationError::Limit);
            }
            let mut seen_tracks = HashSet::with_capacity(raw_playlist.track_ids.len());
            for track_id in &raw_playlist.track_ids {
                validate_track_id(track_id).map_err(ImportValidationError::Invalid)?;
                if !seen_tracks.insert(track_id.as_str()) {
                    return Err(ImportValidationError::Invalid("歌单曲目列表包含重复曲目。"));
                }
            }
            if raw_playlist.created_at_ms.is_some_and(|v| v < 0)
                || raw_playlist.updated_at_ms.is_some_and(|v| v < 0)
            {
                return Err(ImportValidationError::Invalid("歌单时间戳不能为负数。"));
            }
            playlists.push(ValidatedImportPlaylist {
                id: raw_playlist.id,
                name,
                description,
                cover_id,
                track_ids: raw_playlist.track_ids,
                created_at_ms: raw_playlist.created_at_ms,
                updated_at_ms: raw_playlist.updated_at_ms,
            });
        }

        let mut history = Vec::with_capacity(input.history.len());
        for raw_entry in input.history {
            let entry = ValidatedHistoryUpsert::try_from_input(
                &raw_entry.track_id,
                UpsertHistoryInput {
                    id: raw_entry.id,
                    started_at_ms: raw_entry.started_at_ms,
                    updated_at_ms: raw_entry.updated_at_ms,
                    position_ms: raw_entry.position_ms,
                    duration_ms: raw_entry.duration_ms,
                    completed: raw_entry.completed,
                    completed_at_ms: raw_entry.completed_at_ms,
                    play_count: raw_entry.play_count,
                    custom_track_version: raw_entry.custom_track_version,
                },
            )
            .map_err(ImportValidationError::Invalid)?;
            history.push(entry);
        }

        Ok(Self {
            display_name,
            history_limit,
            tracks,
            custom_tracks,
            playlists,
            history,
        })
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NamespaceEntry {
    pub(crate) namespace: String,
    pub(crate) key: String,
    pub(crate) value: Value,
    pub(crate) revision: i64,
    pub(crate) updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NamespaceListItem {
    pub(crate) key: String,
    pub(crate) value: Value,
    pub(crate) revision: i64,
    pub(crate) updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NamespaceListResult {
    pub(crate) namespace: String,
    pub(crate) entries: Vec<NamespaceListItem>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct PutNamespaceInput {
    pub(crate) value: Value,
    #[serde(default)]
    pub(crate) expected_revision: Option<i64>,
}

#[derive(Debug, Clone)]
pub(crate) struct ValidatedNamespacePut {
    pub(crate) namespace: String,
    pub(crate) key: String,
    pub(crate) value_json: String,
    pub(crate) value: Value,
    pub(crate) expected_revision: Option<i64>,
}

pub(crate) fn validate_namespace_name(namespace: &str) -> Result<(), &'static str> {
    if is_valid_namespace_segment(namespace) {
        Ok(())
    } else {
        Err("命名空间名称无效。")
    }
}

pub(crate) fn validate_namespace_key(key: &str) -> Result<(), &'static str> {
    if is_valid_namespace_segment(key) {
        Ok(())
    } else {
        Err("命名空间键名无效。")
    }
}

impl ValidatedNamespacePut {
    pub(crate) fn try_from_input(
        namespace: &str,
        key: &str,
        input: PutNamespaceInput,
    ) -> Result<Self, &'static str> {
        validate_namespace_name(namespace)?;
        validate_namespace_key(key)?;
        if let Some(rev) = input.expected_revision
            && rev < 0
        {
            return Err("版本号不能为负数。");
        }
        let value_json = serde_json::to_string(&input.value).map_err(|_| "输入内容无效。")?;
        Ok(Self {
            namespace: namespace.to_owned(),
            key: key.to_owned(),
            value_json,
            value: input.value,
            expected_revision: input.expected_revision,
        })
    }
}
