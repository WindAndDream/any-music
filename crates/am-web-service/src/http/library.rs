use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use serde_json::json;

use crate::{
    config::{
        HISTORY_BODY_LIMIT_BYTES, LIBRARY_IMPORT_BODY_LIMIT_BYTES, NAMESPACE_BODY_LIMIT_BYTES,
        PLAYLIST_BODY_LIMIT_BYTES, TRACK_BODY_LIMIT_BYTES,
    },
    domain::{
        library::{LibraryImportInput, PutNamespaceInput, UpdateSettingsInput, UpsertHistoryInput},
        track::UpsertTrackInput,
    },
    error::ServiceError,
    http::{
        AppState,
        extractors::{
            AuthenticatedActor, BoundedJson, if_none_match_matches, library_etag,
            parse_if_match_revision, revision_etag,
        },
    },
};

pub(crate) async fn get_library(
    State(state): State<AppState>,
    uri: Uri,
    headers: HeaderMap,
    AuthenticatedActor(actor): AuthenticatedActor,
) -> Result<Response, ServiceError> {
    if uri.query().is_some() {
        return Err(ServiceError::NotFound);
    }
    if headers.contains_key(header::IF_NONE_MATCH) {
        let revision = state.library.get_revision(&actor).await?;
        let etag = library_etag(revision);
        if if_none_match_matches(&headers, &etag) {
            let mut response = StatusCode::NOT_MODIFIED.into_response();
            response.headers_mut().insert(header::ETAG, etag);
            return Ok(response);
        }
    }
    let snapshot = state.library.get_snapshot(&actor).await?;
    let etag = library_etag(snapshot.revision);
    let mut response = Json(snapshot).into_response();
    response.headers_mut().insert(header::ETAG, etag);
    Ok(response)
}

pub(crate) async fn upsert_track(
    State(state): State<AppState>,
    Path(track_id): Path<String>,
    uri: Uri,
    AuthenticatedActor(actor): AuthenticatedActor,
    BoundedJson(input): BoundedJson<UpsertTrackInput, TRACK_BODY_LIMIT_BYTES>,
) -> Result<Response, ServiceError> {
    if uri.query().is_some() {
        return Err(ServiceError::NotFound);
    }
    let (record, custom_track, library_revision) =
        state.library.upsert_track(&actor, &track_id, input).await?;
    let mut body = json!({
        "track": record,
        "libraryRevision": library_revision,
    });
    if let Some(asset) = custom_track {
        body["customTrack"] = serde_json::to_value(asset).map_err(|_| ServiceError::WriteFailed)?;
    }
    Ok(Json(body).into_response())
}

pub(crate) async fn delete_track(
    State(state): State<AppState>,
    Path(track_id): Path<String>,
    uri: Uri,
    AuthenticatedActor(actor): AuthenticatedActor,
) -> Result<Response, ServiceError> {
    if uri.query().is_some() {
        return Err(ServiceError::NotFound);
    }
    let library_revision = state.library.delete_track(&actor, &track_id).await?;
    Ok(Json(json!({
        "deletedTrackId": track_id,
        "libraryRevision": library_revision,
    }))
    .into_response())
}

pub(crate) async fn import_library(
    State(state): State<AppState>,
    uri: Uri,
    AuthenticatedActor(actor): AuthenticatedActor,
    BoundedJson(input): BoundedJson<LibraryImportInput, LIBRARY_IMPORT_BODY_LIMIT_BYTES>,
) -> Result<Response, ServiceError> {
    if uri.query().is_some() {
        return Err(ServiceError::NotFound);
    }
    let (imported, library_revision) = state.library.import_library(&actor, input).await?;
    Ok(Json(json!({
        "imported": imported,
        "libraryRevision": library_revision,
    }))
    .into_response())
}

