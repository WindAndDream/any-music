use axum::{
    body::to_bytes,
    extract::{FromRequest, FromRequestParts, Request},
    http::{HeaderMap, HeaderValue, header, request::Parts},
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

pub(crate) struct BoundedBytes<const MAX_BYTES: usize>(pub(crate) Vec<u8>);

impl<S, const MAX_BYTES: usize> FromRequest<S> for BoundedBytes<MAX_BYTES>
where
    S: Send + Sync,
{
    type Rejection = ServiceError;

    async fn from_request(request: Request, _state: &S) -> Result<Self, Self::Rejection> {
        let bytes = timeout(
            BODY_READ_TIMEOUT,
            to_bytes(request.into_body(), MAX_BYTES.saturating_add(1)),
        )
        .await
        .map_err(|_| ServiceError::Timeout)?
        .map_err(|_| ServiceError::Limit)?;
        if bytes.len() > MAX_BYTES {
            return Err(ServiceError::Limit);
        }
        Ok(BoundedBytes(bytes.to_vec()))
    }
}

pub(crate) fn library_etag(revision: i64) -> HeaderValue {
    HeaderValue::from_str(&format!("\"lib-{revision}\""))
        .expect("library revision ETag is valid ASCII")
}

pub(crate) fn revision_etag(revision: i64) -> HeaderValue {
    HeaderValue::from_str(&format!("\"{revision}\"")).expect("numeric revision ETag is valid ASCII")
}

pub(crate) fn if_none_match_matches(headers: &HeaderMap, current_etag: &HeaderValue) -> bool {
    let Ok(target) = current_etag.to_str() else {
        return false;
    };
    let Some(raw) = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|value| value.to_str().ok())
    else {
        return false;
    };
    raw.split(',').any(|candidate| {
        let trimmed = candidate.trim();
        trimmed == "*" || trimmed == target || trimmed.strip_prefix("W/") == Some(target)
    })
}

pub(crate) fn parse_if_match_revision(headers: &HeaderMap) -> Result<Option<i64>, ServiceError> {
    let Some(header_value) = headers.get(header::IF_MATCH) else {
        return Ok(None);
    };
    let raw = header_value
        .to_str()
        .map_err(|_| ServiceError::Invalid("If-Match 版本头格式无效。"))?
        .trim();
    let stripped = raw
        .strip_prefix("W/")
        .unwrap_or(raw)
        .trim_matches('"')
        .trim();
    let revision: i64 = stripped
        .parse()
        .map_err(|_| ServiceError::Invalid("If-Match 版本头格式无效。"))?;
    if revision < 1 {
        return Err(ServiceError::Invalid("If-Match 版本头格式无效。"));
    }
    Ok(Some(revision))
}

fn has_json_type(headers: &HeaderMap) -> bool {
    headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .is_some_and(|value| value.trim().eq_ignore_ascii_case("application/json"))
}
