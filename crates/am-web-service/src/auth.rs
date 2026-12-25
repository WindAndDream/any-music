mod jwt;

use std::sync::Arc;

use axum::http::{HeaderMap, header};
use serde::Deserialize;

use crate::error::ServiceError;

pub use jwt::IdentityResolver;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub(crate) enum Permission {
    #[serde(rename = "playlists:read")]
    Read,
    #[serde(rename = "playlists:create")]
    Create,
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
            permissions: vec![Permission::Read, Permission::Create],
        }
    }

    pub(crate) fn allows(&self, permission: Permission) -> bool {
        self.permissions.contains(&permission)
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

    pub(crate) fn mode_name(&self) -> &'static str {
        match self {
            Self::Bearer(_) => "remote-service",
            Self::Local => "local-service",
        }
    }
}