pub(crate) async fn upsert_history(
    State(state): State<AppState>,
    Path(track_id): Path<String>,
    uri: Uri,
    AuthenticatedActor(actor): AuthenticatedActor,
    BoundedJson(input): BoundedJson<UpsertHistoryInput, HISTORY_BODY_LIMIT_BYTES>,
) -> Result<Response, ServiceError> {
    if uri.query().is_some() {
        return Err(ServiceError::NotFound);
    }
    let (entry, library_revision) = state
        .library
        .upsert_history(&actor, &track_id, input)
        .await?;
    Ok(Json(json!({
        "entry": entry,
        "libraryRevision": library_revision,
    }))
    .into_response())
}

pub(crate) async fn clear_history(
    State(state): State<AppState>,
    uri: Uri,
    AuthenticatedActor(actor): AuthenticatedActor,
) -> Result<Response, ServiceError> {
    if uri.query().is_some() {
        return Err(ServiceError::NotFound);
    }
    let (cleared, library_revision) = state.library.clear_history(&actor).await?;
    Ok(Json(json!({
        "cleared": cleared,
        "libraryRevision": library_revision,
    }))
    .into_response())
}

pub(crate) async fn update_settings(
    State(state): State<AppState>,
    uri: Uri,
    AuthenticatedActor(actor): AuthenticatedActor,
    BoundedJson(input): BoundedJson<UpdateSettingsInput, PLAYLIST_BODY_LIMIT_BYTES>,
) -> Result<Response, ServiceError> {
    if uri.query().is_some() {
        return Err(ServiceError::NotFound);
    }
    let (profile, settings, library_revision) =
        state.library.update_settings(&actor, input).await?;
    Ok(Json(json!({
        "profile": profile,
        "settings": settings,
        "libraryRevision": library_revision,
    }))
    .into_response())
}

pub(crate) async fn list_namespace(
    State(state): State<AppState>,
    Path(namespace): Path<String>,
    uri: Uri,
    AuthenticatedActor(actor): AuthenticatedActor,
) -> Result<Response, ServiceError> {
    if uri.query().is_some() {
        return Err(ServiceError::NotFound);
    }
    let result = state.library.list_namespace(&actor, &namespace).await?;
    Ok(Json(result).into_response())
}

pub(crate) async fn get_namespace_entry(
    State(state): State<AppState>,
    Path((namespace, key)): Path<(String, String)>,
    uri: Uri,
    AuthenticatedActor(actor): AuthenticatedActor,
) -> Result<Response, ServiceError> {
    if uri.query().is_some() {
        return Err(ServiceError::NotFound);
    }
    let entry = state
        .library
        .get_namespace_entry(&actor, &namespace, &key)
        .await?;
    let etag = revision_etag(entry.revision);
    let mut response = Json(entry).into_response();
    response.headers_mut().insert(header::ETAG, etag);
    Ok(response)
}

pub(crate) async fn put_namespace_entry(
    State(state): State<AppState>,
    Path((namespace, key)): Path<(String, String)>,
    uri: Uri,
    AuthenticatedActor(actor): AuthenticatedActor,
    BoundedJson(input): BoundedJson<PutNamespaceInput, NAMESPACE_BODY_LIMIT_BYTES>,
) -> Result<Response, ServiceError> {
    if uri.query().is_some() {
        return Err(ServiceError::NotFound);
    }
    let entry = state
        .library
        .put_namespace_entry(&actor, &namespace, &key, input)
        .await?;
    let etag = revision_etag(entry.revision);
    let mut response = Json(entry).into_response();
    response.headers_mut().insert(header::ETAG, etag);
    Ok(response)
}

pub(crate) async fn delete_namespace_entry(
    State(state): State<AppState>,
    Path((namespace, key)): Path<(String, String)>,
    uri: Uri,
    headers: HeaderMap,
    AuthenticatedActor(actor): AuthenticatedActor,
) -> Result<Response, ServiceError> {
    if uri.query().is_some() {
        return Err(ServiceError::NotFound);
    }
    let expected_revision = parse_if_match_revision(&headers)?;
    state
        .library
        .delete_namespace_entry(&actor, &namespace, &key, expected_revision)
        .await?;
    Ok(Json(json!({
        "namespace": namespace,
        "key": key,
        "deleted": true,
    }))
    .into_response())
}
