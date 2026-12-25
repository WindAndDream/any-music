mod auth;
pub mod config;
mod domain;
mod error;
mod http;
mod repository;
mod service;

pub use auth::IdentityResolver;
pub use http::{local_workbench_router, playlist_router};
pub use repository::{
    preflight::{LocalPlaylistPreflight, inspect_local_playlists},
    sqlite::SqliteStore,
};

pub type PlaylistStore = SqliteStore;
