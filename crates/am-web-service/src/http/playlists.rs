use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use serde_json::json;

use crate::{
    config::{
        PLAYLIST_BODY_LIMIT_BYTES, PLAYLIST_ORDER_BODY_LIMIT_BYTES,
        PLAYLIST_TRACKS_BODY_LIMIT_BYTES,
    },
    domain::playlist::{
        CreatePlaylistInput, ReorderPlaylistsInput, UpdatePlaylistInput, UpdatePlaylistTracksInput,
    },
    error::ServiceError,
    http::{
        AppState,
        extractors::{AuthenticatedActor, BoundedJson, parse_if_match_revision, revision_etag},
    },
};

pub(crate) async fn list_playlists(
    State(state): State<AppState>,
    uri: Uri,
    AuthenticatedActor(actor): AuthenticatedActor,
) -> Result<Response, ServiceError> {
    if uri.query().is_some() {
        return Err(ServiceError::NotFound);
    }
    let result = state.playlists.list(&actor).await?;
    Ok(Json(result).into_response())
}

pub(crate) async fn create_playlist(
    State(state): State<AppState>,
    uri: Uri,
    AuthenticatedActor(actor): AuthenticatedActor,
    BoundedJson(input): BoundedJson<CreatePlaylistInput, PLAYLIST_BODY_LIMIT_BYTES>,
) -> Result<Response, ServiceError> {
    if uri.query().is_some() {
        return Err(ServiceError::NotFound);
    }
    let playlist = state.playlists.create(&actor, input).await?;
    let mut response = (StatusCode::CREATED, Json(json!({ "playlist": playlist }))).into_response();
    response
        .headers_mut()
        .insert(header::ETAG, revision_etag(1));
    Ok(response)
}

pub(crate) async fn get_playlist(
    State(state): State<AppState>,
    Path(id): Path<String>,
    uri: Uri,
    AuthenticatedActor(actor): AuthenticatedActor,
) -> Result<Response, ServiceError> {
    if uri.query().is_some() {
        return Err(ServiceError::NotFound);
    }
    let playlist = state.playlists.get(&actor, &id).await?;
    let etag = revision_etag(playlist.revision);
    let mut response = Json(json!({ "playlist": playlist })).into_response();
    response.headers_mut().insert(header::ETAG, etag);
    Ok(response)
}

pub(crate) async fn update_playlist(
    State(state): State<AppState>,
    Path(id): Path<String>,
    uri: Uri,
    AuthenticatedActor(actor): AuthenticatedActor,
    BoundedJson(input): BoundedJson<UpdatePlaylistInput, PLAYLIST_BODY_LIMIT_BYTES>,
) -> Result<Response, ServiceError> {
    if uri.query().is_some() {
        return Err(ServiceError::NotFound);
    }
    let (playlist, library_revision) = state.playlists.update(&actor, &id, input).await?;
    let etag = revision_etag(playlist.revision);
    let mut response = Json(json!({
        "playlist": playlist,
        "libraryRevision": library_revision,
    }))
    .into_response();
    response.headers_mut().insert(header::ETAG, etag);
    Ok(response)
}

pub(crate) async fn delete_playlist(
    State(state): State<AppState>,
    Path(id): Path<String>,
    uri: Uri,
    headers: HeaderMap,
    AuthenticatedActor(actor): AuthenticatedActor,
) -> Result<Response, ServiceError> {
    if uri.query().is_some() {
        return Err(ServiceError::NotFound);
    }
    let expected_revision = parse_if_match_revision(&headers)?;
    let library_revision = state
        .playlists
        .delete(&actor, &id, expected_revision)
        .await?;
    Ok(Json(json!({
        "deletedId": id,
        "libraryRevision": library_revision,
    }))
    .into_response())
}

pub(crate) async fn reorder_playlists(
    State(state): State<AppState>,
    uri: Uri,
    AuthenticatedActor(actor): AuthenticatedActor,
    BoundedJson(input): BoundedJson<ReorderPlaylistsInput, PLAYLIST_ORDER_BODY_LIMIT_BYTES>,
) -> Result<Response, ServiceError> {
    if uri.query().is_some() {
        return Err(ServiceError::NotFound);
    }
    let (playlist_ids, library_revision) = state.playlists.reorder(&actor, input).await?;
    Ok(Json(json!({
        "playlistIds": playlist_ids,
        "libraryRevision": library_revision,
    }))
    .into_response())
}

pub(crate) async fn replace_playlist_tracks(
    State(state): State<AppState>,
    Path(id): Path<String>,
    uri: Uri,
    AuthenticatedActor(actor): AuthenticatedActor,
    BoundedJson(input): BoundedJson<UpdatePlaylistTracksInput, PLAYLIST_TRACKS_BODY_LIMIT_BYTES>,
) -> Result<Response, ServiceError> {
    if uri.query().is_some() {
        return Err(ServiceError::NotFound);
    }
    let (playlist, library_revision) = state.playlists.replace_tracks(&actor, &id, input).await?;
    let etag = revision_etag(playlist.revision);
    let mut response = Json(json!({
        "playlist": playlist,
        "libraryRevision": library_revision,
    }))
    .into_response();
    response.headers_mut().insert(header::ETAG, etag);
    Ok(response)
}
