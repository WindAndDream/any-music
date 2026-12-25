use std::{path::Path, sync::Arc, time::Duration};

use axum::{
    Json, Router,
    body::to_bytes,
    extract::{Request, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Redirect, Response},
    routing::{any, get},
};
use serde_json::json;
use tokio::{sync::Mutex, time::timeout};
use tower_http::services::{ServeDir, ServeFile};

use crate::{
    error::ServiceError,
    identity::{Actor, IdentityResolver, Permission},
    playlists::{PlaylistInput, PlaylistStore},
};

const STORE_LOCK_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone)]
struct Service {
    identity: Identity,
    playlists: Arc<Mutex<PlaylistStore>>,
}

#[derive(Clone)]
enum Identity {
    Bearer(Arc<IdentityResolver>),
    Local,
}

impl Identity {
    fn authenticate(&self, headers: &HeaderMap) -> Result<Actor, ServiceError> {
        match self {
            Self::Bearer(resolver) => resolver.authenticate(
                headers
                    .get(header::AUTHORIZATION)
                    .and_then(|value| value.to_str().ok()),
            ),
            Self::Local
                if headers
                    .get("sec-fetch-site")
                    .is_some_and(|value| value == "same-origin") =>
            {
                Ok(Actor::local_installation())
            }
            Self::Local => Err(ServiceError::Forbidden),
        }
    }
}

pub fn playlist_router(identity: IdentityResolver, playlists: PlaylistStore) -> Router {
    playlist_routes(Identity::Bearer(Arc::new(identity)), playlists)
        .fallback(|| async { ServiceError::NotFound })
        .layer(middleware::from_fn(response_headers))
}

pub fn local_workbench_router(port: u16, dist: &Path, playlists: PlaylistStore) -> Router {
    let authority = HeaderValue::from_str(&format!("127.0.0.1:{port}"))
        .expect("the loopback socket is a valid Host header");
    playlist_routes(Identity::Local, playlists)
        .layer(middleware::from_fn(response_headers))
        .route(
            "/",
            get(|| async { Redirect::temporary("/local-playlists.html") }),
        )
        .route_service(
            "/local-playlists.html",
            ServeFile::new(dist.join("remote.html")),
        )
        .route_service("/index.html", ServeFile::new(dist.join("index.html")))
        .nest_service(
            "/assets",
            ServeDir::new(dist.join("assets")).append_index_html_on_directories(false),
        )
        .layer(middleware::from_fn_with_state(authority, local_request))
}

fn playlist_routes(identity: Identity, playlists: PlaylistStore) -> Router {
    Router::new()
        .route("/api/v1/playlists", any(playlists_route))
        .with_state(Service {
            identity,
            playlists: Arc::new(Mutex::new(playlists)),
        })
}

async fn local_request(
    State(authority): State<HeaderValue>,
    request: Request,
    next: Next,
) -> Response {
    if request.headers().get(header::HOST) != Some(&authority) {
        return ServiceError::Forbidden.into_response();
    }
    let mut response = next.run(request).await;
    response
        .headers_mut()
        .insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    response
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
        _ => return Err(ServiceError::MethodNotAllowed("GET, POST")),
    };
    let actor = service.identity.authenticate(&parts.headers)?;
    let mut store = timeout(STORE_LOCK_TIMEOUT, service.playlists.lock_owned())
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
