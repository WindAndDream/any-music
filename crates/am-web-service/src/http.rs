mod extractors;
mod health;
mod playlists;
mod static_files;

use std::{path::Path, sync::Arc};

use axum::{
    Router,
    extract::Request,
    http::{HeaderValue, header},
    middleware::{self, Next},
    response::Response,
    routing::get,
};

use crate::{
    auth::{IdentityMode, IdentityResolver},
    error::ServiceError,
    repository::sqlite::SqliteStore,
    service::playlist_service::PlaylistService,
};

#[derive(Clone)]
pub(crate) struct AppState {
    pub(crate) identity: IdentityMode,
    pub(crate) playlists: Arc<PlaylistService<SqliteStore>>,
    pub(crate) store: SqliteStore,
}

pub fn playlist_router(identity: IdentityResolver, store: SqliteStore) -> Router {
    api_routes(IdentityMode::Bearer(Arc::new(identity)), store)
        .fallback(|| async { ServiceError::NotFound })
        .layer(middleware::from_fn(response_headers))
}

pub fn local_workbench_router(port: u16, dist: &Path, store: SqliteStore) -> Router {
    let api = api_routes(IdentityMode::Local, store).layer(middleware::from_fn(response_headers));
    static_files::attach_local_static_routes(api, port, dist)
}

fn api_routes(identity: IdentityMode, store: SqliteStore) -> Router {
    let state = AppState {
        identity,
        playlists: Arc::new(PlaylistService::new(Arc::new(store.clone()))),
        store,
    };
    Router::new()
        .route(
            "/api/v1/health",
            get(health::get_health).fallback(|| async { ServiceError::MethodNotAllowed("GET") }),
        )
        .route(
            "/api/v1/playlists",
            get(playlists::list_playlists)
                .post(playlists::create_playlist)
                .fallback(|| async { ServiceError::MethodNotAllowed("GET, POST") }),
        )
        .with_state(state)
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
