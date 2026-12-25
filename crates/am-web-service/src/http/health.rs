use axum::{
    Json,
    extract::State,
    http::Uri,
    response::{IntoResponse, Response},
};
use serde::Serialize;

use crate::{error::ServiceError, http::AppState, repository::RepoError};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HealthResponse {
    status: &'static str,
    mode: &'static str,
    schema_version: i64,
}

pub(crate) async fn get_health(
    State(state): State<AppState>,
    uri: Uri,
) -> Result<Response, ServiceError> {
    if uri.query().is_some() {
        return Err(ServiceError::NotFound);
    }
    state.store.ping().await.map_err(|error| match error {
        RepoError::Busy => ServiceError::Busy,
        _ => ServiceError::ReadFailed,
    })?;
    Ok(Json(HealthResponse {
        status: "ok",
        mode: state.identity.mode_name(),
        schema_version: state.store.schema_version(),
    })
    .into_response())
}
