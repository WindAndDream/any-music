use std::{sync::Arc, time::Duration};

use axum::{
    Json, Router,
    body::to_bytes,
    extract::{Request, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::any,
};
use serde_json::json;
use tokio::{sync::Mutex, time::timeout};

use crate::{
    error::ServiceError,
    identity::{IdentityResolver, Permission},
    playlists::{PlaylistInput, PlaylistStore},
};

#[derive(Clone)]
struct Service {
    identity: Arc<IdentityResolver>,
    playlists: Arc<Mutex<PlaylistStore>>,
}

pub fn playlist_router(identity: IdentityResolver, playlists: PlaylistStore) -> Router {
    Router::new()
        .route("/api/v1/playlists", any(playlists_route))
        .fallback(|| async { ServiceError::NotFound })
        .layer(middleware::from_fn(response_headers))
        .with_state(Service {
            identity: Arc::new(identity),
            playlists: Arc::new(Mutex::new(playlists)),
        })
}

async fn response_headers(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    response
}

async fn playlists_route(
    State(service): State<Service>,
    request: Request,
) -> Result<Response, ServiceError> {
    if request.uri().query().is_some() {
        return Err(ServiceError::NotFound);
    }
    let (parts, body) = request.into_parts();
    let input = match parts.method {
        Method::GET => None,
        Method::POST => {
            if !has_json_type(&parts.headers) {
                return Err(ServiceError::Invalid("请求正文必须为 JSON。"));
            }
            let bytes = timeout(Duration::from_secs(15), to_bytes(body, 4096))
                .await
                .map_err(|_| ServiceError::Timeout)?
                .map_err(|_| ServiceError::Invalid("请求正文无法读取或超出上限。"))?;
            let input: PlaylistInput = serde_json::from_slice(&bytes)
                .map_err(|_| ServiceError::Invalid("输入内容无效。"))?;
            Some(input)
        }
        _ => return Err(ServiceError::MethodNotAllowed),
    };
    let actor = service.identity.authenticate(
        parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok()),
    )?;
    let mut store = timeout(Duration::from_millis(250), service.playlists.lock_owned())
        .await
        .map_err(|_| ServiceError::Busy)?;
    let failure = if input.is_some() {
        ServiceError::WriteFailed
    } else {
        ServiceError::ReadFailed
    };
    // Hold one owned writer/reader permit through the actual SQLite operation.
    tokio::task::spawn_blocking(move || match input {
        Some(input) => {
            let playlist = store.create(&actor, input)?;
            Ok((StatusCode::CREATED, Json(json!({ "playlist": playlist }))).into_response())
        }
        None => {
            let playlists = store.list(&actor)?;
            let can_create = actor.allows(Permission::Create);
            Ok(Json(json!({ "playlists": playlists, "canCreate": can_create })).into_response())
        }
    })
    .await
    .map_err(|_| failure)?
}

fn has_json_type(headers: &HeaderMap) -> bool {
    headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .is_some_and(|value| value.trim().eq_ignore_ascii_case("application/json"))
}
