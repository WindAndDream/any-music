use axum::{
    Json,
    extract::{Path, State},
    http::Uri,
    response::{IntoResponse, Response},
};
use serde_json::json;

use crate::{
    config::SOURCE_GATEWAY_BODY_LIMIT_BYTES,
    error::ServiceError,
    http::{
        AppState,
        extractors::{AuthenticatedActor, BoundedJson},
    },
    source_gateway::{SourceResolveInput, SourceSearchInput},
};

pub(crate) async fn list_sources(
    State(state): State<AppState>,
    uri: Uri,
    AuthenticatedActor(actor): AuthenticatedActor,
) -> Result<Response, ServiceError> {
    if uri.query().is_some() {
        return Err(ServiceError::NotFound);
    }
    let sources = state.sources.list_sources(&actor)?;
    Ok(Json(json!({ "sources": sources })).into_response())
}

pub(crate) async fn search_source(
    State(state): State<AppState>,
    Path(source_id): Path<String>,
    uri: Uri,
    AuthenticatedActor(actor): AuthenticatedActor,
    BoundedJson(input): BoundedJson<SourceSearchInput, SOURCE_GATEWAY_BODY_LIMIT_BYTES>,
) -> Result<Response, ServiceError> {
    if uri.query().is_some() {
        return Err(ServiceError::NotFound);
    }
    let page = state.sources.search(&actor, &source_id, input).await?;
    Ok(Json(page).into_response())
}

pub(crate) async fn resolve_source_media(
    State(state): State<AppState>,
    Path(source_id): Path<String>,
    uri: Uri,
    AuthenticatedActor(actor): AuthenticatedActor,
    BoundedJson(input): BoundedJson<SourceResolveInput, SOURCE_GATEWAY_BODY_LIMIT_BYTES>,
) -> Result<Response, ServiceError> {
    if uri.query().is_some() {
        return Err(ServiceError::NotFound);
    }
    let media = state
        .sources
        .resolve_media(&actor, &source_id, input)
        .await?;
    Ok(Json(json!({ "media": media })).into_response())
}
