use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::domain::normalization::is_valid_cover_id;

pub(crate) const MAX_COVER_BYTES: usize = 512 * 1024;
pub(crate) const MAX_COVERS_PER_OWNER: i64 = 200;
pub(crate) const MAX_COVER_TOTAL_BYTES_PER_OWNER: i64 = 8 * 1024 * 1024;
pub(crate) const MAX_RETAIN_COVER_IDS: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CoverMimeType {
    Jpeg,
    Png,
    Webp,
}

impl CoverMimeType {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Jpeg => "image/jpeg",
            Self::Png => "image/png",
            Self::Webp => "image/webp",
        }
    }

    pub(crate) fn from_content_type(raw: &str) -> Option<Self> {
        let media_type = raw.split(';').next()?.trim();
        if media_type.eq_ignore_ascii_case("image/jpeg") {
            Some(Self::Jpeg)
        } else if media_type.eq_ignore_ascii_case("image/png") {
            Some(Self::Png)
        } else if media_type.eq_ignore_ascii_case("image/webp") {
            Some(Self::Webp)
        } else {
            None
        }
    }

    pub(crate) fn sniff(bytes: &[u8]) -> Option<Self> {
        if bytes.len() >= 3 && bytes[0] == 0xff && bytes[1] == 0xd8 && bytes[2] == 0xff {
            return Some(Self::Jpeg);
        }
        if bytes.len() >= 8 && bytes[..8] == [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a] {
            return Some(Self::Png);
        }
        if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
            return Some(Self::Webp);
        }
        None
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CoverMetadata {
    pub(crate) cover_id: String,
    pub(crate) mime_type: String,
    pub(crate) size_bytes: usize,
    pub(crate) sha256: String,
    pub(crate) created_at_ms: i64,
}

#[derive(Debug, Clone)]
pub(crate) struct StoredCover {
    pub(crate) metadata: CoverMetadata,
    pub(crate) data: Vec<u8>,
}

#[derive(Debug, Clone)]
pub(crate) struct ValidatedCoverUpload {
    pub(crate) mime_type: CoverMimeType,
    pub(crate) sha256: String,
    pub(crate) data: Vec<u8>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct RetainCoversInput {
    pub(crate) cover_ids: Vec<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct ValidatedCoverRetain {
    pub(crate) cover_ids: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CoverValidationError {
    EmptyBody,
    TooLarge,
    UnsupportedMime,
    MimeMismatch,
    InvalidCoverId,
    TooManyRetainIds,
}

impl CoverValidationError {
    pub(crate) fn message(self) -> &'static str {
        match self {
            Self::EmptyBody => "封面图片内容不能为空。",
            Self::TooLarge => "已达到允许的数量或大小上限。",
            Self::UnsupportedMime => "封面图片仅支持 JPG、PNG 或 WebP 格式。",
            Self::MimeMismatch => "封面图片内容与声明的格式不匹配。",
            Self::InvalidCoverId => "歌单封面标识无效。",
            Self::TooManyRetainIds => "已达到允许的数量或大小上限。",
        }
    }

    pub(crate) fn is_limit(self) -> bool {
        matches!(self, Self::TooLarge | Self::TooManyRetainIds)
    }
}

pub(crate) fn validate_cover_id(cover_id: &str) -> Result<(), CoverValidationError> {
    if is_valid_cover_id(cover_id) {
        Ok(())
    } else {
        Err(CoverValidationError::InvalidCoverId)
    }
}

impl ValidatedCoverUpload {
    pub(crate) fn try_from_bytes(
        declared_content_type: Option<&str>,
        data: Vec<u8>,
    ) -> Result<Self, CoverValidationError> {
        if data.is_empty() {
            return Err(CoverValidationError::EmptyBody);
        }
        if data.len() > MAX_COVER_BYTES {
            return Err(CoverValidationError::TooLarge);
        }
        let declared = declared_content_type
            .and_then(CoverMimeType::from_content_type)
            .ok_or(CoverValidationError::UnsupportedMime)?;
        let sniffed = CoverMimeType::sniff(&data).ok_or(CoverValidationError::UnsupportedMime)?;
        if declared != sniffed {
            return Err(CoverValidationError::MimeMismatch);
        }
        let sha256 = sha256_hex(&data);
        Ok(Self {
            mime_type: sniffed,
            sha256,
            data,
        })
    }
}

impl ValidatedCoverRetain {
    pub(crate) fn try_from_input(input: RetainCoversInput) -> Result<Self, CoverValidationError> {
        if input.cover_ids.len() > MAX_RETAIN_COVER_IDS {
            return Err(CoverValidationError::TooManyRetainIds);
        }
        let mut deduped = Vec::with_capacity(input.cover_ids.len());
        let mut seen = HashSet::with_capacity(input.cover_ids.len());
        for id in input.cover_ids {
            validate_cover_id(&id)?;
            if seen.insert(id.clone()) {
                deduped.push(id);
            }
        }
        Ok(Self { cover_ids: deduped })
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}
