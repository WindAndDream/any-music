use axum::{
    body::to_bytes,
    extract::{FromRequest, FromRequestParts, Request},
    http::{HeaderMap, header, request::Parts},
};
use serde::de::DeserializeOwned;
use tokio::time::timeout;

use crate::{auth::Actor, config::BODY_READ_TIMEOUT, error::ServiceError, http::AppState};

pub(crate) struct AuthenticatedActor(pub(crate) Actor);

impl FromRequestParts<AppState> for AuthenticatedActor {
    type Rejection = ServiceError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        state
            .identity
            .authenticate(&parts.headers)
            .map(AuthenticatedActor)
    }
}

pub(crate) struct BoundedJson<T, const MAX_BYTES: usize>(pub(crate) T);

impl<S, T, const MAX_BYTES: usize> FromRequest<S> for BoundedJson<T, MAX_BYTES>
where
    S: Send + Sync,
    T: DeserializeOwned,
{
    type Rejection = ServiceError;

    async fn from_request(request: Request, _state: &S) -> Result<Self, Self::Rejection> {
        if !has_json_type(request.headers()) {
            return Err(ServiceError::Invalid("请求正文必须为 JSON。"));
        }
        let bytes = timeout(BODY_READ_TIMEOUT, to_bytes(request.into_body(), MAX_BYTES))
            .await
            .map_err(|_| ServiceError::Timeout)?
            .map_err(|_| ServiceError::Invalid("请求正文无法读取或超出上限。"))?;
        let parsed = serde_json::from_slice::<T>(&bytes)
            .map_err(|_| ServiceError::Invalid("输入内容无效。"))?;
        Ok(BoundedJson(parsed))
    }
}

fn has_json_type(headers: &HeaderMap) -> bool {
    headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .is_some_and(|value| value.trim().eq_ignore_ascii_case("application/json"))
}
