use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, Uri},
    response::{IntoResponse, Response},
};

use crate::{
    config::ACCOUNT_BODY_LIMIT_BYTES,
    domain::account::CreateMediaGrantInput,
    error::ServiceError,
    http::{
        AppState,
        extractors::{AuthenticatedActor, BoundedJson},
    },
};

pub(crate) async fn create_media_grant(
    State(state): State<AppState>,
    uri: Uri,
    AuthenticatedActor(actor): AuthenticatedActor,
    BoundedJson(input): BoundedJson<CreateMediaGrantInput, ACCOUNT_BODY_LIMIT_BYTES>,
) -> Result<Response, ServiceError> {
    if uri.query().is_some() {
        return Err(ServiceError::NotFound);
    }
    let grant = state.accounts.create_media_grant(&actor, input).await?;
    Ok((StatusCode::CREATED, Json(grant)).into_response())
}

pub(crate) async fn delete_media_grant(
    State(state): State<AppState>,
    Path(grant_id): Path<String>,
    uri: Uri,
    AuthenticatedActor(actor): AuthenticatedActor,
) -> Result<Response, ServiceError> {
    if uri.query().is_some() {
        return Err(ServiceError::NotFound);
    }
    state.accounts.delete_media_grant(&actor, &grant_id).await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

pub(crate) async fn serve_media_grant(
    State(state): State<AppState>,
    Path(grant_id): Path<String>,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    if uri.query().is_some() {
        return ServiceError::NotFound.into_response();
    }
    state.accounts.serve_media_grant(&grant_id, headers).await
}
