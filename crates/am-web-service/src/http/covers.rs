use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, HeaderValue, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use serde_json::json;

use crate::{
    config::{COVER_BODY_LIMIT_BYTES, COVER_RETAIN_BODY_LIMIT_BYTES},
    domain::cover::RetainCoversInput,
    error::ServiceError,
    http::{
        AppState,
        extractors::{AuthenticatedActor, BoundedBytes, BoundedJson, if_none_match_matches},
    },
};

pub(crate) async fn upload_cover(
    State(state): State<AppState>,
    uri: Uri,
    headers: HeaderMap,
    AuthenticatedActor(actor): AuthenticatedActor,
    BoundedBytes(bytes): BoundedBytes<COVER_BODY_LIMIT_BYTES>,
) -> Result<Response, ServiceError> {
    if uri.query().is_some() {
        return Err(ServiceError::NotFound);
    }
    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok());
    let cover = state.covers.upload(&actor, content_type, bytes).await?;
    let etag = cover_etag(&cover.sha256);
    let mut response = (StatusCode::CREATED, Json(json!({ "cover": cover }))).into_response();
    response.headers_mut().insert(header::ETAG, etag);
    Ok(response)
}

pub(crate) async fn get_cover(
    State(state): State<AppState>,
    Path(cover_id): Path<String>,
    uri: Uri,
    headers: HeaderMap,
    AuthenticatedActor(actor): AuthenticatedActor,
) -> Result<Response, ServiceError> {
    if uri.query().is_some() {
        return Err(ServiceError::NotFound);
    }
    let stored = state.covers.get(&actor, &cover_id).await?;
    let etag = cover_etag(&stored.metadata.sha256);
    if headers.contains_key(header::IF_NONE_MATCH) && if_none_match_matches(&headers, &etag) {
        let mut response = StatusCode::NOT_MODIFIED.into_response();
        response.headers_mut().insert(header::ETAG, etag);
        return Ok(response);
    }
    let content_type =
        HeaderValue::from_str(&stored.metadata.mime_type).map_err(|_| ServiceError::ReadFailed)?;
    let mut response = (StatusCode::OK, stored.data).into_response();
    response
        .headers_mut()
        .insert(header::CONTENT_TYPE, content_type);
    response.headers_mut().insert(header::ETAG, etag);
    Ok(response)
}

pub(crate) async fn delete_cover(
    State(state): State<AppState>,
    Path(cover_id): Path<String>,
    uri: Uri,
    AuthenticatedActor(actor): AuthenticatedActor,
) -> Result<Response, ServiceError> {
    if uri.query().is_some() {
        return Err(ServiceError::NotFound);
    }
    state.covers.delete(&actor, &cover_id).await?;
    Ok(Json(json!({ "deletedCoverId": cover_id })).into_response())
}

pub(crate) async fn retain_covers(
    State(state): State<AppState>,
    uri: Uri,
    AuthenticatedActor(actor): AuthenticatedActor,
    BoundedJson(input): BoundedJson<RetainCoversInput, COVER_RETAIN_BODY_LIMIT_BYTES>,
) -> Result<Response, ServiceError> {
    if uri.query().is_some() {
        return Err(ServiceError::NotFound);
    }
    let removed_count = state.covers.retain(&actor, input).await?;
    Ok(Json(json!({ "removedCount": removed_count })).into_response())
}

fn cover_etag(sha256: &str) -> HeaderValue {
    HeaderValue::from_str(&format!("\"sha256-{sha256}\"")).expect("hex sha256 ETag is valid ASCII")
}
