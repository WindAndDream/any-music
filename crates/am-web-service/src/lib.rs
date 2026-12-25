mod auth;
pub mod config;
mod domain;
mod error;
mod http;
mod repository;
mod service;
pub mod source_gateway;

pub use auth::IdentityResolver;
pub use http::{
    local_workbench_router, local_workbench_router_with_sources, playlist_router,
    playlist_router_with_sources,
};
pub use repository::{
    preflight::{LocalPlaylistPreflight, inspect_local_playlists},
    sqlite::SqliteStore,
};
pub use source_gateway::{
    GatewayFuture, GatewayMediaKind, GatewayMediaQuality, GatewayTrack, GatewayTrackArtist,
    GatewayTrackSource, MediaLoadingStrategy, ReadOnlySourceCapabilities, ReadOnlySourceDescriptor,
    ReadOnlySourceProvider, SourceGatewayBudget, SourceGatewayError, SourceGatewayRegistry,
    SourceMediaResolution, SourceSearchPage, SourceSearchQuery,
};

pub type PlaylistStore = SqliteStore;
