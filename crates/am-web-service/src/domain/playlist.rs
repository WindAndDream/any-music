use std::collections::HashSet;

use serde::{Deserialize, Deserializer, Serialize};

use crate::domain::normalization::{
    is_valid_cover_id, is_valid_stable_id, normalize_playlist_description, normalize_playlist_name,
    utf16_len,
};

pub(crate) const MAX_PLAYLISTS_PER_OWNER: i64 = 1000;
pub(crate) const MAX_PLAYLIST_NAME_UTF16: usize = 80;
pub(crate) const MAX_PLAYLIST_DESCRIPTION_UTF16: usize = 500;
pub(crate) const MAX_TRACKS_PER_PLAYLIST: usize = 5000;
const MAX_PLAYLIST_ID_UTF16: usize = 128;
const MAX_TRACK_ID_UTF16: usize = 255;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CreatePlaylistInput {
    name: String,
    #[serde(default)]
    description: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ValidatedNewPlaylist {
    pub(crate) name: String,
    pub(crate) name_normalized: String,
    pub(crate) description: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct UpdatePlaylistInput {
    #[serde(default)]
    name: Option<String>,
    #[serde(default, deserialize_with = "deserialize_optional_nullable_string")]
    description: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_optional_nullable_string")]
    cover_id: Option<Option<String>>,
    #[serde(default)]
    expected_revision: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ValidatedPlaylistPatch {
    pub(crate) name: Option<(String, String)>,
    pub(crate) description: Option<Option<String>>,
    pub(crate) cover_id: Option<Option<String>>,
    pub(crate) expected_revision: Option<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct UpdatePlaylistTracksInput {
    track_ids: Vec<String>,
    #[serde(default)]
    expected_revision: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ValidatedPlaylistTracks {
    pub(crate) track_ids: Vec<String>,
    pub(crate) expected_revision: Option<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ReorderPlaylistsInput {
    playlist_ids: Vec<String>,
    #[serde(default)]
    expected_library_revision: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ValidatedPlaylistOrder {
    pub(crate) playlist_ids: Vec<String>,
    pub(crate) expected_library_revision: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PlaylistValidationError {
    EmptyName,
    NameTooLong,
    DescriptionTooLong,
    InvalidCoverId,
    EmptyPatch,
    InvalidRevision,
    InvalidPlaylistId,
    InvalidTrackId,
    DuplicateTrackId,
    DuplicatePlaylistId,
    TrackLimitExceeded,
    PlaylistLimitExceeded,
}

impl PlaylistValidationError {
    pub(crate) fn message(self) -> &'static str {
        match self {
            Self::EmptyName => "歌单名称不能为空。",
            Self::NameTooLong => "歌单名称不能超过 80 个字符。",
            Self::DescriptionTooLong => "歌单简介不能超过 500 字。",
            Self::InvalidCoverId => "歌单封面标识无效。",
            Self::EmptyPatch => "请至少提供一项需要更新的歌单字段。",
            Self::InvalidRevision => "版本号必须为正整数。",
            Self::InvalidPlaylistId => "歌单标识无效。",
            Self::InvalidTrackId => "曲目标识无效。",
            Self::DuplicateTrackId => "歌单曲目列表包含重复曲目。",
            Self::DuplicatePlaylistId => "歌单排序列表包含重复标识。",
            Self::TrackLimitExceeded => "已达到允许的数量或大小上限。",
            Self::PlaylistLimitExceeded => "已达到允许的数量或大小上限。",
        }
    }

    pub(crate) fn is_limit(self) -> bool {
        matches!(self, Self::TrackLimitExceeded | Self::PlaylistLimitExceeded)
    }
}

pub(crate) fn validate_playlist_id(id: &str) -> Result<(), PlaylistValidationError> {
    if is_valid_stable_id(id, MAX_PLAYLIST_ID_UTF16) && id != "order" {
        Ok(())
    } else {
        Err(PlaylistValidationError::InvalidPlaylistId)
    }
}

impl ValidatedNewPlaylist {
    pub(crate) fn try_from_input(
        input: CreatePlaylistInput,
    ) -> Result<Self, PlaylistValidationError> {
        let name = normalize_playlist_name(&input.name);
        if name.is_empty() {
            return Err(PlaylistValidationError::EmptyName);
        }
        if utf16_len(&name) > MAX_PLAYLIST_NAME_UTF16 {
            return Err(PlaylistValidationError::NameTooLong);
        }
        let description = normalize_playlist_description(&input.description);
        if utf16_len(&description) > MAX_PLAYLIST_DESCRIPTION_UTF16 {
            return Err(PlaylistValidationError::DescriptionTooLong);
        }
        let name_normalized = name.to_lowercase();
        Ok(Self {
            name,
            name_normalized,
            description: (!description.is_empty()).then_some(description),
        })
    }
}

impl ValidatedPlaylistPatch {
    pub(crate) fn try_from_input(
        input: UpdatePlaylistInput,
    ) -> Result<Self, PlaylistValidationError> {
        if let Some(rev) = input.expected_revision
            && rev < 1
        {
            return Err(PlaylistValidationError::InvalidRevision);
        }

        let name = match input.name {
            Some(raw) => {
                let normalized = normalize_playlist_name(&raw);
                if normalized.is_empty() {
                    return Err(PlaylistValidationError::EmptyName);
                }
                if utf16_len(&normalized) > MAX_PLAYLIST_NAME_UTF16 {
                    return Err(PlaylistValidationError::NameTooLong);
                }
                let key = normalized.to_lowercase();
                Some((normalized, key))
            }
            None => None,
        };

        let description = match input.description {
            Some(Some(raw)) => {
                let normalized = normalize_playlist_description(&raw);
                if utf16_len(&normalized) > MAX_PLAYLIST_DESCRIPTION_UTF16 {
                    return Err(PlaylistValidationError::DescriptionTooLong);
                }
                Some((!normalized.is_empty()).then_some(normalized))
            }
            Some(None) => Some(None),
            None => None,
        };

        let cover_id = match input.cover_id {
            Some(Some(raw)) => {
                let trimmed = raw.trim();
                if trimmed.is_empty() {
                    Some(None)
                } else if is_valid_cover_id(trimmed) {
                    Some(Some(trimmed.to_owned()))
                } else {
                    return Err(PlaylistValidationError::InvalidCoverId);
                }
            }
            Some(None) => Some(None),
            None => None,
        };

        if name.is_none() && description.is_none() && cover_id.is_none() {
            return Err(PlaylistValidationError::EmptyPatch);
        }

        Ok(Self {
            name,
            description,
            cover_id,
            expected_revision: input.expected_revision,
        })
    }
}

impl ValidatedPlaylistTracks {
    pub(crate) fn try_from_input(
        input: UpdatePlaylistTracksInput,
    ) -> Result<Self, PlaylistValidationError> {
        if let Some(rev) = input.expected_revision
            && rev < 1
        {
            return Err(PlaylistValidationError::InvalidRevision);
        }
        if input.track_ids.len() > MAX_TRACKS_PER_PLAYLIST {
            return Err(PlaylistValidationError::TrackLimitExceeded);
        }
        let mut seen = HashSet::with_capacity(input.track_ids.len());
        for track_id in &input.track_ids {
            if !is_valid_stable_id(track_id, MAX_TRACK_ID_UTF16) {
                return Err(PlaylistValidationError::InvalidTrackId);
            }
            if !seen.insert(track_id.as_str()) {
                return Err(PlaylistValidationError::DuplicateTrackId);
            }
        }
        Ok(Self {
            track_ids: input.track_ids,
            expected_revision: input.expected_revision,
        })
    }
}

impl ValidatedPlaylistOrder {
    pub(crate) fn try_from_input(
        input: ReorderPlaylistsInput,
    ) -> Result<Self, PlaylistValidationError> {
        if let Some(rev) = input.expected_library_revision
            && rev < 1
        {
            return Err(PlaylistValidationError::InvalidRevision);
        }
        if input.playlist_ids.len() > MAX_PLAYLISTS_PER_OWNER as usize {
            return Err(PlaylistValidationError::PlaylistLimitExceeded);
        }
        let mut seen = HashSet::with_capacity(input.playlist_ids.len());
        for id in &input.playlist_ids {
            validate_playlist_id(id)?;
            if !seen.insert(id.as_str()) {
                return Err(PlaylistValidationError::DuplicatePlaylistId);
            }
        }
        Ok(Self {
            playlist_ids: input.playlist_ids,
            expected_library_revision: input.expected_library_revision,
        })
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PlaylistSummary {
    pub(crate) id: String,
    pub(crate) name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) description: Option<String>,
    pub(crate) created_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PlaylistDetail {
    pub(crate) id: String,
    pub(crate) name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) cover_id: Option<String>,
    pub(crate) track_ids: Vec<String>,
    pub(crate) revision: i64,
    pub(crate) created_at_ms: i64,
    pub(crate) updated_at_ms: i64,
}

fn deserialize_optional_nullable_string<'de, D>(
    deserializer: D,
) -> Result<Option<Option<String>>, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(Some(Option::<String>::deserialize(deserializer)?))
}
