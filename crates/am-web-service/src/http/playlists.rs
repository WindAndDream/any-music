use axum::{
    Json,
    extract::State,
    http::{StatusCode, Uri},
    response::{IntoResponse, Response},
};
use serde_json::json;

use crate::{
    config::PLAYLIST_BODY_LIMIT_BYTES,
    domain::playlist::CreatePlaylistInput,
    error::ServiceError,
    http::{
        AppState,
        extractors::{AuthenticatedActor, BoundedJson},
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
    Ok((StatusCode::CREATED, Json(json!({ "playlist": playlist }))).into_response())
}
