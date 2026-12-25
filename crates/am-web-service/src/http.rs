mod extractors;
mod health;
mod library;
mod playlists;
mod static_files;

use std::{path::Path, sync::Arc};

use axum::{
    Router,
    extract::Request,
    http::{HeaderValue, header},
    middleware::{self, Next},
    response::Response,
    routing::{delete, get, patch, post, put},
};

use crate::{
    auth::{IdentityMode, IdentityResolver},
    error::ServiceError,
    repository::sqlite::SqliteStore,
    service::{library_service::LibraryService, playlist_service::PlaylistService},
};

#[derive(Clone)]
pub(crate) struct AppState {
    pub(crate) identity: IdentityMode,
    pub(crate) playlists: Arc<PlaylistService<SqliteStore>>,
    pub(crate) library: Arc<LibraryService<SqliteStore>>,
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
    let repository = Arc::new(store.clone());
    let state = AppState {
        identity,
        playlists: Arc::new(PlaylistService::new(repository.clone())),
        library: Arc::new(LibraryService::new(repository)),
        store,
    };
    Router::new()
        .route(
            "/api/v1/health",
            get(health::get_health).fallback(|| async { ServiceError::MethodNotAllowed("GET") }),
        )
        .route(
            "/api/v1/library",
            get(library::get_library).fallback(|| async { ServiceError::MethodNotAllowed("GET") }),
        )
        .route(
            "/api/v1/library/tracks/{track_id}",
            put(library::upsert_track)
                .delete(library::delete_track)
                .fallback(|| async { ServiceError::MethodNotAllowed("PUT, DELETE") }),
        )
        .route(
            "/api/v1/library/import",
            post(library::import_library)
                .fallback(|| async { ServiceError::MethodNotAllowed("POST") }),
        )
        .route(
            "/api/v1/library/history",
            delete(library::clear_history)
                .fallback(|| async { ServiceError::MethodNotAllowed("DELETE") }),
        )
        .route(
            "/api/v1/library/history/{track_id}",
            put(library::upsert_history)
                .fallback(|| async { ServiceError::MethodNotAllowed("PUT") }),
        )
        .route(
            "/api/v1/library/settings",
            patch(library::update_settings)
                .fallback(|| async { ServiceError::MethodNotAllowed("PATCH") }),
        )
        .route(
            "/api/v1/playlists",
            get(playlists::list_playlists)
                .post(playlists::create_playlist)
                .fallback(|| async { ServiceError::MethodNotAllowed("GET, POST") }),
        )
        .route(
            "/api/v1/playlists/order",
            put(playlists::reorder_playlists)
                .fallback(|| async { ServiceError::MethodNotAllowed("PUT") }),
        )
        .route(
            "/api/v1/playlists/{id}",
            get(playlists::get_playlist)
                .patch(playlists::update_playlist)
                .delete(playlists::delete_playlist)
                .fallback(|| async { ServiceError::MethodNotAllowed("GET, PATCH, DELETE") }),
        )
        .route(
            "/api/v1/playlists/{id}/tracks",
            put(playlists::replace_playlist_tracks)
                .fallback(|| async { ServiceError::MethodNotAllowed("PUT") }),
        )
        .route(
            "/api/v1/namespaces/{namespace}",
            get(library::list_namespace)
                .fallback(|| async { ServiceError::MethodNotAllowed("GET") }),
        )
        .route(
            "/api/v1/namespaces/{namespace}/{key}",
            get(library::get_namespace_entry)
                .put(library::put_namespace_entry)
                .delete(library::delete_namespace_entry)
                .fallback(|| async { ServiceError::MethodNotAllowed("GET, PUT, DELETE") }),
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
