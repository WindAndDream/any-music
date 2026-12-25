mod jwt;

use std::sync::Arc;

use axum::http::{HeaderMap, header};
use serde::Deserialize;

use crate::error::ServiceError;

pub use jwt::IdentityResolver;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub(crate) enum Permission {
    #[serde(rename = "playlists:read")]
    PlaylistsRead,
    #[serde(rename = "playlists:create")]
    PlaylistsCreate,
    #[serde(rename = "playlists:write")]
    PlaylistsWrite,
    #[serde(rename = "library:read")]
    LibraryRead,
    #[serde(rename = "library:write")]
    LibraryWrite,
}

#[derive(Clone)]
pub(crate) struct Actor {
    pub(crate) local_user_id: String,
    permissions: Vec<Permission>,
}

impl Actor {
    pub(crate) fn new(local_user_id: String, permissions: Vec<Permission>) -> Self {
        Self {
            local_user_id,
            permissions,
        }
    }

    pub(crate) fn local_installation() -> Self {
        Self {
            local_user_id: "web-local".into(),
            permissions: vec![
                Permission::PlaylistsRead,
                Permission::PlaylistsCreate,
                Permission::PlaylistsWrite,
                Permission::LibraryRead,
                Permission::LibraryWrite,
            ],
        }
    }

    pub(crate) fn allows(&self, permission: Permission) -> bool {
        self.permissions.contains(&permission)
    }

    pub(crate) fn can_read_playlists(&self) -> bool {
        self.allows(Permission::PlaylistsRead) || self.allows(Permission::LibraryRead)
    }

    pub(crate) fn can_create_playlists(&self) -> bool {
        self.allows(Permission::PlaylistsCreate)
            || self.allows(Permission::PlaylistsWrite)
            || self.allows(Permission::LibraryWrite)
    }

    pub(crate) fn can_write_playlists(&self) -> bool {
        self.allows(Permission::PlaylistsWrite) || self.allows(Permission::LibraryWrite)
    }

    pub(crate) fn can_read_library(&self) -> bool {
        self.allows(Permission::LibraryRead)
    }

    pub(crate) fn can_write_library(&self) -> bool {
        self.allows(Permission::LibraryWrite)
    }
}

#[derive(Clone)]
pub(crate) enum IdentityMode {
    Bearer(Arc<IdentityResolver>),
    Local,
}

impl IdentityMode {
    pub(crate) fn authenticate(&self, headers: &HeaderMap) -> Result<Actor, ServiceError> {
        match self {
            Self::Bearer(resolver) => resolver.authenticate(
                headers
                    .get(header::AUTHORIZATION)
                    .and_then(|value| value.to_str().ok()),
            ),
            Self::Local if is_trusted_local_client(headers) => Ok(Actor::local_installation()),
            Self::Local => Err(ServiceError::Forbidden),
        }
    }

    pub(crate) fn mode_name(&self) -> &'static str {
        match self {
            Self::Bearer(_) => "remote-service",
            Self::Local => "local-service",
        }
    }
}

fn is_trusted_local_client(headers: &HeaderMap) -> bool {
    if headers
        .get("sec-fetch-site")
        .is_some_and(|value| value == "same-origin")
    {
        return true;
    }
    let client_header = headers
        .get("x-any-music-client")
        .and_then(|value| value.to_str().ok());
    let sec_fetch_site = headers
        .get("sec-fetch-site")
        .and_then(|value| value.to_str().ok());
    let origin = headers
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok());

    match client_header {
        // Privileged Tampermonkey GM_xmlhttpRequest sends no browser cross-site Origin.
        Some("userscript") => {
            !matches!(sec_fetch_site, Some("cross-site" | "same-site")) && origin.is_none()
        }
        // Tauri desktop renderer (release & dev) or native client.
        Some("tauri") => {
            origin.is_none()
                || matches!(
                    origin,
                    Some(
                        "http://tauri.localhost"
                            | "https://tauri.localhost"
                            | "tauri://localhost"
                            | "http://127.0.0.1:21420"
                            | "http://localhost:21420"
                    )
                )
        }
        _ => false,
    }
}
