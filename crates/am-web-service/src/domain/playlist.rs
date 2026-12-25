use serde::{Deserialize, Serialize};

use crate::domain::normalization::{
    normalize_playlist_description, normalize_playlist_name, utf16_len,
};

pub(crate) const MAX_PLAYLISTS_PER_OWNER: i64 = 1000;
const MAX_PLAYLIST_NAME_UTF16: usize = 80;
const MAX_PLAYLIST_DESCRIPTION_UTF16: usize = 500;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PlaylistValidationError {
    EmptyName,
    NameTooLong,
    DescriptionTooLong,
}

impl PlaylistValidationError {
    pub(crate) fn message(self) -> &'static str {
        match self {
            Self::EmptyName => "歌单名称不能为空。",
            Self::NameTooLong => "歌单名称不能超过 80 个字符。",
            Self::DescriptionTooLong => "歌单简介不能超过 500 字。",
        }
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

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PlaylistSummary {
    pub(crate) id: String,
    pub(crate) name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) description: Option<String>,
    pub(crate) created_at_ms: i64,
}
