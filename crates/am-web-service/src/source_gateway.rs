use std::{collections::BTreeMap, future::Future, pin::Pin, sync::Arc, time::Duration};

use serde::{Deserialize, Serialize};
use tokio::time::timeout;

use crate::{
    auth::Actor,
    domain::{
        normalization::{
            is_valid_metadata_url, is_valid_namespace_segment, is_valid_stable_id,
            normalize_playlist_name, utf16_len,
        },
        track::{Track, validate_track},
    },
    error::ServiceError,
};

pub type GatewayFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Explicit per-provider resource and query budgets enforced by the read-only gateway.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SourceGatewayBudget {
    pub max_query_utf16: usize,
    pub max_page_size: u32,
    pub max_page_number: u32,
    pub max_response_bytes: usize,
    pub request_timeout_ms: u64,
}

impl Default for SourceGatewayBudget {
    fn default() -> Self {
        Self {
            max_query_utf16: 200,
            max_page_size: 50,
            max_page_number: 20,
            max_response_bytes: 256 * 1024,
            request_timeout_ms: 10_000,
        }
    }
}

impl SourceGatewayBudget {
    pub fn request_timeout(self) -> Duration {
        Duration::from_millis(self.request_timeout_ms.max(100))
    }
}

/// Read-only capabilities only: server source gateways never mutate user sessions, cookies, or libraries.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReadOnlySourceCapabilities {
    pub search: bool,
    pub resolve_media: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReadOnlySourceDescriptor {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub capabilities: ReadOnlySourceCapabilities,
    pub budget: SourceGatewayBudget,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceSearchQuery {
    pub query: String,
    pub page: u32,
    pub page_size: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GatewayTrackArtist {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GatewayTrackSource {
    pub plugin_id: String,
    pub media_kind: GatewayMediaKind,
    pub resource_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_url: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum GatewayMediaKind {
    Video,
    Audio,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GatewayTrack {
    pub id: String,
    pub title: String,
    pub artists: Vec<GatewayTrackArtist>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artwork_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub source_tags: Vec<String>,
    pub source: GatewayTrackSource,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SourceSearchPage {
    pub items: Vec<GatewayTrack>,
    pub page_number: u32,
    pub page_size: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<u64>,
    pub has_more: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum MediaLoadingStrategy {
    Eager,
    Range,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GatewayMediaQuality {
    pub id: String,
    pub label: String,
    pub rank: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bitrate: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub codec: Option<String>,
}

/// Ephemeral playback descriptor returned on demand; never persisted to the database.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SourceMediaResolution {
    pub url: String,
    #[serde(default)]
    pub backup_urls: Vec<String>,
    pub mime_type: String,
    pub quality: GatewayMediaQuality,
    pub available_qualities: Vec<GatewayMediaQuality>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<i64>,
    pub loading_strategy: MediaLoadingStrategy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceGatewayError {
    InvalidInput(&'static str),
    NotFound,
    UnsupportedOperation,
    RateLimited,
    Timeout,
    UpstreamFailed,
}

/// Extension port for future bounded, read-only server music sources.
pub trait ReadOnlySourceProvider: Send + Sync {
    fn descriptor(&self) -> &ReadOnlySourceDescriptor;

    fn search<'a>(
        &'a self,
        query: &'a SourceSearchQuery,
    ) -> GatewayFuture<'a, Result<SourceSearchPage, SourceGatewayError>>;

    fn resolve_media<'a>(
        &'a self,
        resource_id: &'a str,
        quality_id: Option<&'a str>,
    ) -> GatewayFuture<'a, Result<SourceMediaResolution, SourceGatewayError>>;
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct SourceSearchInput {
    query: String,
    #[serde(default)]
    page: Option<u32>,
    #[serde(default)]
    page_size: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct SourceResolveInput {
    resource_id: String,
    #[serde(default)]
    quality_id: Option<String>,
}

const MAX_RESOURCE_ID_UTF16: usize = 500;
const MAX_QUALITY_ID_UTF16: usize = 64;
const MAX_BACKUP_URLS: usize = 4;

/// Holds registered read-only server source providers. Empty by default so no third-party
/// network egress exists unless an operator/caller explicitly registers a bounded provider.
#[derive(Default, Clone)]
pub struct SourceGatewayRegistry {
    providers: Arc<BTreeMap<String, Arc<dyn ReadOnlySourceProvider>>>,
}

impl SourceGatewayRegistry {
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn from_providers(
        providers: impl IntoIterator<Item = Arc<dyn ReadOnlySourceProvider>>,
    ) -> Result<Self, &'static str> {
        let mut map = BTreeMap::new();
        for provider in providers {
            let desc = provider.descriptor();
            if !is_valid_namespace_segment(&desc.id) {
                return Err("Invalid source gateway descriptor id.");
            }
            if desc.name.trim().is_empty() || utf16_len(&desc.name) > 80 {
                return Err("Invalid source gateway descriptor name.");
            }
            if desc.budget.max_query_utf16 == 0
                || desc.budget.max_page_size == 0
                || desc.budget.max_page_number == 0
                || desc.budget.max_response_bytes == 0
                || desc.budget.request_timeout_ms == 0
            {
                return Err("Source gateway budget must be positive.");
            }
            if map.insert(desc.id.clone(), provider).is_some() {
                return Err("Duplicate source gateway provider id.");
            }
        }
        Ok(Self {
            providers: Arc::new(map),
        })
    }

    pub(crate) fn list_sources(
        &self,
        actor: &Actor,
    ) -> Result<Vec<ReadOnlySourceDescriptor>, ServiceError> {
        if !actor.can_read_library() {
            return Err(ServiceError::Forbidden);
        }
        Ok(self
            .providers
            .values()
            .map(|provider| provider.descriptor().clone())
            .collect())
    }

    pub(crate) async fn search(
        &self,
        actor: &Actor,
        source_id: &str,
        input: SourceSearchInput,
    ) -> Result<SourceSearchPage, ServiceError> {
        if !actor.can_read_library() {
            return Err(ServiceError::Forbidden);
        }
        let provider = self.resolve_provider(source_id)?;
        let desc = provider.descriptor();
        if !desc.capabilities.search {
            return Err(ServiceError::Invalid("该音乐源网关不支持搜索。"));
        }
        let query_text = normalize_playlist_name(&input.query);
        if query_text.is_empty() || utf16_len(&query_text) > desc.budget.max_query_utf16 {
            return Err(ServiceError::Invalid("搜索关键词无效或超出长度上限。"));
        }
        let page = input.page.unwrap_or(1);
        if page == 0 || page > desc.budget.max_page_number {
            return Err(ServiceError::Invalid("搜索页码超出允许范围。"));
        }
        let page_size = input.page_size.unwrap_or(desc.budget.max_page_size.min(20));
        if page_size == 0 || page_size > desc.budget.max_page_size {
            return Err(ServiceError::Invalid("每页曲目数超出允许范围。"));
        }

        let validated_query = SourceSearchQuery {
            query: query_text,
            page,
            page_size,
        };
        let result = timeout(
            desc.budget.request_timeout(),
            provider.search(&validated_query),
        )
        .await
        .map_err(|_| ServiceError::Timeout)?
        .map_err(map_gateway_error)?;

        validate_search_page(&desc.id, &desc.budget, &result)?;
        Ok(result)
    }

    pub(crate) async fn resolve_media(
        &self,
        actor: &Actor,
        source_id: &str,
        input: SourceResolveInput,
    ) -> Result<SourceMediaResolution, ServiceError> {
        if !actor.can_read_library() {
            return Err(ServiceError::Forbidden);
        }
        let provider = self.resolve_provider(source_id)?;
        let desc = provider.descriptor();
        if !desc.capabilities.resolve_media {
            return Err(ServiceError::Invalid("该音乐源网关不支持媒体解析。"));
        }
        if !is_valid_stable_id(&input.resource_id, MAX_RESOURCE_ID_UTF16) {
            return Err(ServiceError::Invalid("曲目资源标识无效。"));
        }
        if let Some(quality_id) = &input.quality_id
            && !is_valid_stable_id(quality_id, MAX_QUALITY_ID_UTF16)
        {
            return Err(ServiceError::Invalid("音质标识无效。"));
        }

        let resolution = timeout(
            desc.budget.request_timeout(),
            provider.resolve_media(&input.resource_id, input.quality_id.as_deref()),
        )
        .await
        .map_err(|_| ServiceError::Timeout)?
        .map_err(map_gateway_error)?;

        validate_media_resolution(&resolution)?;
        Ok(resolution)
    }

    fn resolve_provider(
        &self,
        source_id: &str,
    ) -> Result<Arc<dyn ReadOnlySourceProvider>, ServiceError> {
        if !is_valid_namespace_segment(source_id) {
            return Err(ServiceError::Invalid("音乐源标识无效。"));
        }
        self.providers
            .get(source_id)
            .cloned()
            .ok_or(ServiceError::NotFound)
    }
}

fn validate_search_page(
    expected_plugin_id: &str,
    budget: &SourceGatewayBudget,
    page: &SourceSearchPage,
) -> Result<(), ServiceError> {
    if page.items.len() > budget.max_page_size as usize {
        return Err(ServiceError::ReadFailed);
    }
    for item in &page.items {
        if item.source.plugin_id != expected_plugin_id {
            return Err(ServiceError::ReadFailed);
        }
        let domain_track = Track {
            id: item.id.clone(),
            title: item.title.clone(),
            artists: item
                .artists
                .iter()
                .map(|artist| crate::domain::track::TrackArtist {
                    id: artist.id.clone(),
                    name: artist.name.clone(),
                })
                .collect(),
            artwork_url: item.artwork_url.clone(),
            duration_ms: item.duration_ms,
            source_duration_ms: None,
            published_at_ms: None,
            description: item.description.clone(),
            source_tags: item.source_tags.clone(),
            statistics: None,
            source: crate::domain::track::TrackSourceReference {
                plugin_id: item.source.plugin_id.clone(),
                media_kind: match item.source.media_kind {
                    GatewayMediaKind::Video => crate::domain::track::TrackMediaKind::Video,
                    GatewayMediaKind::Audio => crate::domain::track::TrackMediaKind::Audio,
                },
                resource_id: item.source.resource_id.clone(),
                part_id: item.source.part_id.clone(),
                page_url: item.source.page_url.clone(),
            },
            acquisition: None,
        };
        validate_track(domain_track).map_err(|_| ServiceError::ReadFailed)?;
    }
    let serialized = serde_json::to_vec(page).map_err(|_| ServiceError::ReadFailed)?;
    if serialized.len() > budget.max_response_bytes {
        return Err(ServiceError::Limit);
    }
    Ok(())
}

fn validate_media_resolution(resolution: &SourceMediaResolution) -> Result<(), ServiceError> {
    if !is_valid_metadata_url(&resolution.url) {
        return Err(ServiceError::ReadFailed);
    }
    if resolution.backup_urls.len() > MAX_BACKUP_URLS {
        return Err(ServiceError::ReadFailed);
    }
    for url in &resolution.backup_urls {
        if !is_valid_metadata_url(url) {
            return Err(ServiceError::ReadFailed);
        }
    }
    if resolution.mime_type.trim().is_empty()
        || !resolution.mime_type.starts_with("audio/")
        || resolution.duration_ms.is_some_and(|v| v < 0)
        || resolution.available_qualities.is_empty()
        || !is_valid_stable_id(&resolution.quality.id, MAX_QUALITY_ID_UTF16)
    {
        return Err(ServiceError::ReadFailed);
    }
    Ok(())
}

fn map_gateway_error(error: SourceGatewayError) -> ServiceError {
    match error {
        SourceGatewayError::InvalidInput(message) => ServiceError::Invalid(message),
        SourceGatewayError::NotFound => ServiceError::NotFound,
        SourceGatewayError::UnsupportedOperation => {
            ServiceError::Invalid("当前音乐源网关不支持该只读操作。")
        }
        SourceGatewayError::RateLimited => ServiceError::Busy,
        SourceGatewayError::Timeout => ServiceError::Timeout,
        SourceGatewayError::UpstreamFailed => ServiceError::ReadFailed,
    }
}
