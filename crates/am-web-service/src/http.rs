mod accounts;
mod control;
mod covers;
mod extractors;
mod health;
mod library;
mod media;
mod playlists;
mod setup;
mod static_files;

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use axum::{
    Router,
    extract::{Request, State},
    http::{HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{delete, get, patch, post, put},
};

use crate::{
    auth::{IdentityMode, IdentityResolver},
    crypto::CredentialVault,
    error::ServiceError,
    repository::sqlite::SqliteStore,
    service::{
        account_service::{AccountService, AccountUpstreamConfig},
        cover_service::CoverService,
        library_service::LibraryService,
        playlist_service::PlaylistService,
    },
};

pub use control::{LocalControl, LocalStatusPayload, STOP_TOKEN_HEADER};

#[derive(Clone, Default)]
pub struct ServiceRuntimeOptions {
    pub vault: Option<CredentialVault>,
    pub upstream: AccountUpstreamConfig,
    pub cors_origins: Vec<String>,
    pub userscript_path: Option<PathBuf>,
    pub local_control: Option<LocalControl>,
}

#[derive(Clone)]
pub(crate) struct AppState {
    pub(crate) identity: IdentityMode,
    pub(crate) playlists: Arc<PlaylistService<SqliteStore>>,
    pub(crate) library: Arc<LibraryService<SqliteStore>>,
    pub(crate) covers: Arc<CoverService<SqliteStore>>,
    pub(crate) accounts: Arc<AccountService<SqliteStore>>,
    pub(crate) store: SqliteStore,
}

fn default_vault_for_store(store: &SqliteStore) -> CredentialVault {
    if let Some(db_path) = store.db_path()
        && let Some(parent) = db_path.parent()
        && let Ok(vault) = CredentialVault::load_or_create_key_file(&parent.join("credential.key"))
    {
        return vault;
    }
    CredentialVault::ephemeral()
}

pub fn playlist_router(identity: IdentityResolver, store: SqliteStore) -> Router {
    playlist_router_with_options(identity, store, ServiceRuntimeOptions::default())
}

pub fn playlist_router_with_options(
    identity: IdentityResolver,
    store: SqliteStore,
    options: ServiceRuntimeOptions,
) -> Router {
    let cors_origins = Arc::new(options.cors_origins.clone());
    api_routes(IdentityMode::Bearer(Arc::new(identity)), store, options)
        .fallback(|| async { ServiceError::NotFound })
        .layer(middleware::from_fn(response_headers))
        .layer(middleware::from_fn_with_state(cors_origins, cors_layer))
}

pub fn local_api_router(port: u16, store: SqliteStore) -> Router {
    local_api_router_with_options(port, store, ServiceRuntimeOptions::default())
}

pub fn local_api_router_with_options(
    port: u16,
    store: SqliteStore,
    options: ServiceRuntimeOptions,
) -> Router {
    let cors_origins = Arc::new(options.cors_origins.clone());
    let userscript_path = options.userscript_path.clone();
    let local_control = options.local_control.clone();
    let api = api_routes(IdentityMode::Local, store, options)
        .fallback(|| async { ServiceError::NotFound })
        .layer(middleware::from_fn(response_headers))
        .layer(middleware::from_fn_with_state(cors_origins, cors_layer));
    let router = setup::attach_userscript_setup_routes(api, userscript_path);
    let router = control::attach_local_control_routes(router, local_control);
    static_files::wrap_local_host_guard(router, port)
}

pub fn local_workbench_router(port: u16, dist: &Path, store: SqliteStore) -> Router {
    local_workbench_router_with_options(port, dist, store, ServiceRuntimeOptions::default())
}

pub fn local_workbench_router_with_options(
    port: u16,
    dist: &Path,
    store: SqliteStore,
    options: ServiceRuntimeOptions,
) -> Router {
    let cors_origins = Arc::new(options.cors_origins.clone());
    let userscript_path = options.userscript_path.clone();
    let local_control = options.local_control.clone();
    let api = api_routes(IdentityMode::Local, store, options)
        .layer(middleware::from_fn(response_headers))
        .layer(middleware::from_fn_with_state(cors_origins, cors_layer));
    let router = setup::attach_userscript_setup_routes(api, userscript_path);
    let router = control::attach_local_control_routes(router, local_control);
    static_files::attach_local_static_routes(router, port, dist)
}

fn api_routes(
    identity: IdentityMode,
    store: SqliteStore,
    options: ServiceRuntimeOptions,
) -> Router {
    let vault = options
        .vault
        .unwrap_or_else(|| default_vault_for_store(&store));
    let repository = Arc::new(store.clone());
    let state = AppState {
        identity,
        playlists: Arc::new(PlaylistService::new(repository.clone())),
        library: Arc::new(LibraryService::new(repository.clone())),
        covers: Arc::new(CoverService::new(repository.clone())),
        accounts: Arc::new(AccountService::new(repository, vault, options.upstream)),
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
        .route(
            "/api/v1/covers",
            post(covers::upload_cover)
                .fallback(|| async { ServiceError::MethodNotAllowed("POST") }),
        )
        .route(
            "/api/v1/covers/retain",
            post(covers::retain_covers)
                .fallback(|| async { ServiceError::MethodNotAllowed("POST") }),
        )
        .route(
            "/api/v1/covers/{cover_id}",
            get(covers::get_cover)
                .delete(covers::delete_cover)
                .fallback(|| async { ServiceError::MethodNotAllowed("GET, DELETE") }),
        )
        .route(
            "/api/v1/accounts",
            get(accounts::list_accounts)
                .post(accounts::create_account)
                .fallback(|| async { ServiceError::MethodNotAllowed("GET, POST") }),
        )
        .route(
            "/api/v1/accounts/{account_id}",
            patch(accounts::update_account)
                .delete(accounts::delete_account)
                .fallback(|| async { ServiceError::MethodNotAllowed("PATCH, DELETE") }),
        )
        .route(
            "/api/v1/accounts/{account_id}/check",
            post(accounts::check_account)
                .fallback(|| async { ServiceError::MethodNotAllowed("POST") }),
        )
        .route(
            "/api/v1/accounts/{account_id}/qr/start",
            post(accounts::start_qr_login)
                .fallback(|| async { ServiceError::MethodNotAllowed("POST") }),
        )
        .route(
            "/api/v1/accounts/{account_id}/qr/poll",
            post(accounts::poll_qr_login)
                .fallback(|| async { ServiceError::MethodNotAllowed("POST") }),
        )
        .route(
            "/api/v1/accounts/{account_id}/qr/cancel",
            post(accounts::cancel_qr_login)
                .fallback(|| async { ServiceError::MethodNotAllowed("POST") }),
        )
        .route(
            "/api/v1/accounts/{account_id}/http",
            post(accounts::proxy_account_http)
                .fallback(|| async { ServiceError::MethodNotAllowed("POST") }),
        )
        .route(
            "/api/v1/media/grants",
            post(media::create_media_grant)
                .fallback(|| async { ServiceError::MethodNotAllowed("POST") }),
        )
        .route(
            "/api/v1/media/grants/{grant_id}",
            delete(media::delete_media_grant)
                .fallback(|| async { ServiceError::MethodNotAllowed("DELETE") }),
        )
        .route(
            "/api/v1/media/{grant_id}",
            get(media::serve_media_grant)
                .fallback(|| async { ServiceError::MethodNotAllowed("GET") }),
        )
        .with_state(state)
}

fn is_allowed_cors_origin(origin: &str, configured: &[String]) -> bool {
    matches!(
        origin,
        "http://tauri.localhost"
            | "https://tauri.localhost"
            | "tauri://localhost"
            | "http://127.0.0.1:21420"
            | "http://localhost:21420"
    ) || configured.iter().any(|allowed| allowed == origin)
}

async fn cors_layer(
    State(configured): State<Arc<Vec<String>>>,
    request: Request,
    next: Next,
) -> Response {
    let allowed_origin = request
        .headers()
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok())
        .filter(|origin| is_allowed_cors_origin(origin, &configured))
        .and_then(|origin| HeaderValue::from_str(origin).ok());

    if request.method() == Method::OPTIONS {
        let mut response = StatusCode::NO_CONTENT.into_response();
        if let Some(origin) = allowed_origin {
            apply_cors_headers(response.headers_mut(), origin);
        }
        return response;
    }

    let mut response = next.run(request).await;
    if let Some(origin) = allowed_origin {
        apply_cors_headers(response.headers_mut(), origin);
    }
    response
}

fn apply_cors_headers(headers: &mut axum::http::HeaderMap, origin: HeaderValue) {
    headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin);
    headers.insert(header::VARY, HeaderValue::from_static("Origin"));
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, POST, PUT, PATCH, DELETE, OPTIONS"),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static(
            "Authorization, Content-Type, If-Match, If-None-Match, Range, X-Any-Music-Client",
        ),
    );
    headers.insert(
        header::ACCESS_CONTROL_EXPOSE_HEADERS,
        HeaderValue::from_static(
            "ETag, Content-Length, Content-Range, Accept-Ranges, Content-Type",
        ),
    );
}

pub(crate) async fn response_headers(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    response
}
