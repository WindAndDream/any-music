mod auth;
pub mod config;
pub mod crypto;
mod domain;
mod error;
mod http;
pub mod local_runtime;
mod repository;
mod service;

pub use auth::IdentityResolver;
pub use crypto::CredentialVault;
pub use http::{
    LocalControl, LocalStatusPayload, STOP_TOKEN_HEADER, ServiceRuntimeOptions, local_api_router,
    local_api_router_with_options, local_workbench_router, local_workbench_router_with_options,
    playlist_router, playlist_router_with_options,
};
pub use repository::{
    preflight::{LocalPlaylistPreflight, inspect_local_playlists},
    sqlite::SqliteStore,
};
pub use service::account_service::AccountUpstreamConfig;

pub type PlaylistStore = SqliteStore;
